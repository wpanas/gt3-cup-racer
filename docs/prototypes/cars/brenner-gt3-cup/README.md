# Brenner GT3 Cup #73

**Status:** `implemented`

![Brenner GT3 Cup #73](./concept.jpg)

## Concept Summary

An original fictional neo-retro restomod GT3 Cup coupe (**Brenner GT3 Cup #73**) inspired by 1970s German front-engine pillarless grand-touring coupes reimagined as a modern GT3 Cup race car, with zero real-world brand names, crests, or trademarked grille shapes.

## Silhouette & Visual Breakdown

- **Front End & Shark-Nose Prow:** Forward-raked overhanging shark-nose profile with a sculpted central V-prow crease (sharpen the plan-view V-taper slightly further during 3D modeling so the top silhouette reads even sharper like a shark snout), zero split or twin vertical grille, full-width dark-carbon recessed horizontal visor slot housing slim recessed horizontal blade LED headlights, recessed hood extractor vent, and a wide low trapezoidal GT3 carbon radiator intake with splitter and corner dive planes.
- **Greenhouse & Side Profile:** Long sleek hood, airy thin-pillar touring coupe greenhouse with an angular forward-beveled C-pillar quarter window, pronounced squared-off box-flared GT3 front and rear racing fenders with front-fender extractor louvers, deep matte-carbon side skirts, and a clean beltline running from nose to tail.
- **Rear End & Lighting:** Squared-off Kamm-style restomod tail featuring one single continuous full-width glowing red horizontal LED rear light bar across a dark recessed fascia panel, subtle integrated deck spoiler lip beneath a tall swan-neck matte-carbon GT3 rear wing (with thin top-edge red brake LED), sculpted black carbon rear diffuser, and twin wide-spaced round titanium exhaust tips.
- **Livery & Wheels:** Deep Metallic Petrol-Blue body paint with matte carbon-black aero and mirrors, crisp White and Warm Gold-Amber offset longitudinal racing stripes over the hood, roof, and rear deck, white circular door roundels with bold black `73`, and 5-spoke dark satin-bronze/gunmetal center-lock racing wheels with gold-amber calipers.

## Engine & Architecture Notes

- Add as a dedicated `CarModelId` variant under `crates/game/src/car_mesh/` (following the existing per-model asset/GLB or procedural pipeline alongside `ElenaGt3Cup`).
- Preserve `crates/game/src/car_mesh/runtime/` hot-reload, ghost rendering, brake-light emission sync (for the single full-width rear LED stripe and wing top-edge brake LED), `wasm32` WebGL2 parity, and `quality-ratchet.json` limits (`<= 600` lines per `.rs` file, zero `#[expect(...)]`).

## Implementation Handoff

- [Plan Car Prototype Skill](../../../../.agents/skills/plan-car-prototype/SKILL.md)
- [Create Car Prototype Skill](../../../../.agents/skills/create-car-prototype/SKILL.md)
- [Prepare 3D Multi-View Skill](../../../../.agents/skills/prepare-3d-multiview/SKILL.md)
- [Import Meshy Car Skill](../../../../.agents/skills/import-meshy-car/SKILL.md)
- [Add Car Lights Skill](../../../../.agents/skills/add-car-lights/SKILL.md)
