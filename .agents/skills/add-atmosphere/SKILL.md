---
name: add-atmosphere
description: >-
  Workflow for adding a new weather and daytime preset across `AtmospherePreset`,
  `AtmosphereProfile`, HDR IBL cubemaps, sky dome, asphalt PBR/shader, VFX, and
  `record-proof`. Use when creating a new lighting/weather mode or tuning an
  existing atmosphere preset.
---

# Add Atmosphere Preset Workflow

Use this procedure when adding a new weather or time-of-day preset without
scattering `if/else` weather checks across rendering, VFX, or audio modules.

## Design Rule

Keep subsystems data-driven: add domain enum variants and fields to
`AtmosphereProfile` (`AsphaltTextureKind`, `TireVfxMode`, colors, intensities)
instead of branching on raw floats (`wetness > 0.1`) or paired booleans inside
`track_mesh`, `textures`, or `effects`.

## Steps

1. **Register the preset in `crates/sim/src/track/circuits/mod.rs`**:
   - Add the new variant to `pub enum AtmospherePreset` and `AtmospherePreset::ALL`.
   - Wire `id(self)`, `name(self)`, and `parse(query)`.
   - Assign it to any circuit in `TrackId::default_atmosphere(self)` if appropriate.

2. **Define the profile in `crates/game/src/atmosphere/profiles.rs`**:
   - Implement a dedicated constructor on `AtmosphereProfile` and wire it in
     `AtmosphereProfile::for_preset`.
   - Configure both native and `wasm32` lighting/ambient/IBL scales.
   - Choose `AsphaltTextureKind` (`WetPuddles` or `DryTarmac`, or add a new
     procedural generator in `crates/game/src/textures/surfaces.rs` if needed).
     Never reuse low-frequency puddle-blotched PBR maps for dry sunlit presets,
     because 24 m world-UV tiling makes baked puddles stand out under strong sun.
   - Choose `TireVfxMode` (`WetSpray` or `DrySmoke`) and set `rain_intensity`,
     `floodlights_enabled`, `car_headlights_enabled`, and audio levels.

3. **Add HDR IBL cubemap support in `crates/game/src/textures/env_map.rs`**:
   - Handle the new `AtmospherePreset` variant in `create_atmosphere_env_map`
     with sky/ground/sun radiance matching `profile.sky` so clearcoat car paint
     and glass reflect the new mood accurately.

4. **Check VFX thresholds when adding or tuning particle modes**:
   - In `crates/sim`, `front_slip` and `rear_slip` are normalized by `peak_slip_angle`
     (`1.0` = maximum grip before breakaway). Gate dry tire smoke well past peak grip
     (`rear_slip > 1.08` with `|rear_slip_angle| > 0.16 rad`, `front_slip > 1.38`) and
     require a sustained heat accumulator (`dry_smoke_heat`) so brief steering taps on
     straights never emit smoke.
   - Verify any entity respawn path (such as `poll_car_design_hot_reload_system` in
     `crates/game/src/car_mesh/runtime/hot_reload.rs` or track switching in
     `loading.rs`) reads `ActiveAtmosphere` so hot-reloads preserve atmosphere-driven
     settings like `car_headlights_enabled`.

5. **Verify code, WASM, and visual output**:
   - Run `./scripts/check.sh --summary full` to verify `sim`, `game`, `clippy`,
     `wasm32`, and `coverage_floors`.
   - Capture headless proofs with `BypassSandbox: true` using `--atmosphere <id>`:
     `./scripts/record-proof.sh --track <track> --atmosphere <id> --scenario race --duration 6 --poster proofs/<id>_race.png --out proofs/<id>_race.mp4`
     `./scripts/record-proof.sh --track <track> --atmosphere <id> --scenario oversteer --skip 2.1 --duration 1.0 --poster proofs/<id>_oversteer.png --poster-only`
   - Inspect the generated posters with `read_file` to verify lighting, sky,
     shadows, asphalt tiling, and particle density.
   - Run `./scripts/visual-check.sh` (`BypassSandbox: true`) first and update only
     failing targets (`--update --only <name>`) rather than running blanket `--update`.
