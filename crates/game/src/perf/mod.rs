//! Performance measurement, deterministic scene-budget accounting, and Web benchmark runner.

pub mod budget;
pub mod metrics;
pub mod web_bench;

use bevy::prelude::Component;

/// Subsystem tag attached to spawned scene entities (or their parent roots) for
/// per-subsystem triangle, vertex, and mesh-entity budget accounting.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PerfCategory {
    Track,
    Grandstands,
    Props,
    Car,
    Effects,
    Atmosphere,
    Other,
}

impl PerfCategory {
    /// Ordered list of all subsystem categories used in budget reports.
    pub const ALL: &'static [Self] = &[
        Self::Track,
        Self::Grandstands,
        Self::Props,
        Self::Car,
        Self::Effects,
        Self::Atmosphere,
        Self::Other,
    ];

    /// Stable lowercase identifier used as map keys in serialized budget reports.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Track => "track",
            Self::Grandstands => "grandstands",
            Self::Props => "props",
            Self::Car => "car",
            Self::Effects => "effects",
            Self::Atmosphere => "atmosphere",
            Self::Other => "other",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perf_category_strings_are_unique_and_non_empty() {
        let mut seen = std::collections::HashSet::new();
        for &cat in PerfCategory::ALL {
            let s = cat.as_str();
            assert_ne!(s, "");
            assert!(seen.insert(s), "duplicate category key: {s}");
        }
        assert_eq!(seen.len(), 7);
    }
}
