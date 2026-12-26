//! Closed-circuit track geometry, surface definitions, and circuit catalog.

mod barriers;
mod circuits;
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

pub use circuits::{AtmospherePreset, TrackCatalog, TrackId, TrackMeta};
pub use types::{SurfaceType, TrackProjection, TrackSample};

/// Closed GT Cup circuit.
#[derive(Debug, Clone)]
pub struct Track {
    pub id: String,
    pub name: String,
    pub banner_text: String,
    pub samples: Vec<TrackSample>,
    pub total_length: f32,
    pub curb_width: f32,
    pub gravel_width: f32,
    /// Initial rolling speed (m/s) for a flying-start run-up on this circuit.
    pub flying_start_speed_mps: f32,
    /// Normalized `[0, 1)` progress thresholds that must be crossed in order.
    pub checkpoints: [f32; 4],
    spatial_grid: TrackSpatialGrid,
    terrain_anchors: Vec<(Vec2, f32)>,
    min_elevation: f32,
    max_elevation: f32,
}

impl Track {
    /// Builds a circuit by [`TrackId`].
    pub fn by_id(id: TrackId) -> Self {
        id.build()
    }

    /// Builds the Stuttgart Cup Ring: a flowing ~1.3 km GT circuit with a fast sweeper,
    /// uphill T1 climb, downhill T3 braking, cresting Stuttgart Esses, and banked T9 sweeper.
    pub fn stuttgart_cup_ring() -> Self {
        TrackId::StuttgartCupRing.build()
    }

    /// Builds Circuit Zandvoort: a compact GT3 Cup scale coastal dune circuit.
    pub fn zandvoort() -> Self {
        TrackId::Zandvoort.build()
    }

    /// Builds the hidden generic Proving Ground circuit for visual regression tests.
    pub fn proving_ground() -> Self {
        TrackId::ProvingGround.build()
    }

    /// Returns `true` if this track is the hidden visual-regression proving ground.
    pub fn is_visual_test_track(&self) -> bool {
        self.id == TrackId::ProvingGround.id()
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
        Self::from_closed_catmull_rom(
            "test_pad",
            "Handling Test Pad",
            "HANDLING TEST PAD",
            &pts,
            120.0,
            720,
        )
    }

    /// Returns the uppercase fascia banner text for grandstands.
    pub fn banner_text(&self) -> &str {
        &self.banner_text
    }

    /// Sets the initial rolling speed (m/s) for a flying-start run-up on this circuit.
    fn with_flying_start_speed_mps(mut self, speed_mps: f32) -> Self {
        self.flying_start_speed_mps = speed_mps;
        self
    }

    fn from_closed_catmull_rom(
        id: &str,
        name: &str,
        banner_text: &str,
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
            banner_text: banner_text.to_string(),
            samples,
            total_length: total,
            curb_width,
            gravel_width,
            flying_start_speed_mps: crate::session::FLYING_START_SPEED_MPS,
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
    fn track_catalog_metadata_parse_and_constructors_are_consistent() {
        let catalog = TrackCatalog::all();
        assert_eq!(catalog.len(), TrackId::ALL.len());

        for meta in &catalog {
            assert_eq!(meta.id.meta(), *meta);
            assert_eq!(meta.slug, meta.id.id());
            assert_eq!(meta.name, meta.id.name());
            assert_eq!(meta.banner_text, meta.id.banner_text());
            assert_eq!(TrackId::parse(meta.slug), Some(meta.id));
            assert_eq!(TrackId::parse(meta.name), Some(meta.id));

            let built = Track::by_id(meta.id);
            assert_eq!(built.id, meta.slug);
            assert_eq!(built.name, meta.name);
            assert_eq!(built.banner_text(), meta.banner_text);
        }

        assert_eq!(TrackId::parse("stuttgart"), Some(TrackId::StuttgartCupRing));
        assert_eq!(TrackId::parse("ZANDVOORT"), Some(TrackId::Zandvoort));
        assert_eq!(TrackId::parse("unknown_circuit"), None);
        assert_eq!(Track::zandvoort().id, "zandvoort");
    }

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

    #[test]
    fn all_catalog_tracks_are_non_self_intersecting_and_valid() {
        for &track_id in TrackId::ALL_INCLUDING_TEST {
            let track = track_id.build();
            let slug = track_id.id();
            assert!(
                (track.total_length - track_id.approx_length_m()).abs() <= 15.0,
                "{slug}: total_length {:.1} m differs from approx_length_m {:.1} m by > 15 m",
                track.total_length,
                track_id.approx_length_m()
            );

            let n = track.samples.len();
            assert!(n > 100, "{slug}: expected > 100 samples, got {n}");
            let mut has_curb = false;
            let mut has_gravel = false;

            for (i, s) in track.samples.iter().enumerate() {
                assert!(
                    s.elevation.is_finite()
                        && s.grade.is_finite()
                        && s.vertical_curvature.is_finite()
                        && s.bank.is_finite()
                        && s.curvature.is_finite(),
                    "{slug}: non-finite sample attributes at {i}"
                );
                assert!(
                    s.tangent.is_finite()
                        && s.normal.is_finite()
                        && (s.tangent.length() - 1.0).abs() < 1e-3
                        && (s.normal.length() - 1.0).abs() < 1e-3,
                    "{slug}: invalid tangent/normal at {i}"
                );
                assert!(
                    s.left_barrier_offset > s.half_width && s.right_barrier_offset > s.half_width,
                    "{slug}: barrier offset inside track at {i}"
                );
                has_curb |= s.left_curb || s.right_curb;
                has_gravel |= s.left_gravel || s.right_gravel;
            }
            assert!(has_curb, "{slug}: expected at least one curb section");
            assert!(has_gravel, "{slug}: expected at least one gravel trap");

            for i in 0..n {
                for j in (i + 1)..n {
                    let wrap_dist = (j - i).min(n - (j - i));
                    if wrap_dist > 22 {
                        let dist = track.samples[i].pos.distance(track.samples[j].pos);
                        assert!(
                            dist > 28.0,
                            "{slug}: samples {i} and {j} are too close ({dist:.2} m)"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn proving_ground_supports_props_and_clean_bot_lap() {
        let track = Track::proving_ground();
        assert!(track.is_visual_test_track());
        assert!(!Track::stuttgart_cup_ring().is_visual_test_track());

        let mut session = crate::GameSession::new(track, None);
        assert!(
            session
                .props
                .props
                .iter()
                .any(|p| p.kind == crate::PropKind::BrakeBoard),
            "ProvingGround should spawn braking boards"
        );
        assert!(
            session
                .props
                .props
                .iter()
                .any(|p| p.kind == crate::PropKind::ApexBollard),
            "ProvingGround should spawn apex bollards"
        );

        let bot = crate::BotDriver::default();
        let report = bot.run_laps(&mut session, 1, 60.0);
        assert_eq!(report.lap_times.len(), 1, "Bot should complete 1 lap");
        assert!(
            report.off_track_fraction < 0.005,
            "ProvingGround off-track fraction too high: {:.4}",
            report.off_track_fraction
        );
    }
}
