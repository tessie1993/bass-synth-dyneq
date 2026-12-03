// Device storage for the library and projects: origin private file system, IndexedDB when it is missing.
const _DS_DIR = 'daw';
const _DS_IDB = 'bass-synth-daw';

let _dsBackendPromise = null;

async function _dsOpfs() {
  if (!navigator.storage || typeof navigator.storage.getDirectory !== 'function') return null;
  const root = await navigator.storage.getDirectory();
  const dir = await root.getDirectoryHandle(_DS_DIR, { create: true });
  const probe = await dir.getFileHandle('.probe', { create: true });
  if (typeof probe.createWritable !== 'function') return null;
  const w = await probe.createWritable();
  await w.write('1');
  await w.close();
  return {
    kind: 'opfs',
    async write(name, data) {
      const h = await dir.getFileHandle(name, { create: true });
      const out = await h.createWritable();
      await out.write(data);
      await out.close();
    },
    async read(name) {
      try {
        const h = await dir.getFileHandle(name);
        return await (await h.getFile()).arrayBuffer();
      } catch (_) {
        return null;
      }
    },
    async remove(name) {
      try {
        await dir.removeEntry(name);
      } catch (_) {}
    },
  };
}

function _dsIdb() {
  return new Promise((resolve, reject) => {
    if (!globalThis.indexedDB) {
      reject(new Error('No device storage'));
      return;
    }
    const req = indexedDB.open(_DS_IDB, 1);
    req.onupgradeneeded = () => req.result.createObjectStore('files');
    req.onerror = () => reject(req.error);
    req.onsuccess = () => {
      const db = req.result;
      const tx = (mode, fn) =>
        new Promise((res, rej) => {
          const t = db.transaction('files', mode);
          const r = fn(t.objectStore('files'));
          t.oncomplete = () => res(r && 'result' in r ? r.result : undefined);
          t.onerror = () => rej(t.error);
        });
      resolve({
        kind: 'idb',
        write: (name, data) => tx('readwrite', (s) => s.put(data instanceof Blob ? data : new Blob([data]), name)),
        async read(name) {
          const b = await tx('readonly', (s) => s.get(name));
          return b ? await b.arrayBuffer() : null;
        },
        remove: (name) => tx('readwrite', (s) => s.delete(name)),
      });
    };
  });
}

function _dsBackend() {
  if (!_dsBackendPromise) {
    _dsBackendPromise = _dsOpfs()
      .catch(() => null)
      .then((b) => b || _dsIdb())
      .catch(() => _dsMemory());
  }
  return _dsBackendPromise;
}

function _dsMemory() {
  const m = new Map();
  return {
    kind: 'memory',
    async write(name, data) {
      m.set(name, data instanceof Blob ? await data.arrayBuffer() : data.buffer ? data.buffer.slice(0) : new TextEncoder().encode(String(data)).buffer);
    },
    async read(name) {
      return m.has(name) ? m.get(name) : null;
    },
    async remove(name) {
      m.delete(name);
    },
  };
}

export async function dawStoreKind() {
  return (await _dsBackend()).kind;
}

export async function dawWriteJson(name, obj) {
  await (await _dsBackend()).write(name, new Blob([JSON.stringify(obj)], { type: 'application/json' }));
}

export async function dawReadJson(name, fallback = null) {
  const buf = await (await _dsBackend()).read(name);
  if (!buf) return fallback;
  try {
    return JSON.parse(new TextDecoder().decode(buf));
  } catch (_) {
    return fallback;
  }
}

// Channels of PCM as one float32 file: [channels, rate, frames, ...ch0, ...ch1]
export async function dawWritePcm(name, chans, rate) {
  const frames = chans[0].length;
  const head = new Float32Array([chans.length, rate, frames]);
  await (await _dsBackend()).write(name, new Blob([head, ...chans]));
}

export async function dawReadPcm(name) {
  const buf = await (await _dsBackend()).read(name);
  if (!buf || buf.byteLength < 12) return null;
  const head = new Float32Array(buf, 0, 3);
  const n = head[0] | 0;
  const frames = head[2] | 0;
  const chans = [];
  for (let c = 0; c < n; c++) chans.push(new Float32Array(buf, 12 + c * frames * 4, frames));
  return { chans, rate: head[1] };
}

export async function dawWriteBytes(name, bytes) {
  await (await _dsBackend()).write(name, new Blob([bytes]));
}

export async function dawReadBytes(name) {
  return (await _dsBackend()).read(name);
}

export async function dawRemoveFile(name) {
  await (await _dsBackend()).remove(name);
}
