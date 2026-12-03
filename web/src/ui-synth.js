// Serum 2-Inspired Bass Synthesizer UI (OSC A/B/C, Sub, Noise, Dual Filters, Mixer, Arp + Clip,
// Macros 1-8, ENV 1-4, LFO 1-10, 32-Slot Mod Matrix with long-press mapping, reorderable FX Rack)

import { mountTimeline } from './ui-timeline.js';
import { createContentLibrary, openContentBrowser, contentNoteName } from './content-packs.js';
import {
  PARAM_ID,
  PARAM_META,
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
  LFO_MODE_NAMES,
  LFO_SHAPE_NAMES,
  LFO_TRIG_NAMES,
  LFO_SYNC_DIV_NAMES,
  DIST_TYPE_NAMES,
  MOD_SOURCE_NAMES,
  MOD_SOURCE_SHORT,
  MOD_SOURCE_COLORS,
  MOD_SLOT_COUNT,
  MOD_SOURCE_ORDER,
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
  lfoPointParam,
  clipParam,
  MOD_DEST_IDS,
  modDestName,
  isModDest,
  oscParam,
  envParam,
  lfoParam,
  lfoExtParam,
  lfoAuxParam,
  LFO_DIRECTION_NAMES,
  LFO_TRIPDOT_NAMES,
  matrixParam,
  freqToNorm,
  normToFreq,
  createKnob,
} from './params.js';
import { encodeWav, encodeMidiClip } from './audio-engine.js';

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
    return wrap;
  }

  // --- Modulation mapping: arm a source, then drag knobs to set depth ---
  let armedSource = 0;
  const armListeners = [];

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

  function findFreeSlot() {
    for (let s = 0; s < MOD_SLOT_COUNT; s++) {
      if (
        Math.round(engine.getParam(matrixParam(s, 0))) === 0 ||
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
    engine.setParam(PARAM_ID.MOD_SLOT_OUTPUT_BASE + s, 1, false);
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
        showMapToast('All 32 matrix slots are in use');
        return false;
      }
      engine.setParam(matrixParam(s, 0), src, false);
      engine.setParam(matrixParam(s, 1), destId, false);
      engine.setParam(matrixParam(s, 3), 0, false);
      engine.setParam(matrixParam(s, 4), 0, false);
      engine.setParam(matrixParam(s, 5), 0, false);
      engine.setParam(matrixParam(s, 6), 0, false);
    }
    engine.setParam(matrixParam(s, 2), depth, false);
    return true;
  }

  function armSource(src) {
    armedSource = armedSource === src ? 0 : src;
    root.classList.toggle('is-mapping', armedSource > 0);
    root.style.setProperty('--map-color', MOD_SOURCE_COLORS[armedSource] || '#2ba6e1');
    closeKnobMenu();
    for (let i = 0; i < armListeners.length; i++) armListeners[i]();
    updateKnobModRings(engine.getTelemetry());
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
    const el = document.elementFromPoint(x, y);
    return el && el.closest ? el.closest('.knob-widget.is-mod-dest') : null;
  }

  // Long-press arms the source; dragging it onto a knob assigns it (Serum-style drag and drop)
  function bindLongPress(el, src) {
    let timer = null;
    let fired = false;
    let start = null;
    let ghost = null;
    let hover = null;
    const cancel = () => {
      if (timer) clearTimeout(timer);
      timer = null;
    };
    const endDrag = () => {
      if (ghost) ghost.remove();
      ghost = null;
      if (hover) hover.classList.remove('is-drop-target');
      hover = null;
      root.classList.remove('is-dragging-source');
      start = null;
    };
    el.addEventListener('pointerdown', (e) => {
      fired = false;
      cancel();
      start = { x: e.clientX, y: e.clientY, id: e.pointerId };
      try {
        el.setPointerCapture(e.pointerId);
      } catch (_) {}
      timer = setTimeout(() => {
        fired = true;
        armSource(src);
      }, 480);
    });
    el.addEventListener('pointermove', (e) => {
      if (!start || e.pointerId !== start.id) return;
      if (!ghost) {
        if (Math.hypot(e.clientX - start.x, e.clientY - start.y) < 10) return;
        cancel();
        ghost = document.createElement('div');
        ghost.className = 's2-drag-ghost';
        ghost.textContent = MOD_SOURCE_SHORT[src];
        ghost.style.setProperty('--chip-color', MOD_SOURCE_COLORS[src]);
        document.body.appendChild(ghost);
        root.classList.add('is-dragging-source');
      }
      ghost.style.left = e.clientX + 'px';
      ghost.style.top = e.clientY + 'px';
      const t = dropTargetAt(e.clientX, e.clientY);
      if (t !== hover) {
        if (hover) hover.classList.remove('is-drop-target');
        hover = t;
        if (hover) hover.classList.add('is-drop-target');
      }
    });
    el.addEventListener('pointerup', (e) => {
      cancel();
      if (ghost) {
        fired = true;
        const t = dropTargetAt(e.clientX, e.clientY);
        const destId = t ? Number(t.dataset.paramId) : 0;
        endDrag();
        if (destId) {
          engine.pushUndo();
          const cur = getMapDepth(src, destId);
          if (setMapDepth(src, destId, Math.abs(cur) > 0.01 ? cur : 0.5)) {
            if (armedSource !== src) armSource(src);
            showMapToast(`${MOD_SOURCE_NAMES[src]} → ${modDestName(destId)}. Drag the knob to set depth.`);
          }
        }
      }
      start = null;
    });
    el.addEventListener('pointercancel', () => {
      cancel();
      endDrag();
    });
    el.addEventListener('contextmenu', (e) => e.preventDefault());
    el.addEventListener(
      'click',
      (e) => {
        if (fired) {
          e.stopImmediatePropagation();
          e.preventDefault();
          fired = false;
        }
      },
      true
    );
    el.classList.add('s2-mod-source');
    el.style.touchAction = 'none';
    el.title = 'Drag onto a knob to map, or long-press to arm';
    armListeners.push(() => el.classList.toggle('is-armed', armedSource === src));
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

  let toastTimer = null;
  function showMapToast(text) {
    mapHint.textContent = text;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(syncMapBar, 1800);
  }

  function openKnobMenu(id, anchor) {
    closeKnobMenu();
    const menu = document.createElement('div');
    menu.className = 's2-knob-menu';
    const title = document.createElement('div');
    title.className = 's2-knob-menu-title';
    title.textContent = modDestName(id);
    menu.appendChild(title);

    const canMod = isModDest(id);
    const meta0 = PARAM_META[id];
    const ctl = document.createElement('div');
    ctl.className = 's2-knob-menu-row';
    const ctlBtn = (text, fn, active) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 's2-toggle' + (active ? ' is-active' : '');
      b.textContent = text;
      b.addEventListener('click', fn);
      ctl.appendChild(b);
    };
    ctlBtn('RESET', () => {
      if (meta0) engine.setParam(id, meta0.default, true);
      closeKnobMenu();
    });
    ctlBtn('TYPE VALUE', () => {
      typeParamValue(id);
      closeKnobMenu();
    });
    ctlBtn(engine.isLocked(id) ? 'LOCKED' : 'LOCK', () => {
      engine.toggleLock(id);
      openKnobMenu(id, anchor);
    }, engine.isLocked(id));
    menu.appendChild(ctl);

    let any = false;
    for (let s = 0; canMod && s < MOD_SLOT_COUNT; s++) {
      const src = Math.round(engine.getParam(matrixParam(s, 0)));
      if (!src || Math.round(engine.getParam(matrixParam(s, 1))) !== id) continue;
      any = true;
      const row = document.createElement('div');
      row.className = 's2-knob-menu-row';
      const lbl = document.createElement('span');
      lbl.textContent = `${MOD_SOURCE_NAMES[src]}  ${Math.round(engine.getParam(matrixParam(s, 2)) * 100)}%`;
      lbl.style.color = MOD_SOURCE_COLORS[src];
      const mk = (text, k, label) => {
        const t = document.createElement('button');
        t.type = 'button';
        t.className = 's2-step-btn' + (engine.getParam(matrixParam(s, k)) >= 0.5 ? ' is-active' : '');
        t.textContent = text;
        t.title = label;
        t.setAttribute('aria-label', label);
        t.addEventListener('click', () => {
          engine.setParam(matrixParam(s, k), engine.getParam(matrixParam(s, k)) >= 0.5 ? 0 : 1, true);
          openKnobMenu(id, anchor);
        });
        return t;
      };
      row.appendChild(lbl);
      row.appendChild(mk('↔', 3, 'Bipolar'));
      row.appendChild(mk('B', 4, 'Bypass'));
      const del = document.createElement('button');
      del.type = 'button';
      del.className = 's2-step-btn';
      del.textContent = '×';
      del.setAttribute('aria-label', `Remove ${MOD_SOURCE_NAMES[src]} mapping`);
      del.addEventListener('click', () => {
        engine.pushUndo();
        clearSlot(s);
        openKnobMenu(id, anchor);
      });
      row.appendChild(del);
      menu.appendChild(row);
    }
    const acts = document.createElement('div');
    acts.className = 's2-knob-menu-row';
    if (any) {
      const all = document.createElement('button');
      all.type = 'button';
      all.className = 's2-toggle';
      all.textContent = 'REMOVE ALL';
      all.addEventListener('click', () => {
        engine.pushUndo();
        for (let s = 0; s < MOD_SLOT_COUNT; s++) {
          if (Math.round(engine.getParam(matrixParam(s, 1))) === id) clearSlot(s);
        }
        openKnobMenu(id, anchor);
      });
      acts.appendChild(all);
    }
    const learn = document.createElement('button');
    learn.type = 'button';
    learn.className = 's2-toggle';
    learn.textContent = 'MIDI LEARN';
    learn.addEventListener('click', () => {
      engine.startMidiLearn(id);
      closeKnobMenu();
      showMapToast(`Move a MIDI knob to control ${modDestName(id)}`);
    });
    acts.appendChild(learn);
    const unlearn = document.createElement('button');
    unlearn.type = 'button';
    unlearn.className = 's2-toggle';
    unlearn.textContent = 'CLEAR MIDI';
    unlearn.addEventListener('click', () => {
      engine.clearMidiLearn(id);
      closeKnobMenu();
    });
    acts.appendChild(unlearn);
    menu.appendChild(acts);
    if (!any && canMod) {
      const none = document.createElement('div');
      none.className = 's2-knob-menu-empty';
      none.textContent = 'No modulation yet. Pick a source:';
      menu.appendChild(none);
    }
    const chips = document.createElement('div');
    chips.className = 's2-knob-menu-chips';
    if (!canMod) chips.style.display = 'none';
    for (let oi = 0; oi < MOD_SOURCE_ORDER.length; oi++) {
      const src = MOD_SOURCE_ORDER[oi];
      const c = document.createElement('button');
      c.type = 'button';
      c.className = 's2-map-chip';
      c.textContent = MOD_SOURCE_SHORT[src];
      c.style.setProperty('--chip-color', MOD_SOURCE_COLORS[src]);
      c.addEventListener('click', () => {
        if (armedSource !== src) armSource(src);
        closeKnobMenu();
      });
      chips.appendChild(c);
    }
    menu.appendChild(chips);

    document.body.appendChild(menu);
    const r = anchor.getBoundingClientRect();
    const mw = menu.offsetWidth;
    const mh = menu.offsetHeight;
    const left = Math.max(6, Math.min(window.innerWidth - mw - 6, r.left + r.width / 2 - mw / 2));
    const top = r.bottom + mh + 8 > window.innerHeight ? Math.max(6, r.top - mh - 6) : r.bottom + 6;
    menu.style.left = left + 'px';
    menu.style.top = top + 'px';
    knobMenu = menu;
  }

  document.addEventListener(
    'pointerdown',
    (e) => {
      if (knobMenu && !knobMenu.contains(e.target)) closeKnobMenu();
    },
    true
  );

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
        isArmed: () => armedSource > 0 && isModDest(id),
        begin: () => engine.pushUndo(),
        getDepth: () => getMapDepth(armedSource, id),
        setDepth: (d) => setMapDepth(armedSource, id, d),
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
  const subTabs = [
    { id: 'osc', label: 'OSC' },
    { id: 'mix', label: 'MIX' },
    { id: 'fx', label: 'FX' },
    { id: 'matrix', label: 'MATRIX' },
    { id: 'global', label: 'GLOBAL' },
    { id: 'seq', label: 'ARP / CLIP' },
    { id: 'mod', label: 'ENV / LFO' },
    { id: 'eq', label: 'DYN EQ' },
    { id: 'rec', label: 'REC' },
  ];
  const subTabBtns = {};
  for (let i = 0; i < subTabs.length; i++) {
    const t = subTabs[i];
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'synth-subtab-btn' + (t.id === 'osc' ? ' is-active' : '');
    b.textContent = t.label;
    b.dataset.tab = t.id;
    b.addEventListener('click', () => setSubTab(t.id));
    subTabBar.appendChild(b);
    subTabBtns[t.id] = b;
  }
  root.appendChild(subTabBar);

  // Mapping bar: tap a chip (or long-press an ENV/LFO tab) to arm a source
  const mapBar = document.createElement('div');
  mapBar.className = 's2-map-bar';
  const mapLabel = document.createElement('span');
  mapLabel.className = 's2-map-label';
  mapLabel.textContent = 'MAP';
  mapBar.appendChild(mapLabel);
  const mapChips = document.createElement('div');
  mapChips.className = 's2-map-chips';
  for (let oi = 0; oi < MOD_SOURCE_ORDER.length; oi++) {
    const src = MOD_SOURCE_ORDER[oi];
    const c = document.createElement('button');
    c.type = 'button';
    c.className = 's2-map-chip';
    c.textContent = MOD_SOURCE_SHORT[src];
    c.title = `Map ${MOD_SOURCE_NAMES[src]} to knobs`;
    c.setAttribute('aria-label', `Map ${MOD_SOURCE_NAMES[src]} to knobs`);
    c.style.setProperty('--chip-color', MOD_SOURCE_COLORS[src]);
    bindLongPress(c, src);
    c.addEventListener('click', () => armSource(src));
    c.title = `Tap to arm ${MOD_SOURCE_NAMES[src]}, or drag it onto a knob`;
    armListeners.push(() => {
      c.setAttribute('aria-pressed', armedSource === src ? 'true' : 'false');
    });
    mapChips.appendChild(c);
  }
  mapBar.appendChild(mapChips);
  const mapHint = document.createElement('span');
  mapHint.className = 's2-map-hint';
  mapBar.appendChild(mapHint);
  const mapDone = document.createElement('button');
  mapDone.type = 'button';
  mapDone.className = 's2-toggle s2-map-done';
  mapDone.textContent = 'DONE';
  mapDone.addEventListener('click', () => armSource(armedSource));
  mapBar.appendChild(mapDone);
  root.appendChild(mapBar);

  function syncMapBar() {
    mapHint.textContent = armedSource
      ? `${MOD_SOURCE_NAMES[armedSource]}: drag a knob to set depth, double-tap to remove`
      : 'Drag a source onto a knob, or tap one and drag knobs. Long-press a knob for its menu.';
    mapDone.style.display = armedSource ? '' : 'none';
  }
  armListeners.push(syncMapBar);
  syncMapBar();

  function markTab(id) {
    Object.keys(subTabBtns).forEach((k) => {
      subTabBtns[k].classList.toggle('is-active', k === id);
      subTabBtns[k].setAttribute('aria-pressed', k === id ? 'true' : 'false');
    });
  }

  function setSubTab(tab) {
    const valid = subTabBtns[tab] ? tab : 'osc';
    const app = window.__BASS_SYNTH_APP__;
    if (valid === 'eq') {
      if (app && app.setView) app.setView('eq');
      markTab('eq');
      return;
    }
    root.dataset.subtab = valid;
    markTab(valid);
    if (app && app.setView && app.getView && app.getView() === 'eq') app.setView('synth');
    if (app && app.onNavPage) app.onNavPage();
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
  subHead.appendChild(makeToggle(PARAM_ID.SUB_DIRECT_OUT, 'DIRECT', 'is-cyan'));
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

  // --- DUAL FILTER 1 & 2 PANEL ---
  const filterCard = document.createElement('section');
  filterCard.className = 's2-panel s2-filter-panel';
  filterCard.dataset.section = 'osc';

  let activeFilterIdx = 0; // 0 = Filter 1, 1 = Filter 2

  const fltHead = document.createElement('div');
  fltHead.className = 's2-panel-head';
  const f1TabBtn = document.createElement('button');
  f1TabBtn.type = 'button';
  f1TabBtn.className = 's2-flt-tab is-active';
  f1TabBtn.textContent = 'FILTER 1';
  const f2TabBtn = document.createElement('button');
  f2TabBtn.type = 'button';
  f2TabBtn.className = 's2-flt-tab';
  f2TabBtn.textContent = 'FILTER 2';

  fltHead.appendChild(makeLedButton(PARAM_ID.FILTER1_ENABLED, 'Enable Filter 1'));
  fltHead.appendChild(f1TabBtn);
  fltHead.appendChild(makeLedButton(PARAM_ID.FILTER2_ENABLED, 'Enable Filter 2'));
  fltHead.appendChild(f2TabBtn);
  fltHead.appendChild(makeToggle(PARAM_ID.FILTER_SERIES, 'F1→F2', 'is-cyan'));
  filterCard.appendChild(fltHead);

  // Interactive XY Cutoff/Res Graph
  const fltCanvas = document.createElement('canvas');
  fltCanvas.width = 260;
  fltCanvas.height = 104;
  fltCanvas.className = 's2-flt-canvas';
  fltCanvas.style.touchAction = 'none';
  filterCard.appendChild(fltCanvas);

  const fltPanes = [];
  for (let f = 0; f < 2; f++) {
    const base = 180 + f * 10;
    const pane = document.createElement('div');
    pane.className = 's2-flt-pane' + (f === 0 ? ' is-active' : '');
    pane.appendChild(makeSelect(base + 1, FILTER_TYPE_NAMES, 's2-full-sel'));

    const fltKnobs = document.createElement('div');
    fltKnobs.className = 's2-knob-grid';
    mountParamKnob(fltKnobs, base + 2, { label: 'CUTOFF', size: 46, color: '#2ba6e1' });
    mountParamKnob(fltKnobs, base + 3, { label: 'RES', size: 42, color: '#2ba6e1' });
    mountParamKnob(fltKnobs, base + 4, { label: 'DRIVE', size: 40, color: '#2ba6e1' });
    mountParamKnob(fltKnobs, base + 5, { label: 'FAT', size: 40, color: '#2ba6e1' });
    mountParamKnob(fltKnobs, base + 6, { label: 'MIX', size: 40, color: '#2ba6e1' });
    mountParamKnob(fltKnobs, base + 7, { label: 'KEYTRK', size: 40, color: '#2ba6e1' });
    pane.appendChild(fltKnobs);
    filterCard.appendChild(pane);
    fltPanes.push(pane);
  }

  const drawFilterCanvas = () => {
    const ctx = fltCanvas.getContext('2d');
    if (!ctx) return;
    const w = fltCanvas.width;
    const h = fltCanvas.height;
    ctx.fillStyle = '#1b2229';
    ctx.fillRect(0, 0, w, h);

    // Grid
    ctx.strokeStyle = 'rgba(139, 202, 243, 0.12)';
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(0, h * 0.5);
    ctx.lineTo(w, h * 0.5);
    for (let x = 0.2; x < 1; x += 0.2) {
      ctx.moveTo(w * x, 0);
      ctx.lineTo(w * x, h);
    }
    ctx.stroke();

    const base = 180 + activeFilterIdx * 10;
    const enabled = engine.getParam(base + 0) >= 0.5;
    const kind = Math.round(engine.getParam(base + 1));
    const cutoff = engine.getParam(base + 2);
    const res = engine.getParam(base + 3);
    const mix = engine.getParam(base + 6);
    const cxNorm = freqToNorm(cutoff);

    ctx.beginPath();
    for (let i = 0; i < w; i++) {
      const t = i / (w - 1);
      const hz = normToFreq(t);
      const ratio = hz / Math.max(20, cutoff);
      let respDb = 0;

      if (kind <= 3) {
        // LP 12 / 24
        const order = kind === 1 || kind === 3 ? 4 : 2;
        const lp = 1 / Math.sqrt(1 + Math.pow(ratio, order * 2));
        const peak = res * 18 * Math.exp(-Math.pow((t - cxNorm) * 18, 2));
        respDb = 20 * Math.log10(Math.max(0.01, lp)) + peak;
      } else if (kind === 4) {
        // HP 12
        const hp = (ratio * ratio) / Math.sqrt(1 + Math.pow(ratio, 4));
        const peak = res * 16 * Math.exp(-Math.pow((t - cxNorm) * 18, 2));
        respDb = 20 * Math.log10(Math.max(0.01, hp)) + peak;
      } else if (kind === 5) {
        // BP 12
        const dist = Math.abs(t - cxNorm) * (5 + res * 14);
        respDb = -18 * Math.min(1.6, dist * dist) + res * 8;
      } else if (kind === 6) {
        // Notch
        const dist = Math.abs(t - cxNorm) * (10 + res * 16);
        respDb = -24 * Math.exp(-dist * dist);
      } else if (kind === 7) {
        // Peak
        const dist = (t - cxNorm) * (7 + res * 12);
        respDb = (6 + res * 14) * Math.exp(-dist * dist);
      } else if (kind === 8 || kind === 9) {
        // Comb +/-
        const combs = Math.cos(ratio * Math.PI * (kind === 8 ? 2 : 1.5));
        respDb = combs * (4 + res * 12);
      } else if (kind === 10) {
        // Phaser
        respDb = -14 * Math.pow(Math.sin(t * 14 + cxNorm * 6), 4) * (0.4 + res);
      } else {
        // Formant
        const f1 = Math.exp(-Math.pow((t - cxNorm) * 14, 2));
        const f2 = Math.exp(-Math.pow((t - Math.min(0.95, cxNorm + 0.18)) * 16, 2));
        respDb = -8 + (12 + res * 10) * (f1 + 0.7 * f2);
      }

      respDb *= mix;
      const y = h * 0.5 - (Math.max(-24, Math.min(20, respDb)) / 24) * (h * 0.4);
      if (i === 0) ctx.moveTo(i, y);
      else ctx.lineTo(i, y);
    }

    ctx.strokeStyle = enabled ? '#2ba6e1' : 'rgba(138, 155, 168, 0.4)';
    ctx.lineWidth = 2.2;
    ctx.stroke();

    // Fill under curve
    ctx.lineTo(w, h);
    ctx.lineTo(0, h);
    ctx.closePath();
    ctx.fillStyle = enabled ? 'rgba(43, 166, 225, 0.16)' : 'rgba(138, 155, 168, 0.06)';
    ctx.fill();

    // Draggable XY handle
    const hx = cxNorm * w;
    const hy = h - (res / 0.98) * (h - 16) - 8;
    ctx.beginPath();
    ctx.arc(hx, hy, 5.5, 0, Math.PI * 2);
    ctx.fillStyle = '#eefdff';
    ctx.fill();
    ctx.strokeStyle = '#2ba6e1';
    ctx.lineWidth = 2;
    ctx.stroke();
  };

  const setActiveFilter = (idx) => {
    activeFilterIdx = idx;
    f1TabBtn.classList.toggle('is-active', idx === 0);
    f2TabBtn.classList.toggle('is-active', idx === 1);
    fltPanes[0].classList.toggle('is-active', idx === 0);
    fltPanes[1].classList.toggle('is-active', idx === 1);
    drawFilterCanvas();
  };
  f1TabBtn.addEventListener('click', () => setActiveFilter(0));
  f2TabBtn.addEventListener('click', () => setActiveFilter(1));

  // Filter XY Pointer Drag
  let fltDrag = false;
  const updateFilterFromPointer = (e) => {
    const rect = fltCanvas.getBoundingClientRect();
    const nx = Math.max(0, Math.min(1, (e.clientX - rect.left) / (rect.width || 1)));
    const ny = Math.max(0, Math.min(1, 1 - (e.clientY - rect.top) / (rect.height || 1)));
    const base = 180 + activeFilterIdx * 10;
    engine.setParam(base + 2, normToFreq(nx), false);
    engine.setParam(base + 3, ny * 0.98, false);
  };
  fltCanvas.addEventListener('pointerdown', (e) => {
    e.preventDefault();
    fltDrag = true;
    engine.pushUndo();
    try {
      fltCanvas.setPointerCapture(e.pointerId);
    } catch (_) {}
    updateFilterFromPointer(e);
  });
  fltCanvas.addEventListener('pointermove', (e) => {
    if (fltDrag) updateFilterFromPointer(e);
  });
  const endFltDrag = (e) => {
    if (!fltDrag) return;
    fltDrag = false;
    try {
      fltCanvas.releasePointerCapture(e.pointerId);
    } catch (_) {}
  };
  fltCanvas.addEventListener('pointerup', endFltDrag);
  fltCanvas.addEventListener('pointercancel', endFltDrag);

  for (let i = 0; i <= 7; i++) {
    registerSync(180 + i, drawFilterCanvas);
    registerSync(190 + i, drawFilterCanvas);
  }
  upperRow.appendChild(filterCard);
  drawFilterCanvas();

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

  const envPanes = [];
  for (let e = 0; e < NUM_ENVS; e++) {
    const pane = document.createElement('div');
    pane.className = 's2-env-pane' + (e === 0 ? ' is-active' : '');
    const row = document.createElement('div');
    row.className = 's2-knob-row';
    mountParamKnob(row, envParam(e, 0), { label: 'ATK', size: 42, color: '#2ba6e1' });
    mountParamKnob(row, envParam(e, 1), { label: 'HOLD', size: 42, color: '#2ba6e1' });
    mountParamKnob(row, envParam(e, 2), { label: 'DEC', size: 42, color: '#2ba6e1' });
    mountParamKnob(row, envParam(e, 3), { label: 'SUS', size: 42, color: '#2ba6e1' });
    mountParamKnob(row, envParam(e, 4), { label: 'REL', size: 42, color: '#2ba6e1' });
    mountParamKnob(row, envParam(e, 5), { label: 'DELAY', size: 42, color: '#2ba6e1' });
    mountParamKnob(row, envParam(e, 6), { label: 'CURVE', size: 42, color: '#2ba6e1' });
    row.appendChild(makeToggle(envParam(e, 7), 'LOOP', 'is-cyan'));
    const legInv = makeToggle(PARAM_ID.ENV_LEGATO_INV_BASE + e, 'LEG INV', 'is-cyan');
    legInv.title = 'Legato Inverted: this envelope does the opposite of the LEGATO switch on overlapping notes';
    row.appendChild(legInv);
    pane.appendChild(row);
    envCard.appendChild(pane);
    envPanes.push(pane);
  }

  let lastEnvTelemetry = null;
  const drawEnvCanvas = (telemetry) => {
    if (telemetry) lastEnvTelemetry = telemetry;
    const ctx = envCanvas.getContext('2d');
    if (!ctx) return;
    const w = envCanvas.width;
    const h = envCanvas.height;
    ctx.fillStyle = '#1b2229';
    ctx.fillRect(0, 0, w, h);

    ctx.strokeStyle = 'rgba(139, 202, 243, 0.1)';
    ctx.lineWidth = 1;
    for (let x = 0.25; x < 1; x += 0.25) {
      ctx.beginPath();
      ctx.moveTo(w * x, 0);
      ctx.lineTo(w * x, h);
      ctx.stroke();
    }

    const atk = engine.getParam(envParam(activeEnvIdx, 0));
    const hold = engine.getParam(envParam(activeEnvIdx, 1));
    const dec = engine.getParam(envParam(activeEnvIdx, 2));
    const sus = engine.getParam(envParam(activeEnvIdx, 3));
    const rel = engine.getParam(envParam(activeEnvIdx, 4));
    const dly = engine.getParam(envParam(activeEnvIdx, 5));
    const curve = engine.getParam(envParam(activeEnvIdx, 6));
    const looping = engine.getParam(envParam(activeEnvIdx, 7)) >= 0.5;
    const shapePow = Math.pow(4, -curve);

    const normTime = (ms, maxMs) => Math.sqrt(Math.max(0, ms) / maxMs);
    const segA = 0.04 + normTime(atk, 5000) * 0.25;
    const segH = normTime(hold, 2000) * 0.14;
    const segD = 0.06 + normTime(dec, 8000) * 0.28;
    const segR = 0.06 + normTime(rel, 8000) * 0.27;
    const segDly = normTime(dly, 2000) * 0.18;
    const total = Math.max(1, segDly + segA + segH + segD + 0.15 + segR);

    const x0 = 8;
    const yBot = h - 10;
    const yTop = 12;
    const span = w - 16;

    const xDly = x0 + (segDly / total) * span;
    const xA = xDly + (segA / total) * span;
    const xH = xA + (segH / total) * span;
    const xD = xH + (segD / total) * span;
    const xS = xD + (0.15 / total) * span;
    const xR = xS + (segR / total) * span;
    const ySus = yBot - sus * (yBot - yTop);

    ctx.beginPath();
    ctx.moveTo(x0, yBot);
    ctx.lineTo(xDly, yBot);
    const seg = (xa, xb, ya, yb, rising) => {
      for (let i = 1; i <= 24; i++) {
        const t = i / 24;
        const n = rising ? Math.pow(t, shapePow) : 1 - Math.pow(Math.exp(-5 * t) * (1 - t) + 0, shapePow);
        ctx.lineTo(xa + (xb - xa) * t, ya + (yb - ya) * n);
      }
    };
    seg(xDly, xA, yBot, yTop, true);
    ctx.lineTo(xH, yTop);
    seg(xH, xD, yTop, ySus, false);
    ctx.lineTo(xS, ySus);
    seg(xS, xR, ySus, yBot, false);
    if (looping) {
      ctx.save();
      ctx.fillStyle = 'rgba(238, 253, 255, 0.6)';
      ctx.font = '9px sans-serif';
      ctx.fillText('LOOP', w - 34, 11);
      ctx.restore();
    }
    ctx.strokeStyle = '#2ba6e1';
    ctx.lineWidth = 2.2;
    ctx.stroke();

    ctx.lineTo(x0, yBot);
    ctx.closePath();
    ctx.fillStyle = 'rgba(43, 166, 225, 0.18)';
    ctx.fill();

    // Breakpoint nodes
    const pts = [
      [xA, yTop],
      [xH, yTop],
      [xD, ySus],
      [xR, yBot],
    ];
    ctx.fillStyle = '#eefdff';
    for (let i = 0; i < pts.length; i++) {
      ctx.beginPath();
      ctx.arc(pts[i][0], pts[i][1], 3.2, 0, Math.PI * 2);
      ctx.fill();
    }

    // Live envelope level indicator from telemetry[797..800]
    if (lastEnvTelemetry) {
      const lv = Math.max(0, Math.min(1, telEnv(lastEnvTelemetry, activeEnvIdx)));
      if (lv > 0.005) {
        const barH = lv * (yBot - yTop);
        ctx.fillStyle = 'rgba(139, 202, 243, 0.75)';
        ctx.fillRect(w - 6, yBot - barH, 4, barH);
      }
    }
  };

  for (let e = 0; e < NUM_ENVS; e++) {
    for (let k = 0; k < 8; k++) {
      registerSync(envParam(e, k), () => drawEnvCanvas());
    }
  }
  modRow.appendChild(envCard);
  drawEnvCanvas();

  // --- LFO 1-4 PANEL ---
  const lfoCard = document.createElement('section');
  lfoCard.className = 's2-panel s2-lfo-panel';
  lfoCard.dataset.section = 'mod';
  let activeLfoIdx = 0;
  const lfoTrails = Array.from({ length: NUM_LFOS }, () => []);

  const lfoHead = document.createElement('div');
  lfoHead.className = 's2-panel-head s2-lfo-tabs';
  const lfoTabs = [];
  for (let l = 0; l < NUM_LFOS; l++) {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 's2-flt-tab' + (l === 0 ? ' is-active' : '');
    b.textContent = `LFO ${l + 1}`;
    b.addEventListener('click', () => {
      activeLfoIdx = l;
      lfoTabs.forEach((tb, idx) => tb.classList.toggle('is-active', idx === l));
      lfoPanes.forEach((p, idx) => p.classList.toggle('is-active', idx === l));
      drawLfoCanvas();
    });
    bindLongPress(b, lfoSourceId(l));
    lfoHead.appendChild(b);
    lfoTabs.push(b);
  }
  lfoCard.appendChild(lfoHead);

  const lfoCanvas = document.createElement('canvas');
  lfoCanvas.width = 280;
  lfoCanvas.height = 104;
  lfoCanvas.className = 's2-lfo-canvas';
  lfoCanvas.style.touchAction = 'none';
  lfoCard.appendChild(lfoCanvas);

  const lfoIsCustom = () => Math.round(engine.getParam(lfoParam(activeLfoIdx, 0))) === 5;
  let lfoDrawLast = -1;
  const lfoDrawAt = (e) => {
    const r = lfoCanvas.getBoundingClientRect();
    const fx = Math.max(0, Math.min(1, (e.clientX - r.left) / r.width));
    const fy = Math.max(0, Math.min(1, 1 - (e.clientY - r.top) / r.height));
    const pad = 10 / lfoCanvas.height;
    const v = Math.max(0, Math.min(1, (fy - pad) / (1 - 2 * pad)));
    const idx = Math.max(0, Math.min(15, Math.round(fx * 16 - 0.5)));
    const from = lfoDrawLast < 0 ? idx : Math.min(lfoDrawLast, idx);
    const to = lfoDrawLast < 0 ? idx : Math.max(lfoDrawLast, idx);
    for (let i = from; i <= to; i++) engine.setParam(lfoPointParam(activeLfoIdx, i), v, false);
    lfoDrawLast = idx;
    drawLfoCanvas();
  };
  lfoCanvas.addEventListener('pointerdown', (e) => {
    if (!lfoIsCustom()) return;
    e.preventDefault();
    engine.pushUndo();
    lfoCanvas.setPointerCapture(e.pointerId);
    lfoDrawLast = -1;
    lfoDrawAt(e);
  });
  lfoCanvas.addEventListener('pointermove', (e) => {
    if (lfoDrawLast < 0 || !lfoIsCustom()) return;
    lfoDrawAt(e);
  });
  const lfoDrawEnd = () => {
    lfoDrawLast = -1;
  };
  lfoCanvas.addEventListener('pointerup', lfoDrawEnd);
  lfoCanvas.addEventListener('pointercancel', lfoDrawEnd);

  const lfoPanes = [];
  for (let l = 0; l < NUM_LFOS; l++) {
    const pane = document.createElement('div');
    pane.className = 's2-lfo-pane' + (l === 0 ? ' is-active' : '');

    const topSelRow = document.createElement('div');
    topSelRow.className = 's2-lfo-sel-row';
    topSelRow.appendChild(makeSelect(lfoParam(l, 0), LFO_MODE_NAMES, 's2-lfo-sel'));
    topSelRow.appendChild(makeSelect(lfoParam(l, 1), LFO_SHAPE_NAMES, 's2-lfo-sel'));
    topSelRow.appendChild(makeSelect(lfoParam(l, 2), LFO_TRIG_NAMES, 's2-lfo-sel'));
    topSelRow.appendChild(makeSelect(lfoAuxParam(l, 0), LFO_DIRECTION_NAMES, 's2-lfo-sel'));
    pane.appendChild(topSelRow);

    const rateRow = document.createElement('div');
    rateRow.className = 's2-lfo-rate-row';
    rateRow.appendChild(makeToggle(lfoParam(l, 4), 'BPM', 'is-cyan'));
    rateRow.appendChild(makeSelect(lfoParam(l, 5), LFO_SYNC_DIV_NAMES, 's2-lfo-sel'));
    rateRow.appendChild(makeSelect(lfoAuxParam(l, 3), LFO_TRIPDOT_NAMES, 's2-lfo-sel'));
    mountParamKnob(rateRow, lfoParam(l, 3), { label: 'RATE', size: 38, color: '#2ba6e1' });
    mountParamKnob(rateRow, lfoParam(l, 6), { label: 'SMOOTH', size: 38, color: '#2ba6e1' });
    mountParamKnob(rateRow, lfoParam(l, 7), { label: 'PHASE', size: 38, color: '#2ba6e1' });
    mountParamKnob(rateRow, lfoParam(l, 9), { label: 'RISE', size: 38, color: '#2ba6e1' });
    mountParamKnob(rateRow, lfoParam(l, 8), { label: 'DELAY', size: 38, color: '#2ba6e1' });
    mountParamKnob(rateRow, lfoExtParam(l, 0), { label: 'DEPTH', size: 38, color: '#2ba6e1' });
    mountParamKnob(rateRow, lfoExtParam(l, 1), { label: 'SKEW', size: 38, color: '#2ba6e1' });
    mountParamKnob(rateRow, lfoExtParam(l, 2), { label: 'STEPS', size: 38, color: '#2ba6e1' });
    rateRow.appendChild(makeToggle(lfoExtParam(l, 3), 'INV', 'is-cyan'));
    mountParamKnob(rateRow, lfoAuxParam(l, 2), { label: 'LOOP PT', size: 38, color: '#2ba6e1' });
    rateRow.appendChild(makeToggle(lfoAuxParam(l, 1), 'MONO', 'is-cyan'));
    rateRow.appendChild(makeToggle(lfoAuxParam(l, 4), 'HOST', 'is-cyan'));
    for (let k = 0; k < 4; k++) registerSync(lfoExtParam(l, k), () => drawLfoCanvas());
    for (const k of [0, 2]) registerSync(lfoAuxParam(l, k), () => drawLfoCanvas());
    pane.appendChild(rateRow);

    lfoCard.appendChild(pane);
    lfoPanes.push(pane);
  }

  function evalShapeJS(shape, p) {
    if (shape === 0) return 1.0 - Math.abs(2.0 * p - 1.0);
    if (shape === 1) return 0.5 - 0.5 * Math.cos(Math.PI * 2 * p);
    if (shape === 2) return Math.pow(1.0 - p, 2.2);
    if (shape === 3) return Math.pow(p, 1.8);
    if (shape === 4) return Math.pow(Math.abs(Math.sin(Math.PI * 2 * p)), 0.75);
    if (shape === 5) return ((Math.min(7, Math.floor(p * 8.0)) / 7.0) * 0.85 + 0.15) * (1.0 - ((p * 8.0) % 1) * 0.4);
    if (shape === 6) return p < 0.25 ? p * 4.0 : Math.pow(1.0 - (p - 0.25) / 0.75, 1.6);
    if (shape === 7) return p < 0.5 ? 1.0 : 0.0;
    if (shape === 8) return 1 - p;
    if (shape === 9) return p;
    if (shape === 10) return Math.exp(-6 * p);
    if (shape === 11) return 0.5 + 0.5 * Math.sin(Math.PI * 2 * p) * Math.cos(Math.PI * 6 * p);
    if (shape === 12) return (p * 4) % 1 < 0.5 ? 1 - p * 0.6 : 0;
    return Math.pow(1 - ((p * 2) % 1), 3);
  }

  function lfoPost(l, v) {
    const depth = engine.getParam(lfoExtParam(l, 0));
    const steps = Math.round(engine.getParam(lfoExtParam(l, 2)));
    if (steps >= 2) v = Math.round(Math.max(0, Math.min(1, v)) * (steps - 1)) / (steps - 1);
    if (engine.getParam(lfoExtParam(l, 3)) >= 0.5) v = 1 - v;
    return v * depth;
  }
  function lfoSkew(l, p) {
    const k = Math.max(0.02, Math.min(0.98, engine.getParam(lfoExtParam(l, 1))));
    if (Math.abs(k - 0.5) < 1e-3) return p;
    return p < k ? (0.5 * p) / k : 0.5 + (0.5 * (p - k)) / (1 - k);
  }

  let lastLfoTelemetry = null;
  const drawLfoCanvas = (telemetry) => {
    if (telemetry) {
      lastLfoTelemetry = telemetry;
      for (let l = 0; l < NUM_LFOS; l++) {
        const lx = telLfoX(telemetry, l);
        const ly = telLfoY(telemetry, l);
        if (Number.isFinite(lx) && Number.isFinite(ly)) {
          const trail = lfoTrails[l];
          trail.push([lx, ly]);
          if (trail.length > 72) trail.shift();
        }
      }
    }
    const ctx = lfoCanvas.getContext('2d');
    if (!ctx) return;
    const w = lfoCanvas.width;
    const h = lfoCanvas.height;
    ctx.fillStyle = '#1b2229';
    ctx.fillRect(0, 0, w, h);

    ctx.strokeStyle = 'rgba(139, 202, 243, 0.1)';
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(0, h * 0.5);
    ctx.lineTo(w, h * 0.5);
    ctx.moveTo(w * 0.5, 0);
    ctx.lineTo(w * 0.5, h);
    ctx.stroke();

    const mode = Math.round(engine.getParam(lfoParam(activeLfoIdx, 0)));
    const shape = Math.round(engine.getParam(lfoParam(activeLfoIdx, 1)));
    const phaseOff = engine.getParam(lfoParam(activeLfoIdx, 7));

    if (mode === 0) {
      // Normal 8 shapes
      ctx.beginPath();
      for (let i = 0; i < w - 16; i++) {
        const p = (i / (w - 17) + phaseOff) % 1;
        const v = lfoPost(activeLfoIdx, evalShapeJS(shape, lfoSkew(activeLfoIdx, p)));
        const x = 8 + i;
        const y = h - 10 - v * (h - 20);
        if (i === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
      ctx.strokeStyle = '#2ba6e1';
      ctx.lineWidth = 2.2;
      ctx.stroke();
    } else if (mode === 5) {
      const pts = [];
      for (let i = 0; i < 16; i++) pts.push(engine.getParam(lfoPointParam(activeLfoIdx, i)));
      const px = (i) => 8 + (i / 16) * (w - 16);
      const py = (v) => h - 10 - v * (h - 20);
      ctx.beginPath();
      ctx.moveTo(px(0), py(pts[0]));
      for (let i = 1; i <= 16; i++) ctx.lineTo(px(i), py(pts[i % 16]));
      ctx.strokeStyle = '#2ba6e1';
      ctx.lineWidth = 2.2;
      ctx.stroke();
      ctx.lineTo(px(16), h - 10);
      ctx.lineTo(px(0), h - 10);
      ctx.closePath();
      ctx.fillStyle = 'rgba(43, 166, 225, 0.16)';
      ctx.fill();
      ctx.fillStyle = '#eefdff';
      for (let i = 0; i < 16; i++) {
        ctx.beginPath();
        ctx.arc(px(i), py(pts[i]), 2.6, 0, Math.PI * 2);
        ctx.fill();
      }
      ctx.fillStyle = 'rgba(238, 253, 255, 0.55)';
      ctx.font = '9px sans-serif';
      ctx.fillText('DRAW', w - 36, 11);
    } else if (mode === 4) {
      // Path 2D Lissajous curve
      ctx.beginPath();
      for (let i = 0; i <= 120; i++) {
        const a = Math.PI * 2 * (i / 120);
        const px = 0.5 + 0.45 * Math.sin(a);
        const py = 0.5 + 0.45 * Math.cos(2 * a + 0.5);
        const x = 12 + px * (w - 24);
        const y = h - 10 - py * (h - 20);
        if (i === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
      ctx.strokeStyle = 'rgba(43, 166, 225, 0.65)';
      ctx.lineWidth = 2;
      ctx.stroke();
    } else if (mode === 3) {
      // Sample & Hold stepped blocks
      const steps = [0.75, 0.25, 0.9, 0.45, 0.15, 0.65, 0.85, 0.35];
      const sw = (w - 16) / steps.length;
      ctx.beginPath();
      for (let s = 0; s < steps.length; s++) {
        const x0 = 8 + s * sw;
        const x1 = x0 + sw;
        const y = h - 10 - steps[s] * (h - 20);
        if (s === 0) ctx.moveTo(x0, y);
        else ctx.lineTo(x0, y);
        ctx.lineTo(x1, y);
      }
      ctx.strokeStyle = '#2ba6e1';
      ctx.lineWidth = 2;
      ctx.stroke();
    }

    // Live Chaos / Path XY trail & dot from telemetry[789..797]
    const trail = lfoTrails[activeLfoIdx];
    if ((mode === 1 || mode === 2 || mode === 4) && trail.length > 1) {
      ctx.beginPath();
      for (let i = 0; i < trail.length; i++) {
        const tx = 12 + Math.max(0, Math.min(1, trail[i][0])) * (w - 24);
        const ty = h - 10 - Math.max(0, Math.min(1, trail[i][1])) * (h - 20);
        if (i === 0) ctx.moveTo(tx, ty);
        else ctx.lineTo(tx, ty);
      }
      ctx.strokeStyle = '#8bcaf3';
      ctx.lineWidth = 1.8;
      ctx.stroke();
    }

    const liveX = telLfoX(lastLfoTelemetry, activeLfoIdx);
    const liveY = telLfoY(lastLfoTelemetry, activeLfoIdx);
    if (Number.isFinite(liveX) && Number.isFinite(liveY)) {
      const lx = Math.max(0, Math.min(1, liveX));
      const ly = Math.max(0, Math.min(1, liveY));
      const dx = (mode === 5 ? 8 : 12) + lx * (w - (mode === 5 ? 16 : 24));
      const dy = h - 10 - ly * (h - 20);
      ctx.beginPath();
      ctx.arc(dx, dy, 4, 0, Math.PI * 2);
      ctx.fillStyle = '#eefdff';
      ctx.fill();
      ctx.strokeStyle = '#2ba6e1';
      ctx.lineWidth = 1.8;
      ctx.stroke();
    }
  };

  for (let l = 0; l < NUM_LFOS; l++) {
    for (let k = 0; k < 8; k++) {
      registerSync(lfoParam(l, k), () => drawLfoCanvas());
    }
  }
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

  // --- LFO SHAPE PRESETS (written into the drawable shape) ---
  const lfoShapePresets = {
    'Saw Down': (p) => 1 - p,
    'Ramp Up': (p) => p,
    Triangle: (p) => 1 - Math.abs(2 * p - 1),
    Square: (p) => (p < 0.5 ? 1 : 0),
    'Sidechain Pump': (p) => Math.pow(p, 0.45),
    'Stairs 4': (p) => Math.floor(p * 4) / 3,
    'Gate 1/8': (p) => (Math.floor(p * 8) % 2 === 0 ? 1 : 0),
    'Pluck Decay': (p) => Math.exp(-p * 5),
    'Double Dip': (p) => Math.abs(Math.cos(Math.PI * 2 * p)),
    Random: () => Math.random(),
  };
  const lfoPresetSel = document.createElement('select');
  lfoPresetSel.className = 's2-select s2-lfo-sel';
  lfoPresetSel.setAttribute('aria-label', 'LFO shape preset');
  lfoPresetSel.innerHTML = '<option value="">Shape preset…</option>';
  Object.keys(lfoShapePresets).forEach((name) => {
    const o = document.createElement('option');
    o.value = name;
    o.textContent = name;
    lfoPresetSel.appendChild(o);
  });
  lfoPresetSel.addEventListener('change', () => {
    const fn = lfoShapePresets[lfoPresetSel.value];
    lfoPresetSel.value = '';
    if (!fn) return;
    engine.pushUndo();
    engine.setParam(lfoParam(activeLfoIdx, 0), 5, false);
    for (let i = 0; i < 16; i++) {
      engine.setParam(lfoPointParam(activeLfoIdx, i), Math.max(0, Math.min(1, fn(i / 16))), false);
    }
    drawLfoCanvas();
  });
  lfoCanvas.insertAdjacentElement('afterend', lfoPresetSel);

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
    toTl.textContent = '→ TIMELINE';
    toTl.title = 'Place this take on the armed track at the playhead';
    toTl.addEventListener('click', () => timeline.addClip(name.value.trim() || 'Take', audio));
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
    const len = Math.round(engine.getParam(1664));
    const steps = [];
    for (let st = 0; st < len; st++) {
      steps.push({ note: Math.round(engine.getParam(clipParam(st, 0))), vel: engine.getParam(clipParam(st, 1)) });
    }
    if (!steps.some((x) => x.note >= 0)) {
      recStatus.textContent = 'The clip is empty. Add notes on the ARP / CLIP page first.';
      return;
    }
    saveBlob(encodeMidiClip(steps, engine.getParam(PARAM_ID.BPM)), 'bass-clip.mid');
    recStatus.textContent = `Exported ${len} steps as bass-clip.mid`;
  });
  pageRow.appendChild(recCard);

  // --- GLOBAL (Serum-style panes) ---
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

  const glSide = glPane('KICK SIDECHAIN', 'side');
  glPref(glSide, PARAM_ID.KICK_SC, 'KICK SIDECHAIN');
  glPref(glSide, PARAM_ID.KICK_AUDIBLE, 'KICK AUDIBLE');

  globalCard.appendChild(globalGrid);
  const globalNote = document.createElement('div');
  globalNote.className = 's2-import-status';
  globalNote.textContent = 'Patch save, init, import and export are under MENU.';
  globalCard.appendChild(globalNote);
  pageRow.appendChild(globalCard);
  const timelineCard = document.createElement('section');
  timelineCard.className = 's2-panel s2-rec-panel s2-timeline-panel';
  timelineCard.dataset.section = 'rec';
  const timeline = mountTimeline(timelineCard, engine);
  pageRow.appendChild(timelineCard);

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
      const armed = armedSource > 0 && canMod;
      const dbl = now - lastTap < 300;
      lastTap = dbl ? 0 : now;
      if (dbl || (!armed && (e.ctrlKey || e.metaKey || e.altKey))) {
        e.preventDefault();
        endDrag();
        lastTap = 0;
        engine.pushUndo();
        if (armed) setMapDepth(armedSource, id, 0);
        else engine.setParam(id, meta.default, false);
        render();
        return;
      }
      drag = {
        pid: e.pointerId,
        x: e.clientX,
        w: track.clientWidth || 1,
        norm: toNorm(engine.getParam(id)),
        depth: armed ? getMapDepth(armedSource, id) : 0,
        armed,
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
      if (drag.armed) setMapDepth(armedSource, id, Math.max(-1, Math.min(1, drag.depth + d)));
      else engine.setParam(id, fromNorm(drag.norm + d), false);
      render();
    });
    track.addEventListener('pointerup', endDrag);
    track.addEventListener('pointercancel', endDrag);
    track.addEventListener('contextmenu', (e) => e.preventDefault());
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

  const mixCard = document.createElement('section');
  mixCard.className = 's2-panel s2-mix-panel';
  mixCard.dataset.section = 'mix';
  mixCard.innerHTML = '<div class="s2-panel-head"><span class="s2-panel-title">MIXER</span></div>';
  const mixGrid = document.createElement('div');
  mixGrid.className = 's2-mix-grid';
  const mixSrcCol = document.createElement('div');
  mixSrcCol.className = 's2-mix-col s2-mix-col-src';
  const mixOutCol = document.createElement('div');
  mixOutCol.className = 's2-mix-col s2-mix-col-out';
  mixGrid.appendChild(mixSrcCol);
  mixGrid.appendChild(mixOutCol);
  // One horizontal channel row: header (click to enable) | faders | routing
  const mixRow = (col, name, enableId, cls) => {
    const strip = document.createElement('div');
    strip.className = cls || 's2-mix-strip';
    const head = document.createElement('div');
    head.className = 's2-mix-head';
    const lbl = document.createElement('span');
    lbl.textContent = name;
    if (enableId != null) {
      const led = makeLedButton(enableId, `Enable ${name}`);
      head.appendChild(led);
      head.classList.add('is-clickable');
      head.addEventListener('click', (e) => {
        if (e.target !== led) led.click();
      });
      const syncOff = () => strip.classList.toggle('is-off', engine.getParam(enableId) < 0.5);
      registerSync(enableId, syncOff);
      syncOff();
    }
    head.appendChild(lbl);
    strip.appendChild(head);
    const faders = document.createElement('div');
    faders.className = 's2-mix-faders';
    strip.appendChild(faders);
    const tail = document.createElement('div');
    tail.className = 's2-mix-tail';
    strip.appendChild(tail);
    col.appendChild(strip);
    return { strip, faders, tail };
  };
  const mixRoute = (id, name) => {
    const sel = makeSelect(id, OSC_ROUTE_NAMES, 's2-mix-route');
    sel.setAttribute('aria-label', `${name} routing`);
    return sel;
  };
  {
    const st = mixRow(mixSrcCol, 'SUB', PARAM_ID.SUB_ENABLED);
    mountParamFader(st.faders, PARAM_ID.SUB_LEVEL, { label: 'LEVEL', color: '#75c240' });
    mountParamFader(st.faders, PARAM_ID.SUB_PAN, { label: 'PAN', color: '#2ba6e1' });
    st.tail.appendChild(makeToggle(PARAM_ID.SUB_DIRECT_OUT, 'DIRECT OUT', 'is-cyan'));
  }
  for (let o = 0; o < 3; o++) {
    const name = ['OSC A', 'OSC B', 'OSC C'][o];
    const st = mixRow(mixSrcCol, name, oscParam(o, 0));
    mountParamFader(st.faders, oscParam(o, 18), { label: 'LEVEL', color: '#75c240' });
    mountParamFader(st.faders, oscParam(o, 17), { label: 'PAN', color: '#2ba6e1' });
    st.tail.appendChild(mixRoute(oscParam(o, 19), name));
  }
  {
    const st = mixRow(mixSrcCol, 'NOISE', PARAM_ID.NOISE_ENABLED);
    st.faders.classList.add('is-single');
    mountParamFader(st.faders, PARAM_ID.NOISE_LEVEL, { label: 'LEVEL', color: '#75c240' });
    st.tail.appendChild(mixRoute(PARAM_ID.NOISE_ROUTE, 'NOISE'));
  }
  for (let f = 0; f < 2; f++) {
    const base = 180 + f * 10;
    const st = mixRow(mixOutCol, `FILTER ${f + 1}`, base);
    st.strip.classList.add('s2-mix-filter');
    mountParamFader(st.faders, base + 2, { label: 'CUTOFF', color: '#eab308' });
    mountParamFader(st.faders, base + 3, { label: 'RES', color: '#eab308' });
    mountParamFader(st.faders, base + 6, { label: 'MIX', color: '#eab308' });
    const typeSel = makeSelect(base + 1, FILTER_TYPE_NAMES, 's2-mix-route');
    typeSel.setAttribute('aria-label', `Filter ${f + 1} type`);
    st.tail.appendChild(typeSel);
  }
  {
    const st = mixRow(mixOutCol, 'MAIN', null, 's2-mix-main');
    st.faders.classList.add('is-single');
    mountParamFader(st.faders, PARAM_ID.MASTER_GAIN, { label: 'LEVEL', color: '#ff6b8b' });
    st.tail.appendChild(makeToggle(PARAM_ID.FILTER_SERIES, 'F1 > F2 SERIES', 'is-cyan'));
  }
  mixCard.appendChild(mixGrid);
  pageRow.appendChild(mixCard);

  // --- ARPEGGIATOR ---
  const arpCard = document.createElement('section');
  arpCard.className = 's2-panel s2-arp-panel';
  arpCard.dataset.section = 'seq';
  const arpHead = document.createElement('div');
  arpHead.className = 's2-panel-head';
  arpHead.appendChild(makeLedButton(1500, 'Enable arpeggiator'));
  arpHead.insertAdjacentHTML('beforeend', '<span class="s2-panel-title">ARPEGGIATOR</span>');
  arpHead.appendChild(makeToggle(1506, 'LATCH', 'is-cyan'));
  arpCard.appendChild(arpHead);
  const arpBody = document.createElement('div');
  arpBody.className = 's2-arp-body';
  const arpSelRow = document.createElement('div');
  arpSelRow.className = 's2-inline-row';
  const arpMode = makeSelect(1501, ARP_MODE_NAMES, 's2-lfo-sel');
  arpMode.setAttribute('aria-label', 'Arp mode');
  const arpRate = makeSelect(1502, ARP_RATE_NAMES, 's2-lfo-sel');
  arpRate.setAttribute('aria-label', 'Arp rate');
  arpSelRow.appendChild(arpMode);
  arpSelRow.appendChild(arpRate);
  arpSelRow.appendChild(makeStepper(1503, 1, 4, 'OCT'));
  arpBody.appendChild(arpSelRow);
  const arpKnobs = document.createElement('div');
  arpKnobs.className = 's2-knob-row';
  mountParamKnob(arpKnobs, 1504, { label: 'GATE', size: 42, color: '#f2a33a' });
  mountParamKnob(arpKnobs, 1505, { label: 'SWING', size: 42, color: '#f2a33a' });
  arpBody.appendChild(arpKnobs);
  const arpNote = document.createElement('div');
  arpNote.className = 's2-knob-menu-empty';
  arpNote.textContent = 'Hold keys on the keyboard to arpeggiate. Latch keeps them going.';
  arpBody.appendChild(arpNote);
  arpCard.appendChild(arpBody);
  pageRow.appendChild(arpCard);

  // --- CLIP SEQUENCER ---
  const NOTE_NAMES = ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B'];
  const noteName = (n) => (n < 0 ? '·' : NOTE_NAMES[n % 12] + (Math.floor(n / 12) - 1));
  const clipCard = document.createElement('section');
  clipCard.className = 's2-panel s2-clip-panel';
  clipCard.dataset.section = 'seq';
  const clipHead = document.createElement('div');
  clipHead.className = 's2-panel-head';
  clipHead.innerHTML = '<span class="s2-panel-title">CLIP SEQUENCER</span>';
  const clipUse = document.createElement('button');
  clipUse.type = 'button';
  clipUse.className = 's2-toggle is-cyan';
  clipUse.textContent = 'USE CLIP';
  clipUse.title = 'Play this clip as the sequencer pattern';
  clipUse.addEventListener('click', () => {
    const on = Math.round(engine.getParam(PARAM_ID.PATTERN_IDX)) === CLIP_PATTERN_INDEX;
    engine.setParam(PARAM_ID.PATTERN_IDX, on ? 0 : CLIP_PATTERN_INDEX, true);
  });
  clipHead.appendChild(clipUse);
  clipHead.appendChild(makeToggle(PARAM_ID.PATTERN_PLAY, 'PLAY', 'is-cyan'));
  clipHead.appendChild(makeStepper(1664, 1, CLIP_STEPS, 'LEN'));
  clipCard.appendChild(clipHead);

  let clipSel = 0;
  let clipLastNote = 36;
  const clipGrid = document.createElement('div');
  clipGrid.className = 's2-clip-grid';
  const clipCells = [];
  for (let st = 0; st < CLIP_STEPS; st++) {
    const c = document.createElement('button');
    c.type = 'button';
    c.className = 's2-clip-cell';
    c.setAttribute('aria-label', `Step ${st + 1}`);
    c.addEventListener('click', () => {
      if (clipSel === st) {
        const cur = Math.round(engine.getParam(clipParam(st, 0)));
        engine.setParam(clipParam(st, 0), cur < 0 ? clipLastNote : -1, true);
      } else {
        clipSel = st;
      }
      syncClip();
    });
    clipGrid.appendChild(c);
    clipCells.push(c);
  }
  clipCard.appendChild(clipGrid);

  const clipEdit = document.createElement('div');
  clipEdit.className = 's2-clip-edit';
  const clipSelLbl = document.createElement('span');
  clipSelLbl.className = 's2-step-val s2-clip-sel';
  clipEdit.appendChild(clipSelLbl);
  const clipNudge = (label, delta, aria) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 's2-step-btn s2-clip-btn';
    b.textContent = label;
    b.setAttribute('aria-label', aria);
    b.addEventListener('click', () => {
      const cur = Math.round(engine.getParam(clipParam(clipSel, 0)));
      const next = cur < 0 ? clipLastNote : Math.max(0, Math.min(127, cur + delta));
      clipLastNote = next;
      engine.setParam(clipParam(clipSel, 0), next, true);
      syncClip();
    });
    clipEdit.appendChild(b);
  };
  clipNudge('−12', -12, 'Octave down');
  clipNudge('−1', -1, 'Semitone down');
  clipNudge('+1', 1, 'Semitone up');
  clipNudge('+12', 12, 'Octave up');
  const clipRest = document.createElement('button');
  clipRest.type = 'button';
  clipRest.className = 's2-toggle';
  clipRest.textContent = 'REST';
  clipRest.addEventListener('click', () => {
    engine.setParam(clipParam(clipSel, 0), -1, true);
    syncClip();
  });
  clipEdit.appendChild(clipRest);
  const clipVel = document.createElement('input');
  clipVel.type = 'range';
  clipVel.min = '0.05';
  clipVel.max = '1';
  clipVel.step = '0.01';
  clipVel.className = 's2-mtx-range';
  clipVel.setAttribute('aria-label', 'Step velocity');
  clipVel.addEventListener('input', () => engine.setParam(clipParam(clipSel, 1), Number(clipVel.value), false));
  clipVel.addEventListener('change', () => engine.pushUndo());
  const clipVelLbl = document.createElement('span');
  clipVelLbl.className = 's2-micro-lbl';
  clipVelLbl.textContent = 'VEL';
  clipEdit.appendChild(clipVelLbl);
  clipEdit.appendChild(clipVel);
  const clipClear = document.createElement('button');
  clipClear.type = 'button';
  clipClear.className = 's2-toggle';
  clipClear.textContent = 'CLEAR';
  clipClear.addEventListener('click', () => {
    engine.pushUndo();
    for (let st = 0; st < CLIP_STEPS; st++) engine.setParam(clipParam(st, 0), -1, false);
    syncClip();
  });
  clipEdit.appendChild(clipClear);
  clipCard.appendChild(clipEdit);
  pageRow.appendChild(clipCard);

  let clipPlayStep = -1;
  function syncClip() {
    const len = Math.round(engine.getParam(1664));
    const isClip = Math.round(engine.getParam(PARAM_ID.PATTERN_IDX)) === CLIP_PATTERN_INDEX;
    clipUse.classList.toggle('is-active', isClip);
    clipUse.setAttribute('aria-pressed', isClip ? 'true' : 'false');
    for (let st = 0; st < CLIP_STEPS; st++) {
      const n = Math.round(engine.getParam(clipParam(st, 0)));
      const c = clipCells[st];
      c.textContent = noteName(n);
      c.classList.toggle('is-on', n >= 0);
      c.classList.toggle('is-selected', st === clipSel);
      c.classList.toggle('is-off', st >= len);
      c.classList.toggle('is-playing', st === clipPlayStep);
      c.style.setProperty('--vel', String(engine.getParam(clipParam(st, 1))));
    }
    const sn = Math.round(engine.getParam(clipParam(clipSel, 0)));
    if (sn >= 0) clipLastNote = sn;
    clipSelLbl.textContent = `STEP ${clipSel + 1}: ${sn < 0 ? 'REST' : noteName(sn)}`;
    clipVel.value = String(engine.getParam(clipParam(clipSel, 1)));
  }
  function tickClip(t) {
    let step = -1;
    if (
      t && t.length > 807 &&
      engine.getParam(PARAM_ID.PATTERN_PLAY) >= 0.5 &&
      Math.round(engine.getParam(PARAM_ID.PATTERN_IDX)) === CLIP_PATTERN_INDEX
    ) {
      step = Math.round(t[807]) % Math.max(1, Math.round(engine.getParam(1664)));
    }
    if (step !== clipPlayStep) {
      if (clipPlayStep >= 0) clipCells[clipPlayStep].classList.remove('is-playing');
      clipPlayStep = step;
      if (step >= 0 && clipCells[step]) clipCells[step].classList.add('is-playing');
    }
  }
  syncClip();

  // ==========================================================
  // ROW 3: FX RACK + LIVE OSCILLOSCOPE + 12-SLOT MOD MATRIX
  // ==========================================================
  const lowerRow = document.createElement('div');
  lowerRow.className = 'synth-lower-row';
  pageArea.appendChild(lowerRow);

  // --- FX RACK + SCOPE ---
  const fxCard = document.createElement('section');
  fxCard.className = 's2-panel s2-fx-panel';
  fxCard.dataset.section = 'fx';

  const fxHead = document.createElement('div');
  fxHead.className = 's2-fx-side';
  fxHead.innerHTML = '<span class="s2-panel-title s2-fx-side-title">FX RACK</span>';
  const fxList = document.createElement('div');
  fxList.className = 's2-fx-list';
  fxList.setAttribute('role', 'list');
  const fxDropLine = document.createElement('div');
  fxDropLine.className = 's2-fx-drop';
  fxDropLine.hidden = true;
  fxList.appendChild(fxDropLine);
  fxHead.appendChild(fxList);
  const scopeCanvas = document.createElement('canvas');
  scopeCanvas.width = 220;
  scopeCanvas.height = 42;
  scopeCanvas.className = 's2-scope-canvas';
  fxHead.appendChild(scopeCanvas);
  const fxBody = document.createElement('div');
  fxBody.className = 's2-fx-body';
  fxBody.appendChild(fxHead);
  fxCard.appendChild(fxBody);

  const fxGrid = document.createElement('div');
  fxGrid.className = 's2-fx-grid';

  // Module 1: Distortion
  const distBox = document.createElement('div');
  distBox.className = 's2-fx-mod';
  const distHead = document.createElement('div');
  distHead.className = 's2-fx-mod-head';
  distHead.appendChild(makeLedButton(PARAM_ID.FX_DIST_EN, 'Enable Distortion'));
  distHead.insertAdjacentHTML('beforeend', '<span>DISTORTION</span>');
  distHead.appendChild(makeSelect(PARAM_ID.FX_DIST_TYPE, DIST_TYPE_NAMES, 's2-fx-sel'));
  distBox.appendChild(distHead);
  const distKnobs = document.createElement('div');
  distKnobs.className = 's2-knob-row';
  mountParamKnob(distKnobs, PARAM_ID.FX_DIST_DRIVE, { label: 'DRIVE', size: 40, color: '#eab308' });
  mountParamKnob(distKnobs, PARAM_ID.FX_DIST_MIX, { label: 'MIX', size: 40, color: '#eab308' });
  mountParamKnob(distKnobs, PARAM_ID.FX_DIST_SPLIT_HZ, { label: 'SPLIT', size: 40, color: '#2ba6e1' });
  distBox.appendChild(distKnobs);
  fxGrid.appendChild(distBox);

  // Module 2: Hyper / Dimension
  const hypBox = document.createElement('div');
  hypBox.className = 's2-fx-mod';
  const hypHead = document.createElement('div');
  hypHead.className = 's2-fx-mod-head';
  hypHead.appendChild(makeLedButton(PARAM_ID.FX_HYPER_EN, 'Enable Hyper/Dim'));
  hypHead.insertAdjacentHTML('beforeend', '<span>HYPER / DIM</span>');
  hypBox.appendChild(hypHead);
  const hypKnobs = document.createElement('div');
  hypKnobs.className = 's2-knob-row';
  mountParamKnob(hypKnobs, PARAM_ID.FX_HYPER_MIX, { label: 'HYP MIX', size: 38, color: '#2ba6e1' });
  mountParamKnob(hypKnobs, PARAM_ID.FX_HYPER_DETUNE, { label: 'DETUNE', size: 38, color: '#2ba6e1' });
  mountParamKnob(hypKnobs, PARAM_ID.FX_DIM_SIZE, { label: 'DIM SZ', size: 38, color: '#2ba6e1' });
  mountParamKnob(hypKnobs, PARAM_ID.FX_DIM_MIX, { label: 'DIM MIX', size: 38, color: '#2ba6e1' });
  hypBox.appendChild(hypKnobs);
  fxGrid.appendChild(hypBox);

  // Module 3: 3-Band OTT
  const ottBox = document.createElement('div');
  ottBox.className = 's2-fx-mod';
  const ottHead = document.createElement('div');
  ottHead.className = 's2-fx-mod-head';
  ottHead.appendChild(makeLedButton(PARAM_ID.FX_OTT_EN, 'Enable OTT Compressor'));
  ottHead.insertAdjacentHTML('beforeend', '<span>3-BAND OTT</span>');
  ottBox.appendChild(ottHead);
  const ottKnobs = document.createElement('div');
  ottKnobs.className = 's2-knob-row';
  mountParamKnob(ottKnobs, PARAM_ID.FX_OTT_DEPTH, { label: 'DEPTH', size: 40, color: '#75c240' });
  mountParamKnob(ottKnobs, PARAM_ID.FX_OTT_TIME, { label: 'TIME', size: 40, color: '#75c240' });
  mountParamKnob(ottKnobs, PARAM_ID.FX_MONO_BELOW_HZ, { label: 'MONO <', size: 40, color: '#2ba6e1' });
  ottBox.appendChild(ottKnobs);
  fxGrid.appendChild(ottBox);

  // Module 4: Ping-Pong Delay
  const delBox = document.createElement('div');
  delBox.className = 's2-fx-mod';
  const delHead = document.createElement('div');
  delHead.className = 's2-fx-mod-head';
  delHead.appendChild(makeLedButton(PARAM_ID.FX_DELAY_EN, 'Enable Delay'));
  delHead.insertAdjacentHTML('beforeend', '<span>PING-PONG DELAY</span>');
  delBox.appendChild(delHead);
  const delKnobs = document.createElement('div');
  delKnobs.className = 's2-knob-row';
  mountParamKnob(delKnobs, PARAM_ID.FX_DELAY_MS, { label: 'TIME', size: 40, color: '#b25efc' });
  mountParamKnob(delKnobs, PARAM_ID.FX_DELAY_FB, { label: 'FDBK', size: 40, color: '#b25efc' });
  mountParamKnob(delKnobs, PARAM_ID.FX_DELAY_MIX, { label: 'MIX', size: 40, color: '#b25efc' });
  delBox.appendChild(delKnobs);
  fxGrid.appendChild(delBox);

  const fxBoxes = new Array(FX_MODULE_NAMES.length).fill(null);
  const fxListItems = new Array(FX_MODULE_NAMES.length).fill(null);
  let fxFocusBox = null;
  let fxFocusItem = null;

  function syncFxStickyTop() {
    let top = 0;
    const bars = [document.querySelector('.app-nav'), root.querySelector('.s2-map-bar')];
    for (let i = 0; i < bars.length; i++) {
      const el = bars[i];
      if (!el || !el.offsetParent) continue;
      const cs = getComputedStyle(el);
      if (cs.position === 'sticky') top = Math.max(top, (parseFloat(cs.top) || 0) + el.offsetHeight);
    }
    fxList.style.setProperty('--fx-sticky-top', `${top}px`);
  }
  window.addEventListener('resize', syncFxStickyTop);
  setTimeout(syncFxStickyTop, 0);

  function focusFx(box, item, scroll) {
    if (scroll) syncFxStickyTop();
    if (fxFocusBox) fxFocusBox.classList.remove('is-focus');
    if (fxFocusItem) fxFocusItem.classList.remove('is-focus');
    fxFocusBox = box;
    fxFocusItem = item;
    box.classList.add('is-focus');
    item.classList.add('is-focus');
    if (!scroll) return;
    const inner = fxGrid.scrollHeight > fxGrid.clientHeight + 2 && /auto|scroll/.test(getComputedStyle(fxGrid).overflowY);
    if (inner) {
      const top = box.getBoundingClientRect().top - fxGrid.getBoundingClientRect().top + fxGrid.scrollTop;
      fxGrid.scrollTo({ top: Math.max(0, top - 4), behavior: 'smooth' });
    } else {
      const lr = fxList.getBoundingClientRect();
      const stuck = getComputedStyle(fxList).position === 'sticky';
      const off = stuck ? (parseFloat(getComputedStyle(fxList).top) || 0) + lr.height + 6 : 6;
      const sc = document.scrollingElement || document.documentElement;
      window.scrollTo({ top: Math.max(0, box.getBoundingClientRect().top + sc.scrollTop - off), behavior: 'smooth' });
    }
    if (item.scrollIntoView && fxList.scrollWidth > fxList.clientWidth + 2) {
      fxList.scrollTo({ left: Math.max(0, item.offsetLeft - (fxList.clientWidth - item.offsetWidth) / 2), behavior: 'smooth' });
    }
  }

  function makeFxListItem(box, title, enableId, moduleId) {
    const item = document.createElement('div');
    item.className = 's2-fx-li';
    item.setAttribute('role', 'listitem');
    const grip = document.createElement('span');
    grip.className = 's2-fx-grip';
    if (moduleId != null) {
      grip.textContent = '\u2261';
      grip.title = 'Drag to reorder';
      bindFxDrag(grip, item, moduleId);
    }
    item.appendChild(grip);
    if (enableId != null) item.appendChild(makeLedButton(enableId, `Enable ${title}`));
    else item.insertAdjacentHTML('beforeend', '<span class="s2-fx-li-noled"></span>');
    const name = document.createElement('button');
    name.type = 'button';
    name.className = 's2-fx-li-name';
    name.textContent = title;
    name.setAttribute('aria-label', `Show ${title}`);
    name.addEventListener('click', () => focusFx(box, item, true));
    item.appendChild(name);
    const pos = document.createElement('span');
    pos.className = 's2-fx-li-pos';
    item.appendChild(pos);
    box.addEventListener('pointerdown', () => focusFx(box, item, false));
    return item;
  }

  function writeFxOrder(order) {
    engine.pushUndo();
    for (let k = 0; k < order.length; k++) engine.setParam(1400 + k, order[k], false);
    syncFxOrder();
  }

  function bindFxDrag(grip, item, moduleId) {
    let drag = null;
    const slotAt = (e) => {
      const order = readFxOrder();
      const vertical = getComputedStyle(fxList).flexDirection === 'column';
      const p = vertical ? e.clientY : e.clientX;
      let idx = 0;
      let edge = 0;
      for (let i = 0; i < order.length; i++) {
        const el = fxListItems[order[i]];
        const r = el.getBoundingClientRect();
        const a = vertical ? r.top : r.left;
        const b = vertical ? r.bottom : r.right;
        if (p > (a + b) / 2) {
          idx = i + 1;
          edge = vertical ? el.offsetTop + el.offsetHeight : el.offsetLeft + el.offsetWidth;
        } else if (i === 0) {
          edge = vertical ? el.offsetTop : el.offsetLeft;
        }
      }
      return { idx, edge, vertical };
    };
    grip.addEventListener('pointerdown', (e) => {
      e.preventDefault();
      drag = { idx: -1 };
      try { grip.setPointerCapture(e.pointerId); } catch (_) {}
      item.classList.add('is-dragging');
    });
    grip.addEventListener('pointermove', (e) => {
      if (!drag) return;
      const s = slotAt(e);
      drag.idx = s.idx;
      fxDropLine.hidden = false;
      fxDropLine.classList.toggle('is-h', !s.vertical);
      fxDropLine.style.top = s.vertical ? `${s.edge - 1}px` : '';
      fxDropLine.style.left = s.vertical ? '' : `${s.edge - 1}px`;
      const lr = fxList.getBoundingClientRect();
      if (s.vertical) {
        if (e.clientY < lr.top + 18) fxList.scrollTop -= 8;
        else if (e.clientY > lr.bottom - 18) fxList.scrollTop += 8;
      } else if (e.clientX < lr.left + 28) fxList.scrollLeft -= 10;
      else if (e.clientX > lr.right - 28) fxList.scrollLeft += 10;
    });
    const end = (commit) => {
      if (!drag) return;
      const idx = drag.idx;
      drag = null;
      item.classList.remove('is-dragging');
      fxDropLine.hidden = true;
      if (!commit || idx < 0) return;
      const order = readFxOrder();
      const from = order.indexOf(moduleId);
      const to = idx > from ? idx - 1 : idx;
      if (from < 0 || to === from) return;
      order.splice(from, 1);
      order.splice(to, 0, moduleId);
      writeFxOrder(order);
    };
    grip.addEventListener('pointerup', () => end(true));
    grip.addEventListener('pointercancel', () => end(false));
  }

  function readFxOrder() {
    const seen = new Set();
    const order = [];
    for (let i = 0; i < FX_MODULE_NAMES.length; i++) {
      const m = Math.round(engine.getParam(1400 + i));
      if (m >= 0 && m < FX_MODULE_NAMES.length && !seen.has(m)) {
        seen.add(m);
        order.push(m);
      }
    }
    for (let m = 0; m < FX_MODULE_NAMES.length; m++) if (!seen.has(m)) order.push(m);
    return order;
  }

  function syncFxOrder() {
    const order = readFxOrder();
    for (let i = 0; i < order.length; i++) {
      const box = fxBoxes[order[i]];
      if (!box) continue;
      fxGrid.appendChild(box);
      const pos = box.querySelector('.s2-fx-pos');
      if (pos) pos.textContent = String(i + 1);
      const li = fxListItems[order[i]];
      if (li) {
        fxList.appendChild(li);
        li.querySelector('.s2-fx-li-pos').textContent = String(i + 1);
      }
    }
    fxGrid.appendChild(fxUtilBox);
    fxGrid.appendChild(fxEqBox);
    fxList.appendChild(fxUtilItem);
    fxList.appendChild(fxEqItem);
  }

  function moveFx(moduleId, dir) {
    const order = readFxOrder();
    const i = order.indexOf(moduleId);
    const j = i + dir;
    if (i < 0 || j < 0 || j >= order.length) return;
    order[i] = order[j];
    order[j] = moduleId;
    writeFxOrder(order);
  }

  function decorateFx(box, head, moduleId, enableId) {
    fxBoxes[moduleId] = box;
    fxListItems[moduleId] = makeFxListItem(box, head.querySelector('span').textContent, enableId, moduleId);
    const tools = document.createElement('div');
    tools.className = 's2-fx-tools';
    const pos = document.createElement('span');
    pos.className = 's2-fx-pos';
    tools.appendChild(pos);
    const split = makeSelect(1420 + moduleId, FX_SPLIT_NAMES, 's2-fx-split');
    split.title = 'Process only part of the signal';
    split.setAttribute('aria-label', `${FX_MODULE_NAMES[moduleId]} splitter`);
    tools.appendChild(split);
    const up = document.createElement('button');
    up.type = 'button';
    up.className = 's2-step-btn';
    up.textContent = '▲';
    up.setAttribute('aria-label', `Move ${FX_MODULE_NAMES[moduleId]} earlier`);
    up.addEventListener('click', () => moveFx(moduleId, -1));
    const down = document.createElement('button');
    down.type = 'button';
    down.className = 's2-step-btn';
    down.textContent = '▼';
    down.setAttribute('aria-label', `Move ${FX_MODULE_NAMES[moduleId]} later`);
    down.addEventListener('click', () => moveFx(moduleId, 1));
    tools.appendChild(up);
    tools.appendChild(down);
    head.appendChild(tools);
  }

  decorateFx(distBox, distHead, 0, PARAM_ID.FX_DIST_EN);
  decorateFx(hypBox, hypHead, 1, PARAM_ID.FX_HYPER_EN);
  decorateFx(ottBox, ottHead, 2, PARAM_ID.FX_OTT_EN);
  decorateFx(delBox, delHead, 3, PARAM_ID.FX_DELAY_EN);

  // [moduleId, title, ext base, color, [[offset, label], ...]]
  const extFx = [
    [4, 'CHORUS', 0, '#2ba6e1', [[1, 'RATE'], [2, 'DEPTH'], [3, 'MIX']]],
    [5, 'FLANGER', 5, '#2ba6e1', [[1, 'RATE'], [2, 'DEPTH'], [3, 'FDBK'], [4, 'MIX']]],
    [6, 'PHASER', 10, '#2ba6e1', [[1, 'RATE'], [2, 'DEPTH'], [3, 'FDBK'], [4, 'MIX']]],
    [7, 'REVERB', 15, '#b25efc', [[1, 'SIZE'], [2, 'DAMP'], [3, 'WIDTH'], [4, 'MIX']]],
    [8, 'COMPRESSOR', 20, '#75c240', [[1, 'THRESH'], [2, 'RATIO'], [3, 'ATK'], [4, 'REL'], [5, 'MAKEUP']]],
    [9, 'EQ', 30, '#eab308', [[1, 'LOW'], [2, 'LO HZ'], [3, 'MID'], [4, 'MID HZ'], [5, 'MID Q'], [6, 'HIGH'], [7, 'HI HZ']]],
    [10, 'FREQ SHIFTER', 40, '#ff6b8b', [[1, 'SHIFT'], [2, 'FDBK'], [3, 'MIX']]],
  ];
  for (let i = 0; i < extFx.length; i++) {
    const [moduleId, title, base, color, knobs] = extFx[i];
    const box = document.createElement('div');
    box.className = 's2-fx-mod';
    const head = document.createElement('div');
    head.className = 's2-fx-mod-head';
    head.appendChild(makeLedButton(1440 + base, `Enable ${FX_MODULE_NAMES[moduleId]}`));
    const lbl = document.createElement('span');
    lbl.textContent = title;
    head.appendChild(lbl);
    box.appendChild(head);
    const row = document.createElement('div');
    row.className = 's2-knob-row';
    for (let k = 0; k < knobs.length; k++) {
      mountParamKnob(row, 1440 + base + knobs[k][0], { label: knobs[k][1], size: 38, color });
    }
    box.appendChild(row);
    decorateFx(box, head, moduleId, 1440 + base);
  }

  const fxUtilBox = document.createElement('div');
  fxUtilBox.className = 's2-fx-mod';
  fxUtilBox.innerHTML = '<div class="s2-fx-mod-head"><span>SPLITTER CROSSOVER</span></div>';
  const fxUtilRow = document.createElement('div');
  fxUtilRow.className = 's2-knob-row';
  mountParamKnob(fxUtilRow, 1431, { label: 'LOW / HIGH', size: 40, color: '#2ba6e1' });
  fxUtilBox.appendChild(fxUtilRow);
  const fxEqBox = document.createElement('div');
  fxEqBox.className = 's2-fx-mod s2-fx-dyneq';
  const fxEqHead = document.createElement('div');
  fxEqHead.className = 's2-fx-mod-head';
  fxEqHead.appendChild(makeLedButton(400, 'Enable Dynamic EQ'));
  fxEqHead.insertAdjacentHTML('beforeend', '<span>DYNAMIC EQ</span><span class="s2-fx-pos">POST</span>');
  const fxEqOpen = document.createElement('button');
  fxEqOpen.type = 'button';
  fxEqOpen.className = 's2-toggle is-cyan';
  fxEqOpen.style.marginLeft = 'auto';
  fxEqOpen.textContent = 'OPEN EDITOR';
  fxEqOpen.addEventListener('click', () => {
    const app = window.__BASS_SYNTH_APP__;
    if (app && typeof app.setView === 'function') app.setView('eq');
  });
  fxEqHead.appendChild(fxEqOpen);
  fxEqBox.appendChild(fxEqHead);
  const fxEqRow = document.createElement('div');
  fxEqRow.className = 's2-knob-row';
  mountParamKnob(fxEqRow, 401, { label: 'DRY/WET', size: 38, color: '#eab308' });
  mountParamKnob(fxEqRow, 402, { label: 'SHIFT', size: 38, color: '#eab308' });
  mountParamKnob(fxEqRow, 403, { label: 'IN', size: 38, color: '#eab308' });
  mountParamKnob(fxEqRow, 404, { label: 'OUT', size: 38, color: '#eab308' });
  fxEqBox.appendChild(fxEqRow);
  const fxUtilItem = makeFxListItem(fxUtilBox, 'SPLITTER CROSSOVER', null, null);
  const fxEqItem = makeFxListItem(fxEqBox, 'DYNAMIC EQ', 400, null);
  fxUtilItem.querySelector('.s2-fx-li-pos').textContent = 'X';
  fxEqItem.querySelector('.s2-fx-li-pos').textContent = 'POST';
  for (let i = 0; i < FX_MODULE_NAMES.length; i++) registerSync(1400 + i, () => syncFxOrder());
  syncFxOrder();

  fxBody.appendChild(fxGrid);
  lowerRow.appendChild(fxCard);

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

  // --- 32-SLOT MODULATION MATRIX ---
  const mtxCard = document.createElement('section');
  mtxCard.className = 's2-panel s2-matrix-panel';
  mtxCard.dataset.section = 'matrix';

  const mtxHead = document.createElement('div');
  mtxHead.className = 's2-panel-head';
  const mtxTitle = document.createElement('span');
  mtxTitle.className = 's2-panel-title';
  mtxHead.appendChild(mtxTitle);
  mtxCard.appendChild(mtxHead);

  const mtxTable = document.createElement('div');
  mtxTable.className = 's2-matrix-list';
  const mtxRows = [];

  for (let slot = 0; slot < MOD_SLOT_COUNT; slot++) {
    const row = document.createElement('div');
    row.className = 's2-matrix-row';

    const idxLbl = document.createElement('span');
    idxLbl.className = 's2-matrix-idx';
    idxLbl.textContent = String(slot + 1).padStart(2, '0');

    const pSrc = matrixParam(slot, 0);
    const pDst = matrixParam(slot, 1);
    const pAmt = matrixParam(slot, 2);
    const pBip = matrixParam(slot, 3);
    const pByp = matrixParam(slot, 4);

    const srcSel = makeSelect(pSrc, MOD_SOURCE_NAMES, 's2-mtx-sel');

    const dstSel = document.createElement('select');
    dstSel.className = 's2-select s2-mtx-sel';
    dstSel.setAttribute('aria-label', `Matrix ${slot + 1} destination`);
    const noneOpt = document.createElement('option');
    noneOpt.value = '0';
    noneOpt.textContent = 'None';
    dstSel.appendChild(noneOpt);
    for (let i = 0; i < MOD_DEST_IDS.length; i++) {
      const opt = document.createElement('option');
      opt.value = String(MOD_DEST_IDS[i]);
      opt.textContent = modDestName(MOD_DEST_IDS[i]);
      dstSel.appendChild(opt);
    }
    dstSel.addEventListener('change', () => {
      engine.setParam(pDst, Number(dstSel.value), true);
    });
    const syncDst = () => {
      dstSel.value = String(Math.round(engine.getParam(pDst)));
    };
    registerSync(pDst, syncDst);
    syncDst();

    const amtWrap = document.createElement('div');
    amtWrap.className = 's2-mtx-amt-wrap';
    const amtRange = document.createElement('input');
    amtRange.type = 'range';
    amtRange.min = '-1';
    amtRange.max = '1';
    amtRange.step = '0.01';
    amtRange.className = 's2-mtx-range';
    amtRange.setAttribute('aria-label', `Matrix ${slot + 1} amount`);
    const amtReadout = document.createElement('span');
    amtReadout.className = 's2-mtx-val';

    amtRange.addEventListener('input', () => {
      engine.setParam(pAmt, Number(amtRange.value), false);
    });
    amtRange.addEventListener('change', () => {
      engine.pushUndo();
    });
    const syncAmt = () => {
      const v = engine.getParam(pAmt);
      amtRange.value = String(v);
      amtReadout.textContent = Math.round(v * 100) + '%';
    };
    registerSync(pAmt, syncAmt);
    syncAmt();
    amtWrap.appendChild(amtRange);
    amtWrap.appendChild(amtReadout);

    const bipBtn = document.createElement('button');
    bipBtn.type = 'button';
    bipBtn.className = 's2-toggle s2-bip-btn';
    bipBtn.addEventListener('click', () => {
      const cur = engine.getParam(pBip) >= 0.5 ? 1 : 0;
      engine.setParam(pBip, cur ? 0 : 1, true);
    });
    const syncBip = () => {
      const b = engine.getParam(pBip) >= 0.5;
      bipBtn.textContent = b ? '↔' : '→';
      bipBtn.title = b ? 'Bipolar' : 'Unipolar';
      bipBtn.setAttribute('aria-label', bipBtn.title);
      bipBtn.classList.toggle('is-active', b);
    };
    registerSync(pBip, syncBip);
    syncBip();

    const bypBtn = document.createElement('button');
    bypBtn.type = 'button';
    bypBtn.className = 's2-toggle s2-bip-btn';
    bypBtn.textContent = 'B';
    bypBtn.title = 'Bypass this row';
    bypBtn.setAttribute('aria-label', 'Bypass this row');
    bypBtn.addEventListener('click', () => {
      engine.setParam(pByp, engine.getParam(pByp) >= 0.5 ? 0 : 1, true);
    });
    const syncByp = () => {
      const on = engine.getParam(pByp) >= 0.5;
      bypBtn.classList.toggle('is-active', on);
      row.classList.toggle('is-bypassed', on);
    };
    registerSync(pByp, syncByp);
    syncByp();

    const extra = document.createElement('div');
    extra.className = 's2-mtx-extra';
    const auxLbl = document.createElement('span');
    auxLbl.className = 's2-micro-lbl';
    auxLbl.textContent = '× AUX';
    const auxSel = makeSelect(matrixParam(slot, 5), MOD_SOURCE_NAMES, 's2-mtx-sel');
    auxSel.setAttribute('aria-label', `Matrix ${slot + 1} aux source`);
    const crvLbl = document.createElement('span');
    crvLbl.className = 's2-micro-lbl';
    crvLbl.textContent = 'CURVE';
    const pCrv = matrixParam(slot, 6);
    const crvRange = document.createElement('input');
    crvRange.type = 'range';
    crvRange.min = '-1';
    crvRange.max = '1';
    crvRange.step = '0.01';
    crvRange.className = 's2-mtx-range';
    crvRange.setAttribute('aria-label', `Matrix ${slot + 1} curve`);
    crvRange.addEventListener('input', () => engine.setParam(pCrv, Number(crvRange.value), false));
    crvRange.addEventListener('change', () => engine.pushUndo());
    crvRange.addEventListener('dblclick', () => engine.setParam(pCrv, 0, true));
    const syncCrv = () => {
      crvRange.value = String(engine.getParam(pCrv));
    };
    registerSync(pCrv, syncCrv);
    syncCrv();
    const auxInv = makeToggle(matrixParam(slot, 7), 'INV', 'is-cyan');
    auxInv.classList.add('s2-mtx-inv');
    auxInv.title = 'Invert the aux source';
    auxInv.setAttribute('aria-label', `Matrix ${slot + 1} invert aux`);
    const outLbl = document.createElement('span');
    outLbl.className = 's2-micro-lbl';
    outLbl.textContent = 'OUT';
    const pOut = PARAM_ID.MOD_SLOT_OUTPUT_BASE + slot;
    const outRange = document.createElement('input');
    outRange.type = 'range';
    outRange.min = '0';
    outRange.max = '1';
    outRange.step = '0.01';
    outRange.className = 's2-mtx-range';
    outRange.setAttribute('aria-label', `Matrix ${slot + 1} output`);
    outRange.addEventListener('input', () => engine.setParam(pOut, Number(outRange.value), false));
    outRange.addEventListener('change', () => engine.pushUndo());
    outRange.addEventListener('dblclick', () => engine.setParam(pOut, 1, true));
    const syncOut = () => {
      outRange.value = String(engine.getParam(pOut));
    };
    registerSync(pOut, syncOut);
    syncOut();
    extra.appendChild(auxLbl);
    extra.appendChild(auxSel);
    extra.appendChild(auxInv);
    extra.appendChild(crvLbl);
    extra.appendChild(crvRange);
    extra.appendChild(outLbl);
    extra.appendChild(outRange);

    const delBtn = document.createElement('button');
    delBtn.type = 'button';
    delBtn.className = 's2-step-btn';
    delBtn.textContent = '×';
    delBtn.title = 'Clear this row';
    delBtn.setAttribute('aria-label', 'Clear this row');
    delBtn.addEventListener('click', () => {
      engine.pushUndo();
      clearSlot(slot);
    });

    row.appendChild(idxLbl);
    row.appendChild(srcSel);
    row.appendChild(dstSel);
    row.appendChild(amtWrap);
    row.appendChild(bipBtn);
    row.appendChild(bypBtn);
    row.appendChild(delBtn);
    row.appendChild(extra);
    mtxTable.appendChild(row);
    mtxRows.push(row);
  }
  mtxCard.appendChild(mtxTable);
  lowerRow.appendChild(mtxCard);

  // Show used rows plus the first empty one
  function syncMatrixRows() {
    let used = 0;
    let shownEmpty = false;
    for (let s = 0; s < MOD_SLOT_COUNT; s++) {
      const inUse =
        Math.round(engine.getParam(matrixParam(s, 0))) !== 0 ||
        Math.round(engine.getParam(matrixParam(s, 1))) !== 0;
      if (inUse) used++;
      const show = inUse || !shownEmpty;
      if (!inUse) shownEmpty = true;
      mtxRows[s].style.display = show ? '' : 'none';
    }
    syncSourceBadges();
    mtxTitle.textContent = `MOD MATRIX (${used}/${MOD_SLOT_COUNT} USED · SYNTH → EQ)`;
  }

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

  // Knob-ring span per unit of matrix amount, matching the engine's destination scaling
  function ringScale(pid, meta) {
    if (pid === 182 || pid === 192 || pid === 183 || pid === 193) return 1;
    if ((pid >= 230 && pid <= 269) || (pid >= 1100 && pid <= 1159)) return 1;
    if (pid >= 1440 && pid <= 1484) return 1;
    if (pid >= 100 && pid <= 159 && (pid - 100) % 20 === 5) return 0.5;
    return 1 / (meta.max - meta.min || 1);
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
      if (armedSource && src !== armedSource) continue;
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
      const scale = ringScale(pid, meta);
      const base = engine.getParam(pid);
      const live = accumLive[pid] * scale;
      let liveAbs;
      if (meta.log && meta.min > 0) {
        const baseNorm = Math.log(base / meta.min) / Math.log(meta.max / meta.min);
        const modNorm = Math.max(0, Math.min(1, baseNorm + live));
        liveAbs = meta.min * Math.pow(meta.max / meta.min, modNorm);
      } else {
        const span = meta.max - meta.min;
        liveAbs = Math.max(meta.min, Math.min(meta.max, base + live * span));
      }
      for (let i = 0; i < knobs.length; i++) knobs[i].setModulation(depth * scale, liveAbs, accumColor[pid]);
    });
  }

  function syncAll() {
    paramControls.forEach((fns) => {
      for (let i = 0; i < fns.length; i++) fns[i]();
    });
    for (let i = 0; i < oscDisplays.length; i++) oscDisplays[i]();
    drawFilterCanvas();
    drawEnvCanvas();
    drawLfoCanvas();
    syncClip();
    syncFxOrder();
    syncMatrixRows();
    updateKnobModRings(engine.getTelemetry());
  }

  function renderFrame(telemetry) {
    const t = telemetry || engine.getTelemetry();
    drawEnvCanvas(t);
    drawLfoCanvas(t);
    drawScope(t);
    tickClip(t);
    updateKnobModRings(t);
  }

  engine.on('param', (id) => {
    const fns = paramControls.get(id);
    if (fns) {
      for (let i = 0; i < fns.length; i++) fns[i]();
    }
    if (id >= 1200 && id <= 1359) drawLfoCanvas();
    if ((id >= 1600 && id <= 1664) || id === PARAM_ID.PATTERN_IDX) syncClip();
    if (id >= 800 && id <= 1055) {
      syncMatrixRows();
      updateKnobModRings(engine.getTelemetry());
    }
  });
  engine.on('refresh', syncAll);
  engine.on('preset', syncAll);

  syncAll();

  return {
    timeline,
    syncAll,
    renderFrame,
    setSubTab,
    onViewChange,
    navEl: subTabBar,
  };
}
