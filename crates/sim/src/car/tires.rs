//! Axle load transfer, surface sampling, and lateral/longitudinal tire force model.

use crate::track::{Track, TrackProjection};

use super::StepKinematics;
use super::params::{CarParams, DEFAULT_SLIDE_STABILITY};
use super::powertrain::PowertrainOutput;
use super::state::{CarInput, CarState, RoadSlope, compute_road_slope, wrap_angle};
use super::steering::SteeringResult;

pub(crate) const GRAVITY: f32 = 9.81;

const MIN_AXLE_LOAD_N: f32 = 1200.0;
const MIN_G_EFF_FACTOR: f32 = 0.45;
const MAX_G_EFF_FACTOR: f32 = 1.55;

const SLIP_STANDSTILL_SPEED: f32 = 0.6;
const SLIP_MIN_VX: f32 = 2.0;

const REAR_FX_OVERLOAD_MULT: f32 = 1.15;
const REAR_PEAK_SLIP_MULT: f32 = 1.02;
const REAR_POST_PEAK_GRIP_RATIO: f32 = 0.82;

const SLIDE_STABILITY_MIN_SPEED: f32 = 5.0;
const SLIDE_STABILITY_MIN_V_LONG: f32 = 1.0;
const SLIDE_SPRING_RECOVER: f32 = 14.0;
const SLIDE_SPRING_DRIFT: f32 = 18.0;
const SLIDE_DAMP_RECOVER: f32 = 5.8;
const SLIDE_DAMP_DRIFT: f32 = 3.2;

/// Per-axle surface grip multipliers and center track projection for one step.
#[derive(Debug, Clone)]
pub(crate) struct SurfaceSample {
    pub front_grip: f32,
    pub rear_grip: f32,
    pub avg_rolling_drag: f32,
    pub center_proj: TrackProjection,
}

/// Dynamic vertical axle loads and local road slope for one step.
#[derive(Debug, Clone, Copy)]
pub(crate) struct AxleLoads {
    pub total_weight: f32,
    pub fz_front: f32,
    pub fz_rear: f32,
    pub slope: RoadSlope,
}

/// Computed longitudinal and lateral tire forces and slip telemetry for one step.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TireForces {
    pub fx_front: f32,
    pub fx_rear: f32,
    pub fy_front: f32,
    pub fy_rear: f32,
    pub alpha_f: f32,
    pub alpha_r: f32,
    pub drive_ratio: f32,
}

/// Bundled inputs for `compute_tire_forces` to keep the function signature concise.
pub(crate) struct TireForceInputs<'a> {
    pub input: CarInput,
    pub speed: f32,
    pub steering: SteeringResult,
    pub surfaces: &'a SurfaceSample,
    pub loads: &'a AxleLoads,
    pub powertrain: &'a PowertrainOutput,
    pub alpha: (f32, f32),
}

/// Samples track surface under all 4 wheels and car center so 2-wheels-off behaves naturally.
pub(crate) fn sample_surfaces(
    state: &mut CarState,
    track: &Track,
    params: &CarParams,
) -> SurfaceSample {
    let wheels = state.wheel_positions(params);
    let mut front_grip_sum = 0.0;
    let mut rear_grip_sum = 0.0;
    let mut rolling_drag_sum = 0.0;
    for (idx, &wpos) in wheels.iter().enumerate() {
        let proj = track.project_point(wpos);
        state.wheel_surfaces[idx] = proj.surface;
        let g = proj.surface.grip_multiplier();
        rolling_drag_sum += proj.surface.rolling_drag();
        if idx < 2 {
            front_grip_sum += g;
        } else {
            rear_grip_sum += g;
        }
    }

    let center_proj = track.project_point(state.pos);
    state.surface = center_proj.surface;

    SurfaceSample {
        front_grip: front_grip_sum * 0.5,
        rear_grip: rear_grip_sum * 0.5,
        avg_rolling_drag: rolling_drag_sum * 0.25,
        center_proj,
    }
}

/// Computes dynamic vertical axle loads (N) including road slope, crest/dip vertical
/// curvature, aero downforce, and longitudinal weight transfer.
pub(crate) fn compute_axle_loads(
    state: &mut CarState,
    center_proj: &TrackProjection,
    curb_width: f32,
    kin: &StepKinematics,
    params: &CarParams,
) -> AxleLoads {
    let slope = compute_road_slope(center_proj, curb_width, kin.fwd, kin.left);
    let cos_slope = slope.cos_slope();
    let sin_pitch = slope.sin_pitch();

    let v_along_track = state.vel.dot(center_proj.tangent);
    let a_vert = v_along_track * v_along_track * center_proj.vertical_curvature;
    let g_eff = (GRAVITY * cos_slope + a_vert)
        .clamp(MIN_G_EFF_FACTOR * GRAVITY, MAX_G_EFF_FACTOR * GRAVITY);
    state.vertical_load_factor = g_eff / GRAVITY;

    let total_weight = params.mass * g_eff + params.aero_downforce * kin.v_long.max(0.0).powi(2);
    let slope_transfer = (params.mass * GRAVITY * sin_pitch * params.cg_height) / params.wheelbase;
    let transfer =
        (params.mass * state.long_accel * params.cg_height) / params.wheelbase + slope_transfer;
    let fz_front = (total_weight * (1.0 - params.rear_weight_bias) - transfer).max(MIN_AXLE_LOAD_N);
    let fz_rear = (total_weight * params.rear_weight_bias + transfer).max(MIN_AXLE_LOAD_N);

    AxleLoads {
        total_weight,
        fz_front,
        fz_rear,
        slope,
    }
}

/// Computes front and rear tire slip angles via `atan2`, guarded near standstill.
pub(crate) fn compute_slip_angles(
    state: &CarState,
    kin: &StepKinematics,
    params: &CarParams,
) -> (f32, f32) {
    if kin.speed < SLIP_STANDSTILL_SPEED {
        return (0.0, 0.0);
    }
    let lf = params.wheelbase * params.rear_weight_bias;
    let lr = params.wheelbase * (1.0 - params.rear_weight_bias);
    let sign = if kin.v_long >= -0.1 { 1.0 } else { -1.0 };
    let v_x = kin.v_long.abs().max(SLIP_MIN_VX);
    let vf_lat = kin.v_lat + state.angular_vel * lf;
    let vr_lat = kin.v_lat - state.angular_vel * lr;
    let alpha_f = wrap_angle(sign * state.steer_angle - vf_lat.atan2(v_x));
    let alpha_r = -vr_lat.atan2(v_x);
    (alpha_f, alpha_r)
}

/// Clamps longitudinal tire forces, applies combined-slip friction ellipse & load sensitivity,
/// and evaluates front/rear lateral tire forces.
pub(crate) fn compute_tire_forces(
    state: &CarState,
    ctx: &TireForceInputs<'_>,
    params: &CarParams,
) -> TireForces {
    let max_fx_front = params.lateral_grip_front * ctx.surfaces.front_grip * ctx.loads.fz_front;
    let max_fx_rear = params.lateral_grip_rear * ctx.surfaces.rear_grip * ctx.loads.fz_rear;
    let fx_front = ctx
        .powertrain
        .brake_front
        .clamp(-max_fx_front, max_fx_front);
    let fx_rear_desired =
        ctx.powertrain.drive_force_raw + ctx.powertrain.brake_rear + ctx.powertrain.reverse_force;
    let fx_rear = fx_rear_desired.clamp(
        -max_fx_rear * REAR_FX_OVERLOAD_MULT,
        max_fx_rear * REAR_FX_OVERLOAD_MULT,
    );

    let mu_f = params.lateral_grip_front * ctx.surfaces.front_grip;
    let mu_r = params.lateral_grip_rear * ctx.surfaces.rear_grip;

    // Combined friction ellipse: heavy braking reduces front cornering grip;
    // excessive entry speed + heavy load erodes rear lateral grip progressively.
    let front_usage = (fx_front.abs() / max_fx_front.max(1.0)).clamp(0.0, 0.92);
    let front_lat_cap = (1.0 - 0.72 * front_usage * front_usage).max(0.36).sqrt();

    let drive_ratio = (ctx.powertrain.drive_force_raw / max_fx_rear.max(1.0)).clamp(0.0, 1.15);
    let brake_ratio = (ctx.powertrain.brake_rear.abs() / max_fx_rear.max(1.0)).clamp(0.0, 0.55);
    let rear_long_ratio = drive_ratio.max(brake_ratio);
    let base_rear_lat_cap = (1.0 - params.combined_slip_factor * rear_long_ratio * rear_long_ratio)
        .max(0.45)
        .sqrt();

    let lat_g = state.lat_accel.abs() / GRAVITY;
    let steering_into_turn = !ctx.steering.slide_countersteer && !ctx.steering.is_recentering;
    let speed_drift = ((ctx.speed - 13.0) / 14.0).clamp(0.0, 1.0);
    let corner_drift = ((lat_g - 0.76) / 0.36).clamp(0.0, 1.0);
    let throttle_drift = if steering_into_turn {
        (ctx.input.throttle * 0.80 + ctx.steering.body_slip.abs().min(0.35) * 0.7).clamp(0.0, 1.0)
    } else {
        (rear_long_ratio * 0.40).clamp(0.0, 1.0)
    };
    let load_sensitivity_drop = corner_drift * speed_drift * throttle_drift * 0.48;
    let rear_lat_cap = (base_rear_lat_cap * (1.0 - load_sensitivity_drop)).max(0.50);

    let (alpha_f, alpha_r) = ctx.alpha;
    let fy_front = tire_lateral_force(
        alpha_f,
        ctx.loads.fz_front,
        mu_f * front_lat_cap,
        params.peak_slip_angle,
        params.post_peak_grip_ratio,
    );
    let fy_rear = tire_lateral_force(
        alpha_r,
        ctx.loads.fz_rear,
        mu_r * rear_lat_cap,
        params.peak_slip_angle * REAR_PEAK_SLIP_MULT,
        REAR_POST_PEAK_GRIP_RATIO,
    );

    TireForces {
        fx_front,
        fx_rear,
        fy_front,
        fy_rear,
        alpha_f,
        alpha_r,
        drive_ratio,
    }
}

/// Smooth nonlinear tire force curve with a controllable drop-off past `peak_slip`.
pub(crate) fn tire_lateral_force(
    slip_angle: f32,
    fz: f32,
    mu: f32,
    peak_slip: f32,
    post_peak_ratio: f32,
) -> f32 {
    let abs_a = slip_angle.abs();
    if abs_a < 1e-5 {
        return 0.0;
    }
    let norm = abs_a / peak_slip.max(0.02);
    let shape = if norm <= 1.0 {
        // Smooth cubic rise to 1.0 at peak slip.
        let s = norm;
        s * (1.85 - 0.85 * s * s)
    } else {
        // Progressive drop-off after peak so oversteer is tactile and catchable.
        let excess = (norm - 1.0).min(3.5);
        let decay = (-excess * 0.65).exp();
        post_peak_ratio + (1.0 - post_peak_ratio) * decay
    };
    slip_angle.signum() * mu * fz * shape
}

/// Elastic whole-car drift-angle envelope + body-slip rate damping so keyboard powerslides
/// stay progressive, controllable, and resist snap spins.
pub(crate) fn compute_slide_stability_yaw(
    state: &CarState,
    input: CarInput,
    steering: SteeringResult,
    kin: &StepKinematics,
    accel: (f32, f32),
    params: &CarParams,
) -> f32 {
    if kin.speed <= SLIDE_STABILITY_MIN_SPEED || kin.v_long <= SLIDE_STABILITY_MIN_V_LONG {
        return 0.0;
    }
    let (accel_long, accel_lat) = accel;
    let speed_sq = kin.speed * kin.speed;
    let path_rate = (kin.v_long * accel_lat - kin.v_lat * accel_long) / speed_sq;
    let body_slip_rate = state.angular_vel - path_rate;
    let nose_slip = -steering.body_slip;
    let recovering = steering.is_recentering || steering.slide_countersteer;
    let target_drift = if recovering {
        0.0
    } else {
        (0.16 + 0.26 * input.throttle) * ((kin.speed - 10.0) / 18.0).clamp(0.0, 1.0)
    };
    let excess = (nose_slip.abs() - target_drift).max(0.0) * nose_slip.signum();
    let spring_gain = if recovering {
        SLIDE_SPRING_RECOVER
    } else {
        SLIDE_SPRING_DRIFT
    };
    let damp_scale = ((nose_slip.abs() - 0.06) / 0.14).clamp(0.0, 1.0);
    let damp_gain = if recovering {
        SLIDE_DAMP_RECOVER
    } else {
        SLIDE_DAMP_DRIFT
    };
    let stability_scale = params.slide_stability / DEFAULT_SLIDE_STABILITY;
    stability_scale * (spring_gain * excess + damp_gain * damp_scale * body_slip_rate)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track::Track;

    #[test]
    fn tire_lateral_force_peaks_and_decays_smoothly() {
        let fz = 6000.0;
        let mu = 1.6;
        let peak = 0.19;
        let post_peak = 0.78;

        assert_eq!(tire_lateral_force(0.0, fz, mu, peak, post_peak), 0.0);
        let at_peak = tire_lateral_force(peak, fz, mu, peak, post_peak);
        assert!((at_peak - mu * fz).abs() < 1e-2);

        let past_peak = tire_lateral_force(peak * 3.0, fz, mu, peak, post_peak);
        assert!(past_peak < at_peak);
        assert!(past_peak > mu * fz * post_peak);

        let neg = tire_lateral_force(-peak, fz, mu, peak, post_peak);
        assert!((neg + at_peak).abs() < 1e-2);
    }

    #[test]
    fn slide_stability_yaw_scales_with_param_and_disables_at_zero() {
        let track = Track::test_pad();
        let mut car = CarState::at_start(&track);
        car.angular_vel = 0.9;
        let kin = StepKinematics {
            fwd: car.forward(),
            left: car.left(),
            v_long: 25.0,
            v_lat: 8.0,
            speed: (25.0_f32 * 25.0 + 8.0 * 8.0).sqrt(),
        };
        let steering = SteeringResult {
            body_slip: 8.0_f32.atan2(25.0),
            is_recentering: true,
            slide_countersteer: false,
        };
        let input = CarInput::default();

        let default_params = CarParams::default();
        let base_yaw =
            compute_slide_stability_yaw(&car, input, steering, &kin, (0.0, 0.0), &default_params);
        assert!(base_yaw.abs() > 0.5);

        let zero_params = CarParams {
            slide_stability: 0.0,
            ..default_params.clone()
        };
        assert_eq!(
            compute_slide_stability_yaw(&car, input, steering, &kin, (0.0, 0.0), &zero_params),
            0.0
        );

        let double_params = CarParams {
            slide_stability: DEFAULT_SLIDE_STABILITY * 2.0,
            ..default_params
        };
        let double_yaw =
            compute_slide_stability_yaw(&car, input, steering, &kin, (0.0, 0.0), &double_params);
        assert!((double_yaw - base_yaw * 2.0).abs() < 1e-5);
    }
}
