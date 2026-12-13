#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
source "$SCRIPT_DIR/env.sh"

cd "$REPO_ROOT"

has_out=0
has_help=0
angle=""
expect_angle=0

for arg in "$@"; do
    if [[ "$expect_angle" -eq 1 ]]; then
        angle="$arg"
        expect_angle=0
        continue
    fi
    case "$arg" in
        --out)
            has_out=1
            ;;
        -h|--help)
            has_help=1
            ;;
        --angle)
            expect_angle=1
            ;;
    esac
done

extra_args=()
if [[ "$has_out" -eq 0 && "$has_help" -eq 0 ]]; then
    timestamp="$(date +%Y%m%d-%H%M%S)"
    if [[ -n "$angle" ]]; then
        extra_args+=(--out "proofs/car_${angle}_${timestamp}.png")
    else
        extra_args+=(--out "proofs/car_sheet_${timestamp}.png")
    fi
fi

exec cargo run --profile dev-play -p game --bin car-studio --features dev-fast -- --snapshot "$@" ${extra_args[@]+"${extra_args[@]}"}
