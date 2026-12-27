//! Dirty-tracked per-frame synchronization for batched props and shattered debris.

use bevy::prelude::*;
use sim::{DebrisChunk, DebrisKind, PropKind, TrackProp};

use crate::SimSessionResource;

use super::{
    DebrisSig, PropAssets, PropVisualState,
    batch::{PropBatchBuffers, PropMeshBatch},
    spawn::{
        collect_bodies_sig, collect_posts_sig, fill_board_stripes_batch, fill_boards_batch,
        fill_bollard_bodies_batch, fill_bollard_rings_batch, fill_posts_batch,
    },
};

const CHUNK_FADE_START_FRAC: f32 = 0.70;
const CHUNK_FADE_SPAN_FRAC: f32 = 0.30;
const CHUNK_MIN_SCALE: f32 = 0.05;

#[derive(Clone, Copy, PartialEq, Eq)]
enum DebrisMaterialSlot {
    Board,
    Stripe,
    Orange,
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

fn debris_slot_for_chunk(kind: DebrisKind, color_variant: u8) -> DebrisMaterialSlot {
    match kind {
        DebrisKind::BoardChunk => {
            if color_variant == 1 {
                DebrisMaterialSlot::Stripe
            } else {
                DebrisMaterialSlot::Board
            }
        }
        DebrisKind::FoamShard => match color_variant {
            1 => DebrisMaterialSlot::Stripe,
            2 => DebrisMaterialSlot::Orange,
            _ => DebrisMaterialSlot::Board,
        },
    }
}

fn fill_debris_batch(
    bufs: &mut PropBatchBuffers,
    assets: &PropAssets,
    chunks: &[DebrisChunk],
    slot: DebrisMaterialSlot,
) {
    for chunk in chunks {
        if debris_slot_for_chunk(chunk.kind, chunk.color_variant) != slot {
            continue;
        }
        let mesh = match chunk.kind {
            DebrisKind::BoardChunk => &assets.board_chunk_mesh,
            DebrisKind::FoamShard => &assets.foam_shard_mesh,
        };
        let scale = debris_chunk_scale(chunk.age, chunk.max_age);
        bufs.append_mesh(
            mesh,
            Transform::from_translation(chunk.pos)
                .with_rotation(chunk.rot)
                .with_scale(Vec3::splat(scale)),
        );
    }
}

fn collect_debris_sigs(
    chunks: &[DebrisChunk],
    board: &mut Vec<DebrisSig>,
    stripe: &mut Vec<DebrisSig>,
    orange: &mut Vec<DebrisSig>,
) {
    board.clear();
    stripe.clear();
    orange.clear();
    for chunk in chunks {
        let sig = DebrisSig {
            id: chunk.id,
            kind_tag: u8::from(chunk.kind == DebrisKind::FoamShard),
            pos_bits: chunk.pos.to_array().map(f32::to_bits),
            rot_bits: chunk.rot.to_array().map(f32::to_bits),
            scale_bits: debris_chunk_scale(chunk.age, chunk.max_age).to_bits(),
        };
        match debris_slot_for_chunk(chunk.kind, chunk.color_variant) {
            DebrisMaterialSlot::Board => board.push(sig),
            DebrisMaterialSlot::Stripe => stripe.push(sig),
            DebrisMaterialSlot::Orange => orange.push(sig),
        }
    }
}

fn reset_debris_on_generation_change(
    commands: &mut Commands,
    vis_state: &mut PropVisualState,
    generation: u32,
) {
    if vis_state.last_generation == generation {
        return;
    }
    for batch in [
        vis_state.debris_board_batch.take(),
        vis_state.debris_stripe_batch.take(),
        vis_state.debris_orange_batch.take(),
    ]
    .into_iter()
    .flatten()
    {
        commands.entity(batch.entity).despawn();
    }
    vis_state.last_debris_board_sig.clear();
    vis_state.last_debris_stripe_sig.clear();
    vis_state.last_debris_orange_sig.clear();
    vis_state.last_generation = generation;
}

fn sync_debris_slot(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    vis_query: &mut Query<&mut Visibility>,
    assets: &PropAssets,
    batch_slot: &mut Option<PropMeshBatch>,
    prev_sig: &mut Vec<DebrisSig>,
    new_sig: &[DebrisSig],
    chunks: &[DebrisChunk],
    slot: DebrisMaterialSlot,
) {
    if prev_sig.as_slice() == new_sig {
        return;
    }
    prev_sig.clear();
    prev_sig.extend_from_slice(new_sig);

    if new_sig.is_empty() {
        if let Some(batch) = batch_slot.as_mut() {
            batch.clear(meshes, vis_query);
        }
        return;
    }

    if let Some(batch) = batch_slot.as_mut() {
        batch.rebuild(meshes, vis_query, |bufs| {
            fill_debris_batch(bufs, assets, chunks, slot);
        });
    } else {
        let mat = match slot {
            DebrisMaterialSlot::Board => assets.board_mat.clone(),
            DebrisMaterialSlot::Stripe => assets.stripe_mat.clone(),
            DebrisMaterialSlot::Orange => assets.bollard_orange_mat.clone(),
        };
        *batch_slot = Some(PropMeshBatch::spawn(commands, meshes, mat, false, |bufs| {
            fill_debris_batch(bufs, assets, chunks, slot);
        }));
    }
}

fn sync_prop_group_batches(
    meshes: &mut Assets<Mesh>,
    vis_query: &mut Query<&mut Visibility>,
    assets: &PropAssets,
    vis_state: &mut PropVisualState,
    props: &[TrackProp],
) {
    collect_posts_sig(props, &mut vis_state.scratch_posts_sig);
    if vis_state.last_posts_sig != vis_state.scratch_posts_sig {
        std::mem::swap(
            &mut vis_state.last_posts_sig,
            &mut vis_state.scratch_posts_sig,
        );
        if let Some(batch) = vis_state.posts_batch.as_mut() {
            batch.rebuild(meshes, vis_query, |bufs| {
                fill_posts_batch(bufs, assets, props);
            });
        }
    }

    collect_bodies_sig(
        props,
        PropKind::BrakeBoard,
        &mut vis_state.scratch_boards_sig,
    );
    if vis_state.last_boards_sig != vis_state.scratch_boards_sig {
        std::mem::swap(
            &mut vis_state.last_boards_sig,
            &mut vis_state.scratch_boards_sig,
        );
        if let Some(batch) = vis_state.boards_batch.as_mut() {
            batch.rebuild(meshes, vis_query, |bufs| {
                fill_boards_batch(bufs, assets, props);
            });
        }
        if let Some(batch) = vis_state.board_stripes_batch.as_mut() {
            batch.rebuild(meshes, vis_query, |bufs| {
                fill_board_stripes_batch(bufs, assets, props);
            });
        }
    }

    collect_bodies_sig(
        props,
        PropKind::ApexBollard,
        &mut vis_state.scratch_bollards_sig,
    );
    if vis_state.last_bollards_sig != vis_state.scratch_bollards_sig {
        std::mem::swap(
            &mut vis_state.last_bollards_sig,
            &mut vis_state.scratch_bollards_sig,
        );
        if let Some(batch) = vis_state.bollard_bodies_batch.as_mut() {
            batch.rebuild(meshes, vis_query, |bufs| {
                fill_bollard_bodies_batch(bufs, assets, props);
            });
        }
        if let Some(batch) = vis_state.bollard_rings_batch.as_mut() {
            batch.rebuild(meshes, vis_query, |bufs| {
                fill_bollard_rings_batch(bufs, assets, props);
            });
        }
    }
}

/// Synchronizes batched trackside prop transforms, post lean, visibility, and debris chunks.
pub fn sync_track_props_system(
    mut commands: Commands,
    session: Res<SimSessionResource>,
    mut meshes: ResMut<Assets<Mesh>>,
    assets: Option<Res<PropAssets>>,
    mut vis_state: Option<ResMut<PropVisualState>>,
    mut vis_query: Query<&mut Visibility>,
) {
    let (Some(assets), Some(vis_state)) = (assets, vis_state.as_deref_mut()) else {
        return;
    };
    let prop_world = &session.0.props;

    reset_debris_on_generation_change(&mut commands, vis_state, prop_world.generation);

    sync_prop_group_batches(
        &mut meshes,
        &mut vis_query,
        &assets,
        vis_state,
        &prop_world.props,
    );

    collect_debris_sigs(
        &prop_world.chunks,
        &mut vis_state.scratch_debris_board_sig,
        &mut vis_state.scratch_debris_stripe_sig,
        &mut vis_state.scratch_debris_orange_sig,
    );
    let board_sig = std::mem::take(&mut vis_state.scratch_debris_board_sig);
    let stripe_sig = std::mem::take(&mut vis_state.scratch_debris_stripe_sig);
    let orange_sig = std::mem::take(&mut vis_state.scratch_debris_orange_sig);

    sync_debris_slot(
        &mut commands,
        &mut meshes,
        &mut vis_query,
        &assets,
        &mut vis_state.debris_board_batch,
        &mut vis_state.last_debris_board_sig,
        &board_sig,
        &prop_world.chunks,
        DebrisMaterialSlot::Board,
    );
    sync_debris_slot(
        &mut commands,
        &mut meshes,
        &mut vis_query,
        &assets,
        &mut vis_state.debris_stripe_batch,
        &mut vis_state.last_debris_stripe_sig,
        &stripe_sig,
        &prop_world.chunks,
        DebrisMaterialSlot::Stripe,
    );
    sync_debris_slot(
        &mut commands,
        &mut meshes,
        &mut vis_query,
        &assets,
        &mut vis_state.debris_orange_batch,
        &mut vis_state.last_debris_orange_sig,
        &orange_sig,
        &prop_world.chunks,
        DebrisMaterialSlot::Orange,
    );

    vis_state.scratch_debris_board_sig = board_sig;
    vis_state.scratch_debris_stripe_sig = stripe_sig;
    vis_state.scratch_debris_orange_sig = orange_sig;
}

#[cfg(test)]
mod tests {
    use sim::PropState;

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
    fn debris_slot_maps_kinds_and_variants() {
        assert!(matches!(
            debris_slot_for_chunk(DebrisKind::BoardChunk, 0),
            DebrisMaterialSlot::Board
        ));
        assert!(matches!(
            debris_slot_for_chunk(DebrisKind::BoardChunk, 1),
            DebrisMaterialSlot::Stripe
        ));
        assert!(matches!(
            debris_slot_for_chunk(DebrisKind::FoamShard, 0),
            DebrisMaterialSlot::Board
        ));
        assert!(matches!(
            debris_slot_for_chunk(DebrisKind::FoamShard, 1),
            DebrisMaterialSlot::Stripe
        ));
        assert!(matches!(
            debris_slot_for_chunk(DebrisKind::FoamShard, 2),
            DebrisMaterialSlot::Orange
        ));
    }

    #[test]
    fn sync_system_is_noop_without_prop_resources() {
        let mut app = setup_sync_app();
        app.update();
        assert!(!app.world().contains_resource::<PropAssets>());
    }

    fn spawn_sample_props(app: &mut App) {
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
    }

    #[test]
    fn sync_system_updates_batched_props_and_debris_lifecycle() {
        let mut app = setup_sync_app();
        spawn_sample_props(&mut app);
        app.update();
        assert_eq!(
            app.world_mut().query::<&Mesh3d>().iter(app.world()).count(),
            6
        );

        // Break the board and spawn two debris chunks (stripe + orange).
        {
            let mut session = app.world_mut().resource_mut::<SimSessionResource>();
            let board = &mut session.0.props.props[0];
            board.state = PropState::Broken;
            board.post_lean = 0.7;
            board.post_lean_dir = Vec2::new(0.0, 1.0);
            session.0.props.chunks = vec![
                test_chunk(10, DebrisKind::BoardChunk, 1),
                test_chunk(11, DebrisKind::FoamShard, 2),
            ];
        }
        app.update();
        let world = app.world_mut();
        assert_eq!(world.query::<&Mesh3d>().iter(world).count(), 8);
        let state = world.resource::<PropVisualState>();
        let boards = state.boards_batch.as_ref().expect("boards batch");
        assert!(!boards.has_geometry);
        assert!(!state.board_stripes_batch.as_ref().expect("s").has_geometry);
        assert_eq!(
            *world.get::<Visibility>(boards.entity).expect("v"),
            Visibility::Hidden
        );
        assert!(state.debris_stripe_batch.as_ref().expect("sd").has_geometry);
        assert!(state.debris_orange_batch.as_ref().expect("od").has_geometry);

        // Advance stripe chunk into fade range and expire orange chunk.
        {
            let mut session = app.world_mut().resource_mut::<SimSessionResource>();
            let mut chunk10 = test_chunk(10, DebrisKind::BoardChunk, 1);
            chunk10.age = 1.7;
            session.0.props.chunks = vec![chunk10];
        }
        app.update();
        let world = app.world();
        let state = world.resource::<PropVisualState>();
        let stripe = state.debris_stripe_batch.as_ref().expect("sd");
        let orange = state.debris_orange_batch.as_ref().expect("od");
        assert!(stripe.has_geometry && !orange.has_geometry);
        let mesh = world
            .resource::<Assets<Mesh>>()
            .get(&stripe.mesh)
            .expect("m");
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(pos)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("missing positions");
        };
        let span_y = pos.iter().map(|p| p[1]).fold(f32::NEG_INFINITY, f32::max)
            - pos.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
        assert!((span_y - 0.34).abs() < 1e-4);

        // Session restart despawns debris batches and returns to 6 prop meshes.
        {
            let mut session = app.world_mut().resource_mut::<SimSessionResource>();
            session.0.props.generation += 1;
            session.0.props.chunks.clear();
        }
        app.update();
        let world = app.world_mut();
        assert_eq!(world.query::<&Mesh3d>().iter(world).count(), 6);
        let state = world.resource::<PropVisualState>();
        assert!(state.debris_stripe_batch.is_none());
        assert!(state.debris_orange_batch.is_none());
    }
}
