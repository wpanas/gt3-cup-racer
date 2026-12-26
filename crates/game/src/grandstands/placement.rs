//! Curvature-aware trackside grandstand layout and collision-free placement.

use std::f32::consts::PI;

use bevy::prelude::*;
use sim::Track;

/// Visual architectural style for a circuit grandstand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrandstandStyle {
    Standard,
    StuttgartArena,
    ZandvoortCoastal,
}

impl GrandstandStyle {
    /// Selects the grandstand style for a circuit and stand role.
    pub fn for_track(track_id: &str, is_main: bool) -> Self {
        if track_id == sim::TrackId::Zandvoort.id() {
            Self::ZandvoortCoastal
        } else if is_main && track_id == sim::TrackId::StuttgartCupRing.id() {
            Self::StuttgartArena
        } else {
            Self::Standard
        }
    }
}

/// Placement specification for a circuit grandstand.
#[derive(Debug, Clone, Copy)]
pub struct GrandstandPlacement {
    pub pos: Vec2,
    pub yaw: f32,
    pub length: f32,
    pub depth: f32,
    pub tiers: usize,
    pub has_vip_suites: bool,
    pub has_jumbotron: bool,
    pub is_main: bool,
    pub style: GrandstandStyle,
}

/// Cached grandstand placements for the active track.
#[derive(Resource, Debug, Clone, Default)]
pub struct GrandstandPlacements(pub Vec<GrandstandPlacement>);

/// Computes deterministic, clearance-checked grandstand placements around the circuit.
pub fn compute_grandstand_placements(track: &Track) -> Vec<GrandstandPlacement> {
    if track.samples.is_empty() || track.id == "test_pad" {
        return Vec::new();
    }

    let mut placements = Vec::with_capacity(5);

    // 1. Main Pit-Straight Grandstand (left/-Z side of main straight, facing +Z toward the grid).
    let s0 = &track.samples[0];
    let main_pos = s0.pos + s0.tangent * 8.0 + s0.normal * 28.5;
    let main_yaw = (-s0.tangent.y).atan2(s0.tangent.x);
    if has_footprint_clearance(track, main_pos, main_yaw, 60.0, 12.5) {
        placements.push(GrandstandPlacement {
            pos: main_pos,
            yaw: main_yaw,
            length: 60.0,
            depth: 12.5,
            tiers: 5,
            has_vip_suites: true,
            has_jumbotron: true,
            is_main: true,
            style: GrandstandStyle::for_track(&track.id, true),
        });
    }

    // 2–5. Key corner viewing zones: T1 Nordkurve, T3 Spitzkehre Hairpin, Stuttgart Esses, T9 Sachs.
    let corner_specs = [
        (0.14f32, 12.0f32, 32.0f32, 9.5f32, 4usize, true),
        (0.34f32, 11.5f32, 32.0f32, 9.5f32, 4usize, true),
        (0.56f32, 10.5f32, 26.0f32, 8.5f32, 3usize, false),
        (0.87f32, 11.5f32, 28.0f32, 9.5f32, 4usize, true),
    ];

    for (s_frac, base_extra, length, depth, tiers, has_jumbotron) in corner_specs {
        let sample = track.sample_at_s(track.total_length * s_frac);
        let side = if sample.curvature.abs() > 0.004 {
            -sample.curvature.signum()
        } else {
            1.0
        };
        let angle = (-sample.tangent.y).atan2(sample.tangent.x);
        let yaw = if side > 0.0 { angle } else { angle + PI };

        let mut chosen_pos = None;
        for nudge in 0..=4 {
            let dist = sample.barrier_offset_for_side(side) + base_extra + nudge as f32 * 2.0;
            let candidate = sample.pos + sample.normal * (side * dist);
            if has_footprint_clearance(track, candidate, yaw, length, depth) {
                chosen_pos = Some(candidate);
                break;
            }
        }

        if let Some(pos) = chosen_pos {
            placements.push(GrandstandPlacement {
                pos,
                yaw,
                length,
                depth,
                tiers,
                has_vip_suites: false,
                has_jumbotron,
                is_main: false,
                style: GrandstandStyle::for_track(&track.id, false),
            });
        }
    }

    placements
}

pub(crate) fn has_footprint_clearance(
    track: &Track,
    center: Vec2,
    yaw: f32,
    length: f32,
    depth: f32,
) -> bool {
    let (sin_y, cos_y) = yaw.sin_cos();
    let local_x = Vec2::new(cos_y, -sin_y);
    let local_z = Vec2::new(sin_y, cos_y);

    let check_offsets = [
        (0.0, 0.0),
        (-length * 0.48, depth * 0.45),
        (length * 0.48, depth * 0.45),
        (-length * 0.48, -depth * 0.45),
        (length * 0.48, -depth * 0.45),
    ];

    for (lx, lz) in check_offsets {
        let pt = center + local_x * lx + local_z * lz;
        let proj = track.project_point(pt);
        if proj.lateral.abs() < proj.barrier_offset + 5.0 {
            return false;
        }
    }
    true
}

/// Returns `true` if a world `(x, z)` point falls within any grandstand's clearance footprint.
pub fn is_inside_any_grandstand_footprint_in(
    placements: &[GrandstandPlacement],
    world_xz: Vec2,
) -> bool {
    for p in placements {
        let d = world_xz - p.pos;
        let (sin_y, cos_y) = p.yaw.sin_cos();
        let lx = d.x * cos_y - d.y * sin_y;
        let lz = d.x * sin_y + d.y * cos_y;
        if lx.abs() <= p.length * 0.5 + 6.5 && lz.abs() <= p.depth * 0.5 + 5.5 {
            return true;
        }
    }
    false
}

/// Returns `true` if a world `(x, z)` point falls within any grandstand's clearance footprint.
pub fn is_inside_any_grandstand_footprint(track: &Track, world_xz: Vec2) -> bool {
    is_inside_any_grandstand_footprint_in(&compute_grandstand_placements(track), world_xz)
}

/// Normalized `[0, 1]` crowd proximity factor for audio swell near precomputed grandstands.
pub fn crowd_proximity_in(placements: &[GrandstandPlacement], car_pos: Vec2) -> f32 {
    let mut best = 0.0f32;
    for p in placements {
        let dist = car_pos.distance(p.pos);
        let prox = (1.0 - (dist - 15.0) / 60.0).clamp(0.0, 1.0);
        let weight = if p.is_main { 1.0 } else { 0.75 };
        best = best.max(prox * weight);
    }
    best
}

/// Normalized `[0, 1]` crowd proximity factor for audio swell near grandstands.
pub fn crowd_proximity_at(track: &Track, car_pos: Vec2) -> f32 {
    crowd_proximity_in(&compute_grandstand_placements(track), car_pos)
}

/// Normalized `[0, 1]` anticipation hype as the player approaches the finish line on a valid PB pace.
pub fn finish_approach_hype(session: &sim::GameSession) -> f32 {
    if session.run_state != sim::RunState::Racing
        || session.lap_invalidated
        || session.next_checkpoint < session.track.checkpoints.len()
        || session.track.total_length <= 0.0
    {
        return 0.0;
    }

    let progress = (session.last_s / session.track.total_length).clamp(0.0, 1.0);
    let approach_ramp = ((progress - 0.84) / 0.16).clamp(0.0, 1.0);
    let on_pb_pace = session.best_ghost.is_none() || session.ghost_delta.is_some_and(|d| d < 0.0);
    if on_pb_pace {
        approach_ramp.powf(1.25)
    } else {
        approach_ramp * 0.22
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stuttgart_cup_ring_spawns_five_clear_grandstands() {
        let track = Track::stuttgart_cup_ring();
        let placements = compute_grandstand_placements(&track);
        assert_eq!(placements.len(), 5, "expected 5 grandstands around circuit");

        for (i, p) in placements.iter().enumerate() {
            assert!(
                has_footprint_clearance(&track, p.pos, p.yaw, p.length, p.depth),
                "grandstand {i} at {:?} lacks track clearance",
                p.pos
            );
        }
    }

    #[test]
    fn test_pad_and_empty_track_produce_no_grandstands() {
        let pad = Track::test_pad();
        assert!(compute_grandstand_placements(&pad).is_empty());

        let mut empty = Track::stuttgart_cup_ring();
        empty.samples.clear();
        assert!(compute_grandstand_placements(&empty).is_empty());
    }

    #[test]
    fn footprint_check_detects_inside_and_outside_points() {
        let track = Track::stuttgart_cup_ring();
        let placements = compute_grandstand_placements(&track);
        assert!(is_inside_any_grandstand_footprint_in(
            &placements,
            Vec2::new(8.0, -148.5)
        ));
        assert!(!is_inside_any_grandstand_footprint_in(
            &placements,
            Vec2::new(0.0, 0.0)
        ));
        assert!(is_inside_any_grandstand_footprint(
            &track,
            Vec2::new(8.0, -148.5)
        ));
    }

    #[test]
    fn crowd_proximity_peaks_near_main_grandstand_and_drops_far_away() {
        let track = Track::stuttgart_cup_ring();
        let placements = compute_grandstand_placements(&track);
        let near_main = crowd_proximity_at(&track, Vec2::new(8.0, -125.0));
        let near_main_in = crowd_proximity_in(&placements, Vec2::new(8.0, -125.0));
        let far_infield = crowd_proximity_at(&track, Vec2::new(0.0, 0.0));
        assert!((near_main - near_main_in).abs() < 1e-6);
        assert!(
            near_main > 0.75,
            "expected high proximity near main stand, got {near_main}"
        );
        assert!(
            far_infield < 0.05,
            "expected near-zero proximity far from stands, got {far_infield}"
        );
    }

    #[test]
    fn finish_approach_hype_ramps_up_on_pb_pace_and_zeroes_when_invalidated() {
        let track = Track::stuttgart_cup_ring();
        let mut session = sim::GameSession::new(track, None);
        session.run_state = sim::RunState::Racing;
        session.next_checkpoint = session.track.checkpoints.len();

        session.last_s = session.track.total_length * 0.50;
        assert_eq!(finish_approach_hype(&session), 0.0);

        session.best_ghost = Some(sim::GhostRecording::new("stuttgart_cup_ring"));
        session.ghost_delta = Some(-0.4);
        session.last_s = session.track.total_length * 0.86;
        let early = finish_approach_hype(&session);
        session.last_s = session.track.total_length * 0.98;
        let late = finish_approach_hype(&session);
        assert!(
            early > 0.05 && late > early && late > 0.8,
            "early={early}, late={late}"
        );

        session.ghost_delta = Some(0.5);
        let behind = finish_approach_hype(&session);
        assert!(behind < late * 0.35, "behind={behind} vs late={late}");

        session.lap_invalidated = true;
        assert_eq!(finish_approach_hype(&session), 0.0);
    }

    #[test]
    fn stuttgart_main_grandstand_matches_legacy_coords_and_zandvoort_places_stands() {
        let stuttgart = Track::stuttgart_cup_ring();
        let stuttgart_stands = compute_grandstand_placements(&stuttgart);
        let main = stuttgart_stands
            .iter()
            .find(|p| p.is_main)
            .expect("main grandstand on Stuttgart");
        let s0 = &stuttgart.samples[0];
        assert!(
            (main.pos - Vec2::new(8.0, -148.5)).length() < 0.01,
            "main.pos={:?}, main.yaw={}, s0.pos={:?}, s0.tangent={:?}, s0.normal={:?}",
            main.pos,
            main.yaw,
            s0.pos,
            s0.tangent,
            s0.normal
        );
        assert!(main.yaw.abs() < 1e-3);

        let zandvoort = Track::zandvoort();
        let zandvoort_stands = compute_grandstand_placements(&zandvoort);
        assert!(
            !zandvoort_stands.is_empty(),
            "expected grandstands on Zandvoort"
        );
        for (i, p) in zandvoort_stands.iter().enumerate() {
            assert!(
                has_footprint_clearance(&zandvoort, p.pos, p.yaw, p.length, p.depth),
                "Zandvoort grandstand {i} at {:?} lacks clearance",
                p.pos
            );
            assert_eq!(
                p.style,
                GrandstandStyle::ZandvoortCoastal,
                "Zandvoort grandstand {i} should use ZandvoortCoastal style"
            );
        }
    }

    #[test]
    fn arena_pavilion_style_is_set_only_for_stuttgart_main_stand() {
        let stuttgart = Track::stuttgart_cup_ring();
        let stands = compute_grandstand_placements(&stuttgart);
        let arena_count = stands
            .iter()
            .filter(|p| p.style == GrandstandStyle::StuttgartArena)
            .count();
        assert_eq!(arena_count, 1);
        assert_eq!(
            stands.iter().find(|p| p.is_main).unwrap().style,
            GrandstandStyle::StuttgartArena
        );
        assert!(
            stands
                .iter()
                .filter(|p| !p.is_main)
                .all(|p| p.style == GrandstandStyle::Standard)
        );
    }
}
