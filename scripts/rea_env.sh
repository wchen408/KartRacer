#!/usr/bin/env bash
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export PATH="$HOME/.nvm/versions/node/v24.22.3/bin:$HOME/.cargo/bin:$PATH"
export JAVA_HOME="${JAVA_HOME:-$HOME/Library/Java/JavaVirtualMachines/jdk-25.0.5.1+2/Contents/Home}"
export GHIDRA_INSTALL_DIR="${GHIDRA_INSTALL_DIR:-$HOME/.local/tools/ghidra_12.2_PUBLIC}"
export REA_GHIDRA_STARTUP_TIMEOUT_MS="${REA_GHIDRA_STARTUP_TIMEOUT_MS:-600000}"
export REA_GHIDRA_CHECKPOINT_DIR="${REA_GHIDRA_CHECKPOINT_DIR:-$ROOT_DIR/re_evidence/ghidra_cache}"
mkdir -p "$REA_GHIDRA_CHECKPOINT_DIR"
