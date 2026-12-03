// Instrument model of MIDI tracks: field tables, defaults and the one place that names the engine calls.
export const INST_TYPES = ['none', 'synth', 'sampler', 'drumkit'];
export const INST_LABEL = { none: 'NONE', synth: 'SYNTH', sampler: 'SAMPLER', drumkit: 'DRUM KIT' };
export const INST_ICON = { none: '○', synth: '∿', sampler: '◭', drumkit: '▦', audio: '≋' };
export const INST_REC_QUANT = [
  ['Q OFF', 0],
  ['1/4', 960],
  ['1/8', 480],
  ['1/16', 240],
  ['1/8T', 320],
  ['1/16T', 160],
];
export const INST_COUNT_IN = [
  ['NO COUNT', 0],
  ['1 BAR', 1],
  ['2 BARS', 2],
];

const _if = (id, min, max, def) => ({ id, min, max, def });

// SAMPLER fields: key -> engine field id, range, default.
export const INST_SMP = {
  mode: _if(0, 0, 2, 0),
  sample: _if(1, -1, 1e9, -1),
  root: _if(2, 0, 127, 60),
  start: _if(3, 0, 1, 0),
  end: _if(4, 0, 1, 1),
  loopOn: _if(5, 0, 1, 0),
  loopLen: _if(6, 0, 1, 1),
  xfade: _if(7, 0, 1, 0),
  snap: _if(8, 0, 1, 0),
  gain: _if(9, -36, 36, 0),
  volume: _if(10, -36, 12, -6),
  velVol: _if(11, 0, 1, 0.35),
  pan: _if(12, -1, 1, 0),
  spread: _if(13, 0, 1, 0),
  transpose: _if(14, -48, 48, 0),
  detune: _if(15, -50, 50, 0),
  voices: _if(16, 1, 32, 8),
  retrig: _if(17, 0, 1, 1),
  glideMode: _if(18, 0, 2, 0),
  glideTime: _if(19, 0.001, 5, 0.05),
  reverse: _if(20, 0, 1, 0),
  fltOn: _if(21, 0, 1, 0),
  fltType: _if(22, 0, 3, 0),
  fltSlope: _if(23, 0, 1, 0),
  fltFreq: _if(24, 30, 20000, 20000),
  fltRes: _if(25, 0, 1, 0),
  fltDrive: _if(26, 0, 24, 0),
  fltVel: _if(27, 0, 1, 0),
  fltKey: _if(28, 0, 1, 0),
  fltEnvAmt: _if(29, -72, 72, 0),
  fltLfo: _if(30, 0, 24, 0),
  ampA: _if(31, 0, 20, 0.001),
  ampD: _if(32, 0.001, 20, 0.6),
  ampS: _if(33, 0, 1, 1),
  ampR: _if(34, 0.001, 20, 0.05),
  fltA: _if(35, 0, 20, 0.001),
  fltD: _if(36, 0.001, 20, 0.6),
  fltS: _if(37, 0, 1, 0),
  fltR: _if(38, 0.001, 20, 0.05),
  pitA: _if(39, 0, 20, 0.001),
  pitD: _if(40, 0.001, 20, 0.6),
  pitS: _if(41, 0, 1, 0),
  pitR: _if(42, 0.001, 20, 0.05),
  pitEnvAmt: _if(43, -48, 48, 0),
  lfoWave: _if(44, 0, 5, 0),
  lfoRate: _if(45, 0.01, 30, 1),
  lfoSync: _if(46, 0, 1, 0),
  lfoDiv: _if(47, 0, 11, 5),
  lfoAttack: _if(48, 0, 20, 0),
  lfoRetrig: _if(49, 0, 1, 1),
  lfoOffset: _if(50, 0, 360, 0),
  lfoKey: _if(51, 0, 1, 0),
  lfoVol: _if(52, 0, 1, 0),
  lfoPitch: _if(53, 0, 1, 0),
  lfoPan: _if(54, 0, 1, 0),
  warp: _if(55, 0, 1, 0),
  warpBeats: _if(56, 0.25, 256, 4),
  sliceMethod: _if(57, 0, 3, 0),
  sliceSens: _if(58, 0, 1, 0.5),
  sliceDiv: _if(59, 0, 7, 3),
  sliceRegions: _if(60, 2, 64, 8),
  slicePlay: _if(61, 0, 2, 0),
  trigMode: _if(62, 0, 1, 0),
  fadeIn: _if(63, 0, 2, 0),
  fadeOut: _if(64, 0, 2, 0.01),
  bend: _if(65, -1, 1, 0),
};
export const INST_SMP_MODES = ['CLASSIC', 'ONE-SHOT', 'SLICE'];
export const INST_FLT_TYPES = ['LP', 'HP', 'BP', 'NOTCH'];
export const INST_LFO_WAVES = ['SINE', 'SQUARE', 'TRI', 'SAW DOWN', 'SAW UP', 'RANDOM'];
export const INST_LFO_DIVS = ['8 BARS', '4 BARS', '2 BARS', '1 BAR', '1/2', '1/4', '1/8', '1/16', '1/32', '1/4T', '1/8T', '1/16T'];
export const INST_SLICE_METHODS = ['TRANSIENT', 'BEAT', 'REGION', 'MANUAL'];
export const INST_SLICE_DIVS = ['1 BAR', '1/2', '1/4', '1/8', '1/16', '1/32', '1/4T', '1/8T'];
export const INST_SLICE_PLAY = ['MONO', 'POLY', 'THRU'];
export const INST_GLIDE = ['OFF', 'GLIDE', 'PORTA'];
export const INST_SLICE_BASE = 36;
export const INST_SLICE_MAX = 64;

// DRUM KIT pad fields.
export const INST_PAD = {
  sample: _if(0, -1, 1e9, -1),
  mute: _if(1, 0, 1, 0),
  solo: _if(2, 0, 1, 0),
  volume: _if(3, -70, 6, 0),
  pan: _if(4, -1, 1, 0),
  sendA: _if(5, 0, 1, 0),
  sendB: _if(6, 0, 1, 0),
  playNote: _if(7, 0, 127, 60),
  choke: _if(8, 0, 16, 0),
  start: _if(9, 0, 1, 0),
  length: _if(10, 0, 1, 1),
  gain: _if(11, -70, 24, 0),
  attack: _if(12, 0, 5, 0),
  hold: _if(13, 0, 10, 10),
  decay: _if(14, 0.001, 20, 0.2),
  envMode: _if(15, 0, 1, 0),
  transpose: _if(16, -48, 48, 0),
  detune: _if(17, -50, 50, 0),
  velVol: _if(18, 0, 1, 0.5),
  reverse: _if(19, 0, 1, 0),
  fltOn: _if(20, 0, 1, 0),
  fltType: _if(21, 0, 3, 0),
  fltFreq: _if(22, 30, 20000, 20000),
  fltRes: _if(23, 0, 1, 0),
  fx: _if(24, 0, 9, 0),
  fx1: _if(25, 0, 1, 0.5),
  fx2: _if(26, 0, 1, 0.5),
  modDest: _if(27, 0, 6, 0),
  modAmt: _if(28, -1, 1, 0),
  insert: _if(29, 0, 1, 0),
  holdInf: _if(30, 0, 1, 1),
};
export const INST_PAD_FLT = ['LP12', 'LP24', 'HP24', 'PEAK'];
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
  volume: _if(0, -70, 6, 0),
  returnA: _if(1, -70, 6, 0),
  returnB: _if(2, -70, 6, 0),
};
// Pad fields a macro may drive.
export const INST_MACRO_TARGETS = ['volume', 'pan', 'sendA', 'sendB', 'start', 'length', 'gain', 'attack', 'hold', 'decay', 'transpose', 'detune', 'fltFreq', 'fltRes', 'fx1', 'fx2', 'modAmt'];

export const instClamp = (spec, v) => Math.max(spec.min, Math.min(spec.max, v));

export function instDefaults(table) {
  const o = {};
  Object.keys(table).forEach((k) => (o[k] = table[k].def));
  return o;
}

export function instNewSampler() {
  const s = instDefaults(INST_SMP);
  delete s.sample;
  delete s.bend;
  return { ...s, ref: null, name: '', slices: [] };
}

export function instNewPad(note) {
  const p = instDefaults(INST_PAD);
  delete p.sample;
  return { ...p, name: '', color: INST_PAD_COLORS[note % INST_PAD_COLORS.length], layers: [] };
}

export function instNewKit() {
  return {
    name: '',
    volume: 0,
    returnA: 0,
    returnB: 0,
    bank: 36,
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

// A library kit pad ({ref, name, gain, pan, pitch, start, end, reverse, choke}) as a kit pad.
export function instPadFromLegacy(note, p) {
  const pad = instNewPad(note);
  if (p.layers) return { ...pad, ...p, layers: p.layers.map((l) => ({ ...l })) };
  const start = p.start ?? 0;
  Object.assign(pad, {
    name: p.name || '',
    layers: [{ ref: p.ref, name: p.name || '' }],
    gain: 20 * Math.log10(Math.max(1e-3, p.gain ?? 1)),
    pan: p.pan ?? 0,
    transpose: p.pitch ?? 0,
    start,
    length: Math.max(0, Math.min(1, (p.end ?? 1) - start)),
    reverse: p.reverse ? 1 : 0,
    choke: p.choke ?? 0,
  });
  return pad;
}

// Engine calls of tracks and instruments. `call` is engine.sessionCall.
export function instEngine(call) {
  const E = {
    addTrack: (audio) => call('session_track_add', [audio ? 2 : 3]),
    setInstrument: (eid, type) => call('session_track_instrument', [eid, INST_TYPES.indexOf(type)]),
    synthAvailable: () => call('session_synth_slots_free', []).then((r) => r.value !== 0),
    selectInput: (eid) => call('session_input_track', [eid]),
    arm: (eid, on) => call('session_track_arm', [eid, on ? 1 : 0]),
    record: (on) => call('session_record', [on ? 1 : 0]),
    recordOpts: (countInBars, quantTicks) => call('session_record_options', [countInBars, quantTicks]),
    recordState: () => call('session_record_state', []),
    note: (eid, note, vel) => call('session_track_note', [eid, note, vel]),
    midiClipNotes: (clip) => call('session_midi_clip_read_notes', [clip], { readPcm: 5 }),
    midiClipLength: (clip) => call('session_midi_clip_get', [clip, 0]),

    smpSet: (eid, key, v) => call('session_inst_sampler_set', [eid, INST_SMP[key].id, v]),
    smpGet: (eid, key) => call('session_inst_sampler_get', [eid, INST_SMP[key].id]),
    // Slice starts as fractions 0..1 of the sample.
    smpSlicesGet: async (eid) => {
      const r = await call('session_inst_sampler_slices_get', [eid], { readPcm: 1 });
      return r.pcm ? Array.from(r.pcm) : [];
    },
    smpSlicesSet: (eid, list) => call('session_inst_sampler_slices_set', [eid, list.length], { pcm: new Float32Array(list) }),
    smpAnalyse: (eid) => call('session_inst_sampler_slice_analyse', [eid]),
    // Playing positions of the active voices as fractions 0..1 of the sample.
    smpVoices: async (eid) => {
      const r = await call('session_inst_sampler_voices', [eid], { readPcm: 1 });
      return r.pcm || null;
    },
    smpWarpAction: (eid, action) => call('session_inst_sampler_warp_action', [eid, action]),
    // Resolves to the engine clip id of a new MIDI clip that plays the slices in order.
    smpSlicesToClip: (eid) => call('session_inst_sampler_slices_to_clip', [eid]),

    kitSet: (eid, key, v) => call('session_kit_set', [eid, INST_KIT[key].id, v]),
    padSet: (eid, pad, key, v) => call('session_kit_pad_set', [eid, pad, INST_PAD[key].id, v]),
    padLayer: (eid, pad, layer, sampleId) => call('session_kit_pad_layer', [eid, pad, layer, sampleId]),
    padClear: (eid, pad) => call('session_kit_pad_clear', [eid, pad]),
    macroSet: (eid, macro, v) => call('session_kit_macro_set', [eid, macro, v]),
    macroMapClear: (eid, macro) => call('session_kit_macro_clear', [eid, macro]),
    macroMap: (eid, macro, pad, key, min, max) => call('session_kit_macro_map', [eid, macro, pad, INST_PAD[key].id, min, max]),
    // Per pad: last hit level since the previous read (128 floats).
    kitHits: async (eid) => {
      const r = await call('session_kit_hits', [eid], { readPcm: 1 });
      return r.pcm || null;
    },
  };
  return E;
}
