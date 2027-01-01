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

    /// Returns the speed-dependent camera offset multiplier (`1.0` at standstill,
    /// `1.0 + speed_zoom_boost()` at or above 190 km/h).
    #[must_use]
    pub fn speed_zoom_factor(self, speed_kmh: f32) -> f32 {
        let speed_norm = (speed_kmh / 190.0).clamp(0.0, 1.0);
        1.0 + speed_norm * self.speed_zoom_boost()
    }

    /// Returns the linear distance-fog scale relative to [`CameraPreset::Overview`] at the
    /// same vehicle speed so atmospheric haze density at the look target stays identical
    /// across `Overview`, `Wide`, and `Close` cameras regardless of per-preset `speed_zoom_boost`.
    #[must_use]
    pub fn fog_distance_scale(self, speed_kmh: f32) -> f32 {
        let self_dist = self.base_offset().length() * self.speed_zoom_factor(speed_kmh);
        let overview_dist =
            Self::Overview.base_offset().length() * Self::Overview.speed_zoom_factor(speed_kmh);
        self_dist / overview_dist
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

    #[test]
    fn fog_distance_scale_matches_camera_distance_ordering_and_density_across_speeds() {
        for speed_kmh in [0.0, 95.0, 190.0, 260.0] {
            let close = CameraPreset::Close.fog_distance_scale(speed_kmh);
            let wide = CameraPreset::Wide.fog_distance_scale(speed_kmh);
            let overview = CameraPreset::Overview.fog_distance_scale(speed_kmh);
            assert!((overview - 1.0).abs() < 1e-6);
            assert!(close > 0.0 && close < wide && wide < overview);

            // Fog factor at the look target must match Overview across all presets at every speed.
            let overview_dist = CameraPreset::Overview.base_offset().length()
                * CameraPreset::Overview.speed_zoom_factor(speed_kmh);
            let (fog_start, fog_end) = (145.0_f32, 520.0_f32);
            let expected_factor = (overview_dist - fog_start) / (fog_end - fog_start);
            for preset in [CameraPreset::Close, CameraPreset::Wide] {
                let scale = preset.fog_distance_scale(speed_kmh);
                let dist = preset.base_offset().length() * preset.speed_zoom_factor(speed_kmh);
                let factor = (dist - fog_start * scale) / ((fog_end - fog_start) * scale);
                assert!(
                    (factor - expected_factor).abs() < 1e-5,
                    "preset {preset:?} at {speed_kmh} km/h: factor={factor}, expected={expected_factor}"
                );
            }
        }
    }
}
