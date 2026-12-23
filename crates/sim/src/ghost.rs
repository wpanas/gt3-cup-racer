//! Ghost lap recording, cubic/linear interpolation, and JSON serialization.

use serde::{Deserialize, Serialize};

use crate::car::{CarState, wrap_angle};

/// Sampling cadence for ghost recording (30 Hz keeps files compact while smooth).
pub const GHOST_SAMPLE_INTERVAL: f32 = 1.0 / 30.0;

/// Format/rules version for saved best-lap ghosts (invalidates legacy records when track-limit rules change).
pub const GHOST_RULES_VERSION: u32 = 3;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct GhostSample {
    pub t: f32,
    pub s: f32,
    pub x: f32,
    #[serde(default)]
    pub y: f32,
    pub z: f32,
    pub heading: f32,
    pub pitch: f32,
    pub roll: f32,
    #[serde(default)]
    pub road_pitch: f32,
    #[serde(default)]
    pub road_roll: f32,
    pub steer: f32,
    pub braking: bool,
}

impl GhostSample {
    pub fn from_car(t: f32, s: f32, car: &CarState) -> Self {
        Self {
            t,
            s,
            x: car.pos.x,
            y: car.elevation,
            z: car.pos.y,
            heading: car.heading,
            pitch: car.pitch,
            roll: car.roll,
            road_pitch: car.road_pitch,
            road_roll: car.road_roll,
            steer: car.steer_angle,
            braking: car.is_braking,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GhostRecording {
    #[serde(default)]
    pub rules_version: u32,
    pub track_id: String,
    pub lap_time: f32,
    pub samples: Vec<GhostSample>,
}

impl GhostRecording {
    pub fn new(track_id: impl Into<String>) -> Self {
        Self {
            rules_version: GHOST_RULES_VERSION,
            track_id: track_id.into(),
            lap_time: 0.0,
            samples: Vec::with_capacity(1200),
        }
    }

    /// Returns `true` when this recording was produced under the current track-limit rules.
    pub fn is_current_rules(&self) -> bool {
        self.rules_version == GHOST_RULES_VERSION
    }

    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }

    pub fn from_json(data: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(data)
    }

    /// Interpolates ghost pose at elapsed lap time `t`.
    pub fn sample_at_time(&self, t: f32) -> Option<GhostSample> {
        if self.samples.is_empty() {
            return None;
        }
        if t <= self.samples[0].t {
            return Some(self.samples[0]);
        }
        let last = *self.samples.last()?;
        if t >= last.t {
            return Some(last);
        }

        let idx = self.samples.partition_point(|s| s.t <= t);
        let i0 = idx.saturating_sub(1);
        let i1 = idx.min(self.samples.len() - 1);
        let a = &self.samples[i0];
        let b = &self.samples[i1];
        let span = (b.t - a.t).max(1e-6);
        let alpha = ((t - a.t) / span).clamp(0.0, 1.0);

        let d_heading = wrap_angle(b.heading - a.heading);
        Some(GhostSample {
            t,
            s: a.s + (b.s - a.s) * alpha,
            x: a.x + (b.x - a.x) * alpha,
            y: a.y + (b.y - a.y) * alpha,
            z: a.z + (b.z - a.z) * alpha,
            heading: wrap_angle(a.heading + d_heading * alpha),
            pitch: a.pitch + (b.pitch - a.pitch) * alpha,
            roll: a.roll + (b.roll - a.roll) * alpha,
            road_pitch: a.road_pitch + (b.road_pitch - a.road_pitch) * alpha,
            road_roll: a.road_roll + (b.road_roll - a.road_roll) * alpha,
            steer: a.steer + (b.steer - a.steer) * alpha,
            braking: if alpha < 0.5 { a.braking } else { b.braking },
        })
    }

    /// Finds the recorded time when the ghost reached arc-length `s` (for live delta display).
    pub fn time_at_progress(&self, s: f32) -> Option<f32> {
        if self.samples.len() < 2 {
            return None;
        }
        // Fast O(log N) binary search when samples are monotonic in `s`.
        let idx = self.samples.partition_point(|sample| sample.s <= s);
        if idx > 0 && idx < self.samples.len() {
            let a = &self.samples[idx - 1];
            let b = &self.samples[idx];
            if b.s >= a.s && s >= a.s && s <= b.s {
                let ds = (b.s - a.s).max(1e-4);
                let alpha = ((s - a.s) / ds).clamp(0.0, 1.0);
                return Some(a.t + (b.t - a.t) * alpha);
            }
        } else if idx == self.samples.len() {
            let a = &self.samples[self.samples.len() - 2];
            let b = &self.samples[self.samples.len() - 1];
            if b.s >= a.s && s >= a.s && s <= b.s {
                let ds = (b.s - a.s).max(1e-4);
                let alpha = ((s - a.s) / ds).clamp(0.0, 1.0);
                return Some(a.t + (b.t - a.t) * alpha);
            }
        }
        // Fallback linear scan if non-monotonic samples exist near start/end.
        for window in self.samples.windows(2) {
            let a = &window[0];
            let b = &window[1];
            if b.s >= a.s && s >= a.s && s <= b.s {
                let ds = (b.s - a.s).max(1e-4);
                let alpha = ((s - a.s) / ds).clamp(0.0, 1.0);
                return Some(a.t + (b.t - a.t) * alpha);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ghost_interpolates_heading_across_pi_wrap() {
        let mut rec = GhostRecording::new("test");
        rec.lap_time = 2.0;
        rec.samples = vec![
            GhostSample {
                t: 0.0,
                s: 0.0,
                x: 0.0,
                y: 0.0,
                z: 0.0,
                heading: std::f32::consts::PI - 0.1,
                pitch: 0.0,
                roll: 0.0,
                road_pitch: 0.0,
                road_roll: 0.0,
                steer: 0.0,
                braking: false,
            },
            GhostSample {
                t: 1.0,
                s: 10.0,
                x: 10.0,
                y: 0.0,
                z: 0.0,
                heading: -std::f32::consts::PI + 0.1,
                pitch: 0.0,
                roll: 0.0,
                road_pitch: 0.0,
                road_roll: 0.0,
                steer: 0.0,
                braking: true,
            },
        ];

        let mid = rec.sample_at_time(0.5).unwrap();
        assert!(
            mid.heading.abs() > 3.0,
            "Shortest-angle interpolation across PI should stay near +-PI, got {}",
            mid.heading
        );
        assert!((mid.x - 5.0).abs() < 1e-4);
        assert!((rec.time_at_progress(5.0).unwrap() - 0.5).abs() < 1e-4);

        let json = rec.to_json().unwrap();
        let roundtrip = GhostRecording::from_json(&json).unwrap();
        assert_eq!(roundtrip, rec);
        assert!(roundtrip.is_current_rules());
    }

    #[test]
    fn legacy_ghost_without_rules_version_is_rejected() {
        let legacy_json = r#"{"track_id":"stuttgart_cup_ring","lap_time":45.0,"samples":[]}"#;
        let rec = GhostRecording::from_json(legacy_json).unwrap();
        assert_eq!(rec.rules_version, 0);
        assert!(!rec.is_current_rules());
    }
}
