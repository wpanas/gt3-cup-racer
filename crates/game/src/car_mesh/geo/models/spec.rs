//! Rust-only procedural car dimension specifications per car model.

#[derive(Debug, Clone)]
pub struct BodySpec {
    pub x_min: f32,
    pub x_max: f32,
    pub waist_half_width: f32,
    pub rear_haunch_flare: f32,
    pub nose_plan_pullback: f32,
    pub tail_plan_pullback: f32,
    pub beltline_height: f32,
    pub sill_height: f32,
    pub front_arch_radius: f32,
    pub rear_arch_radius: f32,
    pub wheel_center_y: f32,
    pub arch_lips_enabled: bool,
}

#[derive(Debug, Clone)]
pub struct CabinSpec {
    pub height_scale: f32,
    pub width_scale: f32,
    pub x_offset: f32,
    pub roof_stripe_enabled: bool,
    pub roof_stripe_half_width: f32,
}

#[derive(Debug, Clone)]
pub struct AeroSpec {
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

#[derive(Debug, Clone)]
pub struct WheelSpec {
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

#[derive(Debug, Clone)]
pub struct CarModelSpec {
    pub body: BodySpec,
    pub cabin: CabinSpec,
    pub aero: AeroSpec,
    pub wheels: WheelSpec,
}

impl CarModelSpec {
    /// Returns the procedural dimension specification for `ElenaGt3Cup`.
    pub fn elena_gt3_cup() -> Self {
        Self {
            body: BodySpec {
                x_min: -1.96,
                x_max: 2.14,
                waist_half_width: 0.94,
                rear_haunch_flare: 0.10,
                nose_plan_pullback: 0.18,
                tail_plan_pullback: 0.20,
                beltline_height: 0.77,
                sill_height: 0.13,
                front_arch_radius: 0.38,
                rear_arch_radius: 0.39,
                wheel_center_y: 0.34,
                arch_lips_enabled: true,
            },
            cabin: CabinSpec {
                height_scale: 1.0,
                width_scale: 1.0,
                x_offset: 0.0,
                roof_stripe_enabled: true,
                roof_stripe_half_width: 0.145,
            },
            aero: AeroSpec {
                wing_enabled: true,
                swan_neck_pylons: true,
                wing_endplates_enabled: true,
                wing_x: -1.90,
                wing_y: 1.24,
                wing_half_span: 0.94,
                wing_chord_scale: 0.96,
                wing_tilt_rad: -0.14,
                endplate_scale: 0.90,
                splitter_enabled: true,
                splitter_overhang: 0.03,
                dive_planes_enabled: true,
                side_skirts_enabled: true,
                diffuser_enabled: true,
                diffuser_strake_pairs: 2,
                quarter_intakes_enabled: false,
                mirrors_enabled: true,
                exhaust_tips_enabled: true,
                exhaust_spacing: 0.42,
                exhaust_radius_scale: 1.0,
            },
            wheels: WheelSpec {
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
            },
        }
    }
}
