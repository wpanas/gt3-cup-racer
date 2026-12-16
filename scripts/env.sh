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
        # Cargo's workspace crate fingerprints encode the source path of the worktree that
        # built them; switching worktrees can otherwise reuse a stale `sim`/`game` artifact.
        _gt3_repo_root="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")/.." && pwd)"
        _gt3_last_marker="${_gt3_target_dir}/.last-worktree"
        if [[ ! -f "$_gt3_last_marker" ]] || [[ "$(cat "$_gt3_last_marker" 2>/dev/null)" != "$_gt3_repo_root" ]]; then
            find "$_gt3_target_dir" -maxdepth 4 -type d \( \
                \( \( -name 'sim' -o -name 'game' \) -path '*/build/*' \) -o \
                \( \( -name 'sim-*' -o -name 'game-*' \) -path '*/.fingerprint/*' \) \
            \) -exec rm -rf {} + 2>/dev/null || true
            printf '%s\n' "$_gt3_repo_root" > "$_gt3_last_marker" 2>/dev/null || true
        fi
        unset _gt3_repo_root _gt3_last_marker
    else
        echo "Warning: shared Cargo target cache dir is not writable: $_gt3_target_dir (falling back to local target/)" >&2
    fi
    unset _gt3_cache_root _gt3_target_dir
fi
