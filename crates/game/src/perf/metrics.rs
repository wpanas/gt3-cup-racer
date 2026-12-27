//! Serializable performance report structures and frame-time percentile statistics.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

const FRAME_BUDGET_60HZ_MS: f64 = 1000.0 / 60.0;

/// Frame-time and simulation-step timing summary for one benchmark run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct FrameTimeStats {
    pub sample_count: usize,
    pub avg_ms: f64,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    pub max_ms: f64,
    pub fps_avg: f64,
    pub fps_1pct_low: f64,
    pub dropped_16ms_pct: f64,
    pub startup_load_ms: f64,
    pub sim_step_avg_ms: f64,
    pub sim_step_p95_ms: f64,
}

/// Geometry and entity counts for a single rendering subsystem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SubsystemBudget {
    pub mesh_entities: usize,
    pub triangles: usize,
    pub vertices: usize,
}

/// Deterministic CPU-side scene complexity budget collected from the Bevy `World`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SceneBudget {
    pub entity_count: usize,
    pub mesh_entity_count: usize,
    pub unique_meshes: usize,
    pub unique_materials: usize,
    pub total_triangles: usize,
    pub total_vertices: usize,
    pub directional_lights: usize,
    pub point_lights: usize,
    pub spot_lights: usize,
    pub shadow_casting_lights: usize,
    pub image_count: usize,
    pub texture_memory_bytes: usize,
    pub by_subsystem: BTreeMap<String, SubsystemBudget>,
}

/// Compiled WebAssembly binary size metrics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct WasmSizeMetrics {
    pub raw_bytes: u64,
    pub gzip_bytes: u64,
}

/// Hardware/runtime environment metadata attached to a timing report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct EnvironmentMeta {
    pub target: String,
    pub profile: String,
    pub os: String,
    pub arch: String,
    pub gpu_adapter: String,
    pub browser: Option<String>,
    pub width: u32,
    pub height: u32,
}

/// Complete performance report for a single circuit + atmosphere scenario.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrackPerfReport {
    pub track_id: String,
    pub atmosphere: String,
    pub sim_elapsed_s: f64,
    pub completed_laps: u32,
    pub timings: FrameTimeStats,
    pub budget: SceneBudget,
    pub environment: EnvironmentMeta,
}

/// Multi-track performance run output emitted by `perf-bench` and aggregated by `perf-bench.py`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PerfRunReport {
    pub schema_version: u32,
    pub tracks: BTreeMap<String, TrackPerfReport>,
}

fn percentile_sorted(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let clamped = p.clamp(0.0, 1.0);
    let idx = ((sorted.len() - 1) as f64 * clamped).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

/// Computes percentile, average FPS, 1% low FPS, and dropped-frame metrics from raw samples.
#[must_use]
pub fn compute_frame_time_stats(
    frame_ms: &[f64],
    sim_step_ms: &[f64],
    startup_load_ms: f64,
) -> FrameTimeStats {
    if frame_ms.is_empty() {
        return FrameTimeStats {
            startup_load_ms,
            ..Default::default()
        };
    }

    let mut sorted_frames: Vec<f64> = frame_ms
        .iter()
        .copied()
        .filter(|v| v.is_finite() && *v >= 0.0)
        .collect();
    if sorted_frames.is_empty() {
        return FrameTimeStats {
            startup_load_ms,
            ..Default::default()
        };
    }
    sorted_frames.sort_by(f64::total_cmp);

    let sample_count = sorted_frames.len();
    let sum: f64 = sorted_frames.iter().sum();
    let avg_ms = sum / sample_count as f64;
    let p50_ms = percentile_sorted(&sorted_frames, 0.50);
    let p95_ms = percentile_sorted(&sorted_frames, 0.95);
    let p99_ms = percentile_sorted(&sorted_frames, 0.99);
    let max_ms = sorted_frames[sample_count - 1];

    let fps_avg = if avg_ms > 0.0 { 1000.0 / avg_ms } else { 0.0 };
    let fps_1pct_low = if p99_ms > 0.0 { 1000.0 / p99_ms } else { 0.0 };
    let dropped_count = sorted_frames
        .iter()
        .filter(|&&ms| ms > FRAME_BUDGET_60HZ_MS)
        .count();
    let dropped_16ms_pct = (dropped_count as f64 / sample_count as f64) * 100.0;

    let mut sorted_sim: Vec<f64> = sim_step_ms
        .iter()
        .copied()
        .filter(|v| v.is_finite() && *v >= 0.0)
        .collect();
    sorted_sim.sort_by(f64::total_cmp);
    let sim_step_avg_ms = if sorted_sim.is_empty() {
        0.0
    } else {
        sorted_sim.iter().sum::<f64>() / sorted_sim.len() as f64
    };
    let sim_step_p95_ms = percentile_sorted(&sorted_sim, 0.95);

    FrameTimeStats {
        sample_count,
        avg_ms,
        p50_ms,
        p95_ms,
        p99_ms,
        max_ms,
        fps_avg,
        fps_1pct_low,
        dropped_16ms_pct,
        startup_load_ms,
        sim_step_avg_ms,
        sim_step_p95_ms,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_stats_handles_empty_and_non_finite_samples() {
        let empty = compute_frame_time_stats(&[], &[], 123.0);
        assert_eq!(empty.sample_count, 0);
        assert_eq!(empty.startup_load_ms, 123.0);
        assert_eq!(empty.fps_avg, 0.0);

        let non_finite = compute_frame_time_stats(&[f64::NAN, -1.0], &[], 45.0);
        assert_eq!(non_finite.sample_count, 0);
        assert_eq!(non_finite.startup_load_ms, 45.0);
    }

    #[test]
    fn compute_stats_calculates_percentiles_fps_and_dropped_pct() {
        // 100 samples: 1..=100 ms (step 1.0)
        let frames: Vec<f64> = (1..=100).map(f64::from).collect();
        let sim: Vec<f64> = vec![0.2, 0.4, 0.6, 0.8];
        let stats = compute_frame_time_stats(&frames, &sim, 250.0);

        assert_eq!(stats.sample_count, 100);
        assert!((stats.avg_ms - 50.5).abs() < 1e-6);
        assert!((stats.p50_ms - 51.0).abs() < 1e-6);
        assert!((stats.p95_ms - 95.0).abs() < 1e-6);
        assert!((stats.p99_ms - 99.0).abs() < 1e-6);
        assert!((stats.max_ms - 100.0).abs() < 1e-6);
        assert!((stats.fps_avg - 1000.0 / 50.5).abs() < 1e-6);
        assert!((stats.fps_1pct_low - 1000.0 / 99.0).abs() < 1e-6);
        // 17..=100 are > 16.6667ms -> 84 samples -> 84%
        assert!((stats.dropped_16ms_pct - 84.0).abs() < 1e-6);
        assert!((stats.startup_load_ms - 250.0).abs() < 1e-6);
        assert!((stats.sim_step_avg_ms - 0.5).abs() < 1e-6);
        assert!((stats.sim_step_p95_ms - 0.8).abs() < 1e-6);
    }

    #[test]
    fn report_json_roundtrip_preserves_fields() {
        let mut tracks = BTreeMap::new();
        tracks.insert(
            "stuttgart_cup_ring".to_string(),
            TrackPerfReport {
                track_id: "stuttgart_cup_ring".to_string(),
                atmosphere: "night_rain".to_string(),
                sim_elapsed_s: 47.5,
                completed_laps: 1,
                timings: compute_frame_time_stats(&[8.0, 10.0], &[0.3], 150.0),
                budget: SceneBudget::default(),
                environment: EnvironmentMeta {
                    target: "native".to_string(),
                    profile: "release".to_string(),
                    os: "macos".to_string(),
                    arch: "aarch64".to_string(),
                    gpu_adapter: "Apple M3".to_string(),
                    browser: None,
                    width: 1920,
                    height: 1080,
                },
            },
        );
        let report = PerfRunReport {
            schema_version: 1,
            tracks,
        };
        let json = serde_json::to_string(&report).expect("serialize report");
        let parsed: PerfRunReport = serde_json::from_str(&json).expect("deserialize report");
        assert_eq!(parsed, report);
    }
}
