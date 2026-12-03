// Content packs: lazily fetched wavetables, samples and loops under ./packs/, plus the browser overlay.

import { WT_BANK_NAMES, SAMPLE_BANK_NAMES } from './params.js';

const _CP_CACHE_NAME = 'bass-synth-packs-v1';
const _CP_PARAM_BASE = 2200;
const _CP_PARAM_STRIDE = 12;
const _CP_WT_FRAMES = 16;
const _CP_WT_LEN = 1024;
const _CP_NOTE_NAMES = ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B'];

export function contentNoteName(midi) {
  const m = Math.round(midi);
  return _CP_NOTE_NAMES[((m % 12) + 12) % 12] + (Math.floor(m / 12) - 1);
}

class _CpError extends Error {
  constructor(kind, message) {
    super(message || kind);
    this.kind = kind; // 'missing' | 'offline'
  }
}

function _cpParseWav(buf) {
  const dv = new DataView(buf);
  if (dv.byteLength < 44 || dv.getUint32(0, false) !== 0x52494646 || dv.getUint32(8, false) !== 0x57415645) {
    throw new _CpError('missing', 'Not a WAV file');
  }
  let pos = 12;
  let fmt = null;
  while (pos + 8 <= dv.byteLength) {
    const id = dv.getUint32(pos, false);
    const size = dv.getUint32(pos + 4, true);
    const body = pos + 8;
    if (id === 0x666d7420) {
      fmt = {
        format: dv.getUint16(body, true),
        channels: dv.getUint16(body + 2, true),
        sampleRate: dv.getUint32(body + 4, true),
        bits: dv.getUint16(body + 14, true),
      };
    } else if (id === 0x64617461 && fmt) {
      const bytes = fmt.bits >> 3;
      const frames = Math.floor(Math.min(size, dv.byteLength - body) / (bytes * fmt.channels));
      const pcm = new Float32Array(frames);
      for (let i = 0; i < frames; i++) {
        let sum = 0;
        for (let c = 0; c < fmt.channels; c++) {
          const at = body + (i * fmt.channels + c) * bytes;
          if (fmt.format === 3 && bytes === 4) sum += dv.getFloat32(at, true);
          else if (bytes === 2) sum += dv.getInt16(at, true) / 32768;
          else if (bytes === 3) sum += ((dv.getInt8(at + 2) << 16) | dv.getUint16(at, true)) / 8388608;
          else if (bytes === 1) sum += (dv.getUint8(at) - 128) / 128;
          else throw new _CpError('missing', 'Unsupported WAV encoding');
        }
        pcm[i] = sum / fmt.channels;
      }
      return { pcm, sampleRate: fmt.sampleRate };
    }
    pos = body + size + (size & 1);
  }
  throw new _CpError('missing', 'WAV has no audio data');
}

// Any frame count / frame length -> the engine's 16 x 1024 table (cubic resample, frames cross-faded)
function _cpToEngineTable(pcm, frames, frameLength) {
  const out = new Float32Array(_CP_WT_FRAMES * _CP_WT_LEN);
  const n = Math.max(1, Math.min(frames | 0, Math.floor(pcm.length / frameLength)));
  const read = (f, x) => {
    const base = f * frameLength;
    const i = Math.floor(x);
    const t = x - i;
    const p0 = pcm[base + ((i - 1 + frameLength) % frameLength)];
    const p1 = pcm[base + (i % frameLength)];
    const p2 = pcm[base + ((i + 1) % frameLength)];
    const p3 = pcm[base + ((i + 2) % frameLength)];
    return p1 + 0.5 * t * (p2 - p0 + t * (2 * p0 - 5 * p1 + 4 * p2 - p3 + t * (3 * (p1 - p2) + p3 - p0)));
  };
  for (let f = 0; f < _CP_WT_FRAMES; f++) {
    const at = n === 1 ? 0 : (f * (n - 1)) / (_CP_WT_FRAMES - 1);
    const a = Math.min(n - 1, Math.floor(at));
    const b = Math.min(n - 1, a + 1);
    const mix = at - a;
    for (let i = 0; i < _CP_WT_LEN; i++) {
      const x = (i * frameLength) / _CP_WT_LEN;
      const va = read(a, x);
      out[f * _CP_WT_LEN + i] = mix > 0 ? va + (read(b, x) - va) * mix : va;
    }
  }
  return out;
}

function _cpFallbackTable() {
  const out = new Float32Array(_CP_WT_FRAMES * _CP_WT_LEN);
  for (let f = 0; f < _CP_WT_FRAMES; f++) {
    const m = f / (_CP_WT_FRAMES - 1);
    for (let i = 0; i < _CP_WT_LEN; i++) {
      const p = i / _CP_WT_LEN;
      out[f * _CP_WT_LEN + i] = (1 - m) * Math.sin(2 * Math.PI * p) + m * (1 - 2 * p);
    }
  }
  return out;
}

export function createContentLibrary(engine, baseHref) {
  const base = new URL('packs/', baseHref || document.baseURI).href;
  const listeners = new Set();
  const manifests = new Map();
  const audioCache = new Map();
  let indexPromise = null;
  let allPromise = null;
  let listed = [];
  let selecting = 0;
  const slots = [0, 1, 2].map(() => ({
    wt: { id: 0, state: 'none', name: '', token: 0 },
    smp: { id: 0, state: 'none', name: '', token: 0 },
  }));
  const lib = { previewEnabled: true, lastAudition: null, base };
  let auditionNode = null;

  const pId = (o, k) => _CP_PARAM_BASE + o * _CP_PARAM_STRIDE + k;
  const oscId = (o, k) => 100 + o * 20 + k;
  const notify = () => listeners.forEach((fn) => fn());

  async function fetchRes(path, fresh) {
    const url = base + path;
    let cache = null;
    try {
      if (globalThis.caches) cache = await globalThis.caches.open(_CP_CACHE_NAME);
    } catch (_) {
      cache = null;
    }
    if (!fresh && cache) {
      const hit = await cache.match(url);
      if (hit) return hit;
    }
    let res = null;
    try {
      res = await fetch(url, { cache: fresh ? 'no-cache' : 'default' });
    } catch (_) {
      res = null;
    }
    if (res && res.ok) {
      if (cache) cache.put(url, res.clone()).catch(() => {});
      return res;
    }
    if (cache) {
      const hit = await cache.match(url);
      if (hit) return hit;
    }
    if (res && (res.status === 404 || res.status === 410)) throw new _CpError('missing', `${path} is not in the packs`);
    throw new _CpError('offline', `${path} could not be fetched`);
  }

  function loadIndex() {
    if (!indexPromise) {
      indexPromise = fetchRes('index.json', true)
        .then((r) => r.json())
        .catch((err) => {
          indexPromise = null;
          throw err;
        });
    }
    return indexPromise;
  }

  async function loadManifest(pack) {
    if (!manifests.has(pack.slug)) {
      const p = fetchRes(pack.manifest, true)
        .then((r) => r.json())
        .catch((err) => {
          manifests.delete(pack.slug);
          throw err;
        });
      manifests.set(pack.slug, p);
    }
    return manifests.get(pack.slug);
  }

  // Every manifest (about 45 KB of JSON): what the browser and the prev/next arrows list
  function loadAll() {
    if (!allPromise) {
      allPromise = loadIndex()
        .then((index) => Promise.all(index.packs.map((p) => loadManifest(p))))
        .catch((err) => {
          allPromise = null;
          throw err;
        });
    }
    return allPromise;
  }

  async function resolve(id) {
    const index = await loadIndex();
    const pack = index.packs.find((p) => p.id === Math.floor(id / 1000));
    if (!pack) throw new _CpError('missing', `No pack holds item ${id}`);
    const manifest = await loadManifest(pack);
    const item = manifest.items.find((it) => it.id === id);
    if (!item) throw new _CpError('missing', `Item ${id} is not in ${pack.name}`);
    return { pack: manifest, item };
  }

  async function loadAudio(pack, item) {
    if (audioCache.has(item.id)) return audioCache.get(item.id);
    const res = await fetchRes(`${pack.slug}/${item.file}`, false);
    const audio = _cpParseWav(await res.arrayBuffer());
    audioCache.set(item.id, audio);
    if (audioCache.size > 48) audioCache.delete(audioCache.keys().next().value);
    return audio;
  }

  function stopAudition() {
    if (auditionNode) {
      try {
        auditionNode.stop();
      } catch (_) {}
      auditionNode = null;
    }
  }

  function audition(kind, item, audio) {
    stopAudition();
    let peak = 0;
    let pcm = audio.pcm;
    let rate = audio.sampleRate;
    if (kind === 'wavetable') {
      rate = 44100;
      const table = _cpToEngineTable(audio.pcm, item.frames, item.frameLength);
      pcm = new Float32Array(Math.round(rate * 0.9));
      let ph = 0;
      for (let i = 0; i < pcm.length; i++) {
        const t = i / pcm.length;
        const f = Math.min(_CP_WT_FRAMES - 1, Math.floor(t * _CP_WT_FRAMES));
        const env = Math.min(1, i / 200) * Math.min(1, (pcm.length - i) / 2000);
        pcm[i] = table[f * _CP_WT_LEN + Math.floor(ph * _CP_WT_LEN)] * env * 0.6;
        ph = (ph + 82.41 / rate) % 1;
      }
    } else if (pcm.length > rate * 4) {
      pcm = pcm.subarray(0, Math.round(rate * 4));
    }
    for (let i = 0; i < pcm.length; i += 7) peak = Math.max(peak, Math.abs(pcm[i]));
    lib.lastAudition = { id: item.id, peak, seconds: pcm.length / rate, played: false };
    const play = () => {
      const ctx = engine.getAudioContext();
      if (!ctx || !lib.previewEnabled || !lib.lastAudition || lib.lastAudition.id !== item.id) return;
      const buf = ctx.createBuffer(1, pcm.length, rate);
      buf.getChannelData(0).set(pcm);
      const src = ctx.createBufferSource();
      const gain = ctx.createGain();
      gain.gain.value = 0.5;
      src.buffer = buf;
      src.connect(gain).connect(ctx.destination);
      src.start();
      auditionNode = src;
      lib.lastAudition.played = true;
    };
    if (!lib.previewEnabled) return;
    const started = engine.getAudioContext() ? Promise.resolve() : engine.ensureRunning();
    Promise.resolve(started).then(play, () => {});
  }

  function fail(slot, kind, err, o) {
    slot.state = err && err.kind === 'missing' ? 'missing' : 'offline';
    slot.error = err && err.message ? err.message : String(err);
    if (kind === 'wt') engine.setContentWavetable(o, _cpFallbackTable());
    else engine.setUserSamplePcm(o, new Float32Array(64), 32000);
  }

  // What a missing or unreachable item does: the wavetable slot falls back to a plain sine-to-saw
  // table, the sample slot goes silent, the patch keeps its reference and the label says why.
  async function loadSlot(o, kind, id, opts) {
    const slot = slots[o][kind];
    const token = ++slot.token;
    slot.name = (opts && opts.name) || (slot.id === id ? slot.name : '');
    slot.id = id;
    slot.error = '';
    if (!id) {
      slot.state = 'none';
      slot.name = '';
      notify();
      return true;
    }
    slot.state = 'loading';
    notify();
    try {
      const { pack, item } = await resolve(id);
      if (token !== slot.token) return false;
      slot.name = item.name;
      if ((pack.kind === 'wavetable') !== (kind === 'wt')) throw new _CpError('missing', `Item ${id} is not a ${kind === 'wt' ? 'wavetable' : 'sample'}`);
      const audio = await loadAudio(pack, item);
      if (token !== slot.token) return false;
      if (kind === 'wt') engine.setContentWavetable(o, _cpToEngineTable(audio.pcm, item.frames, item.frameLength));
      else engine.setUserSamplePcm(o, audio.pcm, audio.sampleRate);
      slot.state = 'ok';
      if (opts && opts.audition) audition(pack.kind, item, audio);
      notify();
      return true;
    } catch (err) {
      if (token !== slot.token) return false;
      fail(slot, kind, err, o);
      notify();
      return false;
    }
  }

  function selectWavetable(o, item, opts) {
    engine.pushUndo();
    selecting++;
    slots[o].wt.token++;
    engine.setParam(pId(o, 10), item.id, false);
    engine.setParam(oscId(o, 1), 0, false);
    engine.setParam(oscId(o, 2), 9 + o, false);
    engine.setParam(oscId(o, 0), 1, false);
    selecting--;
    return loadSlot(o, 'wt', item.id, { ...opts, name: item.name });
  }

  function selectSample(o, item, opts) {
    engine.pushUndo();
    selecting++;
    slots[o].smp.token++;
    engine.setParam(pId(o, 11), item.id, false);
    const mode = Math.round(engine.getParam(oscId(o, 1)));
    if (mode !== 1 && mode !== 2) engine.setParam(oscId(o, 1), 1, false);
    engine.setParam(oscId(o, 2), 4 + o, false);
    engine.setParam(oscId(o, 0), 1, false);
    const tempo = item.bpm ? 1 : 0;
    const vals = [0, 1, item.loop ? 2 : 1, 0, 1, 0, item.tonal ? 1 : 0, item.root == null ? 60 : item.root, tempo, item.bpm || 0];
    for (let k = 0; k < vals.length; k++) engine.setParam(pId(o, k), vals[k], false);
    selecting--;
    return loadSlot(o, 'smp', item.id, { ...opts, name: item.name });
  }

  function selectFactory(o, kind, bank) {
    engine.pushUndo();
    if (kind === 'wavetable') {
      engine.setParam(oscId(o, 1), 0, false);
      engine.setParam(pId(o, 10), 0, false);
    } else {
      const mode = Math.round(engine.getParam(oscId(o, 1)));
      if (mode !== 1 && mode !== 2) engine.setParam(oscId(o, 1), 1, false);
      if (bank < 4 || bank !== 4 + o) engine.setParam(pId(o, 11), 0, false);
      if (bank < 4) engine.setParam(pId(o, 2), 0, false);
    }
    engine.setParam(oscId(o, 2), bank, false);
    reconcile();
  }

  function factoryEntries(o, kind) {
    if (kind === 'wavetable') {
      return WT_BANK_NAMES.slice(0, 9).map((name, bank) => ({ factory: true, bank, name, category: bank === 8 ? 'User' : 'Built-in' }));
    }
    const list = SAMPLE_BANK_NAMES.slice(0, 4).map((name, bank) => ({ factory: true, bank, name, category: 'Built-in' }));
    if (engine.getUserSample(o) && !Math.round(engine.getParam(pId(o, 11)))) {
      list.push({ factory: true, bank: 4 + o, name: `User ${o + 1}`, category: 'User' });
    }
    return list;
  }

  // Factory sources first, then every pack item of that kind ('wavetable' or 'sample', which includes loops)
  function entries(o, kind) {
    const out = factoryEntries(o, kind).map((e) => ({ ...e, pack: { id: 0, slug: 'factory', name: 'Factory', kind } }));
    listed.forEach((man) => {
      if ((man.kind === 'wavetable') !== (kind === 'wavetable')) return;
      for (let i = 0; i < man.items.length; i++) out.push({ ...man.items[i], pack: man });
    });
    return out;
  }

  async function ensureListed() {
    const all = await loadAll();
    listed = all.slice().sort((x, y) => x.id - y.id);
  }

  function kindOf(o) {
    const mode = Math.round(engine.getParam(oscId(o, 1)));
    return mode === 1 || mode === 2 || mode === 4 ? 'sample' : 'wavetable';
  }

  function currentKey(o, kind) {
    const bank = Math.round(engine.getParam(oscId(o, 2)));
    if (kind === 'wavetable') {
      const id = Math.round(engine.getParam(pId(o, 10)));
      return bank === 9 + o && id ? `i${id}` : `f${Math.min(bank, 8)}`;
    }
    const id = Math.round(engine.getParam(pId(o, 11)));
    return bank === 4 + o && id ? `i${id}` : `f${bank}`;
  }

  const keyOf = (e) => (e.factory ? `f${e.bank}` : `i${e.id}`);

  function select(o, kind, entry, opts) {
    if (entry.factory) {
      selectFactory(o, kind, entry.bank);
      return Promise.resolve(true);
    }
    return kind === 'wavetable' ? selectWavetable(o, entry, opts) : selectSample(o, entry, opts);
  }

  async function step(o, dir) {
    const kind = kindOf(o);
    try {
      await ensureListed();
    } catch (_) {}
    const list = entries(o, kind);
    const cur = currentKey(o, kind);
    let idx = list.findIndex((e) => keyOf(e) === cur);
    if (idx < 0) idx = dir > 0 ? -1 : 0;
    const next = list[(idx + dir + list.length) % list.length];
    await select(o, kind, next, { audition: false });
    return next;
  }

  function label(o) {
    const kind = kindOf(o);
    const bank = Math.round(engine.getParam(oscId(o, 2)));
    const key = currentKey(o, kind);
    if (key[0] === 'f') {
      const names = kind === 'wavetable' ? WT_BANK_NAMES : SAMPLE_BANK_NAMES;
      const name = kind === 'wavetable' && bank > 8 ? `Pack ${'ABC'[bank - 9] || ''}` : names[bank] || `Bank ${bank}`;
      return { text: name, state: 'ok', kind };
    }
    const slot = slots[o][kind === 'wavetable' ? 'wt' : 'smp'];
    const name = slot.name || `#${slot.id || key.slice(1)}`;
    if (slot.state === 'loading') return { text: `Loading ${name}…`, state: 'loading', kind };
    if (slot.state === 'missing') return { text: `Missing: ${name}`, state: 'missing', kind };
    if (slot.state === 'offline') return { text: `Offline: ${name}`, state: 'offline', kind };
    return { text: name, state: 'ok', kind };
  }

  // Bring the engine slots in line with the patch (after load, preset, undo, INIT)
  function reconcile() {
    if (selecting || !engine.supportsUserAudio || !engine.supportsUserAudio()) return;
    for (let o = 0; o < 3; o++) {
      const wt = Math.round(engine.getParam(pId(o, 10)));
      const smp = Math.round(engine.getParam(pId(o, 11)));
      if (wt !== slots[o].wt.id) loadSlot(o, 'wt', wt);
      if (smp !== slots[o].smp.id) loadSlot(o, 'smp', smp);
    }
  }

  function retry() {
    for (let o = 0; o < 3; o++) {
      ['wt', 'smp'].forEach((kind) => {
        const s = slots[o][kind];
        if (s.id && (s.state === 'offline' || s.state === 'missing')) loadSlot(o, kind, s.id);
      });
    }
  }

  engine.on('refresh', reconcile);
  engine.on('preset', reconcile);
  engine.on('param', (id) => {
    if (id >= _CP_PARAM_BASE && id < _CP_PARAM_BASE + 3 * _CP_PARAM_STRIDE && (id - _CP_PARAM_BASE) % _CP_PARAM_STRIDE >= 10) reconcile();
  });
  if (typeof window !== 'undefined') window.addEventListener('online', retry);

  Object.assign(lib, {
    on: (fn) => {
      listeners.add(fn);
      return () => listeners.delete(fn);
    },
    loadIndex,
    loadAll,
    ensureListed,
    resolve,
    loadAudio,
    entries,
    select,
    step,
    label,
    kindOf,
    currentKey,
    keyOf,
    reconcile,
    retry,
    stopAudition,
    slotState: (o, kind) => ({ id: slots[o][kind].id, state: slots[o][kind].state, name: slots[o][kind].name, error: slots[o][kind].error || '' }),
  });
  return lib;
}

// Serum-style browser: pack -> category -> item, search, tap to load and audition
export function openContentBrowser(lib, engine, o, onClose) {
  const kind = lib.kindOf(o);
  const overlay = document.createElement('div');
  overlay.className = 'cpb-overlay';
  overlay.setAttribute('role', 'dialog');
  overlay.setAttribute('aria-label', 'Content browser');
  const panel = document.createElement('div');
  panel.className = 'cpb-panel';
  overlay.appendChild(panel);

  const el = (tag, cls, text) => {
    const n = document.createElement(tag);
    if (cls) n.className = cls;
    if (text != null) n.textContent = text;
    return n;
  };
  const btn = (cls, text, title) => {
    const b = el('button', cls, text);
    b.type = 'button';
    if (title) {
      b.title = title;
      b.setAttribute('aria-label', title);
    }
    return b;
  };

  const head = el('div', 'cpb-head');
  head.appendChild(el('span', 'cpb-title', `OSC ${'ABC'[o]} · ${kind === 'wavetable' ? 'WAVETABLES' : 'SAMPLES & LOOPS'}`));
  const previewBtn = btn('cpb-btn cpb-preview', 'PREVIEW', 'Play each item when it is tapped');
  const prevBtn = btn('cpb-btn cpb-step', '‹', 'Previous item');
  const nextBtn = btn('cpb-btn cpb-step', '›', 'Next item');
  const closeBtn = btn('cpb-btn cpb-close', 'DONE', 'Close the browser');
  head.appendChild(previewBtn);
  head.appendChild(prevBtn);
  head.appendChild(nextBtn);
  head.appendChild(closeBtn);
  panel.appendChild(head);

  const search = el('input', 'cpb-search');
  search.type = 'search';
  search.placeholder = 'Search all packs';
  search.setAttribute('aria-label', 'Search content');
  search.autocapitalize = 'off';
  search.autocomplete = 'off';
  search.spellcheck = false;
  panel.appendChild(search);

  const cols = el('div', 'cpb-cols');
  const packCol = el('div', 'cpb-col cpb-packs');
  const catCol = el('div', 'cpb-col cpb-cats');
  const itemCol = el('div', 'cpb-col cpb-items');
  cols.appendChild(packCol);
  cols.appendChild(catCol);
  cols.appendChild(itemCol);
  panel.appendChild(cols);
  const foot = el('div', 'cpb-foot');
  panel.appendChild(foot);

  let all = lib.entries(o, kind);
  let packSlug = null;
  let category = null;
  let loadError = '';

  const currentEntry = () => {
    const key = lib.currentKey(o, kind);
    return all.find((e) => lib.keyOf(e) === key) || null;
  };

  const meta = (e) => {
    if (e.factory) return e.category;
    if (kind === 'wavetable') return `${e.frames} frames`;
    const secs = e.length && e.sampleRate ? `${(e.length / e.sampleRate).toFixed(1)}s` : '';
    if (e.bpm) return `${e.bpm} BPM · ${e.bars} bars`;
    return [e.tonal && e.root != null ? contentNoteName(e.root) : '', e.loop ? 'loop' : '', secs].filter(Boolean).join(' · ');
  };

  function render() {
    const q = search.value.trim().toLowerCase();
    const cur = currentEntry();
    const curKey = cur ? lib.keyOf(cur) : '';
    const packs = [];
    all.forEach((e) => {
      if (!packs.some((p) => p.slug === e.pack.slug)) packs.push(e.pack);
    });
    if (!packSlug || !packs.some((p) => p.slug === packSlug)) packSlug = cur ? cur.pack.slug : packs[0].slug;

    packCol.textContent = '';
    packs.forEach((p) => {
      const count = all.filter((e) => e.pack.slug === p.slug).length;
      const b = btn('cpb-chip' + (p.slug === packSlug && !q ? ' is-active' : ''), `${p.name}`);
      b.dataset.pack = p.slug;
      b.appendChild(el('span', 'cpb-count', String(count)));
      b.addEventListener('click', () => {
        packSlug = p.slug;
        category = null;
        search.value = '';
        render();
      });
      packCol.appendChild(b);
    });

    const inPack = all.filter((e) => e.pack.slug === packSlug);
    const cats = [];
    inPack.forEach((e) => {
      if (!cats.includes(e.category)) cats.push(e.category);
    });
    if (category && !cats.includes(category)) category = null;
    catCol.textContent = '';
    catCol.classList.toggle('is-hidden', !!q);
    [null].concat(cats).forEach((c) => {
      const b = btn('cpb-chip' + (c === category ? ' is-active' : ''), c == null ? 'All' : c);
      b.dataset.cat = c == null ? '' : c;
      b.addEventListener('click', () => {
        category = c;
        render();
      });
      catCol.appendChild(b);
    });

    const shown = q
      ? all.filter((e) => `${e.name} ${e.category} ${e.pack.name}`.toLowerCase().includes(q))
      : inPack.filter((e) => category == null || e.category === category);
    itemCol.textContent = '';
    if (!shown.length) itemCol.appendChild(el('div', 'cpb-empty', q ? `Nothing matches "${search.value.trim()}"` : 'No items'));
    shown.forEach((e) => {
      const key = lib.keyOf(e);
      const row = btn('cpb-item' + (key === curKey ? ' is-active' : ''), '');
      row.dataset.key = key;
      row.appendChild(el('span', 'cpb-item-name', e.name));
      row.appendChild(el('span', 'cpb-item-meta', (q ? `${e.pack.name} · ` : '') + meta(e)));
      row.addEventListener('click', () => {
        const done = lib.select(o, kind, e, { audition: true });
        render();
        Promise.resolve(done).then(render);
      });
      itemCol.appendChild(row);
    });
    const active = itemCol.querySelector('.cpb-item.is-active');
    if (active && render.scrollToActive) {
      render.scrollToActive = false;
      active.scrollIntoView({ block: 'center' });
    }

    const pack = packs.find((p) => p.slug === packSlug);
    const lab = lib.label(o);
    foot.textContent = '';
    foot.classList.toggle('is-error', lab.state === 'missing' || lab.state === 'offline' || !!loadError);
    let line = loadError || lab.text;
    if (!loadError && lab.state === 'ok' && pack && pack.id) line = `${lab.text} · ${pack.name}: ${pack.licence}, ${pack.source === 'original' ? 'original content' : pack.source.replace('https://', '')}`;
    foot.appendChild(el('span', 'cpb-foot-text', line));
    previewBtn.classList.toggle('is-active', lib.previewEnabled);
    previewBtn.setAttribute('aria-pressed', lib.previewEnabled ? 'true' : 'false');
  }

  const close = () => {
    lib.stopAudition();
    off();
    overlay.remove();
    document.removeEventListener('keydown', onKey, true);
    if (onClose) onClose();
  };
  const onKey = (e) => {
    if (e.key === 'Escape') {
      e.stopPropagation();
      close();
    }
  };
  const stepBy = (dir) => {
    lib.step(o, dir).then((next) => {
      if (next && next.pack) {
        packSlug = next.pack.slug;
        category = null;
        search.value = '';
      }
      render.scrollToActive = true;
      render();
    });
  };
  const off = lib.on(render);
  search.addEventListener('input', render);
  closeBtn.addEventListener('click', close);
  prevBtn.addEventListener('click', () => stepBy(-1));
  nextBtn.addEventListener('click', () => stepBy(1));
  previewBtn.addEventListener('click', () => {
    lib.previewEnabled = !lib.previewEnabled;
    if (!lib.previewEnabled) lib.stopAudition();
    render();
  });
  overlay.addEventListener('pointerdown', (e) => {
    if (e.target === overlay) close();
  });
  document.addEventListener('keydown', onKey, true);
  document.body.appendChild(overlay);
  render.scrollToActive = true;
  render();

  itemCol.appendChild(el('div', 'cpb-empty cpb-loading', 'Loading packs…'));
  lib.ensureListed().then(
    () => {
      all = lib.entries(o, kind);
      const cur = currentEntry();
      packSlug = cur ? cur.pack.slug : (all.find((e) => !e.factory) || all[0]).pack.slug;
      render.scrollToActive = true;
      render();
    },
    (err) => {
      loadError = `Packs are unavailable (${err && err.kind === 'missing' ? 'not found' : 'offline'}): only the built-in sources are listed`;
      render();
    }
  );
  return { close, overlay };
}
