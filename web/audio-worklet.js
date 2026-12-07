// Lock-free Single-Producer Single-Consumer (SPSC) SharedArrayBuffer AudioWorklet
// consumer for KartRider WebAssembly. Runs on the browser's dedicated real-time audio
// thread with zero main-thread callbacks, zero locks, and zero allocations per quantum.
//
// Control block (`Int32Array(sab, 0, 8)`, 32 bytes):
//   [0] read cursor (frames, updated by worklet)
//   [1] write cursor (frames, updated by main thread)
//   [2] underrun count
//   [3] total process() quanta callbacks
//   [4] non-zero output quanta count
//   [5] last output channel count
class KrAudioRingProcessor extends AudioWorkletProcessor {
  constructor(options) {
    super();
    const opts = (options && options.processorOptions) || {};
    const sab = opts.sab;
    this.capacity = opts.capacity || 16384;
    this.mask = this.capacity - 1;
    this.ctrl = new Int32Array(sab, 0, 8);
    this.ringL = new Float32Array(sab, 32, this.capacity);
    this.ringR = new Float32Array(sab, 32 + this.capacity * 4, this.capacity);
  }

  process(_inputs, outputs) {
    const out = outputs[0];
    if (!out || out.length === 0) {
      Atomics.add(this.ctrl, 3, 1);
      return true;
    }
    Atomics.store(this.ctrl, 5, out.length | 0);
    const outL = out[0];
    const outR = out.length >= 2 ? out[1] : null;
    const frames = outL.length;

    const r = Atomics.load(this.ctrl, 0);
    const w = Atomics.load(this.ctrl, 1);
    const avail = (w - r) | 0;
    const toRead = avail <= 0 ? 0 : avail < frames ? avail : frames;

    if (toRead > 0) {
      const start = r & this.mask;
      const first = Math.min(toRead, this.capacity - start);
      if (outR) {
        // Allocation-free direct indexed copy (avoids per-quantum `.subarray()` heap objects on
        // the real-time audio thread).
        const rL = this.ringL;
        const rR = this.ringR;
        for (let i = 0; i < first; i++) {
          outL[i] = rL[start + i];
          outR[i] = rR[start + i];
        }
        const rem = toRead - first;
        for (let i = 0; i < rem; i++) {
          outL[first + i] = rL[i];
          outR[first + i] = rR[i];
        }
      } else {
        // Mono output device fallback (e.g., Bluetooth HFP headset profile on macOS):
        // downmix L+R to mono instead of silently dropping audio.
        for (let i = 0; i < first; i++) {
          outL[i] = 0.5 * (this.ringL[start + i] + this.ringR[start + i]);
        }
        const rem = toRead - first;
        for (let i = 0; i < rem; i++) {
          outL[first + i] = 0.5 * (this.ringL[i] + this.ringR[i]);
        }
      }
      Atomics.store(this.ctrl, 0, (r + toRead) | 0);

      // Cheap sparse peak check (4 samples) so diagnostics can verify live non-zero worklet PCM.
      let peak = 0;
      for (let i = 0; i < toRead; i += 32) {
        const a = Math.abs(outL[i]);
        if (a > peak) peak = a;
      }
      if (peak > 1e-5) {
        Atomics.add(this.ctrl, 4, 1);
      }
    }

    if (toRead < frames) {
      outL.fill(0, toRead);
      if (outR) {
        outR.fill(0, toRead);
      }
      if ((w | 0) > 0) {
        Atomics.add(this.ctrl, 2, 1);
      }
    }
    Atomics.add(this.ctrl, 3, 1);
    return true;
  }
}

registerProcessor("kr-audio-ring", KrAudioRingProcessor);
