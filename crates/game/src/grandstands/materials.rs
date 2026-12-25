//! Shared PBR material palette for grandstand concrete, steel, glass, and crowd.

use bevy::prelude::*;

use super::{banner::generate_fascia_banner_texture_for_palette, placement::GrandstandStyle};

/// Material palette preset for circuit grandstands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum GrandstandPalette {
    Standard,
    Coastal,
}

impl GrandstandPalette {
    pub(super) fn from_style(style: GrandstandStyle) -> Self {
        match style {
            GrandstandStyle::ZandvoortCoastal => Self::Coastal,
            GrandstandStyle::Standard | GrandstandStyle::StuttgartArena => Self::Standard,
        }
    }

    fn spec(self) -> GrandstandPaletteSpec {
        match self {
            Self::Standard => STANDARD_PALETTE,
            Self::Coastal => COASTAL_PALETTE,
        }
    }
}

/// Shared PBR material handles for grandstand architecture, seats, screens, crowds, and flashes.
pub(super) struct GrandstandMaterials {
    pub concrete: Handle<StandardMaterial>,
    pub steel: Handle<StandardMaterial>,
    pub roof: Handle<StandardMaterial>,
    pub glass_railing: Handle<StandardMaterial>,
    pub roof_glass: Handle<StandardMaterial>,
    pub amber_bay: Handle<StandardMaterial>,
    pub vip_glow: Handle<StandardMaterial>,
    pub trim_accent: Handle<StandardMaterial>,
    pub canopy_light: Handle<StandardMaterial>,
    pub seat_primary: Handle<StandardMaterial>,
    pub seat_secondary: Handle<StandardMaterial>,
    pub seat_tertiary: Handle<StandardMaterial>,
    pub banner: Handle<StandardMaterial>,
    pub screen: Handle<StandardMaterial>,
    pub fans: [Handle<StandardMaterial>; 4],
    pub head: Handle<StandardMaterial>,
    pub flash: Handle<StandardMaterial>,
}

struct GrandstandPaletteSpec {
    concrete: (Color, f32, f32),
    steel: (Color, f32, f32),
    roof: (Color, f32, f32, f32),
    amber_bay: (Color, LinearRgba, f32),
    vip_glow: (Color, LinearRgba, f32),
    trim_accent: (Color, LinearRgba, f32, f32),
    canopy_light: (Color, LinearRgba),
    seat_primary: (Color, f32),
    seat_secondary: (Color, f32),
    seat_tertiary: (Color, f32),
    banner: (LinearRgba, f32),
}

const STANDARD_PALETTE: GrandstandPaletteSpec = GrandstandPaletteSpec {
    concrete: (Color::srgb(0.42, 0.44, 0.49), 0.84, 0.25),
    steel: (Color::srgb(0.14, 0.16, 0.20), 0.75, 0.36),
    roof: (Color::srgb(0.10, 0.12, 0.16), 0.52, 0.34, 0.5),
    amber_bay: (
        Color::srgb(1.0, 0.80, 0.48),
        LinearRgba::rgb(4.4, 2.5, 0.85),
        0.22,
    ),
    vip_glow: (
        Color::srgb(1.0, 0.88, 0.68),
        LinearRgba::rgb(2.6, 1.85, 0.95),
        0.2,
    ),
    trim_accent: (
        Color::srgb(0.92, 0.14, 0.16),
        LinearRgba::rgb(3.2, 0.3, 0.25),
        0.0,
        0.5,
    ),
    canopy_light: (Color::srgb(0.95, 0.97, 1.0), LinearRgba::rgb(4.8, 5.1, 5.8)),
    seat_primary: (Color::srgb(0.78, 0.13, 0.15), 0.58),
    seat_secondary: (Color::srgb(0.88, 0.90, 0.93), 0.58),
    seat_tertiary: (Color::srgb(0.16, 0.18, 0.22), 0.64),
    banner: (LinearRgba::rgb(0.55, 0.55, 0.62), 0.42),
};

const COASTAL_PALETTE: GrandstandPaletteSpec = GrandstandPaletteSpec {
    concrete: (Color::srgb(0.76, 0.75, 0.72), 0.84, 0.22),
    steel: (Color::srgb(0.86, 0.87, 0.89), 0.25, 0.38),
    roof: (Color::srgb(0.84, 0.86, 0.89), 0.32, 0.34, 0.55),
    amber_bay: (
        Color::srgb(1.0, 0.80, 0.48),
        LinearRgba::rgb(0.35, 0.25, 0.12),
        0.22,
    ),
    vip_glow: (
        Color::srgb(0.86, 0.88, 0.90),
        LinearRgba::rgb(0.25, 0.22, 0.18),
        0.22,
    ),
    trim_accent: (Color::srgb(0.91, 0.42, 0.10), LinearRgba::BLACK, 0.18, 0.42),
    canopy_light: (
        Color::srgb(0.95, 0.94, 0.90),
        LinearRgba::rgb(0.30, 0.28, 0.22),
    ),
    seat_primary: (Color::srgb(0.91, 0.42, 0.10), 0.58),
    seat_secondary: (Color::srgb(0.90, 0.91, 0.93), 0.58),
    seat_tertiary: (Color::srgb(0.18, 0.27, 0.42), 0.62),
    banner: (LinearRgba::BLACK, 0.48),
};

fn add_glass_material(
    materials: &mut Assets<StandardMaterial>,
    base_color: Color,
    metallic: f32,
    perceptual_roughness: f32,
    reflectance: f32,
) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color,
        alpha_mode: AlphaMode::Blend,
        metallic,
        perceptual_roughness,
        reflectance,
        ..default()
    })
}

fn add_matte_material(
    materials: &mut Assets<StandardMaterial>,
    (base_color, perceptual_roughness): (Color, f32),
) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color,
        perceptual_roughness,
        ..default()
    })
}

fn add_glow_material(
    materials: &mut Assets<StandardMaterial>,
    (base_color, emissive, perceptual_roughness): (Color, LinearRgba, f32),
) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color,
        emissive,
        perceptual_roughness,
        ..default()
    })
}

impl GrandstandMaterials {
    /// Creates all shared PBR materials and registers the fascia banner texture.
    pub(super) fn create(
        materials: &mut Assets<StandardMaterial>,
        images: &mut Assets<Image>,
        banner_text: &str,
        palette: GrandstandPalette,
    ) -> Self {
        let banner_tex = images.add(generate_fascia_banner_texture_for_palette(
            banner_text,
            palette,
        ));
        let spec = palette.spec();
        Self {
            concrete: materials.add(StandardMaterial {
                base_color: spec.concrete.0,
                perceptual_roughness: spec.concrete.1,
                reflectance: spec.concrete.2,
                ..default()
            }),
            steel: materials.add(StandardMaterial {
                base_color: spec.steel.0,
                metallic: spec.steel.1,
                perceptual_roughness: spec.steel.2,
                ..default()
            }),
            roof: materials.add(StandardMaterial {
                base_color: spec.roof.0,
                metallic: spec.roof.1,
                perceptual_roughness: spec.roof.2,
                reflectance: spec.roof.3,
                ..default()
            }),
            glass_railing: add_glass_material(
                materials,
                Color::srgba(0.58, 0.76, 0.92, 0.35),
                0.15,
                0.12,
                0.8,
            ),
            roof_glass: add_glass_material(
                materials,
                Color::srgba(0.24, 0.34, 0.46, 0.48),
                0.25,
                0.14,
                0.85,
            ),
            amber_bay: add_glow_material(materials, spec.amber_bay),
            vip_glow: add_glow_material(materials, spec.vip_glow),
            trim_accent: materials.add(StandardMaterial {
                base_color: spec.trim_accent.0,
                emissive: spec.trim_accent.1,
                metallic: spec.trim_accent.2,
                perceptual_roughness: spec.trim_accent.3,
                ..default()
            }),
            canopy_light: materials.add(StandardMaterial {
                base_color: spec.canopy_light.0,
                emissive: spec.canopy_light.1,
                ..default()
            }),
            seat_primary: add_matte_material(materials, spec.seat_primary),
            seat_secondary: add_matte_material(materials, spec.seat_secondary),
            seat_tertiary: add_matte_material(materials, spec.seat_tertiary),
            banner: materials.add(StandardMaterial {
                base_color: Color::WHITE,
                base_color_texture: Some(banner_tex),
                emissive: spec.banner.0,
                emissive_texture: None,
                perceptual_roughness: spec.banner.1,
                ..default()
            }),
            screen: add_glow_material(
                materials,
                (
                    Color::srgb(0.18, 0.86, 1.0),
                    LinearRgba::rgb(1.4, 3.6, 4.8),
                    0.18,
                ),
            ),
            fans: create_fan_materials(materials, palette),
            head: add_matte_material(materials, (Color::srgb(0.82, 0.66, 0.55), 0.75)),
            flash: materials.add(StandardMaterial {
                base_color: Color::WHITE,
                emissive: LinearRgba::rgb(18.0, 18.0, 20.0),
                ..default()
            }),
        }
    }
}

fn create_fan_materials(
    materials: &mut Assets<StandardMaterial>,
    palette: GrandstandPalette,
) -> [Handle<StandardMaterial>; 4] {
    let specs = match palette {
        GrandstandPalette::Standard => [
            (Color::srgb(0.88, 0.14, 0.16), 0.72),
            (Color::srgb(0.14, 0.42, 0.88), 0.72),
            (Color::srgb(0.92, 0.93, 0.95), 0.72),
            (Color::srgb(0.94, 0.72, 0.14), 0.70),
        ],
        GrandstandPalette::Coastal => [
            (Color::srgb(0.95, 0.44, 0.08), 0.72),
            (Color::srgb(0.94, 0.94, 0.95), 0.72),
            (Color::srgb(0.12, 0.30, 0.68), 0.72),
            (Color::srgb(0.95, 0.74, 0.14), 0.70),
        ],
    };
    specs.map(|(base_color, perceptual_roughness)| {
        materials.add(StandardMaterial {
            base_color,
            perceptual_roughness,
            ..default()
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_selection_derives_from_grandstand_style() {
        assert_eq!(
            GrandstandPalette::from_style(GrandstandStyle::ZandvoortCoastal),
            GrandstandPalette::Coastal
        );
        assert_eq!(
            GrandstandPalette::from_style(GrandstandStyle::StuttgartArena),
            GrandstandPalette::Standard
        );
        assert_eq!(
            GrandstandPalette::from_style(GrandstandStyle::Standard),
            GrandstandPalette::Standard
        );
    }

    #[test]
    fn coastal_materials_are_brighter_with_non_emissive_orange_accent() {
        let mut mats = Assets::<StandardMaterial>::default();
        let mut imgs = Assets::<Image>::default();
        let std_mats = GrandstandMaterials::create(
            &mut mats,
            &mut imgs,
            "STUTTGART",
            GrandstandPalette::Standard,
        );
        let coastal_mats = GrandstandMaterials::create(
            &mut mats,
            &mut imgs,
            "ZANDVOORT",
            GrandstandPalette::Coastal,
        );

        let std_conc = mats.get(&std_mats.concrete).unwrap().base_color.to_srgba();
        let coast_conc = mats
            .get(&coastal_mats.concrete)
            .unwrap()
            .base_color
            .to_srgba();
        assert!(coast_conc.red > std_conc.red);

        let std_roof = mats.get(&std_mats.roof).unwrap().base_color.to_srgba();
        let coast_roof = mats.get(&coastal_mats.roof).unwrap().base_color.to_srgba();
        assert!(coast_roof.red > std_roof.red);

        let coast_accent = mats.get(&coastal_mats.trim_accent).unwrap();
        let accent_rgb = coast_accent.base_color.to_srgba();
        assert!(accent_rgb.red > accent_rgb.green && accent_rgb.green > accent_rgb.blue);
        assert_eq!(coast_accent.emissive, LinearRgba::BLACK);
    }
}
