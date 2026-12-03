// Audio clip editor: waveform with region, loop brace, fades, volume envelope, time selection and warp.
import { openSheet } from './ui-shell.js';
import { icEl, icBtn, icToggle, icSeg, icSelect, icSlider, icTabs, icFmt, icFitCanvas, icWaveColumns, icDrawWave } from './ui-inst-common.js';
import { mountWarpPanel, loadWarpMarkers, drawWarpMarkers, hitWarpMarker, moveWarpMarker, warpTargetArgs } from './ui-warp.js';
import { DAW_PPQN } from './daw-core.js';

const CE_H = 230;
const CE_BAND = 22;
const CE_TOOLS = ['SELECT', 'HANDLES', 'ENVELOPE', 'WARP'];
const CE_ENV_MAX = 2;

// Opens the editor for arrangement item `id`; `ctx` is the arrangement's editor context.
export function openClipEditor(ctx, id) {
  const I = () => ctx.item(id);
  if (!I()) return null;
  const { call, act, say } = ctx;
  const V = { a: 0, b: 1 };
  const U = { tool: 0, selA: -1, selB: -1, cursor: -1, snapOn: true, snap: 240, drag: null };
  let pcm = null;
  let rate = 48000;
  let frames = 1;
  let markers = [];
  let warpPanel = null;
  let closed = false;

  const root = icEl('div', 'ce-root');
  const head = icEl('div', 'ce-head');
  const toolSeg = icSeg(CE_TOOLS, 0, (i) => setTool(i), 'ce-tools', 'Editing tool');
  const undoB = icBtn('↶', 'ce-undo ce-hist', () => ctx.undo(), 'Undo the last project edit');
  const redoB = icBtn('↷', 'ce-redo ce-hist', () => ctx.redo(), 'Redo the project edit');
  const playB = icBtn('▶', 'ce-play', () => audition(U.cursor >= 0 ? U.cursor : U.selA >= 0 ? U.selA : null), 'Play from the cursor');
  head.append(undoB, redoB, playB, toolSeg);
  const cv = icEl('canvas', 'ce-wave');
  cv.style.touchAction = 'none';
  cv.style.height = CE_H + 'px';
  cv.setAttribute('role', 'application');
  cv.setAttribute('aria-label', 'Clip waveform');
  const info = icEl('div', 'ce-info');
  const bar = icEl('div', 'ce-bar');
  const snapT = icToggle('SNAP', 'ce-snap', true, (v) => (U.snapOn = v), 'Snap to the grid');
  const snapS = icSelect(ctx.snaps.filter((s) => s[1] > 0), U.snap, (v) => ((U.snap = v), draw()), 'ce-grid', 'Grid');
  const zOut = icBtn('−', 'ce-zoom-out', () => zoom(1.6), 'Zoom out');
  const zIn = icBtn('+', 'ce-zoom-in', () => zoom(1 / 1.6), 'Zoom in');
  const zFit = icBtn('FIT', 'ce-zoom-fit', () => ((V.a = 0), (V.b = 1), draw()), 'Show the whole sample');
  bar.append(snapT, snapS, zOut, zIn, zFit);
  root.append(head, cv, info, bar);

  // ---------- time mapping ----------
  const C = () => I().clip;
  const warped = () => !!C().warp && markers.length >= 2;
  const ratio = () => Math.pow(2, ((C().transpose || 0) + (C().detune || 0) / 100) / 12);
  const fpt = () => (rate * ratio() * 60) / (ctx.bpm() * DAW_PPQN);
  const tps = () => (ctx.bpm() / 60) * DAW_PPQN;
  function beatToSrc(b) {
    const n = markers.length;
    let i = 0;
    while (i < n - 2 && markers[i + 1].beat <= b) i++;
    const [p, q] = [markers[i], markers[i + 1]];
    return p.frame + ((b - p.beat) * (q.frame - p.frame)) / (q.beat - p.beat);
  }
  function srcToBeat(f) {
    const n = markers.length;
    let i = 0;
    while (i < n - 2 && markers[i + 1].frame <= f) i++;
    const [p, q] = [markers[i], markers[i + 1]];
    return p.beat + ((f - p.frame) * (q.beat - p.beat)) / (q.frame - p.frame);
  }
  const beat0 = () => (C().beatEnd > C().beatStart ? C().beatStart : markers[0].beat);
  const beat1 = () => (C().beatEnd > C().beatStart ? C().beatEnd : markers[markers.length - 1].beat);
  // Region in source frames.
  function region() {
    const c = C();
    if (warped()) return [beatToSrc(beat0()), beatToSrc(beat1())];
    const lo = Math.max(0, Math.min(frames, c.srcStart || 0));
    return [lo, c.srcLen > 0 ? Math.min(frames, lo + c.srcLen) : frames];
  }
  // Ticks from the clip origin <-> source frame.
  function srcOfLocal(local) {
    const [r0, r1] = region();
    const f = warped() ? beatToSrc(beat0() + local / DAW_PPQN) : r0 + local * fpt();
    return C().reverse ? r0 + r1 - f : f;
  }
  function localOfSrc(f) {
    const [r0, r1] = region();
    if (C().reverse) f = r0 + r1 - f;
    return warped() ? (srcToBeat(f) - beat0()) * DAW_PPQN : (f - r0) / fpt();
  }
  const origin = () => I().start - I().offset;
  const absOfSrc = (f) => origin() + localOfSrc(f);
  const srcOfAbs = (t) => srcOfLocal(t - origin());
  const snapAbs = (t) => (U.snapOn && U.snap ? Math.round(t / U.snap) * U.snap : t);
  const snapSrc = (f) => (U.snapOn && U.snap ? srcOfAbs(snapAbs(absOfSrc(f))) : f);

  // ---------- view ----------
  const W = () => cv.clientWidth || 320;
  const X = (f) => ((f / frames - V.a) / (V.b - V.a)) * W();
  const F = (x) => (V.a + (x / W()) * (V.b - V.a)) * frames;
  function zoom(k, at = 0.5) {
    const span = Math.max(64 / frames, Math.min(1, (V.b - V.a) * k));
    const mid = V.a + (V.b - V.a) * at;
    V.a = Math.max(0, Math.min(1 - span, mid - span * at));
    V.b = V.a + span;
    draw();
  }

  function loopBrace() {
    const c = C();
    const [r0, r1] = region();
    if (!(c.loopLen > 0)) return [r0, r1];
    if (warped()) return [beatToSrc(beat0() + (c.loopStart || 0)), beatToSrc(beat0() + (c.loopStart || 0) + c.loopLen)];
    return [r0 + (c.loopStart || 0), Math.min(r1, r0 + (c.loopStart || 0) + c.loopLen)];
  }
  const fadeInSrc = () => srcOfLocal(I().offset + (C().fadeIn || 0) * tps());
  const fadeOutSrc = () => srcOfLocal(I().offset + I().length - (C().fadeOut || 0) * tps());
  const envY = (g) => CE_BAND * 2 + (1 - Math.min(CE_ENV_MAX, g) / CE_ENV_MAX) * (CE_H - CE_BAND * 3);
  const envG = (y) => Math.max(0, Math.min(CE_ENV_MAX, (1 - (y - CE_BAND * 2) / (CE_H - CE_BAND * 3)) * CE_ENV_MAX));

  function draw() {
    const it = I();
    if (closed || !it || !cv.isConnected) return;
    const c = it.clip;
    const [g, w] = icFitCanvas(cv, CE_H);
    if (!g) return;
    g.fillStyle = '#10161b';
    g.fillRect(0, 0, w, CE_H);
    const [r0, r1] = region();
    const xs = (f) => Math.max(-2, Math.min(w + 2, X(f)));
    g.fillStyle = 'rgba(43,166,225,0.10)';
    g.fillRect(xs(r0), CE_BAND * 2, xs(r1) - xs(r0), CE_H - CE_BAND * 3);
    // what the placement plays in its first pass
    const p0 = srcOfLocal(it.offset);
    const p1 = srcOfLocal(Math.min(it.offset + it.length, localOfSrc(c.reverse ? r0 : r1)));
    g.fillStyle = 'rgba(117,194,64,0.10)';
    g.fillRect(Math.min(xs(p0), xs(p1)), CE_BAND * 2, Math.abs(xs(p1) - xs(p0)), CE_H - CE_BAND * 3);
    // beat grid at the project tempo
    const t0 = absOfSrc(F(0));
    const t1 = absOfSrc(F(w));
    const [ta, tb] = [Math.min(t0, t1), Math.max(t0, t1)];
    let step = U.snap || DAW_PPQN;
    while (((tb - ta) / step) * 1 > w / 14) step *= 2;
    g.font = '10px sans-serif';
    for (let t = Math.ceil(ta / step) * step; t <= tb && Number.isFinite(t); t += step) {
      const x = Math.round(X(srcOfAbs(t))) + 0.5;
      const beats = t / DAW_PPQN;
      const bar = Math.abs(beats / ctx.bpb() - Math.round(beats / ctx.bpb())) < 1e-6;
      const beat = Math.abs(beats - Math.round(beats)) < 1e-6;
      g.strokeStyle = bar ? 'rgba(238,253,255,0.38)' : beat ? 'rgba(238,253,255,0.18)' : 'rgba(238,253,255,0.07)';
      g.beginPath();
      g.moveTo(x, CE_BAND * 2);
      g.lineTo(x, CE_H - CE_BAND);
      g.stroke();
      if (bar && t >= 0) {
        g.fillStyle = 'rgba(238,253,255,0.7)';
        g.fillText(String(Math.round(beats / ctx.bpb()) + 1), x + 3, CE_H - 7);
      }
    }
    if (pcm) icDrawWave(g, icWaveColumns(pcm, V.a, V.b, Math.max(8, Math.round(w))), 0, CE_BAND * 2, w, CE_H - CE_BAND * 3, c.color || '#2ba6e1');
    else {
      g.fillStyle = '#8b9caa';
      g.fillText('Loading the sample…', 10, CE_H / 2);
    }
    // time selection
    if (U.selB > U.selA && U.selA >= 0) {
      g.fillStyle = 'rgba(255,211,77,0.22)';
      g.fillRect(X(U.selA), CE_BAND * 2, X(U.selB) - X(U.selA), CE_H - CE_BAND * 3);
    }
    // region handles
    const flag = (f, label, y, col, left) => {
      const x = Math.round(X(f));
      if (x < -30 || x > w + 30) return;
      g.fillStyle = col;
      g.fillRect(x, y, 1.5, CE_H - CE_BAND - y);
      g.fillRect(left ? x - 22 : x, y, 22, CE_BAND - 4);
      g.fillStyle = '#0c1216';
      g.fillText(label, (left ? x - 22 : x) + 4, y + 13);
    };
    g.font = '10px sans-serif';
    flag(r0, 'S', 0, '#75c240', false);
    flag(r1, 'E', 0, '#75c240', true);
    if (it.looped) {
      const [l0, l1] = loopBrace();
      g.fillStyle = 'rgba(224,160,48,0.5)';
      g.fillRect(X(l0), CE_BAND, X(l1) - X(l0), 5);
      flag(l0, 'L', CE_BAND, '#e0a030', false);
      flag(l1, 'L', CE_BAND, '#e0a030', true);
    }
    // start offset
    const xo = X(p0);
    g.fillStyle = '#eefdff';
    g.beginPath();
    g.moveTo(xo, CE_H - CE_BAND);
    g.lineTo(xo - 9, CE_H - 2);
    g.lineTo(xo + 9, CE_H - 2);
    g.fill();
    // fades
    const top = CE_BAND * 2;
    const bot = CE_H - CE_BAND;
    const fadeLine = (fa, fb, curve, up) => {
      g.strokeStyle = '#ffd34d';
      g.beginPath();
      for (let i = 0; i <= 16; i++) {
        const u = i / 16;
        const shaped = Math.pow(u, Math.pow(2, (curve || 0) * 2));
        const x = X(fa + (fb - fa) * u);
        const y = up ? bot - (bot - top) * shaped : bot - (bot - top) * Math.pow(1 - u, Math.pow(2, (curve || 0) * 2));
        if (i) g.lineTo(x, y);
        else g.moveTo(x, y);
      }
      g.stroke();
    };
    const fi = fadeInSrc();
    const fo = fadeOutSrc();
    fadeLine(p0, fi, c.fadeInCurve, true);
    fadeLine(fo, p1, c.fadeOutCurve, false);
    g.fillStyle = '#ffd34d';
    g.fillRect(X(fi) - 6, top - 2, 12, 12);
    g.fillRect(X(fo) - 6, top - 2, 12, 12);
    // envelope
    const env = c.env || [];
    g.strokeStyle = U.tool === 2 ? '#ff7ab0' : 'rgba(255,122,176,0.5)';
    g.lineWidth = U.tool === 2 ? 2 : 1;
    g.beginPath();
    if (!env.length) {
      g.moveTo(0, envY(1));
      g.lineTo(w, envY(1));
    } else {
      g.moveTo(0, envY(env[1]));
      for (let i = 0; i < env.length; i += 2) g.lineTo(X(srcOfLocal(env[i])), envY(env[i + 1]));
      g.lineTo(w, envY(env[env.length - 1]));
    }
    g.stroke();
    g.lineWidth = 1;
    if (U.tool === 2) {
      g.fillStyle = '#ff7ab0';
      for (let i = 0; i < env.length; i += 2) {
        g.beginPath();
        g.arc(X(srcOfLocal(env[i])), envY(env[i + 1]), 6, 0, Math.PI * 2);
        g.fill();
      }
    }
    if (c.warp && markers.length) drawWarpMarkers(g, { x0: V.a * frames, x1: V.b * frames, width: w, height: CE_H }, markers, { active: U.tool === 3 });
    if (U.cursor >= 0) {
      g.strokeStyle = '#ffd34d';
      g.beginPath();
      g.moveTo(Math.round(X(U.cursor)) + 0.5, 0);
      g.lineTo(Math.round(X(U.cursor)) + 0.5, CE_H);
      g.stroke();
    }
    const pt = ctx.playTick();
    if (pt >= it.start && pt <= it.start + it.length) {
      let local = pt - origin();
      const span = localOfSrc(c.reverse ? r0 : r1);
      if (it.looped && span > 0) local %= span;
      const x = Math.round(X(srcOfLocal(local))) + 0.5;
      g.strokeStyle = '#eefdff';
      g.beginPath();
      g.moveTo(x, 0);
      g.lineTo(x, CE_H);
      g.stroke();
    }
    const secs = (f) => (f / rate).toFixed(3) + ' s';
    info.textContent =
      U.selB > U.selA && U.selA >= 0
        ? `Selection ${secs(U.selA)} – ${secs(U.selB)} · ${((absOfSrc(U.selB) - absOfSrc(U.selA)) / DAW_PPQN).toFixed(2)} beats`
        : `${c.name} · region ${secs(r0)} – ${secs(r1)}` + (c.warp ? ' · warped' : '') + (it.looped ? ' · loop' : '');
    const h = ctx.hist();
    undoB.disabled = !h.undo;
    redoB.disabled = !h.redo;
    undoB.title = h.undo ? 'Undo: ' + h.undoName : 'Nothing to undo';
    redoB.title = h.redo ? 'Redo: ' + h.redoName : 'Nothing to redo';
    playB.textContent = ctx.isPlaying() ? '■' : '▶';
  }

  function setTool(i) {
    U.tool = i;
    cv.dataset.tool = CE_TOOLS[i].toLowerCase();
    if (toolSeg.setValue) toolSeg.setValue(i);
    say(['Drag to select time; tap to set the cursor and play from there.', 'Drag S / E, the loop brace, the start triangle or the fade squares (up and down bends a fade).', 'Tap to add a breakpoint, drag to move it, hold it to delete it.', 'Drag a warp marker; double tap to add one.'][i]);
    draw();
  }

  async function audition(f) {
    const it = I();
    if (!it) return;
    if (ctx.isPlaying()) return ctx.togglePlay();
    const t = f == null ? it.start : Math.max(it.start, Math.min(it.start + it.length - 1, absOfSrc(f)));
    ctx.seek(t);
    await ctx.togglePlay();
  }

  // ---------- engine edits ----------
  const setF = (f, v) => call('session_audio_clip_set', [I().ecl, f, v]);
  const extF = (f, v) => call('session_audio_clip_ext_set', [I().ecl, f, v]);
  const done = () => {
    ctx.dirty();
    ctx.draw();
    draw();
  };
  const edit = (name, fn) =>
    act(name, async () => {
      if (!I()) return;
      await fn(I(), I().clip);
      done();
    });

  const commitRegion = (r0, r1) =>
    edit('Clip region', async (it, c) => {
      if (warped()) {
        c.beatStart = srcToBeat(r0);
        c.beatEnd = srcToBeat(r1);
        await setF(15, c.beatStart);
        await setF(16, c.beatEnd);
      } else {
        c.srcStart = Math.max(0, Math.round(r0));
        c.srcLen = Math.max(1, Math.round(r1 - r0));
        await setF(1, c.srcStart);
        await setF(2, c.srcLen);
      }
      c.natural = false;
    });
  const commitLoop = (l0, l1) =>
    edit('Loop brace', async (it, c) => {
      const [r0] = region();
      if (warped()) {
        c.loopStart = Math.max(0, srcToBeat(l0) - beat0());
        c.loopLen = Math.max(1 / 64, srcToBeat(l1) - srcToBeat(l0));
      } else {
        c.loopStart = Math.max(0, Math.round(l0 - r0));
        c.loopLen = Math.max(16, Math.round(l1 - l0));
      }
      await extF(3, c.loopStart);
      await extF(4, c.loopLen);
    });
  const commitEnv = () => edit('Volume envelope', (it, c) => call('session_audio_env_put', [it.ecl, c.env.length / 2], { pcm: new Float32Array(c.env) }));

  async function syncWarp() {
    const it = I();
    if (!it) return;
    const c = it.clip;
    const tgt = { kind: 'clip', clip: it.ecl };
    const args = warpTargetArgs(tgt);
    c.warp = (await call('session_warp_get', [...args, 0])).value >= 0.5;
    c.mode = (await call('session_warp_get', [...args, 1])).value | 0;
    c.transpose = (await call('session_audio_clip_get', [it.ecl, 7])).value;
    c.detune = (await call('session_audio_clip_get', [it.ecl, 8])).value;
    markers = c.warp ? await loadWarpMarkers(call, tgt) : [];
    c.markers = [];
    markers.forEach((m) => c.markers.push(m.frame, m.beat));
    c.origBpm = (await call('session_warp_get', [...args, 12])).value || 0;
    if (c.warp) {
      c.beatStart = (await call('session_audio_clip_get', [it.ecl, 15])).value;
      c.beatEnd = (await call('session_audio_clip_get', [it.ecl, 16])).value;
    }
    done();
  }

  // ---------- gestures ----------
  const pts = new Map();
  let gest = null;
  let lastTap = 0;
  let holdTimer = 0;
  const pos = (e) => {
    const r = cv.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  };
  function hitHandle(p) {
    const it = I();
    const near = (f) => Math.abs(X(f) - p.x);
    const [r0, r1] = region();
    const cands = [];
    if (p.y < CE_BAND + 6) cands.push(['rs', near(r0) - (p.x >= X(r0) ? 12 : 0)], ['re', near(r1) - (p.x <= X(r1) ? 12 : 0)]);
    if (it.looped && p.y >= CE_BAND - 4 && p.y < CE_BAND * 2 + 6) {
      const [l0, l1] = loopBrace();
      cands.push(['ls', near(l0) - (p.x >= X(l0) ? 12 : 0)], ['le', near(l1) - (p.x <= X(l1) ? 12 : 0)]);
    }
    if (p.y > CE_H - CE_BAND - 8) cands.push(['off', near(srcOfLocal(it.offset))]);
    if (p.y >= CE_BAND * 2 - 10 && p.y < CE_BAND * 2 + 26) cands.push(['fi', near(fadeInSrc())], ['fo', near(fadeOutSrc())]);
    if (!cands.length) cands.push(['rs', near(r0)], ['re', near(r1)], ['off', near(srcOfLocal(it.offset))], ['fi', near(fadeInSrc())], ['fo', near(fadeOutSrc())]);
    cands.sort((a, b) => a[1] - b[1]);
    return cands[0] && cands[0][1] < 26 ? cands[0][0] : null;
  }
  function hitEnv(p) {
    const env = C().env || [];
    let best = -1;
    let bd = 24;
    for (let i = 0; i < env.length; i += 2) {
      const d = Math.hypot(X(srcOfLocal(env[i])) - p.x, envY(env[i + 1]) - p.y);
      if (d < bd) {
        bd = d;
        best = i;
      }
    }
    return best;
  }

  cv.addEventListener('pointerdown', (e) => {
    const p = pos(e);
    pts.set(e.pointerId, p);
    try {
      cv.setPointerCapture(e.pointerId);
    } catch (_) {}
    clearTimeout(holdTimer);
    if (pts.size === 2) {
      const [a, b] = [...pts.values()];
      gest = { kind: 'pinch', d0: Math.abs(a.x - b.x) || 1, a0: V.a, b0: V.b, f0: F((a.x + b.x) / 2) / frames };
      return;
    }
    if (pts.size > 2 || !I()) return;
    const it = I();
    const c = it.clip;
    gest = { kind: 'tap', x0: p.x, y0: p.y, moved: false };
    if (U.tool === 1) {
      const h = hitHandle(p);
      if (h) gest = { kind: 'handle', h, x0: p.x, y0: p.y, moved: false, r: region(), l: loopBrace(), off: it.offset, fi: c.fadeIn || 0, fo: c.fadeOut || 0, cv0: (h === 'fi' ? c.fadeInCurve : c.fadeOutCurve) || 0 };
    } else if (U.tool === 2) {
      const i = hitEnv(p);
      if (i >= 0) {
        gest = { kind: 'env', i, x0: p.x, y0: p.y, moved: false };
        const g0 = gest;
        holdTimer = setTimeout(() => {
          if (gest === g0 && !g0.moved) {
            gest = { kind: 'done' };
            c.env.splice(g0.i, 2);
            if (navigator.vibrate) navigator.vibrate(10);
            commitEnv();
          }
        }, 500);
      }
    } else if (U.tool === 3 && c.warp) {
      const i = hitWarpMarker({ x0: V.a * frames, x1: V.b * frames, width: W(), height: CE_H }, markers, p.x);
      if (i >= 0) gest = { kind: 'warp', i, x0: p.x, moved: false, frame: markers[i].frame };
    }
  });

  cv.addEventListener('pointermove', (e) => {
    if (!pts.has(e.pointerId)) return;
    const p = pos(e);
    pts.set(e.pointerId, p);
    if (!gest || !I()) return;
    if (gest.kind === 'pinch' && pts.size >= 2) {
      const [a, b] = [...pts.values()];
      const span = Math.max(64 / frames, Math.min(1, ((gest.b0 - gest.a0) * gest.d0) / (Math.abs(a.x - b.x) || 1)));
      const at = (a.x + b.x) / 2 / W();
      V.a = Math.max(0, Math.min(1 - span, gest.f0 - span * at));
      V.b = V.a + span;
      draw();
      return;
    }
    if (!gest.moved && Math.hypot(p.x - gest.x0, p.y - (gest.y0 ?? p.y)) < 6) return;
    gest.moved = true;
    clearTimeout(holdTimer);
    const it = I();
    const c = it.clip;
    const f = Math.max(0, Math.min(frames, F(p.x)));
    if (gest.kind === 'tap' && U.tool === 0) gest = { kind: 'sel', f0: snapSrc(Math.max(0, Math.min(frames, F(gest.x0)))), moved: true };
    if (gest.kind === 'sel') {
      const f1 = snapSrc(f);
      U.selA = Math.min(gest.f0, f1);
      U.selB = Math.max(gest.f0, f1);
      U.cursor = -1;
    } else if (gest.kind === 'handle') {
      const h = gest.h;
      const sf = snapSrc(f);
      if (h === 'rs' || h === 're') {
        const r = h === 'rs' ? [Math.min(sf, gest.r[1] - 64), gest.r[1]] : [gest.r[0], Math.max(sf, gest.r[0] + 64)];
        if (warped()) {
          c.beatStart = srcToBeat(r[0]);
          c.beatEnd = srcToBeat(r[1]);
        } else {
          c.srcStart = Math.max(0, r[0]);
          c.srcLen = Math.max(1, r[1] - r[0]);
        }
        gest.out = r;
      } else if (h === 'ls' || h === 'le') {
        const l = h === 'ls' ? [Math.min(sf, gest.l[1] - 64), gest.l[1]] : [gest.l[0], Math.max(sf, gest.l[0] + 64)];
        const [r0] = region();
        if (warped()) {
          c.loopStart = Math.max(0, srcToBeat(l[0]) - beat0());
          c.loopLen = Math.max(1 / 64, srcToBeat(l[1]) - srcToBeat(l[0]));
        } else {
          c.loopStart = Math.max(0, l[0] - r0);
          c.loopLen = Math.max(16, l[1] - l[0]);
        }
        gest.out = l;
      } else if (h === 'off') {
        gest.out = Math.max(0, snapAbs(absOfSrc(f)) - origin());
        gest.ghost = srcOfLocal(gest.out);
        U.cursor = gest.ghost;
      } else {
        const secs = Math.abs(localOfSrc(f) - (h === 'fi' ? it.offset : it.offset + it.length)) / tps();
        const curve = Math.max(-1, Math.min(1, gest.cv0 + (p.y - gest.y0) / 70));
        if (h === 'fi') {
          c.fadeIn = Math.min(60, secs);
          c.fadeInCurve = curve;
        } else {
          c.fadeOut = Math.min(60, secs);
          c.fadeOutCurve = curve;
        }
      }
    } else if (gest.kind === 'env') {
      const prev = gest.i >= 2 ? c.env[gest.i - 2] : 0;
      const next = gest.i + 2 < c.env.length ? c.env[gest.i + 2] : Infinity;
      c.env[gest.i] = Math.max(prev, Math.min(next, Math.max(0, localOfSrc(f))));
      c.env[gest.i + 1] = envG(p.y);
    } else if (gest.kind === 'warp') {
      const lo = gest.i > 0 ? markers[gest.i - 1].frame + 1 : 0;
      const hi = gest.i + 1 < markers.length ? markers[gest.i + 1].frame - 1 : frames;
      markers[gest.i].frame = Math.max(lo, Math.min(hi, f));
    }
    draw();
  });

  const end = async (e) => {
    if (!pts.has(e.pointerId)) return;
    pts.delete(e.pointerId);
    clearTimeout(holdTimer);
    const g0 = gest;
    if (!g0) return;
    if (g0.kind === 'pinch') {
      gest = pts.size ? { kind: 'done' } : null;
      return;
    }
    if (pts.size) return;
    gest = null;
    const it = I();
    if (!it || e.type === 'pointercancel') return draw();
    const c = it.clip;
    const p = pos(e);
    if (g0.kind === 'handle' && g0.moved) {
      const h = g0.h;
      if ((h === 'rs' || h === 're') && g0.out) await commitRegion(g0.out[0], g0.out[1]);
      else if ((h === 'ls' || h === 'le') && g0.out) await commitLoop(g0.out[0], g0.out[1]);
      else if (h === 'off' && g0.out != null) {
        U.cursor = -1;
        await ctx.trim(it, it.start, it.length, g0.out, it.looped);
        done();
      } else if (h === 'fi')
        await edit('Fade in', async () => {
          await setF(4, c.fadeIn);
          await extF(1, c.fadeInCurve || 0);
        });
      else if (h === 'fo')
        await edit('Fade out', async () => {
          await setF(5, c.fadeOut);
          await extF(2, c.fadeOutCurve || 0);
        });
    } else if (g0.kind === 'env' && g0.moved) await commitEnv();
    else if (g0.kind === 'warp' && g0.moved) {
      const m = markers[g0.i];
      await act('Warp marker', async () => {
        await moveWarpMarker(call, { kind: 'clip', clip: it.ecl }, g0.i, m.frame, m.beat);
        await syncWarp();
      });
    } else if (g0.kind === 'tap' && !g0.moved) {
      const f = Math.max(0, Math.min(frames, F(p.x)));
      const dbl = performance.now() - lastTap < 320;
      lastTap = performance.now();
      if (U.tool === 2) {
        c.env = c.env || [];
        const local = Math.max(0, localOfSrc(f));
        let i = 0;
        while (i < c.env.length && c.env[i] <= local) i += 2;
        c.env.splice(i, 0, local, envG(p.y));
        await commitEnv();
      } else if (U.tool === 3 && c.warp && dbl) {
        const list = markers.concat([{ frame: f, beat: srcToBeat(f) }]).sort((a, b) => a.frame - b.frame);
        const flat = new Float32Array(list.length * 2);
        list.forEach((m, k) => flat.set([m.frame, m.beat], k * 2));
        await act('Add warp marker', async () => {
          await call('session_warp_markers_set', [...warpTargetArgs({ kind: 'clip', clip: it.ecl }), list.length], { pcm: flat });
          await syncWarp();
        });
      } else {
        U.selA = U.selB = -1;
        U.cursor = snapSrc(f);
        if (U.tool === 0) audition(U.cursor);
      }
    }
    draw();
  };
  cv.addEventListener('pointerup', end);
  cv.addEventListener('pointercancel', end);
  cv.addEventListener('contextmenu', (e) => e.preventDefault());

  // ---------- selection operations ----------
  function selTicks() {
    const it = I();
    if (!(U.selB > U.selA && U.selA >= 0)) return null;
    const a = absOfSrc(U.selA);
    const b = absOfSrc(U.selB);
    const lo = Math.max(it.start, Math.min(a, b));
    const hi = Math.min(it.start + it.length, Math.max(a, b));
    return hi > lo + 1 ? [lo, hi] : null;
  }
  const needSel = (fn) => () => {
    const r = selTicks();
    if (!r) return say('Drag a time selection on the waveform first (SELECT tool).');
    return fn(r[0], r[1], I());
  };
  const after = () => {
    U.selA = U.selB = -1;
    if (!I()) {
      say('The clip is gone; the editor closed.');
      sheet.close();
      return;
    }
    done();
  };
  const ops = {
    cut: needSel((a, b, it) =>
      act('Cut', async () => {
        ctx.copyRange(it, a, b);
        await ctx.carve(it, a, b);
        after();
      })
    ),
    copy: needSel((a, b, it) => {
      ctx.copyRange(it, a, b);
      say('Selection copied.');
    }),
    paste: () => {
      const it = I();
      if (!ctx.hasClipboard()) return say('Nothing to paste.');
      const f = U.cursor >= 0 ? U.cursor : U.selA;
      const t = f >= 0 ? absOfSrc(f) : ctx.playTick();
      return act('Paste', async () => {
        await ctx.paste(it, Math.max(0, snapAbs(t)));
        after();
      });
    },
    del: needSel((a, b, it) =>
      act('Delete selection', async () => {
        await ctx.carve(it, a, b);
        await ctx.shiftFrom(it, b, a - b);
        after();
      })
    ),
    silence: needSel((a, b, it) =>
      act('Silence', async () => {
        await ctx.carve(it, a, b);
        after();
      })
    ),
    split: () => {
      const it = I();
      const r = selTicks();
      const at = U.cursor >= 0 ? snapAbs(absOfSrc(U.cursor)) : null;
      if (!r && at == null) return say('Tap the waveform to set the cursor, or drag a selection.');
      return act('Split', async () => {
        if (r) {
          await ctx.cutAt(it, r[0]);
          await ctx.cutAt(it, r[1]);
        } else await ctx.cutAt(it, at);
        after();
      });
    },
    dup: needSel((a, b, it) =>
      act('Duplicate selection', async () => {
        ctx.copyRange(it, a, b);
        await ctx.paste(it, b);
        after();
      })
    ),
    consolidate: () => {
      const it = I();
      const r = selTicks() || [it.start, it.start + it.length];
      return act('Consolidate', async () => {
        await ctx.consolidate(it, r[0], r[1]);
        after();
      });
    },
    crop: needSel((a, b, it) =>
      act('Crop', async () => {
        await ctx.trim(it, a, b - a, it.offset + (a - it.start), it.looped);
        after();
      })
    ),
  };

  // ---------- tabs ----------
  const row = (...els) => {
    const r = icEl('div', 'ce-row');
    r.append(...els);
    return r;
  };
  function clipTab(body) {
    const it = I();
    if (!it) return;
    const c = it.clip;
    const name = icEl('input', 'ce-name arr-menu-input');
    name.type = 'text';
    name.value = c.name;
    name.setAttribute('aria-label', 'Clip name');
    name.addEventListener('change', () => name.value.trim() && ctx.renameItem(I(), name.value.trim()));
    const sw = icEl('div', 'arr-swatches ce-swatches');
    [null, ...ctx.colors].forEach((col) => {
      const b = icBtn(col ? '' : 'TRACK', 'arr-swatch' + (col ? '' : ' arr-swatch-track') + ((c.color || null) === col ? ' is-active' : ''), async () => {
        await ctx.colourItems([I()], col);
        tabs.refresh();
        draw();
      }, col ? 'Colour ' + col : 'Colour of the track');
      if (col) b.style.background = col;
      sw.appendChild(b);
    });
    const sl = (label, key, min, max, step, value, fmt, name2, apply) =>
      icSlider({
        label,
        key,
        min,
        max,
        step,
        value,
        fmt,
        onInput: (v) => {
          apply(I().clip, v, false);
          draw();
        },
        onChange: (v) => edit(name2, (it2, c2) => apply(c2, v, true)),
      });
    body.append(
      name,
      sw,
      row(
        icToggle('LOOP', 'ce-loop', it.looped, (v) => act('Clip loop', () => ctx.trim(I(), I().start, I().length, I().offset, v)).then(done), 'Loop the clip'),
        icToggle('REVERSE', 'ce-reverse', c.reverse, (v) => edit('Reverse', (it2, c2) => ((c2.reverse = v), setF(6, v ? 1 : 0))), 'Play the clip backwards'),
        icToggle('MUTE', 'ce-mute', c.mute, (v) => ctx.muteItems([I()], v).then(draw), 'Mute the clip'),
        icBtn('NORMALISE', 'ce-normalise', () =>
          edit('Normalise', async (it2, c2) => {
            const g = (await call('session_audio_normalize', [it2.ecl])).value;
            if (!(g > 0)) return say('The region is silent.');
            c2.gain = g;
            tabs.refresh();
          }), 'Bring the loudest point of the region to full level')
      ),
      sl('GAIN', 'gain', -36, 18, 0.5, 20 * Math.log10(Math.max(1e-4, c.gain ?? 1)), icFmt.db, 'Clip gain', (c2, v) => ((c2.gain = Math.pow(10, v / 20)), setF(3, c2.gain))),
      sl('PAN', 'pan', -1, 1, 0.01, c.pan || 0, icFmt.pan, 'Clip pan', (c2, v) => ((c2.pan = v), extF(0, v))),
      sl('TRANSPOSE', 'transpose', -48, 48, 1, c.transpose || 0, icFmt.st, 'Clip transpose', (c2, v) => ((c2.transpose = v), setF(7, v))),
      sl('DETUNE', 'detune', -100, 100, 1, c.detune || 0, icFmt.ct, 'Clip detune', (c2, v) => ((c2.detune = v), setF(8, v))),
      sl('FADE IN', 'fadeIn', 0, 10, 0.01, c.fadeIn || 0, icFmt.time, 'Fade in', (c2, v) => ((c2.fadeIn = v), setF(4, v))),
      sl('IN CURVE', 'fadeInCurve', -1, 1, 0.01, c.fadeInCurve || 0, icFmt.num, 'Fade in curve', (c2, v) => ((c2.fadeInCurve = v), extF(1, v))),
      sl('FADE OUT', 'fadeOut', 0, 10, 0.01, c.fadeOut || 0, icFmt.time, 'Fade out', (c2, v) => ((c2.fadeOut = v), setF(5, v))),
      sl('OUT CURVE', 'fadeOutCurve', -1, 1, 0.01, c.fadeOutCurve || 0, icFmt.num, 'Fade out curve', (c2, v) => ((c2.fadeOutCurve = v), extF(2, v)))
    );
  }
  function editTab(body) {
    const b = (label, cls, fn, aria) => icBtn(label, 'ce-op ' + cls, fn, aria);
    body.append(
      row(
        b('CUT', 'ce-cut', ops.cut, 'Cut the selection'),
        b('COPY', 'ce-copy', ops.copy, 'Copy the selection'),
        b('PASTE', 'ce-paste', ops.paste, 'Paste at the cursor'),
        b('DELETE', 'ce-delete', ops.del, 'Delete the selection and close the gap'),
        b('SILENCE', 'ce-silence', ops.silence, 'Silence the selection'),
        b('SPLIT', 'ce-split', ops.split, 'Split at the cursor or the selection edges'),
        b('DUPLICATE', 'ce-dup', ops.dup, 'Repeat the selection after itself'),
        b('CONSOLIDATE', 'ce-consolidate', ops.consolidate, 'Render the selection or the clip into one new clip'),
        b('CROP', 'ce-crop', ops.crop, 'Keep only the selection')
      )
    );
  }
  function envTab(body) {
    const c = C();
    const note = icEl('div', 'ce-note', `${(c.env || []).length / 2} breakpoints. Pick the ENVELOPE tool: tap the waveform to add one, drag to move, hold to delete.`);
    body.append(
      note,
      row(
        icBtn('ENVELOPE TOOL', 'ce-env-tool', () => setTool(2), 'Edit the volume envelope on the waveform'),
        icBtn('CLEAR ENVELOPE', 'ce-env-clear', () => {
          I().clip.env = [];
          commitEnv().then(() => tabs.refresh());
        }, 'Remove every breakpoint')
      )
    );
  }
  function warpTab(body) {
    const it = I();
    if (warpPanel && warpPanel.destroy) warpPanel.destroy();
    const host = icEl('div', 'ce-warp');
    body.appendChild(host);
    warpPanel = mountWarpPanel(host, { call, target: { kind: 'clip', clip: it.ecl }, model: it.clip, onChange: () => syncWarp() });
  }
  const tabs = icTabs(
    [
      { id: 'clip', label: 'CLIP', render: clipTab },
      { id: 'edit', label: 'EDIT', render: editTab },
      { id: 'env', label: 'ENVELOPE', render: envTab },
      { id: 'warp', label: 'WARP', render: warpTab },
    ],
    'clip',
    'ce-tabs'
  );
  root.appendChild(tabs);

  // ---------- life cycle ----------
  const onHist = () => {
    if (closed) return;
    if (!I()) return sheet.close();
    syncMarkers().then(() => {
      tabs.refresh();
      draw();
    });
  };
  async function syncMarkers() {
    const it = I();
    if (!it) return;
    markers = it.clip.warp ? await loadWarpMarkers(call, { kind: 'clip', clip: it.ecl }).catch(() => []) : [];
    if (it.clip.warp && !(it.clip.beatEnd > it.clip.beatStart)) {
      it.clip.beatStart = (await call('session_audio_clip_get', [it.ecl, 15])).value;
      it.clip.beatEnd = (await call('session_audio_clip_get', [it.ecl, 16])).value;
    }
  }
  let raf = 0;
  const tick = () => {
    raf = 0;
    if (closed) return;
    if (ctx.isPlaying()) draw();
    raf = requestAnimationFrame(tick);
  };
  window.addEventListener('arrange-history', onHist);
  const onEditorClose = () => {
    closed = true;
    cancelAnimationFrame(raf);
    window.removeEventListener('arrange-history', onHist);
    if (warpPanel && warpPanel.destroy) warpPanel.destroy();
    ctx.draw();
  };
  // With ctx.host the editor lives inside that element (the CLIP tab) instead of a sheet.
  const sheet = ctx.host
    ? (() => {
        ctx.host.appendChild(root);
        return {
          close: () => {
            if (closed) return;
            root.remove();
            onEditorClose();
            if (ctx.onHostClose) ctx.onHostClose();
          },
        };
      })()
    : openSheet({ title: 'AUDIO CLIP', content: root, onClose: onEditorClose });
  ctx.lib
    .loadSample(I().clip.ref)
    .then((s) => {
      pcm = s.chans[0];
      rate = s.rate;
      frames = Math.max(1, pcm.length);
      I().clip.rate = rate;
      return syncMarkers();
    })
    .catch(() => say('That sample could not be loaded.'))
    .then(() => {
      const [r0, r1] = region();
      const pad = (r1 - r0) * 0.05;
      V.a = Math.max(0, (r0 - pad) / frames);
      V.b = Math.min(1, (r1 + pad) / frames);
      if (!(V.b > V.a)) [V.a, V.b] = [0, 1];
      draw();
    });
  requestAnimationFrame(() => {
    setTool(0);
    tick();
  });
  return { close: () => sheet.close(), draw, setTool, ops, state: U, view: V };
}
