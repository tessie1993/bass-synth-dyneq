// Standard MIDI files through the engine: read, import into the song, export clips and the song; chord names.

export const MFA_MERGE = -1;
export const MFA_EACH = -2;
export const MFA_TEMPO = 1;
export const MFA_METER = 2;

const mfaBytes = (b) => (b instanceof Uint8Array ? b : new Uint8Array(b));
const mfaDec = new TextDecoder();

// `call(fn, args, opts)` is engine.sessionCall or a wrapper of it.
export function midiFileApi(call) {
  async function info(bytes) {
    const doc = mfaBytes(bytes);
    const r = await call('session_smf_info', [doc.length], { doc, readPcm: 2 });
    if (!(r.value >= 0)) return null;
    const tracks = [];
    for (let i = 0; i < r.value; i++) {
      const nm = await call('session_smf_track_name', [doc.length, i], { doc, readText: true });
      tracks.push({ index: i, name: nm.text ? mfaDec.decode(nm.text) : '', notes: r.pcm ? r.pcm[i * 2] : 0, ctrls: r.pcm ? r.pcm[i * 2 + 1] : 0 });
    }
    return { tracks };
  }

  // Notes of the file (every track merged, or track `which`) without touching the song.
  async function readClip(bytes, which = MFA_MERGE) {
    const doc = mfaBytes(bytes);
    const r = await call('session_smf_notes', [doc.length, which], { doc, readPcm: 4 });
    if (!(r.value >= 1) || !r.pcm) throw new Error('Not a MIDI file');
    const d = r.pcm;
    const k = r.value - 1;
    const notes = [];
    for (let i = 0; i < k; i++) notes.push({ start: d[i * 4], len: d[i * 4 + 1], pitch: d[i * 4 + 2] | 0, vel: d[i * 4 + 3] });
    const h = k * 4;
    return { notes, length: d[h], bpm: d[h + 1], num: d[h + 2], den: d[h + 3] };
  }

  // Into the song: `which` file track, MFA_MERGE or MFA_EACH; `track` the MIDI track for the (first) clip, -1 none;
  // `at` tick; `tempo` / `meter` take the file's tempo changes and meters. Resolves to the new clip ids or null.
  async function importSong(bytes, { which = MFA_EACH, track = -1, at = 0, tempo = true, meter = true } = {}) {
    const doc = mfaBytes(bytes);
    const flags = (tempo ? MFA_TEMPO : 0) | (meter ? MFA_METER : 0);
    const r = await call('session_smf_import', [doc.length, which, track, at, flags], { doc, readPcm: 1 });
    if (!(r.value >= 0)) return null;
    return r.pcm ? Array.from(r.pcm, (v) => v | 0) : [];
  }

  async function exportSong() {
    const r = await call('session_song_smf_export', [], { readDoc: true });
    return r.value > 0 ? r.doc : null;
  }

  async function exportClip(clip) {
    const r = await call('session_midi_clip_export', [clip], { readDoc: true });
    return r.value > 0 ? r.doc : null;
  }

  async function chordName(pitches) {
    const r = await call('session_chord_name', [pitches.length], { pcm: Float32Array.from(pitches), readText: true });
    return r.text ? mfaDec.decode(r.text) : '';
  }

  async function chordAt(clip, t0, t1) {
    const r = await call('session_midi_chord_at', [clip, t0, t1], { readText: true });
    return r.text ? mfaDec.decode(r.text) : '';
  }

  return { info, readClip, importSong, exportSong, exportClip, chordName, chordAt };
}

// Lets the user pick a .mid file; resolves to its bytes and name, or null.
export function mfaPickFile() {
  return new Promise((resolve) => {
    const f = document.createElement('input');
    f.type = 'file';
    f.accept = '.mid,.midi,audio/midi';
    f.addEventListener('change', async () => {
      const file = f.files && f.files[0];
      resolve(file ? { name: file.name.replace(/\.[^.]+$/, ''), bytes: new Uint8Array(await file.arrayBuffer()) } : null);
    });
    f.click();
  });
}
