#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
GT3_DEFER_INVALIDATION=1 source "$SCRIPT_DIR/env.sh"

cd "$REPO_ROOT"

mode=""
CHECK_QUIET="${CHECK_QUIET:-0}"
for arg in "$@"; do
    case "$arg" in
        --summary)
            CHECK_QUIET=1
            ;;
        *)
            if [[ -n "$mode" ]]; then
                echo "Usage: $0 [--summary] {quality|docs|fast|native|wasm|coverage|full|perf|web|web-release|all}" >&2
                exit 1
            fi
            mode="$arg"
            ;;
    esac
done
mode="${mode:-fast}"

CHECK_TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$CHECK_TMP_DIR"' EXIT
export CHECK_QUIET CHECK_TMP_DIR

_print_error_excerpt() {
    local log_file="$1"
    local start_line
    start_line="$(grep -n -E 'error:|error\[|FAILED|Diff in ' "$log_file" | head -n 1 | cut -d: -f1 || true)"
    if [[ -n "$start_line" ]]; then
        sed -n "${start_line},$((start_line + 39))p" "$log_file" >&2
    else
        tail -n 40 "$log_file" >&2
    fi
}

run_step() {
    local label="$1"
    local hint="$2"
    shift 2

    if [[ "${CHECK_QUIET:-0}" != "1" ]]; then
        echo "==> $label"
        local rc=0
        if "$@"; then
            return 0
        else
            rc=$?
        fi
        if [[ -n "$hint" ]]; then
            echo "$hint" >&2
        fi
        return "$rc"
    fi

    local log_file start_ts elapsed rc=0
    log_file="$(mktemp "$CHECK_TMP_DIR/step.XXXXXX")"
    start_ts="$SECONDS"
    if "$@" >"$log_file" 2>&1; then
        elapsed=$((SECONDS - start_ts))
        echo "[PASS] ${label} (${elapsed}s)"
        rm -f "$log_file"
        return 0
    else
        rc=$?
        elapsed=$((SECONDS - start_ts))
        echo "[FAIL] ${label} (${elapsed}s)"
        _print_error_excerpt "$log_file"
        if [[ -n "$hint" ]]; then
            echo "$hint" >&2
        fi
        rm -f "$log_file"
        return "$rc"
    fi
}

export -f _print_error_excerpt run_step

run_quality() {
    run_step "[quality] rustfmt check" \
        "Hint: run ./scripts/cargo.sh fmt --all" \
        cargo fmt --all -- --check
    run_step "[quality] file-size & expect ratchet" \
        "Hint: split files > 600 lines, remove #[expect], or add leading //! module doc comments" \
        python3 "$SCRIPT_DIR/quality-ratchet.py" check-files
}

run_docs() {
    run_step "[docs] doc drift check" \
        "Hint: fix broken paths/symbols in AGENTS.md or .agents/skills/**/SKILL.md" \
        python3 "$SCRIPT_DIR/quality-ratchet.py" check-docs
}

run_fast() {
    run_quality
    gt3_with_cache_lock debug bash -c '
        set -euo pipefail
        run_step "[sim] unit tests" \
            "Hint: inspect failing sim tests with ./scripts/cargo.sh test -p sim" \
            cargo test -p sim
        run_step "[sim] telemetry benchmark" \
            "Hint: if this physics change is intentional, run ./scripts/cargo.sh run -p sim --bin sim-bench -- --update-baseline and review bench-baseline.json" \
            cargo run -p sim --bin sim-bench -- --check-baseline
        run_step "[sim] clippy" \
            "Hint: fix clippy warnings in crates/sim; run ./scripts/cargo.sh clippy -p sim --all-targets -- -D warnings" \
            cargo clippy -p sim --all-targets -- -D warnings
    '
}

run_native_inner() {
    local feature_args=()
    if [[ -z "${CI:-}" ]]; then
        feature_args=(--features game/dev-fast)
    fi

    run_step "[workspace] unit tests (native${feature_args:+ dev-fast})" \
        "Hint: run ./scripts/cargo.sh test --workspace --features game/dev-fast" \
        cargo test --workspace ${feature_args[@]+"${feature_args[@]}"}
    run_step "[workspace] native${feature_args:+ dev-fast} clippy" \
        "Hint: fix clippy warnings; run ./scripts/cargo.sh clippy --workspace --features game/dev-fast --all-targets -- -D warnings" \
        cargo clippy --workspace ${feature_args[@]+"${feature_args[@]}"} --all-targets -- -D warnings

    local dev_tools_features="game/dev-tools"
    if [[ -z "${CI:-}" ]]; then
        dev_tools_features="game/dev-fast,game/dev-tools"
    fi
    run_step "[game] native dev-tools clippy" \
        "Hint: fix dev-tools clippy warnings; run ./scripts/cargo.sh clippy -p game --features game/dev-fast,game/dev-tools --all-targets -- -D warnings" \
        cargo clippy -p game --features "$dev_tools_features" --all-targets -- -D warnings
}

run_native() {
    export -f run_native_inner
    gt3_with_cache_lock debug bash -c 'set -euo pipefail; run_native_inner'
}

run_wasm() {
    gt3_with_cache_lock wasm32-unknown-unknown bash -c '
        set -euo pipefail
        export RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }-D warnings"
        run_step "[game] wasm32 check" \
            "Hint: fix wasm32 compiler warnings/errors; run ./scripts/check.sh wasm" \
            cargo check -p game --target wasm32-unknown-unknown
        run_step "[game] wasm32 dev-tools check" \
            "Hint: fix wasm32 compiler warnings/errors; run ./scripts/check.sh wasm" \
            cargo check -p game --features dev-tools --target wasm32-unknown-unknown
    '
}

run_coverage_inner() {
    if ! command -v cargo-llvm-cov >/dev/null 2>&1; then
        echo "error: cargo-llvm-cov is not installed." >&2
        echo "Install with: cargo install cargo-llvm-cov && rustup component add llvm-tools-preview" >&2
        exit 1
    fi

    local feature_args=""
    local feature_label=""
    if [[ -z "${CI:-}" ]]; then
        feature_args="--features dev-fast"
        feature_label=" (dev-fast)"
    fi

    # Clear stale workspace coverage artifacts so `sim` never inherits `game`
    # coverage binaries left behind by another worktree.
    if [[ "${CHECK_QUIET:-0}" == "1" ]]; then
        cargo llvm-cov clean --workspace >/dev/null 2>&1
    else
        cargo llvm-cov clean --workspace
    fi

    run_step "[coverage] sim --lib" \
        "Hint: inspect uncovered lines with ./scripts/cargo.sh llvm-cov -p sim --lib --show-missing-lines" \
        bash -c 'set -euo pipefail; cargo llvm-cov -p sim --lib --json --summary-only | python3 "$SCRIPT_DIR/quality-ratchet.py" check-coverage --crate sim'

    run_step "[coverage] game --lib${feature_label}" \
        "Hint: inspect uncovered lines with ./scripts/cargo.sh llvm-cov -p game --lib --show-missing-lines" \
        bash -c "set -euo pipefail; cargo llvm-cov -p game --lib ${feature_args} --json --summary-only | python3 \"\$SCRIPT_DIR/quality-ratchet.py\" check-coverage --crate game"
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
        run_step "[web] trunk build" \
            "Hint: fix trunk web build errors; run ./scripts/check.sh web" \
            trunk build
    '
}

run_web_release() {
    gt3_with_cache_lock wasm-release bash -c '
        set -euo pipefail
        run_step "[web-release] trunk build --release" \
            "Hint: fix trunk release build errors; run ./scripts/check.sh web-release" \
            trunk build --release --cargo-profile wasm-release --dist dist --public-url ./
    '
}

run_perf() {
    run_step "[perf] scene budget & WASM size ratchet" \
        "Hint: if intentional, run ./scripts/perf-bench.sh budget --update-baseline --with-wasm" \
        "$SCRIPT_DIR/perf-bench.sh" budget --check-baseline --with-wasm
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
    perf)
        run_perf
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
        echo "Usage: $0 [--summary] {quality|docs|fast|native|wasm|coverage|full|perf|web|web-release|all}" >&2
        exit 1
        ;;
esac
