//! Race session state machine, lap timing, ghost playback, and prop integration.

mod lap;
mod run_up;
mod track_limits;
mod types;

#[cfg(test)]
mod tests;

use crate::car::{CarInput, CarParams, CarState, step_car};
use crate::ghost::{GhostRecording, GhostSample};
use crate::props::PropWorld;
use crate::track::{Track, TrackProjection};

use run_up::{flying_start_car, flying_start_s, start_finish_crossing_frac};
use track_limits::{TrackLimitsStep, TrackLimitsTracker};

pub use types::{FLYING_START_BACKOFF_M, FLYING_START_SPEED_MPS, RunState, SessionEvent};

/// Complete single-track time-attack session with ghost PB tracking.
#[derive(Debug, Clone)]
pub struct GameSession {
    pub track: Track,
    pub params: CarParams,
    pub car: CarState,
    pub run_state: RunState,
    pub lap_time: f32,
    pub lap_number: u32,
    pub next_checkpoint: usize,
    pub last_s: f32,
    pub last_lap_time: Option<f32>,
    pub lap_invalidated: bool,
    pub last_lap_invalidated: bool,
    pub lap_invalid_flash_timer: f32,
    pub best_ghost: Option<GhostRecording>,
    pub current_recording: GhostRecording,
    pub next_sample_t: f32,
    pub ghost_delta: Option<f32>,
    pub new_best_flash_timer: f32,
    pub props: PropWorld,
    track_limits: TrackLimitsTracker,
}

impl GameSession {
    /// Arc-length `s` along `track` where the flying-start run-up begins.
    pub fn flying_start_s(track: &Track) -> f32 {
        flying_start_s(track)
    }

    pub fn new(track: Track, best_ghost: Option<GhostRecording>) -> Self {
        let best_ghost = best_ghost
            .filter(|g| g.is_current_rules() && g.track_id == track.id && !g.samples.is_empty());
        let start_s = flying_start_s(&track);
        let car = flying_start_car(&track, 0.0);
        let current_recording = GhostRecording::new(track.id.clone());
        let props = PropWorld::for_track(&track);
        Self {
            track,
            params: CarParams::default(),
            car,
            run_state: RunState::Ready,
            lap_time: 0.0,
            lap_number: 1,
            next_checkpoint: 0,
            last_s: start_s,
            last_lap_time: None,
            lap_invalidated: false,
            last_lap_invalidated: false,
            lap_invalid_flash_timer: 0.0,
            best_ghost,
            current_recording,
            next_sample_t: 0.0,
            ghost_delta: None,
            new_best_flash_timer: 0.0,
            props,
            track_limits: TrackLimitsTracker::default(),
        }
    }

    /// Resets the car to the flying-start run-up position waiting for throttle, preserving the best ghost.
    pub fn restart(&mut self) {
        let start_s = flying_start_s(&self.track);
        self.car = flying_start_car(&self.track, 0.0);
        self.run_state = RunState::Ready;
        self.lap_time = 0.0;
        self.lap_number = 1;
        self.next_checkpoint = 0;
        self.last_s = start_s;
        self.lap_invalidated = false;
        self.lap_invalid_flash_timer = 0.0;
        self.ghost_delta = None;
        self.new_best_flash_timer = 0.0;
        self.current_recording = GhostRecording::new(self.track.id.clone());
        self.next_sample_t = 0.0;
        self.props.reset();
        self.track_limits.reset(true);
    }

    /// Best lap time recorded so far, if any.
    pub fn best_lap_time(&self) -> Option<f32> {
        self.best_ghost.as_ref().map(|g| g.lap_time)
    }

    /// Ghost pose at the current lap time, if a best ghost exists and the lap is actively racing.
    pub fn ghost_pose(&self) -> Option<GhostSample> {
        let ghost = self.best_ghost.as_ref()?;
        match self.run_state {
            RunState::Ready | RunState::RunUp => None,
            RunState::Racing => ghost.sample_at_time(self.lap_time),
        }
    }

    /// Advances the session by `dt` seconds and returns any notable lap/start event.
    pub fn step(&mut self, input: CarInput, dt: f32) -> Option<SessionEvent> {
        if self.new_best_flash_timer > 0.0 {
            self.new_best_flash_timer = (self.new_best_flash_timer - dt).max(0.0);
        }
        if self.lap_invalid_flash_timer > 0.0 {
            self.lap_invalid_flash_timer = (self.lap_invalid_flash_timer - dt).max(0.0);
        }

        let input = input.clamped();
        if self.run_state == RunState::Ready {
            if input.throttle > 0.05 {
                let start_s = flying_start_s(&self.track);
                self.car = flying_start_car(&self.track, self.track.flying_start_speed_mps);
                self.run_state = RunState::RunUp;
                self.last_s = start_s;
            } else {
                return None;
            }
        }

        let prev_s = self.last_s;
        let prev_t = self.lap_time;
        let prev_pos = self.car.pos;

        step_car(&mut self.car, input, &self.track, &self.params, dt);
        self.props.step(&mut self.car, &self.track, dt);

        let proj = self.track.project_point(self.car.pos);
        let curr_s = proj.s;

        if self.run_state == RunState::RunUp {
            let event = self.step_run_up(prev_s, curr_s, dt);
            self.last_s = curr_s;
            return event;
        }

        let event = self.step_racing(prev_s, prev_t, prev_pos, proj, input, dt);
        self.last_s = curr_s;
        self.ghost_delta = self.compute_ghost_delta(curr_s);
        event
    }

    fn step_run_up(&mut self, prev_s: f32, curr_s: f32, dt: f32) -> Option<SessionEvent> {
        if let Some(frac) = start_finish_crossing_frac(prev_s, curr_s, self.track.total_length) {
            let remainder_t = (1.0 - frac) * dt;
            self.run_state = RunState::Racing;
            self.begin_flying_lap(remainder_t);
            self.ghost_delta = self.compute_ghost_delta(curr_s);
            Some(SessionEvent::Started)
        } else {
            self.lap_time = 0.0;
            self.ghost_delta = None;
            None
        }
    }

    fn step_racing(
        &mut self,
        prev_s: f32,
        prev_t: f32,
        prev_pos: glam::Vec2,
        proj: TrackProjection,
        input: CarInput,
        dt: f32,
    ) -> Option<SessionEvent> {
        self.lap_time += dt;
        let curr_s = proj.s;
        let mut event = None;

        if !self.lap_invalidated {
            let cut = self.track_limits.update(
                &self.car,
                TrackLimitsStep {
                    prev_s,
                    curr_s,
                    total_len: self.track.total_length,
                    world_dist: self.car.pos.distance(prev_pos),
                    lateral: proj.lateral,
                    curvature: proj.curvature,
                    input,
                    dt,
                },
            );
            if cut {
                self.lap_invalidated = true;
                self.lap_invalid_flash_timer = 3.0;
                event = Some(SessionEvent::CornerCut);
            }
        }

        self.advance_checkpoints(prev_s, curr_s);
        if let Some(lap_event) = self.update_lap_and_ghost(prev_s, curr_s, prev_t, dt) {
            event = Some(lap_event);
        }

        event
    }
}
