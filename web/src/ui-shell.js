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
