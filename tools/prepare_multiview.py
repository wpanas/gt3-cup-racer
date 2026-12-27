#!/usr/bin/env python3
"""Prepare 6 clean 1024x1024 Multi-View PNGs from the 3x2 concept sheet for Image-to-3D.

Uses macOS Vision (VNGenerateForegroundInstanceMaskRequest) via `tools/vision_mask.swift`
plus targeted numpy post-processing for:
1. Solid tires on dark asphalt
2. Thin rear wing pylons and side mirrors
3. Red brake-light glow removal on `back.png` (5 REAR [BRAKE])
4. Wing cast shadow removal on `top.png` (6 TOP)
"""

from __future__ import annotations

import argparse
import os
import struct
import subprocess
import tempfile
import zlib
from pathlib import Path

import numpy as np

REPO_ROOT = Path(__file__).resolve().parent.parent
DEFAULT_INPUT = REPO_ROOT / "docs/prototypes/cars/elena-gt3-cup/concept.jpg"
SWIFT_SRC = REPO_ROOT / "tools/vision_mask.swift"
VISION_BIN = Path("/tmp/vision_mask")
OUT_DIR = REPO_ROOT / "out"

# Grid mapping: (row, col) -> (output_name, badge_description)
TILE_MAP = [
    (0, 0, "front_3_4", "1 FRONT 3/4"),
    (0, 1, "rear_3_4", "2 REAR 3/4"),
    (0, 2, "right", "3 SIDE"),
    (1, 0, "front", "4 FRONT"),
    (1, 1, "back", "5 REAR [BRAKE]"),
    (1, 2, "top", "6 TOP"),
]


def ensure_vision_binary() -> None:
    if (
        VISION_BIN.exists()
        and VISION_BIN.stat().st_mtime >= SWIFT_SRC.stat().st_mtime
    ):
        return
    subprocess.run(
        ["swiftc", "-O", str(SWIFT_SRC), "-o", str(VISION_BIN)],
        check=True,
    )


def write_png(path: Path, arr: np.ndarray) -> None:
    """Write HxWx3 (RGB) or HxWx4 (RGBA) uint8 array as PNG."""
    h, w, c = arr.shape
    color_type = 6 if c == 4 else 2
    raw = b"".join(b"\x00" + arr[y].tobytes() for y in range(h))
    compressed = zlib.compress(raw, level=6)

    def chunk(tag: bytes, data: bytes) -> bytes:
        crc = zlib.crc32(tag + data) & 0xFFFFFFFF
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", crc)

    ihdr = struct.pack(">IIBBBBB", w, h, 8, color_type, 0, 0, 0)
    png = (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", compressed)
        + chunk(b"IEND", b"")
    )
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(png)


def read_raw_rgba(path: Path) -> np.ndarray:
    data = path.read_bytes()
    w, h = struct.unpack("<II", data[:8])
    return np.frombuffer(data[8:], dtype=np.uint8).reshape((h, w, 4)).copy()


def read_raw_mask(path: Path) -> np.ndarray:
    data = path.read_bytes()
    w, h = struct.unpack("<II", data[:8])
    return np.frombuffer(data[8:], dtype=np.uint8).reshape((h, w)).copy()


def decode_image(path: Path, tmp_dir: Path) -> np.ndarray:
    raw_path = tmp_dir / f"{path.stem}_rgba.raw"
    subprocess.run(
        [str(VISION_BIN), "decode", str(path), str(raw_path)],
        check=True,
    )
    return read_raw_rgba(raw_path)


def run_vision_segment(tile_rgb: np.ndarray, name: str, tmp_dir: Path) -> np.ndarray:
    tile_png = tmp_dir / f"{name}_in.png"
    mask_raw = tmp_dir / f"{name}_mask.raw"
    write_png(tile_png, tile_rgb)
    subprocess.run(
        [str(VISION_BIN), "segment", str(tile_png), str(mask_raw)],
        check=True,
    )
    return read_raw_mask(mask_raw)


def detect_grid_bounds(rgb: np.ndarray) -> tuple[list[tuple[int, int]], list[tuple[int, int]]]:
    """Detect 3x2 grid dividers (dark thin lines) and return clean (y0,y1), (x0,x1) intervals."""
    h, w, _ = rgb.shape
    luma = rgb.mean(axis=2)

    # Search near expected midlines for dark divider rows/cols
    row_mean = luma.mean(axis=1)
    col_mean = luma.mean(axis=0)

    mid_y_band = range(h // 2 - 12, h // 2 + 12)
    div_y = min(mid_y_band, key=lambda y: row_mean[y])
    y_splits = [0, div_y, h]

    x1_band = range(w // 3 - 12, w // 3 + 12)
    x2_band = range(2 * w // 3 - 12, 2 * w // 3 + 12)
    div_x1 = min(x1_band, key=lambda x: col_mean[x])
    div_x2 = min(x2_band, key=lambda x: col_mean[x])
    x_splits = [0, div_x1, div_x2, w]

    # Trim 3px margin around dividers
    row_ranges = [
        (y_splits[r] + (3 if r > 0 else 0), y_splits[r + 1] - (3 if r < 1 else 0))
        for r in range(2)
    ]
    col_ranges = [
        (x_splits[c] + (3 if c > 0 else 0), x_splits[c + 1] - (3 if c < 2 else 0))
        for c in range(3)
    ]
    return row_ranges, col_ranges


def mask_top_left_badge(tile_rgb: np.ndarray) -> np.ndarray:
    """Inpaint/replace the dark top-left badge box with local background color."""
    out = tile_rgb.copy()
    h, w, _ = out.shape
    # Badge sits in top-left (approx x < 170, y < 38); detect dark rectangle
    roi = out[:42, :190].mean(axis=2)
    # Sample clean sky/track color just to the right and below the badge
    sample_patch = out[6:28, 195:235]
    bg_color = np.median(sample_patch.reshape(-1, 3), axis=0).astype(np.uint8)

    # Smoothly mask any dark badge pixels in the top-left corner (y < 36, x < 175)
    badge_region = roi[:36, :175]
    is_badge = badge_region < 75.0
    # Expand slightly to catch badge border
    if np.any(is_badge):
        ys, xs = np.where(is_badge)
        y_max = min(38, int(ys.max()) + 4)
        x_max = min(185, int(xs.max()) + 4)
        out[:y_max, :x_max] = bg_color
    return out


def keep_largest_and_near_components(alpha: np.ndarray, min_area: int = 20) -> np.ndarray:
    """Zero tiny isolated noise specks while preserving wing pylons & mirrors."""
    h, w = alpha.shape
    fg = alpha > 24
    visited = np.zeros((h, w), dtype=bool)
    keep = np.zeros((h, w), dtype=bool)
    # Simple 4-connected BFS on fg
    for y0 in range(h):
        for x0 in range(w):
            if not fg[y0, x0] or visited[y0, x0]:
                continue
            stack = [(y0, x0)]
            visited[y0, x0] = True
            comp = []
            while stack:
                y, x = stack.pop()
                comp.append((y, x))
                for dy, dx in ((-1, 0), (1, 0), (0, -1), (0, 1)):
                    ny, nx = y + dy, x + dx
                    if 0 <= ny < h and 0 <= nx < w and fg[ny, nx] and not visited[ny, nx]:
                        visited[ny, nx] = True
                        stack.append((ny, nx))
            if len(comp) >= min_area:
                for y, x in comp:
                    keep[y, x] = True
    out = alpha.copy()
    out[~keep] = 0
    return out


def clean_back_brake_glow(rgb: np.ndarray, alpha: np.ndarray) -> np.ndarray:
    """Remove red asphalt brake-light glow below the bumper/tires in tile 5 (back)
    without eroding the dark rear diffuser or exhaust tips."""
    out = alpha.copy()
    h, w = out.shape
    r = rgb[:, :, 0].astype(np.float32)
    g = rgb[:, :, 1].astype(np.float32)
    b = rgb[:, :, 2].astype(np.float32)

    # 1. Find ground contact line from dark tire bottoms in the outer tire columns
    luma = rgb.mean(axis=2)
    tire_mask = (out > 140) & (luma < 90.0)
    col_mask = np.zeros(w, dtype=bool)
    col_mask[int(0.22 * w) : int(0.36 * w)] = True
    col_mask[int(0.64 * w) : int(0.78 * w)] = True
    tire_ys = np.where(tire_mask & col_mask[None, :])[0]
    y_ground = int(np.percentile(tire_ys, 99)) + 2 if len(tire_ys) > 0 else int(0.78 * h)

    # 2. Zero everything below the tire-asphalt contact line
    out[y_ground:, :] = 0

    # 3. Cut semi-transparent asphalt glow fringe in the lower zone (keep solid diffuser/body)
    red_excess = r - np.maximum(g, b)
    lower_zone = np.zeros((h, w), dtype=bool)
    lower_zone[int(0.68 * h) :, :] = True
    glow_fringe = lower_zone & (out < 175) & (red_excess > 15.0)
    out[glow_fringe] = 0
    out[out < 95] = 0

    return keep_largest_and_near_components(out, min_area=40)


def clean_top_wing_shadow(rgb: np.ndarray, alpha: np.ndarray) -> np.ndarray:
    """Remove sharp cast shadow from the rear wing on the left side in tile 6 (top)."""
    out = alpha.copy()
    h, w = out.shape
    r = rgb[:, :, 0].astype(np.float32)
    g = rgb[:, :, 1].astype(np.float32)
    b = rgb[:, :, 2].astype(np.float32)
    luma = (r + g + b) / 3.0
    chroma = np.maximum(np.maximum(r, g), b) - np.minimum(np.minimum(r, g), b)

    # In 6 TOP, the wing endplates/blade sit around x >= 0.14*w, and cast shadow extends left/down
    # Shadow is neutral dark gray (low chroma < 16, luma < 72) and semi-transparent or disconnected
    # Specifically target dark neutral pixels in the far-left shadow zone (x < 0.16*w) or below wing
    out[out < 95] = 0
    shadow_neutral = (chroma < 16.0) & (luma < 68.0)
    # Find leftmost high-saturation / bright wing endplate / body pixels
    # Wing carbon is ~luma 50-95; asphalt shadow is ~luma 25-55 with very low chroma
    far_left = np.zeros((h, w), dtype=bool)
    far_left[:, : int(0.15 * w)] = True
    out[far_left & shadow_neutral] = 0

    # Also remove dark shadow fringe anywhere around the outer wing/car silhouette
    # where alpha < 210 and pixel is dark neutral gray
    out[(out < 210) & shadow_neutral] = 0
    return keep_largest_and_near_components(out, min_area=40)


def clean_general_tile(rgb: np.ndarray, alpha: np.ndarray) -> np.ndarray:
    out = alpha.copy()
    out[out < 65] = 0
    return keep_largest_and_near_components(out, min_area=25)


def resize_rgba_bilinear(rgba: np.ndarray, dst_w: int, dst_h: int) -> np.ndarray:
    """High-quality premultiplied bilinear resize in numpy (prevents dark fringes)."""
    src_h, src_w, _ = rgba.shape
    a = rgba[:, :, 3:4].astype(np.float32) / 255.0
    rgb_pre = rgba[:, :, :3].astype(np.float32) * a

    src = np.concatenate([rgb_pre, a * 255.0], axis=2)

    ys = (np.arange(dst_h, dtype=np.float32) + 0.5) * (src_h / dst_h) - 0.5
    xs = (np.arange(dst_w, dtype=np.float32) + 0.5) * (src_w / dst_w) - 0.5
    ys = np.clip(ys, 0.0, src_h - 1.0)
    xs = np.clip(xs, 0.0, src_w - 1.0)

    y0 = np.floor(ys).astype(np.int32)
    x0 = np.floor(xs).astype(np.int32)
    y1 = np.minimum(y0 + 1, src_h - 1)
    x1 = np.minimum(x0 + 1, src_w - 1)

    wy = (ys - y0)[:, None, None]
    wx = (xs - x0)[None, :, None]

    top = src[y0[:, None], x0[None, :]] * (1.0 - wx) + src[y0[:, None], x1[None, :]] * wx
    bot = src[y1[:, None], x0[None, :]] * (1.0 - wx) + src[y1[:, None], x1[None, :]] * wx
    out = top * (1.0 - wy) + bot * wy

    out_a = out[:, :, 3:4] / 255.0
    safe_a = np.where(out_a > 1e-4, out_a, 1.0)
    out_rgb = np.where(out_a > 1e-4, out[:, :, :3] / safe_a, 0.0)
    res = np.concatenate([np.clip(out_rgb, 0, 255), np.clip(out[:, :, 3:4], 0, 255)], axis=2)
    return np.round(res).astype(np.uint8)


def place_on_square_canvas(rgba: np.ndarray, size: int = 1024, margin_frac: float = 0.10) -> np.ndarray:
    """Crop to tight alpha bbox and center on size x size canvas with ~10% margin."""
    ys, xs = np.where(rgba[:, :, 3] > 20)
    if len(ys) == 0 or len(xs) == 0:
        return np.zeros((size, size, 4), dtype=np.uint8)
    y0, y1 = int(ys.min()), int(ys.max()) + 1
    x0, x1 = int(xs.min()), int(xs.max()) + 1
    cropped = rgba[y0:y1, x0:x1]

    ch, cw, _ = cropped.shape
    target_box = int(round(size * (1.0 - 2.0 * margin_frac)))  # 819 px for 1024
    scale = min(target_box / cw, target_box / ch)
    nw = max(1, int(round(cw * scale)))
    nh = max(1, int(round(ch * scale)))

    resized = resize_rgba_bilinear(cropped, nw, nh)
    canvas = np.zeros((size, size, 4), dtype=np.uint8)
    ox = (size - nw) // 2
    oy = (size - nh) // 2
    canvas[oy : oy + nh, ox : ox + nw] = resized
    return canvas


def composite_over_bg(rgba: np.ndarray, bg_rgb: tuple[int, int, int]) -> np.ndarray:
    a = rgba[:, :, 3:4].astype(np.float32) / 255.0
    fg = rgba[:, :, :3].astype(np.float32)
    bg = np.array(bg_rgb, dtype=np.float32).reshape((1, 1, 3))
    out = fg * a + bg * (1.0 - a)
    return np.round(np.clip(out, 0, 255)).astype(np.uint8)


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Slice a 3x2 car concept sheet into clean 1024x1024 Multi-View PNGs for Image-to-3D."
    )
    parser.add_argument(
        "--input",
        type=Path,
        default=DEFAULT_INPUT,
        help="Path to the 3x2 concept image (default: docs/prototypes/cars/elena-gt3-cup/concept.jpg)",
    )
    parser.add_argument(
        "--out",
        type=Path,
        default=OUT_DIR,
        help="Output directory (default: out)",
    )
    parser.add_argument(
        "--size",
        type=int,
        default=1024,
        help="Square canvas size in pixels (default: 1024)",
    )
    parser.add_argument(
        "--margin",
        type=float,
        default=0.10,
        help="Margin fraction per side around tight bounding box (default: 0.10)",
    )
    return parser.parse_args()


def main() -> None:
    args = parse_args()
    input_path = args.input.resolve()
    out_dir = args.out.resolve()
    size = args.size
    margin = args.margin

    ensure_vision_binary()
    trans_dir = out_dir / "transparent"
    gray_dir = out_dir / "gray_bg"
    trans_dir.mkdir(parents=True, exist_ok=True)
    gray_dir.mkdir(parents=True, exist_ok=True)

    with tempfile.TemporaryDirectory() as td:
        tmp = Path(td)
        full_rgba = decode_image(input_path, tmp)
        full_rgb = full_rgba[:, :, :3]
        row_ranges, col_ranges = detect_grid_bounds(full_rgb)
        print(f"Detected grid rows={row_ranges}, cols={col_ranges}")

        qc_tiles: dict[str, np.ndarray] = {}
        for row, col, name, label in TILE_MAP:
            y0, y1 = row_ranges[row]
            x0, x1 = col_ranges[col]
            tile_rgb = full_rgb[y0:y1, x0:x1]
            masked_rgb = mask_top_left_badge(tile_rgb)
            alpha = run_vision_segment(masked_rgb, name, tmp)

            if name == "back":
                alpha = clean_back_brake_glow(tile_rgb, alpha)
            elif name == "top":
                alpha = clean_top_wing_shadow(tile_rgb, alpha)
            else:
                alpha = clean_general_tile(tile_rgb, alpha)

            tile_rgba = np.concatenate([tile_rgb, alpha[:, :, None]], axis=2)
            square_rgba = place_on_square_canvas(tile_rgba, size=size, margin_frac=margin)
            square_gray = composite_over_bg(square_rgba, (0xD9, 0xD9, 0xD9))

            write_png(trans_dir / f"{name}.png", square_rgba)
            write_png(gray_dir / f"{name}.png", square_gray)

            # Downsample 512x512 on magenta #FF00FF for qc_preview.png
            qc_small = resize_rgba_bilinear(square_rgba, 512, 512)
            qc_tiles[name] = composite_over_bg(qc_small, (0xFF, 0x00, 0xFF))
            print(f"Processed {label} -> {name}.png")

        # Assemble 3x2 QC preview (1536x1024)
        qc_grid = np.zeros((1024, 1536, 3), dtype=np.uint8)
        for row, col, name, _ in TILE_MAP:
            qc_grid[row * 512 : (row + 1) * 512, col * 512 : (col + 1) * 512] = qc_tiles[name]
        write_png(out_dir / "qc_preview.png", qc_grid)
        print(f"Saved QC preview: {out_dir / 'qc_preview.png'}")


if __name__ == "__main__":
    main()
