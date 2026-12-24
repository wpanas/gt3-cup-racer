//! Pure-Rust deterministic racing simulation crate (`sim`) with zero rendering dependencies.

#![warn(
    clippy::expect_used,
    clippy::too_many_arguments,
    clippy::type_complexity,
    clippy::needless_pass_by_value
)]

pub mod bot;
pub mod car;
pub mod ghost;
pub mod handling;
pub mod presets;
pub mod props;
pub mod session;
pub mod track;

pub use bot::{BotDriver, BotTelemetry};
pub use car::{CarInput, CarParams, CarState, step_car};
pub use ghost::{GhostRecording, GhostSample};
pub use presets::{HandlingPreset, HandlingPresetCollection};
pub use props::{
    DebrisChunk, DebrisKind, PropImpactEvent, PropKind, PropState, PropWorld, TrackProp,
};
pub use session::{GameSession, RunState, SessionEvent};
pub use track::{
    AtmospherePreset, SurfaceType, Track, TrackCatalog, TrackId, TrackMeta, TrackProjection,
    TrackSample,
};
