//! Weather and time-of-day atmosphere presets, profiles, and active state resource.

mod profiles;
pub mod sky;

use bevy::prelude::*;
use sim::AtmospherePreset;

pub use profiles::{
    AsphaltSurfaceProfile, AsphaltTextureKind, AtmosphereProfile, SkyProfile, TireVfxMode,
};

/// Active atmosphere preset resource driving lighting, sky, IBL, shaders, VFX, and audio.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ActiveAtmosphere(pub AtmospherePreset);

impl ActiveAtmosphere {
    /// Resolves the full [`AtmosphereProfile`] for the active preset.
    #[must_use]
    pub fn profile(self) -> AtmosphereProfile {
        AtmosphereProfile::for_preset(self.0)
    }
}
