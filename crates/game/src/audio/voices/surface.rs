//! Procedural curb rumble, grass, gravel, and speed-dependent wind noise voice.

use core::f32::consts::TAU;

use super::FrameNoise;
use crate::audio::dsp::{Biquad, SmoothedTelemetry, XorShift32};

pub(in crate::audio) struct SurfaceOutput {
    pub curb_stereo: [f32; 2],
    pub grass: f32,
    pub gravel: f32,
    pub wind_stereo: [f32; 2],
    pub rain_stereo: [f32; 2],
    pub spray_stereo: [f32; 2],
    pub curb_duck: f32,
}

/// Surface contact (curb rumble, grass, gravel) and aerodynamic wind synthesis.
pub(in crate::audio) struct SurfaceVoice {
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
    rain_bed_bp_l: Biquad,
    rain_bed_bp_r: Biquad,
    rain_drop_env: f32,
    rain_drop_phase: f32,
    rain_drop_freq: f32,
    rain_drop_pan: f32,
    spray_bp_l: Biquad,
    spray_bp_r: Biquad,
}

impl SurfaceVoice {
    pub fn new(sample_rate: f32) -> Self {
        let mut curb_low_lp = Biquad::default();
        curb_low_lp.set_lowpass(sample_rate, 340.0, 1.0);
        let mut curb_slap_bp = Biquad::default();
        curb_slap_bp.set_bandpass(sample_rate, 2200.0, 1.1);
        let mut grass_bp = Biquad::default();
        grass_bp.set_bandpass(sample_rate, 420.0, 0.9);
        let mut gravel_bp = Biquad::default();
        gravel_bp.set_bandpass(sample_rate, 2100.0, 1.1);
        let mut wind_lp = Biquad::default();
        wind_lp.set_lowpass(sample_rate, 260.0, 0.7);
        let mut wind_bp = Biquad::default();
        wind_bp.set_bandpass(sample_rate, 580.0, 0.9);
        let mut rain_bed_bp_l = Biquad::default();
        rain_bed_bp_l.set_bandpass(sample_rate, 1150.0, 0.65);
        let mut rain_bed_bp_r = Biquad::default();
        rain_bed_bp_r.set_bandpass(sample_rate, 1320.0, 0.65);
        let mut spray_bp_l = Biquad::default();
        spray_bp_l.set_bandpass(sample_rate, 3200.0, 0.75);
        let mut spray_bp_r = Biquad::default();
        spray_bp_r.set_bandpass(sample_rate, 3480.0, 0.75);

        Self {
            curb_phase: 0.0,
            curb_rear_phase: 0.18,
            curb_hit_env: 0.0,
            curb_rear_hit_env: 0.0,
            curb_thump_phase: 0.0,
            curb_low_lp,
            curb_body_bp: Biquad::default(),
            curb_slap_bp,
            grass_bp,
            gravel_bp,
            gravel_grain_env: 0.0,
            gravel_grain_phase: 0.0,
            gravel_grain_freq: 2200.0,
            wind_lp,
            wind_bp,
            rain_bed_bp_l,
            rain_bed_bp_r,
            rain_drop_env: 0.0,
            rain_drop_phase: 0.0,
            rain_drop_freq: 2400.0,
            rain_drop_pan: 0.0,
            spray_bp_l,
            spray_bp_r,
        }
    }

    pub fn update_filters(&mut self, sample_rate: f32, s: &SmoothedTelemetry) {
        let curb_speed_norm = (s.speed / 160.0).clamp(0.0, 1.0);
        self.curb_body_bp
            .set_bandpass(sample_rate, 380.0 + 260.0 * curb_speed_norm, 3.2);
    }

    pub fn reset(&mut self) {
        self.gravel_grain_env = 0.0;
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
        self.rain_bed_bp_l.reset();
        self.rain_bed_bp_r.reset();
        self.rain_drop_env = 0.0;
        self.rain_drop_phase = 0.0;
        self.spray_bp_l.reset();
        self.spray_bp_r.reset();
    }

    pub fn render(
        &mut self,
        dt: f32,
        s: &SmoothedTelemetry,
        noise: FrameNoise,
        rng: &mut XorShift32,
    ) -> SurfaceOutput {
        self.gravel_grain_env *= (-dt / 0.014).exp();
        let curb_hit_decay = (-dt / 0.0055).exp();
        self.curb_hit_env *= curb_hit_decay;
        self.curb_rear_hit_env *= curb_hit_decay;

        let speed_mps = s.speed / 3.6;
        let surface_speed = (s.speed / 80.0).clamp(0.0, 1.2);

        let (curb_stereo, curb_duck) = self.render_curb(dt, speed_mps, s, noise);

        // Grass muffled scrub.
        let grass = self.grass_bp.process(noise.b) * s.grass * surface_speed * 0.45;

        // Gravel crunch + stone-pelting grains.
        if s.gravel > 0.05 && s.speed > 6.0 && rng.next_unit() < 0.008 * s.gravel * surface_speed {
            self.gravel_grain_env = 0.5 + 0.5 * rng.next_unit();
            self.gravel_grain_freq = 1200.0 + rng.next_unit() * 2400.0;
        }
        self.gravel_grain_phase = (self.gravel_grain_phase + self.gravel_grain_freq * dt).fract();
        let gravel_grain = (TAU * self.gravel_grain_phase).sin() * self.gravel_grain_env * 0.25;
        let gravel = (self.gravel_bp.process(noise.a) * 0.65 + gravel_grain)
            * s.gravel
            * surface_speed
            * 0.55;

        // Aero wind (decorrelated L/R, warmed/boosted in GoldenMorning).
        let wind_scale = 1.0 + s.wind_boost * 0.8;
        let wind_energy = (s.speed / 240.0).clamp(0.0, 1.1).powi(2) * wind_scale;
        let wind_base = self.wind_lp.process(noise.a) * (0.18 + 0.08 * s.wind_boost) * wind_energy;
        let wind_whistle = self.wind_bp.process(noise.b) * 0.09 * wind_energy;
        let wind_stereo = [wind_base + wind_whistle, wind_base - wind_whistle * 0.7];

        let (rain_stereo, spray_stereo) = self.render_rain_and_spray(dt, s, noise, rng);

        SurfaceOutput {
            curb_stereo,
            grass,
            gravel,
            wind_stereo,
            rain_stereo,
            spray_stereo,
            curb_duck,
        }
    }

    fn render_rain_and_spray(
        &mut self,
        dt: f32,
        s: &SmoothedTelemetry,
        noise: FrameNoise,
        rng: &mut XorShift32,
    ) -> ([f32; 2], [f32; 2]) {
        // Subtle stereo rain ambience + delicate randomized raindrop patters.
        self.rain_drop_env *= (-dt / 0.008).exp();
        if s.rain_level > 0.01 && rng.next_unit() < 0.0028 * s.rain_level {
            self.rain_drop_env = 0.35 + 0.65 * rng.next_unit();
            self.rain_drop_freq = 1800.0 + rng.next_unit() * 2800.0;
            self.rain_drop_pan = rng.next_bipolar() * 0.75;
        }
        self.rain_drop_phase = (self.rain_drop_phase + self.rain_drop_freq * dt).fract();
        let drop_sig = (TAU * self.rain_drop_phase).sin() * self.rain_drop_env * 0.022;
        let rain_bed_l = self.rain_bed_bp_l.process(noise.a) * 0.032 * s.rain_level;
        let rain_bed_r = self.rain_bed_bp_r.process(noise.b) * 0.032 * s.rain_level;
        let rain_stereo = [
            rain_bed_l + drop_sig * (1.0 - self.rain_drop_pan * 0.5),
            rain_bed_r + drop_sig * (1.0 + self.rain_drop_pan * 0.5),
        ];

        // Speed-dependent wet-asphalt tire spray hiss.
        let spray_speed = ((s.speed - 25.0) / 140.0).clamp(0.0, 1.2).powf(1.3);
        let wet_surface = (s.wetness * (s.asphalt + s.curb)).clamp(0.0, 1.0);
        let spray_gain = wet_surface * spray_speed * 0.095;
        let spray_stereo = [
            self.spray_bp_l.process(noise.a) * spray_gain,
            self.spray_bp_r.process(noise.b) * spray_gain,
        ];

        (rain_stereo, spray_stereo)
    }

    fn render_curb(
        &mut self,
        dt: f32,
        speed_mps: f32,
        s: &SmoothedTelemetry,
        noise: FrameNoise,
    ) -> ([f32; 2], f32) {
        let curb_speed_gate = ((s.speed - 4.0) / 18.0).clamp(0.0, 1.0);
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

        let eff_curb = s.curb.max(f32::midpoint(s.curb_left, s.curb_right));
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

        let knock_exc = (thump_sig + 0.55 * noise.a) * hit_env;
        let curb_body = self.curb_body_bp.process(knock_exc);

        let slap_exc = noise.b * hit_env;
        let curb_slap = self.curb_slap_bp.process(slap_exc) * 2.2;

        let curb_punch = ((curb_low * 1.45 + curb_body * 1.65) * 1.05).tanh() * 0.92;
        let curb_mono =
            ((curb_punch + curb_slap) * curb_presence * curb_speed_gate).clamp(-1.15, 1.15);
        let curb_pan = ((s.curb_right - s.curb_left) * 0.65).clamp(-0.65, 0.65);

        let curb_stereo = [
            curb_mono * (1.0 - curb_pan * 0.55),
            curb_mono * (1.0 + curb_pan * 0.55),
        ];
        (curb_stereo, curb_presence * curb_speed_gate)
    }
}

#[cfg(test)]
mod tests {
    use crate::audio::SAMPLE_RATE;
    use crate::audio::bridge::AudioTelemetry;
    use crate::audio::synth::RaceAudioSynth;
    use crate::audio::synth::test_utils::{high_freq_diff_rms, render_mono, render_stereo, rms};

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
    fn atmosphere_rain_and_wet_spray_produce_measurable_difference_and_stay_bounded() {
        let mut synth = RaceAudioSynth::new(SAMPLE_RATE);

        let morning_idle = AudioTelemetry {
            rpm: 2100.0,
            speed_kmh: 0.0,
            is_racing: true,
            ..AudioTelemetry::default()
        }
        .with_atmosphere(sim::AtmospherePreset::GoldenMorning);

        let rain_idle = AudioTelemetry {
            rpm: 2100.0,
            speed_kmh: 0.0,
            is_racing: true,
            ..AudioTelemetry::default()
        }
        .with_atmosphere(sim::AtmospherePreset::NightRain);

        synth.update_telemetry(morning_idle);
        let _ = render_mono(&mut synth, 8820);
        let morning_idle_buf = render_mono(&mut synth, 8820);

        synth.update_telemetry(rain_idle);
        let _ = render_mono(&mut synth, 8820);
        let rain_idle_buf = render_mono(&mut synth, 8820);

        let morning_idle_hf = high_freq_diff_rms(&morning_idle_buf);
        let rain_idle_hf = high_freq_diff_rms(&rain_idle_buf);
        assert!(
            rain_idle_hf > morning_idle_hf * 1.15,
            "NightRain idle should have measurably higher HF rain ambience than GoldenMorning ({rain_idle_hf} vs {morning_idle_hf})"
        );

        let morning_fast = AudioTelemetry {
            rpm: 6500.0,
            throttle: 0.8,
            speed_kmh: 190.0,
            gear: 4,
            asphalt_ratio: 1.0,
            is_racing: true,
            ..AudioTelemetry::default()
        }
        .with_atmosphere(sim::AtmospherePreset::GoldenMorning);

        let rain_fast = AudioTelemetry {
            rpm: 6500.0,
            throttle: 0.8,
            speed_kmh: 190.0,
            gear: 4,
            asphalt_ratio: 1.0,
            is_racing: true,
            ..AudioTelemetry::default()
        }
        .with_atmosphere(sim::AtmospherePreset::NightRain);

        synth.update_telemetry(morning_fast);
        let _ = render_mono(&mut synth, 8820);
        let morning_fast_buf = render_mono(&mut synth, 8820);

        synth.update_telemetry(rain_fast);
        let _ = render_mono(&mut synth, 8820);
        let rain_fast_buf = render_mono(&mut synth, 8820);

        let morning_fast_hf = high_freq_diff_rms(&morning_fast_buf);
        let rain_fast_hf = high_freq_diff_rms(&rain_fast_buf);
        assert!(
            rain_fast_hf > morning_fast_hf * 1.06,
            "NightRain fast driving should have measurably higher HF wet spray than GoldenMorning ({rain_fast_hf} vs {morning_fast_hf})"
        );

        let peak = rain_fast_buf
            .iter()
            .chain(rain_idle_buf.iter())
            .map(|s| s.abs())
            .fold(0.0f32, f32::max);
        assert!(peak <= 0.9501, "Atmosphere audio must stay bounded: {peak}");
    }
}
