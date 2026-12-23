---
name: add-track-prop
description: >-
  Workflow for adding or updating trackside props across `crates/sim/src/props/`
  and `crates/game/src/props/`. Use when introducing new prop kinds, spawn
  rules, collision/debris behavior, or Bevy mesh visuals.
---

# Add Track Prop Workflow

Use this procedure when adding a new trackside prop type or modifying prop
spawning, physics, or rendering across `crates/sim/src/props/` and
`crates/game/src/props/`.

## Steps

1. **Define simulation types, spawning, and physics in `crates/sim/src/props/`**:
   - Add or extend `PropKind` / `DebrisKind` in `crates/sim/src/props/types.rs`.
   - Place props along the track in `crates/sim/src/props/spawn.rs`.
   - Wire car-prop and debris collision/physics in
     `crates/sim/src/props/collision.rs`, `crates/sim/src/props/physics.rs`, and
     `crates/sim/src/props/debris.rs` (orchestrated by `PropWorld` in
     `crates/sim/src/props/mod.rs`).
   - Add unit tests in `crates/sim/src/props/tests.rs` covering spawn counts,
     reset determinism, and collision/impact events.
2. **Mirror assets, spawning, and transform sync in `crates/game/src/props/`**:
   - Add shared meshes and materials in `PropAssets`
     (`crates/game/src/props/assets.rs`).
   - Spawn entity hierarchies in `spawn_track_props`
     (`crates/game/src/props/spawn.rs`).
   - Sync sim `PropState`, `TrackProp`, and `DebrisChunk` transforms in
     `sync_track_props_system` (`crates/game/src/props/sync.rs`).
   - Add unit tests for pure visual helpers and verify `PropAssets` /
     `spawn_track_props` work in headless `World` tests.
3. **Run full workspace and coverage checks**:
   - Run `./scripts/check.sh full` (formatting, quality ratchet, `sim` and
     `game` tests, clippy, WASM check, and `coverage_floors`).
4. **Capture and inspect visual proof**:
   - Run `./scripts/record-proof.sh --scenario race --poster proofs/prop_check.png`
     with `BypassSandbox: true` (required on macOS for headless Metal GPU
     rendering).
   - Inspect `proofs/prop_check.png` with `read_file` to confirm prop placement,
     scale, and materials on track.
   - Include clickable links to the proof clip and poster in your final
     response.
