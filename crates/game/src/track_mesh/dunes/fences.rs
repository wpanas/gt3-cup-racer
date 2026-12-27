//! Wooden slat sand-fence geometry and placement for Circuit Zandvoort dunes.

use bevy::prelude::*;
use sim::Track;

use super::dune_surface_y;
use crate::track_mesh::{
    forest::{ExclusionContext, hash_unit},
    ribbon::merge_transformed_meshes,
};

pub(super) fn collect_sand_fence_runs(
    track: &Track,
    exclusions: &ExclusionContext,
) -> Vec<Vec<Vec2>> {
    let mut runs = Vec::new();
    let n = track.samples.len();

    for (side_i, &side) in [-1.0f32, 1.0f32].iter().enumerate() {
        let mut current: Vec<Vec2> = Vec::new();
        for idx in (0..n).step_by(3) {
            let phase = (idx as f32 / n as f32) * std::f32::consts::TAU * 6.0 + side_i as f32 * 1.4;
            let gap_wave = (phase * 1.7 + side_i as f32 * 0.9).sin();
            if gap_wave < -0.25 {
                if current.len() >= 4 {
                    runs.push(std::mem::take(&mut current));
                } else {
                    current.clear();
                }
                continue;
            }

            let sample = &track.samples[idx];
            let base_offset = 12.5 + 3.5 * phase.sin() + (side_i as f32) * 2.0;
            let pos = sample.pos
                + sample.normal * (side * (sample.barrier_offset_for_side(side) + base_offset));
            let proj = track.project_point(pos);
            let clear = exclusions.is_clear(track, pos)
                && proj.lateral.abs() >= proj.barrier_offset + 6.0
                && !exclusions.is_near_grandstand(pos, 5.0)
                && crate::track_mesh::coastline::signed_distance_to_shore(pos) >= 10.0;

            if clear {
                current.push(pos);
            } else if current.len() >= 4 {
                runs.push(std::mem::take(&mut current));
            } else {
                current.clear();
            }
        }
        if current.len() >= 4 {
            runs.push(current);
        }
    }

    runs
}

pub(super) fn spawn_sand_fences(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
    runs: &[Vec<Vec2>],
) {
    let slat_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.46, 0.35, 0.24),
        perceptual_roughness: 0.92,
        reflectance: 0.08,
        ..default()
    });
    let rail_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.34, 0.26, 0.19),
        perceptual_roughness: 0.88,
        reflectance: 0.10,
        ..default()
    });

    let slat_proto = Mesh::from(Cuboid::new(0.06, 1.15, 0.12));
    let post_proto = Mesh::from(Cuboid::new(0.14, 1.30, 0.14));
    let rail_proto = Mesh::from(Cuboid::new(1.0, 0.055, 0.045));

    let mut slat_parts = Vec::new();
    let mut rail_parts = Vec::new();

    for (run_idx, run) in runs.iter().enumerate() {
        let mut accum_dist = 0.0f32;
        for seg_idx in 0..run.len().saturating_sub(1) {
            let a2 = run[seg_idx];
            let b2 = run[seg_idx + 1];
            let seg2 = b2 - a2;
            let len2 = seg2.length();
            if len2 < 0.3 {
                continue;
            }
            let a3 = Vec3::new(a2.x, dune_surface_y(track, a2), a2.y);
            let b3 = Vec3::new(b2.x, dune_surface_y(track, b2), b2.y);
            let seg3 = b3 - a3;
            let len3 = seg3.length();
            let dir3 = seg3 / len3;
            let yaw = (-seg2.y).atan2(seg2.x);

            let slat_count = ((len2 / 0.38).round() as usize).max(1);
            for s_i in 0..slat_count {
                let t = (s_i as f32 + 0.5) / slat_count as f32;
                let p2 = a2.lerp(b2, t);
                let y = dune_surface_y(track, p2) - 0.12;
                let seed = (run_idx as u32)
                    .wrapping_mul(193)
                    .wrapping_add((seg_idx as u32) * 31)
                    .wrapping_add(s_i as u32);
                let h_jit = (hash_unit(seg_idx as i32, s_i as i32, seed) - 0.5) * 0.10;
                let lean = (hash_unit(s_i as i32, seg_idx as i32, seed + 5) - 0.5) * 0.08;
                let rot = Quat::from_rotation_y(yaw) * Quat::from_rotation_z(lean);
                let tf = Transform::from_xyz(p2.x, y + 0.575 + h_jit, p2.y).with_rotation(rot);
                slat_parts.push((&slat_proto, tf));
            }

            accum_dist += len2;
            if seg_idx == 0 || accum_dist >= 3.2 {
                accum_dist = 0.0;
                let py = a3.y - 0.12 + 0.65;
                let tf =
                    Transform::from_xyz(a3.x, py, a3.z).with_rotation(Quat::from_rotation_y(yaw));
                slat_parts.push((&post_proto, tf));
            }

            let mid3 = (a3 + b3) * 0.5;
            let rail_rot = Quat::from_rotation_arc(Vec3::X, dir3);
            for rail_h in [0.38f32, 0.84f32] {
                let tf = Transform::from_xyz(mid3.x, mid3.y + rail_h, mid3.z)
                    .with_rotation(rail_rot)
                    .with_scale(Vec3::new(len3, 1.0, 1.0));
                rail_parts.push((&rail_proto, tf));
            }
        }
    }

    if let Some(mesh) = merge_transformed_meshes(&slat_parts) {
        commands.spawn((
            crate::TrackSceneEntity,
            crate::perf::PerfCategory::Track,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(slat_mat),
        ));
    }
    if let Some(mesh) = merge_transformed_meshes(&rail_parts) {
        commands.spawn((
            crate::TrackSceneEntity,
            crate::perf::PerfCategory::Track,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(rail_mat),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::textures::TerrainSurfaceKind;

    #[test]
    fn sand_fence_runs_follow_sampled_dune_terrain() {
        let track = Track::zandvoort();
        let exclusions = ExclusionContext::from_track(&track);
        let runs = collect_sand_fence_runs(&track, &exclusions);
        assert_ne!(runs.len(), 0);
        for run in &runs {
            assert!(run.len() >= 4, "fence run too short: {}", run.len());
            for &pt in run {
                let y = dune_surface_y(&track, pt);
                let expected = crate::track_mesh::terrain::sampled_terrain_height(
                    &track,
                    pt,
                    TerrainSurfaceKind::CoastalSandDunes,
                ) - 0.055;
                assert!(y.is_finite());
                assert!((y - expected).abs() < 1e-5);
            }
        }
    }
}
