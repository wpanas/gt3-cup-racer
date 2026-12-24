---
name: add-track
description: >-
  Workflow for adding a new playable circuit across `crates/sim/src/track/circuits/`,
  `sim-bench`, `record-proof`, and `scripts/visual-check.sh`. Use when authoring a
  new track layout, registering it in `TrackId`, validating bot drivability, and
  verifying renders.
---

# Add Track Workflow

Use this procedure when adding a new playable circuit to the simulation and
registering it for selection in the pause menu, CLI tools, and visual checks.

## Steps

1. **Author the circuit in `crates/sim/src/track/circuits/<name>.rs`**:
   - Define `pub fn build() -> Track` using `Track::from_closed_catmull_rom(...)`
     and `TrackControlPoint` entries `(x, z, elevation_m, bank_deg)`.
   - Follow the **clockwise** loop convention in `(x, z)` starting at `(0.0, z0)`
     heading `+X` at sample 0.
   - Keep the start/finish straight flat (`elevation = 0.0`, `bank = 0.0`) with
     sufficient straightaway clearance for the pit complex, start gantry, and
     main grandstand.
   - Use the **banking sign convention**: `bank < 0` (`bank_deg < 0`) produces
     right-turn inward banking (outer edge higher than inner edge on clockwise
     right-hand corners); `bank > 0` banks inward for left-hand turns or
     off-camber on right-hand turns.
   - Choose sample count (`num_samples`) so sample spacing stays around
     `2.3-2.6 m/sample` (for example, `560` samples for ~1,316 m or `760`
     samples for ~1,800-2,000 m).
   - Ensure the spline is smooth and **non-self-intersecting**, with corner
     radii and curb/barrier clearances drivable by `BotDriver`.

2. **Register the circuit in `TrackId` (`crates/sim/src/track/circuits/mod.rs`)**:
   - Add `mod <name>;` and a new variant to `pub enum TrackId`.
   - Add the variant to `TrackId::ALL`.
   - Wire all `TrackId` methods:
     - `id(self)`: stable lowercase snake_case slug used in persistence and `--track`.
     - `name(self)`: human-readable circuit name shown in HUD, loading screen, and pause menu.
     - `banner_text(self)`: uppercase fascia banner text rendered on grandstands.
     - `approx_length_m(self)`: approximate circuit length in meters for UI display.
     - `default_atmosphere(self)`: default `AtmospherePreset` for this circuit.
     - `build(self)`: dispatch to `<name>::build()`.

3. **Validate physics and bot drivability**:
   - Run `./scripts/cargo.sh run -p sim --bin sim-bench -- --track <id>` to
     verify clean flying-lap completion, lap times, peak rear slip, and low
     off-track percentage.
   - Run `./scripts/check.sh fast` to confirm formatting, `quality-ratchet.py`,
     `sim` unit tests, `sim-bench --check-baseline`, and `sim` clippy all pass.

4. **Capture and inspect visual proofs**:
   - Run `./scripts/record-proof.sh --track <id> --scenario race --skip 1.5 --duration 1.5 --fps 15 --poster proofs/<id>_race.png --poster-only`
     with `BypassSandbox: true` (required on macOS for headless Metal GPU rendering).
   - Also capture an overhead layout check with `--camera overview`:
     `./scripts/record-proof.sh --track <id> --camera overview --scenario race --skip 10.0 --duration 1.5 --fps 15 --poster proofs/<id>_overview.png --poster-only`
     (`BypassSandbox: true`).
   - Inspect both posters with `read_file` to verify track surface, curbs,
     barriers, elevation/banking, props, and grandstand placement.

5. **Optional visual regression registration and full workspace check**:
   - If the circuit should have automated SSIM regression coverage, add
     `<id>_race` and `<id>_overview` targets to `scripts/visual-check.sh`
     (and `AGENTS.md`), then run `./scripts/visual-check.sh --update`
     (`BypassSandbox: true` on macOS).
   - Run `./scripts/check.sh full` to verify the full workspace, WASM build, and
     `coverage_floors` ratchet.
