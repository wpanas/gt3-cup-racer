//! Sequential 6-speed gearbox, torque curve, traction control, and braking model.

use super::params::CarParams;
use super::state::{CarInput, CarState};

/// Gear max speed reference (m/s) for a 6-speed Porsche GT3 Cup sequential box.
const GEAR_MAX_SPEEDS: [f32; 6] = [19.5, 29.0, 39.0, 50.0, 62.0, 76.0];
/// Lower gears punch harder out of corners, higher gears taper cleanly up to ~250 km/h.
const GEAR_TORQUE_MULTS: [f32; 6] = [1.20, 1.06, 0.94, 0.82, 0.70, 0.58];
const GEAR_UPSHIFT_RATIO: f32 = 0.95;
const GEAR_DOWNSHIFT_RATIO: f32 = 0.80;

const TC_SLIP_START_MULT: f32 = 1.1;
const TC_SLIP_SPAN_MULT: f32 = 1.4;
const TC_MAX_CUT: f32 = 0.45;

const BRAKE_INPUT_THRESHOLD: f32 = 0.05;
const BRAKING_LIGHT_MIN_SPEED: f32 = 0.4;
const BRAKE_MIN_FORWARD_SPEED: f32 = 0.8;
const MAX_REVERSE_SPEED: f32 = -12.0;
const THROTTLE_REVERSE_BLOCK: f32 = 0.05;
const REVERSE_FORCE_RATIO: f32 = 0.42;

/// Longitudinal powertrain and braking forces before tire-grip clamping.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PowertrainOutput {
    pub drive_force_raw: f32,
    pub brake_front: f32,
    pub brake_rear: f32,
    pub reverse_force: f32,
}

/// Updates sequential gearbox gear and RPM, then computes raw drive, brake, and reverse forces.
pub(crate) fn compute_powertrain(
    state: &mut CarState,
    input: CarInput,
    v_long: f32,
    alpha_r: f32,
    params: &CarParams,
) -> PowertrainOutput {
    update_gearbox(state, v_long.max(0.0));
    let engine_curve = torque_curve(state.rpm);
    let gear_mult = GEAR_TORQUE_MULTS[(state.gear as usize).saturating_sub(1).min(5)];

    // Gentle GT3 Cup traction control: progressively trims drive force when the rear
    // slides well past peak slip so staying on the gas during a slide doesn't guarantee a spin.
    let tc_excess = ((alpha_r.abs() - params.peak_slip_angle * TC_SLIP_START_MULT)
        / (params.peak_slip_angle * TC_SLIP_SPAN_MULT))
        .clamp(0.0, 1.0);
    let tc_scale = 1.0 - params.traction_control * TC_MAX_CUT * tc_excess;
    let drive_force_raw =
        input.throttle * params.max_engine_force * gear_mult * engine_curve * tc_scale;

    // Braking & reverse logic: S/Down brakes when moving forward; engages gentle reverse when stopped.
    let mut brake_front = 0.0;
    let mut brake_rear = 0.0;
    let mut reverse_force = 0.0;
    state.is_braking = input.brake > BRAKE_INPUT_THRESHOLD && v_long > BRAKING_LIGHT_MIN_SPEED;

    if input.brake > BRAKE_INPUT_THRESHOLD {
        if v_long > BRAKE_MIN_FORWARD_SPEED {
            let total_brake = input.brake * params.max_brake_force;
            brake_front = -total_brake * params.brake_bias_front;
            brake_rear = -total_brake * (1.0 - params.brake_bias_front);
        } else if v_long > MAX_REVERSE_SPEED && input.throttle < THROTTLE_REVERSE_BLOCK {
            reverse_force = -input.brake * params.max_engine_force * REVERSE_FORCE_RATIO;
        }
    }

    PowertrainOutput {
        drive_force_raw,
        brake_front,
        brake_rear,
        reverse_force,
    }
}

pub(crate) fn update_gearbox(state: &mut CarState, v_forward: f32) {
    let mut gear = state.gear.clamp(1, 6);
    loop {
        let max_v = GEAR_MAX_SPEEDS[(gear - 1) as usize];
        let min_v = if gear == 1 {
            0.0
        } else {
            GEAR_MAX_SPEEDS[(gear - 2) as usize] * GEAR_DOWNSHIFT_RATIO
        };
        if v_forward > max_v * GEAR_UPSHIFT_RATIO && gear < 6 {
            gear += 1;
        } else if v_forward < min_v && gear > 1 {
            gear -= 1;
        } else {
            break;
        }
    }
    state.gear = gear;
    let max_v = GEAR_MAX_SPEEDS[(gear - 1) as usize];
    let ratio = (v_forward / max_v).clamp(0.0, 1.05);
    state.rpm = (2100.0 + ratio * 6400.0).clamp(1800.0, 8600.0);
}

fn torque_curve(rpm: f32) -> f32 {
    // Broad flat GT3 Cup flat-six torque curve peaking around 6500-7500 RPM.
    let norm = ((rpm - 2000.0) / 6500.0).clamp(0.0, 1.0);
    0.72 + 0.36 * (norm * std::f32::consts::PI).sin()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track::Track;

    #[test]
    fn gearbox_upshifts_and_downshifts_with_hysteresis() {
        let track = Track::test_pad();
        let mut car = CarState::at_start(&track);
        assert_eq!(car.gear, 1);

        update_gearbox(&mut car, 20.0);
        assert_eq!(car.gear, 2);

        update_gearbox(&mut car, 55.0);
        assert_eq!(car.gear, 5);

        update_gearbox(&mut car, 10.0);
        assert_eq!(car.gear, 1);
    }

    #[test]
    fn torque_curve_peaks_mid_high_rpm_and_stays_bounded() {
        let low = torque_curve(2000.0);
        let peak = torque_curve(5250.0);
        let redline = torque_curve(8500.0);
        assert!((low - 0.72).abs() < 1e-5);
        assert!((peak - 1.08).abs() < 1e-5);
        assert!((redline - 0.72).abs() < 1e-4);
    }

    #[test]
    fn traction_control_cuts_drive_force_when_sliding_past_peak() {
        let track = Track::test_pad();
        let params = CarParams::default();
        let input = CarInput {
            throttle: 1.0,
            brake: 0.0,
            steer: 0.0,
        };

        let mut clean_car = CarState::at_start(&track);
        let mut sliding_car = CarState::at_start(&track);
        let clean = compute_powertrain(&mut clean_car, input, 20.0, 0.05, &params);
        let sliding = compute_powertrain(&mut sliding_car, input, 20.0, 0.60, &params);

        assert!(sliding.drive_force_raw < clean.drive_force_raw * 0.90);
        assert!(sliding.drive_force_raw > clean.drive_force_raw * 0.80);
    }

    #[test]
    fn brake_input_brakes_when_moving_and_reverses_when_stopped() {
        let track = Track::test_pad();
        let params = CarParams::default();
        let input = CarInput {
            throttle: 0.0,
            brake: 1.0,
            steer: 0.0,
        };

        let mut moving = CarState::at_start(&track);
        let out_moving = compute_powertrain(&mut moving, input, 15.0, 0.0, &params);
        assert!(moving.is_braking);
        assert!(out_moving.brake_front < 0.0 && out_moving.brake_rear < 0.0);
        assert_eq!(out_moving.reverse_force, 0.0);

        let mut stopped = CarState::at_start(&track);
        let out_stopped = compute_powertrain(&mut stopped, input, 0.0, 0.0, &params);
        assert!(!stopped.is_braking);
        assert_eq!(out_stopped.brake_front, 0.0);
        assert!(out_stopped.reverse_force < 0.0);
    }
}
