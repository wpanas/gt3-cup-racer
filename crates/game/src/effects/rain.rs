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
    track_mesh::FloodlightPositions,
};

use super::ClearEffects;
use super::ring_mesh::next_rand_unit;

const MAX_RAIN_STREAKS: usize = 420;
const VOLUME_XZ: f32 = 64.0;
const HALF_VOLUME_XZ: f32 = VOLUME_XZ * 0.5;
const VOLUME_HEIGHT: f32 = 24.0;
const RAIN_WIND_XZ: Vec2 = Vec2::new(5.2, -3.4);
const FLOODLIGHT_ILLUM_RADIUS_SQ: f32 = 22.0 * 22.0;

/// Individual 3D falling raindrop streak component.
#[derive(Component)]
pub struct RainStreak {
    pub offset: Vec3,
    pub fall_speed: f32,
    pub length_scale: f32,
    pub wind_jitter: Vec2,
    pub lit: bool,
}

/// Pre-allocated entity pool for 3D falling rain streaks.
#[derive(Resource)]
pub struct RainPool {
    entities: Vec<Entity>,
    ambient_mat: Handle<StandardMaterial>,
    floodlit_mat: Handle<StandardMaterial>,
    active: bool,
}

/// Builds two crossed narrow vertical planes so streaks read clearly from chase and overview cameras.
fn build_rain_streak_mesh() -> Mesh {
    let hw = 0.024;
    let hh = 0.65;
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
    let ambient_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.68, 0.80, 0.98, 0.24),
        emissive: LinearRgba::rgb(0.24, 0.36, 0.65),
        alpha_mode: AlphaMode::Blend,
        double_sided: true,
        cull_mode: None,
        unlit: true,
        ..default()
    });
    let floodlit_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.98, 0.94, 0.84, 0.44),
        emissive: LinearRgba::rgb(1.05, 0.95, 0.78),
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
        let fall_speed = 18.0 + next_rand_unit(&mut seed) * 7.5;
        let length_scale = 1.05 + next_rand_unit(&mut seed) * 0.80;
        let wind_x = (next_rand_unit(&mut seed) - 0.5) * 0.08;
        let wind_z = (next_rand_unit(&mut seed) - 0.5) * 0.08;
        let e = commands
            .spawn((
                crate::TrackSceneEntity,
                crate::perf::PerfCategory::Effects,
                RainStreak {
                    offset: Vec3::new(ox, oy, oz),
                    fall_speed,
                    length_scale,
                    wind_jitter: Vec2::new(wind_x, wind_z),
                    lit: false,
                },
                Mesh3d(rain_mesh.clone()),
                MeshMaterial3d(ambient_mat.clone()),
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
        ambient_mat,
        floodlit_mat,
        active: false,
    });
}

fn is_streak_lit(
    world_pos: Vec3,
    car: &CarState,
    floodlights: &[Vec3],
    headlights_enabled: bool,
) -> bool {
    for &fl in floodlights {
        let dx = world_pos.x - fl.x;
        let dz = world_pos.z - fl.z;
        if dx * dx + dz * dz <= FLOODLIGHT_ILLUM_RADIUS_SQ {
            return true;
        }
    }
    if headlights_enabled {
        let fwd = car.forward();
        let right = Vec2::new(fwd.y, -fwd.x);
        let rel = Vec2::new(world_pos.x - car.pos.x, world_pos.z - car.pos.y);
        let along = rel.dot(fwd);
        let lateral = rel.dot(right).abs();
        if (1.0..=26.0).contains(&along) && lateral <= 2.2 + along * 0.22 {
            return true;
        }
    }
    false
}

/// Updates rain streak positions, diagonal wind tilt, and floodlight illumination for the frame.
pub fn update_rain(
    dt: f32,
    car: &CarState,
    rain_intensity: f32,
    headlights_enabled: bool,
    floodlights: &[Vec3],
    pool: &mut RainPool,
    streak_query: &mut Query<(
        &mut Transform,
        &mut Visibility,
        &mut RainStreak,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
) {
    if rain_intensity <= 0.0 {
        if pool.active {
            for &e in &pool.entities {
                if let Ok((_, mut vis, _, _)) = streak_query.get_mut(e) {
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

    for &e in &pool.entities {
        let Ok((mut tf, mut vis, mut streak, mut mat)) = streak_query.get_mut(e) else {
            continue;
        };
        streak.offset.y -= streak.fall_speed * rain_intensity * dt;
        streak.offset.x += (RAIN_WIND_XZ.x + streak.wind_jitter.x * 12.0) * rain_intensity * dt;
        streak.offset.z += (RAIN_WIND_XZ.y + streak.wind_jitter.y * 12.0) * rain_intensity * dt;
        while streak.offset.y < 0.0 {
            streak.offset.y += VOLUME_HEIGHT;
        }

        let rel_x =
            (streak.offset.x - center_x + HALF_VOLUME_XZ).rem_euclid(VOLUME_XZ) - HALF_VOLUME_XZ;
        let rel_z =
            (streak.offset.z - center_z + HALF_VOLUME_XZ).rem_euclid(VOLUME_XZ) - HALF_VOLUME_XZ;

        let world_pos = Vec3::new(
            center_x + rel_x,
            center_y + streak.offset.y,
            center_z + rel_z,
        );
        tf.translation = world_pos;

        let vel_vec = Vec3::new(
            RAIN_WIND_XZ.x + streak.wind_jitter.x * 8.0 - car.vel.x * 0.14,
            -streak.fall_speed,
            RAIN_WIND_XZ.y + streak.wind_jitter.y * 8.0 - car.vel.y * 0.14,
        );
        let dir = vel_vec.normalize_or_zero();
        tf.rotation = Quat::from_rotation_arc(Vec3::Y, -dir);

        let now_lit = is_streak_lit(world_pos, car, floodlights, headlights_enabled);
        if now_lit != streak.lit {
            streak.lit = now_lit;
            mat.0 = if now_lit {
                pool.floodlit_mat.clone()
            } else {
                pool.ambient_mat.clone()
            };
        }

        let lit_boost = if now_lit { 1.15 } else { 1.0 };
        tf.scale = Vec3::new(1.0, streak.length_scale * lit_boost, 1.0);
        *vis = Visibility::Inherited;
    }
}

/// Bevy system synchronizing 3D falling rain streaks with the active atmosphere preset.
pub fn sync_rain_system(
    time: Res<Time>,
    session: Res<SimSessionResource>,
    visual: Res<VisualSyncState>,
    atmosphere: Option<Res<ActiveAtmosphere>>,
    floodlights: Option<Res<FloodlightPositions>>,
    mut pool: ResMut<RainPool>,
    mut streak_query: Query<(
        &mut Transform,
        &mut Visibility,
        &mut RainStreak,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
) {
    let preset = atmosphere.map_or(AtmospherePreset::NightRain, |a| a.0);
    let profile = AtmosphereProfile::for_preset(preset);
    let car = visual.display_car.as_ref().unwrap_or(&session.0.car);
    let fl_slice = floodlights.as_deref().map_or(&[][..], |f| &f.0);
    update_rain(
        time.delta_secs().min(0.05),
        car,
        profile.rain_intensity,
        profile.car_headlights_enabled,
        fl_slice,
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

    fn step_rain(
        world: &mut World,
        dt: f32,
        car: &CarState,
        rain_intensity: f32,
        headlights_enabled: bool,
        floodlights: &[Vec3],
    ) {
        let mut state = SystemState::<(
            ResMut<RainPool>,
            Query<(
                &mut Transform,
                &mut Visibility,
                &mut RainStreak,
                &mut MeshMaterial3d<StandardMaterial>,
            )>,
        )>::new(world);
        let (mut pool, mut streak_query) = state
            .get_mut(world)
            .expect("SystemState::get_mut should succeed");
        update_rain(
            dt,
            car,
            rain_intensity,
            headlights_enabled,
            floodlights,
            &mut pool,
            &mut streak_query,
        );
    }

    #[test]
    fn night_rain_activates_tilts_with_wind_and_lights_up_near_floodlights() {
        let (mut world, track) = setup_rain_world();
        let mut car = CarState::at_start(&track);
        car.vel = car.forward() * 35.0;

        let night = AtmosphereProfile::for_preset(AtmospherePreset::NightRain);
        let fwd = car.forward();
        let floodlight_center = Vec3::new(
            car.pos.x + fwd.x * 8.0,
            car.elevation,
            car.pos.y + fwd.y * 8.0,
        );
        step_rain(
            &mut world,
            0.05,
            &car,
            night.rain_intensity,
            night.car_headlights_enabled,
            &[floodlight_center],
        );

        let visible_night = world
            .query::<(&Visibility, &RainStreak)>()
            .iter(&world)
            .filter(|(vis, _)| **vis != Visibility::Hidden)
            .count();
        assert_eq!(visible_night, MAX_RAIN_STREAKS);

        let lit_handle = world.resource::<RainPool>().floodlit_mat.clone();
        let lit_count = world
            .query::<(&RainStreak, &MeshMaterial3d<StandardMaterial>)>()
            .iter(&world)
            .filter(|(s, mat)| s.lit && mat.0 == lit_handle)
            .count();
        assert!(
            lit_count > 10,
            "expected streaks near floodlight to switch to floodlit material, got {lit_count}"
        );

        // Verify wind-driven diagonal tilt (non-vertical orientation).
        for (tf, _) in world.query::<(&Transform, &RainStreak)>().iter(&world) {
            let axis = tf.rotation * Vec3::Y;
            assert!(
                axis.x.abs() > 0.05 || axis.z.abs() > 0.05,
                "expected diagonal wind tilt on rain streak, got {axis:?}"
            );
        }

        // Step far enough to force vertical wrapping and car-following XZ wrapping.
        car.pos += car.forward() * 200.0;
        for _ in 0..40 {
            step_rain(&mut world, 0.05, &car, night.rain_intensity, false, &[]);
        }
        let cx = car.pos.x + fwd.x * 8.0;
        let cz = car.pos.y + fwd.y * 8.0;
        for (tf, streak) in world.query::<(&Transform, &RainStreak)>().iter(&world) {
            assert!(streak.offset.y >= 0.0 && streak.offset.y <= VOLUME_HEIGHT);
            assert!((tf.translation.x - cx).abs() <= HALF_VOLUME_XZ + 1e-3);
            assert!((tf.translation.z - cz).abs() <= HALF_VOLUME_XZ + 1e-3);
        }

        let morning = AtmosphereProfile::for_preset(AtmospherePreset::GoldenMorning);
        step_rain(
            &mut world,
            1.0 / 60.0,
            &car,
            morning.rain_intensity,
            morning.car_headlights_enabled,
            &[],
        );

        let visible_morning = world
            .query::<(&Visibility, &RainStreak)>()
            .iter(&world)
            .filter(|(vis, _)| **vis != Visibility::Hidden)
            .count();
        assert_eq!(visible_morning, 0);
    }

    #[test]
    fn clear_effects_hides_active_rain_streaks() {
        let (mut world, track) = setup_rain_world();
        let car = CarState::at_start(&track);
        let night = AtmosphereProfile::for_preset(AtmospherePreset::NightRain);
        step_rain(
            &mut world,
            0.05,
            &car,
            night.rain_intensity,
            night.car_headlights_enabled,
            &[],
        );

        world.trigger(ClearEffects);
        world.flush();

        let visible = world
            .query::<(&Visibility, &RainStreak)>()
            .iter(&world)
            .filter(|(vis, _)| **vis != Visibility::Hidden)
            .count();
        assert_eq!(visible, 0);
    }
}
