//! Stuttgart Cup Ring circuit definition.

use glam::Vec2;

use super::super::{Track, spline::TrackControlPoint};

/// Initial rolling speed (m/s, ~131 km/h) matching a real flying lap 130 m before Start/Finish.
const FLYING_START_SPEED_MPS: f32 = 36.5;

/// Builds the Stuttgart Cup Ring: a flowing ~1.3 km GT circuit with a fast sweeper,
/// uphill T1 climb, downhill T3 braking, cresting Stuttgart Esses, and banked T9 sweeper.
pub fn build() -> Track {
    let control_points = [
        // (x, z, elevation_m, bank_deg; negative bank = right-turn inward banking)
        (0.0, -120.0, 0.0, 0.0),     // Start/Finish straight
        (105.0, -120.0, 1.0, 0.0),   // End of main straight
        (182.0, -106.0, 6.5, -4.5),  // T1 Nordkurve entry (uphill + banked)
        (218.0, -52.0, 12.5, -5.0),  // T1 exit
        (192.0, 12.0, 15.5, -1.0),   // Short chute crest
        (162.0, 62.0, 13.5, 1.5),    // T2 infield flick
        (202.0, 102.0, 7.0, -2.5),   // T3 Spitzkehre hairpin entry (downhill braking)
        (186.0, 146.0, 4.0, -3.5),   // T3 Spitzkehre hairpin exit (compression)
        (124.0, 150.0, 5.5, 0.0),    // Hairpin straightaway
        (62.0, 114.0, 11.0, -2.0),   // T4 Esses right
        (2.0, 66.0, 14.0, -2.0),     // T5 Esses left crest (subtle crest + slight off-camber)
        (-64.0, 96.0, 9.0, 2.5),     // T6 Esses exit (downhill drop)
        (-142.0, 118.0, 7.5, 0.0),   // Back straight entry
        (-204.0, 80.0, 10.5, -2.5),  // T7 GT chicane entry
        (-188.0, 22.0, 8.5, 2.0),    // T8 GT chicane apex
        (-214.0, -44.0, 4.5, -4.5),  // T9 Sachs sweeper entry
        (-176.0, -104.0, 1.2, -5.5), // T9 Sachs sweeper exit (positively banked)
        (-98.0, -120.0, 0.0, 0.0),   // Straight lead-in
    ];
    let pts: Vec<TrackControlPoint> = control_points
        .iter()
        .map(|&(x, z, elev, bank_deg)| TrackControlPoint {
            pos: Vec2::new(x, z),
            elevation: elev,
            bank: (bank_deg as f32).to_radians(),
        })
        .collect();

    Track::from_closed_catmull_rom(
        "stuttgart_cup_ring",
        "Stuttgart Cup Ring",
        "STUTTGART CUP  GT3",
        &pts,
        7.2,
        560,
    )
    .with_flying_start_speed_mps(FLYING_START_SPEED_MPS)
}
