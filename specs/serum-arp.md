# Serum 2 ARP parity spec

Repo: `bass-synth-dyneq`, branch `audit-fixes`, written 2026-12-07. Scope: the ARP module only
(CLIP player, MIDI file import and the rest of the sequencer are out of scope).

## Sources and confidence

- Serum 2 ARP behavior: project skill `serum-parity`; `serum-mcp/docs/PARAMETER_SCHEMA.md`
  §"Arpeggiator" (lines 563-819); `serum-2` file-format docs; Context7 `/btesser/serum2vital`.
- Our implementation: `crates/dsp/src/arp.rs`, integration in `crates/dsp/src/lib.rs`,
  `crates/dsp/src/seqbank.rs`, `web/src/seq-data.js`, `web/src/ui-seq.js`,
  preset import in `crates/formats/src/preset/map.rs`.
- Confidence tags: **[M]** measured against real Serum audio/UI, **[D]** documented or
  reverse-engineered from preset files, **[S]** project-skill summary, **[U]** unverified/uncertain.
- `lib.rs` line numbers drift: the checkout was being edited while this spec was written
  (captured 2026-12-07); parameter ids are the stable anchors.

## 1. How the Serum 2 ARP works

- **Arp0 (global):** on/off, active pattern slot `ArpClip0..11` (usually slot 0), key zone
  min/max, MIDI-select octave. **[D]**
- **ArpClip (per slot):** shape, rate, gate, dotted/triplets, transpose shape/shift/range/step,
  range wrap/phantom note, offset, repeats, chance, latch, thru, retrigger flags, velocity
  flags/decay/target, launch quantize. **[D]**
- **Algorithmic shapes:** Played, Chord, Converge, Diverge, Con+Diverge, Down, UpDown, DownUp,
  UpAndDown, DownAndUp, ThumbUp, ThumbUD, Rand, RandOnce, RandDrift, RandNoDup, plus Up and
  Pattern. **[M/D]**
- **Turnaround semantics [M]** on a held C4/E4/G4 chord: `UpDown` = C E G E C E G E…,
  `DownUp` = G E C E…, `UpAndDown` = C E G G E C C…, `DownAndUp` = G E C C E G G…
  (`Down`-first sets direction; `And` repeats the extreme note).
- **Pattern mode [D/S]:** a real note list (`noteNum`/`timeStamp`/`length`/`channel`, an 8-float
  attribute vector, `expressionEvents` on 5 lanes). Rows select positions in the held chord
  (0 = lowest), not fixed keys; supports stacked notes, accents, pitch curves and strum. Timing
  is free but usually grid-quantized. `Pattern` is the single most common shape in real content.
- **Slots:** 12 `ArpClip` slots per preset; the whole arp state is saved with the preset. **[D]**
- **Rate:** `kParamRate` is the note division (its exact mapping was long uncertain). Gate can
  exceed 100% (observed ~146%). Offset is a step-index shift mod pattern length; repeats caps
  how many times the arp plays before silence; thru passes the held notes through. **[M/D]**
- Several fields (`beat_retrig`, `launch_retrig`, `retrig_rate`, `wrap_phantom_note`, key zone,
  MIDI-select octave) are catalogued but still lack a measured behavioral definition. **[U]**

## 2. Feature table

Status values: `implemented`, `missing`, `divergent`.

| Feature | Serum 2 behavior | Our status | Evidence |
|---|---|---|---|
| Algorithmic shape set | 16 confirmed values + Up + Pattern | implemented (all plus extra Pinky Up/UD; no Pattern) | `arp.rs:13-32`, `seq-data.js:54-58` |
| Up / Down | Ascend / descend sorted held notes | implemented | `arp.rs:317-332`, tests `arp.rs:800-831` |
| UpDown / DownUp turnaround | Extremes not repeated [M] | implemented, matches measured sequence | `arp.rs:281-292`, `arp.rs:800-831` |
| UpAndDown / DownAndUp turnaround | Extremes repeated once [M] | implemented, matches measured sequence | `arp.rs:308-332`, `arp.rs:800-831` |
| ThumbUp / ThumbUD | Thumb note between each chord note | implemented | `arp.rs:19-20`, `arp.rs:333-346`, test `arp.rs:824-831` |
| PinkyUp / PinkyUD | Not in the confirmed Serum enum | implemented (extra, unverified) | `arp.rs:21-22`, `arp.rs:347-360` |
| Converge / Diverge / Con+Diverge | Interleave from edges / center | implemented (exact ordering unverified) | `arp.rs:294-301`, `arp.rs:361-369` |
| Random / RandNoDup / RandDrift / RandOnce | Random selection variants | implemented (RNG behavior unverified) | `arp.rs:374-421`, tests `arp.rs:973-991` |
| Chord shape / Step Action=Chord | Whole chord per step | implemented as shape and range shape | `arp.rs:691-722`, test `arp.rs:851-868` |
| Played / As Played | Key-press order | implemented | `arp.rs:31`, `arp.rs:686-688` |
| **Pattern shape** | Note-row editor, most common real shape | **missing** | `arp.rs:32` (19 shapes, no Pattern), `ui-seq.js:267` |
| Rate BPM division | 1/1 … 1/64 note values | implemented | `arp.rs:8-9`, `arp.rs:196-205`, `ui-seq.js:278` |
| Rate Hz mode | Free-running Hz | implemented | `arp.rs:119-121`, `arp.rs:207-213`, `ui-seq.js:270-279` |
| Dotted / triplet | Independent flags | implemented (UI makes them exclusive) | `arp.rs:198-203`, `ui-seq.js:283-299` |
| Gate | Can exceed 100% (~146% observed) | implemented, clamped 1%..200% | `arp.rs:634`, `lib.rs:1504` setter, test `arp.rs:894-908` |
| Octave/range wrap (Wrap Pitch + Range) | Wrap toggle, range, phantom-note behavior | **divergent**: range count + `range_shape`, no wrap toggle / phantom note | `arp.rs:126-127`, `arp.rs:677-722`, `lib.rs:1907-1908` |
| Transpose shift | Semitones | implemented (-24..+24) | `arp.rs:124`, `arp.rs:725`, `ui-seq.js:319` |
| Transpose range + shape | Independent shape over the range | implemented | `arp.rs:125`, `arp.rs:698-722`, `ui-seq.js:318-320` |
| Transpose step (`kParamTranspose`) | Literal semitone offset [M +1/+12] | **missing** | 0 hits for `transpose_step` in repo |
| Offset | Start step mod pattern length [M] | implemented (-16..+16) | `arp.rs:129`, `arp.rs:689`, `lib.rs:1910`, test `arp.rs:951-955` |
| Repeats | Caps plays then goes silent [M] | implemented as `repeats × shape × range` steps (formula unverified) | `arp.rs:131`, `arp.rs:680`, `lib.rs:1911`, test `arp.rs:956-958` |
| Chance (+ PRE) | Probability per step/note | implemented per step; exact granularity unverified | `arp.rs:133`, `arp.rs:682-684`, `ui-seq.js:337`, `ui-seq.js:343` |
| Latch | Holds chord after release | implemented | `arp.rs:127`, `arp.rs:479-538`, `lib.rs:1506` |
| Thru | Passes incoming notes too | implemented | `arp.rs:128`, `lib.rs:1089-1110`, `lib.rs:1909` |
| Retrigger LAUNCH / NOTE / FIRST / RATE | Four retrig modes | implemented; `beat_retrig` missing (unresolved in Serum) | `arp.rs:135-140`, `arp.rs:592-599`, `lib.rs:1914-1918` |
| Launch quantization | Quantizes arp launch | **divergent**: only on slot launch, and needs a CLIP clock | `arp.rs:10-11`, `arp.rs:575-591`, `lib.rs:1726-1734`, `lib.rs:3041` |
| Velocity on / retrig / decay / target | Velocity decays toward target | implemented (0..1 units; Serum units unverified) | `arp.rs:141-143`, `arp.rs:726-731`, `lib.rs:1919-1922` |
| Key zone min/max | Arp responds within a MIDI key zone | **missing** | 0 hits for `key_zone` in repo |
| MIDI select octave | Arp0 field, meaning uncertain [U] | **missing** | 0 hits for `midi_select` in repo |
| Arp step lane | Not a Serum ARP concept (Serum uses Pattern) | divergent: 32-step lane in DSP (tie/rest/vel/gate/transpose/ratchet), no UI | `arp.rs:39-113`, `lib.rs:3087-3090`, `lib.rs:3624-3627`, no web refs |
| Pattern editor | Note rows, stacked notes, accents, expression lanes, pitch curves, strum [S] | **missing** | no pattern data model; `ArpLane` is the only editor data |
| 12 slots per bank | ArpClip0..11 per preset | implemented | `seqbank.rs:9`, `seqbank.rs:18-35`, `ui-seq.js:373-402` |
| Save / rename / copy / paste / erase pattern | Save with preset or bank | implemented bank save/load/rename/copy/paste/erase | `ui-seq.js:403-431`, `ui-seq.js:455-521`, `seqbank.rs:223-231` |
| Preset import/export of ARP | Arp0/ArpClip round-trip | **missing**: importer leaves the arp off | `crates/formats/src/preset/map.rs:2448-2449` |
| ARP params as mod destinations | `arp.gate`, `arp.chance`, `arp.offset`, `arp.transpose_range` [D] | **missing** | `modulation.rs:1546-1565` (`is_mod_dest` has no 1500-1930 range) |
| Swing on the arp grid | Not a documented Serum ARP control | extra (ours) | `arp.rs:145-146`, `lib.rs:1505` |
| Arp as mod source | n/a | extra: `arpHeld` / `arpNote` telemetry | `telemetry.rs:29-32`, `lib.rs:3890-3891` |

## 3. Rebuild plan

Each item is sized for one agent. Do not start a wave before the previous wave's tests pass
(`cargo test --workspace --target x86_64-pc-windows-gnu`).

### P0 - audible core parity

1. **Key zone + MIDI select octave on Arp0.** Add `key_zone_min`/`key_zone_max` to `ArpParams`,
   filter held notes (and `thru`) by zone, add `midi_select_octave` (behavior to be pinned with
   a live check first; document uncertainty). Param ids in the 1900 block.
2. **Wrap Pitch + phantom note.** Add a wrap toggle and `wrap_phantom_note` so `range` wrapping
   matches Serum; keep `range_shape` as the shape of the range walk. Tests: notes outside the
   range wrap instead of clamping.
3. **Transpose step.** Add a separate per-step semitone field applied on top of shift/range
   (measured +1 and +12 on Serum).
4. **Launch quantization on note-triggered launch.** Today it only runs from slot launch and
   needs a CLIP clock. Quantize the first arp note to the transport grid when a clock exists,
   and define the free-running fallback.
5. **Repeats count parity.** Measure Serum's onset count for repeats 1/4/8 on one held note and
   align our step-limit formula (or document the measured difference in code).
6. **Pattern shape skeleton.** Add `SHAPE_PATTERN`, a pattern data model (step → row index +
   stack), and note selection from the held chord (row 0 = lowest). No UI yet; drive it from
   tests and the existing lane params if practical.

### P1 - pattern editor features

7. **Pattern note attributes.** Per-note length, accent/velocity, chance, and the 8-float
   attribute vector (index 7 = 64/127 default, index 6 unknown).
8. **Expression lanes.** Five per-note automation lanes (the Serum `expressionEvents` layout),
   stored sparsely and applied to the note (pitch, cutoff, etc.; pin lane meanings first).
9. **Pitch curves and strum.** Pitch-curve data per note plus a strum offset/time parameter.
10. **Pattern editor UI.** Note rows over the held chord, click/drag to add, stack notes on one
    row, per-note velocity/expression editing, undo/redo through `engine.pushUndo()`.
11. **Step-lane UI.** Surface the existing 3500-3535 lane (on, length, per-step kind/vel/gate/
    transpose/ratchet) or deliberately fold it into the pattern editor; today it is unreachable.
12. **Chance granularity parity.** Compare per-step vs per-note chance against a Serum render
    and align `chance`/`chance_pre`.

### P2 - slots and performance

13. **ArpClip preset import/export.** Map Arp0 + ArpClip0..11 in `crates/formats` instead of
    dropping the arp (`map.rs:2448-2449`); round-trip a real fixture.
14. **Slot payload round-trip.** Extend `ARP_IDS`/`ArpSlot` to carry pattern notes and expression
    data through save/load and the slot blob, and verify 12-slot bank round-trip.
15. **Arp mod destinations.** Expose gate, chance, offset and transpose range to the mod matrix
    (`is_mod_dest`), matching Serum's `arp.*` destinations.
16. **Performance flow.** Verify live slot switching with launch quant, latch + pattern edit
    while playing, and copy/paste between slots.
17. **Golden parity tests.** Capture the measured reference sequences (UpDown family, Pattern
    grid timing, offset/repeats/thru) as fixtures and assert ours against them.

## 4. Open questions and non-goals

- `wrap_phantom_note`, `range_wrap_mode='Phantom'`, `playback_mode` and `step_action` are only
  partly understood; resolve with a live Serum check before implementing semantics beyond the
  field names.
- `beat_retrig`, `launch_retrig`, `retrig_rate` and key-zone/MIDI-octave behavior measured as
  no-ops or unmeasured in the reference pipeline; re-check with a live GUI.
- Non-goals: CLIP piano roll, MIDI file import, preset wavetable/file handling.
