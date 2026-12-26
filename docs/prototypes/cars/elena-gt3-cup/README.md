# Elena GT3 Cup #94: Silhouette Redesign

**Status:** `implemented`

![Elena GT3 Cup #94 Silhouette Redesign](./concept.jpg)

## Concept Summary

An original fictional neo-retro GT3 coupe (**Elena GT3 Cup #94**) designed with an original fictional-marque philosophy: inspired by rear-engine German GT coupes with rounded organic curves and twin raised front fenders, while deliberately breaking away from trademarked real-world rear-engine and mid-engine GT coupe signatures (zero real-world logos, crests, or 1:1 likeness).

## Silhouette & Visual Breakdown

- **Front End & Twin Fenders:** Compact rounded front overhang; two raised rounded front fender ridges flanking a visibly lower recessed center hood; neo-retro horizontal narrow rectangular dual-lamp LED headlights inside dark chamfered recessed pockets; wide hexagonal/trapezoidal lower front intake with carbon splitter and vertical outer air-curtain slits.
- **Roofline, Rear Window & Side Profile:** Sculpted fastback roofline with dark matte-black horizontal motorsport louvers over the rear fastback glass; slightly kinked angular rear quarter window (replacing the teardrop DLO); clean sculpted lower-door aero channel with yellow accent stripe flowing into wide muscular rear haunches (no vertical mid-engine side scoop behind the door).
- **Rear End & Lighting:** Smoothly rounded wide rear haunches wrapping around the rear corners; undercut rear bumper tapering toward the black carbon rear diffuser (eliminating the flat vertical rear slab); dual parallel full-width glowing red LED tail light bars; split/notched ducktail lip under the swan-neck carbon wing (with wing brake light); twin wide-spaced trapezoidal exhaust tips.
- **Livery & Wheels:** Preserved `#94` metallic crimson red, white center racing stripe, yellow lower side accent, and white door roundels with black `94`, paired with a cleaner white front wrap framing the twin front fenders, 5-spoke dark metallic center-lock wheels, yellow calipers, and carbon side mirrors.

## Engine & Architecture Notes

- Move car geometry into per-model procedural Rust builders (analogous to `crates/sim/src/track/circuits/`) dispatched by a `CarModelId` enum (starting with `CarModelId::ElenaGt3Cup`), freeing future distinct car archetypes from a single shared geometry schema.
- Slim `assets/car_design.json` down to model selection plus look, livery, materials, and lights configuration, keeping `car-studio` hot-reload, `car-snapshot`, and `crates/game/src/persistence.rs` source-checkout detection intact.
- Keep every `.rs` file within the 600-line `max_file_lines` ratchet (noting `crates/game/src/car_mesh/runtime/spawn.rs` is near the limit and should stay slim or be split cleanly), maintain `game --lib` coverage above `93.1%` in `quality-ratchet.json`, and preserve `wasm32` WebGL2 parity.

## Phased Implementation Plan

### Guiding Constraints
- **Zero `crates/sim` physics changes:** Simulation parameters and `sim-bench` baselines remain untouched.
- **Ratchet and WebGL2 parity:** Keep every `.rs` file at or below 600 lines, zero `#[expect(...)]` attributes, `game --lib` line coverage at or above `93.1%`, and `wasm32-unknown-unknown` builds warning-free under `-D warnings`.
- **Original fictional identity:** Zero real-world automaker or model names, crests, or trademarks in player-facing defaults, comments, or docs (`Elena GT3 Cup #94`).

### Phase 1: Per-Model Car Architecture & Slim Look-Only JSON
**Goal:** Decouple car mesh geometry from `CarDesign` JSON so each car archetype has its own Rust builder while keeping JSON for look, livery, materials, and lights.

- Introduce `CarModelId` (default `ElenaGt3Cup`) and per-model geometry dispatch in `crates/game/src/car_mesh/`, moving shape parameters out of `crates/game/src/car_mesh/design/shape.rs` into dedicated model constants and builders under `crates/game/src/car_mesh/geo/`.
- Slim `CarDesign` in `crates/game/src/car_mesh/design/mod.rs`, `crates/game/src/car_mesh/design/look.rs`, and `assets/car_design.json` to `name` (`"Elena GT3 Cup #94"`), `model`, `lights`, `materials`, and `livery`.
- Scrub legacy real-world automaker/model references from `assets/car_design.json`, `crates/game/src/car_mesh/`, `crates/sim/src/car/`, and `AGENTS.md` in favor of `Elena GT3 Cup #94` and generic GT3 Cup phrasing.
- Keep `crates/game/src/car_mesh/runtime/hot_reload.rs`, `crates/game/src/car_mesh/runtime/spawn.rs`, `crates/game/src/car_mesh/runtime/ghost.rs`, and `crates/game/src/bin/car_studio/` compiling and passing all tests.
- **Verification:** Unit tests for `CarDesign` parsing/sanitization and `CarModelId` dispatch; `./scripts/check.sh full`.

### Phase 2: Sculpted Elena GT3 Cup Body Shell (Twin Fenders, Compact Nose, Rounded Undercut Rear)
**Goal:** Replace the squished-cuboid body shell with rounded 3D curves, pronounced twin front fenders, a compact nose, and a smoothly rounded, undercut rear.

- Rebuild the main body shell and underbody/wheel-wells in `crates/game/src/car_mesh/geo/body.rs` and `crates/game/src/car_mesh/geo/mod.rs` with rounded plan-view front/rear caps, pronounced twin raised front fender barrels flanking a recessed lower center hood, shorter compact nose, clean sculpted lower-door channel (no vertical mid-engine side scoop), wide rounded rear haunches, undercut rear bumper tapering toward the diffuser, and split/notched ducktail lip.
- **Verification:** Mesh validity and outward-normal unit tests in `crates/game/src/car_mesh/geo/mod.rs`; `./scripts/car-snapshot.sh` (outside sandbox on macOS) inspected via `read_file`; `./scripts/check.sh full`.

### Phase 3: Fastback Cabin, Kinked Quarter Windows, and Rear Window Louvers
**Goal:** Give the greenhouse an original neo-retro GT profile with clean fastback flow and rear window louvers.

- Update `crates/game/src/car_mesh/geo/cabin.rs` to blend the fastback roofline smoothly into the wide rear haunches, give the side greenhouse a crisp upswept/kinked rear quarter window silhouette, and add dark matte-black horizontal motorsport louvers over the rear fastback glass.
- **Verification:** Mesh validity tests plus `./scripts/car-snapshot.sh` visual inspection across all 6 panels; `./scripts/check.sh full`.

### Phase 4: Neo-Retro Horizontal LED Headlights, Dual Parallel Rear LED Bars, and Aero/Exhaust Kit
**Goal:** Implement the signature Elena GT3 Cup lighting and aero details across front, rear, and exhausts.

- Update `crates/game/src/car_mesh/geo/lights.rs` for horizontal narrow rectangular dual-lamp LED headlights inside dark chamfered fender pockets and dual parallel full-width glowing red LED tail light bars (with brake-glow emission and wing brake light).
- Update `crates/game/src/car_mesh/geo/aero.rs` and `crates/game/src/car_mesh/runtime/spawn.rs` for the wide hexagonal/trapezoidal front bumper intake with vertical air-curtain blades, carbon splitter/diffuser, swan-neck wing fitment, and twin wide-spaced trapezoidal exhaust tips (updating exhaust flame positions to match).
- **Verification:** Unit tests for lights, aero, and spawn; `./scripts/car-snapshot.sh` visual inspection (especially `4 FRONT` and `5 REAR [BRAKE]`); `./scripts/check.sh full`.

### Phase 5: Livery UV Alignment, Visual Regression Update, and Proof Capture
**Goal:** Align the `#94` livery cleanly to the new body curves, update visual baselines, and record proof media.

- Tune UV mapping and front-wrap, stripe, and `#94` door-roundel alignment in `crates/game/src/car_mesh/geo/livery.rs` and `crates/game/src/car_mesh/geo/body.rs` so the white front wrap frames the twin front fenders and the yellow accent follows the lower-door channel.
- Run `./scripts/check.sh full`, inspect `./scripts/car-snapshot.sh` against `concept.jpg`, run `./scripts/visual-check.sh --update` (outside sandbox on macOS) for intentional car visual updates, capture a `./scripts/record-proof.sh --scenario showcase` clip and poster, and update prototype status to `implemented`.

## Implementation Handoff

- [Plan Car Prototype Skill](../../../../.agents/skills/plan-car-prototype/SKILL.md)
- [Create Car Prototype Skill](../../../../.agents/skills/create-car-prototype/SKILL.md)
- [Add Visual Test Skill](../../../../.agents/skills/add-visual-test/SKILL.md)
