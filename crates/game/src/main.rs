//! Native and WASM binary entry point, keyboard input mapping, and main `Bevy` loop.

use bevy::prelude::*;
#[cfg(feature = "dev-tools")]
use game::dev_presets;
use game::{
    PendingRestart, SimSessionResource, TrackPersistenceEnabled, VisualSyncState,
    add_staged_world_and_sync_systems, audio,
    camera::{self, CameraPreset, ChaseCamera, ImpactShake},
    configure_scene_resources, effects,
    loading::AppState,
    pause::PauseState,
    persistence, register_prop_impacts, register_wall_impact, register_wall_sparks,
};
use sim::{CarInput, GameSession, SessionEvent, Track};

fn main() {
    let bench_cfg = game::perf::web_bench::read_browser_bench_config();
    let saved_car = if bench_cfg.is_some() {
        None
    } else {
        Some(persistence::load_last_car())
    };
    let session = if let Some(ref cfg) = bench_cfg {
        game::perf::web_bench::build_bench_session(cfg.track)
    } else {
        let track_id = persistence::load_last_track();
        let track = Track::by_id(track_id);
        let car_id = saved_car.unwrap_or_default();
        let best_ghost = persistence::load_best_ghost(track_id.id(), car_id);
        GameSession::new(track, best_ghost)
    };

    let mut app = App::new();
    configure_scene_resources(&mut app, session);
    if let Some(ref cfg) = bench_cfg {
        let profile = game::atmosphere::AtmosphereProfile::for_preset(cfg.atmosphere);
        app.insert_resource(TrackPersistenceEnabled(false))
            .insert_resource(game::atmosphere::ActiveAtmosphere(cfg.atmosphere))
            .insert_resource(ClearColor(profile.clear_color()))
            .insert_resource(GlobalAmbientLight {
                color: profile.ambient_color,
                brightness: profile.ambient_brightness(),
                ..default()
            });
    } else if let Some(saved_car) = saved_car {
        app.world_mut()
            .resource_mut::<game::car_mesh::CarDesignHotReload>()
            .design
            .model = saved_car;
        app.insert_resource(TrackPersistenceEnabled(true));
    }

    let plugins = DefaultPlugins
        .set(game::car_mesh::configured_asset_plugin())
        .set(WindowPlugin {
            primary_window: Some(Window {
                title: "GT3 Cup Racer".to_string(),
                fit_canvas_to_parent: true,
                prevent_default_event_handling: true,
                ..default()
            }),
            ..default()
        });
    #[cfg(target_arch = "wasm32")]
    let plugins = plugins.set(bevy::render::RenderPlugin {
        render_creation: bevy::render::settings::WgpuSettings {
            power_preference: bevy::render::settings::PowerPreference::HighPerformance,
            ..default()
        }
        .into(),
        ..default()
    });
    app.add_plugins(plugins);
    if bench_cfg.is_none() {
        audio::add_audio_systems(&mut app);
    }
    add_staged_world_and_sync_systems(&mut app);
    app.add_systems(Startup, configure_virtual_time_clamp);

    if let Some(cfg) = bench_cfg {
        app.add_plugins(game::perf::web_bench::WebBenchPlugin { config: cfg });
    } else {
        app.add_systems(
            FixedUpdate,
            step_simulation
                .run_if(in_state(AppState::Playing))
                .run_if(in_state(PauseState::Running)),
        )
        .add_systems(
            Update,
            (handle_restart, handle_camera_toggle)
                .run_if(in_state(AppState::Playing))
                .run_if(in_state(PauseState::Running)),
        );
        #[cfg(feature = "dev-tools")]
        app.add_systems(
            Update,
            dev_presets::handle_dev_preset_input_system
                .run_if(in_state(AppState::Playing))
                .run_if(in_state(PauseState::Running)),
        );
    }
    app.run();
}

fn configure_virtual_time_clamp(mut time: ResMut<Time<Virtual>>) {
    time.set_max_delta(std::time::Duration::from_millis(50));
}

fn read_car_input(keys: &ButtonInput<KeyCode>) -> CarInput {
    let throttle = if keys.pressed(KeyCode::KeyW) || keys.pressed(KeyCode::ArrowUp) {
        1.0
    } else {
        0.0
    };
    let brake = if keys.pressed(KeyCode::KeyS) || keys.pressed(KeyCode::ArrowDown) {
        1.0
    } else {
        0.0
    };
    let left = if keys.pressed(KeyCode::KeyA) || keys.pressed(KeyCode::ArrowLeft) {
        1.0
    } else {
        0.0
    };
    let right = if keys.pressed(KeyCode::KeyD) || keys.pressed(KeyCode::ArrowRight) {
        1.0
    } else {
        0.0
    };
    CarInput {
        throttle,
        brake,
        steer: left - right,
    }
}

fn handle_camera_toggle(keys: Res<ButtonInput<KeyCode>>, mut preset: ResMut<CameraPreset>) {
    if keys.just_pressed(KeyCode::KeyC) {
        *preset = preset.next();
    }
}

fn handle_restart(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut pending_restart: ResMut<PendingRestart>,
    mut session: ResMut<SimSessionResource>,
    mut visual: ResMut<VisualSyncState>,
    preset: Res<CameraPreset>,
    cam_query: Query<(
        &mut Transform,
        &mut Projection,
        &Camera,
        &mut ChaseCamera,
        Option<&mut DistanceFog>,
    )>,
    audio_ctrl: Res<audio::AudioControl>,
    mut shake: ResMut<ImpactShake>,
    #[cfg(feature = "dev-tools")] mut dev_presets: ResMut<dev_presets::DevHandlingPresets>,
) {
    if keys.just_pressed(KeyCode::KeyR) || pending_restart.0 {
        pending_restart.0 = false;
        session.0.restart();
        #[cfg(feature = "dev-tools")]
        dev_presets.on_lap_reset();
        visual.prev_car = None;
        visual.prev_ghost = None;
        visual.display_car = None;
        let cam_car = camera::framing_car_for_session(&session.0, &session.0.car);
        camera::snap_generally_camera(&cam_car, &session.0.track, *preset, cam_query);
        commands.trigger(effects::ClearEffects);
        audio_ctrl.trigger_reset();
        shake.reset();
    }
}

fn step_simulation(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time<Fixed>>,
    mut session: ResMut<SimSessionResource>,
    mut visual: ResMut<VisualSyncState>,
    car_design: Res<game::car_mesh::CarDesignHotReload>,
    audio_ctrl: Res<audio::AudioControl>,
    mut shake: ResMut<ImpactShake>,
    mut sparks: ResMut<effects::SparkPool>,
    #[cfg(feature = "dev-tools")] mut dev_presets: ResMut<dev_presets::DevHandlingPresets>,
) {
    let input = read_car_input(&keys);
    let dt = time.delta_secs();
    visual.prev_car = Some(session.0.car.clone());
    visual.prev_ghost = session.0.ghost_pose();
    let event = session.0.step(input, dt);
    if session.0.car.wall_impact > 1.0 {
        audio_ctrl.trigger_wall_impact(session.0.car.wall_impact);
    }
    for ev in &session.0.props.last_impacts {
        audio_ctrl.trigger_prop_impact(ev.speed, ev.broke);
    }
    register_wall_impact(&mut shake, &session.0);
    register_prop_impacts(&mut shake, &session.0);
    register_wall_sparks(&mut sparks, &session.0);
    #[cfg(feature = "dev-tools")]
    let pb_save_allowed = dev_presets.is_pb_save_allowed();
    #[cfg(not(feature = "dev-tools"))]
    let pb_save_allowed = true;

    match event {
        Some(SessionEvent::NewBestLap(_)) => {
            audio_ctrl.trigger_lap_complete(true);
            let car_id = car_design.design.model;
            if pb_save_allowed {
                if let Some(ref ghost) = session.0.best_ghost {
                    persistence::save_best_ghost(ghost, car_id);
                }
            } else {
                // Non-stock dev preset laps must not overwrite the player's real PB ghost.
                session.0.best_ghost = persistence::load_best_ghost(&session.0.track.id, car_id);
            }
            #[cfg(feature = "dev-tools")]
            dev_presets.on_lap_reset();
        }
        Some(SessionEvent::CompletedLap(_)) => {
            audio_ctrl.trigger_lap_complete(false);
            #[cfg(feature = "dev-tools")]
            dev_presets.on_lap_reset();
        }
        Some(SessionEvent::InvalidatedLap(_)) => {
            #[cfg(feature = "dev-tools")]
            dev_presets.on_lap_reset();
        }
        Some(SessionEvent::Started | SessionEvent::CornerCut) | None => {}
    }
}
