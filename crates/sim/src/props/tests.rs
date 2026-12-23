//! Unit tests for prop spawning, collisions, shattering, and determinism.

use glam::{Vec2, Vec3};

use crate::car::CarState;
use crate::track::Track;

use super::{DebrisKind, PropKind, PropState, PropWorld};

#[test]
fn props_spawn_safely_off_asphalt_and_inside_barriers() {
    let track = Track::stuttgart_cup_ring();
    let world = PropWorld::for_track(&track);

    let board_count = world
        .props
        .iter()
        .filter(|p| p.kind == PropKind::BrakeBoard)
        .count();
    let bollard_count = world
        .props
        .iter()
        .filter(|p| p.kind == PropKind::ApexBollard)
        .count();

    assert!(
        board_count >= 9,
        "Expected braking boards, got {board_count}"
    );
    assert!(
        bollard_count >= 6,
        "Expected apex bollards, got {bollard_count}"
    );

    for prop in &world.props {
        let proj = track.project_point(prop.spawn_pos);
        assert!(
            proj.lateral.abs() > proj.half_width + 0.3,
            "Prop {} sits on asphalt at lateral {:.2}",
            prop.id,
            proj.lateral
        );
        assert!(
            proj.lateral.abs() < proj.barrier_offset - 0.5,
            "Prop {} sits outside barrier at lateral {:.2} vs {:.2}",
            prop.id,
            proj.lateral,
            proj.barrier_offset
        );
    }
}

#[test]
fn light_tap_knocks_intact_without_shattering() {
    let track = Track::stuttgart_cup_ring();
    let mut world = PropWorld::for_track(&track);
    let board_idx = world
        .props
        .iter()
        .position(|p| p.kind == PropKind::BrakeBoard)
        .unwrap();
    let target_pos = world.props[board_idx].spawn_pos;
    let target_y = world.props[board_idx].spawn_y;

    let mut car = CarState::at_track_s(&track, 0.0, 5.0);
    car.pos = target_pos;
    car.elevation = target_y;
    car.vel = Vec2::new(5.0, 0.0);

    world.step(&mut car, &track, 1.0 / 120.0);

    assert_eq!(world.props[board_idx].state, PropState::Knocked);
    assert_eq!(world.chunks.len(), 0);
    assert_eq!(world.last_impacts.len(), 1);
    assert!(!world.last_impacts[0].broke);
}

#[test]
fn fast_hit_shatters_board_into_persistent_chunks_and_fading_shards() {
    let track = Track::stuttgart_cup_ring();
    let mut world = PropWorld::for_track(&track);
    let board_idx = world
        .props
        .iter()
        .position(|p| p.kind == PropKind::BrakeBoard)
        .unwrap();
    let target_pos = world.props[board_idx].spawn_pos;
    let target_y = world.props[board_idx].spawn_y;

    let mut car = CarState::at_track_s(&track, 0.0, 30.0);
    car.pos = target_pos;
    car.elevation = target_y;
    car.vel = Vec2::new(30.0, 0.0);

    let speed_before = car.vel.length();
    world.step(&mut car, &track, 1.0 / 120.0);
    let speed_after = car.vel.length();

    assert_eq!(world.props[board_idx].state, PropState::Broken);
    assert!(
        speed_after < speed_before,
        "Car should feel subtle speed scrub"
    );
    assert!(
        speed_after > speed_before * 0.96,
        "Speed scrub should remain subtle"
    );
    assert_eq!(world.last_impacts.len(), 1);
    assert!(world.last_impacts[0].broke);

    let board_chunks = world
        .chunks
        .iter()
        .filter(|c| c.kind == DebrisKind::BoardChunk)
        .count();
    let shards = world
        .chunks
        .iter()
        .filter(|c| c.kind == DebrisKind::FoamShard)
        .count();
    assert_eq!(board_chunks, 3);
    assert!(shards >= 5);

    // Advance 5 seconds with car far away: shards expire, board chunks persist.
    car.pos = Vec2::new(9999.0, 9999.0);
    for _ in 0..600 {
        world.step(&mut car, &track, 1.0 / 120.0);
    }
    assert_eq!(
        world
            .chunks
            .iter()
            .filter(|c| c.kind == DebrisKind::BoardChunk)
            .count(),
        3
    );
    assert_eq!(
        world
            .chunks
            .iter()
            .filter(|c| c.kind == DebrisKind::FoamShard)
            .count(),
        0
    );

    // Reset restores everything cleanly.
    world.reset();
    assert_eq!(world.props[board_idx].state, PropState::Intact);
    assert_eq!(world.chunks.len(), 0);
    assert_eq!(world.generation, 1);
}

#[test]
fn barrier_bounce_and_domino_collision_work() {
    let track = Track::stuttgart_cup_ring();
    let mut world = PropWorld::for_track(&track);
    let s = track.sample_at_s(100.0);

    // Knock prop[0] toward prop[1] and into the outer barrier.
    let p0_pos = s.pos + s.normal * (s.left_barrier_offset - 1.0);
    let p1_pos = p0_pos + s.tangent * 0.45;
    world.props[0].state = PropState::Knocked;
    world.props[0].sleeping = false;
    world.props[0].pos = Vec3::new(p0_pos.x, s.elevation + 0.5, p0_pos.y);
    let launch_xz = s.tangent * 12.0 + s.normal * 10.0;
    world.props[0].vel = Vec3::new(launch_xz.x, 1.0, launch_xz.y);

    world.props[1].state = PropState::Intact;
    world.props[1].pos = Vec3::new(p1_pos.x, s.elevation + 0.5, p1_pos.y);

    let mut car = CarState::at_track_s(&track, 0.0, 0.0);
    for _ in 0..30 {
        world.step(&mut car, &track, 1.0 / 120.0);
    }

    let proj0 = track.project_point(Vec2::new(world.props[0].pos.x, world.props[0].pos.z));
    assert!(
        proj0.lateral.abs() <= proj0.barrier_offset + 0.05,
        "Prop should ricochet off outer barrier"
    );
    assert_eq!(
        world.props[1].state,
        PropState::Knocked,
        "Domino hit should knock neighboring intact prop"
    );
}

#[test]
fn prop_world_simulation_is_deterministic() {
    let track = Track::stuttgart_cup_ring();
    let mut world_a = PropWorld::for_track(&track);
    let mut world_b = PropWorld::for_track(&track);

    let board_idx = world_a
        .props
        .iter()
        .position(|p| p.kind == PropKind::BrakeBoard)
        .unwrap();
    let target_pos = world_a.props[board_idx].spawn_pos;
    let target_y = world_a.props[board_idx].spawn_y;

    let mut car_a = CarState::at_track_s(&track, 0.0, 28.0);
    car_a.pos = target_pos;
    car_a.elevation = target_y;
    car_a.vel = Vec2::new(28.0, 0.0);
    let mut car_b = car_a.clone();

    for _ in 0..120 {
        world_a.step(&mut car_a, &track, 1.0 / 120.0);
        world_b.step(&mut car_b, &track, 1.0 / 120.0);
        assert_eq!(world_a.last_impacts, world_b.last_impacts);
    }

    assert_eq!(world_a.props, world_b.props);
    assert_eq!(world_a.chunks, world_b.chunks);
}
