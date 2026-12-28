//! Command-line argument parsing, scenario selection, and help text for `record_proof`.

use std::path::PathBuf;

use game::camera::CameraPreset;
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
    Aerial,
    AerialLive,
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
            "aerial" => Ok(Self::Aerial),
            "aerial-live" => Ok(Self::AerialLive),
            other => Err(format!(
                "Unknown scenario '{other}'. Expected one of: race, oversteer, ghost-finish, showcase, wall-impact, off-track, curb-cut, debris, loading, pause, pause-tracks, aerial, aerial-live"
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
            Self::Aerial => "aerial",
            Self::AerialLive => "aerial-live",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum OverlayStyle {
    #[default]
    Center,
    LowerThird,
}

impl OverlayStyle {
    pub(crate) fn parse(s: &str) -> Result<Self, String> {
        match s.to_ascii_lowercase().as_str() {
            "center" => Ok(Self::Center),
            "lower-third" | "lower_third" => Ok(Self::LowerThird),
            other => Err(format!(
                "Unknown --overlay-style '{other}'. Expected: center | lower-third"
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OverlayConfig {
    pub(crate) title: String,
    pub(crate) subtitle: Option<String>,
    pub(crate) style: OverlayStyle,
    pub(crate) icon: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub(crate) struct CliConfig {
    pub(crate) scenario: Scenario,
    pub(crate) track_id: TrackId,
    pub(crate) atmosphere: AtmospherePreset,
    pub(crate) duration: f32,
    pub(crate) skip: f32,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) fps: u32,
    pub(crate) crf: u8,
    pub(crate) out: PathBuf,
    pub(crate) poster: Option<PathBuf>,
    pub(crate) poster_only: bool,
    pub(crate) no_ghost: bool,
    pub(crate) no_hud: bool,
    pub(crate) audio: bool,
    pub(crate) overlay: Option<OverlayConfig>,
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
  --scenario <name>   race | oversteer | ghost-finish | showcase | wall-impact | off-track | curb-cut | debris | loading | pause | pause-tracks | aerial | aerial-live (default: race)
  --track <id>        Circuit id or name (default: stuttgart_cup_ring)
  --atmosphere <id>   night_rain | golden_morning | test_neutral (default: track default)
  --duration <secs>   Capture duration in seconds, 0.1..=180 (default: 10.0)
  --skip <secs>       Fast-forward simulation seconds before recording (default: 0.0)
  --width <px>        Video width, clamped 320..=1920 and even (default: 1280)
  --height <px>       Video height, clamped 180..=1080 and even (default: 720)
  --fps <n>           Frame rate, 10..=60 (default: 30)
  --crf <n>           H.264 CRF quality, 0..=51 (default: 24)
  --out <path>        Output MP4 path (default: proofs/proof_<scenario>.mp4)
  --poster <path>     Optional PNG path to save midpoint frame
  --poster-only       Render and save only the --poster PNG (skip MP4 and audio)
  --camera <preset>   wide | overview | close (default: wide)
  --preset <id|name>  Handling preset id or name (default: stock)
  --no-ghost          Disable pre-seeded ghost car in 'race' scenario
  --no-hud            Hide gameplay HUD overlays
  --no-audio          Disable offline procedural audio track in MP4
  --overlay-title <t> Optional title card heading
  --overlay-subtitle <t> Optional title card subtitle
  --overlay-style <s> center | lower-third (default: center)
  --overlay-icon <p>  Optional JPEG icon path for center title card
  -h, --help          Show this help message"
    );
}

struct RawArgs {
    scenario: Scenario,
    track_id: TrackId,
    atmosphere: Option<AtmospherePreset>,
    duration: f32,
    skip: f32,
    width: u32,
    height: u32,
    fps: u32,
    crf: u8,
    out: Option<PathBuf>,
    poster: Option<PathBuf>,
    poster_only: bool,
    no_ghost: bool,
    no_hud: bool,
    audio: bool,
    overlay_title: Option<String>,
    overlay_subtitle: Option<String>,
    overlay_style: OverlayStyle,
    overlay_icon: Option<PathBuf>,
    camera_preset: CameraPreset,
    preset_query: String,
}

impl Default for RawArgs {
    fn default() -> Self {
        Self {
            scenario: Scenario::Race,
            track_id: TrackId::StuttgartCupRing,
            atmosphere: None,
            duration: 10.0,
            skip: 0.0,
            width: 1280,
            height: 720,
            fps: 30,
            crf: 24,
            out: None,
            poster: None,
            poster_only: false,
            no_ghost: false,
            no_hud: false,
            audio: true,
            overlay_title: None,
            overlay_subtitle: None,
            overlay_style: OverlayStyle::Center,
            overlay_icon: None,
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
                self.width = parse_u32_arg(iter, flag)?.clamp(320, 1920) & !1;
            }
            "--height" => {
                self.height = parse_u32_arg(iter, flag)?.clamp(180, 1080) & !1;
            }
            "--fps" => {
                self.fps = parse_u32_arg(iter, flag)?.clamp(10, 60);
            }
            "--crf" => {
                self.crf = parse_u32_arg(iter, flag)?.min(51) as u8;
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
            "--no-hud" => self.no_hud = true,
            "--no-audio" => self.audio = false,
            "--overlay-title" => {
                self.overlay_title = Some(next_arg_value(iter, flag)?);
            }
            "--overlay-subtitle" => {
                self.overlay_subtitle = Some(next_arg_value(iter, flag)?);
            }
            "--overlay-style" => {
                self.overlay_style = OverlayStyle::parse(&next_arg_value(iter, flag)?)?;
            }
            "--overlay-icon" => {
                self.overlay_icon = Some(PathBuf::from(next_arg_value(iter, flag)?));
            }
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

    let overlay = raw.overlay_title.map(|title| OverlayConfig {
        title,
        subtitle: raw.overlay_subtitle,
        style: raw.overlay_style,
        icon: raw.overlay_icon,
    });

    Ok(Some(CliConfig {
        scenario: raw.scenario,
        track_id: raw.track_id,
        atmosphere,
        duration: raw.duration,
        skip: raw.skip,
        width: raw.width,
        height: raw.height,
        fps: raw.fps,
        crf: raw.crf,
        out,
        poster: raw.poster,
        poster_only: raw.poster_only,
        no_ghost: raw.no_ghost,
        no_hud: raw.no_hud,
        audio: raw.audio && !raw.poster_only,
        overlay,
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
        assert_eq!(cfg.crf, 24);
        assert_eq!(cfg.out, PathBuf::from("proofs/proof_race.mp4"));
        assert!(cfg.poster.is_none());
        assert!(!cfg.poster_only);
        assert!(!cfg.no_ghost);
        assert!(!cfg.no_hud);
        assert!(cfg.audio);
        assert!(cfg.overlay.is_none());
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
            "aerial-live",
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

    #[test]
    fn showcase_flags_parse_1080p_crf_no_hud_and_overlay() -> Result<(), String> {
        let cfg = parse_args_from([
            "--scenario",
            "aerial-live",
            "--width",
            "2560",
            "--height",
            "1440",
            "--crf",
            "16",
            "--no-hud",
            "--overlay-title",
            "GT3 CUP RACER",
            "--overlay-subtitle",
            "STUTTGART",
            "--overlay-style",
            "lower-third",
            "--overlay-icon",
            "assets/web/icon.jpg",
        ])?
        .ok_or_else(|| "expected Some(CliConfig)".to_string())?;

        assert_eq!(cfg.scenario, Scenario::AerialLive);
        assert_eq!(cfg.width, 1920);
        assert_eq!(cfg.height, 1080);
        assert_eq!(cfg.crf, 16);
        assert!(cfg.no_hud);
        assert_eq!(
            cfg.overlay,
            Some(OverlayConfig {
                title: "GT3 CUP RACER".to_string(),
                subtitle: Some("STUTTGART".to_string()),
                style: OverlayStyle::LowerThird,
                icon: Some(PathBuf::from("assets/web/icon.jpg")),
            })
        );
        assert!(parse_args_from(["--overlay-style", "top"]).is_err());
        Ok(())
    }
}
