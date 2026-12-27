---
name: plan-car-prototype
description: >-
  Workflow for turning an approved car concept prototype in
  `docs/prototypes/cars/<slug>/` into a codebase-verified implementation plan
  using Multi-View Meshy.ai + Blender (`import-meshy-car`) or procedural Rust
  under `crates/game/src/car_mesh/`, persisting it in the prototype README,
  and keeping prototype statuses synchronized.
---

# Plan Car Prototype Implementation

Use this procedure when breaking an approved car visual concept in `docs/prototypes/cars/<slug>/` into an actionable, dependency-ordered implementation plan before modifying `crates/game/src/car_mesh/`.

## Recommended Car Asset Pipeline

For high-fidelity organic car silhouettes matching a 6-panel concept sheet (`concept.jpg`):
1. `create-car-prototype` -> generate and approve `docs/prototypes/cars/<slug>/concept.jpg`.
2. `prepare-3d-multiview` -> slice `concept.jpg` into clean `1024x1024` Multi-View PNGs (`out/transparent/` and `out/gray_bg/`) with `qc_preview.png` verification.
3. Generate `*_split.glb` and `*_textured.glb` in Meshy.ai (or equivalent Image-to-3D tool).
4. `import-meshy-car` -> process in Blender (split geometry + Cycles PBR re-bake + `EDGE_SPLIT` glass + curved `brake_lights`), wire into `crates/game/src/car_mesh/`, and inspect in neutral daylight (`--track proving_ground`) + 3x zoomed crops before updating baselines.

## Steps

1. **Sync and inspect the visual target vs. current baseline**:
   - Sync with `origin/main` via `./scripts/sync-main.sh` (`BypassSandbox: true` in worktrees).
   - Read `docs/prototypes/cars/<slug>/README.md` and visually inspect `concept.jpg` (and any `v2.jpg` or `v3.jpg` iterations) with `read_file` (`MediaResolution: "high"`).
   - Visually inspect `tests/visual-refs/car_sheet.png` side-by-side to list concrete silhouette, lighting, greenhouse, aero, and livery deltas.

2. **Audit `car_mesh` and ratchet constraints before designing phases**:
   - Inspect `crates/game/src/car_mesh/` (`design/`, `geo/`, `runtime/`) and `crates/game/src/bin/car_studio/`.
   - Check line counts (`wc -l`) on candidate `.rs` files against `max_file_lines` (`600`) in `quality-ratchet.json` and plan focused submodules when a file approaches the limit.
   - Keep `crates/sim` untouched unless vehicle handling or wheelbases change (preserving `sim-bench` baselines), and keep `assets/car_design.json` focused on look, lights, and material parameters while model geometry lives in `assets/models/<slug>.glb` and `crates/game/src/car_mesh/geo/models/`.
   - Ensure `wasm32` WebGL2 parity and zero real-world automaker/model names or crests.

3. **Draft a dependency-ordered phased plan**:
   - Open with **Guiding Constraints** (`crates/sim` boundary, `quality-ratchet.json` file-size/coverage/lint rules, `wasm32` WebGL2 parity, and brand-free fictional naming).
   - Split work into 4 to 5 independently shippable phases (Multi-View + Image-to-3D prep, Blender split-geometry & Cycles PBR re-bake, `car_mesh` GLB/PBR integration, daylight + zoomed visual sign-off, and final checks/baselines).
   - For each phase, specify **Goal**, exact repo-relative files or symbols to touch, and **Verification** (unit tests, `./scripts/check.sh full`, `./scripts/car-snapshot.sh --track proving_ground` outside sandbox on macOS).
   - Include a final phase covering `./scripts/check.sh full`, `./scripts/check.sh perf` (updating `perf/budget-baseline.json` only after user sign-off), `./scripts/visual-check.sh --update` (outside sandbox on macOS), `./scripts/record-proof.sh --scenario showcase`, and updating prototype status to `implemented`.

4. **Persist and sync prototype statuses**:
   - Add or update `## Phased Implementation Plan` in `docs/prototypes/cars/<slug>/README.md` before `## Implementation Handoff`.
   - Keep status values (`concept`, `refined`, `in-progress`, `implemented`) synchronized across both `docs/prototypes/cars/<slug>/README.md` and `docs/prototypes/README.md`.

5. **Verify documentation hygiene**:
   - Ensure zero em-dashes, zero real-world brand/model names, and zero absolute local filesystem paths appear in any tracked file.
   - Run `./scripts/check.sh docs` to confirm all repo paths and symbol references pass `quality-ratchet.py check-docs`.
