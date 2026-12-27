//! Vertex-colored mesh merging and dynamic flag/flash batch helpers for grandstands.

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};

const IDLE_POS: [f32; 3] = [0.0, -10.0, 0.0];

/// Vertex-attribute accumulator for colored triangle-list meshes.
#[derive(Default)]
struct ColoredMeshBuffers {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl ColoredMeshBuffers {
    fn clear(&mut self) {
        self.positions.clear();
        self.normals.clear();
        self.uvs.clear();
        self.colors.clear();
        self.indices.clear();
    }

    fn write_idle_triangle(&mut self) {
        self.positions.extend([IDLE_POS; 3]);
        self.normals.extend([[0.0, 1.0, 0.0]; 3]);
        self.uvs.extend([[0.0, 0.0]; 3]);
        self.colors.extend([[0.0, 0.0, 0.0, 0.0]; 3]);
        self.indices.extend([0, 1, 2]);
    }

    fn append_mesh(&mut self, mesh: &Mesh, tf: Transform, color: Option<[f32; 4]>) {
        let Some(VertexAttributeValues::Float32x3(pos_attr)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            return;
        };
        let norm_attr = match mesh.attribute(Mesh::ATTRIBUTE_NORMAL) {
            Some(VertexAttributeValues::Float32x3(n)) => Some(n.as_slice()),
            _ => None,
        };
        let uv_attr = match mesh.attribute(Mesh::ATTRIBUTE_UV_0) {
            Some(VertexAttributeValues::Float32x2(u)) => Some(u.as_slice()),
            _ => None,
        };

        let base = self.positions.len() as u32;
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
            self.positions
                .push(tf.transform_point(Vec3::from_array(p)).to_array());
            let n = norm_attr
                .and_then(|a| a.get(idx))
                .copied()
                .unwrap_or([0.0, 1.0, 0.0]);
            let wn = (tf.rotation * (Vec3::from_array(n) * inv_scale)).normalize_or_zero();
            self.normals.push(wn.to_array());
            self.uvs.push(
                uv_attr
                    .and_then(|a| a.get(idx))
                    .copied()
                    .unwrap_or([0.0, 0.0]),
            );
            if let Some(rgba) = color {
                self.colors.push(rgba);
            }
        }

        match mesh.indices() {
            Some(Indices::U16(idxs)) => self
                .indices
                .extend(idxs.iter().map(|&i| base + u32::from(i))),
            Some(Indices::U32(idxs)) => self.indices.extend(idxs.iter().map(|&i| base + i)),
            None => self
                .indices
                .extend((0..pos_attr.len() as u32).map(|i| base + i)),
        }
    }

    fn into_mesh(self, usage: RenderAssetUsages, with_color: bool) -> Mesh {
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, usage)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
            .with_inserted_indices(Indices::U32(self.indices));
        if with_color {
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.colors);
        }
        mesh
    }
}

/// Converts a Bevy `Color` into linear RGBA floats for `Mesh::ATTRIBUTE_COLOR`.
pub(super) fn color_to_linear_rgba(color: Color) -> [f32; 4] {
    color.to_linear().to_f32_array()
}

/// Merges transformed mesh instances with per-instance linear RGBA vertex colors.
pub(super) fn merge_colored_meshes(
    groups: &[(&[(&Mesh, Transform)], [f32; 4])],
    usage: RenderAssetUsages,
) -> Option<Mesh> {
    let mut bufs = ColoredMeshBuffers::default();
    for &(parts, color) in groups {
        for &(mesh, tf) in parts {
            bufs.append_mesh(mesh, tf, Some(color));
        }
    }
    (!bufs.indices.is_empty()).then(|| bufs.into_mesh(usage, true))
}

/// Per-flag animation parameters packed into the single batched flag pennant mesh.
#[derive(Clone, Copy)]
pub struct FlagBatchItem {
    pub pos: Vec3,
    pub base_rot: Quat,
    pub phase: f32,
    pub stand_center: Vec2,
    pub color: [f32; 4],
}

/// Single `Mesh3d` entity holding all swaying grandstand flag pennants across the circuit.
#[derive(Component)]
pub struct GrandstandFlagsBatch {
    pub mesh: Handle<Mesh>,
    pub template_pos: Vec<[f32; 3]>,
    pub template_norm: Vec<[f32; 3]>,
    pub items: Vec<FlagBatchItem>,
}

/// Per-flash animation parameters packed into the single batched camera-flash mesh.
#[derive(Clone, Copy)]
pub struct FlashBatchItem {
    pub base_tf: Transform,
    pub stand_center: Vec2,
    pub rng_state: u32,
    pub cooldown: f32,
    pub active_left: f32,
    pub active: bool,
}

/// Single `Mesh3d` entity holding all currently firing grandstand camera flashes.
#[derive(Component)]
pub struct GrandstandFlashesBatch {
    pub mesh: Handle<Mesh>,
    pub template: Mesh,
    pub items: Vec<FlashBatchItem>,
    pub has_geometry: bool,
}

/// Builds the initial dynamic vertex-colored mesh and cached template arrays for flag pennants.
pub(super) fn build_flags_batch_mesh(
    template: &Mesh,
    items: &[FlagBatchItem],
) -> Option<(Mesh, Vec<[f32; 3]>, Vec<[f32; 3]>)> {
    if items.is_empty() {
        return None;
    }
    let Some(VertexAttributeValues::Float32x3(template_pos)) =
        template.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return None;
    };
    let template_norm = match template.attribute(Mesh::ATTRIBUTE_NORMAL) {
        Some(VertexAttributeValues::Float32x3(n)) => n.clone(),
        _ => vec![[0.0, 1.0, 0.0]; template_pos.len()],
    };
    let mut bufs = ColoredMeshBuffers::default();
    for item in items {
        let tf = Transform::from_translation(item.pos).with_rotation(item.base_rot);
        bufs.append_mesh(template, tf, Some(item.color));
    }
    let mesh = bufs.into_mesh(
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        true,
    );
    Some((mesh, template_pos.clone(), template_norm))
}

/// Updates flag pennant vertex positions and normals in place for each item's current rotation.
pub(super) fn update_flags_mesh_vertices(
    mesh: &mut Mesh,
    template_pos: &[[f32; 3]],
    template_norm: &[[f32; 3]],
    items: &[FlagBatchItem],
    rot_for: impl Fn(&FlagBatchItem) -> Quat,
) {
    let vert_count = template_pos.len();
    let rotations: Vec<Quat> = items.iter().map(rot_for).collect();

    if let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    {
        for (i, item) in items.iter().enumerate() {
            let rot = rotations[i];
            let base = i * vert_count;
            for (v, &p) in template_pos.iter().enumerate() {
                if let Some(dst) = positions.get_mut(base + v) {
                    *dst = (item.pos + rot * Vec3::from_array(p)).to_array();
                }
            }
        }
    }
    if let Some(VertexAttributeValues::Float32x3(normals)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_NORMAL)
    {
        for (i, _) in items.iter().enumerate() {
            let rot = rotations[i];
            let base = i * vert_count;
            for (v, &n) in template_norm.iter().enumerate() {
                if let Some(dst) = normals.get_mut(base + v) {
                    *dst = (rot * Vec3::from_array(n)).normalize_or_zero().to_array();
                }
            }
        }
    }
}

/// Creates a hidden single-triangle camera-flash mesh kept alive in `MAIN_WORLD | RENDER_WORLD`.
pub(super) fn build_idle_flash_mesh() -> Mesh {
    let mut bufs = ColoredMeshBuffers::default();
    bufs.write_idle_triangle();
    bufs.into_mesh(
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        false,
    )
}

/// Rebuilds the camera-flash batch mesh with only currently firing flashes.
/// Returns `true` when at least one flash is active.
pub(super) fn rebuild_flashes_mesh(
    mesh: &mut Mesh,
    template: &Mesh,
    items: &[FlashBatchItem],
) -> bool {
    let mut bufs = ColoredMeshBuffers {
        positions: match mesh.remove_attribute(Mesh::ATTRIBUTE_POSITION) {
            Some(VertexAttributeValues::Float32x3(v)) => v,
            _ => Vec::new(),
        },
        normals: match mesh.remove_attribute(Mesh::ATTRIBUTE_NORMAL) {
            Some(VertexAttributeValues::Float32x3(v)) => v,
            _ => Vec::new(),
        },
        uvs: match mesh.remove_attribute(Mesh::ATTRIBUTE_UV_0) {
            Some(VertexAttributeValues::Float32x2(v)) => v,
            _ => Vec::new(),
        },
        colors: Vec::new(),
        indices: match mesh.remove_indices() {
            Some(Indices::U32(v)) => v,
            _ => Vec::new(),
        },
    };
    bufs.clear();

    for item in items {
        if item.active {
            bufs.append_mesh(template, item.base_tf, None);
        }
    }

    let has_geometry = !bufs.indices.is_empty();
    if !has_geometry {
        bufs.write_idle_triangle();
    }

    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, bufs.positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, bufs.normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, bufs.uvs);
    mesh.insert_indices(Indices::U32(bufs.indices));
    has_geometry
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_colored_meshes_preserves_counts_and_linear_colors() {
        let cube = Mesh::from(Cuboid::new(1.0, 1.0, 1.0));
        let red = color_to_linear_rgba(Color::srgb(1.0, 0.0, 0.0));
        let blue = color_to_linear_rgba(Color::srgb(0.0, 0.0, 1.0));
        let part_a = [(&cube, Transform::IDENTITY)];
        let part_b = [(&cube, Transform::from_xyz(2.0, 0.0, 0.0))];

        let empty = merge_colored_meshes(&[], RenderAssetUsages::MAIN_WORLD);
        assert!(empty.is_none());

        let merged = merge_colored_meshes(
            &[(&part_a, red), (&part_b, blue)],
            RenderAssetUsages::MAIN_WORLD,
        )
        .expect("merged colored mesh");
        assert_eq!(merged.count_vertices(), cube.count_vertices() * 2);
        let Some(VertexAttributeValues::Float32x4(colors)) =
            merged.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("missing colors");
        };
        assert_eq!(colors[0], red);
        assert_eq!(colors[cube.count_vertices()], blue);
    }

    #[test]
    fn flags_and_flashes_batches_update_vertices_and_toggle_active_geometry() {
        let pennant = Mesh::from(Cuboid::new(0.95, 0.56, 0.04));
        let items = vec![FlagBatchItem {
            pos: Vec3::new(3.0, 4.0, 5.0),
            base_rot: Quat::IDENTITY,
            phase: 0.0,
            stand_center: Vec2::ZERO,
            color: [1.0, 0.0, 0.0, 1.0],
        }];
        let (mut flag_mesh, t_pos, t_norm) =
            build_flags_batch_mesh(&pennant, &items).expect("flag mesh");
        let before = match flag_mesh.attribute(Mesh::ATTRIBUTE_POSITION) {
            Some(VertexAttributeValues::Float32x3(v)) => v[0],
            _ => panic!("missing pos"),
        };
        update_flags_mesh_vertices(&mut flag_mesh, &t_pos, &t_norm, &items, |_| {
            Quat::from_rotation_y(0.6)
        });
        let after = match flag_mesh.attribute(Mesh::ATTRIBUTE_POSITION) {
            Some(VertexAttributeValues::Float32x3(v)) => v[0],
            _ => panic!("missing pos"),
        };
        assert_ne!(before, after);

        let flash_cube = Mesh::from(Cuboid::new(0.26, 0.26, 0.26));
        let mut flash_mesh = build_idle_flash_mesh();
        let mut flashes = vec![FlashBatchItem {
            base_tf: Transform::from_xyz(1.0, 2.0, 3.0),
            stand_center: Vec2::ZERO,
            rng_state: 1,
            cooldown: 0.5,
            active_left: 0.0,
            active: false,
        }];
        assert!(!rebuild_flashes_mesh(
            &mut flash_mesh,
            &flash_cube,
            &flashes
        ));
        assert_eq!(flash_mesh.count_vertices(), 3);

        flashes[0].active = true;
        assert!(rebuild_flashes_mesh(&mut flash_mesh, &flash_cube, &flashes));
        assert_eq!(flash_mesh.count_vertices(), flash_cube.count_vertices());
    }
}
