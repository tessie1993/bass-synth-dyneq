// Device chain of the selected track: MIDI effects, instrument and audio effects as cards, signal flow left to right.
import { devApi, devMfxDef, devFieldText, devParamMeta, devAutoKind, devArpPresets, devNoteName, DEV_AFX, DEV_AFX_TITLES, DEV_INST_TITLE, DEV_KIND_ICON } from './daw-dev-api.js';
import { INST_SMP, INST_KIT } from './daw-inst.js';
import { openBrowser } from './ui-browser.js';
import { openSheet } from './ui-shell.js';
import { openInstSamplerSheet } from './ui-inst-sampler.js';
import { openInstDrumKitSheet } from './ui-inst-drumkit.js';
import { icMenu } from './ui-inst-common.js';
import { autoBadge } from './ui-arr-auto.js';
import { FXUI_MODULES, fxuiModuleIds } from './ui-fx.js';

const DVC_CSS = `
.dvc-root{position:relative;display:flex;flex-direction:column;min-height:0;height:100%;color:#dfeef5;font-size:12px}
.dvc-chain{flex:1 1 auto;min-height:0;display:flex;align-items:stretch;gap:0;overflow-x:auto;overflow-y:hidden;padding:6px;touch-action:pan-x;-webkit-overflow-scrolling:touch;scroll-snap-type:x proximity}
.dvc-empty{padding:16px 10px;color:var(--text-muted,#8a9ba8);font-size:13px;line-height:1.4}
.dvc-card{flex:0 0 auto;display:flex;flex-direction:column;min-width:172px;max-width:300px;border-radius:8px;border:1px solid #34434d;background:#192127;scroll-snap-align:start;overflow:hidden}
.dvc-card.is-off .dvc-body{opacity:.45}
.dvc-card.dvc-inst{min-width:208px;border-color:#4a5c68;background:#1b252c}
.dvc-head{display:flex;align-items:center;gap:2px;min-height:44px;border-bottom:1px solid #26323b;border-top:3px solid var(--dvc-color,#2ba6e1)}
.dvc-pow,.dvc-dup,.dvc-btn{min-width:40px;min-height:40px;padding:0 6px;box-sizing:border-box;border-radius:6px;border:1px solid transparent;background:transparent;color:#b9cbd6;font:inherit;font-size:14px;touch-action:manipulation}
.dvc-pow.is-active{color:var(--dvc-color,#2ba6e1)}
.dvc-title{flex:1 1 auto;min-width:0;min-height:40px;padding:0 4px;border:0;background:transparent;color:#eefdff;font:inherit;font-size:12px;font-weight:700;letter-spacing:.05em;text-align:left;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;touch-action:manipulation;user-select:none;-webkit-user-select:none;-webkit-touch-callout:none}
.dvc-title.is-held{background:#24404f;border-radius:6px}
.dvc-led{flex:0 0 8px;width:8px;height:8px;border-radius:50%;background:#2a363e;margin:0 4px}
.dvc-led.is-on{background:#75c240;box-shadow:0 0 6px #75c240}
.dvc-body{flex:1 1 auto;min-height:0;overflow-y:auto;display:flex;flex-wrap:wrap;align-content:flex-start;gap:4px;padding:6px}
.dvc-btn{border-color:#34434d;background:#1c252c;color:#dfeef5;font-size:12px;font-weight:700;letter-spacing:.04em}
.dvc-btn.is-wide{flex:1 1 100%}
.dvc-btn.is-active{background:#1e4257;border-color:var(--s2-cyan,#2ba6e1);color:#fff}
.dvc-note{flex:1 1 100%;color:var(--text-muted,#8a9ba8);font-size:11px;line-height:1.35;overflow:hidden;text-overflow:ellipsis}
.dvc-arrow{flex:0 0 18px;align-self:center;text-align:center;color:#4f6370;font-size:14px}
.dvc-add{flex:0 0 auto;align-self:stretch;min-width:56px;border-radius:8px;border:1px dashed #4a5c68;background:transparent;color:#b9cbd6;font:inherit;font-size:12px;font-weight:700;letter-spacing:.04em;touch-action:manipulation}
.dvc-add.is-mfx{min-width:48px}
.dvc-drop{flex:0 0 auto;display:flex;flex-direction:column;justify-content:center;gap:8px;min-width:208px;padding:12px;border-radius:8px;border:1px dashed #5b6f7c;color:#b9cbd6;font-size:13px;text-align:center}
.dvc-dial{position:relative;flex:0 0 76px;width:76px;min-height:58px;padding:4px 4px 3px;box-sizing:border-box;border-radius:6px;border:1px solid #2c3942;background:#141b20;touch-action:none;user-select:none;-webkit-user-select:none;outline:none}
.dvc-dial:focus-visible{border-color:var(--s2-cyan,#2ba6e1)}
.dvc-dial.is-drag{border-color:var(--dvc-color,#2ba6e1);background:#17242d}
.dvc-dial-lbl{font-size:11px;font-weight:700;letter-spacing:.03em;color:#9fb3bf;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.dvc-dial-bar{position:relative;height:6px;margin:6px 0 5px;border-radius:3px;background:#26323b;overflow:hidden}
.dvc-dial-fill{position:absolute;top:0;bottom:0;left:0;width:0;background:var(--dvc-color,#2ba6e1)}
.dvc-dial-val{font-size:12px;color:#eefdff;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.dvc-pads{flex:1 1 100%;display:grid;grid-template-columns:repeat(4,1fr);gap:3px}
.dvc-pad{min-height:40px;padding:2px;border-radius:5px;border:1px solid #2c3942;background:#141b20;color:#9fb3bf;font:inherit;font-size:11px;line-height:1.1;overflow:hidden;text-overflow:ellipsis;touch-action:manipulation;user-select:none;-webkit-user-select:none}
.dvc-pad.is-used{background:#1d2c35;color:#eefdff}
.dvc-pad.is-sel{border-color:var(--dvc-color,#e0a030);box-shadow:inset 0 0 0 1px var(--dvc-color,#e0a030)}
.dvc-row{flex:1 1 100%;display:flex;gap:4px;align-items:center}
.dvc-row .dvc-btn{flex:1 1 auto}
.dvc-ed{display:flex;flex-direction:column;gap:8px;color:#dfeef5;font-size:12px}
.dvc-ed-grid{display:flex;flex-wrap:wrap;gap:6px}
.dvc-ed-head{flex:1 1 100%;margin-top:4px;color:#9fb3bf;font-size:11px;font-weight:700;letter-spacing:.06em}
.dvc-ed-row{display:flex;flex-wrap:wrap;gap:6px;align-items:center}
.dvc-ed select{min-height:44px;flex:1 1 auto;min-width:0;border-radius:6px;border:1px solid #34434d;background:#10161b;color:#eefdff;font:inherit;font-size:13px}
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
  const lab = dvcEl('div', 'dvc-dial-lbl', label);
  const bar = dvcEl('div', 'dvc-dial-bar');
  const fill = dvcEl('div', 'dvc-dial-fill');
  bar.appendChild(fill);
  const val = dvcEl('div', 'dvc-dial-val');
  el.append(lab, bar, val);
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
    if (bipolar) {
      const z = toU(0);
      fill.style.left = Math.min(u, z) * 100 + '%';
      fill.style.width = Math.abs(u - z) * 100 + '%';
    } else {
      fill.style.left = '0';
      fill.style.width = u * 100 + '%';
    }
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
    badges.push(dvcBadge(el, { track: cur, dev, slot, param }));
  }

  // ---------- cards ----------
  function card({ cls, title, color, power, onPower, onTitle, onLong, onDup, led, label }) {
    const el = dvcEl('div', 'dvc-card ' + (cls || ''));
    el.setAttribute('role', 'listitem');
    el.style.setProperty('--dvc-color', color || '#2ba6e1');
    const head = dvcEl('div', 'dvc-head');
    if (onPower) {
      const pw = dvcButton('dvc-pow' + (power ? ' is-active' : ''), '⏻', (power ? 'Switch off ' : 'Switch on ') + title);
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
    dvcPress(t, { tap: onTitle, long: onLong });
    head.appendChild(t);
    if (led) {
      const l = dvcEl('span', 'dvc-led');
      l.setAttribute('aria-hidden', 'true');
      head.appendChild(l);
      leds.push({ el: l, slot: led.slot });
    }
    if (onDup) head.appendChild(dvcButton('dvc-dup', '⧉', 'Duplicate ' + title, onDup));
    const body = dvcEl('div', 'dvc-body');
    el.append(head, body);
    return { el, body };
  }

  const arrow = () => {
    const a = dvcEl('div', 'dvc-arrow', '›');
    a.setAttribute('aria-hidden', 'true');
    return a;
  };

  function deviceMenu(title, items) {
    icMenu(document.body, title, items);
  }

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
      onLong: () => mfxMenu(dev),
      onDup: () => mfxDuplicate(dev),
    });
    quickFields(def, dev.vals).forEach((f) => c.body.appendChild(mfxDial(dev.slot, f, dev.vals, (fl) => (fl.names || fl.sw ? later() : null))));
    return c.el;
  }

  async function mfxDuplicate(dev) {
    const s = await api.mfxCopy(cur, dev.slot, dev.slot + 1);
    if (s < 0) toast('The MIDI effect chain is full (8 devices).');
    changed();
    render();
  }

  function mfxMenu(dev) {
    const def = devMfxDef(dev.kind);
    const n = info ? info.mfx.length : 0;
    deviceMenu(def.name, [
      ['EDIT', 'dvc-m-edit', () => mfxEditor(dev)],
      ['SWAP…', 'dvc-m-swap', () => openBrowser(ctx, { category: 'mfx', target: { type: 'chain', track: cur, swap: { group: 'mfx', slot: dev.slot } } })],
      dev.slot > 0 ? ['MOVE LEFT', 'dvc-m-left', () => api.mfxMove(cur, dev.slot, dev.slot - 1).then(after)] : null,
      dev.slot < n - 1 ? ['MOVE RIGHT', 'dvc-m-right', () => api.mfxMove(cur, dev.slot, dev.slot + 1).then(after)] : null,
      ['DUPLICATE', 'dvc-m-dup', () => mfxDuplicate(dev)],
      ['SAVE PRESET', 'dvc-m-save', () => mfxSave(dev)],
      ['DELETE', 'dvc-m-del', () => api.mfxRemove(cur, dev.slot).then(after), true],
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
      onLong: () => afxMenu(dev),
    });
    const g = (id) => dev.vals[id];
    const ids = d.quick.concat(d.mix ? [d.mix] : []);
    ids.forEach((id) => {
      const spec = dvcFxSpec(dev.m, id);
      if (spec.show && !spec.show(g)) return;
      c.body.appendChild(afxDial(dev.m, spec, dev.vals, (s) => (s.names ? later() : null)));
    });
    return c.el;
  }

  function afxMenu(dev) {
    const title = DEV_AFX_TITLES[dev.m];
    const list = info ? info.afx : [];
    const k = list.findIndex((x) => x.m === dev.m);
    deviceMenu(title, [
      ['EDIT', 'dvc-m-edit', () => afxEditor(dev)],
      ['SWAP…', 'dvc-m-swap', () => openBrowser(ctx, { category: 'afx', target: { type: 'chain', track: cur, swap: { group: 'afx', m: dev.m } } })],
      k > 0 ? ['MOVE LEFT', 'dvc-m-left', () => api.fxMove(cur, dev.m, -1).then(after)] : null,
      k >= 0 && k < list.length - 1 ? ['MOVE RIGHT', 'dvc-m-right', () => api.fxMove(cur, dev.m, 1).then(after)] : null,
      ['SAVE PRESET', 'dvc-m-save', () => afxSave(dev)],
      ['DELETE', 'dvc-m-del', () => api.fxRemove(cur, dev.m).then(after), true],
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

  async function openSynth() {
    const got = await api.setSynthTarget(cur);
    if (got !== cur && cur !== 0) toast('The synth pages cannot reach this track yet: they edit the main synth.');
    const name = info ? info.name : 'this track';
    let r = null;
    if (ctx.openSynth) r = await ctx.openSynth(cur, { name, target: got });
    else {
      const app = typeof window !== 'undefined' ? window.__BASS_SYNTH_APP__ : null;
      if (app && app.synthUi && app.synthUi.setSubTab) app.synthUi.setSubTab('osc');
      if (got === cur) toast('The synth pages edit ' + name + '.');
    }
    bindSynthPages(got);
    return r;
  }

  function instMenu(type) {
    const items = [
      type !== 'none' ? ['EDIT', 'dvc-m-edit', () => (type === 'synth' ? openSynth() : openInstEditor())] : null,
      ['SWAP…', 'dvc-m-swap', () => openBrowser(ctx, { category: type === 'drumkit' ? 'drums' : type === 'synth' ? 'sounds' : 'instruments', target: { type: 'track', track: cur } })],
      ['OTHER INSTRUMENT…', 'dvc-m-inst', () => openBrowser(ctx, { category: 'instruments', target: { type: 'track', track: cur } })],
      type === 'synth' ? ['SAVE SOUND', 'dvc-m-save', () => saveSound()] : null,
      type === 'drumkit' ? ['SAVE KIT', 'dvc-m-save', () => saveKit()] : null,
      type !== 'none' && cur !== 0 ? ['DELETE', 'dvc-m-del', () => api.setInstrument(cur, 'none').then(after), true] : null,
    ];
    deviceMenu(DEV_INST_TITLE[type] || 'INSTRUMENT', items);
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
      const el = dvcEl('div', 'dvc-drop');
      el.setAttribute('role', 'listitem');
      el.dataset.drop = 'instrument';
      el.appendChild(dvcEl('div', '', 'Drop an instrument here'));
      el.appendChild(dvcButton('dvc-btn', 'BROWSE INSTRUMENTS', 'Open the browser on instruments', () => openBrowser(ctx, { category: 'instruments', target: { type: 'track', track: cur } })));
      return el;
    }
    const title = (DEV_KIND_ICON[type] ? DEV_KIND_ICON[type] + ' ' : '') + DEV_INST_TITLE[type] + (type === 'synth' && cur === 0 ? ' · MAIN' : '');
    const c = card({
      cls: 'dvc-inst',
      title,
      color,
      onTitle: () => (type === 'synth' ? openSynth() : openInstEditor()),
      onLong: () => instMenu(type),
    });
    const q = info.instVals || {};
    if (type === 'synth') {
      DVC_SYNTH_QUICK.forEach((id) => {
        const meta = devParamMeta(id);
        const d = dvcDial({
          label: String(meta.name || 'P' + id).toUpperCase().replace(/^FILTER 1 /, 'F1 '),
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
        c.body.appendChild(d);
      });
      const row = dvcEl('div', 'dvc-row');
      const nm = dvcEl('span', 'dvc-note', synthPresetName(ctx, cur) || 'SOUND');
      const step = async (dir) => {
        const got = await stepSynthPreset(ctx, cur, dir);
        if (got) {
          nm.textContent = got;
          later();
        }
      };
      row.append(dvcButton('dvc-btn', '‹', 'Previous sound', () => step(-1)), nm, dvcButton('dvc-btn', '›', 'Next sound', () => step(1)));
      c.body.insertBefore(row, c.body.firstChild);
      c.body.appendChild(dvcButton('dvc-btn is-wide', 'EDIT SYNTH', 'Open the synth pages for this track', () => openSynth()));
    } else if (type === 'sampler') {
      c.body.appendChild(dvcEl('div', 'dvc-note', info.sampleName || 'No sample: EDIT or drop a sample here.'));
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
        c.body.appendChild(d);
      });
      c.body.appendChild(dvcButton('dvc-btn is-wide', 'EDIT SAMPLER', 'Open the sampler editor', () => openInstEditor()));
    } else if (type === 'drumkit') {
      kitBody(c.body, color);
    } else if (type === 'poly' || type === 'simple') {
      if (type === 'simple') c.body.appendChild(dvcEl('div', 'dvc-note', api.simpleSampleName(cur) || 'No sample: drop a sample here.'));
      (info.scFields || []).filter((f) => DVC_SC_QUICK[type].includes(f.id)).forEach((f) => c.body.appendChild(scinstDial(type, f, q, color)));
      c.body.appendChild(dvcButton('dvc-btn is-wide', 'EDIT ' + DEV_INST_TITLE[type], 'Open the full editor', () => scinstEditor(type)));
    }
    return c.el;
  }

  function kitBody(body, color) {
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
    const foot = dvcEl('div', 'dvc-row');
    const dup = dvcButton('dvc-btn', 'DUP PAD', 'Duplicate the selected pad onto the next empty pad', async () => {
      const to = await api.padDuplicate(cur, sel);
      if (to < 0) return toast(names.has(sel) ? 'Every pad is in use.' : 'The selected pad is empty.');
      toast('Pad ' + devNoteName(sel) + ' copied to ' + devNoteName(to) + '.');
      changed();
      render();
    });
    foot.append(dup, dvcButton('dvc-btn', 'EDIT KIT', 'Open the drum kit editor', () => openInstEditor({ page: 'pads' })));
    function paint() {
      lbl.textContent = 'PADS ' + devNoteName(bank * 16) + '–' + devNoteName(bank * 16 + 15);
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
      label: 'KIT VOLUME',
      min: sp.min,
      max: sp.max,
      def: sp.def,
      fmt: (x) => (x <= -69.9 ? '−∞ dB' : x.toFixed(1) + ' dB'),
      value: info.instVals ? info.instVals.volume : sp.def,
      color,
      onSet: (x) => api.kitSet(cur, 'volume', x),
    });
    badge(vol, 3, 0, sp.id);
    body.append(head, grid, foot, vol);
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
    try {
      data = cur >= 0 ? await gather(cur) : null;
    } catch (e) {
      data = null;
    }
    if (my !== token || !alive) return;
    info = data;
    clearBadges();
    leds = [];
    const keepScroll = chain.scrollLeft;
    chain.textContent = '';
    if (!info) {
      chain.appendChild(dvcEl('div', 'dvc-empty', cur >= 0 ? 'This track has no devices to show.' : 'Select a track to see its devices.'));
      return;
    }
    const midi = info.kind === 'midi';
    if (midi) {
      info.mfx.forEach((d) => {
        const el = mfxCard(d);
        if (el) chain.append(el, arrow());
      });
      const addM = dvcButton('dvc-add is-mfx', info.mfx.length ? '+' : '+ MIDI FX', 'Add a MIDI effect', () => openBrowser(ctx, { category: 'mfx', target: { type: 'chain', track: cur } }));
      chain.append(addM, arrow(), instCard());
      if (info.afx.length) chain.appendChild(arrow());
      if (info.inst === 'synth' && api.synthTarget() !== cur) api.setSynthTarget(cur).then((got) => bindSynthPages(got));
    }
    info.afx.forEach((d, k) => {
      chain.appendChild(afxCard(d));
      if (k < info.afx.length - 1) chain.appendChild(arrow());
    });
    chain.appendChild(dvcButton('dvc-add', '+ AUDIO FX', 'Add an audio effect', () => openBrowser(ctx, { category: 'afx', target: { type: 'chain', track: cur } })));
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
