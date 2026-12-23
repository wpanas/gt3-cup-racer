//! Dynamic chase-camera framing, ground-span calculation, and look-target smoothing.

use std::borrow::Cow;

use bevy::prelude::*;
use sim::{CarState, GameSession, RunState, Track};

use super::preset::CameraPreset;

const LOOK_X_SAFE_FRACTION: f32 = 0.36;
const LOOK_Z_NEAR_SAFE_FRACTION: f32 = 0.32;
const LOOK_Z_FAR_SAFE_FRACTION: f32 = 0.36;

#[derive(Debug, Clone, Copy)]
pub struct CameraFraming {
    pub look_target: Vec3,
    pub offset: Vec3,
    pub fov: f32,
}

/// Computes `(x_half_span, z_near_span, z_far_span)` visible on the `y = 0` ground plane
/// around the camera's look target.
pub fn ground_view_spans(offset: Vec3, fov: f32, aspect: f32) -> (f32, f32, f32) {
    let half_fov = fov * 0.5;
    let pitch = offset.y.atan2(offset.z);
    let z_near = (offset.z - offset.y / (pitch + half_fov).tan()).max(5.0);
    let z_far = (offset.y / (pitch - half_fov).tan() - offset.z).max(5.0);
    let x_half = offset.length() * half_fov.tan() * aspect.max(1.0);
    (x_half, z_near, z_far)
}

/// Returns a `CarState` suitable for camera framing: while `RunState::Ready`, previews
/// the rolling flying-start velocity so the camera spawns in the exact launch position
/// instead of panning out when the player presses throttle.
pub fn framing_car_for_session<'a>(session: &GameSession, car: &'a CarState) -> Cow<'a, CarState> {
    if session.run_state == RunState::Ready {
        let mut rolling = car.clone();
        rolling.vel = car.forward() * sim::session::FLYING_START_SPEED_MPS;
        rolling.speed_kmh = sim::session::FLYING_START_SPEED_MPS * 3.6;
        Cow::Owned(rolling)
    } else {
        Cow::Borrowed(car)
    }
}

pub fn compute_desired_framing(
    car: &CarState,
    track: &Track,
    preset: CameraPreset,
    aspect: f32,
) -> CameraFraming {
    let speed_norm = (car.speed_kmh / 190.0).clamp(0.0, 1.0);
    let zoom_factor = 1.0 + speed_norm * preset.speed_zoom_boost();
    let offset = preset.base_offset() * zoom_factor;
    let fov = preset.fov_radians();

    let speed = car.vel.length();
    let (raw_look, look_y) = if speed > 1.0 {
        let look_dist = (speed * preset.lookahead_seconds()).min(preset.max_lookahead());
        let vel_dir = car.vel / speed;
        let vel_look = vel_dir * look_dist;

        let proj = track.project_point(car.pos);
        let forward_alignment = vel_dir.dot(proj.tangent).clamp(0.0, 1.0);
        let ahead_sample = track.sample_at_s(proj.s + look_dist * 1.45);
        let track_look = (ahead_sample.pos - car.pos).normalize_or_zero() * look_dist;

        let track_weight = 0.50 * forward_alignment * ((speed - 2.0) / 8.0).clamp(0.0, 1.0);
        let y_target = car.elevation * 0.72 + ahead_sample.elevation * 0.28;
        (vel_look.lerp(track_look, track_weight), y_target)
    } else {
        (Vec2::ZERO, car.elevation)
    };

    let (x_half, z_near, z_far) = ground_view_spans(offset, fov, aspect);
    let look_x = raw_look.x.clamp(
        -x_half * LOOK_X_SAFE_FRACTION,
        x_half * LOOK_X_SAFE_FRACTION,
    );
    let look_z = raw_look.y.clamp(
        -z_near * LOOK_Z_NEAR_SAFE_FRACTION,
        z_far * LOOK_Z_FAR_SAFE_FRACTION,
    );

    CameraFraming {
        look_target: Vec3::new(car.pos.x + look_x, look_y, car.pos.y + look_z),
        offset,
        fov,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_and_overview_ground_spans_meet_visibility_targets() {
        let aspect = 16.0 / 9.0;
        let (wide_x0, wide_zn0, wide_zf0) = ground_view_spans(
            CameraPreset::Wide.base_offset(),
            CameraPreset::Wide.fov_radians(),
            aspect,
        );
        assert!(
            wide_x0 * 2.0 > 100.0,
            "Wide standstill X span should exceed 100m, got {:.1}",
            wide_x0 * 2.0
        );
        assert!(
            wide_zn0 + wide_zf0 > 65.0,
            "Wide standstill Z span should exceed 65m, got {:.1}",
            wide_zn0 + wide_zf0
        );

        let track = Track::stuttgart_cup_ring();
        let mut fast_car = CarState::at_start(&track);
        fast_car.vel = Vec2::new(52.8, 0.0);
        fast_car.speed_kmh = 190.0;
        let fast_wide = compute_desired_framing(&fast_car, &track, CameraPreset::Wide, aspect);
        let (wide_x_fast, _, _) = ground_view_spans(fast_wide.offset, fast_wide.fov, aspect);
        assert!(
            wide_x_fast * 2.0 > 140.0,
            "Wide 190 km/h X span should exceed 140m, got {:.1}",
            wide_x_fast * 2.0
        );

        let (close_x, close_zn, close_zf) = ground_view_spans(
            CameraPreset::Close.base_offset(),
            CameraPreset::Close.fov_radians(),
            aspect,
        );
        let (ov_x, ov_zn, ov_zf) = ground_view_spans(
            CameraPreset::Overview.base_offset(),
            CameraPreset::Overview.fov_radians(),
            aspect,
        );
        assert!(ov_x > wide_x0 && wide_x0 > close_x);
        assert!(
            (ov_zn + ov_zf) > (wide_zn0 + wide_zf0)
                && (wide_zn0 + wide_zf0) > (close_zn + close_zf)
        );
    }

    #[test]
    fn lookahead_leans_into_upcoming_corner_and_stays_screen_safe() {
        let track = Track::stuttgart_cup_ring();
        let aspect = 16.0 / 9.0;

        // Approach T1 Nordkurve along the main straight (+X toward +Z right turn).
        let straight_end = track.sample_at_s(110.0);
        let mut car = CarState::at_start(&track);
        car.pos = straight_end.pos;
        car.vel = straight_end.tangent * 45.0;
        car.speed_kmh = 45.0 * 3.6;

        let framing = compute_desired_framing(&car, &track, CameraPreset::Wide, aspect);
        let delta_x = framing.look_target.x - car.pos.x;
        let delta_z = framing.look_target.z - car.pos.y;
        assert!(
            delta_x > 10.0,
            "Expected strong forward lookahead, got delta_x={delta_x:.2}"
        );
        assert!(
            delta_z > 0.5,
            "Expected lookahead to bend toward upcoming right turn (+Z), got delta_z={delta_z:.2}"
        );

        // Verify asymmetric Z clamping holds for both south (+Z) and north (-Z) travel.
        let (x_half, z_near, z_far) = ground_view_spans(framing.offset, framing.fov, aspect);
        assert!(delta_x.abs() <= x_half * LOOK_X_SAFE_FRACTION + 1e-4);
        assert!(
            delta_z >= -z_near * LOOK_Z_NEAR_SAFE_FRACTION - 1e-4
                && delta_z <= z_far * LOOK_Z_FAR_SAFE_FRACTION + 1e-4
        );

        // Test fast northward (-Z) and southward (+Z) velocities to verify both clamp limits.
        let mut north_car = CarState::at_start(&track);
        north_car.vel = Vec2::new(0.0, -55.0);
        north_car.speed_kmh = 55.0 * 3.6;
        let north_framing = compute_desired_framing(&north_car, &track, CameraPreset::Wide, aspect);
        let (_, n_z_near, _) = ground_view_spans(north_framing.offset, north_framing.fov, aspect);
        let north_dz = north_framing.look_target.z - north_car.pos.y;
        assert!(
            north_dz >= -n_z_near * LOOK_Z_NEAR_SAFE_FRACTION - 1e-4 && north_dz < 0.0,
            "Northward lookahead should stay within near-edge bound, got {north_dz:.2} (limit {:.2})",
            -n_z_near * LOOK_Z_NEAR_SAFE_FRACTION
        );

        let mut south_car = CarState::at_start(&track);
        south_car.vel = Vec2::new(0.0, 55.0);
        south_car.speed_kmh = 55.0 * 3.6;
        let south_framing = compute_desired_framing(&south_car, &track, CameraPreset::Wide, aspect);
        let (_, _, s_z_far) = ground_view_spans(south_framing.offset, south_framing.fov, aspect);
        let south_dz = south_framing.look_target.z - south_car.pos.y;
        assert!(
            south_dz <= s_z_far * LOOK_Z_FAR_SAFE_FRACTION + 1e-4 && south_dz > 0.0,
            "Southward lookahead should stay within far-edge bound, got {south_dz:.2} (limit {:.2})",
            s_z_far * LOOK_Z_FAR_SAFE_FRACTION
        );
    }

    #[test]
    fn ready_state_framing_matches_flying_start_launch() {
        let track = Track::stuttgart_cup_ring();
        let ready_session = GameSession::new(track.clone(), None);
        let ready_car = framing_car_for_session(&ready_session, &ready_session.car);
        let ready_framing =
            compute_desired_framing(&ready_car, &track, CameraPreset::Overview, 16.0 / 9.0);

        let mut launch_session = ready_session.clone();
        launch_session.step(
            sim::CarInput {
                throttle: 1.0,
                brake: 0.0,
                steer: 0.0,
            },
            0.0,
        );
        let launch_car = framing_car_for_session(&launch_session, &launch_session.car);
        let launch_framing =
            compute_desired_framing(&launch_car, &track, CameraPreset::Overview, 16.0 / 9.0);

        assert!(
            (ready_framing.look_target - launch_framing.look_target).length() < 1e-4,
            "Ready look_target should match launch look_target"
        );
        assert!(
            (ready_framing.offset - launch_framing.offset).length() < 1e-4,
            "Ready offset should match launch offset"
        );
    }
}
