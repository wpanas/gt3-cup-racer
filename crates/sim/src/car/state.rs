//! Dynamic car state, driver inputs, collision extents, and road-slope helpers.

use glam::Vec2;

use crate::track::{SurfaceType, Track, TrackProjection};

use super::params::CarParams;
use super::powertrain::update_gearbox;

/// Car collision footprint half-extents (meters) matching the sculpted GT Cup body.
pub const CAR_HALF_LENGTH: f32 = 2.25;
pub const CAR_HALF_WIDTH: f32 = 1.00;
pub const CAR_BOUNDING_RADIUS: f32 = 2.50;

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
        let slope = compute_road_slope(&proj, track.curb_width, fwd, left);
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
            road_pitch: slope.road_pitch(),
            road_roll: slope.road_roll(),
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

/// Road height gradient and directional slopes in the car's local `(forward, left)` frame.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RoadSlope {
    pub grad_h: Vec2,
    pub slope_fwd: f32,
    pub slope_left: f32,
}

impl RoadSlope {
    #[inline]
    pub fn road_pitch(self) -> f32 {
        self.slope_fwd.atan()
    }

    #[inline]
    pub fn road_roll(self) -> f32 {
        self.slope_left.atan()
    }

    #[inline]
    pub fn sin_pitch(self) -> f32 {
        self.slope_fwd / (1.0 + self.slope_fwd * self.slope_fwd).sqrt()
    }

    #[inline]
    pub fn sin_roll(self) -> f32 {
        self.slope_left / (1.0 + self.slope_left * self.slope_left).sqrt()
    }

    #[inline]
    pub fn cos_slope(self) -> f32 {
        (1.0 / (1.0 + self.grad_h.length_squared())).sqrt()
    }
}

/// Computes road elevation gradient and local forward/lateral slopes from a track projection.
pub(crate) fn compute_road_slope(
    proj: &TrackProjection,
    curb_width: f32,
    fwd: Vec2,
    left: Vec2,
) -> RoadSlope {
    let dh_n = if proj.lateral.abs() <= proj.half_width + curb_width {
        -proj.bank.tan()
    } else {
        0.0
    };
    let grad_h = proj.tangent * proj.grade + proj.normal * dh_n;
    RoadSlope {
        grad_h,
        slope_fwd: grad_h.dot(fwd),
        slope_left: grad_h.dot(left),
    }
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
    use std::f32::consts::PI;

    #[test]
    fn wrap_angle_normalizes_to_pi_range() {
        assert!((wrap_angle(0.0) - 0.0).abs() < 1e-6);
        assert!((wrap_angle(3.0 * PI) - PI).abs() < 1e-5);
        assert!((wrap_angle(-3.0 * PI) + PI).abs() < 1e-5);
        assert!((wrap_angle(2.5 * PI) - 0.5 * PI).abs() < 1e-5);
    }

    #[test]
    fn car_input_clamped_bounds_values() {
        let clamped = CarInput {
            throttle: 1.5,
            brake: -0.2,
            steer: -2.0,
        }
        .clamped();
        assert_eq!(clamped.throttle, 1.0);
        assert_eq!(clamped.brake, 0.0);
        assert_eq!(clamped.steer, -1.0);
    }

    #[test]
    fn wheel_positions_match_wheelbase_and_track_width() {
        let track = Track::test_pad();
        let params = CarParams::default();
        let mut car = CarState::at_start(&track);
        car.pos = Vec2::ZERO;
        car.heading = 0.0;

        let [fl, fr, rl, rr] = car.wheel_positions(&params);
        assert!(((fl.x - rl.x) - params.wheelbase).abs() < 1e-5);
        assert!(((fr.x - rr.x) - params.wheelbase).abs() < 1e-5);
        assert!(((fr.y - fl.y) - params.track_width).abs() < 1e-5);
        assert!(((rr.y - rl.y) - params.track_width).abs() < 1e-5);
    }

    #[test]
    fn compute_road_slope_applies_bank_only_within_curb_width() {
        let track = Track::stuttgart_cup_ring();
        let banked = track
            .samples
            .iter()
            .find(|s| s.bank.abs() > 0.05)
            .expect("track has banked sample");
        let fwd = banked.tangent;
        let left = banked.normal;

        let inside_proj = track.project_point(banked.pos);
        let inside_slope = compute_road_slope(&inside_proj, track.curb_width, fwd, left);
        assert!(inside_slope.slope_left.abs() > 0.04);

        let outside_pos = banked.pos + banked.normal * (banked.half_width + track.curb_width + 2.0);
        let outside_proj = track.project_point(outside_pos);
        let outside_slope = compute_road_slope(&outside_proj, track.curb_width, fwd, left);
        assert!(outside_slope.slope_left.abs() < 1e-3);
    }
}
