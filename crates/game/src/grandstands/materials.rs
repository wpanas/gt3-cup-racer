//! Shared PBR material palette for grandstand concrete, steel, glass, and crowd.

use bevy::prelude::*;

use super::banner::generate_fascia_banner_texture;

/// Shared PBR material handles for grandstand architecture, seats, screens, crowds, and flashes.
pub(super) struct GrandstandMaterials {
    pub concrete: Handle<StandardMaterial>,
    pub dark_steel: Handle<StandardMaterial>,
    pub roof: Handle<StandardMaterial>,
    pub glass_railing: Handle<StandardMaterial>,
    pub roof_glass: Handle<StandardMaterial>,
    pub amber_bay: Handle<StandardMaterial>,
    pub vip_glow: Handle<StandardMaterial>,
    pub red_accent: Handle<StandardMaterial>,
    pub canopy_light: Handle<StandardMaterial>,
    pub seat_red: Handle<StandardMaterial>,
    pub seat_white: Handle<StandardMaterial>,
    pub seat_charcoal: Handle<StandardMaterial>,
    pub banner: Handle<StandardMaterial>,
    pub screen: Handle<StandardMaterial>,
    pub fans: [Handle<StandardMaterial>; 4],
    pub head: Handle<StandardMaterial>,
    pub flash: Handle<StandardMaterial>,
}

impl GrandstandMaterials {
    /// Creates all shared PBR materials and registers the fascia banner texture.
    pub(super) fn create(
        materials: &mut Assets<StandardMaterial>,
        images: &mut Assets<Image>,
        banner_text: &str,
    ) -> Self {
        let banner_tex = images.add(generate_fascia_banner_texture(banner_text));

        Self {
            concrete: materials.add(StandardMaterial {
                base_color: Color::srgb(0.42, 0.44, 0.49),
                perceptual_roughness: 0.84,
                reflectance: 0.25,
                ..default()
            }),
            dark_steel: materials.add(StandardMaterial {
                base_color: Color::srgb(0.14, 0.16, 0.20),
                metallic: 0.75,
                perceptual_roughness: 0.36,
                ..default()
            }),
            roof: materials.add(StandardMaterial {
                base_color: Color::srgb(0.10, 0.12, 0.16),
                metallic: 0.52,
                perceptual_roughness: 0.34,
                ..default()
            }),
            glass_railing: materials.add(StandardMaterial {
                base_color: Color::srgba(0.58, 0.76, 0.92, 0.35),
                alpha_mode: AlphaMode::Blend,
                metallic: 0.15,
                perceptual_roughness: 0.12,
                reflectance: 0.8,
                ..default()
            }),
            roof_glass: materials.add(StandardMaterial {
                base_color: Color::srgba(0.24, 0.34, 0.46, 0.48),
                alpha_mode: AlphaMode::Blend,
                metallic: 0.25,
                perceptual_roughness: 0.14,
                reflectance: 0.85,
                ..default()
            }),
            amber_bay: materials.add(StandardMaterial {
                base_color: Color::srgb(1.0, 0.80, 0.48),
                emissive: LinearRgba::rgb(4.4, 2.5, 0.85),
                perceptual_roughness: 0.22,
                ..default()
            }),
            vip_glow: materials.add(StandardMaterial {
                base_color: Color::srgb(1.0, 0.88, 0.68),
                emissive: LinearRgba::rgb(2.6, 1.85, 0.95),
                perceptual_roughness: 0.2,
                ..default()
            }),
            red_accent: materials.add(StandardMaterial {
                base_color: Color::srgb(0.92, 0.14, 0.16),
                emissive: LinearRgba::rgb(3.2, 0.3, 0.25),
                ..default()
            }),
            canopy_light: materials.add(StandardMaterial {
                base_color: Color::srgb(0.95, 0.97, 1.0),
                emissive: LinearRgba::rgb(4.8, 5.1, 5.8),
                ..default()
            }),
            seat_red: materials.add(StandardMaterial {
                base_color: Color::srgb(0.78, 0.13, 0.15),
                perceptual_roughness: 0.58,
                ..default()
            }),
            seat_white: materials.add(StandardMaterial {
                base_color: Color::srgb(0.88, 0.90, 0.93),
                perceptual_roughness: 0.58,
                ..default()
            }),
            seat_charcoal: materials.add(StandardMaterial {
                base_color: Color::srgb(0.16, 0.18, 0.22),
                perceptual_roughness: 0.64,
                ..default()
            }),
            banner: materials.add(StandardMaterial {
                base_color: Color::WHITE,
                base_color_texture: Some(banner_tex),
                emissive: LinearRgba::rgb(0.55, 0.55, 0.62),
                emissive_texture: None,
                perceptual_roughness: 0.42,
                ..default()
            }),
            screen: materials.add(StandardMaterial {
                base_color: Color::srgb(0.18, 0.86, 1.0),
                emissive: LinearRgba::rgb(1.4, 3.6, 4.8),
                perceptual_roughness: 0.18,
                ..default()
            }),
            fans: create_fan_materials(materials),
            head: materials.add(StandardMaterial {
                base_color: Color::srgb(0.82, 0.66, 0.55),
                perceptual_roughness: 0.75,
                ..default()
            }),
            flash: materials.add(StandardMaterial {
                base_color: Color::WHITE,
                emissive: LinearRgba::rgb(18.0, 18.0, 20.0),
                ..default()
            }),
        }
    }
}

fn create_fan_materials(materials: &mut Assets<StandardMaterial>) -> [Handle<StandardMaterial>; 4] {
    let specs = [
        (Color::srgb(0.88, 0.14, 0.16), 0.72),
        (Color::srgb(0.14, 0.42, 0.88), 0.72),
        (Color::srgb(0.92, 0.93, 0.95), 0.72),
        (Color::srgb(0.94, 0.72, 0.14), 0.70),
    ];
    specs.map(|(base_color, perceptual_roughness)| {
        materials.add(StandardMaterial {
            base_color,
            perceptual_roughness,
            ..default()
        })
    })
}
