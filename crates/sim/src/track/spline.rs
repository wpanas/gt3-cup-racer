//! Closed spline resampling, elevation smoothing, and banking interpolation.

use glam::Vec2;

use super::types::TrackSample;

#[derive(Clone, Copy)]
pub(super) struct TrackControlPoint {
    pub(super) pos: Vec2,
    pub(super) elevation: f32,
    pub(super) bank: f32,
}

pub(super) fn build_base_samples(
    pts: &[TrackControlPoint],
    half_width: f32,
    target_samples: usize,
) -> (Vec<TrackSample>, f32, f32, f32) {
    let dense = sample_dense_catmull_rom(pts);
    let (raw_pos, mut raw_elev, mut raw_bank, total) = resample_arc_length(&dense, target_samples);
    smooth_elevation_and_bank(&mut raw_elev, &mut raw_bank);

    let count = raw_pos.len();
    let ds = total / count as f32;
    let (grades, vert_curv) = compute_grades_and_vertical_curvature(&raw_elev, ds);

    let mut samples = Vec::with_capacity(count);
    let mut min_elevation = f32::INFINITY;
    let mut max_elevation = f32::NEG_INFINITY;

    for i in 0..count {
        let prev = raw_pos[(i + count - 1) % count];
        let curr = raw_pos[i];
        let next = raw_pos[(i + 1) % count];
        let tangent = (next - prev).normalize_or_zero();
        // Left normal in (x, z) world: left of +X (1, 0) is -Z (0, -1).
        let normal = Vec2::new(tangent.y, -tangent.x);

        // Signed curvature: positive when turning left (tangent rotating toward normal).
        let t_prev = (curr - prev).normalize_or_zero();
        let t_next = (next - curr).normalize_or_zero();
        // Cross in (x, z) where left is (t.y, -t.x): dot(t_next - t_prev, normal) / ds
        let curvature = (t_next - t_prev).dot(normal) / ds.max(1e-4);

        let elev = raw_elev[i];
        min_elevation = min_elevation.min(elev);
        max_elevation = max_elevation.max(elev);

        samples.push(TrackSample {
            pos: curr,
            tangent,
            normal,
            s: i as f32 * ds,
            curvature,
            half_width,
            left_barrier_offset: half_width + 7.5,
            right_barrier_offset: half_width + 7.5,
            left_curb: false,
            right_curb: false,
            left_gravel: false,
            right_gravel: false,
            elevation: elev,
            grade: grades[i],
            vertical_curvature: vert_curv[i],
            bank: raw_bank[i],
        });
    }

    (samples, total, min_elevation, max_elevation)
}

fn sample_dense_catmull_rom(pts: &[TrackControlPoint]) -> Vec<TrackControlPoint> {
    let n = pts.len();
    let dense_per_seg = 48usize;
    let mut dense = Vec::with_capacity(n * dense_per_seg);
    for i in 0..n {
        let p0 = pts[(i + n - 1) % n];
        let p1 = pts[i];
        let p2 = pts[(i + 1) % n];
        let p3 = pts[(i + 2) % n];
        for j in 0..dense_per_seg {
            let t = j as f32 / dense_per_seg as f32;
            dense.push(catmull_rom_3d(p0, p1, p2, p3, t));
        }
    }
    dense
}

fn resample_arc_length(
    dense: &[TrackControlPoint],
    target_samples: usize,
) -> (Vec<Vec2>, Vec<f32>, Vec<f32>, f32) {
    let m = dense.len();
    let mut cum = Vec::with_capacity(m + 1);
    cum.push(0.0f32);
    let mut total = 0.0f32;
    for i in 0..m {
        let next = dense[(i + 1) % m];
        total += dense[i].pos.distance(next.pos);
        cum.push(total);
    }

    let mut raw_pos = Vec::with_capacity(target_samples);
    let mut raw_elev = Vec::with_capacity(target_samples);
    let mut raw_bank = Vec::with_capacity(target_samples);
    let mut cursor = 0usize;
    for k in 0..target_samples {
        let target_s = (k as f32 / target_samples as f32) * total;
        while cursor + 1 < m && cum[cursor + 1] < target_s {
            cursor += 1;
        }
        let s0 = cum[cursor];
        let s1 = cum[cursor + 1];
        let alpha = if (s1 - s0) > 1e-6 {
            ((target_s - s0) / (s1 - s0)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let p_a = dense[cursor];
        let p_b = dense[(cursor + 1) % m];
        raw_pos.push(p_a.pos.lerp(p_b.pos, alpha));
        raw_elev.push(p_a.elevation + (p_b.elevation - p_a.elevation) * alpha);
        raw_bank.push(p_a.bank + (p_b.bank - p_a.bank) * alpha);
    }

    (raw_pos, raw_elev, raw_bank, total)
}

fn smooth_elevation_and_bank(raw_elev: &mut [f32], raw_bank: &mut [f32]) {
    // Light circular 5-tap binomial smoothing on elevation and bank for kink-free grades/vertical curvature.
    let count = raw_elev.len();
    for _ in 0..2 {
        let prev_e = raw_elev.to_vec();
        let prev_b = raw_bank.to_vec();
        for i in 0..count {
            let im2 = (i + count - 2) % count;
            let im1 = (i + count - 1) % count;
            let ip1 = (i + 1) % count;
            let ip2 = (i + 2) % count;
            raw_elev[i] = (prev_e[im2]
                + 4.0 * prev_e[im1]
                + 6.0 * prev_e[i]
                + 4.0 * prev_e[ip1]
                + prev_e[ip2])
                / 16.0;
            raw_bank[i] = (prev_b[im2]
                + 4.0 * prev_b[im1]
                + 6.0 * prev_b[i]
                + 4.0 * prev_b[ip1]
                + prev_b[ip2])
                / 16.0;
        }
    }
}

fn compute_grades_and_vertical_curvature(raw_elev: &[f32], ds: f32) -> (Vec<f32>, Vec<f32>) {
    let count = raw_elev.len();
    let grades: Vec<f32> = (0..count)
        .map(|i| {
            let prev_e = raw_elev[(i + count - 1) % count];
            let next_e = raw_elev[(i + 1) % count];
            (next_e - prev_e) / (2.0 * ds).max(1e-4)
        })
        .collect();
    let mut vert_curv: Vec<f32> = (0..count)
        .map(|i| {
            let prev_g = grades[(i + count - 1) % count];
            let next_g = grades[(i + 1) % count];
            (next_g - prev_g) / (2.0 * ds).max(1e-4)
        })
        .collect();
    let vc_prev = vert_curv.clone();
    for i in 0..count {
        vert_curv[i] =
            (vc_prev[(i + count - 1) % count] + 2.0 * vc_prev[i] + vc_prev[(i + 1) % count]) * 0.25;
    }
    (grades, vert_curv)
}

fn catmull_rom_3d(
    p0: TrackControlPoint,
    p1: TrackControlPoint,
    p2: TrackControlPoint,
    p3: TrackControlPoint,
    t: f32,
) -> TrackControlPoint {
    // Centripetal Catmull-Rom (alpha = 0.5) in XZ prevents cusps and tight radius spikes;
    // elevation and bank use the exact same chord-length knot parameterization so 3D stays synced.
    let alpha = 0.5;
    let d01 = p0.pos.distance(p1.pos).max(1e-3).powf(alpha);
    let d12 = p1.pos.distance(p2.pos).max(1e-3).powf(alpha);
    let d23 = p2.pos.distance(p3.pos).max(1e-3).powf(alpha);

    let t0 = 0.0;
    let t1 = t0 + d01;
    let t2 = t1 + d12;
    let t3 = t2 + d23;
    let u = t1 + t * (t2 - t1);

    let interp = |v0: Vec2, v1: Vec2, v2: Vec2, v3: Vec2| -> Vec2 {
        let a1 = v0 * ((t1 - u) / (t1 - t0)) + v1 * ((u - t0) / (t1 - t0));
        let a2 = v1 * ((t2 - u) / (t2 - t1)) + v2 * ((u - t1) / (t2 - t1));
        let a3 = v2 * ((t3 - u) / (t3 - t2)) + v3 * ((u - t2) / (t3 - t2));
        let b1 = a1 * ((t2 - u) / (t2 - t0)) + a2 * ((u - t0) / (t2 - t0));
        let b2 = a2 * ((t3 - u) / (t3 - t1)) + a3 * ((u - t1) / (t3 - t1));
        b1 * ((t2 - u) / (t2 - t1)) + b2 * ((u - t1) / (t2 - t1))
    };

    let pos = interp(p0.pos, p1.pos, p2.pos, p3.pos);
    let eb = interp(
        Vec2::new(p0.elevation, p0.bank),
        Vec2::new(p1.elevation, p1.bank),
        Vec2::new(p2.elevation, p2.bank),
        Vec2::new(p3.elevation, p3.bank),
    );
    TrackControlPoint {
        pos,
        elevation: eb.x,
        bank: eb.y,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catmull_rom_3d_hits_endpoints() {
        let p0 = TrackControlPoint {
            pos: Vec2::new(-10.0, 0.0),
            elevation: 0.0,
            bank: 0.0,
        };
        let p1 = TrackControlPoint {
            pos: Vec2::new(0.0, 0.0),
            elevation: 2.0,
            bank: -0.05,
        };
        let p2 = TrackControlPoint {
            pos: Vec2::new(10.0, 5.0),
            elevation: 4.0,
            bank: 0.05,
        };
        let p3 = TrackControlPoint {
            pos: Vec2::new(20.0, 5.0),
            elevation: 4.0,
            bank: 0.0,
        };

        let start = catmull_rom_3d(p0, p1, p2, p3, 0.0);
        let end = catmull_rom_3d(p0, p1, p2, p3, 1.0);
        assert!(start.pos.distance(p1.pos) < 1e-4);
        assert!((start.elevation - p1.elevation).abs() < 1e-4);
        assert!((start.bank - p1.bank).abs() < 1e-4);
        assert!(end.pos.distance(p2.pos) < 1e-4);
        assert!((end.elevation - p2.elevation).abs() < 1e-4);
        assert!((end.bank - p2.bank).abs() < 1e-4);
    }

    #[test]
    fn build_base_samples_produces_closed_loop_with_valid_bounds() {
        let pts = [
            TrackControlPoint {
                pos: Vec2::new(0.0, -50.0),
                elevation: 0.0,
                bank: 0.0,
            },
            TrackControlPoint {
                pos: Vec2::new(50.0, 0.0),
                elevation: 5.0,
                bank: 0.0,
            },
            TrackControlPoint {
                pos: Vec2::new(0.0, 50.0),
                elevation: 2.0,
                bank: 0.0,
            },
            TrackControlPoint {
                pos: Vec2::new(-50.0, 0.0),
                elevation: 0.0,
                bank: 0.0,
            },
        ];
        let (samples, total, min_e, max_e) = build_base_samples(&pts, 7.0, 64);
        assert_eq!(samples.len(), 64);
        assert!(total > 200.0);
        assert!(min_e <= max_e);
        assert!((samples[0].s - 0.0).abs() < 1e-6);
    }
}
