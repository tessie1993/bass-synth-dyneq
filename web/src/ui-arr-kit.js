// Small parts shared by the arrangement page: colour palette, sheet menus, name prompt, MIDI file bytes.
import { openSheet } from './ui-shell.js';

// Track and clip colours; the index is the colour number the engine stores.
export const ARR_PALETTE = [
  '#75c240', '#2ba6e1', '#e0a030', '#b96be0', '#e0607a', '#40c2b0', '#c8c240', '#8b9cf3',
  '#f08a4b', '#5fd0ff', '#9be36a', '#ff7ac8', '#c9a27a', '#7fe0c0', '#f2d24b', '#a8b4c0',
];

export const arrColorIndex = (hex) => Math.max(0, ARR_PALETTE.indexOf(hex));

// A sheet of buttons. items: { label, cls, fn, danger, active, disabled, keep } or { note } or { el }.
export function arrSheetMenu(title, items, opts = {}) {
  const box = document.createElement('div');
  box.className = 'arr-menu ' + (opts.cls || '');
  let grid = null;
  let h = null;
  items.forEach((it) => {
    if (!it) return;
    if (it.note || it.el) {
      grid = null;
      const n = it.el || document.createElement('div');
      if (it.note) {
        n.className = 'arr-menu-note';
        n.textContent = it.note;
      }
      box.appendChild(n);
      return;
    }
    if (!grid) {
      grid = document.createElement('div');
      grid.className = 'arr-menu-grid';
      box.appendChild(grid);
    }
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'arr-menu-btn ' + (it.cls || '') + (it.danger ? ' is-danger' : '') + (it.active ? ' is-active' : '');
    b.textContent = it.label;
    b.disabled = !!it.disabled;
    if (it.active != null) b.setAttribute('aria-pressed', String(!!it.active));
    b.addEventListener('click', () => {
      if (!it.keep && h) h.close();
      it.fn(b);
    });
    grid.appendChild(b);
  });
  h = openSheet({ title, content: box, onClose: opts.onClose });
  return h;
}

// Row of colour buttons. `current` is a hex colour; `extra` adds a first button (label) that picks null.
export function arrSwatches(current, pick, extra) {
  const sw = document.createElement('div');
  sw.className = 'arr-swatches';
  (extra ? [null, ...ARR_PALETTE] : ARR_PALETTE).forEach((c) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'arr-swatch' + (c === current ? ' is-active' : '') + (c ? '' : ' arr-swatch-track');
    if (c) b.style.background = c;
    else b.textContent = extra;
    b.setAttribute('aria-label', c ? 'Colour ' + (ARR_PALETTE.indexOf(c) + 1) : String(extra));
    b.addEventListener('click', () => {
      sw.querySelectorAll('.arr-swatch').forEach((x) => x.classList.toggle('is-active', x === b));
      pick(c);
    });
    sw.appendChild(b);
  });
  return sw;
}

export function arrAskName(title, current) {
  const v = window.prompt(title, current || '');
  return v == null ? '' : v.trim();
}

// Standard MIDI file (type 0, 960 PPQN) of a note list: { start, len, pitch, vel, mute } in ticks.
export function arrMidiFile(notes, lengthTicks, bpm, name) {
  const ev = [];
  notes.forEach((n) => {
    if (n.mute) return;
    const p = Math.max(0, Math.min(127, Math.round(n.pitch)));
    const v = Math.max(1, Math.min(127, Math.round((n.vel == null ? 0.8 : n.vel) * 127)));
    const s = Math.max(0, Math.round(n.start));
    ev.push([s, 1, [0x90, p, v]], [s + Math.max(1, Math.round(n.len)), 0, [0x80, p, 0]]);
  });
  ev.sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  const out = [];
  const vlq = (v) => {
    const b = [v & 0x7f];
    while ((v >>= 7) > 0) b.unshift((v & 0x7f) | 0x80);
    out.push(...b);
  };
  const meta = (type, bytes) => {
    out.push(0, 0xff, type);
    vlq(bytes.length);
    out.push(...bytes);
  };
  const nm = Array.from(new TextEncoder().encode(String(name || 'Clip').slice(0, 64)));
  meta(0x03, nm);
  const us = Math.round(60000000 / Math.max(20, bpm || 120));
  meta(0x51, [(us >> 16) & 255, (us >> 8) & 255, us & 255]);
  meta(0x58, [4, 2, 24, 8]);
  let t = 0;
  ev.forEach(([at, , bytes]) => {
    vlq(at - t);
    t = at;
    out.push(...bytes);
  });
  vlq(Math.max(0, Math.round(lengthTicks) - t));
  out.push(0xff, 0x2f, 0);
  const head = [0x4d, 0x54, 0x68, 0x64, 0, 0, 0, 6, 0, 0, 0, 1, 0x03, 0xc0, 0x4d, 0x54, 0x72, 0x6b, (out.length >>> 24) & 255, (out.length >> 16) & 255, (out.length >> 8) & 255, out.length & 255];
  return new Uint8Array([...head, ...out]);
}

// Tap / double-tap / long-press on one element (touch first; nothing needs hover).
// fns: { tap(e), double(e), long(e) }. A double-tap fires `tap` for the first touch and `double` for the second.
export function arrPress(el, fns, ms = 480) {
  let timer = 0;
  let down = null;
  let long = false;
  let lastTap = 0;
  el.addEventListener('pointerdown', (e) => {
    if (e.button > 0) return;
    down = { x: e.clientX, y: e.clientY };
    long = false;
    clearTimeout(timer);
    if (fns.long)
      timer = setTimeout(() => {
        long = true;
        if (navigator.vibrate) navigator.vibrate(10);
        fns.long(e);
      }, ms);
  });
  el.addEventListener('pointermove', (e) => {
    if (down && Math.hypot(e.clientX - down.x, e.clientY - down.y) > 10) {
      clearTimeout(timer);
      down = null;
    }
  });
  el.addEventListener('pointercancel', () => {
    clearTimeout(timer);
    down = null;
  });
  el.addEventListener('pointerup', (e) => {
    clearTimeout(timer);
    if (!down || long) return;
    down = null;
    const now = performance.now();
    if (fns.double && now - lastTap < 320) {
      lastTap = 0;
      fns.double(e);
      return;
    }
    lastTap = now;
    if (fns.tap) fns.tap(e);
  });
  el.addEventListener('contextmenu', (e) => e.preventDefault());
}

// bars.beats.sixteenths of a tick position.
export function arrFmtPos(tick, bpb) {
  const beats = Math.max(0, tick) / 960;
  return `${Math.floor(beats / bpb) + 1}.${(Math.floor(beats) % bpb) + 1}.${Math.floor((beats % 1) * 4) + 1}`;
}

export function arrBtn(label, cls, title, fn) {
  const b = document.createElement('button');
  b.type = 'button';
  b.className = cls;
  b.textContent = label;
  if (title) b.setAttribute('aria-label', title);
  if (fn) b.addEventListener('click', fn);
  return b;
}

export function arrDownload(bytes, fileName, mime = 'application/octet-stream') {
  const url = URL.createObjectURL(new Blob([bytes], { type: mime }));
  const a = document.createElement('a');
  a.href = url;
  a.download = fileName;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
