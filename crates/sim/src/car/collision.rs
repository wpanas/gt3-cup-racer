//! Oriented bounding-box collision resolution against track safety barriers.

use crate::track::TrackProjection;

use super::state::{CAR_HALF_LENGTH, CAR_HALF_WIDTH, CarState};

/// Coulomb wall friction coefficient for barrier impacts.
const WALL_FRICTION: f32 = 0.75;
/// Normal impact speed (m/s) below which restitution is zero (prevents resting bounce creep).
const WALL_RESTITUTION_MIN_SPEED: f32 = 2.0;
/// Maximum restitution coefficient for hard barrier hits.
const WALL_RESTITUTION_MAX: f32 = 0.15;

/// Resolves collision between the car's oriented bounding box and the outer barrier.
pub(crate) fn resolve_barrier_collision(
    state: &mut CarState,
    post_proj: &TrackProjection,
    dt: f32,
) {
    let sign = if post_proj.lateral >= 0.0 { 1.0 } else { -1.0 };
    let wall_n = post_proj.normal * sign;
    let wall_t = post_proj.tangent;
    let dist_to_wall = post_proj.barrier_offset - post_proj.lateral.abs();

    // Fresh orientation vectors after heading integration.
    let fwd = state.forward();
    let left = state.left();

    let corners = [
        fwd * CAR_HALF_LENGTH + left * CAR_HALF_WIDTH,
        fwd * CAR_HALF_LENGTH - left * CAR_HALF_WIDTH,
        -fwd * CAR_HALF_LENGTH + left * CAR_HALF_WIDTH,
        -fwd * CAR_HALF_LENGTH - left * CAR_HALF_WIDTH,
    ];
    let mut max_pen = 0.0f32;
    for r in corners {
        let pen = r.dot(wall_n) - dist_to_wall;
        if pen > max_pen {
            max_pen = pen;
        }
    }
    if max_pen <= 0.0 {
        return;
    }

    state.pos -= wall_n * max_pen;

    let v_n = state.vel.dot(wall_n);
    let v_t = state.vel.dot(wall_t);

    if v_n > 0.0 {
        state.wall_impact = v_n;

        // Zero restitution for resting/low-speed contact; modest rebound for hard hits.
        let restitution =
            ((v_n - WALL_RESTITUTION_MIN_SPEED) / 10.0).clamp(0.0, 1.0) * WALL_RESTITUTION_MAX;
        let normal_impulse = (1.0 + restitution) * v_n;
        let new_v_n = -restitution * v_n;

        // Coulomb tangential friction: steep/head-on hits stop dead; shallow scrubs slide.
        let max_friction_dv = WALL_FRICTION * normal_impulse;
        let new_v_t = if v_t.abs() <= max_friction_dv {
            0.0
        } else {
            v_t - v_t.signum() * max_friction_dv
        };

        state.vel = wall_n * new_v_n + wall_t * new_v_t;

        // Glancing self-alignment away from the barrier; steep hits damp yaw cleanly.
        let fwd_dot_n = fwd.dot(wall_n);
        let left_dot_n = left.dot(wall_n);
        let glance_factor = ((0.82 - fwd_dot_n.abs()) / 0.45).clamp(0.0, 1.0);
        if glance_factor > 0.0 {
            let align_torque = -fwd_dot_n * left_dot_n * glance_factor;
            let delta_omega = (align_torque * v_n * 0.35).clamp(-1.8, 1.8);
            state.angular_vel = (state.angular_vel * 0.55 + delta_omega).clamp(-2.5, 2.5);
        } else {
            state.angular_vel *= 0.35;
        }
    } else if v_t.abs() > 0.05 {
        // Continuous scrape drag while rubbing parallel against the barrier.
        let drag = (1.0 - 1.5 * dt).max(0.0);
        state.vel = wall_n * v_n + wall_t * (v_t * drag);
        state.angular_vel *= (1.0 - 4.0 * dt).max(0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{CarInput, CarParams, CarState, step_car};
    use super::*;
    use crate::track::Track;

    #[test]
    fn straight_wall_impact_stops_without_sideways_slide() {
        let track = Track::stuttgart_cup_ring();
        let params = CarParams::default();
        let dt = 1.0 / 120.0;
        let sample = &track.samples[0];

        // 1) Pure 90-degree head-on impact into outer barrier at 30 m/s.
        let mut car = CarState::at_start(&track);
        let dir_90 = sample.normal;
        car.heading = (-dir_90.y).atan2(dir_90.x);
        car.pos =
            sample.pos + sample.normal * (sample.left_barrier_offset - CAR_HALF_LENGTH - 0.05);
        car.vel = dir_90 * 30.0;

        step_car(&mut car, CarInput::default(), &track, &params, dt);
        assert!(
            car.wall_impact > 20.0,
            "Expected wall_impact > 20.0 m/s on 90 deg hit, got {}",
            car.wall_impact
        );
        let proj = track.project_point(car.pos);
        assert!(
            car.vel.dot(proj.tangent).abs() < 1e-4,
            "Expected zero tangential slide on 90 deg hit, got {}",
            car.vel.dot(proj.tangent)
        );
        assert!(
            proj.lateral.abs() <= proj.barrier_offset - CAR_HALF_LENGTH + 0.1,
            "Front bumper penetrated barrier: lateral={:.2}, barrier={:.2}",
            proj.lateral.abs(),
            proj.barrier_offset
        );

        // 2) Steep 75-degree near-straight hit + 1s full throttle held into wall.
        let mut car = CarState::at_start(&track);
        let angle = 75.0_f32.to_radians();
        let dir_75 = (sample.normal * angle.sin() + sample.tangent * angle.cos()).normalize();
        car.heading = (-dir_75.y).atan2(dir_75.x);
        car.pos =
            sample.pos + sample.normal * (sample.left_barrier_offset - CAR_HALF_LENGTH - 0.05);
        car.vel = dir_75 * 30.0;

        step_car(&mut car, CarInput::default(), &track, &params, dt);
        assert!(
            car.wall_impact > 20.0,
            "Expected wall_impact > 20.0 m/s on 75 deg hit, got {}",
            car.wall_impact
        );
        let proj_75 = track.project_point(car.pos);
        assert!(
            car.vel.dot(proj_75.tangent).abs() < 1e-4,
            "Expected zero tangential velocity right after 75 deg hit, got {}",
            car.vel.dot(proj_75.tangent)
        );

        let impact_pos = car.pos;
        for _ in 0..120 {
            step_car(
                &mut car,
                CarInput {
                    throttle: 1.0,
                    brake: 0.0,
                    steer: 0.0,
                },
                &track,
                &params,
                dt,
            );
        }
        let tangent_disp = (car.pos - impact_pos).dot(sample.tangent).abs();
        assert!(
            tangent_disp < 1.0,
            "Car slid sideways along barrier while holding throttle at 75 deg: {tangent_disp:.2} m"
        );
    }

    #[test]
    fn glancing_wall_scrub_slides_and_aligns() {
        let track = Track::stuttgart_cup_ring();
        let params = CarParams::default();
        let dt = 1.0 / 120.0;
        let sample = &track.samples[0];

        let mut car = CarState::at_start(&track);
        let angle = 15.0_f32.to_radians();
        let dir = (sample.tangent * angle.cos() + sample.normal * angle.sin()).normalize();
        let speed = 35.0;
        let initial_v_t = speed * angle.cos();
        car.heading = (-dir.y).atan2(dir.x);
        car.pos = sample.pos + sample.normal * (sample.left_barrier_offset - 1.4);
        car.vel = dir * speed;

        let initial_fwd_dot_n = car.forward().dot(sample.normal);
        let mut hit = false;
        for _ in 0..20 {
            step_car(&mut car, CarInput::default(), &track, &params, dt);
            if car.wall_impact > 0.0 {
                hit = true;
                break;
            }
        }
        assert!(hit, "Expected glancing barrier impact within 20 steps");

        let post_v_t = car.vel.dot(sample.tangent);
        assert!(
            post_v_t > initial_v_t * 0.50 && post_v_t < initial_v_t * 0.95,
            "Expected glancing scrub tangential speed between 50% and 95% of {initial_v_t:.2}, got {post_v_t:.2}"
        );
        assert!(
            car.angular_vel.abs() < 2.5,
            "Glancing impact should not spin out, angular_vel={:.2}",
            car.angular_vel
        );
        // Step a few more ticks so yaw rate rotates the nose away from the barrier normal.
        for _ in 0..6 {
            step_car(&mut car, CarInput::default(), &track, &params, dt);
        }
        let aligned_fwd_dot_n = car.forward().dot(sample.normal);
        assert!(
            aligned_fwd_dot_n < initial_fwd_dot_n,
            "Nose should deflect away from wall (fwd_dot_n {initial_fwd_dot_n:.3} -> {aligned_fwd_dot_n:.3})"
        );
    }

    #[test]
    fn reverse_escapes_wall_after_straight_impact() {
        let track = Track::stuttgart_cup_ring();
        let params = CarParams::default();
        let dt = 1.0 / 120.0;
        let sample = &track.samples[0];

        let mut car = CarState::at_start(&track);
        let dir_90 = sample.normal;
        car.heading = (-dir_90.y).atan2(dir_90.x);
        car.pos =
            sample.pos + sample.normal * (sample.left_barrier_offset - CAR_HALF_LENGTH - 0.05);
        car.vel = dir_90 * 30.0;

        step_car(&mut car, CarInput::default(), &track, &params, dt);
        let impact_lat = track.project_point(car.pos).lateral.abs();

        for _ in 0..180 {
            step_car(
                &mut car,
                CarInput {
                    throttle: 0.0,
                    brake: 1.0,
                    steer: 0.0,
                },
                &track,
                &params,
                dt,
            );
        }
        let escaped_lat = track.project_point(car.pos).lateral.abs();
        assert!(
            escaped_lat < impact_lat - 2.0,
            "Expected reversing to pull >2.0m clear of wall (impact_lat={impact_lat:.2}, escaped_lat={escaped_lat:.2})"
        );
    }
}
