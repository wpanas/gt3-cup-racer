//! Additive flat-6 engine order synthesizer with intake, exhaust, and shift pops.

use core::f32::consts::TAU;

use super::FrameNoise;
use crate::audio::bridge::AudioTelemetry;
use crate::audio::dsp::{Biquad, SmoothedTelemetry, XorShift32};

/// Additive flat-6 engine orders (`k = 6` is primary firing order).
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

/// Porsche 911 GT3 Cup flat-6 engine, sequential gearbox whine, shift pops & overrun crackles.
pub(in crate::audio) struct EngineVoice {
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
    engine_body_lp: Biquad,
    engine_intake_bp: Biquad,
    shift_pop_bp: Biquad,
    overrun_bp: Biquad,
}

impl EngineVoice {
    pub fn new(sample_rate: f32) -> Self {
        let mut shift_pop_bp = Biquad::default();
        shift_pop_bp.set_bandpass(sample_rate, 260.0, 1.8);
        let mut overrun_bp = Biquad::default();
        overrun_bp.set_bandpass(sample_rate, 340.0, 1.4);

        Self {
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
            shift_pop_bp,
            overrun_bp,
        }
    }

    pub fn update_filters(&mut self, sample_rate: f32, s: &SmoothedTelemetry) {
        let eff_rpm_filter = (s.rpm + self.downshift_blip_rpm).clamp(1500.0, 9200.0);
        let rpm_norm = ((eff_rpm_filter - 1800.0) / 6800.0).clamp(0.0, 1.0);
        let blip_load = (self.downshift_blip_rpm / 1100.0).clamp(0.0, 1.0) * 0.68;
        let load = (0.22 + 0.78 * s.throttle).max(blip_load);

        let body_fc = 320.0 + 1350.0 * rpm_norm + 1750.0 * load;
        self.engine_body_lp.set_lowpass(sample_rate, body_fc, 0.85);

        let intake_fc = 680.0 + 1150.0 * rpm_norm;
        self.engine_intake_bp
            .set_bandpass(sample_rate, intake_fc, 1.9);
    }

    pub fn on_telemetry(
        &mut self,
        sample_rate: f32,
        telemetry: &AudioTelemetry,
        rng: &mut XorShift32,
    ) {
        if telemetry.is_racing && self.prev_is_racing {
            if telemetry.gear > self.prev_gear {
                self.upshift_cut_env = 1.0;
                self.upshift_pop_env = 1.0;
                let pop_hz = 190.0 + rng.next_unit() * 240.0;
                self.shift_pop_bp.set_bandpass(sample_rate, pop_hz, 1.7);
            } else if telemetry.gear < self.prev_gear {
                self.downshift_blip_rpm = 1100.0;
            }
        }
        self.prev_gear = telemetry.gear.clamp(1, 6);
        self.prev_is_racing = telemetry.is_racing;
    }

    pub fn reset(&mut self) {
        self.prev_gear = 1;
        self.prev_is_racing = false;
        self.upshift_cut_env = 0.0;
        self.upshift_pop_env = 0.0;
        self.downshift_blip_rpm = 0.0;
        self.overrun_env = 0.0;
        self.overrun_cooldown = 0.0;

        self.engine_body_lp.reset();
        self.engine_intake_bp.reset();
        self.shift_pop_bp.reset();
        self.overrun_bp.reset();
    }

    pub fn render(
        &mut self,
        sample_rate: f32,
        dt: f32,
        is_racing: bool,
        s: &SmoothedTelemetry,
        noise: FrameNoise,
        rng: &mut XorShift32,
    ) -> f32 {
        self.upshift_cut_env *= (-dt / 0.045).exp();
        self.upshift_pop_env *= (-dt / 0.065).exp();
        self.downshift_blip_rpm *= (-dt / 0.135).exp();
        self.overrun_env *= (-dt / 0.028).exp();
        self.overrun_cooldown = (self.overrun_cooldown - dt).max(0.0);

        let wheelspin_flare = (s.rear_slip - 0.65).clamp(0.0, 1.0) * s.throttle * 500.0;
        self.idle_lope_phase = (self.idle_lope_phase + 9.0 * dt).fract();
        let lope_weight = 1.0 - ((s.rpm - 2100.0) / 700.0).clamp(0.0, 1.0);
        let idle_lope = lope_weight * 35.0 * (TAU * self.idle_lope_phase).sin();

        let effective_rpm =
            (s.rpm + wheelspin_flare + self.downshift_blip_rpm + idle_lope).clamp(1500.0, 9200.0);
        let rpm_norm = ((effective_rpm - 1800.0) / 6800.0).clamp(0.0, 1.0);
        let blip_load = (self.downshift_blip_rpm / 1100.0).clamp(0.0, 1.0) * 0.68;
        let load = (0.22 + 0.78 * s.throttle).max(blip_load);

        let shaped_engine =
            self.synthesize_orders(sample_rate, dt, effective_rpm, rpm_norm, load, noise.a);
        let body_out = self.engine_body_lp.process(shaped_engine);
        let intake_out =
            self.engine_intake_bp.process(shaped_engine) * (0.35 + 0.85 * load * rpm_norm);

        self.limiter_phase = (self.limiter_phase + 18.0 * dt).fract();
        let limiter_gain =
            if effective_rpm > 8450.0 && s.throttle > 0.5 && self.limiter_phase < 0.45 {
                0.15
            } else {
                1.0
            };

        let upshift_gain = 1.0 - 0.82 * self.upshift_cut_env;
        let shift_pop = self.shift_pop_bp.process(noise.a) * self.upshift_pop_env * 1.4;
        let overrun_out = self.synthesize_overrun(
            sample_rate,
            is_racing,
            s.throttle,
            effective_rpm,
            noise.b,
            rng,
        );
        let gearbox_whine = self.synthesize_gearbox_whine(dt, s);

        ((body_out * 0.48 + intake_out * 0.36) * limiter_gain * upshift_gain
            + shift_pop
            + overrun_out
            + gearbox_whine)
            * s.racing_gain
    }

    fn synthesize_orders(
        &mut self,
        sample_rate: f32,
        dt: f32,
        effective_rpm: f32,
        rpm_norm: f32,
        load: f32,
        noise_a: f32,
    ) -> f32 {
        let f_half = effective_rpm / 120.0;
        self.half_phase = (self.half_phase + f_half * dt).fract();

        let max_freq = sample_rate * 0.33;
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

        // Asymmetric waveshaping.
        let asym = engine_raw + 0.14 * engine_raw * engine_raw;
        let drive = 1.2 + 1.6 * load;
        (drive * asym).tanh()
    }

    fn synthesize_overrun(
        &mut self,
        sample_rate: f32,
        is_racing: bool,
        throttle_smooth: f32,
        effective_rpm: f32,
        noise_b: f32,
        rng: &mut XorShift32,
    ) -> f32 {
        if is_racing
            && throttle_smooth < 0.08
            && effective_rpm > 3800.0
            && self.overrun_cooldown <= 0.0
            && rng.next_unit() < 0.0022
        {
            self.overrun_env = 0.55 + 0.45 * rng.next_unit();
            self.overrun_cooldown = 0.04 + 0.08 * rng.next_unit();
            let crackle_hz = 200.0 + rng.next_unit() * 450.0;
            self.overrun_bp.set_bandpass(sample_rate, crackle_hz, 1.5);
        }
        self.overrun_bp.process(noise_b) * self.overrun_env * 0.9
    }

    fn synthesize_gearbox_whine(&mut self, dt: f32, s: &SmoothedTelemetry) -> f32 {
        let whine_hz = (450.0 + s.speed * 7.5).clamp(450.0, 2200.0);
        self.gearbox_phase = (self.gearbox_phase + whine_hz * dt).fract();
        let whine_level =
            (s.speed / 180.0).clamp(0.0, 1.0) * (0.35 + 0.65 * (s.throttle.max(s.brake * 0.6)));
        ((TAU * self.gearbox_phase).sin() + 0.25 * (TAU * 2.0 * self.gearbox_phase).sin())
            * 0.045
            * whine_level
    }
}

#[cfg(test)]
mod tests {
    use crate::audio::SAMPLE_RATE;
    use crate::audio::bridge::AudioTelemetry;
    use crate::audio::synth::RaceAudioSynth;
    use crate::audio::synth::test_utils::{render_mono, rms, zero_crossing_rate};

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
}
