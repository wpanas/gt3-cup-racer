#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
source "$SCRIPT_DIR/env.sh"

cd "$REPO_ROOT"

echo "Building release binary (static, no dev-fast)..."
cargo build --release -p game --bin game

TARGET_DIR="${CARGO_TARGET_DIR:-$REPO_ROOT/target}"
BIN_PATH="$TARGET_DIR/release/game"
DIST_DIR="$REPO_ROOT/dist"
mkdir -p "$DIST_DIR"

OS_NAME="$(uname -s)"
ARCH_NAME="$(uname -m)"

if [[ "$OS_NAME" == "Darwin" ]]; then
    APP_NAME="GT3 Cup Racer.app"
    APP_DIR="$DIST_DIR/$APP_NAME"
    ZIP_NAME="GT3-Cup-Racer-macOS-${ARCH_NAME}.zip"
    ZIP_PATH="$DIST_DIR/$ZIP_NAME"

    rm -rf "$APP_DIR" "$ZIP_PATH"
    mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources"

    cp "$BIN_PATH" "$APP_DIR/Contents/MacOS/game"
    chmod +x "$APP_DIR/Contents/MacOS/game"

    cat > "$APP_DIR/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>en</string>
    <key>CFBundleDisplayName</key>
    <string>GT3 Cup Racer</string>
    <key>CFBundleExecutable</key>
    <string>game</string>
    <key>CFBundleIdentifier</key>
    <string>com.gt3cupracer.game</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>GT3 Cup Racer</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>0.1.0</string>
    <key>CFBundleVersion</key>
    <string>0.1.0</string>
    <key>LSMinimumSystemVersion</key>
    <string>11.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
PLIST

    if command -v codesign >/dev/null 2>&1; then
        codesign --force --deep --sign - "$APP_DIR"
    fi

    ditto -c -k --sequesterRsrc --keepParent "$APP_DIR" "$ZIP_PATH"

    echo ""
    echo "Built macOS app bundle: $APP_DIR"
    echo "Shareable zip archive:  $ZIP_PATH"
else
    OUT_BIN="$DIST_DIR/gt3-cup-racer"
    cp "$BIN_PATH" "$OUT_BIN"
    chmod +x "$OUT_BIN"
    echo ""
    echo "Built native binary: $OUT_BIN"
fi
