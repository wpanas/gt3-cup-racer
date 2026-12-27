//! Pooled smoke, spray, and dirt particles rendered via two dynamic [`Mesh3d`] batch entities.

mod dry_smoke;
mod emitters;

use bevy::prelude::*;
use sim::{AtmospherePreset, CarParams, CarState, Track};

use crate::{
    SimSessionResource, VisualSyncState,
    atmosphere::{ActiveAtmosphere, AtmosphereProfile},
};

use super::ClearEffects;
use super::ring_mesh::{BatchBuffers, DynamicBatchMesh};
use dry_smoke::emit_dry_tire_smoke;
use emitters::{
    WheelSample, animate_particles, build_particle_color_table, emit_dirt_particles,
    emit_drift_mist, emit_front_spray, emit_high_speed_spray, push_particle_quad,
};

const MAX_SMOKE_PUFFS: usize = 480;
const SMOKE_OPACITY_LEVELS: usize = 16;

/// Visual category of a ground-skimming mist, spray, dry tire smoke, or dirt particle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticleKind {
    Spray,
    DriftMist,
    DriftMistBrake,
    FrontSpray,
    DrySmokeCore,
    DrySmokePlume,
    DrySmokeWisp,
    Dirt,
}

impl ParticleKind {
    const fn table_index(self) -> usize {
        match self {
            Self::Spray => 0,
            Self::DriftMist => 1,
            Self::DriftMistBrake => 2,
            Self::FrontSpray => 3,
            Self::DrySmokeCore => 4,
            Self::DrySmokePlume => 5,
            Self::DrySmokeWisp => 6,
            Self::Dirt => 7,
        }
    }
}

/// Animated ground-skimming particle sheet state stored inside [`ParticlePool`].
#[derive(Clone, Copy, Debug)]
pub struct SmokePuff {
    pub age: f32,
    pub max_age: f32,
    pub pos: Vec3,
    pub velocity: Vec3,
    pub yaw: f32,
    pub len: f32,
    pub width: f32,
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

/// CPU-simulated spray/mist/smoke/dirt pool rendered with one unlit vapor batch and one lit dirt batch.
#[derive(Resource)]
pub struct ParticlePool {
    puffs: Vec<SmokePuff>,
    vapor_batch: DynamicBatchMesh,
    dirt_batch: DynamicBatchMesh,
    color_table: [[[f32; 4]; SMOKE_OPACITY_LEVELS]; 8],
    cursor: usize,
    pub(super) rng_seed: u32,
    pub(super) drift_mist_cooldown: f32,
    pub(super) spray_cooldown: f32,
    pub(super) front_spray_cooldown: f32,
    pub(super) dry_smoke_cooldown: f32,
    pub(super) dry_smoke_heat: f32,
    pub(super) dirt_cooldown: f32,
}

impl ParticlePool {
    fn next_slot(&mut self) -> usize {
        let idx = self.cursor;
        self.cursor = (self.cursor + 1) % MAX_SMOKE_PUFFS;
        idx
    }

    #[cfg(test)]
    fn color_for(&self, kind: ParticleKind, bucket: u8) -> [f32; 4] {
        self.color_table[kind.table_index()][bucket as usize]
    }

    /// Returns the number of currently active (visible) particles.
    pub fn active_count(&self) -> usize {
        self.puffs.iter().filter(|p| p.age < p.max_age).count()
    }

    #[cfg(test)]
    pub(super) fn count_active_matching(&self, pred: impl Fn(&SmokePuff) -> bool) -> usize {
        self.puffs
            .iter()
            .filter(|p| p.age < p.max_age && pred(p))
            .count()
    }
}

/// Spawns the vapor and dirt batched mesh entities and inserts [`ParticlePool`].
pub(crate) fn spawn_particles(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
) {
    let wet_mist_tex = images.add(crate::textures::generate_wet_mist_texture(96));
    let vapor_mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: Some(wet_mist_tex.clone()),
        alpha_mode: AlphaMode::Blend,
        double_sided: true,
        cull_mode: None,
        unlit: true,
        ..default()
    });
    let dirt_mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: Some(wet_mist_tex),
        alpha_mode: AlphaMode::Blend,
        double_sided: true,
        cull_mode: None,
        perceptual_roughness: 1.0,
        ..default()
    });

    let vapor_batch = DynamicBatchMesh::spawn(commands, meshes, vapor_mat, true, true);
    let dirt_batch = DynamicBatchMesh::spawn(commands, meshes, dirt_mat, true, true);
    let puffs = vec![
        SmokePuff {
            age: 1.0,
            max_age: 0.65,
            pos: Vec3::ZERO,
            velocity: Vec3::ZERO,
            yaw: 0.0,
            len: 2.0,
            width: 0.8,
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
        };
        MAX_SMOKE_PUFFS
    ];

    commands.insert_resource(ParticlePool {
        puffs,
        vapor_batch,
        dirt_batch,
        color_table: build_particle_color_table(),
        cursor: 0,
        rng_seed: 0x9E37_79B9,
        drift_mist_cooldown: 0.0,
        spray_cooldown: 0.0,
        front_spray_cooldown: 0.0,
        dry_smoke_cooldown: 0.0,
        dry_smoke_heat: 0.0,
        dirt_cooldown: 0.0,
    });
}

fn rebuild_particle_batches(
    pool: &mut ParticlePool,
    meshes: &mut Assets<Mesh>,
    vis_query: &mut Query<&mut Visibility>,
    vapor_dirty: bool,
    dirt_dirty: bool,
) {
    let cursor = pool.cursor;
    let color_table = pool.color_table;
    let puffs = &pool.puffs;
    if vapor_dirty {
        pool.vapor_batch
            .rebuild(meshes, vis_query, |bufs: &mut BatchBuffers| {
                for offset in 0..MAX_SMOKE_PUFFS {
                    let puff = &puffs[(cursor + offset) % MAX_SMOKE_PUFFS];
                    if puff.age < puff.max_age && puff.kind != ParticleKind::Dirt {
                        let color =
                            color_table[puff.kind.table_index()][puff.opacity_bucket as usize];
                        push_particle_quad(bufs, puff, color);
                    }
                }
            });
    }
    if dirt_dirty {
        pool.dirt_batch
            .rebuild(meshes, vis_query, |bufs: &mut BatchBuffers| {
                for offset in 0..MAX_SMOKE_PUFFS {
                    let puff = &puffs[(cursor + offset) % MAX_SMOKE_PUFFS];
                    if puff.age < puff.max_age && puff.kind == ParticleKind::Dirt {
                        let color =
                            color_table[puff.kind.table_index()][puff.opacity_bucket as usize];
                        push_particle_quad(bufs, puff, color);
                    }
                }
            });
    }
}

/// Animates active vapor/dirt sheets, emits new particles, and rebuilds dirty mesh batches.
pub fn update_particles_for_profile(
    dt: f32,
    car: &CarState,
    params: &CarParams,
    track: &Track,
    profile: &AtmosphereProfile,
    pool: &mut ParticlePool,
    meshes: &mut Assets<Mesh>,
    vis_query: &mut Query<&mut Visibility>,
) {
    let (mut vapor_dirty, mut dirt_dirty) = animate_particles(dt, &mut pool.puffs);

    if car.vel.length() >= 3.0 {
        pool.dirt_cooldown -= dt;
        pool.spray_cooldown -= dt;
        pool.drift_mist_cooldown -= dt;
        pool.front_spray_cooldown -= dt;
        pool.dry_smoke_cooldown -= dt;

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

        dirt_dirty |= emit_dirt_particles(car, &sample, pool);
        match profile.tire_vfx {
            crate::atmosphere::TireVfxMode::WetSpray => {
                vapor_dirty |= emit_high_speed_spray(car, &sample, pool);
                vapor_dirty |= emit_drift_mist(car, &sample, pool);
                vapor_dirty |= emit_front_spray(car, &sample, pool);
            }
            crate::atmosphere::TireVfxMode::DrySmoke => {
                vapor_dirty |= emit_dry_tire_smoke(dt, car, &sample, pool);
            }
        }
    }

    if vapor_dirty || dirt_dirty {
        rebuild_particle_batches(pool, meshes, vis_query, vapor_dirty, dirt_dirty);
    }
}

/// Bevy system synchronizing wet spray, dry tire smoke, and dirt particles.
pub fn sync_particles_system(
    time: Res<Time>,
    session: Res<SimSessionResource>,
    visual: Res<VisualSyncState>,
    atmosphere: Option<Res<ActiveAtmosphere>>,
    mut pool: ResMut<ParticlePool>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut vis_query: Query<&mut Visibility>,
) {
    let preset = atmosphere.map_or(AtmospherePreset::NightRain, |a| a.0);
    let profile = AtmosphereProfile::for_preset(preset);
    let car = visual.display_car.as_ref().unwrap_or(&session.0.car);
    update_particles_for_profile(
        time.delta_secs().min(0.05),
        car,
        &session.0.params,
        &session.0.track,
        &profile,
        &mut pool,
        &mut meshes,
        &mut vis_query,
    );
}

/// Observer hiding all active particles and resetting cooldowns on [`ClearEffects`].
pub(crate) fn on_clear_particles(
    _event: On<ClearEffects>,
    pool: Option<ResMut<ParticlePool>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut vis_query: Query<&mut Visibility>,
) {
    let Some(mut pool) = pool else {
        return;
    };
    pool.cursor = 0;
    pool.drift_mist_cooldown = 0.0;
    pool.spray_cooldown = 0.0;
    pool.front_spray_cooldown = 0.0;
    pool.dry_smoke_cooldown = 0.0;
    pool.dry_smoke_heat = 0.0;
    pool.dirt_cooldown = 0.0;
    for p in &mut pool.puffs {
        p.age = p.max_age;
    }
    pool.vapor_batch.clear(&mut meshes, &mut vis_query);
    pool.dirt_batch.clear(&mut meshes, &mut vis_query);
}

#[cfg(test)]
mod tests;
