//! Standing-start and flying-start run-up initialization and start/finish crossing math.

use crate::car::CarState;
use crate::track::Track;

use super::types::FLYING_START_BACKOFF_M;

/// Arc-length `s` along `track` where the flying-start run-up begins.
pub(super) fn flying_start_s(track: &Track) -> f32 {
    (track.total_length - FLYING_START_BACKOFF_M).rem_euclid(track.total_length)
}

/// Spawns the car at the flying-start position aligned parallel to the main straight.
pub(super) fn flying_start_car(track: &Track, speed_mps: f32) -> CarState {
    let start_s = flying_start_s(track);
    let mut car = CarState::at_track_s(track, start_s, speed_mps);
    let straight_heading = track.start_heading();
    let straight_fwd = glam::Vec2::new(straight_heading.cos(), -straight_heading.sin());
    let straight_left = glam::Vec2::new(-straight_heading.sin(), -straight_heading.cos());
    let finish_pos = track.sample_at_s(0.0).pos;
    let straight_offset = (finish_pos - car.pos).dot(straight_left).clamp(-2.2, 2.2);
    car.pos += straight_left * straight_offset;
    car.elevation = track.project_point(car.pos).elevation;
    car.heading = straight_heading;
    car.vel = straight_fwd * speed_mps.max(0.0);
    car
}

/// Returns the normalized crossing fraction `[0.0, 1.0]` within the timestep if
/// `prev_s` -> `curr_s` wrapped across Start/Finish (`s = 0`).
pub(super) fn start_finish_crossing_frac(prev_s: f32, curr_s: f32, total_len: f32) -> Option<f32> {
    if prev_s > total_len * 0.80 && curr_s < total_len * 0.20 {
        let d_before = (total_len - prev_s).max(0.0);
        let d_after = curr_s.max(0.0);
        let frac = if (d_before + d_after) > 1e-4 {
            (d_before / (d_before + d_after)).clamp(0.0, 1.0)
        } else {
            0.5
        };
        Some(frac)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_finish_crossing_frac_computes_ratio_and_fallback() {
        assert_eq!(start_finish_crossing_frac(100.0, 110.0, 1000.0), None);
        let frac = start_finish_crossing_frac(995.0, 5.0, 1000.0).unwrap();
        assert!((frac - 0.5).abs() < 1e-5);
        let frac = start_finish_crossing_frac(998.0, 6.0, 1000.0).unwrap();
        assert!((frac - 0.25).abs() < 1e-5);
        // Zero-distance wrap (e.g. prev_s == total_len, curr_s == 0.0) falls back to 0.5.
        assert_eq!(start_finish_crossing_frac(1000.0, 0.0, 1000.0), Some(0.5));
    }
}
