// reference-style MIX page, MATRIX page and filter panel. Built by ui-synth.js, which passes its
// widget helpers in `ctx` so every control shares the same undo / mod-ring / sync plumbing.

import {
  PARAM_ID,
  PARAM_META,
  MIX_PARAM,
  MIX_CHANNEL_NAMES,
  MOD_SOURCE_NAMES,
  MOD_SOURCE_COLORS,
  MOD_SLOT_COUNT,
  MOD_DEST_GROUPS,
  modDestName,
  matrixParam,
  matrixOutputParam,
  matrixAuxCurveParam,
  oscParam,
  isModDest,
  lfoSourceId,
  normToFreq,
  freqToNorm,
} from './params.js';
import {
  FILTER_TYPE_GROUPS,
  FILTER_TYPE_ORDER,
  FILTER_SETUPS,
  FILTER_SETUP_FIELDS,
  FILTER_SETUP_NOTE,
  filterTypeInfo,
} from './filter-presets.js';

const PG_ROUTE_F1 = 0;
const PG_ROUTE_F2 = 1;
const PG_ROUTE_BOTH = 2;
const PG_ROUTE_MAIN = 3;
const PG_ROUTE_DIRECT = 4;
const PG_ROUTE_NONE = 5;

function pgEl(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
}

// ---- Source routing (channels 0..4 = SUB, OSC A, OSC B, OSC C, NOISE) ----
function pgRouteParam(c) {
  if (c === 0) return PARAM_ID.SUB_ROUTE;
  if (c === 4) return PARAM_ID.NOISE_ROUTE;
  return oscParam(c - 1, 19);
}
function pgEnableParam(c) {
  if (c === 0) return PARAM_ID.SUB_ENABLED;
  if (c === 4) return PARAM_ID.NOISE_ENABLED;
  if (c >= 5) return 180 + (c - 5) * 10;
  return oscParam(c - 1, 0);
}
function pgRouteEnum(engine, c) {
  return Math.round(engine.getParam(pgRouteParam(c)));
}
function pgSetRouteEnum(engine, c, e) {
  engine.setParam(pgRouteParam(c), e, false);
}
// Which of the two filters a source feeds: [filter1, filter2]
function pgFilterSplit(engine, c) {
  const e = pgRouteEnum(engine, c);
  if (e === PG_ROUTE_F1) return [true, false];
  if (e === PG_ROUTE_F2) return [false, true];
  if (e !== PG_ROUTE_BOTH) return [false, false];
  const b = engine.getParam(MIX_PARAM.BALANCE + c);
  return [b < 0.999, b > 0.001];
}
function pgSetFilterSplit(engine, c, f1, f2) {
  const balId = MIX_PARAM.BALANCE + c;
  if (f1 && f2) {
    const b = engine.getParam(balId);
    if (b < 0.001 || b > 0.999) engine.setParam(balId, 0.5, false);
    pgSetRouteEnum(engine, c, PG_ROUTE_BOTH);
  } else if (f1) {
    engine.setParam(balId, 0, false);
    pgSetRouteEnum(engine, c, PG_ROUTE_F1);
  } else if (f2) {
    engine.setParam(balId, 1, false);
    pgSetRouteEnum(engine, c, PG_ROUTE_F2);
  } else {
    pgSetRouteEnum(engine, c, PG_ROUTE_MAIN);
  }
}
// The balance knob is the the reference synth "1 / 2" knob: its ends are the plain Filter 1 / Filter 2 routes.
function pgApplyBalance(engine, c) {
  const e = pgRouteEnum(engine, c);
  if (e > PG_ROUTE_BOTH) return;
  const b = engine.getParam(MIX_PARAM.BALANCE + c);
  const want = b < 0.001 ? PG_ROUTE_F1 : b > 0.999 ? PG_ROUTE_F2 : PG_ROUTE_BOTH;
  if (want !== e) pgSetRouteEnum(engine, c, want);
}

// ---- Filter response curve (display approximation of each engine filter type) ----
function pgFilterDb(kind, hz, cutoff, res, v) {
  const r = hz / Math.max(20, cutoff);
  const oct = Math.log2(r);
  const bump = (height, width) => height * Math.exp(-(oct * width) * (oct * width));
  const lp = (poles) => -10 * Math.log10(1 + Math.pow(r, 2 * poles));
  const hp = (poles) => -10 * Math.log10(1 + Math.pow(1 / r, 2 * poles));
  const q = 0.6 + res * 9;
  const bpDb = () => {
    const a = (1 - r * r) * (1 - r * r);
    const b = (r / q) * (r / q);
    return 10 * Math.log10(b / (a + b) + 1e-9);
  };
  switch (kind) {
    case 20:
    case 22:
      return lp(1);
    case 0:
    case 2:
      return lp(2) + bump(res * 18, 2.6);
    case 21:
    case 23:
      return lp(3) + bump(res * 18, 2.6);
    case 1:
    case 3:
      return lp(4) + bump(res * 18, 2.6);
    case 24:
      return hp(1);
    case 4:
      return hp(2) + bump(res * 16, 2.6);
    case 25:
      return hp(3) + bump(res * 16, 2.6);
    case 12:
      return hp(4) + bump(res * 16, 2.6);
    case 5:
      return bpDb() + res * 6;
    case 13:
      return 2 * bpDb() + res * 8;
    case 6:
    case 26: {
      const a = (1 - r * r) * (1 - r * r);
      const b = (r / q) * (r / q);
      return (kind === 26 ? 20 : 10) * Math.log10(a / (a + b) + 1e-6);
    }
    case 7:
    case 27:
      return (kind === 27 ? 2 : 1) * bump(6 + res * 14, 1.6 + res * 2);
    case 8:
    case 9: {
      const g = 0.25 + res * 0.7;
      const s = kind === 8 ? 1 : -1;
      const ph = 2 * Math.PI * r;
      return -10 * Math.log10(1 + g * g - 2 * s * g * Math.cos(ph)) - 2;
    }
    case 10: {
      const n1 = Math.exp(-Math.pow(oct * 3, 2));
      const n2 = Math.exp(-Math.pow((oct - 1.7) * 3, 2));
      return -(10 + res * 16) * Math.max(n1, n2);
    }
    case 11: {
      const f = (o, w) => Math.exp(-Math.pow((oct - o) * w, 2));
      return -9 + (10 + res * 12) * (f(0, 2.4) + 0.7 * f(1.3, 2.8) + 0.45 * f(2.2, 3));
    }
    case 14:
      return lp(3) + bump(res * 22, 3);
    case 15: {
      const m = Math.max(0, Math.min(1, v)) * 2;
      const lin = (db) => Math.pow(10, db / 20);
      const mag = m < 1 ? (1 - m) * lin(lp(2)) + m * lin(bpDb()) : (2 - m) * lin(bpDb()) + (m - 1) * lin(hp(2));
      return 20 * Math.log10(mag + 1e-5) + bump(res * 14, 2.6);
    }
    case 16:
      return -6 + bump(14, 9);
    case 17:
      return lp(1) - 3 * Math.abs(Math.sin(Math.PI * r));
    case 18: {
      const pk = (m, h) => h * Math.exp(-Math.pow(Math.log2(r / m) * (5 + res * 14), 2));
      return -12 + (14 + res * 12) * Math.max(pk(1, 1), pk(2, 0.7), pk(3, 0.5));
    }
    default:
      return kind >= 28 ? pgFilterDbNew(kind, hz, cutoff, res, v) : lp(4) + bump(8 + res * 22, 2.2);
  }
}

// SVF outputs at hz for a cutoff fc and damping k, as complex [re, im]: low, band (x k), high.
function pgSvf(hz, fc, k) {
  const r = hz / Math.max(1, fc);
  const dr = 1 - r * r;
  const di = k * r;
  const d2 = dr * dr + di * di;
  const lp = [dr / d2, -di / d2];
  const bp = [(di * di) / d2, (di * dr) / d2];
  const hp = [(-r * r * dr) / d2, (r * r * di) / d2];
  return { lp, bp, hp };
}
const pgAdd = (a, b, s) => [a[0] + b[0] * s, a[1] + b[1] * s];
const pgMul = (a, b) => [a[0] * b[0] - a[1] * b[1], a[0] * b[1] + a[1] * b[0]];
const pgCdb = (a) => 10 * Math.log10(a[0] * a[0] + a[1] * a[1] + 1e-12);
function pgSvfSel(o, sel, res) {
  if (sel === 0) return o.lp;
  if (sel === 1) return o.bp;
  if (sel === 2) return o.hp;
  const n = pgAdd(o.lp, o.hp, 1);
  return sel === 3 ? pgAdd(n, o.bp, 1 + 4 * res) : n;
}
function pgMorph3(m, a, b, c) {
  const t = Math.max(0, Math.min(1, m)) * 2;
  return t < 1 ? pgAdd(pgAdd(a, a, -t), b, t) : pgAdd(pgAdd(b, b, -(t - 1)), c, t - 1);
}
function pgCombDb(hz, fc, fb, lossDb) {
  const ph = (2 * Math.PI * hz) / Math.max(1, fc);
  const g = fb * Math.pow(10, (lossDb || 0) / 20);
  return -10 * Math.log10(1 + g * g - 2 * g * Math.cos(ph)) + 10 * Math.log10(1 - fb + 1e-3);
}

function pgFilterDbNew(kind, hz, cutoff, res, v) {
  const r = hz / Math.max(20, cutoff);
  const lp = (poles, f) => -10 * Math.log10(1 + Math.pow(hz / (f || cutoff), 2 * poles));
  const hp = (poles, f) => -10 * Math.log10(1 + Math.pow((f || cutoff) / hz, 2 * poles));
  const bump = (height) => height * Math.exp(-Math.pow(Math.log2(r) * 2.6, 2));
  if (kind <= 39) {
    const SEL = [[0, 2], [0, 1], [0, 3], [0, 4], [2, 1], [2, 3], [2, 4], [1, 3], [1, 4], [3, 3], [3, 4], [4, 4]];
    const [a, b] = SEL[kind - 28];
    const k = Math.max(0.12, 1.6 - 1.5 * res);
    const h1 = pgSvfSel(pgSvf(hz, cutoff, k), a, res);
    const h2 = pgSvfSel(pgSvf(hz, cutoff * Math.pow(2, (v - 0.5) * 8), k), b, res);
    return pgCdb(pgMul(h1, h2));
  }
  if (kind <= 42) {
    const k = Math.max(0.08, 1.8 - 1.7 * res);
    const o = pgSvf(hz, cutoff, k);
    const s = (i) => pgSvfSel(o, i, res);
    const m = kind === 40 ? pgMorph3(v, s(0), s(3), s(2)) : kind === 41 ? pgMorph3(v, s(0), s(4), s(2)) : pgMorph3(v, s(1), s(3), s(4));
    return pgCdb(m);
  }
  if (kind <= 51) {
    const fb = res * 0.9;
    const fam = (kind - 43) % 3;
    const filt = kind <= 45 ? lp(1, 20 * Math.pow(1000, v)) : kind <= 48 ? hp(1, 20 * Math.pow(1000, v)) : lp(1, cutoff * Math.pow(2, 0.25 + v * 4)) + hp(1, cutoff / Math.pow(2, 0.25 + v * 4));
    if (fam === 2) return -(6 + res * 14) * Math.exp(-Math.pow(Math.log2(r) * 2.2, 2)) * Math.pow(10, filt / 40);
    return pgCombDb(hz, cutoff, fb, filt) + (fam === 1 ? filt : 0);
  }
  if (kind <= 56) {
    const g = Math.pow(16, 2 * v - 1) * Math.min(1, v * 10);
    if (kind === 52 || kind === 55) {
      const rr = kind === 52 ? r : 1 / r;
      const band = [1 / (1 + rr * rr), -rr / (1 + rr * rr)];
      return pgCdb(pgAdd([1, 0], band, g - 1));
    }
    const k = Math.max(0.1, 1.414 - 1.3 * res);
    const o = pgSvf(hz, cutoff, k);
    const band = kind === 53 ? o.lp : kind === 54 ? o.bp : o.hp;
    return pgCdb(pgAdd([1, 0], band, g - 1));
  }
  switch (kind) {
    case 57:
      return -6 + 14 * Math.exp(-Math.pow(Math.log2(r) * 3, 2));
    case 58:
      return hp(1, cutoff * 0.5);
    case 59:
    case 61:
      return pgCombDb(hz, cutoff, 0.98 * Math.sqrt(res) * 0.5, lp(1, 20000 * Math.pow(0.05, v))) + 6 * res;
    case 60:
      return 0;
    case 62:
      return lp(2) + bump(res * 14 + v * 6);
    case 63:
    case 76:
    case 78:
      return lp(4) + bump(res * 20);
    case 64:
      return 20 * Math.log10(Math.pow(10, lp(2) / 20) + v * 0.7 + 1e-4);
    case 65:
    case 66: {
      const sh = Math.log2(Math.pow(2, (v - 0.5) * 2));
      const f = (o, w) => Math.exp(-Math.pow((Math.log2(r) - sh - o) * w, 2));
      return -9 + (10 + res * 12) * (f(0, 2.4) + 0.7 * f(1.3, 2.8) + 0.45 * f(2.2, 3));
    }
    case 67: {
      const w = (0.2 + v * 4) * 0.5;
      return Math.max(lp(4, cutoff * Math.pow(2, -w)), hp(4, cutoff * Math.pow(2, w)));
    }
    case 68:
    case 70:
      return lp(2) + bump(res * 10) + 3 * res * Math.cos((2 * Math.PI * hz) / (20 * Math.pow(2, v * 9)));
    case 69:
    case 71:
    case 72:
    case 82: {
      const k = Math.max(0.3, 2 - 1.5 * res);
      return pgCdb(pgSvf(hz, cutoff, k).bp);
    }
    case 73:
    case 81: {
      const k = Math.max(0.08, 2 - 1.9 * res);
      const o = pgSvf(hz, cutoff, k);
      return pgCdb(pgMorph3(v, o.lp, pgAdd(o.lp, o.hp, 1), o.hp)) * (kind === 81 ? 2 : 1);
    }
    case 74: {
      const p = Math.max(0, Math.min(1, Math.log2(cutoff / 20) / Math.log2(1000)));
      if (Math.abs(p - 0.5) < 0.01) return 0;
      return p < 0.5 ? lp(2, 20 * Math.pow(1000, 2 * p)) : hp(2, 20 * Math.pow(1000, 2 * (p - 0.5)));
    }
    case 75:
      return 0;
    case 77:
    case 83:
      return lp(3) + bump(res * 20);
    case 79:
      return lp(2) + bump(res * 18);
    case 80:
      return pgCombDb(hz, cutoff, res * 0.9, 0);
    default:
      return lp(4) + bump(8 + res * 22);
  }
}

function pgDrawFilter(canvas, engine, base, opts) {
  const o = opts || {};
  const rect = canvas.getBoundingClientRect();
  const dpr = Math.min(2, window.devicePixelRatio || 1);
  // A hidden canvas has no layout size: keep its backing size instead of scaling it again.
  const w = rect.width ? Math.max(40, Math.round(rect.width * dpr)) : canvas.width;
  const h = rect.height ? Math.max(24, Math.round(rect.height * dpr)) : canvas.height;
  if (canvas.width !== w || canvas.height !== h) {
    canvas.width = w;
    canvas.height = h;
  }
  const g = canvas.getContext('2d');
  if (!g) return;
  g.fillStyle = '#1b2229';
  g.fillRect(0, 0, w, h);
  if (!o.mini) {
    g.strokeStyle = 'rgba(139, 202, 243, 0.12)';
    g.lineWidth = 1;
    g.beginPath();
    g.moveTo(0, h * 0.5);
    g.lineTo(w, h * 0.5);
    [100, 1000, 10000].forEach((f) => {
      const x = freqToNorm(f) * w;
      g.moveTo(x, 0);
      g.lineTo(x, h);
    });
    g.stroke();
  }
  const enabled = engine.getParam(base) >= 0.5 && !o.dim;
  const kind = Math.round(engine.getParam(base + 1));
  const cutoff = engine.getParam(base + 2);
  const res = engine.getParam(base + 3);
  const v = engine.getParam(base + 5);
  const mix = engine.getParam(base + 6);
  g.beginPath();
  for (let i = 0; i < w; i += 2) {
    const db = pgFilterDb(kind, normToFreq(i / (w - 1)), cutoff, res, v) * mix;
    const y = h * 0.5 - (Math.max(-30, Math.min(22, db)) / 30) * (h * 0.46);
    if (i === 0) g.moveTo(i, y);
    else g.lineTo(i, y);
  }
  g.strokeStyle = enabled ? '#2ba6e1' : 'rgba(138, 155, 168, 0.45)';
  g.lineWidth = (o.mini ? 1.4 : 2.2) * dpr;
  g.stroke();
  g.lineTo(w, h);
  g.lineTo(0, h);
  g.closePath();
  g.fillStyle = enabled ? 'rgba(43, 166, 225, 0.16)' : 'rgba(138, 155, 168, 0.06)';
  g.fill();
  if (!o.mini) {
    const hx = freqToNorm(cutoff) * w;
    const hy = h - (res / 0.98) * (h - 16 * dpr) - 8 * dpr;
    g.beginPath();
    g.arc(hx, hy, 5.5 * dpr, 0, Math.PI * 2);
    g.fillStyle = '#eefdff';
    g.fill();
    g.strokeStyle = '#2ba6e1';
    g.lineWidth = 2 * dpr;
    g.stroke();
  }
}

// Drag in a filter display = cutoff (x) and resonance (y), as in the reference synth
function pgBindFilterDrag(canvas, engine, getBase) {
  let drag = false;
  const apply = (e) => {
    const rect = canvas.getBoundingClientRect();
    const nx = Math.max(0, Math.min(1, (e.clientX - rect.left) / (rect.width || 1)));
    const ny = Math.max(0, Math.min(1, 1 - (e.clientY - rect.top) / (rect.height || 1)));
    engine.setParam(getBase() + 2, normToFreq(nx), false);
    engine.setParam(getBase() + 3, ny * 0.98, false);
  };
  canvas.style.touchAction = 'none';
  canvas.addEventListener('pointerdown', (e) => {
    e.preventDefault();
    drag = true;
    engine.pushUndo();
    try {
      canvas.setPointerCapture(e.pointerId);
    } catch (_) {}
    apply(e);
  });
  canvas.addEventListener('pointermove', (e) => {
    if (drag) apply(e);
  });
  const end = () => {
    drag = false;
  };
  canvas.addEventListener('pointerup', end);
  canvas.addEventListener('pointercancel', end);
}

// ---- Filter panel (OSC page) ----
export function buildFilterPanel(ctx) {
  const { engine, registerSync, makeToggle, makeLedButton, mountParamKnob } = ctx;
  const card = pgEl('section', 's2-panel s2-filter-panel');
  card.dataset.section = 'osc';
  let active = 0;

  const head = pgEl('div', 's2-panel-head');
  const tabs = [0, 1].map((f) => {
    const b = pgEl('button', 's2-flt-tab' + (f === 0 ? ' is-active' : ''), `FILTER ${f + 1}`);
    b.type = 'button';
    head.appendChild(makeLedButton(180 + f * 10, `Enable Filter ${f + 1}`));
    head.appendChild(b);
    return b;
  });
  const seriesBtn = makeToggle(PARAM_ID.FILTER_SERIES, 'F1→F2', 'is-cyan');
  seriesBtn.title = 'Route Filter 1 into Filter 2 (series)';
  head.appendChild(seriesBtn);
  card.appendChild(head);

  // Routing switches: which sources feed the shown filter
  const routeRow = pgEl('div', 'pg-flt-route');
  routeRow.appendChild(pgEl('span', 's2-micro-lbl', 'IN'));
  const routeBtns = ['S', 'A', 'B', 'C', 'N'].map((letter, c) => {
    const b = pgEl('button', 's2-toggle pg-flt-src', letter);
    b.type = 'button';
    b.addEventListener('click', () => {
      const split = pgFilterSplit(engine, c);
      split[active] = !split[active];
      engine.pushUndo();
      pgSetFilterSplit(engine, c, split[0], split[1]);
    });
    routeRow.appendChild(b);
    return b;
  });
  card.appendChild(routeRow);

  const canvas = pgEl('canvas', 's2-flt-canvas');
  canvas.width = 260;
  canvas.height = 104;
  card.appendChild(canvas);
  pgBindFilterDrag(canvas, engine, () => 180 + active * 10);

  const panes = [];
  const varLabels = [];
  for (let f = 0; f < 2; f++) {
    const base = 180 + f * 10;
    const pane = pgEl('div', 's2-flt-pane' + (f === 0 ? ' is-active' : ''));

    const typeRow = pgEl('div', 'pg-flt-typerow');
    const prev = pgEl('button', 's2-step-btn', '<');
    const next = pgEl('button', 's2-step-btn', '>');
    prev.type = 'button';
    next.type = 'button';
    prev.setAttribute('aria-label', 'Previous filter type');
    next.setAttribute('aria-label', 'Next filter type');
    const typeSel = pgEl('select', 's2-select pg-flt-type');
    typeSel.setAttribute('aria-label', `Filter ${f + 1} type`);
    FILTER_TYPE_GROUPS.forEach((grp) => {
      const og = document.createElement('optgroup');
      og.label = grp.label;
      grp.types.forEach((t) => {
        const o = pgEl('option', '', t.name);
        o.value = String(t.id);
        og.appendChild(o);
      });
      typeSel.appendChild(og);
    });
    typeSel.addEventListener('change', () => engine.setParam(base + 1, Number(typeSel.value), true));
    const step = (dir) => {
      const cur = Math.round(engine.getParam(base + 1));
      const i = Math.max(0, FILTER_TYPE_ORDER.findIndex((t) => t.id === cur));
      const n = FILTER_TYPE_ORDER.length;
      engine.setParam(base + 1, FILTER_TYPE_ORDER[(i + dir + n) % n].id, true);
    };
    prev.addEventListener('click', () => step(-1));
    next.addEventListener('click', () => step(1));
    typeRow.appendChild(prev);
    typeRow.appendChild(typeSel);
    typeRow.appendChild(next);
    pane.appendChild(typeRow);

    const setupSel = pgEl('select', 's2-select pg-flt-setup');
    setupSel.setAttribute('aria-label', `Filter ${f + 1} setups`);
    setupSel.title = FILTER_SETUP_NOTE;
    const ph = pgEl('option', '', 'FILTER SETUPS…');
    ph.value = '';
    setupSel.appendChild(ph);
    const sg = document.createElement('optgroup');
    sg.label = FILTER_SETUP_NOTE;
    FILTER_SETUPS.forEach((s, i) => {
      const o = pgEl('option', '', s.name);
      o.value = String(i);
      sg.appendChild(o);
    });
    setupSel.appendChild(sg);
    setupSel.addEventListener('change', () => {
      const s = FILTER_SETUPS[Number(setupSel.value)];
      setupSel.value = '';
      if (!s) return;
      engine.pushUndo();
      FILTER_SETUP_FIELDS.forEach(([off, key]) => engine.setParam(base + off, s[key], false));
      if (ctx.showToast) ctx.showToast(`Filter ${f + 1}: ${s.name}. Only this filter's type and knobs changed.`);
    });
    typeRow.appendChild(setupSel);

    const knobs = pgEl('div', 's2-knob-grid pg-flt-knobs');
    mountParamKnob(knobs, base + 2, { label: 'CUTOFF', size: 46, color: '#2ba6e1' });
    mountParamKnob(knobs, base + 3, { label: 'RES', size: 42, color: '#2ba6e1' });
    const dk = mountParamKnob(knobs, base + 4, { label: 'DRIVE', size: 40, color: '#2ba6e1' });
    const vk = mountParamKnob(knobs, base + 5, { label: 'FAT', size: 40, color: '#2ba6e1' });
    mountParamKnob(knobs, base + 8, { label: 'PAN', size: 40, color: '#2ba6e1', format: pgFilterPanText });
    mountParamKnob(knobs, base + 6, { label: 'MIX', size: 40, color: '#2ba6e1' });
    mountParamKnob(knobs, base + 7, { label: 'KEYTRK', size: 40, color: '#2ba6e1' });
    mountParamKnob(knobs, MIX_PARAM.FILTER_LEVEL + f, { label: 'LEVEL', size: 40, color: '#2ba6e1', format: pgFilterLevelText });
    varLabels.push(vk.el.querySelector('.knob-label'));
    pane.appendChild(knobs);
    const opts = pgEl('div', 'pg-flt-opts');
    const clean = makeToggle(base + 9, 'CLEAN', 'is-cyan');
    clean.classList.add('pg-flt-clean');
    clean.title = 'Drive clean mode: -24 dB into the filter, +24 dB after it';
    clean.setAttribute('aria-label', `Filter ${f + 1} drive clean mode`);
    opts.appendChild(pgEl('span', 's2-micro-lbl', 'DRIVE'));
    opts.appendChild(clean);
    pane.appendChild(opts);
    if (dk && dk.el) {
      dk.el.addEventListener('contextmenu', (e) => {
        e.preventDefault();
        engine.pushUndo();
        engine.setParam(base + 9, engine.getParam(base + 9) >= 0.5 ? 0 : 1, true);
      });
    }
    card.appendChild(pane);
    panes.push(pane);

    const syncType = () => {
      const info = filterTypeInfo(engine.getParam(base + 1));
      typeSel.value = String(info.id);
      const none = info.v === '-';
      if (varLabels[f]) varLabels[f].textContent = none ? 'VAR' : info.v;
      if (vk && vk.el) {
        vk.el.classList.toggle('pg-flt-var-off', none);
        vk.el.title = none ? `${info.name} has no VAR control` : '';
      }
    };
    registerSync(base + 1, syncType);
    syncType();
  }

  const draw = () => pgDrawFilter(canvas, engine, 180 + active * 10);
  const syncRoutes = () => {
    for (let c = 0; c < 5; c++) {
      const on = pgFilterSplit(engine, c)[active];
      routeBtns[c].classList.toggle('is-active', on);
      routeBtns[c].classList.toggle('is-cyan', on);
      routeBtns[c].setAttribute('aria-pressed', on ? 'true' : 'false');
      routeBtns[c].title = `${MIX_CHANNEL_NAMES[c]} ${on ? 'feeds' : 'does not feed'} Filter ${active + 1}`;
      routeBtns[c].setAttribute('aria-label', `Route ${MIX_CHANNEL_NAMES[c]} to Filter ${active + 1}`);
    }
  };
  const setActive = (f) => {
    active = f;
    tabs.forEach((b, i) => b.classList.toggle('is-active', i === f));
    panes.forEach((p, i) => p.classList.toggle('is-active', i === f));
    syncRoutes();
    draw();
  };
  tabs.forEach((b, f) => b.addEventListener('click', () => setActive(f)));
  for (let i = 0; i <= 9; i++) {
    registerSync(180 + i, draw);
    registerSync(190 + i, draw);
  }
  for (let c = 0; c < 5; c++) {
    registerSync(pgRouteParam(c), syncRoutes);
    registerSync(MIX_PARAM.BALANCE + c, syncRoutes);
  }
  registerSync(PARAM_ID.SUB_DIRECT_OUT, syncRoutes);
  syncRoutes();
  return { el: card, draw };
}

// ---- Level faders ----
function pgDbText(db) {
  return (db > 0 ? '+' : '') + (Math.abs(db) >= 10 ? db.toFixed(0) : db.toFixed(1)) + 'dB';
}
function pgFilterPanText(v) {
  const p = Math.round((v - 0.5) * 200);
  return p === 0 ? 'C' : p < 0 ? `L${-p}` : `R${p}`;
}
function pgFilterLevelText(db) {
  return db <= -36 + 1e-6 ? '-inf' : pgDbText(db);
}
function pgGainText(g) {
  if (g <= 0.0005) return '-inf';
  const db = 20 * Math.log10(g);
  return (db > 0 ? '+' : '') + (Math.abs(db) >= 10 ? db.toFixed(0) : db.toFixed(1)) + 'dB';
}

// Vertical fader on a dB-like law. Linear-gain params (osc levels) and dB params share one scale:
// position t = (gain / top gain) ^ (1/3), so 0 / -6 / -12 / -24 / -48 dB are spread like the reference synth's meter ticks.
function pgMountVFader(ctx, parent, id, opts) {
  const { engine, registerSync } = ctx;
  const meta = PARAM_META[id];
  const isDb = meta.unit === 'dB';
  const toGain = (v) => (isDb ? (v <= meta.min + 1e-6 ? 0 : Math.pow(10, v / 20)) : Math.max(0, v));
  const gMax = toGain(meta.max);
  const toT = (v) => Math.cbrt(Math.max(0, Math.min(1, toGain(v) / gMax)));
  const fromT = (t) => {
    const g = Math.pow(Math.max(0, Math.min(1, t)), 3) * gMax;
    if (!isDb) return Math.max(meta.min, Math.min(meta.max, g));
    return g <= 1e-6 ? meta.min : Math.max(meta.min, Math.min(meta.max, 20 * Math.log10(g)));
  };
  const text = (v) => (isDb ? (v <= meta.min + 1e-6 ? '-inf' : pgDbText(v)) : pgGainText(v));
  const canMod = isModDest(id);

  const wrap = pgEl('div', 'knob-widget pg-vfader' + (canMod ? ' is-mod-dest' : ''));
  wrap.dataset.paramId = String(id);
  wrap.style.setProperty('--knob-accent', opts.color || '#75c240');
  const track = pgEl('div', 'pg-vfader-track');
  track.tabIndex = 0;
  track.setAttribute('role', 'slider');
  track.setAttribute('aria-orientation', 'vertical');
  track.setAttribute('aria-label', meta.name);
  track.title = `${meta.name}: drag, double-tap to reset, hold for menu`;
  const slot = pgEl('div', 'pg-vfader-slot');
  const fill = pgEl('div', 'pg-vfader-fill');
  const mod = pgEl('div', 'pg-vfader-mod');
  const thumb = pgEl('div', 'pg-vfader-thumb');
  slot.appendChild(fill);
  slot.appendChild(mod);
  slot.appendChild(thumb);
  track.appendChild(slot);
  const scale = pgEl('div', 'pg-vfader-scale');
  (opts.ticks || []).forEach((db) => {
    const tk = pgEl('span', 'pg-vfader-tick', String(db));
    const t = Math.cbrt(Math.min(1, Math.pow(10, db / 20) / gMax));
    tk.style.bottom = (t * 100).toFixed(1) + '%';
    scale.appendChild(tk);
  });
  const row = pgEl('div', 'pg-vfader-row');
  row.appendChild(track);
  row.appendChild(scale);
  const val = pgEl('button', 'pg-vfader-val');
  val.type = 'button';
  val.title = 'Type a value';
  val.addEventListener('click', () => ctx.typeParamValue(id));
  wrap.appendChild(row);
  wrap.appendChild(val);
  parent.appendChild(wrap);

  let modDepth = 0;
  const render = () => {
    const v = engine.getParam(id);
    const t = toT(v);
    fill.style.height = t * 100 + '%';
    thumb.style.bottom = t * 100 + '%';
    val.textContent = text(v);
    track.setAttribute('aria-valuenow', String(v));
    track.setAttribute('aria-valuetext', val.textContent);
    if (Math.abs(modDepth) > 0.002) {
      const a = (v - meta.min) / (meta.max - meta.min);
      const m = toT(meta.min + Math.max(0, Math.min(1, a + modDepth)) * (meta.max - meta.min));
      mod.style.display = '';
      mod.style.bottom = Math.min(t, m) * 100 + '%';
      mod.style.height = Math.abs(m - t) * 100 + '%';
    } else {
      mod.style.display = 'none';
    }
  };

  let drag = null;
  let lastTap = 0;
  let press = null;
  const clearPress = () => {
    if (press) clearTimeout(press);
    press = null;
  };
  const end = () => {
    clearPress();
    drag = null;
    track.classList.remove('is-dragging');
  };
  track.addEventListener('pointerdown', (e) => {
    if (e.pointerType === 'mouse' && e.button !== 0) return;
    e.preventDefault();
    const now = performance.now();
    const dbl = now - lastTap < 300;
    lastTap = dbl ? 0 : now;
    if (dbl) {
      end();
      engine.pushUndo();
      engine.setParam(id, meta.default, false);
      render();
      return;
    }
    drag = { pid: e.pointerId, y: e.clientY, h: track.clientHeight || 1, t: toT(engine.getParam(id)), moved: false };
    try {
      track.setPointerCapture(e.pointerId);
    } catch (_) {}
    clearPress();
    press = setTimeout(() => {
      press = null;
      if (!drag || drag.moved) return;
      end();
      lastTap = 0;
      ctx.openKnobMenu(id, track);
    }, 520);
  });
  track.addEventListener('pointermove', (e) => {
    if (!drag || e.pointerId !== drag.pid) return;
    const dy = drag.y - e.clientY;
    if (!drag.moved) {
      if (Math.abs(dy) < 4) return;
      drag.moved = true;
      clearPress();
      engine.pushUndo();
      track.classList.add('is-dragging');
    }
    const d = dy / (drag.h * (e.shiftKey ? 5 : 1));
    engine.setParam(id, fromT(drag.t + d), false);
    render();
  });
  track.addEventListener('pointerup', end);
  track.addEventListener('pointercancel', end);
  track.addEventListener('contextmenu', (e) => {
    e.preventDefault();
    if (e.pointerType === 'touch') return;
    end();
    ctx.openKnobMenu(id, track);
  });
  track.addEventListener('keydown', (e) => {
    const dir = e.key === 'ArrowUp' || e.key === 'ArrowRight' ? 1 : e.key === 'ArrowDown' || e.key === 'ArrowLeft' ? -1 : 0;
    if (!dir) return;
    e.preventDefault();
    engine.setParam(id, fromT(toT(engine.getParam(id)) + dir * (e.shiftKey ? 0.004 : 0.02)), true);
  });

  ctx.registerKnob(id, {
    el: wrap,
    setValue: render,
    setModulation: (depth, _live, color) => {
      modDepth = Number.isFinite(depth) ? depth : 0;
      if (color) wrap.style.setProperty('--mod-color', color);
      render();
    },
  });
  registerSync(id, render);
  render();
  return wrap;
}

// ---- MIX page ----
export function buildMixPage(ctx) {
  const { engine, registerSync, makeLedButton, mountParamKnob } = ctx;
  const card = pgEl('section', 's2-panel s2-mix-panel pg-mix-panel');
  card.dataset.section = 'mix';
  const grid = pgEl('div', 'pg-mix');
  card.appendChild(grid);
  const panFmt = (v) => {
    const n = Math.round(v * 100);
    return n === 0 ? 'C' : (n > 0 ? '+' : '') + n;
  };
  const pctFmt = (v) => Math.round(v * 100) + '%';
  const SRC_TICKS = [0, -6, -12, -24, -48];
  const AUX_TICKS = [12, 6, 0, -12, -36];
  const OUT_TICKS = [3, 0, -6, -12, -24, -48];
  const filterCanvases = [];

  const makeStrip = (name, kind, enableId) => {
    const strip = pgEl('div', `pg-strip is-${kind}`);
    strip.dataset.channel = name;
    const head = pgEl(enableId != null ? 'button' : 'div', 'pg-strip-head');
    if (enableId != null) {
      head.type = 'button';
      head.title = `Enable ${name} (everywhere in the synth)`;
      head.setAttribute('aria-label', `Enable ${name}`);
      const led = pgEl('span', 'pg-strip-led');
      head.appendChild(led);
      head.addEventListener('click', () => engine.setParam(enableId, engine.getParam(enableId) >= 0.5 ? 0 : 1, true));
      const sync = () => {
        const on = engine.getParam(enableId) >= 0.5;
        strip.classList.toggle('is-off', !on);
        head.setAttribute('aria-pressed', on ? 'true' : 'false');
      };
      registerSync(enableId, sync);
      sync();
    }
    head.appendChild(pgEl('span', 'pg-strip-name', name));
    strip.appendChild(head);
    grid.appendChild(strip);
    return strip;
  };
  const makeRouteSelect = (strip, name, labels, read, write, syncIds) => {
    const sel = pgEl('select', 's2-select pg-strip-route');
    sel.setAttribute('aria-label', `${name} output routing`);
    labels.forEach((l, i) => {
      const o = pgEl('option', '', l);
      o.value = String(i);
      sel.appendChild(o);
    });
    sel.addEventListener('change', () => {
      engine.pushUndo();
      write(Number(sel.value));
    });
    const sync = () => {
      sel.value = String(read());
      strip.dataset.route = labels[read()] || '';
    };
    syncIds.forEach((id) => registerSync(id, sync));
    sync();
    strip.appendChild(sel);
    return sel;
  };
  const makeSends = (strip, c) => {
    const box = pgEl('div', 'pg-strip-sends');
    mountParamKnob(box, MIX_PARAM.SEND + c * 2, { label: '1', size: 32, color: '#c9d4dc', format: pctFmt });
    box.appendChild(pgEl('span', 'pg-strip-cap', 'BUS'));
    mountParamKnob(box, MIX_PARAM.SEND + c * 2 + 1, { label: '2', size: 32, color: '#c9d4dc', format: pctFmt });
    strip.appendChild(box);
  };
  const makeBottom = (strip) => {
    const bottom = pgEl('div', 'pg-strip-bottom');
    const knobs = pgEl('div', 'pg-strip-knobs');
    bottom.appendChild(knobs);
    strip.appendChild(bottom);
    return { bottom, knobs };
  };

  // SUB, OSC A-C, NOISE
  for (let c = 0; c < 5; c++) {
    const name = MIX_CHANNEL_NAMES[c];
    const strip = makeStrip(name, 'src', pgEnableParam(c));
    const balId = MIX_PARAM.BALANCE + c;
    const kinds = [PG_ROUTE_BOTH, PG_ROUTE_MAIN, PG_ROUTE_DIRECT, PG_ROUTE_NONE];
    const readKind = () => {
      const e = pgRouteEnum(engine, c);
      return e <= PG_ROUTE_BOTH ? 0 : e - 2;
    };
    const syncIds = [pgRouteParam(c), balId];
    if (c === 0) syncIds.push(PARAM_ID.SUB_DIRECT_OUT);
    makeRouteSelect(strip, name, ['FILTER', 'MAIN', 'DIRECT', 'NONE'], readKind, (i) => {
      if (i === 0) {
        const b = engine.getParam(balId);
        pgSetRouteEnum(engine, c, b < 0.001 ? PG_ROUTE_F1 : b > 0.999 ? PG_ROUTE_F2 : PG_ROUTE_BOTH);
      } else {
        pgSetRouteEnum(engine, c, kinds[i]);
      }
    }, syncIds);

    const top = pgEl('div', 'pg-strip-top');
    const bal = pgEl('div', 'pg-strip-bal');
    bal.appendChild(pgEl('span', 'pg-strip-cap', '1'));
    mountParamKnob(bal, balId, {
      label: 'FILTER',
      size: 34,
      color: '#2ba6e1',
      format: (v) => (v < 0.001 ? 'F1' : v > 0.999 ? 'F2' : `${Math.round((1 - v) * 100)}:${Math.round(v * 100)}`),
    });
    bal.appendChild(pgEl('span', 'pg-strip-cap', '2'));
    top.appendChild(bal);
    strip.appendChild(top);
    // Old patches store plain Filter 1 / Filter 2 routes: show them at the knob's ends.
    const onRoute = () => {
      const e = pgRouteEnum(engine, c);
      bal.classList.toggle('is-hidden', e > PG_ROUTE_BOTH);
      const b = engine.getParam(balId);
      if (e === PG_ROUTE_F1 && b > 0.001) engine.setParam(balId, 0, false);
      else if (e === PG_ROUTE_F2 && b < 0.999) engine.setParam(balId, 1, false);
      else if (e === PG_ROUTE_BOTH && (b < 0.001 || b > 0.999) && !ctx.isBulkSync()) engine.setParam(balId, 0.5, false);
    };
    registerSync(pgRouteParam(c), onRoute);
    if (c === 0) registerSync(PARAM_ID.SUB_DIRECT_OUT, onRoute);
    // Turning the knob off an end switches the route; a patch being loaded is left as stored.
    registerSync(balId, () => {
      if (!ctx.isBulkSync()) pgApplyBalance(engine, c);
    });
    onRoute();

    makeSends(strip, c);
    const { bottom, knobs } = makeBottom(strip);
    const panId = c === 0 ? PARAM_ID.SUB_PAN : c === 4 ? 0 : oscParam(c - 1, 17);
    if (panId) mountParamKnob(knobs, panId, { label: 'PAN', size: 34, color: '#c9d4dc', format: panFmt });
    else knobs.appendChild(pgEl('span', 'pg-strip-na', 'NO PAN'));
    const levelId = c === 0 ? PARAM_ID.SUB_LEVEL : c === 4 ? PARAM_ID.NOISE_LEVEL : oscParam(c - 1, 18);
    pgMountVFader(ctx, bottom, levelId, { ticks: SRC_TICKS, color: '#75c240' });
  }

  // FILTER 1 / FILTER 2
  for (let f = 0; f < 2; f++) {
    const base = 180 + f * 10;
    const name = MIX_CHANNEL_NAMES[5 + f];
    const strip = makeStrip(name, 'flt', base);
    const outId = MIX_PARAM.FILTER_OUT + f;
    if (f === 0) {
      makeRouteSelect(strip, name, ['FILTER 2', 'MAIN', 'DIRECT', 'NONE'],
        () => (engine.getParam(PARAM_ID.FILTER_SERIES) >= 0.5 ? 0 : 1 + Math.round(engine.getParam(outId))),
        (i) => {
          engine.setParam(PARAM_ID.FILTER_SERIES, i === 0 ? 1 : 0, false);
          if (i > 0) engine.setParam(outId, i - 1, false);
        }, [PARAM_ID.FILTER_SERIES, outId]);
    } else {
      makeRouteSelect(strip, name, ['MAIN', 'DIRECT', 'NONE'], () => Math.round(engine.getParam(outId)), (i) => engine.setParam(outId, i, false), [outId]);
    }
    const top = pgEl('div', 'pg-strip-top');
    const cv = pgEl('canvas', 'pg-strip-flt');
    cv.width = 120;
    cv.height = 44;
    cv.title = 'Drag: cutoff and resonance';
    top.appendChild(cv);
    strip.appendChild(top);
    pgBindFilterDrag(cv, engine, () => base);
    filterCanvases.push({ cv, base, strip, f });
    makeSends(strip, 5 + f);
    const { bottom, knobs } = makeBottom(strip);
    mountParamKnob(knobs, base + 6, { label: 'MIX', size: 34, color: '#2ba6e1', format: pctFmt });
    pgMountVFader(ctx, bottom, MIX_PARAM.FILTER_LEVEL + f, { ticks: AUX_TICKS, color: '#2ba6e1' });
  }

  // BUS 1 / BUS 2
  for (let b = 0; b < 2; b++) {
    const name = `BUS ${b + 1}`;
    const strip = makeStrip(name, 'bus', null);
    const outId = MIX_PARAM.BUS_OUT + b;
    makeRouteSelect(strip, name, ['MAIN', 'DIRECT'], () => Math.round(engine.getParam(outId)), (i) => engine.setParam(outId, i, false), [outId]);
    strip.appendChild(pgEl('div', 'pg-strip-note', 'No bus FX chain: a send joins MAIN before the FX rack, or DIRECT after it.'));
    const { bottom } = makeBottom(strip);
    pgMountVFader(ctx, bottom, MIX_PARAM.BUS_LEVEL + b, { ticks: AUX_TICKS, color: '#c9d4dc' });
  }
  {
    const strip = makeStrip('MAIN', 'out', null);
    strip.appendChild(pgEl('div', 'pg-strip-note', 'Through the FX rack, then this fader.'));
    const { bottom } = makeBottom(strip);
    pgMountVFader(ctx, bottom, MIX_PARAM.MAIN_LEVEL, { ticks: OUT_TICKS, color: '#ff6b8b' });
  }
  {
    const strip = makeStrip('DIRECT', 'out', null);
    strip.appendChild(pgEl('div', 'pg-strip-note', 'Skips filters and FX.'));
    const { bottom } = makeBottom(strip);
    pgMountVFader(ctx, bottom, MIX_PARAM.DIRECT_LEVEL, { ticks: OUT_TICKS, color: '#ff6b8b' });
  }

  // A filter nothing is routed to stays dimmed, as in the reference synth
  const drawFilters = () => {
    filterCanvases.forEach(({ cv, base, strip, f }) => {
      let fed = false;
      for (let c = 0; c < 5; c++) {
        if (engine.getParam(pgEnableParam(c)) >= 0.5 && pgFilterSplit(engine, c)[f]) fed = true;
      }
      if (f === 1 && engine.getParam(PARAM_ID.FILTER_SERIES) >= 0.5 && engine.getParam(180) >= 0.5) fed = true;
      strip.classList.toggle('is-idle', !fed);
      pgDrawFilter(cv, engine, base, { mini: true, dim: !fed });
    });
  };
  for (let i = 0; i <= 7; i++) {
    registerSync(180 + i, drawFilters);
    registerSync(190 + i, drawFilters);
  }
  for (let c = 0; c < 5; c++) {
    registerSync(pgRouteParam(c), drawFilters);
    registerSync(pgEnableParam(c), drawFilters);
    registerSync(MIX_PARAM.BALANCE + c, drawFilters);
  }
  registerSync(PARAM_ID.SUB_DIRECT_OUT, drawFilters);
  registerSync(PARAM_ID.FILTER_SERIES, drawFilters);
  drawFilters();
  return { el: card, draw: drawFilters };
}

// ---- MATRIX page ----
function pgCurveFn(c) {
  const p = Math.pow(4, -c);
  return (x) => Math.pow(Math.max(0, Math.min(1, x)), p);
}

// Horizontal slider with relative drag; vertical swipes still scroll the page.
function pgMountSlider(ctx, parent, id, opts) {
  const { engine, registerSync } = ctx;
  const meta = PARAM_META[id];
  const bipolar = meta.min < 0;
  const el = pgEl('div', 'pg-slider' + (bipolar ? ' is-bipolar' : ''));
  el.tabIndex = 0;
  el.setAttribute('role', 'slider');
  el.setAttribute('aria-label', opts.label);
  el.setAttribute('aria-valuemin', String(meta.min));
  el.setAttribute('aria-valuemax', String(meta.max));
  el.title = `${opts.label}: drag sideways, double-tap to reset`;
  const fill = pgEl('div', 'pg-slider-fill');
  const thumb = pgEl('div', 'pg-slider-thumb');
  const val = pgEl('span', 'pg-slider-val');
  el.appendChild(fill);
  el.appendChild(thumb);
  el.appendChild(val);
  parent.appendChild(el);
  const norm = (v) => (v - meta.min) / (meta.max - meta.min);
  const render = () => {
    const v = engine.getParam(id);
    const t = norm(v);
    const a = bipolar ? norm(0) : 0;
    fill.style.left = Math.min(a, t) * 100 + '%';
    fill.style.width = Math.abs(t - a) * 100 + '%';
    thumb.style.left = t * 100 + '%';
    val.textContent = (bipolar && v > 0 ? '+' : '') + Math.round(v * 100) + '%';
    el.setAttribute('aria-valuenow', String(v));
  };
  let drag = null;
  let lastTap = 0;
  el.addEventListener('pointerdown', (e) => {
    if (e.pointerType === 'mouse' && e.button !== 0) return;
    const now = performance.now();
    if (now - lastTap < 300 || e.ctrlKey || e.metaKey) {
      lastTap = 0;
      drag = null;
      engine.setParam(id, opts.reset != null ? opts.reset : meta.default, true);
      return;
    }
    lastTap = now;
    drag = { pid: e.pointerId, x: e.clientX, w: el.clientWidth || 1, v: engine.getParam(id), moved: false };
  });
  el.addEventListener('pointermove', (e) => {
    if (!drag || e.pointerId !== drag.pid) return;
    const dx = e.clientX - drag.x;
    if (!drag.moved) {
      if (Math.abs(dx) < 4) return;
      drag.moved = true;
      lastTap = 0;
      engine.pushUndo();
      el.classList.add('is-dragging');
      try {
        el.setPointerCapture(e.pointerId);
      } catch (_) {}
    }
    let v = drag.v + (dx / drag.w) * (meta.max - meta.min) * (e.shiftKey ? 0.2 : 1);
    v = Math.max(meta.min, Math.min(meta.max, v));
    if (bipolar && Math.abs(v) < 0.015) v = 0;
    engine.setParam(id, Math.round(v * 200) / 200, false);
  });
  const end = () => {
    drag = null;
    el.classList.remove('is-dragging');
  };
  el.addEventListener('pointerup', end);
  el.addEventListener('pointercancel', end);
  el.addEventListener('keydown', (e) => {
    const dir = e.key === 'ArrowRight' || e.key === 'ArrowUp' ? 1 : e.key === 'ArrowLeft' || e.key === 'ArrowDown' ? -1 : 0;
    if (!dir) return;
    e.preventDefault();
    engine.setParam(id, Math.max(meta.min, Math.min(meta.max, engine.getParam(id) + dir * (e.shiftKey ? 0.01 : 0.05))), true);
  });
  registerSync(id, render);
  render();
  return el;
}

// Curve thumbnail: drag up / down to bend, double-tap for linear. Grey = linear (bypassed).
function pgMountCurve(ctx, parent, id, label) {
  const { engine, registerSync } = ctx;
  const el = pgEl('div', 'pg-curve');
  el.tabIndex = 0;
  el.setAttribute('role', 'slider');
  el.setAttribute('aria-label', label);
  el.setAttribute('aria-valuemin', '-1');
  el.setAttribute('aria-valuemax', '1');
  el.title = `${label}: drag up or down, double-tap for linear`;
  el.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true"><path fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/></svg>';
  const path = el.querySelector('path');
  parent.appendChild(el);
  const render = () => {
    const c = engine.getParam(id);
    const fn = pgCurveFn(c);
    let d = '';
    for (let i = 0; i <= 12; i++) {
      const x = i / 12;
      d += `${i ? 'L' : 'M'}${(2 + x * 20).toFixed(1)} ${(22 - fn(x) * 20).toFixed(1)}`;
    }
    path.setAttribute('d', d);
    el.classList.toggle('is-linear', Math.abs(c) < 0.005);
    el.setAttribute('aria-valuenow', String(c));
    el.setAttribute('aria-valuetext', Math.round(50 + c * 50) + '%');
  };
  let drag = null;
  let lastTap = 0;
  el.style.touchAction = 'none';
  el.addEventListener('pointerdown', (e) => {
    if (e.pointerType === 'mouse' && e.button !== 0) return;
    e.preventDefault();
    const now = performance.now();
    if (now - lastTap < 300) {
      lastTap = 0;
      drag = null;
      engine.setParam(id, 0, true);
      return;
    }
    lastTap = now;
    drag = { pid: e.pointerId, y: e.clientY, v: engine.getParam(id), moved: false };
    try {
      el.setPointerCapture(e.pointerId);
    } catch (_) {}
  });
  el.addEventListener('pointermove', (e) => {
    if (!drag || e.pointerId !== drag.pid) return;
    const dy = drag.y - e.clientY;
    if (!drag.moved) {
      if (Math.abs(dy) < 4) return;
      drag.moved = true;
      lastTap = 0;
      engine.pushUndo();
    }
    let v = Math.max(-1, Math.min(1, drag.v + dy / 90));
    if (Math.abs(v) < 0.03) v = 0;
    engine.setParam(id, Math.round(v * 100) / 100, false);
  });
  const end = () => {
    drag = null;
  };
  el.addEventListener('pointerup', end);
  el.addEventListener('pointercancel', end);
  el.addEventListener('keydown', (e) => {
    const dir = e.key === 'ArrowUp' ? 1 : e.key === 'ArrowDown' ? -1 : 0;
    if (!dir) return;
    e.preventDefault();
    engine.setParam(id, Math.max(-1, Math.min(1, engine.getParam(id) + dir * 0.05)), true);
  });
  registerSync(id, render);
  render();
  return el;
}

export function buildMatrixPage(ctx) {
  const { engine, registerSync } = ctx;
  const card = pgEl('section', 's2-panel s2-matrix-panel pg-mtx-panel');
  card.dataset.section = 'matrix';

  const slotIds = (s) => [0, 1, 2, 3, 4, 5, 6, 7].map((k) => matrixParam(s, k)).concat([matrixOutputParam(s), matrixAuxCurveParam(s)]);
  const slotUsed = (s) => Math.round(engine.getParam(matrixParam(s, 0))) !== 0 || Math.round(engine.getParam(matrixParam(s, 1))) !== 0;
  const added = new Set();
  const expanded = new Set();

  const head = pgEl('div', 'pg-mtx-head');
  const cols = [
    ['', 'num'], ['SOURCE', 'src'], ['CRV', 'crv'], ['AMOUNT', 'amt'], ['POL', 'pol'], ['DESTINATION', 'dst'], ['OUT', 'out'],
    ['AUX SOURCE', 'aux'], ['INV', 'inv'], ['CRV', 'acrv'], ['OUTPUT', 'outp'], ['', 'byp'], ['', 'del'],
  ];
  cols.forEach(([t, k]) => head.appendChild(pgEl('span', `pg-mtx-h pg-mtx-c-${k}`, t)));
  const menuSel = pgEl('select', 's2-select pg-mtx-menu');
  menuSel.setAttribute('aria-label', 'Matrix menu');
  [['', 'MENU ▾'], ['src', 'Sort by Source'], ['dst', 'Sort by Destination'], ['vib', 'Create Vibrato (unused LFO → Pitch via Wheel)'], ['clear', 'Remove empty rows']].forEach(([v, t]) => {
    const o = pgEl('option', '', t);
    o.value = v;
    menuSel.appendChild(o);
  });
  const title = pgEl('span', 'pg-mtx-title');
  const bar = pgEl('div', 's2-panel-head pg-mtx-bar');
  bar.appendChild(title);
  bar.appendChild(menuSel);
  card.appendChild(bar);
  card.appendChild(head);

  const list = pgEl('div', 's2-matrix-list pg-mtx-list');
  const rows = [];
  const outGraphs = [];

  const makeSel = (id, names, label, noneText) => {
    const sel = pgEl('select', 's2-select pg-mtx-sel');
    sel.setAttribute('aria-label', label);
    let group = null;
    names.forEach(([v, t, g]) => {
      const o = pgEl('option', '', v === 0 ? noneText : t);
      o.value = String(v);
      if (g && (!group || group.label !== g)) {
        group = pgEl('optgroup');
        group.label = g;
        sel.appendChild(group);
      }
      (g ? group : sel).appendChild(o);
    });
    sel.addEventListener('change', () => engine.setParam(id, Number(sel.value), true));
    const sync = () => {
      sel.value = String(Math.round(engine.getParam(id)));
    };
    registerSync(id, sync);
    sync();
    return sel;
  };
  const srcNames = MOD_SOURCE_NAMES.map((n, i) => [i, n]);
  const dstNames = [[0, 'None']].concat(...MOD_DEST_GROUPS.map(([g, ids]) => ids.map((id) => [id, modDestName(id), g])));
  const iconBtn = (cls, label, svg) => {
    const b = pgEl('button', 's2-toggle pg-mtx-btn ' + cls);
    b.type = 'button';
    b.title = label;
    b.setAttribute('aria-label', label);
    b.innerHTML = svg;
    return b;
  };
  const cell = (row, k, child) => {
    const c = pgEl('div', `pg-mtx-c pg-mtx-c-${k}`);
    if (child) c.appendChild(child);
    row.appendChild(c);
    return c;
  };

  for (let s = 0; s < MOD_SLOT_COUNT; s++) {
    const n = s + 1;
    const [pSrc, pDst, pAmt, pBip, pByp, pAux, pCrv, pInv, pOut, pAuxCrv] = slotIds(s);
    const row = pgEl('div', 'pg-mtx-row');
    row.dataset.slot = String(s);

    cell(row, 'num', pgEl('span', 'pg-mtx-num', String(n).padStart(2, '0')));
    cell(row, 'src', makeSel(pSrc, srcNames, `Matrix ${n} source`, '— source —'));
    pgMountCurve(ctx, cell(row, 'crv'), pCrv, `Matrix ${n} source curve`);
    pgMountSlider(ctx, cell(row, 'amt'), pAmt, { label: `Matrix ${n} amount`, reset: 0 });

    const pol = iconBtn('pg-mtx-pol', 'Polarity', '');
    pol.addEventListener('click', () => engine.setParam(pBip, engine.getParam(pBip) >= 0.5 ? 0 : 1, true));
    const syncPol = () => {
      const bi = engine.getParam(pBip) >= 0.5;
      pol.innerHTML = bi
        ? '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 12h18M7 8l-4 4 4 4M17 8l4 4-4 4" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>'
        : '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 12h16M15 7l5 5-5 5" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>';
      pol.title = bi ? 'Bi-directional (tap for unidirectional)' : 'Unidirectional (tap for bi-directional)';
      pol.setAttribute('aria-label', `Matrix ${n} polarity: ${bi ? 'bi-directional' : 'unidirectional'}`);
      pol.classList.toggle('is-active', bi);
      pol.classList.toggle('is-cyan', bi);
    };
    registerSync(pBip, syncPol);
    syncPol();
    cell(row, 'pol', pol);

    cell(row, 'dst', makeSel(pDst, dstNames, `Matrix ${n} destination`, '— destination —'));

    const graph = pgEl('canvas', 'pg-mtx-graph');
    graph.width = 56;
    graph.height = 32;
    graph.title = 'Modulation output shape';
    cell(row, 'out', graph);

    const more = pgEl('button', 's2-toggle pg-mtx-more', 'AUX');
    more.type = 'button';
    more.title = 'Aux source, invert, aux curve and output';
    more.addEventListener('click', () => {
      if (expanded.has(s)) expanded.delete(s);
      else expanded.add(s);
      syncRows();
    });
    cell(row, 'more', more);

    cell(row, 'aux', makeSel(pAux, srcNames, `Matrix ${n} aux source`, '— aux —'));
    const inv = iconBtn('pg-mtx-inv', `Matrix ${n} invert aux source`, '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M8 20V5M4 9l4-4 4 4M16 4v15M12 15l4 4 4-4" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>');
    inv.addEventListener('click', () => engine.setParam(pInv, engine.getParam(pInv) >= 0.5 ? 0 : 1, true));
    const syncInv = () => {
      const on = engine.getParam(pInv) >= 0.5;
      inv.classList.toggle('is-active', on);
      inv.classList.toggle('is-cyan', on);
      inv.setAttribute('aria-pressed', on ? 'true' : 'false');
    };
    registerSync(pInv, syncInv);
    syncInv();
    cell(row, 'inv', inv);
    pgMountCurve(ctx, cell(row, 'acrv'), pAuxCrv, `Matrix ${n} aux curve`);
    pgMountSlider(ctx, cell(row, 'outp'), pOut, { label: `Matrix ${n} output`, reset: 1 });

    const byp = iconBtn('pg-mtx-byp', `Bypass matrix row ${n}`, '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 16c4 0 4-8 8-8s4 8 8 8M5 5l14 14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/></svg>');
    byp.addEventListener('click', () => engine.setParam(pByp, engine.getParam(pByp) >= 0.5 ? 0 : 1, true));
    const syncByp = () => {
      const on = engine.getParam(pByp) >= 0.5;
      byp.classList.toggle('is-active', on);
      byp.classList.toggle('is-bypass', on);
      byp.setAttribute('aria-pressed', on ? 'true' : 'false');
      row.classList.toggle('is-bypassed', on);
    };
    registerSync(pByp, syncByp);
    syncByp();
    cell(row, 'byp', byp);

    const del = iconBtn('pg-mtx-del', `Remove matrix row ${n}`, '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/></svg>');
    del.addEventListener('click', () => {
      engine.pushUndo();
      added.delete(s);
      expanded.delete(s);
      ctx.clearSlot(s);
      syncRows();
    });
    cell(row, 'del', del);

    const drawGraph = () => {
      const g = graph.getContext('2d');
      if (!g) return;
      const w = graph.width;
      const h = graph.height;
      g.clearRect(0, 0, w, h);
      g.strokeStyle = 'rgba(139, 202, 243, 0.25)';
      g.lineWidth = 1;
      g.beginPath();
      g.moveTo(0, h / 2);
      g.lineTo(w, h / 2);
      g.stroke();
      const src = Math.round(engine.getParam(pSrc));
      const fn = pgCurveFn(engine.getParam(pCrv));
      const amt = engine.getParam(pAmt) * engine.getParam(pOut);
      const bi = engine.getParam(pBip) >= 0.5;
      g.beginPath();
      for (let i = 0; i <= 28; i++) {
        const x = i / 28;
        const y = (bi ? fn(x) * 2 - 1 : fn(x)) * amt;
        const py = h / 2 - y * (h / 2 - 2);
        if (i === 0) g.moveTo(1 + x * (w - 2), py);
        else g.lineTo(1 + x * (w - 2), py);
      }
      g.strokeStyle = engine.getParam(pByp) >= 0.5 || !src ? 'rgba(138, 155, 168, 0.5)' : MOD_SOURCE_COLORS[src] || '#2ba6e1';
      g.lineWidth = 2;
      g.stroke();
    };
    [pSrc, pAmt, pBip, pByp, pCrv, pOut].forEach((id) => registerSync(id, drawGraph));
    outGraphs.push(drawGraph);
    drawGraph();

    list.appendChild(row);
    rows.push({ row, more, pAux, pOut, pAuxCrv, pInv });
  }
  card.appendChild(list);

  const foot = pgEl('div', 'pg-mtx-foot');
  const addBtn = pgEl('button', 's2-toggle pg-mtx-add', '+ ADD MODULATION');
  addBtn.type = 'button';
  addBtn.addEventListener('click', () => {
    for (let s = 0; s < MOD_SLOT_COUNT; s++) {
      if (!slotUsed(s) && !added.has(s)) {
        added.add(s);
        syncRows();
        rows[s].row.scrollIntoView({ block: 'nearest' });
        return;
      }
    }
    if (ctx.showToast) ctx.showToast(`All ${MOD_SLOT_COUNT} matrix slots are in use`);
  });
  foot.appendChild(addBtn);
  foot.appendChild(pgEl('span', 'pg-mtx-hint', 'Dragging a source onto a knob adds its row here.'));
  card.appendChild(foot);

  function syncRows() {
    let used = 0;
    let shown = 0;
    for (let s = 0; s < MOD_SLOT_COUNT; s++) {
      const u = slotUsed(s);
      if (u) {
        used++;
        added.delete(s);
      }
      const show = u || added.has(s);
      if (show) shown++;
      const r = rows[s];
      r.row.style.display = show ? '' : 'none';
      const auxInUse =
        Math.round(engine.getParam(r.pAux)) !== 0 ||
        engine.getParam(r.pOut) < 0.999 ||
        Math.abs(engine.getParam(r.pAuxCrv)) > 0.005 ||
        engine.getParam(r.pInv) >= 0.5;
      const open = expanded.has(s);
      r.row.classList.toggle('is-open', open);
      r.more.classList.toggle('is-active', open || auxInUse);
      r.more.classList.toggle('is-cyan', auxInUse);
      r.more.setAttribute('aria-expanded', open ? 'true' : 'false');
    }
    if (!shown) {
      added.add(0);
      rows[0].row.style.display = '';
    }
    title.textContent = `MOD MATRIX  ${used} / ${MOD_SLOT_COUNT}`;
    addBtn.disabled = used + added.size >= MOD_SLOT_COUNT;
    ctx.syncSourceBadges();
  }

  const readSlot = (s) => slotIds(s).map((id) => engine.getParam(id));
  const writeSlot = (s, vals) => {
    const ids = slotIds(s);
    // destination before source so a half-written row never modulates the wrong target
    engine.setParam(ids[2], 0, false);
    ids.forEach((id, i) => engine.setParam(id, vals[i], false));
  };
  const sortRows = (key) => {
    const all = [];
    for (let s = 0; s < MOD_SLOT_COUNT; s++) if (slotUsed(s)) all.push(readSlot(s));
    const name = (v) => (key === 'src' ? MOD_SOURCE_NAMES[Math.round(v[0])] || '' : modDestName(Math.round(v[1])));
    all.sort((a, b) => name(a).localeCompare(name(b), undefined, { numeric: true }));
    engine.pushUndo();
    added.clear();
    expanded.clear();
    for (let s = 0; s < MOD_SLOT_COUNT; s++) {
      if (s < all.length) writeSlot(s, all[s]);
      else ctx.clearSlot(s);
    }
    syncRows();
  };
  const createVibrato = () => {
    const usedSrc = new Set();
    let free = -1;
    for (let s = 0; s < MOD_SLOT_COUNT; s++) {
      if (slotUsed(s)) usedSrc.add(Math.round(engine.getParam(matrixParam(s, 0))));
      else if (free < 0) free = s;
    }
    let lfo = -1;
    for (let l = 0; l < 10; l++) {
      if (!usedSrc.has(lfoSourceId(l))) {
        lfo = l;
        break;
      }
    }
    if (free < 0 || lfo < 0) {
      if (ctx.showToast) ctx.showToast(free < 0 ? 'No free matrix slot' : 'No unused LFO');
      return;
    }
    engine.pushUndo();
    ctx.clearSlot(free);
    // [source, dest, amount, bipolar, bypass, aux, curve, aux invert, output, aux curve]
    writeSlot(free, [lfoSourceId(lfo), 4, 0.04, 1, 0, 25, 0, 0, 1, 0]);
    expanded.add(free);
    syncRows();
    if (ctx.showToast) ctx.showToast(`LFO ${lfo + 1} → Pitch (All), scaled by the Mod Wheel`);
  };
  menuSel.addEventListener('change', () => {
    const v = menuSel.value;
    menuSel.value = '';
    if (v === 'src' || v === 'dst') sortRows(v);
    else if (v === 'vib') createVibrato();
    else if (v === 'clear') {
      added.clear();
      syncRows();
    }
  });

  syncRows();
  return { el: card, sync: syncRows, redraw: () => outGraphs.forEach((fn) => fn()) };
}
