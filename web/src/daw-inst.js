// Instrument model of MIDI tracks: field tables, defaults and the one place that names the engine calls.
import { applyWarpOpts } from './ui-warp.js';
export const INST_TYPES = ['none', 'synth', 'sampler', 'drumkit'];
export const INST_LABEL = { none: 'NONE', synth: 'SYNTH', sampler: 'SAMPLER', drumkit: 'DRUM KIT' };
export const INST_ICON = { none: '○', synth: '∿', sampler: '◭', drumkit: '▦', audio: '≋' };
// Record quantise: [label, engine code, ticks].
export const INST_REC_QUANT = [
  ['Q OFF', 0, 0],
  ['Q 1/4', 1, 960],
  ['Q 1/4T', 2, 640],
  ['Q 1/8', 3, 480],
  ['Q 1/8T', 4, 320],
  ['Q 1/16', 5, 240],
  ['Q 1/16T', 6, 160],
];
export const INST_COUNT_IN = [
  ['COUNT OFF', 0],
  ['COUNT 1', 1],
  ['COUNT 2', 2],
  ['COUNT 4', 4],
];
export const INST_REASON = { '-1': 'No free track.', '-2': 'All synth engines are in use.', '-3': 'The track is frozen.', '-4': 'The instrument could not be created.', 1: 'No such track.', 2: 'All synth engines are in use.', 3: 'The track is frozen.' };

const _if = (id, min, max, def) => ({ id, min, max, def });

// SAMPLER fields: key -> engine field id, range, default.
export const INST_SMP = {
  mode: _if(0, 0, 2, 0),
  start: _if(1, 0, 1, 0),
  end: _if(2, 0, 1, 1),
  loopOn: _if(3, 0, 1, 0),
  loopLen: _if(4, 0, 1, 1),
  xfade: _if(5, 0, 1, 0),
  snap: _if(6, 0, 1, 0),
  gain: _if(7, -70, 24, 0),
  volume: _if(8, -70, 6, 0),
  velVol: _if(9, 0, 1, 0.35),
  pan: _if(10, -1, 1, 0),
  spread: _if(11, 0, 1, 0),
  transpose: _if(12, -48, 48, 0),
  detune: _if(13, -50, 50, 0),
  voices: _if(15, 1, 32, 6),
  retrig: _if(16, 0, 1, 0),
  glideMode: _if(17, 0, 2, 0),
  glideTime: _if(18, 0, 5, 0.05),
  reverse: _if(19, 0, 1, 0),
  fltOn: _if(20, 0, 1, 0),
  fltType: _if(21, 0, 3, 0),
  fltSlope: _if(22, 0, 1, 0),
  fltFreq: _if(23, 20, 20000, 20000),
  fltRes: _if(24, 0, 1, 0),
  fltDrive: _if(25, 0, 24, 0),
  fltVel: _if(26, -48, 48, 0),
  fltKey: _if(27, 0, 1, 0),
  fltEnvAmt: _if(28, -72, 72, 0),
  fltA: _if(29, 0, 20, 0.001),
  fltD: _if(30, 0, 20, 0.6),
  fltS: _if(31, 0, 1, 0),
  fltR: _if(32, 0, 20, 0.05),
  ampA: _if(33, 0, 20, 0.001),
  ampD: _if(34, 0, 20, 0.6),
  ampS: _if(35, 0, 1, 1),
  ampR: _if(36, 0, 20, 0.05),
  pitEnvAmt: _if(37, -48, 48, 0),
  pitA: _if(38, 0, 20, 0.001),
  pitD: _if(39, 0, 20, 0.2),
  pitS: _if(40, 0, 1, 0),
  pitR: _if(41, 0, 20, 0.05),
  lfoWave: _if(42, 0, 5, 0),
  lfoSync: _if(43, 0, 1, 0),
  lfoRate: _if(44, 0.01, 30, 1),
  lfoDiv: _if(45, 0, 12, 5),
  lfoAttack: _if(46, 0, 10, 0),
  lfoRetrig: _if(47, 0, 1, 1),
  lfoOffset: _if(48, 0, 1, 0),
  lfoKey: _if(49, 0, 1, 0),
  lfoVol: _if(50, 0, 1, 0),
  lfoPitch: _if(51, 0, 24, 0),
  lfoPan: _if(52, 0, 1, 0),
  fltLfo: _if(53, 0, 72, 0),
  warp: _if(54, 0, 1, 0),
  warpBeats: _if(56, 0.25, 1024, 4),
  trigMode: _if(57, 0, 1, 0),
  fadeIn: _if(58, 0, 2, 0),
  fadeOut: _if(59, 0, 2, 0.05),
  sliceMethod: _if(60, 0, 3, 0),
  sliceSens: _if(61, 0, 1, 0.5),
  sliceDiv: _if(62, 0, 6, 2),
  sliceRegions: _if(63, 2, 64, 8),
  slicePlay: _if(64, 0, 2, 0),
  root: _if(65, 0, 127, 60),
};
// Sampler fields outside the saved set: pitch bend, commands and read-only values.
export const INST_SMP_BEND = 14;
export const INST_SMP_CMD = { warpDouble: 66, warpHalf: 67 };
export const INST_SMP_READ = { frames: 70, rate: 71, sliceCount: 76, originalBpm: 77 };
export const INST_SMP_MODES = ['CLASSIC', 'ONE-SHOT', 'SLICE'];
export const INST_FLT_TYPES = ['LP', 'HP', 'BP', 'NOTCH'];
export const INST_LFO_WAVES = ['SINE', 'SQUARE', 'TRI', 'SAW DOWN', 'SAW UP', 'RANDOM'];
export const INST_LFO_DIVS = ['8 BARS', '4 BARS', '2 BARS', '1 BAR', '1/2', '1/4', '1/8', '1/16', '1/32', '1/64', '1/4T', '1/8T', '1/16T'];
export const INST_SLICE_METHODS = ['TRANSIENT', 'BEAT', 'REGION', 'MANUAL'];
export const INST_SLICE_DIVS = ['1/16', '1/8', '1/4', '1/2', '1 BAR', '2 BARS', '4 BARS'];
export const INST_SLICE_PLAY = ['MONO', 'POLY', 'THRU'];
export const INST_GLIDE = ['OFF', 'GLIDE', 'PORTA'];
export const INST_SLICE_BASE = 36;
export const INST_SLICE_MAX = 64;
export const INST_SLICE_MANUAL = 3;

// DRUM KIT pad chain fields.
export const INST_PAD = {
  mute: _if(0, 0, 1, 0),
  solo: _if(1, 0, 1, 0),
  volume: _if(2, -70, 12, 0),
  pan: _if(3, -1, 1, 0),
  sendA: _if(4, 0, 1, 0),
  sendB: _if(5, 0, 1, 0),
  playNote: _if(6, 0, 127, 60),
  choke: _if(7, 0, 16, 0),
};
export const INST_PAD_COLOR_FIELD = 8;
// Fields of one layer (the sampler of a pad).
export const INST_LAYER = {
  start: _if(1, 0, 1, 0),
  length: _if(2, 0, 1, 1),
  gain: _if(3, -70, 24, 0),
  attack: _if(4, 0, 10, 0),
  hold: _if(5, 0, 60, 60),
  decay: _if(6, 0.001, 60, 0.3),
  envMode: _if(7, 0, 1, 0),
  transpose: _if(8, -48, 48, 0),
  detune: _if(9, -50, 50, 0),
  velVol: _if(10, 0, 1, 1),
  pan: _if(11, -1, 1, 0),
  reverse: _if(12, 0, 1, 0),
  fltOn: _if(13, 0, 1, 0),
  fltType: _if(14, 0, 3, 0),
  fltFreq: _if(15, 20, 20000, 20000),
  fltRes: _if(16, 0, 1, 0),
  fltGain: _if(17, -24, 24, 0),
  fx: _if(18, 0, 9, 0),
  fx1: _if(19, 0, 1, 0.5),
  fx2: _if(20, 0, 1, 0.5),
  modDest: _if(21, 0, 6, 0),
  modAmt: _if(22, -1, 1, 0),
};
export const INST_HOLD_INF = 60;
export const INST_PAD_FLT = ['LP12', 'LP24', 'HP24', 'PEAK'];
// Playback effects: [name, first parameter, second parameter].
export const INST_PAD_FX = [
  ['OFF', '', ''],
  ['STRETCH', 'FACTOR', 'GRAIN'],
  ['LOOP', 'OFFSET', 'LENGTH'],
  ['PITCH ENV', 'AMOUNT', 'DECAY'],
  ['PUNCH', 'AMOUNT', 'RELEASE'],
  ['8-BIT', 'RATE', 'DECAY'],
  ['FM', 'AMOUNT', 'FREQ'],
  ['RING MOD', 'AMOUNT', 'FREQ'],
  ['SUB OSC', 'AMOUNT', 'FREQ'],
  ['NOISE', 'AMOUNT', 'COLOUR'],
];
export const INST_PAD_MOD = ['OFF', 'FILTER', 'ATTACK', 'HOLD', 'DECAY', 'FX 1', 'FX 2'];
export const INST_PAD_COLORS = ['#75c240', '#2ba6e1', '#e0a030', '#b96be0', '#e0607a', '#40c2b0', '#c8c240', '#8b9cf3'];
export const INST_KIT_LAYERS = 4;
export const INST_KIT_MACROS = 8;
export const INST_KIT_INSERTS = 8;
// Kit level fields.
export const INST_KIT = {
  volume: _if(0, -70, 12, 0),
  returnA: _if(1, -70, 12, 0),
  returnB: _if(2, -70, 12, 0),
};
export const INST_KIT_BANK_FIELD = 4;
export const INST_KIT_PAD_FIELD = 5;
export const INST_KIT_MACRO_FIELD = 10;
// Macro targets: [scope, key, label]; scope 0 layer field, 1 pad chain field, 2 kit field.
export const INST_MACRO_TARGETS = [
  [1, 'volume', 'PAD VOLUME'],
  [1, 'pan', 'PAD PAN'],
  [1, 'sendA', 'SEND A'],
  [1, 'sendB', 'SEND B'],
  [0, 'start', 'START'],
  [0, 'length', 'LENGTH'],
  [0, 'gain', 'GAIN'],
  [0, 'attack', 'ATTACK'],
  [0, 'hold', 'HOLD'],
  [0, 'decay', 'DECAY'],
  [0, 'transpose', 'TRANSPOSE'],
  [0, 'detune', 'DETUNE'],
  [0, 'fltFreq', 'FILTER FREQ'],
  [0, 'fltRes', 'FILTER RES'],
  [0, 'fx1', 'FX 1'],
  [0, 'fx2', 'FX 2'],
  [0, 'modAmt', 'MOD AMOUNT'],
  [2, 'volume', 'KIT VOLUME'],
  [2, 'returnA', 'RETURN A'],
  [2, 'returnB', 'RETURN B'],
];
export const instMacroSpec = (scope, key) => (scope === 0 ? INST_LAYER : scope === 1 ? INST_PAD : INST_KIT)[key];

export const instClamp = (spec, v) => Math.max(spec.min, Math.min(spec.max, v));

export function instDefaults(table) {
  const o = {};
  Object.keys(table).forEach((k) => (o[k] = table[k].def));
  return o;
}

export function instNewSampler() {
  const s = instDefaults(INST_SMP);
  return { ...s, ref: null, name: '', slices: [] };
}

export function instNewLayer(ref, name) {
  return { ...instDefaults(INST_LAYER), ref: ref || null, name: name || '' };
}

export function instNewPad(note) {
  return { ...instDefaults(INST_PAD), name: '', color: INST_PAD_COLORS[note % INST_PAD_COLORS.length], layers: [] };
}

export function instNewKit() {
  return {
    name: '',
    volume: 0,
    returnA: 0,
    returnB: 0,
    bank: 2,
    sel: 36,
    pads: {},
    macros: Array.from({ length: INST_KIT_MACROS }, (_, i) => ({ name: 'MACRO ' + (i + 1), value: 0, maps: [] })),
  };
}

export function instNew(type) {
  const inst = { type };
  if (type === 'sampler') inst.sampler = instNewSampler();
  if (type === 'drumkit') inst.kit = instNewKit();
  return inst;
}

export const instPadUsed = (p) => !!(p && p.layers && p.layers.some((l) => l && l.ref));
export const instNoteName = (n) => ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B'][((n % 12) + 12) % 12] + (Math.floor(n / 12) - 2);
export function instPadName(kit, note) {
  const p = kit && kit.pads[note];
  if (!instPadUsed(p)) return '';
  return p.name || (p.layers.find((l) => l && l.ref) || {}).name || 'Pad';
}
export function instUsedPads(kit) {
  return Object.keys((kit && kit.pads) || {})
    .map(Number)
    .filter((n) => instPadUsed(kit.pads[n]))
    .sort((a, b) => a - b);
}

// A saved sampler track of the earlier format becomes an instrument.
export function instFromLegacy(sm) {
  if (!sm) return instNew('drumkit');
  if (sm.mode === 'keyed') {
    const k = sm.keyed || {};
    const s = instNewSampler();
    const end = k.loopEnd ?? 1;
    Object.assign(s, {
      ref: k.ref || null,
      name: k.name || '',
      root: k.root ?? 60,
      loopOn: k.loop ? 1 : 0,
      end: k.loop ? end : 1,
      loopLen: k.loop && end > 0 ? Math.max(0, Math.min(1, (end - (k.loopStart ?? 0)) / end)) : 1,
      ampA: k.attack ?? 0.002,
      ampD: k.decay ?? 0.2,
      ampS: k.sustain ?? 1,
      ampR: k.release ?? 0.1,
      fltOn: (k.cutoff ?? 20000) < 19999 ? 1 : 0,
      fltFreq: k.cutoff ?? 20000,
      fltRes: k.reso ?? 0,
      gain: 20 * Math.log10(Math.max(1e-3, k.gain ?? 1)),
      pan: k.pan ?? 0,
      reverse: k.reverse ? 1 : 0,
    });
    return { type: 'sampler', sampler: s };
  }
  const kit = instNewKit();
  kit.name = sm.kit || '';
  (sm.pads || []).forEach((p, i) => {
    if (!p || !p.ref) return;
    kit.pads[36 + i] = instPadFromLegacy(36 + i, p);
  });
  return { type: 'drumkit', kit };
}

// A library kit pad ({ref, name, gain, pan, pitch, start, end, reverse, choke} or a saved kit pad) as a kit pad.
export function instPadFromLegacy(note, p) {
  const pad = instNewPad(note);
  if (p.layers) return { ...pad, ...p, layers: p.layers.map((l) => ({ ...instNewLayer(), ...l })) };
  const start = p.start ?? 0;
  const end = p.end ?? 1;
  const layer = instNewLayer(p.ref, p.name || '');
  Object.assign(layer, {
    gain: 20 * Math.log10(Math.max(1e-3, p.gain ?? 1)),
    transpose: p.pitch ?? 0,
    start,
    length: start < 1 ? Math.max(0, Math.min(1, (end - start) / (1 - start))) : 1,
    reverse: p.reverse ? 1 : 0,
  });
  Object.assign(pad, { name: p.name || '', pan: p.pan ?? 0, choke: p.choke ?? 0, layers: [layer] });
  return pad;
}

// A library kit ({pads: [16 entries from note 36] | {note: pad}, choke}) as a kit model.
export function instKitFromLibrary(src, names) {
  const kit = instNewKit();
  kit.name = src.name || '';
  if (src.kit) return { ...kit, ...JSON.parse(JSON.stringify(src.kit)), name: kit.name };
  (src.pads || []).forEach((p, i) => {
    if (!p || !p.ref) return;
    const note = 36 + i;
    const name = p.name || (names && names.get(p.ref)) || 'Sample';
    kit.pads[note] = instPadFromLegacy(note, { ...p, name, choke: p.choke ?? (src.choke && src.choke[i]) ?? 0 });
  });
  return kit;
}

const _instText = (s) => new TextEncoder().encode(String(s || '').slice(0, 64));
export const instColorNum = (hex) => parseInt(String(hex || '#000000').replace('#', ''), 16) || 0;

// Engine calls of tracks and instruments. `call` is engine.sessionCall.
export function instEngine(call) {
  return {
    call,
    addMidiTrack: (type) => call('session_track_add_midi', [INST_TYPES.indexOf(type)]),
    addAudioTrack: () => call('session_track_add', [2]),
    setInstrument: (eid, type) => call('session_track_set_instrument', [eid, INST_TYPES.indexOf(type)]),
    // Resolves to 0 when the instrument can be chosen, else a reason code.
    available: (eid, type) => call('session_instrument_available', [eid, INST_TYPES.indexOf(type)]).then((r) => r.value),
    select: (eid) => call('session_track_select', [eid]),
    arm: (eid, on) => call('session_track_arm', [eid, on ? 1 : 0]),
    inputNote: (note, vel) => call('session_input_note', [note, vel]),
    inputNoteTrack: (eid, note, vel) => call('session_input_note_track', [eid, note, vel]),
    inputAllOff: () => call('session_input_all_off', []),
    audition: (eid, note, vel) => call('session_inst_note', [eid, note, vel]),
    record: (on, countInBars, quantCode) => call('session_record', [on ? 1 : 0, countInBars, quantCode]),
    recordSet: (field, v) => call('session_record_set', [field, v]),
    recordGet: (field) => call('session_record_get', [field]).then((r) => r.value),
    // Pending recorded notes of a track: 5 floats each (start tick, length, pitch, vel, 0).
    recordNotes: (eid) => call('session_record_notes', [eid], { readPcm: 5 }),
    // Notes of an engine MIDI clip: 5 floats each (start, length, pitch, vel, mute).
    midiClipNotes: (clip) => call('session_midi_clip_notes', [clip], { readPcm: 5 }),
    // Instrument state of a track (see instState).
    state: async (eid) => {
      const r = await call('session_inst_state', [eid], { readPcm: 1 });
      return r.pcm || null;
    },

    smpSet: (eid, key, v) => call('session_smp_set', [eid, INST_SMP[key].id, v]),
    smpSetRaw: (eid, field, v) => call('session_smp_set', [eid, field, v]),
    smpGetRaw: (eid, field) => call('session_smp_get', [eid, field]).then((r) => r.value),
    // Assigns the pool sample (-1 none).
    smpSample: async (eid, id) => {
      const r = await call('session_smp_sample', [eid, id]);
      return r.value >= 0 ? r : call('session_sampler_keyed_set', [eid, 0, id]);
    },
    smpGet: (eid, key) => call('session_smp_get', [eid, INST_SMP[key].id]).then((r) => r.value),
    smpNote: (eid, note, vel) => call('session_smp_note', [eid, note, vel]),
    // A note the engine releases after `seconds`.
    audition: (eid, note, vel, seconds) => call('session_audition', [eid, note, vel, seconds]),
    // Slice starts in frames.
    smpSlices: async (eid) => {
      const r = await call('session_smp_slices', [eid], { readPcm: 1 });
      return r.pcm ? Array.from(r.pcm) : [];
    },
    smpSlicesSet: (eid, frames) => call('session_smp_slices_set', [eid, frames.length], { pcm: new Float32Array(frames) }),
    smpAnalyse: (eid) => call('session_smp_analyse', [eid]),
    smpToKit: (eid) => call('session_smp_to_kit', [eid]),
    smpToClip: (eid, tick) => call('session_smp_to_clip', [eid, tick]),

    kitSet: (eid, key, v) => call('session_kit_set', [eid, INST_KIT[key].id, v]),
    kitSetRaw: (eid, field, v) => call('session_kit_set', [eid, field, v]),
    padSet: (eid, pad, key, v) => call('session_kit_pad_set', [eid, pad, INST_PAD[key].id, v]),
    padColor: (eid, pad, hex) => call('session_kit_pad_set', [eid, pad, INST_PAD_COLOR_FIELD, instColorNum(hex)]),
    padName: (eid, pad, name) => {
      const t = _instText(name);
      return call('session_kit_pad_name_set', [eid, pad, t.length], { text: t });
    },
    layerSet: (eid, pad, layer, key, v) => call('session_kit_layer_set', [eid, pad, layer, INST_LAYER[key].id, v]),
    layerGet: (eid, pad, layer, key) => call('session_kit_layer_get', [eid, pad, layer, INST_LAYER[key].id]).then((r) => r.value),
    layerSample: (eid, pad, layer, sampleId) => call('session_kit_assign', [eid, pad, layer, sampleId]),
    layerRemove: (eid, pad, layer) => call('session_kit_layer_remove', [eid, pad, layer]),
    // Effect parameter in its real unit (which 0 = first, 1 = second).
    fxDisplay: (eid, pad, layer, which) => call('session_kit_fx_display', [eid, pad, layer, which]).then((r) => r.value),
    // Fills pads upward from `pad` with one sample each (layer 0, parameters reset).
    padFill: (eid, pad, ids) => call('session_kit_fill', [eid, pad, ids.length], { pcm: new Float32Array(ids) }),
    padSwap: (eid, a, b) => call('session_kit_pad_op', [eid, 0, a, b]),
    padCopy: (eid, a, b) => call('session_kit_pad_op', [eid, 1, a, b]),
    padClear: (eid, a) => call('session_kit_pad_op', [eid, 2, a, 0]),
    padNote: (eid, pad, vel) => call('session_kit_note', [eid, pad, vel]),
    padsUsed: async (eid) => {
      const r = await call('session_kit_pads_used', [eid], { readPcm: 1 });
      return r.pcm ? Array.from(r.pcm) : [];
    },
    macroSet: (eid, macro, v) => call('session_kit_set', [eid, INST_KIT_MACRO_FIELD + macro, v]),
    macroName: (eid, macro, name) => {
      const t = _instText(name);
      return call('session_kit_macro_name_set', [eid, macro, t.length], { text: t });
    },
    macroCount: (eid) => call('session_kit_macro_list', [eid]).then((r) => Math.max(0, r.value)),
    macroUnmap: (eid, index) => call('session_kit_macro_unmap', [eid, index]),
    macroMap: (eid, macro, m) => call('session_kit_macro_map', [eid, macro, m.scope, m.pad || 0, m.layer || 0, instMacroSpec(m.scope, m.key).id, m.min, m.max]),
  };
}

// Fields of the instrument state buffer.
export const instState = {
  kind: (s) => s[0],
  armed: (s) => s[1] >= 0.5,
  recState: (s) => s[3],
  countInLeft: (s) => s[4],
  pending: (s) => s[5],
  voices: (s) => s[6],
  padLevel: (s, note) => s[16 + note] || 0,
  smpCount: (s) => Math.min(32, s[13] | 0),
  smpPos: (s, i) => s[144 + i],
};

// Sends a whole sampler model to the engine. `poolId(ref)` resolves a library ref to a pool id.
export async function instApplySampler(E, eid, s, poolId, frames) {
  const id = s.ref ? await poolId(s.ref).catch(() => -1) : -1;
  await E.smpSample(eid, id);
  Object.keys(INST_SMP).forEach((k) => {
    if (s[k] !== undefined) E.smpSet(eid, k, s[k]);
  });
  if (s.warpOpts) await applyWarpOpts(E.call, { kind: 'sampler', track: eid }, s.warpOpts);
  if (s.sliceMethod === INST_SLICE_MANUAL && s.slices && s.slices.length && frames) await E.smpSlicesSet(eid, s.slices.map((f) => f * frames));
  else if (s.mode === 2 && id >= 0) await E.smpAnalyse(eid);
}

export async function instApplyLayer(E, eid, note, li, layer, poolId) {
  const id = layer.ref ? await poolId(layer.ref).catch(() => -1) : -1;
  await E.layerSample(eid, note, li, id);
  Object.keys(INST_LAYER).forEach((k) => {
    if (layer[k] !== undefined) E.layerSet(eid, note, li, k, layer[k]);
  });
  if (layer.warpOpts) await applyWarpOpts(E.call, { kind: 'pad', track: eid, note, layer: li }, layer.warpOpts);
}

export async function instApplyPad(E, eid, note, pad, poolId) {
  await E.padClear(eid, note);
  if (!pad) return;
  for (let li = 0; li < pad.layers.length && li < INST_KIT_LAYERS; li++) await instApplyLayer(E, eid, note, li, pad.layers[li], poolId);
  Object.keys(INST_PAD).forEach((k) => {
    if (pad[k] !== undefined) E.padSet(eid, note, k, pad[k]);
  });
  E.padColor(eid, note, pad.color);
  E.padName(eid, note, pad.name);
}

export async function instApplyMacros(E, eid, kit) {
  const n = await E.macroCount(eid);
  for (let i = n - 1; i >= 0; i--) await E.macroUnmap(eid, i);
  kit.macros.forEach((m, mi) => {
    E.macroName(eid, mi, m.name);
    m.maps.forEach((map) => E.macroMap(eid, mi, map));
    E.macroSet(eid, mi, m.value);
  });
}

// Sends a whole kit model to the engine.
export async function instApplyKit(E, eid, kit, poolId) {
  await Promise.all(
    Object.values(kit.pads)
      .flatMap((p) => (p ? p.layers : []))
      .map((l) => (l && l.ref ? poolId(l.ref).catch(() => -1) : null))
  );
  for (let note = 0; note < 128; note++) {
    if (kit.pads[note]) await instApplyPad(E, eid, note, kit.pads[note], poolId);
  }
  Object.keys(INST_KIT).forEach((k) => E.kitSet(eid, k, kit[k] ?? INST_KIT[k].def));
  E.kitSetRaw(eid, INST_KIT_BANK_FIELD, kit.bank);
  E.kitSetRaw(eid, INST_KIT_PAD_FIELD, kit.sel);
  await instApplyMacros(E, eid, kit);
}
