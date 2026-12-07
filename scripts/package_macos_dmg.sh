#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

BINARY=""
ARCH=""
VERSION="0.1.0"
BUILD_ID=""
OUTPUT=""
SIGN_IDENTITY="${APPLE_SIGN_IDENTITY:--}"

usage() {
  cat <<'EOF'
Usage: scripts/package_macos_dmg.sh --binary <path> --arch <arm64|x86_64> [options]

Options:
  --binary <path>         Path to compiled macOS kartrider binary (required)
  --arch <arm64|x86_64>   Target macOS architecture label (required)
  --version <ver>         CFBundleShortVersionString (default: 0.1.0)
  --build <id>            CFBundleVersion / short SHA (default: git short HEAD)
  --output <path>         Output .dmg path (default: dist/KartRider-RS-macos-<arch>.dmg)
  --sign-identity <id>    codesign identity (default: "-" for ad-hoc signing)
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --binary) BINARY="$2"; shift 2 ;;
    --arch) ARCH="$2"; shift 2 ;;
    --version) VERSION="$2"; shift 2 ;;
    --build) BUILD_ID="$2"; shift 2 ;;
    --output) OUTPUT="$2"; shift 2 ;;
    --sign-identity) SIGN_IDENTITY="$2"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) echo "Unknown option: $1" >&2; usage; exit 2 ;;
  esac
done

if [[ -z "$BINARY" || -z "$ARCH" ]]; then
  echo "Error: --binary and --arch are required." >&2
  usage
  exit 2
fi

if [[ "$ARCH" != "arm64" && "$ARCH" != "x86_64" ]]; then
  echo "Error: --arch must be 'arm64' or 'x86_64' (got '$ARCH')." >&2
  exit 2
fi

if [[ ! -f "$BINARY" ]]; then
  echo "Error: binary not found at '$BINARY'." >&2
  exit 1
fi

if [[ -z "$BUILD_ID" ]]; then
  BUILD_ID="$(git -C "$ROOT_DIR" rev-parse --short HEAD 2>/dev/null || date -u +%Y%m%d)"
fi

if [[ -z "$OUTPUT" ]]; then
  OUTPUT="$ROOT_DIR/dist/KartRider-RS-macos-${ARCH}.dmg"
fi

# Verify binary architecture matches requested --arch
ACTUAL_ARCHS="$(lipo -archs "$BINARY")"
if ! grep -qw "$ARCH" <<<"$ACTUAL_ARCHS"; then
  echo "Error: binary '$BINARY' has arch(s) '$ACTUAL_ARCHS', expected '$ARCH'." >&2
  exit 1
fi
echo "[1/5] Verified Mach-O binary ($ACTUAL_ARCHS): $BINARY"

STAGE_ROOT="$(mktemp -d "${TMPDIR:-/tmp}/kartrider-dmg-${ARCH}.XXXXXX")"
cleanup() {
  rm -rf "$STAGE_ROOT"
}
trap cleanup EXIT

DMG_STAGE="$STAGE_ROOT/dmg"
APP_NAME="KartRider-RS.app"
APP_DIR="$DMG_STAGE/$APP_NAME"
CONTENTS="$APP_DIR/Contents"
MACOS_DIR="$CONTENTS/MacOS"
RESOURCES="$CONTENTS/Resources"

mkdir -p "$MACOS_DIR" "$RESOURCES" "$(dirname "$OUTPUT")"

echo "[2/5] Assembling $APP_NAME bundle..."
cp -f "$BINARY" "$MACOS_DIR/kartrider-bin"
chmod 755 "$MACOS_DIR/kartrider-bin"

# Launcher script ensures Finder-launched app gets KR_DATA_DIR + writable CWD
cat > "$MACOS_DIR/KartRider-RS" <<'EOF'
#!/bin/bash
set -euo pipefail

CONTENTS_DIR="$(cd "$(dirname "$0")/.." && pwd)"
RESOURCES_DIR="$CONTENTS_DIR/Resources"
APP_SUPPORT="$HOME/Library/Application Support/KartRider-RS"

mkdir -p "$APP_SUPPORT"
export KR_DATA_DIR="$RESOURCES_DIR/data"
cd "$APP_SUPPORT"

# Strip legacy macOS LaunchServices -psn_* argument if present
ARGS=()
for arg in "$@"; do
  case "$arg" in
    -psn_*) ;;
    *) ARGS+=("$arg") ;;
  esac
done

exec "$CONTENTS_DIR/MacOS/kartrider-bin" "${ARGS[@]+"${ARGS[@]}"}"
EOF
chmod 755 "$MACOS_DIR/KartRider-RS"

# Copy self-contained game packs (data + data_p3587) and optional HD assets
if [[ ! -f "$ROOT_DIR/data/aaa.pk" ]]; then
  echo "Error: missing '$ROOT_DIR/data/aaa.pk'." >&2
  exit 1
fi
cp -R "$ROOT_DIR/data" "$RESOURCES/data"
if [[ -d "$ROOT_DIR/data_p3587" ]]; then
  cp -R "$ROOT_DIR/data_p3587" "$RESOURCES/data_p3587"
fi
if [[ -d "$ROOT_DIR/assets" ]]; then
  cp -R "$ROOT_DIR/assets" "$RESOURCES/assets"
fi

# Generate native Retina AppIcon.icns from web/assets/favicon-512.png
ICON_SRC="$ROOT_DIR/web/assets/favicon-512.png"
if [[ -f "$ICON_SRC" ]] && command -v sips >/dev/null 2>&1 && command -v iconutil >/dev/null 2>&1; then
  ICONSET="$STAGE_ROOT/AppIcon.iconset"
  mkdir -p "$ICONSET"
  for sz in 16 32 128 256; do
    sips -z "$sz" "$sz" "$ICON_SRC" --out "$ICONSET/icon_${sz}x${sz}.png" >/dev/null
    dbl=$((sz * 2))
    sips -z "$dbl" "$dbl" "$ICON_SRC" --out "$ICONSET/icon_${sz}x${sz}@2x.png" >/dev/null
  done
  sips -z 512 512 "$ICON_SRC" --out "$ICONSET/icon_512x512.png" >/dev/null
  cp "$ICON_SRC" "$ICONSET/icon_512x512@2x.png"
  iconutil -c icns "$ICONSET" -o "$RESOURCES/AppIcon.icns"
fi

cat > "$CONTENTS/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>en</string>
  <key>CFBundleDisplayName</key>
  <string>KartRider-RS</string>
  <key>CFBundleExecutable</key>
  <string>KartRider-RS</string>
  <key>CFBundleIconFile</key>
  <string>AppIcon</string>
  <key>CFBundleIdentifier</key>
  <string>top.popkart.kartrider-rs</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>KartRider-RS</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>${VERSION}</string>
  <key>CFBundleVersion</key>
  <string>${BUILD_ID}</string>
  <key>LSApplicationCategoryType</key>
  <string>public.app-category.racing-games</string>
  <key>LSMinimumSystemVersion</key>
  <string>13.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
  <key>NSSupportsAutomaticGraphicsSwitching</key>
  <false/>
</dict>
</plist>
EOF

echo "[3/5] Signing $APP_NAME (identity: $SIGN_IDENTITY)..."
SIGN_FLAGS=(--force --sign "$SIGN_IDENTITY")
if [[ "$SIGN_IDENTITY" != "-" ]]; then
  SIGN_FLAGS+=(--options runtime --timestamp)
fi
codesign "${SIGN_FLAGS[@]}" "$MACOS_DIR/kartrider-bin"
codesign "${SIGN_FLAGS[@]}" --deep "$APP_DIR"
codesign --verify --deep --strict "$APP_DIR"

echo "[4/5] Creating macOS disk image ($OUTPUT)..."
ln -s /Applications "$DMG_STAGE/Applications"

cat > "$DMG_STAGE/README-FIRST-LAUNCH.txt" <<EOF
KartRider-RS (Native Metal · macOS ${ARCH})
Version ${VERSION} (${BUILD_ID})

INSTALL
1. Drag KartRider-RS.app into the Applications folder.
2. Eject this disk image.

FIRST LAUNCH (macOS Gatekeeper)
Because this build is ad-hoc signed rather than notarized with a paid Apple
Developer ID, macOS may show an "unidentified developer" prompt on first launch:
  - Option A: Right-click (or Control-click) KartRider-RS.app in Applications -> Open -> Open.
  - Option B: Run once in Terminal:
      xattr -cr /Applications/KartRider-RS.app

ONLINE MULTIPLAYER (OPTIONAL CLI LAUNCH)
You can also launch with custom flags from Terminal, e.g.:
  /Applications/KartRider-RS.app/Contents/MacOS/KartRider-RS --help
EOF

rm -f "$OUTPUT"
hdiutil create \
  -volname "KartRider-RS (${ARCH})" \
  -srcfolder "$DMG_STAGE" \
  -ov \
  -format UDZO \
  -imagekey zlib-level=1 \
  "$OUTPUT"

echo "[5/5] Verifying DMG integrity..."
hdiutil verify "$OUTPUT"
ls -lh "$OUTPUT"
shasum -a 256 "$OUTPUT"
