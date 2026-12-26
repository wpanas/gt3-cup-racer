# Stuttgart Cup Ring: Night Rain Arena Upgrade

**Status:** `implemented`

![Stuttgart Cup Ring Night Rain Upgrade](./concept.jpg)

## Concept Summary

A major visual and environmental upgrade for **Stuttgart Cup Ring** (`stuttgart_cup_ring`) in **Night Rain** (`NightRain`), transforming the sparse dark hillside into a modern German motorsport arena with rich architectural lighting, volumetric rain atmosphere, and deeper wet-asphalt reflections.

## Graphical Effects Breakdown

- **Modern Motorsport Arena & Architecture:** Cantilevered glass-and-steel grandstand and pit pavilion with warm amber interior pit-bay glow, an illuminated glass pedestrian footbridge spanning the circuit with red/white LED fascia strips, and a tall glowing LED timing tower.
- **Volumetric Floodlights & Black Forest Mist:** Angled stadium floodlight masts casting soft volumetric light cones through diagonal falling rain streaks, illuminating a denser stylized Black Forest pine hillside wrapped in cool indigo rain mist.
- **Richer Wet-Asphalt Reflections & Spray:** Deeper glossy puddles and a damp racing groove reflecting overhead footbridge LEDs, warm grandstand light, bright cool-white headlights, and long crimson taillight streaks, paired with denser rooster-tail tire spray.

## Implementation Phases

### Agreed Design Decisions

- **Scope:** Track-scoped visual upgrades for Stuttgart Cup Ring (`stuttgart_cup_ring`) in `NightRain`, preserving Zandvoort's coastal dunes look while keeping reusable lighting, shader, and VFX mechanisms driven by `AtmosphereProfile`.
- **Landmark Placement:** Upgrade the Start/Finish complex (cantilevered grandstand, warm pit pavilion, tall LED timing tower, and glass pedestrian footbridge) and add a second illuminated glass pedestrian footbridge over the mid-lap overview curve so both `race` and `overview` camera angles showcase the architecture.
- **Terrain & Forest:** Replace Stuttgart's mowed-grass stripes with a darker natural mossy forest-floor texture (leaving Zandvoort's grass intact) and pack the surrounding hillsides with denser, multi-tiered stylized Black Forest pine groves batched for WebGL2.
- **Cross-Platform Volumetrics:** Use tapered additive floodlight cone meshes with soft radial/fresnel falloff, richer indigo distance/height fog in `AtmosphereProfile`, and denser angled rain streaks so native Metal and `wasm32` WebGL2 match closely.
- **Wet Asphalt Reflections:** Extend `WetAsphaltUniform` and `wet_asphalt.wesl` with a fixed array of world-space trackside light-strip emitters (footbridge LEDs, warm grandstand/pit bays, timing tower) alongside sharper puddles, longer headlight/taillight streaks, and denser rooster-tail tire spray.

### Phase 1: Black Forest Terrain, Dense Pine Canopy & Indigo Rain Mist

- **Goal:** Establish the moody Black Forest hillside backdrop before layering lighting and architecture.
- **Key Areas:**
  - `crates/game/src/textures/` and `crates/game/src/track_mesh/terrain.rs`: Add a darker mossy forest-floor grass texture variant for Stuttgart (replacing bold mowed stripes while keeping Zandvoort unchanged).
  - `crates/game/src/track_mesh/scenery.rs`: Upgrade `spawn_pine_groves` with multi-tiered stylized conifer silhouettes, higher density along both infield and outfield hillsides, and static mesh batching to stay within `wasm32` WebGL2 draw-call budgets.
  - `crates/game/src/atmosphere/profiles.rs`: Tune `NightRain` fog color, start/end distances, and ambient/key contrast for cool indigo hillside mist.
- **Verification:** `./scripts/check.sh full`, `./scripts/record-proof.sh` (`overview`, `race`, `stuttgart_aerial`), and `./scripts/visual-check.sh --update` (macOS with `BypassSandbox: true`).

### Phase 2: Volumetric Floodlights & Atmospheric Rain Streaks

- **Goal:** Add dramatic stadium floodlight beams cutting through angled night rain.
- **Key Areas:**
  - `crates/game/src/track_mesh/scenery.rs`: Upgrade floodlight masts with angled multi-lamp stadium head arrays and tapered additive volumetric light cones with soft radial/fresnel falloff (custom lightweight WESL shader or vertex-alpha gradient), gated by `AtmosphereProfile::floodlights_enabled`, plus warmer ground light pools.
  - `crates/game/src/effects/rain.rs`: Increase rain streak density, add wind-driven diagonal tilt, and tune brightness/visibility near floodlit areas.
- **Verification:** `./scripts/check.sh full` (including `wasm32` WebGL2 check), `./scripts/record-proof.sh` (`overview`, `race`), and `./scripts/visual-check.sh --update`.

### Phase 3: Hero Motorsport Arena Architecture (Grandstand/Pit Pavilion, Timing Tower & Glass Footbridges)

- **Goal:** Transform the circuit into a modern German motorsport arena with iconic illuminated landmarks.
- **Key Areas:**
  - `crates/game/src/grandstands/architecture.rs`, `materials.rs`, `placement.rs`, and `crates/game/src/track_mesh/structures.rs`: Upgrade the Start/Finish complex into a cantilevered glass-and-steel grandstand over warm amber-lit pit bays with continuous red/white LED fascia strips.
  - `crates/game/src/track_mesh/structures.rs`: Replace the existing pit tower with a taller multi-panel glowing LED timing tower at the end of the grandstand/pit complex.
  - `crates/game/src/track_mesh/structures.rs`: Add illuminated glass pedestrian footbridges with enclosed truss/glass walkways, red/white LED fascia strips, and side staircases spanning both the Start/Finish straight and the mid-lap overview curve (keeping clearances safe for cameras and track geometry).
- **Verification:** `./scripts/check.sh full`, `./scripts/record-proof.sh` (`race`, `overview`, `stuttgart_aerial`), and `./scripts/visual-check.sh --update`.

### Phase 4: Deeper Wet-Asphalt Reflections & Rooster-Tail Tire Spray

- **Goal:** Tie the illuminated architecture and rain atmosphere together on the track surface and behind the car.
- **Key Areas:**
  - `crates/game/src/wet_asphalt.rs` and `crates/game/src/shaders/wet_asphalt.wesl`: Add a compact fixed-size array of world-space trackside light-strip emitters to `WetAsphaltUniform` (populated from the footbridge red/white LEDs, warm grandstand/pit pavilion glow, and timing tower), increase glossy puddle vs. damp racing-groove contrast, and strengthen cool-white headlight and long crimson taillight puddle streaks.
  - `crates/game/src/effects/particles/`: Thicken and widen the rear rooster-tail tire spray in `TireVfxMode::WetSpray` to match the dramatic rain wake in `concept.jpg`.
- **Verification:** `./scripts/check.sh full`, `./scripts/record-proof.sh` (`race`, `overview`, `oversteer`), and `./scripts/visual-check.sh --update`.

## Engine & Implementation Notes

- Track spline and physics remain unchanged in `crates/sim/src/track/circuits/stuttgart.rs`.
- New architectural landmarks (glass footbridge, timing tower, pit bays) belong in `crates/game/src/track_mesh/` and `crates/game/src/grandstands/`.
- Volumetric floodlight cones and mist layers should be gated cleanly by `AtmosphereProfile` and tested on both native Metal and `wasm32` WebGL2.

## Implementation Handoff

- Atmosphere & shader tuning: [add-atmosphere](../../../../.agents/skills/add-atmosphere/SKILL.md)
- Trackside props & landmarks: [add-track-prop](../../../../.agents/skills/add-track-prop/SKILL.md)
- Visual regression updates: [add-visual-test](../../../../.agents/skills/add-visual-test/SKILL.md)
