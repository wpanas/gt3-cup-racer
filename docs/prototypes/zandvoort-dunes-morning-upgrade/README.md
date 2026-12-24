# Circuit Zandvoort: North Sea Coastal Dunes Upgrade

**Status:** `concept`

![Circuit Zandvoort Coastal Dunes Upgrade](./concept.jpg)

## Concept Summary

A major visual and environmental upgrade for **Circuit Zandvoort** (`zandvoort`) in **Golden Morning** (`GoldenMorning`), replacing the generic dark green hills with authentic wind-rippled Dutch North Sea sand dunes, coastal haze, and sunlit seaside circuit details.

## Graphical Effects Breakdown

- **Wind-Rippled Dutch Sand Dunes:** Sculpted golden-tan coastal sand dunes with wind-rippled terrain textures, patchy stylized sage-green marram dune-grass clusters, and wooden slat sand-fences along the dune ridges.
- **North Sea Horizon & Coastal Mist:** A shimmering beach and North Sea water strip along the horizon catching the low sunrise, paired with warm golden-amber morning coastal mist drifting across the banked bowl.
- **Seaside Circuit Architecture & Tarmac Sheen:** Modern sunlit Dutch grandstand with orange-and-white accents and spectators, tall steel catch-fencing around the 15-degree Hugenholtzbocht banking, long golden-hour shadows, and a dark rubbered-in racing line catching grazing sunrise sheen.

## Engine & Implementation Notes

- Track spline and 15-degree banking remain unchanged in `crates/sim/src/track/circuits/zandvoort.rs`.
- Requires per-circuit terrain material/palette support in `crates/game/src/track_mesh/terrain.rs` and `crates/game/src/textures/surfaces.rs` (sand dunes vs. grass hills), plus marram grass and sand-fence props in `crates/game/src/props/`.
- Keep coastal water/haze lightweight for `wasm32` WebGL2 performance parity.

## Implementation Handoff

- Atmosphere & lighting tuning: [add-atmosphere](../../../.agents/skills/add-atmosphere/SKILL.md)
- Trackside props & dune dressing: [add-track-prop](../../../.agents/skills/add-track-prop/SKILL.md)
- Visual regression updates: [add-visual-test](../../../.agents/skills/add-visual-test/SKILL.md)
