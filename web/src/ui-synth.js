// the reference synth-Inspired Bass Synthesizer UI (OSC A/B/C, Sub, Noise, Dual Filters, Mixer, Arp + Clip,
// Macros 1-8, ENV 1-4, LFO 1-10, 64-Slot Mod Matrix with drag-and-drop routing, reorderable FX Rack)

import { createContentLibrary, openContentBrowser } from './content-packs.js';
import { MULTISAMPLE_MODE, createInstrumentView, instrumentLabel, openInstrumentMenu } from './ui-multisample.js';
import { openSheet, closeActiveSheet } from './ui-shell.js';
import {
  ASSET_ACCEPT,
  ASSET_TARGET,
  WT_IMPORT_MODES,
  WT_MODE_SPLIT,
  currentNoiseId,
  importAndReport,
  onAssetChange,
  pickFiles,
  removeUserItem,
  setAssetHandler,
  useNoise,
  userLibrary,
} from './asset-import.js';
import {
  PARAM_ID,
  PARAM_META,
  rustLabels,
  WT_BANK_NAMES,
  SAMPLE_BANK_NAMES,
  OSC_MODE_NAMES,
  SAMPLE_LOOP_NAMES,
  WARP_MODE_NAMES,
  UNISON_STACK_NAMES,
  OSC_ROUTE_NAMES,
  SUB_SHAPE_NAMES,
  NOISE_TYPE_NAMES,
  STEAL_PRIORITY_NAMES,
  MOD_SOURCE_NAMES,
  MOD_SLOT_COUNT,
  MOD_SOURCE_ORDER,
  NUM_ENVS,
  NUM_MACROS,
  envSourceId,
  macroSourceId,
  macroParam,
  macroOfSource,
  modDestName,
  isModDest,
  modSourceColor,
  moduleSourceId,
  modRowStride,
  registerModKnob,
  oscParam,
  envParam,
  matrixParam,
  matrixSlotOf,
  createKnob,
  TELE,
  READOUT,
  paramToNorm,
  paramFromNorm,
  paramReadout,
  paramEditText,
  paramParseText,
  HARMONIC_SHAPES,
  WT_MORPH_NAMES,
  harmonicFill,
  noteName,
} from './params.js';
import { createModAssign } from './mod-assign.js';
import { mountLfoPanel } from './ui-lfo.js';
import { mountCurveEditor } from './ui-curve-edit.js';
import { CURVE_TARGET } from './web-audio.js';
import { createSeqContext } from './ui-seq.js';
import { mountArpUi } from './ui-arp.js';
import { mountClipUi } from './ui-clip.js';
import { mountLibrary } from './ui-library.js';
import { buildFilterPanel, buildFilterRoutePage, buildMixPage, buildMatrixPage } from './ui-pages.js';
import { mountFxRack } from './ui-fx.js';
import { setCardSummary, knobReadouts, mountBook, mountCardsWhenPhone } from './ui-shell.js';

export function mountSynthUi(container, host) {
  if (!container) throw new Error('mountSynthUi requires a container element');

  const root = document.createElement('div');
  root.className = 'synth-rack';
  root.dataset.subtab = 'osc';
  container.innerHTML = '';
  container.appendChild(root);

  const paramControls = new Map(); // paramId -> Array<() => void> sync callbacks
  const content = createContentLibrary(host);
  window.__BASS_SYNTH_CONTENT__ = content;
  // Imported tables and samples go into an oscillator through the content library
  setAssetHandler('wavetable', (o, entry) => content.select(o, 'wavetable', entry, { audition: false }));
  setAssetHandler('sample', (o, entry) => content.select(o, 'sample', entry, { audition: false }));
  // Sources, destinations, rings and depth handles of the whole page (mod-assign.js)
  const mod = createModAssign({
    host,
    root,
    matrixOp: (fn, args, opts) => matrixOp(fn, args, opts),
    matrixError: (code) => {
      if (MATRIX_ERRORS[code]) showMapToast(MATRIX_ERRORS[code]);
    },
    openKnobMenu: (id, anchor) => openKnobMenu(id, anchor),
    openSourceMenu: (src, anchor) => openSourceMenu(src, anchor),
    closeMenus: () => closeKnobMenu(),
    toast: (text) => showMapToast(text),
    showPopover: (anchor, build) => showPopover(anchor, build),
  });
  const markModDest = mod.markDest;
  const bindLongPress = mod.registerSource;
  const viewBand = mod.viewBand;

  const telEnv = (t, e) => {
    if (!t || t.length < TELE.len) return 0;
    return e < 3 ? t[TELE.env + e] : t[TELE.env4];
  };
  const telLfoX = (t, l) => {
    if (!t || t.length < TELE.len) return NaN;
    return l < 4 ? t[TELE.lfoX + l] : t[TELE.lfoXExt + l - 4];
  };
  const telLfoY = (t, l) => {
    if (!t || t.length < TELE.len) return NaN;
    return l < 4 ? t[TELE.lfoY + l] : t[TELE.lfoYExt + l - 4];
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
      host.setParam(id, Number(sel.value), true);
    });
    const sync = () => {
      sel.value = String(Math.round(host.getParam(id)));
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
      const cur = host.getParam(id) >= 0.5 ? 1 : 0;
      host.setParam(id, cur ? 0 : 1, true);
    });
    const sync = () => {
      const on = host.getParam(id) >= 0.5;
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
      const cur = host.getParam(id) >= 0.5 ? 1 : 0;
      host.setParam(id, cur ? 0 : 1, true);
    });
    const sync = () => {
      const on = host.getParam(id) >= 0.5;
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
      const cur = Math.round(host.getParam(id));
      host.setParam(id, Math.max(min, cur - 1), true);
    });
    inc.addEventListener('click', () => {
      const cur = Math.round(host.getParam(id));
      host.setParam(id, Math.min(max, cur + 1), true);
    });
    const sync = () => {
      const v = Math.round(host.getParam(id));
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

  // Every matrix edit is a Rust op (crates/wasm/src/matrix.rs); JS shows the result
  const MATRIX_ERRORS = {
    '-1': `All ${MOD_SLOT_COUNT} matrix slots are in use`,
    '-4': 'This control cannot be modulated',
    '-5': 'Every LFO is already in use',
    '-7': 'The matrix is locked (MENU → Lock Matrix)',
  };
  // Resolves with the Rust engine's result once the page has the changed params
  function matrixOp(fn, args, opts) {
    return host.matrixOp(fn, args, opts).then((r) => {
      if (MATRIX_ERRORS[r]) showMapToast(MATRIX_ERRORS[r]);
      return r;
    });
  }
  function findSlot(src, destId) {
    return host.matrixCall('mod_find', [src, destId]);
  }
  function clearSlot(s) {
    matrixOp('mod_clear', [s], { curves: true });
  }
  // New routings start at 50 %; centred controls get a bipolar routing, others unipolar (Rust: mod_assign).
  // Resolves with the routing's slot, negative when the Rust engine refused it.
  function routeSource(src, destId) {
    return matrixOp('mod_assign', [src, destId], { undo: true });
  }
  // Slots of the [slot, other end, bypassed, amount, ...] rows of a source or a destination
  function matrixRows(fn, key) {
    const stride = modRowStride();
    const b = host.matrixRead(fn, [key], stride);
    const out = [];
    for (let i = 0; i + stride <= b.length; i += stride) out.push(b[i]);
    return out;
  }

  // Oscillator module menu: Lock / Init / Copy / Copy (w/mods) / Paste; clipboard and rows live in the Rust engine
  function oscInitValues(o) {
    const vals = [];
    for (let k = 0; k < 20; k++) {
      const m = PARAM_META[oscParam(0, k)];
      vals.push(k === 0 ? host.getParam(oscParam(o, 0)) : m ? m.default : 0);
    }
    return vals;
  }
  function openOscMenu(o, anchor) {
    closeKnobMenu();
    const menu = document.createElement('div');
    menu.className = 's2-knob-menu';
    const t = document.createElement('div');
    t.className = 's2-knob-menu-title';
    t.textContent = ['OSC A', 'OSC B', 'OSC C'][o];
    menu.appendChild(t);
    const locked = host.isLocked(oscParam(o, 1));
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
        if (host.isLocked(oscParam(o, k)) === locked) host.toggleLock(oscParam(o, k));
      }
    });
    item('Init Module', () => {
      host.pushUndo();
      const vals = oscInitValues(o);
      for (let k = 1; k < 20; k++) host.setParam(oscParam(o, k), vals[k], false);
      host.setParam(PARAM_ID.OSC_STACK_BASE + o, 0, false);
      host.setParam(PARAM_ID.OSC_WT_SMOOTH_BASE + o, 0, false);
      matrixOp('mod_osc_clear', [o], { curves: true });
      syncAll();
    });
    // Asking again right after a copy keeps the Paste item's answer fresh for the next time the menu opens
    const copy = (mods) => matrixOp('mod_osc_copy', [o, mods]).then(() => host.matrixCall('mod_osc_clip_full'));
    item('Copy', () => copy(0));
    item('Copy (w/mods)', () => copy(1));
    item('Paste', () => {
      matrixOp('mod_osc_paste', [o], { undo: true, curves: true });
    }, host.matrixCall('mod_osc_clip_full') !== 1);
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
  let popSettle = { menu: null, until: 0, again: null };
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
      popSettle.until = performance.now() + 500;
    };
    document.body.appendChild(menu);
    knobMenu = menu;
    build(menu, rerender);
    place();
    // Rust engine answers that arrive just after the menu was built (or after one of its actions) rebuild it
    popSettle = {
      menu,
      until: performance.now() + 500,
      again: () => {
        const until = popSettle.until;
        rerender();
        popSettle.until = until;
      },
    };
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
      row.classList.toggle('is-bypassed', host.getParam(bypId) >= 0.5);
      row.classList.toggle('is-selected', !!selected);
    };
    row.style.setProperty('--chip-color', color);
    const top = popEl('div', 's2-pop-route-top');
    const dot = popEl('span', 's2-pop-dot');
    const name = popEl('span', 's2-pop-route-name', label);
    const val = popEl('span', 's2-pop-route-val');
    const showVal = () => {
      val.textContent = Math.round(host.getParam(amtId) * 100) + '%';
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
    slider.value = String(Math.round(host.getParam(amtId) * 100));
    slider.setAttribute('aria-label', `${label} depth`);
    let undoPushed = false;
    slider.addEventListener('input', () => {
      if (!undoPushed) host.pushUndo();
      undoPushed = true;
      host.setParam(amtId, Number(slider.value) / 100, false);
      showVal();
    });
    slider.addEventListener('change', () => {
      undoPushed = false;
    });
    const tog = (paramId, onText, offText, aria) => {
      const b = popEl('button', 's2-pop-btn');
      const paint = () => {
        const on = host.getParam(paramId) >= 0.5;
        b.textContent = on ? onText : offText;
        b.classList.toggle('is-active', on);
        b.setAttribute('aria-pressed', on ? 'true' : 'false');
      };
      b.setAttribute('aria-label', aria);
      b.title = aria;
      b.addEventListener('click', () => {
        host.setParam(paramId, host.getParam(paramId) >= 0.5 ? 0 : 1, true);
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
      host.pushUndo();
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
    return Math.round(host.getParam(matrixParam(s, 0)));
  }
  function slotDst(s) {
    return Math.round(host.getParam(matrixParam(s, 1)));
  }

  // Source window: every destination of one source, plus bypass all / remove all
  function openSourceMenu(src, anchor) {
    showPopover(anchor, (menu, rerender) => {
      const slots = matrixRows('mod_source_rows', src);
      popHead(menu, MOD_SOURCE_NAMES[src], modSourceColor(src));
      const sub = popEl('div', 's2-pop-sub', slots.length ? `${slots.length} destination${slots.length > 1 ? 's' : ''}` : '');
      if (slots.length) menu.appendChild(sub);
      if (!slots.length) menu.appendChild(popEl('div', 's2-knob-menu-empty s2-pop-empty', 'No destinations. Drag onto a control, or assign one below.'));
      for (let i = 0; i < slots.length; i++) {
        menu.appendChild(routingRow(slots[i], modDestName(slotDst(slots[i])), modSourceColor(src), rerender));
      }
      const foot = popEl('div', 's2-pop-foot');
      const add = popEl('button', 's2-pop-btn s2-pop-wide s2-pop-assign', 'Assign to a control');
      add.setAttribute('aria-label', `Assign ${MOD_SOURCE_NAMES[src]} to a control: highlights every control it can modulate`);
      add.addEventListener('click', () => mod.startAssign(src));
      foot.appendChild(add);
      const dests = popEl('button', 's2-pop-btn s2-pop-wide', 'Destinations…');
      dests.addEventListener('click', () => mod.openDestPicker(src, anchor));
      foot.appendChild(dests);
      const allByp = slots.length > 0 && slots.every((s) => host.getParam(matrixParam(s, 4)) >= 0.5);
      const byp = popEl('button', 's2-pop-btn s2-pop-wide', allByp ? 'Enable all' : 'Bypass all');
      byp.disabled = !slots.length;
      byp.addEventListener('click', () => {
        matrixOp('mod_source_bypass', [src, allByp ? 0 : 1], { undo: true });
        rerender();
      });
      const rem = popEl('button', 's2-pop-btn s2-pop-wide', 'Remove all');
      rem.disabled = !slots.length;
      rem.addEventListener('click', () => {
        matrixOp('mod_source_remove', [src], { undo: true, curves: true });
        rerender();
      });
      foot.appendChild(byp);
      foot.appendChild(rem);
      menu.appendChild(foot);
      const macro = macroOfSource(src);
      if (macro >= 0) {
        popSep(menu);
        for (let m = 0; m < NUM_MACROS; m++) {
          if (m === macro) continue;
          popItem(menu, `Swap with Macro ${m + 1}`, () => {
            matrixOp('mod_macro_swap', [macro, m], { undo: true });
            syncAll();
            rerender();
          });
        }
      }
    });
  }

  const MOD_SOURCE_MENU = MOD_SOURCE_ORDER.concat(
    MOD_SOURCE_NAMES.map((_, i) => i).filter((i) => i > 0 && MOD_SOURCE_NAMES[i] && MOD_SOURCE_ORDER.indexOf(i) < 0)
  );

  function midiMapped(id) {
    return typeof host.isMidiMapped === 'function' && host.isMidiMapped(id);
  }

  // Control menu: routings on this control, Mod Source / Aux Source lists, modulator actions, reset, MIDI learn, lock.
  // The row of the selected source tab is the one the modulator actions work on.
  function openKnobMenu(id, anchor, focusSlot) {
    const canMod = isModDest(id);
    let view = 'main';
    let sel = typeof focusSlot === 'number' ? focusSlot : -1;
    let picked = sel >= 0;
    const pick = (s) => {
      sel = s;
      picked = true;
      if (s >= 0) mod.select(slotSrc(s));
    };
    const sourceList = (menu, current, onPick) => {
      for (let i = 0; i < MOD_SOURCE_MENU.length; i++) {
        const src = MOD_SOURCE_MENU[i];
        const b = popItem(menu, MOD_SOURCE_NAMES[src], () => onPick(src), { checked: current(src) });
        b.classList.add('has-dot');
        b.style.setProperty('--chip-color', modSourceColor(src));
      }
    };
    showPopover(anchor, (menu, rerender) => {
      const back = () => {
        view = 'main';
        rerender();
      };
      if (view === 'sources') {
        popHead(menu, 'Mod Source', null, back);
        mod.fillSourcePicker(menu, id, (slot) => {
          pick(slot);
          back();
        });
        return;
      }
      if (view === 'aux' && sel >= 0) {
        const pAux = matrixParam(sel, 5);
        const cur = Math.round(host.getParam(pAux));
        popHead(menu, `Aux Source (${MOD_SOURCE_NAMES[slotSrc(sel)]})`, null, back);
        const set = (src) => {
          host.setParam(pAux, src, true);
          back();
        };
        popItem(menu, 'None', () => set(0), { checked: cur === 0 });
        sourceList(menu, (src) => src === cur, set);
        return;
      }
      view = 'main';
      popHead(menu, modDestName(id));
      const slots = canMod ? matrixRows('mod_dest_rows', id) : [];
      if (!picked && canMod) sel = findSlot(mod.selected(), id);
      if (slots.indexOf(sel) < 0) sel = slots.length ? slots[0] : -1;
      for (let i = 0; i < slots.length; i++) {
        const s = slots[i];
        const src = slotSrc(s);
        menu.appendChild(
          routingRow(s, MOD_SOURCE_NAMES[src], modSourceColor(src), rerender, slots.length > 1 && s === sel, () => {
            pick(s);
            rerender();
          })
        );
      }
      if (canMod) {
        if (slots.length) popSep(menu);
        const selSrc = sel >= 0 ? slotSrc(sel) : 0;
        const selName = sel >= 0 ? ` (${MOD_SOURCE_NAMES[selSrc]})` : '';
        popItem(menu, 'Mod Source', () => {
          view = 'sources';
          menu.scrollTop = 0;
          rerender();
        }, { sub: true });
        popItem(menu, 'Modulate this…', () => {
          closeKnobMenu();
          mod.startAssignDest(id);
        });
        popItem(menu, 'Aux Source' + selName, () => {
          view = 'aux';
          menu.scrollTop = 0;
          rerender();
        }, { sub: true, disabled: sel < 0 });
        popItem(menu, 'Edit Custom Curve' + selName, () => {
          closeKnobMenu();
          setSubTab('matrix');
          matrixPage.editCurve(sel);
        }, { disabled: sel < 0 });
        popSep(menu);
        const selByp = sel >= 0 && host.getParam(matrixParam(sel, 4)) >= 0.5;
        popItem(menu, 'Bypass Modulator' + selName, () => {
          host.setParam(matrixParam(sel, 4), selByp ? 0 : 1, true);
          rerender();
        }, { disabled: sel < 0, checked: selByp });
        popItem(menu, 'Reset Depth' + selName, () => {
          matrixOp('mod_depth_reset', [selSrc, id], { undo: true }).then(() => rerender());
        }, { disabled: sel < 0 });
        popItem(menu, 'Remove Modulator' + selName, () => {
          host.pushUndo();
          clearSlot(sel);
          sel = -1;
          rerender();
        }, { disabled: sel < 0 });
        popItem(menu, 'Remove All Modulators', () => {
          matrixOp('mod_dest_remove', [id], { undo: true, curves: true });
          rerender();
        }, { disabled: !slots.length });
        popSep(menu);
      }
      const meta = PARAM_META[id];
      popItem(menu, 'Reset Control', () => {
        if (meta) host.setParam(id, meta.default, true);
        closeKnobMenu();
      }, { disabled: !meta || host.isLocked(id) });
      popItem(menu, 'Enter Value…', () => {
        closeKnobMenu();
        typeParamValue(id);
      }, { disabled: !meta || host.isLocked(id) });
      // WT POS: frames of an imported table step as the knob moves unless the oscillator smooths between them
      const wtOsc = [oscParam(0, 6), oscParam(1, 6), oscParam(2, 6)].indexOf(id);
      if (wtOsc >= 0) {
        const smoothId = PARAM_ID.OSC_WT_SMOOTH_BASE + wtOsc;
        const smoothOn = host.getParam(smoothId) >= 0.5;
        const b = popItem(menu, 'Smooth position', () => {
          host.setParam(smoothId, smoothOn ? 0 : 1, true);
          rerender();
        }, { checked: smoothOn, disabled: host.isLocked(smoothId) });
        b.title = 'Blend neighbouring frames of an imported table as WT POS moves, without changing the table';
      }
      popSep(menu);
      popItem(menu, 'MIDI Learn', () => {
        host.startMidiLearn(id);
        closeKnobMenu();
        showMapToast(`Move a MIDI knob to control ${modDestName(id)}`);
      });
      if (midiMapped(id)) {
        popItem(menu, 'Clear MIDI Learn', () => {
          host.clearMidiLearn(id);
          closeKnobMenu();
        });
      }
      popItem(menu, 'Lock Parameter', () => {
        host.toggleLock(id);
        rerender();
      }, { checked: host.isLocked(id) });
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
    if (!meta || host.isLocked(id)) return;
    const txt = window.prompt(`${meta.name}${meta.unit ? ' (' + meta.unit + ')' : ''}`, paramEditText(id, host.getParam(id)));
    const v = txt == null ? null : paramParseText(id, txt);
    if (v == null) return;
    host.pushUndo();
    host.setParam(id, v, true);
  }

  function mountParamKnob(parent, id, overrides) {
    let startedUndo = false;
    const k = createKnob(parent, {
      label: (overrides && overrides.label) || (PARAM_META[id] ? PARAM_META[id].name : `P${id}`),
      paramId: id,
      value: host.getParam(id),
      size: (overrides && overrides.size) || 44,
      color: (overrides && overrides.color) || '#75c240',
      format: overrides && overrides.format,
      modAssign: {
        onTypeValue: () => typeParamValue(id),
      },
      onStart: () => {
        if (!startedUndo) {
          host.pushUndo();
          startedUndo = true;
        }
      },
      onChange: (val) => {
        host.setParam(id, val, false);
      },
      onEnd: () => {
        startedUndo = false;
      },
    });
    registerSync(id, () => {
      k.setValue(host.getParam(id));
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
    { id: 'arp', label: 'ARP', extra: true, page: 'seq' },
    { id: 'clip', label: 'CLIP', extra: true, page: 'seq' },
    { id: 'eq', label: 'DYN EQ', extra: true },
    { id: 'rec', label: 'REC', extra: true },
  ];
  const subTabBtns = {};
  for (let i = 0; i < subTabs.length; i++) {
    const t = subTabs[i];
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'synth-subtab-btn' + (t.extra ? ' is-extra' : '') + (t.id === 'osc' ? ' is-active' : '');
    b.textContent = t.label;
    b.dataset.tab = t.page || t.id;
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

  // ARP and CLIP are two screens of the seq page: the nav button picks the page and its mode.
  const SUBTAB_PAGE = { arp: 'seq', clip: 'seq' };
  const pageOfTab = (id) => SUBTAB_PAGE[id] || id;
  let activeSubTab = 'osc';
  let seqUi;
  let navSwitching = false;

  function currentTab() {
    const app = window.__BASS_SYNTH_APP__;
    return app && app.getView && app.getView() === 'eq' ? 'eq' : activeSubTab;
  }

  function setSubTab(tab, fromHistory) {
    // '#seq' is the old ARP / CLIP page link: open it on the last used screen
    let valid = subTabBtns[tab] ? tab : tab === 'seq' && seqUi ? (seqUi.mode() === 'arp' ? 'arp' : 'clip') : 'osc';
    // Wide layouts keep ENV / LFO on screen under every page and have no tab for it
    if (valid === 'mod' && subTabBar.isConnected && getComputedStyle(subTabBtns.mod).display === 'none') valid = 'osc';
    const app = window.__BASS_SYNTH_APP__;
    const changed = valid !== currentTab();
    const page = pageOfTab(valid);
    if (page === 'eq') {
      if (app && app.setView) app.setView('eq');
      markTab('eq');
    } else {
      root.dataset.subtab = page;
      markTab(valid);
      if (page === 'seq' && seqUi) {
        navSwitching = true;
        seqUi.showMode(valid === 'arp' ? 'arp' : 'clip');
        navSwitching = false;
      }
      if (app && app.setView && app.getView && app.getView() === 'eq') app.setView('synth');
    }
    activeSubTab = valid;
    if (app && app.onNavPage) app.onNavPage(page, changed, !!fromHistory, valid);
    mod.relayout();
  }

  function onViewChange(view) {
    markTab(view === 'eq' ? 'eq' : activeSubTab);
    mod.relayout();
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
  bindLongPress(subTitle, moduleSourceId(1, 0), true);
  subHead.appendChild(subTitle);
  const subRouteSel = makeSelect(PARAM_ID.SUB_ROUTE, OSC_ROUTE_NAMES, 's2-route-sel');
  subRouteSel.setAttribute('aria-label', 'Sub routing');
  subHead.appendChild(subRouteSel);
  subCard.appendChild(subHead);

  const subBody = document.createElement('div');
  subBody.className = 's2-sub-body';

  const subOctRow = document.createElement('div');
  subOctRow.className = 's2-inline-row s2-sub-oct';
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
    sb.addEventListener('click', () => host.setParam(PARAM_ID.SUB_SHAPE, s, true));
    subShapesGrid.appendChild(sb);
    subShapeBtns.push(sb);
  }
  registerSync(PARAM_ID.SUB_SHAPE, () => {
    const cur = Math.round(host.getParam(PARAM_ID.SUB_SHAPE));
    subShapeBtns.forEach((b, idx) => b.classList.toggle('is-active', idx === cur));
  });
  subShapeBtns[Math.round(host.getParam(PARAM_ID.SUB_SHAPE))]?.classList.add('is-active');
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
  const oscCards = [];
  const oscLabels = ['OSC A', 'OSC B', 'OSC C'];

  for (let o = 0; o < 3; o++) {
    const card = document.createElement('section');
    card.className = 's2-panel s2-osc-panel';
    card.dataset.section = 'osc';
    card.dataset.osc = String(o);
    oscCards.push(card);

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
    bindLongPress(title, moduleSourceId(0, o), true);
    head.appendChild(title);
    head.appendChild(makeSelect(pMode, OSC_MODE_NAMES, 's2-mode-sel'));
    head.appendChild(makeSelect(pRoute, OSC_ROUTE_NAMES, 's2-route-sel'));
    card.appendChild(head);
    // Source, pitch and display; the chassis follows. Transparent except where a phone page lays them in two columns.
    const src = document.createElement('div');
    src.className = 's2-osc-src';
    card.appendChild(src);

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
    sourceBtn.addEventListener('click', () =>
      Math.round(host.getParam(pMode)) === MULTISAMPLE_MODE ? openInstrumentMenu(host, o) : openContentBrowser(content, host, o)
    );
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

    // Morph frames of an imported table: a property of the table, stored with it and built into it
    const morphBtn = document.createElement('button');
    morphBtn.type = 'button';
    morphBtn.className = 's2-mini-btn s2-morph-btn';
    morphBtn.textContent = 'MORPH';
    morphBtn.title = 'Fill the table to 256 frames with frames morphed between its own';
    morphBtn.setAttribute('aria-label', `${oscLabels[o]} morph frames`);
    morphBtn.hidden = true;
    morphBtn.addEventListener('click', () => {
      showPopover(morphBtn, (menu) => {
        const bank = Math.round(host.getParam(pBank));
        const cur = host.getWavetableMorph(bank);
        popHead(menu, 'Morph frames');
        const real = host.getWavetableRealFrames(bank);
        menu.appendChild(popEl('div', 's2-pop-sub', `${real} frame${real === 1 ? '' : 's'} of its own${cur ? `, played as ${host.getWavetableView(bank, 0).frames}` : ''}`));
        WT_MORPH_NAMES.forEach((name, m) => {
          popItem(menu, name, () => {
            closeKnobMenu();
            if (m !== cur) content.setMorph(o, m);
          }, { checked: m === cur });
        });
      });
    });
    const syncMorph = () => {
      morphBtn.hidden = !content.morphable(o);
    };

    bankBar.appendChild(prevBtn);
    bankBar.appendChild(bankSel);
    bankBar.appendChild(sourceBtn);
    bankBar.appendChild(nextBtn);
    bankBar.appendChild(morphBtn);
    bankBar.appendChild(viewToggle);
    src.appendChild(bankBar);

    card.dataset.assetOsc = String(o);
    const syncBankNames = () => {
      const m = Math.round(host.getParam(pMode));
      const names = m === 1 || m === 2 ? SAMPLE_BANK_NAMES : WT_BANK_NAMES;
      for (let i = 0; i < bankSel.options.length; i++) bankSel.options[i].textContent = names[i];
      // A file dropped on the oscillator becomes what it plays: a sample in sample modes, else a wavetable
      card.dataset.assetTarget = String(m === 1 || m === 2 ? ASSET_TARGET.SAMPLE : m === MULTISAMPLE_MODE ? ASSET_TARGET.PAGE : ASSET_TARGET.WAVETABLE);
    };
    registerSync(pMode, syncBankNames);
    syncBankNames();

    const pSmp = (k) => PARAM_ID.OSC_SAMPLE_BASE + o * PARAM_ID.OSC_SAMPLE_STRIDE + k;
    const syncSource = () => {
      if (Math.round(host.getParam(pMode)) === MULTISAMPLE_MODE) {
        instrumentLabel(host, o).then((lab) => {
          sourceBtn.textContent = lab.text;
          sourceBtn.dataset.state = lab.state;
        });
        return;
      }
      const lab = content.label(o);
      sourceBtn.textContent = lab.text;
      sourceBtn.dataset.state = lab.state;
    };
    onAssetChange((kind) => {
      if (kind === 'instrument-progress' || kind === 'instrument') syncSource();
    });
    [pMode, pBank, pSmp(10), pSmp(11)].forEach((id) => registerSync(id, syncSource));

    const importBar = document.createElement('div');
    importBar.className = 's2-import-bar';
    const importStatus = document.createElement('div');
    importStatus.className = 's2-import-status';
    const setImportStatus = (text, isError) => {
      importStatus.textContent = text;
      importStatus.classList.toggle('is-error', !!isError);
    };
    const impBtn = (label, title, fn) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 's2-mini-btn s2-import-btn';
      b.textContent = label;
      b.title = title;
      b.addEventListener('click', () => {
        if (!host.supportsUserAudio()) {
          setImportStatus('Audio import is unavailable: the synth did not load', true);
          return;
        }
        fn();
      });
      importBar.appendChild(b);
    };
    // Compressed audio the Rust engine does not decode: the browser decodes it into the user sample slot
    const legacySample = (file) =>
      file.arrayBuffer().then((buf) =>
        host.loadUserSampleFile(o, buf).then((info) => {
          host.pushUndo();
          const m = Math.round(host.getParam(pMode));
          if (m !== 1 && m !== 2) host.setParam(pMode, 1, false);
          host.setParam(pSmp(11), 0, false);
          host.setParam(pBank, 4 + o, false);
          host.setParam(pEn, 1, false);
          setImportStatus(`${file.name} · ${info.seconds.toFixed(2)}s loaded as User ${o + 1}`);
          drawOscDisplay();
        })
      );
    const runImport = async (files, opts) => {
      if (!files.length) return;
      setImportStatus(`Importing ${files.length === 1 ? files[0].name : `${files.length} files`}…`);
      const out = await importAndReport(host, files, { osc: o, ...opts });
      const compressed = out.results.filter((r) => r.code === 'compressed');
      for (const r of compressed) {
        const file = files.find((f) => f.name === r.path || f.name === r.name);
        if (file && opts.target === ASSET_TARGET.SAMPLE) {
          closeActiveSheet();
          await legacySample(file).catch((err) => setImportStatus('Could not load audio: ' + (err && err.message ? err.message : err), true));
          return;
        }
      }
      const ok = out.results.filter((r) => r.kind !== 'error').length;
      setImportStatus(`${ok} of ${out.results.length} imported`, ok === 0);
      drawOscDisplay();
    };
    impBtn('SAMPLE', 'Import an audio file into this oscillator as a sample (root note from the file name)', () =>
      pickFiles({ accept: ASSET_ACCEPT.audio, multiple: false }).then((files) => runImport(files, { target: ASSET_TARGET.SAMPLE }))
    );
    const openTableImport = () => {
      const menu = document.createElement('div');
      menu.className = 'ai-menu';
      const hint = document.createElement('div');
      hint.className = 'rpi-stat';
      hint.textContent = 'Audio (WAV, AIFF, FLAC), a PNG image, several single cycles, or a zip; a stereo file gives OSC A and C its left channel, OSC B its right.';
      menu.appendChild(hint);
      // The cycle length typed for "Split at…": samples (32-9999) or a note name, read by the Rust engine
      const splitInput = document.createElement('input');
      splitInput.type = 'text';
      splitInput.className = 's2-num-input ai-split-input';
      splitInput.value = '2048';
      splitInput.placeholder = '2048 or C1';
      splitInput.setAttribute('aria-label', 'Cycle length in samples or a note name');
      splitInput.autocapitalize = 'characters';
      splitInput.spellcheck = false;
      for (const [mode, label, tip] of WT_IMPORT_MODES) {
        const b = document.createElement('button');
        b.type = 'button';
        b.className = 's2-toggle s2-menu-item ai-menu-item';
        const name = document.createElement('span');
        name.textContent = label;
        const sub = document.createElement('span');
        sub.className = 'ai-menu-hint';
        sub.textContent = tip;
        b.append(name, sub);
        b.addEventListener('click', () => {
          let split = 0;
          if (mode === WT_MODE_SPLIT) {
            const parsed = host.assetsSplitParse(splitInput.value);
            if (!parsed.samples) {
              hint.textContent = `"${splitInput.value}" is neither a cycle length from 32 to 9999 samples nor a note name (C3 = MIDI 60)`;
              hint.classList.add('is-error');
              splitInput.focus();
              return;
            }
            split = parsed.samples;
            setImportStatus(parsed.label);
          }
          closeActiveSheet();
          pickFiles({ accept: ASSET_ACCEPT.table, multiple: true }).then((files) =>
            runImport(files, { target: ASSET_TARGET.WAVETABLE, mode, split })
          );
        });
        if (mode === WT_MODE_SPLIT) {
          const row = document.createElement('div');
          row.className = 'ai-row';
          row.append(b, splitInput);
          menu.appendChild(row);
        } else {
          menu.appendChild(b);
        }
      }
      openSheet({ title: `${oscLabels[o]} · IMPORT WAVETABLE`, content: menu });
    };
    impBtn('IMPORT WT', 'Import audio or an image as a wavetable for this oscillator: choose how it is cut into cycles', openTableImport);
    impBtn('FFT', 'Draw the harmonics of the user wavetable', () => {
      host.pushUndo();
      host.setParam(pMode, 0, false);
      host.setParam(pBank, 8, false);
      openFftEditor();
    });
    src.appendChild(importBar);
    src.appendChild(importStatus);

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
    const bumpRoot = (d) => host.setParam(pSmp(7), Math.max(0, Math.min(127, Math.round(host.getParam(pSmp(7))) + d)), true);
    rootDec.addEventListener('click', () => bumpRoot(-1));
    rootInc.addEventListener('click', () => bumpRoot(1));
    rootWrap.appendChild(rootDec);
    rootWrap.appendChild(rootVal);
    rootWrap.appendChild(rootInc);
    smpBar.appendChild(rootWrap);
    const syncRoot = () => {
      rootVal.textContent = noteName(host.getParam(pSmp(7)));
    };
    registerSync(pSmp(7), syncRoot);
    syncRoot();
    src.appendChild(smpBar);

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
        host.setParam(pSmp(k), Number(inp.value) / 1000, armed);
        armed = false;
      });
      const sync = () => {
        inp.value = String(Math.round(host.getParam(pSmp(k)) * 1000));
      };
      registerSync(pSmp(k), sync);
      sync();
      cell.appendChild(cap);
      cell.appendChild(inp);
      smpRange.appendChild(cell);
      return { k, cell };
    });
    src.appendChild(smpRange);
    const syncSmpBars = () => {
      const m = Math.round(host.getParam(pMode));
      const loop = Math.round(host.getParam(pSmp(2)));
      smpBar.hidden = m !== 1;
      smpRange.hidden = smpBar.hidden || loop === 0;
      rangeInputs.forEach(({ k, cell }) => {
        cell.hidden = (k === 3 || k === 4) && loop < 2;
      });
    };
    registerSync(pMode, syncSmpBars);
    registerSync(pSmp(2), syncSmpBars);
    syncSmpBars();

    // Multisample: envelope OVERRIDE, DELAY (tempo SYNC and division), A H D S R, VEL TRACK, RAND, TIMBRE
    const pMs = (k) => PARAM_ID.OSC_MS_BASE + o * PARAM_ID.OSC_MS_STRIDE + k;
    const msBar = document.createElement('div');
    msBar.className = 's2-smp-bar s2-ms-bar';
    const msOverride = makeToggle(pMs(0), 'OVERRIDE', 's2-smp-toggle');
    msOverride.title = 'Use these envelope knobs instead of the envelopes in the SFZ file';
    const msSync = makeToggle(pMs(2), 'SYNC', 's2-smp-toggle');
    msSync.title = 'DELAY in tempo divisions';
    const msDiv = makeSelect(pMs(3), rustLabels('FX_DELAY_DIV'), 's2-smp-loop');
    msDiv.setAttribute('aria-label', `${oscLabels[o]} multisample delay division`);
    msBar.append(msOverride, msSync, msDiv);
    const msEnv = document.createElement('div');
    msEnv.className = 's2-knob-grid s2-ms-env';
    [[1, 'DELAY'], [4, 'A'], [5, 'H'], [6, 'D'], [7, 'S'], [8, 'R']].forEach(([k, label]) => mountParamKnob(msEnv, pMs(k), { label, size: 34, color: '#c8dd40' }));
    const msKnobs = document.createElement('div');
    msKnobs.className = 's2-knob-grid s2-ms-knobs';
    [[9, 'VEL TRACK'], [10, 'RAND'], [11, 'TIMBRE']].forEach(([k, label]) => mountParamKnob(msKnobs, pMs(k), { label, size: 38, color: '#75c240' }));
    src.append(msBar, msEnv, msKnobs);
    const syncMs = () => {
      const on = Math.round(host.getParam(pMode)) === MULTISAMPLE_MODE;
      msBar.hidden = !on;
      msEnv.hidden = !on || host.getParam(pMs(0)) < 0.5;
      msKnobs.hidden = !on;
      msDiv.hidden = host.getParam(pMs(2)) < 0.5;
    };
    [pMode, pMs(0), pMs(2)].forEach((id) => registerSync(id, syncMs));
    syncMs();

    // Pitch row (OCT / SEM / FIN / CRS)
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
    // FIN and CRS: number fields that also take a dropped mod source
    const numCell = (label, id, min, max, step, digits) => {
      const cell = document.createElement('div');
      cell.className = 's2-pitch-cell';
      cell.innerHTML = `<span class="s2-micro-lbl">${label}</span>`;
      const input = document.createElement('input');
      input.type = 'number';
      input.min = String(min);
      input.max = String(max);
      input.step = String(step);
      input.className = 's2-num-input';
      input.addEventListener('change', () => host.setParam(id, Number(input.value) || 0, true));
      const sync = () => (input.value = host.getParam(id).toFixed(digits));
      registerSync(id, sync);
      sync();
      cell.appendChild(input);
      markModDest(cell, id);
      return cell;
    };
    const finWrap = numCell('FIN', pFin, -100, 100, 1, 0);
    const crsWrap = numCell('CRS', 3700 + o, -64, 64, 0.01, 2);

    pitchRow.appendChild(octWrap);
    pitchRow.appendChild(semWrap);
    pitchRow.appendChild(finWrap);
    pitchRow.appendChild(crsWrap);
    src.appendChild(pitchRow);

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
    src.appendChild(wtWrap);
    // Multisample: the display the Rust side lays out; a tap switches between zone map and waveform
    const isMs = () => Math.round(host.getParam(pMode)) === MULTISAMPLE_MODE;
    const msView = createInstrumentView(host, o, wtCanvas.width, wtCanvas.height, () => drawOscDisplay(), () => isMs() && card.isConnected);
    wtCanvas.addEventListener('click', () => {
      if (isMs()) msView.toggleWave();
    });
    registerSync(pMode, () => {
      if (isMs()) msView.refresh();
    });

    const drawOscDisplay = () => {
      const ctx = wtCanvas.getContext('2d');
      if (!ctx) return;
      // Drawn in a 240 x 104 space scaled to the shown size (crisp at any height); a hidden canvas keeps its backing
      const w = 240;
      const h = 104;
      const r = wtCanvas.getBoundingClientRect();
      if (r.width >= 2 && r.height >= 2) {
        const dpr = Math.min(2, window.devicePixelRatio || 1);
        const bw = Math.round(r.width * dpr);
        const bh = Math.round(r.height * dpr);
        if (wtCanvas.width !== bw || wtCanvas.height !== bh) {
          wtCanvas.width = bw;
          wtCanvas.height = bh;
        }
      }
      ctx.setTransform(wtCanvas.width / w, 0, 0, wtCanvas.height / h, 0, 0);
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

      const mode = Math.round(host.getParam(pMode));
      const bank = Math.round(host.getParam(pBank));
      const wtPos = host.getParam(pWtPos);
      const enabled = host.getParam(pEn) >= 0.5;
      const view = host.getWavetableView(bank, wtPos);
      const frameCount = view.frames;
      const activeFrame = view.current;

      wtBadge.textContent =
        mode === 0
          ? `F ${activeFrame + 1}/${frameCount}`
          : `${OSC_MODE_NAMES[mode].toUpperCase()} · ${Math.round(wtPos * 100)}%`;

      if (!enabled) {
        ctx.fillStyle = 'rgba(142, 158, 173, 0.45)';
        ctx.font = '600 11px ui-monospace, monospace';
        ctx.fillText('BYPASSED', 10, 20);
        return;
      }
      if (mode === MULTISAMPLE_MODE) {
        msView.draw(ctx);
        return;
      }

      const userPcm = (mode === 1 || mode === 2) && bank >= 4 && bank <= 7 ? host.getUserSample(bank - 4) : null;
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
        const loopMode = Math.round(host.getParam(pSmp(2)));
        if (mode === 1 && loopMode !== 0) {
          const mark = (k, color, text, top) => {
            const mx = 8 + host.getParam(pSmp(k)) * (w - 16);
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
        // 3D waterfall: every frame up to 32, else 32 frames spread evenly with the current one drawn
        // 3D waterfall of the frames the Rust engine picks (view.draw), back to front
        const slices = view.draw.length;
        for (let i = slices - 1; i >= 0; i--) {
          const f = view.draw[i];
          const samples = host.getWavetablePreview(bank, f);
          const depth = slices > 1 ? i / (slices - 1) : 0;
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
        const samples = host.getWavetablePreview(bank, activeFrame);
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
      wtStartPos = host.getParam(pWtPos);
      host.pushUndo();
      try {
        wtCanvas.setPointerCapture(e.pointerId);
      } catch (_) {}
    });
    wtCanvas.addEventListener('pointermove', (e) => {
      if (!wtDrag) return;
      const next = Math.max(0, Math.min(1, wtStartPos + (wtStartY - e.clientY) / 100));
      host.setParam(pWtPos, next, false);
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
      syncMorph();
      drawOscDisplay();
    });
    [pMode, pBank].forEach((id) => registerSync(id, syncMorph));
    syncSource();
    syncMorph();
    oscDisplays.push(drawOscDisplay);
    if (typeof ResizeObserver === 'function') new ResizeObserver(() => drawOscDisplay()).observe(wtCanvas);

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
  bindLongPress(noiseTitle, moduleSourceId(2, 0), true);
  noiseHead.appendChild(noiseTitle);
  noiseHead.appendChild(makeToggle(PARAM_ID.NOISE_ONE_SHOT, '1-SHOT', 'is-green'));
  noiseCard.appendChild(noiseHead);

  const noiseBody = document.createElement('div');
  noiseBody.className = 's2-noise-body';
  noiseBody.appendChild(makeSelect(PARAM_ID.NOISE_TYPE, NOISE_TYPE_NAMES, 's2-full-sel'));
  // Sample type: the noise sample list (imported noises), import and remove
  noiseCard.dataset.assetTarget = String(ASSET_TARGET.NOISE);
  const noiseSmpBtn = document.createElement('button');
  noiseSmpBtn.type = 'button';
  noiseSmpBtn.className = 's2-source-btn ai-noise-btn';
  noiseSmpBtn.title = 'Choose or import the noise sample (Sample type)';
  noiseSmpBtn.setAttribute('aria-label', 'Noise sample');
  const syncNoiseSample = () =>
    userLibrary('noise').then((list) => {
      const cur = list.find((e) => e.id === currentNoiseId());
      noiseSmpBtn.textContent = cur ? `SAMPLE: ${cur.name}` : 'LOAD NOISE SAMPLE…';
    });
  const openNoiseSamples = async () => {
    const list = await userLibrary('noise');
    const box = document.createElement('div');
    box.className = 'ai-menu';
    const imp = document.createElement('button');
    imp.type = 'button';
    imp.className = 's2-toggle s2-menu-item ai-menu-item';
    imp.textContent = 'IMPORT NOISE…';
    imp.title = 'WAV, AIFF or FLAC, mono or stereo; loops unless 1-SHOT is on';
    imp.addEventListener('click', () => {
      closeActiveSheet();
      pickFiles({ accept: ASSET_ACCEPT.audio, multiple: true }).then((files) => {
        if (files.length) importAndReport(host, files, { target: ASSET_TARGET.NOISE });
      });
    });
    box.appendChild(imp);
    if (!list.length) {
      const none = document.createElement('div');
      none.className = 'rpi-stat';
      none.textContent = 'No noise samples yet: import WAV, AIFF or FLAC files, or drop them on the NOISE panel.';
      box.appendChild(none);
    }
    const cur = currentNoiseId();
    for (const e of list) {
      const row = document.createElement('div');
      row.className = 'ai-row';
      const pick = document.createElement('button');
      pick.type = 'button';
      pick.className = 's2-toggle s2-menu-item ai-menu-item' + (e.id === cur ? ' is-active' : '');
      pick.textContent = `${e.name} · ${e.channels === 2 ? 'stereo' : 'mono'}`;
      pick.addEventListener('click', () => {
        closeActiveSheet();
        useNoise(host, e.id);
      });
      const del = document.createElement('button');
      del.type = 'button';
      del.className = 's2-toggle ai-del';
      del.textContent = '×';
      del.setAttribute('aria-label', `Remove ${e.name}`);
      del.addEventListener('click', () => {
        if (!window.confirm(`Remove the noise sample "${e.name}"?`)) return;
        removeUserItem('noise', e.id).then(() => {
          closeActiveSheet();
          openNoiseSamples();
        });
      });
      row.append(pick, del);
      box.appendChild(row);
    }
    openSheet({ title: 'NOISE SAMPLES', content: box });
  };
  noiseSmpBtn.addEventListener('click', () => {
    if (!host.supportsUserAudio()) return;
    openNoiseSamples();
  });
  onAssetChange((kind) => {
    if (kind === 'noise') syncNoiseSample();
  });
  syncNoiseSample();
  noiseBody.appendChild(noiseSmpBtn);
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
    host,
    registerSync,
    makeSelect,
    makeToggle,
    makeLedButton,
    mountParamKnob,
    openKnobMenu,
    typeParamValue,
    clearSlot,
    syncSourceBadges: mod.syncBadges,
    showToast: showMapToast,
    isBulkSync: () => bulkSync,
    registerKnob: registerModKnob,
    registerModSource: mod.registerSource,
  };
  const filterPanel = buildFilterPanel(pageCtx);
  const drawFilterCanvas = filterPanel.draw;
  upperRow.appendChild(filterPanel.el);

  // Phone: the sound modules become a book, one module per page (SUB, OSC A-C, NOISE, then the two filters and
  // their routing); the desktop filter card stays in the row for wider layouts
  let soundBook = null;
  mountCardsWhenPhone(() => {
    if (soundBook) return;
    const on = (id) => () => host.getParam(id) >= 0.5;
    const f1 = buildFilterPanel(pageCtx, { only: 0 });
    const f2 = buildFilterPanel(pageCtx, { only: 1 });
    const route = buildFilterRoutePage(pageCtx);
    soundBook = mountBook({
      id: 'sound',
      label: 'Sound modules',
      pages: [
        { key: 'sub', label: 'Sub oscillator', short: 'SUB', el: subCard, group: 'osc', isOn: on(PARAM_ID.SUB_ENABLED) },
        ...oscCards.map((card, o) => ({ key: `osc-${'abc'[o]}`, label: oscLabels[o], short: 'ABC'[o], el: card, group: 'osc', isOn: on(oscParam(o, 0)) })),
        { key: 'noise', label: 'Noise', short: 'NOISE', el: noiseCard, group: 'osc', isOn: on(PARAM_ID.NOISE_ENABLED) },
        { key: 'filter-1', label: 'Filter 1', short: 'F1', el: f1.el, group: 'flt', phoneOnly: true, isOn: on(180) },
        { key: 'filter-2', label: 'Filter 2', short: 'F2', el: f2.el, group: 'flt', phoneOnly: true, isOn: on(190) },
        { key: 'route', label: 'Filter routing', short: 'ROUTE', el: route.el, group: 'flt', phoneOnly: true },
      ],
    });
    upperRow.classList.add('has-book');
    upperRow.insertBefore(soundBook.el, upperRow.firstChild);
    [PARAM_ID.SUB_ENABLED, PARAM_ID.NOISE_ENABLED, oscParam(0, 0), oscParam(1, 0), oscParam(2, 0), 180, 190].forEach((id) => registerSync(id, soundBook.sync));
    soundBook.sync();
    f1.draw();
    f2.draw();
  });

  // ==========================================================
  // ROW 2: MODULATION SECTION (MACROS 1-4 + ENV 1-3 + LFO 1-4)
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
  const envFoldTitle = document.createElement('span');
  envFoldTitle.className = 's2-panel-title s2-fold-title';
  envFoldTitle.textContent = 'ENV';
  envHead.appendChild(envFoldTitle);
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
  // Unlocked zoom (manual p.185): a vertical drag on the graph sets the view width; 0 is the auto-fit view
  let envZoomLocked = true;
  let envViewMs = 0;
  let envZoomDrag = null;
  const envView = () => (envZoomLocked ? 0 : envViewMs);
  let envDirty = true;
  let envDrag = -1;
  let envHover = -1;
  let lastEnvTelemetry = null;

  // Knob position, readout and param value all come from the Rust engine (knob law, BPM note values, dB or %)
  function mountEnvKnob(parent, e, f) {
    let startedUndo = false;
    // While the knob is dragged it keeps the position under the finger; the Rust engine's answer follows on release
    let dragPos = null;
    const k = createKnob(parent, {
      label: ENV_KNOB_LABELS[f],
      value: host.envKnobGet(e, f),
      size: 42,
      color: f >= 6 ? '#8bcaf3' : '#2ba6e1',
      format: (pos) => host.envKnobReadout(e, f, pos, envLevelDb),
      modAssign: {
        onLongPress: (anchor) => openKnobMenu(host.envKnobParam(e, f), anchor),
        onTypeValue: () => typeParamValue(host.envKnobParam(e, f)),
      },
      onStart: () => {
        if (!startedUndo) {
          host.pushUndo();
          startedUndo = true;
        }
      },
      onChange: (pos) => {
        dragPos = pos;
        host.envKnobSet(e, f, pos);
      },
      onEnd: () => {
        startedUndo = false;
        dragPos = null;
      },
    });
    envKnobs.push(() => k.setValue(dragPos == null ? host.envKnobGet(e, f) : dragPos));
    // Asked now so the first drag already knows which param the knob writes
    host.envKnobParam(e, f);
    const id = envParam(e, f);
    if (f < 6) {
      // Ring offsets are knob fractions of the param; the Rust engine places them on this knob (BPM note values too)
      registerModKnob(id, {
        el: k.el,
        setModulation(ring, color) {
          if (!ring) return k.setModulation(null, color);
          const base = host.envKnobGet(e, f);
          const at = (o) => (Number.isFinite(o) && o !== 0 ? host.envKnobModPos(e, f, o) - base : o);
          k.setModulation({ ...ring, lo: at(ring.lo), hi: at(ring.hi), cur: at(ring.cur), olo: at(ring.olo), ohi: at(ring.ohi) }, color);
        },
        setModHandle: k.setModHandle,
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
      host.pushUndo();
      host.envSetBpm(e, host.getParam(envBpmId(e)) < 0.5);
    });
    const bpmSync = () => {
      const on = host.getParam(envBpmId(e)) >= 0.5;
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
    if (envCanvas.offsetParent === null) return;
    const ctx = envCanvas.getContext('2d');
    const d = host.envGraph(activeEnvIdx, envBeatGrid, envView());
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
      const amp = host.envGraph(0, envBeatGrid, envView());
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
    if (host.getParam(envBpmId(activeEnvIdx)) >= 0.5) tags.push('BPM');
    if (host.getParam(envParam(activeEnvIdx, 7)) >= 0.5) tags.push('LOOP');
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

  // Curve handles are mouse/pen only; the Rust engine turns the dragged level into the stage's curve value
  const envPointer = (ev) => {
    const r = envCanvas.getBoundingClientRect();
    return [((ev.clientX - r.left) * envCanvas.width) / r.width, ((ev.clientY - r.top) * envCanvas.height) / r.height];
  };
  const envHandleAt = (ev) => {
    const d = host.envGraph(activeEnvIdx, envBeatGrid, envView());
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
    if (i < 0) {
      if (envZoomLocked) return;
      ev.preventDefault();
      envZoomDrag = { y: ev.clientY, view: envViewMs };
      envCanvas.setPointerCapture(ev.pointerId);
      return;
    }
    ev.preventDefault();
    envDrag = i;
    host.pushUndo();
    envCanvas.setPointerCapture(ev.pointerId);
  });
  envCanvas.addEventListener('pointermove', (ev) => {
    if (ev.pointerType === 'touch') return;
    if (envZoomDrag) {
      host.envZoom(activeEnvIdx, envZoomDrag.view, envZoomDrag.y - ev.clientY).then((ms) => {
        envViewMs = ms;
        drawEnvCanvas();
      });
      return;
    }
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
    host.envCurveSet(envCurveId(activeEnvIdx, envDrag), activeEnvIdx, envDrag, level);
    drawEnvCanvas();
  });
  const envDragEnd = () => {
    envZoomDrag = null;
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
    host.pushUndo();
    host.setParam(id, PARAM_META[id].default, true);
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
          host.pushUndo();
          host.setParam(inv, host.getParam(inv) >= 0.5 ? 0 : 1, true);
          rerender();
        },
        { checked: host.getParam(inv) >= 0.5 }
      );
      popItem(
        menu,
        'Lock Zoom',
        () => {
          envZoomLocked = !envZoomLocked;
          envViewMs = 0;
          drawEnvCanvas();
          rerender();
        },
        { checked: envZoomLocked }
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
  const lfoPanel = mountLfoPanel({ host, makeToggle, mountParamKnob, registerSync, bindLongPress, telLfoX, telLfoY, routeSource });
  const lfoCard = lfoPanel.el;
  const drawLfoCanvas = lfoPanel.draw;
  modRow.appendChild(lfoCard);
  const voiceCard = document.createElement('section');
  voiceCard.className = 's2-panel s2-voicing-panel';
  voiceCard.dataset.section = 'mod';
  voiceCard.innerHTML = '<div class="s2-panel-head"><span class="s2-panel-title">VOICING</span></div>';
  const voiceBody = document.createElement('div');
  voiceBody.className = 's2-voicing-body';
  voiceBody.appendChild(makeToggle(PARAM_ID.MONO, 'MONO', 'is-cyan s2-v-mode'));
  voiceBody.appendChild(makeToggle(PARAM_ID.LEGATO, 'LEGATO', 'is-cyan s2-v-mode'));
  voiceBody.appendChild(makeToggle(PARAM_ID.PORTA_ALWAYS, 'ALWAYS', 'is-cyan s2-v-glide'));
  mountParamKnob(voiceBody, PARAM_ID.GLIDE_MS, { label: 'PORTA', size: 40, color: '#2ba6e1' });
  mountParamKnob(voiceBody, PARAM_ID.PORTA_CURVE, { label: 'CURVE', size: 40, color: '#2ba6e1' });
  const scaledBtn = makeToggle(PARAM_ID.PORTA_SCALED, 'SCALED', 'is-cyan s2-v-glide');
  scaledBtn.title = 'Glide time follows the interval: one octave takes the PORTA time';
  voiceBody.appendChild(scaledBtn);
  const noteGlideBtn = makeToggle(PARAM_ID.NOTE_FOLLOWS_PORTA, 'NOTE GLIDE', 'is-cyan s2-v-glide');
  noteGlideBtn.title = 'NOTE mod source follows the portamento instead of jumping to the new note';
  voiceBody.appendChild(noteGlideBtn);
  voiceCard.appendChild(voiceBody);
  voiceCard.appendChild(mountKeyCurves());
  modRow.appendChild(voiceCard);
  drawLfoCanvas();

  // VELO / NOTE response curves: the Rust engine edits and draws them (crates/dsp/src/key_curves.rs)
  function mountKeyCurves() {
    const box = document.createElement('div');
    box.className = 's2-keycurve';
    const bar = document.createElement('div');
    bar.className = 's2-keycurve-bar';
    box.appendChild(bar);
    const tabs = [['VELO', CURVE_TARGET.velo, 'Velocity response'], ['NOTE', CURVE_TARGET.note, 'Note number response']].map(([text, t, title]) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 's2-toggle is-cyan s2-keycurve-tab';
      b.textContent = text;
      b.title = title;
      b.addEventListener('click', () => {
        editor.setTarget(t);
        sync();
      });
      bar.appendChild(b);
      return [b, t];
    });
    const editor = mountCurveEditor(box, host, CURVE_TARGET.velo, { label: 'Response curve: double-click adds or removes a point, drag a point or the middle of a segment, Alt bends every segment' });
    const tools = document.createElement('div');
    tools.className = 's2-keycurve-bar';
    box.appendChild(tools);
    const initBtn = document.createElement('button');
    initBtn.type = 'button';
    initBtn.className = 's2-toggle';
    initBtn.textContent = 'INIT GRAPH';
    initBtn.title = 'Back to the straight diagonal';
    initBtn.addEventListener('click', () => editor.init());
    tools.appendChild(initBtn);
    const legBtn = document.createElement('button');
    legBtn.type = 'button';
    legBtn.className = 's2-toggle is-cyan';
    legBtn.textContent = 'VELO LEGATO';
    legBtn.title = 'On overlapping mono notes the VELO source glides to the new velocity over the PORTA time';
    legBtn.addEventListener('click', () => host.setVeloLegato(!host.veloLegato()));
    tools.appendChild(legBtn);
    function sync() {
      tabs.forEach(([b, t]) => {
        const on = editor.target() === t;
        b.classList.toggle('is-active', on);
        b.setAttribute('aria-pressed', on ? 'true' : 'false');
      });
      const on = host.veloLegato();
      legBtn.classList.toggle('is-active', on);
      legBtn.setAttribute('aria-pressed', on ? 'true' : 'false');
      legBtn.hidden = editor.target() !== CURVE_TARGET.velo;
    }
    host.on('view', sync);
    host.on('refresh', sync);
    sync();
    return box;
  }

  // --- FFT / HARMONIC WAVETABLE EDITOR ---
  const FFT_BINS = 32;
  const savedHarm = host.getUserWavetableHarmonics();
  const harmA = new Float32Array(FFT_BINS);
  const harmB = new Float32Array(FFT_BINS);
  if (savedHarm) {
    for (let i = 0; i < FFT_BINS; i++) {
      harmA[i] = Number(savedHarm.a[i]) || 0;
      harmB[i] = Number(savedHarm.b[i]) || 0;
    }
  } else {
    harmA.set(harmonicFill(HARMONIC_SHAPES.indexOf('SAW'), 0));
    harmB.set(harmonicFill(HARMONIC_SHAPES.indexOf('SQUARE'), 0));
  }
  if (savedHarm && host.supportsUserAudio()) host.setUserWavetableHarmonics(harmA, harmB);
  let fftOverlay = null;
  function openFftEditor() {
    if (fftOverlay) fftOverlay.remove();
    const ov = document.createElement('div');
    ov.className = 's2-overlay';
    const box = document.createElement('div');
    box.className = 's2-overlay-box';
    box.innerHTML = '<div class="s2-panel-head"><span class="s2-panel-title">WAVETABLE FFT EDITOR · USER BANK</span></div>';
    const apply = () => {
      host.setUserWavetableHarmonics(harmA, harmB);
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
    HARMONIC_SHAPES.forEach((name, shape) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 's2-toggle';
      b.textContent = name;
      b.addEventListener('click', () => {
        target.set(harmonicFill(shape, Math.random() * 0x100000000));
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

  const midiBar = document.createElement('div');
  midiBar.className = 's2-clip-edit s2-rec-bar';
  const midiBtn = document.createElement('button');
  midiBtn.type = 'button';
  midiBtn.className = 's2-toggle s2-midi-btn';
  midiBtn.textContent = 'EXPORT CLIP → MIDI';
  midiBar.appendChild(midiBtn);
  recCard.appendChild(midiBar);

  const recStatus = document.createElement('div');
  recStatus.className = 's2-import-status';
  recCard.appendChild(recStatus);
  const takeList = document.createElement('div');
  takeList.className = 's2-take-list';
  recCard.appendChild(takeList);
  const takesEmpty = document.createElement('div');
  takesEmpty.className = 's2-knob-menu-empty';
  takesEmpty.textContent = 'No takes yet. Record what you play.';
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
    const blob = host.encodeWav(audio.l, audio.r, audio.sampleRate);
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
    if (host.isRecording()) {
      clearInterval(recTimer);
      recBtn.classList.remove('is-active');
      recBtn.textContent = '● REC';
      host
        .stopRecording()
        .then((take) => {
          addTake('Take', take);
          if (take && take.dropped) recStatus.textContent += ` ${take.dropped} frames were lost.`;
        })
        .catch(() => {
          recStatus.textContent = 'Recording failed.';
        });
      return;
    }
    host
      .startRecording()
      .then(() => {
        recBtn.classList.add('is-active');
        recBtn.textContent = '■ STOP';
        recStatus.textContent = 'Recording the synth output…';
        recTimer = setInterval(() => {
          recTime.textContent = fmtTime(host.getRecordingSeconds());
        }, 100);
      })
      .catch((err) => {
        recStatus.textContent = 'Could not record: ' + (err && err.message ? err.message : err);
      });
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
        const cur = host.getKeyboardTuning().transpose;
        host.setKeyboardTuning({ transpose: Math.max(-24, Math.min(24, cur + dir)) });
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
        host.setKeyboardTuning({ [prop]: Number(sel.value) });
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
    const t = host.getKeyboardTuning();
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

  // --- MIXER ---
  // Horizontal fader bound to a param: drag sideways, double-tap resets, long-press opens the knob menu
  function mountParamFader(parent, id, opts) {
    const o = opts || {};
    const meta = PARAM_META[id] || { name: `P${id}`, min: 0, max: 1, default: 0, unit: '', log: false };
    const clamp01 = (t) => Math.max(0, Math.min(1, t));
    const toNorm = (v) => paramToNorm(id, v);
    const fromNorm = (t) => paramFromNorm(id, t);
    const bipolar = meta.min < 0 && meta.max > 0;
    const fmt = o.format || ((v) => paramReadout(id, v, READOUT.FADER));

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
    track.title = `${meta.name}: drag, double-tap to reset; menu: right-click, or tap the name`;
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

    let modRange = null;
    const render = () => {
      const v = host.getParam(id);
      const t = toNorm(v);
      const anchor = bipolar ? toNorm(0) : 0;
      fill.style.left = Math.min(anchor, t) * 100 + '%';
      fill.style.width = Math.abs(t - anchor) * 100 + '%';
      thumb.style.setProperty('--t', String(t));
      valEl.textContent = fmt(v);
      track.setAttribute('aria-valuenow', String(v));
      track.setAttribute('aria-valuetext', valEl.textContent);
      if (modRange) {
        const lo = clamp01(t + modRange.lo);
        const hi = clamp01(t + modRange.hi);
        mod.style.display = '';
        mod.style.opacity = modRange.active ? '' : '0.35';
        mod.style.left = lo * 100 + '%';
        mod.style.width = (hi - lo) * 100 + '%';
        if (Number.isFinite(modRange.cur)) {
          dot.style.display = '';
          dot.style.left = clamp01(t + modRange.cur) * 100 + '%';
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
        host.pushUndo();
        host.setParam(id, meta.default, false);
        render();
        return;
      }
      drag = {
        pid: e.pointerId,
        x: e.clientX,
        w: track.clientWidth || 1,
        norm: toNorm(host.getParam(id)),
        moved: false,
      };
      try {
        track.setPointerCapture(e.pointerId);
      } catch (_) {}
      clearPress();
      if (e.pointerType !== 'touch') pressTimer = setTimeout(() => {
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
        host.pushUndo();
        track.classList.add('is-dragging');
      }
      e.preventDefault();
      const d = dx / (drag.w * (e.shiftKey ? 5 : 1));
      host.setParam(id, fromNorm(drag.norm + d), false);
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
      host.setParam(id, fromNorm(toNorm(host.getParam(id)) + dir * (e.shiftKey ? 0.002 : 0.02)), true);
      render();
    });

    const inst = {
      el,
      setValue: render,
      setModulation: (m, color) => {
        modRange = m;
        if (color) el.style.setProperty('--mod-color', color);
        render();
      },
    };
    registerModKnob(id, inst);
    registerSync(id, render);
    render();
    return inst;
  }

  const mixPage = buildMixPage(pageCtx);
  pageRow.appendChild(mixPage.el);

  // --- ARP + CLIP (the reference synth modules) ---
  seqUi = createSeqContext(pageRow, host, { mountParamKnob });
  mountArpUi(seqUi);
  mountClipUi(seqUi);
  // the page's own ARP / CLIP tabs keep the nav subtab on the same screen
  seqUi.onModeChange = (mode) => {
    if (navSwitching || pageOfTab(activeSubTab) !== 'seq' || mode === activeSubTab) return;
    setSubTab(mode);
  };
  seqUi.start();
  mountLibrary(seqUi, host);

  // ==========================================================
  // ROW 3: FX RACK + LIVE OSCILLOSCOPE + 12-SLOT MOD MATRIX
  // ==========================================================
  const lowerRow = document.createElement('div');
  lowerRow.className = 'synth-lower-row';
  pageArea.appendChild(lowerRow);

  // --- FX RACK + SCOPE (see ui-fx.js) ---
  const fxRack = mountFxRack(lowerRow, {
    host,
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
    if (scopeCanvas.offsetParent === null) return;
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

    if (!telemetry || telemetry.length < TELE.len) return;
    ctx.beginPath();
    for (let i = 0; i < 128; i++) {
      const s = Math.max(-1, Math.min(1, telemetry[TELE.scope + i]));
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

  // Rings and depth handles come from the Rust engine through mod-assign.js
  const invalidateHalo = mod.invalidate;
  const updateKnobModRings = mod.refresh;

  // Folded-header summaries: on/off, the Rust engine's names for the chosen modes and the Rust engine's readouts
  const onOff = (id) => (host.getParam(id) >= 0.5 ? 'ON' : 'OFF');
  const nameOf = (names, id) => names[Math.round(host.getParam(id))] || '';
  const ro = (id, style) => paramReadout(id, host.getParam(id), style == null ? READOUT.KNOB : style);
  const join = (parts) => parts.filter(Boolean).join(' · ');
  setCardSummary(subCard, () =>
    join([onOff(PARAM_ID.SUB_ENABLED), nameOf(OSC_ROUTE_NAMES, PARAM_ID.SUB_ROUTE), `OCT ${Math.round(host.getParam(PARAM_ID.SUB_OCTAVE))}`, nameOf(SUB_SHAPE_NAMES, PARAM_ID.SUB_SHAPE), `LVL ${ro(PARAM_ID.SUB_LEVEL)}`])
  );
  oscCards.forEach((card, o) =>
    setCardSummary(card, () =>
      join([onOff(oscParam(o, 0)), nameOf(OSC_MODE_NAMES, oscParam(o, 1)), content.label(o).text, nameOf(OSC_ROUTE_NAMES, oscParam(o, 19)), `LVL ${ro(oscParam(o, 18))}`])
    )
  );
  setCardSummary(noiseCard, () =>
    join([onOff(PARAM_ID.NOISE_ENABLED), nameOf(NOISE_TYPE_NAMES, PARAM_ID.NOISE_TYPE), nameOf(OSC_ROUTE_NAMES, PARAM_ID.NOISE_ROUTE), `LVL ${ro(PARAM_ID.NOISE_LEVEL)}`])
  );
  setCardSummary(macroCard, () => join(knobReadouts(macroGrid)));
  setCardSummary(envCard, () =>
    join([`ENV ${activeEnvIdx + 1}`].concat([0, 2, 3, 4].map((f) => `${ENV_KNOB_LABELS[f]} ${host.envKnobReadout(activeEnvIdx, f, host.envKnobGet(activeEnvIdx, f), envLevelDb)}`)))
  );
  setCardSummary(voiceCard, () =>
    join([host.getParam(PARAM_ID.MONO) >= 0.5 ? 'MONO' : 'POLY', host.getParam(PARAM_ID.LEGATO) >= 0.5 ? 'LEGATO' : '', `PORTA ${ro(PARAM_ID.GLIDE_MS)}`])
  );
  setCardSummary(glVoicing.parentNode, () =>
    join([host.getParam(PARAM_ID.MONO) >= 0.5 ? 'MONO' : `POLY ${ro(PARAM_ID.POLY, READOUT.FADER)}`, `PORTA ${ro(PARAM_ID.GLIDE_MS, READOUT.FADER)}`, nameOf(STEAL_PRIORITY_NAMES, PARAM_ID.STEAL_PRIORITY)])
  );
  setCardSummary(glTuning.parentNode, () => {
    const opt = (sel) => (sel.selectedOptions && sel.selectedOptions[0] ? sel.selectedOptions[0].textContent.trim() : '');
    return join([`TRANSPOSE ${glTrVal.textContent}`, opt(glKeySel), opt(glScaleSel)]);
  });
  setCardSummary(glUnison.parentNode, () => join([0, 1, 2].map((o) => `${'ABC'[o]} ×${Math.round(host.getParam(oscParam(o, 7)))}`)));
  setCardSummary(glMaster.parentNode, () => join([`MAIN ${ro(PARAM_ID.MASTER_GAIN, READOUT.FADER)}`, ro(PARAM_ID.BPM, READOUT.FADER)]));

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
    invalidateHalo();
    updateKnobModRings();
  }

  function renderFrame(telemetry) {
    const t = telemetry || host.getTelemetry();
    drawEnvCanvas(t);
    drawLfoCanvas(t);
    drawScope(t);
    seqUi.renderFrame(t);
    fxRack.renderFrame(t);
    updateKnobModRings();
  }

  host.on('param', (id) => {
    const fns = paramControls.get(id);
    if (fns) {
      for (let i = 0; i < fns.length; i++) fns[i]();
    }
    if (matrixSlotOf(id) >= 0) {
      invalidateHalo();
      syncMatrixRows();
      updateKnobModRings();
    }
  });
  host.on('refresh', syncAll);
  host.on('preset', syncAll);
  // A Rust read (curve, matrix rows, envelope graph) has a new answer: redraw what shows them
  host.on('view', () => {
    for (let i = 0; i < oscDisplays.length; i++) oscDisplays[i]();
    envSyncAll();
    fxRack.sync();
    invalidateHalo();
    updateKnobModRings();
    if (knobMenu && popSettle.menu === knobMenu && performance.now() < popSettle.until && !knobMenu.matches(':active')) popSettle.again();
  });

  syncAll();

  return {
    syncAll,
    renderFrame,
    setSubTab,
    seqUi,
    onViewChange,
    navEl: subTabBar,
    modHooks: { markModDest, registerModKnob },
  };
}
