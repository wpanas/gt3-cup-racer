//! Unit tests for session lifecycle, lap timing, track limits, and restarts.

use super::*;
use crate::track::Track;

const DT: f32 = 1.0 / 120.0;

fn throttle_only() -> CarInput {
    CarInput {
        throttle: 1.0,
        brake: 0.0,
        steer: 0.0,
    }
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

fn place_car_along_track(session: &mut GameSession, sample_idx: usize, lateral: f32, speed: f32) {
    let s = &session.track.samples[sample_idx];
    session.run_state = RunState::Racing;
    session.car.pos = s.pos + s.normal * lateral;
    session.car.heading = (-s.tangent.y).atan2(s.tangent.x);
    session.car.vel = s.tangent * speed;
    session.car.angular_vel = 0.0;
    session.last_s = session.track.project_point(session.car.pos).s;
}

#[test]
fn session_waits_for_throttle_and_launches_into_racing() {
    let track = Track::stuttgart_cup_ring();
    let mut session = GameSession::new(track.clone(), None);

    // Inject a best ghost to verify it stays hidden during Ready and RunUp.
    let mut pb = GhostRecording::new(track.id);
    pb.lap_time = 31.5;
    pb.samples
        .push(GhostSample::from_car(0.0, 0.0, &session.car));
    session.best_ghost = Some(pb);

    // Steering or braking while Ready does not start the run-up.
    let ev = session.step(
        CarInput {
            throttle: 0.0,
            brake: 1.0,
            steer: 1.0,
        },
        DT,
    );
    assert_eq!(ev, None);
    assert_eq!(session.run_state, RunState::Ready);
    assert_eq!(session.lap_time, 0.0);
    assert!(session.ghost_pose().is_none());

    // Pressing throttle launches into rolling RunUp (untimed, ghost still hidden).
    let ev = session.step(throttle_only(), DT);
    assert_eq!(ev, None);
    assert_eq!(session.run_state, RunState::RunUp);
    assert_eq!(session.lap_time, 0.0);
    assert!(session.car.vel.length() > FLYING_START_SPEED_MPS * 0.9);
    assert!(session.ghost_pose().is_none());

    // Drive across Start/Finish to trigger Racing and Started event.
    let started =
        (0..800).any(|_| session.step(throttle_only(), DT) == Some(SessionEvent::Started));
    assert!(
        started,
        "Crossing Start/Finish from RunUp should emit Started"
    );
    assert_eq!(session.run_state, RunState::Racing);
    assert!(session.lap_time > 0.0 && session.lap_time <= DT);
    assert!(session.ghost_pose().is_some());
}

#[test]
fn restart_resets_to_ready_and_preserves_best_ghost() {
    let track = Track::stuttgart_cup_ring();
    let mut session = GameSession::new(track.clone(), None);

    let mut pb = GhostRecording::new(track.id);
    pb.lap_time = 31.5;
    pb.samples
        .push(GhostSample::from_car(0.0, 0.0, &session.car));
    session.best_ghost = Some(pb);

    session.step(throttle_only(), DT);
    assert_eq!(session.run_state, RunState::RunUp);

    // Restarting waits in Ready at the run-up position and preserves best_ghost.
    session.restart();
    assert_eq!(session.run_state, RunState::Ready);
    assert_eq!(session.lap_time, 0.0);
    assert_eq!(session.car.vel.length(), 0.0);
    assert_eq!(session.best_lap_time(), Some(31.5));
    assert!(session.ghost_pose().is_none());
    assert!(!session.lap_invalidated);

    // Pressing throttle after restart launches back into rolling RunUp.
    let ev = session.step(throttle_only(), DT);
    assert_eq!(ev, None);
    assert_eq!(session.run_state, RunState::RunUp);
    assert!(session.car.vel.length() > FLYING_START_SPEED_MPS * 0.9);
}

#[test]
fn run_up_does_not_invalidate_lap_before_start_line() {
    let track = Track::stuttgart_cup_ring();
    let mut session = GameSession::new(track, None);
    session.restart();
    assert_eq!(session.run_state, RunState::Ready);
    session.step(throttle_only(), DT);
    assert_eq!(session.run_state, RunState::RunUp);

    // Drive off-track during RunUp; corner-cut detection should stay inactive until Racing.
    for _ in 0..60 {
        let ev = session.step(
            CarInput {
                throttle: 1.0,
                brake: 0.0,
                steer: 0.6,
            },
            DT,
        );
        assert_ne!(ev, Some(SessionEvent::CornerCut));
    }
    assert!(!session.lap_invalidated);
}

#[test]
fn curb_riding_does_not_invalidate_lap() {
    let track = Track::stuttgart_cup_ring();
    let mut session = GameSession::new(track.clone(), None);
    let idx = find_left_corner_sample(&track);
    // Straddling the curb with at least one wheel on asphalt is legal track.
    place_car_along_track(&mut session, idx, track.samples[idx].half_width + 0.5, 28.0);
    for _ in 0..45 {
        let ev = session.step(
            CarInput {
                throttle: 0.6,
                brake: 0.0,
                steer: 0.3,
            },
            DT,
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
    let saw_cut =
        (0..120).any(|_| session.step(throttle_only(), DT) == Some(SessionEvent::CornerCut));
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
        let ev = session.step(throttle_only(), DT);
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
    for _ in 0..90 {
        let ev = session.step(
            CarInput {
                throttle: 0.5,
                brake: 0.0,
                steer: 0.2,
            },
            DT,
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
    for _ in 0..45 {
        let ev = session.step(
            CarInput {
                throttle: 0.0,
                brake: 0.4,
                steer: 0.0,
            },
            DT,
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
    for _ in 0..6 {
        let ev = session.step(
            CarInput {
                throttle: 0.6,
                brake: 0.0,
                steer: -0.8,
            },
            DT,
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

    let saw_cut =
        (0..180).any(|_| session.step(throttle_only(), DT) == Some(SessionEvent::CornerCut));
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

    // Place car so outside wheels are on the curb and inside wheels are on the grass,
    // leaving 0 wheels on asphalt.
    let mut session = GameSession::new(track.clone(), None);
    let lat = half_w + 1.40;
    assert!(lat - session.params.track_width * 0.5 > half_w);
    assert!(lat + session.params.track_width * 0.5 > curb_outer);
    place_car_along_track(&mut session, idx, lat, 30.0);

    let saw_cut =
        (0..120).any(|_| session.step(throttle_only(), DT) == Some(SessionEvent::CornerCut));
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

    session.step(throttle_only(), DT);
    assert_eq!(session.run_state, RunState::RunUp);
    assert!(
        (session.car.heading - track.start_heading()).abs() < 1e-3,
        "Car should remain parallel to the main straight on launch"
    );

    let mut run_up_time = DT;
    let mut max_lat = 0.0f32;
    let mut started = false;
    for _ in 0..800 {
        run_up_time += DT;
        let ev = session.step(throttle_only(), DT);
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

#[test]
fn clean_lap_slower_than_best_emits_completed_lap_without_replacing_best() {
    let track = Track::stuttgart_cup_ring();
    let mut pb = GhostRecording::new(track.id.clone());
    pb.lap_time = 20.0;
    pb.samples.push(GhostSample::from_car(
        0.0,
        0.0,
        &CarState::at_track_s(&track, 0.0, 30.0),
    ));

    let mut session = GameSession::new(track.clone(), Some(pb));
    session.run_state = RunState::Racing;
    session.lap_time = 45.0;
    session.next_checkpoint = track.checkpoints.len();
    session.last_s = track.total_length - 1.5;
    let last_sample = track.samples.last().unwrap();
    session.car.pos = last_sample.pos;
    session.car.heading = (-last_sample.tangent.y).atan2(last_sample.tangent.x);
    session.car.vel = last_sample.tangent * 35.0;

    let mut completed = None;
    for _ in 0..20 {
        let ev = session.step(throttle_only(), DT);
        if matches!(ev, Some(SessionEvent::CompletedLap(_))) {
            completed = ev;
            break;
        }
    }
    assert!(
        matches!(completed, Some(SessionEvent::CompletedLap(t)) if t > 45.0),
        "Clean lap slower than PB should emit CompletedLap, got {completed:?}"
    );
    assert_eq!(session.best_lap_time(), Some(20.0));
}

#[test]
fn zandvoort_flying_start_matches_real_flying_lap_crossing_speed() {
    use crate::bot::BotDriver;

    let track = Track::zandvoort();
    assert!(
        track.flying_start_speed_mps > FLYING_START_SPEED_MPS,
        "Zandvoort should launch faster than Stuttgart Cup Ring due to banked T14 exit"
    );

    let mut session = GameSession::new(track.clone(), None);
    let bot = BotDriver::default();
    let mut runup_start_speed = None;
    let mut lap1_end_speed = None;

    for _ in 0..12_000 {
        let input = bot.compute_input(&session);
        let ev = session.step(input, DT);
        if ev == Some(SessionEvent::Started) {
            runup_start_speed = Some(session.car.vel.length());
        }
        if matches!(
            ev,
            Some(SessionEvent::CompletedLap(_) | SessionEvent::NewBestLap(_))
        ) {
            lap1_end_speed = Some(session.car.vel.length());
            break;
        }
    }

    let runup = runup_start_speed.expect("Expected Started event on Zandvoort");
    let lap1 = lap1_end_speed.expect("Expected Lap 1 completion on Zandvoort");
    assert!(
        (runup - lap1).abs() < 0.5,
        "Zandvoort run-up S/F speed ({runup:.2} m/s) should match Lap 1 S/F speed ({lap1:.2} m/s)"
    );
}
