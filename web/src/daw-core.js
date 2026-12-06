// Engine pool uploads, engine preview and file decoding for the arrangement and library (MIDI files: engine.midiParseDaw).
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
