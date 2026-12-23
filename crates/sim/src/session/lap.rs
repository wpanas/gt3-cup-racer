//! Lap completion handling, best-lap promotion, and ghost-recording updates.

use crate::ghost::{GHOST_SAMPLE_INTERVAL, GhostRecording, GhostSample};

use super::GameSession;
use super::run_up::start_finish_crossing_frac;
use super::types::SessionEvent;

impl GameSession {
    /// Advances sequential sector checkpoints when the car crosses the next target arc length.
    pub(super) fn advance_checkpoints(&mut self, prev_s: f32, curr_s: f32) {
        let len = self.track.total_length;
        if self.next_checkpoint < self.track.checkpoints.len() {
            let target_s = self.track.checkpoints[self.next_checkpoint] * len;
            // Allow crossing checkpoint normally (avoid false trigger near s=0 wrap).
            if curr_s >= target_s && prev_s < target_s + 25.0 && (curr_s - prev_s).abs() < len * 0.5
            {
                self.next_checkpoint += 1;
            }
        }
    }

    /// Handles start/finish crossing (completing a lap and starting the next) or records a ghost sample.
    pub(super) fn update_lap_and_ghost(
        &mut self,
        prev_s: f32,
        curr_s: f32,
        prev_t: f32,
        dt: f32,
    ) -> Option<SessionEvent> {
        let len = self.track.total_length;
        if let Some(frac) = start_finish_crossing_frac(prev_s, curr_s, len)
            && self.next_checkpoint >= self.track.checkpoints.len()
        {
            let completed_time = prev_t + frac * dt;
            let remainder_t = (1.0 - frac) * dt;
            let event = self.complete_lap(completed_time);
            self.lap_number += 1;
            self.begin_flying_lap(remainder_t);
            return Some(event);
        }

        if self.lap_time >= self.next_sample_t {
            self.current_recording.samples.push(GhostSample::from_car(
                self.lap_time,
                curr_s,
                &self.car,
            ));
            self.next_sample_t += GHOST_SAMPLE_INTERVAL;
        }
        None
    }

    fn complete_lap(&mut self, completed_time: f32) -> SessionEvent {
        self.last_lap_time = Some(completed_time);

        if self.lap_invalidated {
            self.last_lap_invalidated = true;
            return SessionEvent::InvalidatedLap(completed_time);
        }

        self.last_lap_invalidated = false;
        self.current_recording.samples.push(GhostSample::from_car(
            completed_time,
            self.track.total_length,
            &self.car,
        ));
        self.current_recording.lap_time = completed_time;

        let is_new_best = self
            .best_ghost
            .as_ref()
            .is_none_or(|best| completed_time < best.lap_time);

        if is_new_best {
            self.best_ghost = Some(self.current_recording.clone());
            self.new_best_flash_timer = 3.0;
            SessionEvent::NewBestLap(completed_time)
        } else {
            SessionEvent::CompletedLap(completed_time)
        }
    }

    /// Resets per-lap timing, track-limit state, and ghost recording for a new flying lap.
    pub(super) fn begin_flying_lap(&mut self, initial_lap_time: f32) {
        self.lap_time = initial_lap_time;
        self.next_checkpoint = 0;
        self.lap_invalidated = false;
        self.track_limits.reset(true);
        self.current_recording = GhostRecording::new(self.track.id.clone());
        self.current_recording
            .samples
            .push(GhostSample::from_car(0.0, 0.0, &self.car));
        self.next_sample_t = GHOST_SAMPLE_INTERVAL;
    }

    /// Live ghost time delta (negative = faster than PB, positive = slower).
    pub(super) fn compute_ghost_delta(&self, curr_s: f32) -> Option<f32> {
        self.best_ghost
            .as_ref()
            .and_then(|g| g.time_at_progress(curr_s))
            .map(|ghost_t| self.lap_time - ghost_t)
    }
}
