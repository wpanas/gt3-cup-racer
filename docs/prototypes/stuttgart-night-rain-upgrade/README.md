# Stuttgart Cup Ring: Night Rain Arena Upgrade

**Status:** `concept`

![Stuttgart Cup Ring Night Rain Upgrade](./concept.jpg)

## Concept Summary

A major visual and environmental upgrade for **Stuttgart Cup Ring** (`stuttgart_cup_ring`) in **Night Rain** (`NightRain`), transforming the sparse dark hillside into a modern German motorsport arena with rich architectural lighting, volumetric rain atmosphere, and deeper wet-asphalt reflections.

## Graphical Effects Breakdown

- **Modern Motorsport Arena & Architecture:** Cantilevered glass-and-steel grandstand and pit pavilion with warm amber interior pit-bay glow, an illuminated glass pedestrian footbridge spanning the circuit with red/white LED fascia strips, and a tall glowing LED timing tower.
- **Volumetric Floodlights & Black Forest Mist:** Angled stadium floodlight masts casting soft volumetric light cones through diagonal falling rain streaks, illuminating a denser stylized Black Forest pine hillside wrapped in cool indigo rain mist.
- **Richer Wet-Asphalt Reflections & Spray:** Deeper glossy puddles and a damp racing groove reflecting overhead footbridge LEDs, warm grandstand light, bright cool-white headlights, and long crimson taillight streaks, paired with denser rooster-tail tire spray.

## Engine & Implementation Notes

- Track spline and physics remain unchanged in `crates/sim/src/track/circuits/stuttgart.rs`.
- New architectural landmarks (glass footbridge, timing tower, pit bays) belong in `crates/game/src/track_mesh/` and `crates/game/src/grandstands/`.
- Volumetric floodlight cones and mist layers should be gated cleanly by `AtmosphereProfile` and tested on both native Metal and `wasm32` WebGL2.

## Implementation Handoff

- Atmosphere & shader tuning: [add-atmosphere](../../../.agents/skills/add-atmosphere/SKILL.md)
- Trackside props & landmarks: [add-track-prop](../../../.agents/skills/add-track-prop/SKILL.md)
- Visual regression updates: [add-visual-test](../../../.agents/skills/add-visual-test/SKILL.md)
