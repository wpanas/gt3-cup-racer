#!/usr/bin/env python3
"""Render a one-shot car model review pack with parallel views and 3x detail crops."""

from __future__ import annotations

import argparse
import concurrent.futures
import os
import pathlib
import platform
import shutil
import struct
import subprocess
import sys
import time
from datetime import datetime

REPO_ROOT = pathlib.Path(__file__).resolve().parent.parent

RENDERS: list[tuple[str, list[str]]] = [
    ("sheet_neutral.png", ["--track", "proving_ground", "--snapshot"]),
    ("stuttgart_rear_off.png", ["--track", "stuttgart_cup_ring", "--angle", "rear", "--brakes", "off"]),
    ("stuttgart_rear_on.png", ["--track", "stuttgart_cup_ring", "--angle", "rear", "--brakes", "on"]),
    ("stuttgart_rear34.png", ["--track", "stuttgart_cup_ring", "--angle", "rear34"]),
    ("stuttgart_side.png", ["--track", "stuttgart_cup_ring", "--angle", "side"]),
]

CROPS: list[tuple[str, str, str]] = [
    ("crop_windows.png", "sheet_neutral.png", "290:125:1470:95"),
    ("crop_headlights.png", "sheet_neutral.png", "410:155:115:520"),
    ("crop_rear_lights.png", "stuttgart_rear_on.png", "540:340:370:220"),
    ("crop_wheels.png", "sheet_neutral.png", "395:105:1425:165"),
]


def parse_args() -> argparse.Namespace:
    default_jobs = min(os.cpu_count() or 4, 5)
    parser = argparse.ArgumentParser(
        prog="./scripts/car-review.sh",
        description=(
            "Render a full car review pack in one run: neutral daylight 3x2 sheet, "
            "Stuttgart wet-dusk rear (off/on), rear34, and side views, plus 3x zoomed "
            "ffmpeg detail crops of windows, headlights, rear lights, and wheels."
        ),
    )
    parser.add_argument(
        "--out-dir",
        help="Output directory (default: proofs/car_review_<timestamp>)",
    )
    parser.add_argument(
        "--spec",
        help="Optional CarDesign JSON forwarded to car-studio --spec",
    )
    parser.add_argument(
        "--jobs",
        type=int,
        default=default_jobs,
        help=f"Max concurrent car-studio / ffmpeg workers (default: {default_jobs})",
    )
    args = parser.parse_args()
    if args.jobs < 1:
        parser.error("--jobs must be a positive integer")
    return args


def png_dimensions(path: pathlib.Path) -> tuple[int, int]:
    with path.open("rb") as fh:
        header = fh.read(24)
    if len(header) < 24 or header[:8] != b"\x89PNG\r\n\x1a\n":
        return (0, 0)
    return struct.unpack(">II", header[16:24])


def build_runtime_env(bin_dir: pathlib.Path) -> dict[str, str]:
    env = os.environ.copy()
    if env.get("CI"):
        return env
    rustc_libdir = subprocess.check_output(
        ["rustc", "--print", "target-libdir"],
        cwd=REPO_ROOT,
        text=True,
    ).strip()
    lib_var = "DYLD_FALLBACK_LIBRARY_PATH" if platform.system() == "Darwin" else "LD_LIBRARY_PATH"
    existing = env.get(lib_var, "")
    prefix = f"{bin_dir / 'deps'}:{rustc_libdir}"
    env[lib_var] = f"{prefix}:{existing}" if existing else prefix
    return env


def run_render(
    car_studio: pathlib.Path,
    out_dir: pathlib.Path,
    spec_args: list[str],
    env: dict[str, str],
    item: tuple[str, list[str]],
) -> tuple[str, bool, str]:
    filename, args = item
    out_path = out_dir / filename
    cmd = [str(car_studio), *args, *spec_args, "--out", str(out_path)]
    t0 = time.monotonic()
    proc = subprocess.run(
        cmd,
        cwd=REPO_ROOT,
        env=env,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
        text=True,
    )
    elapsed = time.monotonic() - t0
    if proc.returncode != 0:
        tail = "\n".join((proc.stderr or "").strip().splitlines()[-8:])
        return (filename, False, f"[FAIL] {filename}: exited {proc.returncode} ({elapsed:.1f}s)\n{tail}")
    w, h = png_dimensions(out_path)
    kb = out_path.stat().st_size / 1024.0
    return (filename, True, f"[OK] {out_path} ({w}x{h}, {kb:.1f} KB, {elapsed:.1f}s)")


def run_crop(
    out_dir: pathlib.Path,
    item: tuple[str, str, str],
) -> tuple[str, bool, str]:
    filename, src_name, crop_expr = item
    src_path = out_dir / src_name
    out_path = out_dir / filename
    cmd = [
        "ffmpeg",
        "-y",
        "-v",
        "error",
        "-i",
        str(src_path),
        "-vf",
        f"crop={crop_expr},scale=iw*3:ih*3:flags=lanczos",
        "-compression_level",
        "6",
        str(out_path),
    ]
    t0 = time.monotonic()
    proc = subprocess.run(
        cmd,
        cwd=REPO_ROOT,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
        text=True,
    )
    elapsed = time.monotonic() - t0
    if proc.returncode != 0:
        tail = "\n".join((proc.stderr or "").strip().splitlines()[-8:])
        return (filename, False, f"[FAIL] {filename}: ffmpeg exited {proc.returncode} ({elapsed:.1f}s)\n{tail}")
    w, h = png_dimensions(out_path)
    kb = out_path.stat().st_size / 1024.0
    return (filename, True, f"[OK] {out_path} ({w}x{h}, {kb:.1f} KB, {elapsed:.1f}s)")


def main() -> int:
    args = parse_args()

    if shutil.which("ffmpeg") is None:
        print("Error: ffmpeg is required for car-review. Install with: brew install ffmpeg", file=sys.stderr)
        return 1

    if args.spec and not pathlib.Path(args.spec).is_file():
        print(f"Error: --spec file not found: {args.spec}", file=sys.stderr)
        return 1

    out_dir = pathlib.Path(args.out_dir or f"proofs/car_review_{datetime.now().strftime('%Y%m%d-%H%M%S')}")

    build_cmd = ["cargo", "build", "--profile", "dev-play", "-p", "game", "--bin", "car-studio"]
    if not os.environ.get("CI"):
        build_cmd.extend(["--features", "dev-fast"])

    build_t0 = time.monotonic()
    subprocess.run(build_cmd, cwd=REPO_ROOT, check=True)
    build_secs = time.monotonic() - build_t0

    target_dir = pathlib.Path(os.environ.get("CARGO_TARGET_DIR") or (REPO_ROOT / "target"))
    bin_dir = target_dir / "dev-play"
    car_studio = bin_dir / "car-studio"
    runtime_env = build_runtime_env(bin_dir)
    spec_args = ["--spec", args.spec] if args.spec else []

    out_dir.mkdir(parents=True, exist_ok=True)

    render_t0 = time.monotonic()
    render_results: dict[str, tuple[bool, str]] = {}
    with concurrent.futures.ThreadPoolExecutor(max_workers=min(args.jobs, len(RENDERS))) as pool:
        future_map = {
            pool.submit(run_render, car_studio, out_dir, spec_args, runtime_env, item): item[0]
            for item in RENDERS
        }
        for future in concurrent.futures.as_completed(future_map):
            name, ok, msg = future.result()
            render_results[name] = (ok, msg)
    render_secs = time.monotonic() - render_t0

    failures = 0
    for name, _ in RENDERS:
        ok, msg = render_results[name]
        print(msg, file=sys.stdout if ok else sys.stderr, flush=True)
        if not ok:
            failures += 1

    if failures > 0:
        return 1

    crop_t0 = time.monotonic()
    crop_results: dict[str, tuple[bool, str]] = {}
    with concurrent.futures.ThreadPoolExecutor(max_workers=min(args.jobs, len(CROPS))) as pool:
        future_map = {pool.submit(run_crop, out_dir, item): item[0] for item in CROPS}
        for future in concurrent.futures.as_completed(future_map):
            name, ok, msg = future.result()
            crop_results[name] = (ok, msg)
    crop_secs = time.monotonic() - crop_t0

    for name, _, _ in CROPS:
        ok, msg = crop_results[name]
        print(msg, file=sys.stdout if ok else sys.stderr, flush=True)
        if not ok:
            failures += 1

    total_secs = build_secs + render_secs + crop_secs
    print(
        f"Car review ready in {out_dir}/ "
        f"(build {build_secs:.1f}s, render {render_secs:.1f}s, crop {crop_secs:.1f}s, "
        f"total {total_secs:.1f}s, jobs={args.jobs})",
        flush=True,
    )
    return 1 if failures > 0 else 0


if __name__ == "__main__":
    sys.exit(main())
