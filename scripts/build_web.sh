#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

BUILD_SALT="${KR_BUILD_SALT:-kr-$(date +%Y%m%d%H%M%S)}"
export KR_BUILD_SALT="$BUILD_SALT"

echo "[1/3] Building kr-web for wasm32-unknown-unknown (wasm-release + fat LTO + strip=symbols + path remap + encrypted WGSL)..."
export RUSTFLAGS="${RUSTFLAGS:-} \
  -C target-feature=+simd128,+bulk-memory,+nontrapping-fptoint,+sign-ext,+mutable-globals \
  --remap-path-prefix=${ROOT_DIR}=x \
  --remap-path-prefix=crates/=m/ \
  --remap-path-prefix=${HOME}/.cargo=c \
  --remap-path-prefix=${HOME}/.rustup=r"
if [[ -n "${KR_DEV_DEBUG_HOOKS:-}" ]]; then
  echo "[WARN] KR_DEV_DEBUG_HOOKS=1 set — building LOCAL-ONLY debug-hook WASM (DO NOT SHIP TO PROD!)"
  cargo build --profile wasm-release --target wasm32-unknown-unknown -p kr-web --features dev_debug_hooks
else
  cargo build --profile wasm-release --target wasm32-unknown-unknown -p kr-web
fi

STAGE_DIR="target/web-stage"
echo "[2/3] Generating staged JS/WASM bindings into ${STAGE_DIR}..."
rm -rf "$STAGE_DIR" web/pkg
mkdir -p "$STAGE_DIR"
wasm-bindgen \
  --target web \
  --no-typescript \
  --out-dir "$STAGE_DIR" \
  target/wasm32-unknown-unknown/wasm-release/kr_web.wasm

if [[ -z "${KR_DEV_DEBUG_HOOKS:-}" ]]; then
  if grep -q "kr_web_debug_" "$STAGE_DIR/kr_web.js"; then
    echo "[ERROR] Production build leaked kr_web_debug_* symbol into kr_web.js! Aborting." >&2
    exit 1
  fi
fi

if command -v wasm-opt >/dev/null 2>&1; then
  echo "[2b/3] Running wasm-opt -O3 --merge-functions --reorder-functions..."
  wasm-opt -O3 \
    --merge-functions \
    --reorder-functions \
    --strip-debug \
    --strip-producers \
    --strip-dwarf \
    --enable-simd \
    --enable-bulk-memory \
    --enable-nontrapping-float-to-int \
    --enable-sign-ext \
    --enable-mutable-globals \
    "$STAGE_DIR/kr_web_bg.wasm" \
    -o "$STAGE_DIR/kr_web_bg.wasm"
fi

echo "[3/3] Stripping custom sections, mangling WASM/JS symbols, compressing vault & bundling minified JS..."
WEB_OUT_DIR="${KR_WEB_OUT_DIR:-$ROOT_DIR/web}"
if [[ -n "${KR_DEV_DEBUG_HOOKS:-}" ]]; then
  python3 scripts/obfuscate_web.py \
    --stage-dir "$STAGE_DIR" \
    --web-dir "$WEB_OUT_DIR" \
    --salt "$BUILD_SALT" \
    --dev-debug-hooks
else
  python3 scripts/obfuscate_web.py \
    --stage-dir "$STAGE_DIR" \
    --web-dir "$WEB_OUT_DIR" \
    --salt "$BUILD_SALT"
fi

ls -lh "$WEB_OUT_DIR/.vault/engine.z" "$WEB_OUT_DIR/dist/app.min.js" "$WEB_OUT_DIR/dist/aw.min.js"
echo "Done. Launch server with: ./target/release/kartrider --web"
