//! Procedural trackside braking-board and apex-bollard placement along the circuit.

use glam::{Quat, Vec2, Vec3};

use crate::track::Track;

use super::types::{PropKind, PropState, TrackProp};

const MIN_TRACK_SAMPLES: usize = 20;

const BRAKE_BOARD_CURVATURE_THRESHOLD: f32 = 0.0155;
const BRAKE_BOARD_STEP_BACK_SAMPLES: [usize; 3] = [6, 11, 16];
const BRAKE_BOARD_EDGE_OFFSET: f32 = 2.2;
const BRAKE_BOARD_MIN_CLEARANCE: f32 = 1.4;
const BRAKE_BOARD_BARRIER_CLEARANCE: f32 = 0.8;
const BRAKE_BOARD_Y_OFFSET: f32 = 0.20;
const BRAKE_BOARD_RADIUS: f32 = 0.55;
const BRAKE_BOARD_HALF_HEIGHT: f32 = 0.44;
const BRAKE_BOARD_MASS: f32 = 3.5;

const APEX_CURVATURE_THRESHOLD: f32 = 0.014;
const APEX_CLUSTER_OFFSETS: [isize; 3] = [-2, 0, 2];
const APEX_CURB_OFFSET: f32 = 0.55;
const APEX_MIN_CLEARANCE: f32 = 0.35;
const APEX_BARRIER_CLEARANCE: f32 = 0.8;
const APEX_MIN_SPACING_SQ: f32 = 2.5 * 2.5;
const APEX_BOLLARD_RADIUS: f32 = 0.26;
const APEX_BOLLARD_HALF_HEIGHT: f32 = 0.38;
const APEX_BOLLARD_MASS: f32 = 2.0;

/// Generates all trackside braking boards and corner apex bollards/cones for `track`.
pub(crate) fn generate_track_props(track: &Track) -> Vec<TrackProp> {
    let mut props = Vec::new();
    if track.samples.len() < MIN_TRACK_SAMPLES {
        return props;
    }

    let mut next_id = 1u32;
    place_brake_boards(track, &mut props, &mut next_id);
    place_apex_bollards(track, &mut props, &mut next_id);
    props
}

fn place_brake_boards(track: &Track, props: &mut Vec<TrackProp>, next_id: &mut u32) {
    let n = track.samples.len();
    for i in 0..n {
        let prev_k = track.samples[(i + n - 1) % n].curvature.abs();
        let curr_k = track.samples[i].curvature.abs();
        if prev_k > BRAKE_BOARD_CURVATURE_THRESHOLD || curr_k <= BRAKE_BOARD_CURVATURE_THRESHOLD {
            continue;
        }

        let side = -track.samples[i].curvature.signum();
        for (variant, step_back) in BRAKE_BOARD_STEP_BACK_SAMPLES.into_iter().enumerate() {
            let s_idx = (i + n - step_back) % n;
            let s = &track.samples[s_idx];
            let lat = side * (s.half_width + BRAKE_BOARD_EDGE_OFFSET);
            let pos = s.pos + s.normal * lat;
            let proj = track.project_point(pos);
            if proj.lateral.abs() < proj.half_width + BRAKE_BOARD_MIN_CLEARANCE
                || proj.lateral.abs() > proj.barrier_offset - BRAKE_BOARD_BARRIER_CLEARANCE
            {
                continue;
            }

            let yaw = (-s.tangent.y).atan2(s.tangent.x);
            let spawn_y = s.surface_height_at_lateral(lat, track.curb_width) - BRAKE_BOARD_Y_OFFSET;
            let mut prop = TrackProp {
                id: *next_id,
                kind: PropKind::BrakeBoard,
                state: PropState::Intact,
                variant: variant as u8,
                spawn_pos: pos,
                spawn_y,
                spawn_yaw: yaw,
                pos: Vec3::ZERO,
                vel: Vec3::ZERO,
                rot: Quat::IDENTITY,
                ang_vel: Vec3::ZERO,
                radius: BRAKE_BOARD_RADIUS,
                half_height: BRAKE_BOARD_HALF_HEIGHT,
                mass: BRAKE_BOARD_MASS,
                sleeping: true,
                post_lean: 0.0,
                post_lean_dir: Vec2::ZERO,
            };
            prop.reset_to_spawn();
            props.push(prop);
            *next_id += 1;
        }
    }
}

fn place_apex_bollards(track: &Track, props: &mut Vec<TrackProp>, next_id: &mut u32) {
    let n = track.samples.len();
    for i in 0..n {
        let prev_k = track.samples[(i + n - 1) % n].curvature.abs();
        let curr = &track.samples[i];
        let curr_k = curr.curvature.abs();
        let next_k = track.samples[(i + 1) % n].curvature.abs();
        if curr_k <= APEX_CURVATURE_THRESHOLD || curr_k < prev_k || curr_k < next_k {
            continue;
        }

        let side = curr.curvature.signum();
        for (cluster_i, offset_idx) in APEX_CLUSTER_OFFSETS.into_iter().enumerate() {
            let s_idx = ((i as isize + offset_idx).rem_euclid(n as isize)) as usize;
            let s = &track.samples[s_idx];
            let lat = side * (s.half_width + track.curb_width + APEX_CURB_OFFSET);
            let pos = s.pos + s.normal * lat;
            let proj = track.project_point(pos);
            if proj.lateral.abs() < proj.half_width + track.curb_width + APEX_MIN_CLEARANCE
                || proj.lateral.abs() > proj.barrier_offset - APEX_BARRIER_CLEARANCE
            {
                continue;
            }
            if props
                .iter()
                .any(|p| p.spawn_pos.distance_squared(pos) < APEX_MIN_SPACING_SQ)
            {
                continue;
            }

            let yaw = (-s.tangent.y).atan2(s.tangent.x);
            let spawn_y = s.surface_height_at_lateral(lat, track.curb_width);
            let mut prop = TrackProp {
                id: *next_id,
                kind: PropKind::ApexBollard,
                state: PropState::Intact,
                variant: (cluster_i % 2) as u8,
                spawn_pos: pos,
                spawn_y,
                spawn_yaw: yaw,
                pos: Vec3::ZERO,
                vel: Vec3::ZERO,
                rot: Quat::IDENTITY,
                ang_vel: Vec3::ZERO,
                radius: APEX_BOLLARD_RADIUS,
                half_height: APEX_BOLLARD_HALF_HEIGHT,
                mass: APEX_BOLLARD_MASS,
                sleeping: true,
                post_lean: 0.0,
                post_lean_dir: Vec2::ZERO,
            };
            prop.reset_to_spawn();
            props.push(prop);
            *next_id += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_track_generates_no_props() {
        let mut track = Track::stuttgart_cup_ring();
        track.samples.truncate(19);
        let props = generate_track_props(&track);
        assert_eq!(props.len(), 0);
    }

    #[test]
    fn brake_boards_and_bollards_have_expected_variants_and_spacing() {
        let track = Track::stuttgart_cup_ring();
        let props = generate_track_props(&track);

        let board_variants: Vec<u8> = props
            .iter()
            .filter(|p| p.kind == PropKind::BrakeBoard)
            .map(|p| p.variant)
            .collect();
        assert!(board_variants.contains(&0));
        assert!(board_variants.contains(&1));
        assert!(board_variants.contains(&2));

        let bollards: Vec<&TrackProp> = props
            .iter()
            .filter(|p| p.kind == PropKind::ApexBollard)
            .collect();
        assert!(bollards.iter().any(|p| p.variant == 0));
        assert!(bollards.iter().any(|p| p.variant == 1));
        for (i, a) in bollards.iter().enumerate() {
            for b in &bollards[i + 1..] {
                assert!(
                    a.spawn_pos.distance_squared(b.spawn_pos) >= APEX_MIN_SPACING_SQ - 1e-4,
                    "Apex bollards {} and {} spawned too close",
                    a.id,
                    b.id
                );
            }
        }
    }
}
