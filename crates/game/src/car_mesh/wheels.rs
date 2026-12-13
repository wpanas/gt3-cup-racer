use bevy::prelude::*;
use std::f32::consts::TAU;

use super::design::WheelDesign;
use super::geometry::transform_mesh;
use super::mesh_builder::{RawMesh, build_extruded_polygon_z, build_lathe_z, merge_meshes};

pub const WHEEL_RADIUS: f32 = 0.34;
pub const FRONT_TIRE_WIDTH: f32 = 0.25;
pub const REAR_TIRE_WIDTH: f32 = 0.29;
pub const FRONT_WHEEL_HALF_TRACK: f32 = 0.89;
pub const REAR_WHEEL_HALF_TRACK: f32 = 0.92;

const TIRE_CREASE_RAD: f32 = 0.90;
const RIM_CREASE_RAD: f32 = 0.65;

/// Builds a 24-segment rounded-shoulder racing slick tire mesh centered at origin, axis along `Z`.
pub fn build_tire_mesh(radius: f32, width: f32) -> Mesh {
    let hw = width * 0.5;
    let bead_r = (0.222 * (radius / WHEEL_RADIUS)).min(radius - 0.04);
    let mid_r = radius - 0.032;
    let shoulder_r = radius - 0.008;

    let profile = [
        (bead_r, -hw * 0.82),
        (mid_r, -hw * 0.98),
        (shoulder_r, -hw * 0.88),
        (radius, -hw * 0.62),
        (radius, 0.0),
        (radius, hw * 0.62),
        (shoulder_r, hw * 0.88),
        (mid_r, hw * 0.98),
        (bead_r, hw * 0.82),
        (bead_r, -hw * 0.82),
    ];

    build_lathe_z(&profile, 24, TIRE_CREASE_RAD)
}

/// Builds a concave twin-spoke GT3 wheel rim from `WheelDesign`, centered at origin, axis along `Z`.
pub fn build_rim_mesh_from_design(width: f32, is_right: bool, wheel: &WheelDesign) -> Mesh {
    let sign = if is_right { 1.0f32 } else { -1.0f32 };
    let hw = width * 0.5;
    let rim_scale = wheel.radius / WHEEL_RADIUS;
    let outer_bead_r = 0.224 * rim_scale;
    let inner_lip_r = 0.204 * rim_scale;
    let barrel_r = 0.194 * rim_scale;
    let z_lip_in = sign * (hw * 0.66);
    let z_hub_face = sign * (hw * 0.54);
    let z_hub_back = sign * (hw * 0.14);

    let mut rim_profile = vec![
        (outer_bead_r, -hw * 0.80),
        (outer_bead_r, hw * 0.80),
        (inner_lip_r, hw * 0.84),
        (inner_lip_r, hw * 0.66),
        (barrel_r, -hw * 0.78),
        (outer_bead_r, -hw * 0.80),
    ];
    if !is_right {
        rim_profile = vec![
            (outer_bead_r, -hw * 0.80),
            (outer_bead_r, hw * 0.80),
            (barrel_r, hw * 0.78),
            (inner_lip_r, -hw * 0.66),
            (inner_lip_r, -hw * 0.84),
            (outer_bead_r, -hw * 0.80),
        ];
    }

    let mut parts = Vec::new();
    parts.push(build_lathe_z(&rim_profile, 20, RIM_CREASE_RAD));

    // Central hub boss.
    let (hz0, hz1) = if z_hub_back < z_hub_face {
        (z_hub_back, z_hub_face)
    } else {
        (z_hub_face, z_hub_back)
    };
    let hub_r = 0.068 * rim_scale;
    let hub_profile = [
        (0.01f32, hz0),
        (hub_r, hz0),
        (hub_r, hz1),
        (0.01, hz1),
    ];
    parts.push(build_lathe_z(&hub_profile, 16, RIM_CREASE_RAD));

    // Twin Y-spokes angling outward from hub to rim lip.
    let spoke_mesh = build_spoke_beam(
        0.056 * rim_scale,
        0.206 * rim_scale,
        z_hub_face - sign * 0.014,
        z_lip_in + sign * 0.006,
        wheel.spoke_half_width,
        0.018,
    );

    let pairs = wheel.spoke_pairs.max(1);
    let pair_spread = wheel.spoke_spread_rad;
    for p in 0..pairs {
        let base_a = (p as f32 / pairs as f32) * TAU;
        for &offset in &[-pair_spread, pair_spread] {
            let a = base_a + offset;
            let fork_angle = a - offset * 0.35;
            parts.push(transform_mesh(
                &spoke_mesh,
                Transform::from_rotation(Quat::from_rotation_z(fork_angle)),
            ));
        }
    }

    merge_meshes(&parts)
}

/// Builds a concave 5-twin-spoke (10-spoke) gunmetal GT3 wheel rim centered at origin, axis along `Z`.
pub fn build_rim_mesh(width: f32, is_right: bool) -> Mesh {
    build_rim_mesh_from_design(width, is_right, &WheelDesign::default())
}

fn build_spoke_beam(
    r0: f32,
    r1: f32,
    z0: f32,
    z1: f32,
    half_width: f32,
    half_depth: f32,
) -> Mesh {
    let mut raw = RawMesh::default();
    let hw0 = half_width * 1.15;
    let hw1 = half_width * 0.85;
    let p = [
        raw.push_vertex(Vec3::new(r0, -hw0, z0 - half_depth), [0.0, 0.0]),
        raw.push_vertex(Vec3::new(r0, -hw0, z0 + half_depth), [0.25, 0.0]),
        raw.push_vertex(Vec3::new(r0, hw0, z0 + half_depth), [0.5, 0.0]),
        raw.push_vertex(Vec3::new(r0, hw0, z0 - half_depth), [0.75, 0.0]),
        raw.push_vertex(Vec3::new(r1, -hw1, z1 - half_depth), [0.0, 1.0]),
        raw.push_vertex(Vec3::new(r1, -hw1, z1 + half_depth), [0.25, 1.0]),
        raw.push_vertex(Vec3::new(r1, hw1, z1 + half_depth), [0.5, 1.0]),
        raw.push_vertex(Vec3::new(r1, hw1, z1 - half_depth), [0.75, 1.0]),
    ];

    raw.add_quad(p[0], p[4], p[5], p[1]);
    raw.add_quad(p[1], p[5], p[6], p[2]);
    raw.add_quad(p[2], p[6], p[7], p[3]);
    raw.add_quad(p[3], p[7], p[4], p[0]);
    raw.add_quad(p[0], p[1], p[2], p[3]);
    raw.add_quad(p[4], p[7], p[6], p[5]);

    raw.build_creased(RIM_CREASE_RAD)
}

/// Builds the machined center-lock nut at the wheel hub center using `WheelDesign`.
pub fn build_center_lock_mesh_from_design(width: f32, is_right: bool, wheel: &WheelDesign) -> Mesh {
    let sign = if is_right { 1.0f32 } else { -1.0f32 };
    let hw = width * 0.5;
    let z0 = sign * (hw * 0.52);
    let z1 = sign * (hw * 0.72);
    let (za, zb) = if z0 < z1 { (z0, z1) } else { (z1, z0) };
    let s = wheel.center_lock_scale;
    let profile = [
        (0.005f32, za),
        (0.038 * s, za),
        (0.036 * s, zb - 0.006),
        (0.028 * s, zb),
        (0.005, zb),
    ];
    build_lathe_z(&profile, 6, 0.35)
}

/// Builds the machined center-lock nut at the wheel hub center.
pub fn build_center_lock_mesh(width: f32, is_right: bool) -> Mesh {
    build_center_lock_mesh_from_design(width, is_right, &WheelDesign::default())
}

/// Builds a metallic ventilated brake rotor disc from `WheelDesign`.
pub fn build_brake_rotor_mesh_from_design(is_right: bool, wheel: &WheelDesign) -> Mesh {
    let sign = if is_right { 1.0f32 } else { -1.0f32 };
    let z_center = sign * 0.015;
    let za = z_center - 0.012;
    let zb = z_center + 0.012;
    let outer_r = wheel.rotor_radius;
    let inner_r = (outer_r * 0.42).min(outer_r - 0.03);
    let profile = [
        (inner_r, za),
        (outer_r, za),
        (outer_r, zb),
        (inner_r, zb),
        (inner_r, za),
    ];
    build_lathe_z(&profile, 20, RIM_CREASE_RAD)
}

/// Builds a metallic ventilated brake rotor disc recessed behind the wheel spokes.
pub fn build_brake_rotor_mesh(is_right: bool) -> Mesh {
    build_brake_rotor_mesh_from_design(is_right, &WheelDesign::default())
}

/// Builds a stationary painted multi-piston brake caliper scaled to `WheelDesign::rotor_radius`.
pub fn build_brake_caliper_mesh_from_design(is_right: bool, wheel: &WheelDesign) -> Mesh {
    let sign = if is_right { 1.0f32 } else { -1.0f32 };
    let z_center = sign * 0.018;
    let za = z_center - 0.028;
    let zb = z_center + 0.028;
    let s = wheel.rotor_radius / 0.178;
    let poly_xy = [
        (0.075 * s, 0.135 * s),
        (0.125 * s, 0.160 * s),
        (0.182 * s, 0.118 * s),
        (0.195 * s, 0.045 * s),
        (0.175 * s, -0.008 * s),
        (0.135 * s, -0.005 * s),
        (0.128 * s, 0.065 * s),
    ];
    build_extruded_polygon_z(&poly_xy, za, zb, RIM_CREASE_RAD)
}

/// Builds a stationary painted multi-piston brake caliper straddling the upper-forward rotor arc.
pub fn build_brake_caliper_mesh(is_right: bool) -> Mesh {
    build_brake_caliper_mesh_from_design(is_right, &WheelDesign::default())
}
