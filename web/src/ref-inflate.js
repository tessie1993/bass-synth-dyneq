// zlib (RFC 1950/1951) decoder for untrusted input: output capped, returns the bytes consumed so
// several streams stored back to back can be read one after the other.

const _RINF_LBASE = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const _RINF_LEXT = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const _RINF_DBASE = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
const _RINF_DEXT = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];
const _RINF_CLORDER = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

function _rinfFail(msg) {
  throw new Error(msg);
}

// Canonical Huffman table: counts per length + symbols sorted by code.
function _rinfTree(lengths, n) {
  const counts = new Uint16Array(16);
  const symbols = new Uint16Array(n);
  for (let i = 0; i < n; i++) counts[lengths[i]]++;
  counts[0] = 0;
  const offs = new Uint16Array(16);
  for (let i = 1; i < 16; i++) offs[i] = offs[i - 1] + counts[i - 1];
  for (let i = 0; i < n; i++) if (lengths[i]) symbols[offs[lengths[i]]++] = i;
  return { counts, symbols };
}

let _rinfFixed = null;
function _rinfFixedTrees() {
  if (_rinfFixed) return _rinfFixed;
  const l = new Uint8Array(288);
  for (let i = 0; i < 144; i++) l[i] = 8;
  for (let i = 144; i < 256; i++) l[i] = 9;
  for (let i = 256; i < 280; i++) l[i] = 7;
  for (let i = 280; i < 288; i++) l[i] = 8;
  const d = new Uint8Array(30).fill(5);
  _rinfFixed = { lit: _rinfTree(l, 288), dist: _rinfTree(d, 30) };
  return _rinfFixed;
}

// Decodes one zlib stream starting at `start`. Returns { data, end }.
export function refInflateZlib(src, start = 0, maxOut = 64 * 1024 * 1024) {
  const n = src.length;
  let p = start;
  if (p + 2 > n) _rinfFail('zlib header missing');
  const cmf = src[p];
  const flg = src[p + 1];
  if ((cmf & 15) !== 8 || (cmf >> 4) > 7 || ((cmf << 8) | flg) % 31 !== 0) _rinfFail('not zlib data');
  if (flg & 32) _rinfFail('zlib dictionary not supported');
  p += 2;
  let bitBuf = 0;
  let bitCnt = 0;
  const bits = (k) => {
    while (bitCnt < k) {
      if (p >= n) _rinfFail('compressed data is truncated');
      bitBuf |= src[p++] << bitCnt;
      bitCnt += 8;
    }
    const v = bitBuf & ((1 << k) - 1);
    bitBuf >>>= k;
    bitCnt -= k;
    return v;
  };
  const decodeSym = (t) => {
    let code = 0;
    let first = 0;
    let index = 0;
    for (let len = 1; len < 16; len++) {
      code |= bits(1);
      const c = t.counts[len];
      if (code - first < c) return t.symbols[index + code - first];
      index += c;
      first = (first + c) << 1;
      code <<= 1;
    }
    return _rinfFail('bad Huffman code');
  };
  let out = new Uint8Array(Math.min(maxOut, Math.max(1024, (n - start) * 4)));
  let o = 0;
  const grow = (need) => {
    if (o + need <= out.length) return;
    if (o + need > maxOut) _rinfFail('decompressed data is too large');
    const next = new Uint8Array(Math.min(maxOut, Math.max(o + need, out.length * 2)));
    next.set(out.subarray(0, o));
    out = next;
  };
  let last = 0;
  while (!last) {
    last = bits(1);
    const type = bits(2);
    if (type === 0) {
      bitBuf = 0;
      bitCnt = 0;
      if (p + 4 > n) _rinfFail('compressed data is truncated');
      const len = src[p] | (src[p + 1] << 8);
      const nlen = src[p + 2] | (src[p + 3] << 8);
      p += 4;
      if ((len ^ 0xffff) !== nlen) _rinfFail('stored block is corrupt');
      if (p + len > n) _rinfFail('compressed data is truncated');
      grow(len);
      out.set(src.subarray(p, p + len), o);
      o += len;
      p += len;
      continue;
    }
    let lit;
    let dist;
    if (type === 1) {
      ({ lit, dist } = _rinfFixedTrees());
    } else if (type === 2) {
      const hlit = bits(5) + 257;
      const hdist = bits(5) + 1;
      const hclen = bits(4) + 4;
      if (hlit > 286 || hdist > 30) _rinfFail('bad code lengths');
      const cl = new Uint8Array(19);
      for (let i = 0; i < hclen; i++) cl[_RINF_CLORDER[i]] = bits(3);
      const clt = _rinfTree(cl, 19);
      const lens = new Uint8Array(hlit + hdist);
      for (let i = 0; i < hlit + hdist; ) {
        const sym = decodeSym(clt);
        if (sym < 16) { lens[i++] = sym; continue; }
        let rep;
        let val = 0;
        if (sym === 16) {
          if (!i) _rinfFail('bad code lengths');
          val = lens[i - 1];
          rep = 3 + bits(2);
        } else if (sym === 17) rep = 3 + bits(3);
        else rep = 11 + bits(7);
        if (i + rep > hlit + hdist) _rinfFail('bad code lengths');
        while (rep--) lens[i++] = val;
      }
      lit = _rinfTree(lens.subarray(0, hlit), hlit);
      dist = _rinfTree(lens.subarray(hlit), hdist);
    } else {
      _rinfFail('bad block type');
    }
    for (;;) {
      const sym = decodeSym(lit);
      if (sym < 256) {
        grow(1);
        out[o++] = sym;
      } else if (sym === 256) {
        break;
      } else {
        const li = sym - 257;
        if (li >= 29) _rinfFail('bad length code');
        const len = _RINF_LBASE[li] + bits(_RINF_LEXT[li]);
        const di = decodeSym(dist);
        if (di >= 30) _rinfFail('bad distance code');
        const d = _RINF_DBASE[di] + bits(_RINF_DEXT[di]);
        if (d > o) _rinfFail('bad distance');
        grow(len);
        for (let k = 0; k < len; k++, o++) out[o] = out[o - d];
      }
    }
  }
  if (p + 4 > n) _rinfFail('zlib checksum missing');
  const data = out.subarray(0, o);
  let a = 1;
  let b = 0;
  for (let i = 0; i < o; i += 4096) {
    const e = Math.min(o, i + 4096);
    for (let k = i; k < e; k++) { a += data[k]; b += a; }
    a %= 65521;
    b %= 65521;
  }
  const want = ((src[p] << 24) | (src[p + 1] << 16) | (src[p + 2] << 8) | src[p + 3]) >>> 0;
  if (((b << 16) | a) >>> 0 !== want) _rinfFail('zlib checksum mismatch');
  return { data, end: p + 4 };
}
