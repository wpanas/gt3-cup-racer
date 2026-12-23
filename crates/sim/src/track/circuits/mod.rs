//! Central registry of playable circuits and their metadata.

mod stuttgart;
mod zandvoort;

use serde::{Deserialize, Serialize};

use super::Track;

/// Identifier for every playable circuit in the catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum TrackId {
    #[default]
    StuttgartCupRing,
    Zandvoort,
}

/// Static catalog metadata for a playable circuit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrackMeta {
    pub id: TrackId,
    pub slug: &'static str,
    pub name: &'static str,
    pub banner_text: &'static str,
    pub approx_length_m: f32,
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

    /// Stable machine-readable identifier used in persistence, CLI flags, and ghost recordings.
    pub const fn id(self) -> &'static str {
        match self {
            Self::StuttgartCupRing => "stuttgart_cup_ring",
            Self::Zandvoort => "zandvoort",
        }
    }

    /// Human-readable circuit name displayed in HUD, loading screen, and pause menu.
    pub const fn name(self) -> &'static str {
        match self {
            Self::StuttgartCupRing => "Stuttgart Cup Ring",
            Self::Zandvoort => "Circuit Zandvoort",
        }
    }

    /// Uppercase fascia banner text rendered on grandstands for this circuit.
    pub const fn banner_text(self) -> &'static str {
        match self {
            Self::StuttgartCupRing => "STUTTGART CUP  GT3",
            Self::Zandvoort => "ZANDVOORT  GT3",
        }
    }

    /// Approximate circuit length in meters for UI display without building full geometry.
    pub const fn approx_length_m(self) -> f32 {
        match self {
            Self::StuttgartCupRing => 1316.0,
            Self::Zandvoort => 1968.0,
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
        }
    }

    /// Parses a circuit identifier or display name (case-insensitive).
    pub fn parse(query: &str) -> Option<Self> {
        let q = query.trim().to_ascii_lowercase();
        Self::ALL.iter().copied().find(|t| {
            t.id().eq_ignore_ascii_case(&q)
                || t.name().eq_ignore_ascii_case(&q)
                || (q == "stuttgart" && *t == Self::StuttgartCupRing)
        })
    }

    /// Builds the full simulation [`Track`] geometry for this circuit.
    pub fn build(self) -> Track {
        match self {
            Self::StuttgartCupRing => stuttgart::build(),
            Self::Zandvoort => zandvoort::build(),
        }
    }
}
