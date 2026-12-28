//! Native headless performance & deterministic scene-budget benchmark binary (`perf-bench`).

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
mod runner {
    use std::collections::BTreeMap;
    use std::path::PathBuf;
    use std::time::Instant;

    use bevy::prelude::*;
    use bevy::render::renderer::RenderAdapterInfo;
    use game::{
        SimSessionResource, TrackPersistenceEnabled, VisualSyncState, add_world_and_sync_systems,
        coastal_sea::CoastalSeaMaterial,
        configure_scene_resources, effects, headless,
        perf::{
            budget::collect_scene_budget,
            metrics::{
                EnvironmentMeta, FrameTimeStats, PerfRunReport, SceneBudget, TrackPerfReport,
                compute_frame_time_stats,
            },
            web_bench::build_bench_session,
        },
        setup_world,
        volumetric_beam::VolumetricBeamMaterial,
        wet_asphalt::WetAsphaltMaterial,
    };
    use sim::{BotDriver, SessionEvent, TrackId};

    struct CliArgs {
        budget_only: bool,
        tracks: Vec<TrackId>,
        duration_secs: Option<f32>,
        width: u32,
        height: u32,
        out: Option<PathBuf>,
    }

    fn parse_args() -> Result<Option<CliArgs>, String> {
        let mut budget_only = false;
        let mut tracks: Vec<TrackId> = Vec::new();
        let mut duration_secs: Option<f32> = None;
        let mut width: u32 = 1920;
        let mut height: u32 = 1080;
        let mut out: Option<PathBuf> = None;

        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--budget-only" => budget_only = true,
                "--track" => {
                    let val = args
                        .next()
                        .ok_or_else(|| "--track requires a value".to_string())?;
                    let id =
                        TrackId::parse(&val).ok_or_else(|| format!("Unknown track '{val}'"))?;
                    tracks.push(id);
                }
                "--duration" => {
                    let val = args
                        .next()
                        .ok_or_else(|| "--duration requires a value".to_string())?;
                    let secs: f32 = val
                        .parse()
                        .map_err(|_| format!("Invalid --duration '{val}'"))?;
                    if !secs.is_finite() || secs <= 0.0 {
                        return Err("--duration must be > 0".to_string());
                    }
                    duration_secs = Some(secs);
                }
                "--width" => {
                    let val = args
                        .next()
                        .ok_or_else(|| "--width requires a value".to_string())?;
                    width = val
                        .parse()
                        .map_err(|_| format!("Invalid --width '{val}'"))?;
                }
                "--height" => {
                    let val = args
                        .next()
                        .ok_or_else(|| "--height requires a value".to_string())?;
                    height = val
                        .parse()
                        .map_err(|_| format!("Invalid --height '{val}'"))?;
                }
                "--out" => {
                    let val = args
                        .next()
                        .ok_or_else(|| "--out requires a path".to_string())?;
                    out = Some(PathBuf::from(val));
                }
                "-h" | "--help" => {
                    println!(
                        "Usage: perf-bench [--budget-only] [--track <id>] [--duration <secs>] [--width <px>] [--height <px>] [--out <path>]"
                    );
                    return Ok(None);
                }
                other => return Err(format!("Unknown argument '{other}'")),
            }
        }

        if tracks.is_empty() {
            tracks.extend_from_slice(TrackId::ALL);
        }

        Ok(Some(CliArgs {
            budget_only,
            tracks,
            duration_secs,
            width,
            height,
            out,
        }))
    }

    #[derive(Resource)]
    struct PerfDriver {
        bot: BotDriver,
        frame_start: Option<Instant>,
        work_ms: Vec<f64>,
        sim_step_ms: Vec<f64>,
        sim_elapsed_s: f64,
        completed_laps: u32,
        warmup: bool,
    }

    fn mark_perf_frame_start(mut driver: ResMut<PerfDriver>) {
        if !driver.warmup {
            driver.frame_start = Some(Instant::now());
        }
    }

    fn record_perf_frame_work(mut driver: ResMut<PerfDriver>) {
        if driver.warmup {
            return;
        }
        if let Some(start) = driver.frame_start.take() {
            driver.work_ms.push(start.elapsed().as_secs_f64() * 1000.0);
        }
    }

    fn step_perf_sim(
        time: Res<Time<Fixed>>,
        mut driver: ResMut<PerfDriver>,
        mut session: ResMut<SimSessionResource>,
        mut visual: ResMut<VisualSyncState>,
    ) {
        let dt = time.delta_secs();
        let t0 = Instant::now();
        visual.prev_car = Some(session.0.car.clone());
        visual.prev_ghost = session.0.ghost_pose();
        let input = driver.bot.compute_input(&session.0);
        let event = session.0.step(input, dt);
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
        if matches!(
            event,
            Some(SessionEvent::CompletedLap(_) | SessionEvent::NewBestLap(_))
        ) {
            driver.completed_laps += 1;
        }
        if !driver.warmup {
            driver.sim_step_ms.push(elapsed_ms);
            driver.sim_elapsed_s += f64::from(dt);
        }
    }

    fn collect_budget_cpu_only(track_id: TrackId) -> TrackPerfReport {
        let session = build_bench_session(track_id);
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            game::car_mesh::configured_asset_plugin(),
            ImagePlugin::default(),
            game::car_mesh::CarAssetPlugin,
        ))
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .init_asset::<WetAsphaltMaterial>()
        .init_asset::<VolumetricBeamMaterial>()
        .init_asset::<CoastalSeaMaterial>();

        configure_scene_resources(&mut app, session);
        app.insert_resource(TrackPersistenceEnabled(false))
            .add_plugins(effects::EffectsPlugin)
            .add_systems(Startup, (setup_world, effects::setup_effects_pool));
        app.finish();
        app.cleanup();
        app.update();

        let budget: SceneBudget = collect_scene_budget(app.world_mut());
        TrackPerfReport {
            track_id: track_id.id().to_string(),
            atmosphere: track_id.default_atmosphere().id().to_string(),
            sim_elapsed_s: 0.0,
            completed_laps: 0,
            timings: FrameTimeStats::default(),
            budget,
            environment: EnvironmentMeta {
                target: "native".to_string(),
                profile: "budget-only".to_string(),
                os: std::env::consts::OS.to_string(),
                arch: std::env::consts::ARCH.to_string(),
                gpu_adapter: "none".to_string(),
                browser: None,
                width: 0,
                height: 0,
            },
        }
    }

    fn run_track_timing(track_id: TrackId, cfg: &CliArgs) -> TrackPerfReport {
        let t_start = Instant::now();
        let session = build_bench_session(track_id);
        let mut app = headless::create_headless_app(60.0);
        configure_scene_resources(&mut app, session);
        app.insert_resource(TrackPersistenceEnabled(false));
        let _target_handle = headless::attach_offscreen_target(&mut app, cfg.width, cfg.height);
        add_world_and_sync_systems(&mut app);
        app.insert_resource(PerfDriver {
            bot: BotDriver::default(),
            frame_start: None,
            work_ms: Vec::with_capacity(4096),
            sim_step_ms: Vec::with_capacity(8192),
            sim_elapsed_s: 0.0,
            completed_laps: 0,
            warmup: true,
        });
        app.add_systems(First, mark_perf_frame_start)
            .add_systems(FixedUpdate, step_perf_sim)
            .add_systems(Last, record_perf_frame_work);
        app.finish();
        app.cleanup();

        let mut sub_apps = std::mem::take(app.sub_apps_mut());
        headless::set_render_enabled(&mut sub_apps, true);
        headless::update_and_wait(&mut sub_apps);
        let startup_load_ms = t_start.elapsed().as_secs_f64() * 1000.0;

        for _ in 0..29 {
            headless::update_and_wait(&mut sub_apps);
        }

        sub_apps
            .main
            .world_mut()
            .resource_mut::<PerfDriver>()
            .warmup = false;

        let mut frame_ms = Vec::with_capacity(4096);
        let max_sim_s = f64::from(cfg.duration_secs.unwrap_or(120.0));
        loop {
            let t_frame = Instant::now();
            headless::update_and_wait(&mut sub_apps);
            frame_ms.push(t_frame.elapsed().as_secs_f64() * 1000.0);

            let world = sub_apps.main.world();
            let driver = world.resource::<PerfDriver>();
            let done = match cfg.duration_secs {
                Some(_) => driver.sim_elapsed_s >= max_sim_s,
                None => driver.completed_laps >= 1 || driver.sim_elapsed_s >= max_sim_s,
            };
            if done {
                break;
            }
        }

        let gpu_adapter = sub_apps
            .main
            .world()
            .get_resource::<RenderAdapterInfo>()
            .map_or_else(|| "unknown".to_string(), |info| info.name.clone());

        let (sim_elapsed_s, completed_laps, work_ms, sim_step_ms) = {
            let world = sub_apps.main.world();
            let driver = world.resource::<PerfDriver>();
            (
                driver.sim_elapsed_s,
                driver.completed_laps,
                driver.work_ms.clone(),
                driver.sim_step_ms.clone(),
            )
        };
        let budget = collect_budget_cpu_only(track_id).budget;
        let timings = compute_frame_time_stats(&frame_ms, &work_ms, &sim_step_ms, startup_load_ms);

        TrackPerfReport {
            track_id: track_id.id().to_string(),
            atmosphere: track_id.default_atmosphere().id().to_string(),
            sim_elapsed_s,
            completed_laps,
            timings,
            budget,
            environment: EnvironmentMeta {
                target: "native".to_string(),
                profile: if cfg!(debug_assertions) {
                    "dev".to_string()
                } else {
                    "release".to_string()
                },
                os: std::env::consts::OS.to_string(),
                arch: std::env::consts::ARCH.to_string(),
                gpu_adapter,
                browser: None,
                width: cfg.width,
                height: cfg.height,
            },
        }
    }

    fn collect_budgets_parallel(
        tracks: &[TrackId],
    ) -> Result<BTreeMap<String, TrackPerfReport>, String> {
        if tracks.len() <= 1 {
            return Ok(tracks
                .iter()
                .map(|&track_id| (track_id.id().to_string(), collect_budget_cpu_only(track_id)))
                .collect());
        }

        std::thread::scope(|scope| {
            let handles: Vec<_> = tracks
                .iter()
                .map(|&track_id| {
                    scope.spawn(move || {
                        (track_id.id().to_string(), collect_budget_cpu_only(track_id))
                    })
                })
                .collect();

            let mut results = BTreeMap::new();
            for handle in handles {
                let (id, report) = handle
                    .join()
                    .map_err(|_| "perf-bench budget worker thread panicked".to_string())?;
                results.insert(id, report);
            }
            Ok(results)
        })
    }

    pub fn run() -> Result<(), Box<dyn std::error::Error>> {
        let Some(cfg) = parse_args().map_err(|e| format!("Argument error: {e}"))? else {
            return Ok(());
        };

        let tracks = if cfg.budget_only {
            collect_budgets_parallel(&cfg.tracks)?
        } else {
            let mut map = BTreeMap::new();
            for &track_id in &cfg.tracks {
                map.insert(track_id.id().to_string(), run_track_timing(track_id, &cfg));
            }
            map
        };

        let full_report = PerfRunReport {
            schema_version: 1,
            tracks,
        };
        let json = serde_json::to_string_pretty(&full_report)?;
        if let Some(ref out_path) = cfg.out {
            if let Some(parent) = out_path.parent()
                && !parent.as_os_str().is_empty()
            {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(out_path, format!("{json}\n"))?;
        } else {
            println!("{json}");
        }
        Ok(())
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    runner::run()
}
