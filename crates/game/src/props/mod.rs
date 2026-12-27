//! Trackside prop asset, spawning, and physics-synchronization module.

mod assets;
mod batch;
mod spawn;
mod sync;

use bevy::prelude::*;
use sim::PropState;

pub use assets::PropAssets;
use batch::PropMeshBatch;
pub use spawn::spawn_track_props;
pub use sync::sync_track_props_system;

/// Half-height of the planted brake-board metal post mesh (`1.50 / 2.0`).
pub(super) const POST_HALF_HEIGHT: f32 = 0.75;

pub(super) const STRIPE_OFFSETS_50M: &[f32] = &[0.20];
pub(super) const STRIPE_OFFSETS_100M: &[f32] = &[0.24, 0.0];
pub(super) const STRIPE_OFFSETS_150M: &[f32] = &[0.26, 0.04, -0.18];

pub(super) const BOLLARD_BASE_Y_OFFSET: f32 = 0.04;
pub(super) const BOLLARD_RING_Y_OFFSET: f32 = 0.14;
pub(super) const CONE_RING_Y_OFFSET: f32 = 0.02;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct PostSig {
    pub(super) prop_id: u32,
    pub(super) broken: bool,
    pub(super) lean_bits: u32,
    pub(super) dir_x_bits: u32,
    pub(super) dir_y_bits: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct PropBodySig {
    pub(super) prop_id: u32,
    pub(super) broken: bool,
    pub(super) pos_bits: [u32; 3],
    pub(super) rot_bits: [u32; 4],
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct DebrisSig {
    pub(super) id: u32,
    pub(super) kind_tag: u8,
    pub(super) pos_bits: [u32; 3],
    pub(super) rot_bits: [u32; 4],
    pub(super) scale_bits: u32,
}

impl PropBodySig {
    pub(super) fn from_prop(id: u32, state: PropState, pos: Vec3, rot: Quat) -> Self {
        Self {
            prop_id: id,
            broken: state == PropState::Broken,
            pos_bits: pos.to_array().map(f32::to_bits),
            rot_bits: rot.to_array().map(f32::to_bits),
        }
    }
}

/// Batched mesh entities and dirty-tracking snapshots for trackside props and debris.
#[derive(Resource, Default)]
pub struct PropVisualState {
    pub(crate) posts_batch: Option<PropMeshBatch>,
    pub(crate) boards_batch: Option<PropMeshBatch>,
    pub(crate) board_stripes_batch: Option<PropMeshBatch>,
    pub(crate) bollard_bodies_batch: Option<PropMeshBatch>,
    pub(crate) bollard_rings_batch: Option<PropMeshBatch>,
    pub(crate) debris_board_batch: Option<PropMeshBatch>,
    pub(crate) debris_stripe_batch: Option<PropMeshBatch>,
    pub(crate) debris_orange_batch: Option<PropMeshBatch>,
    pub(crate) last_posts_sig: Vec<PostSig>,
    pub(crate) last_boards_sig: Vec<PropBodySig>,
    pub(crate) last_bollards_sig: Vec<PropBodySig>,
    pub(crate) last_debris_board_sig: Vec<DebrisSig>,
    pub(crate) last_debris_stripe_sig: Vec<DebrisSig>,
    pub(crate) last_debris_orange_sig: Vec<DebrisSig>,
    pub(crate) scratch_posts_sig: Vec<PostSig>,
    pub(crate) scratch_boards_sig: Vec<PropBodySig>,
    pub(crate) scratch_bollards_sig: Vec<PropBodySig>,
    pub(crate) scratch_debris_board_sig: Vec<DebrisSig>,
    pub(crate) scratch_debris_stripe_sig: Vec<DebrisSig>,
    pub(crate) scratch_debris_orange_sig: Vec<DebrisSig>,
    pub(crate) last_generation: u32,
}

pub(super) fn brake_board_stripe_offsets(variant: u8) -> &'static [f32] {
    match variant {
        0 => STRIPE_OFFSETS_50M,
        1 => STRIPE_OFFSETS_100M,
        _ => STRIPE_OFFSETS_150M,
    }
}
