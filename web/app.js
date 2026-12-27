import init, {
  __KR_MEM_KEY,
  KrWebVfs,
  kr_web_apply_leaderboard_json,
  kr_web_apply_profile_json,
  kr_web_audio_bgm_active,
  kr_web_audio_out_l_ptr,
  kr_web_audio_out_r_ptr,
  kr_web_audio_voice_count,
  kr_web_bind_host,
  kr_web_mix_audio,
  kr_web_mix_audio_into_buf,
  kr_web_on_blur,
  kr_web_on_display_change,
  kr_web_on_key,
  kr_web_on_pointer_button,
  kr_web_on_pointer_move,
  kr_web_on_resize,
  kr_web_perf_snapshot,
  kr_web_return_to_lobby,
  kr_web_room_connect,
  kr_web_room_disconnect,
  kr_web_room_ping_clock,
  kr_web_room_sync_stats,
  kr_web_send_chat,
  kr_web_set_aniso,
  kr_web_set_offscreen_compose,
  kr_web_set_campaign_open,
  kr_web_set_chat_focused,
  kr_web_set_diag_raf_hook,
  kr_web_set_graphics_prefs,
  kr_web_set_host_os,
  kr_web_set_lang,
  kr_web_set_msaa,
  kr_web_set_room_modal_fields,
  kr_web_shop_error,
  kr_web_start_mission,
  kr_web_submit_room_modal,
  kr_web_cancel_room_modal,
} from "./pkg/kr_web.js?v=20261220-obf90";
import { initCampaignUi } from "./campaign.js?v=20261220-obf90";
import { i18n } from "./i18n.js?v=20261220-obf90";

// Bump this (and the matching ?v= strings in index.html / campaign.js / engine-worker.js)
// whenever client assets change: static assets are served Cache-Control: immutable.
const BUILD_VERSION = "20261220-obf90";
const GRAPHICS_STORAGE_KEY = "kr_graphics_prefs_v1";

function loadGraphicsPrefs() {
  try {
    const raw = localStorage.getItem(GRAPHICS_STORAGE_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed === "object" ? parsed : null;
  } catch (_) {
    return null;
  }
}

function saveGraphicsPrefs(prefs) {
  if (!prefs || typeof prefs !== "object") return;
  try {
    localStorage.setItem(GRAPHICS_STORAGE_KEY, JSON.stringify(prefs));
  } catch (_) {}
}

const initParams = new URLSearchParams(window.location.search);
const savedGraphicsPrefs = loadGraphicsPrefs();
const DEFAULT_DRIFT_KEY = "ShiftLeft";
const DEFAULT_ITEM_KEY = "ControlLeft";
let controlBindings = {
  driftKey:
    typeof savedGraphicsPrefs?.driftKey === "string" && savedGraphicsPrefs.driftKey
      ? savedGraphicsPrefs.driftKey
      : DEFAULT_DRIFT_KEY,
  itemKey:
    typeof savedGraphicsPrefs?.itemKey === "string" && savedGraphicsPrefs.itemKey
      ? savedGraphicsPrefs.itemKey
      : DEFAULT_ITEM_KEY,
};
if (controlBindings.driftKey === controlBindings.itemKey) {
  controlBindings = { driftKey: DEFAULT_DRIFT_KEY, itemKey: DEFAULT_ITEM_KEY };
}
function isShiftCode(c) {
  return c === "ShiftLeft" || c === "ShiftRight";
}
function isCtrlCode(c) {
  return c === "ControlLeft" || c === "ControlRight";
}
function isMetaCode(c) {
  return c === "MetaLeft" || c === "MetaRight";
}
function resolveRacingSabBit(code) {
  if (!code) return undefined;
  if (code === controlBindings.driftKey) return 8;
  if (code === controlBindings.itemKey) return 11;
  if (controlBindings.driftKey === DEFAULT_DRIFT_KEY && code === "ShiftRight") return 9;
  if (controlBindings.itemKey === DEFAULT_ITEM_KEY && code === "ControlRight") return 12;
  if (isShiftCode(code) || isCtrlCode(code)) return undefined;
  return SAB_KEY_BITS[code];
}
function codeForSabBit(bit) {
  if (bit === 8) return controlBindings.driftKey;
  if (bit === 11) return controlBindings.itemKey;
  return SAB_BIT_TO_CODE[bit];
}
const diagEnabled = (() => {
  if (initParams.has("diag")) {
    const raw = (initParams.get("diag") || "").trim().toLowerCase();
    return raw === "1" || raw === "true" || raw === "on";
  }
  return Boolean(savedGraphicsPrefs?.diagOverlay);
})();
const effectiveWorkerPref = (() => {
  const raw = (initParams.get("worker") || "").trim().toLowerCase();
  if (raw === "1" || raw === "worker" || raw === "on" || raw === "true") return "worker";
  if (raw === "0" || raw === "main" || raw === "off" || raw === "false") return "main";
  if (
    savedGraphicsPrefs?.workerMode === "worker" ||
    savedGraphicsPrefs?.workerMode === "main"
  ) {
    return savedGraphicsPrefs.workerMode;
  }
  return "auto";
})();
const canUseOffscreenWorker =
  effectiveWorkerPref !== "main" &&
  typeof Worker === "function" &&
  typeof OffscreenCanvas === "function" &&
  typeof HTMLCanvasElement !== "undefined" &&
  typeof HTMLCanvasElement.prototype.transferControlToOffscreen === "function" &&
  typeof SharedArrayBuffer !== "undefined" &&
  Boolean(self.crossOriginIsolated) &&
  (Boolean(navigator.gpu) || effectiveWorkerPref === "worker");
const RACE_TRANSITION_ARTS = [
  `./assets/race-load-1.jpg?v=${BUILD_VERSION}`,
  `./assets/race-load-2.jpg?v=${BUILD_VERSION}`,
];
const CACHE_NAME = "kartrider-rho-v4";
const TOKEN_STORAGE_KEY = "kr_session_token";
const textEnc = new TextEncoder();

let currentLang = i18n.getLang();

function wasmMemory() {
  return wasmExports ? wasmExports[__KR_MEM_KEY] || wasmExports.memory : null;
}

function bytesToHex(u8) {
  let s = "";
  for (let i = 0; i < u8.length; i++) {
    s += u8[i].toString(16).padStart(2, "0");
  }
  return s;
}

function randomBytes(n) {
  const u8 = new Uint8Array(n);
  crypto.getRandomValues(u8);
  return u8;
}

function bytesToBase64(u8) {
  let s = "";
  for (let i = 0; i < u8.length; i++) {
    s += String.fromCharCode(u8[i]);
  }
  return btoa(s);
}

function concatBytes(...parts) {
  let total = 0;
  for (const p of parts) total += p.length;
  const out = new Uint8Array(total);
  let off = 0;
  for (const p of parts) {
    out.set(p, off);
    off += p.length;
  }
  return out;
}

// Compact RFC 6234 SHA-256 (works identically on HTTPS and plain-HTTP LAN).
const SHA256_K = new Uint32Array([
  0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
  0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
  0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
  0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
  0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
  0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
  0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
  0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
]);

function sha256Sync(data) {
  const len = data.length;
  const bitLenHi = Math.floor(len / 0x20000000);
  const bitLenLo = (len << 3) >>> 0;
  const paddedLen = ((len + 9 + 63) & ~63);
  const buf = new Uint8Array(paddedLen);
  buf.set(data);
  buf[len] = 0x80;
  const dv = new DataView(buf.buffer);
  dv.setUint32(paddedLen - 8, bitLenHi, false);
  dv.setUint32(paddedLen - 4, bitLenLo, false);

  let h0 = 0x6a09e667, h1 = 0xbb67ae85, h2 = 0x3c6ef372, h3 = 0xa54ff53a;
  let h4 = 0x510e527f, h5 = 0x9b05688c, h6 = 0x1f83d9ab, h7 = 0x5be0cd19;
  const w = new Uint32Array(64);

  for (let off = 0; off < paddedLen; off += 64) {
    for (let i = 0; i < 16; i++) w[i] = dv.getUint32(off + i * 4, false);
    for (let i = 16; i < 64; i++) {
      const s0 = ((w[i - 15] >>> 7) | (w[i - 15] << 25)) ^ ((w[i - 15] >>> 18) | (w[i - 15] << 14)) ^ (w[i - 15] >>> 3);
      const s1 = ((w[i - 2] >>> 17) | (w[i - 2] << 15)) ^ ((w[i - 2] >>> 19) | (w[i - 2] << 13)) ^ (w[i - 2] >>> 10);
      w[i] = (w[i - 16] + s0 + w[i - 7] + s1) >>> 0;
    }
    let a = h0, b = h1, c = h2, d = h3, e = h4, f = h5, g = h6, h = h7;
    for (let i = 0; i < 64; i++) {
      const S1 = ((e >>> 6) | (e << 26)) ^ ((e >>> 11) | (e << 21)) ^ ((e >>> 25) | (e << 7));
      const ch = (e & f) ^ (~e & g);
      const t1 = (h + S1 + ch + SHA256_K[i] + w[i]) >>> 0;
      const S0 = ((a >>> 2) | (a << 30)) ^ ((a >>> 13) | (a << 19)) ^ ((a >>> 22) | (a << 10));
      const maj = (a & b) ^ (a & c) ^ (b & c);
      const t2 = (S0 + maj) >>> 0;
      h = g; g = f; f = e; e = (d + t1) >>> 0;
      d = c; c = b; b = a; a = (t1 + t2) >>> 0;
    }
    h0 = (h0 + a) >>> 0; h1 = (h1 + b) >>> 0; h2 = (h2 + c) >>> 0; h3 = (h3 + d) >>> 0;
    h4 = (h4 + e) >>> 0; h5 = (h5 + f) >>> 0; h6 = (h6 + g) >>> 0; h7 = (h7 + h) >>> 0;
  }
  const out = new Uint8Array(32);
  const odv = new DataView(out.buffer);
  odv.setUint32(0, h0, false); odv.setUint32(4, h1, false);
  odv.setUint32(8, h2, false); odv.setUint32(12, h3, false);
  odv.setUint32(16, h4, false); odv.setUint32(20, h5, false);
  odv.setUint32(24, h6, false); odv.setUint32(28, h7, false);
  return out;
}

// Fast RFC 8439 ChaCha20 in-place stream XOR (used for pack unmasking & LAN fallback).
function chacha20Xor(key32, nonce12, counter, data) {
  const kdv = new DataView(key32.buffer, key32.byteOffset, 32);
  const ndv = new DataView(nonce12.buffer, nonce12.byteOffset, 12);
  const st = new Uint32Array(16);
  st[0] = 0x61707865; st[1] = 0x3320646e; st[2] = 0x79622d32; st[3] = 0x6b206574;
  for (let i = 0; i < 8; i++) st[4 + i] = kdv.getUint32(i * 4, true);
  st[12] = counter >>> 0;
  for (let i = 0; i < 3; i++) st[13 + i] = ndv.getUint32(i * 4, true);

  const w = new Uint32Array(16);
  const ks = new Uint8Array(64);
  const ksdv = new DataView(ks.buffer);
  for (let off = 0; off < data.length; off += 64) {
    w.set(st);
    for (let r = 0; r < 10; r++) {
      // Column rounds
      w[0] = (w[0] + w[4]) >>> 0; w[12] ^= w[0]; w[12] = (w[12] << 16) | (w[12] >>> 16);
      w[8] = (w[8] + w[12]) >>> 0; w[4] ^= w[8]; w[4] = (w[4] << 12) | (w[4] >>> 20);
      w[0] = (w[0] + w[4]) >>> 0; w[12] ^= w[0]; w[12] = (w[12] << 8) | (w[12] >>> 24);
      w[8] = (w[8] + w[12]) >>> 0; w[4] ^= w[8]; w[4] = (w[4] << 7) | (w[4] >>> 25);

      w[1] = (w[1] + w[5]) >>> 0; w[13] ^= w[1]; w[13] = (w[13] << 16) | (w[13] >>> 16);
      w[9] = (w[9] + w[13]) >>> 0; w[5] ^= w[9]; w[5] = (w[5] << 12) | (w[5] >>> 20);
      w[1] = (w[1] + w[5]) >>> 0; w[13] ^= w[1]; w[13] = (w[13] << 8) | (w[13] >>> 24);
      w[9] = (w[9] + w[13]) >>> 0; w[5] ^= w[9]; w[5] = (w[5] << 7) | (w[5] >>> 25);

      w[2] = (w[2] + w[6]) >>> 0; w[14] ^= w[2]; w[14] = (w[14] << 16) | (w[14] >>> 16);
      w[10] = (w[10] + w[14]) >>> 0; w[6] ^= w[10]; w[6] = (w[6] << 12) | (w[6] >>> 20);
      w[2] = (w[2] + w[6]) >>> 0; w[14] ^= w[2]; w[14] = (w[14] << 8) | (w[14] >>> 24);
      w[10] = (w[10] + w[14]) >>> 0; w[6] ^= w[10]; w[6] = (w[6] << 7) | (w[6] >>> 25);

      w[3] = (w[3] + w[7]) >>> 0; w[15] ^= w[3]; w[15] = (w[15] << 16) | (w[15] >>> 16);
      w[11] = (w[11] + w[15]) >>> 0; w[7] ^= w[11]; w[7] = (w[7] << 12) | (w[7] >>> 20);
      w[3] = (w[3] + w[7]) >>> 0; w[15] ^= w[3]; w[15] = (w[15] << 8) | (w[15] >>> 24);
      w[11] = (w[11] + w[15]) >>> 0; w[7] ^= w[11]; w[7] = (w[7] << 7) | (w[7] >>> 25);

      // Diagonal rounds
      w[0] = (w[0] + w[5]) >>> 0; w[15] ^= w[0]; w[15] = (w[15] << 16) | (w[15] >>> 16);
      w[10] = (w[10] + w[15]) >>> 0; w[5] ^= w[10]; w[5] = (w[5] << 12) | (w[5] >>> 20);
      w[0] = (w[0] + w[5]) >>> 0; w[15] ^= w[0]; w[15] = (w[15] << 8) | (w[15] >>> 24);
      w[10] = (w[10] + w[15]) >>> 0; w[5] ^= w[10]; w[5] = (w[5] << 7) | (w[5] >>> 25);

      w[1] = (w[1] + w[6]) >>> 0; w[12] ^= w[1]; w[12] = (w[12] << 16) | (w[12] >>> 16);
      w[11] = (w[11] + w[12]) >>> 0; w[6] ^= w[11]; w[6] = (w[6] << 12) | (w[6] >>> 20);
      w[1] = (w[1] + w[6]) >>> 0; w[12] ^= w[1]; w[12] = (w[12] << 8) | (w[12] >>> 24);
      w[11] = (w[11] + w[12]) >>> 0; w[6] ^= w[11]; w[6] = (w[6] << 7) | (w[6] >>> 25);

      w[2] = (w[2] + w[7]) >>> 0; w[13] ^= w[2]; w[13] = (w[13] << 16) | (w[13] >>> 16);
      w[8] = (w[8] + w[13]) >>> 0; w[7] ^= w[8]; w[7] = (w[7] << 12) | (w[7] >>> 20);
      w[2] = (w[2] + w[7]) >>> 0; w[13] ^= w[2]; w[13] = (w[13] << 8) | (w[13] >>> 24);
      w[8] = (w[8] + w[13]) >>> 0; w[7] ^= w[8]; w[7] = (w[7] << 7) | (w[7] >>> 25);

      w[3] = (w[3] + w[4]) >>> 0; w[14] ^= w[3]; w[14] = (w[14] << 16) | (w[14] >>> 16);
      w[9] = (w[9] + w[14]) >>> 0; w[4] ^= w[9]; w[4] = (w[4] << 12) | (w[4] >>> 20);
      w[3] = (w[3] + w[4]) >>> 0; w[14] ^= w[3]; w[14] = (w[14] << 8) | (w[14] >>> 24);
      w[9] = (w[9] + w[14]) >>> 0; w[4] ^= w[9]; w[4] = (w[4] << 7) | (w[4] >>> 25);
    }
    for (let i = 0; i < 16; i++) ksdv.setUint32(i * 4, (w[i] + st[i]) >>> 0, true);
    st[12] = (st[12] + 1) >>> 0;
    const end = Math.min(64, data.length - off);
    for (let i = 0; i < end; i++) data[off + i] ^= ks[i];
  }
}

async function inflateRawBytes(compressedU8) {
  const ds = new DecompressionStream("deflate-raw");
  const stream = new Response(compressedU8).body.pipeThrough(ds);
  return new Uint8Array(await new Response(stream).arrayBuffer());
}

async function fetchDecryptedEngineBytes() {
  const tResp = await fetch("/api/boot/ticket", {
    method: "POST",
    headers: authHeaders(),
  });
  if (!tResp.ok) {
    throw new Error(tResp.status === 401 ? "Session expired. Please sign in again." : `Connection error (${tResp.status})`);
  }
  const { tid, sn } = await tResp.json();
  const cn = bytesToHex(randomBytes(16));

  let plainZ;
  if (window.crypto && window.crypto.subtle) {
    const kp = await crypto.subtle.generateKey(
      { name: "ECDH", namedCurve: "P-256" },
      false,
      ["deriveBits"],
    );
    const cpkRaw = new Uint8Array(await crypto.subtle.exportKey("raw", kp.publicKey));
    const eResp = await fetch("/api/boot/engine", {
      method: "POST",
      headers: authHeaders({ "Content-Type": "application/json" }),
      body: JSON.stringify({ tid, cn, cpk: bytesToBase64(cpkRaw) }),
    });
    if (!eResp.ok) {
      throw new Error(`Connection error (${eResp.status})`);
    }
    const blob = new Uint8Array(await eResp.arrayBuffer());
    if (blob.length < 98 || blob[0] !== 0x4b || blob[1] !== 0x52 || blob[2] !== 0x57 || blob[3] !== 0x31) {
      throw new Error("Unable to load game data.");
    }
    const qs = blob.subarray(4, 69);
    const iv = blob.subarray(69, 81);
    const ct = blob.subarray(81);
    const serverPub = await crypto.subtle.importKey(
      "raw",
      qs,
      { name: "ECDH", namedCurve: "P-256" },
      false,
      [],
    );
    const shared = new Uint8Array(
      await crypto.subtle.deriveBits({ name: "ECDH", public: serverPub }, kp.privateKey, 256),
    );
    const aadBytes = textEnc.encode(`${tid}|${cn}|${sn}`);
    const keyMaterial = concatBytes(shared, textEnc.encode("kr-ecdh-v1|"), aadBytes);
    const keyHash = await crypto.subtle.digest("SHA-256", keyMaterial);
    shared.fill(0);
    keyMaterial.fill(0);
    const aesKey = await crypto.subtle.importKey("raw", keyHash, "AES-GCM", false, ["decrypt"]);
    plainZ = new Uint8Array(
      await crypto.subtle.decrypt({ name: "AES-GCM", iv, additionalData: aadBytes }, aesKey, ct),
    );
    blob.fill(0);
  } else {
    const eResp = await fetch("/api/boot/engine", {
      method: "POST",
      headers: authHeaders({ "Content-Type": "application/json" }),
      body: JSON.stringify({ tid, cn }),
    });
    if (!eResp.ok) {
      throw new Error(`Connection error (${eResp.status})`);
    }
    const blob = new Uint8Array(await eResp.arrayBuffer());
    if (blob.length < 49 || blob[0] !== 0x4b || blob[1] !== 0x52 || blob[2] !== 0x57 || blob[3] !== 0x32) {
      throw new Error("Unable to load game data.");
    }
    const seed = blob.subarray(4, 36);
    const iv = blob.subarray(36, 48);
    plainZ = blob.slice(48);
    const key = sha256Sync(
      concatBytes(seed, textEnc.encode(`kr-lan-v1|${sessionToken}|${tid}|${cn}|${sn}`)),
    );
    chacha20Xor(key, iv, 1, plainZ);
    key.fill(0);
    blob.fill(0);
  }

  const wasmBytes = await inflateRawBytes(plainZ);
  plainZ.fill(0);
  return wasmBytes;
}

// Stage-1 slim boot packs (cached forever in CacheStorage).
// Individual track packs AND non-equipped character packs lazy-load strictly on demand!
const CORE_PACKS = [
  "etc.rho",
  "track_common.rho",
  "effect.rho",
  "item.rho",
  "theme_common.rho",
  "zeta_cn_ppl.rho",
  "kart.rho",
  "stage_common.rho",
  "stage_gameReady.rho",
  "stage_lobby.rho",
  "stage_garage.rho",
  "stage_speedIndiGame.rho",
  "stage_speedTeamGame.rho",
  "stage_itemIndiGame.rho",
  "stage_itemTeamGame.rho",
  "stage_timeAttack.rho",
  "gui_.rho",
  "gui_3rdLap.rho",
  "gui_emoticon.rho",
  "gui_font.rho",
  "gui_frame.rho",
  "gui_tachometer.rho",
  "gui_windowTemplate.rho",
  "gui_winmation.rho",
  "character_common.rho",
  "character_dao.rho",
  "sound_bgm_main.rho",
  "sound_fx_kart.rho",
  "sound_fx_item.rho",
  "sound_fx_road.rho",
  "sound_fx_interface.rho",
  "sound_fx_etc.rho",
  "sound_fx_scene.rho",
  "sound_fx_surround.rho",
];

const ui = {
  canvasFrame: document.getElementById("canvas-frame"),
  canvas: document.getElementById("kartrider-canvas"),
  roomNameLabels: document.getElementById("room-name-labels"),
  roomModalName: document.getElementById("room-modal-name"),
  roomModalPass: document.getElementById("room-modal-pass"),
  roomChatInput: document.getElementById("room-chat-input"),
  roomChatBubbles: document.getElementById("room-chat-bubbles"),
  loginGate: document.getElementById("login-gate"),
  loginForm: document.getElementById("login-form"),
  loginLblUser: document.getElementById("login-lbl-user"),
  loginLblPass: document.getElementById("login-lbl-pass"),
  loginUsername: document.getElementById("login-username"),
  loginPassword: document.getElementById("login-password"),
  loginError: document.getElementById("login-error"),
  loginSubmit: document.getElementById("login-submit"),
  loginProgress: document.getElementById("login-progress"),
  langRadioZh: document.getElementById("lang-radio-zh"),
  langRadioEn: document.getElementById("lang-radio-en"),
  statusLine: document.getElementById("status-line"),
  progressFill: document.getElementById("progress-fill"),
  raceTransition: document.getElementById("race-transition"),
  raceTransitionImg: document.getElementById("race-transition-img"),
  raceTransitionTrack: document.getElementById("race-transition-track"),
  raceTransitionMode: document.getElementById("race-transition-mode"),
  raceTransitionDockTitle: document.getElementById("race-transition-dock-title"),
  raceTransitionPct: document.getElementById("race-transition-pct"),
  raceTransitionFill: document.getElementById("race-transition-fill"),
  raceTransitionStep: document.getElementById("race-transition-step"),
  perfBanner: document.getElementById("perf-banner"),
  perfBannerText: document.getElementById("perf-banner-text"),
  perfBannerClose: document.getElementById("perf-banner-close"),
  toast: document.getElementById("toast"),
};

const PERF_HINT_STORAGE_KEY = "kr_perf_hint_dismissed";
let perfHintDismissed = false;
try {
  perfHintDismissed = sessionStorage.getItem(PERF_HINT_STORAGE_KEY) === "1";
} catch (_) {}
let perfHintShownReason = null;
let perfHintAutoHideTimer = null;
let perfHintWebglTimer = null;
let perfReadyAtMs = 0;
let perfConsecutiveSlowWindows = 0;
let mtGpuHealthStopped = perfHintDismissed;
let mtGpuProbeInFlight = false;
let mtGpuHealthSamples = [];
let mtGpuHealthTimer = null;

function applyLanguageToDom() {
  const code = i18n.getLang();
  const cjk = i18n.isCjk(code);
  document.documentElement.lang = code;
  document.title = i18n.t("web.doc_title");
  if (ui.langRadioZh) ui.langRadioZh.checked = cjk;
  if (ui.langRadioEn) ui.langRadioEn.checked = !cjk;
  if (ui.loginLblUser) ui.loginLblUser.textContent = i18n.t("web.login.user_label");
  if (ui.loginUsername) ui.loginUsername.placeholder = i18n.t("web.login.user_placeholder");
  if (ui.loginLblPass) ui.loginLblPass.textContent = i18n.t("web.login.pass_label");
  if (ui.loginPassword) ui.loginPassword.placeholder = i18n.t("web.login.pass_placeholder");
  if (ui.loginSubmit) ui.loginSubmit.textContent = i18n.t("web.login.submit");
  if (ui.roomChatInput) ui.roomChatInput.placeholder = i18n.t("web.chat.placeholder");
  if (ui.statusLine && ui.loginProgress?.classList.contains("hidden")) {
    ui.statusLine.textContent = i18n.t("web.connecting");
  }
  if (ui.raceTransitionDockTitle) {
    ui.raceTransitionDockTitle.textContent = i18n.t("web.race_transition.loading");
  }
  if (ui.raceTransitionMode && ui.raceTransition?.classList.contains("hidden")) {
    ui.raceTransitionMode.textContent = i18n.t("ui.mode.speed_indi");
  }
  if (ui.raceTransitionStep && ui.raceTransition?.classList.contains("hidden")) {
    ui.raceTransitionStep.textContent = i18n.t("web.step.preparing");
  }
  refreshPerfBannerLocale();
}

async function setLanguage(lang, syncEngine = true) {
  currentLang = await i18n.setLang(lang);
  applyLanguageToDom();
  if (syncEngine && isEngineReady()) {
    try {
      engSetLang(currentLang);
    } catch (_) {}
  }
  campaignUi?.setLang?.(currentLang);
}

for (const radio of [ui.langRadioZh, ui.langRadioEn]) {
  if (radio) {
    radio.addEventListener("change", () => {
      if (radio.checked) {
        setLanguage(radio.value);
      }
    });
  }
}
applyLanguageToDom();
i18n.load(currentLang).then(() => applyLanguageToDom());

// Persistent decoded image cache so HD race loading illustrations stay raster-decoded in memory
// and paint instantaneously on frame 0 without re-fetching or stalling during 3D track streaming.
const decodedImageCache = new Map();

function preloadDecodedImage(src) {
  if (!src) return Promise.resolve();
  const cached = decodedImageCache.get(src);
  if (cached) return cached.promise;
  const img = new Image();
  img.decoding = "async";
  img.src = src;
  const promise = (
    typeof img.decode === "function"
      ? img.decode().catch(() => {})
      : new Promise((resolve) => {
          if (img.complete) resolve();
          else {
            img.onload = () => resolve();
            img.onerror = () => resolve();
          }
        })
  ).then(() => {
    entry.ready = true;
  });
  const entry = { img, ready: false, promise };
  decodedImageCache.set(src, entry);
  return promise;
}

function pickRaceTransitionArtIndex(trackId, fallbackArtIdx = 0) {
  const low = String(trackId || "")
    .trim()
    .toLowerCase();
  const prefix = low.split("_")[0] || "";
  if (
    prefix === "desert" ||
    prefix === "mine" ||
    prefix === "factory" ||
    prefix === "northeu" ||
    prefix === "china" ||
    prefix === "gold" ||
    prefix === "moonhill" ||
    prefix === "tomb" ||
    prefix === "pirate" ||
    prefix === "castle" ||
    prefix === "camelot" ||
    prefix === "jurassic" ||
    prefix === "wkc" ||
    prefix === "olympus" ||
    prefix === "abyss" ||
    prefix === "sword"
  ) {
    return 1;
  }
  if (
    prefix === "village" ||
    prefix === "forest" ||
    prefix === "ice" ||
    prefix === "fairy" ||
    prefix === "beach" ||
    prefix === "nemo" ||
    prefix === "mabi" ||
    prefix === "maple" ||
    prefix === "world" ||
    prefix === "korea" ||
    prefix === "brodi" ||
    prefix === "mechanic"
  ) {
    return 0;
  }
  return Math.abs(Number(fallbackArtIdx || 0)) % RACE_TRANSITION_ARTS.length;
}

function preloadRaceArtForTrack(trackId, fallbackArtIdx = 0) {
  const artIdx = pickRaceTransitionArtIndex(trackId, fallbackArtIdx);
  const artSrc = RACE_TRANSITION_ARTS[artIdx];
  preloadDecodedImage(artSrc).then(() => {
    // Pre-stage the hidden <img> element to the selected track's loading illustration so the
    // compositor already holds the decoded bitmap BEFORE Start is clicked!
    if (
      ui.raceTransition &&
      ui.raceTransition.classList.contains("hidden") &&
      ui.raceTransitionImg &&
      ui.raceTransitionImg.dataset.art !== String(artIdx)
    ) {
      ui.raceTransitionImg.dataset.art = String(artIdx);
      ui.raceTransitionImg.src = artSrc;
      if (typeof ui.raceTransitionImg.decode === "function") {
        ui.raceTransitionImg.decode().catch(() => {});
      }
    }
  });
}

function warmAllRaceTransitionArtsIdle() {
  const warm = () => {
    for (const src of RACE_TRANSITION_ARTS) {
      preloadDecodedImage(src);
    }
  };
  if (typeof window.requestIdleCallback === "function") {
    window.requestIdleCallback(warm, { timeout: 1500 });
  } else {
    setTimeout(warm, 350);
  }
}

// Unique per-tab session claim ID (kept strictly in memory so two tabs in the same browser
// always have distinct claim IDs and closing a blocked 2nd tab can never drop Tab 1's session).
const TAB_CLAIM_ID = (() => {
  const bytes = new Uint8Array(16);
  if (window.crypto && window.crypto.getRandomValues) {
    window.crypto.getRandomValues(bytes);
  } else {
    for (let i = 0; i < bytes.length; i++) {
      bytes[i] = Math.floor(Math.random() * 256);
    }
  }
  return Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
})();

let wasmReady = false;
let wasmExports = null;
let engineWorker = null;
let workerActive = false;
let workerWasmReady = false;
let workerFallbackForced = false;
let inputSab = null;
let inputSabI32 = null;
let inputSabMask = 0;
let inputSabSteerDir = 0;
let inputSabWriteIdx = 0;
let inputSabMetaDown = false;
// Per-bit `performance.now()` timestamp of the most recent physical press, preventing stale macOS
// `NSEventTypeFlagsChanged` snapshots from prematurely releasing a key pressed <40 ms earlier.
const inputSabLastDownMs = new Float64Array(16);
const MODIFIER_RECONCILE_GRACE_MS = 40;
const FULLSCREEN_LOCK_KEYS = [
  "ControlLeft",
  "ControlRight",
  "ShiftLeft",
  "ShiftRight",
  "ArrowUp",
  "ArrowDown",
  "ArrowLeft",
  "ArrowRight",
  "Space",
];
let sharedAudioSab = null;
let workerAudioBgmActive = false;
let workerAudioVoices = 0;
let gameRunning = false;
let wsConnected = false;
let sessionBlocked = false;
let sessionBlockedReason = "";
let ownsSessionClaim = false;
let leaseRefreshTimer = null;
let sessionToken = "";
let campaignUi = null;

const SAB_KEY_BITS = {
  ArrowUp: 0,
  KeyW: 1,
  ArrowDown: 2,
  KeyS: 3,
  ArrowLeft: 4,
  KeyA: 5,
  ArrowRight: 6,
  KeyD: 7,
  ShiftLeft: 8,
  ShiftRight: 9,
  Space: 10,
  ControlLeft: 11,
  ControlRight: 12,
  KeyR: 13,
};
const SAB_BIT_TO_CODE = [
  "ArrowUp",
  "KeyW",
  "ArrowDown",
  "KeyS",
  "ArrowLeft",
  "KeyA",
  "ArrowRight",
  "KeyD",
  "ShiftLeft",
  "ShiftRight",
  "Space",
  "ControlLeft",
  "ControlRight",
  "KeyR",
];
// Non-modifier racing bits (Arrows, WASD, Space, R) whose keyup macOS drops while Meta (⌘) is held.
const SAB_NON_MODIFIER_MASK =
  (1 << 0) |
  (1 << 1) |
  (1 << 2) |
  (1 << 3) |
  (1 << 4) |
  (1 << 5) |
  (1 << 6) |
  (1 << 7) |
  (1 << 10) |
  (1 << 13);

function isEngineReady() {
  return workerActive ? workerWasmReady : wasmReady;
}

function postWorkerMsg(msg) {
  if (engineWorker) {
    try {
      engineWorker.postMessage(msg);
    } catch (_) {}
  }
}

function engSetLang(lang) {
  if (workerActive) postWorkerMsg({ type: "set_lang", lang });
  else if (wasmReady) kr_web_set_lang(lang);
}

function engApplyProfileJson(json) {
  if (workerActive) postWorkerMsg({ type: "apply_profile", json });
  else if (wasmReady) kr_web_apply_profile_json(json);
}

function engApplyLeaderboardJson(json) {
  if (workerActive) postWorkerMsg({ type: "apply_leaderboard", json });
  else if (wasmReady) kr_web_apply_leaderboard_json(json);
}

function engShopError(msg) {
  if (workerActive) postWorkerMsg({ type: "shop_error", msg });
  else if (wasmReady) kr_web_shop_error(msg);
}

function engStartMission(json) {
  if (workerActive) postWorkerMsg({ type: "start_mission", json });
  else if (wasmReady) kr_web_start_mission(json);
}

function engReturnToLobby() {
  if (workerActive) postWorkerMsg({ type: "return_to_lobby" });
  else if (wasmReady) kr_web_return_to_lobby();
}

function engSetCampaignOpen(open) {
  if (workerActive) postWorkerMsg({ type: "set_campaign_open", open: Boolean(open) });
  else if (wasmReady) kr_web_set_campaign_open(Boolean(open));
}

function engSendChat(text) {
  if (workerActive) postWorkerMsg({ type: "send_chat", text });
  else if (wasmReady) kr_web_send_chat(text);
}

function engSetChatFocused(focused) {
  if (workerActive) postWorkerMsg({ type: "set_chat_focused", focused: Boolean(focused) });
  else if (wasmReady) kr_web_set_chat_focused(Boolean(focused));
}

function engSetRoomModalFields(name, password, focusPassword) {
  if (workerActive) {
    postWorkerMsg({
      type: "room_modal_fields",
      name: typeof name === "string" ? name : undefined,
      password: typeof password === "string" ? password : undefined,
      focusPassword: typeof focusPassword === "boolean" ? focusPassword : undefined,
    });
  } else if (wasmReady) {
    kr_web_set_room_modal_fields(
      typeof name === "string" ? name : undefined,
      typeof password === "string" ? password : undefined,
      typeof focusPassword === "boolean" ? focusPassword : undefined,
    );
  }
}

function engSubmitRoomModal() {
  if (workerActive) postWorkerMsg({ type: "room_modal_submit" });
  else if (wasmReady) kr_web_submit_room_modal();
}

function engCancelRoomModal() {
  if (workerActive) postWorkerMsg({ type: "room_modal_cancel" });
  else if (wasmReady) kr_web_cancel_room_modal();
}

function engRoomDisconnect() {
  if (workerActive) postWorkerMsg({ type: "room_disconnect" });
  else if (wasmReady) kr_web_room_disconnect();
}

function engRoomPingClock() {
  if (workerActive) postWorkerMsg({ type: "room_ping_clock" });
  else if (wasmReady) kr_web_room_ping_clock();
}

function engOnResize(w, h) {
  if (workerActive) postWorkerMsg({ type: "resize", w, h });
  else if (wasmReady) kr_web_on_resize(w, h);
}

function engOnDisplayChange() {
  if (workerActive) postWorkerMsg({ type: "display_change" });
  else if (wasmReady) kr_web_on_display_change();
}

function engOnPointerMove(x, y) {
  if (workerActive) {
    // Zero-IPC fast path: skip mouse-move messages while actively racing (UI inactive)!
    if (inputSabI32 && Atomics.load(inputSabI32, 3) === 0) return;
    postWorkerMsg({ type: "pointer_move", x, y });
  } else if (wasmReady) {
    kr_web_on_pointer_move(x, y);
  }
}

function engOnPointerButton(button, down, x = null, y = null) {
  if (workerActive) {
    const msg = { type: "pointer_button", button: button | 0, down: Boolean(down) };
    if (typeof x === "number" && typeof y === "number") {
      msg.x = x;
      msg.y = y;
    }
    postWorkerMsg(msg);
  } else if (wasmReady) {
    if (typeof x === "number" && typeof y === "number") {
      kr_web_on_pointer_move(x, y);
    }
    kr_web_on_pointer_button(button | 0, Boolean(down));
  }
}

function isRacingInputActive() {
  if (!gameRunning) return false;
  if (workerActive && inputSabI32) {
    return Atomics.load(inputSabI32, 3) === 0;
  }
  return true;
}

function resolveDomCode(e) {
  if (!e) return "";
  if (e.code) return e.code;
  // Fallback for macOS IME / Safari modifier events that omit `e.code`.
  if (e.key === "Shift") return e.location === 2 ? "ShiftRight" : "ShiftLeft";
  if (e.key === "Control") return e.location === 2 ? "ControlRight" : "ControlLeft";
  if (e.key === "Meta") return e.location === 2 ? "MetaRight" : "MetaLeft";
  if (e.key === "Alt") return e.location === 2 ? "AltRight" : "AltLeft";
  return "";
}

function shouldPreventRacingKey(e, code, racingNow) {
  const isBoundRacingKey =
    code === controlBindings.driftKey || code === controlBindings.itemKey;
  const metaIsBound =
    isMetaCode(controlBindings.driftKey) || isMetaCode(controlBindings.itemKey);
  return (
    (racingNow && isBoundRacingKey) ||
    ((!e.metaKey || (racingNow && metaIsBound)) &&
      (code === "ArrowUp" ||
        code === "ArrowDown" ||
        code === "ArrowLeft" ||
        code === "ArrowRight" ||
        code === "Space" ||
        code === "Tab" ||
        code === "AltLeft" ||
        code === "AltRight" ||
        (racingNow &&
          (code === "ShiftLeft" ||
            code === "ShiftRight" ||
            code === "ControlLeft" ||
            code === "ControlRight" ||
            code === "KeyW" ||
            code === "KeyA" ||
            code === "KeyS" ||
            code === "KeyD" ||
            code === "KeyR")) ||
        (e.ctrlKey &&
          (code === "KeyW" ||
            code === "KeyA" ||
            code === "KeyS" ||
            code === "KeyD" ||
            code === "KeyR" ||
            code === "KeyF" ||
            code === "KeyZ"))))
  );
}

function syncFullscreenKeyboardLock() {
  const kb = navigator.keyboard;
  if (!kb || typeof kb.lock !== "function") return;
  try {
    if (document.fullscreenElement) {
      const keys = new Set(FULLSCREEN_LOCK_KEYS);
      for (const k of [controlBindings.driftKey, controlBindings.itemKey]) {
        if (k && k !== "Escape") keys.add(k);
      }
      kb.lock(Array.from(keys)).catch(() => {});
    } else if (typeof kb.unlock === "function") {
      kb.unlock();
    }
  } catch (_) {}
}
document.addEventListener("fullscreenchange", syncFullscreenKeyboardLock);

function pushSabKeyTransition(bit, isDown) {
  const maskBit = 1 << bit;
  if (isDown) {
    inputSabMask |= maskBit;
    if (bit >= 0 && bit < inputSabLastDownMs.length) {
      inputSabLastDownMs[bit] = performance.now();
    }
    if (bit === 4 || bit === 5) {
      inputSabSteerDir = -1;
    } else if (bit === 6 || bit === 7) {
      inputSabSteerDir = 1;
    }
  } else {
    inputSabMask &= ~maskBit;
    if (
      (bit === 4 || bit === 5) &&
      (inputSabMask & ((1 << 4) | (1 << 5))) === 0 &&
      inputSabSteerDir === -1
    ) {
      inputSabSteerDir = 0;
    } else if (
      (bit === 6 || bit === 7) &&
      (inputSabMask & ((1 << 6) | (1 << 7))) === 0 &&
      inputSabSteerDir === 1
    ) {
      inputSabSteerDir = 0;
    }
  }
  if (inputSabI32) {
    Atomics.store(inputSabI32, 0, inputSabMask);
    Atomics.store(inputSabI32, 1, inputSabSteerDir);
    // Push chronological make/break transition into the 32-entry lock-free SPSC ring
    // (`sab[8..40]`), preserving sub-frame `<16 ms` taps (`点拉`/`小喷`/`点漂`) and exact
    // Left/Right transition ordering matching DirectInput `0x5aa680`!
    const slot = 8 + (inputSabWriteIdx & 31);
    Atomics.store(inputSabI32, slot, (bit << 1) | (isDown ? 1 : 0));
    inputSabWriteIdx = (inputSabWriteIdx + 1) | 0;
    Atomics.store(inputSabI32, 2, inputSabWriteIdx);
  }
}

function releaseStuckRacingBit(bit) {
  const maskBit = 1 << bit;
  if ((inputSabMask & maskBit) === 0) return;
  if (workerActive && inputSabI32) {
    const uiActive = Atomics.load(inputSabI32, 3) !== 0;
    pushSabKeyTransition(bit, false);
    if (uiActive) {
      postWorkerMsg({ type: "key", code: codeForSabBit(bit), text: "", down: false, repeat: false });
    }
  } else if (wasmReady) {
    inputSabMask &= ~maskBit;
    kr_web_on_key(codeForSabBit(bit), "", false, false);
  } else {
    inputSabMask &= ~maskBit;
  }
}

// Reconciles OS modifier ground truth (`e.shiftKey`, `e.ctrlKey`, `e.metaKey`) to self-heal
// macOS swallowed `keyup` events (e.g., keys released while `⌘` Meta is held, Chinese IME `Shift`
// toggle, Mission Control `Ctrl+Arrow`, or focus transitions without `window.blur`).
function reconcileRacingModifiers(e) {
  if (!gameRunning || !e || !isRacingInputActive()) return;
  const code = resolveDomCode(e);
  const nowMs = performance.now();
  const pastGrace = (bit) =>
    nowMs - inputSabLastDownMs[bit] >= MODIFIER_RECONCILE_GRACE_MS;
  const metaIsBound =
    isMetaCode(controlBindings.driftKey) || isMetaCode(controlBindings.itemKey);
  if (e.metaKey) {
    inputSabMetaDown = true;
  } else if (inputSabMetaDown || (e.type === "keyup" && isMetaCode(code))) {
    inputSabMetaDown = false;
    // Only sweep non-modifier keys after an OS Meta shortcut chord — NEVER when Meta (Cmd)
    // itself is bound to Drift/N2O, or releasing Cmd would cancel held Gas/Drift!
    if (!metaIsBound) {
      let releaseMask = SAB_NON_MODIFIER_MASK;
      if (!isShiftCode(controlBindings.driftKey) && !isCtrlCode(controlBindings.driftKey)) {
        releaseMask |= 1 << 8;
      }
      if (!isShiftCode(controlBindings.itemKey) && !isCtrlCode(controlBindings.itemKey)) {
        releaseMask |= 1 << 11;
      }
      let stuck = inputSabMask & releaseMask;
      while (stuck !== 0) {
        const bit = 31 - Math.clz32(stuck & -stuck);
        stuck &= stuck - 1;
        releaseStuckRacingBit(bit);
      }
    }
    if (isMetaCode(controlBindings.driftKey) && code !== controlBindings.driftKey && (inputSabMask & (1 << 8)) !== 0 && pastGrace(8)) {
      releaseStuckRacingBit(8);
    }
    if (isMetaCode(controlBindings.itemKey) && code !== controlBindings.itemKey && (inputSabMask & (1 << 11)) !== 0 && pastGrace(11)) {
      releaseStuckRacingBit(11);
    }
  }
  if (e.shiftKey === false) {
    if (isShiftCode(controlBindings.driftKey) && code !== controlBindings.driftKey && (inputSabMask & (1 << 8)) !== 0 && pastGrace(8)) {
      releaseStuckRacingBit(8);
    }
    if (controlBindings.driftKey === DEFAULT_DRIFT_KEY && code !== "ShiftRight" && (inputSabMask & (1 << 9)) !== 0 && pastGrace(9)) {
      releaseStuckRacingBit(9);
    }
    if (isShiftCode(controlBindings.itemKey) && code !== controlBindings.itemKey && (inputSabMask & (1 << 11)) !== 0 && pastGrace(11)) {
      releaseStuckRacingBit(11);
    }
  }
  if (e.ctrlKey === false) {
    if (isCtrlCode(controlBindings.driftKey) && code !== controlBindings.driftKey && (inputSabMask & (1 << 8)) !== 0 && pastGrace(8)) {
      releaseStuckRacingBit(8);
    }
    if (isCtrlCode(controlBindings.itemKey) && code !== controlBindings.itemKey && (inputSabMask & (1 << 11)) !== 0 && pastGrace(11)) {
      releaseStuckRacingBit(11);
    }
    if (controlBindings.itemKey === DEFAULT_ITEM_KEY && code !== "ControlRight" && (inputSabMask & (1 << 12)) !== 0 && pastGrace(12)) {
      releaseStuckRacingBit(12);
    }
  }
}

function clearRacingInputMask() {
  inputSabMetaDown = false;
  inputSabMask = 0;
  inputSabSteerDir = 0;
  inputSabLastDownMs.fill(0);
  if (inputSabI32) {
    Atomics.store(inputSabI32, 0, 0);
    Atomics.store(inputSabI32, 1, 0);
    Atomics.add(inputSabI32, 5, 1);
  }
}

function engOnKey(code, text, down, repeat) {
  const bit = resolveRacingSabBit(code);
  const isDown = Boolean(down);
  if (workerActive) {
    const uiActive = inputSabI32 ? Atomics.load(inputSabI32, 3) !== 0 : false;
    if (bit !== undefined && inputSabI32 && uiActive && !isDown) {
      // Never retain a key bit released during pause/menu/loading; otherwise `poll_input_sab`
      // would re-seed it back into the race when UI closes.
      const maskBit = 1 << bit;
      if ((inputSabMask & maskBit) !== 0) {
        inputSabMask &= ~maskBit;
        if (
          (bit === 4 || bit === 5) &&
          (inputSabMask & ((1 << 4) | (1 << 5))) === 0 &&
          inputSabSteerDir === -1
        ) {
          inputSabSteerDir = 0;
        } else if (
          (bit === 6 || bit === 7) &&
          (inputSabMask & ((1 << 6) | (1 << 7))) === 0 &&
          inputSabSteerDir === 1
        ) {
          inputSabSteerDir = 0;
        }
        Atomics.store(inputSabI32, 0, inputSabMask);
        Atomics.store(inputSabI32, 1, inputSabSteerDir);
      }
    }
    if (bit !== undefined && inputSabI32 && !uiActive) {
      // Authentic KartRider DirectInput (`0x5aa680`) has ZERO OS key-repeat!
      // Ignore `repeat` completely during active racing so OS key-repeat on a held
      // drift arrow can NEVER overwrite counter-steer direction or trigger false neutral!
      if (isDown && repeat) {
        return;
      }
      const maskBit = 1 << bit;
      const wasDown = (inputSabMask & maskBit) !== 0;
      if (wasDown !== isDown) {
        pushSabKeyTransition(bit, isDown);
      } else if (isDown && !repeat) {
        // Fresh non-repeat physical keydown for a key whose prior keyup was swallowed by macOS
        // (Meta/IME/Mission Control): emit synthetic release + fresh press so it never drops!
        pushSabKeyTransition(bit, false);
        pushSabKeyTransition(bit, true);
      }
      // Lock-free SAB fast path: ZERO postMessage IPC during active racing!
      return;
    }
    postWorkerMsg({ type: "key", code, text, down: isDown, repeat: Boolean(repeat) });
  } else if (wasmReady) {
    if (bit !== undefined) {
      const maskBit = 1 << bit;
      const wasDown = (inputSabMask & maskBit) !== 0;
      if (isDown && !repeat && wasDown) {
        kr_web_on_key(code, "", false, false);
      }
      if (isDown) {
        inputSabMask |= maskBit;
        if (!repeat && bit >= 0 && bit < inputSabLastDownMs.length) {
          inputSabLastDownMs[bit] = performance.now();
        }
      } else {
        inputSabMask &= ~maskBit;
      }
    }
    kr_web_on_key(code, text, isDown, Boolean(repeat));
  }
}

function engOnBlur() {
  clearRacingInputMask();
  if (workerActive) postWorkerMsg({ type: "blur" });
  else if (wasmReady) kr_web_on_blur();
}

function syncWorkerAudioState() {
  if (typeof syncMainThreadAudioRefillTimer === "function") {
    syncMainThreadAudioRefillTimer();
  }
  if (!workerActive || !engineWorker) return;
  const running = Boolean(audioCtx && audioCtx.state === "running" && audioMode === "worklet");
  postWorkerMsg({
    type: "audio_state",
    running,
    sampleRate: (audioCtx && audioCtx.sampleRate) || 48000,
    muted: audioMuted,
  });
}

const audioPrefs = {
  enabled: true,
  master: 1.0,
  bgm: 0.65,
  sfx: 0.85,
  bgmMuted: false,
  sfxMuted: false,
};

function ensureCampaignUi() {
  if (campaignUi) return campaignUi;
  campaignUi = initCampaignUi({
    buildVersion: BUILD_VERSION,
    getAuthToken: () => sessionToken,
    getProfile: () => activeProfile,
    getLang: () => currentLang,
    setLang: (lang) => setLanguage(lang),
    preloadTrackArt: (trackId) => preloadRaceArtForTrack(trackId),
    isAudioMuted: () => audioMuted || !audioPrefs.enabled,
    getAudioPrefs: () => ({ ...audioPrefs, muted: audioMuted }),
    apiPostJson: (url, body) => apiPostJson(url, body),
    applyProfile: (prof) => {
      activeProfile = prof;
      engApplyProfileJson(JSON.stringify(prof));
    },
    startMission: (missionJson) => {
      try {
        ensureWebAudio();
        engStartMission(missionJson);
        return true;
      } catch (err) {
        console.error("kr_web_start_mission failed:", err);
        showToast(i18n.t("web.failed_to_start_mission_please_retry"));
        return false;
      }
    },
    returnToLobby: () => engReturnToLobby(),
    setCampaignOpen: (open) => engSetCampaignOpen(Boolean(open)),
    showToast: (msg, sticky) => showToast(msg, sticky),
  });
  window.__krOpenCampaign = (kind) => campaignUi.open(kind);
  window.__krSetLang = (lang) => setLanguage(lang);
  window.__krAudioOverlapDiag = () => {
    const wasmBgmActive = workerActive
      ? workerAudioBgmActive
      : wasmReady
        ? Boolean(kr_web_audio_bgm_active())
        : false;
    const wasmVoices = workerActive
      ? workerAudioVoices
      : wasmReady
        ? kr_web_audio_voice_count()
        : 0;
    const campaignAudio = campaignUi?.getAudioDiag?.() || { bgmPlaying: false, bgmUrl: null };
    return {
      lang: currentLang,
      wasmBgmActive,
      wasmVoices,
      campaignBgmPlaying: Boolean(campaignAudio.bgmPlaying),
      campaignBgmUrl: campaignAudio.bgmUrl || null,
      overlapDetected: Boolean(wasmBgmActive && campaignAudio.bgmPlaying),
    };
  };
  if (diagEnabled) {
    let lastAudioDiagStr = "";
    setInterval(() => {
      try {
        const s = JSON.stringify(window.__krAudioOverlapDiag());
        if (s !== lastAudioDiagStr) {
          lastAudioDiagStr = s;
          document.body.dataset.krAudioDiag = s;
        }
      } catch (_) {}
    }, 200);
  }
  return campaignUi;
}
ensureCampaignUi();
let activeProfile = null;
let audioCtx = null;
let audioProcNode = null;
let audioWorkletNode = null;
let audioKeepAliveSrc = null;
let audioGainNode = null;
let audioAnalyser = null;
let audioAnalyserBuf = null;
let audioMuted = false;
let audioMode = "none";
let audioInitStarted = false;
let audioWorkletAttachedAtMs = 0;
let audioRunningSinceMs = 0;
let audioWorkletLastCb = 0;
let audioWorkletLastCbAtMs = 0;
let audioRingCtrl = null;
let audioRingL = null;
let audioRingR = null;
let lastAudioPumpMs = 0;
let lastRafTickMs = 0;

const AUDIO_RING_CAPACITY = 16384;
const AUDIO_RING_MASK = AUDIO_RING_CAPACITY - 1;
const AUDIO_RING_TARGET_FILL = 2048; // ~42.7 ms @ 48 kHz (16 AudioWorklet quanta — crisp action-audio sync, 0 underruns)
const AUDIO_RING_REFILL_STEP = 256; // ~5.3 ms chunk -> responsive start/stop transitions at 60/120 Hz
let cachedWasmF32 = null;

const audioStats = {
  state: "uninitialized",
  mode: "none",
  sampleRate: 0,
  muted: false,
  callbacks: 0,
  nonZeroCallbacks: 0,
  workletNonZero: 0,
  underruns: 0,
  activeVoices: 0,
  outChannels: 0,
  destChannels: 0,
  peak: 0,
  analyserPeak: 0,
  lastError: "",
};
const diagState = {
  gpuInfo: null,
  lastRafTs: 0,
  lastWall: 0,
  rafDts: [],
  wallDts: [],
  rafLateMs: [],
  workMs: [],
  gpuDoneMs: [],
  longTasks: 0,
  maxLongTaskMs: 0,
  wbCalls: 0,
  subCalls: 0,
  domMut: 0,
  startedAtIso: new Date().toISOString(),
  startedPerfMs: performance.now(),
  uaHighEntropy: null,
  history: [],
  errors: [],
  workerFallbackReason: "",
  lastFullReport: null,
  paused: false,
  expanded: false,
  sessionPeaks: {
    windows: 0,
    minFps: null,
    maxRafDtMs: 0,
    maxRafLateP95Ms: 0,
    maxWorkMs: 0,
    maxGpuDoneP95Ms: 0,
    maxLongTaskMs: 0,
    totalLongTasks: 0,
    totalOutdated: 0,
    totalTimeouts: 0,
  },
};

function recordDiagRafSample(ts, t0, work) {
  if (diagState.lastRafTs > 0) {
    diagState.rafDts.push(ts - diagState.lastRafTs);
    diagState.wallDts.push(t0 - diagState.lastWall);
  }
  if (ts > 0 && t0 >= ts && t0 - ts < 500) {
    diagState.rafLateMs.push(t0 - ts);
  }
  diagState.lastRafTs = ts;
  diagState.lastWall = t0;
  diagState.workMs.push(work);
}

function summarizeSamples(arr) {
  if (!arr.length) return null;
  const s = arr.slice().sort((a, b) => a - b);
  const p = (q) => s[Math.min(s.length - 1, Math.floor(s.length * q))];
  let sum = 0;
  for (let i = 0; i < s.length; i++) sum += s[i];
  return {
    n: s.length,
    min: +s[0].toFixed(2),
    p50: +p(0.5).toFixed(2),
    p95: +p(0.95).toFixed(2),
    p99: +p(0.99).toFixed(2),
    max: +s[s.length - 1].toFixed(2),
    mean: +(sum / s.length).toFixed(2),
    gt20: s.filter((x) => x > 20).length,
    gt30: s.filter((x) => x > 30).length,
  };
}

function isLikelyChromeOrEdge() {
  const ua = navigator.userAgent || "";
  return (
    (/\bChrom(?:e|ium)\/\d+/i.test(ua) || /\bEdg\/\d+/i.test(ua)) &&
    !/\bFirefox\//i.test(ua)
  );
}

function stopGpuHealthMonitor() {
  mtGpuHealthStopped = true;
  mtGpuHealthSamples = [];
  if (mtGpuHealthTimer !== null) {
    clearInterval(mtGpuHealthTimer);
    mtGpuHealthTimer = null;
  }
  if (workerActive) {
    postWorkerMsg({ type: "stop_gpu_health" });
  }
}

function perfBannerKeyForReason(reason) {
  if (reason === "webgl") return "web.perf_hint.webgl";
  if (reason === "gpu_jitter_chrome") return "web.perf_hint.gpu_jitter_chrome";
  return "web.perf_hint.gpu_jitter";
}

function refreshPerfBannerLocale() {
  if (ui.perfBannerClose) {
    ui.perfBannerClose.textContent = i18n.t("web.perf_hint.dismiss");
  }
  if (perfHintShownReason && ui.perfBannerText) {
    ui.perfBannerText.textContent = i18n.t(perfBannerKeyForReason(perfHintShownReason));
  }
}

function dismissPerfBanner(persistSession = true) {
  clearTimeout(perfHintAutoHideTimer);
  clearTimeout(perfHintWebglTimer);
  if (persistSession) {
    perfHintDismissed = true;
    try {
      sessionStorage.setItem(PERF_HINT_STORAGE_KEY, "1");
    } catch (_) {}
  }
  stopGpuHealthMonitor();
  if (!ui.perfBanner || ui.perfBanner.classList.contains("hidden")) return;
  ui.perfBanner.classList.add("fading");
  setTimeout(() => {
    if (ui.perfBanner) {
      ui.perfBanner.classList.add("hidden");
      ui.perfBanner.classList.remove("fading");
    }
  }, 260);
}

function showPerfBanner(reason) {
  if (perfHintDismissed || perfHintShownReason || !ui.perfBanner || !ui.perfBannerText) return;
  perfHintShownReason = reason;
  stopGpuHealthMonitor();
  refreshPerfBannerLocale();
  ui.perfBanner.classList.remove("hidden", "fading");
  clearTimeout(perfHintAutoHideTimer);
  // Gently auto-dismiss after 16 s so it never permanently lingers over gameplay.
  perfHintAutoHideTimer = setTimeout(() => dismissPerfBanner(true), 16000);
}

function evaluateGpuHealthReport(report) {
  if (perfHintDismissed || perfHintShownReason || !gameRunning || !report) return;
  if (document.hidden) {
    perfConsecutiveSlowWindows = 0;
    return;
  }
  const inTransition =
    (ui.raceTransition && !ui.raceTransition.classList.contains("hidden")) ||
    (ui.loginGate && !ui.loginGate.classList.contains("hidden"));
  if (inTransition || !perfReadyAtMs || performance.now() - perfReadyAtMs < 5000) {
    perfConsecutiveSlowWindows = 0;
    return;
  }

  if (String(report.backend || "") === "WebGL2") {
    showPerfBanner("webgl");
    return;
  }

  const gd = report.gpuDoneMs;
  if (!gd || gd.n < 3) return;
  const pacerHz = Math.max(30, Math.min(240, Number(report.pacerHz) || 60));
  const budgetMs = 1000 / pacerHz;
  const fps = Number(report.fps) || 0;

  const medianOverBudget = gd.p50 > budgetMs * 1.15;
  const tailOverBudget = gd.p95 > budgetMs * 1.35 && gd.p50 > budgetMs * 0.95;
  const hardOver60Hz = gd.p50 > 18.5;
  const fpsImpacted = fps > 0 && fps < pacerHz * 0.9;
  const isSlowWindow =
    Boolean(report.fallback) ||
    hardOver60Hz ||
    ((medianOverBudget || tailOverBudget) && fpsImpacted);

  if (isSlowWindow) {
    perfConsecutiveSlowWindows += 1;
    if (perfConsecutiveSlowWindows >= 2) {
      showPerfBanner(isLikelyChromeOrEdge() ? "gpu_jitter_chrome" : "gpu_jitter");
    }
  } else {
    perfConsecutiveSlowWindows = 0;
  }
}

if (ui.perfBanner) {
  for (const evt of ["pointerdown", "mousedown", "click"]) {
    ui.perfBanner.addEventListener(evt, (e) => {
      e.stopPropagation();
    });
  }
}
if (ui.perfBannerClose) {
  ui.perfBannerClose.addEventListener("click", (e) => {
    e.stopPropagation();
    dismissPerfBanner(true);
    focusCanvas();
  });
}

// Install lightweight WebGPU adapter/queue submit probe on main thread when needed for either
// `?diag=1` or production GPU VSync-budget health monitoring (samples 1-in-30 submits and stops
// immediately once handled or dismissed, adding near-zero overhead).
if (navigator.gpu && (diagEnabled || !perfHintDismissed)) {
  const origReq = navigator.gpu.requestAdapter.bind(navigator.gpu);
  navigator.gpu.requestAdapter = async (opts) => {
    const ad = await origReq(opts);
    if (ad) {
      try {
        const info = ad.info || {};
        const lim = ad.limits || {};
        diagState.gpuInfo = {
          vendor: info.vendor || "",
          arch: info.architecture || "",
          device: info.device || "",
          desc: info.description || "",
          fallback: Boolean(ad.isFallbackAdapter || info.isFallbackAdapter),
          features: ad.features ? ad.features.size : 0,
          maxTex2d: lim.maxTextureDimension2D || 0,
          preferredFormat:
            typeof navigator.gpu.getPreferredCanvasFormat === "function"
              ? navigator.gpu.getPreferredCanvasFormat()
              : "",
        };
      } catch (_) {}
      const origDev = ad.requestDevice.bind(ad);
      ad.requestDevice = async (d) => {
        const dev = await origDev(d);
        const origSub = dev.queue.submit.bind(dev.queue);
        let submitSeq = 0;
        if (diagEnabled) {
          const origWb = dev.queue.writeBuffer.bind(dev.queue);
          dev.queue.writeBuffer = (...args) => {
            diagState.wbCalls += 1;
            return origWb(...args);
          };
        }
        dev.queue.submit = (cbs) => {
          if (diagEnabled) diagState.subCalls += 1;
          submitSeq += 1;
          const sampleDiag = diagEnabled && (submitSeq & 3) === 0;
          const sampleHealth =
            !diagEnabled && !mtGpuHealthStopped && !mtGpuProbeInFlight && submitSeq % 30 === 0;
          const t0 = sampleDiag || sampleHealth ? performance.now() : 0;
          origSub(cbs);
          if (sampleDiag || sampleHealth) {
            if (sampleHealth) mtGpuProbeInFlight = true;
            dev.queue
              .onSubmittedWorkDone()
              .then(() => {
                const dt = performance.now() - t0;
                if (sampleDiag) diagState.gpuDoneMs.push(dt);
                if (sampleHealth && !mtGpuHealthStopped) mtGpuHealthSamples.push(dt);
              })
              .catch(() => {})
              .finally(() => {
                if (sampleHealth) mtGpuProbeInFlight = false;
              });
          }
        };
        return dev;
      };
    }
    return ad;
  };
}

if (!diagEnabled && !perfHintDismissed) {
  mtGpuHealthTimer = setInterval(() => {
    if (mtGpuHealthStopped || workerActive || !wasmReady || !gameRunning) return;
    const samples = mtGpuHealthSamples;
    mtGpuHealthSamples = [];
    if (samples.length < 3) return;
    let rust = null;
    try {
      const raw = kr_web_perf_snapshot();
      if (raw) rust = JSON.parse(raw);
    } catch (_) {}
    if (!rust) return;
    evaluateGpuHealthReport({
      backend: rust.backend,
      fps: rust.fps,
      pacerHz: rust.pacerHz,
      menuOpen: rust.menuOpen,
      fallback: Boolean(diagState.gpuInfo && diagState.gpuInfo.fallback),
      gpuDoneMs: summarizeSamples(samples),
    });
  }, 3000);
}

if (diagEnabled) {
  try {
    if (navigator.userAgentData && typeof navigator.userAgentData.getHighEntropyValues === "function") {
      navigator.userAgentData
        .getHighEntropyValues([
          "architecture",
          "bitness",
          "model",
          "platform",
          "platformVersion",
          "fullVersionList",
        ])
        .then((vals) => {
          diagState.uaHighEntropy = vals || null;
        })
        .catch(() => {});
    }
  } catch (_) {}

  try {
    new PerformanceObserver((list) => {
      for (const e of list.getEntries()) {
        diagState.longTasks += 1;
        if (e.duration > diagState.maxLongTaskMs) {
          diagState.maxLongTaskMs = e.duration;
        }
      }
    }).observe({ entryTypes: ["longtask"] });
  } catch (_) {}

  const detectBrowserAndDevice = () => {
    const ua = navigator.userAgent || "";
    const uaData = navigator.userAgentData || null;
    const he = diagState.uaHighEntropy || null;
    const maxTouch = Number(navigator.maxTouchPoints) || 0;
    const coarsePtr = Boolean(window.matchMedia?.("(pointer: coarse)")?.matches);
    const anyFinePtr = Boolean(window.matchMedia?.("(any-pointer: fine)")?.matches);

    let browserName = "Unknown";
    let browserVersion = "";
    let engine = "Unknown";
    const matchVer = (re) => {
      const m = ua.match(re);
      return m ? m[1] : "";
    };
    if (/\bEdg(?:A|iOS)?\/([\d.]+)/.test(ua)) {
      browserName = "Edge";
      browserVersion = matchVer(/\bEdg(?:A|iOS)?\/([\d.]+)/);
      engine = /\bEdgiOS\//.test(ua) ? "WebKit" : "Blink";
    } else if (/\bOPR\/([\d.]+)/.test(ua)) {
      browserName = "Opera";
      browserVersion = matchVer(/\bOPR\/([\d.]+)/);
      engine = "Blink";
    } else if (/\bSamsungBrowser\/([\d.]+)/.test(ua)) {
      browserName = "Samsung Internet";
      browserVersion = matchVer(/\bSamsungBrowser\/([\d.]+)/);
      engine = "Blink";
    } else if (/\bFirefox\/([\d.]+)/.test(ua) || /\bFxiOS\/([\d.]+)/.test(ua)) {
      browserName = "Firefox";
      browserVersion = matchVer(/\b(?:Firefox|FxiOS)\/([\d.]+)/);
      engine = /\bFxiOS\//.test(ua) ? "WebKit" : "Gecko";
    } else if (/\bCriOS\/([\d.]+)/.test(ua)) {
      browserName = "Chrome (iOS)";
      browserVersion = matchVer(/\bCriOS\/([\d.]+)/);
      engine = "WebKit";
    } else if (/\bChrom(?:e|ium)\/([\d.]+)/.test(ua)) {
      browserName = navigator.brave ? "Brave" : /\bChromium\//.test(ua) ? "Chromium" : "Chrome";
      browserVersion = matchVer(/\bChrom(?:e|ium)\/([\d.]+)/);
      engine = "Blink";
    } else if (/\bSafari\/([\d.]+)/.test(ua) && /\bVersion\/([\d.]+)/.test(ua)) {
      browserName = "Safari";
      browserVersion = matchVer(/\bVersion\/([\d.]+)/);
      engine = "WebKit";
    } else if (/\bAppleWebKit\/([\d.]+)/.test(ua)) {
      browserName = "WebKit";
      browserVersion = matchVer(/\bAppleWebKit\/([\d.]+)/);
      engine = "WebKit";
    }

    let os = (he && he.platform) || (uaData && uaData.platform) || "";
    if (!os) {
      if (/iPad/i.test(ua) || (/Macintosh/i.test(ua) && maxTouch > 1)) os = "iPadOS";
      else if (/iPhone|iPod/i.test(ua)) os = "iOS";
      else if (/Android/i.test(ua)) os = "Android";
      else if (/Windows/i.test(ua)) os = "Windows";
      else if (/CrOS/i.test(ua)) os = "ChromeOS";
      else if (/Mac OS X|Macintosh/i.test(ua)) os = "macOS";
      else if (/Linux/i.test(ua)) os = "Linux";
      else os = navigator.platform || "Unknown";
    } else if (os === "macOS" && maxTouch > 1) {
      os = "iPadOS";
    }

    const isIpad = /iPad/i.test(ua) || (/Macintosh/i.test(ua) && maxTouch > 1);
    const isAndroidTablet = /Android/i.test(ua) && !/Mobile/i.test(ua);
    const isMobileUa = Boolean(uaData && uaData.mobile) || /iPhone|iPod|Android.*Mobile|Windows Phone/i.test(ua);
    const deviceType = isIpad || isAndroidTablet
      ? "tablet"
      : isMobileUa || (coarsePtr && !anyFinePtr && Math.min(window.screen?.width || 9999, window.screen?.height || 9999) < 640)
        ? "mobile"
        : "desktop";

    const conn = navigator.connection || navigator.mozConnection || navigator.webkitConnection || null;
    let tz = "";
    try {
      tz = Intl.DateTimeFormat().resolvedOptions().timeZone || "";
    } catch (_) {}

    const paramsObj = {};
    for (const key of ["gpu", "fps", "scale", "aa", "compose", "worker", "diag", "track", "room"]) {
      const v = initParams.get(key);
      if (v !== null) paramsObj[key] = v;
    }

    return {
      browser: {
        name: browserName,
        version: browserVersion,
        engine,
        userAgent: ua,
        brands: uaData && Array.isArray(uaData.brands) ? uaData.brands : null,
        fullVersionList: he && Array.isArray(he.fullVersionList) ? he.fullVersionList : null,
        language: navigator.language || "",
        languages: Array.isArray(navigator.languages) ? navigator.languages.slice(0, 5) : [],
      },
      device: {
        type: deviceType,
        os,
        osVersion: (he && he.platformVersion) || "",
        arch: (he && he.architecture) || "",
        bitness: (he && he.bitness) || "",
        model: (he && he.model) || "",
        platform: navigator.platform || "",
        cpuCores: Number(navigator.hardwareConcurrency) || null,
        deviceMemoryGB: Number(navigator.deviceMemory) || null,
        maxTouchPoints: maxTouch,
        pointer: coarsePtr ? "coarse" : "fine",
        anyFinePointer: anyFinePtr,
        timezone: tz,
        network: conn
          ? {
              effectiveType: conn.effectiveType || "",
              downlinkMbps: Number(conn.downlink) || 0,
              rttMs: Number(conn.rtt) || 0,
              saveData: Boolean(conn.saveData),
            }
          : null,
      },
      capabilities: {
        crossOriginIsolated: Boolean(self.crossOriginIsolated),
        sharedArrayBuffer: typeof SharedArrayBuffer !== "undefined",
        offscreenCanvas: typeof OffscreenCanvas === "function",
        transferControlToOffscreen:
          typeof HTMLCanvasElement !== "undefined" &&
          typeof HTMLCanvasElement.prototype.transferControlToOffscreen === "function",
        webgpu: Boolean(navigator.gpu),
        webgl2: typeof WebGL2RenderingContext !== "undefined",
        audioWorklet: typeof AudioWorkletNode !== "undefined",
        canUseOffscreenWorker,
        workerFallbackForced,
      },
      params: paramsObj,
    };
  };

  const collectDisplaySnapshot = (rust) => {
    const sc = window.screen || {};
    const rect = ui.canvas ? ui.canvas.getBoundingClientRect() : null;
    let colorGamut = "srgb";
    if (window.matchMedia?.("(color-gamut: rec2020)")?.matches) colorGamut = "rec2020";
    else if (window.matchMedia?.("(color-gamut: p3)")?.matches) colorGamut = "p3";
    return {
      screen: {
        width: sc.width || 0,
        height: sc.height || 0,
        availWidth: sc.availWidth || 0,
        availHeight: sc.availHeight || 0,
        colorDepth: sc.colorDepth || 0,
        pixelDepth: sc.pixelDepth || 0,
        orientation: sc.orientation?.type || "",
        angle: Number(sc.orientation?.angle) || 0,
      },
      viewport: {
        innerWidth: window.innerWidth || 0,
        innerHeight: window.innerHeight || 0,
        outerWidth: window.outerWidth || 0,
        outerHeight: window.outerHeight || 0,
        dpr: +(window.devicePixelRatio || 1).toFixed(3),
      },
      canvas: {
        cssWidth: rect ? Math.round(rect.width) : 0,
        cssHeight: rect ? Math.round(rect.height) : 0,
        rawW: rust?.rawW || 0,
        rawH: rust?.rawH || 0,
        renderW: rust?.w || 0,
        renderH: rust?.h || 0,
      },
      media: {
        colorGamut,
        hdr: Boolean(window.matchMedia?.("(dynamic-range: high)")?.matches),
        reducedMotion: Boolean(window.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches),
        darkMode: Boolean(window.matchMedia?.("(prefers-color-scheme: dark)")?.matches),
      },
      page: {
        visibility: document.visibilityState || "",
        focused: typeof document.hasFocus === "function" ? document.hasFocus() : true,
        fullscreen: Boolean(document.fullscreenElement),
      },
    };
  };

  const diagEl = document.createElement("div");
  diagEl.id = "kr-diag-panel";
  diagEl.style.cssText =
    "position:fixed;left:8px;bottom:28px;z-index:9999;max-width:calc(100vw - 16px);" +
    "border-radius:8px;background:rgba(4,10,24,0.94);color:#7dd3fc;" +
    "font:11px/1.38 ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;" +
    "border:1px solid rgba(56,189,248,0.48);box-shadow:0 6px 24px rgba(0,0,0,0.45);" +
    "pointer-events:auto;user-select:text;-webkit-user-select:text;";

  const diagHeader = document.createElement("div");
  diagHeader.style.cssText =
    "display:flex;align-items:center;justify-content:space-between;gap:8px;" +
    "padding:4px 8px;border-bottom:1px solid rgba(56,189,248,0.25);background:rgba(12,24,48,0.72);" +
    "border-radius:7px 7px 0 0;";

  const diagTitle = document.createElement("span");
  diagTitle.style.cssText = "font-weight:700;color:#bae6fd;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;";
  diagTitle.textContent = `DIAG · ${BUILD_VERSION} · initializing...`;

  const diagBtnRow = document.createElement("div");
  diagBtnRow.style.cssText = "display:flex;align-items:center;gap:5px;flex-shrink:0;";

  const makeDiagBtn = (label, accent = false) => {
    const b = document.createElement("button");
    b.type = "button";
    b.textContent = label;
    b.style.cssText =
      "cursor:pointer;padding:2px 7px;border-radius:4px;font:600 10px/1.3 ui-monospace,Menlo,monospace;" +
      (accent
        ? "background:rgba(14,165,233,0.28);color:#e0f2fe;border:1px solid rgba(56,189,248,0.65);"
        : "background:rgba(30,41,59,0.8);color:#cbd5e1;border:1px solid rgba(148,163,184,0.35);");
    return b;
  };

  const diagMoreBtn = makeDiagBtn("More");
  const diagPauseBtn = makeDiagBtn("Pause");
  const diagCopyBtn = makeDiagBtn("Copy", true);
  diagBtnRow.append(diagMoreBtn, diagPauseBtn, diagCopyBtn);
  diagHeader.append(diagTitle, diagBtnRow);

  const diagBody = document.createElement("pre");
  diagBody.style.cssText =
    "margin:0;padding:6px 9px;white-space:pre-wrap;word-break:break-word;overflow:auto;" +
    "max-height:46vh;font:inherit;color:#7dd3fc;";
  diagBody.textContent = "Collecting device, browser, display & GPU telemetry...";

  diagEl.append(diagHeader, diagBody);
  document.body.appendChild(diagEl);

  for (const evt of ["pointerdown", "mousedown", "touchstart", "click", "dblclick", "wheel"]) {
    diagEl.addEventListener(evt, (e) => e.stopPropagation());
  }

  const buildFullDiagReport = () => {
    const env = detectBrowserAndDevice();
    const last = diagState.lastFullReport;
    const rust = last?.rust || null;
    const display = collectDisplaySnapshot(rust);
    const mem = performance && performance.memory;
    const mainHeapMB = mem ? +(mem.usedJSHeapSize / (1024 * 1024)).toFixed(1) : null;
    return {
      generatedAt: new Date().toISOString(),
      startedAt: diagState.startedAtIso,
      uptimeSec: +((performance.now() - diagState.startedPerfMs) / 1000).toFixed(1),
      build: BUILD_VERSION,
      url: `${window.location.origin}${window.location.pathname}${window.location.search}`,
      executionMode: workerActive ? "OffscreenCanvas Worker" : "Main Thread",
      ...env,
      display,
      gpu: {
        backend: rust?.backend || "initializing",
        webgpu: last?.gpu || diagState.gpuInfo || null,
        adapter: rust?.adapter || null,
        webgl2: rust?.gl || null,
        msaa: rust?.msaa || 0,
        aniso: rust?.aniso || 0,
        renderScale: rust?.scale || "",
      },
      latest: last || null,
      memory: {
        mainHeapMB,
        workerHeapMB: last?.workerHeapMB ?? null,
      },
      sessionPeaks: { ...diagState.sessionPeaks },
      workerFallbackReason: diagState.workerFallbackReason || null,
      errors: diagState.errors.slice(-12),
      historyWindowCount: diagState.history.length,
      history: diagState.history,
    };
  };

  const copyTextToClipboard = async (text) => {
    if (navigator.clipboard && typeof navigator.clipboard.writeText === "function") {
      try {
        await navigator.clipboard.writeText(text);
        return true;
      } catch (_) {}
    }
    try {
      const ta = document.createElement("textarea");
      ta.value = text;
      ta.setAttribute("readonly", "");
      ta.style.cssText = "position:fixed;left:-9999px;top:-9999px;opacity:0;";
      document.body.appendChild(ta);
      ta.select();
      ta.setSelectionRange(0, text.length);
      const ok = document.execCommand("copy");
      document.body.removeChild(ta);
      return ok;
    } catch (_) {
      return false;
    }
  };

  let copyResetTimer = null;
  diagCopyBtn.addEventListener("click", async () => {
    const report = buildFullDiagReport();
    const text = JSON.stringify(report, null, 2);
    const ok = await copyTextToClipboard(text);
    const kb = (text.length / 1024).toFixed(1);
    clearTimeout(copyResetTimer);
    diagCopyBtn.textContent = ok ? `Copied (${kb}KB)` : "Copy Failed";
    diagCopyBtn.style.background = ok ? "rgba(16,185,129,0.35)" : "rgba(239,68,68,0.35)";
    diagCopyBtn.style.borderColor = ok ? "rgba(52,211,153,0.75)" : "rgba(248,113,113,0.75)";
    copyResetTimer = setTimeout(() => {
      diagCopyBtn.textContent = "Copy";
      diagCopyBtn.style.background = "rgba(14,165,233,0.28)";
      diagCopyBtn.style.borderColor = "rgba(56,189,248,0.65)";
    }, 1800);
    focusCanvas();
  });

  const renderDiagBox = (payload) => {
    const env = detectBrowserAndDevice();
    const rust = payload?.rust || null;
    const display = collectDisplaySnapshot(rust);
    const tag = payload?.workerMode ? `${BUILD_VERSION} WK` : `${BUILD_VERSION} MT`;
    const br = `${env.browser.name}${env.browser.version ? " " + env.browser.version.split(".")[0] : ""} (${env.browser.engine})`;
    const osDev = `${env.device.os}${env.device.osVersion ? " " + env.device.osVersion.split(".")[0] : ""} · ${env.device.type}`;
    const hw = [
      env.device.cpuCores ? `${env.device.cpuCores}c` : null,
      env.device.deviceMemoryGB ? `${env.device.deviceMemoryGB}GB` : null,
      env.device.maxTouchPoints > 0 ? `touch:${env.device.maxTouchPoints}` : null,
    ]
      .filter(Boolean)
      .join(" ");

    diagTitle.textContent = `DIAG · ${tag} · ${br} · ${osDev}`;

    const scr = `${display.screen.width}x${display.screen.height} dpr=${display.viewport.dpr} ${display.media.colorGamut}${display.media.hdr ? "+HDR" : ""}`;
    const lines = [];
    if (!rust) {
      lines.push(`ENV  ${br} | ${osDev}${hw ? " (" + hw + ")" : ""} | ${scr}`);
      lines.push(
        `CAP  iso=${env.capabilities.crossOriginIsolated ? 1 : 0} SAB=${env.capabilities.sharedArrayBuffer ? 1 : 0} offscreen=${env.capabilities.offscreenCanvas ? 1 : 0} webgpu=${env.capabilities.webgpu ? 1 : 0} webgl2=${env.capabilities.webgl2 ? 1 : 0}`,
      );
      lines.push(`STATE waiting for GPU/engine startup... (Copy works anytime)`);
      diagBody.textContent = lines.join("\n");
      return;
    }

    const gpuLabel =
      (rust.gl && (rust.gl.unmaskedRenderer || rust.gl.renderer)) ||
      (payload.gpu && (payload.gpu.desc || payload.gpu.device || payload.gpu.vendor)) ||
      (rust.adapter && rust.adapter.name) ||
      "unknown";
    const glPref = rust.gl ? ` pref=${rust.gl.powerPreference || "?"} aa=${rust.gl.antialias ? 1 : 0}` : "";
    const clk = rust.clock || {};
    const gd = payload.gpuDoneMs
      ? `gpuDone p50=${payload.gpuDoneMs.p50} p95=${payload.gpuDoneMs.p95} max=${payload.gpuDoneMs.max}ms`
      : "gpuDone=n/a";
    const late = payload.rafLateMs
      ? `late p50=${payload.rafLateMs.p50} p95=${payload.rafLateMs.p95}ms`
      : "late=n/a";
    const rafStr = payload.rafDt
      ? `rafDt p50=${payload.rafDt.p50} p95=${payload.rafDt.p95} max=${payload.rafDt.max}ms (>20:${payload.rafDt.gt20} >30:${payload.rafDt.gt30})`
      : "rafDt=n/a";
    const netStr = rust.net?.ws ? `ws=${rust.net.rttMs}ms/${rust.net.syncHz}Hz` : "ws=off";

    lines.push(
      `GPU  ${rust.backend}${glPref} MSAA=${rust.msaa} AF=${rust.aniso || 1}x ${rust.w}x${rust.h} (raw ${rust.rawW}x${rust.rawH} ${rust.scale}) | ${String(gpuLabel).slice(0, 68)}`,
    );
    if (rust.vram) {
      const v = rust.vram;
      lines.push(
        `VRAM tex=${v.texMb}MB (${v.texCount} tex) rt=${v.rtMb}MB compose=${v.compose ? 1 : 0}`,
      );
    }
    lines.push(
      `PACE ${rust.fps} FPS | tgt=${rust.pacerHz || "?"}Hz disp=${rust.displayHz || "?"}Hz (${rust.displayPeriodMs || 0}ms /${rust.rpf || 1} ${rust.fpsMode} rafTs=${rust.rafTs ? 1 : 0}) | ren=${rust.rendered} skip=${rust.skipped} multi=${clk.multi || 0}`,
    );
    lines.push(
      `TIME ${rafStr} | ${late} | wallMax=${payload.wallDt?.max ?? "?"}ms | work p50=${payload.workMs?.p50 ?? "?"} max=${payload.workMs?.max ?? "?"}ms`,
    );
    lines.push(
      `PIPE ${gd} | step=${(rust.maxStepUs / 1000).toFixed(2)} acq=${(rust.maxAcqUs / 1000).toFixed(2)} ren=${(rust.maxRenUs / 1000).toFixed(2)} pres=${(rust.maxPresUs / 1000).toFixed(2)} pump=${((rust.maxPumpUs || 0) / 1000).toFixed(2)}ms | wb=${payload.wbPerFrame}/f sub=${payload.subPerFrame}/f LT=${payload.longTasks}(${payload.maxLongTaskMs}ms) dom=${payload.domMut}`,
    );
    lines.push(
      `SYS  ${scr} | ${hw || env.device.type} | aud=${payload.audio.mode}/${payload.audio.state} ${payload.audio.sr}Hz v=${payload.audio.voices} ur=${payload.audio.underruns} | ${netStr}`,
    );

    if (diagState.expanded) {
      const mem = performance && performance.memory;
      const mainHeap = mem ? `${(mem.usedJSHeapSize / 1048576).toFixed(1)}MB` : "n/a";
      const wkHeap = payload.workerHeapMB != null ? `${payload.workerHeapMB}MB` : "n/a";
      lines.push(
        `CLK  stalls=${clk.stalls || 0} reanchors=${clk.reanchors || 0} switches=${clk.switches || 0} dups=${clk.dups || 0} multi=${clk.multi || 0} | resizes=${rust.resizes} out=${rust.outdated} to=${rust.timeouts}`,
      );
      lines.push(
        `DISP win=${display.viewport.innerWidth}x${display.viewport.innerHeight} css=${display.canvas.cssWidth}x${display.canvas.cssHeight} avail=${display.screen.availWidth}x${display.screen.availHeight} orient=${display.screen.orientation || "?"} vis=${display.page.visibility} focus=${display.page.focused ? 1 : 0}`,
      );
      lines.push(
        `ADPT type=${rust.adapter?.type || "?"} driver=${rust.adapter?.driver || "?"} fallback=${payload.gpu?.fallback ? 1 : 0} maxTex=${payload.gpu?.maxTex2d || "?"} | heap MT=${mainHeap} WK=${wkHeap} | hist=${diagState.history.length}/12`,
      );
      lines.push(
        `PEAK minFPS=${diagState.sessionPeaks.minFps ?? "?"} maxRafDt=${diagState.sessionPeaks.maxRafDtMs}ms maxLateP95=${diagState.sessionPeaks.maxRafLateP95Ms}ms maxGpuP95=${diagState.sessionPeaks.maxGpuDoneP95Ms}ms maxLT=${diagState.sessionPeaks.maxLongTaskMs}ms(n=${diagState.sessionPeaks.totalLongTasks})`,
      );
      lines.push(
        `GAME ${rust.menuOpen ? "menu" : "race"} track=${rust.track || "?"} mode=${rust.mode || "?"} | params=${JSON.stringify(env.params)}`,
      );
    }
    if (diagState.errors.length > 0) {
      const lastErr = diagState.errors[diagState.errors.length - 1];
      lines.push(`ERR  (${diagState.errors.length}) [${lastErr.src}] ${String(lastErr.msg).slice(0, 110)}`);
    }
    diagBody.textContent = lines.join("\n");
  };

  window.__krDiagLogError = (src, msg) => {
    diagState.errors.push({ t: new Date().toISOString(), src, msg: String(msg || "") });
    if (diagState.errors.length > 20) diagState.errors.shift();
    if (!diagState.paused) renderDiagBox(diagState.lastFullReport);
  };
  window.addEventListener("error", (ev) => {
    window.__krDiagLogError?.("window.error", ev?.message || ev?.error || "error");
  });
  window.addEventListener("unhandledrejection", (ev) => {
    window.__krDiagLogError?.("unhandledrejection", ev?.reason?.message || ev?.reason || "rejection");
  });

  diagMoreBtn.addEventListener("click", () => {
    diagState.expanded = !diagState.expanded;
    diagMoreBtn.textContent = diagState.expanded ? "Less" : "More";
    renderDiagBox(diagState.lastFullReport);
    focusCanvas();
  });

  diagPauseBtn.addEventListener("click", () => {
    diagState.paused = !diagState.paused;
    diagPauseBtn.textContent = diagState.paused ? "Live" : "Pause";
    diagPauseBtn.style.background = diagState.paused
      ? "rgba(245,158,11,0.35)"
      : "rgba(30,41,59,0.8)";
    if (!diagState.paused && diagState.lastFullReport) {
      renderDiagBox(diagState.lastFullReport);
    }
    focusCanvas();
  });

  // Render initial device/browser/display card immediately before WASM finishes booting.
  renderDiagBox(null);

  try {
    new MutationObserver((records) => {
      for (let i = 0; i < records.length; i++) {
        const rec = records[i];
        const tgt = rec.target;
        if (tgt === diagEl || (tgt && diagEl.contains(tgt))) continue;
        if (rec.type === "attributes" && rec.attributeName === "data-kr-audio-diag") continue;
        diagState.domMut += 1;
      }
    }).observe(document.body, {
      subtree: true,
      childList: true,
      characterData: true,
      attributes: true,
    });
  } catch (_) {}

  const summarize = summarizeSamples;

  const sampleAudioAnalyser = () => {
    if (audioRingCtrl) {
      audioStats.callbacks = Atomics.load(audioRingCtrl, 3) >>> 0;
      audioStats.underruns = Atomics.load(audioRingCtrl, 2) >>> 0;
      audioStats.workletNonZero = Atomics.load(audioRingCtrl, 4) >>> 0;
      audioStats.outChannels = Atomics.load(audioRingCtrl, 5) | 0;
    }
    if (audioCtx) {
      audioStats.state = audioCtx.state;
      audioStats.sampleRate = audioCtx.sampleRate;
    }
    audioStats.muted = audioMuted;
    if (audioAnalyser && audioAnalyserBuf) {
      try {
        audioAnalyser.getFloatTimeDomainData(audioAnalyserBuf);
        let ap = 0;
        for (let i = 0; i < audioAnalyserBuf.length; i++) {
          const v = Math.abs(audioAnalyserBuf[i]);
          if (v > ap) ap = v;
        }
        audioStats.analyserPeak = +ap.toFixed(4);
      } catch (_) {}
    }
  };

  const emitDiagPayload = (payload) => {
    const rust = payload.rust;
    const p = diagState.sessionPeaks;
    p.windows += 1;
    if (rust && rust.fps > 0 && (p.minFps === null || rust.fps < p.minFps)) {
      p.minFps = rust.fps;
    }
    if (payload.rafDt && payload.rafDt.max > p.maxRafDtMs) p.maxRafDtMs = payload.rafDt.max;
    if (payload.rafLateMs && payload.rafLateMs.p95 > p.maxRafLateP95Ms) {
      p.maxRafLateP95Ms = payload.rafLateMs.p95;
    }
    if (payload.workMs && payload.workMs.max > p.maxWorkMs) p.maxWorkMs = payload.workMs.max;
    if (payload.gpuDoneMs && payload.gpuDoneMs.p95 > p.maxGpuDoneP95Ms) {
      p.maxGpuDoneP95Ms = payload.gpuDoneMs.p95;
    }
    if (payload.maxLongTaskMs > p.maxLongTaskMs) p.maxLongTaskMs = payload.maxLongTaskMs;
    p.totalLongTasks += payload.longTasks || 0;
    if (rust) {
      p.totalOutdated = rust.outdated || 0;
      p.totalTimeouts = rust.timeouts || 0;
    }

    diagState.lastFullReport = payload;
    diagState.history.push({
      t: new Date().toISOString(),
      fps: rust?.fps ?? null,
      pacerHz: rust?.pacerHz ?? null,
      displayHz: rust?.displayHz ?? null,
      displayPeriodMs: rust?.displayPeriodMs ?? null,
      rpf: rust?.rpf ?? null,
      rendered: rust?.rendered ?? null,
      skipped: rust?.skipped ?? null,
      menuOpen: rust?.menuOpen ?? null,
      track: rust?.track ?? "",
      rafDt: payload.rafDt,
      rafLateMs: payload.rafLateMs,
      workMs: payload.workMs,
      gpuDoneMs: payload.gpuDoneMs,
      maxStepMs: rust ? +(rust.maxStepUs / 1000).toFixed(2) : null,
      maxAcqMs: rust ? +(rust.maxAcqUs / 1000).toFixed(2) : null,
      maxRenMs: rust ? +(rust.maxRenUs / 1000).toFixed(2) : null,
      maxPresMs: rust ? +(rust.maxPresUs / 1000).toFixed(2) : null,
      clock: rust?.clock || null,
      longTasks: payload.longTasks,
      maxLongTaskMs: payload.maxLongTaskMs,
      domMut: payload.domMut,
      net: rust?.net || null,
    });
    if (diagState.history.length > 12) {
      diagState.history.shift();
    }

    if (!diagState.paused) {
      renderDiagBox(payload);
    }

    if (rust) {
      evaluateGpuHealthReport({
        backend: rust.backend,
        fps: rust.fps,
        pacerHz: rust.pacerHz,
        menuOpen: rust.menuOpen,
        fallback: Boolean(payload.gpu && payload.gpu.fallback),
        gpuDoneMs: payload.gpuDoneMs,
      });
    }
    fetch("/api/diag", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    }).catch(() => {});
  };

  window.__krDiagReport = buildFullDiagReport;

  window.__krOnWorkerDiag = (wd) => {
    workerAudioBgmActive = Boolean(wd.audioBgmActive);
    workerAudioVoices = wd.audioVoices | 0;
    sampleAudioAnalyser();
    audioStats.activeVoices = wd.audioVoices | 0;
    audioStats.nonZeroCallbacks = wd.audioNonZero | 0;
    audioStats.peak = Number(wd.audioPeak || 0);
    if (wd.audioErr) audioStats.lastError = wd.audioErr;
    const payload = {
      build: BUILD_VERSION,
      workerMode: true,
      ua: navigator.userAgent.slice(0, 160),
      dpr: window.devicePixelRatio || 1,
      screen: `${window.screen?.width || 0}x${window.screen?.height || 0}`,
      isolated: Boolean(self.crossOriginIsolated),
      gpu: wd.gpu || diagState.gpuInfo,
      rust: wd.rust,
      wbPerFrame: wd.wbPerFrame,
      subPerFrame: wd.subPerFrame,
      domMut: diagState.domMut,
      rafDt: wd.rafDt,
      wallDt: wd.wallDt,
      rafLateMs: wd.rafLateMs || null,
      workMs: wd.workMs,
      gpuDoneMs: wd.gpuDoneMs,
      workerHeapMB: wd.workerHeapMB ?? null,
      longTasks: diagState.longTasks,
      maxLongTaskMs: +diagState.maxLongTaskMs.toFixed(1),
      audio: {
        mode: audioStats.mode,
        state: audioStats.state,
        sr: audioStats.sampleRate,
        baseLatMs: audioCtx && audioCtx.baseLatency ? +(audioCtx.baseLatency * 1000).toFixed(1) : null,
        outLatMs: audioCtx && audioCtx.outputLatency ? +(audioCtx.outputLatency * 1000).toFixed(1) : null,
        muted: audioStats.muted,
        cb: audioStats.callbacks,
        nz: audioStats.nonZeroCallbacks,
        wnz: audioStats.workletNonZero,
        voices: audioStats.activeVoices,
        underruns: audioStats.underruns,
        outCh: audioStats.outChannels,
        destCh: audioStats.destChannels,
        peak: +audioStats.peak.toFixed(4),
        aPeak: audioStats.analyserPeak,
        err: audioStats.lastError || "",
      },
    };
    diagState.longTasks = 0;
    diagState.maxLongTaskMs = 0;
    diagState.domMut = 0;
    emitDiagPayload(payload);
  };

  setInterval(() => {
    if (workerActive || !wasmReady) return;
    let rust = null;
    try {
      const raw = kr_web_perf_snapshot();
      if (raw) rust = JSON.parse(raw);
    } catch (_) {}
    sampleAudioAnalyser();
    const framesN = Math.max(1, diagState.rafDts.length);
    const wbPerFrame = +(diagState.wbCalls / framesN).toFixed(2);
    const subPerFrame = +(diagState.subCalls / framesN).toFixed(2);
    const domMut = diagState.domMut;
    const payload = {
      build: BUILD_VERSION,
      workerMode: false,
      ua: navigator.userAgent.slice(0, 160),
      dpr: window.devicePixelRatio || 1,
      screen: `${window.screen?.width || 0}x${window.screen?.height || 0}`,
      isolated: Boolean(self.crossOriginIsolated),
      gpu: diagState.gpuInfo,
      rust,
      wbPerFrame,
      subPerFrame,
      domMut,
      rafDt: summarize(diagState.rafDts),
      wallDt: summarize(diagState.wallDts),
      rafLateMs: summarize(diagState.rafLateMs),
      workMs: summarize(diagState.workMs),
      gpuDoneMs: summarize(diagState.gpuDoneMs),
      workerHeapMB: null,
      longTasks: diagState.longTasks,
      maxLongTaskMs: +diagState.maxLongTaskMs.toFixed(1),
      audio: {
        mode: audioStats.mode,
        state: audioStats.state,
        sr: audioStats.sampleRate,
        baseLatMs: audioCtx && audioCtx.baseLatency ? +(audioCtx.baseLatency * 1000).toFixed(1) : null,
        outLatMs: audioCtx && audioCtx.outputLatency ? +(audioCtx.outputLatency * 1000).toFixed(1) : null,
        muted: audioStats.muted,
        cb: audioStats.callbacks,
        nz: audioStats.nonZeroCallbacks,
        wnz: audioStats.workletNonZero,
        voices: audioStats.activeVoices,
        underruns: audioStats.underruns,
        outCh: audioStats.outChannels,
        destCh: audioStats.destChannels,
        peak: +audioStats.peak.toFixed(4),
        aPeak: audioStats.analyserPeak,
        err: audioStats.lastError || "",
      },
    };
    diagState.rafDts = [];
    diagState.wallDts = [];
    diagState.rafLateMs = [];
    diagState.workMs = [];
    diagState.gpuDoneMs = [];
    diagState.longTasks = 0;
    diagState.maxLongTaskMs = 0;
    diagState.wbCalls = 0;
    diagState.subCalls = 0;
    diagState.domMut = 0;
    emitDiagPayload(payload);
  }, 2500);
}

if (diagEnabled) {
  window.__krBuild = BUILD_VERSION;
  window.__krAudioStats = audioStats;
  window.__krSyncStats = () => (wasmReady ? JSON.parse(kr_web_room_sync_stats()) : null);
  window.__krProfile = () => activeProfile;
}

function setLoginLoading(loading, statusText = null, pct = null) {
  if (ui.loginForm) {
    ui.loginForm.classList.toggle("is-loading", loading);
  }
  if (ui.loginUsername) {
    ui.loginUsername.disabled = loading;
    if (loading) ui.loginUsername.blur();
  }
  if (ui.loginPassword) {
    ui.loginPassword.disabled = loading;
    if (loading) ui.loginPassword.blur();
  }
  if (ui.loginSubmit) {
    ui.loginSubmit.disabled = loading;
    ui.loginSubmit.classList.toggle("hidden", loading);
  }
  if (ui.loginProgress) {
    ui.loginProgress.classList.toggle("hidden", !loading);
  }
  if (statusText !== null || pct !== null) {
    setBootStatus(statusText ?? (ui.statusLine?.textContent || ""), pct);
  }
}

function setBootStatus(text, pct = null) {
  if (ui.statusLine) {
    ui.statusLine.textContent = text;
  }
  if (pct !== null && ui.progressFill) {
    ui.progressFill.style.width = `${Math.max(0, Math.min(100, pct))}%`;
  }
}

function showToast(text, persist = false) {
  if (!ui.toast) {
    return;
  }
  ui.toast.textContent = text;
  ui.toast.classList.remove("hidden");
  clearTimeout(showToast._timer);
  if (!persist) {
    showToast._timer = setTimeout(() => ui.toast.classList.add("hidden"), 2800);
  }
}

function focusCanvas() {
  if (ui.canvas) {
    ui.canvas.focus({ preventScroll: true });
  }
}

function authHeaders(extra = {}) {
  const h = { ...extra };
  if (sessionToken) {
    h.Authorization = `Bearer ${sessionToken}`;
  }
  return h;
}

async function apiPostJson(path, bodyObj) {
  const resp = await fetch(path, {
    method: "POST",
    headers: authHeaders({ "Content-Type": "application/json" }),
    body: JSON.stringify(bodyObj),
  });
  const text = await resp.text();
  let parsed = {};
  try {
    parsed = JSON.parse(text);
  } catch (_) {}
  if (!resp.ok) {
    const err = new Error(parsed.error || `HTTP ${resp.status}`);
    err.status = resp.status;
    err.code = parsed.code || "";
    err.username = parsed.username || "";
    throw err;
  }
  return { text, parsed };
}

function stopLoadingLeaseHeartbeat() {
  if (leaseRefreshTimer !== null) {
    clearInterval(leaseRefreshTimer);
    leaseRefreshTimer = null;
  }
}

function showLoginBlocked(reason, usernameHint = "") {
  applyRoomChatUiState({ visible: false });
  applyRoomUnicodeUiState(null);
  const msg = String(
    reason || "Account is already active in another tab or device. Close the other session first.",
  );
  stopLoadingLeaseHeartbeat();
  sessionBlocked = true;
  sessionBlockedReason = msg;
  ownsSessionClaim = false;
  wsConnected = false;
  try {
    if (isEngineReady()) {
      engRoomDisconnect();
    }
  } catch (_) {}
  setLoginLoading(false);
  if (ui.loginGate) {
    clearTimeout(hideLoginGateSmoothly._timer);
    ui.loginGate.classList.remove("hidden", "fading");
  }
  if (ui.loginUsername && !ui.loginUsername.value && usernameHint) {
    ui.loginUsername.value = usernameHint;
  }
  if (ui.loginError) {
    ui.loginError.textContent = msg;
    ui.loginError.classList.remove("hidden");
  }
}

function startLoadingLeaseHeartbeat() {
  stopLoadingLeaseHeartbeat();
  if (!sessionToken || !ownsSessionClaim) {
    return;
  }
  leaseRefreshTimer = setInterval(async () => {
    if (wsConnected || !ownsSessionClaim || sessionBlocked || !sessionToken) {
      stopLoadingLeaseHeartbeat();
      return;
    }
    try {
      await apiPostJson("/api/session/claim", { claimId: TAB_CLAIM_ID });
    } catch (err) {
      if (err && (err.status === 409 || err.code === "SESSION_ACTIVE")) {
        showLoginBlocked(err.message, err.username || activeProfile?.username || "");
      }
    }
  }, 4000);
}

function defaultSpeedChannelForProfile(prof) {
  if (!prof) return 0;
  if (prof.unlockAll) return 3;
  const lic = prof.licenseLevel | 0;
  if (lic >= 5) return 5;
  if (lic >= 4) return 3;
  return 0;
}

async function refreshLeaderboard(trackId, speedType) {
  if (!trackId || String(trackId).trim().toLowerCase() === "random") return;
  try {
    const resp = await fetch(
      `/api/tracks/${encodeURIComponent(trackId)}/leaderboard?speed=${speedType | 0}`,
      { headers: authHeaders() },
    );
    if (resp.ok) {
      const txt = await resp.text();
      if (isEngineReady()) {
        engApplyLeaderboardJson(txt);
      }
    }
  } catch (_) {}
}

function mixZeroCopyInto(dstL, dstR, frames, sampleRate, leadUs) {
  const mem = wasmMemory();
  if (!mem) {
    return kr_web_mix_audio(dstL, dstR, sampleRate | 0);
  }
  const voices = kr_web_mix_audio_into_buf(frames, sampleRate | 0, leadUs | 0);
  const buf = mem.buffer;
  const ptrL = kr_web_audio_out_l_ptr();
  const ptrR = kr_web_audio_out_r_ptr();
  dstL.set(new Float32Array(buf, ptrL, frames));
  dstR.set(new Float32Array(buf, ptrR, frames));
  return voices;
}

function pumpAudioRing() {
  if (
    workerActive ||
    audioMode !== "worklet" ||
    !audioRingCtrl ||
    !wasmReady ||
    !audioCtx ||
    audioCtx.state !== "running"
  ) {
    return;
  }
  const r = Atomics.load(audioRingCtrl, 0);
  const w = Atomics.load(audioRingCtrl, 1);
  const queued = (w - r) | 0;
  const freeSpace = AUDIO_RING_CAPACITY - queued;
  const targetNeed = AUDIO_RING_TARGET_FILL - queued;
  if (targetNeed < AUDIO_RING_REFILL_STEP || freeSpace < 128) {
    // Fast-path early exit BEFORE touching `performance.now()` or crossing into WASM!
    if (diagEnabled) {
      audioStats.state = audioCtx.state;
      audioStats.callbacks = Atomics.load(audioRingCtrl, 3) >>> 0;
      audioStats.underruns = Atomics.load(audioRingCtrl, 2) >>> 0;
      audioStats.workletNonZero = Atomics.load(audioRingCtrl, 4) >>> 0;
      audioStats.outChannels = Atomics.load(audioRingCtrl, 5) | 0;
      audioStats.muted = audioMuted;
    }
    return;
  }
  const now = performance.now();
  const cb = Atomics.load(audioRingCtrl, 3) >>> 0;
  if (cb !== audioWorkletLastCb) {
    audioWorkletLastCb = cb;
    audioWorkletLastCbAtMs = now;
  }
  if (diagEnabled) {
    audioStats.state = audioCtx.state;
    audioStats.callbacks = cb;
    audioStats.underruns = Atomics.load(audioRingCtrl, 2) >>> 0;
    audioStats.workletNonZero = Atomics.load(audioRingCtrl, 4) >>> 0;
    audioStats.outChannels = Atomics.load(audioRingCtrl, 5) | 0;
    audioStats.muted = audioMuted;
  }

  const frames = Math.min(targetNeed, freeSpace) & ~63;
  if (frames <= 0) {
    return;
  }
  lastAudioPumpMs = now;

  if (audioMuted) {
    const start = w & AUDIO_RING_MASK;
    const first = Math.min(frames, AUDIO_RING_CAPACITY - start);
    audioRingL.fill(0, start, start + first);
    audioRingR.fill(0, start, start + first);
    const rem = frames - first;
    if (rem > 0) {
      audioRingL.fill(0, 0, rem);
      audioRingR.fill(0, 0, rem);
    }
    Atomics.store(audioRingCtrl, 1, (w + frames) | 0);
    if (diagEnabled) {
      audioStats.activeVoices = kr_web_audio_voice_count();
    }
    return;
  }

  try {
    const sr = audioCtx.sampleRate | 0;
    const leadUs = sr > 0 ? Math.round((Math.max(0, queued) * 1_000_000) / sr) : 0;
    const voices = kr_web_mix_audio_into_buf(frames, sr, leadUs);
    audioStats.activeVoices = voices;
    const buf = wasmMemory().buffer;
    if (!cachedWasmF32 || cachedWasmF32.buffer !== buf) {
      cachedWasmF32 = new Float32Array(buf);
    }
    const offL = kr_web_audio_out_l_ptr() >>> 2;
    const offR = kr_web_audio_out_r_ptr() >>> 2;

    if (diagEnabled) {
      let pk = 0;
      for (let i = 0; i < frames; i += 16) {
        const a = Math.abs(cachedWasmF32[offL + i]);
        const b = Math.abs(cachedWasmF32[offR + i]);
        if (a > pk) pk = a;
        if (b > pk) pk = b;
      }
      audioStats.peak = pk;
    }

    // Allocation-free indexed copy (eliminates 2-4 temporary `.subarray()` Float32Array objects/refill)
    const start = w & AUDIO_RING_MASK;
    const first = Math.min(frames, AUDIO_RING_CAPACITY - start);
    const src = cachedWasmF32;
    const dstL = audioRingL;
    const dstR = audioRingR;
    for (let i = 0; i < first; i++) {
      dstL[start + i] = src[offL + i];
      dstR[start + i] = src[offR + i];
    }
    const rem = frames - first;
    for (let i = 0; i < rem; i++) {
      dstL[i] = src[offL + first + i];
      dstR[i] = src[offR + first + i];
    }
    Atomics.store(audioRingCtrl, 1, (w + frames) | 0);
    if (voices > 0) {
      audioStats.nonZeroCallbacks += 1;
    }
  } catch (err) {
    audioStats.lastError = String(err);
  }
}

// Bound privately into Rust via `kr_web_bind_host` (zero public `window` hook exposure).

function fallbackFromBrokenWorklet(reason) {
  audioStats.lastError = String(reason || "worklet fallback");
  if (workerActive) {
    // In Worker mode, audio runs via SharedArrayBuffer directly to AudioWorklet; ScriptProcessor cannot read Worker WASM memory.
    return;
  }
  if (audioKeepAliveSrc) {
    try {
      audioKeepAliveSrc.stop();
      audioKeepAliveSrc.disconnect();
    } catch (_) {}
    audioKeepAliveSrc = null;
  }
  if (audioWorkletNode) {
    try {
      audioWorkletNode.disconnect();
    } catch (_) {}
    audioWorkletNode = null;
  }
  audioMode = "none";
  attachScriptProcessorFallback();
}

function checkWorkletHealth() {
  if (audioMode !== "worklet" || !audioCtx || audioCtx.state !== "running" || !audioRingCtrl) {
    return;
  }
  const now = performance.now();
  const cb = Atomics.load(audioRingCtrl, 3) >>> 0;
  audioStats.callbacks = cb;
  if (cb !== audioWorkletLastCb) {
    audioWorkletLastCb = cb;
    audioWorkletLastCbAtMs = now;
    return;
  }
  const startRef = Math.max(audioWorkletAttachedAtMs, audioRunningSinceMs);
  if (cb === 0 && startRef > 0 && now - startRef > 900) {
    fallbackFromBrokenWorklet("worklet stalled (0 callbacks)");
  } else if (cb > 0 && audioWorkletLastCbAtMs > 0 && now - audioWorkletLastCbAtMs > 1800) {
    fallbackFromBrokenWorklet("worklet halted after idle");
  }
}

function attachScriptProcessorFallback() {
  if (!audioCtx || !audioGainNode || audioProcNode || audioWorkletNode) {
    return;
  }
  // 1024-frame ScriptProcessorNode (~21.3 ms @ 48 kHz) fallback for plain-HTTP LAN or stalled worklet.
  audioMode = "script_processor";
  audioStats.mode = audioMode;
  audioProcNode = audioCtx.createScriptProcessor(1024, 0, 2);
  audioProcNode.onaudioprocess = (ev) => {
    const left = ev.outputBuffer.getChannelData(0);
    const right = ev.outputBuffer.getChannelData(1);
    audioStats.callbacks += 1;
    audioStats.state = audioCtx.state;
    audioStats.sampleRate = audioCtx.sampleRate;
    audioStats.muted = audioMuted;
    if (!wasmReady || audioMuted) {
      left.fill(0);
      right.fill(0);
      audioStats.activeVoices = wasmReady ? kr_web_audio_voice_count() : 0;
      return;
    }
    try {
      const voices = mixZeroCopyInto(left, right, left.length, audioCtx.sampleRate, 0);
      audioStats.activeVoices = voices;
      if (diagEnabled) {
        let pk = 0;
        for (let i = 0; i < left.length; i += 16) {
          const a = Math.abs(left[i]);
          const b = Math.abs(right[i]);
          if (a > pk) pk = a;
          if (b > pk) pk = b;
        }
        audioStats.peak = pk;
      }
      if (voices > 0) {
        audioStats.nonZeroCallbacks += 1;
      }
    } catch (err) {
      left.fill(0);
      right.fill(0);
      audioStats.lastError = String(err);
    }
  };
  audioProcNode.connect(audioGainNode);
}

function ensureWebAudio() {
  const Ctx = window.AudioContext || window.webkitAudioContext;
  if (!Ctx) {
    return false;
  }
  try {
    if (!audioCtx) {
      // Avoid forcing `{ latencyHint: "interactive" }` which can fail silently on macOS Chrome
      // with Bluetooth / AirPods / external CoreAudio sinks; `"balanced"` negotiates a reliable
      // CoreAudio hardware buffer while our 53 ms SPSC ring absorbs render-thread jitter.
      try {
        audioCtx = new Ctx({ latencyHint: "balanced" });
      } catch (_) {
        audioCtx = new Ctx();
      }
      audioGainNode = audioCtx.createGain();
      audioGainNode.gain.value = audioMuted ? 0.0 : 1.0;
      audioGainNode.connect(audioCtx.destination);
      audioStats.destChannels = audioCtx.destination ? audioCtx.destination.channelCount | 0 : 0;
      if (diagEnabled && typeof audioCtx.createAnalyser === "function") {
        try {
          audioAnalyser = audioCtx.createAnalyser();
          audioAnalyser.fftSize = 256;
          audioAnalyserBuf = new Float32Array(audioAnalyser.fftSize);
          audioGainNode.connect(audioAnalyser);
        } catch (_) {}
      }
      audioCtx.onstatechange = () => {
        if (!audioCtx) return;
        audioStats.state = audioCtx.state;
        audioStats.sampleRate = audioCtx.sampleRate;
        if (audioCtx.state === "running") {
          audioRunningSinceMs = performance.now();
          audioWorkletLastCbAtMs = audioRunningSinceMs;
          pumpAudioRing();
        } else {
          audioRunningSinceMs = 0;
        }
        syncWorkerAudioState();
      };
      if (audioCtx.state === "running") {
        audioRunningSinceMs = performance.now();
      }
    }
    // Wait until WASM linear memory (or sharedAudioSab in Worker mode) is ready before locking in Worklet vs Fallback,
    // so early user-gesture unlock (e.g. clicking ENTER BOOM HILL on login) captures Chrome's
    // autoplay activation without prematurely bypassing AudioWorklet!
    const readyForAudioGraph = workerActive ? Boolean(sharedAudioSab) : Boolean(wasmReady && wasmMemory());
    if (!audioInitStarted && readyForAudioGraph) {
      audioInitStarted = true;
      const canUseWorkletSab =
        Boolean(self.crossOriginIsolated) &&
        typeof SharedArrayBuffer !== "undefined" &&
        Boolean(audioCtx.audioWorklet) &&
        (workerActive ? Boolean(sharedAudioSab) : Boolean(wasmMemory()));
      if (canUseWorkletSab) {
        const sab = sharedAudioSab || new SharedArrayBuffer(32 + AUDIO_RING_CAPACITY * 8);
        sharedAudioSab = sab;
        audioRingCtrl = new Int32Array(sab, 0, 8);
        audioRingL = new Float32Array(sab, 32, AUDIO_RING_CAPACITY);
        audioRingR = new Float32Array(sab, 32 + AUDIO_RING_CAPACITY * 4, AUDIO_RING_CAPACITY);
        audioCtx.audioWorklet
          .addModule(`./dist/aw.min.js?v=${BUILD_VERSION}`)
          .then(() => {
            if (!audioCtx || audioWorkletNode || audioProcNode) {
              return;
            }
            audioWorkletNode = new AudioWorkletNode(audioCtx, "kr-audio-ring", {
              numberOfInputs: 1,
              numberOfOutputs: 1,
              outputChannelCount: [2],
              processorOptions: { sab, capacity: AUDIO_RING_CAPACITY },
            });
            audioWorkletNode.onprocessorerror = (ev) => {
              fallbackFromBrokenWorklet(`worklet processorerror: ${ev?.message || ev}`);
            };
            // Feed a silent ConstantSourceNode keep-alive so Chrome's WebAudio graph optimizer
            // never prunes or suspends a 0-input AudioWorklet after idle silence in the room!
            if (typeof audioCtx.createConstantSource === "function") {
              try {
                audioKeepAliveSrc = audioCtx.createConstantSource();
                audioKeepAliveSrc.offset.value = 0;
                audioKeepAliveSrc.connect(audioWorkletNode);
                audioKeepAliveSrc.start();
              } catch (_) {}
            }
            audioWorkletNode.connect(audioGainNode);
            audioMode = "worklet";
            audioStats.mode = audioMode;
            audioWorkletAttachedAtMs = performance.now();
            if (audioCtx.state === "running" && audioRunningSinceMs === 0) {
              audioRunningSinceMs = audioWorkletAttachedAtMs;
            }
            audioWorkletLastCb = 0;
            audioWorkletLastCbAtMs = audioWorkletAttachedAtMs;
            pumpAudioRing();
            syncWorkerAudioState();
          })
          .catch((err) => {
            fallbackFromBrokenWorklet(`worklet fallback: ${err}`);
          });
      } else {
        attachScriptProcessorFallback();
      }
    }
    if (audioGainNode) {
      audioGainNode.gain.value = audioMuted ? 0.0 : 1.0;
    }
    if (audioCtx.state === "suspended" || audioCtx.state === "interrupted") {
      const p = audioCtx.resume();
      if (p && typeof p.then === "function") {
        p.then(() => {
          if (audioCtx) {
            audioStats.state = audioCtx.state;
            audioStats.sampleRate = audioCtx.sampleRate;
            if (audioCtx.state === "running") {
              audioRunningSinceMs = performance.now();
              audioWorkletLastCbAtMs = audioRunningSinceMs;
            }
          }
          pumpAudioRing();
          syncWorkerAudioState();
        }).catch(() => {});
      }
    } else {
      if (audioRunningSinceMs === 0) {
        audioRunningSinceMs = performance.now();
      }
      pumpAudioRing();
      syncWorkerAudioState();
    }
    audioStats.state = audioCtx.state;
    audioStats.sampleRate = audioCtx.sampleRate;
    return audioCtx.state === "running";
  } catch (err) {
    audioStats.lastError = `ensureWebAudio: ${err}`;
    return false;
  }
}

function toggleAudioMute() {
  if (!audioCtx || audioCtx.state !== "running") {
    audioMuted = false;
    audioPrefs.enabled = true;
    ensureWebAudio();
    campaignUi?.syncAudioPrefs?.({ ...audioPrefs, muted: audioMuted });
    showToast(i18n.t("web.audio_on"));
    return;
  }
  audioMuted = !audioMuted;
  audioPrefs.enabled = !audioMuted;
  if (audioGainNode) {
    audioGainNode.gain.value = audioMuted ? 0.0 : 1.0;
  }
  audioStats.muted = audioMuted;
  syncWorkerAudioState();
  campaignUi?.syncAudioPrefs?.({ ...audioPrefs, muted: audioMuted });
  showToast(audioMuted ? i18n.t("web.audio_muted") : i18n.t("web.audio_on"));
}

async function fetchDataBytes(fileName) {
  const url = `./data/${encodeURIComponent(fileName)}`;
  if ("caches" in window) {
    try {
      const cache = await caches.open(CACHE_NAME);
      const hit = await cache.match(url);
      if (hit && hit.ok) {
        return new Uint8Array(await hit.arrayBuffer());
      }
    } catch (_) {}
  }

  // Public, CDN-cacheable data packs: no per-request mask / auth header (same URL for all).
  const resp = await fetch(url);
  if (!resp.ok) {
    throw new Error(`Connection error (${resp.status})`);
  }
  const bytes = new Uint8Array(await resp.arrayBuffer());
  if ("caches" in window) {
    try {
      const cache = await caches.open(CACHE_NAME);
      await cache.put(
        url,
        new Response(bytes, { headers: { "Content-Type": "application/octet-stream" } }),
      );
    } catch (_) {}
  }
  return bytes;
}

async function fetchPacksParallel(names, concurrency = 6, onProgress = null) {
  const unique = [...new Set(names)];
  const results = new Array(unique.length);
  let cursor = 0;
  let done = 0;

  async function worker() {
    while (cursor < unique.length) {
      const idx = cursor++;
      const name = unique[idx];
      const data = await fetchDataBytes(name);
      results[idx] = { name, data };
      done += 1;
      if (onProgress) {
        onProgress(done, unique.length, name);
      }
    }
  }

  const workers = Array.from({ length: Math.min(concurrency, unique.length) }, () => worker());
  await Promise.all(workers);
  return results;
}

function friendlyAssetLabel(name) {
  const lower = String(name || "").toLowerCase();
  const themeName = (key) => i18n.themeName(key) || key.replace(/[_-]+/g, " ");
  if (lower.startsWith("track_common")) return i18n.t("web.loading_tracks");
  if (lower.startsWith("track_")) {
    const k = lower.slice(6).replace(/\.(rho|krp)$/, "").split("_")[0];
    return i18n.t("web.asset.loading_track", { theme: themeName(k) });
  }
  if (lower.startsWith("theme_common")) return i18n.t("web.loading_themes");
  if (lower.startsWith("theme_")) {
    const k = lower.slice(6).replace(/\.(rho|krp)$/, "").replace(/_p3587$/, "");
    return i18n.t("web.asset.loading_theme", { theme: themeName(k) });
  }
  if (lower.startsWith("sound_bgm_")) {
    const k = lower.slice(10).replace(/\.(rho|krp)$/, "");
    if (k === "main") return i18n.t("web.loading_soundtrack");
    return i18n.t("web.asset.loading_bgm", { theme: themeName(k) });
  }
  if (lower.startsWith("sound_fx_")) return i18n.t("web.loading_sound_effects");
  if (lower.startsWith("character_")) return i18n.t("web.loading_riders");
  if (lower.startsWith("kart")) return i18n.t("web.loading_karts");
  if (lower.startsWith("gui_") || lower.startsWith("stage_")) return i18n.t("web.loading_interface");
  if (lower.startsWith("effect") || lower.startsWith("item")) return i18n.t("web.loading_race_items");
  return i18n.t("web.loading_game_content");
}

// Bound privately to Rust WASM (`kr-web`) for Stage-2 lazy asset streaming on track select / race start.
async function fetchPacksForWasm(names) {
  showToast(i18n.t("web.loading_track_theme"), true);
  try {
    return await fetchPacksParallel(names, 4, (_done, _total, name) => {
      showToast(friendlyAssetLabel(name), true);
    });
  } finally {
    if (ui.toast) {
      ui.toast.classList.add("hidden");
    }
  }
}

// Bound privately to Rust WASM (`kr-web`) to fetch lightweight PNG track preview cards on demand.
async function fetchTrackPreviewsForWasm(folders) {
  const unique = [...new Set(folders)].filter(Boolean);
  const results = [];
  let cursor = 0;

  async function worker() {
    while (cursor < unique.length) {
      const folder = unique[cursor++];
      const url = `/api/tracks/${encodeURIComponent(folder)}/preview.png`;
      try {
        let bytes = null;
        if ("caches" in window) {
          try {
            const cache = await caches.open(CACHE_NAME);
            const hit = await cache.match(url);
            if (hit && hit.ok) {
              bytes = new Uint8Array(await hit.arrayBuffer());
            } else {
              const resp = await fetch(url);
              if (resp.ok) {
                await cache.put(url, resp.clone());
                bytes = new Uint8Array(await resp.arrayBuffer());
              }
            }
          } catch (_) {}
        }
        if (!bytes) {
          const resp = await fetch(url);
          if (resp.ok) {
            bytes = new Uint8Array(await resp.arrayBuffer());
          }
        }
        if (bytes && bytes.length > 0) {
          results.push({ folder, data: bytes });
        }
      } catch (_) {}
    }
  }

  const workers = Array.from({ length: Math.min(6, unique.length) }, () => worker());
  await Promise.all(workers);
  return results;
}

// Bound privately to Rust WASM (`kr-web`) to fetch Time Attack PB or #1 Server Record ghost replay.
async function fetchTrackGhostForWasm(trackId, speedType, target) {
  try {
    const resp = await fetch(
      `/api/tracks/${encodeURIComponent(trackId)}/ghost?speed=${speedType | 0}&target=${encodeURIComponent(target)}`,
      { headers: authHeaders() },
    );
    if (!resp.ok) {
      return null;
    }
    return new Uint8Array(await resp.arrayBuffer());
  } catch (_) {
    return null;
  }
}

function clearRoomQueryParam() {
  try {
    const url = new URL(window.location.href);
    if (url.searchParams.has("room")) {
      url.searchParams.delete("room");
      window.history.replaceState({}, "", url.toString());
    }
  } catch (_) {}
}

function buildRoomWsUrl() {
  const wsProto = window.location.protocol === "https:" ? "wss:" : "ws:";
  const claimQ = `claim=${encodeURIComponent(TAB_CLAIM_ID)}`;
  return sessionToken
    ? `${wsProto}//${window.location.host}/ws?token=${encodeURIComponent(sessionToken)}&${claimQ}`
    : `${wsProto}//${window.location.host}/ws?${claimQ}`;
}

function connectRoomWebSocket(initialRoom = "") {
  if (!isEngineReady() || !activeProfile) {
    return;
  }
  const wsUrl = buildRoomWsUrl();
  sessionBlocked = false;
  sessionBlockedReason = "";
  if (workerActive) {
    postWorkerMsg({
      type: "room_connect",
      wsUrl,
      initialRoom,
      username: activeProfile.username,
      kartFolder: activeProfile.equippedKartFolder || "practice0",
      kartId: activeProfile.equippedKartId ?? 0,
    });
    return;
  }
  try {
    kr_web_room_disconnect();
  } catch (_) {}
  try {
    kr_web_room_connect(
      wsUrl,
      initialRoom,
      activeProfile.username,
      activeProfile.equippedKartFolder || "practice0",
      activeProfile.equippedKartId ?? 0,
      handleRoomSocketEvent,
    );
  } catch (err) {
    console.warn("WebSocket room connect skipped:", err);
  }
}

async function performSignOut() {
  campaignUi?.closeAllToLobby?.();
  stopLoadingLeaseHeartbeat();
  sendTabByeBeacon();
  ownsSessionClaim = false;
  try {
    engRoomDisconnect();
  } catch (_) {}
  try {
    if (sessionToken) {
      await fetch("/api/auth/logout", {
        method: "POST",
        headers: authHeaders(),
      });
    }
  } catch (_) {}
  sessionToken = "";
  activeProfile = null;
  try {
    localStorage.removeItem(TOKEN_STORAGE_KEY);
  } catch (_) {}
  if (audioCtx && audioCtx.state === "running") {
    try {
      await audioCtx.suspend();
    } catch (_) {}
  }
  const cleanUrl = new URL(window.location.href);
  cleanUrl.searchParams.delete("room");
  cleanUrl.searchParams.delete("name");
  cleanUrl.searchParams.delete("logout");
  window.location.replace(cleanUrl.toString());
}

let tabByeSent = false;
function sendTabByeBeacon() {
  if (tabByeSent || !sessionToken || !ownsSessionClaim) {
    return;
  }
  tabByeSent = true;
  try {
    if (navigator.sendBeacon) {
      navigator.sendBeacon(
        `/api/ws/bye?token=${encodeURIComponent(sessionToken)}&claim=${encodeURIComponent(TAB_CLAIM_ID)}`,
      );
    }
  } catch (_) {}
}

function localizeRaceTransitionMode(mode) {
  const keyMap = {
    "SPEED SOLO": "ui.mode.speed_indi",
    "ITEM SOLO": "ui.mode.item_indi",
    "SPEED TEAM": "ui.mode.speed_team",
    "ITEM TEAM": "ui.mode.item_team",
    "LICENSE EXAM": "campaign.driver_license",
    "STORY MODE": "campaign.story_mode",
  };
  const key = keyMap[String(mode || "").toUpperCase()];
  return key ? i18n.t(key) : String(mode || "");
}

function localizeRaceTransitionStep(step) {
  const s = String(step || "");
  if (s.startsWith("Preparing race grid")) return i18n.t("web.step.preparing");
  if (s.startsWith("Fetching track ghost")) return i18n.t("web.step.fetching_ghost");
  const dl = s.match(/^Downloading (\d+)/);
  if (dl) return i18n.t("web.step.downloading", { count: dl[1] });
  if (s.startsWith("Compiling 3D circuit")) return i18n.t("web.step.compiling");
  if (s.startsWith("Assembling karts")) return i18n.t("web.step.assembling");
  if (s.startsWith("Synchronizing starting grid")) return i18n.t("web.step.syncing");
  const wait = s.match(/\((\d+\/\d+)\)/);
  if (s.startsWith("Waiting for all racers") && wait) {
    return i18n.t("web.step.waiting_racers", { progress: wait[1] });
  }
  if (s.startsWith("All racers loaded")) return i18n.t("web.step.all_loaded");
  if (s.startsWith("Starting grid ready")) return i18n.t("web.step.grid_ready");
  return s;
}

function hideLoginGateSmoothly() {
  if (!ui.loginGate || ui.loginGate.classList.contains("hidden")) return;
  if (ui.loginGate.classList.contains("fading")) return;
  clearTimeout(hideLoginGateSmoothly._timer);
  // Wait 2 compositor ticks after the WebGPU worker presents its initial Lobby frames so the
  // painted Lobby is guaranteed on-screen before fading `#login-gate` out (zero blackout!).
  requestAnimationFrame(() => {
    requestAnimationFrame(() => {
      if (!ui.loginGate || sessionBlocked || ui.loginGate.classList.contains("hidden")) return;
      ui.loginGate.classList.add("fading");
      hideLoginGateSmoothly._timer = setTimeout(() => {
        if (ui.loginGate && !sessionBlocked) {
          ui.loginGate.classList.add("hidden");
          ui.loginGate.classList.remove("fading");
        }
        focusCanvas();
      }, 220);
    });
  });
}

function updateRaceTransitionOverlay(st) {
  if (!ui.raceTransition) return;
  if (ui.raceTransitionDockTitle) {
    ui.raceTransitionDockTitle.textContent = i18n.t("web.loading_race_circuit");
  }
  if (st.active) {
    clearTimeout(updateRaceTransitionOverlay._hideTimer);
    const artIdx = pickRaceTransitionArtIndex(st.track, st.art);
    const artSrc = RACE_TRANSITION_ARTS[artIdx];
    if (ui.raceTransitionImg && ui.raceTransitionImg.dataset.art !== String(artIdx)) {
      ui.raceTransitionImg.dataset.art = String(artIdx);
      ui.raceTransitionImg.src = artSrc;
    }
    if (ui.raceTransitionTrack && st.track) {
      ui.raceTransitionTrack.textContent = String(st.track);
    }
    if (ui.raceTransitionMode && st.mode) {
      ui.raceTransitionMode.textContent = localizeRaceTransitionMode(st.mode);
    }
    const pct = Math.max(4, Math.min(100, Math.round(Number(st.pct || 0))));
    if (ui.raceTransitionFill) {
      ui.raceTransitionFill.style.width = `${pct}%`;
    }
    if (ui.raceTransitionPct) {
      ui.raceTransitionPct.textContent = `${pct}%`;
    }
    if (ui.raceTransitionStep && st.step) {
      ui.raceTransitionStep.textContent = localizeRaceTransitionStep(st.step);
    }
    ui.raceTransition.classList.remove("hidden", "fading");
  } else {
    if (ui.raceTransitionFill) {
      ui.raceTransitionFill.style.width = "100%";
    }
    if (ui.raceTransitionPct) {
      ui.raceTransitionPct.textContent = "100%";
    }
    if (ui.raceTransitionStep && st.step) {
      ui.raceTransitionStep.textContent = localizeRaceTransitionStep(st.step);
    }
    if (!ui.raceTransition.classList.contains("hidden")) {
      ui.raceTransition.classList.add("fading");
      clearTimeout(updateRaceTransitionOverlay._hideTimer);
      updateRaceTransitionOverlay._hideTimer = setTimeout(() => {
        if (ui.raceTransition) {
          ui.raceTransition.classList.add("hidden");
          ui.raceTransition.classList.remove("fading");
        }
        focusCanvas();
      }, 130);
    }
  }
}

let lastRaceTransitionActive = false;

function handleRustStatus(kind, payload) {
  if (kind === "clear_input") {
    clearRacingInputMask();
  } else if (kind === "race_transition") {
    try {
      const info = JSON.parse(payload);
      const isActive = Boolean(info && info.active);
      if (isActive && !lastRaceTransitionActive) {
        clearRacingInputMask();
      }
      lastRaceTransitionActive = isActive;
      updateRaceTransitionOverlay(info);
    } catch (_) {}
  } else if (kind === "ready") {
    if (sessionBlocked) {
      showLoginBlocked(sessionBlockedReason, activeProfile?.username || "");
      return;
    }
    stopLoadingLeaseHeartbeat();
    hideLoginGateSmoothly();
    if (ui.toast && !sessionBlocked) {
      clearTimeout(showToast._timer);
      ui.toast.classList.add("hidden");
    }
    if (!perfReadyAtMs) {
      perfReadyAtMs = performance.now();
    }
    try {
      const info = JSON.parse(payload || "{}");
      if (info && info.track) {
        preloadRaceArtForTrack(info.track);
      }
      if (info && info.backend === "WebGL2" && !perfHintDismissed && !perfHintShownReason) {
        clearTimeout(perfHintWebglTimer);
        perfHintWebglTimer = setTimeout(() => {
          if (gameRunning && !sessionBlocked) {
            showPerfBanner("webgl");
          }
        }, 1200);
      }
    } catch (_) {}
    warmAllRaceTransitionArtsIdle();
    if (!audioMuted) {
      ensureWebAudio();
      pumpAudioRing();
    }
    focusCanvas();
  } else if (kind === "session_blocked") {
    const reason = String(payload || "Account is already active in another session.");
    if (ui.loginGate && !ui.loginGate.classList.contains("hidden")) {
      showLoginBlocked(reason, activeProfile?.username || "");
    } else {
      sessionBlocked = true;
      sessionBlockedReason = reason;
      ownsSessionClaim = false;
      stopLoadingLeaseHeartbeat();
      showToast(reason, true);
    }
  } else if (kind === "lang_changed") {
    setLanguage(String(payload || "zh-CN"), false);
  } else if (kind === "loading") {
    const rawLoad = String(payload || "");
    const localizedPayload = rawLoad.toLowerCase().includes("boom hill")
      ? i18n.t("web.entering_boom_hill")
      : rawLoad;
    if (ui.loginGate && !ui.loginGate.classList.contains("hidden")) {
      setBootStatus(localizedPayload, 98);
    } else {
      showToast(localizedPayload, true);
    }
  } else if (kind === "error") {
    window.__krDiagLogError?.("engine", payload);
    showToast(i18n.t("web.toast.error", { msg: payload }), false);
  } else if (kind === "toggle_audio") {
    toggleAudioMute();
  } else if (kind === "audio_state") {
    try {
      const st = JSON.parse(payload);
      const enabled = !!st.enabled;
      audioMuted = !enabled;
      audioPrefs.enabled = enabled;
      if (Number.isFinite(st.master)) audioPrefs.master = st.master;
      if (Number.isFinite(st.bgm)) audioPrefs.bgm = st.bgm;
      if (Number.isFinite(st.sfx)) audioPrefs.sfx = st.sfx;
      if (typeof st.bgmMuted === "boolean") audioPrefs.bgmMuted = st.bgmMuted;
      if (typeof st.sfxMuted === "boolean") audioPrefs.sfxMuted = st.sfxMuted;
      if (enabled && (!audioCtx || audioCtx.state !== "running" || (isEngineReady() && !audioInitStarted))) {
        ensureWebAudio();
      }
      if (audioGainNode) {
        audioGainNode.gain.value = enabled ? 1.0 : 0.0;
      }
      audioStats.muted = audioMuted;
      syncWorkerAudioState();
      campaignUi?.syncAudioPrefs?.({ ...audioPrefs, muted: audioMuted });
    } catch (_) {}
  } else if (kind === "graphics_prefs") {
    try {
      const parsed = JSON.parse(payload);
      saveGraphicsPrefs(parsed);
      if (parsed && typeof parsed.driftKey === "string" && typeof parsed.itemKey === "string") {
        controlBindings = {
          driftKey: parsed.driftKey || DEFAULT_DRIFT_KEY,
          itemKey: parsed.itemKey || DEFAULT_ITEM_KEY,
        };
        syncFullscreenKeyboardLock();
        inputSabMask &= ~((1 << 8) | (1 << 9) | (1 << 11) | (1 << 12));
        if (inputSabI32) {
          Atomics.store(inputSabI32, 0, inputSabMask);
          Atomics.add(inputSabI32, 5, 1);
        }
      }
    } catch (_) {}
  } else if (kind === "graphics_reload") {
    try {
      saveGraphicsPrefs(JSON.parse(payload));
    } catch (_) {}
    handleTabUnload();
    const nextUrl = new URL(window.location.href);
    for (const key of ["gpu", "scale", "fps", "aa", "aniso", "compose", "worker", "diag"]) {
      nextUrl.searchParams.delete(key);
    }
    if (nextUrl.toString() !== window.location.href) {
      window.location.replace(nextUrl.toString());
    } else {
      window.location.reload();
    }
  } else if (kind === "shop_buy") {
    try {
      const req = JSON.parse(payload);
      apiPostJson("/api/shop/buy", req)
        .then(({ text, parsed }) => {
          activeProfile = parsed;
          engApplyProfileJson(text);
          showToast(i18n.t("web.shop.purchased", { lucci: parsed.lucci }));
        })
        .catch((err) => {
          engShopError(String(err.message || err));
          showToast(String(err.message || err));
        });
    } catch (_) {}
  } else if (kind === "equip_loadout") {
    try {
      const req = JSON.parse(payload);
      apiPostJson("/api/profile/equip", req)
        .then(({ text, parsed }) => {
          activeProfile = parsed;
          engApplyProfileJson(text);
        })
        .catch(() => {});
    } catch (_) {}
  } else if (kind === "track_selected") {
    try {
      const req = JSON.parse(payload);
      preloadRaceArtForTrack(req.trackId);
      refreshLeaderboard(req.trackId, req.speedType);
    } catch (_) {}
  } else if (kind === "room_left") {
    clearRoomQueryParam();
    applyRoomChatUiState({ visible: false });
  } else if (kind === "room_chat_ui") {
    try {
      applyRoomChatUiState(JSON.parse(payload));
    } catch (_) {}
  } else if (kind === "room_unicode_ui") {
    try {
      applyRoomUnicodeUiState(JSON.parse(payload));
    } catch (_) {}
  } else if (kind === "room_chat_submit") {
    submitRoomChatInput();
  } else if (kind === "reconnect_ws") {
    if (ui.toast) {
      clearTimeout(showToast._timer);
      ui.toast.classList.add("hidden");
    }
    showToast(i18n.t("web.reconnecting"));
    connectRoomWebSocket("");
  } else if (kind === "sign_out") {
    applyRoomChatUiState({ visible: false });
    applyRoomUnicodeUiState(null);
    performSignOut();
  } else if (kind === "open_campaign") {
    try {
      const req = JSON.parse(payload);
      campaignUi?.open?.(req.mode === "license" ? "license" : "story");
    } catch (_) {
      campaignUi?.open?.("story");
    }
  } else if (kind === "mission_hud") {
    campaignUi?.handleMissionHud?.(payload);
  } else if (kind === "mission_action") {
    campaignUi?.handleMissionAction?.(payload);
  } else if (kind === "race_finished") {
    try {
      const req = JSON.parse(payload);
      apiPostJson("/api/runs", req)
        .then(({ parsed }) => {
          if (parsed.profile) {
            activeProfile = parsed.profile;
            engApplyProfileJson(JSON.stringify(parsed.profile));
          }
          refreshLeaderboard(req.trackId, req.speedType);
          const tag = parsed.isServerRecord
            ? i18n.t("web.new_1_record")
            : parsed.isPb
              ? i18n.t("web.new_personal_best")
              : i18n.t("web.race_complete");
          showToast(i18n.t("web.race.earned", { tag, lucci: parsed.lucciEarned }));
        })
        .catch((err) => {
          console.warn("run submit failed:", err);
        });
    } catch (_) {}
  }
}

function handleRoomSocketEvent(kind, payload) {
  if (kind === "ws_open") {
    wsConnected = true;
    ownsSessionClaim = true;
    stopLoadingLeaseHeartbeat();
  } else if (kind === "ws_closed") {
    wsConnected = false;
  } else if (kind === "session_blocked") {
    const reason = String(payload || "Account is already active in another session.");
    if (ui.loginGate && !ui.loginGate.classList.contains("hidden")) {
      showLoginBlocked(reason, activeProfile?.username || "");
    } else {
      sessionBlocked = true;
      sessionBlockedReason = reason;
      ownsSessionClaim = false;
      stopLoadingLeaseHeartbeat();
      showToast(reason, true);
    }
  } else if (kind === "room") {
    try {
      const msg = JSON.parse(payload);
      if (msg.kind === "snapshot" && msg.roomCode) {
        const url = new URL(window.location.href);
        if (url.searchParams.get("room") !== msg.roomCode) {
          url.searchParams.set("room", msg.roomCode);
          window.history.replaceState({}, "", url.toString());
        }
        if (msg.settings && msg.settings.trackId) {
          preloadRaceArtForTrack(msg.settings.trackId);
          refreshLeaderboard(msg.settings.trackId, msg.settings.speedType ?? 0);
        }
      }
    } catch (_) {}
  }
}

let cachedCanvasRect = ui.canvas ? ui.canvas.getBoundingClientRect() : { left: 0, top: 0, width: 960, height: 720 };
let cachedDpr = Math.max(1, window.devicePixelRatio || 1);
let lastDisplaySignature = "";

function getDisplaySignature() {
  const sw = (window.screen && window.screen.width) || 0;
  const sh = (window.screen && window.screen.height) || 0;
  const al = (window.screen && window.screen.availLeft) || 0;
  const at = (window.screen && window.screen.availTop) || 0;
  const dpr = Math.round((window.devicePixelRatio || 1) * 100);
  return `${sw}x${sh}@${al},${at}:${dpr}`;
}

function checkDisplayChange() {
  const sig = getDisplaySignature();
  if (!lastDisplaySignature) {
    lastDisplaySignature = sig;
    return false;
  }
  if (sig !== lastDisplaySignature) {
    lastDisplaySignature = sig;
    if (gameRunning) {
      refreshCanvasMetrics(true);
      engOnDisplayChange();
    }
    return true;
  }
  return false;
}

function refreshCanvasMetrics(notifyEngine) {
  cachedDpr = Math.max(1, window.devicePixelRatio || 1);
  if (ui.canvas) {
    cachedCanvasRect = ui.canvas.getBoundingClientRect();
  }
  const rawW = Math.max(320, Math.round((cachedCanvasRect.width || 960) * cachedDpr));
  const rawH = Math.max(240, Math.round((cachedCanvasRect.height || 720) * cachedDpr));
  if (notifyEngine && gameRunning) {
    engOnResize(rawW, rawH);
  }
  return [rawW, rawH];
}

function bindCanvasPointerListeners(canvas) {
  if (!canvas || canvas.dataset.krBound === "1") return;
  canvas.dataset.krBound = "1";
  const toPhys = (e) => {
    const r = cachedCanvasRect;
    return [
      (e.clientX - r.left) * cachedDpr,
      (e.clientY - r.top) * cachedDpr,
    ];
  };
  canvas.addEventListener("pointermove", (e) => {
    if (!gameRunning) return;
    const [px, py] = toPhys(e);
    engOnPointerMove(px, py);
  });
  canvas.addEventListener("pointerdown", (e) => {
    unlockWebAudioFromGesture();
    reconcileRacingModifiers(e);
    if (
      (ui.roomModalName && !ui.roomModalName.classList.contains("hidden")) ||
      (ui.roomModalPass && !ui.roomModalPass.classList.contains("hidden"))
    ) {
      syncDomRoomModalFieldsToEngine();
      if (document.activeElement === ui.roomModalName) ui.roomModalName.blur();
      if (document.activeElement === ui.roomModalPass) ui.roomModalPass.blur();
    }
    if (ui.roomChatInput && document.activeElement === ui.roomChatInput) {
      ui.roomChatInput.blur();
    }
    focusCanvas();
    if (!gameRunning) return;
    cachedCanvasRect = canvas.getBoundingClientRect();
    cachedDpr = Math.max(1, window.devicePixelRatio || 1);
    const [px, py] = toPhys(e);
    engOnPointerButton(e.button | 0, true, px, py);
  });
}

function ensureDirectInputBindings() {
  bindCanvasPointerListeners(ui.canvas);
  if (!window.__krDirectInputBound) {
    window.__krDirectInputBound = true;
    window.addEventListener("pointerup", (e) => {
      if (!gameRunning) return;
      engOnPointerButton(e.button | 0, false);
    });
    window.addEventListener("blur", () => {
      if (gameRunning) engOnBlur();
    });
    window.addEventListener("focus", () => {
      checkDisplayChange();
    });
    window.addEventListener("resize", () => {
      if (!checkDisplayChange()) {
        refreshCanvasMetrics(true);
      }
    });
    document.addEventListener("visibilitychange", () => {
      if (document.hidden && gameRunning) engOnBlur();
      else if (!document.hidden) checkDisplayChange();
    });
  }
  if (typeof ResizeObserver === "function" && !window.__krResizeObserver && ui.canvasFrame) {
    let lastCssW = 0;
    let lastCssH = 0;
    window.__krResizeObserver = new ResizeObserver((entries) => {
      const cr = entries[0] && entries[0].contentRect;
      if (!cr) return;
      const cw = Math.round(cr.width);
      const ch = Math.round(cr.height);
      if (cw > 0 && ch > 0 && (cw !== lastCssW || ch !== lastCssH)) {
        lastCssW = cw;
        lastCssH = ch;
        refreshCanvasMetrics(true);
      }
    });
    window.__krResizeObserver.observe(ui.canvasFrame);
  }
  const watchDpr = () => {
    const curDpr = window.devicePixelRatio || 1;
    const mq = window.matchMedia && window.matchMedia(`(resolution: ${curDpr}dppx)`);
    if (!mq) return;
    const onChange = () => {
      refreshCanvasMetrics(true);
      watchDpr();
    };
    if (typeof mq.addEventListener === "function") {
      mq.addEventListener("change", onChange, { once: true });
    }
  };
  if (!window.__krDprWatching) {
    window.__krDprWatching = true;
    watchDpr();
  }
}

function fallbackFromWorker(reason) {
  console.warn("Dedicated Worker fallback to Main Thread:", reason);
  diagState.workerFallbackReason = String(reason || "");
  window.__krDiagLogError?.("worker_fallback", reason);
  if (engineWorker) {
    try {
      engineWorker.terminate();
    } catch (_) {}
    engineWorker = null;
  }
  workerActive = false;
  workerWasmReady = false;
  workerFallbackForced = true;
  gameRunning = false;
  wsConnected = false;
  // Once transferControlToOffscreen() ran on the original <canvas>, it cannot acquire a main-thread GPU context.
  if (ui.canvas && ui.canvas.parentNode) {
    const fresh = document.createElement("canvas");
    fresh.id = "kartrider-canvas";
    fresh.tabIndex = 0;
    ui.canvas.parentNode.replaceChild(fresh, ui.canvas);
    ui.canvas = fresh;
    bindCanvasPointerListeners(ui.canvas);
  }
  if (activeProfile && !sessionBlocked) {
    bootGameWithProfile(activeProfile);
  }
}

async function bootGameWithProfile(profile) {
  activeProfile = profile;
  sessionBlocked = false;
  sessionBlockedReason = "";
  tabByeSent = false;
  // Ensure the active language bundle & theme names are loaded before displaying boot progress.
  await i18n.load(currentLang);
  if (ui.loginGate) {
    clearTimeout(hideLoginGateSmoothly._timer);
    ui.loginGate.classList.remove("hidden", "fading");
  }
  if (ui.loginError) {
    ui.loginError.classList.add("hidden");
  }
  if (ui.loginUsername && !ui.loginUsername.value) {
    ui.loginUsername.value = profile.username || "";
  }
  setLoginLoading(true, i18n.t("web.login.welcome", { name: profile.username }), 8);
  startLoadingLeaseHeartbeat();

  const params = new URLSearchParams(window.location.search);
  const savedGfx = loadGraphicsPrefs();
  const initialTrack = params.get("track") || "village_R01";
  const initialRoom = (params.get("room") || "").trim().toUpperCase();
  const rawGpuParam = (params.get("gpu") || "").trim().toLowerCase();
  const initialGpu =
    rawGpuParam ||
    (savedGfx?.gpuBackend === "webgpu" || savedGfx?.gpuBackend === "webgl2"
      ? savedGfx.gpuBackend
      : "auto");
  const isMacHost =
    /Macintosh|Mac OS X/i.test(navigator.userAgent || "") ||
    navigator.platform === "MacIntel";
  const rawScaleParam = (params.get("scale") || "").trim().toLowerCase();
  const initialScale =
    rawScaleParam ||
    (savedGfx?.scale && ["fast", "balanced", "crisp", "native"].includes(savedGfx.scale)
      ? savedGfx.scale
      : "balanced");
  const rawFpsParam = (params.get("fps") || "").trim().toLowerCase();
  const savedFps =
    savedGfx?.fpsMode &&
    ["auto", "vsync", "cap120", "cap60", "cap30", "unlocked"].includes(savedGfx.fpsMode)
      ? savedGfx.fpsMode
      : "";
  const isFirefox = /Firefox\//i.test(navigator.userAgent || "");
  const resolvedFpsBase = rawFpsParam || savedFps || "auto";
  const initialFps =
    resolvedFpsBase === "auto" && isFirefox ? "auto-ff" : resolvedFpsBase;
  const rawAaParam = (params.get("aa") || "").trim().toLowerCase();
  const initialAa = (() => {
    if (
      rawAaParam === "off" ||
      rawAaParam === "0" ||
      rawAaParam === "1" ||
      rawAaParam === "1x"
    ) {
      return "1";
    }
    if (rawAaParam === "4" || rawAaParam === "4x" || rawAaParam === "on") {
      return "4";
    }
    if (rawAaParam === "auto") {
      return "auto";
    }
    if (savedGfx?.msaa === 1) return "1";
    if (savedGfx?.msaa >= 2) return "4";
    return "auto";
  })();
  const rawAnisoParam = (params.get("aniso") || "").trim().toLowerCase();
  const initialAniso = (() => {
    if (rawAnisoParam === "off" || rawAnisoParam === "1" || rawAnisoParam === "1x") {
      return 1;
    }
    if (rawAnisoParam === "4" || rawAnisoParam === "4x") {
      return 4;
    }
    if (
      rawAnisoParam === "8" ||
      rawAnisoParam === "8x" ||
      rawAnisoParam === "16" ||
      rawAnisoParam === "16x"
    ) {
      return 8;
    }
    if (rawAnisoParam === "auto" || rawAnisoParam === "0") {
      return 0;
    }
    if (savedGfx?.aniso === 1 || savedGfx?.aniso === 4 || savedGfx?.aniso === 8) {
      return savedGfx.aniso;
    }
    return 0;
  })();

  // `?compose=0|1` forces VRAM offscreen composition off/on (default: automatic per GPU).
  const rawComposeParam = (params.get("compose") || "").trim().toLowerCase();
  const initialCompose =
    rawComposeParam === "0" || rawComposeParam === "off"
      ? 1
      : rawComposeParam === "1" || rawComposeParam === "on"
        ? 2
        : 0;

  // Pass raw DPR-scaled canvas pixels to Rust, which is the single source of truth for
  // resolution caps once it inspects the real GPU adapter (AMD/Intel Mac vs Apple Silicon).
  const syncCanvasBackingSize = () => {
    const [rawW, rawH] = refreshCanvasMetrics(false);
    const targetW = Math.max(16, Math.round(rawW));
    const targetH = Math.max(16, Math.round(rawH));
    if (ui.canvas.width !== targetW || ui.canvas.height !== targetH) {
      ui.canvas.width = targetW;
      ui.canvas.height = targetH;
    }
    return [rawW, rawH];
  };

  ensureDirectInputBindings();

  try {
    // Phase 3: Dedicated Web Worker + OffscreenCanvas + Lock-Free Input SAB + direct AudioWorklet SAB!
    if (canUseOffscreenWorker && !workerFallbackForced && !engineWorker) {
      const wasmBytes = await fetchDecryptedEngineBytes();
      if (sessionBlocked) return;

      if (!sharedAudioSab) {
        sharedAudioSab = new SharedArrayBuffer(32 + AUDIO_RING_CAPACITY * 8);
      }
      if (!inputSab) {
        // 256-byte Lock-Free SPSC DirectInput Event Ring (`sab[0..7]` state/cursors + `sab[8..40]` 32-entry ring)
        inputSab = new SharedArrayBuffer(256);
        inputSabI32 = new Int32Array(inputSab);
        // Start with UI active (1) so Lobby/Menu navigation flows until racing starts!
        Atomics.store(inputSabI32, 3, 1);
      }

      const [rawW, rawH] = syncCanvasBackingSize();
      const offscreen = ui.canvas.transferControlToOffscreen();
      const wk = new Worker(`./dist/wk.min.js?v=${BUILD_VERSION}`, { name: "kr-engine" });
      engineWorker = wk;
      workerActive = true;
      workerWasmReady = false;

      wk.onerror = (ev) => {
        fallbackFromWorker(ev?.message || "Worker script error");
      };
      wk.onmessage = (ev) => {
        const m = ev.data;
        if (!m || !m.type) return;
        switch (m.type) {
          case "wasm_ready":
            workerWasmReady = true;
            if (!audioMuted) ensureWebAudio();
            syncWorkerAudioState();
            refreshLeaderboard(initialTrack, defaultSpeedChannelForProfile(activeProfile));
            break;
          case "boot_status":
            if (m.kind === "tracks") {
              setBootStatus(i18n.t("web.loading_tracks_themes"), m.pct);
            } else if (m.kind === "pack") {
              setBootStatus(friendlyAssetLabel(m.name), m.pct);
            } else if (m.kind === "entering") {
              setBootStatus(i18n.t("web.entering_boom_hill"), m.pct);
              gameRunning = true;
              syncBackgroundWatchdog();
            }
            break;
          case "pack_toast":
            if (m.show) {
              showToast(
                m.name ? friendlyAssetLabel(m.name) : i18n.t("web.loading_track_theme"),
                true,
              );
            } else if (ui.toast) {
              ui.toast.classList.add("hidden");
            }
            break;
          case "status":
            handleRustStatus(m.kind, m.payload);
            break;
          case "room_event":
            handleRoomSocketEvent(m.kind, m.payload);
            break;
          case "mission_start_error":
            console.error("kr_web_start_mission failed (worker):", m.err);
            showToast(i18n.t("web.failed_to_start_mission_please_retry"));
            break;
          case "diag":
            if (window.__krOnWorkerDiag && m.workerDiag) {
              window.__krOnWorkerDiag(m.workerDiag);
            }
            break;
          case "gpu_health":
            if (m.report) {
              evaluateGpuHealthReport(m.report);
            }
            break;
          case "worker_failed":
            fallbackFromWorker(m.reason || "Worker GPU init failed");
            break;
        }
      };

      if (!audioMuted) {
        ensureWebAudio();
      }
      wk.postMessage(
        {
          type: "boot",
          origin: window.location.origin,
          sessionToken,
          allowWebglWorker: effectiveWorkerPref === "worker",
          diagEnabled,
          perfHintDismissed,
          lang: currentLang,
          profile,
          wsUrl: buildRoomWsUrl(),
          initialRoom,
          initialTrack,
          initialGpu,
          initialFps,
          initialScale,
          initialAa,
          initialAniso,
          initialCompose,
          initialDriftKey: controlBindings.driftKey,
          initialItemKey: controlBindings.itemKey,
          initialWorker: effectiveWorkerPref,
          isMacHost,
          corePacks: CORE_PACKS,
          rawW,
          rawH,
          offscreen,
          wasmBuffer: wasmBytes.buffer,
          audioSab: sharedAudioSab,
          inputSab,
          audioRunning: Boolean(audioCtx && audioCtx.state === "running" && audioMode === "worklet"),
          audioSampleRate: (audioCtx && audioCtx.sampleRate) || 48000,
          audioMuted,
        },
        [offscreen, wasmBytes.buffer],
      );
      return;
    }

    // Main-Thread Direct WebEngine path (`?worker=0` or browsers without OffscreenCanvas+SAB+WebGPU)
    if (!wasmReady) {
      const wasmBytes = await fetchDecryptedEngineBytes();
      if (sessionBlocked) return;
      wasmExports = await init({ module_or_path: wasmBytes });
      wasmBytes.fill(0);
      kr_web_bind_host(
        fetchPacksForWasm,
        fetchTrackPreviewsForWasm,
        fetchTrackGhostForWasm,
      );
      wasmReady = true;
    }
    if (sessionBlocked) return;
    kr_web_set_lang(currentLang);
    if (!audioMuted) {
      ensureWebAudio();
    }
    kr_web_apply_profile_json(JSON.stringify(profile));

    // Upgrade the HTTP loading lease into a live WebSocket right away (at 16% on the loading
    // page, BEFORE downloading `.rho` packs!) so any duplicate session is blocked immediately!
    connectRoomWebSocket(initialRoom);

    setBootStatus(i18n.t("web.loading_tracks_themes"), 16);
    const pkBytes = await fetchDataBytes("aaa.pk");
    if (sessionBlocked) return;
    const vfs = new KrWebVfs(pkBytes);
    let hasExpansionManifest = false;
    try {
      const extraPkBytes = await fetchDataBytes("extra.pk");
      if (sessionBlocked) return;
      vfs.merge_extra_manifest(extraPkBytes);
      hasExpansionManifest = true;
    } catch (_) {
      // Optional P3587 expansion manifest not present on server.
    }
    kr_web_set_host_os(Boolean(isMacHost));
    kr_web_set_msaa(
      initialAa === "1" ? 1 : initialAa === "4" ? 4 : 0,
    );
    kr_web_set_aniso(initialAniso);
    kr_web_set_offscreen_compose(initialCompose);
    kr_web_set_graphics_prefs(
      initialGpu,
      effectiveWorkerPref,
      Boolean(diagEnabled),
      controlBindings.driftKey,
      controlBindings.itemKey,
    );
    const equippedChar = (profile.equippedChar || "dao").toLowerCase();
    const equippedKartFolder = profile.equippedKartFolder || "practice0";

    // Stage 1: Mount slim core packs + player's own equipped character + initial room track.
    const metaPackNames = hasExpansionManifest
      ? ["etc.rho", "track_common.rho", "track_common_p3587.krp"]
      : ["etc.rho", "track_common.rho"];
    const metaPacks = await fetchPacksParallel(metaPackNames, 3);
    if (sessionBlocked) return;
    for (const p of metaPacks) {
      vfs.mount_pack(p.name, p.data);
    }
    const stage1Packs = [...CORE_PACKS, `character_${equippedChar}.rho`];
    const neededCore = stage1Packs.filter((p) => !vfs.has_pack(p));
    const neededTrack = Array.from(vfs.missing_packs_for_track(initialTrack));
    const allNeeded = [...new Set([...neededCore, ...neededTrack])];

    if (allNeeded.length > 0) {
      setBootStatus(i18n.t("web.loading_tracks_themes"), 22);
      const loaded = await fetchPacksParallel(allNeeded, 6, (done, total, name) => {
        if (sessionBlocked) return;
        const pct = Math.round(22 + (done / total) * 70);
        setBootStatus(friendlyAssetLabel(name), pct);
      });
      if (sessionBlocked) return;
      for (const item of loaded) {
        vfs.mount_pack(item.name, item.data);
      }
    }

    // Mount lightweight original 3D Award Pedestal assets (~64 KB total) into virtual memory VFS
    // so both Solo (1/2/3) and Team (冠军) post-race Award Podium stages render authentic meshes!
    try {
      const podiumFiles = [
        ["award_indi.1s", "vfs:stuff/award/board/award_indi.1s"],
        ["award_team.1s", "vfs:stuff/award/board/award_team.1s"],
        ["award_indi.png", "vfs:zeta/cn/ppl/result/default/award_indi.png"],
        ["award_team.png", "vfs:zeta/cn/ppl/result/default/award_team.png"],
        ["star_alpha.png", "vfs:stuff/award/effect/별알파.png"],
        ["tri_alpha.png", "vfs:stuff/award/effect/세모알파.png"],
      ];
      await Promise.all(
        podiumFiles.map(async ([name, vfsKey]) => {
          const resp = await fetch(`/api/podium_asset/${name}`);
          if (resp.ok) {
            const buf = new Uint8Array(await resp.arrayBuffer());
            vfs.mount_pack(vfsKey, buf);
          }
        })
      );
    } catch (_) {}
    if (sessionBlocked) return;

    // Fetch initial track leaderboard right away so Track Card shows PB & #1 Record!
    refreshLeaderboard(initialTrack, defaultSpeedChannelForProfile(activeProfile));

    // Ensure WebSocket is connected (no-op if early WS connection already opened cleanly).
    if (!wsConnected && !sessionBlocked) {
      connectRoomWebSocket(initialRoom);
    }
    if (sessionBlocked) return;

    syncCanvasBackingSize();

    if (sessionBlocked) return;
    if (diagEnabled) {
      kr_web_set_diag_raf_hook(recordDiagRafSample);
    }
    setBootStatus(i18n.t("web.entering_boom_hill"), 96);
    gameRunning = true;
    syncBackgroundWatchdog();
    const initialLic = Number(activeProfile?.licenseLevel || 0);
    const initialUnlockAll = !!activeProfile?.unlockAll;
    const initialSpeed = initialUnlockAll ? 3 : initialLic >= 5 ? 5 : initialLic >= 4 ? 3 : 0;
    vfs.start_game(
      "kartrider-canvas",
      initialTrack,
      "speed",
      initialSpeed,
      equippedKartFolder,
      0,
      initialGpu,
      initialFps,
      initialScale,
      handleRustStatus,
    );
  } catch (err) {
    stopLoadingLeaseHeartbeat();
    if (!sessionBlocked) {
      setBootStatus(
        i18n.t("web.unable_to_start_game_please_refresh_and_tr"),
        100,
      );
      console.error(err);
    }
  }
}

async function initAuthGate() {
  // Always bind the login form first so even if auto-login or auto-resume is blocked by an
  // active session on another tab/device, the player can close the other session and click PLAY
  // (or sign into a different rider account) immediately without refreshing!
  if (ui.loginForm && !ui.loginForm.dataset.bound) {
    ui.loginForm.dataset.bound = "1";
    ui.loginForm.addEventListener("submit", async (e) => {
      e.preventDefault();
      // Capture Chrome/Safari autoplay user-gesture synchronously on login submit before any `await`.
      unlockWebAudioFromGesture();
      if (ui.loginError) ui.loginError.classList.add("hidden");
      const username = (ui.loginUsername?.value || "").trim();
      const password = ui.loginPassword?.value || "";
      if (username.length < 2) {
        if (ui.loginError) {
          ui.loginError.textContent = i18n.t("web.username_must_be_at_least_2_characters");
          ui.loginError.classList.remove("hidden");
        }
        return;
      }
      setLoginLoading(true, i18n.t("web.connecting"), 4);
      try {
        const body = password
          ? { username, password, claimId: TAB_CLAIM_ID }
          : { username, claimId: TAB_CLAIM_ID };
        const { parsed } = await apiPostJson("/api/auth/login", body);
        sessionToken = parsed.token;
        ownsSessionClaim = true;
        try {
          localStorage.setItem(TOKEN_STORAGE_KEY, sessionToken);
        } catch (_) {}
        await bootGameWithProfile(parsed.profile);
      } catch (err) {
        if (err && (err.status === 409 || err.code === "SESSION_ACTIVE")) {
          showLoginBlocked(err.message, err.username || username);
        } else {
          setLoginLoading(false);
          if (ui.loginError) {
            ui.loginError.textContent = String(err.message || err);
            ui.loginError.classList.remove("hidden");
          }
        }
      }
    });
  }

  const params = new URLSearchParams(window.location.search);
  if (params.get("logout") === "1") {
    try {
      localStorage.removeItem(TOKEN_STORAGE_KEY);
      const cleanUrl = new URL(window.location.href);
      cleanUrl.searchParams.delete("logout");
      window.history.replaceState({}, "", cleanUrl.pathname + cleanUrl.search + cleanUrl.hash);
    } catch (_) {}
  }

  // 1) Auto-login via `?name=<USER>` query parameter if provided (handy for friend invite links).
  const urlName = (params.get("name") || "").trim();
  if (urlName.length >= 2) {
    try {
      const { parsed } = await apiPostJson("/api/auth/login", {
        username: urlName,
        claimId: TAB_CLAIM_ID,
      });
      sessionToken = parsed.token;
      ownsSessionClaim = true;
      try {
        localStorage.setItem(TOKEN_STORAGE_KEY, sessionToken);
      } catch (_) {}
      await bootGameWithProfile(parsed.profile);
      return;
    } catch (err) {
      if (err && (err.status === 409 || err.code === "SESSION_ACTIVE")) {
        showLoginBlocked(err.message, err.username || urlName);
        return;
      }
    }
  }

  // 2) Auto-resume existing session token from localStorage (instant zero-click return!).
  //    Passes `?claim=<TAB_CLAIM_ID>` so opening a 2nd tab in the same browser is blocked right
  //    here on the login page BEFORE downloading WASM or `.rho` packs!
  let saved = "";
  try {
    saved = localStorage.getItem(TOKEN_STORAGE_KEY) || "";
  } catch (_) {}
  if (saved) {
    sessionToken = saved;
    try {
      const resp = await fetch(`/api/profile?claim=${encodeURIComponent(TAB_CLAIM_ID)}`, {
        headers: authHeaders(),
      });
      if (resp.ok) {
        const prof = await resp.json();
        ownsSessionClaim = true;
        await bootGameWithProfile(prof);
        return;
      }
      if (resp.status === 409) {
        let parsed = {};
        try {
          parsed = await resp.json();
        } catch (_) {}
        // Keep `localStorage` intact because Tab 1 still owns that token; clear only this tab's memory!
        sessionToken = "";
        showLoginBlocked(parsed.error, parsed.username || "");
        return;
      }
    } catch (_) {}
    sessionToken = "";
  }

  // 3) Show ultra-thin username (+ optional password) login card — zero `.rho` packs downloaded yet!
  if (ui.loginGate) {
    clearTimeout(hideLoginGateSmoothly._timer);
    ui.loginGate.classList.remove("hidden", "fading");
  }
  if (ui.loginUsername) {
    ui.loginUsername.focus();
  }
}

function unlockWebAudioFromGesture() {
  if (audioMuted) {
    return;
  }
  if (audioCtx && audioCtx.state === "running" && audioInitStarted) {
    return;
  }
  const canInit = workerActive ? Boolean(sharedAudioSab) : wasmReady;
  if (!audioCtx || audioCtx.state !== "running" || (canInit && !audioInitStarted)) {
    ensureWebAudio();
  }
}

for (const evt of ["pointerdown", "pointerup", "mousedown", "click", "touchstart", "touchend"]) {
  window.addEventListener(evt, unlockWebAudioFromGesture, { capture: true, passive: true });
}

let roomChatComposing = false;
let roomChatCompEndMs = 0;
const renderedChatBubbles = new Map();

function submitRoomChatInput() {
  const inp = ui.roomChatInput;
  if (!inp) return;
  const text = inp.value.trim();
  inp.value = "";
  if (!text) return;
  try {
    engSendChat(text);
  } catch (err) {
    console.warn("kr_web_send_chat failed:", err);
  }
}

function applyRoomChatUiState(state) {
  const inp = ui.roomChatInput;
  const layer = ui.roomChatBubbles;
  if (!inp || !layer) return;
  const visible = Boolean(state && state.visible);
  if (!visible) {
    if (document.activeElement === inp) {
      inp.blur();
      focusCanvas();
    }
    inp.classList.add("hidden");
    layer.classList.add("hidden");
    if (renderedChatBubbles.size > 0) {
      layer.innerHTML = "";
      renderedChatBubbles.clear();
    }
    return;
  }
  inp.classList.remove("hidden");
  layer.classList.remove("hidden");
  const chatLang = state.lang || i18n.getLang();
  if (state.error) {
    inp.placeholder = String(state.error);
    inp.classList.add("has-error");
  } else {
    inp.placeholder = i18n.t("web.chat.placeholder", null, chatLang);
    inp.classList.remove("has-error");
  }
  const activeBubbles = Array.isArray(state.bubbles) ? state.bubbles : [];
  const keepIds = new Set();
  for (const b of activeBubbles) {
    const id = String(b.id);
    keepIds.add(id);
    let el = renderedChatBubbles.get(id);
    if (!el) {
      el = document.createElement("div");
      el.className = "room-chat-bubble";
      el.textContent = String(b.text || "");
      layer.appendChild(el);
      renderedChatBubbles.set(id, el);
    }
    const leftPct = Math.max(13, Math.min(87, (Number(b.x) / 800) * 100));
    const topPct = Math.max(11, Math.min(82, (Number(b.y) / 600) * 100));
    el.style.left = `${leftPct.toFixed(3)}%`;
    el.style.top = `${topPct.toFixed(3)}%`;
  }
  for (const [id, el] of renderedChatBubbles.entries()) {
    if (!keepIds.has(id)) {
      el.remove();
      renderedChatBubbles.delete(id);
    }
  }
}

if (ui.roomChatInput) {
  const inp = ui.roomChatInput;
  for (const evt of ["pointerdown", "mousedown", "click"]) {
    inp.addEventListener(evt, (e) => {
      e.stopPropagation();
    });
  }
  inp.addEventListener("compositionstart", () => {
    roomChatComposing = true;
  });
  inp.addEventListener("compositionend", () => {
    roomChatComposing = false;
    roomChatCompEndMs = performance.now();
  });
  inp.addEventListener("focus", () => {
    try {
      engSetChatFocused(true);
    } catch (_) {}
  });
  inp.addEventListener("blur", () => {
    roomChatComposing = false;
    try {
      engSetChatFocused(false);
    } catch (_) {}
  });
  inp.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (
      roomChatComposing ||
      e.isComposing ||
      e.keyCode === 229 ||
      performance.now() - roomChatCompEndMs < 40
    ) {
      return;
    }
    if (e.key === "Enter") {
      e.preventDefault();
      submitRoomChatInput();
    } else if (e.key === "Escape") {
      e.preventDefault();
      inp.blur();
      focusCanvas();
    }
  });
  for (const evt of ["keyup", "keypress"]) {
    inp.addEventListener(evt, (e) => {
      e.stopPropagation();
    });
  }
}

let roomModalComposing = false;
let roomModalCompEndMs = 0;
let roomModalOpenSeq = -1;
let roomModalPassClearSeq = -1;
let lastRoomModalFocusPass = false;
const renderedRoomLabels = new Map();

function clampUnicodeChars(str, maxChars) {
  const chars = Array.from(String(str || ""));
  return chars.length > maxChars ? chars.slice(0, maxChars).join("") : chars.join("");
}

function positionVirtualBox(el, rect) {
  if (!el || !Array.isArray(rect) || rect.length < 4) return;
  el.style.left = `${((Number(rect[0]) / 800) * 100).toFixed(4)}%`;
  el.style.top = `${((Number(rect[1]) / 600) * 100).toFixed(4)}%`;
  el.style.width = `${((Number(rect[2]) / 800) * 100).toFixed(4)}%`;
  el.style.height = `${((Number(rect[3]) / 600) * 100).toFixed(4)}%`;
}

function syncDomRoomModalFieldsToEngine(focusOverride = undefined) {
  const nameInp = ui.roomModalName;
  const passInp = ui.roomModalPass;
  const nameVisible = nameInp && !nameInp.classList.contains("hidden");
  const passVisible = passInp && !passInp.classList.contains("hidden");
  if (!nameVisible && !passVisible) return;
  const nameVal = nameVisible ? clampUnicodeChars(nameInp.value, 32) : undefined;
  const passVal = passVisible ? clampUnicodeChars(passInp.value, 24) : undefined;
  try {
    engSetRoomModalFields(nameVal, passVal, focusOverride);
  } catch (_) {}
}

function applyRoomUnicodeUiState(state) {
  const labelLayer = ui.roomNameLabels;
  const nameInp = ui.roomModalName;
  const passInp = ui.roomModalPass;

  // 1) Sync full-Unicode room name labels (Lobby cards, Room header, EnterPassword banner)
  if (labelLayer) {
    const labels = Array.isArray(state && state.labels) ? state.labels : [];
    if (labels.length === 0) {
      labelLayer.classList.add("hidden");
      if (renderedRoomLabels.size > 0) {
        labelLayer.innerHTML = "";
        renderedRoomLabels.clear();
      }
    } else {
      labelLayer.classList.remove("hidden");
      const keep = new Set();
      for (const lbl of labels) {
        const id = String(lbl.id || "");
        keep.add(id);
        let entry = renderedRoomLabels.get(id);
        if (!entry) {
          const el = document.createElement("div");
          const span = document.createElement("span");
          el.appendChild(span);
          labelLayer.appendChild(el);
          entry = { el, span };
          renderedRoomLabels.set(id, entry);
        }
        const styleClass =
          lbl.style === "room_header"
            ? "room-header"
            : lbl.style === "modal_banner"
              ? "modal-banner"
              : "lobby-card";
        entry.el.className = `room-name-label ${styleClass}`;
        positionVirtualBox(entry.el, [lbl.x, lbl.y, lbl.w, lbl.h]);
        entry.el.style.setProperty("--kr-fs", String(Number(lbl.fs) || 12.2));
        const txt = String(lbl.text || "");
        if (entry.span.textContent !== txt) {
          entry.span.textContent = txt;
        }
      }
      for (const [id, entry] of renderedRoomLabels.entries()) {
        if (!keep.has(id)) {
          entry.el.remove();
          renderedRoomLabels.delete(id);
        }
      }
    }
  }

  // 2) Sync native IME-capable modal inputs (CreateRoom / EditRoom / EnterPassword)
  const m = state && state.modal ? state.modal : null;
  if (!m) {
    const hadFocus =
      (nameInp && document.activeElement === nameInp) ||
      (passInp && document.activeElement === passInp);
    if (nameInp) nameInp.classList.add("hidden");
    if (passInp) passInp.classList.add("hidden");
    if (hadFocus) {
      if (document.activeElement && typeof document.activeElement.blur === "function") {
        document.activeElement.blur();
      }
      focusCanvas();
    }
    roomModalComposing = false;
    roomModalOpenSeq = -1;
    roomModalPassClearSeq = -1;
    return;
  }

  const hasName = Array.isArray(m.nameRect);
  const isNewOpen = m.openSeq !== roomModalOpenSeq;
  const passCleared = m.passClearSeq !== roomModalPassClearSeq;

  if (nameInp) {
    if (hasName) {
      positionVirtualBox(nameInp, m.nameRect);
      nameInp.placeholder = String(m.namePh || "");
      nameInp.classList.remove("hidden");
    } else {
      nameInp.classList.add("hidden");
    }
  }
  if (passInp) {
    positionVirtualBox(passInp, m.passRect);
    passInp.placeholder = String(m.passPh || "");
    const wantType = m.showPass ? "text" : "password";
    if (passInp.type !== wantType) {
      passInp.type = wantType;
    }
    passInp.classList.remove("hidden");
  }

  if (isNewOpen) {
    roomModalOpenSeq = m.openSeq;
    roomModalPassClearSeq = m.passClearSeq;
    roomModalComposing = false;
    if (nameInp && hasName) {
      nameInp.value = String(m.nameVal || "");
    }
    if (passInp) {
      passInp.value = String(m.passVal || "");
    }
    const target = m.focusPass || !hasName ? passInp : nameInp;
    if (target) {
      target.focus({ preventScroll: true });
      if (target.type === "text") {
        const len = target.value.length;
        try {
          target.setSelectionRange(len, len);
        } catch (_) {}
      }
    }
  } else {
    if (passCleared) {
      roomModalPassClearSeq = m.passClearSeq;
      if (passInp) passInp.value = "";
    }
    if (Boolean(m.focusPass) !== lastRoomModalFocusPass) {
      const target = m.focusPass || !hasName ? passInp : nameInp;
      if (target && document.activeElement !== target) {
        target.focus({ preventScroll: true });
      }
    }
  }
  lastRoomModalFocusPass = Boolean(m.focusPass);
}

for (const [inp, isPass, maxChars] of [
  [ui.roomModalName, false, 32],
  [ui.roomModalPass, true, 24],
]) {
  if (!inp) continue;
  for (const evt of ["pointerdown", "mousedown", "click"]) {
    inp.addEventListener(evt, (e) => {
      e.stopPropagation();
    });
  }
  inp.addEventListener("compositionstart", () => {
    roomModalComposing = true;
  });
  inp.addEventListener("compositionend", () => {
    roomModalComposing = false;
    roomModalCompEndMs = performance.now();
    const clamped = clampUnicodeChars(inp.value, maxChars);
    if (clamped !== inp.value) inp.value = clamped;
    syncDomRoomModalFieldsToEngine();
  });
  inp.addEventListener("input", () => {
    if (!roomModalComposing) {
      const clamped = clampUnicodeChars(inp.value, maxChars);
      if (clamped !== inp.value) inp.value = clamped;
    }
    syncDomRoomModalFieldsToEngine();
  });
  inp.addEventListener("focus", () => {
    lastRoomModalFocusPass = isPass;
    syncDomRoomModalFieldsToEngine(isPass);
  });
  inp.addEventListener("blur", () => {
    roomModalComposing = false;
    syncDomRoomModalFieldsToEngine();
  });
  inp.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (
      roomModalComposing ||
      e.isComposing ||
      e.keyCode === 229 ||
      performance.now() - roomModalCompEndMs < 40
    ) {
      return;
    }
    if (e.key === "Enter") {
      e.preventDefault();
      syncDomRoomModalFieldsToEngine();
      engSubmitRoomModal();
    } else if (e.key === "Escape") {
      e.preventDefault();
      inp.blur();
      focusCanvas();
      engCancelRoomModal();
    } else if (e.key === "Tab") {
      const nameVisible = ui.roomModalName && !ui.roomModalName.classList.contains("hidden");
      const passVisible = ui.roomModalPass && !ui.roomModalPass.classList.contains("hidden");
      if (nameVisible && passVisible) {
        e.preventDefault();
        const nextIsPass = !isPass;
        const nextInp = nextIsPass ? ui.roomModalPass : ui.roomModalName;
        lastRoomModalFocusPass = nextIsPass;
        syncDomRoomModalFieldsToEngine(nextIsPass);
        nextInp.focus({ preventScroll: true });
      }
    }
  });
  for (const evt of ["keyup", "keypress"]) {
    inp.addEventListener(evt, (e) => {
      e.stopPropagation();
    });
  }
}

bindCanvasPointerListeners(ui.canvas);

// Capture-phase unified keyboard fast-path: writes racing keys straight into the lock-free
// SharedArrayBuffer before bubble/DOM traversal, reconciles macOS modifier ground truth, and
// prevents browser/IME/AppKit defaults without intercepting DOM <input>/<textarea> typing or ⌘ shortcuts.
window.addEventListener(
  "keydown",
  (e) => {
    if (gameRunning || isEngineReady()) {
      unlockWebAudioFromGesture();
      const activeTag = document.activeElement && document.activeElement.tagName;
      const targetTag = e.target && e.target.tagName;
      const typingInDom =
        activeTag === "INPUT" ||
        activeTag === "TEXTAREA" ||
        targetTag === "INPUT" ||
        targetTag === "TEXTAREA";
      if (!typingInDom) {
        const code = resolveDomCode(e);
        const racingNow = isRacingInputActive();
        if (shouldPreventRacingKey(e, code, racingNow)) {
          e.preventDefault();
        }
        if (gameRunning) {
          reconcileRacingModifiers(e);
          const text =
            e.key && e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey ? e.key : "";
          engOnKey(code, text, true, Boolean(e.repeat));
        }
      }
    }
    if (e.key === "F11") {
      e.preventDefault();
      if (!document.fullscreenElement) {
        ui.canvasFrame.requestFullscreen().catch(() => {});
      } else {
        document.exitFullscreen().catch(() => {});
      }
    }
  },
  { capture: true },
);

window.addEventListener(
  "keyup",
  (e) => {
    if (!gameRunning) return;
    const code = resolveDomCode(e);
    reconcileRacingModifiers(e);
    const activeTag = document.activeElement && document.activeElement.tagName;
    const targetTag = e.target && e.target.tagName;
    const typingInDom =
      activeTag === "INPUT" ||
      activeTag === "TEXTAREA" ||
      targetTag === "INPUT" ||
      targetTag === "TEXTAREA";
    if (typingInDom) {
      // Never leave a previously held racing key stuck when focus moved into an <input>/<textarea>.
      const bit = resolveRacingSabBit(code);
      if (bit !== undefined && (inputSabMask & (1 << bit)) !== 0) {
        releaseStuckRacingBit(bit);
      }
      return;
    }
    if (shouldPreventRacingKey(e, code, isRacingInputActive())) {
      e.preventDefault();
    }
    engOnKey(code, "", false, false);
  },
  { capture: true },
);

function handleTabUnload() {
  stopLoadingLeaseHeartbeat();
  sendTabByeBeacon();
  if (ownsSessionClaim) {
    try {
      engRoomDisconnect();
    } catch (_) {}
  }
}

window.addEventListener("pagehide", handleTabUnload);
window.addEventListener("beforeunload", handleTabUnload);
window.addEventListener("pageshow", () => {
  tabByeSent = false;
});

// Dedicated 20 ms audio refill timer for Main-Thread Worklet mode (`!workerActive`).
// Decouples audio buffer refills from rAF cadence so audio never underruns in the lobby, during
// track loading, or under capped/slow frame rates (Worker mode runs its own 20 ms timer).
let mtAudioRefillTimer = null;
function syncMainThreadAudioRefillTimer() {
  const needTimer =
    !workerActive &&
    audioMode === "worklet" &&
    Boolean(audioCtx) &&
    audioCtx.state === "running";
  if (needTimer && !mtAudioRefillTimer) {
    mtAudioRefillTimer = setInterval(() => {
      if (!workerActive && wasmReady && audioMode === "worklet") {
        pumpAudioRing();
      }
    }, 20);
  } else if (!needTimer && mtAudioRefillTimer) {
    clearInterval(mtAudioRefillTimer);
    mtAudioRefillTimer = null;
  }
}

// Visibility-aware watchdog: only arm a 50 ms WS keep-alive before rAF starts or when hidden.
let bgWatchdogTimer = null;
function runWatchdogTick() {
  syncMainThreadAudioRefillTimer();
  if (workerActive) {
    checkWorkletHealth();
    return;
  }
  const now = performance.now();
  if (wasmReady && wsConnected && (!gameRunning || now - lastRafTickMs > 120)) {
    try {
      kr_web_room_ping_clock();
    } catch (_) {}
  }
  checkWorkletHealth();
}
function syncBackgroundWatchdog() {
  syncMainThreadAudioRefillTimer();
  const needFastKeepAlive = !workerActive && (document.hidden || !gameRunning);
  if (needFastKeepAlive && !bgWatchdogTimer) {
    bgWatchdogTimer = setInterval(runWatchdogTick, 50);
  } else if (!needFastKeepAlive && bgWatchdogTimer) {
    clearInterval(bgWatchdogTimer);
    bgWatchdogTimer = null;
  }
}
document.addEventListener("visibilitychange", syncBackgroundWatchdog);
syncBackgroundWatchdog();
setInterval(() => {
  checkDisplayChange();
  syncMainThreadAudioRefillTimer();
  if (workerActive) {
    if (audioMode === "worklet" && audioCtx && audioCtx.state === "running") {
      checkWorkletHealth();
    }
    return;
  }
  if (!bgWatchdogTimer) {
    const now = performance.now();
    if (now - lastRafTickMs > 500) {
      runWatchdogTick();
    } else if (audioMode === "worklet" && audioCtx && audioCtx.state === "running") {
      checkWorkletHealth();
    }
  }
}, 1000);

initAuthGate();
