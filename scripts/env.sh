#!/usr/bin/env bash
# Shared environment for native/web builds and worktree Cargo target cache sharing.
# Source this file from scripts or an interactive shell: `source scripts/env.sh`

export PATH="/opt/homebrew/opt/rustup/bin:/opt/homebrew/bin:$PATH"

if [[ -z "${CI:-}" && -z "${CARGO_TARGET_DIR:-}" ]]; then
    if [[ "$(uname -s)" == "Darwin" ]]; then
        _gt3_cache_root="${HOME}/Library/Caches"
    else
        _gt3_cache_root="${XDG_CACHE_HOME:-${HOME}/.cache}"
    fi
    _gt3_target_dir="${_gt3_cache_root}/gt3-cup-racer/target"

    if mkdir -p "$_gt3_target_dir" 2>/dev/null && [[ -w "$_gt3_target_dir" ]]; then
        export CARGO_TARGET_DIR="$_gt3_target_dir"
    else
        echo "Warning: shared Cargo target cache dir is not writable: $_gt3_target_dir (falling back to local target/)" >&2
    fi
    unset _gt3_cache_root _gt3_target_dir
fi
