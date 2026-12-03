// Touch widgets shared by the instrument device views.
export function icEl(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
}

export function icBtn(label, cls, fn, aria) {
  const b = icEl('button', 'inst-btn ' + (cls || ''), label);
  b.type = 'button';
  if (aria) b.setAttribute('aria-label', aria);
  if (fn) b.addEventListener('click', (e) => fn(e, b));
  return b;
}

export function icToggle(label, cls, on, fn, aria) {
  const b = icBtn(label, cls, () => {
    const v = !b.classList.contains('is-active');
    b.classList.toggle('is-active', v);
    b.setAttribute('aria-pressed', String(v));
    fn(v);
  }, aria);
  b.classList.toggle('is-active', !!on);
  b.setAttribute('aria-pressed', String(!!on));
  return b;
}

// Segmented switch; `opts` is a list of labels, the value is the index.
export function icSeg(opts, value, fn, cls, aria) {
  const box = icEl('div', 'inst-seg ' + (cls || ''));
  box.setAttribute('role', 'radiogroup');
  if (aria) box.setAttribute('aria-label', aria);
  const paint = (v) =>
    [...box.children].forEach((b, i) => {
      b.classList.toggle('is-active', i === v);
      b.setAttribute('aria-checked', String(i === v));
    });
  opts.forEach((label, i) => {
    const b = icBtn(label, 'inst-seg-btn', () => {
      paint(i);
      fn(i);
    });
    b.setAttribute('role', 'radio');
    b.dataset.value = String(i);
    box.appendChild(b);
  });
  paint(value);
  box.setValue = paint;
  return box;
}

export function icSelect(opts, value, fn, cls, aria) {
  const s = icEl('select', 'inst-select ' + (cls || ''));
  if (aria) s.setAttribute('aria-label', aria);
  opts.forEach((o, i) => {
    const [label, v] = Array.isArray(o) ? o : [o, i];
    const op = icEl('option', '', label);
    op.value = String(v);
    if (v === value) op.selected = true;
    s.appendChild(op);
  });
  s.addEventListener('change', () => fn(Number(s.value)));
  return s;
}

export const icFmt = {
  db: (v) => (v <= -69.9 ? '−∞ dB' : (v > 0 ? '+' : '') + v.toFixed(1) + ' dB'),
  pct: (v) => Math.round(v * 100) + ' %',
  pan: (v) => (Math.abs(v) < 0.005 ? 'C' : Math.round(Math.abs(v) * 50) + (v < 0 ? ' L' : ' R')),
  st: (v) => (v > 0 ? '+' : '') + Math.round(v) + ' st',
  ct: (v) => (v > 0 ? '+' : '') + Math.round(v) + ' ct',
  hz: (v) => (v >= 1000 ? (v / 1000).toFixed(v >= 10000 ? 1 : 2) + ' kHz' : v >= 100 ? Math.round(v) + ' Hz' : v.toFixed(v >= 10 ? 1 : 2) + ' Hz'),
  time: (v) => (v < 1 ? Math.round(v * 1000) + ' ms' : v.toFixed(2) + ' s'),
  int: (v) => String(Math.round(v)),
  num: (v) => (+v).toFixed(2),
};

// Slider row: label, range input and value text. `curve` 'log' spreads min..max logarithmically, 'pow' cubes.
export function icSlider({ label, key, min, max, step, value, fmt = icFmt.num, curve, onInput, onChange }) {
  const row = icEl('label', 'inst-field');
  if (key) row.dataset.field = key;
  const name = icEl('span', 'inst-field-name', label);
  const input = icEl('input');
  input.type = 'range';
  const val = icEl('span', 'inst-field-val');
  const lin = !curve;
  const toV = (u) => {
    if (curve === 'log') return min * Math.pow(max / min, u);
    if (curve === 'pow') return min + (max - min) * u * u * u;
    return u;
  };
  const toU = (v) => {
    if (curve === 'log') return Math.log(Math.max(min, v) / min) / Math.log(max / min);
    if (curve === 'pow') return Math.cbrt(Math.max(0, (v - min) / (max - min)));
    return v;
  };
  input.min = String(lin ? min : 0);
  input.max = String(lin ? max : 1);
  input.step = String(lin ? step || (max - min) / 200 : 0.001);
  const quant = (v) => (step && !lin ? Math.round(v / step) * step : v);
  input.value = String(toU(value));
  val.textContent = fmt(value);
  input.addEventListener('input', () => {
    const v = quant(toV(Number(input.value)));
    val.textContent = fmt(v);
    onInput(v);
  });
  if (onChange) input.addEventListener('change', () => onChange(quant(toV(Number(input.value)))));
  row.append(name, input, val);
  row.setValue = (v) => {
    input.value = String(toU(v));
    val.textContent = fmt(v);
  };
  return row;
}

export function icTabs(defs, initial, cls) {
  const root = icEl('div', 'inst-tabs-root ' + (cls || ''));
  const bar = icEl('div', 'inst-tabs');
  bar.setAttribute('role', 'tablist');
  const body = icEl('div', 'inst-tab-body');
  root.append(bar, body);
  let cur = initial || defs[0].id;
  const show = (id) => {
    cur = id;
    [...bar.children].forEach((b) => {
      const on = b.dataset.tab === id;
      b.classList.toggle('is-active', on);
      b.setAttribute('aria-selected', String(on));
    });
    body.innerHTML = '';
    const d = defs.find((x) => x.id === id) || defs[0];
    body.dataset.tab = d.id;
    d.render(body);
  };
  defs.forEach((d) => {
    const b = icBtn(d.label, 'inst-tab', () => show(d.id));
    b.dataset.tab = d.id;
    b.setAttribute('role', 'tab');
    if (d.hidden) b.hidden = true;
    bar.appendChild(b);
  });
  root.show = show;
  root.current = () => cur;
  root.refresh = () => show(cur);
  root.setHidden = (id, h) => {
    const b = bar.querySelector(`[data-tab="${id}"]`);
    if (b) b.hidden = h;
    if (h && cur === id) show(defs[0].id);
  };
  show(cur);
  return root;
}

// Menu laid over `host`; `items` are [label, cls, fn, danger]. Returns a close function.
export function icMenu(host, title, items, extra) {
  const veil = icEl('div', 'inst-menu-veil');
  const box = icEl('div', 'inst-menu');
  box.setAttribute('role', 'menu');
  box.appendChild(icEl('div', 'inst-menu-title', title));
  const close = () => veil.remove();
  if (extra) box.appendChild(extra);
  const grid = icEl('div', 'inst-menu-grid');
  items.filter(Boolean).forEach(([label, cls, fn, danger]) => {
    const b = icBtn(label, 'inst-menu-btn ' + cls + (danger ? ' is-danger' : ''), () => {
      close();
      fn();
    });
    b.setAttribute('role', 'menuitem');
    grid.appendChild(b);
  });
  box.appendChild(grid);
  box.appendChild(icBtn('CLOSE', 'inst-menu-close', close));
  veil.appendChild(box);
  veil.addEventListener('pointerdown', (e) => {
    if (e.target === veil) close();
  });
  host.appendChild(veil);
  return close;
}

// Tap and long-press on one element. `down(e)` fires at once, `tap(e)` on a short release, `long(e)` after the hold.
export function icPress(el, { down, tap, long, up, ms = 500 }) {
  let timer = 0;
  let st = null;
  el.addEventListener('pointerdown', (e) => {
    e.preventDefault();
    st = { x: e.clientX, y: e.clientY, long: false, id: e.pointerId };
    try {
      el.setPointerCapture(e.pointerId);
    } catch (_) {}
    if (down) down(e);
    clearTimeout(timer);
    if (long)
      timer = setTimeout(() => {
        if (!st) return;
        st.long = true;
        if (navigator.vibrate) navigator.vibrate(10);
        long(e);
      }, ms);
  });
  el.addEventListener('pointermove', (e) => {
    if (st && Math.hypot(e.clientX - st.x, e.clientY - st.y) > 12) clearTimeout(timer);
  });
  const end = (e) => {
    if (!st || e.pointerId !== st.id) return;
    clearTimeout(timer);
    const s = st;
    st = null;
    if (up) up(e);
    if (!s.long && e.type === 'pointerup' && tap) tap(e);
  };
  el.addEventListener('pointerup', end);
  el.addEventListener('pointercancel', end);
  el.addEventListener('contextmenu', (e) => e.preventDefault());
}

export function icFitCanvas(cv, h) {
  const dpr = Math.min(2, window.devicePixelRatio || 1);
  const w = cv.clientWidth || 300;
  if (cv.width !== Math.round(w * dpr) || cv.height !== Math.round(h * dpr)) {
    cv.width = Math.round(w * dpr);
    cv.height = Math.round(h * dpr);
  }
  const g = cv.getContext('2d');
  if (g) g.setTransform(dpr, 0, 0, dpr, 0, 0);
  return [g, w];
}

// Min/max columns of the left channel between fractions a..b of the sample.
export function icWaveColumns(pcm, a, b, cols) {
  const out = new Float32Array(cols * 2);
  const n = pcm.length;
  const f0 = a * n;
  const span = (b - a) * n;
  for (let x = 0; x < cols; x++) {
    const i0 = Math.max(0, Math.floor(f0 + (x / cols) * span));
    const i1 = Math.min(n, Math.max(i0 + 1, Math.floor(f0 + ((x + 1) / cols) * span)));
    const inc = Math.max(1, ((i1 - i0) / 48) | 0);
    let lo = 1;
    let hi = -1;
    for (let i = i0; i < i1; i += inc) {
      const v = pcm[i];
      if (v < lo) lo = v;
      if (v > hi) hi = v;
    }
    if (lo > hi) lo = hi = 0;
    out[x * 2] = lo;
    out[x * 2 + 1] = hi;
  }
  return out;
}

export function icDrawWave(g, cols, x0, y0, w, h, color) {
  const mid = y0 + h / 2;
  const amp = h / 2 - 2;
  g.strokeStyle = color;
  g.beginPath();
  const n = cols.length / 2;
  for (let x = 0; x < n; x++) {
    const px = x0 + (x / n) * w + 0.5;
    g.moveTo(px, mid - cols[x * 2 + 1] * amp);
    g.lineTo(px, mid - cols[x * 2] * amp + 1);
  }
  g.stroke();
}

// Nearest rising zero crossing of `pcm` around frame `i`.
export function icZeroCross(pcm, i, reach = 2048) {
  const n = pcm.length;
  i = Math.max(1, Math.min(n - 1, Math.round(i)));
  for (let d = 0; d < reach; d++) {
    const a = i + d;
    if (a < n && pcm[a - 1] <= 0 && pcm[a] > 0) return a;
    const b = i - d;
    if (b >= 1 && pcm[b - 1] <= 0 && pcm[b] > 0) return b;
  }
  return i;
}

// Envelope graph with draggable points. kind 'adsr' edits a/d/s/r, 'ahd' edits a/h/d.
// `get()` returns the values, `set(key, v)` stores one, `max` is the longest time of a stage in seconds.
export function icEnvGraph({ kind = 'adsr', get, set, done, max = 10, color = '#2ba6e1', cls, aria }) {
  const H = 132;
  const cv = icEl('canvas', 'inst-env ' + (cls || ''));
  cv.style.touchAction = 'none';
  cv.setAttribute('role', 'img');
  cv.setAttribute('aria-label', aria || 'Envelope');
  const PAD = 14;
  const tU = (t) => Math.cbrt(Math.max(0, Math.min(1, t / max)));
  const uT = (u) => max * Math.pow(Math.max(0, Math.min(1, u)), 3);
  function points(w) {
    const v = get();
    const seg = (w - PAD * 2) / (kind === 'adsr' ? 4 : 3);
    const top = PAD;
    const bot = H - PAD;
    const xa = PAD + tU(v.a) * seg;
    if (kind === 'adsr') {
      const xd = xa + tU(v.d) * seg;
      const ys = bot - v.s * (bot - top);
      const xh = xd + seg * 0.6;
      const xr = xh + tU(v.r) * seg;
      return { line: [[PAD, bot], [xa, top], [xd, ys], [xh, ys], [xr, bot]], handles: [['a', xa, top], ['d', xd, ys], ['r', xr, bot]], seg, top, bot };
    }
    const xh = xa + (v.hInf ? seg : tU(v.h) * seg);
    const xd = xh + tU(v.d) * seg;
    return { line: [[PAD, bot], [xa, top], [xh, top], [xd, bot]], handles: [['a', xa, top], ['h', xh, top], ['d', xd, bot]], seg, top, bot };
  }
  function draw() {
    const [g, w] = icFitCanvas(cv, H);
    if (!g) return;
    g.fillStyle = '#10161b';
    g.fillRect(0, 0, w, H);
    const p = points(w);
    g.strokeStyle = 'rgba(139,202,243,0.12)';
    g.beginPath();
    for (let i = 1; i < 4; i++) {
      g.moveTo(PAD, p.top + ((p.bot - p.top) * i) / 4 + 0.5);
      g.lineTo(w - PAD, p.top + ((p.bot - p.top) * i) / 4 + 0.5);
    }
    g.stroke();
    g.beginPath();
    p.line.forEach(([x, y], i) => (i ? g.lineTo(x, y) : g.moveTo(x, y)));
    g.strokeStyle = color;
    g.lineWidth = 2;
    g.stroke();
    g.lineTo(p.line[0][0], p.bot);
    g.globalAlpha = 0.15;
    g.fillStyle = color;
    g.fill();
    g.globalAlpha = 1;
    g.lineWidth = 1;
    p.handles.forEach(([k, x, y]) => {
      g.beginPath();
      g.arc(x, y, drag && drag.k === k ? 9 : 7, 0, Math.PI * 2);
      g.fillStyle = '#eefdff';
      g.fill();
      g.strokeStyle = color;
      g.stroke();
    });
  }
  let drag = null;
  const pos = (e) => {
    const r = cv.getBoundingClientRect();
    return [e.clientX - r.left, e.clientY - r.top];
  };
  cv.addEventListener('pointerdown', (e) => {
    e.preventDefault();
    const [x, y] = pos(e);
    const p = points(cv.clientWidth || 300);
    let best = null;
    p.handles.forEach(([k, hx, hy]) => {
      const d = Math.hypot(hx - x, hy - y);
      if (!best || d < best.d) best = { k, d, hx };
    });
    if (!best) return;
    drag = { k: best.k, x0: x, v0: { ...get() } };
    try {
      cv.setPointerCapture(e.pointerId);
    } catch (_) {}
    draw();
  });
  cv.addEventListener('pointermove', (e) => {
    if (!drag) return;
    const [x, y] = pos(e);
    const p = points(cv.clientWidth || 300);
    const du = (x - drag.x0) / p.seg;
    const v0 = drag.v0;
    const moveT = (key, base) => set(key, Math.max(0, uT(tU(base) + du)));
    if (drag.k === 'a') moveT('a', v0.a);
    else if (drag.k === 'r') moveT('r', v0.r);
    else if (drag.k === 'h') moveT('h', v0.hInf ? max : v0.h);
    else {
      moveT('d', v0.d);
      if (kind === 'adsr') set('s', Math.max(0, Math.min(1, (p.bot - y) / (p.bot - p.top))));
    }
    draw();
  });
  const end = () => {
    if (!drag) return;
    drag = null;
    draw();
    if (done) done();
  };
  cv.addEventListener('pointerup', end);
  cv.addEventListener('pointercancel', end);
  cv.draw = draw;
  requestAnimationFrame(draw);
  return cv;
}

// One octave of keys with an octave shift. `note(n, vel)` plays, vel 0 releases.
export function icKeyStrip({ octave = 3, note, label }) {
  const root = icEl('div', 'inst-keys-row');
  let oct = octave;
  const keys = icEl('div', 'inst-keys');
  const lbl = icEl('span', 'inst-keys-oct');
  const held = new Map();
  const base = () => (oct + 2) * 12;
  const paint = () => {
    lbl.textContent = 'C' + oct;
    [...keys.children].forEach((b, i) => (b.textContent = label ? label(base() + i) : ''));
  };
  const down = icBtn('OCT −', 'inst-oct-down', () => {
    oct = Math.max(-2, oct - 1);
    paint();
  }, 'Octave down');
  const upB = icBtn('OCT +', 'inst-oct-up', () => {
    oct = Math.min(7, oct + 1);
    paint();
  }, 'Octave up');
  for (let i = 0; i < 12; i++) {
    const b = icEl('button', 'inst-key' + ([1, 3, 6, 8, 10].includes(i) ? ' is-black' : ''));
    b.type = 'button';
    b.dataset.key = String(i);
    b.style.touchAction = 'none';
    b.addEventListener('pointerdown', (e) => {
      e.preventDefault();
      const n = base() + i;
      const r = b.getBoundingClientRect();
      const vel = Math.max(0.2, Math.min(1, 0.3 + 0.7 * ((e.clientY - r.top) / Math.max(1, r.height))));
      held.set(e.pointerId, n);
      try {
        b.setPointerCapture(e.pointerId);
      } catch (_) {}
      b.classList.add('is-down');
      note(n, vel);
    });
    const off = (e) => {
      if (!held.has(e.pointerId)) return;
      note(held.get(e.pointerId), 0);
      held.delete(e.pointerId);
      b.classList.remove('is-down');
    };
    b.addEventListener('pointerup', off);
    b.addEventListener('pointercancel', off);
    b.addEventListener('contextmenu', (e) => e.preventDefault());
    keys.appendChild(b);
  }
  const side = icEl('div', 'inst-keys-side');
  side.append(upB, lbl, down);
  root.append(keys, side);
  root.setOctave = (o) => {
    oct = o;
    paint();
  };
  root.release = () => {
    held.forEach((n) => note(n, 0));
    held.clear();
  };
  paint();
  return root;
}
