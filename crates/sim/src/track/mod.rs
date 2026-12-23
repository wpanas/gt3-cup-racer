//! Closed-circuit Stuttgart Cup Ring track geometry and surface definitions.

mod barriers;
mod curbs;
mod query;
mod spatial;
mod spline;
mod types;

use glam::Vec2;

use barriers::compute_smooth_barrier_offsets;
use curbs::assign_gravel_and_curbs;
use spatial::TrackSpatialGrid;
use spline::{TrackControlPoint, build_base_samples};

pub use types::{SurfaceType, TrackProjection, TrackSample};

/// Closed GT Cup circuit ("Stuttgart Cup Ring").
#[derive(Debug, Clone)]
pub struct Track {
    pub id: String,
    pub name: String,
    pub samples: Vec<TrackSample>,
    pub total_length: f32,
    pub curb_width: f32,
    pub gravel_width: f32,
    /// Normalized `[0, 1)` progress thresholds that must be crossed in order.
    pub checkpoints: [f32; 4],
    spatial_grid: TrackSpatialGrid,
    terrain_anchors: Vec<(Vec2, f32)>,
    min_elevation: f32,
    max_elevation: f32,
}

impl Track {
    /// Builds the Stuttgart Cup Ring: a flowing ~1.3 km GT circuit with a fast sweeper,
    /// uphill T1 climb, downhill T3 braking, cresting Porsche Esses, and banked T9 sweeper.
    pub fn stuttgart_cup_ring() -> Self {
        let control_points = [
            // (x, z, elevation_m, bank_deg; negative bank = right-turn inward banking)
            (0.0, -120.0, 0.0, 0.0),     // Start/Finish straight
            (105.0, -120.0, 1.0, 0.0),   // End of main straight
            (182.0, -106.0, 6.5, -4.5),  // T1 Nordkurve entry (uphill + banked)
            (218.0, -52.0, 12.5, -5.0),  // T1 exit
            (192.0, 12.0, 15.5, -1.0),   // Short chute crest
            (162.0, 62.0, 13.5, 1.5),    // T2 infield flick
            (202.0, 102.0, 7.0, -2.5),   // T3 Spitzkehre hairpin entry (downhill braking)
            (186.0, 146.0, 4.0, -3.5),   // T3 Spitzkehre hairpin exit (compression)
            (124.0, 150.0, 5.5, 0.0),    // Hairpin straightaway
            (62.0, 114.0, 11.0, -2.0),   // T4 Esses right
            (2.0, 66.0, 14.0, -2.0),     // T5 Esses left crest (subtle crest + slight off-camber)
            (-64.0, 96.0, 9.0, 2.5),     // T6 Esses exit (downhill drop)
            (-142.0, 118.0, 7.5, 0.0),   // Back straight entry
            (-204.0, 80.0, 10.5, -2.5),  // T7 GT chicane entry
            (-188.0, 22.0, 8.5, 2.0),    // T8 GT chicane apex
            (-214.0, -44.0, 4.5, -4.5),  // T9 Sachs sweeper entry
            (-176.0, -104.0, 1.2, -5.5), // T9 Sachs sweeper exit (positively banked)
            (-98.0, -120.0, 0.0, 0.0),   // Straight lead-in
        ];
        let pts: Vec<TrackControlPoint> = control_points
            .iter()
            .map(|&(x, z, elev, bank_deg)| TrackControlPoint {
                pos: Vec2::new(x, z),
                elevation: elev,
                bank: (bank_deg as f32).to_radians(),
            })
            .collect();

        Self::from_closed_catmull_rom("stuttgart_cup_ring", "Stuttgart Cup Ring", &pts, 7.2, 560)
    }

    /// Huge, wide, nearly straight asphalt test pad (400 m radius ring, 240 m wide) used by
    /// handling benchmarks so slide-recovery scenarios aren't affected by grass or barriers.
    pub fn test_pad() -> Self {
        let r = 400.0;
        let n = 24;
        let pts: Vec<TrackControlPoint> = (0..n)
            .map(|i| {
                let a = i as f32 / n as f32 * std::f32::consts::TAU;
                // Counter-clockwise in (x, z) starting at the bottom, heading +X at sample 0.
                TrackControlPoint {
                    pos: Vec2::new(r * a.sin(), -r * a.cos()),
                    elevation: 0.0,
                    bank: 0.0,
                }
            })
            .collect();
        Self::from_closed_catmull_rom("test_pad", "Handling Test Pad", &pts, 120.0, 720)
    }

    fn from_closed_catmull_rom(
        id: &str,
        name: &str,
        pts: &[TrackControlPoint],
        half_width: f32,
        target_samples: usize,
    ) -> Self {
        let curb_width = 1.35f32;
        let gravel_width = 9.5f32;
        let (mut samples, total, min_elevation, max_elevation) =
            build_base_samples(pts, half_width, target_samples);

        assign_gravel_and_curbs(&mut samples);

        let left_offsets = compute_smooth_barrier_offsets(&samples, curb_width, gravel_width, 1.0);
        let right_offsets =
            compute_smooth_barrier_offsets(&samples, curb_width, gravel_width, -1.0);
        for (i, sample) in samples.iter_mut().enumerate() {
            sample.left_barrier_offset = left_offsets[i];
            sample.right_barrier_offset = right_offsets[i];
        }

        let spatial_grid = TrackSpatialGrid::build(&samples, 24.0);
        let terrain_anchors: Vec<(Vec2, f32)> = samples
            .iter()
            .step_by(8)
            .map(|s| (s.pos, s.elevation))
            .collect();

        Self {
            id: id.to_string(),
            name: name.to_string(),
            samples,
            total_length: total,
            curb_width,
            gravel_width,
            checkpoints: [0.20, 0.45, 0.70, 0.90],
            spatial_grid,
            terrain_anchors,
            min_elevation,
            max_elevation,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_is_non_self_intersecting_and_valid() {
        let track = Track::stuttgart_cup_ring();
        assert!(track.total_length > 950.0 && track.total_length < 1600.0);

        let n = track.samples.len();
        for i in 0..n {
            for j in (i + 1)..n {
                let wrap_dist = (j - i).min(n - (j - i));
                if wrap_dist > 22 {
                    let dist = track.samples[i].pos.distance(track.samples[j].pos);
                    assert!(
                        dist > 30.0,
                        "Track samples {i} and {j} are too close ({dist:.2} m)"
                    );
                }
            }
        }
    }
}
