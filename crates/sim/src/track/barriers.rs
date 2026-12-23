//! Smooth FIA-style asymmetric barrier offset solver along the track loop.

use super::types::TrackSample;

struct BarrierConstraints {
    min_req: Vec<f32>,
    max_allow: Vec<f32>,
    target: Vec<f32>,
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Computes smooth, FIA-inspired asymmetric barrier offsets for one side of the track
/// (`side = 1.0` for left, `-1.0` for right), widening smoothly on outside runoff zones
/// and hugging tighter on inside apexes so barriers never fold or self-intersect.
pub(super) fn compute_smooth_barrier_offsets(
    samples: &[TrackSample],
    curb_width: f32,
    gravel_width: f32,
    side: f32,
) -> Vec<f32> {
    if samples.is_empty() {
        return Vec::new();
    }

    let constraints = compute_barrier_constraints(samples, curb_width, gravel_width, side);
    let dilated_max = dilate_max_allow(&constraints.min_req, &constraints.max_allow);

    let mut off = constraints.target;
    relax_offsets(&mut off, &constraints.min_req, &dilated_max, 120);
    relax_offsets(&mut off, &constraints.min_req, &constraints.max_allow, 8);
    off
}

fn compute_barrier_constraints(
    samples: &[TrackSample],
    curb_width: f32,
    gravel_width: f32,
    side: f32,
) -> BarrierConstraints {
    let count = samples.len();
    let mut min_req = Vec::with_capacity(count);
    let mut max_allow = Vec::with_capacity(count);
    let mut target = Vec::with_capacity(count);

    for s in samples {
        let base_straight = s.half_width + 7.5;
        let max_outer = s.half_width + 13.5;
        let min_inner_base = s.half_width + 4.0;

        let signed_k = side * s.curvature;
        let (has_curb, has_gravel) = if side >= 0.0 {
            (s.left_curb, s.left_gravel)
        } else {
            (s.right_curb, s.right_gravel)
        };

        let edge = s.half_width + if has_curb { curb_width } else { 0.0 };
        let req = if has_gravel {
            edge + gravel_width + 1.2
        } else if has_curb {
            edge + 1.0
        } else {
            s.half_width + 2.2
        };
        let allow = if signed_k > 1e-4 {
            (0.78 / signed_k).max(req)
        } else {
            max_outer + 2.0
        };

        let val = if signed_k < 0.0 {
            let out_t = smoothstep(0.004, 0.024, -signed_k);
            base_straight + (max_outer - base_straight) * out_t
        } else {
            let in_t = smoothstep(0.008, 0.045, signed_k);
            base_straight + (min_inner_base - base_straight) * in_t
        };

        min_req.push(req);
        max_allow.push(allow);
        target.push(val.clamp(req, allow));
    }

    BarrierConstraints {
        min_req,
        max_allow,
        target,
    }
}

fn dilate_max_allow(min_req: &[f32], max_allow: &[f32]) -> Vec<f32> {
    let count = max_allow.len();
    let mut dilated_max = Vec::with_capacity(count);
    for i in 0..count {
        let mut mval = max_allow[i];
        for d in -4isize..=4 {
            let idx = (i as isize + d).rem_euclid(count as isize) as usize;
            mval = mval.min(max_allow[idx]);
        }
        dilated_max.push(mval.max(min_req[i]));
    }
    dilated_max
}

fn relax_offsets(off: &mut Vec<f32>, min_req: &[f32], max_bound: &[f32], iterations: usize) {
    let count = off.len();
    let mut next = vec![0.0f32; count];
    for _ in 0..iterations {
        for i in 0..count {
            let prev = off[(i + count - 1) % count];
            let curr = off[i];
            let nxt = off[(i + 1) % count];
            let v = 0.25 * prev + 0.5 * curr + 0.25 * nxt;
            next[i] = v.clamp(min_req[i], max_bound[i]);
        }
        std::mem::swap(off, &mut next);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track::Track;
    use glam::Vec2;

    fn segments_intersect(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> bool {
        let ccw = |p1: Vec2, p2: Vec2, p3: Vec2| -> bool {
            (p3.y - p1.y) * (p2.x - p1.x) > (p2.y - p1.y) * (p3.x - p1.x)
        };
        ccw(a, c, d) != ccw(b, c, d) && ccw(a, b, c) != ccw(a, b, d)
    }

    #[test]
    fn barriers_are_smooth_non_self_intersecting_and_clear_track() {
        let track = Track::stuttgart_cup_ring();
        let n = track.samples.len();

        let mut side_polylines: Vec<Vec<Vec2>> = Vec::new();
        for side in [1.0f32, -1.0f32] {
            let pts: Vec<Vec2> = track
                .samples
                .iter()
                .map(|s| s.pos + s.normal * (side * s.barrier_offset_for_side(side)))
                .collect();

            for i in 0..n {
                let s = &track.samples[i];
                let offset = s.barrier_offset_for_side(side);
                assert!(
                    offset >= s.half_width + 2.0,
                    "Side {side} barrier too close to asphalt at {i}: {offset:.2}"
                );
                let has_curb = if side >= 0.0 {
                    s.left_curb
                } else {
                    s.right_curb
                };
                let has_gravel = if side >= 0.0 {
                    s.left_gravel
                } else {
                    s.right_gravel
                };
                if has_gravel {
                    let gravel_outer = s.half_width
                        + if has_curb { track.curb_width } else { 0.0 }
                        + track.gravel_width;
                    assert!(
                        offset >= gravel_outer + 1.0,
                        "Side {side} barrier overlaps gravel at {i}: {offset:.2} < {gravel_outer:.2}"
                    );
                }

                let prev = pts[(i + n - 1) % n];
                let curr = pts[i];
                let next = pts[(i + 1) % n];
                let seg_next = next - curr;
                assert!(
                    seg_next.dot(s.tangent) > 0.0,
                    "Side {side} barrier reversed direction at sample {i}"
                );

                let u0 = (curr - prev).normalize_or_zero();
                let u1 = seg_next.normalize_or_zero();
                let turn_deg = u0.dot(u1).clamp(-1.0, 1.0).acos().to_degrees();
                assert!(
                    turn_deg < 20.0,
                    "Side {side} barrier has sharp kink {turn_deg:.1} deg at sample {i}"
                );

                for (j, other) in track.samples.iter().enumerate() {
                    let dist = curr.distance(other.pos);
                    assert!(
                        dist >= other.half_width + 1.5,
                        "Side {side} barrier {i} intrudes on centerline {j} ({dist:.2} m)"
                    );
                }
            }

            for i in 0..n {
                let a = pts[i];
                let b = pts[(i + 1) % n];
                for j in (i + 2)..n {
                    if i == 0 && j == n - 1 {
                        continue;
                    }
                    let c = pts[j];
                    let d = pts[(j + 1) % n];
                    assert!(
                        !segments_intersect(a, b, c, d),
                        "Side {side} barrier self-intersects between segments {i} and {j}"
                    );
                }
            }

            side_polylines.push(pts);
        }

        let mut min_lr = f32::MAX;
        for &lp in &side_polylines[0] {
            for &rp in &side_polylines[1] {
                min_lr = min_lr.min(lp.distance(rp));
            }
        }
        assert!(
            min_lr >= 18.0,
            "Left and right barriers pinched too close: {min_lr:.2} m"
        );
    }

    #[test]
    fn test_pad_barriers_remain_wide_and_smooth() {
        let track = Track::test_pad();
        for (i, s) in track.samples.iter().enumerate() {
            assert!(
                s.left_barrier_offset >= s.half_width + 7.0,
                "Test pad left barrier narrowed at {i}: {}",
                s.left_barrier_offset
            );
            assert!(
                s.right_barrier_offset >= s.half_width + 7.0,
                "Test pad right barrier narrowed at {i}: {}",
                s.right_barrier_offset
            );
        }
    }

    #[test]
    fn compute_smooth_barrier_offsets_handles_empty_slice() {
        assert_eq!(
            compute_smooth_barrier_offsets(&[], 1.35, 9.5, 1.0),
            [] as [f32; 0]
        );
    }
}
