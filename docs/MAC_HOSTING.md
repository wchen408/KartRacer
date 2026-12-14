# Hosting — play.popkart.top (macOS)

The site is hosted on a Mac (Ts-MacBook-Pro) and published through a Cloudflare Tunnel
(tunnel `74ed11a9-0018-440e-943b-78a20f03e11f`, config `~/.cloudflared/config.yml`).

## Runtime (launchd agents in `~/Library/LaunchAgents/`)

| Label | Purpose |
|---|---|
| `com.kartrider.server` | `kartrider --web` on 127.0.0.1:8080, using `web/`, `assets/packs/`, `content/`, `kartrider.db` |
| `com.kartrider.cloudflared` | cloudflared tunnel → http://127.0.0.1:8080 |
| `com.kartrider.caffeinate` | keeps the Mac awake |
| `com.kartrider.autodeploy` | polls `origin/main` every 30 s and redeploys |

## Auto-deploy

`~/.local/bin/kartrider-autodeploy.sh` (launchd `com.kartrider.autodeploy`, every 30 s):

1. `git fetch origin main`; if `origin/main` == last deployed SHA → nothing to do
2. `git merge --ff-only origin/main`
3. `cargo build --release --bin kartrider`
4. `./scripts/build_web.sh`
5. `launchctl kickstart -k gui/$UID/com.kartrider.server`

State: `~/.kartrider-autodeploy.sha` · Log: `~/Library/Logs/kartrider-autodeploy.log`

The former Oracle host (`dev-desk`) and its GitHub Actions workflow
"Build & Deploy KartRacer to OCI dev-desk" are decommissioned/disabled.
