//! Custom `WetAsphaltExtension` shader material and per-frame reflection uniform sync.

use bevy::{
    asset::embedded_asset,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::{AsBindGroup, ShaderType},
    shader::ShaderRef,
};
use sim::{AtmospherePreset, CarState, GhostSample, Track, TrackId};

use crate::atmosphere::AtmosphereProfile;

const WET_ASPHALT_SHADER_PATH: &str = "embedded://game/shaders/wet_asphalt.wesl";

/// Maximum number of world-space trackside light-strip emitters in [`WetAsphaltUniform`].
pub const MAX_WET_LIGHT_STRIPS: usize = 12;

/// World-space horizontal light-strip emitter reflected in wet asphalt puddles.
#[derive(Clone, Copy, Default, Debug, Reflect, ShaderType)]
pub struct WetLightStrip {
    /// World-space XZ segment endpoints: `(ax, az, bx, bz)`.
    pub endpoints_xz: Vec4,
    /// Linear RGB reflection color and spread radius in meters: `(r, g, b, spread)`.
    pub color_and_spread: Vec4,
}

/// Uniform payload sent to `wet_asphalt.wesl` each frame for live wet puddle reflections
/// and dry golden-hour sun sheen.
#[derive(Clone, Default, Debug, Reflect, ShaderType)]
pub struct WetAsphaltUniform {
    /// `(car.x, car.z, car.heading, braking_0_or_1)`
    pub car_pos_heading_brake: Vec4,
    /// `(ghost.x, ghost.z, ghost.heading, ghost_active_0_or_1)`
    pub ghost_pos_heading_active: Vec4,
    /// `(elapsed_secs, speed_norm, wetness, headlight_refl_strength)`
    pub time_and_params: Vec4,
    /// `(sky_refl_zenith.rgb, ghost_refl_strength)`
    pub sky_refl_zenith: Vec4,
    /// `(sky_refl_horizon.rgb, sun_sheen_strength)`
    pub sky_refl_horizon: Vec4,
    /// `(sun_dir.xyz, light_strip_count)`
    pub sun_dir_and_pad: Vec4,
    /// `(sun_sheen_color.rgb, rubber_line_strength)`
    pub sun_sheen_color: Vec4,
    /// Fixed-size array of world-space trackside light-strip emitters.
    pub light_strips: [WetLightStrip; MAX_WET_LIGHT_STRIPS],
}

/// Custom `MaterialExtension` adding dynamic rain-puddle sky, headlight, brake-light, and ghost
/// reflections on top of Bevy's PBR `StandardMaterial`.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct WetAsphaltExtension {
    #[uniform(100)]
    pub uniform: WetAsphaltUniform,
}

impl WetAsphaltExtension {
    /// Creates a [`WetAsphaltExtension`] initialized for the default `NightRain` preset.
    #[must_use]
    pub fn initial() -> Self {
        Self::for_profile(&AtmosphereProfile::for_preset(AtmospherePreset::NightRain))
    }

    /// Creates a [`WetAsphaltExtension`] configured for the given [`AtmosphereProfile`].
    #[must_use]
    pub fn for_profile(profile: &AtmosphereProfile) -> Self {
        Self {
            uniform: WetAsphaltUniform {
                car_pos_heading_brake: Vec4::ZERO,
                ghost_pos_heading_active: Vec4::ZERO,
                time_and_params: Vec4::new(
                    0.0,
                    0.0,
                    profile.asphalt.wetness,
                    profile.asphalt.headlight_refl_strength,
                ),
                sky_refl_zenith: profile
                    .asphalt
                    .sky_refl_zenith
                    .extend(profile.asphalt.ghost_refl_strength),
                sky_refl_horizon: profile
                    .asphalt
                    .sky_refl_horizon
                    .extend(profile.asphalt.sun_sheen_strength),
                sun_dir_and_pad: profile.asphalt.sun_dir.extend(0.0),
                sun_sheen_color: profile
                    .asphalt
                    .sun_sheen_color
                    .extend(profile.asphalt.rubber_line_strength),
                light_strips: [WetLightStrip::default(); MAX_WET_LIGHT_STRIPS],
            },
        }
    }

    /// Creates a [`WetAsphaltExtension`] configured for `track` and `profile`,
    /// populating world-space trackside light-strip emitters when the surface is wet.
    #[must_use]
    pub fn for_track_and_profile(track: &Track, profile: &AtmosphereProfile) -> Self {
        let mut ext = Self::for_profile(profile);
        if profile.asphalt.wetness > 0.0 {
            let strips = collect_track_light_strips(track);
            let count = strips.len().min(MAX_WET_LIGHT_STRIPS);
            for (dst, src) in ext.uniform.light_strips.iter_mut().zip(strips) {
                *dst = src;
            }
            ext.uniform.sun_dir_and_pad.w = count as f32;
        }
        ext
    }

    /// Updates per-frame car, ghost, and time fields while preserving atmosphere profile parameters.
    pub fn update(&mut self, car: &CarState, ghost: Option<GhostSample>, elapsed_secs: f32) {
        self.uniform.car_pos_heading_brake = Vec4::new(
            car.pos.x,
            car.pos.y,
            car.heading,
            if car.is_braking { 1.0 } else { 0.0 },
        );
        self.uniform.ghost_pos_heading_active = match ghost {
            Some(g) => Vec4::new(g.x, g.z, g.heading, 1.0),
            None => Vec4::ZERO,
        };
        self.uniform.time_and_params.x = elapsed_secs;
        self.uniform.time_and_params.y = (car.speed_kmh / 200.0).clamp(0.0, 1.0);
    }
}

fn strip_from_xz(a: Vec2, b: Vec2, color: Vec3, spread: f32) -> WetLightStrip {
    WetLightStrip {
        endpoints_xz: Vec4::new(a.x, a.y, b.x, b.y),
        color_and_spread: color.extend(spread),
    }
}

fn strip_from_transform(
    base_tf: Transform,
    a_local: Vec3,
    b_local: Vec3,
    color: Vec3,
    spread: f32,
) -> WetLightStrip {
    let a = base_tf.transform_point(a_local);
    let b = base_tf.transform_point(b_local);
    strip_from_xz(Vec2::new(a.x, a.z), Vec2::new(b.x, b.z), color, spread)
}

fn append_stuttgart_arena_strips(track: &Track, strips: &mut Vec<WetLightStrip>) {
    for p in crate::track_mesh::compute_footbridge_placements(track) {
        let base_tf =
            Transform::from_xyz(p.pos.x, 0.0, p.pos.y).with_rotation(Quat::from_rotation_y(p.yaw));
        let z0 = -p.left_span + 1.5;
        let z1 = p.right_span - 1.5;
        strips.push(strip_from_transform(
            base_tf,
            Vec3::new(-2.0, 0.0, z0),
            Vec3::new(-2.0, 0.0, z1),
            Vec3::new(1.85, 0.16, 0.14),
            3.6,
        ));
        strips.push(strip_from_transform(
            base_tf,
            Vec3::new(1.0, 0.0, z0),
            Vec3::new(1.0, 0.0, z1),
            Vec3::new(0.75, 0.90, 1.25),
            4.4,
        ));
    }

    let s0 = &track.samples[0];
    let pit_offset = s0.normal * (s0.half_width + 3.0);
    strips.push(strip_from_xz(
        s0.pos - s0.tangent * 20.0 - pit_offset,
        s0.pos + s0.tangent * 36.0 - pit_offset,
        Vec3::new(0.75, 0.42, 0.16),
        7.5,
    ));
    let fascia_offset = s0.normal * (s0.half_width + 2.0);
    strips.push(strip_from_xz(
        s0.pos - s0.tangent * 20.0 - fascia_offset,
        s0.pos + s0.tangent * 36.0 - fascia_offset,
        Vec3::new(0.85, 0.12, 0.10),
        4.0,
    ));
    let stand_offset = s0.normal * (s0.half_width + 3.5);
    strips.push(strip_from_xz(
        s0.pos - s0.tangent * 22.0 + stand_offset,
        s0.pos + s0.tangent * 38.0 + stand_offset,
        Vec3::new(0.62, 0.36, 0.15),
        6.8,
    ));
    let tower_offset = s0.normal * (s0.half_width + 2.5);
    strips.push(strip_from_xz(
        s0.pos + s0.tangent * 38.0 - tower_offset,
        s0.pos + s0.tangent * 45.0 - tower_offset,
        Vec3::new(0.22, 1.05, 1.45),
        7.5,
    ));
}

/// Collects world-space trackside architectural and gantry light-strip emitters for `track`.
#[must_use]
pub fn collect_track_light_strips(track: &Track) -> Vec<WetLightStrip> {
    if track.is_visual_test_track() || track.samples.is_empty() {
        return Vec::new();
    }

    let mut strips = Vec::with_capacity(MAX_WET_LIGHT_STRIPS);
    if track.id == TrackId::StuttgartCupRing.id() {
        append_stuttgart_arena_strips(track, &mut strips);
    }

    let s0 = &track.samples[0];
    strips.push(strip_from_xz(
        s0.pos - s0.normal * s0.half_width,
        s0.pos + s0.normal * s0.half_width,
        Vec3::new(1.35, 0.32, 0.22),
        3.8,
    ));
    for (frac, color) in [
        (0.44f32, Vec3::new(0.22, 1.10, 1.55)),
        (0.73f32, Vec3::new(1.40, 0.78, 0.20)),
    ] {
        let s = track.sample_at_s(track.total_length * frac);
        strips.push(strip_from_xz(
            s.pos - s.normal * s.half_width,
            s.pos + s.normal * s.half_width,
            color,
            4.2,
        ));
    }

    strips.truncate(MAX_WET_LIGHT_STRIPS);
    strips
}

impl MaterialExtension for WetAsphaltExtension {
    fn fragment_shader() -> ShaderRef {
        WET_ASPHALT_SHADER_PATH.into()
    }
}

pub type WetAsphaltMaterial = ExtendedMaterial<StandardMaterial, WetAsphaltExtension>;

#[derive(Resource, Clone)]
pub struct WetAsphaltMaterialHandle(pub Handle<WetAsphaltMaterial>);

pub struct WetAsphaltPlugin;

impl Plugin for WetAsphaltPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "shaders/wet_asphalt.wesl");
        app.add_plugins(MaterialPlugin::<WetAsphaltMaterial>::default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::Track;

    #[test]
    fn night_rain_uniform_matches_profile() {
        let night = WetAsphaltExtension::initial();
        assert!((night.uniform.time_and_params.z - 1.0).abs() < 1e-6);
        assert!((night.uniform.time_and_params.w - 1.0).abs() < 1e-6);
        assert!((night.uniform.sky_refl_zenith.w - 1.0).abs() < 1e-6);
        assert_eq!(night.uniform.sky_refl_horizon.w, 0.0);
        assert_eq!(night.uniform.sun_sheen_color.w, 0.0);
    }

    #[test]
    fn golden_morning_uniform_matches_profile_and_updates() {
        let morning_profile = AtmosphereProfile::for_preset(AtmospherePreset::GoldenMorning);
        let mut morning = WetAsphaltExtension::for_profile(&morning_profile);
        assert_eq!(morning.uniform.time_and_params.z, 0.0);
        assert_eq!(morning.uniform.time_and_params.w, 0.0);
        assert_eq!(morning.uniform.sky_refl_zenith.w, 0.0);
        assert!(morning.uniform.sky_refl_horizon.w > 0.0);
        assert!((morning.uniform.sun_dir_and_pad.truncate().length() - 1.0).abs() < 1e-4);
        assert!(morning.uniform.sun_sheen_color.x > 0.0);
        assert!(morning.uniform.sun_sheen_color.w > 0.5);

        let track = Track::stuttgart_cup_ring();
        let mut car = CarState::at_start(&track);
        car.speed_kmh = 100.0;
        car.is_braking = true;
        morning.update(&car, None, 12.5);

        assert!((morning.uniform.time_and_params.x - 12.5).abs() < 1e-6);
        assert!((morning.uniform.time_and_params.y - 0.5).abs() < 1e-6);
        assert_eq!(morning.uniform.time_and_params.z, 0.0);
        assert_eq!(morning.uniform.time_and_params.w, 0.0);
        assert_eq!(morning.uniform.sky_refl_zenith.w, 0.0);
        assert!(morning.uniform.sky_refl_horizon.w > 0.0);
        assert!(morning.uniform.sun_sheen_color.w > 0.5);
        assert!((morning.uniform.car_pos_heading_brake.w - 1.0).abs() < 1e-6);
    }

    #[test]
    fn stuttgart_night_rain_populates_track_light_strips_while_dry_and_test_stay_empty() {
        let stuttgart = Track::stuttgart_cup_ring();
        let night_profile = AtmosphereProfile::for_preset(AtmospherePreset::NightRain);
        let night_ext = WetAsphaltExtension::for_track_and_profile(&stuttgart, &night_profile);
        assert_eq!(night_ext.uniform.sun_dir_and_pad.w, 11.0);
        assert_eq!(collect_track_light_strips(&stuttgart).len(), 11);
        for strip in &night_ext.uniform.light_strips[..11] {
            assert!(strip.color_and_spread.w > 0.0);
        }

        let morning_profile = AtmosphereProfile::for_preset(AtmospherePreset::GoldenMorning);
        let morning_ext = WetAsphaltExtension::for_track_and_profile(&stuttgart, &morning_profile);
        assert_eq!(morning_ext.uniform.sun_dir_and_pad.w, 0.0);

        let proving = Track::proving_ground();
        assert!(collect_track_light_strips(&proving).is_empty());
        let neutral_profile = AtmosphereProfile::for_preset(AtmospherePreset::TestNeutral);
        let neutral_ext = WetAsphaltExtension::for_track_and_profile(&proving, &neutral_profile);
        assert_eq!(neutral_ext.uniform.sun_dir_and_pad.w, 0.0);
    }
}
