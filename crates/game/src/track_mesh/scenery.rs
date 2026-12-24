//! Floodlight towers, conforming light pools, marshal panels, and corner chevrons.

use bevy::{
    asset::RenderAssetUsages,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use sim::Track;

use super::ribbon::merge_transformed_meshes;
use crate::textures;

/// Builds a subdivided `18 × 18` floodlight pool mesh centered at `center_xz` that conforms
/// to the 3D road and shoulder elevation so it never slices through hills, crests, or banking.
pub(super) fn build_conforming_light_pool_mesh(track: &Track, center_xz: Vec2) -> Mesh {
    let grid_n = 18usize;
    let half_span = 19.0f32;
    let verts_per_row = grid_n + 1;
    let mut positions = Vec::with_capacity(verts_per_row * verts_per_row);
    let mut normals = Vec::with_capacity(verts_per_row * verts_per_row);
    let mut uvs = Vec::with_capacity(verts_per_row * verts_per_row);
    let mut indices = Vec::with_capacity(grid_n * grid_n * 6);

    for gz in 0..=grid_n {
        let vz = gz as f32 / grid_n as f32;
        let dz = (vz * 2.0 - 1.0) * half_span;
        for gx in 0..=grid_n {
            let ux = gx as f32 / grid_n as f32;
            let dx = (ux * 2.0 - 1.0) * half_span;
            let wp = Vec2::new(center_xz.x + dx, center_xz.y + dz);
            let proj = track.project_point(wp);
            let y = if proj.lateral.abs() <= proj.barrier_offset + 3.5 {
                proj.elevation + 0.045
            } else {
                track.terrain_height_at(wp) + 0.045
            };
            positions.push([wp.x, y, wp.y]);
            normals.push([0.0, 1.0, 0.0]);
            uvs.push([ux, vz]);
        }
    }

    for gz in 0..grid_n {
        for gx in 0..grid_n {
            let i00 = (gz * verts_per_row + gx) as u32;
            let i10 = i00 + 1;
            let i01 = i00 + verts_per_row as u32;
            let i11 = i01 + 1;
            indices.extend([i00, i01, i10, i10, i01, i11]);
        }
    }

    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices))
}

struct TowerProtos {
    mast: Mesh,
    arm: Mesh,
    head: Mesh,
    face: Mesh,
    top_glow: Mesh,
}

fn append_tower_parts<'a>(
    protos: &'a TowerProtos,
    base_tf: Transform,
    inward_z: f32,
    steel_parts: &mut Vec<(&'a Mesh, Transform)>,
    face_parts: &mut Vec<(&'a Mesh, Transform)>,
) {
    steel_parts.push((&protos.mast, base_tf * Transform::from_xyz(0.0, 6.1, 0.0)));
    steel_parts.push((
        &protos.arm,
        base_tf * Transform::from_xyz(0.0, 12.1, inward_z * 1.6),
    ));
    steel_parts.push((
        &protos.head,
        base_tf
            * Transform::from_xyz(0.0, 12.15, inward_z * 3.4)
                .with_rotation(Quat::from_rotation_x(inward_z * 0.48)),
    ));
    face_parts.push((
        &protos.face,
        base_tf
            * Transform::from_xyz(0.0, 12.0, inward_z * 3.68)
                .with_rotation(Quat::from_rotation_x(inward_z * 0.48)),
    ));
    face_parts.push((
        &protos.top_glow,
        base_tf
            * Transform::from_xyz(0.0, 12.36, inward_z * 3.42)
                .with_rotation(Quat::from_rotation_x(inward_z * 0.48)),
    ));
}

/// Spawns stadium floodlight towers and, when `profile.floodlights_enabled` is true,
fn spawn_floodlight_emitter(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    track: &Track,
    sample: &sim::TrackSample,
    side: f32,
    point_intensity: f32,
    pool_mat: &Handle<StandardMaterial>,
) {
    let light_lat = side * (sample.half_width * 0.45);
    let light_pos = sample.pos + sample.normal * light_lat;
    let light_ground_y = sample.surface_height_at_lateral(light_lat, track.curb_width);
    commands.spawn((
        crate::TrackSceneEntity,
        PointLight {
            color: Color::srgb(1.0, 0.94, 0.84),
            intensity: point_intensity,
            range: 56.0,
            radius: 1.6,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_xyz(light_pos.x, light_ground_y + 10.5, light_pos.y),
    ));
    commands.spawn((
        crate::TrackSceneEntity,
        Mesh3d(meshes.add(build_conforming_light_pool_mesh(track, light_pos))),
        MeshMaterial3d(pool_mat.clone()),
        NotShadowCaster,
    ));
}

/// point lights and conforming ground light pools.
pub(super) fn spawn_floodlight_towers(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    track: &Track,
    profile: &crate::atmosphere::AtmosphereProfile,
) {
    let n = track.samples.len();
    if n == 0 {
        return;
    }

    let pool_mat = profile.floodlights_enabled.then(|| {
        let pool_tex = images.add(textures::generate_light_pool_texture(64));
        materials.add(StandardMaterial {
            base_color: Color::srgba(1.0, 0.94, 0.84, 0.14),
            base_color_texture: Some(pool_tex),
            unlit: true,
            alpha_mode: AlphaMode::Add,
            cull_mode: None,
            ..default()
        })
    });
    let steel_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.18, 0.20, 0.25),
        metallic: 0.72,
        perceptual_roughness: 0.36,
        ..default()
    });
    let lamp_face_mat = if profile.floodlights_enabled {
        materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.98, 0.92),
            emissive: LinearRgba::rgb(13.0, 12.2, 10.5),
            ..default()
        })
    } else {
        materials.add(StandardMaterial {
            base_color: Color::srgb(0.12, 0.14, 0.17),
            metallic: 0.25,
            perceptual_roughness: 0.22,
            ..default()
        })
    };

    let protos = TowerProtos {
        mast: Mesh::from(Cuboid::new(0.38, 12.2, 0.38)),
        arm: Mesh::from(Cuboid::new(0.30, 0.30, 3.8)),
        head: Mesh::from(Cuboid::new(3.4, 0.48, 0.72)),
        face: Mesh::from(Cuboid::new(3.1, 0.36, 0.24)),
        top_glow: Mesh::from(Cuboid::new(3.1, 0.14, 0.48)),
    };
    let mut steel_parts = Vec::new();
    let mut face_parts = Vec::new();

    let tower_count = 10usize;
    let point_intensity = if cfg!(target_arch = "wasm32") {
        6_200_000.0
    } else {
        1_850_000.0
    };

    for t_idx in 0..tower_count {
        let sample = &track.samples[(t_idx * n) / tower_count];
        let side = if sample.curvature.abs() > 0.006 {
            -sample.curvature.signum()
        } else if t_idx % 2 == 0 {
            -1.0
        } else {
            1.0
        };
        let tower_dist = sample.barrier_offset_for_side(side) + 2.4;
        let tower_pos = sample.pos + sample.normal * (side * tower_dist);
        let proj = track.project_point(tower_pos);
        if proj.lateral.abs() < proj.barrier_offset + 1.4 {
            continue;
        }

        let angle = (-sample.tangent.y).atan2(sample.tangent.x);
        let tower_y = track.terrain_height_at(tower_pos) - 0.3;
        let base_tf = Transform::from_xyz(tower_pos.x, tower_y, tower_pos.y)
            .with_rotation(Quat::from_rotation_y(angle));
        append_tower_parts(&protos, base_tf, -side, &mut steel_parts, &mut face_parts);

        if let Some(pool_mat) = &pool_mat {
            spawn_floodlight_emitter(
                commands,
                meshes,
                track,
                sample,
                side,
                point_intensity,
                pool_mat,
            );
        }
    }

    if let Some(mesh) = merge_transformed_meshes(&steel_parts) {
        commands.spawn((
            crate::TrackSceneEntity,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(steel_mat),
        ));
    }
    if let Some(mesh) = merge_transformed_meshes(&face_parts) {
        commands.spawn((
            crate::TrackSceneEntity,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(lamp_face_mat),
            NotShadowCaster,
        ));
    }
}

/// Spawns layered pine groves outside barriers around the circuit.
pub(super) fn spawn_pine_groves(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
) {
    if track.samples.len() < 40 {
        return;
    }
    let trunk_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.24, 0.16, 0.10),
        perceptual_roughness: 0.9,
        ..default()
    });
    let foliage_mats = [
        materials.add(StandardMaterial {
            base_color: Color::srgb(0.06, 0.20, 0.10),
            perceptual_roughness: 0.88,
            ..default()
        }),
        materials.add(StandardMaterial {
            base_color: Color::srgb(0.09, 0.26, 0.13),
            perceptual_roughness: 0.88,
            ..default()
        }),
        materials.add(StandardMaterial {
            base_color: Color::srgb(0.06, 0.22, 0.17),
            perceptual_roughness: 0.86,
            ..default()
        }),
    ];

    let trunk_proto = Cylinder::new(0.28, 1.8).mesh().resolution(8).build();
    let cone_low_proto = Cone::new(1.9, 3.8).mesh().resolution(8).build();
    let cone_high_proto = Cone::new(1.35, 3.0).mesh().resolution(8).build();

    let mut trunk_parts = Vec::new();
    let mut foliage_parts: [Vec<(&Mesh, Transform)>; 3] = Default::default();
    let grandstand_placements = crate::grandstands::compute_grandstand_placements(track);

    for (idx, sample) in track.samples.iter().enumerate().step_by(11) {
        if idx < 20 || idx > track.samples.len() - 20 {
            continue;
        }
        let side = if (idx / 11).is_multiple_of(2) {
            1.0
        } else {
            -1.0
        };
        let base_dist = sample.barrier_offset_for_side(side) + 6.5 + ((idx * 17) % 10) as f32;

        for cluster_i in 0..2 {
            let (s_off, d_off) = if cluster_i == 0 {
                (0.0, 0.0)
            } else {
                (2.8, 3.2)
            };
            let tree_pos =
                sample.pos + sample.normal * (side * (base_dist + d_off)) + sample.tangent * s_off;

            let proj = track.project_point(tree_pos);
            if proj.lateral.abs() < proj.barrier_offset + 3.5
                || crate::grandstands::is_inside_any_grandstand_footprint_in(
                    &grandstand_placements,
                    tree_pos,
                )
            {
                continue;
            }

            let scale = 0.82 + (((idx + cluster_i * 5) * 7) % 6) as f32 * 0.11;
            let tree_y = track.terrain_height_at(tree_pos) - 0.25;
            let tree_tf =
                Transform::from_xyz(tree_pos.x, tree_y, tree_pos.y).with_scale(Vec3::splat(scale));

            trunk_parts.push((&trunk_proto, tree_tf * Transform::from_xyz(0.0, 0.9, 0.0)));
            let bucket = &mut foliage_parts[(idx / 11 + cluster_i) % 3];
            bucket.push((
                &cone_low_proto,
                tree_tf * Transform::from_xyz(0.0, 3.3, 0.0),
            ));
            bucket.push((
                &cone_high_proto,
                tree_tf * Transform::from_xyz(0.0, 5.1, 0.0),
            ));
        }
    }

    if let Some(mesh) = merge_transformed_meshes(&trunk_parts) {
        commands.spawn((
            crate::TrackSceneEntity,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(trunk_mat),
        ));
    }
    for (parts, mat) in foliage_parts.into_iter().zip(foliage_mats) {
        if let Some(mesh) = merge_transformed_meshes(&parts) {
            commands.spawn((
                crate::TrackSceneEntity,
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(mat),
            ));
        }
    }
}

/// Spawns glowing marshal LED panels and corner braking-zone chevron signs.
pub(super) fn spawn_marshals_and_chevrons(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
) {
    if track.samples.len() < 20 {
        return;
    }
    spawn_marshal_panels(commands, meshes, materials, track);
    spawn_corner_chevrons(commands, meshes, materials, track);
}

fn spawn_marshal_panels(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
) {
    let n = track.samples.len();
    let post_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.16, 0.18, 0.22),
        metallic: 0.6,
        perceptual_roughness: 0.45,
        ..default()
    });
    let marshal_led_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.20, 0.98, 0.62),
        emissive: LinearRgba::rgb(0.5, 5.2, 2.6),
        ..default()
    });
    let post_proto = Mesh::from(Cuboid::new(0.18, 2.2, 0.18));
    let led_panel_proto = Mesh::from(Cuboid::new(0.28, 0.85, 1.35));
    let mut post_parts = Vec::new();
    let mut marshal_parts = Vec::new();

    for m_idx in 0..8 {
        let sample = &track.samples[((m_idx * n) / 8 + 14) % n];
        let side = if m_idx % 2 == 0 { 1.0 } else { -1.0 };
        let pos =
            sample.pos + sample.normal * (side * (sample.barrier_offset_for_side(side) + 1.1));
        let proj = track.project_point(pos);
        if proj.lateral.abs() < proj.barrier_offset + 0.6 {
            continue;
        }
        let angle = (-sample.tangent.y).atan2(sample.tangent.x);
        let y_pos = track.terrain_height_at(pos) - 0.20;
        let tf =
            Transform::from_xyz(pos.x, y_pos, pos.y).with_rotation(Quat::from_rotation_y(angle));
        post_parts.push((&post_proto, tf * Transform::from_xyz(0.0, 1.1, 0.0)));
        marshal_parts.push((&led_panel_proto, tf * Transform::from_xyz(0.0, 2.05, 0.0)));
    }

    if let Some(mesh) = merge_transformed_meshes(&post_parts) {
        commands.spawn((
            crate::TrackSceneEntity,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(post_mat),
        ));
    }
    if let Some(mesh) = merge_transformed_meshes(&marshal_parts) {
        commands.spawn((
            crate::TrackSceneEntity,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(marshal_led_mat),
            NotShadowCaster,
        ));
    }
}

fn spawn_corner_chevrons(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
) {
    let chevron_panel_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.08, 0.09, 0.12),
        perceptual_roughness: 0.5,
        ..default()
    });
    let chevron_led_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.62, 0.10),
        emissive: LinearRgba::rgb(9.5, 3.4, 0.35),
        ..default()
    });
    let chev_board_proto = Mesh::from(Cuboid::new(1.8, 0.95, 0.22));
    let chev_led_proto = Mesh::from(Cuboid::new(0.42, 0.72, 0.26));
    let mut chev_board_parts = Vec::new();
    let mut chev_led_parts = Vec::new();

    for s in track.samples.iter().step_by(6) {
        if !(s.left_gravel || s.right_gravel) {
            continue;
        }
        let side = if s.left_gravel { 1.0 } else { -1.0 };
        let lat = side * (s.barrier_offset_for_side(side) + 0.45);
        let pos = s.pos + s.normal * lat;
        let proj = track.project_point(pos);
        if proj.lateral.abs() < proj.barrier_offset + 0.1 {
            continue;
        }
        let angle = (-s.tangent.y).atan2(s.tangent.x);
        let y_chev = s.surface_height_at_lateral(lat, track.curb_width) + 1.25;
        let tf =
            Transform::from_xyz(pos.x, y_chev, pos.y).with_rotation(Quat::from_rotation_y(angle));
        chev_board_parts.push((&chev_board_proto, tf));
        for dx in [-0.35f32, 0.35] {
            chev_led_parts.push((
                &chev_led_proto,
                tf * Transform::from_xyz(dx, 0.0, 0.0).with_rotation(Quat::from_rotation_z(0.32)),
            ));
        }
    }

    if let Some(mesh) = merge_transformed_meshes(&chev_board_parts) {
        commands.spawn((
            crate::TrackSceneEntity,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(chevron_panel_mat),
        ));
    }
    if let Some(mesh) = merge_transformed_meshes(&chev_led_parts) {
        commands.spawn((
            crate::TrackSceneEntity,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(chevron_led_mat),
            NotShadowCaster,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track_mesh::ribbon::tests::assert_valid_triangle_mesh;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::mesh::VertexAttributeValues;

    #[test]
    fn conforming_light_pool_has_expected_grid_and_elevation_offset() {
        let track = Track::stuttgart_cup_ring();
        let center = track.samples[0].pos;
        let mesh = build_conforming_light_pool_mesh(&track, center);
        assert_valid_triangle_mesh(&mesh);
        assert_eq!(mesh.count_vertices(), 19 * 19);

        let Some(VertexAttributeValues::Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("missing positions");
        };
        let mid = pos[pos.len() / 2];
        let proj = track.project_point(Vec2::new(mid[0], mid[2]));
        assert!((mid[1] - (proj.elevation + 0.045)).abs() < 1e-3);
    }

    fn make_scenery_test_world() -> World {
        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(Assets::<StandardMaterial>::default());
        world.insert_resource(Assets::<Image>::default());
        world
    }

    #[test]
    fn scenery_spawners_handle_empty_and_populated_tracks() {
        let mut empty_world = make_scenery_test_world();
        let mut empty_track = Track::test_pad();
        empty_track.samples.clear();

        empty_world
            .run_system_once(
                move |mut c: Commands,
                      mut m: ResMut<Assets<Mesh>>,
                      mut mat: ResMut<Assets<StandardMaterial>>,
                      mut img: ResMut<Assets<Image>>| {
                    let profile = crate::atmosphere::AtmosphereProfile::for_preset(
                        sim::AtmospherePreset::NightRain,
                    );
                    spawn_floodlight_towers(
                        &mut c,
                        &mut m,
                        &mut mat,
                        &mut img,
                        &empty_track,
                        &profile,
                    );
                    spawn_marshals_and_chevrons(&mut c, &mut m, &mut mat, &empty_track);
                },
            )
            .expect("empty track system should run");
        assert_eq!(
            empty_world
                .query::<&PointLight>()
                .iter(&empty_world)
                .count(),
            0
        );

        let mut world = make_scenery_test_world();
        let ring = Track::stuttgart_cup_ring();
        world
            .run_system_once(
                move |mut c: Commands,
                      mut m: ResMut<Assets<Mesh>>,
                      mut mat: ResMut<Assets<StandardMaterial>>,
                      mut img: ResMut<Assets<Image>>| {
                    let profile = crate::atmosphere::AtmosphereProfile::for_preset(
                        sim::AtmospherePreset::NightRain,
                    );
                    spawn_floodlight_towers(&mut c, &mut m, &mut mat, &mut img, &ring, &profile);
                    spawn_pine_groves(&mut c, &mut m, &mut mat, &ring);
                    spawn_marshals_and_chevrons(&mut c, &mut m, &mut mat, &ring);
                },
            )
            .expect("ring scenery system should run");
        assert!(world.query::<&PointLight>().iter(&world).count() >= 5);
        assert!(world.query::<&Mesh3d>().iter(&world).count() >= 10);
    }

    #[test]
    fn golden_morning_spawns_floodlight_towers_without_lights_or_pools() {
        let mut world = make_scenery_test_world();
        let ring = Track::stuttgart_cup_ring();
        let profile =
            crate::atmosphere::AtmosphereProfile::for_preset(sim::AtmospherePreset::GoldenMorning);
        world
            .run_system_once(
                move |mut c: Commands,
                      mut m: ResMut<Assets<Mesh>>,
                      mut mat: ResMut<Assets<StandardMaterial>>,
                      mut img: ResMut<Assets<Image>>| {
                    spawn_floodlight_towers(&mut c, &mut m, &mut mat, &mut img, &ring, &profile);
                },
            )
            .expect("golden morning floodlight towers should run");
        assert_eq!(world.query::<&PointLight>().iter(&world).count(), 0);
        assert_eq!(world.query::<&Mesh3d>().iter(&world).count(), 2);
    }
}
