//! Batched dynamic-mesh barrier-impact spark burst spawning and ballistic update system.

use bevy::prelude::*;
use sim::{CarState, Track};

use crate::{SimSessionResource, VisualSyncState};

use super::ClearEffects;
use super::ring_mesh::{BatchBuffers, DynamicBatchMesh, next_rand_unit};

const MAX_IMPACT_SPARKS: usize = 36;
const SPARK_HX: f32 = 0.31;
const SPARK_HY: f32 = 0.0275;
const SPARK_HZ: f32 = 0.0275;

/// Six outward-facing CCW faces of a unit-scaled spark cuboid (`0.62 x 0.055 x 0.055`).
const SPARK_FACES: [([f32; 3], [[f32; 3]; 4]); 6] = [
    (
        [1.0, 0.0, 0.0],
        [
            [SPARK_HX, -SPARK_HY, SPARK_HZ],
            [SPARK_HX, -SPARK_HY, -SPARK_HZ],
            [SPARK_HX, SPARK_HY, -SPARK_HZ],
            [SPARK_HX, SPARK_HY, SPARK_HZ],
        ],
    ),
    (
        [-1.0, 0.0, 0.0],
        [
            [-SPARK_HX, -SPARK_HY, -SPARK_HZ],
            [-SPARK_HX, -SPARK_HY, SPARK_HZ],
            [-SPARK_HX, SPARK_HY, SPARK_HZ],
            [-SPARK_HX, SPARK_HY, -SPARK_HZ],
        ],
    ),
    (
        [0.0, 1.0, 0.0],
        [
            [-SPARK_HX, SPARK_HY, SPARK_HZ],
            [SPARK_HX, SPARK_HY, SPARK_HZ],
            [SPARK_HX, SPARK_HY, -SPARK_HZ],
            [-SPARK_HX, SPARK_HY, -SPARK_HZ],
        ],
    ),
    (
        [0.0, -1.0, 0.0],
        [
            [-SPARK_HX, -SPARK_HY, -SPARK_HZ],
            [SPARK_HX, -SPARK_HY, -SPARK_HZ],
            [SPARK_HX, -SPARK_HY, SPARK_HZ],
            [-SPARK_HX, -SPARK_HY, SPARK_HZ],
        ],
    ),
    (
        [0.0, 0.0, 1.0],
        [
            [-SPARK_HX, -SPARK_HY, SPARK_HZ],
            [SPARK_HX, -SPARK_HY, SPARK_HZ],
            [SPARK_HX, SPARK_HY, SPARK_HZ],
            [-SPARK_HX, SPARK_HY, SPARK_HZ],
        ],
    ),
    (
        [0.0, 0.0, -1.0],
        [
            [SPARK_HX, -SPARK_HY, -SPARK_HZ],
            [-SPARK_HX, -SPARK_HY, -SPARK_HZ],
            [-SPARK_HX, SPARK_HY, -SPARK_HZ],
            [SPARK_HX, SPARK_HY, -SPARK_HZ],
        ],
    ),
];

/// Individual barrier impact spark particle state stored inside [`SparkPool`].
#[derive(Clone, Copy, Debug)]
pub struct ImpactSpark {
    pub age: f32,
    pub max_age: f32,
    pub velocity: Vec3,
    pub pos: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

/// Queued barrier impact spark burst to be spawned on the next visual frame.
#[derive(Clone, Copy, Debug)]
pub struct PendingSparkBurst {
    pub origin: Vec2,
    pub car_vel: Vec2,
    pub wall_dir: Vec2,
    pub speed_mps: f32,
}

/// CPU-simulated impact sparks rendered via a single dynamic [`Mesh3d`] batch entity.
#[derive(Resource)]
pub struct SparkPool {
    sparks: Vec<ImpactSpark>,
    batch: DynamicBatchMesh,
    cursor: usize,
    rng_seed: u32,
    pending: Option<PendingSparkBurst>,
}

impl SparkPool {
    /// Queues a barrier impact spark burst to be spawned on the next visual frame.
    pub fn queue_impact_sparks(
        &mut self,
        origin: Vec2,
        car_vel: Vec2,
        wall_dir: Vec2,
        speed_mps: f32,
    ) {
        if speed_mps <= 1.0 {
            return;
        }
        let replace = self.pending.is_none_or(|prev| speed_mps > prev.speed_mps);
        if replace {
            self.pending = Some(PendingSparkBurst {
                origin,
                car_vel,
                wall_dir,
                speed_mps,
            });
        }
    }

    /// Returns the number of currently active (visible) sparks.
    pub fn active_count(&self) -> usize {
        self.sparks.iter().filter(|s| s.age < s.max_age).count()
    }
}

fn push_spark_geometry(bufs: &mut BatchBuffers, spark: &ImpactSpark) {
    let scale = spark.scale;
    let rot = spark.rotation;
    let pos = spark.pos;
    for &(normal, corners) in &SPARK_FACES {
        let base = bufs.positions.len() as u32;
        let world_n = (rot * Vec3::from_array(normal)).to_array();
        for corner in corners {
            let scaled = Vec3::from_array(corner) * scale;
            bufs.positions.push((pos + rot * scaled).to_array());
            bufs.normals.push(world_n);
        }
        bufs.indices
            .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

/// Spawns the single batched impact spark mesh entity and inserts [`SparkPool`].
pub(super) fn spawn_sparks(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let spark_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.90, 0.45),
        emissive: LinearRgba::rgb(32.0, 14.5, 3.0),
        ..default()
    });
    let batch = DynamicBatchMesh::spawn(commands, meshes, spark_mat, false, false);
    let sparks = vec![
        ImpactSpark {
            age: 1.0,
            max_age: 0.4,
            velocity: Vec3::ZERO,
            pos: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        };
        MAX_IMPACT_SPARKS
    ];
    commands.insert_resource(SparkPool {
        sparks,
        batch,
        cursor: 0,
        rng_seed: 0x9E37_79B9,
        pending: None,
    });
}

fn animate_sparks(dt: f32, track: &Track, sparks: &mut [ImpactSpark]) -> bool {
    let mut dirty = false;
    for spark in sparks.iter_mut() {
        if spark.age >= spark.max_age {
            continue;
        }
        dirty = true;
        spark.age += dt;
        let progress = (spark.age / spark.max_age).clamp(0.0, 1.0);
        if progress >= 1.0 {
            continue;
        }
        spark.velocity.y -= 18.0 * dt;
        spark.pos += spark.velocity * dt;
        let ground_y = track
            .project_point(Vec2::new(spark.pos.x, spark.pos.z))
            .elevation
            + 0.03;
        if spark.pos.y < ground_y {
            spark.pos.y = ground_y;
            spark.velocity.y = spark.velocity.y.abs() * 0.42;
            spark.velocity.x *= 0.85;
            spark.velocity.z *= 0.85;
        }
        let dir = spark.velocity.normalize_or_zero();
        if dir.length_squared() > 1e-4 {
            spark.rotation = Quat::from_rotation_arc(Vec3::X, dir);
        }
        let len_scale = (1.0 - progress * 0.65).max(0.2);
        let thick_scale = 1.0 - progress * 0.5;
        spark.scale = Vec3::new(len_scale, thick_scale, thick_scale);
    }
    dirty
}

fn spawn_pending_burst(burst: PendingSparkBurst, track: &Track, pool: &mut SparkPool) {
    let strength = ((burst.speed_mps - 1.0) / 14.0).clamp(0.15, 1.0);
    let count = (8.0 + strength * 10.0).round() as usize;
    let wall_n = burst.wall_dir.normalize_or_zero();
    let tangent = Vec2::new(-wall_n.y, wall_n.x);
    let tangent_dir = if burst.car_vel.dot(tangent) >= 0.0 {
        tangent
    } else {
        -tangent
    };
    let contact = burst.origin + wall_n * 0.95;

    for _ in 0..count {
        let idx = pool.cursor;
        pool.cursor = (pool.cursor + 1) % MAX_IMPACT_SPARKS;
        let r1 = next_rand_unit(&mut pool.rng_seed);
        let r2 = next_rand_unit(&mut pool.rng_seed);
        let r3 = next_rand_unit(&mut pool.rng_seed);
        let speed_fwd = burst.car_vel.length().max(6.0) * (0.35 + r1 * 0.55);
        let bounce_in = -wall_n * (2.5 + r2 * 6.5);
        let spray_xz = tangent_dir * speed_fwd + bounce_in;
        let velocity = Vec3::new(spray_xz.x, 2.2 + r2 * 5.8, spray_xz.y);
        let contact_y = track.project_point(contact).elevation;
        let dir = velocity.normalize_or_zero();
        let rotation = if dir.length_squared() > 1e-4 {
            Quat::from_rotation_arc(Vec3::X, dir)
        } else {
            Quat::IDENTITY
        };
        pool.sparks[idx] = ImpactSpark {
            age: 0.0,
            max_age: 0.24 + r3 * 0.28,
            velocity,
            pos: Vec3::new(contact.x, contact_y + 0.35 + r3 * 0.25, contact.y),
            rotation,
            scale: Vec3::ONE,
        };
    }
}

/// Animates active impact sparks, emits any queued or fallback burst, and rebuilds the mesh batch.
pub fn update_sparks(
    dt: f32,
    car: &CarState,
    track: &Track,
    pool: &mut SparkPool,
    meshes: &mut Assets<Mesh>,
    vis_query: &mut Query<&mut Visibility>,
) {
    let mut dirty = animate_sparks(dt, track, &mut pool.sparks);

    if pool.pending.is_none() && car.wall_impact > 1.0 {
        let proj = track.project_point(car.pos);
        let wall_dir = proj.normal * proj.lateral.signum();
        pool.queue_impact_sparks(car.pos, car.vel, wall_dir, car.wall_impact);
    }
    if let Some(burst) = pool.pending.take() {
        spawn_pending_burst(burst, track, pool);
        dirty = true;
    }

    if !dirty {
        return;
    }
    let sparks = &pool.sparks;
    pool.batch.rebuild(meshes, vis_query, |bufs| {
        for spark in sparks {
            if spark.age < spark.max_age {
                push_spark_geometry(bufs, spark);
            }
        }
    });
}

/// Bevy system synchronizing barrier impact sparks.
pub fn sync_sparks_system(
    time: Res<Time>,
    session: Res<SimSessionResource>,
    visual: Res<VisualSyncState>,
    mut pool: ResMut<SparkPool>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut vis_query: Query<&mut Visibility>,
) {
    let car = visual.display_car.as_ref().unwrap_or(&session.0.car);
    update_sparks(
        time.delta_secs().min(0.05),
        car,
        &session.0.track,
        &mut pool,
        &mut meshes,
        &mut vis_query,
    );
}

/// Observer hiding all active impact sparks on [`ClearEffects`].
pub(super) fn on_clear_sparks(
    _event: On<ClearEffects>,
    pool: Option<ResMut<SparkPool>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut vis_query: Query<&mut Visibility>,
) {
    let Some(mut pool) = pool else {
        return;
    };
    pool.cursor = 0;
    pool.pending = None;
    for spark in &mut pool.sparks {
        spark.age = spark.max_age;
    }
    pool.batch.clear(&mut meshes, &mut vis_query);
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::SystemState;

    fn setup_spark_world() -> (World, Track) {
        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(Assets::<StandardMaterial>::default());
        world.add_observer(on_clear_sparks);
        world.resource_scope(|world, mut meshes: Mut<Assets<Mesh>>| {
            world.resource_scope(|world, mut materials: Mut<Assets<StandardMaterial>>| {
                let mut commands = world.commands();
                spawn_sparks(&mut commands, &mut meshes, &mut materials);
            });
        });
        world.flush();
        (world, Track::stuttgart_cup_ring())
    }

    fn step_sparks(world: &mut World, dt: f32, track: &Track, car: &CarState) {
        let mut state = SystemState::<(
            ResMut<SparkPool>,
            ResMut<Assets<Mesh>>,
            Query<&mut Visibility>,
        )>::new(world);
        let (mut pool, mut meshes, mut vis_query) = state
            .get_mut(world)
            .expect("SystemState::get_mut should succeed");
        update_sparks(dt, car, track, &mut pool, &mut meshes, &mut vis_query);
    }

    #[test]
    fn spark_cuboid_faces_wind_outward() {
        for &(normal, corners) in &SPARK_FACES {
            let n = Vec3::from_array(normal);
            let v0 = Vec3::from_array(corners[0]);
            let v1 = Vec3::from_array(corners[1]);
            let v2 = Vec3::from_array(corners[2]);
            let v3 = Vec3::from_array(corners[3]);
            assert!((v1 - v0).cross(v2 - v0).dot(n) > 0.0);
            assert!((v2 - v0).cross(v3 - v0).dot(n) > 0.0);
        }
    }

    #[test]
    fn wall_impact_spawns_visible_sparks_and_clear_hides_them() {
        let (mut world, track) = setup_spark_world();
        assert_eq!(
            world.query::<&Mesh3d>().iter(&world).count(),
            1,
            "expected sparks to use 1 batched Mesh3d entity"
        );

        let mut car = CarState::at_start(&track);
        car.vel = Vec2::new(22.0, 4.0);
        car.wall_impact = 9.5;

        step_sparks(&mut world, 1.0 / 60.0, &track, &car);

        let pool = world.resource::<SparkPool>();
        assert!(
            pool.active_count() >= 8,
            "Expected >=8 visible sparks after wall impact, got {}",
            pool.active_count()
        );
        assert!(pool.batch.has_geometry());

        world.trigger(ClearEffects);
        world.flush();

        let pool = world.resource::<SparkPool>();
        assert_eq!(pool.active_count(), 0);
        assert!(!pool.batch.has_geometry());
    }

    #[test]
    fn queue_impact_sparks_keeps_strongest_and_ignores_weak() {
        let (mut world, _track) = setup_spark_world();
        let mut pool = world.resource_mut::<SparkPool>();
        pool.queue_impact_sparks(Vec2::ZERO, Vec2::X * 5.0, Vec2::Y, 0.8);
        assert!(pool.pending.is_none());

        pool.queue_impact_sparks(Vec2::ZERO, Vec2::X * 10.0, Vec2::Y, 4.0);
        pool.queue_impact_sparks(Vec2::ONE, Vec2::X * 20.0, Vec2::Y, 9.0);
        pool.queue_impact_sparks(Vec2::NEG_ONE, Vec2::X * 8.0, Vec2::Y, 3.0);
        let pending = pool.pending.expect("pending burst");
        assert!((pending.speed_mps - 9.0).abs() < 1e-5);
    }

    #[test]
    fn sparks_bounce_on_ground_and_expire() {
        let (mut world, track) = setup_spark_world();
        let mut car = CarState::at_start(&track);
        car.vel = Vec2::new(15.0, 2.0);
        car.wall_impact = 6.0;

        step_sparks(&mut world, 1.0 / 60.0, &track, &car);
        car.wall_impact = 0.0;

        // Advance past max_age (<= 0.52s) so all sparks bounce/expire cleanly.
        for _ in 0..45 {
            step_sparks(&mut world, 1.0 / 30.0, &track, &car);
        }

        let pool = world.resource::<SparkPool>();
        assert_eq!(pool.active_count(), 0);
        assert!(!pool.batch.has_geometry());
    }
}
