//! Ring-buffered luminous cyan holographic ribbon trail behind the ghost car.

use bevy::prelude::*;
use sim::Track;

use super::ClearEffects;
use super::ring_mesh::{QuadRingBuffer, ribbon_quad_corners_sloped};

const MAX_GHOST_TRAIL_QUADS: usize = 240;

/// Ring-buffer pool for the luminous cyan holographic ghost ribbon trail.
#[derive(Resource)]
pub struct GhostTrailPool {
    ring: QuadRingBuffer,
    last_pos: Option<Vec2>,
    last_y: Option<f32>,
    last_right: Option<Vec2>,
}

impl GhostTrailPool {
    fn reset_anchor(&mut self) {
        self.last_pos = None;
        self.last_y = None;
        self.last_right = None;
    }

    fn set_anchor(&mut self, pos: Vec2, y: f32, right: Vec2) {
        self.last_pos = Some(pos);
        self.last_y = Some(y);
        self.last_right = Some(right);
    }
}

/// Spawns the ghost trail ring-buffer mesh and inserts [`GhostTrailPool`].
pub(super) fn spawn_ghost_trail(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.14, 0.90, 1.0, 0.30),
        emissive: LinearRgba::rgb(0.45, 3.8, 5.5),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    let ring = QuadRingBuffer::spawn(commands, meshes, mat, MAX_GHOST_TRAIL_QUADS, true);
    commands.insert_resource(GhostTrailPool {
        ring,
        last_pos: None,
        last_y: None,
        last_right: None,
    });
}

/// Updates the luminous cyan holographic ghost ribbon trail behind the ghost car.
pub fn update_ghost_trail(
    pose: Option<sim::GhostSample>,
    track: &Track,
    pool: &mut GhostTrailPool,
    meshes: &mut Assets<Mesh>,
) {
    let Some(sample) = pose else {
        pool.reset_anchor();
        return;
    };

    let (s, c) = sample.heading.sin_cos();
    let fwd = Vec2::new(c, -s);
    let right = Vec2::new(-fwd.y, fwd.x);
    let tail_pos = Vec2::new(sample.x, sample.z) - fwd * 1.9;
    let tail_y = sample.y + 0.06;

    if let (Some(prev_pos), Some(_prev_y)) = (pool.last_pos, pool.last_y) {
        let dist = (tail_pos - prev_pos).length();
        if dist > 8.0 {
            pool.set_anchor(tail_pos, tail_y, right);
        } else if dist >= 0.55 {
            let right0 = pool
                .last_right
                .filter(|r| r.dot(right) >= 0.3)
                .unwrap_or(right);
            for side_offset in [-0.66f32, 0.66f32] {
                let p0 = prev_pos + right0 * side_offset;
                let p1 = tail_pos + right * side_offset;
                let y0 = track.project_point(p0).elevation + 0.06;
                let y1 = track.project_point(p1).elevation + 0.06;
                let corners = ribbon_quad_corners_sloped(p0, y0, p1, y1, right0, right, 0.085);
                pool.ring.stamp(meshes, corners);
            }
            pool.set_anchor(tail_pos, tail_y, right);
        }
    } else {
        pool.set_anchor(tail_pos, tail_y, right);
    }
}

/// Observer clearing the ghost ribbon trail on [`ClearEffects`].
pub(super) fn on_clear_ghost_trail(
    _event: On<ClearEffects>,
    pool: Option<ResMut<GhostTrailPool>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Some(mut pool) = pool else {
        return;
    };
    pool.reset_anchor();
    pool.ring.clear(&mut meshes);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::ring_mesh::count_active_quads;

    fn setup_ghost_world() -> (World, Track) {
        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(Assets::<StandardMaterial>::default());
        world.add_observer(on_clear_ghost_trail);
        world.resource_scope(|world, mut meshes: Mut<Assets<Mesh>>| {
            world.resource_scope(|world, mut materials: Mut<Assets<StandardMaterial>>| {
                let mut commands = world.commands();
                spawn_ghost_trail(&mut commands, &mut meshes, &mut materials);
            });
        });
        world.flush();
        (world, Track::stuttgart_cup_ring())
    }

    fn sample_at(pos: Vec2, heading: f32) -> sim::GhostSample {
        sim::GhostSample {
            t: 0.0,
            s: 0.0,
            x: pos.x,
            y: 0.0,
            z: pos.y,
            heading,
            pitch: 0.0,
            roll: 0.0,
            road_pitch: 0.0,
            road_roll: 0.0,
            steer: 0.0,
            braking: false,
        }
    }

    #[test]
    fn ghost_trail_emits_dual_ribbons_resets_on_teleport_and_clears() {
        let (mut world, track) = setup_ghost_world();
        let start = track.samples[0].pos;
        let tangent = track.samples[0].tangent;
        let heading = (-tangent.y).atan2(tangent.x);

        world.resource_scope(|world, mut pool: Mut<GhostTrailPool>| {
            let mut meshes = world.resource_mut::<Assets<Mesh>>();
            update_ghost_trail(
                Some(sample_at(start, heading)),
                &track,
                &mut pool,
                &mut meshes,
            );
            update_ghost_trail(
                Some(sample_at(start + tangent * 1.2, heading)),
                &track,
                &mut pool,
                &mut meshes,
            );
        });

        let handle = world
            .resource::<GhostTrailPool>()
            .ring
            .mesh_handle()
            .clone();
        assert_eq!(count_active_quads(&world, &handle), 2);

        // Teleport > 8.0m should reset anchor without stamping extra quads.
        world.resource_scope(|world, mut pool: Mut<GhostTrailPool>| {
            let mut meshes = world.resource_mut::<Assets<Mesh>>();
            update_ghost_trail(
                Some(sample_at(start + tangent * 20.0, heading)),
                &track,
                &mut pool,
                &mut meshes,
            );
        });
        assert_eq!(count_active_quads(&world, &handle), 2);

        // None pose resets anchor.
        world.resource_scope(|world, mut pool: Mut<GhostTrailPool>| {
            let mut meshes = world.resource_mut::<Assets<Mesh>>();
            update_ghost_trail(None, &track, &mut pool, &mut meshes);
        });
        assert!(world.resource::<GhostTrailPool>().last_pos.is_none());

        world.trigger(ClearEffects);
        world.flush();
        assert_eq!(count_active_quads(&world, &handle), 0);
    }
}
