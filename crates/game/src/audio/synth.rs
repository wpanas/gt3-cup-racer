//! Pure-Rust procedural stereo racing audio synthesizer (`RaceAudioSynth`).

use super::CONTROL_BLOCK_FRAMES;
use super::bridge::AudioTelemetry;
use super::dsp::{MasterBus, SmoothedTelemetry, XorShift32};
use super::voices::FrameNoise;
use super::voices::crowd::CrowdVoice;
use super::voices::engine::EngineVoice;
use super::voices::events::EventsVoice;
use super::voices::surface::SurfaceVoice;
use super::voices::tires::TireVoice;

/// Pure-Rust procedural stereo racing audio synthesizer.
pub struct RaceAudioSynth {
    sample_rate: f32,
    inv_sample_rate: f32,
    rng: XorShift32,
    telemetry: AudioTelemetry,
    smooth: SmoothedTelemetry,
    engine: EngineVoice,
    tires: TireVoice,
    surface: SurfaceVoice,
    events: EventsVoice,
    crowd: CrowdVoice,
    master: MasterBus,
    control_counter: usize,
}

impl RaceAudioSynth {
    pub fn new(sample_rate: u32) -> Self {
        let sr = sample_rate.max(8_000) as f32;
        let mut synth = Self {
            sample_rate: sr,
            inv_sample_rate: 1.0 / sr,
            rng: XorShift32::new(0x5A17_911C),
            telemetry: AudioTelemetry::default(),
            smooth: SmoothedTelemetry::new(),
            engine: EngineVoice::new(sr),
            tires: TireVoice::new(sr),
            surface: SurfaceVoice::new(sr),
            events: EventsVoice::new(sr),
            crowd: CrowdVoice::new(sr),
            master: MasterBus::default(),
            control_counter: 0,
        };
        synth.update_dynamic_filters();
        synth
    }

    /// Updates target telemetry and detects sequential gearbox shift events.
    pub fn update_telemetry(&mut self, telemetry: AudioTelemetry) {
        self.engine
            .on_telemetry(self.sample_rate, &telemetry, &mut self.rng);
        self.telemetry = telemetry;
    }

    pub fn trigger_wall_impact(&mut self, speed_mps: f32) {
        self.events.trigger_wall_impact(speed_mps);
    }

    pub fn trigger_prop_impact(&mut self, speed_mps: f32, broke: bool) {
        self.events.trigger_prop_impact(speed_mps, broke);
    }

    pub fn trigger_lap_complete(&mut self, is_new_best: bool) {
        self.events.trigger_lap_complete(is_new_best);
        self.crowd.trigger_lap_complete(is_new_best);
    }

    pub fn trigger_countdown_beep(&mut self, is_go: bool) {
        self.events.trigger_countdown_beep(is_go);
    }

    /// Clears transient states and snaps smoothing back to grid idle on race restart.
    pub fn reset(&mut self) {
        let muted = self.telemetry.muted;
        self.telemetry = AudioTelemetry {
            muted,
            ..AudioTelemetry::default()
        };
        self.smooth.reset();
        self.engine.reset();
        self.tires.reset();
        self.surface.reset();
        self.events.reset();
        self.crowd.reset();
        self.master.reset();
        self.update_dynamic_filters();
    }

    fn update_dynamic_filters(&mut self) {
        self.engine.update_filters(self.sample_rate, &self.smooth);
        self.tires.update_filters(self.sample_rate, &self.smooth);
        self.surface.update_filters(self.sample_rate, &self.smooth);
        self.crowd.update_filters(self.sample_rate);
    }

    /// Synthesizes one stereo `[left, right]` frame at `sample_rate`.
    pub fn next_stereo_frame(&mut self) -> [f32; 2] {
        let dt = self.inv_sample_rate;

        if self.control_counter == 0 {
            self.update_dynamic_filters();
        }
        self.control_counter = (self.control_counter + 1) % CONTROL_BLOCK_FRAMES;

        self.smooth.step(&self.telemetry, dt);

        let noise = FrameNoise {
            a: self.rng.next_bipolar(),
            b: self.rng.next_bipolar(),
        };

        let engine_total = self.engine.render(
            self.sample_rate,
            dt,
            self.telemetry.is_racing,
            &self.smooth,
            noise,
            &mut self.rng,
        );
        let tire_stereo = self.tires.render(dt, &self.smooth, noise);
        let surface_out = self.surface.render(dt, &self.smooth, noise, &mut self.rng);
        let events_out = self.events.render(dt, noise);
        let crowd_out =
            self.crowd
                .render(dt, &self.telemetry, self.smooth.speed, noise, &mut self.rng);

        let engine_curb_duck = 1.0 - 0.22 * surface_out.curb_duck;
        let engine_cheer_duck = 1.0 - 0.18 * crowd_out.cheer_intensity;
        let pause_gain = self.smooth.pause_gain;
        let racing_mono = (engine_total * engine_curb_duck * engine_cheer_duck
            + surface_out.grass
            + surface_out.gravel)
            * pause_gain;
        let mono_center = racing_mono + events_out;
        let raw_pair = [
            mono_center
                + (tire_stereo[0]
                    + surface_out.curb_stereo[0]
                    + surface_out.wind_stereo[0]
                    + surface_out.rain_stereo[0]
                    + surface_out.spray_stereo[0]
                    + crowd_out.stereo[0])
                    * pause_gain,
            mono_center
                + (tire_stereo[1]
                    + surface_out.curb_stereo[1]
                    + surface_out.wind_stereo[1]
                    + surface_out.rain_stereo[1]
                    + surface_out.spray_stereo[1]
                    + crowd_out.stereo[1])
                    * pause_gain,
        ];

        self.master.process(raw_pair, self.smooth.mute_gain)
    }
}

#[cfg(test)]
pub(super) mod test_utils {
    use super::RaceAudioSynth;

    pub fn rms(samples: &[f32]) -> f32 {
        if samples.is_empty() {
            return 0.0;
        }
        let sum_sq: f32 = samples.iter().map(|&s| s * s).sum();
        (sum_sq / samples.len() as f32).sqrt()
    }

    pub fn zero_crossing_rate(samples: &[f32]) -> f32 {
        if samples.len() < 2 {
            return 0.0;
        }
        let crossings = samples
            .windows(2)
            .filter(|w| (w[0] >= 0.0 && w[1] < 0.0) || (w[0] < 0.0 && w[1] >= 0.0))
            .count();
        crossings as f32 / samples.len() as f32
    }

    pub fn high_freq_diff_rms(samples: &[f32]) -> f32 {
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

    pub fn render_stereo(synth: &mut RaceAudioSynth, frames: usize) -> (Vec<f32>, Vec<f32>) {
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

    pub fn render_mono(synth: &mut RaceAudioSynth, frames: usize) -> Vec<f32> {
        let (left, right) = render_stereo(synth, frames);
        left.into_iter()
            .zip(right)
            .map(|(l, r)| f32::midpoint(l, r))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::test_utils::{high_freq_diff_rms, render_mono, rms, zero_crossing_rate};
    use super::*;
    use crate::audio::SAMPLE_RATE;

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
    fn reset_clears_transients_and_preserves_mute() {
        let mut synth = RaceAudioSynth::new(SAMPLE_RATE);
        synth.update_telemetry(AudioTelemetry {
            rpm: 8000.0,
            throttle: 1.0,
            speed_kmh: 180.0,
            gear: 4,
            is_racing: true,
            muted: true,
            ..AudioTelemetry::default()
        });
        synth.trigger_wall_impact(15.0);
        synth.trigger_prop_impact(20.0, true);
        synth.trigger_lap_complete(true);
        let _ = render_mono(&mut synth, 4410);

        synth.reset();
        assert!(synth.telemetry.muted);
        let buf = render_mono(&mut synth, 2205);
        assert!(rms(&buf) < 1e-4, "Reset should preserve mute state");
    }

    #[test]
    fn paused_silences_racing_audio_while_allowing_countdown_beeps() {
        let mut synth = RaceAudioSynth::new(SAMPLE_RATE);
        synth.update_telemetry(AudioTelemetry {
            rpm: 7800.0,
            throttle: 1.0,
            speed_kmh: 185.0,
            gear: 4,
            is_racing: true,
            paused: false,
            muted: false,
            ..AudioTelemetry::default()
        });
        let _ = render_mono(&mut synth, 4410);

        synth.update_telemetry(AudioTelemetry {
            rpm: 7800.0,
            throttle: 1.0,
            speed_kmh: 185.0,
            gear: 4,
            is_racing: true,
            paused: true,
            muted: false,
            ..AudioTelemetry::default()
        });
        let _ = render_mono(&mut synth, 4410); // 100ms ramp
        let silent_rms = rms(&render_mono(&mut synth, 2205));
        assert!(
            silent_rms < 1e-4,
            "Paused racing audio should decay below 1e-4, got {silent_rms}"
        );

        synth.trigger_countdown_beep(false);
        let beep_rms = rms(&render_mono(&mut synth, 4410));
        assert!(
            beep_rms > 0.01,
            "Countdown beep should be audible while paused, got {beep_rms}"
        );

        synth.trigger_countdown_beep(true);
        let go_rms = rms(&render_mono(&mut synth, 4410));
        assert!(
            go_rms > 0.01,
            "GO beep should be audible while paused, got {go_rms}"
        );

        // Wait for beep to finish, then verify muted silences countdown beeps too.
        let _ = render_mono(&mut synth, 22050);
        synth.update_telemetry(AudioTelemetry {
            is_racing: true,
            paused: true,
            muted: true,
            ..AudioTelemetry::default()
        });
        let _ = render_mono(&mut synth, 4410);
        synth.trigger_countdown_beep(true);
        let muted_beep_rms = rms(&render_mono(&mut synth, 4410));
        assert!(
            muted_beep_rms < 1e-4,
            "Muted should silence countdown beep too, got {muted_beep_rms}"
        );
    }
}
