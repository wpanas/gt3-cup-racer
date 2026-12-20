use bevy::prelude::*;
use std::f32::consts::PI;

use super::design::{BodyDesign, CarDesign};
use super::mesh_builder::{
    LoftRing, RawMesh, build_extruded_polygon_z, build_lathe_z, build_loft, merge_meshes,
};

pub const BODY_X_MIN: f32 = -2.18;
pub const BODY_X_MAX: f32 = 2.30;
pub const FRONT_ARCH_RADIUS: f32 = 0.41;
pub const REAR_ARCH_RADIUS: f32 = 0.42;
pub const WHEEL_CENTER_Y: f32 = 0.34;

const BODY_CREASE_RAD: f32 = 0.75; // ~43 deg: smooth clearcoat panels, crisp feature edges
const SHARP_CREASE_RAD: f32 = 0.55; // ~31 deg: sharp aero edges

/// Smooth Hermite interpolation in `[0, 1]`.
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let denom = edge1 - edge0;
    if denom.abs() < 1e-6 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / denom).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Evaluates smooth piecewise-cubic bump centered at `center` with half-width `radius`.
fn smooth_bump(x: f32, center: f32, radius: f32) -> f32 {
    let d = ((x - center).abs() / radius.max(1e-4)).clamp(0.0, 1.0);
    let u = 1.0 - d;
    u * u * (3.0 - 2.0 * u)
}

fn sill_height_at(x: f32, b: &BodyDesign) -> f32 {
    let front_rise = smoothstep(b.x_max - 0.50, b.x_max, x) * 0.04;
    let rear_rise = smoothstep(b.x_min + 0.46, b.x_min, x) * 0.09;
    b.sill_height + front_rise + rear_rise
}

fn arch_cutout_y(x: f32, front_x: f32, rear_x: f32, b: &BodyDesign) -> f32 {
    let df = (x - front_x).abs();
    if df < b.front_arch_radius {
        return b.wheel_center_y
            + (b.front_arch_radius * b.front_arch_radius - df * df)
                .max(0.0)
                .sqrt();
    }
    let dr = (x - rear_x).abs();
    if dr < b.rear_arch_radius {
        return b.wheel_center_y
            + (b.rear_arch_radius * b.rear_arch_radius - dr * dr)
                .max(0.0)
                .sqrt();
    }
    0.0
}

fn half_width_at(x: f32, front_x: f32, rear_x: f32, b: &BodyDesign) -> f32 {
    let base = b.waist_half_width;
    let front_flare = b.front_fender_flare * smooth_bump(x, front_x - 0.02, 0.62);
    let rear_flare = b.rear_haunch_flare * smooth_bump(x, rear_x + 0.04, 0.72);
    let nose_taper = b.nose_taper * smoothstep(b.x_max - 0.78, b.x_max, x).powf(1.4);
    let tail_taper = b.tail_taper * smoothstep(b.x_min + 0.46, b.x_min, x).powf(1.3);
    (base + front_flare + rear_flare - nose_taper - tail_taper).max(0.35)
}

fn shoulder_y_at(x: f32, front_x: f32, rear_x: f32, b: &BodyDesign) -> f32 {
    let nose_drop = smoothstep(0.55, b.x_max, x);
    let base_belt = b.beltline_height - b.nose_drop * nose_drop.powf(1.30);
    let front_crown = b.front_fender_crown * smooth_bump(x, front_x + 0.04, 0.68);
    let rear_haunch = b.rear_haunch_crown * smooth_bump(x, rear_x + 0.06, 0.74);
    let rear_taper_drop = -0.065 * smoothstep(b.x_min + 0.42, b.x_min, x);
    base_belt + front_crown + rear_haunch + rear_taper_drop
}

fn plan_x_pullback(x: f32, z_frac: f32, b: &BodyDesign) -> f32 {
    let nose_curve =
        smoothstep(b.x_max - 0.70, b.x_max, x) * (-b.nose_plan_pullback * z_frac * z_frac);
    let tail_curve =
        smoothstep(b.x_min + 0.43, b.x_min, x) * (b.tail_plan_pullback * z_frac * z_frac);
    x + nose_curve + tail_curve
}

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

/// Builds the main sculpted GT Cup body shell with wheel-arch cutouts and twin front fender crowns.
pub fn build_body_shell(front_x: f32, rear_x: f32) -> Mesh {
    build_body_shell_with_design(front_x, rear_x, &CarDesign::default())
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

pub fn build_underbody_and_wheel_wells(front_x: f32, rear_x: f32) -> Mesh {
    build_underbody_and_wheel_wells_with_design(front_x, rear_x, &CarDesign::default())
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

pub fn build_fender_arch_lips(front_x: f32, rear_x: f32) -> Mesh {
    build_fender_arch_lips_with_design(front_x, rear_x, &CarDesign::default())
}

struct GreenhouseStation {
    x: f32,
    y_base: f32,
    y_top: f32,
    w_base: f32,
    w_top: f32,
}

fn greenhouse_stations() -> [GreenhouseStation; 8] {
    [
        GreenhouseStation {
            x: -1.78,
            y_base: 0.72,
            y_top: 0.79,
            w_base: 0.54,
            w_top: 0.34,
        },
        GreenhouseStation {
            x: -1.42,
            y_base: 0.73,
            y_top: 0.94,
            w_base: 0.63,
            w_top: 0.41,
        },
        GreenhouseStation {
            x: -1.00,
            y_base: 0.73,
            y_top: 1.09,
            w_base: 0.70,
            w_top: 0.47,
        },
        GreenhouseStation {
            x: -0.56,
            y_base: 0.73,
            y_top: 1.21,
            w_base: 0.74,
            w_top: 0.52,
        },
        GreenhouseStation {
            x: -0.18,
            y_base: 0.73,
            y_top: 1.26,
            w_base: 0.76,
            w_top: 0.55,
        },
        GreenhouseStation {
            x: 0.18,
            y_base: 0.73,
            y_top: 1.23,
            w_base: 0.76,
            w_top: 0.56,
        },
        GreenhouseStation {
            x: 0.52,
            y_base: 0.73,
            y_top: 1.02,
            w_base: 0.76,
            w_top: 0.64,
        },
        GreenhouseStation {
            x: 0.84,
            y_base: 0.71,
            y_top: 0.75,
            w_base: 0.74,
            w_top: 0.72,
        },
    ]
}

fn map_cabin_y(y: f32, y_ref: f32, design: &CarDesign) -> f32 {
    let belt_delta = design.body.beltline_height - 0.76;
    y_ref + belt_delta + (y - y_ref) * design.cabin.height_scale
}

fn map_cabin_x(x: f32, design: &CarDesign) -> f32 {
    x + design.cabin.x_offset
}

fn map_cabin_w(w: f32, design: &CarDesign) -> f32 {
    w * design.cabin.width_scale
}

/// Builds the smooth fastback cabin glass dome from `CarDesign`.
pub fn build_greenhouse_glass_with_design(design: &CarDesign) -> Mesh {
    let stations = greenhouse_stations();
    let mut rings = Vec::with_capacity(stations.len());

    for (idx, st) in stations.iter().enumerate() {
        let u = idx as f32 / (stations.len() - 1) as f32;
        let x = map_cabin_x(st.x, design);
        let y_base = map_cabin_y(st.y_base, 0.74, design);
        let y_top = map_cabin_y(st.y_top, 0.74, design);
        let w_base = map_cabin_w(st.w_base, design);
        let w_top = map_cabin_w(st.w_top, design);

        let y_mid = y_base + (y_top - y_base) * 0.54;
        let w_mid = w_base * 0.62 + w_top * 0.38;
        let roof_crown = (y_top - y_base).min(0.20 * design.cabin.height_scale) * 0.08;
        let x_edge = x - 0.04 * (1.0 - (w_top / w_base)).max(0.0);

        let points = vec![
            Vec3::new(x_edge, y_base, -w_base),
            Vec3::new(x_edge, y_mid, -w_mid),
            Vec3::new(x, y_top, -w_top),
            Vec3::new(x, y_top + roof_crown, 0.0),
            Vec3::new(x, y_top, w_top),
            Vec3::new(x_edge, y_mid, w_mid),
            Vec3::new(x_edge, y_base, w_base),
        ];
        let uvs = vec![
            [u, 0.0],
            [u, 0.18],
            [u, 0.35],
            [u, 0.50],
            [u, 0.65],
            [u, 0.82],
            [u, 1.0],
        ];
        rings.push(LoftRing { points, uvs });
    }

    build_loft(&rings, true, true, BODY_CREASE_RAD)
}

pub fn build_greenhouse_glass() -> Mesh {
    build_greenhouse_glass_with_design(&CarDesign::default())
}

/// Builds a smooth rectangular-section tube/rail lofted along a 3D spine path `(center, half_y, half_z)`.
fn build_rail_along_spine(spine: &[(Vec3, f32, f32)], crease_rad: f32) -> Mesh {
    let mut rings = Vec::with_capacity(spine.len());
    for (idx, &(c, hy, hz)) in spine.iter().enumerate() {
        let u = idx as f32 / (spine.len() - 1).max(1) as f32;
        let points = vec![
            Vec3::new(c.x, c.y - hy, c.z - hz),
            Vec3::new(c.x, c.y + hy, c.z - hz),
            Vec3::new(c.x, c.y + hy, c.z),
            Vec3::new(c.x, c.y + hy, c.z + hz),
            Vec3::new(c.x, c.y - hy, c.z + hz),
        ];
        let uvs = vec![[u, 0.0], [u, 0.25], [u, 0.50], [u, 0.75], [u, 1.0]];
        rings.push(LoftRing { points, uvs });
    }
    build_loft(&rings, true, true, crease_rad)
}

/// Builds the painted roof canopy, swept A-pillars, and fastback C-pillar sail panels from `CarDesign`.
pub fn build_roof_and_pillars_with_design(design: &CarDesign) -> Mesh {
    let mut parts = Vec::new();

    let roof_stations = [
        (-0.88f32, 1.135f32, 0.49f32),
        (-0.56, 1.225, 0.535),
        (-0.18, 1.280, 0.565),
        (0.18, 1.250, 0.575),
    ];
    let mut roof_rings = Vec::with_capacity(roof_stations.len());
    for (idx, &(rx, ry_top, rw)) in roof_stations.iter().enumerate() {
        let u = idx as f32 / (roof_stations.len() - 1) as f32;
        let x = map_cabin_x(rx, design);
        let y_top = map_cabin_y(ry_top, 0.74, design);
        let w = map_cabin_w(rw, design);
        let points = vec![
            Vec3::new(x, y_top - 0.035, -w),
            Vec3::new(x, y_top - 0.005, -w * 0.94),
            Vec3::new(x, y_top + 0.022, -w * 0.48),
            Vec3::new(x, y_top + 0.030, 0.0),
            Vec3::new(x, y_top + 0.022, w * 0.48),
            Vec3::new(x, y_top - 0.005, w * 0.94),
            Vec3::new(x, y_top - 0.035, w),
        ];
        let uvs = vec![
            [u, 0.0],
            [u, 0.16],
            [u, 0.34],
            [u, 0.50],
            [u, 0.66],
            [u, 0.84],
            [u, 1.0],
        ];
        roof_rings.push(LoftRing { points, uvs });
    }
    parts.push(build_loft(&roof_rings, true, true, BODY_CREASE_RAD));

    for &side in &[-1.0f32, 1.0f32] {
        let raw = [
            (-1.74f32, 0.80f32, 0.50f32, 0.026f32, 0.040f32),
            (-1.40, 0.94, 0.54, 0.030, 0.042),
            (-1.00, 1.09, 0.53, 0.032, 0.040),
            (-0.56, 1.215, 0.535, 0.028, 0.036),
            (-0.18, 1.268, 0.562, 0.026, 0.034),
            (0.18, 1.238, 0.570, 0.026, 0.036),
            (0.52, 1.025, 0.648, 0.026, 0.032),
            (0.82, 0.765, 0.725, 0.028, 0.036),
        ];
        let pillar_spine: Vec<(Vec3, f32, f32)> = raw
            .iter()
            .map(|&(px, py, pz, hy, hz)| {
                (
                    Vec3::new(
                        map_cabin_x(px, design),
                        map_cabin_y(py, 0.74, design),
                        side * map_cabin_w(pz, design),
                    ),
                    hy,
                    hz,
                )
            })
            .collect();
        parts.push(build_rail_along_spine(&pillar_spine, BODY_CREASE_RAD));
    }

    merge_meshes(&parts)
}

pub fn build_roof_and_pillars() -> Mesh {
    build_roof_and_pillars_with_design(&CarDesign::default())
}

/// Builds the crisp racing center stripe along the roof canopy from `CarDesign`.
pub fn build_roof_center_stripe_with_design(design: &CarDesign) -> Mesh {
    let stations = [
        (-0.86f32, 1.169f32),
        (-0.56, 1.258),
        (-0.18, 1.313),
        (0.17, 1.283),
    ];
    let hw = design.cabin.roof_stripe_half_width;
    let mut rings = Vec::with_capacity(stations.len());
    for (idx, &(rx, ry)) in stations.iter().enumerate() {
        let u = idx as f32 / (stations.len() - 1) as f32;
        let x = map_cabin_x(rx, design);
        let y = map_cabin_y(ry, 0.74, design);
        let points = vec![
            Vec3::new(x, y - 0.008, -hw),
            Vec3::new(x, y + 0.003, -hw * 0.5),
            Vec3::new(x, y + 0.005, 0.0),
            Vec3::new(x, y + 0.003, hw * 0.5),
            Vec3::new(x, y - 0.008, hw),
        ];
        let uvs = vec![[u, 0.0], [u, 0.25], [u, 0.5], [u, 0.75], [u, 1.0]];
        rings.push(LoftRing { points, uvs });
    }
    build_loft(&rings, true, true, BODY_CREASE_RAD)
}

pub fn build_roof_center_stripe() -> Mesh {
    build_roof_center_stripe_with_design(&CarDesign::default())
}

/// Builds gloss-black B-pillar dividers and rear quarter-window louvers from `CarDesign`.
pub fn build_window_trim_and_louvers_with_design(design: &CarDesign) -> Mesh {
    let mut parts = Vec::new();
    for &side in &[-1.0f32, 1.0f32] {
        let b_pillar = [
            (
                Vec3::new(
                    map_cabin_x(-0.36, design),
                    map_cabin_y(0.78, 0.74, design),
                    side * map_cabin_w(0.74, design),
                ),
                0.02,
                0.028,
            ),
            (
                Vec3::new(
                    map_cabin_x(-0.42, design),
                    map_cabin_y(1.02, 0.74, design),
                    side * map_cabin_w(0.65, design),
                ),
                0.02,
                0.024,
            ),
            (
                Vec3::new(
                    map_cabin_x(-0.46, design),
                    map_cabin_y(1.22, 0.74, design),
                    side * map_cabin_w(0.56, design),
                ),
                0.02,
                0.022,
            ),
        ];
        parts.push(build_rail_along_spine(&b_pillar, SHARP_CREASE_RAD));

        for i in 0..design.cabin.louver_count {
            let x0 = -0.82 - i as f32 * 0.14;
            let louver = [
                (
                    Vec3::new(
                        map_cabin_x(x0, design),
                        map_cabin_y(0.83, 0.74, design),
                        side * map_cabin_w(0.715, design),
                    ),
                    0.012,
                    0.018,
                ),
                (
                    Vec3::new(
                        map_cabin_x(x0 - 0.08, design),
                        map_cabin_y(0.99, 0.74, design),
                        side * map_cabin_w(0.635, design),
                    ),
                    0.012,
                    0.016,
                ),
            ];
            parts.push(build_rail_along_spine(&louver, SHARP_CREASE_RAD));
        }
    }
    merge_meshes(&parts)
}

pub fn build_window_trim_and_louvers() -> Mesh {
    build_window_trim_and_louvers_with_design(&CarDesign::default())
}

/// Builds the matte carbon aero kit from `CarDesign`: splitter, dive planes, side skirts,
/// rear diffuser, quarter-intake scoops, and mirror stalks.
#[expect(
    clippy::too_many_lines,
    clippy::cognitive_complexity,
    reason = "tech-debt: pre-existing oversized function; split in follow-up refactor"
)]
pub fn build_aero_carbon_kit_with_design(front_x: f32, rear_x: f32, design: &CarDesign) -> Mesh {
    let b = &design.body;
    let a = &design.aero;
    let mut parts = Vec::new();
    let width_delta = b.waist_half_width - 0.96;

    // 1. Curved low front splitter.
    if a.splitter_enabled {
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
        parts.push(build_loft(&splitter_rings, true, true, SHARP_CREASE_RAD));
    }

    // 1b. Dual 992 GT3 Cup hood extractor vents flush on the lowered center hood.
    {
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

    // 2. Front bumper dive planes / canards.
    if a.dive_planes_enabled {
        let dx = b.x_max - 2.30;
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

    // 3. Side skirts between front and rear wheel arches.
    if a.side_skirts_enabled {
        let skirt_x0 = rear_x + b.rear_arch_radius + 0.01;
        let skirt_x1 = front_x - b.front_arch_radius - 0.01;
        if skirt_x1 > skirt_x0 + 0.05 {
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
    }

    // 4. Sculpted rear diffuser & vertical aero strake fins.
    if a.diffuser_enabled {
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
        let strake_pairs = a.diffuser_strake_pairs;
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

    // 5. Rear-quarter crescent air intake scoops ahead of the rear wheel arches.
    if a.quarter_intakes_enabled {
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

    // 6. Side mirror stalks.
    if a.mirrors_enabled {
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

    merge_meshes(&parts)
}

pub fn build_aero_carbon_kit(front_x: f32, rear_x: f32) -> Mesh {
    build_aero_carbon_kit_with_design(front_x, rear_x, &CarDesign::default())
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

pub fn build_side_mirror_caps() -> Mesh {
    build_side_mirror_caps_with_design(&CarDesign::default())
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

pub fn build_exhaust_tips() -> Mesh {
    build_exhaust_tips_with_design(&CarDesign::default())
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

pub fn build_swan_neck_wing_carbon() -> Mesh {
    build_swan_neck_wing_carbon_with_design(&CarDesign::default())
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

pub fn build_wing_endplates() -> Mesh {
    build_wing_endplates_with_design(&CarDesign::default())
}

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

pub fn build_headlight_housings() -> Mesh {
    build_headlight_housings_with_design(&CarDesign::default())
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

pub fn build_headlight_lenses() -> Mesh {
    build_headlight_lenses_with_design(&CarDesign::default())
}

/// Builds the curved gloss-black rear fascia backing the full-width LED tail light bar from `CarDesign`.
pub fn build_rear_light_panel_with_design(design: &CarDesign) -> Mesh {
    let dx = design.body.x_min - (-1.98);
    let dy = design.body.beltline_height - 0.76;
    let hw = (design.body.waist_half_width - design.body.tail_taper - 0.04).max(0.55);
    build_curved_rear_strip(0.58 + dy, 0.69 + dy, hw, -1.995 + dx, 0.07)
}

pub fn build_rear_light_panel() -> Mesh {
    build_rear_light_panel_with_design(&CarDesign::default())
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

pub fn build_brake_lights_mesh() -> Mesh {
    build_brake_lights_mesh_with_design(&CarDesign::default())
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

/// Builds the outer hologram meshes for the ghost car (`body`, `greenhouse`, `Option<wing>`) from `CarDesign`.
pub fn build_ghost_meshes_with_design(
    front_x: f32,
    rear_x: f32,
    design: &CarDesign,
) -> (Mesh, Mesh, Option<Mesh>) {
    let body = build_body_shell_with_design(front_x, rear_x, design);
    let glass = build_greenhouse_glass_with_design(design);
    let wing = if design.aero.wing_enabled {
        let mut wing_parts = vec![build_swan_neck_wing_carbon_with_design(design)];
        if design.aero.wing_endplates_enabled {
            wing_parts.push(build_wing_endplates_with_design(design));
        }
        Some(merge_meshes(&wing_parts))
    } else {
        None
    };
    (body, glass, wing)
}

/// Builds the 3 clean outer hologram meshes for the ghost car (`body`, `greenhouse`, `wing`).
pub fn build_ghost_meshes(front_x: f32, rear_x: f32) -> (Mesh, Mesh, Mesh) {
    let (body, glass, wing) =
        build_ghost_meshes_with_design(front_x, rear_x, &CarDesign::default());
    (
        body,
        glass,
        wing.expect("default CarDesign has wing enabled"),
    )
}

pub fn transform_mesh(mesh: &Mesh, tf: Transform) -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};

    let Some(VertexAttributeValues::Float32x3(pos_attr)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return mesh.clone();
    };
    let norm_attr = match mesh.attribute(Mesh::ATTRIBUTE_NORMAL) {
        Some(VertexAttributeValues::Float32x3(n)) => Some(n.as_slice()),
        _ => None,
    };
    let uv_attr = match mesh.attribute(Mesh::ATTRIBUTE_UV_0) {
        Some(VertexAttributeValues::Float32x2(u)) => Some(u.as_slice()),
        _ => None,
    };

    let mut positions = Vec::with_capacity(pos_attr.len());
    let mut normals = Vec::with_capacity(pos_attr.len());
    let mut uvs = Vec::with_capacity(pos_attr.len());

    for (i, &p) in pos_attr.iter().enumerate() {
        positions.push(tf.transform_point(Vec3::from_array(p)).to_array());
        let n = norm_attr
            .and_then(|arr| arr.get(i))
            .copied()
            .unwrap_or([0.0, 1.0, 0.0]);
        normals.push(
            (tf.rotation * Vec3::from_array(n))
                .normalize_or_zero()
                .to_array(),
        );
        uvs.push(
            uv_attr
                .and_then(|arr| arr.get(i))
                .copied()
                .unwrap_or([0.0, 0.0]),
        );
    }

    let indices = match mesh.indices() {
        Some(Indices::U16(v)) => v.iter().map(|&i| u32::from(i)).collect(),
        Some(Indices::U32(v)) => v.clone(),
        None => (0..positions.len() as u32).collect(),
    };

    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices))
}
