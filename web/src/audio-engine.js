// Web Audio + WASM Runtime Bridge for BassSynthEngine + MAutoDynamicEq
// Supports zero-import WASM shadow instance (instant UI telemetry before AudioContext starts),
// inline Blob AudioWorkletProcessor, automatic ScriptProcessorNode fallback, A-H slots,
// Undo/Redo, Parameter Lock, JSON Patch Export/Import, and External Audio PCM Analysis.

import { PARAM_META, PRESET_NAMES, TELE, installEngineTables } from './params.js';
import { WORKLET_PROCESSOR_SOURCE } from './worklet-code.js';

// Set from the engine tables when the shadow engine first loads
let _AE_ALL_PARAM_IDS = [];
let _AE_TELEMETRY_LEN = 0;
const _AE_BAND_COUNT = 7;
const _AE_BAND_BINS = 128;
const _AE_WT_PREVIEW_LEN = 64;
const _AE_MATRIX_PREFS_KEY = 'bass-synth-matrix-prefs-v1';
const _AE_USER_PRESET_KEY = 'bass-synth-user-presets-v1';
const _AE_MIDI_MAP_KEY = 'bass-synth-midi-map-v1';
// A slot curve nobody has touched: off, no slew, link or delay, straight from (0, 0) to (1, 1).
const _AE_PLAIN_CURVE = new Float32Array([0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 1, 1, 0]);
// LFO editor operations and view layout (crates/dsp/src/lfo_edit.rs: LfoEditOp, VIEW_*)
export const LFO_OP = Object.freeze({
  Paint: 0, AddPoint: 1, RemovePoints: 2, MovePoint: 3, CurveDrag: 4, CurveReset: 5, FlipH: 6, FlipV: 7, Shift: 8,
  SnapAll: 9, Grid: 10, Select: 11, SelectRect: 12, Random: 13, Loopback: 14, LoopbackAtSelection: 15,
  ClearLoopback: 16, StartAtSelection: 17, WavetableToLfo: 18, AssignBus: 19, Default: 20, SetSync: 21,
  ToggleRateOpt: 22,
});
const LFO_VIEW_HEADER = 10;
const LFO_VIEW_STRIDE = 11;

function _aeDecodeBase64ToBytes(b64Input) {
  const clean = b64Input.includes(',') ? b64Input.split(',').pop() : b64Input;
  const binStr = atob(clean.trim());
  const len = binStr.length;
  const bytes = new Uint8Array(len);
  for (let i = 0; i < len; i++) {
    bytes[i] = binStr.charCodeAt(i);
  }
  return bytes;
}

export class BassSynthAudioEngine {
  constructor() {
    this._ready = false;
    this._running = false;
    this._mode = 'idle'; // 'idle' | 'worklet' | 'script'
    this._sampleRate = 44100;
    this._presetIndex = 0;
    this._userPresetName = null;
    this._wasmByteLength = 0;
    this._wasmBytes = null;

    // Shadow main-thread WASM instance (always available synchronously after init)
    this._shadowExports = null;
    this._shadowMemory = null;
    this._shadowHeapF32 = null;
    this._shadowPtr = 0;

    // Web Audio nodes
    this._ctx = null;
    this._workletNode = null;
    this._scriptNode = null;
    this._blobUrl = null;
    this._startPromise = null;

    // Authoritative parameter cache & telemetry mirrors
    this._params = {};
    this._telemetry = new Float32Array(0);
    this._bandCurves = Array.from({ length: _AE_BAND_COUNT }, () => new Float32Array(_AE_BAND_BINS));
    // Right / side EQ curves: static bins, then live bins.
    this._rsCurve = new Float32Array(2 * _AE_BAND_BINS);

    // A-H slots, A/B compare, undo / redo and locks: the engine's history host (crates/wasm/src/history.rs)
    this._hist = 0;

    // Event listeners
    this._listeners = {
      param: new Set(),
      preset: new Set(),
      refresh: new Set(),
      status: new Set(),
      note: new Set(),
      history: new Set(),
    };
  }

  on(eventName, fn) {
    if (this._listeners[eventName] && typeof fn === 'function') {
      this._listeners[eventName].add(fn);
      return () => this._listeners[eventName].delete(fn);
    }
    return () => {};
  }

  _emit(eventName, ...args) {
    const set = this._listeners[eventName];
    if (!set) return;
    set.forEach((fn) => {
      try {
        fn(...args);
      } catch (err) {
        // Isolate UI listener exceptions from audio control path
        if (typeof console !== 'undefined' && console.error) {
          console.error('[BassSynthAudioEngine listener]', eventName, err);
        }
      }
    });
  }

  _bindShadowHeap() {
    if (!this._shadowMemory) return null;
    if (!this._shadowHeapF32 || this._shadowHeapF32.buffer !== this._shadowMemory.buffer) {
      this._shadowHeapF32 = new Float32Array(this._shadowMemory.buffer);
    }
    return this._shadowHeapF32;
  }

  async _resolveWasmBytes(wasmBase64OrUrl) {
    let src = wasmBase64OrUrl;
    if (!src && typeof window !== 'undefined' && window.__BASS_SYNTH_WASM_B64__) {
      src = window.__BASS_SYNTH_WASM_B64__;
    }
    if (!src && typeof globalThis !== 'undefined' && globalThis.__BASS_SYNTH_WASM_B64__) {
      src = globalThis.__BASS_SYNTH_WASM_B64__;
    }
    if (!src) {
      throw new Error('No WASM source provided and window.__BASS_SYNTH_WASM_B64__ is empty');
    }
    if (src instanceof Uint8Array) {
      return src.buffer.slice(src.byteOffset, src.byteOffset + src.byteLength);
    }
    if (src instanceof ArrayBuffer) {
      return src.slice(0);
    }
    if (typeof src === 'string') {
      const trimmed = src.trim();
      const looksLikeUrl =
        trimmed.endsWith('.wasm') ||
        trimmed.startsWith('http://') ||
        trimmed.startsWith('https://') ||
        trimmed.startsWith('./') ||
        trimmed.startsWith('../') ||
        trimmed.startsWith('/') ||
        trimmed.startsWith('blob:');
      if (looksLikeUrl && !trimmed.startsWith('data:')) {
        const resp = await fetch(trimmed);
        if (!resp.ok) {
          throw new Error(`Failed to fetch WASM from ${trimmed}: HTTP ${resp.status}`);
        }
        return await resp.arrayBuffer();
      }
      const bytes = _aeDecodeBase64ToBytes(trimmed);
      return bytes.buffer;
    }
    throw new Error('Unsupported WASM source type');
  }

  async _instantiateShadow(sampleRate) {
    let instance = null;
    try {
      if (!this._wasmModule) {
        if (typeof WebAssembly === 'undefined') {
          throw new Error('WebAssembly is unavailable in this browser');
        }
        const mod = await WebAssembly.compile(this._wasmBytes);
        const imports = WebAssembly.Module.imports(mod);
        if (imports && imports.length > 0) {
          throw new Error(`Expected zero WASM imports, found ${imports.length}`);
        }
        this._wasmModule = mod;
      }
      instance = await WebAssembly.instantiate(this._wasmModule, {});
      this._wasmError = null;
    } catch (wasmErr) {
      this._wasmError = wasmErr && wasmErr.message ? wasmErr.message : String(wasmErr);
      this._emit('status', this.getStatus());
      const err = new Error(`WebAssembly required: ${this._wasmError}`);
      err.wasmError = this._wasmError;
      throw err;
    }

    const midiLearn = this._midiEx() ? this._shadowExports.midi_learn_target(this._shadowPtr) : -1;
    if (this._shadowPtr && this._shadowExports && typeof this._shadowExports.engine_destroy === 'function') {
      this._shadowExports.engine_destroy(this._shadowPtr);
    }
    const seqBlob = this._seqHost ? this.seqBlobSave() : null;
    this._seqHost = 0;
    const histBlob = this._hist ? this._histBlob() : null;
    this._hist = 0;
    this._shadowExports = instance.exports;
    this._shadowMemory = instance.exports.memory;
    this._installTables(instance.exports);
    this._shadowHeapF32 = null;
    this._shadowPtr = this._shadowExports.engine_create(sampleRate);
    this._bindShadowHeap();
    this._applyMatrixFlags();
    if (seqBlob) this.seqBlobLoad(seqBlob);
    this._midiRestore(midiLearn);
    if (histBlob) this._histBlobLoad(histBlob);
  }

  _installTables(ex) {
    installEngineTables(ex);
    if (!_AE_ALL_PARAM_IDS.length) _AE_ALL_PARAM_IDS = Object.keys(PARAM_META).map(Number);
    _AE_TELEMETRY_LEN = TELE.len;
    if (this._telemetry.length !== TELE.len) this._telemetry = new Float32Array(TELE.len);
  }

  _syncParamsFromShadow() {
    if (!this._shadowExports || !this._shadowPtr) return;
    for (let i = 0; i < _AE_ALL_PARAM_IDS.length; i++) {
      const id = _AE_ALL_PARAM_IDS[i];
      this._params[id] = this._shadowExports.engine_get_param(this._shadowPtr, id);
    }
  }

  _refreshShadowTelemetry() {
    if (!this._shadowExports || !this._shadowPtr) return;
    if (typeof this._shadowExports.engine_refresh_telemetry === 'function') {
      this._shadowExports.engine_refresh_telemetry(this._shadowPtr);
    }
    const tPtr = this._shadowExports.engine_telemetry_ptr(this._shadowPtr);
    const tLen =
      typeof this._shadowExports.engine_telemetry_len === 'function'
        ? this._shadowExports.engine_telemetry_len()
        : _AE_TELEMETRY_LEN;
    const heap = this._bindShadowHeap();
    if (heap && tPtr) {
      const off = tPtr >>> 2;
      const count = Math.min(_AE_TELEMETRY_LEN, tLen);
      // The shadow engine never plays: keep the live arp/clip positions so the UI does not read "stopped".
      const live = this._workletNode && this._mode === 'worklet';
      const arpNote = this._telemetry[TELE.arpNote];
      const clipPos = this._telemetry[TELE.clipPos];
      this._telemetry.set(heap.subarray(off, off + count));
      if (live) {
        this._telemetry[TELE.arpNote] = arpNote;
        this._telemetry[TELE.clipPos] = clipPos;
      }
    }
    if (typeof this._shadowExports.engine_band_curve_ptr === 'function') {
      for (let b = 0; b < _AE_BAND_COUNT; b++) {
        const cPtr = this._shadowExports.engine_band_curve_ptr(this._shadowPtr, b);
        const h = this._bindShadowHeap();
        if (cPtr && h) {
          const cOff = cPtr >>> 2;
          this._bandCurves[b].set(h.subarray(cOff, cOff + _AE_BAND_BINS));
        } else {
          this._bandCurves[b].fill(0);
        }
      }
    } else {
      for (let b = 0; b < _AE_BAND_COUNT; b++) {
        this._bandCurves[b].fill(0);
      }
    }
    this._readShadowRsCurve();
  }

  _readShadowRsCurve() {
    if (!this._shadowExports || typeof this._shadowExports.engine_eq_curve_rs_ptr !== 'function') return;
    const ptr = this._shadowExports.engine_eq_curve_rs_ptr(this._shadowPtr);
    const h = this._bindShadowHeap();
    if (ptr && h) {
      const off = ptr >>> 2;
      this._rsCurve.set(h.subarray(off, off + 2 * _AE_BAND_BINS));
    }
  }

  async init(wasmBase64OrUrl) {
    this._wasmBytes = await this._resolveWasmBytes(wasmBase64OrUrl);
    this._wasmByteLength = this._wasmBytes.byteLength;
    await this._instantiateShadow(this._sampleRate);
    this._syncParamsFromShadow();
    this._refreshShadowTelemetry();
    this._histEx().hist_slots_init(this._hist, this._shadowPtr);
    this._ready = true;
    this._emit('status', this.getStatus());
    this._emit('refresh');
    return this.getStatus();
  }

  async ensureRunning() {
    return this.startAudio();
  }

  async startAudio() {
    if (!this._ready) {
      throw new Error('BassSynthAudioEngine.init() must complete before startAudio()');
    }
    if (this._running && this._ctx && this._ctx.state === 'running') {
      return this.getStatus();
    }

    const AudioCtx =
      (typeof window !== 'undefined' && (window.AudioContext || window.webkitAudioContext)) ||
      (typeof globalThis !== 'undefined' && (globalThis.AudioContext || globalThis.webkitAudioContext));
    if (!AudioCtx) {
      throw new Error('Web Audio AudioContext is not available');
    }
    if (!this._ctx) {
      this._ctx = new AudioCtx({ latencyHint: 'interactive' });
      this._ctx.addEventListener('statechange', () => this._emit('status', this.getStatus()));
    }
    // resume() must run synchronously inside every caller's gesture: a call made without
    // user activation stays pending, so it is never shared with later callers.
    if (this._ctx.state !== 'running') {
      await this._ctx.resume();
    }
    this._sampleRate = this._ctx.sampleRate || 44100;

    if (!this._startPromise) {
      this._startPromise = this._buildGraph().catch((err) => {
        this._startPromise = null;
        throw err;
      });
    }
    await this._startPromise;

    this._running = true;
    this._emit('status', this.getStatus());
    return this.getStatus();
  }

  async _buildGraph() {
    const workletStarted = await this._tryStartWorklet();
    if (!workletStarted) {
      await this._startScriptProcessorFallback();
    }
  }

  async _tryStartWorklet() {
    if (!this._ctx || !this._ctx.audioWorklet || typeof AudioWorkletNode === 'undefined') {
      return false;
    }
    try {
      if (!this._blobUrl) {
        const blob = new Blob([WORKLET_PROCESSOR_SOURCE], { type: 'application/javascript' });
        this._blobUrl = URL.createObjectURL(blob);
      }
      await this._ctx.audioWorklet.addModule(this._blobUrl);
      const snapshotPairs = this._buildSnapshotPairs();
      const node = new AudioWorkletNode(this._ctx, 'bass-synth-worklet', {
        numberOfInputs: 0,
        numberOfOutputs: 1,
        outputChannelCount: [2],
        processorOptions: {
          wasmBytes: this._wasmBytes.slice(0),
          snapshot: snapshotPairs,
        },
      });

      const ok = await new Promise((resolve) => {
        let settled = false;
        const timer = setTimeout(() => {
          if (!settled) {
            settled = true;
            console.warn('[BassSynth] AudioWorklet never reported ready, using ScriptProcessor fallback');
            resolve(false);
          }
        }, 3000);

        node.port.onmessage = (ev) => {
          const msg = ev.data;
          if (!msg || !msg.type) return;
          if (msg.type === 'ready') {
            if (!settled) {
              settled = true;
              clearTimeout(timer);
              resolve(true);
            }
          } else if (msg.type === 'error') {
            if (!settled) {
              settled = true;
              clearTimeout(timer);
              console.warn('[BassSynth] AudioWorklet init failed, using ScriptProcessor fallback:', msg.message);
              resolve(false);
            }
          } else if (msg.type === 'telemetry') {
            if (msg.telemetry && msg.telemetry.length >= _AE_TELEMETRY_LEN) {
              this._telemetry.set(msg.telemetry.subarray(0, Math.min(msg.telemetry.length, _AE_TELEMETRY_LEN)));
            }
            this._modView = msg.modView || null;
            this._modViewAt = performance.now();
            if (Array.isArray(msg.bandCurves)) {
              for (let b = 0; b < _AE_BAND_COUNT; b++) {
                if (msg.bandCurves[b]) {
                  this._bandCurves[b].set(msg.bandCurves[b].subarray(0, _AE_BAND_BINS));
                }
              }
            }
            if (msg.rsCurve && msg.rsCurve.length >= 2 * _AE_BAND_BINS) {
              this._rsCurve.set(msg.rsCurve.subarray(0, 2 * _AE_BAND_BINS));
            }
          } else if (msg.type === 'paramSync' && Array.isArray(msg.pairs)) {
            for (let i = 0; i < msg.pairs.length; i += 2) {
              const id = msg.pairs[i];
              const val = msg.pairs[i + 1];
              if (!this.isLocked(id)) {
                this._params[id] = val;
              }
            }
            this._emit('refresh');
          } else if (msg.type === 'sessionResult') {
            this._sessionResolve(msg);
          } else if (msg.type === 'capture') {
            this._captureBlock(msg);
          } else if (msg.type === 'paramNotice' && Array.isArray(msg.pairs)) {
            this._applyParamNotices(msg.pairs);
          }
          if (msg.type === 'telemetry' && msg.session) this._sessionStateBuf = msg.session;
          if (msg.type === 'telemetry') this._instStateBuf = msg.inst || null;
        };
      });

      if (!ok) {
        try {
          node.disconnect();
        } catch (_) {}
        return false;
      }

      node.connect(this._ctx.destination);
      this._outNode = node;
      this._workletNode = node;
      this._mode = 'worklet';
      // Ensure snapshot is pushed cleanly once connected
      node.port.postMessage({ type: 'applySnapshot', snapshot: this._buildSnapshotPairs() });
      this._applyMatrixFlags();
      this._postLfoGraphs();
      this._resendUserAudio();
      this._sessionReplay();
      return true;
    } catch (err) {
      console.warn('[BassSynth] AudioWorklet unavailable, using ScriptProcessor fallback:', err);
      return false;
    }
  }

  async _startScriptProcessorFallback() {
    if (!this._ctx || typeof this._ctx.createScriptProcessor !== 'function') {
      throw new Error('Neither AudioWorklet nor ScriptProcessorNode is supported');
    }
    const snap = this.getAllParams();
    this._lfoPending = {};
    await this._instantiateShadow(this._sampleRate);
    this._applySnapshotToShadow(snap);
    this._restoreModCurves(snap.__mcurve);
    const lfoPending = this._lfoPending;
    this._lfoPending = null;
    this._restoreLfoGraphs(snap.__lfo.map((b, l) => lfoPending[l] || b));

    const bufSize = 512;
    const node = this._ctx.createScriptProcessor(bufSize, 0, 2);
    let blockCount = 0;
    const every = Math.max(1, Math.round(this._sampleRate / (bufSize * 30)));

    node.onaudioprocess = (ev) => {
      const outL = ev.outputBuffer.getChannelData(0);
      const outR = ev.outputBuffer.getChannelData(1);
      const n = outL.length;
      if (!this._shadowExports || !this._shadowPtr) {
        outL.fill(0);
        outR.fill(0);
        return;
      }
      this._shadowExports.engine_process(this._shadowPtr, n);
      const lPtr = this._shadowExports.engine_out_l_ptr(this._shadowPtr);
      const rPtr = this._shadowExports.engine_out_r_ptr(this._shadowPtr);
      const heap = this._bindShadowHeap();
      if (heap && lPtr && rPtr) {
        const lOff = lPtr >>> 2;
        const rOff = rPtr >>> 2;
        outL.set(heap.subarray(lOff, lOff + n));
        outR.set(heap.subarray(rOff, rOff + n));
      }
      if (this._rec && this._rec.mode === 'script') this._captureDrainShadow();
      this._drainParamNotices();
      blockCount++;
      if (blockCount >= every) {
        blockCount = 0;
        const tPtr = this._shadowExports.engine_telemetry_ptr(this._shadowPtr);
        const h = this._bindShadowHeap();
        if (h && tPtr) {
          const tOff = tPtr >>> 2;
          const tLen = typeof this._shadowExports.engine_telemetry_len === 'function'
            ? this._shadowExports.engine_telemetry_len()
            : _AE_TELEMETRY_LEN;
          this._telemetry.set(h.subarray(tOff, tOff + Math.min(tLen, _AE_TELEMETRY_LEN)));
        }
        if (typeof this._shadowExports.engine_band_curve_ptr === 'function') {
          for (let b = 0; b < _AE_BAND_COUNT; b++) {
            const cPtr = this._shadowExports.engine_band_curve_ptr(this._shadowPtr, b);
            const bh = this._bindShadowHeap();
            if (cPtr && bh) {
              const cOff = cPtr >>> 2;
              this._bandCurves[b].set(bh.subarray(cOff, cOff + _AE_BAND_BINS));
            }
          }
        }
        this._readShadowRsCurve();
      }
    };

    node.connect(this._ctx.destination);
    this._outNode = node;
    this._scriptNode = node;
    this._mode = 'script';
  }

  _buildSnapshotPairs() {
    const pairs = [];
    for (let i = 0; i < _AE_ALL_PARAM_IDS.length; i++) {
      const id = _AE_ALL_PARAM_IDS[i];
      pairs.push(id, this._params[id]);
    }
    return pairs;
  }

  _applySnapshotToShadow(snap) {
    if (!snap) return;
    const hasShadow = !!(this._shadowExports && this._shadowPtr);
    for (let i = 0; i < _AE_ALL_PARAM_IDS.length; i++) {
      const id = _AE_ALL_PARAM_IDS[i];
      if (Object.prototype.hasOwnProperty.call(snap, id)) {
        const val = Number(snap[id]);
        if (Number.isFinite(val)) {
          if (hasShadow) {
            this._shadowExports.engine_set_param(this._shadowPtr, id, val);
            this._params[id] = this._shadowExports.engine_get_param(this._shadowPtr, id);
          } else {
            const meta = PARAM_META[id];
            this._params[id] = meta ? Math.max(meta.min, Math.min(meta.max, val)) : val;
          }
        }
      }
    }
    if (hasShadow) {
      this._refreshShadowTelemetry();
    }
  }

  getStatus() {
    return {
      ready: this._ready,
      running: this._running && (!this._ctx || this._ctx.state === 'running'),
      mode: this._mode,
      sampleRate: this._sampleRate,
      presetIndex: this._presetIndex,
      wasmBytes: this._wasmByteLength,
      wasmError: this._wasmError || null,
    };
  }

  setParam(id, val, recordUndo = false) {
    const numId = Number(id) | 0;
    const numVal = Number(val);
    if (!Number.isFinite(numVal)) return;

    if (recordUndo) {
      this.pushUndo();
    }

    if (this._shadowExports && this._shadowPtr) {
      this._shadowExports.engine_set_param(this._shadowPtr, numId, numVal);
      const clamped = this._shadowExports.engine_get_param(this._shadowPtr, numId);
      this._params[numId] = clamped;
      if (numId >= 400 && numId < 800) {
        this._refreshShadowTelemetry();
      }
    } else {
      this._params[numId] = numVal;
    }

    const finalVal = this._params[numId];
    if (this._workletNode && this._mode === 'worklet') {
      this._workletNode.port.postMessage({ type: 'setParam', id: numId, val: finalVal });
    }

    this._emit('param', numId, finalVal);
    if (numId >= 400 && numId < 800) {
      this._emit('refresh');
    }
  }

  // Params the playing engine changed by itself (a clip that ends stops the transport), as [id, value, ...]
  // from the worklet: mirrored to the main-thread engine and the cache, then announced.
  _applyParamNotices(pairs) {
    for (let i = 0; i + 1 < pairs.length; i += 2) {
      const id = pairs[i];
      if (this._shadowExports && this._shadowPtr) {
        this._shadowExports.engine_set_param(this._shadowPtr, id, pairs[i + 1]);
        this._params[id] = this._shadowExports.engine_get_param(this._shadowPtr, id);
      } else {
        this._params[id] = pairs[i + 1];
      }
      this._emit('param', id, this._params[id]);
    }
  }

  // The same when the main-thread engine is the one playing (ScriptProcessor fallback).
  _drainParamNotices() {
    const ex = this._shadowExports;
    if (!ex || !this._shadowPtr || typeof ex.engine_param_notice !== 'function') return;
    for (let id = ex.engine_param_notice(this._shadowPtr); id >= 0; id = ex.engine_param_notice(this._shadowPtr)) {
      this._params[id] = ex.engine_get_param(this._shadowPtr, id);
      this._emit('param', id, this._params[id]);
    }
  }

  // Runs `op(exports, ptr)` on the shadow engine, then mirrors every param it changed to the cache and the worklet.
  _shadowEdit(op, undo = true) {
    const ex = this._shadowExports;
    if (!ex || !this._shadowPtr) return false;
    if (undo) this.pushUndo();
    const result = op(ex, this._shadowPtr);
    const changed = [];
    for (let i = 0; i < _AE_ALL_PARAM_IDS.length; i++) {
      const id = _AE_ALL_PARAM_IDS[i];
      const v = ex.engine_get_param(this._shadowPtr, id);
      if (v !== this._params[id]) {
        this._params[id] = v;
        changed.push(id, v);
      }
    }
    if (changed.length && this._workletNode && this._mode === 'worklet') {
      this._workletNode.port.postMessage({ type: 'applySnapshot', snapshot: changed });
    }
    let refresh = false;
    for (let i = 0; i < changed.length; i += 2) refresh = refresh || (changed[i] >= 400 && changed[i] < 800);
    if (refresh) this._refreshShadowTelemetry();
    for (let i = 0; i < changed.length; i += 2) this._emit('param', changed[i], changed[i + 1]);
    if (refresh) this._emit('refresh');
    return result;
  }

  // FX rack edit (engine_fx_rack_op): 'init', 'add' (module, bus), 'remove', 'move' (module, index), 'initModule',
  // 'modulePreset' (preset index).
  fxRackOp(name, a = 0, b = 0, undo = true) {
    const op = ['init', 'add', 'remove', 'move', 'initModule', 'modulePreset'].indexOf(name);
    if (op < 0) return false;
    return this._shadowEdit((ex, p) => ex.engine_fx_rack_op(p, op, a >>> 0, b >>> 0), undo);
  }

  // Modules switched on in `bus`, in processing order.
  fxRackModules(bus) {
    const ex = this._shadowExports;
    const out = [];
    if (!ex || !this._shadowPtr) return out;
    for (let i = 0; ; i++) {
      const m = ex.engine_fx_rack_at(this._shadowPtr, bus >>> 0, i);
      if (m < 0) return out;
      out.push(m);
    }
  }

  // Preview curve of the FX rack (engine FxCurve: 0 dist shape, 1 dist filter, 2 EQ, 3 delay filter, 4 filter,
  // 5 compressor), `n` points; a copy, or null before the engine loads.
  fxCurve(kind, n) {
    const ex = this._shadowExports;
    if (!ex || !this._shadowPtr) return null;
    const ptr = ex.engine_fx_curve_ptr(this._shadowPtr, kind >>> 0, n >>> 0);
    return new Float32Array(ex.memory.buffer, ptr, n).slice();
  }

  // Oscillator source (engine osc_source): whether `o` plays a sample, and the selected source key of a kind,
  // a pack item id (> 0) or -(factory bank + 1).
  oscPlaysSample(o) {
    const ex = this._shadowExports;
    return !!(ex && this._shadowPtr && ex.engine_osc_plays_sample(this._shadowPtr, o >>> 0));
  }

  oscSourceKey(o, sample) {
    const ex = this._shadowExports;
    return ex && this._shadowPtr ? ex.engine_osc_source_key(this._shadowPtr, o >>> 0, sample ? 1 : 0) : 0;
  }

  oscSelectPackWavetable(o, id) {
    return this._shadowEdit((ex, p) => ex.engine_osc_select_pack_wavetable(p, o >>> 0, id >>> 0));
  }

  oscSelectPackSample(o, id, item) {
    const flags = (item.loop ? 1 : 0) | (item.tonal ? 2 : 0);
    const root = item.root == null ? -1 : Number(item.root);
    return this._shadowEdit((ex, p) => ex.engine_osc_select_pack_sample(p, o >>> 0, id >>> 0, flags, root, Number(item.bpm) || 0));
  }

  oscSelectFactory(o, sample, bank) {
    return this._shadowEdit((ex, p) => ex.engine_osc_select_factory(p, o >>> 0, sample ? 1 : 0, bank >>> 0));
  }

  getParam(id) {
    const numId = Number(id) | 0;
    if (Object.prototype.hasOwnProperty.call(this._params, numId)) {
      return this._params[numId];
    }
    if (this._shadowExports && this._shadowPtr) {
      return this._shadowExports.engine_get_param(this._shadowPtr, numId);
    }
    return 0;
  }

  getAllParams() {
    const snap = { ...this._params };
    Object.defineProperty(snap, '__lfo', { value: this._captureLfoGraphs(), enumerable: false });
    Object.defineProperty(snap, '__mcurve', { value: this._captureModCurves(), enumerable: false });
    return snap;
  }

  // --- LFO graphs: point lists travel as blobs [on, gridX, gridY, n, x, y, curve, ...], not as params ---
  _hasLfoGraphs() {
    const ex = this._shadowExports;
    return !!(ex && this._shadowPtr && typeof ex.engine_get_lfo_graph === 'function');
  }

  _readLfoGraphBlob(l) {
    if (!this._hasLfoGraphs()) return (this._lfoGraphsJs && this._lfoGraphsJs[l]) || null;
    const ex = this._shadowExports;
    const len = ex.engine_get_lfo_graph(this._shadowPtr, l);
    if (!len) return null;
    return new Float32Array(ex.memory.buffer, ex.engine_ext_pcm_ptr(this._shadowPtr), len).slice();
  }

  _writeLfoGraphBlob(l, blob) {
    if (!blob) return;
    if (this._lfoPending) this._lfoPending[l] = blob;
    if (!this._hasLfoGraphs()) {
      this._lfoGraphsJs = this._lfoGraphsJs || [];
      this._lfoGraphsJs[l] = blob;
      return;
    }
    const ex = this._shadowExports;
    new Float32Array(ex.memory.buffer, ex.engine_ext_pcm_ptr(this._shadowPtr), blob.length).set(blob);
    ex.engine_set_lfo_graph(this._shadowPtr, l, blob.length);
    this._params[1780 + l] = ex.engine_get_param(this._shadowPtr, 1780 + l);
  }

  _captureLfoGraphs() {
    const out = [];
    for (let l = 0; l < 10; l++) out.push(this._readLfoGraphBlob(l));
    return out;
  }

  _postLfoGraphs(graphs) {
    if (this._workletNode && this._mode === 'worklet') {
      this._workletNode.port.postMessage({ type: 'lfoGraphs', graphs: graphs || this._captureLfoGraphs() });
    }
    this._postModCurves();
  }

  _restoreLfoGraphs(graphs) {
    if (!Array.isArray(graphs)) return;
    for (let l = 0; l < graphs.length; l++) this._writeLfoGraphBlob(l, graphs[l]);
    this._postLfoGraphs(graphs);
  }

  // --- LFO editor: edits, views and shapes come from the engine (crates/dsp/src/lfo_edit.rs) ---
  _lfoEx() {
    const ex = this._shadowExports;
    return ex && this._shadowPtr && typeof ex.engine_lfo_edit === 'function' ? ex : null;
  }

  _lfoExt(len) {
    const ex = this._shadowExports;
    return new Float32Array(ex.memory.buffer, ex.engine_ext_pcm_ptr(this._shadowPtr), len);
  }

  // Writes [_, gridX, gridY, n, x, y, c, ...] from [[x, y, c]] to the ext buffer; returns its length.
  _lfoPutPoints(pts, grid) {
    const blob = this._lfoExt(4 + 3 * pts.length);
    blob[0] = 1;
    blob[1] = grid ? grid[0] : 0;
    blob[2] = grid ? grid[1] : 0;
    blob[3] = pts.length;
    pts.forEach((p, i) => blob.set([Number(p[0]) || 0, Number(p[1]) || 0, Number(p[2]) || 0], 4 + 3 * i));
    return blob.length;
  }

  // --- Modulation matrix: every edit is an engine op (crates/wasm/src/matrix.rs) on the shadow instance;
  // the params it changed go to the worklet as one snapshot, curve blobs as their own message ---
  hasMatrix() {
    const ex = this._shadowExports;
    return !!(ex && this._shadowPtr && typeof ex.mod_assign === 'function');
  }

  matrixOp(fn, args = [], opts = {}) {
    if (!this.hasMatrix() || typeof this._shadowExports[fn] !== 'function') return null;
    if (opts.undo) this.pushUndo();
    const r = this._shadowExports[fn](this._shadowPtr, ...args);
    this._pushShadowChanges();
    if (opts.curves) this._postModCurves();
    return r;
  }

  // Lock Matrix (this session only) and the matrix preferences (kept in localStorage) live on both engines.
  _matrixFlags() {
    if (!this._mtxFlags) {
      let d = null;
      try {
        d = JSON.parse(globalThis.localStorage.getItem(_AE_MATRIX_PREFS_KEY) || 'null');
      } catch (_) {
        d = null;
      }
      this._mtxFlags = { lock: false, limitDepth: !!(d && d.limitDepth), exprYBi: !!(d && d.exprYBi) };
    }
    return this._mtxFlags;
  }

  getMatrixFlag(name) {
    return !!this._matrixFlags()[name];
  }

  setMatrixFlag(name, on) {
    const f = this._matrixFlags();
    if (!(name in f)) return;
    f[name] = !!on;
    if (name !== 'lock') {
      try {
        globalThis.localStorage.setItem(_AE_MATRIX_PREFS_KEY, JSON.stringify({ limitDepth: f.limitDepth, exprYBi: f.exprYBi }));
      } catch (_) {}
    }
    this._applyMatrixFlags();
  }

  _applyMatrixFlags() {
    const f = this._matrixFlags();
    const ex = this._shadowExports;
    if (this.hasMatrix() && typeof ex.mod_lock_set === 'function') {
      ex.mod_lock_set(this._shadowPtr, f.lock ? 1 : 0);
      ex.mod_pref_set(this._shadowPtr, 0, f.limitDepth ? 1 : 0);
      ex.mod_pref_set(this._shadowPtr, 1, f.exprYBi ? 1 : 0);
    }
    if (this._workletNode && this._mode === 'worklet') {
      this._workletNode.port.postMessage({ type: 'modFlags', lock: f.lock, limitDepth: f.limitDepth, exprYBi: f.exprYBi });
    }
  }

  // A read-only matrix query returning one number (-1 without the engine).
  matrixCall(fn, args = []) {
    return this.hasMatrix() ? this._shadowExports[fn](this._shadowPtr, ...args) : -1;
  }

  // A read-only matrix export that leaves `count * stride` floats in the ext PCM buffer.
  matrixRead(fn, args = [], stride = 1) {
    if (!this.hasMatrix()) return new Float32Array(0);
    const ex = this._shadowExports;
    const n = ex[fn](this._shadowPtr, ...args);
    return new Float32Array(ex.memory.buffer, ex.engine_ext_pcm_ptr(this._shadowPtr), Math.max(0, n * stride)).slice();
  }

  // Knob rings: [{ id, lo, hi, cur, src (-1 mixed), active }] from the playing engine, else the shadow.
  getModView() {
    const fresh = this._mode === 'worklet' && performance.now() - (this._modViewAt || 0) < 150;
    let b = fresh ? this._modView : null;
    if (!b) b = this.matrixRead('mod_view');
    const out = [];
    const st = 6;
    for (let i = 0; i < (b[0] | 0); i++) {
      const o = 1 + i * st;
      out.push({ id: b[o], lo: b[o + 1], hi: b[o + 2], cur: b[o + 3], src: b[o + 4], active: b[o + 5] >= 0.5 });
    }
    return out;
  }

  // Halo rows for the selected source tab: one per routed matrix row (engine: mod_knob_view).
  getKnobRoutes(selected) {
    const st = 9;
    const b = this.matrixRead('mod_knob_view', [selected | 0], st);
    const out = [];
    for (let o = 0; o < b.length; o += st) {
      const f = b[o + 7] | 0;
      out.push({
        dest: b[o], slot: b[o + 1], src: b[o + 2], depth: b[o + 3], bipolar: b[o + 4] >= 0.5, lo: b[o + 5], hi: b[o + 6],
        bypassed: !!(f & 1), negative: !!(f & 2), selected: !!(f & 4), hasAux: !!(f & 8), others: b[o + 8],
      });
    }
    return out;
  }

  noteExpression(note, kind, value) {
    const n = this._mapNote(Math.max(0, Math.min(127, Number(note) | 0)));
    if (this._workletNode && this._mode === 'worklet') {
      this._workletNode.port.postMessage({ type: 'noteExpr', note: n, kind: kind | 0, value: Number(value) || 0 });
    } else if (this.hasMatrix()) {
      this._shadowExports.engine_note_expression(this._shadowPtr, n, kind | 0, Number(value) || 0);
    }
  }

  _pushShadowChanges() {
    const ex = this._shadowExports;
    const p = this._shadowPtr;
    const pairs = [];
    for (let i = 0; i < _AE_ALL_PARAM_IDS.length; i++) {
      const id = _AE_ALL_PARAM_IDS[i];
      const v = ex.engine_get_param(p, id);
      if (v !== this._params[id]) {
        this._params[id] = v;
        pairs.push(id, v);
      }
    }
    if (pairs.length && this._workletNode && this._mode === 'worklet') {
      this._workletNode.port.postMessage({ type: 'applySnapshot', snapshot: pairs });
    }
    for (let i = 0; i < pairs.length; i += 2) this._emit('param', pairs[i], pairs[i + 1]);
  }

  // Slot curve blob: [on, rise ms, fall ms, link, delay, delay sync, n, then x, y, tension per point].
  // The source curve (aux false) also carries the slot's DELAY (ms, or beats when synced).
  getModCurve(slot, aux) {
    const b = this.matrixRead('mod_curve_get', [slot | 0, aux ? 1 : 0]);
    if (b.length < 13) return null;
    const points = [];
    for (let i = 0; i < b[6]; i++) points.push({ x: b[7 + 3 * i], y: b[8 + 3 * i], c: b[9 + 3 * i] });
    return { on: b[0] >= 0.5, rise: b[1], fall: b[2], link: b[3] >= 0.5, delay: b[4], delaySync: b[5] >= 0.5, points };
  }

  setModCurve(slot, aux, curve, recordUndo = false) {
    if (!this.hasMatrix() || !curve || !Array.isArray(curve.points)) return false;
    if (recordUndo) this.pushUndo();
    const pts = curve.points;
    const blob = new Float32Array(7 + 3 * pts.length);
    blob.set([curve.on ? 1 : 0, curve.rise || 0, curve.fall || 0, curve.link ? 1 : 0, curve.delay || 0, curve.delaySync ? 1 : 0, pts.length]);
    pts.forEach((q, i) => blob.set([q.x, q.y, q.c || 0], 7 + 3 * i));
    const ok = this._writeModCurveBlob(slot * 2 + (aux ? 1 : 0), blob);
    if (ok) this._postModCurves();
    this._emit('param', aux ? this._shadowExports.mod_slot_aux_curve_id(slot) : this._shadowExports.mod_slot_param_id(slot, 6), 0);
    return ok;
  }

  _writeModCurveBlob(k, blob) {
    const ex = this._shadowExports;
    new Float32Array(ex.memory.buffer, ex.engine_ext_pcm_ptr(this._shadowPtr), blob.length).set(blob);
    return ex.mod_curve_set(this._shadowPtr, k >> 1, k & 1, blob.length) === 1;
  }

  // Slot curves as [slot * 2 + aux] blobs, null where a curve is the untouched default.
  _captureModCurves() {
    if (!this.hasMatrix()) return null;
    const out = [];
    const n = this._shadowExports.mod_slot_count();
    for (let k = 0; k < n * 2; k++) {
      const b = this.matrixRead('mod_curve_get', [k >> 1, k & 1]);
      out.push(b.length === _AE_PLAIN_CURVE.length && b.every((v, i) => v === _AE_PLAIN_CURVE[i]) ? null : b);
    }
    return out;
  }

  _restoreModCurves(curves) {
    if (!Array.isArray(curves) || !this.hasMatrix()) return;
    for (let k = 0; k < curves.length; k++) this._writeModCurveBlob(k, curves[k] || _AE_PLAIN_CURVE);
  }

  _postModCurves() {
    if (this._workletNode && this._mode === 'worklet' && this.hasMatrix()) {
      this._workletNode.port.postMessage({ type: 'modCurves', curves: this._captureModCurves() });
    }
  }

  // Sends LFO `l`'s graph and changed params from the shadow engine to the worklet and listeners.
  _lfoChanged(l) {
    const ex = this._shadowExports;
    const p = this._shadowPtr;
    const blob = this._readLfoGraphBlob(l);
    if (this._lfoPending && blob) this._lfoPending[l] = blob;
    const graphs = new Array(10).fill(null);
    graphs[l] = blob;
    this._postLfoGraphs(graphs);
    const ids = Array.from(this._lfoExt(ex.engine_lfo_param_ids(p, l)));
    const changed = [];
    for (const id of ids) {
      const v = ex.engine_get_param(p, id);
      if (this._params[id] === v) continue;
      this._params[id] = v;
      changed.push(id);
      if (this._workletNode && this._mode === 'worklet') this._workletNode.port.postMessage({ type: 'setParam', id, val: v });
    }
    for (const id of changed) this._emit('param', id, this._params[id]);
    if (!changed.includes(1780 + l)) this._emit('param', 1780 + l, this._params[1780 + l]);
  }

  _lfoRun(l, undo, fn) {
    const ex = undo ? this._histEx() : null;
    if (ex) ex.hist_mark(this._hist, this._shadowPtr);
    const r = fn();
    if (r > 0) {
      if (ex && ex.hist_push_mark(this._hist)) this._emit('history');
      this._lfoChanged(l);
    }
    return r;
  }

  // Editor operation LFO_OP.* on LFO l; -1 rejected, 0 unchanged, > 0 changed (undo pushed when asked).
  lfoEdit(l, op, args = [], undo = false) {
    const ex = this._lfoEx();
    if (!ex) return -1;
    const a = (i) => Number(args[i]) || 0;
    if (op === LFO_OP.Select || op === LFO_OP.SelectRect) {
      return ex.engine_lfo_edit(this._shadowPtr, l, op, a(0), a(1), a(2), a(3), a(4));
    }
    return this._lfoRun(l, undo, () => ex.engine_lfo_edit(this._shadowPtr, l, op, a(0), a(1), a(2), a(3), a(4)));
  }

  // Everything the LFO editor draws for a plot `width` px wide, or null.
  lfoView(l, width) {
    const ex = this._lfoEx();
    if (!ex) return null;
    const len = ex.engine_lfo_view(this._shadowPtr, l, width);
    if (!len) return null;
    const b = this._lfoExt(len).slice();
    const n = b[0];
    const pts = [];
    for (let i = 0; i < n; i++) {
      const o = LFO_VIEW_HEADER + i * LFO_VIEW_STRIDE;
      pts.push({ x: b[o], y: b[o + 1], c: b[o + 2], sel: b[o + 3] > 0, bus: [b[o + 4], b[o + 5], b[o + 6]], yRange: [b[o + 7], b[o + 8]], xRange: [b[o + 9], b[o + 10]] });
    }
    const h0 = LFO_VIEW_HEADER + n * LFO_VIEW_STRIDE;
    const handles = [];
    for (let i = 0; i < n - 1; i++) handles.push(Number.isNaN(b[h0 + 2 * i]) ? null : [b[h0 + 2 * i], b[h0 + 2 * i + 1]]);
    const l0 = h0 + 2 * (n - 1);
    return {
      points: pts,
      handles,
      line: b.subarray(l0, l0 + 2 * b[1]),
      output: b.subarray(l0 + 2 * b[1], l0 + 2 * b[1] + b[2]),
      on: b[3] > 0,
      gridX: b[4],
      gridY: b[5],
      loopX: b[6],
      phase: b[7],
      type: b[8],
      selected: b[9],
    };
  }

  // n evenly spaced values of a user shape [[x, y, c]] or factory shape `index`.
  lfoShapeCurve(shape, n) {
    const ex = this._lfoEx();
    if (!ex) return new Float32Array(n);
    const len = typeof shape === 'number' ? ex.engine_lfo_factory_points(this._shadowPtr, shape) : this._lfoPutPoints(shape.slice(0, 64));
    return this._lfoExt(ex.engine_lfo_blob_curve(this._shadowPtr, len, n)).slice();
  }

  // Whether LFO l plays user shape [[x, y, c]] or factory shape `index`.
  lfoPlaysShape(l, shape) {
    const ex = this._lfoEx();
    if (!ex) return false;
    const len = typeof shape === 'number' ? ex.engine_lfo_factory_points(this._shadowPtr, shape) : this._lfoPutPoints(shape.slice(0, 64));
    return ex.engine_lfo_matches(this._shadowPtr, l, len) === 1;
  }

  lfoFactoryMatch(l) {
    const ex = this._lfoEx();
    return ex ? ex.engine_lfo_factory_match(this._shadowPtr, l) : -1;
  }

  // Loads user shape points [[x, y, c]] (grid [x, y] optional) into LFO l, with undo.
  lfoLoadPoints(l, pts, grid) {
    const ex = this._lfoEx();
    if (!ex) return -1;
    return this._lfoRun(l, true, () => ex.engine_lfo_load_points(this._shadowPtr, l, this._lfoPutPoints(pts, grid)));
  }

  // The current points of LFO l as [[x, y, c]] for saving a user shape.
  lfoPoints(l) {
    const v = this.lfoView(l, 16);
    return v ? v.points.map((p) => [p.x, p.y, p.c]) : [];
  }

  // Beats per cycle of each LFO sync division.
  lfoSyncBeats() {
    const ex = this._lfoEx();
    return ex ? Array.from(this._lfoExt(ex.engine_lfo_sync_beats(this._shadowPtr))) : [];
  }

  // Sync divisions DELAY and RISE step through with BPM on (value v > 0 is entry v - 1).
  lfoTimeDivs() {
    const ex = this._lfoEx();
    return ex ? Array.from(this._lfoExt(ex.engine_lfo_time_divs(this._shadowPtr))) : [];
  }

  // Synced-rate menu of LFO l: { list: [[div, tripDot]], cur }.
  lfoRateMenu(l) {
    const ex = this._lfoEx();
    if (!ex) return { list: [], cur: -1 };
    const b = this._lfoExt(ex.engine_lfo_rate_menu(this._shadowPtr, l));
    const list = [];
    for (let i = 0; i < b[0]; i++) list.push([b[2 + 2 * i], b[3 + 2 * i]]);
    return { list, cur: b[1] };
  }

  lfoCopy(src, dst) {
    const ex = this._lfoEx();
    return !!ex && this._lfoRun(dst, true, () => ex.engine_lfo_copy(this._shadowPtr, src, dst)) > 0;
  }

  // Turns LFO l's shape into oscillator osc's wavetable and selects it there.
  lfoToWavetable(l, osc) {
    const ex = this._lfoEx();
    if (!ex) return false;
    const bank = ex.engine_lfo_to_wavetable(this._shadowPtr, l, osc);
    if (bank < 0) return false;
    this.pushUndo();
    if (!this.setContentWavetable(osc, this._lfoExt(16 * 1024).slice())) return false;
    this.setParam(100 + osc * 20 + 2, bank, false);
    return true;
  }

  // { counts: matrix rows per LFO, visible: LFO tabs to show }.
  lfoAssignments() {
    const ex = this._lfoEx();
    if (!ex) return { counts: new Array(10).fill(0), visible: 10 };
    const b = Array.from(this._lfoExt(ex.engine_lfo_assignments(this._shadowPtr)));
    return { counts: b.slice(0, 10), visible: b[10] };
  }

  // Matrix destination of the (skip + 1)th bus no point of LFO l uses (0 when none is free).
  lfoNextBusParam(l, skip = 0) {
    const ex = this._lfoEx();
    return ex ? ex.engine_lfo_next_bus_param(this._shadowPtr, l, skip) : 0;
  }

  // Bus number (1-based) of matrix destination id on LFO l, or 0.
  lfoBusOfParam(l, id) {
    const ex = this._lfoEx();
    return ex ? ex.engine_lfo_bus_of_param(l, id) : 0;
  }

  // Weight of each point in a relative drag of point i (0 = not moving).
  lfoDragWeights(l, i) {
    const ex = this._lfoEx();
    return ex && ex.engine_lfo_drag_weights ? Array.from(this._lfoExt(ex.engine_lfo_drag_weights(this._shadowPtr, l, i))) : [];
  }

  // True when LFO l's depth / skew / steps / invert change its shape.
  lfoExtrasActive(l) {
    const ex = this._lfoEx();
    return !!ex && ex.engine_lfo_extras_active(this._shadowPtr, l) > 0;
  }

  // --- Factory LFO shapes: generated and loaded by the engine; JS only lists them ---
  getLfoFactoryShapes() {
    if (this._lfoFactory) return this._lfoFactory;
    const ex = this._shadowExports;
    const p = this._shadowPtr;
    if (!ex || !p || typeof ex.engine_lfo_factory_count !== 'function') return [];
    const dec = new TextDecoder();
    const out = [];
    const n = ex.engine_lfo_factory_count();
    for (let i = 0; i < n; i++) {
      const tl = ex.engine_lfo_factory_info(p, i);
      const t = dec.decode(new Uint8Array(ex.memory.buffer, ex.engine_text_ptr(p), tl).slice()).split('\n');
      out.push(Object.freeze({ index: i, name: t[0], category: t[1], syncDiv: Number(t[2]), tripDot: Number(t[3]) }));
    }
    this._lfoFactory = Object.freeze(out);
    return this._lfoFactory;
  }

  loadLfoFactoryShape(lfoIdx, index, withRate = false) {
    const ex = this._shadowExports;
    if (!ex || !this._shadowPtr || typeof ex.engine_lfo_factory_load !== 'function') return false;
    return this._lfoRun(lfoIdx | 0, false, () => ex.engine_lfo_factory_load(this._shadowPtr, lfoIdx | 0, index | 0, withRate ? 1 : 0)) > 0;
  }

  // Performance state (wheels, transport, HOLD, analyzer pause) is listed by the engine; snapshots leave it alone.
  _isLiveParam(id) {
    const ex = this._shadowExports;
    return !!(ex && typeof ex.param_is_live === 'function' && ex.param_is_live(id >>> 0));
  }

  applySnapshot(snapshot) {
    if (!snapshot || typeof snapshot !== 'object') return;
    const filtered = {};
    const keys = Object.keys(snapshot);
    for (let i = 0; i < keys.length; i++) {
      const id = Number(keys[i]);
      if (!Number.isFinite(id)) continue;
      if (this.isLocked(id) || this._isLiveParam(id)) continue;
      filtered[id] = Number(snapshot[keys[i]]);
    }
    this._applySnapshotToShadow(filtered);
    if (Array.isArray(snapshot.__lfo)) {
      for (let l = 0; l < snapshot.__lfo.length; l++) this._writeLfoGraphBlob(l, snapshot.__lfo[l]);
    }
    this._restoreModCurves(snapshot.__mcurve);
    if (this._workletNode && this._mode === 'worklet') {
      this._workletNode.port.postMessage({ type: 'applySnapshot', snapshot: this._buildSnapshotPairs() });
      if (Array.isArray(snapshot.__lfo)) this._postLfoGraphs(snapshot.__lfo);
      else this._postModCurves();
    }
    this._emit('refresh');
  }

  // --- Recording and export ---
  getAudioContext() {
    return this._ctx || null;
  }

  isRecording() {
    return !!this._rec;
  }

  // The engine collects its own output while recording (crates/dsp capture); the thread that runs
  // the audio callback hands the chunks over, so UI load on this thread cannot drop audio.
  async startRecording() {
    if (this._rec) return;
    await this.ensureRunning();
    if (!this._ctx || !this._outNode) throw new Error('Audio is not running');
    const rec = { mode: this._mode, l: [], r: [], frames: 0, dropped: 0, done: null };
    if (rec.mode === 'worklet') {
      this._workletNode.port.postMessage({ type: 'captureStart' });
    } else {
      if (!this._shadowExports || typeof this._shadowExports.capture_start !== 'function') throw new Error('Recording needs the Rust engine');
      this._shadowExports.capture_start(this._shadowPtr);
    }
    this._rec = rec;
    this._emit('record', true);
  }

  _captureBlock(msg) {
    const rec = this._recEnding || this._rec;
    if (!rec) return;
    if (msg.l && msg.l.length) {
      rec.l.push(msg.l);
      rec.r.push(msg.r);
      rec.frames += msg.l.length;
    }
    if (msg.done) {
      rec.dropped = msg.dropped || 0;
      if (rec.done) rec.done();
    }
  }

  _captureDrainShadow() {
    const ex = this._shadowExports;
    const n = ex.capture_take(this._shadowPtr);
    if (!n) return;
    const heap = this._bindShadowHeap();
    const l = ex.capture_ptr(this._shadowPtr, 0) >>> 2;
    const r = ex.capture_ptr(this._shadowPtr, 1) >>> 2;
    this._captureBlock({ l: heap.slice(l, l + n), r: heap.slice(r, r + n) });
  }

  getRecordingSeconds() {
    return this._rec ? this._rec.frames / this._ctx.sampleRate : 0;
  }

  // Resolves with the take { l, r, sampleRate, dropped } once the last chunk has arrived (null when not recording).
  stopRecording() {
    const rec = this._rec;
    if (!rec) return Promise.resolve(null);
    this._rec = null;
    this._emit('record', false);
    const finish = () => {
      const join = (chunks) => {
        const out = new Float32Array(rec.frames);
        let o = 0;
        for (let i = 0; i < chunks.length; i++) {
          out.set(chunks[i], o);
          o += chunks[i].length;
        }
        return out;
      };
      return { l: join(rec.l), r: join(rec.r), sampleRate: this._ctx.sampleRate, dropped: rec.dropped };
    };
    if (rec.mode !== 'worklet') {
      this._rec = rec;
      this._shadowExports.capture_stop(this._shadowPtr);
      this._captureDrainShadow();
      this._rec = null;
      rec.dropped = this._shadowExports.capture_dropped(this._shadowPtr);
      return Promise.resolve(finish());
    }
    this._recEnding = rec;
    return new Promise((resolve) => {
      const timer = setTimeout(() => rec.done(), 2000);
      rec.done = () => {
        clearTimeout(timer);
        rec.done = null;
        if (this._recEnding === rec) this._recEnding = null;
        resolve(finish());
      };
      this._workletNode.port.postMessage({ type: 'captureStop' });
    });
  }

  // Offline render of the pattern in the Rust engine (faster than real time)
  bouncePattern(bars = 4, tailBars = 1) {
    const ex = this._shadowExports;
    if (!ex || !this._shadowPtr || typeof ex.engine_bounce_pattern !== 'function') {
      throw new Error('Bounce needs the Rust engine');
    }
    const sr = this._ctx ? this._ctx.sampleRate : this._sampleRate || 48000;
    const n = ex.engine_bounce_pattern(this._shadowPtr, sr, bars, tailBars);
    try {
      const l = new Float32Array(ex.memory.buffer, ex.engine_bounce_ptr(this._shadowPtr, 0), n).slice();
      const r = new Float32Array(ex.memory.buffer, ex.engine_bounce_ptr(this._shadowPtr, 1), n).slice();
      return { l, r, sampleRate: sr };
    } finally {
      ex.engine_bounce_clear(this._shadowPtr);
    }
  }

  // Keyboard TRANSPOSE / KEY / SCALE (engine params 1507-1509): the engine conforms keyboard, MIDI, clip and arp notes
  setKeyboardTuning(t) {
    if (t.transpose != null) this.setParam(1507, t.transpose);
    if (t.key != null) this.setParam(1508, t.key);
    if (t.scale != null) this.setParam(1509, t.scale);
  }

  getKeyboardTuning() {
    return { transpose: Math.round(this.getParam(1507)), key: Math.round(this.getParam(1508)), scale: Math.round(this.getParam(1509)) };
  }

  // Patch text of a freshly created engine (the reference synth's "Init Preset")
  getInitPatchText() {
    const ex = this._shadowExports;
    if (!ex || typeof ex.engine_export_patch !== 'function' || typeof ex.engine_destroy !== 'function') return null;
    if (typeof ex.engine_init_patch !== 'function') return null;
    const p = ex.engine_create(this._ctx ? this._ctx.sampleRate : 48000);
    ex.engine_init_patch(p);
    const len = ex.engine_export_patch(p);
    const text = new TextDecoder().decode(new Uint8Array(ex.memory.buffer, ex.engine_text_ptr(p), len).slice());
    ex.engine_destroy(p);
    return text;
  }

  // File formats (crates/formats): one job per wasm instance, bytes in, results read back.
  _fmt() {
    const ex = this._shadowExports;
    if (!ex || typeof ex.formats_job_new !== 'function') throw new Error('Audio engine is not ready');
    if (!this._fmtJob || this._fmtJob.ex !== ex) this._fmtJob = { ex, job: ex.formats_job_new() };
    return this._fmtJob;
  }

  _fmtBytes(ptr, len) {
    return new Uint8Array(this._fmtJob.ex.memory.buffer, ptr, len).slice();
  }

  _fmtText() {
    const { ex, job } = this._fmtJob;
    return new TextDecoder().decode(this._fmtBytes(ex.formats_job_text_ptr(job), ex.formats_job_text_len(job)));
  }

  _fmtBuf(i) {
    const { ex, job } = this._fmtJob;
    return new Float32Array(ex.memory.buffer, ex.formats_job_buf_ptr(job, i), ex.formats_job_buf_len(job, i)).slice();
  }

  _fmtInput(bytes) {
    const { ex, job } = this._fmtJob;
    const ptr = ex.formats_job_input(job, bytes.length);
    if (!ptr) throw new Error(`File is too large (${Math.round(bytes.length / 1048576)} MB)`);
    new Uint8Array(ex.memory.buffer, ptr, bytes.length).set(bytes);
  }

  // l / r: Float32Array channels (r optional) -> Blob of a 16-bit WAV file.
  encodeWav(l, r, sampleRate, format = 16) {
    const { ex, job } = this._fmt();
    const chans = r ? [l, r] : [l];
    chans.forEach((c, i) => {
      const ptr = ex.formats_job_buf_reserve(job, i, c.length);
      new Float32Array(ex.memory.buffer, ptr, c.length).set(c);
    });
    const len = ex.formats_wav_encode(job, chans.length, sampleRate, format);
    return new Blob([this._fmtBytes(ex.formats_job_out_ptr(job), len)], { type: 'audio/wav' });
  }

  // WAV file bytes -> { pcm (mono), sampleRate, frameSize }; throws with the reason.
  parseWav(buf) {
    const { ex, job } = this._fmt();
    this._fmtInput(buf instanceof Uint8Array ? buf : new Uint8Array(buf));
    const ok = ex.formats_wav_decode(job);
    const text = this._fmtText();
    if (!ok) throw new Error(text);
    const info = JSON.parse(text);
    return { pcm: this._fmtBuf(0), sampleRate: info.sampleRate, frameSize: info.frameSize };
  }

  presetImportMaxBytes() {
    return this._fmt().ex.formats_import_max_bytes();
  }

  _fmtPath(path) {
    const { ex, job } = this._fmt();
    const p = new TextEncoder().encode(String(path || '')).subarray(0, 4096);
    const ptr = ex.formats_job_path(job, p.length);
    new Uint8Array(ex.memory.buffer, ptr, p.length).set(p);
  }

  // Whether a picked file (relative path, size in bytes) is worth reading for an import.
  presetImportWants(path, size) {
    this._fmtPath(path);
    return !!this._fmtJob.ex.formats_import_wants(this._fmtJob.job, size);
  }

  // Queues one picked file (zip archives expand into their entries); returns the number queued.
  presetImportAdd(bytes, path) {
    this._fmtPath(path);
    this._fmtInput(bytes);
    return this._fmtJob.ex.formats_import_add(this._fmtJob.job);
  }

  // Next imported item: { info, patch, bufs, tables } or null when the queue is empty.
  // tables: storage text of the embedded wavetables ('' without any), read back by applyWavetableText.
  presetImportNext() {
    const { ex, job } = this._fmt();
    if (!ex.formats_import_next(job)) return null;
    const info = JSON.parse(this._fmtText());
    const patch = new TextDecoder().decode(this._fmtBytes(ex.formats_job_patch_ptr(job), ex.formats_job_patch_len(job)));
    const used = [...(info.wavetables || []), ...(info.samples || [])].map((x) => x.buf);
    const bufs = [];
    for (const i of used) bufs[i] = this._fmtBuf(i);
    const tables = new TextDecoder().decode(this._fmtBytes(ex.formats_job_out_ptr(job), ex.formats_job_out_len(job)));
    return { info, patch, bufs, tables };
  }

  // Ends the run: { kept, lines } where lines say what was skipped.
  presetImportFinish() {
    const { ex, job } = this._fmt();
    ex.formats_import_finish(job);
    return JSON.parse(this._fmtText());
  }

  // Stored wavetable text of an imported preset -> the oscillators' content wavetables; returns how many loaded.
  applyWavetableText(text) {
    const { ex, job } = this._fmt();
    this._fmtInput(new TextEncoder().encode(String(text || '')));
    const n = ex.formats_tables_unpack(job);
    const oscs = this._fmtBytes(ex.formats_job_text_ptr(job), ex.formats_job_text_len(job));
    let loaded = 0;
    for (let i = 0; i < n; i++) if (this.setContentWavetable(oscs[i], this._fmtBuf(i))) loaded++;
    return loaded;
  }

  noteOn(midiNote, velocity = 0.85) {
    const srcNote = Math.max(0, Math.min(127, Number(midiNote) | 0));
    const note = srcNote;
    const vel = Math.max(0.05, Math.min(1.0, Number(velocity) || 0.85));
    if (this._workletNode && this._mode === 'worklet') {
      this._workletNode.port.postMessage({ type: 'noteOn', note, vel });
    } else if (this._shadowExports && this._shadowPtr) {
      this._shadowExports.engine_note_on(this._shadowPtr, note, vel);
    }
    this._emit('note', { note: srcNote, on: true, velocity: vel });
  }

  noteOff(midiNote, releaseVelocity) {
    const srcNote = Math.max(0, Math.min(127, Number(midiNote) | 0));
    const note = srcNote;
    const vel = Number.isFinite(releaseVelocity) ? Math.max(0, Math.min(1, releaseVelocity)) : null;
    if (this._workletNode && this._mode === 'worklet') {
      this._workletNode.port.postMessage({ type: 'noteOff', note, vel });
    } else if (this._shadowExports && this._shadowPtr) {
      if (vel != null && typeof this._shadowExports.engine_note_off_vel === 'function') {
        this._shadowExports.engine_note_off_vel(this._shadowPtr, note, vel);
      } else {
        this._shadowExports.engine_note_off(this._shadowPtr, note);
      }
    }
    this._emit('note', { note: srcNote, on: false, velocity: 0 });
  }

  allNotesOff() {
    if (this._workletNode && this._mode === 'worklet') {
      this._workletNode.port.postMessage({ type: 'allNotesOff' });
    } else if (this._shadowExports && this._shadowPtr) {
      this._shadowExports.engine_all_notes_off(this._shadowPtr);
    }
    this._emit('note', { note: -1, on: false, velocity: 0 });
  }

  loadPreset(index) {
    const count = (this._shadowExports && this._shadowExports.engine_preset_count()) || 1;
    const idx = ((Number(index) | 0) % count + count) % count;
    this._userPresetName = null;
    this.pushUndo();
    this._holdLocks();
    let lockPairs = [];

    if (this._shadowExports && this._shadowPtr) {
      this._shadowExports.engine_load_preset(this._shadowPtr, idx);
      this._syncParamsFromShadow();
      lockPairs = this._reapplyLocks();
      this._refreshShadowTelemetry();
    }

    this._presetIndex = idx;
    if (this._workletNode && this._mode === 'worklet') {
      this._workletNode.port.postMessage({ type: 'loadPreset', index: idx });
      this._postLfoGraphs();
      if (lockPairs.length > 0) {
        this._workletNode.port.postMessage({ type: 'applySnapshot', snapshot: lockPairs });
      }
    }

    this._emit('preset', idx);
    this._emit('refresh');
    this._emit('status', this.getStatus());
  }

  eqAction(actionId) {
    const act = Number(actionId) | 0;
    this.pushUndo();
    this._holdLocks();
    let lockPairs = [];

    if (this._shadowExports && this._shadowPtr) {
      this._shadowExports.engine_eq_action(this._shadowPtr, act);
      this._syncParamsFromShadow();
      lockPairs = this._reapplyLocks();
      this._refreshShadowTelemetry();
    }

    if (this._workletNode && this._mode === 'worklet') {
      this._workletNode.port.postMessage({ type: 'eqAction', action: act });
      if (lockPairs.length > 0) {
        this._workletNode.port.postMessage({ type: 'applySnapshot', snapshot: lockPairs });
      }
    }
    this._emit('refresh');
  }

  // Factory FX rack (kind 0) and filter (kind 1) presets, listed and applied by the engine.
  listFactoryPresets(kind) {
    const ex = this._shadowExports;
    const pre = kind === 1 ? 'engine_filter_preset_' : 'engine_fx_preset_';
    if (!ex || !this._shadowPtr || typeof ex[pre + 'count'] !== 'function') return [];
    const out = [];
    const n = ex[pre + 'count']();
    for (let i = 0; i < n; i++) {
      const len = ex[pre + 'info'](this._shadowPtr, i);
      const text = new TextDecoder().decode(new Uint8Array(ex.memory.buffer, ex.engine_text_ptr(this._shadowPtr), len).slice());
      const [name, category] = text.split('\n');
      out.push({ index: i, name, category });
    }
    return out;
  }

  applyFactoryPreset(kind, index, arg = 0) {
    const ex = this._shadowExports;
    if (!ex || !this._shadowPtr) return;
    this.pushUndo();
    this._holdLocks();
    if (kind === 1) ex.engine_filter_preset_apply(this._shadowPtr, index >>> 0, arg >>> 0);
    else ex.engine_fx_preset_apply(this._shadowPtr, index >>> 0);
    this._syncParamsFromShadow();
    const lockPairs = this._reapplyLocks();
    this._refreshShadowTelemetry();
    if (this._workletNode && this._mode === 'worklet') {
      this._workletNode.port.postMessage({ type: 'fxFilterPreset', kind, index, arg });
      if (lockPairs.length > 0) {
        this._workletNode.port.postMessage({ type: 'applySnapshot', snapshot: lockPairs });
      }
    }
    this._emit('refresh');
  }

  factoryList(kind) {
    const ex = this._shadowExports;
    const pre = kind === 'arp' ? 'engine_factory_arp_' : 'engine_factory_clip_';
    if (!ex || !this._shadowPtr || typeof ex[pre + 'count'] !== 'function') return [];
    const out = [];
    const n = ex[pre + 'count']();
    for (let i = 0; i < n; i++) {
      const len = ex[pre + 'info'](this._shadowPtr, i);
      const f = new TextDecoder().decode(new Uint8Array(ex.memory.buffer, ex.engine_text_ptr(this._shadowPtr), len).slice()).split('\n');
      out.push(kind === 'arp'
        ? { index: i, name: f[0], category: f[1], info: f[2] || '' }
        : { index: i, name: f[0], category: f[1], key: f[2] || '', len16: Number(f[3]) || 16, bpm: f[4] || '', notes: Number(f[5]) || 0, bank: f[6] || '', tags: f[7] || '' });
    }
    return out;
  }

  loadFactory(kind, index, transpose = 0) {
    const ex = this._shadowExports;
    const fn = kind === 'arp' ? 'engine_factory_arp_load' : 'engine_factory_clip_load';
    if (!ex || !this._shadowPtr || typeof ex[fn] !== 'function') return false;
    this.pushUndo();
    const idx = Number(index) >>> 0;
    const tr = Number(transpose) | 0;
    const ok = kind === 'arp' ? ex[fn](this._shadowPtr, idx) : ex[fn](this._shadowPtr, idx, tr);
    if (!ok) return false;
    this._syncParamsFromShadow();
    this._refreshShadowTelemetry();
    if (this._workletNode && this._mode === 'worklet') {
      this._workletNode.port.postMessage({ type: 'factoryLoad', kind: kind === 'arp' ? 'arp' : 'clip', index: idx, transpose: tr });
    }
    this._emit('refresh');
    return true;
  }

  getTelemetry() {
    return this._telemetry;
  }

  getBandCurve(bandIdx) {
    const b = Number(bandIdx) | 0;
    if (b < 0 || b >= _AE_BAND_COUNT) return new Float32Array(_AE_BAND_BINS);
    if (this._mode !== 'worklet' && this._shadowExports && this._shadowPtr) {
      if (typeof this._shadowExports.engine_band_curve_ptr === 'function') {
        const ptr = this._shadowExports.engine_band_curve_ptr(this._shadowPtr, b);
        const heap = this._bindShadowHeap();
        if (ptr && heap) {
          const off = ptr >>> 2;
          this._bandCurves[b].set(heap.subarray(off, off + _AE_BAND_BINS));
        }
      }
    }
    return this._bandCurves[b];
  }

  /** Right / side summary EQ curves: 128 static dB bins, then 128 live dB bins. */
  getRsCurve() {
    if (this._mode !== 'worklet' && this._shadowExports && this._shadowPtr) this._readShadowRsCurve();
    return this._rsCurve;
  }

  getScCurve(module) {
    const out = new Float32Array(128);
    const x = this._shadowExports;
    if (!x || !this._shadowPtr || typeof x.engine_sc_curve_ptr !== 'function') return out;
    const ptr = x.engine_sc_curve_ptr(this._shadowPtr, Number(module) >>> 0);
    const heap = this._bindShadowHeap();
    if (ptr && heap) out.set(heap.subarray(ptr >>> 2, (ptr >>> 2) + 128));
    return out;
  }

  // ENV 1-4 panel (crates/wasm/src/env.rs): knob law, readouts, graph and curve handles come from Rust.
  _envEx(name) {
    const x = this._shadowExports;
    return x && this._shadowPtr && typeof x[name] === 'function' ? x : null;
  }

  envKnobParam(env, field) {
    const x = this._envEx('env_knob_param');
    return x ? x.env_knob_param(this._shadowPtr, env >>> 0, field >>> 0) : 0;
  }

  envKnobGet(env, field) {
    const x = this._envEx('env_knob_get');
    return x ? x.env_knob_get(this._shadowPtr, env >>> 0, field >>> 0) : 0;
  }

  envKnobValue(env, field, pos) {
    const x = this._envEx('env_knob_value');
    return x ? x.env_knob_value(this._shadowPtr, env >>> 0, field >>> 0, Number(pos)) : 0;
  }

  envKnobReadout(env, field, pos, levelDb) {
    const x = this._envEx('env_knob_readout');
    if (!x) return '';
    const len = x.env_knob_readout(this._shadowPtr, env >>> 0, field >>> 0, Number(pos), levelDb ? 1 : 0);
    return new TextDecoder().decode(new Uint8Array(x.memory.buffer, x.engine_text_ptr(this._shadowPtr), len).slice());
  }

  // viewMs 0: the locked auto-fit view; otherwise the unlocked view's width in ms.
  envGraph(env, beatGrid, viewMs = 0) {
    const x = this._envEx('env_graph');
    if (!x) return null;
    const n = x.env_graph(this._shadowPtr, env >>> 0, beatGrid ? 1 : 0, Number(viewMs) || 0);
    return new Float32Array(x.memory.buffer, x.engine_ext_pcm_ptr(this._shadowPtr), n).slice();
  }

  envKnobModPos(env, field, offset) {
    const x = this._envEx('env_knob_mod_pos');
    return x ? x.env_knob_mod_pos(this._shadowPtr, env >>> 0, field >>> 0, Number(offset) || 0) : 0;
  }

  envZoom(env, viewMs, dy) {
    const x = this._envEx('env_zoom');
    return x ? x.env_zoom(this._shadowPtr, env >>> 0, Number(viewMs) || 0, Number(dy) || 0) : 0;
  }

  paramFromNorm(id, n) {
    const x = this._envEx('param_from_norm');
    return x ? x.param_from_norm(id >>> 0, Number(n)) : null;
  }

  envCurveFromHandle(env, stage, level) {
    const x = this._envEx('env_curve_from_handle');
    return x ? x.env_curve_from_handle(this._shadowPtr, env >>> 0, stage >>> 0, Number(level)) : 50;
  }

  // BPM|MS switch: Rust returns the params the switch changes; each goes out as a normal param.
  envSetBpm(env, on) {
    const x = this._envEx('env_bpm_switch');
    if (!x) return;
    const n = x.env_bpm_switch(this._shadowPtr, env >>> 0, on ? 1 : 0);
    const pairs = new Float32Array(x.memory.buffer, x.engine_ext_pcm_ptr(this._shadowPtr), 2 * n).slice();
    for (let i = 0; i < n; i++) this.setParam(pairs[2 * i], pairs[2 * i + 1], false);
  }

  getWavetablePreview(bank, frame) {
    const out = new Float32Array(_AE_WT_PREVIEW_LEN);
    if (!this._shadowExports || !this._shadowPtr) return out;
    const b = Math.max(0, Math.min(11, Number(bank) | 0));
    const f = Math.max(0, Math.min(15, Number(frame) | 0));
    const ptr = this._shadowExports.engine_wt_preview_ptr(this._shadowPtr, b, f);
    const heap = this._bindShadowHeap();
    if (ptr && heap) {
      const off = ptr >>> 2;
      out.set(heap.subarray(off, off + _AE_WT_PREVIEW_LEN));
    }
    return out;
  }

  // Magnitude response (dB) of filter 0/1 computed by the engine: 128 log-spaced bins 20 Hz..20 kHz for the left
  // channel, then 128 for the right. null when the engine build has no such export.
  getFilterCurve(filterIdx) {
    const ex = this._shadowExports;
    if (!ex || !this._shadowPtr || typeof ex.engine_filter_curve_ptr !== 'function') return null;
    const ptr = ex.engine_filter_curve_ptr(this._shadowPtr, filterIdx ? 1 : 0);
    const heap = this._bindShadowHeap();
    if (!ptr || !heap) return null;
    return heap.slice(ptr >>> 2, (ptr >>> 2) + 256);
  }

  // Clip MIDI tool computed by the engine. notes: [{ s, l, p, v, sel }]; returns the new list or null.
  runMidiTool(tool, notes, opt) {
    const ex = this._shadowExports;
    if (!ex || typeof ex.miditool_run !== 'function') return null;
    const ptr = ex.miditool_buf_ptr() >>> 2;
    let heap = this._bindShadowHeap();
    const n = Math.min(256, notes.length);
    const params = opt.params || [];
    for (let i = 0; i < 16; i++) heap[ptr + i] = Number.isFinite(params[i]) ? params[i] : 0;
    for (let i = 0; i < n; i++) {
      const q = notes[i];
      heap.set([q.s, q.l, q.p, q.v, q.sel ? 1 : 0], ptr + 16 + 5 * i);
    }
    const count = ex.miditool_run(tool, n, opt.clipLen, opt.root, opt.scale, opt.seed >>> 0, opt.maxNotes);
    heap = this._bindShadowHeap();
    const out = [];
    for (let i = 0; i < count; i++) {
      const o = ptr + 16 + 5 * i;
      out.push({ s: heap[o], l: heap[o + 1], p: heap[o + 2], v: heap[o + 3], sel: heap[o + 4] >= 0.5 });
    }
    return out;
  }

  // kind 0: Float32Array of 768 min/max pairs; kind 1: 64 columns x 24 harmonic magnitudes
  getSampleView(bank, kind) {
    const out = new Float32Array(1536);
    const ex = this._shadowExports;
    if (!ex || !this._shadowPtr || typeof ex.engine_sample_view_ptr !== 'function') return null;
    const ptr = ex.engine_sample_view_ptr(this._shadowPtr, Math.max(0, bank | 0), kind ? 1 : 0);
    const heap = this._bindShadowHeap();
    if (ptr && heap) out.set(heap.subarray(ptr >>> 2, (ptr >>> 2) + 1536));
    return out;
  }

  _pushUserAudio(entry) {
    const ex = this._shadowExports;
    if (ex && this._shadowPtr && typeof ex.engine_load_user_sample === 'function') {
      const dstPtr = ex.engine_ext_pcm_ptr(this._shadowPtr);
      const heap = this._bindShadowHeap();
      if (dstPtr && heap) {
        heap.set(entry.pcm, dstPtr >>> 2);
        if (entry.kind === 'wavetable' && entry.slot > 0) ex.engine_load_user_wavetable_slot(this._shadowPtr, entry.slot);
        else if (entry.kind === 'wavetable') ex.engine_load_user_wavetable(this._shadowPtr);
        else ex.engine_load_user_sample(this._shadowPtr, entry.slot, entry.pcm.length, entry.cycles);
      }
    }
    if (this._workletNode && this._mode === 'worklet') {
      this._workletNode.port.postMessage({ type: 'userAudio', ...entry });
    }
  }

  _resendUserAudio() {
    const all = this._userAudio || {};
    Object.keys(all).forEach((k) => this._pushUserAudio(all[k]));
  }

  // Copies source PCM (any length, its own rate) into the engine's source buffer for `run(len)`.
  _withPcmIn(pcm, run) {
    const ex = this._shadowExports;
    if (!ex || !this._shadowPtr || typeof ex.engine_pcm_in_reserve !== 'function') {
      throw new Error('Audio import needs the Rust engine');
    }
    const n = Math.min(pcm.length, ex.engine_pcm_in_max());
    const ptr = ex.engine_pcm_in_reserve(this._shadowPtr, n);
    new Float32Array(ex.memory.buffer, ptr, n).set(n === pcm.length ? pcm : pcm.subarray(0, n));
    try {
      return run(n);
    } finally {
      ex.engine_pcm_in_free(this._shadowPtr);
    }
  }

  _readExtPcm(n) {
    const p = this._shadowExports.engine_ext_pcm_ptr(this._shadowPtr) >>> 2;
    return this._bindShadowHeap().slice(p, p + n);
  }

  _writeExtPcm(data, at = 0) {
    const p = this._shadowExports.engine_ext_pcm_ptr(this._shadowPtr) >>> 2;
    this._bindShadowHeap().set(data, p + at);
  }

  // Content-pack wavetable (`frames` frames of `frameLength`) to the engine's 16 x 1024 table.
  wavetableFromFrames(pcm, frames, frameLength) {
    const ex = this._shadowExports;
    return this._withPcmIn(pcm, (len) => this._readExtPcm(ex.engine_wavetable_from_frames(this._shadowPtr, len, frames | 0, frameLength | 0)));
  }

  wavetableFallback() {
    return this._readExtPcm(this._shadowExports.engine_wavetable_fallback(this._shadowPtr));
  }

  // Band-limited preview of a 16 x 1024 table, rendered by the engine.
  wavetableAudition(table, sampleRate, hz, seconds) {
    this._writeExtPcm(table);
    return this._readExtPcm(this._shadowExports.engine_wavetable_audition(this._shadowPtr, sampleRate, hz, seconds));
  }

  // Sampler instrument filter response from the engine: 128 dB values, log-spaced 20 Hz..20 kHz.
  samplerFilterCurve(type, slope, freq, res) {
    const ex = this._shadowExports;
    if (!ex || !this._shadowPtr || typeof ex.engine_sampler_filter_curve_ptr !== 'function') return null;
    const p = ex.engine_sampler_filter_curve_ptr(this._shadowPtr, type | 0, slope ? 1 : 0, freq, res, this._sampleRate) >>> 2;
    return this._bindShadowHeap().slice(p, p + 128);
  }

  supportsUserAudio() {
    return !!(this._shadowExports && typeof this._shadowExports.engine_load_user_sample === 'function');
  }

  async _decodeMono(arrayBuffer) {
    let ctx = this._ctx;
    let tempCtx = null;
    if (!ctx) {
      const AudioCtx = window.AudioContext || window.webkitAudioContext;
      if (!AudioCtx) throw new Error('AudioContext unavailable for decoding audio');
      tempCtx = new AudioCtx();
      ctx = tempCtx;
    }
    try {
      const decoded = await ctx.decodeAudioData(arrayBuffer.slice(0));
      const mono = new Float32Array(decoded.length);
      for (let ch = 0; ch < decoded.numberOfChannels; ch++) {
        const d = decoded.getChannelData(ch);
        for (let i = 0; i < mono.length; i++) mono[i] += d[i] / decoded.numberOfChannels;
      }
      return { mono, sampleRate: decoded.sampleRate };
    } finally {
      if (tempCtx && tempCtx.close) tempCtx.close().catch(() => {});
    }
  }

  // Load an audio file as user sample `slot` (0..3). `rootHz` is the pitch the recording plays at.
  async loadUserSampleFile(slot, arrayBuffer, rootHz = 65.41) {
    const { mono, sampleRate } = await this._decodeMono(arrayBuffer);
    const ex = this._shadowExports;
    const entry = this._withPcmIn(mono, (len) => {
      const n = ex.engine_shape_user_sample(this._shadowPtr, len, sampleRate, rootHz);
      return { kind: 'sample', slot: slot | 0, pcm: this._readExtPcm(n), cycles: ex.engine_shape_cycles(this._shadowPtr) };
    });
    this._userAudio = this._userAudio || {};
    this._userAudio['s' + (slot | 0)] = entry;
    this._pushUserAudio(entry);
    this._emit('userAudio');
    return { seconds: mono.length / sampleRate, samples: entry.pcm.length };
  }

  userPcmMax() {
    const ex = this._shadowExports;
    return ex && typeof ex.engine_user_pcm_max === 'function' ? ex.engine_user_pcm_max() : 65536;
  }

  supportsContentSlots() {
    return !!(this._shadowExports && typeof this._shadowExports.engine_load_user_wavetable_slot === 'function');
  }

  // Mono PCM at its own sample rate into user sample `slot`; the pitch reference is MIDI 36.
  setUserSamplePcm(slot, pcm, sampleRate) {
    const n = Math.min(pcm.length, this.userPcmMax());
    const data = n === pcm.length ? pcm : pcm.subarray(0, n);
    const entry = { kind: 'sample', slot: slot | 0, pcm: data, cycles: Math.max(0.01, 65.40639 * (n / sampleRate)) };
    this._userAudio = this._userAudio || {};
    this._userAudio['s' + (slot | 0)] = entry;
    this._pushUserAudio(entry);
    this._emit('userAudio');
  }

  // 16 x 1024 samples into the content wavetable slot of oscillator `osc` (bank 9 + osc)
  setContentWavetable(osc, pcm) {
    if (!pcm || pcm.length !== 16 * 1024 || !this.supportsContentSlots()) return false;
    const slot = 1 + Math.max(0, Math.min(2, osc | 0));
    const entry = { kind: 'wavetable', slot, pcm, cycles: 1 };
    this._userAudio = this._userAudio || {};
    this._userAudio['wt' + slot] = entry;
    this._pushUserAudio(entry);
    this._emit('userAudio');
    return true;
  }

  getUserSample(slot) {
    const e = this._userAudio && this._userAudio['s' + (slot | 0)];
    return e ? e.pcm : null;
  }

  // 16 frames x 1024 samples
  setUserWavetable(pcm) {
    if (!pcm || pcm.length !== 16 * 1024) return;
    const entry = { kind: 'wavetable', slot: 0, pcm, cycles: 1 };
    this._userAudio = this._userAudio || {};
    this._userAudio.wt = entry;
    this._pushUserAudio(entry);
    this._emit('userAudio');
  }

  // Slice an audio file into 16 single-cycle frames spread across its length.
  async loadUserWavetableFile(arrayBuffer) {
    const { mono } = await this._decodeMono(arrayBuffer);
    const ex = this._shadowExports;
    this.setUserWavetable(this._withPcmIn(mono, (len) => this._readExtPcm(ex.engine_wavetable_from_pcm(this._shadowPtr, len))));
  }

  // Additive wavetable from two harmonic magnitude sets (frame 1 morphs to frame 16).
  setUserWavetableHarmonics(harmA, harmB) {
    const ex = this._shadowExports;
    if (!ex || !this._shadowPtr || typeof ex.engine_wavetable_additive !== 'function') return;
    const H = Math.min(harmA.length, harmB.length, 511);
    this._writeExtPcm(Float32Array.from(harmA).subarray(0, H));
    this._writeExtPcm(Float32Array.from(harmB).subarray(0, H), H);
    this.setUserWavetable(this._readExtPcm(ex.engine_wavetable_additive(this._shadowPtr, H)));
    try {
      localStorage.setItem('bass-synth-user-wt-v1', JSON.stringify({ a: Array.from(harmA), b: Array.from(harmB) }));
    } catch (_) {}
  }

  getUserWavetableHarmonics() {
    try {
      const d = JSON.parse(localStorage.getItem('bass-synth-user-wt-v1') || 'null');
      if (d && Array.isArray(d.a) && Array.isArray(d.b)) return d;
    } catch (_) {}
    return null;
  }

  // MIDI (crates/dsp/src/midi_map.rs): the engine decodes messages and owns the CC map, MIDI learn and the
  // tapers; the map is kept in localStorage as text only the engine reads.
  _midiEx() {
    return this._envEx('midi_message');
  }

  _midiRestore(learnTarget) {
    const x = this._midiEx();
    if (!x) return;
    let text = null;
    try {
      text = localStorage.getItem(_AE_MIDI_MAP_KEY);
    } catch (_) {}
    if (text) {
      const bytes = new TextEncoder().encode(text).subarray(0, x.engine_text_max());
      new Uint8Array(x.memory.buffer, x.engine_text_ptr(this._shadowPtr), bytes.length).set(bytes);
      x.midi_map_import(this._shadowPtr, bytes.length);
    }
    if (learnTarget >= 0) x.midi_learn_start(this._shadowPtr, learnTarget);
  }

  _midiStore() {
    const x = this._midiEx();
    if (!x) return;
    const len = x.midi_map_export(this._shadowPtr);
    const text = new TextDecoder().decode(new Uint8Array(x.memory.buffer, x.engine_text_ptr(this._shadowPtr), len).slice());
    try {
      localStorage.setItem(_AE_MIDI_MAP_KEY, text);
    } catch (_) {}
  }

  startMidiLearn(paramId) {
    const id = Number(paramId);
    const x = this._midiEx();
    if (x) x.midi_learn_start(this._shadowPtr, id >>> 0);
    this._emit('midiLearn', id);
  }

  clearMidiLearn(paramId) {
    const x = this._midiEx();
    if (x && x.midi_learn_clear(this._shadowPtr, Number(paramId) >>> 0)) this._midiStore();
  }

  isMidiMapped(paramId) {
    const x = this._midiEx();
    return !!(x && x.midi_param_mapped(this._shadowPtr, Number(paramId) >>> 0));
  }

  // One raw MIDI message (Uint8Array): the engine returns [kind, a, b, c] rows, each sent on as a normal call.
  handleMidiMessage(data) {
    const x = this._midiEx();
    if (!x || !data) return;
    const n = x.midi_message(this._shadowPtr, data[0] >>> 0, data[1] >>> 0, data[2] >>> 0, data.length >>> 0);
    const rows = new Float32Array(x.memory.buffer, x.engine_ext_pcm_ptr(this._shadowPtr), 4 * n).slice();
    for (let i = 0; i < rows.length; i += 4) {
      const a = rows[i + 1];
      const b = rows[i + 2];
      switch (rows[i]) {
        case 1:
          this.ensureRunning().catch(() => {});
          this.noteOn(a, b);
          break;
        case 2:
          this.noteOff(a, b < 0 ? undefined : b);
          break;
        case 3:
          this.noteExpression(a, b, rows[i + 3]);
          break;
        case 4:
          this.setParam(a, b, false);
          break;
        case 5:
          this.allNotesOff();
          break;
        case 6:
          this._midiStore();
          this._emit('midiLearn', null);
          break;
        default:
          break;
      }
    }
  }

  async analyzeAudioFile(arrayBuffer) {
    if (!this._ready || !this._shadowExports || !this._shadowPtr) {
      throw new Error('Engine not initialized');
    }
    let ctx = this._ctx;
    let tempCtx = null;
    if (!ctx) {
      const AudioCtx =
        (typeof window !== 'undefined' && (window.AudioContext || window.webkitAudioContext)) ||
        (typeof globalThis !== 'undefined' && (globalThis.AudioContext || globalThis.webkitAudioContext));
      if (!AudioCtx) throw new Error('AudioContext unavailable for decoding audio');
      tempCtx = new AudioCtx();
      ctx = tempCtx;
    }

    try {
      const decoded = await ctx.decodeAudioData(arrayBuffer.slice(0));
      const chCount = decoded.numberOfChannels || 1;
      const mono = new Float32Array(decoded.length);
      for (let ch = 0; ch < chCount; ch++) {
        const chData = decoded.getChannelData(ch);
        for (let i = 0; i < mono.length; i++) mono[i] += chData[i] / chCount;
      }
      // The engine resamples to each analyser's own rate (the worklet runs at the context rate).
      const ex = this._shadowExports;
      const srcRate = decoded.sampleRate;
      const samples = this._withPcmIn(mono, (len) => {
        if (this._workletNode && this._mode === 'worklet') {
          const n = ex.engine_analysis_pcm(this._shadowPtr, len, srcRate, this._sampleRate);
          this._workletNode.port.postMessage({ type: 'analyzeExtPcm', pcm: this._readExtPcm(n) });
        }
        const n = ex.engine_analysis_pcm(this._shadowPtr, len, srcRate, 0);
        ex.engine_analyze_ext_pcm(this._shadowPtr, n);
        return n;
      });
      this._refreshShadowTelemetry();
      this._emit('refresh');
      return { samples, sampleRate: srcRate };
    } finally {
      if (tempCtx && typeof tempCtx.close === 'function') {
        try {
          await tempCtx.close();
        } catch (_) {}
      }
    }
  }

  // --- Synth history: undo / redo, the A-H slots and A/B compare are kept and applied by the engine
  // (crates/dsp/src/history.rs); JS mirrors the result to the param cache, the worklet and the UI ---
  _histEx() {
    const ex = this._shadowExports;
    if (!ex || !this._shadowPtr || typeof ex.hist_create !== 'function') return null;
    if (!this._hist) this._hist = ex.hist_create();
    return ex;
  }

  _histBlob() {
    const ex = this._shadowExports;
    const n = ex.hist_blob_save(this._hist);
    return new Float32Array(ex.memory.buffer, ex.hist_blob_ptr(this._hist), n).slice();
  }

  _histBlobLoad(blob) {
    const ex = this._histEx();
    if (!ex) return;
    const ptr = ex.hist_blob_reserve(this._hist, blob.length);
    new Float32Array(ex.memory.buffer, ptr, blob.length).set(blob);
    ex.hist_blob_load(this._hist, blob.length);
  }

  // After the engine restored a snapshot.
  _histRestored() {
    const ex = this._shadowExports;
    for (let i = 0; i < _AE_ALL_PARAM_IDS.length; i++) {
      const id = _AE_ALL_PARAM_IDS[i];
      if (!ex.hist_live(id)) this._params[id] = ex.engine_get_param(this._shadowPtr, id);
    }
    this._refreshShadowTelemetry();
    if (this._workletNode && this._mode === 'worklet') {
      this._workletNode.port.postMessage({ type: 'applySnapshot', snapshot: this._buildSnapshotPairs() });
      this._postLfoGraphs();
    }
    this._emit('refresh');
  }

  saveSlot(slotIdx) {
    const ex = this._histEx();
    if (ex) ex.hist_slot_store(this._hist, this._shadowPtr, Number(slotIdx) | 0);
    this._emit('refresh');
  }

  _slotRecalled(loaded) {
    if (loaded) {
      this._emit('history');
      this._histRestored();
    } else {
      this._emit('refresh');
    }
  }

  loadSlot(slotIdx) {
    const ex = this._histEx();
    if (ex) this._slotRecalled(ex.hist_slot_recall(this._hist, this._shadowPtr, Number(slotIdx) | 0));
  }

  getActiveSlot() {
    const ex = this._histEx();
    return ex ? ex.hist_slot_active(this._hist) : 0;
  }

  toggleAB() {
    const ex = this._histEx();
    if (ex) this._slotRecalled(ex.hist_ab_toggle(this._hist, this._shadowPtr));
    return this.getActiveSlot();
  }

  pushUndo() {
    const ex = this._histEx();
    if (ex) ex.hist_push(this._hist, this._shadowPtr);
    this._emit('history');
  }

  _histStep(fn) {
    const ex = this._histEx();
    if (!ex || !ex[fn](this._hist, this._shadowPtr)) return false;
    this._histRestored();
    this._emit('history');
    return true;
  }

  undo() {
    return this._histStep('hist_undo');
  }

  redo() {
    return this._histStep('hist_redo');
  }

  // Steps the synth history can go back / forward.
  undoDepth() {
    const ex = this._histEx();
    return ex ? ex.hist_depth(this._hist, 0) : 0;
  }

  redoDepth() {
    const ex = this._histEx();
    return ex ? ex.hist_depth(this._hist, 1) : 0;
  }

  getPatchText() {
    const ex = this._shadowExports;
    if (!ex || !this._shadowPtr || typeof ex.engine_export_patch !== 'function') return '';
    const len = ex.engine_export_patch(this._shadowPtr);
    const ptr = ex.engine_text_ptr(this._shadowPtr);
    const bytes = new Uint8Array(ex.memory.buffer, ptr, len);
    return new TextDecoder().decode(bytes.slice());
  }

  // Patch files (crates/formats/src/patch_file.rs): the engine reads and writes every form, old versions
  // included; text goes in and out through its file buffer.
  _putPatchFile(x, text) {
    const bytes = new TextEncoder().encode(text);
    const ptr = x.patch_file_buf(this._shadowPtr, bytes.length);
    if (!ptr) return false;
    new Uint8Array(x.memory.buffer, ptr, bytes.length).set(bytes);
    return true;
  }

  // kind: 0 not a patch file, 1 patch text, 2 patch text in the JSON wrapper, 3 version 1 JSON.
  _inspectPatchFile(text) {
    const x = this._envEx('patch_file_inspect');
    const none = { kind: 0, presetIndex: -1, locks: null };
    if (!x || typeof text !== 'string' || !this._putPatchFile(x, text)) return none;
    const kind = x.patch_file_inspect(this._shadowPtr);
    if (kind < 2) return { ...none, kind };
    const ext = x.engine_ext_pcm_ptr(this._shadowPtr);
    const head = new Float32Array(x.memory.buffer, ext, 3);
    const locks = head[1] ? Array.from(new Float32Array(x.memory.buffer, ext + 12, head[2])) : null;
    return { kind, presetIndex: head[0], locks };
  }

  // Loads a patch file the engine recognised, keeping the locked params.
  _loadPatchFile(text) {
    const x = this._envEx('patch_file_load');
    this.pushUndo();
    this._holdLocks();
    if (!x || !this._putPatchFile(x, text) || x.patch_file_load(this._shadowPtr) !== 1) {
      throw new Error('Not a Bass Synth patch');
    }
    this._syncParamsFromShadow();
    this._reapplyLocks();
    this._refreshShadowTelemetry();
    if (this._workletNode && this._mode === 'worklet') {
      this._workletNode.port.postMessage({ type: 'allNotesOff' });
      this._workletNode.port.postMessage({ type: 'applySnapshot', snapshot: this._buildSnapshotPairs() });
      this._postLfoGraphs();
    }
    this._emit('refresh');
  }

  loadPatchText(text) {
    if (this._inspectPatchFile(text).kind !== 1) {
      throw new Error('Not a Bass Synth patch');
    }
    this._loadPatchFile(text);
  }

  listUserPresets() {
    try {
      const raw = globalThis.localStorage ? globalThis.localStorage.getItem(_AE_USER_PRESET_KEY) : null;
      const list = raw ? JSON.parse(raw) : [];
      return Array.isArray(list) ? list.filter((p) => p && typeof p.name === 'string' && typeof p.patch === 'string') : [];
    } catch (_) {
      return [];
    }
  }

  _storeUserPresets(list) {
    try {
      globalThis.localStorage.setItem(_AE_USER_PRESET_KEY, JSON.stringify(list));
      return true;
    } catch (_) {
      return false;
    }
  }

  saveUserPreset(name, category) {
    const clean = String(name || '').trim().slice(0, 48);
    if (!clean) return false;
    const list = this.listUserPresets().filter((p) => p.name !== clean);
    list.push(category ? { name: clean, patch: this.getPatchText(), category: String(category) } : { name: clean, patch: this.getPatchText() });
    list.sort((a, b) => a.name.localeCompare(b.name));
    if (!this._storeUserPresets(list)) return false;
    this._userPresetName = clean;
    this._emit('preset', this._presetIndex);
    return true;
  }

  loadUserPreset(name) {
    const hit = this.listUserPresets().find((p) => p.name === name);
    if (!hit) return false;
    this.loadPatchText(hit.patch);
    this._userPresetName = hit.name;
    this._emit('preset', this._presetIndex);
    this._emit('status', this.getStatus());
    return true;
  }

  deleteUserPreset(name) {
    const list = this.listUserPresets();
    const next = list.filter((p) => p.name !== name);
    if (next.length === list.length || !this._storeUserPresets(next)) return false;
    if (this._userPresetName === name) this._userPresetName = null;
    this._emit('preset', this._presetIndex);
    return true;
  }

  getUserPresetName() {
    return this._userPresetName;
  }

  exportJson() {
    const x = this._envEx('patch_file_write');
    if (!x) return '';
    const p = this._shadowPtr;
    const name = new TextEncoder().encode(this._userPresetName || PRESET_NAMES[this._presetIndex] || 'Patch');
    const locks = this._lockIds();
    const namePtr = x.patch_file_buf(p, name.length);
    if (!namePtr) return '';
    new Uint8Array(x.memory.buffer, namePtr, name.length).set(name);
    new Float32Array(x.memory.buffer, x.engine_ext_pcm_ptr(p), locks.length).set(locks);
    const len = x.patch_file_write(p, name.length, this._presetIndex >>> 0, locks.length);
    return new TextDecoder().decode(new Uint8Array(x.memory.buffer, x.patch_file_ptr(p), len).slice());
  }

  importJson(str) {
    const text = typeof str === 'string' ? str : JSON.stringify(str);
    const info = this._inspectPatchFile(text);
    if (info.kind === 1) {
      this._loadPatchFile(text);
      this._emit('preset', this._presetIndex);
      return;
    }
    if (!info.kind) {
      throw new Error('Invalid Bass Synth patch JSON');
    }
    if (info.locks) {
      const ex = this._histEx();
      if (ex) {
        ex.hist_locks_clear(this._hist);
        info.locks.forEach((id) => ex.hist_lock_add(this._hist, Number(id)));
      }
    }
    if (info.presetIndex >= 0) {
      const count = (this._shadowExports && this._shadowExports.engine_preset_count()) || 1;
      this._presetIndex = info.presetIndex % count;
    }
    this._loadPatchFile(text);
    this._userPresetName = null;
    this._emit('preset', this._presetIndex);
    this._emit('status', this.getStatus());
  }

  isLocked(id) {
    const ex = this._histEx();
    return !!ex && ex.hist_lock_get(this._hist, Number(id) | 0) === 1;
  }

  toggleLock(id) {
    const ex = this._histEx();
    const on = !!ex && ex.hist_lock_toggle(this._hist, Number(id) | 0) === 1;
    this._emit('refresh');
    return on;
  }

  // Locked param ids, oldest lock first.
  _lockIds() {
    const ex = this._histEx();
    const out = [];
    if (ex) for (let i = 0; i < ex.hist_lock_count(this._hist); i++) out.push(ex.hist_lock_at(this._hist, i));
    return out;
  }

  // Around a preset, patch or EQ action: the engine holds the locked values, then puts them back.
  _holdLocks() {
    const ex = this._histEx();
    if (ex) ex.hist_locks_hold(this._hist, this._shadowPtr);
  }

  // Returns the locked values now in the engine as [id, value, ...] for the worklet.
  _reapplyLocks() {
    const ex = this._histEx();
    const pairs = [];
    if (!ex) return pairs;
    const n = ex.hist_locks_reapply(this._hist, this._shadowPtr);
    for (let i = 0; i < n; i++) {
      const id = ex.hist_lock_at(this._hist, i);
      this._params[id] = ex.engine_get_param(this._shadowPtr, id);
      pairs.push(id, this._params[id]);
    }
    return pairs;
  }

  // BEGIN seq
  // Clip / arp banks, MIDI files, scales, tap tempo and warp mapping, computed by the main-thread engine's SeqHost
  // (see crates/wasm/src/clips.rs). seqCall passes the host pointer first; `nums` / `bytes` are its buffers.
  _seqEx() {
    const ex = this._shadowExports;
    if (!ex || typeof ex.seq_host_create !== 'function') return null;
    if (!this._seqHost) this._seqHost = ex.seq_host_create();
    return ex;
  }

  seqCall(fn, ...args) {
    const ex = this._seqEx();
    return ex && typeof ex[fn] === 'function' ? ex[fn](this._seqHost, ...args) : 0;
  }

  seqBytesIn(bytes) {
    const ex = this._seqEx();
    if (!ex) return 0;
    const p = ex.seq_bytes_reserve(this._seqHost, bytes.length);
    new Uint8Array(ex.memory.buffer, p, bytes.length).set(bytes);
    return bytes.length;
  }

  seqBytesOut(n) {
    const ex = this._seqEx();
    return ex ? new Uint8Array(ex.memory.buffer, ex.seq_bytes_ptr(this._seqHost), n).slice() : new Uint8Array(0);
  }

  seqText(n) {
    return new TextDecoder().decode(this.seqBytesOut(n));
  }

  seqTextIn(str) {
    return this.seqBytesIn(new TextEncoder().encode(String(str || '')));
  }

  seqNumsIn(values) {
    const ex = this._seqEx();
    if (!ex) return 0;
    const p = ex.seq_nums_reserve(this._seqHost, values.length);
    new Float64Array(ex.memory.buffer, p, values.length).set(values);
    return values.length;
  }

  seqNumsOut(n) {
    const ex = this._seqEx();
    return ex ? new Float64Array(ex.memory.buffer, ex.seq_nums_ptr(this._seqHost), n).slice() : new Float64Array(0);
  }

  seqBlobSave() {
    return this.seqBytesOut(this.seqCall('seq_blob_save'));
  }

  seqBlobLoad(bytes) {
    return !!(bytes && bytes.length && this.seqBytesIn(bytes) && this.seqCall('seq_blob_load', bytes.length));
  }

  // Standard MIDI file -> { notes: [{ start, len, pitch, vel }], length, bpm } in ticks at 960 PPQN.
  midiParseDaw(arrayBuffer) {
    const n = this.seqBytesIn(new Uint8Array(arrayBuffer)) ? this.seqCall('midi_parse_daw', arrayBuffer.byteLength) : -1;
    if (n < 0) throw new Error(n === -2 ? 'Time-code MIDI files are not supported' : 'Not a MIDI file');
    const v = this.seqNumsOut(n * 4);
    const notes = [];
    for (let i = 0; i < n; i++) notes.push({ start: v[i * 4], len: v[i * 4 + 1], pitch: v[i * 4 + 2], vel: v[i * 4 + 3] });
    return { notes, length: this.seqCall('seq_result', 0), bpm: this.seqCall('seq_result', 1) || null };
  }

  // The synth clip as { notes, length } in 960 PPQN ticks (unpacked by the engine).
  clipSlotTicks() {
    const vals = [this.getParam(1930)];
    for (let i = 0; i < 60; i++) vals.push(this.getParam(1940 + i));
    const n = this.seqNumsIn(vals) ? this.seqCall('clip_slot_ticks', vals.length) : 0;
    const v = this.seqNumsOut(n * 4);
    const notes = [];
    for (let i = 0; i < n; i++) notes.push({ start: v[i * 4], len: v[i * 4 + 1], pitch: v[i * 4 + 2], vel: v[i * 4 + 3] });
    return { notes, length: n ? this.seqCall('seq_result', 0) : Math.round(this.getParam(1930)) * 240 };
  }

  // Hands the engine's arp / clip slot parameters to the banks; true when the active slots changed.
  seqPull() {
    if (!this._seqPullIds) this._seqPullIds = Array.from(this.seqNumsOut(this.seqCall('seq_pull_ids')));
    const vals = this._seqPullIds.map((id) => this.getParam(id));
    return !!(vals.length && this.seqNumsIn(vals) && this.seqCall('seq_pull', vals.length));
  }

  // Runs a bank call that writes engine parameters (seq_apply_slot, seq_apply_notes) on the main-thread engine
  // and mirrors what it changed to the cache, the worklet and listeners.
  seqApply(fn, ...args) {
    const sx = this._seqEx();
    if (!sx || typeof sx[fn] !== 'function') return 0;
    return this._shadowEdit((ex, p) => ex[fn](this._seqHost, p, ...args), false) || 0;
  }

  // [{ name, mask }] of the engine's scales; mask bit k = pitch class k above the key.
  scaleList() {
    const ex = this._seqEx();
    if (!ex) return [];
    const out = [];
    for (let i = 0; i < ex.scale_count(); i++) out.push({ name: this.seqText(this.seqCall('scale_name', i)), mask: ex.scale_mask(i) });
    return out;
  }

  // One TAP TEMPO press; returns the tapped tempo or 0.
  tapTempo() {
    return this.seqCall('kb_tap', performance.now());
  }

  // A note released by the engine after `seconds` (track 0 = the synth).
  audition(track, note, vel = 0.8, seconds = 0.15) {
    if (this.ensureRunning) Promise.resolve(this.ensureRunning()).catch(() => {});
    return this.sessionCall('session_audition', [track | 0, note | 0, vel, seconds]);
  }

  // Warp markers [{ frame, beat }] for beatToSrc / srcToBeat.
  warpMarkers(markers) {
    const flat = [];
    markers.forEach((m) => flat.push(m.frame, m.beat));
    this.seqNumsIn(flat);
    return this.seqCall('warp_markers_set', markers.length);
  }

  beatToSrc(beat) {
    return this.seqCall('warp_beat_to_src', beat);
  }

  srcToBeat(frame) {
    return this.seqCall('warp_src_to_beat', frame);
  }
  // END seq

  // BEGIN session
  // Pass-through to the engine's session_* exports. Resolves to { value, pcm, text, doc }; `opts.pcm` is copied into the
  // ext PCM buffer before the call, `opts.readPcm` floats per returned item are read back after it. `opts.text` /
  // `opts.doc` (Uint8Array) fill the text / session document buffer first; `opts.readText` / `opts.readDoc` return
  // `value` bytes of them after the call.
  sessionCall(fn, args = [], opts = {}) {
    if (typeof fn !== 'string' || fn.indexOf('session_') !== 0) return Promise.resolve({ value: -1, pcm: null });
    const pcm = opts.pcm instanceof Float32Array ? opts.pcm : null;
    const readPcm = opts.readPcm | 0;
    const io = {
      text: opts.text instanceof Uint8Array ? opts.text : null,
      doc: opts.doc instanceof Uint8Array ? opts.doc : null,
      readText: !!opts.readText,
      readDoc: !!opts.readDoc,
    };
    if (this._mode === 'worklet' && this._workletNode) {
      if (!this._sessionPending) {
        this._sessionPending = new Map();
        this._sessionRid = 0;
      }
      const rid = ++this._sessionRid;
      return new Promise((resolve) => {
        this._sessionPending.set(rid, resolve);
        this._workletNode.port.postMessage({ type: 'session', fn, args, pcm, readPcm, rid, ...io });
      });
    }
    if (this._mode !== 'script') {
      (this._sessionLog || (this._sessionLog = [])).push({ fn, args, pcm: pcm ? pcm.slice() : null, text: io.text, doc: io.doc });
    }
    return Promise.resolve(this._sessionDirect(fn, args, pcm, readPcm, io));
  }

  _sessionDirect(fn, args, pcm, readPcm, io = {}) {
    const ex = this._shadowExports;
    if (!ex || !this._shadowPtr || typeof ex[fn] !== 'function') return { value: -1, pcm: null };
    if (pcm) {
      const p = ex.engine_ext_pcm_ptr(this._shadowPtr) >>> 2;
      this._bindShadowHeap().set(pcm.subarray(0, Math.min(pcm.length, ex.engine_user_pcm_max())), p);
    }
    const mem = () => this._bindShadowHeap().buffer;
    if (io.text) new Uint8Array(mem(), ex.engine_text_ptr(this._shadowPtr), Math.min(io.text.length, ex.engine_text_max())).set(io.text.subarray(0, ex.engine_text_max()));
    if (io.doc && ex.session_doc_reserve) {
      const d = ex.session_doc_reserve(this._shadowPtr, io.doc.length);
      new Uint8Array(mem(), d, io.doc.length).set(io.doc);
    }
    const value = ex[fn](this._shadowPtr, ...args);
    let out = null;
    if (readPcm > 0 && value > 0) {
      const p = ex.engine_ext_pcm_ptr(this._shadowPtr) >>> 2;
      out = this._bindShadowHeap().slice(p, p + value * readPcm);
    }
    const text = io.readText && value > 0 ? new Uint8Array(mem(), ex.engine_text_ptr(this._shadowPtr), value).slice() : null;
    const doc = io.readDoc && value > 0 && ex.session_doc_ptr ? new Uint8Array(mem(), ex.session_doc_ptr(this._shadowPtr), value).slice() : null;
    return { value, pcm: out, text, doc };
  }

  _sessionResolve(msg) {
    const resolve = this._sessionPending && this._sessionPending.get(msg.rid);
    if (!resolve) return;
    this._sessionPending.delete(msg.rid);
    resolve({ value: msg.value, pcm: msg.pcm || null, text: msg.text || null, doc: msg.doc || null });
  }

  _sessionReplay() {
    const log = this._sessionLog;
    this._sessionLog = null;
    if (!log || !this._workletNode) return;
    for (const c of log) this._workletNode.port.postMessage({ type: 'session', fn: c.fn, args: c.args, pcm: c.pcm, text: c.text || null, doc: c.doc || null, readPcm: 0, rid: 0 });
  }

  // Latest session state (see session_state_ptr in the wasm bridge), or null.
  getSessionState() {
    if (this._mode === 'worklet') return this._sessionStateBuf || null;
    const ex = this._shadowExports;
    if (!ex || !this._shadowPtr || typeof ex.session_state_ptr !== 'function') return null;
    const p = ex.session_state_ptr(this._shadowPtr) >>> 2;
    return this._bindShadowHeap().slice(p, p + ex.session_state_len());
  }

  // Instrument state of the selected track: { track, state } (see session_inst_state), or null.
  getInstState() {
    if (this._mode === 'worklet') return this._instStateBuf || null;
    const ex = this._shadowExports;
    if (!ex || !this._shadowPtr || typeof ex.session_inst_state_ptr !== 'function') return null;
    const track = ex.session_selected_track(this._shadowPtr);
    if (track < 0) return null;
    const p = ex.session_inst_state_ptr(this._shadowPtr, track) >>> 2;
    return { track, state: this._bindShadowHeap().slice(p, p + ex.session_inst_state_len()) };
  }
  // END session
}
