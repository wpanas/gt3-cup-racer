//! Pooled smoke and spray particle components, spawning, and update system.

mod dry_smoke;
mod emitters;

use bevy::{
    light::{NotShadowCaster, NotShadowReceiver},
    prelude::*,
};
use sim::{AtmospherePreset, CarParams, CarState, Track};

use crate::{
    SimSessionResource, VisualSyncState,
    atmosphere::{ActiveAtmosphere, AtmosphereProfile},
};

use super::ClearEffects;
use dry_smoke::emit_dry_tire_smoke;
use emitters::{
    WheelSample, animate_particles, build_dirt_palette, build_particle_mist_mesh,
    build_unlit_palette, emit_dirt_particles, emit_drift_mist, emit_front_spray,
    emit_high_speed_spray,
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
    dry_smoke_core_palette: Vec<Handle<StandardMaterial>>,
    dry_smoke_plume_palette: Vec<Handle<StandardMaterial>>,
    dry_smoke_wisp_palette: Vec<Handle<StandardMaterial>>,
    dirt_palette: Vec<Handle<StandardMaterial>>,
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
    fn palette_for(&self, kind: ParticleKind) -> &[Handle<StandardMaterial>] {
        match kind {
            ParticleKind::Spray => &self.spray_palette,
            ParticleKind::DriftMist => &self.drift_mist_palette,
            ParticleKind::DriftMistBrake => &self.drift_mist_brake_palette,
            ParticleKind::FrontSpray => &self.front_spray_palette,
            ParticleKind::DrySmokeCore => &self.dry_smoke_core_palette,
            ParticleKind::DrySmokePlume => &self.dry_smoke_plume_palette,
            ParticleKind::DrySmokeWisp => &self.dry_smoke_wisp_palette,
            ParticleKind::Dirt => &self.dirt_palette,
        }
    }

    fn next_entity(&mut self) -> Entity {
        let e = self.entities[self.cursor];
        self.cursor = (self.cursor + 1) % MAX_SMOKE_PUFFS;
        e
    }
}

fn spawn_particle_entities(
    commands: &mut Commands,
    mist_mesh: &Handle<Mesh>,
    default_mat: &Handle<StandardMaterial>,
) -> Vec<Entity> {
    (0..MAX_SMOKE_PUFFS)
        .map(|_| {
            commands
                .spawn((
                    crate::TrackSceneEntity,
                    crate::perf::PerfCategory::Effects,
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
                    MeshMaterial3d(default_mat.clone()),
                    Transform::default(),
                    Visibility::Hidden,
                    NotShadowCaster,
                    NotShadowReceiver,
                ))
                .id()
        })
        .collect()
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
        [0.80, 0.90, 1.0],
        0.24,
        [0.10, 0.16, 0.26],
    );
    let drift_mist_palette = build_unlit_palette(
        materials,
        &wet_mist_tex,
        [0.82, 0.91, 1.0],
        0.26,
        [0.10, 0.17, 0.28],
    );
    let drift_mist_brake_palette = build_unlit_palette(
        materials,
        &wet_mist_tex,
        [0.92, 0.68, 0.74],
        0.28,
        [0.28, 0.08, 0.10],
    );
    let front_spray_palette = build_unlit_palette(
        materials,
        &wet_mist_tex,
        [0.82, 0.91, 1.0],
        0.20,
        [0.08, 0.13, 0.22],
    );
    let dry_smoke_core_palette = build_unlit_palette(
        materials,
        &wet_mist_tex,
        [0.98, 0.94, 0.86],
        0.34,
        [0.32, 0.26, 0.16],
    );
    let dry_smoke_plume_palette = build_unlit_palette(
        materials,
        &wet_mist_tex,
        [0.96, 0.84, 0.66],
        0.22,
        [0.24, 0.16, 0.08],
    );
    let dry_smoke_wisp_palette = build_unlit_palette(
        materials,
        &wet_mist_tex,
        [0.94, 0.78, 0.56],
        0.14,
        [0.18, 0.11, 0.05],
    );
    let dirt_palette = build_dirt_palette(materials, &wet_mist_tex);

    let mist_mesh = meshes.add(build_particle_mist_mesh());
    let entities = spawn_particle_entities(commands, &mist_mesh, &spray_palette[0]);

    commands.insert_resource(ParticlePool {
        entities,
        spray_palette,
        drift_mist_palette,
        drift_mist_brake_palette,
        front_spray_palette,
        dry_smoke_core_palette,
        dry_smoke_plume_palette,
        dry_smoke_wisp_palette,
        dirt_palette,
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

/// Animates active vapor/dirt sheets and emits new particles based on `profile` and car state.
pub fn update_particles_for_profile(
    dt: f32,
    car: &CarState,
    params: &CarParams,
    track: &Track,
    profile: &AtmosphereProfile,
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

    emit_dirt_particles(car, &sample, pool, smoke_query);
    match profile.tire_vfx {
        crate::atmosphere::TireVfxMode::WetSpray => {
            emit_high_speed_spray(car, &sample, pool, smoke_query);
            emit_drift_mist(car, &sample, pool, smoke_query);
            emit_front_spray(car, &sample, pool, smoke_query);
        }
        crate::atmosphere::TireVfxMode::DrySmoke => {
            emit_dry_tire_smoke(dt, car, &sample, pool, smoke_query);
        }
    }
}

/// Bevy system synchronizing wet spray, dry tire smoke, and dirt particles.
pub fn sync_particles_system(
    time: Res<Time>,
    session: Res<SimSessionResource>,
    visual: Res<VisualSyncState>,
    atmosphere: Option<Res<ActiveAtmosphere>>,
    mut pool: ResMut<ParticlePool>,
    mut smoke_query: Query<(
        &mut Transform,
        &mut Visibility,
        &mut SmokePuff,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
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
    pool.dry_smoke_cooldown = 0.0;
    pool.dry_smoke_heat = 0.0;
    pool.dirt_cooldown = 0.0;
    for &e in &pool.entities {
        if let Ok((mut v, mut p)) = smoke_query.get_mut(e) {
            *v = Visibility::Hidden;
            p.age = p.max_age;
        }
    }
}

#[cfg(test)]
mod tests;
