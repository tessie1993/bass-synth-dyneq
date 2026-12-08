// Assigning modulation on the page. A source (LFO or envelope tab, macro, module label, source chip) is dragged
// onto a control, or armed with its badge and the control tapped; a modulated control shows the selected source's
// ring and a depth handle. What is a destination, the depth a drop starts at, the ranges and the rows are the
// engine's (crates/wasm/src/matrix.rs, mod_assign.rs): this file moves pointers and paints the answers.

import { MOD_KNOBS, MOD_SOURCE_NAMES, isModDest, matrixParam, modDestName, modRowStride, modSourceColor } from './params.js';

const _MA_HOLD_MS = 350;
const _MA_DEST = '[data-param-id].is-mod-dest';
const _MA_PASS = '.mod-assign-bar, .app-nav, .nav-groups, .synth-subtabs, .card-head-toggle, .s2-mod-source';
const _MA_DEPTH_PX = 150;
const _MA_FINE = 10;

function _maEl(tag, cls, text) {
  const n = document.createElement(tag);
  if (cls) n.className = cls;
  if (text != null) n.textContent = text;
  return n;
}

function _maSameBuf(a, b) {
  if (a === b) return true;
  if (!a || !b || a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) if (!Object.is(a[i], b[i])) return false;
  return true;
}

const _maPct = (depth) => `${depth > 0 ? '+' : ''}${Math.round(depth * 100)} %`;

// opts: engine, root (the synth rack), matrixOp(fn, args, opts) resolving with the engine's result,
// matrixError(code) telling the user why the engine refused an edit, openKnobMenu(id, anchor),
// openSourceMenu(src, anchor), closeMenus(), toast(text)
export function createModAssign(opts) {
  const { engine, root, matrixOp, matrixError, openKnobMenu, openSourceMenu, closeMenus, toast } = opts;
  const body = document.body;
  const nameOf = (src) => MOD_SOURCE_NAMES[src] || `Source ${src}`;
  const elAt = (x, y) => document.elementFromPoint(x, y);

  // ---- A finger's long press opens no menu: the control's name (or a fader's value) is its menu button ----
  const lastDown = { type: '', at: 0 };
  window.addEventListener(
    'pointerdown',
    (e) => {
      lastDown.type = e.pointerType;
      lastDown.at = performance.now();
    },
    true,
  );
  const touchRecent = () => lastDown.type === 'touch' && performance.now() - lastDown.at < 2500;
  window.addEventListener(
    'contextmenu',
    (e) => {
      if (!e.isTrusted) return;
      if (e.pointerType ? e.pointerType !== 'touch' : !touchRecent()) return;
      const t = e.target;
      if (t instanceof Element && t.closest('input, textarea, select, [contenteditable="true"]')) return;
      e.preventDefault();
      e.stopImmediatePropagation();
    },
    true,
  );

  // The control whose menu a tap on `t` opens: a knob's name, a horizontal fader's name, a vertical fader's value
  // (touch only: a mouse click there types a value)
  function menuControlOf(t) {
    const label = t.closest('.knob-widget > .knob-label');
    if (label) return label.parentElement.querySelector(':scope > .knob-dial');
    const hname = t.closest('.s2-hfader-label');
    if (hname && hname.parentElement) return hname.parentElement.querySelector('.s2-hfader-track');
    const vval = t.closest('.pg-vfader-val');
    if (vval && vval.parentElement && touchRecent()) return vval.parentElement.querySelector('.pg-vfader-track');
    return null;
  }

  function openControlMenu(ctl) {
    const r = ctl.getBoundingClientRect();
    ctl.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: r.left + r.width / 2, clientY: r.top + r.height / 2 }));
  }

  // ---- Phone menus are sheets: swipe the head down (bottom sheet) or right (side sheet) to close ----
  const sheetMq = window.matchMedia ? window.matchMedia('(max-width: 599.98px), (max-width: 1099.98px) and (max-height: 520px) and (orientation: landscape)') : null;
  const sideMq = window.matchMedia ? window.matchMedia('(max-height: 520px) and (orientation: landscape)') : null;
  let sheetDrag = null;
  const sheetReset = (d) => {
    d.sheet.style.removeProperty('transform');
    d.sheet.style.removeProperty('transition');
  };
  document.addEventListener(
    'pointerdown',
    (e) => {
      sheetDrag = null;
      if (e.pointerType === 'mouse' || !sheetMq || !sheetMq.matches || !(e.target instanceof Element)) return;
      const head = e.target.closest('.s2-pop-head, .s2-knob-menu-title');
      const sheet = head && head.closest('.s2-knob-menu');
      if (!sheet) return;
      sheetDrag = { sheet, id: e.pointerId, x: e.clientX, y: e.clientY, side: !!(sideMq && sideMq.matches), on: false, d: 0 };
    },
    true,
  );
  document.addEventListener('pointermove', (e) => {
    const d = sheetDrag;
    if (!d || e.pointerId !== d.id) return;
    const along = d.side ? e.clientX - d.x : e.clientY - d.y;
    const across = d.side ? e.clientY - d.y : e.clientX - d.x;
    if (!d.on) {
      if (Math.abs(across) > 12 && Math.abs(across) > Math.abs(along)) sheetDrag = null;
      else if (along > 12) {
        d.on = true;
        d.sheet.style.transition = 'none';
      }
      if (!d.on) return;
    }
    d.d = Math.max(0, along);
    d.sheet.style.transform = d.side ? `translateX(${d.d}px)` : `translateY(${d.d}px)`;
  });
  const sheetEnd = (e) => {
    const d = sheetDrag;
    if (!d || e.pointerId !== d.id) return;
    sheetDrag = null;
    if (!d.on) return;
    const size = d.side ? d.sheet.offsetWidth : d.sheet.offsetHeight;
    sheetReset(d);
    if (e.type === 'pointerup' && d.d > Math.min(80, size / 3)) closeMenus();
  };
  document.addEventListener('pointerup', sheetEnd, true);
  document.addEventListener('pointercancel', sheetEnd, true);

  // ---- Selected source, rings and depth handles ----
  let selected = 0;
  let dirty = true;
  let lastBuf = null;
  let lastStates = null;
  let shownIds = new Set();
  let handles = new Map();
  let layoutRev = 0;
  let retryAt = 0;
  let depthDrag = null;
  const switches = [];

  function select(src) {
    if (selected === src) return;
    selected = src;
    for (let i = 0; i < sources.length; i++) {
      const on = sources[i].src === src;
      sources[i].el.classList.toggle('is-mod-selected', on);
    }
    dirty = true;
    refresh();
  }

  function invalidate() {
    dirty = true;
  }

  // Controls moved (page switch, card opened, resize): depth handles are placed again
  function relayout() {
    layoutRev++;
    dirty = true;
  }

  // Buttons and selectors that take modulation: the id may change with the page's selection (idOrFn)
  function markDest(el, idOrFn) {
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
    switches.push({ el, getId, apply, col: '' });
    return el;
  }

  function applySwitchIds() {
    for (let i = 0; i < switches.length; i++) switches[i].apply();
  }

  const hidden = (inst) => !!inst.el && inst.el.isConnected && inst.el.offsetParent === null;

  function ringOf(st, live) {
    const cur = live ? live.cur : NaN;
    if (!st) return { lo: live.lo, hi: live.hi, cur, active: false, neg: false, sel: false, olo: 0, ohi: 0 };
    if (!st.own) return { lo: st.otherLo, hi: st.otherHi, cur, active: false, neg: false, sel: false, olo: 0, ohi: 0 };
    const others = st.othersLive;
    return { lo: st.lo, hi: st.hi, cur, active: !st.bypassed, neg: st.negative, sel: true, olo: others ? st.otherLo : 0, ohi: others ? st.otherHi : 0 };
  }

  function handleOf(id, st) {
    if (!st) return null;
    const dest = modDestName(id);
    if (!st.own) {
      const label = `${dest}: ${st.others} other source${st.others === 1 ? '' : 's'}. Open the menu to pick one.`;
      return { own: false, off: false, label, value: 0, text: '', rev: layoutRev };
    }
    return { own: true, off: st.bypassed, label: `${nameOf(selected)} depth on ${dest}`, value: Math.round(st.depth * 100), text: _maPct(st.depth), rev: layoutRev };
  }

  // Called every frame: does nothing unless the engine's rings, the rows or the selection changed
  function refresh() {
    const buf = engine.getModViewBuffer();
    const states = engine.getKnobStates(selected);
    const now = performance.now();
    const moved = !_maSameBuf(buf, lastBuf);
    const changed = dirty || states !== lastStates;
    if (!changed && !moved && !(retryAt && now >= retryAt)) return;
    dirty = false;
    lastBuf = buf;
    lastStates = states;
    retryAt = 0;
    if (changed) {
      syncBadges();
      if (tipSrc) renderTip();
      if (arming) renderBar();
    }

    const live = new Map();
    engine.getModView().forEach((m) => live.set(m.id, m));
    const byDest = new Map();
    for (let i = 0; i < states.length; i++) byDest.set(states[i].dest, states[i]);
    if (depthDrag && depthDrag.state && depthDrag.src === selected) byDest.set(depthDrag.id, depthDrag.state);
    if (changed) handles = new Map();

    const ids = new Set(shownIds);
    live.forEach((_, id) => ids.add(id));
    byDest.forEach((_, id) => ids.add(id));
    const next = new Set();
    const color = modSourceColor(selected);
    let skipped = false;
    ids.forEach((id) => {
      const st = byDest.get(id) || null;
      const m = live.get(id) || null;
      const on = !!(st || m);
      const insts = MOD_KNOBS.get(id);
      if (!insts) return;
      if (on) next.add(id);
      const ring = on ? ringOf(st, m) : null;
      if (on && !handles.has(id)) handles.set(id, handleOf(id, st));
      const handle = on ? handles.get(id) : null;
      for (let i = 0; i < insts.length; i++) {
        const inst = insts[i];
        if (hidden(inst)) {
          skipped = true;
          next.add(id);
          continue;
        }
        inst.setModulation(ring, ring && ring.sel ? color : 'var(--mod-off)');
        if (inst.setModHandle) inst.setModHandle(handle);
      }
    });
    shownIds = next;
    if (skipped) retryAt = now + 400;

    for (let i = 0; i < switches.length; i++) {
      const w = switches[i];
      w.apply();
      const m = live.get(w.getId());
      const col = m && m.active ? (m.src < 0 ? 'var(--mod-mixed)' : modSourceColor(m.src)) : '';
      if (w.col === col) continue;
      w.col = col;
      w.el.classList.toggle('has-mod', !!col);
      if (col) w.el.style.setProperty('--mod-color', col);
      else w.el.style.removeProperty('--mod-color');
    }
  }

  window.addEventListener('resize', relayout);

  // ---- Sources: badge with the destination count, tooltip listing them ----
  // A tab (LFO, envelope, macro) selects its source when pressed; a module label (passive) only when it is dropped
  const sources = [];
  function registerSource(el, src, passive) {
    if (!el || !(src > 0)) return el;
    el.classList.add('s2-mod-source');
    el.dataset.modSrc = String(src);
    if (passive) el.dataset.modPassive = '1';
    el.style.setProperty('--src-color', modSourceColor(src));
    el.removeAttribute('title');
    el.setAttribute('aria-haspopup', 'menu');
    if (!/^(BUTTON|A|INPUT|SELECT|SUMMARY)$/.test(el.tagName)) {
      el.tabIndex = 0;
      el.setAttribute('role', 'button');
    }
    el.classList.toggle('is-mod-selected', src === selected);
    sources.push({ el, src, n: -1 });
    return el;
  }
  const sourceOf = (t) => (t instanceof Element ? t.closest('.s2-mod-source') : null);
  const srcId = (el) => Number(el.dataset.modSrc) || 0;
  const pressSelect = (el) => {
    if (el.dataset.modPassive !== '1') select(srcId(el));
  };

  function rowsOf(src) {
    const stride = modRowStride();
    const b = engine.matrixRead('mod_source_rows', [src], stride);
    const out = [];
    for (let i = 0; i + stride <= b.length; i += stride) out.push({ slot: b[i], dest: b[i + 1], bypassed: b[i + 2] >= 0.5, amount: b[i + 3] });
    return out;
  }

  function syncBadges() {
    const counts = engine.matrixRead('mod_source_counts');
    for (let i = 0; i < sources.length; i++) {
      const s = sources[i];
      const n = counts[s.src] || 0;
      if (n === s.n) continue;
      s.n = n;
      s.el.dataset.modBadge = n ? String(n) : '+';
      s.el.classList.toggle('has-dests', n > 0);
      const what = n ? `${n} destination${n === 1 ? '' : 's'}` : 'no destinations';
      s.el.setAttribute('aria-label', `${nameOf(s.src)}, ${what}. Drag onto a control, or open the menu, to assign.`);
    }
  }

  // The badge sits on the source's top right corner (styles/app.css .s2-mod-source::after); with a mouse it only
  // shows once the source has destinations
  const finePointer = window.matchMedia ? window.matchMedia('(pointer: fine)') : null;
  const coarsePointer = window.matchMedia ? window.matchMedia('(pointer: coarse)') : null;
  function onBadge(el, x, y) {
    if (finePointer && finePointer.matches && !el.classList.contains('has-dests')) return false;
    const r = el.getBoundingClientRect();
    if (coarsePointer && coarsePointer.matches) return x >= r.right - 30 && x <= r.right + 14 && y >= r.top - 18 && y <= r.top + 26;
    return x >= r.right - 20 && x <= r.right + 22 && y >= r.top - 12 && y <= r.top + 14;
  }

  const tip = _maEl('div', 'mod-tip');
  tip.setAttribute('role', 'tooltip');
  tip.hidden = true;
  body.appendChild(tip);
  let tipSrc = 0;
  let tipEl = null;
  let tipTimer = 0;

  function destLines(src, into) {
    const rows = rowsOf(src);
    for (let i = 0; i < rows.length; i++) {
      const line = _maEl('div', 'mod-tip-row' + (rows[i].bypassed ? ' is-off' : ''));
      line.appendChild(_maEl('span', 'mod-tip-name', modDestName(rows[i].dest)));
      line.appendChild(_maEl('span', 'mod-tip-val', _maPct(rows[i].amount)));
      into.appendChild(line);
    }
    return rows.length;
  }

  function renderTip() {
    tip.textContent = '';
    tip.style.setProperty('--src-color', modSourceColor(tipSrc));
    tip.appendChild(_maEl('div', 'mod-tip-head', nameOf(tipSrc)));
    if (!destLines(tipSrc, tip)) tip.appendChild(_maEl('div', 'mod-tip-empty', 'No destinations. Drag onto a control.'));
    const r = tipEl.getBoundingClientRect();
    tip.style.left = Math.max(6, Math.min(window.innerWidth - tip.offsetWidth - 6, r.left + r.width / 2 - tip.offsetWidth / 2)) + 'px';
    const below = r.bottom + 8;
    tip.style.top = (below + tip.offsetHeight > window.innerHeight - 6 ? r.top - 8 - tip.offsetHeight : below) + 'px';
  }

  function hideTip() {
    clearTimeout(tipTimer);
    tipSrc = 0;
    tipEl = null;
    tip.hidden = true;
  }

  document.addEventListener('pointerover', (e) => {
    if (e.pointerType !== 'mouse' || srcDrag || arming) return;
    const el = sourceOf(e.target);
    if (!el || el === tipEl) return;
    hideTip();
    tipEl = el;
    tipTimer = setTimeout(() => {
      if (tipEl !== el || !el.isConnected) return;
      tipSrc = srcId(el);
      tip.hidden = false;
      renderTip();
    }, 450);
  });
  document.addEventListener('pointerout', (e) => {
    if (!tipEl) return;
    const to = e.relatedTarget instanceof Element ? e.relatedTarget : null;
    if (!to || !tipEl.contains(to)) hideTip();
  });
  document.addEventListener('scroll', hideTip, true);

  // ---- Making a row ----
  function flash(dest) {
    const insts = MOD_KNOBS.get(dest) || [];
    for (let i = 0; i < insts.length; i++) {
      const el = insts[i].el;
      if (!el) continue;
      el.classList.add('is-mod-new');
      setTimeout(() => el.classList.remove('is-mod-new'), 900);
    }
  }

  // Resolves with the row's slot, negative when the engine refused it
  function assign(src, dest) {
    return matrixOp('mod_assign', [src, dest], { undo: true }).then((slot) => {
      if (slot < 0) return slot;
      select(src);
      dirty = true;
      flash(dest);
      toast(`${nameOf(src)} → ${modDestName(dest)}`);
      return slot;
    });
  }

  function dropTargetAt(x, y) {
    applySwitchIds();
    const el = elAt(x, y);
    return el && el.closest ? el.closest(_MA_DEST) : null;
  }

  function setHighlight(src, on) {
    if (on) body.style.setProperty('--drag-color', modSourceColor(src));
    else body.style.removeProperty('--drag-color');
    root.classList.toggle('is-dragging-source', on);
    body.classList.toggle('s2-dragging-mod', on);
  }

  // ---- Drag a source onto a control ----
  function navTabAt(x, y) {
    const el = elAt(x, y);
    return el && el.closest ? el.closest('.app-nav .synth-subtab-btn, .app-nav .nav-group-btn') : null;
  }

  // Nav tabs and collapsed card heads spring open under a held source
  function springAt(x, y) {
    const tab = navTabAt(x, y);
    if (tab) return tab.classList.contains('is-active') ? null : tab;
    const el = elAt(x, y);
    const head = el && el.closest ? el.closest('.card-head-toggle') : null;
    const card = head && head.closest('.is-collapsible');
    return card && card.classList.contains('is-collapsed') ? head : null;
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
    let el = elAt(x, y);
    while (el && el !== body && el !== document.documentElement) {
      if (el.scrollHeight > el.clientHeight + 1) {
        const oy = getComputedStyle(el).overflowY;
        if (oy === 'auto' || oy === 'scroll') return el;
      }
      el = el.parentElement;
    }
    return document.scrollingElement || document.documentElement;
  }

  let srcDrag = null;
  let suppressClickEl = null;
  let badgeTapEl = null;
  let badgeTapTouch = false;
  let lastTouchDown = 0;

  function startSourceDrag(d) {
    d.picked = true;
    d.px = d.x;
    d.py = d.y;
    suppressClickEl = d.el;
    try {
      if (d.type === 'touch' && navigator.vibrate) navigator.vibrate(10);
    } catch (_) {}
    closeMenus();
    hideTip();
    const g = _maEl('div', 's2-drag-ghost', nameOf(d.src));
    g.style.setProperty('--chip-color', modSourceColor(d.src));
    body.appendChild(g);
    d.ghost = g;
    d.el.classList.add('is-drag-origin');
    setHighlight(d.src, true);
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
      body.classList.toggle('mod-drop-ok', !!t);
    }
    const tab = springAt(d.x, d.y);
    if (tab !== d.tab) {
      if (d.tab) d.tab.classList.remove('is-drag-hover');
      clearTimeout(d.tabTimer);
      d.tab = tab;
      if (tab) {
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
    body.classList.remove('mod-drop-ok');
    if (d.picked) setHighlight(d.src, false);
    if (!drop || !d.picked || !d.moved) return;
    const t = dropTargetAt(d.x, d.y);
    const dest = t ? Number(t.dataset.paramId) : 0;
    if (dest) assign(d.src, dest);
  }

  // ---- Assign mode: arm a source, then tap a control ----
  const bar = _maEl('div', 'mod-assign-bar');
  bar.setAttribute('role', 'status');
  bar.setAttribute('aria-live', 'polite');
  bar.hidden = true;
  const barText = _maEl('div', 'mod-assign-text');
  const barList = _maEl('div', 'mod-assign-list');
  const barCancel = _maEl('button', 'mod-assign-cancel', 'Cancel');
  barCancel.type = 'button';
  bar.appendChild(barText);
  bar.appendChild(barCancel);
  bar.appendChild(barList);
  body.appendChild(bar);
  let arming = null;
  let armedUntil = 0;

  function renderBar() {
    bar.style.setProperty('--src-color', modSourceColor(arming.src));
    bar.style.top = viewBand().top + 6 + 'px';
    barText.textContent = `${nameOf(arming.src)}: tap a highlighted control`;
    barList.textContent = '';
    barList.hidden = !destLines(arming.src, barList);
  }

  function startAssign(src) {
    if (!(src > 0)) return;
    cancelAssign();
    endSourceDrag(false);
    closeMenus();
    hideTip();
    select(src);
    arming = { src, down: null };
    applySwitchIds();
    setHighlight(src, true);
    body.classList.add('mod-assigning');
    bar.hidden = false;
    renderBar();
  }

  function cancelAssign() {
    if (!arming) return;
    setHighlight(arming.src, false);
    arming = null;
    armedUntil = performance.now() + 400;
    body.classList.remove('mod-assigning');
    bar.hidden = true;
  }

  barCancel.addEventListener('click', cancelAssign);

  function armTap(target) {
    const src = arming.src;
    const w = target instanceof Element ? target.closest(_MA_DEST) : null;
    cancelAssign();
    if (w) assign(src, Number(w.dataset.paramId));
  }

  // ---- Depth: the handle at the top left of a modulated knob, or Alt-drag on the knob ----
  const depthTip = _maEl('div', 'mod-depth-tip');
  depthTip.setAttribute('role', 'status');
  depthTip.hidden = true;
  body.appendChild(depthTip);
  let depthTipTimer = 0;

  const stateOf = (id) => (depthDrag && depthDrag.id === id && depthDrag.state) || engine.getKnobStates(selected).find((s) => s.dest === id) || null;
  const amountOf = (st) => (st && st.own ? engine.getParam(matrixParam(st.slot, 2)) : 0);

  function showDepthTip(id, anchor, text) {
    clearTimeout(depthTipTimer);
    const parts = String(text || '').split('\t');
    if (!parts[0]) return;
    depthTip.textContent = '';
    depthTip.style.setProperty('--src-color', modSourceColor(selected));
    depthTip.appendChild(_maEl('div', 'mod-depth-head', `${nameOf(selected)} → ${modDestName(id)}`));
    depthTip.appendChild(_maEl('div', 'mod-depth-val', parts[0]));
    if (parts[1]) depthTip.appendChild(_maEl('div', 'mod-depth-range', parts[1]));
    depthTip.hidden = false;
    const r = anchor.getBoundingClientRect();
    depthTip.style.left = Math.max(6, Math.min(window.innerWidth - depthTip.offsetWidth - 6, r.left + r.width / 2 - depthTip.offsetWidth / 2)) + 'px';
    const above = r.top - 10 - depthTip.offsetHeight;
    depthTip.style.top = (above < 6 ? r.bottom + 10 : above) + 'px';
  }

  function hideDepthTip(after) {
    clearTimeout(depthTipTimer);
    depthTipTimer = setTimeout(() => {
      depthTip.hidden = true;
    }, after || 0);
  }

  function sendDepth(d) {
    if (d.busy) {
      d.queued = true;
      return;
    }
    if (!d.began) {
      d.began = true;
      engine.gestureBegin();
    }
    d.busy = true;
    engine.modDepthDrag(d.src, d.id, d.depth).then(
      (r) => {
        d.busy = false;
        if (r.slot < 0) {
          if (!d.failed) matrixError(r.slot);
          d.failed = true;
        } else {
          d.state = r.state;
          if (depthDrag === d) showDepthTip(d.id, d.anchor, r.text);
        }
        dirty = true;
        if (d.queued) {
          d.queued = false;
          sendDepth(d);
        } else if (d.ended) finishDepth(d);
        else refresh();
      },
      () => {
        d.busy = false;
        if (d.ended) finishDepth(d);
      },
    );
  }

  function finishDepth(d) {
    if (d.began) engine.gestureEnd();
    if (depthDrag === d) depthDrag = null;
    body.classList.remove('mod-depth-dragging');
    hideDepthTip(700);
    dirty = true;
    refresh();
  }

  function startDepth(e, id, anchor) {
    const st = stateOf(id);
    if (depthDrag) return;
    closeMenus();
    hideTip();
    depthDrag = { id, src: selected, pid: e.pointerId, y: e.clientY, depth: amountOf(st), state: st && st.own ? st : null, anchor, moved: false, busy: false, queued: false, began: false, ended: false, failed: false };
    try {
      anchor.setPointerCapture(e.pointerId);
    } catch (_) {}
    body.classList.add('mod-depth-dragging');
    if (st && st.own) showDepthTip(id, anchor, engine.modDepthText(selected, id) || _maPct(st.depth));
  }

  function moveDepth(e) {
    const d = depthDrag;
    const dy = d.y - e.clientY;
    if (!d.moved && Math.abs(dy) < 3) return;
    d.moved = true;
    d.y = e.clientY;
    const next = Math.max(-1, Math.min(1, d.depth + dy / (_MA_DEPTH_PX * (e.shiftKey ? _MA_FINE : 1))));
    if (next === d.depth) return;
    d.depth = next;
    sendDepth(d);
  }

  function endDepth() {
    const d = depthDrag;
    if (!d || d.ended) return;
    d.ended = true;
    try {
      d.anchor.releasePointerCapture(d.pid);
    } catch (_) {}
    if (!d.busy) finishDepth(d);
  }

  function resetDepth(id) {
    return matrixOp('mod_depth_reset', [selected, id], { undo: true }).then((r) => {
      dirty = true;
      return r;
    });
  }

  function togglePolarity(id) {
    const st = stateOf(id);
    if (!st || !st.own) return;
    const p = matrixParam(st.slot, 3);
    engine.setParam(p, engine.getParam(p) >= 0.5 ? 0 : 1, true);
  }

  function handleDown(e, handle) {
    const w = handle.closest('[data-param-id]');
    const id = w ? Number(w.dataset.paramId) : 0;
    if (!id) return;
    e.preventDefault();
    e.stopPropagation();
    const st = stateOf(id);
    if (!st || !st.own) {
      openKnobMenu(id, handle);
      return;
    }
    if (e.ctrlKey || e.metaKey) resetDepth(id);
    else startDepth(e, id, handle);
  }

  function stepDepth(id, handle, dir, fine) {
    const st = stateOf(id);
    if (!st || !st.own) return;
    const depth = Math.max(-1, Math.min(1, amountOf(st) + dir * (fine ? 0.001 : 0.01)));
    engine.pushUndo();
    engine.modDepthDrag(selected, id, depth).then((r) => {
      dirty = true;
      if (r.slot >= 0) {
        showDepthTip(id, handle, r.text);
        hideDepthTip(1200);
      }
    });
  }

  // ---- One set of listeners for every source, control and handle ----
  const passes = (t) => t instanceof Element && !!t.closest(_MA_PASS);

  document.addEventListener(
    'pointerdown',
    (e) => {
      const t = e.target;
      if (!(t instanceof Element)) return;
      if (arming) {
        if (passes(t)) return;
        e.preventDefault();
        e.stopPropagation();
        arming.down = { id: e.pointerId, x: e.clientX, y: e.clientY, target: t };
        return;
      }
      if (e.pointerType === 'mouse' && e.button !== 0) return;
      const handle = t.closest('.knob-mod-handle');
      if (handle) {
        handleDown(e, handle);
        return;
      }
      if (!e.altKey || !selected) return;
      const dial = t.closest('.knob-dial');
      const w = dial ? dial.closest(_MA_DEST) : null;
      if (!w) return;
      e.preventDefault();
      e.stopPropagation();
      const id = Number(w.dataset.paramId);
      if (e.shiftKey) togglePolarity(id);
      else startDepth(e, id, dial);
    },
    true,
  );

  document.addEventListener('pointerdown', (e) => {
    const el = sourceOf(e.target);
    if (!el) return;
    if (e.pointerType === 'mouse' && e.button !== 0) return;
    const src = srcId(el);
    if (arming && arming.src !== src) cancelAssign();
    hideTip();
    if (srcDrag) endSourceDrag(false);
    suppressClickEl = null;
    badgeTapEl = null;
    if (e.pointerType === 'touch') lastTouchDown = performance.now();
    if (onBadge(el, e.clientX, e.clientY)) {
      badgeTapEl = el;
      badgeTapTouch = e.pointerType === 'touch';
      return;
    }
    pressSelect(el);
    if (e.altKey) return;
    const d = { el, src, id: e.pointerId, type: e.pointerType, x0: e.clientX, y0: e.clientY, x: e.clientX, y: e.clientY, picked: false, moved: false };
    // A mouse picks the source up by moving; a finger or pen by holding still first (moving sooner scrolls)
    if (e.pointerType !== 'mouse') {
      d.timer = setTimeout(() => {
        if (srcDrag === d && !d.picked) startSourceDrag(d);
      }, _MA_HOLD_MS);
    }
    srcDrag = d;
  });

  document.addEventListener('pointermove', (e) => {
    if (depthDrag && e.pointerId === depthDrag.pid && !depthDrag.ended) {
      e.preventDefault();
      moveDepth(e);
      return;
    }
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

  document.addEventListener(
    'pointerup',
    (e) => {
      if (arming && arming.down && arming.down.id === e.pointerId) {
        const down = arming.down;
        arming.down = null;
        e.stopPropagation();
        if (Math.hypot(e.clientX - down.x, e.clientY - down.y) < 12) armTap(down.target);
        return;
      }
      if (depthDrag && e.pointerId === depthDrag.pid) endDepth();
      if (srcDrag && e.pointerId === srcDrag.id) endSourceDrag(true);
    },
    true,
  );

  document.addEventListener(
    'pointercancel',
    (e) => {
      if (arming && arming.down && arming.down.id === e.pointerId) arming.down = null;
      if (depthDrag && e.pointerId === depthDrag.pid) endDepth();
      if (srcDrag && e.pointerId === srcDrag.id) endSourceDrag(false);
    },
    true,
  );

  // Once a source is picked up, or a depth handle held, the finger drags it instead of scrolling the page
  document.addEventListener(
    'touchmove',
    (e) => {
      if (((srcDrag && srcDrag.picked) || depthDrag) && e.cancelable) e.preventDefault();
    },
    { passive: false },
  );

  document.addEventListener(
    'click',
    (e) => {
      const t = e.target;
      if (!(t instanceof Element)) return;
      if ((arming || performance.now() < armedUntil) && !passes(t)) {
        e.stopPropagation();
        e.preventDefault();
        return;
      }
      if (t.closest('.knob-mod-handle')) {
        e.stopPropagation();
        return;
      }
      const ctl = menuControlOf(t);
      if (ctl) {
        e.stopPropagation();
        e.preventDefault();
        openControlMenu(ctl);
        return;
      }
      const el = sourceOf(t);
      if (!el) return;
      if (suppressClickEl === el) {
        suppressClickEl = null;
        e.stopImmediatePropagation();
        e.preventDefault();
        return;
      }
      if (badgeTapEl === el) {
        badgeTapEl = null;
        e.stopImmediatePropagation();
        e.preventDefault();
        // A finger gets the source's menu (its first action is "Assign to a control"); a mouse arms at once
        if (badgeTapTouch) openSourceMenu(srcId(el), el);
        else startAssign(srcId(el));
        return;
      }
      pressSelect(el);
    },
    true,
  );

  document.addEventListener('dragstart', (e) => {
    if (sourceOf(e.target)) e.preventDefault();
  });

  let lastMenu = { id: 0, at: 0 };

  // Control and source menus: right-click, long-press (the knob sends a contextmenu event), Menu key, Shift+F10
  document.addEventListener('contextmenu', (e) => {
    const t = e.target;
    if (depthDrag) endDepth();
    if (e.defaultPrevented || !(t instanceof Element)) return;
    const s = sourceOf(t);
    if (s) {
      e.preventDefault();
      if (e.pointerType === 'touch' || performance.now() - lastTouchDown < 1500) return;
      if (srcDrag) endSourceDrag(false);
      hideTip();
      openSourceMenu(srcId(s), s);
      return;
    }
    const w = t.closest('[data-param-id]');
    const id = w ? Number(w.dataset.paramId) : 0;
    if (!(id > 0) || !(w.classList.contains('knob-widget') || isModDest(id))) return;
    e.preventDefault();
    // A long press can bring both the knob's own event and the browser's: one menu
    const now = performance.now();
    if (lastMenu.id === id && now - lastMenu.at < 800) return;
    lastMenu = { id, at: now };
    openKnobMenu(id, w.querySelector('.knob-dial') || w);
  });

  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') {
      if (arming) cancelAssign();
      if (srcDrag) endSourceDrag(false);
      hideTip();
      return;
    }
    const t = e.target;
    if (!(t instanceof Element)) return;
    const menuKey = e.key === 'ContextMenu' || (e.key === 'F10' && e.shiftKey);
    const activate = e.key === 'Enter' || e.key === ' ';
    const handle = t.closest('.knob-mod-handle');
    if (handle) {
      const w = handle.closest('[data-param-id]');
      const id = w ? Number(w.dataset.paramId) : 0;
      const dir = e.key === 'ArrowUp' || e.key === 'ArrowRight' ? 1 : e.key === 'ArrowDown' || e.key === 'ArrowLeft' ? -1 : 0;
      if (!id || !(dir || activate || menuKey)) return;
      e.preventDefault();
      e.stopPropagation();
      if (dir) stepDepth(id, handle, dir, e.shiftKey);
      else openKnobMenu(id, handle);
      return;
    }
    if (activate && !arming) {
      const ctl = menuControlOf(t);
      if (ctl && t.classList.contains('knob-label')) {
        e.preventDefault();
        e.stopPropagation();
        openControlMenu(ctl);
        return;
      }
    }
    if (arming && activate) {
      const w = t.closest(_MA_DEST);
      if (w) {
        e.preventDefault();
        e.stopPropagation();
        armTap(w);
      }
      return;
    }
    const s = sourceOf(t);
    if (s && s === t && activate && s.getAttribute('role') === 'button') {
      e.preventDefault();
      if (s.dataset.modPassive === '1') openSourceMenu(srcId(s), s);
      else select(srcId(s));
      return;
    }
    if (!menuKey) return;
    const owner = s || t.closest('[data-param-id]');
    if (!owner) return;
    e.preventDefault();
    const r = t.getBoundingClientRect();
    lastTouchDown = 0;
    t.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: r.left + r.width / 2, clientY: r.top + r.height / 2 }));
  }, true);

  return {
    registerSource,
    markDest,
    select,
    selected: () => selected,
    assign,
    startAssign,
    cancelAssign,
    resetDepth,
    togglePolarity,
    invalidate,
    relayout,
    refresh,
    syncBadges,
    viewBand,
  };
}
