#!/usr/bin/env python3
"""Byte-for-byte TCP wire differential test: Wine Launcher.exe vs Rust kr-launcher."""
import os
import pty
import select
import socket
import struct
import subprocess
import threading
import time

ROOT_DIR = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
WINE = os.environ.get("KR_WINE", "wine")
WINESERVER = os.environ.get("KR_WINESERVER", os.path.join(os.path.dirname(WINE), "wineserver") if os.path.dirname(WINE) else "wineserver")
WINEPREFIX = os.environ.get("WINEPREFIX", os.path.expanduser("~/Library/Application Support/KartRider/prefix"))
GAME_DIR = os.environ.get("KR_GAME_DIR", ROOT_DIR)
RUST_BIN = os.environ.get("KR_LAUNCHER_BIN", os.path.join(ROOT_DIR, "target", "release", "kr-launcher"))

BLOCK_KEYS = [0x14b307c8, 0x8cbf12ac, 0x240397c1, 0xf3bd29c0]

def adler32_pkt(name: str) -> int:
    a, b = 0, 0
    for ch in name.encode():
        a = (a + ch) % 0xfff1
        b = (b + a) % 0xfff1
    return ((b << 16) | a) & 0xffffffff

def make_pkt(name: str, body: bytes = b"") -> bytes:
    return struct.pack("<I", adler32_pkt(name)) + body

def make_u16_str(s: str) -> bytes:
    u = s.encode("utf-16le")
    return struct.pack("<I", len(u) // 2) + u

def crypt_buf(data: bytearray, key: int, decrypt: bool) -> int:
    h = 0
    n_blk = len(data) // 16
    for i in range(n_blk):
        o = i * 16
        words = list(struct.unpack_from("<4I", data, o))
        if decrypt:
            plain = [(words[j] ^ key ^ BLOCK_KEYS[j]) & 0xffffffff for j in range(4)]
            struct.pack_into("<4I", data, o, *plain)
            h ^= plain[0] ^ plain[1] ^ plain[2] ^ plain[3]
        else:
            h ^= words[0] ^ words[1] ^ words[2] ^ words[3]
            enc = [(words[j] ^ key ^ BLOCK_KEYS[j]) & 0xffffffff for j in range(4)]
            struct.pack_into("<4I", data, o, *enc)
    rem = n_blk * 16
    if rem < len(data):
        mask = b"".join(struct.pack("<I", (key ^ k) & 0xffffffff) for k in BLOCK_KEYS)
        for i in range(len(data) - rem):
            b = data[rem + i]
            if decrypt:
                p = b ^ mask[i]
                data[rem + i] = p
                h ^= p << (i & 0x1f)
            else:
                data[rem + i] = b ^ mask[i]
                h ^= b << (i & 0x1f)
    return h & 0xffffffff

def advance_key(k: int) -> int:
    k = (k + 0x1473f19) & 0xffffffff
    return 1 if k == 0 else k

def encode_client_frame(payload: bytes, tx_key: int):
    buf = bytearray(payload)
    h = crypt_buf(buf, tx_key, decrypt=False)
    hdr = ((len(payload) + 4) ^ tx_key ^ 0xf834a608) & 0xffffffff
    ftr = (h ^ tx_key ^ 0xc9f84a90) & 0xffffffff
    return struct.pack("<I", hdr) + bytes(buf) + struct.pack("<I", ftr), advance_key(tx_key)

def recv_exact(sock, n):
    out = bytearray()
    while len(out) < n:
        c = sock.recv(n - len(out))
        if not c:
            raise EOFError("closed")
        out.extend(c)
    return bytes(out)

def recv_server_frames(sock, rx_key: int, count: int, timeout=0.6):
    frames = []
    sock.settimeout(timeout)
    while len(frames) < count:
        try:
            hdr = recv_exact(sock, 4)
        except (socket.timeout, TimeoutError, EOFError):
            break
        raw_hdr = struct.unpack("<I", hdr)[0]
        total_len = (raw_hdr ^ rx_key ^ 0xf834a608) & 0xffffffff
        body_and_ftr = recv_exact(sock, total_len)
        frames.append(hdr + body_and_ftr)
        rx_key = advance_key(rx_key)
    return frames, rx_key

def exercise_server():
    s = socket.create_connection(("127.0.0.1", 39312), timeout=3.0)
    hdr0 = recv_exact(s, 4)
    l0 = struct.unpack("<I", hdr0)[0]
    first_wire = hdr0 + recv_exact(s, l0)

    tx_key = 0x576f6899
    rx_key = 0x576f6899
    results = [("PcFirstMessage", [first_wire])]

    tests = [
        ("PqServerTime", make_pkt("PqServerTime"), 1),
        ("PqLogin", make_pkt("PqLogin"), 1),
        ("PqGetRiderInfo_self", make_pkt("PqGetRiderInfo", b"\x00"*8 + make_u16_str("跑跑永生o丶")), 1),
        ("PqGetRiderInfo_other", make_pkt("PqGetRiderInfo", b"\x00"*8 + make_u16_str("someone_else")), 1),
        ("ChRequestChStatic", make_pkt("ChRequestChStaticRequestPacket"), 1),
        ("PqChannelSwitch_2", make_pkt("PqChannelSwitch", b"\x02"), 1),
        ("PqChannelMovein", make_pkt("PqChannelMovein"), 1),
        ("PqGetRider", make_pkt("PqGetRider"), 300),
        ("PqKartSpec_L3_114", make_pkt("PqKartSpec", struct.pack("<Bh", 2, 114)), 1),
        ("PqStartTimeAttack_PRO_114_f0", make_pkt("PqStartTimeAttack", struct.pack("<BhIB", 5, 114, 0xdeadbeef, 0)), 1),
        ("PqStartTimeAttack_L2_114_f1", make_pkt("PqStartTimeAttack", struct.pack("<BhIB", 3, 114, 0x11223344, 1)), 1),
        ("SpReqBuyItem", make_pkt("SpReqBuyItemPacket"), 1),
        ("SpRqRemainTcCash", make_pkt("SpRqRemainTcCashPacket"), 1),
        ("RmRequestEmblems", make_pkt("RmRequestEmblemsPacket"), 1),
        ("SpRqQueryCoupon", make_pkt("SpRqQueryCoupon"), 1),
        ("PqStartRiderSchool", make_pkt("PqStartRiderSchool", b"\x01"), 1),
        ("PqPubCommand", make_pkt("PqPubCommandPacket"), 1),
        ("LoRqEventTempReward", make_pkt("LoRqEventTempRewardPacket"), 1),
    ]

    for label, payload, expected in tests:
        wire_req, tx_key = encode_client_frame(payload, tx_key)
        s.sendall(wire_req)
        frames, rx_key = recv_server_frames(s, rx_key, expected, timeout=0.5 if expected == 1 else 0.8)
        results.append((label, frames))
    s.close()
    return results

def run_wine_launcher():
    env = {**os.environ, "WINEPREFIX": WINEPREFIX, "WINEMSYNC": "1", "WINEDEBUG": "-all"}
    subprocess.run([WINESERVER, "-k"], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    time.sleep(0.5)
    m, sl = pty.openpty()
    os.set_blocking(m, False)
    stop = threading.Event()
    def drain():
        while not stop.is_set():
            r, _, _ = select.select([m], [], [], 0.1)
            if m in r:
                try:
                    if not os.read(m, 4096): break
                except OSError: break
    threading.Thread(target=drain, daemon=True).start()
    p = subprocess.Popen([WINE, os.path.join(GAME_DIR, "Launcher.exe")], cwd=GAME_DIR, env=env, stdin=sl, stdout=sl, stderr=subprocess.DEVNULL)
    os.close(sl)
    time.sleep(3.0)
    try:
        return exercise_server()
    finally:
        stop.set()
        p.terminate()
        subprocess.run([WINESERVER, "-k"], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try: os.close(m)
        except OSError: pass
        p.wait(timeout=5)

def run_rust_launcher():
    p = subprocess.Popen([RUST_BIN, "--game-dir", GAME_DIR, "--port", "39312"], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    for line in p.stdout:
        if "Load server IP" in line:
            break
    try:
        return exercise_server()
    finally:
        p.terminate()
        p.wait(timeout=5)

if __name__ == "__main__":
    wine_res = run_wine_launcher()
    time.sleep(0.6)
    rust_res = run_rust_launcher()
    mismatches = 0
    for (wl, wf), (rl, rf) in zip(wine_res, rust_res):
        assert wl == rl
        ok = (wf == rf)
        print(f"  {wl:30s}: frames wine={len(wf):3d} rust={len(rf):3d} exact_byte_match={ok}")
        if not ok:
            mismatches += 1
            for i in range(min(len(wf), len(rf))):
                if wf[i] != rf[i]:
                    print(f"    diff frame[{i}]: wine_len={len(wf[i])} rust_len={len(rf[i])}")
                    print(f"      wine[:40]={wf[i][:40].hex()}")
                    print(f"      rust[:40]={rf[i][:40].hex()}")
                    break
    assert mismatches == 0, f"FOUND {mismatches} BYTE MISMATCHES!"
    print("ALL_WIRE_FRAMES_BYTE_IDENTICAL=1")
