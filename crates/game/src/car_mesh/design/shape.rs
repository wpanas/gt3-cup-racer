//! Body, cabin, aero, and wheel dimension schemas for `CarDesign`.

use serde::{Deserialize, Serialize};

use super::clamp_finite;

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
    pub(super) fn sanitized(mut self) -> Self {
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
    pub(super) fn sanitized(mut self) -> Self {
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
    pub(super) fn sanitized(mut self) -> Self {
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
    pub(super) fn sanitized(mut self) -> Self {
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
