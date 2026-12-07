#!/usr/bin/env python3
"""Serves the KartRider WebAssembly web UI (`web/`) and game `.rho` packs (`/data/*`)."""

import argparse
import functools
import mimetypes
import os
import posixpath
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import unquote

mimetypes.add_type("application/wasm", ".wasm")
mimetypes.add_type("application/javascript", ".js")
mimetypes.add_type("application/javascript", ".mjs")


class KartRiderWebHandler(SimpleHTTPRequestHandler):
    def __init__(self, *args, web_dir: str, data_dir: str, **kwargs):
        self.web_dir = os.path.abspath(web_dir)
        self.data_dir = os.path.abspath(data_dir)
        self.extra_data_dir = os.path.join(os.path.dirname(self.data_dir), "data_p3587")
        super().__init__(*args, directory=self.web_dir, **kwargs)

    def end_headers(self):
        self.send_header("Cross-Origin-Opener-Policy", "same-origin")
        self.send_header("Cross-Origin-Embedder-Policy", "require-corp")
        self.send_header("Access-Control-Allow-Origin", "*")
        if self.path.startswith("/data/"):
            self.send_header("Cache-Control", "public, max-age=604800")
        else:
            self.send_header("Cache-Control", "no-cache")
        super().end_headers()

    def translate_path(self, path: str) -> str:
        clean = unquote(path.split("?", 1)[0].split("#", 1)[0])
        if clean.startswith("/data/"):
            rel = posixpath.normpath(clean[len("/data/"):]).lstrip("/")
            parts = [p for p in rel.split("/") if p and p not in (".", "..")]
            primary = os.path.join(self.data_dir, *parts)
            if os.path.isfile(primary) or not os.path.isdir(self.extra_data_dir):
                return primary
            return os.path.join(self.extra_data_dir, *parts)
        rel = posixpath.normpath(clean).lstrip("/")
        if not rel or rel == ".":
            rel = "index.html"
        parts = [p for p in rel.split("/") if p and p not in (".", "..")]
        return os.path.join(self.web_dir, *parts)

    def guess_type(self, path: str) -> str:
        if path.endswith(".wasm"):
            return "application/wasm"
        if path.endswith(".js") or path.endswith(".mjs"):
            return "application/javascript; charset=utf-8"
        if path.endswith(".rho") or path.endswith(".krp") or path.endswith(".pk"):
            return "application/octet-stream"
        return super().guess_type(path)


class ReusableThreadingHTTPServer(ThreadingHTTPServer):
    allow_reuse_address = True


def main() -> None:
    root = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
    default_data = os.environ.get("KR_DATA_DIR", os.path.join(root, "assets", "packs"))
    parser = argparse.ArgumentParser(description="Serve KartRider WebAssembly client")
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=8080)
    parser.add_argument("--web-dir", default=os.path.join(root, "web"))
    parser.add_argument("--data-dir", default=default_data)
    args = parser.parse_args()

    if not os.path.isfile(os.path.join(args.data_dir, "aaa.pk")):
        raise SystemExit(f"missing KartRider data directory (no aaa.pk): {args.data_dir}")

    handler = functools.partial(
        KartRiderWebHandler,
        web_dir=args.web_dir,
        data_dir=args.data_dir,
    )
    server = ReusableThreadingHTTPServer((args.host, args.port), handler)
    print(f"KartRider WebAssembly server listening at http://{args.host}:{args.port}/")
    print(f"  web dir : {os.path.abspath(args.web_dir)}")
    print(f"  data dir: {os.path.abspath(args.data_dir)}")
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        print("\nStopping server.")


if __name__ == "__main__":
    main()
