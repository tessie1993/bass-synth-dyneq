// Inline AudioWorkletProcessor source string for zero-server Blob URL loading.
// Holds the one engine. The page sends { calls: [{ call, args, put, out, len, mul, need, midi }], id, seq, tick }:
// each call runs exports[call](host, ...args), where host is the history host for hist_* and the engine otherwise
// ('E' in args is the engine, '$' the previous call's result). put copies bytes in before the call, out copies a
// result buffer back. Every tick carries telemetry and the full param snapshot.

export const WORKLET_PROCESSOR_SOURCE = `
const CALLABLE = /^(engine|hist|mod|mix|midi|env|patch_file|capture)_/;
const BLOCKED = /^(engine_create|engine_destroy|engine_process|hist_create|hist_destroy)$/;

class BassSynthWorkletProcessor extends AudioWorkletProcessor {
  constructor(options) {
    super();
    this.ex = null;
    this.ptr = 0;
    this.hist = 0;
    this.ack = 0;
    this.pending = [];
    this.capturing = false;
    this.blockCounter = 0;
    this.telemetryEvery = Math.max(1, Math.round(sampleRate / (128 * 30)));
    this.port.onmessage = (ev) => this._message(ev.data);
    const opts = options && options.processorOptions;
    if (opts && opts.wasmBytes) this._initWasm(opts.wasmBytes);
  }

  async _initWasm(wasmBytes) {
    try {
      const result = await WebAssembly.instantiate(wasmBytes, {});
      const ex = (result.instance || result).exports;
      const ptr = ex.engine_create(sampleRate);
      ex.engine_load_preset(ptr, 0);
      this.hist = ex.hist_create();
      ex.hist_slots_init(this.hist, ptr);
      this.ex = ex;
      this.ptr = ptr;
      this._tick(true);
      this.port.postMessage({ type: 'ready', sampleRate });
      const pending = this.pending;
      this.pending = [];
      pending.forEach((msg) => this._message(msg));
    } catch (err) {
      this.port.postMessage({ type: 'error', message: String(err && err.message ? err.message : err) });
    }
  }

  _f32(ptr, n) {
    return ptr ? new Float32Array(this.ex.memory.buffer, ptr, n) : new Float32Array(n);
  }

  _put(p) {
    const ex = this.ex;
    const d = p.data;
    if (p.to === 'ext') {
      this._f32(ex.engine_ext_pcm_ptr(this.ptr) + 4 * (p.at || 0), d.length).set(d);
    } else if (p.to === 'pcm') {
      this._f32(ex.engine_pcm_in_reserve(this.ptr, d.length), d.length).set(d);
    } else {
      const ptr = p.to === 'file' ? ex.patch_file_buf(this.ptr, d.length) : ex.engine_text_ptr(this.ptr);
      if (!ptr) throw new Error('File is too large');
      new Uint8Array(ex.memory.buffer, ptr, d.length).set(d);
    }
  }

  _out(c, r) {
    const ex = this.ex;
    const n = Math.max(0, c.len != null ? c.len : r * (c.mul || 1));
    if (c.out === 'text') return new Uint8Array(ex.memory.buffer, ex.engine_text_ptr(this.ptr), n).slice();
    if (c.out === 'file') return new Uint8Array(ex.memory.buffer, ex.patch_file_ptr(this.ptr), n).slice();
    return this._f32(c.out === 'ptr' ? r : ex.engine_ext_pcm_ptr(this.ptr), n).slice();
  }

  // Applies the [kind, a, b, c] rows midi_message left for one MIDI message and returns them.
  _midi(n) {
    const ex = this.ex;
    const rows = this._f32(ex.engine_ext_pcm_ptr(this.ptr), 4 * n).slice();
    for (let i = 0; i < rows.length; i += 4) {
      const a = rows[i + 1];
      const b = rows[i + 2];
      if (rows[i] === 1) ex.engine_note_on(this.ptr, a, b);
      else if (rows[i] === 2 && b < 0) ex.engine_note_off(this.ptr, a);
      else if (rows[i] === 2) ex.engine_note_off_vel(this.ptr, a, b);
      else if (rows[i] === 3) ex.engine_note_expression(this.ptr, a, b, rows[i + 3]);
      else if (rows[i] === 4) ex.engine_set_param(this.ptr, a, b);
      else if (rows[i] === 5) ex.engine_all_notes_off(this.ptr);
    }
    return rows;
  }

  _run(calls) {
    const ex = this.ex;
    const results = [];
    let prev = 0;
    for (const c of calls) {
      const fn = ex[c.call];
      if (typeof fn !== 'function' || !CALLABLE.test(c.call) || BLOCKED.test(c.call)) {
        throw new Error('Unknown engine call ' + c.call);
      }
      if (c.put) c.put.forEach((p) => this._put(p));
      const args = (c.args || []).map((a) => (a === 'E' ? this.ptr : a === '$' ? prev : a));
      const r = fn(c.call.startsWith('hist_') ? this.hist : this.ptr, ...args);
      prev = r;
      if (c.midi) results.push({ r, data: this._midi(r) });
      else if (c.out) results.push({ r, data: this._out(c, r) });
      else results.push(r);
      if (c.call === 'capture_start') this.capturing = true;
      if (c.call === 'capture_stop') {
        this.capturing = false;
        this._postCapture(true);
      }
      if (c.need && !(r > 0)) break;
    }
    return results;
  }

  _message(msg) {
    if (!msg || !Array.isArray(msg.calls)) return;
    if (!this.ptr) {
      this.pending.push(msg);
      return;
    }
    let results = null;
    let error = null;
    try {
      results = this._run(msg.calls);
    } catch (err) {
      error = String(err && err.message ? err.message : err);
    }
    if (msg.seq) this.ack = msg.seq;
    if (msg.tick) this._tick(true);
    if (msg.id) this.port.postMessage({ id: msg.id, results, error });
  }

  _tick(refresh) {
    const ex = this.ex;
    const p = this.ptr;
    if (refresh) ex.engine_refresh_telemetry(p);
    const telemetry = this._f32(ex.engine_telemetry_ptr(p), ex.engine_telemetry_len()).slice();
    const bandCurves = [];
    for (let b = 0; b < 7; b++) bandCurves.push(this._f32(ex.engine_band_curve_ptr(p, b), 128).slice());
    const rsCurve = this._f32(ex.engine_eq_curve_rs_ptr(p), 256).slice();
    const views = ex.mod_view(p);
    const modView = this._f32(ex.engine_ext_pcm_ptr(p), views).slice();
    const len = ex.engine_params_snapshot(p, this.hist);
    const snap = this._f32(ex.engine_params_snapshot_ptr(p), len).slice();
    this.port.postMessage({ type: 'tick', telemetry, bandCurves, rsCurve, modView, snap, ack: this.ack });
  }

  // Recording: hands the chunk the engine has collected (if one is due) to the main thread.
  _postCapture(done) {
    const ex = this.ex;
    const n = ex.capture_take(this.ptr);
    if (!n && !done) return;
    const l = this._f32(ex.capture_ptr(this.ptr, 0), n).slice();
    const r = this._f32(ex.capture_ptr(this.ptr, 1), n).slice();
    const msg = { type: 'capture', l, r, done };
    if (done) msg.dropped = ex.capture_dropped(this.ptr);
    this.port.postMessage(msg, [l.buffer, r.buffer]);
  }

  process(inputs, outputs) {
    const out = outputs[0];
    if (!out || out.length === 0) return true;
    const outL = out[0];
    const outR = out[1] || out[0];
    const frames = outL.length;
    if (!this.ptr) return true;

    const ex = this.ex;
    ex.engine_process(this.ptr, frames);
    if (!this.heap || this.heap.buffer !== ex.memory.buffer) this.heap = new Float32Array(ex.memory.buffer);
    const l = ex.engine_out_l_ptr(this.ptr) >>> 2;
    const r = ex.engine_out_r_ptr(this.ptr) >>> 2;
    outL.set(this.heap.subarray(l, l + frames));
    if (outR !== outL) outR.set(this.heap.subarray(r, r + frames));
    if (this.capturing) this._postCapture(false);
    while (ex.engine_param_notice(this.ptr) >= 0) {}

    this.blockCounter++;
    if (this.blockCounter >= this.telemetryEvery) {
      this.blockCounter = 0;
      this._tick(false);
    }
    return true;
  }
}

registerProcessor('bass-synth-worklet', BassSynthWorkletProcessor);
`;
