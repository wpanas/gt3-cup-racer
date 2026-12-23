//! Automated bot telemetry, oversteer, and determinism benchmark CLI (`sim_bench`).

#![warn(
    clippy::expect_used,
    clippy::too_many_arguments,
    clippy::type_complexity,
    clippy::needless_pass_by_value
)]

use glam::Vec2;
use sim::handling::{RecoveryStyle, run_recovery, standard_slides};
use sim::{
    BotDriver, CarInput, CarParams, CarState, GameSession, HandlingPresetCollection, Track,
    step_car,
};

struct BenchSummary {
    lap1: f32,
    lap2: f32,
    min_corner_kmh: f32,
    max_speed_kmh: f32,
    peak_lat_g: f32,
    off_track_pct: f32,
    oversteer_slip_deg: f32,
    recovery_passed: usize,
    recovery_total: usize,
}

fn print_help() {
    println!(
        "Usage: sim-bench [OPTIONS]

Automated physics, bot lap-time, and slide-recovery benchmark.

Options:
  --preset <id|name|all>  Run benchmark for a specific handling preset or 'all' (default: stock)
  -h, --help              Show this help message"
    );
}

fn run_oversteer_probe(params: &CarParams) -> (f32, f32, bool) {
    let test_pad = Track::test_pad();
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
            params,
            1.0 / 120.0,
        );
        max_slip_deg = max_slip_deg.max(car.rear_slip_angle.abs().to_degrees());
        max_yaw = max_yaw.max(car.angular_vel.abs());
        hit_wall |= car.wall_impact > 0.0;
    }
    (max_slip_deg, max_yaw, hit_wall)
}

fn check_ghost_sample(session: &GameSession) {
    let Some(ghost) = session.best_ghost.as_ref() else {
        eprintln!("Best ghost missing after 2-lap benchmark");
        std::process::exit(1);
    };
    let Some(mid) = ghost.sample_at_time(ghost.lap_time * 0.5) else {
        eprintln!("Ghost mid-sample missing");
        std::process::exit(1);
    };
    println!(
        "  Best ghost: {:.3}s ({} samples) | mid-lap pos=({:.1}, {:.1})",
        ghost.lap_time,
        ghost.samples.len(),
        mid.x,
        mid.z
    );
}

fn run_keyboard_stability_checks(track: &Track, params: &CarParams) {
    let mut corner_car = CarState::at_start(track);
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
            track,
            params,
            1.0 / 120.0,
        );
        corner_exit_slip = corner_exit_slip.max(corner_car.rear_slip_angle.abs().to_degrees());
    }

    let mut tap_car = CarState::at_start(track);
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
            track,
            params,
            1.0 / 120.0,
        );
        tap_slip = tap_slip.max(tap_car.rear_slip_angle.abs().to_degrees());
    }
    println!(
        "  Keyboard stability: corner exit peak slip = {corner_exit_slip:.1} deg | high-speed tap peak slip = {tap_slip:.1} deg"
    );
}

fn check_determinism(track: &Track, params: &CarParams, bot: &BotDriver) {
    let mut s1 = GameSession::new(track.clone(), None);
    s1.params = params.clone();
    let mut s2 = GameSession::new(track.clone(), None);
    s2.params = params.clone();
    let t1 = bot.run_laps(&mut s1, 1, 80.0);
    let t2 = bot.run_laps(&mut s2, 1, 80.0);
    assert_eq!(t1.lap_times[0].to_bits(), t2.lap_times[0].to_bits());
    assert_eq!(s1.car.pos.x.to_bits(), s2.car.pos.x.to_bits());
    assert_eq!(s1.car.pos.y.to_bits(), s2.car.pos.y.to_bits());
    println!("  Determinism check: PASS");
}

fn run_slide_recovery_summary(params: &CarParams, print_summary: bool) -> (usize, usize) {
    let slides = standard_slides();
    let mut recovery_passed = 0usize;
    let mut recovery_total = 0usize;
    for start in slides {
        for style in RecoveryStyle::ALL {
            recovery_total += 1;
            if run_recovery(params, start, style, 4.0).recovered() {
                recovery_passed += 1;
            }
        }
    }
    if print_summary {
        println!("  Slide recovery: {recovery_passed}/{recovery_total} passed");
    }
    (recovery_passed, recovery_total)
}

fn run_preset_benchmark(track: &Track, params: &CarParams, label: Option<&str>) -> BenchSummary {
    if let Some(name) = label {
        println!("\n=== Preset: {name} ===");
    }

    // 1. Bot 2-lap benchmark
    let mut session = GameSession::new(track.clone(), None);
    session.params = params.clone();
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
    check_ghost_sample(&session);

    // 3. Oversteer / rear-loss verification
    let (max_slip_deg, max_yaw, hit_wall) = run_oversteer_probe(params);
    println!(
        "  Oversteer test: peak rear slip = {max_slip_deg:.1} deg | peak yaw = {max_yaw:.2} rad/s"
    );
    assert!(!hit_wall, "Oversteer test should not hit a barrier");
    assert!(
        max_slip_deg > 18.0 && max_slip_deg < 60.0,
        "Oversteer should be progressive and catchable (18-60 deg), got {max_slip_deg:.1} deg"
    );

    // 3b. Keyboard stability checks (normal corner exit + high-speed steering tap)
    run_keyboard_stability_checks(track, params);

    // 4. Determinism check
    check_determinism(track, params, &bot);

    // 5. Slide-recovery summary
    let (recovery_passed, recovery_total) = run_slide_recovery_summary(params, label.is_some());

    BenchSummary {
        lap1: telemetry.lap_times[0],
        lap2: telemetry.lap_times[1],
        min_corner_kmh: telemetry.min_corner_speed_kmh,
        max_speed_kmh: telemetry.max_speed_kmh,
        peak_lat_g: telemetry.peak_lateral_g,
        off_track_pct: telemetry.off_track_fraction * 100.0,
        oversteer_slip_deg: max_slip_deg,
        recovery_passed,
        recovery_total,
    }
}

fn main() {
    let mut preset_arg: Option<String> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print_help();
                return;
            }
            "--preset" => {
                let val = args.next().unwrap_or_else(|| {
                    eprintln!("Error: --preset requires a value (<id|name|all>)");
                    std::process::exit(2);
                });
                preset_arg = Some(val);
            }
            other => {
                eprintln!("Unknown argument: {other}");
                print_help();
                std::process::exit(2);
            }
        }
    }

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

    match preset_arg.as_deref() {
        None => {
            let params = CarParams::default();
            run_preset_benchmark(&track, &params, None);
        }
        Some("all") => {
            let collection = HandlingPresetCollection::load_default_or_disk();
            let mut rows = Vec::new();
            for preset in &collection.presets {
                let summary = run_preset_benchmark(&track, &preset.params, Some(&preset.name));
                rows.push((preset.id.clone(), preset.name.clone(), summary));
            }
            println!("\n=== Preset Comparison ===");
            println!(
                "{:<12} {:>8} {:>8} {:>10} {:>9} {:>7} {:>9} {:>8} {:>10}",
                "ID",
                "Lap 1",
                "Lap 2",
                "MinCorner",
                "MaxSpd",
                "LatG",
                "OverSlip",
                "OffTrk",
                "Recovery"
            );
            for (id, _name, s) in rows {
                println!(
                    "{:<12} {:>7.3}s {:>7.3}s {:>7.1}kmh {:>6.1}kmh {:>6.2}g {:>7.1}deg {:>7.1}% {:>5}/{:<4}",
                    id,
                    s.lap1,
                    s.lap2,
                    s.min_corner_kmh,
                    s.max_speed_kmh,
                    s.peak_lat_g,
                    s.oversteer_slip_deg,
                    s.off_track_pct,
                    s.recovery_passed,
                    s.recovery_total
                );
            }
        }
        Some(query) => {
            let collection = HandlingPresetCollection::load_default_or_disk();
            let (_, preset) = collection.find(query).unwrap_or_else(|| {
                let available: Vec<&str> =
                    collection.presets.iter().map(|p| p.id.as_str()).collect();
                eprintln!(
                    "Unknown preset '{query}'. Available: {}",
                    available.join(", ")
                );
                std::process::exit(2);
            });
            run_preset_benchmark(&track, &preset.params, Some(&preset.name));
        }
    }
}
