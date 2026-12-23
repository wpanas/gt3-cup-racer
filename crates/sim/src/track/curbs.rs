//! Curvature-driven gravel trap and racing-line curb placement.

use super::types::TrackSample;

const CORNER_K: f32 = 0.0125;
const ENTRY_PEAK_K: f32 = 0.036;

struct CornerRun {
    dir: i8,
    start: usize,
    len: usize,
    max_abs_k: f32,
    apex_offset: usize,
}

/// Assigns curvature-based gravel traps and FIA racing-line curbs across a closed track loop.
pub(super) fn assign_gravel_and_curbs(samples: &mut [TrackSample]) {
    let smooth_k = smooth_curvature_5(samples);
    assign_gravel_traps(samples, &smooth_k);
    assign_fia_curbs(samples, &smooth_k);
}

/// 5-sample circular moving average eliminates 1-sample Catmull-Rom curvature jitter.
fn smooth_curvature_5(samples: &[TrackSample]) -> Vec<f32> {
    let count = samples.len();
    (0..count)
        .map(|i| {
            let mut sum = 0.0f32;
            for d in -2isize..=2 {
                let idx = (i as isize + d).rem_euclid(count as isize) as usize;
                sum += samples[idx].curvature;
            }
            sum / 5.0
        })
        .collect()
}

fn assign_gravel_traps(samples: &mut [TrackSample], smooth_k: &[f32]) {
    for (i, sample) in samples.iter_mut().enumerate() {
        let k_smooth = smooth_k[i];
        sample.left_gravel = k_smooth < -0.0155;
        sample.right_gravel = k_smooth > 0.0155;
    }
    extend_gravel_traps(samples);
    bridge_gravel_gaps(samples);
}

fn extend_gravel_traps(samples: &mut [TrackSample]) {
    let count = samples.len();
    let base_samples = samples.to_vec();
    for i in 0..count {
        let p = base_samples[(i + count - 2) % count];
        let n = base_samples[(i + 2) % count];
        if p.left_gravel || n.left_gravel {
            samples[i].left_gravel = true;
        }
        if p.right_gravel || n.right_gravel {
            samples[i].right_gravel = true;
        }
    }
}

fn bridge_gravel_gaps(samples: &mut [TrackSample]) {
    let count = samples.len();
    let ext_samples = samples.to_vec();
    for i in 0..count {
        let has_before = |side_left: bool| -> bool {
            (1..=3).any(|d| {
                let s = &ext_samples[(i + count - d) % count];
                if side_left {
                    s.left_gravel
                } else {
                    s.right_gravel
                }
            })
        };
        let has_after = |side_left: bool| -> bool {
            (1..=3).any(|d| {
                let s = &ext_samples[(i + d) % count];
                if side_left {
                    s.left_gravel
                } else {
                    s.right_gravel
                }
            })
        };
        if has_before(true) && has_after(true) {
            samples[i].left_gravel = true;
        }
        if has_before(false) && has_after(false) {
            samples[i].right_gravel = true;
        }
    }
}

/// Assigns corner-aware FIA racing-line curbs across a closed track loop:
/// - Inner apex curbs on all corners (including fast sweepers).
/// - Outer exit curbs from around the apex through track-out on all corners.
/// - Outer entry curbs only before heavier braking / tighter corners (`max_abs_k >= ENTRY_PEAK_K`).
fn assign_fia_curbs(samples: &mut [TrackSample], smooth_k: &[f32]) {
    if samples.len() < 4 {
        return;
    }
    let runs = find_corner_runs(smooth_k);
    apply_fia_curb_runs(samples, &runs);
    close_curb_notches(samples);
}

fn find_corner_runs(smooth_k: &[f32]) -> Vec<CornerRun> {
    let count = smooth_k.len();
    let dir_at = |i: usize| -> i8 {
        let k = smooth_k[i];
        if k > CORNER_K {
            1
        } else if k < -CORNER_K {
            -1
        } else {
            0
        }
    };

    // Find a starting index where the direction changes so a wrap-around corner isn't split.
    let mut start_offset = 0usize;
    let first_dir = dir_at(0);
    if first_dir != 0 {
        for i in 1..count {
            if dir_at(i) != first_dir {
                start_offset = i;
                break;
            }
        }
    }

    let mut runs = Vec::new();
    let mut pos = 0usize;
    while pos < count {
        let idx = (start_offset + pos) % count;
        let dir = dir_at(idx);
        if dir == 0 {
            pos += 1;
            continue;
        }
        let run_start = idx;
        let mut len = 0usize;
        let mut max_abs_k = 0.0f32;
        let mut apex_offset = 0usize;
        while pos < count {
            let cur_idx = (start_offset + pos) % count;
            if dir_at(cur_idx) != dir {
                break;
            }
            let ak = smooth_k[cur_idx].abs();
            if ak > max_abs_k {
                max_abs_k = ak;
                apex_offset = len;
            }
            len += 1;
            pos += 1;
        }
        if len >= 4 {
            runs.push(CornerRun {
                dir,
                start: run_start,
                len,
                max_abs_k,
                apex_offset,
            });
        }
    }
    runs
}

fn apply_fia_curb_runs(samples: &mut [TrackSample], runs: &[CornerRun]) {
    let count = samples.len();
    let mark_range = |samples: &mut [TrackSample], is_left: bool, from: isize, to: isize| {
        for k in from..=to {
            let idx = k.rem_euclid(count as isize) as usize;
            if is_left {
                samples[idx].left_curb = true;
            } else {
                samples[idx].right_curb = true;
            }
        }
    };

    for run in runs {
        let inner_is_left = run.dir > 0;
        let outer_is_left = !inner_is_left;
        let start = run.start as isize;
        let end = start + run.len as isize - 1;
        let apex = start + run.apex_offset as isize;
        let is_tight = run.max_abs_k >= ENTRY_PEAK_K;

        // Inner apex curb: core corner + 2 samples lead-in/lead-out.
        mark_range(samples, inner_is_left, start - 2, end + 2);

        // Outer exit curb: from late-apex through track-out.
        let exit_start = apex.max(end - 3);
        let exit_ext = if is_tight { 8 } else { 6 };
        mark_range(samples, outer_is_left, exit_start, end + exit_ext);

        // Outer entry curb: only before heavier braking / tighter corners.
        if is_tight {
            mark_range(samples, outer_is_left, start - 7, start + 1);
        }
    }
}

fn close_curb_notches(samples: &mut [TrackSample]) {
    let count = samples.len();
    // Close tiny 1-2 sample bare notches between consecutive curb runs on the same side.
    for is_left in [true, false] {
        let orig: Vec<bool> = samples
            .iter()
            .map(|s| if is_left { s.left_curb } else { s.right_curb })
            .collect();
        for i in 0..count {
            if orig[i] {
                continue;
            }
            let prev1 = orig[(i + count - 1) % count];
            let prev2 = orig[(i + count - 2) % count];
            let next1 = orig[(i + 1) % count];
            let next2 = orig[(i + 2) % count];
            if (prev1 && (next1 || next2)) || (prev2 && next1) {
                if is_left {
                    samples[i].left_curb = true;
                } else {
                    samples[i].right_curb = true;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track::Track;
    use glam::Vec2;

    #[test]
    fn stuttgart_cup_ring_has_fia_racing_line_curbs_and_clean_straights() {
        let track = Track::stuttgart_cup_ring();
        let n = track.samples.len();

        // Start/finish straight (0..60 m) should remain curb-free on both sides.
        for s in &track.samples {
            if s.s < 60.0 {
                assert!(
                    !s.left_curb && !s.right_curb,
                    "Expected clean straight at s={:.1}m, got left={} right={}",
                    s.s,
                    s.left_curb,
                    s.right_curb
                );
            }
        }

        let mut inner_curb_samples = 0usize;
        let mut outer_curb_samples = 0usize;
        let mut any_curb_samples = 0usize;
        let mut bare_samples = 0usize;

        for s in &track.samples {
            if s.left_curb || s.right_curb {
                any_curb_samples += 1;
            } else {
                bare_samples += 1;
            }
            if (s.curvature > 0.0125 && s.left_curb) || (s.curvature < -0.0125 && s.right_curb) {
                inner_curb_samples += 1;
            }
            if (s.curvature > 0.0125 && s.right_curb) || (s.curvature < -0.0125 && s.left_curb) {
                outer_curb_samples += 1;
            }
        }

        assert!(
            inner_curb_samples > 40,
            "Expected inner apex curbs across corners, got {inner_curb_samples}"
        );
        assert!(
            outer_curb_samples > 30,
            "Expected outer entry/exit curbs across corners, got {outer_curb_samples}"
        );
        assert!(
            any_curb_samples * 5 >= n,
            "Expected at least 20% curb coverage, got {any_curb_samples}/{n}"
        );
        assert!(
            bare_samples * 4 >= n,
            "Expected at least 25% bare straights/non-curb sections, got {bare_samples}/{n}"
        );
    }

    #[test]
    fn test_pad_has_no_curbs() {
        let track = Track::test_pad();
        for (i, s) in track.samples.iter().enumerate() {
            assert!(
                !s.left_curb && !s.right_curb,
                "Expected no curbs on test_pad at sample {i}"
            );
        }
    }

    #[test]
    fn assign_fia_curbs_ignores_tiny_sample_slices() {
        let mut tiny = vec![
            TrackSample {
                pos: Vec2::ZERO,
                tangent: Vec2::X,
                normal: Vec2::new(0.0, -1.0),
                s: 0.0,
                curvature: 0.05,
                half_width: 7.0,
                left_barrier_offset: 14.0,
                right_barrier_offset: 14.0,
                left_curb: false,
                right_curb: false,
                left_gravel: false,
                right_gravel: false,
                elevation: 0.0,
                grade: 0.0,
                vertical_curvature: 0.0,
                bank: 0.0,
            };
            3
        ];
        assign_fia_curbs(&mut tiny, &[0.05, 0.05, 0.05]);
        assert!(tiny.iter().all(|s| !s.left_curb && !s.right_curb));
    }
}
