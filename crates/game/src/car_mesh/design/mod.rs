//! JSON-driven `CarDesign` look schema, model selector, loader, and default spec path.

mod look;

use serde::{Deserialize, Serialize};
use std::path::Path;

pub use look::{LightDesign, LiveryDesign, MaterialDesign};

pub const DEFAULT_CAR_DESIGN_PATH: &str = "assets/car_design.json";
pub const EMBEDDED_CAR_DESIGN_JSON: &str = include_str!("../../../../../assets/car_design.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CarModelAssetPaths {
    pub glb: &'static str,
    pub albedo: &'static str,
    pub mr: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CarModelId {
    #[default]
    ElenaGt3Cup,
    BrennerGt3Cup,
}

impl CarModelId {
    pub const ALL: [Self; 2] = [Self::ElenaGt3Cup, Self::BrennerGt3Cup];

    /// Parses a `snake_case` car model identifier.
    #[must_use]
    pub fn parse(id: &str) -> Option<Self> {
        match id {
            "elena_gt3_cup" => Some(Self::ElenaGt3Cup),
            "brenner_gt3_cup" => Some(Self::BrennerGt3Cup),
            _ => None,
        }
    }

    /// Returns the asset-relative paths for this model's GLB and PBR textures.
    pub fn asset_paths(self) -> CarModelAssetPaths {
        match self {
            Self::ElenaGt3Cup => CarModelAssetPaths {
                glb: "models/elena_gt3_cup.glb",
                albedo: "models/elena_albedo.jpg",
                mr: "models/elena_mr.jpg",
            },
            Self::BrennerGt3Cup => CarModelAssetPaths {
                glb: "models/brenner_gt3_cup.glb",
                albedo: "models/brenner_albedo.jpg",
                mr: "models/brenner_mr.jpg",
            },
        }
    }

    /// Returns the stable `snake_case` identifier used in JSON specs and persistence.
    pub fn id_str(self) -> &'static str {
        match self {
            Self::ElenaGt3Cup => "elena_gt3_cup",
            Self::BrennerGt3Cup => "brenner_gt3_cup",
        }
    }

    /// Returns the human-readable model name.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::ElenaGt3Cup => "Elena GT3 Cup",
            Self::BrennerGt3Cup => "Brenner GT3 Cup",
        }
    }

    /// Returns the short racing number badge shown in car selection UI.
    pub fn number_badge(self) -> &'static str {
        match self {
            Self::ElenaGt3Cup => "#94",
            Self::BrennerGt3Cup => "#73",
        }
    }
}

pub(super) fn clamp_finite(v: f32, default: f32, min: f32, max: f32) -> f32 {
    if v.is_finite() {
        v.clamp(min, max)
    } else {
        default
    }
}

pub(super) fn clamp_rgb(c: [f32; 3], default: [f32; 3]) -> [f32; 3] {
    [
        clamp_finite(c[0], default[0], 0.0, 1.0),
        clamp_finite(c[1], default[1], 0.0, 1.0),
        clamp_finite(c[2], default[2], 0.0, 1.0),
    ]
}

pub(super) fn clamp_hdr_rgb(c: [f32; 3], default: [f32; 3]) -> [f32; 3] {
    [
        clamp_finite(c[0], default[0], 0.0, 100.0),
        clamp_finite(c[1], default[1], 0.0, 100.0),
        clamp_finite(c[2], default[2], 0.0, 100.0),
    ]
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CarDesign {
    pub name: String,
    pub model: CarModelId,
    pub lights: LightDesign,
    pub materials: MaterialDesign,
    pub livery: LiveryDesign,
}

impl Default for CarDesign {
    fn default() -> Self {
        Self {
            name: "Elena GT3 Cup #94".to_string(),
            model: CarModelId::default(),
            lights: LightDesign::default(),
            materials: MaterialDesign::default(),
            livery: LiveryDesign::default(),
        }
    }
}

impl CarDesign {
    /// Returns the embedded default design parsed from `assets/car_design.json`.
    pub fn embedded() -> Self {
        Self::from_json_str(EMBEDDED_CAR_DESIGN_JSON).unwrap_or_default()
    }

    /// Parses a `CarDesign` from a JSON string, applying partial defaults and safety sanitization.
    pub fn from_json_str(s: &str) -> Result<Self, String> {
        let parsed: Self =
            serde_json::from_str(s).map_err(|e| format!("CarDesign JSON parse error: {e}"))?;
        Ok(parsed.sanitized())
    }

    /// Loads and validates a `CarDesign` from a file path on disk.
    pub fn load_from_path(path: &Path) -> Result<Self, String> {
        let content = std::fs::read_to_string(path)
            .map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
        Self::from_json_str(&content)
    }

    /// Loads `assets/car_design.json` from disk on native if present & valid, else falls back
    /// to the embedded compile-time JSON (and always uses embedded on `wasm32`).
    pub fn load_default_or_disk() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let p = Path::new(DEFAULT_CAR_DESIGN_PATH);
            if p.exists()
                && let Ok(design) = Self::load_from_path(p)
            {
                return design;
            }
        }
        Self::embedded()
    }

    /// Clamps all look, lighting, and material values into safe ranges.
    #[must_use]
    pub fn sanitized(mut self) -> Self {
        if self.name.trim().is_empty() {
            self.name = Self::default().name;
        }
        self.lights = self.lights.sanitized();
        self.materials = self.materials.sanitized();
        self.livery = self.livery.sanitized();
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_car_design_json_matches_rust_default() {
        let parsed = CarDesign::from_json_str(EMBEDDED_CAR_DESIGN_JSON)
            .expect("embedded assets/car_design.json must parse");
        assert_eq!(parsed, CarDesign::default());
        assert_eq!(parsed.model.id_str(), "elena_gt3_cup");
        assert_eq!(parsed.model.display_name(), "Elena GT3 Cup");
        assert_eq!(parsed.model.number_badge(), "#94");
        assert_eq!(CarModelId::ALL.len(), 2);
        assert_eq!(
            CarModelId::parse("elena_gt3_cup"),
            Some(CarModelId::ElenaGt3Cup)
        );
        assert_eq!(
            CarModelId::parse("brenner_gt3_cup"),
            Some(CarModelId::BrennerGt3Cup)
        );
        assert_eq!(CarModelId::parse("unknown"), None);
        assert_eq!(CarModelId::BrennerGt3Cup.id_str(), "brenner_gt3_cup");
        assert_eq!(CarModelId::BrennerGt3Cup.display_name(), "Brenner GT3 Cup");
        assert_eq!(CarModelId::BrennerGt3Cup.number_badge(), "#73");
        assert_eq!(
            CarModelId::BrennerGt3Cup.asset_paths().glb,
            "models/brenner_gt3_cup.glb"
        );
    }

    #[test]
    fn car_model_id_metadata_and_parsing() {
        assert_eq!(CarModelId::ALL.len(), 2);
        assert_eq!(CarModelId::ElenaGt3Cup.id_str(), "elena_gt3_cup");
        assert_eq!(CarModelId::BrennerGt3Cup.id_str(), "brenner_gt3_cup");
        assert_eq!(CarModelId::ElenaGt3Cup.display_name(), "Elena GT3 Cup");
        assert_eq!(CarModelId::BrennerGt3Cup.display_name(), "Brenner GT3 Cup");
        assert_eq!(CarModelId::ElenaGt3Cup.number_badge(), "#94");
        assert_eq!(
            CarModelId::parse("elena_gt3_cup"),
            Some(CarModelId::ElenaGt3Cup)
        );
        assert_eq!(
            CarModelId::parse("brenner_gt3_cup"),
            Some(CarModelId::BrennerGt3Cup)
        );
        assert_eq!(CarModelId::parse("unknown"), None);
        assert_eq!(
            CarModelId::ElenaGt3Cup.asset_paths().glb,
            "models/elena_gt3_cup.glb"
        );
    }

    #[test]
    fn partial_json_override_merges_with_defaults_and_sanitizes() {
        let partial = r#"{
            "model": "elena_gt3_cup",
            "livery": { "racing_number": "7aB", "primary_color": [0.1, 0.5, 2.0] },
            "lights": { "headlight_scale": 99.0 },
            "materials": { "paint_metallic": -1.0 }
        }"#;
        let parsed = CarDesign::from_json_str(partial).expect("partial json should parse");
        assert_eq!(parsed.model, CarModelId::ElenaGt3Cup);
        assert_eq!(parsed.livery.racing_number, "7");
        assert_eq!(parsed.livery.primary_color, [0.1, 0.5, 1.0]);
        assert!(parsed.lights.headlight_scale <= 1.80);
        assert!(parsed.materials.paint_metallic >= 0.0);
        assert_eq!(parsed.name, CarDesign::default().name);
    }
}
