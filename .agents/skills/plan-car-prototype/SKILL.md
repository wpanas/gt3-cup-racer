---
name: plan-car-prototype
description: >-
  Workflow for turning an approved car concept prototype in
  `docs/prototypes/cars/<slug>/` into a codebase-verified, phased procedural
  Rust implementation plan under `crates/game/src/car_mesh/`, persisting it in
  the prototype README, and keeping prototype statuses synchronized.
---

# Plan Car Prototype Implementation

Use this procedure when breaking an approved car visual concept in `docs/prototypes/cars/<slug>/` into an actionable, dependency-ordered implementation plan before editing `crates/game/src/car_mesh/`.

## Steps

1. **Sync and inspect the visual target vs. current baseline**:
   - Sync with `origin/main` via `./scripts/sync-main.sh` (`BypassSandbox: true` in worktrees).
   - Read `docs/prototypes/cars/<slug>/README.md` and visually inspect `concept.jpg` (and any `v2.jpg` or `v3.jpg` iterations) with `read_file` (`MediaResolution: "high"`).
   - Visually inspect `tests/visual-refs/car_sheet.png` side-by-side to list concrete silhouette, lighting, greenhouse, aero, and livery deltas.

2. **Audit `car_mesh` and ratchet constraints before designing phases**:
   - Inspect `crates/game/src/car_mesh/` (`design/`, `geo/`, `runtime/`) and `crates/game/src/bin/car_studio/`.
   - Check line counts (`wc -l`) on candidate `.rs` files against `max_file_lines` (`600`) in `quality-ratchet.json` and plan focused submodules when a file approaches the limit.
   - Keep `crates/sim` untouched unless vehicle handling or wheelbases change (preserving `sim-bench` baselines), and keep `assets/car_design.json` focused on look, livery, materials, and lights while procedural model geometry lives in per-model Rust builders.
   - Ensure `wasm32` WebGL2 parity and zero real-world automaker/model names or crests.

3. **Draft a dependency-ordered phased plan**:
   - Open with **Guiding Constraints** (`crates/sim` boundary, `quality-ratchet.json` file-size/coverage/lint rules, `wasm32` WebGL2 parity, and brand-free fictional naming).
   - Split work into 4 to 5 independently shippable phases (architecture/dispatch, body shell sculpting, greenhouse/cabin, lights/aero/exhausts, livery UV alignment and visual verification).
   - For each phase, specify **Goal**, exact repo-relative files or symbols to touch, and **Verification** (unit tests, `./scripts/check.sh full`, and `./scripts/car-snapshot.sh` inspection outside sandbox on macOS).
   - Include a final phase covering `./scripts/check.sh full`, `./scripts/visual-check.sh --update` (outside sandbox on macOS), `./scripts/record-proof.sh --scenario showcase`, and updating prototype status to `implemented`.

4. **Persist and sync prototype statuses**:
   - Add or update `## Phased Implementation Plan` in `docs/prototypes/cars/<slug>/README.md` before `## Implementation Handoff`.
   - Keep status values (`concept`, `refined`, `in-progress`, `implemented`) synchronized across both `docs/prototypes/cars/<slug>/README.md` and `docs/prototypes/README.md`.

5. **Verify documentation hygiene**:
   - Ensure zero em-dashes, zero real-world brand/model names, and zero absolute local filesystem paths appear in any tracked file.
   - Run `./scripts/check.sh docs` to confirm all repo paths and symbol references pass `quality-ratchet.py check-docs`.
