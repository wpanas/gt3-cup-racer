//! Multi-layered dry tire smoke emitter for sunlit dry-tarmac conditions.

use bevy::prelude::*;
use sim::CarState;

use super::super::ring_mesh::next_rand_unit;
use super::emitters::{ParticleSpec, WheelSample, emit_particle};
use super::{ParticleKind, ParticlePool, SmokePuff};

fn emit_dry_wheel_cluster(
    wi: usize,
    intensity: f32,
    car: &CarState,
    sample: &WheelSample,
    flow_xz: Vec2,
    flow_yaw: f32,
    pool: &mut ParticlePool,
    smoke_query: &mut Query<(
        &mut Transform,
        &mut Visibility,
        &mut SmokePuff,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
) {
    let base_pos = sample.wheels[wi] - sample.car_fwd * 0.35;
    let elev = sample.elevations[wi];

    // 1. Dense core right behind the tire contact patch.
    let core_jx = (next_rand_unit(&mut pool.rng_seed) - 0.5) * 0.45;
    let core_jz = (next_rand_unit(&mut pool.rng_seed) - 0.5) * 0.45;
    let core_yaw = flow_yaw + (next_rand_unit(&mut pool.rng_seed) - 0.5) * 0.35;
    emit_particle(
        pool,
        smoke_query,
        ParticleSpec {
            pos: Vec3::new(base_pos.x, elev + 0.16, base_pos.y),
            velocity: Vec3::new(flow_xz.x * 0.65 + core_jx, 0.35, flow_xz.y * 0.65 + core_jz),
            yaw: core_yaw,
            max_age: 0.55 + 0.20 * intensity,
            start_len: 0.7 + 0.2 * intensity,
            end_len: 2.4 + 0.4 * intensity,
            start_width: 0.7 + 0.15 * intensity,
            end_width: 2.2 + 0.4 * intensity,
            drag: 2.3,
            lift: 0.35,
            fade_in_frac: 0.12,
            peak_opacity: 0.30 + 0.70 * intensity,
            kind: ParticleKind::DrySmokeCore,
        },
    );

    // 2. Wide billowing outer plume sheets for volumetric overlap.
    let lat_off = (next_rand_unit(&mut pool.rng_seed) - 0.5) * 0.65;
    let plume_pos = base_pos + sample.car_right * lat_off;
    let plume_y = elev + 0.15 + next_rand_unit(&mut pool.rng_seed) * 0.30;
    let plume_jx = (next_rand_unit(&mut pool.rng_seed) - 0.5) * 1.1;
    let plume_jz = (next_rand_unit(&mut pool.rng_seed) - 0.5) * 1.1;
    let plume_yaw = flow_yaw + (next_rand_unit(&mut pool.rng_seed) - 0.5) * 1.4;
    let plume_age = 0.95 + next_rand_unit(&mut pool.rng_seed) * 0.40;
    emit_particle(
        pool,
        smoke_query,
        ParticleSpec {
            pos: Vec3::new(plume_pos.x, plume_y, plume_pos.y),
            velocity: Vec3::new(
                car.vel.x * 0.22 + flow_xz.x * 0.45 + plume_jx,
                0.55 + 0.25 * intensity,
                car.vel.y * 0.22 + flow_xz.y * 0.45 + plume_jz,
            ),
            yaw: plume_yaw,
            max_age: plume_age,
            start_len: 1.2 + 0.3 * intensity,
            end_len: 4.8 + 0.8 * intensity,
            start_width: 1.2 + 0.3 * intensity,
            end_width: 4.6 + 0.7 * intensity,
            drag: 1.35,
            lift: 0.55,
            fade_in_frac: 0.18,
            peak_opacity: 0.22 + 0.78 * intensity,
            kind: ParticleKind::DrySmokePlume,
        },
    );

    if intensity <= 0.25 {
        return;
    }

    // 3. Rising sunlit warm-amber wisp trails.
    let wisp_y = elev + 0.35 + next_rand_unit(&mut pool.rng_seed) * 0.50;
    let wisp_jx = (next_rand_unit(&mut pool.rng_seed) - 0.5) * 1.3;
    let wisp_jz = (next_rand_unit(&mut pool.rng_seed) - 0.5) * 1.3;
    let wisp_vy = 0.95 + next_rand_unit(&mut pool.rng_seed) * 0.45;
    let wisp_yaw = flow_yaw + (next_rand_unit(&mut pool.rng_seed) - 0.5) * 2.1;
    let wisp_age = 1.10 + next_rand_unit(&mut pool.rng_seed) * 0.40;
    let wisp_lift = 0.90 + next_rand_unit(&mut pool.rng_seed) * 0.50;
    emit_particle(
        pool,
        smoke_query,
        ParticleSpec {
            pos: Vec3::new(plume_pos.x, wisp_y, plume_pos.y),
            velocity: Vec3::new(
                flow_xz.x * 0.30 + wisp_jx,
                wisp_vy,
                flow_xz.y * 0.30 + wisp_jz,
            ),
            yaw: wisp_yaw,
            max_age: wisp_age,
            start_len: 1.6 + 0.3 * intensity,
            end_len: 5.8 + 0.8 * intensity,
            start_width: 1.5 + 0.3 * intensity,
            end_width: 5.6 + 0.8 * intensity,
            drag: 1.05,
            lift: wisp_lift,
            fade_in_frac: 0.22,
            peak_opacity: 0.18 + 0.82 * intensity,
            kind: ParticleKind::DrySmokeWisp,
        },
    );
}

const DRY_REAR_SLIP_THRESHOLD: f32 = 1.08;
const DRY_REAR_ANGLE_MIN: f32 = 0.16;
const DRY_FRONT_SLIP_THRESHOLD: f32 = 1.38;
const DRY_SMOKE_HEAT_THRESHOLD: f32 = 0.35;

pub(super) fn emit_dry_tire_smoke(
    dt: f32,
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
    let rear_active = car.rear_slip > DRY_REAR_SLIP_THRESHOLD
        && car.vel.length() > 6.0
        && (car.rear_slip_angle.abs() > DRY_REAR_ANGLE_MIN || car.speed_kmh < 60.0);
    let front_active = car.front_slip > DRY_FRONT_SLIP_THRESHOLD && car.vel.length() > 8.0;

    if rear_active || front_active {
        pool.dry_smoke_heat = (pool.dry_smoke_heat + dt * 5.5).min(1.0);
    } else {
        pool.dry_smoke_heat = (pool.dry_smoke_heat - dt * 6.0).max(0.0);
    }

    if pool.dry_smoke_heat < DRY_SMOKE_HEAT_THRESHOLD
        || pool.dry_smoke_cooldown > 0.0
        || (!rear_active && !front_active)
    {
        return;
    }
    pool.dry_smoke_cooldown = 0.022;
    let heat_scale = ((pool.dry_smoke_heat - DRY_SMOKE_HEAT_THRESHOLD)
        / (1.0 - DRY_SMOKE_HEAT_THRESHOLD))
        .clamp(0.0, 1.0);

    let lat_speed = car.vel.dot(sample.car_right);
    let slide_out = if lat_speed.abs() > 0.5 {
        sample.car_right * lat_speed.signum()
    } else {
        sample.car_right * car.rear_slip_angle.signum()
    };

    if rear_active {
        let intensity =
            (((car.rear_slip - DRY_REAR_SLIP_THRESHOLD) / 0.65).clamp(0.0, 1.0)) * heat_scale;
        let flow_xz = car.vel * 0.35 + slide_out * (1.2 + 2.0 * intensity)
            - sample.car_fwd * (1.4 + 1.2 * intensity);
        let flow_yaw = if flow_xz.length_squared() > 0.04 {
            (-flow_xz.y).atan2(flow_xz.x)
        } else {
            sample.move_angle
        };
        for wi in [2usize, 3] {
            if sample.surfaces[wi].is_paved() {
                emit_dry_wheel_cluster(
                    wi,
                    intensity,
                    car,
                    sample,
                    flow_xz,
                    flow_yaw,
                    pool,
                    smoke_query,
                );
            }
        }
    }

    if front_active {
        let intensity =
            (((car.front_slip - DRY_FRONT_SLIP_THRESHOLD) / 0.65).clamp(0.0, 1.0)) * heat_scale;
        let flow_xz = car.vel * 0.30 - sample.car_fwd * 1.8;
        for wi in [0usize, 1] {
            if sample.surfaces[wi].is_paved() {
                emit_dry_wheel_cluster(
                    wi,
                    intensity,
                    car,
                    sample,
                    flow_xz,
                    sample.move_angle,
                    pool,
                    smoke_query,
                );
            }
        }
    }
}
