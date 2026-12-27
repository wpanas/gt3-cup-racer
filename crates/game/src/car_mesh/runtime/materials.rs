//! PBR car paint, brake-lens glow, and material palette builders.

use bevy::{
    asset::RenderAssetUsages,
    image::{CompressedImageFormats, ImageSampler, ImageType},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

const EMBEDDED_ALBEDO_JPG: &[u8] = include_bytes!("../../../../../assets/models/elena_albedo.jpg");
const EMBEDDED_MR_JPG: &[u8] = include_bytes!("../../../../../assets/models/elena_mr.jpg");

fn load_embedded_or_disk_jpg(disk_path: &str, embedded: &[u8], is_srgb: bool) -> Image {
    #[cfg(not(target_arch = "wasm32"))]
    let bytes = std::fs::read(disk_path).unwrap_or_else(|_| embedded.to_vec());
    #[cfg(target_arch = "wasm32")]
    let bytes = {
        let _ = disk_path;
        embedded
    };

    Image::from_buffer(
        #[cfg(not(target_arch = "wasm32"))]
        &bytes,
        #[cfg(target_arch = "wasm32")]
        bytes,
        ImageType::Extension("jpg"),
        CompressedImageFormats::NONE,
        is_srgb,
        ImageSampler::default(),
        RenderAssetUsages::RENDER_WORLD,
    )
    .expect("embedded car PBR JPEG must decode")
}

use super::super::design::{CarDesign, MaterialDesign};

/// Brake lamp lens look when the brakes are released (dark smoked red).
const BRAKE_LENS_OFF_BASE: Color = Color::srgb(0.42, 0.03, 0.025);
const BRAKE_LENS_OFF_EMISSIVE: LinearRgba = LinearRgba::rgb(1.1, 0.03, 0.02);
/// Brake lamp lens look when braking (bright glowing red LED).
const BRAKE_LENS_ON_BASE: Color = Color::srgb(1.0, 0.10, 0.08);
const BRAKE_LENS_ON_EMISSIVE: LinearRgba = LinearRgba::rgb(14.0, 0.55, 0.35);
/// Luminous power (lumens) of the red road glow while braking.
pub const BRAKE_GLOW_INTENSITY: f32 = 12_000.0;

pub(super) fn srgb_from_array(rgb: [f32; 3]) -> Color {
    Color::srgb(rgb[0], rgb[1], rgb[2])
}

pub(super) fn linear_from_array(rgb: [f32; 3]) -> LinearRgba {
    LinearRgba::rgb(rgb[0], rgb[1], rgb[2])
}

/// Generates a soft radial-elliptical glow texture with zero alpha along its borders.
pub(super) fn make_brake_glow_texture() -> Image {
    const SIZE: usize = 32;
    let mut data = vec![0u8; SIZE * SIZE * 4];
    for y in 0..SIZE {
        let ny = y as f32 / (SIZE - 1) as f32 * 2.0 - 1.0;
        for x in 0..SIZE {
            // Bias the hotspot toward the +X edge (closer to the tail lamp) and fade out behind.
            let nx = x as f32 / (SIZE - 1) as f32 * 2.0 - 1.0;
            let dx = (nx - 0.35) / 1.35;
            let dist = (dx * dx + ny * ny).sqrt();
            // Smooth falloff that reaches 0 cleanly before the quad edge.
            let radial = (1.0 - dist).clamp(0.0, 1.0);
            let edge_fade = (1.0 - nx.abs()).min(1.0 - ny.abs()).clamp(0.0, 0.25) / 0.25;
            let alpha = (radial * radial * edge_fade).clamp(0.0, 1.0);
            let idx = (y * SIZE + x) * 4;
            data[idx] = 255;
            data[idx + 1] = 255;
            data[idx + 2] = 255;
            data[idx + 3] = (alpha * 255.0).round() as u8;
        }
    }
    Image::new(
        Extent3d {
            width: SIZE as u32,
            height: SIZE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// Generates a soft tapered forward-facing headlight beam texture with zero border alpha.
pub(super) fn make_headlight_beam_texture() -> Image {
    const SIZE: usize = 64;
    let mut data = vec![0u8; SIZE * SIZE * 4];
    for y in 0..SIZE {
        let ny = y as f32 / (SIZE - 1) as f32 * 2.0 - 1.0;
        for x in 0..SIZE {
            let nx = x as f32 / (SIZE - 1) as f32 * 2.0 - 1.0;
            // Beam originates near -X (bumper) and fans forward toward +X with a crisp xenon core + halo.
            let t = f32::midpoint(nx, 1.0).clamp(0.0, 1.0);
            let half_width = 0.12 + 0.68 * t;
            let lateral = (ny.abs() / half_width).clamp(0.0, 1.0);
            let core_lat = (ny.abs() / (0.08 + 0.34 * t)).clamp(0.0, 1.0);
            let core = (1.0 - core_lat * core_lat).powi(3) * 0.72;
            let halo = (1.0 - lateral * lateral).powi(2) * 0.42;
            let entry_fade = (t / 0.08).clamp(0.0, 1.0);
            let distance_falloff = (-t * 2.55).exp() * (1.0 - t).powf(1.3);
            let edge_fade = (1.0 - nx.abs()).min(1.0 - ny.abs()).clamp(0.0, 0.28) / 0.28;
            let alpha = (entry_fade * distance_falloff * (core + halo) * edge_fade).clamp(0.0, 1.0);
            let blue_tint = (1.0 - core).clamp(0.0, 1.0);
            let idx = (y * SIZE + x) * 4;
            data[idx] = (255.0 - blue_tint * 42.0).round() as u8;
            data[idx + 1] = (255.0 - blue_tint * 18.0).round() as u8;
            data[idx + 2] = 255;
            data[idx + 3] = (alpha * 255.0).round() as u8;
        }
    }
    Image::new(
        Extent3d {
            width: SIZE as u32,
            height: SIZE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// Applies the on/off brake lamp look to a brake light material with explicit colors.
pub fn apply_brake_lens_colors(
    mat: &mut StandardMaterial,
    braking: bool,
    off_base: Color,
    off_emissive: LinearRgba,
    on_base: Color,
    on_emissive: LinearRgba,
) {
    if braking {
        mat.base_color = on_base;
        mat.emissive = on_emissive;
    } else {
        mat.base_color = off_base;
        mat.emissive = off_emissive;
    }
}

/// Applies the default on/off brake lamp look to the shared brake light material.
pub fn apply_brake_lens(mat: &mut StandardMaterial, braking: bool) {
    apply_brake_lens_colors(
        mat,
        braking,
        BRAKE_LENS_OFF_BASE,
        BRAKE_LENS_OFF_EMISSIVE,
        BRAKE_LENS_ON_BASE,
        BRAKE_LENS_ON_EMISSIVE,
    );
}

/// Shiny metallic clearcoat paint material configured from `MaterialDesign`.
pub fn gt_metallic_paint_material_from_design(
    base_color: Color,
    mat: &MaterialDesign,
) -> StandardMaterial {
    StandardMaterial {
        base_color,
        metallic: mat.paint_metallic,
        perceptual_roughness: mat.paint_roughness,
        reflectance: mat.paint_reflectance,
        clearcoat: mat.clearcoat,
        clearcoat_perceptual_roughness: mat.clearcoat_roughness,
        ..default()
    }
}

/// Shiny metallic clearcoat paint material for the GT3 Cup car.
/// Ready to extend with a custom WESL (`MaterialExtension`) shader for metallic flake or liveries.
pub fn gt_metallic_paint_material(base_color: Color) -> StandardMaterial {
    gt_metallic_paint_material_from_design(base_color, &MaterialDesign::default())
}

pub(super) struct CarMaterialPalette {
    pub meshy_pbr: Handle<StandardMaterial>,
    pub body_paint: Handle<StandardMaterial>,
    pub white_paint: Handle<StandardMaterial>,
    pub carbon: Handle<StandardMaterial>,
    pub glass: Handle<StandardMaterial>,
    pub tire: Handle<StandardMaterial>,
    pub rim: Handle<StandardMaterial>,
    pub center_lock: Handle<StandardMaterial>,
    pub rotor: Handle<StandardMaterial>,
    pub caliper: Handle<StandardMaterial>,
    pub exhaust: Handle<StandardMaterial>,
    pub headlight: Handle<StandardMaterial>,
    pub brake_light: Handle<StandardMaterial>,
    pub rear_panel: Handle<StandardMaterial>,
    pub brake_glow_decal: Handle<StandardMaterial>,
    pub headlight_beam_decal: Handle<StandardMaterial>,
    pub off_base: Color,
    pub off_emissive: LinearRgba,
    pub on_base: Color,
    pub on_emissive: LinearRgba,
}

fn build_brake_lens_handle(
    materials: &mut Assets<StandardMaterial>,
    off_base: Color,
    off_emissive: LinearRgba,
    on_base: Color,
    on_emissive: LinearRgba,
) -> Handle<StandardMaterial> {
    let mut brake_lens = StandardMaterial {
        perceptual_roughness: 0.12,
        reflectance: 0.6,
        ..default()
    };
    apply_brake_lens_colors(
        &mut brake_lens,
        false,
        off_base,
        off_emissive,
        on_base,
        on_emissive,
    );
    materials.add(brake_lens)
}

fn pbr_mat(
    materials: &mut Assets<StandardMaterial>,
    base_color: Color,
    metallic: f32,
    perceptual_roughness: f32,
) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color,
        metallic,
        perceptual_roughness,
        ..default()
    })
}

fn build_decal_material(
    materials: &mut Assets<StandardMaterial>,
    texture: Handle<Image>,
    base_color: Color,
) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color,
        base_color_texture: Some(texture),
        unlit: true,
        alpha_mode: AlphaMode::Add,
        cull_mode: None,
        ..default()
    })
}

fn build_headlight_material(
    materials: &mut Assets<StandardMaterial>,
    headlight_color: [f32; 3],
    headlight_emissive: [f32; 3],
    headlights_on: bool,
) -> Handle<StandardMaterial> {
    materials.add(if headlights_on {
        StandardMaterial {
            base_color: srgb_from_array(headlight_color),
            emissive: linear_from_array(headlight_emissive),
            ..default()
        }
    } else {
        StandardMaterial {
            base_color: Color::srgb(0.95, 0.97, 1.0),
            emissive: LinearRgba::rgb(1.8, 1.85, 2.0),
            ..default()
        }
    })
}

fn build_meshy_pbr_material(
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
) -> Handle<StandardMaterial> {
    let albedo_tex = images.add(load_embedded_or_disk_jpg(
        "assets/models/elena_albedo.jpg",
        EMBEDDED_ALBEDO_JPG,
        true,
    ));
    let mr_tex = images.add(load_embedded_or_disk_jpg(
        "assets/models/elena_mr.jpg",
        EMBEDDED_MR_JPG,
        false,
    ));
    materials.add(StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: Some(albedo_tex),
        metallic: 1.0,
        perceptual_roughness: 1.0,
        metallic_roughness_texture: Some(mr_tex),
        clearcoat: 0.45,
        clearcoat_perceptual_roughness: 0.12,
        ..default()
    })
}

impl CarMaterialPalette {
    pub(super) fn build(
        materials: &mut Assets<StandardMaterial>,
        images: &mut Assets<Image>,
        design: &CarDesign,
        headlights_on: bool,
    ) -> Self {
        let mat_cfg = &design.materials;
        let light_cfg = &design.lights;

        let off_base = srgb_from_array(light_cfg.brake_off_color);
        let off_emissive = linear_from_array(light_cfg.brake_off_emissive);
        let on_base = srgb_from_array(light_cfg.brake_on_color);
        let on_emissive = linear_from_array(light_cfg.brake_on_emissive);

        let brake_light =
            build_brake_lens_handle(materials, off_base, off_emissive, on_base, on_emissive);
        let brake_glow_tex = images.add(make_brake_glow_texture());
        let headlight_beam_tex = images.add(make_headlight_beam_texture());
        let bc = light_cfg.brake_on_color;
        let hc = light_cfg.headlight_color;

        let meshy_pbr = build_meshy_pbr_material(materials, images);

        Self {
            meshy_pbr,
            body_paint: materials.add(gt_metallic_paint_material_from_design(
                srgb_from_array(design.livery.primary_color),
                mat_cfg,
            )),
            white_paint: materials.add(gt_metallic_paint_material_from_design(
                srgb_from_array(mat_cfg.secondary_paint_color),
                mat_cfg,
            )),
            carbon: pbr_mat(
                materials,
                srgb_from_array(mat_cfg.carbon_color),
                mat_cfg.carbon_metallic,
                mat_cfg.carbon_roughness,
            ),
            glass: materials.add(StandardMaterial {
                base_color: srgb_from_array(mat_cfg.glass_color),
                metallic: 0.25,
                perceptual_roughness: mat_cfg.glass_roughness,
                clearcoat: 1.0,
                clearcoat_perceptual_roughness: 0.02,
                ..default()
            }),
            tire: pbr_mat(
                materials,
                srgb_from_array(mat_cfg.tire_color),
                0.0,
                mat_cfg.tire_roughness,
            ),
            rim: pbr_mat(
                materials,
                srgb_from_array(mat_cfg.rim_color),
                mat_cfg.rim_metallic,
                mat_cfg.rim_roughness,
            ),
            center_lock: pbr_mat(
                materials,
                srgb_from_array(mat_cfg.center_lock_color),
                0.92,
                0.18,
            ),
            rotor: pbr_mat(materials, Color::srgb(0.62, 0.64, 0.68), 0.88, 0.30),
            caliper: materials.add(StandardMaterial {
                base_color: srgb_from_array(mat_cfg.caliper_color),
                metallic: 0.45,
                perceptual_roughness: 0.25,
                clearcoat: 0.8,
                ..default()
            }),
            exhaust: pbr_mat(
                materials,
                srgb_from_array(mat_cfg.exhaust_color),
                0.92,
                0.20,
            ),
            headlight: build_headlight_material(
                materials,
                light_cfg.headlight_color,
                light_cfg.headlight_emissive,
                headlights_on,
            ),
            brake_light,
            rear_panel: pbr_mat(materials, Color::srgb(0.02, 0.02, 0.025), 0.1, 0.18),
            brake_glow_decal: build_decal_material(
                materials,
                brake_glow_tex,
                Color::srgba(bc[0], bc[1], bc[2], 0.55),
            ),
            headlight_beam_decal: build_decal_material(
                materials,
                headlight_beam_tex,
                Color::srgba(
                    hc[0] * 0.82,
                    hc[1] * 0.92,
                    hc[2],
                    light_cfg.headlight_beam_decal_alpha * 0.72,
                ),
            ),
            off_base,
            off_emissive,
            on_base,
            on_emissive,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brake_lens_switches_emissive_and_base_color_sharply() {
        let mut mat = StandardMaterial::default();
        apply_brake_lens(&mut mat, false);
        let off_emissive_red = mat.emissive.red;
        let off_base_red = mat.base_color.to_srgba().red;

        apply_brake_lens(&mut mat, true);
        let on_emissive_red = mat.emissive.red;
        let on_base_red = mat.base_color.to_srgba().red;

        assert!(on_emissive_red > off_emissive_red * 10.0);
        assert!(on_base_red > off_base_red * 2.0);
    }

    #[test]
    fn brake_glow_texture_has_hotspot_and_zero_border_alpha() {
        let img = make_brake_glow_texture();
        let size = 32usize;
        let data = img.data.as_ref().expect("procedural image data");
        assert_eq!(data.len(), size * size * 4);

        let alpha_at = |x: usize, y: usize| data[(y * size + x) * 4 + 3];

        for i in 0..size {
            assert_eq!(alpha_at(i, 0), 0);
            assert_eq!(alpha_at(i, size - 1), 0);
            assert_eq!(alpha_at(0, i), 0);
            assert_eq!(alpha_at(size - 1, i), 0);
        }

        let hotspot = alpha_at(21, 16);
        assert!(
            hotspot > 200,
            "expected bright hotspot alpha, got {hotspot}"
        );
    }

    #[test]
    fn headlight_beam_texture_has_zero_border_alpha_and_forward_cone() {
        let img = make_headlight_beam_texture();
        let size = 64usize;
        let data = img.data.as_ref().expect("procedural image data");
        assert_eq!(data.len(), size * size * 4);

        let alpha_at = |x: usize, y: usize| data[(y * size + x) * 4 + 3];

        for i in 0..size {
            assert_eq!(alpha_at(i, 0), 0);
            assert_eq!(alpha_at(i, size - 1), 0);
            assert_eq!(alpha_at(0, i), 0);
            assert_eq!(alpha_at(size - 1, i), 0);
        }

        let near_core = alpha_at(10, size / 2);
        let far_edge = alpha_at(10, 8);
        assert!(
            near_core > 140,
            "expected bright headlight core alpha near bumper, got {near_core}"
        );
        assert!(
            near_core > far_edge,
            "expected beam center ({near_core}) brighter than lateral edge ({far_edge})"
        );
    }

    #[test]
    fn material_palette_builds_configured_paints_and_brake_lens() {
        let mut materials = Assets::<StandardMaterial>::default();
        let mut images = Assets::<Image>::default();
        let design = CarDesign::default();
        let palette = CarMaterialPalette::build(&mut materials, &mut images, &design, true);

        let body_mat = materials
            .get(&palette.meshy_pbr)
            .expect("meshy_pbr material");
        assert!(body_mat.base_color_texture.is_some());
        assert!((body_mat.clearcoat - 0.45).abs() < 1e-4);

        let brake_mat = materials
            .get(&palette.brake_light)
            .expect("brake_light material");
        assert_eq!(brake_mat.base_color, palette.off_base);

        let default_paint = gt_metallic_paint_material(Color::WHITE);
        assert!((default_paint.metallic - design.materials.paint_metallic).abs() < 1e-4);
    }
}
