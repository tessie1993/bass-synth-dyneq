// "Import preset file…" / "Import preset folder…" entries of the preset menu. The engine's importer
// (crates/formats) reads, maps, names and categorises; this module picks files, stores the results
// as user presets / LFO shapes and draws progress and the report. Embedded tables go to the device's
// imported-table library and the preset refers to them (crates/formats/src/device_store.rs).

import { openSheet } from './ui-shell.js';
import { storeWritePcm, storeReadPcm, storeWriteJson, storeReadJson, storeRemoveFile } from './file-store.js';
import { storeEmbeddedTable, removePresetTables } from './asset-import.js';
import { askPersistence, deviceStoreKind } from './device-store.js';

const RPI_FILES = 'x:import';
const RPI_FOLDER = 'x:import-folder';
// Tables of older imports, by preset name, in browser storage until device-store.js moves them
export const RPI_TABLE_KEY = 'bass-synth-ref-tables:';
const RPI_SHAPE_KEY = 'bass-synth-lfo-shapes-v1';
const RPI_SAMPLE_DIR = 'ref-samples/';

function _rpiStore(key, value) {
  try {
    if (value == null) globalThis.localStorage.removeItem(key);
    else globalThis.localStorage.setItem(key, value);
    return true;
  } catch (_) {
    return false;
  }
}

function _rpiApplyTables(engine, name) {
  let text = null;
  try { text = globalThis.localStorage.getItem(RPI_TABLE_KEY + name); } catch (_) { text = null; }
  if (!text) return;
  try {
    engine.applyWavetableText(text);
  } catch (_) { /* a damaged entry only loses its tables */ }
}

// Embedded samples live in the app's file store: an index per preset plus one PCM file per oscillator.
async function _rpiStoreSamples(name, samples) {
  const list = (samples || []).filter((s) => s.pcm && s.pcm.length);
  const old = await storeReadJson(RPI_SAMPLE_DIR + name + '/index', null);
  if (old && Array.isArray(old.osc)) for (const o of old.osc) await storeRemoveFile(`${RPI_SAMPLE_DIR}${name}/${o | 0}`).catch(() => {});
  if (!list.length) {
    if (old) await storeRemoveFile(RPI_SAMPLE_DIR + name + '/index').catch(() => {});
    return;
  }
  for (const s of list) await storeWritePcm(`${RPI_SAMPLE_DIR}${name}/${s.osc | 0}`, [s.pcm], s.sampleRate);
  await storeWriteJson(RPI_SAMPLE_DIR + name + '/index', { osc: list.map((s) => s.osc | 0) });
}

async function _rpiApplySamples(engine, name) {
  const idx = await storeReadJson(RPI_SAMPLE_DIR + name + '/index', null);
  if (!idx || !Array.isArray(idx.osc) || typeof engine.setUserSamplePcm !== 'function') return;
  for (const o of idx.osc.slice(0, 3)) {
    const r = await storeReadPcm(`${RPI_SAMPLE_DIR}${name}/${o | 0}`);
    if (r && r.chans.length) engine.setUserSamplePcm(o | 0, r.chans[0], r.rate);
  }
}

// Imported LFO shape -> entry in the LFO editor's user shapes.
function _rpiSaveShape(info) {
  let list = [];
  try {
    const raw = globalThis.localStorage.getItem(RPI_SHAPE_KEY);
    const parsed = raw ? JSON.parse(raw) : [];
    if (Array.isArray(parsed)) list = parsed;
  } catch (_) {
    list = [];
  }
  list = list.filter((s) => !s || s.name !== info.name);
  list.push({ name: info.name, grid: [8, 8], pts: info.points });
  list.sort((a, b) => String(a.name).localeCompare(String(b.name)));
  if (!_rpiStore(RPI_SHAPE_KEY, JSON.stringify(list))) throw new Error('Could not store the LFO shape (storage full?)');
  return [];
}

const _rpiMsg = (err) => String((err && err.message) || err).slice(0, 160);

// Stores the embedded tables, loads the imported sound pointing at them, stores it as a user preset and
// returns what could not be stored.
async function _rpiSavePreset(engine, { info, patch, bufs }) {
  const failed = [];
  const refs = [];
  const unstored = [];
  for (const w of info.wavetables || []) {
    const pcm = bufs[w.buf];
    if (!pcm || !pcm.length) continue;
    const osc = 'ABC'[w.osc] || '?';
    try {
      const id = await storeEmbeddedTable(engine, { pcm, frames: w.frames, cycle: w.cycle, sized: true, interp: true, name: `${info.name} · OSC ${osc}` });
      refs.push({ osc: w.osc, id });
    } catch (err) {
      unstored.push(w);
      failed.push(`the embedded table of OSC ${osc} plays now but could not be stored on this device (${_rpiMsg(err)})`);
    }
  }
  if (refs.length && (await deviceStoreKind()) === 'memory') {
    failed.push('device storage is unavailable in this browser: the embedded tables play now but are gone after a reload');
  }
  await engine.loadPatchText((refs.length && engine.relinkTables(patch, refs)) || patch);
  for (const w of unstored) await engine.setSizedWavetable(w.osc, bufs[w.buf], w.frames, w.cycle);
  const samples = info.samples.map((s) => ({ osc: s.osc, pcm: bufs[s.buf], sampleRate: s.rate }));
  for (const s of samples) if (typeof engine.setUserSamplePcm === 'function') engine.setUserSamplePcm(s.osc, s.pcm, s.sampleRate);
  if (!(await engine.saveUserPreset(info.name, info.category))) throw new Error('Could not store the preset (device storage full?)');
  _rpiStore(RPI_TABLE_KEY + info.name, null);
  try {
    await _rpiStoreSamples(info.name, samples);
  } catch (_) {
    if (samples.length) failed.push('embedded samples play now but could not be stored with the preset');
  }
  return failed;
}

function _rpiRow(r) {
  const row = document.createElement('details');
  row.className = 'rpi-row' + (r.error ? ' is-error' : '');
  const sum = document.createElement('summary');
  const title = document.createElement('span');
  title.className = 'rpi-name';
  title.textContent = r.name;
  const stat = document.createElement('span');
  stat.className = 'rpi-stat';
  if (r.error) stat.textContent = `not imported: ${r.error}`;
  else stat.textContent = `${r.category} · ${r.mapped} mapped · ${r.approxCount} approximated · ${r.droppedCount} dropped`;
  if (!r.error && r.notStored && r.notStored.length) {
    row.classList.add('is-error');
    row.open = true;
    stat.textContent += ' · not fully stored';
  }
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
  if (!r.error) {
    addList('Not stored', r.notStored);
    addList('Notes', r.notes);
    addList('Approximated', r.approx);
    addList('Dropped', r.dropped);
  }
  return row;
}

async function _rpiStoreItem(engine, item) {
  const { info } = item;
  if (info.kind === 'error') return { name: info.name, error: info.error };
  try {
    const notStored = info.kind === 'shape' ? _rpiSaveShape(info) : await _rpiSavePreset(engine, item);
    const counts = { approxCount: info.approxCount ?? info.approx.length, droppedCount: info.droppedCount ?? info.dropped.length };
    return { ...info, ...counts, notes: info.notes || [], notStored };
  } catch (err) {
    return { name: info.name, error: _rpiMsg(err) };
  }
}

// One imported preset, LFO shape or error -> stored; the report fields of the result.
export function storeImportedItem(engine, item) {
  return _rpiStoreItem(engine, item);
}

// files: File objects (relative paths from a folder pick are used for categories).
export async function importRefPresetFiles(engine, files, onProgress = () => {}) {
  const results = [];
  const list = Array.from(files || []);
  const max = engine.presetImportMaxBytes();
  if (list.length) askPersistence();
  for (let i = 0; i < list.length; i++) {
    const file = list[i];
    const path = (file && (file.webkitRelativePath || file.name)) || '';
    onProgress(`Reading ${i + 1} of ${list.length}`, results);
    if (!file || !engine.presetImportWants(path, file.size)) continue;
    try {
      if (file.size > max) throw new Error(`File is too large (${Math.round(file.size / 1048576)} MB)`);
      engine.presetImportAdd(new Uint8Array(await file.arrayBuffer()), path);
    } catch (err) {
      results.push({ name: file.name, error: String((err && err.message) || err).slice(0, 160) });
      continue;
    }
    for (let item = engine.presetImportNext(); item; item = engine.presetImportNext()) {
      results.push(await _rpiStoreItem(engine, item));
      onProgress(`Imported ${results.length} (file ${i + 1} of ${list.length})`, results);
      await new Promise((r) => setTimeout(r, 0));
    }
  }
  const summary = engine.presetImportFinish();
  return { results, lines: summary.lines || [] };
}

export function mountRefPresetImport({ engine, presetSel, refresh }) {
  const makeInput = (folder) => {
    const input = document.createElement('input');
    input.type = 'file';
    input.multiple = true;
    if (folder) input.webkitdirectory = true;
    input.className = 'rpi-input';
    input.hidden = true;
    input.setAttribute('aria-label', folder ? 'Import a preset folder' : 'Import preset files');
    document.body.appendChild(input);
    return input;
  };
  const inputs = { [RPI_FILES]: makeInput(false), [RPI_FOLDER]: makeInput(true) };

  const ensureOption = () => {
    for (const [value, label] of [[RPI_FOLDER, 'Import preset folder…'], [RPI_FILES, 'Import preset file…']]) {
      if (presetSel.querySelector(`option[value="${value}"]`)) continue;
      const opt = document.createElement('option');
      opt.value = value;
      opt.textContent = label;
      presetSel.insertBefore(opt, presetSel.firstChild);
    }
  };
  ensureOption();
  new MutationObserver(ensureOption).observe(presetSel, { childList: true });

  let before = presetSel.value;
  presetSel.addEventListener('focus', () => { before = presetSel.value; });
  presetSel.addEventListener('change', (e) => {
    const input = inputs[presetSel.value];
    if (!input) { before = presetSel.value; return; }
    e.stopImmediatePropagation();
    const first = [...presetSel.options].find((o) => !inputs[o.value]);
    presetSel.value = before && !inputs[before] ? before : first ? first.value : '';
    input.value = '';
    input.click();
  }, true);

  const origLoad = engine.loadUserPreset.bind(engine);
  engine.loadUserPreset = async (name) => {
    const ok = await origLoad(name);
    if (ok) {
      _rpiApplyTables(engine, name);
      _rpiApplySamples(engine, name).catch(() => {});
    }
    return ok;
  };
  const origDelete = engine.deleteUserPreset.bind(engine);
  engine.deleteUserPreset = async (name) => {
    const hit = engine.listUserPresets().find((p) => p.name === name);
    const ok = await origDelete(name);
    if (ok) {
      _rpiStore(RPI_TABLE_KEY + name, null);
      _rpiStoreSamples(name, []).catch(() => {});
      // Tables that came with presets go once no preset and not the sound playing now refers to them
      if (hit) engine.orphanTables(hit.patch).then(removePresetTables).catch(() => {});
    }
    return ok;
  };

  const run = async (files) => {
    if (!files.length) return;
    const box = document.createElement('div');
    box.className = 'rpi-report';
    const status = document.createElement('div');
    status.className = 'rpi-stat';
    box.appendChild(status);
    openSheet({ title: 'IMPORTING…', content: box });
    let shown = 0;
    let out;
    try {
      out = await importRefPresetFiles(engine, files, (text, results) => {
        status.textContent = text;
        for (; shown < results.length; shown++) box.appendChild(_rpiRow(results[shown]));
      });
    } catch (err) {
      out = { results: [{ name: 'Import', error: String((err && err.message) || err) }], lines: [] };
    }
    if (typeof refresh === 'function') {
      try { refresh(); } catch (_) { /* the report still opens */ }
    }
    const report = document.createElement('div');
    report.className = 'rpi-report';
    for (const line of out.lines) {
      const note = document.createElement('div');
      note.className = 'rpi-stat';
      note.textContent = line;
      report.appendChild(note);
    }
    for (const r of out.results) report.appendChild(_rpiRow(r));
    const ok = out.results.filter((r) => !r.error).length;
    openSheet({ title: `IMPORTED ${ok} OF ${out.results.length}`, content: report });
  };
  for (const input of Object.values(inputs)) input.addEventListener('change', () => run(Array.from(input.files || [])));

  return { inputs, importFiles: (files) => importRefPresetFiles(engine, files) };
}
