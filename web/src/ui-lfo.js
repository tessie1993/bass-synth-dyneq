// reference-style LFO section: point/curve graph editor with grid and drawing tools, shape preset browser,
// TYPE / MODE / RATE controls for LFO 1-10. Draw and input only: edits, curves, menus and shapes come from the Rust engine.

import {
  NUM_LFOS,
  lfoParam,
  lfoExtParam,
  lfoAuxParam,
  lfoBusParam,
  lfoSourceId,
  LFO_SYNC_DIV_NAMES,
  MOD_SOURCE_NAMES,
  matrixSlotOf,
  matrixParam,
} from './web-audio.js';
import { createKnob } from './ui-knob.js';
import { LFO_OP } from './web-audio.js';
import { UI_THEME, uiTint, uiPaintWell, uiBloom, uiBloomOff } from './ui-theme.js';
import { hscrollStrip, setCardSummary } from './ui-shell.js';
import { ASSET_TARGET, importAndReport, pickFiles } from './asset-import.js';
import { attachResize } from './ui-resize.js';

const LFOED_USER_KEY = 'bass-synth-lfo-shapes-v1';
const LFOED_PAD = 10;
const LFOED_TYPES = [
  [0, 'Normal'],
  [4, 'Path'],
  [1, 'Chaos: Lorenz'],
  [2, 'Chaos: Rossler'],
  [3, 'S&H'],
];
// [name, Rust tool, title]
const LFOED_TOOLS = [
  ['point', 0, 'Point: drag points and curves, drag empty space to select, double-tap to add or remove'],
  ['flat', 1, 'Flat: draw flat steps at the grid size'],
  ['up', 2, 'Ramp Up: draw rising ramps at the grid size'],
  ['down', 3, 'Ramp Down: draw falling ramps at the grid size'],
];
const LFOED_AXES = ['X', 'Y', 'Curve'];
const LFOED_OSCS = ['A', 'B', 'C'];

const _lfoedClamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));
// A matrix slot's destination field
const _lfoedMatrixDest = (id) => {
  const slot = matrixSlotOf(id);
  return slot >= 0 && matrixParam(slot, 1) === id;
};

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

function _lfoedThumb(vals) {
  let d = '';
  const n = vals.length;
  for (let i = 0; i < n; i++) d += (i ? 'L' : 'M') + (1 + (i / (n - 1)) * 58).toFixed(1) + ' ' + (21 - vals[i] * 20).toFixed(1);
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
  const { host, makeToggle, mountParamKnob, registerSync, bindLongPress, telLfoX, telLfoY, routeSource } = kit;
  const KNOB = { size: 38, color: UI_THEME.mod };

  const card = document.createElement('section');
  card.className = 's2-panel s2-lfo-panel';
  card.dataset.section = 'mod';

  // Input preferences only; the graph, its selection and every edit live in the Rust engine
  const S = { lfo: 0, tool: 0, shiftTool: 1, snap: true, telemetry: null };
  const editors = [];
  let painted = null;
  const toolSyncs = [];
  const sharedSyncs = [];
  const paneSyncs = [];
  const busDrop = { x: 0, y: 0 };

  const viewOf = (l, w = 16) => host.lfoView(l, w);
  const lfoType = (l) => {
    const v = viewOf(l);
    return v ? v.type : 0;
  };
  const isGraphType = () => lfoType(S.lfo) === 0;

  function flash() {
    card.classList.remove('lfo2-flash');
    void card.offsetWidth;
    card.classList.add('lfo2-flash');
  }

  // One Rust edit of the current LFO; flashes when the Rust engine refuses it (64-point limit and the like).
  // Resolves with the Rust engine's result; the redraw asked for here already reads the edited shape.
  function edit(op, args, undo = true) {
    const done = host.lfoEdit(S.lfo, op, args, undo).then((r) => {
      if (r < 0) flash();
      return r;
    });
    requestDraw();
    return done;
  }

  let drawQueued = false;
  function requestDraw() {
    if (drawQueued) return;
    drawQueued = true;
    requestAnimationFrame(() => {
      drawQueued = false;
      syncShared();
      drawAll();
    });
  }

  // --- tabs: LFO 7-10 appear once one of them (or LFO 6) is assigned; badges count matrix rows ---
  const head = document.createElement('div');
  head.className = 's2-panel-head s2-lfo-tabs';
  const foldTitle = document.createElement('span');
  foldTitle.className = 's2-panel-title s2-fold-title';
  foldTitle.textContent = 'LFO';
  head.appendChild(foldTitle);
  const tabStrip = document.createElement('div');
  tabStrip.className = 'lfo2-tabstrip';
  tabStrip.setAttribute('role', 'tablist');
  tabStrip.setAttribute('aria-label', 'LFOs');
  head.appendChild(tabStrip);
  hscrollStrip(tabStrip);
  const tabs = [];
  const panes = [];
  let copyFrom = -1;
  function selectLfo(l) {
    S.lfo = l;
    tabs.forEach((tb, idx) => {
      tb.classList.toggle('is-active', idx === l);
      tb.setAttribute('aria-selected', idx === l ? 'true' : 'false');
    });
    panes.forEach((p, idx) => p.classList.toggle('is-active', idx === l));
    requestDraw();
  }
  for (let l = 0; l < NUM_LFOS; l++) {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 's2-flt-tab' + (l === 0 ? ' is-active' : '');
    b.textContent = `LFO ${l + 1}`;
    b.title = 'Alt-drag onto another LFO tab to copy all settings';
    b.addEventListener('click', () => selectLfo(l));
    // Alt-drag one tab onto another copies all of its settings
    b.addEventListener('pointerdown', (e) => {
      copyFrom = e.altKey ? l : -1;
    });
    b.addEventListener('pointerup', () => {
      if (copyFrom >= 0 && copyFrom !== l) host.lfoCopy(copyFrom, l).then((ok) => ok && selectLfo(l));
      copyFrom = -1;
    });
    bindLongPress(b, lfoSourceId(l));
    b.setAttribute('role', 'tab');
    b.setAttribute('aria-selected', l === 0 ? 'true' : 'false');
    tabStrip.appendChild(b);
    tabs.push(b);
  }
  const scale = mountParamKnob(head, 3710, { label: 'LFO SCALE', ...KNOB, size: 26 });
  scale.el.title = 'Rate scaling for every LFO';
  card.appendChild(head);

  function syncTabs() {
    const a = host.lfoAssignments();
    tabs.forEach((b, l) => {
      b.hidden = l >= a.visible && l !== S.lfo;
      b.textContent = `LFO ${l + 1}` + (a.counts[l] ? ` (${a.counts[l]})` : '');
    });
  }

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
    const snapOn = (e) => ((e.altKey ? !S.snap : S.snap) ? 1 : 0);
    // One undo step per drag: the Rust engine keeps the state marked at pointer down and pushes it with the first edit that takes
    const gestureEdit = (op, args) => edit(op, args, 'mark');

    function hitTest(view, pos, touch) {
      const tol = touch ? 18 : 10;
      const lbX = view.loopX >= 0 ? toPx(view.loopX, 0)[0] : null;
      // The LOOP flag sits above the plot, right of its line, on top of any point at full height
      if (lbX !== null && pos.py < LFOED_PAD && pos.px > lbX - tol && pos.px < lbX + 26 + tol / 2) return { kind: 'loop' };
      const nearest = (list, r) => {
        let best = -1;
        let bestD = r * r;
        list.forEach((q, i) => {
          if (!q) return;
          const [x, y] = toPx(q[0], q[1]);
          const d = (x - pos.px) ** 2 + (y - pos.py) ** 2;
          if (d <= bestD) {
            bestD = d;
            best = i;
          }
        });
        return best;
      };
      const pi = nearest(view.points.map((p) => [p.x, p.y]), touch ? 18 : 11);
      if (pi >= 0) return { kind: 'point', i: pi };
      const hi = nearest(view.handles, touch ? 15 : 9);
      if (hi >= 0) return { kind: 'curve', i: hi };
      if (lbX !== null && Math.abs(lbX - pos.px) < tol) return { kind: 'loop' };
      return { kind: 'none' };
    }

    function onDown(e) {
      if (gesture || (e.pointerType === 'mouse' && e.button !== 0)) return;
      e.preventDefault();
      const view = viewOf(S.lfo, plot().w);
      if (!view || view.type !== 0) return;
      const pos = fromEvent(e);
      const now = e.timeStamp;
      try {
        canvas.setPointerCapture(e.pointerId);
      } catch (_) {}
      gesture = { id: e.pointerId, kind: 'none', start: pos, moved: false };
      host.lfoMark();

      // Shift-Cmd/Ctrl-click a point: loopback point here
      if (e.shiftKey && (e.ctrlKey || e.metaKey)) {
        const at = hitTest(view, pos, e.pointerType !== 'mouse');
        if (at.kind === 'point') {
          edit(LFO_OP.Select, [at.i, 0]);
          gestureEdit(LFO_OP.LoopbackAtSelection, []);
          gesture.kind = 'none';
          return;
        }
      }
      const tool = S.tool === 0 && e.shiftKey ? S.shiftTool : S.tool;
      if (tool !== 0) {
        gesture.kind = 'paint';
        gesture.tool = tool;
        gestureEdit(LFO_OP.Paint, [pos.x, pos.y, tool, snapOn(e)]);
        lastDown = null;
        return;
      }

      const hit = hitTest(view, pos, e.pointerType !== 'mouse');
      const dbl = lastDown && now - lastDown.t < 420 && Math.hypot(lastDown.px - pos.px, lastDown.py - pos.py) < 26;
      lastDown = dbl ? null : { t: now, px: pos.px, py: pos.py };
      if (dbl) {
        if (hit.kind === 'point') gestureEdit(LFO_OP.RemovePoints, [hit.i]);
        else if (hit.kind === 'curve') gestureEdit(LFO_OP.CurveReset, [hit.i]);
        else {
          const g = gesture;
          gestureEdit(LFO_OP.AddPoint, [pos.x, pos.y, snapOn(e)]).then((at) => {
            if (at > 0 && gesture === g) Object.assign(g, { kind: 'point', i: at - 1 });
          });
        }
        return;
      }
      gesture.kind = hit.kind;
      gesture.i = hit.i;
      const toggle = e.ctrlKey || e.metaKey;
      if (hit.kind === 'point') {
        // A point already in the selection keeps it, so the drag moves them all; Cmd/Ctrl adds it and drags
        // relatively (closer points move more), and a Cmd/Ctrl click without a drag deselects it
        const sel = view.points[hit.i].sel;
        edit(LFO_OP.Select, [hit.i, sel ? 2 : toggle ? 1 : 0]);
        gesture.relative = toggle;
        gesture.unselect = toggle && sel;
      } else if (hit.kind === 'none') {
        gesture.kind = 'rect';
        gesture.add = toggle;
        if (!toggle) edit(LFO_OP.Select, [-1, 0]);
      }
    }

    function onMove(e) {
      if (!gesture || e.pointerId !== gesture.id) return;
      e.preventDefault();
      const pos = fromEvent(e);
      if (!gesture.moved && Math.hypot(pos.px - gesture.start.px, pos.py - gesture.start.py) < 4) return;
      gesture.moved = true;
      lastDown = null;
      if (gesture.kind === 'paint') gestureEdit(LFO_OP.Paint, [pos.x, pos.y, gesture.tool, snapOn(e)]);
      else if (gesture.kind === 'point') gestureEdit(LFO_OP.MovePoint, [gesture.i, pos.x, pos.y, snapOn(e), gesture.relative ? 1 : 0]);
      else if (gesture.kind === 'curve') gestureEdit(LFO_OP.CurveDrag, [gesture.i, pos.y, e.altKey ? 1 : 0]);
      else if (gesture.kind === 'loop') gestureEdit(LFO_OP.Loopback, [pos.x, snapOn(e)]);
      else if (gesture.kind === 'rect') {
        gesture.rect = [gesture.start, pos];
        edit(LFO_OP.SelectRect, [gesture.start.x, gesture.start.y, pos.x, pos.y, gesture.add ? 1 : 0]);
      }
    }

    function onUp(e) {
      if (!gesture || e.pointerId !== gesture.id) return;
      if (gesture.unselect && !gesture.moved) edit(LFO_OP.Select, [gesture.i, 1]);
      gesture = null;
      requestDraw();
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

    const stroke = (ctx, style, width, dash) => {
      ctx.strokeStyle = style;
      ctx.lineWidth = width;
      if (dash) ctx.setLineDash(dash);
      ctx.stroke();
      if (dash) ctx.setLineDash([]);
    };
    let shapeGrad = null;
    let shapeGradKey = '';
    const shapeFill = (ctx, p) => {
      const key = `${p.y}:${p.h}`;
      if (!shapeGrad || shapeGradKey !== key) {
        shapeGrad = ctx.createLinearGradient(0, p.y, 0, p.y + p.h);
        shapeGrad.addColorStop(0, uiTint(UI_THEME.mod, 0.22));
        shapeGrad.addColorStop(1, uiTint(UI_THEME.mod, 0));
        shapeGradKey = key;
      }
      return shapeGrad;
    };
    const path = (ctx, pts) => {
      ctx.beginPath();
      pts.forEach(([x, y], i) => {
        const q = toPx(x, y);
        if (i === 0) ctx.moveTo(q[0], q[1]);
        else ctx.lineTo(q[0], q[1]);
      });
    };
    const pairs = (flat) => Array.from({ length: flat.length / 2 }, (_, i) => [flat[2 * i], flat[2 * i + 1]]);

    function drawGrid(ctx, p, view) {
      ctx.beginPath();
      for (let i = 0; i <= view.gridX; i++) {
        const x = Math.round(p.x + (i / view.gridX) * p.w) + 0.5;
        ctx.moveTo(x, p.y);
        ctx.lineTo(x, p.y + p.h);
      }
      for (let i = 0; i <= view.gridY; i++) {
        const y = Math.round(p.y + (i / view.gridY) * p.h) + 0.5;
        ctx.moveTo(p.x, y);
        ctx.lineTo(p.x + p.w, y);
      }
      stroke(ctx, uiTint(UI_THEME.ink, 0.06), 1);
    }

    function drawShape(ctx, p, view) {
      const line = pairs(view.line);
      path(ctx, line);
      ctx.lineTo(p.x + p.w, p.y + p.h);
      ctx.lineTo(p.x, p.y + p.h);
      ctx.closePath();
      ctx.fillStyle = shapeFill(ctx, p);
      ctx.fill();
      path(ctx, line);
      ctx.lineJoin = 'round';
      uiBloom(ctx, UI_THEME.mod);
      stroke(ctx, UI_THEME.mod, UI_THEME.trace);
      uiBloomOff(ctx);
      // Output after the DEPTH / SKEW / STEPS / INV extras, when any is in use
      const out = view.output;
      if (out.length > 1) {
        path(ctx, Array.from(out, (v, i) => [i / (out.length - 1), v]));
        stroke(ctx, uiTint(UI_THEME.sigHi, 0.75), 1.2, [3, 3]);
      }
    }

    // Shaded bars: how far the LFO busses can move each modulated point
    function drawBusRanges(ctx, view) {
      ctx.fillStyle = uiTint(UI_THEME.sigHi, 0.22);
      view.points.forEach((pt) => {
        if (pt.bus[1] && pt.yRange[1] > pt.yRange[0]) {
          const [x, y0] = toPx(pt.x, pt.yRange[1]);
          ctx.fillRect(x - 3, y0, 6, toPx(pt.x, pt.yRange[0])[1] - y0);
        }
        if (pt.bus[0] && pt.xRange[1] > pt.xRange[0]) {
          const [x0, y] = toPx(pt.xRange[0], pt.y);
          ctx.fillRect(x0, y - 3, toPx(pt.xRange[1], pt.y)[0] - x0, 6);
        }
      });
    }

    function drawPoints(ctx, view) {
      ctx.lineWidth = 1.2;
      // relative drag: selected points tinted by how far they follow, red (all the way) to violet (half)
      const weights = gesture && gesture.relative && gesture.kind === 'point' ? host.lfoDragWeights(S.lfo, gesture.i) : null;
      view.handles.forEach((h) => {
        if (!h) return;
        const [x, y] = toPx(h[0], h[1]);
        ctx.beginPath();
        ctx.arc(x, y, 3, 0, Math.PI * 2);
        ctx.fillStyle = UI_THEME.well;
        ctx.fill();
        stroke(ctx, UI_THEME.chrome, 1.2);
      });
      view.points.forEach((pt, i) => {
        const [x, y] = toPx(pt.x, pt.y);
        ctx.beginPath();
        ctx.arc(x, y, 3.6, 0, Math.PI * 2);
        ctx.fillStyle = pt.bus.some(Boolean) ? UI_THEME.sigHi : UI_THEME.chrome;
        ctx.fill();
        stroke(ctx, UI_THEME.night, 1);
        if (pt.sel) {
          ctx.beginPath();
          ctx.arc(x, y, 7.5, 0, Math.PI * 2);
          const w = weights ? weights[i] : 0;
          stroke(ctx, w > 0 ? `hsl(${Math.round(560 * (1 - w))}, 90%, 62%)` : UI_THEME.sigHi, 1.6);
        }
      });
    }

    function drawLiveLine(ctx, p, liveX) {
      const x = toPx(liveX, 0)[0];
      ctx.beginPath();
      ctx.moveTo(x, p.y);
      ctx.lineTo(x, p.y + p.h);
      stroke(ctx, uiTint(UI_THEME.ink, 0.55), 1);
    }

    function drawMarkers(ctx, p, view) {
      if (view.loopX >= 0) {
        const x = Math.round(toPx(view.loopX, 0)[0]) + 0.5;
        ctx.beginPath();
        ctx.moveTo(x, p.y);
        ctx.lineTo(x, p.y + p.h);
        stroke(ctx, UI_THEME.sigHi, 1.2, [4, 3]);
        ctx.fillStyle = UI_THEME.sigHi;
        ctx.font = '700 8px sans-serif';
        ctx.fillRect(x - 0.5, 1, 26, 10);
        ctx.fillStyle = UI_THEME.well;
        ctx.fillText('LOOP', x + 2, 9);
      }
      if (view.phase > 0.001) {
        const x = toPx(view.phase, 0)[0];
        ctx.beginPath();
        ctx.moveTo(x, p.y + p.h - 1);
        ctx.lineTo(x - 4, cssH - 1);
        ctx.lineTo(x + 4, cssH - 1);
        ctx.closePath();
        ctx.fillStyle = UI_THEME.modHi;
        ctx.fill();
      }
      if (gesture && gesture.rect) {
        const [a, b] = gesture.rect.map((q) => toPx(q.x, q.y));
        ctx.strokeStyle = UI_THEME.sigHi;
        ctx.setLineDash([3, 2]);
        ctx.strokeRect(Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.abs(a[0] - b[0]), Math.abs(a[1] - b[1]));
        ctx.setLineDash([]);
      }
    }

    // The shape, grid and points are painted once into `base`; a telemetry frame copies it and adds the live parts
    const base = document.createElement('canvas');
    let baseView = null;
    function draw(liveOnly) {
      const r = canvas.getBoundingClientRect();
      if (r.width < 2 || r.height < 2) {
        painted = null;
        return;
      }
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
      const p = plot();
      const l = S.lfo;
      const view = viewOf(l, p.w);
      if (!view) return;
      const type = view.type;

      if (!liveOnly || view !== baseView || base.width !== bw || base.height !== bh) {
        base.width = bw;
        base.height = bh;
        const b = base.getContext('2d');
        b.setTransform(dpr, 0, 0, dpr, 0, 0);
        paintBase(b, p, view);
        baseView = view;
      }
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.clearRect(0, 0, bw, bh);
      ctx.drawImage(base, 0, 0);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

      const liveX = telLfoX(S.telemetry, l);
      const liveY = telLfoY(S.telemetry, l);
      const live = Number.isFinite(liveX) && Number.isFinite(liveY);
      if (type === 0 && live) drawLiveLine(ctx, p, _lfoedClamp(liveX, 0, 1));

      // Rust's live tail (S&H: its held levels) and dot, in display units
      const trace = host.lfoTrace(l);
      if (trace && type !== 0 && trace.line.length > 2) {
        path(ctx, pairs(trace.line));
        stroke(ctx, type === 3 ? uiTint(UI_THEME.mod, 0.5) : UI_THEME.modHi, type === 3 ? 2 : 1.8);
      }
      if (trace && live) {
        const q = toPx(trace.dot[0], trace.dot[1]);
        ctx.beginPath();
        ctx.arc(q[0], q[1], 4, 0, Math.PI * 2);
        ctx.fillStyle = UI_THEME.modGlint;
        ctx.fill();
        stroke(ctx, UI_THEME.mod, 1.8);
      }
    }

    function paintBase(ctx, p, view) {
      const type = view.type;
      uiPaintWell(ctx, cssW, cssH, 'mod');
      if (type === 0) drawGrid(ctx, p, view);
      ctx.beginPath();
      ctx.moveTo(p.x, Math.round(p.y + p.h / 2) + 0.5);
      ctx.lineTo(p.x + p.w, Math.round(p.y + p.h / 2) + 0.5);
      ctx.moveTo(Math.round(p.x + p.w / 2) + 0.5, p.y);
      ctx.lineTo(Math.round(p.x + p.w / 2) + 0.5, p.y + p.h);
      stroke(ctx, uiTint(UI_THEME.ink, 0.14), 1);

      if (type === 0) {
        drawShape(ctx, p, view);
        drawBusRanges(ctx, view);
        drawPoints(ctx, view);
        drawMarkers(ctx, p, view);
      } else if (type === 4) {
        path(ctx, pairs(view.line));
        uiBloom(ctx, UI_THEME.mod);
        stroke(ctx, uiTint(UI_THEME.mod, 0.65), UI_THEME.trace);
        uiBloomOff(ctx);
      } else if (type === 1 || type === 2) {
        path(ctx, pairs(view.line));
        stroke(ctx, uiTint(UI_THEME.mod, 0.3), 1);
      }
    }

    const ed = { canvas, draw };
    editors.push(ed);
    if (typeof ResizeObserver === 'function') new ResizeObserver(() => (painted = null)).observe(canvas);
    return ed;
  }

  function drawAll(liveOnly) {
    for (let i = 0; i < editors.length; i++) editors[i].draw(liveOnly);
  }

  // --- shape presets: factory shapes come from the Rust engine, user shapes from localStorage ---
  const browse = { cat: 'All', query: '', withRate: false, last: new Array(NUM_LFOS).fill(-1) };

  function allShapes() {
    const out = [];
    const factory = typeof host.getLfoFactoryShapes === 'function' ? host.getLfoFactoryShapes() : [];
    factory.forEach((f) => out.push({ folder: f.category, name: f.name, factory: f, user: false }));
    _lfoedLoadUserShapes().forEach((s) => out.push({ folder: 'User', name: s.name, shape: s, user: true }));
    return out;
  }

  const entryShape = (e) => (e.factory ? e.factory.index : e.shape.pts);

  function currentShapeIndex(list) {
    const last = browse.last[S.lfo];
    if (last >= 0 && last < list.length && host.lfoPlaysShape(S.lfo, entryShape(list[last]))) return last;
    const fi = host.lfoFactoryMatch(S.lfo);
    if (fi >= 0) return list.findIndex((e) => e.factory && e.factory.index === fi);
    return list.findIndex((e) => e.user && host.lfoPlaysShape(S.lfo, e.shape.pts));
  }

  function loadEntry(e, idx) {
    browse.last[S.lfo] = idx;
    if (e.factory) {
      host.pushUndo();
      host.loadLfoFactoryShape(S.lfo, e.factory.index, browse.withRate);
    } else {
      host.lfoLoadPoints(S.lfo, e.shape.pts, Array.isArray(e.shape.grid) ? e.shape.grid : null);
    }
    requestDraw();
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
    const view = viewOf(S.lfo);
    if (!view) return false;
    const list = _lfoedLoadUserShapes().filter((s) => s.name !== name);
    list.push({ name, grid: [view.gridX, view.gridY], pts: host.lfoPoints(S.lfo) });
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

  // A menu overlay of [label, action, disabled] items; an action may return a further item list.
  function openMenu(title, items) {
    const { box, close } = openOverlay(title, 'lfo2-menu');
    items.forEach(([label, fn, disabled]) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 's2-toggle s2-menu-item';
      b.textContent = label;
      b.disabled = !!disabled;
      b.addEventListener('click', () => {
        close();
        const sub = fn();
        if (Array.isArray(sub)) openMenu(label, sub);
      });
      box.appendChild(b);
    });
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
    browse.query = '';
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
    const imp = document.createElement('button');
    imp.type = 'button';
    imp.className = 's2-toggle lfo2-save-shape lfo2-import-shape';
    imp.textContent = 'IMPORT';
    imp.title = 'Import LFO shape files (.XferShape, .shp), a zip of them, or drop them on the page';
    imp.addEventListener('click', () => {
      closeOverlay();
      pickFiles({ multiple: true }).then((files) => {
        if (files.length) importAndReport(host, files, { target: ASSET_TARGET.PAGE }).then(syncShared);
      });
    });
    tools.append(search, rate, save, imp);
    box.appendChild(tools);

    const folders = [];
    list.forEach((e) => {
      if (!folders.includes(e.folder)) folders.push(e.folder);
    });
    if (!folders.includes('User')) folders.push('User');
    if (browse.cat !== 'All' && !folders.includes(browse.cat)) browse.cat = 'All';
    const chips = document.createElement('div');
    chips.className = 'lfo2-cats';
    chips.setAttribute('aria-label', 'Shape categories');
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
    hscrollStrip(chips);
    const body = document.createElement('div');
    body.className = 'lfo2-browse-list';
    box.appendChild(body);

    function shapeButton(e, idx) {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'lfo2-shape' + (idx === cur ? ' is-active' : '');
      b.dataset.shape = e.name;
      b.dataset.index = String(idx);
      const label = document.createElement('span');
      label.textContent = e.name;
      b.appendChild(label);
      host.lfoShapeCurve(entryShape(e), 61).then((curve) => b.insertAdjacentHTML('afterbegin', _lfoedThumb(curve)));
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
        if (!q && browse.cat !== 'All' && browse.cat !== folder) return;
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

  // The busses in use plus the next free one for the selected points' axis, then (when the synth offers it)
  // the source that drives the bus
  function busItems(axis) {
    const view = viewOf(S.lfo);
    if (!view) return [];
    const used = new Set(view.points.flatMap((p) => p.bus.filter(Boolean)));
    const free = host.lfoNextBusParam(S.lfo, 0);
    if (free) used.add(host.lfoBusOfParam(S.lfo, free));
    return [...used].sort((a, b) => a - b).map((k) => [
      `LFO Bus ${k}`,
      () => {
        edit(LFO_OP.AssignBus, [axis, k]);
        if (typeof routeSource !== 'function') return null;
        const dest = lfoBusParam(S.lfo, k - 1);
        return MOD_SOURCE_NAMES.map((name, src) => [name, () => routeSource(src, dest), src === 0]).slice(1).filter((e) => e[0]);
      },
    ]);
  }

  function openShapeMenu() {
    const view = viewOf(S.lfo);
    if (!view) return;
    const l = S.lfo;
    const sel = view.selected > 0;
    const loopSet = host.getParam(lfoAuxParam(l, 2)) < 0.999;
    openMenu(`LFO ${l + 1} GRAPH`, [
      ['Default', () => edit(LFO_OP.Default, [])],
      ['Random (Curved)', () => edit(LFO_OP.Random, [0])],
      ['Random (Flat)', () => edit(LFO_OP.Random, [1])],
      ...LFOED_OSCS.map((o, i) => [`Wavetable ${o} to LFO`, () => edit(LFO_OP.WavetableToLfo, [i])]),
      ['Save Shape...', () => saveUserShape() && syncShared()],
      ['Shift-Key Function', () => LFOED_TOOLS.slice(1).map(([, t, title]) => [(t === S.shiftTool ? '• ' : '') + title.split(':')[0], () => (S.shiftTool = t)])],
      ['Modulate Selected Points', () => LFOED_AXES.map((ax, i) => [ax, () => busItems(i)]), !sel],
      ['Remove Point Modulation', () => LFOED_AXES.map((ax, i) => [ax, () => edit(LFO_OP.AssignBus, [i, 0])]), !sel],
      ['Set Loopback Point Here', () => edit(LFO_OP.LoopbackAtSelection, []), !sel],
      ['Remove Loopback Point', () => edit(LFO_OP.ClearLoopback, []), !loopSet],
      ['Remove Selected Points', () => edit(LFO_OP.RemovePoints, [-1]), !sel],
      ['Set Start Point Here', () => edit(LFO_OP.StartAtSelection, []), !sel],
      ['Flip Vertical', () => edit(LFO_OP.FlipV, [])],
      ['Flip Horizontal', () => edit(LFO_OP.FlipH, [])],
      ['Shift Left (1 grid)', () => edit(LFO_OP.Shift, [-1])],
      ['Shift Right (1 grid)', () => edit(LFO_OP.Shift, [1])],
      ['Snap All Points to Grid', () => edit(LFO_OP.SnapAll, [])],
      ['Copy Settings to LFO...', () => tabs.map((_, d) => [`LFO ${d + 1}`, () => {
        host.lfoCopy(l, d).then((ok) => ok && selectLfo(d));
      }, d === l])],
      ...LFOED_OSCS.map((o, i) => [`LFO to Wavetable ${o}`, () => host.lfoToWavetable(l, i)]),
    ]);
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
    LFOED_TOOLS.forEach(([icon, tool, title]) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'lfo2-tool';
      b.dataset.tool = icon;
      b.title = title;
      b.setAttribute('aria-label', title);
      b.innerHTML = _lfoedToolIcon(icon);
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

  // X / Y drop targets for the selected points: a source dropped here drives the next free LFO bus
  function buildBusTargets(bar) {
    const btns = [0, 1].map((axis) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 's2-toggle s2-mod-switch lfo2-bus-btn';
      b.textContent = LFOED_AXES[axis];
      b.title = `Drop a modulation source here to move the selected points along ${LFOED_AXES[axis]}`;
      bar.appendChild(b);
      return b;
    });
    sharedSyncs.push(() => {
      const view = viewOf(S.lfo);
      const show = !!view && view.type === 0 && view.selected > 0;
      busDrop.x = show ? host.lfoNextBusParam(S.lfo, 0) : 0;
      busDrop.y = show ? host.lfoNextBusParam(S.lfo, 1) : 0;
      [busDrop.x, busDrop.y].forEach((id, axis) => {
        btns[axis].hidden = !id;
        btns[axis].dataset.paramId = String(id);
        btns[axis].classList.toggle('is-mod-dest', !!id);
      });
    });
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
    dir.addEventListener('change', () => host.setParam(lfoAuxParam(S.lfo, 0), Number(dir.value), true));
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
      sel.addEventListener('change', () => edit(LFO_OP.Grid, axis === 0 ? [Number(sel.value), 0] : [0, Number(sel.value)], false));
      wrap.append(ic, sel);
      bar.appendChild(wrap);
      return sel;
    };
    const gy = mkGrid(1, '☰', 'Grid rows');
    const gx = mkGrid(0, '|||', 'Grid columns');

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
    buildBusTargets(bar);

    const more = document.createElement('button');
    more.type = 'button';
    more.className = 's2-toggle lfo2-menu-btn';
    more.textContent = '⋯';
    more.title = 'Shapes, flip, shift, loopback, point modulation and other graph tools';
    more.setAttribute('aria-label', 'Graph tools');
    more.addEventListener('click', openShapeMenu);
    bar.appendChild(more);

    sharedSyncs.push(() => {
      const view = viewOf(S.lfo);
      if (!view) return;
      const list = allShapes();
      const idx = currentShapeIndex(list);
      shapeBtn.textContent = idx >= 0 ? list[idx].name : 'Custom';
      dir.value = String(Math.round(host.getParam(lfoAuxParam(S.lfo, 0))));
      gx.value = String(view.gridX);
      gy.value = String(view.gridY);
      snap.classList.toggle('is-active', S.snap);
      snap.setAttribute('aria-pressed', S.snap ? 'true' : 'false');
      bar.classList.toggle('is-disabled', view.type !== 0);
    });
    return bar;
  }

  function syncShared() {
    for (let i = 0; i < toolSyncs.length; i++) toolSyncs[i]();
    for (let i = 0; i < sharedSyncs.length; i++) sharedSyncs[i]();
    card.classList.toggle('lfo2-nograph', !isGraphType());
    syncTabs();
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
  attachResize({
    host,
    area: 'lfo',
    label: 'LFO graph',
    target: canvas,
    place: (el) => card.appendChild(el),
    apply: (px) => {
      canvas.style.height = px ? px + 'px' : '';
      requestDraw();
    },
  });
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
    typeSel.addEventListener('change', () => host.setParam(lfoParam(l, 0), Number(typeSel.value), true));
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
      b.addEventListener('click', () => host.setParam(lfoParam(l, 2), v, true));
      trigBox.appendChild(b);
      return b;
    });
    modeRow.appendChild(trigBox);
    modeRow.appendChild(makeToggle(lfoAuxParam(l, 1), 'MONO', 'is-cyan lfo2-mono'));
    const shView = document.createElement('select');
    shView.className = 's2-select lfo2-sh-view';
    shView.setAttribute('aria-label', 'S&H view');
    shView.title = 'S&H cycles shown';
    ['VIEW 1', 'VIEW 2', 'VIEW 4', 'VIEW 8'].forEach((n, i) => {
      const o = document.createElement('option');
      o.value = String(i);
      o.textContent = n;
      shView.appendChild(o);
    });
    shView.addEventListener('change', () => host.setParam(lfoAuxParam(l, 7), Number(shView.value), true));
    modeRow.appendChild(shView);
    pane.appendChild(modeRow);

    const rateRow = document.createElement('div');
    rateRow.className = 'lfo2-rate-row';
    const syncToggle = makeToggle(lfoAuxParam(l, 4), 'HOST', 'is-cyan');
    syncToggle.title = 'Anchor the LFO phase to the song position';
    syncToggle.classList.add('lfo2-host');
    rateRow.appendChild(syncToggle);

    const unit = document.createElement('div');
    unit.className = 'lfo2-unit';
    const unitBtns = [['BPM', 1], ['HZ', 0]].map(([name, v]) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 's2-toggle is-cyan';
      b.textContent = name;
      b.addEventListener('click', () => {
        host.lfoEdit(l, LFO_OP.SetSync, [v]).then(syncPane);
      });
      unit.appendChild(b);
      return b;
    });
    const x10 = document.createElement('button');
    x10.type = 'button';
    x10.className = 's2-toggle is-cyan lfo2-opt';
    x10.textContent = 'x10';
    x10.title = 'Ten times the Hz rate, up to 1000 Hz';
    x10.addEventListener('click', () => host.lfoEdit(l, LFO_OP.ToggleRateOpt, [4], true));
    unit.appendChild(x10);
    rateRow.appendChild(unit);

    const rateBox = document.createElement('div');
    rateBox.className = 'lfo2-rate';
    // BPM: the RATE knob steps through the note values the Rust engine offers (TRIP / DOT add theirs)
    let rateList = [];
    // The Rust engine's answer lags a drag by a round trip: the knob stays under the finger until release
    let rateDrag = false;
    const rateName = ([d, td]) => `${LFO_SYNC_DIV_NAMES[d] || `Div ${d}`}${td === 1 ? ' T' : td === 2 ? ' D' : ''}`;
    const rateAt = (v) => rateList[Math.round(Math.max(0, Math.min(1, v)) * Math.max(0, rateList.length - 1))];
    const rateSync = createKnob(rateBox, {
      label: 'RATE',
      ...KNOB,
      value: 0.5,
      format: (v) => (rateList.length ? rateName(rateAt(v)) : ''),
      onStart: () => {
        rateDrag = true;
        host.pushUndo();
      },
      onChange: (v) => {
        const e = rateAt(v);
        if (!e) return;
        const [div, td] = e;
        if (Math.round(host.getParam(lfoParam(l, 5))) !== div) host.setParam(lfoParam(l, 5), div, false);
        if (Math.round(host.getParam(lfoAuxParam(l, 3))) !== td) host.setParam(lfoAuxParam(l, 3), td, false);
      },
      onEnd: () => {
        rateDrag = false;
      },
    });
    const rateKnob = mountParamKnob(rateBox, lfoParam(l, 3), { label: 'RATE', ...KNOB });
    rateRow.appendChild(rateBox);

    const optBtns = [['TRIP', 1], ['DOT', 2]].map(([name, bit]) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 's2-toggle is-cyan lfo2-opt';
      b.textContent = name;
      b.title = name === 'TRIP' ? 'Offer triplet note values on RATE' : 'Offer dotted note values on RATE';
      b.addEventListener('click', () => host.lfoEdit(l, LFO_OP.ToggleRateOpt, [bit], true));
      rateRow.appendChild(b);
      return b;
    });
    const swing = makeToggle(lfoAuxParam(l, 5), 'SWING', 'is-cyan');
    swing.title = 'Synced rate follows the global swing';
    swing.classList.add('lfo2-swing');
    rateRow.appendChild(swing);

    // With BPM on, RISE and DELAY are note values
    const timeDivs = host.lfoTimeDivs();
    const divName = (v) => (Math.round(v) < 1 ? 'OFF' : LFO_SYNC_DIV_NAMES[timeDivs[Math.round(v) - 1]] || '');
    const timeKnobs = [[9, 1, 'RISE'], [8, 0, 'DELAY']].map(([k, d, label]) => [
      mountParamKnob(rateRow, lfoParam(l, k), { label, ...KNOB }),
      mountParamKnob(rateRow, 3720 + 4 * l + d, { label, ...KNOB, format: divName }),
    ]);
    const timeSync = makeToggle(3722 + 4 * l, 'SYNC', 'is-cyan');
    timeSync.title = 'DELAY and RISE as note values';
    timeSync.classList.add('lfo2-tsync');
    rateRow.appendChild(timeSync);
    mountParamKnob(rateRow, lfoParam(l, 6), { label: 'SMOOTH', ...KNOB });
    const phaseKnob = mountParamKnob(rateRow, lfoParam(l, 7), { label: 'PHASE', ...KNOB });
    const phaseSnap = makeToggle(lfoAuxParam(l, 6), 'SNAP', 'is-cyan');
    phaseSnap.title = 'Snap PHASE to the vertical grid lines';
    phaseSnap.classList.add('lfo2-psnap');
    rateRow.appendChild(phaseSnap);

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

    function syncRateMenu() {
      const { list, cur } = host.lfoRateMenu(l);
      rateList = list;
      if (cur >= 0 && list.length > 1 && !rateDrag) rateSync.setValue(cur / (list.length - 1));
    }

    function syncPane() {
      const type = lfoType(l);
      typeSel.value = String(type);
      const trig = Math.round(host.getParam(lfoParam(l, 2)));
      trigBtns.forEach((b, v) => {
        b.classList.toggle('is-active', v === trig);
        b.setAttribute('aria-checked', v === trig ? 'true' : 'false');
      });
      const bpm = host.getParam(lfoParam(l, 4)) >= 0.5;
      unitBtns[0].classList.toggle('is-active', bpm);
      unitBtns[1].classList.toggle('is-active', !bpm);
      unitBtns[0].setAttribute('aria-pressed', bpm ? 'true' : 'false');
      unitBtns[1].setAttribute('aria-pressed', bpm ? 'false' : 'true');
      rateSync.el.hidden = !bpm;
      rateKnob.el.hidden = bpm;
      const opts = Math.round(host.getParam(1790 + l));
      optBtns.forEach((b, i) => {
        const on = !!(opts & (i + 1));
        b.classList.toggle('is-active', on);
        b.setAttribute('aria-pressed', on ? 'true' : 'false');
        b.disabled = !bpm;
      });
      x10.hidden = bpm;
      const timed = bpm && host.getParam(3722 + 4 * l) >= 0.5;
      timeSync.hidden = !bpm;
      timeKnobs.forEach(([ms, div]) => {
        ms.el.hidden = timed;
        div.el.hidden = !timed;
      });
      x10.classList.toggle('is-active', !!(opts & 4));
      x10.setAttribute('aria-pressed', opts & 4 ? 'true' : 'false');
      syncRateMenu();
      shView.hidden = type !== 3;
      shView.value = String(Math.round(host.getParam(lfoAuxParam(l, 7))));
      // PHASE has no effect on the chaos types and is hidden for S&H
      phaseKnob.el.classList.toggle('lfo2-dim', type === 1 || type === 2);
      phaseKnob.el.hidden = type === 3;
      phaseSnap.hidden = type !== 0;
      moreBtn.classList.toggle('is-active', pane.classList.contains('is-more'));
      moreBtn.classList.toggle('lfo2-has-extra', host.lfoExtrasActive(l));
      if (l === S.lfo) requestDraw();
    }

    [0, 1, 2, 4, 5, 7].forEach((k) => registerSync(lfoParam(l, k), syncPane));
    [0, 2, 3, 7].forEach((k) => registerSync(lfoAuxParam(l, k), syncPane));
    for (let k = 0; k < 4; k++) registerSync(lfoExtParam(l, k), syncPane);
    registerSync(1780 + l, syncPane);
    registerSync(1790 + l, syncPane);
    registerSync(3722 + 4 * l, syncPane);
    syncPane();
    paneSyncs.push(syncPane);

    card.appendChild(pane);
    panes.push(pane);
  }

  host.on('refresh', requestDraw);
  host.on('preset', requestDraw);
  // The shape, rate menu and tab counts are Rust reads
  host.on('view', () => {
    paneSyncs.forEach((fn) => fn());
    requestDraw();
  });
  host.on('param', (id, val) => {
    if (_lfoedMatrixDest(id) && val && (val === busDrop.x || val === busDrop.y)) {
      // A source dropped on a point's X / Y target: put the selected points on that bus
      edit(LFO_OP.AssignBus, [val === busDrop.x ? 0 : 1, host.lfoBusOfParam(S.lfo, val)], false);
    }
    if (_lfoedMatrixDest(id) || host.rule('lfo_owns_param', id)) requestDraw();
  });

  function draw(telemetry) {
    if (telemetry) {
      S.telemetry = telemetry;
      const live = [S.lfo, telLfoX(telemetry, S.lfo), telLfoY(telemetry, S.lfo)];
      if (painted && live.every((v, i) => Object.is(v, painted[i]))) return;
      painted = live;
    } else {
      syncShared();
      painted = null;
    }
    if (card.offsetParent !== null) drawAll(!!telemetry);
    else painted = null;
  }

  // Folded header: the shown LFO, its shape or type, trigger mode and the rate readout the knob shows
  setCardSummary(card, () => {
    const l = S.lfo;
    const type = lfoType(l);
    let shape = (LFOED_TYPES.find(([v]) => v === type) || [0, ''])[1];
    if (type === 0) {
      const list = allShapes();
      const idx = currentShapeIndex(list);
      shape = idx >= 0 ? list[idx].name : 'Custom';
    }
    const trig = ['FREE', 'RETRIG', 'ENVELOPE'][Math.round(host.getParam(lfoParam(l, 2)))] || '';
    const rate = panes[l] && panes[l].querySelector('.lfo2-rate .knob-widget:not([hidden]) .knob-value');
    return [`LFO ${l + 1}`, shape, trig, rate ? rate.textContent.trim() : ''].filter(Boolean).join(' · ');
  });

  syncShared();
  return { el: card, draw };
}
