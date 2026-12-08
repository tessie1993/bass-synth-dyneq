const STORE_KEY = 'bass-synth-ui-cards-v1';
const NARROW_MQ = '(max-width: 599.98px)';
const INTERACTIVE_SEL = 'button, select, input, textarea, a, [role="button"], .knob-widget, .s2-toggle';

export const cardStore = (() => {
  let mem = {};
  let loaded = false;
  const read = () => {
    if (loaded) return mem;
    loaded = true;
    try {
      const parsed = JSON.parse(window.localStorage.getItem(STORE_KEY) || '{}');
      if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) {
        for (const k of Object.keys(parsed)) if (typeof parsed[k] === 'boolean') mem[k] = parsed[k];
      }
    } catch (_) {
      mem = {};
    }
    return mem;
  };
  return {
    get(id, fallback) {
      const v = read()[id];
      return typeof v === 'boolean' ? v : fallback;
    },
    set(id, open) {
      read()[id] = !!open;
      try {
        window.localStorage.setItem(STORE_KEY, JSON.stringify(mem));
      } catch (_) {
        /* in-memory only */
      }
    },
    all() {
      return { ...read() };
    },
  };
})();

const groups = new Map();
const exclusive = new Map();
let uid = 0;

export function setGroupExclusive(group, on) {
  exclusive.set(group, !!on);
}

function isNarrow() {
  return !!(window.matchMedia && window.matchMedia(NARROW_MQ).matches);
}

export function makeCollapsible(card, head, body, opts = {}) {
  const { id, summary, group, defaultOpen = true } = opts;
  if (!body.id) body.id = `card-body-${id || 'x'}-${++uid}`;
  card.classList.add('is-collapsible');
  head.classList.add('card-head-toggle');
  head.setAttribute('role', 'button');
  head.setAttribute('tabindex', '0');
  head.setAttribute('aria-controls', body.id);

  const chevron = document.createElement('span');
  chevron.className = 'card-chevron';
  chevron.setAttribute('aria-hidden', 'true');
  head.appendChild(chevron);

  const summaryEl = document.createElement('span');
  summaryEl.className = 'card-summary';
  summaryEl.hidden = true;
  if (typeof summary === 'function') head.insertBefore(summaryEl, chevron);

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
    head.setAttribute('aria-expanded', open ? 'true' : 'false');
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
  };

  if (group) {
    if (!groups.has(group)) groups.set(group, new Set());
    groups.get(group).add(api);
  }

  apply(open, false);

  head.addEventListener('click', (e) => {
    const hit = e.target instanceof Element ? e.target.closest(INTERACTIVE_SEL) : null;
    if (hit && hit !== head && head.contains(hit)) return;
    api.toggle();
  });
  head.addEventListener('keydown', (e) => {
    if (e.target !== head) return;
    if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      api.toggle();
    }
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
  if (!card || card.classList.contains('is-collapsible')) return null;
  const head = [...card.children].find((c) => c.classList.contains('s2-panel-head'));
  if (!head) return null;
  const sentinel = document.createElement('div');
  sentinel.className = 'card-sentinel';
  card.insertBefore(sentinel, head.nextSibling);
  card.classList.add('card-flat');
  return makeCollapsible(card, head, sentinel, { id, defaultOpen, group, summary: summary || (() => cardSummary(card)) });
}

const allCards = new Set();

export function refreshCardSummaries() {
  allCards.forEach((api) => api.refreshSummary());
}

function track(api, card) {
  if (!api) return api;
  allCards.add(api);
  const later = () => setTimeout(api.refreshSummary, 0);
  ['change', 'click', 'input'].forEach((ev) => card.addEventListener(ev, later));
  return api;
}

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
    ['.s2-macro-panel', 'macros', true, () => 'M1–M8'],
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
  root.querySelectorAll('.s2-gl-pane').forEach((pane) => {
    const head = pane.querySelector(':scope > .s2-gl-title');
    const body = pane.querySelector(':scope > .s2-gl-body');
    if (!head || !body) return;
    const id = 'global-' + head.textContent.trim().toLowerCase().replace(/[^a-z0-9]+/g, '-');
    track(makeCollapsible(pane, head, body, { id, defaultOpen: true, summary: () => '' }), pane);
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
