//! Orbit camera presets, transforms, and steer-preview state for `car_studio`.

use bevy::prelude::*;

use crate::cli::StudioAngle;

#[derive(Resource)]
pub(crate) struct StudioCameraState {
    pub(crate) angle: StudioAngle,
    pub(crate) yaw: f32,
    pub(crate) pitch: f32,
    pub(crate) distance: f32,
    pub(crate) local_target: Vec3,
    pub(crate) is_top: bool,
    pub(crate) auto_orbit: bool,
    pub(crate) brakes_on: bool,
    pub(crate) steer_mode: SteerPreview,
}

impl StudioCameraState {
    pub(crate) fn from_angle(angle: StudioAngle) -> Self {
        let (yaw, pitch, distance, local_target, is_top) = angle.params();
        Self {
            angle,
            yaw,
            pitch,
            distance,
            local_target,
            is_top,
            auto_orbit: false,
            brakes_on: false,
            steer_mode: SteerPreview::Off,
        }
    }

    pub(crate) fn apply_preset(&mut self, angle: StudioAngle) {
        let (yaw, pitch, distance, local_target, is_top) = angle.params();
        self.angle = angle;
        self.yaw = yaw;
        self.pitch = pitch;
        self.distance = distance;
        self.local_target = local_target;
        self.is_top = is_top;
    }

    pub(crate) fn compute_transform(&self, car_pos: Vec2, car_heading: f32) -> Transform {
        let car_rot = Quat::from_rotation_y(car_heading);
        let origin = Vec3::new(car_pos.x, 0.0, car_pos.y);
        let world_target = origin + car_rot * self.local_target;

        if self.is_top {
            let cam_pos = world_target + Vec3::new(0.0, self.distance, 0.0);
            let up = car_rot * Vec3::NEG_Z;
            return Transform::from_translation(cam_pos).looking_at(world_target, up);
        }

        let cp = self.pitch.cos();
        let local_dir = Vec3::new(self.yaw.cos() * cp, self.pitch.sin(), self.yaw.sin() * cp);
        let cam_pos = world_target + car_rot * (local_dir * self.distance);
        Transform::from_translation(cam_pos).looking_at(world_target, Vec3::Y)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SteerPreview {
    Off,
    Left,
    Right,
    Sweep,
}

impl SteerPreview {
    pub(crate) fn next(self) -> Self {
        match self {
            Self::Off => Self::Left,
            Self::Left => Self::Right,
            Self::Right => Self::Sweep,
            Self::Sweep => Self::Off,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Off => "Straight",
            Self::Left => "Left Lock",
            Self::Right => "Right Lock",
            Self::Sweep => "Sweep",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steer_preview_cycles_through_all_modes() {
        let start = SteerPreview::Off;
        let second = start.next();
        let third = second.next();
        let fourth = third.next();
        assert_eq!(second, SteerPreview::Left);
        assert_eq!(third, SteerPreview::Right);
        assert_eq!(fourth, SteerPreview::Sweep);
        assert_eq!(fourth.next(), SteerPreview::Off);
    }

    #[test]
    fn compute_transform_positions_top_camera_directly_above_target() {
        let state = StudioCameraState::from_angle(StudioAngle::Top);
        let tf = state.compute_transform(Vec2::new(10.0, -4.0), 0.0);
        assert!(tf.translation.y > 6.0);
        assert!((tf.translation.x - (10.0 + state.local_target.x)).abs() < 1e-4);
        assert!((tf.translation.z - (-4.0 + state.local_target.z)).abs() < 1e-4);
    }

    #[test]
    fn compute_transform_maintains_requested_distance() {
        let state = StudioCameraState::from_angle(StudioAngle::Front34);
        let car_pos = Vec2::new(2.0, 3.0);
        let tf = state.compute_transform(car_pos, 0.5);
        let target =
            Vec3::new(car_pos.x, 0.0, car_pos.y) + Quat::from_rotation_y(0.5) * state.local_target;
        let dist = tf.translation.distance(target);
        assert!((dist - state.distance).abs() < 1e-4);
    }
}
