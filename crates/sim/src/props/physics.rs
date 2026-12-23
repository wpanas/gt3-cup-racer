//! Rigid-body ballistic integration and ground-plane bounce for props and debris.

use glam::{Quat, Vec2, Vec3};

use crate::track::Track;

use super::types::{DebrisChunk, DebrisKind, PropKind, PropState, TrackProp};

const GRAVITY: f32 = 15.0;
const AIR_DRAG: f32 = 0.65;
const GROUND_FRICTION: f32 = 5.5;
const ANGULAR_DAMPING_AIR: f32 = 0.85;
const ANGULAR_DAMPING_GROUND: f32 = 6.5;

const GROUND_CONTACT_TOLERANCE: f32 = 0.02;
const BOUNCE_SPEED_THRESHOLD: f32 = -1.2;
const BARRIER_RESTITUTION: f32 = 0.45;
const SLEEP_VERTICAL_SPEED: f32 = 0.15;
const SLEEP_HORIZONTAL_SPEED_SQ: f32 = 0.04;
const SLEEP_ANGULAR_SPEED_SQ: f32 = 0.09;

const BRAKE_BOARD_RESTITUTION: f32 = 0.34;
const APEX_BOLLARD_RESTITUTION: f32 = 0.44;
const BOARD_CHUNK_RESTITUTION: f32 = 0.34;
const FOAM_SHARD_RESTITUTION: f32 = 0.38;

pub(crate) struct RigidBody<'a> {
    pub pos: &'a mut Vec3,
    pub vel: &'a mut Vec3,
    pub rot: &'a mut Quat,
    pub ang_vel: &'a mut Vec3,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct BodySpec {
    pub radius: f32,
    pub half_height: f32,
    pub restitution: f32,
}

/// Integrates all active knocked props and puts settled ones to sleep.
pub(crate) fn integrate_props(props: &mut [TrackProp], track: &Track, dt: f32) {
    for prop in props {
        if prop.state != PropState::Knocked || prop.sleeping {
            continue;
        }
        let restitution = match prop.kind {
            PropKind::BrakeBoard => BRAKE_BOARD_RESTITUTION,
            PropKind::ApexBollard => APEX_BOLLARD_RESTITUTION,
        };
        let mut body = RigidBody {
            pos: &mut prop.pos,
            vel: &mut prop.vel,
            rot: &mut prop.rot,
            ang_vel: &mut prop.ang_vel,
        };
        let spec = BodySpec {
            radius: prop.radius,
            half_height: prop.half_height,
            restitution,
        };
        if step_rigid_body(&mut body, spec, track, dt) {
            prop.sleeping = true;
        }
    }
}

/// Ages all debris chunks, integrates awake ones, and puts settled ones to sleep.
pub(crate) fn integrate_chunks(chunks: &mut [DebrisChunk], track: &Track, dt: f32) {
    for chunk in chunks {
        chunk.age += dt;
        if chunk.sleeping {
            continue;
        }
        let restitution = match chunk.kind {
            DebrisKind::BoardChunk => BOARD_CHUNK_RESTITUTION,
            DebrisKind::FoamShard => FOAM_SHARD_RESTITUTION,
        };
        let mut body = RigidBody {
            pos: &mut chunk.pos,
            vel: &mut chunk.vel,
            rot: &mut chunk.rot,
            ang_vel: &mut chunk.ang_vel,
        };
        let spec = BodySpec {
            radius: chunk.radius,
            half_height: chunk.half_extents.y,
            restitution,
        };
        if step_rigid_body(&mut body, spec, track, dt) {
            chunk.sleeping = true;
        }
    }
}

/// Advances a single prop or debris rigid body by `dt` and returns whether it has settled.
pub(crate) fn step_rigid_body(
    body: &mut RigidBody<'_>,
    spec: BodySpec,
    track: &Track,
    dt: f32,
) -> bool {
    body.vel.y -= GRAVITY * dt;
    let drag = (-AIR_DRAG * dt).exp();
    body.vel.x *= drag;
    body.vel.z *= drag;

    *body.pos += *body.vel * dt;
    let ang_mag = body.ang_vel.length();
    if ang_mag > 1e-4 {
        *body.rot = (Quat::from_scaled_axis(*body.ang_vel * dt) * *body.rot).normalize();
    }

    let proj = track.project_point(Vec2::new(body.pos.x, body.pos.z));
    let ground_y = proj.elevation;
    let min_y = ground_y + spec.half_height.min(spec.radius);

    let on_ground = body.pos.y <= min_y + GROUND_CONTACT_TOLERANCE;
    if body.pos.y < min_y {
        body.pos.y = min_y;
        if body.vel.y < BOUNCE_SPEED_THRESHOLD {
            body.vel.y = -body.vel.y * spec.restitution;
            *body.ang_vel += Vec3::new(-body.vel.z * 0.6, 0.0, body.vel.x * 0.6);
        } else {
            body.vel.y = 0.0;
        }
    }

    if on_ground {
        let gf = (-GROUND_FRICTION * dt).exp();
        body.vel.x *= gf;
        body.vel.z *= gf;
        *body.ang_vel *= (-ANGULAR_DAMPING_GROUND * dt).exp();
    } else {
        *body.ang_vel *= (-ANGULAR_DAMPING_AIR * dt).exp();
    }

    resolve_barrier_ricochet(body, spec.radius, &proj, track);

    on_ground
        && body.vel.y.abs() < SLEEP_VERTICAL_SPEED
        && (body.vel.x * body.vel.x + body.vel.z * body.vel.z) < SLEEP_HORIZONTAL_SPEED_SQ
        && body.ang_vel.length_squared() < SLEEP_ANGULAR_SPEED_SQ
}

fn resolve_barrier_ricochet(
    body: &mut RigidBody<'_>,
    radius: f32,
    proj: &crate::track::TrackProjection,
    track: &Track,
) {
    let lat_abs = proj.lateral.abs();
    if lat_abs + radius <= proj.barrier_offset {
        return;
    }

    let sign = if proj.lateral >= 0.0 { 1.0 } else { -1.0 };
    let clamped_lat = sign * (proj.barrier_offset - radius).max(0.0);
    let sample = track.sample_at_s(proj.s);
    let corrected_xz = sample.pos + sample.normal * clamped_lat;
    body.pos.x = corrected_xz.x;
    body.pos.z = corrected_xz.y;

    let outward = proj.normal * sign;
    let v_xz = Vec2::new(body.vel.x, body.vel.z);
    let v_out = v_xz.dot(outward);
    if v_out > 0.0 {
        let new_v = v_xz - outward * ((1.0 + BARRIER_RESTITUTION) * v_out);
        body.vel.x = new_v.x;
        body.vel.z = new_v.y;
        body.ang_vel.y += v_out * 1.4;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ground_bounce_reflects_fast_impact_and_clamps_slow_impact() {
        let track = Track::stuttgart_cup_ring();
        let s = track.sample_at_s(0.0);
        let spec = BodySpec {
            radius: 0.4,
            half_height: 0.3,
            restitution: 0.5,
        };

        // Fast downward velocity bounces back upward.
        let mut pos = Vec3::new(s.pos.x, s.elevation + 0.25, s.pos.y);
        let mut vel = Vec3::new(0.0, -4.0, 0.0);
        let mut rot = Quat::IDENTITY;
        let mut ang_vel = Vec3::ZERO;
        let mut body = RigidBody {
            pos: &mut pos,
            vel: &mut vel,
            rot: &mut rot,
            ang_vel: &mut ang_vel,
        };
        let settled = step_rigid_body(&mut body, spec, &track, 1.0 / 120.0);
        assert!(!settled);
        assert!(vel.y > 1.5, "Expected upward bounce, got {}", vel.y);

        // Slow downward velocity clamps to zero.
        let mut pos_slow = Vec3::new(s.pos.x, s.elevation + 0.25, s.pos.y);
        let mut vel_slow = Vec3::new(0.0, -0.5, 0.0);
        let mut rot_slow = Quat::IDENTITY;
        let mut ang_vel_slow = Vec3::ZERO;
        let mut body_slow = RigidBody {
            pos: &mut pos_slow,
            vel: &mut vel_slow,
            rot: &mut rot_slow,
            ang_vel: &mut ang_vel_slow,
        };
        let settled_slow = step_rigid_body(&mut body_slow, spec, &track, 1.0 / 120.0);
        assert!(settled_slow);
        assert!((vel_slow.y - 0.0).abs() < 1e-5);
    }

    #[test]
    fn barrier_ricochet_clamps_position_and_reflects_outward_velocity() {
        let track = Track::stuttgart_cup_ring();
        let s = track.sample_at_s(50.0);
        let spec = BodySpec {
            radius: 0.5,
            half_height: 0.4,
            restitution: 0.4,
        };

        let outside_pos = s.pos + s.normal * (s.left_barrier_offset + 2.0);
        let mut pos = Vec3::new(outside_pos.x, s.elevation + 0.5, outside_pos.y);
        let out_vel = s.normal * 10.0;
        let mut vel = Vec3::new(out_vel.x, 0.0, out_vel.y);
        let mut rot = Quat::IDENTITY;
        let mut ang_vel = Vec3::ZERO;
        let mut body = RigidBody {
            pos: &mut pos,
            vel: &mut vel,
            rot: &mut rot,
            ang_vel: &mut ang_vel,
        };

        step_rigid_body(&mut body, spec, &track, 1.0 / 120.0);

        let proj = track.project_point(Vec2::new(pos.x, pos.z));
        assert!(proj.lateral.abs() <= proj.barrier_offset - spec.radius + 0.05);
        assert!(Vec2::new(vel.x, vel.z).dot(s.normal) < 0.0);
        assert!(ang_vel.y > 0.0);
    }
}
