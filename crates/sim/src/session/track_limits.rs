//! Start/finish line crossing detection and corner-cut track-limit enforcement.

use crate::car::{CarInput, CarState};

/// Minimum centerline shortcut (meters) in a single inside off-track excursion to trigger a cut.
const CUT_SHORTCUT_THRESHOLD: f32 = 0.85;
/// Minimum arc length (meters) driven with 4 wheels off asphalt on inside grass to trigger a cut.
const CUT_INSIDE_DIST_THRESHOLD: f32 = 5.0;
/// Centerline shortcut (meters) large enough to invalidate regardless of speed/braking.
const BLATANT_SHORTCUT_THRESHOLD: f32 = 4.5;
/// Arc length (meters) driven on inside grass large enough to invalidate regardless of speed/braking.
const BLATANT_INSIDE_DIST_THRESHOLD: f32 = 14.0;
/// Cumulative smaller inside shortcuts (meters) across one lap that invalidate the lap.
const CUMULATIVE_SHORTCUT_THRESHOLD: f32 = 2.2;
/// Grace time (seconds) back on legal track before closing an off-track excursion.
const REJOIN_GRACE_SECS: f32 = 0.25;

/// Per-step inputs needed to evaluate track limits and corner cutting.
#[derive(Debug, Clone, Copy)]
pub(super) struct TrackLimitsStep {
    pub prev_s: f32,
    pub curr_s: f32,
    pub total_len: f32,
    pub world_dist: f32,
    pub lateral: f32,
    pub curvature: f32,
    pub input: CarInput,
    pub dt: f32,
}

/// Tracks off-track excursions and detects inside corner cuts across a lap.
#[derive(Debug, Clone, Default)]
pub(super) struct TrackLimitsTracker {
    off_track_active: bool,
    on_track_rejoin_timer: f32,
    excursion_entry_speed: f32,
    excursion_min_speed: f32,
    excursion_time: f32,
    excursion_throttle_time: f32,
    excursion_shortcut: f32,
    excursion_inside_dist: f32,
    lap_shortcut_accum: f32,
}

impl TrackLimitsTracker {
    /// Resets active excursion state, optionally clearing the per-lap cumulative shortcut counter.
    pub(super) fn reset(&mut self, clear_cumulative: bool) {
        self.off_track_active = false;
        self.on_track_rejoin_timer = 0.0;
        self.excursion_entry_speed = 0.0;
        self.excursion_min_speed = 0.0;
        self.excursion_time = 0.0;
        self.excursion_throttle_time = 0.0;
        self.excursion_shortcut = 0.0;
        self.excursion_inside_dist = 0.0;
        if clear_cumulative {
            self.lap_shortcut_accum = 0.0;
        }
    }

    /// Evaluates track-limit rules for one simulation step; returns `true` if a corner cut occurred.
    ///
    /// Asphalt is the legal track boundary. Straddling a curb (at least 1 wheel on asphalt) is legal;
    /// all 4 wheels off asphalt on the inside of a corner invalidates the lap unless the driver
    /// clearly slowed down.
    pub(super) fn update(&mut self, car: &CarState, step: TrackLimitsStep) -> bool {
        let off_track_wheels = car
            .wheel_surfaces
            .iter()
            .filter(|s| !s.is_legal_track())
            .count();
        let speed = car.vel.length();

        if off_track_wheels == 4 {
            return self.update_off_track(speed, step);
        }

        if self.off_track_active {
            return self.update_rejoin(step.dt);
        }

        false
    }

    fn update_off_track(&mut self, speed: f32, step: TrackLimitsStep) -> bool {
        if !self.off_track_active {
            self.off_track_active = true;
            self.excursion_entry_speed = speed;
            self.excursion_min_speed = speed;
        }
        self.on_track_rejoin_timer = 0.0;
        self.excursion_min_speed = self.excursion_min_speed.min(speed);
        self.excursion_time += step.dt;
        if step.input.throttle > 0.25 {
            self.excursion_throttle_time += step.dt;
        }

        let is_inside_corner = step.lateral * step.curvature > 0.0 && step.curvature.abs() > 0.004;
        if is_inside_corner {
            let ds = wrapped_arc_delta(step.prev_s, step.curr_s, step.total_len);
            self.excursion_shortcut += ds - step.world_dist;
            self.excursion_inside_dist += ds.max(0.0);
        }

        let slowed_down = self.is_slowed_down(speed);
        let is_cut = !slowed_down
            && (self.excursion_shortcut >= CUT_SHORTCUT_THRESHOLD
                || self.excursion_inside_dist >= CUT_INSIDE_DIST_THRESHOLD);
        let is_blatant_cut = self.excursion_shortcut >= BLATANT_SHORTCUT_THRESHOLD
            || self.excursion_inside_dist >= BLATANT_INSIDE_DIST_THRESHOLD;
        is_cut || is_blatant_cut
    }

    fn update_rejoin(&mut self, dt: f32) -> bool {
        self.on_track_rejoin_timer += dt;
        if self.on_track_rejoin_timer < REJOIN_GRACE_SECS {
            return false;
        }

        let mut cut = false;
        let slowed_down = self.is_slowed_down(self.excursion_min_speed);
        if !slowed_down && self.excursion_shortcut >= 0.30 {
            self.lap_shortcut_accum += self.excursion_shortcut;
            if self.lap_shortcut_accum >= CUMULATIVE_SHORTCUT_THRESHOLD {
                cut = true;
            }
        }
        self.reset(false);
        cut
    }

    fn is_slowed_down(&self, ref_speed: f32) -> bool {
        self.excursion_min_speed < 11.0
            || (self.excursion_entry_speed > 15.0
                && ref_speed < self.excursion_entry_speed * 0.55
                && self.excursion_throttle_time < self.excursion_time * 0.40)
    }
}

pub(super) fn wrapped_arc_delta(prev_s: f32, curr_s: f32, total_len: f32) -> f32 {
    let mut ds = curr_s - prev_s;
    if ds < -total_len * 0.5 {
        ds += total_len;
    } else if ds > total_len * 0.5 {
        ds -= total_len;
    }
    ds
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track::{SurfaceType, Track};

    fn car_with_surfaces(surfaces: [SurfaceType; 4], speed: f32) -> CarState {
        let track = Track::stuttgart_cup_ring();
        let mut car = CarState::at_start(&track);
        car.wheel_surfaces = surfaces;
        car.vel = glam::Vec2::new(speed, 0.0);
        car
    }

    fn inside_step(prev_s: f32, curr_s: f32, world_dist: f32, dt: f32) -> TrackLimitsStep {
        TrackLimitsStep {
            prev_s,
            curr_s,
            total_len: 1000.0,
            world_dist,
            lateral: 9.0,
            curvature: 0.02,
            input: CarInput {
                throttle: 1.0,
                brake: 0.0,
                steer: 0.0,
            },
            dt,
        }
    }

    #[test]
    fn wrapped_arc_delta_handles_start_finish_wrap() {
        let len = 1000.0;
        assert!((wrapped_arc_delta(995.0, 5.0, len) - 10.0).abs() < 1e-4);
        assert!((wrapped_arc_delta(5.0, 995.0, len) + 10.0).abs() < 1e-4);
        assert!((wrapped_arc_delta(100.0, 120.0, len) - 20.0).abs() < 1e-4);
    }

    #[test]
    fn cumulative_small_inside_cuts_invalidate_after_rejoin_grace() {
        let mut tracker = TrackLimitsTracker::default();
        let off_track = car_with_surfaces([SurfaceType::Grass; 4], 30.0);
        let on_track = car_with_surfaces([SurfaceType::Asphalt; 4], 30.0);

        // Five small inside excursions of ~0.5m shortcut each (< 0.85m single-cut threshold,
        // but >= 2.2m cumulative across the lap).
        let mut invalidated = false;
        for _ in 0..5 {
            assert!(!tracker.update(&off_track, inside_step(100.0, 102.0, 1.5, 0.05)));
            // Rejoin legal track for more than REJOIN_GRACE_SECS (0.25s).
            assert!(!tracker.update(&on_track, inside_step(102.0, 103.5, 1.5, 0.10)));
            if tracker.update(&on_track, inside_step(103.5, 106.5, 3.0, 0.20)) {
                invalidated = true;
                break;
            }
        }
        assert!(
            invalidated,
            "Cumulative inside shortcuts >= 2.2m should invalidate on rejoin"
        );
    }
}
