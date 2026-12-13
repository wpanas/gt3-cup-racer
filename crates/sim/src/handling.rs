//! Slide-recovery handling benchmarks.
//!
//! Each scenario puts the car into an oversteer slide on an open asphalt test pad and lets a
//! simple *keyboard-style* driver model (digital inputs, human reaction delay) try to catch it.
//! This quantifies how forgiving the car is once the rear lets go.

use glam::Vec2;

use crate::car::{CarInput, CarParams, CarState, step_car};
use crate::track::Track;

/// How the simulated player reacts once the rear steps out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryStyle {
    /// Lift off the throttle and let go of the steering (caster self-aligns).
    LiftAndRelease,
    /// Lift and tap full opposite lock while the car is still rotating into the slide.
    Countersteer,
    /// Countersteer like above, but panic and stay flat on the throttle.
    CountersteerOnThrottle,
}

impl RecoveryStyle {
    pub const ALL: [RecoveryStyle; 3] = [
        RecoveryStyle::LiftAndRelease,
        RecoveryStyle::Countersteer,
        RecoveryStyle::CountersteerOnThrottle,
    ];

    pub fn label(self) -> &'static str {
        match self {
            RecoveryStyle::LiftAndRelease => "lift+release",
            RecoveryStyle::Countersteer => "countersteer",
            RecoveryStyle::CountersteerOnThrottle => "countersteer+gas",
        }
    }
}

/// Initial slide condition.
#[derive(Debug, Clone, Copy)]
pub struct SlideStart {
    /// Speed in m/s.
    pub speed: f32,
    /// Body slip angle in degrees (car nose pointing this far inside its velocity vector).
    pub body_slip_deg: f32,
    /// Yaw rate rotating further into the slide, rad/s.
    pub yaw_rate: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct RecoveryResult {
    /// Time (s) until body slip < 5 deg and yaw rate < 0.3 rad/s held for 0.3 s; `None` if never.
    pub recover_time: Option<f32>,
    /// Peak absolute body slip angle reached (deg).
    pub peak_body_slip_deg: f32,
    /// True if the car swapped ends (body slip > 90 deg).
    pub spun: bool,
    /// Speed retained at the end of the run (fraction of initial).
    pub speed_retained: f32,
    /// Max sideways drift (m) from the initial direction of travel during the first 2 s.
    /// The Stuttgart Cup Ring is ~14 m wide, so large drifts mean leaving the asphalt.
    pub max_drift: f32,
}

impl RecoveryResult {
    pub fn recovered(&self) -> bool {
        self.recover_time.is_some() && !self.spun
    }
}

/// Human reaction delay applied to the driver model, in seconds.
pub const REACTION_DELAY: f32 = 0.15;

fn body_slip(car: &CarState) -> f32 {
    let v_long = car.vel.dot(car.forward());
    let v_lat = car.vel.dot(car.left());
    if car.vel.length() < 1.0 {
        return 0.0;
    }
    // Positive = nose rotated left of the velocity vector.
    -v_lat.atan2(v_long)
}

/// Runs one slide-recovery attempt for `duration` seconds.
pub fn run_recovery(
    params: &CarParams,
    start: SlideStart,
    style: RecoveryStyle,
    duration: f32,
) -> RecoveryResult {
    let track = Track::test_pad();
    let dt = 1.0 / 120.0;
    let mut car = CarState::at_start(&track);
    car.heading = 0.0;
    let beta = start.body_slip_deg.to_radians();
    // Nose at heading 0 (+X); velocity rotated to the car's right by `beta` (left = -Z).
    car.vel = Vec2::new(beta.cos(), beta.sin()) * start.speed;
    car.angular_vel = start.yaw_rate;
    // Driver was steering into the corner when the rear let go.
    car.steer_angle = params.max_steer_angle * 0.25;

    let delay_steps = (REACTION_DELAY / dt).round() as usize;
    let mut history: std::collections::VecDeque<CarInput> = std::collections::VecDeque::new();
    let initial_input = CarInput {
        throttle: 1.0,
        brake: 0.0,
        steer: 1.0,
    };
    for _ in 0..delay_steps {
        history.push_back(initial_input);
    }

    let steps = (duration / dt) as usize;
    let mut peak = start.body_slip_deg.abs();
    let mut spun = false;
    let mut calm_time = 0.0;
    let mut recover_time = None;
    let v0 = start.speed;
    let p0 = car.pos;
    let dir0 = car.vel.normalize_or_zero();
    let side0 = Vec2::new(-dir0.y, dir0.x);
    let mut max_drift = 0.0f32;

    for i in 0..steps {
        let beta = body_slip(&car);
        let yaw = car.angular_vel;
        // Decision based on what the player sees *now*, applied after the reaction delay.
        let throttle_on = style == RecoveryStyle::CountersteerOnThrottle;
        let decision = match style {
            RecoveryStyle::LiftAndRelease => CarInput::default(),
            RecoveryStyle::Countersteer | RecoveryStyle::CountersteerOnThrottle => {
                // Tap opposite lock while the nose is still swinging *into* the slide
                // or the slide is big; release once rotation reverses.
                let steer = if (beta.abs() > 4f32.to_radians() && yaw * beta > 0.0)
                    || beta.abs() > 12f32.to_radians()
                {
                    -beta.signum()
                } else {
                    0.0
                };
                CarInput {
                    throttle: if throttle_on { 1.0 } else { 0.0 },
                    brake: 0.0,
                    steer,
                }
            }
        };
        history.push_back(decision);
        let input = history.pop_front().unwrap_or_default();
        step_car(&mut car, input, &track, params, dt);

        if (i as f32) * dt < 2.0 {
            max_drift = max_drift.max((car.pos - p0).dot(side0).abs());
        }
        let beta_deg = body_slip(&car).abs().to_degrees();
        peak = peak.max(beta_deg);
        if beta_deg > 90.0 {
            spun = true;
        }
        if beta_deg < 5.0 && car.angular_vel.abs() < 0.3 {
            calm_time += dt;
            if calm_time >= 0.3 && recover_time.is_none() {
                recover_time = Some((i + 1) as f32 * dt - 0.3);
            }
        } else {
            calm_time = 0.0;
            if !spun {
                // Re-entering a slide later doesn't count as recovered.
                recover_time = None;
            }
        }
    }

    RecoveryResult {
        recover_time,
        peak_body_slip_deg: peak,
        spun,
        speed_retained: car.vel.length() / v0.max(0.1),
        max_drift,
    }
}

/// Standard grid of slide starts used by `sim-bench` and tests.
pub fn standard_slides() -> Vec<SlideStart> {
    let mut v = Vec::new();
    for &speed in &[20.0, 30.0, 40.0] {
        for &(body_slip_deg, yaw_rate) in &[(12.0, 0.8), (20.0, 1.2), (30.0, 1.6)] {
            v.push(SlideStart {
                speed,
                body_slip_deg,
                yaw_rate,
            });
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn countersteering_high_speed_slide_recovers_without_tank_slapper() {
        let params = CarParams::default();
        for &(speed, body_slip_deg, yaw_rate) in &[
            (20.0, 20.0, 1.2),
            (30.0, 20.0, 1.2),
            (40.0, 12.0, 0.8),
            (40.0, 20.0, 1.2),
        ] {
            let start = SlideStart {
                speed,
                body_slip_deg,
                yaw_rate,
            };
            let res = run_recovery(&params, start, RecoveryStyle::Countersteer, 4.0);
            assert!(
                res.recovered(),
                "Expected countersteer recovery at v={speed}, slip={body_slip_deg} deg, yaw={yaw_rate}; got {res:?}"
            );
            assert!(
                !res.spun,
                "Car spun while countersteering at v={speed}, slip={body_slip_deg} deg"
            );
        }
    }

    #[test]
    fn countersteering_on_throttle_recovers_moderate_slides() {
        let params = CarParams::default();
        for &(speed, body_slip_deg, yaw_rate) in &[
            (20.0, 20.0, 1.2),
            (30.0, 20.0, 1.2),
            (40.0, 12.0, 0.8),
            (40.0, 20.0, 1.2),
        ] {
            let start = SlideStart {
                speed,
                body_slip_deg,
                yaw_rate,
            };
            let res = run_recovery(&params, start, RecoveryStyle::CountersteerOnThrottle, 4.0);
            assert!(
                res.recovered(),
                "Expected countersteer+throttle recovery at v={speed}, slip={body_slip_deg} deg; got {res:?}"
            );
        }
    }

    #[test]
    fn all_standard_slides_recover_without_spinning() {
        let params = CarParams::default();
        for start in standard_slides() {
            for style in RecoveryStyle::ALL {
                let res = run_recovery(&params, start, style, 4.0);
                assert!(
                    res.recovered(),
                    "({}) failed recovery at {start:?}: {res:?}",
                    style.label()
                );
                assert!(
                    !res.spun,
                    "({}) spun at {start:?}",
                    style.label()
                );
            }
        }
    }
}
