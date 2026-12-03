// Piano roll of one MIDI clip: canvas note grid with ruler, key column, velocity / chance / controller lane,
// clip box, note tools and note action bar. Edits go straight to the engine clip through the roll adapter.
import { makeRollApi, rollNote, ROLL_PPQN } from './daw-roll-api.js';
import { openSheet } from './ui-shell.js';
import { ARR_PALETTE, arrMidiFile, arrDownload } from './ui-arr-kit.js';
import { installScaleCtx, onScaleChange, openScalePicker, midiToolsButtons, midiToolsAction, midiToolsPanel } from './ui-miditools.js';

const RL_NAMES = ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B'];
const RL_BLACK = [0, 1, 0, 1, 0, 0, 1, 0, 1, 0, 1, 0];
const rlNoteName = (p) => RL_NAMES[((p % 12) + 12) % 12] + (Math.floor(p / 12) - 1);
const RL_GRIDS = [['AUTO', 'auto'], ['1/4', 960], ['1/8', 480], ['1/16', 240], ['1/32', 120], ['OFF', 'off']];
const RL_LANES = [['vel', 'VEL'], ['chance', 'CHANCE'], ['rvel', 'REL VEL'], ['bend', 'BEND'], ['mod', 'MOD'], ['at', 'AFTERT']];
const RL_CTL_LANE = { bend: 0, mod: 1, at: 2 };
const RL_RULER_H = 30;
const RL_LANE_HDR = 12;
const RL_PREFS_KEY = 'roll-prefs-v1';
const rlClamp = (v, a, b) => Math.max(a, Math.min(b, v));

// Note rlClipboard shared by every roll: notes relative to the earliest copied start.
const rlClipboard = { notes: [] };

const RL_CSS = `
.rl-root{position:relative;display:flex;flex-direction:column;width:100%;height:100%;min-height:200px;overflow:hidden;background:var(--bg-deep,#1b2025);color:var(--text-primary,#eefdff);font:12px var(--font-ui,system-ui);contain:strict;isolation:isolate}
.rl-bar{display:flex;flex:0 0 auto;gap:4px;padding:2px 4px;overflow-x:auto;overflow-y:hidden;background:var(--bg-frame,#23282d);border-bottom:1px solid var(--border-bevel,#384450);scrollbar-width:none}
.rl-bar::-webkit-scrollbar{display:none}
.rl-btn{flex:0 0 auto;min-width:40px;height:40px;padding:0 8px;border:1px solid var(--border-bevel,#384450);border-radius:6px;background:var(--bg-mod,#24292f);color:var(--text-secondary,#d7e2ec);font:600 11px var(--font-ui,system-ui);letter-spacing:.03em;white-space:nowrap;touch-action:manipulation}
.rl-btn.is-on{background:var(--s2-cyan,#2ba6e1);color:#06131c;border-color:var(--s2-cyan-bright,#8bcaf3)}
.rl-btn:disabled{opacity:.4}
.rl-btn.is-danger{color:#ff9a9a}
.rl-seg{display:flex;flex:0 0 auto;gap:0}
.rl-seg .rl-btn{border-radius:0}
.rl-seg .rl-btn:first-child{border-radius:6px 0 0 6px}
.rl-seg .rl-btn:last-child{border-radius:0 6px 6px 0}
.rl-canvas-wrap{position:relative;flex:1 1 auto;min-height:80px;overflow:hidden;background:var(--bg-deep,#1b2025)}
.rl-canvas{position:absolute;left:0;top:0;width:100%;height:100%;touch-action:none;display:block}
.rl-actions{display:none;flex:0 0 auto;gap:4px;padding:2px 4px;overflow-x:auto;background:var(--bg-frame,#23282d);border-top:1px solid var(--border-bevel,#384450);scrollbar-width:none}
.rl-actions.is-shown{display:flex}
.rl-box{display:none;flex:0 0 auto;max-height:46%;overflow-y:auto;padding:6px;background:var(--bg-mod,#24292f);border-bottom:1px solid var(--border-bevel,#384450)}
.rl-box.is-open{display:block}
.rl-row{display:flex;align-items:center;gap:4px;margin:3px 0;flex-wrap:wrap}
.rl-lbl{flex:0 0 64px;color:var(--text-muted,#8a9ba8);font-size:11px;font-weight:600}
.rl-val{flex:0 0 64px;text-align:center;font:600 12px var(--font-mono,monospace)}
.rl-name{flex:1 1 120px;height:40px;padding:0 8px;border:1px solid var(--border-bevel,#384450);border-radius:6px;background:var(--bg-deep,#1b2025);color:inherit;font:13px var(--font-ui,system-ui)}
.rl-sw{width:28px;height:28px;border-radius:6px;border:2px solid transparent;padding:0;min-width:28px}
.rl-sw.is-on{border-color:#fff}
.rl-sub{margin:8px 0 2px;color:var(--text-muted,#8a9ba8);font-size:11px;font-weight:700;letter-spacing:.08em}
.rl-grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(64px,1fr));gap:4px}
.rl-sel{height:40px;border:1px solid var(--border-bevel,#384450);border-radius:6px;background:var(--bg-deep,#1b2025);color:inherit;font:12px var(--font-ui,system-ui);padding:0 4px}
.rl-empty{position:absolute;inset:0;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:10px;color:var(--text-muted,#8a9ba8);font-size:13px;background:var(--bg-deep,#1b2025)}
.rl-menu{display:flex;flex-direction:column;gap:8px}
.rl-range{width:100%;height:36px}
.rl-tools{flex:0 0 auto;max-height:55%;overflow-y:auto;background:var(--bg-frame,#23282d)}
.rl-tools:empty{display:none}
`;

function rlInjectCss() {
  if (document.getElementById('rl-style')) return;
  const st = document.createElement('style');
  st.id = 'rl-style';
  st.textContent = RL_CSS;
  document.head.appendChild(st);
}

const rlEl = (tag, cls, text) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
};
const rlBtn = (text, title, fn, cls = '') => {
  const b = rlEl('button', 'rl-btn ' + cls, text);
  b.type = 'button';
  if (title) b.setAttribute('aria-label', title);
  b.addEventListener('click', fn);
  return b;
};

function rlLoadPrefs() {
  try {
    return JSON.parse(localStorage.getItem(RL_PREFS_KEY) || '{}') || {};
  } catch (_) {
    return {};
  }
}

export function mountRoll(host, ctx = {}, { track = 0, clipId = -1, follow = false } = {}) {
  rlInjectCss();
  const engine = ctx.engine;
  const api = makeRollApi(engine);
  const prefs = rlLoadPrefs();
  const S = {
    track, clip: clipId, info: null, notes: [], ctl: [], inst: 1, pads: new Map(), color: ARR_PALETTE[0],
    tool: prefs.tool || 'edit', grid: prefs.grid || 'auto', trip: !!prefs.trip, fold: false, foldSet: false,
    foldScale: false, devMode: false, ghost: null, preview: prefs.preview !== false,
    step: false, lane: prefs.lane || 'vel', laneH: prefs.laneH || 72, boxOpen: false,
    x0: 0, ppt: 0.06, rowH: 16, y0: 0, fitted: false,
    timeSel: null, play: -1, cursor: 0, insert: 0, lastLen: 0, take: [], rev: -1, pending: 0,
    pls: [], plsAt: 0, recState: 0, recAt: 0, revAt: 0, revBusy: false, userScrollAt: 0,
    w: 0, h: 0, dpr: 1, dirty: true, destroyed: false, rows: null, marquee: null,
  };
  const savePrefs = () => {
    try {
      localStorage.setItem(RL_PREFS_KEY, JSON.stringify({ tool: S.tool, grid: S.grid, trip: S.trip, preview: S.preview, lane: S.lane, laneH: S.laneH }));
    } catch (_) {}
  };
  const toast = (m) => (ctx.toast ? ctx.toast(m) : null);
  const dirty = () => (S.dirty = true);

  // ---------- DOM ----------
  const root = rlEl('div', 'rl-root');
  const bar = rlEl('div', 'rl-bar');
  const box = rlEl('div', 'rl-box');
  const wrap = rlEl('div', 'rl-canvas-wrap');
  const canvas = rlEl('canvas', 'rl-canvas');
  const actions = rlEl('div', 'rl-actions');
  const empty = rlEl('div', 'rl-empty');
  const toolsHost = rlEl('div', 'rl-tools');
  wrap.appendChild(canvas);
  root.append(bar, box, wrap, toolsHost, actions);
  if (host) host.appendChild(root);
  const g2 = canvas.getContext('2d');

  // ---------- time / grid ----------
  const barT = () => (S.info ? (S.info.sigNum * ROLL_PPQN * 4) / S.info.sigDen : ROLL_PPQN * 4);
  const beatT = () => (S.info ? (ROLL_PPQN * 4) / S.info.sigDen : ROLL_PPQN);
  function gridTicks() {
    if (S.grid === 'off') return 0;
    const tf = S.trip ? 2 / 3 : 1;
    if (S.grid === 'auto') {
      for (const g of [30, 60, 120, 240, 480, 960, 1920, 3840, 7680, 15360]) if (g * tf * S.ppt >= 14) return g * tf;
      return 15360 * tf;
    }
    return Number(S.grid) * tf;
  }
  const snap = (t) => {
    const g = gridTicks();
    return g ? Math.round(t / g) * g : Math.round(t);
  };
  const snapFloor = (t) => {
    const g = gridTicks();
    return g ? Math.floor(t / g) * g : Math.round(t);
  };
  const newLen = () => S.lastLen || gridTicks() || 240;
  // Effective key of the clip (song key unless the clip has its own): { on, root, mask, highlight, inScale(p), name }.
  if (!ctx.getScale) installScaleCtx(ctx);
  const OFF_SCALE = { on: false, root: 0, mask: 0xfff, highlight: false, name: '', inScale: () => true };
  const scale = () => (ctx.getScale ? ctx.getScale(S.clip) || OFF_SCALE : OFF_SCALE);
  const fmtPos = (t) => {
    const b = barT();
    const bt = beatT();
    const s16 = bt / 4;
    return `${Math.floor(t / b) + 1}.${Math.floor((t % b) / bt) + 1}.${Math.floor((t % bt) / s16) + 1}`;
  };
  const fmtLen = (t) => {
    const b = barT();
    const bt = beatT();
    const s16 = bt / 4;
    return `${Math.floor(t / b)}.${Math.floor((t % b) / bt)}.${Math.round((t % bt) / s16)}`;
  };

  // ---------- rows ----------
  const isDrum = () => S.inst === 3;
  const keyW = () => (isDrum() ? 86 : 44);
  function rows() {
    if (S.rows) return S.rows;
    let list = null;
    const sc = scale();
    if (S.foldScale && sc.on && !isDrum()) {
      list = [];
      for (let p = 127; p >= 0; p--) if (sc.inScale(p)) list.push(p);
    } else if (S.fold) {
      const set = new Set(S.notes.map((n) => n.pitch));
      if (isDrum()) S.pads.forEach((_, p) => set.add(p));
      if (set.size) list = Array.from(set).sort((a, b) => b - a);
    }
    if (!list) {
      list = [];
      for (let p = 127; p >= 0; p--) list.push(p);
    }
    S.rows = { list, index: new Map(list.map((p, i) => [p, i])) };
    return S.rows;
  }
  const invalidateRows = () => (S.rows = null);
  const gridTop = () => RL_RULER_H;
  const gridBottom = () => S.h - S.laneH;
  const tx = (t) => keyW() + (t - S.x0) * S.ppt;
  const xt = (x) => S.x0 + (x - keyW()) / S.ppt;
  const rowY = (i) => gridTop() + i * S.rowH - S.y0;
  const rowAt = (y) => Math.floor((y - gridTop() + S.y0) / S.rowH);
  const pitchAtY = (y) => {
    const r = rows();
    return r.list[rlClamp(rowAt(y), 0, r.list.length - 1)];
  };
  function clampView() {
    const r = rows();
    const gh = Math.max(1, gridBottom() - gridTop());
    S.y0 = rlClamp(S.y0, 0, Math.max(0, r.list.length * S.rowH - gh));
    const end = S.info ? S.notes.reduce((m, n) => Math.max(m, n.start + n.len), S.info.end) : barT();
    const viewT = (S.w - keyW()) / S.ppt;
    S.x0 = rlClamp(S.x0, -barT() / 4, Math.max(0, end + barT() * 4 - viewT));
  }
  function fitView() {
    if (!S.info || S.w <= 0) return;
    const span = Math.max(barT(), S.info.end - S.info.start, S.info.loopStart + S.info.loopLen - S.info.start);
    S.ppt = rlClamp((S.w - keyW() - 8) / span, 0.004, 2);
    S.x0 = S.info.start;
    const r = rows();
    let mid = 60;
    if (S.notes.length) {
      let lo = 127;
      let hi = 0;
      S.notes.forEach((n) => {
        lo = Math.min(lo, n.pitch);
        hi = Math.max(hi, n.pitch);
      });
      mid = (lo + hi) / 2;
    }
    const gh = gridBottom() - gridTop();
    const idx = r.index.has(Math.round(mid)) ? r.index.get(Math.round(mid)) : r.list.length / 2;
    if (S.fold) S.rowH = rlClamp(Math.floor(gh / Math.max(1, r.list.length)), 16, 40);
    S.y0 = idx * S.rowH - gh / 2;
    clampView();
    S.fitted = true;
    dirty();
  }

  // ---------- colours ----------
  function colorHex() {
    const ci = S.info && S.info.color >= 0 ? S.info.color : -1;
    if (ci >= 0 && ARR_PALETTE[ci]) return ARR_PALETTE[ci];
    return S.color;
  }
  let hatch = null;
  function hatchPattern() {
    if (hatch) return hatch;
    const c = document.createElement('canvas');
    c.width = c.height = 6;
    const x = c.getContext('2d');
    x.strokeStyle = 'rgba(0,0,0,0.55)';
    x.lineWidth = 1.5;
    x.beginPath();
    x.moveTo(-1, 7);
    x.lineTo(7, -1);
    x.stroke();
    hatch = g2.createPattern(c, 'repeat');
    return hatch;
  }

  // ---------- loading ----------
  async function loadTrack() {
    S.inst = await api.instrument(S.track);
    S.pads = S.inst === 3 ? await api.padNames(S.track) : new Map();
    const ci = await api.trackColor(S.track);
    let hex = ci >= 0 ? ARR_PALETTE[ci | 0] : null;
    if (!hex && ctx.tracks) {
      const t = (ctx.tracks() || []).find((x) => x.index === S.track);
      if (t && t.color != null) hex = typeof t.color === 'number' ? ARR_PALETTE[t.color] : t.color;
    }
    S.color = hex || ARR_PALETTE[S.track % 16];
    if (!S.foldSet) S.fold = S.inst === 3;
    invalidateRows();
  }
  async function loadClip(keepSel = true) {
    if (!(S.clip >= 0)) {
      S.info = null;
      S.notes = [];
      S.ctl = [];
      showEmpty();
      return;
    }
    const sel = new Set(keepSel ? S.notes.filter((n) => n.sel).map((n) => n.id) : []);
    const info = await api.clipInfo(S.clip);
    if (!info) {
      S.info = null;
      S.notes = [];
      showEmpty();
      return;
    }
    S.info = info;
    S.notes = await api.readNotes(S.clip);
    S.notes.forEach((n) => (n.sel = sel.has(n.id)));
    S.ctl = await api.readCtl(S.clip);
    S.rev = await api.revision(S.clip);
    invalidateRows();
    hideEmpty();
    if (!S.fitted) fitView();
    syncBox();
    syncActions();
    dirty();
  }
  async function reloadNotes() {
    const sel = new Set(S.notes.filter((n) => n.sel).map((n) => n.id));
    const info = await api.clipInfo(S.clip);
    if (!info) return;
    S.info = info;
    S.notes = await api.readNotes(S.clip);
    S.notes.forEach((n) => (n.sel = sel.has(n.id)));
    S.ctl = await api.readCtl(S.clip);
    invalidateRows();
    syncBox();
    syncActions();
    dirty();
  }
  async function afterEdit() {
    S.rev = await api.revision(S.clip);
    toolsSync();
    if (ctx.refresh) ctx.refresh();
  }
  // Keeps an open TOOLS panel on the roll's clip and selection.
  function toolsSync() {
    if (S.toolsQuiet) return;
    const pn = midiToolsPanel();
    if (pn && pn.refresh) pn.refresh();
  }
  const getSelection = () => {
    const ids = S.notes.filter((n) => n.sel && n.id > 0).map((n) => n.id);
    if (ids.length) return { ids };
    if (S.timeSel) return { t0: S.timeSel.t0, t1: S.timeSel.t1 };
    return null;
  };
  function commitDevs(before) {
    const changed = S.notes.filter((n, i) => before[i] && (before[i].dev || 0) !== (n.dev || 0));
    if (!changed.length) return;
    S.pending++;
    dirty();
    api.setDevs(S.clip, changed).then(afterEdit).finally(() => S.pending--);
  }
  function commitNotes() {
    S.pending++;
    invalidateRows();
    dirty();
    syncActions();
    return api.commit(S.clip, S.notes).then(afterEdit).finally(() => S.pending--);
  }
  function commitCtl() {
    S.pending++;
    dirty();
    return api.putCtl(S.clip, S.ctl).then(afterEdit).finally(() => S.pending--);
  }
  async function runTool(name, p = {}) {
    if (!(S.clip >= 0) || !S.notes.length) return;
    S.pending++;
    try {
      const out = await api.tool(S.clip, name, S.notes, p);
      if (out) S.notes = out;
      await afterEdit();
    } finally {
      S.pending--;
    }
    invalidateRows();
    syncActions();
    dirty();
  }
  async function setInfo(patch) {
    if (!(S.clip >= 0)) return;
    S.pending++;
    try {
      const info = await api.setInfo(S.clip, patch);
      if (info) S.info = info;
      await afterEdit();
    } finally {
      S.pending--;
    }
    syncBox();
    dirty();
  }

  // ---------- selection / audition ----------
  const selected = () => S.notes.filter((n) => n.sel);
  const clearSel = () => S.notes.forEach((n) => (n.sel = false));
  const audition = (p, v = 0.8) => api.audition(S.track, p, v);
  const preview = (p, v) => S.preview && audition(p, v);

  // ---------- drawing ----------
  function resize() {
    const r = wrap.getBoundingClientRect();
    const dpr = window.devicePixelRatio || 1;
    const w = Math.max(1, Math.round(r.width));
    const h = Math.max(1, Math.round(r.height));
    if (w === S.w && h === S.h && dpr === S.dpr) return;
    S.w = w;
    S.h = h;
    S.dpr = dpr;
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(h * dpr);
    S.laneH = rlClamp(S.laneH, 40, Math.max(40, h * 0.6));
    if (!S.fitted) fitView();
    clampView();
    dirty();
  }

  function draw() {
    S.dirty = false;
    const { w, h } = S;
    const kw = keyW();
    const g = g2;
    g.setTransform(S.dpr, 0, 0, S.dpr, 0, 0);
    g.fillStyle = '#15191d';
    g.fillRect(0, 0, w, h);
    if (!S.info) return;
    const info = S.info;
    const r = rows();
    const gt = gridTop();
    const gb = gridBottom();
    const first = Math.max(0, rowAt(gt));
    const last = Math.min(r.list.length - 1, rowAt(gb - 1));
    const t0 = xt(kw);
    const t1 = xt(w);
    const col = colorHex();
    const sc = scale();

    // rows
    g.save();
    g.beginPath();
    g.rect(kw, gt, w - kw, gb - gt);
    g.clip();
    for (let i = first; i <= last; i++) {
      const p = r.list[i];
      const y = rowY(i);
      let c = RL_BLACK[p % 12] ? '#1a1f24' : '#20262c';
      if (sc.on && !isDrum()) {
        if (sc.inScale(p)) c = (((p - sc.root) % 12) + 12) % 12 === 0 ? '#2c3a46' : '#26313a';
        else if (sc.highlight) c = '#171b1f';
      }
      g.fillStyle = c;
      g.fillRect(kw, y, w - kw, S.rowH);
      if (p % 12 === 0 || S.fold) {
        g.fillStyle = '#2d353d';
        g.fillRect(kw, y + S.rowH - 1, w - kw, 1);
      }
    }
    // outside the played region
    g.fillStyle = 'rgba(0,0,0,0.38)';
    const xs = tx(info.start);
    const xe = tx(info.end);
    if (xs > kw) g.fillRect(kw, gt, xs - kw, gb - gt);
    if (xe < w) g.fillRect(Math.max(kw, xe), gt, w - Math.max(kw, xe), gb - gt);
    if (info.looped) {
      g.fillStyle = 'rgba(43,166,225,0.05)';
      g.fillRect(tx(info.loopStart), gt, info.loopLen * S.ppt, gb - gt);
    }
    // time selection
    if (S.timeSel) {
      g.fillStyle = 'rgba(139,202,243,0.14)';
      g.fillRect(tx(S.timeSel.t0), gt, (S.timeSel.t1 - S.timeSel.t0) * S.ppt, gb - gt);
    }
    // vertical lines
    const gr = gridTicks() || beatT() / 4;
    const bt = beatT();
    const bT = barT();
    const step = gr * S.ppt < 6 ? bt : gr;
    for (let t = Math.floor(t0 / step) * step; t <= t1; t += step) {
      const x = Math.round(tx(t)) + 0.5;
      const isBar = Math.abs(t % bT) < 0.5 || Math.abs((t % bT) - bT) < 0.5;
      const isBeat = Math.abs(t % bt) < 0.5 || Math.abs((t % bt) - bt) < 0.5;
      g.fillStyle = isBar ? '#4a5866' : isBeat ? '#323c46' : '#272f37';
      g.fillRect(x - 0.5, gt, 1, gb - gt);
    }
    // notes
    const pat = hatchPattern();
    const nameOk = S.rowH >= 11;
    g.font = `600 ${rlClamp(Math.floor(S.rowH * 0.62), 11, 13)}px system-ui, sans-serif`;
    g.textBaseline = 'middle';
    const drawNote = (n, ghost) => {
      const i = r.index.get(n.pitch);
      if (i == null || i < first || i > last) return;
      if (n.start + n.len < t0 || n.start > t1) return;
      const x = tx(n.start);
      const y = rowY(i) + 1;
      const nw = Math.max(3, n.len * S.ppt - 1);
      const nh = S.rowH - 2;
      if (ghost) {
        g.globalAlpha = 0.7;
        g.fillStyle = '#ff6b6b';
        g.fillRect(x, y, nw, nh);
        g.globalAlpha = 1;
        return;
      }
      g.fillStyle = '#0f1215';
      g.fillRect(x, y, nw, nh);
      g.globalAlpha = n.mute ? 0.5 : 0.3 + 0.7 * rlClamp(n.vel, 0, 1);
      g.fillStyle = n.mute ? '#6b737b' : col;
      g.fillRect(x, y, nw, nh);
      g.globalAlpha = 1;
      if (n.chance < 0.999) {
        g.fillStyle = pat;
        g.fillRect(x, y, nw, nh);
      }
      if (n.sel) {
        g.strokeStyle = '#ffffff';
        g.lineWidth = 2;
        g.strokeRect(x + 1, y + 1, nw - 2, nh - 2);
      } else {
        g.strokeStyle = 'rgba(0,0,0,0.6)';
        g.lineWidth = 1;
        g.strokeRect(x + 0.5, y + 0.5, nw - 1, nh - 1);
      }
      if (nameOk && nw > 26) {
        const label = isDrum() && S.pads.get(n.pitch) ? S.pads.get(n.pitch) : rlNoteName(n.pitch);
        g.fillStyle = n.mute ? '#c5ccd2' : '#0b0e11';
        g.save();
        g.beginPath();
        g.rect(x, y, nw - 2, nh);
        g.clip();
        g.fillText(label, x + 4, y + nh / 2 + 0.5);
        g.restore();
      }
    };
    S.notes.forEach((n) => !n.sel && drawNote(n));
    S.notes.forEach((n) => n.sel && drawNote(n));
    S.take.forEach((n) => drawNote(n, true));
    if (S.ghost) {
      g.fillStyle = 'rgba(21,25,29,0.62)';
      g.fillRect(kw, gt, w - kw, gb - gt);
      g.strokeStyle = col;
      g.lineWidth = 2;
      S.ghost.forEach((n) => {
        const i = r.index.get(n.pitch);
        if (i == null || i < first || i > last || n.start + n.len < t0 || n.start > t1) return;
        const x = tx(n.start);
        const y = rowY(i) + 1;
        const nw = Math.max(3, n.len * S.ppt - 1);
        g.globalAlpha = n.mute ? 0.4 : 0.45 + 0.55 * rlClamp(n.vel == null ? 0.8 : n.vel, 0, 1);
        g.strokeRect(x + 1, y + 1, nw - 2, S.rowH - 4);
        g.globalAlpha = 1;
      });
    }
    // marquee
    if (S.marquee) {
      const m = S.marquee;
      g.fillStyle = 'rgba(139,202,243,0.15)';
      g.strokeStyle = '#8bcaf3';
      g.lineWidth = 1;
      const x = Math.min(m.x0, m.x1);
      const y = Math.min(m.y0, m.y1);
      g.fillRect(x, y, Math.abs(m.x1 - m.x0), Math.abs(m.y1 - m.y0));
      g.strokeRect(x + 0.5, y + 0.5, Math.abs(m.x1 - m.x0), Math.abs(m.y1 - m.y0));
    }
    g.restore();

    // key column
    g.save();
    g.beginPath();
    g.rect(0, gt, kw, gb - gt);
    g.clip();
    g.font = `600 11px system-ui`;
    for (let i = first; i <= last; i++) {
      const p = r.list[i];
      const y = rowY(i);
      const black = RL_BLACK[p % 12];
      if (isDrum()) {
        g.fillStyle = i % 2 ? '#262d34' : '#2b333b';
        g.fillRect(0, y, kw, S.rowH);
      } else {
        g.fillStyle = black ? '#1c2126' : sc.highlight && !sc.inScale(p) ? '#8d969e' : '#d9dee3';
        g.fillRect(0, y, kw, S.rowH);
        if (sc.on && sc.inScale(p)) {
          g.fillStyle = 'rgba(43,166,225,0.55)';
          g.fillRect(kw - 5, y, 5, S.rowH);
        }
      }
      g.fillStyle = '#0d1013';
      g.fillRect(0, y + S.rowH - 1, kw, 1);
      let label = '';
      if (isDrum()) label = S.pads.get(p) || rlNoteName(p);
      else if (p % 12 === 0 || S.rowH >= 15 || S.fold) label = rlNoteName(p);
      if (label && S.rowH >= 10) {
        g.fillStyle = isDrum() ? '#d7e2ec' : black ? '#aab4bd' : '#20262c';
        g.textBaseline = 'middle';
        g.save();
        g.beginPath();
        g.rect(0, y, kw - 4, S.rowH);
        g.clip();
        g.fillText(label, 3, y + S.rowH / 2 + 0.5);
        g.restore();
      }
    }
    g.restore();
    g.fillStyle = '#0d1013';
    g.fillRect(kw - 1, gt, 1, gb - gt);

    drawRuler(t0, t1);
    drawLane(t0, t1, col);

    // playhead and step insert marker
    const line = (t, c) => {
      const x = tx(t);
      if (x < kw || x > w) return;
      g.fillStyle = c;
      g.fillRect(Math.round(x) - 1, 0, 2, h);
    };
    if (S.step) line(S.insert, '#eab308');
    if (S.play >= 0) line(S.play, '#ffffff');
  }

  function drawRuler(t0, t1) {
    const g = g2;
    const kw = keyW();
    const info = S.info;
    g.fillStyle = '#23282d';
    g.fillRect(0, 0, S.w, RL_RULER_H);
    g.fillStyle = '#384450';
    g.fillRect(0, RL_RULER_H - 1, S.w, 1);
    // loop brace (upper half)
    const half = RL_RULER_H / 2;
    const lx0 = tx(info.loopStart);
    const lx1 = tx(info.loopStart + info.loopLen);
    g.fillStyle = info.looped ? '#2ba6e1' : '#4b5864';
    g.fillRect(Math.max(kw, lx0), 2, Math.max(0, lx1 - Math.max(kw, lx0)), half - 4);
    // bar numbers
    const bT = barT();
    let every = 1;
    while (bT * every * S.ppt < 30) every *= 2;
    g.font = '600 11px system-ui';
    g.textBaseline = 'middle';
    for (let t = Math.floor(t0 / (bT * every)) * bT * every; t <= t1; t += bT * every) {
      const x = tx(t);
      if (x < kw - 1) continue;
      g.fillStyle = '#8a9ba8';
      g.fillRect(Math.round(x), half, 1, half);
      g.fillStyle = '#d7e2ec';
      g.fillText(String(Math.round(t / bT) + 1), x + 3, half + half / 2);
    }
    // start / end markers (lower half)
    const mark = (t, dir) => {
      const x = tx(t);
      if (x < kw - 8 || x > S.w + 8) return;
      g.fillStyle = '#eab308';
      g.beginPath();
      g.moveTo(x, half);
      g.lineTo(x + dir * 9, half);
      g.lineTo(x, RL_RULER_H - 1);
      g.closePath();
      g.fill();
    };
    mark(info.start, 1);
    mark(info.end, -1);
    if (S.timeSel) {
      g.fillStyle = 'rgba(139,202,243,0.35)';
      g.fillRect(tx(S.timeSel.t0), half, (S.timeSel.t1 - S.timeSel.t0) * S.ppt, half - 1);
    }
    // corner: clip name
    g.fillStyle = '#23282d';
    g.fillRect(0, 0, kw, RL_RULER_H);
    g.fillStyle = colorHex();
    g.fillRect(0, 0, 4, RL_RULER_H);
    g.fillStyle = '#d7e2ec';
    g.save();
    g.beginPath();
    g.rect(6, 0, kw - 8, RL_RULER_H);
    g.clip();
    g.fillText(info.name || 'CLIP', 7, RL_RULER_H / 2);
    g.restore();
  }

  const devEdit = () => S.lane === 'vel' && S.devMode;
  function laneValue(n) {
    if (devEdit()) return rlClamp(n.vel + (n.dev || 0), 0, 1);
    if (S.lane === 'chance') return n.chance;
    if (S.lane === 'rvel') return n.rvel == null ? 0.5 : n.rvel;
    return n.vel;
  }
  function drawLane(t0, t1, col) {
    const g = g2;
    const kw = keyW();
    const top = gridBottom();
    const h = S.laneH;
    g.fillStyle = '#181c20';
    g.fillRect(0, top, S.w, h);
    g.fillStyle = '#384450';
    g.fillRect(0, top, S.w, 2);
    g.fillStyle = '#4b5864';
    g.fillRect(S.w / 2 - 16, top + 4, 32, 3);
    const y0 = top + RL_LANE_HDR;
    const lh = h - RL_LANE_HDR - 4;
    const vy = (v) => y0 + (1 - v) * lh;
    // lane name in the key column
    g.fillStyle = '#23282d';
    g.fillRect(0, top + 2, kw, h - 2);
    g.fillStyle = '#d7e2ec';
    g.font = '700 11px system-ui';
    g.textBaseline = 'middle';
    const name = (RL_LANES.find((l) => l[0] === S.lane) || RL_LANES[0])[1];
    g.fillText(name, 4, top + h / 2);
    if (S.lane === 'vel') {
      g.fillStyle = S.devMode ? '#2ba6e1' : '#384450';
      g.fillRect(2, top + h / 2 + 6, kw - 4, 18);
      g.fillStyle = S.devMode ? '#06131c' : '#d7e2ec';
      g.fillText('DEV', 6, top + h / 2 + 15);
    } else g.fillText('▾', 4, top + h / 2 + 14);
    g.save();
    g.beginPath();
    g.rect(kw, top + 2, S.w - kw, h - 2);
    g.clip();
    if (RL_CTL_LANE[S.lane] != null) {
      const ln = RL_CTL_LANE[S.lane];
      const bip = ln === 0;
      const ny = (v) => (bip ? vy((v + 1) / 2) : vy(v));
      g.fillStyle = '#2d353d';
      g.fillRect(kw, Math.round(ny(0)), S.w - kw, 1);
      const pts = S.ctl.filter((p) => p.lane === ln).sort((a, b) => a.tick - b.tick);
      g.strokeStyle = col;
      g.lineWidth = 2;
      g.beginPath();
      let prev = null;
      pts.forEach((p) => {
        const x = tx(p.tick);
        const y = ny(p.val);
        if (!prev) g.moveTo(kw, y);
        else g.lineTo(x, ny(prev.val));
        g.lineTo(x, y);
        prev = p;
      });
      if (prev) g.lineTo(S.w, ny(prev.val));
      g.stroke();
      g.fillStyle = '#ffffff';
      pts.forEach((p) => {
        const x = tx(p.tick);
        if (x >= kw - 4 && x <= S.w + 4) g.fillRect(x - 2, ny(p.val) - 2, 4, 4);
      });
    } else {
      const base = vy(0);
      const drawStem = (n) => {
        if (n.start < t0 - 1000 || n.start > t1) return;
        const x = Math.round(tx(n.start)) + 0.5;
        const y = vy(rlClamp(laneValue(n), 0, 1));
        g.fillStyle = n.sel ? '#ffffff' : n.mute ? '#6b737b' : col;
        g.fillRect(x - 1, y, 2, base - y);
        g.beginPath();
        g.arc(x, y, n.sel ? 5 : 4, 0, Math.PI * 2);
        g.fill();
      };
      S.notes.forEach((n) => !n.sel && drawStem(n));
      S.notes.forEach((n) => n.sel && drawStem(n));
      if (S.lane === 'vel') {
        g.fillStyle = 'rgba(139,202,243,0.55)';
        S.notes.forEach((n) => {
          if (!n.dev || n.start < t0 - 1000 || n.start > t1) return;
          const x = Math.round(tx(n.start)) + 3;
          const a = vy(rlClamp(n.vel, 0, 1));
          const b = vy(rlClamp(n.vel + n.dev, 0, 1));
          g.fillRect(x, Math.min(a, b), 4, Math.max(1, Math.abs(b - a)));
        });
      }
    }
    g.restore();
  }

  // ---------- hit tests ----------
  function noteAt(x, y) {
    const p = pitchAtY(y);
    const t = xt(x);
    const slop = 6 / S.ppt;
    let best = null;
    for (const n of S.notes) {
      if (n.pitch !== p) continue;
      const end = n.start + Math.max(n.len, 12 / S.ppt);
      if (t >= n.start - slop && t < end + slop * 0.5) {
        if (!best || (n.sel && !best.sel) || n.start > best.start) best = n;
      }
    }
    return best;
  }
  const inResizeZone = (n, x) => {
    const nx = tx(n.start);
    const nw = n.len * S.ppt;
    return x >= nx + Math.max(nw * (2 / 3), nw - 22) && nw >= 10;
  };
  function region(x, y) {
    if (y < RL_RULER_H) return x < keyW() ? 'corner' : 'ruler';
    if (y >= gridBottom()) return y < gridBottom() + 10 ? 'laneResize' : x < keyW() ? 'laneHead' : 'lane';
    return x < keyW() ? 'keys' : 'grid';
  }

  // ---------- gestures ----------
  const ptrs = new Map();
  let G = null;
  let pinch = null;
  let lastTap = { t: 0, x: 0, y: 0 };
  let lpTimer = 0;
  const posOf = (e) => {
    const r = canvas.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  };
  const snapshot = () => S.notes.map((n) => ({ ...n }));

  function cancelGesture() {
    clearTimeout(lpTimer);
    if (G && G.before) {
      S.notes = G.before;
      invalidateRows();
    }
    if (G && G.ctlBefore) S.ctl = G.ctlBefore;
    S.marquee = null;
    G = null;
    dirty();
  }

  function onDown(e) {
    if (!S.info) return;
    canvas.setPointerCapture && canvas.setPointerCapture(e.pointerId);
    const p = posOf(e);
    ptrs.set(e.pointerId, p);
    if (ptrs.size === 2) {
      cancelGesture();
      const [a, b] = Array.from(ptrs.values());
      const dx = Math.abs(a.x - b.x);
      const dy = Math.abs(a.y - b.y);
      pinch = { axis: dx >= dy ? 'x' : 'y', d0: Math.max(20, dx >= dy ? dx : dy), cx: (a.x + b.x) / 2, cy: (a.y + b.y) / 2, ppt: S.ppt, rowH: S.rowH, x0: S.x0, y0: S.y0 };
      return;
    }
    if (ptrs.size > 2) return;
    const reg = region(p.x, p.y);
    G = { reg, x: p.x, y: p.y, lx: p.x, ly: p.y, at: performance.now(), moved: false, kind: '' };
    if (reg === 'grid') downGrid(p);
    else if (reg === 'ruler') downRuler(p);
    else if (reg === 'lane') downLane(p);
    else if (reg === 'laneResize') G.kind = 'laneResize';
    else if (reg === 'keys') {
      G.kind = 'keys';
      G.sy0 = S.y0;
      G.pitch = pitchAtY(p.y);
      audition(G.pitch);
    }
  }

  function downGrid(p) {
    const n = noteAt(p.x, p.y);
    G.note = n;
    if (S.tool === 'draw') {
      if (n) {
        G.kind = 'drawTap';
        return;
      }
      G.kind = 'paint';
      G.before = snapshot();
      G.pitch = pitchAtY(p.y);
      G.vel = 0.8;
      G.cells = new Map();
      clearSel();
      paintAt(p.x);
      preview(G.pitch, G.vel);
      return;
    }
    if (S.tool === 'select') {
      G.kind = 'marquee';
      return;
    }
    if (!n) {
      G.kind = 'scroll';
      G.sx0 = S.x0;
      G.sy0 = S.y0;
      return;
    }
    if (!n.sel) {
      clearSel();
      n.sel = true;
      syncActions();
    }
    preview(n.pitch, n.vel);
    G.kind = inResizeZone(n, p.x) ? 'resize' : 'move';
    G.before = snapshot();
    G.origPitch = n.pitch;
    G.lastPitch = n.pitch;
    dirty();
    lpTimer = setTimeout(() => {
      if (G && !G.moved && G.note === n) {
        G = null;
        clearSel();
        n.sel = true;
        noteMenu(n);
      }
    }, 520);
  }

  function paintAt(x) {
    const g = gridTicks() || newLen();
    const len = newLen();
    const t = Math.max(0, Math.floor(xt(x) / g) * g);
    const a = Math.min(G.lastCell == null ? t : G.lastCell, t);
    const b = Math.max(G.lastCell == null ? t : G.lastCell, t);
    for (let c = a; c <= b; c += g) {
      if (G.cells.has(c)) continue;
      if (S.notes.some((n) => n.pitch === G.pitch && n.start <= c && c < n.start + n.len)) continue;
      const n = rollNote(c, len, G.pitch, G.vel);
      n.sel = true;
      G.cells.set(c, n);
      S.notes.push(n);
    }
    G.lastCell = t;
    invalidateRows();
    dirty();
  }

  function downRuler(p) {
    const info = S.info;
    const near = (t) => Math.abs(tx(t) - p.x) < 16;
    const loopEnd = info.loopStart + info.loopLen;
    G.info0 = { ...info };
    if (p.y < RL_RULER_H / 2) {
      if (near(info.loopStart)) G.kind = 'loopStart';
      else if (near(loopEnd)) G.kind = 'loopEnd';
      else if (p.x > tx(info.loopStart) && p.x < tx(loopEnd)) G.kind = 'loopMove';
      else G.kind = 'rulerTap';
    } else if (near(info.start)) G.kind = 'startMark';
    else if (near(info.end)) G.kind = 'endMark';
    else G.kind = S.tool === 'select' ? 'timeSel' : 'rulerTap';
  }

  function downLane(p) {
    G.ctlBefore = S.ctl.map((x) => ({ ...x }));
    if (RL_CTL_LANE[S.lane] != null) {
      G.kind = 'ctlDraw';
      G.pts = new Map();
      G.tmin = G.tmax = xt(p.x);
      ctlDrawAt(p);
      return;
    }
    G.before = snapshot();
    let best = null;
    let bd = 14;
    for (const n of S.notes) {
      const d = Math.abs(tx(n.start) - p.x);
      if (d < bd || (d === bd && n.sel)) {
        bd = d;
        best = n;
      }
    }
    if (best) {
      G.kind = 'laneDrag';
      G.note = best;
      G.v0 = laneValue(best);
      G.targets = best.sel ? selected() : [best];
      G.base = G.targets.map((n) => laneValue(n));
    } else {
      G.kind = 'laneSweep';
      laneSweep(p.x, p.x, p.y);
    }
  }
  const laneVal = (y) => rlClamp(1 - (y - gridBottom() - RL_LANE_HDR) / (S.laneH - RL_LANE_HDR - 4), 0, 1);
  function setLaneValue(n, v) {
    if (devEdit()) {
      n.dev = Math.round(rlClamp(rlClamp(v, 0, 1) - n.vel, -1, 1) * 1000) / 1000;
      return;
    }
    v = rlClamp(v, S.lane === 'vel' ? 0.01 : 0, 1);
    if (S.lane === 'chance') n.chance = v;
    else if (S.lane === 'rvel') n.rvel = v;
    else n.vel = v;
  }
  function laneSweep(xa, xb, y) {
    const ta = xt(Math.min(xa, xb)) - 4 / S.ppt;
    const tb = xt(Math.max(xa, xb)) + 4 / S.ppt;
    const sel = selected();
    const pool = sel.length ? sel : S.notes;
    const v = laneVal(y);
    pool.forEach((n) => n.start >= ta && n.start <= tb && setLaneValue(n, v));
    dirty();
  }
  function ctlDrawAt(p) {
    const ln = RL_CTL_LANE[S.lane];
    const t = Math.max(0, Math.round(xt(p.x) / 30) * 30);
    let v = laneVal(p.y);
    if (ln === 0) v = v * 2 - 1;
    G.pts.set(t, v);
    G.tmin = Math.min(G.tmin, t);
    G.tmax = Math.max(G.tmax, t);
    const keep = G.ctlBefore.filter((q) => q.lane !== ln || q.tick < G.tmin - 15 || q.tick > G.tmax + 15);
    const add = Array.from(G.pts.entries()).map(([tick, val]) => ({ tick, lane: ln, val }));
    S.ctl = keep.concat(add).sort((a, b) => a.tick - b.tick);
    dirty();
  }

  function onMove(e) {
    if (!ptrs.has(e.pointerId)) return;
    const p = posOf(e);
    ptrs.set(e.pointerId, p);
    if (pinch && ptrs.size >= 2) {
      const [a, b] = Array.from(ptrs.values());
      const cx = (a.x + b.x) / 2;
      const cy = (a.y + b.y) / 2;
      if (pinch.axis === 'x') {
        const d = Math.max(20, Math.abs(a.x - b.x));
        const anchor = pinch.x0 + (pinch.cx - keyW()) / pinch.ppt;
        S.ppt = rlClamp((pinch.ppt * d) / pinch.d0, 0.004, 3);
        S.x0 = anchor - (cx - keyW()) / S.ppt;
        S.y0 = pinch.y0 - (cy - pinch.cy);
      } else {
        const d = Math.max(20, Math.abs(a.y - b.y));
        const anchor = (pinch.y0 + pinch.cy - gridTop()) / pinch.rowH;
        S.rowH = rlClamp((pinch.rowH * d) / pinch.d0, 6, 56);
        S.y0 = anchor * S.rowH - (cy - gridTop());
        S.x0 = pinch.x0 - (cx - pinch.cx) / S.ppt;
      }
      S.userScrollAt = performance.now();
      clampView();
      dirty();
      return;
    }
    if (!G) return;
    const dx = p.x - G.x;
    const dy = p.y - G.y;
    if (!G.moved && Math.hypot(dx, dy) > 8) {
      G.moved = true;
      clearTimeout(lpTimer);
    }
    if (!G.moved) return;
    const k = G.kind;
    if (k === 'scroll' || k === 'keys') {
      if (k === 'scroll') S.x0 = G.sx0 - dx / S.ppt;
      S.y0 = G.sy0 - dy;
      S.userScrollAt = performance.now();
      clampView();
      dirty();
    } else if (k === 'move') moveDrag(p);
    else if (k === 'resize') resizeDrag(p);
    else if (k === 'paint') {
      paintAt(p.x);
      const v = rlClamp(0.8 - dy / 140, 0.05, 1);
      if (Math.abs(dy) > 10) G.cells.forEach((n) => (n.vel = v));
      G.vel = Math.abs(dy) > 10 ? v : G.vel;
    } else if (k === 'marquee') {
      S.marquee = { x0: G.x, y0: G.y, x1: p.x, y1: p.y };
      dirty();
    } else if (k === 'laneResize') {
      S.laneH = rlClamp(S.h - p.y, 40, S.h * 0.6);
      clampView();
      dirty();
    } else if (k === 'laneDrag') {
      const d = laneVal(p.y) - laneVal(G.y);
      G.targets.forEach((n, i) => setLaneValue(n, G.base[i] + d));
      dirty();
    } else if (k === 'laneSweep') laneSweep(G.lx, p.x, p.y);
    else if (k === 'ctlDraw') ctlDrawAt(p);
    else if (k === 'loopStart' || k === 'loopEnd' || k === 'loopMove' || k === 'startMark' || k === 'endMark') rulerDrag(p);
    else if (k === 'timeSel' || k === 'rulerTap') {
      if (k === 'rulerTap') G.kind = 'rulerScrub';
      if (G.kind === 'timeSel') {
        const a = snap(xt(G.x));
        const b = snap(xt(p.x));
        S.timeSel = a === b ? null : { t0: Math.min(a, b), t1: Math.max(a, b) };
        dirty();
      }
    }
    G.lx = p.x;
    G.ly = p.y;
  }

  function moveDrag(p) {
    const n = G.note;
    const o = G.before[S.notes.indexOf(n)] || n;
    const sel = S.notes.map((x, i) => [x, G.before[i]]).filter(([x]) => x.sel);
    const minStart = sel.reduce((m, [, b]) => Math.min(m, b.start), Infinity);
    let dt = snap(o.start + (p.x - G.x) / S.ppt) - o.start;
    dt = Math.max(dt, -minStart);
    const target = pitchAtY(p.y);
    let dp = target - G.origPitch;
    const lo = sel.reduce((m, [, b]) => Math.min(m, b.pitch), 127);
    const hi = sel.reduce((m, [, b]) => Math.max(m, b.pitch), 0);
    dp = rlClamp(dp, -lo, 127 - hi);
    sel.forEach(([x, b]) => {
      x.start = b.start + dt;
      x.pitch = b.pitch + dp;
    });
    if (G.origPitch + dp !== G.lastPitch) {
      G.lastPitch = G.origPitch + dp;
      preview(G.lastPitch, n.vel);
    }
    dirty();
  }
  function resizeDrag(p) {
    const n = G.note;
    const o = G.before[S.notes.indexOf(n)] || n;
    const g = gridTicks();
    const end = snap(o.start + o.len + (p.x - G.x) / S.ppt);
    const minL = g || 30;
    const dl = Math.max(minL, end - o.start) - o.len;
    S.notes.forEach((x, i) => {
      if (x.sel) x.len = Math.max(minL, G.before[i].len + dl);
    });
    S.lastLen = Math.max(minL, o.len + dl);
    dirty();
  }
  function rulerDrag(p) {
    const i0 = G.info0;
    const t = Math.max(0, snap(xt(p.x)));
    const info = S.info;
    const k = G.kind;
    const minL = gridTicks() || 60;
    if (k === 'loopStart') {
      const e = i0.loopStart + i0.loopLen;
      info.loopStart = Math.min(t, e - minL);
      info.loopLen = e - info.loopStart;
    } else if (k === 'loopEnd') info.loopLen = Math.max(minL, t - i0.loopStart);
    else if (k === 'loopMove') info.loopStart = Math.max(0, i0.loopStart + snap((p.x - G.x) / S.ppt));
    else if (k === 'startMark') info.start = Math.min(t, info.end - minL);
    else if (k === 'endMark') info.end = Math.max(info.start + minL, t);
    dirty();
  }

  function onUp(e) {
    if (!ptrs.has(e.pointerId)) return;
    ptrs.delete(e.pointerId);
    if (pinch) {
      if (ptrs.size === 0) pinch = null;
      return;
    }
    clearTimeout(lpTimer);
    const g = G;
    G = null;
    if (!g) return;
    const now = performance.now();
    const p = { x: g.lx, y: g.ly };
    const isDouble = !g.moved && now - lastTap.t < 340 && Math.hypot(g.x - lastTap.x, g.y - lastTap.y) < 30;
    if (!g.moved) lastTap = isDouble ? { t: 0, x: 0, y: 0 } : { t: now, x: g.x, y: g.y };
    const k = g.kind;
    if (k === 'move' || k === 'resize') {
      if (g.moved) commitNotes();
      else if (isDouble && S.tool === 'edit') {
        S.notes = S.notes.filter((x) => x !== g.note);
        commitNotes();
      }
      syncActions();
    } else if (k === 'scroll') {
      if (!g.moved) {
        if (isDouble) addNoteAt(g.x, g.y);
        else {
          clearSel();
          S.timeSel = null;
          syncActions();
          dirty();
        }
      }
    } else if (k === 'drawTap') {
      if (!g.moved) {
        S.notes = S.notes.filter((x) => x !== g.note);
        commitNotes();
      }
    } else if (k === 'paint') {
      if (g.cells.size) commitNotes();
    } else if (k === 'marquee') {
      const m = S.marquee;
      S.marquee = null;
      if (!g.moved) {
        if (g.note) {
          g.note.sel = !g.note.sel;
          if (g.note.sel) preview(g.note.pitch, g.note.vel);
        } else clearSel();
      } else if (m) {
        const ta = xt(Math.min(m.x0, m.x1));
        const tb = xt(Math.max(m.x0, m.x1));
        const ra = rowAt(Math.min(m.y0, m.y1));
        const rb = rowAt(Math.max(m.y0, m.y1));
        const idx = rows().index;
        S.notes.forEach((n) => {
          const i = idx.get(n.pitch);
          n.sel = i >= ra && i <= rb && n.start < tb && n.start + n.len > ta;
        });
      }
      syncActions();
      dirty();
    } else if (k === 'keys') {
      if (!g.moved && S.tool === 'select') {
        S.notes.forEach((n) => (n.sel = n.pitch === g.pitch));
        syncActions();
        dirty();
      }
    } else if (k === 'laneDrag' || k === 'laneSweep') {
      if (devEdit()) commitDevs(g.before);
      else commitNotes();
    }
    else if (k === 'ctlDraw') commitCtl();
    else if (k === 'laneResize') savePrefs();
    else if (k === 'loopStart' || k === 'loopEnd' || k === 'loopMove') {
      if (g.moved) setInfo({ loopStart: S.info.loopStart, loopLen: S.info.loopLen });
    } else if (k === 'startMark' || k === 'endMark') {
      if (g.moved) setInfo(k === 'startMark' ? { start: S.info.start } : { end: S.info.end });
    } else if (k === 'timeSel') {
      if (S.timeSel) {
        const { t0, t1 } = S.timeSel;
        S.notes.forEach((n) => (n.sel = n.start >= t0 && n.start < t1));
      } else rulerTap(g.x);
      syncActions();
      dirty();
    } else if (k === 'rulerTap' || k === 'rulerScrub') rulerTap(p.x);
    else if (k === 'laneHead') {
      if (S.lane === 'vel' && g.y > gridBottom() + S.laneH / 2) {
        S.devMode = !S.devMode;
        dirty();
      } else nextLane();
    }
    else if (g.reg === 'corner' && !g.moved) boxBtn.click();
  }

  function addNoteAt(x, y) {
    const t = Math.max(0, snapFloor(xt(x)));
    const pitch = pitchAtY(y);
    clearSel();
    const n = rollNote(t, newLen(), pitch, 0.8);
    n.sel = true;
    S.notes.push(n);
    audition(pitch, 0.8);
    commitNotes();
  }

  function rulerTap(x) {
    const t = Math.max(0, snap(xt(x)));
    S.cursor = t;
    if (S.step) {
      S.insert = t;
      api.recordSet(11, t);
      dirty();
      return;
    }
    const pl = currentPlacement();
    if (pl) {
      const info = S.info;
      const abs = pl.start + Math.max(0, t - info.start - pl.offset);
      api.seek(abs);
    }
    S.play = t;
    dirty();
  }

  function currentPlacement() {
    const pid = api.soundingPlacement(S.track);
    const mine = S.pls.filter((p) => p.clip === S.clip && p.kind === 0);
    return mine.find((p) => p.id === pid) || mine.find((p) => { const tr = api.transport(); return tr.tick >= p.start && tr.tick < p.start + p.length; }) || mine[0] || null;
  }

  canvas.addEventListener('pointerdown', (e) => {
    const p = posOf(e);
    if (region(p.x, p.y) === 'laneHead') {
      ptrs.set(e.pointerId, p);
      G = { kind: 'laneHead', x: p.x, y: p.y, lx: p.x, ly: p.y, moved: false };
      return;
    }
    onDown(e);
  });
  canvas.addEventListener('pointermove', onMove);
  canvas.addEventListener('pointerup', onUp);
  canvas.addEventListener('pointercancel', (e) => {
    ptrs.delete(e.pointerId);
    pinch = null;
    cancelGesture();
  });
  canvas.addEventListener('contextmenu', (e) => e.preventDefault());

  function nextLane() {
    const i = RL_LANES.findIndex((l) => l[0] === S.lane);
    S.lane = RL_LANES[(i + 1) % RL_LANES.length][0];
    savePrefs();
    dirty();
  }

  // ---------- menus ----------
  function menu(title, items, extra) {
    const boxEl = rlEl('div', 'rl-menu');
    let h = null;
    if (extra) boxEl.appendChild(extra);
    const grid = rlEl('div', 'rl-grid');
    items.forEach((it) => {
      if (!it) return;
      const b = rlBtn(it.label, it.label, () => {
        if (!it.keep && h) h.close();
        it.fn();
      }, (it.on ? 'is-on ' : '') + (it.danger ? 'is-danger' : ''));
      grid.appendChild(b);
    });
    boxEl.appendChild(grid);
    h = openSheet({ title, content: boxEl });
    return h;
  }
  function slider(label, value, onDone) {
    const w = rlEl('div');
    const l = rlEl('div', 'rl-sub', `${label} ${Math.round(value * 100)}%`);
    const r = rlEl('input', 'rl-range');
    r.type = 'range';
    r.min = '0';
    r.max = '100';
    r.value = String(Math.round(value * 100));
    r.addEventListener('input', () => (l.textContent = `${label} ${r.value}%`));
    r.addEventListener('change', () => onDone(Number(r.value) / 100));
    w.append(l, r);
    return w;
  }
  function noteMenu(n) {
    syncActions();
    dirty();
    const extra = rlEl('div');
    extra.append(
      slider('VELOCITY', n.vel, (v) => runTool('velocity', { value: Math.max(0.01, v) })),
      slider('CHANCE', n.chance, (v) => runTool('chance', { value: v })),
    );
    menu(rlNoteName(n.pitch) + ' NOTE', [
      { label: n.mute ? 'UNMUTE' : 'MUTE', fn: () => runTool('mute', { mode: 2 }) },
      { label: 'DUPLICATE', fn: () => runTool('duplicate') },
      { label: 'COPY', fn: copySel },
      { label: 'DELETE', danger: true, fn: () => runTool('delete') },
    ], extra);
  }
  function gridMenu() {
    menu('GRID', [
      ...RL_GRIDS.map(([label, v]) => ({ label, on: S.grid === v, fn: () => setGrid(v) })),
      { label: 'TRIPLET', on: S.trip, fn: () => { S.trip = !S.trip; setGrid(S.grid); } },
    ]);
  }
  function setGrid(v) {
    S.grid = v;
    S.lastLen = 0;
    savePrefs();
    syncBar();
    if (S.step) api.recordSet(12, newLen());
    dirty();
  }
  function scaleMenu() {
    const sc = scale();
    menu('SCALE ' + (sc.on ? sc.name : 'OFF'), [
      { label: 'KEY / SCALE', fn: () => openScalePicker(ctx, { clip: S.clip }) },
      { label: 'FOLD TO SCALE', on: S.foldScale, fn: () => { S.foldScale = !S.foldScale; invalidateRows(); S.fitted = false; fitView(); syncBar(); } },
      { label: 'FIT NOTES', fn: fitScale },
    ]);
  }
  const fitScale = () => {
    const sc = scale();
    return runTool('scale', { root: sc.root, mask: sc.mask });
  };
  function moreMenu() {
    menu('NOTES', [
      { label: 'SELECT ALL', fn: () => { S.notes.forEach((n) => (n.sel = true)); syncActions(); dirty(); } },
      { label: 'PASTE', fn: paste },
      { label: 'REVERSE', fn: () => runTool('reverse') },
      { label: 'INVERT', fn: () => runTool('invert') },
      { label: '-12', fn: () => runTool('transpose', { semis: -12 }) },
      { label: '-1', fn: () => runTool('transpose', { semis: -1 }) },
      { label: '+1', fn: () => runTool('transpose', { semis: 1 }) },
      { label: '+12', fn: () => runTool('transpose', { semis: 12 }) },
      { label: 'RAND VEL', fn: () => runTool('velRandom', { range: 0.25 }) },
      { label: 'HUMANISE', fn: () => runTool('humanise', { ticks: 20 }) },
      { label: 'FIT SCALE', fn: () => fitScale() },
      { label: 'PLAYED TIMING', fn: () => api.requantise(S.clip, 0).then(reloadNotes).then(afterEdit) },
      ...RL_LANES.map(([id, label]) => ({ label: 'LANE ' + label, on: S.lane === id, fn: () => { S.lane = id; savePrefs(); dirty(); } })),
      { label: 'FIT VIEW', fn: fitView },
      { label: 'EXPORT MIDI', fn: exportMidi },
    ]);
  }

  // ---------- rlClipboard ----------
  function copySel() {
    const sel = selected();
    if (!sel.length) return false;
    const t0 = Math.min(...sel.map((n) => n.start));
    rlClipboard.notes = sel.map((n) => ({ dt: n.start - t0, len: n.len, pitch: n.pitch, vel: n.vel, mute: n.mute, chance: n.chance, rvel: n.rvel }));
    rlClipboard.span = Math.max(...sel.map((n) => n.start + n.len)) - t0;
    syncActions();
    return true;
  }
  function cutSel() {
    if (copySel()) runTool('delete');
  }
  function paste() {
    if (!rlClipboard.notes.length || !(S.clip >= 0)) return;
    const at = S.play >= 0 ? snapFloor(S.play) : snapFloor(S.cursor || S.info.start);
    clearSel();
    rlClipboard.notes.forEach((c) => {
      const n = rollNote(at + c.dt, c.len, c.pitch, c.vel);
      n.mute = c.mute;
      n.chance = c.chance;
      n.rvel = c.rvel;
      n.sel = true;
      S.notes.push(n);
    });
    commitNotes();
  }

  async function exportMidi() {
    if (!(S.clip >= 0)) return false;
    const name = (S.info && S.info.name) || 'clip';
    let bytes = await api.exportClip(S.clip);
    if (!bytes) {
      const from = S.info.start;
      const notes = S.notes.filter((n) => n.start >= from && n.start < S.info.end).map((n) => ({ ...n, start: n.start - from }));
      bytes = arrMidiFile(notes, S.info.end - from, api.transport().bpm, name);
    }
    arrDownload(bytes, name.replace(/[^\w-]+/g, '_') + '.mid', 'audio/midi');
    return true;
  }

  // ---------- toolbar ----------
  const toolBtns = {};
  const seg = rlEl('div', 'rl-seg');
  [['edit', 'EDIT'], ['draw', 'DRAW'], ['select', 'SEL']].forEach(([id, label]) => {
    const b = rlBtn(label, label + ' tool', () => {
      S.tool = id;
      savePrefs();
      syncBar();
    });
    toolBtns[id] = b;
    seg.appendChild(b);
  });
  const gridBtn = rlBtn('', 'Grid', gridMenu);
  const foldBtn = rlBtn('FOLD', 'Fold to used rows', () => {
    S.fold = !S.fold;
    S.foldSet = true;
    invalidateRows();
    S.fitted = false;
    fitView();
    syncBar();
  });
  const scaleBtn = rlBtn('SCALE', 'Scale', scaleMenu);
  const prevBtn = rlBtn('PREV', 'Preview notes while editing', () => {
    S.preview = !S.preview;
    savePrefs();
    syncBar();
  });
  const stepBtn = rlBtn('STEP', 'Step input', toggleStep);
  const boxBtn = rlBtn('CLIP', 'Clip box', () => {
    S.boxOpen = !S.boxOpen;
    box.classList.toggle('is-open', S.boxOpen);
    syncBar();
    syncBox();
  });
  const undoBtn = rlBtn('↶', 'Undo', () => doUndo(-1));
  const redoBtn = rlBtn('↷', 'Redo', () => doUndo(1));
  const moreBtn = rlBtn('⋯', 'More note operations', moreMenu);
  bar.append(seg, gridBtn, foldBtn, scaleBtn, prevBtn, stepBtn, boxBtn, undoBtn, redoBtn, moreBtn);

  function syncBar() {
    Object.keys(toolBtns).forEach((k) => toolBtns[k].classList.toggle('is-on', S.tool === k));
    const gl = (RL_GRIDS.find((x) => x[1] === S.grid) || RL_GRIDS[0])[0];
    gridBtn.textContent = gl + (S.trip && S.grid !== 'off' ? 'T' : '');
    foldBtn.classList.toggle('is-on', S.fold);
    const sc = scale();
    scaleBtn.classList.toggle('is-on', sc.on || S.foldScale);
    scaleBtn.textContent = sc.on ? sc.name : 'SCALE';
    prevBtn.classList.toggle('is-on', S.preview);
    stepBtn.classList.toggle('is-on', S.step);
    boxBtn.classList.toggle('is-on', S.boxOpen);
  }

  async function doUndo(dir) {
    if (dir < 0 ? ctx.undo : ctx.redo) await (dir < 0 ? ctx.undo() : ctx.redo());
    else await (dir < 0 ? api.undo() : api.redo());
    await reloadNotes();
    S.rev = await api.revision(S.clip);
    if (ctx.refresh && !ctx.undo) ctx.refresh();
  }

  async function toggleStep() {
    if (!S.step) {
      if (!(S.clip >= 0)) return;
      S.insert = S.play >= 0 ? snapFloor(S.play) : snapFloor(S.cursor || S.info.start);
      await api.recordSet(13, S.clip);
      await api.recordSet(12, newLen());
      await api.recordSet(11, S.insert);
      const ok = await api.recordSet(10, 1);
      if (!(ok > 0)) {
        toast('Step input is not available');
        return;
      }
      S.step = true;
    } else {
      S.step = false;
      await api.recordSet(10, 0);
    }
    syncBar();
    dirty();
  }

  // ---------- note action bar ----------
  const actBtns = [
    ['DUPLICATE', () => runTool('duplicate')],
    ['DELETE', () => runTool('delete')],
    ['COPY', copySel],
    ['CUT', cutSel],
    ['PASTE', paste],
    ['MUTE', () => runTool('mute', { mode: 2 })],
    ['x2', () => runTool('double')],
    ['/2', () => runTool('halve')],
    ['QUANTISE', () => runTool('quantise', { grid: gridTicks() || 240, amount: 1 })],
    ['LEGATO', () => runTool('legato')],
    ['TOOLS', () => midiToolsAction(ctx, { track: S.track, clipId: S.clip, getSelection, host: toolsHost }).fn()],
  ].map(([label, fn]) => {
    const b = rlBtn(label, label, fn, label === 'DELETE' ? 'is-danger' : '');
    actions.appendChild(b);
    return [label, b];
  });
  function syncActions() {
    const any = S.notes.some((n) => n.sel);
    const clip = rlClipboard.notes.length > 0;
    actions.classList.toggle('is-shown', any || (clip && S.clip >= 0));
    actBtns.forEach(([label, b]) => (b.disabled = label === 'PASTE' ? !clip : label === 'TOOLS' ? !(S.clip >= 0) : !any));
    toolsSync();
  }

  // ---------- clip box ----------
  const boxFields = {};
  let mtButtons = null;
  function stepper(label, get, set, unitBars = true) {
    const row = rlEl('div', 'rl-row');
    const val = rlEl('span', 'rl-val');
    const mk = (text, d) =>
      rlBtn(text, `${label} ${text}`, () => {
        if (!S.info) return;
        set(get() + d());
      });
    row.append(rlEl('span', 'rl-lbl', label), mk('−BAR', () => -barT()), mk('−', () => -beatT() / 4), val, mk('+', () => beatT() / 4), mk('+BAR', () => barT()));
    boxFields[label] = () => (val.textContent = unitBars ? fmtPos(get()) : fmtLen(get()));
    return row;
  }
  function buildBox() {
    const nameRow = rlEl('div', 'rl-row');
    const name = rlEl('input', 'rl-name');
    name.type = 'text';
    name.maxLength = 64;
    name.placeholder = 'Clip name';
    name.addEventListener('change', () => setInfo({ name: name.value.trim() }));
    const actBtn = rlBtn('ACTIVE', 'Clip active', () => setInfo({ mute: !S.info.mute }));
    nameRow.append(name, actBtn);
    boxFields.name = () => {
      if (document.activeElement !== name) name.value = S.info.name || '';
      actBtn.classList.toggle('is-on', !S.info.mute);
    };
    const sw = rlEl('div', 'rl-row');
    const swBtns = [-1, ...ARR_PALETTE.map((_, i) => i)].map((i) => {
      const b = rlEl('button', 'rl-sw');
      b.type = 'button';
      b.setAttribute('aria-label', i < 0 ? 'Track colour' : 'Colour ' + (i + 1));
      b.style.background = i < 0 ? 'repeating-linear-gradient(45deg,#555 0 4px,#333 4px 8px)' : ARR_PALETTE[i];
      b.addEventListener('click', () => setInfo({ color: i }));
      sw.appendChild(b);
      return [i, b];
    });
    boxFields.color = () => swBtns.forEach(([i, b]) => b.classList.toggle('is-on', S.info.color === i));
    const loopRow = rlEl('div', 'rl-row');
    const loopBtn = rlBtn('LOOP', 'Loop on or off', () => setInfo({ looped: !S.info.looped }));
    const dupLoop = rlBtn('DUPLICATE LOOP', 'Duplicate loop', async () => {
      S.pending++;
      try {
        const r = await api.duplicateLoop(S.clip, S.info, S.notes);
        if (r && r.info) S.info = r.info;
        if (r && r.notes) S.notes = r.notes;
        await afterEdit();
      } finally {
        S.pending--;
      }
      invalidateRows();
      syncBox();
      dirty();
    });
    const crop = rlBtn('CROP', 'Crop clip to the played region', async () => {
      await api.clipOp(S.clip, 1);
      await reloadNotes();
      await afterEdit();
    });
    const exp = rlBtn('EXPORT MIDI', 'Export MIDI clip', exportMidi);
    loopRow.append(loopBtn, dupLoop, crop, exp);
    const mtRow = rlEl('div', 'rl-row');
    mtButtons = midiToolsButtons(ctx, { track: S.track, clipId: S.clip, getSelection, host: () => toolsHost });
    mtButtons.forEach((b) => mtRow.appendChild(b));
    boxFields.loop = () => loopBtn.classList.toggle('is-on', !!S.info.looped);
    const sigRow = rlEl('div', 'rl-row');
    const sigVal = rlEl('span', 'rl-val');
    const dens = [1, 2, 4, 8, 16];
    sigRow.append(
      rlEl('span', 'rl-lbl', 'SIGNATURE'),
      rlBtn('−', 'Beats per bar down', () => setInfo({ sigNum: rlClamp(S.info.sigNum - 1, 1, 32) })),
      rlBtn('+', 'Beats per bar up', () => setInfo({ sigNum: rlClamp(S.info.sigNum + 1, 1, 32) })),
      sigVal,
      rlBtn('−', 'Beat value down', () => setInfo({ sigDen: dens[Math.max(0, dens.indexOf(S.info.sigDen) - 1)] })),
      rlBtn('+', 'Beat value up', () => setInfo({ sigDen: dens[Math.min(4, dens.indexOf(S.info.sigDen) + 1)] })),
    );
    boxFields.sig = () => (sigVal.textContent = `${S.info.sigNum}/${S.info.sigDen}`);

    const tools = rlEl('div', 'rl-grid');
    const qGrid = rlEl('select', 'rl-sel');
    [['1/4', 960], ['1/8', 480], ['1/16', 240], ['1/32', 120], ['1/8T', 320], ['1/16T', 160]].forEach(([l, v]) => {
      const o = rlEl('option', '', l);
      o.value = String(v);
      qGrid.appendChild(o);
    });
    qGrid.value = '240';
    const qAmt = rlEl('select', 'rl-sel');
    [100, 75, 50, 25].forEach((v) => {
      const o = rlEl('option', '', v + '%');
      o.value = String(v / 100);
      qAmt.appendChild(o);
    });
    const vRange = rlEl('select', 'rl-sel');
    [10, 25, 50].forEach((v) => {
      const o = rlEl('option', '', '±' + v + '%');
      o.value = String(v / 100);
      vRange.appendChild(o);
    });
    vRange.value = '0.25';
    const hum = rlEl('select', 'rl-sel');
    [[10, 'tight'], [30, 'loose'], [60, 'wide']].forEach(([v, l]) => {
      const o = rlEl('option', '', l);
      o.value = String(v);
      hum.appendChild(o);
    });
    hum.value = '30';
    const t = (label, fn, cls) => tools.appendChild(rlBtn(label, label, fn, cls));
    t('x2', () => runTool('double'));
    t('/2', () => runTool('halve'));
    t('REVERSE', () => runTool('reverse'));
    t('INVERT', () => runTool('invert'));
    t('LEGATO', () => runTool('legato'));
    t('DUPLICATE', () => runTool('duplicate'));
    t('-12', () => runTool('transpose', { semis: -12 }));
    t('-1', () => runTool('transpose', { semis: -1 }));
    t('+1', () => runTool('transpose', { semis: 1 }));
    t('+12', () => runTool('transpose', { semis: 12 }));
    t('FIT SCALE', () => fitScale());
    t('DELETE', () => runTool('delete'), 'is-danger');
    const qRow = rlEl('div', 'rl-row');
    qRow.append(rlBtn('QUANTISE', 'Quantise', () => runTool('quantise', { grid: Number(qGrid.value), amount: Number(qAmt.value) })), qGrid, qAmt);
    const vRow = rlEl('div', 'rl-row');
    vRow.append(rlBtn('RAND VEL', 'Randomise velocity', () => runTool('velRandom', { range: Number(vRange.value) })), vRange, rlBtn('HUMANISE', 'Humanise timing', () => runTool('humanise', { ticks: Number(hum.value) })), hum);

    box.append(
      nameRow,
      mtRow,
      sw,
      stepper('START', () => S.info.start, (v) => setInfo({ start: rlClamp(v, 0, S.info.end - 30) })),
      stepper('END', () => S.info.end, (v) => setInfo({ end: Math.max(S.info.start + 30, v) })),
      loopRow,
      stepper('LOOP POS', () => S.info.loopStart, (v) => setInfo({ loopStart: Math.max(0, v) })),
      stepper('LOOP LEN', () => S.info.loopLen, (v) => setInfo({ loopLen: Math.max(beatT() / 4, v) }), false),
      sigRow,
      rlEl('div', 'rl-sub', 'NOTE TOOLS (SELECTION, OR ALL NOTES)'),
      tools,
      qRow,
      vRow,
    );
  }
  function syncBox() {
    if (!S.boxOpen || !S.info) return;
    Object.values(boxFields).forEach((f) => f());
  }

  // ---------- empty state ----------
  function showEmpty() {
    empty.textContent = '';
    empty.appendChild(rlEl('div', '', 'No MIDI clip on this track'));
    if (S.track >= 0 && api.trackKind(S.track) !== 2) {
      empty.appendChild(
        rlBtn('CREATE CLIP', 'Create an empty one-bar clip at the playhead', async () => {
          const tr = api.transport();
          const at = Math.floor(tr.tick / (ROLL_PPQN * 4)) * ROLL_PPQN * 4;
          const r = await api.createClip(S.track, at, ROLL_PPQN * 4);
          if (r) {
            S.pls = await api.placements(S.track);
            S.clip = r.clip;
            S.fitted = false;
            await loadClip(false);
            if (ctx.refresh) ctx.refresh();
          }
        }),
      );
    }
    if (!empty.parentNode) wrap.appendChild(empty);
    dirty();
  }
  function hideEmpty() {
    if (empty.parentNode) empty.remove();
  }

  // ---------- frame loop ----------
  let raf = 0;
  let busyPl = false;
  async function refreshPlacements() {
    if (busyPl) return;
    busyPl = true;
    S.plsAt = performance.now();
    try {
      S.pls = await api.placements(S.track);
    } finally {
      busyPl = false;
    }
  }
  async function pollRecord() {
    if (S.revBusy) return;
    S.revBusy = true;
    try {
      S.recState = await api.recordGet(2);
      if (S.recState === 2) {
        const tp = await api.takePlacement(S.track);
        if (tp >= 0) {
          let pl = S.pls.find((p) => p.id === tp);
          if (!pl) {
            await refreshPlacements();
            pl = S.pls.find((p) => p.id === tp);
          }
          if (pl && pl.clip !== S.clip && G == null) {
            S.clip = pl.clip;
            S.fitted = false;
            await loadClip(false);
          }
          S.take = [];
        } else {
          const take = await api.takeNotes(S.track);
          const out = [];
          if (S.info) take.forEach((n) => {
            const pl = S.pls.find((p) => p.clip === S.clip && n.start >= p.start && n.start < p.start + p.length);
            if (pl) out.push({ start: n.start - pl.start + pl.offset + S.info.start, len: Math.max(30, n.len), pitch: n.pitch, vel: n.vel });
          });
          S.take = out;
          dirty();
        }
      } else if (S.take.length) {
        S.take = [];
        dirty();
      }
      if (S.step) {
        const ins = await api.recordGet(11);
        if (ins >= 0 && ins !== S.insert) {
          S.insert = ins;
          dirty();
        }
      }
      if (S.clip >= 0 && !G && !S.pending) {
        const rev = await api.revision(S.clip);
        if (rev >= 0 && rev !== S.rev && !G && !S.pending) {
          S.rev = rev;
          await reloadNotes();
        }
      }
    } finally {
      S.revBusy = false;
    }
  }
  function frame(now) {
    if (S.destroyed) return;
    raf = requestAnimationFrame(frame);
    if (!root.isConnected || root.offsetParent === null) return;
    resize();
    if (S.info) {
      const tr = api.transport();
      let ph = -1;
      if (tr.playing) {
        if (now - S.plsAt > 1000) refreshPlacements();
        const pid = api.soundingPlacement(S.track);
        const pl = S.pls.find((p) => p.id === pid);
        if (pl && pl.clip === S.clip) ph = api.localTick(pl, S.info, tr.tick);
        else if (pid >= 0 && !pl && now - S.plsAt > 150) refreshPlacements();
        if (follow && pid >= 0 && pl && pl.clip !== S.clip && !G && !S.pending && ctx.onFollow) ctx.onFollow(pl);
      }
      if (ph !== S.play) {
        S.play = ph;
        dirty();
        if (ph >= 0 && !G && now - S.userScrollAt > 1500) {
          const viewT = (S.w - keyW()) / S.ppt;
          if (ph < S.x0 || ph > S.x0 + viewT * 0.92) {
            S.x0 = ph - viewT * 0.05;
            clampView();
          }
        }
      }
      const every = S.recState === 2 || S.step ? 60 : 300;
      if (now - S.revAt > every) {
        S.revAt = now;
        pollRecord();
      }
    }
    if (S.queued && !G && !pinch && !S.pending) {
      const [t, c] = S.queued;
      S.queued = null;
      bind(t, c);
    }
    if (S.dirty) draw();
  }

  // ---------- lifecycle ----------
  buildBox();
  syncBar();
  syncActions();
  const ro = typeof ResizeObserver === 'function' ? new ResizeObserver(() => dirty()) : null;
  if (ro) ro.observe(wrap);
  async function bind(t, c) {
    if (S.step && c !== S.clip) {
      S.step = false;
      api.recordSet(10, 0);
      syncBar();
    }
    const trackChanged = t !== S.track || !S.info;
    const clipChanged = c !== S.clip;
    S.track = t;
    S.clip = c;
    S.ghost = null;
    if (mtButtons && mtButtons.setClip) mtButtons.setClip(t, c);
    else if (clipChanged && midiToolsPanel()) midiToolsPanel().setClip(t, c, null);
    S.fitted = false;
    S.timeSel = null;
    S.take = [];
    if (trackChanged) {
      S.foldSet = false;
      await loadTrack();
    }
    await refreshPlacements();
    await loadClip(false);
    syncBar();
  }
  const myPreview = (ctx.rollPreview = (notes) => {
    S.ghost = notes && notes.length ? notes : notes ? [] : null;
    dirty();
  });
  const myRefresh = (ctx.rollRefresh = async (ids) => {
    S.ghost = null;
    S.toolsQuiet = true;
    try {
      await reloadNotes();
      if (ids && ids.length) {
        const keep = new Set(ids);
        S.notes.forEach((n) => (n.sel = keep.has(n.id)));
        syncActions();
      }
      S.rev = await api.revision(S.clip);
    } finally {
      S.toolsQuiet = false;
    }
    if (ctx.refresh) ctx.refresh();
  });
  const unScale = onScaleChange(() => {
    invalidateRows();
    syncBar();
    dirty();
  });
  bind(track, clipId);
  raf = requestAnimationFrame(frame);

  return {
    el: root,
    destroy() {
      S.destroyed = true;
      cancelAnimationFrame(raf);
      if (ro) ro.disconnect();
      if (S.step) api.recordSet(10, 0);
      api.auditionOff();
      unScale();
      if (mtButtons && mtButtons.destroy) mtButtons.destroy();
      const pn = midiToolsPanel();
      if (pn && pn.close && toolsHost.contains(pn.el)) pn.close();
      if (ctx.rollPreview === myPreview) delete ctx.rollPreview;
      if (ctx.rollRefresh === myRefresh) delete ctx.rollRefresh;
      root.remove();
    },
    refresh() {
      loadTrack().then(() => (S.clip >= 0 ? reloadNotes() : loadClip(false)));
    },
    setClip(t, c) {
      if (t === S.track && c === S.clip && S.info) return;
      if (G || pinch || S.pending) {
        S.queued = [t, c];
        return;
      }
      bind(t, c);
    },
    setHeight(px) {
      root.style.height = px > 0 ? px + 'px' : '';
      dirty();
    },
    getClip: () => ({ track: S.track, clipId: S.clip }),
    exportMidi,
  };
}
