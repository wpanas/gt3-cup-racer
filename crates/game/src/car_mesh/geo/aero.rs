//! Procedural front splitter, dive planes, side skirts, diffuser, and rear wing meshes.

use bevy::prelude::*;
use std::f32::consts::PI;

use super::super::design::CarDesign;
use super::cabin::{build_rail_along_spine, map_cabin_w, map_cabin_x, map_cabin_y};
use super::mesh_builder::{
    LoftRing, build_extruded_polygon_z, build_lathe_z, build_loft, merge_meshes, transform_mesh,
};
use super::{BODY_CREASE_RAD, SHARP_CREASE_RAD, smoothstep};

fn build_front_splitter(design: &CarDesign, width_delta: f32) -> Mesh {
    let b = &design.body;
    let a = &design.aero;
    let x_start = b.x_max - 0.44;
    let x_tip = b.x_max + a.splitter_overhang;
    let splitter_xs = [x_start, x_start + 0.16, x_start + 0.30, x_tip - 0.06, x_tip];
    let mut splitter_rings = Vec::with_capacity(splitter_xs.len());
    let sill_drop = b.sill_height - 0.17;

    for (idx, &x) in splitter_xs.iter().enumerate() {
        let u = idx as f32 / (splitter_xs.len() - 1) as f32;
        let t = smoothstep(x_start, x_tip, x);
        let hw = (0.94 + width_delta) - 0.16 * t.powf(1.5);
        let z_vals = [-hw, -hw, -hw * 0.5, 0.0, hw * 0.5, hw, hw];
        let mut points = Vec::with_capacity(z_vals.len());
        let mut uvs = Vec::with_capacity(z_vals.len());
        for (zi, &z) in z_vals.iter().enumerate() {
            let zf = (z / hw.max(0.1)).abs();
            let px = x - 0.15 * zf * zf * t;
            let py = if zi == 0 || zi == z_vals.len() - 1 {
                (0.135 + sill_drop).max(0.05)
            } else {
                (0.172 + sill_drop).max(0.08)
            };
            points.push(Vec3::new(px, py, z));
            uvs.push([u, zi as f32 / (z_vals.len() - 1) as f32]);
        }
        splitter_rings.push(LoftRing { points, uvs });
    }
    build_loft(&splitter_rings, true, true, SHARP_CREASE_RAD)
}

fn push_hood_extractors(design: &CarDesign, parts: &mut Vec<Mesh>) {
    let b = &design.body;
    let dx = b.x_max - 2.28;
    let dy = (b.beltline_height - 0.76) - (b.nose_drop - 0.36) * 0.4;
    for &side in &[-1.0f32, 1.0f32] {
        let (z0, z1) = if side > 0.0 {
            (0.065, 0.245)
        } else {
            (-0.245, -0.065)
        };
        parts.push(build_extruded_polygon_z(
            &[
                (1.56 + dx, 0.605 + dy),
                (1.86 + dx, 0.508 + dy),
                (1.86 + dx, 0.528 + dy),
                (1.56 + dx, 0.625 + dy),
            ],
            z0,
            z1,
            SHARP_CREASE_RAD,
        ));
    }
}

fn push_dive_planes(design: &CarDesign, width_delta: f32, parts: &mut Vec<Mesh>) {
    let dx = design.body.x_max - 2.30;
    let z_in = 0.78 + width_delta * 0.85;
    let z_out = 0.93 + width_delta * 0.85;
    for &side in &[-1.0f32, 1.0f32] {
        let (z0, z1) = if side > 0.0 {
            (z_in, z_out)
        } else {
            (-z_out, -z_in)
        };
        parts.push(build_extruded_polygon_z(
            &[
                (1.88 + dx, 0.29),
                (2.10 + dx, 0.24),
                (2.08 + dx, 0.27),
                (1.88 + dx, 0.33),
            ],
            z0,
            z1,
            SHARP_CREASE_RAD,
        ));
    }
}

fn push_side_skirts(front_x: f32, rear_x: f32, design: &CarDesign, parts: &mut Vec<Mesh>) {
    let b = &design.body;
    let skirt_x0 = rear_x + b.rear_arch_radius + 0.01;
    let skirt_x1 = front_x - b.front_arch_radius - 0.01;
    if skirt_x1 <= skirt_x0 + 0.05 {
        return;
    }
    let z_in = (b.waist_half_width - 0.08).max(0.5);
    let z_out = b.waist_half_width + 0.03;
    let y_bot = (b.sill_height - 0.035).max(0.05);
    let y_top = b.sill_height + 0.015;
    for &side in &[-1.0f32, 1.0f32] {
        let (z0, z1) = if side > 0.0 {
            (z_in, z_out)
        } else {
            (-z_out, -z_in)
        };
        parts.push(build_extruded_polygon_z(
            &[
                (skirt_x0, y_bot),
                (skirt_x1, y_bot),
                (skirt_x1, y_top),
                (skirt_x0, y_top),
            ],
            z0,
            z1,
            SHARP_CREASE_RAD,
        ));
    }
}

fn push_rear_diffuser(design: &CarDesign, parts: &mut Vec<Mesh>) {
    let b = &design.body;
    let dx = b.x_min - (-1.98);
    let diff_hw = (b.waist_half_width - b.tail_taper - 0.06).max(0.48);
    parts.push(build_extruded_polygon_z(
        &[
            (-2.01 + dx, 0.13),
            (-1.62 + dx, 0.14),
            (-1.64 + dx, 0.28),
            (-1.99 + dx, 0.30),
        ],
        -diff_hw,
        diff_hw,
        SHARP_CREASE_RAD,
    ));
    let strake_pairs = design.aero.diffuser_strake_pairs;
    for pair in 0..strake_pairs {
        let z_pos = if strake_pairs == 2 {
            if pair == 0 { 0.22 } else { 0.48 }
        } else {
            let frac = (pair + 1) as f32 / (strake_pairs + 1) as f32;
            frac * (diff_hw - 0.08)
        };
        for &z in &[-z_pos, z_pos] {
            parts.push(build_extruded_polygon_z(
                &[
                    (-2.02 + dx, 0.12),
                    (-1.68 + dx, 0.13),
                    (-1.68 + dx, 0.28),
                    (-2.00 + dx, 0.29),
                ],
                z - 0.014,
                z + 0.014,
                SHARP_CREASE_RAD,
            ));
        }
    }
}

fn push_quarter_intake_scoops(design: &CarDesign, parts: &mut Vec<Mesh>) {
    let b = &design.body;
    let z_in = b.waist_half_width - 0.01;
    let z_out = b.waist_half_width + b.rear_haunch_flare * 0.77;
    for &side in &[-1.0f32, 1.0f32] {
        let (z0, z1) = if side > 0.0 {
            (z_in, z_out)
        } else {
            (-z_out, -z_in)
        };
        parts.push(build_extruded_polygon_z(
            &[(-0.74, 0.44), (-0.56, 0.48), (-0.58, 0.69), (-0.74, 0.72)],
            z0,
            z1,
            SHARP_CREASE_RAD,
        ));
    }
}

fn push_mirror_stalks(design: &CarDesign, parts: &mut Vec<Mesh>) {
    for &side in &[-1.0f32, 1.0f32] {
        let stalk = [
            (
                Vec3::new(
                    map_cabin_x(0.42, design),
                    map_cabin_y(0.82, 0.74, design),
                    side * map_cabin_w(0.75, design),
                ),
                0.014,
                0.018,
            ),
            (
                Vec3::new(
                    map_cabin_x(0.40, design),
                    map_cabin_y(0.87, 0.74, design),
                    side * map_cabin_w(0.88, design),
                ),
                0.014,
                0.018,
            ),
        ];
        parts.push(build_rail_along_spine(&stalk, SHARP_CREASE_RAD));
    }
}

/// Builds the matte carbon aero kit from `CarDesign`: splitter, dive planes, side skirts,
/// rear diffuser, quarter-intake scoops, and mirror stalks.
pub fn build_aero_carbon_kit_with_design(front_x: f32, rear_x: f32, design: &CarDesign) -> Mesh {
    let a = &design.aero;
    let mut parts = Vec::new();
    let width_delta = design.body.waist_half_width - 0.96;

    if a.splitter_enabled {
        parts.push(build_front_splitter(design, width_delta));
    }
    push_hood_extractors(design, &mut parts);
    if a.dive_planes_enabled {
        push_dive_planes(design, width_delta, &mut parts);
    }
    if a.side_skirts_enabled {
        push_side_skirts(front_x, rear_x, design, &mut parts);
    }
    if a.diffuser_enabled {
        push_rear_diffuser(design, &mut parts);
    }
    if a.quarter_intakes_enabled {
        push_quarter_intake_scoops(design, &mut parts);
    }
    if a.mirrors_enabled {
        push_mirror_stalks(design, &mut parts);
    }

    merge_meshes(&parts)
}

/// Builds sculpted aerodynamic side mirror housings from `CarDesign`.
pub fn build_side_mirror_caps_with_design(design: &CarDesign) -> Mesh {
    let mut parts = Vec::new();
    for &side in &[-1.0f32, 1.0f32] {
        let stations = [
            (0.32f32, 0.020f32, 0.028f32),
            (0.38, 0.036, 0.056),
            (0.45, 0.034, 0.052),
            (0.51, 0.018, 0.025),
        ];
        let mut rings = Vec::with_capacity(stations.len());
        let cy = map_cabin_y(0.88, 0.74, design);
        let cz = side * map_cabin_w(0.90, design);
        for (idx, &(rx, hy, hz)) in stations.iter().enumerate() {
            let u = idx as f32 / (stations.len() - 1) as f32;
            let x = map_cabin_x(rx, design);
            let points = vec![
                Vec3::new(x, cy - hy, cz - hz),
                Vec3::new(x, cy, cz - hz * 1.1),
                Vec3::new(x, cy + hy, cz),
                Vec3::new(x, cy, cz + hz * 1.1),
                Vec3::new(x, cy - hy, cz + hz),
            ];
            let uvs = vec![[u, 0.0], [u, 0.25], [u, 0.50], [u, 0.75], [u, 1.0]];
            rings.push(LoftRing { points, uvs });
        }
        parts.push(build_loft(&rings, true, true, BODY_CREASE_RAD));
    }
    merge_meshes(&parts)
}

/// Builds dual center-exit metallic exhaust pipes protruding from the rear diffuser from `CarDesign`.
pub fn build_exhaust_tips_with_design(design: &CarDesign) -> Mesh {
    let mut parts = Vec::new();
    let s = design.aero.exhaust_radius_scale;
    let profile = [
        (0.032f32 * s, -0.10f32),
        (0.032 * s, 0.04),
        (0.046 * s, 0.045),
        (0.048 * s, -0.09),
    ];
    let base_pipe = build_lathe_z(&profile, 16, SHARP_CREASE_RAD);
    let rot = Quat::from_rotation_y(-PI * 0.5);
    let x_pos = design.body.x_min - 0.01;
    let z_off = design.aero.exhaust_spacing;
    for &z in &[-z_off, z_off] {
        parts.push(transform_mesh(
            &base_pipe,
            Transform::from_xyz(x_pos, 0.245, z).with_rotation(rot),
        ));
    }
    merge_meshes(&parts)
}

/// Builds the cambered carbon swan-neck rear wing blade + arched top-mount pylons from `CarDesign`.
pub fn build_swan_neck_wing_carbon_with_design(design: &CarDesign) -> Mesh {
    let a = &design.aero;
    let mut parts = Vec::new();

    let airfoil_raw = [
        (-0.18f32, 0.026f32),
        (-0.08, 0.019),
        (0.04, 0.019),
        (0.16, 0.008),
        (0.18, -0.009),
        (0.12, -0.020),
        (-0.02, -0.014),
        (-0.16, 0.006),
    ];
    let (st, ct) = a.wing_tilt_rad.sin_cos();
    let cx = a.wing_x;
    let cy = a.wing_y;
    let cs = a.wing_chord_scale;

    let span_fracs = [-1.0f32, -0.66, -0.33, 0.0, 0.33, 0.66, 1.0];
    let mut wing_rings = Vec::with_capacity(span_fracs.len());
    for (si, &zf) in span_fracs.iter().enumerate() {
        let u = si as f32 / (span_fracs.len() - 1) as f32;
        let z = zf * a.wing_half_span;
        let sweep_x = -0.045 * zf * zf;
        let arch_y = 0.018 * (1.0 - zf * zf);
        let mut points = Vec::with_capacity(airfoil_raw.len());
        let mut uvs = Vec::with_capacity(airfoil_raw.len());
        for (ai, &(dx, dy)) in airfoil_raw.iter().enumerate() {
            let sdx = dx * cs;
            let sdy = dy * cs;
            points.push(Vec3::new(
                cx + sweep_x + sdx * ct - sdy * st,
                cy + arch_y + sdx * st + sdy * ct,
                z,
            ));
            uvs.push([u, ai as f32 / (airfoil_raw.len() - 1) as f32]);
        }
        wing_rings.push(LoftRing { points, uvs });
    }
    parts.push(build_loft(&wing_rings, true, true, SHARP_CREASE_RAD));

    if a.swan_neck_pylons {
        let pylon_z = (a.wing_half_span * 0.36).min(0.42);
        let dx = a.wing_x - (-1.94);
        let dy = a.wing_y - 1.30;
        for &z in &[-pylon_z, pylon_z] {
            let pylon_spine = [
                (Vec3::new(-1.50 + dx * 0.5, 0.84, z), 0.052, 0.018),
                (
                    Vec3::new(-1.62 + dx * 0.7, 1.10 + dy * 0.5, z),
                    0.042,
                    0.017,
                ),
                (
                    Vec3::new(-1.74 + dx * 0.85, 1.30 + dy * 0.9, z),
                    0.034,
                    0.016,
                ),
                (Vec3::new(-1.84 + dx, 1.38 + dy, z), 0.030, 0.016),
                (Vec3::new(-1.93 + dx, 1.35 + dy, z), 0.028, 0.016),
                (Vec3::new(-1.94 + dx, 1.31 + dy, z), 0.032, 0.016),
            ];
            parts.push(build_rail_along_spine(&pylon_spine, SHARP_CREASE_RAD));
        }
    }

    merge_meshes(&parts)
}

/// Builds sculpted aerodynamic wing endplates from `CarDesign`.
pub fn build_wing_endplates_with_design(design: &CarDesign) -> Mesh {
    let a = &design.aero;
    let mut parts = Vec::new();
    let base_cx = -1.94f32;
    let base_cy = 1.30f32;
    let raw_xy = [
        (-2.18f32, 1.21f32),
        (-1.76, 1.18),
        (-1.70, 1.30),
        (-1.78, 1.40),
        (-2.14, 1.42),
        (-2.20, 1.32),
    ];
    let s = a.endplate_scale;
    let endplate_xy: Vec<(f32, f32)> = raw_xy
        .iter()
        .map(|&(x, y)| (a.wing_x + (x - base_cx) * s, a.wing_y + (y - base_cy) * s))
        .collect();
    let z_in = (a.wing_half_span - 0.005).max(0.2);
    let z_out = a.wing_half_span + 0.030;
    parts.push(build_extruded_polygon_z(
        &endplate_xy,
        -z_out,
        -z_in,
        SHARP_CREASE_RAD,
    ));
    parts.push(build_extruded_polygon_z(
        &endplate_xy,
        z_in,
        z_out,
        SHARP_CREASE_RAD,
    ));
    merge_meshes(&parts)
}

#[cfg(test)]
mod tests {
    use super::super::tests::assert_valid_mesh;
    use super::*;
    use sim::CarParams;

    #[test]
    fn aero_kit_feature_flags_toggle_mesh_vertex_counts() {
        let params = CarParams::default();
        let front_x = params.wheelbase * params.rear_weight_bias;
        let rear_x = -params.wheelbase * (1.0 - params.rear_weight_bias);

        let full = CarDesign::default();
        let full_mesh = build_aero_carbon_kit_with_design(front_x, rear_x, &full);
        assert_valid_mesh(&full_mesh, "aero_full");

        let mut stripped = CarDesign::default();
        stripped.aero.splitter_enabled = false;
        stripped.aero.dive_planes_enabled = false;
        stripped.aero.side_skirts_enabled = false;
        stripped.aero.diffuser_enabled = false;
        stripped.aero.quarter_intakes_enabled = false;
        stripped.aero.mirrors_enabled = false;
        let stripped_mesh = build_aero_carbon_kit_with_design(front_x, rear_x, &stripped);
        assert_valid_mesh(&stripped_mesh, "aero_stripped");

        assert!(
            stripped_mesh.count_vertices() < full_mesh.count_vertices(),
            "disabling aero parts should reduce vertex count"
        );
    }

    #[test]
    fn wing_pylons_toggle_and_ghost_wing_follow_design() {
        let params = CarParams::default();
        let front_x = params.wheelbase * params.rear_weight_bias;
        let rear_x = -params.wheelbase * (1.0 - params.rear_weight_bias);

        let mut no_pylons = CarDesign::default();
        no_pylons.aero.swan_neck_pylons = false;
        let blade_only = build_swan_neck_wing_carbon_with_design(&no_pylons);
        let with_pylons = build_swan_neck_wing_carbon_with_design(&CarDesign::default());
        assert_valid_mesh(&blade_only, "wing_blade_only");
        assert!(blade_only.count_vertices() < with_pylons.count_vertices());

        let mut no_wing = CarDesign::default();
        no_wing.aero.wing_enabled = false;
        let (_, _, ghost_wing) =
            super::super::build_ghost_meshes_with_design(front_x, rear_x, &no_wing);
        assert!(ghost_wing.is_none());
    }
}
