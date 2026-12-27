//! Barrier-impact spark particle burst spawning and ballistic update system.

use bevy::{
    light::{NotShadowCaster, NotShadowReceiver},
    prelude::*,
};
use sim::{CarState, Track};

use crate::{SimSessionResource, VisualSyncState};

use super::ClearEffects;
use super::ring_mesh::next_rand_unit;

const MAX_IMPACT_SPARKS: usize = 36;

/// Individual barrier impact spark particle component.
#[derive(Component)]
pub struct ImpactSpark {
    pub age: f32,
    pub max_age: f32,
    pub velocity: Vec3,
}

/// Queued barrier impact spark burst to be spawned on the next visual frame.
#[derive(Clone, Copy, Debug)]
pub struct PendingSparkBurst {
    pub origin: Vec2,
    pub car_vel: Vec2,
    pub wall_dir: Vec2,
    pub speed_mps: f32,
}

/// Pre-allocated entity pool and burst queue for barrier impact sparks.
#[derive(Resource)]
pub struct SparkPool {
    entities: Vec<Entity>,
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
}

/// Spawns the pre-allocated impact spark entity pool and inserts [`SparkPool`].
pub(super) fn spawn_sparks(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let spark_mesh = meshes.add(Cuboid::new(0.62, 0.055, 0.055));
    let spark_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.90, 0.45),
        emissive: LinearRgba::rgb(32.0, 14.5, 3.0),
        ..default()
    });
    let mut entities = Vec::with_capacity(MAX_IMPACT_SPARKS);
    for _ in 0..MAX_IMPACT_SPARKS {
        let e = commands
            .spawn((
                crate::TrackSceneEntity,
                crate::perf::PerfCategory::Effects,
                ImpactSpark {
                    age: 1.0,
                    max_age: 0.4,
                    velocity: Vec3::ZERO,
                },
                Mesh3d(spark_mesh.clone()),
                MeshMaterial3d(spark_mat.clone()),
                Transform::default(),
                Visibility::Hidden,
                NotShadowCaster,
                NotShadowReceiver,
            ))
            .id();
        entities.push(e);
    }
    commands.insert_resource(SparkPool {
        entities,
        cursor: 0,
        rng_seed: 0x9E37_79B9,
        pending: None,
    });
}

fn animate_sparks(
    dt: f32,
    track: &Track,
    spark_query: &mut Query<(&mut Transform, &mut Visibility, &mut ImpactSpark)>,
) {
    for (mut tf, mut vis, mut spark) in spark_query.iter_mut() {
        if spark.age >= spark.max_age {
            continue;
        }
        spark.age += dt;
        let progress = (spark.age / spark.max_age).clamp(0.0, 1.0);
        if progress >= 1.0 {
            *vis = Visibility::Hidden;
            continue;
        }
        spark.velocity.y -= 18.0 * dt;
        tf.translation += spark.velocity * dt;
        let ground_y = track
            .project_point(Vec2::new(tf.translation.x, tf.translation.z))
            .elevation
            + 0.03;
        if tf.translation.y < ground_y {
            tf.translation.y = ground_y;
            spark.velocity.y = spark.velocity.y.abs() * 0.42;
            spark.velocity.x *= 0.85;
            spark.velocity.z *= 0.85;
        }
        let dir = spark.velocity.normalize_or_zero();
        if dir.length_squared() > 1e-4 {
            tf.rotation = Quat::from_rotation_arc(Vec3::X, dir);
        }
        let len_scale = (1.0 - progress * 0.65).max(0.2);
        tf.scale = Vec3::new(len_scale, 1.0 - progress * 0.5, 1.0 - progress * 0.5);
    }
}

fn spawn_pending_burst(
    burst: PendingSparkBurst,
    track: &Track,
    pool: &mut SparkPool,
    spark_query: &mut Query<(&mut Transform, &mut Visibility, &mut ImpactSpark)>,
) {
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
        let e = pool.entities[pool.cursor];
        pool.cursor = (pool.cursor + 1) % MAX_IMPACT_SPARKS;
        let r1 = next_rand_unit(&mut pool.rng_seed);
        let r2 = next_rand_unit(&mut pool.rng_seed);
        let r3 = next_rand_unit(&mut pool.rng_seed);
        if let Ok((mut tf, mut vis, mut spark)) = spark_query.get_mut(e) {
            let speed_fwd = burst.car_vel.length().max(6.0) * (0.35 + r1 * 0.55);
            let bounce_in = -wall_n * (2.5 + r2 * 6.5);
            let spray_xz = tangent_dir * speed_fwd + bounce_in;
            spark.age = 0.0;
            spark.max_age = 0.24 + r3 * 0.28;
            spark.velocity = Vec3::new(spray_xz.x, 2.2 + r2 * 5.8, spray_xz.y);
            let contact_y = track.project_point(contact).elevation;
            tf.translation = Vec3::new(contact.x, contact_y + 0.35 + r3 * 0.25, contact.y);
            tf.scale = Vec3::ONE;
            let dir = spark.velocity.normalize_or_zero();
            if dir.length_squared() > 1e-4 {
                tf.rotation = Quat::from_rotation_arc(Vec3::X, dir);
            }
            *vis = Visibility::Inherited;
        }
    }
}

/// Animates active impact sparks and emits any queued or fallback wall-impact burst.
pub fn update_sparks(
    dt: f32,
    car: &CarState,
    track: &Track,
    pool: &mut SparkPool,
    spark_query: &mut Query<(&mut Transform, &mut Visibility, &mut ImpactSpark)>,
) {
    animate_sparks(dt, track, spark_query);

    if pool.pending.is_none() && car.wall_impact > 1.0 {
        let proj = track.project_point(car.pos);
        let wall_dir = proj.normal * proj.lateral.signum();
        pool.queue_impact_sparks(car.pos, car.vel, wall_dir, car.wall_impact);
    }
    if let Some(burst) = pool.pending.take() {
        spawn_pending_burst(burst, track, pool, spark_query);
    }
}

/// Bevy system synchronizing barrier impact sparks.
pub fn sync_sparks_system(
    time: Res<Time>,
    session: Res<SimSessionResource>,
    visual: Res<VisualSyncState>,
    mut pool: ResMut<SparkPool>,
    mut spark_query: Query<(&mut Transform, &mut Visibility, &mut ImpactSpark)>,
) {
    let car = visual.display_car.as_ref().unwrap_or(&session.0.car);
    update_sparks(
        time.delta_secs().min(0.05),
        car,
        &session.0.track,
        &mut pool,
        &mut spark_query,
    );
}

/// Observer hiding all active impact sparks on [`ClearEffects`].
pub(super) fn on_clear_sparks(
    _event: On<ClearEffects>,
    pool: Option<ResMut<SparkPool>>,
    mut spark_query: Query<(&mut Visibility, &mut ImpactSpark)>,
) {
    let Some(mut pool) = pool else {
        return;
    };
    pool.cursor = 0;
    pool.pending = None;
    for &e in &pool.entities {
        if let Ok((mut v, mut s)) = spark_query.get_mut(e) {
            *v = Visibility::Hidden;
            s.age = s.max_age;
        }
    }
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
            Query<(&mut Transform, &mut Visibility, &mut ImpactSpark)>,
        )>::new(world);
        let (mut pool, mut spark_query) = state
            .get_mut(world)
            .expect("SystemState::get_mut should succeed");
        update_sparks(dt, car, track, &mut pool, &mut spark_query);
    }

    #[test]
    fn wall_impact_spawns_visible_sparks_and_clear_hides_them() {
        let (mut world, track) = setup_spark_world();
        let mut car = CarState::at_start(&track);
        car.vel = Vec2::new(22.0, 4.0);
        car.wall_impact = 9.5;

        step_sparks(&mut world, 1.0 / 60.0, &track, &car);

        let visible_sparks = world
            .query::<(&Visibility, &ImpactSpark)>()
            .iter(&world)
            .filter(|(vis, _)| **vis != Visibility::Hidden)
            .count();
        assert!(
            visible_sparks >= 8,
            "Expected >=8 visible sparks after wall impact, got {visible_sparks}"
        );

        world.trigger(ClearEffects);
        world.flush();

        let visible_after_clear = world
            .query::<(&Visibility, &ImpactSpark)>()
            .iter(&world)
            .filter(|(vis, _)| **vis != Visibility::Hidden)
            .count();
        assert_eq!(visible_after_clear, 0);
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

        let visible_after = world
            .query::<(&Visibility, &ImpactSpark)>()
            .iter(&world)
            .filter(|(vis, _)| **vis != Visibility::Hidden)
            .count();
        assert_eq!(visible_after, 0);
    }
}
