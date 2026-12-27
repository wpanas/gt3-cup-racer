//! Automated driving-scenario input generators for `record_proof` clips.

use bevy::prelude::Resource;
use sim::{BotDriver, CarInput, GameSession, GhostRecording, SessionEvent, Track};

use crate::cli::{CliConfig, Scenario};

pub(crate) const SIM_DT: f32 = 1.0 / 120.0;
pub(crate) const SHOWCASE_ORBIT_SECS: f32 = 4.0;

#[derive(Resource)]
pub(crate) struct ProofDriver {
    pub(crate) scenario: Scenario,
    pub(crate) sim_active: bool,
    pub(crate) sim_time: f32,
    pub(crate) showcase_time: f32,
    pub(crate) showcase_released: bool,
    pub(crate) pause_elapsed: f32,
    pub(crate) pause_stage: u8,
    pub(crate) pause_last_digit: u8,
    pub(crate) bot: BotDriver,
    pub(crate) peak_speed_kmh: f32,
    pub(crate) peak_rear_slip_deg: f32,
}

impl ProofDriver {
    fn new(scenario: Scenario, bot: BotDriver) -> Self {
        Self {
            scenario,
            sim_active: false,
            sim_time: 0.0,
            showcase_time: 0.0,
            showcase_released: true,
            pause_elapsed: 0.0,
            pause_stage: 0,
            pause_last_digit: 3,
            bot,
            peak_speed_kmh: 0.0,
            peak_rear_slip_deg: 0.0,
        }
    }

    pub(crate) fn next_input(&self, session: &GameSession) -> CarInput {
        match self.scenario {
            Scenario::Race
            | Scenario::GhostFinish
            | Scenario::Showcase
            | Scenario::Pause
            | Scenario::PauseTracks
            | Scenario::AerialLive => self.bot.compute_input(session),
            Scenario::Loading | Scenario::Aerial => CarInput::default(),
            Scenario::Oversteer => self.oversteer_input(session),
            Scenario::WallImpact => self.wall_impact_input(session),
            Scenario::OffTrack => self.off_track_input(session),
            Scenario::CurbCut => self.curb_cut_input(session),
            Scenario::Debris => self.debris_input(session),
        }
    }

    fn oversteer_input(&self, session: &GameSession) -> CarInput {
        if self.sim_time < 2.4 {
            CarInput {
                throttle: 1.0,
                brake: 0.0,
                steer: 0.0,
            }
        } else if self.sim_time < 3.25 {
            CarInput {
                throttle: 1.0,
                brake: 0.0,
                steer: 1.0,
            }
        } else {
            self.bot.compute_input(session)
        }
    }

    fn wall_impact_input(&self, session: &GameSession) -> CarInput {
        if self.sim_time < 7.5 {
            CarInput {
                throttle: 1.0,
                brake: 0.0,
                steer: 0.0,
            }
        } else {
            self.bot.compute_input(session)
        }
    }

    fn off_track_input(&self, session: &GameSession) -> CarInput {
        if self.sim_time < 3.6 {
            CarInput {
                throttle: 1.0,
                brake: 0.0,
                steer: 0.0,
            }
        } else if self.sim_time < 4.5 {
            // Veer onto the outer (left) grass before T1 Nordkurve.
            CarInput {
                throttle: 0.85,
                brake: 0.0,
                steer: 0.32,
            }
        } else if self.sim_time < 6.0 {
            // Carry momentum across the outer grass and straight through T1's gravel trap.
            CarInput {
                throttle: 0.80,
                brake: 0.0,
                steer: -0.22,
            }
        } else {
            self.bot.compute_input(session)
        }
    }

    fn curb_cut_input(&self, session: &GameSession) -> CarInput {
        if self.sim_time < 3.4 {
            CarInput {
                throttle: 1.0,
                brake: 0.0,
                steer: 0.0,
            }
        } else if self.sim_time < 4.1 {
            // Brake and turn hard right into T1 Nordkurve's inside curb.
            CarInput {
                throttle: 0.0,
                brake: 0.45,
                steer: -0.55,
            }
        } else if self.sim_time < 6.8 {
            // Drive across the inside curb + grass with 0 wheels on asphalt.
            CarInput {
                throttle: 0.80,
                brake: 0.0,
                steer: -0.42,
            }
        } else {
            self.bot.compute_input(session)
        }
    }

    fn debris_input(&self, session: &GameSession) -> CarInput {
        let cutoff = if session.track.is_visual_test_track() {
            7.0
        } else {
            5.5
        };
        if self.sim_time >= cutoff {
            return self.bot.compute_input(session);
        }

        // Steer toward the nearest intact prop ahead (braking boards then apex bollards).
        let car = &session.car;
        let fwd = car.forward();
        let left = car.left();
        let target = session
            .props
            .props
            .iter()
            .filter(|p| p.state == sim::PropState::Intact)
            .filter_map(|p| {
                let delta = p.spawn_pos - car.pos;
                let forward_dist = delta.dot(fwd);
                let lateral_dist = delta.dot(left).abs();
                if forward_dist > 1.5 && forward_dist < 85.0 && lateral_dist < 14.0 {
                    Some((forward_dist, delta))
                } else {
                    None
                }
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));

        if let Some((_, delta)) = target {
            let angle_err = delta.dot(left).atan2(delta.dot(fwd));
            CarInput {
                throttle: 0.95,
                brake: 0.0,
                steer: (angle_err * 2.2).clamp(-1.0, 1.0),
            }
        } else {
            self.bot.compute_input(session)
        }
    }
}

fn record_bot_ghost(track: &Track, grip: f32) -> Option<GhostRecording> {
    let mut ghost_session = GameSession::new(track.clone(), None);
    let bot = BotDriver {
        target_lateral_grip: grip,
        ..Default::default()
    };
    bot.run_laps(&mut ghost_session, 1, 100.0);
    ghost_session.best_ghost
}

fn measure_bot_time_to_finish_lap1(track: &Track, ghost: Option<GhostRecording>, grip: f32) -> f32 {
    let mut dry = GameSession::new(track.clone(), ghost);
    let bot = BotDriver {
        target_lateral_grip: grip,
        ..Default::default()
    };
    let max_steps = (100.0 / SIM_DT) as usize;
    for step_idx in 0..max_steps {
        let input = bot.compute_input(&dry);
        if matches!(
            dry.step(input, SIM_DT),
            Some(SessionEvent::CompletedLap(_) | SessionEvent::NewBestLap(_))
        ) {
            return (step_idx + 1) as f32 * SIM_DT;
        }
    }
    50.0
}

fn fast_forward_session(session: &mut GameSession, driver: &mut ProofDriver, seconds: f32) {
    let steps = (seconds.max(0.0) / SIM_DT).round() as usize;
    for _ in 0..steps {
        let input = driver.next_input(session);
        session.step(input, SIM_DT);
        driver.sim_time += SIM_DT;
        driver.peak_speed_kmh = driver.peak_speed_kmh.max(session.car.speed_kmh);
        driver.peak_rear_slip_deg = driver
            .peak_rear_slip_deg
            .max(session.car.rear_slip_angle.abs().to_degrees());
    }
}

pub(crate) fn build_initial_session_and_driver(cfg: &CliConfig) -> (GameSession, ProofDriver) {
    let track = Track::by_id(cfg.track_id);
    match cfg.scenario {
        Scenario::Race | Scenario::Loading => {
            let best_ghost = if cfg.no_ghost || cfg.scenario == Scenario::Loading {
                None
            } else {
                record_bot_ghost(&track, 0.99)
            };
            let mut session = GameSession::new(track, best_ghost);
            session.params = cfg.preset_params.clone();
            let mut driver = ProofDriver::new(cfg.scenario, BotDriver::default());
            fast_forward_session(&mut session, &mut driver, cfg.skip);
            (session, driver)
        }
        Scenario::Oversteer
        | Scenario::WallImpact
        | Scenario::OffTrack
        | Scenario::CurbCut
        | Scenario::Debris
        | Scenario::Pause
        | Scenario::PauseTracks
        | Scenario::Aerial
        | Scenario::AerialLive => {
            let mut session = GameSession::new(track, None);
            session.params = cfg.preset_params.clone();
            let mut driver = ProofDriver::new(cfg.scenario, BotDriver::default());
            fast_forward_session(&mut session, &mut driver, cfg.skip);
            (session, driver)
        }
        Scenario::GhostFinish => {
            let baseline_ghost = record_bot_ghost(&track, 0.99);
            let faster_grip = 1.05;
            let lap_time =
                measure_bot_time_to_finish_lap1(&track, baseline_ghost.clone(), faster_grip);
            let pre_roll = (lap_time - 4.0).max(0.0) + cfg.skip;
            let mut session = GameSession::new(track, baseline_ghost);
            session.params = cfg.preset_params.clone();
            let mut driver = ProofDriver::new(
                cfg.scenario,
                BotDriver {
                    target_lateral_grip: faster_grip,
                    ..Default::default()
                },
            );
            fast_forward_session(&mut session, &mut driver, pre_roll);
            (session, driver)
        }
        Scenario::Showcase => {
            let mut session = GameSession::new(track, None);
            session.params = cfg.preset_params.clone();
            let showcase_time = cfg.skip.min(SHOWCASE_ORBIT_SECS);
            let mut driver = ProofDriver::new(cfg.scenario, BotDriver::default());
            driver.showcase_time = showcase_time;
            driver.showcase_released = showcase_time >= SHOWCASE_ORBIT_SECS;
            if cfg.skip > SHOWCASE_ORBIT_SECS {
                fast_forward_session(&mut session, &mut driver, cfg.skip - SHOWCASE_ORBIT_SECS);
            }
            (session, driver)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use game::camera::CameraPreset;
    use sim::{CarParams, TrackId};

    use super::*;

    fn test_config(scenario: Scenario, skip: f32) -> CliConfig {
        CliConfig {
            scenario,
            track_id: TrackId::StuttgartCupRing,
            atmosphere: sim::AtmospherePreset::NightRain,
            duration: 1.0,
            skip,
            width: 320,
            height: 180,
            fps: 30,
            crf: 24,
            out: PathBuf::from("proofs/test.mp4"),
            poster: None,
            poster_only: false,
            no_ghost: true,
            no_hud: false,
            audio: false,
            overlay: None,
            camera_preset: CameraPreset::Wide,
            #[cfg(feature = "dev-tools")]
            preset_id: "stock".to_string(),
            preset_params: CarParams::default(),
        }
    }

    #[test]
    fn loading_and_aerial_scenarios_produce_zero_input_without_ghost() {
        let session = GameSession::new(Track::stuttgart_cup_ring(), None);
        for scenario in [Scenario::Loading, Scenario::Aerial] {
            let driver = ProofDriver::new(scenario, BotDriver::default());
            let input = driver.next_input(&session);
            assert_eq!(input.throttle, 0.0);
            assert_eq!(input.brake, 0.0);
            assert_eq!(input.steer, 0.0);
        }

        let (aerial_session, _) =
            build_initial_session_and_driver(&test_config(Scenario::Aerial, 0.0));
        assert!(aerial_session.best_ghost.is_none());
    }

    #[test]
    fn scripted_scenarios_follow_expected_phases() {
        let session = GameSession::new(Track::stuttgart_cup_ring(), None);

        let mut oversteer = ProofDriver::new(Scenario::Oversteer, BotDriver::default());
        assert_eq!(oversteer.next_input(&session).steer, 0.0);
        oversteer.sim_time = 2.8;
        assert_eq!(oversteer.next_input(&session).steer, 1.0);

        let wall = ProofDriver::new(Scenario::WallImpact, BotDriver::default());
        assert_eq!(wall.next_input(&session).throttle, 1.0);
        assert_eq!(wall.next_input(&session).steer, 0.0);

        let mut off_track = ProofDriver::new(Scenario::OffTrack, BotDriver::default());
        off_track.sim_time = 4.0;
        assert!(off_track.next_input(&session).steer > 0.0);
        off_track.sim_time = 5.0;
        assert!(off_track.next_input(&session).steer < 0.0);

        let mut curb_cut = ProofDriver::new(Scenario::CurbCut, BotDriver::default());
        curb_cut.sim_time = 3.6;
        assert!(curb_cut.next_input(&session).brake > 0.0);
        curb_cut.sim_time = 5.0;
        assert_eq!(curb_cut.next_input(&session).brake, 0.0);
    }

    #[test]
    fn fast_forward_advances_time_and_records_peaks() {
        let mut session = GameSession::new(Track::stuttgart_cup_ring(), None);
        let mut driver = ProofDriver::new(Scenario::Oversteer, BotDriver::default());
        fast_forward_session(&mut session, &mut driver, 1.0);
        assert!((driver.sim_time - 1.0).abs() < 1e-4);
        assert!(driver.peak_speed_kmh > 0.0);
    }

    #[test]
    fn showcase_skip_respects_orbit_duration() {
        let (_, before_release) =
            build_initial_session_and_driver(&test_config(Scenario::Showcase, 2.0));
        assert!(!before_release.showcase_released);
        assert!((before_release.showcase_time - 2.0).abs() < 1e-4);
        assert_eq!(before_release.sim_time, 0.0);

        let (_, after_release) =
            build_initial_session_and_driver(&test_config(Scenario::Showcase, 5.0));
        assert!(after_release.showcase_released);
        assert!((after_release.sim_time - 1.0).abs() < 1e-4);
    }
}
