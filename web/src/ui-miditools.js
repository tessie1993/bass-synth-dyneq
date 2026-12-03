// MIDI tools panel (generate / transform with ghost preview), groove pool, key and scale pickers, audio to MIDI.
import { openSheet } from './ui-shell.js';
import { toolsApiFor, MT_SCALE_NAMES, MT_KEY_NAMES, MT_PPQN } from './daw-tools-api.js';

const MT_BAR = MT_PPQN * 4;
// Rate codes shared with the MIDI effects (index = engine value).
const MT_RATES = ['1/1', '1/2', '1/2T', '1/4', '1/4T', '1/8', '1/8T', '1/16', '1/16T', '1/32', '1/32T'];
const mtNoteName = (p) => MT_KEY_NAMES[((p % 12) + 12) % 12] + (Math.floor(p / 12) - 1);
const mtClamp = (v, a, b) => Math.max(a, Math.min(b, v));
const mtPct = (v) => Math.round(v) + '%';
// Ticks shown in beats.
const mtTicks = (v) => (v === 0 ? '0' : (v < 0 ? '−' : '') + String(+(Math.abs(v) / MT_PPQN).toFixed(3)) + ' B');

const mtFlat = (n, v) => Array.from({ length: n }, () => v);
const mtArc = (n) => Array.from({ length: n }, (_, i) => Math.sin((Math.PI * i) / Math.max(1, n - 1)));

// Controls: k key, l label, p engine parameter index, sc factor UI value -> engine value.
// Kinds: num (min, max, step, def, fmt), enum (opts, def index = engine value), bool, curve (n points 0..1,
// sent when the tool's PRESET control `presetKey` is 0), steps (custom progression chips, sent when `presetKey` is 0).
const mtNum = (k, l, p, min, max, def, extra = {}) => ({ k, l, p, t: 'num', min, max, step: 1, def, ...extra });
const mtPctC = (k, l, p, min, max, def) => mtNum(k, l, p, min, max, def, { sc: 0.01, fmt: mtPct });
const mtPitch = (k, l, p, def, min = 0, max = 127) => ({ k, l, p, t: 'num', min, max, step: 1, def, fmt: mtNoteName });
const mtEnum = (k, l, p, opts, def = 0) => ({ k, l, p, t: 'enum', opts, def });
const mtRate = (k, l, p, def = 7) => mtEnum(k, l, p, MT_RATES, def);
const mtBool = (k, l, p, def, extra = {}) => ({ k, l, p, t: 'bool', def: def ? 1 : 0, ...extra });
const mtCurve = (k, l, presetKey, def) => ({ k, l, t: 'curve', n: 16, def, presetKey });
const MT_DEGREES = ['–', 'I', 'II', 'III', 'IV', 'V', 'VI', 'VII'];

const mtVoice = (v, on, pulses, rot, pitch) => {
  const b = 3 + v * 5;
  const n = v + 1;
  return [
    mtBool('v' + n + 'on', 'VOICE ' + n, b, on, { head: true }),
    mtNum('v' + n + 'steps', 'STEPS', b + 1, 1, 32, 16, { sub: true }),
    mtNum('v' + n + 'pulses', 'PULSES', b + 2, 0, 32, pulses, { sub: true }),
    mtNum('v' + n + 'rot', 'ROTATION', b + 3, 0, 31, rot, { sub: true }),
    mtPitch('v' + n + 'pitch', 'PITCH', b + 4, pitch),
  ];
};

export const MT_TOOLS = {
  generate: [
    { id: 'rhythm', l: 'RHYTHM', seed: true, ctrls: [
      mtNum('pattern', 'PATTERN', 3, 0, 63, 0),
      mtNum('steps', 'STEPS', 1, 1, 64, 16),
      mtRate('rate', 'RATE', 2),
      mtPctC('density', 'DENSITY', 4, 0, 100, 50),
      mtPctC('split', 'SPLIT', 5, 0, 100, 0),
      mtNum('accent', 'ACCENT EVERY', 6, 0, 16, 4, { fmt: (v) => (v ? String(v) : 'OFF') }),
      mtPctC('accvel', 'ACCENT VEL', 7, 0, 100, 100),
      mtPctC('vel', 'VELOCITY', 8, 0, 100, 70),
      mtPctC('gate', 'GATE', 9, 5, 100, 50),
      mtPitch('pitch', 'PITCH', 0, 36),
    ] },
    { id: 'seed', l: 'SEED', seed: true, ctrls: [
      mtPitch('lo', 'LOWEST', 0, 48),
      mtPitch('hi', 'HIGHEST', 1, 72),
      mtRate('rate', 'RATE', 3),
      mtPctC('density', 'DENSITY', 2, 0, 100, 50),
      mtNum('length', 'LENGTH', 9, 1, 16, 1, { fmt: (v) => v + ' ST' }),
      mtPctC('lenvar', 'LENGTH VAR', 4, 0, 100, 30),
      mtNum('voices', 'VOICES', 5, 1, 8, 1),
      mtPctC('vlo', 'VEL LOW', 6, 0, 100, 50),
      mtPctC('vhi', 'VEL HIGH', 7, 0, 100, 90),
      mtBool('scale', 'USE SCALE', 8, 1),
    ] },
    { id: 'shape', l: 'SHAPE', seed: false, ctrls: [
      mtEnum('preset', 'SHAPE', 5, ['CUSTOM', 'RISE', 'FALL', 'ARCH', 'VALLEY', 'WAVE'], 1),
      mtCurve('contour', 'DRAW', 'preset', () => mtArc(16)),
      mtPitch('lo', 'LOWEST', 0, 48),
      mtPitch('hi', 'HIGHEST', 1, 72),
      mtRate('rate', 'RATE', 2),
      mtPctC('density', 'DENSITY', 3, 0, 100, 100),
      mtPctC('tie', 'TIE', 4, 0, 100, 0),
      mtPctC('vel', 'VELOCITY', 6, 0, 100, 80),
      mtBool('scale', 'USE SCALE', 7, 1),
    ] },
    { id: 'stacks', l: 'STACKS', seed: false, ctrls: [
      mtEnum('prog', 'PROGRESSION', 7, ['CUSTOM', 'I-V-vi-IV', 'ii-V-I-I', 'i-VI-III-VII', 'I-IV-V-IV', 'vi-IV-I-V', 'i-iv-v-i', 'I-vi-IV-V'], 1),
      { k: 'degrees', l: 'CHORDS', t: 'steps', n: 16, opts: MT_DEGREES, def: [1, 5, 6, 4, 1, 5, 6, 4, 1, 5, 6, 4, 1, 5, 6, 4], countKey: 'steps', presetKey: 'prog' },
      mtNum('steps', 'STEPS', 1, 1, 16, 4),
      mtRate('rate', 'STEP LENGTH', 2, 0),
      mtPitch('root', 'ROOT PITCH', 0, 48, 24, 96),
      mtBool('diatonic', 'DIATONIC', 8, 1),
      mtNum('size', 'NOTES', 9, 3, 5, 3),
      mtEnum('chord', 'CHORD', 3, ['MAJ', 'MIN', 'DIM', 'AUG', 'SUS2', 'SUS4', 'MAJ7', 'MIN7', 'DOM7', 'M7B5', 'DIM7', 'ADD9', 'MAJ9', 'MIN9', '6', 'M6', '5'], 0),
      mtNum('inv', 'INVERSION', 4, 0, 3, 0),
      mtEnum('voicing', 'VOICING', 5, ['CLOSE', 'OPEN', 'DROP 2', 'SPREAD'], 0),
      mtPctC('vel', 'VELOCITY', 6, 0, 100, 75),
    ] },
    { id: 'euclid', l: 'EUCLIDEAN', seed: false, ctrls: [
      mtRate('rate', 'RATE', 0),
      mtPctC('vel', 'VELOCITY', 1, 0, 100, 80),
      mtPctC('gate', 'GATE', 2, 5, 100, 50),
      ...mtVoice(0, 1, 4, 0, 36),
      ...mtVoice(1, 1, 2, 4, 38),
      ...mtVoice(2, 0, 7, 0, 42),
      ...mtVoice(3, 0, 3, 2, 46),
    ] },
  ],
  transform: [
    { id: 'arpeggiate', l: 'ARPEGGIATE', seed: true, ctrls: [
      mtEnum('style', 'STYLE', 0, ['UP', 'DOWN', 'UP-DOWN', 'DOWN-UP', 'CONVERGE', 'DIVERGE', 'PINKY', 'THUMB', 'RANDOM', 'ORDER', 'CHORD'], 0),
      mtRate('rate', 'RATE', 1),
      mtPctC('gate', 'GATE', 2, 5, 200, 50),
      mtNum('steps', 'STEPS', 3, 0, 8, 0),
      mtNum('dist', 'DISTANCE', 4, -24, 24, 12, { fmt: (v) => (v > 0 ? '+' : '') + v + ' ST' }),
      mtPctC('decay', 'VEL DECAY', 5, 0, 100, 0),
    ] },
    { id: 'connect', l: 'CONNECT', seed: true, ctrls: [
      mtRate('rate', 'RATE', 0),
      mtPctC('density', 'DENSITY', 1, 0, 100, 100),
      mtNum('spread', 'SPREAD', 2, 0, 12, 0, { fmt: (v) => v + ' ST' }),
      mtPctC('tie', 'TIE', 3, 0, 100, 0),
      mtBool('scale', 'USE SCALE', 4, 1),
    ] },
    { id: 'ornament', l: 'ORNAMENT', seed: true, ctrls: [
      mtEnum('mode', 'MODE', 0, ['FLAM', 'GRACE'], 0),
      mtPctC('amount', 'CHANCE', 1, 0, 100, 100),
      mtNum('pos', 'POSITION', 2, 10, 480, 60, { step: 10, fmt: mtTicks }),
      mtPctC('vel', 'VELOCITY', 3, 0, 100, 60),
      mtNum('interval', 'INTERVAL', 4, -3, 3, 1, { fmt: (v) => (v > 0 ? '+' : '') + v }),
      mtNum('count', 'GRACE NOTES', 5, 1, 4, 1),
    ] },
    { id: 'quantize', l: 'QUANTIZE', seed: false, ctrls: [
      mtRate('grid', 'GRID', 0),
      mtPctC('amount', 'AMOUNT', 1, 0, 100, 100),
      mtBool('starts', 'STARTS', 2, 1),
      mtBool('ends', 'ENDS', 3, 0),
      mtPctC('swing', 'SWING', 4, 0, 100, 0),
    ] },
    { id: 'recombine', l: 'RECOMBINE', seed: true, ctrls: [
      mtEnum('dim', 'DIMENSION', 0, ['PITCH', 'LENGTH', 'VELOCITY', 'ALL'], 0),
      mtEnum('mode', 'MODE', 1, ['ROTATE', 'MIRROR', 'SHUFFLE'], 0),
      mtNum('rotate', 'ROTATE', 2, -16, 16, 1),
    ] },
    { id: 'span', l: 'SPAN', seed: true, ctrls: [
      mtEnum('mode', 'MODE', 0, ['LEGATO', 'TENUTO', 'STACCATO'], 0),
      mtNum('offset', 'OFFSET', 1, -480, 480, 0, { step: 10, fmt: mtTicks }),
      mtPctC('var', 'VARIATION', 2, 0, 100, 0),
      mtPctC('ratio', 'STACCATO', 3, 5, 100, 25),
    ] },
    { id: 'strum', l: 'STRUM', seed: false, ctrls: [
      mtEnum('dir', 'DIRECTION', 0, ['UP', 'DOWN', 'ALTERNATE'], 0),
      mtNum('time', 'TIME', 1, 0, 960, 120, { step: 10, fmt: mtTicks }),
      mtPctC('tension', 'TENSION', 2, -100, 100, 0),
      mtBool('ends', 'KEEP ENDS', 3, 1),
    ] },
    { id: 'timewarp', l: 'TIME WARP', seed: false, ctrls: [
      mtEnum('preset', 'CURVE', 0, ['CUSTOM', 'ACCELERATE', 'DECELERATE', 'ACCEL-DECEL'], 1),
      mtCurve('speed', 'DRAW SPEED', 'preset', () => mtFlat(16, 0.5)),
      mtPctC('amount', 'AMOUNT', 1, 0, 100, 50),
      mtNum('segments', 'SEGMENTS', 2, 1, 16, 4),
      mtBool('span', 'PRESERVE SPAN', 3, 1),
      mtBool('lengths', 'WARP LENGTHS', 4, 1),
    ] },
    { id: 'velshaper', l: 'VELOCITY SHAPER', seed: false, ctrls: [
      mtEnum('preset', 'SHAPE', 0, ['CUSTOM', 'RAMP UP', 'RAMP DOWN', 'TRIANGLE', 'SINE', 'SAW'], 1),
      mtCurve('curve', 'DRAW', 'preset', () => mtArc(16)),
      mtNum('div', 'DIVISION', 1, 1, 16, 1, { fmt: (v) => v + 'X' }),
      mtPctC('lo', 'LOW', 2, 0, 100, 20),
      mtPctC('hi', 'HIGH', 3, 0, 100, 100),
      mtPctC('mix', 'MIX', 4, 0, 100, 100),
    ] },
  ],
};

const mtToolById = (id) => MT_TOOLS.generate.concat(MT_TOOLS.transform).find((t) => t.id === id);

// Settings kept per tool while the page lives (first use reads the values saved with the song).
const mtMemory = { tab: 'transform', tool: { generate: 'rhythm', transform: 'quantize' }, params: {}, synced: new Set() };

function mtDefaults(tool) {
  const p = {};
  for (const c of tool.ctrls) p[c.k] = typeof c.def === 'function' ? c.def() : Array.isArray(c.def) ? c.def.slice() : c.def;
  return p;
}
function mtParamsOf(tool) {
  if (!mtMemory.params[tool.id]) mtMemory.params[tool.id] = mtDefaults(tool);
  return mtMemory.params[tool.id];
}

// Takes the engine's stored values of a tool into the panel once per page life; true when read.
async function mtSyncTool(api, tool) {
  if (mtMemory.synced.has(tool.id)) return false;
  mtMemory.synced.add(tool.id);
  const vals = await api.toolValues(tool.id);
  if (!vals) return false;
  const p = mtParamsOf(tool);
  for (const c of tool.ctrls) {
    if (c.p == null || !(c.p < vals.length) || Number.isNaN(vals[c.p])) continue;
    const v = vals[c.p];
    if (c.t === 'num') p[c.k] = mtClamp(Math.round(v / (c.sc || 1) / (c.step || 1)) * (c.step || 1), c.min, c.max);
    else if (c.t === 'enum') p[c.k] = mtClamp(Math.round(v), 0, c.opts.length - 1);
    else if (c.t === 'bool') p[c.k] = v >= 0.5 ? 1 : 0;
  }
  return true;
}

// Engine job of a tool: values by parameter index, plus the custom curve / progression when selected.
export function mtFlatten(tool, p) {
  const vals = [];
  let curve = null;
  let steps = null;
  for (const c of tool.ctrls) {
    const v = p[c.k];
    if (c.t === 'curve') {
      if ((p[c.presetKey] | 0) === 0) curve = Float32Array.from(v.map((x) => mtClamp(+x || 0, 0, 1)));
    } else if (c.t === 'steps') {
      if ((p[c.presetKey] | 0) === 0) {
        const n = mtClamp(p[c.countKey] | 0, 1, c.n);
        steps = new Float32Array(n * 2);
        for (let i = 0; i < n; i++) steps.set([v[i] | 0, -1], i * 2);
      }
    } else if (c.p != null) vals[c.p] = c.t === 'num' ? +v * (c.sc || 1) : +v;
  }
  return { vals, curve, steps };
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
  const row = mtEl('div', 'mt-row' + (c.sub ? ' mt-row-sub' : ''));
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
      const b = mtBtn('mt-chip', typeof o === 'string' ? o : o.l, () => {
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
      op.textContent = typeof o === 'string' ? o : o.l;
      sel.appendChild(op);
    });
    sel.value = String(get() | 0);
    sel.addEventListener('change', () => set(+sel.value));
    row.appendChild(sel);
  }
  return row;
}

function mtBoolRow(c, get, set) {
  const row = mtEl('div', 'mt-row' + (c.head ? ' mt-row-head' : ''));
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
  head.appendChild(mtEl('div', 'mt-hint', 'DRAW = CUSTOM'));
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
  // Reads the tool's saved values on first use, then shows its controls and previews.
  const show = () => {
    const t = tool();
    build();
    schedule();
    mtSyncTool(api, t).then((read) => {
      if (read && !st.closed && tool() === t) {
        build();
        schedule();
      }
    });
  };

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
    show();
  }

  function setTool(id) {
    mtMemory.tool[mtMemory.tab] = id;
    chips.querySelectorAll('.mt-toolchip').forEach((b) => b.classList.toggle('is-on', b.dataset.tool === id));
    st.autoRev = null;
    show();
  }

  function build() {
    const t = tool();
    const p = mtParamsOf(t);
    const keep = body.dataset.tool === t.id ? body.scrollTop : 0;
    body.dataset.tool = t.id;
    body.textContent = '';
    scopeEl.textContent = mtScopeText(mtScopeOf(st.selection), mtMemory.tab);
    seedBtn.disabled = !t.seed;
    const stepRows = [];
    let rebuild = false;
    const changed = (live) => {
      stepRows.forEach((r) => r.mtShow());
      if (live) return;
      if (rebuild) {
        rebuild = false;
        build();
      }
      schedule();
    };
    for (const c of t.ctrls) {
      const get = () => p[c.k];
      const set = (v, live) => {
        p[c.k] = v;
        // Drawing a curve or editing the progression selects the CUSTOM preset.
        if (c.presetKey && (p[c.presetKey] | 0) !== 0) {
          p[c.presetKey] = 0;
          rebuild = true;
        }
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
    body.scrollTop = keep;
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
        const res = await api.run(st.clip, t.id, flat, st.seed, scope);
        st.autoRev = res ? res.rev : null;
        changedClip(res ? res.ids : null);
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

  // ids: the notes the tool created or changed (the roll may select them).
  function changedClip(ids) {
    if (typeof onApplied === 'function') onApplied(ids || null);
    if (ctx && typeof ctx.rollRefresh === 'function') ctx.rollRefresh(ids || null);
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
    const scope = mtScopeOf(st.selection);
    const res = await api.apply(st.clip, t.id, mtFlatten(t, mtParamsOf(t)), st.seed, scope);
    ghost(null);
    if (!res) {
      if (ctx && ctx.toast) ctx.toast('Tool could not run on this clip');
      return;
    }
    // A fixed note selection moves to the result so the next run acts on it.
    if (scope && scope.ids && typeof st.selection !== 'function') st.selection = res.ids.length ? { ids: res.ids } : null;
    changedClip(res.ids);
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
      api.cancelPreview();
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
// Groove BASE codes (index = engine value).
const MT_GROOVE_BASE = ['1/4', '1/8', '1/8T', '1/16', '1/16T', '1/32'];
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
// `audio`: { clip } (audio clip id) extracts from that clip's onsets instead.
export function openGroovePool(ctx, { clip = null, audio = null, expand = -1 } = {}) {
  const api = toolsApiFor(ctx && ctx.engine);
  const box = mtEl('div', 'mt-groove');
  let handle = null;
  let open = expand;

  const render = async () => {
    const [list, cur] = await Promise.all([api.grooveList(), clip != null ? api.clipGroove(clip) : Promise.resolve(-1)]);
    box.textContent = '';
    box.appendChild(grooveAmountControl(ctx));
    const acts = mtEl('div', 'mt-actions');
    acts.appendChild(mtBtn('', '+ FACTORY', () => openFactory()));
    if (clip != null || audio) {
      acts.appendChild(mtBtn('', 'EXTRACT FROM CLIP', async () => {
        const g = audio ? await api.grooveExtractAudio(audio.clip, 3) : await api.grooveExtract(clip, 3);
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
        let bi = mtClamp(g.base | 0, 0, MT_GROOVE_BASE.length - 1);
        item.appendChild(mtEnumRow(baseC, () => bi, (i) => {
          bi = i;
          api.grooveSet(g.index, 'base', i).then(mtGrooveChanged);
        }));
        const amt = (key, label, min, max) => {
          let t = 0;
          item.appendChild(mtSliderRow(label, min, max, Math.round((g[key] || 0) * 100), mtPct, (x) => {
            clearTimeout(t);
            t = setTimeout(() => api.grooveSet(g.index, key, x / 100).then(mtGrooveChanged), 40);
          }));
        };
        amt('quantize', 'QUANTIZE', 0, 100);
        amt('timing', 'TIMING', 0, 100);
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
        mtGrooveChanged();
        openGroovePool(ctx, { clip, audio, expand: g });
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
  const own = !!(c && !c.follow);
  const s = own ? c : mtScale.song;
  const mask = own && c.mask > 0 ? c.mask : mtMaskOf(s.type);
  const pcs = mtRot(mask, s.root);
  const on = own || !!s.on;
  return {
    on,
    root: s.root,
    type: s.type,
    mask,
    own,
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
        if (patch.follow) await api.setClipScale(clip, -1, 0);
        else await api.setClipScale(clip, patch.root != null ? patch.root : cur.root, patch.type != null ? patch.type : cur.type);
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
      const b = mtBtn('mt-chip', 'CLIP KEY', () => write({ root: mtScale.song.root, type: mtScale.song.type }));
      a.classList.toggle('is-on', follow);
      b.classList.toggle('is-on', !follow);
      seg.append(a, b);
      box.appendChild(seg);
    }

    if (!isClip) {
      const onRow = mtEl('div', 'mt-row');
      onRow.appendChild(mtEl('div', 'mt-lab', 'SCALE'));
      const onBtn = mtBtn('mt-chip mt-toggle', cur.on ? 'ON' : 'OFF', () => write({ on: cur.on ? 0 : 1 }));
      onBtn.classList.toggle('is-on', !!cur.on);
      onRow.appendChild(onBtn);
      box.appendChild(onRow);
    } else if (follow) box.appendChild(mtEl('div', 'mt-note', mtScale.song.on ? 'This clip follows the song key.' : 'This clip follows the song key (scale off).'));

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
    const own = !!(c && !c.follow);
    const s = own ? { ...c, on: true } : mtScale.song;
    b.textContent = 'KEY ' + (s.on ? mtScaleLabel(s) : 'OFF') + (own ? ' •' : '');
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

// Groove pool target from the arrangement selection: { clip } for a MIDI clip, { audio: { clip } } for an audio clip.
function mtSelClipOpts(ctx) {
  const s = ctx && ctx.getSelClip ? ctx.getSelClip() : null;
  if (!s || s.clipId == null || s.clipId < 0) return {};
  const tr = ctx.tracks ? (ctx.tracks() || []).find((t) => t.index === s.track || t.eid === s.track) : null;
  const audio = s.kind === 'audio' || (tr && (tr.kind === 'audio' || tr.kind === 2));
  return audio ? { audio: { clip: s.clipId } } : { clip: s.clipId };
}

// Transport `...` menu entries: song key / scale, groove pool, global groove amount row.
export function midiToolsTransportItems(ctx) {
  return [
    { label: 'KEY / SCALE', fn: () => openScalePicker(ctx) },
    { label: 'GROOVE POOL', fn: () => openGroovePool(ctx, mtSelClipOpts(ctx)) },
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
  const ok = await api.convertStart(placementId, mode);
  if (!(ok > 0)) {
    toast('Cannot convert this clip');
    return null;
  }
  const me = { cancelled: false };
  mtJob = me;
  const ui = mtProgress('CONVERTING ' + mode.toUpperCase(), () => {
    me.cancelled = true;
  });
  try {
    for (;;) {
      if (me.cancelled) {
        await api.convertCancel();
        toast('Conversion cancelled');
        return null;
      }
      const p = await api.convertStep(16384);
      if (p < 0) {
        toast('Conversion failed');
        await api.convertCancel();
        return null;
      }
      ui.set(p);
      if (p >= 1) break;
      await new Promise((r) => requestAnimationFrame(() => r()));
    }
    if (!((await api.convertFound()) > 0)) {
      toast('No notes found');
      return null;
    }
    const res = await api.convertFinish();
    if (!res) {
      toast('No free track for the result');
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
