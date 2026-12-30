//! GLB-backed geometry assembly for `CarModelId::BrennerGt3Cup`.

use bevy::prelude::*;

use super::super::super::assets::CarGlbAsset;
use super::super::super::design::CarDesign;
use super::elena_gt3_cup::{
    assemble_glb_car_bundle, build_elena_gt3_cup_ghost_from_asset, resolve_headlight_anchor,
};
use super::{CarModelBundle, CarModelLayout};

/// Builds the complete `BrennerGt3Cup` mesh bundle and layout metadata from a loaded `CarGlbAsset`.
///
/// # Errors
/// Returns an error if any required car mesh is missing from `asset`.
pub fn build_brenner_gt3_cup_from_asset(
    asset: &CarGlbAsset,
    design: &CarDesign,
) -> Result<CarModelBundle, String> {
    let anchors = &asset.anchors;
    let (headlight_origin_y, headlight_z) = resolve_headlight_anchor(asset, design);
    let headlight_origin_x = anchors
        .get("light_front_L")
        .map_or(2.34, |p| (p.x + 0.44).max(2.34));
    let brake_light_x = anchors
        .get("light_rear_spoiler")
        .or_else(|| anchors.get("light_rear_L"))
        .map_or(-2.46, |p| (p.x - 0.26).min(-2.46));
    let layout = CarModelLayout {
        wheel_radius: 0.328,
        wheel_center_y: 0.330,
        front_half_track: 0.805,
        rear_half_track: 0.814,
        brake_decal_x: -3.55,
        brake_light_x,
        headlight_origin_x,
        headlight_origin_y,
        headlight_z,
        exhaust_flame_x: -2.06,
        exhaust_flame_y: 0.21,
        exhaust_flame_z_offsets: vec![-0.52, 0.52],
        calipers_enabled: false,
    };

    assemble_glb_car_bundle(asset, design, layout)
}

/// Builds the outer hologram mesh handles for the `BrennerGt3Cup` ghost car from `CarGlbAsset`.
///
/// # Errors
/// Returns an error if required ghost meshes are missing.
pub fn build_brenner_gt3_cup_ghost_from_asset(
    asset: &CarGlbAsset,
    meshes: &mut Assets<Mesh>,
) -> Result<(Handle<Mesh>, Option<Handle<Mesh>>, Option<Handle<Mesh>>), String> {
    build_elena_gt3_cup_ghost_from_asset(asset, meshes)
}

#[cfg(test)]
mod tests {
    use super::super::super::super::assets::resolve_assets_dir;
    use super::super::super::super::design::CarModelId;
    use super::*;
    use std::path::Path;

    #[test]
    fn builds_brenner_bundle_and_ghost_from_real_glb() {
        let glb_path =
            Path::new(&resolve_assets_dir()).join(CarModelId::BrennerGt3Cup.asset_paths().glb);
        let bytes = std::fs::read(&glb_path).expect("brenner_gt3_cup.glb must exist");
        let mut meshes = Assets::<Mesh>::default();
        let asset = CarGlbAsset::from_glb_bytes_with(&bytes, |_, m| meshes.add(m))
            .expect("brenner_gt3_cup.glb must parse");
        let design = CarDesign {
            model: CarModelId::BrennerGt3Cup,
            ..CarDesign::default()
        };

        let bundle = build_brenner_gt3_cup_from_asset(&asset, &design).expect("bundle");
        assert!(bundle.body.wing_carbon.is_some());
        assert!(bundle.body.headlight_lenses.is_some());
        assert!(bundle.wheels.front_wheel_l.is_some());
        assert!(bundle.layout.headlight_origin_x >= 2.34);
        assert!(bundle.layout.brake_light_x <= -2.46);
        assert!((bundle.layout.wheel_radius - 0.328).abs() < 1e-4);

        let (_, _, ghost_wing) =
            build_brenner_gt3_cup_ghost_from_asset(&asset, &mut meshes).expect("ghost");
        assert!(ghost_wing.is_some());

        let mut asset_no_anchors = asset;
        asset_no_anchors.anchors.clear();
        let fallback_bundle =
            build_brenner_gt3_cup_from_asset(&asset_no_anchors, &design).expect("fallback");
        assert!((fallback_bundle.layout.headlight_origin_x - 2.34).abs() < 1e-4);
        assert!((fallback_bundle.layout.brake_light_x + 2.46).abs() < 1e-4);
    }
}
