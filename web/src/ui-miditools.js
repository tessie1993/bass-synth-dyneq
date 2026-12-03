// MIDI tools panel (generate / transform with ghost preview), groove pool, key and scale pickers, audio to MIDI.
import { openSheet } from './ui-shell.js';
import { toolsApiFor, MT_SCALE_NAMES, MT_KEY_NAMES, MT_PPQN } from './daw-tools-api.js';

const MT_BAR = MT_PPQN * 4;
const MT_GRID = [
  { l: '1/4', v: 960 }, { l: '1/8', v: 480 }, { l: '1/8T', v: 320 }, { l: '1/16', v: 240 }, { l: '1/16T', v: 160 }, { l: '1/32', v: 120 },
];
const mtGridDef = (v) => MT_GRID.findIndex((o) => o.v === v);
const mtNoteName = (p) => MT_KEY_NAMES[((p % 12) + 12) % 12] + (Math.floor(p / 12) - 1);
const mtClamp = (v, a, b) => Math.max(a, Math.min(b, v));
const mtPct = (v) => Math.round(v) + '%';

const mtFlat = (n, v) => Array.from({ length: n }, () => v);
const mtRamp = (n, a, b) => Array.from({ length: n }, (_, i) => a + ((b - a) * i) / Math.max(1, n - 1));
const mtArc = (n) => Array.from({ length: n }, (_, i) => Math.sin((Math.PI * i) / Math.max(1, n - 1)));

// Control kinds: num (min, max, step, def, fmt), pitch (num shown as a note name), enum (opts, def index),
// grid (enum of note values), bool, curve (n points 0..1), steps (n chips cycling through opts).
const mtNum = (k, l, min, max, def, extra = {}) => ({ k, l, t: 'num', min, max, step: 1, def, ...extra });
const mtPitch = (k, l, def) => ({ k, l, t: 'num', min: 0, max: 127, step: 1, def, fmt: mtNoteName });
const mtEnum = (k, l, opts, def = 0) => ({ k, l, t: 'enum', opts: opts.map((o, i) => (typeof o === 'string' ? { l: o, v: i } : o)), def });
const mtGridC = (k, l, defTicks) => ({ k, l, t: 'enum', opts: MT_GRID, def: Math.max(0, mtGridDef(defTicks)) });
const mtBool = (k, l, def) => ({ k, l, t: 'bool', def: def ? 1 : 0 });
const mtCurve = (k, l, def) => ({ k, l, t: 'curve', n: 16, def });
const MT_DEGREES = ['I', 'II', 'III', 'IV', 'V', 'VI', 'VII'];

const mtVoice = (i, steps, pulses, pitch, on) => [
  mtBool('v' + i + 'on', 'VOICE ' + i, on),
  mtNum('v' + i + 'steps', 'STEPS', 1, 32, steps, { grp: i }),
  mtNum('v' + i + 'pulses', 'PULSES', 0, 32, pulses, { grp: i }),
  mtNum('v' + i + 'rot', 'ROTATE', 0, 31, 0, { grp: i }),
  mtPitch('v' + i + 'pitch', 'PITCH', pitch),
];

export const MT_TOOLS = {
  generate: [
    { id: 'rhythm', l: 'RHYTHM', ctrls: [
      mtEnum('pattern', 'PATTERN', ['STRAIGHT', 'OFFBEAT', 'CLAVE 3-2', 'CLAVE 2-3', 'TRESILLO', 'BACKBEAT', 'GALLOP', 'RANDOM']),
      mtNum('steps', 'STEPS', 1, 32, 16),
      mtGridC('rate', 'RATE', 240),
      mtNum('density', 'DENSITY', 0, 100, 60, { fmt: mtPct }),
      mtNum('split', 'SPLIT', 0, 100, 0, { fmt: mtPct }),
      mtNum('accent', 'ACCENT', 0, 100, 50, { fmt: mtPct }),
      mtPitch('pitch', 'PITCH', 36),
      mtNum('gate', 'GATE', 5, 100, 50, { fmt: mtPct }),
    ] },
    { id: 'seed', l: 'SEED', ctrls: [
      mtPitch('lo', 'LOWEST', 48),
      mtPitch('hi', 'HIGHEST', 72),
      mtGridC('rate', 'RATE', 240),
      mtNum('density', 'DENSITY', 0, 100, 50, { fmt: mtPct }),
      mtNum('lenvar', 'LENGTH VAR', 0, 100, 30, { fmt: mtPct }),
      mtNum('voices', 'VOICES', 1, 4, 1),
      mtBool('scale', 'IN SCALE', 1),
    ] },
    { id: 'shape', l: 'SHAPE', ctrls: [
      mtCurve('contour', 'CONTOUR', () => mtArc(16)),
      mtPitch('lo', 'LOWEST', 48),
      mtPitch('hi', 'HIGHEST', 72),
      mtGridC('rate', 'RATE', 240),
      mtNum('density', 'DENSITY', 0, 100, 100, { fmt: mtPct }),
      mtNum('tie', 'TIE', 0, 100, 0, { fmt: mtPct }),
      mtBool('scale', 'IN SCALE', 1),
    ] },
    { id: 'stacks', l: 'STACKS', ctrls: [
      mtEnum('chord', 'CHORD', ['TRIAD', 'SEVENTH', 'SUS2', 'SUS4', 'NINTH', 'POWER']),
      mtNum('inversion', 'INVERSION', 0, 3, 0),
      mtEnum('voicing', 'VOICING', ['CLOSE', 'OPEN', 'DROP 2', 'SPREAD']),
      mtNum('octave', 'OCTAVE', 1, 6, 3),
      mtNum('steps', 'STEPS', 1, 8, 4),
      mtEnum('steplen', 'STEP LENGTH', [{ l: '1/2 BAR', v: MT_BAR / 2 }, { l: '1 BAR', v: MT_BAR }, { l: '2 BARS', v: MT_BAR * 2 }], 1),
      { k: 'degrees', l: 'CHORDS', t: 'steps', n: 8, opts: MT_DEGREES, def: [0, 5, 3, 4, 0, 5, 3, 4], countKey: 'steps' },
    ] },
    { id: 'euclid', l: 'EUCLIDEAN', ctrls: [
      mtGridC('rate', 'RATE', 240),
      ...mtVoice(1, 16, 4, 36, 1),
      ...mtVoice(2, 16, 3, 38, 1),
      ...mtVoice(3, 16, 7, 42, 0),
      ...mtVoice(4, 12, 5, 46, 0),
    ] },
  ],
  transform: [
    { id: 'arpeggiate', l: 'ARPEGGIATE', ctrls: [
      mtEnum('style', 'STYLE', ['UP', 'DOWN', 'UP-DOWN', 'DOWN-UP', 'CONVERGE', 'DIVERGE', 'PINKY', 'THUMB', 'RANDOM', 'ORDER']),
      mtGridC('rate', 'RATE', 240),
      mtNum('gate', 'GATE', 5, 200, 80, { fmt: mtPct }),
      mtNum('steps', 'STEPS', 0, 8, 0),
      mtNum('distance', 'DISTANCE', -24, 24, 12),
    ] },
    { id: 'connect', l: 'CONNECT', ctrls: [
      mtGridC('rate', 'RATE', 240),
      mtNum('density', 'DENSITY', 0, 100, 100, { fmt: mtPct }),
      mtNum('spread', 'SPREAD', 0, 12, 2),
      mtNum('tie', 'TIE', 0, 100, 0, { fmt: mtPct }),
      mtBool('scale', 'IN SCALE', 1),
    ] },
    { id: 'ornament', l: 'ORNAMENT', ctrls: [
      mtEnum('mode', 'MODE', ['FLAM', 'GRACE']),
      mtNum('amount', 'AMOUNT', 0, 100, 50, { fmt: mtPct }),
      mtNum('position', 'POSITION', 0, 100, 30, { fmt: mtPct }),
      mtNum('count', 'NOTES', 1, 4, 1),
      mtNum('velocity', 'VELOCITY', 0, 100, 60, { fmt: mtPct }),
    ] },
    { id: 'quantize', l: 'QUANTIZE', ctrls: [
      mtGridC('grid', 'GRID', 240),
      mtNum('amount', 'AMOUNT', 0, 100, 100, { fmt: mtPct }),
      mtEnum('target', 'TARGET', ['START', 'END', 'BOTH']),
      mtNum('swing', 'SWING', 0, 100, 0, { fmt: mtPct }),
    ] },
    { id: 'recombine', l: 'RECOMBINE', ctrls: [
      mtEnum('mode', 'MODE', ['ROTATE', 'MIRROR', 'SHUFFLE']),
      mtEnum('dim', 'DIMENSION', ['PITCH', 'LENGTH', 'VELOCITY', 'ALL']),
      mtNum('rotate', 'ROTATE', -8, 8, 1),
    ] },
    { id: 'span', l: 'SPAN', ctrls: [
      mtEnum('mode', 'MODE', ['LEGATO', 'TENUTO', 'STACCATO']),
      mtNum('offset', 'OFFSET', -100, 100, 0, { fmt: mtPct }),
      mtNum('variation', 'VARIATION', 0, 100, 0, { fmt: mtPct }),
    ] },
    { id: 'strum', l: 'STRUM', ctrls: [
      mtNum('strum', 'STRUM', -100, 100, 30, { fmt: (v) => (v < 0 ? 'DOWN ' : v > 0 ? 'UP ' : '') + Math.abs(v) + '%' }),
      mtNum('tension', 'TENSION', -100, 100, 0, { fmt: mtPct }),
    ] },
    { id: 'timewarp', l: 'TIME WARP', ctrls: [
      mtCurve('speed', 'SPEED', () => mtFlat(16, 0.5)),
      mtNum('segments', 'SEGMENTS', 1, 16, 4),
      mtBool('preserve', 'KEEP SPAN', 1),
    ] },
    { id: 'velshaper', l: 'VELOCITY SHAPER', ctrls: [
      mtCurve('curve', 'CURVE', () => mtRamp(16, 1, 0.3)),
      mtEnum('division', 'DIVISION', [{ l: 'ALL', v: 0 }, { l: '1 BAR', v: MT_BAR }, { l: '1/2', v: MT_BAR / 2 }, { l: '1/4', v: 960 }, { l: '1/8', v: 480 }]),
      mtNum('lo', 'LOWEST', 1, 127, 20),
      mtNum('hi', 'HIGHEST', 1, 127, 127),
    ] },
  ],
};

const mtToolById = (id) => MT_TOOLS.generate.concat(MT_TOOLS.transform).find((t) => t.id === id);

// Settings kept per tool while the page lives.
const mtMemory = { tab: 'transform', tool: { generate: 'rhythm', transform: 'quantize' }, params: {} };

function mtDefaults(tool) {
  const p = {};
  for (const c of tool.ctrls) p[c.k] = typeof c.def === 'function' ? c.def() : Array.isArray(c.def) ? c.def.slice() : c.def;
  return p;
}
function mtParamsOf(tool) {
  if (!mtMemory.params[tool.id]) mtMemory.params[tool.id] = mtDefaults(tool);
  return mtMemory.params[tool.id];
}

// Flat float list in control order: enums carry their option value, curves / step lists their points.
export function mtFlatten(tool, p) {
  const out = [];
  for (const c of tool.ctrls) {
    const v = p[c.k];
    if (c.t === 'enum') out.push(c.opts[mtClamp(v | 0, 0, c.opts.length - 1)].v);
    else if (c.t === 'curve' || c.t === 'steps') for (let i = 0; i < c.n; i++) out.push(+v[i] || 0);
    else out.push(+v);
  }
  return new Float32Array(out);
}

const mtEl = (tag, cls, text) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
};
const mtBtn = (cls, text, fn) => {
  const b = mtEl('button', 'mt-btn ' + (cls || ''), text);
  b.type = 'button';
  if (fn) b.addEventListener('click', fn);
  return b;
};
const mtSeedNew = () => (Math.random() * 0x7fffffff) | 1;

// ---- control widgets ----
function mtNumRow(c, get, set) {
  const row = mtEl('div', 'mt-row' + (c.grp ? ' mt-row-sub' : ''));
  const lab = mtEl('div', 'mt-lab', c.l);
  const range = document.createElement('input');
  range.type = 'range';
  range.className = 'mt-range';
  range.min = c.min;
  range.max = c.max;
  range.step = c.step || 1;
  const val = mtEl('div', 'mt-val');
  const show = () => {
    range.value = get();
    val.textContent = c.fmt ? c.fmt(+get()) : String(get());
  };
  const put = (v) => {
    set(mtClamp(Math.round(v / (c.step || 1)) * (c.step || 1), c.min, c.max));
    show();
  };
  range.addEventListener('input', () => put(+range.value));
  const dn = mtBtn('mt-step', '−', () => put(+get() - (c.step || 1)));
  const up = mtBtn('mt-step', '+', () => put(+get() + (c.step || 1)));
  row.append(lab, range, dn, val, up);
  show();
  return row;
}

function mtEnumRow(c, get, set) {
  const row = mtEl('div', 'mt-row');
  row.appendChild(mtEl('div', 'mt-lab', c.l));
  if (c.opts.length <= 4) {
    const seg = mtEl('div', 'mt-seg');
    const btns = c.opts.map((o, i) => {
      const b = mtBtn('mt-chip', o.l, () => {
        set(i);
        btns.forEach((x, j) => x.classList.toggle('is-on', j === i));
      });
      b.classList.toggle('is-on', (get() | 0) === i);
      seg.appendChild(b);
      return b;
    });
    row.appendChild(seg);
  } else {
    const sel = document.createElement('select');
    sel.className = 'mt-select';
    c.opts.forEach((o, i) => {
      const op = document.createElement('option');
      op.value = String(i);
      op.textContent = o.l;
      sel.appendChild(op);
    });
    sel.value = String(get() | 0);
    sel.addEventListener('change', () => set(+sel.value));
    row.appendChild(sel);
  }
  return row;
}

function mtBoolRow(c, get, set) {
  const row = mtEl('div', 'mt-row' + (/^VOICE/.test(c.l) ? ' mt-row-head' : ''));
  row.appendChild(mtEl('div', 'mt-lab', c.l));
  const b = mtBtn('mt-chip mt-toggle', '', () => {
    set(get() ? 0 : 1);
    show();
  });
  const show = () => {
    b.textContent = get() ? 'ON' : 'OFF';
    b.classList.toggle('is-on', !!get());
    b.setAttribute('aria-pressed', String(!!get()));
  };
  show();
  row.appendChild(b);
  return row;
}

function mtCurveRow(c, get, set) {
  const wrap = mtEl('div', 'mt-curve');
  const head = mtEl('div', 'mt-row');
  head.appendChild(mtEl('div', 'mt-lab', c.l));
  const presets = mtEl('div', 'mt-seg');
  const cv = document.createElement('canvas');
  cv.className = 'mt-curve-cv';
  const draw = () => {
    const dpr = window.devicePixelRatio || 1;
    const w = cv.clientWidth || 300;
    const h = cv.clientHeight || 96;
    if (cv.width !== Math.round(w * dpr)) cv.width = Math.round(w * dpr);
    if (cv.height !== Math.round(h * dpr)) cv.height = Math.round(h * dpr);
    const g = cv.getContext('2d');
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.clearRect(0, 0, w, h);
    const pts = get();
    const bw = w / c.n;
    g.fillStyle = 'rgba(117,194,64,0.35)';
    g.strokeStyle = '#75c240';
    g.lineWidth = 2;
    g.beginPath();
    for (let i = 0; i < c.n; i++) {
      const y = h - 4 - pts[i] * (h - 8);
      g.fillRect(i * bw + 1, y, bw - 2, h - y);
      if (i === 0) g.moveTo(i * bw + bw / 2, y);
      else g.lineTo(i * bw + bw / 2, y);
    }
    g.stroke();
  };
  const paint = (e) => {
    const r = cv.getBoundingClientRect();
    const i = mtClamp(Math.floor(((e.clientX - r.left) / r.width) * c.n), 0, c.n - 1);
    const v = mtClamp(1 - (e.clientY - r.top - 4) / Math.max(1, r.height - 8), 0, 1);
    const pts = get().slice();
    pts[i] = v;
    set(pts, true);
    draw();
  };
  cv.addEventListener('pointerdown', (e) => {
    e.preventDefault();
    cv.setPointerCapture(e.pointerId);
    paint(e);
  });
  cv.addEventListener('pointermove', (e) => {
    if (cv.hasPointerCapture(e.pointerId)) paint(e);
  });
  cv.addEventListener('pointerup', (e) => {
    if (cv.hasPointerCapture(e.pointerId)) cv.releasePointerCapture(e.pointerId);
    set(get(), false);
  });
  [['FLAT', () => mtFlat(c.n, 0.5)], ['UP', () => mtRamp(c.n, 0, 1)], ['DOWN', () => mtRamp(c.n, 1, 0)], ['ARC', () => mtArc(c.n)]].forEach(([l, f]) =>
    presets.appendChild(mtBtn('mt-chip', l, () => {
      set(f(), false);
      draw();
    })));
  head.appendChild(presets);
  wrap.append(head, cv);
  requestAnimationFrame(draw);
  return wrap;
}

function mtStepsRow(c, get, set, count) {
  const row = mtEl('div', 'mt-row mt-row-steps');
  row.appendChild(mtEl('div', 'mt-lab', c.l));
  const box = mtEl('div', 'mt-stepbox');
  const btns = [];
  for (let i = 0; i < c.n; i++) {
    const b = mtBtn('mt-chip mt-stepchip', '', () => {
      const v = get().slice();
      v[i] = ((v[i] | 0) + 1) % c.opts.length;
      set(v);
      show();
    });
    btns.push(b);
    box.appendChild(b);
  }
  const show = () => {
    const v = get();
    const n = count();
    btns.forEach((b, i) => {
      b.textContent = c.opts[v[i] | 0];
      b.classList.toggle('is-dim', i >= n);
    });
  };
  show();
  row.appendChild(box);
  row.mtShow = show;
  return row;
}

// ---- TOOLS panel ----
let mtOpenPanel = null;

function mtScopeOf(selection) {
  const s = typeof selection === 'function' ? selection() : selection;
  if (!s) return null;
  if (Array.isArray(s)) return s.length ? { ids: s } : null;
  if (Array.isArray(s.ids) && s.ids.length) return { ids: s.ids };
  if (s.t0 != null && s.t1 != null && s.t1 > s.t0) return { t0: s.t0, t1: s.t1 };
  return null;
}

function mtScopeText(scope, tab) {
  if (!scope) return 'WHOLE CLIP';
  if (scope.ids) return tab === 'generate' ? 'NOTE SELECTION SPAN' : scope.ids.length + ' SELECTED NOTES';
  const bb = (t) => {
    const bar = Math.floor(t / MT_BAR) + 1;
    const beat = Math.floor((t % MT_BAR) / MT_PPQN) + 1;
    return bar + '.' + beat;
  };
  return 'TIME ' + bb(scope.t0) + ' – ' + bb(scope.t1);
}

// Opens the TOOLS panel inside `host` (or docked at the bottom of the screen when host is null).
// selection: null (whole clip), [note ids], { ids }, { t0, t1 } clip ticks, or a function answering one of those.
export function openMidiTools(host, ctx, { track, clipId, selection = null, onApplied = null } = {}) {
  if (mtOpenPanel) mtOpenPanel.close();
  const api = toolsApiFor(ctx && ctx.engine);
  const st = { track, clip: clipId, selection, seed: mtSeedNew(), auto: false, autoRev: null, busy: false, again: false, timer: 0, closed: false };

  const root = mtEl('div', 'mt-panel' + (host ? '' : ' mt-floating'));
  const head = mtEl('div', 'mt-head');
  const tabs = mtEl('div', 'mt-tabs');
  const tabBtns = {};
  ['generate', 'transform'].forEach((t) => {
    const b = mtBtn('mt-tab', t.toUpperCase(), () => setTab(t));
    tabBtns[t] = b;
    tabs.appendChild(b);
  });
  const closeBtn = mtBtn('mt-close', '×', () => handle.close());
  closeBtn.setAttribute('aria-label', 'Close tools');
  head.append(tabs, closeBtn);

  const chips = mtEl('div', 'mt-tools');
  const scopeEl = mtEl('div', 'mt-scope');
  const body = mtEl('div', 'mt-body');

  const foot = mtEl('div', 'mt-foot');
  const seedBtn = mtBtn('mt-seed', '', () => {
    st.seed = mtSeedNew();
    showSeed();
    schedule();
  });
  const showSeed = () => {
    seedBtn.textContent = '⚄ ' + (st.seed % 10000);
    seedBtn.setAttribute('aria-label', 'New seed');
  };
  const autoBtn = mtBtn('mt-auto', 'AUTO', () => {
    st.auto = !st.auto;
    autoBtn.classList.toggle('is-on', st.auto);
    autoBtn.setAttribute('aria-pressed', String(st.auto));
    st.autoRev = null;
    if (st.auto) {
      ghost(null);
      schedule();
    } else schedule();
  });
  autoBtn.setAttribute('aria-pressed', 'false');
  const cancelBtn = mtBtn('mt-cancel', 'CANCEL', () => cancel());
  const applyBtn = mtBtn('mt-apply', 'APPLY', () => applyNow());
  foot.append(seedBtn, autoBtn, cancelBtn, applyBtn);
  root.append(head, chips, scopeEl, body, foot);
  showSeed();

  const ghost = (notes) => {
    if (ctx && typeof ctx.rollPreview === 'function') {
      try {
        ctx.rollPreview(notes);
      } catch (e) {}
    }
  };
  const tool = () => mtToolById(mtMemory.tool[mtMemory.tab]);
  const usesSeed = (t) => ['rhythm', 'seed', 'shape', 'connect', 'ornament', 'recombine', 'span', 'stacks'].includes(t.id);

  function setTab(t) {
    mtMemory.tab = t;
    for (const k of Object.keys(tabBtns)) {
      tabBtns[k].classList.toggle('is-on', k === t);
      tabBtns[k].setAttribute('aria-pressed', String(k === t));
    }
    chips.textContent = '';
    for (const tl of MT_TOOLS[t]) {
      const b = mtBtn('mt-chip mt-toolchip', tl.l, () => setTool(tl.id));
      b.classList.toggle('is-on', tl.id === mtMemory.tool[t]);
      b.dataset.tool = tl.id;
      chips.appendChild(b);
    }
    st.autoRev = null;
    build();
    schedule();
  }

  function setTool(id) {
    mtMemory.tool[mtMemory.tab] = id;
    chips.querySelectorAll('.mt-toolchip').forEach((b) => b.classList.toggle('is-on', b.dataset.tool === id));
    st.autoRev = null;
    build();
    schedule();
  }

  function build() {
    const t = tool();
    const p = mtParamsOf(t);
    body.textContent = '';
    scopeEl.textContent = mtScopeText(mtScopeOf(st.selection), mtMemory.tab);
    seedBtn.disabled = !usesSeed(t);
    const stepRows = [];
    const changed = (live) => {
      stepRows.forEach((r) => r.mtShow());
      if (!live) schedule();
    };
    for (const c of t.ctrls) {
      const get = () => p[c.k];
      const set = (v, live) => {
        p[c.k] = v;
        changed(!!live);
      };
      let row;
      if (c.t === 'num') row = mtNumRow(c, get, set);
      else if (c.t === 'enum') row = mtEnumRow(c, get, set);
      else if (c.t === 'bool') row = mtBoolRow(c, get, set);
      else if (c.t === 'curve') row = mtCurveRow(c, get, set);
      else if (c.t === 'steps') {
        row = mtStepsRow(c, get, set, () => (c.countKey ? p[c.countKey] : c.n));
        stepRows.push(row);
      }
      if (row) body.appendChild(row);
    }
    const reset = mtBtn('mt-reset', 'RESET ' + t.l, () => {
      mtMemory.params[t.id] = mtDefaults(t);
      build();
      schedule();
    });
    body.appendChild(reset);
  }

  function schedule() {
    clearTimeout(st.timer);
    st.timer = setTimeout(run, 60);
  }

  async function run() {
    if (st.closed || st.clip == null || st.clip < 0) return;
    if (st.busy) {
      st.again = true;
      return;
    }
    st.busy = true;
    try {
      const t = tool();
      const flat = mtFlatten(t, mtParamsOf(t));
      const scope = mtScopeOf(st.selection);
      scopeEl.textContent = mtScopeText(scope, mtMemory.tab);
      if (st.auto) {
        if (st.autoRev != null && (await api.revision(st.clip)) === st.autoRev) await api.undo();
        st.autoRev = await api.apply(st.clip, t.id, flat, st.seed, scope);
        if (st.autoRev < 0) st.autoRev = null;
        changedClip();
      } else {
        const notes = await api.preview(st.clip, t.id, flat, st.seed, scope);
        if (!st.closed && !st.auto) ghost(notes);
      }
    } finally {
      st.busy = false;
      if (st.again && !st.closed) {
        st.again = false;
        run();
      }
    }
  }

  function changedClip() {
    if (typeof onApplied === 'function') onApplied();
    if (ctx && typeof ctx.rollRefresh === 'function') ctx.rollRefresh();
    else if (ctx && typeof ctx.refresh === 'function') ctx.refresh();
  }

  async function applyNow() {
    if (st.clip == null || st.clip < 0) return;
    clearTimeout(st.timer);
    if (st.auto) {
      st.autoRev = null;
      if (ctx && ctx.toast) ctx.toast('Applied');
      return;
    }
    const t = tool();
    ghost(null);
    const rev = await api.apply(st.clip, t.id, mtFlatten(t, mtParamsOf(t)), st.seed, mtScopeOf(st.selection));
    if (rev < 0) {
      if (ctx && ctx.toast) ctx.toast('Tool not available');
      return;
    }
    changedClip();
  }

  async function cancel() {
    clearTimeout(st.timer);
    if (st.auto && st.autoRev != null && (await api.revision(st.clip)) === st.autoRev) {
      await api.undo();
      changedClip();
    }
    handle.close();
  }

  const handle = {
    el: root,
    close() {
      if (st.closed) return;
      st.closed = true;
      clearTimeout(st.timer);
      ghost(null);
      root.remove();
      if (mtOpenPanel === handle) mtOpenPanel = null;
    },
    // Follows the roll to another clip or selection; the preview is recomputed.
    setClip(t, c, sel) {
      st.track = t;
      st.clip = c;
      if (sel !== undefined) st.selection = sel;
      st.autoRev = null;
      schedule();
    },
    setSelection(sel) {
      st.selection = sel;
      st.autoRev = null;
      schedule();
    },
    refresh: () => schedule(),
    isOpen: () => !st.closed,
  };

  (host || document.body).appendChild(root);
  mtOpenPanel = handle;
  setTab(mtMemory.tab);
  return handle;
}

// The TOOLS panel that is open now, or null.
export const midiToolsPanel = () => mtOpenPanel;

// ---- groove pool ----
const MT_GROOVE_BASE = [{ l: '1/4', v: 960 }, { l: '1/8', v: 480 }, { l: '1/8T', v: 320 }, { l: '1/16', v: 240 }, { l: '1/16T', v: 160 }, { l: '1/32', v: 120 }];
const mtGrooveListeners = new Set();
// Called after any groove pool or clip groove change.
export function onGrooveChange(fn) {
  mtGrooveListeners.add(fn);
  return () => mtGrooveListeners.delete(fn);
}
const mtGrooveChanged = () => mtGrooveListeners.forEach((f) => {
  try {
    f();
  } catch (e) {}
});

function mtSliderRow(label, min, max, value, fmt, onSet) {
  let v = value;
  return mtNumRow({ l: label, min, max, step: 1, fmt }, () => v, (x) => {
    v = x;
    onSet(x);
  });
}

// Global groove amount as a row for the transport menu.
export function grooveAmountControl(ctx) {
  const api = toolsApiFor(ctx && ctx.engine);
  const box = mtEl('div', 'mt-amount');
  api.grooveAmount().then((a) => {
    const v0 = a >= 0 ? Math.round(a * 100) : 100;
    let t = 0;
    box.appendChild(mtSliderRow('GROOVE AMOUNT', 0, 130, v0, mtPct, (x) => {
      clearTimeout(t);
      t = setTimeout(() => api.setGrooveAmount(x / 100), 40);
    }));
  });
  return box;
}

// Groove pool sheet; `clip` (MIDI clip id) enables EXTRACT, USE and COMMIT for that clip.
// `audio`: { placement } extracts from an audio clip's onsets instead.
export function openGroovePool(ctx, { clip = null, audio = null } = {}) {
  const api = toolsApiFor(ctx && ctx.engine);
  const box = mtEl('div', 'mt-groove');
  let handle = null;
  let open = -1;

  const render = async () => {
    const [list, cur] = await Promise.all([api.grooveList(), clip != null ? api.clipGroove(clip) : Promise.resolve(-1)]);
    box.textContent = '';
    box.appendChild(grooveAmountControl(ctx));
    const acts = mtEl('div', 'mt-actions');
    acts.appendChild(mtBtn('', '+ FACTORY', () => openFactory()));
    if (clip != null || audio) {
      acts.appendChild(mtBtn('', 'EXTRACT FROM CLIP', async () => {
        const g = audio ? await api.grooveExtract(audio.placement, 1) : await api.grooveExtract(clip, 0);
        if (g < 0 && ctx && ctx.toast) ctx.toast('No groove found in this clip');
        open = g;
        mtGrooveChanged();
        render();
      }));
    }
    if (clip != null) {
      const cm = mtBtn('', 'COMMIT TO CLIP', async () => {
        await api.grooveCommit(clip);
        mtGrooveChanged();
        if (ctx && ctx.rollRefresh) ctx.rollRefresh();
        if (ctx && ctx.refresh) ctx.refresh();
        render();
      });
      cm.disabled = cur < 0;
      acts.appendChild(cm);
    }
    box.appendChild(acts);
    if (!list.length) box.appendChild(mtEl('div', 'mt-note', 'The pool is empty. Add a factory groove or extract one from a clip.'));
    for (const g of list) {
      const item = mtEl('div', 'mt-gitem' + (g.index === cur ? ' is-used' : ''));
      const top = mtEl('div', 'mt-ghead');
      const name = mtBtn('mt-gname', (g.index === open ? '▾ ' : '▸ ') + g.name, () => {
        open = open === g.index ? -1 : g.index;
        render();
      });
      top.appendChild(name);
      if (clip != null) {
        const use = mtBtn('mt-chip', g.index === cur ? 'IN USE' : 'USE', async () => {
          await api.setClipGroove(clip, g.index === cur ? -1 : g.index);
          mtGrooveChanged();
          render();
        });
        use.classList.toggle('is-on', g.index === cur);
        top.appendChild(use);
      }
      item.appendChild(top);
      if (g.index === open) {
        const baseC = { l: 'BASE', opts: MT_GROOVE_BASE, def: 0 };
        let bi = Math.max(0, MT_GROOVE_BASE.findIndex((o) => o.v === g.base));
        item.appendChild(mtEnumRow(baseC, () => bi, (i) => {
          bi = i;
          api.grooveSet(g.index, 'base', MT_GROOVE_BASE[i].v).then(mtGrooveChanged);
        }));
        const amt = (key, label, min, max) => {
          let t = 0;
          item.appendChild(mtSliderRow(label, min, max, Math.round((g[key] || 0) * 100), mtPct, (x) => {
            clearTimeout(t);
            t = setTimeout(() => api.grooveSet(g.index, key, x / 100).then(mtGrooveChanged), 40);
          }));
        };
        amt('quantize', 'QUANTIZE', 0, 100);
        amt('timing', 'TIMING', 0, 130);
        amt('random', 'RANDOM', 0, 100);
        amt('velocity', 'VELOCITY', -100, 100);
        const row = mtEl('div', 'mt-actions');
        row.appendChild(mtBtn('', 'RENAME', async () => {
          const v = window.prompt('Groove name', g.name);
          if (v && v.trim()) {
            await api.grooveRename(g.index, v.trim());
            mtGrooveChanged();
            render();
          }
        }));
        row.appendChild(mtBtn('is-danger', 'DELETE', async () => {
          await api.grooveRemove(g.index);
          open = -1;
          mtGrooveChanged();
          render();
        }));
        item.appendChild(row);
      }
      box.appendChild(item);
    }
  };

  const openFactory = async () => {
    const names = await api.grooveFactoryList();
    const list = mtEl('div', 'mt-list');
    names.forEach((n, i) =>
      list.appendChild(mtBtn('mt-listrow', n, async () => {
        const g = await api.grooveAddFactory(i);
        if (g < 0 && ctx && ctx.toast) ctx.toast('Groove pool is full');
        open = g;
        mtGrooveChanged();
        openGroovePool(ctx, { clip, audio });
      })));
    openSheet({ title: 'FACTORY GROOVES', content: list });
  };

  handle = openSheet({ title: 'GROOVE POOL', content: box });
  render();
  return handle;
}

// Clip box GROOVE chooser: a button showing the clip's groove; tap = list (NONE, pool grooves, GROOVE POOL).
export function grooveChooser(ctx, { clip } = {}) {
  const api = toolsApiFor(ctx && ctx.engine);
  const b = mtBtn('mt-chooser', 'GROOVE', () => pick());
  let cid = clip;
  const show = async () => {
    if (cid == null || cid < 0) {
      b.textContent = 'GROOVE –';
      return;
    }
    const [g, list] = await Promise.all([api.clipGroove(cid), api.grooveList()]);
    const hit = list.find((x) => x.index === g);
    b.textContent = 'GROOVE ' + (hit ? hit.name : 'NONE');
    b.classList.toggle('is-on', !!hit);
  };
  const pick = async () => {
    if (cid == null || cid < 0) return;
    const [g, list] = await Promise.all([api.clipGroove(cid), api.grooveList()]);
    const box = mtEl('div', 'mt-list');
    let h = null;
    const row = (label, idx) => {
      const r = mtBtn('mt-listrow' + (idx === g ? ' is-on' : ''), label, async () => {
        await api.setClipGroove(cid, idx);
        mtGrooveChanged();
        if (h) h.close();
      });
      box.appendChild(r);
    };
    row('NONE', -1);
    list.forEach((x) => row(x.name, x.index));
    const acts = mtEl('div', 'mt-actions');
    acts.appendChild(mtBtn('', 'GROOVE POOL', () => openGroovePool(ctx, { clip: cid })));
    const cm = mtBtn('', 'COMMIT', async () => {
      await api.grooveCommit(cid);
      mtGrooveChanged();
      if (ctx && ctx.rollRefresh) ctx.rollRefresh();
      if (h) h.close();
    });
    cm.disabled = g < 0;
    acts.appendChild(cm);
    box.appendChild(acts);
    h = openSheet({ title: 'CLIP GROOVE', content: box });
  };
  const off = onGrooveChange(show);
  b.mtSetClip = (c) => {
    cid = c;
    show();
  };
  b.mtDestroy = off;
  show();
  return b;
}

// ---- keys and scales ----
const MT_HL_KEY = 'mt-scale-highlight';
const mtScale = {
  song: { on: false, root: 0, type: 0 },
  clips: new Map(),
  masks: null,
  highlight: (() => {
    try {
      return localStorage.getItem(MT_HL_KEY) !== '0';
    } catch (e) {
      return true;
    }
  })(),
  loaded: false,
};
const mtScaleListeners = new Set();
// Called after the song scale, a clip scale or the highlight toggle changes.
export function onScaleChange(fn) {
  mtScaleListeners.add(fn);
  return () => mtScaleListeners.delete(fn);
}
let mtScaleCtx = null;
const mtScaleChanged = () => {
  mtScaleListeners.forEach((f) => {
    try {
      f();
    } catch (e) {}
  });
  if (mtScaleCtx && typeof mtScaleCtx.refresh === 'function') mtScaleCtx.refresh();
};

const mtMaskOf = (type) => (mtScale.masks && mtScale.masks[type] != null ? mtScale.masks[type] : 0xfff);
const mtRot = (mask, root) => {
  const out = new Array(12);
  for (let pc = 0; pc < 12; pc++) out[pc] = !!(mask & (1 << ((pc - root + 12) % 12)));
  return out;
};

function mtResolve(clip) {
  const c = clip != null && clip >= 0 ? mtScale.clips.get(clip) : null;
  const s = c && !c.follow ? c : mtScale.song;
  const mask = mtMaskOf(s.type);
  const pcs = mtRot(mask, s.root);
  const on = !!s.on;
  return {
    on,
    root: s.root,
    type: s.type,
    mask,
    own: !!(c && !c.follow),
    name: MT_KEY_NAMES[s.root] + ' ' + (MT_SCALE_NAMES[s.type] || ''),
    highlight: on && mtScale.highlight,
    inScale: (p) => !on || pcs[((p % 12) + 12) % 12],
  };
}

async function mtLoadSong(api) {
  const [masks, song] = await Promise.all([api.scaleMasks(), api.songScale()]);
  mtScale.masks = masks;
  mtScale.song = song;
  mtScale.loaded = true;
}
async function mtLoadClip(api, clip) {
  const c = await api.clipScale(clip);
  if (c) mtScale.clips.set(clip, c);
  return c;
}

// Adds ctx.getScale(clipId?) -> { on, root, type, mask, own, name, highlight, inScale(pitch) } (synchronous, cached)
// and ctx.reloadScale(). The roll and the on-screen keyboard grey keys where highlight && !inScale(pitch).
export function installScaleCtx(ctx) {
  if (!ctx) return ctx;
  const api = toolsApiFor(ctx.engine);
  mtScaleCtx = ctx;
  const pending = new Set();
  ctx.getScale = (clip) => {
    if (clip != null && clip >= 0 && !mtScale.clips.has(clip) && !pending.has(clip)) {
      pending.add(clip);
      mtLoadClip(api, clip).then((c) => {
        pending.delete(clip);
        if (c && !c.follow) mtScaleChanged();
      });
    }
    return mtResolve(clip);
  };
  ctx.reloadScale = async () => {
    mtScale.clips.clear();
    await mtLoadSong(api);
    mtScaleChanged();
  };
  mtLoadSong(api).then(mtScaleChanged);
  return ctx;
}

// Key and scale picker for the song, or for a clip when `clip` is given.
export function openScalePicker(ctx, { clip = null } = {}) {
  const api = toolsApiFor(ctx && ctx.engine);
  const box = mtEl('div', 'mt-scale');
  const isClip = clip != null && clip >= 0;

  const render = async () => {
    if (!mtScale.loaded) await mtLoadSong(api);
    let cur = mtScale.song;
    let follow = false;
    if (isClip) {
      const c = (await mtLoadClip(api, clip)) || { follow: true, ...mtScale.song };
      follow = c.follow;
      cur = follow ? mtScale.song : c;
    }
    box.textContent = '';
    const write = async (patch) => {
      if (isClip) {
        await api.setClipScale(clip, patch);
        await mtLoadClip(api, clip);
      } else {
        await api.setSongScale(patch);
        mtScale.song = await api.songScale();
      }
      mtScaleChanged();
      render();
    };

    if (isClip) {
      const seg = mtEl('div', 'mt-seg mt-wide');
      const a = mtBtn('mt-chip', 'SONG KEY', () => write({ follow: 1 }));
      const b = mtBtn('mt-chip', 'CLIP KEY', () => write({ follow: 0, on: 1, root: mtScale.song.root, type: mtScale.song.type }));
      a.classList.toggle('is-on', follow);
      b.classList.toggle('is-on', !follow);
      seg.append(a, b);
      box.appendChild(seg);
    }

    const onRow = mtEl('div', 'mt-row');
    onRow.appendChild(mtEl('div', 'mt-lab', 'SCALE'));
    const onBtn = mtBtn('mt-chip mt-toggle', cur.on ? 'ON' : 'OFF', () => write({ on: cur.on ? 0 : 1 }));
    onBtn.classList.toggle('is-on', !!cur.on);
    onBtn.disabled = isClip && follow;
    onRow.appendChild(onBtn);
    box.appendChild(onRow);

    const keys = mtEl('div', 'mt-keys');
    const pcs = mtRot(mtMaskOf(cur.type), cur.root);
    MT_KEY_NAMES.forEach((k, i) => {
      const kb = mtBtn('mt-key' + (k.length > 1 ? ' is-black' : '') + (pcs[i] ? ' is-in' : ''), k, () => write({ root: i }));
      kb.classList.toggle('is-on', i === cur.root);
      kb.disabled = isClip && follow;
      keys.appendChild(kb);
    });
    box.appendChild(keys);

    const types = mtEl('div', 'mt-types');
    const n = mtScale.masks ? Math.min(mtScale.masks.length, MT_SCALE_NAMES.length) : MT_SCALE_NAMES.length;
    for (let i = 0; i < n; i++) {
      const tb = mtBtn('mt-chip', MT_SCALE_NAMES[i], () => write({ type: i }));
      tb.classList.toggle('is-on', i === cur.type);
      tb.disabled = isClip && follow;
      types.appendChild(tb);
    }
    box.appendChild(types);

    const hl = mtEl('div', 'mt-row');
    hl.appendChild(mtEl('div', 'mt-lab', 'SHOW SCALE IN ROLL AND KEYBOARD'));
    const hb = mtBtn('mt-chip mt-toggle', mtScale.highlight ? 'ON' : 'OFF', () => {
      mtScale.highlight = !mtScale.highlight;
      try {
        localStorage.setItem(MT_HL_KEY, mtScale.highlight ? '1' : '0');
      } catch (e) {}
      mtScaleChanged();
      render();
    });
    hb.classList.toggle('is-on', mtScale.highlight);
    hl.appendChild(hb);
    box.appendChild(hl);
  };

  const h = openSheet({ title: isClip ? 'CLIP KEY / SCALE' : 'SONG KEY / SCALE', content: box });
  render();
  return h;
}

const mtScaleLabel = (s) => (s.on ? MT_KEY_NAMES[s.root] + ' ' + (MT_SCALE_NAMES[s.type] || '').split(' ').map((w) => w.slice(0, 3)).join(' ') : 'KEY');

// Transport button showing the song key; tap opens the song scale picker.
export function songScaleButton(ctx) {
  const api = toolsApiFor(ctx && ctx.engine);
  const b = mtBtn('mt-keybtn', 'KEY', () => openScalePicker(ctx));
  b.setAttribute('aria-label', 'Song key and scale');
  const show = () => {
    b.textContent = mtScaleLabel(mtScale.song);
    b.classList.toggle('is-on', !!mtScale.song.on);
  };
  b.mtDestroy = onScaleChange(show);
  if (!mtScale.loaded) mtLoadSong(api).then(show);
  else show();
  return b;
}

// Clip box button showing the clip's key; tap opens the clip scale picker.
export function clipScaleButton(ctx, { clip } = {}) {
  const api = toolsApiFor(ctx && ctx.engine);
  let cid = clip;
  const b = mtBtn('mt-chooser', 'KEY', () => cid != null && cid >= 0 && openScalePicker(ctx, { clip: cid }));
  const show = () => {
    const c = cid != null && cid >= 0 ? mtScale.clips.get(cid) : null;
    const s = c && !c.follow ? c : mtScale.song;
    b.textContent = 'KEY ' + (s.on ? mtScaleLabel(s) : 'OFF') + (c && !c.follow ? ' •' : '');
    b.classList.toggle('is-on', !!s.on);
  };
  const load = () => {
    if (cid == null || cid < 0) return show();
    Promise.all([mtScale.loaded ? null : mtLoadSong(api), mtLoadClip(api, cid)]).then(show);
  };
  b.mtDestroy = onScaleChange(show);
  b.mtSetClip = (c) => {
    cid = c;
    load();
  };
  load();
  return b;
}

// ---- entry points for the roll ----
// Buttons for the roll's clip box: TOOLS, GROOVE chooser, KEY. `getSelection()` answers the roll's
// selection in the openMidiTools format; `host()` the element the TOOLS panel mounts into (or null).
export function midiToolsButtons(ctx, { track, clipId, getSelection = null, host = null } = {}) {
  let t = track;
  let c = clipId;
  const tools = mtBtn('mt-chooser mt-toolsbtn', 'TOOLS', () => {
    openMidiTools(typeof host === 'function' ? host() : host, ctx, { track: t, clipId: c, selection: getSelection || null });
  });
  const groove = grooveChooser(ctx, { clip: c });
  const key = clipScaleButton(ctx, { clip: c });
  const list = [tools, groove, key];
  list.setClip = (nt, nc) => {
    t = nt;
    c = nc;
    groove.mtSetClip(nc);
    key.mtSetClip(nc);
    if (mtOpenPanel) mtOpenPanel.setClip(nt, nc);
  };
  list.destroy = () => {
    groove.mtDestroy && groove.mtDestroy();
    key.mtDestroy && key.mtDestroy();
  };
  return list;
}

// Action bar item for notes: { label: 'TOOLS', fn }.
export function midiToolsAction(ctx, { track, clipId, getSelection = null, host = null } = {}) {
  return { label: 'TOOLS', fn: () => openMidiTools(typeof host === 'function' ? host() : host, ctx, { track, clipId, selection: getSelection || null }) };
}

// Transport `...` menu entries: song key / scale, groove pool, global groove amount row.
export function midiToolsTransportItems(ctx) {
  return [
    { label: 'KEY / SCALE', fn: () => openScalePicker(ctx) },
    { label: 'GROOVE POOL', fn: () => { const s = ctx && ctx.getSelClip ? ctx.getSelClip() : null; openGroovePool(ctx, { clip: s && s.clipId != null && s.kind !== 'audio' ? s.clipId : null }); } },
    { el: grooveAmountControl(ctx) },
  ];
}

// ---- audio to MIDI ----
let mtJob = null;

function mtProgress(label, onCancel) {
  const el = mtEl('div', 'mt-progress');
  el.setAttribute('role', 'status');
  const txt = mtEl('div', 'mt-progress-txt', label);
  const bar = mtEl('div', 'mt-progress-bar');
  const fill = mtEl('div', 'mt-progress-fill');
  bar.appendChild(fill);
  const x = mtBtn('mt-chip', 'CANCEL', onCancel);
  el.append(txt, bar, x);
  document.body.appendChild(el);
  return {
    set(p) {
      fill.style.width = Math.round(mtClamp(p, 0, 1) * 100) + '%';
      txt.textContent = label + ' ' + Math.round(mtClamp(p, 0, 1) * 100) + '%';
    },
    close: () => el.remove(),
  };
}

// Converts an audio placement into a new MIDI track: mode 'drums' | 'melody' | 'harmony'.
export async function convertToMidi(ctx, { placementId, mode = 'melody' } = {}) {
  const api = toolsApiFor(ctx && ctx.engine);
  const toast = (m) => ctx && ctx.toast && ctx.toast(m);
  if (mtJob) {
    toast('A conversion is already running');
    return null;
  }
  const job = await api.convertStart(placementId, mode);
  if (!(job >= 0)) {
    toast('Cannot convert this clip');
    return null;
  }
  const me = { job, cancelled: false };
  mtJob = me;
  const ui = mtProgress('CONVERTING ' + mode.toUpperCase(), () => {
    me.cancelled = true;
  });
  try {
    for (;;) {
      if (me.cancelled) {
        await api.convertCancel(job);
        toast('Conversion cancelled');
        return null;
      }
      const p = await api.convertStep(job, 6);
      if (p < 0) {
        toast('Conversion failed');
        await api.convertCancel(job);
        return null;
      }
      ui.set(p);
      if (p >= 1) break;
      await new Promise((r) => requestAnimationFrame(() => r()));
    }
    const res = await api.convertFinish(job);
    if (!res) {
      toast('No notes found');
      return null;
    }
    if (ctx && ctx.refresh) ctx.refresh();
    if (ctx && ctx.setSelTrack && res.track >= 0) ctx.setSelTrack(res.track);
    toast('New MIDI track from ' + mode);
    return res;
  } finally {
    ui.close();
    if (mtJob === me) mtJob = null;
  }
}

// Audio clip menu entries: [{ label, fn }] for DRUMS, MELODY, HARMONY.
export function convertMenuItems(ctx, { placementId } = {}) {
  return [
    { label: 'TO MIDI: DRUMS', fn: () => convertToMidi(ctx, { placementId, mode: 'drums' }) },
    { label: 'TO MIDI: MELODY', fn: () => convertToMidi(ctx, { placementId, mode: 'melody' }) },
    { label: 'TO MIDI: HARMONY', fn: () => convertToMidi(ctx, { placementId, mode: 'harmony' }) },
  ];
}
