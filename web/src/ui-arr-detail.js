// SONG page bottom: the action bar of the current selection and the docked DETAIL panel
// (drag handle, three heights, CLIP / DEVICES tabs, keyboard toggle).
import { arrBtn } from './ui-arr-kit.js';

export const ARR_DETAIL_BAR = 44;

// cb: { tab(t), height(h), keyboard() }
export function arrDetail(cb) {
  const el = document.createElement('section');
  el.className = 'arr-detail';
  el.dataset.height = 'bar';
  const head = document.createElement('div');
  head.className = 'arr-detail-head';
  const grip = document.createElement('div');
  grip.className = 'arr-detail-grip';
  grip.setAttribute('role', 'button');
  grip.setAttribute('aria-label', 'Detail panel size: tap or drag');
  grip.tabIndex = 0;
  grip.innerHTML = '<i></i>';
  const tabs = {};
  const tab = (id, label) => {
    const b = arrBtn(label, 'arr-detail-tab', label + ' tab', () => {
      setTab(id);
      if (cur.height === 'bar') setHeight('half');
      cb.tab(id);
    });
    b.dataset.tab = id;
    b.setAttribute('aria-pressed', 'false');
    tabs[id] = b;
    return b;
  };
  const title = document.createElement('span');
  title.className = 'arr-detail-title';
  const kb = arrBtn('⌨', 'arr-detail-kb', 'Show or hide the keyboard', () => cb.keyboard());
  kb.setAttribute('aria-pressed', 'false');
  const size = arrBtn('▴', 'arr-detail-size', 'Bigger or smaller', () => setHeight(cur.height === 'bar' ? 'half' : cur.height === 'half' ? 'full' : 'bar'));
  head.append(grip, tab('clip', 'CLIP'), tab('devices', 'DEVICES'), title, kb, size);
  const body = document.createElement('div');
  body.className = 'arr-detail-body';
  const clipHost = document.createElement('div');
  clipHost.className = 'arr-detail-pane arr-detail-clip';
  const devHost = document.createElement('div');
  devHost.className = 'arr-detail-pane arr-detail-devices';
  body.append(clipHost, devHost);
  el.append(head, body);

  const bar = document.createElement('div');
  bar.className = 'arr-actbar';
  bar.setAttribute('role', 'toolbar');
  bar.setAttribute('aria-label', 'Selection actions');
  bar.hidden = true;

  const cur = { tab: 'devices', height: 'bar', px: 0 };
  function setTab(t) {
    cur.tab = t;
    Object.keys(tabs).forEach((k) => {
      tabs[k].classList.toggle('is-active', k === t);
      tabs[k].setAttribute('aria-pressed', String(k === t));
    });
    clipHost.hidden = t !== 'clip';
    devHost.hidden = t !== 'devices';
    el.dataset.tab = t;
  }
  function setHeight(h) {
    cur.height = h;
    cur.px = 0;
    el.dataset.height = h;
    size.textContent = h === 'full' ? '▾' : '▴';
    cb.height(h);
  }

  // Drag on the head: live height, snapped to the nearest of the three heights on release.
  let drag = null;
  head.addEventListener('pointerdown', (e) => {
    if (e.target.closest('button') && e.target !== grip) return;
    drag = { y: e.clientY, h0: el.getBoundingClientRect().height, moved: false };
    try {
      head.setPointerCapture(e.pointerId);
    } catch (_) {}
  });
  head.addEventListener('pointermove', (e) => {
    if (!drag) return;
    const dy = drag.y - e.clientY;
    if (!drag.moved && Math.abs(dy) < 6) return;
    drag.moved = true;
    cur.px = Math.max(ARR_DETAIL_BAR, drag.h0 + dy);
    el.dataset.height = 'drag';
    cb.height('drag');
  });
  const endDrag = () => {
    if (!drag) return;
    const d = drag;
    drag = null;
    if (!d.moved) {
      setHeight(cur.height === 'bar' ? 'half' : 'bar');
      return;
    }
    const max = el.parentElement ? el.parentElement.getBoundingClientRect().height : 600;
    const f = cur.px / Math.max(1, max);
    setHeight(f < 0.22 ? 'bar' : f < 0.7 ? 'half' : 'full');
  };
  head.addEventListener('pointerup', endDrag);
  head.addEventListener('pointercancel', endDrag);

  // items: [{ label, fn, cls, active, disabled, danger }]
  function setActions(items) {
    bar.innerHTML = '';
    (items || []).forEach((it) => {
      if (!it) return;
      const b = arrBtn(it.label, 'arr-act ' + (it.cls || '') + (it.danger ? ' is-danger' : '') + (it.active ? ' is-active' : ''), it.title || it.label, () => it.fn(b));
      b.disabled = !!it.disabled;
      if (it.active != null) b.setAttribute('aria-pressed', String(!!it.active));
      bar.appendChild(b);
    });
    bar.hidden = !bar.children.length;
  }

  setTab('devices');
  return {
    el,
    bar,
    clipHost,
    devHost,
    setTab,
    setHeight,
    setActions,
    tab: () => cur.tab,
    height: () => cur.height,
    dragPx: () => cur.px,
    setTitle: (t) => (title.textContent = t || ''),
    setKeyboard: (on) => {
      kb.classList.toggle('is-active', !!on);
      kb.setAttribute('aria-pressed', String(!!on));
    },
  };
}
