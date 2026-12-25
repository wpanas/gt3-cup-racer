//! Asphalt ribbon mesh builder with curvature-biased rubbered-in racing line vertex colors.

use bevy::prelude::*;
use sim::TrackSample;

use super::ribbon::RibbonBuffers;

const ASPHALT_LATERAL_SUBDIVS: usize = 8;

/// Computes smoothed normalized lateral racing-line centers in `[-0.48, 0.48]` for each sample.
///
/// Positive values shift toward the left track edge (`+normal`, left turns where `curvature > 0`);
/// negative values shift toward the right track edge (`-normal`, right turns where `curvature < 0`).
pub(super) fn smoothed_racing_line_centers(samples: &[TrackSample]) -> Vec<f32> {
    let n = samples.len();
    if n == 0 {
        return Vec::new();
    }
    let radius: isize = 6;
    (0..n)
        .map(|i| {
            let mut sum = 0.0f32;
            let mut weight_sum = 0.0f32;
            for d in -radius..=radius {
                let idx = ((i as isize + d).rem_euclid(n as isize)) as usize;
                let w = (radius + 1 - d.abs()) as f32;
                sum += samples[idx].curvature * w;
                weight_sum += w;
            }
            let smoothed_curv = sum / weight_sum.max(1.0);
            (smoothed_curv * 42.0).tanh() * 0.48
        })
        .collect()
}

/// Evaluates the rubbered-in racing groove weight in `[0.0, 1.0]` at normalized lateral offset
/// `norm_lat` (`-1.0` = right edge, `+1.0` = left edge).
pub(super) fn rubber_groove_weight(norm_lat: f32, groove_center: f32, abs_curv: f32) -> f32 {
    let corner_t = (abs_curv * 45.0).clamp(0.0, 1.0);
    let sigma = 0.42 - 0.08 * corner_t;
    let peak = 0.78 + 0.22 * corner_t;
    let delta = (norm_lat - groove_center) / sigma;
    let raw = (-0.5 * delta * delta).exp() * peak;
    let edge_t = ((norm_lat.abs() - 0.88) / 0.12).clamp(0.0, 1.0);
    let edge_fade = 1.0 - edge_t * edge_t * (3.0 - 2.0 * edge_t);
    (raw * edge_fade).clamp(0.0, 1.0)
}

/// Maps groove weight `[0.0, 1.0]` and `strength` to an RGBA vertex color.
pub(super) fn asphalt_vertex_color(groove: f32, strength: f32) -> [f32; 4] {
    let outer = [1.16f32, 1.10, 1.02];
    let inner = [0.58f32, 0.57, 0.59];
    let g = groove.clamp(0.0, 1.0);
    let s = strength.clamp(0.0, 1.0);
    let target = [
        outer[0] + (inner[0] - outer[0]) * g,
        outer[1] + (inner[1] - outer[1]) * g,
        outer[2] + (inner[2] - outer[2]) * g,
    ];
    [
        1.0 + (target[0] - 1.0) * s,
        1.0 + (target[1] - 1.0) * s,
        1.0 + (target[2] - 1.0) * s,
        1.0,
    ]
}

/// Builds the closed asphalt ribbon mesh with `ATTRIBUTE_COLOR` always populated.
///
/// When `rubber_line_strength <= 0.0`, emits a single lateral quad strip per segment with
/// `[1.0, 1.0, 1.0, 1.0]` vertex colors. When `rubber_line_strength > 0.0`, subdivides laterally
/// into [`ASPHALT_LATERAL_SUBDIVS`] strips to encode the curvature-biased rubbered-in racing line.
pub(super) fn build_asphalt_ribbon_mesh(
    samples: &[TrackSample],
    curb_width: f32,
    tile_meters: f32,
    rubber_line_strength: f32,
) -> Mesh {
    let n = samples.len();
    let inv_tile = 1.0 / tile_meters.max(0.1);

    if rubber_line_strength <= 0.0 {
        let mut buf = RibbonBuffers::with_capacity(n * 4, n * 6);
        buf.colors = Vec::with_capacity(n * 4);
        for i in 0..n {
            let a = &samples[i];
            let b = &samples[(i + 1) % n];
            buf.push_segment(
                a,
                b,
                (-a.half_width, a.half_width),
                (-b.half_width, b.half_width),
                curb_width,
                0.0,
                inv_tile,
            );
            buf.colors.extend([[1.0, 1.0, 1.0, 1.0]; 4]);
        }
        return buf.into_mesh(true);
    }

    let centers = smoothed_racing_line_centers(samples);
    let mut buf = RibbonBuffers::with_capacity(
        n * ASPHALT_LATERAL_SUBDIVS * 4,
        n * ASPHALT_LATERAL_SUBDIVS * 6,
    );
    buf.colors = Vec::with_capacity(n * ASPHALT_LATERAL_SUBDIVS * 4);

    for i in 0..n {
        let next = (i + 1) % n;
        let a = &samples[i];
        let b = &samples[next];
        let ca = centers[i];
        let cb = centers[next];
        let abs_ca = a.curvature.abs();
        let abs_cb = b.curvature.abs();

        for sub in 0..ASPHALT_LATERAL_SUBDIVS {
            let u_r = -1.0 + 2.0 * (sub as f32) / (ASPHALT_LATERAL_SUBDIVS as f32);
            let u_l = -1.0 + 2.0 * ((sub + 1) as f32) / (ASPHALT_LATERAL_SUBDIVS as f32);

            buf.push_segment(
                a,
                b,
                (a.half_width * u_r, a.half_width * u_l),
                (b.half_width * u_r, b.half_width * u_l),
                curb_width,
                0.0,
                inv_tile,
            );

            let c_l0 =
                asphalt_vertex_color(rubber_groove_weight(u_l, ca, abs_ca), rubber_line_strength);
            let c_r0 =
                asphalt_vertex_color(rubber_groove_weight(u_r, ca, abs_ca), rubber_line_strength);
            let c_l1 =
                asphalt_vertex_color(rubber_groove_weight(u_l, cb, abs_cb), rubber_line_strength);
            let c_r1 =
                asphalt_vertex_color(rubber_groove_weight(u_r, cb, abs_cb), rubber_line_strength);
            buf.colors.extend([c_l0, c_r0, c_l1, c_r1]);
        }
    }

    buf.into_mesh(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track_mesh::ribbon::tests::assert_valid_triangle_mesh;
    use bevy::mesh::VertexAttributeValues;
    use sim::Track;

    #[test]
    fn zero_strength_builds_unsubdivided_white_asphalt_mesh() {
        let track = Track::stuttgart_cup_ring();
        let mesh = build_asphalt_ribbon_mesh(&track.samples, track.curb_width, 24.0, 0.0);
        assert_valid_triangle_mesh(&mesh);
        assert_eq!(mesh.count_vertices(), track.samples.len() * 4);

        let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("expected Float32x4 vertex colors");
        };
        assert_eq!(colors.len(), mesh.count_vertices());
        assert!(colors.iter().all(|&c| {
            c.iter()
                .zip([1.0, 1.0, 1.0, 1.0])
                .all(|(a, b)| (a - b).abs() < 1e-6)
        }));
    }

    #[test]
    fn zandvoort_rubber_line_builds_subdivided_mesh_with_darker_groove() {
        let track = Track::zandvoort();
        let mesh = build_asphalt_ribbon_mesh(&track.samples, track.curb_width, 24.0, 1.0);
        assert_valid_triangle_mesh(&mesh);
        assert_eq!(
            mesh.count_vertices(),
            track.samples.len() * ASPHALT_LATERAL_SUBDIVS * 4
        );

        let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("expected Float32x4 vertex colors");
        };
        assert_eq!(colors.len(), mesh.count_vertices());

        let mut min_r = f32::MAX;
        let mut max_r = f32::MIN;
        for &c in colors {
            assert_eq!(c[3], 1.0, "alpha must remain 1.0");
            min_r = min_r.min(c[0]);
            max_r = max_r.max(c[0]);
        }
        assert!(
            min_r < 0.72 && max_r > 1.05 && max_r - min_r > 0.35,
            "expected darker groove and brighter outer tarmac (min_r={min_r}, max_r={max_r})"
        );
    }

    #[test]
    fn smoothed_racing_line_shifts_toward_apex_and_stays_centered_on_straight() {
        assert_eq!(smoothed_racing_line_centers(&[]), Vec::<f32>::new());

        let zandvoort = Track::zandvoort();
        let centers = smoothed_racing_line_centers(&zandvoort.samples);
        assert_eq!(centers.len(), zandvoort.samples.len());
        assert!(
            centers[0].abs() < 0.05,
            "start/finish straight should stay near centerline, got {}",
            centers[0]
        );

        let left_idx = zandvoort
            .samples
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.curvature.total_cmp(&b.1.curvature))
            .expect("zandvoort has samples")
            .0;
        let right_idx = zandvoort
            .samples
            .iter()
            .enumerate()
            .min_by(|a, b| a.1.curvature.total_cmp(&b.1.curvature))
            .expect("zandvoort has samples")
            .0;
        assert!(
            centers[left_idx] > 0.10,
            "left turn should shift toward +normal, got {}",
            centers[left_idx]
        );
        assert!(
            centers[right_idx] < -0.10,
            "right turn should shift toward -normal, got {}",
            centers[right_idx]
        );
    }

    #[test]
    fn rubber_groove_weight_peaks_at_center_and_fades_at_edges() {
        let center_w = rubber_groove_weight(0.25, 0.25, 0.02);
        let mid_w = rubber_groove_weight(-0.25, 0.25, 0.02);
        let edge_w = rubber_groove_weight(1.0, 0.25, 0.02);
        assert!((0.0..=1.0).contains(&center_w));
        assert!((0.0..=1.0).contains(&mid_w));
        assert!(center_w > mid_w);
        assert_eq!(edge_w, 0.0);
    }
}
