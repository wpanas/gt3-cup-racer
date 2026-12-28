//! Keyboard hotkeys, mouse orbit, and zoom systems for interactive `car_studio`.

use std::f32::consts::TAU;

use bevy::{
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit},
    prelude::*,
};
use game::{
    AutoChaseCamera, SimSessionResource, add_world_and_sync_systems, car_mesh::CarDesignHotReload,
    configure_scene_resources, setup_world,
};

use crate::{
    build_studio_session,
    camera::{SteerPreview, StudioCameraState},
    cli::{CliConfig, StudioAngle},
    configure_studio_scene_and_strip_game_hud,
    hud::{spawn_studio_hud, studio_hud_update_system},
};

const ANGLE_KEYS: [(KeyCode, KeyCode, StudioAngle); 6] = [
    (KeyCode::Digit1, KeyCode::Numpad1, StudioAngle::Front34),
    (KeyCode::Digit2, KeyCode::Numpad2, StudioAngle::Rear34),
    (KeyCode::Digit3, KeyCode::Numpad3, StudioAngle::Side),
    (KeyCode::Digit4, KeyCode::Numpad4, StudioAngle::Front),
    (KeyCode::Digit5, KeyCode::Numpad5, StudioAngle::Rear),
    (KeyCode::Digit6, KeyCode::Numpad6, StudioAngle::Top),
];

pub(crate) fn run_interactive(cfg: CliConfig, hot_reload: CarDesignHotReload) {
    let session = build_studio_session(cfg.track_id);

    let mut app = App::new();
    configure_scene_resources(&mut app, session);
    app.insert_resource(hot_reload);
    app.insert_resource(AutoChaseCamera(false));
    app.insert_resource(StudioCameraState::from_angle(
        cfg.angle.unwrap_or(StudioAngle::Front34),
    ));
    app.add_plugins(
        DefaultPlugins
            .set(game::car_mesh::configured_asset_plugin())
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "GT3 Cup Racer — Car Design Studio".to_string(),
                    ..default()
                }),
                ..default()
            }),
    );
    add_world_and_sync_systems(&mut app);
    app.add_systems(
        Startup,
        (
            configure_studio_scene_and_strip_game_hud.after(setup_world),
            spawn_studio_hud,
        ),
    );
    app.add_systems(
        Update,
        (
            studio_controls_and_camera_system.before(game::sync_player_car_system),
            studio_hud_update_system,
        ),
    );
    app.run();
}

fn handle_hotkeys(
    keys: &ButtonInput<KeyCode>,
    studio: &mut StudioCameraState,
    hot_reload: &mut CarDesignHotReload,
) {
    for (digit, numpad, angle) in ANGLE_KEYS {
        if keys.just_pressed(digit) || keys.just_pressed(numpad) {
            studio.apply_preset(angle);
            studio.auto_orbit = false;
            break;
        }
    }
    if keys.just_pressed(KeyCode::Space) {
        studio.auto_orbit = !studio.auto_orbit;
        if studio.auto_orbit && studio.is_top {
            studio.is_top = false;
            studio.pitch = 0.25;
        }
    }
    if keys.just_pressed(KeyCode::KeyB) {
        studio.brakes_on = !studio.brakes_on;
    }
    if keys.just_pressed(KeyCode::KeyS) {
        studio.steer_mode = studio.steer_mode.next();
    }
    if keys.just_pressed(KeyCode::KeyR) {
        let preset = studio.angle;
        studio.apply_preset(preset);
        hot_reload.request_reload();
    }
}

fn handle_orbit_and_zoom(
    dt: f32,
    keys: &ButtonInput<KeyCode>,
    mouse_buttons: &ButtonInput<MouseButton>,
    mouse_motion: AccumulatedMouseMotion,
    mouse_scroll: &AccumulatedMouseScroll,
    studio: &mut StudioCameraState,
) {
    if mouse_buttons.pressed(MouseButton::Left) && mouse_motion.delta != Vec2::ZERO {
        studio.auto_orbit = false;
        if studio.is_top {
            studio.is_top = false;
            studio.pitch = 1.25;
        }
        studio.yaw = (studio.yaw + mouse_motion.delta.x * 0.0075).rem_euclid(TAU);
        studio.pitch = (studio.pitch + mouse_motion.delta.y * 0.0065).clamp(0.03, 1.50);
    }

    let scroll_lines = match mouse_scroll.unit {
        MouseScrollUnit::Line => mouse_scroll.delta.y,
        MouseScrollUnit::Pixel => mouse_scroll.delta.y / 24.0,
    };
    if scroll_lines.abs() > 1e-4 {
        studio.distance = (studio.distance * (1.0 - scroll_lines * 0.09)).clamp(2.2, 16.0);
    }
    if keys.pressed(KeyCode::Equal) || keys.pressed(KeyCode::NumpadAdd) {
        studio.distance = (studio.distance * (1.0 - 1.2 * dt)).clamp(2.2, 16.0);
    }
    if keys.pressed(KeyCode::Minus) || keys.pressed(KeyCode::NumpadSubtract) {
        studio.distance = (studio.distance * (1.0 + 1.2 * dt)).clamp(2.2, 16.0);
    }
    if studio.auto_orbit {
        studio.yaw = (studio.yaw + 0.45 * dt).rem_euclid(TAU);
    }
}

fn studio_controls_and_camera_system(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    mouse_motion: Res<AccumulatedMouseMotion>,
    mouse_scroll: Res<AccumulatedMouseScroll>,
    mut studio: ResMut<StudioCameraState>,
    mut hot_reload: ResMut<CarDesignHotReload>,
    mut session: ResMut<SimSessionResource>,
    mut cam_query: Query<&mut Transform, With<Camera3d>>,
) {
    handle_hotkeys(&keys, &mut studio, &mut hot_reload);
    handle_orbit_and_zoom(
        time.delta_secs(),
        &keys,
        &mouse_buttons,
        *mouse_motion,
        &mouse_scroll,
        &mut studio,
    );

    let max_steer = session.0.params.max_steer_angle;
    session.0.car.is_braking = studio.brakes_on;
    session.0.car.steer_angle = match studio.steer_mode {
        SteerPreview::Off => 0.0,
        SteerPreview::Left => max_steer * 0.78,
        SteerPreview::Right => -max_steer * 0.78,
        SteerPreview::Sweep => (time.elapsed_secs() * 2.2).sin() * max_steer * 0.78,
    };

    let tf = studio.compute_transform(session.0.car.pos, session.0.car.heading);
    for mut cam_tf in cam_query.iter_mut() {
        *cam_tf = tf;
    }
}
