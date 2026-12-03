// Engine adapter of the browser and the device chain: every engine call of both modules lives here.
import { PRESET_NAMES, PRESET_CATEGORIES, PARAM_META, FX_MODULE_NAMES } from './params.js';
import { DAW_PPQN, dawReadClipSlot } from './daw-core.js';
import { dawReadJson, dawWriteJson } from './daw-store.js';
import { DAW_FACTORY_KITS } from './daw-library.js';
import { SEQ_ARP_BANKS } from './seq-data.js';
import {
  INST_TYPES,
  INST_SMP,
  INST_PAD,
  INST_LAYER,
  INST_KIT,
  INST_KIT_BANK_FIELD,
  INST_KIT_PAD_FIELD,
  INST_REASON,
  instEngine,
  instNew,
  instNewSampler,
  instNewPad,
  instNewLayer,
  instKitFromLibrary,
  instApplySampler,
  instApplyKit,
} from './daw-inst.js';

export const DEV_API_READY = true;

// Engine export names used by this adapter.
export const DEV_FN = {
  mfxAdd: 'session_midifx_add',
  mfxRemove: 'session_midifx_remove',
  mfxMove: 'session_midifx_move',
  mfxCopy: 'session_midifx_copy',
  mfxSetOn: 'session_midifx_set_on',
  mfxSet: 'session_midifx_set',
  mfxGet: 'session_midifx_get',
  mfxList: 'session_midifx_list',
  trackList: 'session_track_list',
  trackName: 'session_track_name',
  trackNameSet: 'session_track_name_set',
  ids: 'session_ids',
  factoryClipPlace: 'session_factory_clip_place',
  factoryClipNew: 'session_factory_clip_new',
  factoryClipIsDrum: 'session_factory_clip_is_drum',
  clipNameSet: 'session_midi_clip_name_set',
  placeInfo: 'session_place_info',
  // Requested: not in the published contract.
  fxRackPreset: 'session_fx_preset_apply',
  clipPreview: 'session_clip_preview',
  editTarget: 'engine_edit_target',
};

export const DEV_KIND_ICON = { synth: '∿', sampler: '◭', drumkit: '▦', poly: '≈', simple: '◬', none: '○', audio: '≋', return: '↩', master: 'Σ' };
export const DEV_INST_TITLE = { none: 'NO INSTRUMENT', synth: 'SYNTH', sampler: 'SAMPLER', drumkit: 'DRUM KIT', poly: 'POLY SYNTH', simple: 'SIMPLE SAMPLER' };

const DEV_RATES = ['1/1', '1/2', '1/2T', '1/4', '1/4T', '1/8', '1/8T', '1/16', '1/16T', '1/32', '1/32T'];
const DEV_NOTES = ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B'];
const devF = (id, label, min, max, def, o = {}) => ({ id, label, min, max, def, int: !!o.names || !!o.int || !!o.sw, ...o });
const devOnOff = (id, label, def = 0) => devF(id, label, 0, 1, def, { sw: true });

// Lane length and direction fields of a step device: lengths from `len0`, directions from `dir0`.
function devLanes(len0, dir0, names, def) {
  return names
    .map((n, k) => devF(len0 + k, n + ' LEN', 1, 64, def, { int: true, lane: true }))
    .concat(names.map((n, k) => devF(dir0 + k, n + ' DIR', 0, 3, 0, { names: ['FWD', 'BACK', 'PING-PONG', 'RANDOM'], lane: true })));
}

// MIDI effect devices: kind id, title, fields (engine field id, label, range, default), `quick` = fields on the card.
export const DEV_MFX = [
  {
    kind: 1, key: 'arp', name: 'ARP', quick: [0, 2, 4, 10],
    fields: [
      devF(0, 'STYLE', 0, 10, 0, { names: ['UP', 'DOWN', 'UP-DOWN', 'DOWN-UP', 'CONVERGE', 'DIVERGE', 'PINKY', 'THUMB', 'RANDOM', 'AS PLAYED', 'CHORD'] }),
      devOnOff(1, 'SYNC', 1),
      devF(2, 'RATE', 0, 10, 7, { names: DEV_RATES, show: (g) => g(1) >= 0.5 }),
      devF(3, 'TIME', 1, 2000, 125, { unit: 'ms', log: true, show: (g) => g(1) < 0.5 }),
      devF(4, 'GATE', 1, 200, 50, { unit: '%' }),
      devF(5, 'STEPS', 0, 8, 0, { int: true }),
      devF(6, 'DISTANCE', -24, 24, 12, { int: true, unit: 'st' }),
      devF(7, 'REPEATS', 0, 16, 0, { int: true, zero: 'INF' }),
      devF(8, 'OFFSET', 0, 16, 0, { int: true }),
      devF(9, 'GROOVE', 0, 100, 0, { unit: '%' }),
      devOnOff(10, 'HOLD'),
      devF(11, 'RETRIGGER', 0, 2, 0, { names: ['OFF', 'NOTE', 'BEAT'] }),
      devF(12, 'RETRIG BEATS', 1, 16, 4, { int: true, show: (g) => g(11) >= 1.5 }),
      devOnOff(13, 'VEL DECAY'),
      devF(14, 'DECAY', 0, 10000, 1000, { unit: 'ms', show: (g) => g(13) >= 0.5 }),
      devF(15, 'TARGET', 0, 127, 0, { int: true, show: (g) => g(13) >= 0.5 }),
      devOnOff(16, 'VEL RETRIG', 1),
      devF(17, 'DIST MODE', 0, 1, 0, { names: ['SEMITONES', 'SCALE STEPS'] }),
    ],
  },
  {
    kind: 2, key: 'chord', name: 'CHORD', quick: [0, 1, 2],
    fields: [0, 1, 2, 3, 4, 5]
      .map((i) => devF(i, 'SHIFT ' + (i + 1), -36, 36, 0, { int: true, unit: 'st' }))
      .concat([0, 1, 2, 3, 4, 5].map((i) => devF(6 + i, 'VEL ' + (i + 1), 1, 200, 100, { unit: '%' }))),
  },
  {
    kind: 3, key: 'length', name: 'NOTE LENGTH', quick: [0, 2, 3, 4],
    fields: [
      devF(0, 'TRIGGER', 0, 1, 0, { names: ['NOTE ON', 'NOTE OFF'] }),
      devOnOff(1, 'SYNC'),
      devF(2, 'LENGTH', 0, 10, 3, { names: DEV_RATES, show: (g) => g(1) >= 0.5 }),
      devF(3, 'TIME', 1, 10000, 250, { unit: 'ms', log: true, show: (g) => g(1) < 0.5 }),
      devF(4, 'GATE', 1, 1000, 100, { unit: '%', log: true }),
      devF(5, 'REL VEL', 0, 100, 0, { unit: '%', show: (g) => g(0) >= 0.5 }),
      devF(6, 'DECAY', 0, 60000, 0, { unit: 'ms', show: (g) => g(0) >= 0.5 }),
      devF(7, 'KEY SCALE', -100, 100, 0, { unit: '%' }),
    ],
  },
  {
    kind: 4, key: 'pitch', name: 'PITCH', quick: [0, 3],
    fields: [
      devF(0, 'TRANSPOSE', -48, 48, 0, { int: true, unit: 'st' }),
      devF(1, 'LOWEST', 0, 127, 0, { int: true, note: true }),
      devF(2, 'RANGE', 0, 127, 127, { int: true }),
      devF(3, 'OUTSIDE', 0, 2, 0, { names: ['DROP', 'FOLD', 'THRU'] }),
    ],
  },
  {
    kind: 5, key: 'random', name: 'RANDOM', quick: [0, 1, 2, 3],
    fields: [
      devF(0, 'CHANCE', 0, 100, 50, { unit: '%' }),
      devF(1, 'CHOICES', 1, 24, 1, { int: true }),
      devF(2, 'INTERVAL', 1, 24, 12, { int: true, unit: 'st' }),
      devF(3, 'SIGN', 0, 2, 0, { names: ['ADD', 'SUB', 'BI'] }),
      devF(4, 'MODE', 0, 1, 0, { names: ['RANDOM', 'ALTERNATE'] }),
    ],
  },
  {
    kind: 6, key: 'scale', name: 'SCALE', quick: [0, 1, 2],
    fields: [
      devF(0, 'ROOT', 0, 11, 0, { names: DEV_NOTES }),
      devF(1, 'SCALE', 0, 15, 0, { names: ['MAJOR', 'MINOR', 'DORIAN', 'PHRYGIAN', 'LYDIAN', 'MIXOLYDIAN', 'LOCRIAN', 'HARMONIC MINOR', 'MELODIC MINOR', 'MAJOR PENTA', 'MINOR PENTA', 'BLUES', 'WHOLE TONE', 'CHROMATIC', 'DIMINISHED', 'PHRYGIAN DOM'] }),
      devF(2, 'TRANSPOSE', -36, 36, 0, { int: true, unit: 'st' }),
      devOnOff(3, 'FOLD'),
      devF(4, 'LOWEST', 0, 127, 0, { int: true, note: true }),
      devF(5, 'RANGE', 0, 127, 127, { int: true }),
    ],
  },
  {
    kind: 7, key: 'velocity', name: 'VELOCITY', quick: [1, 2, 5, 6],
    fields: [
      devF(0, 'OPERATION', 0, 2, 0, { names: ['VELOCITY', 'RELEASE', 'BOTH'] }),
      devF(1, 'MODE', 0, 2, 0, { names: ['CLIP', 'GATE', 'FIXED'] }),
      devF(2, 'DRIVE', -64, 64, 0),
      devF(3, 'COMPAND', -64, 64, 0),
      devF(4, 'RANDOM', 0, 64, 0),
      devF(5, 'OUT HI', 1, 127, 127, { int: true }),
      devF(6, 'OUT LOW', 1, 127, 1, { int: true }),
      devF(7, 'RANGE', 0, 127, 127, { int: true }),
      devF(8, 'LOWEST', 0, 127, 0, { int: true }),
    ],
  },
  {
    kind: 8, key: 'stepseq', name: 'STEP SEQUENCER', steps: true, quick: [0, 1, 3, 4],
    fields: [
      devF(0, 'RATE', 0, 10, 7, { names: DEV_RATES }),
      devF(1, 'MODE', 0, 2, 0, { names: ['KEYS', 'SONG', 'LATCH'] }),
      devF(2, 'ROOT', 0, 127, 60, { int: true, note: true, show: (g) => Math.round(g(1)) === 1 }),
      devF(3, 'SWING', 0, 100, 0, { unit: '%' }),
    ].concat(devLanes(4, 11, ['PITCH', 'VELOCITY', 'LENGTH', 'CHANCE', 'RATCHET', 'SLIDE', 'ON'], 16)),
  },
  {
    kind: 9, key: 'steparp', name: 'STEP ARP', steps: true, quick: [0, 1, 2, 3],
    fields: [
      devF(0, 'RATE', 0, 10, 7, { names: DEV_RATES }),
      devOnOff(1, 'HOLD'),
      devF(2, 'SWING', 0, 100, 0, { unit: '%' }),
    ].concat(devLanes(3, 10, ['NOTE', 'OCTAVE', 'VELOCITY', 'LENGTH', 'CHANCE', 'RATCHET', 'ON'], 8)),
  },
  {
    kind: 10, key: 'rhythm', name: 'RHYTHMIC STEPS', steps: true, quick: [0, 1, 3, 2],
    fields: [
      devF(0, 'RATE', 0, 10, 7, { names: DEV_RATES }),
      devF(1, 'MODE', 0, 1, 0, { names: ['SONG', 'KEYS'] }),
      devF(2, 'SWING', 0, 100, 0, { unit: '%' }),
      devF(3, 'GATE', 1, 100, 50, { unit: '%' }),
    ]
      .concat([36, 38, 42, 46].map((d, v) => devF(4 + v, 'PITCH ' + (v + 1), 0, 127, d, { int: true, note: true })))
      .concat([0, 1, 2, 3].map((v) => devF(8 + v, 'LEN ' + (v + 1), 1, 64, 16, { int: true }))),
  },
  {
    kind: 11, key: 'bouncy', name: 'BOUNCY NOTES', quick: [1, 3, 7, 10],
    fields: [
      devOnOff(0, 'SYNC', 1),
      devF(1, 'DROP', 0, 10, 3, { names: DEV_RATES, show: (g) => g(0) >= 0.5 }),
      devF(2, 'TIME', 10, 4000, 500, { unit: 'ms', log: true, show: (g) => g(0) < 0.5 }),
      devF(3, 'BOUNCE', 10, 99, 70, { unit: '%' }),
      devF(4, 'FRICTION', 0, 50, 0, { unit: '%' }),
      devF(5, 'MASS', 0.1, 10, 1, { log: true }),
      devF(6, 'GRAVITY', 0.1, 4, 1, { log: true }),
      devF(7, 'BOUNCES', 1, 64, 16, { int: true }),
      devF(8, 'MIN GAP', 5, 200, 20, { unit: 'ms' }),
      devF(9, 'GATE', 1, 100, 50, { unit: '%' }),
      devF(10, 'PITCH STEP', -12, 12, 0, { int: true, unit: 'st' }),
      devOnOff(11, 'PASS', 1),
    ],
  },
];
export const devMfxDef = (kind) => DEV_MFX.find((d) => d.kind === kind) || null;
export const devNoteName = (n) => DEV_NOTES[((n % 12) + 12) % 12] + (Math.floor(n / 12) - 2);

// Factory arp patterns of the synth's arp as ARP device values. Shapes without an ARP style use the closest one;
// old rate index 0..6 = 1/1..1/64, triplet flag 1904, gate 1504 (x1), shift 1906, range 1907, offset 1910,
// repeats 1911, latch 1506, retrigger rate 1915/1916, velocity decay 1919..1922.
const DEV_ARP_STYLE = [0, 1, 2, 3, 2, 3, 7, 7, 6, 6, 4, 5, 4, 10, 8, 8, 8, 8, 9];
const DEV_ARP_RATE = [[0, 0], [1, 2], [3, 4], [5, 6], [7, 8], [9, 10], [9, 10]];
const DEV_ARP_BEATS = [4, 2, 1, 1, 1, 1, 1];
export function devArpFromSlot(p) {
  const g = (id, d = 0) => (p[id] == null ? d : p[id]);
  const rate = DEV_ARP_RATE[Math.max(0, Math.min(6, Math.round(g(1902, 4))))][g(1904) >= 0.5 ? 1 : 0];
  const steps = Math.max(0, Math.min(8, Math.round(g(1907))));
  const v = {
    0: DEV_ARP_STYLE[Math.round(g(1900))] ?? 0,
    1: g(1901) >= 0.5 ? 0 : 1,
    2: rate,
    3: Math.max(1, Math.min(2000, 1000 / Math.max(0.5, g(1903, 8)))),
    4: Math.max(1, Math.min(200, Math.round(g(1504, 1) * 100))),
    5: steps,
    6: steps ? Math.max(-24, Math.min(24, Math.round(g(1906) || 12))) : 12,
    7: Math.max(0, Math.min(16, Math.round(g(1911)))),
    8: Math.max(0, Math.min(16, Math.round(g(1910)))),
    10: g(1506) >= 0.5 ? 1 : 0,
    11: g(1915) >= 0.5 ? 2 : g(1917) >= 0.5 ? 1 : 0,
    12: DEV_ARP_BEATS[Math.max(0, Math.min(6, Math.round(g(1916))))],
    13: g(1919) >= 0.5 ? 1 : 0,
    14: Math.round(Math.max(0, Math.min(1, g(1921))) * 10000),
    15: Math.round(Math.max(0, Math.min(1, g(1922, 0.5))) * 127),
    16: g(1920) >= 0.5 ? 1 : 0,
  };
  return v;
}
let _devArpPresets = null;
export function devArpPresets() {
  if (!_devArpPresets) _devArpPresets = SEQ_ARP_BANKS.flatMap((b) => b.slots.filter((x) => x && x.name).map((x) => ({ bank: b.name, name: x.name, values: devArpFromSlot(x.params) })));
  return _devArpPresets;
}

export function devFieldText(f, v) {
  if (f.sw) return v >= 0.5 ? 'ON' : 'OFF';
  if (f.names) return f.names[Math.round(v)] || String(Math.round(v));
  if (f.note) return devNoteName(Math.round(v));
  if (f.zero && Math.round(v) === 0) return f.zero;
  const n = f.int ? String(Math.round(v)) : Math.abs(v) >= 100 ? String(Math.round(v)) : (+v).toFixed(1);
  return (f.unit === 'st' && v > 0 ? '+' : '') + n + (f.unit ? ' ' + f.unit : '');
}

// Audio effect modules of a track chain: on switch and mix parameter per module index.
export const DEV_AFX = [
  { on: 270, mix: 273, quick: [272, 271] },
  { on: 275, mix: 276, quick: [277, 2076, 279] },
  { on: 280, mix: 281, quick: [282, 2082, 2084] },
  { on: 283, mix: 286, quick: [284, 285, 2094] },
  { on: 1440, mix: 1443, quick: [1441, 1442] },
  { on: 1445, mix: 1449, quick: [1446, 1447, 1448] },
  { on: 1450, mix: 1454, quick: [1451, 1452, 1453] },
  { on: 1455, mix: 1459, quick: [1456, 1457, 2112] },
  { on: 1460, mix: 2062, quick: [1461, 1462, 1465] },
  { on: 1470, mix: 0, quick: [1471, 1473, 1476] },
  { on: 1480, mix: 1483, quick: [1481, 1482] },
  { on: 2053, mix: 2132, quick: [2127, 2128, 2129] },
  { on: 2054, mix: 2144, quick: [2142, 2143, 2139] },
].map((d, m) => ({ ...d, m, bypass: 2000 + m, level: 2016 + m }));
export const DEV_AFX_TITLES = ['DISTORTION', 'HYPER / DIMENSION', 'MULTIBAND COMP', 'DELAY', 'CHORUS', 'FLANGER', 'PHASER', 'REVERB', 'COMPRESSOR', 'EQ', 'FREQ SHIFTER', 'FILTER', 'UTILITY'];
const DEV_AFX_SLOTS = 13;
const devOrderId = (i) => (i < 11 ? 1400 + i : 2048 + i - 11);
// Automation value kind of a parameter: 0 linear, 1 integer, 2 toggle, 3 gain in dB.
export function devAutoKind(m) {
  if (m.type === 'bool') return 2;
  if (m.type === 'int' || m.type === 'enum') return 1;
  if (m.unit === 'dB' && m.min <= -70) return 3;
  return 0;
}
export const devParamMeta = (id) => PARAM_META[id] || { id, name: 'Param ' + id, min: 0, max: 1, default: 0, unit: '', log: false, type: 'float' };

const DEV_PRESET_FILE = 'device-presets.json';
const _devModels = new WeakMap();
const _devText = (s) => new TextEncoder().encode(String(s || '').slice(0, 64));
const _devRead = (b) => (b ? new TextDecoder().decode(b) : '');

export function devApi(ctx) {
  const engine = ctx.engine;
  const lib = ctx.lib;
  const call = (fn, args, o) => engine.sessionCall(fn, args, o);
  const E = instEngine(call);
  if (!_devModels.has(engine)) _devModels.set(engine, { models: new Map(), presets: null, ids: null, names: null, ranged: new Set() });
  const store = _devModels.get(engine);
  const refresh = () => ctx.refresh && ctx.refresh();
  const say = (m) => ctx.toast && ctx.toast(m);
  const wake = () => {
    if (engine.ensureRunning) Promise.resolve(engine.ensureRunning()).catch(() => {});
  };
  const bpm = () => engine.getParam(1) || 120;
  const playTick = () => Math.max(0, (ctx.getPlayheadBeats ? ctx.getPlayheadBeats() : 0) * DAW_PPQN);
  const gridTick = () => Math.max(0, (ctx.getGridBeats ? ctx.getGridBeats() : 0) * DAW_PPQN);
  const snap = (tick) => {
    const g = gridTick();
    return g > 0 ? Math.round(tick / g) * g : tick;
  };

  // ---------- tracks ----------
  const kindName = (k) => {
    if (typeof k === 'string') {
      const s = k.toLowerCase();
      return s === 'synth' ? 'midi' : s;
    }
    return k === 2 ? 'audio' : k === 4 ? 'return' : k === 5 ? 'master' : 'midi';
  };
  const instName = (v, kind) => {
    if (kind !== 'midi') return null;
    if (v && typeof v === 'object') return v.type || 'none';
    if (typeof v === 'string') return INST_TYPES.includes(v) ? v : 'none';
    return INST_TYPES[v] || 'none';
  };
  const norm = (t) => {
    const kind = kindName(t.kind);
    return { index: t.index, kind, inst: instName(t.inst, kind), name: t.name || '', color: t.color, raw: t };
  };

  async function engineTracks() {
    const r = await call(DEV_FN.trackList, [], { readPcm: 16 });
    const out = [];
    if (!(r.value > 0) || !r.pcm) return out;
    for (let i = 0; i < r.value; i++) {
      const d = r.pcm.subarray(i * 16, i * 16 + 16);
      const kind = kindName(d[1]);
      out.push({ index: d[0], kind, inst: instName(d[2], kind), name: '', color: d[3], raw: null });
    }
    return out;
  }

  function tracks() {
    const list = ctx.tracks ? ctx.tracks() : null;
    return Array.isArray(list) ? list.map(norm) : [];
  }

  async function track(i) {
    let t = tracks().find((x) => x.index === i);
    if (!t) t = (await engineTracks()).find((x) => x.index === i) || null;
    if (!t) return null;
    if (t.kind === 'midi') {
      const k = (await call('session_track_instrument', [i])).value;
      if (k >= 0) t.inst = INST_TYPES[k] || 'none';
    }
    if (!t.name) t.name = _devRead((await call(DEV_FN.trackName, [i], { readText: true })).text);
    return t;
  }

  async function nameTrack(i, name) {
    if (!name) return;
    if (ctx.renameTrack) return ctx.renameTrack(i, name);
    const t = _devText(name);
    await call(DEV_FN.trackNameSet, [i, t.length], { text: t });
  }

  // New MIDI track holding `type`; a SYNTH request falls back to SAMPLER when no synth engine is free.
  async function newMidiTrack(type, name) {
    let r = await E.addMidiTrack(type);
    let got = type;
    if (r.value === -2 && type === 'synth') {
      got = 'sampler';
      r = await E.addMidiTrack(got);
    }
    if (r.value < 0) {
      say(INST_REASON[r.value] || 'No free track.');
      return null;
    }
    await nameTrack(r.value, name);
    store.models.delete(r.value);
    return { index: r.value, inst: got };
  }

  async function newAudioTrack(name) {
    const r = await E.addAudioTrack();
    if (r.value < 0) {
      say('No free track.');
      return null;
    }
    await nameTrack(r.value, name);
    return { index: r.value };
  }

  const selectTrack = (i) => {
    if (ctx.setSelTrack) ctx.setSelTrack(i);
    else E.select(i);
  };

  // ---------- instrument models (the editors' mirror of the engine state) ----------
  async function readSampler(i) {
    const s = instNewSampler();
    const keys = Object.keys(INST_SMP);
    const vals = await Promise.all(keys.map((k) => E.smpGet(i, k)));
    keys.forEach((k, n) => {
      if (Number.isFinite(vals[n])) s[k] = vals[n];
    });
    return s;
  }

  async function readKit(i) {
    const kit = instNew('drumkit').kit;
    const kget = async (f) => (await call('session_kit_get', [i, f])).value;
    for (const k of Object.keys(INST_KIT)) kit[k] = await kget(INST_KIT[k].id);
    kit.bank = Math.max(0, Math.min(7, Math.round(await kget(INST_KIT_BANK_FIELD)))) || 0;
    kit.sel = Math.max(0, Math.min(127, Math.round(await kget(INST_KIT_PAD_FIELD)))) || 0;
    for (const note of await E.padsUsed(i)) {
      const pad = instNewPad(note);
      const pget = async (f) => (await call('session_kit_pad_get', [i, note, f])).value;
      for (const k of Object.keys(INST_PAD)) pad[k] = await pget(INST_PAD[k].id);
      const col = await pget(8);
      if (col > 0) pad.color = '#' + Math.round(col).toString(16).padStart(6, '0');
      pad.name = _devRead((await call('session_kit_pad_name', [i, note], { readText: true })).text);
      const layers = Math.max(0, Math.min(4, Math.round(await pget(9))));
      for (let li = 0; li < layers; li++) {
        const sid = (await call('session_kit_layer_get', [i, note, li, 0])).value;
        const L = instNewLayer(sid >= 0 ? 'pool:' + sid : null, pad.name);
        for (const k of Object.keys(INST_LAYER)) L[k] = await E.layerGet(i, note, li, k);
        pad.layers.push(L);
      }
      kit.pads[note] = pad;
    }
    return kit;
  }

  function hostModel(i, type) {
    const h = ctx.instModel ? ctx.instModel(i) : null;
    if (h && h.type === type) return h;
    const raw = ctx.tracks ? (ctx.tracks() || []).find((t) => t.index === i) : null;
    const m = raw && (raw.model || (raw.inst && typeof raw.inst === 'object' ? raw.inst : null));
    return m && m.type === type ? m : null;
  }

  async function model(i, type) {
    const h = hostModel(i, type);
    if (h) return h;
    let m = store.models.get(i);
    if (m && m.type === type) return m;
    m = { type };
    if (type === 'sampler') m.sampler = await readSampler(i);
    if (type === 'drumkit') m.kit = await readKit(i);
    store.models.set(i, m);
    return m;
  }

  function setModel(i, m) {
    store.models.set(i, m);
    if (ctx.setInstModel) ctx.setInstModel(i, m);
    if (ctx.dirty) ctx.dirty();
  }

  // ---------- instruments ----------
  async function setInstrument(i, type) {
    const cur = INST_TYPES[(await call('session_track_instrument', [i])).value];
    if (cur === type) return true;
    const why = await E.available(i, type);
    if (why > 0) {
      say(INST_REASON[why] || 'That instrument is not available.');
      return false;
    }
    const r = await E.setInstrument(i, type);
    if (r.value < 1) {
      say(INST_REASON[r.value] || 'The instrument could not be changed.');
      return false;
    }
    store.models.delete(i);
    return true;
  }

  async function loadSamplerSample(i, ref, name) {
    if (!(await setInstrument(i, 'sampler'))) return false;
    const info = await lib.find(ref).catch(() => null);
    const smp = await lib.loadSample(ref).catch(() => null);
    if (!smp) {
      say('That sample could not be loaded.');
      return false;
    }
    const prev = hostModel(i, 'sampler') || store.models.get(i);
    const s = prev && prev.type === 'sampler' && prev.sampler.ref ? { ...prev.sampler, slices: [] } : instNewSampler();
    s.ref = ref;
    s.name = name;
    if (info && Number.isFinite(info.root) && info.root !== null) s.root = info.root;
    if (info && info.loop) s.loopOn = 1;
    await instApplySampler(E, i, s, lib.poolId, smp.chans[0].length);
    setModel(i, { type: 'sampler', sampler: s });
    return true;
  }

  async function loadKit(i, item) {
    if (!(await setInstrument(i, 'drumkit'))) return false;
    const names = new Map((await lib.list('sample')).map((x) => [x.ref, x.name]));
    const kit = instKitFromLibrary(item, names);
    for (let n = 0; n < 128; n++) await E.padClear(i, n);
    await instApplyKit(E, i, kit, lib.poolId);
    setModel(i, { type: 'drumkit', kit });
    return true;
  }

  async function selectedPad(i) {
    const v = (await call('session_kit_get', [i, INST_KIT_PAD_FIELD])).value;
    return Number.isFinite(v) && v >= 0 ? Math.round(v) : 36;
  }

  async function loadPadSample(i, pad, ref, name) {
    const id = await lib.poolId(ref).catch(() => -1);
    if (id < 0) {
      say('That sample could not be loaded.');
      return false;
    }
    await E.layerSample(i, pad, 0, id);
    await E.padName(i, pad, name);
    const m = await model(i, 'drumkit');
    const p = m.kit.pads[pad] || (m.kit.pads[pad] = instNewPad(pad));
    p.name = name;
    if (p.layers[0]) Object.assign(p.layers[0], { ref, name });
    else p.layers[0] = instNewLayer(ref, name);
    setModel(i, m);
    return true;
  }

  // Synth presets: { user?, index | name }.
  async function loadSynthPreset(i, p) {
    if (!(await setInstrument(i, 'synth'))) return false;
    if (i === 0) {
      if (p.user) return !!engine.loadUserPreset(p.name);
      engine.loadPreset(p.index);
      return true;
    }
    if (p.user) {
      const hit = engine.listUserPresets().find((x) => x.name === p.name);
      if (!hit) return false;
      const t = new TextEncoder().encode(hit.patch);
      return (await call('session_synth_import_patch', [i, t.length], { text: t })).value >= 1;
    }
    return (await call('session_synth_preset', [i, p.index])).value >= 1;
  }

  // Binds the synth pages to the synth of track `i` (0 = main synth); resolves to the bound track.
  async function setSynthTarget(i) {
    store.target = i;
    if (typeof engine.setEditTarget === 'function') return (await engine.setEditTarget(i)) ? i : 0;
    const ex = engine._shadowExports;
    if (!ex || typeof ex[DEV_FN.editTarget] !== 'function') return 0;
    if (engine._workletNode && engine._mode === 'worklet') {
      // The worklet owns the extra engines: it answers with a parameter sync of the bound synth.
      engine._workletNode.port.postMessage({ type: 'editTarget', track: i });
      ex[DEV_FN.editTarget](engine._shadowPtr, i);
      return i;
    }
    const ok = ex[DEV_FN.editTarget](engine._shadowPtr, i);
    if (engine._syncParamsFromShadow) engine._syncParamsFromShadow();
    if (engine._emit) engine._emit('refresh');
    return ok ? i : 0;
  }
  const synthTarget = () => (store.target == null ? 0 : store.target);

  // Synth page edits go through engine_set_param, which the automation cannot see: every parameter move of the
  // bound synth is reported as a touch of its envelope target, released shortly after the last move.
  if (!store.touchHook && typeof engine.on === 'function') {
    const held = new Map();
    store.touchHook = engine.on('param', (id, v) => {
      if (store.muteTouch || (id >= 1 && id < 10) || (id >= 1500 && id < 2000)) return;
      const tr = store.target == null ? 0 : store.target;
      call('session_auto_touch', [tr, 1, 0, id, v]);
      const key = tr + ':' + id;
      clearTimeout(held.get(key));
      held.set(key, setTimeout(() => {
        held.delete(key);
        call('session_auto_release', [tr, 1, 0, id]);
        autoRangeParam(tr, 1, id);
      }, 400));
    });
  }
  // Saves the synth of track `i` as a user sound (the patch export follows the edit target).
  async function saveSynthSound(i, name) {
    if (synthTarget() !== i) await setSynthTarget(i);
    return !!engine.saveUserPreset(name);
  }

  const synthParam = (i, id) => (i === 0 ? Promise.resolve(engine.getParam(id)) : call('session_synth_param_get', [i, id]).then((r) => r.value));
  const setSynthParam = (i, id, v) => (i === 0 ? engine.setParam(id, v, true) : call('session_synth_param_set', [i, id, v]));

  // ---------- clips ----------
  async function placeSample(i, ref, tick, loop) {
    const id = await lib.poolId(ref).catch(() => -1);
    if (id < 0) {
      say('That sample could not be loaded.');
      return -1;
    }
    const r = await call('session_place_loop', [i, id, tick, loop ? 1 : 0]);
    if (r.value < 0) say('The engine could not take this clip.');
    return r.value;
  }

  async function placeNotes(i, clip, tick, name) {
    const c = (await call('session_midi_clip_new', [clip.length, 0])).value;
    if (c < 0) return -1;
    const pcm = new Float32Array(clip.notes.length * 6);
    clip.notes.forEach((n, k) => pcm.set([n.start, n.len, n.pitch, n.vel, n.mute ? 1 : 0, n.chance == null ? 1 : n.chance], k * 6));
    await call('session_midi_clip_put', [c, clip.notes.length], { pcm });
    if (name) {
      const t = _devText(name);
      await call(DEV_FN.clipNameSet, [c, t.length], { text: t });
    }
    const p = (await call('session_place', [i, 0, c, tick, clip.length, 0, 0])).value;
    if (p < 0) call('session_clip_free', [0, c]);
    return p;
  }

  // Notes of factory clip `index` through the synth clip slot, which is put back afterwards.
  function factoryClipViaSlot(index) {
    const keep = [];
    for (let id = 1930; id <= 1999; id++) keep.push([id, engine.getParam(id)]);
    if (!engine.loadFactory('clip', index, 0)) return null;
    const clip = dawReadClipSlot(engine);
    keep.forEach(([id, v]) => engine.setParam(id, v, false));
    return clip;
  }

  async function placeFactoryClip(i, item, tick) {
    const r = await call(DEV_FN.factoryClipPlace, [item.index, 0, i, tick]);
    if (r.value >= 0) return r.value;
    const clip = factoryClipViaSlot(item.index);
    if (!clip) return -1;
    return placeNotes(i, clip, tick, item.name);
  }

  async function factoryClipIsDrum(item) {
    const r = await call(DEV_FN.factoryClipIsDrum, [item.index]);
    return r.value >= 0 ? r.value >= 1 : item.bank === 'Drums';
  }

  // ---------- audio effects (the track's rack) ----------
  const fxGet = (chain, id) => call('session_fx_get', [chain, id]).then((r) => r.value);
  const fxSet = (chain, id, v) => call('session_fx_set', [chain, id, v]);

  async function fxOrder(chain) {
    const slots = await Promise.all(Array.from({ length: DEV_AFX_SLOTS }, (_, s) => fxGet(chain, devOrderId(s))));
    const seen = new Set();
    const order = [];
    slots.forEach((v) => {
      const m = Math.round(v);
      if (m >= 0 && m < DEV_AFX_SLOTS && !seen.has(m)) {
        seen.add(m);
        order.push(m);
      }
    });
    for (let m = 0; m < DEV_AFX_SLOTS; m++) if (!seen.has(m)) order.push(m);
    return order;
  }

  async function fxWriteOrder(chain, order, old) {
    for (let s = 0; s < DEV_AFX_SLOTS; s++) if (!old || old[s] !== order[s]) await fxSet(chain, devOrderId(s), order[s]);
  }

  // Enabled modules in processing order: [{ m, bypassed }].
  async function fxList(chain) {
    const order = await fxOrder(chain);
    const on = await Promise.all(order.map((m) => fxGet(chain, DEV_AFX[m].on)));
    const byp = await Promise.all(order.map((m) => fxGet(chain, DEV_AFX[m].bypass)));
    return order.map((m, k) => ({ m, on: on[k] >= 0.5, bypassed: byp[k] >= 0.5 })).filter((x) => x.on);
  }

  // Turns module `m` on at position `at` among the enabled modules (default: last).
  async function fxAdd(chain, m, at = -1) {
    const order = await fxOrder(chain);
    const list = await fxList(chain);
    if (list.some((x) => x.m === m)) return false;
    const next = order.filter((x) => x !== m);
    const anchor = at >= 0 && at < list.length ? list[at].m : null;
    if (anchor != null) next.splice(next.indexOf(anchor), 0, m);
    else {
      const last = list.length ? next.indexOf(list[list.length - 1].m) + 1 : next.length;
      next.splice(last, 0, m);
    }
    await fxWriteOrder(chain, next, order);
    await fxSet(chain, DEV_AFX[m].bypass, 0);
    await fxSet(chain, DEV_AFX[m].on, 1);
    return true;
  }

  const fxRemove = (chain, m) => fxSet(chain, DEV_AFX[m].on, 0);
  const fxBypass = (chain, m, on) => fxSet(chain, DEV_AFX[m].bypass, on ? 1 : 0);

  // Moves module `m` one place left (-1) or right (+1) among the enabled modules.
  async function fxMove(chain, m, dir) {
    const order = await fxOrder(chain);
    const list = await fxList(chain);
    const k = list.findIndex((x) => x.m === m);
    const other = list[k + dir];
    if (k < 0 || !other) return false;
    const next = order.slice();
    const a = next.indexOf(m);
    const b = next.indexOf(other.m);
    next[a] = other.m;
    next[b] = m;
    await fxWriteOrder(chain, next, order);
    return true;
  }

  async function fxApplyValues(chain, values) {
    for (const id of Object.keys(values)) await fxSet(chain, Number(id), values[id]);
  }

  async function fxReadValues(chain, ids) {
    const out = {};
    const vals = await Promise.all(ids.map((id) => fxGet(chain, id)));
    ids.forEach((id, k) => (out[id] = vals[k]));
    return out;
  }

  const fxRackPreset = async (chain, index) => (await call(DEV_FN.fxRackPreset, [chain, index])).value >= 1;

  // ---------- MIDI effects ----------
  async function mfxList(i) {
    const r = await call(DEV_FN.mfxList, [i], { readPcm: 3 });
    const out = [];
    for (let s = 0; s < r.value && r.pcm; s++) out.push({ slot: s, kind: Math.round(r.pcm[s * 3]), on: r.pcm[s * 3 + 1] >= 0.5, active: r.pcm[s * 3 + 2] });
    return out;
  }
  const mfxAdd = (i, kind, at = -1) => call(DEV_FN.mfxAdd, [i, kind, at]).then((r) => r.value);
  const mfxRemove = (i, slot) => call(DEV_FN.mfxRemove, [i, slot]);
  const mfxMove = (i, from, to) => call(DEV_FN.mfxMove, [i, from, to]);
  const mfxCopy = (i, slot, at) => call(DEV_FN.mfxCopy, [i, slot, i, at]).then((r) => r.value);
  const mfxSetOn = (i, slot, on) => call(DEV_FN.mfxSetOn, [i, slot, on ? 1 : 0]);
  const mfxSet = (i, slot, field, v) => call(DEV_FN.mfxSet, [i, slot, field, v]);
  async function mfxValues(i, slot, kind) {
    const def = devMfxDef(kind);
    const out = {};
    if (!def) return out;
    const vals = await Promise.all(def.fields.map((f) => call(DEV_FN.mfxGet, [i, slot, f.id]).then((r) => r.value)));
    def.fields.forEach((f, k) => (out[f.id] = Number.isFinite(vals[k]) ? vals[k] : f.def));
    return out;
  }
  async function mfxApplyValues(i, slot, values) {
    for (const id of Object.keys(values)) await mfxSet(i, slot, Number(id), values[id]);
  }

  // ---------- device presets kept on the device ----------
  async function presets() {
    if (!store.presets) store.presets = await dawReadJson(DEV_PRESET_FILE, {}).then((v) => (v && typeof v === 'object' ? v : {}));
    if (!Array.isArray(store.presets.afx)) store.presets.afx = [];
    if (!Array.isArray(store.presets.mfx)) store.presets.mfx = [];
    return store.presets;
  }
  async function savePreset(group, rec) {
    const p = await presets();
    p[group] = p[group].filter((x) => !(x.name === rec.name && x.kind === rec.kind));
    p[group].unshift(rec);
    await dawWriteJson(DEV_PRESET_FILE, p);
  }
  async function removePreset(group, rec) {
    const p = await presets();
    p[group] = p[group].filter((x) => !(x.name === rec.name && x.kind === rec.kind));
    await dawWriteJson(DEV_PRESET_FILE, p);
  }

  // ---------- audition ----------
  async function auditionSample(ref, loop) {
    wake();
    if (lib.setPreviewSync && !!lib.previewSync !== !!loop) lib.setPreviewSync(!!loop);
    return lib.audition(ref);
  }
  const stopAudition = () => {
    lib.stopAudition();
    call(DEV_FN.clipPreview, [-1, 0]);
  };
  // Resolves to false when the engine has no clip preview.
  async function auditionFactoryClip(index, trackIndex) {
    wake();
    return (await call(DEV_FN.clipPreview, [index, trackIndex])).value >= 1;
  }
  const noteOn = (i, note, vel) => {
    wake();
    return E.audition(i, note, vel);
  };

  // ---------- automation touch, instrument helpers for the editors ----------
  // Controls whose setter the engine does not watch report each move (dev/slot/param as the automation targets).
  const autoTouch = (i, dev, slot, param, v) => call('session_auto_touch', [i, dev, slot, param, v]);
  const autoRelease = (i, dev, slot, param) => call('session_auto_release', [i, dev, slot, param]);
  // SYNTH (dev 1) and AUDIO FX (dev 4) lanes get their range from the UI once they exist.
  async function autoRange(i, dev, param, min, max, kind) {
    const lane = (await call('session_auto_lane', [i, dev, 0, param, 0])).value;
    if (!(lane >= 0) || store.ranged.has(lane)) return;
    store.ranged.add(lane);
    await call('session_auto_lane_range', [lane, min, max, kind]);
  }
  const autoRangeParam = (i, dev, id) => {
    const m = devParamMeta(id);
    return autoRange(i, dev, id, m.min, m.max, devAutoKind(m));
  };

  async function samplerToKit(i) {
    const r = await E.smpToKit(i);
    store.models.delete(i);
    refresh();
    return r.value >= 1;
  }
  async function samplerToClip(i) {
    const r = await E.smpToClip(i, snap(playTick()));
    refresh();
    return r.value >= 0;
  }
  async function saveKit(i, kit, name) {
    kit.name = name;
    const legacy = Array.from({ length: 16 }, (_, k) => {
      const p = kit.pads[36 + k];
      const l = p && p.layers[0];
      return l && l.ref ? { ref: l.ref, name: p.name || l.name, choke: p.choke } : null;
    });
    await lib.addKit(name, legacy, { kit: JSON.parse(JSON.stringify(kit)) });
    say('Kit "' + name + '" saved to the library.');
  }
  async function kitPads(i) {
    const used = await E.padsUsed(i);
    const names = await Promise.all(used.map((n) => call('session_kit_pad_name', [i, n], { readText: true }).then((r) => _devRead(r.text))));
    const sel = await selectedPad(i);
    const bank = Math.max(0, Math.min(7, Math.round((await call('session_kit_get', [i, INST_KIT_BANK_FIELD])).value) || 0));
    return { used: used.map((n, k) => ({ note: n, name: names[k] })), sel, bank };
  }
  async function padDuplicate(i, from) {
    const used = new Set(await E.padsUsed(i));
    if (!used.has(from)) return -1;
    for (let k = 1; k < 128; k++) {
      const to = (from + k) % 128;
      if (used.has(to)) continue;
      await E.padCopy(i, from, to);
      await E.kitSetRaw(i, INST_KIT_PAD_FIELD, to);
      await E.kitSetRaw(i, INST_KIT_BANK_FIELD, Math.floor(to / 16) % 8);
      store.models.delete(i);
      return to;
    }
    return -1;
  }
  const smpGet = (i, key) => E.smpGet(i, key);
  const kitGet = (i, key) => call('session_kit_get', [i, INST_KIT[key].id]).then((r) => r.value);
  const instCode = (i) => call('session_track_instrument', [i]).then((r) => INST_TYPES[r.value] || 'none');

  // ---------- POLY SYNTH and SIMPLE SAMPLER (engine kinds 4 and 5): fields read from the engine ----------
  const _scCode = { poly: 4, simple: 5 };
  async function scinstFields(type) {
    const k = _scCode[type];
    if (!k) return [];
    if (!store.scFields) store.scFields = {};
    if (store.scFields[type]) return store.scFields[type];
    const n = (await call('session_scinst_param_count', [k])).value;
    const out = [];
    for (let id = 0; id < n; id++) {
      const r = await call('session_scinst_param_info', [k, id], { readText: true, readPcm: 6 });
      const d = r.pcm ? Array.from(r.pcm.subarray(0, 6)) : [0, 1, 0, 0, 0, 0];
      const unit = _devRead((await call('session_scinst_param_unit', [k, id], { readText: true })).text);
      const names = [];
      for (let c = 0; c < d[5]; c++) names.push(_devRead((await call('session_scinst_param_choice', [k, id, c], { readText: true })).text));
      out.push({ id, label: _devRead(r.text), min: d[0], max: d[1], def: d[2], kind: d[3], log: d[4] >= 0.5, unit, names: names.length ? names : null, sw: d[3] === 2, int: d[3] === 1, note: unit === 'note' });
    }
    store.scFields[type] = out;
    return out;
  }
  const scinstGet = (i, type, id) => call(type === 'poly' ? 'session_poly_get' : 'session_simple_get', [i, id]).then((r) => r.value);
  const scinstSet = (i, type, id, v) => call(type === 'poly' ? 'session_poly_set' : 'session_simple_set', [i, id, v]).then((r) => r.value);
  async function loadSimpleSample(i, ref, name) {
    if (!(await setInstrument(i, 'simple'))) return false;
    const id = await lib.poolId(ref).catch(() => -1);
    if (id < 0) {
      say('That sample could not be loaded.');
      return false;
    }
    await call('session_simple_sample', [i, id]);
    store.scNames = store.scNames || new Map();
    store.scNames.set(i, name || '');
    return true;
  }
  const simpleSampleName = (i) => (store.scNames && store.scNames.get(i)) || '';

  // ---------- loading rules ----------
  // `target`: { type: 'track' | 'lane' | 'pad' | 'chain' | 'empty', track, beats, pad, swap }. Resolves to { ok, track, msg }.
  async function load(item, target) {
    const sel = ctx.getSelTrack ? ctx.getSelTrack() : -1;
    const tg = target || { type: sel >= 0 ? 'track' : 'empty', track: sel };
    const t = tg.type !== 'empty' && tg.track != null && tg.track >= 0 ? await track(tg.track) : null;
    const tick = tg.beats != null && Number.isFinite(tg.beats) ? snap(Math.max(0, tg.beats * DAW_PPQN)) : snap(playTick());
    const midi = !!t && t.kind === 'midi';
    const done = (trk, msg) => {
      if (trk != null && trk >= 0) selectTrack(trk);
      refresh();
      if (msg) say(msg);
      return { ok: true, track: trk, msg };
    };
    const fail = (msg) => {
      if (msg) say(msg);
      refresh();
      return { ok: false, msg };
    };
    // A MIDI track for an instrument: the target when it is one, else a new track.
    const midiTrack = async (type, name) => {
      if (midi) return { index: t.index, made: false };
      const n = await newMidiTrack(type, name);
      return n ? { index: n.index, made: true, inst: n.inst } : null;
    };

    switch (item.type) {
      case 'inst': {
        const d = await midiTrack(item.inst, DEV_INST_TITLE[item.inst]);
        if (!d) return fail();
        if (!d.made && !(await setInstrument(d.index, item.inst))) return fail();
        return done(d.index, DEV_INST_TITLE[item.inst] + (d.made ? ' on a new track.' : ' loaded.'));
      }
      case 'preset': {
        const d = await midiTrack('synth', item.name);
        if (!d) return fail();
        if (d.made && d.inst !== 'synth') return done(d.index, 'All synth engines are in use.');
        if (!(await loadSynthPreset(d.index, item))) return fail('That sound could not be loaded.');
        return done(d.index, item.name + ' loaded.');
      }
      case 'kit': {
        const d = await midiTrack('drumkit', item.name);
        if (!d) return fail();
        say('Loading ' + item.name + '…');
        if (!(await loadKit(d.index, item))) return fail();
        return done(d.index, item.name + ' loaded.');
      }
      case 'hit':
      case 'sample': {
        const loop = !!item.loop;
        if (midi && t.inst === 'drumkit' && (item.type === 'hit' || tg.type === 'pad')) {
          const pad = tg.pad != null && tg.pad >= 0 ? tg.pad : await selectedPad(t.index);
          if (!(await loadPadSample(t.index, pad, item.ref, item.name))) return fail();
          return done(t.index, item.name + ' on pad ' + devNoteName(pad) + '.');
        }
        if (midi && t.inst === 'simple') {
          if (!(await loadSimpleSample(t.index, item.ref, item.name))) return fail();
          return done(t.index, item.name + ' in the SIMPLE SAMPLER.');
        }
        if (item.type === 'hit' || midi) {
          const d = item.type === 'hit' ? await newMidiTrack('sampler', item.name) : { index: t.index };
          if (!d) return fail();
          if (!(await loadSamplerSample(d.index, item.ref, item.name))) return fail();
          return done(d.index, item.name + ' in a SAMPLER.');
        }
        let a = t && t.kind === 'audio' ? t.index : -1;
        if (a < 0) {
          const n = await newAudioTrack(item.name);
          if (!n) return fail();
          a = n.index;
        }
        if ((await placeSample(a, item.ref, tick, loop)) < 0) return fail();
        return done(a, item.name + ' placed.');
      }
      case 'clip':
      case 'midi': {
        let i = midi ? t.index : -1;
        if (i < 0) {
          const drum = item.type === 'clip' && (await factoryClipIsDrum(item));
          const n = await newMidiTrack(drum ? 'drumkit' : 'synth', item.name);
          if (!n) return fail();
          i = n.index;
          if (drum) await loadKit(i, { ...DAW_FACTORY_KITS[0], ref: DAW_FACTORY_KITS[0].id });
        }
        let p = -1;
        if (item.type === 'clip') p = await placeFactoryClip(i, item, tick);
        else {
          const m = await lib.loadMidi(item.ref);
          if (!m) return fail('That clip could not be read.');
          p = await placeNotes(i, m, tick, item.name);
        }
        if (p < 0) return fail('The engine could not take this clip.');
        return { ...done(i, item.name + ' placed.'), placement: p };
      }
      case 'afx':
      case 'afxpreset':
      case 'rack': {
        if (!t) return fail('Select a track for the effect.');
        const chain = t.index;
        if (item.type === 'rack') {
          if (!(await fxRackPreset(chain, item.index))) return fail('Rack presets cannot be loaded on a track yet.');
          return done(chain, item.name + ' loaded.');
        }
        const sw = tg.swap && tg.swap.group === 'afx' ? tg.swap : null;
        let at = -1;
        if (sw && sw.m !== item.m) {
          at = (await fxList(chain)).findIndex((x) => x.m === sw.m);
          await fxRemove(chain, sw.m);
        }
        const added = await fxAdd(chain, item.m, at);
        if (item.values) await fxApplyValues(chain, item.values);
        if (!added && !item.values) return fail(DEV_AFX_TITLES[item.m] + ' is already in the chain: each effect exists once per track.');
        return done(chain, item.name + ' loaded.');
      }
      case 'mfx': {
        if (!midi) return fail('MIDI effects load on MIDI tracks.');
        const sw = tg.swap && tg.swap.group === 'mfx' ? tg.swap : null;
        if (sw) await mfxRemove(t.index, sw.slot);
        const slot = await mfxAdd(t.index, item.kind, sw ? sw.slot : -1);
        if (slot < 0) return fail('The MIDI effect chain is full.');
        if (item.values) await mfxApplyValues(t.index, slot, item.values);
        return done(t.index, item.name + ' loaded.');
      }
      default:
        return fail();
    }
  }

  // ---------- browser content ----------
  function synthPresets() {
    const out = PRESET_NAMES.map((name, index) => ({ type: 'preset', name, index, group: PRESET_CATEGORIES[index] || 'Other', meta: PRESET_CATEGORIES[index] || '' }));
    return out;
  }
  const userSynthPresets = () => engine.listUserPresets().map((p) => ({ type: 'preset', user: true, name: p.name, group: 'User', meta: 'User sound' }));

  async function samples() {
    return (await lib.list('sample')).map((s) => {
      const loop = !!s.loop || s.bpm > 0;
      const bits = [...(s.tags || [])];
      if (s.seconds) bits.push(s.seconds.toFixed(2) + ' s');
      if (s.bpm) bits.push(s.bpm + ' BPM');
      return { type: 'sample', ref: s.ref, name: s.name, loop, user: !s.factory, group: loop ? 'Loops' : 'One-shots', tags: s.tags || [], meta: bits.join(' · ') };
    });
  }

  async function kits() {
    return (await lib.list('kit')).map((k) => ({ ...k, type: 'kit', ref: k.ref, user: !k.factory, group: 'Kits', meta: (k.tags || []).join(' · ') + ' kit' }));
  }

  function factoryClips() {
    if (!store.clips || !store.clips.length) {
      store.clips = engine.factoryList('clip').map((c) => ({
        type: 'clip',
        index: c.index,
        name: c.name,
        bank: c.bank || 'Clips',
        group: c.category,
        tags: [c.bank, c.category, c.key, c.tags].filter(Boolean),
        meta: [c.bank, c.category, c.key, c.len16 / 16 + (c.len16 > 16 ? ' bars' : ' bar'), c.bpm ? c.bpm + ' BPM' : ''].filter(Boolean).join(' · '),
      }));
    }
    return store.clips;
  }

  async function userClips() {
    return (await lib.list('midi')).map((m) => ({ type: 'midi', ref: m.ref, name: m.name, user: true, bank: 'User', group: 'User', tags: m.tags || [], meta: ['User', m.bars ? m.bars + ' bars' : '', m.notes ? m.notes + ' notes' : ''].filter(Boolean).join(' · ') }));
  }

  async function audioFx(modulePresets) {
    const out = DEV_AFX.map((d) => ({ type: 'afx', m: d.m, name: DEV_AFX_TITLES[d.m], group: 'Effects', meta: 'Audio effect' }));
    Object.keys(modulePresets || {}).forEach((m) =>
      modulePresets[m].forEach((p) => out.push({ type: 'afxpreset', m: Number(m), name: p.name, values: p.v, group: DEV_AFX_TITLES[m], meta: DEV_AFX_TITLES[m] + ' preset' }))
    );
    (await presets()).afx.forEach((p) => out.push({ type: 'afxpreset', m: p.kind, name: p.name, values: p.v, user: true, saved: p, group: DEV_AFX_TITLES[p.kind], meta: DEV_AFX_TITLES[p.kind] + ' · saved' }));
    engine.listFactoryPresets(0).forEach((p) => out.push({ type: 'rack', index: p.index, name: p.name, group: 'Racks', meta: 'Rack · ' + p.category }));
    return out;
  }

  async function midiFx() {
    const out = DEV_MFX.map((d) => ({ type: 'mfx', kind: d.kind, name: d.name, group: 'Effects', meta: 'MIDI effect' }));
    devArpPresets().forEach((p) => out.push({ type: 'mfx', kind: 1, name: p.name, values: p.values, group: 'ARP ' + p.bank, meta: 'ARP · ' + p.bank }));
    (await presets()).mfx.forEach((p) => {
      const d = devMfxDef(p.kind);
      if (d) out.push({ type: 'mfx', kind: p.kind, name: p.name, values: p.v, user: true, saved: p, group: d.name, meta: d.name + ' · saved' });
    });
    return out;
  }

  return {
    E,
    call,
    lib,
    engine,
    bpm,
    wake,
    tracks,
    track,
    newMidiTrack,
    newAudioTrack,
    selectTrack,
    model,
    setModel,
    setInstrument,
    loadKit,
    loadSamplerSample,
    loadPadSample,
    loadSynthPreset,
    selectedPad,
    setSynthTarget,
    autoTouch,
    autoRelease,
    autoRange,
    autoRangeParam,
    samplerToKit,
    samplerToClip,
    saveKit,
    kitPads,
    padDuplicate,
    smpGet,
    kitGet,
    instCode,
    scinstFields,
    scinstGet,
    scinstSet,
    loadSimpleSample,
    simpleSampleName,
    synthTarget,
    saveSynthSound,
    synthParam,
    setSynthParam,
    placeSample,
    placeNotes,
    placeFactoryClip,
    fxGet,
    fxSet,
    fxList,
    fxAdd,
    fxRemove,
    fxBypass,
    fxMove,
    fxApplyValues,
    fxReadValues,
    mfxList,
    mfxAdd,
    mfxRemove,
    mfxMove,
    mfxCopy,
    mfxSetOn,
    mfxSet,
    mfxValues,
    mfxApplyValues,
    presets,
    savePreset,
    removePreset,
    auditionSample,
    auditionFactoryClip,
    stopAudition,
    noteOn,
    load,
    synthPresets,
    userSynthPresets,
    samples,
    kits,
    factoryClips,
    userClips,
    audioFx,
    midiFx,
    importFile: (f) => lib.importFile(f),
    removeUser: (ref) => lib.remove(ref),
    renameUser: (ref, name) => lib.update(ref, { name }),
    kitState: (i) => E.state(i),
    padNote: (i, pad, vel) => {
      wake();
      return E.padNote(i, pad, vel);
    },
    selectPad: (i, pad) => E.kitSetRaw(i, INST_KIT_PAD_FIELD, pad),
    kitSet: (i, key, v) => E.kitSet(i, key, v),
    smpSet: (i, key, v) => E.smpSet(i, key, v),
    fxModuleName: (m) => FX_MODULE_NAMES[m] || DEV_AFX_TITLES[m],
  };
}
