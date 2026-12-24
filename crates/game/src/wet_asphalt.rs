//! Custom `WetAsphaltExtension` shader material and per-frame reflection uniform sync.

use bevy::{
    asset::embedded_asset,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::{AsBindGroup, ShaderType},
    shader::ShaderRef,
};
use sim::{AtmospherePreset, CarState, GhostSample};

use crate::atmosphere::AtmosphereProfile;

const WET_ASPHALT_SHADER_PATH: &str = "embedded://game/shaders/wet_asphalt.wesl";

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
    /// `(sun_dir.xyz, 0.0)`
    pub sun_dir_and_pad: Vec4,
    /// `(sun_sheen_color.rgb, 0.0)`
    pub sun_sheen_color: Vec4,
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
                sun_sheen_color: profile.asphalt.sun_sheen_color.extend(0.0),
            },
        }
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
    fn night_rain_and_golden_morning_uniforms_match_profiles() {
        let night = WetAsphaltExtension::initial();
        assert!((night.uniform.time_and_params.z - 1.0).abs() < 1e-6);
        assert!((night.uniform.time_and_params.w - 1.0).abs() < 1e-6);
        assert!((night.uniform.sky_refl_zenith.w - 1.0).abs() < 1e-6);
        assert_eq!(night.uniform.sky_refl_horizon.w, 0.0);

        let morning_profile = AtmosphereProfile::for_preset(AtmospherePreset::GoldenMorning);
        let mut morning = WetAsphaltExtension::for_profile(&morning_profile);
        assert_eq!(morning.uniform.time_and_params.z, 0.0);
        assert_eq!(morning.uniform.time_and_params.w, 0.0);
        assert_eq!(morning.uniform.sky_refl_zenith.w, 0.0);
        assert!(morning.uniform.sky_refl_horizon.w > 0.0);
        assert!((morning.uniform.sun_dir_and_pad.truncate().length() - 1.0).abs() < 1e-4);
        assert!(morning.uniform.sun_sheen_color.x > 0.0);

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
        assert!((morning.uniform.car_pos_heading_brake.w - 1.0).abs() < 1e-6);
    }
}
