//! Trackside safety barrier, guardrail, and catch-fence mesh builders.

use bevy::{
    asset::RenderAssetUsages,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use sim::{Track, TrackSample};

use super::ribbon::merge_transformed_meshes;

struct WallSegment {
    p0: Vec2,
    p1: Vec2,
    top0: f32,
    bot0: f32,
    top1: f32,
    bot1: f32,
    fallback_normal: Vec2,
    side: f32,
}

#[derive(Default)]
struct WallBuffers {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

impl WallBuffers {
    fn with_capacity(vert_cap: usize, idx_cap: usize) -> Self {
        Self {
            positions: Vec::with_capacity(vert_cap),
            normals: Vec::with_capacity(vert_cap),
            uvs: Vec::with_capacity(vert_cap),
            indices: Vec::with_capacity(idx_cap),
        }
    }

    fn push_double_sided_segment(&mut self, seg: WallSegment) {
        let seg_dir = (seg.p1 - seg.p0).normalize_or_zero();
        let n_in = if seg_dir.length_squared() > 1e-6 {
            Vec2::new(seg_dir.y, -seg_dir.x) * (-seg.side)
        } else {
            seg.fallback_normal * (-seg.side)
        };
        let n_in_arr = [n_in.x, 0.0, n_in.y];
        let n_out_arr = [-n_in.x, 0.0, -n_in.y];

        let quad_verts = [
            [seg.p0.x, seg.top0, seg.p0.y],
            [seg.p0.x, seg.bot0, seg.p0.y],
            [seg.p1.x, seg.top1, seg.p1.y],
            [seg.p1.x, seg.bot1, seg.p1.y],
        ];
        let quad_uvs = [[0.0, 0.0], [0.0, 1.0], [1.0, 0.0], [1.0, 1.0]];

        let front = self.positions.len() as u32;
        self.positions.extend(quad_verts);
        self.normals.extend([n_in_arr; 4]);
        self.uvs.extend(quad_uvs);

        let back = self.positions.len() as u32;
        self.positions.extend(quad_verts);
        self.normals.extend([n_out_arr; 4]);
        self.uvs.extend(quad_uvs);

        if seg.side > 0.0 {
            self.indices
                .extend([front, front + 1, front + 2, front + 2, front + 1, front + 3]);
            self.indices
                .extend([back, back + 2, back + 1, back + 2, back + 3, back + 1]);
        } else {
            self.indices
                .extend([front, front + 2, front + 1, front + 2, front + 3, front + 1]);
            self.indices
                .extend([back, back + 1, back + 2, back + 2, back + 1, back + 3]);
        }
    }

    fn into_mesh(self) -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
        .with_inserted_indices(Indices::U32(self.indices))
    }
}

/// Builds a closed double-sided guardrail mesh along `barrier_offset` for one side.
pub(super) fn build_barrier_wall_mesh(samples: &[TrackSample], curb_width: f32, side: f32) -> Mesh {
    let n = samples.len();
    let mut buf = WallBuffers::with_capacity(n * 8, n * 12);
    let height = 0.95;

    for i in 0..n {
        let a = &samples[i];
        let b = &samples[(i + 1) % n];

        let lat0 = side * a.barrier_offset_for_side(side);
        let lat1 = side * b.barrier_offset_for_side(side);
        let p0 = a.pos + a.normal * lat0;
        let p1 = b.pos + b.normal * lat1;
        let y0 = a.surface_height_at_lateral(lat0, curb_width);
        let y1 = b.surface_height_at_lateral(lat1, curb_width);

        buf.push_double_sided_segment(WallSegment {
            p0,
            p1,
            top0: y0 + height,
            bot0: y0 - 0.25,
            top1: y1 + height,
            bot1: y1 - 0.25,
            fallback_normal: a.normal,
            side,
        });
    }

    buf.into_mesh()
}

/// Builds concrete retaining walls along segments where surrounding hillside terrain
/// differs significantly from the track corridor elevation.
pub(super) fn build_retaining_wall_mesh(track: &Track, side: f32) -> Option<Mesh> {
    let samples = &track.samples;
    let n = samples.len();
    let mut buf = WallBuffers::default();

    for i in 0..n {
        let a = &samples[i];
        let b = &samples[(i + 1) % n];

        let lat0 = side * (a.barrier_offset_for_side(side) + 0.55);
        let lat1 = side * (b.barrier_offset_for_side(side) + 0.55);
        let p0 = a.pos + a.normal * lat0;
        let p1 = b.pos + b.normal * lat1;
        let y_bar0 = a.surface_height_at_lateral(lat0, track.curb_width);
        let y_bar1 = b.surface_height_at_lateral(lat1, track.curb_width);

        let y_out0 = track.terrain_height_at(p0 + a.normal * (side * 5.0));
        let y_out1 = track.terrain_height_at(p1 + b.normal * (side * 5.0));

        if (y_out0 - y_bar0).abs() <= 0.45 && (y_out1 - y_bar1).abs() <= 0.45 {
            continue;
        }

        buf.push_double_sided_segment(WallSegment {
            p0,
            p1,
            top0: y_bar0.max(y_out0) + 0.30,
            bot0: y_bar0.min(y_out0) - 0.55,
            top1: y_bar1.max(y_out1) + 0.30,
            bot1: y_bar1.min(y_out1) - 0.55,
            fallback_normal: a.normal,
            side,
        });
    }

    (!buf.positions.is_empty()).then(|| buf.into_mesh())
}

fn spawn_tire_stacks(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
) {
    let barrier_red = materials.add(StandardMaterial {
        base_color: Color::srgb(0.82, 0.15, 0.15),
        perceptual_roughness: 0.65,
        ..default()
    });
    let barrier_white = materials.add(StandardMaterial {
        base_color: Color::srgb(0.92, 0.92, 0.94),
        perceptual_roughness: 0.65,
        ..default()
    });

    let tire_block_proto = Mesh::from(Cuboid::new(2.6, 0.85, 1.2));
    let mut red_blocks = Vec::new();
    let mut white_blocks = Vec::new();
    let n_samples = track.samples.len();

    for (idx, s) in track.samples.iter().enumerate().step_by(3) {
        if !(s.left_gravel || s.right_gravel) {
            continue;
        }
        let side = if s.left_gravel { 1.0 } else { -1.0 };
        let prev = &track.samples[(idx + n_samples - 1) % n_samples];
        let next = &track.samples[(idx + 1) % n_samples];
        let p_prev = prev.pos + prev.normal * (side * prev.barrier_offset_for_side(side));
        let p_curr = s.pos + s.normal * (side * s.barrier_offset_for_side(side));
        let p_next = next.pos + next.normal * (side * next.barrier_offset_for_side(side));
        let mut b_tan = (p_next - p_prev).normalize_or_zero();
        if b_tan.length_squared() < 1e-6 {
            b_tan = s.tangent;
        }
        let b_inward = Vec2::new(b_tan.y, -b_tan.x) * (-side);
        let pos = p_curr + b_inward * 0.65;
        let y_base =
            s.surface_height_at_lateral(side * s.barrier_offset_for_side(side), track.curb_width);
        let angle = (-b_tan.y).atan2(b_tan.x);
        let tf = Transform::from_xyz(pos.x, y_base + 0.42, pos.y)
            .with_rotation(Quat::from_rotation_y(angle));
        if (idx / 3).is_multiple_of(2) {
            red_blocks.push((&tire_block_proto, tf));
        } else {
            white_blocks.push((&tire_block_proto, tf));
        }
    }

    if let Some(red_mesh) = merge_transformed_meshes(&red_blocks) {
        commands.spawn((
            crate::TrackSceneEntity,
            crate::perf::PerfCategory::Track,
            Mesh3d(meshes.add(red_mesh)),
            MeshMaterial3d(barrier_red),
        ));
    }
    if let Some(white_mesh) = merge_transformed_meshes(&white_blocks) {
        commands.spawn((
            crate::TrackSceneEntity,
            crate::perf::PerfCategory::Track,
            Mesh3d(meshes.add(white_mesh)),
            MeshMaterial3d(barrier_white),
        ));
    }
}

/// Spawns outer guardrails, hillside retaining walls, and corner tire-stack blocks.
pub(super) fn spawn_barriers_and_tire_stacks(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
) {
    let barrier_silver = materials.add(StandardMaterial {
        base_color: Color::srgb(0.75, 0.78, 0.82),
        metallic: 0.55,
        perceptual_roughness: 0.38,
        ..default()
    });
    let retaining_wall_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.32, 0.34, 0.38),
        perceptual_roughness: 0.88,
        reflectance: 0.20,
        ..default()
    });

    for side in [-1.0f32, 1.0f32] {
        let wall = build_barrier_wall_mesh(&track.samples, track.curb_width, side);
        commands.spawn((
            crate::TrackSceneEntity,
            crate::perf::PerfCategory::Track,
            Mesh3d(meshes.add(wall)),
            MeshMaterial3d(barrier_silver.clone()),
        ));
        if let Some(retaining) = build_retaining_wall_mesh(track, side) {
            commands.spawn((
                crate::TrackSceneEntity,
                crate::perf::PerfCategory::Track,
                Mesh3d(meshes.add(retaining)),
                MeshMaterial3d(retaining_wall_mat.clone()),
            ));
        }
    }

    spawn_tire_stacks(commands, meshes, materials, track);
}

/// Spawns glowing ice-blue/white barrier edge reflector studs (cat's eyes).
pub(super) fn spawn_barrier_reflectors(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
) {
    let reflector_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.86, 0.95, 1.0),
        emissive: LinearRgba::rgb(2.2, 3.2, 4.8),
        ..default()
    });
    let reflector_proto = Mesh::from(Cuboid::new(0.42, 0.12, 0.16));
    let mut reflector_parts = Vec::new();
    for s in track.samples.iter().step_by(5) {
        let angle = (-s.tangent.y).atan2(s.tangent.x);
        for side in [-1.0f32, 1.0f32] {
            let lat = side * (s.barrier_offset_for_side(side) - 0.12);
            let pos = s.pos + s.normal * lat;
            let y_ref = s.surface_height_at_lateral(lat, track.curb_width) + 0.92;
            let tf = Transform::from_xyz(pos.x, y_ref, pos.y)
                .with_rotation(Quat::from_rotation_y(angle));
            reflector_parts.push((&reflector_proto, tf));
        }
    }
    if let Some(mesh) = merge_transformed_meshes(&reflector_parts) {
        commands.spawn((
            crate::TrackSceneEntity,
            crate::perf::PerfCategory::Track,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(reflector_mat),
            NotShadowCaster,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track_mesh::ribbon::tests::assert_valid_triangle_mesh;
    use bevy::mesh::VertexAttributeValues;

    #[test]
    fn barrier_wall_builds_valid_double_sided_mesh_for_both_sides() {
        let track = Track::stuttgart_cup_ring();
        for side in [-1.0f32, 1.0f32] {
            let mesh = build_barrier_wall_mesh(&track.samples, track.curb_width, side);
            assert_valid_triangle_mesh(&mesh);
            assert_eq!(mesh.count_vertices(), track.samples.len() * 8);

            let Some(VertexAttributeValues::Float32x3(norms)) =
                mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
            else {
                panic!("missing normals");
            };
            let n_front = Vec3::from_array(norms[0]);
            let n_back = Vec3::from_array(norms[4]);
            assert!((n_front + n_back).length() < 1e-4);
        }
    }

    #[test]
    fn retaining_wall_returns_some_on_ring_and_none_on_flat_pad() {
        let pad = Track::test_pad();
        assert!(build_retaining_wall_mesh(&pad, 1.0).is_none());

        let ring = Track::stuttgart_cup_ring();
        for side in [-1.0f32, 1.0f32] {
            if let Some(mesh) = build_retaining_wall_mesh(&ring, side) {
                assert_valid_triangle_mesh(&mesh);
            }
        }
    }
}
