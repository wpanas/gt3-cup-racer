//! `Bevy` ECS marker and state components for player and ghost car entities.

use bevy::prelude::*;

#[derive(Component)]
pub struct PlayerCarRoot;

#[derive(Component)]
pub struct CarBodyTilt;

#[derive(Component)]
pub struct FrontWheelPivot {
    pub base_yaw: f32,
}

#[derive(Component, Default)]
pub struct WheelSpin {
    pub angle: f32,
}

#[derive(Component)]
pub struct BrakeLightMaterial {
    pub handle: Handle<StandardMaterial>,
    pub last_braking: bool,
    pub off_base: Color,
    pub off_emissive: LinearRgba,
    pub on_base: Color,
    pub on_emissive: LinearRgba,
    pub glow_intensity: f32,
    pub wheel_radius: f32,
    pub last_gear: u8,
    pub last_throttle: f32,
    pub flame_timer: f32,
}

/// Twin HDR emissive exhaust backfire flame cones.
#[derive(Component)]
pub struct ExhaustFlame;

/// Red point light behind the car that washes the road in red while braking.
#[derive(Component)]
pub struct BrakeGlowLight;

/// Soft additive ground glow behind each tail light so braking reads clearly from top-down views.
#[derive(Component)]
pub struct BrakeGlowDecal;

/// Forward-facing spotlight for each Le Mans-style headlight.
#[derive(Component)]
pub struct HeadlightSpotLight;

/// Soft additive ground-hugging light cone ahead of each headlight.
#[derive(Component)]
pub struct HeadlightBeamDecal;

#[derive(Component)]
pub struct GhostCarRoot;

#[derive(Component)]
pub struct GhostCarTilt;
