#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
source "$SCRIPT_DIR/env.sh"

cd "$REPO_ROOT"

if ! command -v ffmpeg >/dev/null 2>&1; then
    echo "Error: ffmpeg is required for video proof capture. Install with: brew install ffmpeg" >&2
    exit 1
fi

has_out=0
has_help=0
scenario="race"
expect_scenario=0

for arg in "$@"; do
    if [[ "$expect_scenario" -eq 1 ]]; then
        scenario="$arg"
        expect_scenario=0
        continue
    fi
    case "$arg" in
        --out)
            has_out=1
            ;;
        -h|--help)
            has_help=1
            ;;
        --scenario)
            expect_scenario=1
            ;;
    esac
done

extra_args=()
if [[ "$has_out" -eq 0 && "$has_help" -eq 0 ]]; then
    timestamp="$(date +%Y%m%d-%H%M%S)"
    extra_args+=(--out "proofs/proof_${scenario}_${timestamp}.mp4")
fi

exec cargo run --profile dev-play -p game --bin record-proof --features dev-fast -- "$@" ${extra_args[@]+"${extra_args[@]}"}
