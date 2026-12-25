//! Procedural PBR track surface textures, particle sprites, and HDR night-stadium IBL cubemaps.

mod env_map;
pub(crate) mod noise;
mod sprites;
mod surfaces;

use bevy::prelude::*;

pub use env_map::{create_atmosphere_env_map, create_night_stadium_env_map, f32_to_f16};
pub use sprites::{
    generate_light_pool_texture, generate_soft_puff_texture, generate_wet_mist_texture,
};
pub use surfaces::{
    generate_catch_fence_mesh_texture, generate_coastal_dune_sand_maps, generate_dry_asphalt_maps,
    generate_forest_floor_grass_maps, generate_mowed_grass_maps, generate_raked_gravel_maps,
    generate_weathered_curb_map, generate_wet_asphalt_maps,
};

/// Procedural PBR terrain surface variant used for terrain and track shoulders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerrainSurfaceKind {
    MowedStadium,
    ForestFloor,
    CoastalSandDunes,
}

/// Bundle of procedural PBR surface textures generated once at scene startup.
pub struct TrackPbrTextures {
    pub asphalt_albedo: Handle<Image>,
    pub asphalt_metallic_roughness: Handle<Image>,
    pub asphalt_normal: Handle<Image>,
    pub grass_albedo: Handle<Image>,
    pub grass_normal: Handle<Image>,
    pub gravel_albedo: Handle<Image>,
    pub gravel_normal: Handle<Image>,
    pub curb_albedo: Handle<Image>,
}

/// Generates all procedural tileable track surface textures and adds them to `images`.
pub fn create_track_pbr_textures(images: &mut Assets<Image>) -> TrackPbrTextures {
    create_track_pbr_textures_for_atmosphere(
        images,
        crate::atmosphere::AsphaltTextureKind::WetPuddles,
    )
}

/// Generates procedural tileable track surface textures for the requested asphalt texture kind.
pub fn create_track_pbr_textures_for_atmosphere(
    images: &mut Assets<Image>,
    asphalt_kind: crate::atmosphere::AsphaltTextureKind,
) -> TrackPbrTextures {
    create_track_pbr_textures_for_scene(images, asphalt_kind, TerrainSurfaceKind::MowedStadium)
}

/// Generates procedural tileable track surface textures for the requested asphalt and terrain surface kinds.
pub fn create_track_pbr_textures_for_scene(
    images: &mut Assets<Image>,
    asphalt_kind: crate::atmosphere::AsphaltTextureKind,
    surface_kind: TerrainSurfaceKind,
) -> TrackPbrTextures {
    let (asphalt_albedo, asphalt_mr, asphalt_norm) = match asphalt_kind {
        crate::atmosphere::AsphaltTextureKind::WetPuddles => generate_wet_asphalt_maps(256),
        crate::atmosphere::AsphaltTextureKind::DryTarmac => generate_dry_asphalt_maps(256),
    };
    let (grass_albedo, grass_norm) = match surface_kind {
        TerrainSurfaceKind::MowedStadium => generate_mowed_grass_maps(256),
        TerrainSurfaceKind::ForestFloor => generate_forest_floor_grass_maps(256),
        TerrainSurfaceKind::CoastalSandDunes => generate_coastal_dune_sand_maps(256),
    };
    let (gravel_albedo, gravel_norm) = generate_raked_gravel_maps(256);
    let curb_albedo = generate_weathered_curb_map(128);

    TrackPbrTextures {
        asphalt_albedo: images.add(asphalt_albedo),
        asphalt_metallic_roughness: images.add(asphalt_mr),
        asphalt_normal: images.add(asphalt_norm),
        grass_albedo: images.add(grass_albedo),
        grass_normal: images.add(grass_norm),
        gravel_albedo: images.add(gravel_albedo),
        gravel_normal: images.add(gravel_norm),
        curb_albedo: images.add(curb_albedo),
    }
}
