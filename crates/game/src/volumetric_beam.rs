//! Custom `VolumetricBeamExtension` additive cone shader material for stadium floodlights.

use bevy::{
    asset::embedded_asset,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::{AsBindGroup, ShaderType},
    shader::ShaderRef,
};

const VOLUMETRIC_BEAM_SHADER_PATH: &str = "embedded://game/shaders/volumetric_beam.wesl";

/// Uniform payload sent to `volumetric_beam.wesl` for soft-edged volumetric floodlight cones.
#[derive(Clone, Default, Debug, Reflect, ShaderType)]
pub struct VolumetricBeamUniform {
    /// `(linear_rgb.x, linear_rgb.y, linear_rgb.z, intensity)`
    pub color_and_intensity: Vec4,
    /// `(edge_power, axial_power, top_fade_end, 0.0)`
    pub falloff_params: Vec4,
}

/// Custom `MaterialExtension` rendering soft radial/axial additive floodlight beams.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct VolumetricBeamExtension {
    #[uniform(100)]
    pub uniform: VolumetricBeamUniform,
}

impl VolumetricBeamExtension {
    /// Creates a warm ivory-amber floodlight beam extension tuned for night rain atmosphere.
    #[must_use]
    pub const fn stadium_floodlight() -> Self {
        Self {
            uniform: VolumetricBeamUniform {
                color_and_intensity: Vec4::new(1.0, 0.88, 0.66, 0.22),
                falloff_params: Vec4::new(2.1, 1.65, 0.08, 0.0),
            },
        }
    }
}

impl MaterialExtension for VolumetricBeamExtension {
    fn fragment_shader() -> ShaderRef {
        VOLUMETRIC_BEAM_SHADER_PATH.into()
    }
}

pub type VolumetricBeamMaterial = ExtendedMaterial<StandardMaterial, VolumetricBeamExtension>;

/// Registers the embedded volumetric beam shader and `VolumetricBeamMaterial` pipeline.
pub struct VolumetricBeamPlugin;

impl Plugin for VolumetricBeamPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "shaders/volumetric_beam.wesl");
        app.add_plugins(MaterialPlugin::<VolumetricBeamMaterial>::default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stadium_floodlight_uniform_values_are_valid() {
        let ext = VolumetricBeamExtension::stadium_floodlight();
        let c = ext.uniform.color_and_intensity;
        let f = ext.uniform.falloff_params;
        assert!(c.x > 0.0 && c.y > 0.0 && c.z > 0.0);
        assert!(c.w > 0.0 && c.w <= 1.0);
        assert!(f.x > 1.0);
        assert!(f.y > 1.0);
        assert!(f.z > 0.0 && f.z < 0.5);
    }

    #[test]
    fn volumetric_beam_shader_path_matches_embedded_asset() {
        let ShaderRef::Path(path) = VolumetricBeamExtension::fragment_shader() else {
            panic!("expected ShaderRef::Path");
        };
        assert_eq!(path.to_string(), VOLUMETRIC_BEAM_SHADER_PATH);
    }
}
