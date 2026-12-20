use core::f32::consts::TAU;
use core::time::Duration;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use bevy::audio::{
    AddAudioSource, AudioPlayer, ChannelCount, Decodable, PlaybackSettings, SampleRate, Source,
};
use bevy::prelude::*;
use sim::{GameSession, RunState, SurfaceType};

use crate::SimSessionResource;

pub const SAMPLE_RATE: u32 = 44_100;
const CONTROL_BLOCK_FRAMES: usize = 64;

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
    pub is_racing: bool,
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
            is_racing: false,
            muted: false,
        }
    }
}

impl AudioTelemetry {
    /// Extracts audio telemetry from the active simulation session.
    pub fn from_session(session: &GameSession, muted: bool) -> Self {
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
            crowd_proximity: crate::grandstands::crowd_proximity_at(
                &session.track,
                session.car.pos,
            ),
            finish_hype: crate::grandstands::finish_approach_hype(session),
            is_racing: session.run_state != RunState::Ready,
            muted,
        }
    }
}

/// Lock-free shared state bridged between Bevy's ECS thread and the audio callback thread.
pub struct SharedAudioState {
    rpm: AtomicU32,
    throttle: AtomicU32,
    brake: AtomicU32,
    speed_kmh: AtomicU32,
    gear: AtomicU32,
    front_slip: AtomicU32,
    rear_slip: AtomicU32,
    rear_slip_angle: AtomicU32,
    asphalt_ratio: AtomicU32,
    curb_ratio: AtomicU32,
    curb_left_ratio: AtomicU32,
    curb_right_ratio: AtomicU32,
    grass_ratio: AtomicU32,
    gravel_ratio: AtomicU32,
    crowd_proximity: AtomicU32,
    finish_hype: AtomicU32,
    is_racing: AtomicBool,
    muted: AtomicBool,
    wall_impact_seq: AtomicU32,
    wall_impact_speed: AtomicU32,
    prop_impact_seq: AtomicU32,
    prop_impact_speed: AtomicU32,
    prop_impact_broke: AtomicBool,
    lap_seq: AtomicU32,
    lap_is_new_best: AtomicBool,
    reset_seq: AtomicU32,
}

impl Default for SharedAudioState {
    fn default() -> Self {
        let def = AudioTelemetry::default();
        Self {
            rpm: AtomicU32::new(def.rpm.to_bits()),
            throttle: AtomicU32::new(def.throttle.to_bits()),
            brake: AtomicU32::new(def.brake.to_bits()),
            speed_kmh: AtomicU32::new(def.speed_kmh.to_bits()),
            gear: AtomicU32::new(u32::from(def.gear)),
            front_slip: AtomicU32::new(def.front_slip.to_bits()),
            rear_slip: AtomicU32::new(def.rear_slip.to_bits()),
            rear_slip_angle: AtomicU32::new(def.rear_slip_angle.to_bits()),
            asphalt_ratio: AtomicU32::new(def.asphalt_ratio.to_bits()),
            curb_ratio: AtomicU32::new(def.curb_ratio.to_bits()),
            curb_left_ratio: AtomicU32::new(def.curb_left_ratio.to_bits()),
            curb_right_ratio: AtomicU32::new(def.curb_right_ratio.to_bits()),
            grass_ratio: AtomicU32::new(def.grass_ratio.to_bits()),
            gravel_ratio: AtomicU32::new(def.gravel_ratio.to_bits()),
            crowd_proximity: AtomicU32::new(def.crowd_proximity.to_bits()),
            finish_hype: AtomicU32::new(def.finish_hype.to_bits()),
            is_racing: AtomicBool::new(def.is_racing),
            muted: AtomicBool::new(def.muted),
            wall_impact_seq: AtomicU32::new(0),
            wall_impact_speed: AtomicU32::new(0.0f32.to_bits()),
            prop_impact_seq: AtomicU32::new(0),
            prop_impact_speed: AtomicU32::new(0.0f32.to_bits()),
            prop_impact_broke: AtomicBool::new(false),
            lap_seq: AtomicU32::new(0),
            lap_is_new_best: AtomicBool::new(false),
            reset_seq: AtomicU32::new(0),
        }
    }
}

impl SharedAudioState {
    fn store_telemetry(&self, t: AudioTelemetry) {
        self.rpm.store(t.rpm.to_bits(), Ordering::Relaxed);
        self.throttle.store(t.throttle.to_bits(), Ordering::Relaxed);
        self.brake.store(t.brake.to_bits(), Ordering::Relaxed);
        self.speed_kmh
            .store(t.speed_kmh.to_bits(), Ordering::Relaxed);
        self.gear.store(u32::from(t.gear), Ordering::Relaxed);
        self.front_slip
            .store(t.front_slip.to_bits(), Ordering::Relaxed);
        self.rear_slip
            .store(t.rear_slip.to_bits(), Ordering::Relaxed);
        self.rear_slip_angle
            .store(t.rear_slip_angle.to_bits(), Ordering::Relaxed);
        self.asphalt_ratio
            .store(t.asphalt_ratio.to_bits(), Ordering::Relaxed);
        self.curb_ratio
            .store(t.curb_ratio.to_bits(), Ordering::Relaxed);
        self.curb_left_ratio
            .store(t.curb_left_ratio.to_bits(), Ordering::Relaxed);
        self.curb_right_ratio
            .store(t.curb_right_ratio.to_bits(), Ordering::Relaxed);
        self.grass_ratio
            .store(t.grass_ratio.to_bits(), Ordering::Relaxed);
        self.gravel_ratio
            .store(t.gravel_ratio.to_bits(), Ordering::Relaxed);
        self.crowd_proximity
            .store(t.crowd_proximity.to_bits(), Ordering::Relaxed);
        self.finish_hype
            .store(t.finish_hype.to_bits(), Ordering::Relaxed);
        self.is_racing.store(t.is_racing, Ordering::Relaxed);
        self.muted.store(t.muted, Ordering::Relaxed);
    }

    fn load_telemetry(&self) -> AudioTelemetry {
        AudioTelemetry {
            rpm: f32::from_bits(self.rpm.load(Ordering::Relaxed)),
            throttle: f32::from_bits(self.throttle.load(Ordering::Relaxed)),
            brake: f32::from_bits(self.brake.load(Ordering::Relaxed)),
            speed_kmh: f32::from_bits(self.speed_kmh.load(Ordering::Relaxed)),
            gear: self.gear.load(Ordering::Relaxed).clamp(1, 6) as u8,
            front_slip: f32::from_bits(self.front_slip.load(Ordering::Relaxed)),
            rear_slip: f32::from_bits(self.rear_slip.load(Ordering::Relaxed)),
            rear_slip_angle: f32::from_bits(self.rear_slip_angle.load(Ordering::Relaxed)),
            asphalt_ratio: f32::from_bits(self.asphalt_ratio.load(Ordering::Relaxed)),
            curb_ratio: f32::from_bits(self.curb_ratio.load(Ordering::Relaxed)),
            curb_left_ratio: f32::from_bits(self.curb_left_ratio.load(Ordering::Relaxed)),
            curb_right_ratio: f32::from_bits(self.curb_right_ratio.load(Ordering::Relaxed)),
            grass_ratio: f32::from_bits(self.grass_ratio.load(Ordering::Relaxed)),
            gravel_ratio: f32::from_bits(self.gravel_ratio.load(Ordering::Relaxed)),
            crowd_proximity: f32::from_bits(self.crowd_proximity.load(Ordering::Relaxed)),
            finish_hype: f32::from_bits(self.finish_hype.load(Ordering::Relaxed)),
            is_racing: self.is_racing.load(Ordering::Relaxed),
            muted: self.muted.load(Ordering::Relaxed),
        }
    }
}

/// ECS resource used by simulation and input systems to drive live audio.
#[derive(Resource, Clone)]
pub struct AudioControl {
    shared: Arc<SharedAudioState>,
}

impl Default for AudioControl {
    fn default() -> Self {
        Self {
            shared: Arc::new(SharedAudioState::default()),
        }
    }
}

impl AudioControl {
    pub fn push_telemetry(&self, telemetry: AudioTelemetry) {
        self.shared.store_telemetry(telemetry);
    }

    pub fn trigger_wall_impact(&self, speed_mps: f32) {
        self.shared
            .wall_impact_speed
            .store(speed_mps.to_bits(), Ordering::Relaxed);
        self.shared.wall_impact_seq.fetch_add(1, Ordering::Release);
    }

    pub fn trigger_prop_impact(&self, speed_mps: f32, broke: bool) {
        self.shared
            .prop_impact_speed
            .store(speed_mps.to_bits(), Ordering::Relaxed);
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

    pub fn trigger_reset(&self) {
        self.shared.reset_seq.fetch_add(1, Ordering::Release);
    }

    pub fn set_muted(&self, muted: bool) {
        self.shared.muted.store(muted, Ordering::Relaxed);
    }
}

/// Transposed Direct-Form II biquad filter for zero-allocation DSP shaping.
#[derive(Clone, Debug, Default)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Biquad {
    fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    fn set_lowpass(&mut self, sample_rate: f32, cutoff_hz: f32, q: f32) {
        let fc = cutoff_hz.clamp(20.0, sample_rate * 0.42);
        let q = q.max(0.5);
        let w0 = TAU * fc / sample_rate;
        let (sin_w, cos_w) = w0.sin_cos();
        let alpha = sin_w / (2.0 * q);
        let a0_inv = 1.0 / (1.0 + alpha);

        let b1 = (1.0 - cos_w) * a0_inv;
        self.b0 = b1 * 0.5;
        self.b1 = b1;
        self.b2 = self.b0;
        self.a1 = (-2.0 * cos_w) * a0_inv;
        self.a2 = (1.0 - alpha) * a0_inv;
    }

    /// Constant-0-dB-peak bandpass filter.
    fn set_bandpass(&mut self, sample_rate: f32, center_hz: f32, q: f32) {
        let fc = center_hz.clamp(20.0, sample_rate * 0.42);
        let q = q.max(0.5);
        let w0 = TAU * fc / sample_rate;
        let (sin_w, cos_w) = w0.sin_cos();
        let alpha = sin_w / (2.0 * q);
        let a0_inv = 1.0 / (1.0 + alpha);

        self.b0 = alpha * a0_inv;
        self.b1 = 0.0;
        self.b2 = -alpha * a0_inv;
        self.a1 = (-2.0 * cos_w) * a0_inv;
        self.a2 = (1.0 - alpha) * a0_inv;
    }

    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let out = self.b0 * input + self.z1;
        let z1_next = self.b1 * input - self.a1 * out + self.z2;
        let z2_next = self.b2 * input - self.a2 * out;
        // Guard against denormals/non-finite states.
        self.z1 = if z1_next.abs() < 1e-18 { 0.0 } else { z1_next };
        self.z2 = if z2_next.abs() < 1e-18 { 0.0 } else { z2_next };
        out
    }
}

/// Fast deterministic PRNG for noise synthesis on the audio thread.
#[derive(Clone, Debug)]
struct XorShift32(u32);

impl XorShift32 {
    fn new(seed: u32) -> Self {
        Self(seed.max(1))
    }

    #[inline]
    fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    #[inline]
    fn next_unit(&mut self) -> f32 {
        (self.next_u32() as f32) * (1.0 / u32::MAX as f32)
    }

    #[inline]
    fn next_bipolar(&mut self) -> f32 {
        self.next_unit() * 2.0 - 1.0
    }
}

/// Pure-Rust procedural stereo racing audio synthesizer.
pub struct RaceAudioSynth {
    sample_rate: f32,
    inv_sample_rate: f32,
    rng: XorShift32,
    telemetry: AudioTelemetry,

    // Smoothed parameters
    rpm_smooth: f32,
    throttle_smooth: f32,
    brake_smooth: f32,
    speed_smooth: f32,
    front_slip_smooth: f32,
    rear_slip_smooth: f32,
    slip_angle_smooth: f32,
    asphalt_smooth: f32,
    curb_smooth: f32,
    curb_left_smooth: f32,
    curb_right_smooth: f32,
    grass_smooth: f32,
    gravel_smooth: f32,
    mute_gain: f32,
    racing_gain: f32,

    // Engine phases & envelopes
    half_phase: f32,
    idle_lope_phase: f32,
    limiter_phase: f32,
    gearbox_phase: f32,
    prev_gear: u8,
    prev_is_racing: bool,
    upshift_cut_env: f32,
    upshift_pop_env: f32,
    downshift_blip_rpm: f32,
    overrun_env: f32,
    overrun_cooldown: f32,

    // Engine & overrun filters
    engine_body_lp: Biquad,
    engine_intake_bp: Biquad,
    shift_pop_bp: Biquad,
    overrun_bp: Biquad,

    // Tire screech oscillators & resonant filters
    tire_lfo1_phase: f32,
    tire_lfo2_phase: f32,
    tire_tonal_phase: f32,
    tire_mode1_bp: Biquad,
    tire_mode2_bp: Biquad,
    tire_mode3_bp: Biquad,
    tire_scrub_bp: Biquad,

    // Surface & wind filters
    curb_phase: f32,
    curb_rear_phase: f32,
    curb_hit_env: f32,
    curb_rear_hit_env: f32,
    curb_thump_phase: f32,
    curb_low_lp: Biquad,
    curb_body_bp: Biquad,
    curb_slap_bp: Biquad,
    grass_bp: Biquad,
    gravel_bp: Biquad,
    gravel_grain_env: f32,
    gravel_grain_phase: f32,
    gravel_grain_freq: f32,
    wind_lp: Biquad,
    wind_bp: Biquad,

    // One-shot impact & lap chimes
    impact_env: f32,
    impact_phase: f32,
    impact_strength: f32,
    impact_cooldown: f32,
    impact_lp: Biquad,
    prop_impact_env: f32,
    prop_impact_phase: f32,
    prop_impact_strength: f32,
    prop_impact_broke: bool,
    prop_impact_cooldown: f32,
    prop_impact_bp: Biquad,
    chime_timer: f32,
    chime_duration: f32,
    chime_is_new_best: bool,
    chime_phase: f32,

    // Grandstand crowd ambience, vocal cheers & applause
    crowd_prox_smooth: f32,
    finish_hype_smooth: f32,
    crowd_cheer_env: f32,
    crowd_cheer_timer: f32,
    crowd_cheer_is_best: bool,
    crowd_lfo_phase: f32,
    crowd_clap_env: f32,
    crowd_clap_cooldown: f32,
    crowd_f1_bp: Biquad,
    crowd_f2_bp: Biquad,
    crowd_f3_bp: Biquad,
    crowd_clap_bp: Biquad,
    crowd_lp_l: Biquad,
    crowd_lp_r: Biquad,

    // Control block counter & master DC blocker
    control_counter: usize,
    dc_prev_in: [f32; 2],
    dc_prev_out: [f32; 2],
}

impl RaceAudioSynth {
    pub fn new(sample_rate: u32) -> Self {
        let sr = sample_rate.max(8_000) as f32;
        let mut synth = Self {
            sample_rate: sr,
            inv_sample_rate: 1.0 / sr,
            rng: XorShift32::new(0x5A17_911C),
            telemetry: AudioTelemetry::default(),
            rpm_smooth: 2100.0,
            throttle_smooth: 0.0,
            brake_smooth: 0.0,
            speed_smooth: 0.0,
            front_slip_smooth: 0.0,
            rear_slip_smooth: 0.0,
            slip_angle_smooth: 0.0,
            asphalt_smooth: 1.0,
            curb_smooth: 0.0,
            curb_left_smooth: 0.0,
            curb_right_smooth: 0.0,
            grass_smooth: 0.0,
            gravel_smooth: 0.0,
            mute_gain: 1.0,
            racing_gain: 0.55,
            half_phase: 0.0,
            idle_lope_phase: 0.0,
            limiter_phase: 0.0,
            gearbox_phase: 0.0,
            prev_gear: 1,
            prev_is_racing: false,
            upshift_cut_env: 0.0,
            upshift_pop_env: 0.0,
            downshift_blip_rpm: 0.0,
            overrun_env: 0.0,
            overrun_cooldown: 0.0,
            engine_body_lp: Biquad::default(),
            engine_intake_bp: Biquad::default(),
            shift_pop_bp: Biquad::default(),
            overrun_bp: Biquad::default(),
            tire_lfo1_phase: 0.0,
            tire_lfo2_phase: 0.0,
            tire_tonal_phase: 0.0,
            tire_mode1_bp: Biquad::default(),
            tire_mode2_bp: Biquad::default(),
            tire_mode3_bp: Biquad::default(),
            tire_scrub_bp: Biquad::default(),
            curb_phase: 0.0,
            curb_rear_phase: 0.18,
            curb_hit_env: 0.0,
            curb_rear_hit_env: 0.0,
            curb_thump_phase: 0.0,
            curb_low_lp: Biquad::default(),
            curb_body_bp: Biquad::default(),
            curb_slap_bp: Biquad::default(),
            grass_bp: Biquad::default(),
            gravel_bp: Biquad::default(),
            gravel_grain_env: 0.0,
            gravel_grain_phase: 0.0,
            gravel_grain_freq: 2200.0,
            wind_lp: Biquad::default(),
            wind_bp: Biquad::default(),
            impact_env: 0.0,
            impact_phase: 0.0,
            impact_strength: 0.0,
            impact_cooldown: 0.0,
            impact_lp: Biquad::default(),
            prop_impact_env: 0.0,
            prop_impact_phase: 0.0,
            prop_impact_strength: 0.0,
            prop_impact_broke: false,
            prop_impact_cooldown: 0.0,
            prop_impact_bp: Biquad::default(),
            chime_timer: 0.0,
            chime_duration: 0.0,
            chime_is_new_best: false,
            chime_phase: 0.0,
            crowd_prox_smooth: 0.0,
            finish_hype_smooth: 0.0,
            crowd_cheer_env: 0.0,
            crowd_cheer_timer: 0.0,
            crowd_cheer_is_best: false,
            crowd_lfo_phase: 0.0,
            crowd_clap_env: 0.0,
            crowd_clap_cooldown: 0.0,
            crowd_f1_bp: Biquad::default(),
            crowd_f2_bp: Biquad::default(),
            crowd_f3_bp: Biquad::default(),
            crowd_clap_bp: Biquad::default(),
            crowd_lp_l: Biquad::default(),
            crowd_lp_r: Biquad::default(),
            control_counter: 0,
            dc_prev_in: [0.0; 2],
            dc_prev_out: [0.0; 2],
        };
        synth.configure_static_filters();
        synth.update_dynamic_filters();
        synth
    }

    fn configure_static_filters(&mut self) {
        self.shift_pop_bp.set_bandpass(self.sample_rate, 260.0, 1.8);
        self.overrun_bp.set_bandpass(self.sample_rate, 340.0, 1.4);
        self.tire_scrub_bp
            .set_bandpass(self.sample_rate, 640.0, 1.4);
        self.curb_low_lp.set_lowpass(self.sample_rate, 340.0, 1.0);
        self.curb_slap_bp
            .set_bandpass(self.sample_rate, 2200.0, 1.1);
        self.grass_bp.set_bandpass(self.sample_rate, 420.0, 0.9);
        self.gravel_bp.set_bandpass(self.sample_rate, 2100.0, 1.1);
        self.wind_lp.set_lowpass(self.sample_rate, 260.0, 0.7);
        self.wind_bp.set_bandpass(self.sample_rate, 580.0, 0.9);
        self.impact_lp.set_lowpass(self.sample_rate, 340.0, 0.8);
        self.prop_impact_bp
            .set_bandpass(self.sample_rate, 980.0, 1.3);
        self.crowd_f1_bp.set_bandpass(self.sample_rate, 720.0, 2.2);
        self.crowd_f2_bp.set_bandpass(self.sample_rate, 1480.0, 2.6);
        self.crowd_f3_bp.set_bandpass(self.sample_rate, 2650.0, 2.4);
        self.crowd_clap_bp
            .set_bandpass(self.sample_rate, 2750.0, 1.4);
        self.crowd_lp_l.set_lowpass(self.sample_rate, 4200.0, 0.7);
        self.crowd_lp_r.set_lowpass(self.sample_rate, 4200.0, 0.7);
    }

    /// Updates target telemetry and detects sequential gearbox shift events.
    pub fn update_telemetry(&mut self, telemetry: AudioTelemetry) {
        if telemetry.is_racing && self.prev_is_racing {
            if telemetry.gear > self.prev_gear {
                self.upshift_cut_env = 1.0;
                self.upshift_pop_env = 1.0;
                let pop_hz = 190.0 + self.rng.next_unit() * 240.0;
                self.shift_pop_bp
                    .set_bandpass(self.sample_rate, pop_hz, 1.7);
            } else if telemetry.gear < self.prev_gear {
                self.downshift_blip_rpm = 1100.0;
            }
        }
        self.prev_gear = telemetry.gear.clamp(1, 6);
        self.prev_is_racing = telemetry.is_racing;
        self.telemetry = telemetry;
    }

    pub fn trigger_wall_impact(&mut self, speed_mps: f32) {
        if self.impact_cooldown > 0.0 || speed_mps <= 1.0 {
            return;
        }
        self.impact_cooldown = 0.12;
        self.impact_env = 1.0;
        self.impact_phase = 0.0;
        self.impact_strength = ((speed_mps - 1.0) / 14.0).clamp(0.18, 1.0);
    }

    pub fn trigger_prop_impact(&mut self, speed_mps: f32, broke: bool) {
        if self.prop_impact_cooldown > 0.0 || speed_mps <= 1.0 {
            return;
        }
        self.prop_impact_cooldown = 0.05;
        self.prop_impact_env = 1.0;
        self.prop_impact_phase = 0.0;
        self.prop_impact_broke = broke;
        self.prop_impact_strength = ((speed_mps - 1.0) / 24.0).clamp(0.22, 1.0);
    }

    pub fn trigger_lap_complete(&mut self, is_new_best: bool) {
        self.chime_is_new_best = is_new_best;
        self.chime_duration = if is_new_best { 0.30 } else { 0.14 };
        self.chime_timer = self.chime_duration;
        self.chime_phase = 0.0;
        self.crowd_cheer_is_best = is_new_best;
        self.crowd_cheer_timer = if is_new_best { 2.4 } else { 1.4 };
        self.crowd_cheer_env = 0.0;
    }

    /// Clears transient states and snaps smoothing back to grid idle on race restart.
    pub fn reset(&mut self) {
        let muted = self.telemetry.muted;
        self.telemetry = AudioTelemetry {
            muted,
            ..AudioTelemetry::default()
        };
        self.rpm_smooth = 2100.0;
        self.throttle_smooth = 0.0;
        self.brake_smooth = 0.0;
        self.speed_smooth = 0.0;
        self.front_slip_smooth = 0.0;
        self.rear_slip_smooth = 0.0;
        self.slip_angle_smooth = 0.0;
        self.asphalt_smooth = 1.0;
        self.curb_smooth = 0.0;
        self.curb_left_smooth = 0.0;
        self.curb_right_smooth = 0.0;
        self.grass_smooth = 0.0;
        self.gravel_smooth = 0.0;
        self.racing_gain = 0.55;

        self.prev_gear = 1;
        self.prev_is_racing = false;
        self.upshift_cut_env = 0.0;
        self.upshift_pop_env = 0.0;
        self.downshift_blip_rpm = 0.0;
        self.overrun_env = 0.0;
        self.overrun_cooldown = 0.0;
        self.gravel_grain_env = 0.0;
        self.impact_env = 0.0;
        self.impact_cooldown = 0.0;
        self.prop_impact_env = 0.0;
        self.prop_impact_cooldown = 0.0;
        self.prop_impact_broke = false;
        self.chime_timer = 0.0;
        self.crowd_prox_smooth = 0.0;
        self.finish_hype_smooth = 0.0;
        self.crowd_cheer_env = 0.0;
        self.crowd_cheer_timer = 0.0;
        self.crowd_cheer_is_best = false;
        self.crowd_lfo_phase = 0.0;
        self.crowd_clap_env = 0.0;
        self.crowd_clap_cooldown = 0.0;

        self.engine_body_lp.reset();
        self.engine_intake_bp.reset();
        self.shift_pop_bp.reset();
        self.overrun_bp.reset();
        self.tire_mode1_bp.reset();
        self.tire_mode2_bp.reset();
        self.tire_mode3_bp.reset();
        self.tire_scrub_bp.reset();
        self.curb_phase = 0.0;
        self.curb_rear_phase = 0.18;
        self.curb_hit_env = 0.0;
        self.curb_rear_hit_env = 0.0;
        self.curb_thump_phase = 0.0;
        self.curb_low_lp.reset();
        self.curb_body_bp.reset();
        self.curb_slap_bp.reset();
        self.grass_bp.reset();
        self.gravel_bp.reset();
        self.wind_lp.reset();
        self.wind_bp.reset();
        self.impact_lp.reset();
        self.crowd_f1_bp.reset();
        self.crowd_f2_bp.reset();
        self.crowd_f3_bp.reset();
        self.crowd_clap_bp.reset();
        self.crowd_lp_l.reset();
        self.crowd_lp_r.reset();
        self.dc_prev_in = [0.0; 2];
        self.dc_prev_out = [0.0; 2];

        self.update_dynamic_filters();
    }

    fn update_dynamic_filters(&mut self) {
        let eff_rpm_filter = (self.rpm_smooth + self.downshift_blip_rpm).clamp(1500.0, 9200.0);
        let rpm_norm = ((eff_rpm_filter - 1800.0) / 6800.0).clamp(0.0, 1.0);
        let blip_load = (self.downshift_blip_rpm / 1100.0).clamp(0.0, 1.0) * 0.68;
        let load = (0.22 + 0.78 * self.throttle_smooth).max(blip_load);

        let body_fc = 320.0 + 1350.0 * rpm_norm + 1750.0 * load;
        self.engine_body_lp
            .set_lowpass(self.sample_rate, body_fc, 0.85);

        let intake_fc = 680.0 + 1150.0 * rpm_norm;
        self.engine_intake_bp
            .set_bandpass(self.sample_rate, intake_fc, 1.9);

        let eff_slip = self.rear_slip_smooth.max(self.front_slip_smooth * 0.88);
        let front_dominates = self.front_slip_smooth * 0.88 > self.rear_slip_smooth;
        let front_bias = if front_dominates { 110.0 } else { 0.0 };
        let slip_pitch = (eff_slip - 0.42).clamp(0.0, 1.1);

        let flutter = 1.0
            + 0.028 * (TAU * self.tire_lfo1_phase).sin()
            + 0.017 * (TAU * self.tire_lfo2_phase).sin();

        let f1 = (790.0 + 360.0 * slip_pitch + front_bias) * flutter;
        let f2 = f1 * 1.84;
        let f3 = f1 * 2.88;

        self.tire_mode1_bp.set_bandpass(self.sample_rate, f1, 10.5);
        self.tire_mode2_bp.set_bandpass(self.sample_rate, f2, 11.5);
        self.tire_mode3_bp.set_bandpass(self.sample_rate, f3, 12.5);

        let curb_speed_norm = (self.speed_smooth / 160.0).clamp(0.0, 1.0);
        self.curb_body_bp
            .set_bandpass(self.sample_rate, 380.0 + 260.0 * curb_speed_norm, 3.2);

        let cheer_intensity = self.crowd_cheer_env.max(self.finish_hype_smooth * 0.85);
        self.crowd_f2_bp
            .set_bandpass(self.sample_rate, 1480.0 + 340.0 * cheer_intensity, 2.6);
    }

    /// Synthesizes one stereo `[left, right]` frame at `sample_rate`.
    #[expect(
        clippy::too_many_lines,
        clippy::cognitive_complexity,
        reason = "tech-debt: pre-existing oversized function; split in follow-up refactor"
    )]
    pub fn next_stereo_frame(&mut self) -> [f32; 2] {
        // Additive flat-6 engine orders (k = 6 is primary firing order).
        const ORDERS: [(f32, f32, f32); 10] = [
            (2.0, 0.26, 0.15),
            (3.0, 0.42, 0.28),
            (6.0, 0.85, 0.35),
            (9.0, 0.34, 0.40),
            (12.0, 0.46, 0.55),
            (15.0, 0.20, 0.60),
            (18.0, 0.34, 0.75),
            (24.0, 0.22, 0.90),
            (30.0, 0.14, 1.00),
            (36.0, 0.09, 1.05),
        ];

        let dt = self.inv_sample_rate;

        if self.control_counter == 0 {
            self.update_dynamic_filters();
        }
        self.control_counter = (self.control_counter + 1) % CONTROL_BLOCK_FRAMES;

        // Per-sample 1-pole exponential smoothing.
        let fast_alpha = 1.0 - (-dt * 45.0).exp();
        let med_alpha = 1.0 - (-dt * 28.0).exp();
        let mute_alpha = 1.0 - (-dt * 120.0).exp(); // ~25ms ramp to zero click

        self.rpm_smooth += (self.telemetry.rpm - self.rpm_smooth) * fast_alpha;
        self.throttle_smooth += (self.telemetry.throttle - self.throttle_smooth) * fast_alpha;
        self.brake_smooth += (self.telemetry.brake - self.brake_smooth) * fast_alpha;
        self.speed_smooth += (self.telemetry.speed_kmh - self.speed_smooth) * med_alpha;
        self.front_slip_smooth += (self.telemetry.front_slip - self.front_slip_smooth) * fast_alpha;
        self.rear_slip_smooth += (self.telemetry.rear_slip - self.rear_slip_smooth) * fast_alpha;
        self.slip_angle_smooth +=
            (self.telemetry.rear_slip_angle - self.slip_angle_smooth) * med_alpha;
        self.asphalt_smooth += (self.telemetry.asphalt_ratio - self.asphalt_smooth) * med_alpha;
        self.curb_smooth += (self.telemetry.curb_ratio - self.curb_smooth) * fast_alpha;
        self.curb_left_smooth +=
            (self.telemetry.curb_left_ratio - self.curb_left_smooth) * fast_alpha;
        self.curb_right_smooth +=
            (self.telemetry.curb_right_ratio - self.curb_right_smooth) * fast_alpha;
        self.grass_smooth += (self.telemetry.grass_ratio - self.grass_smooth) * med_alpha;
        self.gravel_smooth += (self.telemetry.gravel_ratio - self.gravel_smooth) * med_alpha;
        let crowd_alpha = 1.0 - (-dt * 3.0).exp();
        self.crowd_prox_smooth +=
            (self.telemetry.crowd_proximity - self.crowd_prox_smooth) * crowd_alpha;
        let hype_alpha = 1.0 - (-dt * 5.5).exp();
        self.finish_hype_smooth +=
            (self.telemetry.finish_hype - self.finish_hype_smooth) * hype_alpha;
        if self.crowd_cheer_timer > 0.0 {
            let dur = if self.crowd_cheer_is_best { 2.4 } else { 1.4 };
            let hold = if self.crowd_cheer_is_best { 0.85 } else { 0.45 };
            let elapsed = dur - self.crowd_cheer_timer;
            let attack = (elapsed / 0.06).clamp(0.0, 1.0);
            let decay = if elapsed <= hold {
                1.0
            } else {
                let rem = ((dur - elapsed) / (dur - hold)).clamp(0.0, 1.0);
                rem * rem
            };
            self.crowd_cheer_env = attack * decay;
            self.crowd_cheer_timer = (self.crowd_cheer_timer - dt).max(0.0);
        } else {
            self.crowd_cheer_env = 0.0;
        }
        self.crowd_clap_env *= (-dt / 0.012).exp();
        self.crowd_clap_cooldown = (self.crowd_clap_cooldown - dt).max(0.0);

        let target_mute = if self.telemetry.muted { 0.0 } else { 1.0 };
        self.mute_gain += (target_mute - self.mute_gain) * mute_alpha;
        let target_racing = if self.telemetry.is_racing { 1.0 } else { 0.55 };
        self.racing_gain += (target_racing - self.racing_gain) * med_alpha;

        // Decay envelopes.
        self.upshift_cut_env *= (-dt / 0.045).exp();
        self.upshift_pop_env *= (-dt / 0.065).exp();
        self.downshift_blip_rpm *= (-dt / 0.135).exp();
        self.overrun_env *= (-dt / 0.028).exp();
        self.overrun_cooldown = (self.overrun_cooldown - dt).max(0.0);
        self.gravel_grain_env *= (-dt / 0.014).exp();
        let curb_hit_decay = (-dt / 0.0055).exp();
        self.curb_hit_env *= curb_hit_decay;
        self.curb_rear_hit_env *= curb_hit_decay;
        self.impact_env *= (-dt / 0.18).exp();
        self.impact_cooldown = (self.impact_cooldown - dt).max(0.0);
        self.prop_impact_env *= (-dt / 0.075).exp();
        self.prop_impact_cooldown = (self.prop_impact_cooldown - dt).max(0.0);

        let noise_a = self.rng.next_bipolar();
        let noise_b = self.rng.next_bipolar();

        // ---------------------------------------------------------------------
        // 1. Porsche 911 GT3 Cup Flat-6 Engine + Gearbox Whine
        // ---------------------------------------------------------------------
        let wheelspin_flare =
            (self.rear_slip_smooth - 0.65).clamp(0.0, 1.0) * self.throttle_smooth * 500.0;
        self.idle_lope_phase = (self.idle_lope_phase + 9.0 * dt).fract();
        let lope_weight = 1.0 - ((self.rpm_smooth - 2100.0) / 700.0).clamp(0.0, 1.0);
        let idle_lope = lope_weight * 35.0 * (TAU * self.idle_lope_phase).sin();

        let effective_rpm =
            (self.rpm_smooth + wheelspin_flare + self.downshift_blip_rpm + idle_lope)
                .clamp(1500.0, 9200.0);
        let rpm_norm = ((effective_rpm - 1800.0) / 6800.0).clamp(0.0, 1.0);
        let blip_load = (self.downshift_blip_rpm / 1100.0).clamp(0.0, 1.0) * 0.68;
        let load = (0.22 + 0.78 * self.throttle_smooth).max(blip_load);

        let f_half = effective_rpm / 120.0;
        self.half_phase = (self.half_phase + f_half * dt).fract();

        let max_freq = self.sample_rate * 0.33;
        let mut engine_raw = 0.0f32;
        for (order, base_amp, load_scale) in ORDERS {
            let harmonic_freq = order * f_half;
            if harmonic_freq >= max_freq {
                continue;
            }
            let nyquist_taper = ((max_freq - harmonic_freq) / (max_freq * 0.25)).clamp(0.0, 1.0);
            let upper_boost = if order >= 12.0 {
                0.35 + 0.65 * rpm_norm
            } else {
                1.0
            };
            let amp = base_amp * (0.45 + load_scale * load) * upper_boost * nyquist_taper;
            engine_raw += amp * (TAU * order * self.half_phase).sin();
        }

        // Subtle combustion air-pulse texture modulated at primary firing order.
        let firing_mod = 0.5 + 0.5 * (TAU * 6.0 * self.half_phase).sin();
        engine_raw += noise_a * (0.08 + 0.12 * load) * firing_mod;

        // Asymmetric waveshaping & exhaust/intake filtering.
        let asym = engine_raw + 0.14 * engine_raw * engine_raw;
        let drive = 1.2 + 1.6 * load;
        let shaped_engine = (drive * asym).tanh();

        let body_out = self.engine_body_lp.process(shaped_engine);
        let intake_out =
            self.engine_intake_bp.process(shaped_engine) * (0.35 + 0.85 * load * rpm_norm);

        // Rev limiter ignition cut above 8450 RPM when on throttle.
        self.limiter_phase = (self.limiter_phase + 18.0 * dt).fract();
        let limiter_gain = if effective_rpm > 8450.0 && self.throttle_smooth > 0.5 {
            if self.limiter_phase < 0.45 { 0.15 } else { 1.0 }
        } else {
            1.0
        };

        let upshift_gain = 1.0 - 0.82 * self.upshift_cut_env;
        let shift_pop = self.shift_pop_bp.process(noise_a) * self.upshift_pop_env * 1.4;

        // Off-throttle overrun crackle/burble.
        if self.telemetry.is_racing
            && self.throttle_smooth < 0.08
            && effective_rpm > 3800.0
            && self.overrun_cooldown <= 0.0
            && self.rng.next_unit() < 0.0022
        {
            self.overrun_env = 0.55 + 0.45 * self.rng.next_unit();
            self.overrun_cooldown = 0.04 + 0.08 * self.rng.next_unit();
            let crackle_hz = 200.0 + self.rng.next_unit() * 450.0;
            self.overrun_bp
                .set_bandpass(self.sample_rate, crackle_hz, 1.5);
        }
        let overrun_out = self.overrun_bp.process(noise_b) * self.overrun_env * 0.9;

        // Straight-cut sequential gearbox whine.
        let whine_hz = (450.0 + self.speed_smooth * 7.5).clamp(450.0, 2200.0);
        self.gearbox_phase = (self.gearbox_phase + whine_hz * dt).fract();
        let whine_level = (self.speed_smooth / 180.0).clamp(0.0, 1.0)
            * (0.35 + 0.65 * (self.throttle_smooth.max(self.brake_smooth * 0.6)));
        let gearbox_whine = ((TAU * self.gearbox_phase).sin()
            + 0.25 * (TAU * 2.0 * self.gearbox_phase).sin())
            * 0.045
            * whine_level;

        let engine_total = ((body_out * 0.48 + intake_out * 0.36) * limiter_gain * upshift_gain
            + shift_pop
            + overrun_out
            + gearbox_whine)
            * self.racing_gain;

        // ---------------------------------------------------------------------
        // 2. Screaming Tires (Resonant multi-bandpass + stick-slip tonal core)
        // ---------------------------------------------------------------------
        self.tire_lfo1_phase = (self.tire_lfo1_phase + 13.7 * dt).fract();
        self.tire_lfo2_phase = (self.tire_lfo2_phase + 21.3 * dt).fract();

        let tire_speed_gate = ((self.speed_smooth - 8.0) / 28.0).clamp(0.0, 1.0);
        let asphalt_or_curb = (self.asphalt_smooth + self.curb_smooth * 0.7).clamp(0.0, 1.0);
        let eff_slip = self.rear_slip_smooth.max(self.front_slip_smooth * 0.88);
        let slip_intensity = ((eff_slip - 0.42) / 0.88).clamp(0.0, 1.4);
        let tire_level = tire_speed_gate * asphalt_or_curb * slip_intensity;

        let m1 = self.tire_mode1_bp.process(noise_a);
        let m2 = self.tire_mode2_bp.process(noise_a);
        let m3 = self.tire_mode3_bp.process(noise_a);
        let scrub_bed = self.tire_scrub_bp.process(noise_b);

        let rear_oversteer_weight = (self.rear_slip_smooth - 0.5).clamp(0.0, 1.2);
        let scream_top_weight = ((eff_slip - 0.85) / 0.6).clamp(0.0, 1.0);

        let slip_excess = (eff_slip - 0.77).clamp(0.0, 1.0);
        let tonal_hz = (790.0 + 360.0 * (eff_slip - 0.42).clamp(0.0, 1.1))
            * (1.0 + 0.025 * (TAU * self.tire_lfo1_phase).sin() + 0.015 * noise_b);
        self.tire_tonal_phase = (self.tire_tonal_phase + tonal_hz * dt).fract();
        let tonal_core = (TAU * self.tire_tonal_phase).sin() * slip_excess * 0.16;

        let tire_raw = (m1 * 1.45
            + m2 * (0.75 + 0.75 * rear_oversteer_weight)
            + m3 * (0.95 * scream_top_weight)
            + scrub_bed * 0.45
            + tonal_core)
            * tire_level;
        let tire_mono = (tire_raw * 1.3).tanh() * 0.52;
        let tire_pan = (self.slip_angle_smooth * 0.6).clamp(-0.35, 0.35);
        let tire_left = tire_mono * (1.0 - tire_pan * 0.5);
        let tire_right = tire_mono * (1.0 + tire_pan * 0.5);

        // ---------------------------------------------------------------------
        // 3. Surface Audio (Curb Rumble, Grass, Gravel) & Aero Wind
        // ---------------------------------------------------------------------
        let speed_mps = self.speed_smooth / 3.6;
        let surface_speed = (self.speed_smooth / 80.0).clamp(0.0, 1.2);

        // Curb serrated rumble strips ("tarka").
        let curb_speed_gate = ((self.speed_smooth - 4.0) / 18.0).clamp(0.0, 1.0);
        let curb_hz = (speed_mps / 0.85).clamp(10.0, 56.0);

        self.curb_phase += curb_hz * dt;
        if self.curb_phase >= 1.0 {
            self.curb_phase = self.curb_phase.fract();
            self.curb_hit_env = 1.0;
            self.curb_thump_phase = 0.0;
        }
        self.curb_rear_phase += curb_hz * dt;
        if self.curb_rear_phase >= 1.0 {
            self.curb_rear_phase = self.curb_rear_phase.fract();
            self.curb_rear_hit_env = 1.0;
        }

        let eff_curb = self
            .curb_smooth
            .max(f32::midpoint(self.curb_left_smooth, self.curb_right_smooth));
        let curb_presence = (eff_curb * 3.0).min(1.0).powf(0.45);
        let dual_axle_weight = ((eff_curb - 0.25) / 0.35).clamp(0.0, 1.0) * 0.35;
        let hit_env = (self.curb_hit_env + self.curb_rear_hit_env * dual_axle_weight).min(1.35);

        let thump_hz = 90.0 + 150.0 * hit_env;
        self.curb_thump_phase = (self.curb_thump_phase + thump_hz * dt).fract();
        let thump_sig = (TAU * self.curb_thump_phase).sin() * hit_env;
        let pulse_punch = if self.curb_phase < 0.22 { hit_env } else { 0.0 };
        let curb_low = self
            .curb_low_lp
            .process(thump_sig * 1.2 + pulse_punch * 0.45);

        let knock_exc = (thump_sig + 0.55 * noise_a) * hit_env;
        let curb_body = self.curb_body_bp.process(knock_exc);

        let slap_exc = noise_b * hit_env;
        let curb_slap = self.curb_slap_bp.process(slap_exc) * 2.2;

        let curb_punch = ((curb_low * 1.45 + curb_body * 1.65) * 1.05).tanh() * 0.92;
        let curb_mono =
            ((curb_punch + curb_slap) * curb_presence * curb_speed_gate).clamp(-1.15, 1.15);
        let curb_pan = ((self.curb_right_smooth - self.curb_left_smooth) * 0.65).clamp(-0.65, 0.65);
        let curb_left = curb_mono * (1.0 - curb_pan * 0.55);
        let curb_right = curb_mono * (1.0 + curb_pan * 0.55);

        // Grass muffled scrub.
        let grass_out = self.grass_bp.process(noise_b) * self.grass_smooth * surface_speed * 0.45;

        // Gravel crunch + stone-pelting grains.
        if self.gravel_smooth > 0.05
            && self.speed_smooth > 6.0
            && self.rng.next_unit() < 0.008 * self.gravel_smooth * surface_speed
        {
            self.gravel_grain_env = 0.5 + 0.5 * self.rng.next_unit();
            self.gravel_grain_freq = 1200.0 + self.rng.next_unit() * 2400.0;
        }
        self.gravel_grain_phase = (self.gravel_grain_phase + self.gravel_grain_freq * dt).fract();
        let gravel_grain = (TAU * self.gravel_grain_phase).sin() * self.gravel_grain_env * 0.25;
        let gravel_out = (self.gravel_bp.process(noise_a) * 0.65 + gravel_grain)
            * self.gravel_smooth
            * surface_speed
            * 0.55;

        // Aero wind (decorrelated L/R).
        let wind_energy = (self.speed_smooth / 240.0).clamp(0.0, 1.1).powi(2);
        let wind_base = self.wind_lp.process(noise_a) * 0.18 * wind_energy;
        let wind_whistle = self.wind_bp.process(noise_b) * 0.09 * wind_energy;
        let wind_left = wind_base + wind_whistle;
        let wind_right = wind_base - wind_whistle * 0.7;

        // ---------------------------------------------------------------------
        // 4. Barrier Impact & Lap Chimes
        // ---------------------------------------------------------------------
        let impact_freq = 32.0 + 43.0 * self.impact_env;
        self.impact_phase = (self.impact_phase + impact_freq * dt).fract();
        let impact_thud = (TAU * self.impact_phase).sin() * 0.75;
        let impact_crunch = self.impact_lp.process(noise_a) * 0.9;
        let impact_out =
            (impact_thud + impact_crunch) * self.impact_env * self.impact_strength * 0.75;

        let prop_freq = 140.0 + 180.0 * self.prop_impact_env;
        self.prop_impact_phase = (self.prop_impact_phase + prop_freq * dt).fract();
        let prop_thwack = (TAU * self.prop_impact_phase).sin() * 0.55;
        let crackle_gain = if self.prop_impact_broke { 1.15 } else { 0.45 };
        let prop_crackle = self.prop_impact_bp.process(noise_b) * crackle_gain;
        let prop_out =
            (prop_thwack + prop_crackle) * self.prop_impact_env * self.prop_impact_strength * 0.55;

        let chime_out = if self.chime_timer > 0.0 {
            let elapsed = self.chime_duration - self.chime_timer;
            let (freq, local_t, seg_len) = if self.chime_is_new_best {
                if elapsed < 0.11 {
                    (880.0, elapsed, 0.11)
                } else {
                    (1320.0, elapsed - 0.11, 0.19)
                }
            } else {
                (880.0, elapsed, self.chime_duration)
            };
            self.chime_phase = (self.chime_phase + freq * dt).fract();
            self.chime_timer = (self.chime_timer - dt).max(0.0);

            let attack = (local_t / 0.006).clamp(0.0, 1.0);
            let decay = (1.0 - (local_t / seg_len).clamp(0.0, 1.0)).powf(1.4);
            let tone = (TAU * self.chime_phase).sin() + 0.18 * (TAU * 2.0 * self.chime_phase).sin();
            tone * attack * decay * 0.22
        } else {
            0.0
        };

        // ---------------------------------------------------------------------
        // 5. Grandstand Crowd Ambience, Vocal Cheer & Applause
        // ---------------------------------------------------------------------
        self.crowd_lfo_phase = (self.crowd_lfo_phase + 0.65 * dt).fract();
        let crowd_mod = 0.85 + 0.15 * (TAU * self.crowd_lfo_phase).sin();
        let pass_level =
            self.crowd_prox_smooth * (0.28 + 0.72 * (self.speed_smooth / 150.0).clamp(0.0, 1.0));
        let cheer_gain = if self.crowd_cheer_is_best { 0.54 } else { 0.34 };
        let cheer_intensity = self.crowd_cheer_env.max(self.finish_hype_smooth * 0.85);
        let crowd_gain = (pass_level * 0.26
            + self.finish_hype_smooth * 0.56
            + self.crowd_cheer_env * cheer_gain)
            .clamp(0.0, 0.66);
        let crowd_level = (pass_level * 0.5 + cheer_intensity).clamp(0.0, 1.0);

        if crowd_level > 0.25
            && self.crowd_clap_cooldown <= 0.0
            && self.rng.next_unit() < (0.008 + 0.024 * cheer_intensity)
        {
            self.crowd_clap_env = 0.6 + 0.4 * self.rng.next_unit();
            self.crowd_clap_cooldown = 0.008 + 0.017 * self.rng.next_unit();
        }

        let f1 = self.crowd_f1_bp.process(noise_a * 0.7 + noise_b * 0.3);
        let f2 = self.crowd_f2_bp.process(noise_b * 0.7 + noise_a * 0.3);
        let f3 = self.crowd_f3_bp.process(noise_a * 0.5 - noise_b * 0.5);
        let claps = self.crowd_clap_bp.process(noise_b)
            * self.crowd_clap_env
            * (0.45 + 0.95 * cheer_intensity);
        let crowd_raw_l = (f1 * 1.15 + f2 * 1.35 + f3 * 0.95 + claps * 0.85) * crowd_mod;
        let crowd_raw_r = (f1 * 1.15 + f2 * 1.15 - f3 * 0.95 + claps * 0.70) * crowd_mod;
        let crowd_left = self.crowd_lp_l.process((crowd_raw_l * 2.6).tanh()) * crowd_gain;
        let crowd_right = self.crowd_lp_r.process((crowd_raw_r * 2.6).tanh()) * crowd_gain;

        // ---------------------------------------------------------------------
        // 6. Stereo Mix, DC Blocker & Soft Limiter
        // ---------------------------------------------------------------------
        let engine_curb_duck = 1.0 - 0.22 * curb_presence * curb_speed_gate;
        let engine_cheer_duck = 1.0 - 0.18 * cheer_intensity;
        let mono_center = engine_total * engine_curb_duck * engine_cheer_duck
            + grass_out
            + gravel_out
            + impact_out
            + prop_out
            + chime_out;
        let raw_pair = [
            mono_center + tire_left + curb_left + wind_left + crowd_left,
            mono_center + tire_right + curb_right + wind_right + crowd_right,
        ];

        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            let x = raw_pair[ch];
            let dc_y = x - self.dc_prev_in[ch] + 0.9974 * self.dc_prev_out[ch];
            self.dc_prev_in[ch] = x;
            self.dc_prev_out[ch] = if dc_y.abs() < 1e-18 { 0.0 } else { dc_y };

            let scaled = dc_y * self.mute_gain * 0.72;
            let limited = scaled.tanh().clamp(-0.95, 0.95);
            out[ch] = if limited.is_finite() { limited } else { 0.0 };
        }
        out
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
    seen_reset_seq: u32,
}

impl RaceAudioDecoder {
    fn new(shared: Arc<SharedAudioState>) -> Self {
        let seen_wall_seq = shared.wall_impact_seq.load(Ordering::Acquire);
        let seen_prop_seq = shared.prop_impact_seq.load(Ordering::Acquire);
        let seen_lap_seq = shared.lap_seq.load(Ordering::Acquire);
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
            let speed = f32::from_bits(self.shared.wall_impact_speed.load(Ordering::Relaxed));
            self.synth.trigger_wall_impact(speed);
        }

        let prop_seq = self.shared.prop_impact_seq.load(Ordering::Acquire);
        if prop_seq != self.seen_prop_seq {
            self.seen_prop_seq = prop_seq;
            let speed = f32::from_bits(self.shared.prop_impact_speed.load(Ordering::Relaxed));
            let broke = self.shared.prop_impact_broke.load(Ordering::Relaxed);
            self.synth.trigger_prop_impact(speed, broke);
        }

        let lap_seq = self.shared.lap_seq.load(Ordering::Acquire);
        if lap_seq != self.seen_lap_seq {
            self.seen_lap_seq = lap_seq;
            let is_new_best = self.shared.lap_is_new_best.load(Ordering::Relaxed);
            self.synth.trigger_lap_complete(is_new_best);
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

/// Registers the procedural audio source and live sync/mute systems.
/// Must be called after `DefaultPlugins` has been added to `app`.
pub fn add_audio_systems(app: &mut App) {
    let control = AudioControl::default();
    app.add_audio_source::<RaceAudioAsset>()
        .insert_resource(control)
        .add_systems(Startup, setup_audio_system)
        .add_systems(Update, (handle_mute_toggle, sync_audio_system));
}

fn setup_audio_system(
    mut commands: Commands,
    mut assets: ResMut<Assets<RaceAudioAsset>>,
    audio: Res<AudioControl>,
) {
    let handle = assets.add(RaceAudioAsset {
        shared: Arc::clone(&audio.shared),
    });
    commands.spawn((AudioPlayer(handle), PlaybackSettings::ONCE));
}

fn handle_mute_toggle(
    keys: Res<ButtonInput<KeyCode>>,
    mut muted: ResMut<AudioMuted>,
    audio: Res<AudioControl>,
) {
    if keys.just_pressed(KeyCode::KeyM) {
        muted.0 = !muted.0;
        audio.set_muted(muted.0);
    }
}

fn sync_audio_system(
    session: Res<SimSessionResource>,
    muted: Res<AudioMuted>,
    audio: Res<AudioControl>,
) {
    audio.push_telemetry(AudioTelemetry::from_session(&session.0, muted.0));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(samples: &[f32]) -> f32 {
        if samples.is_empty() {
            return 0.0;
        }
        let sum_sq: f32 = samples.iter().map(|&s| s * s).sum();
        (sum_sq / samples.len() as f32).sqrt()
    }

    fn zero_crossing_rate(samples: &[f32]) -> f32 {
        if samples.len() < 2 {
            return 0.0;
        }
        let crossings = samples
            .windows(2)
            .filter(|w| (w[0] >= 0.0 && w[1] < 0.0) || (w[0] < 0.0 && w[1] >= 0.0))
            .count();
        crossings as f32 / samples.len() as f32
    }

    fn high_freq_diff_rms(samples: &[f32]) -> f32 {
        if samples.len() < 2 {
            return 0.0;
        }
        let sum_sq: f32 = samples
            .windows(2)
            .map(|w| {
                let d = w[1] - w[0];
                d * d
            })
            .sum();
        (sum_sq / (samples.len() - 1) as f32).sqrt()
    }

    fn render_stereo(synth: &mut RaceAudioSynth, frames: usize) -> (Vec<f32>, Vec<f32>) {
        let mut left = Vec::with_capacity(frames);
        let mut right = Vec::with_capacity(frames);
        for _ in 0..frames {
            let [l, r] = synth.next_stereo_frame();
            assert!(l.is_finite() && r.is_finite(), "Non-finite audio sample");
            assert!(
                l.abs() <= 1.0 && r.abs() <= 1.0,
                "Out-of-bounds sample: l={l}, r={r}"
            );
            left.push(l);
            right.push(r);
        }
        (left, right)
    }

    fn render_mono(synth: &mut RaceAudioSynth, frames: usize) -> Vec<f32> {
        let (left, right) = render_stereo(synth, frames);
        left.into_iter()
            .zip(right)
            .map(|(l, r)| f32::midpoint(l, r))
            .collect()
    }

    #[test]
    fn synth_is_finite_and_bounded_across_all_driving_states() {
        let mut synth = RaceAudioSynth::new(SAMPLE_RATE);

        let scenarios = [
            AudioTelemetry::default(),
            AudioTelemetry {
                rpm: 8550.0,
                throttle: 1.0,
                speed_kmh: 210.0,
                gear: 5,
                is_racing: true,
                ..AudioTelemetry::default()
            },
            AudioTelemetry {
                rpm: 6200.0,
                throttle: 1.0,
                speed_kmh: 115.0,
                gear: 3,
                front_slip: 0.9,
                rear_slip: 1.8,
                rear_slip_angle: 0.45,
                asphalt_ratio: 0.5,
                curb_ratio: 0.25,
                grass_ratio: 0.25,
                gravel_ratio: 0.0,
                is_racing: true,
                muted: false,
                ..AudioTelemetry::default()
            },
            AudioTelemetry {
                rpm: 5400.0,
                throttle: 0.0,
                brake: 1.0,
                speed_kmh: 95.0,
                gear: 2,
                asphalt_ratio: 0.0,
                gravel_ratio: 1.0,
                is_racing: true,
                ..AudioTelemetry::default()
            },
        ];

        for (idx, t) in scenarios.into_iter().enumerate() {
            synth.update_telemetry(t);
            if idx == 1 {
                synth.trigger_wall_impact(12.0);
                synth.trigger_lap_complete(true);
            }
            let buf = render_mono(&mut synth, 4410);
            let peak = buf.iter().map(|x| x.abs()).fold(0.0f32, f32::max);
            assert!(peak <= 0.9501, "Peak exceeded soft limiter: {peak}");
        }
    }

    #[test]
    fn engine_revving_increases_rms_and_pitch_with_rpm_and_throttle() {
        let mut synth = RaceAudioSynth::new(SAMPLE_RATE);

        synth.update_telemetry(AudioTelemetry {
            rpm: 2100.0,
            throttle: 0.0,
            is_racing: true,
            ..AudioTelemetry::default()
        });
        let _ = render_mono(&mut synth, 4410);
        let idle_buf = render_mono(&mut synth, 8820);

        synth.update_telemetry(AudioTelemetry {
            rpm: 8000.0,
            throttle: 0.0,
            speed_kmh: 140.0,
            gear: 4,
            is_racing: true,
            ..AudioTelemetry::default()
        });
        let _ = render_mono(&mut synth, 4410);
        let coast_high_buf = render_mono(&mut synth, 8820);

        synth.update_telemetry(AudioTelemetry {
            rpm: 8000.0,
            throttle: 1.0,
            speed_kmh: 140.0,
            gear: 4,
            is_racing: true,
            ..AudioTelemetry::default()
        });
        let _ = render_mono(&mut synth, 4410);
        let full_high_buf = render_mono(&mut synth, 8820);

        let idle_rms = rms(&idle_buf);
        let coast_rms = rms(&coast_high_buf);
        let full_rms = rms(&full_high_buf);
        let idle_zcr = zero_crossing_rate(&idle_buf);
        let full_zcr = zero_crossing_rate(&full_high_buf);

        assert!(
            full_rms > idle_rms * 1.4,
            "8000 RPM full throttle should be louder than 2100 RPM idle ({full_rms} vs {idle_rms})"
        );
        assert!(
            full_rms > coast_rms * 1.15,
            "Full throttle should be louder than coasting at 8000 RPM ({full_rms} vs {coast_rms})"
        );
        assert!(
            full_zcr > idle_zcr * 1.8,
            "8000 RPM pitch/ZCR should be higher than idle ({full_zcr} vs {idle_zcr})"
        );
    }

    #[test]
    fn tire_scream_activates_on_asphalt_slip_and_drops_on_offtrack_surfaces() {
        let mut synth = RaceAudioSynth::new(SAMPLE_RATE);

        let base = AudioTelemetry {
            rpm: 5200.0,
            throttle: 0.6,
            speed_kmh: 110.0,
            gear: 3,
            front_slip: 0.1,
            rear_slip: 0.1,
            asphalt_ratio: 1.0,
            is_racing: true,
            ..AudioTelemetry::default()
        };
        synth.update_telemetry(base);
        let _ = render_mono(&mut synth, 4410);
        let grip_buf = render_mono(&mut synth, 8820);

        let sliding = AudioTelemetry {
            front_slip: 0.4,
            rear_slip: 1.4,
            rear_slip_angle: 0.35,
            ..base
        };
        synth.update_telemetry(sliding);
        let _ = render_mono(&mut synth, 4410);
        let slide_buf = render_mono(&mut synth, 8820);

        let grass = AudioTelemetry {
            asphalt_ratio: 0.0,
            grass_ratio: 1.0,
            ..sliding
        };
        synth.update_telemetry(grass);
        let _ = render_mono(&mut synth, 4410);
        let grass_buf = render_mono(&mut synth, 8820);

        let gravel = AudioTelemetry {
            asphalt_ratio: 0.0,
            gravel_ratio: 1.0,
            ..sliding
        };
        synth.update_telemetry(gravel);
        let _ = render_mono(&mut synth, 4410);
        let gravel_buf = render_mono(&mut synth, 8820);

        let grip_hf = high_freq_diff_rms(&grip_buf);
        let slide_hf = high_freq_diff_rms(&slide_buf);
        let grass_hf = high_freq_diff_rms(&grass_buf);
        let gravel_hf = high_freq_diff_rms(&gravel_buf);

        assert!(
            slide_hf > grip_hf * 1.8,
            "Asphalt tire slide should produce strong HF screech ({slide_hf} vs {grip_hf})"
        );
        assert!(
            slide_hf > grass_hf * 1.4,
            "Grass should drop asphalt tire screech ({slide_hf} vs {grass_hf})"
        );
        assert!(
            gravel_hf > grass_hf * 1.15,
            "Gravel should produce stronger HF crunch than grass ({gravel_hf} vs {grass_hf})"
        );
    }

    #[test]
    fn mute_decays_smoothly_to_silence() {
        let mut synth = RaceAudioSynth::new(SAMPLE_RATE);
        synth.update_telemetry(AudioTelemetry {
            rpm: 7500.0,
            throttle: 1.0,
            speed_kmh: 160.0,
            gear: 4,
            is_racing: true,
            muted: false,
            ..AudioTelemetry::default()
        });
        let _ = render_mono(&mut synth, 4410);

        synth.update_telemetry(AudioTelemetry {
            rpm: 7500.0,
            throttle: 1.0,
            speed_kmh: 160.0,
            gear: 4,
            is_racing: true,
            muted: true,
            ..AudioTelemetry::default()
        });
        let _ = render_mono(&mut synth, 4410); // 100ms ramp
        let tail = render_mono(&mut synth, 2205);
        let tail_rms = rms(&tail);
        assert!(
            tail_rms < 1e-4,
            "Muted tail RMS should decay below 1e-4 within 100ms, got {tail_rms}"
        );
    }

    #[test]
    fn transient_events_produce_measurable_bursts_and_settle() {
        let mut synth = RaceAudioSynth::new(SAMPLE_RATE);
        let idle = AudioTelemetry {
            rpm: 2100.0,
            throttle: 0.0,
            speed_kmh: 0.0,
            gear: 1,
            is_racing: true,
            ..AudioTelemetry::default()
        };
        synth.update_telemetry(idle);
        let _ = render_mono(&mut synth, 8820);
        let base_buf = render_mono(&mut synth, 4410);
        let base_rms = rms(&base_buf);
        let base_hf = high_freq_diff_rms(&base_buf);
        let base_zcr = zero_crossing_rate(&base_buf);

        // 1. Upshift ignition-cut dip + exhaust shift pop
        synth.update_telemetry(AudioTelemetry { gear: 2, ..idle });
        let upshift_buf = render_mono(&mut synth, 2205);
        let upshift_rms = rms(&upshift_buf);
        let upshift_hf = high_freq_diff_rms(&upshift_buf);
        assert!(
            upshift_rms < base_rms * 0.92 && upshift_hf > base_hf * 1.25,
            "Upshift should trigger ignition cut dip and exhaust pop (rms {upshift_rms} vs {base_rms}, hf {upshift_hf} vs {base_hf})"
        );
        let _ = render_mono(&mut synth, 13230);

        // 2. Downshift blip
        synth.update_telemetry(AudioTelemetry { gear: 1, ..idle });
        let downshift_buf = render_mono(&mut synth, 2205);
        let downshift_rms = rms(&downshift_buf);
        let downshift_zcr = zero_crossing_rate(&downshift_buf);
        assert!(
            downshift_rms > base_rms * 1.1 && downshift_zcr > base_zcr * 1.15,
            "Downshift should trigger rev-match blip (rms {downshift_rms} vs {base_rms}, zcr {downshift_zcr} vs {base_zcr})"
        );
        let _ = render_mono(&mut synth, 22050);

        // 3. Wall impact
        synth.trigger_wall_impact(10.0);
        let impact_rms = rms(&render_mono(&mut synth, 4410));
        assert!(
            impact_rms > base_rms * 1.2,
            "Wall impact should produce clear thud ({impact_rms} vs {base_rms})"
        );
        let _ = render_mono(&mut synth, 44100);

        // 3b. Prop impact (foam/plastic thwack + break crackle)
        synth.trigger_prop_impact(22.0, true);
        let prop_buf = render_mono(&mut synth, 4410);
        let prop_rms = rms(&prop_buf);
        assert!(
            prop_buf.iter().all(|s| s.is_finite()) && prop_rms > base_rms * 1.05,
            "Prop impact should produce finite audible thwack ({prop_rms} vs {base_rms})"
        );
        let _ = render_mono(&mut synth, 22050);

        // 4. Lap chime
        synth.trigger_lap_complete(true);
        let chime_buf = render_mono(&mut synth, 6615);
        let chime_rms = rms(&chime_buf);
        let chime_hf = high_freq_diff_rms(&chime_buf);
        assert!(
            chime_rms > base_rms * 1.1 && chime_hf > base_hf * 1.5,
            "New best lap chime should produce clear tone (rms {chime_rms} vs {base_rms}, hf {chime_hf} vs {base_hf})"
        );
        let _ = render_mono(&mut synth, 120_000);
        let settled_rms = rms(&render_mono(&mut synth, 4410));
        assert!(
            (settled_rms - base_rms).abs() < base_rms * 0.35,
            "Audio should settle back after transients ({settled_rms} vs {base_rms})"
        );
    }

    #[test]
    fn curb_rumble_is_clearly_audible_and_scales_with_speed() {
        let mut synth = RaceAudioSynth::new(SAMPLE_RATE);

        let clean_asphalt = AudioTelemetry {
            rpm: 4800.0,
            throttle: 0.4,
            speed_kmh: 100.0,
            gear: 3,
            asphalt_ratio: 1.0,
            curb_ratio: 0.0,
            is_racing: true,
            ..AudioTelemetry::default()
        };
        synth.update_telemetry(clean_asphalt);
        let _ = render_mono(&mut synth, 4410);
        let asphalt_buf = render_mono(&mut synth, 8820);
        let asphalt_rms = rms(&asphalt_buf);
        let asphalt_hf = high_freq_diff_rms(&asphalt_buf);

        // 1-wheel apex clip
        synth.update_telemetry(AudioTelemetry {
            asphalt_ratio: 0.75,
            curb_ratio: 0.25,
            curb_left_ratio: 0.5,
            ..clean_asphalt
        });
        let _ = render_mono(&mut synth, 4410);
        let one_wheel_buf = render_mono(&mut synth, 8820);
        let one_wheel_rms = rms(&one_wheel_buf);
        let one_wheel_hf = high_freq_diff_rms(&one_wheel_buf);

        assert!(
            one_wheel_rms > asphalt_rms * 1.12,
            "1-wheel curb contact should clearly boost RMS ({one_wheel_rms} vs {asphalt_rms})"
        );
        assert!(
            one_wheel_hf > asphalt_hf * 1.25,
            "1-wheel curb contact should clearly boost HF transient energy ({one_wheel_hf} vs {asphalt_hf})"
        );

        // 2-wheel curb ride: compare 45 km/h vs 150 km/h
        synth.update_telemetry(AudioTelemetry {
            speed_kmh: 45.0,
            asphalt_ratio: 0.5,
            curb_ratio: 0.5,
            curb_left_ratio: 1.0,
            ..clean_asphalt
        });
        let _ = render_mono(&mut synth, 4410);
        let slow_curb_buf = render_mono(&mut synth, 8820);

        synth.update_telemetry(AudioTelemetry {
            speed_kmh: 150.0,
            asphalt_ratio: 0.5,
            curb_ratio: 0.5,
            curb_left_ratio: 1.0,
            ..clean_asphalt
        });
        let _ = render_mono(&mut synth, 4410);
        let fast_curb_buf = render_mono(&mut synth, 8820);

        assert!(
            rms(&fast_curb_buf) > rms(&one_wheel_buf) * 1.05,
            "2-wheel fast curb should be louder than 1-wheel ({} vs {})",
            rms(&fast_curb_buf),
            one_wheel_rms
        );
        assert!(
            high_freq_diff_rms(&fast_curb_buf) > high_freq_diff_rms(&slow_curb_buf) * 1.25,
            "Faster speed on curb should increase HF cadence ({} vs {})",
            high_freq_diff_rms(&fast_curb_buf),
            high_freq_diff_rms(&slow_curb_buf)
        );

        // Standstill on curb should produce no curb rumble vs standstill on asphalt.
        synth.update_telemetry(AudioTelemetry {
            rpm: 2100.0,
            throttle: 0.0,
            speed_kmh: 0.0,
            gear: 1,
            asphalt_ratio: 1.0,
            curb_ratio: 0.0,
            curb_left_ratio: 0.0,
            is_racing: true,
            ..AudioTelemetry::default()
        });
        let _ = render_mono(&mut synth, 8820);
        let standstill_asphalt_rms = rms(&render_mono(&mut synth, 8820));

        synth.update_telemetry(AudioTelemetry {
            rpm: 2100.0,
            throttle: 0.0,
            speed_kmh: 0.0,
            gear: 1,
            asphalt_ratio: 0.5,
            curb_ratio: 0.5,
            curb_left_ratio: 1.0,
            is_racing: true,
            ..AudioTelemetry::default()
        });
        let _ = render_mono(&mut synth, 8820);
        let standstill_curb_rms = rms(&render_mono(&mut synth, 8820));

        assert!(
            (standstill_curb_rms - standstill_asphalt_rms).abs() < 0.01,
            "Standstill on curb should not trigger curb rumble ({standstill_curb_rms} vs {standstill_asphalt_rms})"
        );
    }

    #[test]
    fn curb_rumble_pans_toward_active_side() {
        let mut synth = RaceAudioSynth::new(SAMPLE_RATE);

        let base = AudioTelemetry {
            rpm: 4200.0,
            throttle: 0.2,
            speed_kmh: 110.0,
            gear: 3,
            asphalt_ratio: 0.5,
            curb_ratio: 0.5,
            is_racing: true,
            ..AudioTelemetry::default()
        };

        synth.update_telemetry(AudioTelemetry {
            curb_left_ratio: 1.0,
            curb_right_ratio: 0.0,
            ..base
        });
        let _ = render_stereo(&mut synth, 4410);
        let (left_l, left_r) = render_stereo(&mut synth, 8820);
        assert!(
            rms(&left_l) > rms(&left_r) * 1.15,
            "Left curb contact should pan left ({} vs {})",
            rms(&left_l),
            rms(&left_r)
        );

        synth.update_telemetry(AudioTelemetry {
            curb_left_ratio: 0.0,
            curb_right_ratio: 1.0,
            ..base
        });
        let _ = render_stereo(&mut synth, 4410);
        let (right_l, right_r) = render_stereo(&mut synth, 8820);
        assert!(
            rms(&right_r) > rms(&right_l) * 1.15,
            "Right curb contact should pan right ({} vs {})",
            rms(&right_r),
            rms(&right_l)
        );
    }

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
    fn curb_rumble_cuts_through_full_throttle_high_rpm_engine() {
        let mut synth = RaceAudioSynth::new(SAMPLE_RATE);
        let window_rms_spread = |samples: &[f32]| -> f32 {
            let chunk_size = 441; // ~10ms windows
            let mut mins = f32::MAX;
            let mut maxs = 0.0f32;
            for chunk in samples.chunks_exact(chunk_size) {
                let r = rms(chunk);
                mins = mins.min(r);
                maxs = maxs.max(r);
            }
            maxs - mins
        };

        let full_throttle = AudioTelemetry {
            rpm: 7500.0,
            throttle: 1.0,
            speed_kmh: 120.0,
            gear: 4,
            asphalt_ratio: 1.0,
            curb_ratio: 0.0,
            is_racing: true,
            ..AudioTelemetry::default()
        };
        synth.update_telemetry(full_throttle);
        let _ = render_mono(&mut synth, 4410);
        let asphalt_buf = render_mono(&mut synth, 8820);
        let asphalt_hf = high_freq_diff_rms(&asphalt_buf);
        let asphalt_spread = window_rms_spread(&asphalt_buf);

        synth.update_telemetry(AudioTelemetry {
            asphalt_ratio: 0.75,
            curb_ratio: 0.25,
            curb_left_ratio: 0.5,
            ..full_throttle
        });
        let _ = render_mono(&mut synth, 4410);
        let curb_buf = render_mono(&mut synth, 8820);
        let curb_hf = high_freq_diff_rms(&curb_buf);
        let curb_spread = window_rms_spread(&curb_buf);

        assert!(
            curb_hf > asphalt_hf * 1.25,
            "Curb should clearly boost HF transient energy even at 7500 RPM full throttle ({curb_hf} vs {asphalt_hf})"
        );
        assert!(
            curb_spread > asphalt_spread * 2.0,
            "Curb should create strong rhythmic modulation over full-throttle engine ({curb_spread} vs {asphalt_spread})"
        );
    }

    #[test]
    fn crowd_ambience_and_lap_cheer_increase_energy() {
        let mut synth = RaceAudioSynth::new(SAMPLE_RATE);
        let full_throttle = AudioTelemetry {
            rpm: 7500.0,
            throttle: 1.0,
            speed_kmh: 190.0,
            gear: 5,
            is_racing: true,
            crowd_proximity: 0.0,
            ..AudioTelemetry::default()
        };
        synth.update_telemetry(full_throttle);
        let _ = render_mono(&mut synth, 22050);
        let base_buf = render_mono(&mut synth, 8820);
        let base_hf = high_freq_diff_rms(&base_buf);

        synth.update_telemetry(AudioTelemetry {
            crowd_proximity: 1.0,
            ..full_throttle
        });
        synth.trigger_lap_complete(true);
        let _ = render_mono(&mut synth, 4410);
        let cheer_buf = render_mono(&mut synth, 8820);
        let cheer_hf = high_freq_diff_rms(&cheer_buf);

        assert!(
            cheer_buf.iter().all(|x| x.is_finite()),
            "crowd audio output must stay finite"
        );
        assert!(
            cheer_hf > base_hf * 1.15,
            "crowd cheer + applause should cut through full-throttle engine ({cheer_hf} vs {base_hf})"
        );
    }

    #[test]
    fn finish_hype_builds_crowd_roar_before_crossing_line() {
        let mut synth = RaceAudioSynth::new(SAMPLE_RATE);
        let full_throttle = AudioTelemetry {
            rpm: 7500.0,
            throttle: 1.0,
            speed_kmh: 190.0,
            gear: 5,
            is_racing: true,
            crowd_proximity: 0.2,
            finish_hype: 0.0,
            ..AudioTelemetry::default()
        };
        synth.update_telemetry(full_throttle);
        let _ = render_mono(&mut synth, 22050);
        let base_hf = high_freq_diff_rms(&render_mono(&mut synth, 8820));

        synth.update_telemetry(AudioTelemetry {
            finish_hype: 0.9,
            ..full_throttle
        });
        let _ = render_mono(&mut synth, 13230);
        let hype_hf = high_freq_diff_rms(&render_mono(&mut synth, 8820));
        assert!(
            hype_hf > base_hf * 1.10,
            "finish_hype should build crowd roar before crossing S/F ({hype_hf} vs {base_hf})"
        );
    }
}
