//! Native file and browser `localStorage` persistence for best ghost lap recordings.

use sim::GhostRecording;

#[cfg(not(target_arch = "wasm32"))]
fn native_ghost_path() -> std::path::PathBuf {
    use std::path::PathBuf;

    // Keep repo-local ghost_best.json when running from a source checkout.
    if std::path::Path::new("assets/car_design.json").exists() {
        return PathBuf::from("ghost_best.json");
    }

    #[cfg(target_os = "macos")]
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("GT3 Cup Racer")
            .join("ghost_best.json");
    }

    #[cfg(target_os = "windows")]
    if let Some(appdata) = std::env::var_os("APPDATA") {
        return PathBuf::from(appdata)
            .join("GT3 Cup Racer")
            .join("ghost_best.json");
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
            return PathBuf::from(xdg)
                .join("gt3-cup-racer")
                .join("ghost_best.json");
        }
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("gt3-cup-racer")
                .join("ghost_best.json");
        }
    }

    PathBuf::from("ghost_best.json")
}

#[cfg(target_arch = "wasm32")]
const LEGACY_WEB_STORAGE_KEY: &str = "gt_cup_best_ghost_v1";
#[cfg(target_arch = "wasm32")]
const WEB_STORAGE_KEY: &str = "gt_cup_best_ghost_v2";

pub fn load_best_ghost() -> Option<GhostRecording> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let path = native_ghost_path();
        let data = std::fs::read_to_string(&path).ok()?;
        let Ok(ghost) = GhostRecording::from_json(&data) else {
            let _ = std::fs::remove_file(&path);
            return None;
        };
        if !ghost.is_current_rules() {
            let _ = std::fs::remove_file(&path);
            return None;
        }
        Some(ghost)
    }

    #[cfg(target_arch = "wasm32")]
    {
        let window = web_sys::window()?;
        let storage = window.local_storage().ok()??;
        let _ = storage.remove_item(LEGACY_WEB_STORAGE_KEY);
        let data = storage.get_item(WEB_STORAGE_KEY).ok()??;
        let Ok(ghost) = GhostRecording::from_json(&data) else {
            let _ = storage.remove_item(WEB_STORAGE_KEY);
            return None;
        };
        if !ghost.is_current_rules() {
            let _ = storage.remove_item(WEB_STORAGE_KEY);
            return None;
        }
        Some(ghost)
    }
}

pub fn save_best_ghost(ghost: &GhostRecording) {
    let Ok(json) = ghost.to_json() else {
        return;
    };

    #[cfg(not(target_arch = "wasm32"))]
    {
        let path = native_ghost_path();
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, json);
    }

    #[cfg(target_arch = "wasm32")]
    {
        if let Some(window) = web_sys::window()
            && let Ok(Some(storage)) = window.local_storage()
        {
            let _ = storage.set_item(WEB_STORAGE_KEY, &json);
        }
    }
}
