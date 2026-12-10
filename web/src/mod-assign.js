// Assigning modulation on the page. A source (LFO or envelope tab, macro, module label, source chip) is dragged
// onto a control, or armed and the control tapped; a control is lifted by its name and dropped on a macro; either
// end can be armed and stays armed across pages; the control and source sheets pick the other end from a list. A
// modulated control shows the selected source's ring and a depth handle. What is a destination, what a tap or a
// drop links, the depth a link starts at, the ranges and the rows are the Rust engine's (crates/wasm/src/matrix.rs,
// mod_assign.rs, crates/dsp/src/mod_link.rs): this file moves pointers and paints the answers.

import {
  MOD_DEST_GROUPS,
  MOD_SOURCE_NAMES,
  MOD_SOURCE_ORDER,
  NUM_MACROS,
  TELE,
  isModDest,
  macroParam,
  macroSource,
  matrixParam,
  modArmTap,
  modDestName,
  modRowStride,
  modSourceColor,
  modSourceGroup,
  modSourceIndex,
} from './web-audio.js';
import { MOD_KNOBS } from './ui-knob.js';
import { uiBox } from './ui-theme.js';
import { cardStore } from './ui-shell.js';

const _MA_HOLD_MS = 350;
const _MA_DEST = '[data-param-id].is-mod-dest';
const _MA_DEPTH_PX = 150;
// A finger lifts a control after holding its name this long without moving further than the slop
const _MA_LIFT_MS = 450;
const _MA_LIFT_SLOP = 10;
const _MA_FAMILY = ['', 'ENV', 'LFO', 'MACRO', 'PLAY', 'EQ', 'AUDIO'];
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

// opts: host, root (the synth rack), matrixOp(fn, args, opts) resolving with the Rust engine's result,
// matrixError(code) telling the user why the Rust engine refused an edit, openKnobMenu(id, anchor),
// openSourceMenu(src, anchor), closeMenus(), toast(text), showPopover(anchor, build(menu, rerender)) for the pickers
export function createModAssign(opts) {
  const { host, root, matrixOp, matrixError, openKnobMenu, openSourceMenu, closeMenus, toast, showPopover } = opts;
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
    tray.place();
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

  const hidden = (inst) => !!inst.el && inst.el.isConnected && !uiBox(inst.el).width;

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

  // Called every frame: does nothing unless the Rust engine's rings, the rows or the selection changed
  function refresh() {
    tray.tick();
    const buf = host.getModViewBuffer();
    const states = host.getKnobStates(selected);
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
    host.getModView().forEach((m) => live.set(m.id, m));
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
    // Every read before any write: a read after a ring write forces a layout per knob, every frame
    const gone = new Set();
    ids.forEach((id) => (MOD_KNOBS.get(id) || []).forEach((inst) => hidden(inst) && gone.add(inst)));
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
        if (gone.has(inst)) {
          skipped = true;
          next.add(id);
          continue;
        }
        inst.setModulation(ring, ring && ring.sel ? color : 'var(--mod-off)');
        if (inst.el) inst.el.classList.toggle('is-armed-linked', !!(arming && arming.kind === ARM_SOURCE && ring && ring.sel));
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
    const b = host.matrixRead('mod_source_rows', [src], stride);
    const out = [];
    for (let i = 0; i + stride <= b.length; i += stride) out.push({ slot: b[i], dest: b[i + 1], bypassed: b[i + 2] >= 0.5, amount: b[i + 3] });
    return out;
  }

  function syncBadges() {
    const counts = host.matrixRead('mod_source_counts');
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

  function flashSource(src) {
    for (let i = 0; i < sources.length; i++) {
      const el = sources[i].el;
      if (sources[i].src !== src || !el.isConnected) continue;
      el.classList.add('is-mod-new');
      setTimeout(() => el.classList.remove('is-mod-new'), 900);
    }
  }

  // A link from either end through the Rust engine (`fn` mod_link, mod_macro_drop, or mod_assign where the Rust engine has no
  // link call): one undo step only when a row was made. Resolves with the row's slot, negative when refused.
  function link(fn, args, src, dest) {
    const done = typeof host.modLink === 'function' ? host.modLink(fn, args, src, dest) : matrixOp('mod_assign', [src, dest], { undo: true }).then((slot) => ({ code: slot < 0 ? slot : slot + 1, slot, text: '' }));
    return done.then(({ code, slot, text }) => {
      if (code < 0) {
        matrixError(code);
        return code;
      }
      select(src);
      dirty = true;
      flash(dest);
      flashSource(src);
      const pair = `${nameOf(src)} → ${modDestName(dest)}`;
      const depth = String(text || '').split('\t')[0];
      notice(code > 0 ? (depth ? `${pair}  ${depth}` : pair) : `${pair}: already linked`, src, dest);
      if (arming) renderBar();
      return slot;
    });
  }

  // Resolves with the row's slot, negative when the Rust engine refused it
  function assign(src, dest) {
    return link('mod_link', [src, dest], src, dest);
  }

  // ---- Notice after a link: the pair, its depth, and Show (goes to the end that is not on screen and pulses both) ----
  const note = _maEl('div', 's2-toast mod-notice');
  note.setAttribute('role', 'status');
  note.setAttribute('aria-live', 'polite');
  const noteText = _maEl('span', 'mod-notice-text');
  const noteShow = _maEl('button', 'mod-notice-show', 'Show');
  noteShow.type = 'button';
  note.appendChild(noteText);
  note.appendChild(noteShow);
  body.appendChild(note);
  let noteTimer = 0;
  let notePair = null;
  function notice(text, src, dest) {
    clearTimeout(noteTimer);
    notePair = { src, dest };
    noteText.textContent = text;
    note.style.bottom = Math.max(0, window.innerHeight - Math.min(viewBand().bottom, tray.top())) + 12 + 'px';
    note.classList.add('is-on');
    noteTimer = setTimeout(() => note.classList.remove('is-on'), 5000);
  }
  noteShow.addEventListener('click', () => {
    note.classList.remove('is-on');
    if (notePair) showLink(notePair.src, notePair.dest);
  });

  const shown = (el) => !!el && el.isConnected && el.offsetParent !== null;
  // The element itself when it is on screen; a folded card around it is unfolded first
  function reach(el) {
    if (shown(el)) return el;
    const card = el && el.isConnected ? el.closest('.is-collapsible.is-collapsed') : null;
    const head = card && shown(card) ? card.querySelector('.card-head-toggle') : null;
    if (head) head.click();
    return shown(el) ? el : null;
  }
  function endOf(which, src, dest) {
    const els = which === 'dest' ? (MOD_KNOBS.get(dest) || []).map((k) => k.el) : sources.filter((x) => x.src === src && !x.el.closest('.mod-tray')).map((x) => x.el);
    for (let i = 0; i < els.length; i++) if (shown(els[i])) return els[i];
    for (let i = 0; i < els.length; i++) if (reach(els[i])) return els[i];
    return null;
  }
  // Steps through the page tabs (and the bottom groups) until `find` sees its element; back where it was when not
  function goTo(find) {
    if (find()) return true;
    const vis = (sel) => Array.from(document.querySelectorAll(sel)).filter(shown);
    const subs = () => vis('.synth-subtab-btn');
    const start = vis('.nav-group-btn.is-active, .synth-subtab-btn.is-active');
    const trySubs = () => subs().some((b) => (b.click(), !!find()));
    if (trySubs()) return true;
    const groups = vis('.nav-group-btn');
    for (let i = 0; i < groups.length; i++) {
      groups[i].click();
      if (find() || trySubs()) return true;
    }
    start.forEach((b) => b.click());
    return false;
  }
  const reduceMotion = window.matchMedia ? window.matchMedia('(prefers-reduced-motion: reduce)') : null;
  function pulse(el) {
    el.classList.remove('is-mod-pulse');
    void el.offsetWidth;
    el.classList.add('is-mod-pulse');
    setTimeout(() => el.classList.remove('is-mod-pulse'), 1600);
  }
  function showLink(src, dest) {
    const want = !endOf('src', src, dest) ? 'src' : !endOf('dest', src, dest) ? 'dest' : 'dest';
    goTo(() => endOf(want, src, dest));
    const a = endOf(want, src, dest);
    if (a) a.scrollIntoView({ block: 'center', inline: 'nearest', behavior: reduceMotion && reduceMotion.matches ? 'auto' : 'smooth' });
    [endOf('src', src, dest), endOf('dest', src, dest)].forEach((el) => el && pulse(el));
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
  function viewBand(withoutTray) {
    let top = 0;
    let bottom = window.innerHeight;
    const navs = document.querySelectorAll('.app-nav, .app-nav .synth-subtabs');
    for (let i = 0; i < navs.length; i++) {
      const r = navs[i].getBoundingClientRect();
      if (r.height && r.bottom > top && r.top < bottom / 4 && r.bottom < bottom / 2) top = r.bottom;
    }
    const docks = document.querySelectorAll(withoutTray ? '.keyboard-dock, .nav-groups' : '.keyboard-dock, .nav-groups, .mod-tray.is-open');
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

  // ---- Assign mode: arm one end (a source, or a control), then tap the other; it stays armed across pages ----
  const bar = _maEl('div', 'mod-assign-bar');
  bar.setAttribute('role', 'status');
  bar.setAttribute('aria-live', 'polite');
  bar.hidden = true;
  const barText = _maEl('div', 'mod-assign-text');
  const barList = _maEl('div', 'mod-assign-list');
  const barCancel = _maEl('button', 'mod-assign-cancel', 'Done');
  barCancel.type = 'button';
  bar.appendChild(barText);
  bar.appendChild(barCancel);
  bar.appendChild(barList);
  body.appendChild(bar);
  let arming = null;
  let armedUntil = 0;

  const ARM_SOURCE = 1;
  const ARM_CONTROL = 2;

  function renderBar() {
    const src = arming.kind === ARM_SOURCE ? arming.id : 0;
    bar.style.setProperty('--src-color', src ? modSourceColor(src) : 'var(--mod-key)');
    bar.style.top = viewBand().top + 6 + 'px';
    barText.textContent = src ? `${nameOf(src)} → tap a control` : `${modDestName(arming.id)} ← tap a source`;
    barList.textContent = '';
    barList.hidden = !src || !destLines(src, barList);
  }

  // kind ARM_SOURCE with a source id, or ARM_CONTROL with a destination id
  function arm(kind, id) {
    if (!(id > 0)) return;
    if (arming && arming.kind === ARM_SOURCE) setHighlight(arming.id, false);
    endSourceDrag(false);
    endLift(false);
    closeMenus();
    hideTip();
    if (kind === ARM_SOURCE) select(id);
    arming = { kind, id, down: null };
    applySwitchIds();
    if (kind === ARM_SOURCE) setHighlight(id, true);
    body.classList.add('mod-assigning');
    body.classList.toggle('mod-assigning-control', kind === ARM_CONTROL);
    bar.hidden = false;
    renderBar();
    dirty = true;
    tray.sync();
  }

  const startAssign = (src) => arm(ARM_SOURCE, src);
  const startAssignDest = (dest) => arm(ARM_CONTROL, dest);

  function cancelAssign() {
    if (!arming) return;
    if (arming.kind === ARM_SOURCE) setHighlight(arming.id, false);
    arming = null;
    armedUntil = performance.now() + 400;
    body.classList.remove('mod-assigning', 'mod-assigning-control');
    bar.hidden = true;
    dirty = true;
    tray.sync();
  }

  barCancel.addEventListener('click', cancelAssign);

  // What a tap while armed lands on: a source, or a control carrying a param id
  function tappedOf(t) {
    if (!(t instanceof Element) || t.closest('.mod-assign-bar, .mod-tray-tab')) return null;
    const s = sourceOf(t);
    if (s) return { kind: ARM_SOURCE, id: srcId(s) };
    const w = t.closest('[data-param-id]');
    const id = w ? Number(w.dataset.paramId) : 0;
    return id > 0 ? { kind: ARM_CONTROL, id } : null;
  }

  // The Rust engine says whether the tap links, re-arms or does nothing; the armed end stays armed after a link
  function armTap(tap) {
    if (!arming || !tap) return;
    const r = modArmTap(arming.kind, arming.id, tap.kind, tap.id);
    if (r === 2) {
      arm(tap.kind, tap.id);
      return;
    }
    if (r !== 1) {
      if (tap.kind === ARM_CONTROL) matrixError(-4);
      return;
    }
    const src = tap.kind === ARM_SOURCE ? tap.id : arming.id;
    const dest = tap.kind === ARM_CONTROL ? tap.id : arming.id;
    link('mod_link', [src, dest], src, dest);
  }

  // ---- Depth: the handle at the top left of a modulated knob, or Alt-drag on the knob ----
  const depthTip = _maEl('div', 'mod-depth-tip');
  depthTip.setAttribute('role', 'status');
  depthTip.hidden = true;
  body.appendChild(depthTip);
  let depthTipTimer = 0;

  const stateOf = (id) => (depthDrag && depthDrag.id === id && depthDrag.state) || host.getKnobStates(selected).find((s) => s.dest === id) || null;
  const amountOf = (st) => (st && st.own ? host.getParam(matrixParam(st.slot, 2)) : 0);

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
      host.gestureBegin();
    }
    d.busy = true;
    host.modDepthDrag(d.src, d.id, d.depth).then(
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
    if (d.began) host.gestureEnd();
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
    if (st && st.own) showDepthTip(id, anchor, host.modDepthText(selected, id) || _maPct(st.depth));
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
    host.setParam(p, host.getParam(p) >= 0.5 ? 0 : 1, true);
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
    host.pushUndo();
    host.modDepthDrag(selected, id, depth).then((r) => {
      dirty = true;
      if (r.slot >= 0) {
        showDepthTip(id, handle, r.text);
        hideDepthTip(1200);
      }
    });
  }

  let lift = null;
  let liftHush = null;

  // ---- Tray docked above the keyboard (or the bottom tabs when it is hidden): the source dock, and the eight macros
  // as drop targets while a control is lifted. One element, two roles. ----
  const tray = (() => {
    const el = _maEl('div', 'mod-tray');
    el.setAttribute('role', 'region');
    el.setAttribute('aria-label', 'Modulation sources');
    const tab = _maEl('button', 'mod-tray-tab', 'MOD');
    tab.type = 'button';
    tab.title = 'Modulation sources: drag one onto a control, or tap one and then the controls';
    const strip = _maEl('div', 'mod-tray-strip');
    const drop = _maEl('div', 'mod-tray-drop');
    drop.setAttribute('role', 'list');
    drop.setAttribute('aria-label', 'Macros: drop the control on one');
    el.appendChild(tab);
    el.appendChild(strip);
    el.appendChild(drop);
    body.appendChild(el);
    let open = cardStore.get('mod-tray', false);
    let built = false;
    const chips = [];
    const cells = [];
    function build() {
      if (built) return;
      built = true;
      const order = MOD_SOURCE_ORDER.concat(MOD_SOURCE_NAMES.map((_, i) => i).filter((i) => i > 0 && MOD_SOURCE_NAMES[i] && MOD_SOURCE_ORDER.indexOf(i) < 0));
      for (let f = 1; f < _MA_FAMILY.length; f++) {
        const list = order.filter((src) => modSourceGroup(src) === f);
        if (!list.length) continue;
        strip.appendChild(_maEl('span', 'mod-tray-fam', _MA_FAMILY[f]));
        for (let i = 0; i < list.length; i++) {
          const src = list[i];
          const c = _maEl('button', 'mod-chip', nameOf(src));
          c.type = 'button';
          c.dataset.modArm = '1';
          const act = _maEl('span', 'mod-chip-act');
          act.setAttribute('aria-hidden', 'true');
          c.appendChild(act);
          registerSource(c, src);
          chips.push({ el: c, src, fam: f, idx: modSourceIndex(src), act, v: -1 });
          strip.appendChild(c);
        }
      }
      for (let m = 0; m < NUM_MACROS; m++) {
        const c = _maEl('div', 'mod-tray-macro');
        c.setAttribute('role', 'listitem');
        c.dataset.macro = String(m);
        c.style.setProperty('--src-color', modSourceColor(macroSource(m)));
        const name = _maEl('span', 'mod-tray-macro-name');
        const val = _maEl('span', 'mod-tray-macro-val');
        c.appendChild(name);
        c.appendChild(val);
        cells.push({ el: c, m, name, val });
        drop.appendChild(c);
      }
    }
    const role = () => (lift && lift.picked ? 'drop' : 'dock');
    function place() {
      const band = viewBand(true);
      el.style.bottom = Math.max(0, window.innerHeight - band.bottom) + 'px';
    }
    function paintMacros() {
      for (let i = 0; i < cells.length; i++) {
        const c = cells[i];
        c.name.textContent = nameOf(macroSource(c.m));
        c.val.textContent = Math.round(host.getParam(macroParam(c.m)) * 100) + ' %';
        const own = lift && macroParam(c.m) === lift.id;
        c.el.classList.toggle('is-invalid', !!own);
        c.el.setAttribute('aria-disabled', own ? 'true' : 'false');
      }
    }
    function sync() {
      const r = role();
      const show = r === 'drop' || open || !!(arming && arming.kind === ARM_CONTROL);
      if (show) build();
      el.dataset.role = r;
      el.classList.toggle('is-open', show);
      strip.hidden = !show || r === 'drop';
      drop.hidden = r !== 'drop';
      tab.hidden = r === 'drop';
      tab.setAttribute('aria-expanded', show ? 'true' : 'false');
      tab.classList.toggle('is-active', show);
      body.classList.toggle('mod-tray-open', show);
      if (r === 'drop') paintMacros();
      place();
    }
    tab.addEventListener('click', () => {
      open = !open;
      cardStore.set('mod-tray', open);
      sync();
    });
    // Activity: envelopes and LFOs from the telemetry, macros from their value
    function tick() {
      if (!el.classList.contains('is-open') || role() !== 'dock') return;
      const t = host.getTelemetry ? host.getTelemetry() : null;
      for (let i = 0; i < chips.length; i++) {
        const c = chips[i];
        let v = 0;
        if (c.fam === 3 && c.idx >= 0) v = host.getParam(macroParam(c.idx));
        else if (t && c.idx >= 0 && c.fam === 1) v = c.idx < 3 ? t[TELE.env + c.idx] : t[TELE.env4];
        else if (t && c.idx >= 0 && c.fam === 2) v = c.idx < 4 ? t[TELE.lfoX + c.idx] : t[TELE.lfoXExt + c.idx - 4];
        v = Math.min(1, Math.abs(Number(v) || 0));
        if (Math.abs(v - c.v) < 0.02) continue;
        c.v = v;
        c.act.style.transform = `scaleX(${v.toFixed(3)})`;
      }
    }
    function cellAt(x, y) {
      const hit = elAt(x, y);
      const c = hit && hit.closest ? hit.closest('.mod-tray-macro') : null;
      return c ? Number(c.dataset.macro) : -1;
    }
    function mark(m) {
      for (let i = 0; i < cells.length; i++) cells[i].el.classList.toggle('is-over', cells[i].m === m);
    }
    const top = () => (el.classList.contains('is-open') ? el.getBoundingClientRect().top : window.innerHeight);
    window.addEventListener('resize', () => place());
    // The keyboard dock can be shown or hidden: the tray follows its top edge
    const ro = typeof ResizeObserver === 'function' ? new ResizeObserver(() => place()) : null;
    const watched = new Set();
    function watch() {
      if (!ro) return;
      document.querySelectorAll('.keyboard-dock, .nav-groups').forEach((n) => {
        if (watched.has(n)) return;
        watched.add(n);
        ro.observe(n);
      });
    }
    sync();
    return {
      el,
      tab,
      sync,
      tick,
      cellAt,
      mark,
      top,
      place: () => {
        watch();
        place();
      },
    };
  })();

  // ---- Lift a control by its name (finger: hold still; mouse: drag) and drop it on a macro ----
  // The dial or fader track only ever turns: a finger resting on it before turning cannot lift it.

  function liftHandleOf(t) {
    if (!(t instanceof Element) || t.closest('.mod-tray, .s2-knob-menu')) return null;
    const h = t.closest('.knob-widget > .knob-label, .s2-hfader-label, .pg-vfader-val');
    if (!h || h.classList.contains('s2-mod-source')) return null;
    const w = h.closest('[data-param-id]');
    const id = w ? Number(w.dataset.paramId) : 0;
    return id > 0 && isModDest(id) ? { h, w, id } : null;
  }

  // Macro under the pointer: a tray cell, or a macro knob on the page; -1 none
  function macroAt(x, y) {
    const m = tray.cellAt(x, y);
    if (m >= 0) return m;
    const hit = elAt(x, y);
    const w = hit && hit.closest ? hit.closest('[data-param-id]') : null;
    const id = w ? Number(w.dataset.paramId) : 0;
    for (let k = 0; k < NUM_MACROS; k++) if (id && macroParam(k) === id) return k;
    return -1;
  }

  function pickLift(d) {
    d.picked = true;
    clearTimeout(d.timer);
    closeMenus();
    hideTip();
    liftHush = { h: d.h, until: Infinity };
    try {
      d.h.setPointerCapture(d.pid);
    } catch (_) {}
    const g = _maEl('div', 's2-drag-ghost mod-lift-ghost', modDestName(d.id));
    body.appendChild(g);
    d.ghost = g;
    d.w.classList.add('is-lifted');
    body.classList.add('mod-lifting');
    tray.sync();
    moveLift(d);
    d.raf = requestAnimationFrame(liftTick);
  }

  function moveLift(d) {
    d.ghost.style.left = d.x + 'px';
    d.ghost.style.top = d.y + 'px';
    const m = macroAt(d.x, d.y);
    const ok = m >= 0 && macroParam(m) !== d.id;
    d.over = ok ? m : -1;
    tray.mark(d.over);
    d.ghost.classList.toggle('is-over', ok);
    d.ghost.classList.toggle('is-home', !ok && Math.hypot(d.x - d.x0, d.y - d.y0) < 24);
  }

  function liftTick() {
    const d = lift;
    if (!d || !d.picked) return;
    const band = viewBand();
    const bottom = Math.min(band.bottom, tray.top());
    const zone = 56;
    let v = 0;
    if (d.y >= band.top && d.y < band.top + zone) v = -Math.ceil((band.top + zone - d.y) / 4);
    else if (d.y > bottom - zone && d.y < bottom) v = Math.ceil((d.y - bottom + zone) / 4);
    if (v) {
      scrollerAt(d.x, (band.top + bottom) / 2).scrollTop += Math.max(-16, Math.min(16, v));
      moveLift(d);
    }
    d.raf = requestAnimationFrame(liftTick);
  }

  // drop: released (true) or cancelled; only a release over a macro links, anywhere else puts the control back
  function endLift(drop) {
    const d = lift;
    lift = null;
    if (!d) return;
    clearTimeout(d.timer);
    cancelAnimationFrame(d.raf);
    if (!d.picked) return;
    try {
      d.h.releasePointerCapture(d.pid);
    } catch (_) {}
    liftHush = { h: d.h, until: performance.now() + 400 };
    if (d.ghost) d.ghost.remove();
    d.w.classList.remove('is-lifted');
    body.classList.remove('mod-lifting');
    tray.mark(-1);
    tray.sync();
    if (!drop || d.over < 0) return;
    const m = d.over;
    link('mod_macro_drop', [d.id, m], macroSource(m), d.id);
  }

  document.addEventListener('pointerdown', (e) => {
    if (lift) {
      // a second finger puts the control back (as does a press after a lost release)
      const second = e.pointerId !== lift.pid;
      endLift(false);
      if (second) return;
    }
    if (arming || depthDrag || srcDrag) return;
    if (e.pointerType === 'mouse' && e.button !== 0) return;
    const hit = liftHandleOf(e.target);
    if (!hit) return;
    const d = { ...hit, pid: e.pointerId, type: e.pointerType, x0: e.clientX, y0: e.clientY, x: e.clientX, y: e.clientY, picked: false, over: -1 };
    if (e.pointerType !== 'mouse') {
      d.timer = setTimeout(() => {
        if (lift === d && !d.picked) pickLift(d);
      }, _MA_LIFT_MS);
    }
    lift = d;
  });

  document.addEventListener('pointermove', (e) => {
    const d = lift;
    if (!d || e.pointerId !== d.pid) return;
    d.x = e.clientX;
    d.y = e.clientY;
    if (!d.picked) {
      const dist = Math.hypot(d.x - d.x0, d.y - d.y0);
      if (d.type === 'mouse') {
        if (dist > 6) pickLift(d);
      } else if (dist > _MA_LIFT_SLOP) endLift(false);
      return;
    }
    e.preventDefault();
    moveLift(d);
  });

  // ---- Pickers: a grouped source list in the control's sheet, a grouped destination list in the source's ----
  function popHeadOf(menu, text, back) {
    const head = _maEl('div', 's2-pop-head');
    if (back) {
      const b = _maEl('button', 's2-pop-back', '‹');
      b.type = 'button';
      b.setAttribute('aria-label', 'Back');
      b.addEventListener('click', back);
      head.appendChild(b);
    }
    head.appendChild(_maEl('span', 's2-knob-menu-title s2-pop-title', text));
    const x = _maEl('button', 's2-pop-close', '×');
    x.type = 'button';
    x.setAttribute('aria-label', 'Close');
    x.addEventListener('click', () => closeMenus());
    head.appendChild(x);
    menu.appendChild(head);
  }

  function pickRow(menu, label, color, on, depth, fn, sub) {
    const b = _maEl('button', 's2-pop-item mod-pick' + (on ? ' is-checked' : '') + (sub ? ' has-sub' : color ? ' has-dot' : ''));
    b.type = 'button';
    b.appendChild(_maEl('span', 'mod-pick-name', label));
    if (depth) b.appendChild(_maEl('span', 'mod-pick-depth', depth));
    if (color) b.style.setProperty('--chip-color', color);
    if (!sub) b.setAttribute('aria-checked', on ? 'true' : 'false');
    b.addEventListener('click', fn);
    menu.appendChild(b);
    return b;
  }

  function destRows(dest) {
    const stride = modRowStride();
    const b = host.matrixRead('mod_dest_rows', [dest], stride);
    const out = new Map();
    for (let i = 0; i + stride <= b.length; i += stride) out.set(b[i + 1], { slot: b[i], amount: b[i + 3] });
    return out;
  }

  // Every source by family, the linked ones ticked with their depth; a pick links (one undo step) and hands the
  // row's slot to `onPicked`, where the sheet shows its depth slider
  function fillSourcePicker(menu, dest, onPicked) {
    const linked = destRows(dest);
    const order = MOD_SOURCE_ORDER.concat(MOD_SOURCE_NAMES.map((_, i) => i).filter((i) => i > 0 && MOD_SOURCE_NAMES[i] && MOD_SOURCE_ORDER.indexOf(i) < 0));
    for (let f = 1; f < _MA_FAMILY.length; f++) {
      const list = order.filter((src) => modSourceGroup(src) === f);
      if (!list.length) continue;
      menu.appendChild(_maEl('div', 's2-pop-sub mod-pick-group', _MA_FAMILY[f]));
      list.forEach((src) => {
        const r = linked.get(src);
        pickRow(menu, nameOf(src), modSourceColor(src), !!r, r ? _maPct(r.amount) : '', () => {
          if (r) {
            onPicked(r.slot);
            return;
          }
          link('mod_link', [src, dest], src, dest).then((slot) => {
            if (slot >= 0) onPicked(slot);
          });
        });
      });
    }
  }

  // Destinations of a source by module (the Rust engine's destination groups); a pick links and stays in the list
  function openDestPicker(src, anchor) {
    if (typeof showPopover !== 'function') return;
    let group = -1;
    showPopover(anchor, (menu, rerender) => {
      const linked = new Map(rowsOf(src).map((r) => [r.dest, r]));
      if (group < 0) {
        popHeadOf(menu, `${nameOf(src)}: destinations`, null);
        MOD_DEST_GROUPS.forEach(([label, ids], g) => {
          const n = ids.filter((id) => linked.has(id)).length;
          pickRow(menu, label, '', false, n ? String(n) : '', () => {
            group = g;
            menu.scrollTop = 0;
            rerender();
          }, true);
        });
        return;
      }
      const [label, ids] = MOD_DEST_GROUPS[group];
      popHeadOf(menu, `${nameOf(src)} → ${label}`, () => {
        group = -1;
        menu.scrollTop = 0;
        rerender();
      });
      ids.forEach((id) => {
        const r = linked.get(id);
        pickRow(menu, modDestName(id), modSourceColor(src), !!r, r ? _maPct(r.amount) : '', () => {
          if (!r) link('mod_link', [src, id], src, id).then(() => rerender());
        });
      });
    });
  }

  // ---- One set of listeners for every source, control and handle ----

  document.addEventListener(
    'pointerdown',
    (e) => {
      const t = e.target;
      if (!(t instanceof Element)) return;
      // While armed, a tap on a control or a source is the other end (the control's value never changes); every
      // other tap (page tabs, pagers, folding, scrolling, the bar) works as usual
      if (arming) {
        const tap = tappedOf(t);
        if (!tap) return;
        e.preventDefault();
        e.stopPropagation();
        arming.down = { id: e.pointerId, x: e.clientX, y: e.clientY, tap };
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
        if (Math.hypot(e.clientX - down.x, e.clientY - down.y) < 12) armTap(down.tap);
        return;
      }
      if (lift && e.pointerId === lift.pid) endLift(true);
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
      if (lift && e.pointerId === lift.pid) endLift(false);
    },
    true,
  );

  // Once a source or a control is picked up, or a depth handle held, the finger drags it instead of scrolling the page
  document.addEventListener(
    'touchmove',
    (e) => {
      if (((srcDrag && srcDrag.picked) || (lift && lift.picked) || depthDrag) && e.cancelable) e.preventDefault();
    },
    { passive: false },
  );

  document.addEventListener(
    'click',
    (e) => {
      const t = e.target;
      if (!(t instanceof Element)) return;
      if ((arming || performance.now() < armedUntil) && tappedOf(t)) {
        e.stopPropagation();
        e.preventDefault();
        return;
      }
      if (liftHush && liftHush.h.contains(t) && performance.now() < liftHush.until) {
        liftHush = null;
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
      if (el.dataset.modArm === '1' && badgeTapEl !== el) {
        e.stopImmediatePropagation();
        e.preventDefault();
        startAssign(srcId(el));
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
      if (lift) endLift(false);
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
      const tap = tappedOf(t);
      if (tap) {
        e.preventDefault();
        e.stopPropagation();
        armTap(tap);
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
    startAssignDest,
    fillSourcePicker,
    openDestPicker,
    cancelAssign,
    resetDepth,
    togglePolarity,
    invalidate,
    relayout,
    refresh,
    syncBadges,
    viewBand,
    trayTab: tray.tab,
  };
}
