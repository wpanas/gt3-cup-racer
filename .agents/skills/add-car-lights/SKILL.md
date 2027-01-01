---
name: add-car-lights
description: >-
  Workflow for modeling raycast-conformed 3D LED strips and Empty light anchors
  on a textured car model via Blender MCP, merging them into the UV-baked game
  GLB (`headlight_lenses`, `brake_lights`, `light_*`), and verifying in Bevy.
---

# Add Car Lights (Blender MCP -> Game GLB)

Use this workflow when adding or updating 3D emissive LED headlights, rear
tail-light bars, spoiler third brake lights, and `Empty` light anchors on a
textured Meshy car model (such as a local, gitignored `assets/models/<slug>.blend`).

## Contract

- **Body Preservation**: Never move, rotate, or scale the main car body mesh
  (`Mesh_0`) while modeling lights in Blender; it must stay 1:1 aligned with
  the UV-baked game GLB.
- **Blender Scene Objects** (parented to `Mesh_0`, positive `(1, 1, 1)` scale):
  - Meshes: `mesh_front_led` (`mat_front_led`), `mesh_rear_led` (`mat_rear_led`),
    optional `mesh_brake_led` (`mat_brake_led`).
  - Empties (`PLAIN_AXES`): `light_front_L`, `light_front_R`, `light_rear_L`,
    `light_rear_R`, optional `light_rear_spoiler`.
- **Game GLB Contract** (`assets/models/<slug>.glb`):
  - `headlight_lenses` (from `mesh_front_led`, ~240 tris)
  - `brake_lights` (joined `mesh_rear_led` + `mesh_brake_led`, ~312 tris)
  - `light_*` Empty nodes preserved in glTF `nodes` with `mesh: None` and
    parsed by `load_glb_anchors` in `crates/game/src/car_mesh/geo/glb_loader.rs`.

## Steps

1. **Measure Exact Lamp Coordinates in Material Preview**:
   - Inspect `Mesh_0` bounding box and axis profile to confirm front, rear, up,
     and symmetry plane (`Y = 0`).
   - Render orthographic Material Preview views (`bpy.ops.render.opengl` with a
     `VIEW_3D` context override) and overlay a world-coordinate grid (`0.05` m
     and `0.01` m zoomed) using `numpy` + `bpy.data.images` +
     `bpy_extras.object_utils.world_to_camera_view` (`PIL` is not installed in
     Blender Python).
   - Inspect the gridded PNGs with `read_file` (`MediaResolution: "high"`) and
     record exact coordinates for every LED bar.

2. **Generate Raycast-Conformed LEDs & Anchors**:
   - Raycast every sample point onto `Mesh_0`, smooth hit normals (3-point
     average), and offset outward along the normal (`0.0018` to `0.0022` m).
   - Mirror `Y -> -Y` and re-raycast for exact L/R symmetry (never use negative
     scale).
   - For a rear wing trailing-edge brake light, bin center-span vertices by `Y`,
     take `max(X)` per bin, and apply a 2-pass 5-point moving average on `X`/`Z`
     (clamped `>= raw_max_x + 0.0022` m) to remove Meshy vertex jitter.
   - Convert all curves to `MESH`, Shade Smooth, recalculate normals outside using `bmesh.ops.recalc_face_normals(bm, faces=bm.faces)` (avoid Edit-mode `bpy.ops.mesh.normals_make_outside`, which fails in background/CLI Blender), parent under `Mesh_0` preserving world transforms, save `*_lights.blend` (`copy=True`), and export `*_lights.glb` (gitignored via `*_lights.glb`).

3. **QC Loop in Material Preview**:
   - Render close-ups (`front_L`, `front_R`, `front_full`, `rear_full`,
     `rear_34`, `spoiler`) and inspect all with `read_file` (`MediaResolution: "high"`).
   - Iterate coordinates, bevel depth, or smoothing until zero clipping and zero
     floating gaps remain.

4. **Merge into the UV-Baked Game GLB**:
   - Run headless Blender with `tools/blender/merge_elena_lights.py`:
     ```sh
     /Applications/Blender.app/Contents/MacOS/Blender --background --python-exit-code 1 --python tools/blender/merge_elena_lights.py
     ```
   - **Important**: After deleting old `headlight_lenses` / `brake_lights`
     objects, purge orphan `bpy.data.meshes` (`users == 0`) before renaming the
     new LED meshes so Blender does not append `.001`.
   - Nudge vertices within `0.004` m of the decimated `body_shell` /
     `wing_carbon` via `closest_point_on_mesh`, decimate cleanly, and export
     `assets/models/elena_gt3_cup.glb` with `export_materials="NONE"` and
     `export_apply=True`.

5. **Verify in Rust/Bevy & Snapshots**:
   - Render daylight + Stuttgart wet-dusk snapshots via `./scripts/car-snapshot.sh`
     (`BypassSandbox: true` on macOS) and inspect 3x `ffmpeg` crops with
     `read_file`.
   - Run `./scripts/check.sh --summary full` and `./scripts/check.sh perf`.
