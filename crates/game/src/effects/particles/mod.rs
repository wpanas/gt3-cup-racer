//! Pooled smoke and spray particle components, spawning, and update system.

mod emitters;

use bevy::{
    asset::RenderAssetUsages,
    light::{NotShadowCaster, NotShadowReceiver},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use sim::{CarParams, CarState, Track};

use crate::{SimSessionResource, VisualSyncState};

use super::ClearEffects;
use emitters::{
    WheelSample, compute_opacity_bucket, emit_dirt_particles, emit_drift_mist, emit_front_spray,
    emit_high_speed_spray,
};

const MAX_SMOKE_PUFFS: usize = 220;
const SMOKE_OPACITY_LEVELS: usize = 16;

/// Visual category of a ground-skimming mist, spray, or dirt particle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticleKind {
    Spray,
    DriftMist,
    DriftMistBrake,
    FrontSpray,
    Dirt,
}

/// Animated ground-skimming particle sheet component.
#[derive(Component)]
pub struct SmokePuff {
    pub age: f32,
    pub max_age: f32,
    pub velocity: Vec3,
    pub yaw: f32,
    pub start_len: f32,
    pub end_len: f32,
    pub start_width: f32,
    pub end_width: f32,
    pub drag: f32,
    pub lift: f32,
    pub fade_in_frac: f32,
    pub peak_opacity: f32,
    pub opacity_bucket: u8,
    pub kind: ParticleKind,
}

/// Pre-allocated entity pool, material palettes, and emitter cooldowns for spray/mist/dirt.
#[derive(Resource)]
pub struct ParticlePool {
    entities: Vec<Entity>,
    spray_palette: Vec<Handle<StandardMaterial>>,
    drift_mist_palette: Vec<Handle<StandardMaterial>>,
    drift_mist_brake_palette: Vec<Handle<StandardMaterial>>,
    front_spray_palette: Vec<Handle<StandardMaterial>>,
    dirt_palette: Vec<Handle<StandardMaterial>>,
    cursor: usize,
    pub(super) rng_seed: u32,
    pub(super) drift_mist_cooldown: f32,
    pub(super) spray_cooldown: f32,
    pub(super) front_spray_cooldown: f32,
    pub(super) dirt_cooldown: f32,
}

impl ParticlePool {
    fn palette_for(&self, kind: ParticleKind) -> &[Handle<StandardMaterial>] {
        match kind {
            ParticleKind::Spray => &self.spray_palette,
            ParticleKind::DriftMist => &self.drift_mist_palette,
            ParticleKind::DriftMistBrake => &self.drift_mist_brake_palette,
            ParticleKind::FrontSpray => &self.front_spray_palette,
            ParticleKind::Dirt => &self.dirt_palette,
        }
    }

    fn next_entity(&mut self) -> Entity {
        let e = self.entities[self.cursor];
        self.cursor = (self.cursor + 1) % MAX_SMOKE_PUFFS;
        e
    }
}

fn build_unlit_palette(
    materials: &mut Assets<StandardMaterial>,
    texture: &Handle<Image>,
    rgb: [f32; 3],
    max_alpha: f32,
    emissive: [f32; 3],
) -> Vec<Handle<StandardMaterial>> {
    (0..SMOKE_OPACITY_LEVELS)
        .map(|b| {
            let alpha = ((b as f32 + 1.0) / SMOKE_OPACITY_LEVELS as f32) * max_alpha;
            materials.add(StandardMaterial {
                base_color: Color::srgba(rgb[0], rgb[1], rgb[2], alpha),
                base_color_texture: Some(texture.clone()),
                emissive: LinearRgba::rgb(emissive[0], emissive[1], emissive[2]),
                alpha_mode: AlphaMode::Blend,
                double_sided: true,
                cull_mode: None,
                unlit: true,
                ..default()
            })
        })
        .collect()
}

fn build_dirt_palette(
    materials: &mut Assets<StandardMaterial>,
    texture: &Handle<Image>,
) -> Vec<Handle<StandardMaterial>> {
    (0..SMOKE_OPACITY_LEVELS)
        .map(|b| {
            let alpha = ((b as f32 + 1.0) / SMOKE_OPACITY_LEVELS as f32) * 0.26;
            materials.add(StandardMaterial {
                base_color: Color::srgba(0.56, 0.45, 0.32, alpha),
                base_color_texture: Some(texture.clone()),
                alpha_mode: AlphaMode::Blend,
                double_sided: true,
                cull_mode: None,
                perceptual_roughness: 1.0,
                ..default()
            })
        })
        .collect()
}

/// Builds a horizontal XZ unit quad (`[-0.5, 0.0, -0.5]` to `[0.5, 0.0, 0.5]`) for ground-skimming vapor sheets.
fn build_particle_mist_mesh() -> Mesh {
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![
            [-0.5, 0.0, -0.5],
            [0.5, 0.0, -0.5],
            [-0.5, 0.0, 0.5],
            [0.5, 0.0, 0.5],
        ],
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; 4])
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_UV_0,
        vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]],
    )
    .with_inserted_indices(Indices::U32(vec![0, 2, 1, 1, 2, 3]))
}

/// Spawns the pre-allocated particle entity pool and inserts [`ParticlePool`].
pub(crate) fn spawn_particles(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
) {
    let wet_mist_tex = images.add(crate::textures::generate_wet_mist_texture(96));
    let spray_palette = build_unlit_palette(
        materials,
        &wet_mist_tex,
        [0.75, 0.87, 1.0],
        0.12,
        [0.04, 0.08, 0.16],
    );
    let drift_mist_palette = build_unlit_palette(
        materials,
        &wet_mist_tex,
        [0.78, 0.89, 1.0],
        0.17,
        [0.06, 0.11, 0.21],
    );
    let drift_mist_brake_palette = build_unlit_palette(
        materials,
        &wet_mist_tex,
        [0.88, 0.68, 0.74],
        0.17,
        [0.18, 0.05, 0.07],
    );
    let front_spray_palette = build_unlit_palette(
        materials,
        &wet_mist_tex,
        [0.80, 0.90, 1.0],
        0.12,
        [0.06, 0.10, 0.18],
    );
    let dirt_palette = build_dirt_palette(materials, &wet_mist_tex);

    let mist_mesh = meshes.add(build_particle_mist_mesh());
    let default_spray_mat = spray_palette[0].clone();
    let mut entities = Vec::with_capacity(MAX_SMOKE_PUFFS);
    for _ in 0..MAX_SMOKE_PUFFS {
        let e = commands
            .spawn((
                crate::TrackSceneEntity,
                SmokePuff {
                    age: 1.0,
                    max_age: 0.65,
                    velocity: Vec3::ZERO,
                    yaw: 0.0,
                    start_len: 2.0,
                    end_len: 3.5,
                    start_width: 0.8,
                    end_width: 1.6,
                    drag: 2.4,
                    lift: 0.2,
                    fade_in_frac: 0.18,
                    peak_opacity: 1.0,
                    opacity_bucket: 0,
                    kind: ParticleKind::Spray,
                },
                Mesh3d(mist_mesh.clone()),
                MeshMaterial3d(default_spray_mat.clone()),
                Transform::default(),
                Visibility::Hidden,
                NotShadowCaster,
                NotShadowReceiver,
            ))
            .id();
        entities.push(e);
    }

    commands.insert_resource(ParticlePool {
        entities,
        spray_palette,
        drift_mist_palette,
        drift_mist_brake_palette,
        front_spray_palette,
        dirt_palette,
        cursor: 0,
        rng_seed: 0x9E37_79B9,
        drift_mist_cooldown: 0.0,
        spray_cooldown: 0.0,
        front_spray_cooldown: 0.0,
        dirt_cooldown: 0.0,
    });
}

fn animate_particles(
    dt: f32,
    pool: &ParticlePool,
    smoke_query: &mut Query<(
        &mut Transform,
        &mut Visibility,
        &mut SmokePuff,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
) {
    for (mut tf, mut vis, mut puff, mut mat_handle) in smoke_query.iter_mut() {
        if puff.age >= puff.max_age {
            continue;
        }
        puff.age += dt;
        let progress = (puff.age / puff.max_age).clamp(0.0, 1.0);
        if progress >= 1.0 {
            *vis = Visibility::Hidden;
            continue;
        }
        let drag_factor = (1.0 - puff.drag * dt).max(0.0);
        puff.velocity.x *= drag_factor;
        puff.velocity.z *= drag_factor;
        puff.velocity.y += (puff.lift - puff.velocity.y) * 2.5 * dt;
        tf.translation += puff.velocity * dt;
        if tf.translation.y < 0.10 {
            tf.translation.y = 0.10;
        }

        let ease = 1.0 - (1.0 - progress).powi(2);
        let len = puff.start_len + (puff.end_len - puff.start_len) * ease;
        let width = puff.start_width + (puff.end_width - puff.start_width) * ease;
        tf.rotation = Quat::from_rotation_y(puff.yaw);
        tf.scale = Vec3::new(len, 1.0, width);

        let bucket = compute_opacity_bucket(progress, puff.fade_in_frac, puff.peak_opacity);
        if bucket != puff.opacity_bucket {
            puff.opacity_bucket = bucket;
            mat_handle.0 = pool.palette_for(puff.kind)[bucket as usize].clone();
        }
    }
}

/// Animates active vapor/dirt sheets and emits new particles based on car state and surfaces.
pub fn update_particles(
    dt: f32,
    car: &CarState,
    params: &CarParams,
    track: &Track,
    pool: &mut ParticlePool,
    smoke_query: &mut Query<(
        &mut Transform,
        &mut Visibility,
        &mut SmokePuff,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
) {
    animate_particles(dt, pool, smoke_query);

    if car.vel.length() < 3.0 {
        return;
    }

    pool.dirt_cooldown -= dt;
    pool.spray_cooldown -= dt;
    pool.drift_mist_cooldown -= dt;
    pool.front_spray_cooldown -= dt;

    let wheels = car.wheel_positions(params);
    let wheel_projs = wheels.map(|w| track.project_point(w));
    let car_fwd = car.forward();
    let sample = WheelSample {
        wheels,
        surfaces: wheel_projs.map(|p| p.surface),
        elevations: wheel_projs.map(|p| p.elevation),
        move_angle: (-car.vel.y).atan2(car.vel.x),
        car_fwd,
        car_right: Vec2::new(-car_fwd.y, car_fwd.x),
    };

    emit_dirt_particles(car, &sample, pool, smoke_query);
    emit_high_speed_spray(car, &sample, pool, smoke_query);
    emit_drift_mist(car, &sample, pool, smoke_query);
    emit_front_spray(car, &sample, pool, smoke_query);
}

/// Bevy system synchronizing wet spray, drift mist, and dirt particles.
pub fn sync_particles_system(
    time: Res<Time>,
    session: Res<SimSessionResource>,
    visual: Res<VisualSyncState>,
    mut pool: ResMut<ParticlePool>,
    mut smoke_query: Query<(
        &mut Transform,
        &mut Visibility,
        &mut SmokePuff,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
) {
    let car = visual.display_car.as_ref().unwrap_or(&session.0.car);
    update_particles(
        time.delta_secs().min(0.05),
        car,
        &session.0.params,
        &session.0.track,
        &mut pool,
        &mut smoke_query,
    );
}

/// Observer hiding all active particles and resetting cooldowns on [`ClearEffects`].
pub(crate) fn on_clear_particles(
    _event: On<ClearEffects>,
    pool: Option<ResMut<ParticlePool>>,
    mut smoke_query: Query<(&mut Visibility, &mut SmokePuff)>,
) {
    let Some(mut pool) = pool else {
        return;
    };
    pool.cursor = 0;
    pool.drift_mist_cooldown = 0.0;
    pool.spray_cooldown = 0.0;
    pool.front_spray_cooldown = 0.0;
    pool.dirt_cooldown = 0.0;
    for &e in &pool.entities {
        if let Ok((mut v, mut p)) = smoke_query.get_mut(e) {
            *v = Visibility::Hidden;
            p.age = p.max_age;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::SystemState;

    fn setup_particle_world() -> (World, Track) {
        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(Assets::<StandardMaterial>::default());
        world.insert_resource(Assets::<Image>::default());
        world.add_observer(on_clear_particles);
        world.resource_scope(|world, mut meshes: Mut<Assets<Mesh>>| {
            world.resource_scope(|world, mut materials: Mut<Assets<StandardMaterial>>| {
                world.resource_scope(|world, mut images: Mut<Assets<Image>>| {
                    let mut commands = world.commands();
                    spawn_particles(&mut commands, &mut meshes, &mut materials, &mut images);
                });
            });
        });
        world.flush();
        (world, Track::stuttgart_cup_ring())
    }

    fn step_particles(
        world: &mut World,
        dt: f32,
        track: &Track,
        car: &CarState,
        params: &CarParams,
    ) {
        let mut state = SystemState::<(
            ResMut<ParticlePool>,
            Query<(
                &mut Transform,
                &mut Visibility,
                &mut SmokePuff,
                &mut MeshMaterial3d<StandardMaterial>,
            )>,
        )>::new(world);
        let (mut pool, mut smoke_query) = state
            .get_mut(world)
            .expect("SystemState::get_mut should succeed");
        update_particles(dt, car, params, track, &mut pool, &mut smoke_query);
    }

    #[test]
    fn wet_drift_emits_drift_mist_alongside_high_speed_spray() {
        let (mut world, track) = setup_particle_world();
        let params = CarParams::default();
        let mut car = CarState::at_start(&track);
        car.speed_kmh = 120.0;
        car.vel = car.forward() * 33.3 + Vec2::new(-car.forward().y, car.forward().x) * 8.0;
        car.rear_slip = 1.35;
        car.rear_slip_angle = 0.25;

        step_particles(&mut world, 1.0 / 60.0, &track, &car, &params);

        let mut spray_count = 0usize;
        let mut mist_count = 0usize;
        for (vis, puff) in world.query::<(&Visibility, &SmokePuff)>().iter(&world) {
            if *vis != Visibility::Hidden {
                match puff.kind {
                    ParticleKind::Spray => spray_count += 1,
                    ParticleKind::DriftMist | ParticleKind::DriftMistBrake => mist_count += 1,
                    _ => {}
                }
            }
        }
        assert!(
            spray_count >= 1,
            "Expected high-speed Spray alongside drift"
        );
        assert!(mist_count >= 1, "Expected DriftMist during drift");
    }

    #[test]
    fn braking_drift_emits_taillight_lit_mist() {
        let (mut world, track) = setup_particle_world();
        let params = CarParams::default();
        let mut car = CarState::at_start(&track);
        car.speed_kmh = 95.0;
        car.vel = car.forward() * 26.0 + Vec2::new(-car.forward().y, car.forward().x) * 6.0;
        car.rear_slip = 1.4;
        car.rear_slip_angle = 0.3;
        car.is_braking = true;

        step_particles(&mut world, 1.0 / 60.0, &track, &car, &params);

        let lit_count = world
            .query::<(&Visibility, &SmokePuff)>()
            .iter(&world)
            .filter(|(vis, puff)| {
                **vis != Visibility::Hidden && puff.kind == ParticleKind::DriftMistBrake
            })
            .count();
        assert!(
            lit_count >= 1,
            "Expected DriftMistBrake when braking while drifting"
        );
    }

    #[test]
    fn front_lockup_emits_front_spray() {
        let (mut world, track) = setup_particle_world();
        let params = CarParams::default();
        let mut car = CarState::at_start(&track);
        car.speed_kmh = 75.0;
        car.vel = car.forward() * 20.8;
        car.front_slip = 1.1;
        car.is_braking = true;

        step_particles(&mut world, 1.0 / 60.0, &track, &car, &params);

        let front_count = world
            .query::<(&Visibility, &SmokePuff)>()
            .iter(&world)
            .filter(|(vis, puff)| {
                **vis != Visibility::Hidden && puff.kind == ParticleKind::FrontSpray
            })
            .count();
        assert!(front_count >= 1, "Expected FrontSpray on heavy front slip");
    }

    #[test]
    fn off_track_emits_dirt_and_clear_hides_active_puffs() {
        let (mut world, track) = setup_particle_world();
        let params = CarParams::default();
        let mut car = CarState::at_start(&track);
        let s = &track.samples[0];
        car.pos = s.pos + s.normal * (s.half_width + track.curb_width + 3.0);
        car.vel = s.tangent * 10.0;

        step_particles(&mut world, 1.0 / 60.0, &track, &car, &params);

        let dirt_count = world
            .query::<(&Visibility, &SmokePuff)>()
            .iter(&world)
            .filter(|(vis, puff)| **vis != Visibility::Hidden && puff.kind == ParticleKind::Dirt)
            .count();
        assert!(dirt_count >= 1, "Expected Dirt particles off-track");

        world.trigger(ClearEffects);
        world.flush();
        let visible_after = world
            .query::<(&Visibility, &SmokePuff)>()
            .iter(&world)
            .filter(|(vis, _)| **vis != Visibility::Hidden)
            .count();
        assert_eq!(visible_after, 0);
    }

    #[test]
    fn particles_animate_fade_and_hide_on_expiry() {
        let (mut world, track) = setup_particle_world();
        let params = CarParams::default();
        let mut car = CarState::at_start(&track);
        car.speed_kmh = 120.0;
        car.vel = car.forward() * 33.3;

        step_particles(&mut world, 1.0 / 60.0, &track, &car, &params);
        car.speed_kmh = 0.0;
        car.vel = Vec2::ZERO;

        for _ in 0..30 {
            step_particles(&mut world, 1.0 / 30.0, &track, &car, &params);
        }

        let visible_after = world
            .query::<(&Visibility, &SmokePuff)>()
            .iter(&world)
            .filter(|(vis, _)| **vis != Visibility::Hidden)
            .count();
        assert_eq!(visible_after, 0);
    }

    #[test]
    fn compute_opacity_bucket_envelope() {
        assert_eq!(compute_opacity_bucket(0.0, 0.2, 1.0), 0);
        assert!(compute_opacity_bucket(0.2, 0.2, 1.0) >= 14);
        assert_eq!(compute_opacity_bucket(1.0, 0.2, 1.0), 0);
        assert!(compute_opacity_bucket(0.0, 0.0, 1.0) >= 14);
    }
}
