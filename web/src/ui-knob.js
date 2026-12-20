// Rotary knob and typed-value field. The knob's value lives in the Rust engine: this file builds the DOM, sends
// pointer, wheel and key events to the engine (host.knobInput on `target`, a param id by default) and draws the dial
// Rust returns: a knob on a param from the Rust patches for it, any other from `read` (host.onPatches). The page side of the knob
// (crates/wasm/src/knob.rs) only says what a pointer event is. A knob bound to a param (paramId) is a modulation
// destination when Rust says so: ring, depth handle and menu come from mod-assign.js.
// onReset: one undo step back to the default (else the Rust engine resets the param);
// modAssign.onTypeValue (anchor) opens typed entry from a click on the readout or Enter on the dial.

import {
  PARAM_META,
  KNOB_TIME,
  KNOB_FLAG,
  KNOB_PRESS,
  KNOB_MOVE,
  KNOB_KEY,
  KNOB_GESTURE,
  isModDest,
  paramEditLabel,
  paramEditText,
  paramParseText,
  rustKnob,
  rustKnobKey,
  rustKnobView,
} from './web-audio.js';
import { uiAttr, uiPatchMap, uiText } from './ui-theme.js';

// Controls that show modulation, by destination param id: { el, setModulation(ring, color), setModHandle? }
export const MOD_KNOBS = new Map();
export function registerModKnob(id, inst) {
  const pid = Number(id);
  if (!MOD_KNOBS.has(pid)) MOD_KNOBS.set(pid, []);
  const list = MOD_KNOBS.get(pid);
  if (list.indexOf(inst) >= 0) return inst;
  list.push(inst);
  if (inst.el) {
    inst.el.dataset.paramId = String(pid);
    inst.el.classList.toggle('is-mod-dest', isModDest(pid));
  }
  return inst;
}

// One patch map per host for every knob on a param: Rust sends its track, pointer and readout when they change
const _knobPatchMaps = new WeakMap();
const _knobPatches = (host) => {
  if (!_knobPatchMaps.has(host)) _knobPatchMaps.set(host, uiPatchMap(host));
  return _knobPatchMaps.get(host);
};

const _knobFree = new FinalizationRegistry((h) => rustKnob('free', h));
const _knobSvg = 'http://www.w3.org/2000/svg';

export function createKnob(container, opts) {
  const options = opts || {};
  const host = options.host;
  const h = rustKnob('create', options.paramId ?? -1);
  const paramId = rustKnob('param', h);
  const target = options.target ?? paramId;
  const read = typeof options.read === 'function' ? options.read : () => host.getParam(paramId);
  let modColor = null;
  let modHandle = null;
  let handleEl = null;
  const accentColor = options.color || 'var(--s2-cyan)';
  const size = options.size || 46;

  const root = document.createElement('div');
  root.className = 'knob-widget' + (options.className ? ' ' + options.className : '');
  root.style.setProperty('--knob-accent', accentColor);
  _knobFree.register(root, h);

  const dialWrap = document.createElement('div');
  dialWrap.className = 'knob-dial';
  dialWrap.style.width = size + 'px';
  dialWrap.style.height = size + 'px';
  dialWrap.style.touchAction = 'none';
  dialWrap.setAttribute('role', 'slider');
  dialWrap.setAttribute('aria-label', options.label || 'Knob');
  dialWrap.setAttribute('aria-valuemin', String(rustKnob('min', h)));
  dialWrap.setAttribute('aria-valuemax', String(rustKnob('max', h)));
  dialWrap.tabIndex = 0;

  const svg = document.createElementNS(_knobSvg, 'svg');
  svg.setAttribute('viewBox', '0 0 60 60');
  svg.setAttribute('class', 'knob-svg');
  const part = (tag, cls, attrs) => {
    const el = document.createElementNS(_knobSvg, tag);
    el.setAttribute('class', cls);
    Object.entries(attrs || {}).forEach(([k, v]) => el.setAttribute(k, v));
    svg.appendChild(el);
    return el;
  };
  const trackBg = part('path', 'knob-track-bg');
  const trackVal = part('path', 'knob-track-val');
  trackVal.style.stroke = accentColor;
  const modOther = part('path', 'knob-mod-ring knob-mod-ring-other');
  const modRing = part('path', 'knob-mod-ring');
  part('circle', 'knob-cap', { cx: '30', cy: '30', r: '18' });
  const pointer = part('line', 'knob-pointer', { stroke: '#eefdff', 'stroke-width': '2.4', 'stroke-linecap': 'round' });
  dialWrap.appendChild(svg);
  let modDot = null;

  // The name is the control's menu button (mod-assign.js opens the menu on a tap) and, held, its drag handle
  const labelEl = document.createElement('div');
  labelEl.className = 'knob-label';
  labelEl.textContent = options.label || '';
  labelEl.tabIndex = 0;
  labelEl.setAttribute('role', 'button');
  labelEl.setAttribute('aria-haspopup', 'menu');
  labelEl.setAttribute('aria-label', `${options.label || 'Knob'}: menu`);

  const valEl = document.createElement('div');
  valEl.className = 'knob-value';

  if (options.label) root.appendChild(labelEl);
  root.appendChild(dialWrap);
  root.appendChild(valEl);

  if (container) container.appendChild(root);

  const shown = new Map();
  const show = (el, d) => {
    if (shown.get(el) === d) return;
    shown.set(el, d);
    el.setAttribute('d', d);
    el.style.display = d ? '' : 'none';
  };
  // The live dot moves every frame: on a canvas, so the page is not repainted for it
  let modDotCtx = null;
  let modDotColor = '';
  const drawDot = (d) => {
    if (!modDot) {
      if (!d) return;
      modDot = document.createElement('canvas');
      modDot.className = 'knob-mod-dot';
      modDot.width = modDot.height = rustKnob('dot_canvas');
      dialWrap.appendChild(modDot);
      modDotCtx = modDot.getContext('2d');
      modDotColor = getComputedStyle(modDot).color;
    }
    if (!modDotCtx) return;
    modDotCtx.clearRect(0, 0, modDot.width, modDot.height);
    if (!d) return;
    modDotCtx.fillStyle = modDotColor;
    modDotCtx.beginPath();
    modDotCtx.arc(d[0], d[1], d[2], 0, Math.PI * 2);
    modDotCtx.fill();
  };
  // Modulation moves only the rings and the dot: redrawing the readout too re-inserts its text node every frame,
  // which re-runs the rack's :has() rules over the whole page
  const drawMod = () => {
    const v = rustKnobView(h, read());
    show(modOther, v.other);
    show(modRing, v.ring);
    drawDot(v.dotPx);
    return v;
  };
  // Draws the value the Rust engine reported
  const render = () => {
    const v = drawMod();
    uiAttr(trackBg, 'd', v.bg);
    uiAttr(trackVal, 'd', v.track);
    ['x1', 'y1', 'x2', 'y2'].forEach((a, i) => uiAttr(pointer, a, v.pointer[i]));
    const value = read();
    uiText(valEl, typeof options.format === 'function' ? options.format(value) : v.text);
    uiAttr(dialWrap, 'aria-valuenow', value);
    return v;
  };
  // A knob that shows its param as Rust projects it draws from patches; the others draw what `read` gives
  const patched = paramId >= 0 && options.target == null && typeof options.read !== 'function' && typeof options.format !== 'function';
  if (patched) {
    _knobPatches(host)(paramId, root, (p) => {
      if (p.track !== undefined) {
        uiAttr(trackVal, 'd', p.track);
        ['x1', 'y1', 'x2', 'y2'].forEach((a, i) => uiAttr(pointer, a, p.ptr[i]));
      }
      if (p.text !== undefined) {
        uiText(valEl, p.text);
        uiAttr(dialWrap, 'aria-valuetext', p.text);
      }
    });
  }
  const send = (gesture, e, x, y) => host.knobInput(target, gesture, flags(e), x, y, e.timeStamp);

  let pressTimer = null;
  const assign = options.modAssign || null;
  const typed = () => !!assign && typeof assign.onTypeValue === 'function';
  const ownMenu = !!assign && typeof assign.onLongPress === 'function';
  // Its own menu, or the control menu mod-assign.js opens for any control that carries a param id
  const hasMenu = () => ownMenu || !!root.dataset.paramId;
  const clearPress = () => {
    if (pressTimer) {
      clearTimeout(pressTimer);
      pressTimer = null;
    }
  };
  const flags = (e) =>
    (e.shiftKey ? KNOB_FLAG.shift : 0) |
    (e.ctrlKey || e.metaKey || e.altKey ? KNOB_FLAG.reset : 0) |
    (e.pointerType === 'touch' ? KNOB_FLAG.touch : 0) |
    (e.pointerType === 'mouse' && e.button !== 0 ? KNOB_FLAG.secondary : 0) |
    (typed() ? KNOB_FLAG.typed : 0);

  // One undo step back to the default
  const resetToDefault = () => {
    if (typeof options.onReset === 'function') options.onReset();
    else if (paramId >= 0) host.resetParam(paramId);
  };

  dialWrap.addEventListener('pointerdown', (e) => {
    const press = rustKnob('press', h, flags(e), e.clientX, e.clientY, e.timeStamp);
    if (press === KNOB_PRESS.IGNORE) return;
    e.preventDefault();
    clearPress();
    if (press === KNOB_PRESS.RESET) {
      resetToDefault();
      return;
    }
    if (typeof options.onStart === 'function') options.onStart();
    send(KNOB_GESTURE.PRESS, e, e.clientX, e.clientY);
    // Held still, any pointer opens the menu; once it moves it drags instead
    if (hasMenu()) {
      const at = { bubbles: true, cancelable: true, clientX: e.clientX, clientY: e.clientY };
      pressTimer = setTimeout(() => {
        pressTimer = null;
        if (!rustKnob('hold', h)) return;
        host.knobInput(target, KNOB_GESTURE.RELEASE, 0, 0, 0, performance.now());
        dialWrap.classList.remove('is-dragging');
        if (typeof options.onEnd === 'function') options.onEnd();
        dialWrap.dispatchEvent(new MouseEvent('contextmenu', at));
      }, KNOB_TIME.HOLD_MS);
    }
    try {
      dialWrap.setPointerCapture(e.pointerId);
    } catch (_) {
      // Ignore if pointer capture unavailable in synthetic tests
    }
    dialWrap.classList.add('is-dragging');
  });

  dialWrap.addEventListener('pointermove', (e) => {
    const move = rustKnob('drag', h, flags(e), e.clientX, e.clientY);
    if (move === KNOB_MOVE.NONE) return;
    e.preventDefault();
    if (move === KNOB_MOVE.MOVED) clearPress();
    send(KNOB_GESTURE.DRAG, e, e.clientX, e.clientY);
  });

  const endDrag = (e) => {
    clearPress();
    if (!rustKnob('release', h)) return;
    send(KNOB_GESTURE.RELEASE, e, 0, 0);
    dialWrap.classList.remove('is-dragging');
    try {
      dialWrap.releasePointerCapture(e.pointerId);
    } catch (_) {
      // Ignore
    }
    if (typeof options.onEnd === 'function') options.onEnd();
  };

  dialWrap.addEventListener('pointerup', endDrag);
  dialWrap.addEventListener('pointercancel', endDrag);
  dialWrap.addEventListener('contextmenu', (e) => {
    if (!ownMenu) return;
    e.preventDefault();
    e.stopPropagation();
    assign.onLongPress(dialWrap);
  });
  // pointerdown already reset on the second press; the dblclick that follows only must not select text
  dialWrap.addEventListener('dblclick', (e) => e.preventDefault());

  if (typed()) {
    valEl.classList.add('is-typable');
    valEl.title = 'Type a value';
    valEl.addEventListener('click', () => assign.onTypeValue(valEl));
  }

  // A wheel or arrow-key step: the owner records it as an undo step (Rust history joins steps on one param)
  const stepped = () => {
    if (typeof options.onStep === 'function') options.onStep();
  };

  dialWrap.addEventListener('wheel', (e) => {
    e.preventDefault();
    stepped();
    send(KNOB_GESTURE.WHEEL, e, 0, e.deltaY);
  }, { passive: false });

  dialWrap.addEventListener('keydown', (e) => {
    const key = rustKnobKey(e.key, flags(e));
    if (key.code === KNOB_KEY.TYPE) {
      e.preventDefault();
      assign.onTypeValue(valEl);
    } else if (key.code === KNOB_KEY.STEP) {
      e.preventDefault();
      stepped();
      send(KNOB_GESTURE.KEY, e, key.dir, 0);
    }
  });

  render();

  const api = {
    el: root,
    // Draws the value the Rust engine reported last (a patched knob redraws from its patches)
    refresh: patched ? drawMod : render,
    // m: null, or { lo, hi, cur, active, neg, sel, olo, ohi } in knob fractions from the value
    setModulation(m, color) {
      const c = color || '';
      const r = m || {};
      const differs = rustKnob('set_mod', h, m ? 1 : 0, r.lo, r.hi, r.cur, r.active, r.neg, r.sel, r.olo, r.ohi);
      if (!differs && c === modColor) return;
      if (c !== modColor) {
        modColor = c;
        if (c) root.style.setProperty('--mod-color', c);
        else root.style.removeProperty('--mod-color');
      }
      const v = drawMod();
      root.classList.toggle('is-mod-off', v.off);
      root.classList.toggle('is-mod-neg', v.neg);
    },
    // Depth handle at the top left of the dial: null, or { own, off, label, value, text, rev }; rev re-places it
    setModHandle(hd) {
      const sig = hd ? `${hd.own}|${hd.off}|${hd.label}|${hd.value}|${hd.text}|${hd.rev}` : '';
      if (sig === (modHandle || '')) return;
      modHandle = sig;
      if (!hd) {
        if (handleEl) handleEl.hidden = true;
        return;
      }
      if (!handleEl) {
        handleEl = document.createElement('div');
        handleEl.className = 'knob-mod-handle';
        handleEl.setAttribute('role', 'slider');
        handleEl.setAttribute('aria-orientation', 'vertical');
        handleEl.setAttribute('aria-valuemin', '-100');
        handleEl.setAttribute('aria-valuemax', '100');
        handleEl.tabIndex = 0;
        root.classList.add('has-mod-handle');
        root.appendChild(handleEl);
      }
      handleEl.hidden = false;
      handleEl.style.left = dialWrap.offsetLeft + 'px';
      handleEl.style.top = dialWrap.offsetTop + 'px';
      handleEl.classList.toggle('is-other', !hd.own);
      handleEl.classList.toggle('is-off', !!hd.off);
      handleEl.setAttribute('aria-label', hd.label);
      handleEl.setAttribute('aria-valuenow', String(hd.value));
      handleEl.setAttribute('aria-valuetext', hd.text);
      handleEl.setAttribute('aria-disabled', hd.own ? 'false' : 'true');
    },
    dial: dialWrap,
  };
  if (paramId >= 0) registerModKnob(paramId, api);
  return api;
}

// Typed entry over `anchor`, starting from Rust's edit text of param `id` at `value`; Rust parses the text.
// Enter or leaving the field commits through onValue, Escape cancels.
export function openValueEditor(anchor, id, value, onValue) {
  if (!anchor || !PARAM_META[id]) return null;
  const back = document.activeElement;
  const r = anchor.getBoundingClientRect();
  const input = document.createElement('input');
  input.type = 'text';
  input.className = 's2-num-input knob-value-edit';
  input.inputMode = 'decimal';
  input.autocomplete = 'off';
  input.spellcheck = false;
  input.setAttribute('aria-label', paramEditLabel(id));
  input.value = paramEditText(id, value);
  input.style.setProperty('--edit-l', r.left + 'px');
  input.style.setProperty('--edit-t', r.top + 'px');
  input.style.setProperty('--edit-w', r.width + 'px');
  input.style.setProperty('--edit-h', r.height + 'px');
  document.body.appendChild(input);
  let done = false;
  const finish = (commit) => {
    if (done) return;
    done = true;
    const v = commit ? paramParseText(id, input.value) : null;
    const hadFocus = document.activeElement === input;
    input.remove();
    if (hadFocus && back && typeof back.focus === 'function') back.focus();
    if (v != null) onValue(v);
  };
  input.addEventListener('keydown', (e) => {
    e.stopPropagation();
    if (e.key === 'Enter') {
      e.preventDefault();
      finish(true);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      finish(false);
    }
  });
  input.addEventListener('blur', () => finish(true));
  input.focus();
  input.select();
  return input;
}
