// Drag handles that resize an area of the page. Which areas have one, their limits and snap sizes, the BIG size
// and what a drag, a double tap or an arrow key gives are the Rust engine's (crates/dsp/src/layout.rs through
// crates/wasm/src/layout.rs): this module builds the handle, forwards its events and applies the size returned.
// A size of 0 is the area's built-in size. Sizes are kept per device class in sizeStore (ui-shell.js).

import { onLayoutReset, sizeStore } from './ui-shell.js';

const _rzAreas = new Set();
let _rzViewHost = null;
let _rzView = '';

// The viewport changed size: limits and the device class may have too
function _rzRelayout() {
  const view = `${window.innerWidth}x${window.innerHeight}`;
  if (!_rzViewHost || view === _rzView) return;
  _rzView = view;
  _rzViewHost.seqCall('lay_viewport', window.innerWidth, window.innerHeight);
  _rzAreas.forEach((a) => a.load());
}
window.addEventListener('resize', _rzRelayout);
onLayoutReset(() => _rzAreas.forEach((a) => a.set(0, false)));

// opts: host (WebAudioHost), area (its name in layout.rs), label, target (the element whose height is the size),
// place(handle) puts the handle in the page, apply(px, { compact, big }, user) shows a size (user: from a gesture).
export function attachResize({ host, area, label, target, place, apply }) {
  if (!_rzViewHost) {
    _rzViewHost = host;
    _rzRelayout();
  }
  const call = (fn, ...args) => host.seqCall(fn, host.seqTextIn(area), ...args);
  const handle = document.createElement('div');
  handle.className = 'rz-handle';
  handle.dataset.area = area;
  handle.tabIndex = 0;
  handle.setAttribute('role', 'separator');
  handle.setAttribute('aria-orientation', 'horizontal');
  handle.setAttribute('aria-label', `Resize ${label}`);
  handle.title = `Drag to resize the ${label}; double-tap for its default size`;
  const grip = document.createElement('span');
  grip.className = 'rz-grip';
  grip.setAttribute('aria-hidden', 'true');
  handle.appendChild(grip);
  place(handle);

  let size = 0;
  let dragging = false;
  const show = (px, user) => apply(px, { compact: !!call('lay_compact', px), big: !!call('lay_big', px) }, user);
  const api = {
    area,
    set(px, keep, user = keep) {
      size = px;
      show(px, user);
      if (px) handle.setAttribute('aria-valuenow', String(px));
      else handle.removeAttribute('aria-valuenow');
      if (!keep) return;
      sizeStore.set(host.seqText(call('lay_key')), px);
      _rzAreas.forEach((other) => {
        if (other !== api && other.area === area) other.set(px, false);
      });
    },
    load() {
      if (dragging) return;
      handle.hidden = !call('lay_handle');
      api.set(call('lay_stored', Number(sizeStore.get(host.seqText(call('lay_key')), 0))), false);
    },
    // The BIG button: a snap size of the same area
    toggleBig() {
      api.set(call('lay_toggle', size), true);
    },
    reset() {
      api.set(0, true, false);
    },
    compact: () => !!call('lay_compact', size),
  };

  handle.addEventListener('pointerdown', (e) => {
    if (e.button > 0 || dragging) return;
    const r = target.getBoundingClientRect();
    if (!call('lay_down', target.offsetHeight, r.height, e.clientY)) return;
    e.preventDefault();
    dragging = true;
    handle.classList.add('is-dragging');
    try {
      handle.setPointerCapture(e.pointerId);
    } catch (_) {}
  });
  handle.addEventListener('pointermove', (e) => {
    if (!dragging) return;
    const px = host.seqCall('lay_move', e.clientY);
    if (px > 0) show(px, true);
  });
  const end = (px) => {
    dragging = false;
    handle.classList.remove('is-dragging');
    if (px < 0) api.set(size, false);
    else api.set(px, true);
  };
  handle.addEventListener('pointerup', (e) => {
    if (dragging) end(host.seqCall('lay_up', e.clientY, e.timeStamp));
  });
  handle.addEventListener('pointercancel', () => {
    if (!dragging) return;
    host.seqCall('lay_cancel');
    end(-1);
  });
  handle.addEventListener('keydown', (e) => {
    if (e.key !== 'ArrowUp' && e.key !== 'ArrowDown') return;
    e.preventDefault();
    api.set(call('lay_step', size || target.offsetHeight, e.key === 'ArrowDown' ? 1 : -1), true);
  });

  _rzAreas.add(api);
  api.load();
  return api;
}
