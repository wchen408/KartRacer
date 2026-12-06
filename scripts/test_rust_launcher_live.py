#!/usr/bin/env python3
"""Verify unmodified kartrider.exe boots and races against native macOS Rust kr-launcher (zero Launcher.exe)."""
import os
import subprocess
import time

ROOT_DIR = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
WINE = os.environ.get("KR_WINE", "wine")
WINESERVER = os.environ.get("KR_WINESERVER", os.path.join(os.path.dirname(WINE), "wineserver") if os.path.dirname(WINE) else "wineserver")
WINEPREFIX = os.environ.get("WINEPREFIX", os.path.expanduser("~/Library/Application Support/KartRider/prefix"))
GAME_DIR = os.environ.get("KR_GAME_DIR", ROOT_DIR)
SHIM_PATH = os.environ.get("KR_WINE_SHIM", os.path.expanduser("~/Applications/KartRider.app/Contents/Resources/libkartrider_wine_shim.dylib"))
RUST_BIN = os.environ.get("KR_LAUNCHER_BIN", os.path.join(ROOT_DIR, "target", "release", "kr-launcher"))
TOOL = os.environ.get("KR_WINSHOT_TOOL", "winshot_tool")
OUT_IMG = os.environ.get("KR_OUT_IMG", os.path.join(ROOT_DIR, "re_evidence", "kr_launcher_live_town.png"))

def cleanup(env):
    subprocess.run([WINESERVER, "-k"], env={**env, "WINEDEBUG": "-all"}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    time.sleep(0.8)

def find_win():
    r = subprocess.run([TOOL, "bounds"], capture_output=True, text=True)
    for l in r.stdout.splitlines():
        if "PopKart" in l:
            p = l.split()
            return int(p[0]), int(p[1]), tuple(map(int, p[2:6]))
    return None

def click_rel(b, rx, ry):
    subprocess.run([TOOL, "click", str(b[0] + rx), str(b[1] + ry)], check=False)

def key_press(c):
    subprocess.run([TOOL, "key", str(c)], check=False)

def main():
    env = {
        **os.environ,
        "PATH": f"{os.path.dirname(WINE)}:/usr/bin:/bin:/usr/sbin:/sbin",
        "WINEPREFIX": WINEPREFIX,
        "WINEDLLOVERRIDES": "d3d9=b;d3dx9_27=n;winemenubuilder.exe=d",
        "WINEMSYNC": "1",
        "DISPLAY": ":0",
    }
    cleanup(env)

    srv = subprocess.Popen([RUST_BIN, "--game-dir", GAME_DIR, "--port", "39312", "--verbose"],
                           stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    for line in srv.stdout:
        print("[kr-launcher]", line.rstrip(), flush=True)
        if "Load server IP" in line:
            break
    def drain_srv():
        for line in srv.stdout:
            print("[kr-launcher]", line.rstrip(), flush=True)
    import threading
    threading.Thread(target=drain_srv, daemon=True).start()

    t0 = time.monotonic()
    g_env = {**env, "WINEDEBUG": "+relay", "DYLD_INSERT_LIBRARIES": SHIM_PATH, "KARTRIDER_SHIM_STATS": "1"}
    g = subprocess.Popen([WINE, os.path.join(GAME_DIR, "kartrider.exe"), "-profile:launcher"],
                         cwd=GAME_DIR, env=g_env, stdin=subprocess.DEVNULL,
                         stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True, errors="replace")

    import threading
    def drain_g():
        for line in g.stderr:
            if "[SHIM" in line or "err:" in line:
                print(f"[client] {line.rstrip()}", flush=True)
    threading.Thread(target=drain_g, daemon=True).start()

    try:
        win = None
        while time.monotonic() - t0 < 45.0:
            win = find_win()
            if win:
                break
            time.sleep(0.25)
        assert win is not None, "PopKart Client did not appear!"
        wid, pid, b = win
        print(f"[{time.monotonic()-t0:.2f}s] PopKart Client appeared wid={wid} pid={pid} against Rust kr-launcher!", flush=True)

        time.sleep(38.0)
        subprocess.run([
            "osascript", "-e",
            f'tell application "System Events" to set frontmost of (first process whose unix id is {pid}) to true'
        ], check=False)
        subprocess.run([TOOL, "act", str(pid)], check=False)
        time.sleep(1.0)
        click_rel(b, 400, 480)
        time.sleep(0.8)
        key_press(36)
        time.sleep(0.8)
        key_press(36)
        time.sleep(1.5)
        click_rel(b, 304, 118)  # Single Play
        time.sleep(2.2)
        click_rel(b, 380, 220)  # Time Attack
        time.sleep(2.5)
        for _ in range(8):
            click_rel(b, 452, 548)
            time.sleep(0.35)
        time.sleep(1.0)
        click_rel(b, 538, 415)  # 城镇高速公路
        time.sleep(2.5)
        click_rel(b, 56, 115)   # Start
        time.sleep(7.0)
        subprocess.run([TOOL, "shot", str(wid), OUT_IMG], check=False)
        print("Saved live screenshot:", OUT_IMG, flush=True)
    finally:
        cleanup(env)
        srv.terminate()
        srv.wait(timeout=5)

if __name__ == "__main__":
    main()
