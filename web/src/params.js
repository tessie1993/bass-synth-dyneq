// Canonical Parameter IDs, Enums, Metadata, Math Utilities, and Shared Touch-First Knob Widget
// Ids, option labels and metadata come from the engine tables (crates/wasm/src/tables.rs, ui_tables.rs)

// Id sets and option label lists are filled from the engine tables by installEngineTables(), before any UI mounts.
const _pmIdSets = {};
const _pmLabelLists = {};
export function engineIds(group) {
  return _pmIdSets[group] || (_pmIdSets[group] = {});
}
export function engineLabels(key) {
  return _pmLabelLists[key] || (_pmLabelLists[key] = []);
}

// Named parameter ids (crates/dsp/src/param_ids.rs), e.g. PARAM_ID.BPM
export const PARAM_ID = engineIds('PARAM_ID');

// Address helpers matching crates/dsp/src/lib.rs
export function oscParam(oscIdx, k) {
  return 100 + (oscIdx | 0) * 20 + (k | 0);
}
export function envParam(envIdx, k) {
  return (envIdx | 0) < 3 ? 200 + (envIdx | 0) * 10 + (k | 0) : 290 + (k | 0);
}
export function lfoParam(lfoIdx, k) {
  return (lfoIdx | 0) < 4 ? 230 + (lfoIdx | 0) * 10 + (k | 0) : 1100 + ((lfoIdx | 0) - 4) * 10 + (k | 0);
}
export function lfoExtParam(lfoIdx, k) {
  return 1360 + (lfoIdx | 0) * 4 + (k | 0);
}
export function lfoPointParam(lfoIdx, point) {
  return 1200 + (lfoIdx | 0) * 16 + (point | 0);
}
export function clipParam(step, k) {
  return 1600 + (step | 0) * 2 + (k | 0);
}
export function macroParam(m) {
  return 10 + (m | 0);
}
export const NUM_ENVS = 4;
export const NUM_LFOS = 10;
export const NUM_MACROS = 8;
export const CLIP_STEPS = 32;
export const CLIP_PATTERN_INDEX = 4;
// Matrix layout and destinations come from the engine (crates/wasm/src/matrix.rs), bound by installEngineTables
let _mx = null;
export function matrixParam(slot, k) {
  return _mx.mod_slot_param_id(slot | 0, k | 0);
}
export function matrixOutputParam(slot) {
  return _mx.mod_slot_output_id(slot | 0);
}
export function matrixSlotOf(id) {
  return _mx.mod_slot_of_param(Number(id) >>> 0);
}
export function matrixAuxCurveParam(slot) {
  return _mx.mod_slot_aux_curve_id(slot | 0);
}
export function eqBandParam(bandIdx, k) {
  return 500 + (bandIdx | 0) * 30 + (k | 0);
}
export function eqHarmDynFundParam(bandIdx) {
  return 710 + (bandIdx | 0);
}
export function eqModParam(modIdx, k) {
  return 720 + (modIdx | 0) * 8 + (k | 0);
}

// Canonical Enum Lists
// Factory preset names and categories (crates/dsp/src/presets.rs), in preset index order
export const PRESET_NAMES = [];
export const PRESET_CATEGORIES = [];

export const WT_BANK_NAMES = engineLabels('WT_BANK');

export const SAMPLE_BANK_NAMES = engineLabels('SAMPLE_BANK');

export const SAMPLE_LOOP_NAMES = engineLabels('SAMPLE_LOOP');

export const OSC_MODE_NAMES = engineLabels('OSC_MODE');

export const WARP_MODE_NAMES = engineLabels('WARP_MODE');

// Menu order and categories from the manual's warp table; values are engine indices.
export const WARP_MENU = Object.freeze([
  ['', [0, 1]],
  ['Alt Warp', [2, 3, 4, 5, 6, 7, 16, 8, 9, 33, 10, 17]],
  ['Filter', [18, 19]],
  ['Distortion', [20, 21, 22, 23, 24, 25, 15, 26, 27, 28, 29, 30, 31, 32]],
  ['FM / PD / AM / RM', [11, 12, 13, 14]],
]);

// Modes that reshape the waveform cycle; sample-based sources skip them.
export const WARP_CYCLE_MODES = Object.freeze([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 16, 17, 33]);

export const UNISON_MODE_NAMES = Object.freeze(['Linear', 'Super', 'Exp', 'Inv', 'Random']);
export const GRAIN_WINDOW_NAMES = Object.freeze([
  'Hann', 'Welch', 'Gaussian', 'Blackman-Harris', 'Sinc', 'Tukey', 'Triangle', 'Trapezoid', 'ExpDec', 'Exp Dec Rev',
]);
export const SPEC_FILTER_NAMES = Object.freeze(['Low Pass', 'High Pass', 'Band Pass', 'Notch', 'Comb']);
export const OSC_ROUTE_SHORT = Object.freeze(['F1', 'F2', 'F1+F2', 'MAIN', 'DIRECT', 'NONE']);

export const OSC_ROUTE_NAMES = engineLabels('OSC_ROUTE');

export const MIX_CHANNEL_NAMES = engineLabels('MIX_CHANNEL');
export const MIX_PARAM = Object.freeze({
  BALANCE: 2300,
  SUB_ROUTE: 2305,
  SEND: 2310,
  FILTER_LEVEL: 2330,
  FILTER_OUT: 2332,
  BUS_LEVEL: 2340,
  BUS_OUT: 2342,
  MAIN_LEVEL: 2344,
  DIRECT_LEVEL: 2345,
  AUX_CURVE: 2360,
});

export const SUB_SHAPE_NAMES = engineLabels('SUB_SHAPE');

export const NOISE_TYPE_NAMES = engineLabels('NOISE_TYPE');

// Filter type names in type id order (engine filter::FILTER_TYPE_INFO)
export const FILTER_TYPE_NAMES = [];

export const STEAL_PRIORITY_NAMES = engineLabels('STEAL_PRIORITY');

export const LFO_MODE_NAMES = Object.freeze([
  'Normal',
  'Chaos Lorenz',
  'Chaos Rossler',
  'S&H',
  'Path',
  'Custom (Draw)',
]);

export const LFO_SHAPE_NAMES = Object.freeze([
  'Triangle',
  'Sine Wobble',
  'Pluck Decay',
  'Swell Rise',
  'Double Bump',
  'Step 8',
  'Sharkfin Growl',
  'Gate Square',
  'Saw Down',
  'Saw Up',
  'Exp Spike',
  'Wub Triplet',
  'Trance Gate',
  'Double Pluck',
]);

export const LFO_TRIG_NAMES = Object.freeze(['Free', 'Retrig', 'Env']);

export const LFO_SYNC_DIV_NAMES = engineLabels('LFO_SYNC_DIV');

export const LFO_DIRECTION_NAMES = Object.freeze(['Forward', 'Reverse', 'Ping Pong']);
export const LFO_TRIPDOT_NAMES = Object.freeze(['Straight', 'Triplet', 'Dotted']);
export function lfoAuxParam(lfoIdx, k) {
  return 1700 + (lfoIdx | 0) * 8 + (k | 0);
}
// Point modulation busses: matrix-only destinations that move LFO graph points (bus k is 0-based here).
export const LFO_BUSSES = 8;
export function lfoBusParam(lfoIdx, k) {
  return 3400 + (lfoIdx | 0) * 8 + (k | 0);
}

export const DIST_TYPE_NAMES = engineLabels('DIST_TYPE');

export const MOD_SOURCE_NAMES = engineLabels('MOD_SOURCE');

// Sidechain field offsets within a module (crates/dsp/src/sidechain.rs F_*)
export const SC_F = Object.freeze({
  MODE: 0, SRC: 1, AMOUNT: 2, ATTACK: 3, RELEASE: 4, HP: 5, LP: 6, TARGET: 7,
  LISTEN: 8, GAIN: 9, DURATION: 10, SHAPE: 11, DEPTH: 12, RECOVERY: 13, SMOOTH: 14, THRESH: 15,
});
export function scParam(m, f) {
  return 2600 + m * 16 + f;
}
export const SC_EQ_SRC = 2810;
export const SC_EQ_LISTEN = 2817;
export const SC_MODE_NAMES = engineLabels('SC_MODE');
export const SC_SHAPE_NAMES = engineLabels('SC_SHAPE');
export const SC_DURATION_NAMES = engineLabels('SC_DURATION');
// TARGET per module: [main, param]; 2 is always the module output
export const SC_TARGET_NAMES = [];
// [source id, name] of the audio sidechain sources
export const SC_AUDIO_SOURCES = [];
export function scSourceName(id) {
  const n = Number(id) | 0;
  const a = SC_AUDIO_SOURCES.find((x) => x[0] === n);
  if (a) return a[1];
  if (n >= 32 && MOD_SOURCE_NAMES[n - 32]) return MOD_SOURCE_NAMES[n - 32];
  return `Source ${n}`;
}

export const UNISON_STACK_NAMES = engineLabels('UNISON_STACK');

export let MOD_SLOT_COUNT = 0;

export const MOD_SOURCE_SHORT = Object.freeze([
  '', 'E1', 'E2', 'E3', 'L1', 'L2', 'L3', 'L4', 'M1', 'M2', 'M3', 'M4', 'VEL', 'NOTE',
  'E4', 'L5', 'L6', 'L7', 'L8', 'L9', 'L10', 'M5', 'M6', 'M7', 'M8',
  'MW', 'AT', 'PB', 'RND1', 'RND2', 'RNDD', 'ALT1', 'ALT2', 'RVEL', 'FIX', 'VOX',
  'GR1', 'GR2', 'GR3', 'GR4', 'GR5', 'GR6', 'GR7', 'DL1', 'DL2', 'DL3', 'DL4', 'DL5', 'DL6', 'DL7', 'EQIN',
  'PAT', 'MPX', 'MPY', 'VIDX', 'OA', 'OB', 'OC', 'SUB', 'NSE', 'F1', 'F2',
  'LY1', 'LY2', 'LY3', 'LY4', 'LY5', 'LY6', 'LY7', 'LY8', 'LY9', 'LY10',
]);

const _ENV_C = '#f2a33a';
const _LFO_C = '#2ba6e1';
const _MAC_C = '#c77dff';
const _KEY_C = '#ff6b8b';
const _EQ_C = '#4fd1a5';
const _OSC_C = '#e8d35a';
export const MOD_SOURCE_COLORS = Object.freeze([
  _LFO_C, _ENV_C, _ENV_C, _ENV_C, _LFO_C, _LFO_C, _LFO_C, _LFO_C, _MAC_C, _MAC_C, _MAC_C, _MAC_C, _KEY_C, _KEY_C,
  _ENV_C, _LFO_C, _LFO_C, _LFO_C, _LFO_C, _LFO_C, _LFO_C, _MAC_C, _MAC_C, _MAC_C, _MAC_C,
  _KEY_C, _KEY_C, _KEY_C, _KEY_C, _KEY_C, _KEY_C, _KEY_C, _KEY_C, _KEY_C, _KEY_C, _KEY_C,
  _EQ_C, _EQ_C, _EQ_C, _EQ_C, _EQ_C, _EQ_C, _EQ_C, _EQ_C, _EQ_C, _EQ_C, _EQ_C, _EQ_C, _EQ_C, _EQ_C, _EQ_C,
  _KEY_C, _KEY_C, _KEY_C, _KEY_C, _OSC_C, _OSC_C, _OSC_C, _OSC_C, _OSC_C, _OSC_C, _OSC_C,
  _LFO_C, _LFO_C, _LFO_C, _LFO_C, _LFO_C, _LFO_C, _LFO_C, _LFO_C, _LFO_C, _LFO_C,
]);

// Source ids in display order (envelopes, LFOs, macros, then key sources)
export const MOD_SOURCE_ORDER = Object.freeze([
  1, 2, 3, 14, 4, 5, 6, 7, 15, 16, 17, 18, 19, 20, 8, 9, 10, 11, 21, 22, 23, 24, 12, 13, 25, 26, 27,
]);

export function envSourceId(e) {
  return e < 3 ? 1 + e : 14;
}
export function lfoSourceId(l) {
  return l < 4 ? 4 + l : 11 + l;
}
// Second output of LFO l: the Path curve's x, the chaos attractor's second axis
export function lfoYSourceId(l) {
  return 62 + l;
}
export function macroSourceId(m) {
  return m < 4 ? 8 + m : 17 + m;
}

// Rack module names in module id order (engine param_meta::FX_MODULE_NAMES)
export const FX_MODULE_NAMES = [];
export const FX_SPLIT_NAMES = engineLabels('FX_SPLIT');

// 0 not a destination, 1 continuous, 2 button or selector (engine: matrix::dest_kind)
export function modDestKind(id) {
  if (_mx) return _mx.mod_dest_kind(Number(id) >>> 0);
  const m = PARAM_META[Number(id) | 0];
  return m && m.mod ? (m.fxSwitch ? 2 : 1) : 0;
}
export function isModDest(id) {
  return modDestKind(id) !== 0;
}
export function isModSwitchDest(id) {
  return modDestKind(id) === 2;
}

// ModDest enum values used by version 1 patch files -> parameter ids
export const LEGACY_MOD_DEST_PARAM = Object.freeze([
  0, 106, 114, 116, 126, 134, 146, 182, 183, 192, 193, 272, 4, 402, 502, 532, 562, 568, 592, 593,
]);

export const BASS_PATTERN_NAMES = Object.freeze([
  'Club Rolling Bass (F1)',
  'DnB Neuro Reese (D1)',
  'Dubstep Wobble (E1)',
  'Acid 303 Line (G1)',
  'User Clip',
]);

// Melda MAutoDynamicEq Enums & Constants
export const EQ_FILTER_TYPE_NAMES = engineLabels('EQ_FILTER_TYPE');

export const EQ_BAND_COLORS = Object.freeze([
  '#8f6ce0',
  '#4f7be6',
  '#2fa3c4',
  '#3ca668',
  '#89b842',
  '#c99c3c',
  '#cf5955',
]);

export const EQ_ACTION = Object.freeze({
  EQUALIZE: 0,
  SEPARATE: 1,
  REMOVE_RESONANCES: 2,
  TOGGLE_ANALYZE_SOURCE: 3,
  TOGGLE_ANALYZE_TARGET: 4,
  SWAP_SOURCE_TARGET: 5,
  RESET_ANALYSIS: 6,
  SWAP_GAINS: 7,
  INVERT_GAINS: 8,
  RESET_BANDS: 9,
  LOAD_PROFILE_0: 10,
  LOAD_PROFILE_1: 11,
  LOAD_PROFILE_2: 12,
  LOAD_PROFILE_3: 13,
  LOAD_PROFILE_4: 14,
  LOAD_PROFILE_5: 15,
});

export const EQ_SOURCE_PROFILES = engineLabels('EQ_SOURCE_PROFILE');

export const EQ_DETECTOR_MODES = engineLabels('EQ_DETECTOR_MODE');

export const EQ_TRANSFER_SHAPES = engineLabels('EQ_TRANSFER_SHAPE');

export const EQ_MOD_TYPES = engineLabels('EQ_MOD_TYPE');

export const EQ_MOD_TARGETS = engineLabels('EQ_MOD_TARGET');

// Matches crates/dsp/src/dynamic_eq/mod.rs BandChannel (0=Both, 1=LeftOrMid, 2=RightOrSide)
export const EQ_BAND_CHANNELS = engineLabels('EQ_BAND_CHANNEL');

// Logarithmic 20 Hz..20 kHz mapping of the engine (math::norm_to_freq / freq_to_norm)
export function normToFreq(t) {
  return _pmEx.engine_norm_to_freq(Number(t) || 0);
}

export function freqToNorm(hz) {
  return _pmEx.engine_freq_to_norm(Number(hz) || 20);
}

export function freqToNoteName(hz) {
  const f = Number(hz);
  if (!Number.isFinite(f) || f <= 0) return '--';
  return noteName(69 + 12 * Math.log2(f / 440));
}

// Pitch class names and MIDI note names of the engine (crates/dsp/src/labels.rs)
export const NOTE_CLASS_NAMES = engineLabels('NOTE_CLASS');
const _pmNoteNames = engineLabels('NOTE');
export function noteName(midi) {
  return _pmNoteNames[Math.round(Number(midi))] || '--';
}

// Filled from the engine tables by installEngineTables(), before any UI mounts.
export const PARAM_META = {};
export const MOD_DEST_IDS = [];
export const MOD_DEST_GROUPS = [];
// Named telemetry offsets (crates/dsp/src/telemetry.rs), e.g. TELE.meterOutL
export const TELE = {};
// Filter type menu: [{ label, types: [{ id, name, v }] }], v = label of the type's VAR knob
export const FILTER_TYPE_GROUPS = [];
export const FILTER_TYPE_ORDER = [];
// Factory FX module presets: [{ index, module, name }]
export const FX_MODULE_PRESET_LIST = [];
export const EQ_EDGE_SLOPES = [];
export const EQ_BAND_SLOPES = [];

const _PM_KINDS = ['float', 'int', 'enum', 'bool'];
const _PM_T = { PARAMS: 0, UNITS: 1, FX_MODULES: 2, TELEMETRY: 3, FILTER_TYPES: 4, FX_MODULE_PRESETS: 5, EQ_EDGE: 6, EQ_BAND: 7, PRESETS: 16, PARAM_IDS: 17, LABELS: 18, MOD_DEST_GROUPS: 19 };
let _pmEx = null;

function _pmTable(ex, kind) {
  const p = ex.engine_table_ptr(kind);
  const n = ex.engine_table_len(kind);
  const tp = ex.engine_table_text_ptr(kind);
  const tn = ex.engine_table_text_len(kind);
  const nums = n ? new Float64Array(ex.memory.buffer, p, n).slice() : new Float64Array(0);
  const text = tn ? new TextDecoder().decode(new Uint8Array(ex.memory.buffer, tp, tn).slice()).split('\n') : [];
  return { nums, text };
}

function _pmInstallParams(ex) {
  const units = _pmTable(ex, _PM_T.UNITS).text;
  const { nums, text } = _pmTable(ex, _PM_T.PARAMS);
  for (let i = 0; i * 8 < nums.length; i++) {
    const r = i * 8;
    const flags = nums[r + 6];
    const id = nums[r];
    PARAM_META[id] = Object.freeze({
      id,
      name: text[i],
      min: nums[r + 1],
      max: nums[r + 2],
      default: nums[r + 3],
      step: nums[r + 4],
      unit: units[nums[r + 5]] || '',
      log: !!(flags & 4),
      type: _PM_KINDS[flags & 3],
      mod: !!(flags & 8),
      fxSwitch: !!(flags & 16),
      taper: nums[r + 7],
    });
  }
  Object.freeze(PARAM_META);
}

function _pmInstallMenus(ex) {
  FX_MODULE_NAMES.push(..._pmTable(ex, _PM_T.FX_MODULES).text);
  const tl = _pmTable(ex, _PM_T.TELEMETRY);
  tl.text.forEach((k, i) => {
    TELE[k] = tl.nums[i];
  });
  const ft = _pmTable(ex, _PM_T.FILTER_TYPES);
  const info = ft.text.map((line) => line.split('\t'));
  FILTER_TYPE_NAMES.push(...info.map((row) => row[0]));
  ft.nums.forEach((id) => {
    const [name, label, v] = info[id];
    let g = FILTER_TYPE_GROUPS[FILTER_TYPE_GROUPS.length - 1];
    if (!g || g.label !== label) FILTER_TYPE_GROUPS.push((g = { label, types: [] }));
    const t = Object.freeze({ id, name, v });
    g.types.push(t);
    FILTER_TYPE_ORDER.push(t);
  });
  const mp = _pmTable(ex, _PM_T.FX_MODULE_PRESETS);
  mp.text.forEach((name, index) => FX_MODULE_PRESET_LIST.push(Object.freeze({ index, module: mp.nums[index], name })));
  EQ_EDGE_SLOPES.push(..._pmTable(ex, _PM_T.EQ_EDGE).nums);
  EQ_BAND_SLOPES.push(..._pmTable(ex, _PM_T.EQ_BAND).nums);
  [FX_MODULE_NAMES, FILTER_TYPE_GROUPS, FILTER_TYPE_ORDER, FX_MODULE_PRESET_LIST, EQ_EDGE_SLOPES, EQ_BAND_SLOPES, TELE].forEach(Object.freeze);
}

// Parameter ids, option labels, note names and factory preset names (crates/wasm/src/ui_tables.rs)
function _pmInstallNames(ex) {
  const ids = _pmTable(ex, _PM_T.PARAM_IDS);
  ids.text.forEach((key, i) => {
    const dot = key.indexOf('.');
    engineIds(key.slice(0, dot))[key.slice(dot + 1)] = ids.nums[i];
  });
  const seen = new Set();
  _pmTable(ex, _PM_T.LABELS).text.forEach((line) => {
    const [key, ...labels] = line.split('\t');
    seen.add(key);
    engineLabels(key).push(...labels);
  });
  const missing = Object.keys(_pmLabelLists).filter((k) => !seen.has(k));
  if (!ids.text.length) missing.push('parameter ids');
  if (missing.length) throw new Error(`Engine tables lack ${missing.join(', ')}`);
  _pmTable(ex, _PM_T.PRESETS).text.forEach((line) => {
    const [name, category] = line.split('\t');
    PRESET_NAMES.push(name);
    PRESET_CATEGORIES.push(category);
  });
  const targets = engineLabels('SC_TARGET');
  for (let m = 0; m * 2 + 1 < targets.length; m++) SC_TARGET_NAMES.push(Object.freeze([targets[m * 2], targets[m * 2 + 1]]));
  engineLabels('SC_AUDIO_SOURCE').forEach((name, i) => SC_AUDIO_SOURCES.push(Object.freeze([i, name])));
  Object.values(_pmIdSets).forEach(Object.freeze);
  Object.values(_pmLabelLists).forEach(Object.freeze);
  [PRESET_NAMES, PRESET_CATEGORIES, FILTER_TYPE_NAMES, SC_TARGET_NAMES, SC_AUDIO_SOURCES].forEach(Object.freeze);
}

// Reads the engine's metadata tables (any instance of the wasm module). Safe to call more than once.
export function installEngineTables(ex) {
  if (_pmEx) return;
  _pmEx = ex;
  _mx = ex;
  MOD_SLOT_COUNT = ex.mod_slot_count();
  _pmInstallParams(ex);
  _pmInstallMenus(ex);
  _pmInstallNames(ex);
  const dg = _pmTable(ex, _PM_T.MOD_DEST_GROUPS);
  const groups = dg.text.map(() => []);
  for (let i = 0; i + 1 < dg.nums.length; i += 2) {
    MOD_DEST_IDS.push(dg.nums[i]);
    groups[dg.nums[i + 1]].push(dg.nums[i]);
  }
  MOD_DEST_IDS.sort((x, y) => x - y);
  dg.text.forEach((label, g) => MOD_DEST_GROUPS.push(Object.freeze([label, Object.freeze(groups[g])])));
  Object.freeze(MOD_DEST_IDS);
  Object.freeze(MOD_DEST_GROUPS);
}

export function filterTypeInfo(id) {
  const n = Math.round(Number(id)) || 0;
  return FILTER_TYPE_ORDER.find((t) => t.id === n) || FILTER_TYPE_ORDER[0];
}

export function modDestName(id) {
  const n = Number(id) | 0;
  if (!n) return 'None';
  if (n === 4) return 'Pitch (All)';
  return PARAM_META[n] ? PARAM_META[n].name : `Param ${n}`;
}

export function formatParamValue(id, val) {
  const m = PARAM_META[id];
  const v = Number(val);
  if (!Number.isFinite(v)) return '--';
  if (!m) return v.toFixed(2);

  if (m.type === 'bool') {
    return v >= 0.5 ? 'ON' : 'OFF';
  }
  if (m.unit === 'Hz') {
    if (v >= 1000) return (v / 1000).toFixed(v >= 10000 ? 1 : 2) + ' kHz';
    return (v >= 100 ? v.toFixed(0) : v.toFixed(1)) + ' Hz';
  }
  if (m.unit === 'ms') {
    if (id >= 500 && id <= 709) {
      const k = (id - 500) % 30;
      if ((k === 11 || k === 12) && v <= 0.01) return 'Auto';
    }
    if (v >= 1000) return (v / 1000).toFixed(2) + ' s';
    return (v >= 100 ? v.toFixed(0) : v.toFixed(1)) + ' ms';
  }
  if (m.unit === 'dB') {
    if (id >= 500 && id <= 709 && (id - 500) % 30 === 9 && v <= -59.9) {
      return 'Silence';
    }
    return (v > 0 ? '+' : '') + v.toFixed(2) + ' dB';
  }
  if (m.unit === '%') {
    if (id === 407) return v.toFixed(1) + '%'; // Smoothness already 0..20
    return Math.round(v * 100) + '%';
  }
  if (m.unit === 'deg') {
    return Math.round(v * 360) + '°';
  }
  if (m.unit === 'st' || m.unit === 'oct' || m.unit === 'ct') {
    const r = m.type === 'int' ? Math.round(v) : Number(v.toFixed(1));
    return (r > 0 ? '+' : '') + r + ' ' + m.unit;
  }
  if (m.unit === 'dB/oct') {
    return Math.round(v) + ' dB/oct';
  }
  if (m.unit === 'Q') {
    return v.toFixed(2);
  }
  if (m.unit === 'BPM') {
    return v.toFixed(1) + ' BPM';
  }
  if (m.type === 'int') {
    return String(Math.round(v));
  }
  return v.toFixed(2);
}

// Shared Touch-First Rotary Knob Widget (the reference synth & Melda compatible)
// Uses pointerdown + setPointerCapture, touch-action: none, double-tap reset, Shift fine-drag,
// and glowing cyan (#2ba6e1) modulation ring!
export function createKnob(container, opts) {
  const options = opts || {};
  const min = Number.isFinite(options.min) ? options.min : 0;
  const max = Number.isFinite(options.max) ? options.max : 1;
  const isLog = !!options.log && min > 0 && max > min;
  // Power taper: value = min + (max - min) * t^taper (the LFO Hz knob is 100 * t^4)
  const taper = !isLog && options.taper > 1 ? options.taper : 1;
  const defaultVal = Number.isFinite(options.defaultVal)
    ? options.defaultVal
    : Number.isFinite(options.value)
      ? options.value
      : (min + max) * 0.5;
  let currentVal = Number.isFinite(options.value) ? options.value : defaultVal;
  let modRange = null; // engine mod view entry: { lo, hi, cur, active } in knob fractions from the value
  let modColor = null;
  const accentColor = options.color || '#2ba6e1';
  const size = options.size || 46;
  const bipolar = min < 0 && max > 0;

  const clampVal = (v) => Math.max(min, Math.min(max, v));
  const valToNorm = (v) => {
    const cv = clampVal(v);
    if (isLog) {
      return Math.log(cv / min) / Math.log(max / min);
    }
    return Math.pow((cv - min) / (max - min || 1), 1 / taper);
  };
  const normToVal = (t) => {
    const ct = Math.max(0, Math.min(1, t));
    if (isLog) {
      return min * Math.pow(max / min, ct);
    }
    return min + Math.pow(ct, taper) * (max - min);
  };

  const defaultFormat = (v) => {
    if (typeof options.format === 'function') return options.format(v);
    const u = options.unit || '';
    if (u === 'Hz') return v >= 1000 ? (v / 1000).toFixed(2) + 'k' : (v >= 100 ? Math.round(v) : v.toFixed(1)) + 'Hz';
    if (u === 'ms') return v >= 1000 ? (v / 1000).toFixed(2) + 's' : Math.round(v) + 'ms';
    if (u === 'dB') return (v > 0 ? '+' : '') + v.toFixed(1) + 'dB';
    if (u === '%') return Math.round(v * 100) + '%';
    if (u === 'deg') return Math.round(v * 360) + '°';
    if (u === 'st' || u === 'ct' || u === 'oct') return (v > 0 ? '+' : '') + (Math.round(v * 10) / 10) + u;
    return Math.abs(max - min) >= 10 ? v.toFixed(1) : v.toFixed(2);
  };

  const root = document.createElement('div');
  root.className = 'knob-widget' + (options.className ? ' ' + options.className : '');
  root.style.setProperty('--knob-accent', accentColor);

  const dialWrap = document.createElement('div');
  dialWrap.className = 'knob-dial';
  dialWrap.style.width = size + 'px';
  dialWrap.style.height = size + 'px';
  dialWrap.style.touchAction = 'none';
  dialWrap.setAttribute('role', 'slider');
  dialWrap.setAttribute('aria-label', options.label || 'Knob');
  dialWrap.setAttribute('aria-valuemin', String(min));
  dialWrap.setAttribute('aria-valuemax', String(max));
  dialWrap.setAttribute('aria-valuenow', String(currentVal));
  dialWrap.tabIndex = 0;

  const svgNS = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(svgNS, 'svg');
  svg.setAttribute('viewBox', '0 0 60 60');
  svg.setAttribute('class', 'knob-svg');

  const cx = 30;
  const cy = 30;
  const rTrack = 24;
  const rMod = 27.5;
  const startDeg = 135;
  const sweepDeg = 270;

  const polar = (radius, deg) => {
    const rad = (deg * Math.PI) / 180;
    return [cx + radius * Math.cos(rad), cy + radius * Math.sin(rad)];
  };
  const arcPath = (radius, a0, a1) => {
    const diff = a1 - a0;
    if (Math.abs(diff) < 0.1) return '';
    const s = Math.min(a0, a1);
    const e = Math.max(a0, a1);
    const [x0, y0] = polar(radius, s);
    const [x1, y1] = polar(radius, e);
    const large = e - s > 180 ? 1 : 0;
    return `M ${x0.toFixed(2)} ${y0.toFixed(2)} A ${radius} ${radius} 0 ${large} 1 ${x1.toFixed(2)} ${y1.toFixed(2)}`;
  };

  const trackBg = document.createElementNS(svgNS, 'path');
  trackBg.setAttribute('d', arcPath(rTrack, startDeg, startDeg + sweepDeg));
  trackBg.setAttribute('class', 'knob-track-bg');

  const trackVal = document.createElementNS(svgNS, 'path');
  trackVal.setAttribute('class', 'knob-track-val');
  trackVal.setAttribute('stroke', accentColor);

  const modRing = document.createElementNS(svgNS, 'path');
  modRing.setAttribute('class', 'knob-mod-ring');
  modRing.setAttribute('stroke', '#2ba6e1');

  const capBg = document.createElementNS(svgNS, 'circle');
  capBg.setAttribute('cx', '30');
  capBg.setAttribute('cy', '30');
  capBg.setAttribute('r', '18');
  capBg.setAttribute('class', 'knob-cap');

  const pointer = document.createElementNS(svgNS, 'line');
  pointer.setAttribute('class', 'knob-pointer');
  pointer.setAttribute('stroke', '#eefdff');
  pointer.setAttribute('stroke-width', '2.4');
  pointer.setAttribute('stroke-linecap', 'round');

  const modDot = document.createElementNS(svgNS, 'circle');
  modDot.setAttribute('r', '2.5');
  modDot.setAttribute('fill', '#8bcaf3');
  modDot.setAttribute('class', 'knob-mod-dot');
  modDot.style.display = 'none';

  svg.appendChild(trackBg);
  svg.appendChild(trackVal);
  svg.appendChild(modRing);
  svg.appendChild(capBg);
  svg.appendChild(pointer);
  svg.appendChild(modDot);
  dialWrap.appendChild(svg);

  const labelEl = document.createElement('div');
  labelEl.className = 'knob-label';
  labelEl.textContent = options.label || '';

  const valEl = document.createElement('div');
  valEl.className = 'knob-value';

  if (options.label) root.appendChild(labelEl);
  root.appendChild(dialWrap);
  root.appendChild(valEl);

  if (container) container.appendChild(root);

  const render = () => {
    const t = valToNorm(currentVal);
    const angle = startDeg + t * sweepDeg;
    const anchorT = bipolar ? valToNorm(0) : 0;
    const anchorAngle = startDeg + anchorT * sweepDeg;
    trackVal.setAttribute('d', arcPath(rTrack, anchorAngle, angle));

    const [px0, py0] = polar(6, angle);
    const [px1, py1] = polar(16.5, angle);
    pointer.setAttribute('x1', px0.toFixed(2));
    pointer.setAttribute('y1', py0.toFixed(2));
    pointer.setAttribute('x2', px1.toFixed(2));
    pointer.setAttribute('y2', py1.toFixed(2));

    if (modRange) {
      const at = (o) => startDeg + Math.max(0, Math.min(1, t + o)) * sweepDeg;
      modRing.setAttribute('d', arcPath(rMod, at(modRange.lo), at(modRange.hi)));
      modRing.style.display = '';
      modRing.style.opacity = modRange.active ? '' : '0.35';
      if (Number.isFinite(modRange.cur)) {
        const [dx, dy] = polar(rMod, at(modRange.cur));
        modDot.setAttribute('cx', dx.toFixed(2));
        modDot.setAttribute('cy', dy.toFixed(2));
        modDot.style.display = '';
      } else {
        modDot.style.display = 'none';
      }
    } else {
      modRing.setAttribute('d', '');
      modRing.style.display = 'none';
      modDot.style.display = 'none';
    }

    valEl.textContent = defaultFormat(currentVal);
    dialWrap.setAttribute('aria-valuenow', String(currentVal));
  };

  let dragging = false;
  let startY = 0;
  let startX = 0;
  let startNorm = 0;
  let lastTapTime = 0;
  let pressTimer = null;
  let pressMoved = false;
  const assign = options.modAssign || null;
  const clearPress = () => {
    if (pressTimer) {
      clearTimeout(pressTimer);
      pressTimer = null;
    }
  };

  const commitValue = (nextVal, emit) => {
    const clamped = clampVal(nextVal);
    currentVal = clamped;
    render();
    if (emit && typeof options.onChange === 'function') {
      options.onChange(clamped);
    }
  };

  dialWrap.addEventListener('pointerdown', (e) => {
    if (e.button !== 0 && e.pointerType === 'mouse') return;
    e.preventDefault();
    const now = performance.now();
    if (assign && typeof assign.onLongPress === 'function') {
      pressMoved = false;
      clearPress();
      pressTimer = setTimeout(() => {
        pressTimer = null;
        if (pressMoved) return;
        dragging = false;
        dialWrap.classList.remove('is-dragging');
        if (typeof options.onEnd === 'function') options.onEnd();
        assign.onLongPress(dialWrap);
      }, 520);
    }
    const resetClick = e.ctrlKey || e.metaKey || e.altKey;
    if (now - lastTapTime < 280 || resetClick) {
      lastTapTime = 0;
      clearPress();
      if (!resetClick && assign && typeof assign.onTypeValue === 'function') {
        setTimeout(() => assign.onTypeValue(), 0);
        return;
      }
      if (typeof options.onStart === 'function') options.onStart();
      commitValue(defaultVal, true);
      if (typeof options.onEnd === 'function') options.onEnd();
      return;
    }
    lastTapTime = now;
    dragging = true;
    startY = e.clientY;
    startX = e.clientX;
    startNorm = valToNorm(currentVal);
    try {
      dialWrap.setPointerCapture(e.pointerId);
    } catch (_) {
      // Ignore if pointer capture unavailable in synthetic tests
    }
    dialWrap.classList.add('is-dragging');
    if (typeof options.onStart === 'function') options.onStart();
  });

  dialWrap.addEventListener('pointermove', (e) => {
    if (!dragging) return;
    e.preventDefault();
    const sens = e.shiftKey ? 750 : 140;
    const dy = startY - e.clientY + (e.clientX - startX);
    if (Math.abs(dy) > 6) {
      pressMoved = true;
      clearPress();
    }
    const nextT = Math.max(0, Math.min(1, startNorm + dy / sens));
    commitValue(normToVal(nextT), true);
  });

  const endDrag = (e) => {
    clearPress();
    if (!dragging) return;
    dragging = false;
    dialWrap.classList.remove('is-dragging');
    try {
      dialWrap.releasePointerCapture(e.pointerId);
    } catch (_) {
      // Ignore
    }
    if (typeof options.onEnd === 'function') options.onEnd();
  };

  dialWrap.addEventListener('pointerup', endDrag);
  dialWrap.addEventListener('pointercancel', endDrag);
  dialWrap.addEventListener('contextmenu', (e) => {
    if (assign && typeof assign.onLongPress === 'function') {
      e.preventDefault();
      assign.onLongPress(dialWrap);
    }
  });
  dialWrap.addEventListener('dblclick', (e) => {
    e.preventDefault();
    if (assign && typeof assign.onTypeValue === 'function') return;
    if (typeof options.onStart === 'function') options.onStart();
    commitValue(defaultVal, true);
    if (typeof options.onEnd === 'function') options.onEnd();
  });

  dialWrap.addEventListener('wheel', (e) => {
    e.preventDefault();
    const stepNorm = (e.shiftKey ? 0.005 : 0.03) * (e.deltaY < 0 ? 1 : -1);
    const nextT = Math.max(0, Math.min(1, valToNorm(currentVal) + stepNorm));
    commitValue(normToVal(nextT), true);
  }, { passive: false });

  dialWrap.addEventListener('keydown', (e) => {
    const step = e.shiftKey ? 0.01 : 0.05;
    if (e.key === 'ArrowUp' || e.key === 'ArrowRight') {
      e.preventDefault();
      commitValue(normToVal(valToNorm(currentVal) + step), true);
    } else if (e.key === 'ArrowDown' || e.key === 'ArrowLeft') {
      e.preventDefault();
      commitValue(normToVal(valToNorm(currentVal) - step), true);
    }
  });

  render();

  return {
    el: root,
    setValue(v) {
      if (Number.isFinite(v)) {
        currentVal = clampVal(v);
        render();
      }
    },
    setModulation(m, color) {
      const c = color || '#2ba6e1';
      const eq = (x, y) => x === y || (x !== x && y !== y);
      const same = (a, b) => (!a && !b) || (a && b && eq(a.lo, b.lo) && eq(a.hi, b.hi) && eq(a.cur, b.cur) && a.active === b.active);
      if (same(m, modRange) && c === modColor) return;
      modRange = m ? { lo: m.lo, hi: m.hi, cur: m.cur, active: m.active } : null;
      if (c !== modColor) modRing.setAttribute('stroke', (modColor = c));
      render();
    },
    dial: dialWrap,
    getValue() {
      return currentVal;
    },
  };
}
