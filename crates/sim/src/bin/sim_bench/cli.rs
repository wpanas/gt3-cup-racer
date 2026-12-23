//! CLI argument parsing and track resolution for `sim-bench`.

use sim::TrackId;

pub(crate) const DEFAULT_BASELINE_PATH: &str = "bench-baseline.json";

#[derive(Default)]
pub(crate) struct CliArgs {
    pub(crate) track: Option<String>,
    pub(crate) preset: Option<String>,
    pub(crate) json: bool,
    pub(crate) check_baseline: Option<String>,
    pub(crate) update_baseline: Option<String>,
    pub(crate) help: bool,
}

pub(crate) fn print_help() {
    println!(
        "Usage: sim-bench [OPTIONS]

Automated physics, bot lap-time, and slide-recovery benchmark.

Options:
  --track <id|all>          Run benchmark for a specific track or 'all' (default: stuttgart_cup_ring)
  --preset <id|name|all>    Run benchmark for a specific handling preset or 'all' (default: stock)
  --json                    Print stock benchmark metrics as JSON only
  --check-baseline [path]   Verify stock metrics against baseline JSON (default: {DEFAULT_BASELINE_PATH})
  --update-baseline [path]  Write current stock metrics to baseline JSON (default: {DEFAULT_BASELINE_PATH})
  -h, --help                Show this help message"
    );
}

fn take_optional_path(args: &mut std::iter::Peekable<std::iter::Skip<std::env::Args>>) -> String {
    match args.peek() {
        Some(next) if !next.starts_with('-') => args.next().unwrap_or_default(),
        _ => DEFAULT_BASELINE_PATH.to_owned(),
    }
}

pub(crate) fn parse_args() -> Result<CliArgs, String> {
    let mut cli = CliArgs::default();
    let mut args = std::env::args().skip(1).peekable();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                cli.help = true;
                return Ok(cli);
            }
            "--track" => {
                let val = args
                    .next()
                    .ok_or_else(|| "Error: --track requires a value (<id|all>)".to_owned())?;
                cli.track = Some(val);
            }
            "--preset" => {
                let val = args
                    .next()
                    .ok_or_else(|| "Error: --preset requires a value (<id|name|all>)".to_owned())?;
                cli.preset = Some(val);
            }
            "--json" => cli.json = true,
            "--check-baseline" => cli.check_baseline = Some(take_optional_path(&mut args)),
            "--update-baseline" => cli.update_baseline = Some(take_optional_path(&mut args)),
            other => return Err(format!("Unknown argument: {other}")),
        }
    }
    if cli.check_baseline.is_some() && cli.update_baseline.is_some() {
        return Err("Error: --check-baseline and --update-baseline cannot be combined".to_owned());
    }
    if let Some(ref p) = cli.preset
        && (cli.json || cli.check_baseline.is_some() || cli.update_baseline.is_some())
        && p != "stock"
    {
        return Err(
            "Error: --json, --check-baseline, and --update-baseline only support the stock preset"
                .to_owned(),
        );
    }
    if let Some(ref t) = cli.track
        && TrackId::parse(t) != Some(TrackId::StuttgartCupRing)
    {
        if cli.check_baseline.is_some() || cli.update_baseline.is_some() {
            return Err(
                "Error: --check-baseline and --update-baseline only support stuttgart_cup_ring"
                    .to_owned(),
            );
        }
        if cli.json && t.eq_ignore_ascii_case("all") {
            return Err("Error: --json cannot be combined with --track all".to_owned());
        }
    }
    Ok(cli)
}

pub(crate) fn resolve_tracks(query: Option<&str>) -> Vec<TrackId> {
    let Some(q) = query else {
        return vec![TrackId::StuttgartCupRing];
    };
    if q.eq_ignore_ascii_case("all") {
        return TrackId::ALL.to_vec();
    }
    TrackId::parse(q).map_or_else(
        || {
            let available: Vec<&str> = TrackId::ALL.iter().map(|t| t.id()).collect();
            eprintln!(
                "Unknown track '{q}'. Available: {}, all",
                available.join(", ")
            );
            std::process::exit(2);
        },
        |id| vec![id],
    )
}
