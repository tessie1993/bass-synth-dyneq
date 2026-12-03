// Library of samples, MIDI clips and sampler kits: factory packs plus user items kept on the device.
import { contentParseWav } from './content-packs.js';
import { openSheet } from './ui-shell.js';
import { dawReadJson, dawWriteJson, dawWritePcm, dawReadPcm, dawRemoveFile } from './daw-store.js';
import { analyseSample, warpCommand } from './ui-warp.js';
import { midiFileApi } from './midi-file-api.js';
import { dawUploadSample, dawPreviewPcm, dawStopPreview, dawDecodeAudio, dawParseMidi, DAW_PPQN } from './daw-core.js';

const _DL_INDEX = 'library.json';
const _DL_TEMPO = 'loop-tempo.json';
const _DL_PACKS = ['vcsl-percussion', 'sub-808', 'bass-hits', 'noise-texture', 'loops'];

const _dlPads = (ids) => ids.map((id) => (id ? { ref: 'pack:' + id } : null));
export const DAW_FACTORY_KITS = [
  { id: 'kit:acoustic', name: 'Acoustic Kit', pads: _dlPads([8001, 8004, 8008, 8011, 8012, 8013, 8024, 8025, 8007, 8010, 8014, 8016, 8017, 8019, 8020, 8002]), choke: { 3: 1, 4: 1, 5: 1 } },
  { id: 'kit:808', name: '808 Kit', pads: _dlPads([5014, 8005, 8009, 8011, 8012, 5001, 5002, 5003, 5015, 5016, 5017, 7004, 8014, 8016, 5012, 5004]), choke: { 3: 1, 4: 1 } },
  { id: 'kit:hand', name: 'Hand Percussion', pads: _dlPads([8021, 8022, 8023, 8026, 8027, 8028, 8029, 8030, 8031, 8018, 8019, 8020, 8016, 8017, 8014, 8015]) },
  { id: 'kit:bass', name: 'Bass Hits', pads: _dlPads([6001, 6002, 6003, 6004, 6005, 6006, 6007, 6008, 6009, 6010, 6011, 6012, 6013, 6014, 6015, 5013]) },
  { id: 'kit:fx', name: 'Noise & FX', pads: _dlPads([7001, 7002, 7003, 7004, 7005, 7006, 7007, 7008, 7009, 7010, 7011, 5012, 8007, 8010, 8013, 5015]) },
  { id: 'kit:tonal', name: 'Tonal Perc', pads: _dlPads([8032, 8033, 8034, 8035, 8036, 8037, 8038, 8039, 8040, 8024, 8025, 8021, 8026, 8028, 8031, 5008]) },
];

export function createDawLibrary(engine) {
  const base = new URL('packs/', document.baseURI).href;
  let packsPromise = null;
  let userPromise = null;
  const pcmCache = new Map();
  const poolCache = new Map();
  const listeners = new Set();
  const notify = () => listeners.forEach((fn) => fn());

  function packs() {
    if (!packsPromise) {
      packsPromise = fetch(base + 'index.json')
        .then((r) => r.json())
        .then((index) =>
          Promise.all(
            index.packs
              .filter((p) => _DL_PACKS.includes(p.slug))
              .map((p) =>
                fetch(base + p.manifest)
                  .then((r) => r.json())
                  .catch(() => null)
              )
          )
        )
        .then((ms) => ms.filter(Boolean))
        .catch(() => {
          packsPromise = null;
          return [];
        });
    }
    return packsPromise;
  }

  async function factorySamples() {
    const out = [];
    (await packs()).forEach((m) =>
      m.items.forEach((it) =>
        out.push({
          ref: 'pack:' + it.id,
          type: 'sample',
          factory: true,
          name: it.name,
          tags: [m.name, it.category].filter(Boolean),
          seconds: it.length / it.sampleRate,
          bpm: it.bpm || 0,
          root: it.root,
          loop: !!it.loop,
          file: m.slug + '/' + it.file,
        })
      )
    );
    return out;
  }

  function userIndex() {
    if (!userPromise) userPromise = dawReadJson(_DL_INDEX, []).then((v) => (Array.isArray(v) ? v : []));
    return userPromise;
  }

  async function saveIndex() {
    await dawWriteJson(_DL_INDEX, await userIndex());
    notify();
  }

  async function list(type) {
    const user = (await userIndex()).filter((x) => x.type === type).map((x) => ({ ...x, ref: 'user:' + x.id }));
    if (type === 'sample') return user.concat(await factorySamples());
    if (type === 'kit') return user.concat(DAW_FACTORY_KITS.map((k) => ({ ...k, ref: k.id, type: 'kit', factory: true, tags: ['Factory'] })));
    return user;
  }

  async function find(ref) {
    if (ref.startsWith('pack:')) return (await factorySamples()).find((x) => x.ref === ref) || null;
    if (ref.startsWith('kit:')) return DAW_FACTORY_KITS.find((k) => k.id === ref) || null;
    const id = ref.replace(/^user:/, '');
    const it = (await userIndex()).find((x) => x.id === id);
    return it ? { ...it, ref } : null;
  }

  // PCM of a sample ref: { chans, rate }
  async function loadSample(ref) {
    if (pcmCache.has(ref)) return pcmCache.get(ref);
    const p = (async () => {
      if (ref.startsWith('pack:')) {
        const it = await find(ref);
        if (!it) throw new Error('Missing pack sample');
        const a = contentParseWav(await (await fetch(base + it.file)).arrayBuffer());
        return { chans: [a.pcm], rate: a.sampleRate };
      }
      const pcm = await dawReadPcm('s-' + ref.replace(/^user:/, '') + '.pcm');
      if (!pcm) throw new Error('Missing sample');
      return pcm;
    })();
    pcmCache.set(ref, p);
    p.catch(() => pcmCache.delete(ref));
    return p;
  }

  // Engine pool id of a sample ref (uploaded once).
  function poolId(ref) {
    if (!poolCache.has(ref)) {
      const p = loadSample(ref).then((s) => dawUploadSample(engine, s.chans, s.rate));
      poolCache.set(ref, p);
      p.catch(() => poolCache.delete(ref));
    }
    return poolCache.get(ref);
  }

  async function loadMidi(ref) {
    const it = await dawReadJson('m-' + ref.replace(/^user:/, '') + '.json');
    return it && Array.isArray(it.notes) ? it : null;
  }

  const newId = () => Date.now().toString(36) + Math.random().toString(36).slice(2, 7);

  async function addSample(name, chans, rate, extra = {}) {
    const id = newId();
    await dawWritePcm('s-' + id + '.pcm', chans, rate);
    const rec = { id, type: 'sample', name, tags: extra.tags || ['User'], seconds: chans[0].length / rate, bpm: extra.bpm || 0, created: Date.now() };
    (await userIndex()).unshift(rec);
    pcmCache.set('user:' + id, Promise.resolve({ chans, rate }));
    await saveIndex();
    return 'user:' + id;
  }

  async function addMidi(name, clip, extra = {}) {
    const id = newId();
    await dawWriteJson('m-' + id + '.json', { notes: clip.notes, length: clip.length });
    const rec = { id, type: 'midi', name, tags: extra.tags || ['User'], bars: clip.length / (DAW_PPQN * 4), notes: clip.notes.length, created: Date.now() };
    (await userIndex()).unshift(rec);
    await saveIndex();
    return 'user:' + id;
  }

  async function addKit(name, pads, extra = {}) {
    const id = newId();
    (await userIndex()).unshift({ id, type: 'kit', name, tags: ['User'], pads, ...extra, created: Date.now() });
    await saveIndex();
    return 'user:' + id;
  }

  async function update(ref, patch) {
    const it = (await userIndex()).find((x) => 'user:' + x.id === ref);
    if (!it) return;
    Object.assign(it, patch);
    await saveIndex();
  }

  async function remove(ref) {
    const idx = await userIndex();
    const i = idx.findIndex((x) => 'user:' + x.id === ref);
    if (i < 0) return;
    const [it] = idx.splice(i, 1);
    await dawRemoveFile((it.type === 'sample' ? 's-' + it.id + '.pcm' : 'm-' + it.id + '.json'));
    pcmCache.delete(ref);
    await saveIndex();
  }

  async function importFile(file) {
    const bytes = await file.arrayBuffer();
    const name = file.name.replace(/\.[^.]+$/, '');
    if (/\.midi?$/i.test(file.name)) {
      const clip = await midiFileApi((f, a, o) => engine.sessionCall(f, a, o))
        .readClip(bytes)
        .catch(() => dawParseMidi(bytes));
      return { type: 'midi', ref: await addMidi(name, clip), bytes };
    }
    const a = await dawDecodeAudio(engine, bytes);
    return { type: 'sample', ref: await addSample(name, a.chans, a.rate) };
  }

  // Original tempo and beat length of a loop: stored metadata, else analysed once in the engine and kept.
  let tempoCache = null;
  async function loopTempo(ref) {
    const it = await find(ref).catch(() => null);
    if (it && it.bpm > 0) return { bpm: it.bpm, beats: it.beats || (it.seconds ? (it.seconds * it.bpm) / 60 : 0) };
    if (!tempoCache) tempoCache = await dawReadJson(_DL_TEMPO, {}).then((v) => (v && typeof v === 'object' ? v : {}));
    if (tempoCache[ref]) return tempoCache[ref];
    const id = await poolId(ref).catch(() => -1);
    if (id < 0) return { bpm: 0, beats: 0 };
    const call = (fn, args, o) => engine.sessionCall(fn, args, o);
    const r = await analyseSample(call, id);
    const out = { bpm: Number.isFinite(r.bpm) ? Math.round(r.bpm * 100) / 100 : 0, beats: Number.isFinite(r.beats) ? Math.round(r.beats * 100) / 100 : 0 };
    tempoCache[ref] = out;
    dawWriteJson(_DL_TEMPO, tempoCache).catch(() => {});
    if (/^user:/.test(ref) && out.bpm > 0) update(ref, { bpm: out.bpm, beats: out.beats }).catch(() => {});
    return out;
  }

  // Audition at the original speed, or (sync on) warped to the project tempo in the engine.
  let previewSync = false;
  async function audition(ref) {
    const s = await loadSample(ref);
    const max = Math.round(s.rate * 8);
    const chans = s.chans.map((c) => (c.length > max ? c.subarray(0, max) : c));
    await engine.sessionCall('session_warp_set', [3, 0, 0, 0, 0, previewSync ? 1 : 0]);
    const id = await dawPreviewPcm(engine, chans, s.rate);
    if (previewSync && id >= 0) {
      const t = await loopTempo(ref).catch(() => null);
      const secs = chans[0].length / s.rate;
      if (t && t.bpm > 0) await engine.sessionCall('session_warp_cmd', [3, 0, 0, 0, 3, (secs * t.bpm) / 60]);
      else await warpCommand((fn, a, o) => engine.sessionCall(fn, a, o), { kind: 'preview' }, 0);
    }
    return id;
  }

  return {
    list,
    find,
    loadSample,
    loadMidi,
    poolId,
    addSample,
    addMidi,
    addKit,
    update,
    remove,
    importFile,
    audition,
    loopTempo,
    get previewSync() {
      return previewSync;
    },
    setPreviewSync(on) {
      previewSync = !!on;
      engine.sessionCall('session_warp_set', [3, 0, 0, 0, 0, previewSync ? 1 : 0]);
    },
    stopAudition: () => dawStopPreview(engine),
    onChange(fn) {
      listeners.add(fn);
      return () => listeners.delete(fn);
    },
  };
}

// The library sheet. `pick(item)` is called with the chosen item; `tab` is 'sample' | 'midi' | 'kit'.
// With `multi`, rows are ticked in order and `pickMany(items)` gets the selection.
export function openDawLibrarySheet(lib, { tab = 'sample', pickLabel = 'USE', pick, only, multi, pickMany } = {}) {
  const root = document.createElement('div');
  root.className = 'dl-root';
  const tabs = document.createElement('div');
  tabs.className = 'dl-tabs';
  const tools = document.createElement('div');
  tools.className = 'dl-tools';
  const search = document.createElement('input');
  search.type = 'search';
  search.className = 'dl-search';
  search.placeholder = 'Search name or tag';
  search.setAttribute('aria-label', 'Search the library');
  const importBtn = document.createElement('button');
  importBtn.type = 'button';
  importBtn.className = 'dl-btn dl-import';
  importBtn.textContent = 'IMPORT';
  const file = document.createElement('input');
  file.type = 'file';
  file.accept = 'audio/*,.wav,.mp3,.mid,.midi';
  file.multiple = true;
  file.hidden = true;
  const syncBtn = document.createElement('button');
  syncBtn.type = 'button';
  syncBtn.className = 'dl-btn dl-sync' + (lib.previewSync ? ' is-active' : '');
  syncBtn.textContent = 'SYNC';
  syncBtn.setAttribute('aria-pressed', String(!!lib.previewSync));
  syncBtn.setAttribute('aria-label', 'Audition loops at the song tempo');
  syncBtn.addEventListener('click', () => {
    lib.setPreviewSync(!lib.previewSync);
    syncBtn.classList.toggle('is-active', lib.previewSync);
    syncBtn.setAttribute('aria-pressed', String(lib.previewSync));
  });
  tools.append(search, syncBtn, importBtn, file);
  const listEl = document.createElement('div');
  listEl.className = 'dl-list';
  const status = document.createElement('div');
  status.className = 'dl-status';
  const chosen = [];
  const multiBtn = document.createElement('button');
  multiBtn.type = 'button';
  multiBtn.className = 'dl-btn dl-pick-many';
  multiBtn.hidden = !multi;
  const paintMulti = () => {
    multiBtn.textContent = pickLabel + ' (' + chosen.length + ')';
    multiBtn.disabled = !chosen.length;
  };
  paintMulti();
  multiBtn.addEventListener('click', () => {
    if (!chosen.length) return;
    handle.close();
    if (pickMany) pickMany(chosen.slice());
  });
  root.append(tabs, tools, multiBtn, listEl, status);

  let cur = tab;
  const TABS = [
    ['sample', 'SAMPLES'],
    ['midi', 'MIDI CLIPS'],
    ['kit', 'KITS'],
  ].filter(([id]) => !only || only.includes(id));
  const tabBtns = {};
  TABS.forEach(([id, label]) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'dl-tab';
    b.dataset.tab = id;
    b.textContent = label;
    b.addEventListener('click', () => {
      cur = id;
      render();
    });
    tabs.appendChild(b);
    tabBtns[id] = b;
  });

  const btn = (label, cls, fn, aria) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'dl-btn ' + cls;
    b.textContent = label;
    if (aria) b.setAttribute('aria-label', aria);
    b.addEventListener('click', (e) => {
      e.stopPropagation();
      fn();
    });
    return b;
  };

  let token = 0;
  async function render() {
    const my = ++token;
    Object.keys(tabBtns).forEach((k) => tabBtns[k].classList.toggle('is-active', k === cur));
    listEl.textContent = 'Loading…';
    const items = await lib.list(cur);
    if (my !== token) return;
    const q = search.value.trim().toLowerCase();
    const shown = items.filter((it) => !q || it.name.toLowerCase().includes(q) || (it.tags || []).some((t) => t.toLowerCase().includes(q)));
    listEl.innerHTML = '';
    if (!shown.length) {
      const e = document.createElement('div');
      e.className = 'dl-empty';
      e.textContent = cur === 'midi' ? 'No MIDI clips yet: import a .mid file or save the piano roll clip.' : 'Nothing here yet.';
      listEl.appendChild(e);
    }
    shown.slice(0, 400).forEach((it) => {
      const row = document.createElement('div');
      row.className = 'dl-row';
      row.dataset.ref = it.ref;
      const txt = document.createElement('div');
      txt.className = 'dl-row-text';
      const nm = document.createElement('div');
      nm.className = 'dl-row-name';
      nm.textContent = it.name;
      const meta = document.createElement('div');
      meta.className = 'dl-row-meta';
      const bits = [...(it.tags || [])];
      if (it.seconds) bits.push(it.seconds.toFixed(2) + ' s');
      if (it.bpm) bits.push(it.bpm + ' BPM');
      if (it.bars) bits.push(it.bars + ' bars');
      meta.textContent = bits.join(' · ');
      txt.append(nm, meta);
      row.appendChild(txt);
      if (it.type === 'sample') row.appendChild(btn('▶', 'dl-play', () => lib.audition(it.ref).catch((e) => (status.textContent = String(e.message || e))), 'Audition ' + it.name));
      if (!it.factory) {
        row.appendChild(
          btn('⋯', 'dl-more', async () => {
            const act = window.prompt(`${it.name}\nType a new name, "#tag1 tag2" to set tags, or "delete".`, it.name);
            if (act == null) return;
            const v = act.trim();
            if (v.toLowerCase() === 'delete') await lib.remove(it.ref);
            else if (v.startsWith('#')) await lib.update(it.ref, { tags: v.slice(1).split(/[\s,]+/).filter(Boolean) });
            else if (v) await lib.update(it.ref, { name: v });
            render();
          }, 'Rename, tag or delete ' + it.name)
        );
      }
      if (multi) {
        const at = () => chosen.findIndex((x) => x.ref === it.ref);
        const tick = btn(at() >= 0 ? String(at() + 1) : '+', 'dl-check' + (at() >= 0 ? ' is-active' : ''), () => {
          const i = at();
          if (i >= 0) chosen.splice(i, 1);
          else chosen.push(it);
          paintMulti();
          listEl.querySelectorAll('.dl-check').forEach((b) => {
            const k = chosen.findIndex((x) => x.ref === b.dataset.ref);
            b.textContent = k >= 0 ? String(k + 1) : '+';
            b.classList.toggle('is-active', k >= 0);
            b.setAttribute('aria-pressed', String(k >= 0));
          });
        }, 'Select ' + it.name);
        tick.dataset.ref = it.ref;
        tick.setAttribute('aria-pressed', String(at() >= 0));
        row.appendChild(tick);
      } else if (pick) {
        row.appendChild(
          btn(pickLabel, 'dl-pick', () => {
            handle.close();
            pick(it);
          })
        );
      }
      listEl.appendChild(row);
    });
  }

  importBtn.addEventListener('click', () => file.click());
  file.addEventListener('change', async () => {
    const files = [...file.files];
    file.value = '';
    for (const f of files) {
      status.textContent = 'Importing ' + f.name + '…';
      try {
        const r = await lib.importFile(f);
        cur = r.type;
        status.textContent = f.name + ' saved to the library.';
      } catch (e) {
        status.textContent = 'Could not import ' + f.name + ': ' + (e && e.message ? e.message : e);
      }
    }
    render();
  });
  search.addEventListener('input', render);

  const handle = openSheet({ title: 'LIBRARY', content: root, onClose: () => lib.stopAudition() });
  render();
  return handle;
}
