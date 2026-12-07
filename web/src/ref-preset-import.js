// "Import preset file…" / "Import preset folder…" entries of the preset menu. The engine's importer
// (crates/formats) reads, maps, names and categorises; this module picks files, stores the results
// as user presets / LFO shapes and draws progress and the report.

import { openSheet } from './ui-shell.js';
import { dawWritePcm, dawReadPcm, dawWriteJson, dawReadJson, dawRemoveFile } from './daw-store.js';

const RPI_FILES = 'x:import';
const RPI_FOLDER = 'x:import-folder';
const RPI_TABLE_KEY = 'bass-synth-ref-tables:';
const RPI_SHAPE_KEY = 'bass-synth-lfo-shapes-v1';
const RPI_SAMPLE_DIR = 'ref-samples/';

function _rpiTablesToText(tables) {
  return JSON.stringify(tables.map((t) => {
    const q = new Int16Array(t.pcm.length);
    for (let i = 0; i < q.length; i++) q[i] = Math.round(Math.max(-1, Math.min(1, t.pcm[i])) * 32767);
    const bytes = new Uint8Array(q.buffer);
    let s = '';
    for (let i = 0; i < bytes.length; i += 8192) s += String.fromCharCode.apply(null, bytes.subarray(i, i + 8192));
    return { osc: t.osc, d: btoa(s) };
  }));
}

function _rpiTablesFromText(text) {
  const list = JSON.parse(text);
  if (!Array.isArray(list)) return [];
  return list.slice(0, 3).map((t) => {
    const raw = atob(String(t.d || ''));
    if (raw.length !== 16 * 1024 * 2) return null;
    const bytes = new Uint8Array(raw.length);
    for (let i = 0; i < raw.length; i++) bytes[i] = raw.charCodeAt(i);
    const q = new Int16Array(bytes.buffer);
    const pcm = new Float32Array(q.length);
    for (let i = 0; i < q.length; i++) pcm[i] = q[i] / 32767;
    return { osc: Math.max(0, Math.min(2, t.osc | 0)), pcm };
  }).filter(Boolean);
}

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
    for (const t of _rpiTablesFromText(text)) engine.setContentWavetable(t.osc, t.pcm);
  } catch (_) { /* a damaged entry only loses its tables */ }
}

// Embedded samples live in the app's file store: an index per preset plus one PCM file per oscillator.
async function _rpiStoreSamples(name, samples) {
  const list = (samples || []).filter((s) => s.pcm && s.pcm.length);
  const old = await dawReadJson(RPI_SAMPLE_DIR + name + '/index', null);
  if (old && Array.isArray(old.osc)) for (const o of old.osc) await dawRemoveFile(`${RPI_SAMPLE_DIR}${name}/${o | 0}`).catch(() => {});
  if (!list.length) {
    if (old) await dawRemoveFile(RPI_SAMPLE_DIR + name + '/index').catch(() => {});
    return;
  }
  for (const s of list) await dawWritePcm(`${RPI_SAMPLE_DIR}${name}/${s.osc | 0}`, [s.pcm], s.sampleRate);
  await dawWriteJson(RPI_SAMPLE_DIR + name + '/index', { osc: list.map((s) => s.osc | 0) });
}

async function _rpiApplySamples(engine, name) {
  const idx = await dawReadJson(RPI_SAMPLE_DIR + name + '/index', null);
  if (!idx || !Array.isArray(idx.osc) || typeof engine.setUserSamplePcm !== 'function') return;
  for (const o of idx.osc.slice(0, 3)) {
    const r = await dawReadPcm(`${RPI_SAMPLE_DIR}${name}/${o | 0}`);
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

// Loads the imported sound, stores it as a user preset and returns storage notes.
async function _rpiSavePreset(engine, { info, patch, bufs }) {
  engine.loadPatchText(patch);
  const tables = info.wavetables.map((w) => ({ osc: w.osc, pcm: bufs[w.buf] }));
  const samples = info.samples.map((s) => ({ osc: s.osc, pcm: bufs[s.buf], sampleRate: s.rate }));
  for (const w of tables) engine.setContentWavetable(w.osc, w.pcm);
  for (const s of samples) if (typeof engine.setUserSamplePcm === 'function') engine.setUserSamplePcm(s.osc, s.pcm, s.sampleRate);
  if (!engine.saveUserPreset(info.name, info.category)) throw new Error('Could not store the preset (storage full?)');
  const notes = [];
  if (tables.length) {
    if (!_rpiStore(RPI_TABLE_KEY + info.name, _rpiTablesToText(tables))) notes.push('embedded wavetables could not be stored; they only play until another sound is loaded');
  } else _rpiStore(RPI_TABLE_KEY + info.name, null);
  try {
    await _rpiStoreSamples(info.name, samples);
  } catch (_) {
    if (samples.length) notes.push('embedded samples play now but could not be stored with the preset');
  }
  return notes;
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
    const notes = info.kind === 'shape' ? _rpiSaveShape(info) : await _rpiSavePreset(engine, item);
    const counts = { approxCount: info.approxCount ?? info.approx.length, droppedCount: info.droppedCount ?? info.dropped.length };
    return { ...info, ...counts, notes: [...(info.notes || []), ...notes] };
  } catch (err) {
    return { name: info.name, error: String((err && err.message) || err).slice(0, 160) };
  }
}

// files: File objects (relative paths from a folder pick are used for categories).
export async function importRefPresetFiles(engine, files, onProgress = () => {}) {
  const results = [];
  const list = Array.from(files || []);
  const max = engine.presetImportMaxBytes();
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
  engine.loadUserPreset = (name) => {
    const ok = origLoad(name);
    if (ok) {
      _rpiApplyTables(engine, name);
      _rpiApplySamples(engine, name).catch(() => {});
    }
    return ok;
  };
  const origDelete = engine.deleteUserPreset.bind(engine);
  engine.deleteUserPreset = (name) => {
    const ok = origDelete(name);
    if (ok) {
      _rpiStore(RPI_TABLE_KEY + name, null);
      _rpiStoreSamples(name, []).catch(() => {});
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
