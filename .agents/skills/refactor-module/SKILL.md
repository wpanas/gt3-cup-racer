---
name: refactor-module
description: >-
  Workflow for refactoring oversized or grandfathered Rust files in this
  workspace into domain-aligned directory modules under the quality ratchet.
  Use when splitting a large `.rs` file (such as files in `quality-ratchet.json`
  `file_line_caps` or `expect_caps`) into a `<module>/` directory tree.
---

# Refactor Module Workflow

Use this procedure when splitting an oversized `.rs` file into a domain-aligned
`<module>/` directory tree (following `crates/sim/src/track/` and
`crates/sim/src/car/`).

## Steps

1. **Capture baseline behavior before editing**:
   - For `crates/sim` changes, run `./scripts/cargo.sh run -p sim --bin sim-bench`
     and record lap times, speed range, peak rear slip, and oversteer metrics so
     you can verify bit-identical default physics afterward.
   - Search all workspace usages of the module's public symbols (`grep -rn`) to
     ensure `mod.rs` preserves 100% backwards-compatible re-exports.
2. **Design a domain-aligned directory tree**:
   - Replace `<name>.rs` with `<name>/mod.rs` plus focused domain submodules
     (e.g., `params.rs`, `state.rs`, `collision.rs`, etc.), targeting ~100 to 400
     lines per file (strictly `<= 600` lines, zero `#[expect]` attributes).
   - Keep `<name>/mod.rs` as a concise orchestrator and public re-export hub.
3. **Avoid lint suppressions by grouping parameters**:
   - `crates/sim` enforces `clippy::too_many_arguments` (max 7),
     `too_many_lines <= 100`, and `cognitive_complexity <= 20`.
   - Pass small `Copy` or borrowed context structs (e.g., `StepKinematics`,
     `TireForceInputs`) instead of long scalar parameter lists.
4. **Include safe, behavior-preserving cleanups**:
   - Deduplicate repeated math/helper blocks into shared `pub(crate)` helpers.
   - Extract magic numbers into documented named constants.
   - When wiring up an unused tunable field, scale relative to its default
     constant so the default value is an exact identity (preserving existing
     presets and `sim-bench` telemetry).
5. **Organize tests**:
   - Colocate focused unit tests (`#[cfg(test)] mod tests`) inside each new
     submodule.
   - Move end-to-end integration tests to `<name>/tests.rs` (wired via
     `#[cfg(test)] mod tests;` in `mod.rs`) so no file approaches 600 lines.
6. **Format, tighten ratchet, and verify**:
   - Remove the old `<name>.rs` file and run `./scripts/cargo.sh fmt --all`.
   - Run `python3 scripts/quality-ratchet.py tighten` to remove the old file
     from `file_line_caps` and `expect_caps` in `quality-ratchet.json`.
   - Run `./scripts/check.sh fast` and confirm `sim-bench` metrics match the
     captured baseline.
   - Run `./scripts/check.sh full` (workspace tests, clippy, WASM, coverage).
   - If line coverage drops below `coverage_floors`, run
     `./scripts/cargo.sh llvm-cov -p <crate> --lib --show-missing-lines` to
     pinpoint uncovered lines in the new submodules and add unit tests.
   - If line coverage rose, bump `coverage_floors` in `quality-ratchet.json`
     to `floor(printed_pct * 10) / 10` (or `0.1` lower if the hundredths digit
     is `0`, since `cargo-llvm-cov` prints a rounded 2-decimal percentage while
     the ratchet checks the unrounded float), then re-run
     `./scripts/check.sh coverage`.

## Refactoring `crates/game/src/bin/` Binaries

- Replace `src/bin/<name>.rs` with `src/bin/<name>/main.rs` plus focused sibling
  modules, and update `[[bin]] path` in `crates/game/Cargo.toml`.
- When extracting shared native-only helpers (e.g., headless Bevy/GPU setup)
  into `crates/game/src/`, gate the module in `crates/game/src/lib.rs` with
  `#[cfg(not(target_arch = "wasm32"))]`.
- Library code counts toward `game --lib` `coverage_floors`, while binary code
  does not. Separate pure config builders and `App::new()` + `Assets<T>` helpers
  from GPU/window code so unit tests can keep coverage above the floor.
- For fast targeted `game` tests, pass `--features dev-fast`
  (`./scripts/cargo.sh test -p game --features dev-fast --lib <test>`) to reuse
  the cached dynamic-linked Bevy build.
- After refactoring rendering binaries (`car-studio`, `record-proof`), run
  `./scripts/car-snapshot.sh` or `./scripts/record-proof.sh` to verify visual
  output.
