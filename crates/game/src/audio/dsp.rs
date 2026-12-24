//! Zero-allocation biquad filters, telemetry smoothing, master bus, and PRNG helpers.

use core::f32::consts::TAU;

use super::bridge::AudioTelemetry;

/// Transposed Direct-Form II biquad filter for zero-allocation DSP shaping.
#[derive(Clone, Debug, Default)]
pub(super) struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Biquad {
    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    pub fn set_lowpass(&mut self, sample_rate: f32, cutoff_hz: f32, q: f32) {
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
    pub fn set_bandpass(&mut self, sample_rate: f32, center_hz: f32, q: f32) {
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
    pub fn process(&mut self, input: f32) -> f32 {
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
pub(super) struct XorShift32(u32);

impl XorShift32 {
    pub fn new(seed: u32) -> Self {
        Self(seed.max(1))
    }

    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    #[inline]
    pub fn next_unit(&mut self) -> f32 {
        (self.next_u32() as f32) * (1.0 / u32::MAX as f32)
    }

    #[inline]
    pub fn next_bipolar(&mut self) -> f32 {
        self.next_unit() * 2.0 - 1.0
    }
}

/// Per-sample exponentially smoothed telemetry state shared across voices.
#[derive(Clone, Debug)]
pub(super) struct SmoothedTelemetry {
    pub rpm: f32,
    pub throttle: f32,
    pub brake: f32,
    pub speed: f32,
    pub front_slip: f32,
    pub rear_slip: f32,
    pub slip_angle: f32,
    pub asphalt: f32,
    pub curb: f32,
    pub curb_left: f32,
    pub curb_right: f32,
    pub grass: f32,
    pub gravel: f32,
    pub rain_level: f32,
    pub wetness: f32,
    pub wind_boost: f32,
    pub mute_gain: f32,
    pub pause_gain: f32,
    pub racing_gain: f32,
}

impl SmoothedTelemetry {
    pub fn new() -> Self {
        Self {
            rpm: 2100.0,
            throttle: 0.0,
            brake: 0.0,
            speed: 0.0,
            front_slip: 0.0,
            rear_slip: 0.0,
            slip_angle: 0.0,
            asphalt: 1.0,
            curb: 0.0,
            curb_left: 0.0,
            curb_right: 0.0,
            grass: 0.0,
            gravel: 0.0,
            rain_level: 0.0,
            wetness: 0.0,
            wind_boost: 0.0,
            mute_gain: 1.0,
            pause_gain: 1.0,
            racing_gain: 0.55,
        }
    }

    pub fn reset(&mut self) {
        let mute_gain = self.mute_gain;
        let pause_gain = self.pause_gain;
        *self = Self::new();
        self.mute_gain = mute_gain;
        self.pause_gain = pause_gain;
    }

    pub fn step(&mut self, telemetry: &AudioTelemetry, dt: f32) {
        let fast_alpha = 1.0 - (-dt * 45.0).exp();
        let med_alpha = 1.0 - (-dt * 28.0).exp();
        let mute_alpha = 1.0 - (-dt * 120.0).exp(); // ~25ms ramp to zero click

        self.rpm += (telemetry.rpm - self.rpm) * fast_alpha;
        self.throttle += (telemetry.throttle - self.throttle) * fast_alpha;
        self.brake += (telemetry.brake - self.brake) * fast_alpha;
        self.speed += (telemetry.speed_kmh - self.speed) * med_alpha;
        self.front_slip += (telemetry.front_slip - self.front_slip) * fast_alpha;
        self.rear_slip += (telemetry.rear_slip - self.rear_slip) * fast_alpha;
        self.slip_angle += (telemetry.rear_slip_angle - self.slip_angle) * med_alpha;
        self.asphalt += (telemetry.asphalt_ratio - self.asphalt) * med_alpha;
        self.curb += (telemetry.curb_ratio - self.curb) * fast_alpha;
        self.curb_left += (telemetry.curb_left_ratio - self.curb_left) * fast_alpha;
        self.curb_right += (telemetry.curb_right_ratio - self.curb_right) * fast_alpha;
        self.grass += (telemetry.grass_ratio - self.grass) * med_alpha;
        self.gravel += (telemetry.gravel_ratio - self.gravel) * med_alpha;
        self.rain_level += (telemetry.rain_level - self.rain_level) * med_alpha;
        self.wetness += (telemetry.wetness - self.wetness) * med_alpha;
        self.wind_boost += (telemetry.wind_boost - self.wind_boost) * med_alpha;

        let target_mute = if telemetry.muted { 0.0 } else { 1.0 };
        self.mute_gain += (target_mute - self.mute_gain) * mute_alpha;
        let target_pause = if telemetry.paused { 0.0 } else { 1.0 };
        self.pause_gain += (target_pause - self.pause_gain) * mute_alpha;
        let target_racing = if telemetry.is_racing { 1.0 } else { 0.55 };
        self.racing_gain += (target_racing - self.racing_gain) * med_alpha;
    }
}

/// Stereo DC blocker and soft limiter output stage.
#[derive(Clone, Debug, Default)]
pub(super) struct MasterBus {
    dc_prev_in: [f32; 2],
    dc_prev_out: [f32; 2],
}

impl MasterBus {
    pub fn reset(&mut self) {
        self.dc_prev_in = [0.0; 2];
        self.dc_prev_out = [0.0; 2];
    }

    pub fn process(&mut self, raw_pair: [f32; 2], mute_gain: f32) -> [f32; 2] {
        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            let x = raw_pair[ch];
            let dc_y = x - self.dc_prev_in[ch] + 0.9974 * self.dc_prev_out[ch];
            self.dc_prev_in[ch] = x;
            self.dc_prev_out[ch] = if dc_y.abs() < 1e-18 { 0.0 } else { dc_y };

            let scaled = dc_y * mute_gain * 0.72;
            let limited = scaled.tanh().clamp(-0.95, 0.95);
            out[ch] = if limited.is_finite() { limited } else { 0.0 };
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(samples: &[f32]) -> f32 {
        let sum_sq: f32 = samples.iter().map(|&s| s * s).sum();
        (sum_sq / samples.len() as f32).sqrt()
    }

    #[test]
    fn biquad_lowpass_attenuates_high_frequencies_and_reset_clears_state() {
        let sr = 44_100.0;
        let mut lp = Biquad::default();
        lp.set_lowpass(sr, 250.0, 0.707);

        let mut low_out = Vec::with_capacity(2000);
        let mut high_out = Vec::with_capacity(2000);
        for i in 0..2000 {
            let t = i as f32 / sr;
            low_out.push(lp.process((TAU * 80.0 * t).sin()));
        }
        lp.reset();
        for i in 0..2000 {
            let t = i as f32 / sr;
            high_out.push(lp.process((TAU * 8_000.0 * t).sin()));
        }

        assert!(rms(&low_out[500..]) > rms(&high_out[500..]) * 10.0);

        lp.reset();
        assert_eq!(lp.process(0.0), 0.0);
    }

    #[test]
    fn biquad_bandpass_favors_center_frequency() {
        let sr = 44_100.0;
        let mut bp = Biquad::default();
        bp.set_bandpass(sr, 1_000.0, 4.0);

        let mut on_center = Vec::with_capacity(2000);
        let mut off_center = Vec::with_capacity(2000);
        for i in 0..2000 {
            let t = i as f32 / sr;
            on_center.push(bp.process((TAU * 1_000.0 * t).sin()));
        }
        bp.reset();
        for i in 0..2000 {
            let t = i as f32 / sr;
            off_center.push(bp.process((TAU * 120.0 * t).sin()));
        }

        assert!(rms(&on_center[500..]) > rms(&off_center[500..]) * 5.0);
    }

    #[test]
    fn xorshift32_is_deterministic_and_bounded() {
        let mut a = XorShift32::new(0);
        let mut b = XorShift32::new(0);
        for _ in 0..256 {
            let ua = a.next_unit();
            let ub = b.next_unit();
            assert_eq!(ua, ub);
            assert!((0.0..=1.0).contains(&ua));

            let ba = a.next_bipolar();
            let bb = b.next_bipolar();
            assert_eq!(ba, bb);
            assert!((-1.0..=1.0).contains(&ba));
        }
    }

    #[test]
    fn master_bus_rejects_dc_clamps_peaks_and_guards_nan() {
        let mut bus = MasterBus::default();
        let mut last = [0.0; 2];
        for _ in 0..4000 {
            last = bus.process([0.8, -0.8], 1.0);
        }
        assert!(last[0].abs() < 0.05 && last[1].abs() < 0.05);

        bus.reset();
        let hot = bus.process([100.0, -100.0], 1.0);
        assert!(hot[0] <= 0.95 && hot[1] >= -0.95);

        let muted = bus.process([0.5, -0.5], 0.0);
        assert_eq!(muted, [0.0, 0.0]);

        bus.reset();
        let non_finite_out = bus.process([f32::NAN, f32::INFINITY], 1.0);
        assert_eq!(non_finite_out, [0.0, 0.95]);
    }
}
