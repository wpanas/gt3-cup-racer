# Spa-Francorchamps: Ardennes Clearing Storm

**Status:** `concept`

![Spa-Francorchamps Ardennes Clearing Storm](./concept.jpg)

## Concept Summary

A ~2.2 km GT3 Cup scale rendition of **Circuit de Spa-Francorchamps** paired with the **Ardennes Clearing Storm** (`ArdennesClearingStorm`) atmosphere: cool post-storm slate-blue overcast, low-lying valley mist, and dramatic warm silver-gold sunbreaks across the high-elevation crests.

## Driving Layout & Signature Corners

- **La Source:** Tight uphill-exit hairpin after the start/finish straight.
- **Eau Rouge & Raidillon:** Plunging valley compression followed by a ~26 m steep uphill S-climb (the largest vertical rise in the game).
- **Kemmel Straight & Les Combes:** High-speed blast into a technical right-left-right chicane.
- **Pouhon, Blanchimont & Bus Stop:** Fast double-left sweeper, flat-out final kink, and heavy braking chicane back to the grid.

## Graphical Effects Breakdown

- **Drying Racing-Line Shader (`crates/game/src/shaders/wet_asphalt.wesl`):** Lateral drying-line mask giving the rubbered-in apex groove a damp satin sheen while off-line tarmac remains mirror-wet with sky and crimson taillight Fresnel reflections.
- **Height-Layered Valley Mist & Sunbreaks:** Soft translucent mist sheets pooling in the Eau Rouge valley floor while Raidillon breaks into sunlit air, paired with angled sunbreak shafts.
- **Surface-Aware Tire VFX:** Rooster-tail spray when running wide off-line that thins into fine vapor on the drier racing line.
- **Cool Silver-Blue HDR IBL:** Crisp metallic clearcoat reflections tuned for overcast-with-sunbreak lighting.

## Engine & Implementation Notes

- Fits `Track::from_closed_catmull_rom` cleanly as a non-self-intersecting closed spline.
- Requires WebGL2 and Metal shader parity for any new drying-line uniform in `wet_asphalt.wesl`.
- `BotDriver` braking and lookahead should be validated on the steep Raidillon climb and compression.

## Implementation Handoff

- Track layout & bot validation: [add-track](../../../../.agents/skills/add-track/SKILL.md)
- Atmosphere, sky dome, IBL & shader wiring: [add-atmosphere](../../../../.agents/skills/add-atmosphere/SKILL.md)
