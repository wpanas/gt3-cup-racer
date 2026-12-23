#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

export GT3_DEFER_INVALIDATION=1
# shellcheck source=scripts/env.sh
source "$REPO_ROOT/scripts/env.sh"

FAIL_COUNT=0
WARN_COUNT=0

ok() {
    printf '[OK]   %s\n' "$1"
}

warn() {
    printf '[WARN] %s\n' "$1"
    if [[ -n "${2:-}" ]]; then
        printf '       Fix: %s\n' "$2"
    fi
    WARN_COUNT=$((WARN_COUNT + 1))
}

fail() {
    printf '[FAIL] %s\n' "$1"
    if [[ -n "${2:-}" ]]; then
        printf '       Fix: %s\n' "$2"
    fi
    FAIL_COUNT=$((FAIL_COUNT + 1))
}

printf 'GT3 Cup Racer environment doctor\n'
printf 'Repo: %s\n\n' "$REPO_ROOT"

# 1. rustc / cargo
if command -v rustc >/dev/null 2>&1 && command -v cargo >/dev/null 2>&1; then
    ok "rustc ($(rustc --version)) and cargo ($(cargo --version))"
else
    fail "rustc and/or cargo not found on PATH" "Install Rust via https://rustup.rs"
fi

# 2. cargo-llvm-cov
if command -v cargo >/dev/null 2>&1 && cargo llvm-cov --version >/dev/null 2>&1; then
    ok "cargo-llvm-cov ($(cargo llvm-cov --version))"
else
    fail "cargo-llvm-cov not installed (required for coverage ratchet)" "cargo install cargo-llvm-cov"
fi

# 3. llvm-tools-preview
if command -v rustup >/dev/null 2>&1; then
    if rustup component list --installed 2>/dev/null | grep -q '^llvm-tools'; then
        ok "rustup component llvm-tools-preview installed"
    else
        fail "rustup component llvm-tools-preview missing" "rustup component add llvm-tools-preview"
    fi

    # 4. wasm32-unknown-unknown target
    if rustup target list --installed 2>/dev/null | grep -q '^wasm32-unknown-unknown$'; then
        ok "rustup target wasm32-unknown-unknown installed"
    else
        fail "rustup target wasm32-unknown-unknown missing" "rustup target add wasm32-unknown-unknown"
    fi
else
    fail "rustup not found on PATH" "Install Rust via https://rustup.rs"
fi

# 5. trunk
if command -v trunk >/dev/null 2>&1; then
    ok "trunk ($(trunk --version))"
else
    warn "trunk not installed (needed for ./scripts/check.sh web and ./scripts/run-web.sh)" "cargo install trunk"
fi

# 6. ffmpeg
if command -v ffmpeg >/dev/null 2>&1; then
    ok "ffmpeg ($(ffmpeg -version 2>/dev/null | head -n 1))"
else
    if [[ "$(uname -s)" == "Darwin" ]]; then
        warn "ffmpeg not installed (needed for ./scripts/record-proof.sh)" "brew install ffmpeg"
    else
        warn "ffmpeg not installed (needed for ./scripts/record-proof.sh)" "Install ffmpeg via your system package manager (e.g. sudo apt install ffmpeg)"
    fi
fi

# 7. Git hooks
if git_hooks_path="$(git -C "$REPO_ROOT" config --get core.hooksPath 2>/dev/null)"; then
    if [[ "$git_hooks_path" == ".githooks" ]]; then
        ok "git core.hooksPath=.githooks"
    else
        warn "git core.hooksPath is '$git_hooks_path' (expected '.githooks')" "./scripts/install-hooks.sh"
    fi
else
    if git -C "$REPO_ROOT" rev-parse --git-dir >/dev/null 2>&1; then
        warn "git core.hooksPath is not configured" "./scripts/install-hooks.sh"
    else
        warn "git cannot access repository metadata in this environment (worktree sandbox, see docs/AGENT_ROADMAP.md R3)" "Run git commands or ./scripts/install-hooks.sh outside the sandbox (BypassSandbox: true)"
    fi
fi

# 8. Shared Cargo cache ($CARGO_TARGET_DIR)
if [[ -n "${CARGO_TARGET_DIR:-}" ]]; then
    if [[ -d "$CARGO_TARGET_DIR" && -w "$CARGO_TARGET_DIR" ]]; then
        ok "Shared Cargo cache writable: $CARGO_TARGET_DIR"
    else
        fail "Shared Cargo cache is not writable: $CARGO_TARGET_DIR" "mkdir -p \"$CARGO_TARGET_DIR\" && chmod u+rwx \"$CARGO_TARGET_DIR\""
    fi
elif [[ -n "${CI:-}" ]]; then
    ok "CI detected (shared Cargo cache disabled by design)"
else
    if [[ "$(uname -s)" == "Darwin" ]]; then
        _expected_cache="${HOME}/Library/Caches/gt3-cup-racer/target"
    else
        _expected_cache="${XDG_CACHE_HOME:-${HOME}/.cache}/gt3-cup-racer/target"
    fi
    fail "CARGO_TARGET_DIR not set (shared Cargo cache directory unavailable)" "mkdir -p \"$_expected_cache\""
fi

# 9. Metal GPU availability on macOS
if [[ "$(uname -s)" == "Darwin" ]]; then
    if system_profiler SPDisplaysDataType 2>/dev/null | grep -qi metal; then
        ok "macOS Metal GPU available"
    else
        warn "Metal GPU unavailable in this environment (expected inside terminal sandbox)" "Run headless proof/snapshot scripts (./scripts/record-proof.sh, ./scripts/car-snapshot.sh) with BypassSandbox: true"
    fi
fi

printf '\nSummary: %d failed, %d warning(s)\n' "$FAIL_COUNT" "$WARN_COUNT"
if [[ "$FAIL_COUNT" -gt 0 ]]; then
    exit 1
fi
exit 0
