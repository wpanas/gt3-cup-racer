use bevy::prelude::*;
use game::{
    SimSessionResource, VisualSyncState, add_staged_world_and_sync_systems, audio,
    camera::{CameraPreset, ImpactShake},
    configure_scene_resources, loading::AppState, persistence, register_wall_impact,
    register_wall_sparks, skidmarks,
};
use sim::{CarInput, GameSession, SessionEvent, Track};

fn main() {
    let track = Track::stuttgart_cup_ring();
    let best_ghost = persistence::load_best_ghost();
    let session = GameSession::new(track, best_ghost);

    let mut app = App::new();
    configure_scene_resources(&mut app, session);
    let plugins = DefaultPlugins.set(WindowPlugin {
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
    audio::add_audio_systems(&mut app);
    add_staged_world_and_sync_systems(&mut app);
    app.add_systems(Startup, configure_virtual_time_clamp)
        .add_systems(
            FixedUpdate,
            step_simulation.run_if(in_state(AppState::Playing)),
        )
        .add_systems(
            Update,
            (handle_restart, handle_camera_toggle).run_if(in_state(AppState::Playing)),
        )
        .run();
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

fn handle_camera_toggle(
    keys: Res<ButtonInput<KeyCode>>,
    mut preset: ResMut<CameraPreset>,
) {
    if keys.just_pressed(KeyCode::KeyC) {
        *preset = preset.next();
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn handle_restart(
    keys: Res<ButtonInput<KeyCode>>,
    mut session: ResMut<SimSessionResource>,
    mut visual: ResMut<VisualSyncState>,
    mut pool: ResMut<skidmarks::EffectsPool>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut smoke_query: Query<
        (&mut Visibility, &mut skidmarks::SmokePuff),
        Without<skidmarks::ImpactSpark>,
    >,
    mut spark_query: Query<
        (&mut Visibility, &mut skidmarks::ImpactSpark),
        Without<skidmarks::SmokePuff>,
    >,
    audio_ctrl: Res<audio::AudioControl>,
    mut shake: ResMut<ImpactShake>,
) {
    if keys.just_pressed(KeyCode::KeyR) {
        session.0.restart();
        visual.prev_car = None;
        visual.prev_ghost = None;
        visual.display_car = None;
        skidmarks::clear_skidmarks(&mut pool, &mut meshes, &mut smoke_query, &mut spark_query);
        audio_ctrl.trigger_reset();
        shake.reset();
    }
}

fn step_simulation(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time<Fixed>>,
    mut session: ResMut<SimSessionResource>,
    mut visual: ResMut<VisualSyncState>,
    audio_ctrl: Res<audio::AudioControl>,
    mut shake: ResMut<ImpactShake>,
    mut pool: ResMut<skidmarks::EffectsPool>,
) {
    let input = read_car_input(&keys);
    let dt = time.delta_secs();
    visual.prev_car = Some(session.0.car.clone());
    visual.prev_ghost = session.0.ghost_pose();
    let event = session.0.step(input, dt);
    if session.0.car.wall_impact > 1.0 {
        audio_ctrl.trigger_wall_impact(session.0.car.wall_impact);
    }
    register_wall_impact(&mut shake, &session.0);
    register_wall_sparks(&mut pool, &session.0);
    match event {
        Some(SessionEvent::NewBestLap(_)) => {
            audio_ctrl.trigger_lap_complete(true);
            if let Some(ref ghost) = session.0.best_ghost {
                persistence::save_best_ghost(ghost);
            }
        }
        Some(SessionEvent::CompletedLap(_)) => {
            audio_ctrl.trigger_lap_complete(false);
        }
        Some(SessionEvent::Started | SessionEvent::CornerCut | SessionEvent::InvalidatedLap(_))
        | None => {}
    }
}
