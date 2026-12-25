//! Stadium grandstand placement, spawning, and crowd animation module.

mod animation;
mod architecture;
mod arena;
mod banner;
mod coastal;
mod crowd;
mod materials;
mod placement;

use bevy::prelude::*;
use sim::Track;

use architecture::{
    ArchitectureBatches, StandMetrics, append_stand_architecture, spawn_main_stand_light,
    spawn_static_batches,
};
use crowd::{CrowdPrototypes, spawn_stand_crowd, spawn_stand_flags, spawn_stand_flashes};
use materials::{GrandstandMaterials, GrandstandPalette};

pub use animation::{
    CameraFlash, CrowdWaveGroup, GrandstandAnimState, GrandstandFlag, sync_grandstands_system,
};
pub use placement::{
    GrandstandPlacement, GrandstandPlacements, GrandstandStyle, compute_grandstand_placements,
    crowd_proximity_at, crowd_proximity_in, finish_approach_hype,
    is_inside_any_grandstand_footprint, is_inside_any_grandstand_footprint_in,
};

/// Spawns all modern European GT grandstands, animated crowds, flags, flashes, and jumbotrons.
pub fn spawn_grandstands(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    track: &Track,
) {
    let placements = compute_grandstand_placements(track);
    commands.insert_resource(GrandstandPlacements(placements.clone()));
    if placements.is_empty() {
        return;
    }

    let mats = GrandstandMaterials::create(
        materials,
        images,
        track.banner_text(),
        GrandstandPalette::from_style(placements[0].style),
    );
    commands.insert_resource(GrandstandAnimState {
        screen_mat: mats.screen.clone(),
    });

    let unit_box = Mesh::from(Cuboid::new(1.0, 1.0, 1.0));
    let protos = CrowdPrototypes::create(meshes);
    let mut batches = ArchitectureBatches::default();

    for (stand_idx, p) in placements.iter().enumerate() {
        let base_y = track.terrain_height_at(p.pos);
        let base_tf = Transform::from_xyz(p.pos.x, base_y, p.pos.y)
            .with_rotation(Quat::from_rotation_y(p.yaw));
        let metrics = StandMetrics::from_placement(p);

        if let Some(light_world) =
            append_stand_architecture(&mut batches, &unit_box, p, base_tf, &metrics)
        {
            spawn_main_stand_light(commands, light_world);
            if p.style == GrandstandStyle::StuttgartArena {
                arena::spawn_arena_concourse_lights(commands, base_tf, p, &metrics);
            }
        }

        spawn_stand_crowd(
            commands, meshes, &mats, stand_idx, p, base_tf, &metrics, &protos,
        );
        spawn_stand_flags(
            commands,
            &mut batches,
            &mats,
            stand_idx,
            p,
            base_tf,
            &metrics,
            &protos,
        );
        spawn_stand_flashes(commands, &mats, stand_idx, p, base_tf, &metrics, &protos);
    }

    spawn_static_batches(commands, meshes, batches, &mats);
}

#[inline]
pub(crate) fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_u32_is_deterministic_and_mixes_inputs() {
        assert_eq!(hash_u32(12345), hash_u32(12345));
        assert_ne!(hash_u32(0), hash_u32(1));
    }
}
