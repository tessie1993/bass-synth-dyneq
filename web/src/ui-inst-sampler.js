// SAMPLER device view: waveform editor with flags, loop, slices and playheads, parameter tabs and a key strip.
import { openSheet } from './ui-shell.js';
import { openDawLibrarySheet } from './daw-library.js';
import {
  INST_SMP,
  INST_SMP_MODES,
  INST_FLT_TYPES,
  INST_LFO_WAVES,
  INST_LFO_DIVS,
  INST_SLICE_METHODS,
  INST_SLICE_DIVS,
  INST_SLICE_PLAY,
  INST_GLIDE,
  INST_SLICE_BASE,
  INST_SLICE_MAX,
  INST_SLICE_MANUAL,
  INST_SMP_CMD,
  instState,
  instNoteName,
} from './daw-inst.js';
import { icEl, icBtn, icToggle, icSeg, icSelect, icSlider, icTabs, icFmt, icFitCanvas, icWaveColumns, icDrawWave, icZeroCross, icEnvGraph, icKeyStrip } from './ui-inst-common.js';

const _ISMP_H = 176;
const _ISMP_BAND = 22;
const _ISMP_GRAB = 26;

// Magnitude in dB of the sampler filter at `f` Hz.
function _ismpFilterDb(type, slope, fc, res, f, rate = 48000) {
  const w0 = (2 * Math.PI * Math.min(fc, rate * 0.49)) / rate;
  const q = 0.5 + res * res * 11.5;
  const alpha = Math.sin(w0) / (2 * q);
  const cw = Math.cos(w0);
  let b0;
  let b1;
  let b2;
  if (type === 0) {
    b0 = (1 - cw) / 2;
    b1 = 1 - cw;
    b2 = b0;
  } else if (type === 1) {
    b0 = (1 + cw) / 2;
    b1 = -(1 + cw);
    b2 = b0;
  } else if (type === 2) {
    b0 = alpha;
    b1 = 0;
    b2 = -alpha;
  } else {
    b0 = 1;
    b1 = -2 * cw;
    b2 = 1;
  }
  const a0 = 1 + alpha;
  const a1 = -2 * cw;
  const a2 = 1 - alpha;
  const w = (2 * Math.PI * f) / rate;
  const c1 = Math.cos(w);
  const c2 = Math.cos(2 * w);
  const s1 = Math.sin(w);
  const s2 = Math.sin(2 * w);
  const nr = b0 + b1 * c1 + b2 * c2;
  const ni = -(b1 * s1 + b2 * s2);
  const dr = a0 + a1 * c1 + a2 * c2;
  const di = -(a1 * s1 + a2 * s2);
  const mag = Math.sqrt((nr * nr + ni * ni) / Math.max(1e-12, dr * dr + di * di));
  return 20 * Math.log10(Math.max(1e-6, mag)) * (slope ? 2 : 1);
}

// ctx: { engine, lib, E, track, dirty(), say(text), bpm(), toKit(track), toClip(track), reopen() }
export function openInstSamplerSheet(ctx, opts = {}) {
  const { engine, lib, E, track } = ctx;
  const s = track.inst.sampler;
  const eid = track.eid;
  let pcm = null;
  let frames = 0;
  let rate = 48000;
  let alive = true;
  let pcmReady = Promise.resolve();
  const V = { a: 0, b: 1 };
  const set = (key, v) => {
    s[key] = v;
    E.smpSet(eid, key, v);
    ctx.dirty();
  };
  const wake = () => {
    if (engine.ensureRunning) Promise.resolve(engine.ensureRunning()).catch(() => {});
  };

  const root = icEl('div', 'inst-root inst-smp');
  root.dataset.track = String(eid);
  const head = icEl('div', 'inst-row');
  const sampleBtn = icBtn('', 'ismp-sample', () => pickSample(), 'Choose the sample');
  const modeSeg = icSeg(INST_SMP_MODES, s.mode, (v) => setMode(v), 'ismp-mode', 'Sampler mode');
  head.append(sampleBtn);
  const tools = icEl('div', 'inst-row ismp-tools');
  const snapBtn = icToggle('SNAP', 'ismp-snap', s.snap, (on) => set('snap', on ? 1 : 0), 'Snap flags to zero crossings');
  const revBtn = icToggle('REV', 'ismp-rev', s.reverse, (on) => set('reverse', on ? 1 : 0), 'Reverse');
  const loopBtn = icToggle('LOOP', 'ismp-loop', s.loopOn, (on) => {
    set('loopOn', on ? 1 : 0);
    tabs.refresh();
    draw();
  }, 'Loop');
  const addSliceBtn = icBtn('+ SLICE', 'ismp-add-slice', () => addSlice((V.a + V.b) / 2), 'Add a slice marker at the centre of the view');
  tools.append(
    snapBtn,
    revBtn,
    loopBtn,
    addSliceBtn,
    icBtn('−', 'ismp-zoom-out', () => zoomBy(1 / 1.6), 'Zoom out'),
    icBtn('+', 'ismp-zoom-in', () => zoomBy(1.6), 'Zoom in'),
    icBtn('FIT', 'ismp-zoom-fit', () => {
      V.a = 0;
      V.b = 1;
      cols = null;
      draw();
    }, 'Show the whole sample')
  );
  const wave = icEl('canvas', 'ismp-wave');
  wave.style.touchAction = 'none';
  wave.setAttribute('role', 'img');
  wave.setAttribute('aria-label', 'Sample waveform editor');
  const hint = icEl('div', 'inst-hint');
  const keys = icKeyStrip({
    octave: s.mode === 2 ? 1 : 3,
    note: (n, vel) => {
      wake();
      E.inputNoteTrack(eid, n, vel);
      kick();
    },
    label: (n) => (s.mode === 2 ? (n >= INST_SLICE_BASE && n - INST_SLICE_BASE < s.slices.length ? String(n - INST_SLICE_BASE + 1) : '') : n % 12 === 0 ? instNoteName(n) : ''),
  });

  // ---------- sample ----------
  async function loadPcm() {
    pcm = null;
    frames = 0;
    cols = null;
    if (s.ref) {
      const smp = await lib.loadSample(s.ref).catch(() => null);
      if (smp && alive) {
        pcm = smp.chans[0];
        frames = pcm.length;
        rate = smp.rate;
      }
    }
    paintHead();
    draw();
  }

  function paintHead() {
    sampleBtn.textContent = s.ref ? '◭ ' + s.name + (frames ? ' · ' + (frames / rate).toFixed(2) + ' s' : '') : 'TAP TO CHOOSE A SAMPLE';
    loopBtn.hidden = s.mode !== 0;
    addSliceBtn.hidden = s.mode !== 2;
    hint.textContent =
      s.mode === 2
        ? 'Tap a slice to hear it. Hold empty space to add a marker, drag a marker to move it, hold a marker to delete it. Two fingers zoom.'
        : s.mode === 0
          ? 'Drag the flags to set start and end, the brace to set the loop, the dot for the crossfade. Two fingers zoom.'
          : 'Drag the flags to set start and end. Two fingers zoom, one finger scrolls.';
  }

  function pickSample() {
    alive = false;
    handle.close();
    openDawLibrarySheet(lib, {
      tab: 'sample',
      only: ['sample'],
      pickLabel: 'LOAD',
      pick: async (it) => {
        const info = await lib.find(it.ref).catch(() => null);
        s.ref = it.ref;
        s.name = it.name;
        s.start = 0;
        s.end = 1;
        s.slices = [];
        if (info && Number.isFinite(info.root) && info.root !== null) s.root = info.root;
        const id = await lib.poolId(it.ref).catch(() => -1);
        await E.smpSample(eid, id);
        E.smpSet(eid, 'root', s.root);
        E.smpSet(eid, 'start', 0);
        E.smpSet(eid, 'end', 1);
        if (!track.userNamed) ctx.rename(track, it.name);
        ctx.dirty();
        const h = ctx.reopen();
        if (h && s.mode === 2 && h.analyse) h.analyse();
      },
    });
  }

  function setMode(m) {
    set('mode', m);
    tabs.setHidden('slice', m !== 2);
    keys.setOctave(m === 2 ? 1 : 3);
    paintHead();
    if (m === 2 && !s.slices.length) analyse();
    else tabs.refresh();
    draw();
  }

  // ---------- slices ----------
  async function analyse() {
    if (!s.ref) return;
    await pcmReady;
    if (s.sliceMethod !== INST_SLICE_MANUAL) {
      await E.smpAnalyse(eid);
      const list = await E.smpSlices(eid);
      if (frames) s.slices = list.map((f) => f / frames).filter((f) => f >= 0 && f < 1);
    }
    ctx.dirty();
    if (!alive) return;
    keys.setOctave(1);
    if (tabs.current() === 'slice') tabs.refresh();
    draw();
  }

  function pushSlices() {
    s.slices.sort((a, b) => a - b);
    if (s.sliceMethod !== INST_SLICE_MANUAL) {
      s.sliceMethod = INST_SLICE_MANUAL;
      E.smpSet(eid, 'sliceMethod', INST_SLICE_MANUAL);
      if (tabs.current() === 'slice') tabs.refresh();
    }
    E.smpSlicesSet(eid, s.slices.map((f) => f * frames));
    ctx.dirty();
    keys.setOctave(1);
  }

  const snapFrac = (f) => (s.snap && pcm ? icZeroCross(pcm, f * frames) / frames : f);

  function addSlice(f) {
    if (!frames) return;
    if (s.slices.length >= INST_SLICE_MAX) return ctx.say('A sample holds up to ' + INST_SLICE_MAX + ' slices.');
    s.slices.push(Math.max(0, Math.min(0.9999, snapFrac(f))));
    pushSlices();
    draw();
  }

  function sliceAt(f) {
    let i = -1;
    s.slices.forEach((x, k) => {
      if (x <= f) i = k;
    });
    return i;
  }

  function audition(note, ms = 220) {
    wake();
    E.smpNote(eid, note, 0.9);
    setTimeout(() => E.smpNote(eid, note, 0), ms);
    kick();
  }

  // ---------- drawing ----------
  let cols = null;
  let colsKey = '';
  let heads = [];
  const X = (f, w) => ((f - V.a) / (V.b - V.a)) * w;
  const F = (x, w) => V.a + (x / w) * (V.b - V.a);
  const loopStart = () => s.end - s.loopLen * (s.end - s.start);
  const xfadeStart = () => Math.max(0, loopStart() - s.xfade * (s.end - loopStart()));

  function handles(w) {
    const hs = [
      { k: 'start', x: X(s.start, w), y: _ISMP_BAND / 2 },
      { k: 'end', x: X(s.end, w), y: _ISMP_BAND / 2 },
    ];
    if (s.mode === 0 && s.loopOn) {
      hs.push({ k: 'loop', x: X(loopStart(), w), y: _ISMP_H - _ISMP_BAND / 2 });
      hs.push({ k: 'xfade', x: X(xfadeStart(), w), y: _ISMP_H - _ISMP_BAND - 16 });
    }
    if (s.mode === 2) s.slices.forEach((f, i) => hs.push({ k: 'slice', i, x: X(f, w), y: _ISMP_H - _ISMP_BAND / 2 }));
    return hs;
  }

  function draw() {
    if (!alive || !wave.isConnected) return;
    const [g, w] = icFitCanvas(wave, _ISMP_H);
    if (!g) return;
    g.fillStyle = '#10161b';
    g.fillRect(0, 0, w, _ISMP_H);
    g.fillStyle = '#161e25';
    g.fillRect(0, 0, w, _ISMP_BAND);
    g.fillRect(0, _ISMP_H - _ISMP_BAND, w, _ISMP_BAND);
    const top = _ISMP_BAND;
    const hh = _ISMP_H - _ISMP_BAND * 2;
    if (!pcm) {
      g.fillStyle = '#8fa3af';
      g.font = '13px sans-serif';
      g.textAlign = 'center';
      g.fillText(s.ref ? 'Loading…' : 'No sample', w / 2, _ISMP_H / 2);
      g.textAlign = 'left';
      return;
    }
    const key = `${V.a}:${V.b}:${w}:${frames}`;
    if (!cols || colsKey !== key) {
      cols = icWaveColumns(pcm, V.a, V.b, Math.max(8, Math.round(w)));
      colsKey = key;
    }
    const xs = X(s.start, w);
    const xe = X(s.end, w);
    g.fillStyle = 'rgba(43,166,225,0.10)';
    g.fillRect(xs, top, xe - xs, hh);
    icDrawWave(g, cols, 0, top, w, hh, '#5d7786');
    g.save();
    g.beginPath();
    g.rect(xs, top, xe - xs, hh);
    g.clip();
    icDrawWave(g, cols, 0, top, w, hh, '#8fd2f5');
    g.restore();
    g.strokeStyle = 'rgba(238,253,255,0.15)';
    g.beginPath();
    g.moveTo(0, top + hh / 2 + 0.5);
    g.lineTo(w, top + hh / 2 + 0.5);
    g.stroke();
    // loop brace and crossfade
    if (s.mode === 0 && s.loopOn) {
      const xl = X(loopStart(), w);
      const xf = X(xfadeStart(), w);
      g.fillStyle = 'rgba(255,211,77,0.12)';
      g.fillRect(xl, top, xe - xl, hh);
      g.strokeStyle = '#ffd34d';
      g.lineWidth = 2;
      g.beginPath();
      const yb = _ISMP_H - _ISMP_BAND / 2;
      g.moveTo(xl, yb - 7);
      g.lineTo(xl, yb + 5);
      g.lineTo(xe, yb + 5);
      g.lineTo(xe, yb - 7);
      g.stroke();
      g.lineWidth = 1;
      g.beginPath();
      g.moveTo(xf, top + hh);
      g.lineTo(xl, top + hh - 32);
      g.lineTo(xl, top + hh);
      g.closePath();
      g.fillStyle = 'rgba(255,211,77,0.25)';
      g.fill();
      g.beginPath();
      g.arc(xf, _ISMP_H - _ISMP_BAND - 16, 7, 0, Math.PI * 2);
      g.fillStyle = '#ffd34d';
      g.fill();
      g.fillStyle = '#ffd34d';
      g.fillRect(xl - 5, yb - 9, 10, 18);
    }
    // slices
    if (s.mode === 2) {
      g.font = '10px sans-serif';
      s.slices.forEach((f, i) => {
        const x = Math.round(X(f, w)) + 0.5;
        if (x < -20 || x > w + 20) return;
        g.strokeStyle = gest && gest.h && gest.h.k === 'slice' && gest.h.i === i ? '#ffffff' : '#ffb04d';
        g.beginPath();
        g.moveTo(x, top);
        g.lineTo(x, _ISMP_H - 4);
        g.stroke();
        g.fillStyle = '#ffb04d';
        g.beginPath();
        g.moveTo(x - 8, _ISMP_H - 2);
        g.lineTo(x + 8, _ISMP_H - 2);
        g.lineTo(x, _ISMP_H - _ISMP_BAND + 2);
        g.closePath();
        g.fill();
        g.fillStyle = '#ffe2bd';
        g.fillText(String(i + 1), x + 3, top + 11);
      });
    }
    // flags
    const flag = (x, dir, label) => {
      g.strokeStyle = '#eefdff';
      g.beginPath();
      g.moveTo(Math.round(x) + 0.5, 0);
      g.lineTo(Math.round(x) + 0.5, _ISMP_H - _ISMP_BAND);
      g.stroke();
      g.fillStyle = '#eefdff';
      g.beginPath();
      g.moveTo(x, 2);
      g.lineTo(x + dir * 16, 2);
      g.lineTo(x + dir * 16, _ISMP_BAND - 8);
      g.lineTo(x, _ISMP_BAND - 2);
      g.closePath();
      g.fill();
      g.fillStyle = '#10161b';
      g.font = 'bold 9px sans-serif';
      g.fillText(label, x + (dir > 0 ? 4 : -12), 12);
    };
    flag(xs, 1, 'S');
    flag(xe, -1, 'E');
    // playheads
    g.strokeStyle = '#7dff9b';
    heads.forEach((p) => {
      if (p < 0) return;
      const x = Math.round(X(p, w)) + 0.5;
      g.beginPath();
      g.moveTo(x, top);
      g.lineTo(x, top + hh);
      g.stroke();
    });
    // scroll position
    if (V.b - V.a < 0.999) {
      g.fillStyle = 'rgba(238,253,255,0.5)';
      g.fillRect(V.a * w, _ISMP_H - 2, Math.max(8, (V.b - V.a) * w), 2);
    }
  }

  function zoomBy(k, anchor) {
    const w = wave.clientWidth || 300;
    const fx = anchor ?? (V.a + V.b) / 2;
    const span = Math.max(Math.min(1, 64 / Math.max(64, frames)), Math.min(1, (V.b - V.a) / k));
    const rel = (fx - V.a) / (V.b - V.a);
    V.a = Math.max(0, Math.min(1 - span, fx - rel * span));
    V.b = V.a + span;
    cols = null;
    draw();
    return w;
  }

  // ---------- gestures ----------
  const pts = new Map();
  let gest = null;
  let pressTimer = 0;
  const local = (e) => {
    const r = wave.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  };

  function moveHandle(h, f) {
    f = Math.max(0, Math.min(1, f));
    const minLen = frames ? 16 / frames : 0.001;
    if (h.k === 'start') {
      const keep = loopStart();
      s.start = Math.min(s.end - minLen, snapFrac(f));
      E.smpSet(eid, 'start', s.start);
      if (s.mode === 0 && s.loopOn) {
        s.loopLen = Math.max(0, Math.min(1, (s.end - Math.max(s.start, keep)) / Math.max(minLen, s.end - s.start)));
        E.smpSet(eid, 'loopLen', s.loopLen);
      }
    } else if (h.k === 'end') {
      s.end = Math.max(s.start + minLen, snapFrac(f));
      E.smpSet(eid, 'end', s.end);
    } else if (h.k === 'loop') {
      const ls = Math.max(s.start, Math.min(s.end - minLen, snapFrac(f)));
      s.loopLen = Math.max(0, Math.min(1, (s.end - ls) / Math.max(minLen, s.end - s.start)));
      E.smpSet(eid, 'loopLen', s.loopLen);
    } else if (h.k === 'xfade') {
      const len = Math.max(minLen, s.end - loopStart());
      s.xfade = Math.max(0, Math.min(1, (loopStart() - f) / len));
      E.smpSet(eid, 'xfade', s.xfade);
    } else if (h.k === 'slice') {
      s.slices[h.i] = Math.min(0.9999, snapFrac(f));
    }
  }

  wave.addEventListener('pointerdown', (e) => {
    e.preventDefault();
    const p = local(e);
    pts.set(e.pointerId, p);
    try {
      wave.setPointerCapture(e.pointerId);
    } catch (_) {}
    clearTimeout(pressTimer);
    if (pts.size === 2) {
      const [a, b] = [...pts.values()];
      const w = wave.clientWidth || 300;
      gest = { kind: 'pinch', d0: Math.abs(a.x - b.x) || 1, a0: V.a, b0: V.b, f0: F((a.x + b.x) / 2, w) };
      return;
    }
    if (pts.size > 2 || !pcm) return;
    const w = wave.clientWidth || 300;
    let best = null;
    handles(w).forEach((h) => {
      const d = Math.hypot(h.x - p.x, (h.y - p.y) * 0.6);
      if (d < _ISMP_GRAB && (!best || d < best.d)) best = { ...h, d };
    });
    gest = { kind: best ? 'handle' : 'press', h: best, x0: p.x, y0: p.y, a0: V.a, b0: V.b, moved: false };
    const g0 = gest;
    if (s.mode === 2) {
      pressTimer = setTimeout(() => {
        if (gest !== g0 || g0.moved) return;
        if (navigator.vibrate) navigator.vibrate(10);
        g0.kind = 'done';
        if (g0.h && g0.h.k === 'slice') {
          s.slices.splice(g0.h.i, 1);
          pushSlices();
        } else if (!g0.h) addSlice(F(g0.x0, w));
        if (tabs.current() === 'slice') tabs.refresh();
        draw();
      }, 520);
    }
    draw();
  });

  wave.addEventListener('pointermove', (e) => {
    if (!pts.has(e.pointerId)) return;
    const p = local(e);
    pts.set(e.pointerId, p);
    if (!gest) return;
    const w = wave.clientWidth || 300;
    if (gest.kind === 'pinch' && pts.size >= 2) {
      const [a, b] = [...pts.values()];
      const d = Math.abs(a.x - b.x) || 1;
      const span0 = gest.b0 - gest.a0;
      const span = Math.max(Math.min(1, 64 / Math.max(64, frames)), Math.min(1, (span0 * gest.d0) / d));
      const mx = (a.x + b.x) / 2;
      V.a = Math.max(0, Math.min(1 - span, gest.f0 - (mx / w) * span));
      V.b = V.a + span;
      cols = null;
      draw();
      return;
    }
    if (gest.kind !== 'handle' && gest.kind !== 'press' && gest.kind !== 'pan') return;
    if (!gest.moved && Math.hypot(p.x - gest.x0, p.y - gest.y0) < 8) return;
    if (!gest.moved) {
      gest.moved = true;
      clearTimeout(pressTimer);
      if (gest.kind === 'press') gest.kind = 'pan';
    }
    if (gest.kind === 'handle') {
      moveHandle(gest.h, F(p.x, w));
      if (p.x < 12) zoomShift(-0.02);
      else if (p.x > w - 12) zoomShift(0.02);
    } else {
      const span = gest.b0 - gest.a0;
      V.a = Math.max(0, Math.min(1 - span, gest.a0 - ((p.x - gest.x0) / w) * span));
      V.b = V.a + span;
      cols = null;
    }
    draw();
  });

  function zoomShift(k) {
    const span = V.b - V.a;
    V.a = Math.max(0, Math.min(1 - span, V.a + k * span));
    V.b = V.a + span;
    cols = null;
  }

  const endPointer = (e) => {
    if (!pts.has(e.pointerId)) return;
    pts.delete(e.pointerId);
    clearTimeout(pressTimer);
    const g0 = gest;
    if (!g0) return;
    if (g0.kind === 'pinch') {
      gest = pts.size ? { kind: 'done' } : null;
      return;
    }
    if (pts.size) return;
    gest = null;
    if (g0.kind === 'handle' && g0.moved) {
      if (g0.h.k === 'slice') pushSlices();
      ctx.dirty();
      if (tabs.current() === 'sample' || tabs.current() === 'slice') tabs.refresh();
    } else if ((g0.kind === 'press' || g0.kind === 'handle') && e.type === 'pointerup') {
      const w = wave.clientWidth || 300;
      if (s.mode === 2) {
        const i = g0.h && g0.h.k === 'slice' ? g0.h.i : sliceAt(F(g0.x0, w));
        if (i >= 0) audition(INST_SLICE_BASE + i);
      } else audition(60, 400);
    }
    draw();
  };
  wave.addEventListener('pointerup', endPointer);
  wave.addEventListener('pointercancel', endPointer);
  wave.addEventListener('contextmenu', (e) => e.preventDefault());

  // ---------- playheads ----------
  let raf = 0;
  let idle = 0;
  let busy = false;
  async function frame() {
    raf = 0;
    if (!alive || !wave.isConnected) return;
    if (!busy) {
      busy = true;
      const st = await E.state(eid).catch(() => null);
      busy = false;
      const next = [];
      if (st) for (let i = 0; i < instState.smpCount(st); i++) next.push(instState.smpPos(st, i));
      const was = heads.length;
      heads = next;
      if (next.length || was) draw();
      idle = next.length ? 0 : idle + 1;
    }
    if (idle < 90) run();
  }
  function run() {
    if (!raf && alive) raf = requestAnimationFrame(frame);
  }
  function kick() {
    idle = 0;
    run();
  }
  const poll = setInterval(() => {
    if (idle < 90) return;
    idle = 89;
    run();
  }, 700);

  // ---------- tabs ----------
  const sl = (host, key, label, o = {}) => {
    const sp = INST_SMP[key];
    const row = icSlider({
      label,
      key,
      min: o.min ?? sp.min,
      max: o.max ?? sp.max,
      step: o.step,
      value: s[key],
      fmt: o.fmt,
      curve: o.curve,
      onInput: (v) => {
        s[key] = v;
        E.smpSet(eid, key, v);
        if (o.after) o.after(v);
      },
      onChange: () => ctx.dirty(),
    });
    host.appendChild(row);
    return row;
  };
  const rowOf = (host, ...els) => {
    const r = icEl('div', 'inst-row');
    r.append(...els);
    host.appendChild(r);
    return r;
  };
  const lbl = (t) => icEl('span', 'inst-lbl', t);
  const tog = (key, label, after) =>
    icToggle(label, 'ismp-' + key.toLowerCase(), s[key], (on) => {
      set(key, on ? 1 : 0);
      if (after) after();
    });

  function tabSample(host) {
    sl(host, 'gain', 'GAIN', { fmt: icFmt.db, step: 0.1 });
    const rootRow = icSlider({ label: 'ROOT KEY', key: 'root', min: 0, max: 127, step: 1, value: s.root, fmt: instNoteName, onInput: (v) => (s.root = v, E.smpSet(eid, 'root', v)), onChange: () => ctx.dirty() });
    host.appendChild(rootRow);
    sl(host, 'start', 'START', { fmt: icFmt.pct, step: 0.0005, after: draw });
    sl(host, 'end', 'END', { fmt: icFmt.pct, step: 0.0005, after: draw });
    if (s.mode === 0) {
      rowOf(host, tog('loopOn', 'LOOP', () => {
        loopBtn.classList.toggle('is-active', !!s.loopOn);
        tabs.refresh();
        draw();
      }));
      if (s.loopOn) {
        sl(host, 'loopLen', 'LOOP LENGTH', { fmt: icFmt.pct, step: 0.001, after: draw });
        sl(host, 'xfade', 'CROSSFADE', { fmt: icFmt.pct, step: 0.001, after: draw });
      }
    } else {
      rowOf(host, lbl('ENVELOPE'), icSeg(['TRIGGER', 'GATE'], s.trigMode, (v) => set('trigMode', v), 'ismp-trig', 'Trigger or gate'));
      sl(host, 'fadeIn', 'FADE IN', { fmt: icFmt.time, curve: 'pow' });
      sl(host, 'fadeOut', 'FADE OUT', { fmt: icFmt.time, curve: 'pow' });
    }
  }

  function tabFilter(host) {
    const cv = icEl('canvas', 'ismp-filter-curve');
    cv.setAttribute('role', 'img');
    cv.setAttribute('aria-label', 'Filter response');
    const curve = () => {
      const H = 84;
      const [g, w] = icFitCanvas(cv, H);
      if (!g) return;
      g.fillStyle = '#10161b';
      g.fillRect(0, 0, w, H);
      g.strokeStyle = 'rgba(139,202,243,0.14)';
      g.beginPath();
      [100, 1000, 10000].forEach((f) => {
        const x = Math.round((Math.log(f / 20) / Math.log(1000)) * w) + 0.5;
        g.moveTo(x, 0);
        g.lineTo(x, H);
      });
      g.moveTo(0, H * 0.4 + 0.5);
      g.lineTo(w, H * 0.4 + 0.5);
      g.stroke();
      g.beginPath();
      for (let x = 0; x <= w; x += 2) {
        const f = 20 * Math.pow(1000, x / w);
        const db = s.fltOn ? _ismpFilterDb(s.fltType, s.fltSlope, s.fltFreq, s.fltRes, f) : 0;
        const y = H * 0.4 - (Math.max(-48, Math.min(24, db)) / 24) * H * 0.4;
        if (x) g.lineTo(x, y);
        else g.moveTo(x, y);
      }
      g.strokeStyle = s.fltOn ? '#2ba6e1' : '#5d7786';
      g.lineWidth = 2;
      g.stroke();
      g.lineWidth = 1;
    };
    rowOf(host, tog('fltOn', 'FILTER', curve), icSeg(INST_FLT_TYPES, s.fltType, (v) => (set('fltType', v), curve()), 'ismp-flt-type', 'Filter type'), icSeg(['12', '24'], s.fltSlope, (v) => (set('fltSlope', v), curve()), 'ismp-flt-slope', 'Filter slope'));
    host.appendChild(cv);
    sl(host, 'fltFreq', 'FREQ', { fmt: icFmt.hz, curve: 'log', after: curve });
    sl(host, 'fltRes', 'RES', { fmt: icFmt.pct, after: curve });
    sl(host, 'fltDrive', 'DRIVE', { fmt: icFmt.db, step: 0.1 });
    sl(host, 'fltVel', 'VELOCITY', { fmt: icFmt.st, step: 1 });
    sl(host, 'fltKey', 'KEY TRACK', { fmt: icFmt.pct });
    sl(host, 'fltEnvAmt', 'ENVELOPE', { fmt: icFmt.st, step: 1 });
    sl(host, 'fltLfo', 'LFO', { fmt: icFmt.st, step: 0.1 });
    requestAnimationFrame(curve);
  }

  let envSel = 0;
  function tabEnv(host) {
    const defs = [
      ['amp', 'AMP', '#75c240', null],
      ['flt', 'FILTER', '#2ba6e1', 'fltEnvAmt'],
      ['pit', 'PITCH', '#e0a030', 'pitEnvAmt'],
    ];
    const box = icEl('div', 'ismp-env-box');
    const paint = () => {
      box.innerHTML = '';
      const [p, name, color, amt] = defs[envSel];
      const read = icEl('div', 'inst-readout');
      const txt = () => (read.textContent = `A ${icFmt.time(s[p + 'A'])} · D ${icFmt.time(s[p + 'D'])} · S ${icFmt.pct(s[p + 'S'])} · R ${icFmt.time(s[p + 'R'])}`);
      const graph = icEnvGraph({
        kind: 'adsr',
        color,
        cls: 'ismp-env-' + p,
        aria: name + ' envelope',
        max: 10,
        get: () => ({ a: s[p + 'A'], d: s[p + 'D'], s: s[p + 'S'], r: s[p + 'R'] }),
        set: (k, v) => {
          const key = p + k.toUpperCase();
          const sp = INST_SMP[key];
          s[key] = Math.max(sp.min, Math.min(sp.max, v));
          E.smpSet(eid, key, s[key]);
          txt();
        },
        done: () => ctx.dirty(),
      });
      txt();
      box.append(graph, read);
      if (amt) sl(box, amt, 'AMOUNT', { fmt: icFmt.st, step: 1 });
    };
    rowOf(host, icSeg(defs.map((d) => d[1]), envSel, (v) => {
      envSel = v;
      paint();
    }, 'ismp-env-sel', 'Envelope'));
    host.appendChild(box);
    paint();
  }

  function tabLfo(host) {
    rowOf(host, icSelect(INST_LFO_WAVES, s.lfoWave, (v) => set('lfoWave', v), 'ismp-lfo-wave', 'LFO wave'), tog('lfoSync', 'SYNC', () => tabs.refresh()), tog('lfoRetrig', 'RETRIG'));
    if (s.lfoSync) rowOf(host, lbl('RATE'), icSelect(INST_LFO_DIVS, s.lfoDiv, (v) => set('lfoDiv', v), 'ismp-lfo-div', 'LFO division'));
    else sl(host, 'lfoRate', 'RATE', { fmt: icFmt.hz, curve: 'log' });
    sl(host, 'lfoAttack', 'ATTACK', { fmt: icFmt.time, curve: 'pow' });
    sl(host, 'lfoOffset', 'OFFSET', { fmt: (v) => Math.round(v * 360) + '°' });
    sl(host, 'lfoKey', 'KEY → RATE', { fmt: icFmt.pct });
    sl(host, 'lfoVol', '→ VOLUME', { fmt: icFmt.pct });
    sl(host, 'lfoPitch', '→ PITCH', { fmt: icFmt.st, step: 0.1 });
    sl(host, 'lfoPan', '→ PAN', { fmt: icFmt.pct });
    sl(host, 'fltLfo', '→ FILTER', { fmt: icFmt.st, step: 0.1 });
  }

  function tabGlobal(host) {
    sl(host, 'volume', 'VOLUME', { fmt: icFmt.db, step: 0.1 });
    sl(host, 'pan', 'PAN', { fmt: icFmt.pan, step: 0.01 });
    sl(host, 'velVol', 'VEL → VOL', { fmt: icFmt.pct });
    sl(host, 'transpose', 'TRANSPOSE', { fmt: icFmt.st, step: 1 });
    sl(host, 'detune', 'DETUNE', { fmt: icFmt.ct, step: 1 });
    sl(host, 'spread', 'SPREAD', { fmt: icFmt.pct });
    sl(host, 'voices', 'VOICES', { fmt: icFmt.int, step: 1 });
    rowOf(host, lbl('GLIDE'), icSeg(INST_GLIDE, s.glideMode, (v) => set('glideMode', v), 'ismp-glide', 'Glide mode'), tog('retrig', 'RETRIG'));
    sl(host, 'glideTime', 'GLIDE TIME', { fmt: icFmt.time, curve: 'pow' });
  }

  function tabWarp(host) {
    const beats = icEl('span', 'inst-readout ismp-warp-beats');
    const txt = () => (beats.textContent = (Math.round(s.warpBeats * 100) / 100) + ' BEATS');
    const setBeats = (v) => {
      set('warpBeats', Math.max(INST_SMP.warpBeats.min, Math.min(INST_SMP.warpBeats.max, v)));
      txt();
    };
    const readBack = async () => {
      const v = await E.smpGet(eid, 'warpBeats');
      if (v > 0) s.warpBeats = v;
      ctx.dirty();
      txt();
    };
    const warpCmd = async (field, k) => {
      s.warpBeats = Math.max(INST_SMP.warpBeats.min, Math.min(INST_SMP.warpBeats.max, s.warpBeats * k));
      await E.smpSetRaw(eid, field, 1);
      readBack();
    };
    txt();
    rowOf(host, tog('warp', 'WARP', async () => {
      if (s.warp) await readBack();
      tabs.refresh();
    }));
    host.appendChild(icEl('div', 'inst-hint', s.warp ? 'The sample follows the song tempo and plays as the number of beats below.' : 'Off: the pitch follows the playback speed.'));
    if (!s.warp) return;
    rowOf(
      host,
      icBtn('÷2', 'ismp-warp-half', () => warpCmd(INST_SMP_CMD.warpHalf, 0.5), 'Half as many beats'),
      icBtn('−', 'ismp-warp-less', () => setBeats(s.warpBeats - 1), 'One beat less'),
      beats,
      icBtn('+', 'ismp-warp-more', () => setBeats(s.warpBeats + 1), 'One beat more'),
      icBtn('×2', 'ismp-warp-double', () => warpCmd(INST_SMP_CMD.warpDouble, 2), 'Twice as many beats')
    );
    rowOf(host, icBtn('FROM TEMPO', 'ismp-warp-auto', () => {
      if (!frames) return;
      const raw = ((frames * (s.end - s.start)) / rate) * (ctx.bpm() / 60);
      setBeats(Math.max(1, Math.pow(2, Math.round(Math.log2(Math.max(0.25, raw))))));
    }, 'Set the beats from the region length at the song tempo'));
  }

  function tabSlice(host) {
    const again = () => analyse();
    rowOf(host, icSeg(INST_SLICE_METHODS, s.sliceMethod, (v) => {
      set('sliceMethod', v);
      if (v !== INST_SLICE_MANUAL) again();
      else tabs.refresh();
    }, 'ismp-slice-method', 'Slice by'));
    if (s.sliceMethod === 0) {
      const r = sl(host, 'sliceSens', 'SENSITIVITY', { fmt: icFmt.pct });
      r.querySelector('input').addEventListener('change', again);
    } else if (s.sliceMethod === 1) {
      rowOf(host, lbl('DIVISION'), icSelect(INST_SLICE_DIVS, s.sliceDiv, (v) => (set('sliceDiv', v), again()), 'ismp-slice-div', 'Slice division'));
    } else if (s.sliceMethod === 2) {
      const r = sl(host, 'sliceRegions', 'REGIONS', { fmt: icFmt.int, step: 1 });
      r.querySelector('input').addEventListener('change', again);
    } else {
      rowOf(host, icBtn('CLEAR MARKERS', 'ismp-slice-clear is-danger', () => {
        s.slices = [];
        pushSlices();
        tabs.refresh();
        draw();
      }));
    }
    rowOf(host, lbl('PLAYBACK'), icSeg(INST_SLICE_PLAY, s.slicePlay, (v) => set('slicePlay', v), 'ismp-slice-play', 'Slice playback'));
    host.appendChild(icEl('div', 'inst-readout ismp-slice-count', s.slices.length + ' slices · keys from ' + instNoteName(INST_SLICE_BASE)));
    rowOf(
      host,
      icBtn('SLICES → DRUM KIT', 'ismp-to-kit', () => {
        if (!s.slices.length) return ctx.say('There are no slices yet.');
        alive = false;
        handle.close();
        ctx.toKit(track);
      }),
      icBtn('SLICES → MIDI CLIP', 'ismp-to-clip', () => {
        if (!s.slices.length) return ctx.say('There are no slices yet.');
        ctx.toClip(track);
      })
    );
  }

  const tabs = icTabs(
    [
      { id: 'sample', label: 'SAMPLE', render: tabSample },
      { id: 'slice', label: 'SLICE', render: tabSlice, hidden: s.mode !== 2 },
      { id: 'filter', label: 'FILTER', render: tabFilter },
      { id: 'env', label: 'ENV', render: tabEnv },
      { id: 'lfo', label: 'LFO', render: tabLfo },
      { id: 'global', label: 'GLOBAL', render: tabGlobal },
      { id: 'warp', label: 'WARP', render: tabWarp },
    ],
    opts.tab || 'sample',
    'ismp-tabs'
  );

  root.append(head, modeSeg, tools, wave, hint, keys, tabs);
  const handle = openSheet({
    title: 'SAMPLER · ' + track.name,
    content: root,
    onClose: () => {
      alive = false;
      clearInterval(poll);
      keys.release();
    },
  });
  handle.analyse = analyse;
  paintHead();
  pcmReady = loadPcm();
  if (typeof ResizeObserver === 'function') new ResizeObserver(() => draw()).observe(wave);
  kick();
  return handle;
}
