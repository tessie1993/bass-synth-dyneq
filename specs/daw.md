# Spec: tracks, sampler, clips library and arrangement

Status: draft for the owner's approval. Stage 1 is being built now because every later stage needs it.

## Objective
Turn the single synth into a small phone-first production tool: several tracks, each with an instrument (the synth or a sampler), MIDI and audio clips of any length placed on track lanes in an arrangement, per-track effects and editing tools, and a library where MIDI clips and audio samples are saved and loaded.

## Rules
- All audio and sequencing logic is Rust, per sample. JS draws and sends edits. The current JS timeline playback, metronome and sample preview are replaced by the engine.
- No fixed loop length. Time is stored in ticks (960 per quarter note), tempo is global.
- Only CC0 or explicitly redistributable material ships in packs.
- Old synth patches and the current single-synth page keep working: track 1 is the synth as it is today.

## Engine model (new `crates/dsp/src/session/`)
- `Session`: tempo, transport, loop region (optional), up to 8 tracks at first, master bus (dynamic EQ and limiter as today).
- `Track`: instrument, arpeggiator, clip lane, FX chain, strip (gain, pan, mute, solo, two sends). Kinds:
  - Synth track: one instance of the existing synth engine.
  - Sampler track: new sampler instrument (below).
  - Audio track: plays audio clips only.
- `MidiClip`: note list (start, length, pitch, velocity, mute) with length in ticks, loop flag, any number of notes.
- `AudioClip`: sample id, start offset, length, gain, fade in/out, reverse, transpose and detune.
  - Warp off (default): the clip plays at its original tempo whatever the session tempo is; transpose resamples (pitch and speed change together).
  - Warp on: the clip follows the session tempo. Warp markers pair a sample position with a beat position; the stretch between markers is constant. Original tempo is derived from the markers; halve/double buttons. Modes: Re-Pitch (speed changes pitch), Beats (transient slices, with preserve setting and slice envelope), Tones and Texture (granular, grain size and flux), Complex (phase vocoder) later. Pitch is independent of tempo in every mode except Re-Pitch.
  - Clip start, end and loop are in seconds when unwarped and in beats when warped.
- Arrangement: per track an ordered list of clip placements (clip id, start tick, length, loop count). Playback is sample-accurate from any position.
- Sampler: 16 pads (one-shot, choke groups, per-pad gain/pan/pitch/start/end/reverse) or keyed mode (one sample mapped across the keyboard with root note, loop points, ADSR, filter); 16 voices.
- Track FX: each track gets its own rack built from the existing FX modules; sidechain sources can be other tracks (ids 128-255 are reserved for this).
- Silent tracks sleep. CPU budget is measured per track on the phone profile before raising the track limit.

## Library
- Stores MIDI clips, audio samples, sampler kits and arp patterns on the device (origin private file system, IndexedDB fallback), with name, tags, length, tempo.
- Save from anywhere (piano roll, recording, bounce). Browse, audition through the engine, drag or tap-to-place onto a track lane.
- Import/export: `.mid` for MIDI clips, `.wav` for audio. Small factory packs under `docs/packs` (drum hits, bass hits, loops, textures).

## Arrangement view
- Track lanes stacked vertically, time horizontally, pinch zoom, two-finger pan, snap.
- Add track (synth / sampler / audio), reorder, rename, colour, mute/solo/arm, per-track volume.
- Clip tools: move, trim, split at playhead, duplicate, loop-extend, delete, quantise, transpose, reverse, fades, gain, consolidate, bounce track to audio, freeze.
- Undo/redo for every edit; one command per edit, identified by stable ids, time in ticks.

## Arpeggiators and clips
- One arpeggiator per track; step lane per arp (per step: on/tie/rest, velocity, gate, transpose, ratchet 1-4), chord and strum modes, more shapes, unlimited saved arp patterns in the library.
- MIDI clip slots are no longer limited to 12 per page; clips live in the library and on lanes.

## Stages
1. Engine: session, tracks, MIDI and audio clips (unwarped, plus warp markers with Re-Pitch and Beats modes), arrangement playback, sampler, track strips, wasm exports, Rust tests. No UI change.
1b. Engine: Tones, Texture and Complex warp modes, transient detection and auto-warp on import.
2. Arrangement UI on the engine (lanes, add track, place clips), library save/load, engine-side metronome and preview; delete the JS playback.
3. Track FX racks and clip tools, undo.
4. Arpeggiator step lanes and patterns; clip slots moved to the library.
5. Bounce, freeze, export of the whole arrangement to WAV.
Multi-core rendering (one worker per track) follows once shared memory hosting is settled.

## Testing
- Rust unit tests per stage; block-size independence (32 vs 128 frames identical); arrangement renders are deterministic; old patches render unchanged.
- Browser checks on the phone profile for each UI stage.

## Open questions
- Track limit on the phone (8 assumed until measured).
- App name and licence file.
