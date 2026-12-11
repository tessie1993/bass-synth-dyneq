// reference-style FX page: MAIN / BUS 1 / BUS 2 racks, list view, add/remove/reorder/bypass,
// per-module displays, mix and level, rack and module presets.

import {
  FX_MODULE_NAMES,
  FX_SPLIT_NAMES,
  DIST_TYPE_NAMES,
  FILTER_TYPE_NAMES,
  FILTER_TYPE_GROUPS,
  FX_MODULE_PRESET_LIST,
  rustLabels,
  rustIds,
} from './web-audio.js';
import { UI_THEME, uiTint, uiPaintWell, uiBloom, uiBloomOff, uiFade, uiBox } from './ui-theme.js';
import { mountPresetBar } from './ui-preset-sheet.js';
import {
  SC_F,
  scParam,
  SC_MODE_NAMES,
  SC_SHAPE_NAMES,
  SC_DURATION_NAMES,
  SC_AUDIO_SOURCES,
  SC_TARGET_NAMES,
  MOD_SOURCE_NAMES,
} from './web-audio.js';
import { makeCollapsible, mountCardsWhenPhone, knobReadouts } from './ui-shell.js';
import { mountConvImpulse } from './conv-ir.js';

const FXUI_COUNT = 14;
const FXUI_BUS_NAMES = ['MAIN', 'BUS 1', 'BUS 2'];
const FXUI_USER_KEY = 'bass-synth-fx-rack-presets';
const FXUI_USER_MOD_KEY = 'bass-synth-fx-module-presets';
// Sync division labels of the Rust engine (crates/dsp/src/labels.rs), filled before the rack mounts
const FXUI_DIVS = rustLabels('FX_DELAY_DIV');
const FXUI_PRE_DIVS = rustLabels('FX_PRE_DELAY_DIV');
const FXUI_RATE_DIVS = rustLabels('FX_RATE_DIV');
const FXUI_REV_TYPES = rustLabels('FX_REVERB_TYPE');
const FXUI_COMP_MODES = rustLabels('FX_COMP_MODE');
const FXUI_MB_MODES = rustLabels('FX_MULTIBAND_MODE');
const FXUI_CONV_DIVS = rustLabels('FX_CONV_PRE_DELAY_DIV');
// Readout of an FX knob, from the Rust engine (fx_readout)
const fxuiFmt = (host, id) => (v) => host.ruleText('fx_readout', id, v);
// fx_rack_param kinds
// Slot codes from the Rust slot rack (engine_fx_slot_at): module kind plus COPY and BYPASSED bits
const FXUI_SLOT = rustIds('FX_SLOT');
const FXUI_P = { ON: 0, BYPASS: 1, LEVEL: 2, BUS: 3, SPLIT: 4, ORDER: 5 };

// Control rows: ['k', id, label] knob · ['t', id, label] toggle · ['g', id, names, label] segmented ·
// ['m', id, names, label, menu?] menu with < > · ['s', id, names, label] select · ['n', id, min, max, label] stepper ·
// ['h', text] group heading · ['ir', id, label] impulse menu with import (conv-ir.js). Whether a control shows is a
// Rust rule (fx_ctl_shows).
const FXUI_MODULES = [
  {
    name: 'DISTORTION', color: UI_THEME.alert, mix: 273, disp: 'dist',
    ctl: [
      ['m', 271, DIST_TYPE_NAMES, 'MODE'],
      ['g', 2070, ['OFF', 'PRE', 'POST'], 'FILTER'],
      ['k', 2071, 'TYPE'],
      ['k', 2072, 'FREQ'],
      ['k', 2073, 'Q'],
      ['k', 2161, 'KEY TRK'],
      ['k', 272, 'DRIVE'],
      ['k', 274, 'SUB SAFE'],
    ],
  },
  {
    name: 'HYPER / DIMENSION', color: UI_THEME.sigHi, mix: 0,
    ctl: [
      ['h', 'HYPER'],
      ['k', 2076, 'RATE'],
      ['n', 2077, 0, 7, 'UNISON'],
      ['k', 277, 'DETUNE'],
      ['t', 2078, 'RETRIG'],
      ['k', 276, 'MIX'],
      ['h', 'DIMENSION'],
      ['k', 278, 'SIZE'],
      ['k', 279, 'MIX'],
    ],
  },
  {
    name: 'COMPRESSOR · MULTIBAND', color: UI_THEME.sig, mix: 281, disp: 'ott',
    ctl: [
      ['s', 2170, FXUI_MB_MODES, 'MODE'],
      ['k', 2171, 'THRESH'],
      ['k', 2172, 'DOWN'],
      ['k', 2173, 'UP'],
      ['k', 282, 'TIME'],
      ['k', 2080, 'X-LOW'],
      ['k', 2081, 'X-HIGH'],
      ['k', 2082, 'L'],
      ['k', 2083, 'M'],
      ['k', 2084, 'H'],
    ],
  },
  {
    name: 'DELAY', color: UI_THEME.mod, mix: 286, disp: 'delay',
    ctl: [
      ['g', 2086, ['NORMAL', 'PING-PONG', 'TAP>DELAY'], 'MODE'],
      ['t', 2091, 'BPM'],
      ['t', 2087, 'LINK'],
      ['k', 284, 'TIME L'],
      ['s', 2092, FXUI_DIVS, 'TIME L'],
      ['k', 2088, 'L SCALE'],
      ['k', 2090, 'TIME R'],
      ['s', 2093, FXUI_DIVS, 'TIME R'],
      ['k', 2089, 'R SCALE'],
      ['k', 285, 'FEEDBACK'],
      ['k', 2094, 'FREQ'],
      ['k', 2095, 'Q'],
    ],
  },
  {
    name: 'CHORUS', color: UI_THEME.sig, mix: 1443,
    ctl: [
      ['t', 2152, 'BPM'],
      ['k', 1441, 'RATE'],
      ['s', 2153, FXUI_RATE_DIVS, 'RATE'],
      ['k', 2158, 'SWING'],
      ['k', 2098, 'DELAY 1'],
      ['k', 2099, 'DELAY 2'],
      ['k', 1442, 'DEPTH'],
      ['k', 2100, 'FEEDBACK'],
      ['k', 2101, 'LPF'],
    ],
  },
  {
    name: 'FLANGER', color: UI_THEME.sig, mix: 1449,
    ctl: [
      ['t', 2154, 'BPM'],
      ['k', 1446, 'RATE'],
      ['s', 2155, FXUI_RATE_DIVS, 'RATE'],
      ['k', 2159, 'SWING'],
      ['k', 1447, 'DEPTH'], ['k', 1448, 'FEEDBACK'], ['k', 2104, 'PHASE'],
    ],
  },
  {
    name: 'PHASER', color: UI_THEME.modHi, mix: 1454,
    ctl: [
      ['t', 2156, 'BPM'],
      ['k', 1451, 'RATE'],
      ['s', 2157, FXUI_RATE_DIVS, 'RATE'],
      ['k', 2160, 'SWING'],
      ['n', 2106, 2, 12, 'POLES'],
      ['k', 1452, 'DEPTH'],
      ['k', 2107, 'FREQ'],
      ['k', 1453, 'FEEDBACK'],
      ['k', 2108, 'PHASE'],
    ],
  },
  {
    name: 'REVERB', color: UI_THEME.mod, mix: 1459,
    ctl: [
      ['s', 2113, FXUI_REV_TYPES, 'TYPE'],
      ['k', 2114, 'DECAY'],
      ['k', 2110, 'LO CUT'],
      ['k', 2111, 'HI CUT'],
      ['k', 1456, 'SIZE'],
      ['t', 2150, 'BPM'],
      ['k', 2112, 'PRE-DLY'],
      ['s', 2151, FXUI_PRE_DIVS, 'PRE-DLY'],
      ['k', 1457, 'DAMP'],
      ['k', 1458, 'WIDTH'],
    ],
  },
  {
    name: 'COMPRESSOR', color: UI_THEME.sig, mix: 2062, disp: 'comp',
    ctl: [
      ['s', 2167, FXUI_COMP_MODES, 'MODE'],
      ['k', 1461, 'THRESH'],
      ['k', 1462, 'RATIO'],
      ['k', 2168, 'KNEE'],
      ['k', 1463, 'ATTACK'],
      ['k', 1464, 'RELEASE'],
      ['k', 1465, 'GAIN'],
      ['t', 2163, 'COMP MIX'],
    ],
  },
  {
    name: 'EQUALIZER', color: UI_THEME.sigHi, mix: 0, disp: 'eq',
    ctl: [
      ['g', 2116, ['SHELF', 'PEAK', 'HP'], 'LOW'],
      ['k', 1472, 'FREQ'],
      ['k', 2117, 'Q'],
      ['k', 1471, 'GAIN'],
      ['h', 'MID'],
      ['k', 1474, 'FREQ'],
      ['k', 1475, 'Q'],
      ['k', 1473, 'GAIN'],
      ['g', 2118, ['SHELF', 'PEAK', 'LP'], 'HIGH'],
      ['k', 1477, 'FREQ'],
      ['k', 2119, 'Q'],
      ['k', 1476, 'GAIN'],
    ],
  },
  {
    name: 'BODE', color: UI_THEME.alert, mix: 1483,
    ctl: [['k', 1481, 'SHIFT'], ['k', 1482, 'FEED']],
  },
  {
    name: 'FILTER', color: UI_THEME.sig, mix: 2132, disp: 'filter',
    ctl: [
      ['m', 2126, FILTER_TYPE_NAMES, 'TYPE', { groups: FILTER_TYPE_GROUPS }],
      ['k', 2127, 'CUTOFF'],
      ['k', 2128, 'RES'],
      ['k', 2129, 'DRIVE'],
      ['k', 2130, 'VAR'],
      ['k', 2162, 'KEY TRK'],
    ],
  },
  {
    name: 'UTILITY', color: UI_THEME.ink3, mix: 2144,
    ctl: [
      ['t', 2136, 'INV L'],
      ['t', 2137, 'INV R'],
      ['k', 2138, 'LPF'],
      ['k', 2139, 'HPF'],
      ['t', 2140, 'MONO BASS'],
      ['k', 2141, 'FREQ'],
      ['k', 2142, 'WIDTH'],
      ['k', 2143, 'PAN'],
    ],
  },
  {
    name: 'CONVOLVE', color: UI_THEME.modHi, mix: 2188, noSc: true,
    ctl: [
      ['ir', 2177, 'IMPULSE'],
      ['k', 2178, 'SIZE'],
      ['k', 2179, 'TONE'],
      ['t', 2180, 'ϕ MIN'],
      ['t', 2182, 'BPM'],
      ['k', 2181, 'PRE-DLY'],
      ['s', 2183, FXUI_CONV_DIVS, 'PRE-DLY'],
      ['k', 2184, 'ATTACK'],
      ['k', 2185, 'DECAY'],
      ['k', 2186, 'DAMP'],
      ['k', 2187, 'IR GAIN'],
    ],
  },
];

function fxuiLoadStore(key) {
  try {
    const v = JSON.parse(window.localStorage.getItem(key) || '[]');
    return Array.isArray(v) ? v : [];
  } catch (_) {
    return [];
  }
}

function fxuiSaveStore(key, list) {
  try {
    window.localStorage.setItem(key, JSON.stringify(list));
    return true;
  } catch (_) {
    return false;
  }
}

// --- display ---
// Draw lists come from the Rust fx_view laws (crates/dsp/src/fx_view.rs); this file only paints them.

const FXUI_OP = rustIds('FX_DRAW');
const FXUI_STYLE = rustIds('FX_STYLE');
const FXUI_DISP = rustIds('FX_DISP');
const FXUI_SC_PART = rustIds('FX_SC_PART');

// Paint of each FX_STYLE for a module drawn in `color`
function fxuiPaints(color) {
  const by = {
    GRID: { stroke: uiTint(UI_THEME.ink, 0.06), width: 1 },
    AXIS: { stroke: uiTint(UI_THEME.ink, 0.1), width: 1 },
    TRACE: { stroke: color, width: UI_THEME.trace, bloom: color },
    TRACE_ALT: { stroke: UI_THEME.alertHi, width: UI_THEME.trace, bloom: UI_THEME.alertHi },
    FADE: { fade: color },
    FADE_ALT: { fade: UI_THEME.alertHi },
    WELL: { fill: UI_THEME.well },
    GR: { fill: UI_THEME.mod },
    BAND: { fill: color, alpha: 0.18 },
    BAND_EDGE: { fill: color },
    ACT_UP: { fill: UI_THEME.sig },
    ACT_DOWN: { fill: UI_THEME.mod },
    SC_TRACE: { stroke: color, width: 1.5 },
    SC_MARK: { fill: UI_THEME.ink },
    SC_MARK_HOT: { fill: UI_THEME.modGlint },
    SC_KEY: { fill: uiTint(UI_THEME.ink, 0.6) },
  };
  const out = [];
  Object.entries(FXUI_STYLE).forEach(([name, code]) => {
    out[code] = by[name];
  });
  return out;
}

// Paints FX_DRAW records as they come
function fxuiPaint(g, list, paints) {
  for (let i = 0; i < list.length; i += FXUI_OP.RECORD) {
    const [op, style, a, b, c, d] = list.subarray(i, i + FXUI_OP.RECORD);
    const p = paints[style];
    if (op === FXUI_OP.BEGIN) g.beginPath();
    else if (op === FXUI_OP.MOVE) g.moveTo(a, b);
    else if (op === FXUI_OP.LINE) g.lineTo(a, b);
    else if (op === FXUI_OP.STROKE) {
      g.strokeStyle = p.stroke;
      g.lineWidth = p.width;
      if (p.bloom) uiBloom(g, p.bloom);
      g.stroke();
      if (p.bloom) uiBloomOff(g);
    } else if (op === FXUI_OP.FILL) {
      g.closePath();
      g.fillStyle = uiFade(g, p.fade, 0.22, a, b);
      g.fill();
    } else if (op === FXUI_OP.RECT) {
      g.globalAlpha = p.alpha || 1;
      g.fillStyle = p.fill;
      g.fillRect(a, b, c, d);
      g.globalAlpha = 1;
    }
  }
}

// ctx: { host, registerSync, mountParamKnob, makeSelect, makeToggle, makeStepper, openEq }
export function mountFxRack(parent, ctx) {
  const { host, registerSync, mountParamKnob, makeSelect, makeToggle, makeStepper } = ctx;
  const markModDest = ctx.markModDest || ((e) => e);
  const get = (id) => host.getParam(id);
  const rackParams = (kind) => Array.from({ length: FXUI_COUNT }, (_, m) => host.rule('fx_rack_param', kind, m));
  const onIds = rackParams(FXUI_P.ON);
  const bypassIds = rackParams(FXUI_P.BYPASS);
  const levelIds = rackParams(FXUI_P.LEVEL);
  const busIds = rackParams(FXUI_P.BUS);
  const splitIds = rackParams(FXUI_P.SPLIT);
  const orderIds = rackParams(FXUI_P.ORDER);
  const el = (tag, cls, text) => {
    const n = document.createElement(tag);
    if (cls) n.className = cls;
    if (text != null) n.textContent = text;
    return n;
  };
  const btn = (cls, text, label) => {
    const b = el('button', cls, text);
    b.type = 'button';
    if (label) {
      b.setAttribute('aria-label', label);
      b.title = label;
    }
    return b;
  };

  const card = el('section', 's2-panel s2-fxr');
  card.dataset.section = 'fx';
  const body = el('div', 's2-fxr-body');
  card.appendChild(body);

  // --- side: bus tabs, preset bar, list view ---
  const side = el('div', 's2-fxr-side');
  const tabs = el('div', 's2-fxr-tabs');
  tabs.setAttribute('role', 'tablist');
  const tabBtns = [];
  let curBus = 0;
  for (let b = 0; b < 3; b++) {
    const t = btn('s2-fxr-tab', '', `${FXUI_BUS_NAMES[b]} rack`);
    t.setAttribute('role', 'tab');
    t.appendChild(el('span', 's2-fxr-tab-name', FXUI_BUS_NAMES[b]));
    t.appendChild(el('span', 's2-fxr-tab-n'));
    t.addEventListener('click', () => {
      curBus = b;
      syncRack(true);
    });
    tabs.appendChild(t);
    tabBtns.push(t);
  }
  side.appendChild(tabs);

  const bar = el('div', 's2-fxr-bar');
  const addBtn = btn('s2-toggle s2-fxr-add', '+ FX', 'Add FX module');
  const presetSel = el('select', 's2-select s2-fxr-preset');
  presetSel.setAttribute('aria-label', 'FX rack preset');
  const saveBtn = btn('s2-toggle s2-fxr-save', 'SAVE', 'Save FX rack preset');
  const rackMenuBtn = btn('s2-toggle s2-fxr-more', '⋯', 'FX rack menu');
  bar.appendChild(addBtn);
  bar.appendChild(presetSel);
  bar.appendChild(saveBtn);
  bar.appendChild(rackMenuBtn);
  const bypAll = btn('s2-toggle s2-fxr-bypall', 'BYP ALL', 'Bypass every module of this rack');
  bypAll.addEventListener('click', () => host.fxBusOp(0, curBus));
  bar.appendChild(bypAll);
  side.appendChild(bar);
  const factoryBar = mountPresetBar(side, {
    label: 'FACTORY RACKS',
    title: 'FX RACK PRESETS',
    list: () => host.listFactoryPresets(0),
    apply: (i) => {
      applying = true;
      host.applyFactoryPreset(0, i, curBus).finally(() => {
        applying = false;
        presetSel.value = 'custom';
        syncRack(true);
      });
    },
  });
  factoryBar.el.classList.add('s2-fxr-factory');

  const list = el('div', 's2-fxr-list');
  list.setAttribute('role', 'list');
  const dropLine = el('div', 's2-fxr-drop');
  dropLine.hidden = true;
  list.appendChild(dropLine);
  const listEmpty = el('div', 's2-fxr-list-empty', 'No modules');
  list.appendChild(listEmpty);
  side.appendChild(list);

  const busCtl = el('div', 's2-fxr-busctl');
  const busCtlKnobs = [el('div', 's2-fxr-busknobs'), el('div', 's2-fxr-busknobs')];
  for (let b = 0; b < 2; b++) {
    mountParamKnob(busCtlKnobs[b], 2058 + b * 2, { label: 'SEND', size: 46, color: UI_THEME.sig });
    mountParamKnob(busCtlKnobs[b], 2059 + b * 2, { label: 'LEVEL', size: 46, color: UI_THEME.ink3 });
    busCtl.appendChild(busCtlKnobs[b]);
  }
  busCtl.appendChild(el('div', 's2-fxr-hint', 'SEND feeds this bus from the synth mix. The bus runs beside MAIN and is summed at the output.'));
  side.appendChild(busCtl);
  body.appendChild(side);

  // --- rack ---
  const rack = el('div', 's2-fxr-rack');
  const rackEmpty = el('div', 's2-fxr-empty');
  rackEmpty.appendChild(el('div', '', 'Empty rack'));
  const rackEmptyAdd = btn('s2-toggle s2-fxr-add', '+ ADD FX MODULE', 'Add FX module');
  rackEmpty.appendChild(rackEmptyAdd);
  rack.appendChild(rackEmpty);
  body.appendChild(rack);

  // --- foot: fixed output stage + scope ---
  const foot = el('div', 's2-fxr-foot');
  foot.appendChild(el('div', 's2-fxr-foot-title', 'OUTPUT'));
  const footKnobs = el('div', 's2-fxr-busknobs');
  mountParamKnob(footKnobs, 287, { label: 'MONO <', size: 46, color: UI_THEME.sig, format: fxuiFmt(host, 287) });
  mountParamKnob(footKnobs, 1431, { label: 'BAND X', size: 46, color: UI_THEME.sig });
  foot.appendChild(footKnobs);
  const eqBtn = btn('s2-toggle is-cyan s2-fxr-eq', 'DYNAMIC EQ →', 'Open Dynamic EQ editor');
  eqBtn.addEventListener('click', () => ctx.openEq && ctx.openEq());
  foot.appendChild(eqBtn);
  const scopeCanvas = el('canvas', 's2-scope-canvas');
  scopeCanvas.width = 220;
  scopeCanvas.height = 42;
  foot.appendChild(scopeCanvas);
  body.appendChild(foot);
  parent.appendChild(card);

  // --- state helpers ---
  const inRack = (m) => get(onIds[m]) >= 0.5;
  const busOf = (m) => host.rule('fx_bus_of', get(busIds[m]));
  // Modules of `bus` in processing order, from the Rust engine (engine_fx_rack_at)
  const visibleModules = () => host.fxRackModules(curBus);
  // Slots of the shown bus (primaries and copies) as Rust codes, in processing order
  const slotCodes = () => host.fxSlots(curBus);
  const slotKind = (c) => c & FXUI_SLOT.KIND;
  const slotIsCopy = (c) => (c & FXUI_SLOT.COPY) !== 0;
  const slotOf = (m) => slotCodes().findIndex((c) => !slotIsCopy(c) && slotKind(c) === m);
  const slotOp = (name, a, b) => host.fxSlotOp(name, curBus, a, b).then(() => syncRack(false));

  let applying = false;
  function markCustom() {
    if (!applying && presetSel.value !== 'custom') presetSel.value = 'custom';
  }

  // --- popup menu ---
  let menu = null;
  function closeMenu() {
    if (menu) {
      menu.remove();
      menu = null;
    }
  }
  document.addEventListener('pointerdown', (e) => {
    if (menu && !menu.contains(e.target)) closeMenu();
  }, true);
  function openMenu(anchor, title, build) {
    closeMenu();
    const m = el('div', 's2-knob-menu s2-fxr-menu');
    m.appendChild(el('div', 's2-knob-menu-title', title));
    const item = (label, fn, opts) => {
      const b = btn('s2-toggle s2-menu-item' + (opts && opts.active ? ' is-active' : ''), label);
      if (opts && opts.color) b.style.borderLeft = `3px solid ${opts.color}`;
      b.disabled = !!(opts && opts.disabled);
      b.addEventListener('click', () => {
        closeMenu();
        fn();
      });
      m.appendChild(b);
      return b;
    };
    const head = (text) => m.appendChild(el('div', 's2-fxr-menu-head', text));
    build(item, head, m);
    document.body.appendChild(m);
    const r = anchor.getBoundingClientRect();
    const mw = m.offsetWidth;
    const mh = m.offsetHeight;
    m.style.left = host.rule('fx_menu_place', 0, r.left, r.right, mw, window.innerWidth) + 'px';
    m.style.top = host.rule('fx_menu_place', 1, r.top, r.bottom, mh, window.innerHeight) + 'px';
    menu = m;
  }

  // --- rack operations (engine_fx_rack_op on the Rust engine) ---
  function addModule(m) {
    slotOp('add', m);
    const box = boxes[m];
    if (box && box.scrollIntoView) box.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
  }
  function removeModule(m) {
    host.fxRackOp('remove', m);
  }
  function initModule(m) {
    host.fxRackOp('initModule', m);
  }
  function moveModule(m, dir) {
    slotOp('step', slotOf(m), dir > 0 ? 1 : 0);
  }
  function openAddMenu(anchor) {
    openMenu(anchor, `Add to ${FXUI_BUS_NAMES[curBus]}`, (item) => {
      for (let m = 0; m < FXUI_COUNT; m++) {
        const here = inRack(m);
        const label = FXUI_MODULES[m].name + (here ? `  (${FXUI_BUS_NAMES[busOf(m)]})` : '');
        item(label, () => addModule(m), { color: FXUI_MODULES[m].color, disabled: !host.fxSlotCanAdd(m) });
      }
    });
  }
  addBtn.addEventListener('click', () => openAddMenu(addBtn));
  rackEmptyAdd.addEventListener('click', () => openAddMenu(rackEmptyAdd));

  // --- presets ---
  const rackIds = host.ruleIds('fx_rack_ids');
  function snapshotRack() {
    const v = {};
    for (let i = 0; i < rackIds.length; i++) v[rackIds[i]] = get(rackIds[i]);
    return v;
  }
  function applyValues(values) {
    // The Rust engine's answer to the init arrives after these writes; `applying` covers it
    applying = true;
    const done = host.fxRackOp('init');
    Object.keys(values).forEach((id) => {
      if (rackIds.includes(Number(id))) host.setParam(Number(id), values[id], false);
    });
    done.finally(() => {
      applying = false;
      syncRack(true);
    });
  }
  function initRack() {
    applying = true;
    host.fxRackOp('init').finally(() => {
      applying = false;
      curBus = 0;
      syncRack(true);
    });
  }
  function fillPresetSelect(selected) {
    presetSel.innerHTML = '';
    const opt = (value, text, parentEl) => {
      const o = el('option', '', text);
      o.value = value;
      (parentEl || presetSel).appendChild(o);
    };
    opt('custom', 'Custom');
    opt('init', 'Init');
    const user = fxuiLoadStore(FXUI_USER_KEY);
    if (user.length) {
      const ug = el('optgroup');
      ug.label = 'User';
      for (let i = 0; i < user.length; i++) opt('u' + i, user[i].name, ug);
      presetSel.appendChild(ug);
    }
    presetSel.value = selected || 'custom';
  }
  presetSel.addEventListener('change', () => {
    const v = presetSel.value;
    factoryBar.clear();
    if (v === 'init') initRack();
    else if (v[0] === 'u') {
      const u = fxuiLoadStore(FXUI_USER_KEY)[Number(v.slice(1))];
      if (u) applyValues(u.values);
    }
    presetSel.value = v;
  });
  function saveRackPreset() {
    const name = (window.prompt('FX rack preset name', 'My FX Rack') || '').trim();
    if (!name) return;
    const user = fxuiLoadStore(FXUI_USER_KEY).filter((u) => u.name !== name);
    user.push({ name, values: snapshotRack() });
    user.sort((a, b) => a.name.localeCompare(b.name));
    if (!fxuiSaveStore(FXUI_USER_KEY, user)) return;
    fillPresetSelect('u' + user.findIndex((u) => u.name === name));
  }
  saveBtn.addEventListener('click', saveRackPreset);
  let busClipboard = null;
  rackMenuBtn.addEventListener('click', () => {
    openMenu(rackMenuBtn, `${FXUI_BUS_NAMES[curBus]} rack`, (item, head) => {
      const vis = visibleModules();
      item('Save FX Rack Preset', saveRackPreset);
      item('Bypass All On / Off', () => host.fxBusOp(0, curBus), { disabled: !vis.length });
      item('Cut FX Bus', () => {
        busClipboard = vis.slice();
      }, { disabled: !vis.length });
      item(`Paste FX Bus${busClipboard ? ` (${busClipboard.length})` : ''}`, () => {
        host.pushUndo();
        busClipboard.forEach((m) => host.setParam(busIds[m], curBus, false));
        busClipboard = null;
        syncRack(false);
      }, { disabled: !busClipboard });
      item('Clear FX Bus', () => host.fxBusOp(1, curBus), { disabled: !vis.length });
      const user = fxuiLoadStore(FXUI_USER_KEY);
      if (user.length) head('Delete user preset');
      user.forEach((u, i) => item('× ' + u.name, () => {
        const next = fxuiLoadStore(FXUI_USER_KEY);
        next.splice(i, 1);
        fxuiSaveStore(FXUI_USER_KEY, next);
        fillPresetSelect('custom');
      }));
    });
  });
  fillPresetSelect('custom');

  function openModuleMenu(m, anchor) {
    const d = FXUI_MODULES[m];
    openMenu(anchor, d.name, (item, head, root) => {
      const apply = (vals) => {
        host.pushUndo();
        Object.keys(vals).forEach((id) => host.setParam(Number(id), vals[id], false));
      };
      const factory = FX_MODULE_PRESET_LIST.filter((p) => p.module === m);
      if (factory.length) head('Factory');
      factory.forEach((p) => item(p.name, () => host.fxRackOp('modulePreset', p.index)));
      const user = fxuiLoadStore(FXUI_USER_MOD_KEY).filter((u) => u.module === m);
      if (user.length) head('User');
      user.forEach((u) => item(u.name, () => apply(u.values)));
      head('Module');
      item('Save FX Preset', () => {
        const name = (window.prompt(`${d.name} preset name`, 'My ' + FX_MODULE_NAMES[m]) || '').trim();
        if (!name) return;
        const all = fxuiLoadStore(FXUI_USER_MOD_KEY).filter((u) => !(u.module === m && u.name === name));
        const values = {};
        host.ruleIds('fx_module_ids', m).forEach((id) => {
          values[id] = get(id);
        });
        all.push({ module: m, name, values });
        fxuiSaveStore(FXUI_USER_MOD_KEY, all);
      });
      item('Init Module', () => initModule(m));
      item('Duplicate FX Module', () => slotOp('duplicate', slotOf(m)), { disabled: !host.fxSlotCanAdd(m) });
      head('Move to rack');
      const row = el('div', 's2-fxr-seg');
      for (let b = 0; b < 3; b++) {
        const t = btn('s2-toggle' + (busOf(m) === b ? ' is-active' : ''), FXUI_BUS_NAMES[b]);
        t.addEventListener('click', () => {
          closeMenu();
          host.setParam(busIds[m], b, true);
        });
        row.appendChild(t);
      }
      root.appendChild(row);
      head('Process band (crossover: BAND X)');
      const band = makeSelect(splitIds[m], FX_SPLIT_NAMES, 's2-fxr-band');
      band.setAttribute('aria-label', `${FX_MODULE_NAMES[m]} splitter`);
      root.appendChild(band);
      item('Remove FX Module', () => removeModule(m));
    });
  }

  // --- module strips ---
  const boxes = [];
  const rows = [];
  const folds = [];
  const redraws = [];
  const scDraws = [];
  let dirty = new Set();
  let rafId = 0;
  function scheduleDraw(m) {
    dirty.add(m);
    if (rafId) return;
    rafId = requestAnimationFrame(() => {
      rafId = 0;
      const d = dirty;
      dirty = new Set();
      d.forEach((k) => redraws[k] && redraws[k](null));
    });
  }

  function bypassButton(m, cls) {
    const b = btn('s2-fxr-byp ' + cls, '', `Bypass ${FX_MODULE_NAMES[m]}`);
    b.addEventListener('click', (e) => {
      e.stopPropagation();
      host.pushUndo();
      host.toggleParam(bypassIds[m], e.timeStamp);
    });
    return markModDest(b, bypassIds[m]);
  }

  function buildControl(m, c, grid) {
    const d = FXUI_MODULES[m];
    const kind = c[0];
    let node = null;
    if (kind === 'h') {
      node = el('div', 's2-fxr-group', c[1]);
    } else if (kind === 'k') {
      const k = mountParamKnob(grid, c[1], { label: c[2], size: 46, color: d.color, format: fxuiFmt(host, c[1]) });
      node = k.el;
    } else if (kind === 't') {
      node = el('div', 's2-fxr-cell');
      const t = makeToggle(c[1], c[2], '');
      t.classList.add('s2-fxr-tog');
      node.appendChild(t);
    } else if (kind === 'n') {
      node = el('div', 's2-fxr-cell');
      node.appendChild(el('div', 'knob-label', c[4]));
      const st = makeStepper(c[1], c[2], c[3]);
      st.classList.add('s2-fxr-step');
      node.appendChild(st);
    } else if (kind === 's') {
      node = el('div', 's2-fxr-cell');
      node.appendChild(el('div', 'knob-label', c[3]));
      const s = makeSelect(c[1], c[2], 's2-fxr-sel');
      s.setAttribute('aria-label', `${FX_MODULE_NAMES[m]} ${c[3]}`);
      node.appendChild(s);
    } else if (kind === 'g') {
      node = el('div', 's2-fxr-wide');
      node.appendChild(el('div', 'knob-label', c[3]));
      const seg = el('div', 's2-fxr-seg');
      const bs = c[2].map((name, i) => {
        const b = btn('s2-toggle', name, `${FX_MODULE_NAMES[m]} ${c[3]} ${name}`);
        b.addEventListener('click', (e) => {
          host.pushUndo();
          host.pickParam(c[1], i, e.timeStamp);
        });
        seg.appendChild(b);
        return b;
      });
      const sync = () => {
        const v = host.rule('fx_entry', c[1], get(c[1]));
        bs.forEach((b, i) => {
          b.classList.toggle('is-active', i === v);
          b.setAttribute('aria-pressed', i === v ? 'true' : 'false');
        });
      };
      registerSync(c[1], sync);
      sync();
      node.appendChild(markModDest(seg, c[1]));
    } else if (kind === 'ir') {
      node = mountConvImpulse(ctx, c[2], d.color);
    } else if (kind === 'm') {
      node = el('div', 's2-fxr-wide s2-fxr-mode');
      node.appendChild(el('div', 'knob-label', c[3]));
      const line = el('div', 's2-fxr-modeline');
      // c[4]: { groups } lists the menu in groups
      const step = (dir) => {
        host.pushUndo();
        host.pickParam(c[1], host.rule('fx_menu_step', c[1], get(c[1]), dir));
      };
      const prev = btn('s2-step-btn', '◀', `Previous ${FX_MODULE_NAMES[m]} ${c[3].toLowerCase()}`);
      prev.addEventListener('click', () => step(-1));
      const next = btn('s2-step-btn', '▶', `Next ${FX_MODULE_NAMES[m]} ${c[3].toLowerCase()}`);
      next.addEventListener('click', () => step(1));
      const s = makeSelect(c[1], c[2], 's2-fxr-sel', c[4] ? c[4].groups : null);
      s.setAttribute('aria-label', `${FX_MODULE_NAMES[m]} ${c[3].toLowerCase()}`);
      line.appendChild(prev);
      line.appendChild(s);
      line.appendChild(next);
      node.appendChild(line);
    }
    if (node && node.parentNode !== grid) grid.appendChild(node);
    return node;
  }

  for (let m = 0; m < FXUI_COUNT; m++) {
    const d = FXUI_MODULES[m];
    const box = el('div', 's2-fx-mod');
    box.dataset.fx = String(m);
    box.style.setProperty('--fx-color', d.color);
    box.hidden = true;

    const head = el('div', 's2-fx-mod-head');
    head.appendChild(bypassButton(m, 'is-head'));
    head.appendChild(el('span', 's2-fxr-name', d.name));
    const tools = el('div', 's2-fx-tools');
    const up = btn('s2-step-btn', '▲', `Move ${FX_MODULE_NAMES[m]} earlier`);
    up.addEventListener('click', () => moveModule(m, -1));
    const down = btn('s2-step-btn', '▼', `Move ${FX_MODULE_NAMES[m]} later`);
    down.addEventListener('click', () => moveModule(m, 1));
    const more = btn('s2-step-btn s2-fxr-modmenu', '⋯', `${FX_MODULE_NAMES[m]} menu`);
    more.addEventListener('click', () => openModuleMenu(m, more));
    tools.appendChild(up);
    tools.appendChild(down);
    tools.appendChild(more);
    head.appendChild(tools);
    box.appendChild(head);

    const mbody = el('div', 's2-fxr-modbody');
    let canvas = null;
    if (d.disp) {
      canvas = el('canvas', 's2-fxr-disp');
      canvas.setAttribute('aria-hidden', 'true');
      mbody.appendChild(canvas);
    }
    const grid = el('div', 's2-fxr-ctl');
    const visFns = [];
    d.ctl.forEach((c) => {
      const node = buildControl(m, c, grid);
      const deps = c[0] === 'h' ? [] : host.ruleIds('fx_ctl_deps', c[1]);
      if (deps.length) visFns.push([node, c[1], deps]);
    });
    mbody.appendChild(grid);
    const out = el('div', 's2-fxr-out');
    if (d.mix) mountParamKnob(out, d.mix, { label: 'MIX', size: 46, color: UI_THEME.ink2 });
    mountParamKnob(out, levelIds[m], { label: 'LEVEL', size: 46, color: UI_THEME.ink3 });
    mbody.appendChild(out);
    box.appendChild(mbody);
    // CONVOLVE has no sidechain (the Rust engine's sidechain units cover the first thirteen modules)
    scDraws[m] = d.noSc ? null : fxuiMountSc(ctx, m, d.color, box, head, mbody, el, btn);
    rack.appendChild(box);
    boxes.push(box);

    const syncVis = () => {
      visFns.forEach(([node, id, deps]) => {
        node.hidden = !host.rule('fx_ctl_shows', id, get(deps[0]), deps.length > 1 ? get(deps[1]) : 0);
      });
    };
    const paints = fxuiPaints(d.color);
    redraws[m] = (tel) => {
      if (!canvas || box.hidden || !uiBox(canvas).clientWidth) return;
      const dpr = Math.min(2, window.devicePixelRatio || 1);
      const w = uiBox(canvas).clientWidth;
      const h = uiBox(canvas).clientHeight;
      if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
        canvas.width = Math.round(w * dpr);
        canvas.height = Math.round(h * dpr);
      }
      const g = canvas.getContext('2d');
      if (!g) return;
      g.setTransform(dpr, 0, 0, dpr, 0, 0);
      uiPaintWell(g, w, h, 'sig');
      fxuiPaint(g, host.fxView(FXUI_DISP[d.disp], w, h, tel || host.getTelemetry()), paints);
    };
    const ids = host.ruleIds('fx_module_ids', m);
    for (let i = 0; i < ids.length; i++) {
      registerSync(ids[i], () => {
        syncVis();
        scheduleDraw(m);
        markCustom();
      });
    }
    syncVis();

    // list row
    const row = el('div', 's2-fxr-li');
    row.setAttribute('role', 'listitem');
    row.style.setProperty('--fx-color', d.color);
    row.hidden = true;
    const grip = el('span', 's2-fxr-grip', '≡');
    grip.title = 'Drag to reorder';
    row.appendChild(grip);
    const nameBtn = btn('s2-fxr-li-name', d.name, `Show ${d.name}`);
    nameBtn.addEventListener('click', () => {
      if (folds[m]) folds[m].open();
      box.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
      boxes.forEach((b) => b.classList.toggle('is-focus', b === box));
    });
    row.appendChild(nameBtn);
    row.appendChild(bypassButton(m, 'is-list'));
    const rm = btn('s2-fxr-rm', '×', `Remove ${FX_MODULE_NAMES[m]}`);
    rm.addEventListener('click', () => removeModule(m));
    row.appendChild(rm);
    bindListDrag(grip, row);
    list.appendChild(row);
    rows.push(row);

    const syncBypass = () => {
      const off = get(bypassIds[m]) >= 0.5;
      box.classList.toggle('is-bypassed', off);
      row.classList.toggle('is-bypassed', off);
      box.querySelectorAll('.s2-fxr-byp').forEach((b) => b.setAttribute('aria-pressed', off ? 'true' : 'false'));
      row.querySelectorAll('.s2-fxr-byp').forEach((b) => b.setAttribute('aria-pressed', off ? 'true' : 'false'));
    };
    registerSync(bypassIds[m], () => {
      syncBypass();
      markCustom();
    });
    syncBypass();
    registerSync(onIds[m], () => {
      syncRack(false);
      markCustom();
    });
    registerSync(busIds[m], () => {
      syncRack(false);
      markCustom();
    });
  }
  for (let i = 0; i < FXUI_COUNT; i++) registerSync(orderIds[i], () => syncRack(false));

  // Phone: each module folds to its header; the first module of the shown chain starts open
  mountCardsWhenPhone(() => {
    const first = visibleModules()[0];
    boxes.forEach((box, m) => {
      const head = box.querySelector(':scope > .s2-fx-mod-head');
      const mbody = box.querySelector(':scope > .s2-fxr-modbody');
      if (!head || !mbody || box.classList.contains('is-collapsible')) return;
      box.classList.add('card-flat');
      folds[m] = makeCollapsible(box, head, mbody, {
        id: `fx-${m}`,
        title: FX_MODULE_NAMES[m],
        defaultOpen: m === first,
        summary: () =>
          [get(bypassIds[m]) >= 0.5 ? 'BYPASSED' : 'ON']
            .concat(knobReadouts(mbody.querySelector('.s2-fxr-ctl'), null, 2), knobReadouts(mbody.querySelector('.s2-fxr-out'), ['MIX']))
            .join(' · '),
      });
      box.addEventListener('card-toggle', (e) => {
        if (e.target === box && e.detail && e.detail.open) scheduleDraw(m);
      });
    });
  });
  for (let b = 0; b < 3; b++) registerSync(2164 + b, () => syncRackNow());

  function bindListDrag(grip, row) {
    let drag = null;
    const slotAt = (e) => {
      const vis = slotRows;
      const horiz = getComputedStyle(list).flexDirection === 'row';
      const p = horiz ? e.clientX : e.clientY;
      let idx = 0;
      let edge = 0;
      for (let i = 0; i < vis.length; i++) {
        const r = vis[i];
        const b = r.getBoundingClientRect();
        const mid = horiz ? (b.left + b.right) / 2 : (b.top + b.bottom) / 2;
        const sameLine = horiz ? e.clientY >= b.top - 4 && e.clientY <= b.bottom + 4 : true;
        if (p > mid && (sameLine || e.clientY > b.bottom)) {
          idx = i + 1;
          edge = horiz ? r.offsetLeft + r.offsetWidth : r.offsetTop + r.offsetHeight;
        } else if (i === 0) {
          edge = horiz ? r.offsetLeft : r.offsetTop;
        }
      }
      const ref = vis[Math.min(idx, vis.length - 1)];
      return { idx, edge, horiz, top: ref ? ref.offsetTop : 0, height: ref ? ref.offsetHeight : 0 };
    };
    grip.addEventListener('pointerdown', (e) => {
      e.preventDefault();
      drag = { idx: -1 };
      try {
        grip.setPointerCapture(e.pointerId);
      } catch (_) {}
      row.classList.add('is-dragging');
    });
    grip.addEventListener('pointermove', (e) => {
      if (!drag) return;
      const s = slotAt(e);
      drag.idx = s.idx;
      dropLine.hidden = false;
      dropLine.classList.toggle('is-h', s.horiz);
      if (s.horiz) {
        dropLine.style.left = `${s.edge - 1}px`;
        dropLine.style.top = `${s.top}px`;
        dropLine.style.height = `${s.height}px`;
      } else {
        dropLine.style.left = '';
        dropLine.style.height = '';
        dropLine.style.top = `${s.edge - 1}px`;
      }
    });
    const end = (commit) => {
      if (!drag) return;
      const idx = drag.idx;
      drag = null;
      row.classList.remove('is-dragging');
      dropLine.hidden = true;
      if (!commit || idx < 0) return;
      const from = slotRows.indexOf(row);
      const to = idx > from ? idx - 1 : idx;
      if (from < 0 || to === from) return;
      slotOp('move', from, to);
    };
    grip.addEventListener('pointerup', () => end(true));
    grip.addEventListener('pointercancel', () => end(false));
  }

  // --- copies: a list row and a rack strip per copy slot, rebuilt from the Rust slot list ---
  let slotRows = [];
  let copyEls = [];
  function copyName(c) {
    return `${FXUI_MODULES[slotKind(c)].name} COPY`;
  }
  function copyBypass(i, c, cls) {
    const b = btn('s2-fxr-byp ' + cls, '', `Bypass ${copyName(c)}`);
    b.setAttribute('aria-pressed', c & FXUI_SLOT.BYPASSED ? 'true' : 'false');
    b.addEventListener('click', (e) => {
      e.stopPropagation();
      slotOp('bypass', i);
    });
    return b;
  }
  function openCopyMenu(i, c, anchor) {
    openMenu(anchor, copyName(c), (item, head, root) => {
      item('Edit FX Module', () => slotOp('edit', i));
      item('Duplicate FX Module', () => slotOp('duplicate', i), { disabled: !host.fxSlotCanAdd(slotKind(c)) });
      head('Move to rack');
      const row = el('div', 's2-fxr-seg');
      for (let b = 0; b < 3; b++) {
        const t = btn('s2-toggle' + (curBus === b ? ' is-active' : ''), FXUI_BUS_NAMES[b]);
        t.addEventListener('click', () => {
          closeMenu();
          slotOp('toBus', i, b);
        });
        row.appendChild(t);
      }
      root.appendChild(row);
      item('Remove FX Module', () => slotOp('remove', i));
    });
  }
  function copyRow(i, c) {
    const d = FXUI_MODULES[slotKind(c)];
    const row = el('div', 's2-fxr-li is-copy');
    row.setAttribute('role', 'listitem');
    row.style.setProperty('--fx-color', d.color);
    row.classList.toggle('is-bypassed', (c & FXUI_SLOT.BYPASSED) !== 0);
    const grip = el('span', 's2-fxr-grip', '≡');
    grip.title = 'Drag to reorder';
    row.appendChild(grip);
    const nameBtn = btn('s2-fxr-li-name', copyName(c), `Edit ${copyName(c)}`);
    nameBtn.addEventListener('click', () => slotOp('edit', i));
    row.appendChild(nameBtn);
    row.appendChild(copyBypass(i, c, 'is-list'));
    const rm = btn('s2-fxr-rm', '×', `Remove ${copyName(c)}`);
    rm.addEventListener('click', () => slotOp('remove', i));
    row.appendChild(rm);
    bindListDrag(grip, row);
    return row;
  }
  function copyBox(i, c) {
    const d = FXUI_MODULES[slotKind(c)];
    const box = el('div', 's2-fx-mod is-copy');
    box.style.setProperty('--fx-color', d.color);
    box.classList.toggle('is-bypassed', (c & FXUI_SLOT.BYPASSED) !== 0);
    const head = el('div', 's2-fx-mod-head');
    head.appendChild(copyBypass(i, c, 'is-head'));
    head.appendChild(el('span', 's2-fxr-name', copyName(c)));
    const tools = el('div', 's2-fx-tools');
    const edit = btn('s2-toggle', 'EDIT', `Edit ${copyName(c)}`);
    edit.addEventListener('click', () => slotOp('edit', i));
    const up = btn('s2-step-btn', '▲', `Move ${copyName(c)} earlier`);
    up.addEventListener('click', () => slotOp('step', i, 0));
    const down = btn('s2-step-btn', '▼', `Move ${copyName(c)} later`);
    down.addEventListener('click', () => slotOp('step', i, 1));
    const more = btn('s2-step-btn s2-fxr-modmenu', '⋯', `${copyName(c)} menu`);
    more.addEventListener('click', () => openCopyMenu(i, c, more));
    [edit, up, down, more].forEach((b) => tools.appendChild(b));
    head.appendChild(tools);
    box.appendChild(head);
    return box;
  }

  // --- structure sync: only touches the DOM when the visible set or its order really changed ---
  let lastSig = '';
  let syncQueued = false;
  function syncRackNow() {
    syncQueued = false;
    const slots = slotCodes();
    for (let b = 0; b < 3; b++) {
      const n = host.fxSlots(b).length;
      tabBtns[b].classList.toggle('is-active', b === curBus);
      tabBtns[b].setAttribute('aria-selected', b === curBus ? 'true' : 'false');
      tabBtns[b].lastChild.textContent = n ? String(n) : '';
    }
    busCtl.hidden = curBus === 0;
    const bypOn = get(2164 + curBus) >= 0.5;
    bypAll.classList.toggle('is-active', bypOn);
    bypAll.setAttribute('aria-pressed', bypOn ? 'true' : 'false');
    rack.classList.toggle('is-bus-bypassed', bypOn);
    busCtlKnobs[0].hidden = curBus !== 1;
    busCtlKnobs[1].hidden = curBus !== 2;
    const sig = curBus + '|' + slots.join(',');
    if (sig === lastSig) return;
    lastSig = sig;
    copyEls.forEach((n) => n.remove());
    copyEls = [];
    slotRows = [];
    const prim = slots.filter((c) => !slotIsCopy(c)).map(slotKind);
    for (let m = 0; m < FXUI_COUNT; m++) {
      const show = prim.includes(m);
      boxes[m].hidden = !show;
      rows[m].hidden = !show;
    }
    slots.forEach((c, i) => {
      const box = slotIsCopy(c) ? copyBox(i, c) : boxes[slotKind(c)];
      const row = slotIsCopy(c) ? copyRow(i, c) : rows[slotKind(c)];
      if (slotIsCopy(c)) copyEls.push(box, row);
      rack.appendChild(box);
      list.appendChild(row);
      slotRows.push(row);
    });
    rackEmpty.hidden = slots.length > 0;
    listEmpty.hidden = slots.length > 0;
    prim.forEach((m) => scheduleDraw(m));
  }
  host.on('view', () => syncRack(false));
  function syncRack(now) {
    if (now) {
      syncRackNow();
      return;
    }
    if (syncQueued) return;
    syncQueued = true;
    Promise.resolve().then(syncRackNow);
  }
  syncRackNow();

  window.addEventListener('resize', () => {
    for (let m = 0; m < FXUI_COUNT; m++) if (!boxes[m].hidden) scheduleDraw(m);
  });

  let frame = 0;
  return {
    el: card,
    scopeCanvas,
    sync: () => {
      syncRack(true);
      for (let m = 0; m < FXUI_COUNT; m++) if (!boxes[m].hidden) scheduleDraw(m);
    },
    // Live meters (compressor gain reduction, multiband activity) at ~20 fps while the page is visible
    renderFrame: (telemetry) => {
      frame++;
      if (frame % 3 || !uiBox(card).width) return;
      for (let m = 0; m < FXUI_COUNT; m++) {
        if (boxes[m].hidden || !redraws[m]) continue;
        const cv = boxes[m].querySelector('.s2-fxr-disp');
        const disp = FXUI_MODULES[m].disp;
        const live = disp && host.rule('fx_view_meter', FXUI_DISP[disp]) >= 0;
        const stale = cv && uiBox(cv).clientWidth && host.rule('fx_canvas_stale', cv.width, uiBox(cv).clientWidth, window.devicePixelRatio || 1);
        if (live || stale) redraws[m](telemetry);
        if (scDraws[m]) scDraws[m](telemetry);
      }
    },
  };
}

// [field, label]; the modes each shows in are a Rust rule (fx_sc_field_shows)
const FXSC_KNOBS = [
  [SC_F.AMOUNT, 'AMOUNT'],
  [SC_F.THRESH, 'THRESH'],
  [SC_F.ATTACK, 'ATTACK'],
  [SC_F.RELEASE, 'RELEASE'],
  [SC_F.HP, 'KEY HP'],
  [SC_F.LP, 'KEY LP'],
  [SC_F.GAIN, 'KEY GAIN'],
  [SC_F.DEPTH, 'DEPTH'],
  [SC_F.RECOVERY, 'RECOVER'],
  [SC_F.SMOOTH, 'SMOOTH'],
];

// AUDIO / MOD grouped source select writing `paramId`.
export function fxuiScSourceSelect(host, registerSync, paramId, label, audio) {
  const sel = document.createElement('select');
  sel.className = 's2-select s2-fxsc-src';
  sel.setAttribute('aria-label', label);
  const group = (title, items) => {
    const g = document.createElement('optgroup');
    g.label = title;
    items.forEach(([v, n]) => {
      const o = document.createElement('option');
      o.value = String(v);
      o.textContent = n;
      g.appendChild(o);
    });
    sel.appendChild(g);
  };
  group('AUDIO', audio);
  group('MOD', MOD_SOURCE_NAMES.map((n, i) => [32 + i, n]).filter((x, i) => i > 0 && x[1]));
  sel.addEventListener('change', () => host.setParam(paramId, Number(sel.value), true));
  const sync = () => {
    const key = host.rule('fx_sc_source_key', host.getParam(paramId));
    const sv = String(key);
    if (![...sel.options].some((o) => o.value === sv)) {
      const o = document.createElement('option');
      o.value = sv;
      o.textContent = host.ruleText('fx_sc_source_name', key);
      sel.appendChild(o);
    }
    sel.value = sv;
  };
  registerSync(paramId, sync);
  sync();
  return sel;
}

// Sidechain row of one rack module: SC button with lamp in the module header, collapsible controls
// and a preview drawn from the Rust engine (curve export + telemetry).
function fxuiMountSc(ctx, m, color, box, head, mbody, el, btn) {
  const { host, registerSync, mountParamKnob, makeSelect, makeToggle } = ctx;
  const id = (f) => scParam(m, f);
  const val = (f) => host.getParam(id(f));
  const mode = () => host.rule('fx_sc_mode', val(SC_F.MODE));
  const shows = (part, md) => host.rule('fx_sc_part_shows', FXUI_SC_PART[part], md);
  const name = FX_MODULE_NAMES[m];

  const scBtn = btn('s2-fxsc-btn', 'SC', `${name} sidechain`);
  scBtn.appendChild(el('span', 's2-fxsc-led'));
  head.insertBefore(scBtn, head.querySelector('.s2-fx-tools'));

  const row = el('div', 's2-fxsc');
  const rhead = el('div', 's2-fxsc-head');
  rhead.appendChild(el('span', 's2-fxsc-title', 'SIDECHAIN'));
  const body = el('div', 's2-fxsc-body');
  row.appendChild(rhead);
  row.appendChild(body);
  box.insertBefore(row, mbody);

  const api = makeCollapsible(row, rhead, body, {
    id: `fxsc-${m}`,
    defaultOpen: false,
    summary: () => host.ruleText('fx_sc_summary', mode(), val(SC_F.DURATION), val(SC_F.SRC)),
  });

  const top = el('div', 's2-fxsc-top');
  const modeSeg = el('div', 's2-fxr-seg s2-fxsc-mode');
  const modeBtns = SC_MODE_NAMES.map((n, i) => {
    const b = btn('s2-toggle', n.toUpperCase(), `${name} sidechain ${n}`);
    b.addEventListener('click', () => host.setParam(id(SC_F.MODE), i, true));
    modeSeg.appendChild(b);
    return b;
  });
  top.appendChild(modeSeg);
  const srcCell = el('label', 's2-fxsc-cell s2-fxsc-srccell');
  srcCell.appendChild(el('span', 'knob-label', 'SOURCE'));
  srcCell.appendChild(fxuiScSourceSelect(host, registerSync, id(SC_F.SRC), `${name} sidechain source`, SC_AUDIO_SOURCES));
  top.appendChild(srcCell);
  body.appendChild(top);

  const mid = el('div', 's2-fxsc-top');
  const tgtSeg = el('div', 's2-fxr-seg s2-fxsc-target');
  const tgtBtns = [...SC_TARGET_NAMES[m], 'Output'].map((n, i) => {
    const b = btn('s2-toggle', n.toUpperCase(), `${name} sidechain target ${n}`);
    b.addEventListener('click', () => host.setParam(id(SC_F.TARGET), i, true));
    tgtSeg.appendChild(b);
    return b;
  });
  const tgtCell = el('div', 's2-fxsc-cell s2-fxsc-tgtcell');
  tgtCell.appendChild(el('span', 'knob-label', 'TARGET'));
  tgtCell.appendChild(tgtSeg);
  mid.appendChild(tgtCell);
  const listen = makeToggle(id(SC_F.LISTEN), 'LISTEN', '');
  listen.classList.add('s2-fxsc-listen');
  listen.setAttribute('aria-label', `${name} sidechain listen`);
  mid.appendChild(listen);
  body.appendChild(mid);

  const view = el('div', 's2-fxsc-view');
  const cv = el('canvas', 's2-fxsc-canvas');
  cv.setAttribute('aria-hidden', 'true');
  const readout = el('div', 's2-fxsc-gr', '0.0 dB');
  readout.setAttribute('aria-label', `${name} sidechain gain reduction`);
  view.appendChild(cv);
  view.appendChild(readout);
  body.appendChild(view);

  const grid = el('div', 's2-fxr-ctl s2-fxsc-ctl');
  const vis = [];
  const selCell = (f, names, label) => {
    const c = el('div', 's2-fxr-cell');
    c.appendChild(el('div', 'knob-label', label));
    const s = makeSelect(id(f), names, 's2-fxr-sel');
    s.setAttribute('aria-label', `${name} sidechain ${label.toLowerCase()}`);
    c.appendChild(s);
    grid.appendChild(c);
    vis.push([c, f]);
  };
  selCell(SC_F.DURATION, SC_DURATION_NAMES, 'LENGTH');
  selCell(SC_F.SHAPE, SC_SHAPE_NAMES, 'SHAPE');
  FXSC_KNOBS.forEach(([f, label]) => {
    const k = mountParamKnob(grid, id(f), { label, size: 46, color, format: fxuiFmt(host, id(f)) });
    vis.push([k.el, f]);
  });
  body.appendChild(grid);

  const sync = () => {
    const md = mode();
    const open = api.isOpen();
    row.hidden = !open && !shows('ROW', md);
    scBtn.classList.toggle('is-on', md !== 0);
    scBtn.classList.toggle('is-open', open);
    scBtn.setAttribute('aria-pressed', open ? 'true' : 'false');
    modeBtns.forEach((b, i) => {
      b.classList.toggle('is-active', i === md);
      b.setAttribute('aria-pressed', i === md ? 'true' : 'false');
    });
    const t = host.rule('fx_entry', id(SC_F.TARGET), val(SC_F.TARGET));
    tgtBtns.forEach((b, i) => {
      b.classList.toggle('is-active', i === t);
      b.setAttribute('aria-pressed', i === t ? 'true' : 'false');
    });
    srcCell.hidden = !shows('SOURCE', md);
    tgtCell.hidden = !shows('TARGET', md);
    listen.hidden = !shows('LISTEN', md);
    view.hidden = !shows('VIEW', md);
    grid.hidden = !shows('GRID', md);
    vis.forEach(([n, f]) => {
      n.hidden = !host.rule('fx_sc_field_shows', f, md);
    });
    api.refreshSummary();
  };
  for (let f = 0; f < 16; f++) registerSync(id(f), sync);
  row.addEventListener('card-toggle', sync);
  scBtn.addEventListener('click', (e) => {
    e.stopPropagation();
    api.toggle();
    sync();
    if (api.isOpen()) row.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
  });
  sync();

  const paints = fxuiPaints(color);
  return (tel) => {
    const md = mode();
    if (!md || !tel || tel.length < host.rule('fx_sc_tele_need')) {
      scBtn.classList.remove('is-hot');
      return;
    }
    const gr = tel[host.rule('fx_sc_tele', m, 0)];
    scBtn.classList.toggle('is-hot', !!host.rule('fx_sc_hot', gr));
    if (row.hidden || view.hidden || !api.isOpen() || !uiBox(cv).clientWidth) return;
    readout.textContent = host.ruleText('fx_sc_gr_text', gr);
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    const w = uiBox(cv).clientWidth;
    const h = uiBox(cv).clientHeight;
    if (cv.width !== Math.round(w * dpr) || cv.height !== Math.round(h * dpr)) {
      cv.width = Math.round(w * dpr);
      cv.height = Math.round(h * dpr);
    }
    const g = cv.getContext('2d');
    if (!g) return;
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    uiPaintWell(g, w, h, 'mod');
    fxuiPaint(g, host.fxScView(m, md, w, h, tel), paints);
  };
}
