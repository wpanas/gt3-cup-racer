#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

cd "$REPO_ROOT"

if command -v blender >/dev/null 2>&1; then
    BLENDER_BIN="$(command -v blender)"
elif [[ -x "/Applications/Blender.app/Contents/MacOS/Blender" ]]; then
    BLENDER_BIN="/Applications/Blender.app/Contents/MacOS/Blender"
else
    echo "Error: Blender executable not found on PATH or at /Applications/Blender.app/Contents/MacOS/Blender" >&2
    exit 1
fi

mkdir -p assets/models

exec "$BLENDER_BIN" --background --python-exit-code 1 --python "$REPO_ROOT/tools/blender/process_meshy_elena.py" -- "$@"
