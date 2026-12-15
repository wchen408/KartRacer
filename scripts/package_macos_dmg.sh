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
  --arch <arm64|x86_64|universal>
                          Target macOS architecture label (required). 'universal' expects a
                          lipo'd binary containing both arm64 and x86_64 slices.
  --version <ver>         CFBundleShortVersionString (default: 0.1.0)
  --build <id>            CFBundleVersion / short SHA (default: git short HEAD)
  --output <path>         Output .dmg path (default: dist/KartRider-macos-<arch>.dmg)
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

if [[ "$ARCH" != "arm64" && "$ARCH" != "x86_64" && "$ARCH" != "universal" ]]; then
  echo "Error: --arch must be 'arm64', 'x86_64' or 'universal' (got '$ARCH')." >&2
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
  OUTPUT="$ROOT_DIR/dist/KartRider-macos-${ARCH}.dmg"
fi

# Verify binary architecture matches requested --arch
ACTUAL_ARCHS="$(lipo -archs "$BINARY")"
if [[ "$ARCH" == "universal" ]]; then
  # Apple Silicon must get the native arm64 slice: under Rosetta 2 macOS clamps CVDisplayLink
  # to 60 Hz, which would cap ProMotion displays at half their refresh rate.
  if ! grep -qw arm64 <<<"$ACTUAL_ARCHS" || ! grep -qw x86_64 <<<"$ACTUAL_ARCHS"; then
    echo "Error: universal binary '$BINARY' has arch(s) '$ACTUAL_ARCHS', expected arm64 + x86_64." >&2
    exit 1
  fi
elif ! grep -qw "$ARCH" <<<"$ACTUAL_ARCHS"; then
  echo "Error: binary '$BINARY' has arch(s) '$ACTUAL_ARCHS', expected '$ARCH'." >&2
  exit 1
fi
echo "[1/5] Verified Mach-O binary ($ACTUAL_ARCHS): $BINARY"

STAGE_ROOT="$(mktemp -d "${TMPDIR:-/tmp}/kartrider-dmg-${ARCH}.XXXXXX")"
VERIFY_MNT=""
cleanup() {
  if [[ -n "$VERIFY_MNT" && -d "$VERIFY_MNT" ]]; then
    hdiutil detach "$VERIFY_MNT" -force >/dev/null 2>&1 || true
  fi
  rm -rf "$STAGE_ROOT"
}
trap cleanup EXIT

DMG_STAGE="$STAGE_ROOT/dmg"
APP_NAME="KartRider.app"
APP_DIR="$DMG_STAGE/$APP_NAME"
CONTENTS="$APP_DIR/Contents"
MACOS_DIR="$CONTENTS/MacOS"
RESOURCES="$CONTENTS/Resources"

mkdir -p "$MACOS_DIR" "$RESOURCES" "$(dirname "$OUTPUT")"

echo "[2/5] Assembling $APP_NAME bundle..."
# Install the native Mach-O binary directly as CFBundleExecutable (no bash wrapper script)
# so macOS Gatekeeper sees a proper signed Mach-O app bundle instead of a generic script bundle.
cp -f "$BINARY" "$MACOS_DIR/KartRider"
chmod 755 "$MACOS_DIR/KartRider"

# Copy self-contained game assets (702 packs in assets/packs + HD campaign artwork)
if [[ ! -f "$ROOT_DIR/assets/packs/aaa.pk" ]]; then
  echo "Error: missing '$ROOT_DIR/assets/packs/aaa.pk'." >&2
  exit 1
fi
cp -R "$ROOT_DIR/assets" "$RESOURCES/assets"
if [[ -d "$ROOT_DIR/web/assets/campaign_hd" ]]; then
  mkdir -p "$RESOURCES/assets"
  cp -R "$ROOT_DIR/web/assets/campaign_hd" "$RESOURCES/assets/campaign_hd"
fi

# Fail fast if any non-ASCII filename exists inside the bundle: HFS+ DMG creation decomposes
# UTF-8 to NFD, which invalidates APFS NFC `_CodeSignature/CodeResources` sealed hashes.
NON_ASCII="$(python3 - "$APP_DIR" <<'PYEOF'
import os, sys
bad = []
for r, ds, fs in os.walk(sys.argv[1]):
    for name in ds + fs:
        if any(ord(c) > 127 for c in name):
            bad.append(os.path.join(r, name))
print("\n".join(bad))
PYEOF
)"
if [[ -n "$NON_ASCII" ]]; then
  echo "Error: non-ASCII filenames inside app bundle break DMG codesign verification:" >&2
  echo "$NON_ASCII" >&2
  exit 1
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
  <string>KartRider</string>
  <key>CFBundleExecutable</key>
  <string>KartRider</string>
  <key>CFBundleIconFile</key>
  <string>AppIcon</string>
  <key>CFBundleIdentifier</key>
  <string>top.popkart.kartrider</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>KartRider</string>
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
  <key>GCSupportsGameMode</key>
  <true/>
</dict>
</plist>
EOF

echo "[3/5] Signing $APP_NAME (identity: $SIGN_IDENTITY)..."
xattr -cr "$APP_DIR" 2>/dev/null || true
SIGN_FLAGS=(--force --sign "$SIGN_IDENTITY")
if [[ "$SIGN_IDENTITY" != "-" ]]; then
  SIGN_FLAGS+=(--options runtime --timestamp)
fi
codesign "${SIGN_FLAGS[@]}" "$APP_DIR"
codesign --verify --deep --strict --verbose=2 "$APP_DIR"

echo "[4/5] Creating macOS disk image ($OUTPUT)..."
ln -s /Applications "$DMG_STAGE/Applications"

cat > "$DMG_STAGE/README-FIRST-LAUNCH.txt" <<EOF
KartRider (macOS ${ARCH})
Version ${VERSION} (${BUILD_ID})

INSTALL
1. Drag KartRider.app into the Applications folder.
2. Eject this disk image.

FIRST LAUNCH (macOS Gatekeeper)
Because this build is ad-hoc signed rather than notarized with a paid Apple
Developer ID, macOS may block the first launch from a downloaded DMG:
  - Option A: Run once in Terminal:
      xattr -cr /Applications/KartRider.app && open /Applications/KartRider.app
  - Option B: Double-click KartRider.app, then open
      System Settings -> Privacy & Security -> "Open Anyway".

ONLINE MULTIPLAYER (OPTIONAL CLI LAUNCH)
You can also launch with custom flags from Terminal, e.g.:
  /Applications/KartRider.app/Contents/MacOS/KartRider --help
EOF

rm -f "$OUTPUT"
hdiutil create \
  -volname "KartRider (${ARCH})" \
  -srcfolder "$DMG_STAGE" \
  -ov \
  -format UDZO \
  -imagekey zlib-level=1 \
  "$OUTPUT"

echo "[5/5] Verifying DMG integrity & mounted bundle code signature..."
hdiutil verify "$OUTPUT"
VERIFY_MNT="$STAGE_ROOT/verify_mnt"
mkdir -p "$VERIFY_MNT"
hdiutil attach "$OUTPUT" -nobrowse -readonly -mountpoint "$VERIFY_MNT" >/dev/null
codesign --verify --deep --strict --verbose=2 "$VERIFY_MNT/$APP_NAME"
hdiutil detach "$VERIFY_MNT" -force >/dev/null || true
ls -lh "$OUTPUT"
shasum -a 256 "$OUTPUT"
