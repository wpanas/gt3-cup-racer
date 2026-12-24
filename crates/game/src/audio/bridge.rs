//! Lock-free telemetry bridge and `Bevy` audio stream decoder for procedural racing SFX.

use core::time::Duration;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use bevy::audio::{ChannelCount, Decodable, SampleRate, Source};
use bevy::prelude::*;
use sim::{GameSession, RunState, SurfaceType};

use super::synth::RaceAudioSynth;
use super::{CONTROL_BLOCK_FRAMES, SAMPLE_RATE};

/// Mute state resource synced with the HUD `[M] SFX: On/Off` hint.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq)]
pub struct AudioMuted(pub bool);

/// Snapshot of simulation parameters consumed by the audio synthesizer.
#[derive(Clone, Copy, Debug)]
pub struct AudioTelemetry {
    pub rpm: f32,
    pub throttle: f32,
    pub brake: f32,
    pub speed_kmh: f32,
    pub gear: u8,
    pub front_slip: f32,
    pub rear_slip: f32,
    pub rear_slip_angle: f32,
    pub asphalt_ratio: f32,
    pub curb_ratio: f32,
    pub curb_left_ratio: f32,
    pub curb_right_ratio: f32,
    pub grass_ratio: f32,
    pub gravel_ratio: f32,
    pub crowd_proximity: f32,
    pub finish_hype: f32,
    pub rain_level: f32,
    pub wetness: f32,
    pub wind_boost: f32,
    pub is_racing: bool,
    pub paused: bool,
    pub muted: bool,
}

impl Default for AudioTelemetry {
    fn default() -> Self {
        Self {
            rpm: 2100.0,
            throttle: 0.0,
            brake: 0.0,
            speed_kmh: 0.0,
            gear: 1,
            front_slip: 0.0,
            rear_slip: 0.0,
            rear_slip_angle: 0.0,
            asphalt_ratio: 1.0,
            curb_ratio: 0.0,
            curb_left_ratio: 0.0,
            curb_right_ratio: 0.0,
            grass_ratio: 0.0,
            gravel_ratio: 0.0,
            crowd_proximity: 0.0,
            finish_hype: 0.0,
            rain_level: 0.0,
            wetness: 0.0,
            wind_boost: 0.0,
            is_racing: false,
            paused: false,
            muted: false,
        }
    }
}

impl AudioTelemetry {
    /// Extracts audio telemetry from the active simulation session.
    pub fn from_session(session: &GameSession, muted: bool) -> Self {
        let placements = crate::grandstands::compute_grandstand_placements(&session.track);
        Self::from_session_with_grandstands(session, muted, &placements)
    }

    /// Extracts audio telemetry using precomputed grandstand placements.
    pub fn from_session_with_grandstands(
        session: &GameSession,
        muted: bool,
        placements: &[crate::grandstands::GrandstandPlacement],
    ) -> Self {
        let mut asphalt = 0.0f32;
        let mut curb = 0.0f32;
        let mut curb_left = 0.0f32;
        let mut curb_right = 0.0f32;
        let mut grass = 0.0f32;
        let mut gravel = 0.0f32;
        for (idx, surface) in session.car.wheel_surfaces.iter().enumerate() {
            match surface {
                SurfaceType::Asphalt => asphalt += 0.25,
                SurfaceType::Curb => {
                    curb += 0.25;
                    if idx == 0 || idx == 2 {
                        curb_left += 0.5;
                    } else {
                        curb_right += 0.5;
                    }
                }
                SurfaceType::Grass => grass += 0.25,
                SurfaceType::Gravel => gravel += 0.25,
            }
        }

        Self {
            rpm: session.car.rpm,
            throttle: session.car.throttle,
            brake: if session.car.is_braking { 1.0 } else { 0.0 },
            speed_kmh: session.car.speed_kmh,
            gear: session.car.gear,
            front_slip: session.car.front_slip,
            rear_slip: session.car.rear_slip,
            rear_slip_angle: session.car.rear_slip_angle,
            asphalt_ratio: asphalt,
            curb_ratio: curb,
            curb_left_ratio: curb_left,
            curb_right_ratio: curb_right,
            grass_ratio: grass,
            gravel_ratio: gravel,
            crowd_proximity: crate::grandstands::crowd_proximity_in(placements, session.car.pos),
            finish_hype: crate::grandstands::finish_approach_hype(session),
            rain_level: 0.0,
            wetness: 0.0,
            wind_boost: 0.0,
            is_racing: session.run_state != RunState::Ready,
            paused: false,
            muted,
        }
    }

    /// Populates `rain_level`, `wetness`, and `wind_boost` from an [`sim::AtmospherePreset`].
    #[must_use]
    pub fn with_atmosphere(mut self, preset: sim::AtmospherePreset) -> Self {
        let profile = crate::atmosphere::AtmosphereProfile::for_preset(preset);
        self.rain_level = profile.audio_rain_level;
        self.wetness = profile.audio_wetness;
        self.wind_boost = profile.audio_wind_boost;
        self
    }
}

struct AtomicF32(AtomicU32);

impl AtomicF32 {
    fn new(val: f32) -> Self {
        Self(AtomicU32::new(val.to_bits()))
    }

    fn load(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }

    fn store(&self, val: f32) {
        self.0.store(val.to_bits(), Ordering::Relaxed);
    }
}

/// Lock-free shared state bridged between Bevy's ECS thread and the audio callback thread.
pub struct SharedAudioState {
    rpm: AtomicF32,
    throttle: AtomicF32,
    brake: AtomicF32,
    speed_kmh: AtomicF32,
    gear: AtomicU32,
    front_slip: AtomicF32,
    rear_slip: AtomicF32,
    rear_slip_angle: AtomicF32,
    asphalt_ratio: AtomicF32,
    curb_ratio: AtomicF32,
    curb_left_ratio: AtomicF32,
    curb_right_ratio: AtomicF32,
    grass_ratio: AtomicF32,
    gravel_ratio: AtomicF32,
    crowd_proximity: AtomicF32,
    finish_hype: AtomicF32,
    rain_level: AtomicF32,
    wetness: AtomicF32,
    wind_boost: AtomicF32,
    is_racing: AtomicBool,
    paused: AtomicBool,
    muted: AtomicBool,
    wall_impact_seq: AtomicU32,
    wall_impact_speed: AtomicF32,
    prop_impact_seq: AtomicU32,
    prop_impact_speed: AtomicF32,
    prop_impact_broke: AtomicBool,
    lap_seq: AtomicU32,
    lap_is_new_best: AtomicBool,
    countdown_beep_seq: AtomicU32,
    countdown_beep_is_go: AtomicBool,
    reset_seq: AtomicU32,
}

impl Default for SharedAudioState {
    fn default() -> Self {
        let def = AudioTelemetry::default();
        Self {
            rpm: AtomicF32::new(def.rpm),
            throttle: AtomicF32::new(def.throttle),
            brake: AtomicF32::new(def.brake),
            speed_kmh: AtomicF32::new(def.speed_kmh),
            gear: AtomicU32::new(u32::from(def.gear)),
            front_slip: AtomicF32::new(def.front_slip),
            rear_slip: AtomicF32::new(def.rear_slip),
            rear_slip_angle: AtomicF32::new(def.rear_slip_angle),
            asphalt_ratio: AtomicF32::new(def.asphalt_ratio),
            curb_ratio: AtomicF32::new(def.curb_ratio),
            curb_left_ratio: AtomicF32::new(def.curb_left_ratio),
            curb_right_ratio: AtomicF32::new(def.curb_right_ratio),
            grass_ratio: AtomicF32::new(def.grass_ratio),
            gravel_ratio: AtomicF32::new(def.gravel_ratio),
            crowd_proximity: AtomicF32::new(def.crowd_proximity),
            finish_hype: AtomicF32::new(def.finish_hype),
            rain_level: AtomicF32::new(def.rain_level),
            wetness: AtomicF32::new(def.wetness),
            wind_boost: AtomicF32::new(def.wind_boost),
            is_racing: AtomicBool::new(def.is_racing),
            paused: AtomicBool::new(def.paused),
            muted: AtomicBool::new(def.muted),
            wall_impact_seq: AtomicU32::new(0),
            wall_impact_speed: AtomicF32::new(0.0),
            prop_impact_seq: AtomicU32::new(0),
            prop_impact_speed: AtomicF32::new(0.0),
            prop_impact_broke: AtomicBool::new(false),
            lap_seq: AtomicU32::new(0),
            lap_is_new_best: AtomicBool::new(false),
            countdown_beep_seq: AtomicU32::new(0),
            countdown_beep_is_go: AtomicBool::new(false),
            reset_seq: AtomicU32::new(0),
        }
    }
}

impl SharedAudioState {
    fn store_telemetry(&self, t: AudioTelemetry) {
        self.rpm.store(t.rpm);
        self.throttle.store(t.throttle);
        self.brake.store(t.brake);
        self.speed_kmh.store(t.speed_kmh);
        self.gear.store(u32::from(t.gear), Ordering::Relaxed);
        self.front_slip.store(t.front_slip);
        self.rear_slip.store(t.rear_slip);
        self.rear_slip_angle.store(t.rear_slip_angle);
        self.asphalt_ratio.store(t.asphalt_ratio);
        self.curb_ratio.store(t.curb_ratio);
        self.curb_left_ratio.store(t.curb_left_ratio);
        self.curb_right_ratio.store(t.curb_right_ratio);
        self.grass_ratio.store(t.grass_ratio);
        self.gravel_ratio.store(t.gravel_ratio);
        self.crowd_proximity.store(t.crowd_proximity);
        self.finish_hype.store(t.finish_hype);
        self.rain_level.store(t.rain_level);
        self.wetness.store(t.wetness);
        self.wind_boost.store(t.wind_boost);
        self.is_racing.store(t.is_racing, Ordering::Relaxed);
        self.paused.store(t.paused, Ordering::Relaxed);
        self.muted.store(t.muted, Ordering::Relaxed);
    }

    fn load_telemetry(&self) -> AudioTelemetry {
        AudioTelemetry {
            rpm: self.rpm.load(),
            throttle: self.throttle.load(),
            brake: self.brake.load(),
            speed_kmh: self.speed_kmh.load(),
            gear: self.gear.load(Ordering::Relaxed).clamp(1, 6) as u8,
            front_slip: self.front_slip.load(),
            rear_slip: self.rear_slip.load(),
            rear_slip_angle: self.rear_slip_angle.load(),
            asphalt_ratio: self.asphalt_ratio.load(),
            curb_ratio: self.curb_ratio.load(),
            curb_left_ratio: self.curb_left_ratio.load(),
            curb_right_ratio: self.curb_right_ratio.load(),
            grass_ratio: self.grass_ratio.load(),
            gravel_ratio: self.gravel_ratio.load(),
            crowd_proximity: self.crowd_proximity.load(),
            finish_hype: self.finish_hype.load(),
            rain_level: self.rain_level.load(),
            wetness: self.wetness.load(),
            wind_boost: self.wind_boost.load(),
            is_racing: self.is_racing.load(Ordering::Relaxed),
            paused: self.paused.load(Ordering::Relaxed),
            muted: self.muted.load(Ordering::Relaxed),
        }
    }
}

/// ECS resource used by simulation and input systems to drive live audio.
#[derive(Resource, Clone, Default)]
pub struct AudioControl {
    pub(super) shared: Arc<SharedAudioState>,
}

impl AudioControl {
    pub fn push_telemetry(&self, telemetry: AudioTelemetry) {
        self.shared.store_telemetry(telemetry);
    }

    pub fn trigger_wall_impact(&self, speed_mps: f32) {
        self.shared.wall_impact_speed.store(speed_mps);
        self.shared.wall_impact_seq.fetch_add(1, Ordering::Release);
    }

    pub fn trigger_prop_impact(&self, speed_mps: f32, broke: bool) {
        self.shared.prop_impact_speed.store(speed_mps);
        self.shared
            .prop_impact_broke
            .store(broke, Ordering::Relaxed);
        self.shared.prop_impact_seq.fetch_add(1, Ordering::Release);
    }

    pub fn trigger_lap_complete(&self, is_new_best: bool) {
        self.shared
            .lap_is_new_best
            .store(is_new_best, Ordering::Relaxed);
        self.shared.lap_seq.fetch_add(1, Ordering::Release);
    }

    pub fn trigger_countdown_beep(&self, is_go: bool) {
        self.shared
            .countdown_beep_is_go
            .store(is_go, Ordering::Relaxed);
        self.shared
            .countdown_beep_seq
            .fetch_add(1, Ordering::Release);
    }

    pub fn trigger_reset(&self) {
        self.shared.reset_seq.fetch_add(1, Ordering::Release);
    }

    pub fn set_muted(&self, muted: bool) {
        self.shared.muted.store(muted, Ordering::Relaxed);
    }
}

/// Bevy asset wrapping the lock-free shared audio bridge.
#[derive(Asset, TypePath, Clone)]
pub struct RaceAudioAsset {
    pub shared: Arc<SharedAudioState>,
}

/// Infinite stereo streaming decoder fed by `RaceAudioSynth`.
pub struct RaceAudioDecoder {
    shared: Arc<SharedAudioState>,
    synth: RaceAudioSynth,
    pending_right: Option<f32>,
    frames_until_poll: usize,
    seen_wall_seq: u32,
    seen_prop_seq: u32,
    seen_lap_seq: u32,
    seen_countdown_beep_seq: u32,
    seen_reset_seq: u32,
}

impl RaceAudioDecoder {
    fn new(shared: Arc<SharedAudioState>) -> Self {
        let seen_wall_seq = shared.wall_impact_seq.load(Ordering::Acquire);
        let seen_prop_seq = shared.prop_impact_seq.load(Ordering::Acquire);
        let seen_lap_seq = shared.lap_seq.load(Ordering::Acquire);
        let seen_countdown_beep_seq = shared.countdown_beep_seq.load(Ordering::Acquire);
        let seen_reset_seq = shared.reset_seq.load(Ordering::Acquire);
        let mut synth = RaceAudioSynth::new(SAMPLE_RATE);
        synth.update_telemetry(shared.load_telemetry());

        Self {
            shared,
            synth,
            pending_right: None,
            frames_until_poll: 0,
            seen_wall_seq,
            seen_prop_seq,
            seen_lap_seq,
            seen_countdown_beep_seq,
            seen_reset_seq,
        }
    }

    fn poll_shared_state(&mut self) {
        let reset_seq = self.shared.reset_seq.load(Ordering::Acquire);
        if reset_seq != self.seen_reset_seq {
            self.seen_reset_seq = reset_seq;
            self.synth.reset();
        }

        self.synth.update_telemetry(self.shared.load_telemetry());

        let wall_seq = self.shared.wall_impact_seq.load(Ordering::Acquire);
        if wall_seq != self.seen_wall_seq {
            self.seen_wall_seq = wall_seq;
            let speed = self.shared.wall_impact_speed.load();
            self.synth.trigger_wall_impact(speed);
        }

        let prop_seq = self.shared.prop_impact_seq.load(Ordering::Acquire);
        if prop_seq != self.seen_prop_seq {
            self.seen_prop_seq = prop_seq;
            let speed = self.shared.prop_impact_speed.load();
            let broke = self.shared.prop_impact_broke.load(Ordering::Relaxed);
            self.synth.trigger_prop_impact(speed, broke);
        }

        let lap_seq = self.shared.lap_seq.load(Ordering::Acquire);
        if lap_seq != self.seen_lap_seq {
            self.seen_lap_seq = lap_seq;
            let is_new_best = self.shared.lap_is_new_best.load(Ordering::Relaxed);
            self.synth.trigger_lap_complete(is_new_best);
        }

        let beep_seq = self.shared.countdown_beep_seq.load(Ordering::Acquire);
        if beep_seq != self.seen_countdown_beep_seq {
            self.seen_countdown_beep_seq = beep_seq;
            let is_go = self.shared.countdown_beep_is_go.load(Ordering::Relaxed);
            self.synth.trigger_countdown_beep(is_go);
        }
    }
}

impl Iterator for RaceAudioDecoder {
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        if let Some(right) = self.pending_right.take() {
            return Some(right);
        }
        if self.frames_until_poll == 0 {
            self.poll_shared_state();
            self.frames_until_poll = CONTROL_BLOCK_FRAMES;
        }
        self.frames_until_poll -= 1;

        let [left, right] = self.synth.next_stereo_frame();
        self.pending_right = Some(right);
        Some(left)
    }
}

impl Source for RaceAudioDecoder {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        ChannelCount::new(2).expect("stereo channel count 2 is non-zero")
    }

    fn sample_rate(&self) -> SampleRate {
        SampleRate::new(SAMPLE_RATE).expect("SAMPLE_RATE is non-zero")
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

impl Decodable for RaceAudioAsset {
    type Decoder = RaceAudioDecoder;

    fn decoder(&self) -> Self::Decoder {
        RaceAudioDecoder::new(Arc::clone(&self.shared))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_session_computes_left_and_right_curb_ratios() {
        let mut session = GameSession::new(sim::Track::stuttgart_cup_ring(), None);
        // [FL, FR, RL, RR] -> left wheels on curb, right wheels on asphalt
        session.car.wheel_surfaces = [
            SurfaceType::Curb,
            SurfaceType::Asphalt,
            SurfaceType::Curb,
            SurfaceType::Asphalt,
        ];
        let t_left = AudioTelemetry::from_session(&session, false);
        assert!((t_left.curb_ratio - 0.5).abs() < 1e-6);
        assert!((t_left.curb_left_ratio - 1.0).abs() < 1e-6);
        assert!((t_left.curb_right_ratio - 0.0).abs() < 1e-6);

        // Only RR on curb
        session.car.wheel_surfaces = [
            SurfaceType::Asphalt,
            SurfaceType::Asphalt,
            SurfaceType::Asphalt,
            SurfaceType::Curb,
        ];
        let t_rr = AudioTelemetry::from_session(&session, false);
        assert!((t_rr.curb_ratio - 0.25).abs() < 1e-6);
        assert!((t_rr.curb_left_ratio - 0.0).abs() < 1e-6);
        assert!((t_rr.curb_right_ratio - 0.5).abs() < 1e-6);
    }

    #[test]
    fn audio_control_roundtrips_telemetry_and_mute() {
        let control = AudioControl::default();
        let telemetry = AudioTelemetry {
            rpm: 6750.0,
            throttle: 0.85,
            brake: 0.2,
            speed_kmh: 174.5,
            gear: 4,
            front_slip: 0.3,
            rear_slip: 0.7,
            rear_slip_angle: 0.15,
            asphalt_ratio: 0.75,
            curb_ratio: 0.25,
            curb_left_ratio: 0.5,
            curb_right_ratio: 0.0,
            grass_ratio: 0.0,
            gravel_ratio: 0.0,
            crowd_proximity: 0.6,
            finish_hype: 0.4,
            rain_level: 0.65,
            wetness: 1.0,
            wind_boost: 0.25,
            is_racing: true,
            paused: true,
            muted: false,
        };
        control.push_telemetry(telemetry);
        let loaded = control.shared.load_telemetry();
        assert!((loaded.rpm - 6750.0).abs() < 1e-6);
        assert_eq!(loaded.gear, 4);
        assert!((loaded.rain_level - 0.65).abs() < 1e-6);
        assert!((loaded.wetness - 1.0).abs() < 1e-6);
        assert!((loaded.wind_boost - 0.25).abs() < 1e-6);
        assert!(loaded.is_racing);
        assert!(loaded.paused);
        assert!(!loaded.muted);

        control.set_muted(true);
        assert!(control.shared.load_telemetry().muted);
    }

    #[test]
    fn decoder_reports_stereo_metadata_and_polls_events() {
        let control = AudioControl::default();
        let asset = RaceAudioAsset {
            shared: Arc::clone(&control.shared),
        };
        let mut decoder = asset.decoder();

        assert_eq!(decoder.channels().get(), 2);
        assert_eq!(decoder.sample_rate().get(), SAMPLE_RATE);
        assert!(decoder.current_span_len().is_none());
        assert!(decoder.total_duration().is_none());

        control.push_telemetry(AudioTelemetry {
            rpm: 5000.0,
            throttle: 0.5,
            is_racing: true,
            ..AudioTelemetry::default()
        });
        control.trigger_wall_impact(14.0);
        control.trigger_prop_impact(18.0, true);
        control.trigger_lap_complete(true);
        control.trigger_countdown_beep(false);
        control.trigger_countdown_beep(true);

        // Drain more than CONTROL_BLOCK_FRAMES stereo frames so poll_shared_state runs.
        for _ in 0..(CONTROL_BLOCK_FRAMES * 4) {
            let sample = decoder.next().expect("infinite stream yields sample");
            assert!(sample.is_finite() && sample.abs() <= 1.0);
        }

        control.trigger_reset();
        for _ in 0..(CONTROL_BLOCK_FRAMES * 4) {
            let sample = decoder.next().expect("infinite stream yields sample");
            assert!(sample.is_finite() && sample.abs() <= 1.0);
        }
    }
}
