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


if __name__ == "__main__":
    main()
