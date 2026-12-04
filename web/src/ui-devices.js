// Device chain of the selected track: MIDI effects, instrument and audio effects as cards, signal flow left to right.
import { devApi, devMfxDef, devFieldText, devParamMeta, devAutoKind, devArpPresets, devNoteName, DEV_AFX, DEV_AFX_TITLES, DEV_INST_TITLE, DEV_KIND_ICON } from './daw-dev-api.js';
import { INST_SMP, INST_KIT } from './daw-inst.js';
import { openBrowser, isBrowserOpen } from './ui-browser.js';
import { openSheet } from './ui-shell.js';
import { openInstSamplerSheet } from './ui-inst-sampler.js';
import { openInstDrumKitSheet } from './ui-inst-drumkit.js';
import { icMenu } from './ui-inst-common.js';
import { autoBadge } from './ui-arr-auto.js';
import { FXUI_MODULES, fxuiModuleIds } from './ui-fx.js';
import { matrixParam, MOD_SLOT_COUNT, MOD_SOURCE_NAMES } from './params.js';

const DVC_CSS = `
.dvc-root{position:relative;display:flex;flex-direction:column;min-height:0;height:100%;color:#d7e2ec;font-size:13px}
.dvc-chain{flex:1 1 auto;min-height:0;display:flex;align-items:stretch;gap:0;overflow-x:auto;overflow-y:hidden;padding:8px;touch-action:pan-x;-webkit-overflow-scrolling:touch;scroll-snap-type:x proximity}
.dvc-empty{padding:16px 12px;color:#9aabb8;font-size:13px;line-height:1.4}
.dvc-card{flex:0 0 auto;display:flex;flex-direction:column;min-height:0;max-height:100%;border-radius:6px;border:1px solid #384450;background:#23282d;scroll-snap-align:start;overflow:hidden}
.dvc-card.is-off .dvc-body{opacity:.45}
.dvc-card.dvc-inst{border-color:#34404a}
.dvc-head{flex:none;display:flex;align-items:center;height:44px;box-sizing:border-box;border-top:2px solid var(--dvc-color,#2ba6e1);border-bottom:1px solid #384450;background:#2c343c}
.dvc-pow,.dvc-btn,.dvc-preset,.dvc-mods{min-height:44px;padding:0 8px;box-sizing:border-box;border-radius:6px;border:1px solid transparent;background:transparent;color:#d7e2ec;font:inherit;touch-action:manipulation}
.dvc-pow{min-width:44px;color:#9aabb8;font-size:16px}
.dvc-pow.is-active{color:#75c240}
.dvc-title{flex:1 1 auto;min-width:0;min-height:44px;padding:0 8px;border:0;background:transparent;color:#eefdff;font:inherit;font-size:13px;font-weight:700;letter-spacing:.03em;text-transform:uppercase;text-align:left;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;touch-action:manipulation;user-select:none;-webkit-user-select:none;-webkit-touch-callout:none}
.dvc-title.is-held{background:#34404a;border-radius:6px}
.dvc-led{flex:0 0 8px;width:8px;height:8px;border-radius:50%;background:#34404a;margin:0 12px 0 4px}
.dvc-led.is-on{background:#75c240}
.dvc-body{flex:1 1 auto;min-height:0;display:flex;gap:8px;padding:8px;overflow-y:auto}
.dvc-side{flex:0 0 152px;display:flex;flex-direction:column;justify-content:space-evenly;gap:6px;min-width:0}
.dvc-knobs{display:grid;grid-auto-flow:column;grid-template-rows:repeat(2,1fr);grid-auto-columns:64px;gap:4px;align-items:center}
.dvc-knobs:empty{display:none}
.dvc-btn{border-color:#384450;background:#2c343c;font-size:13px;font-weight:600}
.dvc-btn.is-active{background:#2ba6e1;border-color:#2ba6e1;color:#0d1418}
.dvc-pset{display:flex;gap:2px;align-items:stretch}
.dvc-pset .dvc-btn{flex:0 0 44px;padding:0}
.dvc-preset{flex:1 1 auto;min-width:0;display:flex;align-items:center;justify-content:space-between;gap:6px;border-color:#384450;background:#1b2025;color:#eefdff;font-weight:600;text-align:left}
.dvc-preset span{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.dvc-mods{display:flex;align-items:center;width:100%;min-height:36px;border-color:#384450;color:#8bcaf3;font-size:11px;font-weight:700;letter-spacing:.04em;text-align:left;overflow:hidden;white-space:nowrap;text-overflow:ellipsis}
.dvc-note{color:#9aabb8;font-size:11px;line-height:1.35;overflow:hidden;text-overflow:ellipsis}
.dvc-arrow{flex:0 0 16px;align-self:center;text-align:center;color:#9aabb8;font-size:14px}
.dvc-add{flex:0 0 64px;align-self:stretch;border-radius:6px;border:1px dashed #384450;background:transparent;color:#9aabb8;font:inherit;font-size:11px;font-weight:700;letter-spacing:.04em;line-height:1.4;touch-action:manipulation}
.dvc-add.is-mfx{margin-right:0}
.dvc-state{flex:0 0 auto;align-self:flex-start;display:flex;flex-direction:column;justify-content:center;align-items:flex-start;gap:8px;max-width:280px;padding:12px 16px;border-radius:6px;border:1px dashed #384450;color:#9aabb8;font-size:13px;line-height:1.4}
.dvc-state strong{color:#eefdff;font-size:14px}
.dvc-dial{position:relative;display:flex;flex-direction:column;align-items:center;width:64px;min-height:72px;padding:2px 0;box-sizing:border-box;border-radius:6px;border:1px solid transparent;touch-action:none;user-select:none;-webkit-user-select:none;outline:none}
.dvc-dial:focus-visible{border-color:#2ba6e1}
.dvc-dial.is-drag{background:#2c343c}
.dvc-dial svg{width:36px;height:36px;flex:none;transform:rotate(135deg)}
.dvc-dial circle{fill:none;stroke-width:4;stroke-linecap:round}
.dvc-dial .dvc-k-track{stroke:#34404a;stroke-dasharray:66 88}
.dvc-dial .dvc-k-val{stroke:var(--dvc-color,#2ba6e1)}
.dvc-dial-lbl{max-width:64px;font-size:11px;font-weight:700;letter-spacing:.03em;color:#9aabb8;text-transform:uppercase;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.dvc-dial-val{max-width:64px;font:11px ui-monospace,monospace;font-variant-numeric:tabular-nums;color:#eefdff;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.dvc-pads{display:grid;grid-template-columns:repeat(4,44px);gap:3px}
.dvc-pad{min-height:40px;padding:2px;border-radius:4px;border:1px solid #384450;background:#1b2025;color:#9aabb8;font:inherit;font-size:11px;line-height:1.1;overflow:hidden;text-overflow:ellipsis;touch-action:manipulation;user-select:none;-webkit-user-select:none}
.dvc-pad.is-used{background:#2c343c;color:#eefdff}
.dvc-pad.is-sel{border-color:var(--dvc-color,#2ba6e1)}
.dvc-row{display:flex;gap:4px;align-items:center}
.dvc-row .dvc-note{flex:1 1 auto;text-align:center}
.dvc-mod{border-style:dashed}
.dvc-meter{height:6px;border-radius:3px;background:#34404a;overflow:hidden}
.dvc-meter i{display:block;height:100%;width:0;background:var(--dvc-color,#2ba6e1)}
.dvc-chain.is-mapping .dvc-dial{border-color:#2ba6e1;border-style:dashed}
.dvc-ed{display:flex;flex-direction:column;gap:8px;color:#d7e2ec;font-size:13px}
.dvc-ed-grid{display:flex;flex-wrap:wrap;gap:6px}
.dvc-ed-head{flex:1 1 100%;margin-top:4px;color:#9aabb8;font-size:11px;font-weight:700;letter-spacing:.06em}
.dvc-ed-row{display:flex;flex-wrap:wrap;gap:6px;align-items:center}
.dvc-ed select{min-height:44px;flex:1 1 auto;min-width:0;border-radius:6px;border:1px solid #384450;background:#1b2025;color:#eefdff;font:inherit;font-size:13px}
`;

const DVC_HOLD_MS = 480;
const DVC_MFX_COLOR = '#e0a030';
const DVC_INST_COLOR = { synth: '#2ba6e1', sampler: '#75c240', drumkit: '#e0607a', poly: '#8a7cf0', simple: '#3fbf9f', none: '#5b6f7c' };
const DVC_SC_QUICK = { poly: [5, 6, 7, 11], simple: [1, 9, 12, 18] };
const DVC_SYNTH_QUICK = [182, 183, 10, 11];
const DVC_SMP_QUICK = [['volume', 'VOLUME'], ['transpose', 'TRANSPOSE'], ['fltFreq', 'FILTER'], ['ampR', 'RELEASE']];

function dvcEl(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
}

function dvcButton(cls, text, label, fn) {
  const b = dvcEl('button', cls, text);
  b.type = 'button';
  if (label) b.setAttribute('aria-label', label);
  if (fn) b.addEventListener('click', fn);
  return b;
}

function dvcStyle() {
  if (document.getElementById('dvc-style')) return;
  const st = dvcEl('style');
  st.id = 'dvc-style';
  st.textContent = DVC_CSS;
  document.head.appendChild(st);
}

// Marks a control with its automation state when the automation module is present.
function dvcBadge(el, target) {
  try {
    return typeof autoBadge === 'function' ? autoBadge(el, target) : null;
  } catch (_) {
    return null;
  }
}

// Tap and long-press on a title without blocking the horizontal scroll of the chain.
function dvcPress(el, { tap, long }) {
  let st = null;
  const clear = () => {
    if (st) clearTimeout(st.timer);
    el.classList.remove('is-held');
  };
  el.addEventListener('pointerdown', (e) => {
    if (e.button) return;
    clear();
    st = { id: e.pointerId, x: e.clientX, y: e.clientY, fired: false, timer: 0 };
    el.classList.add('is-held');
    st.timer = setTimeout(() => {
      if (!st) return;
      st.fired = true;
      el.classList.remove('is-held');
      if (navigator.vibrate) navigator.vibrate(10);
      if (long) long();
    }, DVC_HOLD_MS);
  });
  el.addEventListener('pointermove', (e) => {
    if (st && e.pointerId === st.id && Math.hypot(e.clientX - st.x, e.clientY - st.y) > 10) {
      clear();
      st = null;
    }
  });
  const end = (e) => {
    if (!st || e.pointerId !== st.id) return;
    const s = st;
    st = null;
    clear();
    if (!s.fired && e.type === 'pointerup' && tap) tap();
  };
  el.addEventListener('pointerup', end);
  el.addEventListener('pointercancel', end);
  el.addEventListener('contextmenu', (e) => e.preventDefault());
  el.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      if (tap) tap();
    } else if (e.key === 'ContextMenu' && long) long();
  });
}

// Value control: vertical (or horizontal) drag changes the value, tap steps lists and switches, double tap resets.
// spec: { label, min, max, def, step, log, names, fmt, value, color, onSet(v), onEnd(v) }
function dvcDial(spec) {
  const { label, min, max, log, names } = spec;
  const def = spec.def == null ? min : spec.def;
  const step = names ? 1 : spec.step || 0;
  const fmt = spec.fmt || ((x) => (names ? names[Math.round(x)] || String(Math.round(x)) : step >= 1 ? String(Math.round(x)) : (+x).toFixed(2)));
  const el = dvcEl('div', 'dvc-dial');
  el.tabIndex = 0;
  el.setAttribute('role', 'slider');
  el.setAttribute('aria-label', label);
  el.setAttribute('aria-valuemin', String(min));
  el.setAttribute('aria-valuemax', String(max));
  if (spec.color) el.style.setProperty('--dvc-color', spec.color);
  el.innerHTML = '<svg viewBox="0 0 36 36" aria-hidden="true"><circle class="dvc-k-track" cx="18" cy="18" r="14"/><circle class="dvc-k-val" cx="18" cy="18" r="14"/></svg>';
  const fill = el.querySelector('.dvc-k-val');
  const lab = dvcEl('div', 'dvc-dial-lbl', label);
  const val = dvcEl('div', 'dvc-dial-val');
  el.append(lab, val);
  const span = max - min || 1;
  const useLog = !!log && min > 0;
  const clamp = (x) => Math.max(min, Math.min(max, x));
  const toU = (x) => (useLog ? Math.log(clamp(x) / min) / Math.log(max / min) : (clamp(x) - min) / span);
  const fromU = (u) => {
    u = Math.max(0, Math.min(1, u));
    let x = useLog ? min * Math.pow(max / min, u) : min + span * u;
    if (step) x = Math.round(x / step) * step;
    return clamp(x);
  };
  let v = Number.isFinite(spec.value) ? clamp(spec.value) : def;
  let drag = null;
  let lastTap = 0;
  const bipolar = min < 0 && max > 0 && !useLog;
  const paint = () => {
    const u = toU(v);
    const z = bipolar ? toU(0) : 0;
    fill.style.strokeDasharray = '0 ' + Math.min(u, z) * 66 + ' ' + Math.abs(u - z) * 66 + ' 88';
    const txt = fmt(v);
    val.textContent = txt;
    el.setAttribute('aria-valuenow', String(v));
    el.setAttribute('aria-valuetext', txt);
  };
  const commit = (x, final) => {
    x = clamp(x);
    const changed = x !== v;
    v = x;
    paint();
    if (changed && spec.onSet) spec.onSet(v);
    if (final && spec.onEnd) spec.onEnd(v);
  };
  const discrete = names || (step >= 1 && max - min <= 2);
  el.addEventListener('pointerdown', (e) => {
    if (e.button) return;
    e.preventDefault();
    try {
      el.setPointerCapture(e.pointerId);
    } catch (_) {}
    drag = { id: e.pointerId, x: e.clientX, y: e.clientY, u: toU(v), moved: false };
    el.classList.add('is-drag');
  });
  el.addEventListener('pointermove', (e) => {
    if (!drag || e.pointerId !== drag.id) return;
    const dx = e.clientX - drag.x;
    const dy = drag.y - e.clientY;
    if (!drag.moved && Math.hypot(dx, dy) < 5) return;
    drag.moved = true;
    const range = names ? Math.max(60, names.length * 14) : 180;
    commit(fromU(drag.u + (dy + dx) / range), false);
  });
  const end = (e) => {
    if (!drag || e.pointerId !== drag.id) return;
    const d = drag;
    drag = null;
    el.classList.remove('is-drag');
    if (e.type === 'pointercancel') return d.moved && spec.onEnd ? spec.onEnd(v) : null;
    if (d.moved) return spec.onEnd ? spec.onEnd(v) : null;
    const now = performance.now();
    if (discrete) {
      commit(v + (step || 1) > max ? min : v + (step || 1), true);
      return;
    }
    if (now - lastTap < 320) {
      lastTap = 0;
      commit(def, true);
    } else lastTap = now;
  };
  el.addEventListener('pointerup', end);
  el.addEventListener('pointercancel', end);
  el.addEventListener('keydown', (e) => {
    const inc = step || span / 100;
    if (e.key === 'ArrowUp' || e.key === 'ArrowRight') commit(v + inc, true);
    else if (e.key === 'ArrowDown' || e.key === 'ArrowLeft') commit(v - inc, true);
    else if (e.key === 'Home') commit(min, true);
    else if (e.key === 'End') commit(max, true);
    else return;
    e.preventDefault();
  });
  paint();
  el.setValue = (x) => {
    if (drag || !Number.isFinite(x)) return;
    v = clamp(x);
    paint();
  };
  el.getValue = () => v;
  return el;
}

// Control description of one parameter of an audio effect module (the rack's own tables first).
function dvcFxSpec(m, id) {
  const meta = devParamMeta(id);
  const mod = FXUI_MODULES[m];
  const c = mod ? mod.ctl.find((x) => x[0] !== 'h' && x[1] === id) : null;
  const spec = { id, label: (meta.name || '').replace(/^.*?\s(?=\S+$)/, '').toUpperCase() || 'P' + id, min: meta.min, max: meta.max, def: meta.default, log: !!meta.log, step: meta.type === 'int' || meta.type === 'enum' || meta.type === 'bool' ? 1 : 0, show: null };
  if (mod && id === mod.mix) spec.label = 'MIX';
  if (c) {
    const kind = c[0];
    if (kind === 'k') {
      spec.label = c[2];
      if (typeof c[3] === 'function') spec.fmt = c[3];
      if (typeof c[4] === 'function') spec.show = c[4];
    } else if (kind === 't') {
      spec.label = c[2];
      spec.names = ['OFF', 'ON'];
      if (typeof c[3] === 'function') spec.show = c[3];
    } else if (kind === 'n') {
      spec.min = c[2];
      spec.max = c[3];
      spec.label = c[4];
      spec.step = 1;
      if (typeof c[5] === 'function') spec.show = c[5];
    } else {
      spec.names = Array.isArray(c[2]) ? c[2].map((n) => String(n).toUpperCase()) : null;
      spec.label = c[3];
      if (spec.names) spec.max = Math.min(spec.max, spec.min + spec.names.length - 1);
      if (typeof c[4] === 'function') spec.show = c[4];
    }
  }
  if (!spec.fmt && !spec.names) {
    const unit = meta.unit ? ' ' + meta.unit : '';
    spec.fmt = (x) => (spec.step >= 1 ? String(Math.round(x)) : meta.unit === '%' ? Math.round(x * 100) + ' %' : Math.abs(x) >= 100 ? Math.round(x) + unit : (+x).toFixed(Math.abs(x) >= 10 ? 1 : 2) + unit);
  }
  return spec;
}

// Full step editor of the step devices (STEP SEQUENCER, STEP ARP, RHYTHMIC STEPS) when its module is present.
async function dvcStepEditor() {
  if (typeof mountStepEditor === 'function') return mountStepEditor;
  try {
    const m = await import('./ui-steps.js');
    return m && typeof m.mountStepEditor === 'function' ? m.mountStepEditor : null;
  } catch (_) {
    return null;
  }
}

// Automation indicators on every synth page control ([data-param-id]) for the synth of `track`.
const _dvcSynthBadges = new Map();
let _dvcSynthTrack = 0;
export function bindSynthPages(track, scope) {
  _dvcSynthTrack = track == null ? 0 : track;
  const scan = () => {
    const host = scope || document;
    host.querySelectorAll('[data-param-id]').forEach((el) => {
      const id = Number(el.dataset.paramId);
      if (!Number.isFinite(id) || el.closest('.dvc-root')) return;
      const target = { track: _dvcSynthTrack, dev: 1, slot: 0, param: id };
      const h = _dvcSynthBadges.get(el);
      if (h && h.id === id) {
        if (h.b && h.b.setTarget) h.b.setTarget(target);
        return;
      }
      if (h && h.b && h.b.destroy) h.b.destroy();
      _dvcSynthBadges.set(el, { id, b: dvcBadge(el, target) });
    });
    _dvcSynthBadges.forEach((h, el) => {
      if (!el.isConnected) {
        if (h.b && h.b.destroy) h.b.destroy();
        _dvcSynthBadges.delete(el);
      }
    });
  };
  scan();
  setTimeout(scan, 300);
}

// Steps the factory sound of the SYNTH on `track` (dir -1 / +1); resolves to the loaded sound's name or ''.
const _dvcSoundIdx = new Map();
export async function stepSynthPreset(ctx, track, dir) {
  const api = devApi(ctx);
  const list = api.synthPresets();
  if (!list.length) return '';
  const k = _dvcSoundIdx.has(track) ? _dvcSoundIdx.get(track) : -1;
  const n = (((k < 0 && dir < 0 ? 0 : k) + (dir < 0 ? -1 : 1)) % list.length + list.length) % list.length;
  if (!(await api.loadSynthPreset(track, list[n]))) return '';
  _dvcSoundIdx.set(track, n);
  if (ctx.refresh) ctx.refresh();
  return list[n].name;
}
export const synthPresetName = (ctx, track) => {
  const k = _dvcSoundIdx.get(track);
  return k == null ? '' : (devApi(ctx).synthPresets()[k] || {}).name || '';
};

// Built-in synth modulation: "LFO 1 → 3 · ENV 2 → 1" from the synth's mod matrix.
async function dvcModSummary(api, i) {
  const slots = Array.from({ length: MOD_SLOT_COUNT }, (_, s) => s);
  const rows = await Promise.all(slots.map((s) => Promise.all([api.synthParam(i, matrixParam(s, 0)), api.synthParam(i, matrixParam(s, 1))])));
  const n = new Map();
  rows.forEach(([src, dst]) => {
    src = Math.round(src);
    if (src > 0 && Math.round(dst) > 0) n.set(src, (n.get(src) || 0) + 1);
  });
  return [...n].map(([src, k]) => (MOD_SOURCE_NAMES[src] || '#' + src) + ' → ' + k).join(' · ');
}

// Standalone track modulators (engine exports, used only when present).
const DVC_MOD_FN = { list: 'session_mod_list', set: 'session_mod_set', setOn: 'session_mod_set_on', out: 'session_mod_output', maps: 'session_mod_maps', mapAdd: 'session_mod_map_add', mapDepth: 'session_mod_map_depth', mapRemove: 'session_mod_map_remove', remove: 'session_mod_remove' };
const dvcModHas = (ctx, k) => !!(ctx.engine && ctx.engine._shadowExports && typeof ctx.engine._shadowExports[DVC_MOD_FN[k]] === 'function');
const dvcModCall = (ctx, k, args) => (dvcModHas(ctx, k) ? ctx.engine.sessionCall(DVC_MOD_FN[k], args) : Promise.resolve(null));
const dvcModArr = (r) => (Array.isArray(r) ? r : r && Array.isArray(r.value) ? r.value : []);
const dvcModList = async (ctx, i) => (dvcModHas(ctx, 'list') ? dvcModArr(await dvcModCall(ctx, 'list', [i]).catch(() => null)) : []);

// `ctx`: the shared SONG context (engine, lib, getSelTrack, tracks, refresh, toast, openDetail ...). Optional hooks
// used when present: ctx.openInstEditor(track, opts), ctx.openSynth(track).
export function mountDeviceChain(host, ctx, { track } = {}) {
  dvcStyle();
  const api = devApi(ctx);
  const root = dvcEl('div', 'dvc-root');
  root.dataset.drop = 'chain';
  const chain = dvcEl('div', 'dvc-chain');
  chain.setAttribute('role', 'list');
  chain.setAttribute('aria-label', 'Device chain');
  root.appendChild(chain);
  if (host) host.appendChild(root);

  const selTrack = () => (ctx.getSelTrack ? ctx.getSelTrack() : -1);
  let cur = track != null ? track : selTrack();
  let token = 0;
  let alive = true;
  let badges = [];
  let leds = [];
  let meters = [];
  let mapFor = null;
  let info = null;
  let pollTimer = 0;
  let renderTimer = 0;
  const toast = (m) => ctx.toast && ctx.toast(m);
  const changed = () => {
    if (ctx.refresh) ctx.refresh();
  };

  const later = () => {
    clearTimeout(renderTimer);
    renderTimer = setTimeout(render, 30);
  };

  function clearBadges() {
    badges.forEach((b) => b && b.destroy && b.destroy());
    badges = [];
  }

  function badge(el, dev, slot, param) {
    el.dataset.target = [dev, slot, param].join(',');
    badges.push(dvcBadge(el, { track: cur, dev, slot, param }));
  }

  // ---------- cards ----------
  // Header: power + name (tap = editor, hold = device menu). Body: optional side column, then two rows of knobs.
  function card({ cls, title, color, power, onPower, onTitle, onLong, led, label }) {
    const el = dvcEl('div', 'dvc-card ' + (cls || ''));
    el.setAttribute('role', 'listitem');
    el.style.setProperty('--dvc-color', color || '#2ba6e1');
    const head = dvcEl('div', 'dvc-head');
    if (onPower) {
      const pw = dvcButton('dvc-pow' + (power ? ' is-active' : ''), '⏻', title + ' on');
      pw.setAttribute('aria-pressed', String(!!power));
      pw.addEventListener('click', () => {
        const on = !pw.classList.contains('is-active');
        pw.classList.toggle('is-active', on);
        pw.setAttribute('aria-pressed', String(on));
        el.classList.toggle('is-off', !on);
        onPower(on);
      });
      head.appendChild(pw);
      if (!power) el.classList.add('is-off');
    }
    const t = dvcButton('dvc-title', title, label || title + ': tap to edit, hold for the device menu');
    dvcPress(t, { tap: onTitle, long: () => onLong && onLong(t) });
    head.appendChild(t);
    if (led) {
      const l = dvcEl('span', 'dvc-led');
      l.setAttribute('aria-hidden', 'true');
      head.appendChild(l);
      leds.push({ el: l, slot: led.slot });
    }
    const body = dvcEl('div', 'dvc-body');
    const knobs = dvcEl('div', 'dvc-knobs');
    body.appendChild(knobs);
    el.append(head, body);
    return { el, body, knobs, side: () => body.querySelector('.dvc-side') || body.insertBefore(dvcEl('div', 'dvc-side'), knobs) };
  }

  const arrow = () => {
    const a = dvcEl('div', 'dvc-arrow', '›');
    a.setAttribute('aria-hidden', 'true');
    return a;
  };

  // items: { label, fn, danger, disabled } (null entries skipped).
  function deviceMenu(anchor, title, items) {
    const list = items.filter(Boolean);
    if (typeof arrContextMenu === 'function') return arrContextMenu(anchor, list);
    icMenu(document.body, title, list.filter((x) => !x.disabled).map((x) => [x.label.toUpperCase(), 'dvc-m', x.fn, x.danger]));
  }

  // Browser in swap mode for this track; the browser panel answers the event, the direct call covers its absence.
  function swap(category, slot, legacy) {
    window.dispatchEvent(new CustomEvent('browser-open', { detail: { mode: 'swap', category, track: cur, slot } }));
    if (!isBrowserOpen() && legacy) openBrowser(ctx, legacy);
  }
  const addMfx = () => swap('mfx', info ? info.mfx.length : 0, { category: 'mfx', target: { type: 'chain', track: cur } });
  const addAfx = () => swap('afx', info ? info.afx.length : 0, { category: 'afx', target: { type: 'chain', track: cur } });

  // ---------- standalone modulators ----------
  // m: { slot, kind, name, on, params: [{ id, label, min, max, def, value }] } as the engine lists them.
  function modCard(m) {
    const title = m.name || m.kind || 'Modulator';
    const c = card({
      cls: 'dvc-mod',
      title,
      color: '#8bcaf3',
      power: m.on !== false,
      onPower: (on) => dvcModCall(ctx, 'setOn', [cur, m.slot, on ? 1 : 0]),
      onTitle: () => modMaps(m),
      onLong: (t) =>
        deviceMenu(t, title, [
          { label: 'Mappings…', fn: () => modMaps(m) },
          { label: 'Delete', danger: true, disabled: !dvcModHas(ctx, 'remove'), fn: () => dvcModCall(ctx, 'remove', [cur, m.slot]).then(after) },
        ]),
    });
    const side = c.side();
    side.style.flexBasis = '96px';
    const meter = dvcEl('div', 'dvc-meter');
    meter.appendChild(dvcEl('i'));
    meter.setAttribute('aria-hidden', 'true');
    meters.push({ el: meter.firstChild, slot: m.slot });
    side.append(dvcEl('div', 'dvc-note', m.kind || ''), meter, dvcButton('dvc-btn', 'MAP', 'Mappings of ' + title, () => modMaps(m)));
    (m.params || []).slice(0, 4).forEach((p) =>
      c.knobs.appendChild(dvcDial({ label: p.label, min: p.min, max: p.max, def: p.def, value: p.value, color: '#8bcaf3', onSet: (x) => dvcModCall(ctx, 'set', [cur, m.slot, p.id, x]) }))
    );
    return c.el;
  }

  async function modMaps(m) {
    const box = dvcEl('div', 'dvc-ed');
    const list = dvcModArr(await dvcModCall(ctx, 'maps', [cur, m.slot]).catch(() => null));
    const grid = dvcEl('div', 'dvc-ed-grid');
    if (!list.length) grid.appendChild(dvcEl('div', 'dvc-note', 'No targets yet.'));
    let close = null;
    list.forEach((t, k) => {
      const row = dvcEl('div', 'dvc-ed-row');
      row.appendChild(dvcDial({ label: t.name || 'Target ' + (k + 1), min: -1, max: 1, def: 0, value: t.depth, fmt: (x) => Math.round(x * 100) + ' %', onSet: (x) => dvcModCall(ctx, 'mapDepth', [cur, m.slot, k, x]) }));
      row.appendChild(dvcButton('dvc-btn', 'Remove', 'Remove ' + (t.name || 'target'), () => dvcModCall(ctx, 'mapRemove', [cur, m.slot, k]).then(() => close && close())));
      grid.appendChild(row);
    });
    const add = dvcButton('dvc-btn', '+ Add target', 'Then tap a knob to modulate it', () => {
      mapFor = m.slot;
      chain.classList.add('is-mapping');
      toast('Tap a knob to modulate it.');
      if (close) close();
    });
    add.disabled = !dvcModHas(ctx, 'mapAdd');
    box.append(grid, add);
    const sh = openSheet({ title: (m.name || 'Modulator') + ' · targets', content: box });
    close = sh && sh.close ? sh.close : null;
  }

  // Mapping mode: the next tap on a knob of the row becomes a target of the modulator.
  chain.addEventListener(
    'pointerdown',
    (e) => {
      if (mapFor == null) return;
      const d = e.target.closest && e.target.closest('.dvc-dial[data-target]');
      e.preventDefault();
      e.stopPropagation();
      const slot = mapFor;
      mapFor = null;
      chain.classList.remove('is-mapping');
      if (!d) return;
      const [dev, s, param] = d.dataset.target.split(',').map(Number);
      dvcModCall(ctx, 'mapAdd', [cur, slot, dev, s, param, 0.5]).then(() => toast('Mapped. Set the depth under MAP.'));
    },
    true
  );

  // ---------- MIDI effects ----------
  const visibleFields = (def, vals) => {
    const g = (id) => vals[id];
    return def.fields.filter((f) => !f.show || f.show(g));
  };

  function quickFields(def, vals) {
    const g = (id) => vals[id];
    const out = [];
    def.quick.forEach((id) => {
      let f = def.fields.find((x) => x.id === id);
      if (f && f.show && !f.show(g)) f = def.fields.find((x) => x.id === id + 1 && (!x.show || x.show(g)));
      if (f && !out.includes(f)) out.push(f);
    });
    return out;
  }

  function mfxDial(slot, f, vals, onEnd) {
    const d = dvcDial({
      label: f.label,
      min: f.min,
      max: f.max,
      def: f.def,
      step: f.int ? 1 : 0,
      log: !!f.log,
      names: f.names || (f.sw ? ['OFF', 'ON'] : null),
      fmt: (x) => devFieldText(f, x),
      value: vals[f.id],
      color: DVC_MFX_COLOR,
      onSet: (x) => {
        vals[f.id] = x;
        api.mfxSet(cur, slot, f.id, x);
        api.autoTouch(cur, 5, slot, f.id, x);
      },
      onEnd: (x) => {
        api.autoRelease(cur, 5, slot, f.id);
        if (onEnd) onEnd(f, x);
      },
    });
    badge(d, 5, slot, f.id);
    return d;
  }

  function mfxCard(dev) {
    const def = devMfxDef(dev.kind);
    if (!def) return null;
    const c = card({
      cls: 'dvc-mfx',
      title: def.name,
      color: DVC_MFX_COLOR,
      power: dev.on,
      led: { slot: dev.slot },
      onPower: (on) => api.mfxSetOn(cur, dev.slot, on).then(changed),
      onTitle: () => mfxEditor(dev),
      onLong: (t) => mfxMenu(t, dev),
    });
    quickFields(def, dev.vals).forEach((f) => c.knobs.appendChild(mfxDial(dev.slot, f, dev.vals, (fl) => (fl.names || fl.sw ? later() : null))));
    return c.el;
  }

  async function mfxDuplicate(dev) {
    const s = await api.mfxCopy(cur, dev.slot, dev.slot + 1);
    if (s < 0) toast('The MIDI effect chain is full (8 devices).');
    changed();
    render();
  }

  function mfxMenu(anchor, dev) {
    const def = devMfxDef(dev.kind);
    const n = info ? info.mfx.length : 0;
    deviceMenu(anchor, def.name, [
      { label: dev.on ? 'Bypass' : 'Switch on', fn: () => api.mfxSetOn(cur, dev.slot, !dev.on).then(after) },
      { label: 'Duplicate', fn: () => mfxDuplicate(dev) },
      { label: 'Delete', danger: true, fn: () => api.mfxRemove(cur, dev.slot).then(after) },
      { label: 'Save preset', fn: () => mfxSave(dev) },
      { label: 'Move left', disabled: dev.slot <= 0, fn: () => api.mfxMove(cur, dev.slot, dev.slot - 1).then(after) },
      { label: 'Move right', disabled: dev.slot >= n - 1, fn: () => api.mfxMove(cur, dev.slot, dev.slot + 1).then(after) },
      { label: 'Swap…', fn: () => swap('mfx', dev.slot, { category: 'mfx', target: { type: 'chain', track: cur, swap: { group: 'mfx', slot: dev.slot } } }) },
      { label: 'Add MIDI effect', fn: addMfx },
    ]);
  }

  async function mfxSave(dev) {
    const def = devMfxDef(dev.kind);
    const name = (window.prompt(def.name + ' preset name', 'My ' + def.name) || '').trim();
    if (!name) return;
    const v = await api.mfxValues(cur, dev.slot, dev.kind);
    await api.savePreset('mfx', { kind: dev.kind, name, v });
    toast('"' + name + '" saved: it is in the browser under MIDI FX and USER.');
  }

  async function mfxEditor(dev) {
    const def = devMfxDef(dev.kind);
    const stepFn = def.steps ? await dvcStepEditor() : null;
    const box = dvcEl('div', 'dvc-ed');
    const top = dvcEl('div', 'dvc-ed-row');
    const pow = dvcButton('dvc-btn' + (dev.on ? ' is-active' : ''), dev.on ? 'ON' : 'OFF', 'Device on or off');
    pow.setAttribute('aria-pressed', String(dev.on));
    pow.addEventListener('click', () => {
      dev.on = !dev.on;
      pow.classList.toggle('is-active', dev.on);
      pow.textContent = dev.on ? 'ON' : 'OFF';
      pow.setAttribute('aria-pressed', String(dev.on));
      api.mfxSetOn(cur, dev.slot, dev.on);
    });
    top.appendChild(pow);
    if (dev.kind === 1) {
      const sel = dvcEl('select');
      sel.setAttribute('aria-label', 'ARP pattern');
      const first = dvcEl('option', '', 'PATTERN…');
      first.value = '';
      sel.appendChild(first);
      let bank = '';
      let grp = null;
      devArpPresets().forEach((p, k) => {
        if (p.bank !== bank) {
          bank = p.bank;
          grp = dvcEl('optgroup');
          grp.label = bank;
          sel.appendChild(grp);
        }
        const o = dvcEl('option', '', p.name);
        o.value = String(k);
        grp.appendChild(o);
      });
      sel.addEventListener('change', async () => {
        const p = devArpPresets()[Number(sel.value)];
        if (!p) return;
        await api.mfxApplyValues(cur, dev.slot, p.values);
        Object.assign(dev.vals, p.values);
        paintGrid();
      });
      top.appendChild(sel);
    }
    top.appendChild(dvcButton('dvc-btn', 'SAVE', 'Save as preset', () => mfxSave(dev)));
    const grid = dvcEl('div', 'dvc-ed-grid');
    let steps = null;
    if (stepFn) {
      const stepHost = dvcEl('div', 'dvc-ed-steps');
      box.append(top, stepHost, grid);
      try {
        steps = stepFn(stepHost, ctx, { track: cur, slot: dev.slot });
      } catch (_) {
        steps = null;
      }
    } else box.append(top, grid);
    let local = [];
    function paintGrid() {
      local.forEach((b) => b && b.destroy && b.destroy());
      local = [];
      grid.textContent = '';
      const keep = badges;
      badges = [];
      visibleFields(def, dev.vals).filter((f) => !(steps && f.lane)).forEach((f) => grid.appendChild(mfxDial(dev.slot, f, dev.vals, (fl) => (fl.names || fl.sw ? paintGrid() : null))));
      local = badges;
      badges = keep;
    }
    paintGrid();
    openSheet({
      title: def.name + ' · ' + (info ? info.name : ''),
      content: box,
      onClose: () => {
        local.forEach((b) => b && b.destroy && b.destroy());
        if (steps && steps.destroy) steps.destroy();
        render();
      },
    });
  }

  // ---------- audio effects ----------
  function afxDial(m, spec, vals, onEnd) {
    const d = dvcDial({
      ...spec,
      value: vals[spec.id],
      color: (FXUI_MODULES[m] && FXUI_MODULES[m].color) || '#2ba6e1',
      onSet: (x) => {
        vals[spec.id] = x;
        api.fxSet(cur, spec.id, x);
      },
      onEnd: (x) => {
        api.autoRange(cur, 4, spec.id, spec.min, spec.max, spec.names ? (spec.names.length === 2 ? 2 : 1) : spec.step >= 1 ? 1 : devAutoKind(devParamMeta(spec.id)));
        if (onEnd) onEnd(spec, x);
      },
    });
    badge(d, 4, 0, spec.id);
    return d;
  }

  function afxCard(dev) {
    const d = DEV_AFX[dev.m];
    const title = DEV_AFX_TITLES[dev.m];
    const c = card({
      cls: 'dvc-afx',
      title,
      color: (FXUI_MODULES[dev.m] && FXUI_MODULES[dev.m].color) || '#2ba6e1',
      power: !dev.bypassed,
      onPower: (on) => api.fxBypass(cur, dev.m, !on).then(changed),
      onTitle: () => afxEditor(dev),
      onLong: (t) => afxMenu(t, dev),
    });
    const g = (id) => dev.vals[id];
    const ids = d.quick.concat(d.mix ? [d.mix] : []);
    ids.forEach((id) => {
      const spec = dvcFxSpec(dev.m, id);
      if (spec.show && !spec.show(g)) return;
      c.knobs.appendChild(afxDial(dev.m, spec, dev.vals, (s) => (s.names ? later() : null)));
    });
    return c.el;
  }

  function afxMenu(anchor, dev) {
    const title = DEV_AFX_TITLES[dev.m];
    const list = info ? info.afx : [];
    const k = list.findIndex((x) => x.m === dev.m);
    deviceMenu(anchor, title, [
      { label: dev.bypassed ? 'Switch on' : 'Bypass', fn: () => api.fxBypass(cur, dev.m, !dev.bypassed).then(after) },
      { label: 'Duplicate', disabled: true, fn: () => {} },
      { label: 'Delete', danger: true, fn: () => api.fxRemove(cur, dev.m).then(after) },
      { label: 'Save preset', fn: () => afxSave(dev) },
      { label: 'Move left', disabled: k <= 0, fn: () => api.fxMove(cur, dev.m, -1).then(after) },
      { label: 'Move right', disabled: k < 0 || k >= list.length - 1, fn: () => api.fxMove(cur, dev.m, 1).then(after) },
      { label: 'Swap…', fn: () => swap('afx', k, { category: 'afx', target: { type: 'chain', track: cur, swap: { group: 'afx', m: dev.m } } }) },
      { label: 'Add audio effect', fn: addAfx },
    ]);
  }

  async function afxSave(dev) {
    const title = DEV_AFX_TITLES[dev.m];
    const name = (window.prompt(title + ' preset name', 'My ' + title) || '').trim();
    if (!name) return;
    const v = await api.fxReadValues(cur, fxuiModuleIds(dev.m));
    await api.savePreset('afx', { kind: dev.m, name, v });
    toast('"' + name + '" saved: it is in the browser under AUDIO FX and USER.');
  }

  async function afxEditor(dev) {
    const mod = FXUI_MODULES[dev.m];
    const title = DEV_AFX_TITLES[dev.m];
    const ids = fxuiModuleIds(dev.m);
    Object.assign(dev.vals, await api.fxReadValues(cur, ids));
    const box = dvcEl('div', 'dvc-ed');
    const grid = dvcEl('div', 'dvc-ed-grid');
    box.appendChild(grid);
    let local = [];
    const g = (id) => dev.vals[id];
    function paintGrid() {
      local.forEach((b) => b && b.destroy && b.destroy());
      grid.textContent = '';
      const keep = badges;
      badges = [];
      (mod ? mod.ctl : []).forEach((c) => {
        if (c[0] === 'h') {
          grid.appendChild(dvcEl('div', 'dvc-ed-head', c[1]));
          return;
        }
        const spec = dvcFxSpec(dev.m, c[1]);
        if (spec.show && !spec.show(g)) return;
        grid.appendChild(afxDial(dev.m, spec, dev.vals, (s) => (s.names ? paintGrid() : null)));
      });
      if (mod && mod.mix) grid.appendChild(afxDial(dev.m, dvcFxSpec(dev.m, mod.mix), dev.vals));
      local = badges;
      badges = keep;
    }
    paintGrid();
    openSheet({
      title: title + ' · ' + (info ? info.name : ''),
      content: box,
      onClose: () => {
        local.forEach((b) => b && b.destroy && b.destroy());
        render();
      },
    });
  }

  // ---------- instrument ----------
  async function openInstEditor(opts) {
    const t0 = await api.track(cur);
    if (t0 && (t0.inst === 'poly' || t0.inst === 'simple')) return scinstEditor(t0.inst);
    if (ctx.openInstEditor) return ctx.openInstEditor(cur, opts || {});
    const t = t0;
    if (!t || (t.inst !== 'sampler' && t.inst !== 'drumkit')) return null;
    const i = cur;
    const m = await api.model(i, t.inst);
    const tr = { eid: i, name: t.name || 'Track ' + (i + 1), inst: m, userNamed: true, stash: {} };
    const ictx = {
      engine: ctx.engine,
      lib: ctx.lib,
      E: api.E,
      track: tr,
      dirty: () => api.setModel(i, m),
      say: toast,
      bpm: api.bpm,
      rename: () => {},
      reopen: (o) => openInstEditor(o),
      refresh: () => {
        changed();
        render();
      },
      loadKit: (x, item) => api.loadKit(i, item),
      saveKit: (x, name) => api.saveKit(i, m.kit, name),
      toKit: async () => {
        if (await api.samplerToKit(i)) {
          await render();
          openInstEditor();
        } else toast('The slices could not become a kit.');
      },
      toClip: async () => toast((await api.samplerToClip(i)) ? 'The slices are a MIDI clip on the track.' : 'The slices could not become a clip.'),
    };
    return t.inst === 'sampler' ? openInstSamplerSheet(ictx, opts || {}) : openInstDrumKitSheet(ictx, opts || {});
  }

  function scinstText(f, v) {
    if (f.names || f.sw || f.note) return devFieldText(f, v);
    if (f.unit === 'Hz') return v >= 1000 ? (v / 1000).toFixed(2) + ' kHz' : Math.round(v) + ' Hz';
    if (f.unit === 'ms') return v >= 1000 ? (v / 1000).toFixed(2) + ' s' : (v < 10 ? v.toFixed(1) : Math.round(v)) + ' ms';
    if (f.unit === 'st' || f.unit === 'ct') return (v > 0 ? '+' : '') + (f.int ? Math.round(v) : v.toFixed(1)) + ' ' + f.unit;
    return (f.int ? String(Math.round(v)) : Math.abs(v) >= 100 ? String(Math.round(v)) : (+v).toFixed(1)) + (f.unit ? ' ' + f.unit : '');
  }

  function scinstDial(type, f, vals, color, onPick) {
    const d = dvcDial({
      label: f.label,
      min: f.min,
      max: f.max,
      def: f.def,
      log: f.log,
      names: f.names || (f.sw ? ['OFF', 'ON'] : null),
      step: f.int || f.sw ? 1 : 0,
      fmt: (x) => scinstText(f, x),
      value: vals[f.id],
      color,
      onSet: (x) => {
        vals[f.id] = x;
        api.scinstSet(cur, type, f.id, x);
      },
      onEnd: () => onPick && onPick(f),
    });
    badge(d, type === 'poly' ? 7 : 8, 0, f.id);
    return d;
  }

  async function scinstEditor(type) {
    const fields = await api.scinstFields(type);
    const vals = {};
    for (const f of fields) vals[f.id] = await api.scinstGet(cur, type, f.id);
    const color = DVC_INST_COLOR[type];
    const box = dvcEl('div', 'dvc-ed');
    const keep = badges;
    badges = [];
    if (type === 'simple') {
      const top = dvcEl('div', 'dvc-ed-row');
      top.appendChild(dvcEl('span', 'dvc-note', api.simpleSampleName(cur) || 'No sample'));
      top.appendChild(dvcButton('dvc-btn', 'LOAD SAMPLE…', 'Pick a sample from the browser', () => openBrowser(ctx, { category: 'samples', target: { type: 'track', track: cur } })));
      box.appendChild(top);
    }
    const grid = dvcEl('div', 'dvc-ed-grid');
    fields.forEach((f) => grid.appendChild(scinstDial(type, f, vals, color)));
    box.appendChild(grid);
    const local = badges;
    badges = keep;
    openSheet({
      title: DEV_INST_TITLE[type] + ' · ' + (info ? info.name : ''),
      content: box,
      onClose: () => {
        local.forEach((b) => b && b.destroy && b.destroy());
        render();
      },
    });
  }

  async function openSynth(tab) {
    const got = await api.setSynthTarget(cur);
    if (got !== cur && cur !== 0) toast('The synth pages cannot reach this track yet: they edit the main synth.');
    const name = info ? info.name : 'this track';
    let r = null;
    if (ctx.openSynth) r = await ctx.openSynth(cur, { name, target: got, tab });
    else {
      const app = typeof window !== 'undefined' ? window.__BASS_SYNTH_APP__ : null;
      if (app && app.synthUi && app.synthUi.setSubTab) app.synthUi.setSubTab('osc');
      if (got === cur) toast('The synth pages edit ' + name + '.');
    }
    const app = window.__BASS_SYNTH_APP__;
    if (tab && app && app.synthUi && app.synthUi.setSubTab) app.synthUi.setSubTab(tab);
    bindSynthPages(got);
    return r;
  }

  const instCategory = (type) => (type === 'synth' ? 'presets' : type === 'drumkit' ? 'drums' : 'instruments');
  const instSwap = (type) => swap(instCategory(type), 0, { category: type === 'drumkit' ? 'drums' : type === 'synth' ? 'sounds' : 'instruments', target: { type: 'track', track: cur } });

  function instMenu(anchor, type) {
    deviceMenu(anchor, DEV_INST_TITLE[type] || 'Instrument', [
      { label: 'Bypass', disabled: true, fn: () => {} },
      { label: 'Duplicate', disabled: true, fn: () => {} },
      { label: 'Delete', danger: true, disabled: cur === 0, fn: () => api.setInstrument(cur, 'none').then(after) },
      type === 'synth' ? { label: 'Save preset', fn: () => saveSound() } : null,
      type === 'drumkit' ? { label: 'Save kit', fn: () => saveKit() } : null,
      { label: 'Swap preset…', fn: () => instSwap(type) },
      { label: 'Other instrument…', fn: () => swap('instruments', 0, { category: 'instruments', target: { type: 'track', track: cur } }) },
    ]);
  }

  async function saveSound() {
    const name = (window.prompt('Sound name', info ? info.name : 'My sound') || '').trim();
    if (!name) return;
    toast((await api.saveSynthSound(cur, name)) ? '"' + name + '" saved: it is in the browser under SOUNDS.' : 'The sound could not be saved.');
  }

  async function saveKit() {
    const name = (window.prompt('Kit name', info ? info.name + ' kit' : 'My kit') || '').trim();
    if (!name) return;
    const m = await api.model(cur, 'drumkit');
    await api.saveKit(cur, m.kit, name);
  }

  function instCard() {
    const type = info.inst || 'none';
    const color = DVC_INST_COLOR[type] || '#5b6f7c';
    if (type === 'none') {
      const el = dvcEl('div', 'dvc-state');
      el.setAttribute('role', 'listitem');
      el.dataset.drop = 'instrument';
      el.appendChild(dvcEl('strong', '', 'No instrument'));
      el.appendChild(dvcEl('div', '', 'Drop one here or pick one.'));
      el.appendChild(dvcButton('dvc-btn', 'Add instrument', 'Open the browser on instruments', () => swap('instruments', 0, { category: 'instruments', target: { type: 'track', track: cur } })));
      return el;
    }
    const title = DEV_INST_TITLE[type] + (type === 'synth' && cur === 0 ? ' · MAIN' : '');
    const c = card({ cls: 'dvc-inst', title, color, onTitle: () => (type === 'synth' ? openSynth() : openInstEditor()), onLong: (t) => instMenu(t, type) });
    c.el.dataset.drop = 'instrument';
    c.el.dataset.track = String(cur);
    const q = info.instVals || {};
    const side = type === 'drumkit' ? null : c.side();
    if (type === 'synth') {
      const pf = dvcButton('dvc-preset', null, 'Preset ' + (synthPresetName(ctx, cur) || 'none') + '. Tap to swap', () => instSwap(type));
      pf.append(dvcEl('span', '', synthPresetName(ctx, cur) || 'Choose preset'), dvcEl('span', '', '▾'));
      const mods = dvcButton('dvc-mods', info.mods || 'No modulation', 'Built-in modulators: ' + (info.mods || 'none') + '. Tap to open modulation', () => openSynth('mod'));
      const step = async (dir) => {
        const got = await stepSynthPreset(ctx, cur, dir);
        if (got) later();
      };
      const row = dvcEl('div', 'dvc-pset');
      row.append(dvcButton('dvc-btn', '‹', 'Previous preset', () => step(-1)), pf, dvcButton('dvc-btn', '›', 'Next preset', () => step(1)));
      side.style.flexBasis = '176px';
      side.append(row, mods, dvcButton('dvc-btn', 'Edit synth', 'Open the synth editor for this track', () => openSynth()));
      DVC_SYNTH_QUICK.forEach((id) => {
        const meta = devParamMeta(id);
        const d = dvcDial({
          label: String(meta.name || 'P' + id).replace(/^Filter 1 /i, ''),
          min: meta.min,
          max: meta.max,
          def: meta.default,
          log: !!meta.log,
          step: meta.type === 'int' || meta.type === 'enum' ? 1 : 0,
          fmt: (x) => (meta.unit === 'Hz' ? (x >= 1000 ? (x / 1000).toFixed(2) + ' kHz' : Math.round(x) + ' Hz') : meta.unit === '%' || meta.max === 1 ? Math.round(x * 100) + ' %' : (+x).toFixed(2) + (meta.unit ? ' ' + meta.unit : '')),
          value: q[id],
          color,
          onSet: (x) => api.setSynthParam(cur, id, x),
          onEnd: () => api.autoRangeParam(cur, 1, id),
        });
        badge(d, 1, 0, id);
        c.knobs.appendChild(d);
      });
    } else if (type === 'sampler') {
      side.append(dvcEl('div', 'dvc-note', info.sampleName || 'No sample: drop one here.'), dvcButton('dvc-btn', 'Edit sampler', 'Open the sampler editor', () => openInstEditor()));
      DVC_SMP_QUICK.forEach(([key, label]) => {
        const sp = INST_SMP[key];
        if (!sp) return;
        const d = dvcDial({
          label,
          min: sp.min,
          max: sp.max,
          def: sp.def,
          log: key === 'fltFreq',
          step: key === 'transpose' ? 1 : 0,
          fmt: key === 'volume' ? (x) => (x <= -69.9 ? '−∞ dB' : x.toFixed(1) + ' dB') : key === 'transpose' ? (x) => (x > 0 ? '+' : '') + Math.round(x) + ' st' : key === 'fltFreq' ? (x) => (x >= 1000 ? (x / 1000).toFixed(1) + ' kHz' : Math.round(x) + ' Hz') : (x) => (x < 1 ? Math.round(x * 1000) + ' ms' : x.toFixed(2) + ' s'),
          value: q[key],
          color,
          onSet: (x) => api.smpSet(cur, key, x),
          onEnd: () => {
            if (key === 'fltFreq' && !(q.fltOn >= 0.5)) {
              q.fltOn = 1;
              api.smpSet(cur, 'fltOn', 1);
            }
          },
        });
        badge(d, 2, 0, sp.id);
        c.knobs.appendChild(d);
      });
    } else if (type === 'drumkit') {
      kitBody(c, color);
    } else if (type === 'poly' || type === 'simple') {
      if (type === 'simple') side.appendChild(dvcEl('div', 'dvc-note', api.simpleSampleName(cur) || 'No sample: drop one here.'));
      side.appendChild(dvcButton('dvc-btn', 'Edit ' + DEV_INST_TITLE[type].toLowerCase(), 'Open the full editor', () => scinstEditor(type)));
      (info.scFields || []).filter((f) => DVC_SC_QUICK[type].includes(f.id)).forEach((f) => c.knobs.appendChild(scinstDial(type, f, q, color)));
    }
    return c.el;
  }

  function kitBody(c, color) {
    const kp = info.kit || { used: [], sel: 36, bank: 2 };
    const names = new Map(kp.used.map((p) => [p.note, p.name]));
    let bank = Math.floor(kp.sel / 16) % 8;
    let sel = kp.sel;
    const head = dvcEl('div', 'dvc-row');
    const lbl = dvcEl('span', 'dvc-note');
    const prev = dvcButton('dvc-btn', '‹', 'Previous pad bank', () => {
      bank = (bank + 7) % 8;
      paint();
    });
    const next = dvcButton('dvc-btn', '›', 'Next pad bank', () => {
      bank = (bank + 1) % 8;
      paint();
    });
    head.append(prev, lbl, next);
    const grid = dvcEl('div', 'dvc-pads');
    grid.setAttribute('role', 'group');
    grid.setAttribute('aria-label', 'Pads');
    const side = c.side();
    const dup = dvcButton('dvc-btn', 'Duplicate pad', 'Duplicate the selected pad onto the next empty pad', async () => {
      const to = await api.padDuplicate(cur, sel);
      if (to < 0) return toast(names.has(sel) ? 'Every pad is in use.' : 'The selected pad is empty.');
      toast('Pad ' + devNoteName(sel) + ' copied to ' + devNoteName(to) + '.');
      changed();
      render();
    });
    const kitSide = dvcEl('div', 'dvc-side');
    kitSide.append(dup, dvcButton('dvc-btn', 'Edit kit', 'Open the drum kit editor', () => openInstEditor({ page: 'pads' })));
    function paint() {
      lbl.textContent = devNoteName(bank * 16) + '–' + devNoteName(bank * 16 + 15);
      grid.textContent = '';
      // Rows from the top: highest pads first, like a pad grid.
      for (let r = 3; r >= 0; r--) {
        for (let k = 0; k < 4; k++) {
          const note = bank * 16 + r * 4 + k;
          const used = names.has(note);
          const b = dvcButton('dvc-pad' + (used ? ' is-used' : '') + (note === sel ? ' is-sel' : ''), used ? names.get(note) || devNoteName(note) : devNoteName(note), 'Pad ' + devNoteName(note) + (used ? ' ' + names.get(note) : ' empty'));
          b.addEventListener('pointerdown', (e) => {
            if (e.button) return;
            sel = note;
            api.selectPad(cur, note);
            if (used) api.padNote(cur, note, 0.85);
            grid.querySelectorAll('.dvc-pad').forEach((x) => x.classList.toggle('is-sel', x === b));
          });
          const off = () => {
            if (used) api.padNote(cur, note, 0);
          };
          b.addEventListener('pointerup', off);
          b.addEventListener('pointercancel', off);
          grid.appendChild(b);
        }
      }
    }
    paint();
    const sp = INST_KIT.volume;
    const vol = dvcDial({
      label: 'Volume',
      min: sp.min,
      max: sp.max,
      def: sp.def,
      fmt: (x) => (x <= -69.9 ? '−∞ dB' : x.toFixed(1) + ' dB'),
      value: info.instVals ? info.instVals.volume : sp.def,
      color,
      onSet: (x) => api.kitSet(cur, 'volume', x),
    });
    badge(vol, 3, 0, sp.id);
    side.style.flexBasis = 'auto';
    side.append(head, grid);
    c.knobs.appendChild(vol);
    c.body.appendChild(kitSide);
  }

  // ---------- data ----------
  async function gather(i) {
    const t = await api.track(i);
    if (!t) return null;
    const out = { index: i, kind: t.kind, inst: t.kind === 'midi' ? t.inst || 'none' : null, name: t.name || 'Track ' + (i + 1), mfx: [], afx: [], instVals: {} };
    if (t.kind === 'midi') {
      out.inst = await api.instCode(i).catch(() => out.inst);
      const list = await api.mfxList(i);
      for (const d of list) out.mfx.push({ ...d, vals: await api.mfxValues(i, d.slot, d.kind) });
      if (out.inst === 'synth') {
        const vals = await Promise.all(DVC_SYNTH_QUICK.map((id) => api.synthParam(i, id)));
        DVC_SYNTH_QUICK.forEach((id, k) => (out.instVals[id] = vals[k]));
        out.mods = await dvcModSummary(api, i);
      } else if (out.inst === 'sampler') {
        const keys = DVC_SMP_QUICK.map((x) => x[0]).concat(['fltOn']);
        const vals = await Promise.all(keys.map((k) => api.smpGet(i, k)));
        keys.forEach((k, n) => (out.instVals[k] = vals[n]));
        const m = await api.model(i, 'sampler').catch(() => null);
        out.sampleName = m && m.sampler ? m.sampler.name || '' : '';
      } else if (out.inst === 'poly' || out.inst === 'simple') {
        out.scFields = await api.scinstFields(out.inst);
        for (const id of DVC_SC_QUICK[out.inst]) out.instVals[id] = await api.scinstGet(i, out.inst, id);
      } else if (out.inst === 'drumkit') {
        out.kit = await api.kitPads(i);
        out.instVals.volume = await api.kitGet(i, 'volume');
      }
    }
    const fx = await api.fxList(i);
    for (const d of fx) {
      const D = DEV_AFX[d.m];
      out.afx.push({ ...d, vals: await api.fxReadValues(i, D.quick.concat(D.mix ? [D.mix] : [])) });
    }
    return out;
  }

  async function after() {
    changed();
    await render();
  }

  async function render() {
    if (!alive) return;
    const my = ++token;
    root.dataset.track = String(cur);
    let data = null;
    let mods = [];
    try {
      data = cur >= 0 ? await gather(cur) : null;
      mods = cur >= 0 ? await dvcModList(ctx, cur) : [];
    } catch (e) {
      data = null;
    }
    if (my !== token || !alive) return;
    info = data;
    clearBadges();
    leds = [];
    meters = [];
    const keepScroll = chain.scrollLeft;
    chain.textContent = '';
    if (!info) {
      chain.appendChild(dvcEl('div', 'dvc-empty', cur >= 0 ? 'This track has no devices to show.' : 'Select a track to see its devices.'));
      return;
    }
    mods.forEach((m) => chain.append(modCard(m), arrow()));
    const midi = info.kind === 'midi';
    if (midi) {
      if (!info.mfx.length) {
        const add = dvcButton('dvc-add is-mfx', null, 'Add MIDI effect', addMfx);
        add.innerHTML = '+ MIDI<br>FX';
        add.dataset.drop = 'mfx';
        chain.append(add, arrow());
      }
      info.mfx.forEach((d) => {
        const el = mfxCard(d);
        if (el) chain.append(el, arrow());
      });
      chain.appendChild(instCard());
      if (info.inst === 'synth' && api.synthTarget() !== cur) api.setSynthTarget(cur).then((got) => bindSynthPages(got));
    }
    if (!midi && !info.afx.length) {
      const st = dvcEl('div', 'dvc-state');
      st.dataset.drop = 'afx';
      st.append(dvcEl('strong', '', info.name + ' has no effects'), dvcEl('div', '', 'Add one to shape the sound.'), dvcButton('dvc-btn', '+ Add audio effect', null, addAfx));
      chain.appendChild(st);
    } else {
      const link = (el) => chain.append(...(chain.childElementCount ? [arrow(), el] : [el]));
      info.afx.forEach((d) => link(afxCard(d)));
      const add = dvcButton('dvc-add', null, 'Add audio effect', addAfx);
      add.innerHTML = '+ AUDIO<br>FX';
      add.dataset.drop = 'afx';
      link(add);
    }
    chain.scrollLeft = keepScroll;
  }

  // MIDI effect activity lights.
  async function poll() {
    pollTimer = 0;
    if (!alive) return;
    if (leds.length && info && info.kind === 'midi' && root.isConnected && document.visibilityState !== 'hidden') {
      const list = await api.mfxList(cur).catch(() => []);
      leds.forEach((l) => {
        const d = list.find((x) => x.slot === l.slot);
        l.el.classList.toggle('is-on', !!d && d.active > 0);
      });
    }
    if (meters.length && dvcModHas(ctx, 'out') && root.isConnected) {
      for (const mt of meters) {
        const r = await dvcModCall(ctx, 'out', [cur, mt.slot]).catch(() => null);
        const v = r && Number.isFinite(r.value) ? r.value : 0;
        mt.el.style.width = Math.round(Math.min(1, Math.abs(v)) * 100) + '%';
      }
    }
    if (alive) pollTimer = setTimeout(poll, 250);
  }

  render();
  poll();

  return {
    el: root,
    destroy() {
      alive = false;
      token++;
      clearTimeout(pollTimer);
      clearTimeout(renderTimer);
      clearBadges();
      root.remove();
    },
    refresh() {
      const s = selTrack();
      if (track == null && s !== cur) cur = s;
      return render();
    },
    setTrack(t) {
      track = t;
      cur = t;
      return render();
    },
    setHeight(px) {
      if (Number.isFinite(px) && px > 0) root.style.height = Math.round(px) + 'px';
    },
  };
}
