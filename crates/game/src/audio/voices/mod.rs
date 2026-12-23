//! Audio voice submodules and shared per-frame white-noise pair.

pub(super) mod crowd;
pub(super) mod engine;
pub(super) mod events;
pub(super) mod surface;
pub(super) mod tires;

/// Per-frame decorrelated white noise pair drawn once in `RaceAudioSynth`.
#[derive(Clone, Copy)]
pub(super) struct FrameNoise {
    pub a: f32,
    pub b: f32,
}
