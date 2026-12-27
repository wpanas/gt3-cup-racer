//! Marram dune-grass cluster geometry and placement for Circuit Zandvoort.

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use sim::Track;

use super::dune_surface_y;
use crate::track_mesh::{
    forest::{ExclusionContext, SpatialTreeGrid, hash_unit},
    ribbon::merge_transformed_meshes,
};

#[derive(Clone, Copy)]
pub(super) struct TuftInstance {
    pub pos: Vec2,
    pub xz_scale: f32,
    pub y_scale: f32,
    pub yaw: f32,
    pub bucket: usize,
}

/// Builds a low-poly 3D splayed marram grass tuft with 9 tapered 3-sided spear blades.
pub(super) fn build_marram_tuft_mesh() -> Mesh {
    let blade_count = 9usize;
    let mut positions: Vec<[f32; 3]> = Vec::with_capacity(blade_count * 9);
    let mut normals: Vec<[f32; 3]> = Vec::with_capacity(blade_count * 9);
    let mut uvs: Vec<[f32; 2]> = Vec::with_capacity(blade_count * 9);
    let mut indices: Vec<u32> = Vec::with_capacity(blade_count * 9);

    for i in 0..blade_count {
        let fi = i as f32;
        let az = fi * (std::f32::consts::TAU / blade_count as f32)
            + (hash_unit(i as i32, 3, 41) - 0.5) * 0.35;
        let pitch = (24.0 + hash_unit(i as i32, 7, 43) * 28.0).to_radians();
        let height = 0.85 + hash_unit(i as i32, 11, 47) * 0.70;
        let spread = height * pitch.sin();
        let tip_y = height * pitch.cos();

        let (sin_az, cos_az) = az.sin_cos();
        let dir = Vec2::new(cos_az, sin_az);
        let perp = Vec2::new(-sin_az, cos_az);

        let base_center = dir * 0.06;
        let half_w = 0.085;
        let p0 = Vec3::new(
            base_center.x - perp.x * half_w,
            0.0,
            base_center.y - perp.y * half_w,
        );
        let p1 = Vec3::new(
            base_center.x + perp.x * half_w,
            0.0,
            base_center.y + perp.y * half_w,
        );
        let p2 = Vec3::new(
            base_center.x + dir.x * 0.09,
            0.0,
            base_center.y + dir.y * 0.09,
        );
        let tip = Vec3::new(dir.x * spread, tip_y, dir.y * spread);

        let faces = [(p0, p1, tip), (p1, p2, tip), (p2, p0, tip)];
        for (a, b, c) in faces {
            let n = (b - a).cross(c - a).normalize_or_zero();
            let base = positions.len() as u32;
            positions.extend([a.to_array(), b.to_array(), c.to_array()]);
            normals.extend([n.to_array(), n.to_array(), n.to_array()]);
            uvs.extend([[0.0, 0.0], [1.0, 0.0], [0.5, 1.0]]);
            indices.extend([base, base + 1, base + 2]);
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

struct TuftClusterSpec {
    center: Vec2,
    count: usize,
    max_radius: f32,
    seed: u32,
}

fn push_tuft_cluster(
    spec: TuftClusterSpec,
    track: &Track,
    exclusions: &ExclusionContext,
    grid: &mut SpatialTreeGrid,
    out: &mut Vec<TuftInstance>,
) {
    for k in 0..spec.count {
        let ang = hash_unit(k as i32, spec.count as i32, spec.seed + 1) * std::f32::consts::TAU;
        let rad = 0.6 + hash_unit(k as i32, spec.count as i32, spec.seed + 2) * spec.max_radius;
        let pos = spec.center + Vec2::new(ang.cos(), ang.sin()) * rad;
        if !exclusions.is_clear(track, pos)
            || crate::track_mesh::coastline::signed_distance_to_shore(pos) < 10.0
            || !grid.try_insert(pos, 1.05)
        {
            continue;
        }
        let xz_scale = 1.10 + hash_unit(k as i32, 19, spec.seed + 3) * 0.95;
        let y_scale = 0.90 + hash_unit(k as i32, 23, spec.seed + 4) * 0.75;
        let yaw = hash_unit(k as i32, 29, spec.seed + 5) * std::f32::consts::TAU;
        let bucket = ((hash_unit(k as i32, 31, spec.seed + 6) * 3.0) as usize).min(2);
        out.push(TuftInstance {
            pos,
            xz_scale,
            y_scale,
            yaw,
            bucket,
        });
    }
}

pub(super) fn collect_marram_tufts(
    track: &Track,
    exclusions: &ExclusionContext,
    fence_runs: &[Vec<Vec2>],
) -> Vec<TuftInstance> {
    let mut grid = SpatialTreeGrid::new(1.05);
    let mut tufts = Vec::new();

    // Pass 1: Corridor-adjacent dune slopes along both sides of the circuit.
    for (idx, sample) in track.samples.iter().enumerate().step_by(4) {
        for (side_i, &side) in [-1.0f32, 1.0f32].iter().enumerate() {
            let seed = (idx as u32)
                .wrapping_mul(37)
                .wrapping_add((side_i as u32) * 71);
            if hash_unit(idx as i32, side_i as i32, seed + 10) < 0.15 {
                continue;
            }
            let offset = 5.5 + hash_unit(idx as i32, side_i as i32, seed + 11) * 20.5;
            let s_jit = (hash_unit(idx as i32, side_i as i32, seed + 12) - 0.5) * 4.0;
            let center = sample.pos
                + sample.normal * (side * (sample.barrier_offset_for_side(side) + offset))
                + sample.tangent * s_jit;
            if !exclusions.is_clear(track, center) {
                continue;
            }
            let count = 8 + (hash_unit(idx as i32, side_i as i32, seed + 13) * 7.9) as usize;
            let radius = 2.5 + hash_unit(idx as i32, side_i as i32, seed + 14) * 4.5;
            push_tuft_cluster(
                TuftClusterSpec {
                    center,
                    count,
                    max_radius: radius,
                    seed: seed + 20,
                },
                track,
                exclusions,
                &mut grid,
                &mut tufts,
            );
        }
    }

    // Pass 2: Jittered bounding-box dune fill.
    let (min_x, max_x, min_z, max_z) = track_bounds(track);
    let pad = 65.0;
    let step = 16.0;
    let gx_count = ((max_x - min_x + 2.0 * pad) / step).ceil() as i32;
    let gz_count = ((max_z - min_z + 2.0 * pad) / step).ceil() as i32;
    for gz in 0..=gz_count {
        for gx in 0..=gx_count {
            if hash_unit(gx, gz, 503) > 0.45 {
                continue;
            }
            let jx = (hash_unit(gx, gz, 509) - 0.5) * step * 0.8;
            let jz = (hash_unit(gx, gz, 521) - 0.5) * step * 0.8;
            let center = Vec2::new(
                min_x - pad + gx as f32 * step + jx,
                min_z - pad + gz as f32 * step + jz,
            );
            if !exclusions.is_clear(track, center) {
                continue;
            }
            let seed = (gx as u32)
                .wrapping_mul(131)
                .wrapping_add((gz as u32).wrapping_mul(257));
            let count = 7 + (hash_unit(gx, gz, 523) * 6.9) as usize;
            let radius = 2.5 + hash_unit(gx, gz, 541) * 4.5;
            push_tuft_cluster(
                TuftClusterSpec {
                    center,
                    count,
                    max_radius: radius,
                    seed,
                },
                track,
                exclusions,
                &mut grid,
                &mut tufts,
            );
        }
    }

    // Pass 3: Sparse tufts nestled at the base of sand-fences.
    for (run_idx, run) in fence_runs.iter().enumerate() {
        for (pt_idx, &pt) in run.iter().enumerate().step_by(3) {
            let seed = (run_idx as u32)
                .wrapping_mul(97)
                .wrapping_add((pt_idx as u32) * 19);
            let ang = hash_unit(run_idx as i32, pt_idx as i32, seed) * std::f32::consts::TAU;
            let pos = pt + Vec2::new(ang.cos(), ang.sin()) * 0.65;
            if exclusions.is_clear(track, pos)
                && crate::track_mesh::coastline::signed_distance_to_shore(pos) >= 10.0
                && grid.try_insert(pos, 1.05)
            {
                tufts.push(TuftInstance {
                    pos,
                    xz_scale: 0.78 + hash_unit(pt_idx as i32, 3, seed + 1) * 0.42,
                    y_scale: 0.70 + hash_unit(pt_idx as i32, 5, seed + 2) * 0.45,
                    yaw: ang,
                    bucket: (run_idx + pt_idx) % 3,
                });
            }
        }
    }

    tufts
}

pub(super) fn spawn_marram_grass(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
    tufts: &[TuftInstance],
) {
    let tuft_mats = [
        materials.add(StandardMaterial {
            base_color: Color::srgb(0.42, 0.48, 0.28),
            perceptual_roughness: 0.90,
            reflectance: 0.08,
            ..default()
        }),
        materials.add(StandardMaterial {
            base_color: Color::srgb(0.32, 0.40, 0.22),
            perceptual_roughness: 0.92,
            reflectance: 0.08,
            ..default()
        }),
        materials.add(StandardMaterial {
            base_color: Color::srgb(0.24, 0.32, 0.19),
            perceptual_roughness: 0.92,
            reflectance: 0.06,
            ..default()
        }),
    ];

    let proto = build_marram_tuft_mesh();
    let mut buckets: [Vec<(&Mesh, Transform)>; 3] = Default::default();
    for tuft in tufts {
        let y = dune_surface_y(track, tuft.pos) - 0.06;
        let tf = Transform::from_xyz(tuft.pos.x, y, tuft.pos.y)
            .with_rotation(Quat::from_rotation_y(tuft.yaw))
            .with_scale(Vec3::new(tuft.xz_scale, tuft.y_scale, tuft.xz_scale));
        buckets[tuft.bucket].push((&proto, tf));
    }

    for (parts, mat) in buckets.into_iter().zip(tuft_mats) {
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

fn track_bounds(track: &Track) -> (f32, f32, f32, f32) {
    let (mut min_x, mut max_x) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut min_z, mut max_z) = (f32::INFINITY, f32::NEG_INFINITY);
    for s in &track.samples {
        min_x = min_x.min(s.pos.x);
        max_x = max_x.max(s.pos.x);
        min_z = min_z.min(s.pos.y);
        max_z = max_z.max(s.pos.y);
    }
    (min_x, max_x, min_z, max_z)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track_mesh::ribbon::tests::assert_valid_triangle_mesh;

    #[test]
    fn marram_tuft_mesh_is_valid_triangle_mesh() {
        let mesh = build_marram_tuft_mesh();
        assert_valid_triangle_mesh(&mesh);
        assert_eq!(mesh.count_vertices(), 9 * 9);
    }
}
