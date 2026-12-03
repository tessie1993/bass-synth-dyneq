// reference-style LFO section: point/curve graph editor with grid and drawing tools, shape preset browser,
// TYPE / MODE / RATE controls for LFO 1-10.

import { NUM_LFOS, lfoParam, lfoExtParam, lfoAuxParam, lfoSourceId } from './params.js';

const LFOED_MAX_POINTS = 64;
const LFOED_USER_KEY = 'bass-synth-lfo-shapes-v1';
const LFOED_PAD = 10;
const LFOED_TYPES = [
  [0, 'Normal'],
  [4, 'Path'],
  [1, 'Chaos: Lorenz'],
  [2, 'Chaos: Rossler'],
  [3, 'S&H'],
];
// [engine sync-div index, label, beats] from slow to fast
const LFOED_RATES = [
  [10, '8 Bars', 32],
  [0, '4 Bars', 16],
  [1, '2 Bars', 8],
  [2, '1 Bar', 4],
  [3, '1/2', 2],
  [4, '1/4', 1],
  [5, '1/8', 0.5],
  [7, '1/16', 0.25],
  [9, '1/32', 0.125],
  [11, '1/64', 0.0625],
];
const LFOED_SH_STEPS = 8;
const LFOED_TOOLS = [
  ['point', 'Point: drag points and curves, double-tap to add or remove'],
  ['flat', 'Flat: draw flat steps at the grid size'],
  ['up', 'Ramp Up: draw rising ramps at the grid size'],
  ['down', 'Ramp Down: draw falling ramps at the grid size'],
];

const _lfoedClamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));

export function lfoGraphBend(t, c) {
  if (!c) return t;
  const k = _lfoedClamp(c, -1, 1) * 0.96;
  const a = (1 - k) / (1 + k);
  return t / (t + a * (1 - t));
}

function _lfoedSeg(pts, i, x) {
  const a = pts[i];
  const b = pts[i + 1];
  const w = b.x - a.x;
  const t = w > 1e-9 ? _lfoedClamp((x - a.x) / w, 0, 1) : 1;
  return a.y + (b.y - a.y) * lfoGraphBend(t, a.c);
}

// Value at x; at a vertical edge the right-hand point wins unless `fromLeft`.
export function lfoGraphEval(pts, x, fromLeft) {
  const n = pts.length;
  let i = -1;
  for (let k = 0; k < n; k++) {
    if (fromLeft ? pts[k].x < x : pts[k].x <= x) i = k;
    else break;
  }
  if (i < 0) return pts[0].y;
  if (i >= n - 1) return pts[n - 1].y;
  return _lfoedSeg(pts, i, x);
}

// The part of the shape between a and b (x unchanged); cut segments get a refitted curve.
export function lfoGraphSlice(pts, a, b) {
  const out = [];
  for (let i = 0; i < pts.length - 1; i++) {
    const lo = Math.max(pts[i].x, a);
    const hi = Math.min(pts[i + 1].x, b);
    if (hi - lo <= 1e-9) continue;
    const ya = _lfoedSeg(pts, i, lo);
    const yb = _lfoedSeg(pts, i, hi);
    let c = 0;
    if (Math.abs(yb - ya) > 1e-6) {
      const m = _lfoedClamp((_lfoedSeg(pts, i, (lo + hi) / 2) - ya) / (yb - ya), 0.02, 0.98);
      c = _lfoedClamp((2 * m - 1) / 0.96, -1, 1);
    }
    out.push({ x: lo, y: ya, c }, { x: hi, y: yb, c: 0 });
  }
  return out;
}

// Sorted, clamped, without duplicate points; `simplify` also drops points inside flat runs.
export function lfoGraphNormalize(input, simplify) {
  let pts = [];
  let last = 0;
  for (let i = 0; i < input.length; i++) {
    const p = input[i];
    last = Math.max(last, _lfoedClamp(Number(p.x) || 0, 0, 1));
    const q = { x: last, y: _lfoedClamp(Number(p.y) || 0, 0, 1), c: _lfoedClamp(Number(p.c) || 0, -1, 1) };
    const prev = pts[pts.length - 1];
    if (prev && Math.abs(prev.x - q.x) < 1e-6 && Math.abs(prev.y - q.y) < 1e-6) {
      prev.c = q.c;
      continue;
    }
    const prev2 = pts[pts.length - 2];
    if (prev2 && Math.abs(prev2.x - q.x) < 1e-6 && Math.abs(prev.x - q.x) < 1e-6) {
      pts[pts.length - 1] = q;
      continue;
    }
    pts.push(q);
  }
  if (simplify) {
    const keep = [];
    for (let i = 0; i < pts.length; i++) {
      const a = keep[keep.length - 1];
      const b = pts[i + 1];
      if (a && b && Math.abs(a.y - pts[i].y) < 1e-6 && Math.abs(b.y - pts[i].y) < 1e-6) continue;
      keep.push(pts[i]);
    }
    pts = keep;
  }
  if (pts.length < 2) {
    const y = pts.length ? pts[0].y : 0;
    return [{ x: 0, y, c: 0 }, { x: 1, y, c: 0 }];
  }
  pts[0].x = 0;
  pts[pts.length - 1].x = 1;
  pts[pts.length - 1].c = 0;
  return pts;
}

// Replace everything between x0 and x1 with one segment from yA to yB.
export function lfoGraphPaint(pts, x0, x1, yA, yB) {
  return lfoGraphNormalize(
    lfoGraphSlice(pts, 0, x0).concat([{ x: x0, y: yA, c: 0 }, { x: x1, y: yB, c: 0 }], lfoGraphSlice(pts, x1, 1)),
    true
  );
}

export function lfoGraphFlipH(pts) {
  const out = [];
  for (let i = pts.length - 1; i >= 0; i--) {
    out.push({ x: 1 - pts[i].x, y: pts[i].y, c: i > 0 ? -pts[i - 1].c : 0 });
  }
  return lfoGraphNormalize(out, false);
}

export function lfoGraphFlipV(pts) {
  return pts.map((p) => ({ x: p.x, y: 1 - p.y, c: p.c }));
}

// Rotate the shape to the right by dx (0..1), wrapping around.
export function lfoGraphShift(pts, dx) {
  const d = ((dx % 1) + 1) % 1;
  if (d < 1e-6 || d > 1 - 1e-6) return pts.map((p) => ({ ...p }));
  const cut = 1 - d;
  const head = lfoGraphSlice(pts, cut, 1).map((p) => ({ x: p.x - cut, y: p.y, c: p.c }));
  const tail = lfoGraphSlice(pts, 0, cut).map((p) => ({ x: p.x + d, y: p.y, c: p.c }));
  return lfoGraphNormalize(head.concat(tail), false);
}

function _lfoedPresetPoints(shape) {
  return shape.pts.map((p) => ({ x: p[0], y: p[1], c: p[2] || 0 }));
}

function _lfoedSamePoints(a, b) {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    if (Math.abs(a[i].x - b[i].x) > 2e-3 || Math.abs(a[i].y - b[i].y) > 2e-3 || Math.abs(a[i].c - b[i].c) > 2e-3) return false;
  }
  return true;
}

function _lfoedLoadUserShapes() {
  try {
    const raw = globalThis.localStorage ? globalThis.localStorage.getItem(LFOED_USER_KEY) : null;
    const list = raw ? JSON.parse(raw) : [];
    return Array.isArray(list)
      ? list.filter((s) => s && typeof s.name === 'string' && Array.isArray(s.pts) && s.pts.length >= 2)
      : [];
  } catch (_) {
    return [];
  }
}

function _lfoedStoreUserShapes(list) {
  try {
    globalThis.localStorage.setItem(LFOED_USER_KEY, JSON.stringify(list));
    return true;
  } catch (_) {
    return false;
  }
}

function _lfoedThumb(pts) {
  let d = '';
  for (let i = 0; i <= 60; i++) {
    const x = i / 60;
    const y = lfoGraphEval(pts, x, i === 60);
    d += (i ? 'L' : 'M') + (1 + x * 58).toFixed(1) + ' ' + (21 - y * 20).toFixed(1);
  }
  return `<svg viewBox="0 0 60 22" aria-hidden="true"><path d="${d}" fill="none" stroke="currentColor" stroke-width="1.4"/></svg>`;
}

function _lfoedToolIcon(tool) {
  const shapes = {
    point: '<circle cx="12" cy="8" r="3.4" fill="currentColor"/>',
    flat: '<path d="M3 8H21" stroke="currentColor" stroke-width="2" fill="none"/>',
    up: '<path d="M3 13L21 3" stroke="currentColor" stroke-width="2" fill="none"/>',
    down: '<path d="M3 3L21 13" stroke="currentColor" stroke-width="2" fill="none"/>',
  };
  return `<svg viewBox="0 0 24 16" width="22" height="14" aria-hidden="true">${shapes[tool]}</svg>`;
}

export function mountLfoPanel(kit) {
  const { engine, makeToggle, mountParamKnob, registerSync, bindLongPress, telLfoX, telLfoY } = kit;
  const KNOB = { size: 38, color: '#2ba6e1' };

  const card = document.createElement('section');
  card.className = 's2-panel s2-lfo-panel';
  card.dataset.section = 'mod';

  const S = {
    lfo: 0,
    tool: 'point',
    snap: true,
    sel: -1,
    telemetry: null,
  };
  const trails = Array.from({ length: NUM_LFOS }, () => []);
  // S&H: the values the engine actually held, newest last
  const shHist = Array.from({ length: NUM_LFOS }, () => ({ v: [], x: 0 }));
  const graphCache = new Array(NUM_LFOS).fill(null);
  const editors = [];
  const toolSyncs = [];
  const sharedSyncs = [];

  const lfoType = (l) => {
    const m = Math.round(engine.getParam(lfoParam(l, 0)));
    return m === 5 ? 0 : m;
  };
  const isGraphType = () => lfoType(S.lfo) === 0;

  function getGraph(l) {
    if (!graphCache[l]) {
      const g = engine.getLfoGraph(l);
      graphCache[l] = {
        gridX: _lfoedClamp(Math.round(g.gridX) || 8, 1, 32),
        gridY: _lfoedClamp(Math.round(g.gridY) || 8, 1, 32),
        points: g.points.map((p) => ({ x: p.x, y: p.y, c: p.c })),
      };
    }
    return graphCache[l];
  }

  let committing = false;
  function commitGraph(l, g) {
    graphCache[l] = g;
    committing = true;
    try {
      engine.setLfoGraph(l, { on: true, gridX: g.gridX, gridY: g.gridY, points: g.points });
    } finally {
      committing = false;
    }
    if (Math.round(engine.getParam(lfoParam(l, 0))) === 5) engine.setParam(lfoParam(l, 0), 0, false);
    graphCache[l] = g;
    syncShared();
    drawAll();
  }

  // Apply a whole-shape edit with undo; returns false when it would need too many points.
  function editPoints(points, undo) {
    if (!points || points.length > LFOED_MAX_POINTS) {
      flash();
      return false;
    }
    if (undo) engine.pushUndo();
    const g = getGraph(S.lfo);
    commitGraph(S.lfo, { gridX: g.gridX, gridY: g.gridY, points });
    return true;
  }

  function flash() {
    card.classList.remove('lfo2-flash');
    void card.offsetWidth;
    card.classList.add('lfo2-flash');
  }

  // --- tabs ---
  const head = document.createElement('div');
  head.className = 's2-panel-head s2-lfo-tabs';
  const tabs = [];
  const panes = [];
  for (let l = 0; l < NUM_LFOS; l++) {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 's2-flt-tab' + (l === 0 ? ' is-active' : '');
    b.textContent = `LFO ${l + 1}`;
    b.addEventListener('click', () => {
      S.lfo = l;
      S.sel = -1;
      tabs.forEach((tb, idx) => tb.classList.toggle('is-active', idx === l));
      panes.forEach((p, idx) => p.classList.toggle('is-active', idx === l));
      syncShared();
      drawAll();
    });
    bindLongPress(b, lfoSourceId(l));
    head.appendChild(b);
    tabs.push(b);
  }
  card.appendChild(head);

  // --- graph editor (one instance for the pane, one for the large LFO Editor) ---
  function attachEditor(canvas) {
    canvas.style.touchAction = 'none';
    let cssW = 0;
    let cssH = 0;
    let gesture = null;
    let lastDown = null;

    const plot = () => ({ x: LFOED_PAD, y: LFOED_PAD, w: Math.max(1, cssW - 2 * LFOED_PAD), h: Math.max(1, cssH - 2 * LFOED_PAD) });
    const toPx = (x, y) => {
      const p = plot();
      return [p.x + x * p.w, p.y + (1 - y) * p.h];
    };
    const fromEvent = (e) => {
      const r = canvas.getBoundingClientRect();
      cssW = r.width;
      cssH = r.height;
      const p = plot();
      const px = e.clientX - r.left;
      const py = e.clientY - r.top;
      return { px, py, x: _lfoedClamp((px - p.x) / p.w, 0, 1), y: _lfoedClamp(1 - (py - p.y) / p.h, 0, 1) };
    };
    const snapOn = (e) => (e.altKey ? !S.snap : S.snap);
    const snapX = (g, x, e) => (snapOn(e) ? Math.round(x * g.gridX) / g.gridX : x);
    const snapY = (g, y, e) => (snapOn(e) ? Math.round(y * g.gridY) / g.gridY : y);

    const handlePos = (pts, i) => {
      const a = pts[i];
      const b = pts[i + 1];
      if (b.x - a.x < 1e-4 || Math.abs(b.y - a.y) < 1e-4) return null;
      return toPx((a.x + b.x) / 2, _lfoedSeg(pts, i, (a.x + b.x) / 2));
    };

    function hitTest(pos, touch) {
      const pts = getGraph(S.lfo).points;
      const trig = Math.round(engine.getParam(lfoParam(S.lfo, 2)));
      const lb = engine.getParam(lfoAuxParam(S.lfo, 2));
      const lbX = trig === 2 && lb < 0.999 ? toPx(lb, 0)[0] : null;
      const tol = touch ? 18 : 10;
      // The LOOP flag sits above the plot, right of its line, on top of any point at full height
      if (lbX !== null && pos.py < LFOED_PAD && pos.px > lbX - tol && pos.px < lbX + 26 + tol / 2) return { kind: 'loop' };
      const rp = touch ? 18 : 11;
      let best = -1;
      let bestD = rp * rp;
      for (let i = 0; i < pts.length; i++) {
        const [x, y] = toPx(pts[i].x, pts[i].y);
        const d = (x - pos.px) ** 2 + (y - pos.py) ** 2;
        if (d <= bestD) {
          bestD = d;
          best = i;
        }
      }
      if (best >= 0) return { kind: 'point', i: best };
      const rh = touch ? 15 : 9;
      bestD = rh * rh;
      for (let i = 0; i < pts.length - 1; i++) {
        const h = handlePos(pts, i);
        if (!h) continue;
        const d = (h[0] - pos.px) ** 2 + (h[1] - pos.py) ** 2;
        if (d <= bestD) {
          bestD = d;
          best = i;
        }
      }
      if (best >= 0) return { kind: 'curve', i: best };
      if (lbX !== null && Math.abs(lbX - pos.px) < tol) return { kind: 'loop' };
      return { kind: 'none' };
    }

    function paintAt(pos, e, tool) {
      const g = getGraph(S.lfo);
      const cell = _lfoedClamp(Math.floor(pos.x * g.gridX), 0, g.gridX - 1);
      const y = snapY(g, pos.y, e);
      if (gesture.cell === cell && gesture.level === y) return;
      const x0 = cell / g.gridX;
      const x1 = (cell + 1) / g.gridX;
      const pts = lfoGraphPaint(g.points, x0, x1, tool === 'up' ? 0 : y, tool === 'down' ? 0 : y);
      if (pts.length > LFOED_MAX_POINTS) {
        flash();
        return;
      }
      beginEdit();
      gesture.cell = cell;
      gesture.level = y;
      S.sel = -1;
      commitGraph(S.lfo, { gridX: g.gridX, gridY: g.gridY, points: pts });
    }

    function beginEdit() {
      if (gesture && !gesture.undone) {
        engine.pushUndo();
        gesture.undone = true;
      }
    }

    function addPoint(pos, e) {
      const g = getGraph(S.lfo);
      if (g.points.length >= LFOED_MAX_POINTS) {
        flash();
        return -1;
      }
      const x = _lfoedClamp(snapX(g, pos.x, e), 0, 1);
      const y = snapY(g, pos.y, e);
      const pts = g.points.map((p) => ({ ...p }));
      let at = pts.findIndex((p) => p.x > x);
      if (at < 0) at = pts.length - 1;
      at = Math.max(1, at);
      const left = lfoGraphSlice(pts, pts[at - 1].x, x);
      const right = lfoGraphSlice(pts, x, pts[at].x);
      if (left.length) pts[at - 1].c = left[0].c;
      pts.splice(at, 0, { x, y, c: right.length ? right[0].c : 0 });
      engine.pushUndo();
      S.sel = at;
      commitGraph(S.lfo, { gridX: g.gridX, gridY: g.gridY, points: pts });
      return at;
    }

    function removePoint(i) {
      const g = getGraph(S.lfo);
      if (i <= 0 || i >= g.points.length - 1) {
        flash();
        return;
      }
      const pts = g.points.map((p) => ({ ...p }));
      pts.splice(i, 1);
      engine.pushUndo();
      S.sel = -1;
      commitGraph(S.lfo, { gridX: g.gridX, gridY: g.gridY, points: pts });
    }

    function onDown(e) {
      if (gesture || (e.pointerType === 'mouse' && e.button !== 0)) return;
      e.preventDefault();
      if (!isGraphType()) return;
      const pos = fromEvent(e);
      const touch = e.pointerType !== 'mouse';
      const now = e.timeStamp;
      try {
        canvas.setPointerCapture(e.pointerId);
      } catch (_) {}
      gesture = { id: e.pointerId, kind: 'none', start: pos, moved: false, undone: false };

      const tool = S.tool === 'point' && e.shiftKey ? 'flat' : S.tool;
      if (tool !== 'point') {
        gesture.kind = 'paint';
        gesture.tool = tool;
        paintAt(pos, e, tool);
        lastDown = null;
        return;
      }

      const hit = hitTest(pos, touch);
      const dbl = lastDown && now - lastDown.t < 420 && Math.hypot(lastDown.px - pos.px, lastDown.py - pos.py) < 26;
      lastDown = dbl ? null : { t: now, px: pos.px, py: pos.py };
      if (dbl) {
        if (hit.kind === 'point') {
          removePoint(hit.i);
          return;
        }
        if (hit.kind === 'curve') {
          const g = getGraph(S.lfo);
          const pts = g.points.map((p) => ({ ...p }));
          pts[hit.i].c = 0;
          engine.pushUndo();
          commitGraph(S.lfo, { gridX: g.gridX, gridY: g.gridY, points: pts });
          return;
        }
        const at = addPoint(pos, e);
        if (at >= 0) {
          gesture.kind = 'point';
          gesture.i = at;
          gesture.undone = true;
        }
        return;
      }
      gesture.kind = hit.kind;
      gesture.i = hit.i;
      if (hit.kind === 'point') S.sel = hit.i;
      else if (hit.kind === 'none') S.sel = -1;
      syncShared();
      drawAll();
    }

    function onMove(e) {
      if (!gesture || e.pointerId !== gesture.id) return;
      e.preventDefault();
      const pos = fromEvent(e);
      if (!gesture.moved && Math.hypot(pos.px - gesture.start.px, pos.py - gesture.start.py) < 4) return;
      gesture.moved = true;
      lastDown = null;
      const g = getGraph(S.lfo);
      if (gesture.kind === 'paint') {
        paintAt(pos, e, gesture.tool);
      } else if (gesture.kind === 'point') {
        const pts = g.points.map((p) => ({ ...p }));
        const i = gesture.i;
        if (i < 0 || i >= pts.length) return;
        if (i > 0 && i < pts.length - 1) {
          pts[i].x = _lfoedClamp(snapX(g, pos.x, e), pts[i - 1].x, pts[i + 1].x);
        }
        pts[i].y = snapY(g, pos.y, e);
        beginEdit();
        commitGraph(S.lfo, { gridX: g.gridX, gridY: g.gridY, points: pts });
      } else if (gesture.kind === 'curve') {
        const pts = g.points.map((p) => ({ ...p }));
        const a = pts[gesture.i];
        const b = pts[gesture.i + 1];
        if (!a || !b || Math.abs(b.y - a.y) < 1e-6) return;
        const m = _lfoedClamp((pos.y - a.y) / (b.y - a.y), 0.02, 0.98);
        const c = _lfoedClamp((2 * m - 1) / 0.96, -1, 1);
        if (e.altKey) {
          for (let k = 0; k < pts.length - 1; k++) pts[k].c = c;
        } else {
          a.c = c;
        }
        beginEdit();
        commitGraph(S.lfo, { gridX: g.gridX, gridY: g.gridY, points: pts });
      } else if (gesture.kind === 'loop') {
        beginEdit();
        engine.setParam(lfoAuxParam(S.lfo, 2), Math.min(0.995, snapX(g, pos.x, e)), false);
        drawAll();
      }
    }

    function onUp(e) {
      if (!gesture || e.pointerId !== gesture.id) return;
      gesture = null;
      drawAll();
    }

    canvas.addEventListener('pointerdown', onDown);
    canvas.addEventListener('pointermove', onMove);
    canvas.addEventListener('pointerup', onUp);
    canvas.addEventListener('pointercancel', onUp);
    canvas.addEventListener('contextmenu', (e) => {
      e.preventDefault();
      if (isGraphType()) openShapeMenu();
    });
    canvas.addEventListener('touchstart', (e) => e.preventDefault(), { passive: false });

    function draw() {
      const r = canvas.getBoundingClientRect();
      if (r.width < 2 || r.height < 2) return;
      cssW = r.width;
      cssH = r.height;
      const dpr = Math.min(3, globalThis.devicePixelRatio || 1);
      const bw = Math.round(cssW * dpr);
      const bh = Math.round(cssH * dpr);
      if (canvas.width !== bw || canvas.height !== bh) {
        canvas.width = bw;
        canvas.height = bh;
      }
      const ctx = canvas.getContext('2d');
      if (!ctx) return;
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      const p = plot();
      const l = S.lfo;
      const type = lfoType(l);
      const g = getGraph(l);

      ctx.fillStyle = '#1b2229';
      ctx.fillRect(0, 0, cssW, cssH);

      if (type === 0) {
        ctx.lineWidth = 1;
        ctx.beginPath();
        for (let i = 0; i <= g.gridX; i++) {
          const x = Math.round(p.x + (i / g.gridX) * p.w) + 0.5;
          ctx.moveTo(x, p.y);
          ctx.lineTo(x, p.y + p.h);
        }
        for (let i = 0; i <= g.gridY; i++) {
          const y = Math.round(p.y + (i / g.gridY) * p.h) + 0.5;
          ctx.moveTo(p.x, y);
          ctx.lineTo(p.x + p.w, y);
        }
        ctx.strokeStyle = 'rgba(139, 202, 243, 0.11)';
        ctx.stroke();
      }
      ctx.beginPath();
      ctx.moveTo(p.x, Math.round(p.y + p.h / 2) + 0.5);
      ctx.lineTo(p.x + p.w, Math.round(p.y + p.h / 2) + 0.5);
      ctx.moveTo(Math.round(p.x + p.w / 2) + 0.5, p.y);
      ctx.lineTo(Math.round(p.x + p.w / 2) + 0.5, p.y + p.h);
      ctx.strokeStyle = 'rgba(139, 202, 243, 0.2)';
      ctx.lineWidth = 1;
      ctx.stroke();

      const liveX = telLfoX(S.telemetry, l);
      const liveY = telLfoY(S.telemetry, l);
      const live = Number.isFinite(liveX) && Number.isFinite(liveY);

      if (type === 0) {
        const pts = g.points;
        const trace = () => {
          ctx.beginPath();
          for (let i = 0; i < pts.length; i++) {
            const [x, y] = toPx(pts[i].x, pts[i].y);
            if (i === 0) ctx.moveTo(x, y);
            else ctx.lineTo(x, y);
            if (i < pts.length - 1 && pts[i].c && pts[i + 1].x - pts[i].x > 1e-4) {
              const steps = Math.max(6, Math.min(40, Math.round(((pts[i + 1].x - pts[i].x) * p.w) / 4)));
              for (let s = 1; s < steps; s++) {
                const xx = pts[i].x + ((pts[i + 1].x - pts[i].x) * s) / steps;
                const q = toPx(xx, _lfoedSeg(pts, i, xx));
                ctx.lineTo(q[0], q[1]);
              }
            }
          }
        };
        trace();
        ctx.lineTo(p.x + p.w, p.y + p.h);
        ctx.lineTo(p.x, p.y + p.h);
        ctx.closePath();
        const grad = ctx.createLinearGradient(0, p.y, 0, p.y + p.h);
        grad.addColorStop(0, 'rgba(43, 166, 225, 0.30)');
        grad.addColorStop(1, 'rgba(43, 166, 225, 0.06)');
        ctx.fillStyle = grad;
        ctx.fill();
        trace();
        ctx.strokeStyle = '#2ba6e1';
        ctx.lineWidth = 2;
        ctx.lineJoin = 'round';
        ctx.stroke();

        // Output after the DEPTH / SKEW / STEPS / INV extras, when any is in use
        const depth = engine.getParam(lfoExtParam(l, 0));
        const skew = _lfoedClamp(engine.getParam(lfoExtParam(l, 1)), 0.02, 0.98);
        const steps = Math.round(engine.getParam(lfoExtParam(l, 2)));
        const inv = engine.getParam(lfoExtParam(l, 3)) >= 0.5;
        if (depth < 0.999 || Math.abs(skew - 0.5) > 1e-3 || steps >= 2 || inv) {
          ctx.beginPath();
          const n = Math.max(32, Math.round(p.w / 2));
          for (let i = 0; i <= n; i++) {
            const x = i / n;
            const ph = Math.abs(skew - 0.5) < 1e-3 ? x : x < skew ? (0.5 * x) / skew : 0.5 + (0.5 * (x - skew)) / (1 - skew);
            let v = lfoGraphEval(pts, ph, i === n);
            if (steps >= 2) v = Math.round(v * (steps - 1)) / (steps - 1);
            if (inv) v = 1 - v;
            const q = toPx(x, v * depth);
            if (i === 0) ctx.moveTo(q[0], q[1]);
            else ctx.lineTo(q[0], q[1]);
          }
          ctx.setLineDash([3, 3]);
          ctx.strokeStyle = 'rgba(253, 230, 138, 0.75)';
          ctx.lineWidth = 1.2;
          ctx.stroke();
          ctx.setLineDash([]);
        }

        ctx.lineWidth = 1.2;
        for (let i = 0; i < pts.length - 1; i++) {
          const h = handlePos(pts, i);
          if (!h) continue;
          ctx.beginPath();
          ctx.arc(h[0], h[1], 3, 0, Math.PI * 2);
          ctx.fillStyle = '#1b2229';
          ctx.fill();
          ctx.strokeStyle = '#2ba6e1';
          ctx.stroke();
        }
        for (let i = 0; i < pts.length; i++) {
          const [x, y] = toPx(pts[i].x, pts[i].y);
          ctx.beginPath();
          ctx.arc(x, y, 3.6, 0, Math.PI * 2);
          ctx.fillStyle = '#eefdff';
          ctx.fill();
          if (i === S.sel) {
            ctx.beginPath();
            ctx.arc(x, y, 7.5, 0, Math.PI * 2);
            ctx.strokeStyle = '#fde68a';
            ctx.lineWidth = 1.6;
            ctx.stroke();
            ctx.lineWidth = 1.2;
          }
        }

        const trig = Math.round(engine.getParam(lfoParam(l, 2)));
        const lb = engine.getParam(lfoAuxParam(l, 2));
        if (trig === 2 && lb < 0.999) {
          const x = Math.round(toPx(lb, 0)[0]) + 0.5;
          ctx.beginPath();
          ctx.setLineDash([4, 3]);
          ctx.moveTo(x, p.y);
          ctx.lineTo(x, p.y + p.h);
          ctx.strokeStyle = '#fde68a';
          ctx.lineWidth = 1.2;
          ctx.stroke();
          ctx.setLineDash([]);
          ctx.fillStyle = '#fde68a';
          ctx.font = '700 8px sans-serif';
          ctx.fillRect(x - 0.5, 1, 26, 10);
          ctx.fillStyle = '#1b2229';
          ctx.fillText('LOOP', x + 2, 9);
        }
        const phase = engine.getParam(lfoParam(l, 7));
        if (phase > 0.001) {
          const x = toPx(phase, 0)[0];
          ctx.beginPath();
          ctx.moveTo(x, p.y + p.h - 1);
          ctx.lineTo(x - 4, cssH - 1);
          ctx.lineTo(x + 4, cssH - 1);
          ctx.closePath();
          ctx.fillStyle = '#8bcaf3';
          ctx.fill();
        }
        if (live) {
          const x = toPx(_lfoedClamp(liveX, 0, 1), 0)[0];
          ctx.beginPath();
          ctx.moveTo(x, p.y);
          ctx.lineTo(x, p.y + p.h);
          ctx.strokeStyle = 'rgba(238, 253, 255, 0.55)';
          ctx.lineWidth = 1;
          ctx.stroke();
        }
      } else if (type === 4) {
        ctx.beginPath();
        for (let i = 0; i <= 120; i++) {
          const a = Math.PI * 2 * (i / 120);
          const q = toPx(0.5 + 0.45 * Math.sin(a), 0.5 + 0.45 * Math.cos(2 * a + 0.5));
          if (i === 0) ctx.moveTo(q[0], q[1]);
          else ctx.lineTo(q[0], q[1]);
        }
        ctx.strokeStyle = 'rgba(43, 166, 225, 0.65)';
        ctx.lineWidth = 2;
        ctx.stroke();
      } else if (type === 3) {
        const levels = shHist[l].v;
        ctx.beginPath();
        for (let s = 0; s < levels.length; s++) {
          const a = toPx(s / LFOED_SH_STEPS, levels[s]);
          const b = toPx((s + 1) / LFOED_SH_STEPS, levels[s]);
          if (s === 0) ctx.moveTo(a[0], a[1]);
          else ctx.lineTo(a[0], a[1]);
          ctx.lineTo(b[0], b[1]);
        }
        ctx.strokeStyle = 'rgba(43, 166, 225, 0.5)';
        ctx.lineWidth = 2;
        ctx.stroke();
      }

      const trail = trails[l];
      if ((type === 1 || type === 2 || type === 4) && trail.length > 1) {
        ctx.beginPath();
        for (let i = 0; i < trail.length; i++) {
          const q = toPx(_lfoedClamp(trail[i][0], 0, 1), _lfoedClamp(trail[i][1], 0, 1));
          if (i === 0) ctx.moveTo(q[0], q[1]);
          else ctx.lineTo(q[0], q[1]);
        }
        ctx.strokeStyle = '#8bcaf3';
        ctx.lineWidth = 1.8;
        ctx.stroke();
      }
      if (live) {
        let dotX = _lfoedClamp(liveX, 0, 1);
        if (type === 3) dotX = (Math.max(0, shHist[l].v.length - 1) + dotX) / LFOED_SH_STEPS;
        const q = toPx(dotX, _lfoedClamp(liveY, 0, 1));
        ctx.beginPath();
        ctx.arc(q[0], q[1], 4, 0, Math.PI * 2);
        ctx.fillStyle = '#eefdff';
        ctx.fill();
        ctx.strokeStyle = '#2ba6e1';
        ctx.lineWidth = 1.8;
        ctx.stroke();
      }
    }

    const ed = { canvas, draw };
    editors.push(ed);
    return ed;
  }

  function drawAll() {
    for (let i = 0; i < editors.length; i++) editors[i].draw();
  }

  // --- shape presets: factory shapes come from the engine, user shapes from localStorage ---
  const browse = { cat: 'All', query: '', withRate: false, last: new Array(NUM_LFOS).fill(-1) };

  function allShapes() {
    const out = [];
    const factory = typeof engine.getLfoFactoryShapes === 'function' ? engine.getLfoFactoryShapes() : [];
    factory.forEach((f) => out.push({ folder: f.category, name: f.name, factory: f, user: false }));
    _lfoedLoadUserShapes().forEach((s) => out.push({ folder: 'User', name: s.name, shape: s, user: true }));
    return out;
  }

  function entryPoints(e) {
    return e.factory ? e.factory.points : lfoGraphNormalize(_lfoedPresetPoints(e.shape), false);
  }

  function currentShapeIndex(list) {
    const pts = getGraph(S.lfo).points;
    const last = browse.last[S.lfo];
    if (last >= 0 && last < list.length && _lfoedSamePoints(entryPoints(list[last]), pts)) return last;
    return list.findIndex((e) => _lfoedSamePoints(entryPoints(e), pts));
  }

  function loadShape(shape) {
    const g = getGraph(S.lfo);
    const grid = Array.isArray(shape.grid) ? shape.grid : [g.gridX, g.gridY];
    engine.pushUndo();
    S.sel = -1;
    commitGraph(S.lfo, {
      gridX: _lfoedClamp(Math.round(grid[0]) || 8, 1, 32),
      gridY: _lfoedClamp(Math.round(grid[1]) || 8, 1, 32),
      points: lfoGraphNormalize(_lfoedPresetPoints(shape), false).slice(0, LFOED_MAX_POINTS),
    });
  }

  function loadEntry(e, idx) {
    browse.last[S.lfo] = idx;
    if (!e.factory) {
      loadShape(e.shape);
      return;
    }
    engine.pushUndo();
    S.sel = -1;
    graphCache[S.lfo] = null;
    engine.loadLfoFactoryShape(S.lfo, e.factory.index, browse.withRate);
    graphCache[S.lfo] = null;
    syncShared();
    drawAll();
  }

  function loadDefaultShape() {
    const list = allShapes();
    if (list.length && list[0].factory) loadEntry(list[0], 0);
    else loadShape({ pts: [[0, 0, 0], [0.5, 1, 0], [1, 0, 0]] });
  }

  function stepShape(dir) {
    const list = allShapes();
    if (!list.length) return;
    const cur = currentShapeIndex(list);
    const next = cur < 0 ? (dir > 0 ? 0 : list.length - 1) : (cur + dir + list.length) % list.length;
    loadEntry(list[next], next);
  }

  function saveUserShape() {
    const name = String(window.prompt('Save LFO shape as', 'My Shape') || '').trim().slice(0, 32);
    if (!name) return false;
    const g = getGraph(S.lfo);
    const list = _lfoedLoadUserShapes().filter((s) => s.name !== name);
    list.push({
      name,
      grid: [g.gridX, g.gridY],
      pts: g.points.map((p) => [Math.round(p.x * 1e5) / 1e5, Math.round(p.y * 1e5) / 1e5, Math.round(p.c * 1e4) / 1e4]),
    });
    list.sort((a, b) => a.name.localeCompare(b.name));
    return _lfoedStoreUserShapes(list);
  }

  function openOverlay(title, extraClass, onClose) {
    const ov = document.createElement('div');
    ov.className = 's2-overlay lfo2-overlay';
    const box = document.createElement('div');
    box.className = 's2-overlay-box' + (extraClass ? ' ' + extraClass : '');
    const top = document.createElement('div');
    top.className = 'lfo2-ov-head';
    const h = document.createElement('span');
    h.textContent = title;
    const x = document.createElement('button');
    x.type = 'button';
    x.className = 's2-toggle lfo2-ov-close';
    x.textContent = 'CLOSE';
    const close = () => {
      if (!ov.isConnected) return;
      ov.remove();
      if (onClose) onClose();
    };
    x.addEventListener('click', close);
    top.append(h, x);
    box.appendChild(top);
    ov.appendChild(box);
    ov.addEventListener('pointerdown', (e) => {
      if (e.target === ov) close();
    });
    document.body.appendChild(ov);
    return { box, close };
  }

  function openShapeBrowser() {
    const { box, close: closeOverlay } = openOverlay(`LFO ${S.lfo + 1} SHAPE`, 'lfo2-browser');
    const list = allShapes();
    const cur = currentShapeIndex(list);
    const tools = document.createElement('div');
    tools.className = 'lfo2-browse-tools';
    const search = document.createElement('input');
    search.type = 'search';
    search.className = 'lfo2-search';
    search.placeholder = 'Search shapes';
    search.setAttribute('aria-label', 'Search shapes');
    search.value = browse.query;
    const rate = document.createElement('button');
    rate.type = 'button';
    rate.className = 's2-toggle lfo2-rate-toggle';
    rate.textContent = 'SET RATE';
    rate.title = 'Also set the suggested synced rate when loading a factory shape';
    const syncRate = () => {
      rate.classList.toggle('is-active', browse.withRate);
      rate.setAttribute('aria-pressed', browse.withRate ? 'true' : 'false');
    };
    rate.addEventListener('click', () => {
      browse.withRate = !browse.withRate;
      syncRate();
    });
    syncRate();
    const save = document.createElement('button');
    save.type = 'button';
    save.className = 's2-toggle lfo2-save-shape';
    save.textContent = 'SAVE SHAPE';
    save.addEventListener('click', () => {
      if (saveUserShape()) {
        closeOverlay();
        openShapeBrowser();
        syncShared();
      }
    });
    tools.append(search, rate, save);
    box.appendChild(tools);

    const folders = [];
    list.forEach((e) => {
      if (!folders.includes(e.folder)) folders.push(e.folder);
    });
    if (!folders.includes('User')) folders.push('User');
    if (browse.cat !== 'All' && !folders.includes(browse.cat)) browse.cat = 'All';
    const chips = document.createElement('div');
    chips.className = 'lfo2-cats';
    const chipBtns = ['All'].concat(folders).map((f) => {
      const c = document.createElement('button');
      c.type = 'button';
      c.className = 's2-toggle lfo2-cat';
      c.textContent = f;
      c.dataset.cat = f;
      c.addEventListener('click', () => {
        browse.cat = f;
        render();
      });
      chips.appendChild(c);
      return c;
    });
    box.appendChild(chips);
    const body = document.createElement('div');
    body.className = 'lfo2-browse-list';
    box.appendChild(body);

    function shapeButton(e, idx) {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'lfo2-shape' + (idx === cur ? ' is-active' : '');
      b.dataset.shape = e.name;
      b.dataset.index = String(idx);
      b.innerHTML = _lfoedThumb(entryPoints(e));
      const label = document.createElement('span');
      label.textContent = e.name;
      b.appendChild(label);
      b.addEventListener('click', () => {
        loadEntry(e, idx);
        closeOverlay();
      });
      if (!e.user) return b;
      const wrap = document.createElement('div');
      wrap.className = 'lfo2-user-shape';
      const del = document.createElement('button');
      del.type = 'button';
      del.className = 's2-toggle lfo2-del-shape';
      del.textContent = '×';
      del.title = `Delete ${e.name}`;
      del.setAttribute('aria-label', `Delete ${e.name}`);
      del.addEventListener('click', () => {
        _lfoedStoreUserShapes(_lfoedLoadUserShapes().filter((s) => s.name !== e.name));
        closeOverlay();
        openShapeBrowser();
        syncShared();
      });
      wrap.append(b, del);
      return wrap;
    }

    function render() {
      chipBtns.forEach((c) => c.classList.toggle('is-active', c.dataset.cat === browse.cat));
      const q = browse.query.trim().toLowerCase();
      body.textContent = '';
      folders.forEach((folder) => {
        if (browse.cat !== 'All' && browse.cat !== folder) return;
        const items = list
          .map((e, idx) => ({ e, idx }))
          .filter((it) => it.e.folder === folder && (!q || (it.e.name + ' ' + folder).toLowerCase().includes(q)));
        if (!items.length && (q || folder !== 'User')) return;
        const sec = document.createElement('div');
        sec.className = 'lfo2-folder';
        const name = document.createElement('div');
        name.className = 'lfo2-folder-name';
        name.textContent = `${folder} (${items.length})`;
        sec.appendChild(name);
        const grid = document.createElement('div');
        grid.className = 'lfo2-shape-grid';
        if (!items.length) {
          const none = document.createElement('div');
          none.className = 'lfo2-empty';
          none.textContent = 'No saved shapes yet';
          grid.appendChild(none);
        }
        items.forEach(({ e, idx }) => grid.appendChild(shapeButton(e, idx)));
        sec.appendChild(grid);
        body.appendChild(sec);
      });
      if (!body.childNodes.length) {
        const none = document.createElement('div');
        none.className = 'lfo2-empty';
        none.textContent = 'No shapes match';
        body.appendChild(none);
      }
    }
    search.addEventListener('input', () => {
      browse.query = search.value;
      render();
    });
    render();
    const active = body.querySelector('.lfo2-shape.is-active');
    if (active && active.scrollIntoView) active.scrollIntoView({ block: 'center' });
  }

  function openShapeMenu() {
    const { box, close: closeOverlay } = openOverlay(`LFO ${S.lfo + 1} GRAPH`, 'lfo2-menu');
    const g = getGraph(S.lfo);
    const hasSel = S.sel > 0 && S.sel < g.points.length - 1;
    const anySel = S.sel >= 0 && S.sel < g.points.length;
    const envMode = Math.round(engine.getParam(lfoParam(S.lfo, 2))) === 2;
    const item = (label, fn, disabled) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 's2-toggle s2-menu-item';
      b.textContent = label;
      b.disabled = !!disabled;
      b.addEventListener('click', () => {
        closeOverlay();
        fn();
      });
      box.appendChild(b);
    };
    item('Flip Horizontal', () => editPoints(lfoGraphFlipH(g.points), true));
    item('Flip Vertical', () => editPoints(lfoGraphFlipV(g.points), true));
    item('Shift Left (1 grid)', () => editPoints(lfoGraphShift(g.points, -1 / g.gridX), true));
    item('Shift Right (1 grid)', () => editPoints(lfoGraphShift(g.points, 1 / g.gridX), true));
    item('Snap All Points to Grid', () =>
      editPoints(
        lfoGraphNormalize(
          g.points.map((p) => ({ x: Math.round(p.x * g.gridX) / g.gridX, y: Math.round(p.y * g.gridY) / g.gridY, c: p.c })),
          false
        ),
        true
      )
    );
    item('Remove Selected Point', () => {
      const pts = g.points.map((p) => ({ ...p }));
      pts.splice(S.sel, 1);
      S.sel = -1;
      editPoints(pts, true);
    }, !hasSel);
    item('Set Loopback Point Here', () => {
      engine.pushUndo();
      engine.setParam(lfoAuxParam(S.lfo, 2), Math.min(0.995, g.points[S.sel].x), false);
      if (!envMode) engine.setParam(lfoParam(S.lfo, 2), 2, false);
      drawAll();
    }, !anySel || (anySel && g.points[S.sel].x > 0.995));
    item('Clear Loopback Point', () => {
      engine.setParam(lfoAuxParam(S.lfo, 2), 1, true);
      drawAll();
    }, engine.getParam(lfoAuxParam(S.lfo, 2)) >= 0.999);
    item('Set Start Point Here', () => {
      engine.setParam(lfoParam(S.lfo, 7), g.points[S.sel].x, true);
      drawAll();
    }, !anySel);
    item('Reset to Default', loadDefaultShape);
  }

  // --- tool column + bottom bar (built once for the pane, once for the large editor) ---
  function buildTools(onExpand) {
    const col = document.createElement('div');
    col.className = 'lfo2-tools';
    if (onExpand) {
      const ex = document.createElement('button');
      ex.type = 'button';
      ex.className = 'lfo2-tool lfo2-expand';
      ex.title = 'Open the LFO Editor';
      ex.setAttribute('aria-label', 'Open the LFO Editor');
      ex.innerHTML =
        '<svg viewBox="0 0 24 16" width="22" height="14" aria-hidden="true"><path d="M5 5V13H17M10 3H20V10M20 3L12 10" stroke="currentColor" stroke-width="1.6" fill="none"/></svg>';
      ex.addEventListener('click', onExpand);
      col.appendChild(ex);
    }
    LFOED_TOOLS.forEach(([tool, title]) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'lfo2-tool';
      b.dataset.tool = tool;
      b.title = title;
      b.setAttribute('aria-label', title);
      b.innerHTML = _lfoedToolIcon(tool);
      b.addEventListener('click', () => {
        S.tool = tool;
        syncShared();
      });
      toolSyncs.push(() => {
        b.classList.toggle('is-active', S.tool === tool);
        b.setAttribute('aria-pressed', S.tool === tool ? 'true' : 'false');
      });
      col.appendChild(b);
    });
    return col;
  }

  function buildBar() {
    const bar = document.createElement('div');
    bar.className = 'lfo2-bar';

    const shapeBox = document.createElement('div');
    shapeBox.className = 'lfo2-shape-box';
    const shapeBtn = document.createElement('button');
    shapeBtn.type = 'button';
    shapeBtn.className = 's2-select lfo2-shape-name';
    shapeBtn.title = 'Load or save an LFO shape';
    shapeBtn.addEventListener('click', openShapeBrowser);
    const prev = document.createElement('button');
    prev.type = 'button';
    prev.className = 's2-toggle lfo2-step';
    prev.textContent = '‹';
    prev.setAttribute('aria-label', 'Previous shape');
    prev.addEventListener('click', () => stepShape(-1));
    const next = document.createElement('button');
    next.type = 'button';
    next.className = 's2-toggle lfo2-step';
    next.textContent = '›';
    next.setAttribute('aria-label', 'Next shape');
    next.addEventListener('click', () => stepShape(1));
    shapeBox.append(shapeBtn, prev, next);
    bar.appendChild(shapeBox);

    const dir = document.createElement('select');
    dir.className = 's2-select lfo2-dir';
    dir.setAttribute('aria-label', 'Direction');
    ['Forward', 'Reverse', 'Ping Pong'].forEach((n, i) => {
      const o = document.createElement('option');
      o.value = String(i);
      o.textContent = n;
      dir.appendChild(o);
    });
    dir.addEventListener('change', () => engine.setParam(lfoAuxParam(S.lfo, 0), Number(dir.value), true));
    bar.appendChild(dir);

    const mkGrid = (axis, icon, label) => {
      const wrap = document.createElement('label');
      wrap.className = 'lfo2-grid';
      wrap.title = label;
      const ic = document.createElement('span');
      ic.textContent = icon;
      ic.setAttribute('aria-hidden', 'true');
      const sel = document.createElement('select');
      sel.className = 's2-select';
      sel.setAttribute('aria-label', label);
      for (let i = 1; i <= 32; i++) {
        const o = document.createElement('option');
        o.value = String(i);
        o.textContent = String(i);
        sel.appendChild(o);
      }
      sel.addEventListener('change', () => {
        const g = getGraph(S.lfo);
        const next = { gridX: g.gridX, gridY: g.gridY, points: g.points };
        next[axis] = Number(sel.value);
        if (engine.getParam(1780 + S.lfo) >= 0.5 || Math.round(engine.getParam(lfoParam(S.lfo, 0))) === 5) {
          commitGraph(S.lfo, next);
        } else {
          engine.setLfoGraph(S.lfo, { on: false, ...next });
          graphCache[S.lfo] = next;
          drawAll();
        }
      });
      wrap.append(ic, sel);
      bar.appendChild(wrap);
      return sel;
    };
    const gy = mkGrid('gridY', '☰', 'Grid rows');
    const gx = mkGrid('gridX', '|||', 'Grid columns');

    const snap = document.createElement('button');
    snap.type = 'button';
    snap.className = 's2-toggle is-cyan lfo2-snap';
    snap.textContent = 'SNAP';
    snap.title = 'Snap points to the grid (Alt-drag inverts)';
    snap.addEventListener('click', () => {
      S.snap = !S.snap;
      syncShared();
    });
    bar.appendChild(snap);

    const more = document.createElement('button');
    more.type = 'button';
    more.className = 's2-toggle lfo2-menu-btn';
    more.textContent = '⋯';
    more.title = 'Flip, shift, loopback and other graph tools';
    more.setAttribute('aria-label', 'Graph tools');
    more.addEventListener('click', openShapeMenu);
    bar.appendChild(more);

    sharedSyncs.push(() => {
      const g = getGraph(S.lfo);
      const list = allShapes();
      const idx = currentShapeIndex(list);
      shapeBtn.textContent = idx >= 0 ? list[idx].name : 'Custom';
      dir.value = String(Math.round(engine.getParam(lfoAuxParam(S.lfo, 0))));
      gx.value = String(g.gridX);
      gy.value = String(g.gridY);
      snap.classList.toggle('is-active', S.snap);
      snap.setAttribute('aria-pressed', S.snap ? 'true' : 'false');
      bar.classList.toggle('is-disabled', !isGraphType());
    });
    return bar;
  }

  function syncShared() {
    for (let i = 0; i < toolSyncs.length; i++) toolSyncs[i]();
    for (let i = 0; i < sharedSyncs.length; i++) sharedSyncs[i]();
    card.classList.toggle('lfo2-nograph', !isGraphType());
  }

  let bigEditor = null;
  function openBigEditor() {
    if (bigEditor) return;
    const nTools = toolSyncs.length;
    const nShared = sharedSyncs.length;
    const { box } = openOverlay(`LFO ${S.lfo + 1} EDITOR`, 'lfo2-big', () => {
      const i = editors.indexOf(bigEditor);
      if (i >= 0) editors.splice(i, 1);
      toolSyncs.splice(nTools);
      sharedSyncs.splice(nShared);
      bigEditor = null;
    });
    const row = document.createElement('div');
    row.className = 'lfo2-graph-row';
    const cv = document.createElement('canvas');
    cv.className = 'lfo2-big-canvas';
    row.append(cv, buildTools(null));
    box.append(row, buildBar());
    bigEditor = attachEditor(cv);
    syncShared();
    drawAll();
  }

  const graphRow = document.createElement('div');
  graphRow.className = 'lfo2-graph-row';
  const canvas = document.createElement('canvas');
  canvas.className = 's2-lfo-canvas';
  graphRow.append(canvas, buildTools(openBigEditor));
  card.appendChild(graphRow);
  card.appendChild(buildBar());
  attachEditor(canvas);

  // --- per-LFO controls ---
  for (let l = 0; l < NUM_LFOS; l++) {
    const pane = document.createElement('div');
    pane.className = 'lfo2-pane' + (l === 0 ? ' is-active' : '');

    const modeRow = document.createElement('div');
    modeRow.className = 'lfo2-mode-row';
    const typeSel = document.createElement('select');
    typeSel.className = 's2-select lfo2-type';
    typeSel.setAttribute('aria-label', 'LFO type');
    LFOED_TYPES.forEach(([v, name]) => {
      const o = document.createElement('option');
      o.value = String(v);
      o.textContent = name;
      typeSel.appendChild(o);
    });
    typeSel.addEventListener('change', () => engine.setParam(lfoParam(l, 0), Number(typeSel.value), true));
    modeRow.appendChild(typeSel);

    const trigBox = document.createElement('div');
    trigBox.className = 'lfo2-trig';
    trigBox.setAttribute('role', 'radiogroup');
    trigBox.setAttribute('aria-label', 'LFO mode');
    const trigBtns = ['FREE', 'RETRIG', 'ENVELOPE'].map((name, v) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 's2-toggle is-cyan';
      b.textContent = name;
      b.setAttribute('role', 'radio');
      b.addEventListener('click', () => engine.setParam(lfoParam(l, 2), v, true));
      trigBox.appendChild(b);
      return b;
    });
    modeRow.appendChild(trigBox);
    modeRow.appendChild(makeToggle(lfoAuxParam(l, 1), 'MONO', 'is-cyan'));
    pane.appendChild(modeRow);

    const rateRow = document.createElement('div');
    rateRow.className = 'lfo2-rate-row';
    const host = makeToggle(lfoAuxParam(l, 4), 'HOST', 'is-cyan');
    host.title = 'Anchor the LFO phase to the song position';
    rateRow.appendChild(host);

    const unit = document.createElement('div');
    unit.className = 'lfo2-unit';
    const unitBtns = [['BPM', 1], ['HZ', 0]].map(([name, v]) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 's2-toggle is-cyan';
      b.textContent = name;
      b.addEventListener('click', () => engine.setParam(lfoParam(l, 4), v, true));
      unit.appendChild(b);
      return b;
    });
    rateRow.appendChild(unit);

    const rateBox = document.createElement('div');
    rateBox.className = 'lfo2-rate';
    const rateSel = document.createElement('select');
    rateSel.className = 's2-select lfo2-rate-sel';
    rateSel.setAttribute('aria-label', 'Rate');
    rateSel.addEventListener('change', () => {
      const [div, td] = rateSel.value.split(':').map(Number);
      engine.pushUndo();
      engine.setParam(lfoParam(l, 5), div, false);
      engine.setParam(lfoAuxParam(l, 3), td, false);
    });
    const rateLabel = document.createElement('span');
    rateLabel.className = 'knob-label';
    rateLabel.textContent = 'RATE';
    const rateSync = document.createElement('div');
    rateSync.className = 'lfo2-rate-sync';
    rateSync.append(rateSel, rateLabel);
    rateBox.appendChild(rateSync);
    const rateKnob = mountParamKnob(rateBox, lfoParam(l, 3), { label: 'RATE', ...KNOB });
    rateRow.appendChild(rateBox);

    const optBtns = [['TRIP', 1], ['DOT', 2]].map(([name, bit]) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 's2-toggle is-cyan lfo2-opt';
      b.textContent = name;
      b.title = name === 'TRIP' ? 'Offer triplet note values on RATE' : 'Offer dotted note values on RATE';
      b.addEventListener('click', () => {
        const cur = Math.round(engine.getParam(1790 + l));
        engine.setParam(1790 + l, cur ^ bit, true);
      });
      rateRow.appendChild(b);
      return b;
    });

    mountParamKnob(rateRow, lfoParam(l, 9), { label: 'RISE', ...KNOB });
    mountParamKnob(rateRow, lfoParam(l, 8), { label: 'DELAY', ...KNOB });
    mountParamKnob(rateRow, lfoParam(l, 6), { label: 'SMOOTH', ...KNOB });
    const phaseKnob = mountParamKnob(rateRow, lfoParam(l, 7), { label: 'PHASE', ...KNOB });

    const moreBtn = document.createElement('button');
    moreBtn.type = 'button';
    moreBtn.className = 's2-toggle lfo2-more';
    moreBtn.textContent = 'MORE';
    moreBtn.title = 'Output extras that the reference synth does not have: depth, skew, steps, invert';
    rateRow.appendChild(moreBtn);
    pane.appendChild(rateRow);

    const extras = document.createElement('div');
    extras.className = 'lfo2-extras';
    mountParamKnob(extras, lfoExtParam(l, 0), { label: 'DEPTH', ...KNOB });
    mountParamKnob(extras, lfoExtParam(l, 1), { label: 'SKEW', ...KNOB });
    mountParamKnob(extras, lfoExtParam(l, 2), { label: 'STEPS', ...KNOB });
    extras.appendChild(makeToggle(lfoExtParam(l, 3), 'INV', 'is-cyan'));
    pane.appendChild(extras);
    moreBtn.addEventListener('click', () => {
      pane.classList.toggle('is-more');
      syncPane();
    });

    const rateOptions = () => {
      const opts = Math.round(engine.getParam(1790 + l));
      const div = Math.round(engine.getParam(lfoParam(l, 5)));
      const td = Math.round(engine.getParam(lfoAuxParam(l, 3)));
      // Legacy 1/8T and 1/16T divisions are the triplet values of 1/8 and 1/16.
      const cur = td === 0 && div === 6 ? '5:1' : td === 0 && div === 8 ? '7:1' : `${div}:${td}`;
      const list = [];
      LFOED_RATES.forEach(([d, name]) => {
        if (opts & 2) list.push([`${d}:2`, `${name} D`]);
        list.push([`${d}:0`, name]);
        if (opts & 1) list.push([`${d}:1`, `${name} T`]);
      });
      if (!list.some((o) => o[0] === cur)) {
        const [cd, ct] = cur.split(':').map(Number);
        const base = LFOED_RATES.find((r) => r[0] === cd);
        const name = base ? base[1] : cd === 6 ? '1/8T' : cd === 8 ? '1/16T' : `Div ${cd}`;
        const beats = (base ? base[2] : cd === 6 ? 1 / 3 : 1 / 6) * (ct === 1 ? 2 / 3 : ct === 2 ? 1.5 : 1);
        const label = `${name}${ct === 1 ? ' T' : ct === 2 ? ' D' : ''}`;
        const beatsOf = (v) => {
          const [d2, t2] = v.split(':').map(Number);
          const b2 = LFOED_RATES.find((r) => r[0] === d2);
          return (b2 ? b2[2] : 1) * (t2 === 1 ? 2 / 3 : t2 === 2 ? 1.5 : 1);
        };
        let at = list.findIndex((o) => beatsOf(o[0]) < beats);
        if (at < 0) at = list.length;
        list.splice(at, 0, [cur, label]);
      }
      return { list, cur };
    };

    function syncPane() {
      const mode = Math.round(engine.getParam(lfoParam(l, 0)));
      const type = mode === 5 ? 0 : mode;
      typeSel.value = String(type);
      const trig = Math.round(engine.getParam(lfoParam(l, 2)));
      trigBtns.forEach((b, v) => {
        b.classList.toggle('is-active', v === trig);
        b.setAttribute('aria-checked', v === trig ? 'true' : 'false');
      });
      const bpm = engine.getParam(lfoParam(l, 4)) >= 0.5;
      unitBtns[0].classList.toggle('is-active', bpm);
      unitBtns[1].classList.toggle('is-active', !bpm);
      unitBtns[0].setAttribute('aria-pressed', bpm ? 'true' : 'false');
      unitBtns[1].setAttribute('aria-pressed', bpm ? 'false' : 'true');
      rateSync.hidden = !bpm;
      rateKnob.el.hidden = bpm;
      const opts = Math.round(engine.getParam(1790 + l));
      optBtns.forEach((b, i) => {
        const on = !!(opts & (i + 1));
        b.classList.toggle('is-active', on);
        b.setAttribute('aria-pressed', on ? 'true' : 'false');
        b.disabled = !bpm;
      });
      const { list, cur } = rateOptions();
      const sig = list.map((o) => o[0]).join(',');
      if (rateSel.dataset.sig !== sig) {
        rateSel.innerHTML = '';
        list.forEach(([v, name]) => {
          const o = document.createElement('option');
          o.value = v;
          o.textContent = name;
          rateSel.appendChild(o);
        });
        rateSel.dataset.sig = sig;
      }
      rateSel.value = cur;
      // PHASE has no effect on the chaos types
      phaseKnob.el.classList.toggle('lfo2-dim', type === 1 || type === 2);
      const extraOn =
        engine.getParam(lfoExtParam(l, 0)) < 0.999 ||
        Math.abs(engine.getParam(lfoExtParam(l, 1)) - 0.5) > 1e-3 ||
        engine.getParam(lfoExtParam(l, 2)) >= 2 ||
        engine.getParam(lfoExtParam(l, 3)) >= 0.5;
      moreBtn.classList.toggle('is-active', pane.classList.contains('is-more'));
      moreBtn.classList.toggle('lfo2-has-extra', extraOn);
      if (l === S.lfo) syncShared();
    }

    [0, 1, 2, 4, 5, 7].forEach((k) => registerSync(lfoParam(l, k), syncPane));
    [0, 2, 3].forEach((k) => registerSync(lfoAuxParam(l, k), syncPane));
    for (let k = 0; k < 4; k++) registerSync(lfoExtParam(l, k), syncPane);
    registerSync(1780 + l, syncPane);
    registerSync(1790 + l, syncPane);
    syncPane();

    card.appendChild(pane);
    panes.push(pane);
  }

  const invalidate = () => {
    graphCache.fill(null);
    const n = getGraph(S.lfo).points.length;
    if (S.sel >= n) S.sel = -1;
  };
  engine.on('refresh', invalidate);
  engine.on('preset', invalidate);
  engine.on('param', (id) => {
    const lfoShapeId = (id >= 230 && id <= 269) || (id >= 1100 && id <= 1159);
    if (id >= 1780 && id <= 1789 && !committing) {
      graphCache[id - 1780] = null;
      if (id - 1780 === S.lfo) S.sel = -1;
      syncShared();
      drawAll();
    } else if ((lfoShapeId && id % 10 <= 1) || (id >= 1200 && id <= 1359)) {
      graphCache.fill(null);
      syncShared();
    }
  });

  function draw(telemetry) {
    if (telemetry) {
      S.telemetry = telemetry;
      for (let l = 0; l < NUM_LFOS; l++) {
        const lx = telLfoX(telemetry, l);
        const ly = telLfoY(telemetry, l);
        if (Number.isFinite(lx) && Number.isFinite(ly)) {
          const trail = trails[l];
          trail.push([lx, ly]);
          if (trail.length > 72) trail.shift();
          const h = shHist[l];
          if (lfoType(l) !== 3) {
            h.v.length = 0;
          } else if (!h.v.length || ly !== h.v[h.v.length - 1] || lx < h.x - 0.5) {
            h.v.push(ly);
            if (h.v.length > LFOED_SH_STEPS) h.v.shift();
          }
          h.x = lx;
        }
      }
    } else {
      syncShared();
    }
    drawAll();
  }

  syncShared();
  return { el: card, draw };
}
