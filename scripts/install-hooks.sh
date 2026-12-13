#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

chmod +x "$REPO_ROOT/.githooks/pre-commit" \
    "$REPO_ROOT/.githooks/pre-merge-commit" \
    "$REPO_ROOT/.githooks/pre-push"

git -C "$REPO_ROOT" config core.hooksPath .githooks
echo "Configured git core.hooksPath=.githooks"
