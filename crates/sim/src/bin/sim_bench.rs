//! Automated bot telemetry, oversteer, and determinism benchmark CLI (`sim_bench`).

#![warn(
    clippy::expect_used,
    clippy::too_many_arguments,
    clippy::type_complexity,
    clippy::needless_pass_by_value
)]

use std::fs;
use std::path::Path;

use glam::Vec2;
use serde::{Deserialize, Serialize};
use sim::handling::{RecoveryStyle, run_recovery, standard_slides};
use sim::{
    BotDriver, CarInput, CarParams, CarState, GameSession, HandlingPresetCollection, Track,
    step_car,
};

const DEFAULT_BASELINE_PATH: &str = "bench-baseline.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BenchMetrics {
    lap1_s: f32,
    lap2_s: f32,
    min_corner_kmh: f32,
    max_speed_kmh: f32,
    peak_lat_g: f32,
    peak_rear_slip_deg: f32,
    off_track_pct: f32,
    oversteer_slip_deg: f32,
    oversteer_yaw_rad_s: f32,
    keyboard_corner_exit_slip_deg: f32,
    keyboard_tap_slip_deg: f32,
    recovery_passed: usize,
    recovery_total: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BenchTolerances {
    lap_s: f32,
    speed_kmh: f32,
    lat_g: f32,
    slip_deg: f32,
    yaw_rad_s: f32,
    max_off_track_pct: f32,
}

impl Default for BenchTolerances {
    fn default() -> Self {
        Self {
            lap_s: 0.05,
            speed_kmh: 0.5,
            lat_g: 0.03,
            slip_deg: 0.3,
            yaw_rad_s: 0.03,
            max_off_track_pct: 0.5,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BenchBaseline {
    preset: String,
    metrics: BenchMetrics,
    tolerances: BenchTolerances,
}

#[derive(Default)]
struct CliArgs {
    preset: Option<String>,
    json: bool,
    check_baseline: Option<String>,
    update_baseline: Option<String>,
    help: bool,
}

fn print_help() {
    println!(
        "Usage: sim-bench [OPTIONS]

Automated physics, bot lap-time, and slide-recovery benchmark.

Options:
  --preset <id|name|all>    Run benchmark for a specific handling preset or 'all' (default: stock)
  --json                    Print stock benchmark metrics as JSON only
  --check-baseline [path]   Verify stock metrics against baseline JSON (default: {DEFAULT_BASELINE_PATH})
  --update-baseline [path]  Write current stock metrics to baseline JSON (default: {DEFAULT_BASELINE_PATH})
  -h, --help                Show this help message"
    );
}

fn take_optional_path(args: &mut std::iter::Peekable<std::iter::Skip<std::env::Args>>) -> String {
    match args.peek() {
        Some(next) if !next.starts_with('-') => args.next().unwrap_or_default(),
        _ => DEFAULT_BASELINE_PATH.to_owned(),
    }
}

fn parse_args() -> Result<CliArgs, String> {
    let mut cli = CliArgs::default();
    let mut args = std::env::args().skip(1).peekable();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                cli.help = true;
                return Ok(cli);
            }
            "--preset" => {
                let val = args
                    .next()
                    .ok_or_else(|| "Error: --preset requires a value (<id|name|all>)".to_owned())?;
                cli.preset = Some(val);
            }
            "--json" => cli.json = true,
            "--check-baseline" => cli.check_baseline = Some(take_optional_path(&mut args)),
            "--update-baseline" => cli.update_baseline = Some(take_optional_path(&mut args)),
            other => return Err(format!("Unknown argument: {other}")),
        }
    }
    if cli.check_baseline.is_some() && cli.update_baseline.is_some() {
        return Err("Error: --check-baseline and --update-baseline cannot be combined".to_owned());
    }
    if let Some(ref p) = cli.preset
        && (cli.json || cli.check_baseline.is_some() || cli.update_baseline.is_some())
        && p != "stock"
    {
        return Err(
            "Error: --json, --check-baseline, and --update-baseline only support the stock preset"
                .to_owned(),
        );
    }
    Ok(cli)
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

struct GhostSummary {
    lap_time: f32,
    samples: usize,
    mid_x: f32,
    mid_z: f32,
}

struct BenchReport {
    metrics: BenchMetrics,
    ghost: GhostSummary,
}

fn check_ghost_sample(session: &GameSession) -> GhostSummary {
    let Some(ghost) = session.best_ghost.as_ref() else {
        eprintln!("Best ghost missing after 2-lap benchmark");
        std::process::exit(1);
    };
    let Some(mid) = ghost.sample_at_time(ghost.lap_time * 0.5) else {
        eprintln!("Ghost mid-sample missing");
        std::process::exit(1);
    };
    GhostSummary {
        lap_time: ghost.lap_time,
        samples: ghost.samples.len(),
        mid_x: mid.x,
        mid_z: mid.z,
    }
}

fn run_keyboard_stability_checks(track: &Track, params: &CarParams) -> (f32, f32) {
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
    (corner_exit_slip, tap_slip)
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
}

fn run_slide_recovery_summary(params: &CarParams) -> (usize, usize) {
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
    (recovery_passed, recovery_total)
}

fn run_preset_benchmark(track: &Track, params: &CarParams) -> BenchReport {
    let mut session = GameSession::new(track.clone(), None);
    session.params = params.clone();
    let bot = BotDriver::default();
    let telemetry = bot.run_laps(&mut session, 2, 160.0);

    assert_eq!(telemetry.lap_times.len(), 2, "Bot failed to finish 2 laps");
    assert!(
        telemetry.off_track_fraction < 0.05,
        "Bot off-track fraction too high"
    );

    let ghost = check_ghost_sample(&session);

    let (max_slip_deg, max_yaw, hit_wall) = run_oversteer_probe(params);
    assert!(!hit_wall, "Oversteer test should not hit a barrier");
    assert!(
        max_slip_deg > 18.0 && max_slip_deg < 60.0,
        "Oversteer should be progressive and catchable (18-60 deg), got {max_slip_deg:.1} deg"
    );

    let (corner_exit_slip, tap_slip) = run_keyboard_stability_checks(track, params);
    check_determinism(track, params, &bot);
    let (recovery_passed, recovery_total) = run_slide_recovery_summary(params);

    BenchReport {
        metrics: BenchMetrics {
            lap1_s: telemetry.lap_times[0],
            lap2_s: telemetry.lap_times[1],
            min_corner_kmh: telemetry.min_corner_speed_kmh,
            max_speed_kmh: telemetry.max_speed_kmh,
            peak_lat_g: telemetry.peak_lateral_g,
            peak_rear_slip_deg: telemetry.peak_rear_slip_deg,
            off_track_pct: telemetry.off_track_fraction * 100.0,
            oversteer_slip_deg: max_slip_deg,
            oversteer_yaw_rad_s: max_yaw,
            keyboard_corner_exit_slip_deg: corner_exit_slip,
            keyboard_tap_slip_deg: tap_slip,
            recovery_passed,
            recovery_total,
        },
        ghost,
    }
}

fn print_report(label: Option<&str>, report: &BenchReport) {
    if let Some(name) = label {
        println!("\n=== Preset: {name} ===");
    }
    let m = &report.metrics;
    let g = &report.ghost;
    println!("  Bot Lap 1: {:.3}s", m.lap1_s);
    println!("  Bot Lap 2: {:.3}s", m.lap2_s);
    println!(
        "  Speed range: {:.1} - {:.1} km/h | Peak Lat G: {:.2}g | Peak Rear Slip: {:.1} deg | Off-track: {:.1}%",
        m.min_corner_kmh, m.max_speed_kmh, m.peak_lat_g, m.peak_rear_slip_deg, m.off_track_pct
    );
    println!(
        "  Best ghost: {:.3}s ({} samples) | mid-lap pos=({:.1}, {:.1})",
        g.lap_time, g.samples, g.mid_x, g.mid_z
    );
    println!(
        "  Oversteer test: peak rear slip = {:.1} deg | peak yaw = {:.2} rad/s",
        m.oversteer_slip_deg, m.oversteer_yaw_rad_s
    );
    println!(
        "  Keyboard stability: corner exit peak slip = {:.1} deg | high-speed tap peak slip = {:.1} deg",
        m.keyboard_corner_exit_slip_deg, m.keyboard_tap_slip_deg
    );
    println!("  Determinism check: PASS");
    println!(
        "  Slide recovery: {}/{} passed",
        m.recovery_passed, m.recovery_total
    );
}

fn check_delta(name: &str, base: f32, curr: f32, tol: f32, unit: &str, failures: &mut usize) {
    let diff = curr - base;
    let ok = diff.abs() <= tol;
    let status = if ok { "OK" } else { "FAIL" };
    if !ok {
        *failures += 1;
    }
    println!(
        "  {name:<30} {base:.3} -> {curr:.3} ({diff:+.3}{unit}, tol +/-{tol:.3}{unit}) [{status}]"
    );
}

fn check_baseline_file(path: &str, curr: &BenchMetrics) -> Result<(), String> {
    let raw = fs::read_to_string(path)
        .map_err(|err| format!("Failed to read baseline '{path}': {err}"))?;
    let baseline: BenchBaseline = serde_json::from_str(&raw)
        .map_err(|err| format!("Failed to parse baseline '{path}': {err}"))?;

    let b = &baseline.metrics;
    let t = &baseline.tolerances;
    let mut failures = 0usize;

    println!("\n=== Baseline Check ({path}) ===");
    let checks = [
        ("lap1_s", b.lap1_s, curr.lap1_s, t.lap_s, "s"),
        ("lap2_s", b.lap2_s, curr.lap2_s, t.lap_s, "s"),
        (
            "min_corner_kmh",
            b.min_corner_kmh,
            curr.min_corner_kmh,
            t.speed_kmh,
            "km/h",
        ),
        (
            "max_speed_kmh",
            b.max_speed_kmh,
            curr.max_speed_kmh,
            t.speed_kmh,
            "km/h",
        ),
        ("peak_lat_g", b.peak_lat_g, curr.peak_lat_g, t.lat_g, "g"),
        (
            "peak_rear_slip_deg",
            b.peak_rear_slip_deg,
            curr.peak_rear_slip_deg,
            t.slip_deg,
            "deg",
        ),
        (
            "oversteer_slip_deg",
            b.oversteer_slip_deg,
            curr.oversteer_slip_deg,
            t.slip_deg,
            "deg",
        ),
        (
            "oversteer_yaw_rad_s",
            b.oversteer_yaw_rad_s,
            curr.oversteer_yaw_rad_s,
            t.yaw_rad_s,
            "rad/s",
        ),
        (
            "keyboard_corner_exit_slip_deg",
            b.keyboard_corner_exit_slip_deg,
            curr.keyboard_corner_exit_slip_deg,
            t.slip_deg,
            "deg",
        ),
        (
            "keyboard_tap_slip_deg",
            b.keyboard_tap_slip_deg,
            curr.keyboard_tap_slip_deg,
            t.slip_deg,
            "deg",
        ),
    ];
    for (name, base_val, curr_val, tol, unit) in checks {
        check_delta(name, base_val, curr_val, tol, unit, &mut failures);
    }

    let off_ok = curr.off_track_pct <= t.max_off_track_pct;
    if !off_ok {
        failures += 1;
    }
    println!(
        "  {:<30} {:.3}% (max {:.3}%) [{}]",
        "off_track_pct",
        curr.off_track_pct,
        t.max_off_track_pct,
        if off_ok { "OK" } else { "FAIL" }
    );

    let rec_ok = curr.recovery_passed == curr.recovery_total
        && curr.recovery_passed == b.recovery_passed
        && curr.recovery_total == b.recovery_total;
    if !rec_ok {
        failures += 1;
    }
    println!(
        "  {:<30} {}/{} -> {}/{} [{}]",
        "recovery_passed",
        b.recovery_passed,
        b.recovery_total,
        curr.recovery_passed,
        curr.recovery_total,
        if rec_ok { "OK" } else { "FAIL" }
    );

    if failures > 0 {
        return Err(format!(
            "{failures} baseline check(s) failed. If intentional, run: ./scripts/cargo.sh run -p sim --bin sim-bench -- --update-baseline"
        ));
    }
    println!("Baseline check: PASS");
    Ok(())
}

fn update_baseline_file(path: &str, metrics: &BenchMetrics) -> Result<(), String> {
    let tolerances = if Path::new(path).exists() {
        fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str::<BenchBaseline>(&raw).ok())
            .map_or_else(BenchTolerances::default, |b| b.tolerances)
    } else {
        BenchTolerances::default()
    };
    let baseline = BenchBaseline {
        preset: "stock".to_owned(),
        metrics: metrics.clone(),
        tolerances,
    };
    let mut json = serde_json::to_string_pretty(&baseline)
        .map_err(|err| format!("Failed to serialize baseline: {err}"))?;
    json.push('\n');
    fs::write(path, json).map_err(|err| format!("Failed to write '{path}': {err}"))?;
    println!("Updated baseline at {path}");
    Ok(())
}

fn run_all_presets(track: &Track) {
    let collection = HandlingPresetCollection::load_default_or_disk();
    let mut rows = Vec::new();
    for preset in &collection.presets {
        let report = run_preset_benchmark(track, &preset.params);
        print_report(Some(&preset.name), &report);
        rows.push((preset.id.clone(), preset.name.clone(), report.metrics));
    }
    println!("\n=== Preset Comparison ===");
    println!(
        "{:<12} {:>8} {:>8} {:>10} {:>9} {:>7} {:>9} {:>8} {:>10}",
        "ID", "Lap 1", "Lap 2", "MinCorner", "MaxSpd", "LatG", "OverSlip", "OffTrk", "Recovery"
    );
    for (id, _name, s) in rows {
        println!(
            "{:<12} {:>7.3}s {:>7.3}s {:>7.1}kmh {:>6.1}kmh {:>6.2}g {:>7.1}deg {:>7.1}% {:>5}/{:<4}",
            id,
            s.lap1_s,
            s.lap2_s,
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

fn main() {
    let cli = match parse_args() {
        Ok(c) => c,
        Err(msg) => {
            eprintln!("{msg}");
            print_help();
            std::process::exit(2);
        }
    };
    if cli.help {
        print_help();
        return;
    }

    let track = Track::stuttgart_cup_ring();
    if !cli.json {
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
    }

    if let Some(ref query) = cli.preset
        && query != "stock"
    {
        if query == "all" {
            run_all_presets(&track);
            return;
        }
        let collection = HandlingPresetCollection::load_default_or_disk();
        let (_, preset) = collection.find(query).unwrap_or_else(|| {
            let available: Vec<&str> = collection.presets.iter().map(|p| p.id.as_str()).collect();
            eprintln!(
                "Unknown preset '{query}'. Available: {}",
                available.join(", ")
            );
            std::process::exit(2);
        });
        let report = run_preset_benchmark(&track, &preset.params);
        print_report(Some(&preset.name), &report);
        return;
    }

    let report = run_preset_benchmark(&track, &CarParams::default());
    if cli.json {
        match serde_json::to_string_pretty(&report.metrics) {
            Ok(out) => println!("{out}"),
            Err(err) => {
                eprintln!("Failed to serialize metrics: {err}");
                std::process::exit(1);
            }
        }
        return;
    }
    print_report(None, &report);
    if let Some(ref path) = cli.update_baseline
        && let Err(msg) = update_baseline_file(path, &report.metrics)
    {
        eprintln!("{msg}");
        std::process::exit(1);
    }
    if let Some(ref path) = cli.check_baseline
        && let Err(msg) = check_baseline_file(path, &report.metrics)
    {
        eprintln!("{msg}");
        std::process::exit(1);
    }
}
