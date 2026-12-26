//! Procedural geometry assembly for `CarModelId::ElenaGt3Cup`.

use bevy::prelude::*;

use super::super::super::design::CarDesign;
use super::super::mesh_builder::merge_meshes;
use super::super::{aero, body, cabin, lights, wheels};
use super::spec::CarModelSpec;
use super::{CarBodyMeshes, CarModelBundle, CarModelLayout, CarWheelMeshes};

/// Builds the complete `ElenaGt3Cup` mesh bundle and layout metadata.
pub fn build_elena_gt3_cup_model(front_x: f32, rear_x: f32, design: &CarDesign) -> CarModelBundle {
    let spec = CarModelSpec::elena_gt3_cup();
    let b = &spec.body;
    let c = &spec.cabin;
    let a = &spec.aero;
    let w = &spec.wheels;

    let has_aero_kit = a.splitter_enabled
        || a.dive_planes_enabled
        || a.side_skirts_enabled
        || a.diffuser_enabled
        || a.quarter_intakes_enabled
        || a.mirrors_enabled;

    let layout = CarModelLayout {
        wheel_radius: w.radius,
        wheel_center_y: b.wheel_center_y,
        front_half_track: w.front_half_track,
        rear_half_track: w.rear_half_track,
        brake_decal_x: b.x_min - 1.02,
        brake_light_x: b.x_min - 0.42,
        headlight_origin_x: 1.92,
        headlight_origin_y: 0.56,
        headlight_z: design.lights.headlight_z,
        exhaust_flame_x: b.x_min - 0.16,
        exhaust_flame_y: 0.22,
        exhaust_flame_z_offsets: if a.exhaust_tips_enabled {
            vec![-a.exhaust_spacing, a.exhaust_spacing]
        } else {
            Vec::new()
        },
        calipers_enabled: w.calipers_enabled,
    };

    let body_meshes = CarBodyMeshes {
        body_shell: body::build_body_shell_with_spec(front_x, rear_x, b),
        underbody: body::build_underbody_and_wheel_wells_with_spec(front_x, rear_x, b),
        arch_lips: b
            .arch_lips_enabled
            .then(|| body::build_fender_arch_lips_with_spec(front_x, rear_x, b)),
        greenhouse_glass: cabin::build_greenhouse_glass_with_spec(b, c),
        roof_and_pillars: cabin::build_roof_and_pillars_with_spec(b, c),
        roof_stripe: c
            .roof_stripe_enabled
            .then(|| cabin::build_roof_center_stripe_with_spec(b, c)),
        window_trim: cabin::build_window_trim_and_louvers_with_spec(b, c),
        aero_carbon_kit: has_aero_kit
            .then(|| aero::build_aero_carbon_kit_with_spec(front_x, rear_x, &spec)),
        mirror_caps: a
            .mirrors_enabled
            .then(|| aero::build_side_mirror_caps_with_spec(b, c)),
        exhaust_tips: a
            .exhaust_tips_enabled
            .then(|| aero::build_exhaust_tips_with_spec(b, a)),
        wing_carbon: a
            .wing_enabled
            .then(|| aero::build_swan_neck_wing_carbon_with_spec(a)),
        wing_endplates: (a.wing_enabled && a.wing_endplates_enabled)
            .then(|| aero::build_wing_endplates_with_spec(a)),
        headlight_housings: design
            .lights
            .headlights_enabled
            .then(|| lights::build_headlight_housings_with_spec(b, &design.lights)),
        headlight_lenses: design
            .lights
            .headlights_enabled
            .then(|| lights::build_headlight_lenses_with_spec(b, &design.lights)),
        rear_light_panel: lights::build_rear_light_panel_with_spec(b),
        brake_lights: lights::build_brake_lights_mesh_with_spec(b, a, &design.lights),
    };

    let wheel_meshes = CarWheelMeshes {
        front_tire: wheels::build_tire_mesh(w.radius, w.front_width),
        rear_tire: wheels::build_tire_mesh(w.radius, w.rear_width),
        front_rim_l: wheels::build_rim_mesh_from_spec(w.front_width, false, w),
        front_rim_r: wheels::build_rim_mesh_from_spec(w.front_width, true, w),
        rear_rim_l: wheels::build_rim_mesh_from_spec(w.rear_width, false, w),
        rear_rim_r: wheels::build_rim_mesh_from_spec(w.rear_width, true, w),
        front_lock_l: wheels::build_center_lock_mesh_from_spec(w.front_width, false, w),
        front_lock_r: wheels::build_center_lock_mesh_from_spec(w.front_width, true, w),
        rear_lock_l: wheels::build_center_lock_mesh_from_spec(w.rear_width, false, w),
        rear_lock_r: wheels::build_center_lock_mesh_from_spec(w.rear_width, true, w),
        rotor_l: wheels::build_brake_rotor_mesh_from_spec(false, w),
        rotor_r: wheels::build_brake_rotor_mesh_from_spec(true, w),
        caliper_l: wheels::build_brake_caliper_mesh_from_spec(false, w),
        caliper_r: wheels::build_brake_caliper_mesh_from_spec(true, w),
    };

    CarModelBundle {
        layout,
        body: body_meshes,
        wheels: wheel_meshes,
    }
}

/// Builds the outer hologram meshes for the `ElenaGt3Cup` ghost car.
pub fn build_elena_gt3_cup_ghost(
    front_x: f32,
    rear_x: f32,
    _design: &CarDesign,
) -> (Mesh, Mesh, Option<Mesh>) {
    let spec = CarModelSpec::elena_gt3_cup();
    let body_mesh = body::build_body_shell_with_spec(front_x, rear_x, &spec.body);
    let glass = cabin::build_greenhouse_glass_with_spec(&spec.body, &spec.cabin);
    let wing = if spec.aero.wing_enabled {
        let mut wing_parts = vec![aero::build_swan_neck_wing_carbon_with_spec(&spec.aero)];
        if spec.aero.wing_endplates_enabled {
            wing_parts.push(aero::build_wing_endplates_with_spec(&spec.aero));
        }
        Some(merge_meshes(&wing_parts))
    } else {
        None
    };
    (body_mesh, glass, wing)
}
