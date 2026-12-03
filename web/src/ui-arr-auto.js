// Automation lanes of the arrangement: breakpoint envelopes per track, drawn on canvas, edited by touch.
import { openSheet } from './ui-shell.js';
import { autoApi, autoCurve, autoKey, AUTO_EPS } from './daw-auto-api.js';

const AA_LANE_H = 84;
const AA_PAD = 9;
const AA_HIT = 22;
const AA_SEG_HIT = 16;
const AA_TAP_MS = 350;
const AA_TAP_PX = 8;
const AA_COL = '#ff7a5c';
const AA_COL_OVER = '#7d8a94';

let aaInst = null;
let aaClip = null;
const aaBadges = new Set();
const aaReenableBtns = new Set();
let aaBadgeTimer = 0;
let aaBadgeApi = null;

const AA_CSS = `
.aa-rows{display:flex;flex-direction:column;background:#0d1216;border-top:1px solid #222d35}
.aa-rows[hidden]{display:none}
.aa-lane{display:flex;align-items:stretch;min-height:84px;border-bottom:1px solid #1d272e}
.aa-lane.is-active{box-shadow:inset 3px 0 0 #ff7a5c}
.aa-head{flex:0 0 var(--arr-head-w,104px);width:var(--arr-head-w,104px);box-sizing:border-box;display:flex;flex-direction:column;gap:2px;padding:2px 3px;background:#151c21;border-right:1px solid #26323b;min-width:0}
.aa-head-row{display:flex;gap:2px;min-width:0}
.aa-pick{flex:1 1 auto;min-width:0;min-height:40px;padding:0 4px;border-radius:5px;border:1px solid #34434d;background:#1c252c;color:#cfe1ea;font:inherit;font-size:11px;font-weight:700;letter-spacing:.02em;text-align:left;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;touch-action:manipulation}
.aa-pick-dev{color:#9fb6c2}
.aa-pick-par.has-auto{border-color:#ff7a5c;color:#ffd9cf}
.aa-pick-par.is-over{border-color:#7d8a94;color:#b9c4cb;font-style:italic}
.aa-plus{flex:0 0 40px;min-height:40px;border-radius:5px;border:1px solid #34434d;background:#1c252c;color:#eefdff;font:inherit;font-size:18px;font-weight:700;touch-action:manipulation}
.aa-body{flex:1 1 auto;min-width:0;position:relative;overflow:hidden}
.aa-canvas{display:block;width:100%;height:84px;touch-action:manipulation;-webkit-user-select:none;user-select:none}
.aa-bar{display:flex;gap:4px;padding:4px;overflow-x:auto;background:#12191e;border-bottom:1px solid #26323b;-webkit-overflow-scrolling:touch}
.aa-bar-btn{flex:0 0 auto;min-height:40px;min-width:44px;padding:0 10px;border-radius:5px;border:1px solid #34434d;background:#1c252c;color:#cfe1ea;font:inherit;font-size:11px;font-weight:700;letter-spacing:.03em;white-space:nowrap;touch-action:manipulation}
.aa-bar-btn.is-active{background:#3a2a24;border-color:#ff7a5c;color:#ffe3da}
.aa-bar-btn:disabled{opacity:.4}
.aa-bar-btn[hidden]{display:none}
.aa-bar-enable{border-color:#eab308;color:#fbe08a}
.aa-list{display:flex;flex-direction:column;gap:2px;padding:4px 0;max-height:60vh;overflow-y:auto;-webkit-overflow-scrolling:touch}
.aa-list-row{display:flex;align-items:center;gap:8px;min-height:44px;padding:0 10px;border-radius:6px;border:1px solid transparent;background:#1a2228;color:#dfeef5;font:inherit;font-size:13px;text-align:left;touch-action:manipulation}
.aa-list-row.is-active{border-color:#2ba6e1;background:#18303d}
.aa-list-row.is-over .aa-dot.is-on{background:#7d8a94}
.aa-list-name{flex:1 1 auto;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.aa-list-note{padding:12px;color:#8a9ba8;font-size:12px}
.aa-dot{flex:0 0 8px;width:8px;height:8px;border-radius:50%;background:transparent}
.aa-dot.is-on{background:#ff7a5c}
.aa-cycles{display:flex;align-items:center;gap:4px;padding:2px 0 6px}
.aa-cycles-lbl{font-size:11px;font-weight:700;color:#9fb6c2;margin-right:4px}
.aa-shape-ico{width:36px;height:20px;flex:0 0 36px}
.aa-badge-host{position:relative}
.aa-badge{position:absolute;top:2px;right:2px;width:7px;height:7px;border-radius:50%;background:#ff7a5c;pointer-events:none;z-index:2}
.aa-badge.is-over{background:#7d8a94}
.aa-badge[hidden]{display:none}
`;
let aaStyled = false;
function aaStyle() {
  if (aaStyled || typeof document === 'undefined') return;
  aaStyled = true;
  const st = document.createElement('style');
  st.dataset.module = 'ui-arr-auto';
  st.textContent = AA_CSS;
  document.head.appendChild(st);
}

const aaClamp = (v, a, b) => (v < a ? a : v > b ? b : v);
const aaEl = (tag, cls, text) => {
  const n = document.createElement(tag);
  if (cls) n.className = cls;
  if (text != null) n.textContent = text;
  return n;
};
const aaBtn = (label, cls, fn) => {
  const b = aaEl('button', cls, label);
  b.type = 'button';
  if (fn) b.addEventListener('click', fn);
  return b;
};
const aaTick = (t) => Math.round(t * 960) / 960;

// Normalised value snapped to `steps` levels (0 = continuous).
const aaSnapV = (v, steps) => (steps > 1 ? Math.round(v * (steps - 1)) / (steps - 1) : v);

// Envelope value at beat t. pts sorted by time; curve of a segment lives on its left point.
// Stepped targets (steps > 1) interpolate and then snap, as the engine does.
function aaValueAt(pts, t, steps) {
  const n = pts.length;
  if (!n) return NaN;
  if (t < pts[0].t) return aaSnapV(pts[0].v, steps);
  if (t >= pts[n - 1].t) return aaSnapV(pts[n - 1].v, steps);
  let lo = 0;
  let hi = n - 1;
  while (hi - lo > 1) {
    const m = (lo + hi) >> 1;
    if (pts[m].t <= t) lo = m;
    else hi = m;
  }
  const a = pts[lo];
  const b = pts[hi];
  if (b.t <= a.t) return aaSnapV(b.v, steps);
  return aaSnapV(a.v + (b.v - a.v) * autoCurve((t - a.t) / (b.t - a.t), a.c || 0), steps);
}

const aaCopyPts = (pts) => pts.map((p) => ({ t: p.t, v: p.v, c: p.c || 0 }));

// Replaces [b0, b1] of an envelope by `inner` (times absolute, inside the range), keeping the level outside.
function aaSplice(orig, b0, b1, inner, stepped, fallback) {
  const vA = orig.length ? aaValueAt(orig, b0, stepped) : fallback;
  const vB = orig.length ? aaValueAt(orig, b1, stepped) : fallback;
  const out = [];
  let prev = null;
  for (const p of orig) if (p.t < b0) { out.push({ ...p }); prev = p; }
  if (prev || b0 > 0) out.push({ t: b0, v: vA, c: 0 });
  const lo = out.length ? b0 + AUTO_EPS : b0;
  for (const p of inner) out.push({ t: aaClamp(p.t, lo, b1 - AUTO_EPS), v: aaClamp(p.v, 0, 1), c: p.c || 0 });
  out.push({ t: b1, v: vB, c: 0 });
  for (const p of orig) if (p.t > b1) out.push({ ...p });
  return aaSort(out);
}

function aaSort(pts) {
  pts.forEach((p, i) => { p._i = i; });
  pts.sort((a, b) => a.t - b.t || a._i - b._i);
  pts.forEach((p) => { delete p._i; });
  return pts;
}

// Level of a whole time range moved by dv: two breakpoints at each edge.
function aaRangeLevel(orig, b0, b1, dv, stepped, fallback) {
  const inner = [];
  const vA = orig.length ? aaValueAt(orig, b0, stepped) : fallback;
  const vB = orig.length ? aaValueAt(orig, b1, stepped) : fallback;
  inner.push({ t: b0 + AUTO_EPS, v: vA + dv, c: 0 });
  for (const p of orig) if (p.t > b0 + AUTO_EPS && p.t < b1 - AUTO_EPS) inner.push({ t: p.t, v: p.v + dv, c: p.c || 0 });
  inner.push({ t: b1 - AUTO_EPS, v: vB + dv, c: 0 });
  return aaSplice(orig, b0, b1, inner, stepped, fallback);
}

// Steps of grid width from painted cells (Map cell -> value).
function aaPaint(orig, cells, g, stepped, fallback) {
  const ks = [...cells.keys()].sort((a, b) => a - b);
  if (!ks.length) return aaCopyPts(orig);
  const k0 = ks[0];
  const k1 = ks[ks.length - 1];
  const inner = [];
  let last = cells.get(k0);
  for (let k = k0; k <= k1; k++) {
    const v = cells.has(k) ? cells.get(k) : last;
    last = v;
    inner.push({ t: k * g + (k === k0 ? AUTO_EPS : 0), v, c: 0 });
    inner.push({ t: (k + 1) * g - AUTO_EPS, v, c: 0 });
  }
  return aaSplice(orig, k0 * g, (k1 + 1) * g, inner, stepped, fallback);
}

function aaShape(orig, b0, b1, kind, cycles, stepped, fallback) {
  let lo = 1;
  let hi = 0;
  if (orig.length) {
    for (let i = 0; i <= 32; i++) {
      const v = aaValueAt(orig, b0 + ((b1 - b0) * i) / 32, stepped);
      lo = Math.min(lo, v);
      hi = Math.max(hi, v);
    }
  }
  if (!(hi - lo > 0.05)) { lo = 0; hi = 1; }
  const len = (b1 - b0) / cycles;
  const inner = [];
  for (let n = 0; n < cycles; n++) {
    const s = b0 + n * len;
    const e = s + len;
    const a = s + (n === 0 ? AUTO_EPS : 0);
    const z = e - AUTO_EPS;
    if (kind === 'up') inner.push({ t: a, v: lo }, { t: z, v: hi });
    else if (kind === 'down') inner.push({ t: a, v: hi }, { t: z, v: lo });
    else if (kind === 'tri') inner.push({ t: a, v: lo }, { t: s + len / 2, v: hi }, { t: z, v: lo });
    else if (kind === 'square') inner.push({ t: a, v: hi }, { t: s + len / 2 - AUTO_EPS, v: hi }, { t: s + len / 2, v: lo }, { t: z, v: lo });
    else {
      for (let i = 0; i < 16; i++) {
        const u = i / 16;
        inner.push({ t: i === 0 ? a : s + len * u, v: (lo + hi) / 2 + ((hi - lo) / 2) * Math.sin(2 * Math.PI * u) });
      }
      inner.push({ t: z, v: (lo + hi) / 2 });
    }
  }
  return aaSplice(orig, b0, b1, inner, stepped, fallback);
}

const aaBarBeat = (t) => {
  const bar = Math.floor(t / 4);
  const beat = t - bar * 4;
  return `${bar + 1}.${Math.floor(beat) + 1}.${Math.floor((beat % 1) * 4) + 1}`;
};

export function mountAutoLanes(ctx) {
  aaStyle();
  const api = autoApi(ctx.engine);
  aaBadgeApi = api;
  let visible = false;
  let destroyed = false;
  let view = { beat0: 0, pxPerBeat: 24 };
  const tracks = new Map();
  let active = null;
  let tool = 'edit';
  let curveMode = false;
  let raf = 0;
  let lastPlay = -1;
  let lastPoll = 0;

  const toast = (m) => { if (ctx.toast) ctx.toast(m); };
  const grid = () => {
    const g = ctx.getGridBeats ? +ctx.getGridBeats() : 0;
    return g > 0 ? g : 0;
  };
  const snap = (t) => {
    const g = grid();
    return aaTick(Math.max(0, g > 0 ? Math.round(t / g) * g : t));
  };
  const timeSel = (track) => {
    const s = ctx.getTimeSel ? ctx.getTimeSel() : null;
    if (!s || !(s.b1 > s.b0)) return null;
    if (track != null && Array.isArray(s.tracks) && s.tracks.length && !s.tracks.includes(track)) return null;
    return s;
  };

  // ---- action bar of the active lane ----
  const bar = aaEl('div', 'aa-bar');
  const barBtns = {};
  const addBar = (id, label, fn, cls) => {
    const b = aaBtn(label, 'aa-bar-btn ' + (cls || ''), (e) => { e.stopPropagation(); fn(); });
    barBtns[id] = b;
    bar.appendChild(b);
    return b;
  };
  addBar('edit', 'EDIT', () => setTool('edit'));
  addBar('draw', 'DRAW', () => setTool('draw'));
  addBar('curve', 'CURVE', () => { curveMode = !curveMode; syncBar(); });
  addBar('del', 'DELETE', () => doDelete());
  addBar('copy', 'COPY', () => doCopy());
  addBar('paste', 'PASTE', () => doPaste());
  addBar('dup', 'DUPLICATE', () => doDuplicate());
  addBar('shapes', 'SHAPES', () => openShapes());
  addBar('clear', 'CLEAR ENVELOPE', () => doClear());
  addBar('enable', 'RE-ENABLE', () => doReenable(), 'aa-bar-enable');
  addBar('rm', 'REMOVE LANE', () => removeLane(active));

  function setTool(t) {
    tool = t;
    if (t === 'draw') curveMode = false;
    syncBar();
  }
  function syncBar() {
    barBtns.edit.classList.toggle('is-active', tool === 'edit');
    barBtns.draw.classList.toggle('is-active', tool === 'draw');
    barBtns.curve.classList.toggle('is-active', curveMode);
    barBtns.paste.disabled = !aaClip;
    const over = !!(active && active.target && active.target.over);
    barBtns.enable.hidden = !over;
    barBtns.rm.hidden = !(active && trackState(active.track).lanes.length > 1);
  }
  function setActive(lane) {
    if (active === lane) return;
    if (active) { active.el.classList.remove('is-active'); active.sel = null; draw(active); }
    active = lane;
    if (lane) {
      lane.el.classList.add('is-active');
      lane.el.after(bar);
    } else bar.remove();
    syncBar();
  }

  // ---- per-track state ----
  function trackState(track) {
    let ts = tracks.get(track);
    if (ts) return ts;
    const el = aaEl('div', 'aa-rows');
    el.dataset.track = String(track);
    el.hidden = !visible;
    ts = { track, el, lanes: [], targets: null, loading: null };
    tracks.set(track, ts);
    addLane(ts, null);
    return ts;
  }

  function loadTargets(ts, force) {
    if (ts.loading) return ts.loading;
    if (ts.targets && !force) return Promise.resolve(ts.targets);
    ts.loading = api.targets(ts.track).then((list) => {
      ts.loading = null;
      if (destroyed) return [];
      ts.targets = list || [];
      const byKey = new Map(ts.targets.map((t) => [t.key, t]));
      ts.lanes.forEach((lane, i) => {
        if (lane.target) lane.target = byKey.get(lane.target.key) || null;
        if (!lane.target && lane.want == null) {
          const used = new Set(ts.lanes.map((l) => (l.target ? l.target.key : '')));
          lane.target = ts.targets.find((t) => t.has && !used.has(t.key))
            || (i === 0 ? ts.targets.find((t) => t.dev === 0 && t.param === 0 && !used.has(t.key)) || ts.targets.find((t) => !used.has(t.key)) : null)
            || null;
          if (lane.target) loadPoints(lane);
        }
        if (lane.want != null) {
          const t = byKey.get(lane.want);
          lane.want = null;
          if (t) { lane.target = t; loadPoints(lane); }
        }
        syncHead(lane);
        draw(lane);
      });
      return ts.targets;
    }, () => { ts.loading = null; return ts.targets || []; });
    return ts.loading;
  }

  function loadPoints(lane) {
    const tg = lane.target;
    if (!tg) { lane.pts = []; draw(lane); return Promise.resolve(); }
    const seq = ++lane.seq;
    return api.points(tg).then((pts) => {
      if (destroyed || seq !== lane.seq || lane.g) return;
      lane.pts = pts || [];
      tg.has = lane.pts.length > 0;
      syncHead(lane);
      draw(lane);
    }, () => {});
  }

  function commit(lane) {
    const tg = lane.target;
    if (!tg) return;
    lane.seq++;
    const pts = aaCopyPts(lane.pts);
    tg.has = pts.length > 0;
    syncHead(lane);
    draw(lane);
    const p = pts.length ? api.write(tg, pts) : api.clear(tg);
    Promise.resolve(p).then(() => {
      aaRefreshBadges(true);
      // Other lanes showing the same parameter follow.
      trackState(lane.track).lanes.forEach((l) => { if (l !== lane && l.target && l.target.key === tg.key) loadPoints(l); });
    }, () => {});
  }

  // ---- lane DOM ----
  function addLane(ts, target) {
    const el = aaEl('div', 'aa-lane');
    const head = aaEl('div', 'aa-head');
    const devBtn = aaBtn('DEVICE', 'aa-pick aa-pick-dev');
    const row = aaEl('div', 'aa-head-row');
    const parBtn = aaBtn('PARAMETER', 'aa-pick aa-pick-par');
    const plus = aaBtn('+', 'aa-plus');
    plus.setAttribute('aria-label', 'Add automation lane');
    row.append(parBtn, plus);
    head.append(devBtn, row);
    const body = aaEl('div', 'aa-body');
    const cv = aaEl('canvas', 'aa-canvas');
    body.appendChild(cv);
    el.append(head, body);
    const lane = { track: ts.track, target, pts: [], el, head, devBtn, parBtn, body, cv, c2d: cv.getContext('2d'), w: 0, h: AA_LANE_H, dpr: 1, sel: null, g: null, seq: 0, want: null, dev: null, lastTap: null, read: null };
    devBtn.addEventListener('click', () => { setActive(lane); openDevices(lane); });
    parBtn.addEventListener('click', () => { setActive(lane); openParams(lane, lane.dev || (lane.target && lane.target.devKey)); });
    plus.addEventListener('click', () => {
      const nl = addLane(ts, null);
      nl.want = null;
      const used = new Set(ts.lanes.map((l) => (l.target ? l.target.key : '')));
      nl.target = (ts.targets || []).find((t) => t.has && !used.has(t.key)) || null;
      syncHead(nl);
      loadPoints(nl);
      setActive(nl);
      if (!nl.target) openDevices(nl);
      size(nl);
    });
    bindCanvas(lane);
    ts.lanes.push(lane);
    ts.el.appendChild(el);
    if (lane.ro) lane.ro.observe(body);
    syncHead(lane);
    return lane;
  }

  function removeLane(lane) {
    if (!lane) return;
    const ts = trackState(lane.track);
    if (ts.lanes.length < 2) return;
    ts.lanes.splice(ts.lanes.indexOf(lane), 1);
    if (lane.ro) lane.ro.disconnect();
    if (active === lane) setActive(null);
    lane.el.remove();
  }

  function syncHead(lane) {
    const tg = lane.target;
    lane.devBtn.textContent = tg ? tg.devName : lane.dev ? lane.devLabel || 'DEVICE' : 'DEVICE';
    lane.parBtn.textContent = tg ? tg.name : 'PARAMETER';
    lane.parBtn.classList.toggle('has-auto', !!(tg && tg.has));
    lane.parBtn.classList.toggle('is-over', !!(tg && tg.over));
    if (lane === active) syncBar();
  }

  function setTarget(lane, tg) {
    lane.target = tg;
    lane.dev = tg ? tg.devKey : null;
    lane.sel = null;
    lane.pts = [];
    syncHead(lane);
    loadPoints(lane);
  }

  // ---- choosers ----
  function listSheet(title, rows) {
    const box = aaEl('div', 'aa-list');
    let h = null;
    rows.forEach((r) => {
      const b = aaBtn('', 'aa-list-row' + (r.active ? ' is-active' : '') + (r.over ? ' is-over' : ''), () => { if (h) h.close(); r.fn(); });
      b.append(aaEl('span', 'aa-dot' + (r.dot ? ' is-on' : '')), aaEl('span', 'aa-list-name', r.label));
      box.appendChild(b);
    });
    if (!rows.length) box.appendChild(aaEl('div', 'aa-list-note', 'Nothing to automate on this track'));
    h = openSheet({ title, content: box });
    return h;
  }

  function openDevices(lane) {
    const ts = trackState(lane.track);
    loadTargets(ts, true).then((list) => {
      const devs = [];
      const seen = new Map();
      list.forEach((t) => {
        let d = seen.get(t.devKey);
        if (!d) { d = { dev: t.devKey, name: t.devName, has: false, over: false }; seen.set(t.devKey, d); devs.push(d); }
        if (t.has) d.has = true;
        if (t.over) d.over = true;
      });
      const cur = lane.target ? lane.target.devKey : lane.dev;
      devs.sort((a, b) => (b.has ? 1 : 0) - (a.has ? 1 : 0));
      listSheet('DEVICE', devs.map((d) => ({ label: d.name, dot: d.has, over: d.over, active: d.dev === cur, fn: () => { lane.dev = d.dev; lane.devLabel = d.name; openParams(lane, d.dev); } })));
    });
  }

  function openParams(lane, dev) {
    const ts = trackState(lane.track);
    loadTargets(ts).then((list) => {
      if (dev == null) { openDevices(lane); return; }
      const ps = list.filter((t) => t.devKey === dev);
      ps.sort((a, b) => (b.has ? 1 : 0) - (a.has ? 1 : 0));
      const cur = lane.target ? lane.target.key : '';
      const title = ps.length ? ps[0].devName : 'PARAMETER';
      const rowsOf = (arr) => arr.map((t) => ({ label: t.name, dot: t.has, over: t.over, active: t.key === cur, fn: () => setTarget(lane, t) }));
      // Long parameter lists (SYNTH, AUDIO FX) are chosen group first; automated ones lead.
      const groups = [];
      const byGroup = new Map();
      ps.forEach((t) => {
        const g = t.group || '';
        if (!byGroup.has(g)) { byGroup.set(g, []); groups.push(g); }
        byGroup.get(g).push(t);
      });
      if (ps.length <= 28 || groups.length < 2) { listSheet(title, rowsOf(ps)); return; }
      const rows = [];
      const auto = ps.filter((t) => t.has);
      if (auto.length) rows.push({ label: 'AUTOMATED', dot: true, over: auto.some((t) => t.over), active: false, fn: () => listSheet(title + ' · AUTOMATED', rowsOf(auto)) });
      groups.forEach((g) => {
        const arr = byGroup.get(g);
        rows.push({
          label: g || 'OTHER',
          dot: arr.some((t) => t.has),
          over: arr.some((t) => t.over),
          active: arr.some((t) => t.key === cur),
          fn: () => listSheet(`${title} · ${g || 'OTHER'}`, rowsOf(arr)),
        });
      });
      listSheet(title, rows);
    });
  }

  function openShapes() {
    const lane = active;
    if (!lane || !lane.target) { toast('Choose a parameter first'); return; }
    const s = timeSel(lane.track);
    if (!s) { toast('Select a time range first'); return; }
    let cycles = 1;
    const box = aaEl('div', 'aa-list');
    const cyc = aaEl('div', 'aa-cycles');
    cyc.appendChild(aaEl('span', 'aa-cycles-lbl', 'CYCLES'));
    const cb = [1, 2, 4, 8, 16].map((n) => {
      const b = aaBtn(String(n), 'aa-bar-btn' + (n === 1 ? ' is-active' : ''), () => { cycles = n; cb.forEach((x) => x.classList.toggle('is-active', x === b)); });
      cyc.appendChild(b);
      return b;
    });
    box.appendChild(cyc);
    let h = null;
    [['up', 'RAMP UP'], ['down', 'RAMP DOWN'], ['tri', 'TRIANGLE'], ['sine', 'SINE'], ['square', 'SQUARE']].forEach(([k, label]) => {
      const b = aaBtn('', 'aa-list-row', () => {
        if (h) h.close();
        lane.pts = aaShape(lane.pts, s.b0, s.b1, k, cycles, lane.target.steps, fallback(lane));
        commit(lane);
      });
      b.append(aaShapeIcon(k), aaEl('span', 'aa-list-name', label));
      box.appendChild(b);
    });
    h = openSheet({ title: 'SHAPES', content: box });
  }

  const fallback = (lane) => {
    const v = lane.target && Number.isFinite(lane.target.value) ? lane.target.value : 0.5;
    return aaClamp(v, 0, 1);
  };

  // ---- bar actions ----
  function need() {
    if (!active) return null;
    if (!active.target) { toast('Choose a parameter first'); return null; }
    return active;
  }
  function doDelete() {
    const lane = need();
    if (!lane) return;
    const s = timeSel(lane.track);
    if (lane.sel && lane.sel.type === 'pt' && lane.pts[lane.sel.i]) {
      lane.pts.splice(lane.sel.i, 1);
      lane.sel = null;
    } else if (s) {
      if (!lane.pts.length) return;
      // Points inside go; the envelope outside the range keeps its shape.
      lane.pts = aaSplice(lane.pts, s.b0, s.b1, [], lane.target.steps, fallback(lane));
    } else { toast('Select a breakpoint or a time range'); return; }
    commit(lane);
  }
  function doCopy() {
    const lane = need();
    if (!lane || !lane.pts.length) return false;
    const s = timeSel(lane.track);
    const b0 = s ? s.b0 : 0;
    const b1 = s ? s.b1 : Math.max(lane.pts[lane.pts.length - 1].t, AUTO_EPS * 4);
    const st = lane.target.steps;
    const pts = [{ t: 0, v: aaValueAt(lane.pts, b0, st), c: 0 }];
    lane.pts.forEach((p) => { if (p.t > b0 && p.t < b1) pts.push({ t: p.t - b0, v: p.v, c: p.c || 0 }); });
    pts.push({ t: b1 - b0, v: aaValueAt(lane.pts, b1, st), c: 0 });
    const before = lane.pts.filter((p) => p.t <= b0).pop();
    if (before) pts[0].c = before.c || 0;
    aaClip = { len: b1 - b0, pts };
    syncBar();
    toast('Automation copied');
    return true;
  }
  function pasteAt(lane, at) {
    if (!aaClip) return;
    const inner = aaClip.pts.map((p) => ({ t: at + p.t, v: p.v, c: p.c }));
    lane.pts = aaSplice(lane.pts, at, at + aaClip.len, inner, lane.target.steps, fallback(lane));
    commit(lane);
  }
  function doPaste() {
    const lane = need();
    if (!lane || !aaClip) return;
    const s = timeSel(lane.track);
    pasteAt(lane, s ? s.b0 : snap(ctx.getPlayheadBeats ? +ctx.getPlayheadBeats() || 0 : 0));
  }
  function doDuplicate() {
    const lane = need();
    if (!lane) return;
    const s = timeSel(lane.track);
    if (!s) { toast('Select a time range first'); return; }
    const keep = aaClip;
    if (doCopy()) pasteAt(lane, s.b1);
    aaClip = keep || aaClip;
    syncBar();
  }
  function doClear() {
    const lane = need();
    if (!lane) return;
    lane.pts = [];
    lane.sel = null;
    commit(lane);
  }
  function doReenable() {
    const lane = active;
    if (!lane || !lane.target) return;
    Promise.resolve(api.reenable(lane.target)).then(() => { refreshStates(); aaRefreshBadges(true); });
  }

  // ---- drawing ----
  function size(lane) {
    const w = Math.max(0, Math.floor(lane.body.clientWidth));
    const dpr = Math.max(1, Math.min(3, window.devicePixelRatio || 1));
    if (w === lane.w && dpr === lane.dpr && lane.cv.width) return false;
    lane.w = w;
    lane.dpr = dpr;
    lane.cv.width = Math.max(1, Math.round(w * dpr));
    lane.cv.height = Math.round(AA_LANE_H * dpr);
    lane.cv.style.height = AA_LANE_H + 'px';
    draw(lane);
    return true;
  }
  const xOf = (t) => (t - view.beat0) * view.pxPerBeat;
  const tOf = (x) => view.beat0 + x / view.pxPerBeat;
  const yOf = (v) => AA_PAD + (1 - v) * (AA_LANE_H - 2 * AA_PAD);
  const vOf = (y) => aaClamp(1 - (y - AA_PAD) / (AA_LANE_H - 2 * AA_PAD), 0, 1);

  // Path along one segment (curved, and in stairs for stepped targets), clipped to the visible width.
  function segTo(c, a, b, steps, w) {
    const xa = xOf(a.t);
    const xb = xOf(b.t);
    if (xb - xa < 1 || (!steps && (!a.c || xb - xa < 3))) { c.lineTo(xb, yOf(aaSnapV(b.v, steps))); return; }
    const from = Math.max(xa, -4);
    const to = Math.min(xb, w + 4);
    const n = Math.max(1, Math.ceil((to - from) / 2));
    let pv = null;
    for (let k = 0; k <= n; k++) {
      const x = from + ((to - from) * k) / n;
      const v = aaSnapV(a.v + (b.v - a.v) * autoCurve((x - xa) / (xb - xa), a.c || 0), steps);
      if (steps && pv != null && v !== pv) c.lineTo(x, yOf(pv));
      c.lineTo(x, yOf(v));
      pv = v;
    }
  }

  function draw(lane) {
    if (!visible || !lane.w || !lane.cv.width) return;
    const c = lane.c2d;
    const w = lane.w;
    const h = AA_LANE_H;
    c.setTransform(lane.dpr, 0, 0, lane.dpr, 0, 0);
    c.clearRect(0, 0, w, h);
    c.fillStyle = lane === active ? '#141b21' : '#10161b';
    c.fillRect(0, 0, w, h);
    const ppb = view.pxPerBeat;
    const t0 = Math.max(0, tOf(0));
    const t1 = tOf(w);
    // grid
    const gb = grid();
    const steps = [];
    if (gb > 0 && gb * ppb >= 9) steps.push([gb, 'rgba(255,255,255,0.045)']);
    if (ppb >= 9) steps.push([1, 'rgba(255,255,255,0.08)']);
    steps.push([ppb * 4 >= 14 ? 4 : ppb * 16 >= 14 ? 16 : 64, 'rgba(255,255,255,0.16)']);
    steps.forEach(([st, col]) => {
      c.fillStyle = col;
      for (let t = Math.floor(t0 / st) * st; t <= t1; t += st) {
        const x = Math.round(xOf(t));
        if (x >= 0) c.fillRect(x, 0, 1, h);
      }
    });
    c.fillStyle = 'rgba(255,255,255,0.05)';
    c.fillRect(0, Math.round(yOf(0.5)), w, 1);
    if (view.beat0 < 0) { c.fillStyle = 'rgba(0,0,0,0.35)'; c.fillRect(0, 0, xOf(0), h); }
    // time selection
    const s = timeSel(lane.track);
    if (s) {
      const xa = xOf(s.b0);
      const xb = xOf(s.b1);
      c.fillStyle = 'rgba(43,166,225,0.16)';
      c.fillRect(xa, 0, xb - xa, h);
      c.fillStyle = 'rgba(139,202,243,0.7)';
      c.fillRect(Math.round(xa), 0, 1, h);
      c.fillRect(Math.round(xb), 0, 1, h);
    }
    const tg = lane.target;
    if (!tg) {
      c.fillStyle = '#8a9ba8';
      c.font = '12px system-ui, sans-serif';
      c.textBaseline = 'middle';
      c.fillText('Choose a device and a parameter', 10, h / 2);
      return;
    }
    const pts = lane.pts;
    const col = tg.over ? AA_COL_OVER : AA_COL;
    const st = tg.steps || 0;
    if (!pts.length) {
      const v = fallback(lane);
      c.strokeStyle = col;
      c.globalAlpha = 0.55;
      c.setLineDash([5, 4]);
      c.lineWidth = 1.5;
      c.beginPath();
      c.moveTo(0, yOf(v));
      c.lineTo(w, yOf(v));
      c.stroke();
      c.setLineDash([]);
      c.globalAlpha = 1;
    } else {
      c.beginPath();
      c.moveTo(-2, yOf(pts[0].v));
      c.lineTo(Math.max(-2, xOf(pts[0].t)), yOf(pts[0].v));
      for (let i = 0; i < pts.length - 1; i++) {
        const a = pts[i];
        const b = pts[i + 1];
        const xa = xOf(a.t);
        const xb = xOf(b.t);
        if (xb < -2 || xa > w + 2) { c.lineTo(aaClamp(xb, -4, w + 4), yOf(b.v)); continue; }
        segTo(c, a, b, st, w);
      }
      const lastP = pts[pts.length - 1];
      c.lineTo(w + 2, yOf(lastP.v));
      c.strokeStyle = col;
      c.lineWidth = 2;
      c.lineJoin = 'round';
      c.stroke();
      c.lineTo(w + 2, h);
      c.lineTo(-2, h);
      c.closePath();
      c.globalAlpha = 0.13;
      c.fillStyle = col;
      c.fill();
      c.globalAlpha = 1;
      // selected segment
      if (lane.sel && lane.sel.type === 'seg' && pts[lane.sel.i + 1]) {
        const a = pts[lane.sel.i];
        const b = pts[lane.sel.i + 1];
        c.strokeStyle = '#ffffff';
        c.lineWidth = 3;
        c.beginPath();
        const xa = Math.max(xOf(a.t), -4);
        c.moveTo(xa, yOf(xa > -4 ? aaSnapV(a.v, st) : aaValueAt(pts, tOf(xa), st)));
        segTo(c, a, b, st, w);
        c.stroke();
      }
      for (let i = 0; i < pts.length; i++) {
        const x = xOf(pts[i].t);
        if (x < -8 || x > w + 8) continue;
        const selP = lane.sel && lane.sel.type === 'pt' && lane.sel.i === i;
        c.beginPath();
        c.arc(x, yOf(pts[i].v), selP ? 6 : 4, 0, Math.PI * 2);
        c.fillStyle = selP ? '#ffffff' : '#10161b';
        c.fill();
        c.lineWidth = 2;
        c.strokeStyle = selP ? '#ffffff' : col;
        c.stroke();
      }
    }
    // playhead
    const ph = ctx.getPlayheadBeats ? +ctx.getPlayheadBeats() : NaN;
    if (Number.isFinite(ph)) {
      const x = Math.round(xOf(ph));
      if (x >= 0 && x <= w) { c.fillStyle = 'rgba(255,255,255,0.75)'; c.fillRect(x, 0, 1, h); }
    }
    // read-out
    if (lane.read) {
      const txt = lane.read.text;
      c.font = '700 12px system-ui, sans-serif';
      c.textBaseline = 'middle';
      const tw = c.measureText(txt).width + 12;
      let bx = lane.read.x + 12;
      if (bx + tw > w - 2) bx = lane.read.x - 12 - tw;
      bx = aaClamp(bx, 2, Math.max(2, w - tw - 2));
      const by = aaClamp(lane.read.y - 30, 2, h - 22);
      c.fillStyle = 'rgba(8,12,15,0.92)';
      c.fillRect(bx, by, tw, 20);
      c.strokeStyle = col;
      c.lineWidth = 1;
      c.strokeRect(bx + 0.5, by + 0.5, tw - 1, 19);
      c.fillStyle = '#eefdff';
      c.fillText(txt, bx + 6, by + 10.5);
    }
  }

  const drawAll = () => tracks.forEach((ts) => ts.lanes.forEach(draw));
  const readText = (lane, t, v) => `${lane.target.fmt ? lane.target.fmt(v) : Math.round(v * 100) + '%'}  ${aaBarBeat(t)}`;
  const quant = (lane, v) => {
    const n = lane.target && lane.target.steps;
    return n > 1 ? Math.round(v * (n - 1)) / (n - 1) : v;
  };

  // ---- gestures ----
  function hit(lane, x, y) {
    const pts = lane.pts;
    let best = -1;
    let bd = AA_HIT * AA_HIT;
    for (let i = 0; i < pts.length; i++) {
      const dx = xOf(pts[i].t) - x;
      const dy = yOf(pts[i].v) - y;
      const d = dx * dx + dy * dy;
      if (d < bd) { bd = d; best = i; }
    }
    if (best >= 0) return { type: 'pt', i: best };
    const s = timeSel(lane.track);
    const t = tOf(x);
    if (s && t >= s.b0 && t <= s.b1) return { type: 'range', s };
    for (let i = 0; i < pts.length - 1; i++) {
      if (t >= pts[i].t && t <= pts[i + 1].t) {
        const v = aaValueAt(pts, t, lane.target && lane.target.steps);
        if (Math.abs(yOf(v) - y) <= AA_SEG_HIT) return { type: 'seg', i };
        break;
      }
    }
    return null;
  }

  function bindCanvas(lane) {
    const cv = lane.cv;
    const pos = (e) => {
      const r = cv.getBoundingClientRect();
      return { x: e.clientX - r.left, y: e.clientY - r.top };
    };
    const end = (g) => {
      lane.g = null;
      lane.read = null;
      try { cv.releasePointerCapture(g.id); } catch (_) { /* released */ }
    };

    cv.addEventListener('pointerdown', (e) => {
      if (e.pointerType === 'mouse' && e.button !== 0) return;
      const p = pos(e);
      const g = lane.g;
      if (g) {
        // Second finger on a held segment bends it.
        if (g.captured && (g.type === 'seg' || g.type === 'bend') && g.id2 == null && e.pointerId !== g.id) {
          g.type = 'bend';
          g.id2 = e.pointerId;
          g.y2 = p.y;
          g.yb = (g.ly + p.y) / 2;
          g.c0 = lane.pts[g.i] ? lane.pts[g.i].c || 0 : 0;
          lane.pts = aaCopyPts(g.orig);
          e.stopPropagation();
          try { cv.setPointerCapture(e.pointerId); } catch (_) { /* no capture */ }
        }
        return;
      }
      setActive(lane);
      const ng = { id: e.pointerId, x0: p.x, y0: p.y, lx: p.x, ly: p.y, t0: performance.now(), moved: false, captured: false, type: 'tap', orig: aaCopyPts(lane.pts), id2: null };
      if (lane.target) {
        if (tool === 'draw') {
          ng.type = 'draw';
          ng.cells = new Map();
          ng.captured = true;
        } else {
          const h = hit(lane, p.x, p.y);
          if (h) {
            ng.captured = true;
            ng.type = h.type === 'seg' && curveMode ? 'bend' : h.type;
            ng.i = h.i;
            ng.s = h.s;
            if (ng.type === 'bend') { ng.yb = p.y; ng.c0 = lane.pts[h.i].c || 0; }
          }
        }
      }
      lane.g = ng;
      if (ng.captured) {
        e.stopPropagation();
        try { cv.setPointerCapture(e.pointerId); } catch (_) { /* no capture */ }
        if (ng.type === 'draw') move(ng, p);
      }
    });

    function move(g, p) {
      const tg = lane.target;
      const st = tg.steps || 0;
      if (g.type === 'pt') {
        const pts = lane.pts;
        const i = g.i;
        const lo = i > 0 ? pts[i - 1].t + AUTO_EPS : 0;
        const hi = i < pts.length - 1 ? pts[i + 1].t - AUTO_EPS : Infinity;
        const og = g.orig[i];
        const t = aaClamp(snap(og.t + (p.x - g.x0) / view.pxPerBeat), lo, Math.max(lo, hi));
        const v = quant(lane, aaClamp(og.v - (p.y - g.y0) / (AA_LANE_H - 2 * AA_PAD), 0, 1));
        pts[i].t = t;
        pts[i].v = v;
        lane.sel = { type: 'pt', i };
        lane.read = { x: xOf(t), y: yOf(v), text: readText(lane, t, v) };
      } else if (g.type === 'seg') {
        const dv = -(p.y - g.y0) / (AA_LANE_H - 2 * AA_PAD);
        const a = g.orig[g.i];
        const b = g.orig[g.i + 1];
        const d = aaClamp(dv, -Math.min(a.v, b.v), 1 - Math.max(a.v, b.v));
        lane.pts[g.i].v = quant(lane, a.v + d);
        lane.pts[g.i + 1].v = quant(lane, b.v + d);
        lane.sel = { type: 'seg', i: g.i };
        lane.read = { x: p.x, y: yOf(lane.pts[g.i].v), text: `${tg.fmt(lane.pts[g.i].v)} > ${tg.fmt(lane.pts[g.i + 1].v)}` };
      } else if (g.type === 'bend') {
        const a = g.orig[g.i];
        const b = g.orig[g.i + 1];
        if (!a || !b) return;
        const y = g.id2 != null ? (g.ly + g.y2) / 2 : p.y;
        const dir = (autoCurve(0.5, 0.5) >= 0.5 ? 1 : -1) * (b.v >= a.v ? 1 : -1);
        const c = aaClamp(g.c0 + (dir * (g.yb - y)) / 60, -1, 1);
        lane.pts[g.i].c = Math.abs(c) < 0.03 ? 0 : c;
        lane.sel = { type: 'seg', i: g.i };
        lane.read = { x: p.x, y: p.y, text: `CURVE ${Math.round(lane.pts[g.i].c * 100)}` };
      } else if (g.type === 'range') {
        const dv = -(p.y - g.y0) / (AA_LANE_H - 2 * AA_PAD);
        lane.pts = aaRangeLevel(g.orig, g.s.b0, g.s.b1, dv, st, fallback(lane));
        lane.sel = null;
        const v = aaValueAt(lane.pts, (g.s.b0 + g.s.b1) / 2, st);
        lane.read = { x: p.x, y: yOf(v), text: tg.fmt(v) };
      } else if (g.type === 'draw') {
        const gb = grid() || 0.25;
        const k = Math.max(0, Math.floor(tOf(p.x) / gb));
        const v = quant(lane, vOf(p.y));
        if (g.lk != null && Math.abs(k - g.lk) > 1) {
          const dir = k > g.lk ? 1 : -1;
          for (let j = g.lk + dir; j !== k; j += dir) g.cells.set(j, quant(lane, g.lv + ((v - g.lv) * (j - g.lk)) / (k - g.lk)));
        }
        g.cells.set(k, v);
        g.lk = k;
        g.lv = v;
        lane.pts = aaPaint(g.orig, g.cells, gb, st, fallback(lane));
        lane.sel = null;
        lane.read = { x: p.x, y: p.y, text: readText(lane, k * gb, v) };
        g.moved = true;
      }
      draw(lane);
    }

    cv.addEventListener('pointermove', (e) => {
      const g = lane.g;
      if (!g) return;
      const p = pos(e);
      if (e.pointerId === g.id2) {
        g.y2 = p.y;
        e.stopPropagation();
        g.moved = true;
        move(g, { x: g.lx, y: g.ly });
        return;
      }
      if (e.pointerId !== g.id) return;
      g.lx = p.x;
      g.ly = p.y;
      if (!g.moved && Math.hypot(p.x - g.x0, p.y - g.y0) > (g.captured ? 5 : AA_TAP_PX)) g.moved = true;
      if (!g.captured) return;
      e.stopPropagation();
      if (g.moved) move(g, p);
    });

    const up = (e) => {
      const g = lane.g;
      if (!g) return;
      if (e.pointerId === g.id2) {
        g.id2 = null;
        e.stopPropagation();
        return;
      }
      if (e.pointerId !== g.id) return;
      const p = pos(e);
      end(g);
      if (g.captured) e.stopPropagation();
      const now = performance.now();
      if (g.moved && g.captured) {
        commit(lane);
        return;
      }
      if (g.moved || now - g.t0 > AA_TAP_MS * 1.6) { draw(lane); return; }
      if (!lane.target) { toast('Choose a parameter first'); return; }
      if (g.type === 'pt') {
        const lt = lane.lastTap;
        if (lt && lt.i === g.i && now - lt.at < AA_TAP_MS) {
          lane.lastTap = null;
          lane.pts.splice(g.i, 1);
          lane.sel = null;
          commit(lane);
          return;
        }
        lane.lastTap = { i: g.i, at: now };
        lane.sel = { type: 'pt', i: g.i };
        const pt = lane.pts[g.i];
        lane.read = { x: xOf(pt.t), y: yOf(pt.v), text: readText(lane, pt.t, pt.v) };
        draw(lane);
        lane.read = null;
        return;
      }
      if (g.type === 'seg' || g.type === 'bend') {
        lane.sel = { type: 'seg', i: g.i };
        draw(lane);
        return;
      }
      // tap on empty: new breakpoint
      const t = snap(tOf(p.x));
      const v = quant(lane, vOf(p.y));
      const pts = lane.pts;
      let at = pts.findIndex((q) => Math.abs(q.t - t) < AUTO_EPS);
      if (at >= 0) pts[at].v = v;
      else {
        at = pts.findIndex((q) => q.t > t);
        if (at < 0) at = pts.length;
        pts.splice(at, 0, { t, v, c: 0 });
      }
      lane.sel = { type: 'pt', i: at };
      lane.lastTap = { i: at, at: now - AA_TAP_MS };
      commit(lane);
    };
    cv.addEventListener('pointerup', up);
    cv.addEventListener('pointercancel', (e) => {
      const g = lane.g;
      if (!g || (e.pointerId !== g.id && e.pointerId !== g.id2)) return;
      end(g);
      lane.pts = g.orig;
      draw(lane);
    });
    // A captured gesture keeps the page and the arrangement from scrolling.
    const guard = (e) => {
      if (lane.g && lane.g.captured) {
        if (e.cancelable) e.preventDefault();
        e.stopPropagation();
      }
    };
    cv.addEventListener('touchstart', guard, { passive: false });
    cv.addEventListener('touchmove', guard, { passive: false });
    cv.addEventListener('touchend', (e) => { if (lane.g && lane.g.captured) e.stopPropagation(); });
    cv.addEventListener('contextmenu', (e) => e.preventDefault());
    if (typeof ResizeObserver === 'function') lane.ro = new ResizeObserver(() => size(lane));
  }

  // ---- refresh ----
  function refreshStates() {
    tracks.forEach((ts) => {
      if (!ts.el.isConnected) return;
      loadTargets(ts, true);
    });
  }
  function reloadPoints() {
    tracks.forEach((ts) => {
      if (!ts.el.isConnected) return;
      ts.lanes.forEach((l) => { if (!l.g) loadPoints(l); });
    });
  }

  function frame(now) {
    raf = 0;
    if (destroyed || !visible) return;
    raf = requestAnimationFrame(frame);
    const ph = ctx.getPlayheadBeats ? +ctx.getPlayheadBeats() : NaN;
    const px = Number.isFinite(ph) ? Math.round(xOf(ph)) : -1;
    const moving = px !== lastPlay;
    if (moving) {
      lastPlay = px;
      tracks.forEach((ts) => { if (ts.el.isConnected) ts.lanes.forEach((l) => { if (!l.g) draw(l); }); });
    }
    // Envelopes written while the song runs (recorded moves) and override states are re-read.
    if (now - lastPoll > (moving ? 500 : 1500)) {
      lastPoll = now;
      Promise.resolve(api.revision()).then((rev) => {
        if (destroyed || rev === frame.rev) return;
        frame.rev = rev;
        refreshStates();
        reloadPoints();
      }, () => {});
    }
  }

  const handle = {
    rowsFor(track) {
      if (destroyed || track == null || track < 0) return null;
      const ts = trackState(track);
      ts.el.hidden = !visible;
      if (visible) {
        loadTargets(ts);
        requestAnimationFrame(() => ts.lanes.forEach((l) => { if (!size(l)) draw(l); }));
      }
      return ts.el;
    },
    setVisible(on) {
      on = !!on;
      if (on === visible) return;
      visible = on;
      tracks.forEach((ts) => { ts.el.hidden = !on; });
      if (on) {
        handle.refresh();
        if (!raf) raf = requestAnimationFrame(frame);
      } else if (raf) { cancelAnimationFrame(raf); raf = 0; }
    },
    isVisible: () => visible,
    refresh() {
      if (destroyed) return;
      // Rows of deleted tracks are dropped.
      const live = ctx.tracks ? new Set((ctx.tracks() || []).map((t) => t.index)) : null;
      if (live && live.size) tracks.forEach((ts, k) => {
        if (!live.has(k)) {
          if (active && active.track === k) setActive(null);
          ts.lanes.forEach((l) => { if (l.ro) l.ro.disconnect(); });
          ts.el.remove();
          tracks.delete(k);
        }
      });
      if (visible) {
        refreshStates();
        reloadPoints();
        tracks.forEach((ts) => ts.lanes.forEach((l) => { if (!size(l)) draw(l); }));
      }
      aaRefreshBadges(true);
    },
    setView(v) {
      if (!v) return;
      const b = Number.isFinite(v.beat0) ? v.beat0 : view.beat0;
      const p = v.pxPerBeat > 0 ? v.pxPerBeat : view.pxPerBeat;
      if (b === view.beat0 && p === view.pxPerBeat) return;
      view = { beat0: b, pxPerBeat: p };
      if (visible) drawAll();
    },
    // Opens (or focuses) the lane of a parameter and scrolls it into view.
    show(target) {
      if (!target || target.track == null) return;
      if (!visible) {
        if (ctx.setAutoVisible) ctx.setAutoVisible(true);
        handle.setVisible(true);
      }
      const key = autoKey(target);
      const ts = trackState(target.track);
      let lane = ts.lanes.find((l) => l.target && l.target.key === key) || ts.lanes.find((l) => !l.target || !l.target.has);
      if (!lane) lane = addLane(ts, null);
      lane.want = key;
      loadTargets(ts, true).then(() => {
        setActive(lane);
        size(lane);
        if (ts.el.isConnected && lane.el.scrollIntoView) lane.el.scrollIntoView({ block: 'center', behavior: 'smooth' });
      });
    },
    // Actions of the active lane, for a shared action bar.
    actions() {
      if (!active) return [];
      return [
        { id: 'delete', label: 'DELETE', run: doDelete },
        { id: 'copy', label: 'COPY', run: doCopy },
        { id: 'paste', label: 'PASTE', run: doPaste, disabled: !aaClip },
        { id: 'duplicate', label: 'DUPLICATE', run: doDuplicate },
        { id: 'clear', label: 'CLEAR ENVELOPE', run: doClear },
        { id: 'shapes', label: 'SHAPES', run: openShapes },
      ];
    },
    anyOverridden: () => api.anyOverridden(),
    reenable() {
      return Promise.resolve(api.reenable(null)).then(() => { refreshStates(); aaRefreshBadges(true); });
    },
    destroy() {
      destroyed = true;
      if (raf) cancelAnimationFrame(raf);
      tracks.forEach((ts) => {
        ts.lanes.forEach((l) => { if (l.ro) l.ro.disconnect(); });
        ts.el.remove();
      });
      tracks.clear();
      bar.remove();
      if (aaInst === handle) aaInst = null;
    },
  };
  aaInst = handle;
  syncBar();
  return handle;
}

function aaShapeIcon(kind) {
  const cv = aaEl('canvas', 'aa-shape-ico');
  const dpr = Math.max(1, Math.min(3, window.devicePixelRatio || 1));
  cv.width = 36 * dpr;
  cv.height = 20 * dpr;
  const c = cv.getContext('2d');
  c.scale(dpr, dpr);
  c.strokeStyle = AA_COL;
  c.lineWidth = 2;
  c.beginPath();
  const P = { up: [[2, 18], [34, 2]], down: [[2, 2], [34, 18]], tri: [[2, 18], [18, 2], [34, 18]], square: [[2, 2], [18, 2], [18, 18], [34, 18]] }[kind];
  if (P) P.forEach(([x, y], i) => (i ? c.lineTo(x, y) : c.moveTo(x, y)));
  else for (let i = 0; i <= 32; i++) { const x = 2 + i; const y = 10 - 8 * Math.sin((i / 32) * 2 * Math.PI); if (i) c.lineTo(x, y); else c.moveTo(x, y); }
  c.stroke();
  return cv;
}

// ---- automation indicators on controls ----

function aaRefreshBadges(now) {
  if (aaBadgeTimer) { clearTimeout(aaBadgeTimer); aaBadgeTimer = 0; }
  if (!aaBadges.size && !aaReenableBtns.size) return;
  const run = () => {
    aaBadgeTimer = 0;
    const api = aaBadgeApi;
    for (const b of aaBadges) if (!b.el.isConnected && b.seen) aaBadges.delete(b);
    for (const b of aaReenableBtns) if (!b.isConnected && b._aaSeen) aaReenableBtns.delete(b);
    if (!api) { aaBadgeTimer = setTimeout(run, 1500); return; }
    const jobs = [];
    const byTrack = new Map();
    for (const b of aaBadges) {
      if (!b.el.isConnected) continue;
      b.seen = true;
      if (!byTrack.has(b.target.track)) byTrack.set(b.target.track, []);
      byTrack.get(b.target.track).push(b);
    }
    byTrack.forEach((list, track) => {
      jobs.push(Promise.resolve(api.states(track)).then((map) => {
        list.forEach((b) => {
          const s = (map && map.get(b.key)) || null;
          b.apply(!!(s && s.has), !!(s && s.over));
        });
      }, () => {}));
    });
    jobs.push(Promise.resolve(api.anyOverridden()).then((on) => {
      for (const b of aaReenableBtns) {
        if (b.isConnected) b._aaSeen = true;
        b.classList.toggle('is-lit', !!on);
        b.classList.toggle('is-active', !!on);
        b.setAttribute('aria-pressed', String(!!on));
      }
    }, () => {}));
    Promise.all(jobs).then(() => {
      if (!aaBadgeTimer && (aaBadges.size || aaReenableBtns.size)) aaBadgeTimer = setTimeout(run, 1000);
    });
  };
  if (now) run();
  else aaBadgeTimer = setTimeout(run, 60);
}

// Marks a control with its automation state: dot when its parameter has an envelope, greyed dot while
// overridden. Long-press offers "Show automation". target: see autoTarget* in daw-auto-api.js.
export function autoBadge(el, target) {
  if (!el || !target) return { update() {}, setTarget() {}, destroy() {} };
  aaStyle();
  const dot = aaEl('span', 'aa-badge');
  dot.hidden = true;
  dot.setAttribute('aria-hidden', 'true');
  const pos = el.isConnected ? getComputedStyle(el).position : el.style.position;
  if (!pos || pos === 'static') el.classList.add('aa-badge-host');
  el.appendChild(dot);
  const rec = {
    el,
    target,
    key: autoKey(target),
    seen: false,
    apply(has, over) {
      dot.hidden = !has;
      dot.classList.toggle('is-over', over);
      el.classList.toggle('is-automated', has);
      el.classList.toggle('is-auto-over', has && over);
    },
  };
  aaBadges.add(rec);

  let timer = 0;
  let sx = 0;
  let sy = 0;
  let fired = false;
  const cancel = () => { if (timer) { clearTimeout(timer); timer = 0; } };
  const down = (e) => {
    cancel();
    fired = false;
    sx = e.clientX;
    sy = e.clientY;
    timer = setTimeout(() => {
      timer = 0;
      fired = true;
      aaShowMenu(rec);
    }, 600);
  };
  const mv = (e) => { if (timer && Math.hypot(e.clientX - sx, e.clientY - sy) > 7) cancel(); };
  const click = (e) => { if (fired) { fired = false; e.preventDefault(); e.stopPropagation(); } };
  const ctxm = (e) => e.preventDefault();
  el.addEventListener('pointerdown', down);
  el.addEventListener('pointermove', mv);
  el.addEventListener('pointerup', cancel);
  el.addEventListener('pointercancel', cancel);
  el.addEventListener('pointerleave', cancel);
  el.addEventListener('click', click, true);
  el.addEventListener('contextmenu', ctxm);
  aaRefreshBadges(false);
  return {
    update: () => aaRefreshBadges(false),
    setTarget(t) {
      rec.target = t;
      rec.key = autoKey(t);
      aaRefreshBadges(false);
    },
    destroy() {
      cancel();
      aaBadges.delete(rec);
      dot.remove();
      el.classList.remove('aa-badge-host', 'is-automated', 'is-auto-over');
      el.removeEventListener('pointerdown', down);
      el.removeEventListener('pointermove', mv);
      el.removeEventListener('pointerup', cancel);
      el.removeEventListener('pointercancel', cancel);
      el.removeEventListener('pointerleave', cancel);
      el.removeEventListener('click', click, true);
      el.removeEventListener('contextmenu', ctxm);
    },
  };
}

function aaShowMenu(rec) {
  const box = aaEl('div', 'aa-list');
  let h = null;
  box.appendChild(aaBtn('Show automation', 'aa-list-row', () => {
    if (h) h.close();
    autoShow(rec.target);
  }));
  if (rec.el.classList.contains('is-auto-over') && aaBadgeApi) {
    box.appendChild(aaBtn('Re-enable automation', 'aa-list-row', () => {
      if (h) h.close();
      Promise.resolve(aaBadgeApi.reenable(rec.target)).then(() => aaRefreshBadges(true));
    }));
  }
  h = openSheet({ title: 'AUTOMATION', content: box });
}

// Jumps to the automation lane of a parameter (shows the lanes when hidden).
export function autoShow(target) {
  if (aaInst && aaInst.show) aaInst.show(target);
}

// Binds the transport's re-enable button: lit while any parameter is overridden, tap gives control back to the envelopes.
export function autoBindReenable(btn) {
  if (!btn) return;
  aaReenableBtns.add(btn);
  btn.addEventListener('click', () => {
    const p = aaInst ? aaInst.reenable() : aaBadgeApi ? aaBadgeApi.reenable(null) : null;
    Promise.resolve(p).then(() => aaRefreshBadges(true));
  });
  aaRefreshBadges(false);
}

// Re-reads the automation indicators now (after an edit elsewhere).
export function autoRefreshBadges() {
  aaRefreshBadges(true);
}
