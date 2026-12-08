#!/usr/bin/env python3
"""
Coordinated WebAssembly + JS Obfuscation, Symbol Mangling & Bundling Pipeline.

Zero steady-state runtime overhead:
  1. Strips all WASM custom sections (`name`, `producers`, `target_features`, DWARF).
  2. Renames every WASM import module/field (section 2) and export (section 7) to
     deterministic shuffled opaque tokens, and applies the exact same map to `kr_web.js`.
  3. Validates the rewritten `.wasm` with Node's `WebAssembly.validate()`.
  4. Compresses the hardened `.wasm` with raw DEFLATE (level 9) into `web/.vault/engine.z`
     (never served statically over HTTP; delivered only via authenticated ECDH+AES-GCM).
  5. Bundles and minifies `web/app.js` + mangled `kr_web.js` into `web/dist/app.min.js`
     and `web/audio-worklet.js` into `web/dist/aw.min.js` via `esbuild` with no source maps.
"""

import argparse
import hashlib
import os
import random
import re
import subprocess
import sys
import zlib
from pathlib import Path


def read_uleb(buf: bytes, pos: int) -> tuple[int, int]:
    res = 0
    shift = 0
    while True:
        b = buf[pos]
        pos += 1
        res |= (b & 0x7F) << shift
        if (b & 0x80) == 0:
            return res, pos
        shift += 7


def write_uleb(val: int) -> bytes:
    out = bytearray()
    while True:
        b = val & 0x7F
        val >>= 7
        if val != 0:
            b |= 0x80
        out.append(b)
        if val == 0:
            return bytes(out)


def encode_str(s: str) -> bytes:
    b = s.encode("utf-8")
    return write_uleb(len(b)) + b


def base36(n: int) -> str:
    digits = "0123456789abcdefghijklmnopqrstuvwxyz"
    if n == 0:
        return "0"
    out = []
    while n > 0:
        n, r = divmod(n, 36)
        out.append(digits[r])
    return "".join(reversed(out))


def make_token_pool(prefix: str, count: int, rng: random.Random) -> list[str]:
    tokens = [f"{prefix}{base36(i)}" for i in range(count)]
    rng.shuffle(tokens)
    return tokens


def rewrite_import_section(
    payload: bytes, mod_map: dict[str, str], rng: random.Random
) -> tuple[bytes, dict[str, str]]:
    cnt, pos = read_uleb(payload, 0)
    entries = []
    for _ in range(cnt):
        ml, pos = read_uleb(payload, pos)
        mod = payload[pos : pos + ml].decode("utf-8")
        pos += ml
        nl, pos = read_uleb(payload, pos)
        name = payload[pos : pos + nl].decode("utf-8")
        pos += nl
        desc_start = pos
        kind = payload[pos]
        pos += 1
        if kind == 0:  # func typeidx
            _, pos = read_uleb(payload, pos)
        elif kind == 1:  # table: elemtype + limits
            pos += 1
            flags = payload[pos]
            pos += 1
            _, pos = read_uleb(payload, pos)
            if flags & 1:
                _, pos = read_uleb(payload, pos)
        elif kind == 2:  # mem: limits
            flags = payload[pos]
            pos += 1
            _, pos = read_uleb(payload, pos)
            if flags & 1:
                _, pos = read_uleb(payload, pos)
        elif kind == 3:  # global: valtype + mut
            pos += 2
        elif kind == 4:  # tag: attr + typeidx
            pos += 1
            _, pos = read_uleb(payload, pos)
        else:
            raise ValueError(f"Unsupported WASM import kind {kind}")
        entries.append((mod, name, payload[desc_start:pos]))
    assert pos == len(payload), f"import section trailing bytes: {pos} != {len(payload)}"

    rename_targets = sorted({name for mod, name, _ in entries if mod in mod_map})
    tokens = make_token_pool("_", len(rename_targets), rng)
    imp_map = dict(zip(rename_targets, tokens))

    out = bytearray(write_uleb(cnt))
    for mod, name, desc in entries:
        new_mod = mod_map.get(mod, mod)
        new_name = imp_map[name] if mod in mod_map else name
        out.extend(encode_str(new_mod))
        out.extend(encode_str(new_name))
        out.extend(desc)
    return bytes(out), imp_map


def rewrite_export_section(
    payload: bytes, rng: random.Random
) -> tuple[bytes, dict[str, str]]:
    cnt, pos = read_uleb(payload, 0)
    entries = []
    for _ in range(cnt):
        nl, pos = read_uleb(payload, pos)
        name = payload[pos : pos + nl].decode("utf-8")
        pos += nl
        desc_start = pos
        pos += 1  # kind
        _, pos = read_uleb(payload, pos)  # index
        entries.append((name, payload[desc_start:pos]))
    assert pos == len(payload), f"export section trailing bytes: {pos} != {len(payload)}"

    names = [name for name, _ in entries]
    tokens = make_token_pool("e", len(names), rng)
    exp_map = dict(zip(names, tokens))

    out = bytearray(write_uleb(cnt))
    for name, desc in entries:
        out.extend(encode_str(exp_map[name]))
        out.extend(desc)
    return bytes(out), exp_map


def harden_wasm(wasm_bytes: bytes, salt: str) -> tuple[bytes, dict[str, str], dict[str, str], dict[str, str]]:
    if wasm_bytes[:4] != b"\x00asm":
        raise ValueError("Input is not a valid WebAssembly binary")
    seed = int.from_bytes(hashlib.sha256(salt.encode("utf-8")).digest()[:8], "little")
    rng = random.Random(seed)

    mod_map = {"./kr_web_bg.js": "a"}
    imp_map: dict[str, str] = {}
    exp_map: dict[str, str] = {}

    out = bytearray(wasm_bytes[:8])
    pos = 8
    stripped_custom = 0
    while pos < len(wasm_bytes):
        sid = wasm_bytes[pos]
        pos += 1
        slen, pos = read_uleb(wasm_bytes, pos)
        payload = wasm_bytes[pos : pos + slen]
        pos += slen

        if sid == 0:
            stripped_custom += slen
            continue
        elif sid == 2:
            payload, imp_map = rewrite_import_section(payload, mod_map, rng)
        elif sid == 7:
            payload, exp_map = rewrite_export_section(payload, rng)

        out.append(sid)
        out.extend(write_uleb(len(payload)))
        out.extend(payload)

    print(
        f"[obfuscate] Stripped {stripped_custom:,} bytes of custom sections; "
        f"mangled {len(imp_map)} imports & {len(exp_map)} exports."
    )
    return bytes(out), mod_map, imp_map, exp_map


def rewrite_bindgen_js(
    js_src: str,
    mod_map: dict[str, str],
    imp_map: dict[str, str],
    exp_map: dict[str, str],
) -> str:
    # 1) Replace import namespace string `"./kr_web_bg.js"` -> `"a"`
    for old_mod, new_mod in mod_map.items():
        js_src = js_src.replace(f'"{old_mod}"', f'"{new_mod}"').replace(
            f"'{old_mod}'", f"'{new_mod}'"
        )

    # 2) Replace import property definitions inside `import0 = { ... }`
    # Match exact property names followed by `: function`
    imp_pattern = re.compile(
        r'((?:^|[\s,{])(?:"|\')?)(__wbg[A-Za-z0-9_$]*|__wbindgen_[A-Za-z0-9_$]+)((?:"|\')?\s*:\s*function\b)',
        re.MULTILINE,
    )

    def repl_imp(m: re.Match) -> str:
        name = m.group(2)
        if name in imp_map:
            return f"{m.group(1)}{imp_map[name]}{m.group(3)}"
        return m.group(0)

    js_src = imp_pattern.sub(repl_imp, js_src)

    # 3) Replace all `wasm.<export>` accesses
    exp_pattern = re.compile(r"\bwasm\.([A-Za-z0-9_$]+)\b")

    def repl_exp(m: re.Match) -> str:
        name = m.group(1)
        if name in exp_map:
            return f"wasm.{exp_map[name]}"
        return m.group(0)

    js_src = exp_pattern.sub(repl_exp, js_src)

    # 4) Scrub fallback `.wasm` filename string from `__wbg_init_once`
    js_src = js_src.replace(
        "new URL('kr_web_bg.wasm', import.meta.url)",
        "undefined",
    )

    # 5) Export obfuscated memory property token so `app.js` accesses `wasmExports[__MEM_KEY]`
    mem_key = exp_map.get("memory", "memory")
    js_src += f'\nexport const __KR_MEM_KEY = "{mem_key}";\n'
    return js_src


def validate_wasm_with_node(wasm_path: Path) -> None:
    res = subprocess.run(
        [
            "node",
            "-e",
            "const fs=require('fs'); const b=fs.readFileSync(process.argv[1]); "
            "if(!WebAssembly.validate(b)){console.error('WASM validation failed');process.exit(1);}",
            str(wasm_path),
        ],
        capture_output=True,
        text=True,
    )
    if res.returncode != 0:
        raise RuntimeError(f"WebAssembly.validate failed: {res.stderr}")


def audit_hardened_wasm(wasm_bytes: bytes) -> None:
    leaked_paths = set(
        re.findall(rb"(?:crates/[a-zA-Z0-9_/-]+\.rs|/Users/[^\x00-\x1f\"\\]+)", wasm_bytes)
    )
    leaked_wgsl = re.findall(rb"@fragment|@vertex|fn fs_main|fn vs_main", wasm_bytes)
    leaked_exports = set(
        re.findall(rb"kr_web_[a-zA-Z0-9_]+|krwebvfs[a-zA-Z0-9_]*", wasm_bytes, re.I)
    )
    print(
        f"[audit] Hardened WASM: {len(wasm_bytes):,} bytes | "
        f"leaked_paths={len(leaked_paths)} | plaintext_wgsl={len(leaked_wgsl)} | "
        f"leaked_export_names={len(leaked_exports)}"
    )
    if leaked_paths:
        print(f"  warning: sample remaining paths: {list(leaked_paths)[:5]}")
    if leaked_wgsl:
        raise RuntimeError(f"Plaintext WGSL shader markers still found in WASM ({len(leaked_wgsl)})!")
    if leaked_exports:
        raise RuntimeError(f"Plaintext export names still found in WASM: {leaked_exports}")


def run_esbuild(entry: Path, outfile: Path, bundle: bool = True, fmt: str = "esm") -> None:
    cmd = [
        "esbuild",
        str(entry),
        f"--format={fmt}",
        "--minify",
        "--legal-comments=none",
        "--drop:debugger",
        "--charset=utf8",
        f"--outfile={outfile}",
    ]
    if bundle:
        cmd.insert(2, "--bundle")
    res = subprocess.run(cmd, capture_output=True, text=True)
    if res.returncode != 0:
        raise RuntimeError(f"esbuild failed on {entry}: {res.stderr}")


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--stage-dir", required=True)
    ap.add_argument("--web-dir", required=True)
    ap.add_argument("--salt", default="kr-obf-20261204")
    ap.add_argument(
        "--dev-debug-hooks",
        action="store_true",
        help="LOCAL DEV ONLY: wire dev_debug_hooks teleport bridge (NEVER use in production!)",
    )
    args = ap.parse_args()

    stage_dir = Path(args.stage_dir)
    web_dir = Path(args.web_dir)
    wasm_in = stage_dir / "kr_web_bg.wasm"
    js_in = stage_dir / "kr_web.js"
    app_in = web_dir / "app.js"
    worklet_in = web_dir / "audio-worklet.js"

    raw_wasm = wasm_in.read_bytes()
    hardened_wasm, mod_map, imp_map, exp_map = harden_wasm(raw_wasm, args.salt)

    hardened_wasm_path = stage_dir / "kr_web_hardened.wasm"
    hardened_wasm_path.write_bytes(hardened_wasm)
    validate_wasm_with_node(hardened_wasm_path)
    audit_hardened_wasm(hardened_wasm)

    # Raw DEFLATE (wbits=-15) matches browser `new DecompressionStream("deflate-raw")`.
    comp = zlib.compressobj(level=9, method=zlib.DEFLATED, wbits=-15)
    compressed_wasm = comp.compress(hardened_wasm) + comp.flush()

    vault_dir = web_dir / ".vault"
    vault_dir.mkdir(parents=True, exist_ok=True)
    vault_out = vault_dir / "engine.z"
    vault_out.write_bytes(compressed_wasm)
    print(
        f"[obfuscate] Wrote {vault_out}: {len(compressed_wasm):,} bytes "
        f"(raw={len(raw_wasm):,} -> hardened={len(hardened_wasm):,} -> deflate={len(compressed_wasm):,}, "
        f"{len(raw_wasm)/len(compressed_wasm):.2f}x smaller)"
    )

    # Rewrite staged `kr_web.js` with exact matching import/export map
    mangled_js = rewrite_bindgen_js(js_in.read_text("utf-8"), mod_map, imp_map, exp_map)
    staged_glue = stage_dir / "glue_mangled.js"
    staged_glue.write_text(mangled_js, "utf-8")

    # Stage `app.js` wired to `glue_mangled.js` & `web/campaign.js` so `esbuild` bundles & minifies everything into one file
    app_src = app_in.read_text("utf-8")
    app_patched = re.sub(
        r'from\s+["\']\./pkg/kr_web\.js(?:\?[^"\']*)?["\']',
        f'from "{staged_glue.resolve()}"',
        app_src,
    )
    campaign_in = web_dir / "campaign.js"
    if campaign_in.is_file():
        app_patched = re.sub(
            r'from\s+["\']\./campaign\.js(?:\?[^"\']*)?["\']',
            f'from "{campaign_in.resolve()}"',
            app_patched,
        )
    i18n_in = web_dir / "i18n.js"
    if i18n_in.is_file():
        app_patched = re.sub(
            r'from\s+["\']\./i18n\.js(?:\?[^"\']*)?["\']',
            f'from "{i18n_in.resolve()}"',
            app_patched,
        )
    if args.dev_debug_hooks:
        print("[WARN] Injecting LOCAL-ONLY dev_debug_hooks bridge into staged app & worker (DO NOT SHIP!)")
        app_patched = app_patched.replace(
            "  kr_web_start_mission,\n",
            "  kr_web_start_mission,\n"
            "  kr_web_debug_teleport,\n"
            "  kr_web_debug_teleport_section,\n"
            "  kr_web_debug_teleport_before_warp,\n"
            "  kr_web_debug_state_json,\n",
            1,
        )
        app_patched = app_patched.replace(
            '          case "worker_failed":',
            '          case "dev_dbg_resp":\n'
            '            if (window.__krDbgPending && window.__krDbgPending.has(m.id)) {\n'
            '              const fn = window.__krDbgPending.get(m.id);\n'
            '              window.__krDbgPending.delete(m.id);\n'
            '              fn(m.val);\n'
            '            }\n'
            '            break;\n'
            '          case "worker_failed":',
            1,
        )
        app_patched += (
            '\nwindow.__krDbgPending = new Map();\n'
            'let __krDbgSeq = 1;\n'
            'function __krDbgRpc(op, args) {\n'
            '  if (workerActive && engineWorker) {\n'
            '    return new Promise((resolve) => {\n'
            '      const id = __krDbgSeq++;\n'
            '      window.__krDbgPending.set(id, resolve);\n'
            '      engineWorker.postMessage({ type: "dev_dbg_req", id, op, args });\n'
            '    });\n'
            '  }\n'
            '  if (!wasmReady) return Promise.resolve(null);\n'
            '  if (op === "tp") return Promise.resolve(kr_web_debug_teleport(...args));\n'
            '  if (op === "sec") return Promise.resolve(kr_web_debug_teleport_section(...args));\n'
            '  if (op === "warp") return Promise.resolve(kr_web_debug_teleport_before_warp(...args));\n'
            '  if (op === "state") {\n'
            '    const s = kr_web_debug_state_json();\n'
            '    return Promise.resolve(s ? JSON.parse(s) : null);\n'
            '  }\n'
            '  return Promise.resolve(null);\n'
            '}\n'
            'window.__krDebug = {\n'
            '  teleport: (x, y, z, fx, fy, speedKmh = 160, grantN2o = 2) => __krDbgRpc("tp", [x, y, z, fx, fy, speedKmh, grantN2o]),\n'
            '  teleportSection: (secIdx, offsetM = 0, speedKmh = 160, grantN2o = 2) => __krDbgRpc("sec", [secIdx, offsetM, speedKmh, grantN2o]),\n'
            '  teleportBeforeWarp: (leadM = 24, speedKmh = 165) => __krDbgRpc("warp", [leadM, speedKmh]),\n'
            '  state: () => __krDbgRpc("state", []),\n'
            '};\n'
            '(function __installDevDbgBar() {\n'
            '  if (typeof document === "undefined") return;\n'
            '  const bar = document.createElement("div");\n'
            '  bar.id = "kr-dev-debug-bar";\n'
            '  bar.style.cssText = "position:fixed;top:6px;left:8px;max-width:calc(100vw - 16px);z-index:99999;display:flex;gap:6px;align-items:center;background:rgba(8,14,26,0.88);color:#e6f7ff;border:1px solid #38bdf8;border-radius:8px;padding:4px 8px;font:11px/1.2 monospace;";\n'
            '  const mkBtn = (id, label, fn) => {\n'
            '    const b = document.createElement("button");\n'
            '    b.id = id; b.textContent = label;\n'
            '    b.style.cssText = "flex-shrink:0;background:#0ea5e9;color:#02101c;border:0;border-radius:5px;padding:4px 8px;font:bold 11px monospace;cursor:pointer;";\n'
            '    b.addEventListener("click", (e) => { e.stopPropagation(); fn(); const cv = document.getElementById("kartrider-canvas"); if (cv) cv.focus(); });\n'
            '    return b;\n'
            '  };\n'
            '  const pre = document.createElement("span");\n'
            '  pre.id = "kr-dev-debug-state";\n'
            '  pre.style.cssText = "overflow:hidden;text-overflow:ellipsis;white-space:nowrap;min-width:0;";\n'
            '  pre.textContent = "ready";\n'
            '  const sendKey = (code, down) => {\n'
            '    const ev = new KeyboardEvent(down ? "keydown" : "keyup", { code, key: code, bubbles: true, cancelable: true });\n'
            '    window.dispatchEvent(ev);\n'
            '  };\n'
            '  let autoTimer = null;\n'
            '  const stopAuto = () => { if (autoTimer) { clearInterval(autoTimer); autoTimer = null; } sendKey("ArrowUp", false); sendKey("ArrowLeft", false); sendKey("ArrowRight", false); sendKey("ControlLeft", false); };\n'
            '  bar.appendChild(mkBtn("dbg-tp-warp", "TP:Warp", async () => {\n'
            '    stopAuto();\n'
            '    await window.__krDebug.teleportBeforeWarp(24, 165);\n'
            '    sendKey("ArrowUp", true);\n'
            '    setTimeout(() => sendKey("ArrowUp", false), 6500);\n'
            '  }));\n'
            '  bar.appendChild(mkBtn("dbg-tp-nanshan", "TP:Nanshan-Auto", async () => {\n'
            '    stopAuto();\n'
            '    const wps = [[888,615],[848,610],[825,606],[785,600],[745,595],[700,589],[660,580],[620,553],[580,526],[540,485],[500,466],[460,438],[420,422],[375,405]];\n'
            '    let wi = 0, ticks = 0;\n'
            '    await window.__krDebug.teleport(1015, 625, 73.2, -0.996, -0.078, 195, 2);\n'
            '    sendKey("ArrowUp", true);\n'
            '    setTimeout(() => { sendKey("ControlLeft", true); setTimeout(() => sendKey("ControlLeft", false), 80); }, 40);\n'
            '    autoTimer = setInterval(async () => {\n'
            '      ticks++;\n'
            '      const st = await window.__krDebug.state();\n'
            '      if (!st || ticks > 500 || st.secId >= 55) { stopAuto(); return; }\n'
            '      const reach = wi >= 5 ? 34 : 18;\n'
            '      while (wi + 1 < wps.length && Math.hypot(st.pos[0]-wps[wi][0], st.pos[1]-wps[wi][1]) < reach) wi++;\n'
            '      const dx = wps[wi][0] - st.pos[0], dy = wps[wi][1] - st.pos[1];\n'
            '      const dl = Math.hypot(dx, dy) || 1;\n'
            '      const fx = st.fwd[0], fy = st.fwd[1];\n'
            '      const fl = Math.hypot(fx, fy) || 1;\n'
            '      const rx = fy / fl, ry = -fx / fl;\n'
            '      const dotR = (dx / dl) * rx + (dy / dl) * ry;\n'
            '      const steer = Math.max(-1, Math.min(1, dotR * 3.0));\n'
            '      const coast = wi >= 6 && Math.abs(steer) > 0.55 && st.speedKmh > 140;\n'
            '      sendKey("ArrowUp", !coast);\n'
            '      sendKey("ArrowLeft", steer < -0.08);\n'
            '      sendKey("ArrowRight", steer > 0.08);\n'
            '    }, 35);\n'
            '  }));\n'
            '  bar.appendChild(pre);\n'
            '  document.body.appendChild(bar);\n'
            '  let peakCut = false, seenTunnel = false, seenDescent = false, maxSec = 0;\n'
            '  setInterval(async () => {\n'
            '    const st = await window.__krDebug.state();\n'
            '    if (!st) return;\n'
            '    if (st.cutCam) peakCut = true;\n'
            '    if (st.trackId.toLowerCase() === "village_r12" && st.pos[0] < 810 && st.pos[0] > 710) seenTunnel = true;\n'
            '    if (st.trackId.toLowerCase() === "village_r12" && st.pos[0] < 640 && st.pos[2] < 66) seenDescent = true;\n'
            '    if (st.secId > maxSec) maxSec = st.secId;\n'
            '    pre.textContent = JSON.stringify({ ...st, peakCut, seenTunnel, seenDescent, maxSec });\n'
            '  }, 120);\n'
            '})();\n'
        )
    staged_app = stage_dir / "app_entry.js"
    staged_app.write_text(app_patched, "utf-8")

    dist_dir = web_dir / "dist"
    dist_dir.mkdir(parents=True, exist_ok=True)
    app_out = dist_dir / "app.min.js"
    aw_out = dist_dir / "aw.min.js"
    wk_out = dist_dir / "wk.min.js"

    run_esbuild(staged_app, app_out, bundle=True, fmt="esm")
    run_esbuild(worklet_in, aw_out, bundle=False, fmt="esm")

    worker_in = web_dir / "engine-worker.js"
    if worker_in.is_file():
        wk_src = worker_in.read_text("utf-8")
        wk_patched = re.sub(
            r'from\s+["\']\./pkg/kr_web\.js(?:\?[^"\']*)?["\']',
            f'from "{staged_glue.resolve()}"',
            wk_src,
        )
        if args.dev_debug_hooks:
            wk_patched = wk_patched.replace(
                "  kr_web_start_mission,\n",
                "  kr_web_start_mission,\n"
                "  kr_web_debug_teleport,\n"
                "  kr_web_debug_teleport_section,\n"
                "  kr_web_debug_teleport_before_warp,\n"
                "  kr_web_debug_state_json,\n",
                1,
            )
            wk_patched = wk_patched.replace(
                '    case "sync_stats_req":',
                '    case "dev_dbg_req":\n'
                '      if (wasmReady) {\n'
                '        let val = null;\n'
                '        try {\n'
                '          if (m.op === "tp") val = kr_web_debug_teleport(...m.args);\n'
                '          else if (m.op === "sec") val = kr_web_debug_teleport_section(...m.args);\n'
                '          else if (m.op === "warp") val = kr_web_debug_teleport_before_warp(...m.args);\n'
                '          else if (m.op === "state") {\n'
                '            const s = kr_web_debug_state_json();\n'
                '            val = s ? JSON.parse(s) : null;\n'
                '          }\n'
                '        } catch (err) { val = { err: String(err) }; }\n'
                '        self.postMessage({ type: "dev_dbg_resp", id: m.id, val });\n'
                '      }\n'
                '      break;\n'
                '    case "sync_stats_req":',
                1,
            )
        staged_wk = stage_dir / "worker_entry.js"
        staged_wk.write_text(wk_patched, "utf-8")
        run_esbuild(staged_wk, wk_out, bundle=True, fmt="iife")
        print(
            f"[obfuscate] Bundled {app_out} ({app_out.stat().st_size:,} bytes), "
            f"{aw_out} ({aw_out.stat().st_size:,} bytes) & "
            f"{wk_out} ({wk_out.stat().st_size:,} bytes)"
        )
    else:
        print(
            f"[obfuscate] Bundled {app_out} ({app_out.stat().st_size:,} bytes) & "
            f"{aw_out} ({aw_out.stat().st_size:,} bytes)"
        )

    if not args.dev_debug_hooks:
        for bundle_path in (app_out, wk_out):
            if bundle_path.is_file():
                txt = bundle_path.read_text("utf-8", errors="ignore")
                for forbidden in ("__krDebug", "kr_web_debug_", "dev_dbg_req", "kr-dev-debug"):
                    if forbidden in txt:
                        raise RuntimeError(
                            f"Production bundle {bundle_path.name} leaked forbidden debug symbol '{forbidden}'!"
                        )
        print("[audit] Production JS bundles verified CLEAN (0 dev_debug_hooks symbols).")


if __name__ == "__main__":
    main()
