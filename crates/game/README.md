# `crates/game` Module Map

Thin Bevy `0.20.1` rendering, audio, HUD, camera, and persistence shell over `crates/sim`. Targets native desktop (macOS Metal) and web (`wasm32-unknown-unknown`).

## Subsystem Map

| Area | Path(s) | Responsibility |
| --- | --- | --- |
| App entry & loop | `crates/game/src/lib.rs`, `crates/game/src/main.rs` | Top-level Bevy plugin wiring, fixed-timestep simulation stepping, input, and visual sync. |
| Atmosphere | `crates/game/src/atmosphere/` | Weather/time-of-day `AtmosphereProfile` definitions, `ActiveAtmosphere`, procedural sky dome, and solar disc/halo. |
| Audio | `crates/game/src/audio/`, `crates/game/src/audio/voices/` | Procedural stereo racing synthesizer, DSP filters, Bevy audio stream bridge, and engine/tire/surface/event/crowd voices. |
| Camera | `crates/game/src/camera/` | Chase/hood/bumper/orbit camera presets, dynamic framing, and barrier-impact trauma shake. |
| Car mesh & livery | `crates/game/src/car_mesh/design/`, `crates/game/src/car_mesh/geo/`, `crates/game/src/car_mesh/runtime/` | JSON-driven `CarDesign` schema, procedural 3D body/cabin/aero/wheel/light/livery geometry, PBR materials, live hot-reload, and player/ghost sync. |
| Visual effects | `crates/game/src/effects/` | Ring-buffered asphalt skidmarks, grass/gravel terrain tracks, barrier impact sparks, tire smoke/spray particles (`dry_smoke.rs`), 3D rain streaks (`rain.rs`), and cyan ghost trail. |
| Grandstands & crowd | `crates/game/src/grandstands/` | Stadium grandstand placement, stepped architecture, fascia banners, animated spectators, and camera flash/wave effects. |
| HUD | `crates/game/src/hud/` | Telemetry gauges (RPM, gear, speed, slip, throttle/brake), lap timing/deltas, track minimap, overlays, and impact vignette. |
| Track mesh | `crates/game/src/track_mesh/` | Track asphalt ribbon, curbs, gravel, terrain mesh, safety barriers, pit complex, gantry, floodlights, and scenic structures. |
| Trackside props | `crates/game/src/props/` | Meshes, materials, spawning, and physics-synced transforms/debris for braking boards and apex bollards. |
| Textures & wet asphalt | `crates/game/src/textures/`, `crates/game/src/wet_asphalt.rs` | Procedural PBR surface textures, particle sprites, HDR night-stadium IBL cubemap, and wet-asphalt reflection shader uniform sync. |
| Loading, pause & dev presets | `crates/game/src/loading.rs`, `crates/game/src/pause/`, `crates/game/src/dev_presets.rs` | Staged asset/scene loading screen, pause menu & 3-second resume countdown, and live handling-preset drawer/hot-reload for native dev builds. |
| Persistence | `crates/game/src/persistence.rs` | Native file and browser `localStorage` persistence for best ghost lap recordings. |
| Performance & budget | `crates/game/src/perf/`, `crates/game/src/bin/perf_bench/` | Per-track scene complexity budget collector, frame-time statistics, `?bench=1` WebGL2 runner, and headless `perf-bench` binary. |
| Headless & binaries | `crates/game/src/headless.rs`, `crates/game/src/png.rs`, `crates/game/src/bin/car_studio/`, `crates/game/src/bin/record_proof/` | Offscreen GPU render target helpers, PNG encoder, interactive/snapshot `car_studio` tool, and headless MP4 `record_proof` recorder. |

## Where to Change X

| If you want to change... | Start in... |
| --- | --- |
| Engine note, tire squeal, or audio mix | `crates/game/src/audio/voices/` and `crates/game/src/audio/synth.rs` |
| Weather, daytime lighting, sky dome, or rain | `crates/game/src/atmosphere/` and `crates/game/src/effects/rain.rs` |
| Camera angles, FOV, or impact shake | `crates/game/src/camera/` |
| Car proportions, aero kit, wheels, or livery | `assets/car_design.json` and `crates/game/src/car_mesh/geo/` |
| Car paint, brake glow, or hot-reload behavior | `crates/game/src/car_mesh/runtime/` |
| Skidmarks, smoke, sparks, or ghost ribbon | `crates/game/src/effects/` |
| Grandstands, banners, or crowd animation | `crates/game/src/grandstands/` |
| Speedometer, RPM LEDs, lap timer, or minimap | `crates/game/src/hud/` |
| Road surface, barriers, pit lane, or terrain mesh | `crates/game/src/track_mesh/` |
| Braking boards or apex bollard visuals | `crates/game/src/props/` |
| Procedural asphalt/curb textures or wet puddles | `crates/game/src/textures/` and `crates/game/src/wet_asphalt.rs` |
| Loading screen stages or handling preset drawer | `crates/game/src/loading.rs` and `crates/game/src/dev_presets.rs` |
| Best-lap ghost saving/loading | `crates/game/src/persistence.rs` |
| Scene budget, frame-time stats, or `?bench=1` runner | `crates/game/src/perf/` and `crates/game/src/bin/perf_bench/` |
| Car studio viewer or proof video capture | `crates/game/src/bin/car_studio/` and `crates/game/src/bin/record_proof/` |
