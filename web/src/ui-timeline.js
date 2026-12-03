import { encodeWav } from './audio-engine.js';

// Multitrack arranger: clips from takes on a bar ruler, overdub recording, mixdown.
export function mountTimeline(parent, engine) {
  const TL_ROW = 54;
  const TL_RULER = 20;
  const TL_COLORS = ['#75c240', '#2ba6e1', '#e0a030', '#b96be0', '#e0607a', '#40c2b0', '#c8c240', '#8b9cf3'];
  const st = {
    tracks: [],
    playhead: 0,
    playing: false,
    recording: false,
    loop: false,
    loopBars: 4,
    snap: true,
    click: false,
    zoom: 40,
    scroll: 0,
    sel: null,
    armed: 0,
  };
  let clipSeq = 0;
  let nodes = null;
  let rafId = 0;
  let recStart = 0;
  const peaksOf = new WeakMap();

  const root = document.createElement('div');
  root.className = 'tl-root';
  root.innerHTML = '<div class="s2-panel-head"><span class="s2-panel-title">MULTITRACK TIMELINE</span></div>';
  const bar = document.createElement('div');
  bar.className = 's2-clip-edit tl-bar';
  const mkBtn = (label, cls, title) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 's2-toggle ' + cls;
    b.textContent = label;
    if (title) b.title = title;
    bar.appendChild(b);
    return b;
  };
  const rtzBtn = mkBtn('⏮', 'tl-rtz', 'Back to start');
  const playBtn = mkBtn('▶ PLAY', 'tl-play is-cyan');
  const recBtn = mkBtn('● REC TRACK', 'tl-rec', 'Record the synth onto the armed track while the timeline plays');
  const timeLbl = document.createElement('span');
  timeLbl.className = 's2-step-val tl-time';
  bar.appendChild(timeLbl);
  const loopBtn = mkBtn('LOOP', 'tl-loop is-cyan');
  const loopSel = document.createElement('select');
  loopSel.className = 's2-select tl-loop-len';
  loopSel.setAttribute('aria-label', 'Loop length');
  [1, 2, 4, 8, 16].forEach((n) => {
    const o = document.createElement('option');
    o.value = String(n);
    o.textContent = `${n} bar${n > 1 ? 's' : ''}`;
    if (n === 4) o.selected = true;
    loopSel.appendChild(o);
  });
  bar.appendChild(loopSel);
  const snapBtn = mkBtn('SNAP', 'tl-snap is-cyan is-active');
  const clickBtn = mkBtn('CLICK', 'tl-click is-cyan', 'Metronome');
  const zoomOut = mkBtn('−', 'tl-zoom-out', 'Zoom out');
  const zoomIn = mkBtn('+', 'tl-zoom-in', 'Zoom in');
  root.appendChild(bar);

  const editBar = document.createElement('div');
  editBar.className = 's2-clip-edit tl-bar';
  const mkEdit = (label, cls, title) => {
    const b = mkBtn(label, cls, title);
    editBar.appendChild(b);
    return b;
  };
  const addTrackBtn = mkEdit('+ TRACK', 'tl-add-track');
  const splitBtn = mkEdit('SPLIT', 'tl-split', 'Split the selected clip at the playhead');
  const dupBtn = mkEdit('DUPLICATE', 'tl-dup');
  const delBtn = mkEdit('DELETE', 'tl-del');
  const mixBtn = mkEdit('MIXDOWN → WAV', 'tl-mixdown is-cyan');
  root.appendChild(editBar);

  const body = document.createElement('div');
  body.className = 'tl-body';
  const heads = document.createElement('div');
  heads.className = 'tl-heads';
  const canvas = document.createElement('canvas');
  canvas.className = 'tl-canvas';
  canvas.style.touchAction = 'none';
  body.appendChild(heads);
  body.appendChild(canvas);
  root.appendChild(body);
  const status = document.createElement('div');
  status.className = 's2-import-status tl-status';
  status.textContent = 'Send a take here with → TIMELINE, or arm a track and press REC TRACK.';
  root.appendChild(status);
  parent.appendChild(root);

  const bpm = () => Math.max(40, Math.min(240, engine.getParam(1) || 120));
  const beatSec = () => 60 / bpm();
  const barSec = () => 240 / bpm();
  const snapT = (t) => {
    if (!st.snap) return Math.max(0, t);
    const g = beatSec() / 4;
    return Math.max(0, Math.round(t / g) * g);
  };
  const contentEnd = () => {
    let end = 0;
    st.tracks.forEach((tr) => tr.clips.forEach((c) => (end = Math.max(end, c.start + c.dur))));
    return end;
  };
  const anySolo = () => st.tracks.some((t) => t.solo);
  const trackGain = (t) => (anySolo() ? (t.solo ? t.vol : 0) : t.mute ? 0 : t.vol);

  function peaks(audio) {
    let p = peaksOf.get(audio);
    if (!p) {
      const n = Math.ceil(audio.l.length / 256);
      p = new Float32Array(n);
      for (let i = 0; i < n; i++) {
        let pk = 0;
        const end = Math.min(audio.l.length, (i + 1) * 256);
        for (let j = i * 256; j < end; j += 8) pk = Math.max(pk, Math.abs(audio.l[j]));
        p[i] = pk;
      }
      peaksOf.set(audio, p);
    }
    return p;
  }

  function addTrack() {
    if (st.tracks.length >= 8) return null;
    const tr = { name: `Track ${st.tracks.length + 1}`, vol: 0.9, mute: false, solo: false, clips: [], gainNode: null };
    st.tracks.push(tr);
    renderHeads();
    draw();
    return tr;
  }

  function renderHeads() {
    heads.innerHTML = '';
    const spacer = document.createElement('div');
    spacer.style.height = TL_RULER + 'px';
    heads.appendChild(spacer);
    st.tracks.forEach((tr, i) => {
      const row = document.createElement('div');
      row.className = 'tl-track' + (st.armed === i ? ' is-armed' : '');
      row.style.height = TL_ROW + 'px';
      const name = document.createElement('input');
      name.type = 'text';
      name.className = 's2-num-input tl-track-name';
      name.value = tr.name;
      name.setAttribute('aria-label', `Track ${i + 1} name`);
      name.addEventListener('change', () => (tr.name = name.value));
      const btns = document.createElement('div');
      btns.className = 'tl-track-btns';
      const tb = (label, cls, on, fn) => {
        const b = document.createElement('button');
        b.type = 'button';
        b.className = 's2-step-btn ' + cls + (on ? ' is-active' : '');
        b.textContent = label;
        b.addEventListener('click', fn);
        btns.appendChild(b);
      };
      tb('R', 'tl-arm', st.armed === i, () => {
        st.armed = i;
        renderHeads();
      });
      tb('M', 'tl-mute', tr.mute, () => {
        tr.mute = !tr.mute;
        applyGains();
        renderHeads();
        draw();
      });
      tb('S', 'tl-solo', tr.solo, () => {
        tr.solo = !tr.solo;
        applyGains();
        renderHeads();
        draw();
      });
      const vol = document.createElement('input');
      vol.type = 'range';
      vol.min = '0';
      vol.max = '1.5';
      vol.step = '0.01';
      vol.value = String(tr.vol);
      vol.className = 'tl-vol';
      vol.setAttribute('aria-label', `Track ${i + 1} volume`);
      vol.addEventListener('input', () => {
        tr.vol = Number(vol.value);
        applyGains();
      });
      row.appendChild(name);
      row.appendChild(btns);
      row.appendChild(vol);
      heads.appendChild(row);
    });
    canvas.style.height = TL_RULER + st.tracks.length * TL_ROW + 'px';
  }

  function applyGains() {
    if (!nodes) return;
    st.tracks.forEach((tr) => {
      if (tr.gainNode) tr.gainNode.gain.value = trackGain(tr);
    });
  }

  function addClip(name, audio, trackIdx, start) {
    if (!audio || !audio.l || audio.l.length === 0) return null;
    let ti = Number.isInteger(trackIdx) ? trackIdx : st.armed;
    if (!st.tracks[ti]) ti = 0;
    const dur = audio.l.length / audio.sampleRate;
    const at = start === undefined ? snapT(st.playhead) : Math.max(0, start);
    const clip = { id: ++clipSeq, name: name || 'Clip', audio, off: 0, dur, start: at, color: TL_COLORS[ti % TL_COLORS.length] };
    st.tracks[ti].clips.push(clip);
    st.sel = clip;
    status.textContent = `${clip.name} placed on ${st.tracks[ti].name} at ${fmt(at)}.`;
    if (st.playing) restart();
    draw();
    return clip;
  }

  const fmt = (sec) => {
    const b = sec / beatSec();
    return `${Math.floor(b / 4) + 1}.${(Math.floor(b) % 4) + 1}  ${Math.floor(sec / 60)}:${(sec % 60).toFixed(1).padStart(4, '0')}`;
  };

  function stopNodes() {
    if (!nodes) return;
    nodes.sources.forEach((s) => {
      try {
        s.stop();
      } catch (_) {}
    });
    try {
      nodes.master.disconnect();
    } catch (_) {}
    st.tracks.forEach((tr) => (tr.gainNode = null));
    nodes = null;
  }

  function startNodes() {
    const ctx = engine.getAudioContext();
    if (!ctx) return false;
    stopNodes();
    const master = ctx.createGain();
    master.connect(ctx.destination);
    const t0 = ctx.currentTime + 0.05;
    const p0 = st.playhead;
    const sources = [];
    st.tracks.forEach((tr) => {
      const g = ctx.createGain();
      g.gain.value = trackGain(tr);
      g.connect(master);
      tr.gainNode = g;
      tr.clips.forEach((c) => {
        if (c.start + c.dur <= p0) return;
        if (!c.audio.buffer || c.audio.buffer.sampleRate !== c.audio.sampleRate) {
          const buf = ctx.createBuffer(2, c.audio.l.length, c.audio.sampleRate);
          buf.getChannelData(0).set(c.audio.l);
          buf.getChannelData(1).set(c.audio.r);
          c.audio.buffer = buf;
        }
        const src = ctx.createBufferSource();
        src.buffer = c.audio.buffer;
        src.connect(g);
        const into = Math.max(0, p0 - c.start);
        src.start(t0 + Math.max(0, c.start - p0), c.off + into, c.dur - into);
        sources.push(src);
      });
    });
    nodes = { ctx, master, sources, t0, p0, nextBeat: Math.ceil(p0 / beatSec() - 1e-6) };
    return true;
  }

  function scheduleClicks() {
    if (!nodes || !st.click) return;
    const { ctx, t0, p0 } = nodes;
    const bs = beatSec();
    const horizon = ctx.currentTime + 0.2;
    for (;;) {
      const when = t0 + (nodes.nextBeat * bs - p0);
      if (when > horizon) break;
      if (when >= ctx.currentTime) {
        const osc = ctx.createOscillator();
        const g = ctx.createGain();
        osc.frequency.value = nodes.nextBeat % 4 === 0 ? 1500 : 1000;
        g.gain.setValueAtTime(0.25, when);
        g.gain.exponentialRampToValueAtTime(0.001, when + 0.04);
        osc.connect(g);
        g.connect(ctx.destination);
        osc.start(when);
        osc.stop(when + 0.05);
      }
      nodes.nextBeat++;
    }
  }

  async function play() {
    if (st.playing) return;
    await engine.ensureRunning();
    if (!startNodes()) {
      status.textContent = 'Audio is not running yet.';
      return;
    }
    st.playing = true;
    playBtn.textContent = '■ STOP';
    playBtn.classList.add('is-active');
    cancelAnimationFrame(rafId);
    rafId = requestAnimationFrame(tick);
  }

  function stop() {
    if (st.recording) finishRecording();
    stopNodes();
    st.playing = false;
    playBtn.textContent = '▶ PLAY';
    playBtn.classList.remove('is-active');
    cancelAnimationFrame(rafId);
    draw();
  }

  function restart() {
    if (st.playing) startNodes();
  }

  function tick() {
    if (!st.playing || !nodes) return;
    st.playhead = nodes.p0 + Math.max(0, nodes.ctx.currentTime - nodes.t0);
    const loopEnd = st.loopBars * barSec();
    if (st.loop && !st.recording && st.playhead >= loopEnd) {
      st.playhead = 0;
      startNodes();
    } else if (!st.loop && !st.recording && st.playhead > contentEnd() + 0.25) {
      stop();
      return;
    }
    scheduleClicks();
    const viewSec = canvas.clientWidth / st.zoom;
    if (st.playhead > st.scroll + viewSec * 0.9 || st.playhead < st.scroll) st.scroll = Math.max(0, st.playhead - viewSec * 0.1);
    draw();
    rafId = requestAnimationFrame(tick);
  }

  function finishRecording() {
    st.recording = false;
    recBtn.classList.remove('is-active');
    recBtn.textContent = '● REC TRACK';
    const audio = engine.stopRecording();
    if (audio && audio.l.length > 0) {
      const tr = st.tracks[st.armed] || st.tracks[0];
      addClip(`Rec ${clipSeq + 1}`, audio, st.tracks.indexOf(tr), recStart);
    } else {
      status.textContent = 'Nothing was recorded.';
    }
  }

  recBtn.addEventListener('click', async () => {
    if (st.recording) {
      stop();
      return;
    }
    if (engine.isRecording()) {
      status.textContent = 'A recording is already running on the REC bar above.';
      return;
    }
    try {
      await engine.startRecording();
    } catch (err) {
      status.textContent = 'Could not record: ' + (err && err.message ? err.message : err);
      return;
    }
    st.recording = true;
    recStart = st.playhead;
    recBtn.classList.add('is-active');
    recBtn.textContent = '■ STOP REC';
    status.textContent = `Recording onto ${(st.tracks[st.armed] || st.tracks[0]).name}…`;
    if (st.playing) stopNodes();
    st.playing = false;
    play();
  });

  playBtn.addEventListener('click', () => (st.playing ? stop() : play()));
  rtzBtn.addEventListener('click', () => {
    st.playhead = 0;
    st.scroll = 0;
    restart();
    draw();
  });
  const flag = (btn, prop) =>
    btn.addEventListener('click', () => {
      st[prop] = !st[prop];
      btn.classList.toggle('is-active', st[prop]);
      draw();
    });
  flag(loopBtn, 'loop');
  flag(snapBtn, 'snap');
  flag(clickBtn, 'click');
  loopSel.addEventListener('change', () => {
    st.loopBars = Number(loopSel.value);
    draw();
  });
  zoomIn.addEventListener('click', () => {
    st.zoom = Math.min(320, st.zoom * 1.5);
    draw();
  });
  zoomOut.addEventListener('click', () => {
    st.zoom = Math.max(6, st.zoom / 1.5);
    draw();
  });
  addTrackBtn.addEventListener('click', () => {
    if (!addTrack()) status.textContent = 'Eight tracks is the limit.';
  });

  const trackOf = (clip) => st.tracks.find((t) => t.clips.includes(clip));
  splitBtn.addEventListener('click', () => {
    const c = st.sel;
    const tr = c && trackOf(c);
    const at = st.playhead - (c ? c.start : 0);
    if (!tr || at <= 0.01 || at >= c.dur - 0.01) {
      status.textContent = 'Select a clip and put the playhead inside it to split.';
      return;
    }
    const right = { ...c, id: ++clipSeq, start: c.start + at, off: c.off + at, dur: c.dur - at };
    c.dur = at;
    tr.clips.push(right);
    st.sel = right;
    restart();
    draw();
  });
  dupBtn.addEventListener('click', () => {
    const c = st.sel;
    const tr = c && trackOf(c);
    if (!tr) return;
    const copy = { ...c, id: ++clipSeq, start: c.start + c.dur };
    tr.clips.push(copy);
    st.sel = copy;
    restart();
    draw();
  });
  delBtn.addEventListener('click', () => {
    const c = st.sel;
    const tr = c && trackOf(c);
    if (!tr) return;
    tr.clips.splice(tr.clips.indexOf(c), 1);
    st.sel = null;
    restart();
    draw();
  });

  function mixdown() {
    const end = contentEnd();
    if (end <= 0) return null;
    const ctx = engine.getAudioContext();
    let sr = ctx ? ctx.sampleRate : 0;
    if (!sr) st.tracks.forEach((t) => t.clips.forEach((c) => (sr = sr || c.audio.sampleRate)));
    const n = Math.ceil(end * sr);
    const l = new Float32Array(n);
    const r = new Float32Array(n);
    st.tracks.forEach((tr) => {
      const g = trackGain(tr);
      if (g <= 0) return;
      tr.clips.forEach((c) => {
        const ratio = c.audio.sampleRate / sr;
        const o0 = Math.round(c.start * sr);
        const len = Math.min(n - o0, Math.floor(c.dur * sr));
        const src0 = c.off * c.audio.sampleRate;
        const max = c.audio.l.length - 1;
        for (let i = 0; i < len; i++) {
          const pos = src0 + i * ratio;
          const i0 = Math.min(max, pos | 0);
          const i1 = Math.min(max, i0 + 1);
          const f = pos - i0;
          l[o0 + i] += (c.audio.l[i0] * (1 - f) + c.audio.l[i1] * f) * g;
          r[o0 + i] += (c.audio.r[i0] * (1 - f) + c.audio.r[i1] * f) * g;
        }
      });
    });
    return { l, r, sampleRate: sr };
  }

  mixBtn.addEventListener('click', () => {
    const mix = mixdown();
    if (!mix) {
      status.textContent = 'The timeline is empty.';
      return;
    }
    const a = document.createElement('a');
    a.href = URL.createObjectURL(encodeWav(mix.l, mix.r, mix.sampleRate));
    a.download = 'mixdown.wav';
    document.body.appendChild(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(a.href), 4000);
    status.textContent = `Mixdown exported (${fmt(mix.l.length / mix.sampleRate)}).`;
  });

  function draw() {
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    const wCss = canvas.clientWidth || 300;
    const hCss = TL_RULER + st.tracks.length * TL_ROW;
    if (canvas.width !== Math.round(wCss * dpr) || canvas.height !== Math.round(hCss * dpr)) {
      canvas.width = Math.round(wCss * dpr);
      canvas.height = Math.round(hCss * dpr);
    }
    const c = canvas.getContext('2d');
    if (!c) return;
    c.setTransform(dpr, 0, 0, dpr, 0, 0);
    c.fillStyle = '#141a20';
    c.fillRect(0, 0, wCss, hCss);
    const X = (t) => (t - st.scroll) * st.zoom;
    const bs = beatSec();
    const tEnd = st.scroll + wCss / st.zoom;

    if (st.loop) {
      c.fillStyle = 'rgba(43, 166, 225, 0.10)';
      c.fillRect(X(0), 0, st.loopBars * 4 * bs * st.zoom, hCss);
    }
    c.font = '9px sans-serif';
    for (let b = Math.floor(st.scroll / bs); b * bs < tEnd; b++) {
      const x = Math.round(X(b * bs)) + 0.5;
      const isBar = b % 4 === 0;
      if (!isBar && bs * st.zoom < 10) continue;
      c.strokeStyle = isBar ? 'rgba(139, 202, 243, 0.28)' : 'rgba(139, 202, 243, 0.08)';
      c.beginPath();
      c.moveTo(x, isBar ? 0 : TL_RULER);
      c.lineTo(x, hCss);
      c.stroke();
      if (isBar && (bs * 4 * st.zoom > 26 || (b / 4) % 4 === 0)) {
        c.fillStyle = 'rgba(238, 253, 255, 0.7)';
        c.fillText(String(b / 4 + 1), x + 3, 12);
      }
    }
    st.tracks.forEach((tr, i) => {
      const y = TL_RULER + i * TL_ROW;
      c.strokeStyle = 'rgba(0, 0, 0, 0.5)';
      c.beginPath();
      c.moveTo(0, y + 0.5);
      c.lineTo(wCss, y + 0.5);
      c.stroke();
      const dim = trackGain(tr) <= 0;
      tr.clips.forEach((cl) => {
        const x0 = X(cl.start);
        const x1 = X(cl.start + cl.dur);
        if (x1 < 0 || x0 > wCss) return;
        c.globalAlpha = dim ? 0.35 : 1;
        c.fillStyle = cl.color + '33';
        c.fillRect(x0, y + 3, x1 - x0, TL_ROW - 6);
        c.strokeStyle = cl.color;
        const pk = peaks(cl.audio);
        const perSec = cl.audio.sampleRate / 256;
        const mid = y + TL_ROW / 2;
        c.beginPath();
        for (let x = Math.max(0, Math.floor(x0)); x < Math.min(wCss, x1); x++) {
          const t = cl.off + (x - x0) / st.zoom;
          const v = pk[Math.min(pk.length - 1, Math.floor(t * perSec))] || 0;
          c.moveTo(x + 0.5, mid - v * (TL_ROW / 2 - 6));
          c.lineTo(x + 0.5, mid + v * (TL_ROW / 2 - 6) + 1);
        }
        c.stroke();
        c.lineWidth = st.sel === cl ? 2 : 1;
        c.strokeStyle = st.sel === cl ? '#eefdff' : cl.color;
        c.strokeRect(x0 + 0.5, y + 3.5, Math.max(1, x1 - x0 - 1), TL_ROW - 7);
        c.lineWidth = 1;
        c.fillStyle = '#eefdff';
        c.save();
        c.beginPath();
        c.rect(x0, y, x1 - x0, TL_ROW);
        c.clip();
        c.fillText(cl.name, Math.max(x0, 0) + 4, y + 14);
        c.restore();
        c.globalAlpha = 1;
      });
    });
    const xp = X(st.playhead);
    c.strokeStyle = st.recording ? '#ff5050' : '#eefdff';
    c.beginPath();
    c.moveTo(xp + 0.5, 0);
    c.lineTo(xp + 0.5, hCss);
    c.stroke();
    timeLbl.textContent = fmt(st.playhead);
  }

  let drag = null;
  const posOf = (e) => {
    const r = canvas.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  };
  canvas.addEventListener('pointerdown', (e) => {
    const { x, y } = posOf(e);
    const t = st.scroll + x / st.zoom;
    try {
      canvas.setPointerCapture(e.pointerId);
    } catch (_) {}
    if (y < TL_RULER) {
      drag = { kind: 'seek' };
      st.playhead = snapT(t);
      restart();
    } else {
      const ti = Math.floor((y - TL_RULER) / TL_ROW);
      const tr = st.tracks[ti];
      let hit = null;
      if (tr) for (let i = tr.clips.length - 1; i >= 0 && !hit; i--) if (t >= tr.clips[i].start && t <= tr.clips[i].start + tr.clips[i].dur) hit = tr.clips[i];
      st.sel = hit;
      drag = hit ? { kind: 'clip', clip: hit, grab: t - hit.start, moved: false } : { kind: 'pan', x0: x, s0: st.scroll };
    }
    draw();
  });
  canvas.addEventListener('pointermove', (e) => {
    if (!drag) return;
    const { x, y } = posOf(e);
    const t = st.scroll + x / st.zoom;
    if (drag.kind === 'seek') {
      st.playhead = snapT(t);
    } else if (drag.kind === 'pan') {
      st.scroll = Math.max(0, drag.s0 - (x - drag.x0) / st.zoom);
    } else {
      const ns = snapT(t - drag.grab);
      const ti = Math.max(0, Math.min(st.tracks.length - 1, Math.floor((y - TL_RULER) / TL_ROW)));
      const from = trackOf(drag.clip);
      if (ns !== drag.clip.start || st.tracks[ti] !== from) {
        drag.moved = true;
        drag.clip.start = ns;
        if (st.tracks[ti] !== from) {
          from.clips.splice(from.clips.indexOf(drag.clip), 1);
          st.tracks[ti].clips.push(drag.clip);
          drag.clip.color = TL_COLORS[ti % TL_COLORS.length];
        }
      }
    }
    draw();
  });
  const endDrag = () => {
    if (drag && (drag.kind === 'seek' || drag.moved)) restart();
    drag = null;
  };
  canvas.addEventListener('pointerup', endDrag);
  canvas.addEventListener('pointercancel', endDrag);
  window.addEventListener('resize', draw);

  for (let i = 0; i < 4; i++) addTrack();
  draw();

  return { addClip, addTrack, mixdown, play, stop, draw, state: st };
}
