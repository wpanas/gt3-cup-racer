# Visual Concept Prototypes

This directory stores visual concept prototypes generated and refined before full simulation, shader, and rendering implementation, organized into `cars/` and `tracks/`. Each folder holds a concept render (`concept.jpg`, plus optional `v2.jpg` / `v3.jpg` iterations) alongside a concise spec covering layout, graphical effects, and engine considerations.

Use the [create-track-prototype skill](../../.agents/skills/create-track-prototype/SKILL.md) and [plan-track-prototype skill](../../.agents/skills/plan-track-prototype/SKILL.md) for tracks/environments/HUD, or the [create-car-prototype skill](../../.agents/skills/create-car-prototype/SKILL.md) and [plan-car-prototype skill](../../.agents/skills/plan-car-prototype/SKILL.md) for original fictional cars.

## Cars

| Prototype | Status | Target Model | Key Visual Features | Preview |
| --- | --- | --- | --- | --- |
| [Brenner GT3 Cup #73](cars/brenner-gt3-cup/README.md) | `implemented` | `car_mesh` (`BrennerGt3Cup`) | Forward-raked shark-nose prow, full-width horizontal visor LED headlights (no split grille), angular C-pillar quarter window, box-flared GT3 fenders, single full-width rear red LED bar, petrol-blue #73 livery | [concept.jpg](cars/brenner-gt3-cup/concept.jpg) |
| [Elena GT3 Cup #94: Silhouette Redesign](cars/elena-gt3-cup/README.md) | `implemented` | `car_mesh` (`ElenaGt3Cup`) | Neo-retro horizontal dual-lamp LEDs, twin front fenders, rear window louvers, dual parallel rear LED bars, rounded undercut rear, trapezoidal exhausts | [concept.jpg](cars/elena-gt3-cup/concept.jpg) |

## Tracks

| Prototype | Status | Target Circuit & Atmosphere | Key Visual Features | Preview |
| --- | --- | --- | --- | --- |
| [Spa-Francorchamps: Ardennes Clearing Storm](tracks/spa-ardennes-mist/README.md) | `concept` | `spa_francorchamps` + `ArdennesClearingStorm` | Drying racing-line shader, valley mist, Raidillon sunbreaks, wet-to-vapor spray | [concept.jpg](tracks/spa-ardennes-mist/concept.jpg) |
| [Suzuka Circuit: Sakura Twilight](tracks/suzuka-sakura-twilight/README.md) | `concept` | `suzuka` + `SakuraTwilight` | Figure-8 crossover bridge, dual-temperature sunset + floodlights, Ferris wheel, sakura petals | [concept.jpg](tracks/suzuka-sakura-twilight/concept.jpg) |
| [Circuit de Monaco: Riviera Azure Noon](tracks/monaco-riviera-noon/README.md) | `concept` | `monaco` + `RivieraAzureNoon` | Animated WESL harbor water, LED-lit tunnel exit bloom, yachts, tight street canyon | [concept.jpg](tracks/monaco-riviera-noon/concept.jpg) |
| [Stuttgart Cup Ring: Night Rain Arena Upgrade](tracks/stuttgart-night-rain-upgrade/README.md) | `implemented` | `stuttgart_cup_ring` + `NightRain` | Cantilevered pit/grandstand glow, LED timing tower, glass footbridge, volumetric floodlights, misty pine hillside | [concept.jpg](tracks/stuttgart-night-rain-upgrade/concept.jpg) |
| [Circuit Zandvoort: North Sea Coastal Dunes Upgrade](tracks/zandvoort-dunes-morning-upgrade/README.md) | `implemented` | `zandvoort` + `GoldenMorning` | Wind-rippled sand dunes, marram grass, wooden sand-fences, North Sea horizon, catch-fencing | [concept.jpg](tracks/zandvoort-dunes-morning-upgrade/concept.jpg) |
