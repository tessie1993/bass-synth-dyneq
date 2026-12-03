// Older reference preset (parameter blob + embedded tables) -> the parameter tree ref-preset-map.js
// reads, then the parts that tree cannot express (matrix, FX order) written straight to our ids.
// Offsets and value laws were worked out from saved files; anything not decoded is reported.

import { mapRefPreset, refReportKey } from './ref-preset-map.js';
import { isModDest } from './params.js';

const V1 = {
  params: 0x3460,
  count: 248,
  mtxLow: 0x20,
  mtxHigh: 0x5100,
  mtxStride: 0x28,
  tableA: 0x3c08,
  tableB: 0x3e08,
  noise: 0x4008,
  pathLen: 0x200,
  fxOrder: 0x3be0,
  macroNames: 0x4a60,
};

// Parameter indices inside the blob (normalised 0..1 floats).
const P = {
  master: 0, oscA: 1, oscB: 14,
  noiseLevel: 27, noisePan: 30, subLevel: 33, subPan: 34,
  env: [35, 51, 56], envCurve: 71, oscOn: 40, filter: 44, lfoRate: 61,
  fxOn: 154, mtxAmount: 180, toFilter: 212, filterOn: 216, macro: 217,
};
const OSC_OFS = { vol: 0, pan: 1, semi: 2, fine: 3, coarse: 4, unison: 5, detune: 6, blend: 7, warp: 8, octave: 9, pos: 10, randPhase: 11, phase: 12 };

// Indices this module turns into something; any other index holding a non-neutral value is reported.
const DECODED = new Set();
const markRange = (a, n) => { for (let i = 0; i < n; i++) DECODED.add(a + i); };
markRange(0, 1); markRange(1, 13); markRange(14, 13); markRange(27, 1); markRange(30, 1); markRange(33, 2);
markRange(35, 5); markRange(40, 4); markRange(44, 6); markRange(51, 10); markRange(61, 4); markRange(71, 9);
markRange(154, 10); markRange(180, 32); markRange(212, 9);

// Filter menu order assumed: the plain slopes first, then the dual (multi) types.
const V1_FILTER_KEYS = [
  'MgL6', 'MgL12', 'MgL18', 'MgL24', 'L6', 'L12', 'L18', 'L24', 'H6', 'H12', 'H18', 'H24',
  'B12', 'B24', 'P12', 'P24', 'N12', 'N24', 'LH12', 'LH12', 'LB12', 'LP12', 'LN12', 'HB12', 'HP12', 'HN12',
  'BP12x2', 'PP12', 'PN12', 'NN12', 'LBH12', 'LPH12', 'LNH12', 'BPN12', 'CombL6P', 'FlangeL6P', 'PhaseL6P',
  'CombH6P2', 'FlangeH6P', 'PhaseH6P', 'CombHL6P', 'FlangeHL6P', 'Phase48HL6P',
];

// Matrix source ids (assumed from how presets use them) -> ids of the newer format.
const V1_SOURCES = { 2: 2, 3: 3, 4: 4, 5: 6, 6: 7, 7: 8, 8: 9, 9: 16, 10: 17, 24: 25, 25: 26, 26: 27, 27: 28 };
const V2_TO_OURS = { 2: 1, 3: 2, 4: 3, 6: 4, 7: 5, 8: 6, 9: 7, 16: 12, 17: 13, 25: 8, 26: 9, 27: 10, 28: 11 };
const SRC_LABEL = { 2: 'ENV 1', 3: 'ENV 2', 4: 'ENV 3', 5: 'LFO 1', 6: 'LFO 2', 7: 'LFO 3', 8: 'LFO 4', 9: 'velocity', 10: 'note', 24: 'macro 1', 25: 'macro 2', 26: 'macro 3', 27: 'macro 4' };

const V1_OSC_ID = (o, k) => 100 + 20 * o + k;
const CUT_SCALE = Math.log2(22050 / 8.1758) / Math.log2(20000 / 20);
// Matrix destination (blob parameter index) -> [our id, amount scale, label].
const V1_DESTS = (() => {
  const t = {};
  [P.oscA, P.oscB].forEach((b, o) => {
    const n = o ? 'OSC B' : 'OSC A';
    t[b + OSC_OFS.vol] = [V1_OSC_ID(o, 18), 1, `${n} level`];
    t[b + OSC_OFS.pan] = [V1_OSC_ID(o, 17), 1, `${n} pan`];
    t[b + OSC_OFS.fine] = [V1_OSC_ID(o, 5), 1, `${n} fine`];
    t[b + OSC_OFS.coarse] = [V1_OSC_ID(o, 5), 64, `${n} coarse pitch (as fine tune)`];
    t[b + OSC_OFS.detune] = [V1_OSC_ID(o, 8), 1, `${n} detune`];
    t[b + OSC_OFS.blend] = [V1_OSC_ID(o, 9), 1, `${n} blend`];
    t[b + OSC_OFS.warp] = [V1_OSC_ID(o, 14), 1, `${n} warp`];
    t[b + OSC_OFS.pos] = [V1_OSC_ID(o, 6), 1, `${n} table position`];
  });
  t[P.noiseLevel] = [172, 1, 'NOISE level'];
  t[P.subLevel] = [163, 1, 'SUB level'];
  t[P.subPan] = [164, 1, 'SUB pan'];
  t[P.filter + 1] = [182, CUT_SCALE, 'FILTER cutoff'];
  t[P.filter + 2] = [183, 1, 'FILTER resonance'];
  t[P.filter + 3] = [184, 1, 'FILTER drive'];
  t[P.filter + 4] = [185, 1, 'FILTER var'];
  t[P.filter + 5] = [186, 1, 'FILTER mix'];
  for (let l = 0; l < 4; l++) t[P.lfoRate + l] = [233 + 10 * l, 1, `LFO ${l + 1} rate`];
  for (let m = 0; m < 4; m++) t[P.macro + m] = [10 + m, 1, `MACRO ${m + 1}`];
  return t;
})();

// Effect rack ids in the stored order list -> newer-format module keys.
const V1_FX = { 1: 'FXHyperD', 2: 'FXDistortion', 3: 'FXFlanger', 4: 'FXPhaser', 5: 'FXChorus', 6: 'FXDelay', 7: 'FXComp', 8: 'FXReverb', 9: 'FXEQ', 0: 'FXFilter' };
const V1_FX_ENABLE_ORDER = [1, 2, 3, 4, 5, 6, 7, 8, 9, 0];
const FACTORY_TABLE_DIRS = /^(Analog|Digital|Spectral|Vowel|Misc)$/i;

function cstr(b, o, max) {
  let s = '';
  for (let i = 0; i < max && o + i < b.length; i++) {
    const c = b[o + i];
    if (!c) break;
    s += c >= 32 && c < 127 ? String.fromCharCode(c) : '?';
  }
  return s;
}

function readParams(blob) {
  if (blob.length < V1.params + 4 * V1.count) throw new Error('Preset data is too short');
  const dv = new DataView(blob.buffer, blob.byteOffset, blob.byteLength);
  const out = new Float32Array(V1.count);
  for (let i = 0; i < V1.count; i++) {
    const v = dv.getFloat32(V1.params + 4 * i, true);
    out[i] = Number.isFinite(v) ? Math.max(0, Math.min(1, v)) : 0;
  }
  return out;
}

function readMatrix(blob, prm) {
  const dv = new DataView(blob.buffer, blob.byteOffset, blob.byteLength);
  const rows = [];
  for (let s = 0; s < 32; s++) {
    const m = (s < 16 ? V1.mtxLow : V1.mtxHigh) + V1.mtxStride * (s % 16);
    if (m + 8 > blob.length || blob[m] !== 0x80 || blob[m + 1] !== 0x80 || blob[m + 2] !== s || blob[m + 3] !== 0xff) continue;
    const src = dv.getUint16(m - 12, true);
    const aux = dv.getUint16(m - 10, true);
    const dest = dv.getUint16(m - 6, true);
    if (!src) continue;
    let amt = s < 16 ? prm[P.mtxAmount + 2 * s] * 2 - 1 : dv.getFloat32(m - 28, true);
    if (!Number.isFinite(amt)) amt = 0;
    rows.push({ slot: s, src, aux, dest, amount: Math.max(-1, Math.min(1, amt)) });
  }
  return rows;
}

function tablePath(blob, o) {
  return cstr(blob, o, V1.pathLen).replace(/\\/g, '/').replace(/^\/+/, '');
}

function isEmbeddedTable(path) {
  if (!path) return true;
  return !FACTORY_TABLE_DIRS.test(path.split('/')[0]);
}

// Leading float frames of the extra stream (tables are stored back to back, then text such as tuning).
function tableFrames(extra) {
  if (!extra || extra.length < 8192) return 0;
  const dv = new DataView(extra.buffer, extra.byteOffset, extra.byteLength);
  const total = Math.floor(extra.length / 8192);
  for (let f = 0; f < total; f++) {
    for (let i = 0; i < 2048; i += 61) {
      const v = dv.getFloat32(f * 8192 + 4 * i, true);
      if (!Number.isFinite(v) || Math.abs(v) > 8) return f;
    }
  }
  return total;
}

// Two embedded tables share one stream: split where neighbouring frames differ most.
function splitFrames(extra, frames) {
  const dv = new DataView(extra.buffer, extra.byteOffset, extra.byteLength);
  let best = Math.max(1, Math.floor(frames / 2));
  let bestD = -1;
  for (let f = 1; f < frames; f++) {
    let d = 0;
    for (let i = 0; i < 2048; i += 16) d += Math.abs(dv.getFloat32(f * 8192 + 4 * i, true) - dv.getFloat32((f - 1) * 8192 + 4 * i, true));
    if (d > bestD) { bestD = d; best = f; }
  }
  return best;
}

function frameSlice(extra, from, count) {
  const out = new Float32Array(count * 2048);
  const dv = new DataView(extra.buffer, extra.byteOffset, extra.byteLength);
  for (let i = 0; i < out.length; i++) out[i] = dv.getFloat32(from * 8192 + 4 * i, true);
  return out;
}

const pct = (v) => v * 100;
const envSeconds = (v) => 32 * Math.pow(v, 5);

function buildTree(rd, prm, notes) {
  const { blob, extra } = rd;
  const data = Object.create(null);
  const paths = [tablePath(blob, V1.tableA), tablePath(blob, V1.tableB)];
  const embedded = paths.map(isEmbeddedTable);
  const frames = tableFrames(extra);
  const counts = [0, 0];
  if (embedded[0] && embedded[1]) {
    if (frames >= 2) { counts[0] = splitFrames(extra, frames); counts[1] = frames - counts[0]; }
    if (frames >= 2) notes.approx.push(['Oscillator#.WTOsc#.embeddedWTData', 'OSC A/B', `frames of the two embedded tables split at ${counts[0]} of ${frames} by content`]);
  } else if (embedded[0]) counts[0] = frames;
  else if (embedded[1]) counts[1] = frames;
  let at = 0;
  [P.oscA, P.oscB].forEach((b, o) => {
    const v = (k) => prm[b + OSC_OFS[k]];
    const total = 12 * Math.round((v('octave') - 0.5) * 8) + (v('semi') - 0.5) * 96 + (v('coarse') - 0.5) * 128;
    const oct = Math.max(-4, Math.min(4, Math.round(total / 12)));
    const pp = {
      kParamEnable: prm[P.oscOn + o],
      kParamVolume: v('vol'),
      kParamPan: (v('pan') - 0.5) * 200,
      kParamOctave: oct,
      kParamCoarsePit: total - 12 * oct,
      kParamFine: (v('fine') - 0.5) * 200,
      kParamUnison: 1 + Math.round(v('unison') * 15),
      kParamDetune: v('detune') * v('detune'),
      kParamDetuneWid: pct(v('blend')),
    };
    const wt = { kParamRandomPhase: pct(v('randPhase')), kParamInitialPhase: v('phase') * 360 };
    const sub = { plainParams: wt, numFrames: 2048 };
    const n = counts[o];
    if (n > 0 && extra) {
      sub.embeddedWTData = frameSlice(extra, at, n);
      sub.numFrames = 2048 * n;
      sub.tableDisplayName = paths[o].split('/').pop() || 'Embedded';
      wt.kParamTablePos = 1 + v('pos') * Math.max(0, n - 1);
      at += n;
    } else {
      if (paths[o]) sub.relativePathToWT = paths[o];
      if (v('pos') > 0) notes.approx.push([`Oscillator${o}.WTOsc${o}.kParamTablePos`, `${o ? 'OSC B' : 'OSC A'} · TablePos`, 'position kept as a fraction of our 16-frame table']);
      wt.kParamTablePos = 1;
      notes.pos[o] = v('pos');
    }
    if (v('warp') > 0) notes.drop.push([`Oscillator${o}.WTOsc${o}.kParamWarp`, `${o ? 'OSC B' : 'OSC A'} · Warp`, `warp amount ${Math.round(v('warp') * 100)}% dropped (warp mode not decoded)`]);
    if (Math.abs(total - 12 * oct) > 12) notes.approx.push([`Oscillator${o}.kParamCoarsePit`, `${o ? 'OSC B' : 'OSC A'} · pitch`, 'pitch beyond our range clamped']);
    data[`Oscillator${o}`] = { plainParams: pp, [`WTOsc${o}`]: sub };
  });
  data.Oscillator2 = { plainParams: { kParamEnable: 0 } };
  const noisePath = tablePath(blob, V1.noise);
  data.Oscillator3 = {
    plainParams: { kParamEnable: prm[P.oscOn + 2], kParamVolume: prm[P.noiseLevel] },
    NoiseOsc3: noisePath ? { relativePathToNoiseSample: noisePath } : {},
  };
  data.Oscillator4 = { plainParams: { kParamEnable: prm[P.oscOn + 3], kParamVolume: prm[P.subLevel], kParamPan: (prm[P.subPan] - 0.5) * 200 } };
  if (Math.abs(prm[P.noisePan] - 0.5) > 1e-3) notes.drop.push(['Oscillator3.kParamPan', 'NOISE · Pan', 'noise pan has no equivalent']);
  for (let s = 0; s < 4; s++) {
    data[`RoutingSlot${s === 2 ? 3 : s === 3 ? 4 : s}`] = { plainParams: { kParamRoutingDest: prm[P.toFilter + s] >= 0.5 ? 'kRoutingDestFilter' : 'kRoutingDestMain' } };
  }
  const f = P.filter;
  const typeSteps = Math.abs(prm[f] * 89 - Math.round(prm[f] * 89)) < 0.02 ? 89 : 95;
  const ti = Math.round(prm[f] * typeSteps);
  data.VoiceFilter0 = {
    plainParams: {
      kParamEnable: prm[P.filterOn],
      kParamType: V1_FILTER_KEYS[ti] || `type ${ti}`,
      kParamFreq: prm[f + 1],
      kParamReso: pct(prm[f + 2]),
      kParamDrive: pct(prm[f + 3]),
      kParamVar: pct(prm[f + 4]),
      kParamWet: pct(prm[f + 5]),
    },
  };
  notes.approx.push(['VoiceFilter0.kParamType', 'FILTER 1 · Type', `filter type #${ti} (menu order assumed)`]);
  P.env.forEach((e, i) => {
    data[`Env${i}`] = {
      plainParams: {
        kParamAttack: envSeconds(prm[e]),
        kParamHold: envSeconds(prm[e + 1]),
        kParamDecay: envSeconds(prm[e + 2]),
        kParamSustain: prm[e + 3],
        kParamRelease: envSeconds(prm[e + 4]),
        kParamCurve1: pct(prm[P.envCurve + 3 * i]),
        kParamCurve2: pct(prm[P.envCurve + 3 * i + 1]),
        kParamCurve3: pct(prm[P.envCurve + 3 * i + 2]),
      },
    };
  });
  for (let l = 0; l < 4; l++) {
    data[`LFO${l}`] = { plainParams: { kParamRate: 100 * Math.pow(prm[P.lfoRate + l], 4) } };
  }
  for (let m = 0; m < 4; m++) {
    data[`Macro${m}`] = { name: cstr(blob, V1.macroNames + 32 * m, 31).trim(), plainParams: { kParamValue: pct(prm[P.macro + m]) } };
  }
  data.Global0 = { plainParams: { kParamMasterVolume: 0.5 * prm[P.master] / 0.7 } };
  const order = [];
  const seen = new Set();
  const dv = new DataView(blob.buffer, blob.byteOffset, blob.byteLength);
  for (let i = 0; i < 10; i++) {
    const id = dv.getInt32(V1.fxOrder + 4 * i, true);
    if (id >= 0 && id < 10 && !seen.has(id)) { seen.add(id); order.push(id); }
  }
  for (const id of V1_FX_ENABLE_ORDER) if (!seen.has(id)) order.push(id);
  const fx = [];
  for (const id of order) {
    const on = prm[P.fxOn + V1_FX_ENABLE_ORDER.indexOf(id)] >= 0.5;
    if (!on) continue;
    fx.push({ [V1_FX[id]]: { plainParams: {} } });
    notes.approx.push([`FXRack0.${V1_FX[id]}`, `FX · ${V1_FX[id].slice(2)}`, 'module switched on; its settings are not decoded (our defaults)']);
  }
  data.FXRack0 = { FX: fx };
  return data;
}

function mapV1Matrix(rows, mapped, notes) {
  const ids = [];
  for (const r of rows) {
    const label = `MATRIX ${r.slot + 1}`;
    const key = `ModSlot${r.slot}`;
    const v2 = V1_SOURCES[r.src];
    const dest = V1_DESTS[r.dest];
    if (!v2) { notes.drop.push([`${key}.source`, label, `mod source #${r.src} not identified`]); continue; }
    if (!dest || !isModDest(dest[0])) { notes.drop.push([`${key}.dest`, label, `destination parameter #${r.dest} not decoded`]); continue; }
    const aux = r.aux ? V1_SOURCES[r.aux] : 0;
    ids.push({ src: V2_TO_OURS[v2], aux: aux ? V2_TO_OURS[aux] : 0, dest: dest[0], amount: Math.max(-1, Math.min(1, r.amount * dest[1])) });
    const why = [`${SRC_LABEL[r.src]} → ${dest[2]}: source identity assumed`];
    if (r.aux && !aux) why.push(`aux source #${r.aux} dropped`);
    if (dest[1] !== 1 && Math.abs(r.amount * dest[1]) > 1) why.push('amount clamped');
    notes.approx.push([`${key}.dest`, label, why.join('; ')]);
  }
  ids.slice(0, 32).forEach((m, s) => {
    const b = 800 + 8 * s;
    mapped.params.set(b, m.src);
    mapped.params.set(b + 1, m.dest);
    mapped.params.set(b + 2, m.amount);
    mapped.params.set(b + 3, 0);
    mapped.params.set(b + 5, m.aux);
  });
  if (ids.length > 32) notes.drop.push(['ModSlot#.dest', 'MATRIX', `${ids.length - 32} rows beyond our 32 slots`]);
}

// rd = readRefLegacyPreset() result; fileName names the preset.
export function mapRefLegacyPreset(rd, fileName = '') {
  const prm = readParams(rd.blob);
  const notes = { approx: [], drop: [], pos: [null, null] };
  const data = buildTree(rd, prm, notes);
  const name = String(fileName || rd.name || 'Imported').replace(/\.[^.]+$/, '').trim().slice(0, 48) || 'Imported';
  const mapped = mapRefPreset(data, { presetName: name });
  notes.pos.forEach((p, o) => { if (p != null) mapped.params.set(V1_OSC_ID(o, 6), p); });
  mapV1Matrix(readMatrix(rd.blob, prm), mapped, notes);
  let fxSettings = 0;
  for (let i = 0; i < V1.count; i++) {
    if (DECODED.has(i)) continue;
    const v = prm[i];
    if (i >= 81 && i <= 153) { fxSettings++; continue; }
    if (v === 0 || v === 1 || Math.abs(v - 0.5) < 1e-6) continue;
    notes.drop.push([`Param${i}`, `parameter #${i}`, `value ${Math.round(v * 1000) / 1000} not decoded`]);
  }
  if (fxSettings) notes.drop.push(['FXRack0.settings', 'FX', `${fxSettings} effect settings not decoded`]);
  const rep = mapped.report;
  for (const [key, label, note] of notes.approx) rep.approximated.push({ key: refReportKey(key), label, note });
  for (const [key, label, note] of notes.drop) rep.unsupported.push({ key: refReportKey(key), label, note });
  rep.applied += notes.approx.filter((a) => /^ModSlot/.test(a[0])).length;
  mapped.name = name;
  return mapped;
}
