//! Tunable vehicle handling, suspension, and powertrain parameters (`CarParams`).

/// Default slide-stabilization gain (1/s) used as the baseline scale for `CarParams::slide_stability`.
pub(crate) const DEFAULT_SLIDE_STABILITY: f32 = 4.2;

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
            slide_stability: DEFAULT_SLIDE_STABILITY,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitized_preserves_defaults() {
        let d = CarParams::default();
        assert_eq!(d.clone().sanitized(), d);
    }

    #[test]
    fn sanitized_clamps_out_of_range_and_replaces_non_finite() {
        let d = CarParams::default();
        let dirty = CarParams {
            mass: 10.0,
            yaw_inertia: 99_999.0,
            wheelbase: f32::NAN,
            aero_downforce: f32::INFINITY,
            slide_stability: f32::NEG_INFINITY,
            traction_control: -1.0,
            ..d.clone()
        };
        let clean = dirty.sanitized();
        assert_eq!(clean.mass, 500.0);
        assert_eq!(clean.yaw_inertia, 5000.0);
        assert_eq!(clean.wheelbase, d.wheelbase);
        assert_eq!(clean.aero_downforce, d.aero_downforce);
        assert_eq!(clean.slide_stability, d.slide_stability);
        assert_eq!(clean.traction_control, 0.0);
    }
}
