//! Dense stylized Black Forest pine canopy and trackside conifer groves.

use std::collections::HashMap;

use bevy::prelude::*;
use sim::Track;

use super::ribbon::merge_transformed_meshes;
use crate::grandstands::GrandstandPlacement;

/// Spawns trackside pine groves, upgrading Stuttgart Cup Ring to a dense multi-tiered
/// Black Forest conifer canopy while preserving the standard grove layout elsewhere.
pub(super) fn spawn_pine_groves(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
) {
    if track.samples.len() < 40 {
        return;
    }
    if track.id == sim::TrackId::StuttgartCupRing.id() {
        spawn_black_forest_canopy(commands, meshes, materials, track);
    } else if track.id == sim::TrackId::Zandvoort.id() {
        super::dunes::spawn_coastal_dune_dressing(commands, meshes, materials, track);
    } else {
        spawn_standard_pine_groves(commands, meshes, materials, track);
    }
}

fn spawn_standard_pine_groves(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
) {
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
    let cone_low_proto = fix_cone_normals(Cone::new(1.9, 3.8).mesh().resolution(8).build());
    let cone_high_proto = fix_cone_normals(Cone::new(1.35, 3.0).mesh().resolution(8).build());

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

    spawn_batched_forest(
        commands,
        meshes,
        trunk_mat,
        foliage_mats,
        trunk_parts,
        foliage_parts,
    );
}

#[derive(Clone, Copy)]
struct TreeInstance {
    pos: Vec2,
    scale: f32,
    yaw: f32,
    shade_idx: usize,
}

pub(super) struct ExclusionContext {
    pub(super) grandstands: Vec<GrandstandPlacement>,
    footbridges: Vec<super::footbridges::FootbridgePlacement>,
    pit_origin: Vec2,
    pit_cos: f32,
    pit_sin: f32,
    floodlights: Vec<Vec2>,
}

impl ExclusionContext {
    pub(super) fn from_track(track: &Track) -> Self {
        let s0 = &track.samples[0];
        let pit_origin = s0.pos + s0.tangent * 8.0 - s0.normal * 23.5;
        let pit_yaw = track.start_heading();
        let (pit_sin, pit_cos) = pit_yaw.sin_cos();

        let n = track.samples.len();
        let tower_count = 10usize;
        let mut floodlights = Vec::with_capacity(tower_count);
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
            floodlights.push(sample.pos + sample.normal * (side * tower_dist));
        }

        Self {
            grandstands: crate::grandstands::compute_grandstand_placements(track),
            footbridges: super::footbridges::compute_footbridge_placements(track),
            pit_origin,
            pit_cos,
            pit_sin,
            floodlights,
        }
    }

    pub(super) fn is_clear(&self, track: &Track, pos: Vec2) -> bool {
        let proj = track.project_point(pos);
        if proj.lateral.abs() < proj.barrier_offset + 4.2 {
            return false;
        }
        if crate::grandstands::is_inside_any_grandstand_footprint_in(&self.grandstands, pos)
            || self.is_near_grandstand(pos, 3.5)
            || super::footbridges::is_inside_any_footbridge_footprint(&self.footbridges, pos)
        {
            return false;
        }
        if self.is_inside_pit_complex(pos) {
            return false;
        }
        self.floodlights
            .iter()
            .all(|&tower| tower.distance_squared(pos) >= 4.5 * 4.5)
    }

    pub(super) fn is_near_grandstand(&self, pos: Vec2, margin: f32) -> bool {
        self.grandstands.iter().any(|gs| {
            let d = pos - gs.pos;
            let (s, c) = gs.yaw.sin_cos();
            let local_x = d.x * c - d.y * s;
            let local_z = d.x * s + d.y * c;
            local_x.abs() <= gs.length * 0.5 + margin && local_z.abs() <= gs.depth * 0.5 + margin
        })
    }

    pub(super) fn is_inside_pit_complex(&self, pos: Vec2) -> bool {
        let d = pos - self.pit_origin;
        let local_x = d.x * self.pit_cos - d.y * self.pit_sin;
        let local_z = d.x * self.pit_sin + d.y * self.pit_cos;
        (-38.0..=42.0).contains(&local_x) && (-16.0..=16.0).contains(&local_z)
    }
}

#[inline]
pub(super) fn hash_unit(a: i32, b: i32, seed: u32) -> f32 {
    let mut x = (a as u32)
        .wrapping_mul(0x9E37_79B9)
        .wrapping_add((b as u32).wrapping_mul(0x85EB_CA6B))
        .wrapping_add(seed.wrapping_mul(0xC2B2_AE35));
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    (x & 0x00FF_FFFF) as f32 / 16_777_215.0
}

pub(super) struct SpatialTreeGrid {
    cell_size: f32,
    cells: HashMap<(i32, i32), Vec<Vec2>>,
}

impl SpatialTreeGrid {
    pub(super) fn new(cell_size: f32) -> Self {
        Self {
            cell_size,
            cells: HashMap::new(),
        }
    }

    fn cell_key(&self, pos: Vec2) -> (i32, i32) {
        (
            (pos.x / self.cell_size).floor() as i32,
            (pos.y / self.cell_size).floor() as i32,
        )
    }

    pub(super) fn try_insert(&mut self, pos: Vec2, min_dist: f32) -> bool {
        let (cx, cz) = self.cell_key(pos);
        let min_sq = min_dist * min_dist;
        for dz in -1..=1 {
            for dx in -1..=1 {
                if let Some(list) = self.cells.get(&(cx + dx, cz + dz))
                    && list.iter().any(|&p| p.distance_squared(pos) < min_sq)
                {
                    return false;
                }
            }
        }
        self.cells.entry((cx, cz)).or_default().push(pos);
        true
    }
}

fn collect_black_forest_trees(track: &Track, exclusions: &ExclusionContext) -> Vec<TreeInstance> {
    const MIN_TREE_SPACING: f32 = 3.8;
    let mut grid = SpatialTreeGrid::new(MIN_TREE_SPACING);
    let mut trees = Vec::new();

    // Pass 1: Corridor-hugging hillside bands along both sides of the circuit.
    let ring_offsets = [6.2f32, 13.5, 22.0];
    for (idx, sample) in track.samples.iter().enumerate().step_by(5) {
        for (side_idx, &side) in [-1.0f32, 1.0f32].iter().enumerate() {
            for (ring_idx, &ring_dist) in ring_offsets.iter().enumerate() {
                let seed = (idx as u32)
                    .wrapping_mul(17)
                    .wrapping_add((side_idx as u32) * 31)
                    .wrapping_add((ring_idx as u32) * 53);
                if hash_unit(idx as i32, ring_idx as i32, seed + 1) < 0.22 {
                    continue;
                }
                let s_jitter = (hash_unit(idx as i32, side_idx as i32, seed + 2) - 0.5) * 4.6;
                let d_jitter = (hash_unit(ring_idx as i32, idx as i32, seed + 3) - 0.5) * 4.4;
                let dist = sample.barrier_offset_for_side(side) + ring_dist + d_jitter;
                let pos = sample.pos + sample.normal * (side * dist) + sample.tangent * s_jitter;
                if exclusions.is_clear(track, pos) && grid.try_insert(pos, MIN_TREE_SPACING) {
                    trees.push(make_tree_instance(pos, idx as i32, ring_idx as i32, seed));
                }
            }
        }
    }

    // Pass 2: Jittered hillside & infield fill across the circuit bounding box.
    let (mut min_x, mut max_x) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut min_z, mut max_z) = (f32::INFINITY, f32::NEG_INFINITY);
    for s in &track.samples {
        min_x = min_x.min(s.pos.x);
        max_x = max_x.max(s.pos.x);
        min_z = min_z.min(s.pos.y);
        max_z = max_z.max(s.pos.y);
    }
    let pad = 70.0;
    let step = 10.0;
    let gx_count = ((max_x - min_x + 2.0 * pad) / step).ceil() as i32;
    let gz_count = ((max_z - min_z + 2.0 * pad) / step).ceil() as i32;

    for gz in 0..=gz_count {
        for gx in 0..=gx_count {
            let density_roll = hash_unit(gx, gz, 901);
            if density_roll < 0.34 {
                continue;
            }
            let jx = (hash_unit(gx, gz, 911) - 0.5) * (step * 0.85);
            let jz = (hash_unit(gx, gz, 919) - 0.5) * (step * 0.85);
            let pos = Vec2::new(
                min_x - pad + gx as f32 * step + jx,
                min_z - pad + gz as f32 * step + jz,
            );
            if exclusions.is_clear(track, pos) && grid.try_insert(pos, MIN_TREE_SPACING) {
                trees.push(make_tree_instance(pos, gx, gz, 929));
            }
        }
    }

    trees
}

fn make_tree_instance(pos: Vec2, a: i32, b: i32, seed: u32) -> TreeInstance {
    let scale = 0.78 + hash_unit(a, b, seed + 11) * 0.67;
    let yaw = hash_unit(a, b, seed + 17) * std::f32::consts::TAU;
    let shade_idx = ((hash_unit(a, b, seed + 23) * 3.0) as usize).min(2);
    TreeInstance {
        pos,
        scale,
        yaw,
        shade_idx,
    }
}

fn spawn_black_forest_canopy(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
) {
    let exclusions = ExclusionContext::from_track(track);
    let trees = collect_black_forest_trees(track, &exclusions);

    let trunk_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.18, 0.12, 0.08),
        perceptual_roughness: 0.92,
        ..default()
    });
    let foliage_mats = [
        materials.add(StandardMaterial {
            base_color: Color::srgb(0.035, 0.125, 0.085),
            perceptual_roughness: 0.90,
            ..default()
        }),
        materials.add(StandardMaterial {
            base_color: Color::srgb(0.055, 0.165, 0.105),
            perceptual_roughness: 0.88,
            ..default()
        }),
        materials.add(StandardMaterial {
            base_color: Color::srgb(0.042, 0.135, 0.125),
            perceptual_roughness: 0.88,
            ..default()
        }),
    ];

    let trunk_proto = Cylinder::new(0.26, 2.0).mesh().resolution(7).build();
    let tier1_proto = fix_cone_normals(Cone::new(2.25, 3.4).mesh().resolution(7).build());
    let tier2_proto = fix_cone_normals(Cone::new(1.75, 3.1).mesh().resolution(7).build());
    let tier3_proto = fix_cone_normals(Cone::new(1.15, 2.7).mesh().resolution(7).build());

    let mut trunk_parts = Vec::with_capacity(trees.len());
    let mut foliage_parts: [Vec<(&Mesh, Transform)>; 3] = Default::default();

    for tree in &trees {
        let tree_y = track.terrain_height_at(tree.pos) - 0.30;
        let tree_tf = Transform::from_xyz(tree.pos.x, tree_y, tree.pos.y)
            .with_rotation(Quat::from_rotation_y(tree.yaw))
            .with_scale(Vec3::splat(tree.scale));

        trunk_parts.push((&trunk_proto, tree_tf * Transform::from_xyz(0.0, 1.0, 0.0)));
        let bucket = &mut foliage_parts[tree.shade_idx];
        bucket.push((&tier1_proto, tree_tf * Transform::from_xyz(0.0, 2.9, 0.0)));
        bucket.push((&tier2_proto, tree_tf * Transform::from_xyz(0.0, 4.7, 0.0)));
        bucket.push((&tier3_proto, tree_tf * Transform::from_xyz(0.0, 6.3, 0.0)));
    }

    spawn_batched_forest(
        commands,
        meshes,
        trunk_mat,
        foliage_mats,
        trunk_parts,
        foliage_parts,
    );
}

pub(super) fn fix_cone_normals(mut mesh: Mesh) -> Mesh {
    if let Some(bevy::mesh::VertexAttributeValues::Float32x3(normals)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_NORMAL)
    {
        for n in normals.iter_mut() {
            let v = Vec3::from_array(*n);
            if v.length_squared() < 1e-6 {
                *n = [0.0, 1.0, 0.0];
            }
        }
    }
    mesh
}

fn spawn_batched_forest(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    trunk_mat: Handle<StandardMaterial>,
    foliage_mats: [Handle<StandardMaterial>; 3],
    trunk_parts: Vec<(&Mesh, Transform)>,
    foliage_parts: [Vec<(&Mesh, Transform)>; 3],
) {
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

    fn make_forest_test_world() -> World {
        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(Assets::<StandardMaterial>::default());
        world
    }

    #[test]
    fn short_track_spawns_no_forest_meshes() {
        let mut world = make_forest_test_world();
        let mut empty = Track::test_pad();
        empty.samples.truncate(10);

        world
            .run_system_once(
                move |mut c: Commands,
                      mut m: ResMut<Assets<Mesh>>,
                      mut mat: ResMut<Assets<StandardMaterial>>| {
                    spawn_pine_groves(&mut c, &mut m, &mut mat, &empty);
                },
            )
            .expect("empty forest system should run");
        assert_eq!(world.query::<&Mesh3d>().iter(&world).count(), 0);
    }

    #[test]
    fn stuttgart_black_forest_spawns_four_batched_meshes_and_exceeds_zandvoort_density() {
        let mut stuttgart_world = make_forest_test_world();
        let stuttgart = Track::stuttgart_cup_ring();
        stuttgart_world
            .run_system_once(
                move |mut c: Commands,
                      mut m: ResMut<Assets<Mesh>>,
                      mut mat: ResMut<Assets<StandardMaterial>>| {
                    spawn_pine_groves(&mut c, &mut m, &mut mat, &stuttgart);
                },
            )
            .expect("stuttgart forest should spawn");
        assert_eq!(
            stuttgart_world
                .query::<&Mesh3d>()
                .iter(&stuttgart_world)
                .count(),
            4
        );

        let stuttgart_verts: usize = stuttgart_world
            .resource::<Assets<Mesh>>()
            .iter()
            .map(|(_, mesh)| {
                assert_valid_triangle_mesh(mesh);
                mesh.count_vertices()
            })
            .sum();

        let mut generic_world = make_forest_test_world();
        let mut generic_track = Track::zandvoort();
        generic_track.id = "generic_circuit".to_string();
        generic_world
            .run_system_once(
                move |mut c: Commands,
                      mut m: ResMut<Assets<Mesh>>,
                      mut mat: ResMut<Assets<StandardMaterial>>| {
                    spawn_pine_groves(&mut c, &mut m, &mut mat, &generic_track);
                },
            )
            .expect("generic forest should spawn");
        assert_eq!(
            generic_world
                .query::<&Mesh3d>()
                .iter(&generic_world)
                .count(),
            4
        );

        let generic_verts: usize = generic_world
            .resource::<Assets<Mesh>>()
            .iter()
            .map(|(_, mesh)| {
                assert_valid_triangle_mesh(mesh);
                mesh.count_vertices()
            })
            .sum();

        assert!(
            stuttgart_verts > generic_verts * 4,
            "Expected Stuttgart Black Forest ({stuttgart_verts} verts) to be much denser than standard groves ({generic_verts} verts)"
        );
    }

    #[test]
    fn zandvoort_dispatches_to_coastal_dune_dressing() {
        let mut zandvoort_world = make_forest_test_world();
        let zandvoort = Track::zandvoort();
        zandvoort_world
            .run_system_once(
                move |mut c: Commands,
                      mut m: ResMut<Assets<Mesh>>,
                      mut mat: ResMut<Assets<StandardMaterial>>| {
                    spawn_pine_groves(&mut c, &mut m, &mut mat, &zandvoort);
                },
            )
            .expect("zandvoort coastal dune dressing should spawn");
        let count = zandvoort_world
            .query::<&Mesh3d>()
            .iter(&zandvoort_world)
            .count();
        assert!(
            (6..=10).contains(&count),
            "expected 6..=10 batched dune meshes, got {count}"
        );
        for (_, mesh) in zandvoort_world.resource::<Assets<Mesh>>().iter() {
            assert_valid_triangle_mesh(mesh);
        }
    }

    #[test]
    fn black_forest_trees_respect_track_grandstand_and_pit_clearances() {
        let track = Track::stuttgart_cup_ring();
        let exclusions = ExclusionContext::from_track(&track);
        let trees = collect_black_forest_trees(&track, &exclusions);
        assert!(
            trees.len() >= 300,
            "Expected dense Black Forest canopy (>=300 trees), got {}",
            trees.len()
        );
        for tree in &trees {
            let proj = track.project_point(tree.pos);
            assert!(
                proj.lateral.abs() >= proj.barrier_offset + 4.2,
                "Tree too close to track corridor: lateral={}, barrier={}",
                proj.lateral,
                proj.barrier_offset
            );
            assert!(
                !crate::grandstands::is_inside_any_grandstand_footprint_in(
                    &exclusions.grandstands,
                    tree.pos
                ),
                "Tree inside grandstand footprint at {:?}",
                tree.pos
            );
            assert!(
                !exclusions.is_inside_pit_complex(tree.pos),
                "Tree inside pit complex at {:?}",
                tree.pos
            );
        }
    }
}
