//! Coastal dune dressing for Circuit Zandvoort: marram dune-grass clusters,
//! wooden slat sand-fences, and sparse stunted coastal scrub.

mod fences;
mod marram;

use bevy::prelude::*;
use sim::Track;

use super::{
    forest::{ExclusionContext, SpatialTreeGrid, fix_cone_normals, hash_unit},
    ribbon::merge_transformed_meshes,
};
use crate::textures::TerrainSurfaceKind;

#[derive(Clone, Copy)]
struct ScrubInstance {
    pos: Vec2,
    scale: f32,
    yaw: f32,
    lean: f32,
    is_pine: bool,
    bucket: usize,
}

/// Computes the exact Zandvoort dune surface height at `pos`, matching `terrain::build_terrain_mesh`.
#[inline]
pub(super) fn dune_surface_y(track: &Track, pos: Vec2) -> f32 {
    super::terrain::sampled_terrain_height(track, pos, TerrainSurfaceKind::CoastalSandDunes) - 0.055
}

/// Spawns batched coastal dune dressing (marram grass, wooden sand-fences, and sparse scrub).
pub(super) fn spawn_coastal_dune_dressing(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
) {
    let exclusions = ExclusionContext::from_track(track);
    let fence_runs = fences::collect_sand_fence_runs(track, &exclusions);
    let tufts = marram::collect_marram_tufts(track, &exclusions, &fence_runs);
    let scrub = collect_coastal_scrub(track, &exclusions);

    marram::spawn_marram_grass(commands, meshes, materials, track, &tufts);
    fences::spawn_sand_fences(commands, meshes, materials, track, &fence_runs);
    spawn_coastal_scrub(commands, meshes, materials, track, &scrub);
}

fn collect_coastal_scrub(track: &Track, exclusions: &ExclusionContext) -> Vec<ScrubInstance> {
    let mut grid = SpatialTreeGrid::new(14.0);
    let mut scrub = Vec::new();

    for (idx, sample) in track.samples.iter().enumerate().step_by(11) {
        let side = if (idx / 11).is_multiple_of(2) {
            1.0
        } else {
            -1.0
        };
        let seed = (idx as u32).wrapping_mul(43).wrapping_add(7);
        if hash_unit(idx as i32, 1, seed) < 0.28 {
            continue;
        }
        let offset = 7.5 + hash_unit(idx as i32, 2, seed + 1) * 44.0;
        let pos =
            sample.pos + sample.normal * (side * (sample.barrier_offset_for_side(side) + offset));
        if !exclusions.is_clear(track, pos)
            || exclusions.is_near_grandstand(pos, 5.0)
            || crate::track_mesh::coastline::signed_distance_to_shore(pos) < 10.0
            || !grid.try_insert(pos, 14.0)
        {
            continue;
        }
        let scale = 0.65 + hash_unit(idx as i32, 3, seed + 2) * 0.45;
        let yaw = hash_unit(idx as i32, 4, seed + 3) * std::f32::consts::TAU;
        let lean = (hash_unit(idx as i32, 5, seed + 4) - 0.5) * 0.14;
        let is_pine = hash_unit(idx as i32, 6, seed + 5) < 0.45;
        let bucket = (idx / 11) % 2;
        scrub.push(ScrubInstance {
            pos,
            scale,
            yaw,
            lean,
            is_pine,
            bucket,
        });
    }

    scrub
}

fn spawn_coastal_scrub(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
    scrub: &[ScrubInstance],
) {
    let trunk_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.26, 0.19, 0.13),
        perceptual_roughness: 0.92,
        ..default()
    });
    let foliage_mats = [
        materials.add(StandardMaterial {
            base_color: Color::srgb(0.18, 0.27, 0.14),
            perceptual_roughness: 0.90,
            reflectance: 0.08,
            ..default()
        }),
        materials.add(StandardMaterial {
            base_color: Color::srgb(0.23, 0.32, 0.16),
            perceptual_roughness: 0.90,
            reflectance: 0.08,
            ..default()
        }),
    ];

    let trunk_proto = Cylinder::new(0.20, 1.0).mesh().resolution(6).build();
    let cone_low_proto = fix_cone_normals(Cone::new(1.35, 2.0).mesh().resolution(7).build());
    let cone_high_proto = fix_cone_normals(Cone::new(0.95, 1.5).mesh().resolution(7).build());
    let bush_proto = Sphere::new(0.85).mesh().uv(10, 6);

    let mut trunk_parts = Vec::new();
    let mut foliage_parts: [Vec<(&Mesh, Transform)>; 2] = Default::default();

    for item in scrub {
        let y = dune_surface_y(track, item.pos) - 0.18;
        let base_tf = Transform::from_xyz(item.pos.x, y, item.pos.y)
            .with_rotation(Quat::from_rotation_y(item.yaw) * Quat::from_rotation_z(item.lean))
            .with_scale(Vec3::splat(item.scale));

        if item.is_pine {
            trunk_parts.push((&trunk_proto, base_tf * Transform::from_xyz(0.0, 0.5, 0.0)));
            foliage_parts[item.bucket].push((
                &cone_low_proto,
                base_tf * Transform::from_xyz(0.0, 1.75, 0.0),
            ));
            foliage_parts[item.bucket].push((
                &cone_high_proto,
                base_tf * Transform::from_xyz(0.0, 2.70, 0.0),
            ));
        } else {
            foliage_parts[item.bucket].push((
                &bush_proto,
                base_tf
                    * Transform::from_xyz(0.0, 0.42, 0.0)
                    * Transform::from_scale(Vec3::new(1.15, 0.72, 1.05)),
            ));
            foliage_parts[item.bucket].push((
                &bush_proto,
                base_tf
                    * Transform::from_xyz(0.55, 0.34, 0.30)
                    * Transform::from_scale(Vec3::new(0.82, 0.62, 0.85)),
            ));
            foliage_parts[item.bucket].push((
                &bush_proto,
                base_tf
                    * Transform::from_xyz(-0.48, 0.30, -0.28)
                    * Transform::from_scale(Vec3::new(0.75, 0.58, 0.78)),
            ));
        }
    }

    if let Some(mesh) = merge_transformed_meshes(&trunk_parts) {
        commands.spawn((
            crate::TrackSceneEntity,
            crate::perf::PerfCategory::Track,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(trunk_mat),
        ));
    }
    for (parts, mat) in foliage_parts.into_iter().zip(foliage_mats) {
        if let Some(mesh) = merge_transformed_meshes(&parts) {
            commands.spawn((
                crate::TrackSceneEntity,
                crate::perf::PerfCategory::Track,
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(mat),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track_mesh::ribbon::tests::assert_valid_triangle_mesh;
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn coastal_dune_dressing_respects_all_clearances() {
        let track = Track::zandvoort();
        let exclusions = ExclusionContext::from_track(&track);
        let fence_runs = fences::collect_sand_fence_runs(&track, &exclusions);
        let tufts = marram::collect_marram_tufts(&track, &exclusions, &fence_runs);
        let scrub = collect_coastal_scrub(&track, &exclusions);

        assert!(!tufts.is_empty(), "expected non-empty marram tufts");
        assert!(!fence_runs.is_empty(), "expected non-empty sand-fence runs");
        assert!(!scrub.is_empty(), "expected non-empty coastal scrub");

        for p in tufts
            .iter()
            .map(|t| t.pos)
            .chain(scrub.iter().map(|s| s.pos))
            .chain(fence_runs.iter().flat_map(|r| r.iter().copied()))
        {
            let proj = track.project_point(p);
            assert!(
                proj.lateral.abs() >= proj.barrier_offset + 4.2,
                "dune prop too close to track: lateral={}, barrier={}",
                proj.lateral,
                proj.barrier_offset
            );
            assert!(
                !crate::grandstands::is_inside_any_grandstand_footprint_in(
                    &exclusions.grandstands,
                    p
                ),
                "dune prop inside grandstand at {p:?}"
            );
            assert!(
                !exclusions.is_inside_pit_complex(p),
                "dune prop inside pit complex at {p:?}"
            );
            assert!(
                crate::track_mesh::coastline::signed_distance_to_shore(p) >= 10.0,
                "dune prop too close to shoreline at {p:?}"
            );
        }
    }

    #[test]
    fn spawn_coastal_dune_dressing_batches_valid_meshes() {
        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(Assets::<StandardMaterial>::default());

        let track = Track::zandvoort();
        world
            .run_system_once(
                move |mut c: Commands,
                      mut m: ResMut<Assets<Mesh>>,
                      mut mat: ResMut<Assets<StandardMaterial>>| {
                    spawn_coastal_dune_dressing(&mut c, &mut m, &mut mat, &track);
                },
            )
            .expect("spawn_coastal_dune_dressing should run");

        let count = world.query::<&Mesh3d>().iter(&world).count();
        assert!(
            (6..=10).contains(&count),
            "expected 6..=10 batched dune meshes, got {count}"
        );
        for (_, mesh) in world.resource::<Assets<Mesh>>().iter() {
            assert_valid_triangle_mesh(mesh);
        }
    }
}
