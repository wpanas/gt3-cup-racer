# Suzuka Circuit: Sakura Twilight

**Status:** `concept`

![Suzuka Circuit Sakura Twilight](./concept.jpg)

## Concept Summary

A ~2.1 km GT3 Cup scale rendition of **Suzuka Circuit** paired with the **Sakura Twilight** (`SakuraTwilight`) atmosphere: deep Japanese crimson-coral sunset fading into violet-indigo blue hour as stadium floodlights come alive.

## Driving Layout & Signature Corners

- **S-Curves & Dunlop Curve:** Flowing rhythmic left-right-left-right sequence climbing out of Turn 1.
- **Degner 1 & 2, Hairpin & Spoon Curve:** Technical medium-speed apexes leading onto the back straight.
- **130R & Casio Triangle:** Flat-out high-speed left sweeper into the final braking chicane.
- **Figure-8 Crossover Bridge / Underpass:** Iconic elevated overpass crossing cleanly above the lower track corridor.

## Graphical Effects Breakdown

- **Dual-Temperature Lighting & Split-Tone HDR IBL:** Warm crimson-amber sunset rim light colliding with cool white-cyan stadium floodlight pools for bi-color reflections across the GT3 Cup bodywork.
- **Illuminated Horizon & Underpass Contrast:** Glowing Ferris wheel landmark behind the grandstand, plus sharp shadow-to-headlight contrast as the car passes under the crossover bridge.
- **Wake-Reactive Sakura Petals:** Lightweight 3D cherry-blossom petals drifting across the circuit and swirling outward in the car's aerodynamic wake.
- **Twilight Brake Glow & Kerbing Sparks:** High-contrast glowing brake rotors and orange curb sparks under heavy twilight braking.

## Engine & Implementation Notes

- **Figure-8 Crossover Architecture:** Because two track segments overlap in 2D `(x, z)` at different elevations, `Track` projection, terrain recess, and spatial lookup in `crates/sim/src/track/` need elevation-aware or progress-aware disambiguation.
- **Bridge Geometry:** Requires dedicated overpass deck, side barriers, and support piers in `crates/game/src/track_mesh/` so the lower road passes cleanly underneath without terrain clipping.

## Implementation Handoff

- Track layout & bot validation: [add-track](../../../../.agents/skills/add-track/SKILL.md)
- Atmosphere, sky dome, IBL & lighting wiring: [add-atmosphere](../../../../.agents/skills/add-atmosphere/SKILL.md)
