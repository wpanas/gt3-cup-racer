//! `Bevy` entity spawners for trackside braking boards and apex bollards.

use std::collections::HashMap;

use bevy::{light::NotShadowCaster, prelude::*};
use sim::{PropKind, PropWorld, TrackProp};

use super::{POST_HALF_HEIGHT, PropAssets, PropVisualState, TrackPropBaseVisual, TrackPropVisual};

const STRIPE_OFFSETS_50M: &[f32] = &[0.20];
const STRIPE_OFFSETS_100M: &[f32] = &[0.24, 0.0];
const STRIPE_OFFSETS_150M: &[f32] = &[0.26, 0.04, -0.18];

const BOLLARD_BASE_Y_OFFSET: f32 = 0.04;
const BOLLARD_RING_Y_OFFSET: f32 = 0.14;
const CONE_RING_Y_OFFSET: f32 = 0.02;

fn brake_board_stripe_offsets(variant: u8) -> &'static [f32] {
    match variant {
        0 => STRIPE_OFFSETS_50M,
        1 => STRIPE_OFFSETS_100M,
        _ => STRIPE_OFFSETS_150M,
    }
}

fn bollard_body_spec(assets: &PropAssets, variant: u8) -> (Handle<Mesh>, Handle<Mesh>, f32) {
    if variant == 0 {
        (
            assets.bollard_body_mesh.clone(),
            assets.bollard_ring_mesh.clone(),
            BOLLARD_RING_Y_OFFSET,
        )
    } else {
        (
            assets.cone_body_mesh.clone(),
            assets.cone_ring_mesh.clone(),
            CONE_RING_Y_OFFSET,
        )
    }
}

fn spawn_brake_board(
    commands: &mut Commands,
    assets: &PropAssets,
    prop: &TrackProp,
    base_pos: Vec3,
    base_rot: Quat,
) {
    // Planted metal post (leans/shortens when knocked or broken).
    commands.spawn((
        crate::TrackSceneEntity,
        crate::perf::PerfCategory::Props,
        TrackPropBaseVisual {
            prop_id: prop.id,
            kind: PropKind::BrakeBoard,
            spawn_pos: base_pos,
            spawn_yaw: prop.spawn_yaw,
        },
        Mesh3d(assets.post_mesh.clone()),
        MeshMaterial3d(assets.post_mat.clone()),
        Transform::from_translation(base_pos + Vec3::new(0.0, POST_HALF_HEIGHT, 0.0))
            .with_rotation(base_rot),
    ));

    // Knockable / breakable foam board + 1/2/3 distance stripe bars.
    let stripe_offsets = brake_board_stripe_offsets(prop.variant);
    commands
        .spawn((
            crate::TrackSceneEntity,
            crate::perf::PerfCategory::Props,
            TrackPropVisual { prop_id: prop.id },
            Mesh3d(assets.board_mesh.clone()),
            MeshMaterial3d(assets.board_mat.clone()),
            Transform::from_translation(prop.pos).with_rotation(prop.rot),
            Visibility::Visible,
        ))
        .with_children(|parent| {
            for &y_off in stripe_offsets {
                parent.spawn((
                    Mesh3d(assets.board_stripe_mesh.clone()),
                    MeshMaterial3d(assets.stripe_mat.clone()),
                    Transform::from_xyz(0.0, y_off, 0.0),
                    NotShadowCaster,
                ));
            }
        });
}

fn spawn_apex_bollard(
    commands: &mut Commands,
    assets: &PropAssets,
    prop: &TrackProp,
    base_pos: Vec3,
    base_rot: Quat,
) {
    // Weighted rubber base stays planted on the ground.
    commands.spawn((
        crate::TrackSceneEntity,
        crate::perf::PerfCategory::Props,
        TrackPropBaseVisual {
            prop_id: prop.id,
            kind: PropKind::ApexBollard,
            spawn_pos: base_pos,
            spawn_yaw: prop.spawn_yaw,
        },
        Mesh3d(assets.bollard_base_mesh.clone()),
        MeshMaterial3d(assets.rubber_base_mat.clone()),
        Transform::from_translation(base_pos + Vec3::new(0.0, BOLLARD_BASE_Y_OFFSET, 0.0))
            .with_rotation(base_rot),
    ));

    let (body_mesh, ring_mesh, ring_y) = bollard_body_spec(assets, prop.variant);
    commands
        .spawn((
            crate::TrackSceneEntity,
            crate::perf::PerfCategory::Props,
            TrackPropVisual { prop_id: prop.id },
            Mesh3d(body_mesh),
            MeshMaterial3d(assets.bollard_orange_mat.clone()),
            Transform::from_translation(prop.pos).with_rotation(prop.rot),
            Visibility::Visible,
        ))
        .with_children(|parent| {
            parent.spawn((
                Mesh3d(ring_mesh),
                MeshMaterial3d(assets.reflective_white_mat.clone()),
                Transform::from_xyz(0.0, ring_y, 0.0),
                NotShadowCaster,
            ));
        });
}

/// Spawns visual entities for all trackside braking boards and apex bollards/cones.
pub fn spawn_track_props(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    prop_world: &PropWorld,
) {
    let assets = PropAssets::build(meshes, materials);

    for prop in &prop_world.props {
        let base_pos = Vec3::new(prop.spawn_pos.x, prop.spawn_y, prop.spawn_pos.y);
        let base_rot = Quat::from_rotation_y(prop.spawn_yaw);

        match prop.kind {
            PropKind::BrakeBoard => spawn_brake_board(commands, &assets, prop, base_pos, base_rot),
            PropKind::ApexBollard => {
                spawn_apex_bollard(commands, &assets, prop, base_pos, base_rot);
            }
        }
    }

    commands.insert_resource(assets);
    commands.insert_resource(PropVisualState {
        chunk_entities: HashMap::new(),
        last_generation: prop_world.generation,
    });
}

#[cfg(test)]
mod tests {
    use sim::PropState;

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
        let mut meshes = Assets::<Mesh>::default();
        let mut materials = Assets::<StandardMaterial>::default();
        let assets = PropAssets::build(&mut meshes, &mut materials);

        let (body0, ring0, y0) = bollard_body_spec(&assets, 0);
        assert_eq!(body0.id(), assets.bollard_body_mesh.id());
        assert_eq!(ring0.id(), assets.bollard_ring_mesh.id());
        assert!((y0 - BOLLARD_RING_Y_OFFSET).abs() < f32::EPSILON);

        let (body1, ring1, y1) = bollard_body_spec(&assets, 1);
        assert_eq!(body1.id(), assets.cone_body_mesh.id());
        assert_eq!(ring1.id(), assets.cone_ring_mesh.id());
        assert!((y1 - CONE_RING_Y_OFFSET).abs() < f32::EPSILON);
    }

    #[test]
    fn spawn_track_props_populates_entities_and_resources() {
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
        let vis_state = world.get_resource::<PropVisualState>();
        assert!(vis_state.is_some());
        if let Some(state) = vis_state {
            assert_eq!(state.last_generation, 3);
            assert!(state.chunk_entities.is_empty());
        }

        let body_count = world.query::<&TrackPropVisual>().iter(world).count();
        let base_count = world.query::<&TrackPropBaseVisual>().iter(world).count();
        let child_count = world.query::<&NotShadowCaster>().iter(world).count();
        assert_eq!(body_count, 5);
        assert_eq!(base_count, 5);
        // 1 + 2 + 3 brake board stripes + 1 + 1 bollard/cone rings = 8 child meshes
        assert_eq!(child_count, 8);
    }
}
