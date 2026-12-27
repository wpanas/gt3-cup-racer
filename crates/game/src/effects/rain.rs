//! Batched dynamic-mesh 3D falling rain streak pool and car-following volume wrapping system.

use bevy::prelude::*;
use sim::{AtmospherePreset, CarState};

use crate::{
    SimSessionResource, VisualSyncState,
    atmosphere::{ActiveAtmosphere, AtmosphereProfile},
    track_mesh::FloodlightPositions,
};

use super::ClearEffects;
use super::ring_mesh::{BatchBuffers, DynamicBatchMesh, next_rand_unit};

const MAX_RAIN_STREAKS: usize = 420;
const VOLUME_XZ: f32 = 64.0;
const HALF_VOLUME_XZ: f32 = VOLUME_XZ * 0.5;
const VOLUME_HEIGHT: f32 = 24.0;
const RAIN_WIND_XZ: Vec2 = Vec2::new(5.2, -3.4);
const FLOODLIGHT_ILLUM_RADIUS_SQ: f32 = 22.0 * 22.0;
const STREAK_HALF_W: f32 = 0.024;
const STREAK_HALF_H: f32 = 0.65;

/// Individual 3D falling raindrop streak state stored inside [`RainPool`].
#[derive(Clone, Copy, Debug)]
pub struct RainStreak {
    pub offset: Vec3,
    pub fall_speed: f32,
    pub length_scale: f32,
    pub wind_jitter: Vec2,
    pub lit: bool,
    pub world_pos: Vec3,
    pub rotation: Quat,
    pub scale_y: f32,
}

/// CPU-simulated rain streaks rendered via a single dynamic [`Mesh3d`] batch entity.
#[derive(Resource)]
pub struct RainPool {
    streaks: Vec<RainStreak>,
    batch: DynamicBatchMesh,
    ambient_color: [f32; 4],
    floodlit_color: [f32; 4],
    active: bool,
}

impl RainPool {
    /// Returns the number of currently visible rain streaks.
    pub fn visible_count(&self) -> usize {
        if self.active { self.streaks.len() } else { 0 }
    }

    #[cfg(test)]
    pub(crate) fn lit_count(&self) -> usize {
        if self.active {
            self.streaks.iter().filter(|s| s.lit).count()
        } else {
            0
        }
    }
}

fn push_rain_streak_geometry(bufs: &mut BatchBuffers, streak: &RainStreak, color: [f32; 4]) {
    let hw = STREAK_HALF_W;
    let hh = STREAK_HALF_H * streak.scale_y;
    let rot = streak.rotation;
    let pos = streak.world_pos;
    let base = bufs.positions.len() as u32;

    let local_verts = [
        Vec3::new(-hw, -hh, 0.0),
        Vec3::new(hw, -hh, 0.0),
        Vec3::new(-hw, hh, 0.0),
        Vec3::new(hw, hh, 0.0),
        Vec3::new(0.0, -hh, -hw),
        Vec3::new(0.0, -hh, hw),
        Vec3::new(0.0, hh, -hw),
        Vec3::new(0.0, hh, hw),
    ];
    for lv in local_verts {
        bufs.positions.push((pos + rot * lv).to_array());
    }

    let n0 = (rot * Vec3::Z).to_array();
    let n1 = (rot * Vec3::X).to_array();
    bufs.normals.extend([n0, n0, n0, n0, n1, n1, n1, n1]);
    if let Some(colors) = &mut bufs.colors {
        colors.extend([color; 8]);
    }
    bufs.indices.extend([
        base,
        base + 2,
        base + 1,
        base + 1,
        base + 2,
        base + 3,
        base + 4,
        base + 6,
        base + 5,
        base + 5,
        base + 6,
        base + 7,
    ]);
}

/// Spawns the single batched rain mesh entity and inserts [`RainPool`].
pub(crate) fn spawn_rain(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let rain_mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        alpha_mode: AlphaMode::Blend,
        double_sided: true,
        cull_mode: None,
        unlit: true,
        ..default()
    });
    let ambient_color = Color::srgba(0.68, 0.80, 0.98, 0.24)
        .to_linear()
        .to_f32_array();
    let floodlit_color = Color::srgba(0.98, 0.94, 0.84, 0.44)
        .to_linear()
        .to_f32_array();

    let mut seed = 0x517C_C1B7u32;
    let mut streaks = Vec::with_capacity(MAX_RAIN_STREAKS);
    for _ in 0..MAX_RAIN_STREAKS {
        let ox = (next_rand_unit(&mut seed) - 0.5) * VOLUME_XZ;
        let oy = next_rand_unit(&mut seed) * VOLUME_HEIGHT;
        let oz = (next_rand_unit(&mut seed) - 0.5) * VOLUME_XZ;
        let fall_speed = 18.0 + next_rand_unit(&mut seed) * 7.5;
        let length_scale = 1.05 + next_rand_unit(&mut seed) * 0.80;
        let wind_x = (next_rand_unit(&mut seed) - 0.5) * 0.08;
        let wind_z = (next_rand_unit(&mut seed) - 0.5) * 0.08;
        streaks.push(RainStreak {
            offset: Vec3::new(ox, oy, oz),
            fall_speed,
            length_scale,
            wind_jitter: Vec2::new(wind_x, wind_z),
            lit: false,
            world_pos: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            scale_y: length_scale,
        });
    }

    let batch = DynamicBatchMesh::spawn(commands, meshes, rain_mat, false, true);
    commands.insert_resource(RainPool {
        streaks,
        batch,
        ambient_color,
        floodlit_color,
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

/// Updates rain streak positions, diagonal wind tilt, floodlight colors, and dynamic mesh batch.
pub fn update_rain(
    dt: f32,
    car: &CarState,
    rain_intensity: f32,
    headlights_enabled: bool,
    floodlights: &[Vec3],
    pool: &mut RainPool,
    meshes: &mut Assets<Mesh>,
    vis_query: &mut Query<&mut Visibility>,
) {
    if rain_intensity <= 0.0 {
        if pool.active {
            pool.batch.clear(meshes, vis_query);
            pool.active = false;
        }
        return;
    }

    pool.active = true;
    let fwd = car.forward();
    let center_x = car.pos.x + fwd.x * 8.0;
    let center_y = car.elevation;
    let center_z = car.pos.y + fwd.y * 8.0;

    let ambient_color = pool.ambient_color;
    let floodlit_color = pool.floodlit_color;
    let streaks = &mut pool.streaks;
    pool.batch.rebuild(meshes, vis_query, |bufs| {
        for streak in streaks.iter_mut() {
            streak.offset.y -= streak.fall_speed * rain_intensity * dt;
            streak.offset.x += (RAIN_WIND_XZ.x + streak.wind_jitter.x * 12.0) * rain_intensity * dt;
            streak.offset.z += (RAIN_WIND_XZ.y + streak.wind_jitter.y * 12.0) * rain_intensity * dt;
            while streak.offset.y < 0.0 {
                streak.offset.y += VOLUME_HEIGHT;
            }

            let rel_x = (streak.offset.x - center_x + HALF_VOLUME_XZ).rem_euclid(VOLUME_XZ)
                - HALF_VOLUME_XZ;
            let rel_z = (streak.offset.z - center_z + HALF_VOLUME_XZ).rem_euclid(VOLUME_XZ)
                - HALF_VOLUME_XZ;
            let world_pos = Vec3::new(
                center_x + rel_x,
                center_y + streak.offset.y,
                center_z + rel_z,
            );

            let vel_vec = Vec3::new(
                RAIN_WIND_XZ.x + streak.wind_jitter.x * 8.0 - car.vel.x * 0.14,
                -streak.fall_speed,
                RAIN_WIND_XZ.y + streak.wind_jitter.y * 8.0 - car.vel.y * 0.14,
            );
            let dir = vel_vec.normalize_or_zero();
            let now_lit = is_streak_lit(world_pos, car, floodlights, headlights_enabled);
            let lit_boost = if now_lit { 1.15 } else { 1.0 };

            streak.world_pos = world_pos;
            streak.rotation = Quat::from_rotation_arc(Vec3::Y, -dir);
            streak.lit = now_lit;
            streak.scale_y = streak.length_scale * lit_boost;

            let color = if now_lit {
                floodlit_color
            } else {
                ambient_color
            };
            push_rain_streak_geometry(bufs, streak, color);
        }
    });
}

/// Bevy system synchronizing 3D falling rain streaks with the active atmosphere preset.
pub fn sync_rain_system(
    time: Res<Time>,
    session: Res<SimSessionResource>,
    visual: Res<VisualSyncState>,
    atmosphere: Option<Res<ActiveAtmosphere>>,
    floodlights: Option<Res<FloodlightPositions>>,
    mut pool: ResMut<RainPool>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut vis_query: Query<&mut Visibility>,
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
        &mut meshes,
        &mut vis_query,
    );
}

/// Observer hiding all rain streaks on [`ClearEffects`].
pub(crate) fn on_clear_rain(
    _event: On<ClearEffects>,
    pool: Option<ResMut<RainPool>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut vis_query: Query<&mut Visibility>,
) {
    let Some(mut pool) = pool else {
        return;
    };
    pool.active = false;
    pool.batch.clear(&mut meshes, &mut vis_query);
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
            ResMut<Assets<Mesh>>,
            Query<&mut Visibility>,
        )>::new(world);
        let (mut pool, mut meshes, mut vis_query) = state
            .get_mut(world)
            .expect("SystemState::get_mut should succeed");
        update_rain(
            dt,
            car,
            rain_intensity,
            headlights_enabled,
            floodlights,
            &mut pool,
            &mut meshes,
            &mut vis_query,
        );
    }

    #[test]
    fn night_rain_activates_tilts_with_wind_and_lights_up_near_floodlights() {
        let (mut world, track) = setup_rain_world();
        let mesh_entities = world.query::<&Mesh3d>().iter(&world).count();
        assert_eq!(
            mesh_entities, 1,
            "expected rain to use 1 batched Mesh3d entity"
        );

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

        let pool = world.resource::<RainPool>();
        assert_eq!(pool.visible_count(), MAX_RAIN_STREAKS);
        assert!(pool.batch.has_geometry());
        assert!(
            pool.lit_count() > 10,
            "expected streaks near floodlight to switch to floodlit color, got {}",
            pool.lit_count()
        );
        for streak in &pool.streaks {
            let axis = streak.rotation * Vec3::Y;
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
        for streak in &world.resource::<RainPool>().streaks {
            assert!(streak.offset.y >= 0.0 && streak.offset.y <= VOLUME_HEIGHT);
            assert!((streak.world_pos.x - cx).abs() <= HALF_VOLUME_XZ + 1e-3);
            assert!((streak.world_pos.z - cz).abs() <= HALF_VOLUME_XZ + 1e-3);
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

        let pool = world.resource::<RainPool>();
        assert_eq!(pool.visible_count(), 0);
        assert!(!pool.batch.has_geometry());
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

        let pool = world.resource::<RainPool>();
        assert_eq!(pool.visible_count(), 0);
        assert!(!pool.batch.has_geometry());
    }
}
