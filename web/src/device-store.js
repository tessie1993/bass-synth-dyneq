// User presets, the tables they refer to and the user wavetable bank on device storage (file-store.js),
// moved once out of browser storage; persistence asked for at the first save or import; patch files that
// carry their tables. What a reference is, the move's steps and the checks are the Rust engine's
// (crates/formats/src/device_store.rs); this module moves bytes.

import { bytesText } from './web-audio.js';
import { storeBackendKind, storeReadBytes, storeWriteBytes } from './file-store.js';
import { storeEmbeddedTable, readUserTable, readUserPcm } from './asset-import.js';
import { RPI_TABLE_KEY } from './ref-preset-import.js';

const _DV_PRESETS = 'presets/user-presets.json';
const _DV_USER_WT = 'presets/user-wavetable.json';
const _DV_VERSION = 'presets/store-version.json';
const _DV_LS_PRESETS = 'bass-synth-user-presets-v1';
const _DV_LS_USER_WT = 'bass-synth-user-wt-v1';
// device_store.rs STEP_*
const _DV_STEP = Object.freeze({ PRESETS: 1, TABLES: 2, USER_WT: 4, MARK: 8 });

const _dvListeners = new Set();
let _dvLastNotice = null;
let _dvKind = null;
let _dvAsked = null;

const _dvMsg = (err) => String((err && err.message) || err).slice(0, 160);

// fn({ text, detail }) for each storage notice (the latest at once).
export function onStoreNotice(fn) {
  _dvListeners.add(fn);
  if (_dvLastNotice) fn(_dvLastNotice);
  return () => _dvListeners.delete(fn);
}

// text: a short line for the status badge; detail: the whole story.
export function storeNotice(text, detail = '') {
  _dvLastNotice = { text, detail };
  _dvListeners.forEach((fn) => {
    try {
      fn(_dvLastNotice);
    } catch (_) { /* one listener's failure does not stop the others */ }
  });
}

// 'opfs', 'idb' or 'memory' (nothing survives a reload).
export async function deviceStoreKind() {
  if (!_dvKind) _dvKind = await storeBackendKind().catch(() => 'memory');
  return _dvKind;
}

async function _dvRead(name) {
  const buf = await storeReadBytes(name);
  return buf ? new TextDecoder().decode(buf) : null;
}

const _dvWrite = (name, text) => storeWriteBytes(name, new TextEncoder().encode(text));

function _dvJson(text, fallback) {
  try {
    return text == null ? fallback : JSON.parse(text);
  } catch (_) {
    return fallback;
  }
}

function _dvLocal(key) {
  try {
    return globalThis.localStorage.getItem(key);
  } catch (_) {
    return null;
  }
}

function _dvLocalKeys(prefix) {
  const out = [];
  try {
    const ls = globalThis.localStorage;
    for (let i = 0; i < ls.length; i++) {
      const k = ls.key(i);
      if (k && k.startsWith(prefix)) out.push(k);
    }
  } catch (_) { /* no browser storage: nothing to move */ }
  return out;
}

function _dvDrop(keys) {
  for (const k of keys) {
    try {
      globalThis.localStorage.removeItem(k);
    } catch (_) { /* left in place; moved again next start */ }
  }
}

function _dvSamePcm(a, b) {
  if (!a || !b || a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) return false;
  return true;
}

const _dvSize = (b) => bytesText(b);

// Tables older imports kept in browser storage for preset `name` -> the table library, verified, and the
// preset's patch in `list` pointing at them. Returns the new list text.
async function _dvMoveTables(host, list, key) {
  const name = key.slice(RPI_TABLE_KEY.length);
  const refs = [];
  const text = _dvLocal(key);
  const tables = host.unpackWavetableText(text);
  if (!tables.length && text) throw new Error('the stored text holds no readable table');
  for (const t of tables) {
    const id = await storeEmbeddedTable(host, { pcm: t.pcm, frames: 16, cycle: 1024, sized: false, name: `${name} · OSC ${'ABC'[t.osc]}` });
    const back = await readUserPcm('wavetable', id);
    if (!_dvSamePcm(back && back.chans[0], t.pcm)) throw new Error('a table did not read back intact');
    refs.push({ osc: t.osc, id });
  }
  const hit = _dvJson(list, []).find((p) => p && p.name === name);
  if (!hit || !refs.length) return list;
  const linked = host.relinkTables(hit.patch, refs);
  if (!linked) throw new Error('the preset is not a patch');
  return host.replaceUserPresetPatch(list, name, linked);
}

// Opens the device store and moves what is still in browser storage; resolves 'device' or 'browser' (where
// user presets are then kept). Nothing leaves browser storage before its copy on the device reads back intact.
export async function openDeviceStore(host) {
  try {
    return await _dvOpen(host);
  } catch (err) {
    storeNotice('PRESETS IN BROWSER STORAGE', `Device storage could not be opened (${_dvMsg(err)}): user presets stay in browser storage (about 5 MB).`);
    return 'browser';
  }
}

async function _dvOpen(host) {
  if ((await deviceStoreKind()) === 'memory') {
    storeNotice(
      'PRESETS IN BROWSER STORAGE',
      'This browser offers no device storage (origin private file system or IndexedDB): user presets stay in browser storage (about 5 MB) and tables that come with imported presets play only until the page reloads.'
    );
    return 'browser';
  }
  const [rawVersion, rawPresets, rawUserWt] = await Promise.all([_dvRead(_DV_VERSION), _dvRead(_DV_PRESETS), _dvRead(_DV_USER_WT)]);
  const found = Number(_dvJson(rawVersion, {}).version) || 0;
  const localPresets = _dvLocal(_DV_LS_PRESETS);
  const tableKeys = _dvLocalKeys(RPI_TABLE_KEY);
  const localWt = _dvLocal(_DV_LS_USER_WT);
  const local = (localPresets != null ? _DV_STEP.PRESETS : 0) | (tableKeys.length ? _DV_STEP.TABLES : 0) | (localWt != null ? _DV_STEP.USER_WT : 0);
  const { steps, version } = host.storeSteps(found, local);
  let presets = rawPresets || '[]';
  let harmonics = _dvJson(rawUserWt, null);
  const problems = [];
  const drop = [];
  let listOk = true;

  if (steps & _DV_STEP.PRESETS) {
    let list = host.mergeUserPresets(presets, localPresets || '[]');
    const movedKeys = [];
    if (steps & _DV_STEP.TABLES) {
      for (const key of tableKeys) {
        try {
          list = await _dvMoveTables(host, list, key);
          movedKeys.push(key);
        } catch (err) {
          problems.push(`tables of "${key.slice(RPI_TABLE_KEY.length)}" stay in browser storage (${_dvMsg(err)})`);
        }
      }
    }
    await _dvWrite(_DV_PRESETS, list);
    if (host.sameUserPresets(list, await _dvRead(_DV_PRESETS))) {
      presets = list;
      drop.push(_DV_LS_PRESETS, ...movedKeys);
    } else {
      listOk = false;
      problems.push('the preset list did not read back intact from device storage');
    }
  }
  if (steps & _DV_STEP.USER_WT) {
    const value = _dvJson(localWt, null);
    try {
      const text = JSON.stringify(value);
      await _dvWrite(_DV_USER_WT, text);
      if ((await _dvRead(_DV_USER_WT)) !== text) throw new Error('it did not read back intact');
      harmonics = value;
      drop.push(_DV_LS_USER_WT);
    } catch (err) {
      problems.push(`the user wavetable stays in browser storage (${_dvMsg(err)})`);
    }
  }
  if (!listOk) {
    storeNotice('PRESETS IN BROWSER STORAGE', `Presets could not be moved to device storage: ${problems.join('; ')}. They stay in browser storage (about 5 MB); the move is tried again at the next start.`);
    return 'browser';
  }
  if (steps & _DV_STEP.MARK) await _dvWrite(_DV_VERSION, JSON.stringify({ version }));
  _dvDrop(drop);
  const wtOnDevice = !(steps & _DV_STEP.USER_WT) || drop.includes(_DV_LS_USER_WT);
  host.attachDeviceStore(_dvStore(presets, wtOnDevice ? harmonics : _dvJson(localWt, null), wtOnDevice));
  if (problems.length) storeNotice('SOME DATA STILL IN BROWSER STORAGE', `${problems.join('; ')}. The move is tried again at the next start.`);
  else if (drop.length) storeNotice('PRESETS MOVED TO DEVICE STORAGE', 'User presets and their tables now live on device storage instead of browser storage, which holds about 5 MB.');
  return 'device';
}

// The store the Rust engine keeps its lists in; writes run one after another. harmonicsOnDevice false: the user
// wavetable keeps being written to browser storage, where its move failed.
function _dvStore(presetText, harmonics, harmonicsOnDevice) {
  let queue = Promise.resolve();
  const serial = (fn) => (queue = queue.then(fn, fn));
  const store = {
    presets: {
      text: presetText,
      write: (text) =>
        serial(async () => {
          try {
            await _dvWrite(_DV_PRESETS, text);
            store.presets.text = text;
            return true;
          } catch (err) {
            storeNotice('PRESET LIST NOT SAVED', `Device storage refused the preset list (${_dvMsg(err)}); the last saved list is kept.`);
            return false;
          }
        }),
    },
    harmonics: {
      value: harmonics,
      write: (value) => {
        store.harmonics.value = value;
        const text = JSON.stringify(value);
        if (!harmonicsOnDevice) {
          try {
            globalThis.localStorage.setItem(_DV_LS_USER_WT, text);
          } catch (_) { /* plays; not kept */ }
          return;
        }
        serial(() => _dvWrite(_DV_USER_WT, text)).catch((err) => storeNotice('USER WAVETABLE NOT SAVED', _dvMsg(err)));
      },
    },
  };
  return store;
}

// Asks the browser once per visit, at a save or an import the user started, to keep this site's data, and
// says what it answered and how much room there is.
export function askPersistence() {
  if (_dvAsked) return _dvAsked;
  _dvAsked = (async () => {
    const sm = globalThis.navigator && globalThis.navigator.storage;
    if (!sm || typeof sm.persist !== 'function') {
      storeNotice('STORAGE MAY BE CLEARED', 'This browser cannot be asked to keep stored data: it may clear presets and tables when space runs low. Export presets you want to keep.');
      return false;
    }
    let kept = typeof sm.persisted === 'function' ? await sm.persisted().catch(() => false) : false;
    if (!kept) kept = await sm.persist().catch(() => false);
    const est = typeof sm.estimate === 'function' ? await sm.estimate().catch(() => null) : null;
    const room = est && est.quota ? ` · ${_dvSize(est.usage || 0)} OF ${_dvSize(est.quota)}` : '';
    const where = (await deviceStoreKind()) === 'memory' ? ' Device storage is unavailable, so imported tables are not kept.' : '';
    storeNotice(
      kept ? `STORAGE KEPT${room}` : `STORAGE MAY BE CLEARED${room}`,
      (kept
        ? "The browser keeps presets and tables on this device until you clear the site's data."
        : "The browser declined to keep this site's data: it may clear presets and tables when space runs low, and some browsers clear script-written data after seven days without a visit. Export presets you want to keep.") +
        (est && est.quota ? ` In use: ${_dvSize(est.usage || 0)} of about ${_dvSize(est.quota)} (the browser's estimate).` : '') +
        where
    );
    return kept;
  })();
  return _dvAsked;
}

// The sound as patch file text carrying the stored tables it plays, so the file stands alone.
export async function exportPatchFile(host) {
  const text = await host.exportJson();
  const tables = [];
  const missing = [];
  for (const r of host.tableRefs(text)) {
    const t = await readUserTable(r.id).catch(() => null);
    if (!t) {
      missing.push('ABC'[r.osc]);
      continue;
    }
    tables.push({ osc: r.osc, ...t.shape, name: t.entry.name, pcm: t.pcm });
  }
  if (missing.length) storeNotice('EXPORTED WITHOUT SOME TABLES', `OSC ${missing.join(', ')}: the stored table is no longer on this device, so the file plays without it.`);
  return (tables.length && host.bundleTables(text, tables)) || text;
}

// Patch file text -> the tables it carries stored on this device, then the sound loaded pointing at them.
export async function importPatchFile(host, text) {
  const split = host.splitBundle(text);
  const refs = [];
  const notes = [];
  if (split.tables.length) askPersistence();
  for (const t of split.tables) {
    try {
      refs.push({ osc: t.osc, id: await storeEmbeddedTable(host, t) });
    } catch (err) {
      notes.push(`OSC ${'ABC'[t.osc]}: its table could not be stored (${_dvMsg(err)})`);
    }
  }
  await host.importJson((refs.length && host.relinkTables(split.text, refs)) || split.text);
  if (split.skipped) notes.push(`${split.skipped} carried table${split.skipped === 1 ? ' was' : 's were'} damaged and left out`);
  if (notes.length) storeNotice('IMPORTED WITHOUT SOME TABLES', notes.join('; '));
}
