---
name: plan-track-prototype
description: >-
  Workflow for turning an archived visual concept prototype in
  `docs/prototypes/tracks/<slug>/` into a codebase-verified, phased implementation
  plan, persisting it in the prototype README, and keeping prototype statuses
  synchronized.
---

# Plan Visual Prototype Implementation

Use this procedure when breaking an approved visual concept prototype in `docs/prototypes/tracks/<slug>/` into an actionable, dependency-ordered implementation plan before writing simulation or rendering code.

## Steps

1. **Sync and inspect the visual target vs. current baseline**:
   - Sync with `origin/main` via `./scripts/sync-main.sh` (`BypassSandbox: true` in worktrees).
   - Read `docs/prototypes/tracks/<slug>/README.md` and visually inspect `concept.jpg` (and any `v2.jpg` or `v3.jpg` iterations) with `read_file` (`MediaResolution: "high"`).
   - Visually inspect the matching current renders in `tests/visual-refs/` (such as `tests/visual-refs/zandvoort_race.png`, `tests/visual-refs/zandvoort_overview.png`, `tests/visual-refs/zandvoort_aerial.png`, `tests/visual-refs/stuttgart_overview.png`, or `tests/visual-refs/car_sheet.png`) side-by-side to list concrete visual deltas.

2. **Audit the codebase and ratchet constraints before designing phases**:
   - Use `crates/game/README.md` to locate owning modules across `crates/sim/src/track/`, `crates/game/src/track_mesh/`, `crates/game/src/textures/`, `crates/game/src/atmosphere/`, `crates/game/src/grandstands/`, `crates/game/src/props/`, `crates/game/src/wet_asphalt.rs`, and `crates/game/src/shaders/wet_asphalt.wesl`.
   - Check line counts (`wc -l`) on candidate `.rs` files against `max_file_lines` (`600`) in `quality-ratchet.json` and plan new focused submodules when a file would approach the limit.
   - Follow existing data-driven dispatch patterns (enums and profile structs such as `AtmosphereProfile`, `AsphaltTextureKind`, `GrassTextureKind`) so new visuals stay isolated from unaffected circuits and `proving_ground`.
   - Respect the `crates/sim` vs. `crates/game` boundary: keep `crates/sim` untouched unless physics or spline geometry actually changes (preserving `sim-bench` baselines), and batch static scenic geometry in `crates/game/src/track_mesh/` with `merge_transformed_meshes` for `wasm32` WebGL2 parity.

3. **Draft a dependency-ordered phased plan**:
   - Open with a **Guiding Constraints** section (`crates/sim` boundary, zero regressions on other circuits and `proving_ground`, `quality-ratchet.json` file-size/coverage/lint rules, and `wasm32` WebGL2 performance parity).
   - Split work into 4 to 6 independently shippable phases ordered from foundational backdrop to foreground polish (for example: terrain/surface palette, vegetation/scenery dressing, safety structures, hero architecture, horizon/atmosphere, shader polish and final visual sign-off).
   - For each phase, specify: **Goal**, exact repo-relative files, new submodules, or symbols to touch, and **Verification** (unit tests for pure helpers, `./scripts/check.sh full`, targeted poster inspection or `./scripts/visual-check.sh --only <target>`).
   - Include a final phase covering full `./scripts/check.sh full`, non-target `./scripts/visual-check.sh` SSIM verification (`>= 0.985`), `./scripts/visual-check.sh --update --only <targets>` (outside sandbox on macOS), `./scripts/record-proof.sh` proof capture, and updating status to `implemented`.

4. **Review, persist, and sync prototype statuses**:
   - Present the plan to the user for review before editing implementation code (unless asked to proceed directly).
   - When preserving the plan in the prototype doc, add a `## Phased Implementation Plan` section to `docs/prototypes/tracks/<slug>/README.md` before `## Implementation Handoff`.
   - Keep status values (`concept`, `refined`, `in-progress`, `implemented`) synchronized across both `docs/prototypes/tracks/<slug>/README.md` and the index table in `docs/prototypes/README.md`.

5. **Verify documentation hygiene**:
   - Use only repo-relative paths (zero absolute local filesystem paths) and zero em-dashes.
   - Run `./scripts/check.sh docs` to confirm all repo paths and symbol references pass `quality-ratchet.py check-docs`.
