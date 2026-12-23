//! Dual-band tire scrub and slip-angle squeal synthesizer voice.

use core::f32::consts::TAU;

use super::FrameNoise;
use crate::audio::dsp::{Biquad, SmoothedTelemetry};

/// Resonant multi-bandpass tire screech & stick-slip tonal core.
pub(in crate::audio) struct TireVoice {
    lfo1_phase: f32,
    lfo2_phase: f32,
    tonal_phase: f32,
    mode1_bp: Biquad,
    mode2_bp: Biquad,
    mode3_bp: Biquad,
    scrub_bp: Biquad,
}

impl TireVoice {
    pub fn new(sample_rate: f32) -> Self {
        let mut scrub_bp = Biquad::default();
        scrub_bp.set_bandpass(sample_rate, 640.0, 1.4);

        Self {
            lfo1_phase: 0.0,
            lfo2_phase: 0.0,
            tonal_phase: 0.0,
            mode1_bp: Biquad::default(),
            mode2_bp: Biquad::default(),
            mode3_bp: Biquad::default(),
            scrub_bp,
        }
    }

    pub fn update_filters(&mut self, sample_rate: f32, s: &SmoothedTelemetry) {
        let eff_slip = s.rear_slip.max(s.front_slip * 0.88);
        let front_dominates = s.front_slip * 0.88 > s.rear_slip;
        let front_bias = if front_dominates { 110.0 } else { 0.0 };
        let slip_pitch = (eff_slip - 0.42).clamp(0.0, 1.1);

        let flutter =
            1.0 + 0.028 * (TAU * self.lfo1_phase).sin() + 0.017 * (TAU * self.lfo2_phase).sin();

        let f1 = (790.0 + 360.0 * slip_pitch + front_bias) * flutter;
        let f2 = f1 * 1.84;
        let f3 = f1 * 2.88;

        self.mode1_bp.set_bandpass(sample_rate, f1, 10.5);
        self.mode2_bp.set_bandpass(sample_rate, f2, 11.5);
        self.mode3_bp.set_bandpass(sample_rate, f3, 12.5);
    }

    pub fn reset(&mut self) {
        self.mode1_bp.reset();
        self.mode2_bp.reset();
        self.mode3_bp.reset();
        self.scrub_bp.reset();
    }

    pub fn render(&mut self, dt: f32, s: &SmoothedTelemetry, noise: FrameNoise) -> [f32; 2] {
        self.lfo1_phase = (self.lfo1_phase + 13.7 * dt).fract();
        self.lfo2_phase = (self.lfo2_phase + 21.3 * dt).fract();

        let tire_speed_gate = ((s.speed - 8.0) / 28.0).clamp(0.0, 1.0);
        let asphalt_or_curb = (s.asphalt + s.curb * 0.7).clamp(0.0, 1.0);
        let eff_slip = s.rear_slip.max(s.front_slip * 0.88);
        let slip_intensity = ((eff_slip - 0.42) / 0.88).clamp(0.0, 1.4);
        let tire_level = tire_speed_gate * asphalt_or_curb * slip_intensity;

        let m1 = self.mode1_bp.process(noise.a);
        let m2 = self.mode2_bp.process(noise.a);
        let m3 = self.mode3_bp.process(noise.a);
        let scrub_bed = self.scrub_bp.process(noise.b);

        let rear_oversteer_weight = (s.rear_slip - 0.5).clamp(0.0, 1.2);
        let scream_top_weight = ((eff_slip - 0.85) / 0.6).clamp(0.0, 1.0);

        let slip_excess = (eff_slip - 0.77).clamp(0.0, 1.0);
        let tonal_hz = (790.0 + 360.0 * (eff_slip - 0.42).clamp(0.0, 1.1))
            * (1.0 + 0.025 * (TAU * self.lfo1_phase).sin() + 0.015 * noise.b);
        self.tonal_phase = (self.tonal_phase + tonal_hz * dt).fract();
        let tonal_core = (TAU * self.tonal_phase).sin() * slip_excess * 0.16;

        let tire_raw = (m1 * 1.45
            + m2 * (0.75 + 0.75 * rear_oversteer_weight)
            + m3 * (0.95 * scream_top_weight)
            + scrub_bed * 0.45
            + tonal_core)
            * tire_level;
        let tire_mono = (tire_raw * 1.3).tanh() * 0.52;
        let tire_pan = (s.slip_angle * 0.6).clamp(-0.35, 0.35);
        [
            tire_mono * (1.0 - tire_pan * 0.5),
            tire_mono * (1.0 + tire_pan * 0.5),
        ]
    }
}

#[cfg(test)]
mod tests {
    use crate::audio::SAMPLE_RATE;
    use crate::audio::bridge::AudioTelemetry;
    use crate::audio::synth::RaceAudioSynth;
    use crate::audio::synth::test_utils::{high_freq_diff_rms, render_mono};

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
}
