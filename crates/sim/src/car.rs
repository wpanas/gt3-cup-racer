use glam::Vec2;

use crate::track::{SurfaceType, Track, TrackProjection};

/// Tunable Porsche 911 GT3 Cup handling and powertrain parameters.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct CarParams {
    /// Vehicle mass in kg.
    pub mass: f32,
    /// Yaw moment of inertia in kg*m^2.
    pub yaw_inertia: f32,
    /// Wheelbase in meters.
    pub wheelbase: f32,
    /// Track width (left-right wheel separation) in meters.
    pub track_width: f32,
    /// Center of gravity height in meters (drives longitudinal/lateral weight transfer).
    pub cg_height: f32,
    /// Static rear axle weight fraction (`0.56` = classic rear-biased 911 GT3 Cup).
    pub rear_weight_bias: f32,
    /// Peak engine driving force at rear wheels in Newtons (1st gear multiplied via torque curve).
    pub max_engine_force: f32,
    /// Maximum braking force across all 4 wheels in Newtons.
    pub max_brake_force: f32,
    /// Front brake bias (`0.61` -> trail-braking loads front & lets rear rotate).
    pub brake_bias_front: f32,
    /// Aerodynamic drag coefficient `0.5 * rho * Cd * A`.
    pub aero_drag: f32,
    /// Aerodynamic downforce coefficient `0.5 * rho * Cl * A` (adds tire vertical load with v^2).
    pub aero_downforce: f32,
    /// Maximum low-speed steering angle in radians.
    pub max_steer_angle: f32,
    /// High-speed steering lock attenuation factor.
    pub high_speed_steer_factor: f32,
    /// Steering input slew rate (rad/s).
    pub steer_rate: f32,
    /// Countersteer snap rate multiplier when steering against yaw velocity.
    pub countersteer_assist: f32,
    /// Tire peak slip angle in radians (~10 degrees).
    pub peak_slip_angle: f32,
    /// Front tire peak friction coefficient on asphalt.
    pub lateral_grip_front: f32,
    /// Rear tire peak friction coefficient on asphalt.
    pub lateral_grip_rear: f32,
    /// Fraction of peak grip retained well past peak slip angle (lower = livelier oversteer).
    pub post_peak_grip_ratio: f32,
    /// Rear traction circle coupling: how aggressively wheelspin/throttle erodes rear lateral grip.
    pub combined_slip_factor: f32,
    /// Natural angular damping (aerodynamic/tire aligning stability).
    pub yaw_damping: f32,
    /// Extra steering lock (fraction of the speed-sensitive turn-in lock) applied beyond the
    /// direction of travel when countersteering a slide.
    pub countersteer_bite: f32,
    /// Fraction of drive force cut when the rear tires slide well past their peak slip angle
    /// (GT Cup cars run traction control; `0` disables it).
    pub traction_control: f32,
    /// Slide stabilization gain (1/s) damping body-slip rate once the rear is sliding.
    pub slide_stability: f32,
}

impl Default for CarParams {
    fn default() -> Self {
        Self {
            mass: 1260.0,
            yaw_inertia: 1780.0,
            wheelbase: 2.46,
            track_width: 1.90,
            cg_height: 0.34,
            rear_weight_bias: 0.54,
            max_engine_force: 12000.0,
            max_brake_force: 22500.0,
            brake_bias_front: 0.65,
            aero_drag: 0.50,
            aero_downforce: 3.2,
            max_steer_angle: 0.54,
            high_speed_steer_factor: 0.028,
            steer_rate: 3.2,
            countersteer_assist: 2.2,
            peak_slip_angle: 0.19,
            lateral_grip_front: 1.66,
            lateral_grip_rear: 1.62,
            post_peak_grip_ratio: 0.78,
            combined_slip_factor: 0.38,
            yaw_damping: 0.82,
            countersteer_bite: 0.25,
            traction_control: 0.35,
            slide_stability: 4.2,
        }
    }
}

fn clamp_finite(v: f32, default: f32, min: f32, max: f32) -> f32 {
    if v.is_finite() {
        v.clamp(min, max)
    } else {
        default
    }
}

impl CarParams {
    /// Clamps all tunable parameters into safe, finite physical ranges so hot-reloaded JSON
    /// edits can never introduce NaNs, zero-division, or unstable simulation blowups.
    #[must_use]
    pub fn sanitized(mut self) -> Self {
        let d = Self::default();
        self.mass = clamp_finite(self.mass, d.mass, 500.0, 3000.0);
        self.yaw_inertia = clamp_finite(self.yaw_inertia, d.yaw_inertia, 500.0, 5000.0);
        self.wheelbase = clamp_finite(self.wheelbase, d.wheelbase, 1.5, 4.0);
        self.track_width = clamp_finite(self.track_width, d.track_width, 1.2, 2.6);
        self.cg_height = clamp_finite(self.cg_height, d.cg_height, 0.1, 1.0);
        self.rear_weight_bias = clamp_finite(self.rear_weight_bias, d.rear_weight_bias, 0.3, 0.7);
        self.max_engine_force =
            clamp_finite(self.max_engine_force, d.max_engine_force, 2000.0, 30000.0);
        self.max_brake_force =
            clamp_finite(self.max_brake_force, d.max_brake_force, 5000.0, 50000.0);
        self.brake_bias_front = clamp_finite(self.brake_bias_front, d.brake_bias_front, 0.4, 0.85);
        self.aero_drag = clamp_finite(self.aero_drag, d.aero_drag, 0.05, 2.0);
        self.aero_downforce = clamp_finite(self.aero_downforce, d.aero_downforce, 0.0, 12.0);
        self.max_steer_angle = clamp_finite(self.max_steer_angle, d.max_steer_angle, 0.15, 0.95);
        self.high_speed_steer_factor = clamp_finite(
            self.high_speed_steer_factor,
            d.high_speed_steer_factor,
            0.0,
            0.2,
        );
        self.steer_rate = clamp_finite(self.steer_rate, d.steer_rate, 0.5, 12.0);
        self.countersteer_assist =
            clamp_finite(self.countersteer_assist, d.countersteer_assist, 0.5, 6.0);
        self.peak_slip_angle = clamp_finite(self.peak_slip_angle, d.peak_slip_angle, 0.05, 0.45);
        self.lateral_grip_front =
            clamp_finite(self.lateral_grip_front, d.lateral_grip_front, 0.5, 3.5);
        self.lateral_grip_rear =
            clamp_finite(self.lateral_grip_rear, d.lateral_grip_rear, 0.5, 3.5);
        self.post_peak_grip_ratio =
            clamp_finite(self.post_peak_grip_ratio, d.post_peak_grip_ratio, 0.3, 1.0);
        self.combined_slip_factor =
            clamp_finite(self.combined_slip_factor, d.combined_slip_factor, 0.0, 0.95);
        self.yaw_damping = clamp_finite(self.yaw_damping, d.yaw_damping, 0.0, 3.0);
        self.countersteer_bite =
            clamp_finite(self.countersteer_bite, d.countersteer_bite, 0.0, 1.0);
        self.traction_control = clamp_finite(self.traction_control, d.traction_control, 0.0, 1.0);
        self.slide_stability = clamp_finite(self.slide_stability, d.slide_stability, 0.0, 12.0);
        self
    }
}

/// Normalized driver inputs for one fixed step.
#[derive(Debug, Clone, Copy, Default)]
pub struct CarInput {
    /// `0.0..=1.0`
    pub throttle: f32,
    /// `0.0..=1.0`
    pub brake: f32,
    /// `-1.0` = full right, `+1.0` = full left.
    pub steer: f32,
}

impl CarInput {
    #[must_use]
    pub fn clamped(self) -> Self {
        Self {
            throttle: self.throttle.clamp(0.0, 1.0),
            brake: self.brake.clamp(0.0, 1.0),
            steer: self.steer.clamp(-1.0, 1.0),
        }
    }
}

/// Complete dynamic state of the GT Cup car.
#[derive(Debug, Clone)]
pub struct CarState {
    /// World 2D position `(x, z)` in meters.
    pub pos: Vec2,
    /// World 2D velocity `(vx, vz)` in m/s.
    pub vel: Vec2,
    /// Heading angle in radians (`0` = facing `+X`, positive = turning left toward `-Z`).
    pub heading: f32,
    /// Yaw angular velocity in rad/s (positive = turning left).
    pub angular_vel: f32,
    /// Current front wheel steer angle in radians (positive = left).
    pub steer_angle: f32,
    /// Last longitudinal acceleration in m/s^2 (used for dynamic weight transfer & pitch).
    pub long_accel: f32,
    /// Last lateral acceleration in m/s^2 (used for dynamic roll).
    pub lat_accel: f32,
    /// Visual suspension pitch in radians (positive = nose up).
    pub pitch: f32,
    /// Visual suspension roll in radians (positive = leans right).
    pub roll: f32,
    /// Current sequential gearbox gear (`1..=6`).
    pub gear: u8,
    /// Engine RPM (`1800..=8600`).
    pub rpm: f32,
    /// Forward speed in km/h.
    pub speed_kmh: f32,
    /// Normalized front slip intensity (`0..2+`).
    pub front_slip: f32,
    /// Normalized rear slip intensity (`0..2+`).
    pub rear_slip: f32,
    /// Current rear slip angle in radians (signed).
    pub rear_slip_angle: f32,
    /// True when brakes are actively engaged.
    pub is_braking: bool,
    /// Last clamped throttle input (`0.0..=1.0`).
    pub throttle: f32,
    /// Barrier collision normal impact speed in m/s on the last step (`0.0` if no hit).
    pub wall_impact: f32,
    /// Surface beneath `[FL, FR, RL, RR]` tires.
    pub wheel_surfaces: [SurfaceType; 4],
    /// Surface beneath the car center.
    pub surface: SurfaceType,
    /// World vertical height `y` (meters) of the road surface under the car.
    pub elevation: f32,
    /// Road longitudinal pitch angle in radians (positive = uphill / nose up).
    pub road_pitch: f32,
    /// Road lateral roll angle in radians (positive = left side higher / leans right).
    pub road_roll: f32,
    /// Effective vertical load multiplier from road slope + crest/dip vertical curvature (`1.0` = flat).
    pub vertical_load_factor: f32,
}

impl CarState {
    pub fn at_start(track: &Track) -> Self {
        Self::at_track_s(track, 0.0, 0.0)
    }

    /// Spawns the car on the track centerline at arc-length `s` with forward rolling `speed_mps`.
    pub fn at_track_s(track: &Track, s: f32, speed_mps: f32) -> Self {
        let sample = track.sample_at_s(s);
        let proj = track.project_point(sample.pos);
        let heading = (-sample.tangent.y).atan2(sample.tangent.x);
        let fwd = Vec2::new(heading.cos(), -heading.sin());
        let left = Vec2::new(-heading.sin(), -heading.cos());
        let dh_n = if proj.lateral.abs() <= proj.half_width + track.curb_width {
            -proj.bank.tan()
        } else {
            0.0
        };
        let grad_h = proj.tangent * proj.grade + proj.normal * dh_n;
        let speed = speed_mps.max(0.0);
        let mut state = Self {
            pos: sample.pos,
            vel: sample.tangent * speed,
            heading,
            angular_vel: 0.0,
            steer_angle: 0.0,
            long_accel: 0.0,
            lat_accel: 0.0,
            pitch: 0.0,
            roll: 0.0,
            gear: 1,
            rpm: 2100.0,
            speed_kmh: speed * 3.6,
            front_slip: 0.0,
            rear_slip: 0.0,
            rear_slip_angle: 0.0,
            is_braking: false,
            throttle: 0.0,
            wall_impact: 0.0,
            wheel_surfaces: [proj.surface; 4],
            surface: proj.surface,
            elevation: proj.elevation,
            road_pitch: grad_h.dot(fwd).atan(),
            road_roll: grad_h.dot(left).atan(),
            vertical_load_factor: 1.0,
        };
        if speed > 0.0 {
            update_gearbox(&mut state, speed);
        }
        state
    }

    /// Forward unit vector in `(x, z)` matching `Quat::from_rotation_y(heading) * Vec3::X`.
    #[inline]
    pub fn forward(&self) -> Vec2 {
        Vec2::new(self.heading.cos(), -self.heading.sin())
    }

    /// Left unit vector in `(x, z)` matching `Quat::from_rotation_y(heading) * (-Vec3::Z)`.
    #[inline]
    pub fn left(&self) -> Vec2 {
        Vec2::new(-self.heading.sin(), -self.heading.cos())
    }

    /// World `(x, z)` coordinates of `[FL, FR, RL, RR]` tires.
    pub fn wheel_positions(&self, params: &CarParams) -> [Vec2; 4] {
        let fwd = self.forward();
        let left = self.left();
        let half_wb_f = params.wheelbase * params.rear_weight_bias;
        let half_wb_r = params.wheelbase * (1.0 - params.rear_weight_bias);
        let half_tw = params.track_width * 0.5;
        [
            self.pos + fwd * half_wb_f + left * half_tw,
            self.pos + fwd * half_wb_f - left * half_tw,
            self.pos - fwd * half_wb_r + left * half_tw,
            self.pos - fwd * half_wb_r - left * half_tw,
        ]
    }
}

/// Gear max speed reference (m/s) for a 6-speed Porsche GT3 Cup sequential box.
const GEAR_MAX_SPEEDS: [f32; 6] = [19.5, 29.0, 39.0, 50.0, 62.0, 76.0];

/// Car collision footprint half-extents (meters) matching the sculpted GT Cup body.
pub const CAR_HALF_LENGTH: f32 = 2.25;
pub const CAR_HALF_WIDTH: f32 = 1.00;
pub const CAR_BOUNDING_RADIUS: f32 = 2.50;

/// Coulomb wall friction coefficient for barrier impacts.
const WALL_FRICTION: f32 = 0.75;
/// Normal impact speed (m/s) below which restitution is zero (prevents resting bounce creep).
const WALL_RESTITUTION_MIN_SPEED: f32 = 2.0;
/// Maximum restitution coefficient for hard barrier hits.
const WALL_RESTITUTION_MAX: f32 = 0.15;

/// Advances the Porsche GT Cup vehicle simulation by `dt` seconds.
#[expect(
    clippy::too_many_lines,
    clippy::cognitive_complexity,
    reason = "tech-debt: pre-existing oversized function; split in follow-up refactor"
)]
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

    let v_long = state.vel.dot(fwd);
    let v_lat = state.vel.dot(left);
    let speed = state.vel.length();

    // Sample surface under all 4 wheels so 2-wheels-off behaves naturally.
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
    let front_surface_grip = front_grip_sum * 0.5;
    let rear_surface_grip = rear_grip_sum * 0.5;
    let avg_rolling_drag = rolling_drag_sum * 0.25;

    let center_proj = track.project_point(state.pos);
    state.surface = center_proj.surface;

    // Speed-sensitive turn-in lock, velocity-referenced turn-in & countersteering,
    // and natural caster self-alignment when steering is released during a slide.
    let turn_in_lock = params.max_steer_angle
        / (1.0 + params.high_speed_steer_factor * 0.85 * speed + 0.00035 * speed * speed);
    let is_recentering = input.steer.abs() < 0.05;
    // Signed angle of the car's velocity relative to its nose (negative when nose points left
    // of velocity during a left-turn oversteer slide). Steering in the same sign as `body_slip`
    // points the front wheels back toward the direction of travel (countersteering).
    let body_slip = if v_long > 4.0 {
        v_lat.atan2(v_long)
    } else {
        0.0
    };
    let slide_countersteer = input.steer * body_slip > 0.0 && body_slip.abs() > 0.08;
    let manual_countersteer = input.steer * state.angular_vel < -0.05 || slide_countersteer;
    let target_steer = if is_recentering && v_long > 4.0 {
        let caster_limit = params.max_steer_angle * 0.85;
        (body_slip * 0.92).clamp(-caster_limit, caster_limit)
    } else if slide_countersteer && v_long > 4.0 {
        // Countersteer assist: digital (keyboard) full opposite lock aims the front wheels
        // along the direction of travel plus a modest extra bite, instead of slamming full
        // mechanical lock (which over-corrects into a tank-slapper at speed).
        let lock =
            (body_slip.abs() + turn_in_lock * params.countersteer_bite).min(params.max_steer_angle);
        input.steer * lock
    } else if manual_countersteer && v_long <= 4.0 {
        input.steer * params.max_steer_angle
    } else if v_long > 4.0 {
        (body_slip * 0.60 + input.steer * turn_in_lock)
            .clamp(-params.max_steer_angle, params.max_steer_angle)
    } else {
        input.steer * turn_in_lock
    };
    let is_countersteering =
        target_steer * state.angular_vel < -0.05 || (target_steer * state.steer_angle < -0.005);
    let speed_rate_scale = 1.0 / (1.0 + 0.020 * speed);
    let steer_rate = if is_countersteering {
        params.steer_rate * params.countersteer_assist
    } else if is_recentering {
        params.steer_rate * 2.1
    } else {
        params.steer_rate * 1.30 * speed_rate_scale
    };
    let max_delta = steer_rate * dt;
    state.steer_angle += (target_steer - state.steer_angle).clamp(-max_delta, max_delta);

    // Geometry distances from CG to front and rear axles.
    let lf = params.wheelbase * params.rear_weight_bias;
    let lr = params.wheelbase * (1.0 - params.rear_weight_bias);

    // Dynamic vertical axle loads (N) including road slope, crest/dip vertical curvature,
    // aero downforce, and longitudinal weight transfer.
    let g = 9.81;
    let dh_n = if center_proj.lateral.abs() <= center_proj.half_width + track.curb_width {
        -center_proj.bank.tan()
    } else {
        0.0
    };
    let grad_h = center_proj.tangent * center_proj.grade + center_proj.normal * dh_n;
    let slope_fwd = grad_h.dot(fwd);
    let slope_left = grad_h.dot(left);
    let sin_pitch = slope_fwd / (1.0 + slope_fwd * slope_fwd).sqrt();
    let sin_roll = slope_left / (1.0 + slope_left * slope_left).sqrt();
    let cos_slope = (1.0 / (1.0 + grad_h.length_squared())).sqrt();

    let v_along_track = state.vel.dot(center_proj.tangent);
    let a_vert = v_along_track * v_along_track * center_proj.vertical_curvature;
    let g_eff = (g * cos_slope + a_vert).clamp(0.45 * g, 1.55 * g);
    state.vertical_load_factor = g_eff / g;

    let total_weight = params.mass * g_eff + params.aero_downforce * v_long.max(0.0).powi(2);
    let slope_transfer = (params.mass * g * sin_pitch * params.cg_height) / params.wheelbase;
    let transfer =
        (params.mass * state.long_accel * params.cg_height) / params.wheelbase + slope_transfer;
    let fz_front = (total_weight * (1.0 - params.rear_weight_bias) - transfer).max(1200.0);
    let fz_rear = (total_weight * params.rear_weight_bias + transfer).max(1200.0);

    // Tire slip angles via atan2 (bounded cleanly at all slip angles & guarded near standstill).
    let (alpha_f, alpha_r) = if speed < 0.6 {
        (0.0, 0.0)
    } else {
        let sign = if v_long >= -0.1 { 1.0 } else { -1.0 };
        let v_x = v_long.abs().max(2.0);
        let vf_lat = v_lat + state.angular_vel * lf;
        let vr_lat = v_lat - state.angular_vel * lr;
        let a_f = wrap_angle(sign * state.steer_angle - vf_lat.atan2(v_x));
        let a_r = -vr_lat.atan2(v_x);
        (a_f, a_r)
    };

    // Gearbox & engine force calculation.
    update_gearbox(state, v_long.max(0.0));
    let engine_curve = torque_curve(state.rpm);
    // Lower gears punch harder out of corners, higher gears taper cleanly up to ~250 km/h.
    let gear_mult = match state.gear {
        1 => 1.20,
        2 => 1.06,
        3 => 0.94,
        4 => 0.82,
        5 => 0.70,
        _ => 0.58,
    };
    // Gentle GT3 Cup traction control: progressively trims drive force when the rear
    // slides well past peak slip so staying on the gas during a slide doesn't guarantee a spin.
    let tc_excess = ((alpha_r.abs() - params.peak_slip_angle * 1.1)
        / (params.peak_slip_angle * 1.4))
        .clamp(0.0, 1.0);
    let tc_scale = 1.0 - params.traction_control * 0.45 * tc_excess;
    let drive_force_raw =
        input.throttle * params.max_engine_force * gear_mult * engine_curve * tc_scale;

    // Braking & reverse logic: S/Down brakes when moving forward; engages gentle reverse when stopped.
    let mut brake_front = 0.0;
    let mut brake_rear = 0.0;
    let mut reverse_force = 0.0;
    state.is_braking = input.brake > 0.05 && v_long > 0.4;

    if input.brake > 0.05 {
        if v_long > 0.8 {
            let total_brake = input.brake * params.max_brake_force;
            brake_front = -total_brake * params.brake_bias_front;
            brake_rear = -total_brake * (1.0 - params.brake_bias_front);
        } else if v_long > -12.0 && input.throttle < 0.05 {
            reverse_force = -input.brake * params.max_engine_force * 0.42;
        }
    }

    // Clamp longitudinal wheel forces to available longitudinal tire grip.
    let max_fx_front = params.lateral_grip_front * front_surface_grip * fz_front;
    let max_fx_rear = params.lateral_grip_rear * rear_surface_grip * fz_rear;
    let fx_front = brake_front.clamp(-max_fx_front, max_fx_front);
    let fx_rear_desired = drive_force_raw + brake_rear + reverse_force;
    let fx_rear = fx_rear_desired.clamp(-max_fx_rear * 1.15, max_fx_rear * 1.15);

    // Lateral tire forces via smooth nonlinear Pacejka-style saturation curve.
    let mu_f = params.lateral_grip_front * front_surface_grip;
    let mu_r = params.lateral_grip_rear * rear_surface_grip;

    // Combined friction ellipse: heavy braking reduces front cornering grip;
    // excessive entry speed + heavy load erodes rear lateral grip progressively.
    let front_usage = (fx_front.abs() / max_fx_front.max(1.0)).clamp(0.0, 0.92);
    let front_lat_cap = (1.0 - 0.72 * front_usage * front_usage).max(0.36).sqrt();

    let drive_ratio = (drive_force_raw / max_fx_rear.max(1.0)).clamp(0.0, 1.15);
    let brake_ratio = (brake_rear.abs() / max_fx_rear.max(1.0)).clamp(0.0, 0.55);
    let rear_long_ratio = drive_ratio.max(brake_ratio);
    let base_rear_lat_cap = (1.0 - params.combined_slip_factor * rear_long_ratio * rear_long_ratio)
        .max(0.45)
        .sqrt();

    let lat_g = state.lat_accel.abs() / g;
    let steering_into_turn = !slide_countersteer && !is_recentering;
    let speed_drift = ((speed - 13.0) / 14.0).clamp(0.0, 1.0);
    let corner_drift = ((lat_g - 0.76) / 0.36).clamp(0.0, 1.0);
    let throttle_drift = if steering_into_turn {
        (input.throttle * 0.80 + body_slip.abs().min(0.35) * 0.7).clamp(0.0, 1.0)
    } else {
        (rear_long_ratio * 0.40).clamp(0.0, 1.0)
    };
    let load_sensitivity_drop = corner_drift * speed_drift * throttle_drift * 0.48;
    let rear_lat_cap = (base_rear_lat_cap * (1.0 - load_sensitivity_drop)).max(0.50);

    let fy_front = tire_lateral_force(
        alpha_f,
        fz_front,
        mu_f * front_lat_cap,
        params.peak_slip_angle,
        params.post_peak_grip_ratio,
    );
    let fy_rear = tire_lateral_force(
        alpha_r,
        fz_rear,
        mu_r * rear_lat_cap,
        params.peak_slip_angle * 1.02,
        0.82,
    );

    // Total forces in car local frame (x = forward, y = left).
    let aero_drag_force = -params.aero_drag * v_long * v_long.abs();
    let rolling_force = -avg_rolling_drag * total_weight * v_long.clamp(-1.0, 1.0);

    let steer_cos = state.steer_angle.cos();
    let steer_sin = state.steer_angle.sin();

    let grav_fx = -params.mass * g * sin_pitch;
    let grav_fy = -params.mass * g * sin_roll;
    let total_fx_local = fx_rear + fx_front * steer_cos - fy_front * steer_sin
        + aero_drag_force
        + rolling_force
        + grav_fx;
    let total_fy_local = fy_rear + fy_front * steer_cos + fx_front * steer_sin + grav_fy;

    // Total yaw torque (positive = CCW / turning left).
    let front_lat_in_car = fy_front * steer_cos + fx_front * steer_sin;
    let yaw_damp_torque = params.yaw_damping * state.angular_vel * (450.0 + speed.min(40.0) * 32.0);
    let yaw_torque = lf * front_lat_in_car - lr * fy_rear - yaw_damp_torque;

    let accel_long = total_fx_local / params.mass;
    let accel_lat = total_fy_local / params.mass;
    let mut yaw_accel = yaw_torque / params.yaw_inertia;

    // Slide stability: elastic whole-car drift-angle envelope + body-slip rate damping so
    // keyboard powerslides stay progressive, controllable, and resist snap spins.
    if speed > 5.0 && v_long > 1.0 {
        let speed_sq = speed * speed;
        let path_rate = (v_long * accel_lat - v_lat * accel_long) / speed_sq;
        let body_slip_rate = state.angular_vel - path_rate;
        let nose_slip = -body_slip;
        let target_drift = if is_recentering || slide_countersteer {
            0.0
        } else {
            (0.16 + 0.26 * input.throttle) * ((speed - 10.0) / 18.0).clamp(0.0, 1.0)
        };
        let excess = (nose_slip.abs() - target_drift).max(0.0) * nose_slip.signum();
        let spring_gain = if is_recentering || slide_countersteer {
            14.0
        } else {
            18.0
        };
        let damp_scale = ((nose_slip.abs() - 0.06) / 0.14).clamp(0.0, 1.0);
        let damp_gain = if is_recentering || slide_countersteer {
            5.8
        } else {
            3.2
        };
        yaw_accel -= spring_gain * excess + damp_gain * damp_scale * body_slip_rate;
    }

    // Integrate velocities.
    let new_v_long = v_long + accel_long * dt;
    let new_v_lat = v_lat + accel_lat * dt;
    state.angular_vel += yaw_accel * dt;

    // Low-speed settle damping to prevent creep or numerical jitter near standstill.
    if input.throttle < 0.02 && input.brake < 0.02 && speed < 0.35 {
        let damp = (1.0 - 8.0 * dt).max(0.0);
        state.vel = (fwd * new_v_long + left * new_v_lat) * damp;
        state.angular_vel *= damp;
    } else if speed < 1.2 && input.steer.abs() < 0.05 {
        state.vel = fwd * new_v_long + left * new_v_lat;
        state.angular_vel *= (1.0 - 6.0 * dt).max(0.0);
    } else {
        state.vel = fwd * new_v_long + left * new_v_lat;
    }

    state.heading = wrap_angle(state.heading + state.angular_vel * dt);
    state.pos += state.vel * dt;

    // Outer tire-wall / barrier collision using the car's oriented bounding box.
    let mut post_proj = track.project_point(state.pos);
    if post_proj.barrier_offset - post_proj.lateral.abs() < CAR_BOUNDING_RADIUS {
        resolve_barrier_collision(state, &post_proj, dt);
        post_proj = track.project_point(state.pos);
    }
    let post_fwd = state.forward();
    let post_left = state.left();
    let post_dh_n = if post_proj.lateral.abs() <= post_proj.half_width + track.curb_width {
        -post_proj.bank.tan()
    } else {
        0.0
    };
    let post_grad_h = post_proj.tangent * post_proj.grade + post_proj.normal * post_dh_n;
    state.elevation = post_proj.elevation;
    state.road_pitch = post_grad_h.dot(post_fwd).atan();
    state.road_roll = post_grad_h.dot(post_left).atan();

    // Telemetry & visual suspension dynamics.
    state.long_accel = state.long_accel + (accel_long - state.long_accel) * (10.0 * dt).min(1.0);
    state.lat_accel = state.lat_accel + (accel_lat - state.lat_accel) * (10.0 * dt).min(1.0);
    state.speed_kmh = state.vel.length() * 3.6;

    // Pitch: braking (negative accel_long) pitches nose down (negative Z rotation).
    let target_pitch = (state.long_accel * 0.0028).clamp(-0.045, 0.045);
    // Roll: turning left (+lat_accel) leans body right (+X rotation).
    let target_roll = (state.lat_accel * 0.0042).clamp(-0.08, 0.08);
    let susp_blend = (12.0 * dt).min(1.0);
    state.pitch += (target_pitch - state.pitch) * susp_blend;
    state.roll += (target_roll - state.roll) * susp_blend;

    // Normalized slip metrics for skidmarks, smoke, and HUD feedback.
    state.front_slip = if speed > 3.0 {
        (alpha_f.abs() / params.peak_slip_angle).clamp(0.0, 2.5)
    } else {
        0.0
    };
    let wheelspin_slip = (drive_ratio - 0.96).max(0.0) * 0.9;
    state.rear_slip = if speed > 3.0 {
        ((alpha_r.abs() / params.peak_slip_angle) + wheelspin_slip).clamp(0.0, 2.8)
    } else if input.throttle > 0.8 && speed > 0.5 {
        wheelspin_slip.clamp(0.0, 1.0)
    } else {
        0.0
    };
    state.rear_slip_angle = alpha_r;
}

/// Resolves collision between the car's oriented bounding box and the outer barrier.
fn resolve_barrier_collision(state: &mut CarState, post_proj: &TrackProjection, dt: f32) {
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

/// Smooth nonlinear tire force curve with a controllable drop-off past `peak_slip`.
fn tire_lateral_force(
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

fn update_gearbox(state: &mut CarState, v_forward: f32) {
    let mut gear = state.gear.clamp(1, 6);
    loop {
        let max_v = GEAR_MAX_SPEEDS[(gear - 1) as usize];
        let min_v = if gear == 1 {
            0.0
        } else {
            GEAR_MAX_SPEEDS[(gear - 2) as usize] * 0.80
        };
        if v_forward > max_v * 0.95 && gear < 6 {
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

pub fn wrap_angle(mut a: f32) -> f32 {
    while a > std::f32::consts::PI {
        a -= std::f32::consts::TAU;
    }
    while a < -std::f32::consts::PI {
        a += std::f32::consts::TAU;
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steering_left_turns_into_minus_z() {
        let track = Track::stuttgart_cup_ring();
        let params = CarParams::default();
        let mut car = CarState::at_start(&track);
        // Give car forward velocity along +X, then steer left (+1.0).
        car.vel = Vec2::new(22.0, 0.0);
        for _ in 0..30 {
            step_car(
                &mut car,
                CarInput {
                    throttle: 0.4,
                    brake: 0.0,
                    steer: 1.0,
                },
                &track,
                &params,
                1.0 / 120.0,
            );
        }
        assert!(
            car.heading > 0.05,
            "Left steer should increase heading, got {}",
            car.heading
        );
        assert!(
            car.pos.y < -120.0,
            "Left turn from +X should move toward -Z, got z={}",
            car.pos.y
        );
    }

    #[test]
    fn car_accelerates_and_brakes_cleanly() {
        let track = Track::stuttgart_cup_ring();
        let params = CarParams::default();
        let mut car = CarState::at_start(&track);
        let dt = 1.0 / 120.0;

        for _ in 0..480 {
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
        assert!(
            car.speed_kmh > 130.0,
            "Car should reach >130 km/h in 4s, got {:.1}",
            car.speed_kmh
        );

        let peak_speed = car.speed_kmh;
        for _ in 0..240 {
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
        assert!(
            car.speed_kmh < peak_speed * 0.25,
            "Braking should sharply reduce speed, got {:.1}",
            car.speed_kmh
        );
    }

    #[test]
    fn pushing_too_hard_can_lose_the_rear() {
        let track = Track::test_pad();
        let params = CarParams::default();
        let mut car = CarState::at_start(&track);
        // Enter corner fast (~105 km/h) and stay on full throttle + steering -> breaks rear loose.
        car.vel = Vec2::new(29.0, 0.0);
        let dt = 1.0 / 120.0;
        let mut max_rear_slip_deg = 0.0f32;
        let mut max_yaw_rate = 0.0f32;
        let mut hit_wall = false;

        for _ in 0..180 {
            step_car(
                &mut car,
                CarInput {
                    throttle: 1.0,
                    brake: 0.0,
                    steer: 1.0,
                },
                &track,
                &params,
                dt,
            );
            max_rear_slip_deg = max_rear_slip_deg.max(car.rear_slip_angle.abs().to_degrees());
            max_yaw_rate = max_yaw_rate.max(car.angular_vel.abs());
            hit_wall |= car.wall_impact > 0.0;
        }

        assert!(
            !hit_wall,
            "Oversteer test on test pad should not hit a barrier"
        );
        assert!(
            max_rear_slip_deg > 18.0,
            "Pushing full throttle + full steer at 105 km/h should break rear loose (>18 deg), got {max_rear_slip_deg:.1} deg"
        );
        assert!(
            max_rear_slip_deg < 60.0,
            "Oversteer should remain progressive and catchable (<60 deg), got {max_rear_slip_deg:.1} deg"
        );
        assert!(
            max_yaw_rate > 0.80,
            "Expected strong yaw rotation during oversteer, got {max_yaw_rate:.2} rad/s"
        );
    }

    #[test]
    fn normal_corner_exit_on_full_throttle_stays_planted() {
        let track = Track::stuttgart_cup_ring();
        let params = CarParams::default();
        let mut car = CarState::at_start(&track);
        car.vel = Vec2::new(17.0, 0.0);
        let dt = 1.0 / 120.0;
        let mut max_rear_slip_deg = 0.0f32;

        for _ in 0..72 {
            step_car(
                &mut car,
                CarInput {
                    throttle: 1.0,
                    brake: 0.0,
                    steer: 1.0,
                },
                &track,
                &params,
                dt,
            );
            max_rear_slip_deg = max_rear_slip_deg.max(car.rear_slip_angle.abs().to_degrees());
        }
        for _ in 0..72 {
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
            max_rear_slip_deg = max_rear_slip_deg.max(car.rear_slip_angle.abs().to_degrees());
        }

        let final_rear_slip_deg = car.rear_slip_angle.abs().to_degrees();
        assert!(
            max_rear_slip_deg < 13.0,
            "Normal corner exit should stay planted (<13 deg), got {max_rear_slip_deg:.1} deg"
        );
        assert!(
            final_rear_slip_deg < 4.5,
            "Car should straighten cleanly on exit (<4.5 deg), got {final_rear_slip_deg:.1} deg"
        );
        assert!(
            car.angular_vel.abs() < 0.25,
            "Yaw rate should settle cleanly (<0.25 rad/s), got {:.2}",
            car.angular_vel
        );
    }

    #[test]
    fn high_speed_lane_change_tap_stays_stable() {
        let track = Track::stuttgart_cup_ring();
        let params = CarParams::default();
        let mut car = CarState::at_start(&track);
        car.vel = Vec2::new(42.0, 0.0);
        let dt = 1.0 / 120.0;
        let mut max_rear_slip_deg = 0.0f32;

        for _ in 0..18 {
            step_car(
                &mut car,
                CarInput {
                    throttle: 1.0,
                    brake: 0.0,
                    steer: 1.0,
                },
                &track,
                &params,
                dt,
            );
            max_rear_slip_deg = max_rear_slip_deg.max(car.rear_slip_angle.abs().to_degrees());
        }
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
            max_rear_slip_deg = max_rear_slip_deg.max(car.rear_slip_angle.abs().to_degrees());
        }

        assert!(
            max_rear_slip_deg < 8.5,
            "High-speed steering tap should stay stable (<8.5 deg), got {max_rear_slip_deg:.1} deg"
        );
        assert!(
            car.angular_vel.abs() < 0.15,
            "Yaw rate should settle after high-speed tap (<0.15 rad/s), got {:.2}",
            car.angular_vel
        );
    }

    #[test]
    fn braking_while_steering_does_not_spin() {
        let track = Track::stuttgart_cup_ring();
        let params = CarParams::default();
        let mut car = CarState::at_start(&track);
        car.vel = Vec2::new(34.0, 0.0);
        let dt = 1.0 / 120.0;
        let mut max_rear_slip_deg = 0.0f32;
        let mut max_yaw_rate = 0.0f32;

        for _ in 0..72 {
            step_car(
                &mut car,
                CarInput {
                    throttle: 0.0,
                    brake: 1.0,
                    steer: 1.0,
                },
                &track,
                &params,
                dt,
            );
            max_rear_slip_deg = max_rear_slip_deg.max(car.rear_slip_angle.abs().to_degrees());
            max_yaw_rate = max_yaw_rate.max(car.angular_vel.abs());
        }

        assert!(
            max_rear_slip_deg < 15.0,
            "Braking while steering should not snap spin (<15 deg), got {max_rear_slip_deg:.1} deg"
        );
        assert!(
            max_yaw_rate < 1.6,
            "Yaw rate under braking + steer should remain controlled (<1.6 rad/s), got {max_yaw_rate:.2}"
        );
    }

    #[test]
    fn oversteer_recovers_when_lifting_throttle() {
        let track = Track::stuttgart_cup_ring();
        let params = CarParams::default();
        let mut car = CarState::at_start(&track);
        car.pos = track.samples[0].pos + Vec2::new(0.0, -4.5);
        car.vel = Vec2::new(26.0, 8.5);
        car.angular_vel = 0.85;
        let dt = 1.0 / 120.0;

        step_car(&mut car, CarInput::default(), &track, &params, dt);
        let initial_slip_deg = car.rear_slip_angle.abs().to_degrees();
        assert!(
            initial_slip_deg > 18.0,
            "Expected initial oversteer slip (>18 deg), got {initial_slip_deg:.1} deg"
        );

        for _ in 0..144 {
            step_car(&mut car, CarInput::default(), &track, &params, dt);
        }

        let final_lat = track.project_point(car.pos).lateral.abs();
        let recovered_slip_deg = car.rear_slip_angle.abs().to_degrees();
        assert!(
            final_lat < 12.0,
            "Car should recover on track without hitting barrier, got lateral {final_lat:.2} m"
        );
        assert!(
            recovered_slip_deg < 4.5,
            "Lifting throttle and straightening should recover rear (<4.5 deg), got {recovered_slip_deg:.1} deg"
        );
        assert!(
            car.angular_vel.abs() < 0.25,
            "Yaw rate should settle after recovery (<0.25 rad/s), got {:.2}",
            car.angular_vel
        );
    }

    #[test]
    fn audio_telemetry_fields_populate_correctly() {
        let track = Track::stuttgart_cup_ring();
        let params = CarParams::default();
        let mut car = CarState::at_start(&track);
        let dt = 1.0 / 120.0;

        // Start on grid: asphalt under all 4 wheels, zero throttle, zero wall impact.
        assert_eq!(car.throttle, 0.0);
        assert_eq!(car.wall_impact, 0.0);
        assert_eq!(car.wheel_surfaces, [SurfaceType::Asphalt; 4]);

        // Step with clamped throttle > 1.0 to verify clamping and asphalt surface tracking.
        step_car(
            &mut car,
            CarInput {
                throttle: 1.5,
                brake: 0.0,
                steer: 0.0,
            },
            &track,
            &params,
            dt,
        );
        assert!((car.throttle - 1.0).abs() < 1e-6);
        assert_eq!(car.wall_impact, 0.0);
        assert_eq!(car.wheel_surfaces, [SurfaceType::Asphalt; 4]);

        // Place car off-track and drive into outer barrier to verify wheel_surfaces and wall_impact.
        let sample = &track.samples[0];
        car.pos = sample.pos + sample.normal * (sample.left_barrier_offset - 0.8);
        car.vel = sample.normal * 12.0;
        step_car(&mut car, CarInput::default(), &track, &params, dt);
        assert!(
            car.wall_impact > 5.0,
            "Expected wall_impact > 5.0 m/s on barrier hit, got {}",
            car.wall_impact
        );
        assert!(
            car.wheel_surfaces
                .iter()
                .any(|&s| s != SurfaceType::Asphalt),
            "Expected off-asphalt wheel surfaces near barrier, got {:?}",
            car.wheel_surfaces
        );

        // Next step with no barrier collision clears wall_impact back to 0.0.
        car.pos = sample.pos;
        car.vel = sample.tangent * 10.0;
        step_car(&mut car, CarInput::default(), &track, &params, dt);
        assert_eq!(car.wall_impact, 0.0);
    }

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

    #[test]
    fn uphill_slows_acceleration_and_crest_unloads_car() {
        let track = Track::stuttgart_cup_ring();
        let params = CarParams::default();
        let dt = 1.0 / 120.0;

        // Find steepest uphill sample and steepest downhill sample.
        let uphill_s = track
            .samples
            .iter()
            .max_by(|a, b| a.grade.partial_cmp(&b.grade).unwrap())
            .unwrap();
        let downhill_s = track
            .samples
            .iter()
            .min_by(|a, b| a.grade.partial_cmp(&b.grade).unwrap())
            .unwrap();
        assert!(uphill_s.grade > 0.04);
        assert!(downhill_s.grade < -0.04);

        let run_half_sec = |s: &crate::track::TrackSample| -> CarState {
            let mut car = CarState::at_start(&track);
            car.pos = s.pos;
            car.heading = (-s.tangent.y).atan2(s.tangent.x);
            car.vel = s.tangent * 25.0;
            for _ in 0..60 {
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
            car
        };

        let car_up = run_half_sec(uphill_s);
        let car_down = run_half_sec(downhill_s);
        assert!(
            car_down.speed_kmh > car_up.speed_kmh + 1.5,
            "Downhill ({:.1} km/h) should accelerate faster than uphill ({:.1} km/h)",
            car_down.speed_kmh,
            car_up.speed_kmh
        );
        assert!(
            car_up.road_pitch > 0.02,
            "Expected positive road_pitch uphill"
        );
        assert!(
            car_down.road_pitch < -0.02,
            "Expected negative road_pitch downhill"
        );

        // Crest sample (minimum vertical_curvature < 0) should unload vertical_load_factor < 1.0 at speed.
        let crest_s = track
            .samples
            .iter()
            .min_by(|a, b| {
                a.vertical_curvature
                    .partial_cmp(&b.vertical_curvature)
                    .unwrap()
            })
            .unwrap();
        assert!(crest_s.vertical_curvature < -0.001);
        let mut car_crest = CarState::at_start(&track);
        car_crest.pos = crest_s.pos;
        car_crest.heading = (-crest_s.tangent.y).atan2(crest_s.tangent.x);
        car_crest.vel = crest_s.tangent * 42.0;
        step_car(&mut car_crest, CarInput::default(), &track, &params, dt);
        assert!(
            car_crest.vertical_load_factor < 0.96,
            "Expected crest unloading (<0.96), got {:.3}",
            car_crest.vertical_load_factor
        );
    }
}
