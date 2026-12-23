//! Circuit Zandvoort definition.

use glam::Vec2;

use super::super::{Track, spline::TrackControlPoint};

/// Initial rolling speed (m/s, ~142 km/h) matching a real flying lap 130 m before Start/Finish.
const FLYING_START_SPEED_MPS: f32 = 39.5;

/// Builds Circuit Zandvoort: a compact GT3 Cup scale (~2.0 km) coastal dune circuit.
pub fn build() -> Track {
    let control_points = [
        // (x, z, elevation_m, bank_deg; negative bank = right-turn inward banking)
        (0.0, -160.0, 0.0, 0.0),      // Start/Finish line (heading +X)
        (75.0, -160.0, 0.0, 0.0),     // End of main straight
        (135.0, -160.0, 0.5, -1.0),   // T1 Tarzanbocht braking zone
        (200.0, -145.0, 1.5, -4.0),   // T1 Tarzanbocht entry
        (230.0, -98.0, 2.0, -4.5),    // T1 Tarzanbocht apex (180 deg right)
        (195.0, -52.0, 2.5, -3.5),    // T1 Tarzanbocht exit
        (135.0, -68.0, 3.0, -2.5),    // T2 Gerlachbocht right kink
        (82.0, -52.0, 3.5, 0.0),      // T2 Gerlachbocht left sweep
        (35.0, -12.0, 5.0, -11.0),    // T3 Hugenholtzbocht entry
        (25.0, 40.0, 7.5, -15.0),     // T3 Hugenholtzbocht banked apex
        (85.0, 76.0, 10.0, -12.0),    // T3 Hugenholtzbocht exit
        (145.0, 88.0, 14.5, -5.0),    // T4-T5 Hunserug uphill climb
        (195.0, 112.0, 17.0, -2.0),   // T6 Hunserug crest (~17.0 m)
        (248.0, 148.0, 15.5, -5.5),   // T7 Scheivlak downhill entry
        (262.0, 202.0, 11.5, -6.5),   // T7 Scheivlak apex
        (228.0, 245.0, 8.5, -5.0),    // T7 Scheivlak exit
        (170.0, 252.0, 7.5, -2.0),    // Back straight into Masters
        (115.0, 232.0, 8.5, -3.0),    // T8 Masters right
        (60.0, 252.0, 10.5, 2.5),     // T9 Marlboro left
        (5.0, 226.0, 8.0, -2.5),      // T10 Renault dune esse
        (-45.0, 236.0, 6.0, 1.5),     // Chicane approach
        (-105.0, 206.0, 4.5, -3.0),   // T11 Hans Ernst Chicane right
        (-165.0, 222.0, 4.0, 2.5),    // T12 Hans Ernst Chicane left
        (-220.0, 184.0, 3.5, 0.0),    // Chicane exit
        (-245.0, 125.0, 3.0, -4.5),   // T13 Kumhobocht entry
        (-255.0, 45.0, 2.5, -6.0),    // T13 Kumhobocht exit
        (-255.0, -50.0, 2.0, -14.0),  // T14 Arie Luyendykbocht entry
        (-225.0, -125.0, 1.0, -15.0), // T14 Arie Luyendykbocht banked apex
        (-175.0, -155.0, 0.2, -7.0),  // T14 Arie Luyendykbocht exit
        (-115.0, -160.0, 0.0, 0.0),   // Main straight entry (flying start)
        (-60.0, -160.0, 0.0, 0.0),    // Grid / straight lead-in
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
        "zandvoort",
        "Circuit Zandvoort",
        "ZANDVOORT  GT3",
        &pts,
        7.2,
        760,
    )
    .with_flying_start_speed_mps(FLYING_START_SPEED_MPS)
}
