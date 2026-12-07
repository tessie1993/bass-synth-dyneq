// Inline AudioWorkletProcessor source string for zero-server Blob URL loading
// Runs bass-synth-wasm off the main thread in 128-sample audio quanta.

export const WORKLET_PROCESSOR_SOURCE = `
class BassSynthWorkletProcessor extends AudioWorkletProcessor {
  constructor(options) {
    super();
    this.exports = null;
    this.memory = null;
    this.heapF32 = null;
    this.ptr = 0;
    this.ready = false;
    this.blockCounter = 0;
    this.telemetryEvery = Math.max(1, Math.round((typeof sampleRate === 'number' ? sampleRate : 44100) / (128 * 30)));
    this.pendingSnapshot = null;

    this.port.onmessage = (ev) => {
      const msg = ev.data;
      if (!msg || !msg.type) return;
      this._handleMessage(msg);
    };

    const opts = options && options.processorOptions ? options.processorOptions : null;
    if (opts && opts.wasmBytes) {
      if (opts.snapshot) this.pendingSnapshot = opts.snapshot;
      this._initWasm(opts.wasmBytes);
    }
  }

  _bindMemory() {
    if (!this.memory) return null;
    if (!this.heapF32 || this.heapF32.buffer !== this.memory.buffer) {
      this.heapF32 = new Float32Array(this.memory.buffer);
    }
    return this.heapF32;
  }

  async _initWasm(wasmBytes) {
    try {
      const buf = wasmBytes instanceof ArrayBuffer ? wasmBytes : wasmBytes.buffer;
      const result = await WebAssembly.instantiate(buf, {});
      const instance = result.instance || result;
      this.exports = instance.exports;
      this.memory = this.exports.memory;
      const sr = typeof sampleRate === 'number' ? sampleRate : 44100;
      this.ptr = this.exports.engine_create(sr);
      this.hasNotices = typeof this.exports.engine_param_notice === 'function';
      this._paramIds();
      this._bindMemory();
      if (this.pendingSnapshot) {
        this._applySnapshotInternal(this.pendingSnapshot);
        this.pendingSnapshot = null;
      }
      this.ready = true;
      this._postTelemetry(true);
      this.port.postMessage({ type: 'ready', sampleRate: sr });
    } catch (err) {
      this.port.postMessage({ type: 'error', message: String(err && err.message ? err.message : err) });
    }
  }

  _applySnapshotInternal(snap) {
    if (!this.exports || !this.ptr || !snap) return;
    if (Array.isArray(snap)) {
      for (let i = 0; i < snap.length; i += 2) {
        this.exports.engine_set_param(this.ptr, snap[i] >>> 0, snap[i + 1]);
      }
    } else {
      const keys = Object.keys(snap);
      for (let i = 0; i < keys.length; i++) {
        const id = Number(keys[i]);
        const val = Number(snap[keys[i]]);
        if (Number.isFinite(id) && Number.isFinite(val)) {
          this.exports.engine_set_param(this.ptr, id >>> 0, val);
        }
      }
    }
    if (typeof this.exports.engine_refresh_telemetry === 'function') {
      this.exports.engine_refresh_telemetry(this.ptr);
    }
  }

  _collectBandCurves() {
    if (typeof this.exports.engine_band_curve_ptr !== 'function') return null;
    const curves = new Array(7);
    const heap = this._bindMemory();
    for (let b = 0; b < 7; b++) {
      const cPtr = this.exports.engine_band_curve_ptr(this.ptr, b);
      const h = this._bindMemory();
      if (cPtr && h) {
        const off = cPtr >>> 2;
        curves[b] = new Float32Array(h.subarray(off, off + 128));
      } else {
        curves[b] = new Float32Array(128);
      }
    }
    return curves;
  }

  _collectRsCurve() {
    if (typeof this.exports.engine_eq_curve_rs_ptr !== 'function') return null;
    const ptr = this.exports.engine_eq_curve_rs_ptr(this.ptr);
    const heap = this._bindMemory();
    if (!ptr || !heap) return null;
    const off = ptr >>> 2;
    return new Float32Array(heap.subarray(off, off + 256));
  }

  // BEGIN session
  _sessionState() {
    const ex = this.exports;
    if (!ex || typeof ex.session_state_ptr !== 'function') return null;
    const p = ex.session_state_ptr(this.ptr) >>> 2;
    const heap = this._bindMemory();
    return heap ? heap.slice(p, p + ex.session_state_len()) : null;
  }

  _instState() {
    const ex = this.exports;
    if (!ex || typeof ex.session_inst_state_ptr !== 'function' || typeof ex.session_selected_track !== 'function') return null;
    const track = ex.session_selected_track(this.ptr);
    if (track < 0) return null;
    const p = ex.session_inst_state_ptr(this.ptr, track) >>> 2;
    const heap = this._bindMemory();
    return heap ? { track, state: heap.slice(p, p + ex.session_inst_state_len()) } : null;
  }

  _sessionCall(msg) {
    const ex = this.exports;
    const fn = typeof msg.fn === 'string' && msg.fn.indexOf('session_') === 0 ? ex[msg.fn] : null;
    let value = -1;
    let pcm = null;
    let text = null;
    let doc = null;
    if (typeof fn === 'function') {
      if (msg.pcm) {
        const p = ex.engine_ext_pcm_ptr(this.ptr) >>> 2;
        const n = Math.min(msg.pcm.length, ex.engine_user_pcm_max());
        this._bindMemory().set(msg.pcm.subarray(0, n), p);
      }
      if (msg.text instanceof Uint8Array) {
        const bytes = msg.text.subarray(0, ex.engine_text_max());
        new Uint8Array(this.memory.buffer, ex.engine_text_ptr(this.ptr), bytes.length).set(bytes);
      }
      if (msg.doc instanceof Uint8Array && ex.session_doc_reserve) {
        const d = ex.session_doc_reserve(this.ptr, msg.doc.length);
        new Uint8Array(this.memory.buffer, d, msg.doc.length).set(msg.doc);
      }
      value = fn(this.ptr, ...(Array.isArray(msg.args) ? msg.args : []));
      if (msg.readPcm > 0 && value > 0) {
        const p = ex.engine_ext_pcm_ptr(this.ptr) >>> 2;
        pcm = this._bindMemory().slice(p, p + value * msg.readPcm);
      }
      if (msg.readText && value > 0) {
        text = new Uint8Array(this.memory.buffer, ex.engine_text_ptr(this.ptr), value).slice();
      }
      if (msg.readDoc && value > 0 && ex.session_doc_ptr) {
        doc = new Uint8Array(this.memory.buffer, ex.session_doc_ptr(this.ptr), value).slice();
      }
    }
    if (msg.rid) this.port.postMessage({ type: 'sessionResult', rid: msg.rid, value, pcm, text, doc });
  }
  // END session

  _postTelemetry(includeBands) {
    if (!this.ready || !this.exports || !this.ptr) return;
    const tPtr = this.exports.engine_telemetry_ptr(this.ptr);
    const tLen = typeof this.exports.engine_telemetry_len === 'function'
      ? this.exports.engine_telemetry_len()
      : 812;
    const heap = this._bindMemory();
    if (!heap || !tPtr) return;
    const off = tPtr >>> 2;
    const telemetry = new Float32Array(heap.subarray(off, off + tLen));
    const bandCurves = includeBands ? this._collectBandCurves() : null;
    const rsCurve = includeBands ? this._collectRsCurve() : null;
    const session = this._sessionState();
    const inst = this._instState();
    let modView = null;
    if (typeof this.exports.mod_view === 'function') {
      const n = this.exports.mod_view(this.ptr);
      const p = this.exports.engine_ext_pcm_ptr(this.ptr) >>> 2;
      modView = this._bindMemory().slice(p, p + n);
    }
    this.port.postMessage({ type: 'telemetry', telemetry, bandCurves, rsCurve, session, inst, modView });
  }

  // Recording: hands the chunk the engine has collected (if one is due) to the main thread.
  _postCapture(done) {
    const n = this.exports.capture_take(this.ptr);
    if (!n && !done) return;
    const heap = this._bindMemory();
    const lOff = this.exports.capture_ptr(this.ptr, 0) >>> 2;
    const rOff = this.exports.capture_ptr(this.ptr, 1) >>> 2;
    const l = heap.slice(lOff, lOff + n);
    const r = heap.slice(rOff, rOff + n);
    const msg = { type: 'capture', l, r, done };
    if (done) msg.dropped = this.exports.capture_dropped(this.ptr);
    this.port.postMessage(msg, [l.buffer, r.buffer]);
  }

  // Every param id, from the engine's param table (rows of 8 numbers, id first)
  _paramIds() {
    if (!this.paramIds) {
      const ptr = this.exports.engine_table_ptr(0);
      const len = this.exports.engine_table_len(0);
      const rows = new Float64Array(this.exports.memory.buffer, ptr, len);
      this.paramIds = [];
      for (let r = 0; r < len; r += 8) this.paramIds.push(rows[r]);
    }
    return this.paramIds;
  }

  _postParamSync() {
    if (!this.ready || !this.exports || !this.ptr) return;
    const pairs = [];
    const ids = this._paramIds();
    for (let i = 0; i < ids.length; i++) {
      pairs.push(ids[i], this.exports.engine_get_param(this.ptr, ids[i]));
    }
    this.port.postMessage({ type: 'paramSync', pairs });
  }

  _handleMessage(msg) {
    if (msg.type === 'init') {
      if (msg.snapshot) this.pendingSnapshot = msg.snapshot;
      if (msg.wasmBytes && !this.ready) {
        this._initWasm(msg.wasmBytes);
      }
      return;
    }
    if (!this.ready || !this.exports || !this.ptr) {
      if (msg.type === 'applySnapshot' && msg.snapshot) {
        this.pendingSnapshot = msg.snapshot;
      }
      return;
    }

    switch (msg.type) {
      case 'setParam':
        this.exports.engine_set_param(this.ptr, msg.id >>> 0, msg.val);
        if (msg.id >= 400 && typeof this.exports.engine_refresh_telemetry === 'function') {
          this.exports.engine_refresh_telemetry(this.ptr);
        }
        break;
      case 'applySnapshot':
        this._applySnapshotInternal(msg.snapshot);
        this._postTelemetry(true);
        break;
      case 'noteOn':
        this.exports.engine_note_on(this.ptr, msg.note >>> 0, msg.vel);
        break;
      case 'noteOff':
        if (msg.vel != null && typeof this.exports.engine_note_off_vel === 'function') {
          this.exports.engine_note_off_vel(this.ptr, msg.note >>> 0, msg.vel);
        } else {
          this.exports.engine_note_off(this.ptr, msg.note >>> 0);
        }
        break;
      case 'allNotesOff':
        this.exports.engine_all_notes_off(this.ptr);
        break;
      case 'loadPreset':
        this.exports.engine_load_preset(this.ptr, msg.index >>> 0);
        this._postParamSync();
        this._postTelemetry(true);
        break;
      case 'eqAction':
        this.exports.engine_eq_action(this.ptr, msg.action >>> 0);
        this._postParamSync();
        this._postTelemetry(true);
        break;
      case 'fxFilterPreset':
        if (msg.kind === 0 && typeof this.exports.engine_fx_preset_apply === 'function') {
          this.exports.engine_fx_preset_apply(this.ptr, msg.index >>> 0);
        } else if (msg.kind === 1 && typeof this.exports.engine_filter_preset_apply === 'function') {
          this.exports.engine_filter_preset_apply(this.ptr, msg.index >>> 0, msg.arg >>> 0);
        }
        this._postParamSync();
        this._postTelemetry(true);
        break;
      case 'analyzeExtPcm': {
        const pcm = msg.pcm;
        if (pcm && pcm.length > 0) {
          const maxLen = typeof this.exports.engine_ext_pcm_max === 'function'
            ? this.exports.engine_ext_pcm_max()
            : 65536;
          const n = Math.min(pcm.length, maxLen);
          const dstPtr = this.exports.engine_ext_pcm_ptr(this.ptr);
          const heap = this._bindMemory();
          if (dstPtr && heap) {
            heap.set(pcm.subarray(0, n), dstPtr >>> 2);
            this.exports.engine_analyze_ext_pcm(this.ptr, n);
            this._postTelemetry(true);
          }
        }
        break;
      }
      case 'userAudio': {
        const pcm = msg.pcm;
        const dstPtr = this.exports.engine_ext_pcm_ptr(this.ptr);
        const heap = this._bindMemory();
        if (pcm && dstPtr && heap && typeof this.exports.engine_load_user_sample === 'function') {
          const cap = typeof this.exports.engine_user_pcm_max === 'function' ? this.exports.engine_user_pcm_max() : 65536;
          const n = Math.min(pcm.length, cap);
          heap.set(pcm.subarray(0, n), dstPtr >>> 2);
          if (msg.kind === 'wavetable' && msg.slot > 0 && typeof this.exports.engine_load_user_wavetable_slot === 'function') {
            this.exports.engine_load_user_wavetable_slot(this.ptr, msg.slot >>> 0);
          } else if (msg.kind === 'wavetable') this.exports.engine_load_user_wavetable(this.ptr);
          else this.exports.engine_load_user_sample(this.ptr, msg.slot >>> 0, n, msg.cycles);
        }
        break;
      }
      case 'lfoGraphs': {
        const graphs = msg.graphs;
        if (Array.isArray(graphs) && typeof this.exports.engine_set_lfo_graph === 'function') {
          for (let l = 0; l < graphs.length; l++) {
            const blob = graphs[l];
            const dstPtr = this.exports.engine_ext_pcm_ptr(this.ptr);
            const heap = this._bindMemory();
            if (!blob || !dstPtr || !heap) continue;
            heap.set(blob, dstPtr >>> 2);
            this.exports.engine_set_lfo_graph(this.ptr, l, blob.length);
          }
        }
        break;
      }
      case 'modCurves': {
        const curves = msg.curves;
        if (!Array.isArray(curves) || typeof this.exports.mod_curve_set !== 'function') break;
        const plain = new Float32Array([0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 1, 1, 0]);
        const dst = this.exports.engine_ext_pcm_ptr(this.ptr) >>> 2;
        for (let k = 0; k < curves.length; k++) {
          const blob = curves[k] || plain;
          this._bindMemory().set(blob, dst);
          this.exports.mod_curve_set(this.ptr, k >> 1, k & 1, blob.length);
        }
        break;
      }
      case 'modFlags':
        if (typeof this.exports.mod_lock_set === 'function') {
          this.exports.mod_lock_set(this.ptr, msg.lock ? 1 : 0);
          this.exports.mod_pref_set(this.ptr, 0, msg.limitDepth ? 1 : 0);
          this.exports.mod_pref_set(this.ptr, 1, msg.exprYBi ? 1 : 0);
        }
        break;
      case 'noteExpr':
        if (typeof this.exports.engine_note_expression === 'function') {
          this.exports.engine_note_expression(this.ptr, msg.note >>> 0, msg.kind >>> 0, msg.value);
        }
        break;
      case 'factoryLoad':
        if (msg.kind === 'clip' && typeof this.exports.engine_factory_clip_load === 'function') {
          this.exports.engine_factory_clip_load(this.ptr, msg.index >>> 0, msg.transpose | 0);
        } else if (msg.kind === 'arp' && typeof this.exports.engine_factory_arp_load === 'function') {
          this.exports.engine_factory_arp_load(this.ptr, msg.index >>> 0);
        }
        break;
      case 'session':
        this._sessionCall(msg);
        break;
      case 'requestSync':
        this._postParamSync();
        this._postTelemetry(true);
        break;
      case 'captureStart':
        this.exports.capture_start(this.ptr);
        this.capturing = true;
        break;
      case 'captureStop':
        this.exports.capture_stop(this.ptr);
        this.capturing = false;
        this._postCapture(true);
        break;
    }
  }

  process(inputs, outputs) {
    const out = outputs[0];
    if (!out || out.length === 0) return true;
    const outL = out[0];
    const outR = out[1] || out[0];
    const frames = outL.length;

    if (!this.ready || !this.exports || !this.ptr) {
      outL.fill(0);
      if (outR !== outL) outR.fill(0);
      return true;
    }

    this.exports.engine_process(this.ptr, frames);
    const lPtr = this.exports.engine_out_l_ptr(this.ptr);
    const rPtr = this.exports.engine_out_r_ptr(this.ptr);
    const heap = this._bindMemory();
    if (heap && lPtr && rPtr) {
      const lOff = lPtr >>> 2;
      const rOff = rPtr >>> 2;
      outL.set(heap.subarray(lOff, lOff + frames));
      if (outR !== outL) {
        outR.set(heap.subarray(rOff, rOff + frames));
      }
    }
    if (this.capturing) this._postCapture(false);

    if (this.hasNotices) {
      let pairs = null;
      for (let id = this.exports.engine_param_notice(this.ptr); id >= 0; id = this.exports.engine_param_notice(this.ptr)) {
        if (!pairs) pairs = [];
        pairs.push(id, this.exports.engine_get_param(this.ptr, id));
      }
      if (pairs) this.port.postMessage({ type: 'paramNotice', pairs });
    }

    this.blockCounter++;
    if (this.blockCounter >= this.telemetryEvery) {
      this.blockCounter = 0;
      this._postTelemetry(true);
    }

    return true;
  }
}

registerProcessor('bass-synth-worklet', BassSynthWorkletProcessor);
`;
