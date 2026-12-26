//! Sculpted GT Cup body shell, underbody floorpan, wheel wells, and front grille meshes.

use bevy::prelude::*;
use std::f32::consts::PI;

use super::mesh_builder::{LoftRing, RawMesh, build_extruded_polygon_z, build_loft, merge_meshes};
use super::models::spec::BodySpec;
use super::{
    BODY_CREASE_RAD, SHARP_CREASE_RAD, arch_cutout_y, plan_x_pullback, smooth_bump, smoothstep,
};

const Z_LOWER_KNOTS: [(f32, f32); 10] = [
    (-1.96, 0.74),
    (-1.82, 0.90),
    (-1.55, 1.00),
    (-1.07, 1.04),
    (-0.40, 0.95),
    (0.55, 0.94),
    (1.39, 0.99),
    (1.82, 0.94),
    (2.02, 0.84),
    (2.14, 0.66),
];

const Z_SHOULDER_KNOTS: [(f32, f32); 10] = [
    (-1.96, 0.70),
    (-1.82, 0.85),
    (-1.55, 0.94),
    (-1.07, 0.97),
    (-0.40, 0.89),
    (0.55, 0.88),
    (1.39, 0.92),
    (1.82, 0.86),
    (2.02, 0.76),
    (2.14, 0.60),
];

const Y_FENDER_KNOTS: [(f32, f32); 11] = [
    (-1.96, 0.70),
    (-1.82, 0.78),
    (-1.45, 0.83),
    (-1.07, 0.84),
    (-0.35, 0.78),
    (0.55, 0.76),
    (1.05, 0.78),
    (1.39, 0.77),
    (1.76, 0.66),
    (2.02, 0.50),
    (2.14, 0.36),
];

const Y_CENTER_KNOTS: [(f32, f32); 11] = [
    (-1.96, 0.70),
    (-1.82, 0.79),
    (-1.45, 0.82),
    (-1.07, 0.80),
    (-0.35, 0.78),
    (0.55, 0.75),
    (1.05, 0.72),
    (1.39, 0.69),
    (1.76, 0.57),
    (2.02, 0.45),
    (2.14, 0.35),
];

const Y_SILL_KNOTS: [(f32, f32); 6] = [
    (-1.96, 0.24),
    (-1.78, 0.17),
    (-1.45, 0.14),
    (1.75, 0.14),
    (2.04, 0.15),
    (2.14, 0.18),
];

/// Evaluates a Fritsch-Carlson monotone cubic Hermite spline through sorted `(x, y)` knots.
pub(super) fn sample_curve(knots: &[(f32, f32)], x: f32) -> f32 {
    let n = knots.len();
    if n == 0 {
        return 0.0;
    }
    if n == 1 || x <= knots[0].0 {
        return knots[0].1;
    }
    if x >= knots[n - 1].0 {
        return knots[n - 1].1;
    }

    let seg = knots.windows(2).position(|w| x <= w[1].0).unwrap_or(n - 2);

    let mut slopes = [0.0f32; 16];
    let mut tangents = [0.0f32; 16];
    for k in 0..(n - 1) {
        let dx = (knots[k + 1].0 - knots[k].0).max(1e-6);
        slopes[k] = (knots[k + 1].1 - knots[k].1) / dx;
    }
    tangents[0] = slopes[0];
    tangents[n - 1] = slopes[n - 2];
    for k in 1..(n - 1) {
        let d0 = slopes[k - 1];
        let d1 = slopes[k];
        if d0 * d1 <= 0.0 {
            tangents[k] = 0.0;
        } else {
            tangents[k] = f32::midpoint(d0, d1);
        }
    }
    for k in 0..(n - 1) {
        let d = slopes[k];
        if d.abs() < 1e-6 {
            tangents[k] = 0.0;
            tangents[k + 1] = 0.0;
        } else {
            let a = tangents[k] / d;
            let b = tangents[k + 1] / d;
            let r = a.hypot(b);
            if r > 3.0 {
                let s = 3.0 / r;
                tangents[k] = s * a * d;
                tangents[k + 1] = s * b * d;
            }
        }
    }

    let (x0, y0) = knots[seg];
    let (x1, y1) = knots[seg + 1];
    let h = (x1 - x0).max(1e-6);
    let t = ((x - x0) / h).clamp(0.0, 1.0);
    let t2 = t * t;
    let t3 = t2 * t;
    let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
    let h10 = t3 - 2.0 * t2 + t;
    let h01 = -2.0 * t3 + 3.0 * t2;
    let h11 = t3 - t2;

    h00 * y0 + h10 * h * tangents[seg] + h01 * y1 + h11 * h * tangents[seg + 1]
}

/// Returns the planted lower-body half-width at longitudinal station `x`.
pub(super) fn lower_half_width_at(x: f32) -> f32 {
    sample_curve(&Z_LOWER_KNOTS, x)
}

fn build_body_stations(front_x: f32, rear_x: f32, b: &BodySpec) -> Vec<f32> {
    let mut xs = Vec::with_capacity(42);
    let rear_arch_start = rear_x - b.rear_arch_radius - 0.025;
    let rear_arch_end = rear_x + b.rear_arch_radius + 0.025;
    let front_arch_start = front_x - b.front_arch_radius - 0.025;
    let front_arch_end = front_x + b.front_arch_radius + 0.025;

    let tail_candidates = [
        b.x_min,
        b.x_min + 0.035,
        b.x_min + 0.10,
        b.x_min + 0.20,
        b.x_min + 0.34,
        b.x_min + 0.48,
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

    // Sloping nose & front bumper.
    let nose_candidates = [
        b.x_max - 0.32,
        b.x_max - 0.24,
        b.x_max - 0.16,
        b.x_max - 0.10,
        b.x_max - 0.05,
        b.x_max - 0.02,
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
    b: &BodySpec,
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

fn build_body_ring(x: f32, front_x: f32, rear_x: f32, b: &BodySpec) -> LoftRing {
    let sill_y = sample_curve(&Y_SILL_KNOTS, x);
    let arch_y = arch_cutout_y(x, front_x, rear_x, b);
    let y_bottom = sill_y.max(arch_y);

    let z_low = sample_curve(&Z_LOWER_KNOTS, x);
    let z_sh = sample_curve(&Z_SHOULDER_KNOTS, x);
    let y_fender = sample_curve(&Y_FENDER_KNOTS, x).max(y_bottom + 0.07);
    let y_center = sample_curve(&Y_CENTER_KNOTS, x).max(y_bottom + 0.06);

    let rear_arch_end = rear_x + b.rear_arch_radius + 0.025;
    let front_arch_start = front_x - b.front_arch_radius - 0.025;
    let door_mask = smoothstep(rear_arch_end, rear_arch_end + 0.16, x)
        * (1.0 - smoothstep(front_arch_start - 0.16, front_arch_start, x));

    let rear_t = smoothstep(b.x_min + 0.40, b.x_min, x);
    let nose_t = smoothstep(b.x_max - 0.22, b.x_max, x);
    let is_end_cap = (x - b.x_min).abs() < 1e-4 || (x - b.x_max).abs() < 1e-4;
    let cap_z_scale = if is_end_cap { 0.94 } else { 1.0 };

    let front_mask = smoothstep(0.65, 1.15, x) * (1.0 - smoothstep(b.x_max - 0.14, b.x_max, x));
    let ducktail_lift = 0.028 * smooth_bump(x, -1.82, 0.22);

    let mut right_pts: Vec<(Vec3, bool)> = Vec::with_capacity(18);

    // Flank cross-section with authentic GT3 tumblehome (wider lower body, sleek narrower shoulder).
    let flank_t = [0.0f32, 0.18, 0.38, 0.60, 0.80, 0.93, 1.0];
    for &t in &flank_t {
        let y_raw = y_bottom + (y_fender - y_bottom) * t;
        let y = if is_end_cap {
            let y_mid = f32::midpoint(y_bottom, y_fender);
            y_mid + (y_raw - y_mid) * 0.92
        } else {
            y_raw
        };
        let base_z = z_low + (z_sh - z_low) * t;
        let convex = 0.020 * (t * PI).sin() * (1.0 - 0.5 * nose_t);
        let door_channel = -0.022 * smooth_bump(t, 0.25, 0.20) * door_mask;
        let z = (base_z + convex + door_channel) * cap_z_scale;

        let mut px = plan_x_pullback(x, (z / z_low.max(0.1)).clamp(0.0, 1.05), b);
        px += 0.11 * rear_t * (1.0 - smoothstep(0.0, 0.65, t));
        px -= 0.04 * nose_t * (2.0 * t - 1.0).powi(2);
        right_pts.push((Vec3::new(px, y, z), false));
    }

    // Smooth deck cross-section blending outer fender ridge into recessed center hood / rear deck.
    let deck_z_fracs = [0.94f32, 0.86, 0.76, 0.64, 0.52, 0.40, 0.26, 0.13, 0.0];
    for &zf in &deck_z_fracs {
        let z = z_sh * zf * cap_z_scale;
        let fender_mix = smoothstep(0.40, 0.74, zf);
        let base_y = y_center + (y_fender - y_center) * fender_mix;
        let fender_crown = 0.014 * smooth_bump(zf, 0.76, 0.22) * front_mask;
        let ducktail_notch = 1.0 - 0.55 * smooth_bump(zf, 0.0, 0.22);
        let ducktail = ducktail_lift * (1.0 - zf * zf) * ducktail_notch;
        let y = base_y + fender_crown + ducktail;

        let mut px = plan_x_pullback(x, zf, b);
        px -= 0.025 * nose_t;
        right_pts.push((Vec3::new(px, y, z), true));
    }

    let half_count = right_pts.len() - 1;
    let mut points = Vec::with_capacity(half_count * 2 + 1);
    let mut uvs = Vec::with_capacity(half_count * 2 + 1);

    for &(rp, is_deck) in right_pts.iter().take(half_count) {
        let lp = Vec3::new(rp.x, rp.y, -rp.z);
        points.push(lp);
        uvs.push(body_uv(x, lp.y, lp.z, z_sh, y_fender, is_deck, b));
    }
    let (cp, c_deck) = right_pts[half_count];
    points.push(cp);
    uvs.push(body_uv(x, cp.y, 0.0, z_sh, y_fender, c_deck, b));
    for &(rp, is_deck) in right_pts.iter().take(half_count).rev() {
        points.push(rp);
        uvs.push(body_uv(x, rp.y, rp.z, z_sh, y_fender, is_deck, b));
    }

    LoftRing { points, uvs }
}

/// Builds the main sculpted GT Cup body shell from `BodySpec`.
pub fn build_body_shell_with_spec(front_x: f32, rear_x: f32, b: &BodySpec) -> Mesh {
    let stations = build_body_stations(front_x, rear_x, b);
    let rings = stations
        .iter()
        .map(|&x| build_body_ring(x, front_x, rear_x, b))
        .collect::<Vec<_>>();
    build_loft(&rings, true, true, BODY_CREASE_RAD)
}

/// Builds dark underbody floorpan, inner wheel-well liners, and nose grille recess from `BodySpec`.
pub fn build_underbody_and_wheel_wells_with_spec(front_x: f32, rear_x: f32, b: &BodySpec) -> Mesh {
    let mut parts = Vec::new();

    let x_back = b.x_min + 0.16;
    let x_front = b.x_max - 0.24;
    let y_bot = (b.sill_height - 0.01).max(0.07);
    let floor_hw = (b.waist_half_width - 0.30).max(0.45);
    parts.push(build_extruded_polygon_z(
        &[
            (x_back, y_bot),
            (x_front, y_bot),
            (x_front - 0.04, 0.38),
            (x_back + 0.06, 0.52),
        ],
        -floor_hw,
        floor_hw,
        SHARP_CREASE_RAD,
    ));

    let grille_hw = 0.48;
    parts.push(build_curved_front_grille(
        -grille_hw,
        grille_hw,
        b.sill_height + 0.01,
        b.sill_height + 0.13,
        b.x_max - 0.14,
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

/// Builds subtle dark carbon fender-arch trim lips around the 4 wheel openings from `BodySpec`.
pub fn build_fender_arch_lips_with_spec(front_x: f32, rear_x: f32, b: &BodySpec) -> Mesh {
    let mut parts = Vec::new();

    let front_outer_z = lower_half_width_at(front_x) - 0.012;
    let rear_outer_z = lower_half_width_at(rear_x) - 0.012;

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_curve_hits_knots_and_remains_monotone() {
        let knots = [(0.0f32, 1.0f32), (1.0, 2.0), (2.0, 2.0), (3.0, 0.5)];
        assert!((sample_curve(&knots, -1.0) - 1.0).abs() < 1e-6);
        assert!((sample_curve(&knots, 4.0) - 0.5).abs() < 1e-6);
        for &(kx, ky) in &knots {
            assert!((sample_curve(&knots, kx) - ky).abs() < 1e-5);
        }
        let mut prev = sample_curve(&knots, 0.0);
        for i in 1..=20 {
            let v = sample_curve(&knots, i as f32 * 0.05);
            assert!(v.is_finite());
            assert!(v >= prev - 1e-5 && v <= 2.0 + 1e-5);
            prev = v;
        }
    }
}
