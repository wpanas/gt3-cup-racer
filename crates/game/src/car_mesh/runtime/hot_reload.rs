//! File-watcher resource and live car-respawn system for `car_design.json` hot-reload.

use std::path::PathBuf;
use std::time::SystemTime;

use bevy::prelude::*;
use sim::CarParams;

use super::super::assets::{CarGlbAsset, CarModelAssets, LoadedCarAssets};
use super::super::design::{CarDesign, DEFAULT_CAR_DESIGN_PATH};
use super::components::{GhostCarRoot, PlayerCarRoot};
use super::ghost::spawn_ghost_car_with_design;
use super::spawn::spawn_player_car_with_atmosphere;
#[cfg(test)]
use super::spawn::spawn_player_car_with_design;

/// Tracks the active `CarDesign` and optionally watches a JSON spec file on disk for live hot-reload.
#[derive(Resource)]
pub struct CarDesignHotReload {
    pub spec_path: Option<PathBuf>,
    pub design: CarDesign,
    pub last_modified: Option<SystemTime>,
    pub poll_accum: f32,
    pub reload_count: u32,
    pub last_error: Option<String>,
    pub last_reload_time_secs: Option<f32>,
    pub force_reload: bool,
}

impl CarDesignHotReload {
    /// Default watcher: watches `assets/car_design.json` on native if present, else uses embedded JSON.
    pub fn default_watch() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let path = PathBuf::from(DEFAULT_CAR_DESIGN_PATH);
            if path.exists() {
                let last_modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
                match CarDesign::load_from_path(&path) {
                    Ok(design) => {
                        return Self {
                            spec_path: Some(path),
                            design,
                            last_modified,
                            poll_accum: 0.0,
                            reload_count: 0,
                            last_error: None,
                            last_reload_time_secs: None,
                            force_reload: false,
                        };
                    }
                    Err(err) => {
                        eprintln!("[car-design] Warning loading {}: {err}", path.display());
                        return Self {
                            spec_path: Some(path),
                            design: CarDesign::embedded(),
                            last_modified,
                            poll_accum: 0.0,
                            reload_count: 0,
                            last_error: Some(err),
                            last_reload_time_secs: None,
                            force_reload: false,
                        };
                    }
                }
            }
        }
        Self {
            spec_path: None,
            design: CarDesign::embedded(),
            last_modified: None,
            poll_accum: 0.0,
            reload_count: 0,
            last_error: None,
            last_reload_time_secs: None,
            force_reload: false,
        }
    }

    /// Loads a strict custom spec path (used by `car-studio --spec <path>`), or falls back to `default_watch()`.
    pub fn from_optional_path(spec_path: Option<PathBuf>) -> Result<Self, String> {
        let Some(path) = spec_path else {
            return Ok(Self::default_watch());
        };
        let last_modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        let design = CarDesign::load_from_path(&path)?;
        Ok(Self {
            spec_path: Some(path),
            design,
            last_modified,
            poll_accum: 0.0,
            reload_count: 0,
            last_error: None,
            last_reload_time_secs: None,
            force_reload: false,
        })
    }

    pub fn request_reload(&mut self) {
        self.force_reload = true;
    }

    pub fn spec_label(&self) -> String {
        match &self.spec_path {
            Some(p) => p.display().to_string(),
            None => format!("{DEFAULT_CAR_DESIGN_PATH} (embedded)"),
        }
    }
}

/// Despawns existing player & ghost car hierarchies and respawns them with `design`.
pub fn respawn_cars_with_design(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    params: &CarParams,
    design: &CarDesign,
    loaded: &LoadedCarAssets<'_>,
    existing_players: &[Entity],
    existing_ghosts: &[Entity],
) {
    respawn_cars_with_atmosphere(
        commands,
        meshes,
        materials,
        images,
        params,
        design,
        loaded,
        existing_players,
        existing_ghosts,
        true,
    );
}

/// Despawns existing player & ghost car hierarchies and respawns them with `design` and atmosphere headlights.
pub fn respawn_cars_with_atmosphere(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    params: &CarParams,
    design: &CarDesign,
    loaded: &LoadedCarAssets<'_>,
    existing_players: &[Entity],
    existing_ghosts: &[Entity],
    headlights_on: bool,
) {
    for &entity in existing_players {
        commands.entity(entity).despawn();
    }
    for &entity in existing_ghosts {
        commands.entity(entity).despawn();
    }
    spawn_player_car_with_atmosphere(
        commands,
        meshes,
        materials,
        images,
        params,
        design,
        loaded,
        headlights_on,
    );
    spawn_ghost_car_with_design(commands, meshes, materials, images, params, design, loaded);
}

/// Polls the watched `CarDesign` JSON file on native targets and hot-reloads the car meshes on save.
#[cfg(target_arch = "wasm32")]
pub fn poll_car_design_hot_reload_system() {}

/// Polls the watched `CarDesign` JSON file on native targets and hot-reloads the car meshes on save.
#[cfg(not(target_arch = "wasm32"))]
pub fn poll_car_design_hot_reload_system(
    time: Res<Time>,
    mut hot_reload: ResMut<CarDesignHotReload>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut car_glbs: ResMut<Assets<CarGlbAsset>>,
    mut car_assets: ResMut<CarModelAssets>,
    session: Option<Res<crate::SimSessionResource>>,
    atmosphere: Option<Res<crate::atmosphere::ActiveAtmosphere>>,
    player_query: Query<Entity, With<PlayerCarRoot>>,
    ghost_query: Query<Entity, With<GhostCarRoot>>,
) {
    let Some(path) = hot_reload.spec_path.clone() else {
        return;
    };

    let forced = hot_reload.force_reload;
    if !forced {
        hot_reload.poll_accum += time.delta_secs();
        if hot_reload.poll_accum < 0.15 {
            return;
        }
        hot_reload.poll_accum = 0.0;
    }

    let current_mod = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
    let changed = forced || (current_mod.is_some() && current_mod != hot_reload.last_modified);
    if !changed {
        return;
    }
    hot_reload.force_reload = false;
    hot_reload.last_modified = current_mod;

    match CarDesign::load_from_path(&path) {
        Ok(new_design) => {
            if !forced && new_design == hot_reload.design && hot_reload.last_error.is_none() {
                return;
            }
            if let Err(err) = car_assets.ensure_loaded_sync(
                new_design.model,
                &mut meshes,
                &mut car_glbs,
                &mut images,
            ) {
                eprintln!("[car-design] Hot-reload asset error: {err}");
                hot_reload.last_error = Some(err);
                return;
            }
            let Some(loaded) = car_assets.try_get(new_design.model, &car_glbs, &images) else {
                return;
            };
            hot_reload.design = new_design;
            hot_reload.last_error = None;
            hot_reload.reload_count = hot_reload.reload_count.saturating_add(1);
            hot_reload.last_reload_time_secs = Some(time.elapsed_secs());

            let params = session
                .as_ref()
                .map_or_else(CarParams::default, |s| s.0.params.clone());
            let existing_players: Vec<Entity> = player_query.iter().collect();
            let existing_ghosts: Vec<Entity> = ghost_query.iter().collect();
            let headlights_on = atmosphere.is_none_or(|a| a.profile().car_headlights_enabled);
            respawn_cars_with_atmosphere(
                &mut commands,
                &mut meshes,
                &mut materials,
                &mut images,
                &params,
                &hot_reload.design,
                &loaded,
                &existing_players,
                &existing_ghosts,
                headlights_on,
            );
        }
        Err(err) => {
            eprintln!("[car-design] Hot-reload error ({}): {err}", path.display());
            hot_reload.last_error = Some(err);
        }
    }
}

/// Bundled asset resources used by [`handle_pending_car_switch_system`].
#[derive(bevy::ecs::system::SystemParam)]
pub struct CarSwitchAssets<'w> {
    asset_server: Res<'w, AssetServer>,
    car_assets: ResMut<'w, CarModelAssets>,
    car_glbs: Res<'w, Assets<CarGlbAsset>>,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
    images: ResMut<'w, Assets<Image>>,
}

/// Consumes [`crate::PendingCarSwitch`] by asynchronously loading the target car's GLB/PBR
/// assets, resetting the lap/session, respawning the player and ghost cars, persisting the
/// selection, and returning to gameplay.
pub fn handle_pending_car_switch_system(
    mut commands: Commands,
    mut pending: ResMut<crate::PendingCarSwitch>,
    mut pending_restart: Option<ResMut<crate::PendingRestart>>,
    persistence_enabled: Res<crate::TrackPersistenceEnabled>,
    mut assets: CarSwitchAssets,
    mut car_design: ResMut<CarDesignHotReload>,
    mut session: ResMut<crate::SimSessionResource>,
    active_atmosphere: Res<crate::atmosphere::ActiveAtmosphere>,
    pause_state: Res<State<crate::pause::PauseState>>,
    mut next_pause: ResMut<NextState<crate::pause::PauseState>>,
    players: Query<Entity, With<PlayerCarRoot>>,
    ghosts: Query<Entity, With<GhostCarRoot>>,
) {
    let Some(target_model) = pending.0 else {
        return;
    };
    assets
        .car_assets
        .start_loading(target_model, &assets.asset_server);
    if let Some(err) = assets.car_assets.failed_error(&assets.asset_server) {
        error!("[car-switch] Failed to load {target_model:?}: {err}");
        pending.0 = None;
        return;
    }
    let Some(loaded) = assets
        .car_assets
        .try_get(target_model, &assets.car_glbs, &assets.images)
    else {
        return;
    };
    pending.0 = None;
    car_design.design.model = target_model;
    if persistence_enabled.0 {
        crate::persistence::save_last_car(target_model);
    }
    session.0.best_ghost = if persistence_enabled.0 {
        crate::persistence::load_best_ghost(&session.0.track.id, target_model)
    } else {
        None
    };
    session.0.last_lap_time = None;
    session.0.restart();
    if let Some(ref mut pr) = pending_restart {
        pr.0 = true;
    }
    let existing_players: Vec<Entity> = players.iter().collect();
    let existing_ghosts: Vec<Entity> = ghosts.iter().collect();
    respawn_cars_with_atmosphere(
        &mut commands,
        &mut assets.meshes,
        &mut assets.materials,
        &mut assets.images,
        &session.0.params,
        &car_design.design,
        &loaded,
        &existing_players,
        &existing_ghosts,
        active_atmosphere.profile().car_headlights_enabled,
    );
    if *pause_state.get() == crate::pause::PauseState::Paused {
        next_pause.set(crate::pause::PauseState::Running);
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::design::CarModelId;
    use super::*;

    fn setup_hot_reload_world() -> World {
        let mut world = World::new();
        let mut meshes = Assets::<Mesh>::default();
        let mut glbs = Assets::<CarGlbAsset>::default();
        let mut images = Assets::<Image>::default();
        let mut car_assets = CarModelAssets::default();
        car_assets
            .ensure_loaded_sync(CarModelId::ElenaGt3Cup, &mut meshes, &mut glbs, &mut images)
            .expect("sync car assets");
        world.insert_resource(meshes);
        world.insert_resource(Assets::<StandardMaterial>::default());
        world.insert_resource(images);
        world.insert_resource(glbs);
        world.insert_resource(car_assets);
        world
    }

    #[test]
    fn hot_reload_respawns_player_car_cleanly() {
        let mut world = setup_hot_reload_world();

        let mut spawn_schedule = Schedule::default();
        spawn_schedule.add_systems(
            |mut commands: Commands,
             mut meshes: ResMut<Assets<Mesh>>,
             mut materials: ResMut<Assets<StandardMaterial>>,
             mut images: ResMut<Assets<Image>>,
             glbs: Res<Assets<CarGlbAsset>>,
             car_assets: Res<CarModelAssets>| {
                let d = CarDesign::default();
                let p = CarParams::default();
                let loaded = car_assets.try_get(d.model, &glbs, &images).expect("loaded");
                spawn_player_car_with_design(
                    &mut commands,
                    &mut meshes,
                    &mut materials,
                    &mut images,
                    &p,
                    &d,
                    &loaded,
                );
                spawn_ghost_car_with_design(
                    &mut commands,
                    &mut meshes,
                    &mut materials,
                    &mut images,
                    &p,
                    &d,
                    &loaded,
                );
            },
        );
        spawn_schedule.run(&mut world);

        assert_eq!(
            world
                .query_filtered::<Entity, With<PlayerCarRoot>>()
                .iter(&world)
                .count(),
            1
        );
        assert_eq!(
            world
                .query_filtered::<Entity, With<GhostCarRoot>>()
                .iter(&world)
                .count(),
            1
        );

        let mut respawn_schedule = Schedule::default();
        respawn_schedule.add_systems(
            |mut commands: Commands,
             mut meshes: ResMut<Assets<Mesh>>,
             mut materials: ResMut<Assets<StandardMaterial>>,
             mut images: ResMut<Assets<Image>>,
             glbs: Res<Assets<CarGlbAsset>>,
             car_assets: Res<CarModelAssets>,
             players: Query<Entity, With<PlayerCarRoot>>,
             ghosts: Query<Entity, With<GhostCarRoot>>| {
                let mut updated = CarDesign::default();
                updated.livery.racing_number = "7".to_string();
                let loaded = car_assets
                    .try_get(updated.model, &glbs, &images)
                    .expect("loaded");
                let p_ids: Vec<Entity> = players.iter().collect();
                let g_ids: Vec<Entity> = ghosts.iter().collect();
                respawn_cars_with_design(
                    &mut commands,
                    &mut meshes,
                    &mut materials,
                    &mut images,
                    &CarParams::default(),
                    &updated,
                    &loaded,
                    &p_ids,
                    &g_ids,
                );
            },
        );
        respawn_schedule.run(&mut world);

        assert_eq!(
            world
                .query_filtered::<Entity, With<PlayerCarRoot>>()
                .iter(&world)
                .count(),
            1
        );
        assert_eq!(
            world
                .query_filtered::<Entity, With<GhostCarRoot>>()
                .iter(&world)
                .count(),
            1
        );
    }

    #[test]
    fn spawn_player_car_skips_when_glb_missing_required_meshes() {
        let mut world = setup_hot_reload_world();
        let empty_glb = world
            .resource_mut::<Assets<CarGlbAsset>>()
            .add(CarGlbAsset {
                meshes: std::collections::HashMap::new(),
                anchors: std::collections::HashMap::new(),
            });
        let albedo = world.resource_mut::<Assets<Image>>().add(Image::default());
        let mr = albedo.clone();

        let mut sched = Schedule::default();
        sched.add_systems(
            move |mut commands: Commands,
                  mut meshes: ResMut<Assets<Mesh>>,
                  mut materials: ResMut<Assets<StandardMaterial>>,
                  mut images: ResMut<Assets<Image>>,
                  glbs: Res<Assets<CarGlbAsset>>| {
                let loaded = LoadedCarAssets {
                    glb: glbs.get(&empty_glb).expect("empty glb"),
                    albedo: albedo.clone(),
                    mr: mr.clone(),
                };
                spawn_player_car_with_design(
                    &mut commands,
                    &mut meshes,
                    &mut materials,
                    &mut images,
                    &CarParams::default(),
                    &CarDesign::default(),
                    &loaded,
                );
            },
        );
        sched.run(&mut world);
        assert_eq!(
            world
                .query_filtered::<Entity, With<PlayerCarRoot>>()
                .iter(&world)
                .count(),
            0
        );
    }
}
