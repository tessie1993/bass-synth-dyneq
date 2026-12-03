// Ported from SoundCraft (MIT OR Apache-2.0), crates/ui-egui/src/widgets.rs, mix_window.rs, mix_window/sends.rs, app/audio.rs
// MIX page: one channel strip per track, the returns and MASTER; fader, meter, pan, sends, record / solo / mute.
import { arrPress, arrBtn, arrAskName } from './ui-arr-kit.js';
import { openSheet } from './ui-shell.js';

// Fader taper: position 0..1 <-> dB (-inf..+12); the top 75 % spans -24..+12.
export function mxPosToDb(pos) {
  const p = Number.isFinite(pos) ? Math.max(0, Math.min(1, pos)) : 0;
  if (p <= 0) return -144;
  return p >= 0.25 ? -24 + ((p - 0.25) / 0.75) * 36 : -24 - Math.pow(1 - p / 0.25, 1.5) * 120;
}
export function mxDbToPos(db) {
  const d = Number.isFinite(db) ? db : -144;
  if (d <= -144) return 0;
  if (d >= -24) return Math.min(1, 0.25 + ((Math.min(12, d) + 24) / 36) * 0.75);
  const x = Math.pow(Math.max(0, Math.min(1, (-24 - d) / 120)), 1 / 1.5);
  return Math.max(0, (1 - x) * 0.25);
}
const mxGainToDb = (g) => (g > 1e-7 ? 20 * Math.log10(g) : -144);
const mxDbToGain = (db) => (db <= -143.9 ? 0 : Math.min(4, Math.pow(10, db / 20)));

// dB -> meter position: -80..-40 bottom 10 %, -40..-20 20 %, -20..0 70 %.
export function mxMeterPos(db) {
  if (!Number.isFinite(db) || db <= -80) return 0;
  if (db >= 0) return 1;
  if (db < -40) return ((db + 80) / 40) * 0.1;
  if (db < -20) return 0.1 + ((db + 40) / 20) * 0.2;
  return 0.3 + ((db + 20) / 20) * 0.7;
}
const mxLevelPos = (v) => mxMeterPos(v <= 1e-6 ? -80 : 20 * Math.log10(v));
const MX_METER_MARKS = [0, -5, -10, -15, -20, -30, -40, -60];
const MX_FADER_MARKS = [12, 6, 0, -5, -10, -15, -20, -30, -40, -60];

export function mxDbText(db) {
  return db <= -143.9 ? '-inf' : db.toFixed(1);
}
export function mxPanText(v) {
  const n = Math.round(v * 100);
  return n === 0 ? '0' : n < 0 ? '<' + -n : n + '>';
}
// Typed volume: "-6 dB", "+3,5", "off" / "-inf".
export function mxParseDb(text) {
  const c = String(text).trim().toLowerCase().replace('db', '').replace(',', '.').trim();
  if (c === '-inf' || c === '-infinity' || c === 'off') return -144;
  if (!/^[-+]?\d*\.?\d+$/.test(c)) return null;
  const v = parseFloat(c);
  return Number.isFinite(v) ? Math.max(-144, Math.min(12, v)) : null;
}
// Typed pan: "<45", "L45", "45>", "R45", "-0.5", "30".
export function mxParsePan(text) {
  const c = String(text).trim().toLowerCase().replace(',', '.');
  let sign = 1;
  let n = c;
  if (c.startsWith('<') || c.startsWith('l')) {
    sign = -1;
    n = c.slice(1);
  } else if (c.endsWith('>')) n = c.slice(0, -1);
  else if (c.startsWith('r')) n = c.slice(1);
  n = n.trim();
  if (!/^[-+]?\d*\.?\d+$/.test(n)) return null;
  const raw = parseFloat(n) * sign;
  const v = n.includes('.') && Math.abs(raw) <= 1 ? raw : raw / 100;
  return Number.isFinite(v) ? Math.max(-1, Math.min(1, v)) : null;
}

// Meter ballistics: instant attack, ~26 dB/s fall, 2 s peak hold, sticky clip.
export function mxFeedMeter(d, peak, dt) {
  const fall = Math.pow(10, (-26 * dt) / 20);
  for (let c = 0; c < 2; c++) {
    const v = peak[c] || 0;
    const nv = v >= d.level[c] ? v : Math.max(d.level[c] * fall, v);
    d.level[c] = nv < 1e-5 ? 0 : nv;
    if (v > 0 && v >= d.hold[c]) {
      d.hold[c] = v;
      d.holdAge = 0;
    }
    if (v >= 1) d.clip = true;
  }
  d.holdAge += dt;
  if (d.holdAge > 2) {
    d.hold = d.level.slice();
    d.holdAge = 0;
  }
}
const mxMeterNew = () => ({ level: [0, 0], hold: [0, 0], holdAge: 0, clip: false });

let mxStyled = false;
function mxStyle() {
  if (mxStyled) return;
  mxStyled = true;
  const s = document.createElement('style');
  s.textContent = `
.mx-page{position:fixed;left:0;right:0;top:0;bottom:var(--mx-bottom,0px);z-index:60;display:flex;flex-direction:column;background:#11171c;color:#dfeef5}
.mx-page[hidden]{display:none}
.mx-head{display:flex;gap:6px;align-items:center;padding:6px;border-bottom:1px solid #26323a;overflow-x:auto;flex:0 0 auto}
.mx-title{font-weight:800;letter-spacing:.08em;margin-right:auto;padding:0 6px}
.mx-strips{flex:1 1 auto;display:flex;gap:2px;overflow-x:auto;overflow-y:hidden;padding:4px;touch-action:pan-x}
.mx-strip{flex:0 0 auto;width:84px;display:flex;flex-direction:column;gap:4px;background:#182128;border:1px solid #25313a;border-radius:6px;padding:4px;box-sizing:border-box}
.mx-page.is-narrow .mx-strip{width:62px}
.mx-strip.is-selected{background:#1d2b35;border-color:var(--s2-cyan,#2ba6e1)}
.mx-strip.is-master{margin-left:6px;border-color:#4a5a66}
.mx-fx{min-height:32px;font-size:11px}
.mx-knobs{display:flex;justify-content:space-around;gap:2px}
.mx-knob{display:flex;flex-direction:column;align-items:center;font-size:9px;color:#9fb3bf;touch-action:none;user-select:none}
.mx-knob canvas{width:34px;height:34px}
.mx-knob.is-pre span{color:#ffd34d}
.mx-page.is-narrow .mx-knob canvas{width:26px;height:26px}
.mx-keys{display:flex;gap:2px}
.mx-key{flex:1 1 0;min-height:32px;min-width:0;padding:0;border-radius:4px;border:1px solid #34434d;background:#1c252c;color:#dfeef5;font:inherit;font-size:11px;font-weight:800}
.mx-key.mx-r.is-active{background:#c0392b;border-color:#e74c3c;color:#fff}
.mx-key.mx-s.is-active{background:var(--s2-cyan,#2ba6e1);color:#111}
.mx-key.mx-m.is-active{background:#e0a030;color:#111;border-color:#e0a030}
.mx-key.mx-m.is-implied{background:#4a3a1a}
.mx-fm{flex:1 1 auto;min-height:120px;position:relative;touch-action:none}
.mx-fm canvas{position:absolute;inset:0;width:100%;height:100%}
.mx-read{min-height:28px;font-size:11px;font-family:var(--font-mono,monospace);background:#0e1418;border:1px solid #2b3842;border-radius:4px;color:#eefdff;padding:0}
.mx-name{min-height:34px;border-radius:4px;padding:2px;font-size:11px;font-weight:800;color:#111;background:var(--trk,#8b9caa);overflow:hidden;white-space:nowrap;text-overflow:ellipsis;text-align:center;line-height:30px;touch-action:manipulation}
.mx-note{font-size:9px;color:#9fb3bf;min-height:11px;overflow:hidden;white-space:nowrap;text-overflow:ellipsis}
.mx-snap{min-width:40px}
.mx-snap.has-snap{border-color:#75c240}
.mx-loud{font-variant-numeric:tabular-nums;font-size:11px;white-space:nowrap}
.mx-key.mx-p.is-active{background:#9b7bd8;color:#111;border-color:#9b7bd8}
.mx-key.mx-g.is-active{background:#3c8f6a;color:#fff;border-color:#3c8f6a}
.mx-key.mx-s.is-safe{box-shadow:inset 0 -3px 0 #ffd34d}
.mx-vca{display:grid;grid-template-columns:auto 1fr auto auto;gap:6px;align-items:center}
`;
  document.head.appendChild(s);
}

function mxFitCanvas(cv) {
  const r = cv.getBoundingClientRect();
  const dpr = window.devicePixelRatio || 1;
  const w = Math.max(1, Math.round(r.width * dpr));
  const h = Math.max(1, Math.round(r.height * dpr));
  if (cv.width !== w || cv.height !== h) {
    cv.width = w;
    cv.height = h;
  }
  const g = cv.getContext('2d');
  g.setTransform(dpr, 0, 0, dpr, 0, 0);
  return [g, r.width, r.height];
}

// Rotary knob on a canvas: value 0..1, drag up/down.
function mxKnob(label, opts) {
  const el = document.createElement('div');
  el.className = 'mx-knob';
  const cv = document.createElement('canvas');
  const cap = document.createElement('span');
  el.append(cv, cap);
  el.setAttribute('role', 'slider');
  el.setAttribute('aria-label', label);
  let v = 0;
  function paint() {
    const [g, w, h] = mxFitCanvas(cv);
    const c = Math.min(w, h) / 2;
    g.clearRect(0, 0, w, h);
    const a0 = Math.PI * 0.75;
    const a1 = Math.PI * 2.25;
    g.lineWidth = 3;
    g.strokeStyle = '#2b3842';
    g.beginPath();
    g.arc(w / 2, h / 2, c - 3, a0, a1);
    g.stroke();
    g.strokeStyle = opts.color || '#2ba6e1';
    g.beginPath();
    if (opts.bipolar) {
      const mid = (a0 + a1) / 2;
      const at = a0 + (a1 - a0) * v;
      g.arc(w / 2, h / 2, c - 3, Math.min(mid, at), Math.max(mid, at));
    } else g.arc(w / 2, h / 2, c - 3, a0, a0 + (a1 - a0) * v);
    g.stroke();
    const at = a0 + (a1 - a0) * v;
    g.strokeStyle = '#eefdff';
    g.lineWidth = 2;
    g.beginPath();
    g.moveTo(w / 2 + Math.cos(at) * c * 0.2, h / 2 + Math.sin(at) * c * 0.2);
    g.lineTo(w / 2 + Math.cos(at) * (c - 5), h / 2 + Math.sin(at) * (c - 5));
    g.stroke();
  }
  let drag = null;
  el.addEventListener('pointerdown', (e) => {
    try {
      el.setPointerCapture(e.pointerId);
    } catch (_) {}
    drag = { y: e.clientY, v, moved: false };
  });
  el.addEventListener('pointermove', (e) => {
    if (!drag) return;
    const dy = drag.y - e.clientY;
    if (!drag.moved && Math.abs(dy) < 4) return;
    drag.moved = true;
    opts.onDrag(drag.v + dy / 160);
  });
  const end = () => {
    if (drag && drag.moved && opts.onEnd) opts.onEnd();
    drag = null;
  };
  el.addEventListener('pointerup', end);
  el.addEventListener('pointercancel', end);
  arrPress(el, { tap: () => opts.onTap && opts.onTap(), double: () => opts.onReset(), long: () => opts.onLong && opts.onLong() });
  return {
    el,
    set(nv, text) {
      v = Math.max(0, Math.min(1, nv));
      cap.textContent = text;
      el.setAttribute('aria-valuetext', text);
      paint();
    },
    paint,
    setPre(on) {
      el.classList.toggle('is-pre', !!on);
    },
  };
}

// Fader (left) and stereo meter (right) on one canvas. Two fingers or a long hold give fine steps.
function mxFaderMeter(name, opts) {
  const el = document.createElement('div');
  el.className = 'mx-fm';
  const cv = document.createElement('canvas');
  el.appendChild(cv);
  el.setAttribute('role', 'slider');
  el.setAttribute('aria-label', name + ' level');
  let db = 0;
  let meter = null;
  let hasMeter = true;
  const CAP_H = 30;
  const geo = (w, h) => {
    const fw = w * 0.56;
    return { fx: fw * 0.62, top: CAP_H / 2 + 6, bot: h - CAP_H / 2 - 2, fw, mx0: fw + 4, mx1: w - 2 };
  };
  function paint() {
    const [g, w, h] = mxFitCanvas(cv);
    g.clearRect(0, 0, w, h);
    const G = geo(w, h);
    const span = G.bot - G.top;
    g.font = '8px sans-serif';
    g.textAlign = 'right';
    g.textBaseline = 'middle';
    let last = -1e9;
    for (const m of MX_FADER_MARKS) {
      const y = G.bot - span * mxDbToPos(m);
      g.strokeStyle = 'rgba(159,179,191,0.6)';
      g.beginPath();
      g.moveTo(G.fx - 8, y + 0.5);
      g.lineTo(G.fx - 3, y + 0.5);
      g.stroke();
      if (y - last >= 9 && G.fx - 14 > 6) {
        g.fillStyle = '#9fb3bf';
        g.fillText(String(Math.abs(m)), G.fx - 10, y);
        last = y;
      }
    }
    g.fillStyle = '#0b1014';
    g.fillRect(G.fx - 2, G.top, 4, span);
    const y = G.bot - span * mxDbToPos(db);
    const cw = Math.min(18, Math.max(14, G.fw * 0.4));
    const grad = g.createLinearGradient(0, y - CAP_H / 2, 0, y + CAP_H / 2);
    grad.addColorStop(0, '#ececec');
    grad.addColorStop(1, '#686868');
    g.fillStyle = grad;
    g.fillRect(G.fx - cw / 2, y - CAP_H / 2, cw, CAP_H);
    g.fillStyle = '#1e1e1e';
    g.fillRect(G.fx - cw / 2, y - 1, cw, 2);
    const mtop = 6;
    const mbot = h - 2;
    const mh = mbot - mtop;
    const mw = (G.mx1 - G.mx0 - 2) / 2;
    if (!hasMeter) {
      g.fillStyle = '#0b1014';
      g.fillRect(G.mx0, mtop, G.mx1 - G.mx0, mh);
      return;
    }
    const d = meter || mxMeterNew();
    g.fillStyle = d.clip ? '#e74c3c' : '#3a2424';
    g.fillRect(G.mx0, 0, G.mx1 - G.mx0, 4);
    const amber = mxMeterPos(-12);
    const red = mxMeterPos(-3);
    const zones = [
      [0, amber, '#3fbf5a'],
      [amber, red, '#e8c440'],
      [red, 1, '#e74c3c'],
    ];
    for (let c = 0; c < 2; c++) {
      const x = G.mx0 + c * (mw + 2);
      g.fillStyle = '#0b1014';
      g.fillRect(x, mtop, mw, mh);
      const lit = mxLevelPos(d.level[c]);
      for (const [lo, hi, col] of zones) {
        const top = Math.max(lo, Math.min(hi, lit));
        g.globalAlpha = 0.18;
        g.fillStyle = col;
        g.fillRect(x, mbot - mh * hi, mw, mh * (hi - top));
        g.globalAlpha = 1;
        if (top > lo) g.fillRect(x, mbot - mh * top, mw, mh * (top - lo));
      }
      const held = mxLevelPos(d.hold[c]);
      if (held > 0.01) {
        g.fillStyle = (zones.find((z) => held <= z[1]) || zones[2])[2];
        g.fillRect(x, mbot - mh * held - 1, mw, 2);
      }
    }
    g.fillStyle = 'rgba(0,0,0,0.35)';
    for (const m of MX_METER_MARKS.slice(1)) g.fillRect(G.mx0, Math.round(mbot - mh * mxMeterPos(m)), G.mx1 - G.mx0, 1);
  }
  const pointers = new Map();
  let drag = null;
  let holdT = 0;
  el.addEventListener('pointerdown', (e) => {
    try {
      el.setPointerCapture(e.pointerId);
    } catch (_) {}
    pointers.set(e.pointerId, e.clientY);
    const r = cv.getBoundingClientRect();
    const G = geo(r.width, r.height);
    if (e.clientX - r.left > G.mx0 && pointers.size === 1) {
      if (meter) meter.clip = false;
      drag = null;
      paint();
      return;
    }
    if (!drag) {
      drag = { id: e.pointerId, y: e.clientY, pos: mxDbToPos(db), fine: false, moved: false, span: G.bot - G.top };
      clearTimeout(holdT);
      holdT = setTimeout(() => drag && !drag.moved && (drag.fine = true), 450);
    } else drag.fine = true;
  });
  el.addEventListener('pointermove', (e) => {
    if (!drag || e.pointerId !== drag.id) return;
    const dy = e.clientY - drag.y;
    if (!drag.moved && Math.abs(dy) < 3) return;
    drag.moved = true;
    drag.pos -= (dy / Math.max(40, drag.span)) * (drag.fine ? 0.1 : 1);
    drag.pos = Math.max(0, Math.min(1, drag.pos));
    drag.y = e.clientY;
    opts.onDrag(Math.min(12, mxPosToDb(drag.pos)));
  });
  const up = (e) => {
    pointers.delete(e.pointerId);
    if (drag && e.pointerId === drag.id) {
      clearTimeout(holdT);
      if (drag.moved && opts.onEnd) opts.onEnd();
      drag = null;
    }
  };
  el.addEventListener('pointerup', up);
  el.addEventListener('pointercancel', up);
  arrPress(el, { double: () => opts.onDrag(0) });
  return {
    el,
    setDb(v) {
      db = v;
      el.setAttribute('aria-valuetext', mxDbText(v) + ' dB');
    },
    setMeter(d, on) {
      meter = d;
      hasMeter = on;
    },
    paint,
  };
}

function mxReadout(title, parse, onSet) {
  const b = arrBtn('', 'mx-read', title, () => {
    const box = document.createElement('div');
    box.className = 'arr-menu';
    const inp = document.createElement('input');
    inp.className = 'arr-menu-input';
    inp.value = b.textContent;
    inp.setAttribute('aria-label', title);
    box.appendChild(inp);
    let h = null;
    const commit = () => {
      const v = parse(inp.value);
      if (v != null) onSet(v);
      if (h) h.close();
    };
    inp.addEventListener('keydown', (e) => e.key === 'Enter' && commit());
    box.appendChild(arrBtn('SET', 'arr-menu-btn', 'Set ' + title, commit));
    h = openSheet({ title, content: box });
    setTimeout(() => {
      inp.focus();
      inp.select();
    }, 50);
  });
  return b;
}

// a: the arrangement handle (ui-arrange.js `mix` adapter).
export function mountMixPage(a) {
  mxStyle();
  const M = a.mix;
  const page = document.createElement('div');
  page.className = 'mx-page';
  page.hidden = true;
  page.setAttribute('role', 'region');
  page.setAttribute('aria-label', 'Mix');
  const head = document.createElement('div');
  head.className = 'mx-head';
  const title = document.createElement('span');
  title.className = 'mx-title';
  title.textContent = 'MIX';
  const strips = document.createElement('div');
  strips.className = 'mx-strips';
  page.append(head, strips);
  document.body.appendChild(page);
  const narrowBtn = arrBtn('NARROW', 'arr-btn', 'Narrow strips', () => {
    page.classList.toggle('is-narrow');
    narrowBtn.classList.toggle('is-active', page.classList.contains('is-narrow'));
    paintAll();
  });
  const ext = () => {
    const e = M.ext();
    if (!e.mix) e.mix = { notes: {}, snaps: [null, null, null, null] };
    if (!e.mix.notes) e.mix.notes = {};
    if (!e.mix.snaps) e.mix.snaps = [null, null, null, null];
    return e.mix;
  };
  const snapBtns = ['A', 'B', 'C', 'D'].map((l, i) => {
    const b = arrBtn(l, 'arr-btn mx-snap', 'Mix snapshot ' + l + ': tap to recall, hold to store');
    arrPress(b, { tap: () => recallSnap(i), long: () => storeSnap(i) });
    return b;
  });
  const mxLoud = arrBtn('LUFS', 'arr-btn mx-loud', 'Master loudness: tap to restart the integrated reading', () => {
    const m = rows.find((r) => r.s.kind === 'master');
    if (m && M.loudReset) Promise.resolve(M.loudReset(m.s.id)).then(() => M.toast('Loudness reading restarted.'));
  });
  const MX_SOLO = ['SIP', 'AFL', 'PFL'];
  const MX_LAW = ['BAL', '-3dB', '-4.5', '-6dB'];
  let soloMode = 0;
  let panLaw = 0;
  const soloBtn = arrBtn('SIP', 'arr-btn', 'Solo mode: in place, after-fader listen or pre-fader listen', async () => {
    soloMode = await M.mode(1, (soloMode + 1) % 3);
    paintHead();
    paintAll();
  });
  const lawBtn = arrBtn('BAL', 'arr-btn', 'Pan law', async () => {
    panLaw = await M.mode(0, (panLaw + 1) % 4);
    paintHead();
  });
  const vcaBtn = arrBtn('VCA', 'arr-btn', 'VCA groups', () => vcaSheet());
  function paintHead() {
    soloBtn.textContent = MX_SOLO[soloMode] || 'SIP';
    lawBtn.textContent = MX_LAW[panLaw] || 'BAL';
  }
  async function vcaSheet() {
    const box = document.createElement('div');
    box.className = 'arr-menu mx-vca';
    for (let g = 0; g < 8; g++) {
      const lab = document.createElement('span');
      lab.textContent = 'G' + (g + 1);
      const sl = document.createElement('input');
      sl.type = 'range';
      sl.min = '0';
      sl.max = '1';
      sl.step = '0.001';
      sl.setAttribute('aria-label', 'VCA ' + (g + 1) + ' level');
      sl.value = String(mxDbToPos(mxGainToDb(await M.vcaGet(g, 0))));
      sl.addEventListener('input', () => M.vcaSet(g, 0, mxDbToGain(mxPosToDb(Number(sl.value)))));
      const mk = (l, f) => {
        const b = arrBtn(l, 'mx-key', l + ' VCA ' + (g + 1), async () => {
          const on = !b.classList.contains('is-active');
          await M.vcaSet(g, f, on ? 1 : 0);
          b.classList.toggle('is-active', on);
          await readAll();
          paintAll();
        });
        return b;
      };
      const sb = mk('S', 2);
      sb.classList.add('mx-s');
      const mb = mk('M', 1);
      mb.classList.add('mx-m');
      sb.classList.toggle('is-active', (await M.vcaGet(g, 2)) >= 0.5);
      mb.classList.toggle('is-active', (await M.vcaGet(g, 1)) >= 0.5);
      box.append(lab, sl, sb, mb);
    }
    openSheet({ title: 'VCA groups', content: box });
  }
  head.append(title, ...snapBtns, soloBtn, lawBtn, vcaBtn, narrowBtn, mxLoud, arrBtn('✕', 'arr-btn', 'Close the mix', () => close()));

  let rows = [];
  let raf = 0;
  let lastT = 0;
  let lastState = null;
  const meters = new Map();
  const mxBusPk = new Map();
  const mxBusBusy = new Set();
  let mxLoudT = 0;
  let mxLoudBusy = false;
  const mxLu = (v) => (v <= -199 ? '--' : v.toFixed(1));
  function mxPollBus(id) {
    if (!M.busPeaks || mxBusBusy.has(id)) return;
    mxBusBusy.add(id);
    Promise.resolve(M.busPeaks(id))
      .then((p) => {
        const o = mxBusPk.get(id) || [0, 0];
        mxBusPk.set(id, [Math.max(o[0], p[0] > 0 ? p[0] : 0), Math.max(o[1], p[1] > 0 ? p[1] : 0)]);
      })
      .catch(() => {})
      .finally(() => mxBusBusy.delete(id));
  }
  function mxPollLoud(now) {
    if (!M.loud || mxLoudBusy || now - mxLoudT < 250) return;
    const m = rows.find((r) => r.s.kind === 'master');
    if (!m) return;
    mxLoudT = now;
    mxLoudBusy = true;
    Promise.resolve(M.loud(m.s.id))
      .then((v) => {
        if (v[0] <= -999) return;
        mxLoud.textContent = 'M ' + mxLu(v[0]) + '  S ' + mxLu(v[1]) + '  I ' + mxLu(v[2]) + '  LRA ' + mxLu(v[3]) + '  TP ' + mxLu(v[4]);
      })
      .catch(() => {})
      .finally(() => (mxLoudBusy = false));
  }

  async function build() {
    const list = await M.strips();
    strips.textContent = '';
    rows = list.map(stripEl);
    rows.forEach((r) => strips.appendChild(r.el));
    await readAll();
    soloMode = Math.max(0, await M.mode(1));
    panLaw = Math.max(0, await M.mode(0));
    paintHead();
    paintAll();
    const sel = rows.find((r) => r.s.selected);
    if (sel) sel.el.scrollIntoView({ inline: 'center', block: 'nearest' });
    paintSnaps();
  }
  async function readAll() {
    for (const r of rows) {
      const id = r.s.id;
      r.v.gain = await M.get(id, 0);
      r.v.pan = await M.get(id, 1);
      r.v.mute = (await M.get(id, 2)) >= 0.5;
      r.v.solo = (await M.get(id, 3)) >= 0.5;
      if (r.s.kind !== 'master') {
        r.v.trim = await M.chanGet(id, 0);
        r.v.inv = (await M.chanGet(id, 1)) >= 0.5;
        r.v.safe = (await M.chanGet(id, 2)) >= 0.5;
        r.v.vca = r.s.kind === 'track' ? await M.chanGet(id, 3) : -1;
      }
      if (r.s.kind === 'track') {
        r.v.sa = await M.get(id, 4);
        r.v.sb = await M.get(id, 5);
        r.v.pa = (await M.get(id, 6)) >= 0.5;
        r.v.pb = (await M.get(id, 7)) >= 0.5;
      }
    }
  }
  function stripEl(s) {
    const el = document.createElement('div');
    el.className = 'mx-strip' + (s.kind === 'master' ? ' is-master' : '') + (s.selected ? ' is-selected' : '');
    const v = { gain: 1, pan: 0, mute: false, solo: false, sa: 0, sb: 0, pa: false, pb: false, armed: !!s.armed, trim: 0, inv: false, safe: false, vca: -1 };
    const r = { s, el, v };
    const set = (field, val) => M.set(s.id, field, val);
    if (s.kind === 'track') {
      el.appendChild(arrBtn(s.fxLabel || 'FX', 'arr-btn mx-fx', 'Devices of ' + s.name, () => (close(), M.openDevice(s.id))));
      const knobs = document.createElement('div');
      knobs.className = 'mx-knobs';
      r.sends = [0, 1].map((k) => {
        const key = k ? 'sb' : 'sa';
        const pre = k ? 'pb' : 'pa';
        const kn = mxKnob('Send ' + 'AB'[k] + ' of ' + s.name, {
          color: '#9b7bd8',
          onDrag: (p) => {
            v[key] = mxDbToGain(Math.min(12, mxPosToDb(p)));
            set(4 + k, v[key]);
            paintRow(r);
          },
          onReset: () => {
            v[key] = v[key] > 0 ? 0 : 1;
            set(4 + k, v[key]);
            paintRow(r);
          },
          onLong: () => {
            v[pre] = !v[pre];
            set(6 + k, v[pre] ? 1 : 0);
            M.toast('Send ' + 'AB'[k] + (v[pre] ? ' pre-fader' : ' post-fader'));
            paintRow(r);
          },
        });
        knobs.appendChild(kn.el);
        return kn;
      });
      el.appendChild(knobs);
    }
    const panRow = document.createElement('div');
    panRow.className = 'mx-knobs';
    r.pan = mxKnob('Pan of ' + s.name, {
      bipolar: true,
      onDrag: (p) => {
        v.pan = Math.max(-1, Math.min(1, p * 2 - 1));
        if (Math.abs(v.pan) < 0.02) v.pan = 0;
        set(1, v.pan);
        paintRow(r);
      },
      onReset: () => {
        v.pan = 0;
        set(1, 0);
        paintRow(r);
      },
      onLong: () => typePan(),
    });
    const typePan = () => {
      const fake = mxReadout('Pan of ' + s.name, mxParsePan, (x) => {
        v.pan = x;
        set(1, x);
        paintRow(r);
      });
      fake.textContent = mxPanText(v.pan);
      fake.click();
    };
    panRow.appendChild(r.pan.el);
    if (s.kind !== 'master') {
      r.trim = mxKnob('Trim of ' + s.name, {
        bipolar: true,
        color: '#e0a030',
        onDrag: (p) => {
          v.trim = Math.round(Math.max(-24, Math.min(24, p * 48 - 24)) * 2) / 2;
          M.chanSet(s.id, 0, v.trim);
          paintRow(r);
        },
        onReset: () => {
          v.trim = 0;
          M.chanSet(s.id, 0, 0);
          paintRow(r);
        },
      });
      panRow.appendChild(r.trim.el);
    }
    el.appendChild(panRow);
    const keys = document.createElement('div');
    keys.className = 'mx-keys';
    const key = (l, cls, title, fn) => {
      const b = arrBtn(l, 'mx-key ' + cls, title + ' ' + s.name, fn);
      b.setAttribute('aria-pressed', 'false');
      keys.appendChild(b);
      return b;
    };
    if (s.kind === 'track')
      r.rec = key('R', 'mx-r', 'Record arm', () => {
        v.armed = !v.armed;
        M.arm(s.id, v.armed);
        paintRow(r);
      });
    if (s.kind !== 'master') {
      r.solo = key('S', 'mx-s', 'Solo (hold: solo safe)', () => {});
      arrPress(r.solo, {
        tap: async () => {
          v.solo = !v.solo;
          await set(3, v.solo ? 1 : 0);
          paintAll();
        },
        long: () => {
          v.safe = !v.safe;
          M.chanSet(s.id, 2, v.safe ? 1 : 0);
          M.toast(s.name + (v.safe ? ': solo safe' : ': solo safe off'));
          paintAll();
        },
      });
      r.inv = key('Ø', 'mx-p', 'Polarity', () => {
        v.inv = !v.inv;
        M.chanSet(s.id, 1, v.inv ? 1 : 0);
        paintRow(r);
      });
    }
    if (s.kind === 'track')
      r.vca = key('G', 'mx-g', 'VCA group', async () => {
        v.vca = v.vca >= 7 ? -1 : v.vca + 1;
        await M.chanSet(s.id, 3, v.vca);
        paintRow(r);
      });
    r.mute = key('M', 'mx-m', 'Mute', () => {
      v.mute = !v.mute;
      set(2, v.mute ? 1 : 0);
      paintRow(r);
    });
    el.appendChild(keys);
    r.fm = mxFaderMeter(s.name, {
      onDrag: (db) => {
        v.gain = mxDbToGain(db);
        set(0, v.gain);
        paintRow(r);
      },
    });
    el.appendChild(r.fm.el);
    r.read = mxReadout('Volume of ' + s.name + ' (dB)', mxParseDb, (db) => {
      v.gain = mxDbToGain(db);
      set(0, v.gain);
      paintRow(r);
    });
    el.appendChild(r.read);
    r.note = document.createElement('div');
    r.note.className = 'mx-note';
    el.appendChild(r.note);
    const nm = document.createElement('div');
    nm.className = 'mx-name';
    nm.textContent = s.name;
    nm.style.setProperty('--trk', s.color);
    nm.setAttribute('role', 'button');
    nm.setAttribute('aria-label', s.name + ': tap to select, hold for name and comment');
    arrPress(nm, {
      tap: () => {
        M.select(s.id);
        rows.forEach((x) => x.el.classList.toggle('is-selected', x === r));
      },
      long: () => stripMenu(r, nm),
    });
    el.appendChild(nm);
    if (!meters.has(s.id)) meters.set(s.id, mxMeterNew());
    return r;
  }
  function stripMenu(r, nm) {
    const box = document.createElement('div');
    box.className = 'arr-menu';
    const ta = document.createElement('textarea');
    ta.className = 'arr-menu-input';
    ta.rows = 3;
    ta.placeholder = 'Comments';
    ta.setAttribute('aria-label', 'Comments for ' + r.s.name);
    ta.value = ext().notes[r.s.id] || '';
    ta.addEventListener('change', () => {
      ext().notes[r.s.id] = ta.value.trim();
      M.dirty();
      paintRow(r);
    });
    box.append(
      arrBtn('RENAME', 'arr-menu-btn', 'Rename ' + r.s.name, async () => {
        const n = await arrAskName('Track name', r.s.name);
        if (!n) return;
        r.s.name = n;
        nm.textContent = n;
        M.rename(r.s.id, n);
      }),
      ta
    );
    openSheet({ title: r.s.name, content: box });
  }
  function paintRow(r) {
    const v = r.v;
    const db = mxGainToDb(v.gain);
    r.fm.setDb(db);
    r.read.textContent = mxDbText(db);
    r.pan.set((v.pan + 1) / 2, mxPanText(v.pan));
    if (r.sends)
      r.sends.forEach((kn, k) => {
        const g = k ? v.sb : v.sa;
        const sdb = mxGainToDb(g);
        kn.set(mxDbToPos(sdb), ('AB'[k]) + ' ' + (sdb <= -143.9 ? '-inf' : Math.round(sdb)));
        kn.setPre(k ? v.pb : v.pa);
      });
    const anySolo = soloMode === 0 && rows.some((x) => x.v.solo);
    const tog = (b, on) => {
      if (!b) return;
      b.classList.toggle('is-active', !!on);
      b.setAttribute('aria-pressed', String(!!on));
    };
    tog(r.rec, v.armed);
    tog(r.solo, v.solo);
    tog(r.mute, v.mute);
    if (r.mute) r.mute.classList.toggle('is-implied', !v.mute && anySolo && !v.solo && !v.safe && r.s.kind === 'track');
    if (r.solo) r.solo.classList.toggle('is-safe', !!v.safe);
    tog(r.inv, v.inv);
    if (r.vca) {
      tog(r.vca, v.vca >= 0);
      r.vca.textContent = v.vca >= 0 ? 'G' + (v.vca + 1) : 'G';
    }
    if (r.trim) r.trim.set((v.trim + 24) / 48, (v.trim > 0 ? '+' : '') + v.trim);
    r.note.textContent = ext().notes[r.s.id] || '';
    r.fm.setMeter(meters.get(r.s.id), r.s.metered);
    r.fm.paint();
  }
  function paintAll() {
    rows.forEach(paintRow);
  }

  // Snapshots live in the engine (slots 0..3): every channel's levels, pan, switches, sends, trim, groups.
  async function storeSnap(i) {
    await M.snap(0, i);
    await paintSnaps();
    M.toast('Mix stored in ' + 'ABCD'[i] + '.');
  }
  async function recallSnap(i) {
    const used = await M.snapInfo();
    if (!(used & (1 << i))) return M.toast('Hold ' + 'ABCD'[i] + ' to store the mix there.');
    await M.snap(1, i);
    await readAll();
    paintAll();
    M.toast('Mix ' + 'ABCD'[i] + ' recalled.');
  }
  async function paintSnaps() {
    const used = await M.snapInfo();
    snapBtns.forEach((b, i) => b.classList.toggle('has-snap', used > 0 && !!(used & (1 << i))));
  }

  function frame(now) {
    raf = 0;
    if (page.hidden) return;
    const dt = lastT ? Math.min(0.25, (now - lastT) / 1000) : 0;
    lastT = now;
    const st = M.state();
    const fresh = st && st !== lastState;
    lastState = st;
    rows.forEach((r) => {
      if (!r.s.metered) return;
      const d = meters.get(r.s.id);
      let pk;
      if (r.s.kind === 'track') pk = fresh ? M.peaks(st, r.s.id) : [0, 0];
      else {
        mxPollBus(r.s.id);
        pk = mxBusPk.get(r.s.id) || [0, 0];
        mxBusPk.set(r.s.id, [0, 0]);
      }
      mxFeedMeter(d, pk, dt);
      r.fm.paint();
    });
    mxPollLoud(now);
    raf = requestAnimationFrame(frame);
  }
  function placeBottom() {
    const nav = document.querySelector('.nav-groups');
    const fixed = nav && getComputedStyle(nav).position === 'fixed';
    page.style.setProperty('--mx-bottom', (fixed ? nav.offsetHeight : 0) + 'px');
  }
  async function open() {
    placeBottom();
    page.hidden = false;
    await build();
    lastT = 0;
    if (!raf) raf = requestAnimationFrame(frame);
  }
  function close() {
    if (page.hidden) return;
    page.hidden = true;
    if (raf) cancelAnimationFrame(raf);
    raf = 0;
    M.closed();
    window.dispatchEvent(new CustomEvent('mix-closed'));
  }
  window.addEventListener('resize', () => !page.hidden && (placeBottom(), paintAll()));
  document.addEventListener('keydown', (e) => e.key === 'Escape' && !page.hidden && !document.querySelector('.sheet-backdrop') && close());
  return { el: page, open, close, isOpen: () => !page.hidden, toggle: () => (page.hidden ? open() : close()) };
}
