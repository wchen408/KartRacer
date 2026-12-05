#!/usr/bin/env bash
export PATH="$HOME/.nvm/versions/node/v24.22.3/bin:$HOME/.cargo/bin:$PATH"
export JAVA_HOME="/Users/t/Library/Java/JavaVirtualMachines/jdk-25.0.5.1+2/Contents/Home"
export GHIDRA_INSTALL_DIR="$HOME/.local/tools/ghidra_12.2_PUBLIC"
export REA_GHIDRA_STARTUP_TIMEOUT_MS="${REA_GHIDRA_STARTUP_TIMEOUT_MS:-600000}"
export REA_GHIDRA_CHECKPOINT_DIR="/Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache"
mkdir -p "$REA_GHIDRA_CHECKPOINT_DIR"
