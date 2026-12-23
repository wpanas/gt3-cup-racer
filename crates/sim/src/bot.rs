//! Pure-pursuit and curvature-lookahead bot driver for automated track testing.

use crate::car::CarInput;
use crate::session::{GameSession, SessionEvent};
use crate::track::SurfaceType;

/// Pure-pursuit + curvature lookahead bot driver for automated physics & track verification.
#[derive(Debug, Clone)]
pub struct BotDriver {
    pub lookahead_base: f32,
    pub target_lateral_grip: f32,
}

impl Default for BotDriver {
    fn default() -> Self {
        Self {
            lookahead_base: 8.5,
            target_lateral_grip: 1.04,
        }
    }
}

#[derive(Debug, Clone)]
pub struct BotTelemetry {
    pub lap_times: Vec<f32>,
    pub max_speed_kmh: f32,
    pub min_corner_speed_kmh: f32,
    pub peak_lateral_g: f32,
    pub peak_rear_slip_deg: f32,
    pub off_track_fraction: f32,
}

impl BotDriver {
    pub fn compute_input(&self, session: &GameSession) -> CarInput {
        let track = &session.track;
        let car = &session.car;
        let proj = track.project_point(car.pos);
        let speed = car.vel.length();

        // Look ahead proportional to speed for smooth apex steering.
        let lookahead = (self.lookahead_base + speed * 0.24).min(24.0);
        let target = track.sample_at_s(proj.s + lookahead);

        let to_target = (target.pos - car.pos).normalize_or_zero();
        let fwd = car.forward();
        let left = car.left();
        let cross_left = to_target.dot(left);
        let dot_fwd = to_target.dot(fwd);
        let desired_angle = cross_left.atan2(dot_fwd);

        // Steer cleanly toward lookahead point with yaw damping.
        let steer = (desired_angle * 2.1 - car.angular_vel * 0.28).clamp(-1.0, 1.0);

        // Scan upcoming curvature with kinematic braking envelope (`v^2 = v_corner^2 + 2 * a_brake * dist`),
        // accounting for corner banking, crest/dip vertical load, and uphill/downhill braking grade.
        let mut target_speed = 72.0f32;
        for step in (6..=180).step_by(6) {
            let dist = step as f32;
            let s_ahead = track.sample_at_s(proj.s + dist);
            let k = s_ahead.curvature.abs().max(0.0025);
            // Positive bank_assist when banking tilts inward toward the turn.
            let bank_assist = (s_ahead.bank * s_ahead.curvature.signum()).sin();
            let eff_lat_grip = (self.target_lateral_grip + bank_assist * 0.65).max(0.65);
            let mut v_corner = ((eff_lat_grip * 9.81) / k).sqrt().min(72.0);
            // Refine once for crest unloading / dip compression.
            let g_factor = ((9.81 + v_corner * v_corner * s_ahead.vertical_curvature) / 9.81)
                .clamp(0.60, 1.30);
            v_corner = ((eff_lat_grip * 9.81 * g_factor) / k).sqrt().min(72.0);

            let a_brake = (8.0 + 9.81 * s_ahead.grade).clamp(5.2, 10.8);
            let v_allowed = (v_corner * v_corner + 2.0 * a_brake * (dist - 10.0).max(0.0)).sqrt();
            target_speed = target_speed.min(v_allowed);
        }

        let (throttle, brake) = if speed > target_speed + 1.5 {
            let max_brake = (1.0 - steer.abs() * 0.50).clamp(0.40, 1.0);
            (0.0, ((speed - target_speed) / 6.5).clamp(0.25, max_brake))
        } else if speed > target_speed - 0.5 {
            (0.30, 0.0)
        } else {
            // Feather throttle smoothly if steering hard or rear slip angle builds up.
            let steer_cut = (steer.abs() - 0.45).max(0.0) * 0.70;
            let slip_cut = ((car.rear_slip_angle.abs() - 0.07) / 0.12).clamp(0.0, 1.0);
            ((1.0 - steer_cut.max(slip_cut)).clamp(0.0, 1.0), 0.0)
        };

        CarInput {
            throttle,
            brake,
            steer,
        }
    }

    pub fn run_laps(
        &self,
        session: &mut GameSession,
        target_laps: usize,
        max_seconds: f32,
    ) -> BotTelemetry {
        let dt = 1.0 / 120.0;
        let max_steps = (max_seconds / dt) as usize;

        let mut lap_times = Vec::new();
        let mut max_speed_kmh = 0.0f32;
        let mut min_corner_speed_kmh = f32::MAX;
        let mut peak_lateral_g = 0.0f32;
        let mut peak_rear_slip_deg = 0.0f32;
        let mut off_track_steps = 0usize;
        let mut total_steps = 0usize;

        for _ in 0..max_steps {
            let input = self.compute_input(session);
            if let Some(ev) = session.step(input, dt) {
                match ev {
                    SessionEvent::CompletedLap(t) | SessionEvent::NewBestLap(t) => {
                        lap_times.push(t);
                        if lap_times.len() >= target_laps {
                            break;
                        }
                    }
                    SessionEvent::Started
                    | SessionEvent::CornerCut
                    | SessionEvent::InvalidatedLap(_) => {}
                }
            }
            total_steps += 1;
            max_speed_kmh = max_speed_kmh.max(session.car.speed_kmh);
            if total_steps > 180 {
                min_corner_speed_kmh = min_corner_speed_kmh.min(session.car.speed_kmh);
            }
            peak_lateral_g = peak_lateral_g.max((session.car.lat_accel / 9.81).abs());
            peak_rear_slip_deg =
                peak_rear_slip_deg.max(session.car.rear_slip_angle.abs().to_degrees());
            if matches!(
                session.car.surface,
                SurfaceType::Grass | SurfaceType::Gravel
            ) {
                off_track_steps += 1;
            }
        }

        BotTelemetry {
            lap_times,
            max_speed_kmh,
            min_corner_speed_kmh: if total_steps > 180 {
                min_corner_speed_kmh
            } else {
                0.0
            },
            peak_lateral_g,
            peak_rear_slip_deg,
            off_track_fraction: if total_steps > 0 {
                off_track_steps as f32 / total_steps as f32
            } else {
                0.0
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track::Track;

    #[test]
    fn bot_completes_two_clean_laps_and_records_ghost() {
        let track = Track::stuttgart_cup_ring();
        let mut session = GameSession::new(track, None);
        let bot = BotDriver::default();
        let telemetry = bot.run_laps(&mut session, 2, 160.0);

        assert_eq!(
            telemetry.lap_times.len(),
            2,
            "Bot should complete 2 laps, got {:?}",
            telemetry.lap_times
        );
        assert!(
            telemetry.lap_times[0] > 20.0 && telemetry.lap_times[0] < 75.0,
            "Lap 1 time unexpected: {:.2}s",
            telemetry.lap_times[0]
        );
        assert!(
            telemetry.lap_times[1] > 20.0 && telemetry.lap_times[1] < 75.0,
            "Lap 2 time unexpected: {:.2}s",
            telemetry.lap_times[1]
        );
        assert!(
            (telemetry.lap_times[0] - telemetry.lap_times[1]).abs() < 2.0,
            "Flying Lap 1 ({:.2}s) and Lap 2 ({:.2}s) should be close in pace",
            telemetry.lap_times[0],
            telemetry.lap_times[1]
        );
        assert!(
            telemetry.off_track_fraction < 0.05,
            "Bot went off-track too often: {:.1}%",
            telemetry.off_track_fraction * 100.0
        );
        assert!(session.best_ghost.is_some());
    }
}
