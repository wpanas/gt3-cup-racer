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
    camera::{ChaseCamera, ImpactShake},
    configure_scene_resources,
    effects::SparkPool,
    hud::{HudSystems, StartPromptOverlay},
    loading::AppState,
    register_prop_impacts, register_wall_impact, register_wall_sparks,
};
use sim::{GameSession, SessionEvent};

use crate::audio::ProofAudioRecorder;
use crate::cli::{CliConfig, Scenario};
use crate::scenario::{ProofDriver, SHOWCASE_ORBIT_SECS};

pub(crate) struct HeadlessApp {
    sub_apps: SubApps,
}

impl HeadlessApp {
    pub(crate) fn new(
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

        let mut target_image =
            Image::new_target_texture(cfg.width, cfg.height, TextureFormat::Rgba8UnormSrgb, None);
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
        app.add_systems(Update, update_showcase_sequence.after(HudSystems));

        app.finish();
        app.cleanup();

        let sub_apps = std::mem::take(app.sub_apps_mut());
        (Self { sub_apps }, target_handle)
    }

    pub(crate) fn update_and_wait(&mut self) {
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
                    match extract_rgba_bytes(img, width, height) {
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
