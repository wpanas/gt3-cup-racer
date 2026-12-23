//! Grandstand crowd ambience, vocal cheers, and applause synthesis voice.

use core::f32::consts::TAU;

use super::FrameNoise;
use crate::audio::bridge::AudioTelemetry;
use crate::audio::dsp::{Biquad, XorShift32};

pub(in crate::audio) struct CrowdOutput {
    pub stereo: [f32; 2],
    pub cheer_intensity: f32,
}

/// Grandstand crowd ambience, vocal cheers, and applause.
pub(in crate::audio) struct CrowdVoice {
    prox_smooth: f32,
    finish_hype_smooth: f32,
    cheer_env: f32,
    cheer_timer: f32,
    cheer_is_best: bool,
    lfo_phase: f32,
    clap_env: f32,
    clap_cooldown: f32,
    f1_bp: Biquad,
    f2_bp: Biquad,
    f3_bp: Biquad,
    clap_bp: Biquad,
    lp_l: Biquad,
    lp_r: Biquad,
}

impl CrowdVoice {
    pub fn new(sample_rate: f32) -> Self {
        let mut f1_bp = Biquad::default();
        f1_bp.set_bandpass(sample_rate, 720.0, 2.2);
        let mut f2_bp = Biquad::default();
        f2_bp.set_bandpass(sample_rate, 1480.0, 2.6);
        let mut f3_bp = Biquad::default();
        f3_bp.set_bandpass(sample_rate, 2650.0, 2.4);
        let mut clap_bp = Biquad::default();
        clap_bp.set_bandpass(sample_rate, 2750.0, 1.4);
        let mut lp_l = Biquad::default();
        lp_l.set_lowpass(sample_rate, 4200.0, 0.7);
        let mut lp_r = Biquad::default();
        lp_r.set_lowpass(sample_rate, 4200.0, 0.7);

        Self {
            prox_smooth: 0.0,
            finish_hype_smooth: 0.0,
            cheer_env: 0.0,
            cheer_timer: 0.0,
            cheer_is_best: false,
            lfo_phase: 0.0,
            clap_env: 0.0,
            clap_cooldown: 0.0,
            f1_bp,
            f2_bp,
            f3_bp,
            clap_bp,
            lp_l,
            lp_r,
        }
    }

    pub fn trigger_lap_complete(&mut self, is_new_best: bool) {
        self.cheer_is_best = is_new_best;
        self.cheer_timer = if is_new_best { 2.4 } else { 1.4 };
        self.cheer_env = 0.0;
    }

    pub fn update_filters(&mut self, sample_rate: f32) {
        let cheer_intensity = self.cheer_env.max(self.finish_hype_smooth * 0.85);
        self.f2_bp
            .set_bandpass(sample_rate, 1480.0 + 340.0 * cheer_intensity, 2.6);
    }

    pub fn reset(&mut self) {
        self.prox_smooth = 0.0;
        self.finish_hype_smooth = 0.0;
        self.cheer_env = 0.0;
        self.cheer_timer = 0.0;
        self.cheer_is_best = false;
        self.lfo_phase = 0.0;
        self.clap_env = 0.0;
        self.clap_cooldown = 0.0;

        self.f1_bp.reset();
        self.f2_bp.reset();
        self.f3_bp.reset();
        self.clap_bp.reset();
        self.lp_l.reset();
        self.lp_r.reset();
    }

    pub fn render(
        &mut self,
        dt: f32,
        telemetry: &AudioTelemetry,
        speed_smooth: f32,
        noise: FrameNoise,
        rng: &mut XorShift32,
    ) -> CrowdOutput {
        let crowd_alpha = 1.0 - (-dt * 3.0).exp();
        self.prox_smooth += (telemetry.crowd_proximity - self.prox_smooth) * crowd_alpha;
        let hype_alpha = 1.0 - (-dt * 5.5).exp();
        self.finish_hype_smooth += (telemetry.finish_hype - self.finish_hype_smooth) * hype_alpha;

        if self.cheer_timer > 0.0 {
            let dur = if self.cheer_is_best { 2.4 } else { 1.4 };
            let hold = if self.cheer_is_best { 0.85 } else { 0.45 };
            let elapsed = dur - self.cheer_timer;
            let attack = (elapsed / 0.06).clamp(0.0, 1.0);
            let decay = if elapsed <= hold {
                1.0
            } else {
                let rem = ((dur - elapsed) / (dur - hold)).clamp(0.0, 1.0);
                rem * rem
            };
            self.cheer_env = attack * decay;
            self.cheer_timer = (self.cheer_timer - dt).max(0.0);
        } else {
            self.cheer_env = 0.0;
        }
        self.clap_env *= (-dt / 0.012).exp();
        self.clap_cooldown = (self.clap_cooldown - dt).max(0.0);

        self.lfo_phase = (self.lfo_phase + 0.65 * dt).fract();
        let crowd_mod = 0.85 + 0.15 * (TAU * self.lfo_phase).sin();
        let pass_level = self.prox_smooth * (0.28 + 0.72 * (speed_smooth / 150.0).clamp(0.0, 1.0));
        let cheer_gain = if self.cheer_is_best { 0.54 } else { 0.34 };
        let cheer_intensity = self.cheer_env.max(self.finish_hype_smooth * 0.85);
        let crowd_gain =
            (pass_level * 0.26 + self.finish_hype_smooth * 0.56 + self.cheer_env * cheer_gain)
                .clamp(0.0, 0.66);
        let crowd_level = (pass_level * 0.5 + cheer_intensity).clamp(0.0, 1.0);

        if crowd_level > 0.25
            && self.clap_cooldown <= 0.0
            && rng.next_unit() < (0.008 + 0.024 * cheer_intensity)
        {
            self.clap_env = 0.6 + 0.4 * rng.next_unit();
            self.clap_cooldown = 0.008 + 0.017 * rng.next_unit();
        }

        let f1 = self.f1_bp.process(noise.a * 0.7 + noise.b * 0.3);
        let f2 = self.f2_bp.process(noise.b * 0.7 + noise.a * 0.3);
        let f3 = self.f3_bp.process(noise.a * 0.5 - noise.b * 0.5);
        let claps = self.clap_bp.process(noise.b) * self.clap_env * (0.45 + 0.95 * cheer_intensity);
        let crowd_raw_l = (f1 * 1.15 + f2 * 1.35 + f3 * 0.95 + claps * 0.85) * crowd_mod;
        let crowd_raw_r = (f1 * 1.15 + f2 * 1.15 - f3 * 0.95 + claps * 0.70) * crowd_mod;
        let crowd_left = self.lp_l.process((crowd_raw_l * 2.6).tanh()) * crowd_gain;
        let crowd_right = self.lp_r.process((crowd_raw_r * 2.6).tanh()) * crowd_gain;

        CrowdOutput {
            stereo: [crowd_left, crowd_right],
            cheer_intensity,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::audio::SAMPLE_RATE;
    use crate::audio::bridge::AudioTelemetry;
    use crate::audio::synth::RaceAudioSynth;
    use crate::audio::synth::test_utils::{high_freq_diff_rms, render_mono};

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
