//! Custom `WetAsphaltExtension` shader material and per-frame reflection uniform sync.

use bevy::{
    asset::embedded_asset,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::{AsBindGroup, ShaderType},
    shader::ShaderRef,
};
use sim::{CarState, GhostSample};

const WET_ASPHALT_SHADER_PATH: &str = "embedded://game/shaders/wet_asphalt.wesl";

/// Uniform payload sent to `wet_asphalt.wesl` each frame for live wet puddle reflections.
#[derive(Clone, Default, Debug, Reflect, ShaderType)]
pub struct WetAsphaltUniform {
    /// `(car.x, car.z, car.heading, braking_0_or_1)`
    pub car_pos_heading_brake: Vec4,
    /// `(ghost.x, ghost.z, ghost.heading, ghost_active_0_or_1)`
    pub ghost_pos_heading_active: Vec4,
    /// `(elapsed_secs, speed_norm, wetness_strength, _pad)`
    pub time_and_params: Vec4,
}

/// Custom `MaterialExtension` adding dynamic rain-puddle sky, headlight, brake-light, and ghost
/// reflections on top of Bevy's PBR `StandardMaterial`.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct WetAsphaltExtension {
    #[uniform(100)]
    pub uniform: WetAsphaltUniform,
}

impl WetAsphaltExtension {
    pub fn initial() -> Self {
        Self {
            uniform: WetAsphaltUniform {
                car_pos_heading_brake: Vec4::ZERO,
                ghost_pos_heading_active: Vec4::ZERO,
                time_and_params: Vec4::new(0.0, 0.0, 1.0, 0.0),
            },
        }
    }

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
        self.uniform.time_and_params = Vec4::new(
            elapsed_secs,
            (car.speed_kmh / 200.0).clamp(0.0, 1.0),
            1.0,
            0.0,
        );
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
