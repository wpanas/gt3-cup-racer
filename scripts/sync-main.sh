#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

cd "$REPO_ROOT"

if [[ -n "$(git status --porcelain)" ]]; then
    echo "sync-main: working tree is dirty; commit or stash changes before syncing." >&2
    exit 1
fi

echo "==> Fetching origin/main"
git fetch origin main

# Keep local `main` aligned with `origin/main` when safe to fast-forward.
main_wt="$(git worktree list --porcelain | awk '
    /^worktree / { wt = substr($0, 10) }
    /^branch refs\/heads\/main$/ { print wt; exit }
')"

if [[ -n "$main_wt" ]]; then
    if [[ -z "$(git -C "$main_wt" status --porcelain)" ]]; then
        git -C "$main_wt" merge --ff-only origin/main
    else
        echo "sync-main: skipped updating main worktree ($main_wt) because it has uncommitted changes." >&2
    fi
elif git show-ref --verify --quiet refs/heads/main; then
    if git merge-base --is-ancestor refs/heads/main origin/main; then
        git update-ref refs/heads/main origin/main
    else
        echo "sync-main: local main has diverged from origin/main; skipped updating local main." >&2
    fi
fi

# Sync current HEAD with origin/main.
if [[ "$(git rev-parse HEAD)" == "$(git rev-parse origin/main)" ]]; then
    echo "Already up to date with origin/main ($(git rev-parse --short HEAD))."
elif git merge-base --is-ancestor HEAD origin/main; then
    echo "==> Fast-forwarding current branch to origin/main"
    git merge --ff-only origin/main
elif git merge-base --is-ancestor origin/main HEAD; then
    echo "Current branch already contains origin/main ($(git rev-parse --short origin/main))."
else
    echo "==> Rebasing current branch onto origin/main"
    git rebase origin/main
fi
