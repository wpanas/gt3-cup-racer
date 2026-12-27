//! Deterministic CPU-side scene complexity collector (`SceneBudget`).

use std::collections::{BTreeMap, HashSet};

use bevy::{asset::RenderAssetUsages, mesh::PrimitiveTopology, prelude::*};

use crate::{
    coastal_sea::CoastalSeaMaterial, volumetric_beam::VolumetricBeamMaterial,
    wet_asphalt::WetAsphaltMaterial,
};

use super::{
    PerfCategory,
    metrics::{SceneBudget, SubsystemBudget},
};

fn resolve_category(world: &World, mut entity: Entity) -> PerfCategory {
    // Walk up the ChildOf hierarchy (bounded to avoid pathological cycles).
    for _ in 0..16 {
        if let Some(cat) = world.get::<PerfCategory>(entity) {
            return *cat;
        }
        let Some(parent) = world.get::<ChildOf>(entity) else {
            break;
        };
        entity = parent.parent();
    }
    PerfCategory::Other
}

fn mesh_triangle_and_vertex_counts(mesh: &Mesh) -> (usize, usize) {
    if !mesh.asset_usage.contains(RenderAssetUsages::MAIN_WORLD) {
        return (0, 0);
    }
    let vertices = mesh.count_vertices();
    let triangles = match (mesh.primitive_topology(), mesh.indices()) {
        (PrimitiveTopology::TriangleList, Some(indices)) => indices.len() / 3,
        (PrimitiveTopology::TriangleList, None) => vertices / 3,
        (PrimitiveTopology::TriangleStrip, Some(indices)) => indices.len().saturating_sub(2),
        (PrimitiveTopology::TriangleStrip, None) => vertices.saturating_sub(2),
        _ => 0,
    };
    (triangles, vertices)
}

/// Collects deterministic entity, mesh, material, light, and texture memory counts from `world`.
pub fn collect_scene_budget(world: &mut World) -> SceneBudget {
    let entity_count = world.entities().len() as usize;

    let mut by_subsystem: BTreeMap<String, SubsystemBudget> = PerfCategory::ALL
        .iter()
        .map(|cat| (cat.as_str().to_string(), SubsystemBudget::default()))
        .collect();

    let mut unique_mesh_ids: HashSet<AssetId<Mesh>> = HashSet::new();
    let mut unique_std_mats: HashSet<AssetId<StandardMaterial>> = HashSet::new();
    let mut unique_wet_mats: HashSet<AssetId<WetAsphaltMaterial>> = HashSet::new();
    let mut unique_beam_mats: HashSet<AssetId<VolumetricBeamMaterial>> = HashSet::new();
    let mut unique_sea_mats: HashSet<AssetId<CoastalSeaMaterial>> = HashSet::new();

    let mut mesh_entities_data: Vec<(
        Entity,
        AssetId<Mesh>,
        Option<AssetId<StandardMaterial>>,
        Option<AssetId<WetAsphaltMaterial>>,
        Option<AssetId<VolumetricBeamMaterial>>,
        Option<AssetId<CoastalSeaMaterial>>,
    )> = Vec::new();

    {
        let mut q = world.query::<(
            Entity,
            &Mesh3d,
            Option<&MeshMaterial3d<StandardMaterial>>,
            Option<&MeshMaterial3d<WetAsphaltMaterial>>,
            Option<&MeshMaterial3d<VolumetricBeamMaterial>>,
            Option<&MeshMaterial3d<CoastalSeaMaterial>>,
        )>();
        for (entity, mesh, std_mat, wet_mat, beam_mat, sea_mat) in q.iter(world) {
            mesh_entities_data.push((
                entity,
                mesh.0.id(),
                std_mat.map(|m| m.0.id()),
                wet_mat.map(|m| m.0.id()),
                beam_mat.map(|m| m.0.id()),
                sea_mat.map(|m| m.0.id()),
            ));
        }
    }

    let mut mesh_entity_count = 0usize;
    let mut total_triangles = 0usize;
    let mut total_vertices = 0usize;

    {
        let meshes = world.get_resource::<Assets<Mesh>>();
        for (entity, mesh_id, std_mat, wet_mat, beam_mat, sea_mat) in &mesh_entities_data {
            mesh_entity_count += 1;
            unique_mesh_ids.insert(*mesh_id);
            if let Some(id) = std_mat {
                unique_std_mats.insert(*id);
            }
            if let Some(id) = wet_mat {
                unique_wet_mats.insert(*id);
            }
            if let Some(id) = beam_mat {
                unique_beam_mats.insert(*id);
            }
            if let Some(id) = sea_mat {
                unique_sea_mats.insert(*id);
            }

            let (tris, verts) = meshes
                .and_then(|assets| assets.get(*mesh_id))
                .map_or((0, 0), mesh_triangle_and_vertex_counts);

            total_triangles += tris;
            total_vertices += verts;

            let cat = resolve_category(world, *entity);
            if let Some(entry) = by_subsystem.get_mut(cat.as_str()) {
                entry.mesh_entities += 1;
                entry.triangles += tris;
                entry.vertices += verts;
            }
        }
    }

    let (directional_lights, point_lights, spot_lights, shadow_casting_lights) =
        collect_light_counts(world);
    let (image_count, texture_memory_bytes) = collect_image_stats(world);

    SceneBudget {
        entity_count,
        mesh_entity_count,
        unique_meshes: unique_mesh_ids.len(),
        unique_materials: unique_std_mats.len()
            + unique_wet_mats.len()
            + unique_beam_mats.len()
            + unique_sea_mats.len(),
        total_triangles,
        total_vertices,
        directional_lights,
        point_lights,
        spot_lights,
        shadow_casting_lights,
        image_count,
        texture_memory_bytes,
        by_subsystem,
    }
}

fn collect_light_counts(world: &mut World) -> (usize, usize, usize, usize) {
    let mut directional_lights = 0usize;
    let mut point_lights = 0usize;
    let mut spot_lights = 0usize;
    let mut shadow_casting_lights = 0usize;

    {
        let mut q = world.query::<&DirectionalLight>();
        for light in q.iter(world) {
            directional_lights += 1;
            if light.shadow_maps_enabled {
                shadow_casting_lights += 1;
            }
        }
    }
    {
        let mut q = world.query::<&PointLight>();
        for light in q.iter(world) {
            point_lights += 1;
            if light.shadow_maps_enabled {
                shadow_casting_lights += 1;
            }
        }
    }
    {
        let mut q = world.query::<&SpotLight>();
        for light in q.iter(world) {
            spot_lights += 1;
            if light.shadow_maps_enabled {
                shadow_casting_lights += 1;
            }
        }
    }
    (
        directional_lights,
        point_lights,
        spot_lights,
        shadow_casting_lights,
    )
}

fn collect_image_stats(world: &World) -> (usize, usize) {
    world
        .get_resource::<Assets<Image>>()
        .map_or((0, 0), |images| {
            let mut count = 0usize;
            let mut bytes = 0usize;
            for (_, img) in images.iter() {
                count += 1;
                bytes += img.data.as_ref().map_or(0, Vec::len);
            }
            (count, bytes)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::Indices;
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

    #[test]
    fn collect_scene_budget_counts_meshes_inheritance_lights_and_images() {
        let mut world = World::new();
        let mut meshes = Assets::<Mesh>::default();
        let mut std_mats = Assets::<StandardMaterial>::default();
        let mut images = Assets::<Image>::default();

        // Indexed triangle mesh: 2 triangles, 4 vertices
        let indexed_mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 1.0],
                [0.0, 0.0, 1.0],
            ],
        )
        .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]));
        let indexed_handle = meshes.add(indexed_mesh);

        // Non-indexed triangle mesh: 1 triangle, 3 vertices
        let non_indexed_mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        );
        let non_indexed_handle = meshes.add(non_indexed_mesh);

        let mat_a = std_mats.add(StandardMaterial::default());
        let mat_b = std_mats.add(StandardMaterial::default());

        let img = Image::new(
            Extent3d {
                width: 2,
                height: 2,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            vec![255u8; 16],
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        );
        images.add(img);

        world.insert_resource(meshes);
        world.insert_resource(std_mats);
        world.insert_resource(Assets::<WetAsphaltMaterial>::default());
        world.insert_resource(Assets::<VolumetricBeamMaterial>::default());
        world.insert_resource(Assets::<CoastalSeaMaterial>::default());
        world.insert_resource(images);

        // Parent tagged as Car, child inherits PerfCategory::Car
        world
            .spawn((PerfCategory::Car, Transform::default()))
            .with_children(|p| {
                p.spawn((
                    Mesh3d(indexed_handle.clone()),
                    MeshMaterial3d(mat_a.clone()),
                ));
                p.spawn((Mesh3d(indexed_handle), MeshMaterial3d(mat_a)));
            });

        // Direct Track entity
        world.spawn((
            PerfCategory::Track,
            Mesh3d(non_indexed_handle),
            MeshMaterial3d(mat_b),
        ));

        // Lights
        world.spawn(DirectionalLight {
            shadow_maps_enabled: true,
            ..default()
        });
        world.spawn(PointLight {
            shadow_maps_enabled: false,
            ..default()
        });
        world.spawn(SpotLight {
            shadow_maps_enabled: true,
            ..default()
        });

        let budget = collect_scene_budget(&mut world);
        assert_eq!(budget.mesh_entity_count, 3);
        assert_eq!(budget.unique_meshes, 2);
        assert_eq!(budget.unique_materials, 2);
        assert_eq!(budget.total_triangles, 5);
        assert_eq!(budget.total_vertices, 11);
        assert_eq!(budget.directional_lights, 1);
        assert_eq!(budget.point_lights, 1);
        assert_eq!(budget.spot_lights, 1);
        assert_eq!(budget.shadow_casting_lights, 2);
        assert_eq!(budget.image_count, 1);
        assert_eq!(budget.texture_memory_bytes, 16);

        let car = budget.by_subsystem.get("car").expect("car entry");
        assert_eq!(car.mesh_entities, 2);
        assert_eq!(car.triangles, 4);
        assert_eq!(car.vertices, 8);

        let track = budget.by_subsystem.get("track").expect("track entry");
        assert_eq!(track.mesh_entities, 1);
        assert_eq!(track.triangles, 1);
        assert_eq!(track.vertices, 3);

        let other = budget.by_subsystem.get("other").expect("other entry");
        assert_eq!(other.mesh_entities, 0);
    }
}
