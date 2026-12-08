// User content import: wavetables from audio or images, samples, noises, LFO shapes, tunings, MIDI
// clips, presets, folders and zips, by picker or by drop on the page. The engine
// (crates/formats/src/assets) reads, routes and reports each file; this module reads the bytes, keeps
// what came back in the matching library (device file store) and shows the report.

import { openSheet } from './ui-shell.js';
import { PARAM_ID } from './params.js';
import { storeWritePcm, storeReadPcm, storeWriteJson, storeReadJson, storeRemoveFile, storeWriteBytes, storeReadBytes } from './file-store.js';
import { storeImportedItem } from './ref-preset-import.js';

// Where audio goes (the engine's Target codes).
export const ASSET_TARGET = Object.freeze({ PAGE: 0, WAVETABLE: 1, SAMPLE: 2, NOISE: 3 });

// [engine mode code, label, hint] (crates/formats/src/assets/wavetable.rs Mode::from_code)
export const WT_IMPORT_MODES = Object.freeze([
  [0, 'Auto', 'Wavetable files keep their frame size, short files are one cycle, others use a constant frame size'],
  [1, 'Constant frame size (pitch average)', 'Steady-pitch sounds such as synth one-shots: try this first'],
  [2, 'Dynamic pitch: zero snap', 'Simple sounds with pitch bends or vibrato'],
  [3, 'Dynamic pitch: follow', 'Complex sounds with bends, vibrato, chorus or background noise'],
  [4, 'Frequency estimation', 'Clearly pitched sounds, aligned to the nearest note'],
  [5, 'FFT 256', 'Spectral frames: drum loops, speech, textures'],
  [6, 'FFT 512', 'Spectral frames: drum loops, speech, textures'],
  [7, 'FFT 1024', 'Spectral frames with finer frequency detail'],
  [8, 'FFT 2048', 'Spectral frames with the finest frequency detail'],
  [9, 'Single cycle', 'A file is one cycle; several files make one table, one frame each'],
  [10, 'Split at…', 'Type a cycle length: 32 to 9999 samples, or a note name such as C1'],
]);
export const WT_MODE_SPLIT = 10;

export const ASSET_ACCEPT = Object.freeze({
  audio: 'audio/*,.wav,.aif,.aiff,.aifc,.flac,.zip',
  instrument: '.sfz,.sfzh,.wav,.aif,.aiff,.aifc,.flac,.zip',
  table: 'audio/*,image/png,.wav,.aif,.aiff,.aifc,.flac,.png,.txt,.zip',
});

const _AI_LIBS = {
  wavetable: { dir: 'user-tables/', base: 900000, max: 949999 },
  sample: { dir: 'user-samples/', base: 950000, max: 999999 },
  noise: { dir: 'user-noises/', base: 0, max: 1e9 },
  instrument: { dir: 'user-instruments/', base: 0, max: 1e9 },
};
const _AI_NOISE_KEY = 'bass-synth-noise-sample-v1';
const _AI_TUNING_KEY = 'bass-synth-tuning-v1';
const _AI_MAX_DROP_FILES = 4096;
const _aiLists = new Map();
const _aiListeners = new Set();
const _aiHandlers = {};

const _aiMsg = (err) => String((err && err.message) || err).slice(0, 160);

function _aiNotify(kind) {
  _aiListeners.forEach((fn) => {
    try {
      fn(kind);
    } catch (_) { /* a listener's failure does not stop the others */ }
  });
}

// fn(kind) after a library, the noise or the tuning changed.
export function onAssetChange(fn) {
  _aiListeners.add(fn);
  return () => _aiListeners.delete(fn);
}

// Places that take imported items: 'wavetable' (osc, entry), 'sample' (osc, entry), 'midi' (bytes, name), 'refresh' ().
export function setAssetHandler(kind, fn) {
  _aiHandlers[kind] = fn;
}

// The stored list of a library ('wavetable', 'sample' or 'noise'): [{ id, name, category, ... }].
export function userLibrary(kind) {
  const lib = _AI_LIBS[kind];
  if (!lib) return Promise.resolve([]);
  if (!_aiLists.has(kind)) {
    const read = storeReadJson(lib.dir + 'index', [])
      .then((l) => (Array.isArray(l) ? l.filter((e) => e && Number.isFinite(e.id) && typeof e.name === 'string') : []))
      .catch(() => []);
    _aiLists.set(kind, read);
  }
  return _aiLists.get(kind);
}

async function _aiSaveList(kind, list) {
  _aiLists.set(kind, Promise.resolve(list));
  await storeWriteJson(_AI_LIBS[kind].dir + 'index', list);
  _aiNotify(kind);
}

async function _aiAdd(kind, entry, chans, rate) {
  const lib = _AI_LIBS[kind];
  const list = (await userLibrary(kind)).slice();
  const id = list.reduce((m, e) => Math.max(m, e.id), lib.base) + 1;
  if (id > lib.max) throw new Error('The library is full: remove some items first');
  await storeWritePcm(`${lib.dir}${id}`, chans, rate);
  list.push({ ...entry, id });
  await _aiSaveList(kind, list);
  return id;
}

export async function removeUserItem(kind, id) {
  const lib = _AI_LIBS[kind];
  if (!lib) return;
  const all = await userLibrary(kind);
  const gone = all.find((e) => e.id === id);
  const list = all.filter((e) => e.id !== id);
  await storeRemoveFile(`${lib.dir}${id}`).catch(() => {});
  if (kind === 'instrument' && gone) {
    await storeRemoveFile(`${lib.dir}${id}.zones`).catch(() => {});
    for (let k = 0; k < (gone.samples || []).length; k++) await storeRemoveFile(`${lib.dir}${id}.${k}`).catch(() => {});
  }
  await _aiSaveList(kind, list);
}

// { chans, rate } of a stored item, or null.
export function readUserPcm(kind, id) {
  const lib = _AI_LIBS[kind];
  return lib ? storeReadPcm(`${lib.dir}${id}`) : Promise.resolve(null);
}

// Pack item ids from 900000 are imported tables (to 949999) and samples (from 950000).
export function isUserItemId(id) {
  return Number(id) >= _AI_LIBS.wavetable.base;
}

export function userItemKind(id) {
  return Number(id) >= _AI_LIBS.sample.base ? 'sample' : 'wavetable';
}

// The imported tables and samples as content packs for the oscillator browser.
export async function userPacks() {
  const [tables, samples] = await Promise.all([userLibrary('wavetable'), userLibrary('sample')]);
  const pack = (id, slug, kind, items) => ({ id, slug, kind, items, name: 'User imports', user: true, licence: 'your own files', source: 'imported' });
  return [
    pack(900, 'user-tables', 'wavetable', tables.map((e) => ({ id: e.id, name: e.name, category: e.category || 'Imported', frames: 16, frameLength: 1024 }))),
    pack(950, 'user-samples', 'sample', samples.map((e) => ({ id: e.id, name: e.name, category: e.category || 'Imported', tonal: true, root: e.root, loop: false, length: e.frames, sampleRate: e.rate }))),
  ];
}

// --- Noise sample and tuning: per device, restored at start ---
export function currentNoiseId() {
  try {
    return Number(globalThis.localStorage.getItem(_AI_NOISE_KEY)) || 0;
  } catch (_) {
    return 0;
  }
}

export async function selectNoise(engine, id) {
  const r = await readUserPcm('noise', id);
  if (!r || !r.chans.length || !engine.loadNoiseSample(r.chans, r.rate)) return false;
  const entry = (await userLibrary('noise')).find((e) => e.id === id);
  if (entry) engine.nameAsset('noise', entry.name);
  try {
    globalThis.localStorage.setItem(_AI_NOISE_KEY, String(id));
  } catch (_) { /* the noise still plays */ }
  _aiNotify('noise');
  return true;
}

// Selects a stored noise and switches the NOISE oscillator to its Sample type.
export async function useNoise(engine, id) {
  if (!(await selectNoise(engine, id))) return false;
  engine.pushUndo();
  if (Math.round(engine.getParam(PARAM_ID.NOISE_TYPE)) !== 4) engine.setParam(PARAM_ID.NOISE_PITCH, 0.5, false);
  engine.setParam(PARAM_ID.NOISE_TYPE, 4, false);
  engine.setParam(PARAM_ID.NOISE_ENABLED, 1, false);
  return true;
}

export function currentTuning() {
  try {
    const t = JSON.parse(globalThis.localStorage.getItem(_AI_TUNING_KEY) || 'null');
    return t && Array.isArray(t.offsets) && t.offsets.length >= 128 ? t : null;
  } catch (_) {
    return null;
  }
}

// rec: { name, offsets } or null for equal temperament.
export function useTuning(engine, rec) {
  engine.setTuning(rec ? rec.offsets : null);
  if (rec) engine.nameAsset('tun', rec.name || 'Tuning');
  try {
    if (rec) globalThis.localStorage.setItem(_AI_TUNING_KEY, JSON.stringify({ name: rec.name, offsets: Array.from(rec.offsets) }));
    else globalThis.localStorage.removeItem(_AI_TUNING_KEY);
  } catch (_) { /* the tuning still applies */ }
  _aiNotify('tuning');
}

// --- Multisample instruments: stored per device, loaded into an oscillator a chunk at a time ---
const _AI_CHUNK = 32768;
let _aiInst = null;
const _aiLoading = new Map();

// The imported instruments as a "User imports" pack: [{ id, name, category, zones, samples, ... }].
export async function userInstrumentPack() {
  const items = (await userLibrary('instrument')).filter((e) => e.complete);
  return { id: 980, slug: 'user-instruments', kind: 'instrument', name: 'User imports', user: true, licence: 'your own files', source: 'imported', items };
}

async function _aiInstrumentHead(info, zones) {
  const lib = _AI_LIBS.instrument;
  const list = (await userLibrary('instrument')).slice();
  const same = list.find((e) => e.hash === info.hash && e.complete);
  const result = { ...info, stored: { kind: 'instrument', id: same ? same.id : 0 } };
  if (same) {
    _aiInst = null;
    result.notes = [...(info.notes || []), 'already imported on this device: the stored copy is used'];
    return result;
  }
  const id = list.reduce((m, e) => Math.max(m, e.id), lib.base) + 1;
  await storeWritePcm(`${lib.dir}${id}.zones`, [zones], 0);
  const entry = { id, name: info.name, category: info.category, hash: info.hash, zones: info.zones, bytes: info.bytes, seconds: info.seconds, samples: [], complete: false };
  list.push(entry);
  await _aiSaveList('instrument', list);
  result.stored.id = id;
  _aiInst = { info, entry, metas: [], result };
  if (!info.samples) await _aiInstrumentDone();
  return result;
}

async function _aiInstrumentDone() {
  const run = _aiInst;
  _aiInst = null;
  const list = (await userLibrary('instrument')).map((e) => (e.id === run.entry.id ? { ...run.entry, samples: run.metas, complete: true } : e));
  await _aiSaveList('instrument', list);
}

// One sample of the instrument being stored: 16-bit where the source was, else float.
async function _aiInstrumentSample(info, pcm) {
  const run = _aiInst;
  if (!run || info.instrument !== run.info.hash) return;
  const meta = { rate: info.rate, channels: info.channels, frames: info.frames, int16: !!info.int16 };
  if (info.error || !pcm) {
    meta.frames = 0;
    run.result.dropped = [...(run.result.dropped || []), `${info.path}: ${info.error || 'not read'}`];
  } else {
    const data = meta.int16 ? Int16Array.from(pcm, (v) => Math.max(-32768, Math.min(32767, Math.round(v * 32768)))) : pcm;
    await storeWriteBytes(`${_AI_LIBS.instrument.dir}${run.entry.id}.${info.index}`, data);
  }
  run.metas[info.index] = meta;
  if (info.index + 1 >= info.of) await _aiInstrumentDone();
}

// Loading progress of the instrument of oscillator `osc` (0..1), or null when none is loading.
export function instrumentProgress(osc) {
  return _aiLoading.has(osc) ? _aiLoading.get(osc) : null;
}

// Loads a stored instrument into oscillator `osc` and switches it to Multisample: the zone table at
// once, then each sample in chunks, one message each, so the audio thread never copies much at a
// time; zones play as their samples complete. Resolves with what was left out.
export async function useInstrument(engine, osc, id) {
  const lib = _AI_LIBS.instrument;
  const entry = (await userLibrary('instrument')).find((e) => e.id === id && e.complete);
  if (!entry) return false;
  const z = await storeReadPcm(`${lib.dir}${id}.zones`);
  if (!z || !z.chans.length) return false;
  const left = [];
  _aiLoading.set(osc, 0);
  _aiNotify('instrument-progress');
  try {
    await engine.msBegin(osc, z.chans[0], entry.samples.length, entry.hash, entry.name);
    engine.setParam(PARAM_ID.OSC_A_MODE + 20 * osc, 4, false);
    const total = entry.samples.reduce((a, m) => a + (m.frames || 0) * (m.channels || 1), 0) || 1;
    let done = 0;
    for (let k = 0; k < entry.samples.length; k++) {
      const m = entry.samples[k];
      if (!m || !m.frames) continue;
      const buf = await storeReadBytes(`${lib.dir}${id}.${k}`);
      if (!buf || !(await engine.msSampleBegin(osc, k, m.frames, m.channels, m.rate, m.int16))) {
        left.push(k);
        done += m.frames * m.channels;
        continue;
      }
      const src = m.int16 ? new Int16Array(buf) : new Float32Array(buf);
      const step = _AI_CHUNK - (_AI_CHUNK % m.channels);
      for (let at = 0; at < src.length; at += step) {
        const part = src.subarray(at, at + step);
        await engine.msSampleData(osc, k, at / m.channels, m.int16 ? Float32Array.from(part, (v) => v / 32768) : part);
        done += part.length;
        _aiLoading.set(osc, done / total);
        _aiNotify('instrument-progress');
      }
    }
  } finally {
    _aiLoading.delete(osc);
    _aiNotify('instrument-progress');
  }
  return { left };
}

// Resolvers other modules register for asset kinds they own (e.g. 'impulse'): fn(engine, entry) -> bool.
const _aiResolvers = {};
export function registerAssetResolver(kind, fn) {
  _aiResolvers[kind] = fn;
}

const _AI_FALLBACK = {
  instrument: 'the built-in multisample banks play instead',
  noise: 'the NOISE Sample type is silent',
  wavetable: 'a saw table plays instead',
  tuning: 'equal temperament',
  impulse: 'the module passes the signal dry',
};

async function _aiFind(kind, ref) {
  const list = await userLibrary(kind);
  return list.find((e) => e.hash === ref.hash && e.complete !== false) || list.find((e) => !e.hash && e.name === ref.name) || null;
}

// After a patch loads: every asset it names by hash that the engine does not hold is looked up in the
// device store and loaded; what is not there stays missing and is listed by name. Resolves with those.
export async function resolvePatchAssets(engine) {
  const missing = (await engine.assetReport()).filter((r) => r.state === 'missing');
  const still = [];
  for (const r of missing) {
    let ok = false;
    try {
      if (r.kind === 'instrument') {
        const e = await _aiFind('instrument', r);
        if (e) ok = !!(await useInstrument(engine, Number(r.slot.slice(2)), e.id));
      } else if (r.kind === 'noise') {
        const e = await _aiFind('noise', r);
        if (e) ok = await selectNoise(engine, e.id);
      } else if (r.kind === 'wavetable') {
        const s = Number(r.slot.slice(2));
        const e = await _aiFind('wavetable', r);
        if (e && s === 0) {
          const p = await readUserPcm('wavetable', e.id);
          if (p && p.chans.length) {
            engine.setUserWavetable(p.chans[0]);
            ok = true;
          }
        } else if (e && _aiHandlers.wavetable) {
          await _aiHandlers.wavetable(s - 1, { id: e.id, name: e.name, category: e.category, frames: 16, frameLength: 1024 });
          ok = true;
        }
      } else if (_aiResolvers[r.kind]) {
        ok = !!(await _aiResolvers[r.kind](engine, r));
      }
    } catch (_) {
      ok = false;
    }
    if (ok) engine.nameAsset(r.slot, r.name);
    else still.push(r);
  }
  if (still.length) {
    const box = document.createElement('div');
    box.className = 'rpi-report';
    const head = document.createElement('div');
    head.className = 'rpi-stat';
    head.textContent = 'This patch names imported files this device does not have. Import them (same files) and load the patch again.';
    box.appendChild(head);
    for (const r of still) {
      const line = document.createElement('div');
      line.className = 'rpi-stat is-error';
      line.textContent = `${r.name} (${r.kind}): missing, ${_AI_FALLBACK[r.kind] || 'nothing plays in its place'}`;
      box.appendChild(line);
    }
    openSheet({ title: 'MISSING ASSETS', content: box });
  }
  return still;
}

// After a patch file export that is not self-contained: what the file needs from the device it is loaded on.
export function showPatchNeeds(needs) {
  const box = document.createElement('div');
  box.className = 'rpi-report';
  const head = document.createElement('div');
  head.className = 'rpi-stat';
  head.textContent = 'This patch file is not self-contained: it names these imported files by content, and the device that loads it needs them imported too.';
  box.appendChild(head);
  for (const n of needs || []) {
    const line = document.createElement('div');
    line.className = 'rpi-stat';
    line.textContent = `${n.name} (${n.kind})`;
    box.appendChild(line);
  }
  openSheet({ title: 'PATCH FILE SAVED', content: box });
}

// --- Picking and dropping files ---
let _aiInput = null;

// Resolves with the picked File objects ([] when cancelled where the browser says so).
export function pickFiles({ accept = '', multiple = true, folder = false } = {}) {
  return new Promise((resolve) => {
    if (_aiInput) _aiInput.remove();
    const input = document.createElement('input');
    input.type = 'file';
    input.multiple = multiple;
    if (folder) input.webkitdirectory = true;
    if (accept) input.accept = accept;
    input.className = 'rpi-input';
    input.hidden = true;
    input.setAttribute('aria-hidden', 'true');
    // The input stays in the page: mobile browsers can drop the result of a detached one
    document.body.appendChild(input);
    _aiInput = input;
    input.addEventListener('change', () => resolve(Array.from(input.files || [])), { once: true });
    input.addEventListener('cancel', () => resolve([]), { once: true });
    input.click();
  });
}

function _aiEntryFiles(entry, prefix, out) {
  return new Promise((resolve) => {
    if (out.length >= _AI_MAX_DROP_FILES) {
      resolve();
    } else if (entry.isFile) {
      entry.file(
        (file) => {
          out.push({ file, path: prefix + file.name });
          resolve();
        },
        () => resolve()
      );
    } else if (entry.isDirectory) {
      const reader = entry.createReader();
      const all = [];
      const more = () =>
        reader.readEntries(
          async (batch) => {
            if (batch.length) {
              all.push(...batch);
              more();
              return;
            }
            for (const child of all) await _aiEntryFiles(child, `${prefix}${entry.name}/`, out);
            resolve();
          },
          () => resolve()
        );
      more();
    } else {
      resolve();
    }
  });
}

// Dropped files and folders (with their paths); call from the drop handler itself.
export function droppedFiles(dt) {
  const entries = Array.from((dt && dt.items) || [])
    .map((it) => (it.kind === 'file' && typeof it.webkitGetAsEntry === 'function' ? it.webkitGetAsEntry() : null))
    .filter(Boolean);
  const plain = Array.from((dt && dt.files) || []);
  if (!entries.length) return Promise.resolve(plain.map((file) => ({ file, path: file.name })));
  return (async () => {
    const out = [];
    for (const e of entries) await _aiEntryFiles(e, '', out);
    return out;
  })();
}

// --- Running an import ---
const _aiItem = (f) => (f && f.file ? f : { file: f, path: (f && (f.webkitRelativePath || f.name)) || '' });
const _aiIsText = (it) => /\.txt$/i.test(it.path);

async function _aiStore(engine, item) {
  const { info, bufs } = item;
  try {
    switch (info.kind) {
      case 'instrument':
        return await _aiInstrumentHead(info, bufs[0]);
      case 'instrument-sample':
        await _aiInstrumentSample(info, bufs[0]);
        return null;
      case 'wavetable': {
        const id = await _aiAdd('wavetable', { name: info.name, category: info.category, frames: info.frames, mode: info.mode, hash: info.hash }, [bufs[0]], 44100);
        return { ...info, stored: { kind: 'wavetable', id } };
      }
      case 'sample': {
        const entry = { name: info.name, category: info.category, root: info.root, rate: info.rate, frames: bufs[0].length };
        const id = await _aiAdd('sample', entry, [bufs[0]], info.rate);
        return { ...info, stored: { kind: 'sample', id, root: info.root } };
      }
      case 'noise': {
        const entry = { name: info.name, category: info.category, rate: info.rate, channels: info.channels, hash: info.hash };
        const id = await _aiAdd('noise', entry, bufs.slice(0, 2), info.rate);
        return { ...info, stored: { kind: 'noise', id } };
      }
      case 'tuning':
        return { ...info, stored: { kind: 'tuning', offsets: bufs[0] } };
      case 'midi':
        return { ...info, stored: { kind: 'midi', bytes: item.bytes } };
      case 'error':
        return { ...info };
      default: {
        // Presets, LFO shapes and errors: the preset importer's storage and report fields
        const tables = info.kind === 'preset' ? new TextDecoder().decode(item.bytes) : '';
        const r = await storeImportedItem(engine, { info, patch: item.patch, bufs, tables });
        return { ...r, kind: r.error ? 'error' : info.kind, code: info.code };
      }
    }
  } catch (err) {
    return { ...info, kind: 'error', error: _aiMsg(err) };
  }
}

// files: File objects or { file, path }. opts: { target, osc, mode, split } (ASSET_TARGET, WT_IMPORT_MODES).
export async function runAssetImport(engine, files, opts = {}, onProgress = () => {}) {
  const list = Array.from(files || []).map(_aiItem).filter((it) => it.file);
  // Cycle-length text files first, so the audio after them finds them
  list.sort((a, b) => Number(_aiIsText(b)) - Number(_aiIsText(a)));
  // Single-cycle files make one table together, and an SFZ file needs the audio it names: queue them
  // all before reading
  const together = Number(opts.mode) === 9 || list.some((it) => /\.sfzh?$/i.test(it.path));
  engine.assetsBegin(opts);
  const results = [];
  const drain = async () => {
    for (let item = engine.assetsNext(); item; item = engine.assetsNext()) {
      const r = await _aiStore(engine, item);
      if (r) results.push(r);
      onProgress(_aiInst ? `Storing ${_aiInst.info.name}: sample ${_aiInst.metas.length} of ${_aiInst.info.samples}` : `Imported ${results.length}`, results);
      await new Promise((r) => setTimeout(r, 0));
    }
  };
  for (let i = 0; i < list.length; i++) {
    const { file, path } = list[i];
    onProgress(`Reading ${i + 1} of ${list.length}`, results);
    if (!engine.assetsWants(path, file.size)) continue;
    try {
      engine.assetsAdd(new Uint8Array(await file.arrayBuffer()), path);
    } catch (err) {
      results.push({ kind: 'error', name: file.name, path, error: _aiMsg(err) });
      continue;
    }
    if (!together) await drain();
  }
  await drain();
  const summary = engine.assetsFinish();
  return { results, lines: summary.lines || [] };
}

// Puts the first imported item of each kind where it belongs: tables and samples into the oscillator,
// the noise into the NOISE oscillator, the tuning into the engine, a MIDI file into the clip.
export async function applyImported(engine, out, opts = {}) {
  const first = (kind) => out.results.find((r) => r.stored && r.stored.kind === kind);
  const osc = Math.min(2, Math.max(0, Number(opts.osc) || 0));
  const table = first('wavetable');
  if (table && _aiHandlers.wavetable) {
    await _aiHandlers.wavetable(osc, { id: table.stored.id, name: table.name, category: table.category, frames: 16, frameLength: 1024 });
    table.placed = `loaded into OSC ${'ABC'[osc]}`;
  }
  const sample = first('sample');
  if (sample && _aiHandlers.sample && !(table && opts.target !== ASSET_TARGET.SAMPLE)) {
    await _aiHandlers.sample(osc, { id: sample.stored.id, name: sample.name, tonal: true, root: sample.stored.root, loop: false });
    sample.placed = `loaded into OSC ${'ABC'[osc]}`;
  }
  const noise = first('noise');
  if (noise && (await useNoise(engine, noise.stored.id))) noise.placed = 'playing in the NOISE oscillator (Sample type)';
  const inst = first('instrument');
  if (inst) {
    useInstrument(engine, osc, inst.stored.id).catch(() => {});
    inst.placed = `loading into OSC ${'ABC'[osc]} (Multisample)`;
  }
  const tuning = out.results.filter((r) => r.stored && r.stored.kind === 'tuning').pop();
  if (tuning) {
    useTuning(engine, { name: tuning.name, offsets: tuning.stored.offsets });
    tuning.placed = 'tuning applied (keyboard TUNING menu clears it)';
  }
  const midi = first('midi');
  if (midi && _aiHandlers.midi) {
    try {
      await _aiHandlers.midi(midi.stored.bytes, midi.name);
      midi.placed = 'loaded into the selected clip';
    } catch (err) {
      midi.kind = 'error';
      midi.error = _aiMsg(err);
    }
  }
  if (_aiHandlers.refresh) _aiHandlers.refresh();
}

const _AI_WHERE = {
  wavetable: 'User imports in the oscillator browser',
  sample: 'User imports in the oscillator sample browser',
  instrument: 'User imports in the Multisample instrument menu',
  noise: 'NOISE sample list',
  shape: 'LFO shape browser, User folder',
  preset: 'user presets',
};

function _aiStat(r) {
  const secs = (s) => `${Number(s || 0).toFixed(2)} s`;
  switch (r.kind) {
    case 'error':
      return `not imported: ${r.error}`;
    case 'wavetable':
      return `wavetable · ${r.frames} frame${r.frames === 1 ? '' : 's'} · ${r.mode}`;
    case 'sample':
      return `sample · root MIDI ${r.root} · ${secs(r.seconds)}`;
    case 'noise':
      return `noise · ${r.channels === 2 ? 'stereo' : 'mono'} · ${secs(r.seconds)}`;
    case 'instrument':
      return `instrument · ${r.zones} zones · ${r.samples} samples · ${(Number(r.bytes || 0) / 1048576).toFixed(1)} MB`;
    case 'tuning':
      return 'tuning file';
    case 'midi':
      return 'MIDI file';
    case 'shape':
      return `LFO shape · ${r.mapped} points`;
    default:
      return `${r.category || 'preset'} · ${r.mapped} mapped · ${r.approxCount || 0} approximated · ${r.droppedCount || 0} dropped`;
  }
}

function _aiRow(r) {
  const row = document.createElement('details');
  row.className = 'rpi-row' + (r.kind === 'error' ? ' is-error' : '');
  const sum = document.createElement('summary');
  const title = document.createElement('span');
  title.className = 'rpi-name';
  title.textContent = r.name || r.path || 'Import';
  const stat = document.createElement('span');
  stat.className = 'rpi-stat';
  stat.textContent = _aiStat(r);
  sum.append(title, stat);
  row.appendChild(sum);
  const addList = (head, items) => {
    if (!items || !items.length) return;
    const h = document.createElement('div');
    h.className = 'rpi-head';
    h.textContent = head;
    const ul = document.createElement('ul');
    for (const t of items) {
      const li = document.createElement('li');
      li.textContent = t;
      ul.appendChild(li);
    }
    row.append(h, ul);
  };
  if (r.kind !== 'error') {
    const where = [r.placed, _AI_WHERE[r.kind] ? `kept in ${_AI_WHERE[r.kind]}` : ''].filter(Boolean);
    addList('Where it went', where);
    addList('Not stored', r.notStored);
    addList('Notes', r.notes);
    addList('Approximated', r.approx);
    addList('Dropped', r.dropped);
    if ((r.notStored && r.notStored.length) || (r.dropped && r.dropped.length)) row.open = true;
  } else if (r.path && r.path !== r.name) {
    addList('File', [r.path]);
  }
  return row;
}

export function showAssetReport(out, title) {
  const box = document.createElement('div');
  box.className = 'rpi-report';
  for (const line of out.lines || []) {
    const note = document.createElement('div');
    note.className = 'rpi-stat';
    note.textContent = line;
    box.appendChild(note);
  }
  if (!out.results.length && !(out.lines || []).length) {
    const none = document.createElement('div');
    none.className = 'rpi-stat';
    none.textContent = 'Nothing in these files can be imported';
    box.appendChild(none);
  }
  for (const r of out.results) box.appendChild(_aiRow(r));
  const ok = out.results.filter((r) => r.kind !== 'error').length;
  openSheet({ title: title || `IMPORTED ${ok} OF ${out.results.length}`, content: box });
}

// Imports, places what came in and shows the report; resolves with { results, lines }.
export async function importAndReport(engine, files, opts = {}) {
  const box = document.createElement('div');
  box.className = 'rpi-report';
  const status = document.createElement('div');
  status.className = 'rpi-stat';
  status.textContent = 'Reading…';
  box.appendChild(status);
  openSheet({ title: 'IMPORTING…', content: box });
  let out;
  try {
    out = await runAssetImport(engine, files, opts, (text) => {
      status.textContent = text;
    });
    await applyImported(engine, out, opts);
  } catch (err) {
    out = { results: [{ kind: 'error', name: 'Import', error: _aiMsg(err) }], lines: [] };
  }
  showAssetReport(out);
  return out;
}

// Page-wide drop (a drop on an element with data-asset-target goes to that place: 1 oscillator
// wavetable with data-asset-osc, 2 oscillator sample, 3 noise), and the stored noise and tuning.
export function mountAssetImport({ engine }) {
  const tuning = currentTuning();
  if (tuning) {
    engine.setTuning(tuning.offsets);
    engine.nameAsset('tun', tuning.name || 'Tuning');
  }
  engine.on('patch-assets', () => {
    resolvePatchAssets(engine).catch(() => {});
  });
  engine.on('patch-exported', (info) => {
    if (info && !info.selfContained) showPatchNeeds(info.needs);
  });
  const noise = currentNoiseId();
  if (noise) selectNoise(engine, noise).catch(() => {});

  const veil = document.createElement('div');
  veil.className = 'ai-drop';
  veil.hidden = true;
  veil.textContent = 'Drop to import: wavetables, samples, noises, SFZ instruments, LFO shapes, tunings, MIDI, presets, folders, zips';
  document.body.appendChild(veil);
  let depth = 0;
  const hasFiles = (e) => !!(e.dataTransfer && Array.from(e.dataTransfer.types || []).includes('Files'));
  document.addEventListener('dragenter', (e) => {
    if (!hasFiles(e)) return;
    e.preventDefault();
    depth++;
    veil.hidden = false;
  });
  document.addEventListener('dragover', (e) => {
    if (!hasFiles(e)) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = 'copy';
    const place = e.target && e.target.closest ? e.target.closest('[data-asset-target]') : null;
    veil.classList.toggle('is-placed', !!place);
  });
  document.addEventListener('dragleave', (e) => {
    if (!hasFiles(e)) return;
    depth = Math.max(0, depth - 1);
    if (!depth) veil.hidden = true;
  });
  document.addEventListener('drop', (e) => {
    if (!hasFiles(e)) return;
    e.preventDefault();
    depth = 0;
    veil.hidden = true;
    if (!engine.getStatus().ready) return;
    const place = e.target && e.target.closest ? e.target.closest('[data-asset-target]') : null;
    const opts = place
      ? { target: Number(place.dataset.assetTarget) || 0, osc: Number(place.dataset.assetOsc) || 0 }
      : { target: ASSET_TARGET.PAGE, osc: 0 };
    droppedFiles(e.dataTransfer).then((files) => {
      if (files.length) importAndReport(engine, files, opts);
    });
  });
}
