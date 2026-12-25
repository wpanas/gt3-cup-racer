//! Generic flat proving-ground circuit reserved for automated visual regression testing.

use glam::Vec2;

use super::super::{Track, spline::TrackControlPoint};

/// Initial rolling speed (m/s, ~131 km/h) matching a flying lap run-up.
const FLYING_START_SPEED_MPS: f32 = 36.5;

/// Builds the Proving Ground: a compact, flat ~740 m rounded-rectangle loop with a
/// straight into a standard right-hand Turn 1 featuring an inside curb, outer gravel trap,
/// reachable barrier, braking boards, and apex bollards.
pub fn build() -> Track {
    let control_points = [
        // Main straight along z = -90.0 heading +X
        (0.0, -90.0),
        (55.0, -90.0),
        (110.0, -90.0),
        // Right-hand Turn 1 (x = 110..158, z = -90..+90; radius ~48 m -> |k| ~ 0.021)
        (144.0, -76.0),
        (160.0, -35.0),
        (160.0, 35.0),
        (144.0, 76.0),
        // Back straight along z = +90.0 heading -X
        (110.0, 90.0),
        (55.0, 90.0),
        (0.0, 90.0),
        (-55.0, 90.0),
        (-110.0, 90.0),
        // Right-hand Turn 2 (x = -110..-160, z = +90..-90)
        (-144.0, 76.0),
        (-160.0, 35.0),
        (-160.0, -35.0),
        (-144.0, -76.0),
        // Straight lead-in
        (-110.0, -90.0),
        (-55.0, -90.0),
    ];

    let pts: Vec<TrackControlPoint> = control_points
        .iter()
        .map(|&(x, z)| TrackControlPoint {
            pos: Vec2::new(x, z),
            elevation: 0.0,
            bank: 0.0,
        })
        .collect();

    Track::from_closed_catmull_rom(
        "proving_ground",
        "Proving Ground",
        "PROVING GROUND  TEST",
        &pts,
        7.2,
        340,
    )
    .with_flying_start_speed_mps(FLYING_START_SPEED_MPS)
}
