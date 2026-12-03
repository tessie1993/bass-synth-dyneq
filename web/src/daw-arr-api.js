// Engine adapter of the arrangement page: every engine call of the SONG shell goes through here.
// `call` is the history-aware sender (edits become undo steps), `raw` the plain one.
// Each method resolves to the engine result { value, pcm, text, doc } unless noted.

// Ids of the return and master strips; `arrApiLayout` replaces them when the engine reports its own.
export const ARR_IDS = { returns: [8, 9], master: -1, maxTracks: 8 };

// Engine calls that change nothing: they never open an undo step.
export const ARR_READS = /(_get|_get_markers|_list|_info|_state|_read|_notes|_available|_track_instrument|_hash|_display|_voices|_pads_used|_macro_list|_name|_export|_smp_slices|_miniature|_midi_file)$|^session_(play|stop|seek|preview|save|undo|redo|undo_group|undo_clear|track_select|input_note|input_note_track|input_all_off|inst_note|synth_note|kit_note|smp_note|sampler_note|record_notes|sample_alloc|sample_write|sample_free|sample_name|sample_hash|doc_samples|doc_sample_name|selected_track|notes_op)$/;

const arrF32 = (a) => (a instanceof Float32Array ? a : new Float32Array(a));
const arrUtf8 = (s) => new TextEncoder().encode(String(s).slice(0, 64));

export function arrApi(call, raw) {
  return {
    // ---- history ----
    undoGroup: (on) => raw('session_undo_group', [on ? 1 : 0]),
    // which: 0 undo steps, 1 redo steps, 2 id of the newest step
    undoInfo: (which) => raw('session_undo_info', [which]),
    undoClear: () => raw('session_undo_clear', []),
    undoMark: () => call('session_undo_mark', []),
    undo: () => raw('session_undo', []),
    redo: () => raw('session_redo', []),

    // ---- transport ----
    seek: (tick) => call('session_seek', [tick]),
    loop: (on, start, end) => call('session_loop', [on ? 1 : 0, start, end]),
    metronome: (on, gain, beatsPerBar) => call('session_metronome', [on ? 1 : 0, gain, beatsPerBar]),

    // ---- tracks and strips ----
    trackRemove: (track) => call('session_track_remove', [track]),
    // field 0 gain, 1 pan, 2 mute, 3 solo, 4 send A, 5 send B
    stripSet: (track, field, val) => call('session_strip_set', [track, field, val]),
    stripGet: (track, field) => call('session_strip_get', [track, field]),
    trackInstrument: (track) => call('session_track_instrument', [track]),
    // field 0 frozen sample id (-1 none), 1 own synth engine, 2 chain has modules
    trackInfo: (track, field) => call('session_track_info', [track, field]),
    freeze: (track, tailSeconds) => call('session_freeze', [track, tailSeconds]),
    unfreeze: (track) => call('session_unfreeze', [track]),
    instNote: (track, note, vel) => raw('session_inst_note', [track, note, vel]),
    // Engine-side track name and colour; resolve to value -1 while the engine has no such export.
    trackNameSet: (track, name) => call('session_track_name_set', [track, arrUtf8(name).length], { text: arrUtf8(name) }),
    trackColorSet: (track, rgb) => call('session_track_color_set', [track, rgb]),

    // ---- placements ----
    // records of 7 floats: placement id, kind (0 MIDI, 1 audio), clip id, start, length, offset, looped
    placeList: (track) => call('session_place_list', [track], { readPcm: 7 }),
    place: (track, kind, clip, start, length, offset, looped) => call('session_place', [track, kind, clip, start, length, offset, looped ? 1 : 0]),
    placeMove: (id, track, start) => call('session_place_move', [id, track, start]),
    placeTrim: (id, start, length, offset, looped) => call('session_place_trim', [id, start, length, offset, looped ? 1 : 0]),
    consolidate: (track, start, end) => call('session_consolidate', [track, start, end]),

    // ---- clips ----
    // kind 0 MIDI, 1 audio
    clipFree: (kind, clip) => call('session_clip_free', [kind, clip]),
    midiClipNew: (length) => call('session_midi_clip_new', [length, 0]),
    midiClipSet: (clip, length) => call('session_midi_clip_set', [clip, length, 0]),
    // notes: 6 floats each (start, length, pitch, velocity, mute, chance)
    midiClipPut: (clip, count, pcm) => call('session_midi_clip_put', [clip, count], { pcm: arrF32(pcm) }),
    midiClipRead: (clip) => call('session_midi_clip_read', [clip], { readPcm: 6 }),
    // field 0 length ticks, 1 looped, 2 mute, 3 note count, 4 controller point count
    midiClipGet: (clip, field) => call('session_midi_clip_get', [clip, field]),
    midiClipMute: (clip, on) => call('session_midi_clip_mute', [clip, on ? 1 : 0]),
    midiCtlPut: (clip, count, pcm) => call('session_midi_ctl_put', [clip, count], { pcm: arrF32(pcm) }),
    notesOp: (op, count, a, b, c, pcm) => raw('session_notes_op', [op, count, a, b, c], { pcm: arrF32(pcm), readPcm: 7 }),
    audioClipNew: (sample) => call('session_audio_clip_new', [sample]),
    audioClipSet: (clip, field, val) => call('session_audio_clip_set', [clip, field, val]),
    audioClipGet: (clip, field) => call('session_audio_clip_get', [clip, field]),
    audioClipExtSet: (clip, field, val) => call('session_audio_clip_ext_set', [clip, field, val]),
    audioClipSetMarkers: (clip, count, pcm) => call('session_audio_clip_set_markers', [clip, count], { pcm: arrF32(pcm) }),
    audioClipGetMarkers: (clip) => call('session_audio_clip_get_markers', [clip], { readPcm: 2 }),
    audioClipAction: (clip, action) => call('session_audio_clip_action', [clip, action]),
    audioEnvPut: (clip, count, pcm) => call('session_audio_env_put', [clip, count], { pcm: arrF32(pcm) }),

    // ---- sample pool ----
    // field 0 frames, 1 channels, 2 rate
    sampleInfo: (sample, field) => call('session_sample_info', [sample, field]),
    sampleRead: (sample, channel, offset, len) => call('session_sample_read', [sample, channel, offset, len], { readPcm: 1 }),
    sampleFree: (sample) => call('session_sample_free', [sample]),
  };
}
