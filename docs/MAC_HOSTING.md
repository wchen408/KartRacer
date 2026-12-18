# Hosting — play.popkart.top (macOS station)

The site is hosted on the MacBook station (`T-MBP-Station`, Tailscale host `t-mbp-station`,
`100.97.39.22`, user `twcc`) in `/Users/twcc/kartrider-rs` and published through the
Cloudflare Tunnel `74ed11a9-0018-440e-943b-78a20f03e11f`.

SSH from the laptop: `ssh -i ~/.ssh/id_ed25519_192_168_1_217 t-mbp-station`.

The station is on AC power with system-wide `SleepDisabled=1`
(`sudo pmset -a disablesleep 1`).

## Runtime (launchd agents in `/Users/twcc/Library/LaunchAgents/`)

| Label | Purpose |
|---|---|
| `com.kartrider.server` | `target/release/kartrider --web` on 127.0.0.1:8080, using `web/`, `assets/packs/`, `content/`, `kartrider.db` |
| `com.kartrider.cloudflared` | cloudflared tunnel → http://127.0.0.1:8080 |
| `com.kartrider.autodeploy` | polls `origin/main` every 30 s and redeploys |

Tunnel config: `/Users/twcc/.cloudflared/config.yml`. Logs: `/tmp/kartrider-server.{out,err}.log`,
`/tmp/kartrider-cloudflared.{out,err}.log`.

## Auto-deploy

`/Users/twcc/.local/bin/kartrider-autodeploy.sh` runs every 30 s via
`com.kartrider.autodeploy`:

1. `git fetch origin main`; if `origin/main` == last deployed SHA → nothing to do
2. reset the checkout to `origin/main`
3. pick a fresh asset version and rewrite every `?v=` in `web/app.js`,
   `web/campaign.js`, `web/engine-worker.js` and `web/index.html`; freeze the remaining
   `?v=${BUILD_VERSION}` URLs in `web/app.js` to that literal tag
4. `cargo build --release --bin kartrider`
5. `./scripts/build_web.sh`
6. `launchctl kickstart -k gui/$(id -u)/com.kartrider.server`

Do not drop the fresh-version step. Client assets are served with
`Cache-Control: immutable`, and every build creates a freshly salted WASM/JS pair. Reusing
a `?v=` tag across a rebuild makes Cloudflare serve the old bundle against the new WASM
(failing at startup with a WASM `unreachable` or an `… is not a function` error).

State: `/Users/twcc/.kartrider-autodeploy.sha`
Log: `/Users/twcc/Library/Logs/kartrider-autodeploy.log`

The station has no Xcode command-line tools. Its build environment uses:

- `~/.local/git/bin/git` via the `~/.local/bin/git` wrapper (copied from the laptop)
- repo-local `.cargo/config.toml` pointing at `~/bench-kartrider/sdk` for the linker and SDK
  (`SDKROOT`, `CC`, `CXX`, `AR`)
- `~/.local/bin/python3` → `python3.12` for `scripts/obfuscate_web.py`

## Migration

Hosting was migrated from `ts-macbook-pro` on 2026-12-18 and auto-deploy was restored on the
station the same day. On the laptop, the former
`com.kartrider.{server,cloudflared,autodeploy,caffeinate}` agents are unloaded and their
plists are archived under `~/Library/LaunchAgents.disabled/kartrider-laptop-*`; the laptop's
`SleepDisabled` was restored to 0.

The former Oracle host (`dev-desk`) and its GitHub Actions workflow
"Build & Deploy KartRacer to OCI dev-desk" are decommissioned/disabled.
