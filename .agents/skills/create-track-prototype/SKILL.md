---
name: create-track-prototype
description: >-
  Workflow for generating, iterating on, and archiving in-game visual concept
  prototypes (circuits, atmospheres, shaders, HUD, props, or car designs) using
  Nano Banana (`image-generator`) anchored to existing `tests/visual-refs/`
  renders, saved under `docs/prototypes/tracks/<slug>/` for future refinement and
  implementation.
---

# Create Visual Prototype Workflow

Use this procedure when exploring ambitious visual or content ideas before writing simulation or rendering code, comparing multiple concept directions, or refining an existing prototype saved in `docs/prototypes/tracks/`.

## Steps

1. **Anchor to current game visuals and capabilities**:
   - Inspect relevant reference screenshots in `tests/visual-refs/` (such as `tests/visual-refs/zandvoort_overview.png`, `tests/visual-refs/race.png`, or `tests/visual-refs/car_sheet.png`) using `read_file` so the prototype matches the game's camera perspective, stylized PBR aesthetic, GT3 Cup car, and corner HUD.
   - Check the relevant codebase modules (`crates/sim/src/track/circuits/mod.rs`, `crates/game/src/atmosphere/profiles.rs`, `crates/game/src/shaders/wet_asphalt.wesl`) to ground the concept in Bevy 0.20 + WESL capabilities across both native Metal and `wasm32` WebGL2.

2. **Generate visual concepts with `image-generator` (Nano Banana)**:
   - Invoke the `image-generator` subagent (in parallel when proposing multiple concepts).
   - Reference the selected `tests/visual-refs/` images in the prompt (and the previous `docs/prototypes/tracks/<slug>/concept.jpg` when iterating on an existing prototype).
   - Specify 16:9 framing, camera angle, lighting/palette, signature geometry, VFX, and HUD details.
   - Inspect every generated image with `read_file` before presenting it to the user.

3. **Archive approved prototypes in `docs/prototypes/tracks/<slug>/`**:
   - Choose a short kebab-case `<slug>` (for example `spa-ardennes-mist`).
   - Copy the approved image into `docs/prototypes/tracks/<slug>/concept.jpg` (or `v2.jpg`, `v3.jpg` when saving follow-up iterations).
   - Create or update `docs/prototypes/tracks/<slug>/README.md` with:
     - `Status`: `concept`, `refined`, `in-progress`, or `implemented`.
     - Embedded preview (`![Title](./concept.jpg)`).
     - Concept summary, driving layout or feature scope, graphical effects breakdown, engine/architecture notes, and open questions.
     - Handoff links to the relevant implementation skills.
   - Register or update the prototype row in `docs/prototypes/README.md`.

4. **Handoff to implementation when ready**:
   - When the user decides to build a prototype, hand off to the appropriate planning and implementation skills:
     - `.agents/skills/plan-track-prototype/SKILL.md` for breaking an archived concept into a codebase-verified phased implementation plan.
     - `.agents/skills/add-track/SKILL.md` for circuit geometry and `BotDriver` validation.
     - `.agents/skills/add-atmosphere/SKILL.md` for `AtmospherePreset`, `AtmosphereProfile`, HDR IBL, sky, and shaders.
     - `.agents/skills/add-hud-element/SKILL.md` for HUD additions.
     - `.agents/skills/add-track-prop/SKILL.md` for trackside props.
     - `.agents/skills/add-visual-test/SKILL.md` for automated SSIM regression coverage.
   - Update the prototype's status to `in-progress` and then `implemented` as work lands.

5. **Verify documentation hygiene**:
   - Ensure zero absolute local filesystem paths or em-dashes appear in any tracked file.
   - Run `./scripts/check.sh docs` to confirm all repo paths and symbol references pass doc-drift validation.
