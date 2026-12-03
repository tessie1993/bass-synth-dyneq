// Engine adapter of the arrangement page: every engine call of the SONG shell goes through here.
// `call` is the history-aware sender (edits become undo steps), `raw` the plain one.
// Each method resolves to the engine result { value, pcm, text, doc } unless noted.
import { instEngine } from './daw-inst.js';
import { jobRun, JOB_KIND } from './daw-jobs.js';
import { devApi } from './daw-dev-api.js';
import { autoFollowEdit, autoArmSet, autoArmGet, autoLockSet, autoLockGet, AUTO_OP } from './daw-auto-api.js';

export const ARR_AUTO_OP = AUTO_OP;

// Ids of the return and master strips; `arrApi().layout()` replaces them when the engine reports its own.
export const ARR_IDS = { returns: [8, 9], master: -1, maxTracks: 8 };

// Engine calls that change nothing: they never open an undo step.
export const ARR_READS = /(_get|_get_markers|_list|_info|_state|_read|_notes|_notes_in|_note_at|_available|_track_instrument|_hash|_display|_voices|_pads_used|_macro_list|_name|_export|_smp_slices|_miniature|_midi_file|_mini|_playhead|_playing|_order|_ids|_take|_count|_kind|_is_on)$|^session_(play|stop|seek|preview|save|undo|redo|undo_group|undo_info|undo_clear|track_select|input_note|input_note_rel|input_note_track|input_all_off|input_ctl|midi_in|inst_note|synth_note|kit_note|smp_note|sampler_note|record_notes|sample_alloc|sample_write|sample_free|sample_name|sample_hash|doc_samples|doc_sample_name|selected_track|notes_op|midi_copy|auto_get|auto_value)$/;

// Record quantise codes of the engine: [label, code].
export const ARR_REC_QUANT = [
  ['OFF', 0],
  ['1/4', 1],
  ['1/4T', 2],
  ['1/8', 3],
  ['1/8T', 4],
  ['1/16', 5],
  ['1/16T', 6],
  ['1/32', 7],
  ['1/32T', 8],
];

const arrF32 = (a) => (a instanceof Float32Array ? a : new Float32Array(a));
const arrUtf8 = (s) => new TextEncoder().encode(String(s).slice(0, 64));
const arrText = (r) => (r && r.text && r.value > 0 ? new TextDecoder().decode(r.text) : '');
const arrV = (p) => Promise.resolve(p).then((r) => (r ? r.value : -1), () => -1);

export function arrApi(call, raw, engine) {
  const inst = instEngine(call);
  const api = {
    call,
    raw,
    inst,

    // ---- history ----
    undoGroup: (on) => raw('session_undo_group', [on ? 1 : 0]),
    // which: 0 undo steps, 1 redo steps, 2 id of the newest step
    undoInfo: (which) => raw('session_undo_info', [which]),
    undoClear: () => raw('session_undo_clear', []),
    undoMark: () => call('session_undo_mark', []),
    undo: () => raw('session_undo', []),
    redo: () => raw('session_redo', []),

    // ---- transport (engine params 8 play, 1 tempo) ----
    bpm: () => Math.max(20, Math.min(999, engine.getParam(1) || 120)),
    setBpm: (v) => engine.setParam(1, Math.max(40, Math.min(240, Math.round(v * 10) / 10)), true),
    isPlaying: () => engine.getParam(8) >= 0.5,
    setPlaying: (on) => engine.setParam(8, on ? 1 : 0, false),
    wake: () => (engine.ensureRunning ? Promise.resolve(engine.ensureRunning()).catch(() => {}) : Promise.resolve()),
    state: () => (engine.getSessionState ? engine.getSessionState() : null),
    seek: (tick) => raw('session_seek', [tick]),
    loop: (on, start, end) => call('session_loop', [on ? 1 : 0, start, end]),
    metronome: (on, gain, beatsPerBar) => call('session_metronome', [on ? 1 : 0, gain, beatsPerBar]),

    // ---- ids / layout ----
    // which: 0 MAX_TRACKS, 1 return A, 2 return B, 3 MASTER, 4 max returns
    ids: (which) => arrV(raw('session_ids', [which])),
    async layout() {
      const max = await api.ids(0);
      if (max > 0) {
        ARR_IDS.maxTracks = max;
        const a = await api.ids(1);
        const b = await api.ids(2);
        const m = await api.ids(3);
        ARR_IDS.returns = [a, b].filter((x) => x >= 0);
        ARR_IDS.master = m;
      }
      return ARR_IDS;
    },

    // ---- tracks ----
    // records of 16 floats in display order: id, kind (3 MIDI, 2 AUDIO, 4 RETURN, 5 MASTER), inst, colour,
    // armed, mute, solo, frozen, main synth, MIDI FX count, FX chain, selected, placements, volume, pan, position
    trackList: () => raw('session_track_list', [], { readPcm: 16 }),
    trackName: (track) => raw('session_track_name', [track], { readText: true }).then(arrText),
    trackNameSet: (track, name) => call('session_track_name_set', [track, arrUtf8(name).length], { text: arrUtf8(name) }),
    // field 0 colour index, 1 display position
    trackSet: (track, field, val) => call('session_track_set', [track, field, val]),
    trackGet: (track, field) => arrV(raw('session_track_get', [track, field])),
    trackDuplicate: (track) => arrV(call('session_track_duplicate', [track])),
    trackRemove: (track) => call('session_track_remove', [track]),
    trackMove: (track, pos) => call('session_track_move', [track, pos]),
    returnAdd: () => arrV(call('session_return_add', [])),
    // field 0 gain, 1 pan, 2 mute, 3 solo, 4 send A, 5 send B
    stripSet: (track, field, val) => call('session_strip_set', [track, field, val]),
    stripGet: (track, field) => arrV(raw('session_strip_get', [track, field])),
    trackInstrument: (track) => arrV(raw('session_track_instrument', [track])),
    // field 0 frozen sample id (-1 none), 1 own synth engine, 2 chain has modules
    trackInfo: (track, field) => arrV(raw('session_track_info', [track, field])),
    // Return or master peak (linear) of channel ch since the last read.
    busPeak: (id, ch) => arrV(id === ARR_IDS.master ? raw('session_master_peak', [ch]) : raw('session_track_info', [id, 5 + ch])),
    // Loudness meter of a track, return or master: what 0 momentary, 1 short-term, 2 integrated, 3 range, 4 true peak,
    // 5 sample peak, 6 max momentary, 7 max short-term (-200 nothing measured, -1000 meter off).
    loudRead: (id, what) => arrV(raw('session_loud_read', [id, what])),
    loudEnable: (id, on) => arrV(raw('session_loud_enable', [id, on ? 1 : 0])),
    loudReset: (id) => arrV(raw('session_loud_reset', [id])),
    // Gain reduction dB of module 0 LIMITER, 1 GATE, 2 DE-ESSER, 3 COMPRESSOR in the rack of chain id (-1 synth rack).
    dynGr: (id, module) => arrV(raw('session_dyn_gr', [id, module])),
    // Freeze and bounce render as stepped jobs with a progress bar; resolve to { value: sample id or -1, cancelled }.
    freeze: (track, tailSeconds) => jobRun(raw, call, { kind: JOB_KIND.freeze, track, tail: tailSeconds, label: 'Freezing track' }),
    bounce: (track, start, end, tailSeconds) => jobRun(raw, call, { kind: JOB_KIND.bounce, track, start, end, tail: tailSeconds, label: 'Bouncing' }),
    unfreeze: (track) => call('session_unfreeze', [track]),
    instNote: (track, note, vel) => raw('session_inst_note', [track, note, vel]),
    // Binds the synth pages to the SYNTH of `track` (shared with the device chain adapter); resolves to the bound track.
    editTarget: (track) => Promise.resolve(devApi({ engine }).setSynthTarget(track)).catch(() => 0),

    // ---- placements ----
    // records of 7 floats: placement id, kind (0 MIDI, 1 audio), clip id, start, length, offset, looped
    placeList: (track) => raw('session_place_list', [track], { readPcm: 7 }),
    place: (track, kind, clip, start, length, offset, looped) => call('session_place', [track, kind, clip, start, length, offset, looped ? 1 : 0]),
    placeMove: (id, track, start) => call('session_place_move', [id, track, start]),
    placeTrim: (id, start, length, offset, looped) => call('session_place_trim', [id, start, length, offset, looped ? 1 : 0]),
    // edge 0 left, 1 right
    placeEdge: (id, edge, tick) => arrV(call('session_place_edge', [id, edge, tick])),
    placeCopy: (id, track, start, deep) => arrV(call('session_place_copy', [id, track, start, deep ? 1 : 0])),
    placeSplit: (id, tick) => arrV(call('session_place_split', [id, tick])),
    placeRemove: (id) => call('session_place_remove', [id]),
    // field 0 track, 1 kind, 2 clip, 3 start, 4 length, 5 offset, 6 looped
    placeInfo: (id, field) => arrV(raw('session_place_info', [id, field])),
    placePlayhead: (id) => arrV(raw('session_place_playhead', [id])),
    trackPlaying: (track) => arrV(raw('session_track_playing', [track])),
    consolidate: (track, start, end) => arrV(call('session_consolidate', [track, start, end])),

    // ---- clips ----
    // kind 0 MIDI, 1 audio
    clipFree: (kind, clip) => call('session_clip_free', [kind, clip]),
    midiClipNew: (length) => call('session_midi_clip_new', [length, 0]),
    midiClipSet: (clip, length) => call('session_midi_clip_set', [clip, length, 0]),
    midiClipCreate: (track, start, length) => arrV(call('session_midi_clip_create', [track, start, length])),
    // notes: 6 floats each (start, length, pitch, velocity, mute, chance)
    midiClipPut: (clip, count, pcm) => call('session_midi_clip_put', [clip, count], { pcm: arrF32(pcm) }),
    midiClipRead: (clip) => raw('session_midi_clip_read', [clip], { readPcm: 6 }),
    // fields: 0 end, 1 loop on, 2 deactivated, 3 notes, 5 start marker, 6 loop start, 7 loop length, 8 colour,
    // 9/10 signature, 11 revision, 12/13 pitch range, 14 last note end
    midiClipGet: (clip, field) => arrV(raw('session_midi_clip_get', [clip, field])),
    midiClipProp: (clip, field, val) => call('session_midi_clip_prop_set', [clip, field, val]),
    midiClipMute: (clip, on) => call('session_midi_clip_mute', [clip, on ? 1 : 0]),
    midiClipName: (clip) => raw('session_midi_clip_name', [clip], { readText: true }).then(arrText),
    midiClipNameSet: (clip, name) => call('session_midi_clip_name_set', [clip, arrUtf8(name).length], { text: arrUtf8(name) }),
    // op 0 duplicate loop, 1 crop, 2 clear range, 3 insert time, 4 delete time
    midiClipOp: (clip, op, a, b) => arrV(call('session_midi_clip_op', [clip, op, a, b])),
    midiClipExport: (clip) => raw('session_midi_clip_export', [clip], { readDoc: true }),
    // records of 8 floats: id, start, length, pitch, velocity, mute, chance, release velocity
    midiNotes: (clip) => raw('session_midi_notes', [clip], { readPcm: 8 }),
    midiCtlPut: (clip, count, pcm) => call('session_midi_ctl_put', [clip, count], { pcm: arrF32(pcm) }),
    midiTool: (clip, op, ids, a, b, c) => call('session_midi_tool', [clip, op, ids.length, a, b, c], { pcm: arrF32(ids) }),
    audioClipNew: (sample) => call('session_audio_clip_new', [sample]),
    audioClipSet: (clip, field, val) => call('session_audio_clip_set', [clip, field, val]),
    audioClipGet: (clip, field) => arrV(raw('session_audio_clip_get', [clip, field])),
    audioClipExtSet: (clip, field, val) => call('session_audio_clip_ext_set', [clip, field, val]),
    audioClipSetMarkers: (clip, count, pcm) => call('session_audio_clip_set_markers', [clip, count], { pcm: arrF32(pcm) }),
    audioClipGetMarkers: (clip) => raw('session_audio_clip_get_markers', [clip], { readPcm: 2 }),
    audioClipAction: (clip, action) => call('session_audio_clip_action', [clip, action]),
    audioEnvPut: (clip, count, pcm) => call('session_audio_env_put', [clip, count], { pcm: arrF32(pcm) }),
    factoryClipPlace: (index, transpose, track, start) => arrV(call('session_factory_clip_place', [index, transpose, track, start])),

    // ---- recording ----
    record: (on, countIn, quant) => call('session_record', [on ? 1 : 0, countIn, quant]),
    // 0 count-in, 1 quantise, 2 state, 3 count beats left, 4 take start, 5 notes, 6 overdub, 7 punch in, 8 punch out,
    // 9 pass, 14 capture available, 15 take revision
    recordSet: (field, v) => raw('session_record_set', [field, v]),
    recordGet: (field) => arrV(raw('session_record_get', [field])),
    recordTake: (track) => arrV(raw('session_record_take', [track])),
    recordNotes: (track) => raw('session_record_notes', [track], { readPcm: 5 }),
    capture: (track, at) => arrV(call('session_capture', [track, at])),
    arm: (track, on) => raw('session_track_arm', [track, on ? 1 : 0]),

    // ---- automation (shared with the automation lanes) ----
    // Locked to clips: the automation of [b0, b1) beats on `track` follows a clip / time command (op from ARR_AUTO_OP).
    autoFollow: (track, op, b0, b1, a) => autoFollowEdit(engine, track, op, b0, b1, a || 0).catch(() => 0),
    autoArm: (on) => (on == null ? autoArmGet(engine) : autoArmSet(engine, on)),
    autoLock: (on) => (on == null ? autoLockGet(engine) : autoLockSet(engine, on)),

    // ---- sample pool ----
    // field 0 frames, 1 channels, 2 rate
    sampleInfo: (sample, field) => arrV(raw('session_sample_info', [sample, field])),
    sampleRead: (sample, channel, offset, len) => raw('session_sample_read', [sample, channel, offset, len], { readPcm: 1 }),
    sampleFree: (sample) => raw('session_sample_free', [sample]),
    // Engine waveform overview: build once per sample, then (min, max, rms) per column; ch 0 L, 1 R, 2 both.
    peaksBuild: (sample) => arrV(raw('session_peaks_build', [sample])),
    peaksSpans: (sample, ch, start, step, cols) => raw('session_peaks_spans', [sample, ch, start, step, cols], { readPcm: 3 }),
    // Console: field 0 trim dB, 1 polarity, 2 solo safe, 3 VCA group (-1 none), 4 MIDI monitor, 5 MIDI channel, 6 fader position
    chanSet: (id, field, val) => call('session_chan_set', [id, field, val]),
    chanGet: (id, field) => arrV(raw('session_chan_get', [id, field])),
    // VCA group field 0 gain, 1 mute, 2 solo (get 3: member mask)
    vcaSet: (g, field, val) => call('session_vca_set', [g, field, val]),
    vcaGet: (g, field) => arrV(raw('session_vca_get', [g, field])),
    // which 0 pan law, 1 solo mode; set with val >= 0
    consoleMode: (which, val) => (val >= 0 ? arrV(call('session_console_mode', [which, val])) : arrV(raw('session_console_mode', [which, -1]))),
    soloExclusive: (track) => call('session_solo_exclusive', [track]),
    clearSwitches: (mutes) => call('session_clear_switches', [mutes ? 1 : 0]),
    // op 0 store, 1 recall, 2 clear
    snap: (op, slot, what) => call('session_snap', [op, slot, what === undefined ? 0xffff : what]),
    snapInfo: () => arrV(raw('session_snap_info', [])),
    clickSet: (field, val) => call('session_click_set', [field, val]),
    clickGet: (field) => arrV(raw('session_click_get', [field])),
    meterSet: (tick, num, den) => call('session_meter_set', [tick, num, den]),
    meterRemove: (tick) => call('session_meter_remove', [tick]),
    meterList: () => raw('session_meter_list', [], { readPcm: 3 }),
    clipFadeShape: (clip, fin, fout) => call('session_clip_fade_shape', [clip, fin, fout]),
    midiName: (kind, v) => raw('session_midi_name', [kind, v], { readText: true }).then(arrText),
  };
  return api;
}
