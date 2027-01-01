---
name: prepare-3d-multiview
description: >-
  Workflow for slicing a 3x2 car concept sheet into clean, background-removed,
  1024x1024 Multi-View PNGs (transparent and #D9D9D9 gray) for Image-to-3D
  generators (Tripo AI, Meshy.ai) with magenta QC verification.
---

# Prepare 3D Multi-View Assets Workflow

Use this procedure whenever you have a 3x2 6-panel car concept sheet (for example `docs/prototypes/cars/<slug>/concept.jpg` or `tests/visual-refs/car_sheet.png`) and want clean Multi-View inputs for Image-to-3D generators.

## Expected Input Layout (3 columns x 2 rows)

- Top row: `1 FRONT 3/4` (`front_3_4.png`), `2 REAR 3/4` (`rear_3_4.png`), `3 SIDE` (`right.png`, right side of the car)
- Bottom row: `4 FRONT` (`front.png`), `5 REAR [BRAKE]` (`back.png`), `6 TOP` (`top.png`)

## Steps

1. **Run the Multi-View Preparation Script**:
   - Execute `tools/prepare_multiview.py` (which compiles and runs `tools/vision_mask.swift` using macOS Vision `VNGenerateForegroundInstanceMaskRequest` on Apple Silicon):
     ```sh
     python3 tools/prepare_multiview.py --input docs/prototypes/cars/<slug>/concept.jpg --out out
     ```
   - On macOS, run this command with `BypassSandbox: true` because `swiftc` module caching and Vision/CoreML Neural Engine execution require access outside the terminal sandbox.
   - If running on Linux or without macOS Vision, use `rembg` with `birefnet-general` or `isnet-general-use` (avoid `u2net`) while keeping the same slicing, badge masking, per-view cleanup, and export rules below.

2. **Verify Segmentation & Edge-Case Rules**:
   - **Grid & badges**: Detect and trim 1-3 px dark grid dividers, and mask out the top-left black text label badge in each tile with the local background color before running segmentation.
   - **Dark tires on dark asphalt**: Never erode the bottom tire contact edge; keep solid wheel silhouettes intact.
   - **Thin wing pylons & side mirrors**: Avoid aggressive morphological opening that could erase thin rear wing struts or mirror stalks.
   - **`back.png` (`5 REAR [BRAKE]`)**: Remove red brake-light glow on the asphalt strictly below the tire-asphalt contact line (`y_ground`) and translucent halo fringes (`alpha < 175`). Never apply a broad red-excess filter inside the solid bumper/diffuser region, or it will carve away the dark diffuser and exhaust tips.
   - **`top.png` (`6 TOP`)**: Remove the sharp dark cast shadow to the left of the rear wing while keeping the wing endplates intact.
   - **Asymmetric liveries**: Never mirror `right.png` (`3 SIDE`) to fabricate a left-side view when the car carries racing numbers (such as `#94`) or asymmetric decals.

3. **Framing & Dual Export (`1024x1024`, ~10% Margin)**:
   - Crop each view to its tight alpha bounding box (`alpha > 20`), scale preserving aspect ratio to fit within `80%` of the canvas (`~819x819` px), and center on `1024x1024` px.
   - Export both variants (plus optional magenta background cutouts when preferred for Image-to-3D tools):
     - `<out>/transparent/{front,back,right,front_3_4,rear_3_4,top}.png` (RGBA with alpha channel)
     - `<out>/gray_bg/{front,back,right,front_3_4,rear_3_4,top}.png` (RGB composited onto `#D9D9D9` for strong contrast on both white bumpers and black tires)
     - `<out>/magenta_bg/{front,back,right,front_3_4,rear_3_4,top}.png` (optional RGB composited onto `#FF00FF` magenta)

4. **Mandatory QC Visual Inspection (`<out>/qc_preview.png`)**:
   - Inspect `<out>/qc_preview.png` (all 6 transparent cutouts composited onto bright `#FF00FF` magenta) at high resolution with `read_file` (`MediaResolution: "high"`).
   - Check every panel for:
     - Intact lower tires, wing pylons, wing endplates, and side mirrors
     - Clean diffuser and both exhaust tips on `back.png` with zero red asphalt glow underneath
     - Zero cast wing shadow on `top.png` and zero dark asphalt/badge fringes
   - If any defect appears, adjust the cleanup thresholds in `tools/prepare_multiview.py`, re-run, and re-inspect `<out>/qc_preview.png` before delivering the outputs.
