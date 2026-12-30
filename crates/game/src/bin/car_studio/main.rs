//! Entry point for the `car_studio` interactive viewer and snapshot renderer.

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
mod camera;
#[cfg(not(target_arch = "wasm32"))]
mod cli;
#[cfg(not(target_arch = "wasm32"))]
mod hud;
#[cfg(not(target_arch = "wasm32"))]
mod interactive;
#[cfg(not(target_arch = "wasm32"))]
mod snapshot;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    run()
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn build_studio_session(track_id: sim::TrackId) -> sim::GameSession {
    let track = sim::Track::by_id(track_id);
    let mut session = sim::GameSession::new(track, None);
    let fwd = session.car.forward();
    session.car.pos += fwd * 3.8;
    session
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn configure_studio_scene_and_strip_game_hud(
    mut commands: bevy::prelude::Commands,
    gameplay_hud_roots: bevy::prelude::Query<
        bevy::prelude::Entity,
        (
            bevy::prelude::With<bevy::prelude::Node>,
            bevy::prelude::Without<bevy::prelude::ChildOf>,
            bevy::prelude::Without<hud::StudioHudRoot>,
        ),
    >,
    mut cam_query: bevy::prelude::Query<
        &mut bevy::prelude::Projection,
        bevy::prelude::With<bevy::prelude::Camera3d>,
    >,
    mut light_query: bevy::prelude::Query<
        &mut bevy::light::CascadeShadowConfig,
        bevy::prelude::With<bevy::prelude::DirectionalLight>,
    >,
) {
    use bevy::light::CascadeShadowConfigBuilder;
    use bevy::prelude::*;

    for entity in gameplay_hud_roots.iter() {
        commands.entity(entity).despawn();
    }
    for mut proj in cam_query.iter_mut() {
        *proj = Projection::Perspective(PerspectiveProjection {
            fov: 36.0_f32.to_radians(),
            near: 0.10,
            far: 900.0,
            ..default()
        });
    }
    for mut cascades in light_query.iter_mut() {
        *cascades = CascadeShadowConfigBuilder {
            num_cascades: 4,
            minimum_distance: 0.1,
            first_cascade_far_bound: 18.0,
            maximum_distance: 280.0,
            ..default()
        }
        .build();
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn run() -> Result<(), Box<dyn std::error::Error>> {
    use game::car_mesh::CarDesignHotReload;

    let Some(cfg) = cli::parse_args().map_err(|e| format!("Argument error: {e}"))? else {
        return Ok(());
    };
    let mut hot_reload = CarDesignHotReload::from_optional_path(cfg.spec.clone())
        .map_err(|e| format!("Spec load error: {e}"))?;
    if let Some(model) = cfg.car_model {
        hot_reload.design.model = model;
    }

    if cfg.snapshot {
        snapshot::run_snapshot(cfg, hot_reload)
    } else {
        interactive::run_interactive(cfg, hot_reload);
        Ok(())
    }
}
