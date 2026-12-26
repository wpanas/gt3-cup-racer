---
name: create-car-prototype
description: >-
  Workflow for prototyping original fictional race cars using Nano Banana
  (`image-generator`), starting from a real-world inspiration archetype and
  systematically evolving proportions, lighting, greenhouse, and aero cues
  away from 1:1 replicas (original fictional-marque approach) before Rust procedural
  implementation.
---

# Create Car Prototype Workflow

Use this procedure when designing a new car archetype or redesigning an existing car silhouette before writing procedural mesh code in `crates/game/src/car_mesh/`.

## Steps

1. **Anchor to game style and 6-panel reference**:
   - Inspect `tests/visual-refs/car_sheet.png` using `read_file` (`MediaResolution: "high"`) so every concept matches the 16:9 3x2 contact sheet layout (`1 FRONT 3/4`, `2 REAR 3/4`, `3 SIDE`, `4 FRONT`, `5 REAR [BRAKE]`, `6 TOP`), neutral grey asphalt proving ground with red/white curbs, and clean stylized mid-poly Bevy PBR rendering.
   - Establish the target silhouette proportions early: balanced race-car proportions (avoiding both photorealistic 1:1 licensed replicas and overly stubby toy-like caricatures) with clean, readable surfaces free of micro-clutter (no realistic door seams, handles, or real-world brand crests).

2. **Choose an inspiration archetype and apply the Original-Marque Differentiation Checklist**:
   - Pick a **fictional marque and model name** (for example, `Elena GT3 Cup #94`) with zero real-world brand names or badges.
   - Start from the general spirit/layout of an inspiration archetype (e.g. rear-engine German GT coupe, mid-engine Italian supercar, front-engine V8 GT), then deliberately transform at least four trademark-sensitive areas so the car owns an original identity:
     - **Front headlights and fascia**: Replace signature real-world lamp shapes and bumper intake layouts with an original lighting and grille theme (e.g., horizontal dual-lamp rectangular pods, hexagonal central intake, vertical air curtains).
     - **Rear lighting and tail**: Reimagine the tail-light signature (e.g., dual parallel full-width LED bars, split clusters), deck/spoiler profile (e.g., notched ducktail), and exhaust tip geometry/placement.
     - **Greenhouse (DLO) and side profile**: Alter the quarter-window contour (e.g., upswept/kinked trailing edge), C-pillar treatment, rear window louvers, side intakes, or lower-door character creases.
     - **Unintended-likeness check**: Verify that moving away from one real-world archetype does not accidentally land on a neighboring one (for instance, angled teardrop headlights plus a vertical side scoop behind the door drifting toward a mid-engine sibling coupe instead of a rear-engine coupe).

3. **Generate and iterate with `image-generator` (Nano Banana)**:
   - Invoke the `image-generator` subagent, passing `tests/visual-refs/car_sheet.png` as the style/layout anchor (and previous concept iterations when refining specific features).
   - Inspect every generated sheet with `read_file` (`MediaResolution: "high"`) across all 6 angles before presenting it to the user.
   - Iterate until the proportions, lighting signatures, and overall silhouette feel cohesive and unmistakably original.

4. **Archive and hand off to per-model Rust implementation**:
   - Save the approved 6-panel sheet to `docs/prototypes/cars/<slug>/concept.jpg` and write `docs/prototypes/cars/<slug>/README.md` with `Status: refined`, embedded preview, visual breakdown, and engine notes for per-model procedural Rust builders under `crates/game/src/car_mesh/`.
   - Register the prototype in `docs/prototypes/README.md`.
   - Hand off to `.agents/skills/plan-car-prototype/SKILL.md` to draft the phased implementation plan in `docs/prototypes/cars/<slug>/README.md`.

5. **Verify documentation hygiene and brand-free naming**:
   - Never write real-world automaker or model names in tracked repository files (prototype docs, skills, JSON, or Rust source/comments); describe inspiration generically by layout and era.
   - Ensure zero em-dashes and zero absolute local filesystem paths appear in any tracked file.
   - Run `./scripts/check.sh docs` to confirm all repo paths and symbol references pass doc-drift validation.
