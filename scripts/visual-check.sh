#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
GT3_DEFER_INVALIDATION=1 source "$SCRIPT_DIR/env.sh"

cd "$REPO_ROOT"

REF_DIR="$REPO_ROOT/tests/visual-refs"
PROOFS_DIR="$REPO_ROOT/proofs"
THRESHOLD="${VISUAL_SSIM_THRESHOLD:-0.985}"
UPDATE=0
ONLY=""

print_usage() {
    cat <<'EOF'
Usage: ./scripts/visual-check.sh [OPTIONS]

Automated perceptual visual regression check for car snapshots and proof posters.

Options:
  --update               Regenerate compressed reference PNGs in tests/visual-refs/
  --threshold <float>    Minimum SSIM score to pass (default: 0.985)
  --only <name>          Run a single target: car_sheet | race | oversteer | off_track | curb_cut | ghost_finish | wall_impact | debris | loading | overview | pause_menu | pause_countdown | pause_tracks | zandvoort_race | zandvoort_overview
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

TARGETS=(car_sheet race oversteer off_track curb_cut ghost_finish wall_impact debris loading overview pause_menu pause_countdown pause_tracks zandvoort_race zandvoort_overview)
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

TMP_DIR="$(mktemp -d)"
cleanup() {
    rm -rf "$TMP_DIR"
}
trap cleanup EXIT

render_target() {
    local name="$1"
    local out_png="$2"
    local feature_args=()
    if [[ -z "${CI:-}" ]]; then
        feature_args=(--features dev-fast)
    fi

    case "$name" in
        car_sheet)
            cargo run --profile dev-play -p game --bin car-studio ${feature_args[@]+"${feature_args[@]}"} -- \
                --snapshot --out "$out_png" >/dev/null
            ;;
        race)
            cargo run --profile dev-play -p game --bin record-proof ${feature_args[@]+"${feature_args[@]}"} -- \
                --scenario race --skip 1.5 --duration 1.5 --fps 15 --poster "$out_png" --poster-only >/dev/null
            ;;
        oversteer)
            cargo run --profile dev-play -p game --bin record-proof ${feature_args[@]+"${feature_args[@]}"} -- \
                --scenario oversteer --skip 1.5 --duration 1.5 --fps 15 --poster "$out_png" --poster-only >/dev/null
            ;;
        off_track)
            cargo run --profile dev-play -p game --bin record-proof ${feature_args[@]+"${feature_args[@]}"} -- \
                --scenario off-track --skip 3.2 --duration 2.3 --fps 15 --poster "$out_png" --poster-only >/dev/null
            ;;
        curb_cut)
            cargo run --profile dev-play -p game --bin record-proof ${feature_args[@]+"${feature_args[@]}"} -- \
                --scenario curb-cut --skip 5.0 --duration 2.5 --fps 15 --poster "$out_png" --poster-only >/dev/null
            ;;
        ghost_finish)
            cargo run --profile dev-play -p game --bin record-proof ${feature_args[@]+"${feature_args[@]}"} -- \
                --scenario ghost-finish --skip 2.5 --duration 2.2 --fps 15 --poster "$out_png" --poster-only >/dev/null
            ;;
        wall_impact)
            cargo run --profile dev-play -p game --bin record-proof ${feature_args[@]+"${feature_args[@]}"} -- \
                --scenario wall-impact --camera close --skip 3.7 --duration 2.5 --fps 15 --poster "$out_png" --poster-only >/dev/null
            ;;
        debris)
            cargo run --profile dev-play -p game --bin record-proof ${feature_args[@]+"${feature_args[@]}"} -- \
                --scenario debris --camera close --skip 3.8 --duration 2.0 --fps 15 --poster "$out_png" --poster-only >/dev/null
            ;;
        loading)
            cargo run --profile dev-play -p game --bin record-proof ${feature_args[@]+"${feature_args[@]}"} -- \
                --scenario loading --duration 0.35 --fps 15 --poster "$out_png" --poster-only >/dev/null
            ;;
        overview)
            cargo run --profile dev-play -p game --bin record-proof ${feature_args[@]+"${feature_args[@]}"} -- \
                --scenario race --camera overview --skip 10.0 --duration 1.5 --fps 15 --poster "$out_png" --poster-only >/dev/null
            ;;
        pause_menu)
            cargo run --profile dev-play -p game --bin record-proof ${feature_args[@]+"${feature_args[@]}"} -- \
                --scenario pause --duration 2.8 --fps 15 --poster "$out_png" --poster-only >/dev/null
            ;;
        pause_countdown)
            cargo run --profile dev-play -p game --bin record-proof ${feature_args[@]+"${feature_args[@]}"} -- \
                --scenario pause --duration 5.0 --fps 15 --poster "$out_png" --poster-only >/dev/null
            ;;
        pause_tracks)
            cargo run --profile dev-play -p game --bin record-proof ${feature_args[@]+"${feature_args[@]}"} -- \
                --scenario pause-tracks --duration 2.8 --fps 15 --poster "$out_png" --poster-only >/dev/null
            ;;
        zandvoort_race)
            cargo run --profile dev-play -p game --bin record-proof ${feature_args[@]+"${feature_args[@]}"} -- \
                --track zandvoort --scenario race --skip 1.5 --duration 1.5 --fps 15 --poster "$out_png" --poster-only >/dev/null
            ;;
        zandvoort_overview)
            cargo run --profile dev-play -p game --bin record-proof ${feature_args[@]+"${feature_args[@]}"} -- \
                --track zandvoort --camera overview --scenario race --skip 10.0 --duration 1.5 --fps 15 --poster "$out_png" --poster-only >/dev/null
            ;;
    esac
}

run_visual_suite() {
    local failures=0
    mkdir -p "$REF_DIR"

    for name in "${TARGETS[@]}"; do
        local cand_png="$TMP_DIR/${name}.png"
        local ref_png="$REF_DIR/${name}.png"

        render_target "$name" "$cand_png"

        if [[ "$UPDATE" -eq 1 ]]; then
            ffmpeg -y -v error -i "$cand_png" -compression_level 9 "$ref_png"
            local size
            size="$(wc -c < "$ref_png" | tr -d ' ')"
            echo "[UPDATE] $name -> tests/visual-refs/${name}.png (${size} bytes)"
            continue
        fi

        if [[ ! -f "$ref_png" ]]; then
            echo "[FAIL] $name: missing reference tests/visual-refs/${name}.png (run ./scripts/visual-check.sh --update)" >&2
            failures=$((failures + 1))
            continue
        fi

        local ssim_out ssim_score passed
        ssim_out="$(ffmpeg -v info -i "$cand_png" -i "$ref_png" -lavfi "ssim=stats_file=-" -f null - 2>&1 || true)"
        ssim_score="$(python3 -c '
import re, sys
text = sys.stdin.read()
m = re.findall(r"All:([0-9]+(?:\.[0-9]+)?)", text)
print(m[-1] if m else "")
' <<< "$ssim_out")"

        if [[ -z "$ssim_score" ]]; then
            echo "[FAIL] $name: could not parse SSIM score from ffmpeg output" >&2
            failures=$((failures + 1))
            continue
        fi

        passed="$(python3 -c "print('1' if float('$ssim_score') >= float('$THRESHOLD') else '0')")"
        if [[ "$passed" == "1" ]]; then
            echo "[PASS] $name (SSIM $ssim_score >= $THRESHOLD)"
        else
            mkdir -p "$PROOFS_DIR"
            local actual_png="$PROOFS_DIR/visual_actual_${name}.png"
            local diff_png="$PROOFS_DIR/visual_diff_${name}.png"
            ffmpeg -y -v error -i "$cand_png" -compression_level 9 "$actual_png"
            ffmpeg -y -v error -i "$cand_png" -i "$ref_png" \
                -lavfi "blend=all_mode=difference,lutrgb=r='clip(val*4,0,255)':g='clip(val*4,0,255)':b='clip(val*4,0,255)'" \
                "$diff_png"
            echo "[FAIL] $name (SSIM $ssim_score < $THRESHOLD) -> diff: proofs/visual_diff_${name}.png" >&2
            failures=$((failures + 1))
        fi
    done

    if [[ "$failures" -gt 0 ]]; then
        echo "Hint: inspect proofs/visual_diff_<name>.png; if intentional, run ./scripts/visual-check.sh --update" >&2
        return 1
    fi
    return 0
}

export REF_DIR PROOFS_DIR THRESHOLD UPDATE TMP_DIR
export -f render_target run_visual_suite
gt3_with_cache_lock dev-play bash -c '
    set -euo pipefail
    TARGETS=("$@")
    run_visual_suite
' _ "${TARGETS[@]}"
