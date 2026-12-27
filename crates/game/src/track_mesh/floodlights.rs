//! Stadium floodlight towers, multi-lamp heads, volumetric light cones, and ground light pools.

use std::f32::consts::TAU;

use bevy::{
    asset::RenderAssetUsages,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    pbr::ExtendedMaterial,
    prelude::*,
};
use sim::Track;

use super::ribbon::merge_transformed_meshes;
use crate::{
    textures,
    volumetric_beam::{VolumetricBeamExtension, VolumetricBeamMaterial},
};

/// World-space ground pool centers of active stadium floodlights, used by rain streaks
/// to brighten drops passing through floodlit zones.
#[derive(Resource, Default, Clone, Debug)]
pub struct FloodlightPositions(pub Vec<Vec3>);

/// Builds a subdivided `18 × 18` floodlight pool mesh centered at `center_xz` that conforms
/// to the 3D road and shoulder elevation so it never slices through hills, crests, or banking.
pub(super) fn build_conforming_light_pool_mesh(track: &Track, center_xz: Vec2) -> Mesh {
    let grid_n = 18usize;
    let half_span = 22.0f32;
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

/// Builds an open-ended elliptical frustum from `y = 0.0` down to `y = -1.0` for
/// additive volumetric floodlight cones (`uv.y` runs `0.0 -> 1.0` from top to bottom).
pub(super) fn build_volumetric_cone_mesh(segments: usize, rings: usize) -> Mesh {
    let segs = segments.max(8);
    let ring_count = rings.max(2);
    let top_rx = 1.55f32;
    let top_rz = 0.72f32;
    let bot_rx = 9.0f32;
    let bot_rz = 7.2f32;
    let drx = bot_rx - top_rx;
    let drz = bot_rz - top_rz;

    let verts_per_ring = segs + 1;
    let mut positions = Vec::with_capacity((ring_count + 1) * verts_per_ring);
    let mut normals = Vec::with_capacity((ring_count + 1) * verts_per_ring);
    let mut uvs = Vec::with_capacity((ring_count + 1) * verts_per_ring);
    let mut indices = Vec::with_capacity(ring_count * segs * 6);

    for r in 0..=ring_count {
        let t = r as f32 / ring_count as f32;
        let y = -t;
        let rx = top_rx + drx * t;
        let rz = top_rz + drz * t;
        for s in 0..=segs {
            let u = s as f32 / segs as f32;
            let (sin_t, cos_t) = (u * TAU).sin_cos();
            let d_theta = Vec3::new(-rx * sin_t, 0.0, rz * cos_t);
            let d_down = Vec3::new(drx * cos_t, -1.0, drz * sin_t);
            let normal = d_theta.cross(d_down).normalize_or_zero();
            positions.push([rx * cos_t, y, rz * sin_t]);
            normals.push(normal.to_array());
            uvs.push([u, t]);
        }
    }

    for r in 0..ring_count {
        for s in 0..segs {
            let i00 = (r * verts_per_ring + s) as u32;
            let i10 = i00 + 1;
            let i01 = i00 + verts_per_ring as u32;
            let i11 = i01 + 1;
            indices.extend([i00, i10, i01, i10, i11, i01]);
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
    plinth: Mesh,
    mast: Mesh,
    arm: Mesh,
    frame: Mesh,
    bezel: Mesh,
    lamp_face: Mesh,
    top_glow: Mesh,
}

impl TowerProtos {
    fn new() -> Self {
        Self {
            plinth: Mesh::from(Cuboid::new(1.15, 0.65, 1.15)),
            mast: Mesh::from(Cuboid::new(0.36, 13.0, 0.36)),
            arm: Mesh::from(Cuboid::new(0.28, 0.28, 3.2)),
            frame: Mesh::from(Cuboid::new(3.8, 1.65, 0.34)),
            bezel: Mesh::from(Cuboid::new(0.76, 0.62, 0.22)),
            lamp_face: Mesh::from(Cuboid::new(0.64, 0.50, 0.12)),
            top_glow: Mesh::from(Cuboid::new(3.5, 0.14, 0.42)),
        }
    }
}

fn append_tower_parts<'a>(
    protos: &'a TowerProtos,
    base_tf: Transform,
    inward_z: f32,
    steel_parts: &mut Vec<(&'a Mesh, Transform)>,
    face_parts: &mut Vec<(&'a Mesh, Transform)>,
) {
    let head_rot = Quat::from_rotation_x(inward_z * 0.48);
    let head_center = Transform::from_xyz(0.0, 12.95, inward_z * 2.95).with_rotation(head_rot);

    steel_parts.push((
        &protos.plinth,
        base_tf * Transform::from_xyz(0.0, 0.32, 0.0),
    ));
    steel_parts.push((&protos.mast, base_tf * Transform::from_xyz(0.0, 6.5, 0.0)));
    steel_parts.push((
        &protos.arm,
        base_tf * Transform::from_xyz(0.0, 12.95, inward_z * 1.4),
    ));
    steel_parts.push((&protos.frame, base_tf * head_center));

    for row in [-0.40f32, 0.40] {
        for col in [-1.32f32, -0.44, 0.44, 1.32] {
            steel_parts.push((
                &protos.bezel,
                base_tf * head_center * Transform::from_xyz(col, row, inward_z * 0.16),
            ));
            face_parts.push((
                &protos.lamp_face,
                base_tf * head_center * Transform::from_xyz(col, row, inward_z * 0.26),
            ));
        }
    }

    face_parts.push((
        &protos.top_glow,
        base_tf * head_center * Transform::from_xyz(0.0, 0.90, 0.0),
    ));
}

fn compute_beam_transform(base_tf: Transform, inward_z: f32, target_world: Vec3) -> Transform {
    let head_world = base_tf.transform_point(Vec3::new(0.0, 12.85, inward_z * 3.1));
    let delta = target_world - head_world;
    let dist = delta.length().max(1.0);
    let dir = delta / dist;
    let up = -dir;
    let right = base_tf.rotation * Vec3::X;
    let fwd = right.cross(up).normalize_or_zero();
    let ortho_right = up.cross(fwd).normalize_or_zero();
    let rot = Quat::from_mat3(&Mat3::from_cols(ortho_right, up, fwd));
    Transform::from_translation(head_world)
        .with_rotation(rot)
        .with_scale(Vec3::new(1.0, dist, 1.0))
}

struct FloodlightMaterials {
    pool: Option<Handle<StandardMaterial>>,
    volumetric: Option<Handle<VolumetricBeamMaterial>>,
    steel: Handle<StandardMaterial>,
    lamp_face: Handle<StandardMaterial>,
}

fn create_floodlight_materials(
    materials: &mut Assets<StandardMaterial>,
    volumetric_materials: &mut Assets<VolumetricBeamMaterial>,
    images: &mut Assets<Image>,
    enabled: bool,
) -> FloodlightMaterials {
    let pool = enabled.then(|| {
        let pool_tex = images.add(textures::generate_light_pool_texture(64));
        materials.add(StandardMaterial {
            base_color: Color::srgba(1.0, 0.88, 0.66, 0.24),
            base_color_texture: Some(pool_tex),
            unlit: true,
            alpha_mode: AlphaMode::Add,
            cull_mode: None,
            ..default()
        })
    });
    let volumetric = enabled.then(|| {
        volumetric_materials.add(ExtendedMaterial {
            base: StandardMaterial {
                unlit: true,
                alpha_mode: AlphaMode::Add,
                cull_mode: None,
                ..default()
            },
            extension: VolumetricBeamExtension::stadium_floodlight(),
        })
    });
    let steel = materials.add(StandardMaterial {
        base_color: Color::srgb(0.18, 0.20, 0.25),
        metallic: 0.72,
        perceptual_roughness: 0.36,
        ..default()
    });
    let lamp_face = if enabled {
        materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.96, 0.88),
            emissive: LinearRgba::rgb(15.0, 13.5, 10.8),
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
    FloodlightMaterials {
        pool,
        volumetric,
        steel,
        lamp_face,
    }
}

/// Spawns stadium floodlight towers and, when `profile.floodlights_enabled` is true,
/// point lights, conforming ground light pools, and batched volumetric light cones.
pub(super) fn spawn_floodlight_towers(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    volumetric_materials: &mut Assets<VolumetricBeamMaterial>,
    images: &mut Assets<Image>,
    track: &Track,
    profile: &crate::atmosphere::AtmosphereProfile,
) -> Vec<Vec3> {
    let n = track.samples.len();
    if n == 0 {
        return Vec::new();
    }

    let mats = create_floodlight_materials(
        materials,
        volumetric_materials,
        images,
        profile.floodlights_enabled,
    );
    let protos = TowerProtos::new();
    let cone_proto = build_volumetric_cone_mesh(24, 8);
    let mut steel_parts = Vec::new();
    let mut face_parts = Vec::new();
    let mut cone_parts = Vec::new();
    let mut active_positions = Vec::new();

    let tower_count = 14usize;
    let point_intensity = if cfg!(target_arch = "wasm32") {
        7_400_000.0
    } else {
        2_400_000.0
    };

    for t_idx in 0..tower_count {
        let sample_idx = ((t_idx * n) + n / (tower_count * 2)) / tower_count;
        let sample = &track.samples[sample_idx % n];
        let side = if sample.curvature.abs() > 0.006 {
            -sample.curvature.signum()
        } else if t_idx % 2 == 0 {
            -1.0
        } else {
            1.0
        };
        let tower_dist = sample.barrier_offset_for_side(side) + 2.6;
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

        if let Some(pool_mat) = &mats.pool {
            let light_lat = side * (sample.half_width * 0.55);
            let light_pos = sample.pos + sample.normal * light_lat;
            let light_ground_y = sample.surface_height_at_lateral(light_lat, track.curb_width);
            let target_world = Vec3::new(light_pos.x, light_ground_y, light_pos.y);
            active_positions.push(target_world);

            commands.spawn((
                crate::TrackSceneEntity,
                crate::perf::PerfCategory::Track,
                PointLight {
                    color: Color::srgb(1.0, 0.90, 0.72),
                    intensity: point_intensity,
                    range: 62.0,
                    radius: 1.8,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_xyz(light_pos.x, light_ground_y + 10.5, light_pos.y),
            ));
            commands.spawn((
                crate::TrackSceneEntity,
                crate::perf::PerfCategory::Track,
                Mesh3d(meshes.add(build_conforming_light_pool_mesh(track, light_pos))),
                MeshMaterial3d(pool_mat.clone()),
                NotShadowCaster,
            ));
            cone_parts.push((
                &cone_proto,
                compute_beam_transform(base_tf, -side, target_world),
            ));
        }
    }

    spawn_floodlight_batches(
        commands,
        meshes,
        mats,
        &steel_parts,
        &face_parts,
        &cone_parts,
    );

    active_positions
}

fn spawn_floodlight_batches(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    mats: FloodlightMaterials,
    steel_parts: &[(&Mesh, Transform)],
    face_parts: &[(&Mesh, Transform)],
    cone_parts: &[(&Mesh, Transform)],
) {
    if let Some(mesh) = merge_transformed_meshes(steel_parts) {
        commands.spawn((
            crate::TrackSceneEntity,
            crate::perf::PerfCategory::Track,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(mats.steel),
        ));
    }
    if let Some(mesh) = merge_transformed_meshes(face_parts) {
        commands.spawn((
            crate::TrackSceneEntity,
            crate::perf::PerfCategory::Track,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(mats.lamp_face),
            NotShadowCaster,
        ));
    }
    if let (Some(vol_mat), Some(cone_mesh)) =
        (mats.volumetric, merge_transformed_meshes(cone_parts))
    {
        commands.spawn((
            crate::TrackSceneEntity,
            crate::perf::PerfCategory::Track,
            Mesh3d(meshes.add(cone_mesh)),
            MeshMaterial3d(vol_mat),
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

    #[test]
    fn volumetric_cone_mesh_is_valid_with_unit_normals_and_axial_uvs() {
        let mesh = build_volumetric_cone_mesh(24, 8);
        assert_valid_triangle_mesh(&mesh);
        assert_eq!(mesh.count_vertices(), 9 * 25);

        let Some(VertexAttributeValues::Float32x2(uvs)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0)
        else {
            panic!("missing UVs");
        };
        assert!((uvs[0][1] - 0.0).abs() < 1e-6);
        assert!((uvs.last().expect("non-empty")[1] - 1.0).abs() < 1e-6);
    }

    fn make_floodlight_test_world() -> World {
        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(Assets::<StandardMaterial>::default());
        world.insert_resource(Assets::<VolumetricBeamMaterial>::default());
        world.insert_resource(Assets::<Image>::default());
        world
    }

    #[test]
    fn floodlights_handle_empty_track_and_night_rain_cones() {
        let mut empty_world = make_floodlight_test_world();
        let mut empty_track = Track::test_pad();
        empty_track.samples.clear();

        empty_world
            .run_system_once(
                move |mut c: Commands,
                      mut m: ResMut<Assets<Mesh>>,
                      mut mat: ResMut<Assets<StandardMaterial>>,
                      mut vol: ResMut<Assets<VolumetricBeamMaterial>>,
                      mut img: ResMut<Assets<Image>>| {
                    let profile = crate::atmosphere::AtmosphereProfile::for_preset(
                        sim::AtmospherePreset::NightRain,
                    );
                    let positions = spawn_floodlight_towers(
                        &mut c,
                        &mut m,
                        &mut mat,
                        &mut vol,
                        &mut img,
                        &empty_track,
                        &profile,
                    );
                    assert_eq!(positions, Vec::<Vec3>::new());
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

        let mut world = make_floodlight_test_world();
        let ring = Track::stuttgart_cup_ring();
        world
            .run_system_once(
                move |mut c: Commands,
                      mut m: ResMut<Assets<Mesh>>,
                      mut mat: ResMut<Assets<StandardMaterial>>,
                      mut vol: ResMut<Assets<VolumetricBeamMaterial>>,
                      mut img: ResMut<Assets<Image>>| {
                    let profile = crate::atmosphere::AtmosphereProfile::for_preset(
                        sim::AtmospherePreset::NightRain,
                    );
                    let positions = spawn_floodlight_towers(
                        &mut c, &mut m, &mut mat, &mut vol, &mut img, &ring, &profile,
                    );
                    c.insert_resource(FloodlightPositions(positions));
                },
            )
            .expect("night rain floodlights should run");

        let pos_count = world.resource::<FloodlightPositions>().0.len();
        assert!(pos_count >= 10);
        assert_eq!(world.query::<&PointLight>().iter(&world).count(), pos_count);
        assert_eq!(
            world
                .query::<&MeshMaterial3d<VolumetricBeamMaterial>>()
                .iter(&world)
                .count(),
            1
        );
    }

    #[test]
    fn golden_morning_spawns_floodlight_towers_without_lights_pools_or_cones() {
        let mut world = make_floodlight_test_world();
        let ring = Track::stuttgart_cup_ring();
        let profile =
            crate::atmosphere::AtmosphereProfile::for_preset(sim::AtmospherePreset::GoldenMorning);
        world
            .run_system_once(
                move |mut c: Commands,
                      mut m: ResMut<Assets<Mesh>>,
                      mut mat: ResMut<Assets<StandardMaterial>>,
                      mut vol: ResMut<Assets<VolumetricBeamMaterial>>,
                      mut img: ResMut<Assets<Image>>| {
                    let positions = spawn_floodlight_towers(
                        &mut c, &mut m, &mut mat, &mut vol, &mut img, &ring, &profile,
                    );
                    assert_eq!(positions, Vec::<Vec3>::new());
                },
            )
            .expect("golden morning floodlight towers should run");
        assert_eq!(world.query::<&PointLight>().iter(&world).count(), 0);
        assert_eq!(world.query::<&Mesh3d>().iter(&world).count(), 2);
        assert_eq!(
            world
                .query::<&MeshMaterial3d<VolumetricBeamMaterial>>()
                .iter(&world)
                .count(),
            0
        );
    }
}
