# Clip, keyboard and pads: what a mobile DAW reference teaches us

Research for #95 (map #59). Question: what would make our CLIP roll, keyboard dock, pads and sample
oscillator easier on a phone, learned from a mobile DAW reference's piano roll, keyboard, chord pads and mini
sampler? We learn methods only: no names, look or art are copied. The multi-track arrange view and the mixer
are out of scope (ARRANGE / DAW were removed on purpose).

## Sources

- **Shots**: seven screenshots of the reference supplied by the user (landscape phone and tablet): the key
  editor tool row, the keyboard bar with keys, the 2x8 chord pads, the mini sampler over drum pads, and a
  mixer with S / M / XL size buttons. Cited as `S:<what is visible>`.
- **Docs**: the vendor's public online help pages (its version-3 web help): key editor, track tools,
  keyboard and pads, mini sampler, a sibling synth page it points to, and setup. Cited as `D:<page>`
  (`D:editor`, `D:tools`, `D:keys`, `D:sampler`, `D:synth`, `D:setup`). No app binary was downloaded or run.
- **Our code** at `origin/main` 1a1b91d, cited as `path:line`.
- **Sibling finding** `docs/research/arp-clip.md` on branch `research/arp-clip` (#89), cited as `AC:<section>`,
  and open ticket #94 (resizable layout: drag handles, resize and fold only).

Where the docs are silent and only a screenshot shows a control, the behaviour is marked **inferred**.

## What the reference does, in one paragraph

The editor has one fixed tool row across the top: select, split, glue, erase, draw, mute, transpose,
quantise (with a settings arrow), the grid value, stretch, undo, redo, copy, paste and a bars/grid toggle
(`S:editor row`). Every tool acts on the **selection**; split and paste take their position from the
**playhead** (`D:editor` "The playhead's position sets the split point", "Pastes notes ... starting at the
playhead's position"). On top of that the editor has **relative touch modes**: in Velocity / Move X / Move Y /
Length mode "tapping anywhere" and swiping changes the selected notes, so the finger never has to land on a
small note (`D:editor`), plus a Lock that "Disables view movement and zoom" and a Sound toggle for audition
(`D:editor`). Undo / redo long-tap shows the whole history (`D:tools`). The ruler carries L and R flags
(`S:editor ruler`); long-tapping an event snaps the locators to it (`D:setup`). The keyboard bar has a
wheels toggle, a keys/pads switch, note repeat, an octave stepper and a keyboard lock (`S:keys bar`). Pads
are 2x8; with a drum kit they play samples, otherwise chords, each pad edited as key, octave, one of 10 chord
modes and an inversion, with copy/paste of the pad map in edit mode (`D:keys`). The mini sampler draws an
attack/release trapezoid with A and R handles and a polyphony slider **over the waveform**, with pitch-bend
range and volume faders either side (`S:sampler`; `D:sampler`, `D:synth` "Drag the A (attack) or R
(release) circle horizontally").

## Idea by idea

Legend for ours: **present**, **partial**, **worse**, **missing**. Phone value: high / medium / low.
Cost: S (a day, one Rust module + shell wiring), M (a few days), L (a week or more, new model or data).

### 1. One tool row that acts on the selection

- **Reference**: 15 tools in one row; each a single tap on the current selection (`S:editor row`, `D:editor`).
- **Ours**: **partial**. Three tools DRAW / SELECT / ERASE (`crates/dsp/src/roll.rs:39-41`), then a
  separate selection bar that only appears with a selection: ◀ ▶ ▲ ▼ OCT± LEN± VEL± DUP ALL DEL
  (`web/src/ui-clip.js:140-160`, ops in `roll.rs:349-416`), a hold menu per note (softer / louder / shorter /
  longer / mute / delete, `roll.rs:1401-1423`), and the bigger ops (quantise, legato, reverse, time) only in
  the MIDI TOOLS sheet (`crates/dsp/src/miditools.rs:74-93`). On a 412 px phone this is four rows of buttons
  (AC:Navigation). The tool labels and titles are written in JS (`web/src/ui-clip.js:69`), not returned by
  Rust as CLAUDE.md asks.
- **Phone value**: high. The selection bar already is our tool row; it is just split across three places.
- **Cost**: M. A Rust table of roll actions (id, label, title, enabled for the current selection), one
  `roll_action(id)` export; the shell draws one scrollable row.
- **Recommendation**: **adapt**. One Rust-owned action row: tools (draw / select / erase) on the left, then
  selection actions (mute, transpose, quantise, split, glue, copy, paste, delete), then undo / redo. Disabled
  when they would do nothing (the reference greys out glue and paste, `S:editor row`). Moves our labels into
  Rust at the same time.

### 2. Relative touch modes (tap anywhere, swipe to change the selection)

- **Reference**: Velocity / Move X / Move Y / Length modes: "tapping anywhere moves the selected notes"
  (`D:editor`).
- **Ours**: **missing**. Moves need a drag that starts on the note (hit zones `roll.rs:72-84`) or one tap
  per grid step on ◀ ▶ ▲ ▼ LEN± VEL±.
- **Phone value**: high. On a 6-row phone roll (AC:Navigation) notes are a few px tall; a swipe anywhere
  with the finger off the note is the single biggest fat-finger fix in the reference.
- **Cost**: S-M. A new `Gest` in `roll.rs` that maps a swipe delta to the existing `key_op` steps (one step
  per N px), one undo per gesture, tests in Rust.
- **Recommendation**: **adopt** as a hold-to-adjust, not four more mode buttons: hold LEN / VEL / ◀▶ / ▲▼ in
  the action row and swipe anywhere on the roll; release commits.

### 3. Grid / snap control

- **Reference**: grid value in the row (bars to 1/64), steps notes, lengths and the playhead
  (`D:editor`, `D:tools`); a bars toggle at the end (`S:editor row`).
- **Ours**: **present**. 8 snaps incl. triplets and off (`roll.rs:27-37`), ◀ select ▶ (`ui-clip.js:76-91`),
  table from Rust (`roll_snaps`).
- **Phone value**: medium. Ours takes three controls; the reference one.
- **Cost**: S.
- **Recommendation**: **adapt** lightly: one button that shows the value and cycles finer on tap / opens the
  list on hold; drop the ◀ ▶ pair. No 1/64 (our tick is a 1/32, `roll.rs:32`).

### 4. L / R locators on the ruler

- **Reference**: L and R flags drawn on the ruler (`S:editor ruler`); long-tap an event sets them to it
  (`D:setup`). Cycle plays between them.
- **Ours**: **worse**. Clip LOOP START / LOOP END / offset are +/- steppers in the clip sheet
  (`crates/dsp/src/clip.rs:192`), not drawn on the roll; a ruler drag silently sets the clip length with no
  flag (`roll.rs:910-912`, AC:Navigation, AC top gap 1).
- **Phone value**: high. Same fix AC ranks first.
- **Cost**: M. `roll.rs` view adds flag items and a flag-drag gesture over the existing clip params.
- **Recommendation**: **adapt**: draw start, end and loop flags on the ruler, drag a flag to move it, plain
  ruler drag scrubs instead of resizing. Add "loop to selection" (the long-tap method) as a hold-menu item.
  Do not add a second song-level locator pair: our clip is the only timeline.

### 5. Quantise, transpose, stretch

- **Reference**: quantise the selection with a settings arrow (grid, swing; auto-quantise on record,
  `D:tools`); transpose by semitone and octave (`D:editor`); stretch by dragging the event's handles
  (`D:tools` "drag the left or right event handles").
- **Ours**: quantise **partial** (MIDI TOOLS sheet, `miditools.rs:91`, 4+ taps, AC); transpose **present**
  (▲ ▼ OCT±, `roll.rs:375-378`); stretch **partial** (TOOL_TIME double/halve, `miditools.rs:90`; no free
  stretch of a selection).
- **Phone value**: quantise high (taps into a phone roll are never on the grid), transpose done, stretch low
  for a bass synth.
- **Cost**: quantise S (call the existing tool on the selection with the roll grid), stretch M.
- **Recommendation**: quantise **adopt** as one action at the current grid, settings on hold (strength,
  swing taken from the keyboard SWING so there is one swing). Transpose: keep. Stretch: **adapt** only as
  ×2 / ÷2 of the selection in the action row; **skip** handle-drag stretch.

### 6. Split and glue

- **Reference**: split selected notes at the playhead; glue merges horizontally (`D:editor`, `D:tools`).
- **Ours**: **missing** (AC: "no chop").
- **Phone value**: medium. Useful for turning a long drawn note into a repeated bass hit; the playhead
  method is awkward on a looping clip that is usually playing.
- **Cost**: S each in `roll.rs` (split at a tick, glue same-pitch neighbours), Rust tests.
- **Recommendation**: **adapt**: split a selected note at the grid line under a tap (a split tool / hold
  item), or "chop" the selection into grid-length notes; glue joins selected same-pitch notes that touch.

### 7. Copy / paste of notes

- **Reference**: copy to a clipboard, paste at the playhead (`D:editor`).
- **Ours**: **missing** for notes (DUP only, `roll.rs:384-398`); the slot clipboard copies whole clips
  (`crates/dsp/src/seqbank.rs:544-567`).
- **Phone value**: medium-high: moving a figure between clips today means whole-slot copy then delete.
- **Cost**: S-M. A note clipboard in `SeqBank` next to the slot clipboard, paste at the first selected
  note's bar or at the start flag, capped by `CLIP_NOTES` (`clip.rs:7`).
- **Recommendation**: **adopt**, pasting at a Rust-chosen anchor (start of the visible bar) rather than the
  playhead.

### 8. Undo history on hold

- **Reference**: long-tap undo or redo shows the full history (`D:tools`).
- **Ours**: **partial**: UNDO / REDO buttons for clip notes (`ui-clip.js:95-96`), engine history
  (`crates/dsp/src/history.rs:297-309`), no list.
- **Phone value**: low-medium. **Cost**: M (history needs labelled steps). **Recommendation**: **skip** for
  now; revisit with the global history work.

### 9. Editor lock and audition toggle

- **Reference**: Lock "Disables view movement and zoom"; Sound on/off for audition (`D:editor`).
- **Ours**: lock **missing** (pinch / edge scroll always live, `roll.rs:1209`); audition **worse**: always
  on while stopped, decided in JS (`ui-clip.js:649-651`, AC).
- **Phone value**: medium (stray pinch while editing is common on a phone). **Cost**: S each.
- **Recommendation**: **adopt** both as Rust flags read by the roll gesture code; audition default off.

### 10. Keyboard bar: octave, lock, wheels, keys / pads switch

- **Reference**: one slim bar: wheels toggle, keys/pads switch, note repeat, octave ◀ n ▶, a lock
  (`S:keys bar`). Docs do not describe the lock; **inferred** from the picture: it fixes the keyboard so a
  swipe plays instead of scrolling. Setup options: label all keys, white keys touchable between black keys
  (`D:setup`).
- **Ours**: octave **present** twice (dock toolbar − C n + `web/src/ui-keyboard.js:370-382`, and OCT- / OCT+
  in the top strip `ui-keyboard.js:169-181`; range in Rust `crates/wasm/src/keys.rs:8,125-130`). Lock
  **n/a**: our keys never scroll, a swipe always glides (`ui-keyboard.js:839-850`), size is set by key count
  13 / 25 / 37 / 49 (`keys.rs:9`). Wheels **present**, always shown in the play area
  (`ui-keyboard.js:619-711`), no toggle to hide them for wider keys. Pads switch **missing** (no pads).
  NAMES (label all keys) **present** (`ui-keyboard.js:737`).
- **Phone value**: high for a wheels hide toggle (wheels eat key width in portrait); medium for removing
  the duplicate octave control.
- **Cost**: S.
- **Recommendation**: **adapt**: one dock bar with octave, a WHEELS show/hide and a KEYS / PADS switch;
  drop the second octave pair. **Skip** the lock (no scrolling to lock). Visibility rules from Rust (a
  `kb_bar` table), as CLAUDE.md asks.

### 11. Chord pads

- **Reference**: 2x8 pads; each pad a chord (key, octave, one of 10 modes, inversion), edited in an edit
  mode, saved per track, copy / paste of the pad map; with a drum kit the same pads play drum samples
  (`S:pads`, `D:keys`). Note repeat on hold, 1/2 to 1/64 with triplets (`D:keys`).
- **Ours**: **missing**. Nearest pieces: a chords generator in MIDI TOOLS (`miditools.rs:75`), chord
  factory clips (`crates/dsp/src/factory_clips_ext/chords.rs`), KEY / SCALE conform (`keyboard.rs:47`),
  HOLD latch, and the arp (which covers note repeat).
- **Phone value**: high. On a phone a pad is 4-6 times the area of a key; one thumb plays a progression.
  For a bass synth the same grid is also a big-target note pad (one root per pad, in scale).
- **Cost**: M-L. Rust: a pad bank (16 pads x {root, octave, chord kind, inversion}), defaults built from the
  keyboard KEY / SCALE (diatonic chords per degree), press / release through the same note path as keys so
  HOLD, arp and clip recording see it; stored in the patch. Shell: a 2x8 (landscape) / 4x4 (portrait) grid.
- **Recommendation**: **adapt**: KEYS / PADS switch; pads default to the scale's diatonic chords in the
  current KEY (no edit needed to start), EDIT changes a pad's root / kind / inversion from Rust lists, and a
  "single notes" pad mode for bass lines. Note repeat: **skip** (the arp with LATCH does it).

### 12. Sampler envelope handles over the waveform

- **Reference**: A and R handles on an envelope drawn over the sample's waveform, polyphony as a slider in
  the same box, bend range and volume as faders beside it (`S:sampler`, `D:sampler`, `D:synth`).
- **Ours**: **partial**. The sample display draws the waveform with start / end / loop markers and drags them
  (`crates/dsp/src/osc_view.rs:347-360`, `osc_view.rs:493-545`); a separate DAHDSR graph with drag handles
  exists for the multisample amp envelope (`osc_view.rs:592-660`, `osc_view.rs:673-720`). The two are
  separate canvases; polyphony is a knob param (1-16, `crates/dsp/src/param_meta.rs:389`).
- **Phone value**: medium. One canvas instead of two saves height on a phone and shows the fade against
  the actual sound.
- **Cost**: S-M. `osc_view` already emits both item lists; overlay the env items on the wave view's
  coordinates with a shared hit test (markers win at the edges, env handles in the upper band).
- **Recommendation**: **adapt**: draw the amp envelope over the sample waveform (optional overlay, off when
  the env is disabled); keep our full DAHDSR, not just A/R. **Skip** polyphony-in-the-display.

### 13. S / M / XL panel sizes

- **Reference**: a lower panel with three size buttons S / M / XL (`S:mixer header`); setup has a screen-mode
  preset for "the size and arrangement" of the UI (`D:setup`).
- **Ours**: **partial**. Keyboard dock full / compact / hidden stored in localStorage from JS
  (`ui-keyboard.js:342-428`), keyboard key count and TALL toggles (`ui-keyboard.js:713-738`), roll BIG toggle
  in JS (`ui-clip.js:120-128`). Sizes, steps and limits are decided in JS today. #94 is deciding drag
  handles vs size steps.
- **Phone value**: high (it is #94's question).
- **Cost**: M, inside #94.
- **Recommendation**: **adopt** as input to #94: three named size steps per resizable area (roll, keyboard,
  sheet) is easier to hit on a phone than a free drag, and it maps to a Rust table of heights per area per
  device class. Replace BIG with the same S / M / L step; a drag handle can snap to the steps.

## Ranked recommendations

1. **Locator-style flags on the roll ruler** (start / end / loop drawn and draggable; ruler drag no longer
   resizes). Adapt, M. Same as AC gap 1.
2. **Swipe-anywhere adjust** of the selection (move, transpose, length, velocity). Adopt, S-M.
3. **One Rust-owned action row** acting on the selection, with quantise, mute, split / glue, copy / paste;
   labels moved out of JS. Adapt, M.
4. **Size steps (S / M / L)** for roll and keyboard as the answer to #94, table in Rust. Adopt, M.
5. **Pads**: KEYS / PADS switch with scale-aware chord pads and a single-note mode. Adapt, M-L.
6. **Keyboard bar tidy**: wheels hide toggle, one octave control. Adapt, S.
7. **Envelope over the sample waveform**. Adapt, S-M.
8. **Roll lock and audition flag** in Rust, audition off by default. Adopt, S.

Skipped: handle-drag stretch, undo-history list (for now), keyboard scroll lock, note repeat (the arp has
it), polyphony in the sampler display, song-level locators.
