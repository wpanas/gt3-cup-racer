#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
GT3_DEFER_INVALIDATION=1 source "$SCRIPT_DIR/env.sh"

cd "$REPO_ROOT"

REF_DIR="$REPO_ROOT/tests/visual-refs"
PROOFS_DIR="$REPO_ROOT/proofs"
THRESHOLD="${VISUAL_SSIM_THRESHOLD:-0.985}"
JOBS="${VISUAL_JOBS:-}"
UPDATE=0
ONLY=""

print_usage() {
    cat <<'EOF'
Usage: ./scripts/visual-check.sh [OPTIONS]

Automated perceptual visual regression check for car snapshots and proof posters.

Options:
  --update               Regenerate compressed reference PNGs in tests/visual-refs/
  --threshold <float>    Minimum SSIM score to pass (default: 0.985)
  --only <name>          Run a single target: car_sheet | race | oversteer | off_track | curb_cut | ghost_finish | wall_impact | debris | loading | overview | pause_menu | pause_countdown | pause_tracks | stuttgart_race | stuttgart_overview | stuttgart_aerial | zandvoort_race | zandvoort_overview | zandvoort_aerial
  --jobs <n>             Max concurrent render/check workers (default: auto, up to 4)
  -h, --help             Show this help message
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --update)
            UPDATE=1
            shift
            ;;
        --threshold)
            if [[ $# -lt 2 ]]; then
                echo "Error: --threshold requires a value" >&2
                exit 2
            fi
            THRESHOLD="$2"
            shift 2
            ;;
        --only)
            if [[ $# -lt 2 ]]; then
                echo "Error: --only requires a target name" >&2
                exit 2
            fi
            ONLY="$2"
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
    echo "Error: ffmpeg is required for visual regression checks. Install with: brew install ffmpeg" >&2
    exit 1
fi

if ! command -v python3 >/dev/null 2>&1; then
    echo "Error: python3 is required for visual regression checks." >&2
    exit 1
fi

# Ordered roughly heaviest-first so parallel waves stay balanced without stragglers.
TARGETS=(car_sheet pause_countdown pause_menu pause_tracks curb_cut wall_impact off_track ghost_finish debris oversteer race stuttgart_race zandvoort_race overview stuttgart_overview zandvoort_overview loading stuttgart_aerial zandvoort_aerial)
if [[ -n "$ONLY" ]]; then
    local_match=0
    for t in "${TARGETS[@]}"; do
        if [[ "$t" == "$ONLY" ]]; then
            local_match=1
            break
        fi
    done
    if [[ "$local_match" -eq 1 ]]; then
        TARGETS=("$ONLY")
    else
        echo "Error: unknown target '$ONLY'. Expected one of: ${TARGETS[*]}" >&2
        exit 2
    fi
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
    if [[ "$CPUS" -gt 4 ]]; then
        JOBS=4
    else
        JOBS="$CPUS"
    fi
fi
if ! [[ "$JOBS" =~ ^[1-9][0-9]*$ ]]; then
    echo "Error: --jobs must be a positive integer, got '$JOBS'" >&2
    exit 2
fi
if [[ "$JOBS" -gt "${#TARGETS[@]}" ]]; then
    JOBS="${#TARGETS[@]}"
fi

TMP_DIR="$(mktemp -d)"
cleanup() {
    rm -rf "$TMP_DIR"
}
trap cleanup EXIT

run_visual_suite() {
    local target_dir="${CARGO_TARGET_DIR:-$REPO_ROOT/target}"
    local bin_dir="$target_dir/dev-play"
    local feature_args=()
    if [[ -z "${CI:-}" ]]; then
        feature_args=(--features dev-fast)
    fi

    local need_studio=0
    local need_proof=0
    local name
    for name in "${TARGETS[@]}"; do
        if [[ "$name" == "car_sheet" ]]; then
            need_studio=1
        else
            need_proof=1
        fi
    done

    local bin_args=()
    if [[ "$need_studio" -eq 1 ]]; then
        bin_args+=(--bin car-studio)
    fi
    if [[ "$need_proof" -eq 1 ]]; then
        bin_args+=(--bin record-proof)
    fi

    local build_start="$SECONDS"
    cargo build --profile dev-play -p game "${bin_args[@]}" ${feature_args[@]+"${feature_args[@]}"}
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

    # Avoid lavapipe LLVM thread oversubscription when running multiple workers in parallel.
    if [[ "$(uname -s)" == "Linux" && "$JOBS" -gt 1 && -z "${LP_NUM_THREADS:-}" ]]; then
        local lp_threads=$((CPUS / JOBS))
        if [[ "$lp_threads" -lt 1 ]]; then
            lp_threads=1
        fi
        export LP_NUM_THREADS="$lp_threads"
    fi

    mkdir -p "$REF_DIR"
    python3 - "$bin_dir" "$REF_DIR" "$PROOFS_DIR" "$TMP_DIR" "$THRESHOLD" "$UPDATE" "$JOBS" "$build_secs" "${TARGETS[@]}" <<'PY'
import concurrent.futures
import os
import re
import subprocess
import sys
import time

(
    bin_dir,
    ref_dir,
    proofs_dir,
    tmp_dir,
    threshold_str,
    update_str,
    jobs_str,
    build_secs_str,
) = sys.argv[1:9]
targets = sys.argv[9:]

threshold = float(threshold_str)
update = update_str == "1"
jobs = int(jobs_str)
build_secs = int(build_secs_str)

car_studio = os.path.join(bin_dir, "car-studio")
record_proof = os.path.join(bin_dir, "record-proof")


def build_render_cmd(name: str, out_png: str) -> list[str]:
    if name == "car_sheet":
        return [car_studio, "--track", "proving_ground", "--snapshot", "--out", out_png]
    specs = {
        "race": ["--track", "proving_ground", "--scenario", "race", "--skip", "1.5", "--duration", "1.5"],
        "oversteer": ["--track", "proving_ground", "--scenario", "oversteer", "--skip", "1.5", "--duration", "1.5"],
        "off_track": ["--track", "proving_ground", "--scenario", "off-track", "--skip", "3.2", "--duration", "2.3"],
        "curb_cut": ["--track", "proving_ground", "--scenario", "curb-cut", "--skip", "5.0", "--duration", "2.5"],
        "ghost_finish": ["--track", "proving_ground", "--scenario", "ghost-finish", "--skip", "2.5", "--duration", "2.2"],
        "wall_impact": ["--track", "proving_ground", "--scenario", "wall-impact", "--camera", "close", "--skip", "3.60", "--duration", "2.1"],
        "debris": ["--track", "proving_ground", "--scenario", "debris", "--camera", "close", "--skip", "4.8", "--duration", "2.8"],
        "loading": ["--track", "proving_ground", "--scenario", "loading", "--duration", "0.35"],
        "overview": ["--track", "proving_ground", "--scenario", "race", "--camera", "overview", "--skip", "10.0", "--duration", "1.5"],
        "pause_menu": ["--track", "proving_ground", "--scenario", "pause", "--duration", "2.8"],
        "pause_countdown": ["--track", "proving_ground", "--scenario", "pause", "--duration", "5.0"],
        "pause_tracks": ["--track", "proving_ground", "--scenario", "pause-tracks", "--duration", "2.8"],
        "stuttgart_race": ["--track", "stuttgart_cup_ring", "--scenario", "race", "--skip", "1.5", "--duration", "1.5"],
        "stuttgart_overview": ["--track", "stuttgart_cup_ring", "--camera", "overview", "--scenario", "race", "--skip", "10.0", "--duration", "1.5"],
        "stuttgart_aerial": ["--track", "stuttgart_cup_ring", "--scenario", "aerial", "--duration", "0.2"],
        "zandvoort_race": ["--track", "zandvoort", "--scenario", "race", "--skip", "1.5", "--duration", "1.5"],
        "zandvoort_overview": ["--track", "zandvoort", "--camera", "overview", "--scenario", "race", "--skip", "10.0", "--duration", "1.5"],
        "zandvoort_aerial": ["--track", "zandvoort", "--scenario", "aerial", "--duration", "0.2"],
    }
    return [record_proof, *specs[name], "--fps", "15", "--poster", out_png, "--poster-only"]


def run_one(name: str) -> tuple[str, bool, str]:
    t0 = time.monotonic()
    cand_png = os.path.join(tmp_dir, f"{name}.png")
    ref_png = os.path.join(ref_dir, f"{name}.png")

    proc = subprocess.run(
        build_render_cmd(name, cand_png),
        stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
        text=True,
    )
    if proc.returncode != 0:
        elapsed = time.monotonic() - t0
        err_tail = (proc.stderr or "").strip().splitlines()[-8:]
        detail = "\n".join(err_tail)
        return (
            name,
            False,
            f"[FAIL] {name}: render exited with code {proc.returncode} ({elapsed:.1f}s)\n{detail}",
        )

    if update:
        ff = subprocess.run(
            ["ffmpeg", "-y", "-v", "error", "-i", cand_png, "-compression_level", "9", ref_png],
            stderr=subprocess.PIPE,
            text=True,
        )
        elapsed = time.monotonic() - t0
        if ff.returncode != 0:
            return (name, False, f"[FAIL] {name}: ffmpeg compress failed ({elapsed:.1f}s): {ff.stderr.strip()}")
        size = os.path.getsize(ref_png)
        return (name, True, f"[UPDATE] {name} -> tests/visual-refs/{name}.png ({size} bytes, {elapsed:.1f}s)")

    if not os.path.isfile(ref_png):
        elapsed = time.monotonic() - t0
        return (
            name,
            False,
            f"[FAIL] {name}: missing reference tests/visual-refs/{name}.png (run ./scripts/visual-check.sh --update) ({elapsed:.1f}s)",
        )

    ssim_proc = subprocess.run(
        ["ffmpeg", "-v", "info", "-i", cand_png, "-i", ref_png, "-lavfi", "ssim=stats_file=-", "-f", "null", "-"],
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
    )
    matches = re.findall(r"All:([0-9]+(?:\.[0-9]+)?)", ssim_proc.stdout or "")
    if not matches:
        elapsed = time.monotonic() - t0
        return (name, False, f"[FAIL] {name}: could not parse SSIM score from ffmpeg output ({elapsed:.1f}s)")

    ssim_str = matches[-1]
    ssim_val = float(ssim_str)
    elapsed = time.monotonic() - t0
    if ssim_val >= threshold:
        return (name, True, f"[PASS] {name} (SSIM {ssim_str} >= {threshold_str}, {elapsed:.1f}s)")

    os.makedirs(proofs_dir, exist_ok=True)
    actual_png = os.path.join(proofs_dir, f"visual_actual_{name}.png")
    diff_png = os.path.join(proofs_dir, f"visual_diff_{name}.png")
    subprocess.run(
        ["ffmpeg", "-y", "-v", "error", "-i", cand_png, "-compression_level", "9", actual_png],
        check=True,
    )
    subprocess.run(
        [
            "ffmpeg",
            "-y",
            "-v",
            "error",
            "-i",
            cand_png,
            "-i",
            ref_png,
            "-lavfi",
            "[0:v]format=rgb24[a];[1:v]format=rgb24[b];[a][b]blend=all_mode=difference,lutrgb=r='clip(val*4,0,255)':g='clip(val*4,0,255)':b='clip(val*4,0,255)'",
            diff_png,
        ],
        check=True,
    )
    return (
        name,
        False,
        f"[FAIL] {name} (SSIM {ssim_str} < {threshold_str}, {elapsed:.1f}s) -> diff: proofs/visual_diff_{name}.png",
    )


run_start = time.monotonic()
failures = 0
with concurrent.futures.ThreadPoolExecutor(max_workers=jobs) as pool:
    future_map = {pool.submit(run_one, t): t for t in targets}
    for future in concurrent.futures.as_completed(future_map):
        _name, ok, msg = future.result()
        stream = sys.stdout if ok else sys.stderr
        print(msg, file=stream, flush=True)
        if not ok:
            failures += 1

run_secs = time.monotonic() - run_start
passed = len(targets) - failures
action = "updated" if update else "passed"
print(
    f"Visual regression: {passed}/{len(targets)} {action} "
    f"(build {build_secs}s, render+ssim {run_secs:.1f}s, jobs={jobs})",
    flush=True,
)
if failures > 0:
    print(
        "Hint: inspect proofs/visual_diff_<name>.png; if intentional, run ./scripts/visual-check.sh --update",
        file=sys.stderr,
    )
    sys.exit(1)
PY
}

export REPO_ROOT REF_DIR PROOFS_DIR THRESHOLD UPDATE TMP_DIR JOBS CPUS
export -f run_visual_suite
gt3_with_cache_lock dev-play bash -c '
    set -euo pipefail
    TARGETS=("$@")
    run_visual_suite
' _ "${TARGETS[@]}"
