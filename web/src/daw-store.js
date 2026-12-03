// Device storage for the library and projects: origin private file system, IndexedDB when it is missing.
const DIR = 'daw';
const IDB_NAME = 'bass-synth-daw';

let backendPromise = null;

async function opfsBackend() {
  if (!navigator.storage || typeof navigator.storage.getDirectory !== 'function') return null;
  const root = await navigator.storage.getDirectory();
  const dir = await root.getDirectoryHandle(DIR, { create: true });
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

function idbBackend() {
  return new Promise((resolve, reject) => {
    if (!globalThis.indexedDB) {
      reject(new Error('No device storage'));
      return;
    }
    const req = indexedDB.open(IDB_NAME, 1);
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

function backend() {
  if (!backendPromise) {
    backendPromise = opfsBackend()
      .catch(() => null)
      .then((b) => b || idbBackend())
      .catch(() => memoryBackend());
  }
  return backendPromise;
}

function memoryBackend() {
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

export async function storeKind() {
  return (await backend()).kind;
}

export async function writeJson(name, obj) {
  await (await backend()).write(name, new Blob([JSON.stringify(obj)], { type: 'application/json' }));
}

export async function readJson(name, fallback = null) {
  const buf = await (await backend()).read(name);
  if (!buf) return fallback;
  try {
    return JSON.parse(new TextDecoder().decode(buf));
  } catch (_) {
    return fallback;
  }
}

// Channels of PCM as one float32 file: [channels, rate, frames, ...ch0, ...ch1]
export async function writePcm(name, chans, rate) {
  const frames = chans[0].length;
  const head = new Float32Array([chans.length, rate, frames]);
  await (await backend()).write(name, new Blob([head, ...chans]));
}

export async function readPcm(name) {
  const buf = await (await backend()).read(name);
  if (!buf || buf.byteLength < 12) return null;
  const head = new Float32Array(buf, 0, 3);
  const n = head[0] | 0;
  const frames = head[2] | 0;
  const chans = [];
  for (let c = 0; c < n; c++) chans.push(new Float32Array(buf, 12 + c * frames * 4, frames));
  return { chans, rate: head[1] };
}

export async function writeBytes(name, bytes) {
  await (await backend()).write(name, new Blob([bytes]));
}

export async function readBytes(name) {
  return (await backend()).read(name);
}

export async function removeFile(name) {
  await (await backend()).remove(name);
}
