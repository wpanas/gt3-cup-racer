//! Procedural GT3 Cup car design, geometry, and runtime sync module.

pub mod assets;
pub mod design;
mod geo;
mod runtime;

pub use assets::{
    CarAssetPlugin, CarGlbAsset, CarModelAssets, LoadedCarAssets, configured_asset_plugin,
    resolve_assets_dir,
};
pub use design::CarModelId;
pub use runtime::*;
