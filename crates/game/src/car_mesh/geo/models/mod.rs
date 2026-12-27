//! Per-model car geometry builders and `CarModelId` dispatch.

pub mod elena_gt3_cup;

use bevy::prelude::*;

use super::super::design::{CarDesign, CarModelId};

#[derive(Debug, Clone)]
pub struct CarModelLayout {
    pub wheel_radius: f32,
    pub wheel_center_y: f32,
    pub front_half_track: f32,
    pub rear_half_track: f32,
    pub brake_decal_x: f32,
    pub brake_light_x: f32,
    pub headlight_origin_x: f32,
    pub headlight_origin_y: f32,
    pub headlight_z: f32,
    pub exhaust_flame_x: f32,
    pub exhaust_flame_y: f32,
    pub exhaust_flame_z_offsets: Vec<f32>,
    pub calipers_enabled: bool,
}

pub struct CarBodyMeshes {
    pub body_shell: Mesh,
    pub underbody: Option<Mesh>,
    pub arch_lips: Option<Mesh>,
    pub greenhouse_glass: Option<Mesh>,
    pub roof_and_pillars: Option<Mesh>,
    pub roof_stripe: Option<Mesh>,
    pub window_trim: Option<Mesh>,
    pub aero_carbon_kit: Option<Mesh>,
    pub mirror_caps: Option<Mesh>,
    pub exhaust_tips: Option<Mesh>,
    pub wing_carbon: Option<Mesh>,
    pub wing_endplates: Option<Mesh>,
    pub headlight_housings: Option<Mesh>,
    pub headlight_lenses: Option<Mesh>,
    pub rear_light_panel: Option<Mesh>,
    pub brake_lights: Mesh,
}

pub struct CarWheelMeshes {
    pub front_wheel_l: Option<Mesh>,
    pub front_wheel_r: Option<Mesh>,
    pub rear_wheel_l: Option<Mesh>,
    pub rear_wheel_r: Option<Mesh>,
    pub front_tire: Option<Mesh>,
    pub rear_tire: Option<Mesh>,
    pub front_rim_l: Option<Mesh>,
    pub front_rim_r: Option<Mesh>,
    pub rear_rim_l: Option<Mesh>,
    pub rear_rim_r: Option<Mesh>,
    pub front_lock_l: Option<Mesh>,
    pub front_lock_r: Option<Mesh>,
    pub rear_lock_l: Option<Mesh>,
    pub rear_lock_r: Option<Mesh>,
    pub rotor_l: Option<Mesh>,
    pub rotor_r: Option<Mesh>,
    pub caliper_l: Option<Mesh>,
    pub caliper_r: Option<Mesh>,
}

pub struct CarModelBundle {
    pub layout: CarModelLayout,
    pub body: CarBodyMeshes,
    pub wheels: CarWheelMeshes,
}

/// Builds the complete mesh bundle and layout metadata for `design.model`.
pub fn build_car_model(front_x: f32, rear_x: f32, design: &CarDesign) -> CarModelBundle {
    match design.model {
        CarModelId::ElenaGt3Cup => {
            elena_gt3_cup::build_elena_gt3_cup_model(front_x, rear_x, design)
        }
    }
}

/// Builds the outer hologram meshes for the ghost car (`body`, `Option<greenhouse>`, `Option<wing>`).
pub fn build_ghost_meshes_with_design(
    front_x: f32,
    rear_x: f32,
    design: &CarDesign,
) -> (Mesh, Option<Mesh>, Option<Mesh>) {
    match design.model {
        CarModelId::ElenaGt3Cup => {
            elena_gt3_cup::build_elena_gt3_cup_ghost(front_x, rear_x, design)
        }
    }
}
