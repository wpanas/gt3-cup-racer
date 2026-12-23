//! Car-to-prop impact detection, domino collisions, and barrier bounce physics.

use glam::{Vec2, Vec3};

use crate::car::{CAR_BOUNDING_RADIUS, CAR_HALF_LENGTH, CAR_HALF_WIDTH};

use super::types::{
    DebrisChunk, DebrisKind, PendingShatter, PropImpactEvent, PropKind, PropRng, PropState,
    TrackProp,
};

const LIGHT_TAP_THRESHOLD_MPS: f32 = 11.0;
const CAR_MASS_KG: f32 = 1260.0;
const GENTLE_PROP_RECONTACT_SPEED: f32 = 0.8;
const GENTLE_CHUNK_RECONTACT_SPEED: f32 = 1.2;
const CHUNK_SCRUB: f32 = 0.002;
pub(crate) const MAX_TOTAL_SCRUB: f32 = 0.035;

#[derive(Debug, Clone, Copy)]
pub(crate) struct CarCollisionFrame {
    pub pos: Vec2,
    pub vel: Vec2,
    pub fwd: Vec2,
    pub left: Vec2,
    pub max_y: f32,
}

#[derive(Debug, Default)]
pub(crate) struct PropHitOutcome {
    pub total_scrub: f32,
    pub pending_shatters: Vec<PendingShatter>,
}

/// Resolves car OBB vs intact/knocked trackside props and collects shatter events.
pub(crate) fn resolve_car_prop_collisions(
    car: CarCollisionFrame,
    props: &mut [TrackProp],
    rng: &mut PropRng,
    impacts: &mut Vec<PropImpactEvent>,
) -> PropHitOutcome {
    let mut outcome = PropHitOutcome::default();

    for prop in props.iter_mut() {
        if prop.state == PropState::Broken || prop.pos.y - prop.half_height > car.max_y {
            continue;
        }
        let prop_xz = Vec2::new(prop.pos.x, prop.pos.z);
        let max_dist = CAR_BOUNDING_RADIUS + prop.radius;
        if prop_xz.distance_squared(car.pos) > max_dist * max_dist {
            continue;
        }

        let Some(push_out) =
            obb_circle_penetration(car.pos, car.fwd, car.left, prop_xz, prop.radius)
        else {
            continue;
        };

        let rel_vel = car.vel - Vec2::new(prop.vel.x, prop.vel.z);
        let impact_speed = rel_vel.length();
        if impact_speed < GENTLE_PROP_RECONTACT_SPEED && prop.state == PropState::Knocked {
            // Separate gently without re-triggering impact event.
            prop.pos.x += push_out.x;
            prop.pos.z += push_out.y;
            continue;
        }

        let impact_dir = if car.vel.length_squared() > 0.25 {
            car.vel.normalize()
        } else {
            push_out.normalize_or_zero()
        };

        let is_fast = impact_speed >= LIGHT_TAP_THRESHOLD_MPS;
        let broke = is_fast && prop.kind == PropKind::BrakeBoard;

        outcome.total_scrub += (prop.mass / CAR_MASS_KG * 1.8).clamp(0.002, 0.012);

        impacts.push(PropImpactEvent {
            pos: prop_xz,
            dir: impact_dir,
            speed: impact_speed.max(2.0),
            kind: prop.kind,
            broke,
        });

        if broke {
            prop.state = PropState::Broken;
            prop.sleeping = true;
            prop.post_lean = 1.05;
            prop.post_lean_dir = impact_dir;
            outcome.pending_shatters.push(PendingShatter {
                origin: prop.pos + Vec3::new(push_out.x, 0.0, push_out.y),
                rot: prop.rot,
                car_vel: car.vel,
                impact_dir,
                impact_speed,
                kind: PropKind::BrakeBoard,
            });
        } else {
            let rx = rng.next_range(-0.35, 0.35);
            let rz = rng.next_range(-0.35, 0.35);
            let ry = if is_fast {
                rng.next_range(3.0, 7.0)
            } else {
                rng.next_range(1.2, 2.5)
            };
            let spin_scale = if is_fast { 12.0 } else { 5.5 };
            let spin = Vec3::new(
                rng.next_range(-spin_scale, spin_scale),
                rng.next_range(-spin_scale, spin_scale),
                rng.next_range(-spin_scale, spin_scale),
            );
            let launch_mult = if is_fast { 1.12 } else { 0.96 };
            let push_vel = push_out.normalize_or_zero() * (2.5 + impact_speed * 0.18);

            prop.state = PropState::Knocked;
            prop.sleeping = false;
            prop.pos.x += push_out.x;
            prop.pos.z += push_out.y;
            prop.vel = Vec3::new(
                car.vel.x * launch_mult + push_vel.x + rx * impact_speed * 0.12,
                ry,
                car.vel.y * launch_mult + push_vel.y + rz * impact_speed * 0.12,
            );
            prop.ang_vel = spin;
            if prop.kind == PropKind::BrakeBoard {
                prop.post_lean = 0.55;
                prop.post_lean_dir = impact_dir;
            } else if is_fast {
                outcome.pending_shatters.push(PendingShatter {
                    origin: prop.pos,
                    rot: prop.rot,
                    car_vel: car.vel,
                    impact_dir,
                    impact_speed,
                    kind: PropKind::ApexBollard,
                });
            }
        }
    }

    outcome
}

/// Resolves car OBB vs persistent `BoardChunk` debris and returns accumulated speed scrub.
pub(crate) fn resolve_car_chunk_collisions(
    car: CarCollisionFrame,
    chunks: &mut [DebrisChunk],
    rng: &mut PropRng,
    impacts: &mut Vec<PropImpactEvent>,
) -> f32 {
    let mut total_scrub = 0.0f32;

    for chunk in chunks.iter_mut() {
        if chunk.kind != DebrisKind::BoardChunk || chunk.pos.y - chunk.half_extents.y > car.max_y {
            continue;
        }
        let c_xz = Vec2::new(chunk.pos.x, chunk.pos.z);
        let max_dist = CAR_BOUNDING_RADIUS + chunk.radius;
        if c_xz.distance_squared(car.pos) > max_dist * max_dist {
            continue;
        }
        let Some(push_out) = obb_circle_penetration(car.pos, car.fwd, car.left, c_xz, chunk.radius)
        else {
            continue;
        };

        let rel_vel = car.vel - Vec2::new(chunk.vel.x, chunk.vel.z);
        let impact_speed = rel_vel.length();
        if impact_speed < GENTLE_CHUNK_RECONTACT_SPEED {
            chunk.pos.x += push_out.x;
            chunk.pos.z += push_out.y;
            continue;
        }

        total_scrub += CHUNK_SCRUB;
        let dir = if car.vel.length_squared() > 0.25 {
            car.vel.normalize()
        } else {
            push_out.normalize_or_zero()
        };
        impacts.push(PropImpactEvent {
            pos: c_xz,
            dir,
            speed: impact_speed,
            kind: PropKind::BrakeBoard,
            broke: false,
        });

        let ry = rng.next_range(1.8, 5.2);
        let spin = Vec3::new(
            rng.next_range(-10.0, 10.0),
            rng.next_range(-10.0, 10.0),
            rng.next_range(-10.0, 10.0),
        );
        chunk.sleeping = false;
        chunk.pos.x += push_out.x;
        chunk.pos.z += push_out.y;
        chunk.vel = Vec3::new(
            car.vel.x * 1.05 + push_out.x * 6.0,
            ry,
            car.vel.y * 1.05 + push_out.y * 6.0,
        );
        chunk.ang_vel = spin;
    }

    total_scrub
}

/// Resolves prop-to-prop domino collisions between moving knocked props and other props.
pub(crate) fn resolve_domino_collisions(props: &mut [TrackProp]) {
    let prop_count = props.len();
    for i in 0..prop_count {
        if props[i].state != PropState::Knocked || props[i].sleeping {
            continue;
        }
        for j in 0..prop_count {
            if i == j || props[j].state == PropState::Broken {
                continue;
            }
            resolve_domino_pair(props, i, j);
        }
    }
}

fn resolve_domino_pair(props: &mut [TrackProp], i: usize, j: usize) {
    let (a_pos, a_vel, a_r, a_hh, a_m) = {
        let a = &props[i];
        (a.pos, a.vel, a.radius, a.half_height, a.mass)
    };
    let (b_pos, b_vel, b_r, b_hh, b_m, b_state) = {
        let b = &props[j];
        (b.pos, b.vel, b.radius, b.half_height, b.mass, b.state)
    };
    if (a_pos.y - b_pos.y).abs() > a_hh + b_hh {
        return;
    }

    let delta_xz = Vec2::new(b_pos.x - a_pos.x, b_pos.z - a_pos.z);
    let min_dist = a_r + b_r;
    let dist_sq = delta_xz.length_squared();
    if dist_sq >= min_dist * min_dist || dist_sq < 1e-8 {
        return;
    }

    let dist = dist_sq.sqrt();
    let n_xz = delta_xz / dist;
    let overlap = min_dist - dist;
    let rel_v_xz = Vec2::new(a_vel.x - b_vel.x, a_vel.z - b_vel.z);
    let approach = rel_v_xz.dot(n_xz);
    if approach <= 0.4 {
        return;
    }

    let inv_m_sum = 1.0 / a_m + 1.0 / b_m;
    let impulse = (1.35 * approach) / inv_m_sum;
    let dv_a = -(impulse / a_m) * n_xz;
    let dv_b = (impulse / b_m) * n_xz;

    props[i].pos.x -= n_xz.x * overlap * 0.5;
    props[i].pos.z -= n_xz.y * overlap * 0.5;
    props[i].vel.x += dv_a.x;
    props[i].vel.z += dv_a.y;

    let b = &mut props[j];
    b.pos.x += n_xz.x * overlap * 0.5;
    b.pos.z += n_xz.y * overlap * 0.5;
    b.vel.x += dv_b.x;
    b.vel.z += dv_b.y;
    b.vel.y = b.vel.y.max(1.2 + approach * 0.15);
    b.ang_vel += Vec3::new(-n_xz.y * 6.0, 4.0, n_xz.x * 6.0);
    b.sleeping = false;
    if b_state == PropState::Intact {
        b.state = PropState::Knocked;
        if b.kind == PropKind::BrakeBoard {
            b.post_lean = 0.55;
            b.post_lean_dir = n_xz;
        }
    }
}

pub(crate) fn obb_circle_penetration(
    car_pos: Vec2,
    car_fwd: Vec2,
    car_left: Vec2,
    circle_pos: Vec2,
    radius: f32,
) -> Option<Vec2> {
    let rel = circle_pos - car_pos;
    let local_x = rel.dot(car_fwd);
    let local_y = rel.dot(car_left);

    let clamped_x = local_x.clamp(-CAR_HALF_LENGTH, CAR_HALF_LENGTH);
    let clamped_y = local_y.clamp(-CAR_HALF_WIDTH, CAR_HALF_WIDTH);

    let dx = local_x - clamped_x;
    let dy = local_y - clamped_y;
    let dist_sq = dx * dx + dy * dy;

    if dist_sq >= radius * radius {
        return None;
    }

    let push_local = if dist_sq > 1e-6 {
        let dist = dist_sq.sqrt();
        Vec2::new(dx / dist, dy / dist) * (radius - dist)
    } else {
        let pen_x = CAR_HALF_LENGTH - local_x.abs();
        let pen_y = CAR_HALF_WIDTH - local_y.abs();
        if pen_x < pen_y {
            Vec2::new(local_x.signum() * (pen_x + radius), 0.0)
        } else {
            Vec2::new(0.0, local_y.signum() * (pen_y + radius))
        }
    };

    Some(car_fwd * push_local.x + car_left * push_local.y)
}

#[cfg(test)]
mod tests {
    use glam::Quat;

    use super::*;

    fn test_frame(pos: Vec2, vel: Vec2) -> CarCollisionFrame {
        CarCollisionFrame {
            pos,
            vel,
            fwd: Vec2::X,
            left: Vec2::Y,
            max_y: 1.35,
        }
    }

    #[test]
    fn obb_circle_penetration_handles_outside_exterior_and_interior() {
        // Outside OBB
        assert!(
            obb_circle_penetration(Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::new(5.0, 0.0), 0.5)
                .is_none()
        );

        // Exterior overlap along +X
        let ext = obb_circle_penetration(
            Vec2::ZERO,
            Vec2::X,
            Vec2::Y,
            Vec2::new(CAR_HALF_LENGTH + 0.2, 0.0),
            0.5,
        );
        assert!(ext.is_some());
        let ext = ext.unwrap();
        assert!((ext.x - 0.3).abs() < 1e-4);

        // Interior center closer to front/rear face (pen_x < pen_y)
        let int_x = obb_circle_penetration(
            Vec2::ZERO,
            Vec2::X,
            Vec2::Y,
            Vec2::new(CAR_HALF_LENGTH - 0.1, 0.0),
            0.4,
        )
        .unwrap();
        assert!(int_x.x > 0.4 && int_x.y.abs() < 1e-5);

        // Interior center closer to side face (pen_y <= pen_x)
        let int_y = obb_circle_penetration(
            Vec2::ZERO,
            Vec2::X,
            Vec2::Y,
            Vec2::new(0.0, CAR_HALF_WIDTH - 0.1),
            0.4,
        )
        .unwrap();
        assert!(int_y.y > 0.4 && int_y.x.abs() < 1e-5);
    }

    #[test]
    fn car_chunk_collision_separates_gently_and_kicks_when_fast() {
        let mut rng = PropRng::new();
        let mut impacts = Vec::new();
        let mut chunks = vec![DebrisChunk {
            id: 1,
            kind: DebrisKind::BoardChunk,
            pos: Vec3::new(CAR_HALF_LENGTH + 0.1, 0.3, 0.0),
            vel: Vec3::ZERO,
            rot: Quat::IDENTITY,
            ang_vel: Vec3::ZERO,
            half_extents: Vec3::new(0.16, 0.34, 0.28),
            radius: 0.32,
            color_variant: 0,
            age: 0.0,
            max_age: None,
            sleeping: true,
        }];

        // Gentle push (< 1.2 m/s)
        let scrub_slow = resolve_car_chunk_collisions(
            test_frame(Vec2::ZERO, Vec2::new(0.5, 0.0)),
            &mut chunks,
            &mut rng,
            &mut impacts,
        );
        assert!((scrub_slow - 0.0).abs() < 1e-6);
        assert_eq!(impacts.len(), 0);
        assert!(chunks[0].sleeping);

        // Fast kick (>= 1.2 m/s)
        chunks[0].pos.x = CAR_HALF_LENGTH + 0.1;
        let scrub_fast = resolve_car_chunk_collisions(
            test_frame(Vec2::ZERO, Vec2::new(10.0, 0.0)),
            &mut chunks,
            &mut rng,
            &mut impacts,
        );
        assert!((scrub_fast - CHUNK_SCRUB).abs() < 1e-6);
        assert_eq!(impacts.len(), 1);
        assert!(!chunks[0].sleeping);
    }

    #[test]
    fn fast_bollard_hit_queues_shatter_and_gentle_knocked_recontact_skips_event() {
        let mut rng = PropRng::new();
        let mut impacts = Vec::new();
        let mut props = vec![
            TrackProp {
                id: 1,
                kind: PropKind::ApexBollard,
                state: PropState::Intact,
                variant: 0,
                spawn_pos: Vec2::ZERO,
                spawn_y: 0.0,
                spawn_yaw: 0.0,
                pos: Vec3::new(CAR_HALF_LENGTH, 0.38, 0.0),
                vel: Vec3::ZERO,
                rot: Quat::IDENTITY,
                ang_vel: Vec3::ZERO,
                radius: 0.26,
                half_height: 0.38,
                mass: 2.0,
                sleeping: true,
                post_lean: 0.0,
                post_lean_dir: Vec2::ZERO,
            },
            TrackProp {
                id: 2,
                kind: PropKind::BrakeBoard,
                state: PropState::Knocked,
                variant: 0,
                spawn_pos: Vec2::ZERO,
                spawn_y: 0.0,
                spawn_yaw: 0.0,
                pos: Vec3::new(50.0, 0.44, 0.0),
                vel: Vec3::ZERO,
                rot: Quat::IDENTITY,
                ang_vel: Vec3::ZERO,
                radius: 0.55,
                half_height: 0.44,
                mass: 3.5,
                sleeping: true,
                post_lean: 0.55,
                post_lean_dir: Vec2::X,
            },
            TrackProp {
                id: 3,
                kind: PropKind::BrakeBoard,
                state: PropState::Intact,
                variant: 0,
                spawn_pos: Vec2::ZERO,
                spawn_y: 0.0,
                spawn_yaw: 0.0,
                pos: Vec3::new(CAR_HALF_LENGTH, 5.0, 0.0),
                vel: Vec3::ZERO,
                rot: Quat::IDENTITY,
                ang_vel: Vec3::ZERO,
                radius: 0.55,
                half_height: 0.44,
                mass: 3.5,
                sleeping: true,
                post_lean: 0.0,
                post_lean_dir: Vec2::ZERO,
            },
        ];

        // Fast hit on bollard (id 1) queues ApexBollard shatter; id 3 is above car_max_y.
        let outcome = resolve_car_prop_collisions(
            test_frame(Vec2::ZERO, Vec2::new(15.0, 0.0)),
            &mut props,
            &mut rng,
            &mut impacts,
        );
        assert_eq!(props[0].state, PropState::Knocked);
        assert_eq!(outcome.pending_shatters.len(), 1);
        assert_eq!(outcome.pending_shatters[0].kind, PropKind::ApexBollard);
        assert_eq!(props[2].state, PropState::Intact);

        // Gentle re-contact with already-Knocked prop (id 2) emits no impact event.
        impacts.clear();
        props[0].state = PropState::Broken;
        props[1].pos = Vec3::new(CAR_HALF_LENGTH + 0.1, 0.44, 0.0);
        let outcome_gentle = resolve_car_prop_collisions(
            test_frame(Vec2::ZERO, Vec2::new(0.4, 0.0)),
            &mut props,
            &mut rng,
            &mut impacts,
        );
        assert_eq!(impacts.len(), 0);
        assert!((outcome_gentle.total_scrub - 0.0).abs() < 1e-6);
    }
}
