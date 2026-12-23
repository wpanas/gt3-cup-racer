//! Trackside prop asset, spawning, and physics-synchronization module.

mod assets;
mod spawn;
mod sync;

use std::collections::HashMap;

use bevy::prelude::*;
use sim::PropKind;

pub use assets::PropAssets;
pub use spawn::spawn_track_props;
pub use sync::sync_track_props_system;

/// Half-height of the planted brake-board metal post mesh (`1.50 / 2.0`).
pub(super) const POST_HALF_HEIGHT: f32 = 0.75;

#[derive(Component)]
pub struct TrackPropVisual {
    pub(crate) prop_id: u32,
}

#[derive(Component)]
pub struct TrackPropBaseVisual {
    pub(crate) prop_id: u32,
    pub(crate) kind: PropKind,
    pub(crate) spawn_pos: Vec3,
    pub(crate) spawn_yaw: f32,
}

#[derive(Component)]
pub struct DebrisChunkVisual {
    pub(crate) chunk_id: u32,
}

#[derive(Resource, Default)]
pub struct PropVisualState {
    pub(crate) chunk_entities: HashMap<u32, Entity>,
    pub(crate) last_generation: u32,
}
