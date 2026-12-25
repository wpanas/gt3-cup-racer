//! Central registry of playable circuits and their metadata.

mod proving_ground;
mod stuttgart;
mod zandvoort;

use serde::{Deserialize, Serialize};

use super::Track;

/// Visual weather & time-of-day atmosphere preset for a circuit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum AtmospherePreset {
    #[default]
    NightRain,
    GoldenMorning,
    TestNeutral,
}

impl AtmospherePreset {
    /// Ordered list of all playable atmosphere presets.
    pub const ALL: &'static [Self] = &[Self::NightRain, Self::GoldenMorning];

    /// Ordered list of all atmosphere presets including hidden test-only presets.
    pub const ALL_INCLUDING_TEST: &'static [Self] =
        &[Self::NightRain, Self::GoldenMorning, Self::TestNeutral];

    /// Stable machine-readable identifier used in CLI flags and configs.
    pub const fn id(self) -> &'static str {
        match self {
            Self::NightRain => "night_rain",
            Self::GoldenMorning => "golden_morning",
            Self::TestNeutral => "test_neutral",
        }
    }

    /// Human-readable display name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::NightRain => "Night Rain",
            Self::GoldenMorning => "Golden Morning",
            Self::TestNeutral => "Test Neutral",
        }
    }

    /// Parses a playable atmosphere preset identifier, display name, or shorthand (case-insensitive).
    pub fn parse(query: &str) -> Option<Self> {
        let q = query.trim().to_ascii_lowercase();
        match q.as_str() {
            "night_rain" | "night-rain" | "night rain" | "night" | "rain" => Some(Self::NightRain),
            "golden_morning" | "golden-morning" | "golden morning" | "golden" | "morning" => {
                Some(Self::GoldenMorning)
            }
            _ => None,
        }
    }

    /// Parses any atmosphere preset including hidden test-only presets (case-insensitive).
    pub fn parse_including_test(query: &str) -> Option<Self> {
        let q = query.trim().to_ascii_lowercase();
        match q.as_str() {
            "test_neutral" | "test-neutral" | "test neutral" | "neutral" => Some(Self::TestNeutral),
            _ => Self::parse(&q),
        }
    }
}

/// Identifier for every circuit in the catalog (including hidden test circuits).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum TrackId {
    #[default]
    StuttgartCupRing,
    Zandvoort,
    ProvingGround,
}

/// Static catalog metadata for a playable circuit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrackMeta {
    pub id: TrackId,
    pub slug: &'static str,
    pub name: &'static str,
    pub banner_text: &'static str,
    pub approx_length_m: f32,
    pub default_atmosphere: AtmospherePreset,
}

/// Catalog helpers for enumerating available circuits.
pub struct TrackCatalog;

impl TrackCatalog {
    /// Returns metadata for every playable circuit in display order.
    pub fn all() -> Vec<TrackMeta> {
        TrackId::ALL.iter().map(|id| id.meta()).collect()
    }
}

impl TrackId {
    /// Ordered list of all playable circuits.
    pub const ALL: &'static [TrackId] = &[TrackId::StuttgartCupRing, TrackId::Zandvoort];

    /// Ordered list of all circuits including hidden test-only circuits.
    pub const ALL_INCLUDING_TEST: &'static [TrackId] = &[
        TrackId::StuttgartCupRing,
        TrackId::Zandvoort,
        TrackId::ProvingGround,
    ];

    /// Stable machine-readable identifier used in persistence, CLI flags, and ghost recordings.
    pub const fn id(self) -> &'static str {
        match self {
            Self::StuttgartCupRing => "stuttgart_cup_ring",
            Self::Zandvoort => "zandvoort",
            Self::ProvingGround => "proving_ground",
        }
    }

    /// Human-readable circuit name displayed in HUD, loading screen, and pause menu.
    pub const fn name(self) -> &'static str {
        match self {
            Self::StuttgartCupRing => "Stuttgart Cup Ring",
            Self::Zandvoort => "Circuit Zandvoort",
            Self::ProvingGround => "Proving Ground",
        }
    }

    /// Uppercase fascia banner text rendered on grandstands for this circuit.
    pub const fn banner_text(self) -> &'static str {
        match self {
            Self::StuttgartCupRing => "STUTTGART CUP  GT3",
            Self::Zandvoort => "ZANDVOORT  GT3",
            Self::ProvingGround => "PROVING GROUND  TEST",
        }
    }

    /// Approximate circuit length in meters for UI display without building full geometry.
    pub const fn approx_length_m(self) -> f32 {
        match self {
            Self::StuttgartCupRing => 1316.0,
            Self::Zandvoort => 1968.0,
            Self::ProvingGround => 909.0,
        }
    }

    /// Default weather & daytime atmosphere preset for this circuit.
    pub const fn default_atmosphere(self) -> AtmospherePreset {
        match self {
            Self::StuttgartCupRing => AtmospherePreset::NightRain,
            Self::Zandvoort => AtmospherePreset::GoldenMorning,
            Self::ProvingGround => AtmospherePreset::TestNeutral,
        }
    }

    /// Returns static metadata for this circuit.
    pub const fn meta(self) -> TrackMeta {
        TrackMeta {
            id: self,
            slug: self.id(),
            name: self.name(),
            banner_text: self.banner_text(),
            approx_length_m: self.approx_length_m(),
            default_atmosphere: self.default_atmosphere(),
        }
    }

    /// Parses a playable circuit identifier or display name (case-insensitive).
    pub fn parse(query: &str) -> Option<Self> {
        let q = query.trim().to_ascii_lowercase();
        Self::ALL.iter().copied().find(|t| {
            t.id().eq_ignore_ascii_case(&q)
                || t.name().eq_ignore_ascii_case(&q)
                || (q == "stuttgart" && *t == Self::StuttgartCupRing)
        })
    }

    /// Parses any circuit identifier or display name including hidden test circuits (case-insensitive).
    pub fn parse_including_test(query: &str) -> Option<Self> {
        let q = query.trim().to_ascii_lowercase();
        if matches!(
            q.as_str(),
            "proving_ground" | "proving-ground" | "proving ground" | "test_circuit"
        ) {
            return Some(Self::ProvingGround);
        }
        Self::parse(&q)
    }

    /// Builds the full simulation [`Track`] geometry for this circuit.
    pub fn build(self) -> Track {
        match self {
            Self::StuttgartCupRing => stuttgart::build(),
            Self::Zandvoort => zandvoort::build(),
            Self::ProvingGround => proving_ground::build(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atmosphere_preset_parse_handles_ids_names_and_shorthands() {
        for &preset in AtmospherePreset::ALL {
            assert_eq!(AtmospherePreset::parse(preset.id()), Some(preset));
            assert_eq!(AtmospherePreset::parse(preset.name()), Some(preset));
        }
        assert_eq!(
            AtmospherePreset::parse("rain"),
            Some(AtmospherePreset::NightRain)
        );
        assert_eq!(
            AtmospherePreset::parse("night"),
            Some(AtmospherePreset::NightRain)
        );
        assert_eq!(
            AtmospherePreset::parse("morning"),
            Some(AtmospherePreset::GoldenMorning)
        );
        assert_eq!(
            AtmospherePreset::parse("golden"),
            Some(AtmospherePreset::GoldenMorning)
        );
        assert_eq!(AtmospherePreset::parse("unknown"), None);
        assert_eq!(AtmospherePreset::parse("test_neutral"), None);
        assert_eq!(
            AtmospherePreset::parse_including_test("test_neutral"),
            Some(AtmospherePreset::TestNeutral)
        );
        assert_eq!(
            AtmospherePreset::parse_including_test("neutral"),
            Some(AtmospherePreset::TestNeutral)
        );
        assert!(!AtmospherePreset::ALL.contains(&AtmospherePreset::TestNeutral));
        assert!(AtmospherePreset::ALL_INCLUDING_TEST.contains(&AtmospherePreset::TestNeutral));
    }

    #[test]
    fn tracks_map_to_expected_default_atmospheres() {
        assert_eq!(
            TrackId::StuttgartCupRing.default_atmosphere(),
            AtmospherePreset::NightRain
        );
        assert_eq!(
            TrackId::Zandvoort.default_atmosphere(),
            AtmospherePreset::GoldenMorning
        );
        assert_eq!(
            TrackId::Zandvoort.meta().default_atmosphere,
            AtmospherePreset::GoldenMorning
        );
        assert_eq!(
            TrackId::ProvingGround.default_atmosphere(),
            AtmospherePreset::TestNeutral
        );
        assert!(!TrackId::ALL.contains(&TrackId::ProvingGround));
        assert!(TrackId::ALL_INCLUDING_TEST.contains(&TrackId::ProvingGround));
        assert_eq!(TrackId::parse("proving_ground"), None);
        assert_eq!(
            TrackId::parse_including_test("proving_ground"),
            Some(TrackId::ProvingGround)
        );
        assert_eq!(
            TrackId::parse_including_test("test_circuit"),
            Some(TrackId::ProvingGround)
        );
    }
}
