// reference-style MIX page, MATRIX page and filter panel. Built by ui-synth.js, which passes its
// widget helpers in `ctx` so every control shares the same undo / mod-ring / sync plumbing.

import { UI_THEME, uiTint, uiPaintWell, uiBloom, uiBloomOff, uiFade, uiBox } from './ui-theme.js';
import {
  PARAM_ID,
  PARAM_META,
  MIX_PARAM,
  MIX_CHANNEL_NAMES,
  MOD_SOURCE_NAMES,
  MOD_SOURCE_COLORS,
  MOD_SLOT_COUNT,
  modDestName,
  matrixParam,
  matrixOutputParam,
  matrixAuxCurveParam,
  oscParam,
  isModDest,
  FILTER_TYPE_GROUPS,
  filterTypeInfo,
  READOUT,
  paramReadout,
  pageLaw,
  PAGE_CONTROL,
  PAGE_PAD,
  PAGE_GRAPH,
  PAGE_READOUT,
  KNOB_FLAG,
  KNOB_GESTURE,
  KNOB_KEY,
  KNOB_MOVE,
  KNOB_PRESS,
  KNOB_TIME,
  rustKnob,
  rustKnobKey,
  moduleSourceId,
  MOD_DEST_GROUPS,
  NOISE_COLOR_ID,
  NOISE_PAN_ID,
} from './web-audio.js';
import { openSheet, makeCollapsible, mountCardsWhenPhone, hscrollStrip } from './ui-shell.js';
import { mountPresetBar } from './ui-preset-sheet.js';
import { mountCurveEditor } from './ui-curve-edit.js';
import { CURVE_FIELD } from './web-audio.js';

function pgEl(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
}

// ---- Source routing (channels 0..4 = SUB, OSC A, OSC B, OSC C, NOISE) ----
function pgRouteParam(c) {
  if (c === 0) return PARAM_ID.SUB_ROUTE;
  if (c === 4) return PARAM_ID.NOISE_ROUTE;
  return oscParam(c - 1, 19);
}
const pgEnableParam = (c) => pageLaw.enableParam(c);
const pgFilterBase = (f) => pageLaw.filterParam(f, 0);
// Route / balance rules live in the Rust engine (crates/dsp/src/mix_route.rs, pages_view.rs)
function pgFeeds(host, c, f) {
  return pageLaw.splitFeeds(host.matrixCall('mix_filter_split', [c]), f);
}
const pgReadout = (kind) => (v) => pageLaw.readout(kind, v);
// Every param of both filters (slots 0..9)
function pgEachFilterParam(fn) {
  for (let f = 0; f < 2; f++) {
    for (let slot = 0; slot <= 9; slot++) fn(pageLaw.filterParam(f, slot));
  }
}

// Runs fn once on the next animation frame however often it is requested (the curve costs a few ms).
export function pgOncePerFrame(fn) {
  let queued = false;
  return () => {
    if (queued) return;
    queued = true;
    const run = () => {
      queued = false;
      fn();
    };
    if (typeof requestAnimationFrame === 'function') requestAnimationFrame(run);
    else setTimeout(run, 16);
  };
}

// Filter `f`'s display as the Rust engine draws it (crates/wasm/src/pages_view.rs, PAGE_PAD): curve, grid, handle.
function pgDrawFilter(canvas, host, f, mini) {
  const rect = uiBox(canvas);
  const dpr = pageLaw.canvasDpr(window.devicePixelRatio);
  const w = pageLaw.canvasSide(rect.width, dpr, canvas.width, 0);
  const h = pageLaw.canvasSide(rect.height, dpr, canvas.height, 1);
  if (canvas.width !== w || canvas.height !== h) {
    canvas.width = w;
    canvas.height = h;
  }
  const g = canvas.getContext('2d');
  if (!g) return;
  uiPaintWell(g, w, h, mini ? '' : 'sig');
  const v = host.pageView('filter', f, w, h, dpr, mini ? 1 : 0, UI_THEME.trace);
  if (!v || !v.length) return;
  const P = PAGE_PAD;
  if (v[P.GRIDS]) {
    g.strokeStyle = uiTint(UI_THEME.ink, 0.06);
    g.lineWidth = 1;
    g.beginPath();
    g.moveTo(0, v[P.ZERO]);
    g.lineTo(w, v[P.ZERO]);
    for (let i = 0; i < v[P.GRIDS]; i++) {
      g.moveTo(v[P.GRID + i], 0);
      g.lineTo(v[P.GRID + i], h);
    }
    g.stroke();
  }
  const lit = !!v[P.LIT];
  const n = v[P.POINTS];
  const trace = (at) => {
    g.beginPath();
    for (let i = 0; i < n; i++) g.lineTo(v[at + i * 2], v[at + i * 2 + 1]);
  };
  g.lineWidth = v[P.LINE];
  if (v[P.STEREO]) {
    trace(P.HEAD + n * 2);
    g.strokeStyle = lit ? uiTint(UI_THEME.modHi, 0.85) : uiTint(UI_THEME.ink3, 0.35);
    g.stroke();
  }
  trace(P.HEAD);
  g.strokeStyle = lit ? UI_THEME.sig : uiTint(UI_THEME.ink3, 0.45);
  if (lit) uiBloom(g, UI_THEME.sig);
  g.stroke();
  uiBloomOff(g);
  g.lineTo(w, h);
  g.lineTo(0, h);
  g.closePath();
  g.fillStyle = lit ? uiFade(g, UI_THEME.sig, 0.22, 0, h) : uiTint(UI_THEME.ink3, 0.06);
  g.fill();
  if (v[P.HANDLE_R]) {
    g.beginPath();
    g.arc(v[P.HANDLE_X], v[P.HANDLE_Y], v[P.HANDLE_R], 0, Math.PI * 2);
    g.fillStyle = UI_THEME.chrome;
    g.fill();
    g.strokeStyle = UI_THEME.night;
    g.lineWidth = v[P.RING];
    g.stroke();
  }
}

// Drag in a filter display = cutoff (x) and resonance (y), as in the reference synth (Rust: filter_pad_input)
function pgBindFilterDrag(canvas, host, getFilter) {
  let drag = false;
  const apply = (e) => {
    const rect = uiBox(canvas);
    host.filterPadInput(getFilter(), e.offsetX, e.offsetY, rect.width, rect.height, e.timeStamp);
  };
  canvas.style.touchAction = 'none';
  canvas.addEventListener('pointerdown', (e) => {
    e.preventDefault();
    drag = true;
    host.pushUndo();
    try {
      canvas.setPointerCapture(e.pointerId);
    } catch (_) {}
    apply(e);
  });
  canvas.addEventListener('pointermove', (e) => {
    if (drag) apply(e);
  });
  const end = () => {
    drag = false;
  };
  canvas.addEventListener('pointerup', end);
  canvas.addEventListener('pointercancel', end);
}

// Filter type picker: sections per family, a search field, one tap to choose.
function pgOpenTypeSheet(host, f) {
  const typeId = pageLaw.filterParam(f, 1);
  const cur = pageLaw.menuIndex(host.getParam(typeId));
  const wrap = pgEl('div', 'pg-ftype');
  const search = pgEl('input', 'pg-ftype-search');
  search.type = 'search';
  search.placeholder = 'Search filter types';
  search.setAttribute('aria-label', 'Search filter types');
  wrap.appendChild(search);
  const sections = [];
  let sheet = null;
  FILTER_TYPE_GROUPS.forEach((grp) => {
    const sec = pgEl('section', 'pg-ftype-sec');
    sec.appendChild(pgEl('div', 'pg-ftype-head', grp.label));
    const list = pgEl('div', 'pg-ftype-list');
    const items = grp.types.map((t) => {
      const b = pgEl('button', 'pg-ftype-item' + (t.id === cur ? ' is-active' : ''));
      b.type = 'button';
      b.append(pgEl('span', 'pg-ftype-name', t.name), pgEl('span', 'pg-ftype-var', t.v === '-' ? '' : t.v));
      b.setAttribute('aria-pressed', t.id === cur ? 'true' : 'false');
      b.addEventListener('click', () => {
        host.setParam(typeId, t.id, true);
        if (sheet) sheet.close();
      });
      list.appendChild(b);
      const words = t.name.replace(/Cmb/g, 'Comb').replace(/Flg/g, 'Flanger').replace(/Phs/g, 'Phaser');
      return { b, key: `${t.name} ${words} ${t.v} ${grp.label}`.toLowerCase() };
    });
    sec.appendChild(list);
    wrap.appendChild(sec);
    sections.push({ sec, items });
  });
  search.addEventListener('input', () => {
    const q = search.value.trim().toLowerCase();
    sections.forEach(({ sec, items }) => {
      let any = false;
      items.forEach(({ b, key }) => {
        const hit = !q || key.includes(q);
        b.hidden = !hit;
        any = any || hit;
      });
      sec.hidden = !any;
    });
  });
  sheet = openSheet({ title: `Filter ${f + 1} type`, content: wrap });
  const active = wrap.querySelector('.pg-ftype-item.is-active');
  if (active) active.scrollIntoView({ block: 'center' });
}

// ---- Filter panel (OSC page) ----
// opts.only = 0 | 1 builds one filter on its own (a phone book page): its header, inputs, curve and controls.
export function buildFilterPanel(ctx, opts) {
  const { host, registerSync, makeToggle, makeLedButton, mountParamKnob } = ctx;
  const only = opts && (opts.only === 0 || opts.only === 1) ? opts.only : -1;
  const filters = only < 0 ? [0, 1] : [only];
  const card = pgEl('section', 's2-panel s2-filter-panel' + (only < 0 ? '' : ' is-single'));
  card.dataset.section = 'osc';
  let active = only < 0 ? 0 : only;

  const head = pgEl('div', 's2-panel-head');
  const tabs = [];
  if (only < 0) {
    [0, 1].forEach((f) => {
      const b = pgEl('button', 's2-flt-tab' + (f === 0 ? ' is-active' : ''), `FILTER ${f + 1}`);
      b.type = 'button';
      if (ctx.registerModSource) ctx.registerModSource(b, moduleSourceId(3, f), true);
      head.appendChild(makeLedButton(pgFilterBase(f), `Enable Filter ${f + 1}`));
      head.appendChild(b);
      tabs.push(b);
    });
    const seriesBtn = makeToggle(PARAM_ID.FILTER_SERIES, 'F1→F2', 'is-cyan');
    seriesBtn.title = 'Route Filter 1 into Filter 2 (series)';
    head.appendChild(seriesBtn);
  } else {
    head.appendChild(makeLedButton(pgFilterBase(only), `Enable Filter ${only + 1}`));
    const title = pgEl('span', 's2-panel-title', `FILTER ${only + 1}`);
    if (ctx.registerModSource) ctx.registerModSource(title, moduleSourceId(3, only), true);
    head.appendChild(title);
  }
  card.appendChild(head);

  // Routing switches: which sources feed the shown filter
  const routeRow = pgEl('div', 'pg-flt-route');
  routeRow.appendChild(pgEl('span', 's2-micro-lbl', 'IN'));
  const routeBtns = ['S', 'A', 'B', 'C', 'N'].map((letter, c) => {
    const b = pgEl('button', 's2-toggle pg-flt-src', letter);
    b.type = 'button';
    b.addEventListener('click', () => host.toggleFilterSplit(c, active));
    routeRow.appendChild(b);
    return b;
  });
  card.appendChild(routeRow);

  const canvas = pgEl('canvas', 's2-flt-canvas');
  canvas.width = 260;
  canvas.height = 104;
  card.appendChild(canvas);
  pgBindFilterDrag(canvas, host, () => active);

  const panes = [];
  const varLabels = [];
  for (const f of filters) {
    const fp = (slot) => pageLaw.filterParam(f, slot);
    const pane = pgEl('div', 's2-flt-pane' + (f === active ? ' is-active' : ''));

    const typeRow = pgEl('div', 'pg-flt-typerow');
    const prev = pgEl('button', 's2-step-btn', '<');
    const next = pgEl('button', 's2-step-btn', '>');
    prev.type = 'button';
    next.type = 'button';
    prev.setAttribute('aria-label', 'Previous filter type');
    next.setAttribute('aria-label', 'Next filter type');
    const typeSel = pgEl('button', 's2-select pg-flt-type');
    typeSel.type = 'button';
    typeSel.setAttribute('aria-haspopup', 'dialog');
    const typeName = pgEl('span', 'pg-flt-type-name');
    const typeGroup = pgEl('span', 'pg-flt-type-group');
    typeSel.append(typeName, typeGroup);
    typeSel.addEventListener('click', () => pgOpenTypeSheet(host, f));
    const step = (dir) => host.setParam(fp(1), pageLaw.filterTypeStep(host.getParam(fp(1)), dir), true);
    prev.addEventListener('click', () => step(-1));
    next.addEventListener('click', () => step(1));
    typeRow.appendChild(prev);
    typeRow.appendChild(typeSel);
    typeRow.appendChild(next);
    pane.appendChild(typeRow);

    const fltBar = mountPresetBar(pane, {
      label: 'FILTER PRESETS',
      title: `FILTER ${f + 1} PRESETS`,
      list: () => host.listFactoryPresets(1),
      apply: (i, it) => {
        host.applyFactoryPreset(1, i, f);
        if (ctx.showToast) {
          const mv = f === 0 ? 'ENV 2 / LFO 3' : 'ENV 3 / LFO 4';
          ctx.showToast(`Filter ${f + 1}: ${it.name}. Only this filter and its ${mv} cutoff routing changed.`);
        }
      },
    });
    fltBar.el.classList.add('pg-flt-presets');

    const knobs = pgEl('div', 's2-knob-grid pg-flt-knobs');
    mountParamKnob(knobs, fp(2), { label: 'CUTOFF', size: 46, color: UI_THEME.sig });
    mountParamKnob(knobs, fp(3), { label: 'RES', size: 42, color: UI_THEME.sig });
    const dk = mountParamKnob(knobs, fp(4), { label: 'DRIVE', size: 40, color: UI_THEME.sig });
    const vk = mountParamKnob(knobs, fp(5), { label: 'FAT', size: 40, color: UI_THEME.sig });
    mountParamKnob(knobs, fp(8), { label: 'PAN', size: 40, color: UI_THEME.sig, format: pgReadout(PAGE_READOUT.FILTER_PAN) });
    mountParamKnob(knobs, fp(6), { label: 'MIX', size: 40, color: UI_THEME.sig });
    mountParamKnob(knobs, fp(7), { label: 'KEYTRK', size: 40, color: UI_THEME.sig });
    mountParamKnob(knobs, MIX_PARAM.FILTER_LEVEL + f, { label: 'LEVEL', size: 40, color: UI_THEME.sig, format: (v) => paramReadout(MIX_PARAM.FILTER_LEVEL + f, v, READOUT.LEVEL) });
    varLabels[f] = vk.el.querySelector('.knob-label');
    pane.appendChild(knobs);
    const opts = pgEl('div', 'pg-flt-opts');
    const clean = makeToggle(fp(9), 'CLEAN', 'is-cyan');
    clean.classList.add('pg-flt-clean');
    clean.title = 'Drive clean mode: -24 dB into the filter, +24 dB after it';
    clean.setAttribute('aria-label', `Filter ${f + 1} drive clean mode`);
    opts.appendChild(pgEl('span', 's2-micro-lbl', 'DRIVE'));
    opts.appendChild(clean);
    pane.appendChild(opts);
    if (dk && dk.el) {
      dk.el.addEventListener('contextmenu', (e) => {
        e.preventDefault();
        host.pushUndo();
        host.toggleParam(fp(9), e.timeStamp);
      });
    }
    card.appendChild(pane);
    panes.push(pane);

    const syncType = () => {
      const info = filterTypeInfo(host.getParam(fp(1)));
      typeName.textContent = info.name;
      const grp = FILTER_TYPE_GROUPS.find((g) => g.types.some((t) => t.id === info.id));
      typeGroup.textContent = grp ? grp.label : '';
      typeSel.setAttribute('aria-label', `Filter ${f + 1} type: ${info.name}. Choose type`);
      const none = info.v === '-';
      if (varLabels[f]) varLabels[f].textContent = none ? 'VAR' : info.v;
      if (vk && vk.el) {
        vk.el.classList.toggle('pg-flt-var-off', none);
        vk.el.title = none ? `${info.name} has no VAR control` : '';
      }
    };
    registerSync(fp(1), syncType);
    syncType();
  }

  const draw = pgOncePerFrame(() => pgDrawFilter(canvas, host, active, false));
  const syncRoutes = () => {
    for (let c = 0; c < 5; c++) {
      const on = pgFeeds(host, c, active);
      routeBtns[c].classList.toggle('is-active', on);
      routeBtns[c].classList.toggle('is-cyan', on);
      routeBtns[c].setAttribute('aria-pressed', on ? 'true' : 'false');
      routeBtns[c].title = `${MIX_CHANNEL_NAMES[c]} ${on ? 'feeds' : 'does not feed'} Filter ${active + 1}`;
      routeBtns[c].setAttribute('aria-label', `Route ${MIX_CHANNEL_NAMES[c]} to Filter ${active + 1}`);
    }
  };
  const setActive = (f) => {
    active = f;
    tabs.forEach((b, i) => b.classList.toggle('is-active', i === f));
    panes.forEach((p, i) => p.classList.toggle('is-active', filters[i] === f));
    syncRoutes();
    draw();
  };
  tabs.forEach((b, f) => b.addEventListener('click', () => setActive(f)));
  pgEachFilterParam((id) => registerSync(id, draw));
  for (let c = 0; c < 5; c++) {
    registerSync(pgRouteParam(c), syncRoutes);
    registerSync(MIX_PARAM.BALANCE + c, syncRoutes);
  }
  registerSync(PARAM_ID.SUB_DIRECT_OUT, syncRoutes);
  syncRoutes();
  host.on('view', () => {
    syncRoutes();
    draw();
  });
  // A canvas that was hidden (folded, another page, another tab) is drawn at its real size once it shows
  if (typeof ResizeObserver === 'function') new ResizeObserver(() => draw()).observe(canvas);
  return { el: card, draw };
}

// ---- Filter routing (phone book page): which sources feed each filter, and Filter 1 into Filter 2 ----
export function buildFilterRoutePage(ctx) {
  const { host, registerSync, makeToggle } = ctx;
  const card = pgEl('section', 's2-panel pg-route-panel');
  card.dataset.section = 'osc';
  const head = pgEl('div', 's2-panel-head');
  head.appendChild(pgEl('span', 's2-panel-title', 'FILTER ROUTING'));
  card.appendChild(head);
  const grid = pgEl('div', 'pg-route-grid');
  grid.setAttribute('role', 'group');
  grid.setAttribute('aria-label', 'Sources into the filters');
  grid.append(pgEl('span', 's2-micro-lbl', 'SOURCE'), pgEl('span', 's2-micro-lbl', 'FILTER 1'), pgEl('span', 's2-micro-lbl', 'FILTER 2'));
  const rows = [];
  for (let c = 0; c < 5; c++) {
    const name = pgEl('span', 'pg-route-name', MIX_CHANNEL_NAMES[c]);
    grid.appendChild(name);
    const btns = [0, 1].map((f) => {
      const b = pgEl('button', 's2-toggle pg-flt-src', `F${f + 1}`);
      b.type = 'button';
      b.addEventListener('click', () => host.toggleFilterSplit(c, f));
      grid.appendChild(b);
      return b;
    });
    rows.push({ name, btns });
  }
  card.appendChild(grid);
  const series = makeToggle(PARAM_ID.FILTER_SERIES, 'FILTER 1 → FILTER 2', 'is-cyan pg-route-series');
  series.title = 'Route Filter 1 into Filter 2 (series)';
  card.appendChild(series);
  const sync = () => {
    rows.forEach(({ name, btns }, c) => {
      name.classList.toggle('is-off', !pageLaw.isOn(host.getParam(pgEnableParam(c))));
      btns.forEach((b, f) => {
        const on = pgFeeds(host, c, f);
        b.classList.toggle('is-active', on);
        b.setAttribute('aria-pressed', on ? 'true' : 'false');
        b.setAttribute('aria-label', `${MIX_CHANNEL_NAMES[c]} into Filter ${f + 1}`);
      });
    });
  };
  for (let c = 0; c < 5; c++) {
    registerSync(pgRouteParam(c), sync);
    registerSync(MIX_PARAM.BALANCE + c, sync);
    registerSync(pgEnableParam(c), sync);
  }
  registerSync(PARAM_ID.SUB_DIRECT_OUT, sync);
  host.on('view', sync);
  sync();
  return { el: card, sync };
}

// ---- Page controls: faders, sliders and curve bends ----
// Drags and keys on page control `kind` (PAGE_CONTROL) of param `id`: the Rust knob pointer says what a press or move
// is, the Rust engine keeps the drag and runs the control's law (crates/dsp/src/pages_view.rs). opts: x (a sideways
// control), onReset, menu (opened by a held press), resetKeys (Ctrl / Meta press resets), scrolls (no capture until
// it drags, so a swipe still scrolls the page).
function pgBindControl(ctx, el, kind, id, opts) {
  const { host } = ctx;
  const h = rustKnob('create', id);
  let moved = false;
  let hold = null;
  const clearHold = () => {
    if (hold) clearTimeout(hold);
    hold = null;
  };
  const flags = (e) =>
    (e.shiftKey ? KNOB_FLAG.shift : 0) |
    (opts.resetKeys && (e.ctrlKey || e.metaKey) ? KNOB_FLAG.reset : 0) |
    (e.pointerType === 'touch' ? KNOB_FLAG.touch : 0) |
    (e.pointerType === 'mouse' && e.button !== 0 ? KNOB_FLAG.secondary : 0);
  const send = (gesture, e) => {
    const box = uiBox(el);
    host.pageControlInput(kind, id, gesture, flags(e), opts.x ? e.clientX : e.clientY, opts.x ? box.width : box.height, e.timeStamp);
  };
  const capture = (e) => {
    try {
      el.setPointerCapture(e.pointerId);
    } catch (_) {}
  };
  const end = (at) => {
    clearHold();
    el.classList.remove('is-dragging');
    if (rustKnob('release', h)) host.pageControlInput(kind, id, KNOB_GESTURE.RELEASE, 0, 0, 0, at);
  };
  el.addEventListener('pointerdown', (e) => {
    const press = rustKnob('press', h, flags(e), e.clientX, e.clientY, e.timeStamp);
    if (press === KNOB_PRESS.IGNORE) return;
    if (!opts.scrolls) e.preventDefault();
    clearHold();
    if (press === KNOB_PRESS.RESET) {
      opts.onReset();
      return;
    }
    moved = false;
    send(KNOB_GESTURE.PRESS, e);
    if (!opts.scrolls) capture(e);
    if (opts.menu && e.pointerType !== 'touch') {
      hold = setTimeout(() => {
        hold = null;
        if (!rustKnob('hold', h)) return;
        end(performance.now());
        host.pageControlInput(kind, id, KNOB_GESTURE.RELEASE, 0, 0, 0, performance.now());
        opts.menu();
      }, KNOB_TIME.HOLD_MS);
    }
  });
  el.addEventListener('pointermove', (e) => {
    const move = rustKnob('drag', h, flags(e), e.clientX, e.clientY);
    if (move === KNOB_MOVE.NONE) return;
    if (move === KNOB_MOVE.MOVED) {
      moved = true;
      clearHold();
      host.pushUndo();
      el.classList.add('is-dragging');
      if (opts.scrolls) capture(e);
    }
    if (moved) send(KNOB_GESTURE.DRAG, e);
  });
  el.addEventListener('pointerup', (e) => end(e.timeStamp));
  el.addEventListener('pointercancel', (e) => end(e.timeStamp));
  el.addEventListener('keydown', (e) => {
    const key = rustKnobKey(e.key, flags(e));
    if (key.code !== KNOB_KEY.STEP) return;
    e.preventDefault();
    host.pushUndo();
    host.pageControlInput(kind, id, KNOB_GESTURE.KEY, flags(e), key.dir, 0, e.timeStamp);
  });
  return { end };
}

// Vertical fader on the Rust engine's level law (ui_law::fader_pos): linear-gain params (osc levels) and dB params share
// one scale, so 0 / -6 / -12 / -24 / -48 dB are spread like the reference synth's meter ticks.
function pgMountVFader(ctx, parent, id, opts) {
  const { host, registerSync } = ctx;
  const meta = PARAM_META[id];
  const canMod = isModDest(id);

  const wrap = pgEl('div', 'knob-widget pg-vfader' + (canMod ? ' is-mod-dest' : ''));
  wrap.dataset.paramId = String(id);
  wrap.style.setProperty('--knob-accent', opts.color || UI_THEME.sig);
  const track = pgEl('div', 'pg-vfader-track');
  track.tabIndex = 0;
  track.setAttribute('role', 'slider');
  track.setAttribute('aria-orientation', 'vertical');
  track.setAttribute('aria-label', meta.name);
  track.title = `${meta.name}: drag, double-tap to reset; menu: right-click, or tap the value on a touch screen`;
  const slot = pgEl('div', 'pg-vfader-slot');
  const fill = pgEl('div', 'pg-vfader-fill');
  const mod = pgEl('div', 'pg-vfader-mod');
  const thumb = pgEl('div', 'pg-vfader-thumb');
  slot.appendChild(fill);
  slot.appendChild(mod);
  slot.appendChild(thumb);
  track.appendChild(slot);
  const scale = pgEl('div', 'pg-vfader-scale');
  (opts.ticks || []).forEach((db) => {
    const tk = pgEl('span', 'pg-vfader-tick', String(db));
    tk.style.bottom = pageLaw.faderTick(id, db);
    scale.appendChild(tk);
  });
  const row = pgEl('div', 'pg-vfader-row');
  row.appendChild(track);
  row.appendChild(scale);
  const val = pgEl('button', 'pg-vfader-val');
  val.type = 'button';
  val.title = 'Type a value';
  val.addEventListener('click', () => ctx.typeParamValue(id, val));
  wrap.appendChild(row);
  wrap.appendChild(val);
  parent.appendChild(wrap);

  let modRange = null;
  const render = () => {
    const v = host.getParam(id);
    const view = pageLaw.faderView(id, v, modRange);
    if (!view) return;
    fill.style.height = view.pos;
    thumb.style.bottom = view.pos;
    val.textContent = view.text;
    track.setAttribute('aria-valuenow', String(v));
    track.setAttribute('aria-valuetext', view.text);
    if (view.mod) {
      mod.style.display = '';
      mod.style.opacity = modRange.active ? '' : '0.35';
      mod.style.bottom = view.mod.bottom;
      mod.style.height = view.mod.height;
    } else {
      mod.style.display = 'none';
    }
  };

  const ctl = pgBindControl(ctx, track, PAGE_CONTROL.FADER, id, {
    onReset: () => host.resetParam(id),
    menu: () => ctx.openKnobMenu(id, track),
  });
  track.addEventListener('contextmenu', (e) => {
    e.preventDefault();
    if (e.pointerType === 'touch') return;
    ctl.end(e.timeStamp);
    ctx.openKnobMenu(id, track);
  });

  ctx.registerKnob(id, {
    el: wrap,
    setValue: render,
    setModulation: (m, color) => {
      modRange = m;
      if (color) wrap.style.setProperty('--mod-color', color);
      render();
    },
  });
  registerSync(id, render);
  render();
  return wrap;
}

// ---- MIX page ----
export function buildMixPage(ctx) {
  const { host, registerSync, makeLedButton, mountParamKnob } = ctx;
  const card = pgEl('section', 's2-panel s2-mix-panel pg-mix-panel');
  card.dataset.section = 'mix';
  const grid = pgEl('div', 'pg-mix');
  card.appendChild(grid);
  // Strips in groups; the groups only show (and fold) on phones, elsewhere they lay out as one row of strips
  const groups = [];
  let groupBody = grid;
  const beginGroup = (key, title, open) => {
    const g = pgEl('section', 'pg-mix-group');
    g.dataset.group = key;
    const head = pgEl('div', 'pg-mix-group-head');
    head.appendChild(pgEl('span', 's2-panel-title', title));
    const body = pgEl('div', 'pg-mix-group-body');
    g.append(head, body);
    grid.appendChild(g);
    groupBody = body;
    groups.push({ g, head, body, key, title, open });
  };
  const panFmt = pgReadout(PAGE_READOUT.MIX_PAN);
  const pctFmt = pgReadout(PAGE_READOUT.PERCENT);
  const SRC_TICKS = [0, -6, -12, -24, -48];
  const AUX_TICKS = [12, 6, 0, -12, -36];
  const OUT_TICKS = [3, 0, -6, -12, -24, -48];
  const filterCanvases = [];

  const makeStrip = (name, kind, enableId) => {
    const strip = pgEl('div', `pg-strip is-${kind}`);
    strip.dataset.channel = name;
    const head = pgEl(enableId != null ? 'button' : 'div', 'pg-strip-head');
    if (enableId != null) {
      head.type = 'button';
      head.title = `Enable ${name} (everywhere in the synth)`;
      head.setAttribute('aria-label', `Enable ${name}`);
      const led = pgEl('span', 'pg-strip-led');
      head.appendChild(led);
      head.addEventListener('click', (e) => {
        host.pushUndo();
        host.toggleParam(enableId, e.timeStamp);
      });
      const sync = () => {
        const on = pageLaw.isOn(host.getParam(enableId));
        strip.classList.toggle('is-off', !on);
        head.setAttribute('aria-pressed', on ? 'true' : 'false');
      };
      registerSync(enableId, sync);
      sync();
    }
    head.appendChild(pgEl('span', 'pg-strip-name', name));
    strip.appendChild(head);
    groupBody.appendChild(strip);
    return strip;
  };
  const makeRouteSelect = (strip, name, labels, read, write, syncIds) => {
    const sel = pgEl('select', 's2-select pg-strip-route');
    sel.setAttribute('aria-label', `${name} output routing`);
    labels.forEach((l, i) => {
      const o = pgEl('option', '', l);
      o.value = String(i);
      sel.appendChild(o);
    });
    sel.addEventListener('change', (e) => {
      host.pushUndo();
      write(Number(sel.value), e.timeStamp);
    });
    const sync = () => {
      sel.value = String(read());
      strip.dataset.route = labels[read()] || '';
    };
    syncIds.forEach((id) => registerSync(id, sync));
    sync();
    strip.appendChild(sel);
    return sel;
  };
  const makeSends = (strip, c) => {
    const box = pgEl('div', 'pg-strip-sends');
    mountParamKnob(box, MIX_PARAM.SEND + c * 2, { label: '1', size: 32, color: UI_THEME.ink2, format: pctFmt });
    box.appendChild(pgEl('span', 'pg-strip-cap', 'BUS'));
    mountParamKnob(box, MIX_PARAM.SEND + c * 2 + 1, { label: '2', size: 32, color: UI_THEME.ink2, format: pctFmt });
    strip.appendChild(box);
  };
  const makeBottom = (strip) => {
    const bottom = pgEl('div', 'pg-strip-bottom');
    const knobs = pgEl('div', 'pg-strip-knobs');
    bottom.appendChild(knobs);
    strip.appendChild(bottom);
    return { bottom, knobs };
  };

  // SUB, OSC A-C, NOISE
  beginGroup('src', 'SOURCES', true);
  for (let c = 0; c < 5; c++) {
    const name = MIX_CHANNEL_NAMES[c];
    const strip = makeStrip(name, 'src', pgEnableParam(c));
    const balId = MIX_PARAM.BALANCE + c;
    const readKind = () => pageLaw.sourceRouteEntry(host.getParam(pgRouteParam(c)));
    const syncIds = [pgRouteParam(c), balId];
    if (c === 0) syncIds.push(PARAM_ID.SUB_DIRECT_OUT);
    makeRouteSelect(strip, name, ['FILTER', 'MAIN', 'DIRECT', 'NONE'], readKind, (i) => {
      host.matrixOp('mix_set_output', [c, i]);
    }, syncIds);

    const top = pgEl('div', 'pg-strip-top');
    const bal = pgEl('div', 'pg-strip-bal');
    bal.appendChild(pgEl('span', 'pg-strip-cap', '1'));
    mountParamKnob(bal, balId, {
      label: 'FILTER',
      size: 34,
      color: UI_THEME.sig,
      format: pgReadout(PAGE_READOUT.BALANCE),
    });
    bal.appendChild(pgEl('span', 'pg-strip-cap', '2'));
    top.appendChild(bal);
    strip.appendChild(top);
    const showBal = () => bal.classList.toggle('is-hidden', !pageLaw.balanceShown(host.getParam(pgRouteParam(c))));
    // A route or knob edit moves the other; a loaded sound arrives settled by the Rust engine.
    const onRoute = () => {
      showBal();
      if (!ctx.isBulkSync()) host.matrixOp('mix_route_moved', [c, 0]);
    };
    registerSync(pgRouteParam(c), onRoute);
    if (c === 0) registerSync(PARAM_ID.SUB_DIRECT_OUT, onRoute);
    registerSync(balId, () => {
      if (!ctx.isBulkSync()) host.matrixOp('mix_balance_moved', [c]);
    });
    showBal();

    makeSends(strip, c);
    const { bottom, knobs } = makeBottom(strip);
    const panId = c === 0 ? PARAM_ID.SUB_PAN : c === 4 ? NOISE_PAN_ID : oscParam(c - 1, 17);
    if (panId) mountParamKnob(knobs, panId, { label: 'PAN', size: 34, color: UI_THEME.ink2, format: panFmt });
    else knobs.appendChild(pgEl('span', 'pg-strip-na', 'NO PAN'));
    const levelId = c === 0 ? PARAM_ID.SUB_LEVEL : c === 4 ? PARAM_ID.NOISE_LEVEL : oscParam(c - 1, 18);
    pgMountVFader(ctx, bottom, levelId, { ticks: SRC_TICKS, color: UI_THEME.sig });
  }

  // FILTER 1 / FILTER 2
  beginGroup('flt', 'FILTERS', false);
  for (let f = 0; f < 2; f++) {
    const name = MIX_CHANNEL_NAMES[pageLaw.filterChannel(f)];
    const strip = makeStrip(name, 'flt', pgFilterBase(f));
    const outId = MIX_PARAM.FILTER_OUT + f;
    if (f === 0) {
      makeRouteSelect(strip, name, ['FILTER 2', 'MAIN', 'DIRECT', 'NONE'],
        () => pageLaw.filter1RouteEntry(host.getParam(PARAM_ID.FILTER_SERIES), host.getParam(outId)),
        (i, at) => host.filter1RouteInput(i, at), [PARAM_ID.FILTER_SERIES, outId]);
    } else {
      makeRouteSelect(strip, name, ['MAIN', 'DIRECT', 'NONE'], () => pageLaw.menuIndex(host.getParam(outId)), (i, at) => host.pickParam(outId, i, at), [outId]);
    }
    const top = pgEl('div', 'pg-strip-top');
    const cv = pgEl('canvas', 'pg-strip-flt');
    cv.width = 120;
    cv.height = 44;
    cv.title = 'Drag: cutoff and resonance';
    top.appendChild(cv);
    strip.appendChild(top);
    pgBindFilterDrag(cv, host, () => f);
    filterCanvases.push({ cv, strip, f });
    makeSends(strip, pageLaw.filterChannel(f));
    const { bottom, knobs } = makeBottom(strip);
    mountParamKnob(knobs, pageLaw.filterParam(f, 6), { label: 'MIX', size: 34, color: UI_THEME.sig, format: pctFmt });
    pgMountVFader(ctx, bottom, MIX_PARAM.FILTER_LEVEL + f, { ticks: AUX_TICKS, color: UI_THEME.sig });
  }

  // BUS 1 / BUS 2
  beginGroup('out', 'BUSES & OUTPUTS', false);
  for (let b = 0; b < 2; b++) {
    const name = `BUS ${b + 1}`;
    const strip = makeStrip(name, 'bus', null);
    const outId = MIX_PARAM.BUS_OUT + b;
    makeRouteSelect(strip, name, ['MAIN', 'DIRECT'], () => pageLaw.menuIndex(host.getParam(outId)), (i, at) => host.pickParam(outId, i, at), [outId]);
    const { bottom } = makeBottom(strip);
    pgMountVFader(ctx, bottom, MIX_PARAM.BUS_LEVEL + b, { ticks: AUX_TICKS, color: UI_THEME.ink2 });
  }
  {
    const strip = makeStrip('MAIN', 'out', null);
    strip.appendChild(pgEl('div', 'pg-strip-note', 'Through the FX rack, then this fader.'));
    const { bottom } = makeBottom(strip);
    pgMountVFader(ctx, bottom, MIX_PARAM.MAIN_LEVEL, { ticks: OUT_TICKS, color: UI_THEME.alert });
  }
  {
    const strip = makeStrip('DIRECT', 'out', null);
    strip.appendChild(pgEl('div', 'pg-strip-note', 'Skips filters and FX.'));
    const { bottom } = makeBottom(strip);
    pgMountVFader(ctx, bottom, MIX_PARAM.DIRECT_LEVEL, { ticks: OUT_TICKS, color: UI_THEME.alert });
  }

  // A filter nothing is routed to stays dimmed, as in the reference synth
  const drawFilters = pgOncePerFrame(() => {
    filterCanvases.forEach(({ cv, strip, f }) => {
      strip.classList.toggle('is-idle', !host.pageView('fed', f));
      pgDrawFilter(cv, host, f, true);
    });
  });
  pgEachFilterParam((id) => registerSync(id, drawFilters));
  for (let c = 0; c < 5; c++) {
    registerSync(pgRouteParam(c), drawFilters);
    registerSync(pgEnableParam(c), drawFilters);
    registerSync(MIX_PARAM.BALANCE + c, drawFilters);
  }
  registerSync(PARAM_ID.SUB_DIRECT_OUT, drawFilters);
  registerSync(PARAM_ID.FILTER_SERIES, drawFilters);
  host.on('view', drawFilters);
  drawFilters();
  // Folded group header: each strip's name and level readout, or OFF
  const stripLine = (strip) => {
    const v = strip.querySelector('.pg-vfader-val');
    const name = strip.dataset.channel || '';
    return strip.classList.contains('is-off') ? `${name} OFF` : `${name} ${v ? v.textContent.trim() : ''}`;
  };
  mountCardsWhenPhone(() => {
    groups.forEach(({ g, head, body, key, title, open }) => {
      if (g.classList.contains('is-collapsible')) return;
      hscrollStrip(body, '.pg-strip.is-focus');
      makeCollapsible(g, head, body, {
        id: `mix-${key}`,
        title,
        defaultOpen: open,
        summary: () => [...body.querySelectorAll('.pg-strip')].map(stripLine).join(' · '),
      });
      g.addEventListener('card-toggle', (e) => {
        if (e.target === g && e.detail && e.detail.open) drawFilters();
      });
    });
  });
  return { el: card, draw: drawFilters };
}

// ---- MATRIX page: rows are Rust params; edits, curves and graphs are Rust ops (crates/wasm/src/matrix.rs) ----

// Horizontal slider with relative drag; vertical swipes still scroll the page.
function pgMountSlider(ctx, parent, id, opts) {
  const { host, registerSync } = ctx;
  const meta = PARAM_META[id];
  const el = pgEl('div', 'pg-slider' + (meta.min < 0 ? ' is-bipolar' : ''));
  el.tabIndex = 0;
  el.setAttribute('role', 'slider');
  el.setAttribute('aria-label', opts.label);
  el.setAttribute('aria-valuemin', String(meta.min));
  el.setAttribute('aria-valuemax', String(meta.max));
  el.title = `${opts.label}: drag sideways, double-tap to reset`;
  const fill = pgEl('div', 'pg-slider-fill');
  const thumb = pgEl('div', 'pg-slider-thumb');
  const val = pgEl('span', 'pg-slider-val');
  el.appendChild(fill);
  el.appendChild(thumb);
  el.appendChild(val);
  parent.appendChild(el);
  const render = () => {
    const v = host.getParam(id);
    const view = pageLaw.sliderView(id, v);
    if (!view) return;
    fill.style.left = view.left;
    fill.style.width = view.width;
    thumb.style.left = view.thumb;
    val.textContent = view.text;
    el.setAttribute('aria-valuenow', String(v));
  };
  pgBindControl(ctx, el, PAGE_CONTROL.SLIDER, id, { x: true, scrolls: true, resetKeys: true, onReset: () => host.resetParam(id) });
  registerSync(id, render);
  render();
  return el;
}

// Curve thumbnail (drawn by the Rust engine): drag up / down to bend, double-tap opens the curve editor. Grey =
// linear (bypassed).
function pgMountCurve(ctx, parent, id, label, slot, aux) {
  const { host, registerSync } = ctx;
  const el = pgEl('div', 'pg-curve');
  el.tabIndex = 0;
  el.setAttribute('role', 'slider');
  el.setAttribute('aria-label', label);
  el.setAttribute('aria-valuemin', '-1');
  el.setAttribute('aria-valuemax', '1');
  el.title = `${label}: drag up or down, double-tap to edit the curve`;
  el.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true"><path fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/></svg>';
  const path = el.querySelector('path');
  parent.appendChild(el);
  const render = () => {
    const view = host.pageView('curve', slot, aux ? 1 : 0);
    if (!view) return;
    path.setAttribute('d', view.d);
    el.classList.toggle('is-linear', view.linear);
    el.setAttribute('aria-valuenow', String(host.getParam(id)));
    el.setAttribute('aria-valuetext', view.text);
  };
  el.style.touchAction = 'none';
  pgBindControl(ctx, el, PAGE_CONTROL.BEND, id, { onReset: () => pgOpenCurveEditor(ctx, slot, aux, id) });
  registerSync(id, render);
  render();
  return render;
}

// Custom curve editor of matrix row `slot` (aux: its aux curve): points, RISE / FALL slew, LINK and, for the
// source curve, DELAY. The Rust engine edits the curve and draws it (crates/dsp/src/curve_edit.rs).
let pgCurveOverlay = null;
function pgOpenCurveEditor(ctx, slot, aux, crvId) {
  const { host } = ctx;
  if (pgCurveOverlay) pgCurveOverlay.close();
  const target = host.curveTargetOfRow(slot, aux);
  const ov = pgEl('div', 's2-overlay');
  const box = pgEl('div', 's2-overlay-box pg-curve-box');
  const head = pgEl('div', 's2-panel-head');
  head.appendChild(pgEl('span', 's2-panel-title', `MATRIX ${slot + 1} · ${aux ? 'AUX' : 'SOURCE'} CURVE`));
  box.appendChild(head);
  const editor = mountCurveEditor(box, host, target, { label: 'Custom curve: double-click adds or removes a point, drag a point or the middle of a segment, Alt bends every segment' });
  const fields = pgEl('div', 'pg-curve-fields');
  box.appendChild(fields);
  const syncers = [];
  const toggle = (field, text, title) => {
    const b = pgEl('button', 's2-toggle is-cyan', text);
    b.type = 'button';
    b.title = title;
    b.addEventListener('click', () => {
      const f = host.curveFields(target);
      host.curveFieldSet(target, field, f.length && f[2 * field] >= 0.5 ? 0 : 1, true);
    });
    fields.appendChild(b);
    syncers.push((f) => {
      const on = !!f.length && f[2 * field] >= 0.5;
      b.classList.toggle('is-active', on);
      b.setAttribute('aria-pressed', on ? 'true' : 'false');
    });
  };
  const knob = (field, text) => {
    const w = pgEl('label', 'pg-curve-field');
    w.appendChild(pgEl('span', 's2-micro-lbl', text));
    const r = pgEl('input');
    r.type = 'range';
    r.min = '0';
    r.max = '1';
    r.step = 'any';
    r.setAttribute('aria-label', text);
    const out = pgEl('span', 'pg-curve-val');
    r.addEventListener('pointerdown', () => host.curveFieldMark());
    r.addEventListener('keydown', () => host.curveFieldMark());
    r.addEventListener('input', () => host.curveFieldSet(target, field, Number(r.value), 'mark'));
    w.appendChild(r);
    w.appendChild(out);
    fields.appendChild(w);
    syncers.push((f) => {
      if (f.length && document.activeElement !== r) r.value = String(f[2 * field + 1]);
      out.textContent = host.curveFieldText(target, field);
    });
  };
  toggle(CURVE_FIELD.on, 'CURVE ON', 'Play the drawn curve instead of the CRV bend');
  knob(CURVE_FIELD.rise, 'RISE');
  knob(CURVE_FIELD.fall, 'FALL');
  toggle(CURVE_FIELD.link, 'LINK', 'FALL follows RISE');
  if (!aux) {
    knob(CURVE_FIELD.delay, 'DELAY');
    toggle(CURVE_FIELD.sync, 'BPM', 'DELAY in beats');
  }
  const btns = pgEl('div', 'pg-curve-btns');
  const btn = (text, title, fn) => {
    const b = pgEl('button', 's2-toggle', text);
    b.type = 'button';
    b.title = title;
    b.addEventListener('click', fn);
    btns.appendChild(b);
    return b;
  };
  btn('INIT GRAPH', 'Back to the straight diagonal', () => editor.init());
  btn('LINEAR CRV', 'Reset the CRV bend to linear', () => host.setParam(crvId, 0, true));
  const sync = () => {
    const f = host.curveFields(target);
    syncers.forEach((fn) => fn(f));
  };
  let unsub = () => {};
  const close = () => {
    unsub();
    editor.destroy();
    ov.remove();
    pgCurveOverlay = null;
  };
  const done = btn('DONE', 'Close the curve editor', close);
  done.classList.add('s2-map-done');
  box.appendChild(btns);
  ov.appendChild(box);
  ov.addEventListener('click', (e) => {
    if (e.target === ov) close();
  });
  ov.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') close();
  });
  document.body.appendChild(ov);
  unsub = host.on('view', sync);
  pgCurveOverlay = { close };
  sync();
  editor.draw();
  done.focus();
}

export function buildMatrixPage(ctx) {
  const { host, registerSync } = ctx;
  const card = pgEl('section', 's2-panel s2-matrix-panel pg-mtx-panel');
  card.dataset.section = 'matrix';

  const slotIds = (s) => [0, 1, 2, 3, 4, 5, 6, 7].map((k) => matrixParam(s, k)).concat([matrixOutputParam(s), matrixAuxCurveParam(s)]);
  const slotUsed = (s) => host.matrixCall('mod_slot_used', [s]) === 1;
  const added = new Set();
  const expanded = new Set();

  const head = pgEl('div', 'pg-mtx-head');
  const cols = [
    ['', 'num'], ['SOURCE', 'src'], ['CRV', 'crv'], ['AMOUNT', 'amt'], ['POL', 'pol'], ['DESTINATION', 'dst'], ['OUT', 'out'],
    ['AUX SOURCE', 'aux'], ['INV', 'inv'], ['CRV', 'acrv'], ['OUTPUT', 'outp'], ['', 'byp'], ['', 'del'],
  ];
  cols.forEach(([t, k]) => head.appendChild(pgEl('span', `pg-mtx-h pg-mtx-c-${k}`, t)));
  const menuSel = pgEl('select', 's2-select pg-mtx-menu');
  menuSel.setAttribute('aria-label', 'Matrix menu');
  const flagOpts = {};
  [
    ['', 'MENU ▾'], ['src', 'Sort by Source'], ['dst', 'Sort by Destination'], ['vib', 'Create Vibrato (unused LFO → Pitch via Wheel)'],
    ['bake', 'Apply and Delete Macros'],
    ['clear', 'Remove empty rows'], ['lock', 'Lock Matrix'], ['limitDepth', 'Limit Mod depth on drop'], ['exprYBi', 'MPE Expr Y acts bi-directional'],
  ].forEach(([v, t]) => {
    const o = pgEl('option', '', t);
    o.value = v;
    if (v === 'lock' || v === 'limitDepth' || v === 'exprYBi') flagOpts[v] = [o, t];
    menuSel.appendChild(o);
  });
  const syncFlags = () => {
    Object.keys(flagOpts).forEach((k) => {
      const [o, t] = flagOpts[k];
      o.textContent = `${host.getMatrixFlag(k) ? '✓ ' : ''}${t}`;
    });
    card.classList.toggle('is-locked', host.getMatrixFlag('lock'));
  };
  const title = pgEl('span', 'pg-mtx-title');
  const bar = pgEl('div', 's2-panel-head pg-mtx-bar');
  bar.appendChild(title);
  bar.appendChild(menuSel);
  card.appendChild(bar);
  card.appendChild(head);

  const list = pgEl('div', 's2-matrix-list pg-mtx-list');
  const rows = [];

  const makeSel = (id, names, label, noneText) => {
    const sel = pgEl('select', 's2-select pg-mtx-sel');
    sel.setAttribute('aria-label', label);
    const option = ([v, t]) => {
      const o = pgEl('option', '', v === 0 ? noneText : t);
      o.value = String(v);
      return o;
    };
    let full = false;
    const fill = () => {
      if (full) return;
      full = true;
      const value = sel.value;
      sel.textContent = '';
      let group = null;
      names.forEach((e) => {
        if (e[2] && (!group || group.label !== e[2])) {
          group = pgEl('optgroup');
          group.label = e[2];
          sel.appendChild(group);
        }
        (e[2] ? group : sel).appendChild(option(e));
      });
      sel.value = value;
    };
    sel.addEventListener('pointerdown', fill);
    sel.addEventListener('focus', fill);
    sel.addEventListener('change', () => host.setParam(id, Number(sel.value), true));
    const sync = () => {
      const value = String(pageLaw.menuIndex(host.getParam(id)));
      if (!full) sel.replaceChildren(option(names.find((e) => String(e[0]) === value) || names[0]));
      sel.value = value;
    };
    registerSync(id, sync);
    sync();
    return sel;
  };
  const srcNames = MOD_SOURCE_NAMES.map((n, i) => [i, n]).filter((e, i) => i === 0 || e[1]);
  const dstNames = [[0, 'None']].concat(...MOD_DEST_GROUPS.map(([g, ids]) => ids.map((id) => [id, modDestName(id), g])));
  const iconBtn = (cls, label, svg) => {
    const b = pgEl('button', 's2-toggle pg-mtx-btn ' + cls);
    b.type = 'button';
    b.title = label;
    b.setAttribute('aria-label', label);
    b.innerHTML = svg;
    return b;
  };
  const cell = (row, k, child) => {
    const c = pgEl('div', `pg-mtx-c pg-mtx-c-${k}`);
    if (child) c.appendChild(child);
    row.appendChild(c);
    return c;
  };

  for (let s = 0; s < MOD_SLOT_COUNT; s++) {
    const n = s + 1;
    const [pSrc, pDst, pAmt, pBip, pByp, pAux, pCrv, pInv, pOut, pAuxCrv] = slotIds(s);
    const row = pgEl('div', 'pg-mtx-row');
    row.dataset.slot = String(s);

    const num = cell(row, 'num', pgEl('span', 'pg-mtx-num', String(n).padStart(2, '0')));
    num.title = 'Drag onto another row to move this one there';
    num.style.cursor = 'grab';
    num.style.touchAction = 'none';
    cell(row, 'src', makeSel(pSrc, srcNames, `Matrix ${n} source`, '— source —'));
    const drawCurve = pgMountCurve(ctx, cell(row, 'crv'), pCrv, `Matrix ${n} source curve`, s, false);
    pgMountSlider(ctx, cell(row, 'amt'), pAmt, { label: `Matrix ${n} amount`, reset: 0 });

    const pol = iconBtn('pg-mtx-pol', 'Polarity', '');
    pol.addEventListener('click', (e) => {
      host.pushUndo();
      host.toggleParam(pBip, e.timeStamp);
    });
    const syncPol = () => {
      const bi = pageLaw.isOn(host.getParam(pBip));
      pol.innerHTML = bi
        ? '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 12h18M7 8l-4 4 4 4M17 8l4 4-4 4" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>'
        : '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 12h16M15 7l5 5-5 5" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>';
      pol.title = bi ? 'Bi-directional (tap for unidirectional)' : 'Unidirectional (tap for bi-directional)';
      pol.setAttribute('aria-label', `Matrix ${n} polarity: ${bi ? 'bi-directional' : 'unidirectional'}`);
      pol.classList.toggle('is-active', bi);
      pol.classList.toggle('is-cyan', bi);
    };
    registerSync(pBip, syncPol);
    syncPol();
    cell(row, 'pol', pol);

    cell(row, 'dst', makeSel(pDst, dstNames, `Matrix ${n} destination`, '— destination —'));

    const graph = pgEl('canvas', 'pg-mtx-graph');
    graph.width = 56;
    graph.height = 32;
    graph.title = 'Modulation output shape';
    cell(row, 'out', graph);

    const more = pgEl('button', 's2-toggle pg-mtx-more', 'AUX');
    more.type = 'button';
    more.title = 'Aux source, invert, aux curve and output';
    more.addEventListener('click', () => {
      if (expanded.has(s)) expanded.delete(s);
      else expanded.add(s);
      syncRows();
    });
    cell(row, 'more', more);

    cell(row, 'aux', makeSel(pAux, srcNames, `Matrix ${n} aux source`, '— aux —'));
    const inv = iconBtn('pg-mtx-inv', `Matrix ${n} invert aux source`, '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M8 20V5M4 9l4-4 4 4M16 4v15M12 15l4 4 4-4" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>');
    inv.addEventListener('click', (e) => {
      host.pushUndo();
      host.toggleParam(pInv, e.timeStamp);
    });
    const syncInv = () => {
      const on = pageLaw.isOn(host.getParam(pInv));
      inv.classList.toggle('is-active', on);
      inv.classList.toggle('is-cyan', on);
      inv.setAttribute('aria-pressed', on ? 'true' : 'false');
    };
    registerSync(pInv, syncInv);
    syncInv();
    cell(row, 'inv', inv);
    const drawAuxCurve = pgMountCurve(ctx, cell(row, 'acrv'), pAuxCrv, `Matrix ${n} aux curve`, s, true);
    pgMountSlider(ctx, cell(row, 'outp'), pOut, { label: `Matrix ${n} output`, reset: 1 });

    const byp = iconBtn('pg-mtx-byp', `Bypass matrix row ${n}`, '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 16c4 0 4-8 8-8s4 8 8 8M5 5l14 14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/></svg>');
    byp.addEventListener('click', (e) => {
      host.pushUndo();
      host.toggleParam(pByp, e.timeStamp);
    });
    const syncByp = () => {
      const on = pageLaw.isOn(host.getParam(pByp));
      byp.classList.toggle('is-active', on);
      byp.classList.toggle('is-bypass', on);
      byp.setAttribute('aria-pressed', on ? 'true' : 'false');
      row.classList.toggle('is-bypassed', on);
    };
    registerSync(pByp, syncByp);
    syncByp();
    cell(row, 'byp', byp);

    const del = iconBtn('pg-mtx-del', `Remove matrix row ${n}`, '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/></svg>');
    del.addEventListener('click', () => {
      host.pushUndo();
      added.delete(s);
      expanded.delete(s);
      ctx.clearSlot(s);
      syncRows();
    });
    cell(row, 'del', del);

    const drawGraph = () => {
      const g = graph.getContext('2d');
      if (!g) return;
      const w = graph.width;
      const h = graph.height;
      g.clearRect(0, 0, w, h);
      const v = host.pageView('graph', s, w, h);
      if (!v.length) return;
      const G = PAGE_GRAPH;
      g.strokeStyle = uiTint(UI_THEME.ink, 0.18);
      g.lineWidth = 1;
      g.beginPath();
      g.moveTo(0, v[G.ZERO]);
      g.lineTo(w, v[G.ZERO]);
      g.stroke();
      g.beginPath();
      for (let i = G.HEAD; i < v.length; i += 2) g.lineTo(v[i], v[i + 1]);
      g.strokeStyle = v[G.DIM] ? uiTint(UI_THEME.ink3, 0.5) : MOD_SOURCE_COLORS[v[G.SRC]] || UI_THEME.mod;
      g.lineWidth = 2;
      g.stroke();
    };
    [pSrc, pAmt, pBip, pByp, pCrv, pOut].forEach((id) => registerSync(id, drawGraph));
    drawGraph();

    list.appendChild(row);
    const draw = () => {
      drawGraph();
      drawCurve();
      drawAuxCurve();
    };
    rows.push({ row, more, pAux, pOut, pAuxCrv, pInv, draw });
  }
  card.appendChild(list);

  const foot = pgEl('div', 'pg-mtx-foot');
  const addBtn = pgEl('button', 's2-toggle pg-mtx-add', '+ ADD MODULATION');
  addBtn.type = 'button';
  addBtn.addEventListener('click', () => {
    for (let s = 0; s < MOD_SLOT_COUNT; s++) {
      if (!slotUsed(s) && !added.has(s)) {
        added.add(s);
        syncRows();
        rows[s].row.scrollIntoView({ block: 'nearest' });
        return;
      }
    }
    if (ctx.showToast) ctx.showToast(`All ${MOD_SLOT_COUNT} matrix slots are in use`);
  });
  foot.appendChild(addBtn);
  foot.appendChild(pgEl('span', 'pg-mtx-hint', 'Dragging a source onto a knob adds its row here.'));
  card.appendChild(foot);

  function syncRows() {
    let used = 0;
    let shown = 0;
    for (let s = 0; s < MOD_SLOT_COUNT; s++) {
      const u = slotUsed(s);
      if (u) {
        used++;
        added.delete(s);
      }
      const show = u || added.has(s);
      if (show) shown++;
      const r = rows[s];
      r.row.style.display = show ? '' : 'none';
      const auxInUse = pageLaw.auxInUse(host.getParam(r.pAux), host.getParam(r.pOut), host.getParam(r.pAuxCrv), host.getParam(r.pInv));
      const open = expanded.has(s);
      r.row.classList.toggle('is-open', open);
      r.more.classList.toggle('is-active', open || auxInUse);
      r.more.classList.toggle('is-cyan', auxInUse);
      r.more.setAttribute('aria-expanded', open ? 'true' : 'false');
    }
    if (!shown) {
      added.add(0);
      rows[0].row.style.display = '';
    }
    title.textContent = `MOD MATRIX  ${used} / ${MOD_SLOT_COUNT}`;
    addBtn.disabled = used + added.size >= MOD_SLOT_COUNT;
    ctx.syncSourceBadges();
  }

  const sortRows = (key) => {
    host.matrixOp('mod_sort', [key === 'dst' ? 1 : 0], { undo: true, curves: true });
    added.clear();
    expanded.clear();
    syncRows();
  };
  const createVibrato = () => {
    host.matrixOp('mod_vibrato', [], { undo: true, curves: true }).then((r) => {
      if (r < 0) {
        if (ctx.showToast) ctx.showToast(r === -5 ? 'No unused LFO' : r === -7 ? 'The matrix is locked' : 'No free matrix slot');
        return;
      }
      expanded.add(r >> 4);
      syncRows();
      if (ctx.showToast) ctx.showToast(`LFO ${(r & 15) + 1} → Pitch (All), scaled by the Mod Wheel`);
    });
  };
  // Apply and Delete Macros: the knobs keep the macros' offsets, the macro rows go (Rust: mod_apply_macros)
  const applyMacros = () => {
    host.matrixOp('mod_apply_macros', [], { undo: true, curves: true }).then(() => {
      added.clear();
      expanded.clear();
      syncRows();
    });
  };
  // Drag a row by its number onto another row to move it there (Rust: mod_move)
  let rowDrag = null;
  list.addEventListener('pointerdown', (e) => {
    const num = e.target.closest && e.target.closest('.pg-mtx-num');
    if (!num) return;
    rowDrag = { pid: e.pointerId, from: Number(num.closest('.pg-mtx-row').dataset.slot) };
    e.preventDefault();
  });
  document.addEventListener('pointerup', (e) => {
    const d = rowDrag;
    rowDrag = null;
    if (!d || e.pointerId !== d.pid) return;
    const el = document.elementFromPoint(e.clientX, e.clientY);
    const target = el && el.closest ? el.closest('.pg-mtx-row') : null;
    const to = target ? Number(target.dataset.slot) : d.from;
    if (to === d.from) return;
    host.matrixOp('mod_move', [d.from, to], { undo: true, curves: true });
    added.clear();
    expanded.clear();
    syncRows();
  });
  menuSel.addEventListener('change', () => {
    const v = menuSel.value;
    menuSel.value = '';
    if (v === 'src' || v === 'dst') sortRows(v);
    else if (v === 'vib') createVibrato();
    else if (v === 'bake') applyMacros();
    else if (flagOpts[v]) {
      host.setMatrixFlag(v, !host.getMatrixFlag(v));
      syncFlags();
    } else if (v === 'clear') {
      added.clear();
      syncRows();
    }
  });

  // Opens row s with its curves and brings it into view (the control menu's Edit Curve)
  function reveal(s) {
    if (!rows[s]) return;
    expanded.add(s);
    syncRows();
    const row = rows[s].row;
    const still = window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    row.scrollIntoView({ block: 'center', behavior: still ? 'auto' : 'smooth' });
    row.classList.add('is-revealed');
    setTimeout(() => row.classList.remove('is-revealed'), 1500);
    const curve = row.querySelector('.pg-curve');
    if (curve) curve.focus({ preventScroll: true });
  }

  syncFlags();
  syncRows();
  // Which rows are used and what their graphs show are Rust reads
  host.on('view', () => {
    syncRows();
    rows.forEach((r) => {
      if (r.row.style.display !== 'none') r.draw();
    });
  });
  // The control menu's Edit Curve: the row opens and its source curve editor with it
  function editCurve(s) {
    reveal(s);
    pgOpenCurveEditor(ctx, s, false, slotIds(s)[6]);
  }
  return { el: card, sync: syncRows, reveal, editCurve };
}
