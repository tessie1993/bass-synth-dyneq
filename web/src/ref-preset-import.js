// "Import preset file…" / "Import preset folder…" entries of the preset browser menu. The Rust engine's importer
// (crates/formats) reads, maps, names and categorises; this module picks files, stores the results
// as user presets / LFO shapes and draws progress and the report. Embedded tables go to the device's
// imported-table library and the preset refers to them (crates/formats/src/device_store.rs).

import { openSheet } from './ui-shell.js';
import { storeWritePcm, storeReadPcm, storeWriteJson, storeReadJson, storeRemoveFile } from './file-store.js';
import { storeEmbeddedTable, removePresetTables, userLibrary, runAssetImport, pickFiles, ASSET_TARGET, ASSET_ACCEPT } from './asset-import.js';
import { mbText } from './web-audio.js';
import { askPersistence, deviceStoreKind } from './device-store.js';

// Tables of older imports, by preset name, in browser storage until device-store.js moves them
export const RPI_TABLE_KEY = 'bass-synth-ref-tables:';
const RPI_SHAPE_KEY = 'bass-synth-lfo-shapes-v1';
const RPI_SAMPLE_DIR = 'ref-samples/';
// Tables the user uploaded for tables a preset named, by table name (crates/formats preset/missing.rs)
const RPI_ANSWERS = 'ref-tables/answers';

function _rpiStore(key, value) {
  try {
    if (value == null) globalThis.localStorage.removeItem(key);
    else globalThis.localStorage.setItem(key, value);
    return true;
  } catch (_) {
    return false;
  }
}

function _rpiApplyTables(host, name) {
  let text = null;
  try { text = globalThis.localStorage.getItem(RPI_TABLE_KEY + name); } catch (_) { text = null; }
  if (!text) return;
  try {
    host.applyWavetableText(text);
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

async function _rpiApplySamples(host, name) {
  const idx = await storeReadJson(RPI_SAMPLE_DIR + name + '/index', null);
  if (!idx || !Array.isArray(idx.osc) || typeof host.setUserSamplePcm !== 'function') return;
  for (const o of idx.osc.slice(0, 3)) {
    const r = await storeReadPcm(`${RPI_SAMPLE_DIR}${name}/${o | 0}`);
    if (r && r.chans.length) host.setUserSamplePcm(o | 0, r.chans[0], r.rate);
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

function _rpiButton(text, onClick) {
  const b = document.createElement('button');
  b.type = 'button';
  b.className = 's2-toggle s2-menu-item ai-menu-item';
  b.textContent = text;
  b.addEventListener('click', onClick);
  return b;
}

function _rpiLine(text, cls = 'rpi-stat') {
  const d = document.createElement('div');
  d.className = cls;
  d.textContent = text;
  return d;
}

async function _rpiPlan(host, info) {
  const answers = await storeReadJson(RPI_ANSWERS, '');
  return host.missingTablesPlan(info.missing, await userLibrary('wavetable'), typeof answers === 'string' ? answers : '');
}

// Resolves with the row the user wants to upload a table for, or null for "Keep substitute".
function _rpiAsk(prompt, note) {
  return new Promise((resolve) => {
    let picked = null;
    const box = document.createElement('div');
    box.className = 'rpi-report';
    box.appendChild(_rpiLine(prompt.text));
    if (note) box.appendChild(_rpiLine(note, 'rpi-stat is-error'));
    for (const row of prompt.rows) {
      const line = document.createElement('div');
      line.className = 'rpi-missing';
      line.appendChild(_rpiLine(row.label, 'rpi-name'));
      line.appendChild(
        _rpiButton(row.choose, () => {
          picked = row;
          sheet.close();
        })
      );
      box.appendChild(line);
    }
    box.appendChild(_rpiButton(prompt.keep, () => sheet.close()));
    const sheet = openSheet({ title: prompt.title, content: box, onClose: () => resolve(picked) });
  });
}

// Every file under a picked directory handle as { path, file }.
async function _rpiWalk(dir, prefix, out) {
  for await (const entry of dir.values()) {
    const path = `${prefix}${entry.name}`;
    if (entry.kind === 'file') out.push({ path, file: await entry.getFile() });
    else await _rpiWalk(entry, `${path}/`, out);
  }
  return out;
}

// The files of a folder the user picks: the directory picker where there is one, else a folder input,
// else several files.
async function _rpiPickFolder() {
  if (typeof globalThis.showDirectoryPicker === 'function') {
    try {
      const dir = await globalThis.showDirectoryPicker({ mode: 'read' });
      return await _rpiWalk(dir, '', []);
    } catch (err) {
      if (err && err.name === 'AbortError') return null;
    }
  }
  const folder = 'webkitdirectory' in document.createElement('input');
  const files = await pickFiles({ accept: folder ? '' : ASSET_ACCEPT.audio, multiple: true, folder });
  return files.map((file) => ({ path: file.webkitRelativePath || file.name, file }));
}

// The search screen for one missing table: resolves with the File the user taps, or null.
function _rpiSearch(host, row) {
  return new Promise((resolve) => {
    let files = [];
    let chosen = null;
    const box = document.createElement('div');
    box.className = 'rpi-report';
    const head = _rpiLine('');
    const filter = document.createElement('input');
    filter.type = 'search';
    filter.className = 'rpi-filter';
    filter.autocomplete = 'off';
    filter.spellcheck = false;
    const list = document.createElement('div');
    list.className = 'rpi-report';
    const draw = () => {
      const view = host.missingTablesSearch(row.name, files.map((f) => f.path), filter.value);
      head.textContent = view.head;
      filter.placeholder = view.filter;
      filter.setAttribute('aria-label', view.filter);
      pick.textContent = view.pick;
      list.replaceChildren();
      for (const r of view.rows) {
        const b = _rpiButton(r.name, () => {
          chosen = files[r.index].file;
          sheet.close();
        });
        b.appendChild(_rpiLine([r.folder, r.match].filter(Boolean).join(' · '), 'ai-menu-hint'));
        list.appendChild(b);
      }
      for (const t of [view.more, view.empty]) if (t) list.appendChild(_rpiLine(t));
      return view;
    };
    const pick = _rpiButton('', async () => {
      const got = await _rpiPickFolder();
      if (got) files = got;
      draw();
    });
    filter.addEventListener('input', draw);
    box.append(head, pick, filter, list);
    const sheet = openSheet({ title: draw().title, content: box, onClose: () => resolve(chosen) });
  });
}

// The picked file into the wavetable library, remembered as the answer for the row's table; an error
// message when it is not a table.
async function _rpiUpload(host, row, file) {
  const out = await runAssetImport(host, [file], { target: ASSET_TARGET.WAVETABLE });
  const table = out.results.find((r) => r.stored && r.stored.kind === 'wavetable');
  if (!table) {
    const err = out.results.find((r) => r.error);
    return `${file.name}: ${err ? err.error : 'not a wavetable'}`;
  }
  const answers = await storeReadJson(RPI_ANSWERS, '');
  await storeWriteJson(RPI_ANSWERS, host.missingTablesRemember(typeof answers === 'string' ? answers : '', row.key, table.stored.id));
  return '';
}

// Tables the preset names and this synth does not have: remembered answers load without asking; for
// the rest the user uploads a table or keeps the substitute. Resolves with [{ osc, id }].
async function _rpiMissingRefs(host, info) {
  if (!info.missing || !info.missing.length) return [];
  let plan = await _rpiPlan(host, info);
  let note = '';
  while (plan.prompt) {
    const row = await _rpiAsk(plan.prompt, note);
    if (!row) break;
    const file = await _rpiSearch(host, row);
    note = file ? await _rpiUpload(host, row, file) : '';
    plan = await _rpiPlan(host, info);
  }
  return plan.load;
}

// Stores the embedded tables, loads the imported sound pointing at them, stores it as a user preset and
// returns what could not be stored.
async function _rpiSavePreset(host, { info, patch, bufs }) {
  const failed = [];
  const refs = [];
  const unstored = [];
  for (const w of info.wavetables || []) {
    const pcm = bufs[w.buf];
    if (!pcm || !pcm.length) continue;
    const osc = 'ABC'[w.osc] || '?';
    try {
      const id = await storeEmbeddedTable(host, { pcm, frames: w.frames, cycle: w.cycle, sized: true, name: `${info.name} · OSC ${osc}` });
      refs.push({ osc: w.osc, id });
    } catch (err) {
      unstored.push(w);
      failed.push(`the embedded table of OSC ${osc} plays now but could not be stored on this device (${_rpiMsg(err)})`);
    }
  }
  for (const r of await _rpiMissingRefs(host, info)) refs.push(r);
  if (refs.length && (await deviceStoreKind()) === 'memory') {
    failed.push('device storage is unavailable in this browser: the embedded tables play now but are gone after a reload');
  }
  await host.loadPatchText((refs.length && host.relinkTables(patch, refs)) || patch);
  for (const w of unstored) await host.setSizedWavetable(w.osc, bufs[w.buf], w.frames, w.cycle);
  const samples = info.samples.map((s) => ({ osc: s.osc, pcm: bufs[s.buf], sampleRate: s.rate }));
  for (const s of samples) if (typeof host.setUserSamplePcm === 'function') host.setUserSamplePcm(s.osc, s.pcm, s.sampleRate);
  const meta = { author: info.author, description: info.description, tags: info.tags, imported: true };
  if (!(await host.saveUserPreset(info.name, info.category, meta))) throw new Error('Could not store the preset (device storage full?)');
  _rpiStore(RPI_TABLE_KEY + info.name, null);
  try {
    await _rpiStoreSamples(info.name, samples);
  } catch (_) {
    if (samples.length) failed.push('embedded samples play now but could not be stored with the preset');
  }
  return failed;
}

export function appendImportList(row, head, items) {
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
  if (!r.error) {
    appendImportList(row, 'Not stored', r.notStored);
    appendImportList(row, 'Notes', r.notes);
    appendImportList(row, 'Approximated', r.approx);
    appendImportList(row, 'Dropped', r.dropped);
  }
  return row;
}

async function _rpiStoreItem(host, item) {
  const { info } = item;
  if (info.kind === 'error') return { name: info.name, error: info.error };
  try {
    const notStored = info.kind === 'shape' ? _rpiSaveShape(info) : await _rpiSavePreset(host, item);
    const counts = { approxCount: info.approxCount ?? info.approx.length, droppedCount: info.droppedCount ?? info.dropped.length };
    return { ...info, ...counts, notes: info.notes || [], notStored };
  } catch (err) {
    return { name: info.name, error: _rpiMsg(err) };
  }
}

// One imported preset, LFO shape or error -> stored; the report fields of the result.
export function storeImportedItem(host, item) {
  return _rpiStoreItem(host, item);
}

// files: File objects (relative paths from a folder pick are used for categories).
export async function importRefPresetFiles(host, files, onProgress = () => {}) {
  const results = [];
  const list = Array.from(files || []);
  const max = host.presetImportMaxBytes();
  if (list.length) askPersistence();
  for (let i = 0; i < list.length; i++) {
    const file = list[i];
    const path = (file && (file.webkitRelativePath || file.name)) || '';
    onProgress(`Reading ${i + 1} of ${list.length}`, results);
    if (!file || !host.presetImportWants(path, file.size)) continue;
    try {
      if (file.size > max) throw new Error(`File is too large (${mbText(file.size, 0)})`);
      host.presetImportAdd(new Uint8Array(await file.arrayBuffer()), path);
    } catch (err) {
      results.push({ name: file.name, error: String((err && err.message) || err).slice(0, 160) });
      continue;
    }
    for (let item = host.presetImportNext(); item; item = host.presetImportNext()) {
      results.push(await _rpiStoreItem(host, item));
      onProgress(`Imported ${results.length} (file ${i + 1} of ${list.length})`, results);
      await new Promise((r) => setTimeout(r, 0));
    }
  }
  const summary = host.presetImportFinish();
  return { results, lines: summary.lines || [] };
}

// Moves the stored samples of user preset `from` to `to`.
async function _rpiRenameSamples(from, to) {
  const idx = await storeReadJson(RPI_SAMPLE_DIR + from + '/index', null);
  if (!idx || !Array.isArray(idx.osc)) return;
  const samples = [];
  for (const o of idx.osc) {
    const r = await storeReadPcm(`${RPI_SAMPLE_DIR}${from}/${o | 0}`);
    if (r && r.chans.length) samples.push({ osc: o | 0, pcm: r.chans[0], sampleRate: r.rate });
  }
  await _rpiStoreSamples(to, samples);
  await _rpiStoreSamples(from, []);
}

// Returns { pickFiles(), pickFolder() }: each opens a file picker and imports what is chosen.
export function mountRefPresetImport({ host, refresh }) {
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
  const inputs = { files: makeInput(false), folder: makeInput(true) };
  const pick = (input) => {
    input.value = '';
    input.click();
  };

  const origLoad = host.loadUserPreset.bind(host);
  host.loadUserPreset = async (name) => {
    const ok = await origLoad(name);
    if (ok) {
      _rpiApplyTables(host, name);
      _rpiApplySamples(host, name).catch(() => {});
    }
    return ok;
  };
  const origDelete = host.deleteUserPreset.bind(host);
  host.deleteUserPreset = async (name) => {
    const hit = host.listUserPresets().find((p) => p.name === name);
    const ok = await origDelete(name);
    if (ok) {
      _rpiStore(RPI_TABLE_KEY + name, null);
      _rpiStoreSamples(name, []).catch(() => {});
      // Tables that came with presets go once no preset and not the sound playing now refers to them
      if (hit) host.orphanTables(hit.patch).then(removePresetTables).catch(() => {});
    }
    return ok;
  };
  const origRenamed = host.renamedUserPreset.bind(host);
  host.renamedUserPreset = (from, to) => {
    origRenamed(from, to);
    _rpiRenameSamples(from, to).catch(() => {});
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
      out = await importRefPresetFiles(host, files, (text, results) => {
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

  return {
    pickFiles: () => pick(inputs.files),
    pickFolder: () => pick(inputs.folder),
    importFiles: (files) => importRefPresetFiles(host, files),
  };
}
