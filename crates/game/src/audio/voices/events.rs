//! One-shot barrier impact, prop hit, and lap-completion chime audio voice.

use core::f32::consts::TAU;

use super::FrameNoise;
use crate::audio::dsp::Biquad;

/// One-shot barrier impacts, trackside prop hits, and lap completion chimes.
pub(in crate::audio) struct EventsVoice {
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

    beep_timer: f32,
    beep_duration: f32,
    beep_freq: f32,
    beep_phase: f32,
}

impl EventsVoice {
    pub fn new(sample_rate: f32) -> Self {
        let mut impact_lp = Biquad::default();
        impact_lp.set_lowpass(sample_rate, 340.0, 0.8);
        let mut prop_impact_bp = Biquad::default();
        prop_impact_bp.set_bandpass(sample_rate, 980.0, 1.3);

        Self {
            impact_env: 0.0,
            impact_phase: 0.0,
            impact_strength: 0.0,
            impact_cooldown: 0.0,
            impact_lp,
            prop_impact_env: 0.0,
            prop_impact_phase: 0.0,
            prop_impact_strength: 0.0,
            prop_impact_broke: false,
            prop_impact_cooldown: 0.0,
            prop_impact_bp,
            chime_timer: 0.0,
            chime_duration: 0.0,
            chime_is_new_best: false,
            chime_phase: 0.0,
            beep_timer: 0.0,
            beep_duration: 0.0,
            beep_freq: 0.0,
            beep_phase: 0.0,
        }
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
    }

    pub fn trigger_countdown_beep(&mut self, is_go: bool) {
        self.beep_freq = if is_go { 1174.66 } else { 587.33 };
        self.beep_duration = if is_go { 0.26 } else { 0.14 };
        self.beep_timer = self.beep_duration;
        self.beep_phase = 0.0;
    }

    pub fn reset(&mut self) {
        self.impact_env = 0.0;
        self.impact_cooldown = 0.0;
        self.prop_impact_env = 0.0;
        self.prop_impact_cooldown = 0.0;
        self.prop_impact_broke = false;
        self.chime_timer = 0.0;
        self.beep_timer = 0.0;

        self.impact_lp.reset();
        self.prop_impact_bp.reset();
    }

    pub fn render(&mut self, dt: f32, noise: FrameNoise) -> f32 {
        self.impact_env *= (-dt / 0.18).exp();
        self.impact_cooldown = (self.impact_cooldown - dt).max(0.0);
        self.prop_impact_env *= (-dt / 0.075).exp();
        self.prop_impact_cooldown = (self.prop_impact_cooldown - dt).max(0.0);

        let impact_freq = 32.0 + 43.0 * self.impact_env;
        self.impact_phase = (self.impact_phase + impact_freq * dt).fract();
        let impact_thud = (TAU * self.impact_phase).sin() * 0.75;
        let impact_crunch = self.impact_lp.process(noise.a) * 0.9;
        let impact_out =
            (impact_thud + impact_crunch) * self.impact_env * self.impact_strength * 0.75;

        let prop_freq = 140.0 + 180.0 * self.prop_impact_env;
        self.prop_impact_phase = (self.prop_impact_phase + prop_freq * dt).fract();
        let prop_thwack = (TAU * self.prop_impact_phase).sin() * 0.55;
        let crackle_gain = if self.prop_impact_broke { 1.15 } else { 0.45 };
        let prop_crackle = self.prop_impact_bp.process(noise.b) * crackle_gain;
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

        let beep_out = if self.beep_timer > 0.0 {
            let elapsed = self.beep_duration - self.beep_timer;
            self.beep_phase = (self.beep_phase + self.beep_freq * dt).fract();
            self.beep_timer = (self.beep_timer - dt).max(0.0);

            let attack = (elapsed / 0.004).clamp(0.0, 1.0);
            let decay = (1.0 - (elapsed / self.beep_duration).clamp(0.0, 1.0)).powf(1.5);
            let tone = (TAU * self.beep_phase).sin() + 0.15 * (TAU * 2.0 * self.beep_phase).sin();
            tone * attack * decay * 0.26
        } else {
            0.0
        };

        impact_out + prop_out + chime_out + beep_out
    }
}
