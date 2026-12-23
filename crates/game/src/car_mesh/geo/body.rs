//! Sculpted GT Cup body shell, underbody floorpan, wheel wells, and front grille meshes.

use bevy::prelude::*;
use std::f32::consts::PI;

use super::super::design::{BodyDesign, CarDesign};
use super::mesh_builder::{LoftRing, RawMesh, build_extruded_polygon_z, build_loft, merge_meshes};
use super::{
    BODY_CREASE_RAD, SHARP_CREASE_RAD, arch_cutout_y, half_width_at, plan_x_pullback,
    shoulder_y_at, sill_height_at, smooth_bump, smoothstep,
};

fn build_body_stations(front_x: f32, rear_x: f32, b: &BodyDesign) -> Vec<f32> {
    let mut xs = Vec::with_capacity(38);
    let rear_arch_start = rear_x - b.rear_arch_radius - 0.025;
    let rear_arch_end = rear_x + b.rear_arch_radius + 0.025;
    let front_arch_start = front_x - b.front_arch_radius - 0.025;
    let front_arch_end = front_x + b.front_arch_radius + 0.025;

    let tail_candidates = [
        b.x_min,
        b.x_min + 0.04,
        b.x_min + 0.14,
        b.x_min + 0.28,
        b.x_min + 0.46,
    ];
    for &tx in &tail_candidates {
        if tx < rear_arch_start - 0.015 {
            xs.push(tx);
        }
    }
    if xs.is_empty() {
        xs.push(b.x_min.min(rear_arch_start - 0.05));
    }

    // Rear wheel arch perimeter.
    xs.push(rear_arch_start);
    for k in 0..=8 {
        let angle = (k as f32 / 8.0) * PI;
        xs.push(rear_x - b.rear_arch_radius * angle.cos());
    }
    xs.push(rear_arch_end);

    // Door / rocker waist.
    for &wx in &[-0.48f32, -0.18, 0.14, 0.46, 0.74] {
        if wx > rear_arch_end + 0.02 && wx < front_arch_start - 0.02 {
            xs.push(wx);
        }
    }

    // Front wheel arch perimeter.
    xs.push(front_arch_start);
    for k in 0..=8 {
        let angle = (k as f32 / 8.0) * PI;
        xs.push(front_x - b.front_arch_radius * angle.cos());
    }
    xs.push(front_arch_end);

    // Sloping nose & front bumper (high resolution for smooth 911 fender barrels & nose).
    let nose_candidates = [
        b.x_max - 0.50,
        b.x_max - 0.42,
        b.x_max - 0.34,
        b.x_max - 0.26,
        b.x_max - 0.18,
        b.x_max - 0.11,
        b.x_max - 0.05,
        b.x_max,
    ];
    let nose_start_count = xs.len();
    for &nx in &nose_candidates {
        if nx > front_arch_end + 0.015 {
            xs.push(nx);
        }
    }
    if xs.len() == nose_start_count {
        xs.push(b.x_max.max(front_arch_end + 0.05));
    }
    xs
}

fn body_uv(
    x: f32,
    y: f32,
    z: f32,
    z_shoulder: f32,
    y_shoulder: f32,
    is_deck: bool,
    b: &BodyDesign,
) -> [f32; 2] {
    let u = ((x - b.x_min) / (b.x_max - b.x_min).max(1e-4)).clamp(0.0, 1.0);
    let v_half = if is_deck {
        0.22 * (z.abs() / z_shoulder.max(0.15)).clamp(0.0, 1.0)
    } else {
        0.22 + 0.28 * ((y_shoulder - y).max(0.0) / 0.70).clamp(0.0, 1.0)
    };
    let v = if z >= 0.0 {
        0.50 + v_half
    } else {
        0.50 - v_half
    };
    [u, v]
}

/// Builds the main sculpted GT Cup body shell from `CarDesign`.
pub fn build_body_shell_with_design(front_x: f32, rear_x: f32, design: &CarDesign) -> Mesh {
    let b = &design.body;
    let stations = build_body_stations(front_x, rear_x, b);
    let mut rings = Vec::with_capacity(stations.len());

    for &x in &stations {
        let sill_y = sill_height_at(x, b);
        let arch_y = arch_cutout_y(x, front_x, rear_x, b);
        let y_bottom = sill_y.max(arch_y);
        let z_sh = half_width_at(x, front_x, rear_x, b);
        let y_sh = shoulder_y_at(x, front_x, rear_x, b).max(y_bottom + 0.08);

        let in_arch = arch_y > sill_y + 0.02;
        let sill_tuck = if in_arch { 0.0 } else { 0.045 };
        let nose_tuck = smoothstep(b.x_max - 0.40, b.x_max, x) * 0.05;

        let fender_crest_mask =
            smoothstep(0.62, 1.25, x) * (1.0 - smoothstep(b.x_max - 0.24, b.x_max - 0.02, x));
        let rear_deck_camber = 0.035 * smoothstep(-1.10, b.x_min + 0.18, x);
        let ducktail_lift = b.ducktail_kick * smooth_bump(x, b.x_min + 0.09, 0.24);

        let mut right_pts: Vec<(Vec3, bool)> = Vec::with_capacity(14);

        let flank_t = [0.0f32, 0.34, 0.68, 1.0];
        for &t in &flank_t {
            let y = y_bottom + (y_sh - y_bottom) * t;
            let barrel = b.flank_barrel
                * (t * PI).sin()
                * (1.0 - 0.5 * smoothstep(b.x_max - 0.30, b.x_max, x));
            let bottom_inward = (1.0 - t) * (sill_tuck + nose_tuck);
            let z = z_sh + barrel - bottom_inward;
            let px = plan_x_pullback(x, (z / z_sh).clamp(0.0, 1.05), b);
            right_pts.push((Vec3::new(px, y, z), false));
        }

        // High-resolution deck cross-section (10 stations from outer shoulder to centerline)
        // for smooth 911 rounded fender barrels and recessed center frunk hood.
        let deck_z_fracs = [0.92f32, 0.82, 0.72, 0.62, 0.52, 0.42, 0.32, 0.22, 0.11, 0.0];
        for &zf in &deck_z_fracs {
            let z = z_sh * zf;
            let center_ducktail = ducktail_lift * (1.0 - zf * zf);
            let base_camber = 0.036 * (1.0 - zf * zf) + rear_deck_camber * (1.0 - 0.4 * zf);
            let fender_barrel = 0.072 * smooth_bump(zf, 0.74, 0.26) * fender_crest_mask;
            let hood_recess = -0.044 * (1.0 - smoothstep(0.30, 0.56, zf)) * fender_crest_mask;
            let crown = base_camber + fender_barrel + hood_recess + center_ducktail;
            let nose_round = smoothstep(b.x_max - 0.18, b.x_max, x);
            let y = y_sh + crown * (1.0 - 0.78 * nose_round);
            let px = plan_x_pullback(x, zf, b);
            right_pts.push((Vec3::new(px, y, z), true));
        }

        let half_count = right_pts.len() - 1;
        let mut points = Vec::with_capacity(half_count * 2 + 1);
        let mut uvs = Vec::with_capacity(half_count * 2 + 1);

        for &(rp, is_deck) in right_pts.iter().take(half_count) {
            let lp = Vec3::new(rp.x, rp.y, -rp.z);
            points.push(lp);
            uvs.push(body_uv(x, lp.y, lp.z, z_sh, y_sh, is_deck, b));
        }
        let (cp, c_deck) = right_pts[half_count];
        points.push(cp);
        uvs.push(body_uv(x, cp.y, 0.0, z_sh, y_sh, c_deck, b));
        for &(rp, is_deck) in right_pts.iter().take(half_count).rev() {
            points.push(rp);
            uvs.push(body_uv(x, rp.y, rp.z, z_sh, y_sh, is_deck, b));
        }

        rings.push(LoftRing { points, uvs });
    }

    build_loft(&rings, true, true, BODY_CREASE_RAD)
}

/// Builds dark underbody floorpan, inner wheel-well liners, and nose grille recess from `CarDesign`.
pub fn build_underbody_and_wheel_wells_with_design(
    front_x: f32,
    rear_x: f32,
    design: &CarDesign,
) -> Mesh {
    let b = &design.body;
    let mut parts = Vec::new();

    let x_back = b.x_min + 0.12;
    let x_front = b.x_max - 0.26;
    let y_bot = (b.sill_height - 0.01).max(0.07);
    let floor_hw = (b.waist_half_width - 0.30).max(0.45);
    parts.push(build_extruded_polygon_z(
        &[
            (x_back, y_bot),
            (x_front, y_bot),
            (x_front - 0.04, 0.40),
            (x_back + 0.06, 0.54),
        ],
        -floor_hw,
        floor_hw,
        SHARP_CREASE_RAD,
    ));

    let grille_hw = (b.waist_half_width - 0.42).max(0.32);
    parts.push(build_curved_front_grille(
        -grille_hw,
        grille_hw,
        b.sill_height + 0.01,
        b.sill_height + 0.14,
        b.x_max - 0.15,
    ));

    let liner_out = (b.waist_half_width - 0.16).max(0.55);
    let liner_in = (liner_out - 0.18).max(0.35);
    for &(cx, r) in &[(front_x, b.front_arch_radius), (rear_x, b.rear_arch_radius)] {
        let arch_poly = build_arch_housing_poly(cx, r - 0.005, b.wheel_center_y, b.sill_height);
        parts.push(build_extruded_polygon_z(
            &arch_poly,
            -liner_out,
            -liner_in,
            SHARP_CREASE_RAD,
        ));
        parts.push(build_extruded_polygon_z(
            &arch_poly,
            liner_in,
            liner_out,
            SHARP_CREASE_RAD,
        ));
    }

    merge_meshes(&parts)
}

fn build_curved_front_grille(z0: f32, z1: f32, y0: f32, y1: f32, center_x: f32) -> Mesh {
    let segs = 8;
    let mut raw = RawMesh::default();
    let mut rings = Vec::with_capacity(segs + 1);
    let half_w = (z1 - z0) * 0.5;
    for i in 0..=segs {
        let t = i as f32 / segs as f32;
        let z = z0 + t * (z1 - z0);
        let zf = (z / half_w.max(0.01)).abs();
        let x_front = center_x - 0.10 * zf * zf;
        let x_back = x_front - 0.08;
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

fn build_arch_housing_poly(cx: f32, r: f32, wheel_y: f32, sill_h: f32) -> Vec<(f32, f32)> {
    let mut pts = Vec::new();
    let steps = 8;
    pts.push((cx - r, sill_h));
    for k in 0..=steps {
        let a = PI * (1.0 - k as f32 / steps as f32);
        pts.push((cx + r * a.cos(), wheel_y + r * a.sin()));
    }
    pts.push((cx + r, sill_h));
    pts
}

/// Builds subtle dark carbon fender-arch trim lips around the 4 wheel openings from `CarDesign`.
pub fn build_fender_arch_lips_with_design(front_x: f32, rear_x: f32, design: &CarDesign) -> Mesh {
    let b = &design.body;
    let mut parts = Vec::new();

    let front_outer_z = half_width_at(front_x, front_x, rear_x, b) - 0.015;
    let rear_outer_z = half_width_at(rear_x, front_x, rear_x, b) - 0.015;

    for &(cx, r, outer_z_base) in &[
        (front_x, b.front_arch_radius, front_outer_z),
        (rear_x, b.rear_arch_radius, rear_outer_z),
    ] {
        for &side in &[-1.0f32, 1.0f32] {
            let steps = 12;
            let mut rings = Vec::with_capacity(steps + 1);
            let inner_r = r - 0.008;
            let outer_r = r + 0.024;
            for k in 0..=steps {
                let a = PI * (1.0 - k as f32 / steps as f32);
                let cos_a = a.cos();
                let sin_a = a.sin();
                let x_in = cx + inner_r * cos_a;
                let y_in = (b.wheel_center_y + inner_r * sin_a).max(b.sill_height + 0.01);
                let x_out = cx + outer_r * cos_a;
                let y_out = (b.wheel_center_y + outer_r * sin_a).max(b.sill_height + 0.01);

                let z_in = side * (outer_z_base - 0.045);
                let z_lip = side * (outer_z_base + 0.008);
                let z_body = side * (outer_z_base - 0.015);
                let u = k as f32 / steps as f32;

                let pts = if side > 0.0 {
                    vec![
                        Vec3::new(x_in, y_in, z_in),
                        Vec3::new(x_in, y_in, z_lip),
                        Vec3::new(x_out, y_out, z_lip),
                        Vec3::new(x_out, y_out, z_body),
                    ]
                } else {
                    vec![
                        Vec3::new(x_out, y_out, z_body),
                        Vec3::new(x_out, y_out, z_lip),
                        Vec3::new(x_in, y_in, z_lip),
                        Vec3::new(x_in, y_in, z_in),
                    ]
                };
                rings.push(LoftRing {
                    points: pts,
                    uvs: vec![[u, 0.0], [u, 0.33], [u, 0.66], [u, 1.0]],
                });
            }
            parts.push(build_loft(&rings, true, true, SHARP_CREASE_RAD));
        }
    }

    merge_meshes(&parts)
}
