//! GLB-backed car geometry, procedural livery texture, and mesh validation helpers.

pub mod glb_loader;
pub mod models;

pub use models::{
    CarBodyMeshes, CarModelBundle, CarModelLayout, CarWheelMeshes, build_car_model,
    build_ghost_meshes_with_design,
};

#[cfg(test)]
pub(crate) mod tests {
    use super::super::assets::{CarGlbAsset, resolve_assets_dir};
    use super::super::design::CarDesign;
    use super::*;
    use bevy::mesh::{Indices, VertexAttributeValues};
    use bevy::prelude::{Assets, Mesh, Vec3};
    use std::path::Path;

    pub(crate) fn assert_valid_mesh(mesh: &Mesh, label: &str) {
        let Some(VertexAttributeValues::Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("{label}: missing positions");
        };
        let Some(VertexAttributeValues::Float32x3(norm)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!("{label}: missing normals");
        };
        let Some(Indices::U32(idx)) = mesh.indices() else {
            panic!("{label}: missing U32 indices");
        };
        assert!(!pos.is_empty(), "{label}: empty positions");
        assert!(!idx.is_empty(), "{label}: empty indices");
        assert_eq!(pos.len(), norm.len(), "{label}: pos/norm len mismatch");
        assert_eq!(idx.len() % 3, 0, "{label}: indices not multiple of 3");

        for &i in idx {
            assert!((i as usize) < pos.len(), "{label}: index {i} out of bounds");
        }
        for (vi, (p, n)) in pos.iter().zip(norm.iter()).enumerate() {
            assert!(
                p.iter().all(|v| v.is_finite()),
                "{label}: non-finite position at {vi}"
            );
            assert!(
                n.iter().all(|v| v.is_finite()),
                "{label}: non-finite normal at {vi}"
            );
            let nlen = Vec3::from_array(*n).length();
            assert!(
                (nlen - 1.0).abs() < 1e-3,
                "{label}: normal at {vi} not unit length ({nlen})"
            );
        }
    }

    fn assert_outward_normals(mesh: &Mesh, label: &str, side_threshold: f32) {
        let VertexAttributeValues::Float32x3(pos) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
        else {
            unreachable!();
        };
        let VertexAttributeValues::Float32x3(norm) =
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL).unwrap()
        else {
            unreachable!();
        };

        let max_y = pos.iter().map(|p| p[1]).fold(f32::NEG_INFINITY, f32::max);
        let mut top_sum = 0.0f32;
        let mut top_cnt = 0usize;
        let mut right_sum = 0.0f32;
        let mut right_cnt = 0usize;
        let mut left_sum = 0.0f32;
        let mut left_cnt = 0usize;

        for (p, n) in pos.iter().zip(norm.iter()) {
            if p[1] > max_y - 0.12 {
                top_sum += n[1];
                top_cnt += 1;
            }
            if p[2] > side_threshold {
                right_sum += n[2];
                right_cnt += 1;
            }
            if p[2] < -side_threshold {
                left_sum += n[2];
                left_cnt += 1;
            }
        }

        assert!(
            top_cnt > 0 && top_sum / top_cnt as f32 > 0.45,
            "{label}: top normals not +Y"
        );
        assert!(
            right_cnt > 0 && right_sum / right_cnt as f32 > 0.40,
            "{label}: right flank normals not +Z"
        );
        assert!(
            left_cnt > 0 && (left_sum / left_cnt as f32) < -0.40,
            "{label}: left flank normals not -Z"
        );
    }

    #[test]
    fn car_glb_meshes_are_valid_and_outward_wound() {
        for model in super::super::design::CarModelId::ALL {
            let design = CarDesign {
                model,
                ..CarDesign::default()
            };
            let glb_path = Path::new(&resolve_assets_dir()).join(design.model.asset_paths().glb);
            let bytes = std::fs::read(&glb_path)
                .unwrap_or_else(|e| panic!("{} must exist: {e}", glb_path.display()));
            let mut meshes = Assets::<Mesh>::default();
            let asset = CarGlbAsset::from_glb_bytes_with(&bytes, |_, m| meshes.add(m))
                .unwrap_or_else(|e| panic!("{} must parse: {e}", glb_path.display()));
            let bundle = build_car_model(&asset, &design).expect("car model bundle");

            assert_valid_mesh(
                meshes.get(&bundle.body.body_shell).expect("body_shell"),
                "body_shell",
            );
            assert_outward_normals(
                meshes.get(&bundle.body.body_shell).expect("body_shell"),
                "body_shell",
                0.85,
            );
            assert_valid_mesh(
                meshes.get(&bundle.body.brake_lights).expect("brake_lights"),
                "brake_lights",
            );
            let wing_handle = bundle.body.wing_carbon.as_ref().expect("wing_carbon");
            assert_valid_mesh(meshes.get(wing_handle).expect("wing_carbon"), "wing_carbon");

            let wheel_checks = [
                ("front_wheel_l", bundle.wheels.front_wheel_l.as_ref()),
                ("front_wheel_r", bundle.wheels.front_wheel_r.as_ref()),
                ("rear_wheel_l", bundle.wheels.rear_wheel_l.as_ref()),
                ("rear_wheel_r", bundle.wheels.rear_wheel_r.as_ref()),
            ];
            for (name, opt_mesh) in wheel_checks {
                let h = opt_mesh.expect(name);
                assert_valid_mesh(meshes.get(h).expect(name), name);
            }
        }
    }
}
