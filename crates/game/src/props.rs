use std::collections::HashMap;

use bevy::{light::NotShadowCaster, prelude::*};
use sim::{DebrisKind, PropKind, PropState, PropWorld};

use crate::SimSessionResource;

#[derive(Resource)]
pub struct PropAssets {
    pub board_mesh: Handle<Mesh>,
    pub board_stripe_mesh: Handle<Mesh>,
    pub post_mesh: Handle<Mesh>,
    pub bollard_base_mesh: Handle<Mesh>,
    pub bollard_body_mesh: Handle<Mesh>,
    pub bollard_ring_mesh: Handle<Mesh>,
    pub cone_body_mesh: Handle<Mesh>,
    pub cone_ring_mesh: Handle<Mesh>,
    pub board_chunk_mesh: Handle<Mesh>,
    pub foam_shard_mesh: Handle<Mesh>,
    pub board_mat: Handle<StandardMaterial>,
    pub stripe_mat: Handle<StandardMaterial>,
    pub post_mat: Handle<StandardMaterial>,
    pub rubber_base_mat: Handle<StandardMaterial>,
    pub bollard_orange_mat: Handle<StandardMaterial>,
    pub reflective_white_mat: Handle<StandardMaterial>,
}

#[derive(Component)]
pub struct TrackPropVisual {
    pub prop_id: u32,
}

#[derive(Component)]
pub struct TrackPropBaseVisual {
    pub prop_id: u32,
    pub kind: PropKind,
    pub spawn_pos: Vec3,
    pub spawn_yaw: f32,
}

#[derive(Component)]
pub struct DebrisChunkVisual {
    pub chunk_id: u32,
}

#[derive(Resource, Default)]
pub struct PropVisualState {
    pub chunk_entities: HashMap<u32, Entity>,
    pub last_generation: u32,
}

/// Spawns visual entities for all trackside braking boards and apex bollards/cones.
#[expect(
    clippy::too_many_lines,
    reason = "tech-debt: pre-existing oversized function; split in follow-up refactor"
)]
pub fn spawn_track_props(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    prop_world: &PropWorld,
) {
    let assets = PropAssets {
        board_mesh: meshes.add(Cuboid::new(0.32, 0.88, 1.75)),
        board_stripe_mesh: meshes.add(Cuboid::new(0.36, 0.14, 1.76)),
        post_mesh: meshes.add(Cuboid::new(0.18, 1.50, 0.18)),
        bollard_base_mesh: meshes.add(Cylinder::new(0.24, 0.08).mesh().resolution(10)),
        bollard_body_mesh: meshes.add(Cylinder::new(0.11, 0.72).mesh().resolution(10)),
        bollard_ring_mesh: meshes.add(Cylinder::new(0.116, 0.16).mesh().resolution(10)),
        cone_body_mesh: meshes.add(Cone::new(0.20, 0.72).mesh().resolution(10)),
        cone_ring_mesh: meshes.add(Cylinder::new(0.14, 0.15).mesh().resolution(10)),
        board_chunk_mesh: meshes.add(Cuboid::new(0.32, 0.68, 0.56)),
        foam_shard_mesh: meshes.add(Cuboid::new(0.16, 0.10, 0.16)),
        board_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(0.95, 0.95, 0.96),
            emissive: LinearRgba::rgb(0.35, 0.35, 0.38),
            perceptual_roughness: 0.4,
            ..default()
        }),
        stripe_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(0.92, 0.14, 0.14),
            emissive: LinearRgba::rgb(1.4, 0.12, 0.12),
            ..default()
        }),
        post_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(0.16, 0.18, 0.22),
            metallic: 0.6,
            perceptual_roughness: 0.45,
            ..default()
        }),
        rubber_base_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(0.08, 0.09, 0.10),
            perceptual_roughness: 0.88,
            ..default()
        }),
        bollard_orange_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(0.98, 0.34, 0.06),
            emissive: LinearRgba::rgb(1.1, 0.28, 0.04),
            perceptual_roughness: 0.35,
            ..default()
        }),
        reflective_white_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(0.95, 0.96, 0.98),
            emissive: LinearRgba::rgb(1.2, 1.3, 1.4),
            perceptual_roughness: 0.28,
            ..default()
        }),
    };

    for prop in &prop_world.props {
        let base_pos = Vec3::new(prop.spawn_pos.x, prop.spawn_y, prop.spawn_pos.y);
        let base_rot = Quat::from_rotation_y(prop.spawn_yaw);

        match prop.kind {
            PropKind::BrakeBoard => {
                // Planted metal post (leans/shortens when knocked or broken).
                commands.spawn((
                    TrackPropBaseVisual {
                        prop_id: prop.id,
                        kind: PropKind::BrakeBoard,
                        spawn_pos: base_pos,
                        spawn_yaw: prop.spawn_yaw,
                    },
                    Mesh3d(assets.post_mesh.clone()),
                    MeshMaterial3d(assets.post_mat.clone()),
                    Transform::from_translation(base_pos + Vec3::new(0.0, 0.75, 0.0))
                        .with_rotation(base_rot),
                ));

                // Knockable / breakable foam board + 1/2/3 distance stripe bars.
                let stripe_offsets: &[f32] = match prop.variant {
                    0 => &[0.20],
                    1 => &[0.24, 0.0],
                    _ => &[0.26, 0.04, -0.18],
                };
                commands
                    .spawn((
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
            PropKind::ApexBollard => {
                // Weighted rubber base stays planted on the ground.
                commands.spawn((
                    TrackPropBaseVisual {
                        prop_id: prop.id,
                        kind: PropKind::ApexBollard,
                        spawn_pos: base_pos,
                        spawn_yaw: prop.spawn_yaw,
                    },
                    Mesh3d(assets.bollard_base_mesh.clone()),
                    MeshMaterial3d(assets.rubber_base_mat.clone()),
                    Transform::from_translation(base_pos + Vec3::new(0.0, 0.04, 0.0))
                        .with_rotation(base_rot),
                ));

                let (body_mesh, ring_mesh, ring_y) = if prop.variant == 0 {
                    (
                        assets.bollard_body_mesh.clone(),
                        assets.bollard_ring_mesh.clone(),
                        0.14,
                    )
                } else {
                    (
                        assets.cone_body_mesh.clone(),
                        assets.cone_ring_mesh.clone(),
                        0.02,
                    )
                };

                commands
                    .spawn((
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
        }
    }

    commands.insert_resource(assets);
    commands.insert_resource(PropVisualState {
        chunk_entities: HashMap::new(),
        last_generation: prop_world.generation,
    });
}

#[expect(
    clippy::too_many_lines,
    reason = "tech-debt: pre-existing oversized function; split in follow-up refactor"
)]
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
    if vis_state.last_generation != prop_world.generation {
        for (_, entity) in vis_state.chunk_entities.drain() {
            commands.entity(entity).despawn();
        }
        vis_state.last_generation = prop_world.generation;
    }

    // 1. Sync prop bodies.
    for (visual, mut tf, mut vis) in &mut prop_query {
        let Some(prop) = prop_world.props.iter().find(|p| p.id == visual.prop_id) else {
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

    // 2. Sync planted posts & rubber bases.
    for (base, mut tf) in &mut base_query {
        let Some(prop) = prop_world.props.iter().find(|p| p.id == base.prop_id) else {
            continue;
        };
        if base.kind == PropKind::BrakeBoard {
            let base_rot = Quat::from_rotation_y(base.spawn_yaw);
            if prop.post_lean > 0.01 && prop.post_lean_dir.length_squared() > 1e-4 {
                let lean_axis =
                    Vec3::new(-prop.post_lean_dir.y, 0.0, prop.post_lean_dir.x).normalize_or_zero();
                let lean_rot = Quat::from_axis_angle(lean_axis, prop.post_lean * 0.55);
                let stub_scale = if prop.state == PropState::Broken {
                    0.48
                } else {
                    0.85
                };
                tf.scale = Vec3::new(1.0, stub_scale, 1.0);
                tf.rotation = lean_rot * base_rot;
                let pivot = base.spawn_pos;
                let up_off = lean_rot * Vec3::new(0.0, 0.75 * stub_scale, 0.0);
                tf.translation = pivot + up_off;
            } else {
                tf.scale = Vec3::ONE;
                tf.rotation = base_rot;
                tf.translation = base.spawn_pos + Vec3::new(0.0, 0.75, 0.0);
            }
        }
    }

    // 3. Despawn expired/evicted chunks.
    let active_ids: HashMap<u32, usize> = prop_world
        .chunks
        .iter()
        .enumerate()
        .map(|(i, c)| (c.id, i))
        .collect();

    vis_state.chunk_entities.retain(|chunk_id, entity| {
        if active_ids.contains_key(chunk_id) {
            true
        } else {
            commands.entity(*entity).despawn();
            false
        }
    });

    // 4. Update existing chunk transforms & fade-out scale.
    for (visual, mut tf) in &mut chunk_query {
        let Some(&idx) = active_ids.get(&visual.chunk_id) else {
            continue;
        };
        let chunk = &prop_world.chunks[idx];
        tf.translation = chunk.pos;
        tf.rotation = chunk.rot;
        if let Some(max_age) = chunk.max_age {
            let frac = (chunk.age / max_age).clamp(0.0, 1.0);
            let scale = if frac > 0.70 {
                ((1.0 - frac) / 0.30).clamp(0.05, 1.0)
            } else {
                1.0
            };
            tf.scale = Vec3::splat(scale);
        } else {
            tf.scale = Vec3::ONE;
        }
    }

    // 5. Spawn newly created chunks.
    for chunk in &prop_world.chunks {
        if vis_state.chunk_entities.contains_key(&chunk.id) {
            continue;
        }
        let (mesh, mat) = match chunk.kind {
            DebrisKind::BoardChunk => {
                let m = if chunk.color_variant == 1 {
                    assets.stripe_mat.clone()
                } else {
                    assets.board_mat.clone()
                };
                (assets.board_chunk_mesh.clone(), m)
            }
            DebrisKind::FoamShard => {
                let m = match chunk.color_variant {
                    1 => assets.stripe_mat.clone(),
                    2 => assets.bollard_orange_mat.clone(),
                    _ => assets.board_mat.clone(),
                };
                (assets.foam_shard_mesh.clone(), m)
            }
        };
        let entity = commands
            .spawn((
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
