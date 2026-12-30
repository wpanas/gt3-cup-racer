//! GLB-backed geometry assembly for `CarModelId::ElenaGt3Cup`.

use bevy::prelude::*;

use super::super::super::assets::CarGlbAsset;
use super::super::super::design::CarDesign;
use super::super::glb_loader::merge_bevy_meshes;
use super::{CarBodyMeshes, CarModelBundle, CarModelLayout, CarWheelMeshes};

fn take_required_mesh(asset: &CarGlbAsset, name: &str) -> Result<Handle<Mesh>, String> {
    asset
        .meshes
        .get(name)
        .cloned()
        .ok_or_else(|| format!("GLB missing required mesh '{name}'"))
}

fn opt_mesh(asset: &CarGlbAsset, name: &str) -> Option<Handle<Mesh>> {
    asset.meshes.get(name).cloned()
}

pub(super) fn resolve_headlight_anchor(asset: &CarGlbAsset, design: &CarDesign) -> (f32, f32) {
    let anchors = &asset.anchors;
    match (anchors.get("light_front_L"), anchors.get("light_front_R")) {
        (Some(l), Some(r)) => (f32::midpoint(l.y, r.y), f32::midpoint(l.z.abs(), r.z.abs())),
        (Some(p), None) | (None, Some(p)) => (p.y, p.z.abs()),
        (None, None) => (0.57, design.lights.headlight_z),
    }
}

pub(super) fn assemble_glb_car_bundle(
    asset: &CarGlbAsset,
    design: &CarDesign,
    layout: CarModelLayout,
) -> Result<CarModelBundle, String> {
    let body_meshes = CarBodyMeshes {
        body_shell: take_required_mesh(asset, "body_shell")?,
        underbody: opt_mesh(asset, "underbody"),
        arch_lips: opt_mesh(asset, "arch_lips"),
        greenhouse_glass: opt_mesh(asset, "greenhouse_glass"),
        roof_and_pillars: None,
        roof_stripe: None,
        window_trim: opt_mesh(asset, "window_trim"),
        aero_carbon_kit: opt_mesh(asset, "aero_carbon_kit"),
        mirror_caps: opt_mesh(asset, "mirror_caps"),
        exhaust_tips: opt_mesh(asset, "exhaust_tips"),
        wing_carbon: opt_mesh(asset, "wing_carbon"),
        wing_endplates: opt_mesh(asset, "wing_endplates"),
        headlight_housings: design
            .lights
            .headlights_enabled
            .then(|| opt_mesh(asset, "headlight_housings"))
            .flatten(),
        headlight_lenses: design
            .lights
            .headlights_enabled
            .then(|| opt_mesh(asset, "headlight_lenses"))
            .flatten(),
        rear_light_panel: opt_mesh(asset, "rear_light_panel"),
        brake_lights: take_required_mesh(asset, "brake_lights")?,
    };

    let wheel_meshes = CarWheelMeshes {
        front_wheel_l: Some(take_required_mesh(asset, "front_wheel_l")?),
        front_wheel_r: Some(take_required_mesh(asset, "front_wheel_r")?),
        rear_wheel_l: Some(take_required_mesh(asset, "rear_wheel_l")?),
        rear_wheel_r: Some(take_required_mesh(asset, "rear_wheel_r")?),
        front_tire: opt_mesh(asset, "front_tire"),
        rear_tire: opt_mesh(asset, "rear_tire"),
        front_rim_l: opt_mesh(asset, "front_rim_l"),
        front_rim_r: opt_mesh(asset, "front_rim_r"),
        rear_rim_l: opt_mesh(asset, "rear_rim_l"),
        rear_rim_r: opt_mesh(asset, "rear_rim_r"),
        front_lock_l: opt_mesh(asset, "front_lock_l"),
        front_lock_r: opt_mesh(asset, "front_lock_r"),
        rear_lock_l: opt_mesh(asset, "rear_lock_l"),
        rear_lock_r: opt_mesh(asset, "rear_lock_r"),
        rotor_l: opt_mesh(asset, "rotor_l"),
        rotor_r: opt_mesh(asset, "rotor_r"),
        caliper_l: opt_mesh(asset, "caliper_l"),
        caliper_r: opt_mesh(asset, "caliper_r"),
    };

    Ok(CarModelBundle {
        layout,
        body: body_meshes,
        wheels: wheel_meshes,
    })
}

/// Builds the complete `ElenaGt3Cup` mesh bundle and layout metadata from a loaded `CarGlbAsset`.
///
/// # Errors
/// Returns an error if any required car mesh is missing from `asset`.
pub fn build_elena_gt3_cup_from_asset(
    asset: &CarGlbAsset,
    design: &CarDesign,
) -> Result<CarModelBundle, String> {
    let anchors = &asset.anchors;
    let (headlight_origin_y, headlight_z) = resolve_headlight_anchor(asset, design);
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

    assemble_glb_car_bundle(asset, design, layout)
}

/// Builds the outer hologram mesh handles for the `ElenaGt3Cup` ghost car from `CarGlbAsset`.
///
/// # Errors
/// Returns an error if required ghost meshes are missing.
pub fn build_elena_gt3_cup_ghost_from_asset(
    asset: &CarGlbAsset,
    meshes: &mut Assets<Mesh>,
) -> Result<(Handle<Mesh>, Option<Handle<Mesh>>, Option<Handle<Mesh>>), String> {
    let body_mesh = match opt_mesh(asset, "ghost_body") {
        Some(gb) => gb,
        None => take_required_mesh(asset, "body_shell")?,
    };
    let glass = opt_mesh(asset, "greenhouse_glass");
    let wing = if let Some(gw) = opt_mesh(asset, "ghost_wing") {
        Some(gw)
    } else {
        match (
            asset.meshes.get("wing_carbon").and_then(|h| meshes.get(h)),
            asset
                .meshes
                .get("wing_endplates")
                .and_then(|h| meshes.get(h)),
        ) {
            (Some(wc), Some(we)) => Some(meshes.add(merge_bevy_meshes(&[wc, we]))),
            _ => opt_mesh(asset, "wing_carbon").or_else(|| opt_mesh(asset, "wing_endplates")),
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
        let mut meshes = Assets::<Mesh>::default();
        let asset = CarGlbAsset::from_glb_bytes_with(&glb, |_, m| meshes.add(m)).expect("asset");
        let mut design = CarDesign::default();
        let bundle = build_elena_gt3_cup_from_asset(&asset, &design).expect("bundle");
        assert!(bundle.body.roof_and_pillars.is_none());
        assert!(bundle.body.wing_carbon.is_some());
        assert!(bundle.wheels.front_wheel_l.is_some());
        assert_eq!(bundle.layout.exhaust_flame_z_offsets, vec![-0.44, 0.44]);
        assert!((bundle.layout.headlight_origin_y - 0.69).abs() < 1e-4);
        assert!((bundle.layout.headlight_z - 0.68).abs() < 1e-4);
        assert!(bundle.layout.headlight_origin_x >= 2.18);
        assert!(bundle.layout.brake_light_x <= -2.42);

        let mut single = CarGlbAsset {
            meshes: asset.meshes.clone(),
            anchors: std::collections::HashMap::new(),
        };
        let no_anchor = build_elena_gt3_cup_from_asset(&single, &design).expect("no anchors");
        assert!((no_anchor.layout.headlight_origin_y - 0.57).abs() < 1e-4);
        assert!((no_anchor.layout.headlight_origin_x - 2.18).abs() < 1e-4);
        assert!((no_anchor.layout.brake_light_x + 2.42).abs() < 1e-4);

        single
            .anchors
            .insert("light_front_R".to_string(), Vec3::new(1.9, 0.7, 0.66));
        single
            .anchors
            .insert("light_rear_L".to_string(), Vec3::new(-2.5, 0.7, -0.6));
        let one_side = build_elena_gt3_cup_from_asset(&single, &design).expect("one side");
        assert!((one_side.layout.headlight_origin_y - 0.7).abs() < 1e-4);
        assert!((one_side.layout.headlight_z - 0.66).abs() < 1e-4);
        assert!((one_side.layout.brake_light_x + 2.76).abs() < 1e-4);

        design.lights.headlights_enabled = false;
        let bundle_no_lights = build_elena_gt3_cup_from_asset(&asset, &design).expect("bundle");
        assert!(bundle_no_lights.body.headlight_housings.is_none());
        assert!(bundle_no_lights.body.headlight_lenses.is_none());

        let (_, ghost_glass, ghost_wing) =
            build_elena_gt3_cup_ghost_from_asset(&asset, &mut meshes).expect("ghost");
        assert!(ghost_glass.is_none());
        assert!(ghost_wing.is_some());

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
        let min_asset =
            CarGlbAsset::from_glb_bytes_with(&min_glb, |_, m| meshes.add(m)).expect("min_asset");
        let (_, _, merged_wing) =
            build_elena_gt3_cup_ghost_from_asset(&min_asset, &mut meshes).expect("merged ghost");
        let merged_handle = merged_wing.expect("wing");
        assert_eq!(
            meshes
                .get(&merged_handle)
                .expect("merged mesh")
                .count_vertices(),
            6
        );
    }
}
