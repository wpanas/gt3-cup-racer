//! Procedural and GLB-backed geometry assembly for `CarModelId::ElenaGt3Cup`.

use std::collections::HashMap;

use bevy::prelude::*;

use super::super::super::design::CarDesign;
use super::super::glb_loader::{load_glb_anchors, load_glb_meshes, merge_bevy_meshes};
use super::{CarBodyMeshes, CarModelBundle, CarModelLayout, CarWheelMeshes};

const EMBEDDED_ELENA_GLB: &[u8] =
    include_bytes!("../../../../../../assets/models/elena_gt3_cup.glb");
#[cfg(not(target_arch = "wasm32"))]
const NATIVE_ELENA_GLB_PATH: &str = "assets/models/elena_gt3_cup.glb";

fn load_elena_glb_bytes() -> Vec<u8> {
    #[cfg(not(target_arch = "wasm32"))]
    if let Ok(disk_bytes) = std::fs::read(NATIVE_ELENA_GLB_PATH) {
        return disk_bytes;
    }
    EMBEDDED_ELENA_GLB.to_vec()
}

/// Builds the complete `ElenaGt3Cup` mesh bundle and layout metadata.
pub fn build_elena_gt3_cup_model(
    _front_x: f32,
    _rear_x: f32,
    design: &CarDesign,
) -> CarModelBundle {
    let bytes = load_elena_glb_bytes();
    build_elena_gt3_cup_from_glb_bytes(&bytes, design)
        .expect("assets/models/elena_gt3_cup.glb must parse and contain all required meshes")
}

/// Builds the outer hologram meshes for the `ElenaGt3Cup` ghost car.
pub fn build_elena_gt3_cup_ghost(
    _front_x: f32,
    _rear_x: f32,
    _design: &CarDesign,
) -> (Mesh, Option<Mesh>, Option<Mesh>) {
    let bytes = load_elena_glb_bytes();
    build_elena_gt3_cup_ghost_from_glb_bytes(&bytes)
        .expect("assets/models/elena_gt3_cup.glb must parse and contain ghost meshes")
}

fn take_required_mesh(meshes: &mut HashMap<String, Mesh>, name: &str) -> Result<Mesh, String> {
    meshes
        .remove(name)
        .ok_or_else(|| format!("GLB missing required mesh '{name}'"))
}

/// Builds the complete `ElenaGt3Cup` mesh bundle and layout metadata from GLB bytes.
///
/// # Errors
/// Returns an error if the GLB fails to parse or any required car mesh is missing.
pub fn build_elena_gt3_cup_from_glb_bytes(
    glb_bytes: &[u8],
    design: &CarDesign,
) -> Result<CarModelBundle, String> {
    let mut meshes = load_glb_meshes(glb_bytes)?;
    let anchors = load_glb_anchors(glb_bytes)?;

    let (headlight_origin_y, headlight_z) =
        match (anchors.get("light_front_L"), anchors.get("light_front_R")) {
            (Some(l), Some(r)) => (f32::midpoint(l.y, r.y), f32::midpoint(l.z.abs(), r.z.abs())),
            (Some(p), None) | (None, Some(p)) => (p.y, p.z.abs()),
            (None, None) => (0.57, design.lights.headlight_z),
        };
    let headlight_origin_x = anchors
        .get("light_front_L")
        .map_or(2.18, |p| (p.x + 0.42).max(2.18));
    let brake_light_x = anchors
        .get("light_rear_spoiler")
        .or_else(|| anchors.get("light_rear_L"))
        .map_or(-2.42, |p| (p.x - 0.26).min(-2.42));

    let layout = CarModelLayout {
        wheel_radius: 0.34,
        wheel_center_y: 0.342,
        front_half_track: 0.786,
        rear_half_track: 0.795,
        brake_decal_x: -3.55,
        brake_light_x,
        headlight_origin_x,
        headlight_origin_y,
        headlight_z,
        exhaust_flame_x: -2.12,
        exhaust_flame_y: 0.21,
        exhaust_flame_z_offsets: vec![-0.44, 0.44],
        calipers_enabled: false,
    };

    let body_meshes = CarBodyMeshes {
        body_shell: take_required_mesh(&mut meshes, "body_shell")?,
        underbody: meshes.remove("underbody"),
        arch_lips: meshes.remove("arch_lips"),
        greenhouse_glass: meshes.remove("greenhouse_glass"),
        roof_and_pillars: None,
        roof_stripe: None,
        window_trim: meshes.remove("window_trim"),
        aero_carbon_kit: meshes.remove("aero_carbon_kit"),
        mirror_caps: meshes.remove("mirror_caps"),
        exhaust_tips: meshes.remove("exhaust_tips"),
        wing_carbon: meshes.remove("wing_carbon"),
        wing_endplates: meshes.remove("wing_endplates"),
        headlight_housings: design
            .lights
            .headlights_enabled
            .then(|| meshes.remove("headlight_housings"))
            .flatten(),
        headlight_lenses: design
            .lights
            .headlights_enabled
            .then(|| meshes.remove("headlight_lenses"))
            .flatten(),
        rear_light_panel: meshes.remove("rear_light_panel"),
        brake_lights: take_required_mesh(&mut meshes, "brake_lights")?,
    };

    let wheel_meshes = CarWheelMeshes {
        front_wheel_l: Some(take_required_mesh(&mut meshes, "front_wheel_l")?),
        front_wheel_r: Some(take_required_mesh(&mut meshes, "front_wheel_r")?),
        rear_wheel_l: Some(take_required_mesh(&mut meshes, "rear_wheel_l")?),
        rear_wheel_r: Some(take_required_mesh(&mut meshes, "rear_wheel_r")?),
        front_tire: meshes.remove("front_tire"),
        rear_tire: meshes.remove("rear_tire"),
        front_rim_l: meshes.remove("front_rim_l"),
        front_rim_r: meshes.remove("front_rim_r"),
        rear_rim_l: meshes.remove("rear_rim_l"),
        rear_rim_r: meshes.remove("rear_rim_r"),
        front_lock_l: meshes.remove("front_lock_l"),
        front_lock_r: meshes.remove("front_lock_r"),
        rear_lock_l: meshes.remove("rear_lock_l"),
        rear_lock_r: meshes.remove("rear_lock_r"),
        rotor_l: meshes.remove("rotor_l"),
        rotor_r: meshes.remove("rotor_r"),
        caliper_l: meshes.remove("caliper_l"),
        caliper_r: meshes.remove("caliper_r"),
    };

    Ok(CarModelBundle {
        layout,
        body: body_meshes,
        wheels: wheel_meshes,
    })
}

/// Builds the outer hologram meshes for the `ElenaGt3Cup` ghost car from GLB bytes.
///
/// # Errors
/// Returns an error if the GLB fails to parse or required ghost meshes are missing.
pub fn build_elena_gt3_cup_ghost_from_glb_bytes(
    glb_bytes: &[u8],
) -> Result<(Mesh, Option<Mesh>, Option<Mesh>), String> {
    let mut meshes = load_glb_meshes(glb_bytes)?;
    let body_mesh = match meshes.remove("ghost_body") {
        Some(gb) => gb,
        None => take_required_mesh(&mut meshes, "body_shell")?,
    };
    let glass = meshes.remove("greenhouse_glass");
    let wing = if let Some(gw) = meshes.remove("ghost_wing") {
        Some(gw)
    } else {
        match (meshes.get("wing_carbon"), meshes.get("wing_endplates")) {
            (Some(wc), Some(we)) => Some(merge_bevy_meshes(&[wc, we])),
            (Some(wc), None) => Some(wc.clone()),
            (None, Some(we)) => Some(we.clone()),
            (None, None) => None,
        }
    };
    Ok((body_mesh, glass, wing))
}

#[cfg(test)]
mod tests {
    use super::super::super::glb_loader::tests::pack_glb;
    use super::*;

    fn synthetic_elena_glb() -> Vec<u8> {
        let mut bin = Vec::new();
        for v in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
            bin.extend_from_slice(&v.to_le_bytes());
        }
        let pos_len = bin.len();
        let idx_off = bin.len();
        for i in [0u16, 1, 2] {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        let idx_len = bin.len() - idx_off;

        let names = [
            "body_shell",
            "wing_carbon",
            "brake_lights",
            "front_wheel_l",
            "front_wheel_r",
            "rear_wheel_l",
            "rear_wheel_r",
        ];
        let mesh_entries: Vec<String> = names
            .iter()
            .map(|n| {
                format!(
                    r#"{{"name":"{n}","primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}"#
                )
            })
            .collect();

        let json = format!(
            r#"{{
              "bufferViews": [
                {{"byteOffset": 0, "byteLength": {pos_len}}},
                {{"byteOffset": {idx_off}, "byteLength": {idx_len}}}
              ],
              "accessors": [
                {{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"}},
                {{"bufferView": 1, "componentType": 5123, "count": 3, "type": "SCALAR"}}
              ],
              "nodes": [
                {{"name": "light_front_L", "translation": [1.76, 0.69, -0.68]}},
                {{"name": "light_front_R", "translation": [1.76, 0.69, 0.68]}},
                {{"name": "light_rear_spoiler", "translation": [-2.16, 1.37, 0.01]}}
              ],
              "meshes": [{}]
            }}"#,
            mesh_entries.join(",")
        );
        pack_glb(&json, &bin)
    }

    #[test]
    fn builds_elena_bundle_and_ghost_from_synthetic_glb() {
        let glb = synthetic_elena_glb();
        let mut design = CarDesign::default();
        let bundle = build_elena_gt3_cup_from_glb_bytes(&glb, &design).expect("bundle");
        assert!(bundle.body.roof_and_pillars.is_none());
        assert!(bundle.body.wing_carbon.is_some());
        assert!(bundle.wheels.front_wheel_l.is_some());
        assert_eq!(bundle.layout.exhaust_flame_z_offsets, vec![-0.44, 0.44]);
        assert!((bundle.layout.headlight_origin_y - 0.69).abs() < 1e-4);
        assert!((bundle.layout.headlight_z - 0.68).abs() < 1e-4);
        assert!(bundle.layout.headlight_origin_x >= 2.18);
        assert!(bundle.layout.brake_light_x <= -2.42);

        design.lights.headlights_enabled = false;
        let bundle_no_lights = build_elena_gt3_cup_from_glb_bytes(&glb, &design).expect("bundle");
        assert!(bundle_no_lights.body.headlight_housings.is_none());
        assert!(bundle_no_lights.body.headlight_lenses.is_none());

        let (_, ghost_glass, ghost_wing) =
            build_elena_gt3_cup_ghost_from_glb_bytes(&glb).expect("ghost");
        assert!(ghost_glass.is_none());
        assert!(ghost_wing.is_some());

        let (g_body, _, g_wing) = build_elena_gt3_cup_ghost(1.3, -1.1, &design);
        assert!(g_body.count_vertices() > 100);
        assert!(g_wing.is_some());

        let min_glb = pack_glb(
            r#"{
              "bufferViews": [{"byteOffset": 0, "byteLength": 36}],
              "accessors": [{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"}],
              "meshes": [
                {"name": "body_shell", "primitives": [{"attributes": {"POSITION": 0}}]},
                {"name": "wing_carbon", "primitives": [{"attributes": {"POSITION": 0}}]},
                {"name": "wing_endplates", "primitives": [{"attributes": {"POSITION": 0}}]}
              ]
            }"#,
            &[0u8; 36],
        );
        let (_, _, merged_wing) =
            build_elena_gt3_cup_ghost_from_glb_bytes(&min_glb).expect("merged ghost");
        assert_eq!(merged_wing.expect("wing").count_vertices(), 6);
    }
}
