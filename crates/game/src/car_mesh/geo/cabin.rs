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
            x: -1.72,
            y_base: 0.75,
            y_top: 0.83,
            w_base: 0.56,
            w_top: 0.36,
        },
        GreenhouseStation {
            x: -1.42,
            y_base: 0.75,
            y_top: 0.95,
            w_base: 0.64,
            w_top: 0.42,
        },
        GreenhouseStation {
            x: -1.00,
            y_base: 0.74,
            y_top: 1.10,
            w_base: 0.70,
            w_top: 0.48,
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
            y_base: 0.72,
            y_top: 1.02,
            w_base: 0.75,
            w_top: 0.63,
        },
        GreenhouseStation {
            x: 0.84,
            y_base: 0.70,
            y_top: 0.75,
            w_base: 0.73,
            w_top: 0.71,
        },
    ]
}

fn sample_greenhouse_top(x: f32) -> (f32, f32, f32) {
    let stations = greenhouse_stations();
    if x <= stations[0].x {
        let s = &stations[0];
        return (s.y_base, s.y_top, s.w_top);
    }
    for pair in stations.windows(2) {
        let a = &pair[0];
        let b = &pair[1];
        if x <= b.x {
            let t = ((x - a.x) / (b.x - a.x).max(1e-5)).clamp(0.0, 1.0);
            return (
                a.y_base + (b.y_base - a.y_base) * t,
                a.y_top + (b.y_top - a.y_top) * t,
                a.w_top + (b.w_top - a.w_top) * t,
            );
        }
    }
    let s = &stations[stations.len() - 1];
    (s.y_base, s.y_top, s.w_top)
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

fn map_spine_points(
    raw: &[(f32, f32, f32, f32, f32)],
    side: f32,
    body: &BodySpec,
    cabin: &CabinSpec,
) -> Vec<(Vec3, f32, f32)> {
    raw.iter()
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
        .collect()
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

    let pillar_raw = [
        (-1.70f32, 0.835f32, 0.515f32, 0.026f32, 0.044f32),
        (-1.40, 0.955, 0.540, 0.030, 0.042),
        (-1.00, 1.100, 0.535, 0.032, 0.040),
        (-0.56, 1.215, 0.535, 0.028, 0.036),
        (-0.18, 1.268, 0.562, 0.026, 0.034),
        (0.18, 1.238, 0.570, 0.026, 0.036),
        (0.52, 1.025, 0.640, 0.026, 0.032),
        (0.82, 0.765, 0.715, 0.028, 0.036),
    ];
    let quarter_kink_raw = [
        (-0.68f32, 0.780f32, 0.735f32, 0.022f32, 0.022f32),
        (-0.82, 0.800, 0.710, 0.024, 0.024),
        (-0.98, 0.865, 0.665, 0.028, 0.026),
        (-1.12, 0.955, 0.595, 0.030, 0.028),
    ];

    for &side in &[-1.0f32, 1.0f32] {
        let pillar_spine = map_spine_points(&pillar_raw, side, body, cabin);
        parts.push(build_rail_along_spine(&pillar_spine, BODY_CREASE_RAD));

        let kink_spine = map_spine_points(&quarter_kink_raw, side, body, cabin);
        parts.push(build_rail_along_spine(&kink_spine, SHARP_CREASE_RAD));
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

fn build_rear_louver_slat(x_lead: f32, body: &BodySpec, cabin: &CabinSpec) -> Mesh {
    const SPAN_FRACS: [f32; 5] = [-1.0, -0.5, 0.0, 0.5, 1.0];
    const CHORD: f32 = 0.062;
    const LIFT: f32 = 0.016;
    const HALF_THICK: f32 = 0.007;

    let (y_base, y_top, w_top) = sample_greenhouse_top(x_lead);
    let y_base_m = map_cabin_y(y_base, 0.74, body, cabin);
    let y_top_m = map_cabin_y(y_top, 0.74, body, cabin);
    let w_top_m = map_cabin_w(w_top, cabin);
    let roof_crown = (y_top_m - y_base_m).min(0.20 * cabin.height_scale) * 0.08;
    let half_w = w_top_m * 0.84;
    let x_lead_m = map_cabin_x(x_lead, cabin);
    let x_rear_m = x_lead_m - CHORD;

    let mut rings = Vec::with_capacity(SPAN_FRACS.len());
    for (idx, &zf) in SPAN_FRACS.iter().enumerate() {
        let u = idx as f32 / (SPAN_FRACS.len() - 1) as f32;
        let z = zf * half_w;
        let y_glass = y_top_m + roof_crown * (1.0 - zf.abs() * 0.84);
        let points = vec![
            Vec3::new(x_rear_m, y_glass + LIFT - HALF_THICK, z),
            Vec3::new(x_lead_m, y_glass - HALF_THICK, z),
            Vec3::new(x_lead_m, y_glass + HALF_THICK, z),
            Vec3::new(x_rear_m, y_glass + LIFT + HALF_THICK, z),
            Vec3::new(x_rear_m, y_glass + LIFT - HALF_THICK, z),
        ];
        let uvs = vec![[u, 0.0], [u, 0.25], [u, 0.50], [u, 0.75], [u, 1.0]];
        rings.push(LoftRing { points, uvs });
    }
    build_loft(&rings, true, true, SHARP_CREASE_RAD)
}

/// Builds gloss-black B-pillar dividers and 6 rear fastback motorsport louver slats from `BodySpec` and `CabinSpec`.
pub fn build_window_trim_and_louvers_with_spec(body: &BodySpec, cabin: &CabinSpec) -> Mesh {
    const REAR_LOUVER_SLATS: usize = 6;
    const LOUVER_X_START: f32 = -0.86;
    const LOUVER_X_END: f32 = -1.60;

    let mut parts = Vec::new();
    let b_pillar_raw = [
        (-0.36f32, 0.78f32, 0.74f32, 0.020f32, 0.028f32),
        (-0.42, 1.02, 0.65, 0.020, 0.024),
        (-0.46, 1.22, 0.56, 0.020, 0.022),
    ];
    for &side in &[-1.0f32, 1.0f32] {
        let b_pillar = map_spine_points(&b_pillar_raw, side, body, cabin);
        parts.push(build_rail_along_spine(&b_pillar, SHARP_CREASE_RAD));
    }

    for i in 0..REAR_LOUVER_SLATS {
        let t = i as f32 / (REAR_LOUVER_SLATS - 1) as f32;
        let x_lead = LOUVER_X_START + (LOUVER_X_END - LOUVER_X_START) * t;
        parts.push(build_rear_louver_slat(x_lead, body, cabin));
    }

    merge_meshes(&parts)
}
