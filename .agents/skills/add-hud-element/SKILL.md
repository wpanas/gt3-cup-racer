---
name: add-hud-element
description: >-
  Workflow for adding or updating HUD widgets in `crates/game/src/hud/`.
  Use when adding telemetry readouts, timing indicators, minimap elements,
  or screen overlays while keeping `game --lib` test coverage high.
---

# Add HUD Element Workflow

Use this procedure when adding or modifying HUD panels, indicators, or overlays
under `crates/game/src/hud/`.

## Steps

1. **Choose the right HUD submodule**:
   - `crates/game/src/hud/timing.rs`: lap timer, best lap, delta, sector/finish
     banners.
   - `crates/game/src/hud/telemetry.rs`: gear, speed, RPM shift LEDs, slip, and
     pedal bars.
   - `crates/game/src/hud/minimap.rs`: track minimap projection and car/ghost
     markers.
   - `crates/game/src/hud/overlays.rs`: start prompt, camera/audio hints, and
     status overlays.
   - `crates/game/src/hud/vignette.rs`: impact vignette overlay.
   - Wire new spawn/sync calls through `spawn_hud` and `HudSystems` in
     `crates/game/src/hud/mod.rs`, reusing shared palette constants (`PANEL_BG`,
     `SUBTLE_BORDER`, `SUBTLE_TEXT`) and `Cached<T>` change detection.
2. **Extract pure helpers for unit testability**:
   - Put formatting, threshold, color, and layout math in pure helper functions
     so unit tests can cover them without a window or GPU.
   - Add `#[cfg(test)] mod tests` coverage in the submodule and verify the
     headless schedule test in `crates/game/src/hud/mod.rs` passes without
     query conflicts.
   - Keep every file `<= 600` lines with zero `#[expect]` attributes.
3. **Run full workspace and coverage checks**:
   - Run `./scripts/check.sh full` (workspace tests, clippy, WASM check, and
     `coverage_floors` ratchet).
   - If `game --lib` coverage rises, bump `coverage_floors` in
     `quality-ratchet.json` accordingly.
4. **Capture and inspect visual proof**:
   - Run `./scripts/record-proof.sh --scenario race --poster proofs/hud_check.png`
     with `BypassSandbox: true` (required on macOS for headless Metal GPU
     rendering).
   - Inspect `proofs/hud_check.png` with `read_file` to verify layout, contrast,
     and non-overlapping panels.
   - Include clickable links to the proof clip and poster in your final
     response.
