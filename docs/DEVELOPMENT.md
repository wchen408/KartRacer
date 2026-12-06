# Development Guide

Practical workflows for building, testing, modifying assets or physics, and operating the production server for `kartrider-rs`.

---

## 1. Environment Setup

### Toolchain Requirements

1. **Rust toolchain** (Edition 2024):
   ```bash
   rustup update stable
   rustup target add wasm32-unknown-unknown
   ```
2. **WebAssembly tooling** (for browser builds):
   ```bash
   cargo install wasm-bindgen-cli
   # Optional: extra optimization pass in scripts/build_web.sh
   brew install binaryen
   ```
3. **Python 3** (3.10+): used by `scripts/obfuscate_web.py` and `scripts/serve_web.py`.
4. **SQLite 3 CLI** (`sqlite3`): used for database inspection and safe WAL checkpoints.

### Verifying a Fresh Checkout

Because `data/` and `data_p3587/` are committed directly in this repository, a fresh clone is immediately playable and testable with zero extra asset downloads:

```bash
git clone <repo-url> kartrider-rs
cd kartrider-rs
cargo check --workspace --tests --bins
cargo check -p kr-web --target wasm32-unknown-unknown
```

---

## 2. Running the Test Suite

> **Important (Debug Stack Size):** Debug builds of `kr-render`, `kr-game`, and `kr-ui` allocate large scene/race state frames on the stack during tests. Always set `RUST_MIN_STACK=16777216` when running debug-mode tests.

### Full Workspace Unit & Integration Suite

```bash
export RUST_MIN_STACK=16777216

cargo test -p kr-rho --lib
cargo test -p kr-proto --lib
cargo test -p kr-audio --lib
cargo test -p kr-net --lib
cargo test -p kr-store --lib
cargo test -p kr-physics --lib
cargo test -p kr-render --lib
cargo test -p kr-game --lib
cargo test -p kr-ui --lib
```

### Targeted Verification Suites

- **Physics & Advanced Drift Audit**:
  ```bash
  RUST_MIN_STACK=16777216 cargo test -p kr-physics --lib -- --nocapture
  ```
- **Track Animations (Waterfalls, Jump Pads, Rotating Signs)**:
  ```bash
  RUST_MIN_STACK=16777216 cargo test -p kr-render --lib track_anim
  ```
- **Web Server, Campaign APIs & Channel License Gating**:
  ```bash
  RUST_MIN_STACK=16777216 cargo test -p kr-ui --lib web_server
  ```
- **Visual Regression Outputs**:
  Headless GPU tests write verification PNGs to `target/test_outputs/` by default. Override via `KR_TEST_OUT_DIR=/path/to/dir`.

---

## 3. Building for Production

### Native Server & Desktop Binary

```bash
cargo build --release --bin kartrider
```

Output: `target/release/kartrider` (serves both native Metal mode and `--web` production server mode).

### Hardened WebAssembly Client

```bash
./scripts/build_web.sh
```

What this script does:
1. Builds `kr-web` with `--profile wasm-release` (`lto = "fat"`, `panic = "abort"`, `strip = "debuginfo"`), SIMD128 enabled, and `--remap-path-prefix` stripping all local filesystem paths.
2. Runs `wasm-bindgen --target web --no-typescript` into `target/web-stage/` (plus `wasm-opt -O3` if installed).
3. Runs `scripts/obfuscate_web.py` to strip custom sections, mangle exported symbols with `KR_BUILD_SALT`, minify `web/app.js` / `web/campaign.js` / `web/audio-worklet.js` into `web/dist/`, and write the encrypted-ready compressed bundle `web/.vault/engine.z`.
4. Runs an automated post-build security audit. Always confirm the final audit line reports:
   ```text
   leaked_paths=0 | plaintext_wgsl=0 | leaked_export_names=0
   ```

> **Note:** `web/.vault/`, `web/dist/`, and `web/pkg/` are intentionally listed in `.gitignore` as build artifacts. Always re-run `./scripts/build_web.sh` after editing `web/*.js`, `web/styles.css`, `crates/kr-web`, or any shared client crate before restarting `kartrider --web`.

### Fast Local Static Dev Server (Unobfuscated Debugging)

For quick frontend iteration without the vault wrapper (note: no REST/WebSocket APIs):

```bash
python3 scripts/serve_web.py --host 127.0.0.1 --port 8081
```

---

## 4. Git & Asset Management Guidelines

### How Binary Packs Are Tracked

- `data/` (408 files, 655 MB, largest file 59 MB) and `data_p3587/` (294 files, 643 MB, largest file 27 MB) are tracked directly in Git. Every file is under 60 MB.
- `.gitattributes` applies `binary -delta` to `*.rho`, `*.krp`, `*.pk`, and media formats so Git skips futile delta compression on encrypted/compressed archives, keeping commits, checkouts, and garbage collection fast.
- Runtime state (`kartrider.db*`), build outputs (`target/`, `web/dist/`, `web/.vault/`, `web/pkg/`), and Ghidra caches (`re_evidence/ghidra_cache/`) are excluded via `.gitignore`.

### Incremental Commit Practices

- Keep code changes, documentation updates, and binary asset additions in **separate, atomic commits** so diffs remain clean and reviewable.
- Before committing, verify:
  1. Zero hardcoded machine-specific paths in `crates/`, `scripts/`, or `web/`.
  2. `cargo check --workspace --tests --bins` and `cargo check -p kr-web --target wasm32-unknown-unknown` pass with **0 warnings**.
  3. Relevant unit tests pass under `RUST_MIN_STACK=16777216`.
  4. If web client code changed, `./scripts/build_web.sh` passes with `0/0/0` audit counts.

### Adding or Inspecting Assets

- **Inspect `.1s` track/kart structures**:
  ```bash
  cargo run --release -p kr-rho --bin kr_1s_audit
  cargo run --release -p kr-rho --bin kr_asset_audit
  ```
- **Inspect 3D track renders offline**:
  ```bash
  cargo run --release -p kr-render --bin kr_viewer -- --capture-1080p
  ```
- **Adding new expansion packs**: place new `.krp` files alongside an updated `extra.pk` in `data_p3587/` and run `cargo test -p kr-render --lib all_installed_track_scenes_compile_and_have_preview_assets` to confirm every track parses and compiles cleanly.

---

## 5. Physics & Gameplay Tuning

### Kart Physics Overrides

Export the full default kart physics table to JSON, tweak parameters, and test live without recompiling:

```bash
./target/release/kartrider --dump-kart-config /tmp/karts.json
./target/release/kartrider --kart-config /tmp/karts.json --track village_R01 --kart cotton7
```

When making permanent engine physics changes in `crates/kr-physics/src/`, always run the full `kr-physics` test suite to verify regression invariants on:
- Straight-line top speeds and N2O duration across speed channels (`S0`–`S5`).
- Drift gauge fill rates, slip angles, and Link/Drag/Cutting/Tok-Tok-i timings.
- Movable bridge support (`factory_R01`), jump pads, and transport belt kinematics (`china_R01`).

---

## 6. Production Operations & Database Maintenance

### Running Behind Cloudflare Tunnel (`cloudflared`)

The production server binds `0.0.0.0:8080` by default (configurable via `--host` / `--port`):

```bash
./target/release/kartrider --web --host 0.0.0.0 --port 8080
```

`cloudflared` proxies external HTTPS traffic directly to `http://127.0.0.1:8080`. It is completely decoupled from the repository path, so upgrading or restarting the game server never requires touching `cloudflared`.

### Safe SQLite Backups & Migrations

Because `kartrider.db` operates in SQLite **WAL mode** (`kartrider.db-wal` + `kartrider.db-shm`), **never** copy `kartrider.db` alone while the server is running without checkpointing first.

Safe backup / migration procedure:

```bash
# 1. Stop the running kartrider --web process cleanly (SIGTERM)
# 2. Flush and truncate the WAL into the main database file
sqlite3 kartrider.db "PRAGMA wal_checkpoint(TRUNCATE);"
# 3. Verify integrity and copy
sqlite3 kartrider.db "PRAGMA integrity_check;"
cp kartrider.db kartrider.db.bak
# 4. Restart the server
./target/release/kartrider --web
```

### Health Check

```bash
curl -fsSI http://127.0.0.1:8080/
```
