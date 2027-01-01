---
name: import-meshy-car
description: >-
  Workflow for processing Meshy.ai `*_split.glb` and `*_textured.glb` car exports
  in Blender 5.x into a clean, game-ready GLB and PBR texture set for `crates/game`,
  avoiding UV-seam tearing, glass z-fighting, normal-map scales, and tire paint bleed.
---

# Import Meshy.ai Car Asset Workflow

Use this procedure whenever importing a new car generated from Multi-View images in Meshy.ai (or similar Image-to-3D tools) using both a **split** export (`*_split.glb`) and a **textured** export (`*_textured.glb`).

## Guiding Rule: Start at High Quality First

Always start with high-detail geometry (`~55k-62k` scene triangles) and high-resolution textures (`2048x2048` albedo, `1024x1024` metallic/roughness) until the car passes visual sign-off in neutral daylight. Only step down triangle or texture budgets afterward if needed for `perf/budget-baseline.json`.

## Steps

1. **Keep raw Meshy exports out of Git**:
   - Store downloaded raw exports in `assets/models/` (for example `assets/models/<slug>_meshy_split.glb` and `assets/models/<slug>_meshy_textured.glb`) and ensure `.gitignore` ignores `*meshy*.glb`.

2. **Use `*_split.glb` for geometry and `*_textured.glb` ONLY as the High-Poly bake source**:
   - Never slice the fused `*_textured.glb` mesh with `BVHTree`: it tears wheel-arch edges and leaves floating slivers near the rear wing.
   - Orient `*_split.glb` so `+X` is nose forward, `-X` is rear wing, `+Y` is up (glTF Y-up), and `-Z`/`+Z` are left/right.
   - Scale uniformly from the 4 wheel bounding boxes to match `CarParams::default().wheelbase` (`2.46 m`: `front_x = +1.3284`, `rear_x = -1.1316`, ground `Y = 0.0`).
   - Align `*_textured.glb` 1:1 to the aligned `*_split.glb` bounding box.
   - Clean up stray disconnected islands (`remove_small_islands`) on `wing_carbon` and all 4 wheels.

3. **Decimate and split sharp edges on each part individually (critical for glass)**:
   - Decimate body, roof/windshield, side windows, wing, and wheels **individually** before joining any parts:
     - Main body (`part1`): `~32,000` tris, `EDGE_SPLIT` at `42°`.
     - Roof + windshield (`part3`): `~8,000` tris, `EDGE_SPLIT` at `28°`, `nudge_outward` `+0.0015 m` before joining into `body_shell`.
     - Side windows (`part4`, `part8`): `~1,500` tris each, `EDGE_SPLIT` at `28°`, `nudge_outward` `+0.0015 m`, and join into a **separate** `greenhouse_glass` mesh (rendered with Bevy's glossy `palette.glass` material, never baked).
     - Wing (`part5`): `~3,500` tris (`wing_carbon`).
     - Wheels (`part0`, `part2`, `part6`, `part7`): `~3,000` tris each (`front_wheel_l/r`, `rear_wheel_l/r`), recentered to `(0, 0, 0)` **after** baking.
     - Ghost car (`ghost_body` `~3,000` tris, `ghost_wing` `~500` tris): separate low-poly meshes so the ghost car does not double the player's triangle count.
   - **Never** apply a `SMOOTH` modifier to Meshy split glass slabs (it shrinks glass inward into the body backing and causes z-fighting).
   - **Never** skip `EDGE_SPLIT` on glass slabs: Meshy split parts are closed solids with 90-degree perimeter walls, and smooth-normal averaging across that 90-degree edge creates spiky shading triangles.

4. **Create a clean non-overlapping UV atlas and re-bake in Cycles**:
   - Do not reuse Meshy's fragmented UV atlas during decimation (causes dark UV-seam cracks / "scales"), and do not use overlapping 6-plane box projections (causes intakes/splitters to bake onto the front bumper).
   - Unwrap `body_shell` with `smart_project(angle_limit=75°, island_margin=0.006)` mapped into `[0.01..0.78, 0.01..0.99]`.
   - Unwrap and pack `wing_carbon` + the 4 wheels into `[0.80..0.99, 0.01..0.99]`.
   - Bake `EMIT` (`Selected to Active`, `CYCLES` CPU, `margin=24` for `2048x2048` albedo, `margin=16` for `1024x1024` metallic/roughness) from `*_textured.glb`:
     - Body & wing: `cage_extrusion=0.025`, `max_ray_distance=0.055`.
     - Wheels: tight `cage_extrusion=0.008`, `max_ray_distance=0.020`, plus scrub stray crimson fender bleed (`r > 0.30`, `r - max(g, b) > 0.14`, `g < 0.32`) in the wheel UV strip (`u >= 0.795`, preserving yellow brake calipers).
   - **Do not** apply Meshy's 1M-tri normal map onto the decimated mesh (causes harsh triangular facet "scales"); use moderate clearcoat (`clearcoat: 0.45`, `clearcoat_perceptual_roughness: 0.12`) in `crates/game/src/car_mesh/runtime/materials.rs`.

5. **Conform `brake_lights`, `headlight_lenses`, and light/decal offsets**:
   - Call `bpy.context.view_layer.update()` and use exact `body_obj.ray_cast(...)` with `+0.004 m` surface-normal offset (skipping missed samples) for both dual rear `brake_lights` bars (`y in [-0.70, +0.70]`) and front `headlight_lenses` DRL bars so tips never float past curved corners.
   - Compute the wing trailing-edge brake light from center-span wing vertices (`|y| < 0.65`, excluding endplates) instead of raw wing bounding-box offsets.
   - For hand-tuned or Blender-MCP-authored LED meshes and `light_*` Empty anchors (`*_lights.glb`), see the `add-car-lights` skill and `tools/blender/merge_elena_lights.py` (purge orphan `bpy.data.meshes` before renaming to avoid `.001` suffixes).
   - Load `light_*` anchor nodes via `load_glb_anchors` in `crates/game/src/car_mesh/geo/glb_loader.rs` to drive `headlight_origin_y` / `headlight_z` while keeping `headlight_origin_x` and `brake_light_x` clamped outside the body bounds.
   - Set `headlight_origin_x`, `brake_light_x`, and `brake_decal_x` in `CarModelLayout` strictly outside the body's `min_x`/`max_x` bounds so ground decals never bleed under the wheels, and keep `BrakeGlowLight` subtle (~`12_000` lm, `radius: 0.04`, `y: 0.42`) to avoid wet-asphalt specular orbs.
   - Update `CarModelLayout` (`wheel_radius`, `wheel_center_y`, `front_half_track`, `rear_half_track`) in `crates/game/src/car_mesh/geo/models/<model>.rs` to match the printed wheel centers from Blender, and measure `exhaust_flame_x` and `exhaust_flame_z_offsets` directly from the exported GLB tailpipe bounds rather than copying another model's values.
   - When registering a new `CarModelId`, add `<link data-trunk rel="copy-file" href="assets/models/<file>" data-target-path="assets/models" />` entries in `index.html` for the model's `.glb`, `_albedo.jpg`, and `_mr.jpg`, and verify with `./scripts/check.sh web` (plus `index_html_copies_all_car_model_assets`).
   - New models automatically inherit full lap restart on car switch and per-`(track_id, car_id)` ghost persistence in `crates/game/src/persistence.rs` (legacy pre-multi-car fallbacks apply only to `ElenaGt3Cup`).

6. **Mandatory daylight, wet-dusk front/rear, and video-frame inspection before user review**:
   - Render in neutral daylight via `./scripts/car-snapshot.sh --track proving_ground --out proofs/car_sheet_meshy.png` (`BypassSandbox: true` on macOS for Metal GPU).
   - Render wet-dusk lighting checks on `stuttgart_cup_ring` (`front`, `front34`, `rear`, `rear34`, `side` with `--brakes on`, plus `proving_ground` `rear34` with `--brakes off`) to verify illuminated front LED blades/beams, flush rear LED bars, wing brake light alignment, and clean ground decals.
   - When recording `showcase` or gameplay proof videos, extract frames with `ffmpeg` across front, side, and rear angles and inspect them with `read_file` before sharing the clip.
   - Crop 3x zoomed close-ups with `ffmpeg` on the cabin windows, front fascia, rear brake lights/exhausts, and wheels, and inspect both the full contact sheet and zoomed crops with `read_file` (`MediaResolution: "high"`).
   - Never run `./scripts/visual-check.sh --update` until the user explicitly approves the car's look.
