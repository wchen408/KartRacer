# KartRider-RS (`kartrider-rs`)

A self-contained, production-grade Rust reimplementation of classic **Crazyracing KartRider (跑跑卡丁车)** featuring authentic 500 Hz `GoPlayKart` vehicle physics, native Metal / browser WebGPU 3D rendering, real-time WebSocket multiplayer, SQLite progression, and a complete 702-pack game asset library tracked directly in this repository.

---

## Highlights

- **Authentic 500 Hz Physics & Advanced Drift Techniques (`kr-physics`)**
  - Exact `GoPlayKart` physics tables across all 1,001 kart specifications and speed channels (`S0`–`S5` / Rookie, L3, L2, L1, Pro).
  - Chronological `DriftKeyFifo` input pipeline supporting **Link Drift / Twin Turbo (连喷 / 연타)**, **Drag Drift (拖漂 / 끌기)**, **Cutting Drift (断位)**, **Tok-Tok-i (톡톡이)**, **Stop Drift (停漂)**, and **Start Boost (起步喷)**.
  - Track gimmicks: directional jump pads, high-speed transport belts (including drift N2O accumulation), movable bridges, ice/snow/off-road friction zones, and dynamic kart-to-kart collisions.
- **Native & WebAssembly 3D Engine (`kr-render`, `kr-web`)**
  - Single `wgpu` rendering core targeting **Metal** on macOS and **WebGPU / WebGL2** in browsers.
  - Full `.1s` scene/kart/character/skydome compiler with spatial batch merging, GPU PRS/UV/Alpha/Color animations (waterfalls, jump pad escalators, rotating booster signs, SR/Z7 2-stage transforming booster bays, heart-spray boosters), radial N2O motion blur, and classic 4:3 `.bml` HUD overlays with CJK font rendering.
- **Full Game Modes & Progression (`kr-game`, `kr-store`, `kr-ui`)**
  - **Multiplayer & AI**: 4 classic modes — Speed Solo (`个人竞速`), Speed Team (`组队竞速`, authentic blue Team N2O gauge & icon), Item Solo (`个人道具`), and Item Team (`组队道具`) — plus Random Map (`随机赛道`), lobby/waiting rooms, license-gated speed channels, real-time chat with Chinese IME support, and 3D Award Podiums.
  - **Campaign**: 6-chapter **Story Mode** (120 episodes) and **Driver License Exams** (`0x00`–`0x45`, Novice through Pro, including exam-mandated vehicles).
  - **Persistence**: Built-in SQLite WAL database (`kartrider.db`) for accounts, Lucci/RP progression, garage inventory, license tiers, story clears, and leaderboards.
- **100% Self-Contained Repository**
  - All **702 game packs** (`assets/packs/`: `aaa.pk` + 407 `.rho` packs + `extra.pk` + 293 `.krp` packs) and HD campaign artwork (`assets/campaign_hd/`) live under `assets/` and are resolved automatically with zero external directories required.
- **Hardened Web Deployment (`kr-ui`, `scripts/build_web.sh`)**
  - Embedded multi-threaded HTTP + WebSocket server (`kartrider --web`) serving a stripped, symbol-mangled WASM engine delivered over ECDH P-256 + AES-256-GCM session keys with ChaCha20 pack stream masking.

---

## Repository Layout

```text
KartRacer/
├── Cargo.toml                 # Rust 2024 workspace
├── .gitattributes             # Binary pack handling (`binary -delta`) for fast Git ops
├── .github/workflows/         # Automated macOS Apple Silicon + Intel DMG releases
├── assets/
│   ├── packs/                 # All 702 game packs (`aaa.pk`, `extra.pk`, `*.rho`, `*.krp`)
│   └── campaign_hd/           # Story & License HD artwork
├── crates/
│   ├── kr-rho/                # VFS (`aaa.pk` / `extra.pk`), `.rho`/`.krp`, `.1s`, `.bml` parsers
│   ├── kr-proto/              # Kart physics spec tables (1,001 karts) & protocol types
│   ├── kr-physics/            # 500 Hz `GoPlayKart` dynamics, drift FIFO, track collision
│   ├── kr-render/             # `wgpu` 3D renderer, `.1s` GPU animator, cameras, 2D HUD overlay
│   ├── kr-audio/              # Symphonia Ogg/FLAC decoder & lock-free real-time mixer
│   ├── kr-game/               # Race simulation, course graph, items, AI, Story & License data
│   ├── kr-net/                # WebSocket/UDP multiplayer protocol, `ClockSync`, room state
│   ├── kr-store/              # SQLite WAL account, garage, license, story & leaderboard store
│   ├── kr-ui/                 # Native desktop client (`kartrider`) & embedded web server (`--web`)
│   ├── kr-web/                # `wasm-bindgen` WebAssembly browser entry point
│   └── kr-launcher/           # Legacy TCP wire-compatible launcher tool
├── scripts/
│   ├── build_web.sh           # Build & harden WASM + minified JS bundles
│   ├── obfuscate_web.py       # Symbol mangling, vault compression & leak checks
│   ├── package_macos_dmg.sh   # Package self-contained macOS `.app` & `.dmg`
│   └── serve_web.py           # Lightweight Python dev static server
└── web/                       # Browser frontend (`index.html`, `app.js`, `engine-worker.js`, `campaign.js`, `assets/`)
```

---

## Quick Start

### Prerequisites

- **Rust** (stable toolchain supporting Edition 2024; verified with `rustc 1.100.1`)
- **Python 3** (used by `scripts/obfuscate_web.py` during hardened WASM builds)
- For browser builds:
  ```bash
  rustup target add wasm32-unknown-unknown
  cargo install wasm-bindgen-cli
  # Optional for extra WASM size/speed optimization:
  brew install binaryen   # provides wasm-opt
  ```

### 1. Build & Run the Production Web Server

```bash
# Build the native server binary
cargo build --release --bin kartrider

# Build & harden the WebAssembly browser client into web/.vault/ and web/dist/
./scripts/build_web.sh

# Launch the HTTP + WebSocket server (defaults: http://0.0.0.0:8080, ./assets/packs, ./kartrider.db)
./target/release/kartrider --web
```

Open `http://127.0.0.1:8080/` in a WebGPU-capable browser (Chrome or Edge recommended).

### 2. Run the Native Desktop Client (macOS Metal)

```bash
cargo run --release --bin kartrider -- \
  --track village_R01 \
  --kart cotton7 \
  --mode speedindi \
  --speed 3 \
  --ai 3
```

### 3. Package a Self-Contained macOS `.dmg`

```bash
cargo build --release --bin kartrider
./scripts/package_macos_dmg.sh --binary target/release/kartrider --arch "$(uname -m)" --output dist/KartRider-RS-macos.dmg
```

---

## CLI Flags & Environment Variables

### Server Flags (`kartrider --web`)

| Flag | Default | Description |
| --- | --- | --- |
| `--web` | off | Run the embedded HTTP + WebSocket server instead of opening a desktop window |
| `--host <ADDR>` | `0.0.0.0` | Bind address |
| `--port <PORT>` | `8080` | Primary HTTP/WebSocket port |
| `--extra-ports <P1,P2>` | `80,8000,8888,3000` | Additional listener ports |
| `--no-extra-ports` | off | Listen exclusively on `--port` |
| `--web-dir <DIR>` | `./web` | Override web frontend directory |
| `--data-dir <DIR>` | auto (`./assets/packs`) | Override pack directory containing `aaa.pk` / `extra.pk` |
| `--db <FILE>` | `kartrider.db` | SQLite WAL database path |
| `--unlock-all` | off | Unlock all karts, characters, and channels for casual/LAN sessions |

### Native Client Flags (`kartrider`)

| Flag | Default | Description |
| --- | --- | --- |
| `--track <ID>` | `village_R01` | Track folder ID (e.g. `village_R01`, `northeu_R01`, `china_R05`, `forest_R02`) |
| `--mode <MODE>` | `speedindi` | `speedindi`, `speedteam`, `itemindi`, `itemteam` |
| `--kart <NAME\|ID>` | `cotton7` | Kart folder name or numeric spec ID (`--list-karts` prints all karts) |
| `--speed <0..5>` | `3` | Speed channel (`0`=S0, `2`=S1/L3, `3`=S2/L2, `4`=S3/L1, `5`=Pro) |
| `--ai <0..7>` | `0` | Number of AI racers |
| `--present <MODE>` | `vsync` | `vsync` (tear-free) or `immediate` / `--uncapped` |
| `--ws <URL>` | none | Connect native client to a live multiplayer server (`ws://host:port/ws`) |
| `--room <CODE>` | `KR0001` | Room code to create or join when `--ws` is set |
| `--kart-config <FILE>` | none | Load JSON kart physics override table (`--dump-kart-config <FILE>` exports defaults) |
| `--headless-capture <PNG>` | none | Render one 1080p frame offscreen and exit |

### Environment Variables

| Variable | Description |
| --- | --- |
| `KR_DATA_DIR` | Override default path to `assets/packs/` (otherwise auto-detected from CWD, executable ancestors, or repo root) |
| `KR_TEST_OUT_DIR` | Override output directory for visual/PNG verification tests (default: `target/test_outputs`) |
| `KR_BUILD_SALT` | Custom build salt for `./scripts/build_web.sh` WASM symbol mangling |
| `RUST_MIN_STACK` | Set to `16777216` when running debug-mode `cargo test` on `kr-render`/`kr-game`/`kr-ui` |

---

## Controls & Driving Techniques

| Key | Action |
| --- | --- |
| `↑` / `↓` / `←` / `→` | Accelerate, Brake/Reverse, Steer Left / Right |
| `Left Shift` | Drift |
| `Left Ctrl` | Use N2O Booster / Fire Item |
| `Alt` | Swap Item Slot (Item Mode) |
| `R` | Manual Reset onto Track |
| `Enter` | Open / Send Chat (supports Chinese IME composition) |
| `Esc` | Pause Menu (1P) / Room Menu |

- **Start Boost (起步喷)**: Release and re-press `↑` right on **GO!**.
- **Mini-Boost / Instant Boost (小喷)**: Complete a drift and tap `↑` cleanly once straightened.
- **Link Drift / Twin Turbo (连喷 / 연타)**: Chain a second drift during the mini-boost window with overlapping steer/throttle taps.
- **Drag Drift (拖漂 / 끌기)**: Initiate a shallow drift under active N2O boost to sweep wide turns at maximum speed while rapidly charging the next N2O bottle.
- **Cutting / Tok-Tok-i (断位 / 톡톡이)**: Counter-steer + brief `Shift` tap mid-drift to snap the kart straight and trigger a rapid double-boost exit.

---

## Testing & Verification

```bash
RUST_MIN_STACK=16777216 cargo test -p kr-rho -p kr-physics -p kr-game
cargo test -p kr-ui --test track_picker_catalog
```

