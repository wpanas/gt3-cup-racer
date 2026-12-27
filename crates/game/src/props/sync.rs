//! Per-frame transform and shattered-debris synchronization from `sim` prop state.

use std::collections::HashMap;

use bevy::{light::NotShadowCaster, prelude::*};
use sim::{DebrisChunk, DebrisKind, PropKind, PropState, TrackProp};

use crate::SimSessionResource;

use super::{
    DebrisChunkVisual, POST_HALF_HEIGHT, PropAssets, PropVisualState, TrackPropBaseVisual,
    TrackPropVisual,
};

const MIN_POST_LEAN: f32 = 0.01;
const MIN_LEAN_DIR_LEN_SQ: f32 = 1e-4;
const POST_LEAN_ANGLE_SCALE: f32 = 0.55;
const BROKEN_POST_STUB_SCALE: f32 = 0.48;
const KNOCKED_POST_STUB_SCALE: f32 = 0.85;

const CHUNK_FADE_START_FRAC: f32 = 0.70;
const CHUNK_FADE_SPAN_FRAC: f32 = 0.30;
const CHUNK_MIN_SCALE: f32 = 0.05;

fn brake_board_post_transform(base: &TrackPropBaseVisual, prop: &TrackProp) -> Transform {
    let base_rot = Quat::from_rotation_y(base.spawn_yaw);
    if prop.post_lean > MIN_POST_LEAN && prop.post_lean_dir.length_squared() > MIN_LEAN_DIR_LEN_SQ {
        let lean_axis =
            Vec3::new(-prop.post_lean_dir.y, 0.0, prop.post_lean_dir.x).normalize_or_zero();
        let lean_rot = Quat::from_axis_angle(lean_axis, prop.post_lean * POST_LEAN_ANGLE_SCALE);
        let stub_scale = if prop.state == PropState::Broken {
            BROKEN_POST_STUB_SCALE
        } else {
            KNOCKED_POST_STUB_SCALE
        };
        let up_off = lean_rot * Vec3::new(0.0, POST_HALF_HEIGHT * stub_scale, 0.0);
        Transform::from_translation(base.spawn_pos + up_off)
            .with_rotation(lean_rot * base_rot)
            .with_scale(Vec3::new(1.0, stub_scale, 1.0))
    } else {
        Transform::from_translation(base.spawn_pos + Vec3::new(0.0, POST_HALF_HEIGHT, 0.0))
            .with_rotation(base_rot)
            .with_scale(Vec3::ONE)
    }
}

fn debris_chunk_scale(age: f32, max_age: Option<f32>) -> f32 {
    let Some(max_age) = max_age else {
        return 1.0;
    };
    let frac = (age / max_age).clamp(0.0, 1.0);
    if frac > CHUNK_FADE_START_FRAC {
        ((1.0 - frac) / CHUNK_FADE_SPAN_FRAC).clamp(CHUNK_MIN_SCALE, 1.0)
    } else {
        1.0
    }
}

fn debris_visual_for_chunk(
    assets: &PropAssets,
    kind: DebrisKind,
    color_variant: u8,
) -> (Handle<Mesh>, Handle<StandardMaterial>) {
    match kind {
        DebrisKind::BoardChunk => {
            let mat = if color_variant == 1 {
                assets.stripe_mat.clone()
            } else {
                assets.board_mat.clone()
            };
            (assets.board_chunk_mesh.clone(), mat)
        }
        DebrisKind::FoamShard => {
            let mat = match color_variant {
                1 => assets.stripe_mat.clone(),
                2 => assets.bollard_orange_mat.clone(),
                _ => assets.board_mat.clone(),
            };
            (assets.foam_shard_mesh.clone(), mat)
        }
    }
}

fn reset_chunks_on_generation_change(
    commands: &mut Commands,
    vis_state: &mut PropVisualState,
    generation: u32,
) {
    if vis_state.last_generation == generation {
        return;
    }
    for (_, entity) in vis_state.chunk_entities.drain() {
        commands.entity(entity).despawn();
    }
    vis_state.last_generation = generation;
}

fn sync_prop_bodies(
    prop_by_id: &HashMap<u32, &TrackProp>,
    prop_query: &mut Query<(&TrackPropVisual, &mut Transform, &mut Visibility)>,
) {
    for (visual, mut tf, mut vis) in prop_query {
        let Some(&prop) = prop_by_id.get(&visual.prop_id) else {
            continue;
        };
        tf.translation = prop.pos;
        tf.rotation = prop.rot;
        *vis = if prop.state == PropState::Broken {
            Visibility::Hidden
        } else {
            Visibility::Visible
        };
    }
}

fn sync_prop_bases(
    prop_by_id: &HashMap<u32, &TrackProp>,
    base_query: &mut Query<(&TrackPropBaseVisual, &mut Transform), Without<TrackPropVisual>>,
) {
    for (base, mut tf) in base_query {
        let Some(&prop) = prop_by_id.get(&base.prop_id) else {
            continue;
        };
        if base.kind == PropKind::BrakeBoard {
            *tf = brake_board_post_transform(base, prop);
        }
    }
}

fn despawn_expired_chunks(
    commands: &mut Commands,
    vis_state: &mut PropVisualState,
    active_ids: &HashMap<u32, usize>,
) {
    vis_state.chunk_entities.retain(|chunk_id, entity| {
        if active_ids.contains_key(chunk_id) {
            true
        } else {
            commands.entity(*entity).despawn();
            false
        }
    });
}

fn update_active_chunks(
    chunks: &[DebrisChunk],
    active_ids: &HashMap<u32, usize>,
    chunk_query: &mut Query<
        (&DebrisChunkVisual, &mut Transform),
        (Without<TrackPropVisual>, Without<TrackPropBaseVisual>),
    >,
) {
    for (visual, mut tf) in chunk_query {
        let Some(&idx) = active_ids.get(&visual.chunk_id) else {
            continue;
        };
        let chunk = &chunks[idx];
        tf.translation = chunk.pos;
        tf.rotation = chunk.rot;
        tf.scale = Vec3::splat(debris_chunk_scale(chunk.age, chunk.max_age));
    }
}

fn spawn_new_chunks(
    commands: &mut Commands,
    assets: &PropAssets,
    vis_state: &mut PropVisualState,
    chunks: &[DebrisChunk],
) {
    for chunk in chunks {
        if vis_state.chunk_entities.contains_key(&chunk.id) {
            continue;
        }
        let (mesh, mat) = debris_visual_for_chunk(assets, chunk.kind, chunk.color_variant);
        let entity = commands
            .spawn((
                crate::perf::PerfCategory::Props,
                DebrisChunkVisual { chunk_id: chunk.id },
                Mesh3d(mesh),
                MeshMaterial3d(mat),
                Transform::from_translation(chunk.pos).with_rotation(chunk.rot),
                NotShadowCaster,
            ))
            .id();
        vis_state.chunk_entities.insert(chunk.id, entity);
    }
}

/// Synchronizes trackside prop transforms, post lean, visibility, and debris chunks with sim state.
pub fn sync_track_props_system(
    mut commands: Commands,
    session: Res<SimSessionResource>,
    assets: Option<Res<PropAssets>>,
    mut vis_state: Option<ResMut<PropVisualState>>,
    mut prop_query: Query<(&TrackPropVisual, &mut Transform, &mut Visibility)>,
    mut base_query: Query<(&TrackPropBaseVisual, &mut Transform), Without<TrackPropVisual>>,
    mut chunk_query: Query<
        (&DebrisChunkVisual, &mut Transform),
        (Without<TrackPropVisual>, Without<TrackPropBaseVisual>),
    >,
) {
    let (Some(assets), Some(vis_state)) = (assets, vis_state.as_deref_mut()) else {
        return;
    };
    let prop_world = &session.0.props;

    // On session restart, despawn all leftover chunk entities cleanly.
    reset_chunks_on_generation_change(&mut commands, vis_state, prop_world.generation);

    let prop_by_id: HashMap<u32, &TrackProp> = prop_world.props.iter().map(|p| (p.id, p)).collect();

    sync_prop_bodies(&prop_by_id, &mut prop_query);
    sync_prop_bases(&prop_by_id, &mut base_query);

    let active_ids: HashMap<u32, usize> = prop_world
        .chunks
        .iter()
        .enumerate()
        .map(|(i, c)| (c.id, i))
        .collect();

    despawn_expired_chunks(&mut commands, vis_state, &active_ids);
    update_active_chunks(&prop_world.chunks, &active_ids, &mut chunk_query);
    spawn_new_chunks(&mut commands, &assets, vis_state, &prop_world.chunks);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_prop(id: u32, kind: PropKind) -> TrackProp {
        TrackProp {
            id,
            kind,
            state: PropState::Intact,
            variant: 0,
            spawn_pos: Vec2::new(4.0, 8.0),
            spawn_y: 1.0,
            spawn_yaw: 0.25,
            pos: Vec3::new(4.0, 2.35, 8.0),
            vel: Vec3::ZERO,
            rot: Quat::from_rotation_y(0.25),
            ang_vel: Vec3::ZERO,
            radius: 0.5,
            half_height: 0.44,
            mass: 4.0,
            sleeping: true,
            post_lean: 0.0,
            post_lean_dir: Vec2::ZERO,
        }
    }

    fn test_chunk(id: u32, kind: DebrisKind, color_variant: u8) -> DebrisChunk {
        DebrisChunk {
            id,
            kind,
            pos: Vec3::new(1.0, 2.0, 3.0),
            vel: Vec3::ZERO,
            rot: Quat::IDENTITY,
            ang_vel: Vec3::ZERO,
            half_extents: Vec3::splat(0.2),
            radius: 0.25,
            color_variant,
            age: 0.0,
            max_age: Some(2.0),
            sleeping: false,
        }
    }

    fn setup_sync_app() -> App {
        let mut app = App::new();
        let track = sim::Track::stuttgart_cup_ring();
        let session = sim::GameSession::new(track, None);
        app.insert_resource(SimSessionResource(session));
        app.insert_resource(Assets::<Mesh>::default());
        app.insert_resource(Assets::<StandardMaterial>::default());
        app.add_systems(Update, sync_track_props_system);
        app
    }

    #[test]
    fn brake_board_post_transform_handles_upright_knocked_and_broken() {
        let base = TrackPropBaseVisual {
            prop_id: 1,
            kind: PropKind::BrakeBoard,
            spawn_pos: Vec3::new(4.0, 1.0, 8.0),
            spawn_yaw: 0.25,
        };
        let mut prop = test_prop(1, PropKind::BrakeBoard);

        let upright = brake_board_post_transform(&base, &prop);
        assert_eq!(upright.scale, Vec3::ONE);
        assert!(
            (upright.translation - (base.spawn_pos + Vec3::new(0.0, POST_HALF_HEIGHT, 0.0)))
                .length()
                < 1e-5
        );

        prop.state = PropState::Knocked;
        prop.post_lean = 0.8;
        prop.post_lean_dir = Vec2::new(1.0, 0.0);
        let knocked = brake_board_post_transform(&base, &prop);
        assert!((knocked.scale.y - KNOCKED_POST_STUB_SCALE).abs() < 1e-5);
        assert!(knocked.translation.y < upright.translation.y);

        prop.state = PropState::Broken;
        let broken = brake_board_post_transform(&base, &prop);
        assert!((broken.scale.y - BROKEN_POST_STUB_SCALE).abs() < 1e-5);
        assert!(broken.translation.y < knocked.translation.y);
    }

    #[test]
    fn debris_chunk_scale_fades_only_after_threshold() {
        assert!((debris_chunk_scale(5.0, None) - 1.0).abs() < f32::EPSILON);
        assert!((debris_chunk_scale(0.5, Some(2.0)) - 1.0).abs() < f32::EPSILON);
        assert!((debris_chunk_scale(1.4, Some(2.0)) - 1.0).abs() < f32::EPSILON);

        let mid_fade = debris_chunk_scale(1.7, Some(2.0));
        assert!((mid_fade - 0.5).abs() < 1e-5);

        let end_fade = debris_chunk_scale(2.5, Some(2.0));
        assert!((end_fade - CHUNK_MIN_SCALE).abs() < f32::EPSILON);
    }

    #[test]
    fn debris_visual_for_chunk_maps_kinds_and_variants() {
        let mut meshes = Assets::<Mesh>::default();
        let mut materials = Assets::<StandardMaterial>::default();
        let assets = PropAssets::build(&mut meshes, &mut materials);

        let (m0, mat0) = debris_visual_for_chunk(&assets, DebrisKind::BoardChunk, 0);
        assert_eq!(m0.id(), assets.board_chunk_mesh.id());
        assert_eq!(mat0.id(), assets.board_mat.id());

        let (m1, mat1) = debris_visual_for_chunk(&assets, DebrisKind::BoardChunk, 1);
        assert_eq!(m1.id(), assets.board_chunk_mesh.id());
        assert_eq!(mat1.id(), assets.stripe_mat.id());

        let (s0, smat0) = debris_visual_for_chunk(&assets, DebrisKind::FoamShard, 0);
        assert_eq!(s0.id(), assets.foam_shard_mesh.id());
        assert_eq!(smat0.id(), assets.board_mat.id());

        let (_, smat1) = debris_visual_for_chunk(&assets, DebrisKind::FoamShard, 1);
        assert_eq!(smat1.id(), assets.stripe_mat.id());

        let (_, smat2) = debris_visual_for_chunk(&assets, DebrisKind::FoamShard, 2);
        assert_eq!(smat2.id(), assets.bollard_orange_mat.id());
    }

    #[test]
    fn sync_system_is_noop_without_prop_resources() {
        let mut app = setup_sync_app();
        app.update();
        assert!(!app.world().contains_resource::<PropAssets>());
    }

    #[test]
    fn sync_system_updates_props_and_debris_lifecycle() {
        let mut app = setup_sync_app();

        {
            let world = app.world_mut();
            let mut session = world.resource_mut::<SimSessionResource>();
            session.0.props.props = vec![
                test_prop(1, PropKind::BrakeBoard),
                test_prop(2, PropKind::ApexBollard),
            ];
            let prop_world = session.0.props.clone();

            world.resource_scope(|world, mut meshes: Mut<Assets<Mesh>>| {
                world.resource_scope(|world, mut materials: Mut<Assets<StandardMaterial>>| {
                    let mut commands = world.commands();
                    super::super::spawn_track_props(
                        &mut commands,
                        &mut meshes,
                        &mut materials,
                        &prop_world,
                    );
                });
            });
            // Spawn an orphaned visual and base to exercise missing-id guards safely.
            world.spawn((
                TrackPropVisual { prop_id: 999 },
                Transform::default(),
                Visibility::Visible,
            ));
            world.spawn((
                TrackPropBaseVisual {
                    prop_id: 999,
                    kind: PropKind::BrakeBoard,
                    spawn_pos: Vec3::ZERO,
                    spawn_yaw: 0.0,
                },
                Transform::default(),
            ));
        }
        app.update();

        // Transition board to Broken with post lean, and spawn two debris chunks.
        {
            let mut session = app.world_mut().resource_mut::<SimSessionResource>();
            let board = &mut session.0.props.props[0];
            board.state = PropState::Broken;
            board.pos = Vec3::new(10.0, 1.5, 12.0);
            board.post_lean = 0.7;
            board.post_lean_dir = Vec2::new(0.0, 1.0);
            session.0.props.chunks = vec![
                test_chunk(10, DebrisKind::BoardChunk, 1),
                test_chunk(11, DebrisKind::FoamShard, 2),
            ];
        }
        app.update();

        // Verify broken board hidden + chunk entities spawned.
        {
            let world = app.world_mut();
            let mut board_vis = None;
            for (visual, _tf, vis) in world
                .query::<(&TrackPropVisual, &Transform, &Visibility)>()
                .iter(world)
            {
                if visual.prop_id == 1 {
                    board_vis = Some(*vis);
                }
            }
            assert_eq!(board_vis, Some(Visibility::Hidden));
            let chunk_count = world.query::<&DebrisChunkVisual>().iter(world).count();
            assert_eq!(chunk_count, 2);
        }

        // Advance chunk 10 into fade range and evict chunk 11.
        {
            let mut session = app.world_mut().resource_mut::<SimSessionResource>();
            let mut chunk10 = test_chunk(10, DebrisKind::BoardChunk, 1);
            chunk10.age = 1.7;
            chunk10.pos = Vec3::new(5.0, 3.0, 6.0);
            session.0.props.chunks = vec![chunk10];
        }
        app.update();

        {
            let world = app.world_mut();
            let chunks: Vec<_> = world
                .query::<(&DebrisChunkVisual, &Transform)>()
                .iter(world)
                .collect();
            assert_eq!(chunks.len(), 1);
            assert_eq!(chunks[0].0.chunk_id, 10);
            assert!((chunks[0].1.scale.x - 0.5).abs() < 1e-5);
        }

        // Increment generation to simulate session restart; all chunks despawn.
        {
            let mut session = app.world_mut().resource_mut::<SimSessionResource>();
            session.0.props.generation += 1;
            session.0.props.chunks.clear();
        }
        app.update();

        let world = app.world_mut();
        assert_eq!(world.query::<&DebrisChunkVisual>().iter(world).count(), 0);
    }
}
