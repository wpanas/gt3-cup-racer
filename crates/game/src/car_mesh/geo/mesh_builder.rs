//! Indexed triangle-mesh builder (`RawMesh`) with flat/smooth normal computation.

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};
use std::collections::HashMap;

/// Intermediate indexed triangle mesh before creased-normal generation.
#[derive(Default, Clone)]
pub struct RawMesh {
    pub positions: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

impl RawMesh {
    pub fn push_vertex(&mut self, pos: Vec3, uv: [f32; 2]) -> u32 {
        let idx = self.positions.len() as u32;
        self.positions.push(pos.to_array());
        self.uvs.push(uv);
        idx
    }

    pub fn add_tri(&mut self, a: u32, b: u32, c: u32) {
        self.indices.extend_from_slice(&[a, b, c]);
    }

    pub fn add_quad(&mut self, a: u32, b: u32, c: u32, d: u32) {
        self.indices.extend_from_slice(&[a, b, c, a, c, d]);
    }

    /// Computes area-weighted normals split across edges sharper than `crease_angle_rad`.
    pub fn build_creased(&self, crease_angle_rad: f32) -> Mesh {
        let cos_threshold = crease_angle_rad.cos();
        let tri_count = self.indices.len() / 3;

        let mut face_weighted_n = Vec::with_capacity(tri_count);
        let mut face_unit_n = Vec::with_capacity(tri_count);
        let mut valid_tris = Vec::with_capacity(tri_count);

        for t in 0..tri_count {
            let i0 = self.indices[t * 3] as usize;
            let i1 = self.indices[t * 3 + 1] as usize;
            let i2 = self.indices[t * 3 + 2] as usize;
            let p0 = Vec3::from_array(self.positions[i0]);
            let p1 = Vec3::from_array(self.positions[i1]);
            let p2 = Vec3::from_array(self.positions[i2]);
            let cross = (p1 - p0).cross(p2 - p0);
            let len_sq = cross.length_squared();
            if len_sq < 1e-12 {
                continue;
            }
            let len = len_sq.sqrt();
            valid_tris.push([i0, i1, i2]);
            face_weighted_n.push(cross);
            face_unit_n.push(cross / len);
        }

        // Quantize positions so welded seams share smooth normals across coincident vertices.
        let quantize = |p: [f32; 3]| -> [i32; 3] {
            [
                (p[0] * 10_000.0).round() as i32,
                (p[1] * 10_000.0).round() as i32,
                (p[2] * 10_000.0).round() as i32,
            ]
        };

        let mut pos_incident: HashMap<[i32; 3], Vec<usize>> = HashMap::new();
        for (ft_idx, &[i0, i1, i2]) in valid_tris.iter().enumerate() {
            for &vi in &[i0, i1, i2] {
                pos_incident
                    .entry(quantize(self.positions[vi]))
                    .or_default()
                    .push(ft_idx);
            }
        }

        let out_vert_count = valid_tris.len() * 3;
        let mut out_pos = Vec::with_capacity(out_vert_count);
        let mut out_norm = Vec::with_capacity(out_vert_count);
        let mut out_uv = Vec::with_capacity(out_vert_count);
        let mut out_idx = Vec::with_capacity(out_vert_count);

        for (ft_idx, &[i0, i1, i2]) in valid_tris.iter().enumerate() {
            let fn_unit = face_unit_n[ft_idx];
            for &vi in &[i0, i1, i2] {
                let key = quantize(self.positions[vi]);
                let mut accum = Vec3::ZERO;
                if let Some(inc) = pos_incident.get(&key) {
                    for &other_t in inc {
                        if fn_unit.dot(face_unit_n[other_t]) >= cos_threshold {
                            accum += face_weighted_n[other_t];
                        }
                    }
                }
                let n = accum.try_normalize().unwrap_or(fn_unit);
                let out_v = out_pos.len() as u32;
                out_pos.push(self.positions[vi]);
                out_norm.push(n.to_array());
                out_uv.push(self.uvs[vi]);
                out_idx.push(out_v);
            }
        }

        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, out_pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, out_norm)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, out_uv)
        .with_inserted_indices(Indices::U32(out_idx))
    }
}

/// One cross-section ring for lofting along a longitudinal axis.
#[derive(Clone)]
pub struct LoftRing {
    pub points: Vec<Vec3>,
    pub uvs: Vec<[f32; 2]>,
}

/// Builds a closed or open lofted shell from sequential cross-section rings.
///
/// Convention: `rings` ordered from `-X` (back) to `+X` (front), and points within each ring
/// ordered from left-bottom (`-Z, low Y`) -> left side -> top (`Z=0, high Y`) -> right side ->
/// right-bottom (`+Z, low Y`).
pub fn build_loft(
    rings: &[LoftRing],
    cap_back: bool,
    cap_front: bool,
    crease_angle_rad: f32,
) -> Mesh {
    let mut raw = RawMesh::default();
    if rings.len() < 2 || rings[0].points.len() < 2 {
        return raw.build_creased(crease_angle_rad);
    }
    let m = rings[0].points.len();
    let mut ring_indices: Vec<Vec<u32>> = Vec::with_capacity(rings.len());
    for ring in rings {
        debug_assert_eq!(ring.points.len(), m);
        debug_assert_eq!(ring.uvs.len(), m);
        let mut ids = Vec::with_capacity(m);
        for (p, uv) in ring.points.iter().zip(ring.uvs.iter()) {
            ids.push(raw.push_vertex(*p, *uv));
        }
        ring_indices.push(ids);
    }

    for i in 0..rings.len() - 1 {
        for j in 0..m - 1 {
            let p00 = ring_indices[i][j];
            let p10 = ring_indices[i + 1][j];
            let p01 = ring_indices[i][j + 1];
            let p11 = ring_indices[i + 1][j + 1];
            raw.add_tri(p00, p01, p10);
            raw.add_tri(p10, p01, p11);
        }
    }

    if cap_back {
        let first = &rings[0];
        let centroid = first.points.iter().copied().sum::<Vec3>() / (m as f32);
        let uv_c = first
            .uvs
            .iter()
            .fold([0.0f32, 0.0f32], |acc, u| [acc[0] + u[0], acc[1] + u[1]]);
        let c_idx = raw.push_vertex(centroid, [uv_c[0] / m as f32, uv_c[1] / m as f32]);
        for j in 0..m - 1 {
            raw.add_tri(c_idx, ring_indices[0][j + 1], ring_indices[0][j]);
        }
        // Close bottom span between last point and first point.
        raw.add_tri(c_idx, ring_indices[0][0], ring_indices[0][m - 1]);
    }

    if cap_front {
        let last_i = rings.len() - 1;
        let last = &rings[last_i];
        let centroid = last.points.iter().copied().sum::<Vec3>() / (m as f32);
        let uv_c = last
            .uvs
            .iter()
            .fold([0.0f32, 0.0f32], |acc, u| [acc[0] + u[0], acc[1] + u[1]]);
        let c_idx = raw.push_vertex(centroid, [uv_c[0] / m as f32, uv_c[1] / m as f32]);
        for j in 0..m - 1 {
            raw.add_tri(c_idx, ring_indices[last_i][j], ring_indices[last_i][j + 1]);
        }
        raw.add_tri(c_idx, ring_indices[last_i][m - 1], ring_indices[last_i][0]);
    }

    raw.build_creased(crease_angle_rad)
}

/// Revolves `(radius, z)` profile points around the local `Z` axis.
///
/// Outward normals point radially away from the axis when `z` increases along the profile
/// (e.g. moving from `-Z` to `+Z` on an outer tread, or `+Z` to `-Z` on an inner barrel).
pub fn build_lathe_z(profile: &[(f32, f32)], segments: usize, crease_angle_rad: f32) -> Mesh {
    let mut raw = RawMesh::default();
    if profile.len() < 2 || segments < 3 {
        return raw.build_creased(crease_angle_rad);
    }

    let p_len = profile.len();
    let mut rings: Vec<Vec<u32>> = Vec::with_capacity(segments + 1);
    for s in 0..=segments {
        let u = s as f32 / segments as f32;
        let theta = u * std::f32::consts::TAU;
        let (sin_t, cos_t) = theta.sin_cos();
        let mut ring = Vec::with_capacity(p_len);
        for (pi, &(r, z)) in profile.iter().enumerate() {
            let v = pi as f32 / (p_len - 1) as f32;
            ring.push(raw.push_vertex(Vec3::new(r * cos_t, r * sin_t, z), [u, v]));
        }
        rings.push(ring);
    }

    for s in 0..segments {
        for p in 0..p_len - 1 {
            let a = rings[s][p];
            let b = rings[s + 1][p];
            let c = rings[s + 1][p + 1];
            let d = rings[s][p + 1];
            raw.add_tri(a, b, c);
            raw.add_tri(a, c, d);
        }
    }

    raw.build_creased(crease_angle_rad)
}

/// Extrudes a 2D CCW polygon in the `(X, Y)` plane across `z in [z0, z1]` (`z1 > z0`).
///
/// Supports convex or star-shaped polygons around their vertex centroid.
pub fn build_extruded_polygon_z(
    poly_xy: &[(f32, f32)],
    z0: f32,
    z1: f32,
    crease_angle_rad: f32,
) -> Mesh {
    let mut raw = RawMesh::default();
    let n = poly_xy.len();
    if n < 3 {
        return raw.build_creased(crease_angle_rad);
    }

    // Ensure CCW winding in XY so front (+Z) and back (-Z) caps and side walls face outward.
    let signed_area: f32 = (0..n)
        .map(|i| {
            let (x0, y0) = poly_xy[i];
            let (x1, y1) = poly_xy[(i + 1) % n];
            x0 * y1 - x1 * y0
        })
        .sum();
    let pts: Vec<(f32, f32)> = if signed_area >= 0.0 {
        poly_xy.to_vec()
    } else {
        poly_xy.iter().copied().rev().collect()
    };

    let (mut min_x, mut max_x) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut min_y, mut max_y) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut cx, mut cy) = (0.0f32, 0.0f32);
    for &(x, y) in &pts {
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
        cx += x;
        cy += y;
    }
    cx /= n as f32;
    cy /= n as f32;
    let span_x = (max_x - min_x).max(1e-4);
    let span_y = (max_y - min_y).max(1e-4);
    let uv_xy = |x: f32, y: f32| [(x - min_x) / span_x, (y - min_y) / span_y];

    // +Z cap (CCW in XY -> +Z normal).
    let front_center = raw.push_vertex(Vec3::new(cx, cy, z1), uv_xy(cx, cy));
    let mut front_ring = Vec::with_capacity(n);
    for &(x, y) in &pts {
        front_ring.push(raw.push_vertex(Vec3::new(x, y, z1), uv_xy(x, y)));
    }
    for i in 0..n {
        raw.add_tri(front_center, front_ring[i], front_ring[(i + 1) % n]);
    }

    // -Z cap (CW in XY -> -Z normal).
    let back_center = raw.push_vertex(Vec3::new(cx, cy, z0), uv_xy(cx, cy));
    let mut back_ring = Vec::with_capacity(n);
    for &(x, y) in &pts {
        back_ring.push(raw.push_vertex(Vec3::new(x, y, z0), uv_xy(x, y)));
    }
    for i in 0..n {
        raw.add_tri(back_center, back_ring[(i + 1) % n], back_ring[i]);
    }

    // Side walls between z0 and z1.
    for i in 0..n {
        let j = (i + 1) % n;
        let (x0, y0) = pts[i];
        let (x1, y1) = pts[j];
        let u0 = i as f32 / n as f32;
        let u1 = (i + 1) as f32 / n as f32;
        let a = raw.push_vertex(Vec3::new(x0, y0, z0), [u0, 0.0]);
        let b = raw.push_vertex(Vec3::new(x1, y1, z0), [u1, 0.0]);
        let c = raw.push_vertex(Vec3::new(x1, y1, z1), [u1, 1.0]);
        let d = raw.push_vertex(Vec3::new(x0, y0, z1), [u0, 1.0]);
        raw.add_quad(a, b, c, d);
    }

    raw.build_creased(crease_angle_rad)
}

/// Combines multiple pre-built `Mesh`es into a single draw call, preserving normals & UVs.
pub fn merge_meshes(parts: &[Mesh]) -> Mesh {
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    for mesh in parts {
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
        for (idx, &p) in pos_attr.iter().enumerate() {
            positions.push(p);
            normals.push(
                norm_attr
                    .and_then(|arr| arr.get(idx))
                    .copied()
                    .unwrap_or([0.0, 1.0, 0.0]),
            );
            uvs.push(
                uv_attr
                    .and_then(|arr| arr.get(idx))
                    .copied()
                    .unwrap_or([0.0, 0.0]),
            );
        }

        match mesh.indices() {
            Some(Indices::U16(idxs)) => {
                indices.extend(idxs.iter().map(|&i| base + u32::from(i)));
            }
            Some(Indices::U32(idxs)) => {
                indices.extend(idxs.iter().map(|&i| base + i));
            }
            None => {
                indices.extend((0..pos_attr.len() as u32).map(|i| base + i));
            }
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

/// Applies a rigid/affine `Transform` to all vertices and normals of a `Mesh`.
pub fn transform_mesh(mesh: &Mesh, tf: Transform) -> Mesh {
    let Some(VertexAttributeValues::Float32x3(pos_attr)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return mesh.clone();
    };
    let norm_attr = match mesh.attribute(Mesh::ATTRIBUTE_NORMAL) {
        Some(VertexAttributeValues::Float32x3(n)) => Some(n.as_slice()),
        _ => None,
    };
    let uv_attr = match mesh.attribute(Mesh::ATTRIBUTE_UV_0) {
        Some(VertexAttributeValues::Float32x2(u)) => Some(u.as_slice()),
        _ => None,
    };

    let mut positions = Vec::with_capacity(pos_attr.len());
    let mut normals = Vec::with_capacity(pos_attr.len());
    let mut uvs = Vec::with_capacity(pos_attr.len());

    for (i, &p) in pos_attr.iter().enumerate() {
        positions.push(tf.transform_point(Vec3::from_array(p)).to_array());
        let n = norm_attr
            .and_then(|arr| arr.get(i))
            .copied()
            .unwrap_or([0.0, 1.0, 0.0]);
        normals.push(
            (tf.rotation * Vec3::from_array(n))
                .normalize_or_zero()
                .to_array(),
        );
        uvs.push(
            uv_attr
                .and_then(|arr| arr.get(i))
                .copied()
                .unwrap_or([0.0, 0.0]),
        );
    }

    let indices = match mesh.indices() {
        Some(Indices::U16(v)) => v.iter().map(|&i| u32::from(i)).collect(),
        Some(Indices::U32(v)) => v.clone(),
        None => (0..positions.len() as u32).collect(),
    };

    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices))
}
