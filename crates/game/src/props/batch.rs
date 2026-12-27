//! Dynamic and static batched mesh helpers for trackside props and debris.

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};

const IDLE_POS: [f32; 3] = [0.0, -10.0, 0.0];

/// Reusable vertex and index accumulators for rebuilding a prop batch mesh in place.
pub(super) struct PropBatchBuffers {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

impl PropBatchBuffers {
    fn clear(&mut self) {
        self.positions.clear();
        self.normals.clear();
        self.uvs.clear();
        self.indices.clear();
    }

    fn write_idle_triangle(&mut self) {
        self.positions.extend([IDLE_POS; 3]);
        self.normals.extend([[0.0, 1.0, 0.0]; 3]);
        self.uvs.extend([[0.0, 0.0]; 3]);
        self.indices.extend([0, 1, 2]);
    }

    /// Appends one transformed mesh instance with inverse-scale-corrected normals.
    pub(super) fn append_mesh(&mut self, mesh: &Mesh, tf: Transform) {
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
}

/// Single `Mesh3d` entity holding merged world-space prop or debris geometry for one material.
///
/// Keeps one degenerate triangle while empty so Bevy never warns on empty meshes, while
/// `Visibility::Hidden` skips drawing completely.
#[derive(Clone)]
pub(crate) struct PropMeshBatch {
    pub(super) entity: Entity,
    pub(super) mesh: Handle<Mesh>,
    pub(super) has_geometry: bool,
}

impl PropMeshBatch {
    /// Spawns a new batch entity populated initially by `fill`.
    pub(super) fn spawn(
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        material: Handle<StandardMaterial>,
        casts_shadow: bool,
        fill: impl FnOnce(&mut PropBatchBuffers),
    ) -> Self {
        let mut bufs = PropBatchBuffers {
            positions: Vec::new(),
            normals: Vec::new(),
            uvs: Vec::new(),
            indices: Vec::new(),
        };
        fill(&mut bufs);

        let is_empty = bufs.indices.is_empty();
        if is_empty {
            bufs.write_idle_triangle();
        }
        let mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, bufs.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, bufs.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, bufs.uvs)
        .with_inserted_indices(Indices::U32(bufs.indices));

        let mesh_handle = meshes.add(mesh);
        let initial_vis = if is_empty {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        let mut entity_cmd = commands.spawn((
            crate::TrackSceneEntity,
            crate::perf::PerfCategory::Props,
            Mesh3d(mesh_handle.clone()),
            MeshMaterial3d(material),
            Transform::default(),
            initial_vis,
            NoFrustumCulling,
        ));
        if !casts_shadow {
            entity_cmd.insert(NotShadowCaster);
        }

        Self {
            entity: entity_cmd.id(),
            mesh: mesh_handle,
            has_geometry: !is_empty,
        }
    }

    /// Rebuilds the mesh buffers in place via `fill` and updates visibility only on change.
    pub(super) fn rebuild(
        &mut self,
        meshes: &mut Assets<Mesh>,
        vis_query: &mut Query<&mut Visibility>,
        fill: impl FnOnce(&mut PropBatchBuffers),
    ) {
        let Some(mut mesh) = meshes.get_mut(&self.mesh) else {
            return;
        };
        let mut bufs = take_buffers(&mut mesh);
        bufs.clear();
        fill(&mut bufs);

        let is_empty = bufs.indices.is_empty();
        if is_empty {
            bufs.write_idle_triangle();
        }
        restore_buffers(&mut mesh, bufs);

        self.has_geometry = !is_empty;
        let target = if is_empty {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        if let Ok(mut vis) = vis_query.get_mut(self.entity)
            && *vis != target
        {
            *vis = target;
        }
    }

    /// Collapses the batch back to one idle triangle and hides its entity if non-empty.
    pub(super) fn clear(
        &mut self,
        meshes: &mut Assets<Mesh>,
        vis_query: &mut Query<&mut Visibility>,
    ) {
        if !self.has_geometry {
            return;
        }
        self.rebuild(meshes, vis_query, |_| {});
    }
}

/// Builds a static merged `TriangleList` mesh kept in both `MAIN_WORLD` and `RENDER_WORLD`
/// so `SceneBudget` reports accurate prop triangle and vertex counts.
pub(super) fn build_static_prop_mesh(parts: &[(&Mesh, Transform)]) -> Option<Mesh> {
    if parts.is_empty() {
        return None;
    }
    let mut bufs = PropBatchBuffers {
        positions: Vec::new(),
        normals: Vec::new(),
        uvs: Vec::new(),
        indices: Vec::new(),
    };
    for &(mesh, tf) in parts {
        bufs.append_mesh(mesh, tf);
    }
    if bufs.indices.is_empty() {
        return None;
    }
    Some(
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, bufs.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, bufs.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, bufs.uvs)
        .with_inserted_indices(Indices::U32(bufs.indices)),
    )
}

fn take_buffers(mesh: &mut Mesh) -> PropBatchBuffers {
    let positions = match mesh.remove_attribute(Mesh::ATTRIBUTE_POSITION) {
        Some(VertexAttributeValues::Float32x3(v)) => v,
        _ => Vec::new(),
    };
    let normals = match mesh.remove_attribute(Mesh::ATTRIBUTE_NORMAL) {
        Some(VertexAttributeValues::Float32x3(v)) => v,
        _ => Vec::new(),
    };
    let uvs = match mesh.remove_attribute(Mesh::ATTRIBUTE_UV_0) {
        Some(VertexAttributeValues::Float32x2(v)) => v,
        _ => Vec::new(),
    };
    let indices = match mesh.remove_indices() {
        Some(Indices::U32(v)) => v,
        _ => Vec::new(),
    };
    PropBatchBuffers {
        positions,
        normals,
        uvs,
        indices,
    }
}

fn restore_buffers(mesh: &mut Mesh, bufs: PropBatchBuffers) {
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, bufs.positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, bufs.normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, bufs.uvs);
    mesh.insert_indices(Indices::U32(bufs.indices));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_static_prop_mesh_merges_and_transforms_normals_with_non_uniform_scale() {
        let cube = Mesh::from(Cuboid::new(1.0, 1.0, 1.0));
        assert!(build_static_prop_mesh(&[]).is_none());

        let tf_a = Transform::from_xyz(2.0, 1.0, -3.0).with_scale(Vec3::new(1.0, 0.5, 1.0));
        let tf_b = Transform::from_xyz(-4.0, 0.0, 5.0);
        let mesh = build_static_prop_mesh(&[(&cube, tf_a), (&cube, tf_b)]).expect("merged mesh");
        assert_eq!(mesh.count_vertices(), cube.count_vertices() * 2);
        let Some(Indices::U32(idxs)) = mesh.indices() else {
            panic!("expected u32 indices");
        };
        assert_eq!(idxs.len(), 72);
        assert!(idxs.iter().all(|&i| (i as usize) < mesh.count_vertices()));
        let Some(VertexAttributeValues::Float32x3(norms)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!("expected normals");
        };
        assert!(
            norms
                .iter()
                .all(|n| (Vec3::from_array(*n).length() - 1.0).abs() < 1e-4)
        );
    }

    #[test]
    fn prop_mesh_batch_handles_empty_rebuild_and_clear() {
        let mut app = App::new();
        app.insert_resource(Assets::<Mesh>::default());
        app.insert_resource(Assets::<StandardMaterial>::default());
        let cube = Mesh::from(Cuboid::new(1.0, 1.0, 1.0));

        let mut batch = {
            let world = app.world_mut();
            let mat = world
                .resource_mut::<Assets<StandardMaterial>>()
                .add(StandardMaterial::default());
            world.resource_scope(|world, mut meshes: Mut<Assets<Mesh>>| {
                let mut commands = world.commands();
                PropMeshBatch::spawn(&mut commands, &mut meshes, mat, false, |_| {})
            })
        };
        app.update();

        assert!(!batch.has_geometry);
        assert_eq!(
            *app.world().get::<Visibility>(batch.entity).expect("vis"),
            Visibility::Hidden
        );
        assert!(app.world().get::<NotShadowCaster>(batch.entity).is_some());

        {
            let world = app.world_mut();
            let mut vis_q = world.query::<&mut Visibility>();
            world.resource_scope(|world, mut meshes: Mut<Assets<Mesh>>| {
                let mut q = vis_q.query_mut(world);
                batch.rebuild(&mut meshes, &mut q, |bufs| {
                    bufs.append_mesh(&cube, Transform::IDENTITY);
                });
            });
        }
        assert!(batch.has_geometry);
        assert_eq!(
            *app.world().get::<Visibility>(batch.entity).expect("vis"),
            Visibility::Inherited
        );

        {
            let world = app.world_mut();
            let mut vis_q = world.query::<&mut Visibility>();
            world.resource_scope(|world, mut meshes: Mut<Assets<Mesh>>| {
                let mut q = vis_q.query_mut(world);
                batch.clear(&mut meshes, &mut q);
            });
        }
        assert!(!batch.has_geometry);
        assert_eq!(
            *app.world().get::<Visibility>(batch.entity).expect("vis"),
            Visibility::Hidden
        );
    }
}
