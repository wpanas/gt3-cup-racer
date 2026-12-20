use serde::{Deserialize, Serialize};
use std::path::Path;

pub const DEFAULT_CAR_DESIGN_PATH: &str = "assets/car_design.json";
pub const EMBEDDED_CAR_DESIGN_JSON: &str = include_str!("../../../../assets/car_design.json");

fn clamp_finite(v: f32, default: f32, min: f32, max: f32) -> f32 {
    if v.is_finite() {
        v.clamp(min, max)
    } else {
        default
    }
}

fn clamp_rgb(c: [f32; 3], default: [f32; 3]) -> [f32; 3] {
    [
        clamp_finite(c[0], default[0], 0.0, 1.0),
        clamp_finite(c[1], default[1], 0.0, 1.0),
        clamp_finite(c[2], default[2], 0.0, 1.0),
    ]
}

fn clamp_hdr_rgb(c: [f32; 3], default: [f32; 3]) -> [f32; 3] {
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
    pub body: BodyDesign,
    pub cabin: CabinDesign,
    pub aero: AeroDesign,
    pub wheels: WheelDesign,
    pub lights: LightDesign,
    pub materials: MaterialDesign,
    pub livery: LiveryDesign,
}

impl Default for CarDesign {
    fn default() -> Self {
        Self {
            name: "Porsche 911 GT3 Cup #91".to_string(),
            body: BodyDesign::default(),
            cabin: CabinDesign::default(),
            aero: AeroDesign::default(),
            wheels: WheelDesign::default(),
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

    /// Clamps all dimensions, counts, and colors into safe, non-degenerate ranges so live edits
    /// never trigger NaNs, zero-division, or inverted mesh extrusions.
    #[must_use]
    pub fn sanitized(mut self) -> Self {
        if self.name.trim().is_empty() {
            self.name = Self::default().name;
        }
        self.body = self.body.sanitized();
        self.cabin = self.cabin.sanitized();
        self.aero = self.aero.sanitized();
        self.wheels = self.wheels.sanitized();
        self.lights = self.lights.sanitized();
        self.materials = self.materials.sanitized();
        self.livery = self.livery.sanitized();
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BodyDesign {
    pub x_min: f32,
    pub x_max: f32,
    pub waist_half_width: f32,
    pub front_fender_flare: f32,
    pub rear_haunch_flare: f32,
    pub nose_taper: f32,
    pub tail_taper: f32,
    pub nose_plan_pullback: f32,
    pub tail_plan_pullback: f32,
    pub beltline_height: f32,
    pub nose_drop: f32,
    pub front_fender_crown: f32,
    pub rear_haunch_crown: f32,
    pub ducktail_kick: f32,
    pub sill_height: f32,
    pub flank_barrel: f32,
    pub front_arch_radius: f32,
    pub rear_arch_radius: f32,
    pub wheel_center_y: f32,
    pub arch_lips_enabled: bool,
}

impl Default for BodyDesign {
    fn default() -> Self {
        Self {
            x_min: -1.98,
            x_max: 2.28,
            waist_half_width: 0.94,
            front_fender_flare: 0.08,
            rear_haunch_flare: 0.14,
            nose_taper: 0.19,
            tail_taper: 0.14,
            nose_plan_pullback: 0.16,
            tail_plan_pullback: 0.14,
            beltline_height: 0.76,
            nose_drop: 0.36,
            front_fender_crown: 0.14,
            rear_haunch_crown: 0.10,
            ducktail_kick: 0.08,
            sill_height: 0.13,
            flank_barrel: 0.036,
            front_arch_radius: 0.38,
            rear_arch_radius: 0.39,
            wheel_center_y: 0.34,
            arch_lips_enabled: true,
        }
    }
}

impl BodyDesign {
    fn sanitized(mut self) -> Self {
        let d = Self::default();
        self.x_min = clamp_finite(self.x_min, d.x_min, -3.20, -1.60);
        self.x_max = clamp_finite(self.x_max, d.x_max, 1.85, 3.20);
        if self.x_max < self.x_min + 2.5 {
            self.x_max = self.x_min + 2.5;
        }
        self.waist_half_width = clamp_finite(self.waist_half_width, d.waist_half_width, 0.72, 1.30);
        self.front_fender_flare =
            clamp_finite(self.front_fender_flare, d.front_fender_flare, -0.05, 0.30);
        self.rear_haunch_flare =
            clamp_finite(self.rear_haunch_flare, d.rear_haunch_flare, -0.05, 0.35);
        let max_taper = (self.waist_half_width - 0.35).max(0.05);
        self.nose_taper = clamp_finite(self.nose_taper, d.nose_taper, 0.0, max_taper);
        self.tail_taper = clamp_finite(self.tail_taper, d.tail_taper, 0.0, max_taper);
        self.nose_plan_pullback =
            clamp_finite(self.nose_plan_pullback, d.nose_plan_pullback, 0.0, 0.40);
        self.tail_plan_pullback =
            clamp_finite(self.tail_plan_pullback, d.tail_plan_pullback, 0.0, 0.35);
        self.beltline_height = clamp_finite(self.beltline_height, d.beltline_height, 0.55, 1.15);
        self.nose_drop = clamp_finite(self.nose_drop, d.nose_drop, 0.0, 0.55);
        self.front_fender_crown =
            clamp_finite(self.front_fender_crown, d.front_fender_crown, 0.0, 0.30);
        self.rear_haunch_crown =
            clamp_finite(self.rear_haunch_crown, d.rear_haunch_crown, 0.0, 0.30);
        self.ducktail_kick = clamp_finite(self.ducktail_kick, d.ducktail_kick, -0.05, 0.25);
        self.sill_height = clamp_finite(self.sill_height, d.sill_height, 0.08, 0.32);
        self.flank_barrel = clamp_finite(self.flank_barrel, d.flank_barrel, 0.0, 0.12);
        self.front_arch_radius =
            clamp_finite(self.front_arch_radius, d.front_arch_radius, 0.26, 0.58);
        self.rear_arch_radius = clamp_finite(self.rear_arch_radius, d.rear_arch_radius, 0.26, 0.58);
        self.wheel_center_y = clamp_finite(self.wheel_center_y, d.wheel_center_y, 0.20, 0.55);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CabinDesign {
    pub height_scale: f32,
    pub width_scale: f32,
    pub x_offset: f32,
    pub roof_stripe_enabled: bool,
    pub roof_stripe_half_width: f32,
    pub louver_count: usize,
}

impl Default for CabinDesign {
    fn default() -> Self {
        Self {
            height_scale: 1.0,
            width_scale: 1.0,
            x_offset: 0.0,
            roof_stripe_enabled: true,
            roof_stripe_half_width: 0.145,
            louver_count: 3,
        }
    }
}

impl CabinDesign {
    fn sanitized(mut self) -> Self {
        let d = Self::default();
        self.height_scale = clamp_finite(self.height_scale, d.height_scale, 0.65, 1.35);
        self.width_scale = clamp_finite(self.width_scale, d.width_scale, 0.70, 1.25);
        self.x_offset = clamp_finite(self.x_offset, d.x_offset, -0.35, 0.35);
        self.roof_stripe_half_width = clamp_finite(
            self.roof_stripe_half_width,
            d.roof_stripe_half_width,
            0.02,
            0.45,
        );
        self.louver_count = self.louver_count.min(6);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AeroDesign {
    pub wing_enabled: bool,
    pub swan_neck_pylons: bool,
    pub wing_endplates_enabled: bool,
    pub wing_x: f32,
    pub wing_y: f32,
    pub wing_half_span: f32,
    pub wing_chord_scale: f32,
    pub wing_tilt_rad: f32,
    pub endplate_scale: f32,
    pub splitter_enabled: bool,
    pub splitter_overhang: f32,
    pub dive_planes_enabled: bool,
    pub side_skirts_enabled: bool,
    pub diffuser_enabled: bool,
    pub diffuser_strake_pairs: usize,
    pub quarter_intakes_enabled: bool,
    pub mirrors_enabled: bool,
    pub exhaust_tips_enabled: bool,
    pub exhaust_spacing: f32,
    pub exhaust_radius_scale: f32,
}

impl Default for AeroDesign {
    fn default() -> Self {
        Self {
            wing_enabled: true,
            swan_neck_pylons: true,
            wing_endplates_enabled: true,
            wing_x: -1.94,
            wing_y: 1.30,
            wing_half_span: 0.98,
            wing_chord_scale: 0.96,
            wing_tilt_rad: -0.14,
            endplate_scale: 0.90,
            splitter_enabled: true,
            splitter_overhang: 0.03,
            dive_planes_enabled: true,
            side_skirts_enabled: true,
            diffuser_enabled: true,
            diffuser_strake_pairs: 2,
            quarter_intakes_enabled: true,
            mirrors_enabled: true,
            exhaust_tips_enabled: true,
            exhaust_spacing: 0.085,
            exhaust_radius_scale: 1.0,
        }
    }
}

impl AeroDesign {
    fn sanitized(mut self) -> Self {
        let d = Self::default();
        self.wing_x = clamp_finite(self.wing_x, d.wing_x, -2.60, -1.40);
        self.wing_y = clamp_finite(self.wing_y, d.wing_y, 0.92, 1.85);
        self.wing_half_span = clamp_finite(self.wing_half_span, d.wing_half_span, 0.45, 1.30);
        self.wing_chord_scale = clamp_finite(self.wing_chord_scale, d.wing_chord_scale, 0.45, 1.80);
        self.wing_tilt_rad = clamp_finite(self.wing_tilt_rad, d.wing_tilt_rad, -0.45, 0.25);
        self.endplate_scale = clamp_finite(self.endplate_scale, d.endplate_scale, 0.45, 1.80);
        self.splitter_overhang =
            clamp_finite(self.splitter_overhang, d.splitter_overhang, -0.05, 0.25);
        self.diffuser_strake_pairs = self.diffuser_strake_pairs.min(5);
        self.exhaust_spacing = clamp_finite(self.exhaust_spacing, d.exhaust_spacing, 0.05, 0.65);
        self.exhaust_radius_scale =
            clamp_finite(self.exhaust_radius_scale, d.exhaust_radius_scale, 0.45, 2.0);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WheelDesign {
    pub radius: f32,
    pub front_width: f32,
    pub rear_width: f32,
    pub front_half_track: f32,
    pub rear_half_track: f32,
    pub spoke_pairs: usize,
    pub spoke_spread_rad: f32,
    pub spoke_half_width: f32,
    pub center_lock_scale: f32,
    pub rotor_radius: f32,
    pub calipers_enabled: bool,
}

impl Default for WheelDesign {
    fn default() -> Self {
        Self {
            radius: 0.34,
            front_width: 0.26,
            rear_width: 0.31,
            front_half_track: 0.90,
            rear_half_track: 0.95,
            spoke_pairs: 5,
            spoke_spread_rad: 0.22,
            spoke_half_width: 0.014,
            center_lock_scale: 1.0,
            rotor_radius: 0.178,
            calipers_enabled: true,
        }
    }
}

impl WheelDesign {
    fn sanitized(mut self) -> Self {
        let d = Self::default();
        self.radius = clamp_finite(self.radius, d.radius, 0.24, 0.50);
        self.front_width = clamp_finite(self.front_width, d.front_width, 0.14, 0.42);
        self.rear_width = clamp_finite(self.rear_width, d.rear_width, 0.14, 0.45);
        self.front_half_track = clamp_finite(self.front_half_track, d.front_half_track, 0.65, 1.20);
        self.rear_half_track = clamp_finite(self.rear_half_track, d.rear_half_track, 0.65, 1.25);
        self.spoke_pairs = self.spoke_pairs.clamp(3, 12);
        self.spoke_spread_rad = clamp_finite(self.spoke_spread_rad, d.spoke_spread_rad, 0.04, 0.45);
        self.spoke_half_width =
            clamp_finite(self.spoke_half_width, d.spoke_half_width, 0.005, 0.032);
        self.center_lock_scale =
            clamp_finite(self.center_lock_scale, d.center_lock_scale, 0.40, 2.0);
        self.rotor_radius = clamp_finite(
            self.rotor_radius,
            d.rotor_radius,
            0.10,
            (self.radius - 0.12).max(0.11),
        );
        self
    }
}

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
    fn sanitized(mut self) -> Self {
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
    fn sanitized(mut self) -> Self {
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
    fn sanitized(mut self) -> Self {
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
