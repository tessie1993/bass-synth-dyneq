// Engine access of the piano roll: clip fields, notes, note tools, controller lanes, placements, playhead, audition.
export const ROLL_PPQN = 960;
export const ROLL_BAR = ROLL_PPQN * 4;

// Note tool codes of session_midi_tool; codes up to 15 are shared with session_notes_op.
const RA_OP = { transpose: 0, quantise: 1, legato: 2, velRandom: 4, mute: 8, reverse: 10, invert: 11, stretch: 12, fold: 13, chance: 14, duplicate: 15, humanise: 16, remove: 19, setVel: 21 };

// Clip field ids of session_midi_clip_get / session_midi_clip_prop_set.
const RA_CF = { end: 0, looped: 1, mute: 2, start: 5, loopStart: 6, loopLen: 7, color: 8, sigNum: 9, sigDen: 10 };

const RA_STATE_HEAD = 12;
const RA_STATE_PER_TRACK = 8;

let raLocalId = 1;
const raLocalMeta = new Map();

const raClamp = (v, a, b) => Math.max(a, Math.min(b, v));

export function rollNote(start, len, pitch, vel = 0.8) {
  return { id: -_localId++, start, len, pitch, vel, mute: false, chance: 1, rvel: 0.5, sel: false };
}

export function makeRollApi(engine) {
  const call = (fn, args = [], opts = {}) => Promise.resolve(engine.sessionCall(fn, args, opts)).catch(() => ({ value: -1, pcm: null }));
  let queue = Promise.resolve();
  const serial = (fn) => {
    const p = queue.then(fn, fn);
    queue = p.catch(() => {});
    return p;
  };
  const grouped = (fn) =>
    serial(async () => {
      await call('session_undo_group', [1]);
      try {
        return await fn();
      } finally {
        await call('session_undo_group', [0]);
      }
    });

  const meta = (clip) => {
    if (!raLocalMeta.has(clip)) raLocalMeta.set(clip, {});
    return raLocalMeta.get(clip);
  };

  // Whether the engine carries the extended clip model (note ids, markers, engine-side tools).
  let v4 = null;
  async function extended() {
    if (v4 == null) v4 = (await call('session_ids', [0])).value > 0;
    return v4;
  }

  async function clipInfo(clip) {
    const g = async (f) => (await call('session_midi_clip_get', [clip, f])).value;
    const length = await g(0);
    if (!(length >= 0)) return null;
    const ext = await extended();
    const m = meta(clip);
    const info = {
      length,
      looped: (await g(1)) >= 0.5,
      mute: (await g(2)) >= 0.5,
      name: m.name || '',
      color: m.color == null ? -1 : m.color,
      start: 0,
      end: length,
      loopStart: 0,
      loopLen: length,
      sigNum: m.sigNum || 4,
      sigDen: m.sigDen || 4,
      extended: ext,
    };
    if (ext) {
      info.start = await g(RA_CF.start);
      info.loopStart = await g(RA_CF.loopStart);
      info.loopLen = await g(RA_CF.loopLen);
      info.color = await g(RA_CF.color);
      info.sigNum = (await g(RA_CF.sigNum)) || 4;
      info.sigDen = (await g(RA_CF.sigDen)) || 4;
      const nm = await call('session_midi_clip_name', [clip], { readText: true });
      info.name = nm.text ? new TextDecoder().decode(nm.text) : '';
    }
    if (!(info.end > info.start)) info.end = info.start + ROLL_PPQN / 4;
    if (!(info.loopLen > 0)) info.loopLen = Math.max(ROLL_PPQN / 4, info.end - info.loopStart);
    return info;
  }

  // Applies a patch of clip fields as one undo step and answers the resulting fields.
  function setInfo(clip, patch) {
    return grouped(async () => {
      const cur = await clipInfo(clip);
      if (!cur) return null;
      const m = meta(clip);
      if (cur.extended) {
        for (const k of Object.keys(patch)) {
          if (k === 'name') {
            const bytes = new TextEncoder().encode(String(patch.name).slice(0, 64));
            await call('session_midi_clip_name_set', [clip, bytes.length], { text: bytes });
          } else if (k === 'mute') await call('session_midi_clip_mute', [clip, patch.mute ? 1 : 0]);
          else if (k === 'looped') await call('session_midi_clip_prop_set', [clip, RA_CF.looped, patch.looped ? 1 : 0]);
          else if (RA_CF[k] != null) await call('session_midi_clip_prop_set', [clip, RA_CF[k], patch[k]]);
        }
        return clipInfo(clip);
      }
      for (const k of ['name', 'color', 'sigNum', 'sigDen']) if (patch[k] != null) m[k] = patch[k];
      let length = cur.length;
      let looped = cur.looped;
      if (patch.loopLen != null) length = Math.max(ROLL_PPQN / 4, patch.loopLen);
      if (patch.end != null) length = Math.max(ROLL_PPQN / 4, patch.end);
      if (patch.looped != null) looped = !!patch.looped;
      if (length !== cur.length || looped !== cur.looped) await call('session_midi_clip_set', [clip, length, looped ? 1 : 0]);
      if (patch.mute != null) await call('session_midi_clip_mute', [clip, patch.mute ? 1 : 0]);
      return clipInfo(clip);
    });
  }

  // Engine notes as last read or stored, per clip: id -> record key.
  const known = new Map();
  const keyOf = (n) => [n.start, n.len, n.pitch, n.vel, n.mute ? 1 : 0, n.chance, n.rvel].join(',');
  const remember = (clip, notes) => {
    const m = new Map();
    for (const n of notes) if (n.id > 0) m.set(n.id, keyOf(n));
    known.set(clip, m);
  };

  async function readNotes(clip) {
    const out = [];
    if (await extended()) {
      const r = await call('session_midi_notes', [clip], { readPcm: 8 });
      const d = r.pcm || [];
      for (let i = 0; i + 7 < d.length; i += 8) out.push({ id: d[i], start: d[i + 1], len: d[i + 2], pitch: d[i + 3] | 0, vel: d[i + 4], mute: d[i + 5] >= 0.5, chance: d[i + 6], rvel: d[i + 7], dev: 0, sel: false });
      const dv = await call('session_midi_devs', [clip], { readPcm: 1 });
      if (dv.pcm && dv.pcm.length === out.length) out.forEach((n, i) => (n.dev = dv.pcm[i]));
      remember(clip, out);
      return out;
    }
    const r = await call('session_midi_clip_read', [clip], { readPcm: 6 });
    const d = r.pcm || [];
    for (let i = 0; i + 5 < d.length; i += 6) {
      const n = rollNote(d[i], d[i + 1], d[i + 2] | 0, d[i + 3]);
      n.mute = d[i + 4] >= 0.5;
      n.chance = d[i + 5];
      out.push(n);
    }
    return out;
  }

  const pack6 = (notes) => {
    const out = new Float32Array(notes.length * 6);
    notes.forEach((n, i) => out.set([n.start, n.len, n.pitch, n.vel, n.mute ? 1 : 0, n.chance == null ? 1 : n.chance], i * 6));
    return out;
  };
  const rec7 = (n) => [n.start, n.len, n.pitch, n.vel, n.mute ? 1 : 0, n.chance == null ? 1 : n.chance, n.rvel == null ? 0.5 : n.rvel];

  // Stores a gesture as one undo step: `all` is the full note list after it. Only the notes that were
  // added, removed or changed since the last read are sent; new notes receive their engine ids.
  function commit(clip, all) {
    return grouped(async () => {
      if (!(await extended())) return call('session_midi_clip_put', [clip, all.length], { pcm: pack6(all) });
      const old = known.get(clip) || new Map();
      const live = new Set();
      const add = [];
      const upd = [];
      for (const n of all) {
        if (!(n.id > 0)) add.push(n);
        else {
          live.add(n.id);
          if (old.get(n.id) !== keyOf(n)) upd.push(n);
        }
      }
      const gone = Array.from(old.keys()).filter((id) => !live.has(id));
      if (gone.length) await call('session_midi_note_remove', [clip, gone.length], { pcm: new Float32Array(gone) });
      if (upd.length) {
        const buf = new Float32Array(upd.length * 8);
        upd.forEach((n, i) => buf.set([n.id, ...rec7(n)], i * 8));
        await call('session_midi_note_update', [clip, upd.length], { pcm: buf });
      }
      if (add.length) {
        const buf = new Float32Array(add.length * 7);
        add.forEach((n, i) => buf.set(rec7(n), i * 7));
        const r = await call('session_midi_note_add', [clip, add.length], { pcm: buf, readPcm: 1 });
        if (r.pcm) add.forEach((n, i) => i < r.pcm.length && r.pcm[i] > 0 && (n.id = r.pcm[i]));
      }
      remember(clip, all);
      return { value: 1 };
    });
  }

  async function runOp(op, notes, a = 0, b = 0, c = 0) {
    const buf = new Float32Array(notes.length * 7);
    notes.forEach((n, i) => buf.set([n.start, n.len, n.pitch, n.vel, n.mute ? 1 : 0, n.chance == null ? 1 : n.chance, n.sel ? 1 : 0], i * 7));
    const r = await call('session_notes_op', [op, notes.length, a, b, c], { pcm: buf, readPcm: 7 });
    if (!r.pcm) return null;
    const out = [];
    for (let i = 0; i + 6 < r.pcm.length; i += 7) {
      const n = rollNote(r.pcm[i], r.pcm[i + 1], r.pcm[i + 2] | 0, r.pcm[i + 3]);
      n.mute = r.pcm[i + 4] >= 0.5;
      n.chance = r.pcm[i + 5];
      n.sel = r.pcm[i + 6] >= 0.5;
      out.push(n);
    }
    return out;
  }

  const TOOLS = {
    double: () => [RA_OP.stretch, 2, 0, 0],
    halve: () => [RA_OP.stretch, 0.5, 0, 0],
    reverse: () => [RA_OP.reverse, 0, 0, 0],
    invert: () => [RA_OP.invert, 0, 0, 0],
    legato: () => [RA_OP.legato, 0, 0, 0],
    duplicate: () => [RA_OP.duplicate, 0, 0, 0],
    transpose: (p) => [RA_OP.transpose, p.semis || 0, 0, 0],
    quantise: (p) => [RA_OP.quantise, p.grid || 240, p.amount == null ? 1 : p.amount, 0],
    velRandom: (p) => [RA_OP.velRandom, p.range == null ? 0.25 : p.range, 0, (Math.random() * 0xffffff) | 1],
    scale: (p) => [RA_OP.fold, p.root || 0, p.mask || 0xfff, 0],
    mute: (p) => [RA_OP.mute, p.mode == null ? 2 : p.mode, 0, 0],
    chance: (p) => [RA_OP.chance, p.value == null ? 1 : p.value, 0, 0],
    velocity: (p) => [RA_OP.setVel, p.value == null ? 0.8 : p.value, 0, 0],
    humanise: (p) => [RA_OP.humanise, p.ticks == null ? 20 : p.ticks, 0, (Math.random() * 0xffffff) | 1],
    delete: () => [RA_OP.remove, 0, 0, 0],
  };

  // Runs a note tool on the selection of `notes` (all notes when nothing is selected) as one undo
  // step and answers the clip's new note list with selection flags, or null when nothing ran.
  function tool(clip, name, notes, p = {}) {
    const make = TOOLS[name];
    if (!make || !notes.length) return Promise.resolve(null);
    const [op, a, b, c] = make(p);
    const none = !notes.some((n) => n.sel);
    return serial(async () => {
      if (await extended()) {
        const ids = notes.filter((n) => n.sel && n.id > 0).map((n) => n.id);
        const r = await call('session_midi_tool', [clip, op, ids.length, a, b, c], { pcm: new Float32Array(ids), readPcm: 1 });
        const out = await readNotes(clip);
        const keep = new Set(r.pcm ? Array.from(r.pcm) : []);
        if (!none || name === 'duplicate') for (const n of out) n.sel = keep.has(n.id);
        return out;
      }
      let out;
      const picked = (n) => none || n.sel;
      if (name === 'delete') out = notes.filter((n) => !picked(n));
      else if (name === 'velocity') out = notes.map((n) => (picked(n) ? { ...n, vel: raClamp(a, 0.01, 1) } : n));
      else if (name === 'humanise') out = notes.map((n) => (picked(n) ? { ...n, start: Math.max(0, Math.round(n.start + (Math.random() * 2 - 1) * a)) } : n));
      else out = await runOp(op, notes, a, b, c);
      if (!out) return null;
      if (none && name !== 'duplicate') for (const n of out) n.sel = false;
      await call('session_undo_group', [1]);
      await call('session_midi_clip_put', [clip, out.length], { pcm: pack6(out) });
      await call('session_undo_group', [0]);
      return out;
    });
  }

  // Doubles the loop with its notes; answers { info, notes }.
  function duplicateLoop(clip, info, notes) {
    return serial(async () => {
      if (await extended()) await call('session_midi_clip_op', [clip, 0, 0, 0]);
      else {
        const b = info.loopStart + info.loopLen;
        const moved = notes.map((n) => (n.start >= b ? { ...n, start: n.start + info.loopLen } : n));
        const copies = notes.filter((n) => n.start >= info.loopStart && n.start < b).map((n) => ({ ...n, id: -_localId++, start: n.start + info.loopLen, sel: false }));
        const all = moved.concat(copies);
        await call('session_undo_group', [1]);
        await call('session_midi_clip_put', [clip, all.length], { pcm: pack6(all) });
        await call('session_midi_clip_set', [clip, info.length + info.loopLen, info.looped ? 1 : 0]);
        await call('session_undo_group', [0]);
      }
      return { info: await clipInfo(clip), notes: await readNotes(clip) };
    });
  }

  // Controller points of a clip: [{tick, lane, val}]; lane 0 pitch bend -1..1, 1 mod wheel 0..1, 2 aftertouch 0..1.
  async function readCtl(clip) {
    const r = await call('session_midi_ctl_read', [clip], { readPcm: 3 });
    const out = [];
    const d = r.pcm || [];
    for (let i = 0; i + 2 < d.length; i += 3) out.push({ tick: d[i], lane: d[i + 1] | 0, val: d[i + 2] });
    return out;
  }

  // Stores every controller point of a clip as one undo step.
  function putCtl(clip, pts) {
    const buf = new Float32Array(pts.length * 3);
    pts.forEach((p, i) => buf.set([p.tick, p.lane, p.val], i * 3));
    return grouped(() => call('session_midi_ctl_put', [clip, pts.length], { pcm: buf }));
  }

  // Notes of the take being recorded on a track: [{start (absolute tick), len, pitch, vel}].
  async function takeNotes(track) {
    const r = await call('session_record_notes', [track], { readPcm: 5 });
    const out = [];
    const d = r.pcm || [];
    for (let i = 0; i + 4 < d.length; i += 5) out.push({ start: d[i], len: d[i + 1], pitch: d[i + 2] | 0, vel: d[i + 3] });
    return out;
  }

  // Record state from the selected track's instrument state: 0 off, 1 count-in, 2 recording.
  function recordState() {
    const s = engine.getInstState ? engine.getInstState() : null;
    return s && s.state ? s.state[3] | 0 : 0;
  }

  // Sounding pad / key activity of the selected track: { track, levels(note) } or null.
  function heldNotes() {
    const s = engine.getInstState ? engine.getInstState() : null;
    return s && s.state ? s : null;
  }

  // Palette index 0..15 of a track, or -1 when the engine does not carry track colours.
  async function trackColor(track) {
    if (!(await extended())) return -1;
    return (await call('session_track_get', [track, 0])).value;
  }

  async function placements(track) {
    const r = await call('session_place_list', [track], { readPcm: 7 });
    const out = [];
    const d = r.pcm || [];
    for (let i = 0; i + 6 < d.length; i += 7) out.push({ id: d[i], kind: d[i + 1], clip: d[i + 2], start: d[i + 3], length: d[i + 4], offset: d[i + 5], looped: d[i + 6] >= 0.5 });
    return out;
  }

  function transport() {
    const s = engine.getSessionState ? engine.getSessionState() : null;
    if (!s) return { playing: false, tick: 0, bpm: 120, loopOn: false, loopStart: 0, loopEnd: 0 };
    return { playing: s[0] >= 0.5, tick: s[1], bpm: s[3] || 120, loopOn: s[4] >= 0.5, loopStart: s[5], loopEnd: s[6] };
  }

  // Clip-content tick of the transport inside placement `pl`, or -1 outside it.
  function localTick(pl, info, tick) {
    if (!pl || !info || tick < pl.start || tick >= pl.start + pl.length) return -1;
    const run = pl.offset + (tick - pl.start);
    let t = info.start + run;
    if (info.looped && info.loopLen > 0) {
      const end = info.loopStart + info.loopLen;
      if (t >= end) t = info.loopStart + ((t - info.loopStart) % info.loopLen);
    } else if (pl.looped && info.end > info.start) t = info.start + (run % (info.end - info.start));
    return t;
  }

  function soundingPlacement(track) {
    const s = engine.getSessionState ? engine.getSessionState() : null;
    const i = RA_STATE_HEAD + track * RA_STATE_PER_TRACK + 4;
    return s && i < s.length ? s[i] : -1;
  }

  const seek = (tick) => call('session_seek', [Math.max(0, tick)]);

  let lastAud = null;
  const noteOff = (t, q) => (t === 0 && engine.noteOff ? engine.noteOff(q) : call('session_inst_note', [t, q, 0]));
  // Plays `pitch` on the track instrument for `ms`; never recorded.
  function audition(track, pitch, vel = 0.8, ms = 220) {
    const p = raClamp(pitch | 0, 0, 127);
    if (engine.ensureRunning) Promise.resolve(engine.ensureRunning()).catch(() => {});
    auditionOff();
    if (track === 0 && engine.noteOn) engine.noteOn(p, vel);
    else call('session_inst_note', [track, p, vel]);
    const mine = { track, pitch: p, timer: 0 };
    mine.timer = setTimeout(() => {
      noteOff(track, p);
      if (lastAud === mine) lastAud = null;
    }, ms);
    lastAud = mine;
  }

  function auditionOff() {
    if (!lastAud) return;
    clearTimeout(lastAud.timer);
    noteOff(lastAud.track, lastAud.pitch);
    lastAud = null;
  }

  // Instrument kind of a track: 0 none, 1 SYNTH, 2 SAMPLER, 3 DRUM KIT.
  async function instrument(track) {
    return (await call('session_track_instrument', [track])).value;
  }

  // Pads of a DRUM KIT track that hold a sample: Map(note -> name).
  async function padNames(track) {
    const out = new Map();
    const r = await call('session_kit_pads_used', [track], { readPcm: 1 });
    if (!r.pcm) return out;
    for (const f of r.pcm) {
      const pad = f | 0;
      const nm = await call('session_kit_pad_name', [track, pad], { readText: true });
      out.set(pad, nm.text ? new TextDecoder().decode(nm.text) : '');
    }
    return out;
  }

  // Record fields of session_record_get / session_record_set (state 2, take start 4, step input 10..13, take revision 15).
  const recordGet = async (field) => (await call('session_record_get', [field])).value;
  const recordSet = (field, val) => call('session_record_set', [field, val]).then((r) => r.value);

  // The growing take placement on a track while recording, or -1.
  const takePlacement = async (track) => (await call('session_record_take', [track])).value;

  // Clip-content tick of placement `id` at the transport, or null when the engine does not answer it.
  async function placePlayhead(id) {
    if (!(await extended())) return null;
    return (await call('session_place_playhead', [id])).value;
  }

  // Redraw key of a clip; -1 when the engine does not carry it.
  async function revision(clip) {
    if (!(await extended())) return -1;
    return (await call('session_midi_clip_get', [clip, 11])).value;
  }

  // Clip-level ops: 0 DUPLICATE LOOP, 1 CROP, 2 clear range, 3 insert time, 4 delete time. One undo step.
  const clipOp = (clip, op, a = 0, b = 0) => serial(async () => (await call('session_midi_clip_op', [clip, op, a, b])).value);

  // Standard MIDI file bytes of a clip from the engine, or null.
  async function exportClip(clip) {
    if (!(await extended())) return null;
    const r = await call('session_midi_clip_export', [clip], { readDoc: true });
    return r.value > 0 && r.doc ? r.doc : null;
  }

  // New empty MIDI clip on `track` at `start` ticks; answers { placement, clip } or null.
  function createClip(track, start, length) {
    return grouped(async () => {
      if (await extended()) {
        const pl = (await call('session_midi_clip_create', [track, start, length])).value;
        if (!(pl >= 0)) return null;
        return { placement: pl, clip: (await call('session_place_info', [pl, 2])).value };
      }
      const clip = (await call('session_midi_clip_new', [length, 1])).value;
      if (!(clip >= 0)) return null;
      const pl = (await call('session_place', [track, 0, clip, start, length, 0, 1])).value;
      return pl >= 0 ? { placement: pl, clip } : null;
    });
  }

  // Restores the played timing (quant 0) or re-quantises a recorded clip.
  const requantise = (clip, quant) => serial(async () => (await call('session_record_requantise', [clip, quant])).value);

  // Track kind from the session state: 0 main synth, 2 AUDIO, 3 MIDI, -1 unused.
  function trackKind(track) {
    const s = engine.getSessionState ? engine.getSessionState() : null;
    const i = RA_STATE_HEAD + track * RA_STATE_PER_TRACK;
    if (!s || i + 1 >= s.length) return track === 0 ? 0 : -1;
    return s[i] >= 0.5 ? s[i + 1] | 0 : -1;
  }

  // The selected track, or -1.
  function selectedTrack() {
    const s = engine.getInstState ? engine.getInstState() : null;
    return s && s.track != null ? s.track : -1;
  }

  // Effective key of a clip: { root, type, mask, follows, on } or null when the engine does not carry clip keys.
  async function clipScale(clip) {
    const g = async (f) => (await call('session_clip_scale_get', [clip, f])).value;
    const root = await g(0);
    if (!(root >= 0)) return null;
    return { root, type: await g(1), mask: await g(2), follows: (await g(3)) >= 0.5, on: (await g(4)) >= 0.5 };
  }
  // The clip's own key (root -1 = follow the song). One undo step.
  const setClipScale = (clip, root, type) => serial(async () => (await call('session_clip_scale_set', [clip, root, type])).value);

  // Velocity deviation -1..1 of notes (engine ids), one undo step: notes with equal values go in one call.
  function setDevs(clip, notes) {
    const groups = new Map();
    notes.forEach((n) => {
      if (!(n.id > 0)) return;
      const v = Math.round(raClamp(n.dev || 0, -1, 1) * 1000) / 1000;
      if (!groups.has(v)) groups.set(v, []);
      groups.get(v).push(n.id);
    });
    return grouped(async () => {
      for (const [v, ids] of groups) await call('session_midi_dev_set', [clip, ids.length, v], { pcm: new Float32Array(ids) });
    });
  }

  const undo = () => serial(() => call('session_undo'));
  const redo = () => serial(() => call('session_redo'));

  // Resolves once every queued edit has reached the engine.
  const settled = () => queue;

  return {
    call, settled, extended, clipInfo, setInfo, readNotes, commit, tool, duplicateLoop, readCtl, putCtl, takeNotes, recordState, heldNotes,
    trackColor, placements, transport, localTick, soundingPlacement, seek, audition, auditionOff, instrument, padNames, undo, redo,
    recordGet, recordSet, takePlacement, setDevs, clipScale, setClipScale, placePlayhead, revision, clipOp, exportClip, createClip, requantise, trackKind, selectedTrack,
  };
}
