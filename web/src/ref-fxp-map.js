// Older reference preset (parameter blob + embedded tables) -> the parameter tree ref-preset-map.js
// reads, then the parts that tree cannot express (matrix, FX order) written straight to our ids.
// Offsets and value laws were worked out from saved files; anything not decoded is reported.

import { mapRefPreset, refReportKey, refCutoffHz } from './ref-preset-map.js';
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
const OSC_OFS = { vol: 0, pan: 1, octave: 2, fine: 3, coarse: 4, unison: 5, detune: 6, blend: 7, warp: 8, semi: 9, pos: 10, randPhase: 11, phase: 12 };

// Indices this module turns into something; any other index holding a non-neutral value is reported.
const DECODED = new Set();
const markRange = (a, n) => { for (let i = 0; i < n; i++) DECODED.add(a + i); };
markRange(0, 1); markRange(1, 13); markRange(14, 13); markRange(27, 1); markRange(30, 1); markRange(33, 2);
markRange(35, 5); markRange(40, 4); markRange(44, 6); markRange(51, 10); markRange(61, 4); markRange(71, 9);
markRange(154, 10); markRange(180, 32); markRange(212, 9);
markRange(28, 1); markRange(50, 1); markRange(65, 2); markRange(170, 2);
// Most common value of each index across saved files (an untouched control).
const V1_DEFAULTS = [
  0.7, 0.75, 0.5, 0.5, 0.5, 0.5, 0, 0.5, 0.75, 0, 0.5, 0, 1, 0.5, 0, 0.5, 0.5, 0.5, 0.5, 0, 0.5, 0.75, 0, 0.5,
  0, 1, 0.5, 0.25, 0.5, 0.5, 0.5, 0, 0, 0.75, 0.5, 0.11, 0, 0.5, 1, 0.215, 1, 1, 0, 0, 0.0112, 0.5, 0.1, 0,
  0, 1, 0.5, 0.11, 0, 0.5, 1, 0.215, 0.11, 0, 0.5, 1, 0.215, 0.5, 0.5, 0.5, 0.5, 0, 0.5, 0, 0, 0.2512, 0.2512, 0.4995,
  0.6, 0.666, 0.4995, 0.6, 0.666, 0.4995, 0.666, 0.6, 0.5, 0.2, 0.35, 0.35, 0, 0.25, 0.35, 0.2, 0.333, 0.666, 0.6, 0.6, 0.5, 0.5, 0, 0,
  1, 0.25, 0, 0, 0.5, 0.5, 0, 1, 0, 0.25, 1, 0.5, 0.5, 1, 0, 0.25, 0.5, 0.5, 0.8, 0.5, 0.5, 0, 0.25, 0.5,
  0, 1, 0.1, 0.5, 0.3, 0.5, 0.8, 1, 0, 0.625, 0.625, 0, 0.4, 0.5, 0.5, 0.5, 0.75, 0.3, 0.3, 0, 0, 1, 0, 0.5,
  0, 0, 0, 0.5, 0.4, 0.25, 0.5714, 0, 0.5, 0, 1, 0, 0, 0, 0, 1, 1, 0, 0, 0, 1, 1, 0.5417, 0.4583,
  0, 0, 0, 0.5, 1, 1, 0.5, 0.5, 0.5, 0.5, 0, 0, 0.5, 1, 1, 1, 0.5, 1, 0.5, 1, 0.5, 1, 0.5, 1,
  0.5, 1, 0.5, 1, 0.5, 1, 0.5, 1, 0.5, 1, 0.5, 1, 0.5, 1, 0.5, 1, 0.5, 1, 0.5, 1, 1, 1, 0, 0,
  1, 0, 0, 0, 0, 0, 0.5, 0, 0, 0, 0, 0.5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
  0, 0, 0, 0, 0, 0, 0, 0,
];
const v1Default = (i) => V1_DEFAULTS[i] ?? 0;

// Filter menu order assumed: the plain slopes first, then the dual (multi) types.
const V1_FILTER_KEYS = [
  'MgL6', 'MgL12', 'MgL18', 'MgL24', 'L6', 'L12', 'L18', 'L24', 'H6', 'H12', 'H18', 'H24',
  'B12', 'B24', 'P12', 'P24', 'N12', 'N24', 'LH12', 'LH12', 'LB12', 'LP12', 'LN12', 'HB12', 'HP12', 'HN12',
  'BP12x2', 'PP12', 'PN12', 'NN12', 'LBH12', 'LPH12', 'LNH12', 'BPN12', 'CombL6P', 'FlangeL6P', 'PhaseL6P',
  'CombH6P2', 'FlangeH6P', 'PhaseH6P', 'CombHL6P', 'FlangeHL6P', 'Phase48HL6P',
];

// Matrix source ids (assumed from how presets use them) -> ids of the newer format.
const V1_SOURCES = { 1: 1, 2: 2, 3: 3, 4: 4, 5: 6, 6: 7, 7: 8, 8: 9, 9: 16, 10: 17, 24: 25, 25: 26, 26: 27, 27: 28 };
const V2_TO_OURS = { 1: 25, 2: 1, 3: 2, 4: 3, 6: 4, 7: 5, 8: 6, 9: 7, 16: 12, 17: 13, 25: 8, 26: 9, 27: 10, 28: 11 };
const SRC_LABEL = { 1: 'mod wheel', 2: 'ENV 1', 3: 'ENV 2', 4: 'ENV 3', 5: 'LFO 1', 6: 'LFO 2', 7: 'LFO 3', 8: 'LFO 4', 9: 'velocity', 10: 'note', 24: 'macro 1', 25: 'macro 2', 26: 'macro 3', 27: 'macro 4' };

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
    t[b + OSC_OFS.coarse] = [3700 + o, 1, `${n} coarse pitch`];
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
  [P.oscA, P.oscB].forEach((b, o) => {
    const n = o ? 'OSC B' : 'OSC A';
    t[b + OSC_OFS.octave] = [3700 + o, 96 / 128, `${n} octave (as coarse pitch)`];
    t[b + OSC_OFS.semi] = [3700 + o, 24 / 128, `${n} semitone (as coarse pitch)`];
  });
  t[28] = [173, 1, 'NOISE pitch'];
  t[50] = [188, 1, 'FILTER pan'];
  P.env.forEach((e, i) => { for (let k = 0; k < 5; k++) t[e + k] = [200 + 10 * i + k, 1, `ENV ${i + 1} ${['attack', 'hold', 'decay', 'sustain', 'release'][k]}`]; });
  const fxDest = {
    81: [1459, 'Reverb mix'], 82: [1456, 'Reverb size'], 88: [1472, 'EQ low freq'], 89: [1477, 'EQ high freq'], 92: [1471, 'EQ low gain'], 93: [1476, 'EQ high gain'],
    96: [273, 'Distortion mix'], 97: [272, 'Distortion drive'], 100: [2072, 'Distortion filter freq'], 98: [2071, 'Distortion filter type'],
    103: [1449, 'Flanger mix'], 105: [1446, 'Flanger rate'], 106: [1447, 'Flanger depth'], 107: [1448, 'Flanger feedback'],
    109: [1454, 'Phaser mix'], 111: [1451, 'Phaser rate'], 112: [1452, 'Phaser depth'], 113: [2107, 'Phaser freq'], 114: [1453, 'Phaser feedback'],
    116: [1443, 'Chorus mix'], 118: [1441, 'Chorus rate'], 119: [2098, 'Chorus delay 1'], 120: [2099, 'Chorus delay 2'], 121: [1442, 'Chorus depth'], 122: [2100, 'Chorus feedback'], 123: [2101, 'Chorus filter'],
    124: [286, 'Delay mix'], 125: [2094, 'Delay filter freq'], 126: [2095, 'Delay filter width'], 132: [285, 'Delay feedback'],
    135: [1461, 'Compressor threshold'], 139: [1465, 'Compressor gain'],
    141: [2132, 'FX filter mix'], 143: [2127, 'FX filter cutoff'], 144: [2128, 'FX filter resonance'], 145: [2129, 'FX filter drive'], 146: [2130, 'FX filter var'],
    147: [2076, 'Hyper rate'], 148: [278, 'Dimension size'], 149: [277, 'Hyper detune'], 152: [276, 'Hyper mix'], 153: [279, 'Dimension mix'],
  };
  for (const [i, [id, label]] of Object.entries(fxDest)) t[i] = [id, 1, `${label} (effect range differs)`];
  return t;
})();

// Effect rack ids in the stored order list -> newer-format module keys.
const V1_FX = { 1: 'FXHyperD', 2: 'FXDistortion', 3: 'FXFlanger', 4: 'FXPhaser', 5: 'FXChorus', 6: 'FXDelay', 7: 'FXComp', 8: 'FXReverb', 9: 'FXEQ', 0: 'FXFilter' };
// On/off switches 154..163 by rack id.
const V1_FX_ENABLE_ORDER = [2, 3, 4, 5, 6, 7, 8, 9, 0, 1];
// Effect parameter blocks: [rack id, first index, count].
const V1_FX_BLOCKS = [[8, 81, 7], [9, 88, 8], [2, 96, 7], [3, 103, 6], [4, 109, 7], [5, 116, 8], [6, 124, 11], [7, 135, 6], [0, 141, 6], [1, 147, 7]];
// Values of an untouched module (most common value in saved files).
const V1_FX_DEFAULTS = {
  81: 0.2, 82: 0.35, 83: 0.35, 84: 0, 85: 0.25, 86: 0.35, 87: 0.2,
  88: 0.333, 89: 0.666, 90: 0.6, 91: 0.6, 92: 0.5, 93: 0.5, 94: 0, 95: 0,
  96: 1, 97: 0.25, 98: 0, 99: 0, 100: 0.5, 101: 0.5, 102: 0,
  103: 1, 104: 0, 105: 0.25, 106: 1, 107: 0.5, 108: 0.5,
  109: 1, 110: 0, 111: 0.25, 112: 0.5, 113: 0.5, 114: 0.8, 115: 0.5,
  116: 0.5, 117: 0, 118: 0.25, 119: 0.5, 120: 0, 121: 1, 122: 0.1, 123: 0.5,
  124: 0.3, 125: 0.5, 126: 0.8, 127: 1, 128: 0, 129: 0.625, 130: 0.625, 131: 0, 132: 0.4, 133: 0.5, 134: 0.5,
  135: 0.5, 136: 0.75, 137: 0.3, 138: 0.3,
  139: 0, 140: 0, 141: 1, 142: 0, 143: 0.5, 144: 0, 145: 0, 146: 0,
  147: 0.5, 148: 0.4, 149: 0.25, 150: 4 / 7, 151: 0, 152: 0.5, 153: 0,
};
// Distortion modes: 13 in the shorter parameter blob, 16 in the longer ones (stored as index / (n - 1)).
const V1_DIST_MODES = ['kTube', 'kSoftClip', 'kHardClip', 'kDiode1', 'kDiode2', 'kLinFold', 'kSinFold', 'kZeroSquare', 'kDownsample', 'kAsym', 'kRectify', 'kXShaper', 'kXShaperAsym', 'kSineShaper', 'kStompBox', 'kTapeStop'];
const V1_SHORT_BLOB = 28232;
const V1_SUB_SHAPES = ['kSine', 'kRoundRect', 'kTriangle', 'kSaw', 'kSquare', 'kPulse'];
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
// Filter menu: 90 entries in the shorter blob, 96 in the longer ones, stored as index / (n - 1).
const v1FilterKey = (v, short) => {
  const i = Math.round(v * (short ? 89 : 95));
  return V1_FILTER_KEYS[i] || `type ${i}`;
};
const envSeconds = (v) => 32 * Math.pow(v, 5);
const db2lin = (db) => Math.pow(10, db / 20);
const fxRateHz = (v) => 20 * v * v;
const fxDivision = (v) => Math.max(0, Math.min(6, Math.round(v * 6)));

// One effect block -> newer-format plain params plus our ids the tree cannot express.
// Returns { pp, ids: [[id, value]], approx: [label, note], unknown: [index] }.
function v1FxModule(id, prm, short) {
  const p = (i) => prm[i];
  const changed = (i) => Math.abs(prm[i] - V1_FX_DEFAULTS[i]) > 1e-3;
  const out = { pp: {}, ids: [], approx: [], unknown: [] };
  const syncRate = (sync, rate, syncId, divId, rateKey, what) => {
    if (p(sync) >= 0.5) {
      out.ids.push([syncId, 1], [divId, fxDivision(p(rate))]);
      out.approx.push([`${what} rate`, 'synced division: knob position to division law assumed']);
    } else {
      out.pp[rateKey] = fxRateHz(p(rate));
      if (changed(rate)) out.approx.push([`${what} rate`, 'free rate: knob to Hz law assumed (0..20 Hz)']);
    }
  };
  switch (id) {
    case 2: {
      const n = short ? 13 : 16;
      out.pp = { kParamWet: pct(p(96)), kParamDrive: pct(p(97)), kParamLPHP: pct(p(98)), kParamMode: V1_DIST_MODES[Math.round(p(99) * (n - 1))], kParamFreq: p(100), kParamPrePost: Math.round(p(102) * 2) };
      if (changed(101)) out.ids.push([2073, Math.max(0.5, Math.min(12, 1.9 * Math.pow(2, (0.5 - p(101)) * 4)))]), out.approx.push(['Distortion filter Q', 'bandwidth knob to Q law assumed']);
      break;
    }
    case 3:
      out.pp = { kParamWet: pct(p(103)), kParamDepth: pct(p(106)), kParamFeedback: (p(107) - 0.5) * 200, kParamWidth: p(108) * 360 };
      syncRate(104, 105, 2154, 2155, 'kParamRate', 'Flanger');
      break;
    case 4:
      out.pp = { kParamWet: pct(p(109)), kParamDepth: pct(p(112)), kParamFreq: refCutoffHz(p(113)) * 0.5, kParamFeedback: pct(p(114)), kParamWidth: p(115) * 360 };
      syncRate(110, 111, 2156, 2157, 'kParamRate', 'Phaser');
      if (changed(113)) out.approx.push(['Phaser frequency', 'knob to Hz law assumed']);
      break;
    case 5:
      out.pp = { kParamWet: pct(p(116)), kParamDelay: 0.5 + 19.5 * p(119), kParamDelay2: 0.5 + 19.5 * p(120), kParamDepth: 25 * p(121), kParamFeedback: pct(p(122)), kParamFilt: refCutoffHz(p(123)) };
      syncRate(117, 118, 2152, 2153, 'kParamRate', 'Chorus');
      if (changed(119) || changed(120)) out.approx.push(['Chorus delay', 'knob to ms law assumed (0.5..20 ms)']);
      if (changed(123)) out.approx.push(['Chorus filter', 'knob to Hz law assumed']);
      break;
    case 6:
      out.pp = {
        kParamWet: pct(p(124)), kParamFreq: refCutoffHz(p(125)), kParamLink: p(128) >= 0.5 ? 1 : 0, kParamMode: Math.round(p(131) * 2),
        kParamFeedback: pct(p(132)), kParamOffsetL: Math.pow(2, (p(133) - 0.5) * 2), kParamOffsetR: Math.pow(2, (p(134) - 0.5) * 2),
      };
      out.ids.push([2095, p(126)]);
      if (p(127) >= 0.5) {
        out.ids.push([2091, 1], [2092, Math.max(0, Math.min(5, Math.round(p(129) * 8) - 3))], [2093, Math.max(0, Math.min(5, Math.round(p(130) * 8) - 3))]);
      } else {
        out.ids.push([284, Math.max(20, Math.min(900, 1000 * p(129) * p(129)))], [2090, Math.max(20, Math.min(900, 1000 * p(130) * p(130)))]);
      }
      if (changed(129) || changed(130)) out.approx.push(['Delay time', 'knob to time law assumed']);
      if (changed(125) || changed(126)) out.approx.push(['Delay filter', 'knob to Hz / width law assumed']);
      if (changed(133) || changed(134)) out.approx.push(['Delay offset', 'knob to time scale law assumed']);
      break;
    case 7: {
      const multi = p(140) >= 0.5;
      out.pp = multi ? { kParamMultiband: 1, kParamWet: 100 } : {
        kParamThresh: Math.max(1e-3, p(135) * p(135)), kParamRatio: Math.min(20, 1 / Math.max(0.05, 1 - p(136))),
        kParamAttack: 0.1 + 200 * p(137) * p(137), kParamRelease: 5 + 1000 * p(138) * p(138), kParamMakeup: db2lin(30 * p(139)),
      };
      if ([135, 136, 137, 138, 139].some(changed)) out.approx.push(['Compressor', multi ? 'multiband: threshold, ratio and gain have no equivalent on our multiband' : 'threshold, ratio, time and gain knob laws assumed']);
      break;
    }
    case 8:
      out.pp = { kParamWet: pct(p(81)), kParamSize: pct(p(82)), kParamFreq: pct(p(84)) };
      out.ids.push([2111, p(85)], [1457, p(86)]);
      if (changed(85) || changed(86)) out.approx.push(['Reverb', 'high cut and damping identified by position only']);
      for (const i of [83, 87]) if (changed(i)) out.unknown.push(i);
      break;
    case 9: {
      const eqHz = (v) => refCutoffHz(v);
      out.pp = {
        kParamFreq1: eqHz(p(88)), kParamFreq2: eqHz(p(89)), kParamReso1: pct(p(90)), kParamReso2: pct(p(91)),
        kParamGain1: (p(92) - 0.5) * 48, kParamGain2: (p(93) - 0.5) * 48, kParamType1: Math.round(p(94) * 2), kParamType2: Math.round(p(95) * 2),
      };
      if ([88, 89, 90, 91, 92, 93].some(changed)) out.approx.push(['EQ', 'frequency, Q and gain knob laws assumed']);
      break;
    }
    case 0:
      out.pp = { kParamWet: pct(p(141)), kParamType: v1FilterKey(p(142), short), kParamFreq: p(143), kParamReso: pct(p(144)), kParamDrive: pct(p(145)), kParamVar: pct(p(146)) };
      if (changed(142)) out.approx.push(['Filter type', 'menu order verified only for the first entries']);
      break;
    case 1:
      out.pp = { kParamRate: pct(p(147)), kParamDimESize: pct(p(148)), kParamDetune: pct(p(149)), kParamUnison: Math.round(p(150) * 7), kParamWet: pct(p(152)), kParamDimEWet: pct(p(153)) };
      out.ids.push([2078, p(151) >= 0.5 ? 1 : 0]);
      break;
    default:
  }
  return out;
}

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
    const oct = Math.max(-4, Math.min(4, Math.round((v('octave') - 0.5) * 8)));
    const semi = Math.round((v('semi') - 0.5) * 24);
    const pp = {
      kParamEnable: prm[P.oscOn + o],
      kParamVolume: v('vol'),
      kParamPan: (v('pan') - 0.5) * 200,
      kParamOctave: oct,
      kParamPitch: semi,
      kParamCoarsePit: (v('coarse') - 0.5) * 128,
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
    data[`Oscillator${o}`] = { plainParams: pp, [`WTOsc${o}`]: sub };
  });
  data.Oscillator2 = { plainParams: { kParamEnable: 0 } };
  const noisePath = tablePath(blob, V1.noise);
  data.Oscillator3 = {
    plainParams: { kParamEnable: prm[P.oscOn + 2], kParamVolume: prm[P.noiseLevel] },
    NoiseOsc3: noisePath ? { relativePathToNoiseSample: noisePath } : {},
  };
  data.Oscillator4 = { plainParams: { kParamEnable: prm[P.oscOn + 3], kParamVolume: prm[P.subLevel], kParamPan: (prm[P.subPan] - 0.5) * 200, kParamOctave: Math.round((prm[171] - 0.5) * 8) } };
  data.Oscillator4.SubOsc4 = { plainParams: { kParamShape: V1_SUB_SHAPES[Math.round(prm[170] * 5)] } };
  if (prm[170] > 0) notes.approx.push(['Oscillator4.SubOsc4.kParamShape', 'SUB · Shape', 'shape menu order assumed']);
  notes.ids.push([173, Math.max(0, Math.min(1, prm[28]))]);
  if (Math.abs(prm[28] - 0.5) > 1e-3) notes.approx.push(['Oscillator3.kParamPitch', 'NOISE · Pitch', 'noise pitch law assumed']);
  notes.ids.push([188, prm[50]]);
  notes.ids.push([1803, Math.max(-1, Math.min(1, (prm[66] - 0.5) * 2))]);
  if (Math.abs(prm[P.noisePan] - 0.5) > 1e-3) notes.drop.push(['Oscillator3.kParamPan', 'NOISE · Pan', 'noise pan has no equivalent']);
  for (let s = 0; s < 4; s++) {
    data[`RoutingSlot${s === 2 ? 3 : s === 3 ? 4 : s}`] = { plainParams: { kParamRoutingDest: prm[P.toFilter + s] >= 0.5 ? 'kRoutingDestFilter' : 'kRoutingDestMain' } };
  }
  const f = P.filter;
  const ti = Math.round(prm[f] * (blob.length === V1_SHORT_BLOB ? 89 : 95));
  data.VoiceFilter0 = {
    plainParams: {
      kParamEnable: prm[P.filterOn],
      kParamType: v1FilterKey(prm[f], blob.length === V1_SHORT_BLOB),
      kParamFreq: prm[f + 1],
      kParamReso: pct(prm[f + 2]),
      kParamDrive: pct(prm[f + 3]),
      kParamVar: pct(prm[f + 4]),
      kParamWet: pct(prm[f + 5]),
    },
  };
  if (ti > 11) notes.approx.push(['VoiceFilter0.kParamType', 'FILTER 1 · Type', `filter type #${ti}: menu order verified only for the first 12 entries`]);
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
  data.Global0 = { plainParams: { kParamMasterVolume: 0.5 * prm[P.master] / 0.7, kParamPortamentoTime: 10 * Math.pow(prm[65], 3) } };
  if (prm[65] > 0) notes.approx.push(['Global0.kParamPortamentoTime', 'GLOBAL · Portamento', 'glide knob to time law assumed']);
  const order = [];
  const seen = new Set();
  const dv = new DataView(blob.buffer, blob.byteOffset, blob.byteLength);
  for (let i = 0; i < 10; i++) {
    const id = dv.getInt32(V1.fxOrder + 4 * i, true);
    if (id >= 0 && id < 10 && !seen.has(id)) { seen.add(id); order.push(id); }
  }
  for (const id of V1_FX_ENABLE_ORDER) if (!seen.has(id)) order.push(id);
  const fx = [];
  const short = blob.length === V1_SHORT_BLOB;
  for (const id of order) {
    const on = prm[P.fxOn + V1_FX_ENABLE_ORDER.indexOf(id)] >= 0.5;
    if (!on) continue;
    const m = v1FxModule(id, prm, short);
    const label = `FX · ${V1_FX[id].slice(2)}`;
    fx.push({ [V1_FX[id]]: { plainParams: m.pp } });
    for (const [what, note] of m.approx) notes.approx.push([`FXRack0.${V1_FX[id]}`, `${label} · ${what}`, note]);
    for (const i of m.unknown) notes.drop.push([`FXRack0.${V1_FX[id]}`, `${label} · parameter #${i}`, `value ${Math.round(prm[i] * 1000) / 1000} not decoded`]);
    notes.fxIds.push(...m.ids);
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
  const notes = { approx: [], drop: [], pos: [null, null], fxIds: [], ids: [] };
  const data = buildTree(rd, prm, notes);
  const name = String(fileName || rd.name || 'Imported').replace(/\.[^.]+$/, '').trim().slice(0, 48) || 'Imported';
  const mapped = mapRefPreset(data, { presetName: name });
  notes.pos.forEach((p, o) => { if (p != null) mapped.params.set(V1_OSC_ID(o, 6), p); });
  for (const [id, v] of notes.fxIds.concat(notes.ids)) mapped.params.set(id, v);
  mapV1Matrix(readMatrix(rd.blob, prm), mapped, notes);
  for (let i = 0; i < V1.count; i++) {
    if (DECODED.has(i) || (i >= 81 && i <= 153)) continue;
    const v = prm[i];
    if (Math.abs(v - v1Default(i)) < 1e-3) continue;
    notes.drop.push([`Param${i}`, `parameter #${i}`, `value ${Math.round(v * 1000) / 1000} not decoded`]);
  }
  const rep = mapped.report;
  for (const [key, label, note] of notes.approx) rep.approximated.push({ key: refReportKey(key), label, note });
  for (const [key, label, note] of notes.drop) rep.unsupported.push({ key: refReportKey(key), label, note });
  rep.applied += notes.approx.filter((a) => /^ModSlot/.test(a[0])).length;
  mapped.name = name;
  return mapped;
}
