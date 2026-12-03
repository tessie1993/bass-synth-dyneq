// Engine access of the MIDI tools panel, groove pool, keys and scales and audio to MIDI conversion.
export const MT_PPQN = 960;

// Scale type labels in the order of the shared scale table (MIDI effect SCALE device, song and clip scales).
export const MT_SCALE_NAMES = [
  'MAJOR', 'MINOR', 'DORIAN', 'PHRYGIAN', 'LYDIAN', 'MIXOLYDIAN', 'LOCRIAN', 'HARMONIC MINOR',
  'MELODIC MINOR', 'MAJOR PENTA', 'MINOR PENTA', 'BLUES', 'WHOLE TONE', 'CHROMATIC', 'DIMINISHED', 'PHRYGIAN DOM',
];
const MT_SCALE_FALLBACK = [0xab5, 0x5ad, 0x6ad, 0x5ab, 0xad5, 0x6b5, 0x56b, 0x9ad, 0xaad, 0x295, 0x4a9, 0x4e9, 0x555, 0xfff, 0xb6d, 0x5b3];

export const MT_KEY_NAMES = ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B'];

// Engine tool ids of session_mtool_*.
export const MT_TOOL_ID = {
  rhythm: 0, seed: 1, shape: 2, stacks: 3, euclid: 4,
  arpeggiate: 5, connect: 6, ornament: 7, quantize: 8, recombine: 9, span: 10, strum: 11, timewarp: 12, velshaper: 13,
};
const MT_NOTE_REC = 8;

// Groove fields of session_groove_get / session_groove_set.
const MT_GF = { base: 0, quantize: 1, timing: 2, random: 3, velocity: 4 };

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

  // ---- MIDI tools ----
  // Last values sent per tool, so only changed parameters travel.
  const sent = new Map();

  // Current engine values of a tool's parameters (saved with the song): Float32 array or null.
  const toolValues = (tool) =>
    serial(async () => {
      const id = MT_TOOL_ID[tool];
      const n = (await call('session_mtool_param_count', [id])).value;
      if (!(n > 0)) return null;
      const out = [];
      for (let i = 0; i < n; i++) out.push((await call('session_mtool_get', [id, i])).value);
      sent.set(tool, out.slice());
      return out;
    });

  // job: { vals: [engine values by param index], curve: Float32Array|null, steps: Float32Array|null (degree, chord pairs) }
  async function push(tool, job) {
    const id = MT_TOOL_ID[tool];
    const last = sent.get(tool) || [];
    for (let i = 0; i < job.vals.length; i++) {
      const v = job.vals[i];
      if (v == null || Number.isNaN(v) || last[i] === v) continue;
      await call('session_mtool_set', [id, i, v]);
      last[i] = v;
    }
    sent.set(tool, last);
    if (job.curve) await call('session_mtool_curve', [id, job.curve.length], { pcm: job.curve });
    if (job.steps) await call('session_mtool_steps', [job.steps.length / 2], { pcm: job.steps });
  }

  // Scope: { ids: [note ids] } note selection, { t0, t1 } time selection (clip ticks), or null = whole clip.
  const target = (scope) => {
    const ids = scope && Array.isArray(scope.ids) ? scope.ids.filter((x) => x > 0) : [];
    const t0 = !ids.length && scope && scope.t0 != null ? scope.t0 : NaN;
    const t1 = !ids.length && scope && scope.t1 != null ? scope.t1 : NaN;
    return { ids: new Float32Array(ids), t0, t1 };
  };

  async function previewRaw(clip, tool, job, seed, scope) {
    await push(tool, job);
    const t = target(scope);
    return call('session_mtool_preview', [clip, MT_TOOL_ID[tool], t.ids.length, t.t0, t.t1, seed >>> 0], { pcm: t.ids, readPcm: MT_NOTE_REC });
  }

  // Whole resulting note list of the clip without changing it (8-float records; id 0 = new note), or null.
  function preview(clip, tool, job, seed, scope) {
    if (MT_TOOL_ID[tool] == null) return Promise.resolve(null);
    return serial(async () => {
      const r = await previewRaw(clip, tool, job, seed, scope);
      return r.value >= 0 ? readRecs(r) : null;
    });
  }

  // Previews and writes the result into the clip as one undo step: { ids (new selection), rev } or null.
  function apply(clip, tool, job, seed, scope) {
    if (MT_TOOL_ID[tool] == null) return Promise.resolve(null);
    return serial(async () => {
      const p = await previewRaw(clip, tool, job, seed, scope);
      if (p.value < 0) return null;
      const r = await call('session_mtool_apply', [], { readPcm: 1 });
      if (r.value < 0) return null;
      const rev = (await call('session_midi_clip_get', [clip, 11])).value;
      return { ids: r.pcm ? Array.from(r.pcm) : [], rev };
    });
  }

  // AUTO-APPLY: preview + apply in one engine call; { ids, rev } or null.
  function run(clip, tool, job, seed, scope) {
    if (MT_TOOL_ID[tool] == null) return Promise.resolve(null);
    return serial(async () => {
      await push(tool, job);
      const t = target(scope);
      const r = await call('session_mtool_run', [clip, MT_TOOL_ID[tool], t.ids.length, t.t0, t.t1, seed >>> 0], { pcm: t.ids, readPcm: 1 });
      if (r.value < 0) return null;
      const rev = (await call('session_midi_clip_get', [clip, 11])).value;
      return { ids: r.pcm ? Array.from(r.pcm) : [], rev };
    });
  }

  const cancelPreview = () => serial(() => call('session_mtool_cancel'));
  const revision = (clip) => serial(async () => (await call('session_midi_clip_get', [clip, 11])).value);
  const undo = () => serial(() => call('session_undo'));

  // ---- groove pool ----
  async function grooveRead(g) {
    const nm = await call('session_groove_name', [g], { readText: true });
    const f = async (k) => (await call('session_groove_get', [g, MT_GF[k]])).value;
    return { index: g, name: mtDecode(nm) || 'GROOVE ' + (g + 1), base: await f('base'), quantize: await f('quantize'), timing: await f('timing'), random: await f('random'), velocity: await f('velocity'), users: (await call('session_groove_get', [g, 6])).value };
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
      const out = [];
      for (let i = 0; i < n; i++) out.push(mtDecode(await call('session_groove_factory_name', [i], { readText: true })) || 'GROOVE ' + (i + 1));
      return out;
    });

  // Each answers the new groove index or -1. base: 0 1/4, 1 1/8, 2 1/8T, 3 1/16, 4 1/16T, 5 1/32.
  const grooveAddFactory = (i) => serial(async () => (await call('session_groove_add_factory', [i])).value);
  const grooveExtract = (clip, base = 3) => serial(async () => (await call('session_groove_extract', [clip, base])).value);
  const grooveExtractAudio = (audioClip, base = 3) => serial(async () => (await call('session_groove_extract_audio', [audioClip, base])).value);
  const grooveRemove = (g) => serial(async () => (await call('session_groove_remove', [g])).value);
  const grooveSet = (g, field, v) => serial(async () => (await call('session_groove_set', [g, MT_GF[field], v])).value);
  const grooveRename = (g, name) =>
    serial(async () => {
      const bytes = new TextEncoder().encode(String(name).slice(0, 32));
      return (await call('session_groove_name_set', [g, bytes.length], { text: bytes })).value;
    });
  // Groove index of a MIDI clip, -1 none.
  const clipGroove = (clip) => serial(async () => (await call('session_clip_groove_get', [clip])).value);
  const setClipGroove = (clip, g) => serial(async () => (await call('session_clip_groove_set', [clip, g])).value);
  const grooveCommit = (clip) => serial(async () => (await call('session_groove_commit', [clip])).value);
  // Global groove amount 0..1.3.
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
      const g = async (f) => (await call('session_scale_get', [f])).value;
      const on = await g(0);
      if (!(on >= 0)) return { on: false, root: 0, type: 0 };
      return { on: on >= 0.5, root: (await g(1)) | 0, type: (await g(2)) | 0 };
    });
  const SCF = { on: 0, root: 1, type: 2 };
  const setSongScale = (patch) =>
    serial(async () => {
      for (const k of Object.keys(patch)) if (SCF[k] != null) await call('session_scale_set', [SCF[k], +patch[k]]);
      return 1;
    });

  // Clip scale: { follow (uses the song's), on, root, type, mask } (effective values), or null.
  const clipScale = (clip) =>
    serial(async () => {
      const g = async (f) => (await call('session_clip_scale_get', [clip, f])).value;
      const follow = await g(3);
      if (!(follow >= 0)) return null;
      return { follow: follow >= 0.5, root: (await g(0)) | 0, type: (await g(1)) | 0, mask: (await g(2)) >>> 0, on: (await g(4)) >= 0.5 };
    });
  // Own key of a clip; root -1 = follow the song.
  const setClipScale = (clip, root, type) => serial(async () => (await call('session_clip_scale_set', [clip, root, type])).value);

  // ---- audio to MIDI (one job at a time) ----
  const A2M_MODE = { drums: 0, melody: 1, harmony: 2 };
  // Starts a conversion of the audio clip a placement plays; answers 1 or 0.
  const convertStart = (placement, mode) =>
    serial(async () => {
      const clip = (await call('session_place_info', [placement, 2])).value;
      if (!(clip >= 0)) return 0;
      return (await call('session_a2m_start_clip', [clip, A2M_MODE[mode] | 0])).value;
    });
  // Analyses up to `frames` frames; answers progress 0..1 (1 = done) or < 0 on failure.
  const convertStep = (frames = 16384) => serial(async () => (await call('session_a2m_step', [frames])).value);
  const convertFound = () => serial(async () => (await call('session_a2m_state', [2])).value);
  // Places the result on a new MIDI track at the audio clip's position: { track, placement } or null.
  const convertFinish = () =>
    serial(async () => {
      const r = await call('session_a2m_place', [-1, NaN]);
      if (!(r.value >= 0)) return null;
      const track = await call('session_place_info', [r.value, 0]);
      return { track: track.value >= 0 ? track.value | 0 : -1, placement: r.value | 0 };
    });
  const convertCancel = () => serial(() => call('session_a2m_cancel'));

  return {
    call, toolValues, preview, apply, run, cancelPreview, revision, undo,
    grooveList, grooveFactoryList, grooveAddFactory, grooveExtract, grooveExtractAudio, grooveRemove, grooveSet, grooveRename,
    clipGroove, setClipGroove, grooveCommit, grooveAmount, setGrooveAmount,
    scaleMasks, songScale, setSongScale, clipScale, setClipScale,
    convertStart, convertStep, convertFound, convertFinish, convertCancel,
  };
}

const mtApis = new WeakMap();
// One adapter per engine object.
export function toolsApiFor(engine) {
  const key = engine || mtApis;
  if (!mtApis.has(key)) mtApis.set(key, makeToolsApi(engine));
  return mtApis.get(key);
}
