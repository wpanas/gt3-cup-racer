//! Procedural neo-retro horizontal LED headlights and dual parallel rear brake-light bars.

use bevy::prelude::*;

use super::super::design::LightDesign;
use super::mesh_builder::{RawMesh, build_extruded_polygon_z, merge_meshes, transform_mesh};
use super::models::spec::{AeroSpec, BodySpec};
use super::{BODY_CREASE_RAD, SHARP_CREASE_RAD};

fn build_box_mesh(hx: f32, hy: f32, hz: f32, crease_rad: f32) -> Mesh {
    build_extruded_polygon_z(
        &[(-hx, -hy), (hx, -hy), (hx, hy), (-hx, hy)],
        -hz,
        hz,
        crease_rad,
    )
}

/// Builds neo-retro horizontal rectangular dark headlight pods flush on the front fender slopes.
pub fn build_headlight_housings_with_spec(body: &BodySpec, lights: &LightDesign) -> Mesh {
    let mut parts = Vec::new();
    let dx = body.x_max - 2.14;
    let dy = body.beltline_height - 0.77;
    let s = lights.headlight_scale;

    let base_pod = build_box_mesh(0.055 * s, 0.041 * s, 0.110 * s, SHARP_CREASE_RAD);

    for &side in &[-1.0f32, 1.0f32] {
        let center = Vec3::new(1.83 + dx, 0.615 + dy, side * lights.headlight_z);
        let rot = Quat::from_rotation_y(-side * 0.24) * Quat::from_rotation_z(-0.42);
        parts.push(transform_mesh(
            &base_pod,
            Transform::from_translation(center).with_rotation(rot),
        ));
    }
    merge_meshes(&parts)
}

/// Builds twin crisp horizontal white LED DRL/headlight bars inside each dark fender pod.
pub fn build_headlight_lenses_with_spec(body: &BodySpec, lights: &LightDesign) -> Mesh {
    let mut parts = Vec::new();
    let dx = body.x_max - 2.14;
    let dy = body.beltline_height - 0.77;
    let s = lights.headlight_scale;

    let upper_bar = build_box_mesh(0.016 * s, 0.011 * s, 0.088 * s, BODY_CREASE_RAD);
    let lower_bar = build_box_mesh(0.016 * s, 0.011 * s, 0.088 * s, BODY_CREASE_RAD);

    for &side in &[-1.0f32, 1.0f32] {
        let center = Vec3::new(1.83 + dx, 0.615 + dy, side * lights.headlight_z);
        let rot = Quat::from_rotation_y(-side * 0.24) * Quat::from_rotation_z(-0.42);
        let upper_off = rot * Vec3::new(0.048 * s, 0.017 * s, 0.0);
        let lower_off = rot * Vec3::new(0.048 * s, -0.015 * s, 0.0);
        parts.push(transform_mesh(
            &upper_bar,
            Transform::from_translation(center + upper_off).with_rotation(rot),
        ));
        parts.push(transform_mesh(
            &lower_bar,
            Transform::from_translation(center + lower_off).with_rotation(rot),
        ));
    }
    merge_meshes(&parts)
}

/// Builds the curved gloss-black rear fascia backing the dual parallel LED tail light bars.
pub fn build_rear_light_panel_with_spec(body: &BodySpec) -> Mesh {
    let dx = body.x_min - (-1.96);
    let dy = body.beltline_height - 0.77;
    build_curved_rear_strip(0.560 + dy, 0.675 + dy, 0.72, -1.945 + dx, 0.08)
}

/// Builds the dual parallel full-width glowing red LED tail light bars and wing brake light.
pub fn build_brake_lights_mesh_with_spec(
    body: &BodySpec,
    aero: &AeroSpec,
    l: &LightDesign,
) -> Mesh {
    let dx = body.x_min - (-1.96);
    let dy = body.beltline_height - 0.77;
    let mut parts = Vec::new();

    let half_t = (l.rear_light_bar_thickness * 0.36).clamp(0.008, 0.014);
    let upper_mid_y = 0.645 + dy;
    let lower_mid_y = 0.595 + dy;

    parts.push(build_curved_rear_strip(
        upper_mid_y - half_t,
        upper_mid_y + half_t,
        0.70,
        -1.962 + dx,
        0.045,
    ));
    parts.push(build_curved_rear_strip(
        lower_mid_y - half_t,
        lower_mid_y + half_t,
        0.70,
        -1.962 + dx,
        0.045,
    ));

    if l.wing_brake_light_enabled && aero.wing_enabled {
        let wx0 = aero.wing_x - 0.20;
        let wx1 = aero.wing_x - 0.12;
        let wy0 = aero.wing_y + 0.015;
        let wy1 = aero.wing_y + 0.055;
        let whw = (aero.wing_half_span * 0.75).min(0.72);
        parts.push(build_extruded_polygon_z(
            &[(wx0, wy0), (wx1, wy0), (wx1, wy1), (wx0, wy1)],
            -whw,
            whw,
            SHARP_CREASE_RAD,
        ));
    }

    merge_meshes(&parts)
}

fn build_curved_rear_strip(y0: f32, y1: f32, half_width: f32, center_x: f32, depth: f32) -> Mesh {
    let segs = 14;
    let mut raw = RawMesh::default();
    let mut rings = Vec::with_capacity(segs + 1);
    for i in 0..=segs {
        let t = i as f32 / segs as f32;
        let z = -half_width + t * 2.0 * half_width;
        let zf = (z / half_width).abs().powf(2.1);
        let x_back = center_x + 0.20 * zf;
        let x_front = x_back + depth;
        let a = raw.push_vertex(Vec3::new(x_back, y0, z), [t, 0.0]);
        let b = raw.push_vertex(Vec3::new(x_back, y1, z), [t, 0.5]);
        let c = raw.push_vertex(Vec3::new(x_front, y1, z), [t, 0.75]);
        let d = raw.push_vertex(Vec3::new(x_front, y0, z), [t, 1.0]);
        rings.push([a, b, c, d]);
    }
    for i in 0..segs {
        let [a0, b0, c0, d0] = rings[i];
        let [a1, b1, c1, d1] = rings[i + 1];
        raw.add_quad(a0, a1, b1, b0);
        raw.add_quad(b0, b1, c1, c0);
        raw.add_quad(c0, c1, d1, d0);
        raw.add_quad(d0, d1, a1, a0);
    }
    let [a0, b0, c0, d0] = rings[0];
    raw.add_quad(a0, b0, c0, d0);
    let [an, bn, cn, dn] = rings[segs];
    raw.add_quad(an, dn, cn, bn);
    raw.build_creased(SHARP_CREASE_RAD)
}
