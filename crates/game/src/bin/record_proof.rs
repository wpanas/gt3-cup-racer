#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    native::run()
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::collections::BTreeMap;
    use std::error::Error;
    use std::io::{BufWriter, Write};
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;
    use std::time::Duration;

    use bevy::{
        app::SubApps,
        asset::RenderAssetUsages,
        prelude::*,
        render::{
            RenderPlugin,
            render_resource::{PollType, TextureFormat, TextureUsages},
            renderer::RenderDevice,
            view::screenshot::{Screenshot, ScreenshotCaptured},
        },
        time::TimeUpdateStrategy,
        window::ExitCondition,
        winit::WinitPlugin,
    };
    use game::{
        AutoChaseCamera, OffscreenRenderTarget, SimSessionResource, VisualSyncState,
        add_staged_world_and_sync_systems, add_world_and_sync_systems,
        audio::{AudioTelemetry, RaceAudioSynth, SAMPLE_RATE},
        camera::{CameraPreset, ChaseCamera, ImpactShake},
        configure_scene_resources,
        hud::StartPromptOverlay,
        loading::AppState,
        register_prop_impacts, register_wall_impact, register_wall_sparks,
        skidmarks::EffectsPool,
        sync_hud_system,
    };
    use sim::{
        BotDriver, CarInput, CarParams, GameSession, GhostRecording, HandlingPresetCollection,
        SessionEvent, Track,
    };

    const SIM_DT: f32 = 1.0 / 120.0;
    const SHOWCASE_ORBIT_SECS: f32 = 4.0;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Scenario {
        Race,
        Oversteer,
        GhostFinish,
        Showcase,
        WallImpact,
        OffTrack,
        CurbCut,
        Debris,
        Loading,
    }

    impl Scenario {
        fn parse(s: &str) -> Result<Self, String> {
            match s {
                "race" => Ok(Self::Race),
                "oversteer" => Ok(Self::Oversteer),
                "ghost-finish" => Ok(Self::GhostFinish),
                "showcase" => Ok(Self::Showcase),
                "wall-impact" => Ok(Self::WallImpact),
                "off-track" => Ok(Self::OffTrack),
                "curb-cut" => Ok(Self::CurbCut),
                "debris" => Ok(Self::Debris),
                "loading" => Ok(Self::Loading),
                other => Err(format!(
                    "Unknown scenario '{other}'. Expected one of: race, oversteer, ghost-finish, showcase, wall-impact, off-track, curb-cut, debris, loading"
                )),
            }
        }

        fn as_str(self) -> &'static str {
            match self {
                Self::Race => "race",
                Self::Oversteer => "oversteer",
                Self::GhostFinish => "ghost-finish",
                Self::Showcase => "showcase",
                Self::WallImpact => "wall-impact",
                Self::OffTrack => "off-track",
                Self::CurbCut => "curb-cut",
                Self::Debris => "debris",
                Self::Loading => "loading",
            }
        }
    }

    #[derive(Debug, Clone)]
    struct CliConfig {
        scenario: Scenario,
        duration: f32,
        skip: f32,
        width: u32,
        height: u32,
        fps: u32,
        out: PathBuf,
        poster: Option<PathBuf>,
        no_ghost: bool,
        audio: bool,
        camera_preset: CameraPreset,
        #[cfg_attr(
            not(feature = "dev-tools"),
            expect(dead_code, reason = "read only when dev-tools is enabled")
        )]
        preset_id: String,
        preset_params: CarParams,
    }

    fn print_help() {
        println!(
            "Usage: record-proof [OPTIONS]

Headless max-720p video proof recorder for GT3 Cup Racer.

Options:
  --scenario <name>   race | oversteer | ghost-finish | showcase | wall-impact | off-track (default: race)
  --duration <secs>   Capture duration in seconds, 1..=180 (default: 10.0)
  --skip <secs>       Fast-forward simulation seconds before recording (default: 0.0)
  --width <px>        Video width, clamped 320..=1280 and even (default: 1280)
  --height <px>       Video height, clamped 180..=720 and even (default: 720)
  --fps <n>           Frame rate, 10..=60 (default: 30)
  --out <path>        Output MP4 path (default: proofs/proof_<scenario>.mp4)
  --poster <path>     Optional PNG path to save midpoint frame
  --camera <preset>   wide | overview | close (default: wide)
  --preset <id|name>  Handling preset id or name (default: stock)
  --no-ghost          Disable pre-seeded ghost car in 'race' scenario
  --no-audio          Disable offline procedural audio track in MP4
  -h, --help          Show this help message"
        );
    }

    #[expect(
        clippy::too_many_lines,
        reason = "tech-debt: pre-existing CLI parser; split in follow-up refactor"
    )]
    fn parse_args() -> Result<Option<CliConfig>, String> {
        let mut scenario = Scenario::Race;
        let mut duration = 10.0_f32;
        let mut skip = 0.0_f32;
        let mut width = 1280_u32;
        let mut height = 720_u32;
        let mut fps = 30_u32;
        let mut out: Option<PathBuf> = None;
        let mut poster: Option<PathBuf> = None;
        let mut no_ghost = false;
        let mut audio = true;
        let mut camera_preset = CameraPreset::Wide;
        let mut preset_query = "stock".to_string();

        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "-h" | "--help" => {
                    print_help();
                    return Ok(None);
                }
                "--scenario" => {
                    let val = args.next().ok_or("Missing value for --scenario")?;
                    scenario = Scenario::parse(&val)?;
                }
                "--duration" => {
                    let val = args.next().ok_or("Missing value for --duration")?;
                    duration = val
                        .parse::<f32>()
                        .map_err(|_| format!("Invalid --duration '{val}'"))?
                        .clamp(1.0, 180.0);
                }
                "--skip" => {
                    let val = args.next().ok_or("Missing value for --skip")?;
                    skip = val
                        .parse::<f32>()
                        .map_err(|_| format!("Invalid --skip '{val}'"))?
                        .max(0.0);
                }
                "--width" => {
                    let val = args.next().ok_or("Missing value for --width")?;
                    let raw = val
                        .parse::<u32>()
                        .map_err(|_| format!("Invalid --width '{val}'"))?
                        .clamp(320, 1280);
                    width = raw & !1;
                }
                "--height" => {
                    let val = args.next().ok_or("Missing value for --height")?;
                    let raw = val
                        .parse::<u32>()
                        .map_err(|_| format!("Invalid --height '{val}'"))?
                        .clamp(180, 720);
                    height = raw & !1;
                }
                "--fps" => {
                    let val = args.next().ok_or("Missing value for --fps")?;
                    fps = val
                        .parse::<u32>()
                        .map_err(|_| format!("Invalid --fps '{val}'"))?
                        .clamp(10, 60);
                }
                "--out" => {
                    let val = args.next().ok_or("Missing value for --out")?;
                    out = Some(PathBuf::from(val));
                }
                "--poster" => {
                    let val = args.next().ok_or("Missing value for --poster")?;
                    poster = Some(PathBuf::from(val));
                }
                "--camera" => {
                    let val = args.next().ok_or("Missing value for --camera")?;
                    camera_preset = CameraPreset::parse(&val)?;
                }
                "--preset" => {
                    preset_query = args.next().ok_or("Missing value for --preset")?;
                }
                "--no-ghost" => {
                    no_ghost = true;
                }
                "--no-audio" => {
                    audio = false;
                }
                other => {
                    return Err(format!(
                        "Unknown argument '{other}'. Pass --help for usage."
                    ));
                }
            }
        }

        let collection = HandlingPresetCollection::load_default_or_disk();
        let (_, preset) = collection.find(&preset_query).ok_or_else(|| {
            let available: Vec<&str> = collection.presets.iter().map(|p| p.id.as_str()).collect();
            format!(
                "Unknown --preset '{preset_query}'. Available: {}",
                available.join(", ")
            )
        })?;

        let out =
            out.unwrap_or_else(|| PathBuf::from(format!("proofs/proof_{}.mp4", scenario.as_str())));

        Ok(Some(CliConfig {
            scenario,
            duration,
            skip,
            width,
            height,
            fps,
            out,
            poster,
            no_ghost,
            audio,
            camera_preset,
            preset_id: preset.id.clone(),
            preset_params: preset.params.clone(),
        }))
    }

    #[derive(Resource)]
    struct ProofAudioRecorder {
        enabled: bool,
        synth: RaceAudioSynth,
        samples: Vec<f32>,
        sample_remainder: f64,
    }

    impl ProofAudioRecorder {
        fn new(enabled: bool, initial_session: &GameSession) -> Self {
            let mut synth = RaceAudioSynth::new(SAMPLE_RATE);
            synth.update_telemetry(AudioTelemetry::from_session(initial_session, false));
            Self {
                enabled,
                synth,
                samples: Vec::new(),
                sample_remainder: 0.0,
            }
        }

        fn record_step(&mut self, session: &GameSession, dt: f32, event: Option<SessionEvent>) {
            if !self.enabled {
                return;
            }
            self.synth
                .update_telemetry(AudioTelemetry::from_session(session, false));
            if session.car.wall_impact > 1.0 {
                self.synth.trigger_wall_impact(session.car.wall_impact);
            }
            for ev in &session.props.last_impacts {
                self.synth.trigger_prop_impact(ev.speed, ev.broke);
            }
            match event {
                Some(SessionEvent::NewBestLap(_)) => self.synth.trigger_lap_complete(true),
                Some(SessionEvent::CompletedLap(_)) => self.synth.trigger_lap_complete(false),
                Some(
                    SessionEvent::Started
                    | SessionEvent::CornerCut
                    | SessionEvent::InvalidatedLap(_),
                )
                | None => {}
            }

            let exact_frames = f64::from(dt) * f64::from(SAMPLE_RATE) + self.sample_remainder;
            let num_frames = exact_frames.floor() as usize;
            self.sample_remainder = exact_frames - (num_frames as f64);

            self.samples.reserve(num_frames * 2);
            for _ in 0..num_frames {
                let [l, r] = self.synth.next_stereo_frame();
                self.samples.push(l);
                self.samples.push(r);
            }
        }
    }

    #[derive(Resource)]
    struct ProofDriver {
        scenario: Scenario,
        sim_active: bool,
        sim_time: f32,
        showcase_time: f32,
        showcase_released: bool,
        bot: BotDriver,
        peak_speed_kmh: f32,
        peak_rear_slip_deg: f32,
    }

    impl ProofDriver {
        #[expect(
            clippy::too_many_lines,
            reason = "tech-debt: pre-existing scenario script; split in follow-up refactor"
        )]
        fn next_input(&self, session: &GameSession) -> CarInput {
            match self.scenario {
                Scenario::Race | Scenario::GhostFinish | Scenario::Showcase => {
                    self.bot.compute_input(session)
                }
                Scenario::Loading => CarInput::default(),
                Scenario::Oversteer => {
                    if self.sim_time < 2.4 {
                        CarInput {
                            throttle: 1.0,
                            brake: 0.0,
                            steer: 0.0,
                        }
                    } else if self.sim_time < 3.25 {
                        CarInput {
                            throttle: 1.0,
                            brake: 0.0,
                            steer: 1.0,
                        }
                    } else {
                        self.bot.compute_input(session)
                    }
                }
                Scenario::WallImpact => {
                    if self.sim_time < 7.5 {
                        CarInput {
                            throttle: 1.0,
                            brake: 0.0,
                            steer: 0.0,
                        }
                    } else {
                        self.bot.compute_input(session)
                    }
                }
                Scenario::OffTrack => {
                    if self.sim_time < 3.6 {
                        CarInput {
                            throttle: 1.0,
                            brake: 0.0,
                            steer: 0.0,
                        }
                    } else if self.sim_time < 4.5 {
                        // Veer onto the outer (left) grass before T1 Nordkurve.
                        CarInput {
                            throttle: 0.85,
                            brake: 0.0,
                            steer: 0.32,
                        }
                    } else if self.sim_time < 6.0 {
                        // Carry momentum across the outer grass and straight through T1's gravel trap.
                        CarInput {
                            throttle: 0.80,
                            brake: 0.0,
                            steer: -0.22,
                        }
                    } else {
                        self.bot.compute_input(session)
                    }
                }
                Scenario::CurbCut => {
                    if self.sim_time < 3.4 {
                        CarInput {
                            throttle: 1.0,
                            brake: 0.0,
                            steer: 0.0,
                        }
                    } else if self.sim_time < 4.1 {
                        // Brake and turn hard right into T1 Nordkurve's inside curb.
                        CarInput {
                            throttle: 0.0,
                            brake: 0.45,
                            steer: -0.55,
                        }
                    } else if self.sim_time < 6.8 {
                        // Drive across the inside curb + grass with 0 wheels on asphalt.
                        CarInput {
                            throttle: 0.80,
                            brake: 0.0,
                            steer: -0.42,
                        }
                    } else {
                        self.bot.compute_input(session)
                    }
                }
                Scenario::Debris => {
                    if self.sim_time < 5.5 {
                        // Steer toward the nearest intact prop ahead (braking boards then apex bollards).
                        let car = &session.car;
                        let fwd = car.forward();
                        let left = car.left();
                        let target = session
                            .props
                            .props
                            .iter()
                            .filter(|p| p.state == sim::PropState::Intact)
                            .filter_map(|p| {
                                let delta = p.spawn_pos - car.pos;
                                let forward_dist = delta.dot(fwd);
                                let lateral_dist = delta.dot(left).abs();
                                if forward_dist > 1.5 && forward_dist < 85.0 && lateral_dist < 14.0
                                {
                                    Some((forward_dist, delta))
                                } else {
                                    None
                                }
                            })
                            .min_by(|a, b| a.0.total_cmp(&b.0));

                        if let Some((_, delta)) = target {
                            let angle_err = delta.dot(left).atan2(delta.dot(fwd));
                            CarInput {
                                throttle: 0.95,
                                brake: 0.0,
                                steer: (angle_err * 2.2).clamp(-1.0, 1.0),
                            }
                        } else {
                            self.bot.compute_input(session)
                        }
                    } else {
                        self.bot.compute_input(session)
                    }
                }
            }
        }
    }

    fn record_bot_ghost(track: &Track, grip: f32) -> Option<GhostRecording> {
        let mut ghost_session = GameSession::new(track.clone(), None);
        let bot = BotDriver {
            target_lateral_grip: grip,
            ..Default::default()
        };
        bot.run_laps(&mut ghost_session, 1, 100.0);
        ghost_session.best_ghost
    }

    fn measure_bot_time_to_finish_lap1(
        track: &Track,
        ghost: Option<GhostRecording>,
        grip: f32,
    ) -> f32 {
        let mut dry = GameSession::new(track.clone(), ghost);
        let bot = BotDriver {
            target_lateral_grip: grip,
            ..Default::default()
        };
        let max_steps = (100.0 / SIM_DT) as usize;
        for step_idx in 0..max_steps {
            let input = bot.compute_input(&dry);
            if matches!(
                dry.step(input, SIM_DT),
                Some(SessionEvent::CompletedLap(_) | SessionEvent::NewBestLap(_))
            ) {
                return (step_idx + 1) as f32 * SIM_DT;
            }
        }
        50.0
    }

    fn fast_forward_session(session: &mut GameSession, driver: &mut ProofDriver, seconds: f32) {
        let steps = (seconds.max(0.0) / SIM_DT).round() as usize;
        for _ in 0..steps {
            let input = driver.next_input(session);
            session.step(input, SIM_DT);
            driver.sim_time += SIM_DT;
            driver.peak_speed_kmh = driver.peak_speed_kmh.max(session.car.speed_kmh);
            driver.peak_rear_slip_deg = driver
                .peak_rear_slip_deg
                .max(session.car.rear_slip_angle.abs().to_degrees());
        }
    }

    fn build_initial_session_and_driver(cfg: &CliConfig) -> (GameSession, ProofDriver) {
        let track = Track::stuttgart_cup_ring();
        match cfg.scenario {
            Scenario::Race | Scenario::Loading => {
                let best_ghost = if cfg.no_ghost || cfg.scenario == Scenario::Loading {
                    None
                } else {
                    record_bot_ghost(&track, 0.99)
                };
                let mut session = GameSession::new(track, best_ghost);
                session.params = cfg.preset_params.clone();
                let mut driver = ProofDriver {
                    scenario: cfg.scenario,
                    sim_active: false,
                    sim_time: 0.0,
                    showcase_time: 0.0,
                    showcase_released: true,
                    bot: BotDriver::default(),
                    peak_speed_kmh: 0.0,
                    peak_rear_slip_deg: 0.0,
                };
                fast_forward_session(&mut session, &mut driver, cfg.skip);
                (session, driver)
            }
            Scenario::Oversteer
            | Scenario::WallImpact
            | Scenario::OffTrack
            | Scenario::CurbCut
            | Scenario::Debris => {
                let mut session = GameSession::new(track, None);
                session.params = cfg.preset_params.clone();
                let mut driver = ProofDriver {
                    scenario: cfg.scenario,
                    sim_active: false,
                    sim_time: 0.0,
                    showcase_time: 0.0,
                    showcase_released: true,
                    bot: BotDriver::default(),
                    peak_speed_kmh: 0.0,
                    peak_rear_slip_deg: 0.0,
                };
                fast_forward_session(&mut session, &mut driver, cfg.skip);
                (session, driver)
            }
            Scenario::GhostFinish => {
                let baseline_ghost = record_bot_ghost(&track, 0.99);
                let faster_grip = 1.05;
                let lap_time =
                    measure_bot_time_to_finish_lap1(&track, baseline_ghost.clone(), faster_grip);
                let pre_roll = (lap_time - 4.0).max(0.0) + cfg.skip;
                let mut session = GameSession::new(track, baseline_ghost);
                session.params = cfg.preset_params.clone();
                let mut driver = ProofDriver {
                    scenario: cfg.scenario,
                    sim_active: false,
                    sim_time: 0.0,
                    showcase_time: 0.0,
                    showcase_released: true,
                    bot: BotDriver {
                        target_lateral_grip: faster_grip,
                        ..Default::default()
                    },
                    peak_speed_kmh: 0.0,
                    peak_rear_slip_deg: 0.0,
                };
                fast_forward_session(&mut session, &mut driver, pre_roll);
                (session, driver)
            }
            Scenario::Showcase => {
                let mut session = GameSession::new(track, None);
                session.params = cfg.preset_params.clone();
                let showcase_time = cfg.skip.min(SHOWCASE_ORBIT_SECS);
                let released = showcase_time >= SHOWCASE_ORBIT_SECS;
                let mut driver = ProofDriver {
                    scenario: cfg.scenario,
                    sim_active: false,
                    sim_time: 0.0,
                    showcase_time,
                    showcase_released: released,
                    bot: BotDriver::default(),
                    peak_speed_kmh: 0.0,
                    peak_rear_slip_deg: 0.0,
                };
                if cfg.skip > SHOWCASE_ORBIT_SECS {
                    fast_forward_session(&mut session, &mut driver, cfg.skip - SHOWCASE_ORBIT_SECS);
                }
                (session, driver)
            }
        }
    }

    fn step_proof_simulation(
        time: Res<Time<Fixed>>,
        mut session: ResMut<SimSessionResource>,
        mut visual: ResMut<VisualSyncState>,
        mut driver: ResMut<ProofDriver>,
        mut audio_rec: ResMut<ProofAudioRecorder>,
        mut shake: ResMut<ImpactShake>,
        mut pool: ResMut<EffectsPool>,
    ) {
        if !driver.sim_active {
            return;
        }
        if driver.scenario == Scenario::Showcase && !driver.showcase_released {
            return;
        }
        let dt = time.delta_secs();
        let input = driver.next_input(&session.0);
        visual.prev_car = Some(session.0.car.clone());
        visual.prev_ghost = session.0.ghost_pose();
        let event = session.0.step(input, dt);
        match event {
            Some(SessionEvent::NewBestLap(t)) => {
                eprintln!("[record-proof] New best lap recorded in session: {t:.3}s");
            }
            Some(SessionEvent::CornerCut) => {
                eprintln!("[record-proof] Lap invalidated due to corner cut");
            }
            Some(SessionEvent::InvalidatedLap(t)) => {
                eprintln!("[record-proof] Invalidated lap finished in {t:.3}s");
            }
            _ => {}
        }
        register_wall_impact(&mut shake, &session.0);
        register_prop_impacts(&mut shake, &session.0);
        register_wall_sparks(&mut pool, &session.0);
        audio_rec.record_step(&session.0, dt, event);
        driver.sim_time += dt;
        driver.peak_speed_kmh = driver.peak_speed_kmh.max(session.0.car.speed_kmh);
        driver.peak_rear_slip_deg = driver
            .peak_rear_slip_deg
            .max(session.0.car.rear_slip_angle.abs().to_degrees());
    }

    fn update_showcase_sequence(
        time: Res<Time>,
        mut driver: ResMut<ProofDriver>,
        mut session: ResMut<SimSessionResource>,
        mut auto_cam: ResMut<AutoChaseCamera>,
        mut audio_rec: ResMut<ProofAudioRecorder>,
        mut cam_query: Query<(&mut Transform, &mut ChaseCamera)>,
        mut prompt_query: Query<&mut Visibility, With<StartPromptOverlay>>,
    ) {
        if driver.scenario != Scenario::Showcase {
            return;
        }

        if driver.sim_active && !driver.showcase_released {
            let dt = time.delta_secs();
            audio_rec.record_step(&session.0, dt, None);
            driver.showcase_time += dt;
            if driver.showcase_time >= SHOWCASE_ORBIT_SECS {
                driver.showcase_released = true;
                session.0.car.steer_angle = 0.0;
                session.0.car.is_braking = false;
                auto_cam.0 = true;
                return;
            }
        }

        if driver.showcase_released {
            auto_cam.0 = true;
        } else {
            auto_cam.0 = false;
            let t = driver.showcase_time;
            let max_steer_angle = session.0.params.max_steer_angle;
            let car = &mut session.0.car;
            car.steer_angle = (t * 2.4).sin() * max_steer_angle * 0.78;
            car.is_braking = ((t * 1.6) as i32) % 2 == 1;

            let center = Vec3::new(car.pos.x, 0.7, car.pos.y);
            let base_angle = -car.heading - 0.55;
            let orbit_angle = base_angle + (t / SHOWCASE_ORBIT_SECS) * 2.1;
            let radius = 8.4;
            let cam_pos = center
                + Vec3::new(
                    orbit_angle.cos() * radius,
                    2.7 + (t * 0.9).sin() * 0.35,
                    orbit_angle.sin() * radius,
                );
            for (mut tf, mut cam) in cam_query.iter_mut() {
                cam.look_target = center;
                tf.translation = cam_pos;
                tf.look_at(center, Vec3::Y);
            }

            if let Ok(mut vis) = prompt_query.single_mut() {
                *vis = Visibility::Hidden;
            }
        }
    }

    struct HeadlessApp {
        sub_apps: SubApps,
    }

    impl HeadlessApp {
        fn new(
            cfg: &CliConfig,
            session: GameSession,
            driver: ProofDriver,
        ) -> (Self, Handle<Image>) {
            let mut app = App::new();

            let window_plugin = WindowPlugin {
                primary_window: None,
                exit_condition: ExitCondition::DontExit,
                ..default()
            };
            let render_plugin = RenderPlugin {
                synchronous_pipeline_compilation: true,
                ..default()
            };

            app.add_plugins(
                DefaultPlugins
                    .set(window_plugin)
                    .set(render_plugin)
                    .disable::<WinitPlugin>()
                    .disable::<bevy::audio::AudioPlugin>(),
            );

            app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
                1.0 / f64::from(cfg.fps),
            )));

            let audio_rec = ProofAudioRecorder::new(cfg.audio, &session);
            configure_scene_resources(&mut app, session);
            #[cfg(feature = "dev-tools")]
            {
                let mut presets = game::dev_presets::DevHandlingPresets::load_default();
                if let Some((idx, _)) = presets.collection.find(&cfg.preset_id) {
                    presets.active_index = idx;
                    presets.on_lap_reset();
                }
                app.insert_resource(presets);
            }
            app.insert_resource(cfg.camera_preset);
            app.insert_resource(audio_rec);

            let mut target_image = Image::new_target_texture(
                cfg.width,
                cfg.height,
                TextureFormat::Rgba8UnormSrgb,
                None,
            );
            target_image.asset_usage = RenderAssetUsages::RENDER_WORLD;
            target_image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
            let target_handle = app
                .world_mut()
                .resource_mut::<Assets<Image>>()
                .add(target_image);

            let is_loading = driver.scenario == Scenario::Loading;
            app.insert_resource(OffscreenRenderTarget(target_handle.clone()));
            app.insert_resource(driver);

            if is_loading {
                add_staged_world_and_sync_systems(&mut app);
                app.add_systems(
                    FixedUpdate,
                    step_proof_simulation.run_if(in_state(AppState::Playing)),
                );
            } else {
                add_world_and_sync_systems(&mut app);
                app.add_systems(FixedUpdate, step_proof_simulation);
            }
            app.add_systems(Update, update_showcase_sequence.after(sync_hud_system));

            app.finish();
            app.cleanup();

            let sub_apps = std::mem::take(app.sub_apps_mut());
            (Self { sub_apps }, target_handle)
        }

        fn update_and_wait(&mut self) {
            self.sub_apps.update();
            self.sub_apps
                .main
                .world()
                .resource::<RenderDevice>()
                .wgpu_device()
                .poll(PollType::Wait {
                    submission_index: None,
                    timeout: None,
                })
                .expect("wgpu device poll failed");
        }

        fn set_sim_active(&mut self, active: bool) {
            self.sub_apps
                .main
                .world_mut()
                .resource_mut::<ProofDriver>()
                .sim_active = active;
        }
    }

    fn ensure_parent_dir(path: &Path) -> Result<(), Box<dyn Error>> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        Ok(())
    }

    fn extract_rgba_bytes(image: &Image, width: u32, height: u32) -> Result<Vec<u8>, String> {
        let expected_len = (width as usize) * (height as usize) * 4;
        if matches!(
            image.texture_descriptor.format,
            TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb
        ) && let Some(ref data) = image.data
            && data.len() == expected_len
        {
            return Ok(data.clone());
        }

        let dyn_img = image
            .clone()
            .try_into_dynamic()
            .map_err(|e| format!("Failed to convert captured frame: {e:?}"))?;
        let rgba = dyn_img.to_rgba8();
        if rgba.width() != width || rgba.height() != height {
            return Err(format!(
                "Captured frame dimensions {}x{} do not match expected {}x{}",
                rgba.width(),
                rgba.height(),
                width,
                height
            ));
        }
        Ok(rgba.into_raw())
    }

    #[expect(
        clippy::too_many_lines,
        reason = "tech-debt: pre-existing runner; split in follow-up refactor"
    )]
    pub fn run() -> Result<(), Box<dyn Error>> {
        let Some(cfg) = parse_args().map_err(|e| format!("Argument error: {e}"))? else {
            return Ok(());
        };

        ensure_parent_dir(&cfg.out)?;
        if let Some(ref poster) = cfg.poster {
            ensure_parent_dir(poster)?;
        }

        let total_frames = (cfg.duration * cfg.fps as f32).round().max(1.0) as usize;
        let midpoint_frame = total_frames / 2;

        let (session, driver) = build_initial_session_and_driver(&cfg);
        let (mut headless, target_handle) = HeadlessApp::new(&cfg, session, driver);

        // Warmup frames ensure shaders, shadows, UI layout, and font atlases are ready.
        headless.set_sim_active(false);
        headless.update_and_wait();
        headless.update_and_wait();

        let tmp_video = PathBuf::from(format!("{}.tmp_video.mp4", cfg.out.display()));
        let tmp_audio = PathBuf::from(format!("{}.tmp_audio.pcm", cfg.out.display()));
        let video_target = if cfg.audio { &tmp_video } else { &cfg.out };

        let video_size = format!("{}x{}", cfg.width, cfg.height);
        let fps_str = cfg.fps.to_string();
        let mut ffmpeg = Command::new("ffmpeg")
            .args([
                "-y",
                "-hide_banner",
                "-loglevel",
                "error",
                "-f",
                "rawvideo",
                "-pixel_format",
                "rgba",
                "-video_size",
                &video_size,
                "-framerate",
                &fps_str,
                "-i",
                "-",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
                "-crf",
                "24",
                "-preset",
                "fast",
                "-movflags",
                "+faststart",
            ])
            .arg(video_target)
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Failed to spawn ffmpeg (is ffmpeg installed?): {e}"))?;

        let mut stdin = ffmpeg
            .stdin
            .take()
            .ok_or("Failed to open ffmpeg stdin pipe")?;

        let (tx, rx) = mpsc::sync_channel::<(usize, Vec<u8>)>(4);
        let writer_handle = std::thread::spawn(move || -> Result<(), String> {
            let mut next_frame = 0usize;
            let mut pending: BTreeMap<usize, Vec<u8>> = BTreeMap::new();
            while next_frame < total_frames {
                let Ok((idx, bytes)) = rx.recv() else {
                    break;
                };
                pending.insert(idx, bytes);
                while let Some(buf) = pending.remove(&next_frame) {
                    stdin
                        .write_all(&buf)
                        .map_err(|e| format!("Failed writing frame {next_frame} to ffmpeg: {e}"))?;
                    next_frame += 1;
                }
            }
            while let Some(buf) = pending.remove(&next_frame) {
                stdin
                    .write_all(&buf)
                    .map_err(|e| format!("Failed writing frame {next_frame} to ffmpeg: {e}"))?;
                next_frame += 1;
            }
            stdin
                .flush()
                .map_err(|e| format!("Failed flushing ffmpeg stdin: {e}"))?;
            drop(stdin);
            Ok(())
        });

        let captured_count = Arc::new(AtomicUsize::new(0));
        headless.set_sim_active(true);

        for frame_idx in 0..total_frames {
            let mut tx_opt = Some(tx.clone());
            let counter = Arc::clone(&captured_count);
            let width = cfg.width;
            let height = cfg.height;
            let poster_path = if frame_idx == midpoint_frame {
                cfg.poster.clone()
            } else {
                None
            };

            headless
                .sub_apps
                .main
                .world_mut()
                .spawn(Screenshot::image(target_handle.clone()))
                .observe(move |trigger: On<ScreenshotCaptured>| {
                    let img = &trigger.image;
                    match extract_rgba_bytes(img, width, height) {
                        Ok(bytes) => {
                            if let Some(ref p_path) = poster_path
                                && let Err(err) = game::png::save_rgba_png(p_path, width, height, &bytes)
                            {
                                eprintln!(
                                    "[record-proof] Warning: failed to save poster {}: {err}",
                                    p_path.display()
                                );
                            }
                            if let Some(tx_send) = tx_opt.take() {
                                if let Err(err) = tx_send.send((frame_idx, bytes)) {
                                    eprintln!(
                                        "[record-proof] Channel send error on frame {frame_idx}: {err}"
                                    );
                                } else {
                                    counter.fetch_add(1, Ordering::SeqCst);
                                }
                            }
                        }
                        Err(err) => {
                            eprintln!("[record-proof] Frame {frame_idx} extraction error: {err}");
                        }
                    }
                });

            headless.update_and_wait();
        }

        // Flush any remaining asynchronous GPU screenshot readbacks.
        headless.set_sim_active(false);
        for _ in 0..16 {
            if captured_count.load(Ordering::SeqCst) >= total_frames {
                break;
            }
            headless.update_and_wait();
        }

        drop(tx);
        let writer_res = writer_handle
            .join()
            .map_err(|_| "Video writer thread panicked".to_string())?;
        writer_res?;

        let status = ffmpeg.wait()?;
        if !status.success() {
            return Err(format!("ffmpeg exited with status {status}").into());
        }

        let final_captured = captured_count.load(Ordering::SeqCst);
        if final_captured != total_frames {
            let _ = std::fs::remove_file(&tmp_video);
            return Err(format!(
                "Captured {final_captured} of {total_frames} frames; proof clip incomplete"
            )
            .into());
        }

        if cfg.audio {
            let audio_rec = headless
                .sub_apps
                .main
                .world()
                .resource::<ProofAudioRecorder>();
            {
                let file = std::fs::File::create(&tmp_audio)?;
                let mut writer = BufWriter::new(file);
                for &sample in &audio_rec.samples {
                    writer.write_all(&sample.to_le_bytes())?;
                }
                writer.flush()?;
            }

            let mux_status = Command::new("ffmpeg")
                .args(["-y", "-hide_banner", "-loglevel", "error", "-i"])
                .arg(&tmp_video)
                .args([
                    "-f",
                    "f32le",
                    "-ar",
                    &SAMPLE_RATE.to_string(),
                    "-ac",
                    "2",
                    "-i",
                ])
                .arg(&tmp_audio)
                .args([
                    "-c:v",
                    "copy",
                    "-c:a",
                    "aac",
                    "-b:a",
                    "192k",
                    "-shortest",
                    "-movflags",
                    "+faststart",
                ])
                .arg(&cfg.out)
                .status();

            let _ = std::fs::remove_file(&tmp_video);
            let _ = std::fs::remove_file(&tmp_audio);

            let mux_status =
                mux_status.map_err(|e| format!("Failed to spawn ffmpeg for audio muxing: {e}"))?;
            if !mux_status.success() {
                return Err(format!("ffmpeg audio mux exited with status {mux_status}").into());
            }
        }

        let driver_stats = headless.sub_apps.main.world().resource::<ProofDriver>();
        let file_bytes = std::fs::metadata(&cfg.out)?.len();
        let size_label = if file_bytes >= 1024 * 1024 {
            format!("{:.2} MB", file_bytes as f64 / (1024.0 * 1024.0))
        } else {
            format!("{:.1} KB", file_bytes as f64 / 1024.0)
        };

        println!(
            "Proof recorded: {} | {}x{} @ {} fps | {} frames ({:.1}s) | {} | peak speed {:.1} km/h | peak rear slip {:.1} deg",
            cfg.out.display(),
            cfg.width,
            cfg.height,
            cfg.fps,
            total_frames,
            cfg.duration,
            size_label,
            driver_stats.peak_speed_kmh,
            driver_stats.peak_rear_slip_deg,
        );
        if let Some(ref poster) = cfg.poster {
            println!("Poster saved: {}", poster.display());
        }

        Ok(())
    }
}
