//! File-watcher resource and live car-respawn system for `car_design.json` hot-reload.

use std::path::PathBuf;
use std::time::SystemTime;

use bevy::prelude::*;
use sim::CarParams;

use super::super::design::{CarDesign, DEFAULT_CAR_DESIGN_PATH};
#[cfg(any(not(target_arch = "wasm32"), test))]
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
        headlights_on,
    );
    spawn_ghost_car_with_design(commands, meshes, materials, images, params, design);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hot_reload_respawns_player_car_cleanly() {
        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(Assets::<StandardMaterial>::default());
        world.insert_resource(Assets::<Image>::default());

        let mut spawn_schedule = Schedule::default();
        spawn_schedule.add_systems(
            |mut commands: Commands,
             mut meshes: ResMut<Assets<Mesh>>,
             mut materials: ResMut<Assets<StandardMaterial>>,
             mut images: ResMut<Assets<Image>>| {
                let d = CarDesign::default();
                let p = CarParams::default();
                spawn_player_car_with_design(
                    &mut commands,
                    &mut meshes,
                    &mut materials,
                    &mut images,
                    &p,
                    &d,
                );
                spawn_ghost_car_with_design(
                    &mut commands,
                    &mut meshes,
                    &mut materials,
                    &mut images,
                    &p,
                    &d,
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
             players: Query<Entity, With<PlayerCarRoot>>,
             ghosts: Query<Entity, With<GhostCarRoot>>| {
                let mut updated = CarDesign::default();
                updated.livery.racing_number = "7".to_string();
                let p_ids: Vec<Entity> = players.iter().collect();
                let g_ids: Vec<Entity> = ghosts.iter().collect();
                respawn_cars_with_design(
                    &mut commands,
                    &mut meshes,
                    &mut materials,
                    &mut images,
                    &CarParams::default(),
                    &updated,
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
}
