//! Named handling-preset collection and JSON loader for live tuning.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::car::CarParams;

pub const DEFAULT_HANDLING_PRESETS_PATH: &str = "assets/handling_presets.json";
pub const EMBEDDED_HANDLING_PRESETS_JSON: &str =
    include_str!("../../../assets/handling_presets.json");

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HandlingPreset {
    pub id: String,
    pub name: String,
    pub description: String,
    pub params: CarParams,
}

impl Default for HandlingPreset {
    fn default() -> Self {
        Self {
            id: "stock".to_string(),
            name: "Stock (Current)".to_string(),
            description: "Current baseline GT3 Cup handling".to_string(),
            params: CarParams::default(),
        }
    }
}

impl HandlingPreset {
    #[must_use]
    pub fn sanitized(mut self) -> Self {
        if self.id.trim().is_empty() {
            self.id = "custom".to_string();
        }
        if self.name.trim().is_empty() {
            self.name = self.id.clone();
        }
        self.params = self.params.sanitized();
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HandlingPresetCollection {
    pub presets: Vec<HandlingPreset>,
}

impl Default for HandlingPresetCollection {
    fn default() -> Self {
        Self {
            presets: vec![HandlingPreset::default()],
        }
    }
}

impl HandlingPresetCollection {
    /// Returns the embedded preset collection compiled from `assets/handling_presets.json`.
    pub fn embedded() -> Self {
        Self::from_json_str(EMBEDDED_HANDLING_PRESETS_JSON).unwrap_or_default()
    }

    /// Parses a preset collection from JSON, applying defaults and parameter sanitization.
    pub fn from_json_str(s: &str) -> Result<Self, String> {
        let parsed: Self = serde_json::from_str(s)
            .map_err(|e| format!("HandlingPresetCollection JSON parse error: {e}"))?;
        Ok(parsed.sanitized())
    }

    /// Loads and validates a preset collection from a file path on disk.
    pub fn load_from_path(path: &Path) -> Result<Self, String> {
        let content = std::fs::read_to_string(path)
            .map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
        Self::from_json_str(&content)
    }

    /// Loads `assets/handling_presets.json` from disk on native if present & valid, else falls back
    /// to the embedded compile-time JSON (and always uses embedded on `wasm32`).
    pub fn load_default_or_disk() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let p = Path::new(DEFAULT_HANDLING_PRESETS_PATH);
            if p.exists()
                && let Ok(collection) = Self::load_from_path(p)
            {
                return collection;
            }
        }
        Self::embedded()
    }

    /// Ensures at least one valid preset exists and every preset's `CarParams` is sanitized.
    #[must_use]
    pub fn sanitized(mut self) -> Self {
        self.presets = self
            .presets
            .into_iter()
            .map(HandlingPreset::sanitized)
            .collect();
        if self.presets.is_empty() {
            self.presets.push(HandlingPreset::default());
        }
        self
    }

    /// Finds a preset by `id` or `name` (case-insensitive).
    pub fn find(&self, query: &str) -> Option<(usize, &HandlingPreset)> {
        let q = query.trim();
        self.presets
            .iter()
            .enumerate()
            .find(|(_, p)| p.id.eq_ignore_ascii_case(q) || p.name.eq_ignore_ascii_case(q))
    }

    /// Returns true if the given preset id represents the baseline `stock` handling.
    pub fn is_stock_id(id: &str) -> bool {
        id.trim().eq_ignore_ascii_case("stock")
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec2;

    use super::*;
    use crate::car::{CarInput, CarState, step_car};
    use crate::handling::{RecoveryStyle, run_recovery, standard_slides};
    use crate::track::Track;

    #[test]
    fn embedded_presets_parse_and_start_with_stock() {
        let collection = HandlingPresetCollection::embedded();
        assert_eq!(collection.presets.len(), 3);
        assert_eq!(collection.presets[0].id, "stock");
        assert_eq!(collection.presets[0].params, CarParams::default());
        assert!(collection.find("legacy").is_some());
        assert!(collection.find("Much More Responsive").is_some());
    }

    #[test]
    fn all_embedded_presets_recover_and_oversteer_cleanly() {
        let collection = HandlingPresetCollection::embedded();
        let test_pad = Track::test_pad();

        for preset in &collection.presets {
            for start in standard_slides() {
                for style in RecoveryStyle::ALL {
                    let res = run_recovery(&preset.params, start, style, 4.0);
                    assert!(
                        res.recovered(),
                        "Preset '{}' ({}) failed recovery at {start:?}: {res:?}",
                        preset.id,
                        style.label()
                    );
                    assert!(
                        !res.spun,
                        "Preset '{}' ({}) spun at {start:?}",
                        preset.id,
                        style.label()
                    );
                }
            }

            let mut car = CarState::at_start(&test_pad);
            car.vel = Vec2::new(29.0, 0.0);
            let mut max_slip_deg = 0.0f32;
            let mut hit_wall = false;
            for _ in 0..180 {
                step_car(
                    &mut car,
                    CarInput {
                        throttle: 1.0,
                        brake: 0.0,
                        steer: 1.0,
                    },
                    &test_pad,
                    &preset.params,
                    1.0 / 120.0,
                );
                max_slip_deg = max_slip_deg.max(car.rear_slip_angle.abs().to_degrees());
                hit_wall |= car.wall_impact > 0.0;
            }
            assert!(
                !hit_wall,
                "Preset '{}' hit barrier in oversteer test",
                preset.id
            );
            assert!(
                max_slip_deg > 18.0 && max_slip_deg < 60.0,
                "Preset '{}' oversteer slip {max_slip_deg:.1} deg out of 18..60 range",
                preset.id
            );
        }
    }

    #[test]
    fn sanitization_guards_invalid_values_and_empty_list() {
        let json = r#"{
            "presets": [
                {
                    "id": "",
                    "name": "",
                    "params": {
                        "mass": -100.0,
                        "lateral_grip_front": 99.0,
                        "max_steer_angle": 0.0
                    }
                }
            ]
        }"#;
        let col = HandlingPresetCollection::from_json_str(json).unwrap();
        assert_eq!(col.presets.len(), 1);
        assert_eq!(col.presets[0].id, "custom");
        assert_eq!(col.presets[0].params.mass, 500.0);
        assert_eq!(col.presets[0].params.lateral_grip_front, 3.5);
        assert_eq!(col.presets[0].params.max_steer_angle, 0.15);

        let empty = HandlingPresetCollection::from_json_str(r#"{"presets": []}"#).unwrap();
        assert_eq!(empty.presets.len(), 1);
        assert_eq!(empty.presets[0].id, "stock");
    }
}
