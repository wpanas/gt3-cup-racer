//! Selectable camera presets (chase, hood, bumper, orbit) and base offsets.

use bevy::prelude::*;

#[derive(Resource, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraPreset {
    Wide,
    #[default]
    Overview,
    Close,
}

impl CameraPreset {
    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Self::Wide => Self::Overview,
            Self::Overview => Self::Close,
            Self::Close => Self::Wide,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Wide => "Wide",
            Self::Overview => "Overview",
            Self::Close => "Close",
        }
    }

    pub fn parse(s: &str) -> Result<Self, String> {
        match s.to_ascii_lowercase().as_str() {
            "wide" => Ok(Self::Wide),
            "overview" => Ok(Self::Overview),
            "close" => Ok(Self::Close),
            other => Err(format!(
                "Unknown camera preset '{other}'. Expected one of: wide, overview, close"
            )),
        }
    }

    pub fn base_offset(self) -> Vec3 {
        match self {
            Self::Wide => Vec3::new(0.0, 82.0, 46.0),
            Self::Overview => Vec3::new(0.0, 134.0, 62.0),
            Self::Close => Vec3::new(0.0, 48.0, 34.0),
        }
    }

    pub fn fov_radians(self) -> f32 {
        match self {
            Self::Wide => 36.0_f32.to_radians(),
            Self::Overview => 38.0_f32.to_radians(),
            Self::Close => 34.0_f32.to_radians(),
        }
    }

    pub fn speed_zoom_boost(self) -> f32 {
        match self {
            Self::Wide => 0.36,
            Self::Overview => 0.24,
            Self::Close => 0.28,
        }
    }

    pub fn lookahead_seconds(self) -> f32 {
        match self {
            Self::Wide => 0.58,
            Self::Overview => 0.65,
            Self::Close => 0.36,
        }
    }

    pub fn max_lookahead(self) -> f32 {
        match self {
            Self::Wide => 28.0,
            Self::Overview => 36.0,
            Self::Close => 16.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_cycles_in_order() {
        let p = CameraPreset::Wide;
        assert_eq!(p.next(), CameraPreset::Overview);
        assert_eq!(p.next().next(), CameraPreset::Close);
        assert_eq!(p.next().next().next(), CameraPreset::Wide);
    }

    #[test]
    fn preset_labels_and_parse_round_trip() {
        for preset in [
            CameraPreset::Wide,
            CameraPreset::Overview,
            CameraPreset::Close,
        ] {
            assert_eq!(CameraPreset::parse(preset.label()), Ok(preset));
        }
        assert!(CameraPreset::parse("invalid").is_err());
    }
}
