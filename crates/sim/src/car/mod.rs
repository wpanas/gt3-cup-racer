//! Deterministic Porsche 911 GT3 Cup vehicle physics and integration loop.

mod collision;
mod params;
mod powertrain;
mod state;
mod steering;
mod tires;

#[cfg(test)]
mod tests;

use glam::Vec2;

use crate::track::Track;

use collision::resolve_barrier_collision;
use powertrain::compute_powertrain;
use state::compute_road_slope;
use steering::{SteeringResult, update_steering};
use tires::{
    AxleLoads, GRAVITY, SurfaceSample, TireForceInputs, TireForces, compute_axle_loads,
    compute_slide_stability_yaw, compute_slip_angles, compute_tire_forces, sample_surfaces,
};

pub use params::CarParams;
pub use state::{
    CAR_BOUNDING_RADIUS, CAR_HALF_LENGTH, CAR_HALF_WIDTH, CarInput, CarState, wrap_angle,
};

const YAW_DAMP_BASE: f32 = 450.0;
const YAW_DAMP_SPEED_SCALE: f32 = 32.0;
const YAW_DAMP_SPEED_CAP: f32 = 40.0;

const ACCEL_FILTER_RATE: f32 = 10.0;
const SUSP_BLEND_RATE: f32 = 12.0;
const PITCH_PER_ACCEL: f32 = 0.0028;
const MAX_VISUAL_PITCH: f32 = 0.045;
const ROLL_PER_ACCEL: f32 = 0.0042;
const MAX_VISUAL_ROLL: f32 = 0.08;

/// Car-local kinematic frame snapshot for a single physics step.
#[derive(Debug, Clone, Copy)]
pub(crate) struct StepKinematics {
    pub fwd: Vec2,
    pub left: Vec2,
    pub v_long: f32,
    pub v_lat: f32,
    pub speed: f32,
}

/// Advances the Porsche GT Cup vehicle simulation by `dt` seconds.
pub fn step_car(
    state: &mut CarState,
    raw_input: CarInput,
    track: &Track,
    params: &CarParams,
    dt: f32,
) {
    let input = raw_input.clamped();
    state.throttle = input.throttle;
    state.wall_impact = 0.0;

    let fwd = state.forward();
    let left = state.left();
    let kin = StepKinematics {
        fwd,
        left,
        v_long: state.vel.dot(fwd),
        v_lat: state.vel.dot(left),
        speed: state.vel.length(),
    };

    let surfaces = sample_surfaces(state, track, params);
    let steering = update_steering(state, input, kin.v_long, kin.v_lat, kin.speed, params, dt);
    let loads = compute_axle_loads(state, &surfaces.center_proj, track.curb_width, &kin, params);
    let alpha = compute_slip_angles(state, &kin, params);
    let powertrain = compute_powertrain(state, input, kin.v_long, alpha.1, params);
    let tire_ctx = TireForceInputs {
        input,
        speed: kin.speed,
        steering,
        surfaces: &surfaces,
        loads: &loads,
        powertrain: &powertrain,
        alpha,
    };
    let forces = compute_tire_forces(state, &tire_ctx, params);

    let (accel_long, accel_lat) = integrate_body(
        state,
        &IntegrateInput {
            input,
            kin,
            steering,
            surfaces: &surfaces,
            loads: &loads,
            forces,
        },
        track,
        params,
        dt,
    );

    update_telemetry_and_suspension(
        state,
        input,
        kin.speed,
        (accel_long, accel_lat),
        forces,
        params,
        dt,
    );
}

struct IntegrateInput<'a> {
    input: CarInput,
    kin: StepKinematics,
    steering: SteeringResult,
    surfaces: &'a SurfaceSample,
    loads: &'a AxleLoads,
    forces: TireForces,
}

fn integrate_body(
    state: &mut CarState,
    ctx: &IntegrateInput<'_>,
    track: &Track,
    params: &CarParams,
    dt: f32,
) -> (f32, f32) {
    let lf = params.wheelbase * params.rear_weight_bias;
    let lr = params.wheelbase * (1.0 - params.rear_weight_bias);

    // Total forces in car local frame (x = forward, y = left).
    let aero_drag_force = -params.aero_drag * ctx.kin.v_long * ctx.kin.v_long.abs();
    let rolling_force =
        -ctx.surfaces.avg_rolling_drag * ctx.loads.total_weight * ctx.kin.v_long.clamp(-1.0, 1.0);

    let steer_cos = state.steer_angle.cos();
    let steer_sin = state.steer_angle.sin();

    let grav_fx = -params.mass * GRAVITY * ctx.loads.slope.sin_pitch();
    let grav_fy = -params.mass * GRAVITY * ctx.loads.slope.sin_roll();
    let total_fx_local = ctx.forces.fx_rear + ctx.forces.fx_front * steer_cos
        - ctx.forces.fy_front * steer_sin
        + aero_drag_force
        + rolling_force
        + grav_fx;
    let total_fy_local = ctx.forces.fy_rear
        + ctx.forces.fy_front * steer_cos
        + ctx.forces.fx_front * steer_sin
        + grav_fy;

    // Total yaw torque (positive = CCW / turning left).
    let front_lat_in_car = ctx.forces.fy_front * steer_cos + ctx.forces.fx_front * steer_sin;
    let yaw_damp_torque = params.yaw_damping
        * state.angular_vel
        * (YAW_DAMP_BASE + ctx.kin.speed.min(YAW_DAMP_SPEED_CAP) * YAW_DAMP_SPEED_SCALE);
    let yaw_torque = lf * front_lat_in_car - lr * ctx.forces.fy_rear - yaw_damp_torque;

    let accel_long = total_fx_local / params.mass;
    let accel_lat = total_fy_local / params.mass;
    let mut yaw_accel = yaw_torque / params.yaw_inertia;
    yaw_accel -= compute_slide_stability_yaw(
        state,
        ctx.input,
        ctx.steering,
        &ctx.kin,
        (accel_long, accel_lat),
        params,
    );

    // Integrate velocities.
    let new_v_long = ctx.kin.v_long + accel_long * dt;
    let new_v_lat = ctx.kin.v_lat + accel_lat * dt;
    state.angular_vel += yaw_accel * dt;

    // Low-speed settle damping to prevent creep or numerical jitter near standstill.
    if ctx.input.throttle < 0.02 && ctx.input.brake < 0.02 && ctx.kin.speed < 0.35 {
        let damp = (1.0 - 8.0 * dt).max(0.0);
        state.vel = (ctx.kin.fwd * new_v_long + ctx.kin.left * new_v_lat) * damp;
        state.angular_vel *= damp;
    } else if ctx.kin.speed < 1.2 && ctx.input.steer.abs() < 0.05 {
        state.vel = ctx.kin.fwd * new_v_long + ctx.kin.left * new_v_lat;
        state.angular_vel *= (1.0 - 6.0 * dt).max(0.0);
    } else {
        state.vel = ctx.kin.fwd * new_v_long + ctx.kin.left * new_v_lat;
    }

    state.heading = wrap_angle(state.heading + state.angular_vel * dt);
    state.pos += state.vel * dt;

    // Outer tire-wall / barrier collision using the car's oriented bounding box.
    let mut post_proj = track.project_point(state.pos);
    if post_proj.barrier_offset - post_proj.lateral.abs() < CAR_BOUNDING_RADIUS {
        resolve_barrier_collision(state, &post_proj, dt);
        post_proj = track.project_point(state.pos);
    }
    let post_slope =
        compute_road_slope(&post_proj, track.curb_width, state.forward(), state.left());
    state.elevation = post_proj.elevation;
    state.road_pitch = post_slope.road_pitch();
    state.road_roll = post_slope.road_roll();

    (accel_long, accel_lat)
}

fn update_telemetry_and_suspension(
    state: &mut CarState,
    input: CarInput,
    speed: f32,
    accel: (f32, f32),
    forces: TireForces,
    params: &CarParams,
    dt: f32,
) {
    let (accel_long, accel_lat) = accel;
    let accel_blend = (ACCEL_FILTER_RATE * dt).min(1.0);
    state.long_accel += (accel_long - state.long_accel) * accel_blend;
    state.lat_accel += (accel_lat - state.lat_accel) * accel_blend;
    state.speed_kmh = state.vel.length() * 3.6;

    // Pitch: braking (negative accel_long) pitches nose down (negative Z rotation).
    let target_pitch =
        (state.long_accel * PITCH_PER_ACCEL).clamp(-MAX_VISUAL_PITCH, MAX_VISUAL_PITCH);
    // Roll: turning left (+lat_accel) leans body right (+X rotation).
    let target_roll = (state.lat_accel * ROLL_PER_ACCEL).clamp(-MAX_VISUAL_ROLL, MAX_VISUAL_ROLL);
    let susp_blend = (SUSP_BLEND_RATE * dt).min(1.0);
    state.pitch += (target_pitch - state.pitch) * susp_blend;
    state.roll += (target_roll - state.roll) * susp_blend;

    // Normalized slip metrics for skidmarks, smoke, and HUD feedback.
    state.front_slip = if speed > 3.0 {
        (forces.alpha_f.abs() / params.peak_slip_angle).clamp(0.0, 2.5)
    } else {
        0.0
    };
    let wheelspin_slip = (forces.drive_ratio - 0.96).max(0.0) * 0.9;
    state.rear_slip = if speed > 3.0 {
        ((forces.alpha_r.abs() / params.peak_slip_angle) + wheelspin_slip).clamp(0.0, 2.8)
    } else if input.throttle > 0.8 && speed > 0.5 {
        wheelspin_slip.clamp(0.0, 1.0)
    } else {
        0.0
    };
    state.rear_slip_angle = forces.alpha_r;
}
