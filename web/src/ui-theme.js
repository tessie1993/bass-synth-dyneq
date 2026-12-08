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
  const bloom = cs ? parseFloat(cs.getPropertyValue('--plot-bloom')) : NaN;
  out.bloom = Number.isFinite(bloom) ? bloom : 0;
  const trace = cs ? parseFloat(cs.getPropertyValue('--plot-trace')) : NaN;
  out.trace = Number.isFinite(trace) ? trace : 2;
  return Object.freeze(out);
}

export const UI_THEME = uiReadTheme();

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
    const g = ctx.createRadialGradient(w * 0.5, h * 1.25, 0, w * 0.5, h * 1.25, Math.max(w, h) * 0.8);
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
