//! Procedural front splitter, dive planes, side skirts, diffuser, and rear wing meshes.

use bevy::prelude::*;

use super::cabin::{build_rail_along_spine, map_cabin_w, map_cabin_x, map_cabin_y};
use super::mesh_builder::{LoftRing, RawMesh, build_extruded_polygon_z, build_loft, merge_meshes};
use super::models::spec::{AeroSpec, BodySpec, CabinSpec, CarModelSpec};
use super::{BODY_CREASE_RAD, SHARP_CREASE_RAD, smoothstep};

fn build_front_splitter(b: &BodySpec, a: &AeroSpec, width_delta: f32) -> Mesh {
    let x_start = b.x_max - 0.42;
    let x_tip = b.x_max + a.splitter_overhang;
    let splitter_xs = [x_start, x_start + 0.15, x_start + 0.28, x_tip - 0.05, x_tip];
    let mut splitter_rings = Vec::with_capacity(splitter_xs.len());
    let sill_drop = b.sill_height - 0.14;

    for (idx, &x) in splitter_xs.iter().enumerate() {
        let u = idx as f32 / (splitter_xs.len() - 1) as f32;
        let t = smoothstep(x_start, x_tip, x);
        let hw = (0.94 + width_delta) - 0.20 * t.powf(1.6);
        let z_vals = [-hw, -hw, -hw * 0.5, 0.0, hw * 0.5, hw, hw];
        let mut points = Vec::with_capacity(z_vals.len());
        let mut uvs = Vec::with_capacity(z_vals.len());
        for (zi, &z) in z_vals.iter().enumerate() {
            let zf = (z / hw.max(0.1)).abs();
            let px = x - 0.18 * zf.powf(2.1) * t;
            let py = if zi == 0 || zi == z_vals.len() - 1 {
                (0.110 + sill_drop).max(0.05)
            } else {
                (0.145 + sill_drop).max(0.08)
            };
            points.push(Vec3::new(px, py, z));
            uvs.push([u, zi as f32 / (z_vals.len() - 1) as f32]);
        }
        splitter_rings.push(LoftRing { points, uvs });
    }
    build_loft(&splitter_rings, true, true, SHARP_CREASE_RAD)
}

fn push_front_bumper_intake_and_curtains(b: &BodySpec, parts: &mut Vec<Mesh>) {
    let dx = b.x_max - 2.14;
    let segs = 10;
    let mut raw = RawMesh::default();
    let mut rings = Vec::with_capacity(segs + 1);
    let hw = 0.44;
    for i in 0..=segs {
        let t = i as f32 / segs as f32;
        let z = -hw + t * 2.0 * hw;
        let zf = (z / hw).abs();
        let x_front = 2.105 + dx - 0.11 * zf.powf(2.0);
        let x_back = x_front - 0.06;
        let y0 = 0.155 + 0.025 * zf * zf;
        let y1 = 0.310 - 0.035 * zf * zf;
        let a = raw.push_vertex(Vec3::new(x_back, y0, z), [t, 0.0]);
        let b_pt = raw.push_vertex(Vec3::new(x_back, y1, z), [t, 0.5]);
        let c = raw.push_vertex(Vec3::new(x_front, y1, z), [t, 0.75]);
        let d = raw.push_vertex(Vec3::new(x_front, y0, z), [t, 1.0]);
        rings.push([a, b_pt, c, d]);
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
    parts.push(raw.build_creased(SHARP_CREASE_RAD));

    for &side in &[-1.0f32, 1.0f32] {
        let (z0, z1) = if side > 0.0 {
            (0.56, 0.60)
        } else {
            (-0.60, -0.56)
        };
        parts.push(build_extruded_polygon_z(
            &[
                (1.98 + dx, 0.145),
                (2.04 + dx, 0.155),
                (2.01 + dx, 0.345),
                (1.95 + dx, 0.335),
            ],
            z0,
            z1,
            SHARP_CREASE_RAD,
        ));
    }
}

fn push_side_skirts(front_x: f32, rear_x: f32, b: &BodySpec, parts: &mut Vec<Mesh>) {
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

fn push_rear_diffuser(b: &BodySpec, a: &AeroSpec, parts: &mut Vec<Mesh>) {
    let dx = b.x_min - (-1.96);
    let diff_hw = 0.64;
    parts.push(build_extruded_polygon_z(
        &[
            (-1.85 + dx, 0.13),
            (-1.56 + dx, 0.14),
            (-1.58 + dx, 0.265),
            (-1.83 + dx, 0.265),
        ],
        -diff_hw,
        diff_hw,
        SHARP_CREASE_RAD,
    ));
    let strake_pairs = a.diffuser_strake_pairs;
    for pair in 0..strake_pairs {
        let z_pos = if strake_pairs == 2 {
            if pair == 0 { 0.15 } else { 0.30 }
        } else {
            let frac = (pair + 1) as f32 / (strake_pairs + 1) as f32;
            frac * (diff_hw - 0.08)
        };
        for &z in &[-z_pos, z_pos] {
            parts.push(build_extruded_polygon_z(
                &[
                    (-1.86 + dx, 0.125),
                    (-1.60 + dx, 0.135),
                    (-1.60 + dx, 0.26),
                    (-1.84 + dx, 0.26),
                ],
                z - 0.014,
                z + 0.014,
                SHARP_CREASE_RAD,
            ));
        }
    }
}

fn push_quarter_intake_scoops(b: &BodySpec, parts: &mut Vec<Mesh>) {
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

fn push_mirror_stalks(body: &BodySpec, cabin: &CabinSpec, parts: &mut Vec<Mesh>) {
    for &side in &[-1.0f32, 1.0f32] {
        let stalk = [
            (
                Vec3::new(
                    map_cabin_x(0.42, cabin),
                    map_cabin_y(0.82, 0.74, body, cabin),
                    side * map_cabin_w(0.75, cabin),
                ),
                0.014,
                0.018,
            ),
            (
                Vec3::new(
                    map_cabin_x(0.40, cabin),
                    map_cabin_y(0.87, 0.74, body, cabin),
                    side * map_cabin_w(0.88, cabin),
                ),
                0.014,
                0.018,
            ),
        ];
        parts.push(build_rail_along_spine(&stalk, SHARP_CREASE_RAD));
    }
}

/// Builds the matte carbon aero kit from `CarModelSpec`: splitter, dive planes, side skirts,
/// rear diffuser, quarter-intake scoops, and mirror stalks.
pub fn build_aero_carbon_kit_with_spec(front_x: f32, rear_x: f32, spec: &CarModelSpec) -> Mesh {
    let a = &spec.aero;
    let b = &spec.body;
    let mut parts = Vec::new();
    let width_delta = b.waist_half_width - 0.96;

    if a.splitter_enabled {
        parts.push(build_front_splitter(b, a, width_delta));
    }
    push_front_bumper_intake_and_curtains(b, &mut parts);
    if a.side_skirts_enabled {
        push_side_skirts(front_x, rear_x, b, &mut parts);
    }
    if a.diffuser_enabled {
        push_rear_diffuser(b, a, &mut parts);
    }
    if a.quarter_intakes_enabled {
        push_quarter_intake_scoops(b, &mut parts);
    }
    if a.mirrors_enabled {
        push_mirror_stalks(b, &spec.cabin, &mut parts);
    }

    merge_meshes(&parts)
}

/// Builds sculpted aerodynamic side mirror housings from `BodySpec` and `CabinSpec`.
pub fn build_side_mirror_caps_with_spec(body: &BodySpec, cabin: &CabinSpec) -> Mesh {
    let mut parts = Vec::new();
    for &side in &[-1.0f32, 1.0f32] {
        let stations = [
            (0.32f32, 0.020f32, 0.028f32),
            (0.38, 0.036, 0.056),
            (0.45, 0.034, 0.052),
            (0.51, 0.018, 0.025),
        ];
        let mut rings = Vec::with_capacity(stations.len());
        let cy = map_cabin_y(0.88, 0.74, body, cabin);
        let cz = side * map_cabin_w(0.90, cabin);
        for (idx, &(rx, hy, hz)) in stations.iter().enumerate() {
            let u = idx as f32 / (stations.len() - 1) as f32;
            let x = map_cabin_x(rx, cabin);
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

/// Builds twin wide-spaced trapezoidal metallic exhaust tips integrated into the rear diffuser.
pub fn build_exhaust_tips_with_spec(body: &BodySpec, aero: &AeroSpec) -> Mesh {
    let mut parts = Vec::new();
    let s = aero.exhaust_radius_scale;
    let hw_top = 0.068 * s;
    let hw_bot = 0.056 * s;
    let hh = 0.032 * s;
    let x_back = body.x_min + 0.04;
    let x_front = body.x_min + 0.22;
    let y_mid = 0.195;
    let z_off = aero.exhaust_spacing;

    for &side in &[-1.0f32, 1.0f32] {
        let zc = side * z_off;
        let rings = [
            LoftRing {
                points: vec![
                    Vec3::new(x_front, y_mid - hh, zc - hw_bot),
                    Vec3::new(x_front, y_mid + hh, zc - hw_top),
                    Vec3::new(x_front, y_mid + hh, zc + hw_top),
                    Vec3::new(x_front, y_mid - hh, zc + hw_bot),
                ],
                uvs: vec![[0.0, 0.0], [0.0, 0.33], [0.0, 0.66], [0.0, 1.0]],
            },
            LoftRing {
                points: vec![
                    Vec3::new(x_back, y_mid - hh, zc - hw_bot),
                    Vec3::new(x_back, y_mid + hh, zc - hw_top),
                    Vec3::new(x_back, y_mid + hh, zc + hw_top),
                    Vec3::new(x_back, y_mid - hh, zc + hw_bot),
                ],
                uvs: vec![[1.0, 0.0], [1.0, 0.33], [1.0, 0.66], [1.0, 1.0]],
            },
        ];
        parts.push(build_loft(&rings, true, true, SHARP_CREASE_RAD));
    }
    merge_meshes(&parts)
}

/// Builds the cambered carbon swan-neck rear wing blade + arched top-mount pylons from `AeroSpec`.
pub fn build_swan_neck_wing_carbon_with_spec(a: &AeroSpec) -> Mesh {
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

/// Builds sculpted aerodynamic wing endplates from `AeroSpec`.
pub fn build_wing_endplates_with_spec(a: &AeroSpec) -> Mesh {
    let mut parts = Vec::new();
    let base_cx = -1.90f32;
    let base_cy = 1.24f32;
    let raw_xy = [
        (-2.14f32, 1.15f32),
        (-1.72, 1.12),
        (-1.66, 1.24),
        (-1.74, 1.34),
        (-2.10, 1.36),
        (-2.16, 1.26),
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

        let full = CarModelSpec::elena_gt3_cup();
        let full_mesh = build_aero_carbon_kit_with_spec(front_x, rear_x, &full);
        assert_valid_mesh(&full_mesh, "aero_full");

        let mut stripped = CarModelSpec::elena_gt3_cup();
        stripped.aero.splitter_enabled = false;
        stripped.aero.dive_planes_enabled = false;
        stripped.aero.side_skirts_enabled = false;
        stripped.aero.diffuser_enabled = false;
        stripped.aero.quarter_intakes_enabled = false;
        stripped.aero.mirrors_enabled = false;
        let stripped_mesh = build_aero_carbon_kit_with_spec(front_x, rear_x, &stripped);
        assert_valid_mesh(&stripped_mesh, "aero_stripped");

        assert!(
            stripped_mesh.count_vertices() < full_mesh.count_vertices(),
            "disabling aero parts should reduce vertex count"
        );
    }

    #[test]
    fn wing_pylons_toggle_and_ghost_wing_follow_spec() {
        let params = CarParams::default();
        let front_x = params.wheelbase * params.rear_weight_bias;
        let rear_x = -params.wheelbase * (1.0 - params.rear_weight_bias);

        let mut no_pylons = CarModelSpec::elena_gt3_cup();
        no_pylons.aero.swan_neck_pylons = false;
        let blade_only = build_swan_neck_wing_carbon_with_spec(&no_pylons.aero);
        let with_pylons =
            build_swan_neck_wing_carbon_with_spec(&CarModelSpec::elena_gt3_cup().aero);
        assert_valid_mesh(&blade_only, "wing_blade_only");
        assert!(blade_only.count_vertices() < with_pylons.count_vertices());

        let (_, _, ghost_wing) = super::super::build_ghost_meshes_with_design(
            front_x,
            rear_x,
            &super::super::super::design::CarDesign::default(),
        );
        assert!(ghost_wing.is_some());
    }
}
