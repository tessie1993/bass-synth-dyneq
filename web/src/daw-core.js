// Engine pool uploads, engine preview, file decoding and MIDI parsing for the arrangement and library.
export const DAW_PPQN = 960;
const _DAW_CHUNK = 65536;

// Copies PCM channels into a new engine pool sample; resolves to its id or -1.
export async function dawUploadSample(engine, chans, rate) {
  const frames = chans[0] ? chans[0].length : 0;
  if (!frames) return -1;
  const r = await engine.sessionCall('session_sample_alloc', [frames, chans.length, rate]);
  const id = r.value;
  if (id < 0) return -1;
  for (let c = 0; c < chans.length; c++) {
    for (let off = 0; off < frames; off += _DAW_CHUNK) {
      const part = chans[c].subarray(off, Math.min(frames, off + _DAW_CHUNK));
      await engine.sessionCall('session_sample_write', [id, c, off, part.length], { pcm: part });
    }
  }
  return id;
}

let _dawPreviewId = -1;
let _dawPreviewToken = 0;

// Plays PCM once through the engine preview voice.
export async function dawPreviewPcm(engine, chans, rate, gain = 0.7) {
  const token = ++_dawPreviewToken;
  if (engine.getStatus && !engine.getStatus().running && engine.ensureRunning) {
    try {
      await engine.ensureRunning();
    } catch (_) {}
  }
  if (_dawPreviewId >= 0) {
    engine.sessionCall('session_sample_free', [_dawPreviewId]);
    _dawPreviewId = -1;
  }
  const id = await dawUploadSample(engine, chans, rate);
  if (token !== _dawPreviewToken) {
    if (id >= 0) engine.sessionCall('session_sample_free', [id]);
    return -1;
  }
  _dawPreviewId = id;
  if (id >= 0) engine.sessionCall('session_preview', [id, gain]);
  return id;
}

// Plays a sample already in the pool.
export function dawPreviewPool(engine, id, gain = 0.7) {
  _dawPreviewToken++;
  if (engine.ensureRunning) Promise.resolve(engine.ensureRunning()).catch(() => {});
  return engine.sessionCall('session_preview', [id, gain]);
}

export function dawStopPreview(engine) {
  _dawPreviewToken++;
  return engine.sessionCall('session_preview', [-1, 0]);
}

// Decodes an audio file to channels (decoding only; playback stays in the engine).
export async function dawDecodeAudio(engine, bytes) {
  const ctx = (engine.getAudioContext && engine.getAudioContext()) || new OfflineAudioContext(2, 1, 44100);
  const buf = await ctx.decodeAudioData(bytes.slice(0));
  const chans = [];
  for (let c = 0; c < Math.min(2, buf.numberOfChannels); c++) chans.push(new Float32Array(buf.getChannelData(c)));
  return { chans, rate: buf.sampleRate };
}

// Standard MIDI file -> { notes: [{start, len, pitch, vel}], length } in ticks at DAW_PPQN.
export function dawParseMidi(bytes) {
  const dv = new DataView(bytes);
  let p = 0;
  const str = (n) => String.fromCharCode(...new Uint8Array(bytes, p, n));
  if (str(4) !== 'MThd') throw new Error('Not a MIDI file');
  const hlen = dv.getUint32(4);
  const ntracks = dv.getUint16(10);
  const div = dv.getUint16(12);
  if (div & 0x8000) throw new Error('Time-code MIDI files are not supported');
  const scale = DAW_PPQN / div;
  p = 8 + hlen;
  const notes = [];
  for (let t = 0; t < ntracks && p + 8 <= dv.byteLength; t++) {
    const id = str(4);
    const len = dv.getUint32(p + 4);
    let q = p + 8;
    const end = Math.min(dv.byteLength, q + len);
    p = end;
    if (id !== 'MTrk') continue;
    let tick = 0;
    let status = 0;
    const open = new Map();
    const vlq = () => {
      let v = 0;
      for (let i = 0; i < 4 && q < end; i++) {
        const b = dv.getUint8(q++);
        v = (v << 7) | (b & 0x7f);
        if (!(b & 0x80)) break;
      }
      return v;
    };
    while (q < end) {
      tick += vlq();
      let b = dv.getUint8(q);
      if (b & 0x80) {
        status = b;
        q++;
      }
      const hi = status & 0xf0;
      if (status === 0xff) {
        q++;
        q += vlq();
        continue;
      }
      if (status === 0xf0 || status === 0xf7) {
        q += vlq();
        continue;
      }
      const d1 = dv.getUint8(q++);
      const d2 = hi === 0xc0 || hi === 0xd0 ? 0 : dv.getUint8(q++);
      const key = (status & 15) * 128 + d1;
      if (hi === 0x90 && d2 > 0) {
        if (!open.has(key)) open.set(key, []);
        open.get(key).push({ start: tick, vel: d2 / 127 });
      } else if (hi === 0x80 || (hi === 0x90 && d2 === 0)) {
        const s = open.get(key);
        const on = s && s.shift();
        if (on) notes.push({ start: on.start * scale, len: Math.max(1, (tick - on.start) * scale), pitch: d1, vel: on.vel });
      }
    }
  }
  notes.sort((a, b) => a.start - b.start || a.pitch - b.pitch);
  const last = notes.reduce((m, n) => Math.max(m, n.start + n.len), 0);
  const bar = DAW_PPQN * 4;
  return { notes, length: Math.max(bar, Math.ceil(last / bar) * bar) };
}

// The synth clip slot (params 1930, 1940..1999) as ticks.
export function dawReadClipSlot(engine) {
  const len16 = Math.max(1, Math.round(engine.getParam(1930) || 16));
  const notes = [];
  for (let k = 0; k < 60; k++) {
    const v = engine.getParam(1940 + k);
    if (!(v >= 1)) continue;
    const u = Math.round(v) - 1;
    notes.push({ start: (u & 127) * 120, len: (((u >> 7) & 63) + 1) * 120, pitch: (u >> 13) & 127, vel: (((u >> 20) & 15) + 1) / 16 });
  }
  notes.sort((a, b) => a.start - b.start);
  return { notes, length: len16 * 240 };
}

// Writes notes into the synth clip slot (quantised to 1/32, first 60 notes).
export function dawWriteClipSlot(engine, clip) {
  const len16 = Math.max(1, Math.min(128, Math.ceil(clip.length / 240)));
  engine.setParam(1930, len16, true);
  const fit = clip.notes.filter((n) => n.start < len16 * 240).slice(0, 60);
  for (let k = 0; k < 60; k++) {
    const n = fit[k];
    if (!n) {
      engine.setParam(1940 + k, 0);
      continue;
    }
    const start = Math.max(0, Math.min(127, Math.round(n.start / 120)));
    const len = Math.max(1, Math.min(64, Math.round(n.len / 120)));
    const vel = Math.max(0, Math.min(15, Math.round(n.vel * 16) - 1));
    engine.setParam(1940 + k, (start | ((len - 1) << 7) | ((n.pitch & 127) << 13) | (vel << 20)) + 1);
  }
}

export function dawNotesPcm(notes) {
  const out = new Float32Array(notes.length * 5);
  notes.forEach((n, i) => out.set([n.start, n.len, n.pitch, n.vel, n.mute ? 1 : 0], i * 5));
  return out;
}

export function dawPeaks(chans, buckets) {
  const l = chans[0];
  const n = Math.max(1, buckets | 0);
  const out = new Float32Array(n);
  const step = l.length / n;
  for (let i = 0; i < n; i++) {
    let pk = 0;
    const a = Math.floor(i * step);
    const b = Math.min(l.length, Math.floor((i + 1) * step));
    const inc = Math.max(1, ((b - a) / 64) | 0);
    for (let j = a; j < b; j += inc) pk = Math.max(pk, Math.abs(l[j]));
    out[i] = pk;
  }
  return out;
}
