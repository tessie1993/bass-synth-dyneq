// Engine access of the MIDI tools panel, groove pool, keys and scales and audio to MIDI conversion.
export const MT_PPQN = 960;

// Scale type labels in the order of the shared scale table (MIDI effect SCALE device, song and clip scales).
export const MT_SCALE_NAMES = [
  'MAJOR', 'MINOR', 'DORIAN', 'PHRYGIAN', 'LYDIAN', 'MIXOLYDIAN', 'LOCRIAN', 'HARMONIC MINOR',
  'MELODIC MINOR', 'MAJOR PENTA', 'MINOR PENTA', 'BLUES', 'WHOLE TONE', 'CHROMATIC', 'DIMINISHED', 'PHRYGIAN DOM',
];
const MT_SCALE_FALLBACK = [0xab5, 0x5ad, 0x6ad, 0x5ab, 0xad5, 0x6b5, 0x56b, 0x9ad, 0xaad, 0x295, 0x4a9, 0x4e9, 0x555, 0xfff, 0xb6d, 0x5b3];

export const MT_KEY_NAMES = ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B'];

// Engine tool codes and parameter slots. Parameters travel as a flat float list in the order the panel
// declares them (curves as 16 floats, step lists as 8 floats).
const MT_TOOL_CODE = {
  rhythm: 0, seed: 1, shape: 2, stacks: 3, euclid: 4,
  arpeggiate: 16, connect: 17, ornament: 18, quantize: 19, recombine: 20, span: 21, strum: 22, timewarp: 23, velshaper: 24,
};
const MT_NOTE_REC = 8;

// Groove fields of session_groove_get / session_groove_set.
const MT_GF = { base: 0, quantize: 1, timing: 2, random: 3, velocity: 4 };

const MT_FACTORY_FALLBACK = [
  'SWING 8 51', 'SWING 8 54', 'SWING 8 57', 'SWING 8 60', 'SWING 8 64', 'SWING 8 71',
  'SWING 16 51', 'SWING 16 54', 'SWING 16 57', 'SWING 16 60', 'SWING 16 64', 'SWING 16 71',
  'SHUFFLE 8', 'SHUFFLE 16', 'BOX 16 50', 'BOX 16 54', 'BOX 16 58', 'BOX 16 62', 'BOX 16 66', 'BOX 16 70', 'BOX 16 75',
  'TRIPLET 8', 'TRIPLET 16',
];

const mtDecode = (r) => (r && r.text ? new TextDecoder().decode(r.text) : '');

export function makeToolsApi(engine) {
  const call = (fn, args = [], opts = {}) =>
    Promise.resolve(engine && engine.sessionCall ? engine.sessionCall(fn, args, opts) : { value: -1, pcm: null }).catch(() => ({ value: -1, pcm: null }));
  let queue = Promise.resolve();
  const serial = (fn) => {
    const p = queue.then(fn, fn);
    queue = p.catch(() => {});
    return p;
  };

  const readRecs = (r) => {
    const out = [];
    const d = (r && r.pcm) || [];
    for (let i = 0; i + MT_NOTE_REC - 1 < d.length; i += MT_NOTE_REC) {
      out.push({ id: d[i], start: d[i + 1], len: d[i + 2], pitch: d[i + 3] | 0, vel: d[i + 4], mute: d[i + 5] >= 0.5, chance: d[i + 6], rvel: d[i + 7] });
    }
    return out;
  };

  // Scope: { ids: [note ids] } note selection, { t0, t1 } time selection (clip ticks), or null = whole clip.
  const scopeBuf = (params, scope) => {
    const ids = scope && Array.isArray(scope.ids) ? scope.ids.filter((x) => x > 0) : [];
    const buf = new Float32Array(params.length + ids.length);
    buf.set(params, 0);
    buf.set(ids, params.length);
    const t0 = scope && scope.t0 != null ? scope.t0 : -1;
    const t1 = scope && scope.t1 != null ? scope.t1 : -1;
    return { buf, nIds: ids.length, t0, t1 };
  };

  // Result note list of `tool` on the clip without changing it: [{start, len, pitch, vel, ...}] or null.
  function preview(clip, tool, params, seed, scope) {
    const code = MT_TOOL_CODE[tool];
    if (code == null) return Promise.resolve(null);
    const s = scopeBuf(params, scope);
    return serial(async () => {
      const r = await call('session_mtool_preview', [clip, code, params.length, s.nIds, s.t0, s.t1, seed >>> 0], { pcm: s.buf, readPcm: MT_NOTE_REC });
      return r.value >= 0 ? readRecs(r) : null;
    });
  }

  // Writes the tool's result into the clip as one undo step; answers the clip's revision after it or -1.
  function apply(clip, tool, params, seed, scope) {
    const code = MT_TOOL_CODE[tool];
    if (code == null) return Promise.resolve(-1);
    const s = scopeBuf(params, scope);
    return serial(async () => {
      const r = await call('session_mtool_apply', [clip, code, params.length, s.nIds, s.t0, s.t1, seed >>> 0], { pcm: s.buf });
      if (r.value < 0) return -1;
      return (await call('session_midi_clip_get', [clip, 11])).value;
    });
  }

  const revision = (clip) => serial(async () => (await call('session_midi_clip_get', [clip, 11])).value);
  const undo = () => serial(() => call('session_undo'));

  // ---- groove pool ----
  async function grooveRead(g) {
    const nm = await call('session_groove_name', [g], { readText: true });
    const f = async (k) => (await call('session_groove_get', [g, MT_GF[k]])).value;
    return { index: g, name: mtDecode(nm) || 'GROOVE ' + (g + 1), base: await f('base'), quantize: await f('quantize'), timing: await f('timing'), random: await f('random'), velocity: await f('velocity') };
  }

  const grooveList = () =>
    serial(async () => {
      const n = (await call('session_groove_count')).value;
      const out = [];
      for (let g = 0; g < n; g++) out.push(await grooveRead(g));
      return out;
    });

  const grooveFactoryList = () =>
    serial(async () => {
      const n = (await call('session_groove_factory_count')).value;
      if (!(n > 0)) return MT_FACTORY_FALLBACK.slice();
      const out = [];
      for (let i = 0; i < n; i++) out.push(mtDecode(await call('session_groove_factory_name', [i], { readText: true })) || 'GROOVE ' + (i + 1));
      return out;
    });

  // Each answers the new groove index or -1.
  const grooveAddFactory = (i) => serial(async () => (await call('session_groove_add_factory', [i])).value);
  const grooveExtract = (clip, kind = 0) => serial(async () => (await call('session_groove_extract', [kind, clip])).value);
  const grooveRemove = (g) => serial(async () => (await call('session_groove_remove', [g])).value);
  const grooveSet = (g, field, v) => serial(async () => (await call('session_groove_set', [g, MT_GF[field], v])).value);
  const grooveRename = (g, name) =>
    serial(async () => {
      const bytes = new TextEncoder().encode(String(name).slice(0, 32));
      return (await call('session_groove_name_set', [g, bytes.length], { text: bytes })).value;
    });
  // Groove index of a MIDI clip, -1 none.
  const clipGroove = (clip) => serial(async () => (await call('session_clip_groove', [clip])).value);
  const setClipGroove = (clip, g) => serial(async () => (await call('session_clip_groove_set', [clip, g])).value);
  const grooveCommit = (clip) => serial(async () => (await call('session_groove_commit', [clip])).value);
  // Global groove amount 0..1.3 (shown as 0..130 %).
  const grooveAmount = () => serial(async () => (await call('session_groove_amount')).value);
  const setGrooveAmount = (v) => serial(async () => (await call('session_groove_amount_set', [v])).value);

  // ---- keys and scales ----
  let masks = null;
  const scaleMasks = () =>
    serial(async () => {
      if (masks) return masks;
      const n = (await call('session_midifx_scale_count')).value;
      if (!(n > 0)) return (masks = MT_SCALE_FALLBACK.slice());
      const out = [];
      for (let i = 0; i < n; i++) out.push((await call('session_midifx_scale_mask', [i])).value >>> 0);
      return (masks = out);
    });

  // Song scale: { on, root 0..11, type }.
  const songScale = () =>
    serial(async () => {
      const g = async (f) => (await call('session_song_scale_get', [f])).value;
      const on = await g(0);
      if (on < 0) return { on: false, root: 0, type: 0 };
      return { on: on >= 0.5, root: (await g(1)) | 0, type: (await g(2)) | 0 };
    });
  const SCF = { on: 0, root: 1, type: 2 };
  const setSongScale = (patch) =>
    serial(async () => {
      for (const k of Object.keys(patch)) if (SCF[k] != null) await call('session_song_scale_set', [SCF[k], +patch[k]]);
      return 1;
    });

  // Clip scale: { follow (uses the song's), on, root, type }.
  const clipScale = (clip) =>
    serial(async () => {
      const g = async (f) => (await call('session_clip_scale_get', [clip, f])).value;
      const follow = await g(3);
      if (follow < 0) return null;
      return { follow: follow >= 0.5, on: (await g(0)) >= 0.5, root: (await g(1)) | 0, type: (await g(2)) | 0 };
    });
  const CSF = { on: 0, root: 1, type: 2, follow: 3 };
  const setClipScale = (clip, patch) =>
    serial(async () => {
      for (const k of Object.keys(patch)) if (CSF[k] != null) await call('session_clip_scale_set', [clip, CSF[k], +patch[k]]);
      return 1;
    });

  // ---- audio to MIDI ----
  const A2M_MODE = { drums: 0, melody: 1, harmony: 2 };
  // Starts a conversion of an audio placement; answers a job id or -1.
  const convertStart = (placement, mode) => serial(async () => (await call('session_a2m_start', [placement, A2M_MODE[mode] | 0])).value);
  // Runs up to `budget` ms of work; answers progress 0..1, or 1 when finished, or < 0 on failure.
  const convertStep = (job, budget = 12) => serial(async () => (await call('session_a2m_step', [job, budget])).value);
  // Places the result on a new MIDI track; answers { track, placement } or null.
  const convertFinish = (job) =>
    serial(async () => {
      const r = await call('session_a2m_finish', [job], { readPcm: 1 });
      if (!(r.value > 0) || !r.pcm) return null;
      return { track: r.pcm[0] | 0, placement: r.pcm.length > 1 ? r.pcm[1] | 0 : -1 };
    });
  const convertCancel = (job) => serial(() => call('session_a2m_cancel', [job]));

  return {
    call, preview, apply, revision, undo,
    grooveList, grooveFactoryList, grooveAddFactory, grooveExtract, grooveRemove, grooveSet, grooveRename,
    clipGroove, setClipGroove, grooveCommit, grooveAmount, setGrooveAmount,
    scaleMasks, songScale, setSongScale, clipScale, setClipScale,
    convertStart, convertStep, convertFinish, convertCancel,
  };
}

const mtApis = new WeakMap();
// One adapter per engine object.
export function toolsApiFor(engine) {
  const key = engine || mtApis;
  if (!mtApis.has(key)) mtApis.set(key, makeToolsApi(engine));
  return mtApis.get(key);
}
