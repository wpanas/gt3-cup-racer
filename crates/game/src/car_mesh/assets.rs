//! Asynchronous `AssetServer` loader and resource registry for car GLB/PBR assets.

use std::collections::HashMap;
use std::fmt;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;

use bevy::asset::{AssetLoader, AssetMetaCheck, LoadContext, LoadState, io::Reader};
use bevy::image::ImageLoaderSettings;
use bevy::prelude::*;

use super::design::CarModelId;
use super::geo::glb_loader::{load_glb_anchors, load_glb_meshes};

/// Parsed car GLB asset mapping glTF mesh names to labeled `Mesh` handles.
#[derive(Asset, TypePath)]
pub struct CarGlbAsset {
    pub meshes: HashMap<String, Handle<Mesh>>,
    pub anchors: HashMap<String, Vec3>,
}

impl CarGlbAsset {
    /// Parses `bytes` as a GLB 2.0 archive and registers each named mesh via `add_mesh`.
    pub fn from_glb_bytes_with<F>(bytes: &[u8], mut add_mesh: F) -> Result<Self, String>
    where
        F: FnMut(String, Mesh) -> Handle<Mesh>,
    {
        let raw_meshes = load_glb_meshes(bytes)?;
        let anchors = load_glb_anchors(bytes)?;
        let mut meshes = HashMap::with_capacity(raw_meshes.len());
        for (name, mesh) in raw_meshes {
            let handle = add_mesh(name.clone(), mesh);
            meshes.insert(name, handle);
        }
        Ok(Self { meshes, anchors })
    }
}

/// Error returned when loading or parsing a `.glb` car asset fails.
#[derive(Debug)]
pub struct CarGlbLoadError(pub String);

impl fmt::Display for CarGlbLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for CarGlbLoadError {}

/// Bevy `AssetLoader` for car `.glb` geometry archives.
#[derive(Default, TypePath)]
pub struct CarGlbAssetLoader;

impl AssetLoader for CarGlbAssetLoader {
    type Asset = CarGlbAsset;
    type Settings = ();
    type Error = CarGlbLoadError;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        _settings: &Self::Settings,
        load_context: &mut LoadContext<'_>,
    ) -> Result<Self::Asset, Self::Error> {
        let mut bytes = Vec::new();
        reader
            .read_to_end(&mut bytes)
            .await
            .map_err(|e| CarGlbLoadError(format!("Failed to read GLB asset: {e}")))?;
        CarGlbAsset::from_glb_bytes_with(&bytes, |name, mesh| {
            load_context.add_labeled_asset(name, mesh)
        })
        .map_err(CarGlbLoadError)
    }

    fn extensions(&self) -> &[&str] {
        &["glb"]
    }
}

/// Borrowed view of ready-to-spawn car GLB meshes and PBR textures.
pub struct LoadedCarAssets<'a> {
    pub glb: &'a CarGlbAsset,
    pub albedo: Handle<Image>,
    pub mr: Handle<Image>,
}

/// Tracks the currently requested/loaded car model's `AssetServer` handles.
#[derive(Resource, Default)]
pub struct CarModelAssets {
    model: Option<CarModelId>,
    glb: Option<Handle<CarGlbAsset>>,
    albedo: Option<Handle<Image>>,
    mr: Option<Handle<Image>>,
}

impl CarModelAssets {
    /// Queues asynchronous loading of `model`'s GLB and PBR textures via `asset_server`.
    /// Idempotent when `model` is already queued.
    pub fn start_loading(&mut self, model: CarModelId, asset_server: &AssetServer) {
        if self.model == Some(model)
            && self.glb.is_some()
            && self.albedo.is_some()
            && self.mr.is_some()
        {
            return;
        }
        let paths = model.asset_paths();
        self.model = Some(model);
        self.glb = Some(asset_server.load::<CarGlbAsset>(paths.glb));
        self.albedo = Some(asset_server.load::<Image>(paths.albedo));
        self.mr = Some(
            asset_server
                .load_builder()
                .with_settings::<ImageLoaderSettings>(|s| s.is_srgb = false)
                .load::<Image>(paths.mr),
        );
    }

    /// Returns `Some(LoadedCarAssets)` once `model`'s GLB and both PBR textures are loaded.
    pub fn try_get<'a>(
        &self,
        model: CarModelId,
        glbs: &'a Assets<CarGlbAsset>,
        images: &Assets<Image>,
    ) -> Option<LoadedCarAssets<'a>> {
        if self.model != Some(model) {
            return None;
        }
        let glb_handle = self.glb.as_ref()?;
        let albedo = self.albedo.as_ref()?;
        let mr = self.mr.as_ref()?;
        let glb = glbs.get(glb_handle)?;
        if !images.contains(albedo) || !images.contains(mr) {
            return None;
        }
        Some(LoadedCarAssets {
            glb,
            albedo: albedo.clone(),
            mr: mr.clone(),
        })
    }

    /// Returns an error message if any queued handle for the active car model failed to load.
    pub fn failed_error(&self, asset_server: &AssetServer) -> Option<String> {
        if let Some(ref glb) = self.glb
            && let Some(LoadState::Failed(err)) = asset_server.get_load_state(glb.id())
        {
            return Some(format!("GLB load failed: {err}"));
        }
        if let Some(ref albedo) = self.albedo
            && let Some(LoadState::Failed(err)) = asset_server.get_load_state(albedo.id())
        {
            return Some(format!("Albedo load failed: {err}"));
        }
        if let Some(ref mr) = self.mr
            && let Some(LoadState::Failed(err)) = asset_server.get_load_state(mr.id())
        {
            return Some(format!("Metallic-roughness load failed: {err}"));
        }
        None
    }

    /// Synchronously loads `model`'s GLB and PBR textures from disk into `Assets` if not ready.
    /// Used by native headless tools (`perf-bench`, `record-proof`, `car-studio`) and unit tests.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn ensure_loaded_sync(
        &mut self,
        model: CarModelId,
        meshes: &mut Assets<Mesh>,
        glbs: &mut Assets<CarGlbAsset>,
        images: &mut Assets<Image>,
    ) -> Result<(), String> {
        if self.try_get(model, glbs, images).is_some() {
            return Ok(());
        }
        let assets_root = resolve_assets_dir();
        let paths = model.asset_paths();
        let glb_path = Path::new(&assets_root).join(paths.glb);
        let albedo_path = Path::new(&assets_root).join(paths.albedo);
        let mr_path = Path::new(&assets_root).join(paths.mr);

        let glb_bytes = std::fs::read(&glb_path)
            .map_err(|e| format!("Failed to read {}: {e}", glb_path.display()))?;
        let glb_asset = CarGlbAsset::from_glb_bytes_with(&glb_bytes, |_, mesh| meshes.add(mesh))?;
        let glb_handle = glbs.add(glb_asset);

        let albedo_img = load_jpg_from_disk(&albedo_path, true)?;
        let mr_img = load_jpg_from_disk(&mr_path, false)?;

        self.model = Some(model);
        self.glb = Some(glb_handle);
        self.albedo = Some(images.add(albedo_img));
        self.mr = Some(images.add(mr_img));
        Ok(())
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn load_jpg_from_disk(path: &Path, is_srgb: bool) -> Result<Image, String> {
    use bevy::asset::RenderAssetUsages;
    use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};

    let bytes =
        std::fs::read(path).map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
    Image::from_buffer(
        &bytes,
        ImageType::Extension("jpg"),
        CompressedImageFormats::NONE,
        is_srgb,
        ImageSampler::default(),
        RenderAssetUsages::RENDER_WORLD,
    )
    .map_err(|e| format!("Failed to decode {}: {e}", path.display()))
}

/// Resolves the `assets` root directory across native (`cargo run`, tests, binaries) and `wasm32`.
#[must_use]
pub fn resolve_assets_dir() -> String {
    #[cfg(target_arch = "wasm32")]
    {
        "assets".to_string()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let cwd_assets = Path::new("assets");
        if cwd_assets.join("models").is_dir() {
            return std::fs::canonicalize(cwd_assets)
                .unwrap_or_else(|_| cwd_assets.to_path_buf())
                .to_string_lossy()
                .into_owned();
        }
        let manifest_assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        if manifest_assets.join("models").is_dir() {
            return std::fs::canonicalize(&manifest_assets)
                .unwrap_or(manifest_assets)
                .to_string_lossy()
                .into_owned();
        }
        "assets".to_string()
    }
}

/// Returns an `AssetPlugin` configured with `resolve_assets_dir()` and `AssetMetaCheck::Never`.
#[must_use]
pub fn configured_asset_plugin() -> AssetPlugin {
    AssetPlugin {
        file_path: resolve_assets_dir(),
        meta_check: AssetMetaCheck::Never,
        ..default()
    }
}

/// Registers `CarGlbAsset`, `CarGlbAssetLoader`, and `CarModelAssets`.
pub struct CarAssetPlugin;

impl Plugin for CarAssetPlugin {
    fn build(&self, app: &mut App) {
        app.init_asset::<CarGlbAsset>()
            .register_asset_loader(CarGlbAssetLoader)
            .init_resource::<CarModelAssets>();
    }
}

#[cfg(test)]
mod tests {
    use super::super::geo::glb_loader::tests::pack_glb;
    use super::*;

    #[test]
    fn resolve_assets_dir_finds_models_directory() {
        let dir = resolve_assets_dir();
        assert!(
            Path::new(&dir).join("models").is_dir(),
            "expected models dir in '{dir}'"
        );
        let plugin = configured_asset_plugin();
        assert_eq!(plugin.file_path, dir);
        assert!(matches!(plugin.meta_check, AssetMetaCheck::Never));
    }

    #[test]
    fn car_glb_asset_builds_from_bytes_and_loader_extensions() {
        let glb = pack_glb(
            r#"{
              "bufferViews": [{"byteOffset": 0, "byteLength": 36}],
              "accessors": [{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"}],
              "meshes": [{"name": "body_shell", "primitives": [{"attributes": {"POSITION": 0}}]}]
            }"#,
            &[0u8; 36],
        );
        let mut meshes = Assets::<Mesh>::default();
        let asset = CarGlbAsset::from_glb_bytes_with(&glb, |_, m| meshes.add(m))
            .expect("synthetic GLB should parse");
        assert!(asset.meshes.contains_key("body_shell"));
        assert_eq!(CarGlbAssetLoader.extensions(), &["glb"]);
        assert_eq!(CarGlbLoadError("bad".to_string()).to_string(), "bad");
    }

    #[test]
    fn ensure_loaded_sync_populates_car_model_assets() {
        let mut meshes = Assets::<Mesh>::default();
        let mut glbs = Assets::<CarGlbAsset>::default();
        let mut images = Assets::<Image>::default();
        let mut assets = CarModelAssets::default();

        assert!(
            assets
                .try_get(CarModelId::ElenaGt3Cup, &glbs, &images)
                .is_none()
        );
        assets
            .ensure_loaded_sync(CarModelId::ElenaGt3Cup, &mut meshes, &mut glbs, &mut images)
            .expect("sync load should succeed");
        // Calling ensure_loaded_sync again is a no-op when already loaded.
        assets
            .ensure_loaded_sync(CarModelId::ElenaGt3Cup, &mut meshes, &mut glbs, &mut images)
            .expect("idempotent sync load should succeed");
        let loaded = assets
            .try_get(CarModelId::ElenaGt3Cup, &glbs, &images)
            .expect("assets should be ready");
        assert!(loaded.glb.meshes.contains_key("body_shell"));
        assert!(images.get(&loaded.albedo).is_some());
        assert!(images.get(&loaded.mr).is_some());

        // Missing images returns None from try_get.
        let empty_images = Assets::<Image>::default();
        assert!(
            assets
                .try_get(CarModelId::ElenaGt3Cup, &glbs, &empty_images)
                .is_none()
        );
        // Missing disk image returns descriptive error.
        assert!(load_jpg_from_disk(Path::new("nonexistent.jpg"), true).is_err());
    }

    #[test]
    fn failed_error_reports_missing_asset_loads() {
        use bevy::image::{CompressedImageFormats, ImageLoader};

        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            configured_asset_plugin(),
            ImagePlugin::default(),
            CarAssetPlugin,
        ))
        .register_asset_loader(ImageLoader::new(CompressedImageFormats::NONE))
        .init_asset::<Mesh>();

        let server = app.world().resource::<AssetServer>().clone();
        let mut assets = CarModelAssets {
            model: Some(CarModelId::ElenaGt3Cup),
            glb: Some(server.load::<CarGlbAsset>("models/does_not_exist.glb")),
            albedo: None,
            mr: None,
        };
        for _ in 0..100 {
            app.update();
            if let Some(err) = assets.failed_error(&server) {
                assert!(err.contains("GLB load failed"), "unexpected: {err}");
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }

        assets.glb = None;
        assets.albedo = Some(server.load::<Image>("models/does_not_exist_albedo.jpg"));
        for _ in 0..100 {
            app.update();
            if let Some(err) = assets.failed_error(&server) {
                assert!(err.contains("Albedo load failed"), "unexpected: {err}");
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }

        assets.albedo = None;
        assets.mr = Some(server.load::<Image>("models/does_not_exist_mr.jpg"));
        for _ in 0..100 {
            app.update();
            if let Some(err) = assets.failed_error(&server) {
                assert!(
                    err.contains("Metallic-roughness load failed"),
                    "unexpected: {err}"
                );
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("expected AssetServer failure for missing mr texture");
    }

    #[test]
    fn async_asset_server_loads_car_glb_and_pbr_textures() {
        use bevy::image::{CompressedImageFormats, ImageLoader};

        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            configured_asset_plugin(),
            ImagePlugin::default(),
            CarAssetPlugin,
        ))
        .register_asset_loader(ImageLoader::new(CompressedImageFormats::NONE))
        .init_asset::<Mesh>();

        {
            let server = app.world().resource::<AssetServer>().clone();
            let mut model_assets = app.world_mut().resource_mut::<CarModelAssets>();
            model_assets.start_loading(CarModelId::ElenaGt3Cup, &server);
            // Calling start_loading twice is idempotent.
            model_assets.start_loading(CarModelId::ElenaGt3Cup, &server);
        }

        for _ in 0..1000 {
            app.update();
            let server = app.world().resource::<AssetServer>();
            let model_assets = app.world().resource::<CarModelAssets>();
            if let Some(err) = model_assets.failed_error(server) {
                panic!("async car asset load failed: {err}");
            }
            let glbs = app.world().resource::<Assets<CarGlbAsset>>();
            let images = app.world().resource::<Assets<Image>>();
            if let Some(loaded) = model_assets.try_get(CarModelId::ElenaGt3Cup, glbs, images) {
                assert!(loaded.glb.meshes.contains_key("body_shell"));
                assert!(loaded.glb.meshes.contains_key("brake_lights"));
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("timed out waiting for async AssetServer car load");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn index_html_copies_all_car_model_assets() {
        let index_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../index.html");
        let html = std::fs::read_to_string(&index_path)
            .unwrap_or_else(|e| panic!("failed to read {}: {e}", index_path.display()));
        for &model in &CarModelId::ALL {
            let paths = model.asset_paths();
            for asset_rel in [paths.glb, paths.albedo, paths.mr] {
                let needle = format!("href=\"assets/{asset_rel}\"");
                assert!(
                    html.contains(&needle),
                    "index.html is missing trunk copy-file entry for {needle}"
                );
            }
        }
    }
}
