#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
GT3_DEFER_INVALIDATION=1 source "$SCRIPT_DIR/env.sh"

cd "$REPO_ROOT"

for arg in "$@"; do
    case "$arg" in
        -h|--help)
            exec python3 "$SCRIPT_DIR/car-review.py" "$@"
            ;;
    esac
done

gt3_with_cache_lock dev-play python3 "$SCRIPT_DIR/car-review.py" "$@"
