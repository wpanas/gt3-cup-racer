//! Command-line argument parsing, scenario selection, and help text for `record_proof`.

use std::path::PathBuf;

use game::{camera::CameraPreset, car_mesh::CarModelId};
use sim::{AtmospherePreset, CarParams, HandlingPresetCollection, TrackId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scenario {
    Race,
    Oversteer,
    GhostFinish,
    Showcase,
    WallImpact,
    OffTrack,
    CurbCut,
    Debris,
    Loading,
    Pause,
    PauseTracks,
    PauseCars,
    Aerial,
}

impl Scenario {
    pub(crate) fn parse(s: &str) -> Result<Self, String> {
        match s {
            "race" => Ok(Self::Race),
            "oversteer" => Ok(Self::Oversteer),
            "ghost-finish" => Ok(Self::GhostFinish),
            "showcase" => Ok(Self::Showcase),
            "wall-impact" => Ok(Self::WallImpact),
            "off-track" => Ok(Self::OffTrack),
            "curb-cut" => Ok(Self::CurbCut),
            "debris" => Ok(Self::Debris),
            "loading" => Ok(Self::Loading),
            "pause" => Ok(Self::Pause),
            "pause-tracks" => Ok(Self::PauseTracks),
            "pause-cars" => Ok(Self::PauseCars),
            "aerial" => Ok(Self::Aerial),
            other => Err(format!(
                "Unknown scenario '{other}'. Expected one of: race, oversteer, ghost-finish, showcase, wall-impact, off-track, curb-cut, debris, loading, pause, pause-tracks, pause-cars, aerial"
            )),
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Race => "race",
            Self::Oversteer => "oversteer",
            Self::GhostFinish => "ghost-finish",
            Self::Showcase => "showcase",
            Self::WallImpact => "wall-impact",
            Self::OffTrack => "off-track",
            Self::CurbCut => "curb-cut",
            Self::Debris => "debris",
            Self::Loading => "loading",
            Self::Pause => "pause",
            Self::PauseTracks => "pause-tracks",
            Self::PauseCars => "pause-cars",
            Self::Aerial => "aerial",
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct CliConfig {
    pub(crate) scenario: Scenario,
    pub(crate) track_id: TrackId,
    pub(crate) car_model: CarModelId,
    pub(crate) atmosphere: AtmospherePreset,
    pub(crate) duration: f32,
    pub(crate) skip: f32,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) fps: u32,
    pub(crate) out: PathBuf,
    pub(crate) poster: Option<PathBuf>,
    pub(crate) poster_only: bool,
    pub(crate) no_ghost: bool,
    pub(crate) audio: bool,
    pub(crate) camera_preset: CameraPreset,
    #[cfg(feature = "dev-tools")]
    pub(crate) preset_id: String,
    pub(crate) preset_params: CarParams,
}

fn print_help() {
    println!(
        "Usage: record-proof [OPTIONS]

Headless max-720p video proof recorder for GT3 Cup Racer.

Options:
  --scenario <name>   race | oversteer | ghost-finish | showcase | wall-impact | off-track | curb-cut | debris | loading | pause | pause-tracks | pause-cars | aerial (default: race)
  --track <id>        Circuit id or name (default: stuttgart_cup_ring)
  --car <id>          Car model id: elena_gt3_cup | brenner_gt3_cup (default: elena_gt3_cup)
  --atmosphere <id>   night_rain | golden_morning | test_neutral (default: track default)
  --duration <secs>   Capture duration in seconds, 0.1..=180 (default: 10.0)
  --skip <secs>       Fast-forward simulation seconds before recording (default: 0.0)
  --width <px>        Video width, clamped 320..=1280 and even (default: 1280)
  --height <px>       Video height, clamped 180..=720 and even (default: 720)
  --fps <n>           Frame rate, 10..=60 (default: 30)
  --out <path>        Output MP4 path (default: proofs/proof_<scenario>.mp4)
  --poster <path>     Optional PNG path to save midpoint frame
  --poster-only       Render and save only the --poster PNG (skip MP4 and audio)
  --camera <preset>   wide | overview | close (default: wide)
  --preset <id|name>  Handling preset id or name (default: stock)
  --no-ghost          Disable pre-seeded ghost car in 'race' scenario
  --no-audio          Disable offline procedural audio track in MP4
  -h, --help          Show this help message"
    );
}

struct RawArgs {
    scenario: Scenario,
    track_id: TrackId,
    car_model: CarModelId,
    atmosphere: Option<AtmospherePreset>,
    duration: f32,
    skip: f32,
    width: u32,
    height: u32,
    fps: u32,
    out: Option<PathBuf>,
    poster: Option<PathBuf>,
    poster_only: bool,
    no_ghost: bool,
    audio: bool,
    camera_preset: CameraPreset,
    preset_query: String,
}

impl Default for RawArgs {
    fn default() -> Self {
        Self {
            scenario: Scenario::Race,
            track_id: TrackId::StuttgartCupRing,
            car_model: CarModelId::default(),
            atmosphere: None,
            duration: 10.0,
            skip: 0.0,
            width: 1280,
            height: 720,
            fps: 30,
            out: None,
            poster: None,
            poster_only: false,
            no_ghost: false,
            audio: true,
            camera_preset: CameraPreset::Wide,
            preset_query: "stock".to_string(),
        }
    }
}

fn next_arg_value(iter: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    iter.next()
        .ok_or_else(|| format!("Missing value for {flag}"))
}

fn parse_f32_arg(iter: &mut impl Iterator<Item = String>, flag: &str) -> Result<f32, String> {
    let val = next_arg_value(iter, flag)?;
    val.parse::<f32>()
        .map_err(|_| format!("Invalid {flag} '{val}'"))
}

fn parse_u32_arg(iter: &mut impl Iterator<Item = String>, flag: &str) -> Result<u32, String> {
    let val = next_arg_value(iter, flag)?;
    val.parse::<u32>()
        .map_err(|_| format!("Invalid {flag} '{val}'"))
}

impl RawArgs {
    fn apply_flag(
        &mut self,
        flag: &str,
        iter: &mut impl Iterator<Item = String>,
    ) -> Result<bool, String> {
        match flag {
            "-h" | "--help" => {
                print_help();
                return Ok(true);
            }
            "--scenario" => {
                self.scenario = Scenario::parse(&next_arg_value(iter, flag)?)?;
            }
            "--track" => {
                let val = next_arg_value(iter, flag)?;
                self.track_id = TrackId::parse_including_test(&val).ok_or_else(|| {
                    let available: Vec<&str> =
                        TrackId::ALL_INCLUDING_TEST.iter().map(|t| t.id()).collect();
                    format!(
                        "Unknown --track '{val}'. Available: {}",
                        available.join(", ")
                    )
                })?;
            }
            "--car" => {
                let val = next_arg_value(iter, flag)?;
                self.car_model = CarModelId::parse(&val).ok_or_else(|| {
                    let available: Vec<&str> = CarModelId::ALL.iter().map(|c| c.id_str()).collect();
                    format!("Unknown --car '{val}'. Available: {}", available.join(", "))
                })?;
            }
            "--atmosphere" => {
                let val = next_arg_value(iter, flag)?;
                let parsed = AtmospherePreset::parse_including_test(&val).ok_or_else(|| {
                    let available: Vec<&str> = AtmospherePreset::ALL_INCLUDING_TEST
                        .iter()
                        .map(|p| p.id())
                        .collect();
                    format!(
                        "Unknown --atmosphere '{val}'. Available: {}",
                        available.join(", ")
                    )
                })?;
                self.atmosphere = Some(parsed);
            }
            "--duration" => {
                self.duration = parse_f32_arg(iter, flag)?.clamp(0.1, 180.0);
            }
            "--skip" => {
                self.skip = parse_f32_arg(iter, flag)?.max(0.0);
            }
            "--width" => {
                self.width = parse_u32_arg(iter, flag)?.clamp(320, 1280) & !1;
            }
            "--height" => {
                self.height = parse_u32_arg(iter, flag)?.clamp(180, 720) & !1;
            }
            "--fps" => {
                self.fps = parse_u32_arg(iter, flag)?.clamp(10, 60);
            }
            "--out" => {
                self.out = Some(PathBuf::from(next_arg_value(iter, flag)?));
            }
            "--poster" => {
                self.poster = Some(PathBuf::from(next_arg_value(iter, flag)?));
            }
            "--poster-only" => self.poster_only = true,
            "--camera" => {
                self.camera_preset = CameraPreset::parse(&next_arg_value(iter, flag)?)?;
            }
            "--preset" => {
                self.preset_query = next_arg_value(iter, flag)?;
            }
            "--no-ghost" => self.no_ghost = true,
            "--no-audio" => self.audio = false,
            other => {
                return Err(format!(
                    "Unknown argument '{other}'. Pass --help for usage."
                ));
            }
        }
        Ok(false)
    }
}

pub(crate) fn parse_args() -> Result<Option<CliConfig>, String> {
    parse_args_from(std::env::args().skip(1))
}

fn parse_args_from<I, S>(args: I) -> Result<Option<CliConfig>, String>
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let mut raw = RawArgs::default();
    let mut iter = args.into_iter().map(Into::into);
    while let Some(arg) = iter.next() {
        if raw.apply_flag(&arg, &mut iter)? {
            return Ok(None);
        }
    }

    if raw.poster_only && raw.poster.is_none() {
        return Err("--poster-only requires --poster <path>".to_string());
    }

    let collection = HandlingPresetCollection::load_default_or_disk();
    let (_, preset) = collection.find(&raw.preset_query).ok_or_else(|| {
        let available: Vec<&str> = collection.presets.iter().map(|p| p.id.as_str()).collect();
        format!(
            "Unknown --preset '{}'. Available: {}",
            raw.preset_query,
            available.join(", ")
        )
    })?;

    let out = raw
        .out
        .unwrap_or_else(|| PathBuf::from(format!("proofs/proof_{}.mp4", raw.scenario.as_str())));

    let atmosphere = raw
        .atmosphere
        .unwrap_or_else(|| raw.track_id.default_atmosphere());

    Ok(Some(CliConfig {
        scenario: raw.scenario,
        track_id: raw.track_id,
        car_model: raw.car_model,
        atmosphere,
        duration: raw.duration,
        skip: raw.skip,
        width: raw.width,
        height: raw.height,
        fps: raw.fps,
        out,
        poster: raw.poster,
        poster_only: raw.poster_only,
        no_ghost: raw.no_ghost,
        audio: raw.audio && !raw.poster_only,
        camera_preset: raw.camera_preset,
        #[cfg(feature = "dev-tools")]
        preset_id: preset.id.clone(),
        preset_params: preset.params.clone(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_expected_configuration() -> Result<(), String> {
        let cfg = parse_args_from(std::iter::empty::<&str>())?
            .ok_or_else(|| "expected Some(CliConfig)".to_string())?;
        assert_eq!(cfg.scenario, Scenario::Race);
        assert_eq!(cfg.track_id, TrackId::StuttgartCupRing);
        assert_eq!(cfg.atmosphere, AtmospherePreset::NightRain);
        assert_eq!(cfg.duration, 10.0);
        assert_eq!(cfg.skip, 0.0);
        assert_eq!(cfg.width, 1280);
        assert_eq!(cfg.height, 720);
        assert_eq!(cfg.fps, 30);
        assert_eq!(cfg.out, PathBuf::from("proofs/proof_race.mp4"));
        assert!(cfg.poster.is_none());
        assert!(!cfg.poster_only);
        assert!(!cfg.no_ghost);
        assert!(cfg.audio);
        assert_eq!(cfg.camera_preset, CameraPreset::Wide);
        Ok(())
    }

    #[test]
    fn help_flag_returns_none() -> Result<(), String> {
        assert!(parse_args_from(["--help"])?.is_none());
        assert!(parse_args_from(["-h"])?.is_none());
        Ok(())
    }

    #[test]
    fn all_scenarios_round_trip() -> Result<(), String> {
        let names = [
            "race",
            "oversteer",
            "ghost-finish",
            "showcase",
            "wall-impact",
            "off-track",
            "curb-cut",
            "debris",
            "loading",
            "pause",
            "pause-tracks",
            "aerial",
        ];
        for name in names {
            let parsed = Scenario::parse(name)?;
            assert_eq!(parsed.as_str(), name);
        }
        assert!(Scenario::parse("unknown").is_err());
        Ok(())
    }

    #[test]
    fn numeric_flags_clamp_and_round_even_dimensions() -> Result<(), String> {
        let cfg = parse_args_from([
            "--scenario",
            "oversteer",
            "--duration",
            "999",
            "--skip",
            "-4.5",
            "--width",
            "777",
            "--height",
            "501",
            "--fps",
            "120",
            "--no-ghost",
            "--no-audio",
            "--camera",
            "close",
            "--poster",
            "proofs/mid.png",
        ])?
        .ok_or_else(|| "expected Some(CliConfig)".to_string())?;

        assert_eq!(cfg.scenario, Scenario::Oversteer);
        assert_eq!(cfg.duration, 180.0);
        assert_eq!(cfg.skip, 0.0);
        assert_eq!(cfg.width, 776);
        assert_eq!(cfg.height, 500);
        assert_eq!(cfg.fps, 60);
        assert_eq!(cfg.out, PathBuf::from("proofs/proof_oversteer.mp4"));
        assert_eq!(cfg.poster, Some(PathBuf::from("proofs/mid.png")));
        assert!(cfg.no_ghost);
        assert!(!cfg.audio);
        assert_eq!(cfg.camera_preset, CameraPreset::Close);
        Ok(())
    }

    #[test]
    fn explicit_out_and_error_cases() -> Result<(), String> {
        let cfg = parse_args_from(["--out", "proofs/custom.mp4", "--preset", "stock"])?
            .ok_or_else(|| "expected Some(CliConfig)".to_string())?;
        assert_eq!(cfg.out, PathBuf::from("proofs/custom.mp4"));

        assert!(parse_args_from(["--bogus"]).is_err());
        assert!(parse_args_from(["--duration"]).is_err());
        assert!(parse_args_from(["--duration", "abc"]).is_err());
        assert!(parse_args_from(["--width", "xyz"]).is_err());
        assert!(parse_args_from(["--preset", "nonexistent-preset"]).is_err());
        assert!(parse_args_from(["--track", "unknown-circuit"]).is_err());
        assert!(parse_args_from(["--atmosphere", "blizzard"]).is_err());
        assert!(parse_args_from(["--poster-only"]).is_err());

        let zandvoort = parse_args_from(["--track", "zandvoort"])?
            .ok_or_else(|| "expected Some(CliConfig)".to_string())?;
        assert_eq!(zandvoort.track_id, TrackId::Zandvoort);
        assert_eq!(zandvoort.atmosphere, AtmospherePreset::GoldenMorning);

        let override_morning = parse_args_from(["--atmosphere", "golden_morning"])?
            .ok_or_else(|| "expected Some(CliConfig)".to_string())?;
        assert_eq!(override_morning.track_id, TrackId::StuttgartCupRing);
        assert_eq!(override_morning.atmosphere, AtmospherePreset::GoldenMorning);

        let override_rain =
            parse_args_from(["--track", "zandvoort", "--atmosphere", "night_rain"])?
                .ok_or_else(|| "expected Some(CliConfig)".to_string())?;
        assert_eq!(override_rain.track_id, TrackId::Zandvoort);
        assert_eq!(override_rain.atmosphere, AtmospherePreset::NightRain);

        let proving = parse_args_from(["--track", "proving_ground"])?
            .ok_or_else(|| "expected Some(CliConfig)".to_string())?;
        assert_eq!(proving.track_id, TrackId::ProvingGround);
        assert_eq!(proving.atmosphere, AtmospherePreset::TestNeutral);
        Ok(())
    }

    #[test]
    fn poster_only_disables_audio_and_allows_sub_second_duration() -> Result<(), String> {
        let cfg = parse_args_from([
            "--scenario",
            "loading",
            "--duration",
            "0.35",
            "--poster",
            "proofs/loading.png",
            "--poster-only",
        ])?
        .ok_or_else(|| "expected Some(CliConfig)".to_string())?;

        assert!(cfg.poster_only);
        assert!(!cfg.audio);
        assert!((cfg.duration - 0.35).abs() < 1e-5);
        assert_eq!(cfg.poster, Some(PathBuf::from("proofs/loading.png")));
        Ok(())
    }
}
