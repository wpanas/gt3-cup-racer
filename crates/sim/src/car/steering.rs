//! Speed-sensitive steering geometry, recentering, and slide countersteer assist.

use super::params::CarParams;
use super::state::{CarInput, CarState};

const HIGH_SPEED_STEER_LINEAR_SCALE: f32 = 0.85;
const HIGH_SPEED_STEER_QUAD_SCALE: f32 = 0.00035;
const RECENTER_INPUT_DEADZONE: f32 = 0.05;
const BODY_SLIP_MIN_V_LONG: f32 = 4.0;
const SLIDE_COUNTERSTEER_MIN_SLIP: f32 = 0.08;
const CASTER_LOCK_RATIO: f32 = 0.85;
const CASTER_SLIP_GAIN: f32 = 0.92;
const TURN_IN_BODY_SLIP_BLEND: f32 = 0.60;
const COUNTERSTEER_YAW_THRESHOLD: f32 = -0.05;
const COUNTERSTEER_ANGLE_THRESHOLD: f32 = -0.005;
const STEER_RATE_SPEED_FALLOFF: f32 = 0.020;
const RECENTER_RATE_MULT: f32 = 2.1;
const TURN_IN_RATE_MULT: f32 = 1.30;

/// Steering state derived for the current physics step and shared with tire/stability models.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SteeringResult {
    pub body_slip: f32,
    pub is_recentering: bool,
    pub slide_countersteer: bool,
}

/// Updates `state.steer_angle` using speed-sensitive turn-in lock, velocity-referenced
/// countersteering, and natural caster self-alignment when steering is released.
pub(crate) fn update_steering(
    state: &mut CarState,
    input: CarInput,
    v_long: f32,
    v_lat: f32,
    speed: f32,
    params: &CarParams,
    dt: f32,
) -> SteeringResult {
    let turn_in_lock = params.max_steer_angle
        / (1.0
            + params.high_speed_steer_factor * HIGH_SPEED_STEER_LINEAR_SCALE * speed
            + HIGH_SPEED_STEER_QUAD_SCALE * speed * speed);
    let is_recentering = input.steer.abs() < RECENTER_INPUT_DEADZONE;

    // Signed angle of the car's velocity relative to its nose (negative when nose points left
    // of velocity during a left-turn oversteer slide). Steering in the same sign as `body_slip`
    // points the front wheels back toward the direction of travel (countersteering).
    let body_slip = if v_long > BODY_SLIP_MIN_V_LONG {
        v_lat.atan2(v_long)
    } else {
        0.0
    };
    let slide_countersteer =
        input.steer * body_slip > 0.0 && body_slip.abs() > SLIDE_COUNTERSTEER_MIN_SLIP;
    let manual_countersteer =
        input.steer * state.angular_vel < COUNTERSTEER_YAW_THRESHOLD || slide_countersteer;

    let steering = SteeringResult {
        body_slip,
        is_recentering,
        slide_countersteer,
    };
    let target_steer = compute_target_steer(
        input.steer,
        v_long,
        turn_in_lock,
        steering,
        manual_countersteer,
        params,
    );
    let is_countersteering = target_steer * state.angular_vel < COUNTERSTEER_YAW_THRESHOLD
        || target_steer * state.steer_angle < COUNTERSTEER_ANGLE_THRESHOLD;
    let steer_rate = compute_steer_rate(speed, is_countersteering, is_recentering, params);

    let max_delta = steer_rate * dt;
    state.steer_angle += (target_steer - state.steer_angle).clamp(-max_delta, max_delta);

    steering
}

fn compute_target_steer(
    steer_input: f32,
    v_long: f32,
    turn_in_lock: f32,
    steering: SteeringResult,
    manual_countersteer: bool,
    params: &CarParams,
) -> f32 {
    if steering.is_recentering && v_long > BODY_SLIP_MIN_V_LONG {
        let caster_limit = params.max_steer_angle * CASTER_LOCK_RATIO;
        (steering.body_slip * CASTER_SLIP_GAIN).clamp(-caster_limit, caster_limit)
    } else if steering.slide_countersteer && v_long > BODY_SLIP_MIN_V_LONG {
        // Countersteer assist: digital (keyboard) full opposite lock aims the front wheels
        // along the direction of travel plus a modest extra bite, instead of slamming full
        // mechanical lock (which over-corrects into a tank-slapper at speed).
        let lock = (steering.body_slip.abs() + turn_in_lock * params.countersteer_bite)
            .min(params.max_steer_angle);
        steer_input * lock
    } else if manual_countersteer && v_long <= BODY_SLIP_MIN_V_LONG {
        steer_input * params.max_steer_angle
    } else if v_long > BODY_SLIP_MIN_V_LONG {
        (steering.body_slip * TURN_IN_BODY_SLIP_BLEND + steer_input * turn_in_lock)
            .clamp(-params.max_steer_angle, params.max_steer_angle)
    } else {
        steer_input * turn_in_lock
    }
}

fn compute_steer_rate(
    speed: f32,
    is_countersteering: bool,
    is_recentering: bool,
    params: &CarParams,
) -> f32 {
    let speed_rate_scale = 1.0 / (1.0 + STEER_RATE_SPEED_FALLOFF * speed);
    if is_countersteering {
        params.steer_rate * params.countersteer_assist
    } else if is_recentering {
        params.steer_rate * RECENTER_RATE_MULT
    } else {
        params.steer_rate * TURN_IN_RATE_MULT * speed_rate_scale
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track::Track;

    #[test]
    fn high_speed_attenuates_turn_in_steer_angle() {
        let track = Track::test_pad();
        let params = CarParams::default();

        let mut slow_car = CarState::at_start(&track);
        let mut fast_car = CarState::at_start(&track);
        let input = CarInput {
            throttle: 0.0,
            brake: 0.0,
            steer: 1.0,
        };

        for _ in 0..60 {
            update_steering(&mut slow_car, input, 8.0, 0.0, 8.0, &params, 1.0 / 120.0);
            update_steering(&mut fast_car, input, 55.0, 0.0, 55.0, &params, 1.0 / 120.0);
        }

        assert!(
            slow_car.steer_angle > fast_car.steer_angle * 1.5,
            "Expected high speed to attenuate steering lock: slow={}, fast={}",
            slow_car.steer_angle,
            fast_car.steer_angle
        );
    }

    #[test]
    fn recentering_during_slide_aligns_with_caster_limit() {
        let track = Track::test_pad();
        let params = CarParams::default();
        let mut car = CarState::at_start(&track);
        car.steer_angle = 0.0;

        let res = update_steering(
            &mut car,
            CarInput::default(),
            20.0,
            20.0,
            28.3,
            &params,
            1.0,
        );
        assert!(res.is_recentering);
        assert!(!res.slide_countersteer);
        let caster_limit = params.max_steer_angle * CASTER_LOCK_RATIO;
        assert!((car.steer_angle - caster_limit).abs() < 1e-5);
    }

    #[test]
    fn slide_countersteer_clamps_below_max_steer_angle() {
        let track = Track::test_pad();
        let params = CarParams::default();
        let mut car = CarState::at_start(&track);
        let input = CarInput {
            throttle: 0.5,
            brake: 0.0,
            steer: 1.0,
        };

        let res = update_steering(&mut car, input, 25.0, 5.0, 25.5, &params, 1.0);
        assert!(res.slide_countersteer);
        assert!(car.steer_angle > 0.0 && car.steer_angle < params.max_steer_angle);
    }
}
