// "Import preset file…" entry of the preset menu: reference preset files -> user presets + report sheet.

import { REF_PRESET_FORMAT, isRefLegacyPreset, readRefLegacyPreset, parseRefPreset, isRefLegacyShape, readRefShape } from './ref-preset-format.js';
import { mapRefPreset, buildRefPatchText, refCurveToPoints } from './ref-preset-map.js';
import { mapRefLegacyPreset } from './ref-fxp-map.js';
import { openSheet } from './ui-shell.js';
import { dawWritePcm, dawReadPcm, dawWriteJson, dawReadJson, dawRemoveFile } from './daw-store.js';

const RPI_VALUE = 'x:import';
const RPI_MAX_FILES = 64;
const RPI_MAX_BYTES = 64 * 1024 * 1024;
const RPI_TABLE_KEY = 'bass-synth-ref-tables:';
const RPI_SHAPE_KEY = 'bass-synth-lfo-shapes-v1';
const RPI_SAMPLE_DIR = 'ref-samples/';

function _rpiName(fileName) {
  const base = String(fileName || '').split(/[\\/]/).pop().replace(/\.[^.]*$/, '');
  return base.replace(/[\u0000-\u001f]/g, '').trim().slice(0, 48) || 'Imported';
}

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

function _rpiIsShape(bytes, fileName) {
  const lower = String(fileName || '').toLowerCase();
  return isRefLegacyShape(bytes) || lower.endsWith(REF_PRESET_FORMAT.shapeExtension.toLowerCase());
}

// LFO shape file -> entry in the LFO editor's user shapes.
function _rpiSaveShape(bytes, fileName) {
  const g = refCurveToPoints(readRefShape(bytes));
  if (!g || g.points.length < 2) throw new Error('LFO shape holds no usable points');
  const name = _rpiName(fileName).slice(0, 32);
  let list = [];
  try {
    const raw = globalThis.localStorage.getItem(RPI_SHAPE_KEY);
    const parsed = raw ? JSON.parse(raw) : [];
    if (Array.isArray(parsed)) list = parsed;
  } catch (_) {
    list = [];
  }
  list = list.filter((s) => !s || s.name !== name);
  list.push({ name, grid: [8, 8], pts: g.points.map((p) => [Math.round(p.x * 1e5) / 1e5, Math.round(p.y * 1e5) / 1e5, Math.round(p.c * 1e4) / 1e4]) });
  list.sort((a, b) => String(a.name).localeCompare(String(b.name)));
  if (!_rpiStore(RPI_SHAPE_KEY, JSON.stringify(list))) throw new Error('Could not store the LFO shape (storage full?)');
  const approx = [];
  if (g.bent) approx.push({ label: 'LFO shape', note: 'segment curvature approximated' });
  if (g.truncated) approx.push({ label: 'LFO shape', note: 'shape cut to 64 points' });
  return { name, mapped: g.points.length - approx.length, approx, dropped: [], notes: ['saved as a user LFO shape (LFO editor, User folder)'] };
}

// File bytes -> mapped preset (throws with a user-facing message).
export function convertRefPresetFile(bytes, fileName) {
  if (bytes.length > RPI_MAX_BYTES) throw new Error(`File is too large (${Math.round(bytes.length / 1048576)} MB)`);
  if (isRefLegacyPreset(bytes)) return mapRefLegacyPreset(readRefLegacyPreset(bytes), fileName);
  const { header, data } = parseRefPreset(bytes);
  const mapped = mapRefPreset(data, header);
  mapped.name = _rpiName(fileName);
  return mapped;
}

// Loads the converted sound, stores it as a user preset and returns the report row.
async function _rpiSave(engine, mapped, name) {
  const text = buildRefPatchText(engine.getInitPatchText(), mapped);
  engine.loadPatchText(text);
  const tables = (mapped.wavetables || []).filter((w) => w.pcm && w.pcm.length === 16 * 1024 && w.osc >= 0 && w.osc < 3);
  for (const w of tables) engine.setContentWavetable(w.osc, w.pcm);
  for (const s of mapped.samples || []) {
    if (s.pcm && typeof engine.setUserSamplePcm === 'function') engine.setUserSamplePcm(s.osc, s.pcm, s.sampleRate);
  }
  if (!engine.saveUserPreset(name)) throw new Error('Could not store the preset (storage full?)');
  const notes = [];
  if (tables.length) {
    if (!_rpiStore(RPI_TABLE_KEY + name, _rpiTablesToText(tables))) notes.push('embedded wavetables could not be stored; they only play until another sound is loaded');
  } else _rpiStore(RPI_TABLE_KEY + name, null);
  try {
    await _rpiStoreSamples(name, mapped.samples);
  } catch (_) {
    if ((mapped.samples || []).length) notes.push('embedded samples play now but could not be stored with the preset');
  }
  return notes;
}

function _rpiGroup(list) {
  const m = new Map();
  for (const e of list) {
    const k = `${e.label}\u0000${e.note}`;
    m.set(k, (m.get(k) || 0) + 1);
  }
  return [...m].map(([k, n]) => {
    const [label, note] = k.split('\u0000');
    return `${label} — ${note}${n > 1 ? ` (×${n})` : ''}`;
  });
}

function _rpiReport(results) {
  const box = document.createElement('div');
  box.className = 'rpi-report';
  for (const r of results) {
    const row = document.createElement('details');
    row.className = 'rpi-row' + (r.error ? ' is-error' : '');
    const sum = document.createElement('summary');
    const title = document.createElement('span');
    title.className = 'rpi-name';
    title.textContent = r.name;
    const stat = document.createElement('span');
    stat.className = 'rpi-stat';
    if (r.error) stat.textContent = `not imported: ${r.error}`;
    else stat.textContent = `${r.mapped} mapped · ${r.approx.length} approximated · ${r.dropped.length} dropped`;
    sum.append(title, stat);
    row.appendChild(sum);
    const addList = (head, items) => {
      if (!items.length) return;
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
      addList('Approximated', _rpiGroup(r.approx));
      addList('Dropped', _rpiGroup(r.dropped));
    }
    box.appendChild(row);
  }
  return box;
}

export async function importRefPresetFiles(engine, files) {
  const results = [];
  const list = Array.from(files || []).slice(0, RPI_MAX_FILES);
  for (const file of list) {
    const name = _rpiName(file && file.name);
    try {
      if (!file || typeof file.arrayBuffer !== 'function') throw new Error('Not a file');
      if (file.size > RPI_MAX_BYTES) throw new Error(`File is too large (${Math.round(file.size / 1048576)} MB)`);
      const bytes = new Uint8Array(await file.arrayBuffer());
      if (_rpiIsShape(bytes, file.name)) {
        results.push(_rpiSaveShape(bytes, file.name));
        continue;
      }
      const mapped = convertRefPresetFile(bytes, file.name);
      const notes = await _rpiSave(engine, mapped, name);
      const rep = mapped.report;
      results.push({ name, mapped: Math.max(0, rep.applied - rep.approximated.length), approx: rep.approximated, dropped: rep.unsupported, notes });
    } catch (err) {
      results.push({ name, error: String((err && err.message) || err).slice(0, 160) });
    }
    await new Promise((r) => setTimeout(r, 0));
  }
  if (files && files.length > RPI_MAX_FILES) results.push({ name: `${files.length - RPI_MAX_FILES} more files`, error: `only ${RPI_MAX_FILES} files per import` });
  return results;
}

export function mountRefPresetImport({ engine, presetSel, refresh }) {
  const input = document.createElement('input');
  input.type = 'file';
  input.multiple = true;
  input.accept = [
    REF_PRESET_FORMAT.legacyExtension,
    REF_PRESET_FORMAT.extension,
    REF_PRESET_FORMAT.legacyShapeExtension,
    REF_PRESET_FORMAT.shapeExtension,
    'application/octet-stream',
  ].join(',');
  input.className = 'rpi-input';
  input.hidden = true;
  input.setAttribute('aria-label', 'Import preset files');
  document.body.appendChild(input);

  const ensureOption = () => {
    if (presetSel.querySelector(`option[value="${RPI_VALUE}"]`)) return;
    const opt = document.createElement('option');
    opt.value = RPI_VALUE;
    opt.textContent = 'Import preset file…';
    presetSel.insertBefore(opt, presetSel.firstChild);
  };
  ensureOption();
  new MutationObserver(ensureOption).observe(presetSel, { childList: true });

  let before = presetSel.value;
  presetSel.addEventListener('focus', () => { before = presetSel.value; });
  presetSel.addEventListener('change', (e) => {
    if (presetSel.value !== RPI_VALUE) { before = presetSel.value; return; }
    e.stopImmediatePropagation();
    presetSel.value = before && before !== RPI_VALUE ? before : presetSel.options[1] ? presetSel.options[1].value : '';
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

  input.addEventListener('change', async () => {
    const files = Array.from(input.files || []);
    if (!files.length) return;
    let results;
    try {
      results = await importRefPresetFiles(engine, files);
    } catch (err) {
      results = [{ name: 'Import', error: String((err && err.message) || err) }];
    }
    if (typeof refresh === 'function') {
      try { refresh(); } catch (_) { /* the report still opens */ }
    }
    const ok = results.filter((r) => !r.error).length;
    openSheet({ title: `IMPORTED ${ok} OF ${results.length}`, content: _rpiReport(results) });
  });

  return { input, importFiles: (files) => importRefPresetFiles(engine, files) };
}
