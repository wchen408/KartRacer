# Architecture Guide

This document explains how `kartrider-rs` is structured across its 11 workspace crates, how assets flow from on-disk packs to GPU frames, and how both the native desktop client and the WebAssembly browser client share the same simulation and rendering engine.

---

## 1. Workspace Crate Graph

```mermaid
flowchart TD
    rho["kr-rho (VFS, .rho/.krp, .1s, .bml)"]
    proto["kr-proto (1,001 Kart Specs & Wire Types)"]
    physics["kr-physics (500 Hz GoPlayKart & Collision)"]
    render["kr-render (wgpu 3D Renderer & .1s Animator)"]
    audio["kr-audio (Symphonia + Lock-Free Mixer)"]
    store["kr-store (SQLite WAL Persistence)"]
    net["kr-net (WS/UDP Rooms & ClockSync)"]
    game["kr-game (RaceWorld, AI, Items, Campaign)"]
    ui["kr-ui (Desktop App, HUD, Web/WS Server)"]
    web["kr-web (wasm-bindgen Browser Entry)"]
    launcher["kr-launcher (Legacy TCP Launcher)"]

    physics --> rho
    physics --> proto
    render --> rho
    audio --> rho
    net --> rho
    net --> physics
    game --> rho
    game --> proto
    game --> physics
    game --> audio
    game --> net
    ui --> rho
    ui --> proto
    ui --> physics
    ui --> render
    ui --> audio
    ui --> game
    ui --> net
    ui --> store
    web --> rho
    web --> proto
    web --> physics
    web --> render
    web --> audio
    web --> game
    web --> net
    web --> ui
    launcher --> proto
```

### Crate Responsibilities

| Crate | Target(s) | Responsibility |
| --- | --- | --- |
| `kr-rho` | Native + WASM | Virtual Filesystem (`Vfs`), `aaa.pk`/`extra.pk` binary XML manifests, `.rho` & `.krp` (`KRP1`) pack decryption/decompression, `.1s` `ReObject` scene/mesh/animation parser, `.bml` UI layout parser, portable path discovery (`default_data_dir`, `workspace_root`, `default_test_output_dir`). |
| `kr-proto` | Native + WASM | Complete decompiled table of 1,001 kart physics specifications (`KART_SPECS`) across speed channels S0–S5, plus legacy protocol packet codecs and Adler-32 class/packet hashes. |
| `kr-physics` | Native + WASM | Deterministic 500 Hz `GoPlayKart` vehicle simulation, `DriftKeyFifo` chronological input handler, drift state machine, N2O/mini-boost/team-boost physics, spatial triangle BVH raycast & mesh-wall collision, jump pads, transport belts, movable bridges, and kart-to-kart impulse resolution. |
| `kr-render` | Native + WASM | `wgpu` 3D rendering pipeline (Metal / WebGPU / WebGL2), `ReObject` -> GPU mesh/material compiler, spatial static batch merging, `.1s` PRS/UV/Alpha/Color track & skydome animator, skinned character rigs, SR/Z7 2-stage transforming kart modules, particle plumes (flames, hearts, smoke, sparks), cameras, radial boost blur, and 2D HUD `OverlayRenderer` with CJK glyph atlas. |
| `kr-audio` | Native + WASM | Symphonia Ogg Vorbis & FLAC decoding, `AudioBank` asset cache & theme BGM mapping, lock-free stereo `AudioMixer` feeding `cpal` natively and an `AudioWorklet` on WebAssembly. |
| `kr-game` | Native + WASM | High-level `RaceWorld` loop, `TrackCatalog` / `KartCatalog`, `CourseGraph` checkpoint/lap/section tracking, Speed & Item race rules (Solo & Team), weapons/projectiles, spline-smoothed AI controller, Story Mode (6 chapters / 120 episodes), and Driver License Exam definitions (`0x00`–`0x45`). |
| `kr-net` | Native + WASM | Room snapshots & command messages (`RoomCmd`, `RoomServerMsg`), binary kart state relay packets, sub-millisecond spike-rejecting `ClockSync`, dead-reckoning interpolation, and speed-channel license gating rules. |
| `kr-store` | Native | SQLite WAL persistence (`SqliteStore`) for user auth tokens, profiles, Lucci/RP balances, owned karts/characters, license exam completions, story episode clears, personal bests, and track leaderboards. |
| `kr-ui` | Native (+ shared UI on WASM) | `KartRiderSession` uniting `RaceWorld`, `KrGpu`, `AudioMixer`, `.bml` HUD, Lobby/Room/Picker menus, and Award Podium. On native targets, also provides the `kartrider` desktop binary and the embedded multi-threaded HTTP/WebSocket server (`web_server.rs`, `campaign_api.rs`). |
| `kr-web` | WASM (`cdylib`) | `wasm-bindgen` bridge connecting `KartRiderSession` to browser `<canvas>` WebGPU surfaces, DOM keyboard/IME events, WebSocket room sockets, and `AudioWorklet` PCM buffers. |
| `kr-launcher` | Native | Standalone wire-compatible legacy launcher binary used for differential verification against original protocol traces. |

---

## 2. Asset Pipeline & Virtual Filesystem (`kr-rho`)

All game assets are stored in two sibling directories at the repository root:

1. **`data/`** — 408 classic packs indexed by `aaa.pk` (classic `.rho` encrypted/compressed archives).
2. **`data_p3587/`** — 294 expansion packs indexed by `extra.pk` (`KRP1` archives adding +240 tracks and expansion assets).

### Resolution & Mounting

- **Native**: `kr_rho::default_data_dir()` checks `KR_DATA_DIR`, `./data`, executable ancestor directories, and the compile-time repo root (`CARGO_MANIFEST_DIR/../..`). When `Vfs::open_data_dir(data_dir)` mounts `data/aaa.pk`, `extra_data_dir_for(data_dir)` automatically discovers the sibling `data_p3587/extra.pk` and merges both manifests into a single case-insensitive virtual path space (e.g. `KartRider/track/china_R05/track.1s`).
- **WebAssembly**: The browser fetches only the pack files needed for the current lobby, character, kart, and selected track from `/data/<pack>` (served transparently from `data/` with fallback to `data_p3587/` by `web_server.rs`), demasks the stream in memory, and mounts packs lazily into the in-browser `Vfs`.

---

## 3. 500 Hz Simulation & Physics (`kr-physics`, `kr-game`)

- **Fixed-Timestep Integrator**: Every rendered frame steps `GoPlayKart` in deterministic 2 ms (`500 Hz`) substeps (`STEP_DT = 0.002`) so drift arcs, gauge accumulation, jump trajectories, and mini-boost windows are framerate-independent across 60 Hz, 120 Hz, and 240 Hz displays.
- **Chronological Input Queue (`DriftKeyFifo`)**: Rather than polling instantaneous booleans once per frame, key transitions are timestamped and evaluated chronologically so rapid micro-overlaps required for **Link Drift**, **Cutting Drift**, and **Tok-Tok-i** behave identically to the original `0x836c50` input state machine.
- **Track Collision & Gimmicks**:
  - `TrackCollisionWorld` builds a spatial acceleration structure over `ToRoad` sections, static meshes, `ToMovableObject` spans (such as `factory_R01`'s `mo_road01` bridge), and invisible wall layers.
  - Surface material tags select road, off-road, ice/snow, directional jump pad (`DJ`), booster pad, and high-speed transport belt behaviors (`china_R01`, etc., which auto-propel karts along the belt spline and award drift N2O if entered drifting).
- **AI Racers**: AI karts drive through the real `GoPlayKart` physics controller along smoothed `CourseGraph` lookahead splines with rubber-banding and anti-teleport position constraints, avoiding abrupt snapping.

---

## 4. 3D Rendering & Animation (`kr-render`)

1. **Scene Compilation (`scene.rs`, `track_anim.rs`)**:
   - `.1s` trees are partitioned into **static geometry** (merged spatially by material/texture/blend mode to minimize draw calls while preserving transparent draw ordering) and **animated groups** (PRS transform hierarchies, UV scroll/rotation matrices, alpha fades, and color tracks).
   - This drives environmental animations natively on the GPU: scrolling waterfalls and mountain mist (`china_R05`), moving jump-pad escalators and rotating green `B` booster signs (`northeu_R01`), and dynamic skydomes.
2. **Kart & Character Rigs**:
   - Karts compile static hulls, turning front wheels, steering handles, exhaust/fire ports, and optional SR/Z7 2-stage transforming booster modules (`f00.1s` / `f01.1s`).
   - Characters compile skinned bone hierarchies with live driving/steering/reverse-lookback/win (`f49.1s`) / lose (`f50.1s`) clips and dynamic facial expression textures (`f00`–`f03`).
3. **HUD & Post-Processing**:
   - Radial N2O boost motion blur renders as a post-pass using `blurMask.png`.
   - Classic 4:3 `.bml` layouts place speedometer needles, minimaps, N2O slots, latency bars, and CJK text via `OverlayRenderer`.

---

## 5. Web Server, Multiplayer & Hardened WASM Vault (`kr-ui`, `kr-net`, `kr-store`)

`kartrider --web` runs a self-contained Rust HTTP + WebSocket server:

- **HTTP APIs**:
  - Auth, profile, garage, shop, and leaderboard routes backed by `SqliteStore` (WAL mode, `busy_timeout`, atomic transactions).
  - Campaign endpoints (`/api/license/catalog`, `/api/license/complete`, `/api/story/catalog`, `/api/story/episode`, `/api/story/complete`, `/api/campaign_asset/*`) serving stitched panoramic banners, scene backgrounds, and license badges directly from VFS.
- **WebSocket Multiplayer (`/ws`)**:
  - Room lifecycle (create, join, ready, team assignment, map/mode/speed-channel settings, host handoff, chat messages with full UTF-8 / Chinese IME text).
  - Server-side **channel license enforcement** ensures players without the required license tier cannot enter restricted channels (e.g., L2/L1/Pro) unless `--unlock-all` is enabled.
  - Sub-millisecond `ClockSync` calibrates synchronized race countdowns and finish timers across all peers.
- **Hardened WASM Delivery (`scripts/build_web.sh`, `scripts/obfuscate_web.py`)**:
  - Compiles `kr-web` with fat LTO, SIMD128, path remapping (`--remap-path-prefix`), encrypted WGSL shaders, stripped debug/producer sections, and salted symbol mangling.
  - Packages the WASM engine into `web/.vault/engine.z` and minified JS into `web/dist/`.
  - At runtime, each browser tab performs an **ECDH P-256** key exchange with `/api/vault/handshake` to derive an ephemeral **AES-256-GCM** key that decrypts the engine payload and authorizes **ChaCha20**-masked `/data/*` pack streams.
