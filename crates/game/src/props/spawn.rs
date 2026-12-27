//! Batched `Bevy` entity spawners for trackside braking boards and apex bollards.

use bevy::{camera::visibility::NoFrustumCulling, prelude::*};
use sim::{PropKind, PropState, PropWorld, TrackProp};

use super::{
    BOLLARD_BASE_Y_OFFSET, BOLLARD_RING_Y_OFFSET, CONE_RING_Y_OFFSET, POST_HALF_HEIGHT, PostSig,
    PropAssets, PropBodySig, PropVisualState,
    batch::{PropBatchBuffers, PropMeshBatch, build_static_prop_mesh},
    brake_board_stripe_offsets,
};

const MIN_POST_LEAN: f32 = 0.01;
const MIN_LEAN_DIR_LEN_SQ: f32 = 1e-4;
const POST_LEAN_ANGLE_SCALE: f32 = 0.55;
const BROKEN_POST_STUB_SCALE: f32 = 0.48;
const KNOCKED_POST_STUB_SCALE: f32 = 0.85;

pub(super) fn brake_board_post_transform(prop: &TrackProp) -> Transform {
    let base_pos = Vec3::new(prop.spawn_pos.x, prop.spawn_y, prop.spawn_pos.y);
    let base_rot = Quat::from_rotation_y(prop.spawn_yaw);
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
        Transform::from_translation(base_pos + up_off)
            .with_rotation(lean_rot * base_rot)
            .with_scale(Vec3::new(1.0, stub_scale, 1.0))
    } else {
        Transform::from_translation(base_pos + Vec3::new(0.0, POST_HALF_HEIGHT, 0.0))
            .with_rotation(base_rot)
            .with_scale(Vec3::ONE)
    }
}

pub(super) fn bollard_body_spec(assets: &PropAssets, variant: u8) -> (&Mesh, &Mesh, f32) {
    if variant == 0 {
        (
            &assets.bollard_body_mesh,
            &assets.bollard_ring_mesh,
            BOLLARD_RING_Y_OFFSET,
        )
    } else {
        (
            &assets.cone_body_mesh,
            &assets.cone_ring_mesh,
            CONE_RING_Y_OFFSET,
        )
    }
}

pub(super) fn fill_posts_batch(
    bufs: &mut PropBatchBuffers,
    assets: &PropAssets,
    props: &[TrackProp],
) {
    for prop in props {
        if prop.kind == PropKind::BrakeBoard {
            bufs.append_mesh(&assets.post_mesh, brake_board_post_transform(prop));
        }
    }
}

pub(super) fn fill_boards_batch(
    bufs: &mut PropBatchBuffers,
    assets: &PropAssets,
    props: &[TrackProp],
) {
    for prop in props {
        if prop.kind != PropKind::BrakeBoard || prop.state == PropState::Broken {
            continue;
        }
        bufs.append_mesh(
            &assets.board_mesh,
            Transform::from_translation(prop.pos).with_rotation(prop.rot),
        );
    }
}

pub(super) fn fill_board_stripes_batch(
    bufs: &mut PropBatchBuffers,
    assets: &PropAssets,
    props: &[TrackProp],
) {
    for prop in props {
        if prop.kind != PropKind::BrakeBoard || prop.state == PropState::Broken {
            continue;
        }
        let board_tf = Transform::from_translation(prop.pos).with_rotation(prop.rot);
        for &y_off in brake_board_stripe_offsets(prop.variant) {
            bufs.append_mesh(
                &assets.board_stripe_mesh,
                board_tf * Transform::from_xyz(0.0, y_off, 0.0),
            );
        }
    }
}

pub(super) fn fill_bollard_bodies_batch(
    bufs: &mut PropBatchBuffers,
    assets: &PropAssets,
    props: &[TrackProp],
) {
    for prop in props {
        if prop.kind != PropKind::ApexBollard || prop.state == PropState::Broken {
            continue;
        }
        let (body_mesh, _, _) = bollard_body_spec(assets, prop.variant);
        bufs.append_mesh(
            body_mesh,
            Transform::from_translation(prop.pos).with_rotation(prop.rot),
        );
    }
}

pub(super) fn fill_bollard_rings_batch(
    bufs: &mut PropBatchBuffers,
    assets: &PropAssets,
    props: &[TrackProp],
) {
    for prop in props {
        if prop.kind != PropKind::ApexBollard || prop.state == PropState::Broken {
            continue;
        }
        let (_, ring_mesh, ring_y) = bollard_body_spec(assets, prop.variant);
        let body_tf = Transform::from_translation(prop.pos).with_rotation(prop.rot);
        bufs.append_mesh(ring_mesh, body_tf * Transform::from_xyz(0.0, ring_y, 0.0));
    }
}

pub(super) fn collect_posts_sig(props: &[TrackProp], out: &mut Vec<PostSig>) {
    out.clear();
    for prop in props {
        if prop.kind == PropKind::BrakeBoard {
            out.push(PostSig {
                prop_id: prop.id,
                broken: prop.state == PropState::Broken,
                lean_bits: prop.post_lean.to_bits(),
                dir_x_bits: prop.post_lean_dir.x.to_bits(),
                dir_y_bits: prop.post_lean_dir.y.to_bits(),
            });
        }
    }
}

pub(super) fn collect_bodies_sig(props: &[TrackProp], kind: PropKind, out: &mut Vec<PropBodySig>) {
    out.clear();
    for prop in props {
        if prop.kind == kind {
            out.push(PropBodySig::from_prop(
                prop.id, prop.state, prop.pos, prop.rot,
            ));
        }
    }
}

/// Spawns batched visual entities for all trackside braking boards and apex bollards/cones.
pub fn spawn_track_props(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    prop_world: &PropWorld,
) {
    let assets = PropAssets::build(materials);
    let has_boards = prop_world
        .props
        .iter()
        .any(|p| p.kind == PropKind::BrakeBoard);
    let base_parts: Vec<(&Mesh, Transform)> = prop_world
        .props
        .iter()
        .filter(|p| p.kind == PropKind::ApexBollard)
        .map(|p| {
            let base_pos = Vec3::new(
                p.spawn_pos.x,
                p.spawn_y + BOLLARD_BASE_Y_OFFSET,
                p.spawn_pos.y,
            );
            let base_rot = Quat::from_rotation_y(p.spawn_yaw);
            (
                &assets.bollard_base_mesh,
                Transform::from_translation(base_pos).with_rotation(base_rot),
            )
        })
        .collect();

    if let Some(base_mesh) = build_static_prop_mesh(&base_parts) {
        commands.spawn((
            crate::TrackSceneEntity,
            crate::perf::PerfCategory::Props,
            Mesh3d(meshes.add(base_mesh)),
            MeshMaterial3d(assets.rubber_base_mat.clone()),
            Transform::default(),
            NoFrustumCulling,
        ));
    }

    let mut vis_state = PropVisualState {
        last_generation: prop_world.generation,
        ..default()
    };

    if has_boards {
        vis_state.posts_batch = Some(PropMeshBatch::spawn(
            commands,
            meshes,
            assets.post_mat.clone(),
            true,
            |bufs| fill_posts_batch(bufs, &assets, &prop_world.props),
        ));
        vis_state.boards_batch = Some(PropMeshBatch::spawn(
            commands,
            meshes,
            assets.board_mat.clone(),
            true,
            |bufs| fill_boards_batch(bufs, &assets, &prop_world.props),
        ));
        vis_state.board_stripes_batch = Some(PropMeshBatch::spawn(
            commands,
            meshes,
            assets.stripe_mat.clone(),
            false,
            |bufs| fill_board_stripes_batch(bufs, &assets, &prop_world.props),
        ));
        collect_posts_sig(&prop_world.props, &mut vis_state.last_posts_sig);
        collect_bodies_sig(
            &prop_world.props,
            PropKind::BrakeBoard,
            &mut vis_state.last_boards_sig,
        );
    }

    if !base_parts.is_empty() {
        vis_state.bollard_bodies_batch = Some(PropMeshBatch::spawn(
            commands,
            meshes,
            assets.bollard_orange_mat.clone(),
            true,
            |bufs| fill_bollard_bodies_batch(bufs, &assets, &prop_world.props),
        ));
        vis_state.bollard_rings_batch = Some(PropMeshBatch::spawn(
            commands,
            meshes,
            assets.reflective_white_mat.clone(),
            false,
            |bufs| fill_bollard_rings_batch(bufs, &assets, &prop_world.props),
        ));
        collect_bodies_sig(
            &prop_world.props,
            PropKind::ApexBollard,
            &mut vis_state.last_bollards_sig,
        );
    }

    commands.insert_resource(assets);
    commands.insert_resource(vis_state);
}

#[cfg(test)]
mod tests {
    use bevy::light::NotShadowCaster;

    use super::*;

    fn sample_prop(id: u32, kind: PropKind, variant: u8) -> TrackProp {
        TrackProp {
            id,
            kind,
            state: PropState::Intact,
            variant,
            spawn_pos: Vec2::new(id as f32 * 5.0, -3.0),
            spawn_y: 0.5,
            spawn_yaw: 0.4,
            pos: Vec3::new(id as f32 * 5.0, 1.85, -3.0),
            vel: Vec3::ZERO,
            rot: Quat::from_rotation_y(0.4),
            ang_vel: Vec3::ZERO,
            radius: 0.5,
            half_height: 0.44,
            mass: 4.0,
            sleeping: true,
            post_lean: 0.0,
            post_lean_dir: Vec2::ZERO,
        }
    }

    #[test]
    fn brake_board_stripe_offsets_match_variants() {
        assert_eq!(brake_board_stripe_offsets(0), &[0.20]);
        assert_eq!(brake_board_stripe_offsets(1), &[0.24, 0.0]);
        assert_eq!(brake_board_stripe_offsets(2), &[0.26, 0.04, -0.18]);
        assert_eq!(brake_board_stripe_offsets(9), &[0.26, 0.04, -0.18]);
    }

    #[test]
    fn bollard_body_spec_selects_bollard_or_cone() {
        let mut materials = Assets::<StandardMaterial>::default();
        let assets = PropAssets::build(&mut materials);

        let (body0, ring0, y0) = bollard_body_spec(&assets, 0);
        assert_eq!(
            body0.count_vertices(),
            assets.bollard_body_mesh.count_vertices()
        );
        assert_eq!(
            ring0.count_vertices(),
            assets.bollard_ring_mesh.count_vertices()
        );
        assert!((y0 - BOLLARD_RING_Y_OFFSET).abs() < f32::EPSILON);

        let (body1, ring1, y1) = bollard_body_spec(&assets, 1);
        assert_eq!(
            body1.count_vertices(),
            assets.cone_body_mesh.count_vertices()
        );
        assert_eq!(
            ring1.count_vertices(),
            assets.cone_ring_mesh.count_vertices()
        );
        assert!((y1 - CONE_RING_Y_OFFSET).abs() < f32::EPSILON);
    }

    #[test]
    fn spawn_track_props_batches_boards_stripes_bollards_and_bases_into_six_meshes() {
        let mut app = App::new();
        app.insert_resource(Assets::<Mesh>::default());
        app.insert_resource(Assets::<StandardMaterial>::default());

        let mut prop_world = PropWorld::for_track(&sim::Track::stuttgart_cup_ring());
        prop_world.generation = 3;
        prop_world.props = vec![
            sample_prop(1, PropKind::BrakeBoard, 0),
            sample_prop(2, PropKind::BrakeBoard, 1),
            sample_prop(3, PropKind::BrakeBoard, 2),
            sample_prop(4, PropKind::ApexBollard, 0),
            sample_prop(5, PropKind::ApexBollard, 1),
        ];

        {
            let world = app.world_mut();
            world.resource_scope(|world, mut meshes: Mut<Assets<Mesh>>| {
                world.resource_scope(|world, mut materials: Mut<Assets<StandardMaterial>>| {
                    let mut commands = world.commands();
                    spawn_track_props(&mut commands, &mut meshes, &mut materials, &prop_world);
                });
            });
            app.update();
        }

        let world = app.world_mut();
        assert!(world.contains_resource::<PropAssets>());
        let state = world.resource::<PropVisualState>();
        assert_eq!(state.last_generation, 3);
        assert_eq!(state.last_posts_sig.len(), 3);
        assert_eq!(state.last_boards_sig.len(), 3);
        assert_eq!(state.last_bollards_sig.len(), 2);

        let mesh_count = world.query::<&Mesh3d>().iter(world).count();
        let unshadowed = world.query::<&NotShadowCaster>().iter(world).count();
        assert_eq!(mesh_count, 6);
        assert_eq!(unshadowed, 2);

        let mesh_ids: Vec<_> = world
            .query::<&Mesh3d>()
            .iter(world)
            .map(|m| m.0.id())
            .collect();
        let meshes = world.resource::<Assets<Mesh>>();
        let total_verts: usize = mesh_ids
            .iter()
            .map(|id| meshes.get(*id).expect("mesh").count_vertices())
            .sum();
        // 3 boards + 3 posts + 6 stripes = 12 cuboids (288 verts) + 2 bases + 1 bollard + 1 cone + 2 rings.
        let expected_verts = 12 * 24
            + 2 * world
                .resource::<PropAssets>()
                .bollard_base_mesh
                .count_vertices()
            + world
                .resource::<PropAssets>()
                .bollard_body_mesh
                .count_vertices()
            + world
                .resource::<PropAssets>()
                .cone_body_mesh
                .count_vertices()
            + world
                .resource::<PropAssets>()
                .bollard_ring_mesh
                .count_vertices()
            + world
                .resource::<PropAssets>()
                .cone_ring_mesh
                .count_vertices();
        assert_eq!(total_verts, expected_verts);
    }

    #[test]
    fn brake_board_post_transform_handles_upright_knocked_and_broken() {
        let mut prop = sample_prop(1, PropKind::BrakeBoard, 0);
        let upright = brake_board_post_transform(&prop);
        assert_eq!(upright.scale, Vec3::ONE);
        assert!(
            (upright.translation
                - Vec3::new(
                    prop.spawn_pos.x,
                    prop.spawn_y + POST_HALF_HEIGHT,
                    prop.spawn_pos.y
                ))
            .length()
                < 1e-5
        );

        prop.state = PropState::Knocked;
        prop.post_lean = 0.8;
        prop.post_lean_dir = Vec2::new(1.0, 0.0);
        let knocked = brake_board_post_transform(&prop);
        assert!((knocked.scale.y - KNOCKED_POST_STUB_SCALE).abs() < 1e-5);
        assert!(knocked.translation.y < upright.translation.y);

        prop.state = PropState::Broken;
        let broken = brake_board_post_transform(&prop);
        assert!((broken.scale.y - BROKEN_POST_STUB_SCALE).abs() < 1e-5);
        assert!(broken.translation.y < knocked.translation.y);
    }
}
