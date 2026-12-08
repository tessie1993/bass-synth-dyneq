// Page-side names for parameter ids and options, plus the shared knob widget. Nothing here is the source of truth:
// Ids, option labels and metadata come from the Rust engine tables (crates/wasm/src/tables.rs, ui_tables.rs)

// Id sets, option label lists and record layouts are filled from the Rust engine tables by installRustTables(),
// before any UI mounts.
const _pmIdSets = {};
const _pmLabelLists = {};
const _pmLayouts = {};
export function rustIds(group) {
  return _pmIdSets[group] || (_pmIdSets[group] = {});
}
export function rustLabels(key) {
  return _pmLabelLists[key] || (_pmLabelLists[key] = []);
}
// Field names of float record `name`, in buffer order
export function rustLayout(name) {
  return _pmLayouts[name] || (_pmLayouts[name] = []);
}

// Named parameter ids (crates/dsp/src/param_ids.rs), e.g. PARAM_ID.BPM
export const PARAM_ID = rustIds('PARAM_ID');

// Parameter addresses of the Rust engine (crates/wasm/src/ids.rs)
export const oscParam = (osc, k) => _pmEx.param_id_osc(osc, k);
export const envParam = (env, k) => _pmEx.param_id_env(env, k);
export const lfoParam = (lfo, k) => _pmEx.param_id_lfo(lfo, k);
export const lfoExtParam = (lfo, k) => _pmEx.param_id_lfo_ext(lfo, k);
export const lfoAuxParam = (lfo, k) => _pmEx.param_id_lfo_aux(lfo, k);
export const lfoBusParam = (lfo, k) => _pmEx.param_id_lfo_bus(lfo, k);
export const macroParam = (m) => _pmEx.param_id_macro(m);
export const eqBandParam = (band, k) => _pmEx.param_id_eq_band(band, k);
export const eqHarmDynFundParam = (band) => _pmEx.param_id_eq_harm_fund(band);
export const eqModParam = (mod, k) => _pmEx.param_id_eq_mod(mod, k);
export const scParam = (m, f) => _pmEx.param_id_sc(m, f);
export const envSourceId = (e) => _pmEx.source_id_env(e);
export const lfoSourceId = (l) => _pmEx.source_id_lfo(l);
export const macroSourceId = (m) => _pmEx.source_id_macro(m);
export let NUM_ENVS = 0;
export let NUM_LFOS = 0;
export let NUM_MACROS = 0;
// Matrix layout and destinations come from the Rust engine (crates/wasm/src/matrix.rs), bound by installRustTables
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

// Canonical Enum Lists
// Factory preset names and categories (crates/dsp/src/presets.rs), in preset index order
export const PRESET_NAMES = [];
export const PRESET_CATEGORIES = [];

export const WT_BANK_NAMES = rustLabels('WT_BANK');

export const SAMPLE_BANK_NAMES = rustLabels('SAMPLE_BANK');

export const SAMPLE_LOOP_NAMES = rustLabels('SAMPLE_LOOP');

export const OSC_MODE_NAMES = rustLabels('OSC_MODE');

export const WARP_MODE_NAMES = rustLabels('WARP_MODE');

export const OSC_ROUTE_NAMES = rustLabels('OSC_ROUTE');

export const MIX_CHANNEL_NAMES = rustLabels('MIX_CHANNEL');
export const MIX_PARAM = rustIds('MIX_PARAM');

export const SUB_SHAPE_NAMES = rustLabels('SUB_SHAPE');

export const NOISE_TYPE_NAMES = rustLabels('NOISE_TYPE');

// Filter type names in type id order (Rust filter::FILTER_TYPE_INFO)
export const FILTER_TYPE_NAMES = [];

export const STEAL_PRIORITY_NAMES = rustLabels('STEAL_PRIORITY');

export const LFO_SYNC_DIV_NAMES = rustLabels('LFO_SYNC_DIV');

export const DIST_TYPE_NAMES = rustLabels('DIST_TYPE');

export const MOD_SOURCE_NAMES = rustLabels('MOD_SOURCE');

// Sidechain field offsets within a module (crates/dsp/src/sidechain.rs F_*)
export const SC_F = Object.freeze({
  MODE: 0, SRC: 1, AMOUNT: 2, ATTACK: 3, RELEASE: 4, HP: 5, LP: 6, TARGET: 7,
  LISTEN: 8, GAIN: 9, DURATION: 10, SHAPE: 11, DEPTH: 12, RECOVERY: 13, SMOOTH: 14, THRESH: 15,
});
export let SC_EQ_SRC = 0;
export let SC_EQ_LISTEN = 0;
export const SC_MODE_NAMES = rustLabels('SC_MODE');
export const SC_SHAPE_NAMES = rustLabels('SC_SHAPE');
export const SC_DURATION_NAMES = rustLabels('SC_DURATION');
// TARGET per module: [main, param]; 2 is always the module output
export const SC_TARGET_NAMES = [];
// [source id, name] of the audio sidechain sources
export const SC_AUDIO_SOURCES = [];

export const UNISON_STACK_NAMES = rustLabels('UNISON_STACK');

export let MOD_SLOT_COUNT = 0;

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

// Source ids the source menu lists first (crates/wasm/src/ui_tables.rs SOURCE_MENU)
export const MOD_SOURCE_ORDER = [];

// Rack module names in module id order (Rust param_meta::FX_MODULE_NAMES)
export const FX_MODULE_NAMES = [];
export const FX_SPLIT_NAMES = rustLabels('FX_SPLIT');

// 0 not a destination, 1 continuous, 2 button or selector (Rust: matrix::dest_kind)
export function isModDest(id) {
  return _mx.mod_dest_kind(Number(id) >>> 0) !== 0;
}

// Colour token of a source's family (Rust: mod_source_group); styles/app.css defines the tokens
const _PM_SOURCE_TOKENS = ['--mod-off', '--mod-env', '--mod-lfo', '--mod-macro', '--mod-key', '--mod-eq', '--mod-osc'];
export function modSourceGroup(src) {
  return _mx.mod_source_group(Number(src) >>> 0);
}
export function modSourceColor(src) {
  return `var(${_PM_SOURCE_TOKENS[modSourceGroup(src)] || '--mod-key'})`;
}
// Macro index of a source, -1 for any other source (Rust: mod_macro_of)
export function macroOfSource(src) {
  return _mx.mod_macro_of(Number(src) >>> 0);
}
// Source a module label carries (Rust: mod_module_source): kind 0 OSC, 1 SUB, 2 NOISE, 3 FILTER
export function moduleSourceId(kind, index) {
  return _mx.mod_module_source(kind >>> 0, index >>> 0);
}

// Source of macro m (Rust: mod_macro_source), 0 when there is none
export function macroSource(m) {
  return _mx.mod_macro_source(Number(m) >>> 0);
}
// Index of a source within its family (envelope, LFO or macro number from 0), -1 otherwise (Rust: mod_source_index)
export function modSourceIndex(src) {
  return _mx.mod_source_index(Number(src) >>> 0);
}
// A tap while one end of a link is armed (Rust: mod_arm_tap): kinds 1 source, 2 control; 0 ignore, 1 link, 2 re-arm
export function modArmTap(armedKind, armedId, tapKind, tapId) {
  return _mx.mod_arm_tap(armedKind >>> 0, Number(armedId) >>> 0, tapKind >>> 0, Number(tapId) >>> 0);
}

// Floats per row of mod_source_rows / mod_dest_rows
export function modRowStride() {
  return _mx.mod_row_stride();
}

// Controls that show modulation, by destination param id: { el, setModulation(ring, color), setModHandle? }
export const MOD_KNOBS = new Map();
export function registerModKnob(id, inst) {
  const pid = Number(id);
  if (!MOD_KNOBS.has(pid)) MOD_KNOBS.set(pid, []);
  const list = MOD_KNOBS.get(pid);
  if (list.indexOf(inst) >= 0) return inst;
  list.push(inst);
  if (inst.el) {
    inst.el.dataset.paramId = String(pid);
    inst.el.classList.toggle('is-mod-dest', isModDest(pid));
  }
  return inst;
}

// Dynamic EQ Enums & Constants
export const EQ_FILTER_TYPE_NAMES = rustLabels('EQ_FILTER_TYPE');

export const EQ_BAND_COLORS = Object.freeze([
  '#8f6ce0',
  '#4f7be6',
  '#2fa3c4',
  '#3ca668',
  '#89b842',
  '#c99c3c',
  '#cf5955',
]);

// Actions of engine_eq_action, by name
export const EQ_ACTION = rustIds('EQ_ACTION');

export const EQ_SOURCE_PROFILES = rustLabels('EQ_SOURCE_PROFILE');

export const EQ_DETECTOR_MODES = rustLabels('EQ_DETECTOR_MODE');

export const EQ_TRANSFER_SHAPES = rustLabels('EQ_TRANSFER_SHAPE');

export const EQ_MOD_TYPES = rustLabels('EQ_MOD_TYPE');

export const EQ_MOD_TARGETS = rustLabels('EQ_MOD_TARGET');

// Matches crates/dsp/src/dynamic_eq/mod.rs BandChannel (0=Both, 1=LeftOrMid, 2=RightOrSide)
export const EQ_BAND_CHANNELS = rustLabels('EQ_BAND_CHANNEL');

// Logarithmic 20 Hz..20 kHz mapping of the Rust engine (math::norm_to_freq / freq_to_norm)
export function normToFreq(t) {
  return _pmEx.engine_norm_to_freq(Number(t) || 0);
}

export function freqToNorm(hz) {
  return _pmEx.engine_freq_to_norm(Number(hz) || 20);
}

export function freqToNoteName(hz) {
  return _pmUiText(_pmEx.freq_note_name(Number(hz)));
}

// Pitch class names and MIDI note names of the Rust engine (crates/dsp/src/labels.rs)
export const NOTE_CLASS_NAMES = rustLabels('NOTE_CLASS');
const _pmNoteNames = rustLabels('NOTE');
export function noteName(midi) {
  return _pmNoteNames[Math.round(Number(midi))] || '--';
}

// Filled from the Rust engine tables by installRustTables(), before any UI mounts.
export const PARAM_META = {};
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

const _PM_T = { PARAMS: 0, UNITS: 1, FX_MODULES: 2, TELEMETRY: 3, FILTER_TYPES: 4, FX_MODULE_PRESETS: 5, EQ_EDGE: 6, EQ_BAND: 7, PRESETS: 16, PARAM_IDS: 17, LABELS: 18, MOD_DEST_GROUPS: 19, LAYOUTS: 20 };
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
  const fields = rustLayout('PARAM_ROW');
  const bit = rustIds('PARAM_FLAG');
  const kinds = Object.entries(rustIds('PARAM_KIND'));
  text.forEach((name, i) => {
    const row = {};
    fields.forEach((f, k) => {
      row[f] = nums[i * fields.length + k];
    });
    const { flags, unit, ...m } = row;
    PARAM_META[m.id] = Object.freeze({
      ...m,
      name,
      unit: units[unit] || '',
      type: kinds.find((k) => k[1] === (flags & bit.kind))[0],
      log: !!(flags & bit.log),
      mod: !!(flags & bit.mod),
      fxSwitch: !!(flags & bit.fxSwitch),
    });
  });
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
  [FX_MODULE_NAMES, FILTER_TYPE_NAMES, FILTER_TYPE_GROUPS, FILTER_TYPE_ORDER, FX_MODULE_PRESET_LIST, EQ_EDGE_SLOPES, EQ_BAND_SLOPES, TELE].forEach(Object.freeze);
}

// Parameter ids, option labels, note names and factory preset names (crates/wasm/src/ui_tables.rs)
function _pmInstallNames(ex) {
  const ids = _pmTable(ex, _PM_T.PARAM_IDS);
  ids.text.forEach((key, i) => {
    const dot = key.indexOf('.');
    rustIds(key.slice(0, dot))[key.slice(dot + 1)] = ids.nums[i];
  });
  const seen = new Set();
  [[_PM_T.LABELS, rustLabels], [_PM_T.LAYOUTS, rustLayout]].forEach(([kind, list]) => {
    _pmTable(ex, kind).text.forEach((line) => {
      const [key, ...names] = line.split('\t');
      seen.add(key);
      list(key).push(...names);
    });
  });
  const missing = Object.keys({ ..._pmLabelLists, ..._pmLayouts }).filter((k) => !seen.has(k));
  if (!ids.text.length) missing.push('parameter ids');
  if (missing.length) throw new Error(`Rust tables lack ${missing.join(', ')}`);
  _pmTable(ex, _PM_T.PRESETS).text.forEach((line) => {
    const [name, category] = line.split('\t');
    PRESET_NAMES.push(name);
    PRESET_CATEGORIES.push(category);
  });
  const targets = rustLabels('SC_TARGET');
  for (let m = 0; m * 2 + 1 < targets.length; m++) SC_TARGET_NAMES.push(Object.freeze([targets[m * 2], targets[m * 2 + 1]]));
  rustLabels('SC_AUDIO_SOURCE').forEach((name, i) => SC_AUDIO_SOURCES.push(Object.freeze([i, name])));
  Object.values(_pmIdSets).forEach(Object.freeze);
  Object.values(_pmLabelLists).forEach(Object.freeze);
  Object.values(_pmLayouts).forEach(Object.freeze);
  [PRESET_NAMES, PRESET_CATEGORIES, SC_TARGET_NAMES, SC_AUDIO_SOURCES].forEach(Object.freeze);
}

// Reads the Rust engine's metadata tables (any instance of the wasm module). Safe to call more than once.
export function installRustTables(ex) {
  if (_pmEx) return;
  _pmEx = ex;
  _mx = ex;
  MOD_SLOT_COUNT = ex.mod_slot_count();
  _pmInstallNames(ex);
  _pmInstallParams(ex);
  _pmInstallMenus(ex);
  ({ ENVS: NUM_ENVS, LFOS: NUM_LFOS, MACROS: NUM_MACROS } = rustIds('COUNT'));
  ({ SC_EQ_SRC, SC_EQ_LISTEN } = PARAM_ID);
  MOD_SOURCE_ORDER.push(...Object.values(rustIds('MOD_SOURCE_MENU')));
  Object.freeze(MOD_SOURCE_ORDER);
  const dg = _pmTable(ex, _PM_T.MOD_DEST_GROUPS);
  const groups = dg.text.map(() => []);
  for (let i = 0; i + 1 < dg.nums.length; i += 2) groups[dg.nums[i + 1]].push(dg.nums[i]);
  dg.text.forEach((label, g) => MOD_DEST_GROUPS.push(Object.freeze([label, Object.freeze(groups[g])])));
  Object.freeze(MOD_DEST_GROUPS);
}

export function filterTypeInfo(id) {
  const n = Math.round(Number(id)) || 0;
  return FILTER_TYPE_ORDER.find((t) => t.id === n) || FILTER_TYPE_ORDER[0];
}

export function modDestName(id) {
  return _pmUiText(_pmEx.param_dest_name(Number(id) >>> 0));
}

// Shared rotary knob: pointer capture, double-tap reset, Shift fine-drag. A knob bound to a param (paramId) is a
// modulation destination when the Rust engine says so: ring, depth handle and menu come from mod-assign.js.
// onReset: the Rust engine puts the param back to its default (else the knob commits defaultVal); modAssign.onTypeValue
// (anchor) opens typed entry from a click on the readout or Enter on the dial.
export function createKnob(container, opts) {
  const options = opts || {};
  // Bound to a param (paramId), range, curve and readout come from the Rust engine; otherwise the value is a 0..1 position
  const meta = PARAM_META[options.paramId] || null;
  const min = meta ? meta.min : 0;
  const max = meta ? meta.max : 1;
  const defaultVal = Number.isFinite(options.defaultVal)
    ? options.defaultVal
    : meta
      ? meta.default
      : Number.isFinite(options.value)
        ? options.value
        : 0.5;
  let currentVal = Number.isFinite(options.value) ? options.value : defaultVal;
  let modRange = null; // { lo, hi, cur, active, neg, sel, olo, ohi } in knob fractions from the value
  let modColor = null;
  let modHandle = null;
  let handleEl = null;
  const accentColor = options.color || 'var(--s2-cyan)';
  const size = options.size || 46;
  const bipolar = min < 0 && max > 0;

  const clampVal = (v) => Math.max(min, Math.min(max, v));
  const valToNorm = (v) => (meta ? paramToNorm(meta.id, v) : clampVal(v));
  const normToVal = (t) => (meta ? paramFromNorm(meta.id, t) : Math.max(0, Math.min(1, t)));

  const defaultFormat = (v) => {
    if (typeof options.format === 'function') return options.format(v);
    return meta ? paramReadout(meta.id, v, READOUT.KNOB) : '';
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
  trackVal.style.stroke = accentColor;

  const modOther = document.createElementNS(svgNS, 'path');
  modOther.setAttribute('class', 'knob-mod-ring knob-mod-ring-other');
  modOther.style.display = 'none';

  const modRing = document.createElementNS(svgNS, 'path');
  modRing.setAttribute('class', 'knob-mod-ring');
  modRing.style.display = 'none';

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
  modDot.setAttribute('class', 'knob-mod-dot');
  modDot.style.display = 'none';

  svg.appendChild(trackBg);
  svg.appendChild(trackVal);
  svg.appendChild(modOther);
  svg.appendChild(modRing);
  svg.appendChild(capBg);
  svg.appendChild(pointer);
  svg.appendChild(modDot);
  dialWrap.appendChild(svg);

  // The name is the control's menu button (mod-assign.js opens the menu on a tap) and, held, its drag handle
  const labelEl = document.createElement('div');
  labelEl.className = 'knob-label';
  labelEl.textContent = options.label || '';
  labelEl.tabIndex = 0;
  labelEl.setAttribute('role', 'button');
  labelEl.setAttribute('aria-haspopup', 'menu');
  labelEl.setAttribute('aria-label', `${options.label || 'Knob'}: menu`);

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
      const arc = (path, lo, hi) => {
        const d = arcPath(rMod, at(lo), at(hi));
        path.setAttribute('d', d);
        path.style.display = d ? '' : 'none';
      };
      if (modRange.sel === false) {
        arc(modOther, modRange.lo, modRange.hi);
        arc(modRing, 0, 0);
      } else {
        arc(modOther, modRange.olo || 0, modRange.ohi || 0);
        arc(modRing, modRange.lo, modRange.hi);
      }
      if (Number.isFinite(modRange.cur)) {
        const [dx, dy] = polar(rMod, at(modRange.cur));
        modDot.setAttribute('cx', dx.toFixed(2));
        modDot.setAttribute('cy', dy.toFixed(2));
        modDot.style.display = '';
      } else {
        modDot.style.display = 'none';
      }
    } else {
      modRing.style.display = 'none';
      modOther.style.display = 'none';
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
  const typed = () => !!assign && typeof assign.onTypeValue === 'function';
  const ownMenu = !!assign && typeof assign.onLongPress === 'function';
  // Its own menu, or the control menu mod-assign.js opens for any control that carries a param id
  const hasMenu = () => ownMenu || !!root.dataset.paramId;
  const clearPress = () => {
    if (pressTimer) {
      clearTimeout(pressTimer);
      pressTimer = null;
    }
  };

  // One undo step: the Rust engine's reset, or onStart / onEnd around the local default
  const resetToDefault = () => {
    if (typeof options.onReset === 'function') {
      options.onReset();
      return;
    }
    if (typeof options.onStart === 'function') options.onStart();
    commitValue(defaultVal, true);
    if (typeof options.onEnd === 'function') options.onEnd();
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
    // Held still, any pointer opens the menu; once it moves it drags instead
    pressMoved = false;
    clearPress();
    if (hasMenu()) {
      const at = { bubbles: true, cancelable: true, clientX: e.clientX, clientY: e.clientY };
      pressTimer = setTimeout(() => {
        pressTimer = null;
        if (pressMoved) return;
        dragging = false;
        dialWrap.classList.remove('is-dragging');
        if (typeof options.onEnd === 'function') options.onEnd();
        dialWrap.dispatchEvent(new MouseEvent('contextmenu', at));
      }, 520);
    }
    const resetClick = e.ctrlKey || e.metaKey || e.altKey;
    if (now - lastTapTime < 280 || resetClick) {
      lastTapTime = 0;
      clearPress();
      resetToDefault();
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
    if (!pressMoved && Math.hypot(e.clientX - startX, e.clientY - startY) > (e.pointerType === 'touch' ? 8 : 4)) {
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
    if (!ownMenu) return;
    e.preventDefault();
    e.stopPropagation();
    assign.onLongPress(dialWrap);
  });
  // pointerdown already reset on the second press; the dblclick that follows only must not select text
  dialWrap.addEventListener('dblclick', (e) => e.preventDefault());

  if (typed()) {
    valEl.classList.add('is-typable');
    valEl.title = 'Type a value';
    valEl.addEventListener('click', () => assign.onTypeValue(valEl));
  }

  // A wheel or arrow-key step: the owner records it as an undo step (Rust history joins steps on one param)
  const stepped = () => {
    if (typeof options.onStep === 'function') options.onStep();
  };

  dialWrap.addEventListener('wheel', (e) => {
    e.preventDefault();
    stepped();
    const stepNorm = (e.shiftKey ? 0.005 : 0.03) * (e.deltaY < 0 ? 1 : -1);
    const nextT = Math.max(0, Math.min(1, valToNorm(currentVal) + stepNorm));
    commitValue(normToVal(nextT), true);
  }, { passive: false });

  dialWrap.addEventListener('keydown', (e) => {
    const step = e.shiftKey ? 0.01 : 0.05;
    if (e.key === 'Enter' && typed()) {
      e.preventDefault();
      assign.onTypeValue(valEl);
    } else if (e.key === 'ArrowUp' || e.key === 'ArrowRight') {
      e.preventDefault();
      stepped();
      commitValue(normToVal(valToNorm(currentVal) + step), true);
    } else if (e.key === 'ArrowDown' || e.key === 'ArrowLeft') {
      e.preventDefault();
      stepped();
      commitValue(normToVal(valToNorm(currentVal) - step), true);
    }
  });

  render();

  const api = {
    el: root,
    setValue(v) {
      if (Number.isFinite(v)) {
        currentVal = clampVal(v);
        render();
      }
    },
    setModulation(m, color) {
      const c = color || '';
      const eq = (x, y) => x === y || (x !== x && y !== y);
      const keys = ['lo', 'hi', 'cur', 'active', 'neg', 'sel', 'olo', 'ohi'];
      const same = (a, b) => (!a && !b) || (!!a && !!b && keys.every((k) => eq(a[k], b[k])));
      if (same(m, modRange) && c === modColor) return;
      modRange = m ? { ...m } : null;
      if (c !== modColor) {
        modColor = c;
        if (c) root.style.setProperty('--mod-color', c);
        else root.style.removeProperty('--mod-color');
      }
      root.classList.toggle('is-mod-off', !!m && m.active === false);
      root.classList.toggle('is-mod-neg', !!m && !!m.neg);
      render();
    },
    // Depth handle at the top left of the dial: null, or { own, off, label, value, text, rev }; rev re-places it
    setModHandle(h) {
      const sig = h ? `${h.own}|${h.off}|${h.label}|${h.value}|${h.text}|${h.rev}` : '';
      if (sig === (modHandle || '')) return;
      modHandle = sig;
      if (!h) {
        if (handleEl) handleEl.hidden = true;
        return;
      }
      if (!handleEl) {
        handleEl = document.createElement('div');
        handleEl.className = 'knob-mod-handle';
        handleEl.setAttribute('role', 'slider');
        handleEl.setAttribute('aria-orientation', 'vertical');
        handleEl.setAttribute('aria-valuemin', '-100');
        handleEl.setAttribute('aria-valuemax', '100');
        handleEl.tabIndex = 0;
        root.classList.add('has-mod-handle');
        root.appendChild(handleEl);
      }
      handleEl.hidden = false;
      handleEl.style.left = dialWrap.offsetLeft + 'px';
      handleEl.style.top = dialWrap.offsetTop + 'px';
      handleEl.classList.toggle('is-other', !h.own);
      handleEl.classList.toggle('is-off', !!h.off);
      handleEl.setAttribute('aria-label', h.label);
      handleEl.setAttribute('aria-valuenow', String(h.value));
      handleEl.setAttribute('aria-valuetext', h.text);
      handleEl.setAttribute('aria-disabled', h.own ? 'false' : 'true');
    },
    dial: dialWrap,
    getValue() {
      return currentVal;
    },
  };
  if (meta) registerModKnob(meta.id, api);
  return api;
}

// Value laws from the Rust engine (crates/wasm/src/ui_law.rs, env.rs): control positions, readouts, typed values
export const READOUT = Object.freeze({ KNOB: 0, FADER: 1, LEVEL: 2 });
const _pmDec = new TextDecoder();
const _pmUiText = (len) => _pmDec.decode(new Uint8Array(_pmEx.memory.buffer, _pmEx.ui_text_ptr(), len).slice());

export function paramToNorm(id, v) {
  return _pmEx.param_to_norm(id, v);
}

export function paramFromNorm(id, t) {
  return _pmEx.param_from_norm(id, t);
}

export function paramReadout(id, v, style) {
  return _pmUiText(_pmEx.param_readout(id, v, style));
}

export function paramEditText(id, v) {
  return _pmUiText(_pmEx.param_edit_text(id, v));
}

// Value of typed text, clamped to the param's range; null when it is not a number
export function paramParseText(id, text) {
  const bytes = new TextEncoder().encode(String(text)).subarray(0, _pmEx.ui_text_max());
  new Uint8Array(_pmEx.memory.buffer, _pmEx.ui_text_ptr(), bytes.length).set(bytes);
  const v = _pmEx.param_parse_text(id, bytes.length);
  return Number.isNaN(v) ? null : v;
}

// Typed entry over `anchor`, starting from the Rust engine's edit text of param `id` at `value`; the Rust engine parses
// the text. Enter or leaving the field commits through onValue, Escape cancels.
export function openValueEditor(anchor, id, value, onValue) {
  const meta = PARAM_META[id];
  if (!anchor || !meta) return null;
  const back = document.activeElement;
  const r = anchor.getBoundingClientRect();
  const input = document.createElement('input');
  input.type = 'text';
  input.className = 's2-num-input knob-value-edit';
  input.inputMode = 'decimal';
  input.autocomplete = 'off';
  input.spellcheck = false;
  input.setAttribute('aria-label', `${meta.name}${meta.unit ? ' (' + meta.unit + ')' : ''}`);
  input.value = paramEditText(id, value);
  input.style.left = r.left + r.width / 2 + 'px';
  input.style.top = r.top + r.height / 2 + 'px';
  input.style.setProperty('--edit-w', r.width + 'px');
  document.body.appendChild(input);
  let done = false;
  const finish = (commit) => {
    if (done) return;
    done = true;
    const v = commit ? paramParseText(id, input.value) : null;
    const hadFocus = document.activeElement === input;
    input.remove();
    if (hadFocus && back && typeof back.focus === 'function') back.focus();
    if (v != null) onValue(v);
  };
  input.addEventListener('keydown', (e) => {
    e.stopPropagation();
    if (e.key === 'Enter') {
      e.preventDefault();
      finish(true);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      finish(false);
    }
  });
  input.addEventListener('blur', () => finish(true));
  input.focus();
  input.select();
  return input;
}

export function faderPos(id, v) {
  return _pmEx.param_fader_pos(id, v);
}

export function faderValue(id, t) {
  return _pmEx.param_fader_value(id, t);
}

export function faderDbPos(id, db) {
  return _pmEx.param_fader_db_pos(id, db);
}

export function eqQFromDrag(dist) {
  return _pmEx.eq_q_from_drag(dist);
}

// Controls of oscillator `osc` in mode `mode` (crates/dsp/src/osc_panel.rs): OSC_PANEL_ITEM records plus label and
// option list key, in display order
export function oscPanelLayout(osc, mode) {
  const fields = rustLayout('OSC_PANEL_ITEM');
  const n = _pmEx.osc_panel_layout(osc >>> 0, mode >>> 0);
  const buf = new Float32Array(_pmEx.memory.buffer, _pmEx.osc_panel_ptr(), n * fields.length).slice();
  const items = [];
  for (let i = 0; i < n; i++) {
    const it = {};
    fields.forEach((f, k) => {
      it[f] = buf[i * fields.length + k];
    });
    it.label = _pmUiText(_pmEx.osc_panel_text(osc >>> 0, mode >>> 0, i, 0));
    it.options = _pmUiText(_pmEx.osc_panel_text(osc >>> 0, mode >>> 0, i, 1));
    items.push(it);
  }
  return items;
}

export const HARMONIC_SHAPES = rustLabels('HARMONIC_SHAPE');
// Morphs of an imported wavetable, by Rust morph code (crates/dsp/src/labels.rs WT_MORPH)
export const WT_MORPH_NAMES = rustLabels('WT_MORPH');

// Harmonic levels of fill shape `shape` (index into HARMONIC_SHAPES); `seed` drives the random one
export function harmonicFill(shape, seed) {
  const p = _pmEx.harmonic_fill_ptr(shape, seed >>> 0);
  return new Float32Array(_pmEx.memory.buffer, p, _pmEx.harmonic_fill_bins()).slice();
}
