const STORE_KEY = 'bass-synth-ui-cards-v1';
const BOOK_STORE_KEY = 'bass-synth-ui-book-v1';
const SIZE_STORE_KEY = 'bass-synth-ui-sizes-v1';
const NARROW_MQ = '(max-width: 599.98px)';
const INTERACTIVE_SEL = 'button, select, input, textarea, a, [role="button"], .knob-widget, .s2-toggle';

// Page-only presentation state (folds, pager pages): one JSON map per key in localStorage
function uiStore(key, valid) {
  let mem = {};
  let loaded = false;
  const read = () => {
    if (loaded) return mem;
    loaded = true;
    try {
      const parsed = JSON.parse(window.localStorage.getItem(key) || '{}');
      if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) {
        for (const k of Object.keys(parsed)) if (valid(parsed[k])) mem[k] = parsed[k];
      }
    } catch (_) {
      mem = {};
    }
    return mem;
  };
  return {
    get(id, fallback) {
      const v = read()[id];
      return valid(v) ? v : fallback;
    },
    set(id, v) {
      read()[id] = v;
      try {
        window.localStorage.setItem(key, JSON.stringify(mem));
      } catch (_) {
        /* in-memory only */
      }
    },
    all() {
      return { ...read() };
    },
    clear() {
      mem = {};
      loaded = true;
      try {
        window.localStorage.removeItem(key);
      } catch (_) {
        /* in-memory only */
      }
    },
  };
}

const cardBools = uiStore(STORE_KEY, (v) => typeof v === 'boolean');
export const cardStore = {
  get: cardBools.get,
  set: (id, open) => cardBools.set(id, !!open),
  all: cardBools.all,
};
export const bookStore = uiStore(BOOK_STORE_KEY, (v) => typeof v === 'string' && v.length > 0 && v.length < 40);
// Sizes of resizable areas (ui-resize.js), by the key the Rust engine names
export const sizeStore = uiStore(SIZE_STORE_KEY, (v) => typeof v === 'number');

const _layoutFolds = new Set();
const _layoutResets = new Set();
export function onLayoutReset(fn) {
  _layoutResets.add(fn);
}

// Reset layout: every fold and size back to the page's own, and what else registered a layout (the keyboard dock)
export function resetLayout() {
  cardBools.clear();
  sizeStore.clear();
  _layoutFolds.forEach((api) => api.reset());
  _layoutResets.forEach((fn) => fn());
  requestAnimationFrame(() => window.dispatchEvent(new Event('resize')));
}

// One-line summaries shown in a folded header, registered where the panel is built
const summaries = new WeakMap();
export function setCardSummary(card, fn) {
  if (card && typeof fn === 'function') summaries.set(card, fn);
}

// "LABEL readout" of knobs inside root, in DOM order; the readout text is what the Rust engine formatted for the knob
export function knobReadouts(root, labels, max) {
  if (!root) return [];
  const out = [];
  const want = labels ? labels.map((l) => String(l).toUpperCase()) : null;
  root.querySelectorAll('.knob-widget').forEach((k) => {
    if (max && out.length >= max) return;
    // Controls hidden inside root (an unused mode) are skipped; a folded body around root is not
    const h = k.closest('[hidden]');
    if (h && h !== root && root.contains(h)) return;
    const l = k.querySelector('.knob-label');
    const v = k.querySelector('.knob-value');
    const name = l ? l.textContent.trim() : '';
    if (!v || (want && !want.includes(name.toUpperCase()))) return;
    out.push(name ? `${name} ${v.textContent.trim()}` : v.textContent.trim());
  });
  return out;
}

const headTitle = (head) => {
  const t = head.querySelector('.s2-panel-title, .s2-gl-title, .s2-fxr-name, .s2-fxsc-title, .kb-sec-title, .meq-mcard-title');
  return ((t || head).textContent || '').trim().split('\n')[0].slice(0, 40);
};

const groups = new Map();
const allCards = new Set();
const exclusive = new Map();
let uid = 0;

export function setGroupExclusive(group, on) {
  exclusive.set(group, !!on);
}

function isNarrow() {
  return !!(window.matchMedia && window.matchMedia(NARROW_MQ).matches);
}

// Folds a card to its header. The fold control is a real button (aria-expanded); a tap on a bare part of the
// header toggles too. Folding only hides the body: canvases, listeners and state stay as they are.
export function makeCollapsible(card, head, body, opts = {}) {
  const { id, group, defaultOpen = true } = opts;
  const summary = typeof opts.summary === 'function' ? opts.summary : summaries.get(card);
  if (!body.id) body.id = `card-body-${id || 'x'}-${++uid}`;
  card.classList.add('is-collapsible');
  head.classList.add('card-head-toggle');
  const name = opts.title || headTitle(head) || 'panel';

  const fold = document.createElement('button');
  fold.type = 'button';
  fold.className = 'card-fold';
  fold.setAttribute('aria-controls', body.id);
  const chevron = document.createElement('span');
  chevron.className = 'card-chevron';
  chevron.setAttribute('aria-hidden', 'true');
  fold.appendChild(chevron);
  head.appendChild(fold);

  const summaryEl = document.createElement('span');
  summaryEl.className = 'card-summary';
  summaryEl.hidden = true;
  if (typeof summary === 'function') head.insertBefore(summaryEl, fold);

  let open = id ? cardStore.get(id, defaultOpen) : defaultOpen;

  const refreshSummary = () => {
    if (typeof summary !== 'function') return;
    let text = '';
    if (!open) {
      try {
        text = String(summary() ?? '');
      } catch (_) {
        text = '';
      }
    }
    summaryEl.textContent = text;
    summaryEl.hidden = open || !text;
  };

  const apply = (next, notify) => {
    open = next;
    card.classList.toggle('is-collapsed', !open);
    body.hidden = !open;
    fold.setAttribute('aria-expanded', open ? 'true' : 'false');
    fold.setAttribute('aria-label', `${open ? 'Fold' : 'Unfold'} ${name}`);
    refreshSummary();
    if (!notify) return;
    if (id) cardStore.set(id, open);
    if (open) requestAnimationFrame(() => window.dispatchEvent(new Event('resize')));
    card.dispatchEvent(new CustomEvent('card-toggle', { bubbles: true, detail: { id, open } }));
  };

  const api = {
    open() {
      if (open) return;
      if (group && isNarrow() && exclusive.get(group) !== false) {
        for (const other of groups.get(group) || []) {
          if (other !== api && other.isOpen()) other.close();
        }
      }
      apply(true, true);
    },
    close() {
      if (!open) return;
      apply(false, true);
    },
    toggle() {
      if (open) api.close();
      else api.open();
    },
    isOpen: () => open,
    refreshSummary,
    reset() {
      if (open === defaultOpen) return;
      apply(defaultOpen, false);
      card.dispatchEvent(new CustomEvent('card-toggle', { bubbles: true, detail: { id, open } }));
    },
  };
  _layoutFolds.add(api);

  if (group) {
    if (!groups.has(group)) groups.set(group, new Set());
    groups.get(group).add(api);
  }
  if (typeof summary === 'function') allCards.add(api);

  apply(open, false);

  fold.addEventListener('click', () => api.toggle());
  head.addEventListener('click', (e) => {
    const hit = e.target instanceof Element ? e.target.closest(INTERACTIVE_SEL) : null;
    if (hit && hit !== head && head.contains(hit)) return;
    api.toggle();
  });

  return api;
}

let activeSheet = null;

export function openSheet({ title = '', content, onClose } = {}) {
  if (activeSheet) activeSheet.close();
  const prevFocus = document.activeElement;

  const backdrop = document.createElement('div');
  backdrop.className = 'sheet-backdrop';
  const panel = document.createElement('div');
  panel.className = 'sheet-panel';
  panel.setAttribute('role', 'dialog');
  panel.setAttribute('aria-modal', 'true');
  panel.tabIndex = -1;

  const header = document.createElement('div');
  header.className = 'sheet-head';
  const titleEl = document.createElement('div');
  titleEl.className = 'sheet-title';
  titleEl.id = `sheet-title-${++uid}`;
  titleEl.textContent = title;
  panel.setAttribute('aria-labelledby', titleEl.id);
  const closeBtn = document.createElement('button');
  closeBtn.type = 'button';
  closeBtn.className = 'sheet-close';
  closeBtn.setAttribute('aria-label', 'Close');
  closeBtn.textContent = '×';
  header.append(titleEl, closeBtn);

  const bodyEl = document.createElement('div');
  bodyEl.className = 'sheet-body';
  if (content) bodyEl.appendChild(content);
  panel.append(header, bodyEl);
  backdrop.appendChild(panel);
  document.body.appendChild(backdrop);

  let closed = false;
  const onKey = (e) => {
    if (e.key === 'Escape') {
      e.stopPropagation();
      handle.close();
    }
  };
  const handle = {
    close() {
      if (closed) return;
      closed = true;
      document.removeEventListener('keydown', onKey, true);
      backdrop.remove();
      if (activeSheet === handle) activeSheet = null;
      if (prevFocus && typeof prevFocus.focus === 'function' && document.contains(prevFocus)) prevFocus.focus();
      if (typeof onClose === 'function') onClose();
    },
  };
  backdrop.addEventListener('click', (e) => {
    if (e.target === backdrop) handle.close();
  });
  closeBtn.addEventListener('click', () => handle.close());
  document.addEventListener('keydown', onKey, true);
  activeSheet = handle;
  requestAnimationFrame(() => backdrop.classList.add('is-open'));
  closeBtn.focus();
  return handle;
}

export function closeActiveSheet() {
  if (activeSheet) activeSheet.close();
}

const PHONE_MQ = '(max-width: 599.98px), (max-width: 1099.98px) and (max-height: 520px) and (orientation: landscape)';

const selText = (root, sel) => {
  const e = sel === ':scope' ? root : root.querySelector(sel);
  if (!e) return '';
  if (e.tagName === 'SELECT') return e.selectedOptions && e.selectedOptions[0] ? e.selectedOptions[0].textContent.trim() : '';
  return (e.textContent || '').trim();
};

export function cardSummary(card, ...extra) {
  const parts = [];
  const led = card.querySelector(':scope > .s2-panel-head .s2-led-btn');
  if (led) parts.push(led.classList.contains('is-on') ? 'ON' : 'OFF');
  card.querySelectorAll(':scope > .s2-panel-head select').forEach((s) => {
    const t = selText(s, ':scope');
    if (t && !/^menu/i.test(t)) parts.push(t);
  });
  extra.forEach((sel) => {
    const t = typeof sel === 'function' ? sel(card) : selText(card, sel);
    if (t) parts.push(t);
  });
  return parts.join(' · ');
}

export function collapsifyCard(card, { id, defaultOpen = true, summary, group } = {}) {
  if (!card || card.classList.contains('is-collapsible') || card.closest('.bk-page')) return null;
  const head = [...card.children].find((c) => c.classList.contains('s2-panel-head'));
  if (!head) return null;
  const sentinel = document.createElement('div');
  sentinel.className = 'card-sentinel';
  card.insertBefore(sentinel, head.nextSibling);
  card.classList.add('card-flat');
  return makeCollapsible(card, head, sentinel, { id, defaultOpen, group, summary: summaries.get(card) || summary || (() => cardSummary(card)) });
}


export function refreshCardSummaries() {
  allCards.forEach((api) => api.refreshSummary());
}

// Params change from many places (macros, presets, the GLOBAL page): folded headers catch up once per frame
let summaryQueued = false;
export function scheduleCardSummaries() {
  if (summaryQueued || !allCards.size) return;
  summaryQueued = true;
  requestAnimationFrame(() => {
    summaryQueued = false;
    refreshCardSummaries();
  });
}

function track(api, card) {
  if (!api) return api;
  const later = () => setTimeout(api.refreshSummary, 0);
  ['change', 'click', 'input'].forEach((ev) => card.addEventListener(ev, later));
  return api;
}

// Phone defaults: the panel a page is for starts open, the panels around it start folded
export function decoratePhoneCards(root) {
  const nth = (sel, i) => root.querySelectorAll(sel)[i];
  const oscLabels = ['osc-a', 'osc-b', 'osc-c'];
  root.querySelectorAll('.s2-osc-panel').forEach((card, i) => {
    track(
      collapsifyCard(card, {
        id: oscLabels[i] || 'osc-' + i,
        defaultOpen: i === 0,
        summary: () => cardSummary(card, '.s2-source-btn'),
      }),
      card
    );
  });
  const simple = [
    ['.s2-sub-panel', 'sub', false, () => cardSummary(nth('.s2-sub-panel', 0))],
    ['.s2-noise-panel', 'noise', false, () => cardSummary(nth('.s2-noise-panel', 0), '.s2-toggle.is-active')],
    ['.s2-filter-panel', 'filter', false, () => cardSummary(nth('.s2-filter-panel', 0), '.s2-flt-tab.is-active')],
    ['.s2-macro-panel', 'macros', false, () => knobReadouts(nth('.s2-macro-panel', 0)).join(' · ')],
    ['.s2-env-panel', 'env', true, () => (nth('.s2-env-panel', 0).querySelector('.s2-flt-tab.is-active') || {}).textContent || ''],
    ['.s2-lfo-panel', 'lfo', true, () => (nth('.s2-lfo-panel', 0).querySelector('.s2-flt-tab.is-active') || {}).textContent || ''],
    ['.s2-voicing-panel', 'voicing', false, () => [...nth('.s2-voicing-panel', 0).querySelectorAll('.s2-toggle.is-active')].map((b) => b.textContent.trim()).join(' ')],
    ['.s2-matrix-panel', 'matrix', true, () => ((nth('.s2-matrix-panel', 0).querySelector('.pg-mtx-title') || {}).textContent || '').replace(/^MOD MATRIX\s*/, '')],
    ['.sq-root', 'seq', true, () => ((nth('.sq-root', 0).querySelector('.sq-tab-btn.is-active, .sq-tab.is-active .sq-tab-btn') || {}).textContent || '')],
    ['.s2-rec-panel', 'rec', true, () => (nth('.s2-rec-panel .s2-rec-time', 0) || {}).textContent || ''],
  ];
  simple.forEach(([sel, id, open, summary]) => {
    root.querySelectorAll(sel).forEach((card) => {
      const head = [...card.children].find((c) => c.classList.contains('s2-panel-head'));
      if (!head) return;
      track(collapsifyCard(card, { id, defaultOpen: open, summary }), card);
    });
  });
  const GLOBAL_OPEN = { voicing: true, master: true };
  root.querySelectorAll('.s2-gl-pane').forEach((pane) => {
    const head = pane.querySelector(':scope > .s2-gl-title');
    const body = pane.querySelector(':scope > .s2-gl-body');
    if (!head || !body || pane.classList.contains('is-collapsible')) return;
    const id = 'global-' + head.textContent.trim().toLowerCase().replace(/[^a-z0-9]+/g, '-');
    const area = [...pane.classList].find((c) => c.startsWith('s2-gl-') && c !== 's2-gl-pane');
    const open = !!GLOBAL_OPEN[area ? area.slice(6) : ''];
    track(makeCollapsible(pane, head, body, { id, defaultOpen: open, summary: summaries.get(pane) || (() => '') }), pane);
  });
}

const reducedMotion = () => !!(window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches);

// Horizontal strip of tabs or chips that may not fit: edge fades show which side has more, and the active
// child is kept in view by scrolling the strip itself (never the page). Safe to call once per strip.
export function hscrollStrip(strip, activeSel = '.is-active') {
  if (!strip || strip.dataset.hstrip) return;
  strip.dataset.hstrip = '1';
  strip.classList.add('hstrip');
  const sync = () => {
    const max = strip.scrollWidth - strip.clientWidth;
    strip.classList.toggle('has-more-start', max > 1 && strip.scrollLeft > 1);
    strip.classList.toggle('has-more-end', max > 1 && strip.scrollLeft < max - 1);
  };
  const reveal = (smooth) => {
    const a = strip.querySelector(activeSel);
    if (!a || !strip.clientWidth || a.hidden) return;
    const sr = strip.getBoundingClientRect();
    const ar = a.getBoundingClientRect();
    const pad = Math.min(32, sr.width / 6);
    let d = 0;
    if (ar.left < sr.left + pad) d = ar.left - sr.left - pad;
    else if (ar.right > sr.right - pad) d = ar.right - sr.right + pad;
    if (Math.abs(d) > 0.5) strip.scrollBy({ left: d, behavior: smooth && !reducedMotion() ? 'smooth' : 'auto' });
  };
  let queued = false;
  const later = () => {
    if (queued) return;
    queued = true;
    requestAnimationFrame(() => {
      queued = false;
      reveal(true);
      sync();
    });
  };
  strip.addEventListener('scroll', sync, { passive: true });
  if (typeof ResizeObserver === 'function') {
    new ResizeObserver(() => {
      reveal(false);
      sync();
    }).observe(strip);
  }
  if (typeof MutationObserver === 'function') {
    new MutationObserver(later).observe(strip, { subtree: true, attributes: true, attributeFilter: ['class', 'hidden'], childList: true });
  }
  sync();
}

// Book pager: one module per page, turned by a horizontal swipe (native scroll snapping) or by the page strip,
// which also shows each module's on/off state. The shown page persists (bookStore) and survives the section being
// hidden. Programmatic turns scroll the track itself, never scrollIntoView, so snapping and the page never fight.
// Outside the phone layout the CSS makes the book transparent (display: contents) and hides the strip.
export function mountBook({ id, label, pages }) {
  const root = document.createElement('div');
  root.className = 'bk';
  root.dataset.book = id;
  const strip = document.createElement('div');
  strip.className = 'bk-strip';
  strip.setAttribute('role', 'tablist');
  strip.setAttribute('aria-label', label);
  const track = document.createElement('div');
  track.className = 'bk-track';
  root.append(strip, track);

  const keys = pages.map((p) => p.key);
  let cur = Math.max(0, keys.indexOf(bookStore.get(id, keys[0])));
  let target = -1;
  let settle = 0;
  const changes = [];
  const persist = () => {
    bookStore.set(id, keys[cur]);
    changes.forEach((fn) => fn(keys[cur]));
  };

  const items = pages.map((p, i) => {
    const page = document.createElement('section');
    page.className = 'bk-page' + (p.phoneOnly ? ' is-phone-only' : '');
    page.id = `bk-${id}-${p.key}`;
    page.dataset.page = p.key;
    page.setAttribute('role', 'tabpanel');
    page.setAttribute('aria-label', p.label);
    page.appendChild(p.el);
    track.appendChild(page);
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'bk-tab' + (i > 0 && pages[i - 1].group !== p.group ? ' is-chapter' : '');
    b.id = `bk-${id}-tab-${p.key}`;
    b.setAttribute('role', 'tab');
    b.setAttribute('aria-controls', page.id);
    page.setAttribute('aria-labelledby', b.id);
    const led = document.createElement('span');
    led.className = 'bk-led';
    led.setAttribute('aria-hidden', 'true');
    const txt = document.createElement('span');
    txt.className = 'bk-tab-text';
    txt.textContent = p.short;
    b.append(led, txt);
    b.addEventListener('click', () => go(i, true));
    strip.appendChild(b);
    return { p, b, led, page };
  });

  const mark = () => {
    items.forEach(({ b }, j) => {
      const on = j === cur;
      b.classList.toggle('is-active', on);
      b.setAttribute('aria-selected', on ? 'true' : 'false');
      b.tabIndex = on ? 0 : -1;
    });
    root.dataset.page = keys[cur];
  };
  const sync = () => {
    items.forEach(({ p, b, led }) => {
      const on = typeof p.isOn === 'function' ? !!p.isOn() : null;
      led.classList.toggle('is-none', on === null);
      b.classList.toggle('is-on', on === true);
      b.setAttribute('aria-label', p.label + (on === null ? '' : on ? ', on' : ', off'));
    });
  };
  const fromScroll = () => {
    const w = track.clientWidth;
    return w ? Math.max(0, Math.min(items.length - 1, Math.round(track.scrollLeft / w))) : cur;
  };
  function go(i, smooth) {
    cur = Math.max(0, Math.min(items.length - 1, i));
    mark();
    persist();
    const w = track.clientWidth;
    if (!w) return;
    const left = cur * w;
    if (Math.abs(track.scrollLeft - left) < 1) return;
    target = cur;
    track.scrollTo({ left, behavior: smooth && !reducedMotion() ? 'smooth' : 'auto' });
  }

  track.addEventListener(
    'scroll',
    () => {
      const w = track.clientWidth;
      if (!w) return;
      clearTimeout(settle);
      settle = setTimeout(() => {
        target = -1;
        const i = fromScroll();
        if (i !== cur) {
          cur = i;
          mark();
        }
        persist();
      }, 160);
      if (target >= 0) {
        if (Math.abs(track.scrollLeft - target * w) < 2) target = -1;
        return;
      }
      const i = fromScroll();
      if (i !== cur) {
        cur = i;
        mark();
      }
    },
    { passive: true }
  );
  strip.addEventListener('keydown', (e) => {
    const d = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
    const i = e.key === 'Home' ? 0 : e.key === 'End' ? items.length - 1 : d ? cur + d : -1;
    if (i < 0) return;
    e.preventDefault();
    go(i, true);
    items[cur].b.focus();
  });

  // Shown again, rotated or resized: put the current page back under the viewport without animation
  let lastW = 0;
  const realign = () => {
    const w = track.clientWidth;
    if (w && w !== lastW && target < 0) track.scrollLeft = cur * w;
    lastW = w;
    const top = root.getBoundingClientRect().top + window.scrollY;
    if (root.offsetParent) root.style.setProperty('--bk-top', Math.max(0, Math.round(top)) + 'px');
  };
  if (typeof ResizeObserver === 'function') new ResizeObserver(realign).observe(track);
  window.addEventListener('resize', () => requestAnimationFrame(realign));

  mark();
  sync();
  return {
    el: root,
    sync,
    realign,
    show: (key) => {
      const i = keys.indexOf(key);
      if (i >= 0) go(i, true);
    },
    current: () => keys[cur],
    onChange: (fn) => changes.push(fn),
  };
}

export function mountCardsWhenPhone(applyAll) {
  if (!window.matchMedia) return;
  const mq = window.matchMedia(PHONE_MQ);
  let done = false;
  const run = () => {
    if (done || !mq.matches) return;
    done = true;
    applyAll();
  };
  run();
  if (mq.addEventListener) mq.addEventListener('change', run);
}
