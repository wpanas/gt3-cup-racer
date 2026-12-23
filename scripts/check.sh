#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
GT3_DEFER_INVALIDATION=1 source "$SCRIPT_DIR/env.sh"

cd "$REPO_ROOT"

mode="${1:-fast}"

run_quality() {
    echo "==> [quality] rustfmt check"
    cargo fmt --all -- --check
    echo "==> [quality] file-size & expect ratchet"
    python3 "$SCRIPT_DIR/quality-ratchet.py" check-files
}

run_docs() {
    echo "==> [docs] doc drift check"
    python3 "$SCRIPT_DIR/quality-ratchet.py" check-docs
}

run_fast() {
    run_quality
    gt3_with_cache_lock debug bash -c '
        set -euo pipefail
        echo "==> [sim] unit tests"
        cargo test -p sim
        echo "==> [sim] telemetry benchmark"
        cargo run -p sim --bin sim-bench
        echo "==> [sim] clippy"
        cargo clippy -p sim --all-targets -- -D warnings
    '
}

run_native_inner() {
    local feature_args=()
    if [[ -z "${CI:-}" ]]; then
        feature_args=(--features game/dev-fast)
    fi

    echo "==> [workspace] unit tests (native${feature_args:+ dev-fast})"
    cargo test --workspace ${feature_args[@]+"${feature_args[@]}"}
    echo "==> [workspace] native${feature_args:+ dev-fast} clippy"
    cargo clippy --workspace ${feature_args[@]+"${feature_args[@]}"} --all-targets -- -D warnings

    local dev_tools_features="game/dev-tools"
    if [[ -z "${CI:-}" ]]; then
        dev_tools_features="game/dev-fast,game/dev-tools"
    fi
    echo "==> [game] native dev-tools clippy"
    cargo clippy -p game --features "$dev_tools_features" --all-targets -- -D warnings
}

run_native() {
    export -f run_native_inner
    gt3_with_cache_lock debug bash -c 'set -euo pipefail; run_native_inner'
}

run_wasm() {
    gt3_with_cache_lock wasm32-unknown-unknown bash -c '
        set -euo pipefail
        echo "==> [game] wasm32 check"
        cargo check -p game --target wasm32-unknown-unknown
        echo "==> [game] wasm32 dev-tools check"
        cargo check -p game --features dev-tools --target wasm32-unknown-unknown
    '
}

run_coverage_inner() {
    if ! command -v cargo-llvm-cov >/dev/null 2>&1; then
        echo "error: cargo-llvm-cov is not installed." >&2
        echo "Install with: cargo install cargo-llvm-cov && rustup component add llvm-tools-preview" >&2
        exit 1
    fi

    local feature_args=()
    if [[ -z "${CI:-}" ]]; then
        feature_args=(--features dev-fast)
    fi

    # Clear stale workspace coverage artifacts so `sim` never inherits `game`
    # coverage binaries left behind by another worktree.
    cargo llvm-cov clean --workspace

    echo "==> [coverage] sim --lib"
    cargo llvm-cov -p sim --lib --json --summary-only \
        | python3 "$SCRIPT_DIR/quality-ratchet.py" check-coverage --crate sim

    echo "==> [coverage] game --lib${feature_args:+ (dev-fast)}"
    cargo llvm-cov -p game --lib ${feature_args[@]+"${feature_args[@]}"} --json --summary-only \
        | python3 "$SCRIPT_DIR/quality-ratchet.py" check-coverage --crate game
}

run_coverage() {
    export SCRIPT_DIR
    export -f run_coverage_inner
    gt3_with_cache_lock llvm-cov-target bash -c 'set -euo pipefail; run_coverage_inner'
}

run_full() {
    run_fast
    run_native
    run_wasm
    run_coverage
}

run_web() {
    gt3_with_cache_lock wasm-dev bash -c '
        set -euo pipefail
        echo "==> [web] trunk build"
        trunk build
    '
}

run_web_release() {
    gt3_with_cache_lock wasm-release bash -c '
        set -euo pipefail
        echo "==> [web-release] trunk build --release"
        trunk build --release --cargo-profile wasm-release --dist dist --public-url ./
    '
}

case "$mode" in
    quality)
        run_quality
        ;;
    docs)
        run_docs
        ;;
    fast)
        run_fast
        ;;
    native)
        run_native
        ;;
    wasm)
        run_wasm
        ;;
    coverage)
        run_coverage
        ;;
    full)
        run_full
        ;;
    web)
        run_web
        ;;
    web-release)
        run_web_release
        ;;
    all)
        run_full
        run_web
        ;;
    *)
        echo "Usage: $0 {quality|docs|fast|native|wasm|coverage|full|web|web-release|all}" >&2
        exit 1
        ;;
esac
