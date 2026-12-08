// User content import: wavetables from audio or images, samples, noises, impulse responses, LFO shapes, tunings, MIDI
// clips, presets, folders and zips, by picker or by drop on the page. The engine
// (crates/formats/src/assets) reads, routes and reports each file; this module reads the bytes, keeps
// what came back in the matching library (device file store) and shows the report.

import { openSheet } from './ui-shell.js';
import { PARAM_ID } from './params.js';
import { storeWritePcm, storeReadPcm, storeWriteJson, storeReadJson, storeRemoveFile } from './file-store.js';
import { storeImportedItem } from './ref-preset-import.js';
import { askPersistence } from './device-store.js';

// Where audio goes (the engine's Target codes).
export const ASSET_TARGET = Object.freeze({ PAGE: 0, WAVETABLE: 1, SAMPLE: 2, NOISE: 3, IMPULSE: 4 });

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
  table: 'audio/*,image/png,.wav,.aif,.aiff,.aifc,.flac,.png,.txt,.zip',
});

const _AI_LIBS = {
  wavetable: { dir: 'user-tables/', base: 900000, max: 949999 },
  sample: { dir: 'user-samples/', base: 950000, max: 999999 },
  noise: { dir: 'user-noises/', base: 0, max: 1e9 },
  // CONVOLVE impulses: ids from 17, the engine's first imported-impulse value (crates/dsp/src/fx/convolve.rs)
  ir: { dir: 'user-irs/', base: 16, max: 4095 },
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

// Places that take imported items: 'wavetable' (osc, entry), 'sample' (osc, entry), 'midi' (bytes, name),
// 'impulse' (library entry), 'refresh' ().
export function setAssetHandler(kind, fn) {
  _aiHandlers[kind] = fn;
}

// The stored list of a library ('wavetable', 'sample', 'noise' or 'ir'): [{ id, name, category, ... }].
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

// A table embedded in a preset or carried by a patch file -> the imported-table library; a table already
// there (same content key, crates/formats device_store.rs) is reused. t: { pcm, frames, cycle, sized, morph, name }.
// Resolves with its item id.
export async function storeEmbeddedTable(engine, t) {
  const sized = t.sized !== false;
  const key = engine.tableKey(t.pcm, t.frames, t.cycle, sized);
  if (!key) throw new Error('The table has no shape a wavetable can have');
  const same = (await userLibrary('wavetable')).find((e) => e.key === key);
  if (same) return same.id;
  const entry = { name: t.name || 'Preset table', category: 'Preset tables', frames: t.frames, key, origin: 'preset' };
  if (sized) Object.assign(entry, { cycle: t.cycle, morph: t.morph >>> 0, mode: 'From a preset' });
  return _aiAdd('wavetable', entry, [t.pcm], 44100);
}

// { entry, pcm, shape: { frames, cycle, sized, morph } } of a stored table, or null.
export async function readUserTable(id) {
  const entry = (await userLibrary('wavetable')).find((e) => e.id === id);
  if (!entry) return null;
  const r = await readUserPcm('wavetable', id);
  if (!r || !r.chans.length) return null;
  const s = _aiTableShape(entry);
  return { entry, pcm: r.chans[0], shape: { frames: s.frames, cycle: s.frameLength, sized: !!s.sized, morph: s.morph >>> 0 } };
}

// Removes the tables `ids` that came with presets (never a table the user imported on its own).
export async function removePresetTables(ids) {
  const list = await userLibrary('wavetable');
  for (const id of ids) if (list.some((e) => e.id === id && e.origin === 'preset')) await removeUserItem('wavetable', id);
}

export async function removeUserItem(kind, id) {
  const lib = _AI_LIBS[kind];
  if (!lib) return;
  const list = (await userLibrary(kind)).filter((e) => e.id !== id);
  await storeRemoveFile(`${lib.dir}${id}`).catch(() => {});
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

// How a stored table loads: entries with a cycle length hold their own frames and the morph the engine
// fills them with (crates/dsp/src/wavetable/morph.rs codes); older ones hold the 16 x 1024 engine table.
function _aiTableShape(e) {
  return e && e.cycle > 0 && e.frames > 0
    ? { frames: e.frames, frameLength: e.cycle, sized: true, morph: e.morph >>> 0 }
    : { frames: 16, frameLength: 1024 };
}

// Keeps `morph` as the stored table's own morph, so it loads with it everywhere.
export async function setUserTableMorph(id, morph) {
  const list = (await userLibrary('wavetable')).slice();
  const at = list.findIndex((e) => e.id === id);
  if (at < 0 || !(list[at].cycle > 0)) return false;
  list[at] = { ...list[at], morph: morph >>> 0 };
  await _aiSaveList('wavetable', list);
  return true;
}

// The imported tables and samples as content packs for the oscillator browser.
export async function userPacks() {
  const [tables, samples] = await Promise.all([userLibrary('wavetable'), userLibrary('sample')]);
  const pack = (id, slug, kind, items) => ({ id, slug, kind, items, name: 'User imports', user: true, licence: 'your own files', source: 'imported' });
  return [
    pack(900, 'user-tables', 'wavetable', tables.map((e) => ({ id: e.id, name: e.name, category: e.category || 'Imported', ..._aiTableShape(e) }))),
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
  try {
    if (rec) globalThis.localStorage.setItem(_AI_TUNING_KEY, JSON.stringify({ name: rec.name, offsets: Array.from(rec.offsets) }));
    else globalThis.localStorage.removeItem(_AI_TUNING_KEY);
  } catch (_) { /* the tuning still applies */ }
  _aiNotify('tuning');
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
      case 'wavetable': {
        const entry = { name: info.name, category: info.category, frames: info.frames, cycle: info.cycle, morph: info.morph >>> 0, mode: info.mode };
        const id = await _aiAdd('wavetable', entry, [bufs[0]], 44100);
        return { ...info, stored: { kind: 'wavetable', id } };
      }
      case 'sample': {
        const entry = { name: info.name, category: info.category, root: info.root, rate: info.rate, frames: bufs[0].length };
        const id = await _aiAdd('sample', entry, [bufs[0]], info.rate);
        return { ...info, stored: { kind: 'sample', id, root: info.root } };
      }
      case 'noise': {
        const entry = { name: info.name, category: info.category, rate: info.rate, channels: info.channels };
        const id = await _aiAdd('noise', entry, bufs.slice(0, 2), info.rate);
        return { ...info, stored: { kind: 'noise', id } };
      }
      case 'impulse': {
        const entry = { name: info.name, category: info.category, rate: info.rate, channels: info.channels, seconds: info.seconds, hash: info.hash };
        const id = await _aiAdd('ir', entry, bufs.slice(0, 2), info.rate);
        return { ...info, stored: { kind: 'impulse', id, entry: { ...entry, id } } };
      }
      case 'tuning':
        return { ...info, stored: { kind: 'tuning', offsets: bufs[0] } };
      case 'midi':
        return { ...info, stored: { kind: 'midi', bytes: item.bytes } };
      case 'error':
        return { ...info };
      default: {
        // Presets, LFO shapes and errors: the preset importer's storage and report fields
        const r = await storeImportedItem(engine, { info, patch: item.patch, bufs });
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
  // Single-cycle files make one table together: queue them all before reading
  const together = Number(opts.mode) === 9;
  askPersistence();
  engine.assetsBegin(opts);
  const results = [];
  const drain = async () => {
    for (let item = engine.assetsNext(); item; item = engine.assetsNext()) {
      results.push(await _aiStore(engine, item));
      onProgress(`Imported ${results.length}`, results);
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
    const ok = await _aiHandlers.wavetable(osc, { id: table.stored.id, name: table.name, category: table.category, ..._aiTableShape(table) });
    table.placed =
      ok === false
        ? `kept, but not loaded into OSC ${'ABC'[osc]}: imported tables share 16 MB of engine memory (a 256-frame table takes 5 MB); the oscillator says why`
        : `loaded into OSC ${'ABC'[osc]}`;
  }
  const sample = first('sample');
  if (sample && _aiHandlers.sample && !(table && opts.target !== ASSET_TARGET.SAMPLE)) {
    await _aiHandlers.sample(osc, { id: sample.stored.id, name: sample.name, tonal: true, root: sample.stored.root, loop: false });
    sample.placed = `loaded into OSC ${'ABC'[osc]}`;
  }
  const noise = first('noise');
  if (noise && (await useNoise(engine, noise.stored.id))) noise.placed = 'playing in the NOISE oscillator (Sample type)';
  const impulse = first('impulse');
  if (impulse && _aiHandlers.impulse) {
    await _aiHandlers.impulse(impulse.stored.entry);
    impulse.placed = 'loaded into CONVOLVE';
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
  noise: 'NOISE sample list',
  impulse: 'CONVOLVE impulse menu, Imported',
  shape: 'LFO shape browser, User folder',
  preset: 'user presets',
};

function _aiStat(r) {
  const secs = (s) => `${Number(s || 0).toFixed(2)} s`;
  switch (r.kind) {
    case 'error':
      return `not imported: ${r.error}`;
    case 'wavetable':
      return `wavetable · ${r.frames} frame${r.frames === 1 ? '' : 's'}${r.morph > 0 ? ' + morph frames' : ''} · ${r.mode}`;
    case 'sample':
      return `sample · root MIDI ${r.root} · ${secs(r.seconds)}`;
    case 'noise':
      return `noise · ${r.channels === 2 ? 'stereo' : 'mono'} · ${secs(r.seconds)}`;
    case 'impulse':
      return `impulse response · ${r.channels === 2 ? 'stereo' : 'mono'} · ${secs(r.seconds)}`;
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
  } else {
    if (r.path && r.path !== r.name) addList('File', [r.path]);
    addList('What the file holds', r.notes);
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
// wavetable with data-asset-osc, 2 oscillator sample, 3 noise, 4 CONVOLVE impulse), and the stored noise and tuning.
export function mountAssetImport({ engine }) {
  const tuning = currentTuning();
  if (tuning) engine.setTuning(tuning.offsets);
  const noise = currentNoiseId();
  if (noise) selectNoise(engine, noise).catch(() => {});

  const veil = document.createElement('div');
  veil.className = 'ai-drop';
  veil.hidden = true;
  veil.textContent = 'Drop to import: wavetables, samples, noises, impulse responses, LFO shapes, tunings, MIDI, presets, folders, zips';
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
