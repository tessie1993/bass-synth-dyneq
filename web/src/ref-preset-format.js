// Reference preset container reader: magic + JSON header + zstd-compressed CBOR body.
// Every failure surfaces as a RefPresetError with a message fit for the user.

import { refZstdDecompress } from './ref-zstd.js';
import { refInflateZlib } from './ref-inflate.js';

// File-format facts needed to recognise a reference preset (the only place these strings live).
export const REF_PRESET_FORMAT = Object.freeze({
  extension: '.SerumPreset',
  magic: 'XferJson\u0000',
  presetFileType: 'SerumPreset',
  bodyFormat: 2,
  legacyExtension: '.fxp',
  legacyMagic: 'CcnK',
  legacyChunkMagic: 'FPCh',
  legacyPluginId: 'XfsX',
  shapeExtension: '.XferShape',
  shapeFileType: 'XferShape',
  legacyShapeExtension: '.shp',
  legacyShapeMagic: 'SERUMSHP',
});

export const REF_PRESET_LIMITS = Object.freeze({
  maxFileBytes: 128 * 1024 * 1024,
  maxHeaderBytes: 1024 * 1024,
  maxBodyBytes: 192 * 1024 * 1024,
  maxDepth: 48,
});

export class RefPresetError extends Error {
  constructor(code, message) {
    super(message);
    this.name = 'RefPresetError';
    this.code = code;
  }
}

function _rpFail(code, message) {
  throw new RefPresetError(code, message);
}

function _rpBytes(input) {
  if (input instanceof Uint8Array) return input;
  if (input instanceof ArrayBuffer) return new Uint8Array(input);
  if (ArrayBuffer.isView(input)) return new Uint8Array(input.buffer, input.byteOffset, input.byteLength);
  return _rpFail('input', 'Not a file');
}

function _rpU32(b, o) {
  return (b[o] | (b[o + 1] << 8) | (b[o + 2] << 16) | (b[o + 3] << 24)) >>> 0;
}

// Splits a file into its parsed header and the still-compressed body.
export function readRefPresetContainer(input, limits = REF_PRESET_LIMITS, fileType = REF_PRESET_FORMAT.presetFileType) {
  const b = _rpBytes(input);
  if (b.length > limits.maxFileBytes) _rpFail('size', `File is too large (${Math.round(b.length / 1048576)} MB)`);
  const magic = REF_PRESET_FORMAT.magic;
  if (b.length < magic.length + 8) _rpFail('magic', 'Not a reference preset file (too short)');
  for (let i = 0; i < magic.length; i++) {
    if (b[i] !== magic.charCodeAt(i)) _rpFail('magic', 'Not a reference preset file (unknown format)');
  }
  let o = magic.length;
  const headLen = _rpU32(b, o);
  if (_rpU32(b, o + 4) !== 0 || headLen > limits.maxHeaderBytes) _rpFail('header', 'Preset header is too large');
  o += 8;
  if (o + headLen + 8 > b.length) _rpFail('truncated', 'Preset file is truncated (header)');
  let header;
  try {
    header = JSON.parse(new TextDecoder('utf-8').decode(b.subarray(o, o + headLen)));
  } catch (_) {
    _rpFail('header', 'Preset header is not valid JSON');
  }
  if (!header || typeof header !== 'object' || Array.isArray(header)) _rpFail('header', 'Preset header is not an object');
  if (header.fileType != null && header.fileType !== fileType) {
    _rpFail('type', `This file is a "${String(header.fileType).slice(0, 40)}", not a preset`);
  }
  o += headLen;
  const bodyLen = _rpU32(b, o);
  const format = _rpU32(b, o + 4);
  o += 8;
  if (format !== REF_PRESET_FORMAT.bodyFormat) _rpFail('format', `Unsupported preset body format ${format}`);
  if (bodyLen === 0) _rpFail('body', 'Preset body is empty');
  if (bodyLen > limits.maxBodyBytes) _rpFail('size', `Preset body is too large (${Math.round(bodyLen / 1048576)} MB)`);
  if (o >= b.length) _rpFail('truncated', 'Preset file is truncated (body)');
  return { header, bodyLength: bodyLen, compressed: b.subarray(o) };
}

// zstd frame -> exactly `length` bytes; anything else is an error (decompression-bomb guard).
export function refInflateBody(compressed, length) {
  const z = compressed;
  if (z.length < 6 || z[0] !== 0x28 || z[1] !== 0xb5 || z[2] !== 0x2f || z[3] !== 0xfd) {
    _rpFail('body', 'Preset body is not zstd data');
  }
  const fhd = z[4];
  const fcsFlag = fhd >> 6;
  const single = (fhd >> 5) & 1;
  const dictFlag = fhd & 3;
  if (dictFlag) _rpFail('body', 'Preset body needs a zstd dictionary (unsupported)');
  if (fcsFlag === 0 && !single) _rpFail('body', 'Preset body does not declare its size');
  let p = 5 + (single ? 0 : 1);
  const fcsBytes = fcsFlag === 0 ? 1 : 1 << fcsFlag;
  let declared = 0;
  for (let i = fcsBytes - 1; i >= 0; i--) declared = declared * 256 + (z[p + i] || 0);
  if (fcsFlag === 1) declared += 256;
  if (declared !== length) _rpFail('body', 'Preset body size does not match its header');
  const out = new Uint8Array(length);
  let res;
  try {
    res = refZstdDecompress(z, out);
  } catch (err) {
    _rpFail('body', `Preset body is corrupt (${err && err.message ? err.message : 'zstd'})`);
  }
  if (!res || res.length !== length) _rpFail('body', 'Preset body is corrupt (size)');
  return res;
}

// Minimal CBOR (RFC 8949) decoder: maps become null-prototype objects, long float arrays become Float32Array.
export function decodeRefCbor(bytes, maxDepth = REF_PRESET_LIMITS.maxDepth) {
  const b = bytes;
  const dv = new DataView(b.buffer, b.byteOffset, b.byteLength);
  const td = new TextDecoder('utf-8');
  const n = b.length;
  let p = 0;
  const need = (k) => {
    if (p + k > n) _rpFail('cbor', 'Preset body is truncated');
  };
  const arg = (info) => {
    if (info < 24) return info;
    if (info === 24) { need(1); return b[p++]; }
    if (info === 25) { need(2); const v = dv.getUint16(p); p += 2; return v; }
    if (info === 26) { need(4); const v = dv.getUint32(p); p += 4; return v; }
    if (info === 27) {
      need(8);
      const v = dv.getUint32(p) * 4294967296 + dv.getUint32(p + 4);
      p += 8;
      return v;
    }
    return _rpFail('cbor', 'Preset body has an invalid length field');
  };
  const half = (h) => {
    const e = (h >> 10) & 31;
    const m = h & 1023;
    const v = e === 0 ? m * 5.960464477539063e-8 : e === 31 ? (m ? NaN : Infinity) : (1 + m / 1024) * 2 ** (e - 15);
    return h & 0x8000 ? -v : v;
  };
  const chunks = (major) => {
    const parts = [];
    let total = 0;
    for (;;) {
      need(1);
      if (b[p] === 0xff) { p++; break; }
      const ib = b[p++];
      if (ib >> 5 !== major || (ib & 31) === 31) _rpFail('cbor', 'Preset body has a malformed string');
      const len = arg(ib & 31);
      need(len);
      parts.push(b.subarray(p, p + len));
      p += len;
      total += len;
    }
    const out = new Uint8Array(total);
    let o = 0;
    for (const c of parts) { out.set(c, o); o += c.length; }
    return out;
  };
  const item = (depth) => {
    if (depth > maxDepth) _rpFail('cbor', 'Preset body is nested too deeply');
    need(1);
    const ib = b[p++];
    const major = ib >> 5;
    const info = ib & 31;
    switch (major) {
      case 0: return arg(info);
      case 1: return -1 - arg(info);
      case 2:
      case 3: {
        let raw;
        if (info === 31) raw = chunks(major);
        else {
          const len = arg(info);
          need(len);
          raw = b.subarray(p, p + len);
          p += len;
        }
        return major === 3 ? td.decode(raw) : raw.slice();
      }
      case 4: {
        if (info === 31) {
          const arr = [];
          for (;;) {
            need(1);
            if (b[p] === 0xff) { p++; return arr; }
            arr.push(item(depth + 1));
          }
        }
        const len = arg(info);
        if (len > n - p) _rpFail('cbor', 'Preset body is truncated (array)');
        if (len >= 256 && b[p] === 0xfa) {
          const fa = new Float32Array(len);
          let i = 0;
          for (; i < len; i++) {
            need(1);
            const h = b[p];
            if (h !== 0xfa) break;
            need(5);
            fa[i] = dv.getFloat32(p + 1);
            p += 5;
          }
          if (i === len) return fa;
          const arr = Array.from(fa.subarray(0, i));
          for (; i < len; i++) arr.push(item(depth + 1));
          return arr;
        }
        const arr = new Array(len);
        for (let i = 0; i < len; i++) arr[i] = item(depth + 1);
        return arr;
      }
      case 5: {
        const obj = Object.create(null);
        const put = () => {
          const k = item(depth + 1);
          obj[typeof k === 'string' ? k : String(k)] = item(depth + 1);
        };
        if (info === 31) {
          for (;;) {
            need(1);
            if (b[p] === 0xff) { p++; return obj; }
            put();
          }
        }
        const len = arg(info);
        if (len > (n - p) / 2) _rpFail('cbor', 'Preset body is truncated (map)');
        for (let i = 0; i < len; i++) put();
        return obj;
      }
      case 6:
        arg(info);
        return item(depth + 1);
      default:
        if (info === 20) return false;
        if (info === 21) return true;
        if (info === 22) return null;
        if (info === 23) return undefined;
        if (info === 24) { need(1); p++; return undefined; }
        if (info === 25) { need(2); const v = half(dv.getUint16(p)); p += 2; return v; }
        if (info === 26) { need(4); const v = dv.getFloat32(p); p += 4; return v; }
        if (info === 27) { need(8); const v = dv.getFloat64(p); p += 8; return v; }
        if (info < 20) return undefined;
        return _rpFail('cbor', 'Preset body has an invalid item');
    }
  };
  const value = item(0);
  if (p !== n) _rpFail('cbor', 'Preset body has trailing data');
  return value;
}

// Whole pipeline: file bytes -> { header, data } (data = the decoded parameter tree).
export function parseRefPreset(input, limits = REF_PRESET_LIMITS, fileType = REF_PRESET_FORMAT.presetFileType) {
  try {
    const c = readRefPresetContainer(input, limits, fileType);
    const body = refInflateBody(c.compressed, c.bodyLength);
    const data = decodeRefCbor(body, limits.maxDepth);
    if (!data || typeof data !== 'object' || Array.isArray(data) || data instanceof Uint8Array) {
      _rpFail('cbor', 'Preset body is not a parameter map');
    }
    return { header: c.header, data };
  } catch (err) {
    if (err instanceof RefPresetError) throw err;
    throw new RefPresetError('internal', `Could not read preset (${err && err.message ? err.message : String(err)})`);
  }
}

export const REF_LEGACY_LIMITS = Object.freeze({
  maxFileBytes: 64 * 1024 * 1024,
  minBlobBytes: 0x4b00,
  maxBlobBytes: 1024 * 1024,
  maxExtraBytes: 96 * 1024 * 1024,
});

function _rpAscii(b, o, len) {
  let s = '';
  for (let i = 0; i < len; i++) s += String.fromCharCode(b[o + i]);
  return s;
}

function _rpU32be(b, o) {
  return ((b[o] << 24) | (b[o + 1] << 16) | (b[o + 2] << 8) | b[o + 3]) >>> 0;
}

// Older LFO shape file: magic, five u32, u32 flags; curve, x and y arrays of 480 doubles each;
// u32, u32, u32 point count. Returns the same curve record the newer files carry.
export function readRefLegacyShape(input) {
  const b = _rpBytes(input);
  const magic = REF_PRESET_FORMAT.legacyShapeMagic;
  const arrays = 0x20;
  const cap = 480;
  const tail = arrays + 8 * 3 * cap;
  if (b.length < tail + 12 || b.length > 65536 || _rpAscii(b, 0, magic.length) !== magic) _rpFail('magic', 'Not a reference LFO shape file');
  const dv = new DataView(b.buffer, b.byteOffset, b.byteLength);
  const n = dv.getUint32(tail + 8, true);
  if (n < 1 || n >= cap) _rpFail('body', 'LFO shape has an invalid point count');
  const read = (k) => {
    const out = new Float64Array(n + 1);
    for (let i = 0; i <= n; i++) {
      const v = dv.getFloat64(arrays + 8 * (k * cap + i), true);
      out[i] = Number.isFinite(v) ? v : 0;
    }
    return out;
  };
  return { curveVals: read(0), xVals: read(1), yVals: read(2), numPoints: n };
}

export function isRefLegacyShape(input) {
  const b = _rpBytes(input);
  const magic = REF_PRESET_FORMAT.legacyShapeMagic;
  return b.length >= magic.length && _rpAscii(b, 0, magic.length) === magic;
}

export function readRefShape(input) {
  if (isRefLegacyShape(input)) return readRefLegacyShape(input);
  const { data } = parseRefPreset(input, REF_PRESET_LIMITS, REF_PRESET_FORMAT.shapeFileType);
  const lfo = data.LFO;
  if (!lfo || typeof lfo !== 'object' || !lfo.xVals) _rpFail('body', 'LFO shape file holds no curve');
  return lfo;
}

export function isRefLegacyPreset(input) {
  const b = _rpBytes(input);
  return b.length >= 60 && _rpAscii(b, 0, 4) === REF_PRESET_FORMAT.legacyMagic;
}

// Older preset format: big-endian program header, opaque chunk = zlib(parameter blob)
// [+ zlib(embedded tables and tuning)] + u32 LE length of the first compressed stream.
export function readRefLegacyPreset(input, limits = REF_LEGACY_LIMITS) {
  try {
    const b = _rpBytes(input);
    if (b.length > limits.maxFileBytes) _rpFail('size', `File is too large (${Math.round(b.length / 1048576)} MB)`);
    if (b.length < 64 || _rpAscii(b, 0, 4) !== REF_PRESET_FORMAT.legacyMagic) _rpFail('magic', 'Not a reference preset file (unknown format)');
    const kind = _rpAscii(b, 8, 4);
    if (kind !== REF_PRESET_FORMAT.legacyChunkMagic) _rpFail('type', kind === 'FxCk' ? 'Preset stores no chunk (unsupported)' : 'Not a single-preset file');
    if (_rpAscii(b, 16, 4) !== REF_PRESET_FORMAT.legacyPluginId) _rpFail('type', 'Preset belongs to another plug-in');
    let name = '';
    for (let i = 28; i < 56 && b[i]; i++) name += String.fromCharCode(b[i] < 32 || b[i] > 126 ? 63 : b[i]);
    const chunkLen = _rpU32be(b, 56);
    if (chunkLen < 8 || 60 + chunkLen > b.length) _rpFail('truncated', 'Preset file is truncated (chunk)');
    const chunk = b.subarray(60, 60 + chunkLen);
    let main;
    try {
      main = refInflateZlib(chunk, 0, limits.maxBlobBytes);
    } catch (err) {
      _rpFail('body', `Preset data is corrupt (${err.message})`);
    }
    if (main.data.length < limits.minBlobBytes) _rpFail('body', 'Preset data is too short');
    let extra = null;
    let p = main.end;
    if (p + 2 <= chunk.length && chunk[p] === 0x78) {
      try {
        const x = refInflateZlib(chunk, p, limits.maxExtraBytes);
        extra = x.data;
        p = x.end;
      } catch (_) {
        extra = null;
      }
    }
    return { name: name.trim(), blob: main.data, extra, tail: chunk.subarray(p) };
  } catch (err) {
    if (err instanceof RefPresetError) throw err;
    throw new RefPresetError('internal', `Could not read preset (${err && err.message ? err.message : String(err)})`);
  }
}
