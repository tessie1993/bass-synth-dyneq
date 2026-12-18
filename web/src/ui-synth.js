// the reference synth-Inspired Bass Synthesizer UI (OSC A/B/C, Sub, Noise, Dual Filters, Mixer, Arp + Clip,
// Macros 1-8, ENV 1-4, LFO 1-10, 64-Slot Mod Matrix with drag-and-drop routing, reorderable FX Rack)

import { UI_THEME, uiTint, uiPaintWell, uiBloom, uiBloomOff, uiFade, uiBox, uiText, uiHidden, uiAttr, uiPatchMap } from './ui-theme.js';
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
  rustIds,
  rustLabels,
  WT_BANK_NAMES,
  SAMPLE_BANK_NAMES,
  OSC_MODE_NAMES,
  WT_VIEW_NAMES,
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
  oscParam,
  envParam,
  envKnobModDest,
  matrixParam,
  matrixSlotOf,
  TELE,
  READOUT,
  paramToNorm,
  paramFromNorm,
  paramReadout,
  WTE_OP_NAMES,
  WTE_TEXT,
  rustWte,
  WT_MORPH_NAMES,
  oscPanelLayout,
  rustLayout,
  NOISE_COLOR_ID,
  NOISE_PAN_ID,
} from './web-audio.js';
import { registerModKnob, createKnob, openValueEditor } from './ui-knob.js';
import { createModAssign } from './mod-assign.js';
import { mountLfoPanel } from './ui-lfo.js';
import { mountCurveEditor } from './ui-curve-edit.js';
import { CURVE_TARGET, knobTargetEnv, NAV, NAV_PAGES, NAV_PAGE_LABELS, NAV_PAGE_SCREENS, OSC_MENU, OSC_MENU_LABELS, PITCH_ROW_LABELS, pitchParam } from './web-audio.js';
import { SOUND_STRIP, SOUND_STRIP_LABELS, SOUND_STRIP_NAMES, SOUND_STRIP_SCREENS } from './web-audio.js';
import { createSeqContext } from './ui-seq.js';
import { mountArpUi } from './ui-arp.js';
import { mountClipUi } from './ui-clip.js';
import { mountLibrary } from './ui-library.js';
import { buildFilterPanel, buildFilterRoutePage, buildMixPage, buildMatrixPage, pgOncePerFrame } from './ui-pages.js';
import { mountFxRack } from './ui-fx.js';
import { setCardSummary, knobReadouts, mountBook, mountCardsWhenPhone } from './ui-shell.js';
import { attachResize } from './ui-resize.js';

// Display lists of the Rust engine (crates/dsp/src/osc_view.rs): DISPLAY_ITEM records painted as they come
const POINTER = rustIds('POINTER');
const DISPLAY_SHAPE = rustIds('DISPLAY_SHAPE');
const DISPLAY_STYLE = rustIds('DISPLAY_STYLE');
const DISPLAY_W = 240;
const DISPLAY_H = 104;
const DISPLAY_POLL_MS = 60;
const DISPLAY_COLORS = {
  WAVE: UI_THEME.sig,
  OUTSIDE: uiTint(UI_THEME.well, 0.62),
  MARKER: UI_THEME.ink,
  LOOP_MARKER: UI_THEME.modHi,
  LOOP_BAND: uiTint(UI_THEME.modHi, 0.14),
  POSITION: UI_THEME.ink,
  PLAYHEAD: UI_THEME.chrome,
  GRAIN: UI_THEME.ink,
  SPECTRUM: UI_THEME.sig,
  ENV_LINE: UI_THEME.sigHi,
  HANDLE: UI_THEME.ink,
  HANDLE_X: UI_THEME.modHi,
  ENV_DISABLED: uiTint(UI_THEME.ink3, 0.45),
  WT_WAVE: UI_THEME.sig,
  WT_FRAME: UI_THEME.sig,
  WT_MORPH: UI_THEME.ink3,
  WT_CURRENT: UI_THEME.ink,
  WT_GRID: uiTint(UI_THEME.ink, 0.14),
  WT_PHASE: uiTint(UI_THEME.mod, 0.6),
};
// Traces drawn at the theme's trace width with its glow (the glow colour)
const DISPLAY_TRACES = { WT_WAVE: UI_THEME.sig, WT_CURRENT: UI_THEME.sig };
// Paints DISPLAY_ITEM records at `dim` of their level; touching lines of one style and level make one path
function paintDisplay(ctx, items, dim = 1) {
  const fields = rustLayout('DISPLAY_ITEM');
  const at = Object.fromEntries(fields.map((f, k) => [f, k]));
  const colors = {};
  const glows = {};
  Object.entries(DISPLAY_STYLE).forEach(([name, code]) => {
    colors[code] = DISPLAY_COLORS[name] || DISPLAY_COLORS.WAVE;
    glows[code] = DISPLAY_TRACES[name];
  });
  let path = null;
  const endPath = () => {
    if (!path) return;
    const glow = glows[path.style];
    ctx.lineWidth = glow ? UI_THEME.trace : 1;
    if (glow) uiBloom(ctx, glow);
    ctx.stroke();
    if (glow) uiBloomOff(ctx);
    path = null;
  };
  for (let i = 0; i + fields.length <= items.length; i += fields.length) {
    const v = (f) => items[i + at[f]];
    const color = colors[v('style')];
    if (v('shape') === DISPLAY_SHAPE.LINE) {
      const joins = path && path.style === v('style') && path.level === v('level') && path.x === v('x0') && path.y === v('y0');
      if (!joins) {
        endPath();
        ctx.globalAlpha = v('level') * dim;
        ctx.strokeStyle = color;
        ctx.beginPath();
        ctx.moveTo(v('x0'), v('y0'));
        path = { style: v('style'), level: v('level') };
      }
      ctx.lineTo(v('x1'), v('y1'));
      path.x = v('x1');
      path.y = v('y1');
      continue;
    }
    endPath();
    ctx.globalAlpha = v('level') * dim;
    ctx.fillStyle = color;
    if (v('shape') === DISPLAY_SHAPE.RECT) {
      ctx.fillRect(v('x0'), v('y0'), v('x1') - v('x0'), v('y1') - v('y0'));
    } else {
      ctx.beginPath();
      ctx.arc(v('x0'), v('y0'), v('x1'), 0, Math.PI * 2);
      ctx.fill();
    }
  }
  endPath();
  ctx.globalAlpha = 1;
}

export function mountSynthUi(container, host) {
  if (!container) throw new Error('mountSynthUi requires a container element');

  const root = document.createElement('div');
  root.className = 'synth-rack';
  root.dataset.subtab = 'osc';
  container.innerHTML = '';
  container.appendChild(root);

  const paramControls = new Map(); // paramId -> Array<() => void> sync callbacks
  // Controls Rust draws: each takes the patches for its param id
  const bindPatch = uiPatchMap(host);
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

  // groups: optional [{ label, types: [{ id, name }] }] in menu order; the option values are then the ids.
  function makeSelect(id, optionsList, extraClass, groups) {
    const sel = document.createElement('select');
    sel.className = 's2-select' + (extraClass ? ' ' + extraClass : '');
    if (groups) {
      groups.forEach((grp) => {
        const og = document.createElement('optgroup');
        og.label = grp.label;
        grp.types.forEach((t) => {
          const opt = document.createElement('option');
          opt.value = String(t.id);
          opt.textContent = t.name;
          og.appendChild(opt);
        });
        sel.appendChild(og);
      });
    }
    for (let i = 0; !groups && i < optionsList.length; i++) {
      const opt = document.createElement('option');
      opt.value = String(i);
      opt.textContent = optionsList[i];
      sel.appendChild(opt);
    }
    sel.addEventListener('change', () => {
      host.setParam(id, Number(sel.value), true);
    });
    sel.value = String(host.paramPick(id));
    bindPatch(id, sel, (p) => {
      if (p.pick !== undefined) sel.value = String(p.pick);
    });
    markModDest(sel, id);
    return sel;
  }

  function makeToggle(id, label, accentClass) {
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 's2-toggle' + (accentClass ? ' ' + accentClass : '');
    btn.textContent = label;
    btn.addEventListener('click', (e) => {
      host.pushUndo();
      host.toggleParam(id, e.timeStamp);
    });
    const show = (on) => {
      btn.classList.toggle('is-active', on);
      uiAttr(btn, 'aria-pressed', on);
    };
    show(host.getParam(id) >= 0.5);
    bindPatch(id, btn, (p) => {
      if (p.on !== undefined) show(p.on);
    });
    markModDest(btn, id);
    return btn;
  }

  function makeLedButton(id, title) {
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 's2-led-btn';
    btn.title = title || 'Toggle';
    btn.setAttribute('aria-label', title || 'Toggle');
    btn.addEventListener('click', (e) => {
      host.pushUndo();
      host.toggleParam(id, e.timeStamp);
    });
    const show = (on) => {
      btn.classList.toggle('is-on', on);
      uiAttr(btn, 'aria-pressed', on);
    };
    show(host.getParam(id) >= 0.5);
    bindPatch(id, btn, (p) => {
      if (p.on !== undefined) show(p.on);
    });
    markModDest(btn, id);
    return btn;
  }

  function makeStepper(id, prefix) {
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

    dec.addEventListener('click', (e) => {
      host.pushUndo();
      host.stepParam(id, -1, e.timeStamp);
    });
    inc.addEventListener('click', (e) => {
      host.pushUndo();
      host.stepParam(id, 1, e.timeStamp);
    });
    const show = (v) => uiText(valEl, (prefix ? prefix + ' ' : '') + v);
    show(host.paramPick(id));
    bindPatch(id, valEl, (p) => {
      if (p.pick !== undefined) show(p.pick);
    });

    wrap.appendChild(dec);
    wrap.appendChild(valEl);
    wrap.appendChild(inc);
    markModDest(wrap, id);
    return wrap;
  }

  // Controls of an oscillator, built from the layout the Rust engine gives for its mode (crates/dsp/src/osc_panel.rs);
  // the Rust engine also says which are shown, enabled, or (a pane button) pressed.
  function mountOscPanel(o, pMode) {
    const KIND = rustIds('PANEL_KIND');
    const STATE = rustIds('PANEL_STATE');
    const accents = [UI_THEME.sig, UI_THEME.sigHi, UI_THEME.mod];
    const root = document.createElement('div');
    root.className = 's2-osc-mode-panels';
    const panels = new Map();
    let current = null;
    const syncStates = () => {
      if (!current) return;
      const states = host.oscPanelStates(o, current.mode);
      current.controls.forEach(({ el, kind }, i) => {
        el.hidden = states[i] === STATE.HIDDEN;
        el.classList.toggle('is-disabled', states[i] === STATE.DISABLED);
        if (kind === KIND.PANE_BUTTON) el.classList.toggle('is-active', states[i] === STATE.ACTIVE);
      });
      current.graphs.forEach((draw) => draw());
    };
    const cell = (label, control) => {
      const c = document.createElement('label');
      c.className = 's2-osc-panel-cell';
      const cap = document.createElement('span');
      cap.className = 's2-micro-lbl';
      cap.textContent = label;
      c.append(cap, control);
      return c;
    };
    const envGraph = (graphs) => {
      const canvas = document.createElement('canvas');
      canvas.className = 's2-ms-env-graph';
      canvas.style.touchAction = 'none';
      const draw = () => {
        if (!canvas.isConnected || !canvas.clientWidth) return;
        canvas.width = canvas.clientWidth;
        canvas.height = canvas.clientHeight;
        host.oscView(o, canvas.width, canvas.height, true).then((items) => {
          const ctx = canvas.getContext('2d');
          if (!ctx) return;
          ctx.clearRect(0, 0, canvas.width, canvas.height);
          paintDisplay(ctx, items);
        }, () => {});
      };
      const send = (e, phase) => {
        const r = canvas.getBoundingClientRect();
        host.oscPointer(o, true, phase, e.clientX - r.left, e.clientY - r.top, r.width, r.height).then(draw, () => {});
      };
      let dragging = false;
      canvas.addEventListener('pointerdown', (e) => {
        e.preventDefault();
        dragging = true;
        send(e, POINTER.DOWN);
        try {
          canvas.setPointerCapture(e.pointerId);
        } catch (_) {}
      });
      canvas.addEventListener('pointermove', (e) => {
        if (dragging) send(e, POINTER.MOVE);
      });
      const end = (e) => {
        if (!dragging) return;
        dragging = false;
        send(e, POINTER.UP);
      };
      canvas.addEventListener('pointerup', end);
      canvas.addEventListener('pointercancel', end);
      graphs.push(draw);
      return canvas;
    };
    const build = (mode) => {
      const el = document.createElement('div');
      el.className = 's2-osc-mode-panel';
      const controls = [];
      const graphs = [];
      let row = el;
      oscPanelLayout(o, mode).forEach((it) => {
        let c;
        if (it.kind === KIND.ROW) {
          row = document.createElement('div');
          row.className = 's2-osc-panel-row';
          if (it.label) {
            const cap = document.createElement('span');
            cap.className = 's2-micro-lbl s2-osc-panel-caption';
            cap.textContent = it.label;
            row.appendChild(cap);
          }
          el.appendChild(row);
          controls.push({ el: row, kind: it.kind });
          return;
        }
        if (it.kind === KIND.KNOB) {
          c = document.createElement('div');
          c.className = 's2-osc-panel-knob';
          mountParamKnob(c, it.id, { label: it.label, size: it.size, color: accents[it.accent] || accents[0] });
        } else if (it.kind === KIND.SELECT) {
          const sel = makeSelect(it.id, rustLabels(it.options), 's2-smp-loop');
          sel.setAttribute('aria-label', `${oscLabels[o]} ${it.label}`);
          c = cell(it.label, sel);
        } else if (it.kind === KIND.TOGGLE) {
          c = makeToggle(it.id, it.label, 's2-smp-toggle');
          c.setAttribute('aria-label', `${oscLabels[o]} ${it.label}`);
        } else if (it.kind === KIND.PANE_BUTTON) {
          c = document.createElement('button');
          c.type = 'button';
          c.className = 's2-toggle s2-smp-toggle';
          c.textContent = it.label;
          c.addEventListener('click', () => {
            host.toggleOscPane(o);
            syncStates();
          });
        } else if (it.kind === KIND.ENV_GRAPH) {
          c = envGraph(graphs);
        } else {
          return;
        }
        row.appendChild(c);
        controls.push({ el: c, kind: it.kind });
        if (it.id) registerSync(it.id, () => current && current.el === el && syncStates());
      });
      // A row of knobs only spreads them over equal columns, one line wide
      el.querySelectorAll('.s2-osc-panel-row').forEach((r) => {
        const kids = [...r.children].filter((k) => !k.classList.contains('s2-osc-panel-caption'));
        r.classList.toggle('s2-osc-knob-row', kids.length > 0 && kids.every((k) => k.classList.contains('s2-osc-panel-knob')));
      });
      return { mode, el, controls, graphs };
    };
    const showMode = () => {
      const mode = host.getParam(pMode);
      if (!panels.has(mode)) {
        const p = build(mode);
        panels.set(mode, p);
        root.appendChild(p.el);
      }
      current = panels.get(mode);
      panels.forEach((p) => {
        p.el.hidden = p !== current;
      });
      syncStates();
    };
    registerSync(pMode, showMode);
    host.on('view', syncStates);
    showMode();
    return root;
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

  // Oscillator module menu: Lock / Init / Copy / Copy (w/mods) / Paste / settings panels; clipboard, locks, init
  // values and rows live in the Rust engine
  function openOscMenu(o, anchor) {
    closeKnobMenu();
    const menu = document.createElement('div');
    menu.className = 's2-knob-menu';
    const t = document.createElement('div');
    t.className = 's2-knob-menu-title';
    t.textContent = ['OSC A', 'OSC B', 'OSC C'][o];
    menu.appendChild(t);
    const locked = host.oscModuleLocked(o);
    const item = (label, fn, disabled) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 's2-toggle s2-menu-item';
      b.textContent = label;
      b.disabled = !!disabled;
      b.addEventListener('click', () => {
        fn();
        if (knobMenu === menu) closeKnobMenu();
      });
      menu.appendChild(b);
    };
    item(locked ? 'Unlock Module' : 'Lock Module', () => host.oscModuleLockToggle(o));
    item('Init Module', () => {
      matrixOp('mod_osc_init', [o], { undo: true, curves: true }).then(syncAll);
    });
    // Asking again right after a copy keeps the Paste item's answer fresh for the next time the menu opens
    const copy = (mods) => matrixOp('mod_osc_copy', [o, mods]).then(() => host.matrixCall('mod_osc_clip_full'));
    item('Copy', () => copy(0));
    item('Copy (w/mods)', () => copy(1));
    item('Paste', () => {
      matrixOp('mod_osc_paste', [o], { undo: true, curves: true });
    }, host.matrixCall('mod_osc_clip_full') !== 1);
    item('Unison Settings…', () => openOscPanel(o, OSC_PANEL.UNISON, anchor));
    item('Options…', () => openOscPanel(o, OSC_PANEL.OPTIONS, anchor));
    document.body.appendChild(menu);
    const r = anchor.getBoundingClientRect();
    menu.style.left = Math.max(6, Math.min(window.innerWidth - menu.offsetWidth - 6, r.left)) + 'px';
    menu.style.top = r.bottom + 6 + 'px';
    knobMenu = menu;
  }

  // Oscillator settings panel (unison settings, options): the rows, their widgets and option lists come from the Rust
  // engine and follow the oscillator's params while the panel is open.
  const OSC_PANEL = rustIds('OSC_PANEL');
  const OSC_WIDGET = rustIds('OSC_WIDGET');
  let oscPanelRedraw = null;
  function openOscPanel(o, panel, anchor) {
    const labels = rustLabels('OSC_ROW');
    const lists = rustLabels('OSC_ROW_LISTS');
    const rowKey = () => host.oscPanelRows(o, panel).map((r) => r.id).join(',');
    let shown = null;
    let again = null;
    const menu = showPopover(anchor, (m, rerender) => {
      again = rerender;
      const rows = host.oscPanelRows(o, panel);
      shown = rows.map((r) => r.id).join(',');
      m.appendChild(popEl('div', 's2-knob-menu-title', `${['OSC A', 'OSC B', 'OSC C'][o]} ${panel === OSC_PANEL.UNISON ? 'UNISON' : 'OPTIONS'}`));
      rows.forEach((r) => {
        const line = popEl('div', 's2-knob-menu-row');
        if (r.widget === OSC_WIDGET.KNOB) {
          mountParamKnob(line, r.id, { label: labels[r.label], size: 36 });
        } else {
          line.appendChild(popEl('span', 's2-micro-lbl', labels[r.label]));
          line.appendChild(r.widget === OSC_WIDGET.SELECT ? makeSelect(r.id, rustLabels(lists[r.list]), 's2-warp-sel') : makeToggle(r.id, 'ON'));
        }
        m.appendChild(line);
      });
    });
    oscPanelRedraw = () => {
      if (knobMenu !== menu) {
        oscPanelRedraw = null;
      } else if (rowKey() !== shown) {
        again();
      }
    };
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
      b.addEventListener('click', (e) => {
        host.pushUndo();
        host.toggleParam(paramId, e.timeStamp);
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
        popItem(menu, 'Bypass Modulator' + selName, (e) => {
          host.pushUndo();
          host.toggleParam(matrixParam(sel, 4), e.timeStamp);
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
        host.resetControl(id);
        closeKnobMenu();
      }, { disabled: !meta });
      popItem(menu, 'Enter Value…', () => {
        closeKnobMenu();
        typeParamValue(id, readoutOf(anchor));
      }, { disabled: !meta });
      // WT POS: frames of an imported table step as the knob moves unless the oscillator smooths between them
      const wtOsc = [oscParam(0, 6), oscParam(1, 6), oscParam(2, 6)].indexOf(id);
      if (wtOsc >= 0) {
        const smoothId = PARAM_ID.OSC_WT_SMOOTH_BASE + wtOsc;
        const smoothOn = host.getParam(smoothId) >= 0.5;
        const b = popItem(menu, 'Smooth position', (e) => {
          host.pushUndo();
          host.toggleParam(smoothId, e.timeStamp);
          rerender();
        }, { checked: smoothOn });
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

  // Typed entry in place over `anchor` (a readout); the Rust engine parses the text. A locked param still takes it.
  function typeParamValue(id, anchor) {
    if (!PARAM_META[id] || !anchor) return;
    openValueEditor(anchor, id, host.getParam(id), (v) => host.setParam(id, v, true));
  }

  // The value readout of the knob that `anchor` belongs to, else `anchor`
  const readoutOf = (anchor) => {
    const w = anchor && anchor.closest ? anchor.closest('.knob-widget') : null;
    return (w && w.querySelector(':scope > .knob-value')) || anchor;
  };

  function mountParamKnob(parent, id, overrides) {
    const k = createKnob(parent, {
      label: (overrides && overrides.label) || (PARAM_META[id] ? PARAM_META[id].name : `P${id}`),
      host,
      paramId: id,
      size: (overrides && overrides.size) || 44,
      color: (overrides && overrides.color) || UI_THEME.sig,
      format: overrides && overrides.format,
      modAssign: {
        onTypeValue: (anchor) => typeParamValue(id, anchor),
      },
      onReset: () => host.resetParam(id),
      onStart: () => host.editBegin(),
      onStep: () => host.touchUndo(id),
      onEnd: () => host.editEnd(),
    });
    if (overrides && overrides.format) registerSync(id, k.refresh);
    return k;
  }

  // Mobile Sub-Tab Strip
  const subTabBar = document.createElement('div');
  subTabBar.className = 'synth-subtabs';
  subTabBar.setAttribute('role', 'tablist');
  // Pages, their labels and the screen each shows: the Rust page table (crates/dsp/src/phone_nav.rs)
  const subTabs = NAV_PAGES.map((id, i) => ({ id, label: NAV_PAGE_LABELS[i], extra: i >= NAV.FIRST_EXTRA_PAGE, page: NAV_PAGE_SCREENS[i] }));
  const subTabBtns = {};
  for (let i = 0; i < subTabs.length; i++) {
    const t = subTabs[i];
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'synth-subtab-btn' + (t.extra ? ' is-extra' : '') + (t.id === 'osc' ? ' is-active' : '');
    b.textContent = t.label;
    b.dataset.tab = t.page;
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
    if (soundStrip) soundStrip.mark(id);
  }

  // Phone: the one tab row of the SOUND group, each module of the sound book and MIX (Rust SOUND_STRIP)
  let soundStrip = null;
  const soundStripEl = document.createElement('div');
  soundStripEl.className = 'sound-strip';
  soundStripEl.setAttribute('role', 'tablist');
  soundStripEl.setAttribute('aria-label', 'Sound modules');

  // ARP and CLIP are two screens of the seq page: the nav button picks the page and its mode.
  const pageOfTab = (id) => NAV_PAGE_SCREENS[NAV_PAGES.indexOf(id)] || id;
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
  subOctRow.appendChild(makeStepper(PARAM_ID.SUB_OCTAVE));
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
    sb.addEventListener('click', (e) => {
      host.pushUndo();
      host.pickParam(PARAM_ID.SUB_SHAPE, s, e.timeStamp);
    });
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
  mountParamKnob(subKnobs, PARAM_ID.SUB_PAN, { label: 'PAN', size: 42, color: UI_THEME.sig });
  mountParamKnob(subKnobs, PARAM_ID.SUB_LEVEL, { label: 'LEVEL', size: 46, color: UI_THEME.sig });
  subBody.appendChild(subKnobs);
  subCard.appendChild(subBody);
  upperRow.appendChild(subCard);

  // --- OSC A, OSC B, OSC C CARDS ---
  const oscDisplays = []; // for redrawing 2D/3D wavetables
  const oscPhoneRows = [];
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
    const modeSel = makeSelect(pMode, OSC_MODE_NAMES, 's2-mode-sel');
    const routeSel = makeSelect(pRoute, OSC_ROUTE_NAMES, 's2-route-sel');
    head.append(modeSel, routeSel);
    // Phone: the header row also holds the source switch, and the ⋯ menu the type, route and table actions
    const moreBtn = popEl('button', 's2-osc-more', '\u22EF');
    moreBtn.setAttribute('aria-label', `${oscLabels[o]} menu`);
    moreBtn.setAttribute('aria-haspopup', 'dialog');
    head.appendChild(moreBtn);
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

    // The view of the wavetable display (the Rust engine keeps it; a tap on the display turns it too)
    const viewToggle = document.createElement('button');
    viewToggle.type = 'button';
    viewToggle.className = 's2-mini-btn s2-view-btn';
    viewToggle.title = 'Wavetable view: the played cycle, every frame, or the harmonics of every frame (or tap the display)';
    viewToggle.setAttribute('aria-label', `${oscLabels[o]} wavetable view`);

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
      uiHidden(morphBtn, !content.morphable(o));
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
          uiText(sourceBtn, lab.text);
          sourceBtn.dataset.state = lab.state;
        });
        return;
      }
      const lab = content.label(o);
      uiText(sourceBtn, lab.text);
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
      importBtns.push(b);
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
    const importBtns = [];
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
    impBtn('EDIT WT', 'Edit the user wavetable: frames, waveform and harmonics; from another table it starts from that table at its own frame count', async () => {
      const bank = host.getParam(pBank) | 0;
      if ((host.getParam(pMode) | 0) === 0 && bank !== 8) {
        const t = await host.getWavetableCycles(bank).catch(() => null);
        if (t) rustWte.import(t);
      }
      host.pushUndo();
      host.setParam(pMode, 0, false);
      host.setParam(pBank, 8, false);
      openFftEditor();
    });
    src.appendChild(importBar);
    src.appendChild(importStatus);

    const OSC_MENU_ACTION = { [OSC_MENU.SAMPLE]: 0, [OSC_MENU.IMPORT]: 1, [OSC_MENU.EDIT_TABLE]: 2 };
    const choiceMenu = (menu, rerender, item, sel, names) => {
      const id = sel === modeSel ? pMode : pRoute;
      popHead(menu, OSC_MENU_LABELS[item], null, () => {
        view = -1;
        rerender();
      });
      const cur = sel.selectedIndex;
      names.forEach((name, v) =>
        popItem(menu, name, () => {
          closeKnobMenu();
          host.setParam(id, v, true);
        }, { checked: v === cur })
      );
    };
    let view = -1;
    moreBtn.addEventListener('click', () => {
      view = -1;
      showPopover(moreBtn, (menu, rerender) => {
        if (view === OSC_MENU.TYPE) return choiceMenu(menu, rerender, view, modeSel, OSC_MODE_NAMES);
        if (view === OSC_MENU.ROUTE) return choiceMenu(menu, rerender, view, routeSel, OSC_ROUTE_NAMES);
        popHead(menu, oscLabels[o]);
        OSC_MENU_LABELS.forEach((label, item) => {
          if (item === OSC_MENU.TYPE || item === OSC_MENU.ROUTE) {
            const names = item === OSC_MENU.TYPE ? OSC_MODE_NAMES : OSC_ROUTE_NAMES;
            const sel = item === OSC_MENU.TYPE ? modeSel : routeSel;
            popItem(menu, `${label}: ${names[sel.selectedIndex] || ''}`, () => {
              view = item;
              rerender();
            }, { sub: true });
            return;
          }
          popItem(menu, label, () => {
            closeKnobMenu();
            importBtns[OSC_MENU_ACTION[item]].click();
          });
        });
      });
    });

    // Pitch row (OCT / SEM / FIN / CRS)
    const pitchRow = document.createElement('div');
    pitchRow.className = 's2-pitch-row';
    const octWrap = document.createElement('div');
    octWrap.className = 's2-pitch-cell';
    octWrap.innerHTML = '<span class="s2-micro-lbl">OCT</span>';
    octWrap.appendChild(makeStepper(pOct));
    const semWrap = document.createElement('div');
    semWrap.className = 's2-pitch-cell';
    semWrap.innerHTML = '<span class="s2-micro-lbl">SEM</span>';
    semWrap.appendChild(makeStepper(pSem));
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
    const pitchKnobs = document.createElement('div');
    pitchKnobs.className = 's2-pitch-knobs';
    PITCH_ROW_LABELS.forEach((label, k) => mountParamKnob(pitchKnobs, pitchParam(o, k), { label, size: 34, color: UI_THEME.sig }));
    src.appendChild(pitchKnobs);
    oscPhoneRows.push(() => head.insertBefore(bankBar, moreBtn));

    // Wavetable display well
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
    attachResize({
      host,
      area: 'wt',
      label: 'wavetable display',
      target: wtCanvas,
      place: (el) => src.appendChild(el),
      apply: (px) => {
        wtCanvas.style.height = px ? px + 'px' : '';
      },
    });
    // Multisample: the display the Rust side lays out; a tap switches between zone map and waveform
    const isMs = () => Math.round(host.getParam(pMode)) === MULTISAMPLE_MODE;
    const msView = createInstrumentView(host, o, wtCanvas.width, wtCanvas.height, () => drawOscDisplay(), () => isMs() && card.isConnected);
    wtCanvas.addEventListener('click', () => {
      if (isMs()) msView.toggleWave();
    });
    registerSync(pMode, () => {
      if (isMs()) msView.refresh();
    });

    // Display lists the Rust engine drew, each for the canvas size it was asked for: the Sample, Granular and
    // Spectral display, and the Wavetable display
    const noItems = new Float32Array(0);
    let oscItems = { items: noItems, w: DISPLAY_W, h: DISPLAY_H };
    let wtItems = { items: noItems, w: DISPLAY_W, h: DISPLAY_H };
    let cssSize = { w: DISPLAY_W, h: DISPLAY_H };
    const paintOscDisplay = () => {
      const ctx = wtCanvas.getContext('2d');
      if (!ctx) return;
      // A hidden canvas keeps its backing and the size it was last shown at
      const r = uiBox(wtCanvas);
      if (r.width >= 2 && r.height >= 2) {
        cssSize = { w: r.width, h: r.height };
        const dpr = Math.min(2, window.devicePixelRatio || 1);
        const bw = Math.round(r.width * dpr);
        const bh = Math.round(r.height * dpr);
        if (wtCanvas.width !== bw || wtCanvas.height !== bh) {
          wtCanvas.width = bw;
          wtCanvas.height = bh;
        }
      }
      const mode = Math.round(host.getParam(pMode));
      const shown = mode === MULTISAMPLE_MODE ? { items: noItems, w: DISPLAY_W, h: DISPLAY_H } : mode === 0 ? wtItems : oscItems;
      const { w, h } = shown;
      ctx.setTransform(wtCanvas.width / w, 0, 0, wtCanvas.height / h, 0, 0);
      ctx.globalAlpha = 1;
      uiPaintWell(ctx, w, h, 'sig');

      if (mode !== 0) {
        ctx.strokeStyle = uiTint(UI_THEME.ink, 0.06);
        ctx.lineWidth = 1;
        ctx.beginPath();
        ctx.moveTo(0, h * 0.5);
        ctx.lineTo(w, h * 0.5);
        ctx.moveTo(w * 0.5, 0);
        ctx.lineTo(w * 0.5, h);
        ctx.stroke();
      }

      const bank = Math.round(host.getParam(pBank));
      const wtPos = host.getParam(pWtPos);
      const enabled = host.getParam(pEn) >= 0.5;
      const view = host.getWavetableView(bank, wtPos);
      const badge =
        mode === 0
          ? `F ${view.current + 1}/${view.frames}`
          : `${OSC_MODE_NAMES[mode].toUpperCase()} · ${Math.round(wtPos * 100)}%`;
      if (wtBadge.textContent !== badge) wtBadge.textContent = badge;

      // An oscillator that is off still shows its table, dimmed under the label
      if (!enabled) {
        ctx.fillStyle = uiTint(UI_THEME.ink3, 0.45);
        ctx.font = '600 11px ui-monospace, monospace';
        ctx.fillText('BYPASSED', 10, 20);
      }
      const dim = enabled ? 1 : 0.35;
      if (mode === MULTISAMPLE_MODE) {
        ctx.globalAlpha = dim;
        msView.draw(ctx);
        ctx.globalAlpha = 1;
        return;
      }
      // Sample, Granular, Spectral: waveform or spectrogram, markers, playhead, grains; Wavetable: the played cycle
      // or the frames
      paintDisplay(ctx, shown.items, dim);
    };
    const drawOscDisplay = pgOncePerFrame(paintOscDisplay);

    // Display gestures: the Rust engine decides what a press, drag, double click or wheel does (WT POS scrub,
    // marker drags, zoom and pan)
    const refreshOscView = () => {
      if (!card.isConnected || document.hidden || isMs()) return;
      const { w, h } = cssSize;
      if ((host.getParam(pMode) | 0) === 0) {
        oscItems = { items: noItems, w, h };
        host.oscWtView(o, w, h).then(
          (v) => {
            wtItems = { items: v.items, w, h };
            uiText(viewToggle, WT_VIEW_NAMES[v.view] || '');
            drawOscDisplay();
          },
          () => {},
        );
        return;
      }
      host.oscView(o, w, h, false).then(
        (items) => {
          oscItems = { items, w, h };
          drawOscDisplay();
        },
        () => {},
      );
    };
    const refreshOscSoon = pgOncePerFrame(refreshOscView);
    viewToggle.addEventListener('click', () => {
      host.oscWtViewNext(o).then(refreshOscView, () => {});
    });
    // Playhead and grains move without param changes: poll while the Rust engine draws this visible display
    setInterval(() => {
      if (!document.hidden && wtCanvas.offsetParent !== null && oscItems.items.length) refreshOscView();
    }, DISPLAY_POLL_MS);
    const displayPointer = (e, phase) => {
      const r = wtCanvas.getBoundingClientRect();
      return host.oscPointer(o, false, phase, e.clientX - r.left, e.clientY - r.top, r.width, r.height).then(refreshOscView, () => {});
    };
    let wtDrag = false;
    wtCanvas.addEventListener('pointerdown', (e) => {
      if (isMs()) return;
      e.preventDefault();
      wtDrag = true;
      displayPointer(e, POINTER.DOWN);
      try {
        wtCanvas.setPointerCapture(e.pointerId);
      } catch (_) {}
    });
    wtCanvas.addEventListener('pointermove', (e) => {
      if (wtDrag) displayPointer(e, POINTER.MOVE);
    });
    const endWtDrag = (e) => {
      if (!wtDrag) return;
      wtDrag = false;
      displayPointer(e, POINTER.UP);
      try {
        wtCanvas.releasePointerCapture(e.pointerId);
      } catch (_) {}
    };
    wtCanvas.addEventListener('pointerup', endWtDrag);
    wtCanvas.addEventListener('pointercancel', endWtDrag);
    wtCanvas.addEventListener('dblclick', (e) => {
      if (!isMs()) displayPointer(e, POINTER.RESET);
    });
    wtCanvas.addEventListener(
      'wheel',
      (e) => {
        if (!oscItems.items.length) return;
        e.preventDefault();
        const r = wtCanvas.getBoundingClientRect();
        host.oscWheel(o, e.clientX - r.left, r.width, e.deltaY);
        refreshOscView();
      },
      { passive: false },
    );

    registerSync(pEn, drawOscDisplay);
    registerSync(pMode, drawOscDisplay);
    registerSync(pBank, drawOscDisplay);
    registerSync(pWtPos, drawOscDisplay);
    [pMode, pBank, pWtPos, ...[0, 1, 2, 3, 4].map(pSmp)].forEach((id) => registerSync(id, refreshOscView));
    content.on(() => {
      syncSource();
      syncMorph();
      drawOscDisplay();
      refreshOscSoon();
    });
    [pMode, pBank].forEach((id) => registerSync(id, syncMorph));
    [pW1Mode, pW1Amt, pW2Mode, pW2Amt, oscParam(o, 11), PARAM_ID.OSC_SYNC_VAR_BASE + o].forEach((id) => registerSync(id, refreshOscSoon));
    syncSource();
    syncMorph();
    oscDisplays.push(() => {
      drawOscDisplay();
      refreshOscSoon();
    });
    if (typeof ResizeObserver === 'function')
      new ResizeObserver(() => {
        drawOscDisplay();
        refreshOscSoon();
      }).observe(wtCanvas);

    // Metallic Lower Chassis Controls
    const chassis = document.createElement('div');
    chassis.className = 's2-osc-chassis';

    // Unison bar, then the controls of the oscillator mode
    const uniRow = document.createElement('div');
    uniRow.className = 's2-unison-row';
    const uniLbl = document.createElement('span');
    uniLbl.className = 's2-micro-lbl';
    uniLbl.textContent = 'UNISON';
    uniRow.appendChild(uniLbl);
    const uniStep = makeStepper(pUni);
    uniStep.classList.add('s2-unison-counter');
    uniRow.appendChild(uniStep);
    const stackSel = makeSelect(PARAM_ID.OSC_STACK_BASE + o, UNISON_STACK_NAMES, 's2-warp-sel s2-stack-sel');
    stackSel.title = 'Unison stack: transpose some unison voices';
    stackSel.setAttribute('aria-label', `OSC ${'ABC'[o]} unison stack`);
    uniRow.appendChild(stackSel);
    const uniSet = popEl('button', 's2-toggle s2-uni-set', 'SET');
    uniSet.title = 'Unison settings: mode, stack, width, range and spreads';
    uniSet.setAttribute('aria-label', `OSC ${'ABC'[o]} unison settings`);
    uniSet.addEventListener('click', () => openOscPanel(o, OSC_PANEL.UNISON, uniSet));
    uniRow.appendChild(uniSet);
    chassis.appendChild(uniRow);

    chassis.appendChild(mountOscPanel(o, pMode));

    // Dual Serial Warp Row + Pan + Level
    const warpRow = document.createElement('div');
    warpRow.className = 's2-warp-row';

    // A warp slot on Remap 1, 2 or 4 shows a pencil that opens the oscillator's remap curve (Rust names the target)
    const remapPens = [];
    const warpSlot = (pModeId, pAmtId, name) => {
      const box = popEl('div', 's2-warp-slot');
      const head = popEl('div', 's2-warp-head');
      head.appendChild(makeSelect(pModeId, WARP_MODE_NAMES, 's2-warp-sel'));
      const pen = popEl('button', 's2-mini-btn s2-remap-pen', '✎');
      pen.title = 'Draw the remap curve';
      pen.setAttribute('aria-label', `OSC ${'ABC'[o]} ${name} remap curve`);
      pen.setAttribute('aria-haspopup', 'dialog');
      const slot = remapPens.length;
      pen.addEventListener('click', () => openRemapCurve(o, host.oscRemapTarget(o, slot), pen));
      head.appendChild(pen);
      remapPens.push(pen);
      box.appendChild(head);
      mountParamKnob(box, pAmtId, { label: name, size: 38, color: UI_THEME.sigHi });
      return box;
    };
    const w1Box = warpSlot(pW1Mode, pW1Amt, 'WARP 1');
    const w2Box = warpSlot(pW2Mode, pW2Amt, 'WARP 2');
    const syncRemapPens = () => {
      remapPens.forEach((pen, slot) => {
        uiHidden(pen, host.oscRemapTarget(o, slot) < 0);
      });
    };
    [pW1Mode, pW2Mode].forEach((id) => registerSync(id, syncRemapPens));
    oscDisplays.push(syncRemapPens);
    syncRemapPens();

    // SWAP WARPS and the Sync softness fader (shown while a slot is on Sync, as Rust decides)
    const midBox = document.createElement('div');
    midBox.className = 's2-warp-slot s2-warp-mid';
    const swapBtn = document.createElement('button');
    swapBtn.className = 's2-mini-btn';
    swapBtn.textContent = 'SWAP';
    swapBtn.title = 'Swap WARP 1 and WARP 2';
    swapBtn.setAttribute('aria-label', `OSC ${'ABC'[o]} swap warps`);
    swapBtn.addEventListener('click', () => host.oscWarpSwap(o));
    midBox.appendChild(swapBtn);
    const varBox = document.createElement('div');
    mountParamKnob(varBox, PARAM_ID.OSC_SYNC_VAR_BASE + o, { label: 'VAR', size: 30, color: UI_THEME.sigHi });
    midBox.appendChild(varBox);
    const syncWarpVar = () => {
      uiHidden(varBox, !host.oscWarpVarShown(o));
    };
    [pW1Mode, pW2Mode].forEach((id) => registerSync(id, syncWarpVar));
    oscDisplays.push(syncWarpVar);
    syncWarpVar();

    const outBox = document.createElement('div');
    outBox.className = 's2-warp-slot s2-out-slot';
    mountParamKnob(outBox, pPan, { label: 'PAN', size: 38, color: UI_THEME.sig });
    mountParamKnob(outBox, pLvl, { label: 'LEVEL', size: 44, color: UI_THEME.sig });

    warpRow.appendChild(w1Box);
    warpRow.appendChild(midBox);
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
  mountParamKnob(noiseKnobs, PARAM_ID.NOISE_PITCH, { label: 'PITCH', size: 42, color: UI_THEME.sig });
  mountParamKnob(noiseKnobs, PARAM_ID.NOISE_LEVEL, { label: 'LEVEL', size: 44, color: UI_THEME.sig });
  noiseBody.appendChild(noiseKnobs);
  const noiseTone = document.createElement('div');
  noiseTone.className = 's2-knob-row';
  mountParamKnob(noiseTone, NOISE_COLOR_ID, { label: 'COLOR', size: 34, color: UI_THEME.sig });
  mountParamKnob(noiseTone, NOISE_PAN_ID, { label: 'PAN', size: 34, color: UI_THEME.sig });
  noiseBody.appendChild(noiseTone);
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
    oscPhoneRows.forEach((fn) => fn());
    const stripOn = { sub: on(PARAM_ID.SUB_ENABLED), 'osc-a': on(oscParam(0, 0)), 'osc-b': on(oscParam(1, 0)), 'osc-c': on(oscParam(2, 0)), noise: on(PARAM_ID.NOISE_ENABLED), 'filter-1': on(180), 'filter-2': on(190) };
    const stripBtns = SOUND_STRIP.map((key, i) => {
      const b = popEl('button', 'sound-strip-tab' + (SOUND_STRIP_SCREENS[i] !== 'osc' ? ' is-page' : ''));
      b.setAttribute('role', 'tab');
      b.dataset.key = key;
      const led = popEl('span', 'bk-led');
      led.setAttribute('aria-hidden', 'true');
      led.classList.toggle('is-none', !stripOn[key]);
      b.append(led, popEl('span', 'bk-tab-text', SOUND_STRIP_LABELS[i]));
      b.addEventListener('click', () => {
        setSubTab(SOUND_STRIP_SCREENS[i]);
        if (SOUND_STRIP_SCREENS[i] === 'osc') soundBook.show(key);
      });
      soundStripEl.appendChild(b);
      return b;
    });
    soundStrip = {
      mark(tab = activeSubTab) {
        const cur = tab === 'osc' ? soundBook.current() : tab;
        stripBtns.forEach((b, i) => {
          const isOn = stripOn[SOUND_STRIP[i]];
          b.classList.toggle('is-on', !!(isOn && isOn()));
          b.setAttribute('aria-label', SOUND_STRIP_NAMES[i]);
          const active = SOUND_STRIP[i] === cur;
          b.classList.toggle('is-active', active);
          b.setAttribute('aria-selected', active ? 'true' : 'false');
          if (active && b.scrollIntoView && soundStripEl.offsetParent) b.scrollIntoView({ block: 'nearest', inline: 'nearest' });
        });
      },
    };
    soundBook.onChange(() => soundStrip.mark());
    soundStrip.mark();
    [PARAM_ID.SUB_ENABLED, PARAM_ID.NOISE_ENABLED, oscParam(0, 0), oscParam(1, 0), oscParam(2, 0), 180, 190].forEach((id) =>
      registerSync(id, () => {
        soundBook.sync();
        soundStrip.mark();
      })
    );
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
      color: UI_THEME.mod,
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
  attachResize({
    host,
    area: 'env',
    label: 'envelope graph',
    target: envCanvas,
    place: (el) => envCard.appendChild(el),
    apply: (px) => {
      envCanvas.style.height = px ? px + 'px' : '';
    },
  });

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
  let envPainted = NaN;

  // Knob position, readout and param value all come from the Rust engine (knob law, BPM note values, dB or %)
  function mountEnvKnob(parent, e, f) {
    const k = createKnob(parent, {
      label: ENV_KNOB_LABELS[f],
      host,
      target: knobTargetEnv(e, f),
      read: () => host.envKnobGet(e, f),
      size: 42,
      color: f >= 6 ? UI_THEME.modHi : UI_THEME.mod,
      format: (pos) => host.envKnobReadout(e, f, pos, envLevelDb),
      modAssign: {
        onLongPress: (anchor) => openKnobMenu(host.envKnobParam(e, f), anchor),
        onTypeValue: (anchor) => typeParamValue(host.envKnobParam(e, f), anchor),
      },
      onReset: () => host.resetParam(host.envKnobParam(e, f)),
      onStart: () => host.editBegin(),
      onEnd: () => host.editEnd(),
    });
    envKnobs.push(k.refresh);
    // Asked now so the first drag already knows which param the knob writes
    host.envKnobParam(e, f);
    const id = envKnobModDest(e, f);
    if (id) {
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
  const drawEnvCanvas = (telemetry, frame) => {
    if (telemetry) lastEnvTelemetry = telemetry;
    if (envDirty) {
      envDirty = false;
      for (let i = 0; i < envKnobs.length; i++) envKnobs[i]();
    }
    const level = telEnv(lastEnvTelemetry, activeEnvIdx);
    if (frame && level === envPainted) return;
    envPainted = NaN;
    const box = uiBox(envCanvas);
    if (!box.width) return;
    const cw = box.clientWidth;
    const ch = box.clientHeight;
    if (cw && ch && (envCanvas.width !== cw || envCanvas.height !== ch)) {
      envCanvas.width = cw;
      envCanvas.height = ch;
    }
    const ctx = envCanvas.getContext('2d');
    const d = host.envGraph(activeEnvIdx, envBeatGrid, envView());
    if (!ctx || !d || d.length < G_POLY) return;
    const g = envGeom();
    const w = envCanvas.width;
    const h = envCanvas.height;
    uiPaintWell(ctx, w, h, 'mod');
    ctx.strokeStyle = uiTint(UI_THEME.ink, 0.06);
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
        ctx.strokeStyle = uiTint(UI_THEME.ink3, 0.25);
        ctx.lineWidth = 1.2;
        ctx.stroke();
      }
    }
    poly(d, 1);
    ctx.strokeStyle = UI_THEME.mod;
    ctx.lineWidth = UI_THEME.trace;
    uiBloom(ctx, UI_THEME.mod);
    ctx.stroke();
    uiBloomOff(ctx);
    ctx.lineTo(g.x0 + g.span, g.yBot);
    ctx.lineTo(g.x0, g.yBot);
    ctx.closePath();
    ctx.fillStyle = uiFade(ctx, UI_THEME.mod, 0.22, 0, g.yBot);
    ctx.fill();
    ctx.fillStyle = UI_THEME.modGlint;
    for (let i = 0; i < 6; i++) {
      const [x, y] = envXY(g, d[G_NODES + 2 * i], d[G_NODES + 2 * i + 1]);
      ctx.beginPath();
      ctx.arc(x, y, 3.2, 0, Math.PI * 2);
      ctx.fill();
    }
    for (let i = 0; i < 3; i++) {
      const [x, y] = envXY(g, d[G_HANDLES + 3 * i], d[G_HANDLES + 3 * i + 1]);
      const on = i === envHover || i === envDrag;
      if (on) uiBloom(ctx, UI_THEME.mod);
      ctx.fillStyle = on ? UI_THEME.mod : UI_THEME.chrome;
      ctx.fillRect(x - 3, y - 3, 6, 6);
      if (on) uiBloomOff(ctx);
    }
    const tags = [];
    if (host.getParam(envBpmId(activeEnvIdx)) >= 0.5) tags.push('BPM');
    if (host.getParam(envParam(activeEnvIdx, 7)) >= 0.5) tags.push('LOOP');
    if (envBeatGrid) tags.push('BEATS');
    ctx.fillStyle = uiTint(UI_THEME.ink, 0.6);
    ctx.font = '9px sans-serif';
    ctx.fillText(tags.join(' '), 8, 10);
    if (lastEnvTelemetry) {
      const lv = Math.max(0, Math.min(1, telEnv(lastEnvTelemetry, activeEnvIdx)));
      if (lv > 0.005) {
        const barH = lv * (g.yBot - g.yTop);
        ctx.fillStyle = uiTint(UI_THEME.modHi, 0.75);
        ctx.fillRect(w - 6, g.yBot - barH, 4, barH);
      }
    }
    envPainted = level;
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
      popHead(menu, `ENV ${e + 1}`, UI_THEME.mod);
      popItem(
        menu,
        'Legato Inverted',
        (ev) => {
          host.pushUndo();
          host.toggleParam(inv, ev.timeStamp);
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
  if (typeof ResizeObserver === 'function') new ResizeObserver(() => drawEnvCanvas()).observe(envCanvas);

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
  mountParamKnob(voiceBody, PARAM_ID.GLIDE_MS, { label: 'PORTA', size: 40, color: UI_THEME.sig });
  mountParamKnob(voiceBody, PARAM_ID.PORTA_CURVE, { label: 'CURVE', size: 40, color: UI_THEME.sig });
  const scaledBtn = makeToggle(PARAM_ID.PORTA_SCALED, 'SCALED', 'is-cyan s2-v-glide');
  scaledBtn.title = 'Glide time follows the interval: one octave takes the PORTA time';
  voiceBody.appendChild(scaledBtn);
  const noteGlideBtn = makeToggle(PARAM_ID.NOTE_FOLLOWS_PORTA, 'NOTE GLIDE', 'is-cyan s2-v-glide');
  noteGlideBtn.title = 'NOTE mod source follows the portamento instead of jumping to the new note';
  voiceBody.appendChild(noteGlideBtn);
  const curvesBtn = popEl('button', 's2-toggle is-cyan s2-v-curves', 'CURVES');
  curvesBtn.title = 'VELO and NOTE response curves';
  curvesBtn.setAttribute('aria-haspopup', 'dialog');
  curvesBtn.addEventListener('click', openKeyCurves);
  voiceBody.appendChild(curvesBtn);
  voiceCard.appendChild(voiceBody);
  modRow.appendChild(voiceCard);
  drawLfoCanvas();

  // A curve editor in an overlay with INIT GRAPH and DONE; the Rust engine edits and draws the curve
  // (crates/dsp/src/key_curves.rs). fill(editor, bar, tools) adds the editor's own controls and returns what to
  // run on each new Rust view.
  let curveOverlay = null;
  function openCurveOverlay({ title, target, label, initTitle, back, fill }) {
    if (curveOverlay) curveOverlay.close();
    const ov = popEl('div', 's2-overlay');
    const box = popEl('div', 's2-overlay-box s2-keycurve');
    box.setAttribute('role', 'dialog');
    box.setAttribute('aria-label', title);
    const head = popEl('div', 's2-panel-head');
    head.appendChild(popEl('span', 's2-panel-title', title));
    box.appendChild(head);
    const bar = popEl('div', 's2-keycurve-bar');
    box.appendChild(bar);
    const editor = mountCurveEditor(box, host, target, { label });
    const tools = popEl('div', 's2-keycurve-bar');
    box.appendChild(tools);
    const initBtn = popEl('button', 's2-toggle', 'INIT GRAPH');
    initBtn.title = initTitle;
    initBtn.addEventListener('click', () => editor.init());
    tools.appendChild(initBtn);
    const sync = fill ? fill(editor, bar, tools) : null;
    const doneBtn = popEl('button', 's2-toggle s2-map-done', 'DONE');
    doneBtn.title = 'Close the curve editor';
    tools.appendChild(doneBtn);
    const subs = sync ? [host.on('view', sync), host.on('refresh', sync)] : [];
    const close = () => {
      subs.forEach((off) => off());
      editor.destroy();
      ov.remove();
      curveOverlay = null;
      back.focus();
    };
    doneBtn.addEventListener('click', close);
    ov.addEventListener('click', (e) => {
      if (e.target === ov) close();
    });
    ov.addEventListener('keydown', (e) => {
      if (e.key === 'Escape') close();
    });
    ov.appendChild(box);
    document.body.appendChild(ov);
    curveOverlay = { close };
    if (sync) sync();
    editor.draw();
    doneBtn.focus();
  }

  const CURVE_HELP = 'double-click adds or removes a point, drag a point or the middle of a segment, Alt bends every segment';

  // VELO / NOTE response curves
  function openKeyCurves() {
    openCurveOverlay({
      title: 'KEY CURVES',
      target: CURVE_TARGET.velo,
      label: `Response curve: ${CURVE_HELP}`,
      initTitle: 'Back to the straight diagonal',
      back: curvesBtn,
      fill(editor, bar, tools) {
        const tabs = [['VELO', CURVE_TARGET.velo, 'Velocity response'], ['NOTE', CURVE_TARGET.note, 'Note number response']].map(([text, t, title]) => {
          const b = popEl('button', 's2-toggle is-cyan s2-keycurve-tab', text);
          b.title = title;
          b.addEventListener('click', () => {
            editor.setTarget(t);
            sync();
          });
          bar.appendChild(b);
          return [b, t];
        });
        const legBtn = popEl('button', 's2-toggle is-cyan', 'VELO LEGATO');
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
        return sync;
      },
    });
  }

  // The remap curve of oscillator `o` that its Remap 1, 2 and 4 warps read; `target` comes from the Rust engine
  function openRemapCurve(o, target, back) {
    if (target < 0) return;
    openCurveOverlay({
      title: `OSC ${'ABC'[o]} · REMAP CURVE`,
      target,
      label: `Remap curve, phase in along the bottom, read phase up the side: ${CURVE_HELP}`,
      initTitle: 'Back to the straight diagonal: the remap plays the cycle unchanged',
      back,
    });
  }

  // --- WAVETABLE EDITOR OF THE USER WAVETABLE (the Rust side holds it: rustWte) ---
  const GESTURE = rustIds('GESTURE');
  const WTE = rustIds('SIZE');
  let fftOverlay = null;
  let wteRedraw = () => {};
  const wteBuild = () => {
    if (!host.supportsUserAudio()) return;
    host.setEditedWavetable().then((r) => {
      for (let i = 0; i < oscDisplays.length; i++) oscDisplays[i]();
      wteRedraw(r && !r.ok ? r.reason : '');
    });
  };
  // A table the audio side changed (undo, a patch) is loaded back into the editor and built
  const wteSync = () =>
    host
      .wtDocChanged()
      .then((text) => {
        if (text && rustWte.loadText(text)) {
          wteBuild();
          wteRedraw('');
        }
        return !!text;
      })
      .catch(() => false);
  rustWte.reset(Date.now());
  wteSync().then((fromAudio) => {
    if (fromAudio) return;
    const saved = host.getUserWavetableHarmonics();
    if (!saved) return;
    const ok = typeof saved.text === 'string' ? rustWte.loadText(saved.text) : Array.isArray(saved.doc) ? rustWte.load(saved.doc) : rustWte.loadPair(saved.a, saved.b);
    if (ok && host.supportsUserAudio()) host.setWtDoc(rustWte.saveText()).then(wteBuild);
  });
  host.on('history', wteSync);
  host.on('refresh', wteSync);
  function openFftEditor() {
    if (fftOverlay) fftOverlay.remove();
    const ov = document.createElement('div');
    ov.className = 's2-overlay';
    const box = document.createElement('div');
    box.className = 's2-overlay-box s2-harm-box';
    box.innerHTML = '<div class="s2-panel-head"><span class="s2-panel-title">WAVETABLE EDITOR · USER WAVETABLE</span></div>';
    const status = document.createElement('div');
    status.className = 's2-micro-lbl s2-wte-status';
    const apply = () => {
      host.setWtDoc(rustWte.saveText());
      wteBuild();
    };
    const row = (cls) => {
      const r = document.createElement('div');
      r.className = `s2-clip-edit s2-wte-row ${cls || ''}`;
      box.appendChild(r);
      return r;
    };
    const btn = (parent, label, title, fn, cls) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = cls || 's2-mini-btn';
      b.textContent = label;
      b.title = title;
      b.addEventListener('click', fn);
      parent.appendChild(b);
      return b;
    };
    const label = (parent, cls) => {
      const l = document.createElement('span');
      l.className = `s2-micro-lbl ${cls || ''}`;
      parent.appendChild(l);
      return l;
    };
    // Ops of one WTE group: [first, end) of the op list
    const group = (name, next) => WTE_OP_NAMES.slice(WTE[name], next ? WTE[next] : WTE.WTE_OPS).map((n, k) => [n, WTE[name] + k]);
    const toggles = [];
    const opBtn = (parent, name, op, title) => {
      const b = btn(parent, name, title, () => runOp(op), 's2-toggle');
      toggles.push([b, op]);
      return b;
    };
    const menuBtn = (parent, text, title, head, ops) => {
      const b = btn(parent, text, title, () => {
        showPopover(b, (menu) => {
          popHead(menu, head);
          ops.forEach(([name, op]) => {
            popItem(menu, name, () => {
              closeKnobMenu();
              runOp(op);
            });
          });
        });
      });
      return b;
    };

    const nav = row('s2-harm-nav');
    btn(nav, '<', 'Previous frame', () => {
      rustWte.step(-1);
      draw();
    });
    const frameLbl = label(nav, 's2-harm-frame');
    btn(nav, '>', 'Next frame', () => {
      rustWte.step(1);
      draw();
    });
    const count = document.createElement('input');
    count.type = 'number';
    count.min = '1';
    count.max = String(WTE.WTE_MAX_FRAMES);
    count.className = 's2-num-input s2-wte-count';
    count.title = 'Frame count: the key frames spread over it, the frames between are made from them';
    count.addEventListener('change', () => {
      if (rustWte.setFrames(Number(count.value) || 1) === GESTURE.EDIT) apply();
      draw();
    });
    nav.appendChild(count);
    menuBtn(nav, 'FRAMES ▾', 'Frame tools on the selected frames', 'Frames', group('WTE_FRAME', 'WTE_MORPH'));
    opBtn(nav, WTE_OP_NAMES[WTE.WTE_TOGGLE + 1], WTE.WTE_TOGGLE + 1, 'Range select: a tap on the strip grows the selection');

    const cv = document.createElement('canvas');
    cv.className = 's2-fft-canvas s2-wte-canvas';
    cv.style.touchAction = 'none';
    box.appendChild(cv);
    const hint = label(box, '');
    hint.textContent = 'Strip: tap a frame, drag to scroll, hold then drag to move · waveform and harmonics: draw · bottom bar: scroll the harmonics';

    const harm = row();
    const harmLbl = label(harm, 's2-harm-frame');
    menuBtn(harm, 'HARMONICS ▾', 'Operations on this frame from the cursor, on the row last drawn on', 'Harmonics', group('WTE_HARM', 'WTE_FILL'));
    // Toggles and view steps: scope, range, masks, snap, dB, zoom, then the grid steppers
    const view = group('WTE_TOGGLE', 'WTE_BRUSH');
    view.slice(2, 7).forEach(([name, op]) => opBtn(harm, name, op, 'Harmonic view'));
    view.slice(7, 9).forEach(([name, op]) => btn(harm, name, 'Zoom the harmonics', () => runOp(op), 's2-toggle'));

    const grid = row('s2-wte-grid');
    const step = (name, op, title) => btn(grid, name, title, () => runOp(op), 's2-toggle s2-wte-step');
    step(view[9][0], view[9][1], 'Fewer X grid cells (FREE draws freehand)');
    const gridX = label(grid, 's2-wte-grid-val');
    step(view[10][0], view[10][1], 'More X grid cells: each takes the brush');
    step(view[11][0], view[11][1], 'Coarser Y grid (FREE does not snap)');
    const gridY = label(grid, 's2-wte-grid-val');
    step(view[12][0], view[12][1], 'Finer Y grid: drawn values snap to it');
    const brushes = row();
    group('WTE_BRUSH').forEach(([name, op]) => opBtn(brushes, name, op, 'Brush for each X grid cell'));

    const morph = row();
    label(morph, '').textContent = 'MORPH';
    group('WTE_MORPH', 'WTE_PROCESS').forEach(([name, op]) => opBtn(morph, name, op, 'How the frames between key frames are made'));
    menuBtn(morph, 'PROCESS ▾', 'Process this frame, or every key frame with ALL FRAMES on', 'Process', group('WTE_PROCESS', 'WTE_TOGGLE'));
    opBtn(morph, view[0][0], view[0][1], 'Process every key frame instead of this one');

    const fills = row();
    group('WTE_FILL', 'WTE_FRAME').forEach(([name, op]) => opBtn(fills, name, op, 'Fill the levels of this frame'));
    const done = btn(fills, 'DONE', 'Close the editor', () => {
      ov.remove();
      fftOverlay = null;
      wteRedraw = () => {};
    }, 's2-toggle s2-map-done');
    box.appendChild(status);

    let shown = { items: new Float32Array(0), w: 1, h: 1 };
    const paint = () => {
      const ctx = cv.getContext('2d');
      if (!ctx) return;
      ctx.setTransform(cv.width / shown.w, 0, 0, cv.height / shown.h, 0, 0);
      uiPaintWell(ctx, shown.w, shown.h);
      paintDisplay(ctx, shown.items);
    };
    const paintSoon = pgOncePerFrame(paint);
    function draw() {
      frameLbl.textContent = rustWte.text(WTE_TEXT.FRAME);
      harmLbl.textContent = rustWte.text(WTE_TEXT.HARMONIC);
      gridX.textContent = rustWte.text(WTE_TEXT.GRID_X);
      gridY.textContent = rustWte.text(WTE_TEXT.GRID_Y);
      if (document.activeElement !== count) count.value = String(rustWte.frames());
      for (const [b, op] of toggles) b.classList.toggle('is-active', rustWte.on(op));
      const r = cv.getBoundingClientRect();
      if (r.width < 2 || r.height < 2) return;
      const dpr = window.devicePixelRatio || 1;
      cv.width = r.width * dpr;
      cv.height = r.height * dpr;
      shown = { items: rustWte.view(r.width, r.height), w: r.width, h: r.height };
      paintSoon();
    }
    wteRedraw = (reason) => {
      status.textContent = reason || '';
      draw();
    };
    let down = false;
    let edited = false;
    const send = (e, phase) => {
      const r = cv.getBoundingClientRect();
      const g = rustWte.pointer(phase, e.clientX - r.left, e.clientY - r.top, r.width, r.height, e.timeStamp);
      if (g !== GESTURE.NONE || phase === POINTER.UP) draw();
      return g;
    };
    cv.addEventListener('pointerdown', (e) => {
      down = true;
      cv.setPointerCapture(e.pointerId);
      edited = send(e, POINTER.DOWN) === GESTURE.EDIT;
    });
    cv.addEventListener('pointermove', (e) => {
      if (down && send(e, POINTER.MOVE) === GESTURE.EDIT) edited = true;
    });
    const up = (e) => {
      if (!down) return;
      down = false;
      if (send(e, POINTER.UP) === GESTURE.EDIT) edited = true;
      if (edited) apply();
      edited = false;
    };
    cv.addEventListener('pointerup', up);
    cv.addEventListener('pointercancel', up);
    function runOp(op) {
      if (rustWte.run(op) === GESTURE.EDIT) apply();
      draw();
    }
    ov.appendChild(box);
    document.body.appendChild(ov);
    fftOverlay = ov;
    if (typeof ResizeObserver === 'function') new ResizeObserver(() => draw()).observe(cv);
    draw();
    apply();
    done.focus();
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
  const barsSel = document.createElement('select');
  barsSel.className = 's2-select';
  barsSel.setAttribute('aria-label', 'Bounce length');
  [1, 2, 4, 8, 16].forEach((n) => {
    const o = document.createElement('option');
    o.value = String(n);
    o.textContent = n === 1 ? '1 bar' : `${n} bars`;
    o.selected = n === 4;
    barsSel.appendChild(o);
  });
  const bounceBtn = document.createElement('button');
  bounceBtn.type = 'button';
  bounceBtn.className = 's2-toggle s2-bounce-btn';
  bounceBtn.textContent = 'BOUNCE PATTERN → WAV';
  bounceBtn.title = 'Play the pattern from its start for these bars and record it, with a one-bar tail';
  const midiBtn = document.createElement('button');
  midiBtn.type = 'button';
  midiBtn.className = 's2-toggle s2-midi-btn';
  midiBtn.textContent = 'EXPORT CLIP → MIDI';
  midiBar.appendChild(barsSel);
  midiBar.appendChild(bounceBtn);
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
    c.fillStyle = UI_THEME.well;
    c.fillRect(0, 0, cv.width, cv.height);
    c.strokeStyle = UI_THEME.sig;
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
    const toOsc = (label, title, opts) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 's2-toggle s2-take-to-osc';
      b.textContent = label;
      b.title = title;
      b.addEventListener('click', () => {
        const file = new File([blob], (name.value.trim() || 'take') + '.wav', { type: 'audio/wav' });
        importAndReport(host, [file], { osc: 0, ...opts });
      });
      return b;
    };
    const toSample = toOsc('→ SAMPLE', 'Load this take into OSC A as a sample', { target: ASSET_TARGET.SAMPLE });
    const toTable = toOsc('→ WT', 'Turn this take into a wavetable for OSC A', { target: ASSET_TARGET.WAVETABLE, mode: 0 });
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
    top.appendChild(toSample);
    top.appendChild(toTable);
    top.appendChild(dl);
    top.appendChild(del);
    row.appendChild(top);
    row.appendChild(cv);
    row.appendChild(player);
    takeList.insertBefore(row, takeList.firstChild);
    recStatus.textContent = `${name.value} ready (${fmtTime(sec)}).`;
  }
  let recTimer = null;
  let recPending = false;
  const startRecTimer = () => {
    clearInterval(recTimer);
    recTimer = setInterval(() => {
      recTime.textContent = fmtTime(host.getRecordingSeconds());
    }, 100);
  };
  const stopRecTimer = () => {
    clearInterval(recTimer);
    recTimer = null;
  };
  bounceBtn.addEventListener('click', () => {
    if (recPending || host.isRecording()) return;
    recPending = true;
    recBtn.disabled = true;
    bounceBtn.disabled = true;
    recStatus.textContent = 'Bouncing the pattern in real time…';
    startRecTimer();
    host
      .bounce(Number(barsSel.value), 1)
      .then((take) => {
        if (take) addTake('Bounce', take);
      })
      .catch((err) => {
        recStatus.textContent = 'Could not bounce: ' + (err && err.message ? err.message : err);
      })
      .finally(() => {
        recPending = false;
        stopRecTimer();
        recBtn.disabled = false;
        bounceBtn.disabled = false;
      });
  });
  recBtn.addEventListener('click', () => {
    if (recPending) return;
    if (host.isRecording()) {
      recPending = true;
      stopRecTimer();
      recBtn.classList.remove('is-active');
      recBtn.textContent = '● REC';
      bounceBtn.disabled = true;
      host
        .stopRecording()
        .then((take) => {
          if (take) {
            addTake('Take', take);
            if (take.dropped) recStatus.textContent += ` ${take.dropped} frames were lost.`;
          }
        })
        .catch(() => {
          recStatus.textContent = 'Recording failed.';
        })
        .finally(() => {
          recPending = false;
          bounceBtn.disabled = false;
        });
      return;
    }
    recPending = true;
    recBtn.disabled = true;
    bounceBtn.disabled = true;
    host
      .startRecording()
      .then(() => {
        recBtn.classList.add('is-active');
        recBtn.textContent = '■ STOP';
        recStatus.textContent = 'Recording the synth output…';
        startRecTimer();
      })
      .catch((err) => {
        recStatus.textContent = 'Could not record: ' + (err && err.message ? err.message : err);
      })
      .finally(() => {
        recPending = false;
        recBtn.disabled = false;
        bounceBtn.disabled = host.isRecording();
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
  const viewSlot = document.createElement('div');
  viewSlot.className = 's2-gl-view';
  globalCard.appendChild(viewSlot);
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
  mountParamFader(glVoicing, PARAM_ID.GLIDE_MS, { label: 'PORTA', color: UI_THEME.sig });
  mountParamFader(glVoicing, PARAM_ID.POLY, { label: 'POLY', color: UI_THEME.sig });
  mountParamFader(glVoicing, PARAM_ID.VELO_AMP, { label: 'VELO > AMP', color: UI_THEME.sig });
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
    const step = makeStepper(oscParam(o, 7));
    step.classList.add('s2-unison-counter');
    step.title = 'Unison voices';
    row.appendChild(step);
    const faders = document.createElement('div');
    faders.className = 's2-gl-uni-faders';
    mountParamFader(faders, oscParam(o, 8), { label: 'DETUNE', color: UI_THEME.sig });
    mountParamFader(faders, oscParam(o, 9), { label: 'BLEND', color: UI_THEME.sig });
    mountParamFader(faders, oscParam(o, 10), { label: 'WIDTH', color: UI_THEME.sig });
    row.appendChild(faders);
    glUnison.appendChild(row);
  }

  const glMaster = glPane('MASTER', 'master');
  mountParamFader(glMaster, PARAM_ID.MASTER_GAIN, { label: 'MAIN', color: UI_THEME.sig });
  mountParamFader(glMaster, PARAM_ID.BPM, { label: 'BPM', color: UI_THEME.sig });
  mountParamFader(glMaster, PARAM_ID.FX_MONO_BELOW_HZ, { label: 'MONO <', color: UI_THEME.sig });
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
    el.style.setProperty('--knob-accent', o.color || UI_THEME.sig);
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
        host.resetParam(id);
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

  let scopeTick = -1;
  const drawScope = (telemetry) => {
    if (!uiBox(scopeCanvas).width) return;
    const tick = telemetry ? host.telemetryTicks() : -1;
    if (tick >= 0 && tick === scopeTick) return;
    scopeTick = tick;
    const ctx = scopeCanvas.getContext('2d');
    if (!ctx) return;
    const w = scopeCanvas.width;
    const h = scopeCanvas.height;
    uiPaintWell(ctx, w, h, 'sig');
    ctx.strokeStyle = uiTint(UI_THEME.ink, 0.1);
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
    ctx.strokeStyle = UI_THEME.sig;
    ctx.lineWidth = 1.6;
    uiBloom(ctx, UI_THEME.sig);
    ctx.stroke();
    uiBloomOff(ctx);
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
    drawEnvCanvas(t, true);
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
    if (oscPanelRedraw) oscPanelRedraw();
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
    soundStripEl,
    viewSlot,
    modHooks: { markModDest, registerModKnob, registerModSource: mod.registerSource, trayTab: mod.trayTab },
  };
}
