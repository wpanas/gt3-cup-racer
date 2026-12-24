//! 3D falling rain streak particle pool and car-following volume wrapping system.

use bevy::{
    asset::RenderAssetUsages,
    light::{NotShadowCaster, NotShadowReceiver},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use sim::{AtmospherePreset, CarState};

use crate::{
    SimSessionResource, VisualSyncState,
    atmosphere::{ActiveAtmosphere, AtmosphereProfile},
};

use super::ClearEffects;
use super::ring_mesh::next_rand_unit;

const MAX_RAIN_STREAKS: usize = 180;
const VOLUME_XZ: f32 = 55.0;
const HALF_VOLUME_XZ: f32 = VOLUME_XZ * 0.5;
const VOLUME_HEIGHT: f32 = 22.0;

/// Individual 3D falling raindrop streak component.
#[derive(Component)]
pub struct RainStreak {
    pub offset: Vec3,
    pub fall_speed: f32,
    pub length_scale: f32,
    pub wind_jitter: Vec2,
}

/// Pre-allocated entity pool for 3D falling rain streaks.
#[derive(Resource)]
pub struct RainPool {
    entities: Vec<Entity>,
    active: bool,
}

/// Builds two crossed narrow vertical planes so streaks read clearly from chase and overview cameras.
fn build_rain_streak_mesh() -> Mesh {
    let hw = 0.018;
    let hh = 0.5;
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![
            [-hw, -hh, 0.0],
            [hw, -hh, 0.0],
            [-hw, hh, 0.0],
            [hw, hh, 0.0],
            [0.0, -hh, -hw],
            [0.0, -hh, hw],
            [0.0, hh, -hw],
            [0.0, hh, hw],
        ],
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_NORMAL,
        vec![
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
        ],
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_UV_0,
        vec![
            [0.0, 0.0],
            [1.0, 0.0],
            [0.0, 1.0],
            [1.0, 1.0],
            [0.0, 0.0],
            [1.0, 0.0],
            [0.0, 1.0],
            [1.0, 1.0],
        ],
    )
    .with_inserted_indices(Indices::U32(vec![0, 2, 1, 1, 2, 3, 4, 6, 5, 5, 6, 7]))
}

/// Spawns the pre-allocated rain streak entity pool and inserts [`RainPool`].
pub(crate) fn spawn_rain(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let rain_mesh = meshes.add(build_rain_streak_mesh());
    let rain_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.68, 0.80, 0.98, 0.26),
        emissive: LinearRgba::rgb(0.22, 0.34, 0.62),
        alpha_mode: AlphaMode::Blend,
        double_sided: true,
        cull_mode: None,
        unlit: true,
        ..default()
    });

    let mut seed = 0x517C_C1B7u32;
    let mut entities = Vec::with_capacity(MAX_RAIN_STREAKS);
    for _ in 0..MAX_RAIN_STREAKS {
        let ox = (next_rand_unit(&mut seed) - 0.5) * VOLUME_XZ;
        let oy = next_rand_unit(&mut seed) * VOLUME_HEIGHT;
        let oz = (next_rand_unit(&mut seed) - 0.5) * VOLUME_XZ;
        let fall_speed = 17.0 + next_rand_unit(&mut seed) * 7.0;
        let length_scale = 0.85 + next_rand_unit(&mut seed) * 0.55;
        let wind_x = (next_rand_unit(&mut seed) - 0.5) * 0.08;
        let wind_z = (next_rand_unit(&mut seed) - 0.5) * 0.08;
        let e = commands
            .spawn((
                crate::TrackSceneEntity,
                RainStreak {
                    offset: Vec3::new(ox, oy, oz),
                    fall_speed,
                    length_scale,
                    wind_jitter: Vec2::new(wind_x, wind_z),
                },
                Mesh3d(rain_mesh.clone()),
                MeshMaterial3d(rain_mat.clone()),
                Transform::default(),
                Visibility::Hidden,
                NotShadowCaster,
                NotShadowReceiver,
            ))
            .id();
        entities.push(e);
    }

    commands.insert_resource(RainPool {
        entities,
        active: false,
    });
}

/// Updates rain streak positions and visibility for the current frame.
pub fn update_rain(
    dt: f32,
    car: &CarState,
    rain_intensity: f32,
    pool: &mut RainPool,
    streak_query: &mut Query<(&mut Transform, &mut Visibility, &mut RainStreak)>,
) {
    if rain_intensity <= 0.0 {
        if pool.active {
            for &e in &pool.entities {
                if let Ok((_, mut vis, _)) = streak_query.get_mut(e) {
                    *vis = Visibility::Hidden;
                }
            }
            pool.active = false;
        }
        return;
    }

    pool.active = true;
    let fwd = car.forward();
    let center_x = car.pos.x + fwd.x * 8.0;
    let center_y = car.elevation;
    let center_z = car.pos.y + fwd.y * 8.0;

    let tilt_dir = Vec3::new(-car.vel.x * 0.012, -1.0, -car.vel.y * 0.012);

    for &e in &pool.entities {
        let Ok((mut tf, mut vis, mut streak)) = streak_query.get_mut(e) else {
            continue;
        };
        streak.offset.y -= streak.fall_speed * rain_intensity * dt;
        streak.offset.x += streak.wind_jitter.x * 12.0 * dt;
        streak.offset.z += streak.wind_jitter.y * 12.0 * dt;
        while streak.offset.y < 0.0 {
            streak.offset.y += VOLUME_HEIGHT;
        }

        let rel_x =
            (streak.offset.x - center_x + HALF_VOLUME_XZ).rem_euclid(VOLUME_XZ) - HALF_VOLUME_XZ;
        let rel_z =
            (streak.offset.z - center_z + HALF_VOLUME_XZ).rem_euclid(VOLUME_XZ) - HALF_VOLUME_XZ;

        tf.translation = Vec3::new(
            center_x + rel_x,
            center_y + streak.offset.y,
            center_z + rel_z,
        );
        let dir =
            (tilt_dir + Vec3::new(streak.wind_jitter.x, 0.0, streak.wind_jitter.y)).normalize();
        tf.rotation = Quat::from_rotation_arc(Vec3::Y, -dir);
        tf.scale = Vec3::new(1.0, streak.length_scale, 1.0);
        *vis = Visibility::Inherited;
    }
}

/// Bevy system synchronizing 3D falling rain streaks with the active atmosphere preset.
pub fn sync_rain_system(
    time: Res<Time>,
    session: Res<SimSessionResource>,
    visual: Res<VisualSyncState>,
    atmosphere: Option<Res<ActiveAtmosphere>>,
    mut pool: ResMut<RainPool>,
    mut streak_query: Query<(&mut Transform, &mut Visibility, &mut RainStreak)>,
) {
    let preset = atmosphere.map_or(AtmospherePreset::NightRain, |a| a.0);
    let rain_intensity = AtmosphereProfile::for_preset(preset).rain_intensity;
    let car = visual.display_car.as_ref().unwrap_or(&session.0.car);
    update_rain(
        time.delta_secs().min(0.05),
        car,
        rain_intensity,
        &mut pool,
        &mut streak_query,
    );
}

/// Observer hiding all rain streaks on [`ClearEffects`].
pub(crate) fn on_clear_rain(
    _event: On<ClearEffects>,
    pool: Option<ResMut<RainPool>>,
    mut streak_query: Query<&mut Visibility, With<RainStreak>>,
) {
    let Some(mut pool) = pool else {
        return;
    };
    pool.active = false;
    for &e in &pool.entities {
        if let Ok(mut vis) = streak_query.get_mut(e) {
            *vis = Visibility::Hidden;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::SystemState;
    use sim::Track;

    fn setup_rain_world() -> (World, Track) {
        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(Assets::<StandardMaterial>::default());
        world.add_observer(on_clear_rain);
        world.resource_scope(|world, mut meshes: Mut<Assets<Mesh>>| {
            world.resource_scope(|world, mut materials: Mut<Assets<StandardMaterial>>| {
                let mut commands = world.commands();
                spawn_rain(&mut commands, &mut meshes, &mut materials);
            });
        });
        world.flush();
        (world, Track::stuttgart_cup_ring())
    }

    fn step_rain(world: &mut World, dt: f32, car: &CarState, rain_intensity: f32) {
        let mut state = SystemState::<(
            ResMut<RainPool>,
            Query<(&mut Transform, &mut Visibility, &mut RainStreak)>,
        )>::new(world);
        let (mut pool, mut streak_query) = state
            .get_mut(world)
            .expect("SystemState::get_mut should succeed");
        update_rain(dt, car, rain_intensity, &mut pool, &mut streak_query);
    }

    #[test]
    fn night_rain_activates_and_wraps_streaks_and_golden_morning_hides_them() {
        let (mut world, track) = setup_rain_world();
        let mut car = CarState::at_start(&track);
        car.vel = car.forward() * 35.0;

        let night = AtmosphereProfile::for_preset(AtmospherePreset::NightRain);
        step_rain(&mut world, 0.5, &car, night.rain_intensity);

        let visible_night = world
            .query::<(&Visibility, &RainStreak)>()
            .iter(&world)
            .filter(|(vis, _)| **vis != Visibility::Hidden)
            .count();
        assert_eq!(visible_night, MAX_RAIN_STREAKS);

        // Step far enough to force vertical wrapping and car-following XZ wrapping.
        car.pos += car.forward() * 200.0;
        for _ in 0..40 {
            step_rain(&mut world, 0.05, &car, night.rain_intensity);
        }
        let fwd = car.forward();
        let cx = car.pos.x + fwd.x * 8.0;
        let cz = car.pos.y + fwd.y * 8.0;
        for (tf, streak) in world.query::<(&Transform, &RainStreak)>().iter(&world) {
            assert!(streak.offset.y >= 0.0 && streak.offset.y <= VOLUME_HEIGHT);
            assert!((tf.translation.x - cx).abs() <= HALF_VOLUME_XZ + 1e-3);
            assert!((tf.translation.z - cz).abs() <= HALF_VOLUME_XZ + 1e-3);
        }

        let morning = AtmosphereProfile::for_preset(AtmospherePreset::GoldenMorning);
        step_rain(&mut world, 1.0 / 60.0, &car, morning.rain_intensity);

        let visible_morning = world
            .query::<(&Visibility, &RainStreak)>()
            .iter(&world)
            .filter(|(vis, _)| **vis != Visibility::Hidden)
            .count();
        assert_eq!(visible_morning, 0);
    }
}
