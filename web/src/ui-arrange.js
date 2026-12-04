// SONG page: transport, arrangement (track headers + lanes of coloured clips), action bar and the docked detail panel.
import { openSheet } from './ui-shell.js';
import { DAW_FACTORY_KITS } from './daw-library.js';
import { openInstSamplerSheet } from './ui-inst-sampler.js';
import { openInstDrumKitSheet } from './ui-inst-drumkit.js';
import { openClipEditor } from './ui-clip-editor.js';
import { applyWarpOpts } from './ui-warp.js';
import {
  INST_TYPES,
  INST_LABEL,
  INST_ICON,
  INST_REASON,
  INST_COUNT_IN,
  INST_SLICE_BASE,
  INST_LAYER,
  instNew,
  instNewKit,
  instNewPad,
  instNewLayer,
  instFromLegacy,
  instKitFromLibrary,
  instUsedPads,
  instApplySampler,
  instApplyKit,
} from './daw-inst.js';
import { dawReadJson, dawWriteJson } from './daw-store.js';
import { DAW_PPQN, dawPeaks } from './daw-core.js';
import { arrApi, ARR_READS, ARR_REC_QUANT, ARR_AUTO_OP } from './daw-arr-api.js';
import { ARR_PALETTE, arrColorIndex, arrSheetMenu, arrSwatches, arrAskName, arrMidiFile, arrDownload, arrPress, arrFmtPos, arrBtn } from './ui-arr-kit.js';
import { arrTransport } from './ui-arr-transport.js';
import { mountMixPage } from './ui-mixer.js';
import { mountMarkers, mkDrawRuler } from './ui-markers.js';
import { arrDetail, ARR_DETAIL_BAR } from './ui-arr-detail.js';
import { ARR_ROW_H, ARR_HEAD_W, arrX, arrT, arrGridBeats, arrDrawRuler, arrDrawLane } from './ui-arr-draw.js';
import { mountRoll } from './ui-roll.js';
import { mountDeviceChain } from './ui-devices.js';
import { openBrowser, closeBrowser, isBrowserOpen } from './ui-browser.js';
import { mountAutoLanes } from './ui-arr-auto.js';
import { installScaleCtx, songScaleButton, midiToolsTransportItems, convertMenuItems, openGroovePool, openScalePicker } from './ui-miditools.js';

const ARR_CURRENT = 'project-current.json';
const ARR_INDEX = 'projects.json';
// Grid choices: [label, ticks]; 0 = adaptive (follows the zoom).
const ARR_GRIDS = [
  ['ADAPTIVE', 0],
  ['BAR', 3840],
  ['1/4', 960],
  ['1/8', 480],
  ['1/16', 240],
  ['1/32', 120],
  ['OFF', -1],
];

export function mountArrange(parent, engine, { lib, goTab } = {}) {
  const S = {
    zoom: 24,
    scroll: 0,
    grid: 0,
    selClips: new Set(),
    selTrack: 0,
    selKind: 'track',
    range: null,
    clipboard: null,
    selectTool: false,
    bpb: 4,
    follow: true,
    auto: false,
    drop: null,
  };
  let P = blankProject();
  let markers = null;
  let restoring = false;
  const X = { returns: [], master: null };

  function blankProject() {
    return {
      v: 3,
      id: '',
      name: 'Untitled',
      tracks: [{ eid: 0, kind: 'synth', name: 'Synth', color: ARR_PALETTE[0], gain: 1, pan: 0, mute: false, solo: false, inst: { type: 'synth' }, stash: {} }],
      items: [],
      loop: { on: false, start: 0, end: 4 * 3840 },
      metro: { on: false, bpb: 4 },
      rec: { countIn: 1, quant: 0, overdub: 0, punchIn: 0, punchOut: 0 },
      nextId: 1,
    };
  }

  // ---------- history ----------
  // The engine keeps the undo steps; every step id has the project state that goes with it here.
  const rawCall = (fn, args, opts) => engine.sessionCall(fn, args, opts);
  const HIST_NAMES = [
    [/strip_set/, 'Mixer'],
    [/_fx_/, 'Effect'],
    [/session_(kit|smp|sampler)_/, 'Instrument'],
    [/session_place/, 'Arrangement'],
    [/session_audio_/, 'Audio clip'],
    [/session_midi_/, 'Notes'],
    [/session_track_/, 'Track'],
    [/session_record/, 'Recording'],
  ];
  const H = { post: new Map(), names: new Map(), prev: new Map(), redoIds: [], cur: 0, maxId: 0, open: false, depth: 0, pending: 0, timer: 0, label: '', undo: 0, redo: 0, busy: false };
  const snapshot = () => JSON.stringify({ P, selTrack: S.selTrack });

  function call(fn, args, opts) {
    if (H.busy || restoring || ARR_READS.test(fn)) return rawCall(fn, args, opts);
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
  const A = arrApi(call, rawCall, engine);
  const E = A.inst;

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
    A.undoGroup(false);
    const id = (await A.undoInfo(2)).value;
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
    H.undo = (await A.undoInfo(0)).value | 0;
    H.redo = (await A.undoInfo(1)).value | 0;
    paintTransport();
  }
  // One named undo step around `fn`, whatever number of engine edits it makes.
  async function act(name, fn) {
    if (H.busy || restoring) return fn();
    H.depth++;
    if (H.depth === 1) H.label = name;
    if (!H.open) {
      H.open = true;
      A.undoGroup(true);
    }
    try {
      return await fn();
    } finally {
      H.depth--;
      if (!H.depth) histArm();
    }
  }
  // A step for an edit the engine holds nothing of.
  const actLocal = (name, fn) =>
    act(name, async () => {
      fn();
      await A.undoMark();
      dirty();
    });
  function restoreSnap(str) {
    const d = JSON.parse(str);
    P = d.P;
    clearSel();
    S.selTrack = P.tracks.some((t) => t.eid === d.selTrack) ? d.selTrack : 0;
    S.bpb = P.metro.bpb;
    P.items.forEach((it) => it.kind === 'audio' && loadPeaks(it.clip.ref));
    E.select(S.selTrack);
    renderRows();
    followSelection();
    dirty();
    window.dispatchEvent(new CustomEvent('arrange-history'));
  }
  async function histStep(dir) {
    if (H.busy) return;
    await histFlush();
    if (dir < 0 ? !H.undo : !H.redo) return;
    H.busy = true;
    try {
      const k = (await (dir < 0 ? A.undo() : A.redo())).value;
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
      await syncFromEngine();
      toast((dir < 0 ? 'Undo: ' : 'Redo: ') + (H.names.get(k) || 'edit'));
      reloadScale();
    } finally {
      H.busy = false;
      await histInfo();
    }
  }
  async function histReset() {
    clearTimeout(H.timer);
    await A.undoGroup(false);
    await A.undoClear();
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

  // ---------- small helpers ----------
  const bpm = () => A.bpm();
  const ticksPerSec = () => (bpm() / 60) * DAW_PPQN;
  const trackOf = (eid) => P.tracks.find((t) => t.eid === eid);
  const isMidi = (t) => !!t && (t.kind === 'midi' || t.kind === 'synth');
  const instType = (t) => (t.kind === 'audio' ? 'audio' : (t.inst && t.inst.type) || (t.kind === 'synth' ? 'synth' : 'none'));
  const compatible = (kind, t) => !!t && (kind === 'audio' ? t.kind === 'audio' : isMidi(t));
  const gridTicks = () => {
    if (S.grid < 0) return 0;
    if (S.grid > 0) return S.grid;
    return Math.max(120, arrGridBeats(view()) * DAW_PPQN);
  };
  const snapT = (t) => {
    const g = gridTicks();
    return g ? Math.round(t / g) * g : Math.round(t);
  };
  const floorT = (t) => {
    const g = gridTicks();
    return g ? Math.floor(t / g) * g : Math.round(t);
  };
  const copyClip = (c) => JSON.parse(JSON.stringify(c));
  const overlaps = (it, a, b) => it.start < b - 1 && it.start + it.length > a + 1;
  const toBeats = (t) => t / DAW_PPQN;
  let toastTimer = 0;
  function toast(msg) {
    toastEl.textContent = msg || '';
    toastEl.hidden = !msg;
    clearTimeout(toastTimer);
    if (msg) toastTimer = setTimeout(() => (toastEl.hidden = true), 2600);
  }

  // ---------- DOM ----------
  const root = document.createElement('div');
  root.className = 'arr-root';
  root.style.setProperty('--arr-head-w', ARR_HEAD_W + 'px');
  let keyBtn = null;
  const tp = arrTransport({
    menu: () => songMenu(),
    play: () => togglePlay(),
    record: () => toggleRecord(),
    recordLong: () => recordMenu(),
    readout: () => transportSheet(),
    undo: () => histStep(-1),
    redo: () => histStep(1),
    browse: () => browse(),
  });
  const main = document.createElement('div');
  main.className = 'arr-main';
  const rulerRow = document.createElement('div');
  rulerRow.className = 'arr-ruler-row';
  const corner = document.createElement('div');
  corner.className = 'arr-corner';
  const zoomOut = arrBtn('−', 'arr-zoom-btn', 'Zoom out', () => zoomBy(1 / 1.5));
  const zoomIn = arrBtn('+', 'arr-zoom-btn', 'Zoom in', () => zoomBy(1.5));
  corner.append(zoomOut, zoomIn);
  const ruler = document.createElement('canvas');
  ruler.className = 'arr-ruler';
  ruler.style.touchAction = 'none';
  rulerRow.append(corner, ruler);
  const scroller = document.createElement('div');
  scroller.className = 'arr-scroll';
  const rowsEl = document.createElement('div');
  rowsEl.className = 'arr-rows';
  scroller.appendChild(rowsEl);
  main.append(rulerRow, scroller);
  const toastEl = document.createElement('div');
  toastEl.className = 'arr-toast';
  toastEl.setAttribute('role', 'status');
  toastEl.hidden = true;
  const detail = arrDetail({
    tab: (t) => mountDetail(t),
    height: () => layout(),
    keyboard: () => {
      kbShown = !kbShown;
      window.dispatchEvent(new CustomEvent('kb-toggle', { detail: { shown: kbShown } }));
    },
  });
  let kbShown = false;
  window.addEventListener('kb-shown', (e) => detail.setKeyboard(kbShown && e.detail && e.detail.shown));
  // The browser panel sits left of the lanes (BROWSER mounts into ctx.browserHost when it is given one).
  const mid = document.createElement('div');
  mid.className = 'arr-mid';
  const browserHost = document.createElement('div');
  browserHost.className = 'arr-browse-host';
  mid.append(browserHost, main);
  const browserState = (on) => {
    root.dataset.browser = on ? 'open' : '';
    requestAnimationFrame(() => (layout(), paintTransport()));
  };
  window.addEventListener('browser-open', () => browserState(true));
  window.addEventListener('browser-closed', () => browserState(false));
  root.append(tp.el, mid, toastEl, detail.bar, detail.el);
  parent.appendChild(root);

  // The page fills the screen between its top and the keyboard dock.
  function layout() {
    if (!root.isConnected || root.offsetParent === null) return;
    const top = root.getBoundingClientRect().top;
    const dock = parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--dock-h')) || 0;
    const nav = document.querySelector('.nav-groups');
    const navH = nav && getComputedStyle(nav).position === 'fixed' ? nav.offsetHeight : 0;
    const H = Math.max(320, window.innerHeight - Math.max(0, top) - dock - navH);
    root.style.height = H + 'px';
    const tpH = tp.el.offsetHeight || 44;
    const barH = detail.bar.hidden ? 0 : detail.bar.offsetHeight || 44;
    const h = detail.height();
    let dh = ARR_DETAIL_BAR;
    if (detail.dragPx() > 0) dh = detail.dragPx();
    else if (h === 'half') dh = Math.round((H - tpH) * 0.5);
    else if (h === 'full') dh = H - tpH - barH;
    dh = Math.max(ARR_DETAIL_BAR, Math.min(H - tpH - barH, dh));
    detail.el.style.height = dh + 'px';
    if (roll && roll.setHeight) roll.setHeight(dh - ARR_DETAIL_BAR);
    if (chain && chain.setHeight) chain.setHeight(dh - ARR_DETAIL_BAR);
    draw();
  }

  // ---------- engine sync ----------
  let saveTimer = 0;
  function dirty() {
    if (restoring) return;
    clearTimeout(saveTimer);
    saveTimer = setTimeout(() => saveCurrent().catch(() => {}), 800);
  }
  async function saveCurrent() {
    await pullAll();
    await dawWriteJson(ARR_CURRENT, serialize());
  }

  // Engine notes and properties of a MIDI clip into its project copy (the piano roll edits the engine directly).
  async function pullClip(it) {
    if (it.kind !== 'midi' || it.ecl < 0) return;
    const r = await A.midiClipRead(it.ecl);
    if (r.value >= 0) {
      const d = r.pcm;
      const notes = [];
      for (let k = 0; k < r.value && d; k++) notes.push({ start: d[k * 6], len: d[k * 6 + 1], pitch: d[k * 6 + 2], vel: d[k * 6 + 3], mute: d[k * 6 + 4] >= 0.5, chance: d[k * 6 + 5] });
      it.clip.notes = notes;
    }
    const len = await A.midiClipGet(it.ecl, 0);
    if (len > 0) it.clip.length = len;
    const props = {};
    for (const f of [1, 5, 6, 7, 8, 9, 10]) {
      const v = await A.midiClipGet(it.ecl, f);
      if (Number.isFinite(v) && v !== -1) props[f] = v;
      else if (f === 8 && v === -1) props[f] = -1;
    }
    it.clip.props = props;
    const nm = await A.midiClipName(it.ecl);
    if (nm) it.clip.name = nm;
    it.clip.mute = (await A.midiClipGet(it.ecl, 2)) >= 0.5;
  }
  async function pullAll() {
    for (const it of P.items) await pullClip(it);
  }

  async function applyAudioClip(it) {
    const c = it.clip;
    const set = (f, v) => A.audioClipSet(it.ecl, f, v);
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
      await A.audioClipSetMarkers(it.ecl, c.markers.length / 2, c.markers);
      if (c.beatEnd > c.beatStart) {
        set(15, c.beatStart);
        set(16, c.beatEnd);
      }
    }
    const ext = (f, v) => A.audioClipExtSet(it.ecl, f, v || 0);
    ext(0, c.pan);
    ext(1, c.fadeInCurve);
    ext(2, c.fadeOutCurve);
    ext(3, c.loopStart);
    ext(4, c.loopLen);
    ext(5, c.mute ? 1 : 0);
    if (c.env && c.env.length) await A.audioEnvPut(it.ecl, c.env.length / 2, c.env);
    if (c.warpOpts) await applyWarpOpts(call, { kind: 'clip', clip: it.ecl }, c.warpOpts);
  }
  async function readMarkers(it) {
    const r = await A.audioClipGetMarkers(it.ecl);
    it.clip.markers = r.pcm ? Array.from(r.pcm) : [];
    it.clip.origBpm = await A.audioClipGet(it.ecl, 17);
  }
  async function writeMidi(it) {
    const c = it.clip;
    await A.midiClipSet(it.ecl, c.length);
    const pcm = new Float32Array(c.notes.length * 6);
    c.notes.forEach((n, i) => pcm.set([n.start, n.len, n.pitch, n.vel, n.mute ? 1 : 0, n.chance == null ? 1 : n.chance], i * 6));
    await A.midiClipPut(it.ecl, c.notes.length, pcm);
    if (c.ctl) await A.midiCtlPut(it.ecl, c.ctl.length / 3, c.ctl);
    if (c.mute != null) await A.midiClipMute(it.ecl, c.mute);
    if (c.name) await A.midiClipNameSet(it.ecl, c.name);
    if (c.color) await A.midiClipProp(it.ecl, 8, arrColorIndex(c.color));
    const pr = c.props || {};
    for (const f of [9, 10, 5, 6, 7, 1]) if (pr[f] != null && pr[f] >= 0) await A.midiClipProp(it.ecl, f, pr[f]);
  }
  // Creates the engine clip and placement of an item.
  async function realise(it) {
    if (it.kind === 'midi') {
      it.ecl = (await A.midiClipNew(it.clip.length)).value;
      if (it.ecl < 0) return false;
      await writeMidi(it);
    } else {
      const sid = await lib.poolId(it.clip.ref).catch(() => -1);
      if (sid < 0) return false;
      it.ecl = (await A.audioClipNew(sid)).value;
      if (it.ecl < 0) return false;
      await applyAudioClip(it);
      if (it.clip.warp) await readMarkers(it);
    }
    it.pid = (await A.place(it.eid, it.kind === 'midi' ? 0 : 1, it.ecl, it.start, it.length, it.offset, it.looped)).value;
    if (it.pid < 0) {
      A.clipFree(it.kind === 'midi' ? 0 : 1, it.ecl);
      return false;
    }
    if (it.kind === 'audio') loadPeaks(it.clip.ref);
    return true;
  }
  async function addItem(eid, kind, clip, start, length, offset = 0, looped = false, quiet = false) {
    const it = { id: P.nextId++, eid, kind, clip, start, length, offset, looped, pid: -1, ecl: -1 };
    if (!(await realise(it))) {
      toast('The engine could not take this clip.');
      return null;
    }
    P.items.push(it);
    if (!quiet) selectClip(it);
    await resync();
    return it;
  }
  async function freeItem(it) {
    await A.clipFree(it.kind === 'midi' ? 0 : 1, it.ecl);
    P.items = P.items.filter((x) => x !== it);
    S.selClips.delete(it);
  }

  // Placements the engine made (recorded takes, consolidate, factory clips, duplicated tracks) become project items.
  async function adopt(t, pl) {
    const known = new Set(P.items.map((it) => it.pid));
    let n = 0;
    for (let i = 0; i < pl.value && pl.pcm; i++) {
      const d = pl.pcm.subarray(i * 7, i * 7 + 7);
      if (known.has(d[0]) || d[1] !== 0) continue;
      const it = { id: P.nextId++, eid: t.eid, kind: 'midi', clip: { name: '', notes: [], length: d[4] }, start: d[3], length: d[4], offset: d[5], looped: d[6] >= 0.5, pid: d[0], ecl: d[2] };
      await pullClip(it);
      if (!it.clip.name) it.clip.name = 'Clip ' + it.id;
      P.items.push(it);
      n++;
    }
    return n;
  }

  // Tracks the engine has that the project does not (made by the browser) join; removed ones leave.
  async function syncTracks() {
    const r = await A.trackList();
    if (!(r.value > 0) || !r.pcm) return;
    const seen = new Set();
    const rets = [];
    let master = null;
    for (let i = 0; i < r.value; i++) {
      const d = r.pcm.subarray(i * 16, i * 16 + 16);
      const id = d[0];
      const kind = d[1];
      const color = ARR_PALETTE[Math.max(0, Math.min(15, d[3] | 0))];
      if (kind === 4 || kind === 5) {
        const o = { id, kind: kind === 4 ? 'return' : 'master', color, mute: d[5] >= 0.5, name: '' };
        o.name = (await A.trackName(id)) || (kind === 4 ? 'RETURN' : 'MASTER');
        if (kind === 4) rets.push(o);
        else master = o;
        continue;
      }
      seen.add(id);
      let t = trackOf(id);
      if (!t) {
        const type = INST_TYPES[d[2]] || 'none';
        t = { eid: id, kind: kind === 2 ? 'audio' : 'midi', name: (await A.trackName(id)) || 'Track ' + (id + 1), color, gain: d[13] || 1, pan: d[14] || 0, mute: d[5] >= 0.5, solo: d[6] >= 0.5, armed: d[4] >= 0.5 };
        if (t.kind === 'midi') {
          t.inst = models.get(id) || instNew(type);
          t.stash = {};
        }
        P.tracks.push(t);
      } else if (isMidi(t)) {
        const type = INST_TYPES[d[2]];
        if (type && instType(t) !== type) t.inst = models.get(id) && models.get(id).type === type ? models.get(id) : instNew(type);
      }
      t.pos = d[15];
    }
    P.tracks = P.tracks.filter((t) => seen.has(t.eid) || t.eid === 0);
    P.tracks.sort((a, b) => (a.pos ?? a.eid) - (b.pos ?? b.eid));
    P.items = P.items.filter((it) => trackOf(it.eid));
    X.returns = rets;
    X.master = master;
  }
  const models = new Map();

  async function syncFromEngine() {
    await syncTracks();
    const byPid = new Map(P.items.map((it) => [it.pid, it]));
    const seen = new Set();
    for (const t of P.tracks) {
      const r = await A.placeList(t.eid);
      if (r.value < 0) continue;
      const d = r.pcm;
      for (let i = 0; i < r.value && d; i++) {
        const it = byPid.get(d[i * 7]);
        if (!it) continue;
        seen.add(it);
        it.eid = t.eid;
        it.start = d[i * 7 + 3];
        it.length = d[i * 7 + 4];
        it.offset = d[i * 7 + 5];
        it.looped = d[i * 7 + 6] >= 0.5;
      }
      if (!R.on && (await adopt(t, r))) dirty();
    }
    P.items = P.items.filter((it) => seen.has(it) || it.pid < 0 || !trackOf(it.eid));
    P.items.forEach((it) => !P.items.includes(it) && S.selClips.delete(it));
    for (const it of [...S.selClips]) if (!P.items.includes(it)) S.selClips.delete(it);
    renderRows();
  }
  let syncing = null;
  function resync() {
    const p = (syncing || Promise.resolve()).then(syncFromEngine).catch(() => {});
    syncing = p;
    p.then(() => {
      if (syncing === p) syncing = null;
    });
    dirty();
    return p;
  }

  // ---------- miniatures ----------
  const minis = new Map();
  const miniBusy = new Set();
  function miniOf(it) {
    if (it.kind !== 'midi') return null;
    const m = minis.get(it.ecl);
    if (!miniBusy.has(it.ecl) && (!m || performance.now() - m.at > (R.on ? 120 : 700))) refreshMini(it);
    if (m) return m;
    const n = [];
    let lo = 127;
    let hi = 0;
    (it.clip.notes || []).forEach((x) => {
      n.push(x.start, x.len, x.pitch, x.mute ? 1 : 0);
      lo = Math.min(lo, x.pitch);
      hi = Math.max(hi, x.pitch);
    });
    return { notes: n, lo, hi, end: it.clip.length, startM: 0, loopOn: false, loopStart: 0, loopLen: it.clip.length, at: 0 };
  }
  async function refreshMini(it) {
    const clip = it.ecl;
    miniBusy.add(clip);
    try {
      const old = minis.get(clip);
      const rev = await A.midiClipGet(clip, 11);
      if (old && rev >= 0 && old.rev === rev) {
        old.at = performance.now();
        return;
      }
      let r = await A.midiNotes(clip);
      const n = [];
      let lo = 127;
      let hi = 0;
      if (r.value >= 0) {
        for (let i = 0; i < r.value && r.pcm; i++) {
          const o = i * 8;
          n.push(r.pcm[o + 1], r.pcm[o + 2], r.pcm[o + 3], r.pcm[o + 5] >= 0.5 ? 1 : 0);
          lo = Math.min(lo, r.pcm[o + 3]);
          hi = Math.max(hi, r.pcm[o + 3]);
        }
      } else {
        r = await A.midiClipRead(clip);
        for (let i = 0; i < r.value && r.pcm; i++) {
          const o = i * 6;
          n.push(r.pcm[o], r.pcm[o + 1], r.pcm[o + 2], r.pcm[o + 4] >= 0.5 ? 1 : 0);
          lo = Math.min(lo, r.pcm[o + 2]);
          hi = Math.max(hi, r.pcm[o + 2]);
        }
      }
      const end = await A.midiClipGet(clip, 0);
      const loopOn = (await A.midiClipGet(clip, 1)) >= 0.5;
      const startM = Math.max(0, await A.midiClipGet(clip, 5));
      const loopStart = Math.max(0, await A.midiClipGet(clip, 6));
      let loopLen = await A.midiClipGet(clip, 7);
      if (!(loopLen > 0)) loopLen = end > 0 ? end : it.clip.length;
      const col = await A.midiClipGet(clip, 8);
      minis.set(clip, { rev, notes: n, lo, hi, end: end > 0 ? end : it.clip.length, startM, loopOn: loopOn && rev >= 0, loopStart, loopLen, color: col >= 0 && rev >= 0 ? ARR_PALETTE[col | 0] : null, at: performance.now() });
      draw();
    } finally {
      miniBusy.delete(clip);
    }
  }

  const peakCache = new Map();
  async function enginePeaks(ref) {
    const it = P.items.find((x) => x.kind === 'audio' && x.clip.ref === ref && x.ecl >= 0);
    if (!it) return null;
    const sample = await A.audioClipGet(it.ecl, 0);
    const frames = sample >= 0 ? await A.sampleInfo(sample, 0) : -1;
    if (!(frames > 0) || !((await A.peaksBuild(sample)) > 0)) return null;
    const cols = Math.min(4096, Math.max(64, Math.round(frames / 128)));
    const r = await A.peaksSpans(sample, 2, 0, frames / cols, cols);
    if (!(r && r.value > 0 && r.pcm)) return null;
    const out = new Float32Array(r.value);
    for (let i = 0; i < r.value; i++) out[i] = Math.max(Math.abs(r.pcm[i * 3]), Math.abs(r.pcm[i * 3 + 1]));
    return out;
  }
  function loadPeaks(ref) {
    if (peakCache.has(ref)) return;
    peakCache.set(ref, null);
    const fromLib = () =>
      lib.loadSample(ref).then((s) => {
        peakCache.set(ref, dawPeaks(s.chans, Math.min(4096, Math.max(64, Math.round(s.chans[0].length / 128)))));
        draw();
      });
    enginePeaks(ref)
      .catch(() => null)
      .then((pk) => {
        if (!pk) return fromLib();
        peakCache.set(ref, pk);
        draw();
      })
      .catch(() => {});
  }
  const srcTicks = (it) => {
    const c = it.clip;
    return c.warp && c.origBpm ? c.seconds * (c.origBpm / 60) * DAW_PPQN : (c.seconds * ticksPerSec()) / Math.pow(2, (c.transpose || 0) / 12);
  };

  // ---------- tracks ----------
  async function pushTrackLook(t) {
    if (t.name) A.trackNameSet(t.eid, t.name);
    A.trackSet(t.eid, 0, arrColorIndex(t.color));
  }
  function applyStrip(t) {
    A.stripSet(t.eid, 0, t.gain);
    A.stripSet(t.eid, 1, t.pan);
    A.stripSet(t.eid, 2, t.mute ? 1 : 0);
    A.stripSet(t.eid, 3, t.solo ? 1 : 0);
  }
  async function addTrack(kind, opts = {}) {
    let inst = null;
    if (kind === 'sampler') {
      kind = 'midi';
      inst = opts.inst || instFromLegacy(opts.sampler);
    } else if (kind === 'midi') inst = opts.inst || instNew('none');
    const audio = kind === 'audio';
    let r = audio ? await E.addAudioTrack() : await E.addMidiTrack(inst.type);
    if (!audio && r.value === -2) {
      toast(INST_REASON[-2] + ' The track has no instrument.');
      inst = instNew('none');
      r = await E.addMidiTrack('none');
    }
    if (r.value < 0) {
      toast('No free track.');
      return null;
    }
    const used = new Set(P.tracks.map((t) => t.color));
    const t = {
      eid: r.value,
      kind,
      name: opts.name || (audio ? 'Audio ' : 'MIDI ') + (P.tracks.filter((x) => x.kind === kind).length + 1),
      userNamed: !!opts.userNamed,
      color: opts.color || ARR_PALETTE.find((c) => !used.has(c)) || ARR_PALETTE[r.value % 16],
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
    pushTrackLook(t);
    if (!audio) await applyInst(t);
    renderRows();
    dirty();
    return t;
  }
  const removeTrack = (t) =>
    act('Delete track', async () => {
      if (t.eid === 0) return toast('The first track holds the main synth and stays.');
      for (const it of P.items.filter((x) => x.eid === t.eid)) await freeItem(it);
      await A.trackRemove(t.eid);
      P.tracks = P.tracks.filter((x) => x !== t);
      if (S.selTrack === t.eid) selectTrack(P.tracks[0]);
      await resync();
    });
  const duplicateTrack = (t) =>
    act('Duplicate track', async () => {
      await pullAll();
      const id = await A.trackDuplicate(t.eid);
      if (id < 0) return toast(id === -2 ? INST_REASON[-2] : 'No free track.');
      const nt = { ...copyClip({ ...t, armed: false }), eid: id, name: t.name + ' COPY', userNamed: true };
      if (t.kind === 'synth') {
        nt.kind = 'midi';
        nt.inst = { type: 'synth' };
      }
      P.tracks.splice(P.tracks.indexOf(t) + 1, 0, nt);
      await resync();
      selectTrack(nt);
    });
  const moveTrack = (t, d) =>
    act('Move track', async () => {
      const i = P.tracks.indexOf(t);
      const j = i + d;
      if (j < 0 || j >= P.tracks.length) return;
      P.tracks.splice(i, 1);
      P.tracks.splice(j, 0, t);
      await A.trackMove(t.eid, j);
      renderRows();
      dirty();
    });
  const renameTrack = (t, name) =>
    act('Rename track', async () => {
      t.name = name;
      t.userNamed = true;
      await A.trackNameSet(t.eid, name);
      renderRows();
      dirty();
    });
  const colourTrack = (t, color) =>
    act('Track colour', async () => {
      t.color = color;
      await A.trackSet(t.eid, 0, arrColorIndex(color));
      renderRows();
      dirty();
    });
  async function freezeTrack(t) {
    const fz = await A.trackInfo(t.eid, 0);
    await act(fz >= 0 ? 'Unfreeze track' : 'Freeze track', async () => {
      const r = fz >= 0 ? await A.unfreeze(t.eid) : await A.freeze(t.eid, 2);
      const ok = fz >= 0 ? r.value >= 1 : r.value >= 0;
      if (!ok && !r.cancelled) toast(fz >= 0 ? 'This track cannot be unfrozen.' : 'This track cannot be frozen.');
      t.frozen = fz < 0 && ok;
      renderRows();
    });
  }

  function selectTrack(t, quiet) {
    if (!t) return;
    S.selTrack = t.eid;
    E.select(t.eid);
    if (instType(t) === 'synth') A.editTarget(t.eid);
    if (!quiet) {
      S.selClips.clear();
      S.range = null;
      S.selKind = 'track';
      followSelection();
    }
    renderRows();
  }

  // Switches the instrument of a MIDI track; clips stay, the earlier instrument's settings are kept for a switch back.
  async function setInstrument(t, type, model) {
    if (!isMidi(t)) return false;
    const cur = instType(t);
    if (cur === type && !model) return true;
    if (type !== cur) {
      const why = await E.available(t.eid, type);
      if (why > 0) {
        toast(INST_REASON[why] || 'That instrument is not available.');
        return false;
      }
    }
    if (cur === 'sampler') t.stash.sampler = t.inst.sampler;
    if (cur === 'drumkit') t.stash.kit = t.inst.kit;
    if (cur === type) await E.setInstrument(t.eid, 'none');
    const r = await E.setInstrument(t.eid, type);
    if (r.value < 1) {
      toast(INST_REASON[r.value] || 'The instrument could not be changed.');
      await E.setInstrument(t.eid, cur);
      await applyInst(t);
      return false;
    }
    const inst = instNew(type);
    if (type === 'sampler') inst.sampler = model || t.stash.sampler || inst.sampler;
    if (type === 'drumkit') inst.kit = model || t.stash.kit || inst.kit;
    t.inst = inst;
    await applyInst(t);
    renderRows();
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
    toast('Loading ' + kit.name + '…');
    const names = new Map((await lib.list('sample')).map((x) => [x.ref, x.name]));
    const model = instKitFromLibrary(kit, names);
    if (!(await setInstrument(t, 'drumkit', model))) return;
    toast(kit.name + ' loaded on ' + t.name + '.');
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
    toast('Kit "' + name + '" saved to the library.');
    dirty();
  }
  // "Slices to drum kit": the engine builds the kit, the pads are read back into the project.
  async function slicesToKit(t) {
    const smp = t.inst.sampler;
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
    toast(instUsedPads(kit).length + ' slices are now pads of a DRUM KIT.');
    renderRows();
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
    if (r.value >= 0) {
      await resync();
      return toast('The slices are a MIDI clip on ' + t.name + '.');
    }
    const bar = DAW_PPQN * 4;
    const length = Math.max(bar, Math.ceil(notes.reduce((m, n) => Math.max(m, n.start + n.len), 0) / bar) * bar);
    await addItem(t.eid, 'midi', { name: smp.name + ' slices', notes, length }, at, length);
    toast('The slices are a MIDI clip on ' + t.name + '.');
  }
  // Instrument editors of the older sheet path (the device chain opens them too).
  const instCtx = (t) => ({
    engine,
    lib,
    E,
    track: t,
    dirty,
    say: toast,
    bpm,
    rename(tr, name) {
      tr.name = name;
      A.trackNameSet(tr.eid, name);
      renderRows();
    },
    reopen: (o) => openDevice(t, o),
    refresh: () => renderRows(),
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
    if (type === 'synth') return openSynthEditor(t);
    if (isMidi(t)) return browse('instruments');
    return null;
  }
  function openSynthEditor(t) {
    A.editTarget(t.eid);
    window.dispatchEvent(new CustomEvent('synth-editor-open', { detail: { track: t.eid, name: t.name } }));
  }

  // ---------- recording ----------
  const R = { on: false, state: 0, left: 0, takes: new Map(), pending: new Map(), start: 0, tick: 0 };
  const armedTracks = () => P.tracks.filter((t) => isMidi(t) && t.armed);
  // Tap arm = only this track armed; long-press arm = add / remove it from the armed set.
  function setArm(t, on, multi) {
    if (!isMidi(t)) return;
    if (!multi && on)
      armedTracks().forEach((x) => {
        if (x !== t) {
          x.armed = false;
          A.arm(x.eid, false);
        }
      });
    t.armed = !!on;
    A.arm(t.eid, t.armed);
    renderRows();
    dirty();
  }
  async function applyRecOpts() {
    const r = P.rec;
    A.recordSet(0, r.countIn);
    A.recordSet(1, r.quant);
    A.recordSet(6, r.overdub ? 1 : 0);
    A.recordSet(7, r.punchIn ? 1 : 0);
    A.recordSet(8, r.punchOut ? 1 : 0);
  }
  async function toggleRecord() {
    if (R.on) return stopRecord();
    if (!armedTracks().length) {
      const t = trackOf(S.selTrack);
      if (!isMidi(t)) return toast('Arm a MIDI track to record: tap ● on its header.');
      setArm(t, true);
    }
    await A.wake();
    R.on = true;
    R.takes.clear();
    R.pending.clear();
    R.tick = 0;
    R.start = playTick();
    await applyRecOpts();
    await E.record(true, P.rec.countIn, P.rec.quant);
    if (!A.isPlaying()) A.setPlaying(true);
    kick();
  }
  const stopRecord = () => act('Record take', stopRecordNow);
  async function stopRecordNow() {
    if (!R.on) return;
    R.on = false;
    await E.record(false, P.rec.countIn, P.rec.quant);
    const before = P.items.length;
    let fallback = 0;
    for (const t of armedTracks()) {
      const pend = R.pending.get(t.eid);
      if (!R.takes.has(t.eid) && pend && pend.length) {
        const grid = (INST_REC_QUANT_TICKS[P.rec.quant] || 0);
        const notes = pend.map((x) => ({ ...x, start: Math.max(0, (grid ? Math.round(x.start / grid) * grid : x.start) - R.start) }));
        const pl = await A.placeList(t.eid);
        if (!(pl.value > 0 && (await adopt(t, pl)))) {
          const bar = DAW_PPQN * S.bpb;
          const length = Math.max(bar, Math.ceil(notes.reduce((m, n) => Math.max(m, n.start + n.len), 0) / bar) * bar);
          if (await addItem(t.eid, 'midi', { name: 'Take', notes, length }, floorT(R.start), length, 0, false, true)) fallback++;
        }
      }
    }
    R.takes.clear();
    R.pending.clear();
    R.state = 0;
    await syncFromEngine();
    const n = P.items.length - before + fallback;
    toast(n > 0 ? 'Take recorded.' : 'Recording stopped.');
    dirty();
  }
  const INST_REC_QUANT_TICKS = [0, 960, 640, 480, 320, 240, 160, 120, 80];
  // Polls the record state, the growing take placements and their notes.
  let recBusy = false;
  async function pollRecord() {
    if (recBusy || !R.on) return;
    recBusy = true;
    try {
      R.state = await A.recordGet(2);
      R.left = R.state === 1 ? await A.recordGet(3) : 0;
      if (R.state === 2) {
        const st = await A.recordGet(4);
        if (st >= 0) R.start = st;
        for (const t of armedTracks()) {
          const pid = await A.recordTake(t.eid);
          if (pid >= 0) {
            const clip = await A.placeInfo(pid, 2);
            const start = await A.placeInfo(pid, 3);
            const len = await A.placeInfo(pid, 4);
            R.takes.set(t.eid, { pid, clip, start, len });
          } else {
            const r = await E.recordNotes(t.eid);
            const notes = [];
            for (let k = 0; k < r.value && r.pcm; k++) notes.push({ start: r.pcm[k * 5], len: Math.max(30, r.pcm[k * 5 + 1]), pitch: r.pcm[k * 5 + 2], vel: r.pcm[k * 5 + 3] });
            if (r.value >= 0) R.pending.set(t.eid, notes);
          }
        }
        if (R.tick % 6 === 0) await syncFromEngine();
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
  const capture = () =>
    act('Capture', async () => {
      const t = trackOf(S.selTrack);
      const pid = await A.capture(t && isMidi(t) ? t.eid : -1, A.isPlaying() ? NaN : snapT(playTick()));
      if (pid < 0) return toast('Nothing was played on this track yet.');
      await resync();
      const it = P.items.find((x) => x.pid === pid);
      if (it) {
        selectClip(it);
        openClipDetail(it, 'half');
      }
      toast('Captured into a clip.');
    });
  function recordMenu() {
    const r = P.rec;
    const set = (k, v) => {
      r[k] = v;
      applyRecOpts();
      dirty();
    };
    let armOn = false;
    A.autoArm(null).then((v) => (armOn = !!v));
    arrSheetMenu('Recording', [
      { label: 'Capture what was just played', fn: () => capture() },
      { label: 'Metronome', active: !!P.metro.on, fn: () => setMetro(!P.metro.on) },
      { note: 'Count-in' },
      ...INST_COUNT_IN.map(([l, v]) => ({ label: l.replace('COUNT ', ''), active: r.countIn === v, fn: () => set('countIn', v) })),
      { note: 'Record quantise' },
      ...ARR_REC_QUANT.map(([l, v]) => ({ label: l, active: r.quant === v, fn: () => set('quant', v) })),
      { note: 'Modes' },
      { label: 'OVERDUB', active: !!r.overdub, fn: () => set('overdub', r.overdub ? 0 : 1) },
      { label: 'PUNCH IN', active: !!r.punchIn, fn: () => set('punchIn', r.punchIn ? 0 : 1) },
      { label: 'PUNCH OUT', active: !!r.punchOut, fn: () => set('punchOut', r.punchOut ? 0 : 1) },
      { label: 'AUTOMATION ARM', fn: () => A.autoArm(!armOn).then(() => toast(armOn ? 'Automation arm off.' : 'Automation arm on: control moves are recorded.')) },
    ]);
  }

  // The on-screen keyboard plays the armed tracks, else the selected track.
  const baseNoteOn = engine.noteOn.bind(engine);
  const baseNoteOff = engine.noteOff.bind(engine);
  const routedKeys = new Set();
  const routeInput = () => S.selTrack !== 0 || armedTracks().length > 0;
  engine.noteOn = (note, vel = 0.85) => {
    if (!routeInput()) return baseNoteOn(note, vel);
    routedKeys.add(note | 0);
    E.inputNote(note | 0, Math.max(0.05, Math.min(1, Number(vel) || 0.85)));
  };
  engine.noteOff = (note, vel) => {
    if (!routedKeys.delete(note | 0)) return baseNoteOff(note, vel);
    E.inputNote(note | 0, 0);
  };

  // ---------- transport ----------
  let lastState = null;
  const playTick = () => (lastState ? lastState[1] : 0);
  async function togglePlay() {
    await A.wake();
    if (R.on && A.isPlaying()) await stopRecord();
    A.setPlaying(!A.isPlaying());
    kick();
  }
  function seek(tick) {
    A.seek(Math.max(0, tick));
    if (lastState) lastState[1] = tick;
    if (tick < S.scroll * DAW_PPQN) S.scroll = tick / DAW_PPQN;
    draw();
  }
  function setLoop(on, start, end) {
    if (start !== undefined) {
      P.loop.start = Math.max(0, Math.min(start, end));
      P.loop.end = Math.max(start, end);
    }
    P.loop.on = on && P.loop.end > P.loop.start;
    A.loop(P.loop.on, P.loop.start, P.loop.end);
    dirty();
    draw();
    paintTransport();
  }
  function applyMetro() {
    A.metronome(P.metro.on, P.metro.gain ?? 0.6, P.metro.bpb);
  }
  function setMetro(on) {
    P.metro.on = on;
    applyMetro();
    dirty();
    paintTransport();
  }
  function paintTransport() {
    tp.paint({
      playing: A.isPlaying(),
      rec: R.on ? R.state || 1 : 0,
      count: R.left,
      pos: arrFmtPos(playTick(), S.bpb),
      bpm: bpm(),
      key: keyBtn && keyBtn.classList.contains('is-on') ? keyBtn.textContent : '',
      undo: H.undo,
      redo: H.redo,
      undoName: undoName(),
      redoName: redoName(),
      browsing: isBrowserOpen(),
    });
  }
  function tempoMenu() {
    const box = document.createElement('div');
    box.className = 'arr-menu arr-tempo';
    const num = document.createElement('input');
    num.type = 'number';
    num.min = '40';
    num.max = '240';
    num.step = '0.1';
    num.inputMode = 'decimal';
    num.className = 'arr-menu-input';
    num.value = String(bpm());
    num.setAttribute('aria-label', 'Tempo in BPM');
    num.addEventListener('change', () => A.setBpm(Number(num.value) || bpm()));
    box.appendChild(num);
    const row = document.createElement('div');
    row.className = 'arr-menu-grid';
    [-5, -1, 1, 5].forEach((d) =>
      row.appendChild(
        arrBtn((d > 0 ? '+' : '−') + Math.abs(d), 'arr-menu-btn', 'Tempo ' + d, () => {
          A.setBpm(bpm() + d);
          num.value = String(bpm());
        })
      )
    );
    let taps = [];
    row.appendChild(
      arrBtn('TAP', 'arr-menu-btn', 'Tap tempo', () => {
        const now = performance.now();
        if (taps.length && now - taps[taps.length - 1] > 2000) taps = [];
        taps.push(now);
        if (taps.length > 4) taps.shift();
        if (taps.length >= 2) A.setBpm(60000 / ((taps[taps.length - 1] - taps[0]) / (taps.length - 1)));
        num.value = String(bpm());
      })
    );
    box.appendChild(row);
    openSheet({ title: 'TEMPO', content: box });
  }
  // Transport sheet: one row per setting, the value on the right; a tap changes it.
  function transportSheet() {
    const box = document.createElement('div');
    box.className = 'arr-rows-sheet';
    const onOff = (v) => (v ? 'On' : 'Off');
    const countIn = () => (INST_COUNT_IN.find((c) => c[1] === P.rec.countIn) || INST_COUNT_IN[0])[0].replace('COUNT ', '');
    const loopTxt = () => (P.loop.on ? Math.floor(P.loop.start / (960 * S.bpb)) + 1 + '–' + (Math.floor(P.loop.end / (960 * S.bpb)) + 1) : 'Off');
    const gridTxt = () => (ARR_GRIDS.find((g) => g[1] === S.grid) || ARR_GRIDS[0])[0];
    const cycle = (list, cur) => list[(list.indexOf(cur) + 1) % list.length];
    const rows = [
      ['Tempo', () => bpm().toFixed(2) + ' BPM', () => tempoMenu()],
      ['Key', () => (keyBtn && keyBtn.classList.contains('is-on') ? keyBtn.textContent : 'Off'), () => openScalePicker(ctx)],
      ['Metronome', () => onOff(P.metro.on), () => setMetro(!P.metro.on)],
      ['Count-in', countIn, () => ((P.rec.countIn = cycle(INST_COUNT_IN.map((c) => c[1]), P.rec.countIn)), applyRecOpts(), dirty())],
      ['Loop', loopTxt, () => setLoop(!P.loop.on)],
      ['Follow playhead', () => onOff(S.follow), () => (S.follow = !S.follow)],
      ['Show automation', () => onOff(S.auto), () => setAutoVisible(!S.auto)],
      ['Grid', gridTxt, () => ((S.grid = cycle(ARR_GRIDS.map((g) => g[1]), S.grid)), draw())],
      ['Back to start', () => arrFmtPos(playTick(), S.bpb), () => seek(0)],
    ];
    const paint = [];
    rows.forEach(([label, val, fn]) => {
      const b = arrBtn('', 'arr-srow', label, () => {
        fn();
        paint.forEach((p) => p());
      });
      b.innerHTML = '<span></span><b></b>';
      b.firstChild.textContent = label;
      paint.push(() => (b.lastChild.textContent = val()));
      box.appendChild(b);
    });
    paint.forEach((p) => p());
    openSheet({ title: 'Transport', content: box });
  }
  // Song menu: project, edit and tool commands; settings at the end.
  function songMenu() {
    arrSheetMenu('Song', [
      { note: 'Project' },
      { label: 'New', fn: () => window.confirm('Start a new empty project? The current one stays only if it was saved.') && newProject() },
      { label: 'Open…', fn: () => openProjectSheet() },
      { label: 'Save as…', fn: () => saveAs() },
      { label: 'Mixer', fn: () => openMixer() },
      { note: 'Edit' },
      { label: 'Select tool', active: S.selectTool, fn: () => setSelectTool(!S.selectTool) },
      { label: 'Select all', fn: () => selectAll() },
      { label: 'Select loop', fn: () => selectLoop() },
      ...(S.range ? [{ label: 'Time selection…', fn: () => rangeMenu() }] : []),
      ...(markers ? [{ note: 'Markers' }, ...markers.menuItems()] : []),
      { note: 'MIDI tools' },
      ...midiToolsTransportItems(ctx),
      { note: 'App' },
      { label: 'Settings', fn: () => window.dispatchEvent(new CustomEvent('app-settings-open')) },
    ]);
  }

  // ---------- selection ----------
  const isSel = (it) => S.selClips.has(it);
  const selItems = () => P.items.filter(isSel);
  const rowOf = (eid) => P.tracks.findIndex((t) => t.eid === eid);
  function clearSel() {
    S.selClips.clear();
    S.range = null;
  }
  function selectClip(it, add) {
    if (!add) S.selClips.clear();
    if (it) {
      if (add && S.selClips.has(it)) S.selClips.delete(it);
      else S.selClips.add(it);
      S.range = null;
      S.selKind = 'clips';
      const t = trackOf(it.eid);
      if (t) selectTrack(t, true);
    }
    followSelection();
    draw();
  }
  function setSelectTool(on) {
    S.selectTool = on;
    toast(on ? 'SELECT: drag across the lanes for a time range, tap clips to add or remove them.' : '');
    paintActions();
  }
  function selectAll() {
    const end = Math.max(P.loop.end, ...P.items.map((it) => it.start + it.length));
    S.range = { a: 0, b: end, tracks: new Set(P.tracks.map((t) => t.eid)) };
    S.selClips.clear();
    S.selKind = 'range';
    followSelection();
    draw();
  }
  function selectLoop() {
    if (!(P.loop.end > P.loop.start)) return;
    S.range = { a: P.loop.start, b: P.loop.end, tracks: new Set(P.tracks.map((t) => t.eid)) };
    S.selClips.clear();
    S.selKind = 'range';
    followSelection();
    draw();
  }
  const rangeEids = (r = S.range) => (r ? r.tracks : new Set());
  const allEids = () => new Set(P.tracks.map((t) => t.eid));

  // ---------- clip edits ----------
  const trim = (it, start, length, offset, looped) =>
    act('Trim clip', async () => {
      if (length <= 0) return;
      await A.placeTrim(it.pid, start, length, offset, looped);
      if (it.kind === 'audio') it.clip.natural = false;
      await resync();
    });
  const move = (it, eid, start) =>
    act('Move clip', async () => {
      const from = it.start;
      await A.placeMove(it.pid, eid, start);
      await A.autoFollow(it.eid, ARR_AUTO_OP.MOVE, toBeats(from), toBeats(from + it.length), toBeats(start - from));
      await resync();
    });
  async function edge(it, which, tick) {
    await act(which ? 'Extend clip' : 'Trim clip', async () => {
      const ok = await A.placeEdge(it.pid, which, tick);
      if (ok !== 1) {
        const end = it.start + it.length;
        if (which) {
          const extend = tick - it.start > it.length && it.offset + (tick - it.start) > (it.kind === 'midi' ? it.clip.length : srcTicks(it)) + 1;
          await A.placeTrim(it.pid, it.start, Math.max(60, tick - it.start), it.offset, it.looped || extend);
        } else {
          const ns = Math.max(Math.max(0, it.start - it.offset), Math.min(end - 60, tick));
          await A.placeTrim(it.pid, ns, end - ns, it.offset + (ns - it.start), it.looped);
        }
      }
      if (it.kind === 'audio') it.clip.natural = false;
      await resync();
    });
  }
  // Copy of a placement at `start` on `eid` with its own clip.
  async function copyItem(it, eid, start, length, offset) {
    if (it.kind === 'midi') {
      const full = length == null && offset == null;
      if (full) {
        const pid = await A.placeCopy(it.pid, eid, start, true);
        if (pid >= 0) {
          await resync();
          return P.items.find((x) => x.pid === pid) || null;
        }
      }
      await pullClip(it);
    }
    return addItem(eid, it.kind, copyClip(it.clip), start, length ?? it.length, offset ?? it.offset, it.looped, true);
  }
  const splitItem = (it, at) =>
    act('Split clip', async () => {
      const d = at - it.start;
      if (d <= 1 || d >= it.length - 1) {
        toast('Put the playhead inside the clip to split it.');
        return null;
      }
      const rid = await A.placeSplit(it.pid, at);
      if (rid >= 0) {
        await resync();
        const r = P.items.find((x) => x.pid === rid);
        if (r && it.kind === 'audio') r.clip = copyClip(it.clip);
        return r;
      }
      await pullClip(it);
      const right = { clip: copyClip(it.clip), start: at, length: it.length - d, offset: it.offset + d };
      await A.placeTrim(it.pid, it.start, d, it.offset, it.looped);
      return addItem(it.eid, it.kind, right.clip, right.start, right.length, right.offset, it.looped, true);
    });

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
  async function copySel() {
    const items = selItems();
    if (!items.length) return false;
    for (const it of items) await pullClip(it);
    const a = Math.min(...items.map((it) => it.start));
    const b = Math.max(...items.map((it) => it.start + it.length));
    S.clipboard = copyPieces(items, a, b);
    toast(items.length + (items.length === 1 ? ' clip copied.' : ' clips copied.'));
    paintActions();
    return true;
  }
  async function copyRange(r = S.range) {
    if (!r) return false;
    const eids = rangeEids(r);
    const items = P.items.filter((it) => eids.has(it.eid) && overlaps(it, r.a, r.b));
    for (const it of items) await pullClip(it);
    const base = Math.min(...[...eids].map(rowOf).filter((x) => x >= 0));
    S.clipboard = copyPieces(items, r.a, r.b, base);
    S.clipboard.span = r.b - r.a;
    for (const e of eids) A.autoFollow(e, ARR_AUTO_OP.COPY, toBeats(r.a), toBeats(r.b));
    toast('Time selection copied.');
    paintActions();
    return true;
  }
  // Empties [a, b) on the given tracks; clips that cross an edge keep their outer part.
  async function carve(eids, a, b) {
    for (const it of P.items.filter((x) => eids.has(x.eid) && overlaps(x, a, b))) {
      const end = it.start + it.length;
      if (it.start >= a - 1 && end <= b + 1) {
        await freeItem(it);
        continue;
      }
      if (it.kind === 'audio') it.clip.natural = false;
      if (it.start < a && end > b) {
        await pullClip(it);
        const clip = copyClip(it.clip);
        await A.placeTrim(it.pid, it.start, a - it.start, it.offset, it.looped);
        await addItem(it.eid, it.kind, clip, b, end - b, it.offset + (b - it.start), it.looped, true);
      } else if (it.start < a) await A.placeTrim(it.pid, it.start, a - it.start, it.offset, it.looped);
      else await A.placeTrim(it.pid, b, end - b, it.offset + (b - it.start), it.looped);
    }
    for (const e of eids) await A.autoFollow(e, ARR_AUTO_OP.DELETE, toBeats(a), toBeats(b));
    await resync();
  }
  async function cutAt(eids, tick) {
    for (const it of P.items.filter((x) => eids.has(x.eid) && x.start < tick - 1 && x.start + x.length > tick + 1)) await splitItem(it, tick);
  }
  async function shiftFrom(eids, from, delta) {
    for (const it of P.items.filter((x) => eids.has(x.eid) && x.start >= from - 1)) await A.placeMove(it.pid, it.eid, Math.max(0, it.start + delta));
    await resync();
  }
  async function pasteEntries(cb, tick, baseRow) {
    const made = [];
    for (const e of cb.entries) {
      let t = P.tracks[baseRow + e.row];
      if (!compatible(e.kind, t)) t = P.tracks.find((x) => compatible(e.kind, x));
      if (!t) continue;
      const it = await addItem(t.eid, e.kind, copyClip(e.clip), tick + e.at, e.length, e.offset, e.looped, true);
      if (it) made.push(it);
    }
    return made;
  }
  const pasteAt = (tick) =>
    act('Paste', async () => {
      const cb = S.clipboard;
      if (!cb || !cb.entries.length) return toast('Nothing to paste.');
      const base = S.range ? Math.min(...[...S.range.tracks].map(rowOf)) : Math.max(0, rowOf(S.selTrack));
      const made = await pasteEntries(cb, Math.max(0, tick), base);
      S.selClips = new Set(made);
      S.selKind = made.length ? 'clips' : S.selKind;
      toast(made.length ? made.length + (made.length === 1 ? ' clip pasted.' : ' clips pasted.') : 'No track here can take the copied clips.');
      followSelection();
      draw();
    });
  const deleteSel = () =>
    act('Delete clips', async () => {
      for (const it of selItems()) {
        await A.autoFollow(it.eid, ARR_AUTO_OP.DELETE, toBeats(it.start), toBeats(it.start + it.length));
        await freeItem(it);
      }
      S.selClips.clear();
      S.selKind = 'track';
      followSelection();
      await resync();
    });
  const splitSel = () =>
    act('Split clips', async () => {
      const at = snapT(playTick());
      const hit = selItems().filter((it) => at > it.start + 1 && at < it.start + it.length - 1);
      if (!hit.length) return toast('Put the playhead inside a selected clip to split it.');
      for (const it of hit) await splitItem(it, at);
    });
  // Copies right after the selection's span on the same tracks; the copies become the selection.
  const dupSel = () =>
    act('Duplicate clips', async () => {
      const items = selItems();
      if (!items.length) return;
      const a = Math.min(...items.map((it) => it.start));
      const b = Math.max(...items.map((it) => it.start + it.length));
      const made = [];
      for (const it of items) {
        const x = await copyItem(it, it.eid, it.start + (b - a));
        if (x) made.push(x);
      }
      for (const e of new Set(items.map((it) => it.eid))) await A.autoFollow(e, ARR_AUTO_OP.DUPLICATE, toBeats(a), toBeats(b));
      S.selClips = new Set(made);
      followSelection();
      draw();
    });
  const muteItems = (items, on) =>
    act(on ? 'Deactivate clip' : 'Activate clip', async () => {
      for (const it of items) {
        it.clip.mute = on;
        if (it.kind === 'audio') await A.audioClipExtSet(it.ecl, 5, on ? 1 : 0);
        else await A.midiClipMute(it.ecl, on);
      }
      dirty();
      paintActions();
      draw();
    });
  const renameItem = (it, name) =>
    act('Rename clip', async () => {
      it.clip.name = name;
      if (it.kind === 'midi') await A.midiClipNameSet(it.ecl, name);
      else await A.undoMark();
      dirty();
      draw();
    });
  const colourItems = (items, color) =>
    act('Clip colour', async () => {
      for (const it of items) {
        if (color) it.clip.color = color;
        else delete it.clip.color;
        if (it.kind === 'midi') await A.midiClipProp(it.ecl, 8, color ? arrColorIndex(color) : -1);
      }
      await A.undoMark();
      minis.clear();
      dirty();
      draw();
    });
  const loopItem = (it) =>
    act(it.looped ? 'Loop off' : 'Loop on', async () => {
      if (it.kind === 'midi' && (await A.midiClipGet(it.ecl, 1)) >= 0) {
        const on = (await A.midiClipGet(it.ecl, 1)) >= 0.5;
        await A.midiClipProp(it.ecl, 1, on ? 0 : 1);
        minis.delete(it.ecl);
      } else await A.placeTrim(it.pid, it.start, it.length, it.offset, !it.looped);
      await resync();
    });
  async function exportMidi(it) {
    const r = await A.midiClipExport(it.ecl);
    let bytes = r.value > 0 && r.doc ? r.doc : null;
    if (!bytes) {
      await pullClip(it);
      bytes = arrMidiFile(it.clip.notes, it.clip.length, bpm(), it.clip.name);
    }
    arrDownload(bytes, (it.clip.name || 'clip').replace(/[^\w\- ]+/g, '_') + '.mid', 'audio/midi');
  }
  async function reverseItem(it) {
    const c = it.clip;
    await act('Reverse clip', async () => {
      c.reverse = !c.reverse;
      if (it.kind === 'audio') await A.audioClipSet(it.ecl, 6, c.reverse ? 1 : 0);
      else await A.midiTool(it.ecl, 10, [], 0, 0, 0);
      dirty();
      draw();
    });
  }
  // One clip from everything in [a, b) on each track.
  async function consolidate(eids, a, b) {
    let n = 0;
    for (const t of P.tracks.filter((x) => eids.has(x.eid))) {
      if (!P.items.some((it) => it.eid === t.eid && overlaps(it, a, b))) continue;
      await cutAt(new Set([t.eid]), a);
      await cutAt(new Set([t.eid]), b);
      const old = P.items.filter((it) => it.eid === t.eid && overlaps(it, a, b));
      const name = (old[0] ? old[0].clip.name : t.name) + ' +';
      const pid = await A.consolidate(t.eid, a, b);
      if (pid < 0) continue;
      const ecl = await A.placeInfo(pid, 2);
      for (const it of old) await freeItem(it);
      if (t.kind !== 'audio') {
        const it = { id: P.nextId++, eid: t.eid, kind: 'midi', clip: { name, notes: [], length: b - a }, start: a, length: b - a, offset: 0, looped: false, pid, ecl };
        await pullClip(it);
        it.clip.name = name;
        A.midiClipNameSet(ecl, name);
        P.items.push(it);
      } else {
        const sid = await A.audioClipGet(ecl, 0);
        const frames = await A.sampleInfo(sid, 0);
        const nch = await A.sampleInfo(sid, 1);
        const rate = await A.sampleInfo(sid, 2);
        const chans = [];
        for (let c = 0; c < nch && frames > 0; c++) {
          const d = new Float32Array(frames);
          for (let off = 0; off < frames; off += 65536) {
            const r = await A.sampleRead(sid, c, off, Math.min(65536, frames - off));
            if (r.pcm) d.set(r.pcm, off);
          }
          chans.push(d);
        }
        await A.clipFree(1, ecl);
        await A.sampleFree(sid);
        if (!chans.length) continue;
        const ref = await lib.addSample(name, chans, rate, { tags: ['Consolidated'] });
        await addItem(t.eid, 'audio', { name, ref, seconds: frames / rate, gain: 1, fadeIn: 0, fadeOut: 0, reverse: false, transpose: 0, warp: false, mode: 0, natural: false }, a, b - a, 0, false, true);
      }
      n++;
    }
    await resync();
    return n;
  }
  const consolidateSel = () =>
    act('Consolidate', async () => {
      const items = selItems();
      if (S.range) return toast((await consolidate(S.range.tracks, S.range.a, S.range.b)) ? 'Consolidated.' : 'Nothing in the selection to consolidate.');
      if (!items.length) return;
      const a = Math.min(...items.map((it) => it.start));
      const b = Math.max(...items.map((it) => it.start + it.length));
      await consolidate(new Set(items.map((it) => it.eid)), a, b);
      S.selClips.clear();
    });
  const cropToRange = () =>
    rangeOp('Crop to selection', async (r, eids) => {
      const end = Math.max(...P.items.map((it) => it.start + it.length), r.b);
      await carve(eids, 0, r.a);
      await carve(eids, r.b, end + 1);
    });

  // ---------- time range ----------
  const rangeOp = (name, fn) =>
    act(name, async () => {
      const r = S.range;
      if (!r || !(r.b > r.a)) return toast('Select a time range first (SELECT tool, then drag).');
      await fn(r, rangeEids(r));
      paintActions();
      draw();
    });
  const rangeCut = () =>
    rangeOp('Cut', async (r, eids) => {
      await copyRange(r);
      await carve(eids, r.a, r.b);
    });
  const rangeDelete = () => rangeOp('Delete', (r, eids) => carve(eids, r.a, r.b));
  const rangeSplit = () =>
    rangeOp('Split at selection edges', async (r, eids) => {
      await cutAt(eids, r.a);
      await cutAt(eids, r.b);
    });
  const rangeInsert = () =>
    rangeOp('Insert silence', async (r) => {
      await cutAt(allEids(), r.a);
      await shiftFrom(allEids(), r.a, r.b - r.a);
      for (const e of allEids()) await A.autoFollow(e, ARR_AUTO_OP.INSERT_TIME, toBeats(r.a), toBeats(r.b));
    });
  const rangeDeleteTime = () =>
    rangeOp('Delete time', async (r) => {
      await carve(allEids(), r.a, r.b);
      await shiftFrom(allEids(), r.b, r.a - r.b);
      for (const e of allEids()) await A.autoFollow(e, ARR_AUTO_OP.DELETE_TIME, toBeats(r.a), toBeats(r.b));
      S.range = null;
    });
  const rangeCutTime = () =>
    rangeOp('Cut time', async (r) => {
      await copyRange(r);
      await carve(allEids(), r.a, r.b);
      await shiftFrom(allEids(), r.b, r.a - r.b);
      for (const e of allEids()) await A.autoFollow(e, ARR_AUTO_OP.DELETE_TIME, toBeats(r.a), toBeats(r.b));
      S.range = null;
    });
  const pasteTime = () =>
    act('Paste time', async () => {
      const cb = S.clipboard;
      if (!cb || !cb.entries.length) return toast('Nothing to paste.');
      const at = S.range ? S.range.a : snapT(playTick());
      await cutAt(allEids(), at);
      await shiftFrom(allEids(), at, cb.span);
      for (const e of allEids()) await A.autoFollow(e, ARR_AUTO_OP.INSERT_TIME, toBeats(at), toBeats(at + cb.span));
      const base = S.range ? Math.min(...[...S.range.tracks].map(rowOf)) : Math.max(0, rowOf(S.selTrack));
      await pasteEntries(cb, at, base);
      draw();
    });
  // Duplicate time: a copy of the range inserted after it, later material pushed right.
  const rangeDup = () =>
    rangeOp('Duplicate time', async (r, eids) => {
      const items = P.items.filter((it) => eids.has(it.eid) && overlaps(it, r.a, r.b));
      for (const it of items) await pullClip(it);
      const base = Math.min(...[...eids].map(rowOf));
      const cb = copyPieces(items, r.a, r.b, base);
      await cutAt(allEids(), r.b);
      await shiftFrom(allEids(), r.b, r.b - r.a);
      for (const e of eids) await A.autoFollow(e, ARR_AUTO_OP.DUPLICATE_TIME, toBeats(r.a), toBeats(r.b));
      await pasteEntries(cb, r.b, base);
      S.range = { ...r, a: r.b, b: r.b + (r.b - r.a) };
    });
  const rangeMute = () =>
    rangeOp('Deactivate', async (r, eids) => {
      await cutAt(eids, r.a);
      await cutAt(eids, r.b);
      const items = P.items.filter((it) => eids.has(it.eid) && it.start >= r.a - 1 && it.start + it.length <= r.b + 1);
      const on = !items.every((it) => it.clip.mute);
      await muteItems(items, on);
    });

  // ---------- action bar ----------
  function paintActions() {
    const items = selItems();
    const hasCb = !!(S.clipboard && S.clipboard.entries.length);
    const sel = S.selectTool;
    let list = [];
    if (S.range) {
      list = [
        { label: 'DUPLICATE', fn: rangeDup },
        { label: 'DELETE', fn: rangeDelete, danger: true },
        { label: 'COPY', fn: () => copyRange() },
        { label: 'CUT', fn: rangeCut },
        { label: 'PASTE', fn: () => pasteAt(S.range.a), disabled: !hasCb },
        { label: 'SPLIT', fn: rangeSplit },
        { label: 'LOOP', fn: () => setLoop(true, S.range.a, S.range.b) },
        { label: 'CONSOLIDATE', fn: consolidateSel },
        { label: 'MUTE', fn: rangeMute },
        { label: '⋯', fn: () => rangeMenu() },
      ];
    } else if (items.length) {
      const muted = items.every((it) => it.clip.mute);
      list = [
        { label: 'DUPLICATE', fn: dupSel },
        { label: 'DELETE', fn: deleteSel, danger: true },
        { label: 'COPY', fn: () => copySel() },
        { label: 'CUT', fn: async () => (await copySel()) && deleteSel() },
        { label: 'PASTE', fn: () => pasteAt(Math.max(...items.map((it) => it.start + it.length))), disabled: !hasCb },
        { label: 'SPLIT', fn: splitSel },
        { label: 'LOOP', fn: () => setLoop(true, Math.min(...items.map((it) => it.start)), Math.max(...items.map((it) => it.start + it.length))) },
        { label: 'CONSOLIDATE', fn: consolidateSel, disabled: items.length < 2 },
        { label: 'MUTE', fn: () => muteItems(items, !muted), active: muted },
        { label: '⋯', fn: () => clipMenu(items[0]) },
      ];
    } else if (S.selKind === 'track') {
      const t = trackOf(S.selTrack);
      if (t)
        list = [
          { label: 'DUPLICATE', fn: () => duplicateTrack(t) },
          { label: 'DELETE', fn: () => removeTrack(t), danger: true, disabled: t.eid === 0 },
          { label: 'PASTE', fn: () => pasteAt(snapT(playTick())), disabled: !hasCb },
          { label: '⋯', fn: () => trackMenu(t) },
        ];
    }
    if (S.auto && autoLanes && autoLanes.actions) autoLanes.actions().forEach((a) => list.push({ label: 'A·' + a.label, fn: a.run, disabled: a.disabled }));
    list.push({ label: 'SELECT', fn: () => setSelectTool(!sel), active: sel, cls: 'arr-act-tool' });
    detail.setActions(list);
    layout();
  }
  function rangeMenu() {
    arrSheetMenu('TIME SELECTION', [
      { label: 'DUPLICATE TIME', fn: rangeDup },
      { label: 'DELETE TIME', fn: rangeDeleteTime },
      { label: 'CUT TIME', fn: rangeCutTime },
      { label: 'PASTE TIME', fn: pasteTime, disabled: !S.clipboard },
      { label: 'INSERT SILENCE', fn: rangeInsert },
      { label: 'SPLIT AT EDGES', fn: rangeSplit },
      { label: 'CROP TO SELECTION', fn: cropToRange },
      { label: 'CONSOLIDATE', fn: consolidateSel },
      { label: 'LOOP SELECTION', fn: () => setLoop(true, S.range.a, S.range.b) },
      { label: 'CLEAR SELECTION', fn: () => ((S.range = null), followSelection(), draw()) },
    ]);
  }
  function clipMenu(it) {
    if (!it) return;
    const items = isSel(it) ? selItems() : [it];
    const midi = it.kind === 'midi';
    arrSheetMenu('CLIP · ' + (it.clip.name || ''), [
      { label: 'OPEN', fn: () => openClipDetail(it, 'half') },
      { label: 'CUT', fn: async () => (await copySel()) && deleteSel() },
      { label: 'COPY', fn: () => copySel() },
      { label: 'PASTE', fn: () => pasteAt(it.start + it.length), disabled: !S.clipboard },
      { label: 'DUPLICATE', fn: dupSel },
      { label: 'DELETE', fn: deleteSel, danger: true },
      { label: 'RENAME', fn: () => {
        const nm = arrAskName('Clip name', it.clip.name);
        if (nm) renameItem(it, nm);
      } },
      { label: 'COLOUR', fn: () => colourSheet(items) },
      { label: 'SPLIT AT PLAYHEAD', fn: () => splitItem(it, snapT(playTick())) },
      { label: it.clip.mute ? 'ACTIVATE' : 'DEACTIVATE', fn: () => muteItems(items, !it.clip.mute) },
      { label: 'LOOP ON / OFF', fn: () => loopItem(it) },
      { label: 'CONSOLIDATE', fn: consolidateSel, disabled: items.length < 2 },
      midi ? { label: 'DUPLICATE LOOP', fn: () => act('Duplicate loop', async () => (await A.midiClipOp(it.ecl, 0, 0, 0), minis.delete(it.ecl), resync())) } : null,
      midi ? { label: 'CROP CLIP', fn: () => act('Crop clip', async () => (await A.midiClipOp(it.ecl, 1, 0, 0), minis.delete(it.ecl), resync())) } : null,
      midi ? { label: 'EXPORT MIDI CLIP', fn: () => exportMidi(it) } : null,
      midi ? { label: 'SAVE TO LIBRARY', fn: async () => {
        await pullClip(it);
        await lib.addMidi(it.clip.name, { notes: it.clip.notes, length: it.clip.length });
        toast('“' + it.clip.name + '” saved to the library.');
      } } : null,
      midi ? { label: 'GROOVE…', fn: () => openGroovePool(ctx, { clip: it.ecl }) } : null,
      midi ? { label: 'KEY / SCALE…', fn: () => openScalePicker(ctx, { clip: it.ecl }) } : null,
      { label: 'REVERSE', fn: () => reverseItem(it) },
      !midi ? { label: 'WARP', fn: () => openClipDetail(it, 'full') } : null,
      ...(!midi ? convertMenuItems(ctx, { placementId: it.pid }) : []),
    ]);
  }
  function colourSheet(items) {
    const h = openSheet({ title: 'CLIP COLOUR', content: arrSwatches(items[0] && items[0].clip.color, (c) => (h.close(), colourItems(items, c)), 'TRACK') });
  }
  function trackMenu(t) {
    const midi = isMidi(t);
    arrSheetMenu('TRACK · ' + t.name, [
      { label: 'RENAME', fn: () => {
        const nm = arrAskName('Track name', t.name);
        if (nm) renameTrack(t, nm);
      } },
      { el: arrSwatches(t.color, (c) => colourTrack(t, c)) },
      { label: 'DUPLICATE', fn: () => duplicateTrack(t) },
      { label: 'DELETE', fn: () => removeTrack(t), danger: true, disabled: t.eid === 0 },
      { label: 'MOVE UP', fn: () => moveTrack(t, -1), keep: true },
      { label: 'MOVE DOWN', fn: () => moveTrack(t, 1), keep: true },
      { label: 'FREEZE / UNFREEZE', fn: () => freezeTrack(t) },
      midi ? { label: t.armed ? 'DISARM' : 'ARM', fn: () => setArm(t, !t.armed, true) } : null,
      midi ? { label: 'INSTRUMENT…', fn: () => instrumentMenu(t) } : null,
      midi && instType(t) !== 'none' ? { label: 'OPEN ' + (INST_LABEL[instType(t)] || ''), fn: () => openDevice(t) } : null,
      { label: 'DEVICES', fn: () => (selectTrack(t), detail.setTab('devices'), detail.setHeight('half'), mountDetail('devices')) },
    ]);
  }
  async function instrumentMenu(t) {
    const synthWhy = instType(t) === 'synth' ? 0 : await E.available(t.eid, 'synth');
    arrSheetMenu('INSTRUMENT · ' + t.name, [
      { note: 'The instrument can change at any time: the clips of the track stay.' },
      ...INST_TYPES.map((type) => ({
        label: INST_ICON[type] + ' ' + INST_LABEL[type] + (type === 'synth' && synthWhy > 0 ? ' · ' + (INST_REASON[synthWhy] || 'not available') : ''),
        active: instType(t) === type,
        disabled: type === 'synth' && synthWhy > 0,
        fn: async () => {
          if (await act('Instrument', () => setInstrument(t, type))) mountDetail();
        },
      })),
      { label: 'BROWSE…', fn: () => browse('instruments') },
    ]);
  }

  // ---------- detail panel ----------
  let roll = null;
  let rollKey = '';
  let chain = null;
  let chainTrack = -1;
  let audioEd = null;
  let audioKey = -1;
  function selectedClip() {
    const items = selItems();
    return items.length ? items[items.length - 1] : null;
  }
  function mountDetail(tab = detail.tab()) {
    if (tab === 'clip') {
      const it = selectedClip();
      if (!it) {
        dropRoll();
        dropAudio();
        detail.clipHost.innerHTML = '<div class="detail-empty">Select a clip, or double-tap an empty lane to make one.</div>';
        detail.setTitle('');
        return;
      }
      detail.setTitle(it.clip.name || '');
      if (it.kind === 'midi') {
        dropAudio();
        const key = it.eid + ':' + it.ecl;
        if (roll && rollKey === key) return;
        if (roll && roll.setClip) {
          roll.setClip(it.eid, it.ecl);
          rollKey = key;
          return;
        }
        detail.clipHost.innerHTML = '';
        roll = mountRoll(detail.clipHost, ctx, { track: it.eid, clipId: it.ecl });
        rollKey = key;
      } else {
        dropRoll();
        if (audioEd && audioKey === it.id) return;
        dropAudio();
        detail.clipHost.innerHTML = '';
        audioEd = openClipEditor({ ...editorCtx(), host: detail.clipHost }, it.id);
        audioKey = it.id;
      }
      layout();
      return;
    }
    const t = trackOf(S.selTrack);
    const id = t ? t.eid : S.selTrack;
    const tt = t || X.returns.find((x) => x.id === id) || X.master;
    detail.setTitle(tt ? tt.name : '');
    if (chain && chainTrack === id) {
      if (chain.refresh) chain.refresh();
      return;
    }
    if (chain && chain.setTrack) {
      chain.setTrack(id);
      chainTrack = id;
      return;
    }
    detail.devHost.innerHTML = '';
    chain = mountDeviceChain(detail.devHost, ctx, { track: id });
    chainTrack = id;
    layout();
  }
  function dropRoll() {
    if (roll) roll.destroy();
    roll = null;
    rollKey = '';
  }
  function dropAudio() {
    if (audioEd) {
      const e = audioEd;
      audioEd = null;
      e.close();
    }
    audioKey = -1;
  }
  // The panel follows the selection: a clip shows CLIP, a track DEVICES.
  function followSelection() {
    const it = selectedClip();
    if (it) {
      detail.setTab('clip');
      mountDetail('clip');
    } else if (S.selKind === 'track') {
      detail.setTab('devices');
      mountDetail('devices');
    }
    paintActions();
  }
  function openClipDetail(it, height) {
    selectClip(it);
    detail.setTab('clip');
    if (detail.height() === 'bar' || height === 'full') detail.setHeight(height || 'half');
    mountDetail('clip');
  }
  const editorCtx = () => ({
    engine,
    lib,
    call,
    rawCall,
    act,
    say: toast,
    bpm,
    dirty,
    draw,
    resync,
    trim,
    trackOf,
    item: (id) => P.items.find((x) => x.id === id),
    playTick,
    isPlaying: () => A.isPlaying(),
    seek,
    togglePlay,
    snaps: ARR_GRIDS.filter((g) => g[1] > 0).map((g) => [g[0], g[1]]),
    colors: ARR_PALETTE,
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
    copyRange: (it, a, b) => copyRange({ a, b, tracks: new Set([it.eid]) }),
    paste: async (it, tick) => {
      const cb = S.clipboard;
      return cb && cb.entries.length ? (await pasteEntries(cb, tick, rowOf(it.eid))).length : 0;
    },
    hasClipboard: () => !!(S.clipboard && S.clipboard.entries.length),
    clipboardSpan: () => (S.clipboard ? S.clipboard.span : 0),
    onHostClose: () => {
      audioEd = null;
      audioKey = -1;
    },
  });

  // ---------- context for the roll, device chain, browser and automation lanes ----------
  const ctx = {
    engine,
    lib,
    browserHost,
    getSelTrack: () => S.selTrack,
    setSelTrack: (i) => {
      const t = trackOf(i);
      if (t) selectTrack(t);
      else {
        S.selTrack = i;
        S.selKind = 'track';
        followSelection();
        renderRows();
      }
    },
    getSelClip: () => {
      const it = selectedClip();
      return it ? { track: it.eid, clipId: it.ecl, placementId: it.pid, kind: it.kind } : null;
    },
    getPlayheadBeats: () => playTick() / DAW_PPQN,
    getGridBeats: () => gridTicks() / DAW_PPQN,
    getTimeSel: () => (S.range ? { b0: S.range.a / DAW_PPQN, b1: S.range.b / DAW_PPQN, tracks: [...S.range.tracks] } : null),
    tracks: () =>
      P.tracks
        .map((t) => ({ index: t.eid, kind: t.kind === 'synth' ? 'midi' : t.kind, inst: t.kind === 'audio' ? null : instType(t), name: t.name, color: t.color, colorIndex: arrColorIndex(t.color), armed: !!t.armed, model: t.inst || null }))
        .concat(X.returns.map((r) => ({ index: r.id, kind: 'return', inst: null, name: r.name, color: r.color })))
        .concat(X.master ? [{ index: X.master.id, kind: 'master', inst: null, name: X.master.name, color: X.master.color }] : []),
    instModel: (i) => {
      const t = trackOf(i);
      return t && t.inst && t.inst.type !== 'synth' && t.inst.type !== 'none' ? t.inst : null;
    },
    setInstModel: (i, m) => {
      models.set(i, m);
      const t = trackOf(i);
      if (t && m) {
        t.inst = m;
        if (t.kind === 'synth') t.kind = 'midi';
      }
      renderRows();
    },
    renameTrack: (i, name) => {
      const t = trackOf(i);
      if (t) return renameTrack(t, name);
      return A.trackNameSet(i, name);
    },
    refresh: () => resync().then(() => mountDetail()),
    dirty,
    openDetail: (tab, height) => {
      detail.setTab(tab === 'clip' ? 'clip' : 'devices');
      if (height) detail.setHeight(height);
      mountDetail();
    },
    toast,
    dropTargetAt: (x, y) => dropTargetAt(x, y),
    setAutoVisible: (on) => setAutoVisible(on),
    openSynthEditor: (i) => {
      const t = trackOf(i);
      if (t) openSynthEditor(t);
    },
    // Device chain hooks: the instrument editors and the synth pages bound to the track.
    openInstEditor: (i, opts) => {
      const t = trackOf(i);
      return t ? openDevice(t, opts) : null;
    },
    openSynth: (i, o) => {
      window.dispatchEvent(new CustomEvent('synth-editor-open', { detail: { track: i, name: (o && o.name) || '', target: o && o.target } }));
      return true;
    },
    // Piano roll: the playing clip of the track while following.
    onFollow: (pl) => {
      const it = pl && P.items.find((x) => x.pid === (pl.id ?? pl.pid));
      if (it && !isSel(it)) selectClip(it);
    },
    undo: () => histStep(-1),
    redo: () => histStep(1),
    act,
  };
  installScaleCtx(ctx);
  const reloadScale = () => ctx.reloadScale && ctx.reloadScale();
  keyBtn = songScaleButton(ctx);
  function browse(category, target) {
    if (!category && isBrowserOpen()) return closeBrowser();
    window.dispatchEvent(new CustomEvent('browser-open', { detail: { mode: 'browse', category, track: S.selTrack, target } }));
    if (!isBrowserOpen()) openBrowser(ctx, { category, target });
  }
  function dropTargetAt(x, y) {
    const el = document.elementFromPoint(x, y);
    if (!el) return null;
    if (detail.devHost.contains(el)) return { type: 'chain', track: S.selTrack };
    const row = el.closest && el.closest('.arr-row');
    if (row && rowsEl.contains(row)) {
      const id = Number(row.dataset.track);
      if (row.dataset.type === 'add') return { type: 'empty' };
      if (el.closest('.arr-head')) return { type: 'track', track: id };
      const cv = row.querySelector('.arr-lane');
      const r = cv.getBoundingClientRect();
      return { type: 'lane', track: id, beats: Math.max(0, snapT(arrT(view(), x - r.left))) / DAW_PPQN };
    }
    if (scroller.contains(el) || (el.closest && el.closest('.arr-add'))) return { type: 'empty' };
    return null;
  }

  // ---------- automation lanes ----------
  let autoLanes = null;
  try {
    autoLanes = mountAutoLanes(ctx);
  } catch (e) {
    autoLanes = null;
  }
  function setAutoVisible(on) {
    S.auto = !!on;
    if (autoLanes) autoLanes.setVisible(S.auto);
    renderRows();
    paintActions();
    paintTransport();
  }

  // ---------- rows ----------
  const view = () => ({ scroll: S.scroll, zoom: S.zoom, bpb: S.bpb, playTick: playTick(), loop: P.loop, range: S.range });
  let rowEls = [];
  function headEl(o) {
    const h = document.createElement('div');
    h.className = 'arr-head' + (o.selected ? ' is-selected' : '');
    h.style.setProperty('--trk', o.color);
    const name = document.createElement('div');
    name.className = 'arr-head-name';
    name.textContent = o.name;
    const top = document.createElement('div');
    top.className = 'arr-head-top';
    const icon = document.createElement('span');
    icon.className = 'arr-head-icon';
    icon.textContent = o.icon || '';
    top.append(icon, name);
    const btns = document.createElement('div');
    btns.className = 'arr-head-btns';
    (o.buttons || []).forEach((b) => b && btns.appendChild(b));
    h.append(top, btns);
    arrPress(h, { tap: (e) => !e.target.closest('button') && o.tap(), long: (e) => !e.target.closest('button') && o.long && o.long() });
    return h;
  }
  const hb = (label, cls, on, fn, title) => {
    const b = arrBtn(label, 'arr-hbtn ' + cls + (on ? ' is-active' : ''), title || label, (e) => {
      e.stopPropagation();
      fn();
    });
    b.setAttribute('aria-pressed', String(!!on));
    return b;
  };
  function renderRows() {
    rowsEl.innerHTML = '';
    rowEls = [];
    const anySolo = P.tracks.some((t) => t.solo);
    const mk = (type, id, head, extra) => {
      const row = document.createElement('div');
      row.className = 'arr-row arr-row-' + type;
      row.dataset.type = type;
      row.dataset.track = String(id);
      row.style.height = ARR_ROW_H + 'px';
      const cv = document.createElement('canvas');
      cv.className = 'arr-lane';
      cv.style.touchAction = 'none';
      row.append(head, cv);
      rowsEl.appendChild(row);
      rowEls.push({ type, id, row, cv, ...extra });
      if (autoLanes && S.auto) {
        const a = autoLanes.rowsFor(id);
        if (a) rowsEl.appendChild(a);
      }
    };
    P.tracks.forEach((t) => {
      const midi = isMidi(t);
      const arm = midi ? hb('●', 'arr-arm', t.armed, () => setArm(t, !t.armed), 'Arm ' + t.name + ' for recording') : null;
      if (arm) arrPress(arm, { long: () => setArm(t, !t.armed, true) });
      const head = headEl({
        name: t.name,
        color: t.color,
        icon: INST_ICON[instType(t)] || '',
        selected: S.selTrack === t.eid && S.selKind === 'track',
        tap: () => selectTrack(t),
        long: () => trackMenu(t),
        buttons: [
          arm,
          hb('M', 'arr-mute', t.mute, () => {
            t.mute = !t.mute;
            A.stripSet(t.eid, 2, t.mute ? 1 : 0);
            renderRows();
            dirty();
          }, 'Mute ' + t.name),
          hb('S', 'arr-solo', t.solo, () => {
            t.solo = !t.solo;
            A.stripSet(t.eid, 3, t.solo ? 1 : 0);
            renderRows();
            dirty();
          }, 'Solo ' + t.name),
        ],
      });
      head.querySelector('.arr-head-icon').addEventListener('click', (e) => {
        e.stopPropagation();
        selectTrack(t);
        if (midi && instType(t) === 'none') browse('instruments');
        else {
          detail.setTab('devices');
          if (detail.height() === 'bar') detail.setHeight('half');
          mountDetail('devices');
        }
      });
      mk('track', t.eid, head, { t, dim: t.mute || (anySolo && !t.solo) });
    });
    X.returns.concat(X.master ? [X.master] : []).forEach((r) => {
      const head = headEl({
        name: r.name,
        color: r.color,
        icon: r.kind === 'master' ? 'Σ' : '↩',
        selected: S.selTrack === r.id && S.selKind === 'track',
        tap: () => ctx.setSelTrack(r.id),
        long: () => returnMenu(r),
        buttons: [
          hb('M', 'arr-mute', r.mute, () => {
            r.mute = !r.mute;
            A.stripSet(r.id, 2, r.mute ? 1 : 0);
            renderRows();
          }, 'Mute ' + r.name),
        ],
      });
      mk(r.kind, r.id, head, { r });
    });
    const add = document.createElement('div');
    add.className = 'arr-row arr-add';
    add.dataset.type = 'add';
    add.append(
      arrBtn('+ MIDI', 'arr-add-btn arr-add-midi', 'Add a MIDI track', () =>
        act('Add MIDI track', async () => {
          const t = await addTrack('midi');
          if (t) selectTrack(t);
        })
      ),
      arrBtn('+ AUDIO', 'arr-add-btn arr-add-audio', 'Add an audio track', () =>
        act('Add audio track', async () => {
          const t = await addTrack('audio');
          if (t) selectTrack(t);
        })
      ),
      arrBtn('+ RETURN', 'arr-add-btn arr-add-return', 'Show a return track', () =>
        act('Add return track', async () => {
          if ((await A.returnAdd()) < 0) toast('Both return tracks are in use.');
          await resync();
        })
      )
    );
    rowsEl.appendChild(add);
    draw();
  }
  function returnMenu(r) {
    arrSheetMenu(r.name, [
      { label: 'RENAME', fn: () => {
        const nm = arrAskName('Name', r.name);
        if (nm) act('Rename', async () => (await A.trackNameSet(r.id, nm), resync()));
      } },
      { el: arrSwatches(r.color, (c) => act('Track colour', async () => (await A.trackSet(r.id, 0, arrColorIndex(c)), resync()))) },
      { label: 'DEVICES', fn: () => (ctx.setSelTrack(r.id), detail.setHeight('half')) },
      r.kind === 'return' ? { label: 'DELETE', danger: true, fn: () => act('Delete return', async () => (await A.trackRemove(r.id), resync())) } : null,
    ]);
  }

  // ---------- drawing ----------
  function draw() {
    const V = view();
    arrDrawRuler(ruler, V);
    if (markers) mkDrawRuler(ruler, V, markers.markers());
    rowEls.forEach((re) => {
      if (re.type !== 'track') {
        arrDrawLane(re.cv, V, { h: ARR_ROW_H, color: re.r.color, selected: S.selTrack === re.id, items: [] });
        return;
      }
      const t = re.t;
      const items = P.items
        .filter((it) => it.eid === t.eid)
        .map((it) => {
          const mini = miniOf(it);
          return {
            it,
            mini,
            audio: it.kind === 'audio' ? { pk: peakCache.get(it.clip.ref), srcTicks: srcTicks(it), reverse: it.clip.reverse } : null,
            sel: isSel(it),
            name: it.clip.name,
            color: it.clip.color || (mini && mini.color) || null,
            mute: !!it.clip.mute,
            ghost: S.drag && S.drag.ghost === it,
          };
        });
      let take = null;
      const tk = R.on && R.takes.get(t.eid);
      if (tk) {
        const live = P.items.find((x) => x.pid === tk.pid);
        if (!live) {
          const m = minis.get(tk.clip) || (refreshMini({ ecl: tk.clip, kind: 'midi', clip: { length: tk.len } }), null);
          const fake = { kind: 'midi', start: tk.start, length: tk.len, offset: 0, looped: false, clip: { length: tk.len } };
          items.push({ it: fake, mini: m, sel: false, name: 'REC', color: '#e04040' });
        }
      } else if (R.on && R.state === 2 && t.armed) {
        const notes = R.pending.get(t.eid) || [];
        const n = [];
        notes.forEach((x) => n.push(x.start, x.len, x.pitch));
        take = { start: R.start, end: playTick(), notes: n };
      }
      arrDrawLane(re.cv, V, {
        h: ARR_ROW_H,
        color: t.color,
        dim: re.dim,
        selected: S.selTrack === t.eid,
        inRange: !!(S.range && S.range.tracks.has(t.eid)),
        drop: S.drop === t.eid,
        items,
        take,
      });
    });
    if (autoLanes && S.auto) autoLanes.setView({ beat0: S.scroll, pxPerBeat: S.zoom });
    paintTransport();
  }
  function zoomBy(k, anchorX) {
    const w = (rowEls[0] && rowEls[0].cv.clientWidth) || 260;
    const ax = anchorX ?? w / 2;
    const beat = S.scroll + ax / S.zoom;
    S.zoom = Math.max(2, Math.min(320, S.zoom * k));
    S.scroll = Math.max(0, beat - ax / S.zoom);
    draw();
  }

  // ---------- lane gestures ----------
  const pts = new Map();
  let gest = null;
  let pressTimer = 0;
  let lastTap = { t: 0, x: 0, y: 0 };
  function rowAtY(clientY) {
    for (const re of rowEls) {
      const r = re.row.getBoundingClientRect();
      if (clientY >= r.top && clientY < r.bottom) return re;
    }
    return null;
  }
  function hitAt(clientX, clientY) {
    const re = rowAtY(clientY);
    if (!re) return null;
    const r = re.cv.getBoundingClientRect();
    const x = clientX - r.left;
    const tick = arrT(view(), x);
    if (re.type !== 'track') return { re, x, tick, it: null };
    const its = P.items.filter((it) => it.eid === re.id && tick >= it.start && tick <= it.start + it.length);
    const it = its[its.length - 1] || null;
    let zone = 'body';
    if (it) {
      const w = arrX(view(), it.start + it.length) - arrX(view(), it.start);
      const e = Math.min(18, w / 3);
      if (x - arrX(view(), it.start) < e) zone = 'left';
      else if (arrX(view(), it.start + it.length) - x < e) zone = 'right';
    }
    return { re, x, tick, it, zone };
  }
  rowsEl.addEventListener('pointerdown', (e) => {
    if (!e.target.classList || !e.target.classList.contains('arr-lane')) return;
    pts.set(e.pointerId, { x: e.clientX, y: e.clientY });
    try {
      rowsEl.setPointerCapture(e.pointerId);
    } catch (_) {}
    if (pts.size === 2) {
      clearTimeout(pressTimer);
      const [a, b] = [...pts.values()];
      const r = e.target.getBoundingClientRect();
      gest = { kind: 'pinch', d0: Math.abs(a.x - b.x) || 1, mx: (a.x + b.x) / 2 - r.left, z0: S.zoom, s0: S.scroll };
      if (S.drag) cancelDrag();
      return;
    }
    if (pts.size > 2) return;
    const h = hitAt(e.clientX, e.clientY);
    gest = { kind: 'press', x0: e.clientX, y0: e.clientY, s0: S.scroll, top0: scroller.scrollTop, hit: h, it: h && h.it, moved: false };
    if (gest.it && !S.selectTool) {
      const g0 = gest;
      pressTimer = setTimeout(() => {
        if (gest !== g0 || g0.moved) return;
        g0.kind = 'done';
        if (navigator.vibrate) navigator.vibrate(10);
        if (!isSel(g0.it)) selectClip(g0.it);
        clipMenu(g0.it);
      }, 500);
    }
  });
  function cancelDrag() {
    if (!S.drag) return;
    S.drag.items.forEach((m) => Object.assign(m.it, m.orig));
    S.drag = null;
    draw();
  }
  rowsEl.addEventListener('pointermove', (e) => {
    if (!pts.has(e.pointerId)) return;
    pts.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (!gest) return;
    if (gest.kind === 'pinch') {
      if (pts.size < 2) return;
      const [a, b] = [...pts.values()];
      const d = Math.abs(a.x - b.x) || 1;
      const beat = gest.s0 + gest.mx / gest.z0;
      S.zoom = Math.max(2, Math.min(320, (gest.z0 * d) / gest.d0));
      S.scroll = Math.max(0, beat - gest.mx / S.zoom);
      draw();
      return;
    }
    if (!['press', 'drag', 'range', 'scroll'].includes(gest.kind)) return;
    const dx = e.clientX - gest.x0;
    const dy = e.clientY - gest.y0;
    if (!gest.moved && Math.hypot(dx, dy) < 8) return;
    if (!gest.moved) {
      gest.moved = true;
      clearTimeout(pressTimer);
      if (S.selectTool && gest.hit) gest.kind = 'range';
      else if (gest.it) {
        gest.kind = 'drag';
        const group = isSel(gest.it) && gest.hit.zone === 'body' ? selItems() : [gest.it];
        if (!isSel(gest.it)) selectClip(gest.it);
        S.drag = { ghost: null, items: group.map((it) => ({ it, orig: { eid: it.eid, start: it.start, length: it.length, offset: it.offset }, row: rowOf(it.eid) })) };
      } else gest.kind = 'scroll';
    }
    const V = view();
    if (gest.kind === 'scroll') {
      S.scroll = Math.max(0, gest.s0 - dx / S.zoom);
      scroller.scrollTop = gest.top0 - dy;
      draw();
      return;
    }
    if (gest.kind === 'range') {
      const r0 = gest.hit.re.row.getBoundingClientRect();
      const t0 = Math.max(0, snapT(arrT(V, gest.x0 - r0.left)));
      const t1 = Math.max(0, snapT(arrT(V, e.clientX - r0.left)));
      const reB = rowAtY(e.clientY) || gest.hit.re;
      const i0 = P.tracks.findIndex((t) => t.eid === gest.hit.re.id);
      const i1 = P.tracks.findIndex((t) => t.eid === reB.id);
      const lo = Math.max(0, Math.min(i0, i1 < 0 ? i0 : i1));
      const hi = Math.max(i0, i1 < 0 ? i0 : i1);
      S.range = { a: Math.min(t0, t1), b: Math.max(t0, t1), tracks: new Set(P.tracks.slice(lo, hi + 1).map((t) => t.eid)) };
      S.selClips.clear();
      S.selKind = 'range';
      draw();
      return;
    }
    if (gest.kind === 'drag' && S.drag) {
      const dt = (dx / S.zoom) * DAW_PPQN;
      const zone = gest.hit.zone;
      if (zone === 'body') {
        const lead = S.drag.items.find((m) => m.it === gest.it) || S.drag.items[0];
        const minStart = Math.min(...S.drag.items.map((m) => m.orig.start));
        const shift = Math.max(-minStart, snapT(lead.orig.start + dt) - lead.orig.start);
        const reB = rowAtY(e.clientY);
        const dRow = reB && reB.type === 'track' ? P.tracks.findIndex((t) => t.eid === reB.id) - rowOf(lead.orig.eid) : 0;
        const ok = S.drag.items.every((m) => compatible(m.it.kind, P.tracks[m.row + dRow]));
        S.drag.items.forEach((m) => {
          m.it.start = m.orig.start + shift;
          m.it.eid = ok ? P.tracks[m.row + dRow].eid : m.orig.eid;
        });
      } else {
        const it = gest.it;
        const o = S.drag.items.find((m) => m.it === it).orig;
        if (zone === 'left') {
          const ns = Math.max(Math.max(0, o.start - o.offset), Math.min(o.start + o.length - 60, snapT(o.start + dt)));
          it.start = ns;
          it.offset = o.offset + (ns - o.start);
          it.length = o.length - (ns - o.start);
        } else it.length = Math.max(60, snapT(o.start + o.length + dt) - o.start);
      }
      draw();
    }
  });
  function commitDrag(g0) {
    const d = S.drag;
    S.drag = null;
    if (!d) return;
    const zone = g0.hit.zone;
    if (zone === 'body') {
      const moved = d.items.filter((m) => m.it.eid !== m.orig.eid || m.it.start !== m.orig.start);
      if (!moved.length) return draw();
      act(moved.length > 1 ? 'Move clips' : 'Move clip', async () => {
        for (const m of moved) {
          await A.placeMove(m.it.pid, m.it.eid, m.it.start);
          await A.autoFollow(m.orig.eid, ARR_AUTO_OP.MOVE, toBeats(m.orig.start), toBeats(m.orig.start + m.orig.length), toBeats(m.it.start - m.orig.start));
        }
        await resync();
      });
      return;
    }
    const m = d.items.find((x) => x.it === g0.it);
    const it = g0.it;
    const o = m.orig;
    const target = zone === 'left' ? it.start : it.start + it.length;
    Object.assign(it, o);
    edge(it, zone === 'left' ? 0 : 1, target);
  }
  const endPointer = (e) => {
    if (!pts.has(e.pointerId)) return;
    pts.delete(e.pointerId);
    clearTimeout(pressTimer);
    if (!gest) return;
    if (gest.kind === 'pinch') {
      gest = pts.size ? { kind: 'done' } : null;
      return;
    }
    if (pts.size > 0) return;
    const g0 = gest;
    gest = null;
    if (e.type === 'pointercancel') return cancelDrag();
    if (g0.kind === 'drag') return commitDrag(g0);
    if (g0.kind === 'range') {
      if (S.range && !(S.range.b > S.range.a)) S.range = null;
      followSelection();
      draw();
      return;
    }
    if (g0.kind !== 'press' || !g0.hit) return;
    const now = performance.now();
    const dbl = now - lastTap.t < 320 && Math.abs(e.clientX - lastTap.x) < 24 && Math.abs(e.clientY - lastTap.y) < 24;
    lastTap = dbl ? { t: 0, x: 0, y: 0 } : { t: now, x: e.clientX, y: e.clientY };
    const h = g0.hit;
    if (h.it) {
      if (dbl) return openClipDetail(h.it, 'half');
      if (S.selectTool) return selectClip(h.it, true);
      return selectClip(h.it);
    }
    if (h.re.type !== 'track') return ctx.setSelTrack(h.re.id);
    const t = h.re.t;
    if (dbl && isMidi(t)) return createClipAt(t, h.tick);
    if (S.selectTool) {
      // Tap with SELECT on selects that bar on all tracks.
      const bar = S.bpb * DAW_PPQN;
      const a = Math.floor(h.tick / bar) * bar;
      S.range = { a, b: a + bar, tracks: allEids() };
      S.selClips.clear();
      S.selKind = 'range';
      followSelection();
      return draw();
    }
    S.selClips.clear();
    S.range = null;
    selectTrack(t);
  };
  rowsEl.addEventListener('pointerup', endPointer);
  rowsEl.addEventListener('pointercancel', endPointer);
  rowsEl.addEventListener('contextmenu', (e) => e.preventDefault());

  // Double-tap on an empty MIDI lane: a new clip (one bar at the grid position, or the selected time range).
  const createClipAt = (t, tick) =>
    act('New clip', async () => {
      const bar = S.bpb * DAW_PPQN;
      let a = floorT(tick);
      let len = bar;
      if (S.range && S.range.tracks.has(t.eid) && tick >= S.range.a && tick <= S.range.b) {
        a = S.range.a;
        len = S.range.b - S.range.a;
      }
      const next = P.items.filter((it) => it.eid === t.eid && it.start > a).reduce((m, it) => Math.min(m, it.start), Infinity);
      if (next - a < len) len = Math.max(DAW_PPQN / 4, next - a);
      const pid = await A.midiClipCreate(t.eid, a, len);
      let it = null;
      if (pid >= 0) {
        await resync();
        it = P.items.find((x) => x.pid === pid) || null;
        if (it) {
          it.clip.name = it.clip.name && !/^Clip \d+$/.test(it.clip.name) ? it.clip.name : 'Clip ' + it.id;
          A.midiClipNameSet(it.ecl, it.clip.name);
        }
      } else it = await addItem(t.eid, 'midi', { name: 'Clip ' + P.nextId, notes: [], length: len }, a, len, 0, false, true);
      if (it) openClipDetail(it, 'half');
    });

  // ---------- ruler ----------
  let rg = null;
  ruler.addEventListener('pointerdown', (e) => {
    try {
      ruler.setPointerCapture(e.pointerId);
    } catch (_) {}
    const r = ruler.getBoundingClientRect();
    rg = { x0: e.clientX - r.left, t0: Math.max(0, snapT(arrT(view(), e.clientX - r.left))), moved: false };
  });
  ruler.addEventListener('pointermove', (e) => {
    if (!rg) return;
    const r = ruler.getBoundingClientRect();
    const x = e.clientX - r.left;
    if (!rg.moved && Math.abs(x - rg.x0) < 10) return;
    rg.moved = true;
    const t1 = Math.max(0, snapT(arrT(view(), x)));
    if (t1 !== rg.t0) setLoop(true, Math.min(rg.t0, t1), Math.max(rg.t0, t1));
  });
  ruler.addEventListener('pointerup', () => {
    if (rg && !rg.moved) {
      if (S.selectTool) {
        const bar = S.bpb * DAW_PPQN;
        const a = Math.floor(rg.t0 / bar) * bar;
        S.range = { a, b: a + bar, tracks: allEids() };
        S.selClips.clear();
        S.selKind = 'range';
        followSelection();
        draw();
      } else seek(rg.t0);
    }
    rg = null;
  });
  ruler.addEventListener('pointercancel', () => (rg = null));

  // ---------- mixer ----------
  markers = mountMarkers({
    ext: () => (P.ext = P.ext || {}),
    dirty: () => dirty(),
    toast: (m) => toast(m),
    seek: (t) => seek(t),
    playTick: () => playTick(),
    bpb: () => S.bpb,
    setSig: (n) => {
      P.metro.bpb = S.bpb = n;
      applyMetro();
      dirty();
      draw();
    },
    loop: () => P.loop,
    setLoop: (on, a, b) => setLoop(on, a, b),
    ruler,
    view: () => view(),
    snap: (t) => snapT(t),
    selectTool: () => S.selectTool,
    engine,
    masterId: () => Promise.resolve(X.master ? X.master.id : -1),
    bpm: () => bpm(),
    setBpm: (v) => A.setBpm(v),
    metro: () => P.metro,
    setMetro: (o) => {
      Object.assign(P.metro, o);
      applyMetro();
      dirty();
      paintTransport();
    },
    draw: () => draw(),
  });
  let mixPage = null;
  const mixAdapter = {
    async strips() {
      await syncTracks();
      const tr = P.tracks.map((t) => ({ id: t.eid, kind: 'track', name: t.name, color: t.color, armed: !!t.armed, selected: t.eid === S.selTrack, metered: t.eid < 16 }));
      const rs = X.returns.map((r) => ({ id: r.id, kind: 'return', name: r.name, color: r.color, metered: true }));
      return tr.concat(rs, X.master ? [{ id: X.master.id, kind: 'master', name: X.master.name, color: X.master.color, metered: true }] : []);
    },
    get: (id, f) => A.stripGet(id, f),
    set(id, f, v) {
      const t = trackOf(id);
      if (t) {
        if (f === 0) t.gain = v;
        else if (f === 1) t.pan = v;
        else if (f === 2) t.mute = v >= 0.5;
        else if (f === 3) t.solo = v >= 0.5;
      }
      const r = X.returns.find((x) => x.id === id) || (X.master && X.master.id === id ? X.master : null);
      if (r && f === 2) r.mute = v >= 0.5;
      dirty();
      return A.stripSet(id, f, v);
    },
    arm: (id, on) => {
      const t = trackOf(id);
      if (t) setArm(t, on);
    },
    select: (id) => {
      const t = trackOf(id);
      if (t) selectTrack(t);
    },
    rename: (id, n) => ctx.renameTrack(id, n),
    openDevice: (id) => {
      const t = trackOf(id);
      if (t) openDevice(t);
    },
    ext: () => (P.ext = P.ext || {}),
    dirty: () => dirty(),
    toast: (m) => toast(m),
    act: (name, fn) => act(name, fn),
    state: () => A.state(),
    peaks: (st, id) => {
      const o = 12 + id * 8;
      return st && st.length > o + 3 ? [st[o + 2], st[o + 3]] : [0, 0];
    },
    busPeaks: (id) => Promise.all([A.busPeak(id, 0), A.busPeak(id, 1)]),
    loud: (id) => Promise.all([0, 1, 2, 3, 4].map((w) => A.loudRead(id, w))),
    loudReset: (id) => A.loudReset(id),
    closed: () => renderRows(),
    chanGet: (id, f) => A.chanGet(id, f),
    chanSet: (id, f, v) => (dirty(), A.chanSet(id, f, v)),
    vcaGet: (g, f) => A.vcaGet(g, f),
    vcaSet: (g, f, v) => (dirty(), A.vcaSet(g, f, v)),
    mode: (which, v) => (v >= 0 && dirty(), A.consoleMode(which, v === undefined ? -1 : v)),
    snap: (op, slot) => (dirty(), A.snap(op, slot)),
    snapInfo: () => A.snapInfo(),
  };
  function openMixer() {
    if (!mixPage) mixPage = mountMixPage({ mix: mixAdapter });
    mixPage.open();
  }

  // ---------- frame loop ----------
  let raf = 0;
  let lastBpm = 0;
  function frame() {
    raf = 0;
    if (!root.isConnected || root.offsetParent === null) return;
    const st = A.state();
    if (st) {
      lastState = st;
      if (st[0] >= 0.5 && S.follow && !gest) {
        const w = (rowEls[0] && rowEls[0].cv.clientWidth) || 260;
        const xp = arrX(view(), st[1]);
        if (xp > w * 0.9 || xp < 0) S.scroll = Math.max(0, st[1] / DAW_PPQN - (w * 0.1) / S.zoom);
      }
    }
    const b = bpm();
    if (b !== lastBpm) {
      lastBpm = b;
      P.items.forEach((it) => {
        if (it.kind === 'audio' && !it.clip.warp && it.clip.natural && it.offset === 0 && !it.looped) A.placeTrim(it.pid, it.start, Math.max(1, it.clip.seconds * ticksPerSec()), 0, false);
      });
    }
    if (R.on) pollRecord();
    draw();
    if (R.on || A.isPlaying() || (st && st[0] >= 0.5)) raf = requestAnimationFrame(frame);
  }
  function kick() {
    if (!raf) raf = requestAnimationFrame(frame);
  }
  window.addEventListener('resize', () => {
    layout();
    kick();
  });
  document.addEventListener('visibilitychange', kick);
  engine.on('param', (id) => {
    if (id === 8 || id === 1) kick();
  });
  setInterval(kick, 500);
  window.addEventListener('arrange-show', () => {
    resync();
    requestAnimationFrame(layout);
    kick();
  });

  // ---------- project ----------
  function serialize() {
    return {
      v: 3,
      id: P.id,
      name: P.name,
      bpm: bpm(),
      loop: { ...P.loop },
      metro: { ...P.metro },
      rec: { ...P.rec },
      selTrack: S.selTrack,
      tracks: P.tracks.map((t) => ({ eid: t.eid, kind: t.kind, name: t.name, userNamed: !!t.userNamed, color: t.color, gain: t.gain, pan: t.pan, mute: t.mute, solo: t.solo, armed: !!t.armed, inst: t.inst, stash: t.stash })),
      items: P.items.map((it) => ({ eid: it.eid, kind: it.kind, start: it.start, length: it.length, offset: it.offset, looped: it.looped, clip: it.clip })),
      ext: P.ext || {},
    };
  }
  async function clearSession() {
    for (const it of P.items) await A.clipFree(it.kind === 'midi' ? 0 : 1, it.ecl);
    for (const t of P.tracks) if (t.eid !== 0) await A.trackRemove(t.eid);
    await A.stripSet(0, 0, 1);
    await A.stripSet(0, 1, 0);
    await A.stripSet(0, 2, 0);
    await A.stripSet(0, 3, 0);
    P = blankProject();
    clearSel();
    S.selTrack = 0;
    R.on = false;
    E.select(0);
    minis.clear();
  }
  async function load(doc) {
    restoring = true;
    try {
      await A.layout();
      await clearSession();
      if (!doc || !Array.isArray(doc.tracks)) return;
      P.id = doc.id || '';
      P.name = doc.name || 'Untitled';
      const map = new Map([[0, 0]]);
      const first = doc.tracks.find((t) => t.eid === 0) || doc.tracks.find((t) => t.kind === 'synth');
      if (first) {
        Object.assign(P.tracks[0], { name: first.name, color: first.color, gain: first.gain ?? 1, pan: first.pan ?? 0, mute: !!first.mute, solo: !!first.solo });
        if (first.inst && first.inst.type && first.inst.type !== 'synth') await setInstrument(P.tracks[0], first.inst.type, first.inst.sampler || first.inst.kit);
        applyStrip(P.tracks[0]);
        pushTrackLook(P.tracks[0]);
      }
      for (const t of doc.tracks) {
        if (t === first) continue;
        const nt = t.kind === 'sampler' ? await addTrack('midi', { ...t, inst: instFromLegacy(t.sampler) }) : await addTrack(t.kind === 'synth' ? 'midi' : t.kind, t);
        if (!nt) continue;
        map.set(t.eid, nt.eid);
        if (t.armed) setArm(nt, true, true);
      }
      for (const it of doc.items || []) {
        if (!map.has(it.eid)) continue;
        const x = { id: P.nextId++, eid: map.get(it.eid), kind: it.kind, clip: it.clip, start: it.start, length: it.length, offset: it.offset || 0, looped: !!it.looped, pid: -1, ecl: -1 };
        if (await realise(x)) P.items.push(x);
      }
      P.ext = doc.ext && typeof doc.ext === 'object' ? doc.ext : {};
      P.loop = { ...P.loop, ...(doc.loop || {}) };
      setLoop(P.loop.on, P.loop.start, P.loop.end);
      P.metro = { ...P.metro, ...(doc.metro || {}) };
      S.bpb = P.metro.bpb;
      applyMetro();
      P.rec = { ...P.rec, ...(doc.rec || {}) };
      applyRecOpts();
      selectTrack(trackOf(map.get(doc.selTrack ?? 0) ?? 0) || P.tracks[0], true);
    } finally {
      restoring = false;
      await syncFromEngine();
      await histReset();
      reloadScale();
    }
  }
  async function newProject() {
    await load(null);
    P.id = '';
    P.name = 'Untitled';
    renderRows();
    dirty();
  }
  async function saveAs(name) {
    const nm = (name || window.prompt('Project name', P.name) || '').trim();
    if (!nm) return null;
    await pullAll();
    P.name = nm;
    P.id = Date.now().toString(36);
    const doc = serialize();
    await dawWriteJson('project-' + P.id + '.json', doc);
    const idx = (await dawReadJson(ARR_INDEX, [])) || [];
    idx.unshift({ id: P.id, name: nm, saved: Date.now() });
    await dawWriteJson(ARR_INDEX, idx);
    await dawWriteJson(ARR_CURRENT, doc);
    toast('Project “' + nm + '” saved.');
    return P.id;
  }
  async function openProject(id) {
    const doc = await dawReadJson('project-' + id + '.json');
    if (!doc) return toast('That project could not be read.');
    await load(doc);
    dirty();
    toast('Project “' + P.name + '” opened.');
  }
  async function openProjectSheet() {
    const idx = (await dawReadJson(ARR_INDEX, [])) || [];
    arrSheetMenu('OPEN PROJECT', idx.length ? idx.map((p) => ({ label: p.name + ' · ' + new Date(p.saved).toLocaleString(), fn: () => openProject(p.id) })) : [{ note: 'No saved projects yet: use SAVE AS.' }]);
  }
  function projectControls() {
    const el = document.createElement('div');
    el.className = 'arr-project-row';
    const lbl = document.createElement('span');
    lbl.className = 'arr-project-lbl';
    lbl.textContent = 'SONG PROJECT';
    el.append(
      lbl,
      arrBtn('NEW', 'arr-btn arr-proj-new', 'New project', () => window.confirm('Start a new empty project? The current one stays only if it was saved.') && newProject()),
      arrBtn('SAVE AS', 'arr-btn arr-proj-save', 'Save project as', () => saveAs()),
      arrBtn('OPEN', 'arr-btn arr-proj-open', 'Open project', () => openProjectSheet())
    );
    return el;
  }

  // Recorder takes and other PCM: saved to the library, then placed on an audio track at the playhead.
  async function placeSample(eid, ref, name, tick) {
    const s = await lib.loadSample(ref).catch(() => null);
    if (!s) return toast('That sample could not be loaded.');
    const secs = s.chans[0].length / s.rate;
    const clip = { name, ref, seconds: secs, gain: 1, fadeIn: 0, fadeOut: 0, reverse: false, transpose: 0, warp: false, mode: 0, natural: true };
    return addItem(eid, 'audio', clip, tick, Math.max(1, secs * ticksPerSec()));
  }
  async function addAudio(name, audio) {
    const chans = audio.r ? [audio.l, audio.r] : [audio.l];
    const ref = await lib.addSample(name, chans, audio.sampleRate, { tags: ['Recording'] });
    let t = P.tracks.find((x) => x.kind === 'audio');
    if (!t) t = await addTrack('audio');
    if (!t) return null;
    return placeSample(t.eid, ref, name, snapT(playTick()));
  }

  renderRows();
  followSelection();
  const ready = A.layout()
    .then(() => dawReadJson(ARR_CURRENT))
    .then((doc) => (doc ? load(doc) : syncFromEngine().then(histReset)))
    .catch(() => {})
    .then(() => {
      layout();
      kick();
    });

  return {
    root,
    ready,
    ctx,
    show() {
      resync();
      layout();
      kick();
    },
    addAudio,
    addTrack,
    loadKit: (t, kitId) => loadKit(t, typeof kitId === 'string' ? DAW_FACTORY_KITS.find((k) => k.id === kitId) : kitId),
    setInstrument,
    selectTrack,
    setArm,
    toggleRecord,
    togglePlay,
    openDevice,
    openMixer,
    openTempo: tempoMenu,
    browse,
    slicesToKit,
    slicesToClip,
    placeSample,
    newProject,
    saveAs,
    openProject,
    projectControls,
    serialize,
    sync: syncFromEngine,
    split: splitItem,
    undo: () => histStep(-1),
    redo: () => histStep(1),
    history: () => ({ undo: H.undo, redo: H.redo, undoName: undoName(), redoName: redoName() }),
    act,
    state: () => P,
    view: S,
    draw,
    layout,
  };
}
