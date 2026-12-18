// Device storage for sequencer banks, imported tables and samples, user presets: origin private file system,
// IndexedDB when it is missing or cannot write files (no createWritable), memory when neither opens.
const _DS_DIR = 'daw';
const _DS_IDB = 'bass-synth-daw';

let _dsBackendPromise = null;

// File names may not hold '/' on the origin private file system: names such as 'user-tables/4' are escaped.
const _dsName = (name) => encodeURIComponent(name).replace(/\*/g, '%2A');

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
      const h = await dir.getFileHandle(_dsName(name), { create: true });
      const out = await h.createWritable();
      await out.write(data);
      await out.close();
    },
    async read(name) {
      try {
        const h = await dir.getFileHandle(_dsName(name));
        return await (await h.getFile()).arrayBuffer();
      } catch (_) {
        return null;
      }
    },
    async remove(name) {
      try {
        await dir.removeEntry(_dsName(name));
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
      let buf;
      if (data instanceof Blob) buf = await data.arrayBuffer();
      else if (ArrayBuffer.isView(data)) buf = data.buffer.slice(data.byteOffset, data.byteOffset + data.byteLength);
      else if (data instanceof ArrayBuffer) buf = data.slice(0);
      else buf = new TextEncoder().encode(String(data)).buffer;
      m.set(name, buf);
    },
    async read(name) {
      return m.has(name) ? m.get(name) : null;
    },
    async remove(name) {
      m.delete(name);
    },
  };
}

// 'opfs', 'idb' or 'memory' (nothing survives a reload).
export async function storeBackendKind() {
  return (await _dsBackend()).kind;
}

export async function storeWriteJson(name, obj) {
  await (await _dsBackend()).write(name, new Blob([JSON.stringify(obj)], { type: 'application/json' }));
}

export async function storeReadJson(name, fallback = null) {
  const buf = await (await _dsBackend()).read(name);
  if (!buf) return fallback;
  try {
    return JSON.parse(new TextDecoder().decode(buf));
  } catch (_) {
    return fallback;
  }
}

// Channels of PCM as one float32 file: [channels, rate, frames, ...ch0, ...ch1]
export async function storeWritePcm(name, chans, rate) {
  const frames = chans[0].length;
  const head = new Float32Array([chans.length, rate, frames]);
  await (await _dsBackend()).write(name, new Blob([head, ...chans]));
}

export async function storeReadPcm(name) {
  const buf = await (await _dsBackend()).read(name);
  const headFloats = 3;
  const bpe = Float32Array.BYTES_PER_ELEMENT;
  const headBytes = headFloats * bpe;
  if (!buf || buf.byteLength < headBytes) return null;
  const head = new Float32Array(buf, 0, headFloats);
  const n = head[0] | 0;
  const frames = head[2] | 0;
  const frameBytes = frames * bpe;
  if (n < 0 || frames < 0 || headBytes + n * frameBytes > buf.byteLength) return null;
  const chans = [];
  for (let c = 0; c < n; c++) chans.push(new Float32Array(buf, headBytes + c * frameBytes, frames));
  return { chans, rate: head[1] };
}

export async function storeWriteBytes(name, bytes) {
  await (await _dsBackend()).write(name, new Blob([bytes]));
}

export async function storeReadBytes(name) {
  return (await _dsBackend()).read(name);
}

export async function storeRemoveFile(name) {
  await (await _dsBackend()).remove(name);
}
