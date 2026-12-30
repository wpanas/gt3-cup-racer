//! Per-model car geometry builders and `CarModelId` dispatch.

pub mod brenner_gt3_cup;
pub mod elena_gt3_cup;

use bevy::prelude::*;

use super::super::assets::CarGlbAsset;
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
    pub body_shell: Handle<Mesh>,
    pub underbody: Option<Handle<Mesh>>,
    pub arch_lips: Option<Handle<Mesh>>,
    pub greenhouse_glass: Option<Handle<Mesh>>,
    pub roof_and_pillars: Option<Handle<Mesh>>,
    pub roof_stripe: Option<Handle<Mesh>>,
    pub window_trim: Option<Handle<Mesh>>,
    pub aero_carbon_kit: Option<Handle<Mesh>>,
    pub mirror_caps: Option<Handle<Mesh>>,
    pub exhaust_tips: Option<Handle<Mesh>>,
    pub wing_carbon: Option<Handle<Mesh>>,
    pub wing_endplates: Option<Handle<Mesh>>,
    pub headlight_housings: Option<Handle<Mesh>>,
    pub headlight_lenses: Option<Handle<Mesh>>,
    pub rear_light_panel: Option<Handle<Mesh>>,
    pub brake_lights: Handle<Mesh>,
}

pub struct CarWheelMeshes {
    pub front_wheel_l: Option<Handle<Mesh>>,
    pub front_wheel_r: Option<Handle<Mesh>>,
    pub rear_wheel_l: Option<Handle<Mesh>>,
    pub rear_wheel_r: Option<Handle<Mesh>>,
    pub front_tire: Option<Handle<Mesh>>,
    pub rear_tire: Option<Handle<Mesh>>,
    pub front_rim_l: Option<Handle<Mesh>>,
    pub front_rim_r: Option<Handle<Mesh>>,
    pub rear_rim_l: Option<Handle<Mesh>>,
    pub rear_rim_r: Option<Handle<Mesh>>,
    pub front_lock_l: Option<Handle<Mesh>>,
    pub front_lock_r: Option<Handle<Mesh>>,
    pub rear_lock_l: Option<Handle<Mesh>>,
    pub rear_lock_r: Option<Handle<Mesh>>,
    pub rotor_l: Option<Handle<Mesh>>,
    pub rotor_r: Option<Handle<Mesh>>,
    pub caliper_l: Option<Handle<Mesh>>,
    pub caliper_r: Option<Handle<Mesh>>,
}

pub struct CarModelBundle {
    pub layout: CarModelLayout,
    pub body: CarBodyMeshes,
    pub wheels: CarWheelMeshes,
}

/// Builds the complete mesh bundle and layout metadata for `design.model` from `asset`.
pub fn build_car_model(asset: &CarGlbAsset, design: &CarDesign) -> Result<CarModelBundle, String> {
    match design.model {
        CarModelId::ElenaGt3Cup => elena_gt3_cup::build_elena_gt3_cup_from_asset(asset, design),
        CarModelId::BrennerGt3Cup => {
            brenner_gt3_cup::build_brenner_gt3_cup_from_asset(asset, design)
        }
    }
}

/// Builds the outer hologram mesh handles for the ghost car (`body`, `Option<greenhouse>`, `Option<wing>`).
pub fn build_ghost_meshes_with_design(
    asset: &CarGlbAsset,
    meshes: &mut Assets<Mesh>,
    design: &CarDesign,
) -> Result<(Handle<Mesh>, Option<Handle<Mesh>>, Option<Handle<Mesh>>), String> {
    match design.model {
        CarModelId::ElenaGt3Cup => {
            elena_gt3_cup::build_elena_gt3_cup_ghost_from_asset(asset, meshes)
        }
        CarModelId::BrennerGt3Cup => {
            brenner_gt3_cup::build_brenner_gt3_cup_ghost_from_asset(asset, meshes)
        }
    }
}
