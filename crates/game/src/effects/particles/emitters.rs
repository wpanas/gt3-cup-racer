//! Wheel-surface emitters for tire smoke, wet spray, and off-track dirt puffs.

use bevy::prelude::*;
use sim::{CarState, SurfaceType};

use super::super::ring_mesh::next_rand_unit;
use super::{ParticleKind, ParticlePool, SMOKE_OPACITY_LEVELS, SmokePuff};

pub(super) struct WheelSample {
    pub(super) wheels: [Vec2; 4],
    pub(super) surfaces: [SurfaceType; 4],
    pub(super) elevations: [f32; 4],
    pub(super) move_angle: f32,
    pub(super) car_fwd: Vec2,
    pub(super) car_right: Vec2,
}

struct ParticleSpec {
    pos: Vec3,
    velocity: Vec3,
    yaw: f32,
    max_age: f32,
    start_len: f32,
    end_len: f32,
    start_width: f32,
    end_width: f32,
    drag: f32,
    lift: f32,
    fade_in_frac: f32,
    peak_opacity: f32,
    kind: ParticleKind,
}

#[inline]
pub(super) fn compute_opacity_bucket(progress: f32, fade_in_frac: f32, peak_opacity: f32) -> u8 {
    let fade_in = if fade_in_frac > 0.001 {
        (progress / fade_in_frac).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let fade_out_t = if progress > fade_in_frac {
        ((progress - fade_in_frac) / (1.0 - fade_in_frac).max(0.001)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let fade_out = (1.0 - fade_out_t).powf(1.45);
    let alpha_norm = (fade_in * fade_out * peak_opacity).clamp(0.0, 1.0);
    (alpha_norm * (SMOKE_OPACITY_LEVELS as f32 - 0.001))
        .clamp(0.0, (SMOKE_OPACITY_LEVELS - 1) as f32) as u8
}

fn emit_particle(
    pool: &mut ParticlePool,
    smoke_query: &mut Query<(
        &mut Transform,
        &mut Visibility,
        &mut SmokePuff,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
    spec: ParticleSpec,
) {
    let e = pool.next_entity();
    let initial_bucket = compute_opacity_bucket(0.0, spec.fade_in_frac, spec.peak_opacity);
    let initial_mat = pool.palette_for(spec.kind)[initial_bucket as usize].clone();
    if let Ok((mut tf, mut vis, mut puff, mut mat_handle)) = smoke_query.get_mut(e) {
        tf.translation = spec.pos;
        tf.rotation = Quat::from_rotation_y(spec.yaw);
        tf.scale = Vec3::new(spec.start_len, 1.0, spec.start_width);
        puff.age = 0.0;
        puff.max_age = spec.max_age;
        puff.velocity = spec.velocity;
        puff.yaw = spec.yaw;
        puff.start_len = spec.start_len;
        puff.end_len = spec.end_len;
        puff.start_width = spec.start_width;
        puff.end_width = spec.end_width;
        puff.drag = spec.drag;
        puff.lift = spec.lift;
        puff.fade_in_frac = spec.fade_in_frac;
        puff.peak_opacity = spec.peak_opacity;
        puff.opacity_bucket = initial_bucket;
        puff.kind = spec.kind;
        mat_handle.0 = initial_mat;
        *vis = Visibility::Inherited;
    }
}

pub(super) fn emit_dirt_particles(
    car: &CarState,
    sample: &WheelSample,
    pool: &mut ParticlePool,
    smoke_query: &mut Query<(
        &mut Transform,
        &mut Visibility,
        &mut SmokePuff,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
) {
    let any_rear_offtrack = !sample.surfaces[2].is_paved() || !sample.surfaces[3].is_paved();
    if pool.dirt_cooldown > 0.0 || !any_rear_offtrack || car.vel.length() <= 5.0 {
        return;
    }
    pool.dirt_cooldown = 0.024;
    for wi in [2usize, 3] {
        if sample.surfaces[wi].is_paved() {
            continue;
        }
        let wpos = sample.wheels[wi] - sample.car_fwd * 0.45;
        let jx = (next_rand_unit(&mut pool.rng_seed) - 0.5) * 0.5;
        let jz = (next_rand_unit(&mut pool.rng_seed) - 0.5) * 0.5;
        let vel = Vec3::new(
            car.vel.x * 0.25 - sample.car_fwd.x * 2.5 + jx,
            0.45,
            car.vel.y * 0.25 - sample.car_fwd.y * 2.5 + jz,
        );
        emit_particle(
            pool,
            smoke_query,
            ParticleSpec {
                pos: Vec3::new(wpos.x, sample.elevations[wi] + 0.16, wpos.y),
                velocity: vel,
                yaw: sample.move_angle,
                max_age: 0.42,
                start_len: 1.7,
                end_len: 3.2,
                start_width: 0.85,
                end_width: 1.85,
                drag: 2.4,
                lift: 0.20,
                fade_in_frac: 0.18,
                peak_opacity: 0.90,
                kind: ParticleKind::Dirt,
            },
        );
    }
}

pub(super) fn emit_high_speed_spray(
    car: &CarState,
    sample: &WheelSample,
    pool: &mut ParticlePool,
    smoke_query: &mut Query<(
        &mut Transform,
        &mut Visibility,
        &mut SmokePuff,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
) {
    if pool.spray_cooldown > 0.0 || car.speed_kmh <= 80.0 {
        return;
    }
    pool.spray_cooldown = 0.020;
    let speed_norm = ((car.speed_kmh - 80.0) / 140.0).clamp(0.0, 1.0);
    for wi in [2usize, 3] {
        if !sample.surfaces[wi].is_paved() {
            continue;
        }
        let wpos = sample.wheels[wi] - sample.car_fwd * 0.85;
        let jx = (next_rand_unit(&mut pool.rng_seed) - 0.5) * 0.8;
        let jz = (next_rand_unit(&mut pool.rng_seed) - 0.5) * 0.8;
        let vel = Vec3::new(
            car.vel.x * 0.45 - sample.car_fwd.x * 3.5 + jx,
            0.35,
            car.vel.y * 0.45 - sample.car_fwd.y * 3.5 + jz,
        );
        emit_particle(
            pool,
            smoke_query,
            ParticleSpec {
                pos: Vec3::new(wpos.x, sample.elevations[wi] + 0.16, wpos.y),
                velocity: vel,
                yaw: sample.move_angle,
                max_age: 0.36 + 0.06 * speed_norm,
                start_len: 2.4,
                end_len: 4.2 + 0.4 * speed_norm,
                start_width: 0.72,
                end_width: 1.45 + 0.20 * speed_norm,
                drag: 2.4,
                lift: 0.15,
                fade_in_frac: 0.18,
                peak_opacity: 0.85,
                kind: ParticleKind::Spray,
            },
        );
    }
}

pub(super) fn emit_drift_mist(
    car: &CarState,
    sample: &WheelSample,
    pool: &mut ParticlePool,
    smoke_query: &mut Query<(
        &mut Transform,
        &mut Visibility,
        &mut SmokePuff,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
) {
    if pool.drift_mist_cooldown > 0.0 || car.rear_slip <= 0.70 || car.vel.length() <= 6.0 {
        return;
    }
    pool.drift_mist_cooldown = 0.016;
    let slip_intensity = ((car.rear_slip - 0.70) / 0.85).clamp(0.0, 1.0);
    let lat_speed = car.vel.dot(sample.car_right);
    let slide_out = if lat_speed.abs() > 0.5 {
        sample.car_right * lat_speed.signum()
    } else {
        sample.car_right * car.rear_slip_angle.signum()
    };
    let flow_xz = car.vel * 0.48 + slide_out * (1.4 + 2.4 * slip_intensity)
        - sample.car_fwd * (1.8 + 1.4 * slip_intensity);
    let flow_yaw = if flow_xz.length_squared() > 0.04 {
        (-flow_xz.y).atan2(flow_xz.x)
    } else {
        sample.move_angle
    };
    let kind = if car.is_braking {
        ParticleKind::DriftMistBrake
    } else {
        ParticleKind::DriftMist
    };

    for wi in [2usize, 3] {
        if !sample.surfaces[wi].is_paved() {
            continue;
        }
        let wpos = sample.wheels[wi] - sample.car_fwd * 0.45 + slide_out * 0.18;
        let jx = (next_rand_unit(&mut pool.rng_seed) - 0.5) * 0.7;
        let jz = (next_rand_unit(&mut pool.rng_seed) - 0.5) * 0.7;
        let jy = next_rand_unit(&mut pool.rng_seed) * 0.10;
        emit_particle(
            pool,
            smoke_query,
            ParticleSpec {
                pos: Vec3::new(wpos.x, sample.elevations[wi] + 0.18 + jy, wpos.y),
                velocity: Vec3::new(flow_xz.x + jx, 0.40 + 0.30 * slip_intensity, flow_xz.y + jz),
                yaw: flow_yaw,
                max_age: 0.48 + 0.16 * slip_intensity,
                start_len: 2.2 + 0.5 * slip_intensity,
                end_len: 3.8 + 1.4 * slip_intensity,
                start_width: 1.05 + 0.45 * slip_intensity,
                end_width: 2.2 + 1.4 * slip_intensity,
                drag: 2.5,
                lift: 0.25,
                fade_in_frac: 0.20,
                peak_opacity: 0.70 + 0.30 * slip_intensity,
                kind,
            },
        );
    }
}

pub(super) fn emit_front_spray(
    car: &CarState,
    sample: &WheelSample,
    pool: &mut ParticlePool,
    smoke_query: &mut Query<(
        &mut Transform,
        &mut Visibility,
        &mut SmokePuff,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
) {
    if pool.front_spray_cooldown > 0.0 || car.front_slip <= 0.65 || car.vel.length() <= 8.0 {
        return;
    }
    pool.front_spray_cooldown = 0.022;
    let front_intensity = ((car.front_slip - 0.65) / 0.85).clamp(0.0, 1.0);
    for wi in [0usize, 1] {
        if !sample.surfaces[wi].is_paved() {
            continue;
        }
        let side_sign = if wi == 0 { -1.0 } else { 1.0 };
        let wpos = sample.wheels[wi] - sample.car_fwd * 0.35;
        let spray_xz = car.vel * 0.38 - sample.car_fwd * 2.5
            + sample.car_right * (side_sign * (1.1 + 0.8 * front_intensity));
        emit_particle(
            pool,
            smoke_query,
            ParticleSpec {
                pos: Vec3::new(wpos.x, sample.elevations[wi] + 0.14, wpos.y),
                velocity: Vec3::new(spray_xz.x, 0.25, spray_xz.y),
                yaw: sample.move_angle,
                max_age: 0.30,
                start_len: 1.6,
                end_len: 2.9 + 0.3 * front_intensity,
                start_width: 0.55,
                end_width: 1.15 + 0.20 * front_intensity,
                drag: 2.6,
                lift: 0.10,
                fade_in_frac: 0.18,
                peak_opacity: 0.75 + 0.25 * front_intensity,
                kind: ParticleKind::FrontSpray,
            },
        );
    }
}
