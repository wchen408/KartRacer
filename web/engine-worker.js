// Dedicated Off-Main-Thread Engine Worker for KartRider WebGPU (`OffscreenCanvas` + SAB).
// Runs WebAssembly physics/rendering, WebGPU submission, WebSocket multiplayer telemetry,
// ChaCha20 pack streaming, and AudioWorklet SharedArrayBuffer mixing completely off the Main UI Thread.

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
  kr_web_set_input_sab,
  kr_web_set_lang,
  kr_web_set_msaa,
  kr_web_set_room_modal_fields,
  kr_web_shop_error,
  kr_web_start_mission,
  kr_web_submit_room_modal,
  kr_web_cancel_room_modal,
} from "./pkg/kr_web.js?v=20261207-obf86";

const CACHE_NAME = "kartrider-rho-v4";
const AUDIO_RING_CAPACITY = 16384;
const AUDIO_RING_MASK = AUDIO_RING_CAPACITY - 1;
const AUDIO_RING_TARGET_FILL = 2048;
const AUDIO_RING_REFILL_STEP = 256;
const textEnc = new TextEncoder();

let wasmExports = null;
let wasmReady = false;
let gameRunning = false;
let engineReadySent = false;
let diagEnabled = false;
let sessionBlocked = false;
let wsConnected = false;
let originUrl = "";
let sessionToken = "";

let audioRingCtrl = null;
let audioRingL = null;
let audioRingR = null;
let audioRunning = false;
let audioSampleRate = 48000;
let audioMuted = false;
let cachedWasmF32 = null;
let lastAudioPumpMs = 0;
let lastRafTickMs = 0;
let audioVoices = 0;
let audioNonZero = 0;
let audioPeak = 0;
let audioErr = "";

const diagState = {
  gpuInfo: null,
  lastRafTs: 0,
  lastWall: 0,
  rafDts: [],
  wallDts: [],
  rafLateMs: [],
  workMs: [],
  gpuDoneMs: [],
  wbCalls: 0,
  subCalls: 0,
};
let gpuHealthStopped = false;
let gpuProbeInFlight = false;
let gpuHealthSamples = [];
let gpuHealthTimer = null;

function wasmMemory() {
  return wasmExports ? wasmExports[__KR_MEM_KEY] || wasmExports.memory : null;
}

function bytesToHex(u8) {
  let s = "";
  for (let i = 0; i < u8.length; i++) s += u8[i].toString(16).padStart(2, "0");
  return s;
}

function randomBytes(n) {
  const u8 = new Uint8Array(n);
  crypto.getRandomValues(u8);
  return u8;
}

function authHeaders(extra = {}) {
  return sessionToken ? { Authorization: `Bearer ${sessionToken}`, ...extra } : { ...extra };
}

// Compact RFC 6234 SHA-256 (matching main thread for ChaCha20 pack unmasking)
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
  const paddedLen = (len + 9 + 63) & ~63;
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

async function fetchDataBytes(fileName) {
  const url = `${originUrl}/data/${encodeURIComponent(fileName)}`;
  if (typeof caches !== "undefined") {
    try {
      const cache = await caches.open(CACHE_NAME);
      const hit = await cache.match(url);
      if (hit && hit.ok) {
        return new Uint8Array(await hit.arrayBuffer());
      }
    } catch (_) {}
  }
  const nonce = randomBytes(12);
  const nonceHex = bytesToHex(nonce);
  const resp = await fetch(url, { headers: authHeaders({ "X-KR-Mask": nonceHex }) });
  if (!resp.ok) throw new Error(`Connection error (${resp.status})`);
  const bytes = new Uint8Array(await resp.arrayBuffer());
  if (resp.headers.get("X-KR-Masked") === "1") {
    const key = sha256Sync(textEnc.encode(`kr-pack-v1|${sessionToken}|/data/${fileName}|${nonceHex}`));
    chacha20Xor(key, nonce, 1, bytes);
    key.fill(0);
  }
  if (typeof caches !== "undefined") {
    try {
      const cache = await caches.open(CACHE_NAME);
      await cache.put(url, new Response(bytes, { headers: { "Content-Type": "application/octet-stream" } }));
    } catch (_) {}
  }
  return bytes;
}

async function fetchPacksParallel(names, concurrency = 6, onProgress = null) {
  const unique = [...new Set(names)];
  const results = new Array(unique.length);
  let cursor = 0;
  let done = 0;
  async function runOne() {
    while (cursor < unique.length) {
      const idx = cursor++;
      const name = unique[idx];
      const data = await fetchDataBytes(name);
      results[idx] = { name, data };
      done += 1;
      if (onProgress) onProgress(done, unique.length, name);
    }
  }
  await Promise.all(Array.from({ length: Math.min(concurrency, unique.length) }, runOne));
  return results;
}

async function fetchPacksForWasm(names) {
  self.postMessage({ type: "pack_toast", show: true, name: "" });
  try {
    return await fetchPacksParallel(names, 4, (_d, _t, name) => {
      self.postMessage({ type: "pack_toast", show: true, name });
    });
  } finally {
    self.postMessage({ type: "pack_toast", show: false, name: "" });
  }
}

async function fetchTrackPreviewsForWasm(folders) {
  const unique = [...new Set(folders)].filter(Boolean);
  const results = [];
  let cursor = 0;
  async function runOne() {
    while (cursor < unique.length) {
      const folder = unique[cursor++];
      const url = `${originUrl}/api/tracks/${encodeURIComponent(folder)}/preview.png`;
      try {
        let bytes = null;
        if (typeof caches !== "undefined") {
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
          if (resp.ok) bytes = new Uint8Array(await resp.arrayBuffer());
        }
        if (bytes && bytes.length > 0) results.push({ folder, data: bytes });
      } catch (_) {}
    }
  }
  await Promise.all(Array.from({ length: Math.min(6, unique.length) }, runOne));
  return results;
}

async function fetchTrackGhostForWasm(trackId, speedType, target) {
  try {
    const url = `${originUrl}/api/tracks/${encodeURIComponent(trackId)}/ghost?speed=${speedType | 0}&target=${encodeURIComponent(target)}`;
    const resp = await fetch(url, { headers: authHeaders() });
    if (!resp.ok) return null;
    return new Uint8Array(await resp.arrayBuffer());
  } catch (_) {
    return null;
  }
}

// Allocation-free direct AudioWorklet SharedArrayBuffer ring pump inside the Worker thread!
function pumpAudioRing() {
  if (!audioRunning || !audioRingCtrl || !wasmReady) {
    return;
  }
  const r = Atomics.load(audioRingCtrl, 0);
  const w = Atomics.load(audioRingCtrl, 1);
  const queued = (w - r) | 0;
  const freeSpace = AUDIO_RING_CAPACITY - queued;
  const targetNeed = AUDIO_RING_TARGET_FILL - queued;
  if (targetNeed < AUDIO_RING_REFILL_STEP || freeSpace < 128) {
    return;
  }
  const now = performance.now();
  const frames = Math.min(targetNeed, freeSpace) & ~63;
  if (frames <= 0) return;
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
    if (diagEnabled) audioVoices = kr_web_audio_voice_count();
    return;
  }

  try {
    const sr = audioSampleRate | 0;
    const leadUs = sr > 0 ? Math.round((Math.max(0, queued) * 1_000_000) / sr) : 0;
    const voices = kr_web_mix_audio_into_buf(frames, sr, leadUs);
    audioVoices = voices;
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
      audioPeak = pk;
    }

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
    if (voices > 0) audioNonZero += 1;
  } catch (err) {
    audioErr = String(err);
  }
}

function summarize(arr) {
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

function installWorkerGpuProbe() {
  if (!self.navigator || !self.navigator.gpu) return;
  const origReq = self.navigator.gpu.requestAdapter.bind(self.navigator.gpu);
  self.navigator.gpu.requestAdapter = async (opts) => {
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
            typeof self.navigator.gpu.getPreferredCanvasFormat === "function"
              ? self.navigator.gpu.getPreferredCanvasFormat()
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
            !diagEnabled && !gpuHealthStopped && !gpuProbeInFlight && submitSeq % 30 === 0;
          const t0 = sampleDiag || sampleHealth ? performance.now() : 0;
          origSub(cbs);
          if (sampleDiag || sampleHealth) {
            if (sampleHealth) gpuProbeInFlight = true;
            dev.queue
              .onSubmittedWorkDone()
              .then(() => {
                const dt = performance.now() - t0;
                if (sampleDiag) diagState.gpuDoneMs.push(dt);
                if (sampleHealth && !gpuHealthStopped) gpuHealthSamples.push(dt);
              })
              .catch(() => {})
              .finally(() => {
                if (sampleHealth) gpuProbeInFlight = false;
              });
          }
        };
        return dev;
      };
    }
    return ad;
  };
}

function handleRoomSocketEvent(kind, payload) {
  if (kind === "ws_open") wsConnected = true;
  else if (kind === "ws_closed") wsConnected = false;
  else if (kind === "session_blocked") {
    wsConnected = false;
    sessionBlocked = true;
  }
  self.postMessage({ type: "room_event", kind, payload });
}

function handleEngineStatus(kind, payload) {
  if (kind === "ready") {
    engineReadySent = true;
  } else if (kind === "error" && !engineReadySent) {
    self.postMessage({ type: "worker_failed", reason: String(payload || "GPU init failed") });
    return;
  }
  self.postMessage({ type: "status", kind, payload });
}

async function bootWorker(msg) {
  try {
    if ((!self.navigator || !self.navigator.gpu) && !msg.allowWebglWorker) {
      self.postMessage({ type: "worker_failed", reason: "navigator.gpu unavailable in Worker" });
      return;
    }
    originUrl = msg.origin;
    sessionToken = msg.sessionToken || "";
    diagEnabled = Boolean(msg.diagEnabled);
    gpuHealthStopped = Boolean(msg.perfHintDismissed);
    audioRunning = Boolean(msg.audioRunning);
    audioSampleRate = msg.audioSampleRate || 48000;
    audioMuted = Boolean(msg.audioMuted);

    if (msg.audioSab) {
      audioRingCtrl = new Int32Array(msg.audioSab, 0, 8);
      audioRingL = new Float32Array(msg.audioSab, 32, AUDIO_RING_CAPACITY);
      audioRingR = new Float32Array(msg.audioSab, 32 + AUDIO_RING_CAPACITY * 4, AUDIO_RING_CAPACITY);
    }

    if (diagEnabled || !gpuHealthStopped) {
      installWorkerGpuProbe();
    }

    const wasmBytes = new Uint8Array(msg.wasmBuffer);
    wasmExports = await init({ module_or_path: wasmBytes });
    wasmBytes.fill(0);

    if (msg.inputSab) {
      kr_web_set_input_sab(new Int32Array(msg.inputSab));
    }

    kr_web_bind_host(
      fetchPacksForWasm,
      fetchTrackPreviewsForWasm,
      fetchTrackGhostForWasm,
    );
    wasmReady = true;
    self.postMessage({ type: "wasm_ready" });

    if (diagEnabled) {
      kr_web_set_diag_raf_hook((ts, t0, work) => {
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
      });
      setInterval(() => {
        if (!wasmReady) return;
        let rust = null;
        try {
          const raw = kr_web_perf_snapshot();
          if (raw) rust = JSON.parse(raw);
        } catch (_) {}
        const framesN = Math.max(1, diagState.rafDts.length);
        const wbPerFrame = +(diagState.wbCalls / framesN).toFixed(2);
        const subPerFrame = +(diagState.subCalls / framesN).toFixed(2);
        const bgmActive = Boolean(kr_web_audio_bgm_active());
        const voicesNow = kr_web_audio_voice_count();
        const mem = self.performance && self.performance.memory;
        const workerHeapMB = mem ? +(mem.usedJSHeapSize / (1024 * 1024)).toFixed(1) : null;
        self.postMessage({
          type: "diag",
          workerDiag: {
            workerMode: true,
            gpu: diagState.gpuInfo,
            rust,
            wbPerFrame,
            subPerFrame,
            rafDt: summarize(diagState.rafDts),
            wallDt: summarize(diagState.wallDts),
            rafLateMs: summarize(diagState.rafLateMs),
            workMs: summarize(diagState.workMs),
            gpuDoneMs: summarize(diagState.gpuDoneMs),
            workerHeapMB,
            audioVoices: voicesNow || audioVoices,
            audioBgmActive: bgmActive,
            audioNonZero,
            audioPeak: +audioPeak.toFixed(4),
            audioErr,
          },
        });
        diagState.rafDts = [];
        diagState.wallDts = [];
        diagState.rafLateMs = [];
        diagState.workMs = [];
        diagState.gpuDoneMs = [];
        diagState.wbCalls = 0;
        diagState.subCalls = 0;
      }, 2500);
    } else if (!gpuHealthStopped) {
      gpuHealthTimer = setInterval(() => {
        if (gpuHealthStopped || !wasmReady) return;
        const samples = gpuHealthSamples;
        gpuHealthSamples = [];
        if (samples.length < 3) return;
        let rust = null;
        try {
          const raw = kr_web_perf_snapshot();
          if (raw) rust = JSON.parse(raw);
        } catch (_) {}
        if (!rust) return;
        self.postMessage({
          type: "gpu_health",
          report: {
            backend: rust.backend,
            fps: rust.fps,
            pacerHz: rust.pacerHz,
            menuOpen: rust.menuOpen,
            fallback: Boolean(diagState.gpuInfo && diagState.gpuInfo.fallback),
            gpuDoneMs: summarize(samples),
          },
        });
      }, 3000);
    }

    kr_web_set_lang(msg.lang || "zh");
    kr_web_apply_profile_json(JSON.stringify(msg.profile));

    // Early WebSocket connect (upgrades HTTP loading lease immediately inside Worker!)
    if (msg.wsUrl) {
      try {
        kr_web_room_connect(
          msg.wsUrl,
          msg.initialRoom || "",
          msg.profile.username,
          msg.profile.equippedKartFolder || "practice0",
          msg.profile.equippedKartId ?? 0,
          handleRoomSocketEvent,
        );
      } catch (_) {}
    }

    self.postMessage({ type: "boot_status", kind: "tracks", pct: 16 });
    const pkBytes = await fetchDataBytes("aaa.pk");
    if (sessionBlocked) return;
    const vfs = new KrWebVfs(pkBytes);
    let hasExpansionManifest = false;
    try {
      const extraPkBytes = await fetchDataBytes("extra.pk");
      if (sessionBlocked) return;
      vfs.merge_extra_manifest(extraPkBytes);
      hasExpansionManifest = true;
    } catch (_) {}

    kr_web_set_host_os(Boolean(msg.isMacHost));
    kr_web_set_msaa(
      msg.initialAa === "1" ? 1 : msg.initialAa === "4" ? 4 : 0,
    );
    kr_web_set_aniso(Number(msg.initialAniso || 0));
    kr_web_set_offscreen_compose(Number(msg.initialCompose || 0));
    kr_web_set_graphics_prefs(
      msg.initialGpu || "auto",
      msg.initialWorker || "auto",
      Boolean(msg.diagEnabled),
    );
    const equippedChar = (msg.profile.equippedChar || "dao").toLowerCase();
    const equippedKartFolder = msg.profile.equippedKartFolder || "practice0";

    const metaPackNames = hasExpansionManifest
      ? ["etc.rho", "track_common.rho", "track_common_p3587.krp"]
      : ["etc.rho", "track_common.rho"];
    const metaPacks = await fetchPacksParallel(metaPackNames, 3);
    if (sessionBlocked) return;
    for (const p of metaPacks) vfs.mount_pack(p.name, p.data);

    const stage1Packs = [...(msg.corePacks || []), `character_${equippedChar}.rho`];
    const neededCore = stage1Packs.filter((p) => !vfs.has_pack(p));
    const neededTrack = Array.from(vfs.missing_packs_for_track(msg.initialTrack));
    const allNeeded = [...new Set([...neededCore, ...neededTrack])];

    if (allNeeded.length > 0) {
      self.postMessage({ type: "boot_status", kind: "tracks", pct: 22 });
      const loaded = await fetchPacksParallel(allNeeded, 6, (done, total, name) => {
        if (sessionBlocked) return;
        const pct = Math.round(22 + (done / total) * 70);
        self.postMessage({ type: "boot_status", kind: "pack", name, pct });
      });
      if (sessionBlocked) return;
      for (const item of loaded) vfs.mount_pack(item.name, item.data);
    }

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
          const resp = await fetch(`${originUrl}/api/podium_asset/${name}`);
          if (resp.ok) {
            vfs.mount_pack(vfsKey, new Uint8Array(await resp.arrayBuffer()));
          }
        }),
      );
    } catch (_) {}
    if (sessionBlocked) return;

    self.postMessage({ type: "boot_status", kind: "entering", pct: 96 });
    gameRunning = true;
    const initialLic = Number(msg.profile.licenseLevel || 0);
    const initialUnlockAll = !!msg.profile.unlockAll;
    const initialSpeed = initialUnlockAll ? 3 : initialLic >= 5 ? 5 : initialLic >= 4 ? 3 : 0;

    vfs.start_game_offscreen(
      msg.offscreen,
      msg.rawW,
      msg.rawH,
      msg.initialTrack,
      "speed",
      initialSpeed,
      equippedKartFolder,
      0,
      msg.initialGpu,
      msg.initialFps,
      msg.initialScale,
      handleEngineStatus,
    );
  } catch (err) {
    self.postMessage({ type: "worker_failed", reason: String(err && err.message ? err.message : err) });
  }
}

// Dedicated 20 ms audio refill timer inside Worker (independent of rAF cadence, lobby & track loading).
// Keeps the 2048-sample (~42.7 ms @ 48 kHz) AudioWorklet ring buffer topped up with zero underruns
// while keeping audio mixing completely off the frame-render critical path.
setInterval(() => {
  if (wasmReady && audioRunning) {
    pumpAudioRing();
  }
}, 20);

// Quiet WS time-sync keepalive inside Worker (for lobby, loading, and backgrounded tabs).
setInterval(() => {
  if (!wasmReady || !wsConnected) return;
  try {
    kr_web_room_ping_clock();
  } catch (_) {}
}, 250);

self.onmessage = (ev) => {
  const m = ev.data;
  if (!m || !m.type) return;
  switch (m.type) {
    case "boot":
      bootWorker(m);
      break;
    case "resize":
      if (wasmReady) kr_web_on_resize(m.w | 0, m.h | 0);
      break;
    case "display_change":
      if (wasmReady) kr_web_on_display_change();
      break;
    case "pointer_move":
      if (wasmReady) kr_web_on_pointer_move(m.x, m.y);
      break;
    case "pointer_button":
      if (wasmReady) {
        if (typeof m.x === "number" && typeof m.y === "number") {
          kr_web_on_pointer_move(m.x, m.y);
        }
        kr_web_on_pointer_button(m.button | 0, Boolean(m.down));
      }
      break;
    case "key":
      if (wasmReady) kr_web_on_key(m.code || "", m.text || "", Boolean(m.down), Boolean(m.repeat));
      break;
    case "blur":
      if (wasmReady) kr_web_on_blur();
      break;
    case "audio_state":
      audioRunning = Boolean(m.running);
      if (m.sampleRate) audioSampleRate = m.sampleRate | 0;
      audioMuted = Boolean(m.muted);
      if (audioRunning) pumpAudioRing();
      break;
    case "set_lang":
      if (wasmReady) kr_web_set_lang(m.lang || "zh");
      break;
    case "apply_profile":
      if (wasmReady) kr_web_apply_profile_json(m.json);
      break;
    case "apply_leaderboard":
      if (wasmReady) kr_web_apply_leaderboard_json(m.json);
      break;
    case "shop_error":
      if (wasmReady) kr_web_shop_error(m.msg || "");
      break;
    case "start_mission":
      if (wasmReady) {
        try {
          kr_web_start_mission(m.json);
        } catch (err) {
          self.postMessage({ type: "mission_start_error", err: String(err) });
        }
      }
      break;
    case "return_to_lobby":
      if (wasmReady) kr_web_return_to_lobby();
      break;
    case "set_campaign_open":
      if (wasmReady) kr_web_set_campaign_open(Boolean(m.open));
      break;
    case "send_chat":
      if (wasmReady) kr_web_send_chat(m.text || "");
      break;
    case "set_chat_focused":
      if (wasmReady) kr_web_set_chat_focused(Boolean(m.focused));
      break;
    case "room_modal_fields":
      if (wasmReady) {
        kr_web_set_room_modal_fields(
          typeof m.name === "string" ? m.name : undefined,
          typeof m.password === "string" ? m.password : undefined,
          typeof m.focusPassword === "boolean" ? m.focusPassword : undefined,
        );
      }
      break;
    case "room_modal_submit":
      if (wasmReady) kr_web_submit_room_modal();
      break;
    case "room_modal_cancel":
      if (wasmReady) kr_web_cancel_room_modal();
      break;
    case "room_connect":
      if (wasmReady) {
        try {
          kr_web_room_disconnect();
        } catch (_) {}
        try {
          kr_web_room_connect(
            m.wsUrl,
            m.initialRoom || "",
            m.username,
            m.kartFolder,
            m.kartId,
            handleRoomSocketEvent,
          );
        } catch (_) {}
      }
      break;
    case "room_disconnect":
      if (wasmReady) {
        try {
          kr_web_room_disconnect();
        } catch (_) {}
      }
      break;
    case "room_ping_clock":
      if (wasmReady) {
        try {
          kr_web_room_ping_clock();
        } catch (_) {}
      }
      break;
    case "sync_stats_req":
      if (wasmReady) {
        try {
          self.postMessage({ type: "sync_stats_resp", id: m.id, json: kr_web_room_sync_stats() });
        } catch (_) {}
      }
      break;
    case "stop_gpu_health":
      gpuHealthStopped = true;
      gpuHealthSamples = [];
      if (gpuHealthTimer !== null) {
        clearInterval(gpuHealthTimer);
        gpuHealthTimer = null;
      }
      break;
  }
};
