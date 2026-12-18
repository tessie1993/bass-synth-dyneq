// Inline AudioWorkletProcessor source string for zero-server Blob URL loading.
// Holds the one Rust engine. The page sends { calls: [{ call, args, put, out, len, mul, need }], id, seq, tick }:
// each call runs exports[call](host, ...args), where host is the history host for hist_* and the Rust engine otherwise
// ('E' in args is the Rust engine, '$' the previous call's result). put copies bytes in before the call, out copies a
// result buffer back. Inputs (engine_param_at, engine_param_toggle/step/pick, engine_knob, engine_wheel, engine_key, midi_message) queue in the
// Rust engine, which applies each at its sample; any other change first lets the queued inputs apply, and
// flush applies them at once (no blocks render while the audio is off). After each block (and each message) the
// Rust engine projects what the controls show; a non-empty patch list goes out with telemetry and the param report,
// and the next projection waits until the page says it drew that one ({ viewAck }). Nothing changed: nothing is sent.

export const WORKLET_PROCESSOR_SOURCE = `
const CALLABLE = /^(?:engine_|hist_|mod_|mix_|midi_|env_|patch_file_|capture_)/;
const BLOCKED = /^(engine_create|engine_destroy|engine_process|engine_clock|engine_report_due|engine_view_project|hist_create|hist_destroy)$/;
const INPUT = /^(engine_param_at|engine_param_toggle|engine_param_step|engine_param_pick|engine_param_hold|engine_param_hold_end|engine_knob|engine_eq_q_wheel|engine_pages_control|engine_pages_filter_pad|engine_pages_filter1_route|engine_wheel|engine_key|engine_time_ref|midi_message)$/;

class BassSynthWorkletProcessor extends AudioWorkletProcessor {
  constructor(options) {
    super();
    this.ex = null;
    this.ptr = 0;
    this.hist = 0;
    this.ack = 0;
    this.pending = [];
    this.capturing = false;
    this.viewWait = false;
    this.port.onmessage = (ev) => this._message(ev.data);
    const opts = options && options.processorOptions;
    this.eqBands = opts ? opts.eqBands : 0;
    this.curveBins = opts ? opts.curveBins : 0;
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
      ex.hist_set_clean(this.hist, ptr);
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
    } else if (p.to === 'wt') {
      // A wavetable transfer message; the Rust engine answers it in engine_wt_transfer_apply (null: refused there)
      const at = ex.engine_wt_transfer_buf(this.ptr, d.length);
      if (at) new Uint8Array(ex.memory.buffer, at, d.length).set(d);
    } else {
      const ptr = p.to === 'file' ? ex.patch_file_buf(this.ptr, d.length) : ex.engine_text_ptr(this.ptr);
      if (!ptr) throw new Error('File is too large');
      new Uint8Array(ex.memory.buffer, ptr, d.length).set(d);
    }
  }

  _out(c, r) {
    const ex = this.ex;
    const n = Math.max(0, c.len != null ? c.len : r * (c.mul || 1));
    if (c.out === 'text') return ((at) => new Uint8Array(ex.memory.buffer, at, n).slice())(ex.engine_text_ptr(this.ptr));
    if (c.out === 'file') return ((at) => new Uint8Array(ex.memory.buffer, at, n).slice())(ex.patch_file_ptr(this.ptr));
    return this._f32(c.out === 'ptr' ? r : ex.engine_ext_pcm_ptr(this.ptr), n).slice();
  }

  _run(calls, edits) {
    const ex = this.ex;
    const results = [];
    let prev = 0;
    let flushed = false;
    for (const c of calls) {
      const fn = ex[c.call];
      if (typeof fn !== 'function' || !CALLABLE.test(c.call) || BLOCKED.test(c.call)) {
        throw new Error('Unknown wasm call ' + c.call);
      }
      if (!flushed && !INPUT.test(c.call) && (edits || c.call.startsWith('hist_'))) {
        ex.engine_inputs_flush(this.ptr);
        flushed = true;
      }
      if (c.put) c.put.forEach((p) => this._put(p));
      const args = (c.args || []).map((a) => (a === 'E' ? this.ptr : a === '$' ? prev : a));
      const r = fn(c.call.startsWith('hist_') ? this.hist : this.ptr, ...args);
      prev = r;
      if (c.out) results.push({ r, data: this._out(c, r) });
      else results.push(r);
      if (c.call === 'capture_start' || c.call === 'capture_bounce') this.capturing = true;
      if (c.call === 'capture_stop') {
        this.capturing = false;
        this._postCapture(true);
      }
      if (c.need && !(r > 0)) break;
    }
    return results;
  }

  _message(msg) {
    if (msg && msg.viewAck) {
      this.viewWait = false;
      return;
    }
    if (!msg || !Array.isArray(msg.calls)) return;
    if (!this.ptr) {
      this.pending.push(msg);
      return;
    }
    let results = null;
    let error = null;
    try {
      results = this._run(msg.calls, !!msg.seq);
      if (msg.flush) this.ex.engine_inputs_flush(this.ptr);
    } catch (err) {
      error = String(err && err.message ? err.message : err);
    }
    if (msg.seq) this.ack = msg.seq;
    if (msg.tick) {
      let patch;
      if (this.ptr && !this.viewWait) {
        const n = this.ex.engine_view_project(this.ptr);
        if (n) {
          this.viewWait = true;
          patch = new Uint8Array(this.ex.memory.buffer, this.ex.engine_view_ptr(this.ptr), n).slice();
        }
      }
      this._tick(true, patch);
    }
    if (msg.id) this.port.postMessage({ id: msg.id, results, error });
    if (this.ptr && !msg.tick) this._view();
  }

  _view() {
    if (this.viewWait) return false;
    const ex = this.ex;
    const n = ex.engine_view_project(this.ptr);
    if (!n) return false;
    this.viewWait = true;
    this._tick(false, new Uint8Array(ex.memory.buffer, ex.engine_view_ptr(this.ptr), n).slice());
    return true;
  }

  _tick(refresh, patch) {
    const ex = this.ex;
    const p = this.ptr;
    if (refresh) ex.engine_refresh_telemetry(p);
    const telemetry = this._f32(ex.engine_telemetry_ptr(p), ex.engine_telemetry_len()).slice();
    const bandCurves = [];
    const bins = this.curveBins;
    const transfer = [telemetry.buffer];
    for (let b = 0; b < this.eqBands; b++) {
      const c = this._f32(ex.engine_band_curve_ptr(p, b), bins).slice();
      bandCurves.push(c);
      transfer.push(c.buffer);
    }
    const rsCurve = this._f32(ex.engine_eq_curve_rs_ptr(p), 2 * bins).slice();
    const views = ex.mod_view(p);
    const modView = this._f32(ex.engine_ext_pcm_ptr(p), views).slice();
    const traces = ex.engine_lfo_traces(p);
    const lfoTraces = this._f32(ex.engine_ext_pcm_ptr(p), traces).slice();
    const len = ex.engine_params_snapshot(p, this.hist);
    const snap = this._f32(ex.engine_params_snapshot_ptr(p), len).slice();
    const n = ex.engine_params_changed(p);
    const changed = new Uint32Array(ex.memory.buffer, ex.engine_params_changed_ptr(p), n).slice();
    transfer.push(rsCurve.buffer, modView.buffer, lfoTraces.buffer, snap.buffer, changed.buffer);
    if (patch) transfer.push(patch.buffer);
    this.port.postMessage({ type: 'tick', telemetry, bandCurves, rsCurve, modView, lfoTraces, snap, changed, ack: this.ack, patch }, transfer);
  }

  // Recording: hands the chunk the Rust engine has collected (if one is due) to the main thread; a bounce take
  // that ended by itself sends its last chunk as done.
  _postCapture(done) {
    const ex = this.ex;
    if (!done && ex.capture_active && !ex.capture_active(this.ptr)) {
      done = true;
      this.capturing = false;
    }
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
    ex.engine_clock(this.ptr, currentFrame);
    ex.engine_process(this.ptr, frames);
    if (!this.heap || this.heap.buffer !== ex.memory.buffer) this.heap = new Float32Array(ex.memory.buffer);
    const l = ex.engine_out_l_ptr(this.ptr) >>> 2;
    const r = ex.engine_out_r_ptr(this.ptr) >>> 2;
    outL.set(this.heap.subarray(l, l + frames));
    if (outR !== outL) outR.set(this.heap.subarray(r, r + frames));
    if (this.capturing) this._postCapture(false);
    while (ex.engine_param_notice(this.ptr) >= 0) {}
    const due = !!ex.engine_report_due(this.ptr, frames);
    const patched = this._view();
    // Telemetry reports run on the audio clock, whether or not a view patch was produced: the header meter
    // reads both channels and must not go stale when only the right one moves.
    if (due && !patched) this._tick(false);
    return true;
  }
}

registerProcessor('bass-synth-worklet', BassSynthWorkletProcessor);
`;
