---
name: add-visual-test
description: >-
  Workflow for adding or updating automated SSIM visual regression tests in
  `scripts/visual-check.sh` and `tests/visual-refs/`. Use when adding new
  visual features (HUD overlays, effects, track scenery, props, shaders, or
  camera presets) that need headless visual coverage.
---

# Add Visual Test Workflow

Use this procedure when adding a new visual feature or state that should be
covered by automated SSIM regression checks in `scripts/visual-check.sh`.

## Steps

1. **Check existing targets and scenarios first**:
   - Inspect `TARGETS` in `scripts/visual-check.sh` to see whether an existing
     reference already covers the area or if a new target is warranted.
   - Check `Scenario` and `CameraPreset` in
     `crates/game/src/bin/record_proof/cli.rs` and
     `crates/game/src/bin/record_proof/scenario.rs`. Many states can be
     captured by combining an existing scenario with `--skip`, `--duration`,
     and `--camera` (`wide`, `overview`, or `close`).

2. **Add a `record-proof` scenario only if needed**:
   - If no existing scenario drives the car or UI into the required state, add a
     new `Scenario` variant in `crates/game/src/bin/record_proof/cli.rs`,
     implement its input/setup in `crates/game/src/bin/record_proof/scenario.rs`,
     and wire any special headless handling in
     `crates/game/src/bin/record_proof/headless.rs`.
   - Add unit tests in `cli.rs` and `scenario.rs` for the new variant.
   - **Watch out for `--skip` vs Bevy effects**: `fast_forward_session` only
     steps `sim::GameSession`. Bevy-side pools (`SkidmarkPool`,
     `TerrainTrackPool`, `ParticlePool`, `SparkPool`, `ImpactShake`, and
     `GhostTrailPool`) only accumulate during live `--duration` frames, so set
     `--skip` at least 1.0 to 2.5 seconds before the target moment.

3. **Wire the target into `scripts/visual-check.sh`**:
   - Add the new target name to `TARGETS` and `print_usage`, and add its
     entry to `specs` in `build_render_cmd`.
   - `build_render_cmd` automatically passes `--poster-only --fps 15 --poster`
     so `record-proof` skips MP4 encoding, audio synthesis, and intermediate
     GPU frame rasterization (keeping CI fast under software Vulkan
     `lavapipe`). Feature, UI, and car targets pass `--track proving_ground`
     (which uses the frozen `test_neutral` atmosphere and minimal scenery) so
     playable-circuit tweaks do not invalidate unrelated baselines.
   - Prefer `--camera close` when testing small-area effects, props, or car
     details so visual regressions register clearly against the `0.985` SSIM
     threshold.

4. **Generate, inspect, and verify determinism**:
   - Generate the reference PNG with `BypassSandbox: true` (required on macOS
     for Metal GPU offscreen rendering):
     ```sh
     ./scripts/visual-check.sh --only <name> --update
     ```
   - When updating existing references after an intentional visual change, run
     `./scripts/visual-check.sh` first to see which targets actually fall below
     `0.985`, then run `--update --only <name>` only for those targets to avoid
     unnecessary binary diff churn.
   - Inspect `tests/visual-refs/<name>.png` with `read_file` to confirm
     framing, HUD state, and effects match the intended moment. Tune `--skip`
     and `--duration` and re-run `--update` if the timing is off.
   - Run `./scripts/visual-check.sh --only <name>` (with `BypassSandbox: true`)
     to verify the render is deterministic and passes SSIM `>= 0.985`.

5. **Update docs and run checks**:
   - Update the target list in `AGENTS.md` under
     `Automated visual regression (./scripts/visual-check.sh)`.
   - Run `./scripts/check.sh docs` (and `./scripts/check.sh --summary full` if
     any Rust files were modified).
