//! Shared procedural template meshes and PBR materials for braking boards and apex bollards.

use bevy::prelude::*;

const CYLINDER_RESOLUTION: u32 = 10;

#[derive(Resource)]
pub struct PropAssets {
    pub(crate) board_mesh: Mesh,
    pub(crate) board_stripe_mesh: Mesh,
    pub(crate) post_mesh: Mesh,
    pub(crate) bollard_base_mesh: Mesh,
    pub(crate) bollard_body_mesh: Mesh,
    pub(crate) bollard_ring_mesh: Mesh,
    pub(crate) cone_body_mesh: Mesh,
    pub(crate) cone_ring_mesh: Mesh,
    pub(crate) board_chunk_mesh: Mesh,
    pub(crate) foam_shard_mesh: Mesh,
    pub(crate) board_mat: Handle<StandardMaterial>,
    pub(crate) stripe_mat: Handle<StandardMaterial>,
    pub(crate) post_mat: Handle<StandardMaterial>,
    pub(crate) rubber_base_mat: Handle<StandardMaterial>,
    pub(crate) bollard_orange_mat: Handle<StandardMaterial>,
    pub(crate) reflective_white_mat: Handle<StandardMaterial>,
}

impl PropAssets {
    /// Allocates and stores all template prop/debris meshes and shared PBR materials.
    pub(crate) fn build(materials: &mut Assets<StandardMaterial>) -> Self {
        Self {
            board_mesh: Mesh::from(Cuboid::new(0.32, 0.88, 1.75)),
            board_stripe_mesh: Mesh::from(Cuboid::new(0.36, 0.14, 1.76)),
            post_mesh: Mesh::from(Cuboid::new(0.18, 1.50, 0.18)),
            bollard_base_mesh: Cylinder::new(0.24, 0.08)
                .mesh()
                .resolution(CYLINDER_RESOLUTION)
                .build(),
            bollard_body_mesh: Cylinder::new(0.11, 0.72)
                .mesh()
                .resolution(CYLINDER_RESOLUTION)
                .build(),
            bollard_ring_mesh: Cylinder::new(0.116, 0.16)
                .mesh()
                .resolution(CYLINDER_RESOLUTION)
                .build(),
            cone_body_mesh: Cone::new(0.20, 0.72)
                .mesh()
                .resolution(CYLINDER_RESOLUTION)
                .build(),
            cone_ring_mesh: Cylinder::new(0.14, 0.15)
                .mesh()
                .resolution(CYLINDER_RESOLUTION)
                .build(),
            board_chunk_mesh: Mesh::from(Cuboid::new(0.32, 0.68, 0.56)),
            foam_shard_mesh: Mesh::from(Cuboid::new(0.16, 0.10, 0.16)),
            board_mat: materials.add(StandardMaterial {
                base_color: Color::srgb(0.95, 0.95, 0.96),
                emissive: LinearRgba::rgb(0.35, 0.35, 0.38),
                perceptual_roughness: 0.4,
                ..default()
            }),
            stripe_mat: materials.add(StandardMaterial {
                base_color: Color::srgb(0.92, 0.14, 0.14),
                emissive: LinearRgba::rgb(1.4, 0.12, 0.12),
                ..default()
            }),
            post_mat: materials.add(StandardMaterial {
                base_color: Color::srgb(0.16, 0.18, 0.22),
                metallic: 0.6,
                perceptual_roughness: 0.45,
                ..default()
            }),
            rubber_base_mat: materials.add(StandardMaterial {
                base_color: Color::srgb(0.08, 0.09, 0.10),
                perceptual_roughness: 0.88,
                ..default()
            }),
            bollard_orange_mat: materials.add(StandardMaterial {
                base_color: Color::srgb(0.98, 0.34, 0.06),
                emissive: LinearRgba::rgb(1.1, 0.28, 0.04),
                perceptual_roughness: 0.35,
                ..default()
            }),
            reflective_white_mat: materials.add(StandardMaterial {
                base_color: Color::srgb(0.95, 0.96, 0.98),
                emissive: LinearRgba::rgb(1.2, 1.3, 1.4),
                perceptual_roughness: 0.28,
                ..default()
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn build_populates_template_meshes_and_distinct_materials() {
        let mut materials = Assets::<StandardMaterial>::default();
        let assets = PropAssets::build(&mut materials);

        assert!(assets.board_mesh.count_vertices() > 0);
        assert!(assets.board_stripe_mesh.count_vertices() > 0);
        assert!(assets.post_mesh.count_vertices() > 0);
        assert!(assets.bollard_base_mesh.count_vertices() > 0);
        assert!(assets.bollard_body_mesh.count_vertices() > 0);
        assert!(assets.bollard_ring_mesh.count_vertices() > 0);
        assert!(assets.cone_body_mesh.count_vertices() > 0);
        assert!(assets.cone_ring_mesh.count_vertices() > 0);
        assert!(assets.board_chunk_mesh.count_vertices() > 0);
        assert!(assets.foam_shard_mesh.count_vertices() > 0);

        let mat_ids: HashSet<_> = [
            assets.board_mat.id(),
            assets.stripe_mat.id(),
            assets.post_mat.id(),
            assets.rubber_base_mat.id(),
            assets.bollard_orange_mat.id(),
            assets.reflective_white_mat.id(),
        ]
        .into_iter()
        .collect();
        assert_eq!(mat_ids.len(), 6);

        let post_mat = materials.get(&assets.post_mat);
        assert!(post_mat.is_some());
        if let Some(mat) = post_mat {
            assert!((mat.metallic - 0.6).abs() < f32::EPSILON);
        }
    }
}
