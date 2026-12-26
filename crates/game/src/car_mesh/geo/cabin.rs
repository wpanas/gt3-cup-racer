//! Fastback greenhouse glass, painted roof canopy, pillars, and roof stripe meshes.

use bevy::prelude::*;

use super::mesh_builder::{LoftRing, build_loft, merge_meshes};
use super::models::spec::{BodySpec, CabinSpec};
use super::{BODY_CREASE_RAD, SHARP_CREASE_RAD};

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

pub(super) fn map_cabin_y(y: f32, y_ref: f32, body: &BodySpec, cabin: &CabinSpec) -> f32 {
    let belt_delta = body.beltline_height - 0.76;
    y_ref + belt_delta + (y - y_ref) * cabin.height_scale
}

pub(super) fn map_cabin_x(x: f32, cabin: &CabinSpec) -> f32 {
    x + cabin.x_offset
}

pub(super) fn map_cabin_w(w: f32, cabin: &CabinSpec) -> f32 {
    w * cabin.width_scale
}

/// Builds the smooth fastback cabin glass dome from `BodySpec` and `CabinSpec`.
pub fn build_greenhouse_glass_with_spec(body: &BodySpec, cabin: &CabinSpec) -> Mesh {
    let stations = greenhouse_stations();
    let mut rings = Vec::with_capacity(stations.len());

    for (idx, st) in stations.iter().enumerate() {
        let u = idx as f32 / (stations.len() - 1) as f32;
        let x = map_cabin_x(st.x, cabin);
        let y_base = map_cabin_y(st.y_base, 0.74, body, cabin);
        let y_top = map_cabin_y(st.y_top, 0.74, body, cabin);
        let w_base = map_cabin_w(st.w_base, cabin);
        let w_top = map_cabin_w(st.w_top, cabin);

        let y_mid = y_base + (y_top - y_base) * 0.54;
        let w_mid = w_base * 0.62 + w_top * 0.38;
        let roof_crown = (y_top - y_base).min(0.20 * cabin.height_scale) * 0.08;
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

/// Builds a smooth rectangular-section tube/rail lofted along a 3D spine path `(center, half_y, half_z)`.
pub(super) fn build_rail_along_spine(spine: &[(Vec3, f32, f32)], crease_rad: f32) -> Mesh {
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

/// Builds the painted roof canopy, swept A-pillars, and fastback C-pillar sail panels from `BodySpec` and `CabinSpec`.
pub fn build_roof_and_pillars_with_spec(body: &BodySpec, cabin: &CabinSpec) -> Mesh {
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
        let x = map_cabin_x(rx, cabin);
        let y_top = map_cabin_y(ry_top, 0.74, body, cabin);
        let w = map_cabin_w(rw, cabin);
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
                        map_cabin_x(px, cabin),
                        map_cabin_y(py, 0.74, body, cabin),
                        side * map_cabin_w(pz, cabin),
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

/// Builds the crisp racing center stripe along the roof canopy from `BodySpec` and `CabinSpec`.
pub fn build_roof_center_stripe_with_spec(body: &BodySpec, cabin: &CabinSpec) -> Mesh {
    let stations = [
        (-0.86f32, 1.169f32),
        (-0.56, 1.258),
        (-0.18, 1.313),
        (0.17, 1.283),
    ];
    let hw = cabin.roof_stripe_half_width;
    let mut rings = Vec::with_capacity(stations.len());
    for (idx, &(rx, ry)) in stations.iter().enumerate() {
        let u = idx as f32 / (stations.len() - 1) as f32;
        let x = map_cabin_x(rx, cabin);
        let y = map_cabin_y(ry, 0.74, body, cabin);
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

/// Builds gloss-black B-pillar dividers and rear quarter-window louvers from `BodySpec` and `CabinSpec`.
pub fn build_window_trim_and_louvers_with_spec(body: &BodySpec, cabin: &CabinSpec) -> Mesh {
    let mut parts = Vec::new();
    for &side in &[-1.0f32, 1.0f32] {
        let b_pillar = [
            (
                Vec3::new(
                    map_cabin_x(-0.36, cabin),
                    map_cabin_y(0.78, 0.74, body, cabin),
                    side * map_cabin_w(0.74, cabin),
                ),
                0.02,
                0.028,
            ),
            (
                Vec3::new(
                    map_cabin_x(-0.42, cabin),
                    map_cabin_y(1.02, 0.74, body, cabin),
                    side * map_cabin_w(0.65, cabin),
                ),
                0.02,
                0.024,
            ),
            (
                Vec3::new(
                    map_cabin_x(-0.46, cabin),
                    map_cabin_y(1.22, 0.74, body, cabin),
                    side * map_cabin_w(0.56, cabin),
                ),
                0.02,
                0.022,
            ),
        ];
        parts.push(build_rail_along_spine(&b_pillar, SHARP_CREASE_RAD));

        for i in 0..cabin.louver_count {
            let x0 = -0.82 - i as f32 * 0.14;
            let louver = [
                (
                    Vec3::new(
                        map_cabin_x(x0, cabin),
                        map_cabin_y(0.83, 0.74, body, cabin),
                        side * map_cabin_w(0.715, cabin),
                    ),
                    0.012,
                    0.018,
                ),
                (
                    Vec3::new(
                        map_cabin_x(x0 - 0.08, cabin),
                        map_cabin_y(0.99, 0.74, body, cabin),
                        side * map_cabin_w(0.635, cabin),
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
