use crate::car::{CarInput, CarParams, CarState, step_car};
use crate::ghost::{GHOST_SAMPLE_INTERVAL, GhostRecording, GhostSample};
use crate::props::PropWorld;
use crate::track::Track;

/// Distance (meters) before Start/Finish where a flying-start run-up begins (straightaway after final corner exit).
pub const FLYING_START_BACKOFF_M: f32 = 130.0;
/// Initial rolling speed (m/s, ~131 km/h) matching a real flying lap at 130 m before Start/Finish.
pub const FLYING_START_SPEED_MPS: f32 = 36.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunState {
    /// Car sits at the run-up position waiting for the player to press accelerate on initial launch.
    Ready,
    /// Rolling approach to Start/Finish before the timed lap begins.
    RunUp,
    /// Active timed lap(s).
    Racing,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SessionEvent {
    Started,
    CornerCut,
    CompletedLap(f32),
    NewBestLap(f32),
    InvalidatedLap(f32),
}

/// Minimum centerline shortcut (meters) in a single inside off-track excursion to trigger a cut.
const CUT_SHORTCUT_THRESHOLD: f32 = 0.85;
/// Minimum arc length (meters) driven with 3+ wheels on inside grass to trigger a cut.
const CUT_INSIDE_DIST_THRESHOLD: f32 = 5.0;
/// Centerline shortcut (meters) large enough to invalidate regardless of speed/braking.
const BLATANT_SHORTCUT_THRESHOLD: f32 = 4.5;
/// Arc length (meters) driven on inside grass large enough to invalidate regardless of speed/braking.
const BLATANT_INSIDE_DIST_THRESHOLD: f32 = 14.0;
/// Cumulative smaller inside shortcuts (meters) across one lap that invalidate the lap.
const CUMULATIVE_SHORTCUT_THRESHOLD: f32 = 2.2;
/// Grace time (seconds) back on legal track before closing an off-track excursion.
const REJOIN_GRACE_SECS: f32 = 0.25;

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

impl GameSession {
    /// Arc-length `s` along `track` where the flying-start run-up begins.
    pub fn flying_start_s(track: &Track) -> f32 {
        (track.total_length - FLYING_START_BACKOFF_M).rem_euclid(track.total_length)
    }

    /// Spawns the car at the flying-start position aligned parallel to the main straight.
    fn flying_start_car(track: &Track, speed_mps: f32) -> CarState {
        let start_s = Self::flying_start_s(track);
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

    pub fn new(track: Track, best_ghost: Option<GhostRecording>) -> Self {
        let best_ghost = best_ghost
            .filter(|g| g.is_current_rules() && g.track_id == track.id && !g.samples.is_empty());
        let start_s = Self::flying_start_s(&track);
        let car = Self::flying_start_car(&track, 0.0);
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
            off_track_active: false,
            on_track_rejoin_timer: 0.0,
            excursion_entry_speed: 0.0,
            excursion_min_speed: 0.0,
            excursion_time: 0.0,
            excursion_throttle_time: 0.0,
            excursion_shortcut: 0.0,
            excursion_inside_dist: 0.0,
            lap_shortcut_accum: 0.0,
        }
    }

    /// Resets the car to the flying-start run-up position waiting for throttle, preserving the best ghost.
    pub fn restart(&mut self) {
        let start_s = Self::flying_start_s(&self.track);
        self.car = Self::flying_start_car(&self.track, 0.0);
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
        self.reset_excursion_state(true);
    }

    fn reset_excursion_state(&mut self, clear_cumulative: bool) {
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
    #[expect(
        clippy::too_many_lines,
        clippy::cognitive_complexity,
        reason = "tech-debt: pre-existing oversized function; split in follow-up refactor"
    )]
    pub fn step(&mut self, input: CarInput, dt: f32) -> Option<SessionEvent> {
        if self.new_best_flash_timer > 0.0 {
            self.new_best_flash_timer = (self.new_best_flash_timer - dt).max(0.0);
        }
        if self.lap_invalid_flash_timer > 0.0 {
            self.lap_invalid_flash_timer = (self.lap_invalid_flash_timer - dt).max(0.0);
        }

        let input = input.clamped();
        let mut event = None;

        if self.run_state == RunState::Ready {
            if input.throttle > 0.05 {
                let start_s = Self::flying_start_s(&self.track);
                self.car = Self::flying_start_car(&self.track, FLYING_START_SPEED_MPS);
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
        let len = self.track.total_length;

        if self.run_state == RunState::RunUp {
            let crossed_start = prev_s > len * 0.80 && curr_s < len * 0.20;
            if crossed_start {
                let d_before = (len - prev_s).max(0.0);
                let d_after = curr_s.max(0.0);
                let frac = if (d_before + d_after) > 1e-4 {
                    (d_before / (d_before + d_after)).clamp(0.0, 1.0)
                } else {
                    0.5
                };
                let remainder_t = (1.0 - frac) * dt;

                self.run_state = RunState::Racing;
                self.lap_time = remainder_t;
                self.next_checkpoint = 0;
                self.lap_invalidated = false;
                self.reset_excursion_state(true);
                self.current_recording = GhostRecording::new(self.track.id.clone());
                self.current_recording
                    .samples
                    .push(GhostSample::from_car(0.0, 0.0, &self.car));
                self.next_sample_t = GHOST_SAMPLE_INTERVAL;
                event = Some(SessionEvent::Started);
                self.ghost_delta = self
                    .best_ghost
                    .as_ref()
                    .and_then(|g| g.time_at_progress(curr_s))
                    .map(|ghost_t| self.lap_time - ghost_t);
            } else {
                self.lap_time = 0.0;
                self.ghost_delta = None;
            }
            self.last_s = curr_s;
            return event;
        }

        self.lap_time += dt;

        // Track-limit / corner-cutting detection: asphalt is the legal track boundary.
        // Straddling a curb (at least 1 wheel on asphalt) is legal; all 4 wheels off
        // asphalt on the inside of a corner invalidates the lap unless the driver clearly slowed down.
        if !self.lap_invalidated {
            let off_track_wheels = self
                .car
                .wheel_surfaces
                .iter()
                .filter(|s| !s.is_legal_track())
                .count();
            let world_dist = self.car.pos.distance(prev_pos);
            let ds = wrapped_arc_delta(prev_s, curr_s, len);
            let speed = self.car.vel.length();
            let is_inside_corner =
                proj.lateral * proj.curvature > 0.0 && proj.curvature.abs() > 0.004;

            if off_track_wheels == 4 {
                if !self.off_track_active {
                    self.off_track_active = true;
                    self.excursion_entry_speed = speed;
                    self.excursion_min_speed = speed;
                }
                self.on_track_rejoin_timer = 0.0;
                self.excursion_min_speed = self.excursion_min_speed.min(speed);
                self.excursion_time += dt;
                if input.throttle > 0.25 {
                    self.excursion_throttle_time += dt;
                }
                if is_inside_corner {
                    self.excursion_shortcut += ds - world_dist;
                    self.excursion_inside_dist += ds.max(0.0);
                }

                let slowed_down = self.excursion_min_speed < 11.0
                    || (self.excursion_entry_speed > 15.0
                        && speed < self.excursion_entry_speed * 0.55
                        && self.excursion_throttle_time < self.excursion_time * 0.40);
                let is_cut = !slowed_down
                    && (self.excursion_shortcut >= CUT_SHORTCUT_THRESHOLD
                        || self.excursion_inside_dist >= CUT_INSIDE_DIST_THRESHOLD);
                let is_blatant_cut = self.excursion_shortcut >= BLATANT_SHORTCUT_THRESHOLD
                    || self.excursion_inside_dist >= BLATANT_INSIDE_DIST_THRESHOLD;
                if is_cut || is_blatant_cut {
                    self.lap_invalidated = true;
                    self.lap_invalid_flash_timer = 3.0;
                    event = Some(SessionEvent::CornerCut);
                }
            } else if self.off_track_active {
                self.on_track_rejoin_timer += dt;
                if self.on_track_rejoin_timer >= REJOIN_GRACE_SECS {
                    let slowed_down = self.excursion_min_speed < 11.0
                        || (self.excursion_entry_speed > 15.0
                            && self.excursion_min_speed < self.excursion_entry_speed * 0.55
                            && self.excursion_throttle_time < self.excursion_time * 0.40);
                    if !slowed_down && self.excursion_shortcut >= 0.30 {
                        self.lap_shortcut_accum += self.excursion_shortcut;
                        if self.lap_shortcut_accum >= CUMULATIVE_SHORTCUT_THRESHOLD {
                            self.lap_invalidated = true;
                            self.lap_invalid_flash_timer = 3.0;
                            event = Some(SessionEvent::CornerCut);
                        }
                    }
                    self.reset_excursion_state(false);
                }
            }
        }

        // Check sequential sector checkpoints.
        if self.next_checkpoint < self.track.checkpoints.len() {
            let target_s = self.track.checkpoints[self.next_checkpoint] * len;
            // Allow crossing checkpoint normally (avoid false trigger near s=0 wrap).
            if curr_s >= target_s && prev_s < target_s + 25.0 && (curr_s - prev_s).abs() < len * 0.5
            {
                self.next_checkpoint += 1;
            }
        }

        // Detect start/finish crossing when all checkpoints were hit.
        let crossed_finish = prev_s > len * 0.80 && curr_s < len * 0.20;
        if crossed_finish && self.next_checkpoint >= self.track.checkpoints.len() {
            let d_before = (len - prev_s).max(0.0);
            let d_after = curr_s.max(0.0);
            let frac = if (d_before + d_after) > 1e-4 {
                (d_before / (d_before + d_after)).clamp(0.0, 1.0)
            } else {
                0.5
            };
            let completed_time = prev_t + frac * dt;
            let remainder_t = (1.0 - frac) * dt;

            self.last_lap_time = Some(completed_time);

            if self.lap_invalidated {
                self.last_lap_invalidated = true;
                event = Some(SessionEvent::InvalidatedLap(completed_time));
            } else {
                self.last_lap_invalidated = false;
                self.current_recording.samples.push(GhostSample::from_car(
                    completed_time,
                    len,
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
                    event = Some(SessionEvent::NewBestLap(completed_time));
                } else {
                    event = Some(SessionEvent::CompletedLap(completed_time));
                }
            }

            // Start next flying lap cleanly.
            self.lap_number += 1;
            self.lap_time = remainder_t;
            self.next_checkpoint = 0;
            self.lap_invalidated = false;
            self.reset_excursion_state(true);
            self.current_recording = GhostRecording::new(self.track.id.clone());
            self.current_recording
                .samples
                .push(GhostSample::from_car(0.0, 0.0, &self.car));
            self.next_sample_t = GHOST_SAMPLE_INTERVAL;
        } else if self.lap_time >= self.next_sample_t {
            self.current_recording.samples.push(GhostSample::from_car(
                self.lap_time,
                curr_s,
                &self.car,
            ));
            self.next_sample_t += GHOST_SAMPLE_INTERVAL;
        }

        self.last_s = curr_s;

        // Live ghost time delta (negative = faster than PB, positive = slower).
        self.ghost_delta = self
            .best_ghost
            .as_ref()
            .and_then(|g| g.time_at_progress(curr_s))
            .map(|ghost_t| self.lap_time - ghost_t);

        event
    }
}

fn wrapped_arc_delta(prev_s: f32, curr_s: f32, total_len: f32) -> f32 {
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

    #[test]
    #[expect(
        clippy::cognitive_complexity,
        reason = "tech-debt: pre-existing integration test; split in follow-up refactor"
    )]
    fn session_waits_for_throttle_launches_run_up_and_restart_preserves_best() {
        let track = Track::stuttgart_cup_ring();
        let mut session = GameSession::new(track.clone(), None);
        let dt = 1.0 / 120.0;

        // Inject a best ghost to verify it stays hidden during Ready and RunUp.
        let mut pb = GhostRecording::new(track.id);
        pb.lap_time = 31.5;
        pb.samples
            .push(GhostSample::from_car(0.0, 0.0, &session.car));
        session.best_ghost = Some(pb);

        // Steering or braking while Ready does not start the run-up.
        assert_eq!(
            session.step(
                CarInput {
                    throttle: 0.0,
                    brake: 1.0,
                    steer: 1.0,
                },
                dt
            ),
            None
        );
        assert_eq!(session.run_state, RunState::Ready);
        assert_eq!(session.lap_time, 0.0);
        assert!(session.ghost_pose().is_none());

        // Pressing throttle launches into rolling RunUp (untimed, ghost still hidden).
        let ev = session.step(
            CarInput {
                throttle: 1.0,
                brake: 0.0,
                steer: 0.0,
            },
            dt,
        );
        assert_eq!(ev, None);
        assert_eq!(session.run_state, RunState::RunUp);
        assert_eq!(session.lap_time, 0.0);
        assert!(session.car.vel.length() > FLYING_START_SPEED_MPS * 0.9);
        assert!(session.ghost_pose().is_none());

        // Drive across Start/Finish to trigger Racing and Started event.
        let mut started = false;
        for _ in 0..800 {
            if session.step(
                CarInput {
                    throttle: 1.0,
                    brake: 0.0,
                    steer: 0.0,
                },
                dt,
            ) == Some(SessionEvent::Started)
            {
                started = true;
                break;
            }
        }
        assert!(
            started,
            "Crossing Start/Finish from RunUp should emit Started"
        );
        assert_eq!(session.run_state, RunState::Racing);
        assert!(session.lap_time > 0.0 && session.lap_time <= dt);
        assert!(session.ghost_pose().is_some());

        // Restarting waits in Ready at the run-up position and preserves best_ghost.
        session.restart();
        assert_eq!(session.run_state, RunState::Ready);
        assert_eq!(session.lap_time, 0.0);
        assert_eq!(session.car.vel.length(), 0.0);
        assert_eq!(session.best_lap_time(), Some(31.5));
        assert!(session.ghost_pose().is_none());
        assert!(!session.lap_invalidated);

        // Pressing throttle after restart launches back into rolling RunUp.
        let ev = session.step(
            CarInput {
                throttle: 1.0,
                brake: 0.0,
                steer: 0.0,
            },
            dt,
        );
        assert_eq!(ev, None);
        assert_eq!(session.run_state, RunState::RunUp);
        assert!(session.car.vel.length() > FLYING_START_SPEED_MPS * 0.9);
    }

    #[test]
    fn run_up_does_not_invalidate_lap_before_start_line() {
        let track = Track::stuttgart_cup_ring();
        let mut session = GameSession::new(track.clone(), None);
        session.restart();
        assert_eq!(session.run_state, RunState::Ready);
        let dt = 1.0 / 120.0;
        session.step(
            CarInput {
                throttle: 1.0,
                brake: 0.0,
                steer: 0.0,
            },
            dt,
        );
        assert_eq!(session.run_state, RunState::RunUp);

        // Drive off-track during RunUp; corner-cut detection should stay inactive until Racing.
        for _ in 0..60 {
            let ev = session.step(
                CarInput {
                    throttle: 1.0,
                    brake: 0.0,
                    steer: 0.6,
                },
                dt,
            );
            assert_ne!(ev, Some(SessionEvent::CornerCut));
        }
        assert!(!session.lap_invalidated);
    }

    fn find_left_corner_sample(track: &Track) -> usize {
        track
            .samples
            .iter()
            .position(|s| {
                s.left_curb
                    && s.curvature > 0.016
                    && s.left_barrier_offset >= s.half_width + track.curb_width + 4.0
            })
            .expect("Track should have a left corner with inside grass clearance")
    }

    fn place_car_along_track(
        session: &mut GameSession,
        sample_idx: usize,
        lateral: f32,
        speed: f32,
    ) {
        let s = &session.track.samples[sample_idx];
        session.run_state = RunState::Racing;
        session.car.pos = s.pos + s.normal * lateral;
        session.car.heading = (-s.tangent.y).atan2(s.tangent.x);
        session.car.vel = s.tangent * speed;
        session.car.angular_vel = 0.0;
        session.last_s = session.track.project_point(session.car.pos).s;
    }

    #[test]
    fn curb_riding_does_not_invalidate_lap() {
        let track = Track::stuttgart_cup_ring();
        let mut session = GameSession::new(track.clone(), None);
        let idx = find_left_corner_sample(&track);
        // Car center right on the curb/edge so inside wheels are on curb (8.0m) and outside wheels on asphalt (~6.1m).
        // Straddling the curb with at least one wheel on asphalt is legal track.
        place_car_along_track(&mut session, idx, track.samples[idx].half_width + 0.5, 28.0);
        let dt = 1.0 / 120.0;
        for _ in 0..45 {
            let ev = session.step(
                CarInput {
                    throttle: 0.6,
                    brake: 0.0,
                    steer: 0.3,
                },
                dt,
            );
            assert_ne!(ev, Some(SessionEvent::CornerCut));
        }
        assert!(!session.lap_invalidated);
    }

    #[test]
    fn inside_corner_cut_on_grass_invalidates_lap_and_blocks_best_time() {
        let track = Track::stuttgart_cup_ring();
        let mut session = GameSession::new(track.clone(), None);
        let idx = find_left_corner_sample(&track);
        // Place car well onto the inside grass of the left corner and drive forward at racing speed.
        let inside_grass_lat = track.samples[idx].half_width + track.curb_width + 2.2;
        place_car_along_track(&mut session, idx, inside_grass_lat, 32.0);
        let dt = 1.0 / 120.0;
        let mut saw_cut = false;
        for _ in 0..120 {
            if session.step(
                CarInput {
                    throttle: 1.0,
                    brake: 0.0,
                    steer: 0.0,
                },
                dt,
            ) == Some(SessionEvent::CornerCut)
            {
                saw_cut = true;
                break;
            }
        }
        assert!(saw_cut, "Cutting inside across grass should emit CornerCut");
        assert!(session.lap_invalidated);

        // Simulate completing all checkpoints and crossing start/finish while invalidated.
        session.next_checkpoint = track.checkpoints.len();
        session.last_s = track.total_length - 1.5;
        let last_sample = track.samples.last().unwrap();
        session.car.pos = last_sample.pos;
        session.car.heading = (-last_sample.tangent.y).atan2(last_sample.tangent.x);
        session.car.vel = last_sample.tangent * 35.0;

        let mut finish_event = None;
        for _ in 0..20 {
            let ev = session.step(
                CarInput {
                    throttle: 1.0,
                    brake: 0.0,
                    steer: 0.0,
                },
                dt,
            );
            if matches!(ev, Some(SessionEvent::InvalidatedLap(_))) {
                finish_event = ev;
                break;
            }
        }
        assert!(
            matches!(finish_event, Some(SessionEvent::InvalidatedLap(_))),
            "Crossing finish on an invalidated lap should emit InvalidatedLap, got {finish_event:?}"
        );
        assert!(
            session.best_ghost.is_none(),
            "Invalidated lap must not set best ghost"
        );
        assert!(session.last_lap_invalidated);
        assert!(!session.lap_invalidated, "Next lap should start clean");
    }

    #[test]
    fn running_wide_outside_corner_does_not_invalidate_lap() {
        let track = Track::stuttgart_cup_ring();
        let mut session = GameSession::new(track.clone(), None);
        let idx = find_left_corner_sample(&track);
        // Outside of a left corner is negative lateral.
        let outside_lat = -(track.samples[idx].half_width + 2.5);
        place_car_along_track(&mut session, idx, outside_lat, 25.0);
        let dt = 1.0 / 120.0;
        for _ in 0..90 {
            let ev = session.step(
                CarInput {
                    throttle: 0.5,
                    brake: 0.0,
                    steer: 0.2,
                },
                dt,
            );
            assert_ne!(ev, Some(SessionEvent::CornerCut));
        }
        assert!(!session.lap_invalidated);
    }

    #[test]
    fn inside_offtrack_with_major_slowdown_is_forgiven() {
        let track = Track::stuttgart_cup_ring();
        let mut session = GameSession::new(track.clone(), None);
        let idx = find_left_corner_sample(&track);
        let inside_grass_lat = track.samples[idx].half_width + track.curb_width + 1.8;
        // Very slow excursion (braking / spun speed ~8 m/s) loses time vs reference speed.
        place_car_along_track(&mut session, idx, inside_grass_lat, 8.0);
        let dt = 1.0 / 120.0;
        for _ in 0..45 {
            let ev = session.step(
                CarInput {
                    throttle: 0.0,
                    brake: 0.4,
                    steer: 0.0,
                },
                dt,
            );
            assert_ne!(ev, Some(SessionEvent::CornerCut));
        }
        assert!(!session.lap_invalidated);
    }

    #[test]
    fn brief_inside_grass_brush_within_tolerance_is_forgiven() {
        let track = Track::stuttgart_cup_ring();
        let mut session = GameSession::new(track.clone(), None);
        let idx = find_left_corner_sample(&track);
        // Car dips just past the curb (3 wheels barely on grass) for ~0.05s before steering back.
        let inside_grass_lat = track.samples[idx].half_width + track.curb_width + 0.35;
        place_car_along_track(&mut session, idx, inside_grass_lat, 22.0);
        let dt = 1.0 / 120.0;
        for _ in 0..6 {
            let ev = session.step(
                CarInput {
                    throttle: 0.6,
                    brake: 0.0,
                    steer: -0.8,
                },
                dt,
            );
            assert_ne!(ev, Some(SessionEvent::CornerCut));
        }
        assert!(!session.lap_invalidated);
    }

    #[test]
    fn diagonal_corner_cut_entering_from_straight_invalidates_lap() {
        let track = Track::stuttgart_cup_ring();
        let mut session = GameSession::new(track.clone(), None);
        let apex_idx = find_left_corner_sample(&track);
        let n = track.samples.len();
        let entry_idx = (apex_idx + n - 18) % n;
        let exit_idx = (apex_idx + 14) % n;

        // Place car on the inside asphalt edge entering the left corner, aimed straight at
        // the inside edge of the exit (cutting straight across the inside grass apex).
        let entry_s = &track.samples[entry_idx];
        let exit_s = &track.samples[exit_idx];
        let start_pos = entry_s.pos + entry_s.normal * (entry_s.half_width - 1.5);
        let target_pos = exit_s.pos + exit_s.normal * (exit_s.half_width - 1.5);
        let dir = (target_pos - start_pos).normalize();

        session.run_state = RunState::Racing;
        session.car.pos = start_pos;
        session.car.heading = (-dir.y).atan2(dir.x);
        session.car.vel = dir * 32.0;
        session.car.angular_vel = 0.0;
        session.last_s = track.project_point(session.car.pos).s;

        let dt = 1.0 / 120.0;
        let mut saw_cut = false;
        for _ in 0..180 {
            if session.step(
                CarInput {
                    throttle: 1.0,
                    brake: 0.0,
                    steer: 0.0,
                },
                dt,
            ) == Some(SessionEvent::CornerCut)
            {
                saw_cut = true;
                break;
            }
        }
        assert!(
            saw_cut && session.lap_invalidated,
            "Diagonal straight-line cut across inside apex grass should invalidate lap"
        );
    }

    #[test]
    fn curb_plus_grass_with_no_wheel_on_asphalt_invalidates_lap() {
        let track = Track::stuttgart_cup_ring();
        let idx = find_left_corner_sample(&track);
        let half_w = track.samples[idx].half_width;
        let curb_outer = half_w + track.curb_width;

        // Place car so outside wheels are on the curb (~half_w + 0.45) and inside wheels are
        // on the grass (~curb_outer + 1.0), leaving 0 wheels on asphalt.
        let mut session = GameSession::new(track.clone(), None);
        let lat = half_w + 1.40;
        assert!(lat - session.params.track_width * 0.5 > half_w);
        assert!(lat + session.params.track_width * 0.5 > curb_outer);
        place_car_along_track(&mut session, idx, lat, 30.0);

        let dt = 1.0 / 120.0;
        let mut saw_cut = false;
        for _ in 0..120 {
            if session.step(
                CarInput {
                    throttle: 1.0,
                    brake: 0.0,
                    steer: 0.0,
                },
                dt,
            ) == Some(SessionEvent::CornerCut)
            {
                saw_cut = true;
                break;
            }
        }
        assert!(
            saw_cut && session.lap_invalidated,
            "Riding curb+grass with zero wheels on asphalt should emit CornerCut"
        );
    }

    #[test]
    fn flying_start_begins_parallel_to_main_straight_with_longer_run_up() {
        let track = Track::stuttgart_cup_ring();
        let start_s = GameSession::flying_start_s(&track);
        let backoff = track.total_length - start_s;
        assert!(
            backoff >= 120.0,
            "Flying-start run-up ({backoff:.1}m) should give players ample time before Start/Finish"
        );
        assert!(
            start_s > track.total_length * 0.80,
            "Flying-start s ({start_s:.1}) must stay above 80% of track length ({:.1}) for Start/Finish crossing detection",
            track.total_length
        );

        let mut session = GameSession::new(track.clone(), None);
        assert!(
            (session.car.heading - track.start_heading()).abs() < 1e-5,
            "Car should start parallel to the main straight"
        );

        let dt = 1.0 / 120.0;
        let straight_throttle = CarInput {
            throttle: 1.0,
            brake: 0.0,
            steer: 0.0,
        };
        session.step(straight_throttle, dt);
        assert_eq!(session.run_state, RunState::RunUp);
        assert!(
            (session.car.heading - track.start_heading()).abs() < 1e-3,
            "Car should remain parallel to the main straight on launch"
        );

        let mut run_up_time = dt;
        let mut max_lat = 0.0f32;
        let mut started = false;
        for _ in 0..800 {
            run_up_time += dt;
            let ev = session.step(straight_throttle, dt);
            let proj = track.project_point(session.car.pos);
            max_lat = max_lat.max(proj.lateral.abs());
            if ev == Some(SessionEvent::Started) {
                started = true;
                break;
            }
        }
        assert!(
            started,
            "Holding straight throttle with zero steering should cross Start/Finish"
        );
        assert!(
            max_lat < 2.5,
            "Car should stay near the middle of the straight without steering (max_lat={max_lat:.2}m)"
        );
        assert!(
            run_up_time >= 2.8,
            "Run-up time ({run_up_time:.2}s) should give players ample time to prepare"
        );
    }
}
