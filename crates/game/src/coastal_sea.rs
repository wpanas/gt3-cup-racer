//! Custom `CoastalSeaExtension` shader material for animated North Sea waves and breaking surf.

use bevy::{
    asset::embedded_asset,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::{AsBindGroup, ShaderType},
    shader::ShaderRef,
};
use sim::AtmospherePreset;

use crate::atmosphere::AtmosphereProfile;

const COASTAL_SEA_SHADER_PATH: &str = "embedded://game/shaders/coastal_sea.wesl";

/// Uniform payload sent to `coastal_sea.wesl` for animated shoreward waves and breaking foam.
#[derive(Clone, Default, Debug, Reflect, ShaderType)]
pub struct CoastalSeaUniform {
    /// `(elapsed_secs, sun_glint_strength, foam_intensity, wave_scale)`
    pub time_and_params: Vec4,
    /// `(sun_dir.xyz, 0.0)`
    pub sun_dir_and_pad: Vec4,
    /// Deep North Sea slate-teal linear RGB (`a = 1.0`).
    pub deep_color: Vec4,
    /// Sunlit shallow coastal turquoise-green linear RGB (`a = 1.0`).
    pub shallow_color: Vec4,
    /// Warm sunlit ivory-white surf foam linear RGB (`a = 1.0`).
    pub foam_color: Vec4,
    /// `(sky_horizon.rgb, glint_power)`
    pub sky_horizon_and_glint: Vec4,
    /// `(sky_zenith.rgb, 0.0)`
    pub sky_zenith_and_pad: Vec4,
}

/// Custom `MaterialExtension` rendering animated shoreward waves and lacy breaking surf foam
/// on Circuit Zandvoort's North Sea mesh in a single opaque pass.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct CoastalSeaExtension {
    #[uniform(100)]
    pub uniform: CoastalSeaUniform,
}

impl CoastalSeaExtension {
    /// Creates a [`CoastalSeaExtension`] configured for the given [`AtmosphereProfile`].
    #[must_use]
    pub fn for_profile(profile: &AtmosphereProfile) -> Self {
        let (sun_glint_strength, foam_intensity, deep_color, shallow_color, foam_color) =
            match profile.preset {
                AtmospherePreset::GoldenMorning => (
                    0.55,
                    1.0,
                    Vec4::new(0.015, 0.068, 0.115, 1.0),
                    Vec4::new(0.045, 0.185, 0.190, 1.0),
                    Vec4::new(1.0, 0.97, 0.92, 1.0),
                ),
                AtmospherePreset::NightRain => (
                    0.25,
                    0.85,
                    Vec4::new(0.012, 0.032, 0.068, 1.0),
                    Vec4::new(0.024, 0.065, 0.105, 1.0),
                    Vec4::new(0.62, 0.68, 0.78, 1.0),
                ),
                AtmospherePreset::TestNeutral => (
                    0.0,
                    0.95,
                    Vec4::new(0.022, 0.072, 0.110, 1.0),
                    Vec4::new(0.052, 0.160, 0.170, 1.0),
                    Vec4::new(0.92, 0.92, 0.90, 1.0),
                ),
            };

        Self {
            uniform: CoastalSeaUniform {
                time_and_params: Vec4::new(0.0, sun_glint_strength, foam_intensity, 1.0),
                sun_dir_and_pad: profile.sky.sun_dir.extend(0.0),
                deep_color,
                shallow_color,
                foam_color,
                sky_horizon_and_glint: profile.asphalt.sky_refl_horizon.extend(32.0),
                sky_zenith_and_pad: profile.asphalt.sky_refl_zenith.extend(0.0),
            },
        }
    }

    /// Updates elapsed simulation/render time for wave and surf animation.
    pub fn update(&mut self, elapsed_secs: f32) {
        self.uniform.time_and_params.x = elapsed_secs;
    }
}

impl MaterialExtension for CoastalSeaExtension {
    fn fragment_shader() -> ShaderRef {
        COASTAL_SEA_SHADER_PATH.into()
    }
}

pub type CoastalSeaMaterial = ExtendedMaterial<StandardMaterial, CoastalSeaExtension>;

/// Handle to Zandvoort's active [`CoastalSeaMaterial`] for per-frame time uniform updates.
#[derive(Resource, Clone)]
pub struct CoastalSeaMaterialHandle(pub Handle<CoastalSeaMaterial>);

/// Registers the embedded coastal sea shader and [`CoastalSeaMaterial`] pipeline.
pub struct CoastalSeaPlugin;

impl Plugin for CoastalSeaPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "shaders/coastal_sea.wesl");
        app.add_plugins(MaterialPlugin::<CoastalSeaMaterial>::default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coastal_sea_extension_matches_atmosphere_presets_and_updates_time() {
        let morning_profile = AtmosphereProfile::for_preset(AtmospherePreset::GoldenMorning);
        let mut morning = CoastalSeaExtension::for_profile(&morning_profile);
        assert_eq!(morning.uniform.time_and_params.x, 0.0);
        assert!(morning.uniform.time_and_params.y > 0.5);
        assert_eq!(morning.uniform.time_and_params.z, 1.0);
        assert!((morning.uniform.sun_dir_and_pad.truncate().length() - 1.0).abs() < 1e-4);

        morning.update(14.25);
        assert!((morning.uniform.time_and_params.x - 14.25).abs() < 1e-6);
        assert!(morning.uniform.time_and_params.y > 0.5);
        assert_eq!(morning.uniform.time_and_params.z, 1.0);

        let night = CoastalSeaExtension::for_profile(&AtmosphereProfile::for_preset(
            AtmospherePreset::NightRain,
        ));
        assert!(night.uniform.time_and_params.y < morning.uniform.time_and_params.y);
        assert!(night.uniform.deep_color.z > night.uniform.deep_color.x);

        let neutral = CoastalSeaExtension::for_profile(&AtmosphereProfile::for_preset(
            AtmospherePreset::TestNeutral,
        ));
        assert_eq!(neutral.uniform.time_and_params.y, 0.0);
    }

    #[test]
    fn coastal_sea_shader_path_matches_embedded_asset() {
        let ShaderRef::Path(path) = CoastalSeaExtension::fragment_shader() else {
            panic!("expected ShaderRef::Path");
        };
        assert_eq!(path.to_string(), COASTAL_SEA_SHADER_PATH);
    }
}
