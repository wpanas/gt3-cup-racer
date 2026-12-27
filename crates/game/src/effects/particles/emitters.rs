//! Wheel-surface emitters and dynamic quad builder for tire smoke, wet spray, and dirt puffs.

use bevy::prelude::*;
use sim::{CarState, SurfaceType};

use super::super::ring_mesh::{BatchBuffers, next_rand_unit};
use super::{ParticleKind, ParticlePool, SMOKE_OPACITY_LEVELS, SmokePuff};

const KIND_PALETTE_SPECS: [([f32; 3], f32); 8] = [
    ([0.80, 0.90, 1.0], 0.24),  // Spray
    ([0.82, 0.91, 1.0], 0.26),  // DriftMist
    ([0.92, 0.68, 0.74], 0.28), // DriftMistBrake
    ([0.82, 0.91, 1.0], 0.20),  // FrontSpray
    ([0.98, 0.94, 0.86], 0.34), // DrySmokeCore
    ([0.96, 0.84, 0.66], 0.22), // DrySmokePlume
    ([0.94, 0.78, 0.56], 0.14), // DrySmokeWisp
    ([0.56, 0.45, 0.32], 0.26), // Dirt
];

pub(super) fn build_particle_color_table() -> [[[f32; 4]; SMOKE_OPACITY_LEVELS]; 8] {
    let mut table = [[[0.0; 4]; SMOKE_OPACITY_LEVELS]; 8];
    for (k, &(rgb, max_alpha)) in KIND_PALETTE_SPECS.iter().enumerate() {
        for (b, slot) in table[k].iter_mut().enumerate() {
            let alpha = ((b as f32 + 1.0) / SMOKE_OPACITY_LEVELS as f32) * max_alpha;
            *slot = Color::srgba(rgb[0], rgb[1], rgb[2], alpha)
                .to_linear()
                .to_f32_array();
        }
    }
    table
}

pub(super) fn push_particle_quad(bufs: &mut BatchBuffers, puff: &SmokePuff, color: [f32; 4]) {
    let (s, c) = puff.yaw.sin_cos();
    let half_l = puff.len * 0.5;
    let half_w = puff.width * 0.5;
    let ax_x = c * half_l;
    let ax_z = -s * half_l;
    let az_x = s * half_w;
    let az_z = c * half_w;
    let p = puff.pos;
    let base = bufs.positions.len() as u32;

    bufs.positions.extend([
        [p.x - ax_x - az_x, p.y, p.z - ax_z - az_z],
        [p.x + ax_x - az_x, p.y, p.z + ax_z - az_z],
        [p.x - ax_x + az_x, p.y, p.z - ax_z + az_z],
        [p.x + ax_x + az_x, p.y, p.z + ax_z + az_z],
    ]);
    bufs.normals.extend([[0.0, 1.0, 0.0]; 4]);
    if let Some(uvs) = &mut bufs.uvs {
        uvs.extend([[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]]);
    }
    if let Some(colors) = &mut bufs.colors {
        colors.extend([color; 4]);
    }
    bufs.indices
        .extend([base, base + 2, base + 1, base + 1, base + 2, base + 3]);
}

pub(super) struct WheelSample {
    pub(super) wheels: [Vec2; 4],
    pub(super) surfaces: [SurfaceType; 4],
    pub(super) elevations: [f32; 4],
    pub(super) move_angle: f32,
    pub(super) car_fwd: Vec2,
    pub(super) car_right: Vec2,
}

pub(super) struct ParticleSpec {
    pub(super) pos: Vec3,
    pub(super) velocity: Vec3,
    pub(super) yaw: f32,
    pub(super) max_age: f32,
    pub(super) start_len: f32,
    pub(super) end_len: f32,
    pub(super) start_width: f32,
    pub(super) end_width: f32,
    pub(super) drag: f32,
    pub(super) lift: f32,
    pub(super) fade_in_frac: f32,
    pub(super) peak_opacity: f32,
    pub(super) kind: ParticleKind,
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

pub(super) fn emit_particle(pool: &mut ParticlePool, spec: ParticleSpec) {
    let idx = pool.next_slot();
    let initial_bucket = compute_opacity_bucket(0.0, spec.fade_in_frac, spec.peak_opacity);
    pool.puffs[idx] = SmokePuff {
        age: 0.0,
        max_age: spec.max_age,
        pos: spec.pos,
        velocity: spec.velocity,
        yaw: spec.yaw,
        len: spec.start_len,
        width: spec.start_width,
        start_len: spec.start_len,
        end_len: spec.end_len,
        start_width: spec.start_width,
        end_width: spec.end_width,
        drag: spec.drag,
        lift: spec.lift,
        fade_in_frac: spec.fade_in_frac,
        peak_opacity: spec.peak_opacity,
        opacity_bucket: initial_bucket,
        kind: spec.kind,
    };
}

pub(super) fn animate_particles(dt: f32, puffs: &mut [SmokePuff]) -> (bool, bool) {
    let mut vapor_dirty = false;
    let mut dirt_dirty = false;
    for puff in puffs.iter_mut() {
        if puff.age >= puff.max_age {
            continue;
        }
        if puff.kind == ParticleKind::Dirt {
            dirt_dirty = true;
        } else {
            vapor_dirty = true;
        }
        puff.age += dt;
        let progress = (puff.age / puff.max_age).clamp(0.0, 1.0);
        if progress >= 1.0 {
            continue;
        }
        let drag_factor = (1.0 - puff.drag * dt).max(0.0);
        puff.velocity.x *= drag_factor;
        puff.velocity.z *= drag_factor;
        puff.velocity.y += (puff.lift - puff.velocity.y) * 2.5 * dt;
        puff.pos += puff.velocity * dt;
        if puff.pos.y < 0.10 {
            puff.pos.y = 0.10;
        }

        let ease = 1.0 - (1.0 - progress).powi(2);
        puff.len = puff.start_len + (puff.end_len - puff.start_len) * ease;
        puff.width = puff.start_width + (puff.end_width - puff.start_width) * ease;
        puff.opacity_bucket =
            compute_opacity_bucket(progress, puff.fade_in_frac, puff.peak_opacity);
    }
    (vapor_dirty, dirt_dirty)
}

pub(super) fn emit_dirt_particles(
    car: &CarState,
    sample: &WheelSample,
    pool: &mut ParticlePool,
) -> bool {
    let any_rear_offtrack = !sample.surfaces[2].is_paved() || !sample.surfaces[3].is_paved();
    if pool.dirt_cooldown > 0.0 || !any_rear_offtrack || car.vel.length() <= 5.0 {
        return false;
    }
    pool.dirt_cooldown = 0.024;
    let mut emitted = false;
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
        emitted = true;
    }
    emitted
}

pub(super) fn emit_high_speed_spray(
    car: &CarState,
    sample: &WheelSample,
    pool: &mut ParticlePool,
) -> bool {
    if pool.spray_cooldown > 0.0 || car.speed_kmh <= 55.0 {
        return false;
    }
    pool.spray_cooldown = 0.015;
    let speed_norm = ((car.speed_kmh - 55.0) / 145.0).clamp(0.0, 1.0);
    let mut emitted = false;
    for wi in [2usize, 3] {
        if !sample.surfaces[wi].is_paved() {
            continue;
        }
        let side_sign = if wi == 2 { -1.0f32 } else { 1.0 };
        let wpos = sample.wheels[wi] - sample.car_fwd * 0.90;
        let jx = (next_rand_unit(&mut pool.rng_seed) - 0.5) * 1.1;
        let jz = (next_rand_unit(&mut pool.rng_seed) - 0.5) * 1.1;
        let fan_out = sample.car_right * (side_sign * (0.9 + 1.4 * speed_norm));
        let vel = Vec3::new(
            car.vel.x * 0.42 - sample.car_fwd.x * (3.8 + 1.8 * speed_norm) + fan_out.x + jx,
            0.55 + 0.35 * speed_norm,
            car.vel.y * 0.42 - sample.car_fwd.y * (3.8 + 1.8 * speed_norm) + fan_out.y + jz,
        );
        emit_particle(
            pool,
            ParticleSpec {
                pos: Vec3::new(wpos.x, sample.elevations[wi] + 0.18, wpos.y),
                velocity: vel,
                yaw: sample.move_angle,
                max_age: 0.44 + 0.18 * speed_norm,
                start_len: 2.6 + 0.6 * speed_norm,
                end_len: 5.4 + 2.2 * speed_norm,
                start_width: 0.95 + 0.25 * speed_norm,
                end_width: 2.35 + 1.15 * speed_norm,
                drag: 2.3,
                lift: 0.32 + 0.22 * speed_norm,
                fade_in_frac: 0.16,
                peak_opacity: 0.72 + 0.28 * speed_norm,
                kind: ParticleKind::Spray,
            },
        );
        emitted = true;
    }

    if sample.surfaces[2].is_paved() && sample.surfaces[3].is_paved() && speed_norm > 0.15 {
        let mid_rear = sample.wheels[2].midpoint(sample.wheels[3]) - sample.car_fwd * 1.15;
        let mid_elev = f32::midpoint(sample.elevations[2], sample.elevations[3]);
        let jx = (next_rand_unit(&mut pool.rng_seed) - 0.5) * 0.9;
        let jz = (next_rand_unit(&mut pool.rng_seed) - 0.5) * 0.9;
        emit_particle(
            pool,
            ParticleSpec {
                pos: Vec3::new(mid_rear.x, mid_elev + 0.22, mid_rear.y),
                velocity: Vec3::new(
                    car.vel.x * 0.38 - sample.car_fwd.x * (4.2 + 2.0 * speed_norm) + jx,
                    0.65 + 0.45 * speed_norm,
                    car.vel.y * 0.38 - sample.car_fwd.y * (4.2 + 2.0 * speed_norm) + jz,
                ),
                yaw: sample.move_angle,
                max_age: 0.48 + 0.18 * speed_norm,
                start_len: 2.8 + 0.6 * speed_norm,
                end_len: 6.0 + 2.4 * speed_norm,
                start_width: 1.45 + 0.35 * speed_norm,
                end_width: 3.1 + 1.4 * speed_norm,
                drag: 2.2,
                lift: 0.40 + 0.25 * speed_norm,
                fade_in_frac: 0.18,
                peak_opacity: 0.68 + 0.28 * speed_norm,
                kind: ParticleKind::Spray,
            },
        );
        emitted = true;
    }
    emitted
}

pub(super) fn emit_drift_mist(
    car: &CarState,
    sample: &WheelSample,
    pool: &mut ParticlePool,
) -> bool {
    if pool.drift_mist_cooldown > 0.0 || car.rear_slip <= 0.70 || car.vel.length() <= 6.0 {
        return false;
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

    let mut emitted = false;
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
        emitted = true;
    }
    emitted
}

pub(super) fn emit_front_spray(
    car: &CarState,
    sample: &WheelSample,
    pool: &mut ParticlePool,
) -> bool {
    if pool.front_spray_cooldown > 0.0 || car.front_slip <= 0.65 || car.vel.length() <= 8.0 {
        return false;
    }
    pool.front_spray_cooldown = 0.022;
    let front_intensity = ((car.front_slip - 0.65) / 0.85).clamp(0.0, 1.0);
    let mut emitted = false;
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
        emitted = true;
    }
    emitted
}
