//! Browser URL-triggered performance benchmark mode (`?bench=1&track=...`) and bot session setup.

use bevy::prelude::*;
use sim::{AtmospherePreset, BotDriver, GameSession, GhostRecording, SessionEvent, Track, TrackId};

use crate::{
    SimSessionResource, VisualSyncState,
    loading::AppState,
    pause::PauseState,
    perf::{
        budget::collect_scene_budget,
        metrics::{EnvironmentMeta, TrackPerfReport, compute_frame_time_stats},
    },
};

const WARMUP_FRAMES: usize = 30;

/// Parsed URL query parameters for automated WebGL2 benchmarking.
#[derive(Debug, Clone, PartialEq)]
pub struct BenchQueryConfig {
    pub track: TrackId,
    pub atmosphere: AtmospherePreset,
    pub duration_secs: Option<f32>,
    pub report_url: Option<String>,
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

const fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Parses URL query string (`?bench=1&track=...`) into [`BenchQueryConfig`].
/// Returns `None` unless `bench=1` or `bench=true` is present.
#[must_use]
pub fn parse_bench_query(search: &str) -> Option<BenchQueryConfig> {
    let trimmed = search.trim_start_matches('?');
    if trimmed.is_empty() {
        return None;
    }

    let mut enabled = false;
    let mut track = TrackId::default();
    let mut atmosphere_override: Option<AtmospherePreset> = None;
    let mut duration_secs: Option<f32> = None;
    let mut report_url: Option<String> = None;

    for pair in trimmed.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (raw_k, raw_v) = pair.split_once('=').unwrap_or((pair, ""));
        let key = percent_decode(raw_k).to_ascii_lowercase();
        let val = percent_decode(raw_v);
        match key.as_str() {
            "bench" => {
                enabled = matches!(val.to_ascii_lowercase().as_str(), "1" | "true" | "yes");
            }
            "track" => {
                if let Some(parsed) = TrackId::parse(&val) {
                    track = parsed;
                }
            }
            "atmosphere" => {
                if let Some(parsed) = AtmospherePreset::parse(&val) {
                    atmosphere_override = Some(parsed);
                }
            }
            "duration" => {
                if let Ok(secs) = val.parse::<f32>()
                    && secs.is_finite()
                    && secs > 0.0
                {
                    duration_secs = Some(secs);
                }
            }
            "report_url" if !val.is_empty() => {
                report_url = Some(val);
            }
            _ => {}
        }
    }

    if !enabled {
        return None;
    }

    Some(BenchQueryConfig {
        track,
        atmosphere: atmosphere_override.unwrap_or_else(|| track.default_atmosphere()),
        duration_secs,
        report_url,
    })
}

/// Reads `?bench=...` configuration from `window.location.search` on `wasm32`.
/// Always returns `None` on native builds.
#[must_use]
pub fn read_browser_bench_config() -> Option<BenchQueryConfig> {
    #[cfg(target_arch = "wasm32")]
    {
        let search = web_sys::window()?.location().search().ok()?;
        parse_bench_query(&search)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        None
    }
}

/// Records a deterministic 1-lap bot ghost for `track` and returns a ready [`GameSession`].
#[must_use]
pub fn build_bench_session(track_id: TrackId) -> GameSession {
    let track = Track::by_id(track_id);
    let best_ghost = record_bot_ghost(&track, 0.99);
    GameSession::new(track, best_ghost)
}

fn record_bot_ghost(track: &Track, grip: f32) -> Option<GhostRecording> {
    let mut ghost_session = GameSession::new(track.clone(), None);
    let bot = BotDriver {
        target_lateral_grip: grip,
        ..Default::default()
    };
    bot.run_laps(&mut ghost_session, 1, 120.0);
    ghost_session.best_ghost
}

fn now_ms() -> f64 {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|w| w.performance())
            .map_or(0.0, |p| p.now())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::sync::OnceLock;
        use std::time::Instant;
        static EPOCH: OnceLock<Instant> = OnceLock::new();
        EPOCH.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0
    }
}

#[derive(Resource)]
struct WebBenchState {
    cfg: BenchQueryConfig,
    bot: BotDriver,
    init_ms: f64,
    startup_load_ms: Option<f64>,
    last_frame_ms: Option<f64>,
    frame_start_ms: Option<f64>,
    warmup_remaining: usize,
    frame_ms: Vec<f64>,
    work_ms: Vec<f64>,
    sim_step_ms: Vec<f64>,
    sim_elapsed_s: f64,
    completed_laps: u32,
    finished: bool,
}

impl WebBenchState {
    fn new(cfg: BenchQueryConfig) -> Self {
        Self {
            cfg,
            bot: BotDriver::default(),
            init_ms: now_ms(),
            startup_load_ms: None,
            last_frame_ms: None,
            frame_start_ms: None,
            warmup_remaining: WARMUP_FRAMES,
            frame_ms: Vec::with_capacity(4096),
            work_ms: Vec::with_capacity(4096),
            sim_step_ms: Vec::with_capacity(8192),
            sim_elapsed_s: 0.0,
            completed_laps: 0,
            finished: false,
        }
    }
}

#[derive(Resource, Default)]
struct PendingBenchReport(Option<TrackPerfReport>);

/// Bevy plugin that drives the car with `BotDriver` in `?bench=1` mode, collects frame
/// timings and `SceneBudget`, and posts/displays the JSON report when the lap completes.
pub struct WebBenchPlugin {
    pub config: BenchQueryConfig,
}

impl Plugin for WebBenchPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(WebBenchState::new(self.config.clone()))
            .init_resource::<PendingBenchReport>()
            .add_systems(
                First,
                mark_bench_frame_start.run_if(in_state(AppState::Playing)),
            )
            .add_systems(
                FixedUpdate,
                step_bench_simulation
                    .run_if(in_state(AppState::Playing))
                    .run_if(in_state(PauseState::Running)),
            )
            .add_systems(
                Update,
                (
                    collect_bench_frame_timing.run_if(in_state(AppState::Playing)),
                    finalize_bench_report.run_if(|r: Res<PendingBenchReport>| r.0.is_some()),
                )
                    .chain(),
            )
            .add_systems(
                Last,
                record_bench_frame_work.run_if(in_state(AppState::Playing)),
            );
    }
}

fn mark_bench_frame_start(mut state: ResMut<WebBenchState>) {
    if !state.finished {
        state.frame_start_ms = Some(now_ms());
    }
}

fn record_bench_frame_work(mut state: ResMut<WebBenchState>) {
    if state.finished || state.warmup_remaining > 0 {
        return;
    }
    if let Some(start) = state.frame_start_ms.take() {
        state.work_ms.push((now_ms() - start).max(0.0));
    }
}

fn step_bench_simulation(
    time: Res<Time<Fixed>>,
    mut state: ResMut<WebBenchState>,
    mut session: ResMut<SimSessionResource>,
    mut visual: ResMut<VisualSyncState>,
) {
    if state.finished {
        return;
    }
    let dt = time.delta_secs();
    let t0 = now_ms();
    visual.prev_car = Some(session.0.car.clone());
    visual.prev_ghost = session.0.ghost_pose();
    let input = state.bot.compute_input(&session.0);
    let event = session.0.step(input, dt);
    let step_elapsed = (now_ms() - t0).max(0.0);

    if matches!(
        event,
        Some(SessionEvent::CompletedLap(_) | SessionEvent::NewBestLap(_))
    ) {
        state.completed_laps += 1;
    }

    if state.warmup_remaining == 0 {
        state.sim_step_ms.push(step_elapsed);
        state.sim_elapsed_s += f64::from(dt);
    }
}

fn collect_bench_frame_timing(
    mut state: ResMut<WebBenchState>,
    mut pending: ResMut<PendingBenchReport>,
) {
    if state.finished {
        return;
    }

    let now = now_ms();
    if state.startup_load_ms.is_none() {
        state.startup_load_ms = Some((now - state.init_ms).max(0.0));
    }

    if state.warmup_remaining > 0 {
        state.warmup_remaining -= 1;
        state.last_frame_ms = Some(now);
        return;
    }

    if let Some(prev) = state.last_frame_ms {
        state.frame_ms.push((now - prev).max(0.0));
    }
    state.last_frame_ms = Some(now);

    let done = match state.cfg.duration_secs {
        Some(limit) => state.sim_elapsed_s >= f64::from(limit),
        None => state.completed_laps >= 1,
    };

    if done {
        state.finished = true;
        let timings = compute_frame_time_stats(
            &state.frame_ms,
            &state.work_ms,
            &state.sim_step_ms,
            state.startup_load_ms.unwrap_or(0.0),
        );
        pending.0 = Some(TrackPerfReport {
            track_id: state.cfg.track.id().to_string(),
            atmosphere: state.cfg.atmosphere.id().to_string(),
            sim_elapsed_s: state.sim_elapsed_s,
            completed_laps: state.completed_laps,
            timings,
            budget: super::metrics::SceneBudget::default(),
            environment: EnvironmentMeta {
                target: if cfg!(target_arch = "wasm32") {
                    "web".to_string()
                } else {
                    "native".to_string()
                },
                profile: "wasm-release".to_string(),
                os: std::env::consts::OS.to_string(),
                arch: std::env::consts::ARCH.to_string(),
                gpu_adapter: read_gpu_adapter_name(),
                browser: None,
                width: 1920,
                height: 1080,
            },
        });
    }
}

fn read_gpu_adapter_name() -> String {
    #[cfg(target_arch = "wasm32")]
    {
        "webgl2".to_string()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        "native".to_string()
    }
}

fn finalize_bench_report(world: &mut World) {
    let Some(mut report) = world.resource_mut::<PendingBenchReport>().0.take() else {
        return;
    };
    report.budget = collect_scene_budget(world);

    let report_url = world.resource::<WebBenchState>().cfg.report_url.clone();
    if let Ok(json) = serde_json::to_string(&report) {
        emit_bench_report(&json, report_url.as_deref());
    }
    spawn_bench_summary_overlay(world, &report);
}

fn emit_bench_report(json: &str, report_url: Option<&str>) {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::console::log_1(&format!("PERF_BENCH_JSON:{json}").into());
        if let Some(url) = report_url
            && let Some(window) = web_sys::window()
        {
            let _ = window.navigator().send_beacon_with_opt_str(url, Some(json));
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = report_url;
        println!("PERF_BENCH_JSON:{json}");
    }
}

fn spawn_bench_summary_overlay(world: &mut World, report: &TrackPerfReport) {
    let t = &report.timings;
    let summary = format!(
        "BENCH COMPLETE: {} ({})\nFPS avg: {:.1} | 1% low: {:.1}\nFrame ms avg: {:.2} | p95: {:.2} | p99: {:.2}\nStartup: {:.0} ms | Triangles: {} | Meshes: {}",
        report.track_id,
        report.atmosphere,
        t.fps_avg,
        t.fps_1pct_low,
        t.avg_ms,
        t.p95_ms,
        t.p99_ms,
        t.startup_load_ms,
        report.budget.total_triangles,
        report.budget.mesh_entity_count,
    );

    world
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(24.0),
                left: Val::Px(24.0),
                padding: UiRect::all(Val::Px(16.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.05, 0.06, 0.08, 0.9)),
            GlobalZIndex(200),
        ))
        .with_children(|parent| {
            parent.spawn((
                Text::new(summary),
                TextFont {
                    font_size: FontSize::Px(16.0),
                    ..default()
                },
                TextColor(Color::WHITE),
            ));
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_bench_query_requires_bench_flag() {
        assert_eq!(parse_bench_query(""), None);
        assert_eq!(parse_bench_query("?track=zandvoort"), None);
        assert_eq!(parse_bench_query("?bench=0&track=zandvoort"), None);
    }

    #[test]
    fn parse_bench_query_parses_defaults_and_overrides() {
        let def = parse_bench_query("?bench=1").expect("bench enabled");
        assert_eq!(def.track, TrackId::StuttgartCupRing);
        assert_eq!(def.atmosphere, AtmospherePreset::NightRain);
        assert_eq!(def.duration_secs, None);
        assert_eq!(def.report_url, None);

        let custom = parse_bench_query(
            "?bench=true&track=zandvoort&atmosphere=night_rain&duration=12.5&report_url=http%3A%2F%2F127.0.0.1%3A9999%2F__perf_report",
        )
        .expect("custom bench enabled");
        assert_eq!(custom.track, TrackId::Zandvoort);
        assert_eq!(custom.atmosphere, AtmospherePreset::NightRain);
        assert_eq!(custom.duration_secs, Some(12.5));
        assert_eq!(
            custom.report_url.as_deref(),
            Some("http://127.0.0.1:9999/__perf_report")
        );
    }

    #[test]
    fn build_bench_session_seeds_ghost_lap() {
        let session = build_bench_session(TrackId::StuttgartCupRing);
        assert_eq!(session.track.id, "stuttgart_cup_ring");
        assert!(session.best_ghost.is_some());
    }
}
