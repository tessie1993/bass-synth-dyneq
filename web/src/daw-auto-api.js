// Engine adapter of the automation lanes: every engine call of the automation UI lives here.
// Targets are (track, dev, slot, param); envelope times are beats, values normalised 0..1.
import { PARAM_META, formatParamValue } from './params.js';
import { DEV_AFX_TITLES, devMfxDef, devNoteName, devParamMeta } from './daw-dev-api.js';

export const AUTO_API_READY = true;

// One tick at 960 per quarter: the gap between the two points of a vertical jump.
export const AUTO_EPS = 1 / 960;

// Engine export names used by this adapter.
export const AUTO_FN = {
  devices: 'session_auto_devices',
  params: 'session_auto_params',
  paramName: 'session_auto_param_name',
  lanes: 'session_auto_lanes',
  laneState: 'session_auto_lane_state',
  value: 'session_auto_value',
  lane: 'session_auto_lane',
  laneRange: 'session_auto_lane_range',
  laneRemove: 'session_auto_lane_remove',
  points: 'session_auto_points',
  pointsSet: 'session_auto_points_set',
  pointAdd: 'session_auto_point_add',
  pointMove: 'session_auto_point_move',
  pointCurve: 'session_auto_point_curve',
  pointRemove: 'session_auto_point_remove',
  edit: 'session_auto_edit',
  shape: 'session_auto_shape',
  set: 'session_auto_set',
  get: 'session_auto_get',
  reenable: 'session_auto_reenable',
  touch: 'session_auto_touch',
  release: 'session_auto_release',
  ids: 'session_ids',
  undoGroup: 'session_undo_group',
};

// Device ids of a target.
export const AUTO_DEV = { MIXER: 0, SYNTH: 1, SAMPLER: 2, KIT: 3, FX: 4, MFX: 5, SONG: 6, POLY: 7, SIMPLE: 8 };
// Value kinds.
export const AUTO_KIND = { LINEAR: 0, INT: 1, TOGGLE: 2, DB: 3 };
// Range operations of `session_auto_edit`.
export const AUTO_OP = { DELETE: 0, COPY: 1, CUT: 2, PASTE: 3, DUPLICATE: 4, MOVE: 5, LEVEL: 6, SCALE: 7, INSERT_TIME: 8, DELETE_TIME: 9, DUPLICATE_TIME: 10, THIN: 11 };

// Segment shape: x 0..1 across the segment, c -1..1 (c > 0 moves early, c < 0 late).
export function autoCurve(x, c) {
  if (!(x > 0)) return 0;
  if (x >= 1) return 1;
  if (!c) return x;
  return Math.pow(x, Math.pow(2, -3 * c));
}

export const autoKey = (t) => (t ? `${t.track}:${t.dev}:${t.slot | 0}:${t.param}` : '');

// Targets of controls, for `autoBadge` and `autoTouch`.
// MIXER param: 0 volume, 1 pan, 2 mute, 3 send A, 4 send B.
export const autoTargetStrip = (track, param) => ({ track, dev: 0, slot: 0, param });
export const autoTargetSynth = (track, id) => ({ track, dev: 1, slot: 0, param: id });
export const autoTargetSampler = (track, field) => ({ track, dev: 2, slot: 0, param: field });
export const autoTargetKit = (track, field) => ({ track, dev: 3, slot: 0, param: field });
export const autoTargetPad = (track, pad, field) => ({ track, dev: 3, slot: 1 + pad, param: field });
export const autoTargetLayer = (track, pad, layer, field) => ({ track, dev: 3, slot: 1000 + pad * 4 + layer, param: field });
export const autoTargetFx = (track, id) => ({ track, dev: 4, slot: 0, param: id });
export const autoTargetMfx = (track, slot, field) => ({ track, dev: 5, slot, param: field });
export const autoTargetTempo = (masterId) => ({ track: masterId, dev: 6, slot: 0, param: 0 });

// ---- static tables ----

const AU_MIXER = [
  { param: 0, name: 'VOLUME', min: -70, max: 12, def: 0, kind: 3 },
  { param: 1, name: 'PAN', min: -1, max: 1, def: 0, kind: 0 },
  { param: 2, name: 'MUTE', min: 0, max: 1, def: 0, kind: 2 },
  { param: 3, name: 'SEND A', min: -70, max: 12, def: -70, kind: 3 },
  { param: 4, name: 'SEND B', min: -70, max: 12, def: -70, kind: 3 },
];
const AU_SONG = [{ param: 0, name: 'TEMPO', min: 40, max: 240, def: 120, kind: 0 }];

// Parameter ids of each AUDIO FX module of a track rack (module index order of DEV_AFX_TITLES).
const AU_FX_IDS = [
  [273, 271, 2070, 2071, 2072, 2073, 2161, 272, 274],
  [2076, 2077, 277, 2078, 276, 278, 279],
  [281, 282, 2080, 2081, 2082, 2083, 2084],
  [286, 2086, 2091, 2087, 284, 2092, 2088, 2090, 2093, 2089, 285, 2094, 2095],
  [1443, 2152, 1441, 2153, 2158, 2098, 2099, 1442, 2100, 2101],
  [1449, 2154, 1446, 2155, 2159, 1447, 1448, 2104],
  [1454, 2156, 1451, 2157, 2160, 2106, 1452, 2107, 1453, 2108],
  [1459, 2110, 2111, 1456, 2150, 2112, 2151, 1457, 1458],
  [2062, 1461, 1462, 1463, 1464, 1465, 2163],
  [2116, 1472, 2117, 1471, 1474, 1475, 1473, 2118, 1477, 2119, 1476],
  [1483, 1481, 1482],
  [2132, 2126, 2127, 2128, 2129, 2130, 2162],
  [2144, 2136, 2137, 2138, 2139, 2140, 2141, 2142, 2143],
].map((ids, m) => ids.concat([2016 + m, 2000 + m]));
const AU_FX_GROUP = new Map();
AU_FX_IDS.forEach((ids, m) => ids.forEach((id) => { if (!AU_FX_GROUP.has(id)) AU_FX_GROUP.set(id, m); }));

// SYNTH parameters: every documented engine param except the track's FX rack, tempo and output gain.
const auIsFxId = (id) => (id >= 270 && id <= 289) || (id >= 1400 && id <= 1499) || (id >= 2000 && id <= 2199);
let auSynthList = null;
function auSynthParams() {
  if (auSynthList) return auSynthList;
  auSynthList = Object.keys(PARAM_META)
    .map(Number)
    .filter((id) => id > 1 && !auIsFxId(id))
    .sort((a, b) => a - b);
  return auSynthList;
}

const auMetaKind = (m) => (m.type === 'bool' ? 2 : m.type === 'int' || m.type === 'enum' ? 1 : 0);

// Chooser group of a synth parameter: "OSC A", "ENV 2", "Filter 1", ... or the first word.
function auSynthGroup(name) {
  const m = /^(\S+ (?:\d+|[A-C]))\b/.exec(name);
  if (m) return m[1].toUpperCase();
  return (name.split(' ')[0] || 'SYNTH').toUpperCase();
}

const auDec = typeof TextDecoder === 'function' ? new TextDecoder() : null;
const auText = (r) => (r && r.text && auDec ? auDec.decode(r.text) : '');

function auDevName(dev, slot, sub) {
  if (dev === 0) return 'MIXER';
  if (dev === 1) return 'SYNTH';
  if (dev === 2) return 'SAMPLER';
  if (dev === 3) {
    if (slot === 0) return 'DRUM KIT';
    if (slot >= 1000) {
      const pad = Math.floor((slot - 1000) / 4);
      return `PAD ${devNoteName(pad)} L${((slot - 1000) % 4) + 1}`;
    }
    return 'PAD ' + devNoteName(slot - 1);
  }
  if (dev === 4) return 'AUDIO FX';
  if (dev === 5) {
    const d = devMfxDef(sub);
    return (d ? d.name : 'MIDI FX') + ` ${slot + 1}`;
  }
  if (dev === 6) return 'SONG';
  if (dev === 7) return 'POLY SYNTH';
  if (dev === 8) return 'SIMPLE SAMPLER';
  return 'DEVICE';
}

// Value text of a normalised value.
function auFormatter(t) {
  const real = (v) => {
    const x = t.min + (t.max - t.min) * v;
    return t.kind === 1 || t.kind === 2 ? Math.round(x) : x;
  };
  return (v) => {
    if (!Number.isFinite(v)) return '--';
    const x = real(v);
    if (t.kind === 2) return x >= 0.5 ? 'ON' : 'OFF';
    if (t.kind === 3) return x <= -69.95 ? '-inf dB' : `${x >= 0 ? '+' : ''}${x.toFixed(1)} dB`;
    if (t.dev === 0 && t.param === 1) return Math.abs(x) < 0.005 ? 'C' : `${x < 0 ? 'L' : 'R'} ${Math.round(Math.abs(x) * 100)}`;
    if (t.dev === 6) return `${x.toFixed(1)} BPM`;
    if (t.dev === 1 || t.dev === 4) return formatParamValue(t.param, x);
    if (t.field) {
      const f = t.field;
      if (f.names) return f.names[Math.round(x)] || String(Math.round(x));
      if (f.note) return devNoteName(Math.round(x));
      if (f.zero && Math.round(x) === 0) return f.zero;
      const n = f.int ? String(Math.round(x)) : Math.abs(x) >= 100 ? String(Math.round(x)) : x.toFixed(1);
      return n + (f.unit ? ' ' + f.unit : '');
    }
    if (t.kind === 1) return String(x);
    if (t.min === 0 && t.max === 1) return Math.round(x * 100) + '%';
    return Math.abs(x) >= 100 ? String(Math.round(x)) : x.toFixed(2);
  };
}

function auTarget(track, dev, slot, sub, devName, o) {
  const t = {
    track, dev, slot, param: o.param, sub,
    devKey: `${dev}:${slot}`,
    devName,
    name: o.name || `PARAM ${o.param}`,
    group: o.group || '',
    min: o.min, max: o.max, def: o.def,
    kind: o.kind | 0,
    lane: o.lane == null ? -1 : o.lane,
    has: !!o.has,
    over: !!o.over,
    value: Number.isFinite(o.value) ? o.value : o.max > o.min ? (o.def - o.min) / (o.max - o.min) : 0.5,
    field: o.field || null,
  };
  t.key = autoKey(t);
  t.stepped = t.kind === 1 || t.kind === 2;
  t.steps = t.kind === 2 ? 2 : t.kind === 1 ? Math.max(2, Math.round(t.max - t.min) + 1) : 0;
  t.fmt = auFormatter(t);
  return t;
}

// Engine name cache: names depend on the device type, not on the track.
const auNames = new Map();

export function autoApi(engine) {
  const call = (fn, args = [], opts = {}) =>
    Promise.resolve(engine && engine.sessionCall ? engine.sessionCall(fn, args, opts) : { value: -1, pcm: null }).catch(() => ({ value: -1, pcm: null }));
  const val = (fn, args, opts) => call(fn, args, opts).then((r) => (r ? r.value : -1));
  const recs = (fn, args, n) => call(fn, args, { readPcm: n }).then((r) => {
    const out = [];
    const p = r && r.pcm;
    const count = r && r.value > 0 && p ? Math.min(r.value, Math.floor(p.length / n)) : 0;
    for (let i = 0; i < count; i++) out.push(p.subarray(i * n, i * n + n));
    return out;
  });

  async function group(fn) {
    await call(AUTO_FN.undoGroup, [1]);
    try { return await fn(); } finally { await call(AUTO_FN.undoGroup, [0]); }
  }

  async function paramName(track, dev, slot, sub, param) {
    const cls = dev === 3 ? (slot === 0 ? 'k' : slot >= 1000 ? 'l' : 'p') : dev === 5 ? `m${sub}` : '';
    const k = `${dev}:${cls}:${param}`;
    if (auNames.has(k)) return auNames.get(k);
    const r = await call(AUTO_FN.paramName, [track, dev, slot, param], { readText: true });
    const name = (auText(r) || '').toUpperCase();
    if (name) auNames.set(k, name);
    return name;
  }

  // Engine records of a device: Map param -> { min, max, def, kind, lane, over, value }.
  async function engineParams(track, dev, slot) {
    const list = await recs(AUTO_FN.params, [track, dev, slot], 8);
    const m = new Map();
    list.forEach((r) => m.set(Math.round(r[0]), { min: r[1], max: r[2], def: r[3], kind: Math.round(r[4]), lane: Math.round(r[5]), over: r[6] >= 0.5, value: r[7] }));
    return m;
  }

  async function lanesOf(track) {
    const list = await recs(AUTO_FN.lanes, [track], 10);
    return list.map((r) => ({
      lane: Math.round(r[0]), track: Math.round(r[1]), dev: Math.round(r[2]), slot: Math.round(r[3]), param: Math.round(r[4]),
      count: Math.round(r[5]), over: r[6] >= 0.5, kind: Math.round(r[7]), value: r[8], min: r[9],
    }));
  }

  async function deviceTargets(track, dev, slot, sub) {
    const name = auDevName(dev, slot, sub);
    const eng = await engineParams(track, dev, slot);
    const mk = (o) => {
      const e = eng.get(o.param);
      const merged = e
        ? { ...o, lane: e.lane, over: e.over, has: e.lane >= 0, value: e.value }
        : o;
      if (e && dev !== 1 && dev !== 4) { merged.min = e.min; merged.max = e.max; merged.def = e.def; merged.kind = e.kind; }
      return auTarget(track, dev, slot, sub, name, merged);
    };
    if (dev === 0) return AU_MIXER.filter((p) => eng.size === 0 || eng.has(p.param)).map((p) => mk({ ...p, group: '' }));
    if (dev === 6) return AU_SONG.map((p) => mk(p));
    if (dev === 1) {
      return auSynthParams().map((id) => {
        const m = PARAM_META[id];
        return mk({ param: id, name: m.name.toUpperCase(), group: auSynthGroup(m.name), min: m.min, max: m.max, def: m.default, kind: auMetaKind(m) });
      });
    }
    if (dev === 4) {
      const out = [];
      AU_FX_IDS.forEach((ids, mod) => ids.forEach((id) => {
        if (AU_FX_GROUP.get(id) !== mod) return;
        const m = devParamMeta(id);
        out.push(mk({ param: id, name: String(m.name).toUpperCase(), group: DEV_AFX_TITLES[mod], min: m.min, max: m.max, def: m.default, kind: auMetaKind(m) }));
      }));
      // Lanes on FX ids outside the table stay reachable.
      eng.forEach((e, id) => {
        if (AU_FX_GROUP.has(id)) return;
        const m = devParamMeta(id);
        out.push(mk({ param: id, name: String(m.name).toUpperCase(), group: 'OTHER', min: m.min, max: m.max, def: m.default, kind: auMetaKind(m) }));
      });
      return out;
    }
    // SAMPLER, DRUM KIT, MIDI FX: the engine lists the automatable fields with their ranges.
    const def = dev === 5 ? devMfxDef(sub) : null;
    const out = [];
    for (const [param, e] of eng) {
      const field = def ? def.fields.find((f) => f.id === param) : null;
      let pn = await paramName(track, dev, slot, sub, param);
      if (!pn && field) pn = field.label;
      out.push(mk({ param, name: pn || `PARAM ${param}`, min: e.min, max: e.max, def: e.def, kind: e.kind, field }));
    }
    return out;
  }

  const laneOf = (t, create) => val(AUTO_FN.lane, [t.track, t.dev, t.slot | 0, t.param, create ? 1 : 0]);

  const api = {
    // Every automatable target of a track, devices in chain order; params owning a lane first per device.
    async targets(track) {
      const devs = await recs(AUTO_FN.devices, [track], 4);
      const out = [];
      for (const d of devs) {
        const list = await deviceTargets(track, Math.round(d[0]), Math.round(d[1]), Math.round(d[2]));
        const own = list.filter((t) => t.has);
        const rest = list.filter((t) => !t.has);
        out.push(...own, ...rest);
      }
      return out;
    },

    // Breakpoints of a target's lane as [{ t, v, c }].
    async points(t) {
      const lane = await laneOf(t, false);
      if (!(lane >= 0)) return [];
      t.lane = lane;
      const list = await recs(AUTO_FN.points, [lane], 3);
      return list.map((r) => ({ t: r[0], v: r[1], c: r[2] || 0 }));
    },

    // Replaces the whole envelope (one undo step; creates the lane when needed).
    write(t, pts) {
      return group(async () => {
        let lane = await laneOf(t, false);
        if (!(lane >= 0)) lane = await laneOf(t, true);
        if (!(lane >= 0)) return -1;
        t.lane = lane;
        if (t.dev === 1 || t.dev === 4) await call(AUTO_FN.laneRange, [lane, t.min, t.max, t.kind]);
        const buf = new Float32Array(pts.length * 3);
        pts.forEach((p, i) => { buf[i * 3] = p.t; buf[i * 3 + 1] = p.v; buf[i * 3 + 2] = p.c || 0; });
        return val(AUTO_FN.pointsSet, [lane, pts.length], { pcm: buf });
      });
    },

    // CLEAR ENVELOPE: removes the lane; the target keeps its current value.
    async clear(t) {
      const lane = await laneOf(t, false);
      if (!(lane >= 0)) return 0;
      t.lane = -1;
      return val(AUTO_FN.laneRemove, [lane]);
    },

    // BACK TO ARRANGEMENT for one target, or for every lane when t is null.
    async reenable(t) {
      if (!t) return val(AUTO_FN.reenable, [-1]);
      const lane = await laneOf(t, false);
      return lane >= 0 ? val(AUTO_FN.reenable, [lane]) : 0;
    },

    revision: () => val(AUTO_FN.get, [4]),
    anyOverridden: () => val(AUTO_FN.get, [2]).then((v) => v >= 0.5),

    // Map key -> { has, over, lane } of the lanes of one track (badges).
    async states(track) {
      const m = new Map();
      (await lanesOf(track)).forEach((l) => m.set(autoKey(l), { has: l.count > 0, over: l.over, lane: l.lane }));
      return m;
    },

    lanes: lanesOf,
    value: (lane, beat) => val(AUTO_FN.value, [lane, beat]),
    laneState: (lane, field) => val(AUTO_FN.laneState, [lane, field]),
    pointAdd: (lane, beat, v, c) => val(AUTO_FN.pointAdd, [lane, beat, v, c || 0]),
    pointMove: (lane, i, beat, v) => val(AUTO_FN.pointMove, [lane, i, beat, v]),
    pointCurve: (lane, i, c) => val(AUTO_FN.pointCurve, [lane, i, c]),
    pointRemove: (lane, i) => val(AUTO_FN.pointRemove, [lane, i]),

    // Range command on a lane (target >= 0) or on every lane of a track (target = -(track + 1)).
    edit: (target, op, b0, b1, a = 0, b = 0) => val(AUTO_FN.edit, [target, op, b0, b1, a, b]),
    shape: (target, b0, b1, shape, cycles, lo, hi) => val(AUTO_FN.shape, [target, b0, b1, shape, cycles, lo, hi]),

    // field 0 automation arm, 1 locked to clips.
    set: (field, v) => val(AUTO_FN.set, [field, v]),
    get: (field) => val(AUTO_FN.get, [field]),
    touch: (t, real) => val(AUTO_FN.touch, [t.track, t.dev, t.slot | 0, t.param, real]),
    release: (t) => val(AUTO_FN.release, [t.track, t.dev, t.slot | 0, t.param]),
    masterId: () => val(AUTO_FN.ids, [3]),
  };
  return api;
}

// ---- helpers for other modules (device cards, editors, synth pages, arrangement) ----

// Call after a control's own setter when the engine does not see that setter (main synth params, MIDI FX fields).
export function autoTouch(engine, target, real) {
  return autoApi(engine).touch(target, real);
}
export function autoRelease(engine, target) {
  return autoApi(engine).release(target);
}

// Automation arm (record moves while recording) and locked-to-clips switch.
export const autoArmSet = (engine, on) => autoApi(engine).set(0, on ? 1 : 0);
export const autoArmGet = (engine) => autoApi(engine).get(0).then((v) => v >= 0.5);
export const autoLockSet = (engine, on) => autoApi(engine).set(1, on ? 1 : 0);
export const autoLockGet = (engine) => autoApi(engine).get(1).then((v) => v >= 0.5);

// Locked to clips: the arrangement calls this inside the undo group of a clip / time command so the
// automation of that span follows. op from AUTO_OP (MOVE with `a` = beats, DUPLICATE, DELETE, INSERT_TIME,
// DELETE_TIME, DUPLICATE_TIME, COPY, CUT, PASTE). Does nothing while locking is off (unless force).
export async function autoFollowEdit(engine, track, op, b0, b1, a = 0, force = false) {
  const api = autoApi(engine);
  if (!force && !((await api.get(1)) >= 0.5)) return 0;
  return api.edit(-(track + 1), op, b0, b1, a, 0);
}
