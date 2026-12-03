// reference-style oscillator panel body: pitch fields, source display, loop / unison row,
// per-type knobs, dual warp slots, unison gear sheet and the routing button.

import {
  PARAM_ID,
  WT_BANK_NAMES,
  SAMPLE_BANK_NAMES,
  WARP_MODE_NAMES,
  WARP_MENU,
  WARP_CYCLE_MODES,
  UNISON_MODE_NAMES,
  UNISON_STACK_NAMES,
  GRAIN_WINDOW_NAMES,
  SPEC_FILTER_NAMES,
  OSC_ROUTE_NAMES,
  OSC_ROUTE_SHORT,
  MIX_PARAM,
  oscParam,
} from './params.js';

const OSCUI_TELE_BASE = 832;
const OSCUI_TELE_GRAINS = 8;
const OSCUI_LOOP_SAMPLE = ['Scan Loop', 'One-Shot', 'Fwd Loop', 'Rev Loop', 'Fwd/Rev Loop'];
const OSCUI_LOOP_GRAIN = ['Manual', 'One-Shot', 'Fwd Loop', 'Rev Loop', 'Fwd/Rev Loop'];
const OSCUI_WINDOW_SHORT = ['HANN', 'WELCH', 'GAUSS', 'B-H', 'SINC', 'TUKEY', 'TRI', 'TRAP', 'EXPD', 'EXPR'];
const OSCUI_ZONES = [
  [0, 35, 1],
  [36, 47, 0],
  [48, 59, 3],
  [60, 127, 2],
];

const oscPanelId = (o, k) => PARAM_ID.OSC_PANEL_BASE + o * PARAM_ID.OSC_PANEL_STRIDE + k;
const oscSampleId = (o, k) => PARAM_ID.OSC_SAMPLE_BASE + o * PARAM_ID.OSC_SAMPLE_STRIDE + k;

let oscMenuEl = null;

function oscCloseMenu() {
  if (oscMenuEl) {
    oscMenuEl.remove();
    oscMenuEl = null;
  }
}

// items: [{ label, value, header, active }]
export function oscOpenMenu(anchor, items, onPick) {
  oscCloseMenu();
  const menu = document.createElement('div');
  menu.className = 's2o-menu';
  menu.setAttribute('role', 'menu');
  items.forEach((it) => {
    if (it.header) {
      const h = document.createElement('div');
      h.className = 's2o-menu-head';
      h.textContent = it.header;
      menu.appendChild(h);
      return;
    }
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 's2o-menu-item' + (it.active ? ' is-active' : '');
    b.textContent = it.label;
    b.setAttribute('role', 'menuitem');
    b.addEventListener('click', (e) => {
      e.stopPropagation();
      oscCloseMenu();
      onPick(it.value);
    });
    menu.appendChild(b);
  });
  document.body.appendChild(menu);
  const r = anchor.getBoundingClientRect();
  const vw = window.innerWidth;
  const vh = window.innerHeight;
  const mw = Math.min(240, vw - 16);
  menu.style.width = mw + 'px';
  menu.style.left = Math.max(8, Math.min(vw - mw - 8, r.left)) + 'px';
  const below = vh - r.bottom - 8;
  const above = r.top - 8;
  if (below >= 200 || below >= above) {
    menu.style.top = r.bottom + 4 + 'px';
    menu.style.maxHeight = Math.max(120, below) + 'px';
  } else {
    menu.style.bottom = vh - r.top + 4 + 'px';
    menu.style.maxHeight = Math.max(120, above) + 'px';
  }
  const active = menu.querySelector('.is-active');
  if (active) active.scrollIntoView({ block: 'nearest' });
  oscMenuEl = menu;
  return menu;
  setTimeout(() => {
    const off = (e) => {
      if (oscMenuEl === menu && !menu.contains(e.target)) {
        oscCloseMenu();
        document.removeEventListener('pointerdown', off, true);
      } else if (oscMenuEl !== menu) {
        document.removeEventListener('pointerdown', off, true);
      }
    };
    document.addEventListener('pointerdown', off, true);
  }, 0);
}

// Routing button for the header: shows F1 / F2 / F1+F2 / MAIN / DIRECT / NONE and opens the route menu.
// The popover also holds the filter balance (F1+F2) and the BUS 1 / BUS 2 sends of the mixer.
export function oscRouteButton(engine, registerSync, routeId, label, mountParamKnob, channel) {
  const btn = document.createElement('button');
  btn.type = 'button';
  btn.className = 's2o-route-btn';
  btn.title = 'Routing';
  btn.setAttribute('aria-label', `${label} routing`);
  btn.addEventListener('click', () => {
    const cur = Math.round(engine.getParam(routeId));
    const menu = oscOpenMenu(
      btn,
      OSC_ROUTE_NAMES.map((n, i) => ({ label: n, value: i, active: i === cur })),
      (v) => engine.setParam(routeId, v, true)
    );
    const mix = MIX_PARAM;
    if (!mountParamKnob || channel == null) return;
    const strip = document.createElement('div');
    strip.className = 's2o-route-knobs';
    const knob = (id, text) => {
      const h = document.createElement('div');
      h.className = 's2o-k';
      mountParamKnob(h, id, { label: text, size: 40, color: '#2ba6e1' });
      strip.appendChild(h);
    };
    if (cur === 2) knob(mix.BALANCE + channel, 'F1 ⇄ F2');
    knob(mix.SEND + channel * 2, 'BUS 1');
    knob(mix.SEND + channel * 2 + 1, 'BUS 2');
    menu.appendChild(strip);
  });
  const sync = () => {
    const r = Math.round(engine.getParam(routeId));
    btn.textContent = OSC_ROUTE_SHORT[r] || 'F1';
    btn.dataset.route = String(r);
  };
  registerSync(routeId, sync);
  sync();
  return btn;
}

// Vertical-drag number field (touch and mouse); double tap types a value.
function oscDragField(engine, registerSync, opts) {
  const el = document.createElement('div');
  el.className = 's2o-field' + (opts.className ? ' ' + opts.className : '');
  el.setAttribute('role', 'spinbutton');
  el.setAttribute('aria-label', opts.aria || opts.label);
  el.tabIndex = 0;
  const lab = document.createElement('span');
  lab.className = 's2o-field-lbl';
  lab.textContent = opts.label;
  const val = document.createElement('span');
  val.className = 's2o-field-val';
  el.appendChild(lab);
  el.appendChild(val);
  const get = () => engine.getParam(opts.id);
  const clamp = (v) => Math.max(opts.min, Math.min(opts.max, v));
  const quant = (v) => Math.round(v / opts.step) * opts.step;
  const sync = () => {
    const v = get();
    val.textContent = opts.format ? opts.format(v) : String(Math.round(v));
    el.setAttribute('aria-valuenow', String(v));
  };
  let drag = null;
  let lastTap = 0;
  el.addEventListener('pointerdown', (e) => {
    e.preventDefault();
    const now = Date.now();
    if (now - lastTap < 320) {
      lastTap = 0;
      const txt = window.prompt(opts.aria || opts.label, opts.toText ? opts.toText(get()) : String(Math.round(get() * 1000) / 1000));
      const n = txt == null ? NaN : Number(String(txt).replace(',', '.').replace(/[^0-9eE+\-.]/g, ''));
      if (Number.isFinite(n)) engine.setParam(opts.id, clamp(opts.fromText ? opts.fromText(n) : n), true);
      return;
    }
    lastTap = now;
    drag = { y: e.clientY, x: e.clientX, v: get(), moved: false };
    try {
      el.setPointerCapture(e.pointerId);
    } catch (_) {}
  });
  el.addEventListener('pointermove', (e) => {
    if (!drag) return;
    const d = (drag.y - e.clientY) + (e.clientX - drag.x) * 0.5;
    if (!drag.moved && Math.abs(d) < 3) return;
    if (!drag.moved) {
      drag.moved = true;
      engine.pushUndo();
    }
    const next = clamp(quant(drag.v + (d / (opts.px || 8)) * opts.step));
    if (next !== get()) engine.setParam(opts.id, next, false);
  });
  const end = (e) => {
    if (!drag) return;
    if (drag.moved) lastTap = 0;
    drag = null;
    try {
      el.releasePointerCapture(e.pointerId);
    } catch (_) {}
  };
  el.addEventListener('pointerup', end);
  el.addEventListener('pointercancel', end);
  el.addEventListener('keydown', (e) => {
    const dir = e.key === 'ArrowUp' || e.key === 'ArrowRight' ? 1 : e.key === 'ArrowDown' || e.key === 'ArrowLeft' ? -1 : 0;
    if (!dir) return;
    e.preventDefault();
    engine.setParam(opts.id, clamp(quant(get() + dir * opts.step)), true);
  });
  registerSync(opts.id, sync);
  sync();
  return el;
}

function oscWarpAllowed(mode, m) {
  return m === 0 || m === 3 || WARP_CYCLE_MODES.indexOf(mode) < 0;
}

export function mountOscBody(card, o, ctx) {
  const { engine, registerSync, mountParamKnob, makeSelect, makeToggle, label, contentNoteName } = ctx;
  const P = (k) => oscParam(o, k);
  const N = (k) => oscPanelId(o, k);
  const S = (k) => oscSampleId(o, k);
  const getMode = () => Math.round(engine.getParam(P(1)));
  const getLoop = () => Math.round(engine.getParam(S(2)));
  const shown = [];
  const showFor = (el, test) => {
    shown.push([el, test]);
    return el;
  };
  const div = (cls, parent) => {
    const d = document.createElement('div');
    d.className = cls;
    if (parent) parent.appendChild(d);
    return d;
  };

  // Pitch row: OCT / SEM / FIN / CRS
  const pitch = div('s2o-pitch', card);
  const signed = (v) => (v > 0 ? '+' : '') + Math.round(v);
  pitch.appendChild(oscDragField(engine, registerSync, { id: P(3), label: 'OCT', aria: `${label} octave`, min: -4, max: 4, step: 1, px: 18, format: signed }));
  pitch.appendChild(oscDragField(engine, registerSync, { id: P(4), label: 'SEM', aria: `${label} semitone`, min: -12, max: 12, step: 1, px: 10, format: signed }));
  pitch.appendChild(oscDragField(engine, registerSync, { id: P(5), label: 'FIN', aria: `${label} fine tune (cents)`, min: -100, max: 100, step: 1, px: 2, format: signed }));
  const coarse = (v) => (v > 0 ? '+' : '') + (Math.abs(v) < 10 ? v.toFixed(1) : Math.round(v));
  pitch.appendChild(oscDragField(engine, registerSync, { id: 3700 + o, label: 'CRS', aria: `${label} coarse pitch (semitones)`, min: -64, max: 64, step: 0.1, px: 3, format: coarse }));

  // Display: static layer + overlay for playhead / grains
  const disp = div('s2o-display', card);
  const base = document.createElement('canvas');
  base.className = 's2o-canvas';
  const over = document.createElement('canvas');
  over.className = 's2o-canvas s2o-overlay';
  disp.appendChild(base);
  disp.appendChild(over);
  const badge = div('s2o-badge', disp);
  let is3D = o === 0;
  const viewBtn = document.createElement('button');
  viewBtn.type = 'button';
  viewBtn.className = 's2o-view-btn';
  viewBtn.setAttribute('aria-label', `${label} 2D / 3D view`);
  disp.appendChild(showFor(viewBtn, (m) => m === 0));
  const STRIP = 16;

  const sizeCanvas = (c) => {
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    const w = Math.max(100, Math.round(c.clientWidth * dpr));
    const h = Math.max(60, Math.round(c.clientHeight * dpr));
    if (c.width !== w || c.height !== h) {
      c.width = w;
      c.height = h;
    }
    return dpr;
  };

  const viewCache = { key: '', wave: null, spec: null };
  const sourceBank = (m) => {
    const bank = Math.round(engine.getParam(P(2)));
    return m === 4 ? 0 : bank;
  };
  const waveData = (bank) => {
    const key = `w${bank}:${viewCache.stamp || 0}`;
    if (viewCache.key === key && viewCache.wave) return viewCache.wave;
    let data = null;
    const user = bank >= 4 && bank <= 7 && engine.getUserSample ? engine.getUserSample(bank - 4) : null;
    if (user && user.length) {
      const cols = 768;
      data = new Float32Array(cols * 2);
      for (let c = 0; c < cols; c++) {
        const i0 = Math.floor((c * user.length) / cols);
        const i1 = Math.max(i0 + 1, Math.floor(((c + 1) * user.length) / cols));
        let lo = 0;
        let hi = 0;
        for (let i = i0; i < i1 && i < user.length; i++) {
          if (user[i] < lo) lo = user[i];
          if (user[i] > hi) hi = user[i];
        }
        data[c * 2] = lo;
        data[c * 2 + 1] = hi;
      }
    } else if (engine.getSampleView) {
      data = engine.getSampleView(bank, 0);
    }
    viewCache.key = key;
    viewCache.wave = data;
    viewCache.spec = null;
    return data;
  };
  const specData = (bank) => {
    if (viewCache.spec && viewCache.specKey === `${bank}:${viewCache.stamp || 0}`) return viewCache.spec;
    viewCache.spec = engine.getSampleView ? engine.getSampleView(bank, 1) : null;
    viewCache.specKey = `${bank}:${viewCache.stamp || 0}`;
    return viewCache.spec;
  };

  const xOf = (w, v) => 4 + v * (w - 8);
  const drawRegion = (ctx2, w, h, dpr, m) => {
    const st = engine.getParam(S(0));
    const en = engine.getParam(S(1));
    const loop = getLoop();
    ctx2.fillStyle = 'rgba(10, 14, 12, 0.55)';
    ctx2.fillRect(0, STRIP * dpr, xOf(w, st), h);
    ctx2.fillRect(xOf(w, en), STRIP * dpr, w - xOf(w, en), h);
    ctx2.lineWidth = 2 * dpr;
    ctx2.strokeStyle = '#c8dd40';
    [st, en].forEach((v) => {
      ctx2.beginPath();
      ctx2.moveTo(xOf(w, v), STRIP * dpr);
      ctx2.lineTo(xOf(w, v), h);
      ctx2.stroke();
    });
    ctx2.fillStyle = '#1a2430';
    ctx2.fillRect(0, 0, w, STRIP * dpr);
    if (loop >= 2) {
      const ls = engine.getParam(S(3));
      const le = engine.getParam(S(4));
      ctx2.strokeStyle = '#2ba6e1';
      ctx2.fillStyle = 'rgba(43, 166, 225, 0.25)';
      ctx2.lineWidth = 2 * dpr;
      const x0 = xOf(w, Math.min(ls, le));
      const x1 = xOf(w, Math.max(ls, le));
      ctx2.fillRect(x0, 2 * dpr, x1 - x0, (STRIP - 4) * dpr);
      ctx2.strokeRect(x0, 2 * dpr, x1 - x0, (STRIP - 4) * dpr);
    }
    if (loop === 0 && m !== 4) {
      const pos = engine.getParam(P(6));
      const px = m === 1 ? xOf(w, pos * 0.65) : xOf(w, st + pos * (en - st));
      ctx2.strokeStyle = '#ff6a5a';
      ctx2.lineWidth = 2 * dpr;
      ctx2.beginPath();
      ctx2.moveTo(px, STRIP * dpr);
      ctx2.lineTo(px, h);
      ctx2.stroke();
    }
  };

  const drawWavetable = (c, w, h, dpr) => {
    const bank = Math.round(engine.getParam(P(2)));
    const wtPos = engine.getParam(P(6));
    const activeFrame = Math.min(15, Math.round(wtPos * 15));
    if (is3D) {
      for (let f = 15; f >= 0; f--) {
        const s = engine.getWavetablePreview(bank, f);
        const depth = f / 15;
        const xOff = w * 0.04 + depth * w * 0.12;
        const yBase = h * 0.66 - depth * h * 0.32;
        const xSpan = w * 0.8;
        const amp = h * (0.18 - depth * 0.04);
        c.beginPath();
        for (let i = 0; i < s.length; i++) {
          const x = xOff + (i / (s.length - 1)) * xSpan;
          const y = yBase - s[i] * amp;
          if (i === 0) c.moveTo(x, y);
          else c.lineTo(x, y);
        }
        c.strokeStyle = f === activeFrame ? '#c8dd40' : 'rgba(117, 194, 64, 0.38)';
        c.lineWidth = (f === activeFrame ? 2.2 : 1) * dpr;
        c.stroke();
      }
    } else {
      const s = engine.getWavetablePreview(bank, activeFrame);
      c.beginPath();
      for (let i = 0; i < s.length; i++) {
        const x = 6 + (i / (s.length - 1)) * (w - 12);
        const y = h * 0.5 - s[i] * h * 0.38;
        if (i === 0) c.moveTo(x, y);
        else c.lineTo(x, y);
      }
      c.strokeStyle = '#75c240';
      c.lineWidth = 2 * dpr;
      c.stroke();
    }
    badge.textContent = `F ${activeFrame + 1}/16`;
  };

  const drawWave = (c, w, h, dpr, bank) => {
    const data = waveData(bank);
    if (!data) return;
    const cols = data.length / 2;
    const top = STRIP * dpr;
    const mid = top + (h - top) * 0.5;
    const amp = (h - top) * 0.46;
    c.strokeStyle = '#75c240';
    c.lineWidth = Math.max(1, dpr);
    c.beginPath();
    for (let x = 0; x < w - 8; x++) {
      const ci = Math.min(cols - 1, Math.floor((x / (w - 8)) * cols));
      c.moveTo(4 + x, mid - data[ci * 2 + 1] * amp);
      c.lineTo(4 + x, mid - data[ci * 2] * amp + 1);
    }
    c.stroke();
  };

  const drawSpec = (c, w, h, dpr, bank) => {
    const data = specData(bank);
    if (!data) return;
    const cols = 64;
    const rows = 24;
    let peak = 1e-6;
    for (let i = 0; i < cols * rows; i++) peak = Math.max(peak, data[i]);
    const top = STRIP * dpr;
    const cw = (w - 8) / cols;
    const rh = (h - top) / rows;
    for (let x = 0; x < cols; x++) {
      for (let r = 0; r < rows; r++) {
        const v = data[x * rows + r] / peak;
        if (v < 0.003) continue;
        const db = Math.max(0, 1 + Math.log10(v) / 2.5);
        c.fillStyle = `rgba(${Math.round(60 + 140 * db)}, ${Math.round(120 + 110 * db)}, 64, ${0.15 + 0.85 * db})`;
        c.fillRect(4 + x * cw, h - (r + 1) * rh, Math.ceil(cw), Math.ceil(rh));
      }
    }
  };

  const drawZones = (c, w, h, dpr) => {
    const top = STRIP * dpr;
    c.font = `${Math.round(10 * dpr)}px sans-serif`;
    OSCUI_ZONES.forEach(([lo, hi, bank], i) => {
      const x0 = 4 + ((lo - 24) / 72) * (w - 8);
      const x1 = 4 + ((Math.min(hi, 95) + 1 - 24) / 72) * (w - 8);
      const xa = Math.max(4, x0);
      c.fillStyle = i % 2 ? 'rgba(117, 194, 64, 0.22)' : 'rgba(117, 194, 64, 0.12)';
      c.fillRect(xa, top + 4 * dpr, x1 - xa - 2, h - top - 8 * dpr);
      c.fillStyle = '#c8dd40';
      c.fillText(SAMPLE_BANK_NAMES[bank], xa + 4 * dpr, top + 18 * dpr);
    });
    for (let n = 24; n <= 96; n += 12) {
      const x = 4 + ((n - 24) / 72) * (w - 8);
      c.fillStyle = 'rgba(238, 253, 255, 0.5)';
      c.fillText('C' + (n / 12 - 1), x + 2, h - 4 * dpr);
    }
  };

  const draw = () => {
    if (!base.isConnected) return;
    const dpr = sizeCanvas(base);
    sizeCanvas(over);
    const c = base.getContext('2d');
    if (!c) return;
    const w = base.width;
    const h = base.height;
    c.fillStyle = '#24342f';
    c.fillRect(0, 0, w, h);
    const m = getMode();
    viewBtn.textContent = is3D ? '3D' : '2D';
    if (engine.getParam(P(0)) < 0.5) {
      c.fillStyle = 'rgba(142, 158, 173, 0.6)';
      c.font = `600 ${Math.round(11 * dpr)}px monospace`;
      c.fillText('OFF', 10 * dpr, 20 * dpr);
      badge.textContent = '';
      return;
    }
    if (m === 0) {
      drawWavetable(c, w, h, dpr);
      return;
    }
    const bank = sourceBank(m);
    if (m === 4) drawZones(c, w, h, dpr);
    else if (m === 3) drawSpec(c, w, h, dpr, bank);
    else drawWave(c, w, h, dpr, bank);
    if (m !== 4) drawRegion(c, w, h, dpr, m);
    badge.textContent = m === 4 ? 'KEY ZONES' : '';
  };

  let lastOverlay = '';
  const frame = (t) => {
    if (!over.isConnected || !over.offsetParent) return;
    const m = getMode();
    const ph = t && t.length > OSCUI_TELE_BASE + o ? t[OSCUI_TELE_BASE + o] : -1;
    const grains = [];
    if (m === 2 && t && t.length >= OSCUI_TELE_BASE + 3 + (o + 1) * OSCUI_TELE_GRAINS) {
      for (let g = 0; g < OSCUI_TELE_GRAINS; g++) {
        const v = t[OSCUI_TELE_BASE + 3 + o * OSCUI_TELE_GRAINS + g];
        if (v >= 0) grains.push(v);
      }
    }
    const key = m === 0 || m === 4 ? '' : `${ph.toFixed(4)}|${grains.map((g) => g.toFixed(3)).join(',')}`;
    if (key === lastOverlay) return;
    lastOverlay = key;
    const c = over.getContext('2d');
    if (!c) return;
    c.clearRect(0, 0, over.width, over.height);
    if (!key) return;
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    const w = over.width;
    const h = over.height;
    c.lineWidth = 1.5 * dpr;
    c.strokeStyle = 'rgba(255, 255, 255, 0.85)';
    grains.forEach((g) => {
      const x = xOf(w, g);
      c.beginPath();
      c.moveTo(x, h * 0.35);
      c.lineTo(x, h - 4 * dpr);
      c.stroke();
    });
    if (ph >= 0) {
      const x = xOf(w, ph);
      c.strokeStyle = '#f5f06a';
      c.lineWidth = 2 * dpr;
      c.beginPath();
      c.moveTo(x, STRIP * dpr);
      c.lineTo(x, h);
      c.stroke();
    }
  };

  viewBtn.addEventListener('click', () => {
    is3D = !is3D;
    draw();
  });

  // Display gestures: WT = vertical drag scans frames; samples = loop bar, start/end and position.
  let gest = null;
  const normX = (e) => {
    const r = over.getBoundingClientRect();
    return Math.max(0, Math.min(1, (e.clientX - r.left - 4) / Math.max(1, r.width - 8)));
  };
  over.addEventListener('pointerdown', (e) => {
    e.preventDefault();
    const m = getMode();
    const r = over.getBoundingClientRect();
    const y = e.clientY - r.top;
    const x = normX(e);
    const tol = 18 / Math.max(1, r.width);
    if (m === 0) {
      gest = { kind: 'wt', y: e.clientY, v: engine.getParam(P(6)) };
    } else if (m === 4) {
      gest = null;
      return;
    } else {
      const loop = getLoop();
      const st = engine.getParam(S(0));
      const en = engine.getParam(S(1));
      if (y <= STRIP + 8 && loop >= 2) {
        const ls = engine.getParam(S(3));
        const le = engine.getParam(S(4));
        if (Math.abs(x - ls) <= tol) gest = { kind: 'ls' };
        else if (Math.abs(x - le) <= tol) gest = { kind: 'le' };
        else if (x > Math.min(ls, le) && x < Math.max(ls, le)) gest = { kind: 'loop', x, ls, le };
        else gest = null;
      } else if (Math.abs(x - st) <= tol) gest = { kind: 'st' };
      else if (Math.abs(x - en) <= tol) gest = { kind: 'en' };
      else if (loop === 0) gest = { kind: 'pos' };
      else gest = null;
    }
    if (!gest) return;
    engine.pushUndo();
    try {
      over.setPointerCapture(e.pointerId);
    } catch (_) {}
    if (gest.kind === 'pos') setPos(x);
  });
  const setPos = (x) => {
    const m = getMode();
    const st = engine.getParam(S(0));
    const en = engine.getParam(S(1));
    const v = m === 1 ? x / 0.65 : (x - st) / Math.max(1e-4, en - st);
    engine.setParam(P(6), Math.max(0, Math.min(1, v)), false);
  };
  over.addEventListener('pointermove', (e) => {
    if (!gest) return;
    const x = normX(e);
    const st = engine.getParam(S(0));
    const en = engine.getParam(S(1));
    if (gest.kind === 'wt') {
      engine.setParam(P(6), Math.max(0, Math.min(1, gest.v + (gest.y - e.clientY) / 100)), false);
    } else if (gest.kind === 'st') {
      engine.setParam(S(0), Math.min(x, en - 0.001), false);
    } else if (gest.kind === 'en') {
      engine.setParam(S(1), Math.max(x, st + 0.001), false);
    } else if (gest.kind === 'ls') {
      engine.setParam(S(3), Math.max(st, Math.min(x, engine.getParam(S(4)) - 0.001)), false);
    } else if (gest.kind === 'le') {
      engine.setParam(S(4), Math.min(en, Math.max(x, engine.getParam(S(3)) + 0.001)), false);
    } else if (gest.kind === 'loop') {
      const len = gest.le - gest.ls;
      const ls = Math.max(st, Math.min(en - len, gest.ls + (x - gest.x)));
      engine.setParam(S(3), ls, false);
      engine.setParam(S(4), ls + len, false);
    } else if (gest.kind === 'pos') {
      setPos(x);
    }
  });
  const endGest = (e) => {
    if (!gest) return;
    gest = null;
    try {
      over.releasePointerCapture(e.pointerId);
    } catch (_) {}
  };
  over.addEventListener('pointerup', endGest);
  over.addEventListener('pointercancel', endGest);

  // Loop / unison row
  const row = div('s2o-row', card);
  const loopSel = makeSelect(S(2), OSCUI_LOOP_SAMPLE, 's2o-loop-sel');
  loopSel.setAttribute('aria-label', `${label} loop mode`);
  row.appendChild(showFor(loopSel, (m) => m >= 1 && m <= 3));
  const winBtn = document.createElement('button');
  winBtn.type = 'button';
  winBtn.className = 's2o-chip';
  winBtn.setAttribute('aria-label', `${label} grain window shape`);
  winBtn.addEventListener('click', () => {
    const cur = Math.round(engine.getParam(N(16)));
    oscOpenMenu(winBtn, GRAIN_WINDOW_NAMES.map((n, i) => ({ label: n, value: i, active: i === cur })), (v) => engine.setParam(N(16), v, true));
  });
  registerSync(N(16), () => {
    winBtn.textContent = OSCUI_WINDOW_SHORT[Math.round(engine.getParam(N(16)))] || 'HANN';
  });
  winBtn.textContent = OSCUI_WINDOW_SHORT[Math.round(engine.getParam(N(16)))] || 'HANN';
  row.appendChild(showFor(winBtn, (m) => m === 2));
  const pct = (v) => (v * 100).toFixed(v < 0.1 ? 1 : 0);
  const lsField = oscDragField(engine, registerSync, { id: S(3), label: 'LS', aria: `${label} loop start (%)`, min: 0, max: 1, step: 0.001, px: 1, format: pct, toText: (v) => (v * 100).toFixed(1), fromText: (n) => n / 100 });
  const leField = oscDragField(engine, registerSync, { id: S(4), label: 'LE', aria: `${label} loop end (%)`, min: 0, max: 1, step: 0.001, px: 1, format: pct, toText: (v) => (v * 100).toFixed(1), fromText: (n) => n / 100 });
  row.appendChild(showFor(lsField, (m, loop) => m >= 1 && m <= 3 && loop >= 2));
  row.appendChild(showFor(leField, (m, loop) => m >= 1 && m <= 3 && loop >= 2));
  const spacer = div('s2o-spacer', row);
  spacer.setAttribute('aria-hidden', 'true');
  const gear = document.createElement('button');
  gear.type = 'button';
  gear.className = 's2o-gear';
  gear.textContent = '⚙';
  gear.title = 'Unison settings';
  gear.setAttribute('aria-label', `${label} unison settings`);
  row.appendChild(gear);
  const uni = oscDragField(engine, registerSync, { id: P(7), label: 'UNISON', aria: `${label} unison voices`, min: 1, max: 16, step: 1, px: 10, className: 's2o-uni' });
  row.appendChild(uni);
  registerSync(P(7), () => {
    const n = Math.round(engine.getParam(P(7)));
    uni.dataset.load = n >= 9 ? 'high' : n >= 5 ? 'mid' : 'low';
  });

  // Knobs
  const chassis = div('s2-osc-chassis s2o-chassis', card);
  const knobs = div('s2o-knobs', chassis);
  const K = (parent, id, lab, test, color, size) => {
    const holder = div('s2o-k', parent);
    mountParamKnob(holder, id, { label: lab, size: size || 40, color: color || '#75c240' });
    return showFor(holder, test);
  };
  const manual = (m, loop) => loop === 0 && (m === 2 || m === 3);
  K(knobs, P(6), 'WT POS', (m) => m === 0, '#75c240', 44);
  K(knobs, P(6), 'POS', (m, loop) => manual(m, loop) || (m === 1 && loop === 0), '#ff6a5a', 44);
  K(knobs, N(0), 'SCAN', (m, loop) => (m >= 1 && m <= 4) && !manual(m, loop), '#75c240', 44);
  K(knobs, N(8), 'DENS', (m) => m === 2);
  K(knobs, N(9), 'LENGTH', (m) => m === 2);
  K(knobs, N(17), 'CUT', (m) => m === 3);
  const fltHolder = div('s2o-k s2o-flt', knobs);
  const fltSel = makeSelect(N(18), SPEC_FILTER_NAMES, 's2o-flt-sel');
  fltSel.setAttribute('aria-label', `${label} spectral filter shape`);
  const fltLbl = div('knob-label s2o-sel-lbl', null);
  fltLbl.textContent = 'FILTER';
  fltHolder.appendChild(fltSel);
  fltHolder.appendChild(fltLbl);
  showFor(fltHolder, (m) => m === 3);
  K(knobs, N(19), 'MIX', (m) => m === 3);
  K(knobs, P(8), 'DETUNE', (m) => m === 0 || m === 1 || m === 4);
  K(knobs, P(9), 'BLEND', (m) => m === 0 || m === 1 || m === 4);
  K(knobs, P(11), 'PHASE', (m) => m === 0);
  K(knobs, P(12), 'RAND', (m) => m === 0);
  const grainRow = showFor(div('s2o-knobs s2o-grain', chassis), (m) => m === 2);
  ['OFFSET', 'DIR', 'PITCH', 'RAND', 'RAND', 'RAND'].forEach((n, k) => {
    const h = K(grainRow, N(10 + k), n, () => true, '#c8dd40', 34);
    if (k >= 3) h.dataset.sub = ['LEN', 'PAN', 'LVL'][k - 3];
  });

  // Warp slots + PAN / LEVEL
  const warpRow = div('s2o-warp-row', chassis);
  const warpSlot = (n, modeId, amtId) => {
    const slot = div('s2o-warp', warpRow);
    const sel = div('s2o-warp-sel', slot);
    const prev = document.createElement('button');
    prev.type = 'button';
    prev.className = 's2o-arrow';
    prev.textContent = '‹';
    prev.setAttribute('aria-label', `${label} warp ${n} previous mode`);
    const name = document.createElement('button');
    name.type = 'button';
    name.className = 's2o-warp-name';
    name.setAttribute('aria-label', `${label} warp ${n} mode`);
    const next = document.createElement('button');
    next.type = 'button';
    next.className = 's2o-arrow';
    next.textContent = '›';
    next.setAttribute('aria-label', `${label} warp ${n} next mode`);
    sel.appendChild(prev);
    sel.appendChild(name);
    sel.appendChild(next);
    const order = () => {
      const m = getMode();
      const out = [];
      WARP_MENU.forEach(([, ids]) => ids.forEach((id) => oscWarpAllowed(id, m) && out.push(id)));
      return out;
    };
    const stepMode = (d) => {
      const list = order();
      const cur = Math.round(engine.getParam(modeId));
      let i = list.indexOf(cur);
      if (i < 0) i = 0;
      engine.setParam(modeId, list[(i + d + list.length) % list.length], true);
    };
    prev.addEventListener('click', () => stepMode(-1));
    next.addEventListener('click', () => stepMode(1));
    name.addEventListener('click', () => {
      const m = getMode();
      const cur = Math.round(engine.getParam(modeId));
      const items = [];
      WARP_MENU.forEach(([cat, ids]) => {
        const ok = ids.filter((id) => oscWarpAllowed(id, m));
        if (!ok.length) return;
        if (cat) items.push({ header: cat });
        ok.forEach((id) => items.push({ label: WARP_MODE_NAMES[id], value: id, active: id === cur }));
      });
      items.push({ header: 'Swap' });
      items.push({ label: 'Swap Warps', value: -1 });
      oscOpenMenu(name, items, (v) => {
        if (v === -1) {
          engine.pushUndo();
          const a = [engine.getParam(P(13)), engine.getParam(P(14))];
          engine.setParam(P(13), engine.getParam(P(15)), false);
          engine.setParam(P(14), engine.getParam(P(16)), false);
          engine.setParam(P(15), a[0], false);
          engine.setParam(P(16), a[1], false);
        } else engine.setParam(modeId, v, true);
      });
    });
    const sync = () => {
      const v = Math.round(engine.getParam(modeId));
      const ok = oscWarpAllowed(v, getMode());
      name.textContent = (WARP_MODE_NAMES[v] || 'Off').toUpperCase();
      name.classList.toggle('is-off', v === 0);
      name.classList.toggle('is-na', !ok);
      name.title = ok ? '' : 'This mode needs a wavetable or spectral source';
    };
    registerSync(modeId, sync);
    registerSync(P(1), sync);
    sync();
    const kh = div('s2o-k', slot);
    mountParamKnob(kh, amtId, { label: `WARP ${n}`, size: 40, color: '#c8dd40' });
  };
  warpSlot(1, P(13), P(14));
  warpSlot(2, P(15), P(16));
  const out = div('s2o-out', warpRow);
  K(out, P(17), 'PAN', () => true, '#2ba6e1', 40);
  K(out, P(18), 'LEVEL', () => true, '#75c240', 44);

  // Unison gear sheet
  const sheet = div('s2o-sheet', card);
  sheet.hidden = true;
  sheet.setAttribute('role', 'dialog');
  sheet.setAttribute('aria-label', `${label} unison settings`);
  const sh = div('s2o-sheet-head', sheet);
  const st = document.createElement('span');
  st.textContent = 'UNISON';
  sh.appendChild(st);
  const close = document.createElement('button');
  close.type = 'button';
  close.className = 's2o-close';
  close.textContent = '✕';
  close.setAttribute('aria-label', 'Close unison settings');
  sh.appendChild(close);
  const selRow = div('s2o-sheet-sels', sheet);
  const labeled = (text, el) => {
    const w = div('s2o-lsel', selRow);
    const l = document.createElement('span');
    l.className = 's2-micro-lbl';
    l.textContent = text;
    w.appendChild(l);
    w.appendChild(el);
    return w;
  };
  labeled('MODE', makeSelect(N(1), UNISON_MODE_NAMES, 's2o-sheet-sel'));
  labeled('STACK', makeSelect(PARAM_ID.OSC_STACK_BASE + o, UNISON_STACK_NAMES, 's2o-sheet-sel'));
  const sk = div('s2o-knobs s2o-sheet-knobs', sheet);
  K(sk, P(10), 'WIDTH', () => true);
  K(sk, N(2), 'RANGE', () => true);
  K(sk, P(8), 'DETUNE', (m) => m === 2 || m === 3);
  K(sk, P(9), 'BLEND', (m) => m === 2 || m === 3);
  K(sk, N(3), 'WT POS', (m) => m === 0 || m === 3);
  K(sk, N(4), 'WARP 1', () => true, '#c8dd40');
  K(sk, N(5), 'WARP 2', () => true, '#c8dd40');
  K(sk, N(6), 'START', (m) => m !== 0);
  K(sk, N(7), 'SPAN', (m) => m !== 0);
  K(sk, P(11), 'PHASE', (m) => m === 3);
  K(sk, P(12), 'RAND', (m) => m === 3);
  const smpOpts = showFor(div('s2o-sheet-sels s2o-smp-opts', sheet), (m) => m >= 1 && m <= 4);
  const smpHead = div('s2o-sheet-sub', smpOpts);
  smpHead.textContent = 'SAMPLE';
  [[5, 'REV', 'Reverse playback'], [6, 'KEY', 'Key tracking'], [8, 'SYNC', 'Follow the synth tempo']].forEach(([k, text, tip]) => {
    const t = makeToggle(S(k), text, 's2o-toggle');
    t.title = tip;
    t.setAttribute('aria-label', `${label} sample ${tip}`);
    smpOpts.appendChild(t);
  });
  smpOpts.appendChild(
    oscDragField(engine, registerSync, { id: S(7), label: 'ROOT', aria: `${label} sample root note`, min: 0, max: 127, step: 1, px: 8, format: (v) => contentNoteName(v) })
  );
  const startF = oscDragField(engine, registerSync, { id: S(0), label: 'START', aria: `${label} sample start (%)`, min: 0, max: 1, step: 0.001, px: 1, format: pct, toText: (v) => (v * 100).toFixed(1), fromText: (n) => n / 100 });
  const endF = oscDragField(engine, registerSync, { id: S(1), label: 'END', aria: `${label} sample end (%)`, min: 0, max: 1, step: 0.001, px: 1, format: pct, toText: (v) => (v * 100).toFixed(1), fromText: (n) => n / 100 });
  smpOpts.appendChild(startF);
  smpOpts.appendChild(endF);
  const openSheet = (open) => {
    sheet.hidden = !open;
    gear.classList.toggle('is-active', open);
  };
  gear.addEventListener('click', () => openSheet(sheet.hidden));
  close.addEventListener('click', () => openSheet(false));

  const applyMode = () => {
    const m = getMode();
    const loop = getLoop();
    const names = m === 2 || m === 3 ? OSCUI_LOOP_GRAIN : OSCUI_LOOP_SAMPLE;
    for (let i = 0; i < loopSel.options.length; i++) loopSel.options[i].textContent = names[i];
    shown.forEach(([el, test]) => {
      el.hidden = !test(m, loop);
    });
    card.dataset.oscMode = String(m);
    draw();
  };
  [P(1), S(2)].forEach((id) => registerSync(id, applyMode));
  [P(0), P(2), P(6), S(0), S(1), S(3), S(4)].forEach((id) => registerSync(id, draw));
  const bump = () => {
    viewCache.stamp = (viewCache.stamp || 0) + 1;
    draw();
  };
  if (engine.on) engine.on('userAudio', bump);
  if (typeof ResizeObserver === 'function') new ResizeObserver(() => draw()).observe(disp);
  applyMode();

  return { draw: bump, frame, applyMode };
}

// Name shown in the preset row for factory banks when no content-pack name applies.
export function oscSourceName(mode, bank) {
  return mode >= 1 && mode <= 4 ? SAMPLE_BANK_NAMES[bank] : WT_BANK_NAMES[bank];
}
