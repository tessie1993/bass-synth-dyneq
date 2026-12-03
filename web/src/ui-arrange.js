// Arrangement page: track lanes, clips and transport drawn from and sent to the engine session.
import { openSheet } from './ui-shell.js';
import { openDawLibrarySheet, DAW_FACTORY_KITS } from './daw-library.js';
import { openSamplerSheet, SMP_PAD_DEFAULT, SMP_KEYED_DEFAULT } from './ui-sampler.js';
import { dawReadJson, dawWriteJson } from './daw-store.js';
import { DAW_PPQN, dawNotesPcm, dawPeaks, dawReadClipSlot, dawWriteClipSlot } from './daw-core.js';

const ARR_LANE = 96;
const ARR_RULER = 36;
const ARR_COLORS = ['#75c240', '#2ba6e1', '#e0a030', '#b96be0', '#e0607a', '#40c2b0', '#c8c240', '#8b9cf3'];
const ARR_SNAPS = [
  ['OFF', 0],
  ['1/16', 240],
  ['1/8', 480],
  ['BEAT', 960],
  ['BAR', 3840],
];
const ARR_KIND_ICON = { synth: '∿', sampler: '▦', audio: '≋' };
const ARR_CURRENT = 'project-current.json';
const ARR_INDEX = 'projects.json';

export function mountArrange(parent, engine, { lib, goTab } = {}) {
  const S = {
    zoom: 24,
    scrollX: 0,
    snap: 960,
    sel: null,
    armed: null,
    bpb: 4,
  };
  let P = blankProject();
  let restoring = false;

  function blankProject() {
    return {
      v: 1,
      id: '',
      name: 'Untitled',
      tracks: [{ eid: 0, kind: 'synth', name: 'Synth', color: ARR_COLORS[0], gain: 1, pan: 0, mute: false, solo: false }],
      items: [],
      loop: { on: false, start: 0, end: 4 * 3840 },
      metro: { on: false, bpb: 4 },
      nextId: 1,
    };
  }

  const call = (fn, args, opts) => engine.sessionCall(fn, args, opts);
  const bpm = () => Math.max(20, Math.min(999, engine.getParam(1) || 120));
  const ticksPerSec = () => (bpm() / 60) * DAW_PPQN;
  const trackOf = (eid) => P.tracks.find((t) => t.eid === eid);
  const rowOf = (eid) => P.tracks.findIndex((t) => t.eid === eid);
  const snapT = (t) => (S.snap ? Math.round(t / S.snap) * S.snap : Math.round(t));
  const compatible = (kind, track) => (kind === 'audio' ? track.kind === 'audio' : track.kind !== 'audio');

  // ---------- DOM ----------
  const root = document.createElement('div');
  root.className = 'arr-root';
  root.innerHTML = '<div class="s2-panel-head"><span class="s2-panel-title">ARRANGE</span><span class="arr-proj-name"></span></div>';
  const projName = root.querySelector('.arr-proj-name');
  const bar1 = document.createElement('div');
  bar1.className = 'arr-bar';
  const bar2 = document.createElement('div');
  bar2.className = 'arr-bar';
  const mkBtn = (host, label, cls, title, fn) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'arr-btn ' + cls;
    b.textContent = label;
    if (title) b.setAttribute('aria-label', title);
    b.addEventListener('click', fn);
    host.appendChild(b);
    return b;
  };
  const mkSel = (host, cls, label, opts, val, fn) => {
    const s = document.createElement('select');
    s.className = 'arr-select ' + cls;
    s.setAttribute('aria-label', label);
    opts.forEach(([t, v]) => {
      const o = document.createElement('option');
      o.value = String(v);
      o.textContent = t;
      if (v === val) o.selected = true;
      s.appendChild(o);
    });
    s.addEventListener('change', () => fn(Number(s.value)));
    host.appendChild(s);
    return s;
  };
  mkBtn(bar1, '⏮', 'arr-rtz', 'Back to start', () => seek(0));
  const playBtn = mkBtn(bar1, '▶', 'arr-play', 'Play or stop', () => togglePlay());
  const timeLbl = document.createElement('span');
  timeLbl.className = 'arr-time';
  bar1.appendChild(timeLbl);
  const loopBtn = mkBtn(bar1, 'LOOP', 'arr-loop', 'Loop region on or off', () => setLoop(!P.loop.on));
  const clickBtn = mkBtn(bar1, 'CLICK', 'arr-click', 'Metronome', () => setMetro(!P.metro.on));
  const bpbSel = mkSel(bar1, 'arr-bpb', 'Beats per bar', [2, 3, 4, 5, 6, 7].map((n) => [n + '/4', n]), 4, (v) => {
    P.metro.bpb = v;
    S.bpb = v;
    applyMetro();
    dirty();
    draw();
  });
  mkBtn(bar2, '+ TRACK', 'arr-add-track', 'Add a track', () => addTrackMenu());
  mkBtn(bar2, 'LIBRARY', 'arr-library', 'Open the library', () => openLibrary());
  mkSel(bar2, 'arr-snap', 'Snap', ARR_SNAPS, S.snap, (v) => (S.snap = v));
  mkBtn(bar2, '−', 'arr-zoom-out', 'Zoom out', () => zoomBy(1 / 1.5));
  mkBtn(bar2, '+', 'arr-zoom-in', 'Zoom in', () => zoomBy(1.5));
  const armBar = document.createElement('div');
  armBar.className = 'arr-armed';
  armBar.hidden = true;
  const armTxt = document.createElement('span');
  armBar.appendChild(armTxt);
  mkBtn(armBar, 'DONE', 'arr-disarm', 'Stop placing', () => arm(null));

  const main = document.createElement('div');
  main.className = 'arr-main';
  const rulerRow = document.createElement('div');
  rulerRow.className = 'arr-ruler-row';
  const corner = document.createElement('div');
  corner.className = 'arr-corner';
  const ruler = document.createElement('canvas');
  ruler.className = 'arr-ruler';
  ruler.style.touchAction = 'none';
  rulerRow.append(corner, ruler);
  const scroller = document.createElement('div');
  scroller.className = 'arr-scroll';
  const lanes = document.createElement('div');
  lanes.className = 'arr-lanes';
  const heads = document.createElement('div');
  heads.className = 'arr-heads';
  const canvas = document.createElement('canvas');
  canvas.className = 'arr-canvas';
  canvas.style.touchAction = 'none';
  lanes.append(heads, canvas);
  scroller.appendChild(lanes);
  main.append(rulerRow, scroller);
  const status = document.createElement('div');
  status.className = 'arr-status';
  root.append(bar1, bar2, armBar, main, status);
  parent.appendChild(root);
  const say = (t) => (status.textContent = t);

  // ---------- engine sync ----------
  let saveTimer = 0;
  function dirty() {
    if (restoring) return;
    clearTimeout(saveTimer);
    saveTimer = setTimeout(() => dawWriteJson(ARR_CURRENT, serialize()).catch(() => {}), 600);
  }

  let syncing = null;
  async function syncFromEngine() {
    const byPid = new Map(P.items.map((it) => [it.pid, it]));
    const seen = new Set();
    for (const t of P.tracks) {
      const r = await call('session_place_list', [t.eid], { readPcm: 7 });
      if (r.value < 0) return draw();
      const d = r.pcm;
      if (!d) continue;
      for (let i = 0; i < r.value; i++) {
        const it = byPid.get(d[i * 7]);
        if (!it) continue;
        seen.add(it);
        it.eid = t.eid;
        it.start = d[i * 7 + 3];
        it.length = d[i * 7 + 4];
        it.offset = d[i * 7 + 5];
        it.looped = d[i * 7 + 6] >= 0.5;
      }
    }
    P.items = P.items.filter((it) => seen.has(it) || it.pid < 0);
    if (S.sel && !P.items.includes(S.sel)) S.sel = null;
    draw();
  }
  function resync() {
    const p = (syncing || Promise.resolve()).then(syncFromEngine).catch(() => {});
    syncing = p;
    p.then(() => {
      if (syncing === p) syncing = null;
    });
    dirty();
    return p;
  }

  function applyStrip(t) {
    call('session_strip_set', [t.eid, 0, t.gain]);
    call('session_strip_set', [t.eid, 1, t.pan]);
    call('session_strip_set', [t.eid, 2, t.mute ? 1 : 0]);
    call('session_strip_set', [t.eid, 3, t.solo ? 1 : 0]);
  }

  async function applyPad(t, i) {
    const p = { ...SMP_PAD_DEFAULT, ...(t.sampler.pads[i] || {}) };
    const id = p.ref ? await lib.poolId(p.ref).catch(() => -1) : -1;
    const vals = [id, p.gain, p.pan, p.pitch, p.start, p.end, p.reverse ? 1 : 0, p.choke];
    vals.forEach((v, f) => call('session_sampler_pad_set', [t.eid, i, f, v]));
  }

  async function applyKeyed(t) {
    const k = { ...SMP_KEYED_DEFAULT, ...(t.sampler.keyed || {}) };
    const id = k.ref ? await lib.poolId(k.ref).catch(() => -1) : -1;
    const vals = [id, k.root, k.loop ? 1 : 0, k.loopStart, k.loopEnd, k.attack, k.decay, k.sustain, k.release, k.cutoff, k.reso, k.gain, k.pan, k.reverse ? 1 : 0];
    vals.forEach((v, f) => call('session_sampler_keyed_set', [t.eid, f, v]));
    call('session_sampler_mode', [t.eid, t.sampler.mode === 'keyed' ? 1 : 0]);
  }

  async function applyAudioClip(it) {
    const c = it.clip;
    const set = (f, v) => call('session_audio_clip_set', [it.ecl, f, v]);
    set(3, c.gain);
    set(4, c.fadeIn);
    set(5, c.fadeOut);
    set(6, c.reverse ? 1 : 0);
    set(7, c.transpose);
    set(11, c.mode);
    await set(10, c.warp ? 1 : 0);
    if (c.warp && c.markers && c.markers.length >= 4) {
      await call('session_audio_clip_set_markers', [it.ecl, c.markers.length / 2], { pcm: new Float32Array(c.markers) });
    }
  }

  async function readMarkers(it) {
    const r = await call('session_audio_clip_get_markers', [it.ecl], { readPcm: 2 });
    it.clip.markers = r.pcm ? Array.from(r.pcm) : [];
    it.clip.origBpm = (await call('session_audio_clip_get', [it.ecl, 17])).value;
  }

  async function writeMidi(it) {
    await call('session_midi_clip_set', [it.ecl, it.clip.length, 0]);
    await call('session_midi_clip_write_notes', [it.ecl, it.clip.notes.length], { pcm: dawNotesPcm(it.clip.notes) });
  }

  // Creates the engine clip and placement of an item.
  async function realise(it) {
    if (it.kind === 'midi') {
      it.ecl = (await call('session_midi_clip_new', [it.clip.length, 0])).value;
      if (it.ecl < 0) return false;
      await writeMidi(it);
    } else {
      const sid = await lib.poolId(it.clip.ref).catch(() => -1);
      if (sid < 0) return false;
      it.ecl = (await call('session_audio_clip_new', [sid])).value;
      if (it.ecl < 0) return false;
      await applyAudioClip(it);
      if (it.clip.warp) await readMarkers(it);
    }
    it.pid = (await call('session_place', [it.eid, it.kind === 'midi' ? 0 : 1, it.ecl, it.start, it.length, it.offset, it.looped ? 1 : 0])).value;
    if (it.pid < 0) {
      call('session_clip_free', [it.kind === 'midi' ? 0 : 1, it.ecl]);
      return false;
    }
    if (it.kind === 'audio') loadPeaks(it.clip.ref);
    return true;
  }

  async function addItem(eid, kind, clip, start, length, offset = 0, looped = false) {
    const it = { id: P.nextId++, eid, kind, clip, start, length, offset, looped, pid: -1, ecl: -1 };
    if (!(await realise(it))) {
      say('The engine could not take this clip.');
      return null;
    }
    P.items.push(it);
    S.sel = it;
    await resync();
    return it;
  }

  function removeItem(it) {
    call('session_clip_free', [it.kind === 'midi' ? 0 : 1, it.ecl]);
    P.items = P.items.filter((x) => x !== it);
    if (S.sel === it) S.sel = null;
    resync();
  }

  // ---------- tracks ----------
  function newSampler() {
    return { mode: 'pads', pads: Array.from({ length: 16 }, () => null), keyed: { ...SMP_KEYED_DEFAULT } };
  }

  async function addTrack(kind, opts = {}) {
    const r = await call('session_track_add', [kind === 'sampler' ? 1 : 2]);
    if (r.value < 0) {
      say('Eight tracks is the limit.');
      return null;
    }
    const used = new Set(P.tracks.map((t) => t.color));
    const t = {
      eid: r.value,
      kind,
      name: opts.name || (kind === 'sampler' ? 'Sampler ' : 'Audio ') + P.tracks.filter((x) => x.kind === kind).length + 1,
      color: opts.color || ARR_COLORS.find((c) => !used.has(c)) || ARR_COLORS[r.value % 8],
      gain: opts.gain ?? 1,
      pan: opts.pan ?? 0,
      mute: !!opts.mute,
      solo: !!opts.solo,
    };
    if (kind === 'sampler') t.sampler = opts.sampler || newSampler();
    P.tracks.push(t);
    applyStrip(t);
    if (kind === 'sampler') {
      if (opts.sampler) {
        for (let i = 0; i < 16; i++) await applyPad(t, i);
        await applyKeyed(t);
      }
    }
    renderHeads();
    dirty();
    return t;
  }

  function removeTrack(t) {
    if (t.kind === 'synth') return;
    P.items.filter((it) => it.eid === t.eid).forEach((it) => call('session_clip_free', [it.kind === 'midi' ? 0 : 1, it.ecl]));
    P.items = P.items.filter((it) => it.eid !== t.eid);
    call('session_track_remove', [t.eid]);
    P.tracks = P.tracks.filter((x) => x !== t);
    renderHeads();
    resync();
  }

  async function loadKit(t, kit) {
    const pads = kit.pads || [];
    const all = await lib.list('sample');
    for (let i = 0; i < 16; i++) {
      const src = pads[i];
      if (!src || !src.ref) {
        t.sampler.pads[i] = null;
      } else {
        const info = all.find((x) => x.ref === src.ref);
        t.sampler.pads[i] = { ...SMP_PAD_DEFAULT, ...src, name: src.name || (info ? info.name : 'Sample'), choke: src.choke ?? (kit.choke && kit.choke[i]) ?? 0 };
      }
    }
    t.sampler.mode = 'pads';
    t.sampler.kit = kit.name;
    say('Loading ' + kit.name + '…');
    await Promise.all(t.sampler.pads.map((p) => (p && p.ref ? lib.poolId(p.ref).catch(() => -1) : null)));
    for (let i = 0; i < 16; i++) await applyPad(t, i);
    await call('session_sampler_mode', [t.eid, 0]);
    say(kit.name + ' loaded on ' + t.name + '.');
    renderHeads();
    dirty();
  }

  const samplerCtx = (t) => ({
    engine,
    lib,
    track: t,
    setMode(tr, m) {
      tr.sampler.mode = m;
      call('session_sampler_mode', [tr.eid, m === 'keyed' ? 1 : 0]);
      dirty();
    },
    setPad(tr, i, patch) {
      tr.sampler.pads[i] = { ...SMP_PAD_DEFAULT, ...(tr.sampler.pads[i] || {}), ...patch };
      dirty();
      return applyPad(tr, i);
    },
    setKeyed(tr, patch) {
      tr.sampler.keyed = { ...SMP_KEYED_DEFAULT, ...(tr.sampler.keyed || {}), ...patch };
      dirty();
      return applyKeyed(tr);
    },
    loadKit,
    async saveKit(tr, name) {
      await lib.addKit(name, tr.sampler.pads.map((p) => (p && p.ref ? { ...p } : null)));
      say('Kit "' + name + '" saved to the library.');
    },
  });

  function addTrackMenu() {
    const box = document.createElement('div');
    box.className = 'arr-menu';
    const opt = (label, cls, fn) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'arr-menu-btn ' + cls;
      b.textContent = label;
      b.addEventListener('click', () => {
        h.close();
        fn();
      });
      box.appendChild(b);
    };
    opt('SAMPLER TRACK', 'arr-add-sampler', () => addTrack('sampler'));
    opt('SAMPLER TRACK WITH KIT…', 'arr-add-kit', () =>
      openDawLibrarySheet(lib, {
        tab: 'kit',
        only: ['kit'],
        pickLabel: 'LOAD',
        pick: async (kit) => {
          const t = await addTrack('sampler', { name: kit.name });
          if (t) await loadKit(t, kit);
        },
      })
    );
    opt('AUDIO TRACK', 'arr-add-audio', () => addTrack('audio'));
    const h = openSheet({ title: 'ADD TRACK', content: box });
  }

  // ---------- library / placing ----------
  function arm(item) {
    S.armed = item;
    armBar.hidden = !item;
    armTxt.textContent = item ? `Tap a ${item.type === 'sample' ? 'audio' : 'synth or sampler'} lane to place “${item.name}”` : '';
  }

  function openLibrary() {
    openDawLibrarySheet(lib, {
      tab: 'sample',
      pickLabel: 'USE',
      pick: async (it) => {
        if (it.type === 'kit') {
          const t = await addTrack('sampler', { name: it.name });
          if (t) await loadKit(t, it);
          return;
        }
        arm(it);
      },
    });
  }

  async function placeArmed(eid, tick) {
    const a = S.armed;
    const t = trackOf(eid);
    if (!a || !t) return;
    const kind = a.type === 'sample' ? 'audio' : 'midi';
    if (!compatible(kind, t)) {
      say(kind === 'audio' ? 'Samples go on audio tracks: add one with + TRACK.' : 'MIDI clips go on the synth or a sampler track.');
      return;
    }
    if (kind === 'audio') await placeSample(eid, a.ref, a.name, tick);
    else {
      const m = await lib.loadMidi(a.ref);
      if (!m) return say('That clip could not be read.');
      await addItem(eid, 'midi', { name: a.name, notes: m.notes, length: m.length }, tick, m.length);
    }
  }

  async function placeSample(eid, ref, name, tick) {
    const s = await lib.loadSample(ref).catch(() => null);
    if (!s) return say('That sample could not be loaded.');
    const secs = s.chans[0].length / s.rate;
    const clip = { name, ref, seconds: secs, gain: 1, fadeIn: 0, fadeOut: 0, reverse: false, transpose: 0, warp: false, mode: 0, natural: true };
    return addItem(eid, 'audio', clip, tick, Math.max(1, secs * ticksPerSec()));
  }

  // Recorder takes and other PCM: saved to the library, then placed on an audio track at the playhead.
  async function addAudio(name, audio) {
    const chans = audio.r ? [audio.l, audio.r] : [audio.l];
    const ref = await lib.addSample(name, chans, audio.sampleRate, { tags: ['Recording'] });
    let t = P.tracks.find((x) => x.kind === 'audio');
    if (!t) t = await addTrack('audio');
    if (!t) return null;
    return placeSample(t.eid, ref, name, snapT(playTick()));
  }

  async function saveClipSlot() {
    const clip = dawReadClipSlot(engine);
    const name = window.prompt('Name for the piano roll clip', 'Clip ' + new Date().toLocaleTimeString());
    if (!name) return null;
    const ref = await lib.addMidi(name.trim(), clip, { tags: ['Piano roll'] });
    say('“' + name + '” saved to the library.');
    return ref;
  }

  // ---------- transport ----------
  let lastState = null;
  const playTick = () => (lastState ? lastState[1] : 0);
  const isPlaying = () => engine.getParam(8) >= 0.5;

  async function togglePlay() {
    if (engine.ensureRunning) await Promise.resolve(engine.ensureRunning()).catch(() => {});
    engine.setParam(8, isPlaying() ? 0 : 1, false);
  }

  function seek(tick) {
    call('session_seek', [Math.max(0, tick)]);
    if (lastState) lastState[1] = tick;
    if (tick < S.scrollX * DAW_PPQN) S.scrollX = tick / DAW_PPQN;
    draw();
  }

  function setLoop(on, start, end) {
    if (start !== undefined) {
      P.loop.start = Math.max(0, Math.min(start, end));
      P.loop.end = Math.max(start, end);
    }
    P.loop.on = on && P.loop.end > P.loop.start;
    call('session_loop', [P.loop.on ? 1 : 0, P.loop.start, P.loop.end]);
    loopBtn.classList.toggle('is-active', P.loop.on);
    dirty();
    draw();
  }

  function applyMetro() {
    call('session_metronome', [P.metro.on ? 1 : 0, 0.6, P.metro.bpb]);
    clickBtn.classList.toggle('is-active', P.metro.on);
  }

  function setMetro(on) {
    P.metro.on = on;
    applyMetro();
    dirty();
  }

  // ---------- headers ----------
  function renderHeads() {
    heads.innerHTML = '';
    P.tracks.forEach((t) => {
      const row = document.createElement('div');
      row.className = 'arr-head';
      row.dataset.track = String(t.eid);
      row.style.height = ARR_LANE + 'px';
      row.style.setProperty('--trk', t.color);
      const name = document.createElement('button');
      name.type = 'button';
      name.className = 'arr-head-name';
      name.innerHTML = `<span class="arr-kind">${ARR_KIND_ICON[t.kind]}</span><span class="arr-name-txt"></span><span class="arr-meter"><i></i></span>`;
      name.querySelector('.arr-name-txt').textContent = t.name;
      name.setAttribute('aria-label', t.name + ' track menu');
      name.addEventListener('click', () => trackMenu(t));
      const btns = document.createElement('div');
      btns.className = 'arr-head-btns';
      const tb = (label, cls, on, fn) => {
        const b = document.createElement('button');
        b.type = 'button';
        b.className = 'arr-hbtn ' + cls + (on ? ' is-active' : '');
        b.textContent = label;
        b.addEventListener('click', fn);
        btns.appendChild(b);
        return b;
      };
      tb('M', 'arr-mute', t.mute, () => {
        t.mute = !t.mute;
        applyStrip(t);
        renderHeads();
        dirty();
        draw();
      });
      tb('S', 'arr-solo', t.solo, () => {
        t.solo = !t.solo;
        applyStrip(t);
        renderHeads();
        dirty();
        draw();
      });
      const vol = document.createElement('div');
      vol.className = 'arr-vol';
      vol.setAttribute('role', 'slider');
      vol.setAttribute('aria-label', t.name + ' volume');
      vol.tabIndex = 0;
      const volTxt = () => {
        const db = 20 * Math.log10(Math.max(1e-4, t.gain));
        vol.textContent = t.gain <= 0.0001 ? '−∞' : (db > 0 ? '+' : '') + db.toFixed(0);
        vol.style.setProperty('--v', String(Math.min(1, t.gain / 2)));
        vol.setAttribute('aria-valuenow', t.gain.toFixed(2));
      };
      volTxt();
      let vd = null;
      vol.addEventListener('pointerdown', (e) => {
        e.preventDefault();
        vd = { y: e.clientY, g: t.gain, at: performance.now() };
        try {
          vol.setPointerCapture(e.pointerId);
        } catch (_) {}
      });
      vol.addEventListener('pointermove', (e) => {
        if (!vd) return;
        t.gain = Math.max(0, Math.min(2, vd.g * Math.pow(10, (vd.y - e.clientY) / 120)));
        if (vd.g === 0 && vd.y - e.clientY > 4) t.gain = 0.05;
        call('session_strip_set', [t.eid, 0, t.gain]);
        volTxt();
      });
      const vEnd = () => {
        if (vd && performance.now() - vd.at < 250 && Math.abs(t.gain - vd.g) < 1e-3) {
          if (vol._tap && performance.now() - vol._tap < 350) {
            t.gain = 1;
            call('session_strip_set', [t.eid, 0, 1]);
            volTxt();
          }
          vol._tap = performance.now();
        }
        if (vd) dirty();
        vd = null;
      };
      vol.addEventListener('pointerup', vEnd);
      vol.addEventListener('pointercancel', vEnd);
      btns.appendChild(vol);
      row.append(name, btns);
      heads.appendChild(row);
    });
    canvas.style.height = P.tracks.length * ARR_LANE + 'px';
    draw();
  }

  function trackMenu(t) {
    const box = document.createElement('div');
    box.className = 'arr-menu';
    const nameIn = document.createElement('input');
    nameIn.type = 'text';
    nameIn.className = 'arr-menu-input arr-track-rename';
    nameIn.value = t.name;
    nameIn.setAttribute('aria-label', 'Track name');
    nameIn.addEventListener('change', () => {
      t.name = nameIn.value.trim() || t.name;
      renderHeads();
      dirty();
    });
    box.appendChild(nameIn);
    const sw = document.createElement('div');
    sw.className = 'arr-swatches';
    ARR_COLORS.forEach((c) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'arr-swatch' + (c === t.color ? ' is-active' : '');
      b.style.background = c;
      b.setAttribute('aria-label', 'Colour ' + c);
      b.addEventListener('click', () => {
        t.color = c;
        sw.querySelectorAll('.arr-swatch').forEach((x) => x.classList.toggle('is-active', x === b));
        renderHeads();
        dirty();
      });
      sw.appendChild(b);
    });
    box.appendChild(sw);
    const range = (label, min, max, step, val, fn) => {
      const l = document.createElement('label');
      l.className = 'arr-menu-range';
      l.innerHTML = `<span>${label}</span>`;
      const r = document.createElement('input');
      r.type = 'range';
      r.min = String(min);
      r.max = String(max);
      r.step = String(step);
      r.value = String(val);
      r.addEventListener('input', () => fn(Number(r.value)));
      r.addEventListener('change', dirty);
      l.appendChild(r);
      box.appendChild(l);
    };
    range('VOLUME', 0, 2, 0.01, t.gain, (v) => {
      t.gain = v;
      call('session_strip_set', [t.eid, 0, v]);
      renderHeads();
    });
    range('PAN', -1, 1, 0.01, t.pan, (v) => {
      t.pan = v;
      call('session_strip_set', [t.eid, 1, v]);
    });
    const opt = (label, cls, fn) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'arr-menu-btn ' + cls;
      b.textContent = label;
      b.addEventListener('click', () => {
        h.close();
        fn();
      });
      box.appendChild(b);
    };
    if (t.kind === 'sampler') opt('SAMPLER…', 'arr-open-sampler', () => openSamplerSheet(samplerCtx(t)));
    if (t.kind !== 'audio') {
      opt('PLACE PIANO ROLL CLIP AT PLAYHEAD', 'arr-place-slot', () => {
        const c = dawReadClipSlot(engine);
        addItem(t.eid, 'midi', { name: 'Piano roll', notes: c.notes, length: c.length }, snapT(playTick()), c.length);
      });
      opt('EMPTY 1-BAR CLIP AT PLAYHEAD', 'arr-empty-clip', () => addItem(t.eid, 'midi', { name: 'Clip', notes: [], length: 3840 }, snapT(playTick()), 3840));
    }
    if (t.kind === 'synth') opt('SAVE PIANO ROLL CLIP TO LIBRARY', 'arr-save-slot', () => saveClipSlot());
    if (t.kind !== 'synth') opt('REMOVE TRACK', 'arr-remove-track is-danger', () => removeTrack(t));
    const h = openSheet({ title: 'TRACK · ' + t.name, content: box });
  }

  // ---------- clip menu ----------
  function clipMenu(it) {
    const t = trackOf(it.eid);
    const c = it.clip;
    const box = document.createElement('div');
    box.className = 'arr-menu arr-clip-menu';
    const title = document.createElement('div');
    title.className = 'arr-menu-note';
    box.appendChild(title);
    const info = () => {
      const bars = it.length / (DAW_PPQN * S.bpb);
      title.textContent = `${c.name} · ${bars.toFixed(2)} bars` + (it.kind === 'audio' ? ` · ${c.seconds.toFixed(2)} s source` : ` · ${c.notes.length} notes`);
    };
    info();
    const grid = document.createElement('div');
    grid.className = 'arr-menu-grid';
    box.appendChild(grid);
    const opt = (label, cls, fn, keep) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'arr-menu-btn ' + cls;
      b.textContent = label;
      b.addEventListener('click', async () => {
        if (!keep) h.close();
        await fn(b);
        info();
      });
      grid.appendChild(b);
      return b;
    };
    opt('SPLIT AT PLAYHEAD', 'arr-split', () => splitItem(it, playTick()));
    opt('DUPLICATE', 'arr-dup', () => duplicateItem(it));
    const loopB = opt(it.looped ? 'LOOP ON' : 'LOOP OFF', 'arr-cliploop' + (it.looped ? ' is-active' : ''), async (b) => {
      await trim(it, it.start, it.length, it.offset, !it.looped);
      b.textContent = it.looped ? 'LOOP ON' : 'LOOP OFF';
      b.classList.toggle('is-active', it.looped);
    }, true);
    loopB.setAttribute('aria-pressed', String(it.looped));
    opt('REVERSE', 'arr-reverse' + (c.reverse ? ' is-active' : ''), async (b) => {
      await reverseItem(it);
      b.classList.toggle('is-active', !!c.reverse);
    }, true);
    opt('DELETE', 'arr-delete is-danger', () => removeItem(it));
    const tr = document.createElement('div');
    tr.className = 'arr-menu-row';
    const trLbl = document.createElement('span');
    trLbl.className = 'arr-menu-val';
    const trTxt = () => (trLbl.textContent = 'TRANSPOSE ' + ((c.transpose || 0) > 0 ? '+' : '') + (c.transpose || 0) + ' st');
    trTxt();
    [-12, -1, 1, 12].forEach((d) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'arr-menu-btn arr-tr';
      b.textContent = (d > 0 ? '+' : '−') + Math.abs(d);
      b.addEventListener('click', async () => {
        await transposeItem(it, d);
        trTxt();
      });
      tr.appendChild(b);
    });
    tr.insertBefore(trLbl, tr.children[2]);
    box.appendChild(tr);
    const range = (label, cls, min, max, step, val, fn) => {
      const l = document.createElement('label');
      l.className = 'arr-menu-range ' + cls;
      const s = document.createElement('span');
      const r = document.createElement('input');
      r.type = 'range';
      r.min = String(min);
      r.max = String(max);
      r.step = String(step);
      r.value = String(val);
      const txt = () => (s.textContent = label + ' ' + fn(Number(r.value), true));
      txt();
      r.addEventListener('input', () => {
        fn(Number(r.value));
        txt();
      });
      r.addEventListener('change', dirty);
      l.append(s, r);
      box.appendChild(l);
    };
    range('GAIN', 'arr-gain', -24, 12, 0.5, 20 * Math.log10(Math.max(1e-4, c.gain ?? 1)), (db, show) => {
      if (!show) {
        const g = Math.pow(10, db / 20);
        if (it.kind === 'audio') {
          c.gain = g;
          call('session_audio_clip_set', [it.ecl, 3, g]);
        } else {
          const k = g / (c.gain ?? 1);
          c.gain = g;
          c.notes.forEach((n) => (n.vel = Math.max(0.01, Math.min(1, n.vel * k))));
          writeMidi(it);
        }
      }
      return (db > 0 ? '+' : '') + db.toFixed(1) + ' dB';
    });
    if (it.kind === 'audio') {
      range('FADE IN', 'arr-fadein', 0, Math.min(10, c.seconds), 0.01, c.fadeIn, (v, show) => {
        if (!show) {
          c.fadeIn = v;
          call('session_audio_clip_set', [it.ecl, 4, v]);
        }
        return v.toFixed(2) + ' s';
      });
      range('FADE OUT', 'arr-fadeout', 0, Math.min(10, c.seconds), 0.01, c.fadeOut, (v, show) => {
        if (!show) {
          c.fadeOut = v;
          call('session_audio_clip_set', [it.ecl, 5, v]);
        }
        return v.toFixed(2) + ' s';
      });
      box.appendChild(warpPanel(it));
    } else if (t && t.kind === 'synth') {
      const ed = document.createElement('div');
      ed.className = 'arr-menu-grid';
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'arr-menu-btn arr-edit-roll';
      b.textContent = 'EDIT IN PIANO ROLL';
      b.addEventListener('click', () => {
        h.close();
        dawWriteClipSlot(engine, c);
        if (goTab) goTab('seq');
        say('The clip is in the piano roll; use PLACE PIANO ROLL CLIP on the synth track to put the edit back.');
      });
      ed.appendChild(b);
      box.appendChild(ed);
    }
    if (it.kind === 'midi') {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'arr-menu-btn arr-save-clip';
      b.textContent = 'SAVE TO LIBRARY';
      b.addEventListener('click', async () => {
        await lib.addMidi(c.name, { notes: c.notes, length: c.length });
        say('“' + c.name + '” saved to the library.');
      });
      grid.appendChild(b);
    }
    const h = openSheet({ title: 'CLIP', content: box, onClose: () => draw() });
  }

  function warpPanel(it) {
    const c = it.clip;
    const box = document.createElement('div');
    box.className = 'arr-warp';
    const row = document.createElement('div');
    row.className = 'arr-menu-row';
    const sw = document.createElement('button');
    sw.type = 'button';
    sw.className = 'arr-menu-btn arr-warp-switch';
    const modeSel = document.createElement('select');
    modeSel.className = 'arr-select arr-warp-mode';
    modeSel.setAttribute('aria-label', 'Warp mode');
    [['RE-PITCH', 0], ['BEATS', 1]].forEach(([t, v]) => {
      const o = document.createElement('option');
      o.value = String(v);
      o.textContent = t;
      modeSel.appendChild(o);
    });
    const half = document.createElement('button');
    half.type = 'button';
    half.className = 'arr-menu-btn arr-warp-half';
    half.textContent = '½×';
    const dbl = document.createElement('button');
    dbl.type = 'button';
    dbl.className = 'arr-menu-btn arr-warp-double';
    dbl.textContent = '2×';
    row.append(sw, modeSel, half, dbl);
    const note = document.createElement('div');
    note.className = 'arr-menu-note arr-warp-info';
    const mk = document.createElement('canvas');
    mk.className = 'arr-markers';
    box.append(row, note, mk);
    const paint = () => {
      sw.textContent = c.warp ? 'WARP ON' : 'WARP OFF';
      sw.classList.toggle('is-active', !!c.warp);
      sw.setAttribute('aria-pressed', String(!!c.warp));
      modeSel.value = String(c.mode || 0);
      modeSel.disabled = half.disabled = dbl.disabled = !c.warp;
      note.textContent = c.warp
        ? `Follows the song tempo · source tempo ${c.origBpm ? c.origBpm.toFixed(1) : '?'} BPM · ${c.markers ? c.markers.length / 2 : 0} markers`
        : 'Original tempo: the clip plays at its own speed whatever the song tempo is.';
      drawMarkers();
    };
    function drawMarkers() {
      const w = (mk.clientWidth || 300) | 0;
      const hh = 56;
      const dpr = Math.min(2, window.devicePixelRatio || 1);
      mk.width = w * dpr;
      mk.height = hh * dpr;
      const g = mk.getContext('2d');
      if (!g) return;
      g.setTransform(dpr, 0, 0, dpr, 0, 0);
      g.fillStyle = '#10161b';
      g.fillRect(0, 0, w, hh);
      const pk = peakCache.get(c.ref);
      if (pk) {
        g.strokeStyle = '#3d6f8a';
        g.beginPath();
        for (let x = 0; x < w; x++) {
          const v = pk[Math.floor((x / w) * pk.length)] || 0;
          g.moveTo(x + 0.5, hh / 2 - v * 24);
          g.lineTo(x + 0.5, hh / 2 + v * 24 + 1);
        }
        g.stroke();
      }
      if (!c.warp || !c.markers) return;
      const frames = c.seconds * (c.rate || 1);
      g.fillStyle = '#ffd34d';
      g.font = '9px sans-serif';
      for (let i = 0; i + 1 < c.markers.length; i += 2) {
        const x = frames > 0 ? (c.markers[i] / frames) * w : 0;
        g.fillRect(Math.round(x), 0, 1, hh);
        g.fillText((c.markers[i + 1] + 1).toFixed(2), Math.min(w - 26, x + 2), 10);
      }
    }
    const after = async () => {
      await readMarkers(it);
      const s = await lib.loadSample(c.ref).catch(() => null);
      if (s) c.rate = s.rate;
      dirty();
      paint();
    };
    sw.addEventListener('click', async () => {
      c.warp = !c.warp;
      c.markers = null;
      await call('session_audio_clip_set', [it.ecl, 10, c.warp ? 1 : 0]);
      await after();
    });
    modeSel.addEventListener('change', () => {
      c.mode = Number(modeSel.value);
      call('session_audio_clip_set', [it.ecl, 11, c.mode]);
      dirty();
    });
    half.addEventListener('click', async () => {
      await call('session_audio_clip_action', [it.ecl, 0]);
      await after();
    });
    dbl.addEventListener('click', async () => {
      await call('session_audio_clip_action', [it.ecl, 1]);
      await after();
    });
    requestAnimationFrame(paint);
    if (c.warp) after();
    return box;
  }

  // ---------- edits ----------
  async function trim(it, start, length, offset, looped) {
    if (length <= 0) return;
    await call('session_place_trim', [it.pid, start, length, offset, looped ? 1 : 0]);
    if (it.kind === 'audio') it.clip.natural = false;
    await resync();
  }

  async function move(it, eid, start) {
    await call('session_place_move', [it.pid, eid, start]);
    await resync();
  }

  const copyClip = (c) => JSON.parse(JSON.stringify(c));

  async function splitItem(it, at) {
    const d = at - it.start;
    if (d <= 1 || d >= it.length - 1) {
      say('Put the playhead inside the clip to split it.');
      return;
    }
    const right = { clip: copyClip(it.clip), start: at, length: it.length - d, offset: it.offset + d };
    await trim(it, it.start, d, it.offset, it.looped);
    await addItem(it.eid, it.kind, right.clip, right.start, right.length, right.offset, it.looped);
  }

  async function duplicateItem(it) {
    await addItem(it.eid, it.kind, copyClip(it.clip), it.start + it.length, it.length, it.offset, it.looped);
  }

  async function reverseItem(it) {
    const c = it.clip;
    c.reverse = !c.reverse;
    if (it.kind === 'audio') call('session_audio_clip_set', [it.ecl, 6, c.reverse ? 1 : 0]);
    else {
      c.notes = c.notes.map((n) => ({ ...n, start: Math.max(0, c.length - n.start - n.len) })).sort((a, b) => a.start - b.start);
      await writeMidi(it);
    }
    dirty();
    draw();
  }

  async function transposeItem(it, d) {
    const c = it.clip;
    c.transpose = Math.max(-48, Math.min(48, (c.transpose || 0) + d));
    if (it.kind === 'audio') call('session_audio_clip_set', [it.ecl, 7, c.transpose]);
    else {
      c.notes.forEach((n) => (n.pitch = Math.max(0, Math.min(127, n.pitch + d))));
      await writeMidi(it);
    }
    dirty();
    draw();
  }

  // Unwarped audio keeps its own speed, so its natural length in ticks follows the tempo.
  let lastBpm = 0;
  function onTempo() {
    const b = bpm();
    if (b === lastBpm) return;
    lastBpm = b;
    P.items.forEach((it) => {
      if (it.kind === 'audio' && !it.clip.warp && it.clip.natural && it.offset === 0 && !it.looped) {
        call('session_place_trim', [it.pid, it.start, Math.max(1, it.clip.seconds * ticksPerSec()), 0, 0]);
      }
    });
    resync();
  }

  // ---------- drawing ----------
  const peakCache = new Map();
  function loadPeaks(ref) {
    if (peakCache.has(ref)) return;
    peakCache.set(ref, null);
    lib.loadSample(ref)
      .then((s) => {
        peakCache.set(ref, dawPeaks(s.chans, Math.min(4096, Math.max(64, Math.round(s.chans[0].length / 128)))));
        draw();
      })
      .catch(() => {});
  }

  const X = (tick) => (tick / DAW_PPQN - S.scrollX) * S.zoom;
  const T = (x) => (x / S.zoom + S.scrollX) * DAW_PPQN;

  function fitCanvas(cv, h) {
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    const w = cv.clientWidth || 260;
    if (cv.width !== Math.round(w * dpr) || cv.height !== Math.round(h * dpr)) {
      cv.width = Math.round(w * dpr);
      cv.height = Math.round(h * dpr);
    }
    const g = cv.getContext('2d');
    if (g) g.setTransform(dpr, 0, 0, dpr, 0, 0);
    return [g, w];
  }

  function gridStep() {
    const beatPx = S.zoom;
    if (beatPx * S.bpb < 28) return S.bpb * 4;
    if (beatPx < 12) return S.bpb;
    return 1;
  }

  function drawRuler() {
    const [g, w] = fitCanvas(ruler, ARR_RULER);
    if (!g) return;
    g.fillStyle = '#1b2229';
    g.fillRect(0, 0, w, ARR_RULER);
    if (P.loop.end > P.loop.start) {
      g.fillStyle = P.loop.on ? 'rgba(43,166,225,0.45)' : 'rgba(139,156,170,0.25)';
      g.fillRect(X(P.loop.start), 0, X(P.loop.end) - X(P.loop.start), 10);
    }
    g.font = '11px sans-serif';
    const step = gridStep();
    const b0 = Math.floor(S.scrollX / step) * step;
    for (let b = b0; X(b * DAW_PPQN) < w; b += step) {
      const x = Math.round(X(b * DAW_PPQN)) + 0.5;
      const isBar = b % S.bpb === 0;
      g.strokeStyle = isBar ? 'rgba(238,253,255,0.6)' : 'rgba(238,253,255,0.25)';
      g.beginPath();
      g.moveTo(x, isBar ? 12 : 24);
      g.lineTo(x, ARR_RULER);
      g.stroke();
      if (isBar) {
        g.fillStyle = 'rgba(238,253,255,0.85)';
        g.fillText(String(b / S.bpb + 1), x + 3, 24);
      }
    }
    const xp = X(playTick());
    g.fillStyle = '#eefdff';
    g.beginPath();
    g.moveTo(xp - 6, ARR_RULER - 8);
    g.lineTo(xp + 6, ARR_RULER - 8);
    g.lineTo(xp, ARR_RULER);
    g.fill();
  }

  function draw() {
    drawRuler();
    const hCss = Math.max(ARR_LANE, P.tracks.length * ARR_LANE);
    const [g, w] = fitCanvas(canvas, hCss);
    if (!g) return;
    g.fillStyle = '#141a20';
    g.fillRect(0, 0, w, hCss);
    const step = gridStep();
    for (let b = Math.floor(S.scrollX / step) * step; X(b * DAW_PPQN) < w; b += step) {
      const x = Math.round(X(b * DAW_PPQN)) + 0.5;
      g.strokeStyle = b % S.bpb === 0 ? 'rgba(139,202,243,0.22)' : 'rgba(139,202,243,0.07)';
      g.beginPath();
      g.moveTo(x, 0);
      g.lineTo(x, hCss);
      g.stroke();
    }
    if (P.loop.on) {
      g.fillStyle = 'rgba(43,166,225,0.07)';
      g.fillRect(X(P.loop.start), 0, X(P.loop.end) - X(P.loop.start), hCss);
    }
    const anySolo = P.tracks.some((t) => t.solo);
    P.tracks.forEach((t, row) => {
      const y = row * ARR_LANE;
      g.strokeStyle = 'rgba(0,0,0,0.6)';
      g.beginPath();
      g.moveTo(0, y + 0.5);
      g.lineTo(w, y + 0.5);
      g.stroke();
      if (S.armed && compatible(S.armed.type === 'sample' ? 'audio' : 'midi', t)) {
        g.fillStyle = 'rgba(255,211,77,0.06)';
        g.fillRect(0, y, w, ARR_LANE);
      }
      const dim = t.mute || (anySolo && !t.solo);
      P.items.filter((it) => it.eid === t.eid).forEach((it) => drawItem(g, it, t, y, w, dim));
    });
    const xp = X(playTick());
    g.strokeStyle = '#eefdff';
    g.beginPath();
    g.moveTo(Math.round(xp) + 0.5, 0);
    g.lineTo(Math.round(xp) + 0.5, hCss);
    g.stroke();
    const st = lastState;
    timeLbl.textContent = fmtTick(playTick()) + (st ? `  ${Math.round(st[3])}` : '');
    playBtn.textContent = isPlaying() ? '■' : '▶';
    playBtn.classList.toggle('is-active', isPlaying());
    projName.textContent = P.name;
  }

  function fmtTick(t) {
    const beats = t / DAW_PPQN;
    return `${Math.floor(beats / S.bpb) + 1}.${(Math.floor(beats) % S.bpb) + 1}.${Math.floor((beats % 1) * 4) + 1}`;
  }

  function drawItem(g, it, t, y, w, dim) {
    const x0 = X(it.start);
    const x1 = X(it.start + it.length);
    if (x1 < 0 || x0 > w) return;
    const top = y + 4;
    const h = ARR_LANE - 8;
    g.globalAlpha = dim ? 0.35 : 1;
    g.fillStyle = t.color + '40';
    g.fillRect(x0, top, x1 - x0, h);
    g.save();
    g.beginPath();
    g.rect(x0, top, x1 - x0, h);
    g.clip();
    const c = it.clip;
    if (it.kind === 'audio') {
      const pk = peakCache.get(c.ref);
      if (pk) {
        g.strokeStyle = t.color;
        g.beginPath();
        const mid = top + h / 2 + 6;
        const srcTicks = c.warp && c.origBpm ? c.seconds * (c.origBpm / 60) * DAW_PPQN : c.seconds * ticksPerSec() / Math.pow(2, (c.transpose || 0) / 12);
        for (let x = Math.max(0, Math.floor(x0)); x < Math.min(w, x1); x++) {
          let local = T(x) - it.start + it.offset;
          if (it.looped && srcTicks > 0) local %= srcTicks;
          let f = srcTicks > 0 ? local / srcTicks : 2;
          if (f < 0 || f >= 1) continue;
          if (c.reverse) f = 1 - f;
          const v = pk[Math.floor(f * pk.length)] || 0;
          g.moveTo(x + 0.5, mid - v * (h / 2 - 10));
          g.lineTo(x + 0.5, mid + v * (h / 2 - 10) + 1);
        }
        g.stroke();
      }
    } else if (c.notes.length) {
      let lo = 127;
      let hi = 0;
      c.notes.forEach((n) => {
        lo = Math.min(lo, n.pitch);
        hi = Math.max(hi, n.pitch);
      });
      const span = Math.max(12, hi - lo + 1);
      const nh = Math.max(2, (h - 20) / span);
      g.fillStyle = t.color;
      const reps = it.looped && c.length > 0 ? Math.ceil((it.length + it.offset) / c.length) : 1;
      for (let k = 0; k < reps; k++) {
        c.notes.forEach((n) => {
          const s = it.start - it.offset + k * c.length + n.start;
          if (s + n.len <= it.start || s >= it.start + it.length) return;
          const nx = X(Math.max(s, it.start));
          const nx1 = X(Math.min(s + n.len, it.start + it.length));
          g.fillRect(nx, top + 16 + (hi - n.pitch) * nh, Math.max(1, nx1 - nx - 1), nh - 1);
        });
      }
    }
    g.fillStyle = '#eefdff';
    g.font = '11px sans-serif';
    g.fillText((c.warp ? 'W · ' : '') + (it.looped ? '⟲ ' : '') + c.name, Math.max(x0, 0) + 4, top + 12);
    g.restore();
    g.lineWidth = S.sel === it ? 2 : 1;
    g.strokeStyle = S.sel === it ? '#eefdff' : t.color;
    g.strokeRect(x0 + 0.5, top + 0.5, Math.max(1, x1 - x0 - 1), h - 1);
    if (S.sel === it) {
      g.fillStyle = '#eefdff';
      g.fillRect(x0, top + h / 2 - 12, 4, 24);
      g.fillRect(x1 - 4, top + h / 2 - 12, 4, 24);
    }
    g.lineWidth = 1;
    g.globalAlpha = 1;
  }

  function zoomBy(k, anchorX) {
    const ax = anchorX ?? (canvas.clientWidth || 260) / 2;
    const beat = S.scrollX + ax / S.zoom;
    S.zoom = Math.max(3, Math.min(240, S.zoom * k));
    S.scrollX = Math.max(0, beat - ax / S.zoom);
    draw();
  }

  // ---------- gestures ----------
  const pts = new Map();
  let gest = null;
  const local = (e, el) => {
    const r = el.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  };

  function hitItem(x, y) {
    const row = Math.floor(y / ARR_LANE);
    const t = P.tracks[row];
    if (!t) return null;
    const tick = T(x);
    const its = P.items.filter((it) => it.eid === t.eid && tick >= it.start && tick <= it.start + it.length);
    const it = its[its.length - 1];
    if (!it) return { t, it: null };
    const w = X(it.start + it.length) - X(it.start);
    const edge = Math.min(18, w / 3);
    let zone = 'body';
    if (x - X(it.start) < edge) zone = 'left';
    else if (X(it.start + it.length) - x < edge) zone = 'right';
    return { t, it, zone };
  }

  function startPinch() {
    const [a, b] = [...pts.values()];
    gest = {
      kind: 'pinch',
      d0: Math.hypot(a.x - b.x, a.y - b.y) || 1,
      mx: (a.x + b.x) / 2,
      my: (a.y + b.y) / 2,
      z0: S.zoom,
      s0: S.scrollX,
      top0: scroller.scrollTop,
    };
    clearTimeout(pressTimer);
  }

  let pressTimer = 0;
  canvas.addEventListener('pointerdown', (e) => {
    const p = local(e, canvas);
    pts.set(e.pointerId, p);
    try {
      canvas.setPointerCapture(e.pointerId);
    } catch (_) {}
    if (pts.size === 2) {
      if (gest && gest.it && gest.moved) commitDrag(gest);
      startPinch();
      return;
    }
    if (pts.size > 2) return;
    const h = hitItem(p.x, p.y);
    gest = { kind: 'press', x0: p.x, y0: p.y, s0: S.scrollX, top0: scroller.scrollTop, hit: h, it: h && h.it, moved: false, at: performance.now() };
    if (gest.it) {
      const g0 = gest;
      pressTimer = setTimeout(() => {
        if (gest === g0 && !g0.moved) {
          g0.kind = 'done';
          S.sel = g0.it;
          draw();
          if (navigator.vibrate) navigator.vibrate(10);
          clipMenu(g0.it);
        }
      }, 500);
    }
  });

  canvas.addEventListener('pointermove', (e) => {
    if (!pts.has(e.pointerId)) return;
    const p = local(e, canvas);
    pts.set(e.pointerId, p);
    if (!gest) return;
    if (gest.kind === 'pinch' && pts.size >= 2) {
      const [a, b] = [...pts.values()];
      const d = Math.hypot(a.x - b.x, a.y - b.y) || 1;
      const mx = (a.x + b.x) / 2;
      const my = (a.y + b.y) / 2;
      const beat = gest.s0 + gest.mx / gest.z0;
      S.zoom = Math.max(3, Math.min(240, (gest.z0 * d) / gest.d0));
      S.scrollX = Math.max(0, beat - mx / S.zoom);
      scroller.scrollTop = gest.top0 - (my - gest.my);
      draw();
      return;
    }
    if (gest.kind !== 'press' && gest.kind !== 'drag') return;
    const dx = p.x - gest.x0;
    const dy = p.y - gest.y0;
    if (!gest.moved && Math.hypot(dx, dy) < 8) return;
    if (!gest.moved) {
      gest.moved = true;
      clearTimeout(pressTimer);
      gest.kind = 'drag';
      if (gest.it) gest.orig = { eid: gest.it.eid, start: gest.it.start, length: gest.it.length, offset: gest.it.offset };
    }
    const it = gest.it;
    if (!it) {
      S.scrollX = Math.max(0, gest.s0 - dx / S.zoom);
      scroller.scrollTop = gest.top0 - dy;
      draw();
      return;
    }
    const o = gest.orig;
    const dt = (dx / S.zoom) * DAW_PPQN;
    if (gest.hit.zone === 'body') {
      it.start = Math.max(0, snapT(o.start + dt));
      const row = Math.max(0, Math.min(P.tracks.length - 1, Math.floor(p.y / ARR_LANE)));
      const t = P.tracks[row];
      if (t && compatible(it.kind, t)) it.eid = t.eid;
    } else if (gest.hit.zone === 'left') {
      const ns = Math.max(Math.max(0, o.start - o.offset), Math.min(o.start + o.length - 60, snapT(o.start + dt)));
      it.start = ns;
      it.offset = o.offset + (ns - o.start);
      it.length = o.length - (ns - o.start);
    } else {
      it.length = Math.max(60, snapT(o.start + o.length + dt) - o.start);
    }
    draw();
  });

  function commitDrag(g0) {
    const it = g0.it;
    const o = g0.orig;
    if (!it || !o) return;
    if (g0.hit.zone === 'body') {
      if (it.eid !== o.eid || it.start !== o.start) move(it, it.eid, it.start);
    } else {
      trim(it, it.start, it.length, it.offset, it.looped);
    }
  }

  const endPointer = (e) => {
    if (!pts.has(e.pointerId)) return;
    pts.delete(e.pointerId);
    clearTimeout(pressTimer);
    if (!gest) return;
    if (gest.kind === 'pinch') {
      if (pts.size === 0) gest = null;
      else gest = { kind: 'done' };
      return;
    }
    if (pts.size > 0) return;
    const g0 = gest;
    gest = null;
    if (g0.kind === 'drag') {
      commitDrag(g0);
      return;
    }
    if (g0.kind !== 'press' || e.type === 'pointercancel') return;
    if (g0.it) {
      S.sel = g0.it;
      draw();
      return;
    }
    S.sel = null;
    if (S.armed && g0.hit && g0.hit.t) placeArmed(g0.hit.t.eid, Math.max(0, snapT(T(g0.x0))));
    else draw();
  };
  canvas.addEventListener('pointerup', endPointer);
  canvas.addEventListener('pointercancel', endPointer);
  canvas.addEventListener('contextmenu', (e) => e.preventDefault());

  let rg = null;
  ruler.addEventListener('pointerdown', (e) => {
    const p = local(e, ruler);
    try {
      ruler.setPointerCapture(e.pointerId);
    } catch (_) {}
    rg = { x0: p.x, t0: Math.max(0, snapT(T(p.x))), moved: false };
  });
  ruler.addEventListener('pointermove', (e) => {
    if (!rg) return;
    const p = local(e, ruler);
    if (!rg.moved && Math.abs(p.x - rg.x0) < 10) return;
    rg.moved = true;
    const t1 = Math.max(0, snapT(T(p.x)));
    if (t1 !== rg.t0) setLoop(true, Math.min(rg.t0, t1), Math.max(rg.t0, t1));
  });
  const rEnd = () => {
    if (rg && !rg.moved) seek(rg.t0);
    rg = null;
  };
  ruler.addEventListener('pointerup', rEnd);
  ruler.addEventListener('pointercancel', () => (rg = null));

  // ---------- frame loop ----------
  let raf = 0;
  function frame() {
    raf = 0;
    if (!root.isConnected || root.offsetParent === null) return;
    const st = engine.getSessionState();
    if (st) {
      lastState = st;
      P.tracks.forEach((t) => {
        const o = 12 + t.eid * 8;
        const pk = Math.max(st[o + 2] || 0, st[o + 3] || 0);
        const m = heads.querySelector(`.arr-head[data-track="${t.eid}"] .arr-meter i`);
        if (m) m.style.width = Math.min(100, pk * 100) + '%';
      });
      if (st[0] >= 0.5) {
        const w = canvas.clientWidth || 260;
        const xp = X(st[1]);
        if (xp > w * 0.9 || xp < 0) S.scrollX = Math.max(0, st[1] / DAW_PPQN - (w * 0.1) / S.zoom);
      }
    }
    onTempo();
    draw();
    if (isPlaying() || (st && st[0] >= 0.5)) raf = requestAnimationFrame(frame);
  }
  function kick() {
    if (!raf) raf = requestAnimationFrame(frame);
  }
  window.addEventListener('resize', () => {
    draw();
    kick();
  });
  document.addEventListener('visibilitychange', kick);
  engine.on('param', (id) => {
    if (id === 8 || id === 1) kick();
  });
  setInterval(kick, 500);
  window.addEventListener('arrange-show', () => {
    renderHeads();
    kick();
  });

  // ---------- project ----------
  function serialize() {
    return {
      v: 1,
      id: P.id,
      name: P.name,
      bpm: bpm(),
      loop: { ...P.loop },
      metro: { ...P.metro },
      tracks: P.tracks.map((t) => ({ eid: t.eid, kind: t.kind, name: t.name, color: t.color, gain: t.gain, pan: t.pan, mute: t.mute, solo: t.solo, sampler: t.sampler })),
      items: P.items.map((it) => ({ eid: it.eid, kind: it.kind, start: it.start, length: it.length, offset: it.offset, looped: it.looped, clip: it.clip })),
    };
  }

  async function clearSession() {
    for (const it of P.items) await call('session_clip_free', [it.kind === 'midi' ? 0 : 1, it.ecl]);
    for (const t of P.tracks) if (t.kind !== 'synth') await call('session_track_remove', [t.eid]);
    await call('session_strip_set', [0, 0, 1]);
    await call('session_strip_set', [0, 1, 0]);
    await call('session_strip_set', [0, 2, 0]);
    await call('session_strip_set', [0, 3, 0]);
    P = blankProject();
    S.sel = null;
  }

  async function load(doc) {
    restoring = true;
    try {
      await clearSession();
      if (!doc || !Array.isArray(doc.tracks)) return;
      P.id = doc.id || '';
      P.name = doc.name || 'Untitled';
      const map = new Map([[0, 0]]);
      const synth = doc.tracks.find((t) => t.kind === 'synth');
      if (synth) {
        Object.assign(P.tracks[0], { name: synth.name, color: synth.color, gain: synth.gain ?? 1, pan: synth.pan ?? 0, mute: !!synth.mute, solo: !!synth.solo });
        applyStrip(P.tracks[0]);
      }
      for (const t of doc.tracks) {
        if (t.kind === 'synth') continue;
        const nt = await addTrack(t.kind, t);
        if (nt) map.set(t.eid, nt.eid);
      }
      for (const it of doc.items || []) {
        if (!map.has(it.eid)) continue;
        const x = { id: P.nextId++, eid: map.get(it.eid), kind: it.kind, clip: it.clip, start: it.start, length: it.length, offset: it.offset || 0, looped: !!it.looped, pid: -1, ecl: -1 };
        if (await realise(x)) P.items.push(x);
      }
      P.loop = { ...P.loop, ...(doc.loop || {}) };
      setLoop(P.loop.on, P.loop.start, P.loop.end);
      P.metro = { ...P.metro, ...(doc.metro || {}) };
      S.bpb = P.metro.bpb;
      bpbSel.value = String(P.metro.bpb);
      applyMetro();
    } finally {
      restoring = false;
      renderHeads();
      await syncFromEngine();
    }
  }

  async function newProject() {
    await load(null);
    P.id = '';
    P.name = 'Untitled';
    renderHeads();
    dirty();
  }

  async function saveAs(name) {
    const nm = (name || window.prompt('Project name', P.name) || '').trim();
    if (!nm) return null;
    P.name = nm;
    P.id = Date.now().toString(36);
    const doc = serialize();
    await dawWriteJson('project-' + P.id + '.json', doc);
    const idx = (await dawReadJson(ARR_INDEX, [])) || [];
    idx.unshift({ id: P.id, name: nm, saved: Date.now() });
    await dawWriteJson(ARR_INDEX, idx);
    await dawWriteJson(ARR_CURRENT, doc);
    say('Project “' + nm + '” saved.');
    draw();
    return P.id;
  }

  async function openProject(id) {
    const doc = await dawReadJson('project-' + id + '.json');
    if (!doc) return say('That project could not be read.');
    await load(doc);
    dirty();
    say('Project “' + P.name + '” opened.');
  }

  async function openProjectSheet() {
    const idx = (await dawReadJson(ARR_INDEX, [])) || [];
    const box = document.createElement('div');
    box.className = 'arr-menu';
    if (!idx.length) {
      const e = document.createElement('div');
      e.className = 'arr-menu-note';
      e.textContent = 'No saved projects yet: use SAVE AS.';
      box.appendChild(e);
    }
    idx.forEach((p) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'arr-menu-btn arr-open-item';
      b.textContent = p.name + ' · ' + new Date(p.saved).toLocaleString();
      b.addEventListener('click', () => {
        h.close();
        openProject(p.id);
      });
      box.appendChild(b);
    });
    const h = openSheet({ title: 'OPEN PROJECT', content: box });
  }

  function projectControls() {
    const el = document.createElement('div');
    el.className = 'arr-project-row';
    const lbl = document.createElement('span');
    lbl.className = 'arr-project-lbl';
    lbl.textContent = 'SONG PROJECT';
    el.appendChild(lbl);
    mkBtn(el, 'NEW', 'arr-proj-new', 'New project', () => {
      if (window.confirm('Start a new empty project? The current one stays only if it was saved.')) newProject();
    });
    mkBtn(el, 'SAVE AS', 'arr-proj-save', 'Save project as', () => saveAs());
    mkBtn(el, 'OPEN', 'arr-proj-open', 'Open project', () => openProjectSheet());
    return el;
  }

  renderHeads();
  const ready = dawReadJson(ARR_CURRENT)
    .then((doc) => (doc ? load(doc) : null))
    .catch(() => {})
    .then(() => kick());

  return {
    root,
    ready,
    show() {
      renderHeads();
      kick();
    },
    addAudio,
    addTrack,
    loadKit: (t, kitId) => loadKit(t, typeof kitId === 'string' ? DAW_FACTORY_KITS.find((k) => k.id === kitId) : kitId),
    placeSample,
    placeArmed,
    saveClipSlot,
    newProject,
    saveAs,
    openProject,
    projectControls,
    serialize,
    sync: syncFromEngine,
    split: splitItem,
    duplicate: duplicateItem,
    remove: removeItem,
    trim,
    move,
    arm,
    state: () => P,
    view: S,
    draw,
  };
}
