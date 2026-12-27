//! Headless simulation stepping and showcase camera choreography for `record_proof`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;

use bevy::{
    app::SubApps,
    pbr::{DistanceFog, FogFalloff},
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
use game::{
    AutoChaseCamera, SimSessionResource, VisualSyncState, add_staged_world_and_sync_systems,
    add_world_and_sync_systems,
    atmosphere::sky::SkyDome,
    camera::{ChaseCamera, ImpactShake, compute_aerial_framing},
    configure_scene_resources,
    effects::SparkPool,
    headless,
    hud::{HudSystems, StartPromptOverlay},
    loading::AppState,
    pause::{
        PauseMenuState, PausePlugin, PauseState, PauseView, ResumeCountdown,
        spawn_countdown_overlay,
    },
    register_prop_impacts, register_wall_impact, register_wall_sparks,
};
use sim::{GameSession, SessionEvent};

use crate::audio::ProofAudioRecorder;
use crate::cli::{CliConfig, Scenario};
use crate::overlay::{
    ShowcaseOverlay, ShowcaseOverlayRoot, spawn_showcase_overlay, update_showcase_overlay,
};
use crate::scenario::{ProofDriver, SHOWCASE_ORBIT_SECS};

#[derive(Resource)]
struct HideHud(bool);

#[derive(Resource)]
struct AerialLiveState {
    elapsed: f32,
    duration: f32,
}

pub(crate) struct HeadlessApp {
    sub_apps: SubApps,
}

impl HeadlessApp {
    pub(crate) fn new(
        cfg: &CliConfig,
        session: GameSession,
        driver: ProofDriver,
    ) -> (Self, Handle<Image>) {
        let mut app = headless::create_headless_app(f64::from(cfg.fps));

        let audio_rec = ProofAudioRecorder::new(cfg.audio, &session, cfg.atmosphere);
        configure_scene_resources(&mut app, session);
        let profile = game::atmosphere::AtmosphereProfile::for_preset(cfg.atmosphere);
        app.insert_resource(game::atmosphere::ActiveAtmosphere(cfg.atmosphere))
            .insert_resource(ClearColor(profile.clear_color()))
            .insert_resource(GlobalAmbientLight {
                color: profile.ambient_color,
                brightness: profile.ambient_brightness(),
                ..default()
            });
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
        app.insert_resource(HideHud(cfg.no_hud));
        app.insert_resource(AerialLiveState {
            elapsed: 0.0,
            duration: cfg.duration,
        });
        if let Some(ref ov) = cfg.overlay {
            app.insert_resource(ShowcaseOverlay::from_config(ov, cfg.duration, cfg.height));
            app.add_systems(Startup, spawn_showcase_overlay);
            app.add_systems(Update, update_showcase_overlay);
        }

        let is_loading = driver.scenario == Scenario::Loading;
        let is_pause = matches!(driver.scenario, Scenario::Pause | Scenario::PauseTracks);
        let target_handle = headless::attach_offscreen_target(&mut app, cfg.width, cfg.height);
        app.insert_resource(driver);

        if is_loading {
            add_staged_world_and_sync_systems(&mut app);
            app.add_systems(
                FixedUpdate,
                step_proof_simulation.run_if(in_state(AppState::Playing)),
            );
        } else if is_pause {
            add_world_and_sync_systems(&mut app);
            app.init_state::<AppState>()
                .insert_state(AppState::Playing)
                .add_plugins(PausePlugin)
                .add_systems(Startup, |mut commands: Commands| {
                    spawn_countdown_overlay(&mut commands);
                })
                .add_systems(
                    FixedUpdate,
                    step_proof_simulation.run_if(in_state(PauseState::Running)),
                )
                .add_systems(Update, update_pause_sequence);
        } else {
            add_world_and_sync_systems(&mut app);
            app.add_systems(FixedUpdate, step_proof_simulation);
        }
        app.add_systems(
            Update,
            (
                update_showcase_sequence,
                update_aerial_camera,
                apply_hide_hud,
            )
                .after(HudSystems),
        );

        app.finish();
        app.cleanup();

        let sub_apps = std::mem::take(app.sub_apps_mut());
        (Self { sub_apps }, target_handle)
    }

    pub(crate) fn update_and_wait(&mut self) {
        headless::update_and_wait(&mut self.sub_apps);
    }

    pub(crate) fn set_render_enabled(&mut self, enabled: bool) {
        headless::set_render_enabled(&mut self.sub_apps, enabled);
    }

    pub(crate) fn set_sim_active(&mut self, active: bool) {
        self.sub_apps
            .main
            .world_mut()
            .resource_mut::<ProofDriver>()
            .sim_active = active;
    }

    pub(crate) fn capture_frames(
        &mut self,
        target_handle: &Handle<Image>,
        cfg: &CliConfig,
        total_frames: usize,
        midpoint_frame: usize,
        tx: mpsc::SyncSender<(usize, Vec<u8>)>,
    ) -> usize {
        let captured_count = Arc::new(AtomicUsize::new(0));
        self.set_sim_active(true);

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

            self.sub_apps
                .main
                .world_mut()
                .spawn(Screenshot::image(target_handle.clone()))
                .observe(move |trigger: On<ScreenshotCaptured>| {
                    let img = &trigger.image;
                    match headless::extract_rgba_bytes(img, width, height) {
                        Ok(bytes) => {
                            if let Some(ref p_path) = poster_path
                                && let Err(err) =
                                    game::png::save_rgba_png(p_path, width, height, &bytes)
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

            self.update_and_wait();
        }

        // Flush any remaining asynchronous GPU screenshot readbacks.
        self.set_sim_active(false);
        for _ in 0..16 {
            if captured_count.load(Ordering::SeqCst) >= total_frames {
                break;
            }
            self.update_and_wait();
        }

        captured_count.load(Ordering::SeqCst)
    }

    pub(crate) fn capture_poster(
        &mut self,
        target_handle: &Handle<Image>,
        cfg: &CliConfig,
        total_frames: usize,
    ) -> Result<(), String> {
        let poster_path = cfg
            .poster
            .clone()
            .ok_or_else(|| "--poster-only requires --poster <path>".to_string())?;
        let captured = Arc::new(AtomicBool::new(false));
        let capture_err: Arc<std::sync::Mutex<Option<String>>> =
            Arc::new(std::sync::Mutex::new(None));
        let last_frame = total_frames.saturating_sub(1);
        self.set_sim_active(true);

        for frame_idx in 0..total_frames {
            let is_capture = frame_idx == last_frame;
            self.set_render_enabled(is_capture);
            if is_capture {
                let captured_flag = Arc::clone(&captured);
                let err_slot = Arc::clone(&capture_err);
                let p_path = poster_path.clone();
                let width = cfg.width;
                let height = cfg.height;

                self.sub_apps
                    .main
                    .world_mut()
                    .spawn(Screenshot::image(target_handle.clone()))
                    .observe(move |trigger: On<ScreenshotCaptured>| {
                        let img = &trigger.image;
                        let res =
                            headless::extract_rgba_bytes(img, width, height).and_then(|bytes| {
                                game::png::save_rgba_png(&p_path, width, height, &bytes).map_err(
                                    |err| {
                                        format!("Failed to save poster {}: {err}", p_path.display())
                                    },
                                )
                            });
                        if let Err(err) = res
                            && let Ok(mut slot) = err_slot.lock()
                        {
                            *slot = Some(err);
                        }
                        captured_flag.store(true, Ordering::SeqCst);
                    });
            }

            self.update_and_wait();
        }

        self.set_sim_active(false);
        self.set_render_enabled(false);
        for _ in 0..16 {
            if captured.load(Ordering::SeqCst) {
                break;
            }
            self.update_and_wait();
        }

        if let Ok(mut slot) = capture_err.lock()
            && let Some(err) = slot.take()
        {
            return Err(err);
        }
        if !captured.load(Ordering::SeqCst) {
            return Err("Timed out waiting for poster screenshot readback".to_string());
        }
        Ok(())
    }

    pub(crate) fn audio_samples(&self) -> &[f32] {
        self.sub_apps
            .main
            .world()
            .resource::<ProofAudioRecorder>()
            .samples()
    }

    pub(crate) fn driver(&self) -> &ProofDriver {
        self.sub_apps.main.world().resource::<ProofDriver>()
    }
}

fn step_proof_simulation(
    time: Res<Time<Fixed>>,
    mut session: ResMut<SimSessionResource>,
    mut visual: ResMut<VisualSyncState>,
    mut driver: ResMut<ProofDriver>,
    mut audio_rec: ResMut<ProofAudioRecorder>,
    mut shake: ResMut<ImpactShake>,
    mut sparks: ResMut<SparkPool>,
) {
    if !driver.sim_active || driver.scenario == Scenario::Aerial {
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
    register_wall_sparks(&mut sparks, &session.0);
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
        return;
    }

    auto_cam.0 = false;
    let t = driver.showcase_time;
    let max_steer_angle = session.0.params.max_steer_angle;
    let car = &mut session.0.car;
    car.steer_angle = (t * 2.4).sin() * max_steer_angle * 0.78;
    car.is_braking = ((t * 1.6) as i32) % 2 == 1;

    let center = Vec3::new(car.pos.x, 0.7, car.pos.y);
    let base_angle = -car.heading - 0.55;
    let orbit_angle = base_angle + (t / SHOWCASE_ORBIT_SECS) * 3.7;
    let radius = 6.8;
    let cam_pos = center
        + Vec3::new(
            orbit_angle.cos() * radius,
            2.1 + (t * 0.9).sin() * 0.25,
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

fn update_aerial_camera(
    time: Res<Time>,
    driver: Res<ProofDriver>,
    session: Res<SimSessionResource>,
    mut aerial_live: ResMut<AerialLiveState>,
    mut auto_cam: ResMut<AutoChaseCamera>,
    mut cam_query: Query<(
        &Camera,
        &mut Transform,
        &mut Projection,
        &mut ChaseCamera,
        Option<&mut DistanceFog>,
    )>,
    mut sky_query: Query<&mut Visibility, (With<SkyDome>, Without<Node>)>,
    mut hud_query: Query<
        &mut Visibility,
        (
            With<Node>,
            Without<ChildOf>,
            Without<SkyDome>,
            Without<ShowcaseOverlayRoot>,
        ),
    >,
) {
    if !matches!(driver.scenario, Scenario::Aerial | Scenario::AerialLive) {
        return;
    }
    auto_cam.0 = false;

    let zoom_scale = if driver.scenario == Scenario::AerialLive {
        if driver.sim_active {
            aerial_live.elapsed += time.delta_secs();
        }
        let progress = (aerial_live.elapsed / aerial_live.duration.max(0.1)).clamp(0.0, 1.0);
        let smooth = progress * progress * (3.0 - 2.0 * progress);
        1.04 - 0.14 * smooth
    } else {
        1.0
    };

    for (camera, mut tf, mut projection, mut cam, fog_opt) in &mut cam_query {
        let aspect = camera
            .logical_viewport_size()
            .filter(|s| s.y > 0.0)
            .map_or(16.0 / 9.0, |s| s.x / s.y);
        let framing = compute_aerial_framing(&session.0.track, aspect);
        let offset = (framing.position - framing.look_target) * zoom_scale;
        let position = framing.look_target + offset;

        cam.look_target = framing.look_target;
        tf.translation = position;
        tf.look_at(framing.look_target, Vec3::Y);

        if let Projection::Perspective(ref mut persp) = *projection {
            persp.fov = framing.fov;
            persp.far = framing.far;
        }
        if let Some(mut fog) = fog_opt {
            fog.falloff = FogFalloff::Linear {
                start: framing.far,
                end: framing.far * 2.0,
            };
        }
    }

    for mut vis in &mut sky_query {
        *vis = Visibility::Hidden;
    }
    for mut vis in &mut hud_query {
        *vis = Visibility::Hidden;
    }
}

fn apply_hide_hud(
    hide_hud: Res<HideHud>,
    mut hud_query: Query<
        &mut Visibility,
        (
            With<Node>,
            Without<ChildOf>,
            Without<SkyDome>,
            Without<ShowcaseOverlayRoot>,
        ),
    >,
) {
    if !hide_hud.0 {
        return;
    }
    for mut vis in &mut hud_query {
        *vis = Visibility::Hidden;
    }
}

fn update_pause_sequence(
    time: Res<Time>,
    mut driver: ResMut<ProofDriver>,
    session: Res<SimSessionResource>,
    pause_state: Res<State<PauseState>>,
    mut next_pause: ResMut<NextState<PauseState>>,
    mut pause_menu: ResMut<PauseMenuState>,
    countdown: Res<ResumeCountdown>,
    mut audio_rec: ResMut<ProofAudioRecorder>,
) {
    if !matches!(driver.scenario, Scenario::Pause | Scenario::PauseTracks) || !driver.sim_active {
        return;
    }
    let dt = time.delta_secs();
    driver.pause_elapsed += dt;

    if driver.pause_stage == 0 && driver.pause_elapsed >= 1.8 {
        driver.pause_stage = 1;
        next_pause.set(PauseState::Paused);
    } else if driver.scenario == Scenario::PauseTracks
        && driver.pause_stage == 1
        && *pause_state.get() == PauseState::Paused
    {
        driver.pause_stage = 2;
        pause_menu.view = PauseView::TrackSelect;
    } else if driver.scenario == Scenario::Pause
        && driver.pause_stage == 1
        && driver.pause_elapsed >= 3.8
    {
        driver.pause_stage = 2;
        driver.pause_last_digit = 3;
        next_pause.set(PauseState::Countdown);
        audio_rec.trigger_countdown_beep(false);
    }

    match pause_state.get() {
        PauseState::Paused => {
            audio_rec.record_paused_step(&session.0, dt);
        }
        PauseState::Countdown => {
            if countdown.last_announced_digit < driver.pause_last_digit {
                driver.pause_last_digit = countdown.last_announced_digit;
                audio_rec.trigger_countdown_beep(false);
            }
            audio_rec.record_paused_step(&session.0, dt);
        }
        PauseState::Running => {
            if driver.pause_stage == 2 {
                driver.pause_stage = 3;
                audio_rec.trigger_countdown_beep(true);
            }
        }
    }
}
