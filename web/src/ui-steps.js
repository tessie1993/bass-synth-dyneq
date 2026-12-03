// Step lane editor of the MIDI effect step devices (STEP SEQUENCER, STEP ARP, RHYTHMIC ST_STEPS): one lane at a
// time as 16-step pages of bars or toggles, lane length and direction, playhead from the engine.
const ST_STEPS = 64;
const ST_PAGE = 16;
const ST_LANE_NAMES = {
  8: ['PITCH', 'VELOCITY', 'LENGTH', 'CHANCE', 'RATCHET', 'SLIDE', 'ON'],
  9: ['NOTE', 'OCTAVE', 'VELOCITY', 'LENGTH', 'CHANCE', 'RATCHET', 'ON'],
  10: [1, 2, 3, 4].flatMap((v) => [`V${v} HIT`, `V${v} VEL`, `V${v} SLIDE`]),
};
// Field ids of a lane's length and direction (-1 none).
const stLenField = (kind, lane) => (kind === 8 ? 4 + lane : kind === 9 ? 3 + lane : kind === 10 ? 8 + Math.floor(lane / 3) : -1);
const stDirField = (kind, lane) => (kind === 8 ? 11 + lane : kind === 9 ? 10 + lane : -1);
const ST_DIRS = ['FWD', 'BWD', 'PING', 'RND'];
const stClamp = (v, a, b) => Math.max(a, Math.min(b, v));

const ST_CSS = `
.st-root{display:flex;flex-direction:column;gap:4px;padding:4px;background:var(--bg-deep,#1b2025);color:var(--text-primary,#eefdff);font:12px var(--font-ui,system-ui);min-width:280px;overflow:hidden}
.st-row{display:flex;gap:4px;align-items:center;overflow-x:auto;scrollbar-width:none}
.st-row::-webkit-scrollbar{display:none}
.st-btn{flex:0 0 auto;min-width:40px;height:40px;padding:0 8px;border:1px solid var(--border-bevel,#384450);border-radius:6px;background:var(--bg-mod,#24292f);color:var(--text-secondary,#d7e2ec);font:600 11px var(--font-ui,system-ui);white-space:nowrap;touch-action:manipulation}
.st-btn.is-on{background:var(--s2-cyan,#2ba6e1);color:#06131c;border-color:var(--s2-cyan-bright,#8bcaf3)}
.st-btn:disabled{opacity:.4}
.st-val{flex:0 0 auto;min-width:36px;text-align:center;font:600 12px var(--font-mono,monospace)}
.st-lbl{flex:0 0 auto;color:var(--text-muted,#8a9ba8);font-size:11px;font-weight:700}
.st-canvas{width:100%;height:140px;touch-action:none;display:block;border-radius:6px;background:#15191d}
.st-empty{padding:12px;color:var(--text-muted,#8a9ba8)}
`;

const stEl = (tag, cls, text) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
};
const stBtn = (text, title, fn) => {
  const b = stEl('button', 'st-btn', text);
  b.type = 'button';
  b.setAttribute('aria-label', title);
  b.addEventListener('click', fn);
  return b;
};

export function mountStepEditor(host, ctx = {}, { track = 0, slot = 0 } = {}) {
  if (!document.getElementById('st-style')) {
    const st = stEl('style');
    st.id = 'st-style';
    st.textContent = ST_CSS;
    document.head.appendChild(st);
  }
  const engine = ctx.engine;
  const call = (fn, args = [], opts = {}) => Promise.resolve(engine ? engine.sessionCall(fn, args, opts) : { value: -1 }).catch(() => ({ value: -1, pcm: null }));
  const S = { track, slot, kind: 0, lanes: 0, lane: 0, info: [], steps: new Float32Array(ST_STEPS), len: 16, dir: 0, page: 0, pos: -1, posBusy: false, destroyed: false, dirty: true, stroke: null, w: 0, h: 0, dpr: 1 };

  const root = stEl('div', 'st-root');
  const tabs = stEl('div', 'st-row');
  const ctl = stEl('div', 'st-row');
  const pages = stEl('div', 'st-row');
  const canvas = stEl('canvas', 'st-canvas');
  const empty = stEl('div', 'st-empty', 'This device has no step lanes.');
  root.append(tabs, ctl, canvas, pages);
  if (host) host.appendChild(root);
  const g = canvas.getContext('2d');

  // ---------- engine ----------
  const field = async (f) => (await call('session_midifx_get', [S.track, S.slot, f])).value;
  const setField = (f, v) => call('session_midifx_set', [S.track, S.slot, f, v]);
  async function loadDevice() {
    S.kind = (await call('session_midifx_kind', [S.track, S.slot])).value | 0;
    S.lanes = S.kind > 0 ? (await call('session_midifx_lane_count', [S.kind])).value | 0 : 0;
    S.info = [];
    for (let l = 0; l < S.lanes; l++) {
      const q = async (w) => (await call('session_midifx_lane_info', [S.kind, l, w])).value;
      S.info.push({ min: await q(0), max: await q(1), def: await q(2), int: (await q(3)) >= 0.5 });
    }
    S.lane = stClamp(S.lane, 0, Math.max(0, S.lanes - 1));
    buildTabs();
    await loadLane();
  }
  async function loadLane() {
    if (!S.lanes) {
      if (!empty.parentNode) root.insertBefore(empty, canvas);
      canvas.style.display = 'none';
      syncCtl();
      return;
    }
    empty.remove();
    canvas.style.display = '';
    const r = await call('session_midifx_steps_read', [S.track, S.slot, S.lane], { readPcm: 1 });
    S.steps = new Float32Array(ST_STEPS);
    if (r.pcm) S.steps.set(r.pcm.subarray(0, ST_STEPS));
    const lf = stLenField(S.kind, S.lane);
    const df = stDirField(S.kind, S.lane);
    S.len = lf >= 0 ? stClamp((await field(lf)) | 0 || 16, 1, ST_STEPS) : ST_STEPS;
    S.dir = df >= 0 ? (await field(df)) | 0 : -1;
    S.page = stClamp(S.page, 0, Math.ceil(S.len / ST_PAGE) - 1);
    syncCtl();
    S.dirty = true;
  }
  const writeLane = () => {
    const buf = new Float32Array(S.steps);
    return call('session_midifx_steps_write', [S.track, S.slot, S.lane, ST_STEPS], { pcm: buf }).then(() => ctx.refresh && ctx.refresh());
  };

  // ---------- controls ----------
  function buildTabs() {
    tabs.textContent = '';
    const names = ST_LANE_NAMES[S.kind] || [];
    for (let l = 0; l < S.lanes; l++) {
      const b = stBtn(names[l] || 'LANE ' + (l + 1), 'Lane ' + (names[l] || l + 1), () => {
        S.lane = l;
        S.page = 0;
        buildTabs();
        loadLane();
      });
      b.classList.toggle('is-on', l === S.lane);
      tabs.appendChild(b);
    }
  }
  const lenVal = stEl('span', 'st-val');
  const lenDown = stBtn('−', 'Lane length down', () => setLen(S.len - 1));
  const lenUp = stBtn('+', 'Lane length up', () => setLen(S.len + 1));
  const dirBtn = stBtn('FWD', 'Lane direction', () => {
    const df = stDirField(S.kind, S.lane);
    if (df < 0) return;
    S.dir = (S.dir + 1) % 4;
    setField(df, S.dir);
    syncCtl();
  });
  const resetBtn = stBtn('RESET', 'Reset lane to defaults', async () => {
    for (let i = 0; i < ST_STEPS; i++) S.steps[i] = (await call('session_midifx_lane_default', [S.kind, S.lane, i])).value;
    writeLane();
    S.dirty = true;
  });
  const shiftL = stBtn('◀', 'Shift steps left', () => shift(1));
  const shiftR = stBtn('▶', 'Shift steps right', () => shift(-1));
  ctl.append(stEl('span', 'st-lbl', 'LEN'), lenDown, lenVal, lenUp, dirBtn, shiftL, shiftR, resetBtn);
  function setLen(v) {
    const lf = stLenField(S.kind, S.lane);
    if (lf < 0) return;
    S.len = stClamp(v, 1, ST_STEPS);
    setField(lf, S.len);
    S.page = stClamp(S.page, 0, Math.ceil(S.len / ST_PAGE) - 1);
    syncCtl();
    S.dirty = true;
  }
  // Rotates the first LEN steps.
  function shift(d) {
    const n = S.len;
    const cur = Array.from(S.steps.subarray(0, n));
    for (let i = 0; i < n; i++) S.steps[i] = cur[(i + d + n) % n];
    writeLane();
    S.dirty = true;
  }
  function syncCtl() {
    const has = S.lanes > 0;
    ctl.style.display = has ? '' : 'none';
    lenVal.textContent = String(S.len);
    const lf = stLenField(S.kind, S.lane);
    lenDown.disabled = lenUp.disabled = lf < 0;
    dirBtn.style.display = stDirField(S.kind, S.lane) >= 0 ? '' : 'none';
    dirBtn.textContent = ST_DIRS[S.dir] || 'FWD';
    pages.textContent = '';
    const np = Math.ceil(S.len / ST_PAGE);
    if (has && np > 1) {
      for (let p = 0; p < np; p++) {
        const b = stBtn(`${p * ST_PAGE + 1}-${Math.min(S.len, (p + 1) * ST_PAGE)}`, 'Steps page ' + (p + 1), () => {
          S.page = p;
          syncCtl();
          S.dirty = true;
        });
        b.classList.toggle('is-on', p === S.page);
        pages.appendChild(b);
      }
    }
  }

  // ---------- drawing ----------
  const info = () => S.info[S.lane] || { min: 0, max: 1, def: 0, int: false };
  const isToggle = () => {
    const i = info();
    return i.int && i.min === 0 && i.max === 1;
  };
  const colW = () => S.w / ST_PAGE;
  const norm = (v) => {
    const i = info();
    return i.max > i.min ? (v - i.min) / (i.max - i.min) : 0;
  };
  function resize() {
    const r = canvas.getBoundingClientRect();
    const dpr = window.devicePixelRatio || 1;
    const w = Math.max(1, Math.round(r.width));
    const h = Math.max(1, Math.round(r.height));
    if (w === S.w && h === S.h && dpr === S.dpr) return;
    Object.assign(S, { w, h, dpr });
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(h * dpr);
    S.dirty = true;
  }
  function draw() {
    S.dirty = false;
    g.setTransform(S.dpr, 0, 0, S.dpr, 0, 0);
    g.fillStyle = '#15191d';
    g.fillRect(0, 0, S.w, S.h);
    if (!S.lanes) return;
    const i = info();
    const cw = colW();
    const pad = 3;
    const top = 6;
    const bot = S.h - 16;
    const vy = (n) => bot - n * (bot - top);
    const zero = i.min < 0 ? vy(norm(0)) : bot;
    g.font = '600 11px system-ui, sans-serif';
    g.textAlign = 'center';
    g.textBaseline = 'middle';
    for (let c = 0; c < ST_PAGE; c++) {
      const s = S.page * ST_PAGE + c;
      const x = c * cw;
      const active = s < S.len;
      g.fillStyle = s === S.pos ? '#2a3640' : c % 4 === 0 ? '#1f252b' : '#1a1f24';
      g.fillRect(x + 1, 0, cw - 2, S.h);
      const v = S.steps[s];
      g.globalAlpha = active ? 1 : 0.3;
      if (isToggle()) {
        g.fillStyle = v >= 0.5 ? '#75c240' : '#2d353d';
        g.fillRect(x + pad, top + (bot - top) / 2 - 14, cw - pad * 2, 28);
      } else {
        const y = vy(stClamp(norm(v), 0, 1));
        g.fillStyle = s === S.pos ? '#8bcaf3' : '#2ba6e1';
        g.fillRect(x + pad, Math.min(y, zero), cw - pad * 2, Math.max(2, Math.abs(zero - y)));
        if (cw >= 20) {
          g.fillStyle = '#d7e2ec';
          g.fillText(String(i.int ? Math.round(v) : Math.round(v * 10) / 10), x + cw / 2, Math.min(y, zero) > top + 14 ? Math.min(y, zero) - 8 : top + 8);
        }
      }
      g.globalAlpha = 1;
      g.fillStyle = s === S.pos ? '#ffffff' : '#8a9ba8';
      g.fillText(String(s + 1), x + cw / 2, S.h - 8);
    }
    if (i.min < 0) {
      g.fillStyle = '#4b5864';
      g.fillRect(0, Math.round(zero), S.w, 1);
    }
  }

  // ---------- touch ----------
  const posOf = (e) => {
    const r = canvas.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  };
  const stepAt = (x) => S.page * ST_PAGE + stClamp(Math.floor(x / colW()), 0, ST_PAGE - 1);
  const valAt = (y) => {
    const i = info();
    const n = stClamp((S.h - 16 - y) / (S.h - 22), 0, 1);
    const v = i.min + n * (i.max - i.min);
    return i.int ? Math.round(v) : v;
  };
  function paint(p) {
    const s = stepAt(p.x);
    if (isToggle()) S.steps[s] = S.stroke.toggleTo;
    else S.steps[s] = valAt(p.y);
    S.dirty = true;
  }
  canvas.addEventListener('pointerdown', (e) => {
    if (!S.lanes || S.stroke) return;
    canvas.setPointerCapture && canvas.setPointerCapture(e.pointerId);
    const p = posOf(e);
    const s = stepAt(p.x);
    S.stroke = { id: e.pointerId, toggleTo: S.steps[s] >= 0.5 ? 0 : 1 };
    paint(p);
  });
  canvas.addEventListener('pointermove', (e) => {
    if (S.stroke && S.stroke.id === e.pointerId) paint(posOf(e));
  });
  const end = (e) => {
    if (!S.stroke || S.stroke.id !== e.pointerId) return;
    S.stroke = null;
    writeLane();
  };
  canvas.addEventListener('pointerup', end);
  canvas.addEventListener('pointercancel', end);

  // ---------- loop ----------
  let raf = 0;
  let lastPos = 0;
  function frame(now) {
    if (S.destroyed) return;
    raf = requestAnimationFrame(frame);
    if (!root.isConnected || root.offsetParent === null) return;
    resize();
    if (S.lanes && !S.posBusy && now - lastPos > 50) {
      lastPos = now;
      S.posBusy = true;
      call('session_midifx_step_pos', [S.track, S.slot, S.lane]).then((r) => {
        S.posBusy = false;
        const pos = r.value;
        if (pos !== S.pos) {
          S.pos = pos;
          if (pos >= 0 && !S.stroke && pos < S.len && Math.floor(pos / ST_PAGE) !== S.page) {
            S.page = Math.floor(pos / ST_PAGE);
            syncCtl();
          }
          S.dirty = true;
        }
      });
    }
    if (S.dirty) draw();
  }

  loadDevice();
  raf = requestAnimationFrame(frame);

  return {
    el: root,
    destroy() {
      S.destroyed = true;
      cancelAnimationFrame(raf);
      root.remove();
    },
    refresh() {
      loadDevice();
    },
    setDevice(t, s) {
      S.track = t;
      S.slot = s;
      S.page = 0;
      loadDevice();
    },
    setHeight(px) {
      canvas.style.height = Math.max(80, px) + 'px';
      S.dirty = true;
    },
  };
}
