#!/usr/bin/env bash
# Shared environment for native/web builds and worktree Cargo target cache sharing.
# Source this file from scripts or an interactive shell: `source scripts/env.sh`

export PATH="/opt/homebrew/opt/rustup/bin:/opt/homebrew/bin:$PATH"

_gt3_repo_root="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")/.." && pwd)"

_gt3_scope_dirs() {
    local target_dir="$1"
    local scope="${2:-all}"
    case "$scope" in
        debug|dev-play|release|wasm32-unknown-unknown|wasm-dev|wasm-release|llvm-cov-target)
            printf '%s\n' "${target_dir}/${scope}"
            ;;
        wasm)
            printf '%s\n' \
                "${target_dir}/wasm32-unknown-unknown" \
                "${target_dir}/wasm-dev" \
                "${target_dir}/wasm-release"
            ;;
        all|*)
            local d
            for d in debug dev-play release wasm32-unknown-unknown wasm-dev wasm-release llvm-cov-target; do
                printf '%s\n' "${target_dir}/${d}"
            done
            ;;
    esac
}

# Invalidate workspace sim/game build artifacts for the requested cache scope when
# switching worktrees. Cargo 1.100 does not include the worktree source path in the
# unit hash for local crates, so sharing a target dir without invalidation can
# silently reuse another worktree's stale binary.
gt3_invalidate_stale_for_scope() {
    local scope="${1:-all}"
    if [[ -z "${CARGO_TARGET_DIR:-}" ]]; then
        return 0
    fi
    local dir marker
    while IFS= read -r dir; do
        [[ -d "$dir" ]] || continue
        marker="${dir}/.last-worktree"
        if [[ ! -f "$marker" ]] || [[ "$(cat "$marker" 2>/dev/null)" != "$_gt3_repo_root" ]]; then
            find "$dir" -maxdepth 4 -type d \( \
                \( \( -name 'sim' -o -name 'game' \) -path '*/build/*' \) -o \
                \( \( -name 'sim-*' -o -name 'game-*' \) \( -path '*/.fingerprint/*' -o -path '*/incremental/*' \) \) \
            \) -exec rm -rf {} + 2>/dev/null || true
            if [[ "$(basename "$dir")" == "llvm-cov-target" ]]; then
                find "$dir" -maxdepth 1 -type f \( \
                    -name '*.profraw' -o -name '*.profdata' -o -name '*-profraw-list' \
                \) -delete 2>/dev/null || true
            fi
            printf '%s\n' "$_gt3_repo_root" > "$marker" 2>/dev/null || true
        fi
    done < <(_gt3_scope_dirs "$CARGO_TARGET_DIR" "$scope")
}

# Run a command while holding an exclusive advisory lock on the shared Cargo target
# cache so concurrent worktrees cannot delete build artifacts out from under each
# other or silently execute another worktree's freshly compiled binary.
gt3_with_cache_lock() {
    local scope="$1"
    shift
    if [[ -z "${CARGO_TARGET_DIR:-}" ]] || ! command -v python3 >/dev/null 2>&1; then
        gt3_invalidate_stale_for_scope "$scope"
        "$@"
        return $?
    fi
    local lock_file="${CARGO_TARGET_DIR}/.worktree.lock"
    python3 - "$lock_file" "$scope" "$_gt3_repo_root" "$CARGO_TARGET_DIR" "$@" <<'PY'
import fcntl
import os
import shutil
import subprocess
import sys

lock_file, scope, repo_root, target_dir = sys.argv[1:5]
cmd = sys.argv[5:]

SCOPES = {
    "wasm": ["wasm32-unknown-unknown", "wasm-dev", "wasm-release"],
    "all": [
        "debug",
        "dev-play",
        "release",
        "wasm32-unknown-unknown",
        "wasm-dev",
        "wasm-release",
        "llvm-cov-target",
    ],
}
dirs = SCOPES.get(scope, [scope])

def invalidate_dir(base):
    if not os.path.isdir(base):
        return
    marker = os.path.join(base, ".last-worktree")
    prev = None
    try:
        with open(marker, "r", encoding="utf-8") as fh:
            prev = fh.read().strip()
    except OSError:
        pass
    if prev == repo_root:
        return
    for root, subdirs, _files in os.walk(base, topdown=True):
        depth = os.path.relpath(root, base).count(os.sep) if root != base else 0
        if depth >= 4:
            subdirs[:] = []
            continue
        base_name = os.path.basename(root)
        if base_name == "build":
            for name in ("sim", "game"):
                p = os.path.join(root, name)
                if os.path.isdir(p):
                    shutil.rmtree(p, ignore_errors=True)
                    if name in subdirs:
                        subdirs.remove(name)
        elif base_name in (".fingerprint", "incremental"):
            for name in list(subdirs):
                if name.startswith("sim-") or name.startswith("game-"):
                    shutil.rmtree(os.path.join(root, name), ignore_errors=True)
                    subdirs.remove(name)
    if os.path.basename(base) == "llvm-cov-target":
        for entry in os.listdir(base):
            if entry.endswith((".profraw", ".profdata", "-profraw-list")):
                try:
                    os.remove(os.path.join(base, entry))
                except OSError:
                    pass
    try:
        with open(marker, "w", encoding="utf-8") as fh:
            fh.write(repo_root + "\n")
    except OSError:
        pass

with open(lock_file, "a+", encoding="utf-8") as lock_fh:
    fcntl.flock(lock_fh.fileno(), fcntl.LOCK_EX)
    for d in dirs:
        invalidate_dir(os.path.join(target_dir, d))
    rc = subprocess.call(cmd)
sys.exit(rc)
PY
}

if [[ -z "${CI:-}" && -z "${CARGO_TARGET_DIR:-}" ]]; then
    if [[ "$(uname -s)" == "Darwin" ]]; then
        _gt3_cache_root="${HOME}/Library/Caches"
    else
        _gt3_cache_root="${XDG_CACHE_HOME:-${HOME}/.cache}"
    fi
    _gt3_target_dir="${_gt3_cache_root}/gt3-cup-racer/target"

    if mkdir -p "$_gt3_target_dir" 2>/dev/null && [[ -w "$_gt3_target_dir" ]]; then
        export CARGO_TARGET_DIR="$_gt3_target_dir"
        if [[ "${GT3_DEFER_INVALIDATION:-0}" != "1" ]]; then
            gt3_invalidate_stale_for_scope "${GT3_CACHE_SCOPE:-all}"
        fi
    else
        echo "Warning: shared Cargo target cache dir is not writable: $_gt3_target_dir (falling back to local target/)" >&2
    fi
    unset _gt3_cache_root _gt3_target_dir
fi
