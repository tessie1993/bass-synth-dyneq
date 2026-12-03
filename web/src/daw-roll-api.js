// Engine access of the piano roll: clip fields, notes, note tools, placements, playhead, audition.
export const ROLL_PPQN = 960;
export const ROLL_BAR = ROLL_PPQN * 4;

// Note tool codes of session_notes_op.
const OP = { transpose: 0, quantise: 1, legato: 2, velRandom: 4, mute: 8, reverse: 10, invert: 11, stretch: 12, fold: 13, chance: 14, duplicate: 15 };

// Clip field ids of session_midi_clip_field_get / _set (round 4 clip model).
const CF = { length: 0, looped: 1, mute: 2, start: 5, end: 6, loopStart: 7, loopLen: 8, sigNum: 9, sigDen: 10, color: 11 };

const STATE_HEAD = 12;
const STATE_PER_TRACK = 8;

let _localId = 1;
const _localMeta = new Map();

const clamp = (v, a, b) => Math.max(a, Math.min(b, v));

export function rollNote(start, len, pitch, vel = 0.8) {
  return { id: -_localId++, start, len, pitch, vel, mute: false, chance: 1, rvel: 0.5, sel: false };
}

export function makeRollApi(engine) {
  const call = (fn, args = [], opts = {}) => Promise.resolve(engine.sessionCall(fn, args, opts)).catch(() => ({ value: -1, pcm: null }));
  // Exports that answered once; a missing export answers -1.
  const has = {};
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
    if (!_localMeta.has(clip)) _localMeta.set(clip, {});
    return _localMeta.get(clip);
  };

  async function fieldGet(clip, field) {
    if (has.field === false) return null;
    const r = await call('session_midi_clip_field_get', [clip, field]);
    if (has.field == null) has.field = r.value !== -1 || field === CF.color;
    return has.field ? r.value : null;
  }

  async function clipInfo(clip) {
    const g = async (f) => (await call('session_midi_clip_get', [clip, f])).value;
    const length = await g(0);
    if (!(length >= 0)) return null;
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
      extended: false,
    };
    const st = await fieldGet(clip, CF.start);
    if (st != null) {
      info.extended = true;
      info.start = st;
      info.end = await fieldGet(clip, CF.end);
      info.loopStart = await fieldGet(clip, CF.loopStart);
      info.loopLen = await fieldGet(clip, CF.loopLen);
      info.sigNum = (await fieldGet(clip, CF.sigNum)) || 4;
      info.sigDen = (await fieldGet(clip, CF.sigDen)) || 4;
      info.color = await fieldGet(clip, CF.color);
      const nm = await call('session_midi_clip_name', [clip], { readText: true });
      if (nm.text) info.name = new TextDecoder().decode(nm.text);
    }
    if (!(info.end > info.start)) info.end = info.start + Math.max(ROLL_PPQN / 4, length);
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
          } else if (k === 'looped') await call('session_midi_clip_field_set', [clip, CF.looped, patch.looped ? 1 : 0]);
          else if (k === 'mute') await call('session_midi_clip_mute', [clip, patch.mute ? 1 : 0]);
          else if (CF[k] != null) await call('session_midi_clip_field_set', [clip, CF[k], patch[k]]);
        }
        return clipInfo(clip);
      }
      for (const k of ['name', 'color', 'sigNum', 'sigDen']) if (patch[k] != null) m[k] = patch[k];
      let length = cur.length;
      let looped = cur.looped;
      if (patch.end != null) length = Math.max(ROLL_PPQN / 4, patch.end);
      if (patch.loopLen != null) length = Math.max(ROLL_PPQN / 4, patch.loopLen);
      if (patch.length != null) length = Math.max(ROLL_PPQN / 4, patch.length);
      if (patch.looped != null) looped = !!patch.looped;
      if (length !== cur.length || looped !== cur.looped) await call('session_midi_clip_set', [clip, length, looped ? 1 : 0]);
      if (patch.mute != null) await call('session_midi_clip_mute', [clip, patch.mute ? 1 : 0]);
      return clipInfo(clip);
    });
  }

  async function readNotes(clip) {
    const r = await call('session_midi_clip_read', [clip], { readPcm: 6 });
    const out = [];
    if (!r.pcm) return out;
    for (let i = 0; i + 5 < r.pcm.length; i += 6) {
      const n = rollNote(r.pcm[i], r.pcm[i + 1], r.pcm[i + 2] | 0, r.pcm[i + 3]);
      n.mute = r.pcm[i + 4] >= 0.5;
      n.chance = r.pcm[i + 5];
      out.push(n);
    }
    return out;
  }

  const pack6 = (notes) => {
    const out = new Float32Array(notes.length * 6);
    notes.forEach((n, i) => out.set([n.start, n.len, n.pitch, n.vel, n.mute ? 1 : 0, n.chance == null ? 1 : n.chance], i * 6));
    return out;
  };

  // Stores the note list of a clip as one undo step.
  function putNotes(clip, notes) {
    return grouped(() => call('session_midi_clip_put', [clip, notes.length], { pcm: pack6(notes) }));
  }

  // Stores a gesture: `all` is the full note list after it; `added`, `removed`, `changed` name its parts.
  function commit(clip, all, _parts) {
    return putNotes(clip, all);
  }

  async function runOp(op, notes, a = 0, b = 0, c = 0) {
    const buf = new Float32Array(notes.length * 7);
    notes.forEach((n, i) => buf.set([n.start, n.len, n.pitch, n.vel, n.mute ? 1 : 0, n.chance == null ? 1 : n.chance, n.sel ? 1 : 0], i * 7));
    const r = await serial(() => call('session_notes_op', [op, notes.length, a, b, c], { pcm: buf, readPcm: 7 }));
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

  // Note tools over the selection (all notes when nothing is selected). Answers the new note list
  // with selection flags, or null when nothing changed. `p` carries the tool arguments.
  async function tool(name, notes, p = {}) {
    if (!notes.length) return null;
    const none = !notes.some((n) => n.sel);
    const picked = (n) => none || n.sel;
    switch (name) {
      case 'double':
        return runOp(OP.stretch, notes, 2);
      case 'halve':
        return runOp(OP.stretch, notes, 0.5);
      case 'reverse':
        return runOp(OP.reverse, notes);
      case 'invert':
        return runOp(OP.invert, notes);
      case 'legato':
        return runOp(OP.legato, notes, 0);
      case 'duplicate':
        return runOp(OP.duplicate, notes);
      case 'transpose':
        return runOp(OP.transpose, notes, p.semis || 0);
      case 'quantise':
        return runOp(OP.quantise, notes, p.grid || 240, p.amount == null ? 1 : p.amount, 0);
      case 'velRandom':
        return runOp(OP.velRandom, notes, p.range == null ? 0.25 : p.range, 0, (Math.random() * 0xffffff) | 1);
      case 'scale':
        return runOp(OP.fold, notes, p.root || 0, p.mask || 0xfff);
      case 'mute':
        return runOp(OP.mute, notes, p.mode == null ? 2 : p.mode);
      case 'chance':
        return runOp(OP.chance, notes, p.value == null ? 1 : p.value);
      case 'humanise': {
        const amt = p.ticks == null ? 20 : p.ticks;
        return notes.map((n) => (picked(n) ? { ...n, start: Math.max(0, Math.round(n.start + (Math.random() * 2 - 1) * amt)) } : n));
      }
      case 'delete':
        return notes.filter((n) => !picked(n));
      default:
        return null;
    }
  }

  // Doubles the loop with its notes; answers { info, notes }.
  async function duplicateLoop(clip, info, notes) {
    const a = info.loopStart;
    const b = a + info.loopLen;
    const moved = notes.map((n) => (n.start >= b ? { ...n, start: n.start + info.loopLen } : n));
    const copies = notes.filter((n) => n.start >= a && n.start < b).map((n) => ({ ...n, id: -_localId++, start: n.start + info.loopLen, sel: false }));
    const all = moved.concat(copies);
    await serial(() => call('session_undo_group', [1]));
    try {
      await call('session_midi_clip_put', [clip, all.length], { pcm: pack6(all) });
      if (info.extended) {
        await call('session_midi_clip_field_set', [clip, CF.loopLen, info.loopLen * 2]);
        if (info.end <= b + 1) await call('session_midi_clip_field_set', [clip, CF.end, info.end + info.loopLen]);
      } else await call('session_midi_clip_set', [clip, info.length + info.loopLen, info.looped ? 1 : 0]);
    } finally {
      await call('session_undo_group', [0]);
    }
    return { info: await clipInfo(clip), notes: all };
  }

  async function placements(track) {
    const r = await call('session_place_list', [track], { readPcm: 7 });
    const out = [];
    if (!r.pcm) return out;
    for (let i = 0; i + 6 < r.pcm.length; i += 7) out.push({ id: r.pcm[i], kind: r.pcm[i + 1], clip: r.pcm[i + 2], start: r.pcm[i + 3], length: r.pcm[i + 4], offset: r.pcm[i + 5], looped: r.pcm[i + 6] >= 0.5 });
    return out;
  }

  function transport() {
    const s = engine.getSessionState ? engine.getSessionState() : null;
    if (!s) return { playing: false, tick: 0, bpm: 120, state: null };
    return { playing: s[0] >= 0.5, tick: s[1], bpm: s[3] || 120, state: s };
  }

  // Clip-local tick of the transport inside placement `pl`, or -1 outside it.
  function localTick(pl, info, tick) {
    if (!pl || !info || tick < pl.start || tick >= pl.start + pl.length) return -1;
    let t = info.start + pl.offset + (tick - pl.start);
    const looped = info.extended ? info.looped : pl.looped || info.looped;
    if (looped && info.loopLen > 0) {
      const end = info.loopStart + info.loopLen;
      if (t >= end) t = info.loopStart + ((t - info.loopStart) % info.loopLen);
    }
    return t;
  }

  function soundingPlacement(track) {
    const s = engine.getSessionState ? engine.getSessionState() : null;
    const i = STATE_HEAD + track * STATE_PER_TRACK + 4;
    return s && i < s.length ? s[i] : -1;
  }

  const seek = (tick) => call('session_seek', [Math.max(0, tick)]);

  let lastAud = null;
  // Plays `pitch` on the track instrument for `ms`; never recorded.
  function audition(track, pitch, vel = 0.8, ms = 220) {
    const p = clamp(pitch | 0, 0, 127);
    if (engine.ensureRunning) Promise.resolve(engine.ensureRunning()).catch(() => {});
    const off = (t, q) => (t === 0 && engine.noteOff ? engine.noteOff(q) : call('session_inst_note', [t, q, 0]));
    if (lastAud) {
      clearTimeout(lastAud.timer);
      off(lastAud.track, lastAud.pitch);
    }
    if (track === 0 && engine.noteOn) engine.noteOn(p, vel);
    else call('session_inst_note', [track, p, vel]);
    lastAud = { track, pitch: p, timer: setTimeout(() => (off(track, p), (lastAud = null)), ms) };
  }

  function auditionOff() {
    if (!lastAud) return;
    clearTimeout(lastAud.timer);
    if (lastAud.track === 0 && engine.noteOff) engine.noteOff(lastAud.pitch);
    else call('session_inst_note', [lastAud.track, lastAud.pitch, 0]);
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

  const undo = () => serial(() => call('session_undo'));
  const redo = () => serial(() => call('session_redo'));
  async function undoDepth() {
    return { undo: (await call('session_undo_info', [0])).value, redo: (await call('session_undo_info', [1])).value };
  }

  return { call, clipInfo, setInfo, readNotes, putNotes, commit, tool, duplicateLoop, placements, transport, localTick, soundingPlacement, seek, audition, auditionOff, instrument, padNames, undo, redo, undoDepth };
}
