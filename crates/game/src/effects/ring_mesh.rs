//! Pre-allocated `QuadRingBuffer` and `DynamicBatchMesh` helpers for batched effect geometry.

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    light::{NotShadowCaster, NotShadowReceiver},
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};
use sim::Track;

const IDLE_POS: [f32; 3] = [0.0, -10.0, 0.0];

/// Reusable vertex/index buffers borrowed from a [`DynamicBatchMesh`] without reallocating.
pub(super) struct BatchBuffers {
    pub(super) positions: Vec<[f32; 3]>,
    pub(super) normals: Vec<[f32; 3]>,
    pub(super) uvs: Option<Vec<[f32; 2]>>,
    pub(super) colors: Option<Vec<[f32; 4]>>,
    pub(super) indices: Vec<u32>,
}

impl BatchBuffers {
    fn clear(&mut self) {
        self.positions.clear();
        self.normals.clear();
        if let Some(uvs) = &mut self.uvs {
            uvs.clear();
        }
        if let Some(colors) = &mut self.colors {
            colors.clear();
        }
        self.indices.clear();
    }

    fn write_idle_triangle(&mut self) {
        self.positions.extend([IDLE_POS; 3]);
        self.normals.extend([[0.0, 1.0, 0.0]; 3]);
        if let Some(uvs) = &mut self.uvs {
            uvs.extend([[0.0, 0.0]; 3]);
        }
        if let Some(colors) = &mut self.colors {
            colors.extend([[0.0, 0.0, 0.0, 0.0]; 3]);
        }
        self.indices.extend([0, 1, 2]);
    }
}

/// Single `Mesh3d` entity holding dynamically rebuilt world-space effect geometry.
///
/// When idle, keeps one degenerate triangle so Bevy's `MeshAllocator` never logs
/// empty-mesh warnings while `Visibility::Hidden` skips drawing completely.
#[derive(Clone)]
pub(super) struct DynamicBatchMesh {
    entity: Entity,
    mesh: Handle<Mesh>,
    with_uv: bool,
    with_color: bool,
    has_geometry: bool,
}

impl DynamicBatchMesh {
    /// Spawns a single hidden, non-culled, non-shadow-casting dynamic batch mesh entity.
    pub(super) fn spawn(
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        material: Handle<StandardMaterial>,
        with_uv: bool,
        with_color: bool,
    ) -> Self {
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![IDLE_POS; 3])
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; 3])
        .with_inserted_indices(Indices::U32(vec![0, 1, 2]));
        if with_uv {
            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; 3]);
        }
        if with_color {
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.0, 0.0, 0.0, 0.0]; 3]);
        }

        let mesh_handle = meshes.add(mesh);
        let entity = commands
            .spawn((
                crate::TrackSceneEntity,
                crate::perf::PerfCategory::Effects,
                Mesh3d(mesh_handle.clone()),
                MeshMaterial3d(material),
                Transform::default(),
                Visibility::Hidden,
                NotShadowCaster,
                NotShadowReceiver,
                NoFrustumCulling,
            ))
            .id();

        Self {
            entity,
            mesh: mesh_handle,
            with_uv,
            with_color,
            has_geometry: false,
        }
    }

    /// Rebuilds the mesh buffers in place using `fill` and updates entity visibility.
    pub(super) fn rebuild(
        &mut self,
        meshes: &mut Assets<Mesh>,
        vis_query: &mut Query<&mut Visibility>,
        fill: impl FnOnce(&mut BatchBuffers),
    ) {
        let Some(mut mesh) = meshes.get_mut(&self.mesh) else {
            return;
        };
        let mut bufs = take_batch_buffers(&mut mesh, self.with_uv, self.with_color);
        bufs.clear();
        fill(&mut bufs);

        let is_empty = bufs.indices.is_empty();
        if is_empty {
            bufs.write_idle_triangle();
        }
        restore_batch_buffers(&mut mesh, bufs);

        if is_empty {
            self.has_geometry = false;
            set_entity_visibility(vis_query, self.entity, Visibility::Hidden);
        } else {
            self.has_geometry = true;
            set_entity_visibility(vis_query, self.entity, Visibility::Inherited);
        }
    }

    /// Hides the batch entity and collapses its geometry back to one idle triangle.
    pub(super) fn clear(
        &mut self,
        meshes: &mut Assets<Mesh>,
        vis_query: &mut Query<&mut Visibility>,
    ) {
        if !self.has_geometry {
            return;
        }
        if let Some(mut mesh) = meshes.get_mut(&self.mesh) {
            let mut bufs = take_batch_buffers(&mut mesh, self.with_uv, self.with_color);
            bufs.clear();
            bufs.write_idle_triangle();
            restore_batch_buffers(&mut mesh, bufs);
        }
        self.has_geometry = false;
        set_entity_visibility(vis_query, self.entity, Visibility::Hidden);
    }

    #[cfg(test)]
    pub(super) fn has_geometry(&self) -> bool {
        self.has_geometry
    }
}

fn set_entity_visibility(
    vis_query: &mut Query<&mut Visibility>,
    entity: Entity,
    target: Visibility,
) {
    if let Ok(mut vis) = vis_query.get_mut(entity)
        && *vis != target
    {
        *vis = target;
    }
}

fn take_batch_buffers(mesh: &mut Mesh, with_uv: bool, with_color: bool) -> BatchBuffers {
    let positions = match mesh.remove_attribute(Mesh::ATTRIBUTE_POSITION) {
        Some(VertexAttributeValues::Float32x3(v)) => v,
        _ => Vec::new(),
    };
    let normals = match mesh.remove_attribute(Mesh::ATTRIBUTE_NORMAL) {
        Some(VertexAttributeValues::Float32x3(v)) => v,
        _ => Vec::new(),
    };
    let uvs = if with_uv {
        Some(match mesh.remove_attribute(Mesh::ATTRIBUTE_UV_0) {
            Some(VertexAttributeValues::Float32x2(v)) => v,
            _ => Vec::new(),
        })
    } else {
        None
    };
    let colors = if with_color {
        Some(match mesh.remove_attribute(Mesh::ATTRIBUTE_COLOR) {
            Some(VertexAttributeValues::Float32x4(v)) => v,
            _ => Vec::new(),
        })
    } else {
        None
    };
    let indices = match mesh.remove_indices() {
        Some(Indices::U32(v)) => v,
        _ => Vec::new(),
    };
    BatchBuffers {
        positions,
        normals,
        uvs,
        colors,
        indices,
    }
}

fn restore_batch_buffers(mesh: &mut Mesh, bufs: BatchBuffers) {
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, bufs.positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, bufs.normals);
    if let Some(uvs) = bufs.uvs {
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    }
    if let Some(colors) = bufs.colors {
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    }
    mesh.insert_indices(Indices::U32(bufs.indices));
}

/// Shared pre-allocated ring-buffer mesh for stamping world-space quads.
#[derive(Clone)]
pub(super) struct QuadRingBuffer {
    mesh: Handle<Mesh>,
    cursor: usize,
    capacity: usize,
}

impl QuadRingBuffer {
    /// Builds a quad-ring mesh, spawns its entity, and returns the buffer handle.
    pub(super) fn spawn(
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        material: Handle<StandardMaterial>,
        capacity: usize,
        not_shadow_receiver: bool,
    ) -> Self {
        let mesh = meshes.add(build_quad_ring_mesh(capacity));
        Self::spawn_with_mesh(commands, mesh, material, capacity, not_shadow_receiver)
    }

    /// Builds a multi-layer vertex-colored quad-ring mesh in one entity and material.
    pub(super) fn spawn_colored(
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        material: Handle<StandardMaterial>,
        layers: &[(usize, [f32; 4])],
        not_shadow_receiver: bool,
    ) -> Self {
        let total: usize = layers.iter().map(|(count, _)| *count).sum();
        let mesh = meshes.add(build_colored_quad_ring_mesh(layers));
        Self::spawn_with_mesh(commands, mesh, material, total, not_shadow_receiver)
    }

    fn spawn_with_mesh(
        commands: &mut Commands,
        mesh: Handle<Mesh>,
        material: Handle<StandardMaterial>,
        capacity: usize,
        not_shadow_receiver: bool,
    ) -> Self {
        let mut entity = commands.spawn((
            crate::TrackSceneEntity,
            crate::perf::PerfCategory::Effects,
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material),
            Transform::default(),
            Visibility::Inherited,
            NotShadowCaster,
            NoFrustumCulling,
        ));
        if not_shadow_receiver {
            entity.insert(NotShadowReceiver);
        }
        Self {
            mesh,
            cursor: 0,
            capacity,
        }
    }

    /// Writes one quad into the ring buffer at the current cursor and advances it.
    pub(super) fn stamp(&mut self, meshes: &mut Assets<Mesh>, corners: [[f32; 3]; 4]) {
        let quad_idx = self.cursor;
        self.cursor = (self.cursor + 1) % self.capacity;
        self.stamp_at(meshes, quad_idx, corners);
    }

    /// Writes one quad into an explicit slot inside the ring buffer.
    pub(super) fn stamp_at(
        &mut self,
        meshes: &mut Assets<Mesh>,
        quad_idx: usize,
        corners: [[f32; 3]; 4],
    ) {
        let base = quad_idx * 4;
        if let Some(mut mesh) = meshes.get_mut(&self.mesh)
            && let Some(VertexAttributeValues::Float32x3(positions)) =
                mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
            && base + 3 < positions.len()
        {
            positions[base..base + 4].copy_from_slice(&corners);
        }
    }

    /// Resets the cursor and hides all quads below the ground plane.
    pub(super) fn clear(&mut self, meshes: &mut Assets<Mesh>) {
        self.cursor = 0;
        if let Some(mut mesh) = meshes.get_mut(&self.mesh)
            && let Some(VertexAttributeValues::Float32x3(positions)) =
                mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
        {
            positions.fill(IDLE_POS);
        }
    }

    #[cfg(test)]
    pub(super) fn mesh_handle(&self) -> &Handle<Mesh> {
        &self.mesh
    }
}

/// Builds a pre-allocated ring-buffer mesh of `max_quads` degenerate horizontal quads.
pub(super) fn build_quad_ring_mesh(max_quads: usize) -> Mesh {
    let positions = vec![IDLE_POS; max_quads * 4];
    let normals = vec![[0.0, 1.0, 0.0]; max_quads * 4];
    let mut uvs = Vec::with_capacity(max_quads * 4);
    let mut indices = Vec::with_capacity(max_quads * 6);

    for i in 0..max_quads {
        let base = (i * 4) as u32;
        uvs.extend([[0.0, 0.0], [0.0, 1.0], [1.0, 0.0], [1.0, 1.0]]);
        indices.extend([base, base + 1, base + 2, base + 2, base + 1, base + 3]);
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

/// Builds a pre-allocated ring-buffer mesh with fixed linear RGBA vertex colors per layer.
pub(super) fn build_colored_quad_ring_mesh(layers: &[(usize, [f32; 4])]) -> Mesh {
    let max_quads: usize = layers.iter().map(|(count, _)| *count).sum();
    let mut colors = Vec::with_capacity(max_quads * 4);
    for &(count, rgba) in layers {
        colors.extend(std::iter::repeat_n(rgba, count * 4));
    }
    build_quad_ring_mesh(max_quads).with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
}

/// Computes the 4 world-space corners of a connected sloped ribbon segment from `(p0, y0)` to `(p1, y1)`
/// with CCW winding when viewed from `+Y` for indices `[0, 1, 2, 2, 1, 3]`.
pub(super) fn ribbon_quad_corners_sloped(
    p0: Vec2,
    y0: f32,
    p1: Vec2,
    y1: f32,
    right0: Vec2,
    right1: Vec2,
    half_width: f32,
) -> [[f32; 3]; 4] {
    [
        [
            p0.x - right0.x * half_width,
            y0,
            p0.y - right0.y * half_width,
        ],
        [
            p0.x + right0.x * half_width,
            y0,
            p0.y + right0.y * half_width,
        ],
        [
            p1.x - right1.x * half_width,
            y1,
            p1.y - right1.y * half_width,
        ],
        [
            p1.x + right1.x * half_width,
            y1,
            p1.y + right1.y * half_width,
        ],
    ]
}

/// Computes the 4 world-space corners of a `0.75 x 0.28` skidmark quad conforming to the track
/// elevation and banking at each corner, with CCW winding when viewed from `+Y`.
pub(super) fn skid_quad_corners_on_track(
    track: &Track,
    wpos: Vec2,
    move_angle: f32,
) -> [[f32; 3]; 4] {
    let (s, c) = move_angle.sin_cos();
    let fwd = Vec2::new(c, -s) * (0.75 * 0.5);
    let right = Vec2::new(s, c) * (0.28 * 0.5);
    let pts = [
        wpos - fwd - right,
        wpos - fwd + right,
        wpos + fwd - right,
        wpos + fwd + right,
    ];
    pts.map(|p| [p.x, track.project_point(p).elevation + 0.015, p.y])
}

/// Deterministic xorshift32 PRNG returning a float in `[0.0, 1.0]`.
#[inline]
pub(super) fn next_rand_unit(seed: &mut u32) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    (*seed & 0x00FF_FFFF) as f32 / 16_777_215.0
}

#[cfg(test)]
pub(super) fn count_active_quads(world: &World, handle: &Handle<Mesh>) -> usize {
    let meshes = world.resource::<Assets<Mesh>>();
    let mesh = meshes.get(handle).expect("mesh exists");
    let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        panic!("missing positions");
    };
    positions
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|q| q.iter().any(|p| p[1] > -5.0))
        .count()
}

#[cfg(test)]
pub(super) fn count_active_quads_in_range(
    world: &World,
    handle: &Handle<Mesh>,
    start: usize,
    end: usize,
) -> usize {
    let meshes = world.resource::<Assets<Mesh>>();
    let mesh = meshes.get(handle).expect("mesh exists");
    let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        panic!("missing positions");
    };
    positions.as_chunks::<4>().0[start..end]
        .iter()
        .filter(|q| q.iter().any(|p| p[1] > -5.0))
        .count()
}

#[cfg(test)]
fn ribbon_quad_corners(
    p0: Vec2,
    p1: Vec2,
    right0: Vec2,
    right1: Vec2,
    half_width: f32,
    y: f32,
) -> [[f32; 3]; 4] {
    ribbon_quad_corners_sloped(p0, y, p1, y, right0, right1, half_width)
}

#[cfg(test)]
fn skid_quad_corners(wpos: Vec2, move_angle: f32) -> [[f32; 3]; 4] {
    let (s, c) = move_angle.sin_cos();
    let fwd = Vec3::new(c, 0.0, -s) * (0.75 * 0.5);
    let right = Vec3::new(s, 0.0, c) * (0.28 * 0.5);
    let center = Vec3::new(wpos.x, 0.014, wpos.y);
    [
        (center - fwd - right).to_array(),
        (center - fwd + right).to_array(),
        (center + fwd - right).to_array(),
        (center + fwd + right).to_array(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skid_quad_winding_faces_up() {
        for deg in (0..360).step_by(30) {
            let angle = (deg as f32).to_radians();
            let q = skid_quad_corners(Vec2::new(10.0, -20.0), angle);
            let v0 = Vec3::from_array(q[0]);
            let v1 = Vec3::from_array(q[1]);
            let v2 = Vec3::from_array(q[2]);
            let v3 = Vec3::from_array(q[3]);

            let n1 = (v1 - v0).cross(v2 - v0);
            let n2 = (v1 - v2).cross(v3 - v2);
            assert!(n1.y > 0.0, "Triangle 1 normal not +Y at {deg} deg: {n1:?}");
            assert!(n2.y > 0.0, "Triangle 2 normal not +Y at {deg} deg: {n2:?}");
        }
    }

    #[test]
    fn ribbon_quad_winding_faces_up() {
        for deg in (0..360).step_by(30) {
            let a0 = (deg as f32).to_radians();
            let a1 = ((deg + 20) as f32).to_radians();
            let fwd0 = Vec2::new(a0.cos(), -a0.sin());
            let fwd1 = Vec2::new(a1.cos(), -a1.sin());
            let right0 = Vec2::new(-fwd0.y, fwd0.x);
            let right1 = Vec2::new(-fwd1.y, fwd1.x);
            let p0 = Vec2::new(5.0, -8.0);
            let p1 = p0 + fwd1 * 0.8;

            let q = ribbon_quad_corners(p0, p1, right0, right1, 0.16, -0.038);
            let v0 = Vec3::from_array(q[0]);
            let v1 = Vec3::from_array(q[1]);
            let v2 = Vec3::from_array(q[2]);
            let v3 = Vec3::from_array(q[3]);

            let n1 = (v1 - v0).cross(v2 - v0);
            let n2 = (v1 - v2).cross(v3 - v2);
            assert!(
                n1.y > 0.0,
                "Ribbon tri 1 normal not +Y at {deg} deg: {n1:?}"
            );
            assert!(
                n2.y > 0.0,
                "Ribbon tri 2 normal not +Y at {deg} deg: {n2:?}"
            );
        }
    }

    #[test]
    fn quad_ring_buffer_stamps_wraps_and_clears() {
        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        let mat = Handle::<StandardMaterial>::default();
        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        let mesh_handle = meshes.add(build_quad_ring_mesh(2));
        let mut ring = QuadRingBuffer {
            mesh: mesh_handle.clone(),
            cursor: 0,
            capacity: 2,
        };
        let _ = mat;

        let q1 = [[0.0, 0.1, 0.0]; 4];
        let q2 = [[1.0, 0.2, 1.0]; 4];
        let q3 = [[2.0, 0.3, 2.0]; 4];
        ring.stamp(&mut meshes, q1);
        ring.stamp(&mut meshes, q2);
        assert_eq!(ring.cursor, 0);
        ring.stamp(&mut meshes, q3);
        assert_eq!(ring.cursor, 1);

        let active = count_active_quads(&world, ring.mesh_handle());
        assert_eq!(active, 2);

        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        ring.clear(&mut meshes);
        assert_eq!(ring.cursor, 0);
        assert_eq!(count_active_quads(&world, ring.mesh_handle()), 0);
    }

    #[test]
    fn next_rand_unit_stays_in_unit_interval() {
        let mut seed = 0x9E37_79B9;
        for _ in 0..256 {
            let v = next_rand_unit(&mut seed);
            assert!((0.0..=1.0).contains(&v), "out of range: {v}");
        }
    }
}
