use glam::Vec2;
use sim::{BotDriver, CarInput, CarParams, CarState, GameSession, Track, step_car};

fn main() {
    let track = Track::stuttgart_cup_ring();
    let max_k = track
        .samples
        .iter()
        .map(|s| s.curvature.abs())
        .fold(0.0f32, f32::max);
    println!(
        "Track: {} ({:.1} m, {} samples, min radius {:.1} m)",
        track.name,
        track.total_length,
        track.samples.len(),
        1.0 / max_k.max(1e-4)
    );

    // 1. Bot 2-lap benchmark
    let mut session = GameSession::new(track.clone(), None);
    let bot = BotDriver::default();
    let telemetry = bot.run_laps(&mut session, 2, 160.0);

    for (i, t) in telemetry.lap_times.iter().enumerate() {
        println!("  Bot Lap {}: {:.3}s", i + 1, t);
    }
    println!(
        "  Speed range: {:.1} - {:.1} km/h | Peak Lat G: {:.2}g | Peak Rear Slip: {:.1} deg | Off-track: {:.1}%",
        telemetry.min_corner_speed_kmh,
        telemetry.max_speed_kmh,
        telemetry.peak_lateral_g,
        telemetry.peak_rear_slip_deg,
        telemetry.off_track_fraction * 100.0
    );

    assert_eq!(telemetry.lap_times.len(), 2, "Bot failed to finish 2 laps");
    assert!(
        telemetry.off_track_fraction < 0.05,
        "Bot off-track fraction too high"
    );

    // 2. Ghost interpolation sanity check
    let ghost = session.best_ghost.as_ref().expect("Best ghost missing");
    let mid = ghost
        .sample_at_time(ghost.lap_time * 0.5)
        .expect("Ghost mid-sample missing");
    println!(
        "  Best ghost: {:.3}s ({} samples) | mid-lap pos=({:.1}, {:.1})",
        ghost.lap_time,
        ghost.samples.len(),
        mid.x,
        mid.z
    );

    // 3. Oversteer / rear-loss verification (on open asphalt test pad so barrier impacts don't skew slip)
    let test_pad = Track::test_pad();
    let params = CarParams::default();
    let mut car = CarState::at_start(&test_pad);
    car.vel = Vec2::new(29.0, 0.0);
    let mut max_slip_deg = 0.0f32;
    let mut max_yaw = 0.0f32;
    let mut hit_wall = false;
    for _ in 0..180 {
        step_car(
            &mut car,
            CarInput {
                throttle: 1.0,
                brake: 0.0,
                steer: 1.0,
            },
            &test_pad,
            &params,
            1.0 / 120.0,
        );
        max_slip_deg = max_slip_deg.max(car.rear_slip_angle.abs().to_degrees());
        max_yaw = max_yaw.max(car.angular_vel.abs());
        hit_wall |= car.wall_impact > 0.0;
    }
    println!("  Oversteer test: peak rear slip = {max_slip_deg:.1} deg | peak yaw = {max_yaw:.2} rad/s");
    assert!(!hit_wall, "Oversteer test should not hit a barrier");
    assert!(
        max_slip_deg > 18.0 && max_slip_deg < 60.0,
        "Oversteer should be progressive and catchable (18-60 deg), got {max_slip_deg:.1} deg"
    );

    // 3b. Keyboard stability checks (normal corner exit + high-speed steering tap)
    let mut corner_car = CarState::at_start(&track);
    corner_car.vel = Vec2::new(17.0, 0.0);
    let mut corner_exit_slip = 0.0f32;
    for i in 0..144 {
        let steer = if i < 72 { 1.0 } else { 0.0 };
        step_car(
            &mut corner_car,
            CarInput {
                throttle: 1.0,
                brake: 0.0,
                steer,
            },
            &track,
            &params,
            1.0 / 120.0,
        );
        corner_exit_slip = corner_exit_slip.max(corner_car.rear_slip_angle.abs().to_degrees());
    }

    let mut tap_car = CarState::at_start(&track);
    tap_car.vel = Vec2::new(42.0, 0.0);
    let mut tap_slip = 0.0f32;
    for i in 0..138 {
        let steer = if i < 18 { 1.0 } else { 0.0 };
        step_car(
            &mut tap_car,
            CarInput {
                throttle: 1.0,
                brake: 0.0,
                steer,
            },
            &track,
            &params,
            1.0 / 120.0,
        );
        tap_slip = tap_slip.max(tap_car.rear_slip_angle.abs().to_degrees());
    }
    println!(
        "  Keyboard stability: corner exit peak slip = {corner_exit_slip:.1} deg | high-speed tap peak slip = {tap_slip:.1} deg"
    );

    // 4. Determinism check
    let mut s1 = GameSession::new(track.clone(), None);
    let mut s2 = GameSession::new(track, None);
    let t1 = bot.run_laps(&mut s1, 1, 80.0);
    let t2 = bot.run_laps(&mut s2, 1, 80.0);
    assert_eq!(t1.lap_times[0].to_bits(), t2.lap_times[0].to_bits());
    assert_eq!(s1.car.pos.x.to_bits(), s2.car.pos.x.to_bits());
    assert_eq!(s1.car.pos.y.to_bits(), s2.car.pos.y.to_bits());
    println!("  Determinism check: PASS");
}
