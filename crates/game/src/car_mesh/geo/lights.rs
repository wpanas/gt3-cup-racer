//! Procedural oval headlight housings/lenses and full-width rear brake-light meshes.

use bevy::prelude::*;
use std::f32::consts::PI;

use super::super::design::CarDesign;
use super::mesh_builder::{
    RawMesh, build_extruded_polygon_z, build_lathe_z, merge_meshes, transform_mesh,
};
use super::{BODY_CREASE_RAD, SHARP_CREASE_RAD};

/// Builds sloped dark oval 911 headlight bezels flush with the front fender barrels from `CarDesign`.
pub fn build_headlight_housings_with_design(design: &CarDesign) -> Mesh {
    let mut parts = Vec::new();
    let dx = design.body.x_max - 2.28;
    let dy = (design.body.beltline_height - 0.76) + (design.body.front_fender_crown - 0.14) * 0.5;
    let s = design.lights.headlight_scale;

    let bezel_profile = [
        (0.01f32, -0.025f32),
        (1.00, -0.025),
        (1.00, 0.002),
        (0.92, 0.014),
        (0.65, 0.016),
        (0.0, 0.014),
    ];
    let base_bezel = build_lathe_z(&bezel_profile, 20, BODY_CREASE_RAD);
    let rot = Quat::from_rotation_z(-0.56) * Quat::from_rotation_x(-PI * 0.5);

    for &side in &[-1.0f32, 1.0f32] {
        let center = Vec3::new(1.88 + dx, 0.565 + dy, side * design.lights.headlight_z);
        let roll = Quat::from_rotation_x(side * 0.12);
        parts.push(transform_mesh(
            &base_bezel,
            Transform::from_translation(center)
                .with_rotation(roll * rot)
                .with_scale(Vec3::new(0.165 * s, 0.125 * s, 1.0)),
        ));
    }
    merge_meshes(&parts)
}

/// Builds bright LED oval headlight lenses sitting inside the dark bezels from `CarDesign`.
pub fn build_headlight_lenses_with_design(design: &CarDesign) -> Mesh {
    let mut parts = Vec::new();
    let dx = design.body.x_max - 2.28;
    let dy = (design.body.beltline_height - 0.76) + (design.body.front_fender_crown - 0.14) * 0.5;
    let s = design.lights.headlight_scale;

    let lens_profile = [
        (0.01f32, 0.004f32),
        (1.00, 0.004),
        (0.96, 0.016),
        (0.65, 0.024),
        (0.0, 0.027),
    ];
    let base_lens = build_lathe_z(&lens_profile, 20, BODY_CREASE_RAD);
    let rot = Quat::from_rotation_z(-0.56) * Quat::from_rotation_x(-PI * 0.5);

    for &side in &[-1.0f32, 1.0f32] {
        let center = Vec3::new(1.88 + dx, 0.565 + dy, side * design.lights.headlight_z);
        let roll = Quat::from_rotation_x(side * 0.12);
        parts.push(transform_mesh(
            &base_lens,
            Transform::from_translation(center)
                .with_rotation(roll * rot)
                .with_scale(Vec3::new(0.138 * s, 0.102 * s, 1.0)),
        ));
    }
    merge_meshes(&parts)
}

/// Builds the curved gloss-black rear fascia backing the full-width LED tail light bar from `CarDesign`.
pub fn build_rear_light_panel_with_design(design: &CarDesign) -> Mesh {
    let dx = design.body.x_min - (-1.98);
    let dy = design.body.beltline_height - 0.76;
    let hw = (design.body.waist_half_width - design.body.tail_taper - 0.04).max(0.55);
    build_curved_rear_strip(0.58 + dy, 0.69 + dy, hw, -1.995 + dx, 0.07)
}

/// Builds the signature curved full-width rear LED brake light bar, corner clusters, and
/// slim high-mounted wing brake light from `CarDesign`.
pub fn build_brake_lights_mesh_with_design(design: &CarDesign) -> Mesh {
    let l = &design.lights;
    let a = &design.aero;
    let dx = design.body.x_min - (-1.98);
    let dy = design.body.beltline_height - 0.76;
    let mut parts = Vec::new();

    let bar_mid_y = 0.640 + dy;
    let half_t = l.rear_light_bar_thickness * 0.5;
    let bar_hw = (design.body.waist_half_width - design.body.tail_taper - 0.06).max(0.50);
    parts.push(build_curved_rear_strip(
        bar_mid_y - half_t,
        bar_mid_y + half_t,
        bar_hw,
        -2.012 + dx,
        0.05,
    ));

    if l.rear_corner_clusters_enabled {
        let z_inner = (bar_hw - 0.22).max(0.30);
        let z_outer = (bar_hw - 0.01).max(0.45);
        for &side in &[-1.0f32, 1.0f32] {
            let z0 = side * z_inner;
            let z1 = side * z_outer;
            let (za, zb) = if z0 < z1 { (z0, z1) } else { (z1, z0) };
            parts.push(build_extruded_polygon_z(
                &[
                    (-2.005 + dx, 0.612 + dy),
                    (-1.93 + dx, 0.612 + dy),
                    (-1.93 + dx, 0.668 + dy),
                    (-2.005 + dx, 0.668 + dy),
                ],
                za,
                zb,
                SHARP_CREASE_RAD,
            ));
        }
    }

    if l.wing_brake_light_enabled && a.wing_enabled {
        let wx0 = a.wing_x - 0.20;
        let wx1 = a.wing_x - 0.12;
        let wy0 = a.wing_y + 0.015;
        let wy1 = a.wing_y + 0.055;
        let whw = (a.wing_half_span * 0.75).min(0.72);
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
    let segs = 12;
    let mut raw = RawMesh::default();
    let mut rings = Vec::with_capacity(segs + 1);
    for i in 0..=segs {
        let t = i as f32 / segs as f32;
        let z = -half_width + t * 2.0 * half_width;
        let zf = (z / half_width).abs();
        let x_back = center_x + 0.08 * zf * zf;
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
