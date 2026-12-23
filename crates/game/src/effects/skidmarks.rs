//! Ring-buffered paved-surface tire skidmark quad pool and sync system.

use bevy::prelude::*;
use sim::{CarParams, CarState, Track};

use crate::{SimSessionResource, VisualSyncState};

use super::ClearEffects;
use super::ring_mesh::{QuadRingBuffer, skid_quad_corners_on_track};

const MAX_SKIDMARKS: usize = 360;

/// Ring-buffer pool for paved-surface tire skidmark quads.
#[derive(Resource)]
pub struct SkidmarkPool {
    ring: QuadRingBuffer,
    cooldown: f32,
}

/// Spawns the skidmark ring-buffer mesh and inserts [`SkidmarkPool`].
pub(super) fn spawn_skidmarks(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.04, 0.04, 0.05, 0.62),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.95,
        ..default()
    });
    let ring = QuadRingBuffer::spawn(commands, meshes, mat, MAX_SKIDMARKS, false);
    commands.insert_resource(SkidmarkPool {
        ring,
        cooldown: 0.0,
    });
}

/// Stamps asphalt skidmarks under slipping paved wheels.
pub fn update_skidmarks(
    dt: f32,
    car: &CarState,
    params: &CarParams,
    track: &Track,
    pool: &mut SkidmarkPool,
    meshes: &mut Assets<Mesh>,
) {
    if car.vel.length() < 3.0 {
        return;
    }

    pool.cooldown -= dt;
    if pool.cooldown > 0.0 || (car.rear_slip <= 0.55 && car.front_slip <= 0.62) {
        return;
    }
    pool.cooldown = 0.025;

    let wheel_indices = if car.rear_slip > 0.55 && car.front_slip > 0.62 {
        [0usize, 1, 2, 3].as_slice()
    } else if car.rear_slip > 0.55 {
        [2usize, 3].as_slice()
    } else {
        [0usize, 1].as_slice()
    };

    let move_angle = (-car.vel.y).atan2(car.vel.x);
    let wheels = car.wheel_positions(params);
    for &wi in wheel_indices {
        let wpos = wheels[wi];
        if !track.project_point(wpos).surface.is_paved() {
            continue;
        }
        let corners = skid_quad_corners_on_track(track, wpos, move_angle);
        pool.ring.stamp(meshes, corners);
    }
}

/// Bevy system synchronizing asphalt skidmarks from the interpolated display car.
pub fn sync_skidmarks_system(
    time: Res<Time>,
    session: Res<SimSessionResource>,
    visual: Res<VisualSyncState>,
    mut pool: ResMut<SkidmarkPool>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let car = visual.display_car.as_ref().unwrap_or(&session.0.car);
    update_skidmarks(
        time.delta_secs().min(0.05),
        car,
        &session.0.params,
        &session.0.track,
        &mut pool,
        &mut meshes,
    );
}

/// Observer clearing all asphalt skidmarks on [`ClearEffects`].
pub(super) fn on_clear_skidmarks(
    _event: On<ClearEffects>,
    pool: Option<ResMut<SkidmarkPool>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Some(mut pool) = pool else {
        return;
    };
    pool.cooldown = 0.0;
    pool.ring.clear(&mut meshes);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::ring_mesh::count_active_quads;
    use sim::SurfaceType;

    fn setup_skid_world() -> (World, Track) {
        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(Assets::<StandardMaterial>::default());
        world.add_observer(on_clear_skidmarks);
        world.resource_scope(|world, mut meshes: Mut<Assets<Mesh>>| {
            world.resource_scope(|world, mut materials: Mut<Assets<StandardMaterial>>| {
                let mut commands = world.commands();
                spawn_skidmarks(&mut commands, &mut meshes, &mut materials);
            });
        });
        world.flush();
        (world, Track::stuttgart_cup_ring())
    }

    fn find_grass_point(track: &Track) -> (Vec2, Vec2) {
        for s in &track.samples {
            for sign in [1.0f32, -1.0f32] {
                let pt = s.pos + s.normal * (sign * (s.half_width + track.curb_width + 3.0));
                if track.project_point(pt).surface == SurfaceType::Grass {
                    return (pt, s.tangent);
                }
            }
        }
        panic!("Expected to find grass point");
    }

    #[test]
    fn asphalt_skidmarks_not_stamped_off_track() {
        let (mut world, track) = setup_skid_world();
        let params = CarParams::default();
        let mut car = CarState::at_start(&track);

        let (grass_pt, tangent) = find_grass_point(&track);
        car.pos = grass_pt;
        car.heading = (-tangent.y).atan2(tangent.x);
        car.vel = tangent * 15.0;
        car.rear_slip = 1.5;
        car.front_slip = 1.5;

        world.resource_scope(|world, mut pool: Mut<SkidmarkPool>| {
            let mut meshes = world.resource_mut::<Assets<Mesh>>();
            update_skidmarks(1.0 / 60.0, &car, &params, &track, &mut pool, &mut meshes);
        });

        let handle = world.resource::<SkidmarkPool>().ring.mesh_handle().clone();
        assert_eq!(
            count_active_quads(&world, &handle),
            0,
            "Asphalt skidmarks should not be stamped when all wheels are off-track"
        );
    }

    #[test]
    fn asphalt_skidmarks_stamp_on_slip_and_clear_on_reset() {
        let (mut world, track) = setup_skid_world();
        let params = CarParams::default();
        let mut car = CarState::at_start(&track);
        car.vel = car.forward() * 20.0;
        car.rear_slip = 1.2;

        world.resource_scope(|world, mut pool: Mut<SkidmarkPool>| {
            let mut meshes = world.resource_mut::<Assets<Mesh>>();
            update_skidmarks(1.0 / 60.0, &car, &params, &track, &mut pool, &mut meshes);
        });

        let handle = world.resource::<SkidmarkPool>().ring.mesh_handle().clone();
        assert_eq!(count_active_quads(&world, &handle), 2);

        world.trigger(ClearEffects);
        world.flush();
        assert_eq!(count_active_quads(&world, &handle), 0);
    }
}
