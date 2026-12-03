// Warp panel: tempo following for audio clips, the SAMPLER, DRUM KIT pad layers and the library
// preview. All stretching runs in the engine; this module only sends settings and draws markers.
import { icEl, icBtn, icToggle, icSeg, icSelect, icSlider, icFmt } from './ui-inst-common.js';

export const WARP_MODES = ['RE-PITCH', 'BEATS', 'TONES', 'TEXTURE', 'COMPLEX', 'PRO'];
export const WARP_MODE_HINTS = [
  'Speed and pitch change together, like tape.',
  'Slices at transients or a grid; each slice keeps its pitch. Drums and grooves.',
  'Grains locked to the waveform. Monophonic voices, bass and leads.',
  'Grains with random offsets. Pads, noise and textures.',
  'Phase vocoder with transient lock. Full mixes.',
  'As COMPLEX with formant preservation for transposed voices.',
];
const PRESERVE = [['TRANSIENTS', 0], ['1/4', 1], ['1/8', 0.5], ['1/16', 0.25], ['1/32', 0.125]];
const F = { on: 0, mode: 1, transpose: 2, detune: 3, preserve: 4, loop: 5, env: 6, grain: 7, flux: 8, formants: 9, envRes: 10, quality: 11, origBpm: 12, markers: 13, transients: 14, beats: 15, progress: 16, latency: 17 };
const C = { auto: 0, double: 1, halve: 2, beats: 3, bars: 4, fromHere: 5, fromHereStraight: 6, fromHereTempo: 7, quantise: 8, reset: 9, transients: 10 };
const OPT_KEYS = ['mode', 'transpose', 'detune', 'preserve', 'loop', 'env', 'grain', 'flux', 'formants', 'envRes', 'quality'];

export function warpTargetArgs(t) {
  switch (t && t.kind) {
    case 'clip':
      return [0, t.clip | 0, 0, 0];
    case 'sampler':
      return [1, t.track | 0, 0, 0];
    case 'pad':
      return [2, t.track | 0, t.note | 0, t.layer | 0];
    case 'preview':
      return [3, 0, 0, 0];
    case 'sample':
      return [4, t.sample | 0, 0, 0];
    default:
      return [0, -1, 0, 0];
  }
}

const num = (r) => (r && typeof r.value === 'number' ? r.value : NaN);

export async function warpGet(call, target, field) {
  return num(await call('session_warp_get', [...warpTargetArgs(target), field]));
}

export async function warpSet(call, target, field, value) {
  return num(await call('session_warp_set', [...warpTargetArgs(target), field, value])) === 1;
}

export async function loadWarpMarkers(call, target) {
  const r = await call('session_warp_markers', warpTargetArgs(target), { readPcm: 2 });
  const out = [];
  if (r && r.pcm) for (let i = 0; i + 1 < r.pcm.length; i += 2) out.push({ frame: r.pcm[i], beat: r.pcm[i + 1] });
  return out;
}

export async function loadWarpTransients(call, target) {
  const r = await call('session_warp_transients', warpTargetArgs(target), { readPcm: 1 });
  return r && r.pcm ? Array.from(r.pcm) : [];
}

export async function moveWarpMarker(call, target, index, frame, beat) {
  return num(await call('session_warp_marker_edit', [...warpTargetArgs(target), 0, index, frame, beat])) === 1;
}

export async function removeWarpMarker(call, target, index) {
  return num(await call('session_warp_marker_edit', [...warpTargetArgs(target), 1, index, 0, 0])) === 1;
}

// Runs a progressive command (auto-warp, warp from here) until the analysis has finished.
export async function warpCommand(call, target, cmd, arg = 0, onProgress) {
  for (let i = 0; i < 100000; i++) {
    const v = num(await call('session_warp_cmd', [...warpTargetArgs(target), cmd, arg]));
    if (!(v < 1) || !(cmd === C.auto || cmd === C.fromHere || cmd === C.fromHereStraight)) return v;
    if (onProgress) onProgress(v);
    await new Promise((r) => setTimeout(r, 0));
  }
  return 0;
}

export const autoWarp = (call, target, onProgress) => warpCommand(call, target, C.auto, 0, onProgress).then((v) => v === 1);

// Tempo and beat length of a pool sample (analysed in the engine on first use).
export async function analyseSample(call, sampleId, onProgress) {
  const t = { kind: 'sample', sample: sampleId };
  await warpCommand(call, t, C.auto, 0, onProgress);
  return { bpm: await warpGet(call, t, F.origBpm), beats: await warpGet(call, t, F.beats) };
}

// Settings (and for instruments the markers) as a plain object for the project model.
export async function readWarpOpts(call, target) {
  const o = {};
  const vals = await Promise.all(OPT_KEYS.map((k) => warpGet(call, target, F[k])));
  OPT_KEYS.forEach((k, i) => {
    if (Number.isFinite(vals[i])) o[k] = vals[i];
  });
  if (target.kind === 'pad' || target.kind === 'sampler') {
    o.on = (await warpGet(call, target, F.on)) >= 0.5 ? 1 : 0;
    o.markers = (await loadWarpMarkers(call, target)).flatMap((m) => [m.frame, m.beat]);
  }
  return o;
}

// Sends saved settings back to the engine (after a project load).
export async function applyWarpOpts(call, target, o) {
  if (!o) return;
  if (target.kind === 'pad' && o.on !== undefined) await warpSet(call, target, F.on, o.on);
  for (const k of OPT_KEYS) {
    if (o[k] === undefined) continue;
    if (target.kind === 'sampler' && (k === 'transpose' || k === 'detune')) continue;
    await warpSet(call, target, F[k], o[k]);
  }
  if ((target.kind === 'pad' || target.kind === 'sampler') && Array.isArray(o.markers) && o.markers.length >= 4) {
    const args = warpTargetArgs(target);
    await call('session_warp_markers_set', [...args, o.markers.length / 2], { pcm: new Float32Array(o.markers) });
  }
}

// Marker drawing for a waveform view: `view` = { x0, x1 (source frames at the left / right edge),
// width, height (CSS px) }. Markers come from loadWarpMarkers.
export function drawWarpMarkers(g, view, markers, opts = {}) {
  if (!g || !view || !markers) return;
  const span = Math.max(1e-9, view.x1 - view.x0);
  const color = opts.color || '#ffd34d';
  const sel = opts.selected == null ? -1 : opts.selected;
  g.save();
  g.font = '10px sans-serif';
  g.textBaseline = 'top';
  markers.forEach((m, i) => {
    const x = ((m.frame - view.x0) / span) * view.width;
    if (x < -2 || x > view.width + 2) return;
    g.fillStyle = i === sel ? '#ffffff' : color;
    g.fillRect(Math.round(x) - (i === sel ? 1 : 0), 0, i === sel ? 3 : 1, view.height);
    g.beginPath();
    g.moveTo(x - 6, 0);
    g.lineTo(x + 6, 0);
    g.lineTo(x, 9);
    g.closePath();
    g.fill();
    const b = m.beat;
    const label = opts.bpb ? `${Math.floor(b / opts.bpb) + 1}.${(Math.floor(b) % opts.bpb + opts.bpb) % opts.bpb + 1}` : (b + 1).toFixed(2);
    g.fillText(label, Math.min(view.width - 28, x + 4), 10);
  });
  if (opts.transients) {
    g.fillStyle = 'rgba(255,255,255,0.35)';
    opts.transients.forEach((f) => {
      const x = ((f - view.x0) / span) * view.width;
      if (x >= 0 && x <= view.width) g.fillRect(Math.round(x), view.height - 8, 1, 8);
    });
  }
  g.restore();
}

// Index of the marker under x (CSS px) within `slop` px, or -1.
export function hitWarpMarker(view, markers, xPx, slop = 20) {
  if (!view || !markers) return -1;
  const span = Math.max(1e-9, view.x1 - view.x0);
  let best = -1;
  let bd = slop;
  markers.forEach((m, i) => {
    const d = Math.abs(((m.frame - view.x0) / span) * view.width - xPx);
    if (d <= bd) {
      bd = d;
      best = i;
    }
  });
  return best;
}

// Source frame under x (CSS px).
export function warpFrameAt(view, xPx) {
  return view.x0 + (xPx / Math.max(1, view.width)) * (view.x1 - view.x0);
}

// Mounts the panel into `container`. opts: { call, target, model?, marker?() -> selected marker index,
// onChange?(state) }. `model` (the project's clip / sampler / layer object) receives `warpOpts`.
export function mountWarpPanel(container, opts) {
  const { call, target } = opts;
  const root = icEl('div', 'warp-panel');
  root.dataset.kind = target.kind;
  container.appendChild(root);
  let alive = true;
  const st = { on: 0, mode: 1, transpose: 0, detune: 0, preserve: 0.25, loop: 0, env: 100, grain: 40, flux: 0, formants: 100, envRes: 128, quality: 1, origBpm: 0, markers: 0, beats: 0, latency: 0 };
  const status = icEl('div', 'warp-status inst-hint');
  status.setAttribute('aria-live', 'polite');

  async function pull() {
    const keys = Object.keys(st);
    const vals = await Promise.all(keys.map((k) => warpGet(call, target, F[k])));
    keys.forEach((k, i) => {
      if (Number.isFinite(vals[i])) st[k] = vals[i];
    });
  }

  async function persist() {
    if (opts.model) opts.model.warpOpts = await readWarpOpts(call, target);
    if (opts.onChange) opts.onChange(st);
  }

  const set = async (k, v, redraw) => {
    st[k] = v;
    await warpSet(call, target, F[k], v);
    await persist();
    if (redraw) refresh();
  };

  const run = async (cmd, arg) => {
    status.textContent = 'Analysing…';
    const v = await warpCommand(call, target, cmd, arg, (p) => {
      if (alive) status.textContent = 'Analysing… ' + Math.round(p * 100) + ' %';
    });
    status.textContent = v > 0 ? '' : 'Not possible here.';
    await persist();
    refresh();
  };

  const row = (...els) => {
    const r = icEl('div', 'inst-row warp-row');
    r.append(...els);
    root.appendChild(r);
    return r;
  };
  const slider = (label, key, min, max, step, fmt) =>
    root.appendChild(
      icSlider({ label, key: 'warp-' + key, min, max, step, value: st[key], fmt, onInput: (v) => (st[key] = v), onChange: (v) => set(key, v) })
    );
  const fmtBpm = (v) => (v > 0 ? v.toFixed(2) + ' BPM' : '— BPM');
  const marker = () => (opts.marker ? opts.marker() | 0 : 0);

  function render() {
    root.textContent = '';
    const on = st.on >= 0.5;
    const bpm = icEl('span', 'inst-readout warp-orig', 'ORIGINAL ' + fmtBpm(st.origBpm));
    row(
      icToggle('WARP', 'warp-on', on, async (v) => {
        await set('on', v ? 1 : 0);
        await pull();
        refresh();
      }, 'Follow the song tempo'),
      bpm
    );
    root.appendChild(icEl('div', 'inst-hint warp-hint', on ? WARP_MODE_HINTS[st.mode | 0] || '' : 'Off: plays at its original tempo.'));
    if (!on) {
      row(icBtn('AUTO-WARP', 'warp-auto', () => run(C.auto), 'Find the tempo and beats and follow the song tempo'));
      root.appendChild(status);
      return;
    }
    row(icSeg(WARP_MODES, st.mode | 0, (v) => set('mode', v, true), 'warp-mode', 'Warp mode'));
    row(
      icBtn('AUTO', 'warp-auto', () => run(C.auto), 'Find the tempo and beats'),
      icBtn('×2', 'warp-double', () => run(C.double), 'Double the original tempo'),
      icBtn('÷2', 'warp-halve', () => run(C.halve), 'Halve the original tempo'),
      icBtn('RESET', 'warp-reset', () => run(C.reset), 'Straight at the song tempo')
    );
    const beatsIn = icEl('input', 'warp-beats-input');
    beatsIn.type = 'number';
    beatsIn.min = '0.25';
    beatsIn.step = '1';
    beatsIn.inputMode = 'decimal';
    beatsIn.value = String(Math.round((st.beats || 4) * 100) / 100);
    beatsIn.setAttribute('aria-label', 'Length to warp to');
    let unit = 0;
    row(
      beatsIn,
      icSeg(['BEATS', 'BARS'], 0, (v) => (unit = v), 'warp-unit', 'Beats or bars'),
      icBtn('SET', 'warp-set-len', () => {
        const n = Number(beatsIn.value);
        if (n > 0) run(unit ? C.bars : C.beats, n);
      }, 'Warp the whole region as this length')
    );
    row(
      icBtn('FROM HERE', 'warp-from-here', () => run(C.fromHere, marker()), 'Auto-warp after the selected marker'),
      icBtn('STRAIGHT', 'warp-from-straight', () => run(C.fromHereStraight, marker()), 'One tempo after the selected marker'),
      icBtn('AT SONG TEMPO', 'warp-from-tempo', () => run(C.fromHereTempo, marker()), 'Song tempo after the selected marker'),
      icBtn('QUANTISE', 'warp-quantise', () => run(C.quantise, 1), 'Snap markers to beats')
    );
    const m = st.mode | 0;
    if (m === 1) {
      row(icEl('span', 'inst-lbl', 'PRESERVE'), icSelect(PRESERVE, PRESERVE.some((p) => p[1] === st.preserve) ? st.preserve : 0.25, (v) => set('preserve', v), 'warp-preserve', 'Slice at'));
      row(icEl('span', 'inst-lbl', 'LOOP'), icSeg(['OFF', 'FORWARD', 'BACK-FORTH'], st.loop | 0, (v) => set('loop', v), 'warp-loop', 'Transient loop'));
      slider('ENVELOPE', 'env', 0, 100, 1, icFmt.int);
    }
    if (m === 2 || m === 3) slider('GRAIN', 'grain', 10, 200, 1, (v) => Math.round(v) + ' ms');
    if (m === 3) slider('FLUX', 'flux', 0, 100, 1, icFmt.int);
    if (m === 5) {
      slider('FORMANTS', 'formants', 0, 100, 1, icFmt.int);
      slider('ENVELOPE', 'envRes', 8, 256, 1, icFmt.int);
    }
    if (m !== 0) {
      slider('TRANSPOSE', 'transpose', -48, 48, 1, icFmt.st);
      slider('DETUNE', 'detune', -100, 100, 1, icFmt.ct);
    }
    if (m >= 2) row(icEl('span', 'inst-lbl', 'QUALITY'), icSeg(['LOW', 'NORMAL', 'HIGH'], st.quality | 0, (v) => set('quality', v), 'warp-quality', 'Quality and CPU'));
    root.appendChild(icEl('div', 'inst-hint warp-info', `${Math.round(st.markers)} markers · ${Math.round(st.beats * 100) / 100} beats`));
    root.appendChild(status);
  }

  async function refresh() {
    await pull();
    if (alive) render();
  }

  refresh();
  return {
    el: root,
    refresh,
    destroy() {
      alive = false;
      root.remove();
    },
  };
}
