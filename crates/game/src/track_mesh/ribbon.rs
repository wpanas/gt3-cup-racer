//! Track-aligned quad ribbon mesh builder (`RibbonBuffers`) and mesh-merge helper.

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};
use sim::TrackSample;

/// Accumulator for track-aligned ribbon quad meshes with optional vertex colors.
#[derive(Default)]
pub(super) struct RibbonBuffers {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub colors: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
}

impl RibbonBuffers {
    pub fn with_capacity(vert_cap: usize, idx_cap: usize) -> Self {
        Self {
            positions: Vec::with_capacity(vert_cap),
            normals: Vec::with_capacity(vert_cap),
            uvs: Vec::with_capacity(vert_cap),
            colors: Vec::new(),
            indices: Vec::with_capacity(idx_cap),
        }
    }

    pub fn push_segment(
        &mut self,
        a: &TrackSample,
        b: &TrackSample,
        lat_a: (f32, f32),
        lat_b: (f32, f32),
        curb_width: f32,
        y_offset: f32,
        inv_tile: f32,
    ) -> [(f32, f32); 4] {
        let (a_r, a_l) = lat_a;
        let (b_r, b_l) = lat_b;

        let l0 = a.pos + a.normal * a_l;
        let r0 = a.pos + a.normal * a_r;
        let l1 = b.pos + b.normal * b_l;
        let r1 = b.pos + b.normal * b_r;

        let yl0 = a.surface_height_at_lateral(a_l, curb_width);
        let yr0 = a.surface_height_at_lateral(a_r, curb_width);
        let yl1 = b.surface_height_at_lateral(b_l, curb_width);
        let yr1 = b.surface_height_at_lateral(b_r, curb_width);

        let nl0 = a.surface_normal_3d(a_l, curb_width);
        let nr0 = a.surface_normal_3d(a_r, curb_width);
        let nl1 = b.surface_normal_3d(b_l, curb_width);
        let nr1 = b.surface_normal_3d(b_r, curb_width);

        let base = self.positions.len() as u32;
        self.positions.extend([
            [l0.x, yl0 + y_offset, l0.y],
            [r0.x, yr0 + y_offset, r0.y],
            [l1.x, yl1 + y_offset, l1.y],
            [r1.x, yr1 + y_offset, r1.y],
        ]);
        self.normals.extend([
            [nl0.x, nl0.y, nl0.z],
            [nr0.x, nr0.y, nr0.z],
            [nl1.x, nl1.y, nl1.z],
            [nr1.x, nr1.y, nr1.z],
        ]);
        self.uvs.extend([
            [l0.x * inv_tile, l0.y * inv_tile],
            [r0.x * inv_tile, r0.y * inv_tile],
            [l1.x * inv_tile, l1.y * inv_tile],
            [r1.x * inv_tile, r1.y * inv_tile],
        ]);
        self.indices
            .extend([base, base + 1, base + 2, base + 2, base + 1, base + 3]);

        [(yl0, nl0.y), (yr0, nr0.y), (yl1, nl1.y), (yr1, nr1.y)]
    }

    pub fn into_mesh(self, with_tangents: bool) -> Mesh {
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
        .with_inserted_indices(Indices::U32(self.indices));
        if !self.colors.is_empty() {
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.colors);
        }
        if with_tangents {
            let _ = mesh.generate_tangents();
        }
        mesh
    }
}

/// Builds a closed continuous 3D ribbon mesh from sample lateral offsets `(right, left)`
/// with seamless world-space XZ UVs, true 3D surface normals, and precomputed tangents.
pub(super) fn build_closed_ribbon_mesh(
    samples: &[TrackSample],
    curb_width: f32,
    y_offset: f32,
    tile_meters: f32,
    offsets: impl Fn(&TrackSample) -> (f32, f32),
) -> Mesh {
    let n = samples.len();
    let mut buf = RibbonBuffers::with_capacity(n * 4, n * 6);
    let inv_tile = 1.0 / tile_meters.max(0.1);

    for i in 0..n {
        let a = &samples[i];
        let b = &samples[(i + 1) % n];
        buf.push_segment(a, b, offsets(a), offsets(b), curb_width, y_offset, inv_tile);
    }

    buf.into_mesh(true)
}

fn spans_crease(lat_a: (f32, f32), lat_b: (f32, f32), crease_a: f32, crease_b: f32) -> bool {
    lat_a.0 < crease_a - 1e-3
        && lat_a.1 > crease_a + 1e-3
        && lat_b.0 < crease_b - 1e-3
        && lat_b.1 > crease_b + 1e-3
}

/// Builds a conditional 3D ribbon mesh (e.g. gravel traps, FIA runoff aprons), splitting along
/// the banking crease `±(half_width + curb_width)` so chord triangles never dip below shoulders.
pub(super) fn build_conditional_ribbon_mesh(
    samples: &[TrackSample],
    curb_width: f32,
    y_offset: f32,
    tile_meters: f32,
    predicate: impl Fn(&TrackSample) -> bool,
    offsets: impl Fn(&TrackSample) -> (f32, f32),
) -> Option<Mesh> {
    let n = samples.len();
    let mut buf = RibbonBuffers::default();
    let inv_tile = 1.0 / tile_meters.max(0.1);

    for i in 0..n {
        let a = &samples[i];
        if !predicate(a) {
            continue;
        }
        let b = &samples[(i + 1) % n];
        let lat_a = offsets(a);
        let lat_b = offsets(b);

        let a_cp = a.half_width + curb_width;
        let b_cp = b.half_width + curb_width;
        if spans_crease(lat_a, lat_b, a_cp, b_cp) {
            buf.push_segment(
                a,
                b,
                (lat_a.0, a_cp),
                (lat_b.0, b_cp),
                curb_width,
                y_offset,
                inv_tile,
            );
            buf.push_segment(
                a,
                b,
                (a_cp, lat_a.1),
                (b_cp, lat_b.1),
                curb_width,
                y_offset,
                inv_tile,
            );
        } else if spans_crease(lat_a, lat_b, -a_cp, -b_cp) {
            buf.push_segment(
                a,
                b,
                (lat_a.0, -a_cp),
                (lat_b.0, -b_cp),
                curb_width,
                y_offset,
                inv_tile,
            );
            buf.push_segment(
                a,
                b,
                (-a_cp, lat_a.1),
                (-b_cp, lat_b.1),
                curb_width,
                y_offset,
                inv_tile,
            );
        } else {
            buf.push_segment(a, b, lat_a, lat_b, curb_width, y_offset, inv_tile);
        }
    }

    (!buf.positions.is_empty()).then(|| buf.into_mesh(true))
}

fn push_curb_quad(
    buf: &mut RibbonBuffers,
    a: &TrackSample,
    b: &TrackSample,
    lat_a: (f32, f32),
    lat_b: (f32, f32),
    y_a: f32,
    y_b: f32,
    curb_width: f32,
) {
    let (a_r, a_l) = lat_a;
    let (b_r, b_l) = lat_b;
    let l0 = a.pos + a.normal * a_l;
    let r0 = a.pos + a.normal * a_r;
    let l1 = b.pos + b.normal * b_l;
    let r1 = b.pos + b.normal * b_r;

    let yl0 = a.surface_height_at_lateral(a_l, curb_width) + y_a;
    let yr0 = a.surface_height_at_lateral(a_r, curb_width) + y_a;
    let yl1 = b.surface_height_at_lateral(b_l, curb_width) + y_b;
    let yr1 = b.surface_height_at_lateral(b_r, curb_width) + y_b;

    let nl0 = a.surface_normal_3d(a_l, curb_width);
    let nr0 = a.surface_normal_3d(a_r, curb_width);
    let nl1 = b.surface_normal_3d(b_l, curb_width);
    let nr1 = b.surface_normal_3d(b_r, curb_width);

    let base = buf.positions.len() as u32;
    buf.positions.extend([
        [l0.x, yl0, l0.y],
        [r0.x, yr0, r0.y],
        [l1.x, yl1, l1.y],
        [r1.x, yr1, r1.y],
    ]);
    buf.normals.extend([
        [nl0.x, nl0.y, nl0.z],
        [nr0.x, nr0.y, nr0.z],
        [nl1.x, nl1.y, nl1.z],
        [nr1.x, nr1.y, nr1.z],
    ]);
    buf.uvs
        .extend([[0.0, 0.0], [0.0, 1.0], [1.0, 0.0], [1.0, 1.0]]);
    buf.indices
        .extend([base, base + 1, base + 2, base + 2, base + 1, base + 3]);
}

/// Builds alternating red or white raised apex curb segments with tapered entry/exit ends.
pub(super) fn build_curb_mesh(
    samples: &[TrackSample],
    curb_width: f32,
    want_red: bool,
) -> Option<Mesh> {
    let n = samples.len();
    let mut buf = RibbonBuffers::default();
    let (y_full, y_taper) = (0.035, 0.008);

    for i in 0..n {
        if i.is_multiple_of(2) != want_red {
            continue;
        }
        let prev = &samples[(i + n - 1) % n];
        let a = &samples[i];
        let b = &samples[(i + 1) % n];

        for (enabled, prev_enabled, next_enabled, sign) in [
            (a.left_curb, prev.left_curb, b.left_curb, 1.0f32),
            (a.right_curb, prev.right_curb, b.right_curb, -1.0f32),
        ] {
            if !enabled {
                continue;
            }
            let (width_a, y_a) = if !prev_enabled && next_enabled {
                (0.0, y_taper)
            } else {
                (curb_width, y_full)
            };
            let (width_b, y_b) = if prev_enabled && !next_enabled {
                (0.0, y_taper)
            } else {
                (curb_width, y_full)
            };

            let (in_a, out_a) = (a.half_width * sign, (a.half_width + width_a) * sign);
            let (in_b, out_b) = (b.half_width * sign, (b.half_width + width_b) * sign);
            let lat_a = if sign > 0.0 {
                (in_a, out_a)
            } else {
                (out_a, in_a)
            };
            let lat_b = if sign > 0.0 {
                (in_b, out_b)
            } else {
                (out_b, in_b)
            };
            push_curb_quad(&mut buf, a, b, lat_a, lat_b, y_a, y_b, curb_width);
        }
    }

    (!buf.positions.is_empty()).then(|| buf.into_mesh(false))
}

/// Merges transformed mesh instances into a single `TriangleList` mesh for batched draw calls.
pub(crate) fn merge_transformed_meshes(parts: &[(&Mesh, Transform)]) -> Option<Mesh> {
    if parts.is_empty() {
        return None;
    }
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    for (mesh, tf) in parts {
        let Some(VertexAttributeValues::Float32x3(pos_attr)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            continue;
        };
        let norm_attr = match mesh.attribute(Mesh::ATTRIBUTE_NORMAL) {
            Some(VertexAttributeValues::Float32x3(n)) => Some(n.as_slice()),
            _ => None,
        };
        let uv_attr = match mesh.attribute(Mesh::ATTRIBUTE_UV_0) {
            Some(VertexAttributeValues::Float32x2(u)) => Some(u.as_slice()),
            _ => None,
        };

        let base = positions.len() as u32;
        let inv_scale = Vec3::new(
            if tf.scale.x.abs() > 1e-6 {
                1.0 / tf.scale.x
            } else {
                1.0
            },
            if tf.scale.y.abs() > 1e-6 {
                1.0 / tf.scale.y
            } else {
                1.0
            },
            if tf.scale.z.abs() > 1e-6 {
                1.0 / tf.scale.z
            } else {
                1.0
            },
        );

        for (idx, &p) in pos_attr.iter().enumerate() {
            positions.push(tf.transform_point(Vec3::from_array(p)).to_array());
            let n = norm_attr
                .and_then(|a| a.get(idx))
                .copied()
                .unwrap_or([0.0, 1.0, 0.0]);
            let wn = (tf.rotation * (Vec3::from_array(n) * inv_scale)).normalize_or_zero();
            normals.push(wn.to_array());
            uvs.push(
                uv_attr
                    .and_then(|a| a.get(idx))
                    .copied()
                    .unwrap_or([0.0, 0.0]),
            );
        }

        match mesh.indices() {
            Some(Indices::U16(idxs)) => indices.extend(idxs.iter().map(|&i| base + u32::from(i))),
            Some(Indices::U32(idxs)) => indices.extend(idxs.iter().map(|&i| base + i)),
            None => indices.extend((0..pos_attr.len() as u32).map(|i| base + i)),
        }
    }

    if positions.is_empty() {
        return None;
    }

    Some(
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_indices(Indices::U32(indices)),
    )
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use sim::Track;

    pub(in crate::track_mesh) fn assert_valid_triangle_mesh(mesh: &Mesh) {
        let Some(VertexAttributeValues::Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("mesh missing Float32x3 positions");
        };
        let Some(VertexAttributeValues::Float32x3(norm)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!("mesh missing Float32x3 normals");
        };
        let Some(VertexAttributeValues::Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0)
        else {
            panic!("mesh missing Float32x2 UVs");
        };
        assert_eq!(pos.len(), norm.len(), "position/normal count mismatch");
        assert_eq!(pos.len(), uv.len(), "position/uv count mismatch");
        assert!(!pos.is_empty(), "mesh has zero vertices");

        for p in pos {
            assert!(p.iter().all(|v| v.is_finite()), "non-finite position {p:?}");
        }
        for n in norm {
            assert!(n.iter().all(|v| v.is_finite()), "non-finite normal {n:?}");
            let len = Vec3::from_array(*n).length();
            assert!(
                (len - 1.0).abs() < 1e-2,
                "non-unit normal {n:?} (len={len})"
            );
        }

        let Some(Indices::U32(idxs)) = mesh.indices() else {
            panic!("expected U32 indices");
        };
        assert!(!idxs.is_empty(), "mesh has zero indices");
        assert_eq!(idxs.len() % 3, 0, "index count must be divisible by 3");
        let n_verts = pos.len() as u32;
        for &idx in idxs {
            assert!(idx < n_verts, "index {idx} out of bounds ({n_verts})");
        }
    }

    #[test]
    fn closed_ribbon_builds_valid_mesh_for_stuttgart_ring() {
        let track = Track::stuttgart_cup_ring();
        let mesh = build_closed_ribbon_mesh(&track.samples, track.curb_width, 0.0, 24.0, |s| {
            (-s.half_width, s.half_width)
        });
        assert_valid_triangle_mesh(&mesh);
        assert_eq!(mesh.count_vertices(), track.samples.len() * 4);
    }

    #[test]
    fn conditional_ribbon_splits_at_banking_crease_and_returns_none_when_empty() {
        let pad = Track::test_pad();
        assert!(
            build_conditional_ribbon_mesh(
                &pad.samples,
                pad.curb_width,
                0.0,
                10.0,
                |_| false,
                |s| (-s.half_width, s.half_width),
            )
            .is_none()
        );

        let ring = Track::stuttgart_cup_ring();
        let split_left = build_conditional_ribbon_mesh(
            &ring.samples,
            ring.curb_width,
            -0.015,
            8.0,
            |s| s.left_gravel,
            |s| {
                (
                    s.half_width,
                    s.half_width + ring.curb_width + ring.gravel_width,
                )
            },
        )
        .expect("stuttgart ring should have left gravel");
        assert_valid_triangle_mesh(&split_left);

        let gravel_count = ring.samples.iter().filter(|s| s.left_gravel).count();
        assert_eq!(split_left.count_vertices(), gravel_count * 8);

        let split_right = build_conditional_ribbon_mesh(
            &ring.samples,
            ring.curb_width,
            -0.015,
            8.0,
            |s| s.right_gravel,
            |s| {
                (
                    -(s.half_width + ring.curb_width + ring.gravel_width),
                    -s.half_width,
                )
            },
        )
        .expect("stuttgart ring should have right gravel");
        assert_valid_triangle_mesh(&split_right);
    }

    #[test]
    fn curb_mesh_builds_red_and_white_or_none_on_flat_pad() {
        let pad = Track::test_pad();
        assert!(build_curb_mesh(&pad.samples, pad.curb_width, true).is_none());

        let ring = Track::stuttgart_cup_ring();
        let red = build_curb_mesh(&ring.samples, ring.curb_width, true)
            .expect("stuttgart ring should have red curbs");
        let white = build_curb_mesh(&ring.samples, ring.curb_width, false)
            .expect("stuttgart ring should have white curbs");
        assert_valid_triangle_mesh(&red);
        assert_valid_triangle_mesh(&white);
    }

    #[test]
    fn merge_transformed_meshes_handles_empty_nonuniform_scale_and_index_kinds() {
        assert!(merge_transformed_meshes(&[]).is_none());

        let no_pos = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD,
        );
        assert!(merge_transformed_meshes(&[(&no_pos, Transform::IDENTITY)]).is_none());

        let box_mesh = Mesh::from(Cuboid::new(2.0, 1.0, 1.0));
        let u16_mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD,
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        )
        .with_inserted_indices(Indices::U16(vec![0, 1, 2]));
        let unindexed = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD,
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![[0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]],
        );

        let tf = Transform::from_xyz(10.0, 2.0, -3.0).with_scale(Vec3::new(2.0, 0.5, 1.0));
        let merged = merge_transformed_meshes(&[
            (&box_mesh, tf),
            (&u16_mesh, Transform::IDENTITY),
            (&unindexed, Transform::IDENTITY),
        ])
        .expect("non-empty parts should merge");
        assert_valid_triangle_mesh(&merged);
        assert_eq!(merged.count_vertices(), box_mesh.count_vertices() + 6);
    }
}
