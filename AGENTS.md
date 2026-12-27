# GT3 Cup Racer — Agent & Developer Guide

## Mandatory Pre-Work Git Sync
Before reading/editing files or starting any task (especially in a newly created worktree or conversation), **always** fetch and sync with the latest `origin/main` so you never work on a stale `main`:

```sh
./scripts/sync-main.sh
```

- In a worktree, run `./scripts/sync-main.sh` outside the sandbox (`BypassSandbox: true`) because `.git` points to the main repository's `.git` directory and `git fetch` requires network access.
- If the working tree already has uncommitted changes, commit/stash or resolve them before syncing; never silently proceed on an outdated `main`.

### Git Inside the Sandbox (Worktrees)
In a worktree, `.git` is a file pointing to the main repository's `.git/worktrees/<name>` directory, which lives outside the workspace. Unless the user has added a sandbox allow rule for that directory, sandboxed `git` commands fail with `fatal: not a git repository`.

- Check once with `git rev-parse --git-common-dir`. If it succeeds, run local git commands (`status`, `diff`, `log`, `add`, `commit`) sandboxed.
- If it fails, run local git commands with `BypassSandbox: true` instead of retrying or working blind. This is a known upstream bug (`google-antigravity/antigravity-cli#1988`); a `write_file(<main-repo>/.git)` allow rule is reported to work around it on `agy` CLI >= 1.5.30 (Linux), not yet confirmed in the desktop app (see `docs/AGENT_ROADMAP.md` item R3).
- Network git operations (`fetch`, `push`, `./scripts/sync-main.sh`) always need `BypassSandbox: true`.

## Improvement Roadmap
Planned agent-effectiveness improvements are tracked in [`docs/AGENT_ROADMAP.md`](docs/AGENT_ROADMAP.md). When working on a roadmap item, update its status and change log there in the same commit.

## Architecture
- `crates/sim`: Pure-Rust deterministic racing simulation (`glam`, `serde`, `serde_json` only — **zero Bevy/GPU dependencies**). Contains track geometry, GT3 Cup vehicle physics, ghost recording/interpolation, session loop, and an automated `BotDriver` + `sim-bench` telemetry harness.
- `crates/game`: Thin Bevy `0.20.1` rendering, input, audio, HUD, skidmarks, camera, and persistence shell targeting both **native desktop (macOS Metal)** and **web (`wasm32-unknown-unknown` via `trunk`)**. See [`crates/game/README.md`](crates/game/README.md) for the module map and "Where to Change X" table.

Keeping all physics, track math, and lap/ghost logic in `crates/sim` gives agents sub-second test and telemetry feedback without waiting on Bevy/wgpu compilation.

## Shared Build Cache & Fast-Compile Workflow
All scripts in `scripts/` source `scripts/env.sh`, which shares a single `CARGO_TARGET_DIR` across the main checkout and all Git/Antigravity worktrees (disabled automatically in `CI`, and overridable by pre-setting `CARGO_TARGET_DIR`):
- **macOS**: `~/Library/Caches/gt3-cup-racer/target`
- **Linux**: `${XDG_CACHE_HOME:-~/.cache}/gt3-cup-racer/target`

**Never run bare `cargo` directly in a worktree** — it bypasses `scripts/env.sh`, loses the shared Bevy/dependency cache, and creates a multi-GB local `target/` folder. Always use `./scripts/check.sh`, the other `./scripts/*.sh` entrypoints, or the `./scripts/cargo.sh` wrapper for ad-hoc Cargo commands:

```sh
./scripts/check.sh fast
./scripts/cargo.sh test -p sim <test-name>
./scripts/cargo.sh test -p game --features dev-fast --lib <test-name>
```

To wipe the shared build cache if ever needed (macOS):
```sh
rm -rf ~/Library/Caches/gt3-cup-racer/target
```

Note: Native dev runs use `--features dev-fast` (`bevy/dynamic_linking`) via `./scripts/run-native.sh`. Always pass `--features dev-fast` for ad-hoc native `cargo test`/`check` commands on `game` to avoid recompiling static Bevy. Never enable `dev-fast` for `wasm32` or release builds.

Note: `bevy` in workspace `Cargo.toml` uses `default-features = false` with an explicit minimal feature set (and target-scoped `webgl2` / `x11` / `wayland` in `crates/game/Cargo.toml`) to minimize dependency bloat. If you add new engine subsystems (audio, glTF, gizmos, post-processing, etc.), enable the corresponding Bevy feature in workspace `Cargo.toml`. `[profile.dev]` uses `opt-level = 0` everywhere (including `build-override` and dependencies). Interactive scripts (`scripts/run-native.sh`, `scripts/car-studio.sh`, `scripts/car-snapshot.sh`, `scripts/car-review.sh`, `scripts/record-proof.sh`) use `[profile.dev-play]`, which inherits `dev` with `opt-level = 1` for workspace crates and `opt-level = 2` for runtime-hot math, ECS, rendering, UI, and audio dependencies.

## Fast Agentic Feedback Loop
1. **Physics / Track / Session iteration (`< 1-2s`)**:
   ```sh
   ./scripts/check.sh fast
   ```
   Runs:
   - `cargo fmt --all -- --check` + `quality-ratchet.py check-files` (`quality`)
   - `quality-ratchet.py check-docs` runs independently via `./scripts/check.sh docs` (triggered on `.md` changes in `pre-commit` and as its own workflow in `.github/workflows/docs.yml`)
   - `cargo test -p sim` (unit & invariant tests)
   - `cargo run -p sim --bin sim-bench -- --check-baseline` (2-lap bot telemetry, oversteer/rear-loss verification, determinism check, and stock baseline regression assertions against `bench-baseline.json`)
   - `cargo clippy -p sim --all-targets -- -D warnings`
2. **Full workspace + WASM + coverage check**:
   ```sh
   ./scripts/check.sh full
   ```
   Runs:
   - Everything in `fast` (`quality`, `sim` standalone tests, `sim-bench`, `sim` standalone clippy)
   - `cargo test --workspace --features game/dev-fast` (unit, integration, and doc tests across all workspace crates, including `crates/game` and any future members)
   - `cargo clippy --workspace --features game/dev-fast --all-targets -- -D warnings` (plus `game/dev-tools`)
   - `cargo check -p game --target wasm32-unknown-unknown` (default and `dev-tools`)
   - `cargo llvm-cov` line-coverage ratchet for `sim --lib` and `game --lib` (`./scripts/check.sh coverage`)

   Always run `./scripts/check.sh full` after changes outside `crates/sim` (or when adding new crates or tests) so no crate's tests, lints, or coverage floors are skipped. Other available modes: `quality`, `docs`, `native`, `wasm`, `coverage`, `perf`, `web`, `web-release`, `all`.
   - `./scripts/check.sh perf` runs `./scripts/perf-bench.sh budget --check-baseline --with-wasm` (enforcing `0%` growth on `perf/budget-baseline.json` per-track scene counts and `1%` on `wasm_bytes`). On CI, `.github/workflows/perf.yml` splits this into parallel `scene-budget` (`--scene-only`) and fast `wasm-size` (`--wasm-only --wasm-mode dev` against `wasm_dev_bytes` on PRs), while `.github/workflows/pages.yml` enforces production `wasm_bytes` on `main` right after `trunk build --release`.
   - Run `./scripts/perf-bench.sh run --target all` (with `BypassSandbox: true` on macOS for Metal GPU + local Chrome WebGL2) to measure `1920x1080` release frame timings against `perf/timing-baseline.json`, or `--update-baseline --record-history` to update baselines and append to `perf/history.jsonl`.
   - For concise agent-friendly output, pass `--summary` (e.g. `./scripts/check.sh --summary full`) or set `CHECK_QUIET=1` to print one line per step plus only the first error block and remediation hint on failure.
   - Run `./scripts/doctor.sh` to verify local toolchain, `cargo-llvm-cov`, `trunk`, `ffmpeg`, `wasm32-unknown-unknown`, git hooks, shared cache writability, and Metal GPU availability.
3. **Full WASM bundle build (`dist/`)**:
   ```sh
   ./scripts/check.sh web
   ```
4. **Play locally**:
   - Native: `./scripts/run-native.sh`
   - Browser: `./scripts/run-web.sh` (serves `http://127.0.0.1:8080`)

### Code Quality & Ratchet Policy
- **Pinned Toolchain (`rust-toolchain.toml`)**: The Rust channel, `clippy`, `rustfmt`, `llvm-tools-preview`, and `wasm32-unknown-unknown` target are pinned in `rust-toolchain.toml` and honored automatically by `rustup` locally and in CI (bump deliberately in `rust-toolchain.toml`).
- **Strict Lints & Formatting**: Root `Cargo.toml` (`[workspace.lints]`), `clippy.toml`, and `rustfmt.toml` enforce `rustfmt`, `clippy::pedantic`, `unwrap_used`, `panic`, `dbg_macro`, `todo`, `unimplemented`, `cognitive_complexity <= 20`, `too_many_lines <= 100`, `allow_attributes` (use `#[expect(..., reason = "...")]` only when unavoidable), and `unsafe_code`. `crates/sim` additionally enables `expect_used`, `too_many_arguments`, `type_complexity`, and `needless_pass_by_value`.
- **File-Size, `#[expect]`, Module-Doc & Coverage Ratchet (`quality-ratchet.json`)**:
  - All `.rs` files in `crates/` must stay at `<= 600` lines (`max_file_lines`), contain zero `#[expect(...)]` attributes (no grandfathered exceptions), and start with a `//!` module doc comment (enforced by `quality-ratchet.py check-files`).
  - `coverage_floors` enforces minimum `cargo-llvm-cov` line coverage for `sim --lib` and `game --lib`.
- **Zero-Ratchet-Regression Rule**: Agents must **never** raise `max_file_lines`, add `#[expect(...)]` exceptions, lower `coverage_floors`, or weaken `[workspace.lints]`/`clippy.toml` to pass checks. Split modules/functions and write unit tests instead. When coverage rises, bump `coverage_floors` in `quality-ratchet.json` (leave at least a 0.1% margin below the rounded 2-decimal percentage printed by `cargo-llvm-cov` if the hundredths digit is `0`, since the ratchet checks the unrounded float).
- **Testability**: Keep deterministic simulation and math in `crates/sim`, and extract pure helper functions in `crates/game` so unit tests can cover logic without requiring a GPU or window.
- **Data-Driven Variants**: Drive subsystem behavior from central profile structs and domain enums (such as `AtmosphereProfile`, `AsphaltTextureKind`, and `TireVfxMode`) rather than scattering threshold checks or paired boolean flags across rendering, texture, and VFX modules.

### Pre-Merge Gate & Zero-Tolerance Policy
- **Never ignore or dismiss a failing `./scripts/check.sh` check (including `sim-bench` or `clippy`) as "pre-existing" or "unrelated".** All checks must pass green before committing or merging; if `main` is broken, fix it or escalate as a blocker.
- **Zero-warnings rule:** Never ignore compiler or tool warnings (including `wasm32` warnings) as "pre-existing" or "unrelated". Clean them up in the same change or a small follow-up commit. `./scripts/check.sh wasm` enforces `-D warnings` on both default and `dev-tools` `wasm32-unknown-unknown` builds.
- **No local paths in tracked files:** Never commit absolute local filesystem paths (such as `/Users/<name>/...` or `/home/<name>/...`). Use placeholders like `<main-repo>` in docs and comments.
- **Protected `main` history:** `main` cannot be force-pushed or rewritten on GitHub. Always fix forward on a branch/PR instead of attempting to rewrite `main`.
- Version-controlled Git hooks live in `.githooks/` (`pre-commit`, `pre-merge-commit`, `pre-push`) and are enabled via `./scripts/install-hooks.sh`. `.githooks/pre-push` is path-aware (`docs` for markdown-only pushes, `fast` for `crates/sim/`-only pushes, `full` otherwise). Never bypass hooks with `--no-verify`.
- **Adding or moving checks:** Keep each independent check domain (such as docs) in its own dedicated `.github/workflows/<name>.yml` workflow rather than adding extra outputs or conditional jobs to `.github/workflows/ci.yml`, and verify that both `.githooks/pre-commit` and the workflow actually run on isolated changes to the files being checked (e.g. docs-only commits/PRs).
- Prefer `git merge --no-ff` so `pre-merge-commit` runs on the merged tree before creating the merge commit; for any fast-forward merge into `main`, run `./scripts/check.sh full` immediately beforehand.

## Video Proof Capture (Max 720p)
Record deterministic, headless H.264 MP4 proof clips of gameplay, physics, and visual changes without opening a window or touching `ghost_best.json`:

```sh
./scripts/record-proof.sh --scenario race --duration 10
```

- **Scenarios**:
  - `race`: Bot drives from the grid (with a pre-seeded ghost car unless `--no-ghost` is passed).
  - `oversteer`: Full-throttle launch into a sharp turn-in to showcase rear breakaway, skidmarks, tire smoke, and the red `SLIP` bar, then bot recovery.
  - `ghost-finish`: Fast-forwards to ~4s before crossing start/finish to show beating the ghost and triggering `NEW BEST LAP!`.
  - `showcase`: 4-second close-up orbit around the GT3 Cup car on the grid (steering wheels & toggling brake lights) before pulling back into a bot-driven launch.
- **Common flags**: `--duration <secs>`, `--skip <secs>`, `--width <px>` (max 1280), `--height <px>` (max 720), `--fps <n>` (default 30), `--out <path>` (defaults to `proofs/proof_<scenario>_<timestamp>.mp4`), `--poster <path>` (saves midpoint PNG; keep inside `proofs/`).
- **In conversations (Mandatory for look & behavior changes)**: Whenever you implement or modify anything that affects how the game looks or behaves (visuals, UI/HUD, loading screen, camera, track, car, effects, or handling), you **must** run `./scripts/record-proof.sh` with `--poster proofs/<name>.png` (or `./scripts/car-snapshot.sh` for car-only design changes), inspect the generated poster/snapshot image with `read_file` to verify there are no visual or layout regressions, and **always include clickable links to the proof clip and poster in your response** without waiting for the user to ask.
- **Inspect extracted video frames across all relevant angles**: For `showcase` or lighting/car changes, extract frames with `ffmpeg` covering front, side, and rear views (not just one midpoint poster) and inspect them with `read_file` before sharing the video.
- **Frame the actual changed feature in gameplay cameras**: Do not rely solely on `aerial` shots or default start/finish clips when modifying location-specific scenery, trackside props, or horizon features. Use `--skip`, `--duration`, and `--camera` (`wide` and/or `overview`) so the proof clip and poster show the car driving past the changed section and confirm the feature is visibly framed during real gameplay.
- **Automated visual regression (`./scripts/visual-check.sh`)**: Compares `car_sheet`, `race`, `oversteer`, `off_track`, `curb_cut`, `ghost_finish`, `wall_impact`, `debris`, `loading`, `overview`, `pause_menu`, `pause_countdown`, `pause_tracks` (rendered on the hidden `proving_ground` circuit with the frozen `test_neutral` atmosphere), plus `stuttgart_race`, `stuttgart_overview`, `stuttgart_aerial`, `zandvoort_race`, `zandvoort_overview`, and `zandvoort_aerial` against compressed reference PNGs in `tests/visual-refs/` via `ffmpeg` SSIM (default threshold `0.985`), writing `proofs/visual_diff_<name>.png` and `proofs/visual_actual_<name>.png` on failure. Also runs in `.github/workflows/visual.yml` on Linux (`mesa-vulkan-drivers` `lavapipe`). Run `./scripts/visual-check.sh --update` (with `BypassSandbox: true` on macOS) when a visual change is intentional.
- **Sandbox / macOS Metal GPU**: Headless offscreen rendering (`./scripts/record-proof.sh`) requires access to the macOS Metal GPU, which the terminal sandbox blocks (`Unable to find a GPU!`). Build/test checks (`./scripts/check.sh`) should still run sandboxed, while `./scripts/record-proof.sh` (or pre-built `record-proof`) should be run directly outside the sandbox (`BypassSandbox: true`) so it succeeds on the first attempt without running twice.

## Fast Car Design & Livery Iteration
Car proportions, aero kit, wheels, lights, PBR materials, and procedural livery (stripes + SDF racing number `0–999`) are driven by **`assets/car_design.json`** (embedded at compile time for WASM/release and hot-reloaded on save in native runs):

- **Interactive live-reloading Studio viewer** (mouse orbit, scroll zoom, `1–6` angle presets, `Space` turntable, `B` brakes, `S` steer, `R` reload):
  ```sh
  ./scripts/car-studio.sh [--spec <path.json>]
  ```
- **Headless multi-angle PNG contact-sheet & single-angle snapshots** (fast visual diffing without `ffmpeg` or MP4 encoding; also requires `BypassSandbox: true` on macOS for Metal GPU offscreen rendering):
  ```sh
  ./scripts/car-snapshot.sh --track proving_ground   # Neutral daylight 3x2 contact sheet (preferred for car review)
  ./scripts/car-snapshot.sh --angle front34          # Single 1280x720 PNG
  ./scripts/car-snapshot.sh --spec <path.json>       # Preview a variant spec without touching assets/car_design.json
  ```
- **One-shot car model review pack** (builds `car-studio` once, renders the neutral daylight 3x2 sheet, Stuttgart wet-dusk rear off/on, rear34, and side views in parallel, plus 3x zoomed `ffmpeg` crops of windows, headlights, rear lights, and wheels into `proofs/car_review_<ts>/`; requires `BypassSandbox: true` on macOS):
  ```sh
  ./scripts/car-review.sh [--spec <path.json>] [--out-dir <dir>]
  ```
- **Car visual quality guardrails (Mandatory)**:
  - **Always inspect new car models/edits in neutral daylight (`--track proving_ground`)**, not only in Stuttgart's rain/dusk lighting.
  - **Always inspect lights, decals, and rear views in Stuttgart wet dusk (`--track stuttgart_cup_ring`, `--angle rear`, `rear34`, `side`, `--brakes on/off`)**: verify that LED bars conform flush to the body/wing, ground decals stay outside the wheel/bumper footprint, and `BrakeGlowLight` does not blow out wet asphalt.
  - **Inspect 3x zoomed `ffmpeg` crops before showing the user:** Crop close-ups of the cabin windows, front fascia, rear brake lights/exhausts, and wheels, inspect them with `read_file` (`MediaResolution: "high"`), and fix any jagged normals, z-fighting, UV bleed, or misaligned lights yourself first.
  - **Start at high quality first, then optimize down:** Keep initial triangle and texture budgets generous until the car passes visual sign-off; never run `./scripts/visual-check.sh --update` until the user explicitly approves the car's look.

## Persistence & Local State Side Effects
- **Native (`crates/game/src/persistence.rs`)**: When running from a source checkout (detected via `assets/car_design.json` in the working directory), `load_best_ghost` and `save_best_ghost` read and write `ghost_best.json` in the repo root (ignored by `.gitignore`). Otherwise they use OS app-data directories (`~/Library/Application Support/GT3 Cup Racer/ghost_best.json` on macOS, `%APPDATA%/GT3 Cup Racer/ghost_best.json` on Windows, `${XDG_DATA_HOME:-~/.local/share}/gt3-cup-racer/ghost_best.json` on Linux). Invalid or outdated-rules files are automatically removed on load.
- **Web (`wasm32`)**: Uses browser `localStorage` key `gt_cup_best_ghost_v2` (and removes legacy `gt_cup_best_ghost_v1`).
- **Which tools touch persistence**: Only the interactive `game` binary (`crates/game/src/main.rs`, launched via `./scripts/run-native.sh` or `./scripts/run-web.sh`) reads and writes ghost persistence. Headless and dev tools (`./scripts/record-proof.sh`, `./scripts/car-studio.sh`, `./scripts/car-snapshot.sh`, `./scripts/car-review.sh`, `./scripts/check.sh`, and `sim-bench`) do not read or write `ghost_best.json`.
- **Avoiding local state pollution**: Prefer `./scripts/record-proof.sh`, `./scripts/car-snapshot.sh`, `./scripts/car-review.sh`, and `./scripts/check.sh` for verification. If you run `./scripts/run-native.sh`, remove `ghost_best.json` afterward if you do not want a local ghost carried into subsequent interactive runs.

## Reading `sim-bench` Telemetry
- **Lap 1 / Lap 2 times**: Both are flying laps around Stuttgart Cup Ring (~1,316 m) because `GameSession` spawns in a flying-start run-up. Target ~40–52s.
- **Peak rear slip (deg)**: ~5.5 deg during clean stock bot driving and > 18 deg in the oversteer stress test (verifying the rear breaks traction when pushed too hard).
- **Off-track %**: Should remain near `0%` for clean bot laps (`<= 0.5%` in `bench-baseline.json`); spikes indicate track-width or bot braking/lookahead regressions.
- **Determinism**: Verifies bit-identical final state from identical inputs.
- **Baseline & JSON modes**: `./scripts/check.sh fast` runs `sim-bench --check-baseline` against `bench-baseline.json` (tight cross-platform float tolerances on all stock metrics and 27/27 slide recoveries). Use `--json` for machine-readable output, or `--update-baseline` when intentionally changing physics/bot behavior (review `bench-baseline.json` in your diff).

## Key Tuning Knobs
- **Vehicle handling & balance**: `CarParams` in `crates/sim/src/car/params.rs`
  - `rear_weight_bias`: Rear static weight share (higher = stronger traction & livelier rear rotation).
  - `lateral_grip_front` / `lateral_grip_rear`: Peak cornering grip multipliers.
  - `post_peak_grip_ratio`: Grip retained past peak slip angle (lower = sharper snap oversteer; higher = progressive catchable slide).
  - `peak_slip_angle`: Slip angle (radians) at peak lateral grip.
  - `max_engine_force`, `max_brake_force`, `brake_bias_front`: Straight-line punch and trail-brake rotation.
- **Track layout & surfaces**: `crates/sim/src/track/`
- **Car paint & future custom shaders**: `gt_metallic_paint_material` in `crates/game/src/car_mesh/runtime/materials.rs`. Bevy 0.20 uses `StandardMaterial` metallic + clearcoat out of the box and supports WESL (`.wesl`) `MaterialExtension` shaders for custom metallic flake or livery effects.
