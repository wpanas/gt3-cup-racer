//! Command-line argument parsing and help output for `car_studio`.

use std::f32::consts::{FRAC_PI_2, PI};
use std::path::PathBuf;

use bevy::prelude::Vec3;
use game::car_mesh::CarModelId;
use sim::TrackId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StudioAngle {
    Front34,
    Rear34,
    Side,
    Front,
    Rear,
    Top,
}

impl StudioAngle {
    pub(crate) const ALL: [Self; 6] = [
        Self::Front34,
        Self::Rear34,
        Self::Side,
        Self::Front,
        Self::Rear,
        Self::Top,
    ];

    pub(crate) fn parse(s: &str) -> Result<Self, String> {
        match s.to_ascii_lowercase().as_str() {
            "front34" | "front-34" | "1" => Ok(Self::Front34),
            "rear34" | "rear-34" | "2" => Ok(Self::Rear34),
            "side" | "3" => Ok(Self::Side),
            "front" | "4" => Ok(Self::Front),
            "rear" | "5" => Ok(Self::Rear),
            "top" | "6" => Ok(Self::Top),
            other => Err(format!(
                "Unknown --angle '{other}'. Expected one of: front34, rear34, side, front, rear, top"
            )),
        }
    }

    pub(crate) fn cli_name(self) -> &'static str {
        match self {
            Self::Front34 => "front34",
            Self::Rear34 => "rear34",
            Self::Side => "side",
            Self::Front => "front",
            Self::Rear => "rear",
            Self::Top => "top",
        }
    }

    pub(crate) fn badge_label(self, braking: bool) -> &'static str {
        match self {
            Self::Front34 => "1 FRONT 3/4",
            Self::Rear34 => "2 REAR 3/4",
            Self::Side => "3 SIDE",
            Self::Front => "4 FRONT",
            Self::Rear => {
                if braking {
                    "5 REAR [BRAKE]"
                } else {
                    "5 REAR"
                }
            }
            Self::Top => "6 TOP",
        }
    }

    pub(crate) fn hud_name(self) -> &'static str {
        match self {
            Self::Front34 => "1: Front 3/4",
            Self::Rear34 => "2: Rear 3/4",
            Self::Side => "3: Side",
            Self::Front => "4: Front",
            Self::Rear => "5: Rear",
            Self::Top => "6: Top",
        }
    }

    pub(crate) fn params(self) -> (f32, f32, f32, Vec3, bool) {
        // (yaw_rad, pitch_rad, distance_m, car_local_target, is_top)
        match self {
            Self::Front34 => (0.62, 0.24, 5.8, Vec3::new(0.05, 0.58, 0.0), false),
            Self::Rear34 => (PI - 0.62, 0.25, 6.0, Vec3::new(-0.05, 0.64, 0.0), false),
            Self::Side => (FRAC_PI_2, 0.06, 6.1, Vec3::new(0.0, 0.58, 0.0), false),
            Self::Front => (0.0, 0.13, 5.0, Vec3::new(0.0, 0.54, 0.0), false),
            Self::Rear => (PI, 0.15, 5.1, Vec3::new(0.0, 0.60, 0.0), false),
            Self::Top => (FRAC_PI_2, 1.565, 6.0, Vec3::new(0.05, 0.50, 0.0), true),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BrakeOverride {
    Auto,
    On,
    Off,
}

impl BrakeOverride {
    pub(crate) fn parse(s: &str) -> Result<Self, String> {
        match s.to_ascii_lowercase().as_str() {
            "auto" => Ok(Self::Auto),
            "on" => Ok(Self::On),
            "off" => Ok(Self::Off),
            other => Err(format!(
                "Unknown --brakes '{other}'. Expected one of: auto, on, off"
            )),
        }
    }

    pub(crate) fn resolve(self, angle: StudioAngle) -> bool {
        match self {
            Self::Auto => angle == StudioAngle::Rear,
            Self::On => true,
            Self::Off => false,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct CliConfig {
    pub(crate) snapshot: bool,
    pub(crate) track_id: TrackId,
    pub(crate) car_model: Option<CarModelId>,
    pub(crate) spec: Option<PathBuf>,
    pub(crate) angle: Option<StudioAngle>,
    pub(crate) brakes: BrakeOverride,
    pub(crate) steer_deg: Option<f32>,
    pub(crate) width: Option<u32>,
    pub(crate) height: Option<u32>,
    pub(crate) out: Option<PathBuf>,
}

fn print_help() {
    println!(
        "Usage: car-studio [OPTIONS]

Interactive live-reloading car design studio & headless PNG contact-sheet renderer.

Options:
  --snapshot          Run headless PNG capture and exit (implied by --angle)
  --track <id>        Circuit id or name (default: stuttgart_cup_ring)
  --car <id>          Car model id: elena_gt3_cup | brenner_gt3_cup
  --spec <path>       Load custom CarDesign JSON instead of assets/car_design.json
  --angle <name>      Single angle PNG: front34 | rear34 | side | front | rear | top
  --brakes <mode>     auto | on | off (default: auto; turns on for 'rear' angle)
  --steer <deg>       Front wheel steer angle in degrees (default: +14 on front34)
  --width <px>        Tile or image width (default: 640 sheet tile / 1280 single)
  --height <px>       Tile or image height (default: 360 sheet tile / 720 single)
  --out <path>        Output PNG path (default: proofs/car_sheet.png or proofs/car_<angle>.png)
  -h, --help          Show this help message"
    );
}

pub(crate) fn parse_args() -> Result<Option<CliConfig>, String> {
    parse_args_from(std::env::args().skip(1))
}

pub(crate) fn parse_args_from(
    args: impl IntoIterator<Item = String>,
) -> Result<Option<CliConfig>, String> {
    let mut cfg = CliConfig {
        snapshot: false,
        track_id: TrackId::StuttgartCupRing,
        car_model: None,
        spec: None,
        angle: None,
        brakes: BrakeOverride::Auto,
        steer_deg: None,
        width: None,
        height: None,
        out: None,
    };

    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print_help();
                return Ok(None);
            }
            "--snapshot" => cfg.snapshot = true,
            "--track" => {
                let v = iter.next().ok_or("Missing value for --track")?;
                cfg.track_id = TrackId::parse_including_test(&v).ok_or_else(|| {
                    let available: Vec<&str> =
                        TrackId::ALL_INCLUDING_TEST.iter().map(|t| t.id()).collect();
                    format!("Unknown --track '{v}'. Available: {}", available.join(", "))
                })?;
            }
            "--car" => {
                let v = iter.next().ok_or("Missing value for --car")?;
                cfg.car_model = Some(CarModelId::parse(&v).ok_or_else(|| {
                    let available: Vec<&str> = CarModelId::ALL.iter().map(|c| c.id_str()).collect();
                    format!("Unknown --car '{v}'. Available: {}", available.join(", "))
                })?);
            }
            "--spec" => {
                let v = iter.next().ok_or("Missing value for --spec")?;
                cfg.spec = Some(PathBuf::from(v));
            }
            "--angle" => {
                let v = iter.next().ok_or("Missing value for --angle")?;
                cfg.angle = Some(StudioAngle::parse(&v)?);
                cfg.snapshot = true;
            }
            "--brakes" => {
                let v = iter.next().ok_or("Missing value for --brakes")?;
                cfg.brakes = BrakeOverride::parse(&v)?;
            }
            "--steer" => {
                let v = iter.next().ok_or("Missing value for --steer")?;
                let deg = v
                    .parse::<f32>()
                    .map_err(|_| format!("Invalid --steer '{v}'"))?
                    .clamp(-35.0, 35.0);
                cfg.steer_deg = Some(deg);
            }
            "--width" => {
                let v = iter.next().ok_or("Missing value for --width")?;
                let w = v
                    .parse::<u32>()
                    .map_err(|_| format!("Invalid --width '{v}'"))?;
                cfg.width = Some(w);
            }
            "--height" => {
                let v = iter.next().ok_or("Missing value for --height")?;
                let h = v
                    .parse::<u32>()
                    .map_err(|_| format!("Invalid --height '{v}'"))?;
                cfg.height = Some(h);
            }
            "--out" => {
                let v = iter.next().ok_or("Missing value for --out")?;
                cfg.out = Some(PathBuf::from(v));
            }
            other => return Err(format!("Unknown argument '{other}'")),
        }
    }
    Ok(Some(cfg))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn parse_angle_accepts_names_and_numbers() {
        assert_eq!(StudioAngle::parse("front34"), Ok(StudioAngle::Front34));
        assert_eq!(StudioAngle::parse("front-34"), Ok(StudioAngle::Front34));
        assert_eq!(StudioAngle::parse("1"), Ok(StudioAngle::Front34));
        assert_eq!(StudioAngle::parse("REAR-34"), Ok(StudioAngle::Rear34));
        assert_eq!(StudioAngle::parse("3"), Ok(StudioAngle::Side));
        assert_eq!(StudioAngle::parse("front"), Ok(StudioAngle::Front));
        assert_eq!(StudioAngle::parse("rear"), Ok(StudioAngle::Rear));
        assert_eq!(StudioAngle::parse("top"), Ok(StudioAngle::Top));
        assert!(StudioAngle::parse("under").is_err());
    }

    #[test]
    fn brake_override_resolves_auto_only_for_rear() {
        assert!(BrakeOverride::Auto.resolve(StudioAngle::Rear));
        assert!(!BrakeOverride::Auto.resolve(StudioAngle::Front34));
        assert!(BrakeOverride::On.resolve(StudioAngle::Front));
        assert!(!BrakeOverride::Off.resolve(StudioAngle::Rear));
    }

    #[test]
    fn angle_flag_implies_snapshot_and_clamps_steer() {
        let cfg = parse_args_from(args(&[
            "--angle", "rear34", "--brakes", "on", "--steer", "90", "--width", "800", "--height",
            "600",
        ]))
        .expect("args should parse")
        .expect("not help");
        assert!(cfg.snapshot);
        assert_eq!(cfg.track_id, TrackId::StuttgartCupRing);
        assert_eq!(cfg.angle, Some(StudioAngle::Rear34));
        assert_eq!(cfg.brakes, BrakeOverride::On);
        assert_eq!(cfg.steer_deg, Some(35.0));
        assert_eq!(cfg.width, Some(800));
        assert_eq!(cfg.height, Some(600));
    }

    #[test]
    fn track_flag_accepts_proving_ground_and_rejects_unknown() {
        let cfg = parse_args_from(args(&["--track", "proving_ground"]))
            .expect("args should parse")
            .expect("not help");
        assert_eq!(cfg.track_id, TrackId::ProvingGround);
        assert!(parse_args_from(args(&["--track", "unknown"])).is_err());
    }

    #[test]
    fn help_flag_returns_none() {
        assert!(parse_args_from(args(&["--help"])).unwrap().is_none());
        assert!(parse_args_from(args(&["-h"])).unwrap().is_none());
    }

    #[test]
    fn unknown_and_missing_arguments_error() {
        assert!(parse_args_from(args(&["--bogus"])).is_err());
        assert!(parse_args_from(args(&["--spec"])).is_err());
        assert!(parse_args_from(args(&["--steer", "abc"])).is_err());
    }
}
