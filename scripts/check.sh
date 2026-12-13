#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
source "$SCRIPT_DIR/env.sh"

cd "$REPO_ROOT"

mode="${1:-fast}"

run_fast() {
    echo "==> [sim] unit tests"
    cargo test -p sim
    echo "==> [sim] telemetry benchmark"
    cargo run -p sim --bin sim-bench
    echo "==> [sim] clippy"
    cargo clippy -p sim --all-targets -- -D warnings
}

run_full() {
    run_fast
    echo "==> [workspace] unit tests (native dev-fast)"
    cargo test --workspace --features game/dev-fast
    echo "==> [workspace] native dev-fast clippy"
    cargo clippy --workspace --features game/dev-fast --all-targets -- -D warnings
    echo "==> [game] wasm32 check"
    cargo check -p game --target wasm32-unknown-unknown
}

run_web() {
    echo "==> [web] trunk build"
    trunk build
}

case "$mode" in
    fast)
        run_fast
        ;;
    full)
        run_full
        ;;
    web)
        run_web
        ;;
    all)
        run_full
        run_web
        ;;
    *)
        echo "Usage: $0 {fast|full|web|all}" >&2
        exit 1
        ;;
esac
