#!/usr/bin/env bash
# Shared environment for native/web builds and worktree cache sharing.
# Source this file from scripts or an interactive shell: `source scripts/env.sh`

export PATH="/opt/homebrew/opt/rustup/bin:/opt/homebrew/bin:$PATH"

if [[ -z "${CI:-}" ]]; then
    if git_common_dir="$(git rev-parse --git-common-dir 2>/dev/null)"; then
        GIT_COMMON_DIR="$(cd "$git_common_dir" && pwd)"
        export CARGO_TARGET_DIR="$GIT_COMMON_DIR/target-cache"
        export SCCACHE_DIR="$GIT_COMMON_DIR/sccache"
        export SCCACHE_CACHE_SIZE="${SCCACHE_CACHE_SIZE:-20G}"
        mkdir -p "$CARGO_TARGET_DIR" "$SCCACHE_DIR"
    fi
fi

# Enable sccache only when the compiler wrapper can actually invoke rustc in this environment.
if command -v sccache >/dev/null 2>&1; then
    if [[ -z "${NO_SCCACHE:-}" ]] && sccache rustc --version >/dev/null 2>&1; then
        export RUSTC_WRAPPER="$(command -v sccache)"
    fi
fi
