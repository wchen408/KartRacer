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
cargo build --profile wasm-release --target wasm32-unknown-unknown -p kr-web

STAGE_DIR="target/web-stage"
echo "[2/3] Generating staged JS/WASM bindings into ${STAGE_DIR}..."
rm -rf "$STAGE_DIR" web/pkg
mkdir -p "$STAGE_DIR"
wasm-bindgen \
  --target web \
  --no-typescript \
  --out-dir "$STAGE_DIR" \
  target/wasm32-unknown-unknown/wasm-release/kr_web.wasm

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
python3 scripts/obfuscate_web.py \
  --stage-dir "$STAGE_DIR" \
  --web-dir "$ROOT_DIR/web" \
  --salt "$BUILD_SALT"

ls -lh web/.vault/engine.z web/dist/app.min.js web/dist/aw.min.js
echo "Done. Launch server with: ./target/release/kartrider --web"
