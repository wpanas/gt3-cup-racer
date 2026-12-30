//! Native file and browser `localStorage` persistence for best ghost laps and last track.

use crate::car_mesh::CarModelId;
use sim::{GhostRecording, TrackId};

#[cfg(any(target_arch = "wasm32", test))]
const LEGACY_WEB_STORAGE_KEY_V1: &str = "gt_cup_best_ghost_v1";
#[cfg(any(target_arch = "wasm32", test))]
const LEGACY_WEB_STORAGE_KEY_V2: &str = "gt_cup_best_ghost_v2";
#[cfg(any(target_arch = "wasm32", test))]
const WEB_LAST_TRACK_KEY: &str = "gt_cup_last_track_v1";
#[cfg(any(target_arch = "wasm32", test))]
const WEB_LAST_CAR_KEY: &str = "gt_cup_last_car_v1";

#[cfg(any(not(target_arch = "wasm32"), test))]
fn ghost_filename(track_id: &str, car_id: CarModelId) -> String {
    format!("ghost_best_{track_id}_{}.json", car_id.id_str())
}

#[cfg(any(not(target_arch = "wasm32"), test))]
fn legacy_ghost_filenames_for(track_id: &str, car_id: CarModelId) -> Vec<String> {
    if car_id != CarModelId::ElenaGt3Cup {
        return Vec::new();
    }
    let mut files = vec![format!("ghost_best_{track_id}.json")];
    if track_id == TrackId::StuttgartCupRing.id() {
        files.push("ghost_best.json".to_string());
    }
    files
}

#[cfg(any(target_arch = "wasm32", test))]
fn web_ghost_key(track_id: &str, car_id: CarModelId) -> String {
    format!("gt_cup_best_ghost_v3_{track_id}_{}", car_id.id_str())
}

#[cfg(any(target_arch = "wasm32", test))]
fn legacy_web_ghost_keys_for(track_id: &str, car_id: CarModelId) -> Vec<String> {
    if car_id != CarModelId::ElenaGt3Cup {
        return Vec::new();
    }
    let mut keys = vec![format!("gt_cup_best_ghost_v2_{track_id}")];
    if track_id == TrackId::StuttgartCupRing.id() {
        keys.push(LEGACY_WEB_STORAGE_KEY_V2.to_string());
    }
    keys
}

fn parse_last_track(raw: &str) -> TrackId {
    TrackId::parse(raw.trim()).unwrap_or(TrackId::StuttgartCupRing)
}

fn parse_last_car(raw: &str) -> CarModelId {
    CarModelId::parse(raw.trim()).unwrap_or(CarModelId::ElenaGt3Cup)
}

#[cfg(not(target_arch = "wasm32"))]
fn native_data_dir() -> std::path::PathBuf {
    use std::path::PathBuf;

    // Keep repo-local persistence files when running from a source checkout.
    if std::path::Path::new("assets/car_design.json").exists() {
        return PathBuf::new();
    }

    #[cfg(target_os = "macos")]
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("GT3 Cup Racer");
    }

    #[cfg(target_os = "windows")]
    if let Some(appdata) = std::env::var_os("APPDATA") {
        return PathBuf::from(appdata).join("GT3 Cup Racer");
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
            return PathBuf::from(xdg).join("gt3-cup-racer");
        }
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("gt3-cup-racer");
        }
    }

    PathBuf::new()
}

#[cfg(not(target_arch = "wasm32"))]
fn native_storage_path(filename: &str) -> std::path::PathBuf {
    native_data_dir().join(filename)
}

#[cfg(not(target_arch = "wasm32"))]
fn load_ghost_file(path: &std::path::Path) -> Option<GhostRecording> {
    let data = std::fs::read_to_string(path).ok()?;
    let Ok(ghost) = GhostRecording::from_json(&data) else {
        let _ = std::fs::remove_file(path);
        return None;
    };
    if !ghost.is_current_rules() {
        let _ = std::fs::remove_file(path);
        return None;
    }
    Some(ghost)
}

#[cfg(not(target_arch = "wasm32"))]
fn load_ghost_from_paths(
    primary: &std::path::Path,
    fallbacks: &[std::path::PathBuf],
) -> Option<GhostRecording> {
    if primary.exists() {
        return load_ghost_file(primary);
    }
    for path in fallbacks {
        if let Some(ghost) = load_ghost_file(path) {
            return Some(ghost);
        }
    }
    None
}

#[cfg(target_arch = "wasm32")]
fn load_ghost_from_web_key(storage: &web_sys::Storage, key: &str) -> Option<GhostRecording> {
    let data = storage.get_item(key).ok()??;
    let Ok(ghost) = GhostRecording::from_json(&data) else {
        let _ = storage.remove_item(key);
        return None;
    };
    if !ghost.is_current_rules() {
        let _ = storage.remove_item(key);
        return None;
    }
    Some(ghost)
}

/// Loads the best ghost recording for `(track_id, car_id)`, falling back to legacy storage for `ElenaGt3Cup`.
pub fn load_best_ghost(track_id: &str, car_id: CarModelId) -> Option<GhostRecording> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let primary = native_storage_path(&ghost_filename(track_id, car_id));
        let fallbacks: Vec<std::path::PathBuf> = legacy_ghost_filenames_for(track_id, car_id)
            .into_iter()
            .map(|name| native_storage_path(&name))
            .collect();
        load_ghost_from_paths(&primary, &fallbacks)
    }

    #[cfg(target_arch = "wasm32")]
    {
        let window = web_sys::window()?;
        let storage = window.local_storage().ok()??;
        let _ = storage.remove_item(LEGACY_WEB_STORAGE_KEY_V1);
        let primary_key = web_ghost_key(track_id, car_id);
        if let Some(ghost) = load_ghost_from_web_key(&storage, &primary_key) {
            return Some(ghost);
        }
        for legacy_key in legacy_web_ghost_keys_for(track_id, car_id) {
            if let Some(ghost) = load_ghost_from_web_key(&storage, &legacy_key) {
                return Some(ghost);
            }
        }
        None
    }
}

/// Persists the best ghost recording under its circuit- and car-specific key/file.
pub fn save_best_ghost(ghost: &GhostRecording, car_id: CarModelId) {
    let Ok(json) = ghost.to_json() else {
        return;
    };

    #[cfg(not(target_arch = "wasm32"))]
    {
        let path = native_storage_path(&ghost_filename(&ghost.track_id, car_id));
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
            let _ = storage.set_item(&web_ghost_key(&ghost.track_id, car_id), &json);
        }
    }
}

/// Loads the last selected circuit, defaulting to [`TrackId::StuttgartCupRing`].
pub fn load_last_track() -> TrackId {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let path = native_storage_path("last_track.txt");
        let Ok(raw) = std::fs::read_to_string(path) else {
            return TrackId::StuttgartCupRing;
        };
        parse_last_track(&raw)
    }

    #[cfg(target_arch = "wasm32")]
    {
        let Some(window) = web_sys::window() else {
            return TrackId::StuttgartCupRing;
        };
        let Ok(Some(storage)) = window.local_storage() else {
            return TrackId::StuttgartCupRing;
        };
        let Ok(Some(raw)) = storage.get_item(WEB_LAST_TRACK_KEY) else {
            return TrackId::StuttgartCupRing;
        };
        parse_last_track(&raw)
    }
}

/// Persists the last selected circuit identifier.
pub fn save_last_track(track_id: TrackId) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let path = native_storage_path("last_track.txt");
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, track_id.id());
    }

    #[cfg(target_arch = "wasm32")]
    {
        if let Some(window) = web_sys::window()
            && let Ok(Some(storage)) = window.local_storage()
        {
            let _ = storage.set_item(WEB_LAST_TRACK_KEY, track_id.id());
        }
    }
}

/// Loads the last selected car model from `path`, defaulting to [`CarModelId::ElenaGt3Cup`].
#[cfg(not(target_arch = "wasm32"))]
fn load_last_car_from_path(path: &std::path::Path) -> CarModelId {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return CarModelId::ElenaGt3Cup;
    };
    parse_last_car(&raw)
}

/// Persists the last selected car model identifier to `path`.
#[cfg(not(target_arch = "wasm32"))]
fn save_last_car_to_path(path: &std::path::Path, car_id: CarModelId) {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, car_id.id_str());
}

/// Loads the last selected car model, defaulting to [`CarModelId::ElenaGt3Cup`].
pub fn load_last_car() -> CarModelId {
    #[cfg(not(target_arch = "wasm32"))]
    {
        load_last_car_from_path(&native_storage_path("last_car.txt"))
    }

    #[cfg(target_arch = "wasm32")]
    {
        let Some(window) = web_sys::window() else {
            return CarModelId::ElenaGt3Cup;
        };
        let Ok(Some(storage)) = window.local_storage() else {
            return CarModelId::ElenaGt3Cup;
        };
        let Ok(Some(raw)) = storage.get_item(WEB_LAST_CAR_KEY) else {
            return CarModelId::ElenaGt3Cup;
        };
        parse_last_car(&raw)
    }
}

/// Persists the last selected car model identifier.
pub fn save_last_car(car_id: CarModelId) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        save_last_car_to_path(&native_storage_path("last_car.txt"), car_id);
    }

    #[cfg(target_arch = "wasm32")]
    {
        if let Some(window) = web_sys::window()
            && let Ok(Some(storage)) = window.local_storage()
        {
            let _ = storage.set_item(WEB_LAST_CAR_KEY, car_id.id_str());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::{GhostSample, ghost::GHOST_RULES_VERSION};

    fn sample_ghost(track_id: &str, lap_time: f32) -> GhostRecording {
        GhostRecording {
            rules_version: GHOST_RULES_VERSION,
            track_id: track_id.to_string(),
            lap_time,
            samples: vec![GhostSample {
                t: 0.0,
                s: 0.0,
                x: 0.0,
                y: 0.0,
                z: 0.0,
                heading: 0.0,
                pitch: 0.0,
                roll: 0.0,
                road_pitch: 0.0,
                road_roll: 0.0,
                steer: 0.0,
                braking: false,
            }],
        }
    }

    #[test]
    fn filename_and_web_key_resolution_match_spec() {
        assert_eq!(
            ghost_filename("stuttgart_cup_ring", CarModelId::ElenaGt3Cup),
            "ghost_best_stuttgart_cup_ring_elena_gt3_cup.json"
        );
        assert_eq!(
            ghost_filename("zandvoort", CarModelId::BrennerGt3Cup),
            "ghost_best_zandvoort_brenner_gt3_cup.json"
        );
        assert_eq!(
            legacy_ghost_filenames_for("stuttgart_cup_ring", CarModelId::ElenaGt3Cup),
            vec!["ghost_best_stuttgart_cup_ring.json", "ghost_best.json"]
        );
        assert_eq!(
            legacy_ghost_filenames_for("zandvoort", CarModelId::ElenaGt3Cup),
            vec!["ghost_best_zandvoort.json"]
        );
        assert_eq!(
            legacy_ghost_filenames_for("stuttgart_cup_ring", CarModelId::BrennerGt3Cup),
            Vec::<String>::new()
        );

        assert_eq!(
            web_ghost_key("stuttgart_cup_ring", CarModelId::ElenaGt3Cup),
            "gt_cup_best_ghost_v3_stuttgart_cup_ring_elena_gt3_cup"
        );
        assert_eq!(
            web_ghost_key("zandvoort", CarModelId::BrennerGt3Cup),
            "gt_cup_best_ghost_v3_zandvoort_brenner_gt3_cup"
        );
        assert_eq!(
            legacy_web_ghost_keys_for("stuttgart_cup_ring", CarModelId::ElenaGt3Cup),
            vec![
                "gt_cup_best_ghost_v2_stuttgart_cup_ring",
                LEGACY_WEB_STORAGE_KEY_V2
            ]
        );
        assert_eq!(
            legacy_web_ghost_keys_for("zandvoort", CarModelId::ElenaGt3Cup),
            vec!["gt_cup_best_ghost_v2_zandvoort"]
        );
        assert_eq!(
            legacy_web_ghost_keys_for("stuttgart_cup_ring", CarModelId::BrennerGt3Cup),
            Vec::<String>::new()
        );
        assert_eq!(LEGACY_WEB_STORAGE_KEY_V1, "gt_cup_best_ghost_v1");
        assert_eq!(WEB_LAST_TRACK_KEY, "gt_cup_last_track_v1");
        assert_eq!(WEB_LAST_CAR_KEY, "gt_cup_last_car_v1");
    }

    #[test]
    fn parse_last_track_and_car_handle_valid_and_invalid_inputs() {
        assert_eq!(
            parse_last_track("stuttgart_cup_ring\n"),
            TrackId::StuttgartCupRing
        );
        assert_eq!(parse_last_track("zandvoort "), TrackId::Zandvoort);
        assert_eq!(parse_last_track("unknown_track"), TrackId::StuttgartCupRing);
        assert_eq!(parse_last_track(""), TrackId::StuttgartCupRing);

        assert_eq!(parse_last_car("elena_gt3_cup\n"), CarModelId::ElenaGt3Cup);
        assert_eq!(
            parse_last_car("brenner_gt3_cup "),
            CarModelId::BrennerGt3Cup
        );
        assert_eq!(parse_last_car("unknown_car"), CarModelId::ElenaGt3Cup);
        assert_eq!(parse_last_car(""), CarModelId::ElenaGt3Cup);
    }

    #[test]
    fn load_ghost_from_paths_prefers_primary_and_falls_back_to_legacy() {
        let dir = std::env::temp_dir().join(format!("gt3_persistence_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).ok();

        let primary = dir.join("ghost_best_stuttgart_cup_ring_elena_gt3_cup.json");
        let legacy_track = dir.join("ghost_best_stuttgart_cup_ring.json");
        let legacy_root = dir.join("ghost_best.json");

        let legacy_ghost = sample_ghost("stuttgart_cup_ring", 48.5);
        if let Ok(json) = legacy_ghost.to_json() {
            let _ = std::fs::write(&legacy_root, json);
        }
        let loaded = load_ghost_from_paths(&primary, &[legacy_track.clone(), legacy_root.clone()]);
        assert_eq!(loaded.as_ref().map(|g| g.lap_time), Some(48.5));

        let brenner_primary = dir.join("ghost_best_stuttgart_cup_ring_brenner_gt3_cup.json");
        assert!(load_ghost_from_paths(&brenner_primary, &[]).is_none());

        let track_ghost = sample_ghost("stuttgart_cup_ring", 47.4);
        if let Ok(json) = track_ghost.to_json() {
            let _ = std::fs::write(&legacy_track, json);
        }
        let loaded_track =
            load_ghost_from_paths(&primary, &[legacy_track.clone(), legacy_root.clone()]);
        assert_eq!(loaded_track.as_ref().map(|g| g.lap_time), Some(47.4));

        let primary_ghost = sample_ghost("stuttgart_cup_ring", 46.2);
        if let Ok(json) = primary_ghost.to_json() {
            let _ = std::fs::write(&primary, json);
        }
        let loaded_primary = load_ghost_from_paths(&primary, &[legacy_track, legacy_root]);
        assert_eq!(loaded_primary.as_ref().map(|g| g.lap_time), Some(46.2));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn last_car_file_roundtrip_and_fallback() {
        let dir = std::env::temp_dir().join(format!("gt3_last_car_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("nested/last_car.txt");

        assert_eq!(load_last_car_from_path(&path), CarModelId::ElenaGt3Cup);

        save_last_car_to_path(&path, CarModelId::BrennerGt3Cup);
        assert_eq!(load_last_car_from_path(&path), CarModelId::BrennerGt3Cup);

        let _ = std::fs::write(&path, "invalid_model_id");
        assert_eq!(load_last_car_from_path(&path), CarModelId::ElenaGt3Cup);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
