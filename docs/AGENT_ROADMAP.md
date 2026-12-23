# Agent-Effectiveness Roadmap

Improvements that make coding agents (and humans) more effective in this repo.
Captured from a codebase review on 2026-12-20 (against `origin/main` at `76502bb`).

**How to use:** pick one item per session, implement it, run the required
`./scripts/check.sh` gates, then update its **Status** below (and add a short
note with the commit/PR). Do not delete finished items; mark them `done`.

Status values: `todo` | `in-progress` | `done` | `dropped`

| ID | Item | Impact | Status |
| --- | --- | --- | --- |
| R1 | Fix doc drift in `AGENTS.md` + add drift guard | High | done |
| R2 | Turn `sim-bench` telemetry into hard assertions + baseline | High | done |
| R3 | Git unusable in default sandbox for worktrees | High | in-progress |
| R4 | Shared target cache thrashes with parallel worktrees | High | done |
| R5 | Module map + `//!` docs for `crates/game` | Medium | done |
| R6 | Concise, actionable `check.sh` output | Medium | done |
| R7 | Pin the Rust toolchain | Medium | done |
| R8 | Automated visual regression for proofs/snapshots | Medium | done |
| R9 | Cheaper, path-aware `pre-push` hook | Medium | done |
| R10 | `scripts/doctor.sh` environment check | Small | done |
| R11 | Task-specific skills (handling, HUD, props) | Small | done |
| R12 | Document persistence side effects | Small | done |
| R13 | Zero-warnings rule: agents clean up all warnings | Medium | done |

---

## High impact

### R1. Fix doc drift in `AGENTS.md` and add a drift guard
Agents trust `AGENTS.md` literally; stale facts send them in the wrong direction.

Findings at review time:
- References non-existent paths: `crates/sim/src/car.rs`, `crates/sim/src/track.rs`,
  `crates/game/src/car_mesh.rs`. Actual locations: `crates/sim/src/car/params.rs`
  (`CarParams`), `crates/sim/src/track/`, `crates/game/src/car_mesh/runtime/materials.rs`
  (`gt_metallic_paint_material`).
- Claims `[profile.dev]` optimizes hot deps at `opt-level = 2`. In reality that is
  the `[profile.dev-play]` profile (used by `run-native.sh` / `record-proof.sh`);
  `dev` is `opt-level = 0` everywhere.
- Describes grandfathered `file_line_caps` / `expect_caps`, but both are now empty
  in `quality-ratchet.json`. The `.agents/skills/refactor-module` skill is framed
  around those caps and should be generalized (e.g. "split any file approaching
  600 lines").

Proposed work:
- Correct the facts above.
- Add a check (in `check.sh quality`, via `quality-ratchet.py` or a new script)
  that every backticked repo path in `AGENTS.md` and `.agents/skills/**/SKILL.md`
  exists, and that referenced symbols (e.g. `CarParams`, `gt_metallic_paint_material`)
  are greppable.

### R2. Turn `sim-bench` telemetry into hard assertions plus a committed baseline
`crates/sim/src/bin/sim_bench.rs` only asserts: 2 laps finished, off-track < 5%,
oversteer slip 18-60 deg, no wall hit, determinism.

Not enforced although `AGENTS.md` documents targets:
- Lap time ~40-52 s.
- Clean-lap peak rear slip ~6-14 deg (review run printed **5.5 deg** and passed).
- Keyboard-stability slips (printed only).
- Slide recovery count (only printed with `--preset`).

Suspicious: Lap 1 and Lap 2 are bit-identical (47.533 s) although documented as
standing-start vs flying lap. Either the bench or the doc is wrong; investigate.

Proposed work:
- Commit `bench-baseline.json` with bounds/tolerances per metric (and per preset).
- Add `--json` output and `--check-baseline` mode printing a compact diff, e.g.
  `lap1 47.53 -> 49.10 (+3.3%, tolerance 2%)`.
- Wire `--check-baseline` into `check.sh fast`; add an explicit
  `--update-baseline` for intentional tuning changes (reviewed in diffs).

### R3. Git is unusable in the default sandbox for worktrees
In a worktree, `.git` is a file pointing to
`<main-repo>/.git/worktrees/<name>`, outside the
workspace. Sandboxed `git status` / `git diff` / `git log` fail with
`fatal: not a git repository`, so agents work blind or repeatedly request
unsandboxed runs.

Proposed work:
- Allow read/write to the main repo `.git` directory in the agent sandbox config
  (user-side setting), and/or
- Document the limitation and the sanctioned workaround in `AGENTS.md`.

Progress:
- Upstream bug: https://github.com/google-antigravity/antigravity-cli/issues/1988
  (sandbox blocks the linked-worktree gitdir). Fix upstream is pending; until then
  the workaround below applies.
- Reported workaround: `write_file(<main-repo>/.git)` allow rule, effective on
  `agy` >= 1.5.30 (a read-only grant is not enough for `git add` / `commit`).
  Not confirmed in the desktop app yet.
- [x] Documented in `AGENTS.md` ("Git Inside the Sandbox (Worktrees)").
- [ ] User adds Antigravity permission allow rule
  `write_file(<main-repo>/.git)` (sandbox mounts
  `write_file` paths read-write; see https://antigravity.google/docs/sandbox).
- [ ] Verify sandboxed `git status` / `git commit` work in a worktree, then mark `done`.

### R4. Shared target cache thrashes with parallel worktrees
`scripts/env.sh` deletes `sim`/`game` build fingerprints whenever a different
worktree builds (`.last-worktree` marker). Two agents in two worktrees invalidate
each other on every build and also serialize on Cargo's target-dir lock.

Findings (Cargo `1.100.1`, macOS):
- Per-worktree `CARGO_TARGET_DIR` is not viable on this machine: ~60 worktrees
  exist, the shared cache is already ~15 GiB (`target`) + ~9.1 GiB
  (`target-record-proof`), and only ~39 GiB of disk is free.
- `sccache` (`0.21.0`) still fails with `Operation not permitted` inside the
  terminal sandbox.
- Cargo `1.100.1` does **not** include the worktree source path in local crate
  unit hashes (`debug/build/<crate>/<hash>`), both with a shared
  `CARGO_TARGET_DIR` and with a shared `build.build-dir`. Removing invalidation
  causes switching worktrees to silently run the other worktree's stale binary.
- Worse, the old `.last-worktree` invalidation ran with no lock and wiped
  `sim`/`game` across every profile/target directory. In a concurrent 2-worktree
  `./scripts/check.sh fast` run, the second worktree blocked on Cargo's lock,
  skipped compiling its own `sim`, and silently ran the first worktree's binary.

Implemented fix (`scripts/env.sh`, `scripts/check.sh`, `scripts/cargo.sh`):
- Track `.last-worktree` **per profile/target scope** (`debug`, `dev-play`,
  `release`, `wasm32-unknown-unknown`, `wasm-dev`, `wasm-release`,
  `llvm-cov-target`) so `check.sh fast` no longer wipes `dev-play`, `wasm*`, or
  `llvm-cov-target` artifacts.
- Serialize cache invalidation and Cargo invocations under an exclusive
  `fcntl.flock` advisory lock (`$CARGO_TARGET_DIR/.worktree.lock`) via
  `gt3_with_cache_lock` in `scripts/env.sh` so concurrent worktrees cannot
  delete artifacts mid-build or silently execute another worktree's binary.
- Zero extra disk usage.

Benchmark (`./scripts/check.sh fast`, 2 worktrees, Cargo `1.100.1`):
- Warm same-worktree: `1.59s` before -> `1.64s` after.
- Worktree switch: `3.83s` before (wiped all profiles) -> `2.77s` after
  (invalidated `debug` only).
- 2 concurrent worktrees: `2.82s` before (WT2 never compiled its own `sim` and
  ran WT1's binary) -> `6.66s` after (both worktrees cleanly serialized,
  invalidated `debug`, and compiled/tested their own `sim`).

---

## Medium impact

### R5. Module map and `//!` docs for `crates/game`
`crates/game` is ~25k lines across ~24 directories; at review time 117 of 123
`.rs` files had no `//!` module doc.

Proposed work:
- Add a one-line `//!` purpose to every module.
- Add an "Where to change X" table (HUD, camera, audio, track mesh, props,
  grandstands, effects, persistence, loading, dev presets) to `AGENTS.md` or a
  `crates/game/README.md`.
- Optionally enforce "first line is `//!`" in `quality-ratchet.py` as a ratchet.

### R6. Concise, actionable `check.sh` output
Full cargo test logs flood agent context.

Proposed work:
- Add a quiet mode (e.g. `CHECK_QUIET=1` or `--summary`) printing one line per
  step (pass/fail + duration), and on failure only the first error block.
- Print remediation hints, e.g. coverage below floor ->
  `./scripts/cargo.sh llvm-cov -p <crate> --lib --show-missing-lines`.

### R7. Pin the Rust toolchain
No `rust-toolchain.toml`; CI uses `dtolnay/rust-toolchain@stable` (local was
cargo 1.100.1 at review time). A new stable can add clippy lints that break
`-D warnings` with no code change.

Proposed work:
- Add `rust-toolchain.toml` (channel, `clippy`, `rustfmt`, `llvm-tools-preview`,
  `wasm32-unknown-unknown`), make CI honor it, bump deliberately.

### R8. Automated visual regression for proofs and snapshots
Visual verification depends on the agent eyeballing a PNG via `read_file`.

Proposed work:
- Commit reference posters for deterministic scenarios / car angles.
- Add a perceptual diff mode to `record-proof` / `car-snapshot` with a threshold
  that emits pass/fail and a diff image under `proofs/`.

### R9. Cheaper, path-aware `pre-push` hook
`.githooks/pre-push` always runs `check.sh full` (including coverage). Slow hooks
tempt agents toward workarounds.

Proposed work:
- Make it path-aware like `pre-merge-commit` (only `full` when changes touch
  outside `crates/sim`; `fast` otherwise; skip for docs-only pushes).

---

## Small

### R10. `scripts/doctor.sh`
Single command that checks for `cargo-llvm-cov`, `trunk`, `ffmpeg`,
`wasm32-unknown-unknown` target, installed hooks (`core.hooksPath`), shared cache
writability, and Metal GPU availability; prints exact fix commands.

### R11. Task-specific skills
Add `.agents/skills/` entries for common workflows:
- **tune-handling**: capture bench baseline -> edit `CarParams` -> `sim-bench`
  diff -> `record-proof.sh --scenario oversteer --poster ...`.
- **add-hud-element**: where HUD lives, pure-helper + unit-test pattern,
  proof capture.
- **add-track-prop**: sim collision (`crates/sim/src/props`) + game sync
  (`crates/game/src/props`).

### R12. Document persistence side effects
Document where `ghost_best.json` (native) and `localStorage` (web) are written,
which tools/scripts touch them, and how agents avoid polluting local state.

### R13. Zero-warnings rule
Agents must leave the build with **zero warnings**, including ones they did not
introduce. Never ignore a warning as "pre-existing" or "unrelated"; fix it in
the same change (or a small separate commit).

Known warning at creation time: unused imports `GhostCarRoot` and `PlayerCarRoot`
in `crates/game/src/car_mesh/runtime/hot_reload.rs:8` (shows up in
`cargo check -p game --target wasm32-unknown-unknown`, not in native clippy).

Proposed work:
- Add the rule to `AGENTS.md` (next to the Zero-Tolerance Policy).
- Make the checks enforce it: the wasm step in `check.sh` should fail on warnings
  (e.g. `RUSTFLAGS="-D warnings"` or `cargo clippy --target wasm32-unknown-unknown
  -- -D warnings`), and CI should do the same.
- Fix the existing warning above.

---

## Change log
- 2026-12-20: Roadmap created from agent-effectiveness review.
- 2026-12-20: R3 in progress: sandbox git workaround documented in `AGENTS.md`.
- 2026-12-21: Added R13 (zero-warnings rule).
- 2026-12-21: R3 linked to upstream issue antigravity-cli#1988.
- 2026-12-21: R1 done: fixed stale paths and profile description in `AGENTS.md`, generalized `.agents/skills/refactor-module/SKILL.md`, removed `file_line_caps`/`expect_caps`/`tighten`, and added an independent `./scripts/check.sh docs` drift guard in `.githooks/pre-commit` and `.github/workflows/docs.yml`.
- 2026-12-21: R4 done: scoped `.last-worktree` markers per profile/target and serialized shared-cache access with `fcntl.flock` (`scripts/env.sh`, `scripts/check.sh`, `scripts/cargo.sh`) after proving Cargo `1.100.1` collides on local crate hashes across worktrees.
- 2026-12-23: Batch 1 done (R5, R6, R9, R10, R11, R12, R13): added `//!` module doc headers across `crates/` with `quality-ratchet.py` enforcement and `crates/game/README.md` (R5), added `--summary` / `CHECK_QUIET=1` and remediation hints to `scripts/check.sh` (R6), made `.githooks/pre-push` path-aware (R9), added `scripts/doctor.sh` (R10), added `tune-handling`, `add-hud-element`, and `add-track-prop` skills (R11), documented ghost persistence side effects in `AGENTS.md` (R12), and fixed `wasm32` unused-import warnings in `hot_reload.rs` with `-D warnings` enforced in `check.sh wasm` (R13).
- 2026-12-23: R7 done: pinned Rust `1.100.1` (`clippy`, `rustfmt`, `llvm-tools-preview`, `wasm32-unknown-unknown`) in `rust-toolchain.toml`, updated `.github/workflows/ci.yml` and `.github/workflows/pages.yml` to honor `rust-toolchain.toml` via `rustup show active-toolchain`, and documented in `AGENTS.md`.
- 2026-12-23: R2 done: added `--json`, `--check-baseline`, and `--update-baseline` to `sim-bench`, committed `bench-baseline.json` for `stock` with tight cross-platform float tolerances, wired `--check-baseline` into `scripts/check.sh fast`, and corrected Lap 1/Lap 2 flying-lap docs in `AGENTS.md` and `tune-handling/SKILL.md`.
- 2026-12-23: R8 done: added `scripts/visual-check.sh` (`ffmpeg` SSIM comparison + 4x amplified diff PNGs under `proofs/` + `--update`), committed compressed references in `tests/visual-refs/` (`car_sheet.png`, `race.png`, `oversteer.png`), added `.github/workflows/visual.yml` (Linux `lavapipe` CI check), and documented in `AGENTS.md`.
