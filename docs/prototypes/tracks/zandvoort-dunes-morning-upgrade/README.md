# Circuit Zandvoort: North Sea Coastal Dunes Upgrade

**Status:** `implemented`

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

## Phased Implementation Plan

### Guiding Constraints
- **Zero `crates/sim` physics or spline changes:** `crates/sim/src/track/circuits/zandvoort.rs` control points, elevation, and 15-degree banking stay untouched, preserving `sim-bench` baselines.
- **Zero regressions on other circuits:** All new visuals are driven by domain enums (`TerrainSurfaceKind`, `GrandstandStyle`, circuit scenery dispatch) so `stuttgart_cup_ring` (`NightRain`) and `proving_ground` (`TestNeutral`) remain visually identical.
- **Ratchet and WebGL2 parity:** Keep every `.rs` file at or below 600 lines by adding focused submodules, batch repetitive props with `merge_transformed_meshes`, avoid heavy post-processing for `wasm32` WebGL2, and add unit tests in every phase to keep `game --lib` coverage above the `93.1%` floor in `quality-ratchet.json`.

### Phase 1: Wind-Rippled Sand Dunes Terrain and Coastal Surface Palette
**Goal:** Replace Zandvoort's dark green mowed stadium grass with sculpted golden-tan Dutch sand dunes, wind-ripple normal detail, and sunrise-aligned hillshading.

- **Procedural sand texture (`crates/game/src/textures/surfaces.rs`, `crates/game/src/textures/mod.rs`):**
  - Extend `GrassTextureKind` (or rename to `TerrainSurfaceKind`) with a `CoastalSandDunes` variant selected for `TrackId::Zandvoort`.
  - Add `generate_coastal_dune_sand_maps(size)` producing a tileable golden-tan albedo and a wind-rippled heightfield normal map (fine sand grain plus parallel wind-blown sand ripples with subtle organic waviness).
- **Dune terrain mesh and vertex shading (`crates/game/src/track_mesh/terrain.rs`):**
  - Parameterize `terrain_vertex_color` by `TerrainSurfaceKind` so `CoastalSandDunes` uses warm golden-cream crests and amber-ochre shadowed troughs, with slope hillshading aligned to the `GoldenMorning` sun direction rather than Stuttgart's moonlight vector.
  - Add gentle game-side dune-ridge micro-undulation outside the barrier corridor on Zandvoort (blending smoothly to zero before `barrier_offset + 4.5` so track/gravel alignment never breaks).
  - Tune the `StandardMaterial` base color, roughness (`~0.88`), and low reflectance (`~0.08`) for dry coastal sand on both the main terrain and track-aligned shoulders (`build_grass_shoulder_mesh`).
- **Verification:** Unit tests for `generate_coastal_dune_sand_maps` (warm RGB channel ordering, valid tangent-space normals) and coastal `terrain_vertex_color`; `./scripts/check.sh full`; render `zandvoort_overview` and `zandvoort_aerial` posters to inspect sand tone and shoulder seams.

### Phase 2: Dune Dressing (Marram Grass, Sand-Fences, and Coastal Scrub)
**Goal:** Replace generic stadium pine groves on Zandvoort with authentic Dutch dune vegetation and wooden slat sand-fences that cast long golden-morning shadows.

- **New coastal dune scenery module (`crates/game/src/track_mesh/dunes.rs`, wired from `crates/game/src/track_mesh/mod.rs` and `crates/game/src/track_mesh/forest.rs`):**
  - Dispatch Zandvoort in `spawn_pine_groves` (or a new `spawn_circuit_vegetation` entrypoint) to `dunes::spawn_coastal_dune_dressing` instead of `spawn_standard_pine_groves`.
  - **Marram dune-grass clusters:** Generate deterministic, multi-blade crossed/splayed tuft geometry batched into 2 to 3 muted sage/olive-green `StandardMaterial` buckets, clustered organically across infield and outfield dune slopes (respecting track corridor, gravel, pit, and grandstand clearances).
  - **Wooden slat sand-fences:** Build segmented wind-break fences (vertical wooden slats plus horizontal rail/wire) snaking along outer dune ridges and infield mounds, following `track.terrain_height_at` and casting crisp shadows.
  - **Sparse coastal scrub/pines:** Place a small number of low, stylized rounded coastal pines/bushes on select dune mounds (matching the sparse greenery accents in `concept.jpg`).
- **Note on `crates/sim/src/props/`:** Keep static dune dressing in `crates/game/src/track_mesh/dunes.rs` because these sit outside the barriers and need no physics collision, preserving deterministic `crates/sim` performance.
- **Verification:** Pure placement/clearance unit tests in `dunes.rs` (no overlap with track corridor or grandstands, valid merged meshes); `./scripts/check.sh full`; inspect `zandvoort_overview` and `zandvoort_race` posters.

### Phase 3: Tall Steel Catch-Fencing on Banked Corners and Grandstand Frontage
**Goal:** Add tall steel catch-fencing along the 15-degree banked bowls (Hugenholtzbocht, Arie Luyendykbocht) and in front of spectator grandstands.

- **New catch-fence builder (`crates/game/src/track_mesh/catch_fence.rs`, wired from `crates/game/src/track_mesh/barriers.rs` or `crates/game/src/track_mesh/mod.rs`):**
  - Determine catch-fence spans on Zandvoort where outer barrier segments have high banking (`bank.abs() >= 6` degrees) or lie in front of a grandstand placement.
  - Build batched galvanized-steel vertical posts (with slight inward-angled top overhang arms) and horizontal tension cables.
  - Add a procedural tileable wire-mesh texture (fine steel grid with `AlphaMode::Mask` or lightweight alpha-blend) mapped onto double-sided fence panels behind the guardrail/tire-stack line so it stays crisp and fast on `wasm32` WebGL2 while casting subtle shadows.
- **Verification:** Unit tests for span selection (banked corners and grandstand frontage covered, straights without stands skipped) and valid mesh attributes/indices; `./scripts/check.sh full`; inspect `zandvoort_overview` poster around T3 Hugenholtzbocht.

### Phase 4: Sunlit Dutch Seaside Grandstands and Orange Crowd Palette
**Goal:** Give Zandvoort modern sunlit Dutch grandstands with orange-and-white fascia accents and a clearly visible, vibrant spectator crowd from both race and overview angles.

- **Data-driven grandstand styling (`crates/game/src/grandstands/placement.rs`, `crates/game/src/grandstands/materials.rs`, `crates/game/src/grandstands/architecture.rs`, new `crates/game/src/grandstands/coastal.rs`):**
  - Replace the boolean `is_arena_pavilion` with a `GrandstandStyle` enum (`Standard`, `StuttgartArena`, `ZandvoortCoastal`) so Stuttgart's Arena Pavilion stays unchanged.
  - **Coastal material palette:** Bright sunlit light-grey concrete, brushed silver-white ribbed canopy roof, bold Dutch racing-orange fascia/trim (`#E86A1A`), and a Dutch motorsport spectator/flag palette (vibrant orange, white, navy blue, and warm yellow).
  - **Coastal roof and overhang geometry:** Adjust the cantilevered roof depth/pitch for `ZandvoortCoastal` so the upper roof shades the back rows while leaving the stepped seating tiers and spectators clearly visible from the angled overview camera (as seen on the right side of `concept.jpg`), framed by clean orange roof-edge beams and sunlit white support columns.
- **Verification:** Unit tests for `GrandstandStyle` selection per circuit and coastal canopy geometry bounds; `./scripts/check.sh full`; inspect `zandvoort_overview` and `zandvoort_race` posters (confirming Stuttgart grandstands remain unchanged via `./scripts/visual-check.sh --only stuttgart_race`).

### Phase 5: North Sea Coastline, Shimmering Water Strip, and Golden Morning Coastal Mist
**Goal:** Frame Zandvoort's outer dune horizon with a sandy beach, shimmering North Sea water strip catching the low sunrise, and warm golden-amber morning coastal mist.

- **Coastline and North Sea mesh (`crates/game/src/track_mesh/coastline.rs`, wired from `crates/game/src/track_mesh/mod.rs`):**
  - Place a curved beach-to-water shoreline strip along Zandvoort's northwestern/western outer edge (aligned so the shimmering sea and sandy shoreline appear in the upper-left horizon of `zandvoort_overview` and frame the coastal side in `zandvoort_aerial`, well clear of the circuit corridor).
  - Generate a lightweight procedural sea-wave normal map and shoreline foam/wet-sand transition texture (in `crates/game/src/textures/surfaces.rs` or `coastline.rs`) applied to a low-roughness, high-reflectance `StandardMaterial` water plane so the low `GoldenMorning` directional sun naturally creates bright grazing water shimmer with zero extra render passes (ideal for `wasm32` WebGL2).
- **Golden Morning coastal mist and lighting tuning (`crates/game/src/atmosphere/profiles.rs`, `crates/game/src/atmosphere/sky.rs`):**
  - Refine `AtmosphereProfile::golden_morning()` fog distances (`fog_start` / `fog_end`), warm golden-amber `fog_color` and `fog_directional_color`, and low sun elevation so long golden-hour shadows and warm coastal haze read cleanly across the banked bowl without washing out track contrast.
  - Optionally add a few very lightweight, low-opacity warm mist ribbons hovering gently in the outer dune hollows (batched, unlit/alpha-blended, `NotShadowCaster`) if distance fog alone needs extra depth in the overview shot.
- **Verification:** Unit tests for coastline mesh clearance from track samples and `GoldenMorning` profile invariants; `./scripts/check.sh full`; inspect `zandvoort_overview`, `zandvoort_race`, and `zandvoort_aerial` posters.

### Phase 6: Rubbered-In Racing Line, Grazing Tarmac Sheen, and Final Verification
**Goal:** Polish Zandvoort's dry tarmac with a rubbered-in racing line and grazing sunrise sheen, verify cross-platform builds, and lock in updated visual references.

- **Rubbered-in racing line and dry sheen (`crates/game/src/track_mesh/ribbon.rs`, `crates/game/src/shaders/wet_asphalt.wesl`, `crates/game/src/wet_asphalt.rs`):**
  - Encode lateral track position or subtle curvature-biased rubber-line weight in asphalt vertex color (or a clean shader modulation on dry tarmac) so the center/apex racing groove appears slightly darker and smoother, catching the grazing golden-hour sun sheen (`sun_sheen_strength` in `wet_asphalt.wesl`) without affecting wet `NightRain` puddles or `TestNeutral` proving-ground visuals.
  - Verify dry tire smoke/dust tint in `GoldenMorning` harmonizes naturally with the warm coastal lighting.
- **Full verification and visual regression update:**
  - Run `./scripts/check.sh full` (formatting, 600-line ratchet, `sim` tests + `sim-bench`, workspace tests + clippy, `wasm32-unknown-unknown` default and `dev-tools` checks, and `cargo llvm-cov` coverage floors).
  - Run `./scripts/visual-check.sh` to confirm all non-Zandvoort targets (all 13 `proving_ground` targets plus `stuttgart_race`, `stuttgart_overview`, `stuttgart_aerial`) pass SSIM `>= 0.985`.
  - Run `./scripts/visual-check.sh --update --only zandvoort_race`, `zandvoort_overview`, and `zandvoort_aerial` (outside sandbox on macOS), inspect all three updated PNGs side-by-side with `concept.jpg`, and record a short proof clip with `./scripts/record-proof.sh --track zandvoort`.
  - Update prototype status in `docs/prototypes/tracks/zandvoort-dunes-morning-upgrade/README.md` from `concept` to `implemented` once complete.

## Implementation Handoff

- Atmosphere & lighting tuning: [add-atmosphere](../../../../.agents/skills/add-atmosphere/SKILL.md)
- Trackside props & dune dressing: [add-track-prop](../../../../.agents/skills/add-track-prop/SKILL.md)
- Visual regression updates: [add-visual-test](../../../../.agents/skills/add-visual-test/SKILL.md)
