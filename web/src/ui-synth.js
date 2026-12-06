// the reference synth-Inspired Bass Synthesizer UI (OSC A/B/C, Sub, Noise, Dual Filters, Mixer, Arp + Clip,
// Macros 1-8, ENV 1-4, LFO 1-10, 64-Slot Mod Matrix with drag-and-drop routing, reorderable FX Rack)

import { mountArrange } from './ui-arrange.js';
import { createDawLibrary } from './daw-library.js';
import { createContentLibrary, openContentBrowser, contentNoteName } from './content-packs.js';
import {
  PARAM_ID,
  PARAM_META,
  MIX_PARAM,
  WT_BANK_NAMES,
  SAMPLE_BANK_NAMES,
  OSC_MODE_NAMES,
  SAMPLE_LOOP_NAMES,
  WARP_MODE_NAMES,
  UNISON_STACK_NAMES,
  OSC_ROUTE_NAMES,
  SUB_SHAPE_NAMES,
  NOISE_TYPE_NAMES,
  FILTER_TYPE_NAMES,
  STEAL_PRIORITY_NAMES,
  DIST_TYPE_NAMES,
  MOD_SOURCE_NAMES,
  MOD_SOURCE_COLORS,
  MOD_SLOT_COUNT,
  MOD_SOURCE_ORDER,
  matrixOutputParam,
  matrixAuxCurveParam,
  NUM_ENVS,
  NUM_LFOS,
  NUM_MACROS,
  CLIP_STEPS,
  CLIP_PATTERN_INDEX,
  FX_MODULE_NAMES,
  FX_SPLIT_NAMES,
  ARP_MODE_NAMES,
  ARP_RATE_NAMES,
  envSourceId,
  lfoSourceId,
  macroSourceId,
  macroParam,
  clipParam,
  MOD_DEST_IDS,
  modDestName,
  isModDest,
  oscParam,
  envParam,
  lfoParam,
  matrixParam,
  freqToNorm,
  normToFreq,
  createKnob,
} from './params.js';
import { encodeWav, encodeMidiClip } from './audio-engine.js';
import { mountLfoPanel } from './ui-lfo.js';
import { mountSeqUi } from './ui-seq.js';
import { mountLibrary } from './ui-library.js';
import { buildFilterPanel, buildMixPage, buildMatrixPage } from './ui-pages.js';
import { mountFxRack } from './ui-fx.js';

export function mountSynthUi(container, engine) {
  if (!container) throw new Error('mountSynthUi requires a container element');

  const root = document.createElement('div');
  root.className = 'synth-rack';
  root.dataset.subtab = 'osc';
  container.innerHTML = '';
  container.appendChild(root);

  const paramControls = new Map(); // paramId -> Array<() => void> sync callbacks
  const content = createContentLibrary(engine);
  window.__BASS_SYNTH_CONTENT__ = content;
  const knobRegistry = new Map(); // paramId -> knob instances for mod rings
  const switchRegistry = [];

  function markModDest(el, idOrFn) {
    const getId = typeof idOrFn === 'function' ? idOrFn : () => idOrFn;
    const apply = () => {
      const id = String(getId());
      if (el.dataset.paramId === id) return;
      el.dataset.paramId = id;
      el.classList.toggle('is-mod-dest', isModDest(Number(id)));
    };
    apply();
    if (!isModDest(getId()) && typeof idOrFn !== 'function') return el;
    el.classList.add('s2-mod-switch');
    switchRegistry.push({ el, getId, apply });
    el.addEventListener('contextmenu', (e) => {
      const id = getId();
      if (!isModDest(id)) return;
      e.preventDefault();
      openKnobMenu(id, el);
    });
    return el;
  }

  function registerModKnob(id, k) {
    if (!knobRegistry.has(id)) knobRegistry.set(id, []);
    knobRegistry.get(id).push(k);
    k.el.dataset.paramId = String(id);
    if (isModDest(id)) k.el.classList.add('is-mod-dest');
    k.el.addEventListener('contextmenu', (e) => {
      e.preventDefault();
      openKnobMenu(id, k.el);
    });
    return k;
  }

  const telEnv = (t, e) => {
    if (!t) return 0;
    if (e < 3) return t.length >= 800 ? t[797 + e] : 0;
    return t.length >= 825 ? t[824] : 0;
  };
  const telLfoX = (t, l) => {
    if (!t) return NaN;
    if (l < 4) return t.length >= 797 ? t[789 + l] : NaN;
    return t.length >= 824 ? t[812 + (l - 4)] : NaN;
  };
  const telLfoY = (t, l) => {
    if (!t) return NaN;
    if (l < 4) return t.length >= 797 ? t[793 + l] : NaN;
    return t.length >= 824 ? t[818 + (l - 4)] : NaN;
  };

  function registerSync(id, fn) {
    if (!paramControls.has(id)) paramControls.set(id, []);
    paramControls.get(id).push(fn);
  }

  function makeSelect(id, optionsList, extraClass) {
    const sel = document.createElement('select');
    sel.className = 's2-select' + (extraClass ? ' ' + extraClass : '');
    for (let i = 0; i < optionsList.length; i++) {
      const opt = document.createElement('option');
      opt.value = String(i);
      opt.textContent = optionsList[i];
      sel.appendChild(opt);
    }
    sel.addEventListener('change', () => {
      engine.setParam(id, Number(sel.value), true);
    });
    const sync = () => {
      sel.value = String(Math.round(engine.getParam(id)));
    };
    registerSync(id, sync);
    sync();
    markModDest(sel, id);
    return sel;
  }

  function makeToggle(id, label, accentClass) {
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 's2-toggle' + (accentClass ? ' ' + accentClass : '');
    btn.textContent = label;
    btn.addEventListener('click', () => {
      const cur = engine.getParam(id) >= 0.5 ? 1 : 0;
      engine.setParam(id, cur ? 0 : 1, true);
    });
    const sync = () => {
      const on = engine.getParam(id) >= 0.5;
      btn.classList.toggle('is-active', on);
      btn.setAttribute('aria-pressed', on ? 'true' : 'false');
    };
    registerSync(id, sync);
    sync();
    markModDest(btn, id);
    return btn;
  }

  function makeLedButton(id, title) {
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 's2-led-btn';
    btn.title = title || 'Toggle';
    btn.setAttribute('aria-label', title || 'Toggle');
    btn.addEventListener('click', () => {
      const cur = engine.getParam(id) >= 0.5 ? 1 : 0;
      engine.setParam(id, cur ? 0 : 1, true);
    });
    const sync = () => {
      const on = engine.getParam(id) >= 0.5;
      btn.classList.toggle('is-on', on);
      btn.setAttribute('aria-pressed', on ? 'true' : 'false');
    };
    registerSync(id, sync);
    sync();
    markModDest(btn, id);
    return btn;
  }

  function makeStepper(id, min, max, prefix) {
    const wrap = document.createElement('div');
    wrap.className = 's2-stepper';
    const dec = document.createElement('button');
    dec.type = 'button';
    dec.className = 's2-step-btn';
    dec.textContent = '-';
    const valEl = document.createElement('span');
    valEl.className = 's2-step-val';
    const inc = document.createElement('button');
    inc.type = 'button';
    inc.className = 's2-step-btn';
    inc.textContent = '+';

    dec.addEventListener('click', () => {
      const cur = Math.round(engine.getParam(id));
      engine.setParam(id, Math.max(min, cur - 1), true);
    });
    inc.addEventListener('click', () => {
      const cur = Math.round(engine.getParam(id));
      engine.setParam(id, Math.min(max, cur + 1), true);
    });
    const sync = () => {
      const v = Math.round(engine.getParam(id));
      valEl.textContent = (prefix ? prefix + ' ' : '') + v;
    };
    registerSync(id, sync);
    sync();

    wrap.appendChild(dec);
    wrap.appendChild(valEl);
    wrap.appendChild(inc);
    markModDest(wrap, id);
    return wrap;
  }

  // --- Modulation routing: hold a source and drag it onto a control; routings are edited in popovers ---
  function findSlot(src, destId) {
    for (let s = 0; s < MOD_SLOT_COUNT; s++) {
      if (
        Math.round(engine.getParam(matrixParam(s, 0))) === src &&
        Math.round(engine.getParam(matrixParam(s, 1))) === destId
      ) {
        return s;
      }
    }
    return -1;
  }

  // A row with only a source or only a destination is still being edited, not free
  function findFreeSlot() {
    for (let s = 0; s < MOD_SLOT_COUNT; s++) {
      if (
        Math.round(engine.getParam(matrixParam(s, 0))) === 0 &&
        Math.round(engine.getParam(matrixParam(s, 1))) === 0
      ) {
        return s;
      }
    }
    return -1;
  }

  function clearSlot(s) {
    engine.setParam(matrixParam(s, 2), 0, false);
    engine.setParam(matrixParam(s, 0), 0, false);
    engine.setParam(matrixParam(s, 1), 0, false);
    engine.setParam(matrixParam(s, 3), 0, false);
    engine.setParam(matrixParam(s, 4), 0, false);
    engine.setParam(matrixParam(s, 5), 0, false);
    engine.setParam(matrixParam(s, 6), 0, false);
    engine.setParam(matrixParam(s, 7), 0, false);
    engine.setParam(matrixOutputParam(s), 1, false);
    engine.setParam(matrixAuxCurveParam(s), 0, false);
  }

  function getMapDepth(src, destId) {
    const s = findSlot(src, destId);
    return s < 0 ? 0 : engine.getParam(matrixParam(s, 2));
  }

  function setMapDepth(src, destId, depth) {
    let s = findSlot(src, destId);
    if (Math.abs(depth) < 0.01) {
      if (s >= 0) clearSlot(s);
      return true;
    }
    if (s < 0) {
      s = findFreeSlot();
      if (s < 0) {
        showMapToast(`All ${MOD_SLOT_COUNT} matrix slots are in use`);
        return false;
      }
      clearSlot(s);
      engine.setParam(matrixParam(s, 0), src, false);
      engine.setParam(matrixParam(s, 1), destId, false);
    }
    engine.setParam(matrixParam(s, 2), depth, false);
    return true;
  }

  // New routings start at 50 %; centred controls get a bipolar routing, others unipolar
  function routeSource(src, destId) {
    const had = findSlot(src, destId) >= 0;
    engine.pushUndo();
    const cur = getMapDepth(src, destId);
    if (!setMapDepth(src, destId, Math.abs(cur) > 0.01 ? cur : 0.5)) return false;
    const meta = PARAM_META[destId];
    if (!had && meta && meta.min < 0 && meta.max > 0) engine.setParam(matrixParam(findSlot(src, destId), 3), 1, false);
    return true;
  }

  function routedSlots(test) {
    const out = [];
    for (let s = 0; s < MOD_SLOT_COUNT; s++) {
      const src = Math.round(engine.getParam(matrixParam(s, 0)));
      const dst = Math.round(engine.getParam(matrixParam(s, 1)));
      if (src && dst && test(src, dst)) out.push(s);
    }
    return out;
  }

  const sourceBadges = [];
  function syncSourceBadges() {
    const counts = {};
    for (let sl = 0; sl < MOD_SLOT_COUNT; sl++) {
      const src = Math.round(engine.getParam(matrixParam(sl, 0)));
      if (src && Math.round(engine.getParam(matrixParam(sl, 1)))) counts[src] = (counts[src] || 0) + 1;
    }
    for (let i = 0; i < sourceBadges.length; i++) {
      const n = counts[sourceBadges[i].src] || 0;
      if (n) sourceBadges[i].el.dataset.count = String(n);
      else delete sourceBadges[i].el.dataset.count;
    }
  }

  function dropTargetAt(x, y) {
    for (let i = 0; i < switchRegistry.length; i++) switchRegistry[i].apply();
    const el = document.elementFromPoint(x, y);
    return el && el.closest ? el.closest('.knob-widget.is-mod-dest, .s2-mod-switch.is-mod-dest') : null;
  }

  function navTabAt(x, y) {
    const el = document.elementFromPoint(x, y);
    return el && el.closest ? el.closest('.app-nav .synth-subtab-btn, .app-nav .nav-group-btn') : null;
  }

  // Visible band between the pinned nav bar and the docked keyboard
  function viewBand() {
    let top = 0;
    let bottom = window.innerHeight;
    const navs = document.querySelectorAll('.app-nav, .app-nav .synth-subtabs');
    for (let i = 0; i < navs.length; i++) {
      const r = navs[i].getBoundingClientRect();
      if (r.height && r.bottom > top && r.top < bottom / 4 && r.bottom < bottom / 2) top = r.bottom;
    }
    const docks = document.querySelectorAll('.keyboard-dock, .nav-groups');
    for (let i = 0; i < docks.length; i++) {
      const cs = getComputedStyle(docks[i]);
      if (cs.display === 'none' || (cs.position !== 'fixed' && cs.position !== 'sticky')) continue;
      const r = docks[i].getBoundingClientRect();
      if (r.height && r.top > bottom / 2 && r.top < bottom) bottom = r.top;
    }
    return { top, bottom };
  }

  function scrollerAt(x, y) {
    let el = document.elementFromPoint(x, y);
    while (el && el !== document.body && el !== document.documentElement) {
      if (el.scrollHeight > el.clientHeight + 1) {
        const oy = getComputedStyle(el).overflowY;
        if (oy === 'auto' || oy === 'scroll') return el;
      }
      el = el.parentElement;
    }
    return document.scrollingElement || document.documentElement;
  }

  const HOLD_MS = 350;
  let srcDrag = null;
  let suppressClickEl = null;
  let lastTouchDown = 0;

  function startSourceDrag(d) {
    d.picked = true;
    d.px = d.x;
    d.py = d.y;
    suppressClickEl = d.el;
    try {
      if (navigator.vibrate) navigator.vibrate(10);
    } catch (_) {}
    closeKnobMenu();
    const g = document.createElement('div');
    g.className = 's2-drag-ghost';
    g.textContent = MOD_SOURCE_NAMES[d.src];
    g.style.setProperty('--chip-color', MOD_SOURCE_COLORS[d.src]);
    document.body.appendChild(g);
    d.ghost = g;
    d.el.classList.add('is-drag-origin');
    root.style.setProperty('--drag-color', MOD_SOURCE_COLORS[d.src]);
    root.classList.add('is-dragging-source');
    document.body.classList.add('s2-dragging-mod');
    moveSourceDrag(d);
    d.raf = requestAnimationFrame(autoScrollTick);
  }

  function moveSourceDrag(d) {
    d.ghost.style.left = d.x + 'px';
    d.ghost.style.top = d.y + 'px';
    const t = dropTargetAt(d.x, d.y);
    if (t !== d.hover) {
      if (d.hover) d.hover.classList.remove('is-drop-target');
      d.hover = t;
      if (t) t.classList.add('is-drop-target');
      d.ghost.classList.toggle('is-over', !!t);
    }
    const tab = navTabAt(d.x, d.y);
    if (tab !== d.tab) {
      if (d.tab) d.tab.classList.remove('is-drag-hover');
      clearTimeout(d.tabTimer);
      d.tab = tab;
      if (tab && !tab.classList.contains('is-active')) {
        tab.classList.add('is-drag-hover');
        d.tabTimer = setTimeout(() => {
          if (srcDrag !== d || d.tab !== tab) return;
          tab.classList.remove('is-drag-hover');
          tab.click();
        }, 400);
      }
    }
  }

  function autoScrollTick() {
    const d = srcDrag;
    if (!d || !d.picked) return;
    const band = viewBand();
    const zone = 56;
    let v = 0;
    if (navTabAt(d.x, d.y)) v = 0;
    else if (d.y >= band.top && d.y < band.top + zone) v = -Math.ceil((band.top + zone - d.y) / 4);
    else if (d.y > band.bottom - zone && d.y < band.bottom + 40) v = Math.ceil((d.y - band.bottom + zone) / 4);
    if (v) {
      const sc = scrollerAt(d.x, (band.top + band.bottom) / 2);
      sc.scrollTop += Math.max(-16, Math.min(16, v));
      moveSourceDrag(d);
    }
    d.raf = requestAnimationFrame(autoScrollTick);
  }

  function endSourceDrag(drop) {
    const d = srcDrag;
    srcDrag = null;
    if (!d) return;
    clearTimeout(d.timer);
    clearTimeout(d.tabTimer);
    cancelAnimationFrame(d.raf);
    if (d.ghost) d.ghost.remove();
    if (d.hover) d.hover.classList.remove('is-drop-target');
    if (d.tab) d.tab.classList.remove('is-drag-hover');
    d.el.classList.remove('is-drag-origin');
    root.classList.remove('is-dragging-source');
    document.body.classList.remove('s2-dragging-mod');
    if (!drop || !d.picked) return;
    if (!d.moved) {
      openSourceMenu(d.src, d.el);
      return;
    }
    const t = dropTargetAt(d.x, d.y);
    const destId = t ? Number(t.dataset.paramId) : 0;
    if (destId && routeSource(d.src, destId)) {
      openKnobMenu(destId, t.querySelector('.knob-dial, .s2-hfader-track, .pg-vfader-track') || t, findSlot(d.src, destId));
    }
  }

  document.addEventListener('pointermove', (e) => {
    const d = srcDrag;
    if (!d || e.pointerId !== d.id) return;
    d.x = e.clientX;
    d.y = e.clientY;
    if (!d.picked) {
      const dist = Math.hypot(d.x - d.x0, d.y - d.y0);
      if (d.type === 'touch') {
        if (dist > 10) endSourceDrag(false);
      } else if (dist > 6) {
        clearTimeout(d.timer);
        startSourceDrag(d);
        d.moved = true;
      }
      return;
    }
    if (!d.moved && Math.hypot(d.x - d.px, d.y - d.py) > 10) d.moved = true;
    e.preventDefault();
    moveSourceDrag(d);
  });
  document.addEventListener('pointerup', (e) => {
    if (srcDrag && e.pointerId === srcDrag.id) endSourceDrag(true);
  });
  document.addEventListener('pointercancel', (e) => {
    if (srcDrag && e.pointerId === srcDrag.id) endSourceDrag(false);
  });
  // Once a source is picked up the finger drags it instead of scrolling the page
  document.addEventListener(
    'touchmove',
    (e) => {
      if (srcDrag && srcDrag.picked && e.cancelable) e.preventDefault();
    },
    { passive: false }
  );

  // Sources: a short tap keeps the element's own action; hold to pick up and drag onto a control,
  // or hold and let go (right-click with a mouse) for the source window
  function bindLongPress(el, src) {
    el.addEventListener('pointerdown', (e) => {
      if (e.pointerType === 'mouse' && e.button !== 0) return;
      if (srcDrag) endSourceDrag(false);
      suppressClickEl = null;
      if (e.pointerType === 'touch') lastTouchDown = performance.now();
      const d = { el, src, id: e.pointerId, type: e.pointerType, x0: e.clientX, y0: e.clientY, x: e.clientX, y: e.clientY, picked: false, moved: false };
      d.timer = setTimeout(() => {
        if (srcDrag === d && !d.picked) startSourceDrag(d);
      }, HOLD_MS);
      srcDrag = d;
    });
    el.addEventListener('contextmenu', (e) => {
      e.preventDefault();
      if (e.pointerType === 'touch' || performance.now() - lastTouchDown < 1500) return;
      if (srcDrag) endSourceDrag(false);
      openSourceMenu(src, el);
    });
    el.addEventListener(
      'click',
      (e) => {
        if (suppressClickEl === el) {
          suppressClickEl = null;
          e.stopImmediatePropagation();
          e.preventDefault();
        }
      },
      true
    );
    el.addEventListener('dragstart', (e) => e.preventDefault());
    el.classList.add('s2-mod-source');
    el.title = `${MOD_SOURCE_NAMES[src]}: hold and drag onto a knob; hold and release for its routings`;
    sourceBadges.push({ src, el });
  }

  // Oscillator module menu: Lock / Init / Copy / Copy (w/mods) / Paste
  let oscClipboard = null;
  function oscInitValues(o) {
    const vals = [];
    for (let k = 0; k < 20; k++) {
      const m = PARAM_META[oscParam(0, k)];
      vals.push(k === 0 ? engine.getParam(oscParam(o, 0)) : m ? m.default : 0);
    }
    return vals;
  }
  function oscMods(o) {
    const mods = [];
    for (let s = 0; s < MOD_SLOT_COUNT; s++) {
      const dest = Math.round(engine.getParam(matrixParam(s, 1)));
      if (dest >= oscParam(o, 0) && dest <= oscParam(o, 19)) {
        const row = [];
        for (let k = 0; k < 7; k++) row.push(engine.getParam(matrixParam(s, k)));
        row[1] = dest - oscParam(o, 0);
        mods.push({ slot: s, row });
      }
    }
    return mods;
  }
  function openOscMenu(o, anchor) {
    closeKnobMenu();
    const menu = document.createElement('div');
    menu.className = 's2-knob-menu';
    const t = document.createElement('div');
    t.className = 's2-knob-menu-title';
    t.textContent = ['OSC A', 'OSC B', 'OSC C'][o];
    menu.appendChild(t);
    const locked = engine.isLocked(oscParam(o, 1));
    const item = (label, fn, disabled) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 's2-toggle s2-menu-item';
      b.textContent = label;
      b.disabled = !!disabled;
      b.addEventListener('click', () => {
        fn();
        closeKnobMenu();
      });
      menu.appendChild(b);
    };
    item(locked ? 'Unlock Module' : 'Lock Module', () => {
      for (let k = 0; k < 20; k++) {
        if (engine.isLocked(oscParam(o, k)) === locked) engine.toggleLock(oscParam(o, k));
      }
    });
    item('Init Module', () => {
      engine.pushUndo();
      const vals = oscInitValues(o);
      for (let k = 1; k < 20; k++) engine.setParam(oscParam(o, k), vals[k], false);
      engine.setParam(PARAM_ID.OSC_STACK_BASE + o, 0, false);
      oscMods(o).forEach((m) => clearSlot(m.slot));
      syncAll();
    });
    const copy = (withMods) => {
      const vals = [];
      for (let k = 0; k < 20; k++) vals.push(engine.getParam(oscParam(o, k)));
      oscClipboard = { vals, mods: withMods ? oscMods(o).map((m) => m.row) : [] };
    };
    item('Copy', () => copy(false));
    item('Copy (w/mods)', () => copy(true));
    item('Paste', () => {
      engine.pushUndo();
      for (let k = 1; k < 20; k++) engine.setParam(oscParam(o, k), oscClipboard.vals[k], false);
      oscClipboard.mods.forEach((row) => {
        const s = findFreeSlot();
        if (s < 0) return;
        clearSlot(s);
        engine.setParam(matrixParam(s, 0), row[0], false);
        engine.setParam(matrixParam(s, 1), oscParam(o, 0) + row[1], false);
        for (let k = 2; k < 7; k++) engine.setParam(matrixParam(s, k), row[k], false);
      });
      syncAll();
    }, !oscClipboard);
    document.body.appendChild(menu);
    const r = anchor.getBoundingClientRect();
    menu.style.left = Math.max(6, Math.min(window.innerWidth - menu.offsetWidth - 6, r.left)) + 'px';
    menu.style.top = r.bottom + 6 + 'px';
    knobMenu = menu;
  }

  let knobMenu = null;
  function closeKnobMenu() {
    if (knobMenu) {
      knobMenu.remove();
      knobMenu = null;
    }
  }

  const toastEl = document.createElement('div');
  toastEl.className = 's2-toast';
  toastEl.setAttribute('role', 'status');
  document.body.appendChild(toastEl);
  let toastTimer = null;
  function showMapToast(text) {
    toastEl.textContent = text;
    toastEl.classList.add('is-on');
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => toastEl.classList.remove('is-on'), 2200);
  }

  function popEl(tag, cls, text) {
    const n = document.createElement(tag);
    if (cls) n.className = cls;
    if (text != null) n.textContent = text;
    if (tag === 'button') n.type = 'button';
    return n;
  }

  // Popover kept between the nav bar and the docked keyboard; build(menu, rerender) fills it
  function showPopover(anchor, build) {
    closeKnobMenu();
    const menu = popEl('div', 's2-knob-menu s2-pop');
    menu.setAttribute('role', 'dialog');
    // The press that opened the menu may end on top of it: only clicks that also started inside count
    let pressedInside = false;
    menu.addEventListener('pointerdown', () => {
      pressedInside = true;
    });
    menu.addEventListener(
      'click',
      (e) => {
        if (pressedInside || e.detail === 0) return;
        e.stopPropagation();
        e.preventDefault();
      },
      true
    );
    const place = () => {
      const band = viewBand();
      const top0 = Math.max(6, band.top + 4);
      const bot0 = Math.max(top0 + 160, band.bottom - 6);
      menu.style.maxHeight = bot0 - top0 + 'px';
      const r = anchor.getBoundingClientRect();
      const mw = menu.offsetWidth;
      const mh = menu.offsetHeight;
      let top;
      if (r.bottom + 6 + mh <= bot0) top = r.bottom + 6;
      else if (r.top - 6 - mh >= top0) top = r.top - 6 - mh;
      else top = Math.max(top0, Math.min(bot0 - mh, r.top + r.height / 2 - mh / 2));
      menu.style.left = Math.max(6, Math.min(window.innerWidth - mw - 6, r.left + r.width / 2 - mw / 2)) + 'px';
      menu.style.top = top + 'px';
    };
    const rerender = () => {
      const scroll = menu.scrollTop;
      menu.textContent = '';
      build(menu, rerender);
      place();
      menu.scrollTop = scroll;
    };
    document.body.appendChild(menu);
    knobMenu = menu;
    build(menu, rerender);
    place();
    return menu;
  }

  function popHead(menu, text, color, back) {
    const head = popEl('div', 's2-pop-head');
    if (back) {
      const b = popEl('button', 's2-pop-back', '‹');
      b.setAttribute('aria-label', 'Back');
      b.addEventListener('click', back);
      head.appendChild(b);
    }
    if (color) {
      const dot = popEl('span', 's2-pop-dot');
      dot.style.setProperty('--chip-color', color);
      head.appendChild(dot);
    }
    const t = popEl('span', 's2-knob-menu-title s2-pop-title', text);
    if (color) t.style.color = color;
    head.appendChild(t);
    const x = popEl('button', 's2-pop-close', '×');
    x.setAttribute('aria-label', 'Close');
    x.addEventListener('click', closeKnobMenu);
    head.appendChild(x);
    menu.appendChild(head);
  }

  function popItem(menu, label, fn, opts) {
    const o = opts || {};
    const b = popEl('button', 's2-pop-item' + (o.checked ? ' is-checked' : '') + (o.sub ? ' has-sub' : ''), label);
    b.disabled = !!o.disabled;
    if (o.checked != null) b.setAttribute('aria-checked', o.checked ? 'true' : 'false');
    b.addEventListener('click', fn);
    menu.appendChild(b);
    return b;
  }

  function popSep(menu) {
    menu.appendChild(popEl('div', 's2-pop-sep'));
  }

  // One routing (matrix slot): colour, name, live depth slider, bipolar, bypass, remove
  function routingRow(s, label, color, rerender, selected, onSelect) {
    const amtId = matrixParam(s, 2);
    const bipId = matrixParam(s, 3);
    const bypId = matrixParam(s, 4);
    const row = popEl('div', 's2-pop-route');
    const sync = () => {
      row.classList.toggle('is-bypassed', engine.getParam(bypId) >= 0.5);
      row.classList.toggle('is-selected', !!selected);
    };
    row.style.setProperty('--chip-color', color);
    const top = popEl('div', 's2-pop-route-top');
    const dot = popEl('span', 's2-pop-dot');
    const name = popEl('span', 's2-pop-route-name', label);
    const val = popEl('span', 's2-pop-route-val');
    const showVal = () => {
      val.textContent = Math.round(engine.getParam(amtId) * 100) + '%';
    };
    top.appendChild(dot);
    top.appendChild(name);
    top.appendChild(val);
    if (onSelect) top.addEventListener('click', onSelect);
    const ctl = popEl('div', 's2-pop-route-ctl');
    const slider = popEl('input', 's2-pop-depth');
    slider.type = 'range';
    slider.min = '-100';
    slider.max = '100';
    slider.step = '1';
    slider.value = String(Math.round(engine.getParam(amtId) * 100));
    slider.setAttribute('aria-label', `${label} depth`);
    let undoPushed = false;
    slider.addEventListener('input', () => {
      if (!undoPushed) engine.pushUndo();
      undoPushed = true;
      engine.setParam(amtId, Number(slider.value) / 100, false);
      showVal();
    });
    slider.addEventListener('change', () => {
      undoPushed = false;
    });
    const tog = (paramId, onText, offText, aria) => {
      const b = popEl('button', 's2-pop-btn');
      const paint = () => {
        const on = engine.getParam(paramId) >= 0.5;
        b.textContent = on ? onText : offText;
        b.classList.toggle('is-active', on);
        b.setAttribute('aria-pressed', on ? 'true' : 'false');
      };
      b.setAttribute('aria-label', aria);
      b.title = aria;
      b.addEventListener('click', () => {
        engine.setParam(paramId, engine.getParam(paramId) >= 0.5 ? 0 : 1, true);
        paint();
        sync();
      });
      paint();
      return b;
    };
    const del = popEl('button', 's2-pop-btn s2-pop-del', '×');
    del.setAttribute('aria-label', `Remove ${label}`);
    del.title = `Remove ${label}`;
    del.addEventListener('click', () => {
      engine.pushUndo();
      clearSlot(s);
      rerender();
    });
    ctl.appendChild(slider);
    ctl.appendChild(tog(bipId, 'BI', 'UNI', `${label}: bipolar / unipolar`));
    ctl.appendChild(tog(bypId, 'BYP', 'BYP', `Bypass ${label}`));
    ctl.appendChild(del);
    row.appendChild(top);
    row.appendChild(ctl);
    showVal();
    sync();
    return row;
  }

  function slotSrc(s) {
    return Math.round(engine.getParam(matrixParam(s, 0)));
  }
  function slotDst(s) {
    return Math.round(engine.getParam(matrixParam(s, 1)));
  }

  // Source window: every destination of one source, plus bypass all / remove all
  function openSourceMenu(src, anchor) {
    showPopover(anchor, (menu, rerender) => {
      const slots = routedSlots((s0) => s0 === src);
      popHead(menu, MOD_SOURCE_NAMES[src], MOD_SOURCE_COLORS[src]);
      const sub = popEl('div', 's2-pop-sub', slots.length ? `${slots.length} destination${slots.length > 1 ? 's' : ''}` : '');
      if (slots.length) menu.appendChild(sub);
      if (!slots.length) menu.appendChild(popEl('div', 's2-knob-menu-empty s2-pop-empty', 'No destinations. Hold and drag onto a knob.'));
      for (let i = 0; i < slots.length; i++) {
        menu.appendChild(routingRow(slots[i], modDestName(slotDst(slots[i])), MOD_SOURCE_COLORS[src], rerender));
      }
      const foot = popEl('div', 's2-pop-foot');
      const allByp = slots.length > 0 && slots.every((s) => engine.getParam(matrixParam(s, 4)) >= 0.5);
      const byp = popEl('button', 's2-pop-btn s2-pop-wide', allByp ? 'Enable all' : 'Bypass all');
      byp.disabled = !slots.length;
      byp.addEventListener('click', () => {
        engine.pushUndo();
        slots.forEach((s) => engine.setParam(matrixParam(s, 4), allByp ? 0 : 1, false));
        rerender();
      });
      const rem = popEl('button', 's2-pop-btn s2-pop-wide', 'Remove all');
      rem.disabled = !slots.length;
      rem.addEventListener('click', () => {
        engine.pushUndo();
        slots.forEach((s) => clearSlot(s));
        rerender();
      });
      foot.appendChild(byp);
      foot.appendChild(rem);
      menu.appendChild(foot);
    });
  }

  const MOD_SOURCE_MENU = MOD_SOURCE_ORDER.concat(
    MOD_SOURCE_NAMES.map((_, i) => i).filter((i) => i > 0 && MOD_SOURCE_ORDER.indexOf(i) < 0)
  );

  function midiMapped(id) {
    try {
      const map = typeof engine._loadMidiMap === 'function' ? engine._loadMidiMap() : {};
      return Object.keys(map).some((cc) => map[cc] === id);
    } catch (_) {
      return false;
    }
  }

  // Control menu: routings on this control, modulator actions, reset / value entry, Mod Source list, MIDI learn, lock
  function openKnobMenu(id, anchor, focusSlot) {
    const canMod = isModDest(id);
    let view = 'main';
    let sel = typeof focusSlot === 'number' ? focusSlot : -1;
    showPopover(anchor, (menu, rerender) => {
      if (view === 'sources') {
        popHead(menu, 'Mod Source', null, () => {
          view = 'main';
          rerender();
        });
        for (let i = 0; i < MOD_SOURCE_MENU.length; i++) {
          const src = MOD_SOURCE_MENU[i];
          const has = findSlot(src, id) >= 0;
          const b = popItem(menu, MOD_SOURCE_NAMES[src], () => {
            if (!has && !routeSource(src, id)) return;
            sel = findSlot(src, id);
            view = 'main';
            rerender();
          }, { checked: has });
          b.classList.add('has-dot');
          b.style.setProperty('--chip-color', MOD_SOURCE_COLORS[src]);
        }
        return;
      }
      popHead(menu, modDestName(id));
      const slots = canMod ? routedSlots((_, d) => d === id) : [];
      if (slots.indexOf(sel) < 0) sel = slots.length ? slots[0] : -1;
      for (let i = 0; i < slots.length; i++) {
        const s = slots[i];
        const src = slotSrc(s);
        menu.appendChild(
          routingRow(s, MOD_SOURCE_NAMES[src], MOD_SOURCE_COLORS[src], rerender, slots.length > 1 && s === sel, () => {
            sel = s;
            rerender();
          })
        );
      }
      if (canMod) {
        if (slots.length) popSep(menu);
        const selName = sel >= 0 ? ` (${MOD_SOURCE_NAMES[slotSrc(sel)]})` : '';
        const selByp = sel >= 0 && engine.getParam(matrixParam(sel, 4)) >= 0.5;
        popItem(menu, 'Bypass Modulator' + selName, () => {
          engine.setParam(matrixParam(sel, 4), selByp ? 0 : 1, true);
          rerender();
        }, { disabled: sel < 0, checked: selByp });
        popItem(menu, 'Remove Modulator' + selName, () => {
          engine.pushUndo();
          clearSlot(sel);
          sel = -1;
          rerender();
        }, { disabled: sel < 0 });
        popItem(menu, 'Remove All Modulators', () => {
          engine.pushUndo();
          slots.forEach((s) => clearSlot(s));
          rerender();
        }, { disabled: !slots.length });
        popSep(menu);
      }
      const meta = PARAM_META[id];
      popItem(menu, 'Reset Control', () => {
        if (meta) engine.setParam(id, meta.default, true);
        closeKnobMenu();
      }, { disabled: !meta || engine.isLocked(id) });
      popItem(menu, 'Enter Value…', () => {
        closeKnobMenu();
        typeParamValue(id);
      }, { disabled: !meta || engine.isLocked(id) });
      if (canMod) {
        popSep(menu);
        popItem(menu, 'Mod Source', () => {
          view = 'sources';
          menu.scrollTop = 0;
          rerender();
        }, { sub: true });
      }
      popSep(menu);
      popItem(menu, 'MIDI Learn', () => {
        engine.startMidiLearn(id);
        closeKnobMenu();
        showMapToast(`Move a MIDI knob to control ${modDestName(id)}`);
      });
      if (midiMapped(id)) {
        popItem(menu, 'Clear MIDI Learn', () => {
          engine.clearMidiLearn(id);
          closeKnobMenu();
        });
      }
      popItem(menu, 'Lock Parameter', () => {
        engine.toggleLock(id);
        rerender();
      }, { checked: engine.isLocked(id) });
    });
  }

  document.addEventListener(
    'pointerdown',
    (e) => {
      if (knobMenu && !knobMenu.contains(e.target)) closeKnobMenu();
    },
    true
  );
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && knobMenu) closeKnobMenu();
  });

  function typeParamValue(id) {
    const meta = PARAM_META[id];
    if (!meta || engine.isLocked(id)) return;
    const pct = meta.unit === '%' && meta.max <= 1.5;
    const cur = engine.getParam(id) * (pct ? 100 : 1);
    const txt = window.prompt(`${meta.name}${meta.unit ? ' (' + meta.unit + ')' : ''}`, String(Math.round(cur * 1000) / 1000));
    const v = txt == null ? NaN : Number(String(txt).replace(',', '.').replace(/[^0-9eE+\-.]/g, ''));
    if (!Number.isFinite(v)) return;
    engine.pushUndo();
    engine.setParam(id, Math.max(meta.min, Math.min(meta.max, pct ? v / 100 : v)), true);
  }

  function mountParamKnob(parent, id, overrides) {
    const meta = PARAM_META[id] || { name: `P${id}`, min: 0, max: 1, default: 0, unit: '', log: false };
    let startedUndo = false;
    const k = createKnob(parent, {
      label: (overrides && overrides.label) || meta.name,
      min: meta.min,
      max: meta.max,
      value: engine.getParam(id),
      defaultVal: meta.default,
      log: meta.log,
      unit: meta.unit,
      size: (overrides && overrides.size) || 44,
      color: (overrides && overrides.color) || '#75c240',
      format: overrides && overrides.format,
      modAssign: {
        onLongPress: (anchor) => openKnobMenu(id, anchor),
        onTypeValue: () => typeParamValue(id),
      },
      onStart: () => {
        if (!startedUndo) {
          engine.pushUndo();
          startedUndo = true;
        }
      },
      onChange: (val) => {
        engine.setParam(id, val, false);
      },
      onEnd: () => {
        startedUndo = false;
      },
    });
    if (!knobRegistry.has(id)) knobRegistry.set(id, []);
    knobRegistry.get(id).push(k);
    k.el.dataset.paramId = String(id);
    if (isModDest(id)) k.el.classList.add('is-mod-dest');
    registerSync(id, () => {
      k.setValue(engine.getParam(id));
    });
    return k;
  }

  // Mobile Sub-Tab Strip
  const subTabBar = document.createElement('div');
  subTabBar.className = 'synth-subtabs';
  subTabBar.setAttribute('role', 'tablist');
  // the reference synth's five page tabs first, then the pages the reference synth keeps on screen below them (or does not have)
  const subTabs = [
    { id: 'osc', label: 'OSC' },
    { id: 'mix', label: 'MIX' },
    { id: 'fx', label: 'FX' },
    { id: 'matrix', label: 'MATRIX' },
    { id: 'global', label: 'GLOBAL' },
    { id: 'mod', label: 'ENV / LFO', extra: true },
    { id: 'seq', label: 'ARP / CLIP', extra: true },
    { id: 'eq', label: 'DYN EQ', extra: true },
    { id: 'rec', label: 'REC', extra: true },
    { id: 'arrange', label: 'ARRANGE', extra: true },
  ];
  const subTabBtns = {};
  for (let i = 0; i < subTabs.length; i++) {
    const t = subTabs[i];
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'synth-subtab-btn' + (t.extra ? ' is-extra' : '') + (t.id === 'osc' ? ' is-active' : '');
    b.textContent = t.label;
    b.dataset.tab = t.id;
    b.setAttribute('role', 'tab');
    b.addEventListener('click', () => setSubTab(t.id));
    subTabBar.appendChild(b);
    subTabBtns[t.id] = b;
  }
  root.appendChild(subTabBar);

  function markTab(id) {
    Object.keys(subTabBtns).forEach((k) => {
      subTabBtns[k].classList.toggle('is-active', k === id);
      subTabBtns[k].setAttribute('aria-selected', k === id ? 'true' : 'false');
    });
  }

  function currentTab() {
    const app = window.__BASS_SYNTH_APP__;
    return app && app.getView && app.getView() === 'eq' ? 'eq' : root.dataset.subtab;
  }

  function setSubTab(tab, fromHistory) {
    let valid = subTabBtns[tab] ? tab : 'osc';
    // Wide layouts keep ENV / LFO on screen under every page and have no tab for it
    if (valid === 'mod' && subTabBar.isConnected && getComputedStyle(subTabBtns.mod).display === 'none') valid = 'osc';
    const app = window.__BASS_SYNTH_APP__;
    const changed = valid !== currentTab();
    if (valid === 'eq') {
      if (app && app.setView) app.setView('eq');
      markTab('eq');
    } else {
      root.dataset.subtab = valid;
      markTab(valid);
      if (app && app.setView && app.getView && app.getView() === 'eq') app.setView('synth');
    }
    if (app && app.onNavPage) app.onNavPage(valid, changed, !!fromHistory);
    if (valid === 'arrange') window.dispatchEvent(new Event('arrange-show'));
  }

  function onViewChange(view) {
    markTab(view === 'eq' ? 'eq' : root.dataset.subtab);
  }

  // ==========================================================
  // ROW 1: UPPER GENERATOR STRIP (SUB + OSC A/B/C + NOISE + FILTERS)
  // ==========================================================
  const pageArea = document.createElement('div');
  pageArea.className = 'synth-page-area';
  root.appendChild(pageArea);
  const upperRow = document.createElement('div');
  upperRow.className = 'synth-upper-row';
  pageArea.appendChild(upperRow);

  // --- SUB OSCILLATOR PANEL ---
  const subCard = document.createElement('section');
  subCard.className = 's2-panel s2-sub-panel';
  subCard.dataset.section = 'osc';

  const subHead = document.createElement('div');
  subHead.className = 's2-panel-head';
  subHead.appendChild(makeLedButton(PARAM_ID.SUB_ENABLED, 'Enable Sub'));
  const subTitle = document.createElement('span');
  subTitle.className = 's2-panel-title';
  subTitle.textContent = 'SUB';
  subHead.appendChild(subTitle);
  const subRouteSel = makeSelect(PARAM_ID.SUB_ROUTE, OSC_ROUTE_NAMES, 's2-route-sel');
  subRouteSel.setAttribute('aria-label', 'Sub routing');
  subHead.appendChild(subRouteSel);
  subCard.appendChild(subHead);

  const subBody = document.createElement('div');
  subBody.className = 's2-sub-body';

  const subOctRow = document.createElement('div');
  subOctRow.className = 's2-inline-row';
  const subOctLbl = document.createElement('span');
  subOctLbl.className = 's2-micro-lbl';
  subOctLbl.textContent = 'OCT';
  subOctRow.appendChild(subOctLbl);
  subOctRow.appendChild(makeStepper(PARAM_ID.SUB_OCTAVE, -3, 2));
  subBody.appendChild(subOctRow);

  // 6 waveform selector buttons (2x3 grid)
  const subShapesGrid = document.createElement('div');
  subShapesGrid.className = 's2-sub-shapes';
  const subSvgPaths = [
    'M 2 10 Q 7 2 12 10 T 22 10', // Sine
    'M 2 10 L 7 3 L 17 17 L 22 10', // Tri
    'M 2 15 L 12 4 L 12 15 L 22 4', // Saw
    'M 2 15 L 2 5 L 12 5 L 12 15 L 22 15 L 22 5', // Square
    'M 2 15 L 2 5 L 7 5 L 7 15 L 22 15', // Pulse
    'M 2 15 Q 2 5 6 5 L 10 5 Q 13 5 13 15 L 22 15', // RoundRect
  ];
  const subShapeBtns = [];
  for (let s = 0; s < SUB_SHAPE_NAMES.length; s++) {
    const sb = document.createElement('button');
    sb.type = 'button';
    sb.className = 's2-shape-btn';
    sb.title = SUB_SHAPE_NAMES[s];
    sb.innerHTML = `<svg viewBox="0 0 24 20" class="s2-shape-svg"><path d="${subSvgPaths[s]}" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>`;
    sb.addEventListener('click', () => engine.setParam(PARAM_ID.SUB_SHAPE, s, true));
    subShapesGrid.appendChild(sb);
    subShapeBtns.push(sb);
  }
  registerSync(PARAM_ID.SUB_SHAPE, () => {
    const cur = Math.round(engine.getParam(PARAM_ID.SUB_SHAPE));
    subShapeBtns.forEach((b, idx) => b.classList.toggle('is-active', idx === cur));
  });
  subShapeBtns[Math.round(engine.getParam(PARAM_ID.SUB_SHAPE))]?.classList.add('is-active');
  subBody.appendChild(subShapesGrid);

  const subKnobs = document.createElement('div');
  subKnobs.className = 's2-knob-row';
  mountParamKnob(subKnobs, PARAM_ID.SUB_PAN, { label: 'PAN', size: 42, color: '#75c240' });
  mountParamKnob(subKnobs, PARAM_ID.SUB_LEVEL, { label: 'LEVEL', size: 46, color: '#75c240' });
  subBody.appendChild(subKnobs);
  subCard.appendChild(subBody);
  upperRow.appendChild(subCard);

  // --- OSC A, OSC B, OSC C CARDS ---
  const oscDisplays = []; // for redrawing 2D/3D wavetables
  const oscLabels = ['OSC A', 'OSC B', 'OSC C'];

  for (let o = 0; o < 3; o++) {
    const card = document.createElement('section');
    card.className = 's2-panel s2-osc-panel';
    card.dataset.section = 'osc';
    card.dataset.osc = String(o);

    const pEn = oscParam(o, 0);
    const pMode = oscParam(o, 1);
    const pBank = oscParam(o, 2);
    const pOct = oscParam(o, 3);
    const pSem = oscParam(o, 4);
    const pFin = oscParam(o, 5);
    const pWtPos = oscParam(o, 6);
    const pUni = oscParam(o, 7);
    const pDet = oscParam(o, 8);
    const pBlend = oscParam(o, 9);
    const pSpread = oscParam(o, 10);
    const pPhase = oscParam(o, 11);
    const pRand = oscParam(o, 12);
    const pW1Mode = oscParam(o, 13);
    const pW1Amt = oscParam(o, 14);
    const pW2Mode = oscParam(o, 15);
    const pW2Amt = oscParam(o, 16);
    const pPan = oscParam(o, 17);
    const pLvl = oscParam(o, 18);
    const pRoute = oscParam(o, 19);

    // Header
    const head = document.createElement('div');
    head.className = 's2-panel-head';
    head.appendChild(makeLedButton(pEn, `Enable ${oscLabels[o]}`));
    const title = document.createElement('span');
    title.className = 's2-panel-title';
    title.textContent = oscLabels[o];
    title.classList.add('s2-module-label');
    title.title = 'Module menu: init, copy, paste, lock';
    const openModuleMenu = () => openOscMenu(o, title);
    title.addEventListener('click', openModuleMenu);
    title.addEventListener('contextmenu', (e) => {
      e.preventDefault();
      openModuleMenu();
    });
    head.appendChild(title);
    head.appendChild(makeSelect(pMode, OSC_MODE_NAMES, 's2-mode-sel'));
    head.appendChild(makeSelect(pRoute, OSC_ROUTE_NAMES, 's2-route-sel'));
    card.appendChild(head);

    // Bank + Pitch strip
    const bankBar = document.createElement('div');
    bankBar.className = 's2-bank-bar';
    const prevBtn = document.createElement('button');
    prevBtn.type = 'button';
    prevBtn.className = 's2-mini-btn';
    prevBtn.textContent = '<';
    prevBtn.title = 'Previous wavetable / sample';
    prevBtn.setAttribute('aria-label', `${oscLabels[o]} previous source`);
    prevBtn.addEventListener('click', () => content.step(o, -1));
    const bankSel = makeSelect(pBank, WT_BANK_NAMES, 's2-bank-sel');
    bankSel.hidden = true;
    const sourceBtn = document.createElement('button');
    sourceBtn.type = 'button';
    sourceBtn.className = 's2-source-btn';
    sourceBtn.title = 'Open the content browser';
    sourceBtn.setAttribute('aria-label', `${oscLabels[o]} source browser`);
    sourceBtn.addEventListener('click', () => openContentBrowser(content, engine, o));
    const nextBtn = document.createElement('button');
    nextBtn.type = 'button';
    nextBtn.className = 's2-mini-btn';
    nextBtn.textContent = '>';
    nextBtn.title = 'Next wavetable / sample';
    nextBtn.setAttribute('aria-label', `${oscLabels[o]} next source`);
    nextBtn.addEventListener('click', () => content.step(o, 1));

    let is3D = o === 0;
    const viewToggle = document.createElement('button');
    viewToggle.type = 'button';
    viewToggle.className = 's2-mini-btn s2-view-btn' + (is3D ? ' is-active' : '');
    viewToggle.textContent = is3D ? '3D' : '2D';

    bankBar.appendChild(prevBtn);
    bankBar.appendChild(bankSel);
    bankBar.appendChild(sourceBtn);
    bankBar.appendChild(nextBtn);
    bankBar.appendChild(viewToggle);
    card.appendChild(bankBar);

    const syncBankNames = () => {
      const m = Math.round(engine.getParam(pMode));
      const names = m === 1 || m === 2 ? SAMPLE_BANK_NAMES : WT_BANK_NAMES;
      for (let i = 0; i < bankSel.options.length; i++) bankSel.options[i].textContent = names[i];
    };
    registerSync(pMode, syncBankNames);
    syncBankNames();

    const pSmp = (k) => PARAM_ID.OSC_SAMPLE_BASE + o * PARAM_ID.OSC_SAMPLE_STRIDE + k;
    const syncSource = () => {
      const lab = content.label(o);
      sourceBtn.textContent = lab.text;
      sourceBtn.dataset.state = lab.state;
    };
    [pMode, pBank, pSmp(10), pSmp(11)].forEach((id) => registerSync(id, syncSource));

    const importBar = document.createElement('div');
    importBar.className = 's2-import-bar';
    const importStatus = document.createElement('div');
    importStatus.className = 's2-import-status';
    const setImportStatus = (text, isError) => {
      importStatus.textContent = text;
      importStatus.classList.toggle('is-error', !!isError);
    };
    // The input stays in the page: mobile browsers can drop the result of a detached one
    const fileInput = document.createElement('input');
    fileInput.type = 'file';
    fileInput.accept = 'audio/*,.wav,.mp3,.ogg,.flac,.m4a,.aac';
    fileInput.className = 's2-file-input';
    fileInput.setAttribute('aria-label', `${oscLabels[o]} audio file`);
    let onFileBuf = null;
    fileInput.addEventListener('change', () => {
      const f = fileInput.files && fileInput.files[0];
      const handler = onFileBuf;
      if (!f || !handler) return;
      setImportStatus(`Loading ${f.name}…`);
      const read = typeof f.arrayBuffer === 'function'
        ? f.arrayBuffer()
        : new Promise((resolve, reject) => {
            const fr = new FileReader();
            fr.onload = () => resolve(fr.result);
            fr.onerror = () => reject(fr.error || new Error('read failed'));
            fr.readAsArrayBuffer(f);
          });
      read
        .then((buf) => handler(buf, f.name))
        .catch((err) => setImportStatus('Could not load audio: ' + (err && err.message ? err.message : err), true))
        .then(() => {
          fileInput.value = '';
        });
    });
    card.appendChild(fileInput);
    const pickFile = (onBuf) => {
      onFileBuf = onBuf;
      fileInput.click();
    };
    const impBtn = (label, title, fn) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 's2-mini-btn s2-import-btn';
      b.textContent = label;
      b.title = title;
      b.addEventListener('click', () => {
        if (!engine.supportsUserAudio()) {
          setImportStatus('Audio import is unavailable: the Rust engine did not load', true);
          return;
        }
        fn();
      });
      importBar.appendChild(b);
    };
    impBtn('SAMPLE', 'Import an audio file into this oscillator (first 65k samples)', () =>
      pickFile((buf, name) =>
        engine.loadUserSampleFile(o, buf).then((info) => {
          engine.pushUndo();
          const m = Math.round(engine.getParam(pMode));
          if (m !== 1 && m !== 2) engine.setParam(pMode, 1, false);
          engine.setParam(pSmp(11), 0, false);
          engine.setParam(pBank, 4 + o, false);
          engine.setParam(pEn, 1, false);
          setImportStatus(`${name} · ${info.seconds.toFixed(2)}s loaded as User ${o + 1}`);
          drawOscDisplay();
        })
      )
    );
    impBtn('AUDIO→WT', 'Slice an audio file into a 16-frame wavetable', () =>
      pickFile((buf, name) =>
        engine.loadUserWavetableFile(buf).then(() => {
          engine.pushUndo();
          engine.setParam(pMode, 0, false);
          engine.setParam(pBank, 8, false);
          engine.setParam(pEn, 1, false);
          setImportStatus(`${name} sliced into the User wavetable (16 frames)`);
          drawOscDisplay();
        })
      )
    );
    impBtn('FFT', 'Draw the harmonics of the user wavetable', () => {
      engine.pushUndo();
      engine.setParam(pMode, 0, false);
      engine.setParam(pBank, 8, false);
      openFftEditor();
    });
    card.appendChild(importBar);
    card.appendChild(importStatus);

    // Sample playback: loop mode, reverse, key track, tempo sync, root note, start/end and loop markers
    const smpBar = document.createElement('div');
    smpBar.className = 's2-smp-bar';
    const loopSel = makeSelect(pSmp(2), SAMPLE_LOOP_NAMES, 's2-smp-loop');
    loopSel.setAttribute('aria-label', `${oscLabels[o]} sample loop mode`);
    smpBar.appendChild(loopSel);
    [[5, 'REV', 'Reverse playback'], [6, 'KEY', 'Key tracking: off plays every key at the recorded speed'], [8, 'SYNC', 'Follow the synth tempo (loops with a known BPM)']].forEach(([k, text, tip]) => {
      const t = makeToggle(pSmp(k), text, 's2-smp-toggle');
      t.title = tip;
      t.setAttribute('aria-label', `${oscLabels[o]} sample ${tip}`);
      smpBar.appendChild(t);
    });
    const rootWrap = document.createElement('div');
    rootWrap.className = 's2-stepper s2-smp-root';
    rootWrap.title = 'Root note: the key that plays the sample at its recorded pitch';
    const rootDec = document.createElement('button');
    rootDec.type = 'button';
    rootDec.className = 's2-step-btn';
    rootDec.textContent = '-';
    rootDec.setAttribute('aria-label', `${oscLabels[o]} sample root down`);
    const rootVal = document.createElement('span');
    rootVal.className = 's2-step-val';
    const rootInc = document.createElement('button');
    rootInc.type = 'button';
    rootInc.className = 's2-step-btn';
    rootInc.textContent = '+';
    rootInc.setAttribute('aria-label', `${oscLabels[o]} sample root up`);
    const bumpRoot = (d) => engine.setParam(pSmp(7), Math.max(0, Math.min(127, Math.round(engine.getParam(pSmp(7))) + d)), true);
    rootDec.addEventListener('click', () => bumpRoot(-1));
    rootInc.addEventListener('click', () => bumpRoot(1));
    rootWrap.appendChild(rootDec);
    rootWrap.appendChild(rootVal);
    rootWrap.appendChild(rootInc);
    smpBar.appendChild(rootWrap);
    const syncRoot = () => {
      rootVal.textContent = contentNoteName(engine.getParam(pSmp(7)));
    };
    registerSync(pSmp(7), syncRoot);
    syncRoot();
    card.appendChild(smpBar);

    const smpRange = document.createElement('div');
    smpRange.className = 's2-smp-range';
    const rangeInputs = [[0, 'START'], [1, 'END'], [3, 'L.START'], [4, 'L.END']].map(([k, text]) => {
      const cell = document.createElement('label');
      cell.className = 's2-smp-cell';
      const cap = document.createElement('span');
      cap.className = 's2-micro-lbl';
      cap.textContent = text;
      const inp = document.createElement('input');
      inp.type = 'range';
      inp.min = '0';
      inp.max = '1000';
      inp.step = '1';
      inp.className = 's2-smp-slider';
      inp.setAttribute('aria-label', `${oscLabels[o]} sample ${text.toLowerCase()}`);
      let armed = false;
      inp.addEventListener('pointerdown', () => {
        armed = true;
      });
      inp.addEventListener('input', () => {
        engine.setParam(pSmp(k), Number(inp.value) / 1000, armed);
        armed = false;
      });
      const sync = () => {
        inp.value = String(Math.round(engine.getParam(pSmp(k)) * 1000));
      };
      registerSync(pSmp(k), sync);
      sync();
      cell.appendChild(cap);
      cell.appendChild(inp);
      smpRange.appendChild(cell);
      return { k, cell };
    });
    card.appendChild(smpRange);
    const syncSmpBars = () => {
      const m = Math.round(engine.getParam(pMode));
      const loop = Math.round(engine.getParam(pSmp(2)));
      smpBar.hidden = !(m === 1 || m === 4);
      smpRange.hidden = smpBar.hidden || loop === 0;
      rangeInputs.forEach(({ k, cell }) => {
        cell.hidden = (k === 3 || k === 4) && loop < 2;
      });
    };
    registerSync(pMode, syncSmpBars);
    registerSync(pSmp(2), syncSmpBars);
    syncSmpBars();

    // Pitch row (OCT / SEM / FIN)
    const pitchRow = document.createElement('div');
    pitchRow.className = 's2-pitch-row';
    const octWrap = document.createElement('div');
    octWrap.className = 's2-pitch-cell';
    octWrap.innerHTML = '<span class="s2-micro-lbl">OCT</span>';
    octWrap.appendChild(makeStepper(pOct, -4, 4));
    const semWrap = document.createElement('div');
    semWrap.className = 's2-pitch-cell';
    semWrap.innerHTML = '<span class="s2-micro-lbl">SEM</span>';
    semWrap.appendChild(makeStepper(pSem, -12, 12));
    const finWrap = document.createElement('div');
    finWrap.className = 's2-pitch-cell';
    finWrap.innerHTML = '<span class="s2-micro-lbl">FIN</span>';
    const finInput = document.createElement('input');
    finInput.type = 'number';
    finInput.min = '-100';
    finInput.max = '100';
    finInput.step = '1';
    finInput.className = 's2-num-input';
    finInput.addEventListener('change', () => {
      engine.setParam(pFin, Number(finInput.value) || 0, true);
    });
    registerSync(pFin, () => {
      finInput.value = String(Math.round(engine.getParam(pFin)));
    });
    finInput.value = String(Math.round(engine.getParam(pFin)));
    finWrap.appendChild(finInput);

    pitchRow.appendChild(octWrap);
    pitchRow.appendChild(semWrap);
    pitchRow.appendChild(finWrap);
    card.appendChild(pitchRow);

    // Wavetable Display Well (#24342f + #75c240/#c8dd40)
    const wtWrap = document.createElement('div');
    wtWrap.className = 's2-wt-well';
    const wtCanvas = document.createElement('canvas');
    wtCanvas.width = 240;
    wtCanvas.height = 104;
    wtCanvas.className = 's2-wt-canvas';
    wtCanvas.style.touchAction = 'none';
    wtWrap.appendChild(wtCanvas);

    const wtBadge = document.createElement('span');
    wtBadge.className = 's2-wt-badge';
    wtWrap.appendChild(wtBadge);
    card.appendChild(wtWrap);

    const drawOscDisplay = () => {
      const ctx = wtCanvas.getContext('2d');
      if (!ctx) return;
      const w = wtCanvas.width;
      const h = wtCanvas.height;
      ctx.fillStyle = '#24342f';
      ctx.fillRect(0, 0, w, h);

      // Subtle grid
      ctx.strokeStyle = 'rgba(117, 194, 64, 0.12)';
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.moveTo(0, h * 0.5);
      ctx.lineTo(w, h * 0.5);
      ctx.moveTo(w * 0.5, 0);
      ctx.lineTo(w * 0.5, h);
      ctx.stroke();

      const mode = Math.round(engine.getParam(pMode));
      const bank = Math.round(engine.getParam(pBank));
      const wtPos = engine.getParam(pWtPos);
      const enabled = engine.getParam(pEn) >= 0.5;
      const activeFrame = Math.min(15, Math.round(wtPos * 15));

      wtBadge.textContent =
        mode === 0
          ? `F ${activeFrame + 1}/16`
          : `${OSC_MODE_NAMES[mode].toUpperCase()} · ${Math.round(wtPos * 100)}%`;

      if (!enabled) {
        ctx.fillStyle = 'rgba(142, 158, 173, 0.45)';
        ctx.font = '600 11px ui-monospace, monospace';
        ctx.fillText('BYPASSED', 10, 20);
        return;
      }

      const userPcm = (mode === 1 || mode === 2) && bank >= 4 && bank <= 7 ? engine.getUserSample(bank - 4) : null;
      if (userPcm) {
        ctx.strokeStyle = '#75c240';
        ctx.lineWidth = 1;
        ctx.beginPath();
        const step = userPcm.length / (w - 16);
        for (let x = 0; x < w - 16; x++) {
          let lo = 1;
          let hi = -1;
          const i0 = Math.floor(x * step);
          const i1 = Math.min(userPcm.length, Math.floor((x + 1) * step) + 1);
          for (let i = i0; i < i1; i++) {
            if (userPcm[i] < lo) lo = userPcm[i];
            if (userPcm[i] > hi) hi = userPcm[i];
          }
          ctx.moveTo(8 + x, h * 0.5 - hi * (h * 0.42));
          ctx.lineTo(8 + x, h * 0.5 - lo * (h * 0.42) + 1);
        }
        ctx.stroke();
        const loopMode = Math.round(engine.getParam(pSmp(2)));
        if (mode === 1 && loopMode !== 0) {
          const mark = (k, color, text, top) => {
            const mx = 8 + engine.getParam(pSmp(k)) * (w - 16);
            ctx.strokeStyle = color;
            ctx.lineWidth = 2;
            ctx.beginPath();
            ctx.moveTo(mx, 4);
            ctx.lineTo(mx, h - 4);
            ctx.stroke();
            ctx.fillStyle = color;
            ctx.font = '9px sans-serif';
            ctx.fillText(text, Math.max(2, Math.min(w - 14, mx + (k === 1 || k === 4 ? -12 : 3))), top);
          };
          mark(0, '#c8dd40', 'S', 12);
          mark(1, '#c8dd40', 'E', 12);
          if (loopMode >= 2) {
            mark(3, '#8bcaf3', 'L', h - 6);
            mark(4, '#8bcaf3', 'L', h - 6);
          }
          return;
        }
        const sx = 8 + (mode === 1 ? wtPos * 0.65 : wtPos) * (w - 16);
        ctx.strokeStyle = '#c8dd40';
        ctx.lineWidth = 2;
        ctx.beginPath();
        ctx.moveTo(sx, 4);
        ctx.lineTo(sx, h - 4);
        ctx.stroke();
        ctx.fillStyle = '#c8dd40';
        ctx.font = '9px sans-serif';
        ctx.fillText(mode === 1 ? 'LOOP START' : 'SCAN', Math.min(w - 64, sx + 4), 12);
        return;
      }

      if (mode === 3) {
        // Spectral harmonic bar spectrogram
        const bars = 24;
        const barW = (w - 16) / bars;
        const center = 1 + wtPos * 18;
        for (let i = 0; i < bars; i++) {
          const harm = i + 1;
          const formant = Math.exp(-Math.pow((harm - center) * 0.35, 2));
          const mag = Math.min(1, 0.35 / Math.pow(harm, 0.75) + 0.65 * formant);
          const bh = mag * (h - 20);
          ctx.fillStyle = i < 4 ? '#c8dd40' : '#75c240';
          ctx.fillRect(8 + i * barW, h - 8 - bh, Math.max(2, barW - 2), bh);
        }
        return;
      }

      if (is3D && mode === 0) {
        // 3D 16-slice waterfall mesh
        const slices = 16;
        for (let f = slices - 1; f >= 0; f--) {
          const samples = engine.getWavetablePreview(bank, f);
          const depth = f / (slices - 1);
          const xOff = 12 + depth * 28;
          const yBase = h * 0.64 - depth * 32;
          const xSpan = w - 48;
          const ampScale = 18 - depth * 4;
          const isCur = f === activeFrame;

          ctx.beginPath();
          for (let i = 0; i < samples.length; i++) {
            const x = xOff + (i / (samples.length - 1)) * xSpan;
            const y = yBase - samples[i] * ampScale;
            if (i === 0) ctx.moveTo(x, y);
            else ctx.lineTo(x, y);
          }
          ctx.strokeStyle = isCur ? '#c8dd40' : 'rgba(117, 194, 64, 0.38)';
          ctx.lineWidth = isCur ? 2.2 : 1;
          ctx.stroke();
        }
      } else {
        // 2D crisp waveform
        const samples = engine.getWavetablePreview(bank, activeFrame);
        ctx.beginPath();
        for (let i = 0; i < samples.length; i++) {
          const x = 6 + (i / (samples.length - 1)) * (w - 12);
          const y = h * 0.5 - samples[i] * (h * 0.38);
          if (i === 0) ctx.moveTo(x, y);
          else ctx.lineTo(x, y);
        }
        ctx.strokeStyle = '#75c240';
        ctx.lineWidth = 2;
        ctx.stroke();
        if (mode === 2) {
          // Granular grain envelope markers
          ctx.strokeStyle = 'rgba(200, 221, 64, 0.55)';
          ctx.lineWidth = 1;
          const gx = 6 + wtPos * (w - 12);
          ctx.beginPath();
          ctx.moveTo(gx, 8);
          ctx.lineTo(gx, h - 8);
          ctx.stroke();
        }
      }
    };

    viewToggle.addEventListener('click', () => {
      is3D = !is3D;
      viewToggle.textContent = is3D ? '3D' : '2D';
      viewToggle.classList.toggle('is-active', is3D);
      drawOscDisplay();
    });

    // Pointer scrub WT POS directly on waveform well
    let wtDrag = false;
    let wtStartY = 0;
    let wtStartPos = 0;
    wtCanvas.addEventListener('pointerdown', (e) => {
      e.preventDefault();
      wtDrag = true;
      wtStartY = e.clientY;
      wtStartPos = engine.getParam(pWtPos);
      engine.pushUndo();
      try {
        wtCanvas.setPointerCapture(e.pointerId);
      } catch (_) {}
    });
    wtCanvas.addEventListener('pointermove', (e) => {
      if (!wtDrag) return;
      const next = Math.max(0, Math.min(1, wtStartPos + (wtStartY - e.clientY) / 100));
      engine.setParam(pWtPos, next, false);
    });
    const endWtDrag = (e) => {
      if (!wtDrag) return;
      wtDrag = false;
      try {
        wtCanvas.releasePointerCapture(e.pointerId);
      } catch (_) {}
    };
    wtCanvas.addEventListener('pointerup', endWtDrag);
    wtCanvas.addEventListener('pointercancel', endWtDrag);

    registerSync(pEn, drawOscDisplay);
    registerSync(pMode, drawOscDisplay);
    registerSync(pBank, drawOscDisplay);
    registerSync(pWtPos, drawOscDisplay);
    [0, 1, 2, 3, 4].forEach((k) => registerSync(pSmp(k), drawOscDisplay));
    content.on(() => {
      syncSource();
      drawOscDisplay();
    });
    engine.on('userAudio', drawOscDisplay);
    syncSource();
    oscDisplays.push(drawOscDisplay);

    // Metallic Lower Chassis Controls
    const chassis = document.createElement('div');
    chassis.className = 's2-osc-chassis';

    // Unison bar + WT POS / DETUNE / BLEND / SPREAD / PHASE / RAND
    const uniRow = document.createElement('div');
    uniRow.className = 's2-unison-row';
    const uniLbl = document.createElement('span');
    uniLbl.className = 's2-micro-lbl';
    uniLbl.textContent = 'UNISON';
    uniRow.appendChild(uniLbl);
    const uniStep = makeStepper(pUni, 1, 16);
    uniStep.classList.add('s2-unison-counter');
    uniRow.appendChild(uniStep);
    const stackSel = makeSelect(PARAM_ID.OSC_STACK_BASE + o, UNISON_STACK_NAMES, 's2-warp-sel s2-stack-sel');
    stackSel.title = 'Unison stack: transpose some unison voices';
    stackSel.setAttribute('aria-label', `OSC ${'ABC'[o]} unison stack`);
    uniRow.appendChild(stackSel);
    chassis.appendChild(uniRow);

    const kGrid1 = document.createElement('div');
    kGrid1.className = 's2-knob-grid';
    mountParamKnob(kGrid1, pWtPos, { label: 'WT POS', size: 44, color: '#75c240' });
    mountParamKnob(kGrid1, pDet, { label: 'DETUNE', size: 40, color: '#75c240' });
    mountParamKnob(kGrid1, pBlend, { label: 'BLEND', size: 40, color: '#75c240' });
    mountParamKnob(kGrid1, pSpread, { label: 'SPREAD', size: 40, color: '#75c240' });
    mountParamKnob(kGrid1, pPhase, { label: 'PHASE', size: 38, color: '#75c240' });
    mountParamKnob(kGrid1, pRand, { label: 'RAND', size: 38, color: '#75c240' });
    chassis.appendChild(kGrid1);

    // Dual Serial Warp Row + Pan + Level
    const warpRow = document.createElement('div');
    warpRow.className = 's2-warp-row';

    const w1Box = document.createElement('div');
    w1Box.className = 's2-warp-slot';
    w1Box.appendChild(makeSelect(pW1Mode, WARP_MODE_NAMES, 's2-warp-sel'));
    mountParamKnob(w1Box, pW1Amt, { label: 'WARP 1', size: 38, color: '#c8dd40' });

    const w2Box = document.createElement('div');
    w2Box.className = 's2-warp-slot';
    w2Box.appendChild(makeSelect(pW2Mode, WARP_MODE_NAMES, 's2-warp-sel'));
    mountParamKnob(w2Box, pW2Amt, { label: 'WARP 2', size: 38, color: '#c8dd40' });

    const outBox = document.createElement('div');
    outBox.className = 's2-warp-slot s2-out-slot';
    mountParamKnob(outBox, pPan, { label: 'PAN', size: 38, color: '#2ba6e1' });
    mountParamKnob(outBox, pLvl, { label: 'LEVEL', size: 44, color: '#75c240' });

    warpRow.appendChild(w1Box);
    warpRow.appendChild(w2Box);
    warpRow.appendChild(outBox);
    chassis.appendChild(warpRow);

    card.appendChild(chassis);
    upperRow.appendChild(card);
    drawOscDisplay();
  }

  // --- NOISE OSCILLATOR PANEL ---
  const noiseCard = document.createElement('section');
  noiseCard.className = 's2-panel s2-noise-panel';
  noiseCard.dataset.section = 'osc';

  const noiseHead = document.createElement('div');
  noiseHead.className = 's2-panel-head';
  noiseHead.appendChild(makeLedButton(PARAM_ID.NOISE_ENABLED, 'Enable Noise'));
  const noiseTitle = document.createElement('span');
  noiseTitle.className = 's2-panel-title';
  noiseTitle.textContent = 'NOISE';
  noiseHead.appendChild(noiseTitle);
  noiseHead.appendChild(makeToggle(PARAM_ID.NOISE_ONE_SHOT, '1-SHOT', 'is-green'));
  noiseCard.appendChild(noiseHead);

  const noiseBody = document.createElement('div');
  noiseBody.className = 's2-noise-body';
  noiseBody.appendChild(makeSelect(PARAM_ID.NOISE_TYPE, NOISE_TYPE_NAMES, 's2-full-sel'));
  noiseBody.appendChild(makeSelect(PARAM_ID.NOISE_ROUTE, OSC_ROUTE_NAMES, 's2-full-sel'));
  const noiseKnobs = document.createElement('div');
  noiseKnobs.className = 's2-knob-row';
  mountParamKnob(noiseKnobs, PARAM_ID.NOISE_PITCH, { label: 'PITCH', size: 42, color: '#75c240' });
  mountParamKnob(noiseKnobs, PARAM_ID.NOISE_LEVEL, { label: 'LEVEL', size: 44, color: '#75c240' });
  noiseBody.appendChild(noiseKnobs);
  noiseCard.appendChild(noiseBody);
  upperRow.appendChild(noiseCard);

  // --- FILTER PANEL, MIX PAGE, MATRIX PAGE (ui-pages.js) ---
  let bulkSync = false;
  const pageCtx = {
    engine,
    registerSync,
    makeSelect,
    makeToggle,
    makeLedButton,
    mountParamKnob,
    openKnobMenu,
    typeParamValue,
    clearSlot,
    syncSourceBadges,
    showToast: showMapToast,
    isBulkSync: () => bulkSync,
    registerKnob: (id, inst) => {
      if (!knobRegistry.has(id)) knobRegistry.set(id, []);
      knobRegistry.get(id).push(inst);
    },
  };
  const filterPanel = buildFilterPanel(pageCtx);
  const drawFilterCanvas = filterPanel.draw;
  upperRow.appendChild(filterPanel.el);

  // ==========================================================
  // ROW 2: MODULATION ENGINE (MACROS 1-4 + ENV 1-3 + LFO 1-4)
  // ==========================================================
  const pageRow = document.createElement('div');
  pageRow.className = 'synth-page-row';
  pageArea.appendChild(pageRow);
  const modRow = document.createElement('div');
  modRow.className = 'synth-mod-row';
  root.appendChild(modRow);

  // --- MACROS 1-4 ---
  const macroCard = document.createElement('section');
  macroCard.className = 's2-panel s2-macro-panel';
  macroCard.dataset.section = 'mod';
  const macroHead = document.createElement('div');
  macroHead.className = 's2-panel-head';
  macroHead.innerHTML = '<span class="s2-panel-title">MACROS 1–8</span>';
  macroCard.appendChild(macroHead);

  const macroGrid = document.createElement('div');
  macroGrid.className = 's2-macro-grid';
  for (let m = 0; m < NUM_MACROS; m++) {
    const mk = mountParamKnob(macroGrid, macroParam(m), {
      label: `M${m + 1}`,
      size: 42,
      color: '#c77dff',
    });
    const mLabel = mk.el.querySelector('.knob-label');
    if (mLabel) bindLongPress(mLabel, macroSourceId(m));
  }
  macroCard.appendChild(macroGrid);
  modRow.appendChild(macroCard);

  // --- ENVELOPES 1-3 ---
  const envCard = document.createElement('section');
  envCard.className = 's2-panel s2-env-panel';
  envCard.dataset.section = 'mod';
  let activeEnvIdx = 0;

  const envHead = document.createElement('div');
  envHead.className = 's2-panel-head';
  const envTabs = [];
  for (let e = 0; e < NUM_ENVS; e++) {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 's2-flt-tab' + (e === 0 ? ' is-active' : '');
    b.textContent = `ENV ${e + 1}`;
    b.addEventListener('click', () => {
      activeEnvIdx = e;
      envTabs.forEach((tb, idx) => tb.classList.toggle('is-active', idx === e));
      envPanes.forEach((p, idx) => p.classList.toggle('is-active', idx === e));
      drawEnvCanvas();
    });
    bindLongPress(b, envSourceId(e));
    envHead.appendChild(b);
    envTabs.push(b);
  }
  envCard.appendChild(envHead);

  const envCanvas = document.createElement('canvas');
  envCanvas.width = 280;
  envCanvas.height = 104;
  envCanvas.className = 's2-env-canvas';
  envCanvas.style.touchAction = 'none';
  envCard.appendChild(envCanvas);

  const ENV_KNOB_LABELS = ['ATK', 'HOLD', 'DEC', 'SUS', 'REL', 'DELAY', 'START', 'END'];
  const ENV_LEVEL_FIELDS = [3, 6, 7];
  const envBpmId = (e) => PARAM_ID.ENV_EXTRA_BASE + e * 10 + 2;
  const envStealId = (e) => PARAM_ID.ENV_EXTRA_BASE + e * 10 + 3;
  const envCurveId = (e, stage) => PARAM_ID.ENV_STAGE_CURVE_BASE + e * 3 + stage;
  const envKnobs = [];
  let envLevelDb = true;
  let envBeatGrid = false;
  let envDirty = true;
  let envDrag = -1;
  let envHover = -1;
  let lastEnvTelemetry = null;

  // Knob position, readout and param value all come from the engine (knob law, BPM note values, dB or %)
  function mountEnvKnob(parent, e, f) {
    let startedUndo = false;
    const k = createKnob(parent, {
      label: ENV_KNOB_LABELS[f],
      min: 0,
      max: 1,
      value: engine.envKnobGet(e, f),
      size: 42,
      color: f >= 6 ? '#8bcaf3' : '#2ba6e1',
      format: (pos) => engine.envKnobReadout(e, f, pos, envLevelDb),
      modAssign: {
        onLongPress: (anchor) => openKnobMenu(engine.envKnobParam(e, f), anchor),
        onTypeValue: () => typeParamValue(engine.envKnobParam(e, f)),
      },
      onStart: () => {
        if (!startedUndo) {
          engine.pushUndo();
          startedUndo = true;
        }
      },
      onChange: (pos) => engine.setParam(engine.envKnobParam(e, f), engine.envKnobValue(e, f, pos), false),
      onEnd: () => {
        startedUndo = false;
      },
    });
    envKnobs.push(() => k.setValue(engine.envKnobGet(e, f)));
    const id = envParam(e, f);
    if (f < 6) {
      k.el.dataset.paramId = String(id);
      if (isModDest(id)) k.el.classList.add('is-mod-dest');
      if (!knobRegistry.has(id)) knobRegistry.set(id, []);
      // Mod rings arrive in param units; the engine moves times along the knob law, so shift the position
      knobRegistry.get(id).push({
        setModulation(depth, live, color) {
          const m = PARAM_META[id];
          if (live == null || !m) return k.setModulation(0, null);
          const off = (live - engine.getParam(id)) / (m.max - m.min || 1);
          k.setModulation(depth, Math.max(0, Math.min(1, engine.envKnobGet(e, f) + off)), color);
        },
      });
    }
    if (ENV_LEVEL_FIELDS.includes(f)) {
      const lbl = k.el.querySelector('.knob-label');
      if (lbl) {
        lbl.title = 'Show levels in dB or %';
        lbl.style.cursor = 'pointer';
        lbl.addEventListener('click', () => {
          envLevelDb = !envLevelDb;
          envSyncAll();
        });
      }
    }
  }

  const envPanes = [];
  for (let e = 0; e < NUM_ENVS; e++) {
    const pane = document.createElement('div');
    pane.className = 's2-env-pane' + (e === 0 ? ' is-active' : '');
    const row = document.createElement('div');
    row.className = 's2-knob-row';
    for (let f = 0; f < ENV_KNOB_LABELS.length; f++) mountEnvKnob(row, e, f);
    const bpm = document.createElement('button');
    bpm.type = 'button';
    bpm.className = 's2-toggle is-cyan';
    bpm.title = 'BPM: times follow the tempo as note values; switching snaps each time to the nearest one';
    bpm.addEventListener('click', () => {
      engine.pushUndo();
      engine.envSetBpm(e, engine.getParam(envBpmId(e)) < 0.5);
    });
    const bpmSync = () => {
      const on = engine.getParam(envBpmId(e)) >= 0.5;
      bpm.textContent = on ? 'BPM' : 'MS';
      bpm.classList.toggle('is-active', on);
      bpm.setAttribute('aria-pressed', on ? 'true' : 'false');
    };
    registerSync(envBpmId(e), bpmSync);
    bpmSync();
    row.appendChild(bpm);
    row.appendChild(makeToggle(envParam(e, 7), 'LOOP', 'is-cyan'));
    const legInv = makeToggle(PARAM_ID.ENV_LEGATO_INV_BASE + e, 'LEG INV', 'is-cyan');
    legInv.title = 'Legato Inverted: this envelope does the opposite of the LEGATO switch on overlapping notes';
    row.appendChild(legInv);
    const steal = makeToggle(envStealId(e), 'STEAL RTRG', 'is-cyan');
    steal.title = 'Voice Steal Retrigger: a stolen voice restarts from START instead of its current level';
    row.appendChild(steal);
    pane.appendChild(row);
    envCard.appendChild(pane);
    envPanes.push(pane);
  }

  // envelope::graph layout: header, 6 nodes (x, y), 3 curve handles (x, y, id), grid, polyline
  const G_NODES = 4;
  const G_HANDLES = 16;
  const G_GRID = 25;
  const G_POLY = 89;
  const envGeom = () => ({ x0: 8, span: envCanvas.width - 16, yTop: 12, yBot: envCanvas.height - 10 });
  const envXY = (g, x, y) => [g.x0 + x * g.span, g.yBot - y * (g.yBot - g.yTop)];
  const drawEnvCanvas = (telemetry) => {
    if (telemetry) lastEnvTelemetry = telemetry;
    if (envDirty) {
      envDirty = false;
      for (let i = 0; i < envKnobs.length; i++) envKnobs[i]();
    }
    const ctx = envCanvas.getContext('2d');
    const d = engine.envGraph(activeEnvIdx, envBeatGrid);
    if (!ctx || !d || d.length < G_POLY) return;
    const g = envGeom();
    const w = envCanvas.width;
    const h = envCanvas.height;
    ctx.fillStyle = '#1b2229';
    ctx.fillRect(0, 0, w, h);
    ctx.strokeStyle = 'rgba(139, 202, 243, 0.1)';
    ctx.lineWidth = 1;
    for (let i = 0; i < d[1]; i++) {
      const x = Math.round(g.x0 + d[G_GRID + i] * g.span) + 0.5;
      ctx.beginPath();
      ctx.moveTo(x, 0);
      ctx.lineTo(x, h);
      ctx.stroke();
    }
    const poly = (src, scale) => {
      ctx.beginPath();
      for (let i = 0; i < src[0]; i++) {
        const [x, y] = envXY(g, Math.min(1, src[G_POLY + 2 * i] * scale), src[G_POLY + 2 * i + 1]);
        if (i === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
    };
    if (activeEnvIdx > 0) {
      const amp = engine.envGraph(0, envBeatGrid);
      if (amp && amp.length >= G_POLY) {
        poly(amp, amp[2] / d[2]);
        ctx.strokeStyle = 'rgba(200, 210, 220, 0.25)';
        ctx.lineWidth = 1.2;
        ctx.stroke();
      }
    }
    poly(d, 1);
    ctx.strokeStyle = '#2ba6e1';
    ctx.lineWidth = 2.2;
    ctx.stroke();
    ctx.lineTo(g.x0 + g.span, g.yBot);
    ctx.lineTo(g.x0, g.yBot);
    ctx.closePath();
    ctx.fillStyle = 'rgba(43, 166, 225, 0.18)';
    ctx.fill();
    ctx.fillStyle = '#eefdff';
    for (let i = 0; i < 6; i++) {
      const [x, y] = envXY(g, d[G_NODES + 2 * i], d[G_NODES + 2 * i + 1]);
      ctx.beginPath();
      ctx.arc(x, y, 3.2, 0, Math.PI * 2);
      ctx.fill();
    }
    for (let i = 0; i < 3; i++) {
      const [x, y] = envXY(g, d[G_HANDLES + 3 * i], d[G_HANDLES + 3 * i + 1]);
      ctx.fillStyle = i === envHover || i === envDrag ? '#ff8a80' : '#e5484d';
      ctx.fillRect(x - 3, y - 3, 6, 6);
    }
    const tags = [];
    if (engine.getParam(envBpmId(activeEnvIdx)) >= 0.5) tags.push('BPM');
    if (engine.getParam(envParam(activeEnvIdx, 7)) >= 0.5) tags.push('LOOP');
    if (envBeatGrid) tags.push('BEATS');
    ctx.fillStyle = 'rgba(238, 253, 255, 0.6)';
    ctx.font = '9px sans-serif';
    ctx.fillText(tags.join(' '), 8, 10);
    if (lastEnvTelemetry) {
      const lv = Math.max(0, Math.min(1, telEnv(lastEnvTelemetry, activeEnvIdx)));
      if (lv > 0.005) {
        const barH = lv * (g.yBot - g.yTop);
        ctx.fillStyle = 'rgba(139, 202, 243, 0.75)';
        ctx.fillRect(w - 6, g.yBot - barH, 4, barH);
      }
    }
  };
  const envSyncAll = () => {
    envDirty = true;
    drawEnvCanvas();
  };

  // Curve handles are mouse/pen only; the engine turns the dragged level into the stage's curve value
  const envPointer = (ev) => {
    const r = envCanvas.getBoundingClientRect();
    return [((ev.clientX - r.left) * envCanvas.width) / r.width, ((ev.clientY - r.top) * envCanvas.height) / r.height];
  };
  const envHandleAt = (ev) => {
    const d = engine.envGraph(activeEnvIdx, envBeatGrid);
    if (!d || d.length < G_POLY) return -1;
    const g = envGeom();
    const [px, py] = envPointer(ev);
    for (let i = 0; i < 3; i++) {
      const [x, y] = envXY(g, d[G_HANDLES + 3 * i], d[G_HANDLES + 3 * i + 1]);
      if (Math.abs(px - x) < 8 && Math.abs(py - y) < 8) return i;
    }
    return -1;
  };
  envCanvas.addEventListener('pointerdown', (ev) => {
    if (ev.pointerType === 'touch' || ev.button !== 0) return;
    const i = envHandleAt(ev);
    if (i < 0) return;
    ev.preventDefault();
    envDrag = i;
    engine.pushUndo();
    envCanvas.setPointerCapture(ev.pointerId);
  });
  envCanvas.addEventListener('pointermove', (ev) => {
    if (ev.pointerType === 'touch') return;
    if (envDrag < 0) {
      const i = envHandleAt(ev);
      envCanvas.style.cursor = i >= 0 ? 'ns-resize' : '';
      if (i !== envHover) {
        envHover = i;
        drawEnvCanvas();
      }
      return;
    }
    const g = envGeom();
    const level = (g.yBot - envPointer(ev)[1]) / (g.yBot - g.yTop);
    engine.setParam(envCurveId(activeEnvIdx, envDrag), engine.envCurveFromHandle(activeEnvIdx, envDrag, level), false);
    drawEnvCanvas();
  });
  const envDragEnd = () => {
    if (envDrag < 0) return;
    envDrag = -1;
    drawEnvCanvas();
  };
  envCanvas.addEventListener('pointerup', envDragEnd);
  envCanvas.addEventListener('pointercancel', envDragEnd);
  envCanvas.addEventListener('dblclick', (ev) => {
    const i = envHandleAt(ev);
    if (i < 0) return;
    const id = envCurveId(activeEnvIdx, i);
    engine.pushUndo();
    engine.setParam(id, PARAM_META[id].default, true);
  });
  envCanvas.addEventListener('contextmenu', (ev) => {
    ev.preventDefault();
    const e = activeEnvIdx;
    const inv = PARAM_ID.ENV_LEGATO_INV_BASE + e;
    showPopover(envCanvas, (menu, rerender) => {
      popHead(menu, `ENV ${e + 1}`, '#2ba6e1');
      popItem(
        menu,
        'Legato Inverted',
        () => {
          engine.pushUndo();
          engine.setParam(inv, engine.getParam(inv) >= 0.5 ? 0 : 1, true);
          rerender();
        },
        { checked: engine.getParam(inv) >= 0.5 }
      );
      popSep(menu);
      for (const beats of [false, true]) {
        popItem(
          menu,
          beats ? 'Grid: Beats' : 'Grid: Time',
          () => {
            envBeatGrid = beats;
            drawEnvCanvas();
            rerender();
          },
          { checked: envBeatGrid === beats }
        );
      }
    });
  });

  // Any env param can change a knob's law (BPM mode) or the graph, so each one refreshes the panel
  for (let e = 0; e < NUM_ENVS; e++) {
    const ids = [PARAM_ID.ENV_LEGATO_INV_BASE + e];
    for (let k = 0; k < 8; k++) ids.push(envParam(e, k));
    for (let k = 0; k < 3; k++) ids.push(envCurveId(e, k));
    for (let k = 0; k < 10; k++) ids.push(PARAM_ID.ENV_EXTRA_BASE + e * 10 + k);
    for (let i = 0; i < ids.length; i++) {
      registerSync(ids[i], () => {
        envDirty = true;
        if (!bulkSync) drawEnvCanvas();
      });
    }
  }
  modRow.appendChild(envCard);
  drawEnvCanvas();

  // --- LFO 1-10 PANEL ---
  const lfoPanel = mountLfoPanel({ engine, makeToggle, mountParamKnob, registerSync, bindLongPress, telLfoX, telLfoY });
  const lfoCard = lfoPanel.el;
  const drawLfoCanvas = lfoPanel.draw;
  modRow.appendChild(lfoCard);
  const voiceCard = document.createElement('section');
  voiceCard.className = 's2-panel s2-voicing-panel';
  voiceCard.dataset.section = 'mod';
  voiceCard.innerHTML = '<div class="s2-panel-head"><span class="s2-panel-title">VOICING</span></div>';
  const voiceBody = document.createElement('div');
  voiceBody.className = 's2-voicing-body';
  voiceBody.appendChild(makeToggle(PARAM_ID.MONO, 'MONO', 'is-cyan'));
  voiceBody.appendChild(makeToggle(PARAM_ID.LEGATO, 'LEGATO', 'is-cyan'));
  voiceBody.appendChild(makeToggle(PARAM_ID.PORTA_ALWAYS, 'ALWAYS', 'is-cyan'));
  mountParamKnob(voiceBody, PARAM_ID.GLIDE_MS, { label: 'PORTA', size: 40, color: '#2ba6e1' });
  mountParamKnob(voiceBody, PARAM_ID.PORTA_CURVE, { label: 'CURVE', size: 40, color: '#2ba6e1' });
  const scaledBtn = makeToggle(PARAM_ID.PORTA_SCALED, 'SCALED', 'is-cyan');
  scaledBtn.title = 'Glide time follows the interval: one octave takes the PORTA time';
  voiceBody.appendChild(scaledBtn);
  const noteGlideBtn = makeToggle(PARAM_ID.NOTE_FOLLOWS_PORTA, 'NOTE GLIDE', 'is-cyan');
  noteGlideBtn.title = 'NOTE mod source follows the portamento instead of jumping to the new note';
  voiceBody.appendChild(noteGlideBtn);
  voiceCard.appendChild(voiceBody);
  modRow.appendChild(voiceCard);
  drawLfoCanvas();

  // --- FFT / HARMONIC WAVETABLE EDITOR ---
  const FFT_BINS = 32;
  const savedHarm = engine.getUserWavetableHarmonics();
  const harmA = new Float32Array(FFT_BINS);
  const harmB = new Float32Array(FFT_BINS);
  for (let i = 0; i < FFT_BINS; i++) {
    harmA[i] = savedHarm ? Number(savedHarm.a[i]) || 0 : 1 / (i + 1);
    harmB[i] = savedHarm ? Number(savedHarm.b[i]) || 0 : i % 2 === 0 ? 1 / (i + 1) : 0;
  }
  if (savedHarm && engine.supportsUserAudio()) engine.setUserWavetableHarmonics(harmA, harmB);
  let fftOverlay = null;
  function openFftEditor() {
    if (fftOverlay) fftOverlay.remove();
    const ov = document.createElement('div');
    ov.className = 's2-overlay';
    const box = document.createElement('div');
    box.className = 's2-overlay-box';
    box.innerHTML = '<div class="s2-panel-head"><span class="s2-panel-title">WAVETABLE FFT EDITOR · USER BANK</span></div>';
    const apply = () => {
      engine.setUserWavetableHarmonics(harmA, harmB);
      for (let i = 0; i < oscDisplays.length; i++) oscDisplays[i]();
    };
    const canvases = [];
    const mkEditor = (label, arr) => {
      const lbl = document.createElement('div');
      lbl.className = 's2-micro-lbl';
      lbl.textContent = label;
      box.appendChild(lbl);
      const cv = document.createElement('canvas');
      cv.width = 320;
      cv.height = 110;
      cv.className = 's2-fft-canvas';
      cv.style.touchAction = 'none';
      const draw = () => {
        const c = cv.getContext('2d');
        c.fillStyle = '#1b2229';
        c.fillRect(0, 0, cv.width, cv.height);
        const bw = cv.width / FFT_BINS;
        for (let i = 0; i < FFT_BINS; i++) {
          const bh = arr[i] * (cv.height - 6);
          c.fillStyle = i === 0 ? '#c8dd40' : '#75c240';
          c.fillRect(i * bw + 1, cv.height - bh, bw - 2, bh);
        }
      };
      let down = false;
      const setAt = (e) => {
        const r = cv.getBoundingClientRect();
        const i = Math.max(0, Math.min(FFT_BINS - 1, Math.floor(((e.clientX - r.left) / r.width) * FFT_BINS)));
        arr[i] = Math.max(0, Math.min(1, 1 - (e.clientY - r.top) / r.height));
        if (arr[i] < 0.03) arr[i] = 0;
        draw();
      };
      cv.addEventListener('pointerdown', (e) => {
        down = true;
        cv.setPointerCapture(e.pointerId);
        setAt(e);
      });
      cv.addEventListener('pointermove', (e) => {
        if (down) setAt(e);
      });
      const up = () => {
        if (down) apply();
        down = false;
      };
      cv.addEventListener('pointerup', up);
      cv.addEventListener('pointercancel', up);
      box.appendChild(cv);
      canvases.push(draw);
      draw();
    };
    mkEditor('FRAME 1 HARMONICS (WT POS 0%) — drag to draw bins 1–32', harmA);
    mkEditor('FRAME 16 HARMONICS (WT POS 100%)', harmB);
    const btns = document.createElement('div');
    btns.className = 's2-clip-edit';
    const shapes = {
      SAW: (i) => 1 / (i + 1),
      SQUARE: (i) => (i % 2 === 0 ? 1 / (i + 1) : 0),
      SINE: (i) => (i === 0 ? 1 : 0),
      ORGAN: (i) => ([0, 1, 2, 3, 5, 7].includes(i) ? 0.8 - i * 0.07 : 0),
      FORMANT: (i) => Math.exp(-Math.pow((i - 9) * 0.3, 2)) + 0.4 / (i + 1),
      RANDOM: () => Math.random() * Math.random(),
    };
    let target = harmA;
    const tgt = document.createElement('button');
    tgt.type = 'button';
    tgt.className = 's2-toggle is-cyan is-active';
    tgt.textContent = 'FILL: FRAME 1';
    tgt.addEventListener('click', () => {
      target = target === harmA ? harmB : harmA;
      tgt.textContent = target === harmA ? 'FILL: FRAME 1' : 'FILL: FRAME 16';
    });
    btns.appendChild(tgt);
    Object.keys(shapes).forEach((name) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 's2-toggle';
      b.textContent = name;
      b.addEventListener('click', () => {
        for (let i = 0; i < FFT_BINS; i++) target[i] = Math.max(0, Math.min(1, shapes[name](i)));
        canvases.forEach((d) => d());
        apply();
      });
      btns.appendChild(b);
    });
    const close = document.createElement('button');
    close.type = 'button';
    close.className = 's2-toggle s2-map-done';
    close.textContent = 'DONE';
    close.addEventListener('click', () => {
      ov.remove();
      fftOverlay = null;
    });
    btns.appendChild(close);
    box.appendChild(btns);
    ov.appendChild(box);
    document.body.appendChild(ov);
    fftOverlay = ov;
    apply();
  }

  // --- RECORD / EXPORT ---
  const recCard = document.createElement('section');
  recCard.className = 's2-panel s2-rec-panel';
  recCard.dataset.section = 'rec';
  recCard.innerHTML = '<div class="s2-panel-head"><span class="s2-panel-title">RECORD &amp; EXPORT</span></div>';
  const recBar = document.createElement('div');
  recBar.className = 's2-clip-edit s2-rec-bar';
  const recBtn = document.createElement('button');
  recBtn.type = 'button';
  recBtn.className = 's2-toggle s2-rec-btn';
  recBtn.textContent = '● REC';
  const recTime = document.createElement('span');
  recTime.className = 's2-step-val s2-rec-time';
  recTime.textContent = '0:00.0';
  recBar.appendChild(recBtn);
  recBar.appendChild(recTime);
  recBar.appendChild(makeToggle(PARAM_ID.PATTERN_PLAY, 'PLAY PATTERN', 'is-cyan'));
  recCard.appendChild(recBar);

  const bounceBar = document.createElement('div');
  bounceBar.className = 's2-clip-edit s2-rec-bar';
  const barsSel = document.createElement('select');
  barsSel.className = 's2-select';
  barsSel.setAttribute('aria-label', 'Bounce length');
  [1, 2, 4, 8, 16].forEach((n) => {
    const o = document.createElement('option');
    o.value = String(n);
    o.textContent = `${n} bar${n > 1 ? 's' : ''}`;
    if (n === 4) o.selected = true;
    barsSel.appendChild(o);
  });
  const bounceBtn = document.createElement('button');
  bounceBtn.type = 'button';
  bounceBtn.className = 's2-toggle s2-bounce-btn';
  bounceBtn.textContent = 'BOUNCE PATTERN → WAV';
  bounceBtn.title = 'Render the current pattern offline, with a one-bar tail';
  const midiBtn = document.createElement('button');
  midiBtn.type = 'button';
  midiBtn.className = 's2-toggle s2-midi-btn';
  midiBtn.textContent = 'EXPORT CLIP → MIDI';
  bounceBar.appendChild(barsSel);
  bounceBar.appendChild(bounceBtn);
  bounceBar.appendChild(midiBtn);
  recCard.appendChild(bounceBar);

  const recStatus = document.createElement('div');
  recStatus.className = 's2-import-status';
  recCard.appendChild(recStatus);
  const takeList = document.createElement('div');
  takeList.className = 's2-take-list';
  recCard.appendChild(takeList);
  const takesEmpty = document.createElement('div');
  takesEmpty.className = 's2-knob-menu-empty';
  takesEmpty.textContent = 'No takes yet. Record what you play, or bounce the pattern.';
  takeList.appendChild(takesEmpty);

  const fmtTime = (sec) => `${Math.floor(sec / 60)}:${(sec % 60).toFixed(1).padStart(4, '0')}`;
  const saveBlob = (blob, name) => {
    const a = document.createElement('a');
    a.href = URL.createObjectURL(blob);
    a.download = name;
    document.body.appendChild(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(a.href), 4000);
  };
  let takeCount = 0;
  function addTake(kind, audio) {
    if (!audio || audio.l.length === 0) {
      recStatus.textContent = 'Nothing was recorded.';
      return;
    }
    takeCount++;
    takesEmpty.style.display = 'none';
    const sec = audio.l.length / audio.sampleRate;
    const blob = encodeWav(audio.l, audio.r, audio.sampleRate);
    const url = URL.createObjectURL(blob);
    const row = document.createElement('div');
    row.className = 's2-take';
    const name = document.createElement('input');
    name.type = 'text';
    name.className = 's2-num-input s2-take-name';
    name.value = `${kind} ${takeCount}`;
    name.setAttribute('aria-label', 'Take name');
    const info = document.createElement('span');
    info.className = 's2-micro-lbl';
    info.textContent = `${fmtTime(sec)} · ${(blob.size / 1048576).toFixed(1)} MB`;
    const cv = document.createElement('canvas');
    cv.width = 300;
    cv.height = 40;
    cv.className = 's2-take-wave';
    const c = cv.getContext('2d');
    c.fillStyle = '#1b2229';
    c.fillRect(0, 0, cv.width, cv.height);
    c.strokeStyle = '#75c240';
    c.beginPath();
    const step = audio.l.length / cv.width;
    const hop = Math.max(1, Math.floor(step / 64));
    for (let x = 0; x < cv.width; x++) {
      let pk = 0;
      const i1 = Math.min(audio.l.length, Math.floor((x + 1) * step));
      for (let i = Math.floor(x * step); i < i1; i += hop) pk = Math.max(pk, Math.abs(audio.l[i]));
      c.moveTo(x + 0.5, 20 - pk * 19);
      c.lineTo(x + 0.5, 20 + pk * 19 + 1);
    }
    c.stroke();
    const player = document.createElement('audio');
    player.controls = true;
    player.src = url;
    player.className = 's2-take-player';
    const dl = document.createElement('button');
    dl.type = 'button';
    dl.className = 's2-toggle is-cyan s2-take-export';
    dl.textContent = 'EXPORT WAV';
    const toTl = document.createElement('button');
    toTl.type = 'button';
    toTl.className = 's2-toggle s2-take-to-timeline';
    toTl.textContent = '→ ARRANGE';
    toTl.title = 'Save this take to the library and place it on an audio track at the playhead';
    toTl.addEventListener('click', () => {
      arrange.addAudio(name.value.trim() || 'Take', audio).then((it) => (recStatus.textContent = it ? 'Placed on the arrangement and saved to the library.' : 'Could not place the take.'));
    });
    const toLib = document.createElement('button');
    toLib.type = 'button';
    toLib.className = 's2-toggle s2-take-to-library';
    toLib.textContent = 'SAVE';
    toLib.title = 'Save this take to the library';
    toLib.addEventListener('click', () => {
      const chans = audio.r ? [audio.l, audio.r] : [audio.l];
      dawLib.addSample(name.value.trim() || 'Take', chans, audio.sampleRate, { tags: ['Recording'] }).then(() => (recStatus.textContent = 'Saved to the library.'));
    });
    dl.addEventListener('click', () => saveBlob(blob, (name.value.trim() || 'take').replace(/[^A-Za-z0-9_\- ]+/g, '_') + '.wav'));
    const del = document.createElement('button');
    del.type = 'button';
    del.className = 's2-step-btn';
    del.textContent = '×';
    del.setAttribute('aria-label', 'Delete take');
    del.addEventListener('click', () => {
      URL.revokeObjectURL(url);
      row.remove();
      if (!takeList.querySelector('.s2-take')) takesEmpty.style.display = '';
    });
    const top = document.createElement('div');
    top.className = 's2-take-top';
    top.appendChild(name);
    top.appendChild(info);
    top.appendChild(toTl);
    top.appendChild(toLib);
    top.appendChild(dl);
    top.appendChild(del);
    row.appendChild(top);
    row.appendChild(cv);
    row.appendChild(player);
    takeList.insertBefore(row, takeList.firstChild);
    recStatus.textContent = `${name.value} ready (${fmtTime(sec)}).`;
  }
  let recTimer = null;
  recBtn.addEventListener('click', () => {
    if (engine.isRecording()) {
      clearInterval(recTimer);
      recBtn.classList.remove('is-active');
      recBtn.textContent = '● REC';
      addTake('Take', engine.stopRecording());
      return;
    }
    engine
      .startRecording()
      .then(() => {
        recBtn.classList.add('is-active');
        recBtn.textContent = '■ STOP';
        recStatus.textContent = 'Recording the synth output…';
        recTimer = setInterval(() => {
          recTime.textContent = fmtTime(engine.getRecordingSeconds());
        }, 100);
      })
      .catch((err) => {
        recStatus.textContent = 'Could not record: ' + (err && err.message ? err.message : err);
      });
  });
  bounceBtn.addEventListener('click', () => {
    recStatus.textContent = 'Bouncing…';
    setTimeout(() => {
      try {
        addTake('Bounce', engine.bouncePattern(Number(barsSel.value), 1));
      } catch (err) {
        recStatus.textContent = 'Could not bounce: ' + (err && err.message ? err.message : err);
      }
    }, 30);
  });
  midiBtn.addEventListener('click', () => {
    recStatus.textContent = seqUi.exportMidi() ? 'Exported the clip as a MIDI file' : 'The clip is empty. Add notes on the ARP / CLIP page first.';
  });
  pageRow.appendChild(recCard);

  // --- GLOBAL (reference-style panes) ---
  const globalCard = document.createElement('section');
  globalCard.className = 's2-panel s2-global-panel';
  globalCard.dataset.section = 'global';
  globalCard.innerHTML = '<div class="s2-panel-head"><span class="s2-panel-title">GLOBAL</span></div>';
  const globalGrid = document.createElement('div');
  globalGrid.className = 's2-gl-grid';
  const glPane = (title, area) => {
    const pane = document.createElement('div');
    pane.className = 's2-gl-pane s2-gl-' + area;
    const t = document.createElement('div');
    t.className = 's2-gl-title';
    t.textContent = title;
    const body = document.createElement('div');
    body.className = 's2-gl-body';
    pane.appendChild(t);
    pane.appendChild(body);
    globalGrid.appendChild(pane);
    return body;
  };
  const glPref = (body, id, label) => {
    const b = makeToggle(id, label, 'is-cyan');
    b.classList.add('s2-gl-pref');
    body.appendChild(b);
  };
  const glField = (body, label, control) => {
    const row = document.createElement('div');
    row.className = 's2-gl-field';
    const l = document.createElement('span');
    l.className = 's2-gl-field-lbl';
    l.textContent = label;
    row.appendChild(l);
    row.appendChild(control);
    body.appendChild(row);
  };

  const glVoicing = glPane('VOICING', 'voicing');
  glPref(glVoicing, PARAM_ID.MONO, 'MONO');
  glPref(glVoicing, PARAM_ID.LEGATO, 'LEGATO');
  glPref(glVoicing, PARAM_ID.PORTA_ALWAYS, 'PORTA ALWAYS');
  mountParamFader(glVoicing, PARAM_ID.GLIDE_MS, { label: 'PORTA', color: '#2ba6e1' });
  mountParamFader(glVoicing, PARAM_ID.POLY, { label: 'POLY', color: '#2ba6e1' });
  mountParamFader(glVoicing, PARAM_ID.VELO_AMP, { label: 'VELO > AMP', color: '#2ba6e1' });
  glPref(glVoicing, PARAM_ID.LIMIT_SAME_NOTE, 'LIMIT SAME NOTE POLY TO 1');
  const glStealSel = makeSelect(PARAM_ID.STEAL_PRIORITY, STEAL_PRIORITY_NAMES, 's2-full-sel');
  glStealSel.setAttribute('aria-label', 'Voice steal priority');
  glField(glVoicing, 'STEAL PRIORITY', glStealSel);

  // TUNING mirrors the keyboard dock (TRANSPOSE / KEY / SCALE)
  const glTuning = glPane('TUNING', 'tuning');
  const glTuneDock = (sel) => {
    const dock = document.querySelector('.kb-tune-grp');
    return dock ? dock.querySelector(sel) : null;
  };
  const glTrStep = document.createElement('div');
  glTrStep.className = 's2-stepper';
  const glTrVal = document.createElement('span');
  glTrVal.className = 's2-step-val';
  const glTrBtn = (text, dir) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 's2-step-btn';
    b.textContent = text;
    b.setAttribute('aria-label', dir > 0 ? 'Global transpose up' : 'Global transpose down');
    b.addEventListener('click', () => {
      const dockBtn = glTuneDock(`[aria-label="Transpose ${dir > 0 ? 'up' : 'down'}"]`);
      if (dockBtn) dockBtn.click();
      else {
        const cur = engine.getKeyboardTuning().transpose;
        engine.setKeyboardTuning({ transpose: Math.max(-24, Math.min(24, cur + dir)) });
      }
      syncGlTune();
    });
    return b;
  };
  glTrStep.appendChild(glTrBtn('-', -1));
  glTrStep.appendChild(glTrVal);
  glTrStep.appendChild(glTrBtn('+', 1));
  glField(glTuning, 'TRANSPOSE', glTrStep);
  const glTuneSelect = (name, prop) => {
    const sel = document.createElement('select');
    sel.className = 's2-select';
    sel.setAttribute('aria-label', 'Global ' + name.toLowerCase());
    sel.addEventListener('change', () => {
      const dockSel = glTuneDock(`select[aria-label="${name}"]`);
      if (dockSel) {
        dockSel.value = sel.value;
        dockSel.dispatchEvent(new Event('change', { bubbles: true }));
      } else {
        engine.setKeyboardTuning({ [prop]: Number(sel.value) });
      }
      syncGlTune();
    });
    return sel;
  };
  const glKeySel = glTuneSelect('Key', 'key');
  const glScaleSel = glTuneSelect('Scale', 'scale');
  glField(glTuning, 'KEY', glKeySel);
  glField(glTuning, 'SCALE', glScaleSel);
  function syncGlTune() {
    const t = engine.getKeyboardTuning();
    glTrVal.textContent = (t.transpose > 0 ? '+' : '') + t.transpose;
    const pairs = [[glKeySel, 'Key', t.key], [glScaleSel, 'Scale', t.scale]];
    for (let i = 0; i < pairs.length; i++) {
      const dockSel = glTuneDock(`select[aria-label="${pairs[i][1]}"]`);
      if (dockSel && pairs[i][0].options.length !== dockSel.options.length) pairs[i][0].innerHTML = dockSel.innerHTML;
      pairs[i][0].value = String(pairs[i][2]);
    }
  }
  const glTuneWatch = (e) => {
    if (e.target && e.target.closest && e.target.closest('.kb-tune-grp, .synth-subtab-btn')) setTimeout(syncGlTune, 0);
  };
  document.addEventListener('click', glTuneWatch);
  document.addEventListener('change', glTuneWatch);
  setTimeout(syncGlTune, 0);

  const glUnison = glPane('VOICE CONTROL · UNISON', 'unison');
  for (let o = 0; o < 3; o++) {
    const row = document.createElement('div');
    row.className = 's2-gl-uni-row';
    const head = document.createElement('div');
    head.className = 's2-mix-head';
    const led = makeLedButton(oscParam(o, 0), `Enable OSC ${'ABC'[o]}`);
    head.appendChild(led);
    head.classList.add('is-clickable');
    head.addEventListener('click', (e) => {
      if (e.target !== led) led.click();
    });
    const nm = document.createElement('span');
    nm.textContent = 'OSC ' + 'ABC'[o];
    head.appendChild(nm);
    row.appendChild(head);
    const step = makeStepper(oscParam(o, 7), 1, 8);
    step.classList.add('s2-unison-counter');
    step.title = 'Unison voices';
    row.appendChild(step);
    const faders = document.createElement('div');
    faders.className = 's2-gl-uni-faders';
    mountParamFader(faders, oscParam(o, 8), { label: 'DETUNE', color: '#75c240' });
    mountParamFader(faders, oscParam(o, 9), { label: 'BLEND', color: '#75c240' });
    mountParamFader(faders, oscParam(o, 10), { label: 'WIDTH', color: '#75c240' });
    row.appendChild(faders);
    glUnison.appendChild(row);
  }

  const glMaster = glPane('MASTER', 'master');
  mountParamFader(glMaster, PARAM_ID.MASTER_GAIN, { label: 'MAIN', color: '#2ba6e1' });
  mountParamFader(glMaster, PARAM_ID.BPM, { label: 'BPM', color: '#2ba6e1' });
  mountParamFader(glMaster, PARAM_ID.FX_MONO_BELOW_HZ, { label: 'MONO <', color: '#2ba6e1' });
  glPref(glMaster, PARAM_ID.FILTER_SERIES, 'FILTERS IN SERIES');
  glPref(glMaster, PARAM_ID.DISABLE_SMOOTHING, 'DISABLE SMOOTHING');

  globalCard.appendChild(globalGrid);
  const globalNote = document.createElement('div');
  globalNote.className = 's2-import-status';
  globalNote.textContent = 'Patch save, init, import and export are under MENU.';
  globalCard.appendChild(globalNote);
  pageRow.appendChild(globalCard);
  const dawLib = createDawLibrary(engine);
  const arrangeCard = document.createElement('section');
  arrangeCard.className = 's2-panel s2-arrange-panel';
  arrangeCard.dataset.section = 'arrange';
  const arrange = mountArrange(arrangeCard, engine, { lib: dawLib, goTab: (t) => setSubTab(t) });
  pageRow.appendChild(arrangeCard);
  globalCard.insertBefore(arrange.projectControls(), globalNote);

  // --- MIXER ---
  // Horizontal fader bound to a param: drag sideways, double-tap resets, long-press opens the knob menu
  function mountParamFader(parent, id, opts) {
    const o = opts || {};
    const meta = PARAM_META[id] || { name: `P${id}`, min: 0, max: 1, default: 0, unit: '', log: false };
    const isLog = !!meta.log && meta.min > 0 && meta.max > meta.min;
    const clamp01 = (t) => Math.max(0, Math.min(1, t));
    const toNorm = (v) => {
      const cv = Math.max(meta.min, Math.min(meta.max, v));
      return isLog ? Math.log(cv / meta.min) / Math.log(meta.max / meta.min) : (cv - meta.min) / (meta.max - meta.min || 1);
    };
    const fromNorm = (t) => {
      const ct = clamp01(t);
      return isLog ? meta.min * Math.pow(meta.max / meta.min, ct) : meta.min + ct * (meta.max - meta.min);
    };
    const bipolar = meta.min < 0 && meta.max > 0;
    const fmt =
      o.format ||
      ((v) => {
        if (bipolar && !meta.unit) {
          const n = Math.round(v * 100);
          return n === 0 ? 'C' : Math.abs(n) + (n < 0 ? 'L' : 'R');
        }
        if (meta.unit === '%') return Math.round(v * 100) + '%';
        if (meta.unit === 'Hz') return v >= 1000 ? (v / 1000).toFixed(2) + 'k' : Math.round(v) + 'Hz';
        if (meta.unit === 'ms') return Math.round(v) + 'ms';
        return Math.abs(meta.max - meta.min) >= 10 ? v.toFixed(1) : v.toFixed(2);
      });

    const el = document.createElement('div');
    el.className = 'knob-widget s2-hfader';
    el.dataset.paramId = String(id);
    el.style.setProperty('--knob-accent', o.color || '#75c240');
    const canMod = isModDest(id);
    if (canMod) el.classList.add('is-mod-dest');
    const label = o.label || meta.name;
    const lbl = document.createElement('span');
    lbl.className = 's2-hfader-label';
    lbl.textContent = label;
    const track = document.createElement('div');
    track.className = 's2-hfader-track';
    track.tabIndex = 0;
    track.setAttribute('role', 'slider');
    track.setAttribute('aria-label', meta.name);
    track.setAttribute('aria-orientation', 'horizontal');
    track.setAttribute('aria-valuemin', String(meta.min));
    track.setAttribute('aria-valuemax', String(meta.max));
    track.title = `${meta.name}: drag, double-tap to reset, hold for menu`;
    const slot = document.createElement('div');
    slot.className = 's2-hfader-slot';
    const fill = document.createElement('div');
    fill.className = 's2-hfader-fill';
    const mod = document.createElement('div');
    mod.className = 's2-hfader-mod';
    const dot = document.createElement('div');
    dot.className = 's2-hfader-dot';
    const thumb = document.createElement('div');
    thumb.className = 's2-hfader-thumb';
    const valEl = document.createElement('span');
    valEl.className = 's2-hfader-val';
    slot.appendChild(fill);
    slot.appendChild(mod);
    slot.appendChild(thumb);
    slot.appendChild(dot);
    track.appendChild(slot);
    track.appendChild(valEl);
    el.appendChild(lbl);
    el.appendChild(track);
    parent.appendChild(el);

    let modDepth = 0;
    let modLive = null;
    const render = () => {
      const v = engine.getParam(id);
      const t = toNorm(v);
      const anchor = bipolar ? toNorm(0) : 0;
      fill.style.left = Math.min(anchor, t) * 100 + '%';
      fill.style.width = Math.abs(t - anchor) * 100 + '%';
      thumb.style.setProperty('--t', String(t));
      valEl.textContent = fmt(v);
      track.setAttribute('aria-valuenow', String(v));
      track.setAttribute('aria-valuetext', valEl.textContent);
      if (Math.abs(modDepth) > 0.002) {
        const m = clamp01(t + modDepth);
        mod.style.display = '';
        mod.style.left = Math.min(t, m) * 100 + '%';
        mod.style.width = Math.abs(m - t) * 100 + '%';
        if (modLive !== null && Number.isFinite(modLive)) {
          dot.style.display = '';
          dot.style.left = toNorm(modLive) * 100 + '%';
        } else dot.style.display = 'none';
      } else {
        mod.style.display = 'none';
        dot.style.display = 'none';
      }
    };

    let drag = null;
    let lastTap = 0;
    let pressTimer = null;
    const clearPress = () => {
      if (pressTimer) clearTimeout(pressTimer);
      pressTimer = null;
    };
    const endDrag = () => {
      clearPress();
      drag = null;
      track.classList.remove('is-dragging');
    };
    track.addEventListener('pointerdown', (e) => {
      if (e.pointerType === 'mouse' && e.button !== 0) return;
      const now = performance.now();
      const dbl = now - lastTap < 300;
      lastTap = dbl ? 0 : now;
      if (dbl || e.ctrlKey || e.metaKey || e.altKey) {
        e.preventDefault();
        endDrag();
        lastTap = 0;
        engine.pushUndo();
        engine.setParam(id, meta.default, false);
        render();
        return;
      }
      drag = {
        pid: e.pointerId,
        x: e.clientX,
        w: track.clientWidth || 1,
        norm: toNorm(engine.getParam(id)),
        moved: false,
      };
      try {
        track.setPointerCapture(e.pointerId);
      } catch (_) {}
      clearPress();
      pressTimer = setTimeout(() => {
        pressTimer = null;
        if (!drag || drag.moved) return;
        endDrag();
        lastTap = 0;
        openKnobMenu(id, track);
      }, 520);
    });
    track.addEventListener('pointermove', (e) => {
      if (!drag || e.pointerId !== drag.pid) return;
      const dx = e.clientX - drag.x;
      if (!drag.moved) {
        if (Math.abs(dx) < 4) return;
        drag.moved = true;
        clearPress();
        engine.pushUndo();
        track.classList.add('is-dragging');
      }
      e.preventDefault();
      const d = dx / (drag.w * (e.shiftKey ? 5 : 1));
      engine.setParam(id, fromNorm(drag.norm + d), false);
      render();
    });
    track.addEventListener('pointerup', endDrag);
    track.addEventListener('pointercancel', endDrag);
    track.addEventListener('contextmenu', (e) => {
      e.preventDefault();
      if (e.pointerType === 'touch') return;
      endDrag();
      openKnobMenu(id, track);
    });
    track.addEventListener('keydown', (e) => {
      const dir = e.key === 'ArrowRight' || e.key === 'ArrowUp' ? 1 : e.key === 'ArrowLeft' || e.key === 'ArrowDown' ? -1 : 0;
      if (!dir) return;
      e.preventDefault();
      engine.setParam(id, fromNorm(toNorm(engine.getParam(id)) + dir * (e.shiftKey ? 0.002 : 0.02)), true);
      render();
    });

    const inst = {
      el,
      setValue: render,
      setModulation: (depth, live, color) => {
        modDepth = Number.isFinite(depth) ? depth : 0;
        modLive = live;
        if (color) el.style.setProperty('--mod-color', color);
        render();
      },
    };
    if (!knobRegistry.has(id)) knobRegistry.set(id, []);
    knobRegistry.get(id).push(inst);
    registerSync(id, render);
    render();
    return inst;
  }

  const mixPage = buildMixPage(pageCtx);
  pageRow.appendChild(mixPage.el);

  // --- ARP + CLIP (the reference synth modules) ---
  const seqUi = mountSeqUi(pageRow, engine, { mountParamKnob });
  mountLibrary(seqUi, engine);

  // ==========================================================
  // ROW 3: FX RACK + LIVE OSCILLOSCOPE + 12-SLOT MOD MATRIX
  // ==========================================================
  const lowerRow = document.createElement('div');
  lowerRow.className = 'synth-lower-row';
  pageArea.appendChild(lowerRow);

  // --- FX RACK + SCOPE (see ui-fx.js) ---
  const fxRack = mountFxRack(lowerRow, {
    engine,
    registerSync,
    mountParamKnob,
    makeSelect,
    makeToggle,
    makeStepper,
    markModDest,
    openEq: () => {
      const app = window.__BASS_SYNTH_APP__;
      if (app && typeof app.setView === 'function') app.setView('eq');
    },
  });
  const scopeCanvas = fxRack.scopeCanvas;

  const drawScope = (telemetry) => {
    const ctx = scopeCanvas.getContext('2d');
    if (!ctx) return;
    const w = scopeCanvas.width;
    const h = scopeCanvas.height;
    ctx.fillStyle = '#141a1e';
    ctx.fillRect(0, 0, w, h);
    ctx.strokeStyle = 'rgba(117, 194, 64, 0.15)';
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(0, h * 0.5);
    ctx.lineTo(w, h * 0.5);
    ctx.stroke();

    if (!telemetry || telemetry.length < 768) return;
    ctx.beginPath();
    for (let i = 0; i < 128; i++) {
      const s = Math.max(-1, Math.min(1, telemetry[640 + i]));
      const x = (i / 127) * w;
      const y = h * 0.5 - s * (h * 0.44);
      if (i === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    }
    ctx.strokeStyle = '#75c240';
    ctx.lineWidth = 1.6;
    ctx.stroke();
  };
  drawScope(null);

  const matrixPage = buildMatrixPage(pageCtx);
  lowerRow.appendChild(matrixPage.el);
  const syncMatrixRows = matrixPage.sync;

  function sourceLevel(src, telemetry) {
    let v = NaN;
    if (src >= 1 && src <= 3) v = telEnv(telemetry, src - 1);
    else if (src === 14) v = telEnv(telemetry, 3);
    else if (src >= 4 && src <= 7) v = telLfoY(telemetry, src - 4);
    else if (src >= 15 && src <= 20) v = telLfoY(telemetry, src - 11);
    else if (src >= 8 && src <= 11) v = engine.getParam(macroParam(src - 8));
    else if (src >= 21 && src <= 24) v = engine.getParam(macroParam(src - 17));
    else if (src === 12) v = 0.85;
    return Number.isFinite(v) ? v : 0;
  }

  function updateKnobModRings(telemetry) {
    const accumDepth = {};
    const accumLive = {};
    const accumColor = {};

    for (let slot = 0; slot < MOD_SLOT_COUNT; slot++) {
      const src = Math.round(engine.getParam(matrixParam(slot, 0)));
      const targetId = Math.round(engine.getParam(matrixParam(slot, 1)));
      const amt = engine.getParam(matrixParam(slot, 2));
      if (!src || !targetId || Math.abs(amt) < 0.002) continue;
      if (engine.getParam(matrixParam(slot, 4)) >= 0.5) continue;
      const bip = engine.getParam(matrixParam(slot, 3)) >= 0.5;

      accumDepth[targetId] = (accumDepth[targetId] || 0) + amt;
      accumColor[targetId] = accumColor[targetId] && accumColor[targetId] !== MOD_SOURCE_COLORS[src]
        ? '#eefdff'
        : MOD_SOURCE_COLORS[src];
      const srcVal = sourceLevel(src, telemetry);
      accumLive[targetId] = (accumLive[targetId] || 0) + (bip ? srcVal * 2 - 1 : srcVal) * amt;
    }

    knobRegistry.forEach((knobs, pid) => {
      const meta = PARAM_META[pid];
      const depth = accumDepth[pid] || 0;
      if (!meta || Math.abs(depth) <= 0.002) {
        for (let i = 0; i < knobs.length; i++) knobs[i].setModulation(0, null);
        return;
      }
      const base = engine.getParam(pid);
      const live = accumLive[pid];
      let liveAbs;
      if (meta.log && meta.min > 0) {
        const baseNorm = Math.log(base / meta.min) / Math.log(meta.max / meta.min);
        const modNorm = Math.max(0, Math.min(1, baseNorm + live));
        liveAbs = meta.min * Math.pow(meta.max / meta.min, modNorm);
      } else {
        const span = meta.max - meta.min;
        liveAbs = Math.max(meta.min, Math.min(meta.max, base + live * span));
      }
      for (let i = 0; i < knobs.length; i++) knobs[i].setModulation(depth, liveAbs, accumColor[pid]);
    });
    for (let i = 0; i < switchRegistry.length; i++) {
      const w = switchRegistry[i];
      w.apply();
      const pid = w.getId();
      const on = Math.abs(accumDepth[pid] || 0) > 0.002;
      const col = on ? accumColor[pid] : '';
      if (w.col === col) continue;
      w.col = col;
      w.el.classList.toggle('has-mod', on);
      if (on) w.el.style.setProperty('--mod-color', col);
      else w.el.style.removeProperty('--mod-color');
    }
  }

  function syncAll() {
    bulkSync = true;
    try {
      paramControls.forEach((fns) => {
        for (let i = 0; i < fns.length; i++) fns[i]();
      });
    } finally {
      bulkSync = false;
    }
    for (let i = 0; i < oscDisplays.length; i++) oscDisplays[i]();
    drawFilterCanvas();
    drawEnvCanvas();
    drawLfoCanvas();
    fxRack.sync();
    syncMatrixRows();
    updateKnobModRings(engine.getTelemetry());
  }

  function renderFrame(telemetry) {
    const t = telemetry || engine.getTelemetry();
    drawEnvCanvas(t);
    drawLfoCanvas(t);
    drawScope(t);
    seqUi.renderFrame(t);
    fxRack.renderFrame(t);
    updateKnobModRings(t);
  }

  engine.on('param', (id) => {
    const fns = paramControls.get(id);
    if (fns) {
      for (let i = 0; i < fns.length; i++) fns[i]();
    }
    if ((id >= 800 && id <= 1055) || (id >= 3000 && id <= 3319)) {
      syncMatrixRows();
      updateKnobModRings(engine.getTelemetry());
    }
  });
  engine.on('refresh', syncAll);
  engine.on('preset', syncAll);

  syncAll();

  return {
    arrange,
    dawLib,
    syncAll,
    renderFrame,
    setSubTab,
    seqUi,
    onViewChange,
    navEl: subTabBar,
    modHooks: { markModDest, registerModKnob },
  };
}
