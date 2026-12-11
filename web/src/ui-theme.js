// Canvas palette: read once from the stylesheet's custom properties so plots and CSS share one source.
const UI_THEME_VARS = {
  well: '--plot-well',
  litSig: '--plot-lit-sig',
  litMod: '--plot-lit-mod',
  litMid: '--plot-lit-mid',
  ink: '--plot-ink',
  ink2: '--ng-ink-2',
  ink3: '--ng-ink-3',
  ink4: '--ng-ink-4',
  line: '--ng-line',
  surface: '--ng-surface-2',
  night: '--ng-night-0',
  chrome: '--chrome-hi',
  sig: '--ng-leaf',
  sigMid: '--ng-leaf-mid',
  sigLo: '--ng-leaf-lo',
  sigHi: '--ng-leaf-hi',
  sigGlint: '--ng-leaf-glint',
  mod: '--ng-gold',
  modMid: '--ng-gold-mid',
  modLo: '--ng-gold-lo',
  modHi: '--ng-gold-hi',
  modGlint: '--ng-gold-glint',
  lav: '--ng-lav-3',
  alert: '--ng-alert',
  alertHi: '--ng-alert-hi',
  srcEnv: '--mod-env',
  srcLfo: '--mod-lfo',
  srcMacro: '--mod-macro',
  srcKey: '--mod-key',
  srcEq: '--mod-eq',
  srcOsc: '--mod-osc',
  band1: '--eq-band-1',
  band2: '--eq-band-2',
  band3: '--eq-band-3',
  band4: '--eq-band-4',
  band5: '--eq-band-5',
  band6: '--eq-band-6',
  band7: '--eq-band-7',
};

function uiReadTheme() {
  const cs = typeof document !== 'undefined' ? getComputedStyle(document.documentElement) : null;
  const out = {};
  for (const k in UI_THEME_VARS) {
    const v = cs ? cs.getPropertyValue(UI_THEME_VARS[k]).trim() : '';
    out[k] = /^#[0-9a-f]{6}$/i.test(v) ? v.toLowerCase() : k === 'well' ? '#000000' : '#888888';
  }
  const cssNumber = (name, fallback) => {
    const v = cs ? cs.getPropertyValue(name).trim() : '';
    return v !== '' && Number.isFinite(Number(v)) ? Number(v) : fallback;
  };
  out.bloom = cssNumber('--plot-bloom', 0);
  out.trace = cssNumber('--plot-trace', 2);
  return Object.freeze(out);
}

export const UI_THEME = uiReadTheme();

// An element's size as layout last left it, kept by one ResizeObserver (created first, so it is told before any
// painter's own observer). A painter reads it instead of the DOM, so it never forces a document layout mid-frame;
// width 0 means hidden. A window resize (or zoom) measures each element once more on its next read.
const _uiBoxes = new WeakMap();
let _uiBoxGen = 0;
const _uiBoxMeasure = (el) => {
  const r = el.getBoundingClientRect();
  const b = { width: r.width, height: r.height, clientWidth: el.clientWidth, clientHeight: el.clientHeight, gen: _uiBoxGen };
  _uiBoxes.set(el, b);
  return b;
};
const _uiBoxObs = typeof ResizeObserver === 'function' ? new ResizeObserver((list) => list.forEach((e) => _uiBoxMeasure(e.target))) : null;
if (typeof window !== 'undefined') window.addEventListener('resize', () => _uiBoxGen++);
// Writes that touch a node only when what it shows changes: an equal write still invalidates its style and layout
export function uiText(el, s) {
  if (el.textContent !== s) el.textContent = s;
}
export function uiHidden(el, h) {
  if (el.hidden !== h) el.hidden = h;
}
export function uiAttr(el, k, v) {
  const s = String(v);
  if (el.getAttribute(k) !== s) el.setAttribute(k, s);
}

// A pane's patch map: bind(id, el, fn) makes fn(patch) run for each Rust patch with that id while el lives.
export function uiPatchMap(host) {
  const map = new Map();
  const fns = new WeakMap();
  host.onPatches((list) => {
    list.forEach((p) => {
      const refs = map.get(p.id);
      if (!refs) return;
      refs.forEach((r) => {
        const el = r.deref();
        if (el) fns.get(el).get(p.id)(p);
        else refs.delete(r);
      });
    });
  });
  return (id, el, fn) => {
    if (!fns.has(el)) fns.set(el, new Map());
    fns.get(el).set(id, fn);
    if (!map.has(id)) map.set(id, new Set());
    map.get(id).add(new WeakRef(el));
  };
}

export function uiBox(el) {
  const b = _uiBoxes.get(el);
  if (b && b.gen === _uiBoxGen && _uiBoxObs) return b;
  if (!b && _uiBoxObs) _uiBoxObs.observe(el);
  return _uiBoxMeasure(el);
}

const _uiTintCache = new Map();

// rgba() string for a theme hex colour at alpha a; cached, so safe inside draw loops
export function uiTint(hex, a) {
  let byA = _uiTintCache.get(hex);
  if (!byA) {
    byA = new Map();
    _uiTintCache.set(hex, byA);
  }
  let s = byA.get(a);
  if (s === undefined) {
    const n = parseInt(hex.slice(1), 16);
    s = `rgba(${(n >> 16) & 255}, ${(n >> 8) & 255}, ${n & 255}, ${a})`;
    byA.set(a, s);
  }
  return s;
}

const _uiWellCache = new WeakMap();

// Fill a plot as dark glass lit from below; lit is 'sig', 'mod' or '' for a flat well
export function uiPaintWell(ctx, w, h, lit) {
  if (!lit) {
    ctx.fillStyle = UI_THEME.well;
    ctx.fillRect(0, 0, w, h);
    return;
  }
  let c = _uiWellCache.get(ctx);
  if (!c || c.w !== w || c.h !== h || c.lit !== lit) {
    const g = ctx.createRadialGradient(w * 0.5, h, 0, w * 0.5, h, w + h);
    g.addColorStop(0, lit === 'mod' ? UI_THEME.litMod : UI_THEME.litSig);
    g.addColorStop(0.55, UI_THEME.litMid);
    g.addColorStop(1, UI_THEME.well);
    c = { w, h, lit, g };
    _uiWellCache.set(ctx, c);
  }
  ctx.fillStyle = c.g;
  ctx.fillRect(0, 0, w, h);
}

// Soft glow of the trace's own colour for the next stroke(s); call uiBloomOff after
export function uiBloom(ctx, hex) {
  if (!UI_THEME.bloom) return;
  ctx.shadowColor = uiTint(hex, 0.55);
  ctx.shadowBlur = UI_THEME.bloom * (window.devicePixelRatio || 1);
}

const _uiFadeCache = new WeakMap();

// Vertical fill under a trace: its colour at a0 on y0 fading to clear on y1; cached per context
export function uiFade(ctx, hex, a0, y0, y1) {
  let byCtx = _uiFadeCache.get(ctx);
  if (!byCtx) {
    byCtx = new Map();
    _uiFadeCache.set(ctx, byCtx);
  }
  const key = `${hex}|${a0}|${y0}|${y1}`;
  let g = byCtx.get(key);
  if (!g) {
    if (byCtx.size > 32) byCtx.clear();
    g = ctx.createLinearGradient(0, y0, 0, y1);
    g.addColorStop(0, uiTint(hex, a0));
    g.addColorStop(1, uiTint(hex, 0));
    byCtx.set(key, g);
  }
  return g;
}

export function uiBloomOff(ctx) {
  ctx.shadowBlur = 0;
  ctx.shadowColor = 'rgba(0, 0, 0, 0)';
}
