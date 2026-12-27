#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
GT3_DEFER_INVALIDATION=1 source "$SCRIPT_DIR/env.sh"

cd "$REPO_ROOT"

OUT_DIR=""
SPEC=""
JOBS=""

print_usage() {
    cat <<'EOF'
Usage: ./scripts/car-review.sh [OPTIONS]

Render a full car review pack in one run:
  - Neutral daylight 3x2 contact sheet (sheet_neutral.png)
  - Stuttgart wet-dusk rear (brakes off/on), rear34, and side views
  - 3x zoomed ffmpeg detail crops of windows, headlights, rear lights, and wheels

Options:
  --out-dir <dir>    Output directory (default: proofs/car_review_<timestamp>)
  --spec <path>      Optional CarDesign JSON forwarded to car-studio --spec
  --jobs <n>         Max concurrent car-studio / ffmpeg workers (default: auto, up to 5)
  -h, --help         Show this help message
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --out-dir)
            if [[ $# -lt 2 ]]; then
                echo "Error: --out-dir requires a value" >&2
                exit 2
            fi
            OUT_DIR="$2"
            shift 2
            ;;
        --spec)
            if [[ $# -lt 2 ]]; then
                echo "Error: --spec requires a value" >&2
                exit 2
            fi
            SPEC="$2"
            shift 2
            ;;
        --jobs)
            if [[ $# -lt 2 ]]; then
                echo "Error: --jobs requires a positive integer" >&2
                exit 2
            fi
            JOBS="$2"
            shift 2
            ;;
        -h|--help)
            print_usage
            exit 0
            ;;
        *)
            echo "Error: unknown argument '$1'" >&2
            print_usage >&2
            exit 2
            ;;
    esac
done

if ! command -v ffmpeg >/dev/null 2>&1; then
    echo "Error: ffmpeg is required for car-review.sh. Install with: brew install ffmpeg" >&2
    exit 1
fi

if ! command -v python3 >/dev/null 2>&1; then
    echo "Error: python3 is required for car-review.sh." >&2
    exit 1
fi

if [[ -z "$OUT_DIR" ]]; then
    timestamp="$(date +%Y%m%d-%H%M%S)"
    OUT_DIR="proofs/car_review_${timestamp}"
fi

if [[ -n "$SPEC" && ! -f "$SPEC" ]]; then
    echo "Error: --spec file not found: $SPEC" >&2
    exit 1
fi

detect_cpus() {
    if command -v nproc >/dev/null 2>&1; then
        nproc
    elif command -v sysctl >/dev/null 2>&1; then
        sysctl -n hw.ncpu
    else
        echo 4
    fi
}

CPUS="$(detect_cpus)"
if [[ -z "$JOBS" ]]; then
    if [[ "$CPUS" -gt 5 ]]; then
        JOBS=5
    else
        JOBS="$CPUS"
    fi
fi
if ! [[ "$JOBS" =~ ^[1-9][0-9]*$ ]]; then
    echo "Error: --jobs must be a positive integer, got '$JOBS'" >&2
    exit 2
fi

run_car_review() {
    local target_dir="${CARGO_TARGET_DIR:-$REPO_ROOT/target}"
    local bin_dir="$target_dir/dev-play"
    local feature_args=()
    if [[ -z "${CI:-}" ]]; then
        feature_args=(--features dev-fast)
    fi

    local build_start="$SECONDS"
    cargo build --profile dev-play -p game --bin car-studio ${feature_args[@]+"${feature_args[@]}"}
    local build_secs=$((SECONDS - build_start))

    if [[ -z "${CI:-}" ]]; then
        local rustc_libdir
        rustc_libdir="$(rustc --print target-libdir)"
        if [[ "$(uname -s)" == "Darwin" ]]; then
            export DYLD_FALLBACK_LIBRARY_PATH="$bin_dir/deps:$rustc_libdir:${DYLD_FALLBACK_LIBRARY_PATH:-}"
        else
            export LD_LIBRARY_PATH="$bin_dir/deps:$rustc_libdir:${LD_LIBRARY_PATH:-}"
        fi
    fi

    mkdir -p "$OUT_DIR"

    python3 - "$bin_dir" "$OUT_DIR" "$JOBS" "$build_secs" "$SPEC" <<'PY'
import concurrent.futures
import os
import struct
import subprocess
import sys
import time

bin_dir, out_dir, jobs_str, build_secs_str, spec = sys.argv[1:6]
jobs = int(jobs_str)
build_secs = int(build_secs_str)

car_studio = os.path.join(bin_dir, "car-studio")
spec_args = ["--spec", spec] if spec else []

renders = [
    ("sheet_neutral.png", ["--track", "proving_ground", "--snapshot"]),
    ("stuttgart_rear_off.png", ["--track", "stuttgart_cup_ring", "--angle", "rear", "--brakes", "off"]),
    ("stuttgart_rear_on.png", ["--track", "stuttgart_cup_ring", "--angle", "rear", "--brakes", "on"]),
    ("stuttgart_rear34.png", ["--track", "stuttgart_cup_ring", "--angle", "rear34"]),
    ("stuttgart_side.png", ["--track", "stuttgart_cup_ring", "--angle", "side"]),
]

crops = [
    ("crop_windows.png", "sheet_neutral.png", "290:125:1470:95"),
    ("crop_headlights.png", "sheet_neutral.png", "410:155:115:520"),
    ("crop_rear_lights.png", "stuttgart_rear_on.png", "540:340:370:220"),
    ("crop_wheels.png", "sheet_neutral.png", "395:105:1425:165"),
]


def png_dimensions(path: str) -> tuple[int, int]:
    with open(path, "rb") as fh:
        header = fh.read(24)
    if len(header) < 24 or header[:8] != b"\x89PNG\r\n\x1a\n":
        return (0, 0)
    return struct.unpack(">II", header[16:24])


def run_render(item: tuple[str, list[str]]) -> tuple[str, bool, str]:
    filename, args = item
    out_path = os.path.join(out_dir, filename)
    cmd = [car_studio, *args, *spec_args, "--out", out_path]
    t0 = time.monotonic()
    proc = subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
    elapsed = time.monotonic() - t0
    if proc.returncode != 0:
        tail = "\n".join((proc.stderr or "").strip().splitlines()[-8:])
        return (filename, False, f"[FAIL] {filename}: exited {proc.returncode} ({elapsed:.1f}s)\n{tail}")
    w, h = png_dimensions(out_path)
    kb = os.path.getsize(out_path) / 1024.0
    return (filename, True, f"[OK] {out_path} ({w}x{h}, {kb:.1f} KB, {elapsed:.1f}s)")


def run_crop(item: tuple[str, str, str]) -> tuple[str, bool, str]:
    filename, src_name, crop_expr = item
    src_path = os.path.join(out_dir, src_name)
    out_path = os.path.join(out_dir, filename)
    cmd = [
        "ffmpeg",
        "-y",
        "-v",
        "error",
        "-i",
        src_path,
        "-vf",
        f"crop={crop_expr},scale=iw*3:ih*3:flags=lanczos",
        "-compression_level",
        "6",
        out_path,
    ]
    t0 = time.monotonic()
    proc = subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
    elapsed = time.monotonic() - t0
    if proc.returncode != 0:
        tail = "\n".join((proc.stderr or "").strip().splitlines()[-8:])
        return (filename, False, f"[FAIL] {filename}: ffmpeg exited {proc.returncode} ({elapsed:.1f}s)\n{tail}")
    w, h = png_dimensions(out_path)
    kb = os.path.getsize(out_path) / 1024.0
    return (filename, True, f"[OK] {out_path} ({w}x{h}, {kb:.1f} KB, {elapsed:.1f}s)")


render_t0 = time.monotonic()
render_results: dict[str, tuple[bool, str]] = {}
with concurrent.futures.ThreadPoolExecutor(max_workers=min(jobs, len(renders))) as pool:
    future_map = {pool.submit(run_render, item): item[0] for item in renders}
    for future in concurrent.futures.as_completed(future_map):
        name, ok, msg = future.result()
        render_results[name] = (ok, msg)
render_secs = time.monotonic() - render_t0

failures = 0
for name, _ in renders:
    ok, msg = render_results[name]
    print(msg, file=sys.stdout if ok else sys.stderr, flush=True)
    if not ok:
        failures += 1

if failures > 0:
    sys.exit(1)

crop_t0 = time.monotonic()
crop_results: dict[str, tuple[bool, str]] = {}
with concurrent.futures.ThreadPoolExecutor(max_workers=min(jobs, len(crops))) as pool:
    future_map = {pool.submit(run_crop, item): item[0] for item in crops}
    for future in concurrent.futures.as_completed(future_map):
        name, ok, msg = future.result()
        crop_results[name] = (ok, msg)
crop_secs = time.monotonic() - crop_t0

for name, _, _ in crops:
    ok, msg = crop_results[name]
    print(msg, file=sys.stdout if ok else sys.stderr, flush=True)
    if not ok:
        failures += 1

total_secs = build_secs + render_secs + crop_secs
print(
    f"Car review ready in {out_dir}/ "
    f"(build {build_secs}s, render {render_secs:.1f}s, crop {crop_secs:.1f}s, total {total_secs:.1f}s, jobs={jobs})",
    flush=True,
)

if failures > 0:
    sys.exit(1)
PY
}

export REPO_ROOT OUT_DIR SPEC JOBS
export -f run_car_review
gt3_with_cache_lock dev-play bash -c '
    set -euo pipefail
    run_car_review
'
