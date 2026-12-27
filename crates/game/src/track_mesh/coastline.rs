//! North Sea coastline, animated surf/wave material, and lightweight golden-morning
//! coastal mist ribbons for Circuit Zandvoort.

use bevy::{
    asset::RenderAssetUsages,
    light::{NotShadowCaster, NotShadowReceiver},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use sim::Track;

use super::{
    forest::{ExclusionContext, hash_unit},
    ribbon::merge_transformed_meshes,
    terrain::sampled_terrain_height,
};
use crate::{
    atmosphere::AtmosphereProfile,
    coastal_sea::{CoastalSeaExtension, CoastalSeaMaterial, CoastalSeaMaterialHandle},
    textures::TerrainSurfaceKind,
    textures::noise::{lerp, periodic_fbm, smoothstep},
};

/// Constant sea level elevation (m), safely below Zandvoort's lowest track point (`0.0 m`).
pub(super) const SEA_LEVEL_Y: f32 = -1.2;

const COAST_Z_MIN: f32 = -1140.0;
const COAST_Z_MAX: f32 = 1140.0;
const SEA_X_MIN: f32 = -1140.0;

/// Organic North Sea shoreline X coordinate as a function of world Z.
#[inline]
pub(super) fn shoreline_x(z: f32) -> f32 {
    -306.0 - 0.045 * z + 11.0 * (z * 0.0065 + 0.5).sin() + 6.0 * (z * 0.014 - 0.3).cos()
}

/// Signed distance east of the shoreline (`> 0` inland, `0` waterline, `< 0` offshore).
#[inline]
pub(super) fn signed_distance_to_shore(p: Vec2) -> f32 {
    p.x - shoreline_x(p.y)
}

/// Blends inland dune height down to a sloped sandy beach and submerged seafloor,
/// returning `(adjusted_height, wet_sand_factor)`.
#[inline]
pub(super) fn apply_coastal_beach_profile(p: Vec2, base_h: f32) -> (f32, f32) {
    let dist = signed_distance_to_shore(p);
    if dist >= 22.0 {
        return (base_h, 0.0);
    }

    let adjusted_h = if dist >= 0.0 {
        let t = (dist / 22.0).clamp(0.0, 1.0);
        let smooth = t * t * (3.0 - 2.0 * t);
        SEA_LEVEL_Y + (base_h - SEA_LEVEL_Y) * smooth
    } else {
        let t = (-dist / 32.0).clamp(0.0, 1.0);
        let smooth = t * t * (3.0 - 2.0 * t);
        SEA_LEVEL_Y - 3.6 * smooth
    };

    let rise = smoothstep(-4.0, 1.5, dist);
    let fall = 1.0 - smoothstep(4.5, 11.5, dist);
    let wet_sand_factor = (rise * fall).clamp(0.0, 1.0);

    (adjusted_h, wet_sand_factor)
}

/// Generates a soft-edged warm mist band texture with zero alpha on all borders.
pub(super) fn generate_mist_ribbon_texture(size: usize) -> Image {
    let mut data = vec![0u8; size * size * 4];
    for y in 0..size {
        let v = y as f32 / size as f32;
        let dy = (y as f32 / (size - 1).max(1) as f32) * 2.0 - 1.0;
        let falloff_y = (1.0 - dy * dy).max(0.0).powf(1.6);
        for x in 0..size {
            let u = x as f32 / size as f32;
            let dx = (x as f32 / (size - 1).max(1) as f32) * 2.0 - 1.0;
            let falloff_x = (1.0 - dx * dx).max(0.0).powf(1.8);
            let wisps = 0.68 + 0.32 * periodic_fbm(u, v, 3, 3, 941);
            let alpha = (falloff_x * falloff_y * wisps).clamp(0.0, 1.0);

            let idx = (y * size + x) * 4;
            data[idx] = 255;
            data[idx + 1] = 230;
            data[idx + 2] = 188;
            data[idx + 3] = (alpha * 255.0).round() as u8;
        }
    }

    Image::new(
        Extent3d {
            width: size as u32,
            height: size as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// Builds the North Sea water plane extending west from the curved shoreline.
pub(super) fn build_sea_water_mesh() -> Mesh {
    let seg_z = 80usize;
    let seg_x = 12usize;
    let verts_per_row = seg_x + 1;
    let total_verts = (seg_z + 1) * verts_per_row;
    let mut positions = Vec::with_capacity(total_verts);
    let mut normals = Vec::with_capacity(total_verts);
    let mut uvs = Vec::with_capacity(total_verts);
    let mut indices = Vec::with_capacity(seg_z * seg_x * 6);

    for iz in 0..=seg_z {
        let tz = iz as f32 / seg_z as f32;
        let z = lerp(COAST_Z_MIN, COAST_Z_MAX, tz);
        let x_east = shoreline_x(z) + 6.0;
        for ix in 0..=seg_x {
            let tx = ix as f32 / seg_x as f32;
            let x = lerp(SEA_X_MIN, x_east, tx);
            positions.push([x, SEA_LEVEL_Y + 0.04, z]);
            normals.push([0.0, 1.0, 0.0]);
            uvs.push([x / 48.0, z / 48.0]);
        }
    }

    for iz in 0..seg_z {
        for ix in 0..seg_x {
            let i00 = (iz * verts_per_row + ix) as u32;
            let i10 = i00 + 1;
            let i01 = i00 + verts_per_row as u32;
            let i11 = i01 + 1;
            indices.extend([i00, i01, i10, i10, i01, i11]);
        }
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices));
    let _ = mesh.generate_tangents();
    mesh
}

/// Builds a single batched mesh of lightweight translucent mist ribbons in outer dune hollows.
pub(super) fn build_coastal_mist_mesh(track: &Track) -> Option<Mesh> {
    let exclusions = ExclusionContext::from_track(track);
    let proto = Mesh::from(Plane3d::default().mesh().size(1.0, 1.0));
    let mut parts: Vec<(&Mesh, Transform)> = Vec::new();

    for (idx, sample) in track.samples.iter().enumerate().step_by(32) {
        if parts.len() >= 22 {
            break;
        }
        let side = if (idx / 32).is_multiple_of(2) {
            1.0
        } else {
            -1.0
        };
        let seed = (idx as u32).wrapping_mul(61).wrapping_add(19);
        let offset = 24.0 + hash_unit(idx as i32, 1, seed) * 52.0;
        let pos =
            sample.pos + sample.normal * (side * (sample.barrier_offset_for_side(side) + offset));
        let proj = track.project_point(pos);
        if proj.lateral.abs() < proj.barrier_offset + 14.0
            || signed_distance_to_shore(pos) < 12.0
            || exclusions.is_near_grandstand(pos, 10.0)
            || exclusions.is_inside_pit_complex(pos)
        {
            continue;
        }

        let ground_y = sampled_terrain_height(track, pos, TerrainSurfaceKind::CoastalSandDunes);
        let hover_y = ground_y + 1.8 + hash_unit(idx as i32, 2, seed + 1) * 1.6;
        let width = 46.0 + hash_unit(idx as i32, 3, seed + 2) * 32.0;
        let depth = 22.0 + hash_unit(idx as i32, 4, seed + 3) * 16.0;
        let yaw = hash_unit(idx as i32, 5, seed + 4) * std::f32::consts::TAU;
        let tilt = (hash_unit(idx as i32, 6, seed + 5) - 0.5) * 0.08;

        let tf = Transform::from_xyz(pos.x, hover_y, pos.y)
            .with_rotation(Quat::from_rotation_y(yaw) * Quat::from_rotation_x(tilt))
            .with_scale(Vec3::new(width, 1.0, depth));
        parts.push((&proto, tf));
    }

    merge_transformed_meshes(&parts)
}

/// Spawns the animated North Sea water strip and dune-hollow mist ribbons for Circuit Zandvoort.
pub(super) fn spawn_coastline(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    sea_materials: &mut Assets<CoastalSeaMaterial>,
    images: &mut Assets<Image>,
    track: &Track,
    profile: &AtmosphereProfile,
) {
    if track.id != sim::TrackId::Zandvoort.id() {
        return;
    }

    let mist_tex = images.add(generate_mist_ribbon_texture(128));

    let water_mat = sea_materials.add(CoastalSeaMaterial {
        base: StandardMaterial {
            base_color: Color::WHITE,
            perceptual_roughness: 0.12,
            reflectance: 0.85,
            metallic: 0.04,
            ..default()
        },
        extension: CoastalSeaExtension::for_profile(profile),
    });
    commands.insert_resource(CoastalSeaMaterialHandle(water_mat.clone()));
    commands.spawn((
        crate::TrackSceneEntity,
        crate::perf::PerfCategory::Track,
        Mesh3d(meshes.add(build_sea_water_mesh())),
        MeshMaterial3d(water_mat),
        NotShadowCaster,
    ));

    if let Some(mist_mesh) = build_coastal_mist_mesh(track) {
        let mist_mat = materials.add(StandardMaterial {
            base_color: Color::srgba(1.0, 0.84, 0.62, 0.13),
            base_color_texture: Some(mist_tex),
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            cull_mode: None,
            ..default()
        });
        commands.spawn((
            crate::TrackSceneEntity,
            crate::perf::PerfCategory::Track,
            Mesh3d(meshes.add(mist_mesh)),
            MeshMaterial3d(mist_mat),
            NotShadowCaster,
            NotShadowReceiver,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track_mesh::ribbon::tests::assert_valid_triangle_mesh;
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn shoreline_keeps_generous_clearance_from_zandvoort_track() {
        let track = Track::zandvoort();
        for sample in &track.samples {
            for side in [-1.0f32, 1.0f32] {
                let barrier_pt =
                    sample.pos + sample.normal * (side * sample.barrier_offset_for_side(side));
                let dist = signed_distance_to_shore(barrier_pt);
                assert!(
                    dist >= 22.0,
                    "Zandvoort outer barrier at {barrier_pt:?} too close to shore: {dist:.1}m"
                );
            }
        }
        for g in crate::grandstands::compute_grandstand_placements(&track) {
            let dist = signed_distance_to_shore(g.pos);
            assert!(
                dist >= 18.0,
                "Zandvoort grandstand at {:?} too close to shore: {dist:.1}m",
                g.pos
            );
        }
    }

    #[test]
    fn beach_profile_leaves_inland_unchanged_and_submerges_offshore() {
        let z = 0.0;
        let sx = shoreline_x(z);

        let (h_inland, wet_inland) = apply_coastal_beach_profile(Vec2::new(sx + 22.0, z), 6.5);
        assert!((h_inland - 6.5).abs() < 1e-5);
        assert_eq!(wet_inland, 0.0);

        let (h_waterline, wet_waterline) = apply_coastal_beach_profile(Vec2::new(sx, z), 6.5);
        assert!((h_waterline - SEA_LEVEL_Y).abs() < 1e-5);
        assert!(wet_waterline > 0.7, "expected wet sand at waterline");

        let (h_swash, wet_swash) = apply_coastal_beach_profile(Vec2::new(sx + 3.0, z), 6.5);
        assert!(h_swash > SEA_LEVEL_Y && h_swash < 6.5);
        assert!((wet_swash - 1.0).abs() < 1e-3);

        let (h_offshore, wet_offshore) = apply_coastal_beach_profile(Vec2::new(sx - 32.0, z), 6.5);
        assert!(h_offshore < SEA_LEVEL_Y - 3.0);
        assert_eq!(wet_offshore, 0.0);
    }

    #[test]
    fn coastal_mist_texture_has_valid_dimensions_and_soft_borders() {
        let mist = generate_mist_ribbon_texture(64);
        assert_eq!(mist.width(), 64);
        assert_eq!(mist.height(), 64);
        let mist_bytes = mist.data.as_ref().expect("mist data");
        assert_eq!(mist_bytes[3], 0, "mist corner should be transparent");
        let center = (32 * 64 + 32) * 4 + 3;
        assert!(mist_bytes[center] > 120, "mist center should be visible");
    }

    #[test]
    fn coastline_meshes_are_valid_and_clear_of_track() {
        let water = build_sea_water_mesh();
        assert_valid_triangle_mesh(&water);
        assert!(water.attribute(Mesh::ATTRIBUTE_TANGENT).is_some());

        let track = Track::zandvoort();
        let mist = build_coastal_mist_mesh(&track).expect("expected Zandvoort mist ribbons");
        assert_valid_triangle_mesh(&mist);
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(pos)) =
            mist.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("mist missing positions");
        };
        assert_ne!(pos.len(), 0);
    }

    #[test]
    fn spawn_coastline_only_spawns_on_zandvoort() {
        for (track, expected_entities, expect_handle) in [
            (Track::zandvoort(), 2usize, true),
            (Track::stuttgart_cup_ring(), 0usize, false),
            (Track::proving_ground(), 0usize, false),
        ] {
            let mut world = World::new();
            world.insert_resource(Assets::<Mesh>::default());
            world.insert_resource(Assets::<StandardMaterial>::default());
            world.insert_resource(Assets::<CoastalSeaMaterial>::default());
            world.insert_resource(Assets::<Image>::default());

            world
                .run_system_once(
                    move |mut c: Commands,
                          mut m: ResMut<Assets<Mesh>>,
                          mut mat: ResMut<Assets<StandardMaterial>>,
                          mut sea: ResMut<Assets<CoastalSeaMaterial>>,
                          mut img: ResMut<Assets<Image>>| {
                        let profile =
                            AtmosphereProfile::for_preset(sim::AtmospherePreset::GoldenMorning);
                        spawn_coastline(
                            &mut c, &mut m, &mut mat, &mut sea, &mut img, &track, &profile,
                        );
                    },
                )
                .expect("spawn_coastline should run");

            let count = world.query::<&Mesh3d>().iter(&world).count();
            assert_eq!(count, expected_entities);
            assert_eq!(
                world.get_resource::<CoastalSeaMaterialHandle>().is_some(),
                expect_handle
            );
        }
    }
}
