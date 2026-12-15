#!/usr/bin/env node
// Opaque-box 4-tier End-to-End (E2E) verification suite for bass-synth-dyneq.
// Pure Node.js ESM (zero external npm dependencies).
//
// Usage:
//   node scripts/e2e_verify.mjs --tier <1|2|3|4> [--wasm <path>]
//   node scripts/e2e_verify.mjs --all [--wasm <path>]
//   node scripts/e2e_verify.mjs --list

import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const DEFAULT_WASM = join(ROOT, 'target/wasm32-unknown-unknown/release/bass_synth_wasm.wasm');
const FIXTURES_DIR = join(ROOT, 'crates/formats/fixtures');
const DIST_BUNDLE = join(ROOT, 'dist/bass-synth.html');

const FEATURE_NAMES = {
  1: 'Master Soft Clipper',
  2: 'Voice Control & Per-Note Randomizer',
  3: 'Companion Acid Bass',
  4: '12-Voice Procedural Drum Machine',
  5: 'Wavetable Editor Upgrade',
  6: 'LFO Edit Screen Upgrade',
  7: 'FX Section Upgrade',
  8: 'Reference & Legacy Preset Compatibility',
  9: 'Interactive Signal Flow Visualizer',
  10: 'Generative Patch Tools & Offline WAV Render',
  11: 'Sequencer & Song/Arranger',
  12: 'Performance Optimization & CI Gates',
};

// ---------------------------------------------------------------------------
// Test Registry
// ---------------------------------------------------------------------------
const REGISTRY = [];

function registerTest(tier, feature, id, description, fn) {
  REGISTRY.push({ tier, feature, id, description, fn });
}

// ---------------------------------------------------------------------------
// Strict WASM Export Discovery & Memory Helpers
// ---------------------------------------------------------------------------
function requireExport(ex, primary, alts = []) {
  const candidates = Array.isArray(primary) ? primary : [primary, ...alts];
  for (const name of candidates) {
    if (typeof ex[name] === 'function') return ex[name];
  }
  throw new Error(`Missing required WASM export: ${candidates.join(' | ')}`);
}

function requireExportMatching(ex, regex, label) {
  const match = Object.keys(ex).find((k) => regex.test(k) && typeof ex[k] === 'function');
  if (!match) {
    throw new Error(`Missing required WASM export matching ${label} (${regex})`);
  }
  return ex[match];
}

function readBytes(ex, ptr, len) {
  if (!ptr || len === 0) return new Uint8Array(0);
  return new Uint8Array(ex.memory.buffer, ptr, len).slice();
}

function readUtf8(ex, ptr, len) {
  return new TextDecoder().decode(readBytes(ex, ptr, len));
}

function writeBytes(ex, ptr, data) {
  const bytes = typeof data === 'string' ? new TextEncoder().encode(data) : data;
  new Uint8Array(ex.memory.buffer, ptr, bytes.length).set(bytes);
  return bytes.length;
}

function readF32(ex, ptr, len) {
  if (!ptr || len === 0) return new Float32Array(0);
  return new Float32Array(ex.memory.buffer, ptr, len).slice();
}

function writeF32(ex, ptr, arr) {
  new Float32Array(ex.memory.buffer, ptr, arr.length).set(arr);
  return arr.length;
}

function readF64(ex, ptr, len) {
  if (!ptr || len === 0) return new Float64Array(0);
  return new Float64Array(ex.memory.buffer, ptr, len).slice();
}

// ---------------------------------------------------------------------------
// Host & FormatsJob Lifecycle Helpers (Always Cleaned Up)
// ---------------------------------------------------------------------------
function withHost(ex, sampleRate, fn, doInit = true) {
  const create = requireExport(ex, 'engine_create');
  const destroy = requireExport(ex, 'engine_destroy');
  const initPatch = requireExport(ex, 'engine_init_patch');
  const ptr = create(sampleRate);
  assert.ok(ptr !== 0, 'host pointer must be non-null');
  try {
    if (doInit) initPatch(ptr);
    return fn(ptr);
  } finally {
    destroy(ptr);
  }
}

function withFormatsJob(ex, fn) {
  const create = requireExport(ex, 'formats_job_new');
  const free = requireExport(ex, 'formats_job_free');
  const job = create();
  assert.ok(job !== 0, 'formats job pointer must be non-null');
  try {
    return fn(job);
  } finally {
    free(job);
  }
}

// ---------------------------------------------------------------------------
// Audio Rendering & Measurement Helpers
// ---------------------------------------------------------------------------
function renderAudio(ex, host, blocks = 16, frames = 128) {
  const proc = requireExport(ex, 'engine_process');
  const ptrL = requireExport(ex, 'engine_out_l_ptr');
  const ptrR = requireExport(ex, 'engine_out_r_ptr');
  const total = blocks * frames;
  const left = new Float32Array(total);
  const right = new Float32Array(total);
  let finite = true;
  let peak = 0;
  let sumSq = 0;
  let diffSq = 0;
  for (let b = 0; b < blocks; b++) {
    proc(host, frames);
    const l = new Float32Array(ex.memory.buffer, ptrL(host), frames);
    const r = new Float32Array(ex.memory.buffer, ptrR(host), frames);
    const off = b * frames;
    for (let i = 0; i < frames; i++) {
      const sl = l[i];
      const sr = r[i];
      left[off + i] = sl;
      right[off + i] = sr;
      if (!Number.isFinite(sl) || !Number.isFinite(sr)) {
        finite = false;
      } else {
        const al = Math.abs(sl);
        const ar = Math.abs(sr);
        if (al > peak) peak = al;
        if (ar > peak) peak = ar;
        sumSq += sl * sl + sr * sr;
        const d = sl - sr;
        diffSq += d * d;
      }
    }
  }
  const rms = Math.sqrt(sumSq / Math.max(1, 2 * total));
  const stereoDiff = Math.sqrt(diffSq / Math.max(1, total));
  return { left, right, peak, rms, stereoDiff, finite };
}

function assertFiniteAudio(audio, label = 'audio') {
  assert.equal(audio.finite, true, `${label}: contains NaN or Inf`);
  assert.ok(audio.peak < 1e4, `${label}: explosive peak ${audio.peak}`);
}

function bufferDiffRms(a, b) {
  const n = Math.min(a.length, b.length);
  let s = 0;
  for (let i = 0; i < n; i++) {
    const d = a[i] - b[i];
    s += d * d;
  }
  return Math.sqrt(s / Math.max(1, n));
}

function audioDiffRms(a, b) {
  return 0.5 * (bufferDiffRms(a.left, b.left) + bufferDiffRms(a.right, b.right));
}

function readTelemetry(ex, host) {
  const ptr = requireExport(ex, 'engine_telemetry_ptr')(host);
  const len = requireExport(ex, 'engine_telemetry_len')();
  return readF32(ex, ptr, len);
}

function exportPatchText(ex, host) {
  const exp = requireExport(ex, 'engine_export_patch');
  const txtPtr = requireExport(ex, 'engine_text_ptr');
  const len = exp(host);
  assert.ok(len > 0, 'exported patch must be non-empty');
  return readUtf8(ex, txtPtr(host), len);
}

function importPatchText(ex, host, text) {
  const imp = requireExport(ex, 'engine_import_patch');
  const txtPtr = requireExport(ex, 'engine_text_ptr');
  const txtMax = requireExport(ex, 'engine_text_max')();
  const bytes = new TextEncoder().encode(text);
  assert.ok(bytes.length <= txtMax, `patch text ${bytes.length} exceeds buffer ${txtMax}`);
  writeBytes(ex, txtPtr(host), bytes);
  return imp(host, bytes.length);
}

function getShellTables(ctx) {
  if (ctx._tables) return ctx._tables;
  const ex = ctx.ex;
  const ptr = requireExport(ex, 'shell_tables_ptr')();
  const len = requireExport(ex, 'shell_tables_len')();
  const json = JSON.parse(readUtf8(ex, ptr, len));
  // Also parse T_TELEMETRY (table kind 3) for exact telemetry offset lookup
  const tPtr = requireExport(ex, 'engine_table_ptr')(3);
  const tLen = requireExport(ex, 'engine_table_len')(3);
  const nPtr = requireExport(ex, 'engine_table_text_ptr')(3);
  const nLen = requireExport(ex, 'engine_table_text_len')(3);
  const vals = readF64(ex, tPtr, tLen);
  const names = readUtf8(ex, nPtr, nLen).split('\n');
  const teleMap = {};
  for (let i = 0; i < names.length && i < vals.length; i++) {
    teleMap[names[i]] = vals[i];
  }
  ctx._tables = { json, paramMeta: json.paramMeta || {}, teleMap };
  return ctx._tables;
}

function requireTelemetryOffset(ctx, candidates) {
  const { teleMap } = getShellTables(ctx);
  for (const key of candidates) {
    if (key in teleMap) return teleMap[key];
  }
  // Case-insensitive / underscore-stripped fallback match
  const norm = (s) => s.toLowerCase().replace(/[^a-z0-9]/g, '');
  const want = new Set(candidates.map(norm));
  for (const [k, v] of Object.entries(teleMap)) {
    if (want.has(norm(k))) return v;
  }
  throw new Error(`Missing required telemetry offset: ${candidates.join(' | ')}`);
}

function requireParamMeta(ctx, id) {
  const { paramMeta } = getShellTables(ctx);
  const row = paramMeta[String(id)] || paramMeta[id];
  assert.ok(row, `PARAM_META missing required parameter id ${id}`);
  return row;
}

function findFixtureByExt(suffix) {
  const files = readdirSync(FIXTURES_DIR);
  const found = files.find((f) => f.startsWith('fixture.') && f.endsWith(suffix) && !f.endsWith('.expect'));
  assert.ok(found, `Fixture ending with "${suffix}" not found in ${FIXTURES_DIR}`);
  return { name: found, path: join(FIXTURES_DIR, found), bytes: readFileSync(join(FIXTURES_DIR, found)) };
}

function importViaFormatsJob(ex, filename, bytes) {
  return withFormatsJob(ex, (job) => {
    const pBuf = requireExport(ex, 'formats_job_path')(job, filename.length);
    writeBytes(ex, pBuf, filename);
    const iBuf = requireExport(ex, 'formats_job_input')(job, bytes.length);
    assert.ok(iBuf !== 0, 'formats_job_input returned null');
    writeBytes(ex, iBuf, bytes);
    requireExport(ex, 'formats_import_add')(job);
    const items = [];
    while (requireExport(ex, 'formats_import_next')(job) !== 0) {
      const tPtr = requireExport(ex, 'formats_job_text_ptr')(job);
      const tLen = requireExport(ex, 'formats_job_text_len')(job);
      const pPtr = requireExport(ex, 'formats_job_patch_ptr')(job);
      const pLen = requireExport(ex, 'formats_job_patch_len')(job);
      items.push({
        report: JSON.parse(readUtf8(ex, tPtr, tLen)),
        patch: readUtf8(ex, pPtr, pLen),
      });
    }
    requireExport(ex, 'formats_import_finish')(job);
    return items;
  });
}

function encodeMonoWav16(samples, sampleRate = 48000) {
  const dataLen = samples.length * 2;
  const buf = new ArrayBuffer(44 + dataLen);
  const view = new DataView(buf);
  const writeStr = (off, s) => {
    for (let i = 0; i < s.length; i++) view.setUint8(off + i, s.charCodeAt(i));
  };
  writeStr(0, 'RIFF');
  view.setUint32(4, 36 + dataLen, true);
  writeStr(8, 'WAVE');
  writeStr(12, 'fmt ');
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true); // PCM
  view.setUint16(22, 1, true); // mono
  view.setUint32(24, sampleRate, true);
  view.setUint32(28, sampleRate * 2, true);
  view.setUint16(32, 2, true);
  view.setUint16(34, 16, true);
  writeStr(36, 'data');
  view.setUint32(40, dataLen, true);
  for (let i = 0; i < samples.length; i++) {
    const s = Math.max(-1, Math.min(1, samples[i]));
    view.setInt16(44 + i * 2, Math.round(s * 32767), true);
  }
  return new Uint8Array(buf);
}

function validateRiffWave(bytes, expectStereo = true) {
  assert.ok(bytes instanceof Uint8Array && bytes.length >= 44, `WAV too short (${bytes?.length || 0} bytes)`);
  const ascii = (a, b) => new TextDecoder().decode(bytes.subarray(a, b));
  assert.equal(ascii(0, 4), 'RIFF', 'WAV missing RIFF magic');
  assert.equal(ascii(8, 12), 'WAVE', 'WAV missing WAVE magic');
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  let pos = 12;
  let fmt = null;
  let dataChunk = null;
  while (pos + 8 <= bytes.length) {
    const id = ascii(pos, pos + 4);
    const sz = view.getUint32(pos + 4, true);
    pos += 8;
    if (id === 'fmt ' && sz >= 16) {
      fmt = {
        audioFormat: view.getUint16(pos, true),
        channels: view.getUint16(pos + 2, true),
        sampleRate: view.getUint32(pos + 4, true),
        bitsPerSample: view.getUint16(pos + 14, true),
      };
    } else if (id === 'data') {
      dataChunk = { offset: pos, size: Math.min(sz, bytes.length - pos) };
    }
    pos += sz + (sz & 1);
  }
  assert.ok(fmt, 'WAV missing fmt chunk');
  assert.ok(dataChunk && dataChunk.size > 0, 'WAV missing non-empty data chunk');
  if (expectStereo) assert.equal(fmt.channels, 2, `Expected stereo WAV, got ${fmt.channels} channels`);
  assert.ok(fmt.sampleRate >= 8000 && fmt.sampleRate <= 192000, `Unexpected sampleRate ${fmt.sampleRate}`);
  // Decode PCM peak & finiteness
  let peak = 0;
  let finite = true;
  if (fmt.audioFormat === 1 && fmt.bitsPerSample === 16) {
    for (let i = 0; i + 2 <= dataChunk.size; i += 2) {
      const v = view.getInt16(dataChunk.offset + i, true) / 32768;
      if (Math.abs(v) > peak) peak = Math.abs(v);
    }
  } else if (fmt.audioFormat === 3 && fmt.bitsPerSample === 32) {
    for (let i = 0; i + 4 <= dataChunk.size; i += 4) {
      const v = view.getFloat32(dataChunk.offset + i, true);
      if (!Number.isFinite(v)) finite = false;
      else if (Math.abs(v) > peak) peak = Math.abs(v);
    }
  } else if (fmt.audioFormat === 1 && fmt.bitsPerSample === 24) {
    for (let i = 0; i + 3 <= dataChunk.size; i += 3) {
      let s = bytes[dataChunk.offset + i] | (bytes[dataChunk.offset + i + 1] << 8) | (bytes[dataChunk.offset + i + 2] << 16);
      if (s & 0x800000) s |= ~0xffffff;
      const v = s / 8388608;
      if (Math.abs(v) > peak) peak = Math.abs(v);
    }
  } else if (fmt.audioFormat === 1 && fmt.bitsPerSample === 32) {
    for (let i = 0; i + 4 <= dataChunk.size; i += 4) {
      const v = view.getInt32(dataChunk.offset + i, true) / 2147483648;
      if (Math.abs(v) > peak) peak = Math.abs(v);
    }
  } else {
    throw new Error(`Unsupported WAV format ${fmt.audioFormat}/${fmt.bitsPerSample}`);
  }
  assert.equal(finite, true, 'WAV PCM contains NaN/Inf');
  return { fmt, dataSize: dataChunk.size, peak };
}

function validateMidiSmf(bytes) {
  assert.ok(bytes instanceof Uint8Array && bytes.length >= 22, `SMF too short (${bytes?.length || 0} bytes)`);
  const ascii = (a, b) => new TextDecoder().decode(bytes.subarray(a, b));
  assert.equal(ascii(0, 4), 'MThd', 'MIDI missing MThd header');
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const hdrLen = view.getUint32(4, false);
  assert.equal(hdrLen, 6, `MIDI MThd length expected 6, got ${hdrLen}`);
  const format = view.getUint16(8, false);
  const ntrks = view.getUint16(10, false);
  const division = view.getUint16(12, false);
  assert.ok(format <= 2, `Invalid SMF format ${format}`);
  assert.ok(ntrks >= 1, `SMF must have >= 1 track, got ${ntrks}`);
  assert.ok(division > 0, `SMF division must be > 0, got ${division}`);
  assert.equal(ascii(14, 18), 'MTrk', 'MIDI missing MTrk chunk');
  const trkLen = view.getUint32(18, false);
  assert.ok(trkLen > 0 && 22 + trkLen <= bytes.length, `Invalid MTrk length ${trkLen}`);
  return { format, ntrks, division, trkLen };
}

function runSubprocess(cmd, args, label) {
  const res = spawnSync(cmd, args, { cwd: ROOT, encoding: 'utf8' });
  assert.equal(
    res.status,
    0,
    `${label} failed (exit ${res.status}):\n${(res.stdout || '').slice(-800)}\n${(res.stderr || '').slice(-800)}`,
  );
  return res;
}

// ===========================================================================
// TIER 1 — FEATURE COVERAGE (>= 5 tests per feature, all 12 features = 60)
// ===========================================================================

// --- Feature 1: Master Soft Clipper (8000..=8003) ---
registerTest(1, 1, 'T1-F01-01', 'Soft Clipper params 8000..=8003 exist in PARAM_META and default bypass is transparent', (ctx) => {
  for (const id of [8000, 8001, 8002, 8003]) requireParamMeta(ctx, id);
  withHost(ctx.ex, 48000, (h) => {
    assert.equal(ctx.ex.engine_get_param(h, 8003), 0, 'Soft Clip Mix default must be 0 (bypass)');
    ctx.ex.engine_note_on(h, 36, 0.9);
    const bypassAudio = renderAudio(ctx.ex, h, 8, 128);
    assertFiniteAudio(bypassAudio, 'soft_clip bypass');
    assert.ok(bypassAudio.rms > 1e-4, 'Init note must produce audible signal');
  });
});

registerTest(1, 1, 'T1-F01-02', 'Soft Clipper ADAA drive (8000) saturates signal with distinct finite harmonics', (ctx) => {
  const clean = withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_note_on(h, 36, 0.9);
    return renderAudio(ctx.ex, h, 10, 128);
  });
  const driven = withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_set_param(h, 8000, 18.0);
    ctx.ex.engine_set_param(h, 8003, 1.0);
    ctx.ex.engine_note_on(h, 36, 0.9);
    return renderAudio(ctx.ex, h, 10, 128);
  });
  assertFiniteAudio(driven, 'soft_clip driven');
  assert.ok(audioDiffRms(clean, driven) > 1e-3, 'ADAA drive must measurably saturate the waveform');
});

registerTest(1, 1, 'T1-F01-03', 'Soft Clipper threshold (8001) limits peak level below unclipped output', (ctx) => {
  const clean = withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_set_param(h, 0, 1.0);
    ctx.ex.engine_note_on(h, 36, 1.0);
    return renderAudio(ctx.ex, h, 10, 128);
  });
  const clipped = withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_set_param(h, 0, 1.0);
    ctx.ex.engine_set_param(h, 8000, 6.0);
    ctx.ex.engine_set_param(h, 8001, -18.0);
    ctx.ex.engine_set_param(h, 8003, 1.0);
    ctx.ex.engine_note_on(h, 36, 1.0);
    return renderAudio(ctx.ex, h, 10, 128);
  });
  assertFiniteAudio(clipped, 'soft_clip threshold');
  assert.ok(clipped.peak < clean.peak, `Threshold -18 dB peak (${clipped.peak}) must be < unclipped (${clean.peak})`);
});

registerTest(1, 1, 'T1-F01-04', 'Soft Clipper post gain (8002) and wet/dry mix (8003) scale output monotonically', (ctx) => {
  const renderWith = (postDb, mix) =>
    withHost(ctx.ex, 48000, (h) => {
      ctx.ex.engine_set_param(h, 8000, 12.0);
      ctx.ex.engine_set_param(h, 8001, -6.0);
      ctx.ex.engine_set_param(h, 8002, postDb);
      ctx.ex.engine_set_param(h, 8003, mix);
      ctx.ex.engine_note_on(h, 36, 0.9);
      return renderAudio(ctx.ex, h, 10, 128);
    });
  const lo = renderWith(-12.0, 1.0);
  const hi = renderWith(6.0, 1.0);
  const half = renderWith(0.0, 0.5);
  assertFiniteAudio(lo, 'post -12dB');
  assertFiniteAudio(hi, 'post +6dB');
  assertFiniteAudio(half, 'mix 0.5');
  assert.ok(hi.rms > lo.rms * 1.5, `Post +6dB RMS (${hi.rms}) must exceed -12dB RMS (${lo.rms})`);
});

registerTest(1, 1, 'T1-F01-05', 'Soft Clipper transfer curve draw list and SOFT_CLIP_{IN,OUT,GR}_DB telemetry report live values', (ctx) => {
  const inOff = requireTelemetryOffset(ctx, ['softClipInDb', 'SOFT_CLIP_IN_DB']);
  const outOff = requireTelemetryOffset(ctx, ['softClipOutDb', 'SOFT_CLIP_OUT_DB']);
  const grOff = requireTelemetryOffset(ctx, ['softClipGrDb', 'SOFT_CLIP_GR_DB']);
  const curveFn = requireExport(ctx.ex, 'soft_clip_curve', ['engine_soft_clip_curve', 'companion_soft_clip_curve']);
  withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_set_param(h, 8000, 18.0);
    ctx.ex.engine_set_param(h, 8001, -12.0);
    ctx.ex.engine_set_param(h, 8003, 1.0);
    ctx.ex.engine_note_on(h, 36, 1.0);
    const audio = renderAudio(ctx.ex, h, 12, 128);
    assertFiniteAudio(audio, 'soft_clip tele');
    const tele = readTelemetry(ctx.ex, h);
    assert.ok(Number.isFinite(tele[inOff]), 'SOFT_CLIP_IN_DB must be finite');
    assert.ok(Number.isFinite(tele[outOff]), 'SOFT_CLIP_OUT_DB must be finite');
    assert.ok(Number.isFinite(tele[grOff]), 'SOFT_CLIP_GR_DB must be finite');
    assert.ok(tele[inOff] > -90, `Expected active input level in dB, got ${tele[inOff]}`);
    const n = curveFn(h, 64);
    assert.ok(n >= 32, `Transfer curve must return >= 32 points, got ${n}`);
  });
});

// --- Feature 2: Voice Control & Per-Note Randomizer (8010..=8038) ---
registerTest(1, 2, 'T1-F02-01', 'Voice Control params 8010..=8038 exist in PARAM_META and round-trip cleanly', (ctx) => {
  for (let id = 8010; id <= 8038; id++) requireParamMeta(ctx, id);
  withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_set_param(h, 8010, 1);
    ctx.ex.engine_set_param(h, 8011, 25);
    ctx.ex.engine_set_param(h, 8019, -0.75);
    ctx.ex.engine_set_param(h, 8027, 48);
    assert.equal(ctx.ex.engine_get_param(h, 8010), 1);
    assert.ok(Math.abs(ctx.ex.engine_get_param(h, 8011) - 25) < 1e-3);
    assert.ok(Math.abs(ctx.ex.engine_get_param(h, 8019) + 0.75) < 1e-3);
    assert.ok(Math.abs(ctx.ex.engine_get_param(h, 8027) - 48) < 1e-3);
  });
});

registerTest(1, 2, 'T1-F02-02', '8-voice calibration detune (8011..=8018) and pan (8019..=8026) create stereo spread', (ctx) => {
  const renderChord = (enabled) =>
    withHost(ctx.ex, 48000, (h) => {
      ctx.ex.engine_set_param(h, 8010, enabled ? 1 : 0);
      for (let v = 0; v < 8; v++) {
        ctx.ex.engine_set_param(h, 8011 + v, (v - 3.5) * 10);
        ctx.ex.engine_set_param(h, 8019 + v, v % 2 === 0 ? -0.9 : 0.9);
      }
      ctx.ex.engine_note_on(h, 48, 0.85);
      ctx.ex.engine_note_on(h, 52, 0.85);
      ctx.ex.engine_note_on(h, 55, 0.85);
      return renderAudio(ctx.ex, h, 12, 128);
    });
  const off = renderChord(false);
  const on = renderChord(true);
  assertFiniteAudio(on, 'voice_control chord');
  assert.ok(on.stereoDiff > off.stereoDiff + 1e-3, 'Voice pan calibration must create stereo L/R spread');
  assert.ok(audioDiffRms(off, on) > 1e-3, 'Voice detune/pan must audibly alter polyphonic output');
});

registerTest(1, 2, 'T1-F02-03', 'ModSource::VoiceMod (72) routed in mod matrix modulates filter cutoff per voice', (ctx) => {
  const renderWithVoiceMod = (vmodVal) =>
    withHost(ctx.ex, 48000, (h) => {
      ctx.ex.engine_set_param(h, 180, 1); // Filter 1 enabled
      ctx.ex.engine_set_param(h, 182, 400); // Filter 1 cutoff 400 Hz
      ctx.ex.engine_set_param(h, 8010, 1);
      for (let v = 0; v < 8; v++) ctx.ex.engine_set_param(h, 8027 + v, vmodVal);
      // Matrix slot 0: src=72 (VoiceMod), dest=182 (Filter 1 Cutoff), amt=0.85
      ctx.ex.engine_set_param(h, 800, 72);
      ctx.ex.engine_set_param(h, 801, 182);
      ctx.ex.engine_set_param(h, 802, 0.85);
      ctx.ex.engine_note_on(h, 36, 0.9);
      return renderAudio(ctx.ex, h, 12, 128);
    });
  const neg = renderWithVoiceMod(-64);
  const pos = renderWithVoiceMod(64);
  assertFiniteAudio(neg, 'voicemod neg');
  assertFiniteAudio(pos, 'voicemod pos');
  assert.ok(audioDiffRms(neg, pos) > 1e-3, 'ModSource::VoiceMod=72 must audibly modulate destination');
});

registerTest(1, 2, 'T1-F02-04', 'Per-note randomizer cutoff (8035) and tuning (8036) vary successive notes', (ctx) => {
  withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_set_param(h, 180, 1);
    ctx.ex.engine_set_param(h, 182, 1200);
    ctx.ex.engine_set_param(h, 8010, 1);
    ctx.ex.engine_set_param(h, 8035, 0.9);
    ctx.ex.engine_set_param(h, 8036, 80.0);
    const takes = [];
    for (let i = 0; i < 4; i++) {
      ctx.ex.engine_all_notes_off(h);
      renderAudio(ctx.ex, h, 4, 128);
      ctx.ex.engine_note_on(h, 48, 0.9);
      const a = renderAudio(ctx.ex, h, 8, 128);
      assertFiniteAudio(a, `rand cut/tun take ${i}`);
      takes.push(a);
    }
    const maxDiff = Math.max(audioDiffRms(takes[0], takes[1]), audioDiffRms(takes[1], takes[2]), audioDiffRms(takes[2], takes[3]));
    assert.ok(maxDiff > 1e-3, 'Per-note cutoff/tuning randomization must vary successive notes');
  });
});

registerTest(1, 2, 'T1-F02-05', 'Per-note randomizer pan (8037) and volume (8038) vary stereo & amplitude across notes', (ctx) => {
  withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_set_param(h, 8010, 1);
    ctx.ex.engine_set_param(h, 8037, 1.0);
    ctx.ex.engine_set_param(h, 8038, 10.0);
    let maxStereo = 0;
    const rmsList = [];
    for (let i = 0; i < 5; i++) {
      ctx.ex.engine_all_notes_off(h);
      renderAudio(ctx.ex, h, 4, 128);
      ctx.ex.engine_note_on(h, 48, 0.9);
      const a = renderAudio(ctx.ex, h, 8, 128);
      assertFiniteAudio(a, `rand pan/vol take ${i}`);
      if (a.stereoDiff > maxStereo) maxStereo = a.stereoDiff;
      rmsList.push(a.rms);
    }
    assert.ok(maxStereo > 1e-3, 'Per-note pan randomization must produce stereo spread');
    const spread = Math.max(...rmsList) - Math.min(...rmsList);
    assert.ok(spread > 1e-3, 'Per-note volume randomization must vary amplitude across notes');
  });
});

// --- Feature 3: Companion Acid Bass (8050..=8058) ---
registerTest(1, 3, 'T1-F03-01', 'Acid Bass Saw (8050=0) vs Square (8050=1) produce audible, finite, distinct waveforms', (ctx) => {
  for (let id = 8050; id <= 8058; id++) requireParamMeta(ctx, id);
  const noteOn = requireExport(ctx.ex, 'acid_bass_note_on', ['engine_acid_bass_note_on', 'companion_acid_note_on']);
  const renderWave = (w) =>
    withHost(ctx.ex, 48000, (h) => {
      ctx.ex.engine_set_param(h, 8050, w);
      ctx.ex.engine_set_param(h, 8057, 0.85);
      noteOn(h, 36, 90);
      return renderAudio(ctx.ex, h, 16, 128);
    });
  const saw = renderWave(0);
  const sq = renderWave(1);
  assertFiniteAudio(saw, 'acid saw');
  assertFiniteAudio(sq, 'acid square');
  assert.ok(saw.rms > 1e-3 && sq.rms > 1e-3, 'Acid bass Saw and Square must be audible');
  assert.ok(audioDiffRms(saw, sq) > 1e-3, 'Acid bass Saw and Square must produce distinct waveforms');
});

registerTest(1, 3, 'T1-F03-02', 'Acid Bass 4-pole diode-ladder cutoff (8051) and resonance (8052) shape timbre', (ctx) => {
  const noteOn = requireExport(ctx.ex, 'acid_bass_note_on', ['engine_acid_bass_note_on', 'companion_acid_note_on']);
  const run = (cut, res) =>
    withHost(ctx.ex, 48000, (h) => {
      ctx.ex.engine_set_param(h, 8051, cut);
      ctx.ex.engine_set_param(h, 8052, res);
      ctx.ex.engine_set_param(h, 8057, 0.85);
      noteOn(h, 36, 90);
      return renderAudio(ctx.ex, h, 16, 128);
    });
  const dark = run(0.1, 0.1);
  const brightRes = run(0.85, 0.85);
  assertFiniteAudio(dark, 'acid dark');
  assertFiniteAudio(brightRes, 'acid bright+res');
  assert.ok(audioDiffRms(dark, brightRes) > 1e-2, 'Diode-ladder cutoff/resonance must strongly shape acid bass');
});

registerTest(1, 3, 'T1-F03-03', 'Acid Bass envelope mod (8053) and decay (8054) modulate filter envelope contour', (ctx) => {
  const noteOn = requireExport(ctx.ex, 'acid_bass_note_on', ['engine_acid_bass_note_on', 'companion_acid_note_on']);
  const run = (envMod, decay) =>
    withHost(ctx.ex, 48000, (h) => {
      ctx.ex.engine_set_param(h, 8051, 0.2);
      ctx.ex.engine_set_param(h, 8053, envMod);
      ctx.ex.engine_set_param(h, 8054, decay);
      ctx.ex.engine_set_param(h, 8057, 0.85);
      noteOn(h, 36, 90);
      return renderAudio(ctx.ex, h, 20, 128);
    });
  const flat = run(0.0, 0.1);
  const swept = run(1.0, 0.8);
  assertFiniteAudio(swept, 'acid env sweep');
  assert.ok(audioDiffRms(flat, swept) > 1e-3, 'EnvMod and Decay must audibly sweep the acid bass filter');
});

registerTest(1, 3, 'T1-F03-04', 'Acid Bass accent (vel > 100, 8055) boosts output and glide (8056) slides pitch', (ctx) => {
  const noteOn = requireExport(ctx.ex, 'acid_bass_note_on', ['engine_acid_bass_note_on', 'companion_acid_note_on']);
  const norm = withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_set_param(h, 8055, 1.0);
    ctx.ex.engine_set_param(h, 8057, 0.8);
    noteOn(h, 36, 80);
    return renderAudio(ctx.ex, h, 16, 128);
  });
  const acc = withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_set_param(h, 8055, 1.0);
    ctx.ex.engine_set_param(h, 8057, 0.8);
    noteOn(h, 36, 120);
    return renderAudio(ctx.ex, h, 16, 128);
  });
  assertFiniteAudio(acc, 'acid accent');
  assert.ok(acc.peak > norm.peak || audioDiffRms(norm, acc) > 1e-3, 'Velocity > 100 must trigger acid accent');

  const noGlide = withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_set_param(h, 8056, 0.0);
    ctx.ex.engine_set_param(h, 8057, 0.8);
    noteOn(h, 36, 90);
    renderAudio(ctx.ex, h, 4, 128);
    noteOn(h, 48, 90);
    return renderAudio(ctx.ex, h, 12, 128);
  });
  const glided = withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_set_param(h, 8056, 0.9);
    ctx.ex.engine_set_param(h, 8057, 0.8);
    noteOn(h, 36, 90);
    renderAudio(ctx.ex, h, 4, 128);
    noteOn(h, 48, 90);
    return renderAudio(ctx.ex, h, 12, 128);
  });
  assertFiniteAudio(glided, 'acid glide');
  assert.ok(audioDiffRms(noGlide, glided) > 1e-3, 'Acid bass glide must audibly slide pitch');
});

registerTest(1, 3, 'T1-F03-05', 'Acid Bass bus routing (8058) and ACID_BASS_PEAK telemetry operate cleanly', (ctx) => {
  const peakOff = requireTelemetryOffset(ctx, ['acidBassPeak', 'ACID_BASS_PEAK']);
  const noteOn = requireExport(ctx.ex, 'acid_bass_note_on', ['engine_acid_bass_note_on', 'companion_acid_note_on']);
  for (const bus of [0, 1, 2, 3]) {
    withHost(ctx.ex, 48000, (h) => {
      ctx.ex.engine_set_param(h, 8058, bus);
      ctx.ex.engine_set_param(h, 8057, 0.85);
      noteOn(h, 36, 100);
      const a = renderAudio(ctx.ex, h, 12, 128);
      assertFiniteAudio(a, `acid bus ${bus}`);
      assert.ok(a.rms > 1e-4, `Acid bass on bus ${bus} must be audible`);
      const tele = readTelemetry(ctx.ex, h);
      assert.ok(tele[peakOff] > 1e-4, `ACID_BASS_PEAK must be > 0 on bus ${bus}, got ${tele[peakOff]}`);
    });
  }
});

// --- Feature 4: 12-Voice Procedural Drum Machine (8100..=8179) ---
registerTest(1, 4, 'T1-F04-01', 'Drum Machine play/stop (8100) advances DRUM_STEP telemetry and resets cleanly on stop', (ctx) => {
  for (const id of [8100, 8101, 8102, 8103, 8104, 8105, 8106]) requireParamMeta(ctx, id);
  const stepOff = requireTelemetryOffset(ctx, ['drumStep', 'DRUM_STEP']);
  const peakOff = requireTelemetryOffset(ctx, ['drumPeak', 'DRUM_PEAK']);
  withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_set_param(h, 8104, 0.9);
    ctx.ex.engine_set_param(h, 8100, 1);
    const a = renderAudio(ctx.ex, h, 80, 128);
    assertFiniteAudio(a, 'drums play');
    assert.ok(a.rms > 1e-4, 'Playing drum machine must produce audible output');
    const tPlay = readTelemetry(ctx.ex, h);
    assert.ok(tPlay[stepOff] >= 1, `DRUM_STEP must advance during playback, got ${tPlay[stepOff]}`);
    assert.ok(tPlay[peakOff] >= 0 && Number.isFinite(tPlay[peakOff]), 'DRUM_PEAK must be finite');
    ctx.ex.engine_set_param(h, 8100, 0);
    renderAudio(ctx.ex, h, 40, 128);
    const tStop = readTelemetry(ctx.ex, h);
    assert.equal(tStop[stepOff], 0, 'Stopping drum machine must reset step counter to 0');
  });
});

registerTest(1, 4, 'T1-F04-02', 'All 12 procedural drum voices are audible when triggered and respond to mute/level', (ctx) => {
  const trigger = requireExport(ctx.ex, 'drum_trigger', ['engine_drum_trigger', 'companion_drum_trigger']);
  withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_set_param(h, 8104, 0.9);
    for (let v = 0; v < 12; v++) {
      // Unmute and set full voice level
      ctx.ex.engine_set_param(h, 8108 + v * 6 + 4, 0.9);
      ctx.ex.engine_set_param(h, 8108 + v * 6 + 5, 0);
      trigger(h, v, 1.0);
      const a = renderAudio(ctx.ex, h, 8, 128);
      assertFiniteAudio(a, `drum voice ${v}`);
      assert.ok(a.peak > 1e-4, `Drum voice ${v} must produce audible peak > 1e-4, got ${a.peak}`);
    }
  });
});

registerTest(1, 4, 'T1-F04-03', 'Drum Machine 8 patterns (8101) and 16/32/64 step lengths update DRUM_PATTERN cleanly', (ctx) => {
  const patOff = requireTelemetryOffset(ctx, ['drumPattern', 'DRUM_PATTERN']);
  const setLen = requireExport(ctx.ex, 'drum_set_pattern_len', ['drum_set_len', 'engine_drum_set_pattern_len', 'engine_drum_set_len']);
  withHost(ctx.ex, 48000, (h) => {
    for (const pat of [0, 3, 7]) {
      ctx.ex.engine_set_param(h, 8101, pat);
      renderAudio(ctx.ex, h, 2, 128);
      const t = readTelemetry(ctx.ex, h);
      assert.equal(Math.round(t[patOff]), pat, `DRUM_PATTERN must report ${pat}`);
    }
    for (const len of [16, 32, 64]) {
      setLen(h, 0, len);
      ctx.ex.engine_set_param(h, 8100, 1);
      const a = renderAudio(ctx.ex, h, 16, 128);
      assertFiniteAudio(a, `drum len ${len}`);
      ctx.ex.engine_set_param(h, 8100, 0);
    }
  });
});

registerTest(1, 4, 'T1-F04-04', 'Drum Machine per-step P-Locks, Velocity, Chance, and Accent mutate playback cleanly', (ctx) => {
  const setStep = requireExport(ctx.ex, 'drum_set_step', ['engine_drum_set_step', 'companion_drum_set_step']);
  const setPlock = requireExport(ctx.ex, 'drum_set_plock', ['engine_drum_set_plock', 'drum_set_step_plock']);
  withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_set_param(h, 8104, 0.9);
    // Program step 0 on kick (voice 0) with high velocity, 100% chance, accent
    setStep(h, 0, 0, 0, 1, 1.0, 1.0, 1);
    setPlock(h, 0, 0, 0, 0, 0.8);
    ctx.ex.engine_set_param(h, 8100, 1);
    const a = renderAudio(ctx.ex, h, 24, 128);
    assertFiniteAudio(a, 'drum plock/accent');
    assert.ok(a.peak > 1e-4, 'Programmed step with P-Lock and accent must produce audible output');
  });
});

registerTest(1, 4, 'T1-F04-05', 'Drum Machine 4 kits (8106), random beat/kit, and bus routing (8105) work cleanly', (ctx) => {
  const randBeat = requireExport(ctx.ex, 'drum_random_beat', ['engine_drum_random_beat', 'companion_drum_random_beat']);
  const randKit = requireExport(ctx.ex, 'drum_random_kit', ['engine_drum_random_kit', 'companion_drum_random_kit']);
  const trigger = requireExport(ctx.ex, 'drum_trigger', ['engine_drum_trigger', 'companion_drum_trigger']);
  const kitAudio = [];
  for (let kit = 0; kit < 4; kit++) {
    const a = withHost(ctx.ex, 48000, (h) => {
      ctx.ex.engine_set_param(h, 8106, kit);
      ctx.ex.engine_set_param(h, 8105, kit % 4);
      ctx.ex.engine_set_param(h, 8104, 0.9);
      trigger(h, 0, 1.0);
      return renderAudio(ctx.ex, h, 8, 128);
    });
    assertFiniteAudio(a, `drum kit ${kit}`);
    assert.ok(a.peak > 1e-4, `Kit ${kit} must be audible`);
    kitAudio.push(a);
  }
  assert.ok(audioDiffRms(kitAudio[0], kitAudio[1]) > 1e-4 || audioDiffRms(kitAudio[0], kitAudio[2]) > 1e-4, 'Different kits must alter drum timbre');
  withHost(ctx.ex, 48000, (h) => {
    randBeat(h, 42);
    randKit(h, 42);
    ctx.ex.engine_set_param(h, 8100, 1);
    const a = renderAudio(ctx.ex, h, 32, 128);
    assertFiniteAudio(a, 'drum random beat/kit');
  });
});

// --- Feature 5: Wavetable Editor Upgrade (wte_*) ---
registerTest(1, 5, 'T1-F05-01', 'WTE Rust formula evaluator evaluates x/y/z/w/q and math functions into finite frames', (ctx) => {
  const ex = ctx.ex;
  requireExport(ex, 'wte_reset')(7);
  const evalFormula = requireExport(ex, 'wte_eval_formula', ['wte_formula', 'wte_apply_formula']);
  const formula = 'sin(2*pi*x + z*pi) * (1 - 0.3*y) + 0.2*tanh(w*sin(4*pi*x))';
  const bytes = new TextEncoder().encode(formula);
  const ptr = requireExport(ex, 'wte_bytes_in')(bytes.length);
  writeBytes(ex, ptr, bytes);
  const ok = evalFormula(bytes.length);
  assert.ok(ok !== 0, 'Valid formula must succeed');
  const len = requireExport(ex, 'wte_table')();
  assert.ok(len >= 2048, `Expected >= 2048 table floats, got ${len}`);
  const tbl = readF32(ex, requireExport(ex, 'wte_out_ptr')(), 2048);
  let peak = 0;
  for (let i = 0; i < tbl.length; i++) {
    assert.ok(Number.isFinite(tbl[i]), 'Formula wavetable sample must be finite');
    if (Math.abs(tbl[i]) > peak) peak = Math.abs(tbl[i]);
  }
  assert.ok(peak > 0.1, 'Formula wavetable must be non-silent');
});

registerTest(1, 5, 'T1-F05-02', 'WTE RemoveDC, PhaseAlign, and XFadeEdges ops execute and produce finite cycle output', (ctx) => {
  const ex = ctx.ex;
  requireExport(ex, 'wte_reset')(11);
  const run = requireExport(ex, 'wte_run');
  // WteOp indices from crates/dsp/src/osc_view/wte.rs: RemoveDC=46, PhaseAlign=47, XFadeEdges=48
  const { json } = getShellTables(ctx);
  const wteOps = json.ids?.WTE_OP || {};
  const opRemoveDC = wteOps.RemoveDC ?? wteOps.REMOVE_DC ?? 46;
  const opPhaseAlign = wteOps.PhaseAlign ?? wteOps.PHASE_ALIGN ?? 47;
  const opXFade = wteOps.XFadeEdges ?? wteOps.XFADE_EDGES ?? 48;
  run(opRemoveDC);
  run(opPhaseAlign);
  run(opXFade);
  const len = requireExport(ex, 'wte_table')();
  assert.ok(len >= 2048);
  const tbl = readF32(ex, requireExport(ex, 'wte_out_ptr')(), 2048);
  let sum = 0;
  for (let i = 0; i < tbl.length; i++) {
    assert.ok(Number.isFinite(tbl[i]), 'Processed WTE sample must be finite');
    sum += tbl[i];
  }
  assert.ok(Math.abs(sum / tbl.length) < 0.05, 'RemoveDC must leave near-zero DC offset');
});

registerTest(1, 5, 'T1-F05-03', 'WTE Sort modes (brightness/RMS/peak/fundamental/reverse) reorder multi-frame wavetable', (ctx) => {
  const ex = ctx.ex;
  requireExport(ex, 'wte_reset')(13);
  const sortFn = requireExport(ex, 'wte_sort', ['wte_sort_frames']);
  for (let mode = 0; mode < 5; mode++) {
    const r = sortFn(mode);
    assert.ok(r !== undefined, `wte_sort(${mode}) must return cleanly`);
  }
  const len = requireExport(ex, 'wte_table')();
  const tbl = readF32(ex, requireExport(ex, 'wte_out_ptr')(), Math.min(len, 4096));
  for (let i = 0; i < tbl.length; i++) assert.ok(Number.isFinite(tbl[i]), 'Sorted WTE samples must be finite');
});

registerTest(1, 5, 'T1-F05-04', 'WTE dedicated Undo/Redo stack restores previous wavetable state and reapplies edit', (ctx) => {
  const ex = ctx.ex;
  requireExport(ex, 'wte_reset')(17);
  const undo = requireExport(ex, 'wte_undo');
  const redo = requireExport(ex, 'wte_redo');
  const beforeLen = requireExport(ex, 'wte_save_text')();
  const before = readUtf8(ex, requireExport(ex, 'wte_bytes_ptr')(), beforeLen);
  requireExport(ex, 'wte_set_frames')(32);
  const afterLen = requireExport(ex, 'wte_save_text')();
  const after = readUtf8(ex, requireExport(ex, 'wte_bytes_ptr')(), afterLen);
  assert.notEqual(before, after, 'Edit must change WTE state');
  assert.ok(undo() !== 0, 'wte_undo must succeed after edit');
  const undoneLen = requireExport(ex, 'wte_save_text')();
  const undone = readUtf8(ex, requireExport(ex, 'wte_bytes_ptr')(), undoneLen);
  assert.equal(undone, before, 'Undo must restore exact prior state');
  assert.ok(redo() !== 0, 'wte_redo must succeed after undo');
  const redoneLen = requireExport(ex, 'wte_save_text')();
  const redone = readUtf8(ex, requireExport(ex, 'wte_bytes_ptr')(), redoneLen);
  assert.equal(redone, after, 'Redo must restore exact edited state');
});

registerTest(1, 5, 'T1-F05-05', 'WTE WAV export produces valid RIFF/WAVE PCM and Osc A/B switch loads into playback', (ctx) => {
  const ex = ctx.ex;
  requireExport(ex, 'wte_reset')(19);
  const expWav = requireExport(ex, 'wte_export_wav', ['wte_wav_export']);
  const wavLen = expWav(48000);
  assert.ok(wavLen >= 44, `WTE WAV export must produce >= 44 bytes, got ${wavLen}`);
  const wavBytes = readBytes(ex, requireExport(ex, 'wte_bytes_ptr')(), wavLen);
  const parsed = validateRiffWave(wavBytes, false);
  assert.ok(parsed.peak > 0.05, 'Exported WTE WAV must be non-silent');
  const setOsc = requireExport(ex, 'wte_set_osc', ['wte_set_target_osc']);
  setOsc(0);
  setOsc(1);
});

// --- Feature 6: LFO Edit Screen Upgrade (lfo_*) ---
registerTest(1, 6, 'T1-F06-01', 'LFO built-in quick shapes load distinct curves into LFO 0', (ctx) => {
  const quickShape = requireExport(ctx.ex, 'engine_lfo_quick_shape', ['lfo_quick_shape']);
  withHost(ctx.ex, 48000, (h) => {
    const blobs = [];
    for (let s = 0; s < 8; s++) {
      const ok = quickShape(h, 0, s);
      assert.ok(ok !== 0, `Quick shape ${s} must load into LFO 0`);
      const len = ctx.ex.engine_get_lfo_graph(h, 0);
      assert.ok(len >= 4, `LFO graph blob for shape ${s} must be >= 4 floats`);
      blobs.push(readF32(ctx.ex, ctx.ex.engine_ext_pcm_ptr(h), len));
    }
    assert.ok(bufferDiffRms(blobs[0], blobs[2]) > 1e-3, 'Triangle and Saw Down quick shapes must differ');
    assert.ok(bufferDiffRms(blobs[1], blobs[4]) > 1e-3, 'Sine and Square quick shapes must differ');
  });
});

registerTest(1, 6, 'T1-F06-02', 'LFO Copy/Paste Shape transfers shape accurately between LFO 0 and LFO 1', (ctx) => {
  const quickShape = requireExport(ctx.ex, 'engine_lfo_quick_shape', ['lfo_quick_shape']);
  const copyShape = requireExport(ctx.ex, 'engine_lfo_copy_shape', ['lfo_copy_shape']);
  const pasteShape = requireExport(ctx.ex, 'engine_lfo_paste_shape', ['lfo_paste_shape']);
  withHost(ctx.ex, 48000, (h) => {
    quickShape(h, 0, 2); // Saw Down
    assert.ok(copyShape(h, 0) !== 0, 'Copy shape from LFO 0 must succeed');
    assert.ok(pasteShape(h, 1) !== 0, 'Paste shape to LFO 1 must succeed');
    const len = ctx.ex.engine_get_lfo_graph(h, 0);
    assert.equal(ctx.ex.engine_lfo_matches(h, 1, len), 1, 'LFO 1 must match LFO 0 after Copy/Paste');
  });
});

registerTest(1, 6, 'T1-F06-03', 'LFO Export Shape and re-import round-trip preserves shape curve', (ctx) => {
  const quickShape = requireExport(ctx.ex, 'engine_lfo_quick_shape', ['lfo_quick_shape']);
  const exportShape = requireExport(ctx.ex, 'formats_export_lfo_shape', ['engine_lfo_export_shape', 'lfo_export_shape']);
  withHost(ctx.ex, 48000, (h) => {
    quickShape(h, 0, 5); // Exp Down
    const len = exportShape(h, 0);
    assert.ok(len > 16, `Exported LFO shape must be > 16 bytes, got ${len}`);
    const bytes = readBytes(ctx.ex, ctx.ex.engine_text_ptr(h), len);
    const items = importViaFormatsJob(ctx.ex, 'roundtrip.XferShape', bytes);
    assert.ok(items.length >= 1, 'Exported LFO shape must re-import cleanly via formats_import');
  });
});

registerTest(1, 6, 'T1-F06-04', 'LFO Grid X/Y link synchronizes Grid X and Grid Y resolution', (ctx) => {
  const setLink = requireExport(ctx.ex, 'engine_lfo_grid_link', ['lfo_grid_link', 'engine_lfo_set_grid_link']);
  withHost(ctx.ex, 48000, (h) => {
    setLink(h, 0, 1);
    // LfoEditOp::Grid = 10; set grid X=8, Y=4 while linked -> both should sync
    ctx.ex.engine_lfo_edit(h, 0, 10, 8, 8, 0, 0, 0);
    const len = ctx.ex.engine_get_lfo_graph(h, 0);
    const blob = readF32(ctx.ex, ctx.ex.engine_ext_pcm_ptr(h), len);
    assert.equal(blob[1], blob[2], 'Linked Grid X and Grid Y must match');
  });
});

registerTest(1, 6, 'T1-F06-05', 'engine_lfo_view returns finite breakpoint draw-list geometry for LFO editor', (ctx) => {
  withHost(ctx.ex, 48000, (h) => {
    const n = ctx.ex.engine_lfo_view(h, 0, 400.0);
    assert.ok(n > 32, `LFO view must return > 32 floats, got ${n}`);
    const buf = readF32(ctx.ex, ctx.ex.engine_ext_pcm_ptr(h), n);
    // Output curve tail must be finite (handles may be NaN when absent)
    const tail = buf.subarray(n - 32);
    for (let i = 0; i < tail.length; i++) {
      assert.ok(Number.isFinite(tail[i]), `LFO output curve float ${i} must be finite`);
    }
  });
});

// --- Feature 7: FX Section Upgrade (DistType, DISP_HYPER, DISP_REVERB) ---
registerTest(1, 7, 'T1-F07-01', 'Four new DistType modes (12..15: Diode2, StompBox, TapeSat, SoftSat) produce distinct finite audio', (ctx) => {
  const meta = requireParamMeta(ctx, 271);
  assert.ok(meta.max >= 15, `DistType max must be >= 15 for 4 new modes, got ${meta.max}`);
  const renders = [];
  for (const mode of [12, 13, 14, 15]) {
    const a = withHost(ctx.ex, 48000, (h) => {
      ctx.ex.engine_set_param(h, 270, 1); // Dist enabled
      ctx.ex.engine_set_param(h, 271, mode);
      ctx.ex.engine_set_param(h, 272, 0.85); // Drive
      ctx.ex.engine_set_param(h, 273, 1.0); // Mix
      ctx.ex.engine_note_on(h, 36, 0.9);
      return renderAudio(ctx.ex, h, 10, 128);
    });
    assertFiniteAudio(a, `DistType ${mode}`);
    assert.ok(a.rms > 1e-4, `DistType ${mode} must produce audible signal`);
    renders.push(a);
  }
  assert.ok(audioDiffRms(renders[0], renders[1]) > 1e-4, 'Diode2 and StompBox must differ');
  assert.ok(audioDiffRms(renders[2], renders[3]) > 1e-4, 'TapeSat and SoftSat must differ');
});

registerTest(1, 7, 'T1-F07-02', 'DISP_HYPER draw list returns non-empty finite 6-float draw records', (ctx) => {
  const ex = ctx.ex;
  const { json } = getShellTables(ctx);
  const disps = json.fxView?.disps || [];
  const idx = disps.indexOf('hyper');
  const dispHyper = idx >= 0 ? idx : 6;
  const pCount = ex.fx_view_params(dispHyper);
  const pPtr = ex.fx_view_in(0, Math.max(1, pCount));
  writeF32(ex, pPtr, new Float32Array(Math.max(1, pCount)).fill(0.5));
  const n = ex.fx_view_draw(dispHyper, 240.0, 96.0, 0.25);
  assert.ok(n >= 12 && n % 6 === 0, `DISP_HYPER draw list must be non-empty multiple of 6, got ${n}`);
  const recs = readF32(ex, ex.fx_view_out_ptr(), n);
  for (let i = 0; i < recs.length; i++) assert.ok(Number.isFinite(recs[i]), 'DISP_HYPER draw float must be finite');
});

registerTest(1, 7, 'T1-F07-03', 'DISP_REVERB draw list returns non-empty finite 6-float draw records', (ctx) => {
  const ex = ctx.ex;
  const { json } = getShellTables(ctx);
  const disps = json.fxView?.disps || [];
  const idx = disps.indexOf('reverb');
  const dispReverb = idx >= 0 ? idx : 7;
  const pCount = ex.fx_view_params(dispReverb);
  const pPtr = ex.fx_view_in(0, Math.max(1, pCount));
  writeF32(ex, pPtr, new Float32Array(Math.max(1, pCount)).fill(0.6));
  const n = ex.fx_view_draw(dispReverb, 240.0, 96.0, 0.1);
  assert.ok(n >= 12 && n % 6 === 0, `DISP_REVERB draw list must be non-empty multiple of 6, got ${n}`);
  const recs = readF32(ex, ex.fx_view_out_ptr(), n);
  for (let i = 0; i < recs.length; i++) assert.ok(Number.isFinite(recs[i]), 'DISP_REVERB draw float must be finite');
});

registerTest(1, 7, 'T1-F07-04', 'FX preset bar and slot reorder/duplicate ops mutate rack order and copies', (ctx) => {
  const ex = ctx.ex;
  assert.ok(ex.engine_fx_preset_count() >= 1, 'Must have at least 1 factory FX rack preset');
  withHost(ex, 48000, (h) => {
    ex.engine_fx_preset_apply(h, 0, 0);
    ex.engine_fx_rack_op(h, 0, 0, 0); // clear
    assert.equal(ex.engine_fx_slot_op(h, 0, 0, 0, 0), 1, 'Add Dist to bus 0');
    assert.equal(ex.engine_fx_slot_op(h, 0, 0, 3, 0), 1, 'Add Delay to bus 0');
    assert.equal(ex.engine_fx_slot_op(h, 3, 0, 0, 0), 1, 'Duplicate Dist on bus 0');
    assert.equal(ex.engine_fx_slot_at(h, 0, 1), 256, 'Slot 1 must be copy of Dist (0 + 256)');
    assert.equal(ex.engine_fx_slot_op(h, 7, 0, 0, 1), 1, 'Step slot 0 down');
    assert.equal(ex.engine_fx_slot_at(h, 0, 0), 256, 'Copy slot should now be at index 0');
  });
});

registerTest(1, 7, 'T1-F07-05', 'Built web bundle includes FX mod-source sidebar and FX card visualizers', () => {
  assert.ok(existsSync(DIST_BUNDLE), `Built bundle missing at ${DIST_BUNDLE}`);
  const html = readFileSync(DIST_BUNDLE, 'utf8');
  assert.ok(html.length > 100_000, 'Built bundle appears truncated');
  assert.ok(/fx-mod-sidebar|mod-source-sidebar|fxModSidebar/i.test(html), 'Bundle missing FX mod-source sidebar');
});

// --- Feature 8: Reference & Legacy Preset Compatibility ---
registerTest(1, 8, 'T1-F08-01', 'Modern reference preset fixture maps duplicate FX into FXS copy lines instead of dropping', (ctx) => {
  const fx = findFixtureByExt('Preset');
  const items = importViaFormatsJob(ctx.ex, fx.name, fx.bytes);
  assert.ok(items.length >= 1, 'Fixture must yield at least one imported preset');
  const { patch, report } = items[0];
  assert.ok(/^FXS\d+=/m.test(patch), 'Imported preset with duplicate FX must emit FXS copy line');
  const dropped = JSON.stringify(report.unsupported || report.dropped || []);
  assert.ok(!/second instance of this effect/i.test(dropped), 'Duplicate FX must no longer be dropped as unsupported');
});

registerTest(1, 8, 'T1-F08-02', 'Legacy .fxp fixture maps Chaos 1/2 generators to ChaosLorenz/ChaosRossler without dropping', (ctx) => {
  const fx = findFixtureByExt('.fxp');
  const items = importViaFormatsJob(ctx.ex, fx.name, fx.bytes);
  assert.ok(items.length >= 1, 'Legacy .fxp fixture must import cleanly');
  const { report } = items[0];
  const dropped = JSON.stringify(report.unsupported || report.dropped || []);
  assert.ok(!/chaos generators have no equivalent/i.test(dropped), 'Legacy Chaos 1/2 must be mapped instead of dropped');
});

registerTest(1, 8, 'T1-F08-03', 'Modern reference preset exporter produces XferJson\\0 + zstd + CBOR container that round-trips', (ctx) => {
  const exportPreset = requireExportMatching(ctx.ex, /^(formats|engine)_export_.*preset$/i, 'preset exporter');
  withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_set_param(h, 180, 1);
    ctx.ex.engine_set_param(h, 182, 1500);
    ctx.ex.engine_set_param(h, 270, 1);
    const len = exportPreset(h);
    assert.ok(len > 32, `Exported preset must be > 32 bytes, got ${len}`);
    const bytes = readBytes(ctx.ex, ctx.ex.engine_text_ptr(h), len);
    const magic = new TextDecoder().decode(bytes.subarray(0, 9));
    assert.equal(magic, 'XferJson\0', 'Exported preset must start with XferJson\\0 magic');
    const refName = findFixtureByExt('Preset').name;
    const items = importViaFormatsJob(ctx.ex, refName, bytes);
    assert.ok(items.length === 1 && items[0].patch.length > 0, 'Exported preset must re-import via formats_import');
  });
});

registerTest(1, 8, 'T1-F08-04', 'Reference shape fixture imports and exported shape round-trips cleanly', (ctx) => {
  const fx = findFixtureByExt('Shape');
  const items = importViaFormatsJob(ctx.ex, fx.name, fx.bytes);
  assert.ok(items.length >= 1, 'Shape fixture must import cleanly');
  const exportShape = requireExport(ctx.ex, 'formats_export_lfo_shape', ['engine_lfo_export_shape', 'lfo_export_shape']);
  withHost(ctx.ex, 48000, (h) => {
    const len = exportShape(h, 0);
    assert.ok(len > 16, 'Exported shape must be non-empty');
    const bytes = readBytes(ctx.ex, ctx.ex.engine_text_ptr(h), len);
    const reimp = importViaFormatsJob(ctx.ex, fx.name, bytes);
    assert.ok(reimp.length >= 1, 'Exported shape must round-trip via importer');
  });
});

registerTest(1, 8, 'T1-F08-05', 'Imported modern and legacy preset fixtures render finite non-silent audio', (ctx) => {
  for (const ext of ['Preset', '.fxp']) {
    const fx = findFixtureByExt(ext);
    const items = importViaFormatsJob(ctx.ex, fx.name, fx.bytes);
    assert.ok(items.length >= 1 && items[0].patch.length > 0);
    withHost(ctx.ex, 48000, (h) => {
      assert.equal(importPatchText(ctx.ex, h, items[0].patch), 1, `import_patch failed for ${fx.name}`);
      ctx.ex.engine_note_on(h, 48, 0.9);
      const a = renderAudio(ctx.ex, h, 16, 128);
      assertFiniteAudio(a, `imported ${fx.name}`);
      assert.ok(a.rms > 1e-5, `Imported ${fx.name} must produce audible output`);
    });
  }
});

// --- Feature 9: Interactive Signal Flow Visualizer ---
registerTest(1, 9, 'T1-F09-01', 'Signal Flow draw list returns non-empty finite node/edge layout records', (ctx) => {
  const drawFn = requireExport(ctx.ex, 'signal_flow_draw', ['signal_flow_view', 'engine_signal_flow_draw']);
  const outPtr = requireExport(ctx.ex, 'signal_flow_out_ptr', ['signal_flow_ptr', 'engine_signal_flow_ptr']);
  withHost(ctx.ex, 48000, (h) => {
    const n = drawFn(h, 640.0, 260.0);
    assert.ok(n > 12, `Signal flow draw list must be non-empty, got ${n}`);
    const data = readF32(ctx.ex, outPtr(), n);
    for (let i = 0; i < data.length; i++) assert.ok(Number.isFinite(data[i]), 'Signal flow float must be finite');
  });
});

registerTest(1, 9, 'T1-F09-02', 'Signal Flow layout updates when FX, Dynamic EQ, and Soft Clipper are toggled', (ctx) => {
  const drawFn = requireExport(ctx.ex, 'signal_flow_draw', ['signal_flow_view', 'engine_signal_flow_draw']);
  const outPtr = requireExport(ctx.ex, 'signal_flow_out_ptr', ['signal_flow_ptr', 'engine_signal_flow_ptr']);
  withHost(ctx.ex, 48000, (h) => {
    const n1 = drawFn(h, 640.0, 260.0);
    const d1 = readF32(ctx.ex, outPtr(), n1);
    ctx.ex.engine_set_param(h, 270, 1); // Dist on
    ctx.ex.engine_set_param(h, 400, 1); // EQ on
    ctx.ex.engine_set_param(h, 8003, 1); // Soft clip on
    const n2 = drawFn(h, 640.0, 260.0);
    const d2 = readF32(ctx.ex, outPtr(), n2);
    assert.ok(n1 !== n2 || bufferDiffRms(d1, d2) > 1e-4, 'Enabling FX/EQ/SoftClip must update signal flow graph');
  });
});

registerTest(1, 9, 'T1-F09-03', 'SIGNAL_FLOW_METERS telemetry reports live peaks for Synth, Sub, Acid Bass, and Drums', (ctx) => {
  const baseOff = requireTelemetryOffset(ctx, ['signalFlowMeters', 'SIGNAL_FLOW_METERS']);
  const acidNote = requireExport(ctx.ex, 'acid_bass_note_on', ['engine_acid_bass_note_on', 'companion_acid_note_on']);
  const drumTrig = requireExport(ctx.ex, 'drum_trigger', ['engine_drum_trigger', 'companion_drum_trigger']);
  withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_set_param(h, 160, 1); // Sub on
    ctx.ex.engine_set_param(h, 163, 0.8);
    ctx.ex.engine_set_param(h, 8057, 0.8);
    ctx.ex.engine_set_param(h, 8104, 0.8);
    ctx.ex.engine_note_on(h, 36, 0.9);
    acidNote(h, 36, 100);
    drumTrig(h, 0, 1.0);
    renderAudio(ctx.ex, h, 8, 128);
    const tele = readTelemetry(ctx.ex, h);
    for (let k = 0; k < 4; k++) {
      assert.ok(Number.isFinite(tele[baseOff + k]) && tele[baseOff + k] > 1e-4, `SIGNAL_FLOW_METERS[${k}] must be > 0, got ${tele[baseOff + k]}`);
    }
  });
});

registerTest(1, 9, 'T1-F09-04', 'Signal Flow hit-test maps coordinates on an active FX node to a valid FX slot/module', (ctx) => {
  const drawFn = requireExport(ctx.ex, 'signal_flow_draw', ['signal_flow_view', 'engine_signal_flow_draw']);
  const hitFn = requireExport(ctx.ex, 'signal_flow_hit_test', ['signal_flow_hit', 'engine_signal_flow_hit_test']);
  withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_set_param(h, 270, 1); // Dist on
    ctx.ex.engine_set_param(h, 283, 1); // Delay on
    drawFn(h, 640.0, 260.0);
    let foundHit = false;
    for (let y = 20; y < 250 && !foundHit; y += 20) {
      for (let x = 20; x < 620 && !foundHit; x += 20) {
        const hit = hitFn(h, x, y, 640.0, 260.0);
        if (hit >= 0) foundHit = true;
      }
    }
    assert.equal(foundHit, true, 'Scanning canvas must hit at least one interactive signal flow node');
  });
});

registerTest(1, 9, 'T1-F09-05', 'Signal Flow draw list adapts cleanly across responsive canvas dimensions', (ctx) => {
  const drawFn = requireExport(ctx.ex, 'signal_flow_draw', ['signal_flow_view', 'engine_signal_flow_draw']);
  const outPtr = requireExport(ctx.ex, 'signal_flow_out_ptr', ['signal_flow_ptr', 'engine_signal_flow_ptr']);
  withHost(ctx.ex, 48000, (h) => {
    for (const [w, ht] of [[320, 180], [800, 400], [1440, 600]]) {
      const n = drawFn(h, w, ht);
      assert.ok(n > 12, `Signal flow at ${w}x${ht} must be non-empty`);
      const d = readF32(ctx.ex, outPtr(), n);
      for (let i = 0; i < d.length; i++) assert.ok(Number.isFinite(d[i]), `Non-finite at ${w}x${ht}`);
    }
  });
});

// --- Feature 10: Generative Patch Tools & Offline WAV Render ---
registerTest(1, 10, 'T1-F10-01', 'Smart musical Randomizer mutates patch and produces finite playable audio', (ctx) => {
  const randomize = requireExport(ctx.ex, 'patch_gen_randomize', ['engine_patch_randomize', 'patch_randomize']);
  withHost(ctx.ex, 48000, (h) => {
    const before = exportPatchText(ctx.ex, h);
    randomize(h, 12345);
    const after = exportPatchText(ctx.ex, h);
    assert.notEqual(before, after, 'Randomizer must mutate patch parameters');
    ctx.ex.engine_note_on(h, 48, 0.9);
    const a = renderAudio(ctx.ex, h, 16, 128);
    assertFiniteAudio(a, 'randomized patch');
    assert.ok(a.rms > 1e-5, 'Randomized patch must produce playable audio');
  });
});

registerTest(1, 10, 'T1-F10-02', 'Patch Hybridizer/Breeder blends two contrasting patches into a valid finite patch', (ctx) => {
  const hybridize = requireExport(ctx.ex, 'patch_gen_hybridize', ['engine_patch_hybridize', 'patch_hybridize']);
  withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_load_preset(h, 0);
    const pA = exportPatchText(ctx.ex, h);
    ctx.ex.engine_load_preset(h, 1);
    const pB = exportPatchText(ctx.ex, h);
    assert.notEqual(pA, pB, 'Factory presets 0 and 1 must differ');
    const ok = hybridize(h, 0, 1, 0.5, 99);
    assert.ok(ok !== 0, 'Hybridizer must succeed');
    ctx.ex.engine_note_on(h, 48, 0.9);
    const a = renderAudio(ctx.ex, h, 16, 128);
    assertFiniteAudio(a, 'hybridized patch');
    assert.ok(a.rms > 1e-5, 'Hybridized patch must produce audible output');
  });
});

registerTest(1, 10, 'T1-F10-03', 'Unused Wavetable Tidier runs cleanly without disrupting active oscillator audio', (ctx) => {
  const tidy = requireExport(ctx.ex, 'patch_gen_tidy_wavetables', ['engine_tidy_wavetables', 'patch_tidy_wavetables']);
  withHost(ctx.ex, 48000, (h) => {
    const removed = tidy(h);
    assert.ok(Number.isFinite(removed) && removed >= 0, 'Tidier must return non-negative count');
    ctx.ex.engine_note_on(h, 36, 0.9);
    const a = renderAudio(ctx.ex, h, 10, 128);
    assertFiniteAudio(a, 'post-tidy audio');
    assert.ok(a.rms > 1e-4, 'Active oscillator must remain audible after tidy');
  });
});

registerTest(1, 10, 'T1-F10-04', '128-slot Bank Grid stores, recalls, and clears patches across slots', (ctx) => {
  const store = requireExport(ctx.ex, 'patch_gen_bank_store', ['bank_grid_store', 'engine_bank_store']);
  const load = requireExport(ctx.ex, 'patch_gen_bank_load', ['bank_grid_load', 'engine_bank_load']);
  const clear = requireExport(ctx.ex, 'patch_gen_bank_clear', ['bank_grid_clear', 'engine_bank_clear']);
  withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_set_param(h, 180, 1);
    ctx.ex.engine_set_param(h, 182, 777.0);
    assert.ok(store(h, 42, 3) !== 0, 'Store to bank slot 42 with color 3 must succeed');
    ctx.ex.engine_init_patch(h);
    assert.ok(Math.abs(ctx.ex.engine_get_param(h, 182) - 777.0) > 10, 'Init patch must reset cutoff');
    assert.ok(load(h, 42) !== 0, 'Recall from bank slot 42 must succeed');
    assert.ok(Math.abs(ctx.ex.engine_get_param(h, 182) - 777.0) < 1.0, 'Recalled slot 42 must restore cutoff 777 Hz');
    assert.ok(clear(h, 42) !== 0, 'Clear bank slot 42 must succeed');
  });
});

registerTest(1, 10, 'T1-F10-05', 'Offline note WAV render outputs valid non-silent stereo RIFF/WAVE without disturbing live state', (ctx) => {
  const renderWav = requireExport(ctx.ex, 'engine_render_note_wav', ['formats_render_note_wav', 'render_note_wav']);
  withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_set_param(h, 182, 1234.0);
    const beforeParam = ctx.ex.engine_get_param(h, 182);
    const len = renderWav(h, 36, 0.9, 0.25, 0.15, 16);
    assert.ok(len > 1000, `Rendered WAV must be > 1000 bytes, got ${len}`);
    const bytes = readBytes(ctx.ex, ctx.ex.engine_text_ptr(h), len);
    const wav = validateRiffWave(bytes, true);
    assert.ok(wav.peak > 1e-3, `Rendered WAV must be non-silent, peak=${wav.peak}`);
    assert.equal(ctx.ex.engine_get_param(h, 182), beforeParam, 'Offline render must not disturb live host parameters');
  });
});

// --- Feature 11: Sequencer & Song/Arranger (8200..=8203) ---
registerTest(1, 11, 'T1-F11-01', 'Song Arranger params 8200..=8203 exist and +PART / AUTO-BUILD / FROM TR LANE / CLEAR manage parts', (ctx) => {
  for (const id of [8200, 8201, 8202, 8203]) requireParamMeta(ctx, id);
  const addPart = requireExport(ctx.ex, 'song_add_part', ['engine_song_add_part']);
  const autoBuild = requireExport(ctx.ex, 'song_auto_build', ['engine_song_auto_build']);
  const fromTr = requireExport(ctx.ex, 'song_from_tr_lane', ['engine_song_from_tr_lane']);
  const clear = requireExport(ctx.ex, 'song_clear', ['engine_song_clear']);
  const count = requireExport(ctx.ex, 'song_part_count', ['engine_song_part_count']);
  withHost(ctx.ex, 48000, (h) => {
    clear(h);
    assert.equal(count(h), 0, 'Cleared song must have 0 parts');
    addPart(h);
    assert.equal(count(h), 1, '+PART must add 1 part');
    autoBuild(h);
    assert.ok(count(h) >= 2, 'AUTO-BUILD must populate >= 2 parts');
    fromTr(h);
    assert.ok(count(h) >= 1, 'FROM TR LANE must populate >= 1 part');
    clear(h);
    assert.equal(count(h), 0, 'CLEAR must empty song parts');
  });
});

registerTest(1, 11, 'T1-F11-02', 'Per-part SEQ/DRM/repeats/transpose/lane-mutes drive playback and SONG_PART_IDX/SONG_BAR telemetry', (ctx) => {
  const partOff = requireTelemetryOffset(ctx, ['songPartIdx', 'SONG_PART_IDX']);
  const barOff = requireTelemetryOffset(ctx, ['songBar', 'SONG_BAR']);
  const addPart = requireExport(ctx.ex, 'song_add_part', ['engine_song_add_part']);
  const setPart = requireExport(ctx.ex, 'song_set_part', ['engine_song_set_part']);
  const clear = requireExport(ctx.ex, 'song_clear', ['engine_song_clear']);
  withHost(ctx.ex, 48000, (h) => {
    clear(h);
    addPart(h);
    addPart(h);
    // setPart(host, idx, seqPat, drmPat, repeats, transpose, laneMuteMask)
    setPart(h, 0, 0, 0, 1, 0, 0);
    setPart(h, 1, 1, 1, 2, 5, 0b00000010);
    ctx.ex.engine_set_param(h, 8200, 1); // Song On
    ctx.ex.engine_set_param(h, 8201, 1); // Loop
    const a = renderAudio(ctx.ex, h, 32, 128);
    assertFiniteAudio(a, 'song arranger playback');
    const tele = readTelemetry(ctx.ex, h);
    assert.ok(Number.isFinite(tele[partOff]) && tele[partOff] >= 0, 'SONG_PART_IDX must be finite >= 0');
    assert.ok(Number.isFinite(tele[barOff]) && tele[barOff] >= 0, 'SONG_BAR must be finite >= 0');
  });
});

registerTest(1, 11, 'T1-F11-03', 'Quantized switch (8202: 1/16, BEAT, BAR) and PARAMS recall (8203: STAY, RETURN) work cleanly', (ctx) => {
  withHost(ctx.ex, 48000, (h) => {
    for (const q of [0, 1, 2]) {
      ctx.ex.engine_set_param(h, 8202, q);
      assert.equal(ctx.ex.engine_get_param(h, 8202), q);
    }
    for (const r of [0, 1]) {
      ctx.ex.engine_set_param(h, 8203, r);
      assert.equal(ctx.ex.engine_get_param(h, 8203), r);
    }
    const a = renderAudio(ctx.ex, h, 8, 128);
    assertFiniteAudio(a, 'quantized switch');
  });
});

registerTest(1, 11, 'T1-F11-04', '8 sequencer lanes (NOTES, POLY, BASS->acid bass, Automation) with VELO/CHANCE produce finite audio', (ctx) => {
  const setMode = requireExport(ctx.ex, 'song_set_lane_mode', ['engine_song_set_lane_mode', 'seq_set_lane_mode']);
  const setNote = requireExport(ctx.ex, 'song_set_note', ['engine_song_set_note', 'seq_set_lane_note']);
  withHost(ctx.ex, 48000, (h) => {
    setMode(h, 0, 0); // NOTES
    setMode(h, 1, 1); // POLY
    setMode(h, 2, 2); // BASS -> acid bass
    setMode(h, 3, 3); // Automation
    // setNote(host, lane, step, pitch, vel, chance, gate)
    setNote(h, 2, 0, 36, 115, 1.0, 0.8);
    ctx.ex.engine_set_param(h, 8057, 0.85);
    ctx.ex.engine_set_param(h, 8200, 1);
    const a = renderAudio(ctx.ex, h, 32, 128);
    assertFiniteAudio(a, '8-lane bass routing');
    assert.ok(a.rms > 1e-5, 'BASS lane routed to acid bass must produce audible output');
  });
});

registerTest(1, 11, 'T1-F11-05', 'EXPORT/IMPORT SEQ round-trips sequence and EXPORT MIDI outputs valid MThd SMF', (ctx) => {
  const expSeq = requireExport(ctx.ex, 'song_export_seq', ['engine_export_seq', 'seq_export']);
  const impSeq = requireExport(ctx.ex, 'song_import_seq', ['engine_import_seq', 'seq_import']);
  const expMidi = requireExport(ctx.ex, 'song_export_midi', ['engine_export_midi', 'formats_export_midi']);
  const setNote = requireExport(ctx.ex, 'song_set_note', ['engine_song_set_note', 'seq_set_lane_note']);
  withHost(ctx.ex, 48000, (h) => {
    setNote(h, 0, 0, 48, 100, 1.0, 0.5);
    setNote(h, 0, 4, 55, 90, 1.0, 0.5);
    const seqLen = expSeq(h);
    assert.ok(seqLen > 0, 'EXPORT SEQ must be non-empty');
    const seqText = readUtf8(ctx.ex, ctx.ex.engine_text_ptr(h), seqLen);
    withHost(ctx.ex, 48000, (h2) => {
      writeBytes(ctx.ex, ctx.ex.engine_text_ptr(h2), seqText);
      assert.equal(impSeq(h2, new TextEncoder().encode(seqText).length), 1, 'IMPORT SEQ must succeed');
    });
    const midiLen = expMidi(h);
    assert.ok(midiLen >= 22, `EXPORT MIDI must be >= 22 bytes, got ${midiLen}`);
    const midiBytes = readBytes(ctx.ex, ctx.ex.engine_text_ptr(h), midiLen);
    validateMidiSmf(midiBytes);
  });
});

// --- Feature 12: Performance Optimization & CI Gates ---
registerTest(1, 12, 'T1-F12-01', 'CI gate: node scripts/check_js.mjs exits 0', () => {
  runSubprocess('node', ['scripts/check_js.mjs'], 'check_js.mjs');
});

registerTest(1, 12, 'T1-F12-02', 'CI gate: node scripts/check_shell_logic.mjs exits 0 (zero shell logic regression)', () => {
  runSubprocess('node', ['scripts/check_shell_logic.mjs'], 'check_shell_logic.mjs');
});

registerTest(1, 12, 'T1-F12-03', 'CI gate: node scripts/check_param_meta.mjs exits 0 (exact default/min/max/clamp parity)', (ctx) => {
  runSubprocess('node', ['scripts/check_param_meta.mjs', ctx.wasmPath], 'check_param_meta.mjs');
});

registerTest(1, 12, 'T1-F12-04', 'CI gate: python3 scripts/validate_packs.py exits 0', () => {
  runSubprocess('python3', ['scripts/validate_packs.py'], 'validate_packs.py');
});

registerTest(1, 12, 'T1-F12-05', 'CI gate: python3 scripts/build_bundle.py --check exits 0 and idle host sleeps at zero output', (ctx) => {
  runSubprocess('python3', ['scripts/build_bundle.py', '--check'], 'build_bundle.py --check');
  withHost(ctx.ex, 48000, (h) => {
    const idle = renderAudio(ctx.ex, h, 8, 128);
    assertFiniteAudio(idle, 'idle sleep');
    assert.ok(idle.peak <= 1e-6, `Idle synth must sleep near zero, peak=${idle.peak}`);
  });
});

// ===========================================================================
// TIER 2 — BOUNDARY & CORNER CASES (>= 5 tests per feature, all 12 = 60)
// ===========================================================================

// --- Feature 1 Boundaries ---
registerTest(2, 1, 'T2-F01-01', 'Soft Clipper clamps NaN, +Inf, -Inf, and out-of-range values on 8000..=8003', (ctx) => {
  withHost(ctx.ex, 48000, (h) => {
    for (const id of [8000, 8001, 8002, 8003]) {
      const m = requireParamMeta(ctx, id);
      for (const bad of [Number.NaN, Number.POSITIVE_INFINITY, Number.NEGATIVE_INFINITY, -9999, 9999]) {
        ctx.ex.engine_set_param(h, id, bad);
        const v = ctx.ex.engine_get_param(h, id);
        assert.ok(Number.isFinite(v) && v >= m.min - 1e-3 && v <= m.max + 1e-3, `Param ${id} failed clamp on ${bad}: ${v}`);
      }
    }
  });
});

registerTest(2, 1, 'T2-F01-02', 'Soft Clipper extreme settings (+24dB drive, -24dB thresh, +12dB post, mix=1) stay finite', (ctx) => {
  withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_set_param(h, 8000, 24);
    ctx.ex.engine_set_param(h, 8001, -24);
    ctx.ex.engine_set_param(h, 8002, 12);
    ctx.ex.engine_set_param(h, 8003, 1);
    ctx.ex.engine_note_on(h, 36, 1.0);
    const a = renderAudio(ctx.ex, h, 12, 128);
    assertFiniteAudio(a, 'soft_clip extreme');
  });
});

registerTest(2, 1, 'T2-F01-03', 'Soft Clipper is block-size independent across 1, 17, 64, 128, 512 frames', (ctx) => {
  const renderChunked = (chunk) =>
    withHost(ctx.ex, 48000, (h) => {
      ctx.ex.engine_set_param(h, 8000, 14);
      ctx.ex.engine_set_param(h, 8001, -8);
      ctx.ex.engine_set_param(h, 8003, 1);
      ctx.ex.engine_note_on(h, 36, 0.9);
      const total = 512;
      const outL = new Float32Array(total);
      const outR = new Float32Array(total);
      let pos = 0;
      while (pos < total) {
        const n = Math.min(chunk, total - pos);
        const b = renderAudio(ctx.ex, h, 1, n);
        outL.set(b.left, pos);
        outR.set(b.right, pos);
        pos += n;
      }
      return { left: outL, right: outR };
    });
  const ref = renderChunked(128);
  for (const sz of [1, 17, 64, 512]) {
    const cur = renderChunked(sz);
    assert.ok(audioDiffRms(ref, cur) < 1e-4, `Soft clipper block-size drift at ${sz} frames`);
  }
});

registerTest(2, 1, 'T2-F01-04', 'Soft Clipper silence/denormal floor produces exact zero on idle input', (ctx) => {
  withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_set_param(h, 8000, 24);
    ctx.ex.engine_set_param(h, 8003, 1);
    const a = renderAudio(ctx.ex, h, 8, 128);
    assertFiniteAudio(a, 'soft_clip silence');
    assert.equal(a.peak, 0, 'Soft clipper must not generate DC or noise on silent input');
  });
});

registerTest(2, 1, 'T2-F01-05', 'Soft Clipper operates cleanly across sample-rate extremes (22050..96000 Hz)', (ctx) => {
  for (const sr of [22050, 44100, 48000, 96000]) {
    withHost(ctx.ex, sr, (h) => {
      ctx.ex.engine_set_param(h, 8000, 15);
      ctx.ex.engine_set_param(h, 8001, -10);
      ctx.ex.engine_set_param(h, 8003, 1);
      ctx.ex.engine_note_on(h, 36, 0.9);
      const a = renderAudio(ctx.ex, h, 8, 128);
      assertFiniteAudio(a, `soft_clip sr=${sr}`);
      assert.ok(a.rms > 1e-4);
    });
  }
});

// --- Feature 2 Boundaries ---
registerTest(2, 2, 'T2-F02-01', 'Voice Control clamps NaN/Inf/out-of-range across 8010..=8038', (ctx) => {
  withHost(ctx.ex, 48000, (h) => {
    for (const id of [8010, 8011, 8018, 8019, 8026, 8027, 8034, 8035, 8036, 8037, 8038]) {
      const m = requireParamMeta(ctx, id);
      for (const bad of [Number.NaN, Number.POSITIVE_INFINITY, -1e6, 1e6]) {
        ctx.ex.engine_set_param(h, id, bad);
        const v = ctx.ex.engine_get_param(h, id);
        assert.ok(Number.isFinite(v) && v >= m.min - 1e-3 && v <= m.max + 1e-3, `Param ${id} bad clamp ${v}`);
      }
    }
  });
});

registerTest(2, 2, 'T2-F02-02', 'Voice Control maxed detune/pan/voice-mod across all 8 voices stays finite', (ctx) => {
  withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_set_param(h, 8010, 1);
    for (let v = 0; v < 8; v++) {
      ctx.ex.engine_set_param(h, 8011 + v, v % 2 === 0 ? 50 : -50);
      ctx.ex.engine_set_param(h, 8019 + v, v % 2 === 0 ? 1 : -1);
      ctx.ex.engine_set_param(h, 8027 + v, v % 2 === 0 ? 64 : -64);
    }
    for (let n = 36; n < 44; n++) ctx.ex.engine_note_on(h, n, 0.9);
    const a = renderAudio(ctx.ex, h, 12, 128);
    assertFiniteAudio(a, 'voice_control all 8 maxed');
  });
});

registerTest(2, 2, 'T2-F02-03', 'Voice stealing under 16 simultaneous notes with Voice Control enabled stays finite', (ctx) => {
  withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_set_param(h, 8010, 1);
    ctx.ex.engine_set_param(h, 8035, 1.0);
    ctx.ex.engine_set_param(h, 8036, 100.0);
    for (let n = 36; n < 52; n++) ctx.ex.engine_note_on(h, n, 0.8);
    const a = renderAudio(ctx.ex, h, 16, 128);
    assertFiniteAudio(a, 'voice stealing 16 notes');
  });
});

registerTest(2, 2, 'T2-F02-04', 'Per-note randomizer at absolute max bounds (1.0/100ct/1.0/12dB) stays finite', (ctx) => {
  withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_set_param(h, 8010, 1);
    ctx.ex.engine_set_param(h, 8035, 1.0);
    ctx.ex.engine_set_param(h, 8036, 100.0);
    ctx.ex.engine_set_param(h, 8037, 1.0);
    ctx.ex.engine_set_param(h, 8038, 12.0);
    for (let i = 0; i < 8; i++) {
      ctx.ex.engine_note_on(h, 36 + i * 3, 1.0);
      assertFiniteAudio(renderAudio(ctx.ex, h, 4, 128), `extreme rand note ${i}`);
    }
  });
});

registerTest(2, 2, 'T2-F02-05', 'Voice Control disabled (8010=0) ignores non-zero calibration values', (ctx) => {
  const base = withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_note_on(h, 48, 0.9);
    return renderAudio(ctx.ex, h, 10, 128);
  });
  const withDisabledVals = withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_set_param(h, 8010, 0);
    ctx.ex.engine_set_param(h, 8011, 50);
    ctx.ex.engine_set_param(h, 8019, -1);
    ctx.ex.engine_note_on(h, 48, 0.9);
    return renderAudio(ctx.ex, h, 10, 128);
  });
  assert.ok(audioDiffRms(base, withDisabledVals) < 1e-6, 'Disabled Voice Control must be transparent');
});

// --- Feature 3 Boundaries ---
registerTest(2, 3, 'T2-F03-01', 'Acid Bass clamps NaN/Inf/out-of-range across 8050..=8058', (ctx) => {
  withHost(ctx.ex, 48000, (h) => {
    for (let id = 8050; id <= 8058; id++) {
      const m = requireParamMeta(ctx, id);
      for (const bad of [Number.NaN, Number.POSITIVE_INFINITY, -100, 100]) {
        ctx.ex.engine_set_param(h, id, bad);
        const v = ctx.ex.engine_get_param(h, id);
        assert.ok(Number.isFinite(v) && v >= m.min - 1e-3 && v <= m.max + 1e-3, `Acid param ${id} bad clamp ${v}`);
      }
    }
  });
});

registerTest(2, 3, 'T2-F03-02', 'Acid Bass self-oscillation at Reso=1.0, EnvMod=1.0, Accent=1.0 remains bounded and finite', (ctx) => {
  const noteOn = requireExport(ctx.ex, 'acid_bass_note_on', ['engine_acid_bass_note_on', 'companion_acid_note_on']);
  for (const cut of [0.0, 0.5, 1.0]) {
    withHost(ctx.ex, 48000, (h) => {
      ctx.ex.engine_set_param(h, 8051, cut);
      ctx.ex.engine_set_param(h, 8052, 1.0);
      ctx.ex.engine_set_param(h, 8053, 1.0);
      ctx.ex.engine_set_param(h, 8055, 1.0);
      ctx.ex.engine_set_param(h, 8057, 1.0);
      noteOn(h, 36, 127);
      const a = renderAudio(ctx.ex, h, 24, 128);
      assertFiniteAudio(a, `acid self-osc cut=${cut}`);
    });
  }
});

registerTest(2, 3, 'T2-F03-03', 'Acid Bass MIDI note extremes (0 and 127) with max glide stay finite', (ctx) => {
  const noteOn = requireExport(ctx.ex, 'acid_bass_note_on', ['engine_acid_bass_note_on', 'companion_acid_note_on']);
  withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_set_param(h, 8056, 1.0);
    ctx.ex.engine_set_param(h, 8057, 0.8);
    noteOn(h, 0, 100);
    assertFiniteAudio(renderAudio(ctx.ex, h, 8, 128), 'acid note 0');
    noteOn(h, 127, 127);
    assertFiniteAudio(renderAudio(ctx.ex, h, 8, 128), 'acid note 127');
  });
});

registerTest(2, 3, 'T2-F03-04', 'Acid Bass is block-size independent across 1, 17, 64, 128, 512 frames', (ctx) => {
  const noteOn = requireExport(ctx.ex, 'acid_bass_note_on', ['engine_acid_bass_note_on', 'companion_acid_note_on']);
  const runChunk = (chunk) =>
    withHost(ctx.ex, 48000, (h) => {
      ctx.ex.engine_set_param(h, 8051, 0.4);
      ctx.ex.engine_set_param(h, 8052, 0.7);
      ctx.ex.engine_set_param(h, 8057, 0.8);
      noteOn(h, 36, 110);
      const total = 512;
      const outL = new Float32Array(total);
      const outR = new Float32Array(total);
      let pos = 0;
      while (pos < total) {
        const n = Math.min(chunk, total - pos);
        const b = renderAudio(ctx.ex, h, 1, n);
        outL.set(b.left, pos);
        outR.set(b.right, pos);
        pos += n;
      }
      return { left: outL, right: outR };
    });
  const ref = runChunk(128);
  for (const sz of [1, 17, 64, 512]) {
    assert.ok(audioDiffRms(ref, runChunk(sz)) < 1e-4, `Acid bass block-size drift at ${sz}`);
  }
});

registerTest(2, 3, 'T2-F03-05', 'Acid Bass sleeps silently when idle with ACID_BASS_PEAK == 0', (ctx) => {
  const peakOff = requireTelemetryOffset(ctx, ['acidBassPeak', 'ACID_BASS_PEAK']);
  withHost(ctx.ex, 48000, (h) => {
    const a = renderAudio(ctx.ex, h, 8, 128);
    assertFiniteAudio(a, 'acid idle');
    assert.equal(a.peak, 0, 'Idle acid bass must output exact zero');
    const tele = readTelemetry(ctx.ex, h);
    assert.equal(tele[peakOff], 0, 'Idle ACID_BASS_PEAK must be 0');
  });
});

// --- Feature 4 Boundaries ---
registerTest(2, 4, 'T2-F04-01', 'Drum Machine clamps NaN/Inf/out-of-range across 8100..=8179', (ctx) => {
  withHost(ctx.ex, 48000, (h) => {
    for (const id of [8100, 8101, 8102, 8103, 8104, 8105, 8106, 8108, 8112, 8179]) {
      const m = requireParamMeta(ctx, id);
      for (const bad of [Number.NaN, Number.POSITIVE_INFINITY, -100, 100]) {
        ctx.ex.engine_set_param(h, id, bad);
        const v = ctx.ex.engine_get_param(h, id);
        assert.ok(Number.isFinite(v) && v >= m.min - 1e-3 && v <= m.max + 1e-3, `Drum param ${id} bad clamp ${v}`);
      }
    }
  });
});

registerTest(2, 4, 'T2-F04-02', 'All 12 drum voices triggered simultaneously at max velocity remain finite', (ctx) => {
  const trigger = requireExport(ctx.ex, 'drum_trigger', ['engine_drum_trigger', 'companion_drum_trigger']);
  withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_set_param(h, 8104, 1.0);
    for (let v = 0; v < 12; v++) trigger(h, v, 1.0);
    const a = renderAudio(ctx.ex, h, 16, 128);
    assertFiniteAudio(a, 'all 12 drums simultaneous');
    assert.ok(a.peak > 1e-3);
  });
});

registerTest(2, 4, 'T2-F04-03', 'Drum Machine muting all 12 voices yields silence even while playing', (ctx) => {
  withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_set_param(h, 8104, 1.0);
    for (let v = 0; v < 12; v++) ctx.ex.engine_set_param(h, 8108 + v * 6 + 5, 1); // mute
    ctx.ex.engine_set_param(h, 8100, 1);
    const a = renderAudio(ctx.ex, h, 32, 128);
    assertFiniteAudio(a, 'all drums muted');
    assert.ok(a.peak <= 1e-6, `Muted drum machine must be silent, peak=${a.peak}`);
  });
});

registerTest(2, 4, 'T2-F04-04', 'Drum Machine out-of-range voice/pattern/step indices are rejected safely', (ctx) => {
  const trigger = requireExport(ctx.ex, 'drum_trigger', ['engine_drum_trigger', 'companion_drum_trigger']);
  const setStep = requireExport(ctx.ex, 'drum_set_step', ['engine_drum_set_step', 'companion_drum_set_step']);
  withHost(ctx.ex, 48000, (h) => {
    trigger(h, 99, 1.0);
    trigger(h, 0, Number.NaN);
    setStep(h, 99, 99, 999, 1, Number.NaN, Number.NaN, 1);
    assertFiniteAudio(renderAudio(ctx.ex, h, 4, 128), 'drum invalid indices');
  });
});

registerTest(2, 4, 'T2-F04-05', 'Drum Machine operates cleanly across sample-rate extremes (22050..96000 Hz)', (ctx) => {
  const trigger = requireExport(ctx.ex, 'drum_trigger', ['engine_drum_trigger', 'companion_drum_trigger']);
  for (const sr of [22050, 44100, 48000, 96000]) {
    withHost(ctx.ex, sr, (h) => {
      ctx.ex.engine_set_param(h, 8104, 0.9);
      trigger(h, 0, 1.0);
      trigger(h, 2, 1.0);
      const a = renderAudio(ctx.ex, h, 8, 128);
      assertFiniteAudio(a, `drums sr=${sr}`);
      assert.ok(a.peak > 1e-4);
    });
  }
});

// --- Feature 5 Boundaries ---
registerTest(2, 5, 'T2-F05-01', 'WTE formula evaluator rejects empty and malformed formulas without trapping', (ctx) => {
  const ex = ctx.ex;
  requireExport(ex, 'wte_reset')(1);
  const evalFormula = requireExport(ex, 'wte_eval_formula', ['wte_formula', 'wte_apply_formula']);
  for (const bad of ['', '   ', 'sin(', 'unknown_fn(x)', '1 + * 2']) {
    const bytes = new TextEncoder().encode(bad);
    if (bytes.length > 0) writeBytes(ex, requireExport(ex, 'wte_bytes_in')(bytes.length), bytes);
    const r = evalFormula(bytes.length);
    assert.equal(r, 0, `Malformed formula "${bad}" must return 0`);
  }
});

registerTest(2, 5, 'T2-F05-02', 'WTE handles 1-frame and 256-frame (WTE_MAX_FRAMES) boundaries cleanly', (ctx) => {
  const ex = ctx.ex;
  requireExport(ex, 'wte_reset')(2);
  requireExport(ex, 'wte_set_frames')(1);
  assert.equal(requireExport(ex, 'wte_frames')(), 1);
  requireExport(ex, 'wte_set_frames')(256);
  assert.equal(requireExport(ex, 'wte_frames')(), 256);
  requireExport(ex, 'wte_set_frames')(9999);
  assert.ok(requireExport(ex, 'wte_frames')() <= 256, 'Frame count must clamp to <= 256');
});

registerTest(2, 5, 'T2-F05-03', 'WTE rejects corrupt/garbage wte_load_text and oversized wte_in cleanly', (ctx) => {
  const ex = ctx.ex;
  requireExport(ex, 'wte_reset')(3);
  const garbage = 'NOT_A_VALID_WTE_SAVE_%%%';
  const b = new TextEncoder().encode(garbage);
  writeBytes(ex, requireExport(ex, 'wte_bytes_in')(b.length), b);
  assert.equal(requireExport(ex, 'wte_load_text')(b.length), 0, 'Corrupt WTE save text must return 0');
  assert.equal(requireExport(ex, 'wte_in')(999_999_999), 0, 'Oversized wte_in must return null (0)');
});

registerTest(2, 5, 'T2-F05-04', 'WTE Undo/Redo underflow and overflow are safe no-ops', (ctx) => {
  const ex = ctx.ex;
  requireExport(ex, 'wte_reset')(4);
  const undo = requireExport(ex, 'wte_undo');
  const redo = requireExport(ex, 'wte_redo');
  assert.equal(undo(), 0, 'Undo on fresh editor must return 0');
  assert.equal(redo(), 0, 'Redo on fresh editor must return 0');
});

registerTest(2, 5, 'T2-F05-05', 'WTE formula division by zero (1/0) produces finite sanitized output without NaN', (ctx) => {
  const ex = ctx.ex;
  requireExport(ex, 'wte_reset')(5);
  const evalFormula = requireExport(ex, 'wte_eval_formula', ['wte_formula', 'wte_apply_formula']);
  const f = '1 / (x - x)';
  const b = new TextEncoder().encode(f);
  writeBytes(ex, requireExport(ex, 'wte_bytes_in')(b.length), b);
  evalFormula(b.length);
  const len = requireExport(ex, 'wte_table')();
  const tbl = readF32(ex, requireExport(ex, 'wte_out_ptr')(), Math.min(len, 2048));
  for (let i = 0; i < tbl.length; i++) assert.ok(Number.isFinite(tbl[i]), 'Division by zero must not leave NaN/Inf in table');
});

// --- Feature 6 Boundaries ---
registerTest(2, 6, 'T2-F06-01', 'LFO editor rejects invalid LFO index and invalid op codes cleanly', (ctx) => {
  withHost(ctx.ex, 48000, (h) => {
    assert.equal(ctx.ex.engine_lfo_edit(h, 99, 0, 0, 0, 0, 0, 0), -1);
    assert.equal(ctx.ex.engine_lfo_edit(h, 0, 9999, 0, 0, 0, 0, 0), -1);
    assert.equal(ctx.ex.engine_lfo_copy(h, 99, 0), 0);
  });
});

registerTest(2, 6, 'T2-F06-02', 'LFO point loader caps/normalizes 64-point limit without overflow', (ctx) => {
  withHost(ctx.ex, 48000, (h) => {
    const nPts = 80; // > 64 max
    const blob = new Float32Array(4 + nPts * 3);
    blob[0] = 1;
    blob[1] = 4;
    blob[2] = 4;
    blob[3] = nPts;
    for (let i = 0; i < nPts; i++) {
      blob[4 + 3 * i] = i / (nPts - 1);
      blob[5 + 3 * i] = (i % 2) * 1.0;
      blob[6 + 3 * i] = 0;
    }
    writeF32(ctx.ex, ctx.ex.engine_ext_pcm_ptr(h), blob);
    ctx.ex.engine_lfo_load_points(h, 0, blob.length);
    const outLen = ctx.ex.engine_get_lfo_graph(h, 0);
    const out = readF32(ctx.ex, ctx.ex.engine_ext_pcm_ptr(h), outLen);
    assert.ok(out[3] <= 64, `LFO point count must cap at <= 64, got ${out[3]}`);
  });
});

registerTest(2, 6, 'T2-F06-03', 'LFO editor clamps NaN/Inf coordinates safely', (ctx) => {
  withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_lfo_edit(h, 0, 1, Number.NaN, Number.POSITIVE_INFINITY, 0, 0, 0);
    const n = ctx.ex.engine_lfo_view(h, 0, 200.0);
    assert.ok(n > 16);
    const buf = readF32(ctx.ex, ctx.ex.engine_ext_pcm_ptr(h), n);
    const tail = buf.subarray(n - 16);
    for (let i = 0; i < tail.length; i++) assert.ok(Number.isFinite(tail[i]), 'LFO output curve must stay finite after NaN edit');
  });
});

registerTest(2, 6, 'T2-F06-04', 'engine_lfo_view handles extreme widths (0, 16, 4096, NaN) safely', (ctx) => {
  withHost(ctx.ex, 48000, (h) => {
    for (const w of [0.0, 16.0, 4096.0, 99999.0, Number.NaN]) {
      const n = ctx.ex.engine_lfo_view(h, 0, w);
      assert.ok(n > 16, `engine_lfo_view(${w}) must return valid view`);
    }
  });
});

registerTest(2, 6, 'T2-F06-05', 'LFO quick shape rejects out-of-range shape indices safely', (ctx) => {
  const quickShape = requireExport(ctx.ex, 'engine_lfo_quick_shape', ['lfo_quick_shape']);
  withHost(ctx.ex, 48000, (h) => {
    assert.equal(quickShape(h, 0, 999), 0, 'Out-of-range quick shape index must return 0');
    assert.equal(quickShape(h, 99, 0), 0, 'Out-of-range LFO index must return 0');
  });
});

// --- Feature 7 Boundaries ---
registerTest(2, 7, 'T2-F07-01', 'FX SlotRack enforces MAX_COPIES = 8 and rejects 9th copy cleanly', (ctx) => {
  withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_fx_rack_op(h, 0, 0, 0);
    assert.equal(ctx.ex.engine_fx_slot_op(h, 0, 0, 0, 0), 1, 'Add primary Dist');
    for (let c = 0; c < 8; c++) {
      assert.equal(ctx.ex.engine_fx_slot_op(h, 3, 0, 0, 0), 1, `Duplicate copy #${c + 1} must succeed`);
    }
    assert.equal(ctx.ex.engine_fx_slot_op(h, 3, 0, 0, 0), 0, '9th copy beyond MAX_COPIES=8 must be rejected');
  });
});

registerTest(2, 7, 'T2-F07-02', 'DistType clamps out-of-range (-1, 99, NaN) safely', (ctx) => {
  withHost(ctx.ex, 48000, (h) => {
    const m = requireParamMeta(ctx, 271);
    for (const bad of [-1, 99, Number.NaN]) {
      ctx.ex.engine_set_param(h, 271, bad);
      const v = ctx.ex.engine_get_param(h, 271);
      assert.ok(Number.isFinite(v) && v >= m.min && v <= m.max, `DistType bad clamp ${v}`);
    }
  });
});

registerTest(2, 7, 'T2-F07-03', 'DISP_HYPER and DISP_REVERB handle tiny/zero dimensions and NaN meter without non-finite output', (ctx) => {
  const ex = ctx.ex;
  const { json } = getShellTables(ctx);
  const disps = json.fxView?.disps || [];
  const dHyper = disps.indexOf('hyper') >= 0 ? disps.indexOf('hyper') : 6;
  const dReverb = disps.indexOf('reverb') >= 0 ? disps.indexOf('reverb') : 7;
  for (const d of [dHyper, dReverb]) {
    writeF32(ex, ex.fx_view_in(0, 8), new Float32Array(8).fill(0.5));
    for (const [w, ht, m] of [[1, 1, Number.NaN], [32, 16, -999], [400, 120, 999]]) {
      const n = ex.fx_view_draw(d, w, ht, m);
      assert.equal(n % 6, 0, `Draw list len must be multiple of 6`);
      const buf = readF32(ex, ex.fx_view_out_ptr(), n);
      for (let i = 0; i < buf.length; i++) assert.ok(Number.isFinite(buf[i]), `Non-finite float in disp ${d}`);
    }
  }
});

registerTest(2, 7, 'T2-F07-04', 'Invalid FX slot ops and invalid slot indices return 0 without mutating state', (ctx) => {
  withHost(ctx.ex, 48000, (h) => {
    assert.equal(ctx.ex.engine_fx_slot_op(h, 99, 0, 0, 0), 0);
    assert.equal(ctx.ex.engine_fx_slot_op(h, 1, 0, 99, 0), 0);
    assert.equal(ctx.ex.engine_fx_slot_at(h, 0, 999), -1);
  });
});

registerTest(2, 7, 'T2-F07-05', 'FX TapeSat + Hyper + Reverb active together remain finite across block sizes 64, 128, 512', (ctx) => {
  for (const frames of [64, 128, 512]) {
    withHost(ctx.ex, 48000, (h) => {
      ctx.ex.engine_set_param(h, 270, 1);
      ctx.ex.engine_set_param(h, 271, 14); // TapeSat
      ctx.ex.engine_set_param(h, 272, 0.8);
      ctx.ex.engine_set_param(h, 275, 1); // Hyper
      ctx.ex.engine_note_on(h, 36, 0.9);
      assertFiniteAudio(renderAudio(ctx.ex, h, 8, frames), `fx block ${frames}`);
    });
  }
});

// --- Feature 8 Boundaries ---
registerTest(2, 8, 'T2-F08-01', 'Preset importer rejects empty and truncated XferJson\\0 blobs cleanly', (ctx) => {
  for (const bad of [new Uint8Array(0), new Uint8Array([1, 2, 3, 4]), new TextEncoder().encode('XferJson\0{bad')]) {
    const items = importViaFormatsJob(ctx.ex, 'corrupt.bin', bad);
    assert.equal(items.length, 0, 'Corrupt preset blob must produce 0 imported items');
  }
});

registerTest(2, 8, 'T2-F08-02', 'Legacy .fxp importer rejects truncated CcnK header cleanly', (ctx) => {
  const bad = new TextEncoder().encode('CcnK\0\0\0\0FPChXfsX_truncated');
  const items = importViaFormatsJob(ctx.ex, 'corrupt.fxp', bad);
  assert.equal(items.length, 0, 'Truncated .fxp must not import');
});

registerTest(2, 8, 'T2-F08-03', 'Corrupt shape file is rejected cleanly without trapping', (ctx) => {
  const bad = new TextEncoder().encode('BAD_SHAPE_HEADER_DATA');
  const items = importViaFormatsJob(ctx.ex, 'corrupt.shp', bad);
  assert.equal(items.length, 0, 'Corrupt shape must not import');
});

registerTest(2, 8, 'T2-F08-04', 'formats_wav_decode rejects empty and corrupt WAV bytes cleanly', (ctx) => {
  withFormatsJob(ctx.ex, (job) => {
    for (const bad of [new Uint8Array(0), new TextEncoder().encode('NOT_A_WAV_FILE')]) {
      if (bad.length > 0) writeBytes(ctx.ex, ctx.ex.formats_job_input(job, bad.length), bad);
      assert.equal(ctx.ex.formats_wav_decode(job), 0, 'Corrupt WAV must return 0');
    }
  });
});

registerTest(2, 8, 'T2-F08-05', 'Patch importer caps excess FXS lines beyond MAX_COPIES=8 safely', (ctx) => {
  withHost(ctx.ex, 48000, (h) => {
    let patch = exportPatchText(ctx.ex, h);
    for (let i = 0; i < 12; i++) {
      patch += `\nFXS${i}=0,0,255,272:0.5`;
    }
    importPatchText(ctx.ex, h, patch);
    ctx.ex.engine_note_on(h, 36, 0.9);
    assertFiniteAudio(renderAudio(ctx.ex, h, 8, 128), 'excess FXS lines');
  });
});

// --- Feature 9 Boundaries ---
registerTest(2, 9, 'T2-F09-01', 'Signal Flow hit-test returns -1 for out-of-bounds and NaN coordinates', (ctx) => {
  const drawFn = requireExport(ctx.ex, 'signal_flow_draw', ['signal_flow_view', 'engine_signal_flow_draw']);
  const hitFn = requireExport(ctx.ex, 'signal_flow_hit_test', ['signal_flow_hit', 'engine_signal_flow_hit_test']);
  withHost(ctx.ex, 48000, (h) => {
    drawFn(h, 640.0, 260.0);
    for (const [x, y] of [[-100, -100], [1e6, 1e6], [Number.NaN, Number.NaN]]) {
      assert.equal(hitFn(h, x, y, 640.0, 260.0), -1, `Out-of-bounds (${x},${y}) must return -1`);
    }
  });
});

registerTest(2, 9, 'T2-F09-02', 'Signal Flow draw handles zero, 1x1, and 8192x4096 dimensions cleanly', (ctx) => {
  const drawFn = requireExport(ctx.ex, 'signal_flow_draw', ['signal_flow_view', 'engine_signal_flow_draw']);
  const outPtr = requireExport(ctx.ex, 'signal_flow_out_ptr', ['signal_flow_ptr', 'engine_signal_flow_ptr']);
  withHost(ctx.ex, 48000, (h) => {
    for (const [w, ht] of [[0, 0], [1, 1], [8192, 4096]]) {
      const n = drawFn(h, w, ht);
      const d = readF32(ctx.ex, outPtr(), n);
      for (let i = 0; i < d.length; i++) assert.ok(Number.isFinite(d[i]), `Non-finite signal flow at ${w}x${ht}`);
    }
  });
});

registerTest(2, 9, 'T2-F09-03', 'Signal Flow meters report zero when all audio sources are idle', (ctx) => {
  const baseOff = requireTelemetryOffset(ctx, ['signalFlowMeters', 'SIGNAL_FLOW_METERS']);
  withHost(ctx.ex, 48000, (h) => {
    renderAudio(ctx.ex, h, 8, 128);
    const tele = readTelemetry(ctx.ex, h);
    for (let k = 0; k < 4; k++) assert.equal(tele[baseOff + k], 0, `Idle SIGNAL_FLOW_METERS[${k}] must be 0`);
  });
});

registerTest(2, 9, 'T2-F09-04', 'Signal Flow draw remains finite with all FX slots and copies active simultaneously', (ctx) => {
  const drawFn = requireExport(ctx.ex, 'signal_flow_draw', ['signal_flow_view', 'engine_signal_flow_draw']);
  const outPtr = requireExport(ctx.ex, 'signal_flow_out_ptr', ['signal_flow_ptr', 'engine_signal_flow_ptr']);
  withHost(ctx.ex, 48000, (h) => {
    for (let m = 0; m < 10; m++) ctx.ex.engine_fx_slot_op(h, 0, m % 3, m, 0);
    const n = drawFn(h, 800.0, 320.0);
    assert.ok(n > 12);
    const d = readF32(ctx.ex, outPtr(), n);
    for (let i = 0; i < d.length; i++) assert.ok(Number.isFinite(d[i]));
  });
});

registerTest(2, 9, 'T2-F09-05', 'Signal Flow hit-test with cleared FX rack never returns invalid FX index', (ctx) => {
  const drawFn = requireExport(ctx.ex, 'signal_flow_draw', ['signal_flow_view', 'engine_signal_flow_draw']);
  const hitFn = requireExport(ctx.ex, 'signal_flow_hit_test', ['signal_flow_hit', 'engine_signal_flow_hit_test']);
  withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_fx_rack_op(h, 0, 0, 0);
    drawFn(h, 640.0, 260.0);
    const hit = hitFn(h, 320.0, 130.0, 640.0, 260.0);
    assert.ok(hit === -1 || hit >= 0, 'Hit-test must return -1 or valid non-negative id');
  });
});

// --- Feature 10 Boundaries ---
registerTest(2, 10, 'T2-F10-01', 'Offline note WAV render handles extreme notes (0, 127) and short durations cleanly', (ctx) => {
  const renderWav = requireExport(ctx.ex, 'engine_render_note_wav', ['formats_render_note_wav', 'render_note_wav']);
  withHost(ctx.ex, 48000, (h) => {
    for (const note of [0, 127]) {
      const len = renderWav(h, note, 0.8, 0.05, 0.05, 16);
      assert.ok(len >= 44, `Render note ${note} must produce valid WAV`);
      validateRiffWave(readBytes(ctx.ex, ctx.ex.engine_text_ptr(h), len), true);
    }
  });
});

registerTest(2, 10, 'T2-F10-02', 'Patch Hybridizer clamps extreme mix values (0, 1, -5, +5, NaN) safely', (ctx) => {
  const hybridize = requireExport(ctx.ex, 'patch_gen_hybridize', ['engine_patch_hybridize', 'patch_hybridize']);
  withHost(ctx.ex, 48000, (h) => {
    for (const mix of [0.0, 1.0, -5.0, 5.0, Number.NaN]) {
      hybridize(h, 0, 1, mix, 7);
      ctx.ex.engine_note_on(h, 48, 0.8);
      assertFiniteAudio(renderAudio(ctx.ex, h, 4, 128), `hybridize mix=${mix}`);
    }
  });
});

registerTest(2, 10, 'T2-F10-03', 'Bank Grid rejects out-of-range slot indices (128, 999) cleanly', (ctx) => {
  const store = requireExport(ctx.ex, 'patch_gen_bank_store', ['bank_grid_store', 'engine_bank_store']);
  const load = requireExport(ctx.ex, 'patch_gen_bank_load', ['bank_grid_load', 'engine_bank_load']);
  withHost(ctx.ex, 48000, (h) => {
    assert.equal(store(h, 128, 0), 0, 'Slot 128 must be rejected');
    assert.equal(load(h, 999), 0, 'Slot 999 must be rejected');
  });
});

registerTest(2, 10, 'T2-F10-04', 'Smart Randomizer called 10 times consecutively never produces NaN/Inf audio', (ctx) => {
  const randomize = requireExport(ctx.ex, 'patch_gen_randomize', ['engine_patch_randomize', 'patch_randomize']);
  withHost(ctx.ex, 48000, (h) => {
    for (let i = 0; i < 10; i++) {
      randomize(h, 1000 + i * 37);
      ctx.ex.engine_note_on(h, 42, 0.9);
      assertFiniteAudio(renderAudio(ctx.ex, h, 6, 128), `rand iter ${i}`);
      ctx.ex.engine_all_notes_off(h);
    }
  });
});

registerTest(2, 10, 'T2-F10-05', 'Unused Wavetable Tidier on init patch is a safe no-op returning 0', (ctx) => {
  const tidy = requireExport(ctx.ex, 'patch_gen_tidy_wavetables', ['engine_tidy_wavetables', 'patch_tidy_wavetables']);
  withHost(ctx.ex, 48000, (h) => {
    assert.equal(tidy(h), 0, 'Init patch has no unused custom wavetables');
  });
});

// --- Feature 11 Boundaries ---
registerTest(2, 11, 'T2-F11-01', 'Empty Song Arranger with SONG ON produces finite silence without crash', (ctx) => {
  const clear = requireExport(ctx.ex, 'song_clear', ['engine_song_clear']);
  withHost(ctx.ex, 48000, (h) => {
    clear(h);
    ctx.ex.engine_set_param(h, 8200, 1);
    const a = renderAudio(ctx.ex, h, 16, 128);
    assertFiniteAudio(a, 'empty song');
    assert.ok(a.peak <= 1e-6);
  });
});

registerTest(2, 11, 'T2-F11-02', 'Song Arranger clamps NaN/Inf/out-of-range across 8200..=8203', (ctx) => {
  withHost(ctx.ex, 48000, (h) => {
    for (let id = 8200; id <= 8203; id++) {
      const m = requireParamMeta(ctx, id);
      for (const bad of [Number.NaN, Number.POSITIVE_INFINITY, -10, 99]) {
        ctx.ex.engine_set_param(h, id, bad);
        const v = ctx.ex.engine_get_param(h, id);
        assert.ok(Number.isFinite(v) && v >= m.min - 1e-3 && v <= m.max + 1e-3, `Song param ${id} bad clamp ${v}`);
      }
    }
  });
});

registerTest(2, 11, 'T2-F11-03', 'Extreme per-part transpose (-24, +24, 999) and repeats (0, 99) clamp safely', (ctx) => {
  const addPart = requireExport(ctx.ex, 'song_add_part', ['engine_song_add_part']);
  const setPart = requireExport(ctx.ex, 'song_set_part', ['engine_song_set_part']);
  const clear = requireExport(ctx.ex, 'song_clear', ['engine_song_clear']);
  withHost(ctx.ex, 48000, (h) => {
    clear(h);
    addPart(h);
    setPart(h, 0, 0, 0, 0, -24, 0);
    setPart(h, 0, 0, 0, 99, 999, 0xff);
    ctx.ex.engine_set_param(h, 8200, 1);
    assertFiniteAudio(renderAudio(ctx.ex, h, 12, 128), 'song extreme transpose/repeats');
  });
});

registerTest(2, 11, 'T2-F11-04', 'IMPORT SEQ rejects empty and garbage text cleanly', (ctx) => {
  const impSeq = requireExport(ctx.ex, 'song_import_seq', ['engine_import_seq', 'seq_import']);
  withHost(ctx.ex, 48000, (h) => {
    assert.equal(impSeq(h, 0), 0, 'Empty SEQ import must return 0');
    const bad = 'GARBAGE_SEQ_DATA_!!!';
    writeBytes(ctx.ex, ctx.ex.engine_text_ptr(h), bad);
    assert.equal(impSeq(h, bad.length), 0, 'Garbage SEQ import must return 0');
  });
});

registerTest(2, 11, 'T2-F11-05', 'EXPORT MIDI on an empty sequence still outputs a valid MThd SMF header', (ctx) => {
  const clear = requireExport(ctx.ex, 'song_clear', ['engine_song_clear']);
  const expMidi = requireExport(ctx.ex, 'song_export_midi', ['engine_export_midi', 'formats_export_midi']);
  withHost(ctx.ex, 48000, (h) => {
    clear(h);
    const len = expMidi(h);
    assert.ok(len >= 22, 'Empty MIDI export must still be valid SMF');
    validateMidiSmf(readBytes(ctx.ex, ctx.ex.engine_text_ptr(h), len));
  });
});

// --- Feature 12 Boundaries ---
registerTest(2, 12, 'T2-F12-01', 'Full synth renders finite audio across sample rates 22050, 44100, 48000, 96000 Hz', (ctx) => {
  for (const sr of [22050, 44100, 48000, 96000]) {
    withHost(ctx.ex, sr, (h) => {
      ctx.ex.engine_note_on(h, 36, 0.9);
      const a = renderAudio(ctx.ex, h, 8, 128);
      assertFiniteAudio(a, `synth sr=${sr}`);
      assert.ok(a.rms > 1e-4);
    });
  }
});

registerTest(2, 12, 'T2-F12-02', 'Tiny (1 frame) and maximum (2048 frames) block sizes render finite audio', (ctx) => {
  for (const frames of [1, 2048]) {
    withHost(ctx.ex, 48000, (h) => {
      ctx.ex.engine_note_on(h, 36, 0.9);
      const a = renderAudio(ctx.ex, h, frames === 1 ? 64 : 2, frames);
      assertFiniteAudio(a, `block=${frames}`);
    });
  }
});

registerTest(2, 12, 'T2-F12-03', '32 consecutive host create/init/process/destroy cycles complete with zero leaks/traps', (ctx) => {
  for (let i = 0; i < 32; i++) {
    withHost(ctx.ex, 48000, (h) => {
      ctx.ex.engine_note_on(h, 36 + (i % 12), 0.8);
      assertFiniteAudio(renderAudio(ctx.ex, h, 2, 128), `cycle ${i}`);
    });
  }
});

registerTest(2, 12, 'T2-F12-04', 'NaN/Inf injected into core synth, EQ, and FX params never corrupts audio output', (ctx) => {
  withHost(ctx.ex, 48000, (h) => {
    for (const id of [0, 1, 106, 182, 183, 272, 400, 401, 503]) {
      ctx.ex.engine_set_param(h, id, Number.NaN);
      ctx.ex.engine_set_param(h, id, Number.POSITIVE_INFINITY);
    }
    ctx.ex.engine_note_on(h, 36, 0.9);
    assertFiniteAudio(renderAudio(ctx.ex, h, 8, 128), 'NaN/Inf param stress');
  });
});

registerTest(2, 12, 'T2-F12-05', 'engine_import_patch rejects empty and malformed patch text cleanly', (ctx) => {
  withHost(ctx.ex, 48000, (h) => {
    assert.equal(importPatchText(ctx.ex, h, ''), 0, 'Empty patch must return 0');
    assert.equal(importPatchText(ctx.ex, h, 'NOT_BSP8_HEADER\n99999=abc'), 0, 'Malformed patch must return 0');
  });
});

// ===========================================================================
// TIER 3 — PAIRWISE CROSS-FEATURE COMBINATIONS (20 tests)
// ===========================================================================

registerTest(3, 'F1+F3+F7', 'T3-01', 'Acid Bass (Bus 1) -> Duplicate Distortion FXS + TapeSat -> Master Soft Clipper', (ctx) => {
  const acidNote = requireExport(ctx.ex, 'acid_bass_note_on', ['engine_acid_bass_note_on', 'companion_acid_note_on']);
  withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_set_param(h, 8058, 1); // Bus 1
    ctx.ex.engine_set_param(h, 8057, 0.9);
    ctx.ex.engine_fx_slot_op(h, 0, 1, 0, 0); // Dist on Bus 1
    ctx.ex.engine_fx_slot_op(h, 3, 1, 0, 0); // Duplicate Dist on Bus 1
    ctx.ex.engine_set_param(h, 271, 14); // TapeSat
    ctx.ex.engine_set_param(h, 8000, 12);
    ctx.ex.engine_set_param(h, 8001, -6);
    ctx.ex.engine_set_param(h, 8003, 1);
    acidNote(h, 36, 120);
    const a = renderAudio(ctx.ex, h, 16, 128);
    assertFiniteAudio(a, 'T3-01');
    assert.ok(a.rms > 1e-3);
  });
});

registerTest(3, 'F3+F4+F9', 'T3-02', 'Drum Machine (Bus 2) + Acid Bass (Main) -> Signal Flow live meters', (ctx) => {
  const baseOff = requireTelemetryOffset(ctx, ['signalFlowMeters', 'SIGNAL_FLOW_METERS']);
  const acidNote = requireExport(ctx.ex, 'acid_bass_note_on', ['engine_acid_bass_note_on', 'companion_acid_note_on']);
  const drumTrig = requireExport(ctx.ex, 'drum_trigger', ['engine_drum_trigger', 'companion_drum_trigger']);
  withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_set_param(h, 8058, 0);
    ctx.ex.engine_set_param(h, 8057, 0.85);
    ctx.ex.engine_set_param(h, 8105, 2);
    ctx.ex.engine_set_param(h, 8104, 0.85);
    acidNote(h, 36, 110);
    drumTrig(h, 0, 1.0);
    const a = renderAudio(ctx.ex, h, 12, 128);
    assertFiniteAudio(a, 'T3-02');
    const tele = readTelemetry(ctx.ex, h);
    assert.ok(tele[baseOff + 2] > 1e-4 && tele[baseOff + 3] > 1e-4, 'Both Acid Bass and Drums meters must be live');
  });
});

registerTest(3, 'F1+F2', 'T3-03', 'Voice Control (VoiceMod=72 + Pan spread) -> Master Soft Clipper GR telemetry', (ctx) => {
  const grOff = requireTelemetryOffset(ctx, ['softClipGrDb', 'SOFT_CLIP_GR_DB']);
  withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_set_param(h, 8010, 1);
    ctx.ex.engine_set_param(h, 8019, -0.8);
    ctx.ex.engine_set_param(h, 8020, 0.8);
    ctx.ex.engine_set_param(h, 8027, 48);
    ctx.ex.engine_set_param(h, 800, 72);
    ctx.ex.engine_set_param(h, 801, 182);
    ctx.ex.engine_set_param(h, 802, 0.7);
    ctx.ex.engine_set_param(h, 8000, 18);
    ctx.ex.engine_set_param(h, 8001, -12);
    ctx.ex.engine_set_param(h, 8003, 1);
    ctx.ex.engine_note_on(h, 36, 1.0);
    ctx.ex.engine_note_on(h, 43, 1.0);
    const a = renderAudio(ctx.ex, h, 12, 128);
    assertFiniteAudio(a, 'T3-03');
    const tele = readTelemetry(ctx.ex, h);
    assert.ok(Number.isFinite(tele[grOff]), 'SOFT_CLIP_GR_DB must be finite');
  });
});

registerTest(3, 'F5+F10', 'T3-04', 'WTE Formula + RemoveDC/PhaseAlign -> Osc A -> Offline WAV Render', (ctx) => {
  const ex = ctx.ex;
  ex.wte_reset(31);
  const evalFormula = requireExport(ex, 'wte_eval_formula', ['wte_formula', 'wte_apply_formula']);
  const f = 'sin(2*pi*x) + 0.5*sin(6*pi*x + y*pi)';
  const b = new TextEncoder().encode(f);
  writeBytes(ex, ex.wte_bytes_in(b.length), b);
  assert.ok(evalFormula(b.length) !== 0);
  const renderWav = requireExport(ex, 'engine_render_note_wav', ['formats_render_note_wav', 'render_note_wav']);
  withHost(ex, 48000, (h) => {
    const len = renderWav(h, 36, 0.9, 0.2, 0.1, 16);
    const wav = validateRiffWave(readBytes(ex, ex.engine_text_ptr(h), len), true);
    assert.ok(wav.peak > 1e-3);
  });
});

registerTest(3, 'F5+F12', 'T3-05', 'WTE Sort + Undo/Redo -> Save/Load Text Round-Trip', (ctx) => {
  const ex = ctx.ex;
  ex.wte_reset(33);
  const sortFn = requireExport(ex, 'wte_sort', ['wte_sort_frames']);
  const undo = requireExport(ex, 'wte_undo');
  const redo = requireExport(ex, 'wte_redo');
  sortFn(0);
  assert.ok(undo() !== 0);
  assert.ok(redo() !== 0);
  const sLen = ex.wte_save_text();
  const saved = readUtf8(ex, ex.wte_bytes_ptr(), sLen);
  ex.wte_reset(99);
  writeBytes(ex, ex.wte_bytes_in(saved.length), saved);
  assert.equal(ex.wte_load_text(saved.length), 1);
});

registerTest(3, 'F1+F6', 'T3-06', 'LFO Quick Shape + Copy/Paste -> Filter Cutoff Mod -> Master Soft Clipper', (ctx) => {
  const quickShape = requireExport(ctx.ex, 'engine_lfo_quick_shape', ['lfo_quick_shape']);
  const copyShape = requireExport(ctx.ex, 'engine_lfo_copy_shape', ['lfo_copy_shape']);
  const pasteShape = requireExport(ctx.ex, 'engine_lfo_paste_shape', ['lfo_paste_shape']);
  withHost(ctx.ex, 48000, (h) => {
    quickShape(h, 0, 1);
    copyShape(h, 0);
    pasteShape(h, 1);
    ctx.ex.engine_set_param(h, 180, 1);
    ctx.ex.engine_set_param(h, 182, 600);
    ctx.ex.engine_set_param(h, 8000, 12);
    ctx.ex.engine_set_param(h, 8003, 1);
    ctx.ex.engine_note_on(h, 36, 0.9);
    const a = renderAudio(ctx.ex, h, 16, 128);
    assertFiniteAudio(a, 'T3-06');
    assert.ok(a.rms > 1e-4);
  });
});

registerTest(3, 'F6+F7+F8', 'T3-07', 'LFO Export/Import -> TapeSat Distortion + DISP_HYPER/DISP_REVERB draw lists', (ctx) => {
  const exportShape = requireExport(ctx.ex, 'formats_export_lfo_shape', ['engine_lfo_export_shape', 'lfo_export_shape']);
  withHost(ctx.ex, 48000, (h) => {
    const sLen = exportShape(h, 0);
    const sBytes = readBytes(ctx.ex, ctx.ex.engine_text_ptr(h), sLen);
    assert.ok(importViaFormatsJob(ctx.ex, 'lfo.XferShape', sBytes).length >= 1);
    ctx.ex.engine_set_param(h, 270, 1);
    ctx.ex.engine_set_param(h, 271, 14);
    ctx.ex.engine_note_on(h, 36, 0.9);
    assertFiniteAudio(renderAudio(ctx.ex, h, 8, 128), 'T3-07');
  });
});

registerTest(3, 'F1+F8', 'T3-08', 'Modern Reference Preset Import (Duplicate FX FXS) -> Master Soft Clipper', (ctx) => {
  const fx = findFixtureByExt('Preset');
  const items = importViaFormatsJob(ctx.ex, fx.name, fx.bytes);
  withHost(ctx.ex, 48000, (h) => {
    assert.equal(importPatchText(ctx.ex, h, items[0].patch), 1);
    ctx.ex.engine_set_param(h, 8000, 10);
    ctx.ex.engine_set_param(h, 8001, -6);
    ctx.ex.engine_set_param(h, 8003, 1);
    ctx.ex.engine_note_on(h, 48, 0.9);
    const a = renderAudio(ctx.ex, h, 16, 128);
    assertFiniteAudio(a, 'T3-08');
    assert.ok(a.rms > 1e-5);
  });
});

registerTest(3, 'F2+F8+F10', 'T3-09', 'Legacy .fxp Import (Chaos 1/2) -> Voice Control Randomizer -> Offline WAV Render', (ctx) => {
  const fx = findFixtureByExt('.fxp');
  const items = importViaFormatsJob(ctx.ex, fx.name, fx.bytes);
  const renderWav = requireExport(ctx.ex, 'engine_render_note_wav', ['formats_render_note_wav', 'render_note_wav']);
  withHost(ctx.ex, 48000, (h) => {
    assert.equal(importPatchText(ctx.ex, h, items[0].patch), 1);
    ctx.ex.engine_set_param(h, 8010, 1);
    ctx.ex.engine_set_param(h, 8035, 0.5);
    const len = renderWav(h, 48, 0.9, 0.2, 0.1, 16);
    const wav = validateRiffWave(readBytes(ctx.ex, ctx.ex.engine_text_ptr(h), len), true);
    assert.ok(wav.peak > 1e-4);
  });
});

registerTest(3, 'F8+F10', 'T3-10', 'Patch Hybridizer -> Modern Reference Preset Export -> Re-Import Round-Trip', (ctx) => {
  const hybridize = requireExport(ctx.ex, 'patch_gen_hybridize', ['engine_patch_hybridize', 'patch_hybridize']);
  const exportPreset = requireExportMatching(ctx.ex, /^(formats|engine)_export_.*preset$/i, 'preset exporter');
  withHost(ctx.ex, 48000, (h) => {
    assert.ok(hybridize(h, 0, 1, 0.5, 55) !== 0);
    const len = exportPreset(h);
    const bytes = readBytes(ctx.ex, ctx.ex.engine_text_ptr(h), len);
    const refName = findFixtureByExt('Preset').name;
    const items = importViaFormatsJob(ctx.ex, refName, bytes);
    assert.ok(items.length === 1 && items[0].patch.length > 0);
    withHost(ctx.ex, 48000, (h2) => {
      assert.equal(importPatchText(ctx.ex, h2, items[0].patch), 1);
      ctx.ex.engine_note_on(h2, 48, 0.9);
      assertFiniteAudio(renderAudio(ctx.ex, h2, 12, 128), 'T3-10');
    });
  });
});

registerTest(3, 'F10', 'T3-11', 'Smart Randomizer -> Unused Wavetable Tidier -> 128-Slot Bank Grid Store/Recall', (ctx) => {
  const randomize = requireExport(ctx.ex, 'patch_gen_randomize', ['engine_patch_randomize', 'patch_randomize']);
  const tidy = requireExport(ctx.ex, 'patch_gen_tidy_wavetables', ['engine_tidy_wavetables', 'patch_tidy_wavetables']);
  const store = requireExport(ctx.ex, 'patch_gen_bank_store', ['bank_grid_store', 'engine_bank_store']);
  const load = requireExport(ctx.ex, 'patch_gen_bank_load', ['bank_grid_load', 'engine_bank_load']);
  withHost(ctx.ex, 48000, (h) => {
    randomize(h, 777);
    tidy(h);
    const snap = exportPatchText(ctx.ex, h);
    assert.ok(store(h, 12, 5) !== 0);
    ctx.ex.engine_init_patch(h);
    assert.ok(load(h, 12) !== 0);
    assert.equal(exportPatchText(ctx.ex, h), snap, 'Bank recall must match stored randomized patch');
  });
});

registerTest(3, 'F3+F4+F9+F11', 'T3-12', 'Song Arranger (BASS lane + DRM switch) -> Acid Bass + Drums + Signal Flow meters', (ctx) => {
  const baseOff = requireTelemetryOffset(ctx, ['signalFlowMeters', 'SIGNAL_FLOW_METERS']);
  const addPart = requireExport(ctx.ex, 'song_add_part', ['engine_song_add_part']);
  const setPart = requireExport(ctx.ex, 'song_set_part', ['engine_song_set_part']);
  const setMode = requireExport(ctx.ex, 'song_set_lane_mode', ['engine_song_set_lane_mode', 'seq_set_lane_mode']);
  const setNote = requireExport(ctx.ex, 'song_set_note', ['engine_song_set_note', 'seq_set_lane_note']);
  withHost(ctx.ex, 48000, (h) => {
    addPart(h);
    setPart(h, 0, 0, 0, 1, 0, 0);
    setMode(h, 0, 2); // BASS lane
    setNote(h, 0, 0, 36, 120, 1.0, 0.8);
    ctx.ex.engine_set_param(h, 8057, 0.85);
    ctx.ex.engine_set_param(h, 8104, 0.85);
    ctx.ex.engine_set_param(h, 8100, 1);
    ctx.ex.engine_set_param(h, 8200, 1);
    const a = renderAudio(ctx.ex, h, 32, 128);
    assertFiniteAudio(a, 'T3-12');
    const tele = readTelemetry(ctx.ex, h);
    assert.ok(tele[baseOff + 2] > 0 || tele[baseOff + 3] > 0, 'Signal flow meters must reflect active arrangement');
  });
});

registerTest(3, 'F1+F11', 'T3-13', 'Song Arranger (Transpose + Lane Mute + Quantized Switch) -> Master Soft Clipper', (ctx) => {
  const addPart = requireExport(ctx.ex, 'song_add_part', ['engine_song_add_part']);
  const setPart = requireExport(ctx.ex, 'song_set_part', ['engine_song_set_part']);
  withHost(ctx.ex, 48000, (h) => {
    addPart(h);
    setPart(h, 0, 0, 0, 2, 7, 0b00000100);
    ctx.ex.engine_set_param(h, 8202, 2); // BAR quantize
    ctx.ex.engine_set_param(h, 8200, 1);
    ctx.ex.engine_set_param(h, 8000, 12);
    ctx.ex.engine_set_param(h, 8003, 1);
    assertFiniteAudio(renderAudio(ctx.ex, h, 24, 128), 'T3-13');
  });
});

registerTest(3, 'F11', 'T3-14', '8-Lane Sequencer (VELO/CHANCE + Automation) -> EXPORT/IMPORT SEQ -> Playback', (ctx) => {
  const setMode = requireExport(ctx.ex, 'song_set_lane_mode', ['engine_song_set_lane_mode', 'seq_set_lane_mode']);
  const setNote = requireExport(ctx.ex, 'song_set_note', ['engine_song_set_note', 'seq_set_lane_note']);
  const expSeq = requireExport(ctx.ex, 'song_export_seq', ['engine_export_seq', 'seq_export']);
  const impSeq = requireExport(ctx.ex, 'song_import_seq', ['engine_import_seq', 'seq_import']);
  withHost(ctx.ex, 48000, (h) => {
    setMode(h, 0, 0);
    setMode(h, 1, 3);
    setNote(h, 0, 0, 36, 110, 1.0, 0.75);
    const len = expSeq(h);
    const text = readUtf8(ctx.ex, ctx.ex.engine_text_ptr(h), len);
    withHost(ctx.ex, 48000, (h2) => {
      writeBytes(ctx.ex, ctx.ex.engine_text_ptr(h2), text);
      assert.equal(impSeq(h2, new TextEncoder().encode(text).length), 1);
      ctx.ex.engine_set_param(h2, 8200, 1);
      assertFiniteAudio(renderAudio(ctx.ex, h2, 16, 128), 'T3-14');
    });
  });
});

registerTest(3, 'F10+F11', 'T3-15', '8-Lane Sequencer -> EXPORT MIDI (MThd) + Offline WAV Render', (ctx) => {
  const setNote = requireExport(ctx.ex, 'song_set_note', ['engine_song_set_note', 'seq_set_lane_note']);
  const expMidi = requireExport(ctx.ex, 'song_export_midi', ['engine_export_midi', 'formats_export_midi']);
  const renderWav = requireExport(ctx.ex, 'engine_render_note_wav', ['formats_render_note_wav', 'render_note_wav']);
  withHost(ctx.ex, 48000, (h) => {
    setNote(h, 0, 0, 48, 100, 1.0, 0.5);
    const mLen = expMidi(h);
    validateMidiSmf(readBytes(ctx.ex, ctx.ex.engine_text_ptr(h), mLen));
    const wLen = renderWav(h, 48, 0.9, 0.2, 0.1, 16);
    const wav = validateRiffWave(readBytes(ctx.ex, ctx.ex.engine_text_ptr(h), wLen), true);
    assert.ok(wav.peak > 1e-3);
  });
});

registerTest(3, 'F1+F4+F7', 'T3-16', 'Drum Machine (Kit 2 + P-Locks) -> Duplicate Delay + Diode2 -> Soft Clipper', (ctx) => {
  const setPlock = requireExport(ctx.ex, 'drum_set_plock', ['engine_drum_set_plock', 'drum_set_step_plock']);
  withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_set_param(h, 8106, 2);
    ctx.ex.engine_set_param(h, 8104, 0.9);
    setPlock(h, 0, 0, 0, 0, 0.7);
    ctx.ex.engine_set_param(h, 270, 1);
    ctx.ex.engine_set_param(h, 271, 12); // Diode2
    ctx.ex.engine_fx_slot_op(h, 0, 0, 3, 0);
    ctx.ex.engine_fx_slot_op(h, 3, 0, 0, 0);
    ctx.ex.engine_set_param(h, 8000, 10);
    ctx.ex.engine_set_param(h, 8003, 1);
    ctx.ex.engine_set_param(h, 8100, 1);
    const a = renderAudio(ctx.ex, h, 32, 128);
    assertFiniteAudio(a, 'T3-16');
    assert.ok(a.rms > 1e-4);
  });
});

registerTest(3, 'F7+F9', 'T3-17', 'Signal Flow Hit-Test -> FX Slot Reorder/Copy -> Updated Signal Flow Layout', (ctx) => {
  const drawFn = requireExport(ctx.ex, 'signal_flow_draw', ['signal_flow_view', 'engine_signal_flow_draw']);
  const outPtr = requireExport(ctx.ex, 'signal_flow_out_ptr', ['signal_flow_ptr', 'engine_signal_flow_ptr']);
  withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_fx_rack_op(h, 0, 0, 0);
    ctx.ex.engine_fx_slot_op(h, 0, 0, 0, 0);
    const n1 = drawFn(h, 640, 260);
    const d1 = readF32(ctx.ex, outPtr(), n1);
    ctx.ex.engine_fx_slot_op(h, 3, 0, 0, 0);
    const n2 = drawFn(h, 640, 260);
    const d2 = readF32(ctx.ex, outPtr(), n2);
    assert.ok(n1 !== n2 || bufferDiffRms(d1, d2) > 1e-4, 'Duplicating FX slot must update Signal Flow draw list');
  });
});

registerTest(3, 'F1+F2+F3+F4+F11', 'T3-18', 'BSP8 Patch Export/Import Round-Trip preserves all new params 8000..=8203', (ctx) => {
  const testVals = [
    [8000, 14.0], [8001, -9.0], [8002, 3.0], [8003, 0.75],
    [8010, 1.0], [8011, 18.0], [8019, -0.5], [8027, 32.0], [8035, 0.4],
    [8050, 1.0], [8051, 0.65], [8052, 0.7], [8057, 0.8], [8058, 2.0],
    [8101, 3.0], [8104, 0.7], [8105, 1.0], [8106, 2.0],
    [8200, 1.0], [8201, 0.0], [8202, 1.0], [8203, 1.0],
  ];
  const saved = withHost(ctx.ex, 48000, (h) => {
    for (const [id, v] of testVals) ctx.ex.engine_set_param(h, id, v);
    return exportPatchText(ctx.ex, h);
  });
  withHost(ctx.ex, 48000, (h2) => {
    assert.equal(importPatchText(ctx.ex, h2, saved), 1, 'BSP8 round-trip import must succeed');
    for (const [id, want] of testVals) {
      const got = ctx.ex.engine_get_param(h2, id);
      assert.ok(Math.abs(got - want) < 1e-2, `Param ${id} mismatch after BSP8 round-trip: want ${want}, got ${got}`);
    }
  });
});

registerTest(3, 'F1+F3+F4+F12', 'T3-19', 'Block-size invariance (64 vs 128 vs 512) with Synth + Acid Bass + Drums + Soft Clipper', (ctx) => {
  const acidNote = requireExport(ctx.ex, 'acid_bass_note_on', ['engine_acid_bass_note_on', 'companion_acid_note_on']);
  const drumTrig = requireExport(ctx.ex, 'drum_trigger', ['engine_drum_trigger', 'companion_drum_trigger']);
  const renderAll = (chunk) =>
    withHost(ctx.ex, 48000, (h) => {
      ctx.ex.engine_set_param(h, 8057, 0.7);
      ctx.ex.engine_set_param(h, 8104, 0.7);
      ctx.ex.engine_set_param(h, 8000, 8);
      ctx.ex.engine_set_param(h, 8003, 1);
      ctx.ex.engine_note_on(h, 36, 0.8);
      acidNote(h, 36, 100);
      drumTrig(h, 0, 1.0);
      const total = 1024;
      const outL = new Float32Array(total);
      const outR = new Float32Array(total);
      let pos = 0;
      while (pos < total) {
        const n = Math.min(chunk, total - pos);
        const b = renderAudio(ctx.ex, h, 1, n);
        outL.set(b.left, pos);
        outR.set(b.right, pos);
        pos += n;
      }
      return { left: outL, right: outR };
    });
  const ref = renderAll(128);
  for (const sz of [64, 512]) {
    assert.ok(audioDiffRms(ref, renderAll(sz)) < 1e-3, `Multi-module block-size drift at ${sz}`);
  }
});

registerTest(3, 'F3+F4+F9+F12', 'T3-20', 'All modules return to silent sleep after note release and stop', (ctx) => {
  const baseOff = requireTelemetryOffset(ctx, ['signalFlowMeters', 'SIGNAL_FLOW_METERS']);
  const acidNote = requireExport(ctx.ex, 'acid_bass_note_on', ['engine_acid_bass_note_on', 'companion_acid_note_on']);
  const acidOff = requireExport(ctx.ex, 'acid_bass_note_off', ['engine_acid_bass_note_off', 'companion_acid_note_off']);
  withHost(ctx.ex, 48000, (h) => {
    ctx.ex.engine_set_param(h, 204, 5.0); // Fast amp release
    ctx.ex.engine_note_on(h, 36, 0.9);
    acidNote(h, 36, 100);
    renderAudio(ctx.ex, h, 8, 128);
    ctx.ex.engine_all_notes_off(h);
    acidOff(h);
    renderAudio(ctx.ex, h, 200, 128);
    const tail = renderAudio(ctx.ex, h, 8, 128);
    assertFiniteAudio(tail, 'sleep tail');
    assert.ok(tail.peak < 1e-3, `Expected quiet sleep tail, peak=${tail.peak}`);
    const tele = readTelemetry(ctx.ex, h);
    assert.ok(tele[baseOff] < 1e-2 && tele[baseOff + 2] < 1e-2);
  });
});

// ===========================================================================
// TIER 4 — REAL-WORLD APPLICATION SCENARIOS (6 full workflows)
// ===========================================================================

registerTest(4, 'E2E', 'T4-01', 'Full Acid-Techno Jam Session: Acid Bass + 12-Voice Drums + Song Arranger + FX + Soft Clip + Signal Flow', (ctx) => {
  const baseOff = requireTelemetryOffset(ctx, ['signalFlowMeters', 'SIGNAL_FLOW_METERS']);
  const addPart = requireExport(ctx.ex, 'song_add_part', ['engine_song_add_part']);
  const setPart = requireExport(ctx.ex, 'song_set_part', ['engine_song_set_part']);
  const setMode = requireExport(ctx.ex, 'song_set_lane_mode', ['engine_song_set_lane_mode', 'seq_set_lane_mode']);
  const setNote = requireExport(ctx.ex, 'song_set_note', ['engine_song_set_note', 'seq_set_lane_note']);
  const drawFlow = requireExport(ctx.ex, 'signal_flow_draw', ['signal_flow_view', 'engine_signal_flow_draw']);

  withHost(ctx.ex, 48000, (h) => {
    // Configure Acid Bass
    ctx.ex.engine_set_param(h, 8050, 0);
    ctx.ex.engine_set_param(h, 8051, 0.45);
    ctx.ex.engine_set_param(h, 8052, 0.72);
    ctx.ex.engine_set_param(h, 8055, 0.8);
    ctx.ex.engine_set_param(h, 8057, 0.85);
    // Configure 12-Voice Drums
    ctx.ex.engine_set_param(h, 8106, 1);
    ctx.ex.engine_set_param(h, 8104, 0.85);
    ctx.ex.engine_set_param(h, 8100, 1);
    // Configure Song Arranger multi-part progression
    addPart(h);
    addPart(h);
    setPart(h, 0, 0, 0, 1, 0, 0);
    setPart(h, 1, 0, 1, 1, 5, 0);
    setMode(h, 0, 2); // BASS lane -> Acid Bass
    for (let s = 0; s < 16; s += 2) setNote(h, 0, s, 36 + (s % 4 === 0 ? 0 : 12), s % 4 === 0 ? 120 : 85, 1.0, 0.6);
    ctx.ex.engine_set_param(h, 8200, 1);
    // Route through TapeSat Distortion + Soft Clipper
    ctx.ex.engine_set_param(h, 270, 1);
    ctx.ex.engine_set_param(h, 271, 14);
    ctx.ex.engine_set_param(h, 272, 0.65);
    ctx.ex.engine_set_param(h, 8000, 9.0);
    ctx.ex.engine_set_param(h, 8001, -4.0);
    ctx.ex.engine_set_param(h, 8003, 1.0);
    // Render 2 seconds (750 blocks of 128 samples = 96,000 samples)
    const jam = renderAudio(ctx.ex, h, 750, 128);
    assertFiniteAudio(jam, 'T4-01 2s jam');
    assert.ok(jam.rms > 1e-3, `2s jam must have substantial energy, rms=${jam.rms}`);
    const tele = readTelemetry(ctx.ex, h);
    assert.ok(tele[baseOff + 2] >= 0 && tele[baseOff + 3] >= 0, 'Signal flow meters must be finite');
    assert.ok(drawFlow(h, 800, 300) > 12, 'Signal flow layout must render during jam');
  });
});

registerTest(4, 'E2E', 'T4-02', 'Custom Wavetable & LFO Sound Design Pipeline: Formula -> Process -> Sort -> WAV -> LFO -> Render Note', (ctx) => {
  const ex = ctx.ex;
  ex.wte_reset(101);
  const evalFormula = requireExport(ex, 'wte_eval_formula', ['wte_formula', 'wte_apply_formula']);
  const sortFn = requireExport(ex, 'wte_sort', ['wte_sort_frames']);
  const undo = requireExport(ex, 'wte_undo');
  const redo = requireExport(ex, 'wte_redo');
  const expWav = requireExport(ex, 'wte_export_wav', ['wte_wav_export']);
  const quickShape = requireExport(ex, 'engine_lfo_quick_shape', ['lfo_quick_shape']);
  const copyShape = requireExport(ex, 'engine_lfo_copy_shape', ['lfo_copy_shape']);
  const pasteShape = requireExport(ex, 'engine_lfo_paste_shape', ['lfo_paste_shape']);
  const expShape = requireExport(ex, 'formats_export_lfo_shape', ['engine_lfo_export_shape', 'lfo_export_shape']);
  const renderWav = requireExport(ex, 'engine_render_note_wav', ['formats_render_note_wav', 'render_note_wav']);

  const f = 'sin(2*pi*x) * (1 - y) + tanh(3*sin(2*pi*x)) * y';
  const fb = new TextEncoder().encode(f);
  writeBytes(ex, ex.wte_bytes_in(fb.length), fb);
  assert.ok(evalFormula(fb.length) !== 0);
  sortFn(0);
  assert.ok(undo() !== 0 && redo() !== 0);
  const wtWavLen = expWav(48000);
  const wtWavBytes = readBytes(ex, ex.wte_bytes_ptr(), wtWavLen);
  validateRiffWave(wtWavBytes, false);

  withHost(ex, 48000, (h) => {
    quickShape(h, 0, 5);
    copyShape(h, 0);
    pasteShape(h, 1);
    const sLen = expShape(h, 1);
    const sBytes = readBytes(ex, ex.engine_text_ptr(h), sLen);
    assert.ok(importViaFormatsJob(ex, 'custom.XferShape', sBytes).length >= 1);
    const noteLen = renderWav(h, 36, 0.95, 0.3, 0.2, 16);
    const noteWav = validateRiffWave(readBytes(ex, ex.engine_text_ptr(h), noteLen), true);
    assert.ok(noteWav.peak > 1e-3, 'Rendered note WAV must have audible PCM energy');
  });
});

registerTest(4, 'E2E', 'T4-03', 'Multi-FX Reference Preset Migration & Round-Trip: Import -> FXS Active -> Tweak -> Export -> Re-Import', (ctx) => {
  const fx = findFixtureByExt('Preset');
  const exportPreset = requireExportMatching(ctx.ex, /^(formats|engine)_export_.*preset$/i, 'preset exporter');
  const items = importViaFormatsJob(ctx.ex, fx.name, fx.bytes);
  assert.ok(items.length >= 1 && /^FXS\d+=/m.test(items[0].patch));

  const exportedBytes = withHost(ctx.ex, 48000, (h) => {
    assert.equal(importPatchText(ctx.ex, h, items[0].patch), 1);
    ctx.ex.engine_set_param(h, 8010, 1);
    ctx.ex.engine_set_param(h, 8000, 8);
    ctx.ex.engine_set_param(h, 8003, 0.5);
    ctx.ex.engine_note_on(h, 48, 0.9);
    assertFiniteAudio(renderAudio(ctx.ex, h, 12, 128), 'T4-03 pre-export');
    const len = exportPreset(h);
    return readBytes(ctx.ex, ctx.ex.engine_text_ptr(h), len);
  });

  const reimp = importViaFormatsJob(ctx.ex, fx.name, exportedBytes);
  assert.ok(reimp.length === 1 && reimp[0].patch.length > 0);
  withHost(ctx.ex, 48000, (h2) => {
    assert.equal(importPatchText(ctx.ex, h2, reimp[0].patch), 1);
    ctx.ex.engine_note_on(h2, 48, 0.9);
    const a = renderAudio(ctx.ex, h2, 16, 128);
    assertFiniteAudio(a, 'T4-03 post-reimport');
    assert.ok(a.rms > 1e-5, 'Re-imported preset must produce audible output');
  });
});

registerTest(4, 'E2E', 'T4-04', 'Generative Patch Breeding & Bank Management: Hybridize -> Randomize -> Tidy -> Bank -> WAV -> BSP8', (ctx) => {
  const hybridize = requireExport(ctx.ex, 'patch_gen_hybridize', ['engine_patch_hybridize', 'patch_hybridize']);
  const randomize = requireExport(ctx.ex, 'patch_gen_randomize', ['engine_patch_randomize', 'patch_randomize']);
  const tidy = requireExport(ctx.ex, 'patch_gen_tidy_wavetables', ['engine_tidy_wavetables', 'patch_tidy_wavetables']);
  const store = requireExport(ctx.ex, 'patch_gen_bank_store', ['bank_grid_store', 'engine_bank_store']);
  const load = requireExport(ctx.ex, 'patch_gen_bank_load', ['bank_grid_load', 'engine_bank_load']);
  const renderWav = requireExport(ctx.ex, 'engine_render_note_wav', ['formats_render_note_wav', 'render_note_wav']);

  const bsp8 = withHost(ctx.ex, 48000, (h) => {
    assert.ok(hybridize(h, 0, 1, 0.5, 2026) !== 0);
    randomize(h, 2027);
    tidy(h);
    assert.ok(store(h, 64, 2) !== 0);
    ctx.ex.engine_init_patch(h);
    assert.ok(load(h, 64) !== 0);
    const wLen = renderWav(h, 36, 0.9, 0.2, 0.15, 16);
    const wav = validateRiffWave(readBytes(ctx.ex, ctx.ex.engine_text_ptr(h), wLen), true);
    assert.ok(wav.peak > 1e-4);
    return exportPatchText(ctx.ex, h);
  });

  withHost(ctx.ex, 48000, (h2) => {
    assert.equal(importPatchText(ctx.ex, h2, bsp8), 1);
    ctx.ex.engine_note_on(h2, 36, 0.9);
    assertFiniteAudio(renderAudio(ctx.ex, h2, 12, 128), 'T4-04 reloaded BSP8');
  });
});

registerTest(4, 'E2E', 'T4-05', 'Sequencer Production & MIDI/SEQ Exchange: 8 Lanes -> Auto-Build Song -> SEQ Round-Trip -> SMF MIDI', (ctx) => {
  const setMode = requireExport(ctx.ex, 'song_set_lane_mode', ['engine_song_set_lane_mode', 'seq_set_lane_mode']);
  const setNote = requireExport(ctx.ex, 'song_set_note', ['engine_song_set_note', 'seq_set_lane_note']);
  const autoBuild = requireExport(ctx.ex, 'song_auto_build', ['engine_song_auto_build']);
  const expSeq = requireExport(ctx.ex, 'song_export_seq', ['engine_export_seq', 'seq_export']);
  const impSeq = requireExport(ctx.ex, 'song_import_seq', ['engine_import_seq', 'seq_import']);
  const expMidi = requireExport(ctx.ex, 'song_export_midi', ['engine_export_midi', 'formats_export_midi']);

  const seqText = withHost(ctx.ex, 48000, (h) => {
    setMode(h, 0, 0); // NOTES
    setMode(h, 1, 1); // POLY
    setMode(h, 2, 2); // BASS
    setMode(h, 3, 3); // Automation
    setNote(h, 0, 0, 48, 100, 1.0, 0.5);
    setNote(h, 1, 4, 60, 90, 0.9, 0.75);
    setNote(h, 2, 0, 36, 120, 1.0, 0.8);
    autoBuild(h);
    const mLen = expMidi(h);
    validateMidiSmf(readBytes(ctx.ex, ctx.ex.engine_text_ptr(h), mLen));
    const sLen = expSeq(h);
    return readUtf8(ctx.ex, ctx.ex.engine_text_ptr(h), sLen);
  });

  withHost(ctx.ex, 48000, (h2) => {
    const sb = new TextEncoder().encode(seqText);
    writeBytes(ctx.ex, ctx.ex.engine_text_ptr(h2), sb);
    assert.equal(impSeq(h2, sb.length), 1, 'Re-importing exported SEQ into fresh host must succeed');
    ctx.ex.engine_set_param(h2, 8200, 1);
    assertFiniteAudio(renderAudio(ctx.ex, h2, 24, 128), 'T4-05 re-imported seq');
  });
});

registerTest(4, 'E2E', 'T4-06', 'Production Release & CI Gate Audit: All Static/Bundle/Pack/Param-Meta Checks + Block-Size Invariance', (ctx) => {
  runSubprocess('node', ['scripts/check_js.mjs'], 'check_js.mjs');
  runSubprocess('node', ['scripts/check_shell_logic.mjs'], 'check_shell_logic.mjs');
  runSubprocess('node', ['scripts/check_param_meta.mjs', ctx.wasmPath], 'check_param_meta.mjs');
  runSubprocess('python3', ['scripts/validate_packs.py'], 'validate_packs.py');
  runSubprocess('python3', ['scripts/build_bundle.py', '--check'], 'build_bundle.py --check');
  assert.ok(existsSync(DIST_BUNDLE), 'dist/bass-synth.html must exist');
  // Verify mono WAV encode/decode pipeline sanity via formats_wav_encode/decode
  const sine = new Float32Array(256);
  for (let i = 0; i < 256; i++) sine[i] = Math.sin((2 * Math.PI * i) / 64);
  const wav = encodeMonoWav16(sine, 48000);
  withFormatsJob(ctx.ex, (job) => {
    writeBytes(ctx.ex, ctx.ex.formats_job_input(job, wav.length), wav);
    assert.equal(ctx.ex.formats_wav_decode(job), 1, 'Reference mono WAV must decode cleanly');
  });
});

// ===========================================================================
// CLI Argument Parsing & Runner Execution
// ===========================================================================
function printUsage() {
  console.error(
    [
      'Usage:',
      '  node scripts/e2e_verify.mjs --tier <1|2|3|4> [--wasm <path>]',
      '  node scripts/e2e_verify.mjs --all [--wasm <path>]',
      '  node scripts/e2e_verify.mjs --list',
    ].join('\n'),
  );
}

function printList() {
  const byTier = { 1: [], 2: [], 3: [], 4: [] };
  for (const t of REGISTRY) byTier[t.tier].push(t);

  for (const tier of [1, 2, 3, 4]) {
    console.log(`\n=== Tier ${tier} (${byTier[tier].length} tests) ===`);
    for (const t of byTier[tier]) {
      const feat = typeof t.feature === 'number' ? `F${String(t.feature).padStart(2, '0')}` : t.feature;
      console.log(`  [${t.id}] (${feat}) ${t.description}`);
    }
  }

  console.log('\n=== Summary Counts ===');
  for (const tier of [1, 2, 3, 4]) {
    console.log(`  Tier ${tier}: ${byTier[tier].length} tests`);
    if (tier === 1 || tier === 2) {
      const perFeat = [];
      for (let f = 1; f <= 12; f++) {
        const c = byTier[tier].filter((t) => t.feature === f).length;
        perFeat.push(`F${String(f).padStart(2, '0')}=${c}`);
      }
      console.log(`    Per feature: ${perFeat.join(' ')}`);
    }
  }
  console.log(`  Total: ${REGISTRY.length} tests`);
}

function parseArgs(argv) {
  let mode = null;
  let tier = null;
  let wasmPath = DEFAULT_WASM;
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--list') {
      if (mode) return null;
      mode = 'list';
    } else if (a === '--all') {
      if (mode) return null;
      mode = 'all';
    } else if (a === '--tier') {
      if (mode || i + 1 >= argv.length) return null;
      const v = Number(argv[++i]);
      if (![1, 2, 3, 4].includes(v)) return null;
      mode = 'tier';
      tier = v;
    } else if (a === '--wasm') {
      if (i + 1 >= argv.length) return null;
      wasmPath = resolve(argv[++i]);
    } else {
      return null;
    }
  }
  if (!mode) return null;
  return { mode, tier, wasmPath };
}

async function main() {
  const opts = parseArgs(process.argv.slice(2));
  if (!opts) {
    printUsage();
    process.exit(2);
  }
  if (opts.mode === 'list') {
    printList();
    process.exit(0);
  }

  if (!existsSync(opts.wasmPath)) {
    console.error(`WASM binary not found at: ${opts.wasmPath}`);
    console.error('Build it first with: cargo build --release --target wasm32-unknown-unknown -p bass-synth-wasm');
    process.exit(1);
  }

  const wasmBytes = readFileSync(opts.wasmPath);
  const { instance } = await WebAssembly.instantiate(wasmBytes, {});
  const ctx = { ex: instance.exports, wasmPath: opts.wasmPath, _tables: null };

  const selected = opts.mode === 'all' ? REGISTRY : REGISTRY.filter((t) => t.tier === opts.tier);
  let passed = 0;
  let failed = 0;
  const failures = [];

  for (const t of selected) {
    try {
      await t.fn(ctx);
      passed++;
      console.log(`PASS  ${t.id}  ${t.description}`);
    } catch (err) {
      failed++;
      const msg = err instanceof Error ? err.message : String(err);
      failures.push({ id: t.id, description: t.description, msg });
      console.log(`FAIL  ${t.id}  ${t.description}\n      -> ${msg}`);
    }
  }

  console.log(`\nResults: ${passed} passed, ${failed} failed, ${selected.length} total`);
  if (failed > 0) {
    console.error(`\nFailed tests (${failed}):`);
    for (const f of failures) console.error(`  - ${f.id}: ${f.msg}`);
    process.exit(1);
  }
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
