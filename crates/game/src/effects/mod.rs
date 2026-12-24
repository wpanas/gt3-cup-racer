//! Visual effects module exports and `ClearEffects` reset event.

mod ghost_trail;
mod particles;
mod rain;
mod ring_mesh;
mod skidmarks;
mod sparks;
mod terrain_tracks;

use bevy::prelude::*;

pub use ghost_trail::{GhostTrailPool, update_ghost_trail};
pub use particles::{ParticleKind, ParticlePool, SmokePuff, sync_particles_system};
pub use rain::{RainPool, sync_rain_system};
pub use skidmarks::{SkidmarkPool, sync_skidmarks_system};
pub use sparks::{ImpactSpark, PendingSparkBurst, SparkPool, sync_sparks_system};
pub use terrain_tracks::{TerrainTrackPool, sync_terrain_tracks_system};

/// Bevy observer event triggered when a lap or run resets (`'R'`).
#[derive(Event, Clone, Copy, Debug)]
pub struct ClearEffects;

/// Registers the [`ClearEffects`] observers for all visual effect pools.
pub struct EffectsPlugin;

impl Plugin for EffectsPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(skidmarks::on_clear_skidmarks)
            .add_observer(terrain_tracks::on_clear_terrain_tracks)
            .add_observer(particles::on_clear_particles)
            .add_observer(rain::on_clear_rain)
            .add_observer(sparks::on_clear_sparks)
            .add_observer(ghost_trail::on_clear_ghost_trail);
    }
}

/// Startup system spawning all effect meshes, entity pools, and resources.
pub fn setup_effects_pool(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    spawn_effects_pool(&mut commands, &mut meshes, &mut materials, &mut images);
}

/// Spawns all effect meshes, entity pools, and resources for staged or immediate world setup.
pub fn spawn_effects_pool(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
) {
    skidmarks::spawn_skidmarks(commands, meshes, materials);
    terrain_tracks::spawn_terrain_tracks(commands, meshes, materials);
    particles::spawn_particles(commands, meshes, materials, images);
    rain::spawn_rain(commands, meshes, materials);
    sparks::spawn_sparks(commands, meshes, materials);
    ghost_trail::spawn_ghost_trail(commands, meshes, materials);
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::{CarParams, CarState, Track};

    #[test]
    fn effects_plugin_clear_effects_resets_all_pools() {
        let mut app = App::new();
        app.add_plugins(EffectsPlugin)
            .insert_resource(Assets::<Mesh>::default())
            .insert_resource(Assets::<StandardMaterial>::default())
            .insert_resource(Assets::<Image>::default())
            .add_systems(Startup, setup_effects_pool);
        app.update();

        let track = Track::stuttgart_cup_ring();
        let params = CarParams::default();
        let mut car = CarState::at_start(&track);
        car.vel = car.forward() * 25.0;
        car.rear_slip = 1.4;
        car.wall_impact = 8.0;

        let world = app.world_mut();
        world.resource_scope(|world, mut skid_pool: Mut<SkidmarkPool>| {
            let mut meshes = world.resource_mut::<Assets<Mesh>>();
            skidmarks::update_skidmarks(
                1.0 / 60.0,
                &car,
                &params,
                &track,
                &mut skid_pool,
                &mut meshes,
            );
        });

        world.trigger(ClearEffects);
        world.flush();

        let visible_sparks = world
            .query::<(&Visibility, &ImpactSpark)>()
            .iter(world)
            .filter(|(vis, _)| **vis != Visibility::Hidden)
            .count();
        assert_eq!(visible_sparks, 0);

        let visible_puffs = world
            .query::<(&Visibility, &SmokePuff)>()
            .iter(world)
            .filter(|(vis, _)| **vis != Visibility::Hidden)
            .count();
        assert_eq!(visible_puffs, 0);
    }
}
