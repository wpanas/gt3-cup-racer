//! Session run-state enums, events, and flying-start constants.

/// Distance (meters) before Start/Finish where a flying-start run-up begins (straightaway after final corner exit).
pub const FLYING_START_BACKOFF_M: f32 = 130.0;
/// Initial rolling speed (m/s, ~131 km/h) matching a real flying lap at 130 m before Start/Finish.
pub const FLYING_START_SPEED_MPS: f32 = 36.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunState {
    /// Car sits at the run-up position waiting for the player to press accelerate on initial launch.
    Ready,
    /// Rolling approach to Start/Finish before the timed lap begins.
    RunUp,
    /// Active timed lap(s).
    Racing,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SessionEvent {
    Started,
    CornerCut,
    CompletedLap(f32),
    NewBestLap(f32),
    InvalidatedLap(f32),
}
