# Serum 2 CLIP parity spec

Repo: `bass-synth-dyneq`, branch `audit-fixes`, written 2026-12-07. Scope: the CLIP note player
(`ClipPlayer` / `MidiClip`) only. The audio-clip editor (`web/src/ui-clip-editor.js`) and the
arrangement MIDI-clip system (`crates/dsp/src/session/`) are separate features, referenced only
where they already provide a capability the CLIP module lacks.

## Sources and confidence

- Serum 2 CLIP behavior: project skill `serum-parity`; `serum-mcp/docs/PARAMETER_SCHEMA.md`
  (module map line 125, clip note structure lines 603-621, Expr sources lines 2650-2652);
  `serum-2` file-format docs; Context7 `/btesser/serum2vital` (which drops CLIP as having no
  Vital counterpart).
- Our implementation: `crates/dsp/src/clip.rs`, integration in `crates/dsp/src/lib.rs`,
  `crates/dsp/src/seqbank.rs`, `crates/dsp/src/factory_clips.rs`, `web/src/seq-data.js`,
  `web/src/ui-seq.js`, preset import in `crates/formats/src/preset/map.rs`.
- Confidence tags: **[M]** measured against real Serum audio/UI, **[D]** documented or
  reverse-engineered from preset files, **[S]** project-skill summary, **[U]** unverified.
- `lib.rs` line numbers drift: the checkout was being edited while this spec was written
  (captured 2026-12-07); parameter ids are the stable anchors.

## 1. How the Serum 2 CLIP works

- **Data model [D]:** a preset holds `MidiClip0..11`, `ClipPlayer`, `ClipPlayer0` and
  `clipBankDisplayName`. A clip's notes use Serum's shared clip structure: `noteNum`,
  `timeStamp`, `length`, `channel`, an 8-float `attributes` vector and `expressionEvents` on
  5 lanes. The same structure backs `ArpClip` Pattern mode.
- **Slots and banks [D/S]:** 12 clip slots per bank, factory banks plus user banks; the active
  bank and slot are performance state, saved with the preset.
- **Piano roll [S]:** draw/move/resize notes with per-note velocity, per-note chance and an
  Expression X lane; loop start/end markers; clip length; rate synced to BPM or free, with
  triplet/dotted feels.
- **Launch and play [S]:** mono or poly launch, retrig, note gate, KB span, transpose, launch
  quantize; play modes normal/reverse/pendulum/random variants plus one-shot and static.
- **Performance [S]:** clips trigger from a MIDI keyboard at a configurable octave; record,
  overdub, extend, quantize and metronome; pitch glides inside notes; Edit All; module lock;
  preview clip; MIDI out. `kParamMidiOut` is a constant `'ClipPlayer'` internal routing target
  in real presets [D].
- **Expression [D]:** Expression X is also a mod source, "Expr X (Pan)" id 34; Expr Y (Timbre)
  is 35 and Expr Z (Pressure) 36.
- **Preview clip [D]:** `MidiClip0` is Serum's internal audition/browser preview content,
  distinct from the ArpClip system.

## 2. Feature table

Status values: `implemented`, `partial`, `missing`, `divergent`.

| Feature | Serum 2 behavior | Our status | Evidence |
|---|---|---|---|
| 12 clip slots per bank | `MidiClip0..11` + `ClipPlayer` per preset | implemented | `seqbank.rs:9`, `seqbank.rs:151`, `ui-seq.js:2190`, `seq-data.js:52` |
| Clip banks + factory library | factory and user banks, `clipBankDisplayName` | implemented (8 factory banks, user banks) | `factory_clips.rs:22`, `seqbank.rs:271-281`, `ui-seq.js:2316-2318` |
| Piano-roll note editing | draw/move/resize, poly notes | implemented | `ui-seq.js:575-637`, `ui-seq.js:769`, `clip.rs:29-38` |
| Per-note velocity | stored per note, full range | **divergent**: 4-bit (16 levels), played as `(vel+1)/16` | `clip.rs:36-52`, `ui-seq.js:1181`, `ui-seq.js:1214` |
| Per-note chance | probability a note plays | **missing** in CLIP; arrangement MIDI clips have it | `ui-seq.js:1789-1791` (op only when bound), `ui-seq.js:1875-1876`, `session/clips.rs:15`, `session/edit.rs:276` |
| Expression X lane | per-note X lane; Expr X is mod source 34 | **missing** in CLIP data; live MPE X/Y/Z do reach voices | `ui-seq.js:1703` (bend/mod lanes only, arrangement), `matrix.rs:375-385`, `matrix.rs:992-1003` |
| Loop start/end markers | loop region in the roll | implemented | `clip.rs:96-98`, `clip.rs:107-119`, `ui-seq.js:564-565` |
| Length | clip length | implemented, hard cap 4 bars (64 16ths); Serum cap **[U]** | `clip.rs:9`, `clip.rs:82`, `seqbank.rs:120-122` |
| Rate: BPM or free, triplet/dotted | tempo-synced or free rate, feel | **divergent**: tempo-synced only, fixed 1/4x..4x multiplier + feel | `clip.rs:14-15`, `clip.rs:121-127`, `clip.rs:529-534`, `seq-data.js:65-66` |
| Mono/poly launch | mono or poly clip launch | **missing** poly: one `Clip` instance, launch ignored while active unless retrig | `lib.rs:697`, `clip.rs:307-316` |
| Retrig | retrigger on new launch | implemented | `clip.rs:91`, `clip.rs:308`, `ui-seq.js:569` |
| Note gate | release when trigger key is let go | implemented | `clip.rs:93`, `clip.rs:353-367`, `ui-seq.js:571` |
| KB span | keyboard span for triggering | **divergent**: Off/Mono only, 8 held keys, fixed C3 root | `clip.rs:11-13`, `clip.rs:84-85`, `clip.rs:337-351`, `seq-data.js:67` |
| Transpose | clip transpose | implemented (-24..+24) | `clip.rs:86`, `clip.rs:382`, `lib.rs:3102` |
| Launch quantize | quantize launch to the grid | implemented (8 values) | `clip.rs:90`, `clip.rs:507-519`, `seq-data.js:60` |
| Play modes + one-shot/static | normal/reverse/pendulum/random variants, one-shot, static | implemented (9 modes) | `clip.rs:19-27`, `clip.rs:411-477`, `seq-data.js:61-63` |
| MIDI keyboard trigger octave | octave for keyboard clip triggering | **missing**: root fixed at C3 (48) | `clip.rs:13`, `clip.rs:347` |
| Pitch glides inside notes | per-note glide/pitch curve | **missing**: factory `FNote.slide` is validated then dropped | `factory_clips.rs:39-40`, `factory_clips.rs:76-77`, `factory_clips.rs:104-109`, `clip.rs:29-38` |
| Record / overdub / extend / quantize / metronome | record MIDI into the clip, extend, quantize, click | **missing** in CLIP; arrangement recorder + metronome exist separately; MIDI import is the only entry | `wasm/clips.rs:174-197`, `wasm/clips.rs:201-221`, `session/input.rs:286`, `session/mod.rs:355` |
| Edit All | setting edits apply to all 12 slots | implemented | `seqbank.rs:465-487`, `ui-seq.js:538-544` |
| Lock module | lock CLIP settings across preset changes | **missing** in CLIP UI; generic parameter lock exists | `ui-synth.js:515-517`, `audio-engine.js:97`, no `lock` in `ui-seq.js` |
| Preview clip | audition a clip before launching | **partial**: preview slot field stored, no UI | `seqbank.rs:196`, `wasm/clips.rs:456`, `wasm/clips.rs:471` |
| MIDI out | send clip notes as MIDI | **missing**: only file import/export | `wasm/clips.rs:224-243`, no MIDI-out parameter in `param_meta.rs` |
| Preset import of MidiClip/ClipPlayer | round-trip clip data | **missing**: `ClipPlayer0` import rejected as unsupported | `formats/src/preset/map.rs:2451-2452` |
| Swing | global swing (`Global0`) | **divergent**: CLIP-local swing, mirrored from arp swing | `clip.rs:94-95`, `clip.rs:533` |
| Note mute | mute individual notes | implemented in slot/UI, not in engine note params | `seqbank.rs:47-54`, `seqbank.rs:125-131`, `ui-seq.js:1217-1229` |
| Undo/redo, copy/paste, rename, bank save/load/delete/init | editor and bank actions | implemented | `seqbank.rs:558-603`, `ui-seq.js:2220-2240` |
| MIDI file import/export | not a documented Serum CLIP feature | extra | `wasm/clips.rs:201-221`, `wasm/clips.rs:224-243` |
| MIDI tools, key/scale, fold/fit/zoom/snap | editor conveniences | extra / implemented | `ui-seq.js:1910-1937`, `ui-seq.js:603-612`, `ui-seq.js:748-756` |

## 3. Rebuild plan

Each item is sized for one agent. Do not start a wave before the previous wave's tests pass
(`cargo test --workspace --target x86_64-pc-windows-gnu`). Every note-model change also updates
`crates/wasm`, `web/src/seq-data.js` and must keep `node scripts/check_param_meta.mjs` green.

### P0 - audible core parity

1. **Note payload v2.** Decide where per-note attributes live: the `1940..1999` block is full
   (60 notes x 1 f32) and `2000+` is rack parameters (`param_meta.rs:575`, `param_meta.rs:669-671`).
   Either allocate a second 60-id attribute block in a free range, or move clip-note storage to a
   new block. Keep `ClipNote` packing exact in f32 and add a versioned migration for old patches.
   Acceptance: pack/unpack round-trip for every attribute; no id collisions; param meta check passes.
2. **Per-note chance.** Add `chance` to the note model, roll it in `Clip::fire` with the existing
   `Rng`, expose it in the note menu and as a lane. Acceptance: 0 never fires, 1 always fires,
   0.5 fires about half over 10k trials; a muted/zero-chance note does not allocate a voice.
3. **Per-note glide/slide.** Carry `FNote.slide` (and Serum's per-note pitch curve if the payload
   allows) into `ClipNote`; make `fire` start the next note legato with a glide instead of a hard
   retrigger. Acceptance: an acid factory clip glides into the following note; a unit test asserts
   monotonic pitch movement and no click.
4. **Rate free mode.** Add a sync toggle plus a free-rate value in Hz (or BPM-independent units,
   pin the unit first), keeping triplet/dotted feel. Acceptance: free rate ignores transport tempo;
   synced rate is bit-identical to today.
5. **KB span + trigger octave.** Add a trigger-octave/root-key parameter (replace the fixed
   `CLIP_ROOT_KEY`), keep all held keys instead of only the last, and pin KB span semantics
   (range vs transposition) with a live check before changing behavior. Acceptance: keys at
   different octaves transpose accordingly; releasing one of two held keys keeps the clip running.
6. **Full-resolution velocity.** Once payload v2 lands, store velocity at 7-bit or float
   resolution and migrate old 4-bit values. Acceptance: velocity 100/127 survives round-trip;
   old slots load at their previous effective level.

### P1 - editor features

7. **Expression X lane.** Add per-note expression data (5 lanes if the layout is shared with
   `ArpClip`), draw it in the roll, and route it to the voice's Expr X (`matrix.rs:992-1003`)
   while the note sounds. Pin lane meanings against a real preset first.
8. **Chance/glide/expression in the note menu + lane selector.** The menu today exposes only
   VEL, LEN, MUTE, DELETE (`ui-seq.js:1214-1215`); add the new attributes and a lane strip
   (VEL / CHANCE / EXPR / GLIDE).
9. **Record / overdub / extend / quantize / metronome for CLIP.** Record keyboard input into the
   active slot, overdub without erasing, extend length while recording, quantize on stop, reuse
   the session metronome. Acceptance: play 8 notes with record on, get 8 notes; overdub keeps old
   ones; undo restores the previous slot in one step.
10. **Lock module in the CLIP pane.** Reuse the generic parameter lock (`isLocked`/`toggleLock`)
    on the CLIP settings so a preset change does not overwrite them.
11. **Preview clip UI.** Wire the existing `preview` slot field to an audition button that plays
    without launching the transport, distinct from the slot play button.
12. **MIDI out.** Route clip note-ons/offs to an external MIDI destination (or the DAW MIDI port)
    with a channel setting; keep the audio path unchanged when it is off.
13. **Capacity.** After checking Serum's real limits, raise the 60-note / 4-bar caps if needed.
    The import path already drops notes beyond them (`wasm/clips.rs:174-197`); make the limit a
    parameter of the slot instead of constants in `clip.rs`.

### P2 - banks and performance

14. **Preset import/export of MidiClip/ClipPlayer.** Map `MidiClip0..11` and `ClipPlayer0` in
    `crates/formats` instead of rejecting them (`map.rs:2451-2452`); round-trip a real fixture.
15. **Poly launch.** Allow more than one `Clip` instance (or a per-slot player pool) so a new
    launch layers instead of being ignored, with a mono/poly switch and defined voice stealing.
16. **Keyboard performance map.** MIDI trigger octave plus slot selection from keys (the KB span
    matrix), matching how Serum lets a keyboard player pick and transpose clips.
17. **Bank parity and golden tests.** Verify factory bank contents/order, user bank round-trip
    through the blob, and capture reference clips (chance, glide, expression, launch modes) as
    fixtures asserted in `clip.rs` tests.

## 4. Open questions

- Serum's real limits for clip length (bars), note count and polyphony are not in the available
  references; measure before committing to caps.
- "KB span" (range vs transposition), "mono/poly launch" (clip layering vs voice mono) and the
  free rate unit are **[U]**; pin each with a live Serum check before implementing.
- Chance granularity (0-100%? 1/127?) and how it interacts with retrigger are **[U]**.
- The Expression X lane's exact semantics (per-note Pan, or a continuous lane) are **[U]**;
  Expr X is confirmed as mod source 34, but not how `expressionEvents` maps onto it.
- Record/overdub/extend/quantize behavior and preview-clip vs slot-audition are **[S]** only.
- Non-goals: the audio-clip editor (`ui-clip-editor.js`) and the arrangement MIDI-clip system
  (`session/clips.rs`), which already have their own chance/mute/controller-lane model.
