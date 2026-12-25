//! Wheel-surface emitters for tire smoke, wet spray, and off-track dirt puffs.

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use sim::{CarState, SurfaceType};

use super::super::ring_mesh::next_rand_unit;
use super::{ParticleKind, ParticlePool, SMOKE_OPACITY_LEVELS, SmokePuff};

pub(super) fn build_unlit_palette(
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

pub(super) fn build_dirt_palette(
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

pub(super) fn build_particle_mist_mesh() -> Mesh {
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

pub(super) fn emit_particle(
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

pub(super) fn animate_particles(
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
    if pool.spray_cooldown > 0.0 || car.speed_kmh <= 55.0 {
        return;
    }
    pool.spray_cooldown = 0.015;
    let speed_norm = ((car.speed_kmh - 55.0) / 145.0).clamp(0.0, 1.0);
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
            smoke_query,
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
    }

    if sample.surfaces[2].is_paved() && sample.surfaces[3].is_paved() && speed_norm > 0.15 {
        let mid_rear = sample.wheels[2].midpoint(sample.wheels[3]) - sample.car_fwd * 1.15;
        let mid_elev = f32::midpoint(sample.elevations[2], sample.elevations[3]);
        let jx = (next_rand_unit(&mut pool.rng_seed) - 0.5) * 0.9;
        let jz = (next_rand_unit(&mut pool.rng_seed) - 0.5) * 0.9;
        emit_particle(
            pool,
            smoke_query,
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
