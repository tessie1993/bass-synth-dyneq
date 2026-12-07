// Arrangement page: track lanes, clips and transport drawn from and sent to the engine session.
import { openSheet } from './ui-shell.js';
import { openDawLibrarySheet, DAW_FACTORY_KITS } from './daw-library.js';
import { openInstSamplerSheet } from './ui-inst-sampler.js';
import { openInstDrumKitSheet } from './ui-inst-drumkit.js';
import { seqSetRollPads, seqBindClip } from './ui-seq.js';
import { openClipEditor } from './ui-clip-editor.js';
import { mountWarpPanel, applyWarpOpts } from './ui-warp.js';
import {
  INST_TYPES,
  INST_LABEL,
  INST_ICON,
  INST_REASON,
  INST_REC_QUANT,
  INST_COUNT_IN,
  INST_PAD,
  INST_LAYER,
  INST_SLICE_BASE,
  instEngine,
  instNew,
  instNewSampler,
  instNewKit,
  instNewPad,
  instNewLayer,
  instFromLegacy,
  instKitFromLibrary,
  instUsedPads,
  instPadName,
  instNoteName,
  instApplySampler,
  instApplyKit,
} from './daw-inst.js';
import { dawReadJson, dawWriteJson } from './daw-store.js';
import { DAW_PPQN, dawPeaks } from './daw-core.js';

const ARR_LANE = 96;
const ARR_RULER = 36;
const ARR_COLORS = ['#75c240', '#2ba6e1', '#e0a030', '#b96be0', '#e0607a', '#40c2b0', '#c8c240', '#8b9cf3'];
const ARR_SNAPS = [
  ['OFF', 0],
  ['1/16', 240],
  ['1/8', 480],
  ['BEAT', 960],
  ['BAR', 3840],
];
const ARR_DROP = 56;
const ARR_CURRENT = 'project-current.json';
const ARR_INDEX = 'projects.json';

export function mountArrange(parent, engine, { lib, goTab } = {}) {
  const S = {
    zoom: 24,
    scrollX: 0,
    snap: 960,
    sel: null,
    multi: new Set(),
    multiMode: false,
    rangeMode: false,
    range: null,
    clipboard: null,
    armed: null,
    bpb: 4,
    selTrack: 0,
  };
  let P = blankProject();
  let restoring = false;

  function blankProject() {
    return {
      v: 1,
      id: '',
      name: 'Untitled',
      tracks: [{ eid: 0, kind: 'synth', name: 'Synth', color: ARR_COLORS[0], gain: 1, pan: 0, mute: false, solo: false }],
      items: [],
      loop: { on: false, start: 0, end: 4 * 3840 },
      metro: { on: false, bpb: 4 },
      rec: { countIn: 1, quant: 0 },
      nextId: 1,
    };
  }

  // ---------- project history ----------
  // The engine keeps the undo steps; every step id has the project state that goes with it here.
  const rawCall = (fn, args, opts) => engine.sessionCall(fn, args, opts);
  const HIST_READS = /(_get|_get_markers|_list|_info|_state|_read|_notes|_available|_track_instrument|_hash|_display|_voices|_pads_used|_macro_list|_name|_export|_smp_slices)$|^session_(play|stop|seek|preview|save|undo|redo|undo_group|undo_clear|track_select|input_note|input_note_track|input_all_off|inst_note|synth_note|kit_note|smp_note|sampler_note|record_notes|sample_alloc|sample_write|sample_free|sample_name|sample_hash|doc_samples|doc_sample_name|selected_track|notes_op)$/;
  const HIST_NAMES = [
    [/strip_set/, 'Mixer'],
    [/_fx_/, 'Effect'],
    [/session_(kit|smp|sampler)_/, 'Instrument'],
    [/session_synth_/, 'Synth track'],
    [/session_place/, 'Arrangement'],
    [/session_audio_/, 'Audio clip'],
    [/session_midi_/, 'Notes'],
    [/session_track_/, 'Track'],
    [/session_record/, 'Recording'],
  ];
  const H = { post: new Map(), names: new Map(), prev: new Map(), redoIds: [], cur: 0, maxId: 0, open: false, depth: 0, pending: 0, timer: 0, label: '', undo: 0, redo: 0, busy: false };
  const snapshot = () => JSON.stringify({ P, selTrack: S.selTrack });

  function call(fn, args, opts) {
    if (H.busy || restoring || HIST_READS.test(fn)) return rawCall(fn, args, opts);
    if (!H.open) {
      H.open = true;
      rawCall('session_undo_group', [1]);
    }
    if (!H.label) H.label = (HIST_NAMES.find((n) => n[0].test(fn)) || [0, 'Edit'])[1];
    H.pending++;
    const p = rawCall(fn, args, opts);
    const done = () => {
      H.pending--;
      if (!H.depth) histArm();
    };
    p.then(done, done);
    return p;
  }

  function histArm() {
    clearTimeout(H.timer);
    H.timer = setTimeout(histClose, 160);
  }

  async function histClose() {
    clearTimeout(H.timer);
    if (!H.open) return;
    if (H.pending > 0 || H.depth > 0) return histArm();
    H.open = false;
    const label = H.label;
    H.label = '';
    rawCall('session_undo_group', [0]);
    const id = (await rawCall('session_undo_info', [2])).value;
    if (id > H.maxId) {
      H.maxId = id;
      H.prev.set(id, H.cur);
      H.names.set(id, label || 'Edit');
      H.cur = id;
      H.redoIds.length = 0;
      for (const k of H.post.keys()) if (k < id - 200) H.post.delete(k);
    }
    H.post.set(H.cur, snapshot());
    await histInfo();
  }

  async function histFlush() {
    for (let i = 0; i < 200 && (H.pending > 0 || H.depth > 0); i++) await new Promise((r) => setTimeout(r, 10));
    if (H.open) await histClose();
  }

  async function histInfo() {
    H.undo = (await rawCall('session_undo_info', [0])).value | 0;
    H.redo = (await rawCall('session_undo_info', [1])).value | 0;
    paintHist();
  }

  // One named undo step around `fn`, whatever number of engine edits it makes.
  async function act(name, fn) {
    if (H.busy || restoring) return fn();
    H.depth++;
    if (H.depth === 1) H.label = name;
    if (!H.open) {
      H.open = true;
      rawCall('session_undo_group', [1]);
    }
    try {
      return await fn();
    } finally {
      H.depth--;
      if (!H.depth) histArm();
    }
  }
  // A step for an edit the engine holds nothing of (names, colours).
  const actLocal = (name, fn) =>
    act(name, async () => {
      fn();
      await call('session_undo_mark', []);
      dirty();
    });

  function restoreSnap(str) {
    const d = JSON.parse(str);
    P = d.P;
    S.sel = null;
    S.multi.clear();
    S.range = null;
    S.selTrack = P.tracks.some((t) => t.eid === d.selTrack) ? d.selTrack : 0;
    S.bpb = P.metro.bpb;
    bpbSel.value = String(P.metro.bpb);
    countSel.value = String(P.rec.countIn);
    quantSel.value = String(P.rec.quant);
    loopBtn.classList.toggle('is-active', !!P.loop.on);
    clickBtn.classList.toggle('is-active', !!P.metro.on);
    P.items.forEach((it) => it.kind === 'audio' && loadPeaks(it.clip.ref));
    E.select(S.selTrack);
    renderHeads();
    syncRollPads();
    paintCtx();
    dirty();
    window.dispatchEvent(new CustomEvent('arrange-history'));
  }

  async function histStep(dir) {
    if (H.busy) return;
    await histFlush();
    if (dir < 0 ? !H.undo : !H.redo) return;
    H.busy = true;
    try {
      const k = (await rawCall(dir < 0 ? 'session_undo' : 'session_redo', [])).value;
      if (!(k >= 0)) return;
      if (dir < 0) {
        H.redoIds.push(k);
        H.cur = H.prev.has(k) ? H.prev.get(k) : 0;
      } else {
        H.redoIds.pop();
        H.cur = k;
      }
      const snap = H.post.get(H.cur);
      if (snap) restoreSnap(snap);
      else await syncFromEngine();
      say((dir < 0 ? 'Undo: ' : 'Redo: ') + (H.names.get(k) || 'edit'));
    } finally {
      H.busy = false;
      await histInfo();
    }
  }

  async function histReset() {
    clearTimeout(H.timer);
    await rawCall('session_undo_group', [0]);
    await rawCall('session_undo_clear', []);
    H.post.clear();
    H.names.clear();
    H.prev.clear();
    H.redoIds.length = 0;
    H.open = false;
    H.label = '';
    H.cur = 0;
    H.post.set(0, snapshot());
    await histInfo();
  }

  const undoName = () => (H.undo ? H.names.get(H.cur) || 'edit' : '');
  const redoName = () => (H.redo && H.redoIds.length ? H.names.get(H.redoIds[H.redoIds.length - 1]) || 'edit' : '');
  function paintHist() {
    undoBtn.disabled = !H.undo;
    redoBtn.disabled = !H.redo;
    undoBtn.title = H.undo ? 'Undo: ' + undoName() : 'Nothing to undo';
    redoBtn.title = H.redo ? 'Redo: ' + (redoName() || 'edit') : 'Nothing to redo';
    root.dataset.undo = String(H.undo);
    root.dataset.redo = String(H.redo);
  }
  const E = instEngine(call);
  const bpm = () => Math.max(20, Math.min(999, engine.getParam(1) || 120));
  const ticksPerSec = () => (bpm() / 60) * DAW_PPQN;
  const trackOf = (eid) => P.tracks.find((t) => t.eid === eid);
  const snapT = (t) => (S.snap ? Math.round(t / S.snap) * S.snap : Math.round(t));
  const compatible = (kind, track) => (kind === 'audio' ? track.kind === 'audio' : track.kind !== 'audio');

  // ---------- DOM ----------
  const root = document.createElement('div');
  root.className = 'arr-root';
  root.innerHTML = '<div class="s2-panel-head"><span class="s2-panel-title">ARRANGE</span><span class="arr-proj-name"></span></div>';
  const projName = root.querySelector('.arr-proj-name');
  const bar1 = document.createElement('div');
  bar1.className = 'arr-bar';
  const bar2 = document.createElement('div');
  bar2.className = 'arr-bar';
  const mkBtn = (host, label, cls, title, fn) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'arr-btn ' + cls;
    b.textContent = label;
    if (title) b.setAttribute('aria-label', title);
    b.addEventListener('click', fn);
    host.appendChild(b);
    return b;
  };
  const mkSel = (host, cls, label, opts, val, fn) => {
    const s = document.createElement('select');
    s.className = 'arr-select ' + cls;
    s.setAttribute('aria-label', label);
    opts.forEach(([t, v]) => {
      const o = document.createElement('option');
      o.value = String(v);
      o.textContent = t;
      if (v === val) o.selected = true;
      s.appendChild(o);
    });
    s.addEventListener('change', () => fn(Number(s.value)));
    host.appendChild(s);
    return s;
  };
  mkBtn(bar1, '⏮', 'arr-rtz', 'Back to start', () => seek(0));
  const playBtn = mkBtn(bar1, '▶', 'arr-play', 'Play or stop', () => togglePlay());
  const recBtn = mkBtn(bar1, '●', 'arr-rec', 'Record the armed MIDI tracks', () => toggleRecord());
  recBtn.setAttribute('aria-pressed', 'false');
  const undoBtn = mkBtn(bar1, '↶', 'arr-hist arr-undo', 'Undo the last project edit', () => histStep(-1));
  const redoBtn = mkBtn(bar1, '↷', 'arr-hist arr-redo', 'Redo the project edit', () => histStep(1));
  undoBtn.disabled = redoBtn.disabled = true;
  [undoBtn, redoBtn].forEach((b) => {
    let t = 0;
    const tip = document.createElement('span');
    tip.className = 'arr-hist-tip';
    tip.hidden = true;
    b.appendChild(tip);
    const end = () => {
      clearTimeout(t);
      setTimeout(() => (tip.hidden = true), 900);
    };
    b.addEventListener('pointerdown', () => {
      clearTimeout(t);
      t = setTimeout(() => {
        tip.textContent = b.title;
        tip.hidden = false;
      }, 450);
    });
    b.addEventListener('pointerup', end);
    b.addEventListener('pointercancel', end);
    b.addEventListener('pointerleave', end);
    b.addEventListener('contextmenu', (e) => e.preventDefault());
  });
  const timeLbl = document.createElement('span');
  timeLbl.className = 'arr-time';
  bar1.appendChild(timeLbl);
  const loopBtn = mkBtn(bar1, 'LOOP', 'arr-loop', 'Loop region on or off', () => setLoop(!P.loop.on));
  const clickBtn = mkBtn(bar1, 'CLICK', 'arr-click', 'Metronome', () => setMetro(!P.metro.on));
  const bpbSel = mkSel(bar1, 'arr-bpb', 'Beats per bar', [2, 3, 4, 5, 6, 7].map((n) => [n + '/4', n]), 4, (v) => {
    P.metro.bpb = v;
    S.bpb = v;
    applyMetro();
    dirty();
    draw();
  });
  mkBtn(bar2, '+ TRACK', 'arr-add-track', 'Add a track', () => addTrackMenu());
  mkBtn(bar2, 'LIBRARY', 'arr-library', 'Open the library', () => openLibrary());
  mkSel(bar2, 'arr-snap', 'Snap', ARR_SNAPS, S.snap, (v) => (S.snap = v));
  mkBtn(bar2, '−', 'arr-zoom-out', 'Zoom out', () => zoomBy(1 / 1.5));
  mkBtn(bar2, '+', 'arr-zoom-in', 'Zoom in', () => zoomBy(1.5));
  const bar3 = document.createElement('div');
  bar3.className = 'arr-bar arr-rec-bar';
  const countSel = mkSel(bar3, 'arr-countin', 'Count-in before recording', INST_COUNT_IN, 1, (v) => {
    P.rec.countIn = v;
    E.recordSet(0, v);
    dirty();
  });
  const quantSel = mkSel(bar3, 'arr-recq', 'Record quantise', INST_REC_QUANT.map((q) => [q[0], q[1]]), 0, (v) => {
    P.rec.quant = v;
    E.recordSet(1, v);
    dirty();
  });
  mkBtn(bar3, 'MIXER', 'arr-mixer', 'Open the mixer', () => openMixer());
  const armBar = document.createElement('div');
  armBar.className = 'arr-armed';
  armBar.hidden = true;
  const armTxt = document.createElement('span');
  armBar.appendChild(armTxt);
  mkBtn(armBar, 'DONE', 'arr-disarm', 'Stop placing', () => arm(null));

  const ctxBar = document.createElement('div');
  ctxBar.className = 'arr-ctx';
  ctxBar.setAttribute('role', 'toolbar');
  ctxBar.setAttribute('aria-label', 'Clip and time selection');
  const main = document.createElement('div');
  main.className = 'arr-main';
  const rulerRow = document.createElement('div');
  rulerRow.className = 'arr-ruler-row';
  const corner = document.createElement('div');
  corner.className = 'arr-corner';
  const ruler = document.createElement('canvas');
  ruler.className = 'arr-ruler';
  ruler.style.touchAction = 'none';
  rulerRow.append(corner, ruler);
  const scroller = document.createElement('div');
  scroller.className = 'arr-scroll';
  const lanes = document.createElement('div');
  lanes.className = 'arr-lanes';
  const heads = document.createElement('div');
  heads.className = 'arr-heads';
  const canvas = document.createElement('canvas');
  canvas.className = 'arr-canvas';
  canvas.style.touchAction = 'none';
  lanes.append(heads, canvas);
  scroller.appendChild(lanes);
  main.append(rulerRow, scroller);
  const status = document.createElement('div');
  status.className = 'arr-status';
  root.append(bar1, bar2, bar3, armBar, ctxBar, main, status);
  parent.appendChild(root);
  const say = (t) => (status.textContent = t);

  // ---------- engine sync ----------
  let saveTimer = 0;
  function dirty() {
    if (restoring) return;
    clearTimeout(saveTimer);
    saveTimer = setTimeout(() => dawWriteJson(ARR_CURRENT, serialize()).catch(() => {}), 600);
  }

  let syncing = null;
  async function syncFromEngine() {
    const byPid = new Map(P.items.map((it) => [it.pid, it]));
    const seen = new Set();
    for (const t of P.tracks) {
      const r = await call('session_place_list', [t.eid], { readPcm: 7 });
      if (r.value < 0) return draw();
      const d = r.pcm;
      if (!d) continue;
      for (let i = 0; i < r.value; i++) {
        const it = byPid.get(d[i * 7]);
        if (!it) continue;
        seen.add(it);
        it.eid = t.eid;
        it.start = d[i * 7 + 3];
        it.length = d[i * 7 + 4];
        it.offset = d[i * 7 + 5];
        it.looped = d[i * 7 + 6] >= 0.5;
      }
    }
    P.items = P.items.filter((it) => seen.has(it) || it.pid < 0);
    if (S.sel && !P.items.includes(S.sel)) S.sel = null;
    S.multi.forEach((x) => !P.items.includes(x) && S.multi.delete(x));
    paintCtx();
    draw();
  }
  function resync() {
    const p = (syncing || Promise.resolve()).then(syncFromEngine).catch(() => {});
    syncing = p;
    p.then(() => {
      if (syncing === p) syncing = null;
    });
    dirty();
    return p;
  }

  function applyStrip(t) {
    call('session_strip_set', [t.eid, 0, t.gain]);
    call('session_strip_set', [t.eid, 1, t.pan]);
    call('session_strip_set', [t.eid, 2, t.mute ? 1 : 0]);
    call('session_strip_set', [t.eid, 3, t.solo ? 1 : 0]);
  }

  async function applyAudioClip(it) {
    const c = it.clip;
    const set = (f, v) => call('session_audio_clip_set', [it.ecl, f, v]);
    set(3, c.gain);
    set(4, c.fadeIn);
    set(5, c.fadeOut);
    set(6, c.reverse ? 1 : 0);
    set(7, c.transpose);
    set(8, c.detune || 0);
    if (c.srcStart || c.srcLen) {
      set(1, c.srcStart || 0);
      set(2, c.srcLen || 0);
    }
    set(11, c.mode);
    await set(10, c.warp ? 1 : 0);
    if (c.warp && c.markers && c.markers.length >= 4) {
      await call('session_audio_clip_set_markers', [it.ecl, c.markers.length / 2], { pcm: new Float32Array(c.markers) });
      if (c.beatEnd > c.beatStart) {
        set(15, c.beatStart);
        set(16, c.beatEnd);
      }
    }
    const ext = (f, v) => call('session_audio_clip_ext_set', [it.ecl, f, v || 0]);
    ext(0, c.pan);
    ext(1, c.fadeInCurve);
    ext(2, c.fadeOutCurve);
    ext(3, c.loopStart);
    ext(4, c.loopLen);
    ext(5, c.mute ? 1 : 0);
    if (c.env && c.env.length) await call('session_audio_env_put', [it.ecl, c.env.length / 2], { pcm: new Float32Array(c.env) });
    if (c.warpOpts) await applyWarpOpts(call, { kind: 'clip', clip: it.ecl }, c.warpOpts);
  }

  async function readMarkers(it) {
    const r = await call('session_audio_clip_get_markers', [it.ecl], { readPcm: 2 });
    it.clip.markers = r.pcm ? Array.from(r.pcm) : [];
    it.clip.origBpm = (await call('session_audio_clip_get', [it.ecl, 17])).value;
  }

  async function writeMidi(it) {
    const c = it.clip;
    await call('session_midi_clip_set', [it.ecl, c.length, 0]);
    const pcm = new Float32Array(c.notes.length * 6);
    c.notes.forEach((n, i) => pcm.set([n.start, n.len, n.pitch, n.vel, n.mute ? 1 : 0, n.chance == null ? 1 : n.chance], i * 6));
    await call('session_midi_clip_put', [it.ecl, c.notes.length], { pcm });
    if (c.ctl) await call('session_midi_ctl_put', [it.ecl, c.ctl.length / 3], { pcm: new Float32Array(c.ctl) });
    if (c.mute != null) await call('session_midi_clip_mute', [it.ecl, c.mute ? 1 : 0]);
  }

  // Creates the engine clip and placement of an item.
  async function realise(it) {
    if (it.kind === 'midi') {
      it.ecl = (await call('session_midi_clip_new', [it.clip.length, 0])).value;
      if (it.ecl < 0) return false;
      await writeMidi(it);
    } else {
      const sid = await lib.poolId(it.clip.ref).catch(() => -1);
      if (sid < 0) return false;
      it.ecl = (await call('session_audio_clip_new', [sid])).value;
      if (it.ecl < 0) return false;
      await applyAudioClip(it);
      if (it.clip.warp) await readMarkers(it);
    }
    it.pid = (await call('session_place', [it.eid, it.kind === 'midi' ? 0 : 1, it.ecl, it.start, it.length, it.offset, it.looped ? 1 : 0])).value;
    if (it.pid < 0) {
      call('session_clip_free', [it.kind === 'midi' ? 0 : 1, it.ecl]);
      return false;
    }
    if (it.kind === 'audio') loadPeaks(it.clip.ref);
    return true;
  }

  async function addItem(eid, kind, clip, start, length, offset = 0, looped = false) {
    const it = { id: P.nextId++, eid, kind, clip, start, length, offset, looped, pid: -1, ecl: -1 };
    if (!(await realise(it))) {
      say('The engine could not take this clip.');
      return null;
    }
    P.items.push(it);
    S.sel = it;
    await resync();
    return it;
  }

  const removeItem = (it) =>
    act('Delete clip', async () => {
      await call('session_clip_free', [it.kind === 'midi' ? 0 : 1, it.ecl]);
      P.items = P.items.filter((x) => x !== it);
      if (S.sel === it) S.sel = null;
      S.multi.delete(it);
      await resync();
    });

  // ---------- tracks ----------
  const isMidi = (t) => !!t && t.kind === 'midi';
  const instType = (t) => (t.kind === 'synth' ? 'synth' : t.kind === 'audio' ? 'audio' : (t.inst && t.inst.type) || 'none');
  const armedTracks = () => P.tracks.filter((t) => isMidi(t) && t.armed);

  async function addTrack(kind, opts = {}) {
    let inst = null;
    if (kind === 'sampler') {
      kind = 'midi';
      inst = opts.inst || instFromLegacy(opts.sampler);
    } else if (kind === 'midi') inst = opts.inst || instNew('none');
    const audio = kind === 'audio';
    let r = audio ? await E.addAudioTrack() : await E.addMidiTrack(inst.type);
    if (!audio && r.value === -2) {
      say(INST_REASON[-2] + ' The track has no instrument.');
      inst = instNew('none');
      r = await E.addMidiTrack('none');
    }
    if (r.value < 0) {
      say('Eight tracks is the limit.');
      return null;
    }
    const used = new Set(P.tracks.map((t) => t.color));
    const t = {
      eid: r.value,
      kind,
      name: opts.name || (audio ? 'Audio ' : 'MIDI ') + (P.tracks.filter((x) => x.kind === kind).length + 1),
      userNamed: !!opts.userNamed,
      color: opts.color || ARR_COLORS.find((c) => !used.has(c)) || ARR_COLORS[r.value % 8],
      gain: opts.gain ?? 1,
      pan: opts.pan ?? 0,
      mute: !!opts.mute,
      solo: !!opts.solo,
      armed: false,
    };
    if (!audio) {
      t.inst = inst;
      t.stash = opts.stash || {};
    }
    P.tracks.push(t);
    applyStrip(t);
    if (!audio) await applyInst(t);
    renderHeads();
    dirty();
    return t;
  }

  function removeTrack(t) {
    if (t.kind === 'synth') return;
    P.items.filter((it) => it.eid === t.eid).forEach((it) => call('session_clip_free', [it.kind === 'midi' ? 0 : 1, it.ecl]));
    P.items = P.items.filter((it) => it.eid !== t.eid);
    call('session_track_remove', [t.eid]);
    P.tracks = P.tracks.filter((x) => x !== t);
    if (S.selTrack === t.eid) selectTrack(P.tracks[0]);
    renderHeads();
    resync();
  }

  function selectTrack(t, quiet) {
    if (!t) return;
    S.selTrack = t.eid;
    E.select(t.eid);
    heads.querySelectorAll('.arr-head').forEach((h) => h.classList.toggle('is-selected', Number(h.dataset.track) === t.eid));
    syncRollPads();
    if (!quiet) draw();
  }

  // The piano roll shows pad names while the selected track holds a DRUM KIT.
  function syncRollPads() {
    const t = trackOf(S.selTrack);
    if (!t || instType(t) !== 'drumkit') return seqSetRollPads(null);
    const kit = t.inst.kit;
    const names = new Map();
    instUsedPads(kit).forEach((n) => names.set(n, instPadName(kit, n)));
    seqSetRollPads({ names, track: t.name });
  }

  // Switches the instrument of a MIDI track; clips stay, the earlier instrument's settings are kept for a switch back.
  async function setInstrument(t, type, model) {
    if (!isMidi(t)) return false;
    const cur = t.inst.type;
    if (cur === type && !model) return true;
    if (type !== cur) {
      const why = await E.available(t.eid, type);
      if (why > 0) {
        say(INST_REASON[why] || 'That instrument is not available.');
        return false;
      }
    }
    if (cur === 'sampler') t.stash.sampler = t.inst.sampler;
    if (cur === 'drumkit') t.stash.kit = t.inst.kit;
    if (cur === type) await E.setInstrument(t.eid, 'none');
    const r = await E.setInstrument(t.eid, type);
    if (r.value < 1) {
      say(INST_REASON[r.value] || 'The instrument could not be changed.');
      await E.setInstrument(t.eid, cur);
      await applyInst(t);
      return false;
    }
    const inst = instNew(type);
    if (type === 'sampler') inst.sampler = model || t.stash.sampler || inst.sampler;
    if (type === 'drumkit') inst.kit = model || t.stash.kit || inst.kit;
    t.inst = inst;
    await applyInst(t);
    renderHeads();
    syncRollPads();
    dirty();
    return true;
  }

  async function applyInst(t) {
    const inst = t.inst;
    if (!inst) return;
    if (inst.type === 'sampler') {
      const smp = inst.sampler.ref ? await lib.loadSample(inst.sampler.ref).catch(() => null) : null;
      await instApplySampler(E, t.eid, inst.sampler, lib.poolId, smp ? smp.chans[0].length : 0);
    } else if (inst.type === 'drumkit') await instApplyKit(E, t.eid, inst.kit, lib.poolId);
  }

  async function loadKit(t, kit) {
    if (!isMidi(t) || !kit) return;
    say('Loading ' + kit.name + '…');
    const names = new Map((await lib.list('sample')).map((x) => [x.ref, x.name]));
    const model = instKitFromLibrary(kit, names);
    if (!(await setInstrument(t, 'drumkit', model))) return;
    say(kit.name + ' loaded on ' + t.name + '.');
  }

  async function saveKit(t, name) {
    const kit = t.inst.kit;
    kit.name = name;
    const legacy = Array.from({ length: 16 }, (_, i) => {
      const p = kit.pads[36 + i];
      const l = p && p.layers[0];
      return l && l.ref ? { ref: l.ref, name: p.name || l.name, choke: p.choke } : null;
    });
    await lib.addKit(name, legacy, { kit: JSON.parse(JSON.stringify(kit)) });
    say('Kit "' + name + '" saved to the library.');
    dirty();
  }

  async function sampleTrack(it) {
    const s = instNewSampler();
    const info = await lib.find(it.ref).catch(() => null);
    s.ref = it.ref;
    s.name = it.name;
    if (info && Number.isFinite(info.root) && info.root !== null) s.root = info.root;
    if (info && info.loop) s.loopOn = 1;
    const t = await addTrack('midi', { name: it.name, inst: { type: 'sampler', sampler: s } });
    if (t) selectTrack(t);
    return t;
  }

  async function kitTrack(it) {
    const t = await addTrack('midi', { name: it.name });
    if (!t) return null;
    await loadKit(t, it);
    selectTrack(t);
    return t;
  }

  // "Slices to drum kit": the engine builds the kit, the pads are read back into the project.
  async function slicesToKit(t) {
    const smp = t.inst.sampler;
    const frames = smp.ref ? ((await lib.loadSample(smp.ref).catch(() => null)) || { chans: [[]] }).chans[0].length : 0;
    const kit = instNewKit();
    kit.name = (smp.name || t.name) + ' slices';
    const r = await E.smpToKit(t.eid);
    const used = r.value >= 1 ? await E.padsUsed(t.eid) : [];
    if (used.length) {
      for (const note of used) {
        const pad = instNewPad(note);
        const L = instNewLayer(smp.ref, smp.name);
        for (const key of Object.keys(INST_LAYER)) L[key] = await E.layerGet(t.eid, note, 0, key);
        pad.name = 'Slice ' + (note - INST_SLICE_BASE + 1);
        pad.layers = [L];
        kit.pads[note] = pad;
        E.padName(t.eid, note, pad.name);
        E.padColor(t.eid, note, pad.color);
      }
      t.stash.sampler = smp;
      t.inst = { type: 'drumkit', kit };
    } else {
      const cuts = smp.slices.slice().sort((a, b) => a - b);
      cuts.forEach((f, i) => {
        const end = i + 1 < cuts.length ? cuts[i + 1] : smp.end;
        const pad = instNewPad(INST_SLICE_BASE + i);
        const L = instNewLayer(smp.ref, smp.name);
        L.start = f;
        L.length = f < 1 ? Math.max(0, Math.min(1, (end - f) / (1 - f))) : 1;
        L.reverse = smp.reverse;
        pad.name = 'Slice ' + (i + 1);
        pad.layers = [L];
        kit.pads[INST_SLICE_BASE + i] = pad;
      });
      if (!(await setInstrument(t, 'drumkit', kit))) return;
    }
    say(instUsedPads(kit).length + ' slices are now pads of a DRUM KIT' + (frames ? '' : '') + '.');
    renderHeads();
    syncRollPads();
    dirty();
    openDevice(t);
  }

  // "Slices to MIDI clip": a clip at the playhead that plays the slices in order at their original timing.
  async function slicesToClip(t) {
    const smp = t.inst.sampler;
    const src = smp.ref ? await lib.loadSample(smp.ref).catch(() => null) : null;
    if (!src) return;
    const cuts = smp.slices.slice().sort((a, b) => a - b);
    const secs = src.chans[0].length / src.rate;
    const tick = (f) => (smp.warp ? ((f - smp.start) / Math.max(1e-6, smp.end - smp.start)) * smp.warpBeats * DAW_PPQN : (f - smp.start) * secs * ticksPerSec());
    const notes = cuts.map((f, i) => ({ start: Math.max(0, tick(f)), len: Math.max(30, tick(i + 1 < cuts.length ? cuts[i + 1] : smp.end) - tick(f)), pitch: INST_SLICE_BASE + i, vel: 0.8 }));
    const at = snapT(playTick());
    const r = await E.smpToClip(t.eid, at);
    if (r.value >= 0 && (await adoptPlacements(t, { name: smp.name + ' slices', notes }))) return say('The slices are a MIDI clip on ' + t.name + '.');
    const bar = DAW_PPQN * 4;
    const length = Math.max(bar, Math.ceil(notes.reduce((m, n) => Math.max(m, n.start + n.len), 0) / bar) * bar);
    await addItem(t.eid, 'midi', { name: smp.name + ' slices', notes, length }, at, length);
    say('The slices are a MIDI clip on ' + t.name + '.');
  }

  // Engine-made placements (recorded takes, slice clips) become project items. Resolves to the number adopted.
  async function adoptPlacements(t, fallback) {
    const r = await call('session_place_list', [t.eid], { readPcm: 7 });
    if (!(r.value > 0) || !r.pcm) return 0;
    const known = new Set(P.items.map((it) => it.pid));
    let n = 0;
    for (let i = 0; i < r.value; i++) {
      const d = r.pcm.subarray(i * 7, i * 7 + 7);
      if (known.has(d[0]) || d[1] !== 0) continue;
      let notes = null;
      const rn = await E.midiClipNotes(d[2]);
      if (rn.value >= 0) {
        notes = [];
        for (let k = 0; k < rn.value && rn.pcm; k++) notes.push({ start: rn.pcm[k * 5], len: rn.pcm[k * 5 + 1], pitch: rn.pcm[k * 5 + 2], vel: rn.pcm[k * 5 + 3] });
      } else if (fallback && fallback.notes) {
        notes = fallback.notes.map((x) => ({ ...x }));
      } else continue;
      const it = { id: P.nextId++, eid: t.eid, kind: 'midi', clip: { name: (fallback && fallback.name) || 'Take ' + P.nextId, notes, length: d[4] }, start: d[3], length: d[4], offset: d[5], looped: d[6] >= 0.5, pid: d[0], ecl: d[2] };
      P.items.push(it);
      S.sel = it;
      n++;
    }
    if (n) await resync();
    return n;
  }

  const instCtx = (t) => ({
    engine,
    lib,
    E,
    track: t,
    dirty,
    say,
    bpm,
    rename(tr, name) {
      tr.name = name;
      renderHeads();
    },
    reopen: (o) => openDevice(t, o),
    refresh: () => {
      renderHeads();
      syncRollPads();
    },
    loadKit,
    saveKit,
    toKit: slicesToKit,
    toClip: slicesToClip,
  });

  function openDevice(t, o) {
    selectTrack(t, true);
    const type = instType(t);
    if (type === 'sampler') return openInstSamplerSheet(instCtx(t), o);
    if (type === 'drumkit') return openInstDrumKitSheet(instCtx(t), o);
    if (isMidi(t)) return instrumentMenu(t);
    return null;
  }

  async function instrumentMenu(t) {
    if (!isMidi(t)) return;
    const box = document.createElement('div');
    box.className = 'arr-menu arr-inst-menu';
    const note = document.createElement('div');
    note.className = 'arr-menu-note';
    note.textContent = 'The instrument can change at any time: the clips of the track stay.';
    box.appendChild(note);
    const synthWhy = t.inst.type === 'synth' ? 0 : await E.available(t.eid, 'synth');
    INST_TYPES.forEach((type) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'arr-menu-btn arr-inst-opt' + (t.inst.type === type ? ' is-active' : '');
      b.dataset.inst = type;
      const off = type === 'synth' && synthWhy > 0;
      b.textContent = INST_ICON[type] + '  ' + INST_LABEL[type] + (off ? ' · ' + (INST_REASON[synthWhy] || 'not available') : '');
      b.disabled = off;
      b.setAttribute('aria-pressed', String(t.inst.type === type));
      b.addEventListener('click', async () => {
        h.close();
        if (await setInstrument(t, type)) {
          if (type === 'sampler' || type === 'drumkit') openDevice(t);
        }
      });
      box.appendChild(b);
    });
    const h = openSheet({ title: 'INSTRUMENT · ' + t.name, content: box });
  }

  function addTrackMenu() {
    const box = document.createElement('div');
    box.className = 'arr-menu';
    const opt = (label, cls, fn) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'arr-menu-btn ' + cls;
      b.textContent = label;
      b.addEventListener('click', () => {
        h.close();
        fn();
      });
      box.appendChild(b);
    };
    opt('MIDI TRACK', 'arr-add-midi', async () => {
      const t = await addTrack('midi');
      if (!t) return;
      selectTrack(t);
      instrumentMenu(t);
    });
    opt('AUDIO TRACK', 'arr-add-audio', () => addTrack('audio'));
    const h = openSheet({ title: 'ADD TRACK', content: box });
  }

  // ---------- recording ----------
  const R = { on: false, start: 0, pending: new Map(), tick: 0, state: 0, left: 0 };

  function setArm(t, on) {
    if (!isMidi(t)) return;
    t.armed = !!on;
    E.arm(t.eid, t.armed);
    const b = heads.querySelector(`.arr-head[data-track="${t.eid}"] .arr-arm`);
    if (b) {
      b.classList.toggle('is-active', t.armed);
      b.setAttribute('aria-pressed', String(t.armed));
    }
    dirty();
  }

  async function toggleRecord() {
    if (R.on) return stopRecord();
    if (!armedTracks().length) {
      const t = trackOf(S.selTrack);
      if (!isMidi(t)) return say('Arm a MIDI track to record: tap ● on its header.');
      setArm(t, true);
    }
    if (engine.ensureRunning) await Promise.resolve(engine.ensureRunning()).catch(() => {});
    R.on = true;
    R.pending.clear();
    R.start = playTick();
    recBtn.classList.add('is-active');
    recBtn.setAttribute('aria-pressed', 'true');
    await E.record(true, P.rec.countIn, P.rec.quant);
    if (!isPlaying()) engine.setParam(8, 1, false);
    kick();
  }

  const stopRecord = () => act('Record take', stopRecordNow);
  async function stopRecordNow() {
    if (!R.on) return;
    R.on = false;
    recBtn.classList.remove('is-active');
    recBtn.setAttribute('aria-pressed', 'false');
    await E.record(false, P.rec.countIn, P.rec.quant);
    const grid = (INST_REC_QUANT.find((q) => q[1] === P.rec.quant) || [0, 0, 0])[2];
    let n = 0;
    for (const t of armedTracks()) {
      const pend = R.pending.get(t.eid);
      const notes = pend ? pend.map((x) => ({ ...x, start: Math.max(0, (grid ? Math.round(x.start / grid) * grid : x.start) - R.start) })) : null;
      n += await adoptPlacements(t, notes ? { notes } : null);
    }
    R.pending.clear();
    R.state = 0;
    say(n ? n + (n === 1 ? ' take recorded.' : ' takes recorded.') : 'Nothing was played, so no clip was made.');
    draw();
  }

  // Polls the record state and the notes played so far while recording.
  let recBusy = false;
  async function pollRecord() {
    if (recBusy || !R.on) return;
    recBusy = true;
    try {
      R.state = await E.recordGet(2);
      R.left = R.state === 1 ? await E.recordGet(3) : 0;
      if (R.state === 2) {
        const st = await E.recordGet(4);
        if (st >= 0) R.start = st;
        for (const t of armedTracks()) {
          const r = await E.recordNotes(t.eid);
          const notes = [];
          for (let k = 0; k < r.value && r.pcm; k++) notes.push({ start: r.pcm[k * 5], len: Math.max(30, r.pcm[k * 5 + 1]), pitch: r.pcm[k * 5 + 2], vel: r.pcm[k * 5 + 3] });
          if (r.value >= 0) R.pending.set(t.eid, notes);
        }
      } else if (R.state === 0 && R.tick > 20) {
        recBusy = false;
        await stopRecord();
        return;
      }
      R.tick++;
    } finally {
      recBusy = false;
    }
  }

  // On the Arrange page (or while recording) the keyboard plays the armed tracks, else the selected track;
  // every other page edits the main synth, so the keyboard plays that.
  const baseNoteOn = engine.noteOn.bind(engine);
  const baseNoteOff = engine.noteOff.bind(engine);
  const routedKeys = new Set();
  const routeInput = () => (R.on || parent.offsetParent !== null) && (S.selTrack !== 0 || armedTracks().length > 0);
  engine.noteOn = (note, vel = 0.85) => {
    if (!routeInput()) return baseNoteOn(note, vel);
    const v = Math.max(0.05, Math.min(1, Number(vel) || 0.85));
    routedKeys.add(note | 0);
    E.inputNote(note | 0, v);
    engine._emit('note', { note: note | 0, on: true, velocity: v });
  };
  engine.noteOff = (note, vel) => {
    if (!routedKeys.delete(note | 0)) return baseNoteOff(note, vel);
    E.inputNote(note | 0, 0);
    engine._emit('note', { note: note | 0, on: false });
  };

  // ---------- mixer ----------
  function openMixer() {
    const box = document.createElement('div');
    box.className = 'arr-menu arr-mixer-sheet';
    const strip = (host, label, cls, o) => {
      const row = document.createElement('div');
      row.className = 'arr-mix-row ' + cls;
      const nm = document.createElement('span');
      nm.className = 'arr-mix-name';
      nm.textContent = label;
      if (o.color) nm.style.setProperty('--trk', o.color);
      const tb = (txt, c, on, fn) => {
        const b = document.createElement('button');
        b.type = 'button';
        b.className = 'arr-hbtn ' + c + (on ? ' is-active' : '');
        b.textContent = txt;
        b.setAttribute('aria-pressed', String(!!on));
        b.addEventListener('click', () => {
          const v = !b.classList.contains('is-active');
          b.classList.toggle('is-active', v);
          b.setAttribute('aria-pressed', String(v));
          fn(v);
        });
        return b;
      };
      const rng = (c, aria, min, max, step, val, fn) => {
        const r = document.createElement('input');
        r.type = 'range';
        r.className = c;
        r.min = String(min);
        r.max = String(max);
        r.step = String(step);
        r.value = String(val);
        r.setAttribute('aria-label', label + ' ' + aria);
        r.addEventListener('input', () => fn(Number(r.value)));
        r.addEventListener('change', dirty);
        return r;
      };
      row.append(nm);
      if (o.fold) row.append(o.fold);
      row.append(tb('M', 'arr-mix-mute', o.mute, o.setMute), tb('S', 'arr-mix-solo', o.solo, o.setSolo), rng('arr-mix-vol', 'volume', o.volMin, o.volMax, o.volStep, o.vol, o.setVol), rng('arr-mix-pan', 'pan', -1, 1, 0.01, o.pan, o.setPan));
      host.appendChild(row);
      return row;
    };
    P.tracks.forEach((t) => {
      const kit = instType(t) === 'drumkit' ? t.inst.kit : null;
      const pads = document.createElement('div');
      pads.className = 'arr-mix-pads';
      pads.dataset.track = String(t.eid);
      pads.hidden = !t.mixOpen;
      let fold = null;
      if (kit) {
        fold = document.createElement('button');
        fold.type = 'button';
        fold.className = 'arr-hbtn arr-mix-fold' + (t.mixOpen ? ' is-active' : '');
        fold.textContent = t.mixOpen ? '▾' : '▸';
        fold.setAttribute('aria-label', 'Show the pads of ' + t.name);
        fold.setAttribute('aria-expanded', String(!!t.mixOpen));
        fold.addEventListener('click', () => {
          t.mixOpen = !t.mixOpen;
          pads.hidden = !t.mixOpen;
          fold.textContent = t.mixOpen ? '▾' : '▸';
          fold.classList.toggle('is-active', t.mixOpen);
          fold.setAttribute('aria-expanded', String(t.mixOpen));
        });
      }
      const row = strip(box, INST_ICON[instType(t)] + ' ' + t.name, 'arr-mix-track', {
        color: t.color,
        fold,
        mute: t.mute,
        solo: t.solo,
        vol: t.gain,
        pan: t.pan,
        volMin: 0,
        volMax: 2,
        volStep: 0.01,
        setMute: (v) => ((t.mute = v), applyStrip(t), renderHeads(), dirty()),
        setSolo: (v) => ((t.solo = v), applyStrip(t), renderHeads(), dirty()),
        setVol: (v) => ((t.gain = v), call('session_strip_set', [t.eid, 0, v])),
        setPan: (v) => ((t.pan = v), call('session_strip_set', [t.eid, 1, v])),
      });
      row.dataset.track = String(t.eid);
      if (kit) {
        instUsedPads(kit).forEach((note) => {
          const pad = kit.pads[note];
          const prow = strip(pads, instNoteName(note) + ' ' + instPadName(kit, note), 'arr-mix-pad', {
            color: pad.color,
            mute: pad.mute,
            solo: pad.solo,
            vol: pad.volume,
            pan: pad.pan,
            volMin: INST_PAD.volume.min,
            volMax: INST_PAD.volume.max,
            volStep: 0.5,
            setMute: (v) => ((pad.mute = v ? 1 : 0), E.padSet(t.eid, note, 'mute', pad.mute), dirty()),
            setSolo: (v) => ((pad.solo = v ? 1 : 0), E.padSet(t.eid, note, 'solo', pad.solo), dirty()),
            setVol: (v) => ((pad.volume = v), E.padSet(t.eid, note, 'volume', v)),
            setPan: (v) => ((pad.pan = v), E.padSet(t.eid, note, 'pan', v)),
          });
          prow.dataset.note = String(note);
        });
        box.appendChild(pads);
      }
    });
    openSheet({ title: 'MIXER', content: box, onClose: () => renderHeads() });
  }

  // ---------- library / placing ----------
  function arm(item) {
    S.armed = item;
    armBar.hidden = !item;
    const where = !item ? '' : item.type === 'sample' ? 'an audio lane to place it, or the empty space below the tracks for a new SAMPLER track' : item.type === 'kit' ? 'a MIDI lane to load it there, or the empty space below the tracks for a new DRUM KIT track' : 'a MIDI lane to place it, or the empty space below the tracks for a new MIDI track';
    armTxt.textContent = item ? `“${item.name}”: tap ${where}` : '';
    renderHeads();
  }

  function openLibrary() {
    openDawLibrarySheet(lib, {
      tab: 'sample',
      pickLabel: 'USE',
      pick: (it) => arm(it),
    });
  }

  // A library item dropped on the empty space below the tracks makes its own track.
  async function dropNew(tick) {
    const a = S.armed;
    if (!a) return;
    if (a.type === 'sample') {
      if (await sampleTrack(a)) say('“' + a.name + '” is a SAMPLER on a new MIDI track.');
    } else if (a.type === 'kit') {
      await kitTrack(a);
    } else {
      const m = await lib.loadMidi(a.ref);
      if (!m) return say('That clip could not be read.');
      const t = await addTrack('midi', { name: a.name });
      if (!t) return;
      await addItem(t.eid, 'midi', { name: a.name, notes: m.notes, length: m.length }, tick, m.length);
      selectTrack(t);
    }
    arm(null);
  }

  async function placeArmed(eid, tick) {
    const a = S.armed;
    const t = trackOf(eid);
    if (!a || !t) return;
    if (a.type === 'kit') {
      if (!isMidi(t)) return say('Kits load on MIDI tracks: tap a MIDI lane or the empty space below the tracks.');
      await loadKit(t, a);
      arm(null);
      return;
    }
    const kind = a.type === 'sample' ? 'audio' : 'midi';
    if (!compatible(kind, t)) {
      say(kind === 'audio' ? 'Samples go on audio lanes, or on the empty space below the tracks for a SAMPLER.' : 'MIDI clips go on the synth or a MIDI track.');
      return;
    }
    if (kind === 'audio') await placeSample(eid, a.ref, a.name, tick);
    else {
      const m = await lib.loadMidi(a.ref);
      if (!m) return say('That clip could not be read.');
      await addItem(eid, 'midi', { name: a.name, notes: m.notes, length: m.length }, tick, m.length);
    }
  }

  async function placeSample(eid, ref, name, tick) {
    const s = await lib.loadSample(ref).catch(() => null);
    if (!s) return say('That sample could not be loaded.');
    const secs = s.chans[0].length / s.rate;
    const clip = { name, ref, seconds: secs, gain: 1, fadeIn: 0, fadeOut: 0, reverse: false, transpose: 0, warp: false, mode: 0, natural: true };
    return addItem(eid, 'audio', clip, tick, Math.max(1, secs * ticksPerSec()));
  }

  // Recorder takes and other PCM: saved to the library, then placed on an audio track at the playhead.
  async function addAudio(name, audio) {
    const chans = audio.r ? [audio.l, audio.r] : [audio.l];
    const ref = await lib.addSample(name, chans, audio.sampleRate, { tags: ['Recording'] });
    let t = P.tracks.find((x) => x.kind === 'audio');
    if (!t) t = await addTrack('audio');
    if (!t) return null;
    return placeSample(t.eid, ref, name, snapT(playTick()));
  }

  async function saveClipSlot() {
    const clip = engine.clipSlotTicks();
    const name = window.prompt('Name for the piano roll clip', 'Clip ' + new Date().toLocaleTimeString());
    if (!name) return null;
    const ref = await lib.addMidi(name.trim(), clip, { tags: ['Piano roll'] });
    say('“' + name + '” saved to the library.');
    return ref;
  }

  // ---------- transport ----------
  let lastState = null;
  const playTick = () => (lastState ? lastState[1] : 0);
  const isPlaying = () => engine.getParam(8) >= 0.5;

  async function togglePlay() {
    if (engine.ensureRunning) await Promise.resolve(engine.ensureRunning()).catch(() => {});
    if (R.on && isPlaying()) await stopRecord();
    engine.setParam(8, isPlaying() ? 0 : 1, false);
  }

  function seek(tick) {
    call('session_seek', [Math.max(0, tick)]);
    if (lastState) lastState[1] = tick;
    if (tick < S.scrollX * DAW_PPQN) S.scrollX = tick / DAW_PPQN;
    draw();
  }

  function setLoop(on, start, end) {
    if (start !== undefined) {
      P.loop.start = Math.max(0, Math.min(start, end));
      P.loop.end = Math.max(start, end);
    }
    P.loop.on = on && P.loop.end > P.loop.start;
    call('session_loop', [P.loop.on ? 1 : 0, P.loop.start, P.loop.end]);
    loopBtn.classList.toggle('is-active', P.loop.on);
    dirty();
    draw();
  }

  function applyMetro() {
    call('session_metronome', [P.metro.on ? 1 : 0, 0.6, P.metro.bpb]);
    clickBtn.classList.toggle('is-active', P.metro.on);
  }

  function setMetro(on) {
    P.metro.on = on;
    applyMetro();
    dirty();
  }

  // ---------- headers ----------
  function renderHeads() {
    heads.innerHTML = '';
    P.tracks.forEach((t) => {
      const row = document.createElement('div');
      row.className = 'arr-head' + (t.eid === S.selTrack ? ' is-selected' : '');
      row.dataset.track = String(t.eid);
      row.dataset.inst = instType(t);
      row.style.height = ARR_LANE + 'px';
      row.style.setProperty('--trk', t.color);
      const name = document.createElement('button');
      name.type = 'button';
      name.className = 'arr-head-name';
      name.innerHTML = `<span class="arr-name-txt"></span><span class="arr-meter"><i></i></span>`;
      name.querySelector('.arr-name-txt').textContent = t.name;
      name.setAttribute('aria-label', t.name + ' track menu');
      name.addEventListener('click', () => {
        selectTrack(t);
        trackMenu(t);
      });
      const top = document.createElement('div');
      top.className = 'arr-head-top';
      const chip = document.createElement('button');
      chip.type = 'button';
      chip.className = 'arr-inst';
      chip.dataset.inst = instType(t);
      chip.textContent = INST_ICON[instType(t)];
      chip.setAttribute('aria-label', t.kind === 'audio' ? 'Audio track' : 'Instrument ' + INST_LABEL[instType(t)] + ': tap to open, hold to change');
      let chipTimer = 0;
      let chipLong = false;
      chip.addEventListener('pointerdown', () => {
        chipLong = false;
        clearTimeout(chipTimer);
        if (!isMidi(t)) return;
        chipTimer = setTimeout(() => {
          chipLong = true;
          if (navigator.vibrate) navigator.vibrate(10);
          selectTrack(t);
          instrumentMenu(t);
        }, 500);
      });
      const chipEnd = () => clearTimeout(chipTimer);
      chip.addEventListener('pointerup', chipEnd);
      chip.addEventListener('pointercancel', chipEnd);
      chip.addEventListener('pointerleave', chipEnd);
      chip.addEventListener('contextmenu', (e) => e.preventDefault());
      chip.addEventListener('click', () => {
        if (chipLong) return;
        selectTrack(t);
        if (isMidi(t)) openDevice(t);
      });
      top.append(name, chip);
      const btns = document.createElement('div');
      btns.className = 'arr-head-btns';
      const tb = (label, cls, on, fn) => {
        const b = document.createElement('button');
        b.type = 'button';
        b.className = 'arr-hbtn ' + cls + (on ? ' is-active' : '');
        b.textContent = label;
        b.addEventListener('click', fn);
        btns.appendChild(b);
        return b;
      };
      tb('M', 'arr-mute', t.mute, () => {
        t.mute = !t.mute;
        applyStrip(t);
        renderHeads();
        dirty();
        draw();
      });
      tb('S', 'arr-solo', t.solo, () => {
        t.solo = !t.solo;
        applyStrip(t);
        renderHeads();
        dirty();
        draw();
      });
      if (isMidi(t)) {
        const ab = tb('●', 'arr-arm', t.armed, () => setArm(t, !t.armed));
        ab.setAttribute('aria-label', 'Arm ' + t.name + ' for recording');
        ab.setAttribute('aria-pressed', String(!!t.armed));
      }
      const vol = document.createElement('div');
      vol.className = 'arr-vol';
      vol.setAttribute('role', 'slider');
      vol.setAttribute('aria-label', t.name + ' volume');
      vol.tabIndex = 0;
      const volTxt = () => {
        const db = 20 * Math.log10(Math.max(1e-4, t.gain));
        vol.textContent = t.gain <= 0.0001 ? '−∞' : (db > 0 ? '+' : '') + db.toFixed(0);
        vol.style.setProperty('--v', String(Math.min(1, t.gain / 2)));
        vol.setAttribute('aria-valuenow', t.gain.toFixed(2));
      };
      volTxt();
      let vd = null;
      vol.addEventListener('pointerdown', (e) => {
        e.preventDefault();
        vd = { y: e.clientY, g: t.gain, at: performance.now() };
        try {
          vol.setPointerCapture(e.pointerId);
        } catch (_) {}
      });
      vol.addEventListener('pointermove', (e) => {
        if (!vd) return;
        t.gain = Math.max(0, Math.min(2, vd.g * Math.pow(10, (vd.y - e.clientY) / 120)));
        if (vd.g === 0 && vd.y - e.clientY > 4) t.gain = 0.05;
        call('session_strip_set', [t.eid, 0, t.gain]);
        volTxt();
      });
      const vEnd = () => {
        if (vd && performance.now() - vd.at < 250 && Math.abs(t.gain - vd.g) < 1e-3) {
          if (vol._tap && performance.now() - vol._tap < 350) {
            t.gain = 1;
            call('session_strip_set', [t.eid, 0, 1]);
            volTxt();
          }
          vol._tap = performance.now();
        }
        if (vd) dirty();
        vd = null;
      };
      vol.addEventListener('pointerup', vEnd);
      vol.addEventListener('pointercancel', vEnd);
      btns.appendChild(vol);
      row.append(top, btns);
      heads.appendChild(row);
    });
    if (S.armed) {
      const drop = document.createElement('div');
      drop.className = 'arr-drop-head';
      drop.style.height = ARR_DROP + 'px';
      drop.textContent = 'NEW TRACK';
      heads.appendChild(drop);
    }
    canvas.style.height = lanesH() + 'px';
    draw();
  }

  const lanesH = () => P.tracks.length * ARR_LANE + (S.armed ? ARR_DROP : 0);

  function trackMenu(t) {
    const box = document.createElement('div');
    box.className = 'arr-menu';
    const nameIn = document.createElement('input');
    nameIn.type = 'text';
    nameIn.className = 'arr-menu-input arr-track-rename';
    nameIn.value = t.name;
    nameIn.setAttribute('aria-label', 'Track name');
    nameIn.addEventListener('change', () => {
      t.name = nameIn.value.trim() || t.name;
      t.userNamed = true;
      renderHeads();
      dirty();
    });
    box.appendChild(nameIn);
    const sw = document.createElement('div');
    sw.className = 'arr-swatches';
    ARR_COLORS.forEach((c) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'arr-swatch' + (c === t.color ? ' is-active' : '');
      b.style.background = c;
      b.setAttribute('aria-label', 'Colour ' + c);
      b.addEventListener('click', () => {
        t.color = c;
        sw.querySelectorAll('.arr-swatch').forEach((x) => x.classList.toggle('is-active', x === b));
        renderHeads();
        dirty();
      });
      sw.appendChild(b);
    });
    box.appendChild(sw);
    const range = (label, min, max, step, val, fn) => {
      const l = document.createElement('label');
      l.className = 'arr-menu-range';
      l.innerHTML = `<span>${label}</span>`;
      const r = document.createElement('input');
      r.type = 'range';
      r.min = String(min);
      r.max = String(max);
      r.step = String(step);
      r.value = String(val);
      r.addEventListener('input', () => fn(Number(r.value)));
      r.addEventListener('change', dirty);
      l.appendChild(r);
      box.appendChild(l);
    };
    range('VOLUME', 0, 2, 0.01, t.gain, (v) => {
      t.gain = v;
      call('session_strip_set', [t.eid, 0, v]);
      renderHeads();
    });
    range('PAN', -1, 1, 0.01, t.pan, (v) => {
      t.pan = v;
      call('session_strip_set', [t.eid, 1, v]);
    });
    const opt = (label, cls, fn) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'arr-menu-btn ' + cls;
      b.textContent = label;
      b.addEventListener('click', () => {
        h.close();
        fn();
      });
      box.appendChild(b);
    };
    if (isMidi(t)) {
      const type = instType(t);
      if (type === 'sampler' || type === 'drumkit') opt('OPEN ' + INST_LABEL[type], 'arr-open-device', () => openDevice(t));
      opt('INSTRUMENT: ' + INST_LABEL[type] + ' …', 'arr-open-inst', () => instrumentMenu(t));
      opt(t.armed ? 'DISARM' : 'ARM FOR RECORDING', 'arr-menu-arm', () => setArm(t, !t.armed));
    }
    if (t.kind !== 'audio') {
      opt('PLACE PIANO ROLL CLIP AT PLAYHEAD', 'arr-place-slot', () => {
        const c = engine.clipSlotTicks();
        addItem(t.eid, 'midi', { name: 'Piano roll', notes: c.notes, length: c.length }, snapT(playTick()), c.length);
      });
      opt('EMPTY 1-BAR CLIP AT PLAYHEAD', 'arr-empty-clip', () => addItem(t.eid, 'midi', { name: 'Clip', notes: [], length: 3840 }, snapT(playTick()), 3840));
    }
    if (t.kind === 'synth') opt('SAVE PIANO ROLL CLIP TO LIBRARY', 'arr-save-slot', () => saveClipSlot());
    if (t.kind !== 'synth') opt('REMOVE TRACK', 'arr-remove-track is-danger', () => removeTrack(t));
    const h = openSheet({ title: 'TRACK · ' + t.name, content: box });
  }

  // ---------- clip menu ----------
  function clipMenu(it) {
    const t = trackOf(it.eid);
    const c = it.clip;
    const box = document.createElement('div');
    box.className = 'arr-menu arr-clip-menu';
    const title = document.createElement('div');
    title.className = 'arr-menu-note';
    box.appendChild(title);
    const info = () => {
      const bars = it.length / (DAW_PPQN * S.bpb);
      title.textContent = `${c.name} · ${bars.toFixed(2)} bars` + (it.kind === 'audio' ? ` · ${c.seconds.toFixed(2)} s source` : ` · ${c.notes.length} notes`);
    };
    info();
    const grid = document.createElement('div');
    grid.className = 'arr-menu-grid';
    box.appendChild(grid);
    const opt = (label, cls, fn, keep) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'arr-menu-btn ' + cls;
      b.textContent = label;
      b.addEventListener('click', async () => {
        if (!keep) h.close();
        await fn(b);
        info();
      });
      grid.appendChild(b);
      return b;
    };
    if (it.kind === 'audio') opt('OPEN CLIP EDITOR', 'arr-edit-audio', () => openItemEditor(it));
    opt('SPLIT AT PLAYHEAD', 'arr-split', () => splitItem(it, playTick()));
    opt('DUPLICATE', 'arr-dup', () => duplicateItem(it));
    const loopB = opt(it.looped ? 'LOOP ON' : 'LOOP OFF', 'arr-cliploop' + (it.looped ? ' is-active' : ''), async (b) => {
      await trim(it, it.start, it.length, it.offset, !it.looped);
      b.textContent = it.looped ? 'LOOP ON' : 'LOOP OFF';
      b.classList.toggle('is-active', it.looped);
    }, true);
    loopB.setAttribute('aria-pressed', String(it.looped));
    opt('REVERSE', 'arr-reverse' + (c.reverse ? ' is-active' : ''), async (b) => {
      await reverseItem(it);
      b.classList.toggle('is-active', !!c.reverse);
    }, true);
    opt('DELETE', 'arr-delete is-danger', () => removeItem(it));
    const tr = document.createElement('div');
    tr.className = 'arr-menu-row';
    const trLbl = document.createElement('span');
    trLbl.className = 'arr-menu-val';
    const trTxt = () => (trLbl.textContent = 'TRANSPOSE ' + ((c.transpose || 0) > 0 ? '+' : '') + (c.transpose || 0) + ' st');
    trTxt();
    [-12, -1, 1, 12].forEach((d) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'arr-menu-btn arr-tr';
      b.textContent = (d > 0 ? '+' : '−') + Math.abs(d);
      b.addEventListener('click', async () => {
        await transposeItem(it, d);
        trTxt();
      });
      tr.appendChild(b);
    });
    tr.insertBefore(trLbl, tr.children[2]);
    box.appendChild(tr);
    const range = (label, cls, min, max, step, val, fn) => {
      const l = document.createElement('label');
      l.className = 'arr-menu-range ' + cls;
      const s = document.createElement('span');
      const r = document.createElement('input');
      r.type = 'range';
      r.min = String(min);
      r.max = String(max);
      r.step = String(step);
      r.value = String(val);
      const txt = () => (s.textContent = label + ' ' + fn(Number(r.value), true));
      txt();
      r.addEventListener('input', () => {
        fn(Number(r.value));
        txt();
      });
      r.addEventListener('change', dirty);
      l.append(s, r);
      box.appendChild(l);
    };
    range('GAIN', 'arr-gain', -24, 12, 0.5, 20 * Math.log10(Math.max(1e-4, c.gain ?? 1)), (db, show) => {
      if (!show) {
        const g = Math.pow(10, db / 20);
        if (it.kind === 'audio') {
          c.gain = g;
          call('session_audio_clip_set', [it.ecl, 3, g]);
        } else {
          const k = g / (c.gain ?? 1);
          c.gain = g;
          c.notes.forEach((n) => (n.vel = Math.max(0.01, Math.min(1, n.vel * k))));
          writeMidi(it);
        }
      }
      return (db > 0 ? '+' : '') + db.toFixed(1) + ' dB';
    });
    if (it.kind === 'audio') {
      range('FADE IN', 'arr-fadein', 0, Math.min(10, c.seconds), 0.01, c.fadeIn, (v, show) => {
        if (!show) {
          c.fadeIn = v;
          call('session_audio_clip_set', [it.ecl, 4, v]);
        }
        return v.toFixed(2) + ' s';
      });
      range('FADE OUT', 'arr-fadeout', 0, Math.min(10, c.seconds), 0.01, c.fadeOut, (v, show) => {
        if (!show) {
          c.fadeOut = v;
          call('session_audio_clip_set', [it.ecl, 5, v]);
        }
        return v.toFixed(2) + ' s';
      });
      mountWarpPanel(box, { call, target: { kind: 'clip', clip: it.ecl }, model: it.clip, onChange: (w) => { it.clip.warp = w.on >= 0.5; it.clip.mode = w.mode | 0; it.clip.transpose = w.transpose; readMarkers(it).then(dirty); } });
    } else if (t) {
      const ed = document.createElement('div');
      ed.className = 'arr-menu-grid';
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'arr-menu-btn arr-edit-roll';
      b.textContent = 'EDIT IN PIANO ROLL';
      b.addEventListener('click', () => {
        h.close();
        openItemEditor(it);
      });
      ed.appendChild(b);
      box.appendChild(ed);
    }
    if (it.kind === 'midi') {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'arr-menu-btn arr-save-clip';
      b.textContent = 'SAVE TO LIBRARY';
      b.addEventListener('click', async () => {
        await lib.addMidi(c.name, { notes: c.notes, length: c.length });
        say('“' + c.name + '” saved to the library.');
      });
      grid.appendChild(b);
    }
    const h = openSheet({ title: 'CLIP', content: box, onClose: () => draw() });
  }

  function warpPanel(it) {
    const c = it.clip;
    const box = document.createElement('div');
    box.className = 'arr-warp';
    const row = document.createElement('div');
    row.className = 'arr-menu-row';
    const sw = document.createElement('button');
    sw.type = 'button';
    sw.className = 'arr-menu-btn arr-warp-switch';
    const modeSel = document.createElement('select');
    modeSel.className = 'arr-select arr-warp-mode';
    modeSel.setAttribute('aria-label', 'Warp mode');
    [['RE-PITCH', 0], ['BEATS', 1]].forEach(([t, v]) => {
      const o = document.createElement('option');
      o.value = String(v);
      o.textContent = t;
      modeSel.appendChild(o);
    });
    const half = document.createElement('button');
    half.type = 'button';
    half.className = 'arr-menu-btn arr-warp-half';
    half.textContent = '½×';
    const dbl = document.createElement('button');
    dbl.type = 'button';
    dbl.className = 'arr-menu-btn arr-warp-double';
    dbl.textContent = '2×';
    row.append(sw, modeSel, half, dbl);
    const note = document.createElement('div');
    note.className = 'arr-menu-note arr-warp-info';
    const mk = document.createElement('canvas');
    mk.className = 'arr-markers';
    box.append(row, note, mk);
    const paint = () => {
      sw.textContent = c.warp ? 'WARP ON' : 'WARP OFF';
      sw.classList.toggle('is-active', !!c.warp);
      sw.setAttribute('aria-pressed', String(!!c.warp));
      modeSel.value = String(c.mode || 0);
      modeSel.disabled = half.disabled = dbl.disabled = !c.warp;
      note.textContent = c.warp
        ? `Follows the song tempo · source tempo ${c.origBpm ? c.origBpm.toFixed(1) : '?'} BPM · ${c.markers ? c.markers.length / 2 : 0} markers`
        : 'Original tempo: the clip plays at its own speed whatever the song tempo is.';
      drawMarkers();
    };
    function drawMarkers() {
      const w = (mk.clientWidth || 300) | 0;
      const hh = 56;
      const dpr = Math.min(2, window.devicePixelRatio || 1);
      mk.width = w * dpr;
      mk.height = hh * dpr;
      const g = mk.getContext('2d');
      if (!g) return;
      g.setTransform(dpr, 0, 0, dpr, 0, 0);
      g.fillStyle = '#10161b';
      g.fillRect(0, 0, w, hh);
      const pk = peakCache.get(c.ref);
      if (pk) {
        g.strokeStyle = '#3d6f8a';
        g.beginPath();
        for (let x = 0; x < w; x++) {
          const v = pk[Math.floor((x / w) * pk.length)] || 0;
          g.moveTo(x + 0.5, hh / 2 - v * 24);
          g.lineTo(x + 0.5, hh / 2 + v * 24 + 1);
        }
        g.stroke();
      }
      if (!c.warp || !c.markers) return;
      const frames = c.seconds * (c.rate || 1);
      g.fillStyle = '#ffd34d';
      g.font = '9px sans-serif';
      for (let i = 0; i + 1 < c.markers.length; i += 2) {
        const x = frames > 0 ? (c.markers[i] / frames) * w : 0;
        g.fillRect(Math.round(x), 0, 1, hh);
        g.fillText((c.markers[i + 1] + 1).toFixed(2), Math.min(w - 26, x + 2), 10);
      }
    }
    const after = async () => {
      await readMarkers(it);
      const s = await lib.loadSample(c.ref).catch(() => null);
      if (s) c.rate = s.rate;
      dirty();
      paint();
    };
    sw.addEventListener('click', async () => {
      c.warp = !c.warp;
      c.markers = null;
      await call('session_audio_clip_set', [it.ecl, 10, c.warp ? 1 : 0]);
      await after();
    });
    modeSel.addEventListener('change', () => {
      c.mode = Number(modeSel.value);
      call('session_audio_clip_set', [it.ecl, 11, c.mode]);
      dirty();
    });
    half.addEventListener('click', async () => {
      await call('session_audio_clip_action', [it.ecl, 0]);
      await after();
    });
    dbl.addEventListener('click', async () => {
      await call('session_audio_clip_action', [it.ecl, 1]);
      await after();
    });
    requestAnimationFrame(paint);
    if (c.warp) after();
    return box;
  }

  // ---------- edits ----------
  const trim = (it, start, length, offset, looped) =>
    act('Trim clip', async () => {
      if (length <= 0) return;
      await call('session_place_trim', [it.pid, start, length, offset, looped ? 1 : 0]);
      if (it.kind === 'audio') it.clip.natural = false;
      await resync();
    });

  const move = (it, eid, start) =>
    act('Move clip', async () => {
      await call('session_place_move', [it.pid, eid, start]);
      await resync();
    });

  const copyClip = (c) => JSON.parse(JSON.stringify(c));

  const splitItem = (it, at) =>
    act('Split clip', async () => {
      const d = at - it.start;
      if (d <= 1 || d >= it.length - 1) {
        say('Put the playhead inside the clip to split it.');
        return null;
      }
      const right = { clip: copyClip(it.clip), start: at, length: it.length - d, offset: it.offset + d };
      await trim(it, it.start, d, it.offset, it.looped);
      return addItem(it.eid, it.kind, right.clip, right.start, right.length, right.offset, it.looped);
    });

  const duplicateItem = (it) => act('Duplicate clip', () => addItem(it.eid, it.kind, copyClip(it.clip), it.start + it.length, it.length, it.offset, it.looped));

  // ---------- selection, clipboard and time range ----------
  const isSel = (it) => S.sel === it || S.multi.has(it);
  const selItems = () => P.items.filter(isSel);
  const rowOf = (eid) => P.tracks.findIndex((t) => t.eid === eid);
  const overlaps = (it, a, b) => it.start < b - 1 && it.start + it.length > a + 1;
  const rangeEids = (r) => new Set(P.tracks.slice(r.r0, r.r1 + 1).map((t) => t.eid));
  const allEids = () => new Set(P.tracks.map((t) => t.eid));
  // Ticks of clip content before it would repeat.
  const contentTicks = (it) => {
    const c = it.clip;
    if (it.kind === 'midi') return c.length;
    return c.warp && c.origBpm ? c.seconds * (c.origBpm / 60) * DAW_PPQN : (c.seconds * ticksPerSec()) / Math.pow(2, (c.transpose || 0) / 12);
  };

  function select(it, add) {
    if (!add) {
      S.multi.clear();
      S.sel = it || null;
    } else if (it) {
      if (S.sel) S.multi.add(S.sel);
      if (S.multi.has(it)) {
        S.multi.delete(it);
        S.sel = [...S.multi].pop() || null;
      } else {
        S.multi.add(it);
        S.sel = it;
      }
    }
    if (it) S.range = null;
    paintCtx();
    draw();
  }

  function setMode(m) {
    S.multiMode = m === 'multi' ? !S.multiMode : false;
    S.rangeMode = m === 'range' ? !S.rangeMode : false;
    if (!S.multiMode) S.multi.clear();
    if (!S.rangeMode) S.range = null;
    say(S.multiMode ? 'Tap clips to add them to the selection, or drag a box over them.' : S.rangeMode ? 'Drag across the lanes to select a stretch of time.' : '');
    paintCtx();
    draw();
  }

  function copyPieces(items, a, b, baseRow) {
    const base = baseRow ?? Math.min(...items.map((it) => rowOf(it.eid)));
    return {
      span: b - a,
      entries: items.map((it) => {
        const s = Math.max(it.start, a);
        const e = Math.min(it.start + it.length, b);
        return { row: rowOf(it.eid) - base, kind: it.kind, clip: copyClip(it.clip), at: s - a, length: e - s, offset: it.offset + (s - it.start), looped: it.looped };
      }),
    };
  }

  function copySel() {
    const items = selItems();
    if (!items.length) return false;
    const a = Math.min(...items.map((it) => it.start));
    const b = Math.max(...items.map((it) => it.start + it.length));
    S.clipboard = copyPieces(items, a, b);
    say(items.length + (items.length === 1 ? ' clip copied.' : ' clips copied.'));
    paintCtx();
    return true;
  }

  function copyRange(r = S.range) {
    if (!r) return false;
    const eids = rangeEids(r);
    S.clipboard = copyPieces(P.items.filter((it) => eids.has(it.eid) && overlaps(it, r.a, r.b)), r.a, r.b, r.r0);
    say('Time selection copied.');
    paintCtx();
    return true;
  }

  // Empties [a, b) on the given tracks; clips that cross an edge keep their outer part.
  async function carve(eids, a, b) {
    for (const it of P.items.filter((x) => eids.has(x.eid) && overlaps(x, a, b))) {
      const end = it.start + it.length;
      const lp = it.looped ? 1 : 0;
      if (it.start >= a - 1 && end <= b + 1) {
        await call('session_clip_free', [it.kind === 'midi' ? 0 : 1, it.ecl]);
        P.items = P.items.filter((x) => x !== it);
        continue;
      }
      if (it.kind === 'audio') it.clip.natural = false;
      if (it.start < a && end > b) {
        const clip = copyClip(it.clip);
        await call('session_place_trim', [it.pid, it.start, a - it.start, it.offset, lp]);
        await addItem(it.eid, it.kind, clip, b, end - b, it.offset + (b - it.start), it.looped);
      } else if (it.start < a) await call('session_place_trim', [it.pid, it.start, a - it.start, it.offset, lp]);
      else await call('session_place_trim', [it.pid, b, end - b, it.offset + (b - it.start), lp]);
    }
    await resync();
  }

  async function cutAt(eids, tick) {
    for (const it of P.items.filter((x) => eids.has(x.eid) && x.start < tick - 1 && x.start + x.length > tick + 1)) await splitItem(it, tick);
  }

  async function shiftFrom(eids, from, delta) {
    for (const it of P.items.filter((x) => eids.has(x.eid) && x.start >= from - 1)) await call('session_place_move', [it.pid, it.eid, Math.max(0, it.start + delta)]);
    await resync();
  }

  async function pasteEntries(cb, tick, baseRow) {
    let n = 0;
    for (const e of cb.entries) {
      let t = P.tracks[baseRow + e.row];
      if (!t || !compatible(e.kind, t)) t = P.tracks.find((x) => compatible(e.kind, x));
      if (!t) continue;
      if (await addItem(t.eid, e.kind, copyClip(e.clip), tick + e.at, e.length, e.offset, e.looped)) n++;
    }
    return n;
  }

  const pasteAt = (tick) =>
    act('Paste', async () => {
      const cb = S.clipboard;
      if (!cb || !cb.entries.length) return say('Nothing to paste.');
      const n = await pasteEntries(cb, Math.max(0, tick), Math.max(0, rowOf(S.selTrack)));
      S.sel = null;
      say(n ? n + (n === 1 ? ' clip pasted at the playhead.' : ' clips pasted at the playhead.') : 'No track here can take the copied clips.');
      paintCtx();
      draw();
    });

  const deleteSel = () =>
    act('Delete clips', async () => {
      for (const it of selItems()) {
        await call('session_clip_free', [it.kind === 'midi' ? 0 : 1, it.ecl]);
        P.items = P.items.filter((x) => x !== it);
      }
      select(null);
      await resync();
    });

  const splitSel = () =>
    act('Split clips', async () => {
      const at = snapT(playTick());
      const hit = selItems().filter((it) => at > it.start + 1 && at < it.start + it.length - 1);
      if (!hit.length) return say('Put the playhead inside a selected clip to split it.');
      for (const it of hit) await splitItem(it, at);
    });

  const dupSel = () =>
    act('Duplicate clips', async () => {
      const items = selItems();
      if (!items.length) return;
      const a = Math.min(...items.map((it) => it.start));
      const b = Math.max(...items.map((it) => it.start + it.length));
      const base = Math.min(...items.map((it) => rowOf(it.eid)));
      await pasteEntries(copyPieces(items, a, b), b, base);
    });

  const muteItems = (items, on) =>
    act(on ? 'Mute clip' : 'Unmute clip', async () => {
      for (const it of items) {
        it.clip.mute = on;
        if (it.kind === 'audio') await call('session_audio_clip_ext_set', [it.ecl, 5, on ? 1 : 0]);
        else await call('session_midi_clip_mute', [it.ecl, on ? 1 : 0]);
      }
      dirty();
      paintCtx();
      draw();
    });

  const renameItem = (it, name) =>
    actLocal('Rename clip', () => {
      it.clip.name = name;
      draw();
    });

  const colourItems = (items, color) =>
    actLocal('Clip colour', () => {
      items.forEach((it) => {
        if (color) it.clip.color = color;
        else delete it.clip.color;
      });
      draw();
    });

  function colourSheet(items) {
    const sw = document.createElement('div');
    sw.className = 'arr-swatches arr-clip-swatches';
    [null, ...ARR_COLORS].forEach((c) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'arr-swatch' + (c ? '' : ' arr-swatch-track');
      if (c) b.style.background = c;
      else b.textContent = 'TRACK';
      b.setAttribute('aria-label', c ? 'Colour ' + c : 'Colour of the track');
      b.addEventListener('click', () => {
        h.close();
        colourItems(items, c);
      });
      sw.appendChild(b);
    });
    const h = openSheet({ title: 'CLIP COLOUR', content: sw });
  }

  const rangeOp = (name, fn) =>
    act(name, async () => {
      const r = S.range;
      if (!r || !(r.b > r.a)) return say('Drag a time selection first.');
      await fn(r, rangeEids(r));
      paintCtx();
      draw();
    });
  const rangeCut = () =>
    rangeOp('Cut time selection', async (r, eids) => {
      copyRange(r);
      await carve(eids, r.a, r.b);
    });
  const rangeDelete = () => rangeOp('Delete time selection', (r, eids) => carve(eids, r.a, r.b));
  const rangeSplit = () =>
    rangeOp('Split at selection edges', async (r, eids) => {
      await cutAt(eids, r.a);
      await cutAt(eids, r.b);
    });
  const rangeInsert = () =>
    rangeOp('Insert silence', async (r) => {
      await cutAt(allEids(), r.a);
      await shiftFrom(allEids(), r.a, r.b - r.a);
    });
  const rangeRipple = () =>
    rangeOp('Delete time', async (r) => {
      await carve(allEids(), r.a, r.b);
      await shiftFrom(allEids(), r.b, r.a - r.b);
      S.range = null;
    });
  const rangeDup = () =>
    rangeOp('Duplicate time', async (r, eids) => {
      const cb = copyPieces(P.items.filter((it) => eids.has(it.eid) && overlaps(it, r.a, r.b)), r.a, r.b, r.r0);
      await cutAt(allEids(), r.b);
      await shiftFrom(allEids(), r.b, r.b - r.a);
      await pasteEntries(cb, r.b, r.r0);
      S.range = { ...r, a: r.b, b: r.b + (r.b - r.a) };
    });

  // One clip from everything in [a, b) on each track: MIDI notes merged, audio rendered by the engine into a new sample.
  async function consolidate(eids, a, b) {
    let n = 0;
    for (const t of P.tracks.filter((x) => eids.has(x.eid))) {
      if (!P.items.some((it) => it.eid === t.eid && overlaps(it, a, b))) continue;
      await cutAt(new Set([t.eid]), a);
      await cutAt(new Set([t.eid]), b);
      const old = P.items.filter((it) => it.eid === t.eid && overlaps(it, a, b));
      const pid = (await call('session_consolidate', [t.eid, a, b])).value;
      if (pid < 0) continue;
      const pl = await call('session_place_list', [t.eid], { readPcm: 7 });
      let ecl = -1;
      for (let i = 0; i < pl.value && pl.pcm; i++) if (pl.pcm[i * 7] === pid) ecl = pl.pcm[i * 7 + 2];
      for (const it of old) await call('session_clip_free', [it.kind === 'midi' ? 0 : 1, it.ecl]);
      P.items = P.items.filter((it) => !old.includes(it));
      const name = (old[0] ? old[0].clip.name : t.name) + ' +';
      if (t.kind !== 'audio') {
        const rn = await call('session_midi_clip_read', [ecl], { readPcm: 6 });
        const notes = [];
        for (let k = 0; k < rn.value && rn.pcm; k++) notes.push({ start: rn.pcm[k * 6], len: rn.pcm[k * 6 + 1], pitch: rn.pcm[k * 6 + 2], vel: rn.pcm[k * 6 + 3], mute: rn.pcm[k * 6 + 4] >= 0.5, chance: rn.pcm[k * 6 + 5] });
        P.items.push({ id: P.nextId++, eid: t.eid, kind: 'midi', clip: { name, notes, length: b - a }, start: a, length: b - a, offset: 0, looped: false, pid, ecl });
      } else {
        const sid = (await call('session_audio_clip_get', [ecl, 0])).value;
        const frames = (await call('session_sample_info', [sid, 0])).value;
        const nch = (await call('session_sample_info', [sid, 1])).value;
        const rate = (await call('session_sample_info', [sid, 2])).value;
        const chans = [];
        for (let c = 0; c < nch && frames > 0; c++) {
          const d = new Float32Array(frames);
          for (let off = 0; off < frames; off += 65536) {
            const r = await call('session_sample_read', [sid, c, off, Math.min(65536, frames - off)], { readPcm: 1 });
            if (r.pcm) d.set(r.pcm, off);
          }
          chans.push(d);
        }
        await call('session_clip_free', [1, ecl]);
        await call('session_sample_free', [sid]);
        if (!chans.length) continue;
        const ref = await lib.addSample(name, chans, rate, { tags: ['Consolidated'] });
        await addItem(t.eid, 'audio', { name, ref, seconds: frames / rate, gain: 1, fadeIn: 0, fadeOut: 0, reverse: false, transpose: 0, warp: false, mode: 0, natural: false }, a, b - a);
      }
      n++;
    }
    await resync();
    return n;
  }
  const rangeConsolidate = () => rangeOp('Consolidate', async (r, eids) => say((await consolidate(eids, r.a, r.b)) ? 'Consolidated.' : 'Nothing in the selection to consolidate.'));

  function paintCtx() {
    ctxBar.innerHTML = '';
    const b = (label, cls, title, fn, on) => {
      const x = mkBtn(ctxBar, label, 'arr-ctx-btn ' + cls + (on ? ' is-active' : ''), title, fn);
      if (on != null) x.setAttribute('aria-pressed', String(!!on));
      return x;
    };
    b('SELECT', 'arr-mode-select', 'Select several clips: tap them or drag a box', () => setMode('multi'), S.multiMode);
    b('RANGE', 'arr-mode-range', 'Select time across the lanes by dragging', () => setMode('range'), S.rangeMode);
    if (S.clipboard) b('PASTE', 'arr-paste', 'Paste at the playhead', () => pasteAt(snapT(playTick())));
    const items = selItems();
    if (S.range) {
      b('CUT', 'arr-range-cut', 'Cut the time selection', rangeCut);
      b('COPY', 'arr-range-copy', 'Copy the time selection', () => copyRange());
      b('DELETE', 'arr-range-delete', 'Empty the time selection', rangeDelete);
      b('DUP TIME', 'arr-range-dup', 'Repeat the selected time after itself', rangeDup);
      b('INSERT SILENCE', 'arr-range-insert', 'Push everything from the selection start later by its length', rangeInsert);
      b('DELETE TIME', 'arr-range-ripple', 'Remove the selected time and close the gap', rangeRipple);
      b('SPLIT', 'arr-range-split', 'Split the clips at the selection edges', rangeSplit);
      b('CONSOLIDATE', 'arr-range-consolidate', 'Make one clip per track from the selection', rangeConsolidate);
      b('LOOP', 'arr-range-loop', 'Loop the selected time', () => setLoop(true, S.range.a, S.range.b));
    } else if (items.length) {
      const one = items.length === 1 ? items[0] : null;
      if (one) b('EDIT', 'arr-ctx-edit', 'Open the clip editor', () => openItemEditor(one));
      b('SPLIT', 'arr-ctx-split', 'Split at the playhead', splitSel);
      b('DUP', 'arr-ctx-dup', 'Duplicate', dupSel);
      b('COPY', 'arr-ctx-copy', 'Copy', copySel);
      b('CUT', 'arr-ctx-cut', 'Cut', () => copySel() && deleteSel());
      b('DEL', 'arr-ctx-delete is-danger', 'Delete', deleteSel);
      const muted = items.every((it) => it.clip.mute);
      b('MUTE', 'arr-ctx-mute', 'Mute or unmute the clip', () => muteItems(items, !muted), muted);
      if (one)
        b('NAME', 'arr-ctx-rename', 'Rename the clip', () => {
          const nm = (window.prompt('Clip name', one.clip.name) || '').trim();
          if (nm) renameItem(one, nm);
        });
      b('COLOUR', 'arr-ctx-colour', 'Clip colour', () => colourSheet(items));
      if (one) b('⋯', 'arr-ctx-more', 'More clip settings', () => clipMenu(one));
    }
  }

  // ---------- editors ----------
  const editorCtx = () => ({
    engine,
    lib,
    call,
    rawCall,
    act,
    say,
    bpm,
    dirty,
    draw,
    resync,
    trim,
    trackOf,
    item: (id) => P.items.find((x) => x.id === id),
    playTick,
    isPlaying,
    seek,
    togglePlay,
    snaps: ARR_SNAPS,
    colors: ARR_COLORS,
    bpb: () => S.bpb,
    undo: () => histStep(-1),
    redo: () => histStep(1),
    hist: () => ({ undo: H.undo, redo: H.redo, undoName: undoName(), redoName: redoName() }),
    readMarkers,
    renameItem,
    colourItems,
    muteItems,
    splitItem,
    carve: (it, a, b) => carve(new Set([it.eid]), a, b),
    cutAt: (it, tick) => cutAt(new Set([it.eid]), tick),
    shiftFrom: (it, from, d) => shiftFrom(new Set([it.eid]), from, d),
    consolidate: (it, a, b) => consolidate(new Set([it.eid]), a, b),
    copyRange: (it, a, b) => {
      S.clipboard = copyPieces(P.items.filter((x) => x.eid === it.eid && overlaps(x, a, b)), a, b, rowOf(it.eid));
      paintCtx();
    },
    paste: (it, tick) => {
      const cb = S.clipboard;
      return cb && cb.entries.length ? pasteEntries(cb, tick, rowOf(it.eid)) : 0;
    },
    hasClipboard: () => !!(S.clipboard && S.clipboard.entries.length),
    clipboardSpan: () => (S.clipboard ? S.clipboard.span : 0),
  });

  function openItemEditor(it) {
    const t = trackOf(it.eid);
    if (!t) return null;
    selectTrack(t, true);
    if (it.kind === 'audio') return openClipEditor(editorCtx(), it.id);
    return openMidiEditor(it, t);
  }

  // The piano roll of the CREATE tab, bound to one arrangement clip.
  function openMidiEditor(it0, t) {
    const id = it0.id;
    const live = () => P.items.find((x) => x.id === id);
    const push = (name, fn) =>
      act(name, async () => {
        const x = live();
        if (!x) return;
        fn(x);
        await writeMidi(x);
        dirty();
        draw();
      });
    seqBindClip({
      title: it0.clip.name + ' · ' + t.name,
      get: () => {
        const x = live();
        return x ? { notes: x.clip.notes, length: x.clip.length, ctl: x.clip.ctl || [], looped: x.looped, offset: x.offset, placed: x.length, name: x.clip.name } : null;
      },
      setNotes: (notes, name) => push(name || 'Edit notes', (x) => (x.clip.notes = notes)),
      setCtl: (ctl) => push('Controller lane', (x) => (x.clip.ctl = ctl)),
      setLength: (ticks) => push('Clip length', (x) => (x.clip.length = Math.max(DAW_PPQN / 4, ticks))),
      setPlacement: (o) => {
        const x = live();
        return x ? trim(x, x.start, Math.max(60, o.placed ?? x.length), Math.max(0, o.offset ?? x.offset), o.looped ?? x.looped) : null;
      },
      playTick: () => {
        const x = live();
        const p = playTick();
        if (!x || !isPlaying() || p < x.start || p > x.start + x.length) return -1;
        const l = p - x.start + x.offset;
        return x.looped && x.clip.length > 0 ? l % x.clip.length : l;
      },
      audition: (pitch, vel = 0.8) => engine.audition(t.eid, pitch, vel, 0.16),
      notesOp: (op, recs, a = 0, b = 0, c = 0) => rawCall('session_notes_op', [op, recs.length / 7, a, b, c], { pcm: recs, readPcm: 7 }),
      undo: () => histStep(-1),
      redo: () => histStep(1),
      hist: () => ({ undo: H.undo, redo: H.redo, undoName: undoName(), redoName: redoName() }),
      play: togglePlay,
      close: () => goTab && goTab('arrange'),
    });
    if (goTab) goTab('seq');
    return null;
  }

  async function reverseItem(it) {
    const c = it.clip;
    c.reverse = !c.reverse;
    if (it.kind === 'audio') call('session_audio_clip_set', [it.ecl, 6, c.reverse ? 1 : 0]);
    else {
      c.notes = c.notes.map((n) => ({ ...n, start: Math.max(0, c.length - n.start - n.len) })).sort((a, b) => a.start - b.start);
      await writeMidi(it);
    }
    dirty();
    draw();
  }

  async function transposeItem(it, d) {
    const c = it.clip;
    c.transpose = Math.max(-48, Math.min(48, (c.transpose || 0) + d));
    if (it.kind === 'audio') call('session_audio_clip_set', [it.ecl, 7, c.transpose]);
    else {
      c.notes.forEach((n) => (n.pitch = Math.max(0, Math.min(127, n.pitch + d))));
      await writeMidi(it);
    }
    dirty();
    draw();
  }

  // Unwarped audio keeps its own speed, so its natural length in ticks follows the tempo.
  let lastBpm = 0;
  function onTempo() {
    const b = bpm();
    if (b === lastBpm) return;
    lastBpm = b;
    P.items.forEach((it) => {
      if (it.kind === 'audio' && !it.clip.warp && it.clip.natural && it.offset === 0 && !it.looped) {
        call('session_place_trim', [it.pid, it.start, Math.max(1, it.clip.seconds * ticksPerSec()), 0, 0]);
      }
    });
    resync();
  }

  // ---------- drawing ----------
  const peakCache = new Map();
  function loadPeaks(ref) {
    if (peakCache.has(ref)) return;
    peakCache.set(ref, null);
    lib.loadSample(ref)
      .then((s) => {
        peakCache.set(ref, dawPeaks(s.chans, Math.min(4096, Math.max(64, Math.round(s.chans[0].length / 128)))));
        draw();
      })
      .catch(() => {});
  }

  const X = (tick) => (tick / DAW_PPQN - S.scrollX) * S.zoom;
  const T = (x) => (x / S.zoom + S.scrollX) * DAW_PPQN;

  function fitCanvas(cv, h) {
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    const w = cv.clientWidth || 260;
    if (cv.width !== Math.round(w * dpr) || cv.height !== Math.round(h * dpr)) {
      cv.width = Math.round(w * dpr);
      cv.height = Math.round(h * dpr);
    }
    const g = cv.getContext('2d');
    if (g) g.setTransform(dpr, 0, 0, dpr, 0, 0);
    return [g, w];
  }

  function gridStep() {
    const beatPx = S.zoom;
    if (beatPx * S.bpb < 28) return S.bpb * 4;
    if (beatPx < 12) return S.bpb;
    return 1;
  }

  function drawRuler() {
    const [g, w] = fitCanvas(ruler, ARR_RULER);
    if (!g) return;
    g.fillStyle = '#1b2229';
    g.fillRect(0, 0, w, ARR_RULER);
    if (P.loop.end > P.loop.start) {
      g.fillStyle = P.loop.on ? 'rgba(43,166,225,0.45)' : 'rgba(139,156,170,0.25)';
      g.fillRect(X(P.loop.start), 0, X(P.loop.end) - X(P.loop.start), 10);
    }
    g.font = '11px sans-serif';
    const step = gridStep();
    const b0 = Math.floor(S.scrollX / step) * step;
    for (let b = b0; X(b * DAW_PPQN) < w; b += step) {
      const x = Math.round(X(b * DAW_PPQN)) + 0.5;
      const isBar = b % S.bpb === 0;
      g.strokeStyle = isBar ? 'rgba(238,253,255,0.6)' : 'rgba(238,253,255,0.25)';
      g.beginPath();
      g.moveTo(x, isBar ? 12 : 24);
      g.lineTo(x, ARR_RULER);
      g.stroke();
      if (isBar) {
        g.fillStyle = 'rgba(238,253,255,0.85)';
        g.fillText(String(b / S.bpb + 1), x + 3, 24);
      }
    }
    const xp = X(playTick());
    g.fillStyle = '#eefdff';
    g.beginPath();
    g.moveTo(xp - 6, ARR_RULER - 8);
    g.lineTo(xp + 6, ARR_RULER - 8);
    g.lineTo(xp, ARR_RULER);
    g.fill();
  }

  function draw() {
    drawRuler();
    const hCss = Math.max(ARR_LANE, lanesH());
    const [g, w] = fitCanvas(canvas, hCss);
    if (!g) return;
    g.fillStyle = '#141a20';
    g.fillRect(0, 0, w, hCss);
    const step = gridStep();
    for (let b = Math.floor(S.scrollX / step) * step; X(b * DAW_PPQN) < w; b += step) {
      const x = Math.round(X(b * DAW_PPQN)) + 0.5;
      g.strokeStyle = b % S.bpb === 0 ? 'rgba(139,202,243,0.22)' : 'rgba(139,202,243,0.07)';
      g.beginPath();
      g.moveTo(x, 0);
      g.lineTo(x, hCss);
      g.stroke();
    }
    if (P.loop.on) {
      g.fillStyle = 'rgba(43,166,225,0.07)';
      g.fillRect(X(P.loop.start), 0, X(P.loop.end) - X(P.loop.start), hCss);
    }
    const anySolo = P.tracks.some((t) => t.solo);
    P.tracks.forEach((t, row) => {
      const y = row * ARR_LANE;
      g.strokeStyle = 'rgba(0,0,0,0.6)';
      g.beginPath();
      g.moveTo(0, y + 0.5);
      g.lineTo(w, y + 0.5);
      g.stroke();
      if (S.armed && compatible(S.armed.type === 'sample' ? 'audio' : 'midi', t)) {
        g.fillStyle = 'rgba(255,211,77,0.06)';
        g.fillRect(0, y, w, ARR_LANE);
      }
      if (t.eid === S.selTrack) {
        g.fillStyle = 'rgba(238,253,255,0.035)';
        g.fillRect(0, y, w, ARR_LANE);
      }
      const dim = t.mute || (anySolo && !t.solo);
      P.items.filter((it) => it.eid === t.eid).forEach((it) => drawItem(g, it, t, y, w, dim));
      if (R.on && t.armed) drawTake(g, t, y, w);
    });
    if (S.armed) {
      const y = P.tracks.length * ARR_LANE;
      g.fillStyle = 'rgba(255,211,77,0.10)';
      g.fillRect(0, y, w, ARR_DROP);
      g.setLineDash([6, 4]);
      g.strokeStyle = '#ffd34d';
      g.strokeRect(1.5, y + 2.5, w - 3, ARR_DROP - 5);
      g.setLineDash([]);
      g.fillStyle = '#ffd34d';
      g.font = '12px sans-serif';
      g.fillText('Tap here: “' + S.armed.name + '” on a new track', 10, y + ARR_DROP / 2 + 4);
    }
    if (S.range) {
      const ry = S.range.r0 * ARR_LANE;
      const rh = (S.range.r1 - S.range.r0 + 1) * ARR_LANE;
      g.fillStyle = 'rgba(255,211,77,0.16)';
      g.fillRect(X(S.range.a), ry, X(S.range.b) - X(S.range.a), rh);
      g.strokeStyle = '#ffd34d';
      g.strokeRect(Math.round(X(S.range.a)) + 0.5, ry + 0.5, Math.max(1, X(S.range.b) - X(S.range.a) - 1), rh - 1);
    }
    if (S.box) {
      g.fillStyle = 'rgba(238,253,255,0.10)';
      g.strokeStyle = '#eefdff';
      g.fillRect(S.box.x0, S.box.y0, S.box.x1 - S.box.x0, S.box.y1 - S.box.y0);
      g.strokeRect(S.box.x0 + 0.5, S.box.y0 + 0.5, S.box.x1 - S.box.x0, S.box.y1 - S.box.y0);
    }
    const xp = X(playTick());
    g.strokeStyle = '#eefdff';
    g.beginPath();
    g.moveTo(Math.round(xp) + 0.5, 0);
    g.lineTo(Math.round(xp) + 0.5, hCss);
    g.stroke();
    const st = lastState;
    timeLbl.textContent = R.on && R.state === 1 ? 'COUNT ' + Math.max(1, Math.ceil(R.left)) : fmtTick(playTick()) + (st ? `  ${Math.round(st[3])}` : '');
    playBtn.textContent = isPlaying() ? '■' : '▶';
    playBtn.classList.toggle('is-active', isPlaying());
    projName.textContent = P.name;
  }

  // Notes played so far in the running take.
  function drawTake(g, t, y, w) {
    if (R.state !== 2) return;
    const x0 = X(R.start);
    const x1 = Math.max(x0 + 2, X(playTick()));
    if (x1 < 0 || x0 > w) return;
    const top = y + 4;
    const h = ARR_LANE - 8;
    g.fillStyle = 'rgba(224,64,64,0.25)';
    g.fillRect(x0, top, x1 - x0, h);
    g.strokeStyle = '#e04040';
    g.strokeRect(x0 + 0.5, top + 0.5, x1 - x0 - 1, h - 1);
    const notes = R.pending.get(t.eid) || [];
    if (!notes.length) return;
    let lo = 127;
    let hi = 0;
    notes.forEach((n) => {
      lo = Math.min(lo, n.pitch);
      hi = Math.max(hi, n.pitch);
    });
    const nh = Math.max(2, (h - 8) / Math.max(12, hi - lo + 1));
    g.fillStyle = '#ffb4b4';
    notes.forEach((n) => g.fillRect(X(n.start), top + 4 + (hi - n.pitch) * nh, Math.max(2, X(n.start + n.len) - X(n.start)), nh - 1));
  }

  function fmtTick(t) {
    const beats = t / DAW_PPQN;
    return `${Math.floor(beats / S.bpb) + 1}.${(Math.floor(beats) % S.bpb) + 1}.${Math.floor((beats % 1) * 4) + 1}`;
  }

  function drawItem(g, it, t, y, w, dim) {
    const x0 = X(it.start);
    const x1 = X(it.start + it.length);
    if (x1 < 0 || x0 > w) return;
    const top = y + 4;
    const h = ARR_LANE - 8;
    const col = it.clip.color || t.color;
    const picked = isSel(it);
    g.globalAlpha = dim || it.clip.mute ? 0.35 : 1;
    g.fillStyle = col + '40';
    g.fillRect(x0, top, x1 - x0, h);
    g.save();
    g.beginPath();
    g.rect(x0, top, x1 - x0, h);
    g.clip();
    const c = it.clip;
    if (it.kind === 'audio') {
      const pk = peakCache.get(c.ref);
      if (pk) {
        g.strokeStyle = col;
        g.beginPath();
        const mid = top + h / 2 + 6;
        const srcTicks = c.warp && c.origBpm ? c.seconds * (c.origBpm / 60) * DAW_PPQN : c.seconds * ticksPerSec() / Math.pow(2, (c.transpose || 0) / 12);
        for (let x = Math.max(0, Math.floor(x0)); x < Math.min(w, x1); x++) {
          let local = T(x) - it.start + it.offset;
          if (it.looped && srcTicks > 0) local %= srcTicks;
          let f = srcTicks > 0 ? local / srcTicks : 2;
          if (f < 0 || f >= 1) continue;
          if (c.reverse) f = 1 - f;
          const v = pk[Math.floor(f * pk.length)] || 0;
          g.moveTo(x + 0.5, mid - v * (h / 2 - 10));
          g.lineTo(x + 0.5, mid + v * (h / 2 - 10) + 1);
        }
        g.stroke();
      }
    } else if (c.notes.length) {
      let lo = 127;
      let hi = 0;
      c.notes.forEach((n) => {
        lo = Math.min(lo, n.pitch);
        hi = Math.max(hi, n.pitch);
      });
      const span = Math.max(12, hi - lo + 1);
      const nh = Math.max(2, (h - 20) / span);
      g.fillStyle = col;
      const reps = it.looped && c.length > 0 ? Math.ceil((it.length + it.offset) / c.length) : 1;
      for (let k = 0; k < reps; k++) {
        c.notes.forEach((n) => {
          if (n.mute) return;
          const s = it.start - it.offset + k * c.length + n.start;
          if (s + n.len <= it.start || s >= it.start + it.length) return;
          const nx = X(Math.max(s, it.start));
          const nx1 = X(Math.min(s + n.len, it.start + it.length));
          g.fillRect(nx, top + 16 + (hi - n.pitch) * nh, Math.max(1, nx1 - nx - 1), nh - 1);
        });
      }
    }
    g.fillStyle = '#eefdff';
    g.font = '11px sans-serif';
    g.fillText((c.mute ? 'M · ' : '') + (c.warp ? 'W · ' : '') + (it.looped ? '⟲ ' : '') + c.name, Math.max(x0, 0) + 4, top + 12);
    g.restore();
    g.lineWidth = picked ? 2 : 1;
    g.strokeStyle = picked ? '#eefdff' : col;
    g.strokeRect(x0 + 0.5, top + 0.5, Math.max(1, x1 - x0 - 1), h - 1);
    if (picked) {
      g.fillStyle = '#eefdff';
      g.fillRect(x0, top + h / 2 - 12, 4, 24);
      g.fillRect(x1 - 4, top + h / 2 - 12, 4, 24);
    }
    g.lineWidth = 1;
    g.globalAlpha = 1;
  }

  function zoomBy(k, anchorX) {
    const ax = anchorX ?? (canvas.clientWidth || 260) / 2;
    const beat = S.scrollX + ax / S.zoom;
    S.zoom = Math.max(3, Math.min(240, S.zoom * k));
    S.scrollX = Math.max(0, beat - ax / S.zoom);
    draw();
  }

  // ---------- gestures ----------
  const pts = new Map();
  let gest = null;
  const local = (e, el) => {
    const r = el.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  };

  function hitItem(x, y) {
    const row = Math.floor(y / ARR_LANE);
    const t = P.tracks[row];
    if (!t) return null;
    const tick = T(x);
    const its = P.items.filter((it) => it.eid === t.eid && tick >= it.start && tick <= it.start + it.length);
    const it = its[its.length - 1];
    if (!it) return { t, it: null };
    const w = X(it.start + it.length) - X(it.start);
    const edge = Math.min(18, w / 3);
    let zone = 'body';
    if (x - X(it.start) < edge) zone = 'left';
    else if (X(it.start + it.length) - x < edge) zone = 'right';
    return { t, it, zone };
  }

  function startPinch() {
    const [a, b] = [...pts.values()];
    gest = {
      kind: 'pinch',
      d0: Math.hypot(a.x - b.x, a.y - b.y) || 1,
      mx: (a.x + b.x) / 2,
      my: (a.y + b.y) / 2,
      z0: S.zoom,
      s0: S.scrollX,
      top0: scroller.scrollTop,
    };
    clearTimeout(pressTimer);
  }

  let pressTimer = 0;
  canvas.addEventListener('pointerdown', (e) => {
    const p = local(e, canvas);
    pts.set(e.pointerId, p);
    try {
      canvas.setPointerCapture(e.pointerId);
    } catch (_) {}
    if (pts.size === 2) {
      if (gest && gest.it && gest.moved) commitDrag(gest);
      startPinch();
      return;
    }
    if (pts.size > 2) return;
    const h = hitItem(p.x, p.y);
    gest = { kind: 'press', x0: p.x, y0: p.y, s0: S.scrollX, top0: scroller.scrollTop, hit: h, it: h && h.it, moved: false, at: performance.now() };
    if (gest.it && !S.rangeMode) {
      const g0 = gest;
      pressTimer = setTimeout(() => {
        if (gest === g0 && !g0.moved) {
          g0.kind = 'done';
          if (navigator.vibrate) navigator.vibrate(10);
          if (S.multiMode) return select(g0.it, true);
          S.multiMode = true;
          S.rangeMode = false;
          S.range = null;
          S.multi.clear();
          S.sel = null;
          select(g0.it, true);
          say('Tap more clips to add them to the selection.');
        }
      }, 500);
    }
  });

  canvas.addEventListener('pointermove', (e) => {
    if (!pts.has(e.pointerId)) return;
    const p = local(e, canvas);
    pts.set(e.pointerId, p);
    if (!gest) return;
    if (gest.kind === 'pinch' && pts.size >= 2) {
      const [a, b] = [...pts.values()];
      const d = Math.hypot(a.x - b.x, a.y - b.y) || 1;
      const mx = (a.x + b.x) / 2;
      const my = (a.y + b.y) / 2;
      const beat = gest.s0 + gest.mx / gest.z0;
      S.zoom = Math.max(3, Math.min(240, (gest.z0 * d) / gest.d0));
      S.scrollX = Math.max(0, beat - mx / S.zoom);
      scroller.scrollTop = gest.top0 - (my - gest.my);
      draw();
      return;
    }
    if (!['press', 'drag', 'range', 'box'].includes(gest.kind)) return;
    const dx = p.x - gest.x0;
    const dy = p.y - gest.y0;
    if (!gest.moved && Math.hypot(dx, dy) < 8) return;
    if (!gest.moved) {
      gest.moved = true;
      clearTimeout(pressTimer);
      gest.kind = S.rangeMode ? 'range' : S.multiMode && !gest.it ? 'box' : 'drag';
      if (gest.it) gest.orig = { eid: gest.it.eid, start: gest.it.start, length: gest.it.length, offset: gest.it.offset };
      if (gest.kind === 'drag' && gest.it && gest.hit.zone === 'body' && isSel(gest.it) && selItems().length > 1) {
        gest.group = selItems().map((x) => ({ it: x, eid: x.eid, start: x.start, row: rowOf(x.eid) }));
      }
    }
    const rowAt = (y) => Math.max(0, Math.min(P.tracks.length - 1, Math.floor(y / ARR_LANE)));
    if (gest.kind === 'range') {
      const t0 = Math.max(0, snapT(T(gest.x0)));
      const t1 = Math.max(0, snapT(T(p.x)));
      S.range = { a: Math.min(t0, t1), b: Math.max(t0, t1), r0: Math.min(rowAt(gest.y0), rowAt(p.y)), r1: Math.max(rowAt(gest.y0), rowAt(p.y)) };
      S.sel = null;
      S.multi.clear();
      draw();
      return;
    }
    if (gest.kind === 'box') {
      S.box = { x0: gest.x0, y0: gest.y0, x1: p.x, y1: p.y };
      draw();
      return;
    }
    if (gest.group) {
      const dt = (dx / S.zoom) * DAW_PPQN;
      const lead = gest.group.find((m) => m.it === gest.it);
      const shift = Math.max(-Math.min(...gest.group.map((m) => m.start)), snapT(lead.start + dt) - lead.start);
      const dRow = rowAt(p.y) - rowAt(gest.y0);
      const ok = gest.group.every((m) => P.tracks[m.row + dRow] && compatible(m.it.kind, P.tracks[m.row + dRow]));
      gest.group.forEach((m) => {
        m.it.start = m.start + shift;
        if (ok) m.it.eid = P.tracks[m.row + dRow].eid;
      });
      draw();
      return;
    }
    const it = gest.it;
    if (!it) {
      S.scrollX = Math.max(0, gest.s0 - dx / S.zoom);
      scroller.scrollTop = gest.top0 - dy;
      draw();
      return;
    }
    const o = gest.orig;
    const dt = (dx / S.zoom) * DAW_PPQN;
    if (gest.hit.zone === 'body') {
      it.start = Math.max(0, snapT(o.start + dt));
      const row = Math.max(0, Math.min(P.tracks.length - 1, Math.floor(p.y / ARR_LANE)));
      const t = P.tracks[row];
      if (t && compatible(it.kind, t)) it.eid = t.eid;
    } else if (gest.hit.zone === 'left') {
      const ns = Math.max(Math.max(0, o.start - o.offset), Math.min(o.start + o.length - 60, snapT(o.start + dt)));
      it.start = ns;
      it.offset = o.offset + (ns - o.start);
      it.length = o.length - (ns - o.start);
    } else {
      it.length = Math.max(60, snapT(o.start + o.length + dt) - o.start);
    }
    draw();
  });

  function commitDrag(g0) {
    const it = g0.it;
    const o = g0.orig;
    if (g0.group) {
      act('Move clips', async () => {
        for (const m of g0.group) await call('session_place_move', [m.it.pid, m.it.eid, m.it.start]);
        await resync();
      });
      return;
    }
    if (!it || !o) return;
    if (g0.hit.zone === 'body') {
      if (it.eid !== o.eid || it.start !== o.start) move(it, it.eid, it.start);
    } else {
      // Dragging the right edge past the end of the content repeats the clip.
      const extend = g0.hit.zone === 'right' && it.length > o.length && it.offset + it.length > contentTicks(it) + 1;
      trim(it, it.start, it.length, it.offset, it.looped || extend);
    }
  }

  const endPointer = (e) => {
    if (!pts.has(e.pointerId)) return;
    pts.delete(e.pointerId);
    clearTimeout(pressTimer);
    if (!gest) return;
    if (gest.kind === 'pinch') {
      if (pts.size === 0) gest = null;
      else gest = { kind: 'done' };
      return;
    }
    if (pts.size > 0) return;
    const g0 = gest;
    gest = null;
    if (g0.kind === 'drag') {
      commitDrag(g0);
      return;
    }
    if (g0.kind === 'range') {
      if (S.range && !(S.range.b > S.range.a)) S.range = null;
      paintCtx();
      draw();
      return;
    }
    if (g0.kind === 'box') {
      const bx = S.box;
      S.box = null;
      if (bx) {
        const [xa, xb] = [Math.min(bx.x0, bx.x1), Math.max(bx.x0, bx.x1)];
        const [ra, rb] = [Math.floor(Math.min(bx.y0, bx.y1) / ARR_LANE), Math.floor(Math.max(bx.y0, bx.y1) / ARR_LANE)];
        S.multi.clear();
        P.items.forEach((it) => {
          const row = rowOf(it.eid);
          if (row >= ra && row <= rb && X(it.start) < xb && X(it.start + it.length) > xa) S.multi.add(it);
        });
        S.sel = [...S.multi].pop() || null;
      }
      paintCtx();
      draw();
      return;
    }
    if (g0.kind !== 'press' || e.type === 'pointercancel') return;
    if (S.rangeMode) {
      S.range = null;
      paintCtx();
      draw();
      return;
    }
    if (g0.it) {
      if (g0.hit.t) selectTrack(g0.hit.t, true);
      if (S.multiMode) select(g0.it, true);
      else if (S.sel === g0.it && !S.multi.size) openItemEditor(g0.it);
      else select(g0.it);
      return;
    }
    S.sel = null;
    S.multi.clear();
    paintCtx();
    if (S.armed && g0.hit && g0.hit.t) placeArmed(g0.hit.t.eid, Math.max(0, snapT(T(g0.x0))));
    else if (S.armed && !g0.hit && g0.y0 >= P.tracks.length * ARR_LANE) dropNew(Math.max(0, snapT(T(g0.x0))));
    else if (g0.hit && g0.hit.t) selectTrack(g0.hit.t);
    else draw();
  };
  canvas.addEventListener('pointerup', endPointer);
  canvas.addEventListener('pointercancel', endPointer);
  canvas.addEventListener('contextmenu', (e) => e.preventDefault());

  let rg = null;
  ruler.addEventListener('pointerdown', (e) => {
    const p = local(e, ruler);
    try {
      ruler.setPointerCapture(e.pointerId);
    } catch (_) {}
    rg = { x0: p.x, t0: Math.max(0, snapT(T(p.x))), moved: false };
  });
  ruler.addEventListener('pointermove', (e) => {
    if (!rg) return;
    const p = local(e, ruler);
    if (!rg.moved && Math.abs(p.x - rg.x0) < 10) return;
    rg.moved = true;
    const t1 = Math.max(0, snapT(T(p.x)));
    if (t1 !== rg.t0) setLoop(true, Math.min(rg.t0, t1), Math.max(rg.t0, t1));
  });
  const rEnd = () => {
    if (rg && !rg.moved) seek(rg.t0);
    rg = null;
  };
  ruler.addEventListener('pointerup', rEnd);
  ruler.addEventListener('pointercancel', () => (rg = null));

  // ---------- frame loop ----------
  let raf = 0;
  function frame() {
    raf = 0;
    if (!root.isConnected || root.offsetParent === null) return;
    const st = engine.getSessionState();
    if (st) {
      lastState = st;
      P.tracks.forEach((t) => {
        const o = 12 + t.eid * 8;
        const pk = Math.max(st[o + 2] || 0, st[o + 3] || 0);
        const m = heads.querySelector(`.arr-head[data-track="${t.eid}"] .arr-meter i`);
        if (m) m.style.width = Math.min(100, pk * 100) + '%';
      });
      if (st[0] >= 0.5) {
        const w = canvas.clientWidth || 260;
        const xp = X(st[1]);
        if (xp > w * 0.9 || xp < 0) S.scrollX = Math.max(0, st[1] / DAW_PPQN - (w * 0.1) / S.zoom);
      }
    }
    onTempo();
    if (R.on) pollRecord();
    draw();
    if (R.on || isPlaying() || (st && st[0] >= 0.5)) raf = requestAnimationFrame(frame);
  }
  function kick() {
    if (!raf) raf = requestAnimationFrame(frame);
  }
  window.addEventListener('resize', () => {
    draw();
    kick();
  });
  document.addEventListener('visibilitychange', kick);
  engine.on('param', (id) => {
    if (id === 8 || id === 1) kick();
  });
  setInterval(kick, 500);
  window.addEventListener('arrange-show', () => {
    renderHeads();
    kick();
  });

  // ---------- project ----------
  function serialize() {
    return {
      v: 2,
      id: P.id,
      name: P.name,
      bpm: bpm(),
      loop: { ...P.loop },
      metro: { ...P.metro },
      rec: { ...P.rec },
      selTrack: S.selTrack,
      tracks: P.tracks.map((t) => ({ eid: t.eid, kind: t.kind, name: t.name, userNamed: !!t.userNamed, color: t.color, gain: t.gain, pan: t.pan, mute: t.mute, solo: t.solo, armed: !!t.armed, inst: t.inst, stash: t.stash })),
      items: P.items.map((it) => ({ eid: it.eid, kind: it.kind, start: it.start, length: it.length, offset: it.offset, looped: it.looped, clip: it.clip })),
    };
  }

  async function clearSession() {
    for (const it of P.items) await call('session_clip_free', [it.kind === 'midi' ? 0 : 1, it.ecl]);
    for (const t of P.tracks) if (t.kind !== 'synth') await call('session_track_remove', [t.eid]);
    await call('session_strip_set', [0, 0, 1]);
    await call('session_strip_set', [0, 1, 0]);
    await call('session_strip_set', [0, 2, 0]);
    await call('session_strip_set', [0, 3, 0]);
    P = blankProject();
    S.sel = null;
    S.multi.clear();
    S.range = null;
    S.selTrack = 0;
    R.on = false;
    E.select(0);
  }

  async function load(doc) {
    restoring = true;
    try {
      await clearSession();
      if (!doc || !Array.isArray(doc.tracks)) return;
      P.id = doc.id || '';
      P.name = doc.name || 'Untitled';
      const map = new Map([[0, 0]]);
      const synth = doc.tracks.find((t) => t.kind === 'synth');
      if (synth) {
        Object.assign(P.tracks[0], { name: synth.name, color: synth.color, gain: synth.gain ?? 1, pan: synth.pan ?? 0, mute: !!synth.mute, solo: !!synth.solo });
        applyStrip(P.tracks[0]);
      }
      for (const t of doc.tracks) {
        if (t.kind === 'synth') continue;
        // Projects of the earlier format hold sampler tracks: pads become a DRUM KIT, a keyed sample a SAMPLER.
        const nt = t.kind === 'sampler' ? await addTrack('midi', { ...t, inst: instFromLegacy(t.sampler) }) : await addTrack(t.kind, t);
        if (!nt) continue;
        map.set(t.eid, nt.eid);
        if (t.armed) setArm(nt, true);
      }
      for (const it of doc.items || []) {
        if (!map.has(it.eid)) continue;
        const x = { id: P.nextId++, eid: map.get(it.eid), kind: it.kind, clip: it.clip, start: it.start, length: it.length, offset: it.offset || 0, looped: !!it.looped, pid: -1, ecl: -1 };
        if (await realise(x)) P.items.push(x);
      }
      P.loop = { ...P.loop, ...(doc.loop || {}) };
      setLoop(P.loop.on, P.loop.start, P.loop.end);
      P.metro = { ...P.metro, ...(doc.metro || {}) };
      S.bpb = P.metro.bpb;
      bpbSel.value = String(P.metro.bpb);
      applyMetro();
      P.rec = { ...P.rec, ...(doc.rec || {}) };
      countSel.value = String(P.rec.countIn);
      quantSel.value = String(P.rec.quant);
      E.recordSet(0, P.rec.countIn);
      E.recordSet(1, P.rec.quant);
      selectTrack(trackOf(map.get(doc.selTrack ?? 0) ?? 0) || P.tracks[0], true);
    } finally {
      restoring = false;
      renderHeads();
      await syncFromEngine();
      await histReset();
    }
  }

  async function newProject() {
    await load(null);
    P.id = '';
    P.name = 'Untitled';
    renderHeads();
    dirty();
  }

  async function saveAs(name) {
    const nm = (name || window.prompt('Project name', P.name) || '').trim();
    if (!nm) return null;
    P.name = nm;
    P.id = Date.now().toString(36);
    const doc = serialize();
    await dawWriteJson('project-' + P.id + '.json', doc);
    const idx = (await dawReadJson(ARR_INDEX, [])) || [];
    idx.unshift({ id: P.id, name: nm, saved: Date.now() });
    await dawWriteJson(ARR_INDEX, idx);
    await dawWriteJson(ARR_CURRENT, doc);
    say('Project “' + nm + '” saved.');
    draw();
    return P.id;
  }

  async function openProject(id) {
    const doc = await dawReadJson('project-' + id + '.json');
    if (!doc) return say('That project could not be read.');
    await load(doc);
    dirty();
    say('Project “' + P.name + '” opened.');
  }

  async function openProjectSheet() {
    const idx = (await dawReadJson(ARR_INDEX, [])) || [];
    const box = document.createElement('div');
    box.className = 'arr-menu';
    if (!idx.length) {
      const e = document.createElement('div');
      e.className = 'arr-menu-note';
      e.textContent = 'No saved projects yet: use SAVE AS.';
      box.appendChild(e);
    }
    idx.forEach((p) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'arr-menu-btn arr-open-item';
      b.textContent = p.name + ' · ' + new Date(p.saved).toLocaleString();
      b.addEventListener('click', () => {
        h.close();
        openProject(p.id);
      });
      box.appendChild(b);
    });
    const h = openSheet({ title: 'OPEN PROJECT', content: box });
  }

  function projectControls() {
    const el = document.createElement('div');
    el.className = 'arr-project-row';
    const lbl = document.createElement('span');
    lbl.className = 'arr-project-lbl';
    lbl.textContent = 'SONG PROJECT';
    el.appendChild(lbl);
    mkBtn(el, 'NEW', 'arr-proj-new', 'New project', () => {
      if (window.confirm('Start a new empty project? The current one stays only if it was saved.')) newProject();
    });
    mkBtn(el, 'SAVE AS', 'arr-proj-save', 'Save project as', () => saveAs());
    mkBtn(el, 'OPEN', 'arr-proj-open', 'Open project', () => openProjectSheet());
    return el;
  }

  renderHeads();
  paintCtx();
  const ready = dawReadJson(ARR_CURRENT)
    .then((doc) => (doc ? load(doc) : histReset()))
    .catch(() => {})
    .then(() => kick());

  return {
    root,
    ready,
    show() {
      renderHeads();
      kick();
    },
    addAudio,
    addTrack,
    loadKit: (t, kitId) => loadKit(t, typeof kitId === 'string' ? DAW_FACTORY_KITS.find((k) => k.id === kitId) : kitId),
    setInstrument,
    selectTrack,
    setArm,
    toggleRecord,
    openDevice,
    openMixer,
    slicesToKit,
    slicesToClip,
    dropNew,
    placeSample,
    placeArmed,
    saveClipSlot,
    newProject,
    saveAs,
    openProject,
    projectControls,
    serialize,
    sync: syncFromEngine,
    split: splitItem,
    duplicate: duplicateItem,
    remove: removeItem,
    undo: () => histStep(-1),
    redo: () => histStep(1),
    history: () => ({ undo: H.undo, redo: H.redo, undoName: undoName(), redoName: redoName() }),
    act,
    select,
    setMode,
    openEditor: openItemEditor,
    copySel,
    pasteAt,
    deleteSel,
    dupSel,
    splitSel,
    muteItems,
    renameItem,
    colourItems,
    consolidate,
    range: { cut: rangeCut, copy: copyRange, del: rangeDelete, dup: rangeDup, insert: rangeInsert, ripple: rangeRipple, split: rangeSplit, consolidate: rangeConsolidate },
    trim,
    move,
    arm,
    state: () => P,
    view: S,
    draw,
  };
}
