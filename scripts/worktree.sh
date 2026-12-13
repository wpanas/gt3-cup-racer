#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
source "$SCRIPT_DIR/env.sh"

usage() {
    cat <<'EOF'
Usage:
  ./scripts/worktree.sh new <name> [base]   Create feat/<name> branch and .worktrees/<name>
  ./scripts/worktree.sh list                List active worktrees
  ./scripts/worktree.sh remove <name>       Remove .worktrees/<name> worktree
EOF
}

cmd="${1:-}"
case "$cmd" in
    new)
        name="${2:-}"
        if [[ -z "$name" ]]; then
            usage
            exit 1
        fi
        base="${3:-HEAD}"
        common_git="$(git -C "$REPO_ROOT" rev-parse --git-common-dir)"
        main_root="$(cd "$common_git/.." && pwd)"
        wt_path="$main_root/.worktrees/$name"
        branch="feat/$name"
        mkdir -p "$main_root/.worktrees"
        if git -C "$main_root" show-ref --verify --quiet "refs/heads/$branch"; then
            git -C "$main_root" worktree add "$wt_path" "$branch"
        else
            git -C "$main_root" worktree add -b "$branch" "$wt_path" "$base"
        fi
        git -C "$main_root" config core.hooksPath .githooks
        echo "Worktree ready: $wt_path (branch $branch)"
        echo "Next:"
        echo "  cd $wt_path"
        echo "  ./scripts/check.sh fast"
        ;;
    list)
        git -C "$REPO_ROOT" worktree list
        ;;
    remove)
        name="${2:-}"
        if [[ -z "$name" ]]; then
            usage
            exit 1
        fi
        common_git="$(git -C "$REPO_ROOT" rev-parse --git-common-dir)"
        main_root="$(cd "$common_git/.." && pwd)"
        wt_path="$main_root/.worktrees/$name"
        git -C "$main_root" worktree remove "$wt_path"
        echo "Removed worktree: $wt_path"
        ;;
    *)
        usage
        exit 1
        ;;
esac
