//! Hand-tuned [`AtmosphereProfile`] definitions for each [`AtmospherePreset`].

use bevy::prelude::*;
use sim::AtmospherePreset;

/// Sky dome gradient and solar disc parameters for an atmosphere preset.
#[derive(Debug, Clone)]
pub struct SkyProfile {
    pub zenith: Vec3,
    pub mid_sky: Vec3,
    pub horizon: Vec3,
    pub ground: Vec3,
    pub sun_dir: Vec3,
    pub sun_disc_color: LinearRgba,
    pub sun_halo_color: LinearRgba,
    pub sun_disc_size: f32,
    pub sun_visible: bool,
}

/// Procedural PBR texture set used for the road surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AsphaltTextureKind {
    WetPuddles,
    DryTarmac,
}

/// Tire-surface particle mode emitted during slip and high-speed driving.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TireVfxMode {
    WetSpray,
    DrySmoke,
}

/// Asphalt shader and material parameters controlling wet puddles vs. dry morning sun sheen.
#[derive(Debug, Clone)]
pub struct AsphaltSurfaceProfile {
    pub texture_kind: AsphaltTextureKind,
    pub base_color: Color,
    pub reflectance: f32,
    pub wetness: f32,
    pub sky_refl_zenith: Vec3,
    pub sky_refl_horizon: Vec3,
    pub sun_dir: Vec3,
    pub sun_sheen_color: Vec3,
    pub sun_sheen_strength: f32,
    pub rubber_line_strength: f32,
    pub headlight_refl_strength: f32,
    pub ghost_refl_strength: f32,
}

/// Complete visual, lighting, VFX, and audio configuration for an [`AtmospherePreset`].
#[derive(Debug, Clone)]
pub struct AtmosphereProfile {
    pub preset: AtmospherePreset,
    pub clear_color_native: Color,
    pub clear_color_wasm: Color,
    pub ambient_color: Color,
    pub ambient_brightness_native: f32,
    pub ambient_brightness_wasm: f32,
    pub key_light_dir: Vec3,
    pub key_light_color: Color,
    pub key_light_illuminance_native: f32,
    pub key_light_illuminance_wasm: f32,
    pub fill_light_dir: Vec3,
    pub fill_light_color: Color,
    pub fill_light_illuminance_native: f32,
    pub fill_light_illuminance_wasm: f32,
    pub env_intensity_native: f32,
    pub env_intensity_wasm: f32,
    pub fog_color: Color,
    pub fog_directional_color: Color,
    pub fog_directional_exponent: f32,
    pub fog_start: f32,
    pub fog_end: f32,
    pub bloom_intensity: f32,
    pub bloom_threshold: f32,
    pub bloom_threshold_softness: f32,
    pub sky: SkyProfile,
    pub asphalt: AsphaltSurfaceProfile,
    pub floodlights_enabled: bool,
    pub car_headlights_enabled: bool,
    pub rain_intensity: f32,
    pub tire_vfx: TireVfxMode,
    pub audio_rain_level: f32,
    pub audio_wetness: f32,
    pub audio_wind_boost: f32,
}

impl AtmosphereProfile {
    /// Returns the platform-appropriate clear color.
    #[must_use]
    pub const fn clear_color(&self) -> Color {
        if cfg!(target_arch = "wasm32") {
            self.clear_color_wasm
        } else {
            self.clear_color_native
        }
    }

    /// Returns the platform-appropriate ambient light brightness.
    #[must_use]
    pub const fn ambient_brightness(&self) -> f32 {
        if cfg!(target_arch = "wasm32") {
            self.ambient_brightness_wasm
        } else {
            self.ambient_brightness_native
        }
    }

    /// Returns the platform-appropriate key directional light illuminance.
    #[must_use]
    pub const fn key_illuminance(&self) -> f32 {
        if cfg!(target_arch = "wasm32") {
            self.key_light_illuminance_wasm
        } else {
            self.key_light_illuminance_native
        }
    }

    /// Returns the platform-appropriate fill directional light illuminance.
    #[must_use]
    pub const fn fill_illuminance(&self) -> f32 {
        if cfg!(target_arch = "wasm32") {
            self.fill_light_illuminance_wasm
        } else {
            self.fill_light_illuminance_native
        }
    }

    /// Returns the platform-appropriate HDR IBL intensity.
    #[must_use]
    pub const fn env_intensity(&self) -> f32 {
        if cfg!(target_arch = "wasm32") {
            self.env_intensity_wasm
        } else {
            self.env_intensity_native
        }
    }

    /// Builds the complete [`AtmosphereProfile`] for `preset`.
    #[must_use]
    pub fn for_preset(preset: AtmospherePreset) -> Self {
        match preset {
            AtmospherePreset::NightRain => Self::night_rain(),
            AtmospherePreset::GoldenMorning => Self::golden_morning(),
            AtmospherePreset::TestNeutral => Self::test_neutral(),
        }
    }

    fn night_rain() -> Self {
        let key_dir = Vec3::new(110.0, 125.0, 95.0).normalize();
        let fill_dir = Vec3::new(-120.0, 65.0, -135.0).normalize();
        Self {
            preset: AtmospherePreset::NightRain,
            clear_color_native: Color::srgb(0.024, 0.040, 0.095),
            clear_color_wasm: Color::srgb(0.026, 0.044, 0.105),
            ambient_color: Color::srgb(0.48, 0.62, 0.96),
            ambient_brightness_native: 72.0,
            ambient_brightness_wasm: 365.0,
            key_light_dir: key_dir,
            key_light_color: Color::srgb(0.74, 0.86, 1.0),
            key_light_illuminance_native: 1_900.0,
            key_light_illuminance_wasm: 10_200.0,
            fill_light_dir: fill_dir,
            fill_light_color: Color::srgb(0.96, 0.72, 0.84),
            fill_light_illuminance_native: 520.0,
            fill_light_illuminance_wasm: 2_800.0,
            env_intensity_native: 340.0,
            env_intensity_wasm: 900.0,
            fog_color: Color::srgba(0.042, 0.068, 0.145, 1.0),
            fog_directional_color: Color::srgba(0.22, 0.30, 0.52, 0.42),
            fog_directional_exponent: 7.0,
            fog_start: 105.0,
            fog_end: 340.0,
            bloom_intensity: 0.24,
            bloom_threshold: 1.0,
            bloom_threshold_softness: 0.35,
            sky: SkyProfile {
                zenith: Vec3::new(0.015, 0.025, 0.075),
                mid_sky: Vec3::new(0.045, 0.075, 0.18),
                horizon: Vec3::new(0.16, 0.10, 0.24),
                ground: Vec3::new(0.015, 0.022, 0.045),
                sun_dir: key_dir,
                sun_disc_color: LinearRgba::rgb(0.8, 0.9, 1.2),
                sun_halo_color: LinearRgba::rgb(0.25, 0.35, 0.65),
                sun_disc_size: 16.0,
                sun_visible: false,
            },
            asphalt: AsphaltSurfaceProfile {
                texture_kind: AsphaltTextureKind::WetPuddles,
                base_color: Color::srgb(0.85, 0.88, 0.94),
                reflectance: 0.68,
                wetness: 1.0,
                sky_refl_zenith: Vec3::new(0.04, 0.08, 0.22),
                sky_refl_horizon: Vec3::new(0.24, 0.14, 0.34),
                sun_dir: key_dir,
                sun_sheen_color: Vec3::ZERO,
                sun_sheen_strength: 0.0,
                rubber_line_strength: 0.0,
                headlight_refl_strength: 1.0,
                ghost_refl_strength: 1.0,
            },
            floodlights_enabled: true,
            car_headlights_enabled: true,
            rain_intensity: 1.0,
            tire_vfx: TireVfxMode::WetSpray,
            audio_rain_level: 0.65,
            audio_wetness: 1.0,
            audio_wind_boost: 0.0,
        }
    }

    fn golden_morning() -> Self {
        let sun_dir = Vec3::new(0.82, 0.22, 0.53).normalize();
        let fill_dir = Vec3::new(-0.75, 0.45, -0.48).normalize();
        Self {
            preset: AtmospherePreset::GoldenMorning,
            clear_color_native: Color::srgb(0.86, 0.52, 0.28),
            clear_color_wasm: Color::srgb(0.88, 0.56, 0.32),
            ambient_color: Color::srgb(1.0, 0.78, 0.58),
            ambient_brightness_native: 320.0,
            ambient_brightness_wasm: 980.0,
            key_light_dir: sun_dir,
            key_light_color: Color::srgb(1.0, 0.68, 0.34),
            key_light_illuminance_native: 18_500.0,
            key_light_illuminance_wasm: 42_000.0,
            fill_light_dir: fill_dir,
            fill_light_color: Color::srgb(0.68, 0.76, 0.98),
            fill_light_illuminance_native: 2_200.0,
            fill_light_illuminance_wasm: 6_200.0,
            env_intensity_native: 620.0,
            env_intensity_wasm: 1_350.0,
            fog_color: Color::srgba(0.94, 0.68, 0.42, 1.0),
            fog_directional_color: Color::srgba(1.0, 0.80, 0.46, 0.82),
            fog_directional_exponent: 5.0,
            fog_start: 145.0,
            fog_end: 520.0,
            bloom_intensity: 0.28,
            bloom_threshold: 1.05,
            bloom_threshold_softness: 0.42,
            sky: SkyProfile {
                zenith: Vec3::new(0.16, 0.30, 0.62),
                mid_sky: Vec3::new(0.82, 0.44, 0.22),
                horizon: Vec3::new(1.15, 0.62, 0.24),
                ground: Vec3::new(0.32, 0.22, 0.16),
                sun_dir,
                sun_disc_color: LinearRgba::rgb(9.5, 5.2, 1.8),
                sun_halo_color: LinearRgba::rgb(2.4, 1.1, 0.35),
                sun_disc_size: 28.0,
                sun_visible: true,
            },
            asphalt: AsphaltSurfaceProfile {
                texture_kind: AsphaltTextureKind::DryTarmac,
                base_color: Color::srgb(0.92, 0.90, 0.88),
                reflectance: 0.36,
                wetness: 0.0,
                sky_refl_zenith: Vec3::new(0.18, 0.32, 0.58),
                sky_refl_horizon: Vec3::new(1.0, 0.58, 0.26),
                sun_dir,
                sun_sheen_color: Vec3::new(1.35, 0.78, 0.32),
                sun_sheen_strength: 0.50,
                rubber_line_strength: 1.0,
                headlight_refl_strength: 0.0,
                ghost_refl_strength: 0.0,
            },
            floodlights_enabled: false,
            car_headlights_enabled: false,
            rain_intensity: 0.0,
            tire_vfx: TireVfxMode::DrySmoke,
            audio_rain_level: 0.0,
            audio_wetness: 0.0,
            audio_wind_boost: 0.25,
        }
    }

    fn test_neutral() -> Self {
        let key_dir = Vec3::new(0.45, 0.82, 0.36).normalize();
        let fill_dir = Vec3::new(-0.62, 0.52, -0.58).normalize();
        Self {
            preset: AtmospherePreset::TestNeutral,
            clear_color_native: Color::srgb(0.62, 0.72, 0.84),
            clear_color_wasm: Color::srgb(0.64, 0.74, 0.86),
            ambient_color: Color::srgb(0.88, 0.91, 0.96),
            ambient_brightness_native: 340.0,
            ambient_brightness_wasm: 920.0,
            key_light_dir: key_dir,
            key_light_color: Color::srgb(0.98, 0.99, 1.0),
            key_light_illuminance_native: 15_000.0,
            key_light_illuminance_wasm: 36_000.0,
            fill_light_dir: fill_dir,
            fill_light_color: Color::srgb(0.84, 0.89, 0.96),
            fill_light_illuminance_native: 2_400.0,
            fill_light_illuminance_wasm: 6_000.0,
            env_intensity_native: 520.0,
            env_intensity_wasm: 1_200.0,
            fog_color: Color::srgba(0.76, 0.80, 0.85, 1.0),
            fog_directional_color: Color::srgba(0.84, 0.87, 0.92, 0.25),
            fog_directional_exponent: 4.0,
            fog_start: 280.0,
            fog_end: 900.0,
            bloom_intensity: 0.20,
            bloom_threshold: 1.05,
            bloom_threshold_softness: 0.38,
            sky: SkyProfile {
                zenith: Vec3::new(0.28, 0.44, 0.68),
                mid_sky: Vec3::new(0.56, 0.66, 0.78),
                horizon: Vec3::new(0.76, 0.80, 0.84),
                ground: Vec3::new(0.24, 0.28, 0.22),
                sun_dir: key_dir,
                sun_disc_color: LinearRgba::rgb(1.0, 1.0, 1.0),
                sun_halo_color: LinearRgba::rgb(0.5, 0.55, 0.65),
                sun_disc_size: 16.0,
                sun_visible: false,
            },
            asphalt: AsphaltSurfaceProfile {
                texture_kind: AsphaltTextureKind::DryTarmac,
                base_color: Color::srgb(0.62, 0.64, 0.68),
                reflectance: 0.32,
                wetness: 0.0,
                sky_refl_zenith: Vec3::new(0.28, 0.44, 0.68),
                sky_refl_horizon: Vec3::new(0.76, 0.80, 0.84),
                sun_dir: key_dir,
                sun_sheen_color: Vec3::new(0.95, 0.97, 1.0),
                sun_sheen_strength: 0.12,
                rubber_line_strength: 0.0,
                headlight_refl_strength: 0.0,
                ghost_refl_strength: 0.0,
            },
            floodlights_enabled: false,
            car_headlights_enabled: false,
            rain_intensity: 0.0,
            tire_vfx: TireVfxMode::DrySmoke,
            audio_rain_level: 0.0,
            audio_wetness: 0.0,
            audio_wind_boost: 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_presets_have_normalized_directions() {
        for &preset in AtmospherePreset::ALL_INCLUDING_TEST {
            let p = AtmosphereProfile::for_preset(preset);
            assert!((p.key_light_dir.length() - 1.0).abs() < 1e-4);
            assert!((p.fill_light_dir.length() - 1.0).abs() < 1e-4);
            assert!((p.sky.sun_dir.length() - 1.0).abs() < 1e-4);
            assert!((p.asphalt.sun_dir.length() - 1.0).abs() < 1e-4);
        }
    }

    #[test]
    fn night_rain_profile_invariants() {
        let night = AtmosphereProfile::for_preset(AtmospherePreset::NightRain);
        assert!(night.floodlights_enabled);
        assert!(night.car_headlights_enabled);
        assert!(night.rain_intensity > 0.5);
        assert!(night.fog_start < night.fog_end);
        assert!(night.fog_start < 150.0);
        assert_eq!(night.tire_vfx, TireVfxMode::WetSpray);
        assert_eq!(night.asphalt.texture_kind, AsphaltTextureKind::WetPuddles);
        assert!((night.asphalt.wetness - 1.0).abs() < 1e-6);
        assert_eq!(night.asphalt.rubber_line_strength, 0.0);
    }

    #[test]
    fn golden_morning_profile_invariants() {
        let morning = AtmosphereProfile::for_preset(AtmospherePreset::GoldenMorning);
        assert!(!morning.floodlights_enabled);
        assert!(!morning.car_headlights_enabled);
        assert_eq!(morning.rain_intensity, 0.0);
        assert_eq!(morning.tire_vfx, TireVfxMode::DrySmoke);
        assert_eq!(morning.asphalt.texture_kind, AsphaltTextureKind::DryTarmac);
        assert_eq!(morning.asphalt.wetness, 0.0);
        assert!(morning.asphalt.sun_sheen_strength > 0.0);
        assert!(morning.asphalt.rubber_line_strength > 0.5);
        assert!(morning.sky.sun_visible);
        assert!(morning.fog_start < morning.fog_end);
        assert!(morning.fog_start >= 120.0);
        assert!(morning.key_light_dir.y < 0.30);
        let fog_srgba = morning.fog_color.to_srgba();
        assert!(fog_srgba.red > fog_srgba.green && fog_srgba.green > fog_srgba.blue);
    }

    #[test]
    fn test_neutral_profile_invariants() {
        let neutral = AtmosphereProfile::for_preset(AtmospherePreset::TestNeutral);
        assert!(!neutral.floodlights_enabled);
        assert!(!neutral.car_headlights_enabled);
        assert_eq!(neutral.rain_intensity, 0.0);
        assert_eq!(neutral.tire_vfx, TireVfxMode::DrySmoke);
        assert_eq!(neutral.asphalt.texture_kind, AsphaltTextureKind::DryTarmac);
        assert_eq!(neutral.asphalt.wetness, 0.0);
        assert_eq!(neutral.asphalt.rubber_line_strength, 0.0);
        assert!(!neutral.sky.sun_visible);
    }
}
