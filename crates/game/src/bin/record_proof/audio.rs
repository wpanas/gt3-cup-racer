//! Offline audio sample accumulator and WAV/PCM pipe helpers for `record_proof`.

use bevy::prelude::Resource;
use game::audio::{AudioTelemetry, RaceAudioSynth, SAMPLE_RATE};
use sim::{AtmospherePreset, GameSession, SessionEvent};

#[derive(Resource)]
pub(crate) struct ProofAudioRecorder {
    enabled: bool,
    atmosphere: AtmospherePreset,
    synth: RaceAudioSynth,
    samples: Vec<f32>,
    sample_remainder: f64,
}

impl ProofAudioRecorder {
    pub(crate) fn new(
        enabled: bool,
        initial_session: &GameSession,
        atmosphere: AtmospherePreset,
    ) -> Self {
        let mut synth = RaceAudioSynth::new(SAMPLE_RATE);
        synth.update_telemetry(
            AudioTelemetry::from_session(initial_session, false).with_atmosphere(atmosphere),
        );
        Self {
            enabled,
            atmosphere,
            synth,
            samples: Vec::new(),
            sample_remainder: 0.0,
        }
    }

    pub(crate) fn record_step(
        &mut self,
        session: &GameSession,
        dt: f32,
        event: Option<SessionEvent>,
    ) {
        if !self.enabled {
            return;
        }
        self.synth.update_telemetry(
            AudioTelemetry::from_session(session, false).with_atmosphere(self.atmosphere),
        );
        if session.car.wall_impact > 1.0 {
            self.synth.trigger_wall_impact(session.car.wall_impact);
        }
        for ev in &session.props.last_impacts {
            self.synth.trigger_prop_impact(ev.speed, ev.broke);
        }
        match event {
            Some(SessionEvent::NewBestLap(_)) => self.synth.trigger_lap_complete(true),
            Some(SessionEvent::CompletedLap(_)) => self.synth.trigger_lap_complete(false),
            Some(
                SessionEvent::Started | SessionEvent::CornerCut | SessionEvent::InvalidatedLap(_),
            )
            | None => {}
        }

        let exact_frames = f64::from(dt) * f64::from(SAMPLE_RATE) + self.sample_remainder;
        let num_frames = exact_frames.floor() as usize;
        self.sample_remainder = exact_frames - (num_frames as f64);

        self.samples.reserve(num_frames * 2);
        for _ in 0..num_frames {
            let [l, r] = self.synth.next_stereo_frame();
            self.samples.push(l);
            self.samples.push(r);
        }
    }

    pub(crate) fn record_paused_step(&mut self, session: &GameSession, dt: f32) {
        if !self.enabled {
            return;
        }
        let mut telemetry =
            AudioTelemetry::from_session(session, false).with_atmosphere(self.atmosphere);
        telemetry.paused = true;
        self.synth.update_telemetry(telemetry);

        let exact_frames = f64::from(dt) * f64::from(SAMPLE_RATE) + self.sample_remainder;
        let num_frames = exact_frames.floor() as usize;
        self.sample_remainder = exact_frames - (num_frames as f64);

        self.samples.reserve(num_frames * 2);
        for _ in 0..num_frames {
            let [l, r] = self.synth.next_stereo_frame();
            self.samples.push(l);
            self.samples.push(r);
        }
    }

    pub(crate) fn trigger_countdown_beep(&mut self, is_go: bool) {
        if self.enabled {
            self.synth.trigger_countdown_beep(is_go);
        }
    }

    pub(crate) fn samples(&self) -> &[f32] {
        &self.samples
    }
}

#[cfg(test)]
mod tests {
    use sim::{PropImpactEvent, PropKind, Track};

    use super::*;

    #[test]
    fn disabled_recorder_accumulates_no_samples() {
        let session = GameSession::new(Track::stuttgart_cup_ring(), None);
        let mut rec = ProofAudioRecorder::new(false, &session, AtmospherePreset::NightRain);
        rec.record_step(&session, 1.0 / 60.0, Some(SessionEvent::Started));
        assert_eq!(rec.samples(), [0.0_f32; 0]);
    }

    #[test]
    fn enabled_recorder_accumulates_interleaved_stereo_with_fractional_dt() {
        let mut session = GameSession::new(Track::stuttgart_cup_ring(), None);
        let mut rec = ProofAudioRecorder::new(true, &session, AtmospherePreset::GoldenMorning);

        // 1/120s at 44_100 Hz = 367.5 stereo frames -> 367 frames (734 samples) then 368 frames (1470 total).
        let dt = 1.0 / 120.0;
        let first_frames = (f64::from(dt) * f64::from(SAMPLE_RATE)).floor() as usize;
        rec.record_step(&session, dt, None);
        assert_eq!(rec.samples().len(), first_frames * 2);

        // Trigger wall impact, prop impact, and lap completion events; fractional remainder carries over.
        session.car.wall_impact = 5.0;
        session.props.last_impacts.push(PropImpactEvent {
            pos: bevy::prelude::Vec2::ZERO,
            dir: bevy::prelude::Vec2::X,
            kind: PropKind::ApexBollard,
            speed: 12.0,
            broke: true,
        });
        rec.record_step(&session, dt, Some(SessionEvent::NewBestLap(45.0)));
        let total_frames = (2.0 * f64::from(dt) * f64::from(SAMPLE_RATE)).floor() as usize;
        assert_eq!(rec.samples().len(), total_frames * 2);
    }
}
