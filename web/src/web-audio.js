// Web Audio + wasm bridge to the Rust engine.
// The one Rust engine runs in the AudioWorklet (worklet-code.js) from page load; audio starts on the first gesture.
// This thread holds a wasm instance without a Rust engine for the stateless tables, file formats, clip banks and the
// page model (crates/wasm/src/ui.rs), which the worklet's param snapshot feeds.

import { WORKLET_PROCESSOR_SOURCE } from './worklet-code.js';

// Names, ids, option lists, record layouts and param rows of the Rust tables (crates/wasm/src/shell.rs), filled by
// installRustTables before any UI mounts.
const _aeIdSets = {};
const _aeLabelLists = {};
const _aeLayouts = {};
export function rustIds(group) {
  return _aeIdSets[group] || (_aeIdSets[group] = {});
}
export function rustLabels(key) {
  return _aeLabelLists[key] || (_aeLabelLists[key] = []);
}
// Field names of float record `name`, in buffer order
export function rustLayout(name) {
  return _aeLayouts[name] || (_aeLayouts[name] = []);
}

// Named parameter ids (crates/dsp/src/param_ids.rs), e.g. PARAM_ID.BPM
export const PARAM_ID = rustIds('PARAM_ID');
export const MIX_PARAM = rustIds('MIX_PARAM');
// NOISE COLOR and PAN (crates/dsp/src/param_meta.rs 176, 177): no PARAM_ID name
export const NOISE_COLOR_ID = 176;
export const NOISE_PAN_ID = 177;
export const EQ_ACTION = rustIds('EQ_ACTION');
// Sidechain field offsets within a module (crates/dsp/src/sidechain.rs F_*)
export const SC_F = rustIds('SC_F');
// Readout styles of paramReadout (crates/dsp/src/ui_law.rs Readout)
export const READOUT = rustIds('READOUT');
export const KNOB_TIME = rustIds('KNOB_TIME');
export const KNOB_FLAG = rustIds('KNOB_FLAG');
export const VIEW_WATCH = rustIds('VIEW_WATCH');
export const KNOB_PRESS = rustIds('KNOB_PRESS');
export const KNOB_MOVE = rustIds('KNOB_MOVE');
export const KNOB_KEY = rustIds('KNOB_KEY');
export let NUM_ENVS = 0;
export let NUM_LFOS = 0;
export let NUM_MACROS = 0;
export let MOD_SLOT_COUNT = 0;
export let SC_EQ_SRC = 0;
export let SC_EQ_LISTEN = 0;

export const WT_BANK_NAMES = rustLabels('WT_BANK');
export const SAMPLE_BANK_NAMES = rustLabels('SAMPLE_BANK');
export const SAMPLE_LOOP_NAMES = rustLabels('SAMPLE_LOOP');
export const OSC_MODE_NAMES = rustLabels('OSC_MODE');
export const WT_VIEW_NAMES = rustLabels('WT_VIEW');
export const WARP_MODE_NAMES = rustLabels('WARP_MODE');
export const OSC_ROUTE_NAMES = rustLabels('OSC_ROUTE');
export const MIX_CHANNEL_NAMES = rustLabels('MIX_CHANNEL');
export const SUB_SHAPE_NAMES = rustLabels('SUB_SHAPE');
export const NOISE_TYPE_NAMES = rustLabels('NOISE_TYPE');
export const STEAL_PRIORITY_NAMES = rustLabels('STEAL_PRIORITY');
export const LFO_SYNC_DIV_NAMES = rustLabels('LFO_SYNC_DIV');
export const DIST_TYPE_NAMES = rustLabels('DIST_TYPE');
export const MOD_SOURCE_NAMES = rustLabels('MOD_SOURCE');
// Canvas colour of each mod source's family, by source id
export const MOD_SOURCE_COLORS = rustLabels('MOD_SOURCE_COLOR');
export const SC_MODE_NAMES = rustLabels('SC_MODE');
export const SC_SHAPE_NAMES = rustLabels('SC_SHAPE');
export const SC_DURATION_NAMES = rustLabels('SC_DURATION');
export const UNISON_STACK_NAMES = rustLabels('UNISON_STACK');
export const FX_SPLIT_NAMES = rustLabels('FX_SPLIT');
export const EQ_FILTER_TYPE_NAMES = rustLabels('EQ_FILTER_TYPE');
export const EQ_BAND_COLORS = rustLabels('EQ_BAND_COLOR');
export const EQ_SOURCE_PROFILES = rustLabels('EQ_SOURCE_PROFILE');
export const EQ_DETECTOR_MODES = rustLabels('EQ_DETECTOR_MODE');
export const EQ_TRANSFER_SHAPES = rustLabels('EQ_TRANSFER_SHAPE');
export const EQ_MOD_TYPES = rustLabels('EQ_MOD_TYPE');
export const EQ_MOD_TARGETS = rustLabels('EQ_MOD_TARGET');
// crates/dsp/src/dynamic_eq/mod.rs BandChannel (0=Both, 1=LeftOrMid, 2=RightOrSide)
export const EQ_BAND_CHANNELS = rustLabels('EQ_BAND_CHANNEL');
// Pitch class names (crates/dsp/src/labels.rs)
export const NOTE_CLASS_NAMES = rustLabels('NOTE_CLASS');
export const HARMONIC_SHAPES = rustLabels('HARMONIC_SHAPE');
// Morphs of an imported wavetable, by Rust morph code (crates/dsp/src/labels.rs WT_MORPH)
export const WT_MORPH_NAMES = rustLabels('WT_MORPH');
// Phone navigation and the oscillator page (crates/dsp/src/phone_nav.rs): pages, screens, bottom-bar groups, the
// SOUND strip, view modes, the oscillator menu, the pitch row and the keyboard bar's labels
export const NAV = rustIds('NAV');
export const NAV_PAGES = rustLabels('NAV_PAGE');
export const NAV_PAGE_LABELS = rustLabels('NAV_PAGE_LABEL');
export const NAV_PAGE_SCREENS = rustLabels('NAV_PAGE_SCREEN');
export const NAV_SCREENS = rustLabels('NAV_SCREEN');
export const NAV_GROUPS = rustLabels('NAV_GROUP');
export const NAV_GROUP_LABELS = rustLabels('NAV_GROUP_LABEL');
export const SOUND_STRIP = rustLabels('SOUND_STRIP');
export const SOUND_STRIP_LABELS = rustLabels('SOUND_STRIP_LABEL');
export const SOUND_STRIP_NAMES = rustLabels('SOUND_STRIP_NAME');
export const SOUND_STRIP_SCREENS = rustLabels('SOUND_STRIP_SCREEN');
export const VIEW_MODES = rustLabels('VIEW_MODE');
export const VIEW_MODE_LABELS = rustLabels('VIEW_MODE_LABEL');
export const VIEW_MODE_SHORT = rustLabels('VIEW_MODE_SHORT');
export const OSC_MENU = rustIds('OSC_MENU');
export const OSC_MENU_LABELS = rustLabels('OSC_MENU');
export const PITCH_ROW_LABELS = rustLabels('PITCH_ROW');
export const KB_BAR_LABELS = rustLabels('KB_BAR');

// { id: { id, min, max, default, step, taper, name, unit, type, log, mod, fxSwitch } }
export const PARAM_META = {};
// Named telemetry offsets (crates/dsp/src/telemetry.rs), e.g. TELE.meterOutL
export const TELE = {};
// Rack module names in module id order (Rust param_meta::FX_MODULE_NAMES)
export const FX_MODULE_NAMES = [];
// Filter type names in type id order (Rust filter::FILTER_TYPE_INFO)
export const FILTER_TYPE_NAMES = [];
// Filter type menu: [{ label, types: [{ id, name, v }] }], v = label of the type's VAR knob; and its types in order
export const FILTER_TYPE_GROUPS = [];
export const FILTER_TYPE_ORDER = [];
// Factory FX module presets: [{ index, module, name }]
export const FX_MODULE_PRESET_LIST = [];
export const EQ_EDGE_SLOPES = [];
export const EQ_BAND_SLOPES = [];
// [label, [destination ids]] per menu group
export const MOD_DEST_GROUPS = [];
// TARGET per sidechain module: [main, param]; 2 is always the module output
export const SC_TARGET_NAMES = [];
// [source id, name] of the audio sidechain sources
export const SC_AUDIO_SOURCES = [];
// Source ids the source menu lists first (crates/wasm/src/ui_tables.rs SOURCE_MENU)
export const MOD_SOURCE_ORDER = [];

// The page's own wasm instance (no Rust engine in it): stateless tables, value laws and knobs, read synchronously
let _aeEx = null;
const _aeFreeze = (key, value) => Object.freeze(value);

// Reads the Rust tables (any instance of the wasm module). Safe to call more than once.
export function installRustTables(ex) {
  if (_aeEx) return;
  _aeEx = ex;
  const doc = JSON.parse(_aeText(_aeMem(ex, Uint8Array, ex.shell_tables_ptr(), ex.shell_tables_len())), _aeFreeze);
  const missing = [...Object.keys(_aeLabelLists), ...Object.keys(_aeLayouts)].filter((k) => !doc.labels[k] && !doc.layouts[k]);
  if (missing.length) throw new Error(`Rust tables lack ${missing.join(', ')}`);
  Object.entries(doc.ids).forEach(([group, ids]) => Object.assign(rustIds(group), ids));
  Object.entries(doc.labels).forEach(([key, list]) => rustLabels(key).push(...list));
  Object.entries(doc.layouts).forEach(([name, list]) => rustLayout(name).push(...list));
  Object.assign(PARAM_META, doc.paramMeta);
  Object.assign(TELE, doc.tele);
  FX_MODULE_NAMES.push(...doc.fxModuleNames);
  FILTER_TYPE_NAMES.push(...doc.filterTypeNames);
  FILTER_TYPE_GROUPS.push(...doc.filterTypeGroups);
  FILTER_TYPE_ORDER.push(...doc.filterTypeOrder);
  FX_MODULE_PRESET_LIST.push(...doc.fxModulePresets);
  EQ_EDGE_SLOPES.push(...doc.eqEdgeSlopes);
  EQ_BAND_SLOPES.push(...doc.eqBandSlopes);
  MOD_DEST_GROUPS.push(...doc.modDestGroups);
  SC_TARGET_NAMES.push(...doc.scTargetNames);
  SC_AUDIO_SOURCES.push(...doc.scAudioSources);
  MOD_SOURCE_ORDER.push(...doc.modSourceOrder);
  ({ ENVS: NUM_ENVS, LFOS: NUM_LFOS, MACROS: NUM_MACROS } = doc.ids.COUNT);
  ({ SC_EQ_SRC, SC_EQ_LISTEN } = doc.ids.PARAM_ID);
  MOD_SLOT_COUNT = doc.modSlotCount;
  [_aeIdSets, _aeLabelLists, _aeLayouts].forEach((set) => Object.values(set).forEach(Object.freeze));
  [PARAM_META, TELE, FX_MODULE_NAMES, FILTER_TYPE_NAMES, FILTER_TYPE_GROUPS,
    FILTER_TYPE_ORDER, FX_MODULE_PRESET_LIST, EQ_EDGE_SLOPES, EQ_BAND_SLOPES, MOD_DEST_GROUPS, SC_TARGET_NAMES,
    SC_AUDIO_SOURCES, MOD_SOURCE_ORDER].forEach(Object.freeze);
}

// Reads wasm memory only after its pointer and length calls ran: a call that grows memory detaches older buffers
const _aeMem = (ex, Type, ptr, len) => new Type(ex.memory.buffer, ptr, len);
const _aeView = (ptrFn, len) => _aeText(_aeMem(_aeEx, Uint8Array, _aeEx[ptrFn](), len).slice());
const _aeUiText = (len) => _aeView('ui_text_ptr', len);
const _aeShellJson = (len) => JSON.parse(_aeView('shell_text_ptr', len));
// Puts `text` into the UI text buffer, cut to its size; returns the byte count
function _aePutUiText(text) {
  const bytes = new TextEncoder().encode(String(text)).subarray(0, _aeEx.ui_text_max());
  _aeMem(_aeEx, Uint8Array, _aeEx.ui_text_ptr(), bytes.length).set(bytes);
  return bytes.length;
}

// Parameter and source addresses (crates/wasm/src/ids.rs, matrix.rs, mod_assign.rs)
export const oscParam = (osc, k) => _aeEx.param_id_osc(osc, k);
// Group of a screen (NAV_SCREENS index), the screen a group press opens, and the pitch row's params (Rust phone_nav)
export const navGroupOf = (screen) => _aeEx.ui_nav_group_of(screen >>> 0);
export const navPress = (group, active, last) => _aeEx.ui_nav_press(group >>> 0, active ? 1 : 0, last >>> 0);
export const pitchParam = (osc, k) => _aeEx.ui_pitch_param(osc >>> 0, k >>> 0);
export const envParam = (env, k) => _aeEx.param_id_env(env, k);
// Matrix destination an ENV panel knob shows its ring for, 0 if none (Rust: envelope::knob_mod_dest)
export const envKnobModDest = (env, f) => _aeEx.env_knob_mod_dest(env, f);
export const lfoParam = (lfo, k) => _aeEx.param_id_lfo(lfo, k);
export const lfoExtParam = (lfo, k) => _aeEx.param_id_lfo_ext(lfo, k);
export const lfoAuxParam = (lfo, k) => _aeEx.param_id_lfo_aux(lfo, k);
export const lfoBusParam = (lfo, k) => _aeEx.param_id_lfo_bus(lfo, k);
export const macroParam = (m) => _aeEx.param_id_macro(m);
export const eqBandParam = (band, k) => _aeEx.param_id_eq_band(band, k);
export const eqHarmDynFundParam = (band) => _aeEx.param_id_eq_harm_fund(band);
export const eqModParam = (mod, k) => _aeEx.param_id_eq_mod(mod, k);
export const scParam = (m, f) => _aeEx.param_id_sc(m, f);
export const envSourceId = (e) => _aeEx.source_id_env(e);
export const lfoSourceId = (l) => _aeEx.source_id_lfo(l);
export const macroSourceId = (m) => _aeEx.source_id_macro(m);
export const wheelSourceId = () => _aeEx.source_id_wheel();
export const matrixParam = (slot, k) => _aeEx.mod_slot_param_id(slot, k);
export const matrixOutputParam = (slot) => _aeEx.mod_slot_output_id(slot);
export const matrixSlotOf = (id) => _aeEx.mod_slot_of_param(id);
export const matrixAuxCurveParam = (slot) => _aeEx.mod_slot_aux_curve_id(slot);
// 0 not a destination, 1 continuous, 2 button or selector (Rust: matrix::dest_kind)
export const isModDest = (id) => _aeEx.mod_dest_kind(id) !== 0;
// Colour family of a source (Rust: mod_source_group) and its CSS colour (styles/app.css tokens)
export const modSourceGroup = (src) => _aeEx.mod_source_group(src);
export const modSourceColor = (src) => _aeUiText(_aeEx.mod_source_color(src));
// Macro index of a source, -1 for any other source
export const macroOfSource = (src) => _aeEx.mod_macro_of(src);
// Source a module label carries: kind 0 OSC, 1 SUB, 2 NOISE, 3 FILTER
export const moduleSourceId = (kind, index) => _aeEx.mod_module_source(kind, index);
// Source of macro m, 0 when there is none
export const macroSource = (m) => _aeEx.mod_macro_source(m);
// Index of a source within its family (envelope, LFO or macro number from 0), -1 otherwise
export const modSourceIndex = (src) => _aeEx.mod_source_index(src);
// A tap while one end of a link is armed: kinds 1 source, 2 control; 0 ignore, 1 link, 2 re-arm
export const modArmTap = (armedKind, armedId, tapKind, tapId) => _aeEx.mod_arm_tap(armedKind, armedId, tapKind, tapId);
// Floats per row of mod_source_rows / mod_dest_rows
export const modRowStride = () => _aeEx.mod_row_stride();
export const modDestName = (id) => _aeUiText(_aeEx.param_dest_name(id));
export const filterTypeInfo = (id) => FILTER_TYPE_ORDER[_aeEx.filter_type_menu_pos(id)];

// Value laws (crates/wasm/src/ui_law.rs, env.rs, tables.rs): control positions, readouts, typed values, names
export const normToFreq = (t) => _aeEx.engine_norm_to_freq(t);
export const freqToNorm = (hz) => _aeEx.engine_freq_to_norm(hz);
export const freqToNoteName = (hz) => _aeUiText(_aeEx.freq_note_name(hz));
export const noteName = (midi) => _aeUiText(_aeEx.note_name_at(midi));
export const paramToNorm = (id, v) => _aeEx.param_to_norm(id, v);
export const paramFromNorm = (id, t) => _aeEx.param_from_norm(id, t);
export const paramReadout = (id, v, style) => _aeUiText(_aeEx.param_readout(id, v, style));
export const paramEditText = (id, v) => _aeUiText(_aeEx.param_edit_text(id, v));
export const paramEditLabel = (id) => _aeUiText(_aeEx.param_edit_label(id));
// Value of typed text, clamped to the param's range; null when it is not a number
export function paramParseText(id, text) {
  const v = _aeEx.param_parse_text(id, _aePutUiText(text));
  return Number.isNaN(v) ? null : v;
}
export const faderPos = (id, v) => _aeEx.param_fader_pos(id, v);
export const faderValue = (id, t) => _aeEx.param_fader_value(id, t);
export const faderDbPos = (id, db) => _aeEx.param_fader_db_pos(id, db);
export const eqQFromDrag = (dist) => _aeEx.eq_q_from_drag(dist);
// Top of the EQ phone pane below a sticky bar (Rust eq_chrome_top); the bar's CSS top goes as text
export const eqChromeTop = (acc, cssTop, top, h, vh) => _aeEx.eq_chrome_top(acc, _aePutUiText(cssTop), top, h, vh);
// Lit cells of the header output meter, and its bitmap width (one px per cell)
export const meterCells = (l, r) => _aeEx.ui_meter_cells(l, r);
export const meterCellCount = () => _aeEx.ui_meter_cell_count();
// Storage size, megabytes, seconds, header BPM and content-pack id (Rust ui_law.rs)
export const bytesText = (bytes) => _aeUiText(_aeEx.ui_bytes_text(Number(bytes) || 0));
export const mbText = (bytes, digits = 1) => _aeUiText(_aeEx.ui_mb_text(Number(bytes) || 0, digits >>> 0));
export const secondsText = (sec, digits = 2, space = true) => _aeUiText(_aeEx.ui_seconds_text(Number(sec) || 0, digits >>> 0, space ? 1 : 0));
export const bpmText = (bpm) => _aeUiText(_aeEx.ui_bpm_text(Number(bpm)));
export const packIdOfItem = (itemId) => _aeEx.ui_pack_id_of_item(itemId >>> 0);
// Controls of oscillator `osc` in mode `mode` (crates/dsp/src/osc_panel.rs), in display order:
// [{ kind, id, size, accent, pane, label, options }]
export const oscPanelLayout = (osc, mode) => _aeShellJson(_aeEx.osc_panel_json(osc, mode));
// Harmonic levels of fill shape `shape` (index into HARMONIC_SHAPES); `seed` drives the random one
export function harmonicFill(shape, seed) {
  const p = _aeEx.harmonic_fill_ptr(shape, seed);
  return _aeMem(_aeEx, Float32Array, p, _aeEx.harmonic_fill_bins()).slice();
}

// The wavetable editor of the user wavetable (crates/wasm/src/wt_edit.rs), held by the page's wasm instance:
// floats go in at wte_in, text at wte_bytes_in; views and texts come out at wte_out_ptr and wte_bytes_ptr.
export const WTE_OP_NAMES = rustLabels('WTE_OP');
export const WTE_TEXT = rustIds('WTE_TEXT');
const _aeWteText = (len) => _aeText(_aeMem(_aeEx, Uint8Array, _aeEx.wte_bytes_ptr(), len).slice());
const _aeWtePut = (values) => {
  const data = Float32Array.from(values, (v) => Number(v));
  _aeMem(_aeEx, Float32Array, _aeEx.wte_in(data.length), data.length).set(data);
  return data.length;
};
const _aeWtePutText = (text) => {
  const bytes = _aeBytes(text);
  _aeMem(_aeEx, Uint8Array, _aeEx.wte_bytes_in(bytes.length), bytes.length).set(bytes);
  return bytes.length;
};
export const rustWte = {
  reset: (seed) => _aeEx.wte_reset(seed >>> 0),
  load: (saved) => _aeEx.wte_load(_aeWtePut(saved)) === 1,
  loadPair: (a, b) => _aeEx.wte_load_pair(_aeWtePut([...a, ...b]) >>> 1) === 1,
  loadText: (text) => _aeEx.wte_load_text(_aeWtePutText(text)) === 1,
  saveText: () => _aeWteText(_aeEx.wte_save_text()),
  // A played table ({ pcm, frames, cycle, morph, real }, getWavetableCycles) as the table to edit
  import: (t) => _aeWtePut(t.pcm) > 0 && _aeEx.wte_import(t.frames, t.cycle, t.morph, t.real) === 1,
  pointer: (phase, x, y, w, h, t) => _aeEx.wte_pointer(phase, x, y, w, h, t),
  run: (op) => _aeEx.wte_run(op),
  on: (op) => _aeEx.wte_on(op) === 1,
  setFrames: (n) => _aeEx.wte_set_frames(n >>> 0),
  frames: () => _aeEx.wte_frames(),
  step: (dir) => _aeEx.wte_step(dir),
  text: (kind) => _aeWteText(_aeEx.wte_text(kind)),
  view: (w, h) => _aeMem(_aeEx, Float32Array, _aeEx.wte_out_ptr(), _aeEx.wte_view(w, h) * _aeStride('DISPLAY_ITEM')).slice(),
};

// Rotary knobs (crates/wasm/src/knob.rs): the page side holds the pointer and dial law by handle, rustKnob(op, ...)
// calls knob_<op>; the value lives in the Rust engine (WebAudioHost.knobInput), the dial draws the reported value.
export const rustKnob = (op, ...args) => _aeEx[`knob_${op}`](...args);
export const rustKnobView = (h, value) => _aeShellJson(_aeEx.knob_view(h, Number(value)));
export const rustKnobKey = (key, flags) => {
  const len = _aePutUiText(key);
  return { code: _aeEx.knob_key(len, flags), dir: _aeEx.knob_key_dir(len, flags) };
};
export const KNOB_GESTURE = rustIds('KNOB_GESTURE');
export const EQ_AXIS = rustIds('EQ_AXIS');
export const knobTargetEnv = (env, field) => _aeEx.knob_target_env(env >>> 0, field >>> 0);
export const knobTargetLfoRate = (lfo) => _aeEx.knob_target_lfo_rate(lfo >>> 0);
// Keyboard wheels: WHEEL ids, and where the thumb sits for a reported value (0 top, 1 bottom)
export const WHEEL = rustIds('WHEEL');
export const wheelThumb = (wheel, v) => _aeEx.wheel_thumb(wheel >>> 0, Number(v));

// MIX, MATRIX and filter pages (crates/wasm/src/pages_view.rs): readouts, routing rules and control geometry.
export const PAGE_CONTROL = rustIds('PAGE_CONTROL');
export const PAGE_PAD = rustIds('PAGE_PAD');
export const PAGE_GRAPH = rustIds('PAGE_GRAPH');
export const PAGE_READOUT = rustIds('PAGE_READOUT');
export const pageLaw = {
  readout: (kind, v) => _aeUiText(_aeEx.pages_readout(kind >>> 0, Number(v))),
  filterParam: (f, slot) => _aeEx.pages_filter_param(f >>> 0, slot >>> 0),
  enableParam: (c) => _aeEx.pages_enable_param(c >>> 0),
  filterChannel: (f) => _aeEx.pages_filter_channel(f >>> 0),
  isOn: (v) => _aeEx.pages_is_on(Number(v)) === 1,
  menuIndex: (v) => _aeEx.pages_menu_index(Number(v)),
  filterTypeStep: (cur, dir) => _aeEx.pages_filter_type_step(Number(cur), dir | 0),
  sourceRouteEntry: (v) => _aeEx.pages_source_route_entry(Number(v)),
  balanceShown: (v) => _aeEx.pages_balance_shown(Number(v)) === 1,
  filter1RouteEntry: (series, out) => _aeEx.pages_filter1_route_entry(Number(series), Number(out)),
  splitFeeds: (m, f) => _aeEx.pages_split_feeds(Number(m), f >>> 0) === 1,
  auxInUse: (aux, out, crv, inv) => _aeEx.pages_aux_in_use(Number(aux), Number(out), Number(crv), Number(inv)) === 1,
  canvasDpr: (raw) => _aeEx.pages_canvas_dpr(Number(raw)),
  canvasSide: (rect, dpr, current, axis) => _aeEx.pages_canvas_side(Number(rect), Number(dpr), Number(current), axis >>> 0),
  faderTick: (id, db) => _aeUiText(_aeEx.pages_fader_tick(id >>> 0, Number(db))),
  // { pos, text, mod: { bottom, height } | null }; modRange: { lo, hi } or null
  faderView: (id, v, modRange) =>
    _aeShellJson(_aeEx.pages_fader_view(id >>> 0, Number(v), modRange ? 1 : 0, modRange ? Number(modRange.lo) : 0, modRange ? Number(modRange.hi) : 0)),
  // { left, width, thumb, text }
  sliderView: (id, v) => _aeShellJson(_aeEx.pages_slider_view(id >>> 0, Number(v))),
};

// The preset browser the Rust side holds (crates/wasm/src/preset_browser.rs): rustPb(op, ...) calls pb_<op>; text
// goes through its own input buffer and comes back in the shell text buffer.
export const PB_ACTION = rustIds('PB_ACTION');
export const PB_EDIT = rustIds('PB_EDIT');
export const PB_KIND = rustIds('PB_KIND');
export const PB_FLAG = rustIds('PB_FLAG');
function _aePbPut(text) {
  const bytes = new TextEncoder().encode(String(text ?? ''));
  const ptr = _aeEx.pb_input(bytes.length);
  if (!ptr) return 0;
  new Uint8Array(_aeEx.memory.buffer, ptr, bytes.length).set(bytes);
  return bytes.length;
}
export const rustPb = (op, ...args) => _aeEx[`pb_${op}`](...args);
// pb_<op> with `text` in the input buffer: its byte length goes after the other arguments
export const rustPbText = (op, text, ...args) => {
  const len = _aePbPut(text);
  return _aeEx[`pb_${op}`](...args, len);
};
export const rustPbJson = (op, ...args) => _aeShellJson(_aeEx[`pb_${op}`](...args));
export const rustPbString = (op) => _aeView('shell_text_ptr', _aeEx[`pb_${op}`]());

const _AE_MATRIX_PREFS_KEY = 'bass-synth-matrix-prefs-v1';
const _AE_USER_PRESET_KEY = 'bass-synth-user-presets-v1';
const _AE_USER_WT_KEY = 'bass-synth-user-wt-v1';
const _AE_MIDI_MAP_KEY = 'bass-synth-midi-map-v1';
// Rust op codes, flags, counts and buffer sizes by name (crates/wasm/src/ui_tables.rs)
export const LFO_OP = rustIds('LFO_OP');
export const CURVE_GESTURE = rustIds('CURVE_GESTURE');
export const CURVE_FLAG = rustIds('CURVE_FLAG');
export const CURVE_FIELD = rustIds('CURVE_FIELD');
export const CURVE_TARGET = rustIds('CURVE_TARGET');
const _AE_FX_RACK_OP = rustIds('FX_RACK_OP');
const _AE_FX_SLOT_OP = rustIds('FX_SLOT_OP');
const _AE_MIDI_EVENT = rustIds('MIDI_EVENT');
const _AE_COUNT = rustIds('COUNT');
const _AE_SIZE = rustIds('SIZE');
const _AE_PARAM_ID = rustIds('PARAM_ID');
const _AE_GESTURE = rustIds('GESTURE');
// Head fields of the Rust engine's param report
const _AE_SNAP = rustIds('SNAP');

// Float records of the Rust engine's buffers, read and written by the field names of their layout (ui_tables.rs).
const _aeStride = (layout) => rustLayout(layout).length;
function _aeRecords(layout, buf, at, count) {
  const fields = rustLayout(layout);
  const out = [];
  for (let i = 0; i < count; i++) {
    const rec = {};
    fields.forEach((f, k) => {
      rec[f] = buf[at + i * fields.length + k];
    });
    out.push(rec);
  }
  return out;
}
const _aeFloats = (layout, rec) => rustLayout(layout).map((f) => Number(rec[f]) || 0);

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

// One extern call for the worklet: exports[call](host, ...args). 'E' in args is the Rust engine, '$' the previous result.
const _aeCall = (call, args = [], extra) => ({ call, args, ...extra });
const _aeText = (bytes) => new TextDecoder().decode(bytes);
const _aeBytes = (text) => new TextEncoder().encode(String(text || ''));

// mod_knob_state records (crates/wasm/src/mod_assign.rs): dest, slot, depth, lo, hi, other lo, other hi, flags, others
const _AE_NO_STATES = Object.freeze([]);
const _AE_EMPTY_F32 = new Float32Array(0);
function _aeKnobStates(buf, stride) {
  const out = [];
  for (let i = 0; i + stride <= buf.length; i += stride) {
    const flags = buf[i + 7] | 0;
    out.push({
      dest: buf[i],
      slot: buf[i + 1],
      depth: buf[i + 2],
      lo: buf[i + 3],
      hi: buf[i + 4],
      otherLo: buf[i + 5],
      otherHi: buf[i + 6],
      bypassed: !!(flags & 1),
      negative: !!(flags & 2),
      own: !!(flags & 4),
      hasAux: !!(flags & 8),
      othersLive: !!(flags & 16),
      bipolar: !!(flags & 32),
      others: buf[i + 8],
    });
  }
  return out;
}

function _aeSame(a, b) {
  if (a === b) return true;
  if (!a || !b || typeof a !== 'object' || typeof b !== 'object') return false;
  if (a.r !== b.r || a.data.byteLength !== b.data.byteLength) return false;
  const x = new Uint8Array(a.data.buffer, a.data.byteOffset, a.data.byteLength);
  const y = new Uint8Array(b.data.buffer, b.data.byteOffset, b.data.byteLength);
  for (let i = 0; i < x.length; i++) if (x[i] !== y[i]) return false;
  return true;
}

export class WebAudioHost {
  constructor() {
    this._ready = false;
    this._sampleRate = 0;
    this._presetIndex = 0;
    this._userPresetName = null;
    // What the loaded sound is (PB_KIND): none, Init, a factory preset or a user preset; null until a load, the boot preset (factory 0)
    this._presetKind = null;
    this._wasmByteLength = 0;
    this._wasmBytes = null;

    // Main-thread wasm exports: laws, tables and views, with no Rust engine and no param value here
    this._ex = null;
    // The Rust engine's last param report (engine_params_snapshot): read-only, drawn from, written by no page code
    this._snap = new Float32Array(0);

    this._ctx = null;
    this._node = null;
    this._port = null;

    // Calls to the Rust engine in the worklet: seq counts the ones that change it, asks wait for a reply, and the cache
    // keeps the last answer of each Rust read until rev moves on
    this._seq = 0;
    this._rev = 0;
    this._bulkSeq = 0;
    this._askId = 0;
    this._asks = new Map();
    this._cache = new Map();
    this._askQueue = [];
    this._shapeCurves = new Map();
    this._lists = { fx: [], filter: [], clip: [], arp: [], lfo: [], timeDivs: [] };
    this._locks = new Set();
    this._userSamples = {};

    this._telemetry = new Float32Array(0);
    this._ticks = 0;
    // Per-band EQ curves, and the right / side curves (static bins, then live bins); sized by init()
    this._bandCurves = [];
    this._rsCurve = new Float32Array(0);
    this._modView = new Float32Array(1);
    this._lfoTraces = new Float32Array(0);

    // 'view' fires when a Rust read (curves, LFO view, matrix rows) has a new answer to draw; 'tick' on each telemetry message
    this._listeners = {
      param: new Set(),
      preset: new Set(),
      refresh: new Set(),
      status: new Set(),
      note: new Set(),
      history: new Set(),
      view: new Set(),
      tick: new Set(),
      patch: new Set(),
      'patch-assets': new Set(),
      'patch-exported': new Set(),
      curves: new Set(),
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
          console.error('[WebAudioHost listener]', eventName, err);
        }
      }
    });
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

  async init(wasmBase64OrUrl) {
    this._wasmBytes = await this._resolveWasmBytes(wasmBase64OrUrl);
    this._wasmByteLength = this._wasmBytes.byteLength;
    try {
      if (typeof WebAssembly === 'undefined') throw new Error('WebAssembly is unavailable in this browser');
      const result = await WebAssembly.instantiate(this._wasmBytes, {});
      this._ex = result.instance.exports;
      this._wasmError = null;
    } catch (wasmErr) {
      this._wasmError = wasmErr && wasmErr.message ? wasmErr.message : String(wasmErr);
      this._emit('status', this.getStatus());
      const err = new Error(`WebAssembly required: ${this._wasmError}`);
      err.wasmError = this._wasmError;
      throw err;
    }
    installRustTables(this._ex);
    this._telemetry = new Float32Array(TELE.len);
    this._emptyCurve = new Float32Array(_AE_SIZE.CURVE_BINS);
    this._emptyPreview = new Float32Array(_AE_SIZE.WT_PREVIEW);
    this._bandCurves = Array.from({ length: _AE_SIZE.EQ_BANDS }, () => new Float32Array(_AE_SIZE.CURVE_BINS));
    this._rsCurve = new Float32Array(2 * _AE_SIZE.CURVE_BINS);
    await this._startWorklet();
    this._applyMatrixFlags();
    this._midiRestore();
    this._prefetchViews();
    await this._loadLists();
    this._ready = true;
    this._emit('status', this.getStatus());
    this._emit('refresh');
    return this.getStatus();
  }

  // Asks for the LFO tabs, views and shape matches in the same message as the lists, so the panels mount with them.
  _prefetchViews() {
    this.lfoAssignments();
    for (let l = 0; l < NUM_LFOS; l++) {
      this.lfoView(l, 16);
      this.lfoFactoryMatch(l);
    }
  }

  async _startWorklet() {
    const AudioCtx = globalThis.AudioContext || globalThis.webkitAudioContext;
    if (!AudioCtx) throw new Error('Web Audio AudioContext is not available');
    const ctx = new AudioCtx({ latencyHint: 'interactive' });
    if (!ctx.audioWorklet || typeof AudioWorkletNode === 'undefined') {
      throw new Error('AudioWorklet is not available in this browser');
    }
    // Sound starts with startAudio() in a user gesture; until then the Rust engine only answers calls.
    ctx.suspend().catch(() => {});
    ctx.addEventListener('statechange', () => this._emit('status', this.getStatus()));
    this._ctx = ctx;
    this._sampleRate = ctx.sampleRate;

    const blobUrl = URL.createObjectURL(new Blob([WORKLET_PROCESSOR_SOURCE], { type: 'application/javascript' }));
    try {
      await ctx.audioWorklet.addModule(blobUrl);
    } finally {
      URL.revokeObjectURL(blobUrl);
    }
    const node = new AudioWorkletNode(ctx, 'bass-synth-worklet', {
      numberOfInputs: 0,
      numberOfOutputs: 1,
      outputChannelCount: [2],
      processorOptions: { wasmBytes: this._wasmBytes, eqBands: _AE_SIZE.EQ_BANDS, curveBins: _AE_SIZE.CURVE_BINS },
    });
    await new Promise((resolve, reject) => {
      let settled = false;
      const fail = (why) => {
        if (settled) return;
        settled = true;
        clearTimeout(timer);
        reject(new Error(`AudioWorklet failed to start: ${why}`));
      };
      const timer = setTimeout(() => fail('the audio worklet never reported ready'), 10000);
      node.onprocessorerror = () => {
        const err = new Error('AudioWorklet processor error');
        this._wasmError = err.message;
        this._asks.forEach((ask) => ask.reject(err));
        this._asks.clear();
        this._emit('status', this.getStatus());
        fail(err.message);
      };
      node.port.onmessage = (ev) => {
        const msg = ev.data;
        if (!msg) return;
        if (msg.type === 'tick') this._onTick(msg);
        else if (msg.type === 'capture') this._captureBlock(msg);
        else if (msg.id) this._onReply(msg);
        else if (msg.type === 'ready') {
          if (settled) return;
          settled = true;
          clearTimeout(timer);
          resolve();
        } else if (msg.type === 'error') {
          fail(String(msg.message || 'the audio worklet failed to load'));
        }
      };
    });
    node.connect(ctx.destination);
    this._node = node;
    this._port = node.port;
  }

  // Name lists the Rust engine owns, read once: factory FX / filter presets, clips, arps, LFO shapes, LFO sync divisions.
  async _loadLists() {
    const ex = this._ex;
    const groups = [
      ['fx', 'engine_fx_preset_info', ex.engine_fx_preset_count()],
      ['filter', 'engine_filter_preset_info', ex.engine_filter_preset_count()],
      ['clip', 'engine_factory_clip_info', ex.engine_factory_clip_count()],
      ['arp', 'engine_factory_arp_info', ex.engine_factory_arp_count()],
      ['lfo', 'engine_lfo_factory_info', ex.engine_lfo_factory_count()],
    ];
    const calls = [];
    groups.forEach(([, call, n]) => {
      for (let i = 0; i < n; i++) calls.push(_aeCall(call, [i], { out: 'text' }));
    });
    calls.push(_aeCall('engine_lfo_time_divs', [], { out: 'ext' }));
    const r = await this._call(calls, { ask: true, quiet: true });
    let at = 0;
    groups.forEach(([key, , n]) => {
      this._lists[key] = r.slice(at, at + n).map((x) => _aeText(x.data).split('\n'));
      at += n;
    });
    this._lists.timeDivs = Array.from(r[at].data);
  }

  async ensureRunning() {
    return this.startAudio();
  }

  async startAudio() {
    if (!this._ready) {
      throw new Error('WebAudioHost.init() must complete before startAudio()');
    }
    // resume() must run synchronously inside every caller's gesture: a call made without
    // user activation stays pending, so it is never shared with later callers.
    if (this._ctx.state !== 'running') {
      await this._ctx.resume();
      this._emit('status', this.getStatus());
    }
    return this.getStatus();
  }

  getStatus() {
    return {
      ready: this._ready,
      running: !!this._ctx && this._ctx.state === 'running',
      mode: this._port ? 'worklet' : 'idle',
      sampleRate: this._sampleRate,
      presetIndex: this._snap.length ? this._snap[_AE_SNAP.PRESET] : this._presetIndex,
      wasmBytes: this._wasmByteLength,
      wasmError: this._wasmError || null,
    };
  }

  // --- Calls to the Rust engine in the worklet ---
  // Posts extern calls, run back to back. ask: resolves with their results, after the page model has the
  // Rust engine's state from after the calls. quiet: the calls change no Rust state the page shows. bulk: the
  // change is announced as one 'refresh' instead of a 'param' per id (presets, history, patch loads).
  _call(calls, { ask = false, quiet = false, bulk = false, flush = false, transfer = null } = {}) {
    if (!this._port) return ask ? Promise.reject(new Error('Audio is not ready')) : undefined;
    const msg = { calls };
    if (flush) msg.flush = true;
    if (!quiet) {
      msg.seq = ++this._seq;
      this._rev++;
      if (bulk) this._bulkSeq = msg.seq;
    }
    // A suspended context runs no audio blocks, so nothing would post the next tick
    msg.tick = bulk || this._ctx.state !== 'running';
    if (!ask) {
      if (transfer) this._port.postMessage(msg, transfer);
      else this._port.postMessage(msg);
      return undefined;
    }
    msg.id = ++this._askId;
    return new Promise((resolve, reject) => {
      this._asks.set(msg.id, { resolve, reject });
      if (transfer) this._port.postMessage(msg, transfer);
      else this._port.postMessage(msg);
    });
  }

  _bulk(calls) {
    return this._call(calls, { ask: true, bulk: true });
  }

  _onReply(msg) {
    const ask = this._asks.get(msg.id);
    if (!ask) return;
    this._asks.delete(msg.id);
    if (msg.error) ask.reject(new Error(msg.error));
    else ask.resolve(msg.results);
  }

  // Telemetry plus optional param snapshot/changed ids when engine params or header moved.
  _onTick(msg) {
    this._ticks++;
    this._telemetry.set(msg.telemetry.subarray(0, this._telemetry.length));
    this._bandCurves = msg.bandCurves;
    this._rsCurve = msg.rsCurve;
    this._modView = msg.modView;
    this._lfoTraces = msg.lfoTraces;
    if (msg.signals) this._signals = msg.signals;
    if (msg.conv) this._convBytes = msg.conv;
    const was = this._snap;
    const hasSnap = !!(msg.snap && msg.snap.length);
    if (hasSnap) this._snap = msg.snap;
    this._emit('tick');
    this._projectViewSoon();
    const bulk = this._bulkSeq > 0 && msg.ack >= this._bulkSeq;
    if (bulk) this._bulkSeq = 0;
    if (!hasSnap && !bulk) return;
    const head = (k) => (was.length ? was[k] : -1);
    const moved = (k) => head(k) !== this._snap[k];
    const ids = msg.changed ? Array.from(msg.changed) : [];
    if (ids.length || moved(_AE_SNAP.GRAPHS)) {
      this._rev++;
      this._viewSoon();
    }
    if (moved(_AE_SNAP.UNDO) || moved(_AE_SNAP.REDO) || moved(_AE_SNAP.DIRTY)) this._emit('history');
    if (bulk) {
      this._emit('refresh');
      return;
    }
    ids.forEach((id) => this._emit('param', id, this.getParam(id)));
    if (moved(_AE_SNAP.SLOT) || ids.some((id) => this._ex.param_is_eq(id))) this._emit('refresh');
  }

  _viewSoon() {
    if (this._viewQueued) return;
    this._viewQueued = true;
    requestAnimationFrame(() => {
      this._viewQueued = false;
      this._emit('view');
    });
  }

  // Reads asked for in the same frame travel as one message; resolves with this read's own results.
  _ask(calls) {
    if (!this._askQueue.length) {
      const flush = () => {
        const jobs = this._askQueue;
        this._askQueue = [];
        this._call(jobs.flatMap((j) => j.calls), { ask: true, quiet: true }).then(
          (r) => {
            let at = 0;
            jobs.forEach((j) => {
              j.resolve(r.slice(at, at + j.calls.length));
              at += j.calls.length;
            });
          },
          (err) => jobs.forEach((j) => j.reject(err)),
        );
      };
      if (typeof requestAnimationFrame === 'function') requestAnimationFrame(flush);
      else queueMicrotask(flush);
    }
    return new Promise((resolve, reject) => this._askQueue.push({ calls, resolve, reject }));
  }

  // A value only the Rust engine can compute, for code that draws synchronously: returns the last answer (`fallback`
  // before the first), asks again once Rust state has moved on, and fires 'view' when the answer changes.
  _read(key, calls, decode, fallback) {
    let e = this._cache.get(key);
    if (!e) {
      if (this._cache.size > 4000) this._cache.clear();
      e = { rev: -1, raw: null, value: fallback, busy: false };
      this._cache.set(key, e);
    }
    if (e.rev !== this._rev && !e.busy && this._port) {
      e.busy = true;
      const rev = this._rev;
      this._ask(calls).then(
        (raw) => {
          e.busy = false;
          e.rev = rev;
          if (!e.raw || raw.length !== e.raw.length || raw.some((x, i) => !_aeSame(x, e.raw[i]))) {
            e.raw = raw;
            e.value = decode(raw);
            this._viewSoon();
          } else if (rev !== this._rev && this._cache.get(key) === e) {
            this._viewSoon();
          }
        },
        () => {
          e.busy = false;
          e.rev = rev;
        },
      );
    }
    return e.value;
  }

  // A Rust extern that returns one number.
  _num(call, args, fallback) {
    return this._read(`${call}:${args}`, [_aeCall(call, args)], (r) => r[0], fallback);
  }

  // A Rust extern that leaves floats in the ext buffer (count * mul) or returns a pointer to `len` floats.
  _buf(call, args, extra, fallback) {
    return this._read(`${call}:${args}:${extra.len || extra.mul || 1}`, [_aeCall(call, args, extra)], (r) => r[0].data, fallback);
  }

  // An input to the Rust engine at page time `at` (ms, performance clock; the event's timeStamp): sent with the
  // page's output timestamp, the engine applies it at its sample. While the audio is off it applies at once.
  _input(calls, at) {
    if (!this._port) return;
    const ts = this._ctx.getOutputTimestamp ? this._ctx.getOutputTimestamp() : {};
    const ref = _aeCall('engine_time_ref', [Number(ts.contextTime), Number(ts.performanceTime)]);
    // A suspended context runs no audio blocks: the inputs apply at once and the report follows
    const off = this._ctx.state !== 'running';
    this._port.postMessage({ calls: [ref, ...calls.map((c) => ({ ...c, args: [...c.args, Number(at)] }))], flush: off, tick: off });
  }

  // Param `id` to `val`, a value from a Rust law (typed text, a table entry); the change shows when the engine
  // reports it.
  setParam(id, val, recordUndo = false, at = performance.now()) {
    const numId = Number(id) | 0;
    const numVal = Number(val);
    if (!Number.isFinite(numVal) || !this._port) return;
    if (recordUndo) this.pushUndo();
    this._input([_aeCall('engine_param_at', [numId, numVal])], at);
  }

  // The value of param `id` the Rust engine last reported.
  getParam(id) {
    const i = this._ex ? this._ex.param_snap_index(Number(id) >>> 0) : -1;
    return i >= 0 && i < this._snap.length ? this._snap[i] : 0;
  }

  // A knob gesture (KNOB_GESTURE) on `target` (a param id, or knobTargetEnv / knobTargetLfoRate): the Rust engine
  // runs the knob law on its own value. x, y: pointer px (WHEEL: y is deltaY; KEY: x is the direction).
  knobInput(target, gesture, flags, x, y, at = performance.now()) {
    this._input([_aeCall('engine_knob', [target >>> 0, gesture >>> 0, flags >>> 0, Number(x) || 0, Number(y) || 0])], at);
  }

  // The value the Rust engine holds for knob `target` in the knob's units (for a param knob, getParam).
  knobValue(target) {
    return this._num('engine_knob_value', [target >>> 0], 0);
  }

  // A pointer on keyboard wheel `wheel` (WHEEL): the Rust engine sets the wheel from y on the track (top, height).
  wheelInput(wheel, release, y, top, height, at = performance.now()) {
    this._input([_aeCall('engine_wheel', [wheel >>> 0, release ? 1 : 0, Number(y) || 0, Number(top) || 0, Number(height) || 0])], at);
  }

  // On/off button of param `id`: the Rust engine flips it.
  toggleParam(id, at = performance.now()) {
    this._input([_aeCall('engine_param_toggle', [id >>> 0])], at);
  }

  // Stepper of param `id`: the Rust engine moves it one step toward the sign of `dir`, inside its range.
  stepParam(id, dir, at = performance.now()) {
    this._input([_aeCall('engine_param_step', [id >>> 0, Number(dir) || 0])], at);
  }

  // Menu or segmented button of param `id`: the Rust engine gives it entry `index`.
  pickParam(id, index, at = performance.now()) {
    this._input([_aeCall('engine_param_pick', [id >>> 0, index >>> 0])], at);
  }

  // A wheel notch (deltaY `dy`) over EQ band `band`: the Rust engine steps its Q (engine_eq_q_wheel).
  eqQWheel(band, dy, at = performance.now()) {
    this._input([_aeCall('engine_eq_q_wheel', [band >>> 0, Number(dy) || 0])], at);
  }

  // Sets param `id` to the number a Rust call returns (a knob law only the Rust engine can evaluate).
  _setParamFrom(id, call, args) {
    if (id > 0) this._call([_aeCall(call, args), _aeCall('engine_set_param', [id, '$'])]);
  }

  // A Rust edit that changes params, with an undo step first; the changes arrive as 'param' events.
  _edit(call, args, undo = true) {
    const calls = [_aeCall(call, args)];
    if (undo) calls.unshift(_aeCall('hist_push', ['E']));
    return this._call(calls, { ask: true }).then((r) => r[r.length - 1]);
  }

  // FX rack edit (engine_fx_rack_op): 'init', 'add' (module, bus), 'remove', 'move' (module, index), 'initModule',
  // 'modulePreset' (preset index).
  fxRackOp(name, a = 0, b = 0, undo = true) {
    return this._edit('engine_fx_rack_op', [_AE_FX_RACK_OP[name] ?? -1, a >>> 0, b >>> 0], undo);
  }

  // Modules switched on in `bus`, in processing order.
  fxRackModules(bus) {
    const calls = [];
    for (let i = 0; i < FX_MODULE_NAMES.length; i++) calls.push(_aeCall('engine_fx_rack_at', [bus >>> 0, i]));
    return this._read(`rack:${bus}`, calls, (r) => {
      const end = r.findIndex((m) => m < 0);
      return end < 0 ? r : r.slice(0, end);
    }, []);
  }

  // FX slot edit on `bus` (engine_fx_slot_op): 'add' (module), 'remove', 'move' (slot, to), 'duplicate', 'toBus'
  // (slot, bus), 'bypass', 'edit', 'step' (slot, 1 down).
  fxSlotOp(name, bus, a = 0, b = 0) {
    return this._edit('engine_fx_slot_op', [_AE_FX_SLOT_OP[name] ?? -1, bus >>> 0, a >>> 0, b >>> 0]);
  }

  // Slots of `bus` in processing order as Rust codes (FX_SLOT: module kind, COPY and BYPASSED bits).
  fxSlots(bus) {
    const calls = [];
    for (let i = 0; i < _AE_COUNT.FX_SLOTS_MAX; i++) calls.push(_aeCall('engine_fx_slot_at', [bus >>> 0, i]));
    return this._read(`slots:${bus}`, calls, (r) => {
      const end = r.findIndex((c) => c < 0);
      return end < 0 ? r : r.slice(0, end);
    }, []);
  }

  // Whether the add menu offers module `m`.
  fxSlotCanAdd(m) {
    return this._num('engine_fx_slot_can_add', [m >>> 0], 0) !== 0;
  }

  // Preview curve of the FX rack (Rust FxCurve: 0 dist shape, 1 dist filter, 2 EQ, 3 delay filter, 4 filter,
  // 5 compressor), `n` points; null until the Rust engine has answered.
  fxCurve(kind, n) {
    return this._buf('engine_fx_curve_ptr', [kind >>> 0, n >>> 0], { out: 'ptr', len: n >>> 0 }, null);
  }

  // Oscillator source (Rust osc_source): whether `o` plays a sample, and the selected source key of a kind,
  // a pack item id (> 0) or -(factory bank + 1).
  oscPlaysSample(o) {
    return !!this._num('engine_osc_plays_sample', [o >>> 0], 0);
  }

  oscSourceKey(o, sample) {
    return this._num('engine_osc_source_key', [o >>> 0, sample ? 1 : 0], 0);
  }

  oscSelectPackWavetable(o, id) {
    return this._edit('engine_osc_select_pack_wavetable', [o >>> 0, id >>> 0]);
  }

  oscSelectPackSample(o, id, item) {
    const flags = (item.loop ? 1 : 0) | (item.tonal ? 2 : 0);
    const root = item.root == null ? -1 : Number(item.root);
    return this._edit('engine_osc_select_pack_sample', [o >>> 0, id >>> 0, flags, root, Number(item.bpm) || 0]);
  }

  oscSelectFactory(o, sample, bank) {
    return this._edit('engine_osc_select_factory', [o >>> 0, sample ? 1 : 0, bank >>> 0]);
  }

  // --- LFO editor: edits, views and shapes come from the Rust engine (crates/dsp/src/lfo_edit.rs) ---
  // The shape blob the Rust engine reads from its ext buffer (LFO_SHAPE, then CURVE_POINTs) from [[x, y, c]].
  _lfoBlob(pts, grid) {
    const head = { version: 1, gridX: grid ? grid[0] : 0, gridY: grid ? grid[1] : 0, points: pts.length };
    const point = ([x, y, c]) => _aeFloats('CURVE_POINT', { x, y, c });
    return Float32Array.from([..._aeFloats('LFO_SHAPE', head), ...pts.flatMap(point)]);
  }

  // Calls that leave the blob length of a user shape [[x, y, c]] or factory shape `index` as the '$' result.
  _lfoShapeCalls(shape, call, args, extra) {
    if (typeof shape === 'number') {
      return [_aeCall('engine_lfo_factory_points', [shape]), _aeCall(call, args.map((a) => (a === 'len' ? '$' : a)), extra)];
    }
    const blob = this._lfoBlob(shape);
    return [_aeCall(call, args.map((a) => (a === 'len' ? blob.length : a)), { ...extra, put: [{ to: 'ext', data: blob }] })];
  }

  // Marks the Rust engine state an LFO drag starts from; lfoEdit(..., 'mark') pushes it as the undo step on the
  // first edit of the drag that changes something.
  lfoMark() {
    this._call([_aeCall('hist_mark', ['E'])], { quiet: true });
  }

  // An LFO edit; resolves -1 rejected, 0 unchanged, > 0 changed. The undo step is pushed only when it changed.
  _lfoRun(edit, undo) {
    const calls = [{ ...edit, need: true }];
    if (undo === true) calls.unshift(_aeCall('hist_mark', ['E']));
    if (undo) calls.push(_aeCall('hist_push_mark'));
    return this._call(calls, { ask: true }).then((r) => r[undo === true ? 1 : 0]);
  }

  // Editor operation LFO_OP.* on LFO l. undo: true, false, or 'mark' inside a drag (see lfoMark).
  lfoEdit(l, op, args = [], undo = false) {
    const a = (i) => Number(args[i]) || 0;
    const select = op === LFO_OP.Select || op === LFO_OP.SelectRect;
    return this._lfoRun(_aeCall('engine_lfo_edit', [l, op, a(0), a(1), a(2), a(3), a(4)]), select ? false : undo);
  }

  // Everything the LFO editor draws for a plot `width` px wide, or null.
  lfoView(l, width) {
    return this._read(`lfoView:${l}:${width}`, [_aeCall('engine_lfo_view', [l, width], { out: 'ext' })], (r) => {
      const b = r[0].data;
      if (!b.length) return null;
      const [head] = _aeRecords('LFO_VIEW', b, 0, 1);
      const n = head.points;
      const h0 = _aeStride('LFO_VIEW') + n * _aeStride('LFO_POINT');
      const points = _aeRecords('LFO_POINT', b, _aeStride('LFO_VIEW'), n).map((p) => ({
        x: p.x, y: p.y, c: p.c, sel: p.sel > 0, bus: [p.busX, p.busY, p.busC], yRange: [p.yLo, p.yHi], xRange: [p.xLo, p.xHi],
      }));
      const handles = [];
      for (let i = 0; i < n - 1; i++) handles.push(Number.isNaN(b[h0 + 2 * i]) ? null : [b[h0 + 2 * i], b[h0 + 2 * i + 1]]);
      const l0 = h0 + 2 * (n - 1);
      const o0 = l0 + 2 * head.linePairs;
      return {
        points,
        handles,
        line: b.subarray(l0, o0),
        output: b.subarray(o0, o0 + head.outputLen),
        on: head.on > 0,
        gridX: head.gridX,
        gridY: head.gridY,
        loopX: head.loopX,
        phase: head.phase,
        type: head.type,
        selected: head.selected,
      };
    }, null);
  }

  // LFO l's live dot and tail from the Rust engine's last tick (engine_lfo_traces), or null before the first.
  lfoTrace(l) {
    const b = this._lfoTraces;
    if (b.length <= l) return null;
    const t = b.subarray(b[l], b[l + 1]);
    return { dot: t.subarray(0, 2), line: t.subarray(2) };
  }

  // --- Curve editors: VELO / NOTE response curves and matrix row curves (crates/dsp/src/curve_edit.rs) ---
  // A pointer event CURVE_GESTURE.* on editor `target` at pixel (x, y) of a w x h canvas. A press marks the undo
  // state and the first change of its drag pushes it; a double click or Init is one undo step.
  curveGesture(target, kind, x, y, w, h, flags) {
    const g = _aeCall('engine_curve_gesture', [target, kind, x, y, w, h, flags], { need: true });
    const mark = _aeCall('hist_mark', ['E']);
    const push = _aeCall('hist_push_mark');
    if (kind === CURVE_GESTURE.down) this._call([mark, g]);
    else if (kind === CURVE_GESTURE.move) this._call([g, push]);
    else if (kind === CURVE_GESTURE.up) this._call([g]);
    else this._call([mark, g, push]);
  }

  // What curve editor `target` draws on a w x h canvas: { line, points, handles, dragged, handle }, or null.
  curveView(target, w, h) {
    const key = `curveView:${target}:${w}:${h}`;
    return this._read(key, [_aeCall('engine_curve_view', [target, w, h], { out: 'ext' })], (r) => {
      const b = r[0].data;
      if (!b.length) return null;
      const [head] = _aeRecords('CURVE_VIEW', b, 0, 1);
      const xy = _aeStride('CURVE_XY');
      const at1 = _aeStride('CURVE_VIEW');
      const at2 = at1 + head.line * xy;
      const at3 = at2 + head.points * xy;
      return {
        line: _aeRecords('CURVE_XY', b, at1, head.line),
        points: _aeRecords('CURVE_XY', b, at2, head.points),
        handles: _aeRecords('CURVE_HANDLE', b, at3, head.handles),
        dragged: head.dragged,
        handle: head.handle > 0,
      };
    }, null);
  }

  // A pointer event CURVE_GESTURE.* on the arp pattern graph at pixel (x, y) of a w x h canvas; undo as
  // curveGesture.
  arpGraphGesture(kind, x, y, w, h, flags) {
    const g = _aeCall('engine_arp_graph_gesture', [kind, x, y, w, h, flags], { need: true });
    const mark = _aeCall('hist_mark', ['E']);
    const push = _aeCall('hist_push_mark');
    if (kind === CURVE_GESTURE.down) this._call([mark, g]);
    else if (kind === CURVE_GESTURE.move) this._call([g, push]);
    else if (kind === CURVE_GESTURE.up) this._call([g]);
    else this._call([mark, g, push]);
  }

  // A double click or tap (CURVE_GESTURE.double) at x on the accent lane, w pixels wide, under the arp graph.
  arpAccentGesture(kind, x, w) {
    const g = _aeCall('engine_arp_accent_gesture', [kind, x, w], { need: true });
    this._call([_aeCall('hist_mark', ['E']), g, _aeCall('hist_push_mark')]);
  }

  arpGraphOn() {
    return !!this._num('engine_arp_graph_on', [], 0);
  }

  // What the arp pattern graph draws on a w x h canvas: { lines, notes, dragged }, or null while the arp SHAPE
  // is not Pattern.
  arpGraphView(w, h) {
    return this._read(`arpGraph:${w}:${h}`, [_aeCall('engine_arp_graph_view', [w, h], { out: 'ext' })], (r) => {
      const b = r[0].data;
      if (!b.length) return null;
      const [head] = _aeRecords('ARP_GRAPH', b, 0, 1);
      const at1 = _aeStride('ARP_GRAPH');
      const at2 = at1 + head.lines * _aeStride('ARP_GRAPH_LINE');
      return {
        lines: _aeRecords('ARP_GRAPH_LINE', b, at1, head.lines),
        notes: _aeRecords('ARP_GRAPH_NOTE', b, at2, head.notes),
        dragged: head.dragged,
      };
    }, null);
  }

  // Matrix row `slot`'s source (aux false) or aux curve as a curve editor target.
  curveTargetOfRow(slot, aux) {
    return this._ex.engine_curve_target_of_row(slot >>> 0, aux ? 1 : 0);
  }

  // Marks the undo state a curve field drag starts from (see curveFieldSet).
  curveFieldMark() {
    this._call([_aeCall('hist_mark', ['E'])], { quiet: true });
  }

  // Sets CURVE_FIELD `field` of a matrix row curve from knob position `pos` (0..1). undo: true for one undo
  // step, 'mark' inside a drag (the first change pushes the state curveFieldMark kept).
  curveFieldSet(target, field, pos, undo = true) {
    const set = _aeCall('engine_curve_field_set', [target, field, Number(pos) || 0], { need: true });
    const calls = [set, _aeCall('hist_push_mark')];
    if (undo === true) calls.unshift(_aeCall('hist_mark', ['E']));
    this._call(calls);
  }

  // [value, knob position] per CURVE_FIELD of a matrix row curve.
  curveFields(target) {
    return this._buf('engine_curve_fields', [target], { out: 'ext' }, _AE_EMPTY_F32);
  }

  curveFieldText(target, field) {
    return this._read(`curveFieldText:${target}:${field}`, [_aeCall('engine_curve_field_text', [target, field], { out: 'text' })], (r) => _aeText(r[0].data), '');
  }

  veloLegato() {
    return !!this._num('engine_velo_legato', [], 0);
  }

  setVeloLegato(on) {
    this._call([_aeCall('hist_push', ['E']), _aeCall('engine_velo_legato_set', [on ? 1 : 0])]);
  }

  // Resolves with n evenly spaced values of a user shape [[x, y, c]] or factory shape `index`.
  lfoShapeCurve(shape, n) {
    const key = `${n}:${typeof shape === 'number' ? shape : JSON.stringify(shape)}`;
    if (!this._shapeCurves.has(key)) {
      const calls = this._lfoShapeCalls(shape, 'engine_lfo_blob_curve', ['len', n], { out: 'ext' });
      this._shapeCurves.set(key, this._call(calls, { ask: true, quiet: true }).then((r) => r[r.length - 1].data));
    }
    return this._shapeCurves.get(key);
  }

  // Whether LFO l plays user shape [[x, y, c]] or factory shape `index`.
  lfoPlaysShape(l, shape) {
    const key = `plays:${l}:${typeof shape === 'number' ? shape : JSON.stringify(shape)}`;
    return this._read(key, this._lfoShapeCalls(shape, 'engine_lfo_matches', [l, 'len']), (r) => r[r.length - 1] === 1, false);
  }

  lfoFactoryMatch(l) {
    return this._num('engine_lfo_factory_match', [l], -1);
  }

  // Loads user shape points [[x, y, c]] (grid [x, y] optional) into LFO l, with undo.
  lfoLoadPoints(l, pts, grid) {
    const blob = this._lfoBlob(pts, grid);
    return this._lfoRun(_aeCall('engine_lfo_load_points', [l, blob.length], { put: [{ to: 'ext', data: blob }] }), true);
  }

  // The current points of LFO l as [[x, y, c]] for saving a user shape.
  lfoPoints(l) {
    const v = this.lfoView(l, 16);
    return v ? v.points.map((p) => [p.x, p.y, p.c]) : [];
  }

  // Sync divisions DELAY and RISE step through with BPM on (value v > 0 is entry v - 1).
  lfoTimeDivs() {
    return this._lists.timeDivs;
  }

  // Synced-rate menu of LFO l: { list: [[div, tripDot]], cur }.
  lfoRateMenu(l) {
    return this._read(`rateMenu:${l}`, [_aeCall('engine_lfo_rate_menu', [l], { out: 'ext' })], (r) => {
      const [head] = _aeRecords('LFO_RATE_MENU', r[0].data, 0, 1);
      const rates = _aeRecords('LFO_RATE', r[0].data, _aeStride('LFO_RATE_MENU'), head.count);
      return { list: rates.map((e) => [e.div, e.tripDot]), cur: head.cur };
    }, { list: [], cur: -1 });
  }

  // Resolves true when dst took over every setting of src.
  lfoCopy(src, dst) {
    return this._lfoRun(_aeCall('engine_lfo_copy', [src, dst]), true).then((r) => r > 0);
  }

  // Turns LFO l's shape into oscillator osc's wavetable and selects it there.
  lfoToWavetable(l, osc) {
    return this._lfoRun(_aeCall('engine_lfo_wavetable_apply', [l, osc]), true).then((r) => r > 0);
  }

  // { counts: matrix rows per LFO, visible: LFO tabs to show }.
  lfoAssignments() {
    return this._read('lfoAssignments', [_aeCall('engine_lfo_assignments', [], { out: 'ext' })], (r) => {
      const b = Array.from(r[0].data);
      return { counts: b.slice(0, _AE_COUNT.LFOS), visible: b[_AE_COUNT.LFOS] };
    }, { counts: new Array(_AE_COUNT.LFOS).fill(0), visible: _AE_COUNT.LFOS });
  }

  // Matrix destination of the (skip + 1)th bus no point of LFO l uses (0 when none is free).
  lfoNextBusParam(l, skip = 0) {
    return this._num('engine_lfo_next_bus_param', [l, skip], 0);
  }

  // Bus number (1-based) of matrix destination id on LFO l, or 0.
  lfoBusOfParam(l, id) {
    return this._ex.engine_lfo_bus_of_param(l, id);
  }

  // Weight of each point in a relative drag of point i (0 = not moving).
  lfoDragWeights(l, i) {
    return this._read(`dragWeights:${l}:${i}`, [_aeCall('engine_lfo_drag_weights', [l, i], { out: 'ext' })], (r) => Array.from(r[0].data), []);
  }

  // True when LFO l's depth / skew / steps / invert change its shape.
  lfoExtrasActive(l) {
    return this._num('engine_lfo_extras_active', [l], 0) > 0;
  }

  // --- Factory LFO shapes: generated and loaded by the Rust engine; JS only lists them ---
  getLfoFactoryShapes() {
    if (!this._lfoFactory) {
      this._lfoFactory = Object.freeze(this._lists.lfo.map((t, i) => Object.freeze({ index: i, name: t[0], category: t[1], syncDiv: Number(t[2]), tripDot: Number(t[3]) })));
    }
    return this._lfoFactory;
  }

  loadLfoFactoryShape(lfoIdx, index, withRate = false) {
    return this._lfoRun(_aeCall('engine_lfo_factory_load', [lfoIdx | 0, index | 0, withRate ? 1 : 0]), false).then((r) => r > 0);
  }

  // --- Modulation matrix: every edit is a Rust op (crates/wasm/src/matrix.rs) ---
  // Resolves with the op's result; the params it changed arrive as 'param' events.
  matrixOp(fn, args = [], opts = {}) {
    return this._edit(fn, args, !!opts.undo);
  }

  // Lock Matrix (this session only) and the matrix preferences (kept in localStorage).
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
    this._call([
      _aeCall('mod_lock_set', [f.lock ? 1 : 0]),
      _aeCall('mod_pref_set', [0, f.limitDepth ? 1 : 0]),
      _aeCall('mod_pref_set', [1, f.exprYBi ? 1 : 0]),
    ]);
  }

  // A read-only matrix query returning one number (-1 until the Rust engine has answered).
  matrixCall(fn, args = []) {
    return this._num(fn, args, -1);
  }

  // A read-only matrix export that leaves `count * stride` floats in the ext PCM buffer.
  matrixRead(fn, args = [], stride = 1) {
    return this._buf(fn, args, { out: 'ext', mul: stride }, _AE_EMPTY_F32);
  }

  // Knob rings: [{ id, lo, hi, cur, src (-1 mixed), active }] from the Rust engine's last tick.
  getModView() {
    const b = this._modView;
    return _aeRecords('MOD_RING', b, 1, b[0] | 0).map((ring) => ({ ...ring, active: ring.active >= 0.5 }));
  }

  // The last tick's knob rings as the Rust engine wrote them: [count, then MOD_RING records].
  getModViewBuffer() {
    return this._modView;
  }

  // What each modulated control shows while source `selected` is open (Rust: mod_knob_state). The same
  // array until the Rust engine's answer changes.
  getKnobStates(selected) {
    const st = this._ex.mod_knob_state_stride();
    const key = `knobStates:${selected | 0}`;
    return this._read(key, [_aeCall('mod_knob_state', [selected | 0], { out: 'ext', mul: st })], (r) => _aeKnobStates(r[0].data, st), _AE_NO_STATES);
  }

  // Depth drag of `source` on `dest` (Rust: mod_drag_depth, mod_depth_text). Resolves with the row's slot
  // (negative when refused), what the knob shows now and the readout ("+50.0 %", then the reach after a tab).
  modDepthDrag(source, dest, depth) {
    const args = [source | 0, Number(dest) >>> 0];
    const st = this._ex.mod_knob_state_stride();
    return this._call(
      [
        _aeCall('mod_drag_depth', [...args, Number(depth) || 0]),
        _aeCall('mod_knob_state', [source | 0], { out: 'ext', mul: st }),
        _aeCall('mod_depth_text', args, { out: 'text' }),
      ],
      { ask: true },
    ).then((r) => ({
      slot: r[0],
      state: _aeKnobStates(r[1].data, st).find((k) => k.dest === args[1]) || null,
      text: _aeText(r[2].data),
    }));
  }

  // Readout of the row from `source` into `dest`; '' until the Rust engine has answered or when there is none.
  modDepthText(source, dest) {
    const args = [source | 0, Number(dest) >>> 0];
    return this._read(`depthText:${args}`, [_aeCall('mod_depth_text', args, { out: 'text' })], (r) => _aeText(r[0].data), '');
  }

  // A link made from either end (crates/wasm/src/mod_assign.rs mod_link, mod_macro_drop): the undo step is kept only
  // when a row was made. Resolves { code (> 0 made, 0 already there, < 0 refused), slot, text (depth readout) }.
  modLink(fn, args, source, dest) {
    const pair = [source | 0, Number(dest) >>> 0];
    return this._call(
      [
        _aeCall('mod_find', pair),
        _aeCall('hist_mark', ['E']),
        _aeCall(fn, args, { need: true }),
        _aeCall('hist_push_mark'),
        _aeCall('mod_depth_text', pair, { out: 'text' }),
      ],
      { ask: true },
    ).then((r) => {
      const code = r[2];
      return { code, slot: code > 0 ? code - 1 : code === 0 ? r[0] : code, text: r[4] ? _aeText(r[4].data) : '' };
    });
  }

  // One undo step around a drag: mark before the first edit, push once it ends.
  gestureBegin() {
    this._call([_aeCall('hist_mark', ['E'])], { quiet: true });
  }

  gestureEnd() {
    this._call([_aeCall('hist_push_mark')], { ask: true }).catch(() => {});
  }

  // Slot curve blob: [on, rise ms, fall ms, link, delay, delay sync, n, then x, y, tension per point].
  // The source curve (aux false) also carries the slot's DELAY (ms, or beats when synced).
  getModCurve(slot, aux) {
    const b = this.matrixRead('mod_curve_get', [slot | 0, aux ? 1 : 0]);
    if (!b.length) return null;
    const [head] = _aeRecords('MOD_CURVE', b, 0, 1);
    const points = _aeRecords('CURVE_POINT', b, _aeStride('MOD_CURVE'), head.points);
    return { ...head, on: head.on >= 0.5, link: head.link >= 0.5, delaySync: head.delaySync >= 0.5, points };
  }

  // --- Recording and export ---
  isRecording() {
    return !!this._rec;
  }

  // The Rust engine collects its own output while recording (crates/dsp capture); the thread that runs
  // the audio callback hands the chunks over, so UI load on this thread cannot drop audio.
  async startRecording() {
    if (this._rec) return;
    await this.ensureRunning();
    const rec = { l: [], r: [], frames: 0, dropped: 0, done: null };
    this._call([_aeCall('capture_start')], { quiet: true });
    this._rec = rec;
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

  getRecordingSeconds() {
    return this._rec ? this._rec.frames / this._ctx.sampleRate : 0;
  }

  _takeOf(rec) {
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
  }

  // Resolves with the take { l, r, sampleRate, dropped } once the last chunk has arrived (null when not recording).
  stopRecording() {
    const rec = this._rec;
    if (!rec) return Promise.resolve(null);
    this._rec = null;
    this._recEnding = rec;
    return new Promise((resolve) => {
      const timer = setTimeout(() => {
        if (rec.done) rec.done();
      }, 2000);
      rec.done = () => {
        clearTimeout(timer);
        rec.done = null;
        if (this._recEnding === rec) this._recEnding = null;
        resolve(this._takeOf(rec));
      };
      this._call([_aeCall('capture_stop')], { quiet: true });
    });
  }

  // Bounce: the Rust engine plays the pattern from its start for `bars` bars, stops it, and ends the take
  // `tailBars` bars later by itself. Resolves with the take as stopRecording does (null while recording).
  async bounce(bars, tailBars) {
    if (this._rec) return null;
    await this.ensureRunning();
    const rec = { l: [], r: [], frames: 0, dropped: 0, done: null };
    this._rec = rec;
    return new Promise((resolve, reject) => {
      rec.done = () => {
        rec.done = null;
        if (this._rec === rec) this._rec = null;
        resolve(this._takeOf(rec));
      };
      this._call([_aeCall('capture_bounce', [bars, tailBars])], { ask: true, quiet: true }).catch((err) => {
        if (this._rec === rec) this._rec = null;
        reject(err);
      });
    });
  }

  // Keyboard TRANSPOSE / KEY / SCALE: the Rust engine conforms keyboard, MIDI, clip and arp notes
  setKeyboardTuning(t) {
    if (t.transpose != null) this.setParam(_AE_PARAM_ID.KB_TRANSPOSE, t.transpose);
    if (t.key != null) this.setParam(_AE_PARAM_ID.KB_KEY, t.key);
    if (t.scale != null) this.setParam(_AE_PARAM_ID.KB_SCALE, t.scale);
  }

  getKeyboardTuning() {
    const at = (id) => Math.round(this.getParam(id));
    return { transpose: at(_AE_PARAM_ID.KB_TRANSPOSE), key: at(_AE_PARAM_ID.KB_KEY), scale: at(_AE_PARAM_ID.KB_SCALE) };
  }

  // Loads the Rust engine's init patch (the reference synth's "Init Preset"); it removes every lock (Rust history)
  // and is the sound edits are measured from.
  loadInitPatch() {
    const calls = [_aeCall('hist_init_patch', ['E']), _aeCall('hist_set_clean', ['E']), _aeCall('engine_all_notes_off')];
    return this._bulk(calls).then((r) => this._syncLocks().then(() => {
      this._userPresetName = null;
      this._presetKind = PB_KIND.INIT;
      this._emit('preset', this._presetIndex);
      return r;
    }));
  }

  // The loaded sound: { kind (PB_KIND), index (factory), name (user) }.
  presetRef() {
    return { kind: this._presetKind ?? PB_KIND.FACTORY, index: this._presetIndex, name: this._userPresetName || '' };
  }

  // File formats (crates/formats): one job per wasm instance, bytes in, results read back.
  _fmt() {
    const ex = this._ex;
    if (!ex || typeof ex.formats_job_new !== 'function') throw new Error('Audio is not ready');
    if (!this._fmtJob || this._fmtJob.ex !== ex) this._fmtJob = { ex, job: ex.formats_job_new() };
    return this._fmtJob;
  }

  _fmtBytes(ptr, len) {
    return _aeMem(this._fmtJob.ex, Uint8Array, ptr, len).slice();
  }

  _fmtText() {
    const { ex, job } = this._fmtJob;
    return new TextDecoder().decode(this._fmtBytes(ex.formats_job_text_ptr(job), ex.formats_job_text_len(job)));
  }

  _fmtBuf(i) {
    const { ex, job } = this._fmtJob;
    return _aeMem(ex, Float32Array, ex.formats_job_buf_ptr(job, i), ex.formats_job_buf_len(job, i)).slice();
  }

  _fmtInput(bytes) {
    const { ex, job } = this._fmtJob;
    const ptr = ex.formats_job_input(job, bytes.length);
    if (!ptr) throw new Error(`File is too large (${mbText(bytes.length, 0)})`);
    _aeMem(ex, Uint8Array, ptr, bytes.length).set(bytes);
  }

  // l / r: Float32Array channels (r optional) -> Blob of a 16-bit WAV file.
  encodeWav(l, r, sampleRate, format = 16) {
    const { ex, job } = this._fmt();
    const chans = r ? [l, r] : [l];
    chans.forEach((c, i) => {
      const ptr = ex.formats_job_buf_reserve(job, i, c.length);
      _aeMem(ex, Float32Array, ptr, c.length).set(c);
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
    const p = _aeBytes(path).subarray(0, _AE_SIZE.PATH_MAX);
    const ptr = ex.formats_job_path(job, p.length);
    _aeMem(ex, Uint8Array, ptr, p.length).set(p);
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

  // Next imported item: { info, patch, bufs } or null when the queue is empty. Embedded tables in info.wavetables
  // ({ osc, buf, frames, cycle }) keep their own frame count.
  presetImportNext() {
    const { ex, job } = this._fmt();
    if (!ex.formats_import_next(job)) return null;
    const info = JSON.parse(this._fmtText());
    const patch = new TextDecoder().decode(this._fmtBytes(ex.formats_job_patch_ptr(job), ex.formats_job_patch_len(job)));
    const used = [...(info.wavetables || []), ...(info.samples || [])].map((x) => x.buf);
    const bufs = [];
    for (const i of used) bufs[i] = this._fmtBuf(i);
    return { info, patch, bufs };
  }

  // Ends the run: { kept, lines } where lines say what was skipped.
  presetImportFinish() {
    const { ex, job } = this._fmt();
    ex.formats_import_finish(job);
    return JSON.parse(this._fmtText());
  }

  // Stored wavetable text of an older import (kept in browser storage) -> the oscillators' content wavetables;
  // returns how many loaded.
  applyWavetableText(text) {
    let loaded = 0;
    for (const t of this.unpackWavetableText(text)) if (this.setContentWavetable(t.osc, t.pcm)) loaded++;
    return loaded;
  }

  // Asset import (crates/formats/src/assets): one run per import; the Rust engine reads, routes and reports.
  _assets() {
    const ex = this._ex;
    if (!ex || typeof ex.assets_job_new !== 'function') throw new Error('Audio is not ready');
    if (!this._assetJob || this._assetJob.ex !== ex) this._assetJob = { ex, job: ex.assets_job_new() };
    return this._assetJob;
  }

  _assetBytes(ptr, len) {
    return _aeMem(this._assetJob.ex, Uint8Array, ptr, len).slice();
  }

  _assetText() {
    const { ex, job } = this._assetJob;
    return _aeText(this._assetBytes(ex.assets_text_ptr(job), ex.assets_text_len(job)));
  }

  _assetPath(text) {
    const { ex, job } = this._assets();
    const p = _aeBytes(text).subarray(0, _AE_SIZE.PATH_MAX);
    _aeMem(ex, Uint8Array, ex.assets_job_path(job, p.length), p.length).set(p);
  }

  // opts: { target: 0 page / 1 wavetable / 2 sample / 3 noise, osc, mode (import mode code), split (samples) }
  assetsBegin(opts = {}) {
    const { ex, job } = this._assets();
    ex.assets_begin(job, opts.target >>> 0, opts.osc >>> 0, opts.mode >>> 0, opts.split >>> 0);
  }

  assetsWants(path, size) {
    this._assetPath(path);
    return !!this._assetJob.ex.assets_wants(this._assetJob.job, size);
  }

  assetsAdd(bytes, path) {
    this._assetPath(path);
    const { ex, job } = this._assetJob;
    const ptr = ex.assets_job_input(job, bytes.length);
    if (!ptr) throw new Error(`File is too large (${mbText(bytes.length, 0)})`);
    _aeMem(ex, Uint8Array, ptr, bytes.length).set(bytes);
    return ex.assets_add(job);
  }

  // Next item: { info, patch, bytes, bufs } or null when the run is done.
  assetsNext() {
    const { ex, job } = this._assets();
    if (!ex.assets_next(job)) return null;
    const info = JSON.parse(this._assetText());
    const patch = _aeText(this._assetBytes(ex.assets_patch_ptr(job), ex.assets_patch_len(job)));
    const bytes = this._assetBytes(ex.assets_out_ptr(job), ex.assets_out_len(job));
    const bufs = [];
    for (let i = 0; ; i++) {
      const len = ex.assets_buf_len(job, i);
      if (!len) break;
      bufs.push(_aeMem(ex, Float32Array, ex.assets_buf_ptr(job, i), len).slice());
    }
    return { info, patch, bytes, bufs };
  }

  // Ends the run: { kept, lines } where lines say what was left out.
  assetsFinish() {
    const { ex, job } = this._assets();
    ex.assets_finish(job);
    return JSON.parse(this._assetText());
  }

  // The cycle-length field: { samples (0 when invalid), label }.
  assetsSplitParse(text) {
    this._assetPath(text);
    const samples = this._assetJob.ex.assets_split_parse(this._assetJob.job);
    return { samples, label: samples ? this._assetText() : '' };
  }

  // Noise oscillator Sample type: chans = [left] or [left, right] Float32Arrays at `rate`.
  loadNoiseSample(chans, rate) {
    if (!this._port || !chans || !chans.length || !chans[0].length) return false;
    const frames = chans[0].length;
    const two = chans.length > 1 && chans[1].length === frames;
    const data = new Float32Array(two ? 2 * frames : frames);
    data.set(chans[0]);
    if (two) data.set(chans[1], frames);
    this._call([
      _aeCall('engine_load_noise_sample', [frames, two ? 2 : 1, Number(rate)], { put: [{ to: 'pcm', data }] }),
      _aeCall('engine_pcm_in_free'),
    ]);
    return true;
  }

  // --- Multisample instruments and patch assets: every decision is the Rust side's
  // (crates/formats/src/assets/{instrument_store,resolve}.rs, crates/dsp/src/{transfer,multisample,asset_ref}.rs)

  // Bytes into the input buffer of a page-side job ({ ex, job }).
  _jobInput(j, bytes) {
    const ptr = j.ex.assets_job_input(j.job, bytes.length);
    if (!ptr && bytes.length) throw new Error(`File is too large (${mbText(bytes.length, 0)})`);
    if (bytes.length) _aeMem(j.ex, Uint8Array, ptr, bytes.length).set(bytes);
  }

  _jobText(j) {
    const len = j.ex.assets_text_len(j.job);
    return _aeText(_aeMem(j.ex, Uint8Array, j.ex.assets_text_ptr(j.job), len).slice());
  }

  // The order to read picked files in (indices into `paths`).
  assetsReadOrder(paths) {
    const j = this._assets();
    this._jobInput(j, _aeBytes(paths.join('\n')));
    j.ex.assets_read_order(j.job);
    return JSON.parse(this._jobText(j));
  }

  assetsInputDone() {
    const j = this._assets();
    j.ex.assets_input_done(j.job);
  }

  // Id of the stored item of `list` (a library index) that answers hash / name, 0 for none.
  assetsLookup(list, hash, name) {
    const j = this._assets();
    this._assetPath(`${hash || ''}\t${name || ''}`);
    this._jobInput(j, _aeBytes(JSON.stringify(list || [])));
    return j.ex.assets_lookup(j.job);
  }

  // What to do about a loaded patch's assets: { load: [...], missing: [...] }.
  async assetsResolvePlan(libraries) {
    const r = await this._call([_aeCall('engine_asset_report', [], { out: 'text' })], { ask: true, quiet: true });
    const j = this._assets();
    const report = r[0].data;
    const libs = _aeBytes(JSON.stringify(libraries || {}));
    const input = new Uint8Array(report.length + 1 + libs.length);
    input.set(report);
    input.set(libs, report.length + 1);
    this._jobInput(j, input);
    j.ex.assets_resolve_plan(j.job);
    return JSON.parse(this._jobText(j));
  }

  // Transfers run in their own page-side job, apart from import runs.
  _xfer() {
    const ex = this._ex;
    if (!ex || typeof ex.assets_job_new !== 'function') throw new Error('Audio is not ready');
    if (!this._xferJob || this._xferJob.ex !== ex) this._xferJob = { ex, job: ex.assets_job_new() };
    return this._xferJob;
  }

  // Starts sending a stored instrument (its head file bytes) to oscillator `osc`; throws why it cannot.
  xferOpen(osc, headBytes) {
    const j = this._xfer();
    this._jobInput(j, headBytes);
    if (!j.ex.assets_xfer_open(j.job, osc >>> 0)) throw new Error(this._jobText(j));
  }

  // { kind: 'message', bytes } | { kind: 'need', index } | { kind: 'done' }
  xferNext() {
    const j = this._xfer();
    const r = j.ex.assets_xfer_next(j.job);
    if (r === 1) {
      const len = j.ex.assets_out_len(j.job);
      return { kind: 'message', bytes: _aeMem(j.ex, Uint8Array, j.ex.assets_out_ptr(j.job), len).slice() };
    }
    if (r === 2) return { kind: 'need', index: j.ex.assets_xfer_need(j.job) };
    return { kind: 'done' };
  }

  // The sample file asked for (empty when the store has none).
  xferFeed(bytes) {
    const j = this._xfer();
    this._jobInput(j, bytes || new Uint8Array(0));
    j.ex.assets_xfer_feed(j.job);
  }

  // Posts one transfer message to the audio side: { code: 1 installed / 0 accepted / -1 refused, reason }.
  xferApply(bytes) {
    const calls = [_aeCall('engine_xfer_apply', [bytes.length], { put: [{ to: 'file', data: bytes }] }), _aeCall('engine_xfer_reason', [], { out: 'text' })];
    return this._call(calls, { ask: true, quiet: true }).then((r) => ({ code: r[0], reason: r[0] < 0 ? _aeText(r[1].data) : '' }));
  }

  // The Multisample display of `osc`: rectangles [x, y, width, height, style] for a w x h canvas.
  msView(osc, w, h, wave) {
    const call = _aeCall('engine_ms_view', [osc | 0, w, h, wave ? 1 : 0], { out: 'ext', mul: 5 });
    return this._call([call], { ask: true, quiet: true }).then((r) => r[0].data);
  }

  // PANEL_STATE of each control of oscPanelLayout(osc, mode) for the params the Rust engine holds; fires 'view'
  // when its answer changes.
  oscPanelStates(osc, mode) {
    const args = [osc >>> 0, mode >>> 0, this._ex.osc_pane_open(osc >>> 0)];
    return this._buf('engine_osc_panel_states', args, { out: 'ext' }, _AE_EMPTY_F32);
  }

  // Opens or closes the pane of oscillator `osc` (the multisample envelope); true when open.
  toggleOscPane(osc) {
    return this._ex.osc_pane_toggle(osc >>> 0) > 0;
  }

  // DISPLAY_ITEM records of the Sample / Granular / Spectral display of `osc` (env: its multisample envelope graph).
  oscView(osc, w, h, env) {
    const call = _aeCall(env ? 'engine_ms_env_view' : 'engine_osc_view', [osc >>> 0, w, h], { out: 'ext', mul: _aeStride('DISPLAY_ITEM') });
    return this._call([call], { ask: true, quiet: true }).then((r) => r[0].data);
  }

  // { items: DISPLAY_ITEM records, view: WT_VIEW } of the Wavetable display of `osc` for a w x h px canvas.
  oscWtView(osc, w, h) {
    const calls = [
      _aeCall('engine_osc_wt_view', [osc >>> 0, w, h], { out: 'ext', mul: _aeStride('DISPLAY_ITEM') }),
      _aeCall('engine_osc_wt_mode', [osc >>> 0]),
    ];
    return this._call(calls, { ask: true, quiet: true }).then((r) => ({ items: r[0].data, view: r[1] }));
  }

  // Turns the Wavetable display of `osc` to its next view.
  oscWtViewNext(osc) {
    return this._call([_aeCall('engine_osc_wt_mode_next', [osc >>> 0])], { ask: true, quiet: true });
  }

  // A pointer event on the display of `osc` (env: its envelope graph), in px of a w x h display: the Rust engine
  // decides the gesture; an edit takes one undo step and the params it returns are set.
  async oscPointer(osc, env, phase, x, y, w, h) {
    const calls = [
      _aeCall('engine_osc_pointer', [osc >>> 0, env ? 1 : 0, phase >>> 0, x, y, w, h], { out: 'ext', mul: _aeStride('PARAM_VALUE') }),
      _aeCall('engine_osc_gesture', []),
    ];
    const r = await this._call(calls, { ask: true, quiet: true });
    if (r[1] === _AE_GESTURE.EDIT) this.pushUndo();
    _aeRecords('PARAM_VALUE', r[0].data, 0, r[0].r).forEach((p) => this.setParam(p.id, p.value, false));
    return r[1];
  }

  // A wheel turn over the display of `osc` zooms it around x (px of a w px wide display).
  oscWheel(osc, x, w, dy) {
    this._call([_aeCall('engine_osc_wheel', [osc >>> 0, x, w, dy])], { quiet: true });
  }

  // { text, missing } of the instrument of `osc`.
  msLabel(osc) {
    const calls = [_aeCall('engine_ms_label', [osc | 0], { out: 'text' }), _aeCall('engine_ms_label_missing', [osc | 0])];
    return this._call(calls, { ask: true, quiet: true }).then((r) => ({ text: _aeText(r[0].data), missing: r[1] > 0 }));
  }

  // Switch to Single Sample: the last zone played becomes the oscillator's sample.
  msToSingleSample(osc) {
    return this._bulk([_aeCall('hist_push', ['E']), _aeCall('engine_ms_to_single_sample', [osc | 0])]).then((r) => r[1] > 0);
  }

  // [{ slot, kind, hash, state, name }] for every asset slot the audio side holds or a patch named.
  assetReport() {
    return this._call([_aeCall('engine_asset_report', [], { out: 'text' })], { ask: true, quiet: true }).then((r) =>
      _aeText(r[0].data)
        .split('\n')
        .filter(Boolean)
        .map((line) => {
          const [slot, kind, hash, state, name] = line.split('\t');
          return { slot, kind, hash, state, name };
        })
    );
  }

  // Names an asset just loaded: what 0 tuning, 1 noise sample, 2 content table of OSC `index`, 3 user table.
  nameAsset(what, index, name) {
    const data = _aeBytes(String(name || '').slice(0, 96));
    this._call([_aeCall('engine_asset_name', [what | 0, index | 0, data.length], { put: [{ to: 'text', data }] })], { quiet: true });
  }

  // Tuning-file offsets (128 semitone values) or null to clear.
  setTuning(offsets) {
    if (!this._port) return false;
    const data = offsets && offsets.length >= 128 ? Float32Array.from(offsets).subarray(0, 128) : new Float32Array(0);
    this._call([_aeCall('engine_set_tuning', [data.length], { put: [{ to: 'ext', data }] })]);
    return true;
  }

  // --- CONVOLVE impulses (crates/wasm/src/conv.rs): the Rust engine in the worklet says what it needs, this thread's
  // instance without a Rust engine prepares it, the kernel goes back in chunks ---
  // Resolves with null or { token, ir, size, minPhase, attack, decay, damp, sampleRate, fallback }.
  convRequest() {
    if (!this._port) return Promise.resolve(null);
    return this._call([_aeCall('engine_conv_request', [], { out: 'ext', len: 9 })], { ask: true, quiet: true }).then((r) => {
      const { r: token, data } = r[0];
      if (!token) return null;
      const [, ir, size, minPhase, attack, decay, damp, sampleRate, fallback] = data;
      return { token, ir, size, minPhase: minPhase >= 0.5, attack, decay, damp, sampleRate, fallback };
    });
  }

  // { blob, report } for a request, prepared here; pcm { chans, rate } for an imported impulse, null for a
  // built-in or for the built-in that stands in for a missing import.
  convPrepare(req, pcm) {
    const ex = this._ex;
    if (!ex || typeof ex.conv_job_new !== 'function') return null;
    if (!this._convJob || this._convJob.ex !== ex) this._convJob = { ex, job: ex.conv_job_new() };
    const { job } = this._convJob;
    let ir = req.ir;
    if (pcm && pcm.chans && pcm.chans.length) {
      const frames = pcm.chans[0].length;
      const two = pcm.chans.length > 1 && pcm.chans[1].length === frames;
      const ptr = ex.conv_job_source(job, frames, two ? 2 : 1, Number(pcm.rate));
      if (!ptr) return null;
      const dst = _aeMem(ex, Float32Array, ptr, frames * (two ? 2 : 1));
      dst.set(pcm.chans[0]);
      if (two) dst.set(pcm.chans[1], frames);
    } else if (ir >= 16) {
      ir = req.fallback;
    }
    const n = ex.conv_job_prepare(job, ir, req.sampleRate, req.size, req.minPhase ? 1 : 0, req.attack, req.decay, req.damp);
    if (!n) return null;
    const blob = _aeMem(ex, Float32Array, ex.conv_job_blob_ptr(job), n).slice();
    const report = JSON.parse(_aeText(_aeMem(ex, Uint8Array, ex.conv_job_text_ptr(job), ex.conv_job_text_len(job))));
    ex.conv_job_clear(job);
    return { blob, report };
  }

  // Sends a prepared kernel to the worklet; `missing` is the imported impulse id it stands in for (0 none).
  async convInstall(token, blob, report, missing = 0) {
    if (!this._port) return false;
    const chunk = 262144;
    const staged = await this._call([_aeCall('engine_conv_stage', [token >>> 0, blob.length])], { ask: true, quiet: true });
    if (!staged[0]) return false;
    for (let at = 0; at < blob.length; at += chunk) {
      const data = blob.slice(at, Math.min(blob.length, at + chunk));
      this._call([_aeCall('engine_conv_stage_write', [at, data.length], { put: [{ to: 'pcm', data }] })], { quiet: true, transfer: [data.buffer] });
    }
    const r = await this._call(
      [
        _aeCall('engine_conv_stage_install', [report.seconds || 0, report.channels || 1, report.cut || 0, report.gainDb || 0, missing >>> 0]),
        _aeCall('engine_pcm_in_free'),
      ],
      { ask: true, quiet: true },
    );
    return !!r[0];
  }

  // The patch's reference to the imported impulse in use ('id TAB hash TAB seconds TAB channels TAB name').
  convRef() {
    if (!this._port) return Promise.resolve('');
    return this._call([_aeCall('engine_conv_ref', [], { out: 'text' })], { ask: true, quiet: true }).then((r) => _aeText(r[0].data));
  }

  convSetRef(text) {
    const data = _aeBytes(text);
    this._call([_aeCall('engine_conv_set_ref', [data.length], { put: [{ to: 'text', data }] })]);
  }

  // { state, seconds, channels, cut, maxSeconds, notice } of the impulse playing.
  convStatus() {
    if (!this._port) return Promise.resolve(null);
    return this._call([_aeCall('engine_conv_status', [], { out: 'text' })], { ask: true, quiet: true }).then((r) =>
      JSON.parse(_aeText(r[0].data)),
    );
  }

  // The Rust engine picks the velocity when none is given; the note plays at the sample of page time `at`.
  noteOn(midiNote, velocity = 0, at = performance.now()) {
    const note = midiNote & 127;
    this._input([_aeCall('engine_key', [note, 1, Number(velocity) || 0])], at);
    this._emit('note', { note, on: true, velocity });
  }

  noteOff(midiNote, releaseVelocity, at = performance.now()) {
    const note = midiNote & 127;
    this._input([_aeCall('engine_key', [note, 0, Number.isFinite(releaseVelocity) ? releaseVelocity : -1])], at);
    this._emit('note', { note, on: false, velocity: 0 });
  }

  allNotesOff() {
    this._call([_aeCall('engine_all_notes_off')], { quiet: true });
    this._emit('note', { note: -1, on: false, velocity: 0 });
  }

  // A Rust call that replaces many params at once, with an undo step; the locked params keep their values.
  _replace(call, args) {
    return this._bulk([
      _aeCall('hist_push', ['E']),
      _aeCall('hist_locks_hold', ['E']),
      _aeCall(call, args),
      _aeCall('hist_locks_reapply', ['E']),
    ]);
  }

  loadPreset(index) {
    const idx = index >>> 0;
    this._userPresetName = null;
    this._presetIndex = idx;
    this._presetKind = PB_KIND.FACTORY;
    return this._bulk([_aeCall('hist_preset_load', ['E', idx])]).then(() => {
      this._emit('preset', idx);
      this._emit('status', this.getStatus());
    });
  }

  eqAction(actionId) {
    return this._replace('engine_eq_action', [Number(actionId) | 0]);
  }

  // Factory FX rack (kind 0) and filter (kind 1) presets, listed and applied by the Rust engine.
  listFactoryPresets(kind) {
    return this._lists[kind === 1 ? 'filter' : 'fx'].map(([name, category], index) => ({ index, name, category }));
  }

  applyFactoryPreset(kind, index, arg = 0) {
    if (kind === 1) return this._replace('engine_filter_preset_apply', [index >>> 0, arg >>> 0]);
    return this._replace('engine_fx_preset_apply', [index >>> 0, arg >>> 0]);
  }

  factoryList(kind) {
    return this._lists[kind === 'arp' ? 'arp' : 'clip'].map((f, i) => (kind === 'arp'
      ? { index: i, name: f[0], category: f[1], info: f[2] || '' }
      : { index: i, name: f[0], category: f[1], key: f[2] || '', len16: Number(f[3]) || 16, bpm: f[4] || '', notes: Number(f[5]) || 0, bank: f[6] || '', tags: f[7] || '' }));
  }

  // Resolves true when the factory arp / clip loaded.
  loadFactory(kind, index, transpose = 0) {
    const load = kind === 'arp'
      ? _aeCall('engine_factory_arp_load', [Number(index) >>> 0])
      : _aeCall('engine_factory_clip_load', [Number(index) >>> 0, Number(transpose) | 0]);
    return this._bulk([_aeCall('hist_push', ['E']), load]).then((r) => r[1] > 0);
  }

  getTelemetry() {
    return this._telemetry;
  }

  // Telemetry messages so far: a frame whose count did not move has nothing new to draw
  telemetryTicks() {
    return this._ticks;
  }

  getBandCurve(bandIdx) {
    return this._bandCurves[Number(bandIdx) | 0] || this._emptyCurve || _AE_EMPTY_F32;
  }

  /** Right / side summary EQ curves: the static dB bins, then as many live dB bins. */
  getRsCurve() {
    return this._rsCurve;
  }

  getScCurve(module) {
    return this._buf('engine_sc_curve_ptr', [Number(module) >>> 0], { out: 'ptr', len: _AE_SIZE.CURVE_BINS }, this._emptyCurve || _AE_EMPTY_F32);
  }

  // ENV 1-4 panel (crates/wasm/src/env.rs): knob law, readouts, graph and curve handles come from the Rust engine.
  // A knob moves through knobInput(knobTargetEnv(env, field), ...).
  envKnobParam(env, field) {
    return this._num('env_knob_param', [env >>> 0, field >>> 0], 0);
  }

  envKnobGet(env, field) {
    return this._num('env_knob_get', [env >>> 0, field >>> 0], 0);
  }

  envKnobReadout(env, field, pos, levelDb) {
    const args = [env >>> 0, field >>> 0, Number(pos), levelDb ? 1 : 0];
    return this._read(`envReadout:${args}`, [_aeCall('env_knob_readout', args, { out: 'text' })], (r) => _aeText(r[0].data), '');
  }

  // viewMs 0: the locked auto-fit view; otherwise the unlocked view's width in ms.
  envGraph(env, beatGrid, viewMs = 0) {
    return this._buf('env_graph', [env >>> 0, beatGrid ? 1 : 0, Number(viewMs) || 0], { out: 'ext' }, null);
  }

  envKnobModPos(env, field, offset) {
    return this._num('env_knob_mod_pos', [env >>> 0, field >>> 0, Number(offset) || 0], 0);
  }

  // Resolves with the view width after a zoom drag of dy pixels.
  envZoom(env, viewMs, dy) {
    return this._call([_aeCall('env_zoom', [env >>> 0, Number(viewMs) || 0, Number(dy) || 0])], { ask: true, quiet: true }).then((r) => r[0]);
  }

  // Sets curve param `id` of the stage whose handle was dragged to `level`.
  envCurveSet(id, env, stage, level) {
    this._setParamFrom(id, 'env_curve_from_handle', [env >>> 0, stage >>> 0, Number(level)]);
  }

  // BPM|MS switch: Rust returns the params the switch changes; each goes out as a normal param.
  async envSetBpm(env, on) {
    const r = await this._call([_aeCall('env_bpm_switch', [env >>> 0, on ? 1 : 0], { out: 'ext', mul: _aeStride('PARAM_VALUE') })], { ask: true, quiet: true });
    _aeRecords('PARAM_VALUE', r[0].data, 0, r[0].r).forEach((p) => this.setParam(p.id, p.value, false));
  }

  // The cycle oscillator `osc` plays through its warps, computed by the Rust engine, for the 2D view.
  getOscCycle(osc) {
    return this._buf('engine_osc_cycle_ptr', [osc >>> 0], { out: 'ptr', len: _AE_SIZE.WT_PREVIEW }, this._emptyPreview || _AE_EMPTY_F32);
  }

  // Point of that cycle where a note starts.
  oscPhaseMark(osc) {
    return this._num('engine_osc_phase_mark', [osc >>> 0], 0);
  }

  oscWarpVarShown(osc) {
    return this._num('engine_osc_warp_var_shown', [osc >>> 0], 0) === 1;
  }

  // Curve editor target of oscillator `osc`'s remap curve while its warp `slot` (0, 1) is on Remap 1, 2 or 4;
  // -1 otherwise.
  oscRemapTarget(osc, slot) {
    return this._num('engine_osc_remap_target', [osc >>> 0, slot >>> 0], -1);
  }

  // SWAP WARPS: Rust returns the params the swap changes; they go out as one undo step.
  async oscWarpSwap(osc) {
    const r = await this._call([_aeCall('engine_osc_warp_swap', [osc >>> 0], { out: 'ext', mul: _aeStride('PARAM_VALUE') })], { ask: true, quiet: true });
    this.pushUndo();
    _aeRecords('PARAM_VALUE', r[0].data, 0, r[0].r).forEach((p) => this.setParam(p.id, p.value, false));
  }

  getWavetablePreview(bank, frame) {
    return this._buf('engine_wt_preview_ptr', [bank >>> 0, frame >>> 0], { out: 'ptr', len: _AE_SIZE.WT_PREVIEW }, this._emptyPreview || _AE_EMPTY_F32);
  }

  // Magnitude response (dB) of filter 0/1 from the Rust engine: log-spaced bins 20 Hz..20 kHz for the left channel,
  // then as many for the right; null until it has answered.
  getFilterCurve(filterIdx) {
    return this._buf('engine_filter_curve_ptr', [filterIdx ? 1 : 0], { out: 'ptr', len: _AE_SIZE.FILTER_CURVE }, null);
  }

  // Clip MIDI tool computed by the Rust engine. notes: [{ s, l, p, v, sel }]; returns the new list or null.
  runMidiTool(tool, notes, opt) {
    const ex = this._ex;
    if (!ex || typeof ex.miditool_run !== 'function') return null;
    const ptr = ex.miditool_buf_ptr() >>> 2;
    const notesAt = ptr + _AE_SIZE.MIDITOOL_PARAMS;
    let heap = new Float32Array(ex.memory.buffer);
    const n = Math.min(_AE_SIZE.MIDITOOL_NOTES, notes.length);
    const params = opt.params || [];
    for (let i = 0; i < _AE_SIZE.MIDITOOL_PARAMS; i++) heap[ptr + i] = Number.isFinite(params[i]) ? params[i] : 0;
    heap.set(notes.slice(0, n).flatMap((q) => _aeFloats('CLIP_NOTE', q)), notesAt);
    const count = ex.miditool_run(tool, n, opt.clipLen, opt.root, opt.scale, opt.seed >>> 0, opt.maxNotes);
    heap = new Float32Array(ex.memory.buffer);
    return _aeRecords('CLIP_NOTE', heap, notesAt, count).map((q) => ({ ...q, sel: q.sel >= 0.5 }));
  }

  // --- User audio: the Rust engine shapes source PCM; the result goes back into its sample / wavetable slots ---
  // Runs a loader extern on PCM handed over in the ext buffer.
  _loadPcm(call, args, pcm) {
    this._call([_aeCall(call, args, { put: [{ to: 'ext', data: pcm }] })]);
  }

  // Runs `call(len, ...args)`, then `more`, on source PCM (any length, its own rate); resolves with the results.
  _withPcmIn(pcm, call, args, more = [], opts = { ask: true, quiet: true }) {
    const n = Math.min(pcm.length, this._ex.engine_pcm_in_max());
    const data = n === pcm.length ? pcm : pcm.subarray(0, n);
    const first = _aeCall(call, [n, ...args], { put: [{ to: 'pcm', data }], out: 'ext' });
    return this._call([first, ...more, _aeCall('engine_pcm_in_free')], opts);
  }

  // Content-pack wavetable (`frames` frames of `frameLength`) to the Rust engine's 16 x 1024 table.
  async wavetableFromFrames(pcm, frames, frameLength) {
    const r = await this._withPcmIn(pcm, 'engine_wavetable_from_frames', [frames | 0, frameLength | 0]);
    return r[0].data;
  }

  async wavetableFallback() {
    const r = await this._call([_aeCall('engine_wavetable_fallback', [], { out: 'ext' })], { ask: true, quiet: true });
    return r[0].data;
  }

  // Band-limited preview of a 16 x 1024 table, rendered by the Rust engine.
  supportsUserAudio() {
    return !!this._port;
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
      const { ex, job } = this._fmt();
      const channels = Math.min(decoded.numberOfChannels, 8);
      for (let ch = 0; ch < channels; ch++) {
        const ptr = ex.formats_job_buf_reserve(job, ch, decoded.length);
        if (!ptr) throw new Error('Audio file is too long');
        decoded.copyFromChannel(_aeMem(ex, Float32Array, ptr, decoded.length), ch);
      }
      ex.formats_downmix(job, channels);
      return { mono: this._fmtBuf(0), sampleRate: decoded.sampleRate };
    } finally {
      if (tempCtx && tempCtx.close) tempCtx.close().catch(() => {});
    }
  }

  // Load an audio file as user sample `slot` (0..3). `rootHz` is the pitch the recording plays at.
  async loadUserSampleFile(slot, arrayBuffer, rootHz = 65.41) {
    const { mono, sampleRate } = await this._decodeMono(arrayBuffer);
    const r = await this._withPcmIn(mono, 'engine_shape_user_sample', [sampleRate, rootHz], [_aeCall('engine_shape_cycles')]);
    const pcm = r[0].data;
    this._userSamples[slot | 0] = pcm;
    this._loadPcm('engine_load_user_sample', [slot | 0, pcm.length, r[1]], pcm);
    return { seconds: mono.length / sampleRate, samples: pcm.length };
  }

  userPcmMax() {
    return this._ex.engine_user_pcm_max();
  }

  // Mono PCM at its own sample rate into user sample `slot`; the pitch reference is MIDI 36.
  setUserSamplePcm(slot, pcm, sampleRate) {
    const n = Math.min(pcm.length, this.userPcmMax());
    const data = n === pcm.length ? pcm : pcm.subarray(0, n);
    this._userSamples[slot | 0] = data;
    this._loadPcm('engine_load_user_sample_at', [slot | 0, n, sampleRate], data);
  }

  // User sample `slot` silent, as the Rust engine plays a missing content sample.
  silenceUserSample(slot) {
    delete this._userSamples[slot | 0];
    this._call([_aeCall('engine_silence_user_sample', [slot | 0])]);
  }

  // 16 x 1024 samples into the content wavetable slot of oscillator `osc` (bank 9 + osc)
  setContentWavetable(osc, pcm) {
    if (!pcm || pcm.length !== _AE_SIZE.WT_TABLE || !this._port) return false;
    this._loadPcm('engine_load_content_wavetable', [osc >>> 0], pcm);
    return true;
  }

  // Frames x cycle samples (a table kept at its own frame count) into the content wavetable slot of
  // oscillator `osc`; morph: the table's morph code (crates/dsp wavetable::morph). The Rust engine
  // (crates/dsp wavetable::transfer) builds it here, fills it by the morph and plans its messages; this
  // only carries each message to the worklet and its answer back. Resolves with { ok, frames, morph }
  // or { ok: false, reason }. Loads run one after another.
  setSizedWavetable(osc, pcm, frames, cycle, morph = 0) {
    const run = () => this._sizedTable(osc, pcm, frames, cycle, morph).catch((err) => ({ ok: false, reason: String((err && err.message) || err) }));
    this._wtQueue = (this._wtQueue || Promise.resolve()).then(run);
    return this._wtQueue;
  }

  _sizedTable(osc, pcm, frames, cycle, morph) {
    return this._sizedSend((ex, b) => {
      const at = ex.wt_build_input(b, pcm.length);
      if (!at) return -1;
      _aeMem(ex, Float32Array, at, pcm.length).set(pcm);
      return ex.wt_build_run(b, osc >>> 0, frames >>> 0, cycle >>> 0, morph >>> 0);
    });
  }

  // build(ex, b): the frames the Rust build made (0 none, -1 too large); then its messages go to the worklet.
  async _sizedSend(build) {
    const ex = this._ex;
    if (!ex || typeof ex.wt_build_new !== 'function' || !this._port) return { ok: false, reason: 'Audio is not ready' };
    if (!this._wtBuild || this._wtBuild.ex !== ex) this._wtBuild = { ex, b: ex.wt_build_new() };
    const b = this._wtBuild.b;
    const built = build(ex, b);
    if (built < 0) return { ok: false, reason: 'The table is too large' };
    if (!built) return { ok: false, reason: 'The table holds no whole cycle' };
    const took = ex.wt_build_morph(b);
    for (let len = ex.wt_build_next(b); len; len = ex.wt_build_next(b)) {
      const bytes = _aeMem(ex, Uint8Array, ex.wt_build_msg_ptr(b), len).slice();
      const r = await this._call([_aeCall('engine_wt_transfer_apply', [], { put: [{ to: 'wt', data: bytes }] })], { ask: true });
      ex.wt_build_ack(b, r[0]);
    }
    const code = ex.wt_build_result(b);
    const reason = _aeText(_aeMem(ex, Uint8Array, ex.wt_build_reason_ptr(code), ex.wt_build_reason_len(code)).slice());
    return reason ? { ok: false, reason } : { ok: true, frames: built, morph: took };
  }

  // Wavetable view of bank `bank` at position `pos`: { frames, current, draw: frame indices, ascending }.
  getWavetableView(bank, pos) {
    const v = this._buf('engine_wt_view', [bank >>> 0, Number(pos) || 0], { out: 'ext', mul: 1 }, null);
    return v && v.length >= 3 ? { frames: v[0], current: v[1], draw: Array.from(v.subarray(2)) } : { frames: 16, current: 0, draw: [] };
  }

  // Morph code that filled wavetable bank `bank` (0 none) and the frames it was made from.
  getWavetableMorph(bank) {
    return this._num('engine_wt_morph', [bank >>> 0], 0) >>> 0;
  }

  getWavetableRealFrames(bank) {
    return this._num('engine_wt_real_frames', [bank >>> 0], 16) || 16;
  }

  getUserSample(slot) {
    return this._userSamples[slot | 0] || null;
  }

  // 16 frames x 1024 samples
  setUserWavetable(pcm) {
    if (pcm && pcm.length === _AE_SIZE.WT_TABLE) this._loadPcm('engine_load_user_wavetable', [], pcm);
  }

  // Slice an audio file into 16 single-cycle frames spread across its length.
  async loadUserWavetableFile(arrayBuffer) {
    const { mono } = await this._decodeMono(arrayBuffer);
    const r = await this._withPcmIn(mono, 'engine_wavetable_from_pcm', []);
    this.setUserWavetable(r[0].data);
  }

  // Additive wavetable from two harmonic magnitude sets (frame 1 morphs to frame 16).
  async setUserWavetableHarmonics(harmA, harmB) {
    const H = Math.min(harmA.length, harmB.length, _AE_SIZE.WT_HARMONICS);
    const put = [
      { to: 'ext', data: Float32Array.from(harmA).subarray(0, H) },
      { to: 'ext', data: Float32Array.from(harmB).subarray(0, H), at: H },
    ];
    const kept = { a: Array.from(harmA), b: Array.from(harmB) };
    if (this._deviceStore) this._deviceStore.harmonics.write(kept);
    else {
      try {
        localStorage.setItem(_AE_USER_WT_KEY, JSON.stringify(kept));
      } catch (_) {}
    }
    const r = await this._call([_aeCall('engine_wavetable_additive', [H], { put, out: 'ext' })], { ask: true, quiet: true });
    this.setUserWavetable(r[0].data);
  }

  // The wavetable editor's table (rustWte.saveText): one undo step, then the audio side keeps it for patches and
  // undo, and the device keeps it for the next session. Resolves with the doc generation the engine gave it.
  async setWtDoc(text) {
    const kept = { a: [], b: [], text };
    if (this._deviceStore) this._deviceStore.harmonics.write(kept);
    else {
      try {
        localStorage.setItem(_AE_USER_WT_KEY, JSON.stringify(kept));
      } catch (_) {}
    }
    const bytes = _aeBytes(text);
    const set = _aeCall('engine_wt_doc_set', [bytes.length], { put: [{ to: 'file', data: bytes }] });
    const r = await this._call([_aeCall('hist_mark', ['E']), set, _aeCall('hist_push_mark_changed', ['E'])], { ask: true, quiet: true });
    this._wtDocGen = r[1];
    return r[1];
  }

  // The engine's editor table when it changed other than through setWtDoc (undo, a patch), else null.
  async wtDocChanged() {
    const r = await this._call([_aeCall('engine_wt_doc_gen'), _aeCall('engine_wt_doc_get', [], { out: 'file' })], { ask: true, quiet: true });
    if (r[0] === this._wtDocGen || !r[1].r) return null;
    this._wtDocGen = r[0];
    return _aeText(r[1].data);
  }

  // Builds the editor's table (rustWte) at its own frame count into the user slot; a build already waiting
  // takes the latest edit. Resolves as setSizedWavetable does.
  setEditedWavetable() {
    if (this._wtEditWaiting) return this._wtEditWaiting;
    const run = () => {
      this._wtEditWaiting = null;
      return this._sizedSend((ex, b) => ex.wt_build_edit(b)).catch((err) => ({ ok: false, reason: String((err && err.message) || err) }));
    };
    this._wtEditWaiting = this._wtQueue = (this._wtQueue || Promise.resolve()).then(run);
    return this._wtEditWaiting;
  }

  // Every frame of wavetable bank `bank` as it plays, at the editor's cycle length:
  // { pcm, frames, cycle, morph, real } for rustWte.import.
  async getWavetableCycles(bank) {
    const cycle = _AE_SIZE.WTE_CYCLE;
    const parts = [];
    let frames = 0;
    for (;;) {
      const r = await this._call([_aeCall('engine_wt_cycles', [bank >>> 0, frames], { out: 'ext', mul: cycle })], { ask: true, quiet: true });
      if (!r[0].r) break;
      parts.push(r[0].data);
      frames += r[0].r;
    }
    const pcm = new Float32Array(frames * cycle);
    let at = 0;
    for (const p of parts) {
      pcm.set(p, at);
      at += p.length;
    }
    return { pcm, frames, cycle, morph: this.getWavetableMorph(bank), real: this.getWavetableRealFrames(bank) };
  }

  // Harmonic levels (loudest 1) of frame `frame` of wavetable bank `bank`, `n` of them; null without the Rust call.
  async getWavetableHarmonics(bank, frame, n) {
    if (!this._ex || typeof this._ex.engine_wt_harmonics !== 'function') return null;
    const r = await this._call([_aeCall('engine_wt_harmonics', [bank >>> 0, frame >>> 0, n >>> 0], { out: 'ext' })], { ask: true, quiet: true });
    return r[0].data;
  }

  // The editor's table kept on the device: { text } or, from earlier versions, { doc } or levels { a, b }.
  getUserWavetableHarmonics() {
    let d = null;
    try {
      d = this._deviceStore ? this._deviceStore.harmonics.value : JSON.parse(localStorage.getItem(_AE_USER_WT_KEY) || 'null');
    } catch (_) {}
    return d && Array.isArray(d.a) && Array.isArray(d.b) ? d : null;
  }

  // MIDI (crates/dsp/src/midi_map.rs): the Rust engine decodes messages and owns the CC map, MIDI learn and the
  // tapers; the map is kept in localStorage as text only the Rust engine reads.
  _midiRestore() {
    let text = null;
    try {
      text = localStorage.getItem(_AE_MIDI_MAP_KEY);
    } catch (_) {}
    if (!text) return;
    const bytes = _aeBytes(text).subarray(0, this._ex.engine_text_max());
    this._call([_aeCall('midi_map_import', [bytes.length], { put: [{ to: 'text', data: bytes }] })]);
  }

  async _midiStore() {
    const r = await this._call([_aeCall('midi_map_export', [], { out: 'text' })], { ask: true, quiet: true });
    try {
      localStorage.setItem(_AE_MIDI_MAP_KEY, _aeText(r[0].data));
    } catch (_) {}
  }

  startMidiLearn(paramId) {
    this._call([_aeCall('midi_learn_start', [Number(paramId) >>> 0])]);
  }

  async clearMidiLearn(paramId) {
    const r = await this._call([_aeCall('midi_learn_clear', [Number(paramId) >>> 0])], { ask: true });
    if (r[0]) await this._midiStore();
  }

  isMidiMapped(paramId) {
    return !!this._num('midi_param_mapped', [Number(paramId) >>> 0], 0);
  }

  // One raw MIDI message (Uint8Array): the Rust engine decodes and plays it, and returns [kind, a, b, c] rows for
  // the page (1 note on, 2 note off, 4 param, 5 all notes off, 6 a control was learned).
  async handleMidiMessage(data, at = performance.now()) {
    if (!data || !this._port) return;
    const ts = this._ctx.getOutputTimestamp ? this._ctx.getOutputTimestamp() : {};
    const ref = _aeCall('engine_time_ref', [Number(ts.contextTime), Number(ts.performanceTime)]);
    const call = _aeCall('midi_message', [data[0] >>> 0, data[1] >>> 0, data[2] >>> 0, data.length >>> 0, Number(at)], { out: 'ext', mul: _aeStride('MIDI_ROW') });
    const r = (await this._call([ref, call], { ask: true, quiet: true, flush: this._ctx.state !== 'running' })).slice(1);
    const rows = r[0].data;
    _aeRecords('MIDI_ROW', rows, 0, r[0].r).forEach((row) => {
      if (row.kind === _AE_MIDI_EVENT.NOTE_ON) {
        this.ensureRunning().catch(() => {});
        this._emit('note', { note: row.a, on: true, velocity: row.b });
      } else if (row.kind === _AE_MIDI_EVENT.NOTE_OFF) {
        this._emit('note', { note: row.a, on: false, velocity: 0 });
      } else if (row.kind === _AE_MIDI_EVENT.ALL_NOTES_OFF) {
        this._emit('note', { note: -1, on: false, velocity: 0 });
      } else if (row.kind === _AE_MIDI_EVENT.LEARNED) {
        this._rev++;
        this._viewSoon();
        this._midiStore();
      }
    });
  }

  async analyzeAudioFile(arrayBuffer) {
    if (!this._ready) {
      throw new Error('Audio host not initialized');
    }
    const { mono, sampleRate } = await this._decodeMono(arrayBuffer);
    // The Rust engine resamples the file to its own rate, then analyses it.
    const more = [_aeCall('engine_analyze_ext_pcm', ['$'])];
    const r = await this._withPcmIn(mono, 'engine_analysis_pcm', [sampleRate, this._sampleRate], more, { ask: true, bulk: true });
    return { samples: r[0].r, sampleRate };
  }

  // --- Synth history: undo / redo, the A-H slots and A/B compare are kept and applied by the Rust engine
  // (crates/dsp/src/history.rs); their state reaches the page with the param snapshot ---
  saveSlot(slotIdx) {
    return this._bulk([_aeCall('hist_slot_store', ['E', Number(slotIdx) | 0])]);
  }

  loadSlot(slotIdx) {
    return this._bulk([_aeCall('hist_slot_recall', ['E', Number(slotIdx) | 0])]);
  }

  getActiveSlot() {
    return this._snap.length ? this._snap[_AE_SNAP.SLOT] : 0;
  }

  toggleAB() {
    return this._bulk([_aeCall('hist_ab_toggle', ['E'])]);
  }

  pushUndo() {
    this._call([_aeCall('hist_push', ['E'])], { quiet: true });
  }

  // One undo step around a control press: marked at the press, kept at release only if the sound changed.
  editBegin() {
    this._call([_aeCall('hist_mark', ['E'])], { quiet: true });
  }

  editEnd() {
    this._call([_aeCall('hist_push_mark_changed', ['E'])], { ask: true }).catch(() => {});
  }

  // Param `id` back to its default as one undo step (Rust: hist_reset_param).
  resetParam(id) {
    return this._edit('hist_reset_param', ['E', Number(id) >>> 0], false);
  }

  // The knob menu's "Reset Control": a locked param is reset too (Rust: hist_reset_control).
  resetControl(id) {
    return this._edit('hist_reset_control', ['E', Number(id) >>> 0], false);
  }

  // True when the sound differs from the loaded preset (Rust: hist_dirty).
  presetEdited() {
    return this._snap.length ? this._snap[_AE_SNAP.DIRTY] > 0 : false;
  }

  // History action of a key press: 0 none, 1 undo, 2 redo (Rust: ui_history_key).
  historyKey(key, mods) {
    const ex = this._ex;
    if (!ex) return 0;
    const bytes = _aeBytes(key).subarray(0, ex.ui_text_max());
    _aeMem(ex, Uint8Array, ex.ui_text_ptr(), bytes.length).set(bytes);
    return ex.ui_history_key(bytes.length, mods);
  }

  // The preset name as the header shows it, marked once the sound was edited (Rust: ui_preset_label).
  presetLabel(name) {
    const ex = this._ex;
    if (!ex) return String(name || '');
    const bytes = _aeBytes(name).subarray(0, ex.ui_text_max());
    _aeMem(ex, Uint8Array, ex.ui_text_ptr(), bytes.length).set(bytes);
    const n = ex.ui_preset_label(bytes.length, this.presetEdited() ? 1 : 0);
    return _aeText(_aeMem(ex, Uint8Array, ex.ui_text_ptr(), n).slice());
  }

  // What the header START / PLAY button does when audio was `running` before the press: 0 audio on only,
  // 1 play, 2 stop (Rust: ui_start_action).
  startAction(running) {
    const playing = this.getParam(_AE_PARAM_ID.PATTERN_PLAY) >= 0.5;
    return this._ex ? this._ex.ui_start_action(running ? 1 : 0, playing ? 1 : 0) : 0;
  }

  // A mouse-wheel or arrow-key step on param `id`: the Rust history makes it an undo step, joining further steps
  // on the same param.
  touchUndo(id) {
    this._call([_aeCall('hist_touch', ['E', Number(id) >>> 0])], { quiet: true });
  }

  // Resolve true when the history stepped; the page has the restored state by then.
  undo() {
    return this._bulk([_aeCall('hist_undo', ['E'])]).then((r) => r[0] > 0);
  }

  redo() {
    return this._bulk([_aeCall('hist_redo', ['E'])]).then((r) => r[0] > 0);
  }

  // Steps the synth history can go back / forward.
  undoDepth() {
    return this._snap.length ? this._snap[_AE_SNAP.UNDO] : 0;
  }

  redoDepth() {
    return this._snap.length ? this._snap[_AE_SNAP.REDO] : 0;
  }

  async getPatchText() {
    const r = await this._call([_aeCall('engine_export_patch', [], { out: 'text' })], { ask: true, quiet: true });
    return _aeText(r[0].data);
  }

  // Patch files (crates/formats/src/patch_file.rs): the Rust engine reads and writes them; text goes in and out
  // through its file buffer. Only the current patch text version loads.
  // kind: 0 not a patch file, 1 patch text, 2 patch text in the JSON wrapper.
  async _inspectPatchFile(text) {
    const none = { kind: 0, presetIndex: -1, locks: null };
    if (typeof text !== 'string') return none;
    const call = _aeCall('patch_file_inspect', [], { put: [{ to: 'file', data: _aeBytes(text) }], out: 'ext', len: _AE_SIZE.PATCH_HEAD });
    const r = await this._call([call], { ask: true, quiet: true }).catch(() => null);
    if (!r) return none;
    const kind = r[0].r;
    if (kind < 2) return { ...none, kind };
    const [head] = _aeRecords('PATCH_HEAD', r[0].data, 0, 1);
    const ids = r[0].data.subarray(_aeStride('PATCH_HEAD'), _aeStride('PATCH_HEAD') + head.locks);
    return { kind, presetIndex: head.presetIndex, locks: head.hasLocks ? Array.from(ids) : null };
  }

  // Loads a patch file the Rust engine recognised, keeping the locked params (`locks` replaces them first).
  async _loadPatchFile(text, locks) {
    const calls = [_aeCall('hist_push', ['E'])];
    if (locks) {
      calls.push(_aeCall('hist_locks_clear'));
      locks.forEach((id) => calls.push(_aeCall('hist_lock_add', [Number(id)])));
      this._locks = new Set(locks.map(Number));
    }
    calls.push(_aeCall('hist_locks_hold', ['E']));
    const at = calls.push(_aeCall('patch_file_load', [], { put: [{ to: 'file', data: _aeBytes(text) }] })) - 1;
    calls.push(_aeCall('hist_locks_reapply', ['E']), _aeCall('hist_set_clean', ['E']), _aeCall('engine_all_notes_off'));
    const r = await this._bulk(calls);
    if (r[at] !== 1) throw new Error('Not a Bass Synth patch');
    // Assets the patch names by hash are found in the device store (asset-import.js)
    this._emit('patch-assets');
  }

  async loadPatchText(text) {
    if ((await this._inspectPatchFile(text)).kind !== 1) {
      throw new Error('Not a Bass Synth patch');
    }
    await this._loadPatchFile(text);
  }

  // User presets: the list is read and edited by crates/formats (user_presets.rs); only its text is stored here,
  // on device storage once a store is attached (device-store.js), else in browser storage.
  // store: { presets: { text, write(text) -> Promise<bool> }, harmonics: { value, write(value) } }
  attachDeviceStore(store) {
    this._deviceStore = store;
    this._emit('preset', this._presetIndex);
  }

  userPresetText() {
    return this._userPresetText() || '[]';
  }

  // Keeps list text the preset browser edited; resolves false when it could not be kept.
  async storeUserPresetText(text) {
    this._fmt();
    this._fmtInput(_aeBytes(text));
    this._fmtJob.ex.formats_user_presets_open(this._fmtJob.job);
    const ok = await this._storeUserPresets();
    this._emit('preset', this._presetIndex);
    return ok;
  }

  // The browser renamed user preset `from` to `to`.
  renamedUserPreset(from, to) {
    if (this._userPresetName === from) this._userPresetName = to;
    this._emit('preset', this._presetIndex);
  }

  _userPresetText() {
    if (this._deviceStore) return this._deviceStore.presets.text;
    try {
      return globalThis.localStorage.getItem(_AE_USER_PRESET_KEY);
    } catch (_) {
      return null;
    }
  }

  // Opens the stored list in the formats job and returns its text.
  _openUserPresets() {
    const { ex, job } = this._fmt();
    this._fmtInput(_aeBytes(this._userPresetText()));
    ex.formats_user_presets_open(job);
    return this._fmtOut();
  }

  _fmtOut() {
    const { ex, job } = this._fmtJob;
    return _aeText(this._fmtBytes(ex.formats_job_out_ptr(job), ex.formats_job_out_len(job)));
  }

  // The open list as it now is -> storage; resolves false when it could not be kept.
  async _storeUserPresets() {
    const text = this._fmtOut();
    if (this._deviceStore) return this._deviceStore.presets.write(text);
    try {
      globalThis.localStorage.setItem(_AE_USER_PRESET_KEY, text);
      return true;
    } catch (_) {
      return false;
    }
  }

  // [{ name, patch, category? }] in name order.
  listUserPresets() {
    return this._ex ? JSON.parse(this._openUserPresets()) : [];
  }

  // meta: { author, description, tags: [], imported } from the importer; a save over a preset keeps what it leaves out.
  async saveUserPreset(name, category, meta) {
    const patch = await this.getPatchText();
    this._openUserPresets();
    const m = meta || {};
    const tags = (m.tags || []).map((t) => String(t).replace(/[\t\n]+/g, ' ')).join('\t');
    const lines = [name, category, m.author, m.description, tags, m.imported ? 'imported' : ''];
    this._fmtPath(lines.map((l) => String(l || '').replace(/\n+/g, ' ')).join('\n'));
    this._fmtInput(_aeBytes(patch));
    const { ex, job } = this._fmtJob;
    if (!ex.formats_user_presets_put(job, Date.now())) return false;
    const stored = this._fmtText();
    if (!(await this._storeUserPresets())) return false;
    this._call([_aeCall('hist_set_clean', ['E'])]);
    this._userPresetName = stored;
    this._presetKind = PB_KIND.USER;
    this._emit('preset', this._presetIndex);
    return true;
  }

  async loadUserPreset(name) {
    const hit = this.listUserPresets().find((p) => p.name === name);
    if (!hit) return false;
    await this.loadPatchText(hit.patch);
    this._userPresetName = hit.name;
    this._presetKind = PB_KIND.USER;
    this._emit('preset', this._presetIndex);
    this._emit('status', this.getStatus());
    return true;
  }

  // Resolves true once the list without the preset is kept.
  async deleteUserPreset(name) {
    this._openUserPresets();
    this._fmtPath(name);
    const { ex, job } = this._fmtJob;
    if (!ex.formats_user_presets_remove(job) || !(await this._storeUserPresets())) return false;
    if (this._userPresetName === name) {
      this._userPresetName = null;
      this._presetKind = PB_KIND.NONE;
    }
    this._emit('preset', this._presetIndex);
    return true;
  }

  // Ids of the stored tables only the deleted patch `gone` played: no listed preset and not the sound playing now.
  async orphanTables(gone) {
    const now = await this.getPatchText();
    this._openUserPresets();
    const { ex, job } = this._fmtJob;
    this._fmtInput(_aeBytes(`${gone}\0${now}`));
    ex.formats_user_presets_orphans(job);
    return JSON.parse(this._fmtText());
  }

  // The browser-storage list put into the device list (crates/formats device_store.rs); returns the merged text.
  mergeUserPresets(deviceText, localText) {
    const { ex, job } = this._fmt();
    this._fmtInput(_aeBytes(deviceText));
    ex.formats_user_presets_open(job);
    this._fmtInput(_aeBytes(localText));
    ex.formats_user_presets_merge(job);
    return this._fmtOut();
  }

  // Whether text read back from the device holds exactly the list `written`.
  sameUserPresets(written, readBack) {
    const { ex, job } = this._fmt();
    this._fmtInput(_aeBytes(written));
    ex.formats_user_presets_open(job);
    this._fmtInput(_aeBytes(readBack));
    return !!ex.formats_user_presets_same(job);
  }

  // List text with preset `name` replaced by `patch` (other fields kept).
  replaceUserPresetPatch(listText, name, patch) {
    const { ex, job } = this._fmt();
    this._fmtInput(_aeBytes(listText));
    ex.formats_user_presets_open(job);
    const hit = JSON.parse(this._fmtOut()).find((p) => p.name === name);
    if (!hit) return listText;
    this._fmtPath(`${name}\n${hit.category || ''}`);
    this._fmtInput(_aeBytes(patch));
    ex.formats_user_presets_put(job, 0);
    return this._fmtOut();
  }

  // Steps of the move out of browser storage for a store at `found` with the entries `local` (device_store.rs STEP_*).
  storeSteps(found, local) {
    const ex = this._fmt().ex;
    return { steps: ex.formats_store_steps(found >>> 0, local >>> 0), version: ex.formats_store_version() };
  }

  // Stored tables (crates/formats/src/device_store.rs). Content key of a table ('' for a shape no table has).
  tableKey(pcm, frames, cycle, sized) {
    const { ex, job } = this._fmt();
    const ptr = ex.formats_job_buf_reserve(job, 0, pcm.length);
    if (!ptr) return '';
    _aeMem(ex, Float32Array, ptr, pcm.length).set(pcm);
    return ex.formats_table_key(job, frames >>> 0, cycle >>> 0, sized ? 1 : 0) ? this._fmtText() : '';
  }

  // [{ osc, id }]: the stored tables patch text or a patch file plays.
  tableRefs(text) {
    const { ex, job } = this._fmt();
    this._fmtInput(_aeBytes(text));
    ex.formats_table_refs(job);
    return JSON.parse(this._fmtText());
  }

  // Patch text or a patch file playing the stored tables refs [{ osc, id }]; null for other text.
  relinkTables(text, refs) {
    const { ex, job } = this._fmt();
    this._fmtPath(refs.map((r) => `${r.osc | 0}=${r.id >>> 0}`).join('\n'));
    this._fmtInput(_aeBytes(text));
    return ex.formats_table_relink(job) ? this._fmtOut() : null;
  }

  // An imported preset's missing tables (info.missing), the wavetable library and the remembered answers
  // -> { load: [{ osc, id }], prompt } (crates/formats preset/missing.rs).
  missingTablesPlan(missing, library, answers) {
    const { ex, job } = this._fmt();
    this._fmtInput(_aeBytes(`${JSON.stringify(missing || [])}\0${JSON.stringify(library || [])}\0${answers || ''}`));
    ex.formats_missing_plan(job);
    return JSON.parse(this._fmtText());
  }

  // The remembered answers with missing table `key` answered by stored table `id`.
  missingTablesRemember(answers, key, id) {
    const { ex, job } = this._fmt();
    this._fmtPath(key);
    this._fmtInput(_aeBytes(answers));
    ex.formats_missing_remember(job, id >>> 0);
    return this._fmtText();
  }

  // The search screen for table `name` over relative file `paths`, narrowed by `filter`.
  missingTablesSearch(name, paths, filter) {
    const { ex, job } = this._fmt();
    this._fmtPath(`${name}\0${filter || ''}`);
    this._fmtInput(_aeBytes(paths.join('\n')));
    ex.formats_missing_search(job);
    return JSON.parse(this._fmtText());
  }

  // A patch file carrying tables [{ osc, frames, cycle, sized, morph, name, pcm }]; null when it is not one.
  bundleTables(text, tables) {
    const { ex, job } = this._fmt();
    const meta = [];
    tables.slice(0, 3).forEach((t, i) => {
      const ptr = ex.formats_job_buf_reserve(job, i, t.pcm.length);
      if (!ptr) return;
      _aeMem(ex, Float32Array, ptr, t.pcm.length).set(t.pcm);
      const name = String(t.name || '').replace(/[\r\n]+/g, ' ');
      meta[i] = [t.osc | 0, t.frames | 0, t.cycle | 0, t.sized ? 1 : 0, t.morph >>> 0, name].join(',');
    });
    this._fmtPath(meta.map((m) => m || '').join('\n'));
    this._fmtInput(_aeBytes(text));
    return ex.formats_bundle_write(job) ? this._fmtOut() : null;
  }

  // A patch file -> { text: the file without its tables, tables: [{ osc, frames, cycle, sized, morph, name, pcm }], skipped }.
  splitBundle(text) {
    const { ex, job } = this._fmt();
    this._fmtInput(_aeBytes(text));
    const n = ex.formats_bundle_split(job);
    const meta = JSON.parse(this._fmtText());
    const tables = meta.tables.slice(0, n).map((t, i) => ({ ...t, pcm: this._fmtBuf(i) }));
    return { text: this._fmtOut(), tables, skipped: meta.skipped | 0 };
  }

  // Stored wavetable text of an older import -> [{ osc, pcm }] (16 x 1024 tables).
  unpackWavetableText(text) {
    const { ex, job } = this._fmt();
    this._fmtInput(new TextEncoder().encode(String(text || '')));
    const n = ex.formats_tables_unpack(job);
    const oscs = this._fmtBytes(ex.formats_job_text_ptr(job), ex.formats_job_text_len(job));
    const out = [];
    for (let i = 0; i < n; i++) out.push({ osc: oscs[i], pcm: this._fmtBuf(i) });
    return out;
  }

  getUserPresetName() {
    return this._userPresetName;
  }

  async exportJson() {
    const name = _aeBytes(this._userPresetName || 'Patch');
    const locks = Float32Array.from(this._locks);
    const put = [{ to: 'file', data: name }, { to: 'ext', data: locks }];
    const call = _aeCall('patch_file_write', [name.length, this._presetIndex >>> 0, locks.length], { put, out: 'file' });
    const r = await this._call([call], { ask: true, quiet: true });
    const text = _aeText(r[0].data);
    try {
      const head = JSON.parse(text);
      if (typeof head.selfContained === 'boolean') this._emit('patch-exported', { selfContained: head.selfContained, needs: head.needs || [] });
    } catch (_) { /* the file is written either way */ }
    return text;
  }

  async importJson(str) {
    const text = typeof str === 'string' ? str : JSON.stringify(str);
    const info = await this._inspectPatchFile(text);
    if (!info.kind) {
      throw new Error('Invalid Bass Synth patch JSON');
    }
    if (info.kind === 1) {
      await this._loadPatchFile(text);
      this._userPresetName = null;
      this._presetKind = PB_KIND.NONE;
      this._emit('preset', this._presetIndex);
      return;
    }
    await this._loadPatchFile(text, info.locks);
    this._presetKind = PB_KIND.NONE;
    if (info.presetIndex >= 0) {
      this._presetIndex = info.presetIndex;
      this._presetKind = PB_KIND.FACTORY;
    }
    this._userPresetName = null;
    this._emit('preset', this._presetIndex);
    this._emit('status', this.getStatus());
  }

  // Param locks: the Rust engine's history host keeps them; only this page changes them, so it mirrors the set.
  isLocked(id) {
    return this._locks.has(Number(id) | 0);
  }

  // Reloads the lock mirror from the Rust history.
  _syncLocks() {
    return this._call([_aeCall('hist_locks_list', ['E'], { out: 'ext', mul: 1 })], { ask: true, quiet: true }).then((r) => {
      this._locks = new Set(Array.from(r[0].data, Number));
      this._emit('refresh');
    });
  }

  // OSC module menu: whether every param of oscillator `o` is locked; Lock / Unlock Module and Init Module are
  // Rust edits (ParamHistory::osc_lock_toggle, BassSynthEngine::osc_init).
  oscModuleLocked(o) {
    return !!this._num('hist_osc_locked', [o >>> 0], 0);
  }

  oscModuleLockToggle(o) {
    return this._call([_aeCall('hist_osc_lock_toggle', [o >>> 0])], { ask: true }).then(() => this._syncLocks());
  }

  oscModuleInit(o) {
    return this._edit('mod_osc_init', [o >>> 0]).then((r) => {
      this._emit('curves');
      return r;
    });
  }

  // Rows of an oscillator settings panel (rustIds('OSC_PANEL')): [{ id, label, widget, list }] as the Rust engine
  // lays them out for the oscillator's current params.
  oscPanelRows(o, panel) {
    const call = _aeCall('engine_osc_panel_rows', [o >>> 0, panel >>> 0], { out: 'ext', mul: _aeStride('OSC_ROW') });
    return this._read(`oscPanel:${o}:${panel}`, [call], (r) => _aeRecords('OSC_ROW', r[0].data, 0, r[0].r), []);
  }

  toggleLock(id) {
    const numId = Number(id) | 0;
    const on = !this._locks.delete(numId);
    if (on) this._locks.add(numId);
    this._call([_aeCall('hist_lock_toggle', [numId])], { quiet: true });
    this._emit('refresh');
    return on;
  }

  // BEGIN seq
  // Clip / arp banks, MIDI files, scales, tap tempo and warp mapping, computed by this thread's SeqHost
  // (see crates/wasm/src/clips.rs). seqCall passes the host pointer first; `nums` / `bytes` are its buffers.
  _seqEx() {
    const ex = this._ex;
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
    _aeMem(ex, Uint8Array, p, bytes.length).set(bytes);
    return bytes.length;
  }

  seqBytesOut(n) {
    const ex = this._seqEx();
    return ex ? _aeMem(ex, Uint8Array, ex.seq_bytes_ptr(this._seqHost), n).slice() : new Uint8Array(0);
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
    _aeMem(ex, Float64Array, p, values.length).set(values);
    return values.length;
  }

  seqNumsOut(n) {
    const ex = this._seqEx();
    return ex ? _aeMem(ex, Float64Array, ex.seq_nums_ptr(this._seqHost), n).slice() : new Float64Array(0);
  }

  seqBlobSave() {
    return this.seqBytesOut(this.seqCall('seq_blob_save'));
  }

  seqBlobLoad(bytes) {
    return !!(bytes && bytes.length && this.seqBytesIn(bytes) && this.seqCall('seq_blob_load', bytes.length));
  }

  // Hands the Rust engine's arp / clip slot parameters to the banks; true when the active slots changed.
  seqPull() {
    if (!this._seqPullIds) this._seqPullIds = Array.from(this.seqNumsOut(this.seqCall('seq_pull_ids')));
    const vals = this._seqPullIds.map((id) => this.getParam(id));
    return !!(vals.length && this.seqNumsIn(vals) && this.seqCall('seq_pull', vals.length));
  }

  // Writes the active slot (seq_apply_slot, kind) or the notes of an edit in progress (seq_apply_notes, count,
  // notes in nums) to the Rust engine's parameters; returns how many changed. seqWriting is set meanwhile so the
  // 'param' events are not taken for edits of the slot.
  seqApply(fn, arg) {
    if (!this._seqEx()) return 0;
    let ids;
    let vals;
    if (fn === 'seq_apply_notes') {
      vals = this.seqNumsOut(this.seqCall('seq_notes_live', arg));
      if (!this._seqPullIds) this._seqPullIds = Array.from(this.seqNumsOut(this.seqCall('seq_pull_ids')));
      ids = this._seqPullIds.slice(-vals.length);
    } else {
      const pairs = this.seqNumsOut(2 * this.seqCall('seq_slot_pairs', arg));
      ids = pairs.filter((_, i) => i % 2 === 0);
      vals = pairs.filter((_, i) => i % 2 === 1);
    }
    let changed = 0;
    this.seqWriting = true;
    try {
      ids.forEach((id, i) => {
        if (this.getParam(id) === Math.fround(vals[i])) return;
        this.setParam(id, vals[i], false);
        changed++;
      });
    } finally {
      this.seqWriting = false;
    }
    this.seqRackSync();
    return changed;
  }

  // Hands the slots the Rust banks changed since the last call to the Rust engine's racks, so slots other
  // than the selected one can play (TRIGGER MODE Poly, slot play buttons, trigger octaves).
  seqRackSync() {
    if (!this._port || !this._seqEx()) return;
    const n = this.seqCall('seq_rack_sync');
    if (!n) return;
    const data = Float32Array.from(this.seqNumsOut(n));
    this._call([_aeCall('engine_rack_load', [n], { put: [{ to: 'ext', data }] })], { quiet: true });
  }

  // The record command seq_rec_op gave for the Rust engine's clip recorder.
  clipRec(cmd) {
    this._call([_aeCall('engine_clip_rec', Array.from(cmd))]);
  }

  // An arp slot's play button; the Rust engine decides whether it launches or stops.
  arpSlotPlay(slot) {
    this.seqRackSync();
    this._call([_aeCall('engine_arp_slot_play', [Number(slot) | 0])]);
  }

  // A clip slot's play button; the Rust engine decides whether it launches or stops.
  clipSlotPlay(slot) {
    this.seqRackSync();
    this._call([_aeCall('engine_clip_slot_play', [Number(slot) | 0])]);
  }

  // [{ name, mask }] of the Rust engine's scales; mask bit k = pitch class k above the key.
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

  // END seq

  // A note on the synth released by the Rust engine after `seconds`; `vel` 0 releases it now.
  audition(note, vel = 0.8, seconds = 0.15) {
    Promise.resolve(this.ensureRunning()).catch(() => {});
    this._call([_aeCall('engine_audition', [note & 127, Number(vel) || 0, Number(seconds) || 0])], { quiet: true });
  }

  // Plays mono PCM once through the Rust engine's preview voice.
  // Loads a content item's audition (a wavetable `table` or a recording `pcm` at `rate`) and plays it
  // when `play`; returns the { peak, seconds } the engine reports for it.
  async auditionSource({ table, pcm, rate }, play) {
    if (play) Promise.resolve(this.ensureRunning()).catch(() => {});
    const calls = [_aeCall('engine_preview_stop')];
    if (table) calls.push(_aeCall('engine_audition_wavetable', [], { put: [{ to: 'ext', data: table }] }));
    else {
      const data = Float32Array.from(pcm);
      const max = this.userPcmMax();
      calls.push(_aeCall('engine_audition_load', [data.length, rate]));
      for (let off = 0; off < data.length; off += max) {
        const part = data.subarray(off, Math.min(data.length, off + max));
        calls.push(_aeCall('engine_preview_write', [off, part.length], { put: [{ to: 'ext', data: part }] }));
      }
    }
    const at = calls.length;
    calls.push(_aeCall('engine_audition_peak'), _aeCall('engine_audition_seconds'));
    if (play) calls.push(_aeCall('engine_audition_start'));
    const r = await this._call(calls, { ask: true, quiet: true });
    return { peak: r[at], seconds: r[at + 1] };
  }

  stopPreview() {
    this._call([_aeCall('engine_preview_stop')], { quiet: true });
  }

  // Rules the Rust side keeps for the page (crates/wasm/src/rules.rs, eq_areas.rs).
  rule(fn, ...args) {
    return this._ex[fn](...args);
  }

  // The band a new EQ point takes (Rust eq_free_band) from the band switches the engine reported.
  eqFreeBand(selected) {
    const on = Array.from({ length: _AE_SIZE.EQ_BANDS }, (_, b) => this.getParam(eqBandParam(b, 0)));
    return this._ex.eq_free_band(selected >>> 0, ...on);
  }

  ruleText(fn, ...args) {
    const len = this._ex[fn](...args);
    return _aeText(_aeMem(this._ex, Uint8Array, this._ex.rules_text_ptr(), len).slice());
  }

  ruleIds(fn, ...args) {
    const n = this._ex[fn](...args);
    return Array.from(_aeMem(this._ex, Uint32Array, this._ex.rules_ids_ptr(), n));
  }

  // Whole-bus FX rack edit (engine_fx_bus_op): 0 bypass toggle of bus `a`, 1 clear bus `a`, 2 step module `a` (`b` 1 down).
  fxBusOp(op, a = 0, b = 0) {
    return this._edit('engine_fx_bus_op', [op >>> 0, a >>> 0, b >>> 0]);
  }

  // Floats into input slot `slot` of the FX view laws (crates/wasm/src/fx_view.rs).
  _fxViewIn(slot, data) {
    const n = data ? data.length : 0;
    const p = this._ex.fx_view_in(slot >>> 0, n);
    if (n) _aeMem(this._ex, Float32Array, p, n).set(data);
  }

  _fxViewOut(n) {
    return _aeMem(this._ex, Float32Array, this._ex.fx_view_out_ptr(), n).slice();
  }

  // FX rack display `disp` (FX_DISP) on a w x h px canvas: FX_DRAW records from the Rust fx_view laws.
  fxView(disp, w, h, tel) {
    const ex = this._ex;
    const vals = this.ruleIds('fx_view_params', disp).map((id) => this.getParam(id));
    this._fxViewIn(0, vals);
    for (let part = 0; part < 2; part++) {
      const n = ex.fx_view_curve(disp, part, w, 1);
      this._fxViewIn(1 + part, n ? this.fxCurve(ex.fx_view_curve(disp, part, w, 0), n) : null);
    }
    const k = ex.fx_view_meter(disp);
    return this._fxViewOut(ex.fx_view_draw(disp, w, h, tel && k >= 0 ? tel[k] : NaN));
  }

  // Sidechain preview of rack module `m` in `mode` on a w x h px canvas from telemetry `tel`: FX_DRAW records.
  fxScView(m, mode, w, h, tel) {
    const ex = this._ex;
    const curve = ex.fx_sc_uses_curve(mode >>> 0);
    this._fxViewIn(1, curve ? this.getScCurve(m) : tel.subarray(ex.fx_sc_tele(m, 3), ex.fx_sc_tele(m, 4)));
    return this._fxViewOut(ex.fx_sc_view(curve, w, h, tel[ex.fx_sc_tele(m, 2)], tel[ex.fx_sc_tele(m, 1)]));
  }

  // A pointer at x, y px from the top left of filter `f`'s w x h px display: the Rust engine sets cutoff and
  // resonance.
  filterPadInput(f, x, y, w, h, at = performance.now()) {
    this._input([_aeCall('engine_pages_filter_pad', [f >>> 0, Number(x) || 0, Number(y) || 0, Number(w) || 0, Number(h) || 0])], at);
  }

  // A gesture (KNOB_GESTURE) on page control `kind` (PAGE_CONTROL) of param `id`: pos px along it (up or right
  // growing; KEY: the direction), size its length in px. The Rust engine keeps the drag and runs the law.
  pageControlInput(kind, id, gesture, flags, pos, size, at = performance.now()) {
    this._input([_aeCall('engine_pages_control', [kind >>> 0, id >>> 0, gesture >>> 0, flags >>> 0, Number(pos) || 0, Number(size) || 0])], at);
  }

  // Entry `i` of Filter 1's output menu: series into Filter 2, or an output.
  filter1RouteInput(i, at = performance.now()) {
    this._input([_aeCall('engine_pages_filter1_route', [i >>> 0])], at);
  }

  // What the pages read of the Rust engine: 'fed' (filter), 'filter' (PAGE_PAD floats of filter, w, h, dpr, mini,
  // trace), 'graph' (PAGE_GRAPH floats of slot, w, h), 'curve' ({ d, linear, text } of slot, aux).
  pageView(kind, ...args) {
    const a = args.map(Number);
    if (kind === 'fed') return this._num('engine_pages_filter_fed', a, 0) === 1;
    if (kind === 'filter') {
      const ex = this._ex;
      if (!ex || !this._snap.length || !ex.ui_filter_view) return null;
      const f = a[0] >>> 0;
      const vals = Array.from({ length: 10 }, (_, k) => this.getParam(ex.pages_filter_param(f, k)));
      const fed = a[4] ? (this.pageView('fed', f) ? 1 : 0) : 1;
      const n = ex.ui_filter_view(f, ...vals, this._sampleRate, fed, a[1], a[2], a[3], a[4], a[5]);
      return _aeMem(ex, Float32Array, ex.ui_filter_view_ptr(), n).slice();
    }
    if (kind === 'graph') return this._buf('engine_pages_out_graph', a, { out: 'ext' }, _AE_EMPTY_F32);
    return this._read(`pagesCurve:${a}`, [_aeCall('engine_pages_curve_view', a, { out: 'text' })], (r) => JSON.parse(_aeText(r[0].data)), null);
  }

  // Flips whether channel `c` feeds filter `f`, as one undo step.
  toggleFilterSplit(c, f) {
    return this._edit('engine_pages_toggle_split', [c >>> 0, f >>> 0]);
  }

  // Patch API. The Rust engine projects what every control shows after each block (crates/dsp/src/view.rs) and
  // sends only what changed: fn(list) runs once per frame with that frame's patches, each
  // { id: <param id>, text?, track?, ptr?: [x1, y1, x2, y2], on?, pick?, ring?: [lo, hi, cur, active] | null }
  // or { id: '<key>', v? | rev? | text? } for a watch or a signal (convReq, conv, ms0..ms2, rec). Returns an unsubscribe.
  onPatches(fn) {
    return this.on('patch', fn);
  }

  _projectViewSoon() {
    if (this._patchRaf || !this._ex || !this._snap.length) return;
    this._patchRaf = requestAnimationFrame(() => {
      this._patchRaf = 0;
      this._projectView();
    });
  }

  _projectView() {
    const ex = this._ex;
    if (!ex || !ex.ui_view_project || !this._snap.length) return;
    const vals = this._snap.subarray(ex.ui_snap_head());
    const copy = (slot, src) => {
      const n = src ? src.length : 0;
      if (n) _aeMem(ex, Float32Array, ex.ui_view_in(slot, n), n).set(src);
      return n;
    };
    const conv = this._convBytes;
    const convLen = conv ? conv.length : 0;
    if (convLen) {
      _aeMem(ex, Uint8Array, ex.ui_view_conv_in(convLen), convLen).set(conv);
      this._convBytes = null;
    }
    const len = ex.ui_view_project(
      copy(0, vals),
      copy(1, this._modView),
      copy(2, this._telemetry),
      copy(3, this._signals),
      convLen,
    );
    if (!len) return;
    try {
      const list = JSON.parse(_aeText(_aeMem(ex, Uint8Array, ex.ui_view_ptr(), len)));
      if (list && list.length) this._emit('patch', list);
    } catch (err) {
      if (typeof console !== 'undefined' && console.error) console.error('[WebAudioHost patch parse]', err);
    }
  }

  // Watch `what` (VIEW_WATCH.TELEMETRY / VIEW_WATCH.OSC) locally on the main-thread ViewProjector (zero worklet traffic).
  watchView(key, what, index, on) {
    const ex = this._ex;
    if (!ex || !ex.ui_view_watch) return;
    const data = _aeBytes(key).subarray(0, ex.ui_text_max());
    _aeMem(ex, Uint8Array, ex.ui_text_ptr(), data.length).set(data);
    ex.ui_view_watch(data.length, what >>> 0, index >>> 0, on ? 1 : 0);
    this._projectViewSoon();
  }

  // The next main-thread projection emits every control again (zero worklet traffic).
  resendView() {
    if (!this._ex || !this._ex.ui_view_resend) return;
    this._ex.ui_view_resend();
    this._projectViewSoon();
  }

  // A step button of param `id` held from page time `at`: the Rust engine steps it by `delta` and repeats while held.
  holdParam(id, delta, at = performance.now()) {
    this._input([_aeCall('engine_param_hold', [id >>> 0, Number(delta) || 0])], at);
  }

  // The whole number or menu entry param `id` shows now (Rust view::pick_of).
  paramPick(id) {
    return this._ex.ui_param_pick(id >>> 0, this.getParam(id));
  }

  // The recorder clock text of `sec` seconds.
  clockText(sec) {
    return _aeView('shell_text_ptr', this._ex.ui_clock_text(Number(sec) || 0));
  }

  holdParamEnd(at = performance.now()) {
    this._input([_aeCall('engine_param_hold_end', [])], at);
  }
}
