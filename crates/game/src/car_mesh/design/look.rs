//! Lighting, livery, and PBR material configuration schemas (`CarDesign` sub-structs).

use serde::{Deserialize, Serialize};

use super::{clamp_finite, clamp_hdr_rgb, clamp_rgb};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LightDesign {
    pub headlights_enabled: bool,
    pub headlight_z: f32,
    pub headlight_scale: f32,
    pub headlight_color: [f32; 3],
    pub headlight_emissive: [f32; 3],
    pub headlight_beam_intensity: f32,
    pub headlight_beam_range: f32,
    pub headlight_beam_decal_alpha: f32,
    pub rear_light_bar_thickness: f32,
    pub rear_corner_clusters_enabled: bool,
    pub wing_brake_light_enabled: bool,
    pub brake_off_color: [f32; 3],
    pub brake_off_emissive: [f32; 3],
    pub brake_on_color: [f32; 3],
    pub brake_on_emissive: [f32; 3],
    pub brake_glow_intensity: f32,
}

impl Default for LightDesign {
    fn default() -> Self {
        Self {
            headlights_enabled: true,
            headlight_z: 0.65,
            headlight_scale: 1.0,
            headlight_color: [0.96, 0.98, 1.0],
            headlight_emissive: [4.5, 4.6, 4.2],
            headlight_beam_intensity: 2_800_000.0,
            headlight_beam_range: 55.0,
            headlight_beam_decal_alpha: 0.36,
            rear_light_bar_thickness: 0.028,
            rear_corner_clusters_enabled: true,
            wing_brake_light_enabled: true,
            brake_off_color: [0.16, 0.015, 0.015],
            brake_off_emissive: [0.05, 0.0, 0.0],
            brake_on_color: [1.0, 0.10, 0.08],
            brake_on_emissive: [14.0, 0.55, 0.35],
            brake_glow_intensity: 420_000.0,
        }
    }
}

impl LightDesign {
    pub(super) fn sanitized(mut self) -> Self {
        let d = Self::default();
        self.headlight_z = clamp_finite(self.headlight_z, d.headlight_z, 0.35, 0.85);
        self.headlight_scale = clamp_finite(self.headlight_scale, d.headlight_scale, 0.50, 1.80);
        self.headlight_color = clamp_rgb(self.headlight_color, d.headlight_color);
        self.headlight_emissive = clamp_hdr_rgb(self.headlight_emissive, d.headlight_emissive);
        self.headlight_beam_intensity = clamp_finite(
            self.headlight_beam_intensity,
            d.headlight_beam_intensity,
            0.0,
            10_000_000.0,
        );
        self.headlight_beam_range = clamp_finite(
            self.headlight_beam_range,
            d.headlight_beam_range,
            5.0,
            150.0,
        );
        self.headlight_beam_decal_alpha = clamp_finite(
            self.headlight_beam_decal_alpha,
            d.headlight_beam_decal_alpha,
            0.0,
            1.0,
        );
        self.rear_light_bar_thickness = clamp_finite(
            self.rear_light_bar_thickness,
            d.rear_light_bar_thickness,
            0.01,
            0.14,
        );
        self.brake_off_color = clamp_rgb(self.brake_off_color, d.brake_off_color);
        self.brake_off_emissive = clamp_hdr_rgb(self.brake_off_emissive, d.brake_off_emissive);
        self.brake_on_color = clamp_rgb(self.brake_on_color, d.brake_on_color);
        self.brake_on_emissive = clamp_hdr_rgb(self.brake_on_emissive, d.brake_on_emissive);
        self.brake_glow_intensity = clamp_finite(
            self.brake_glow_intensity,
            d.brake_glow_intensity,
            0.0,
            2_000_000.0,
        );
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MaterialDesign {
    pub paint_metallic: f32,
    pub paint_roughness: f32,
    pub paint_reflectance: f32,
    pub clearcoat: f32,
    pub clearcoat_roughness: f32,
    pub secondary_paint_color: [f32; 3],
    pub carbon_color: [f32; 3],
    pub carbon_metallic: f32,
    pub carbon_roughness: f32,
    pub glass_color: [f32; 3],
    pub glass_roughness: f32,
    pub tire_color: [f32; 3],
    pub tire_roughness: f32,
    pub rim_color: [f32; 3],
    pub rim_metallic: f32,
    pub rim_roughness: f32,
    pub center_lock_color: [f32; 3],
    pub caliper_color: [f32; 3],
    pub exhaust_color: [f32; 3],
}

impl Default for MaterialDesign {
    fn default() -> Self {
        Self {
            paint_metallic: 0.72,
            paint_roughness: 0.18,
            paint_reflectance: 0.90,
            clearcoat: 1.0,
            clearcoat_roughness: 0.03,
            secondary_paint_color: [0.95, 0.96, 0.98],
            carbon_color: [0.07, 0.075, 0.09],
            carbon_metallic: 0.25,
            carbon_roughness: 0.44,
            glass_color: [0.04, 0.06, 0.10],
            glass_roughness: 0.04,
            tire_color: [0.07, 0.07, 0.08],
            tire_roughness: 0.86,
            rim_color: [0.32, 0.34, 0.38],
            rim_metallic: 0.85,
            rim_roughness: 0.26,
            center_lock_color: [0.82, 0.84, 0.88],
            caliper_color: [0.95, 0.72, 0.08],
            exhaust_color: [0.78, 0.80, 0.84],
        }
    }
}

impl MaterialDesign {
    pub(super) fn sanitized(mut self) -> Self {
        let d = Self::default();
        self.paint_metallic = clamp_finite(self.paint_metallic, d.paint_metallic, 0.0, 1.0);
        self.paint_roughness = clamp_finite(self.paint_roughness, d.paint_roughness, 0.02, 1.0);
        self.paint_reflectance =
            clamp_finite(self.paint_reflectance, d.paint_reflectance, 0.0, 1.0);
        self.clearcoat = clamp_finite(self.clearcoat, d.clearcoat, 0.0, 1.0);
        self.clearcoat_roughness =
            clamp_finite(self.clearcoat_roughness, d.clearcoat_roughness, 0.01, 1.0);
        self.secondary_paint_color = clamp_rgb(self.secondary_paint_color, d.secondary_paint_color);
        self.carbon_color = clamp_rgb(self.carbon_color, d.carbon_color);
        self.carbon_metallic = clamp_finite(self.carbon_metallic, d.carbon_metallic, 0.0, 1.0);
        self.carbon_roughness = clamp_finite(self.carbon_roughness, d.carbon_roughness, 0.04, 1.0);
        self.glass_color = clamp_rgb(self.glass_color, d.glass_color);
        self.glass_roughness = clamp_finite(self.glass_roughness, d.glass_roughness, 0.01, 0.6);
        self.tire_color = clamp_rgb(self.tire_color, d.tire_color);
        self.tire_roughness = clamp_finite(self.tire_roughness, d.tire_roughness, 0.2, 1.0);
        self.rim_color = clamp_rgb(self.rim_color, d.rim_color);
        self.rim_metallic = clamp_finite(self.rim_metallic, d.rim_metallic, 0.0, 1.0);
        self.rim_roughness = clamp_finite(self.rim_roughness, d.rim_roughness, 0.04, 1.0);
        self.center_lock_color = clamp_rgb(self.center_lock_color, d.center_lock_color);
        self.caliper_color = clamp_rgb(self.caliper_color, d.caliper_color);
        self.exhaust_color = clamp_rgb(self.exhaust_color, d.exhaust_color);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LiveryDesign {
    pub primary_color: [f32; 3],
    pub secondary_color: [f32; 3],
    pub accent_color: [f32; 3],
    pub sill_carbon_color: [f32; 3],
    pub sill_band_v: f32,
    pub center_stripe_enabled: bool,
    pub center_stripe_half_v: f32,
    pub center_pinstripe_enabled: bool,
    pub front_wrap_enabled: bool,
    pub front_wrap_u: f32,
    pub nose_grille_tint_enabled: bool,
    pub deck_vent_tint_enabled: bool,
    pub beltline_stripe_enabled: bool,
    pub beltline_stripe_half_w: f32,
    pub wedge_pinstripe_enabled: bool,
    pub wedge_pinstripe_half_w: f32,
    pub door_roundel_enabled: bool,
    pub roundel_u: f32,
    pub roundel_v_offset: f32,
    pub roundel_scale: f32,
    pub racing_number: String,
}

impl Default for LiveryDesign {
    fn default() -> Self {
        Self {
            primary_color: [0.84, 0.08, 0.10],
            secondary_color: [0.95, 0.96, 0.98],
            accent_color: [0.92, 0.72, 0.16],
            sill_carbon_color: [0.06, 0.065, 0.075],
            sill_band_v: 0.452,
            center_stripe_enabled: true,
            center_stripe_half_v: 0.034,
            center_pinstripe_enabled: true,
            front_wrap_enabled: true,
            front_wrap_u: 0.78,
            nose_grille_tint_enabled: true,
            deck_vent_tint_enabled: true,
            beltline_stripe_enabled: true,
            beltline_stripe_half_w: 0.014,
            wedge_pinstripe_enabled: true,
            wedge_pinstripe_half_w: 0.012,
            door_roundel_enabled: true,
            roundel_u: 0.515,
            roundel_v_offset: 0.335,
            roundel_scale: 1.0,
            racing_number: "91".to_string(),
        }
    }
}

impl LiveryDesign {
    pub(super) fn sanitized(mut self) -> Self {
        let d = Self::default();
        self.primary_color = clamp_rgb(self.primary_color, d.primary_color);
        self.secondary_color = clamp_rgb(self.secondary_color, d.secondary_color);
        self.accent_color = clamp_rgb(self.accent_color, d.accent_color);
        self.sill_carbon_color = clamp_rgb(self.sill_carbon_color, d.sill_carbon_color);
        self.sill_band_v = clamp_finite(self.sill_band_v, d.sill_band_v, 0.32, 0.50);
        self.center_stripe_half_v = clamp_finite(
            self.center_stripe_half_v,
            d.center_stripe_half_v,
            0.005,
            0.16,
        );
        self.front_wrap_u = clamp_finite(self.front_wrap_u, d.front_wrap_u, 0.45, 0.98);
        self.beltline_stripe_half_w = clamp_finite(
            self.beltline_stripe_half_w,
            d.beltline_stripe_half_w,
            0.002,
            0.06,
        );
        self.wedge_pinstripe_half_w = clamp_finite(
            self.wedge_pinstripe_half_w,
            d.wedge_pinstripe_half_w,
            0.002,
            0.06,
        );
        self.roundel_u = clamp_finite(self.roundel_u, d.roundel_u, 0.25, 0.78);
        self.roundel_v_offset = clamp_finite(self.roundel_v_offset, d.roundel_v_offset, 0.22, 0.42);
        self.roundel_scale = clamp_finite(self.roundel_scale, d.roundel_scale, 0.45, 1.60);
        let digits: String = self
            .racing_number
            .chars()
            .filter(char::is_ascii_digit)
            .take(3)
            .collect();
        self.racing_number = digits;
        self
    }
}
