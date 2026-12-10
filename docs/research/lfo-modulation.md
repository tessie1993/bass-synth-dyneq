# LFO and modulation: our mapping and maths against the manual and Vital

Ticket #63 (map #59). Question: sources, destinations, depth law, bipolar/unipolar, curves, how several
modulations on one control add up, LFO shapes, sync, retrigger, smoothing, and whether the knob rings show what
plays. Each item below is **present**, **missing**, **wrong** or **open** (manual silent, needs a decision).

Sources:

- **The manual**: the reference synth's user guide, read as text. References are `manual l.N`, line numbers in
  that text file (kept outside the repo): the modulation chapter is l.7596-8833, voicing/legato l.8865-8884.
- **Vital** source (GPL, method only, nothing copied): `src/synthesis/modulators/synth_lfo.cpp`,
  `src/synthesis/modules/modulation_connection_processor.cpp`, `src/synthesis/framework/futils.h`,
  `src/common/synth_parameters.cpp`.
- **Ours**: `crates/dsp/src` at origin/main when this note was written. `file:line` below are in that tree.

## Summary

Most of what the manual describes is already built and tested in Rust (`mod_audit_tests.rs` was written
against the manual and covers most of the items below). We found two real faults and four gaps:

1. **Wrong: three log-taper destinations are modulated in linear units, so the ring is wrong for them.** These are
   Arp Rate Hz (1903) and the granular Density and Length of each oscillator (2508/2528/2548, 2509/2529/2549). The
   audio adds `val x span` in Hz or ms, but the ring draws knob fractions on a log knob. Example: Arp Rate Hz at
   1 Hz with +25 %. The ring shows 4.73 Hz and the arp runs at 13.48 Hz.
2. **Wrong: with no note held, the ring's live dot disappears even though FX and EQ rows on engine-wide sources
   (macros, the wheel, MONO or FREE LFOs) are still moving the sound.**
3. **Missing: two matrix-menu items**, "Create Velo->Amp Assignment" and "Apply and Delete Macros" (manual
   l.8827-8833).
4. **Missing: the Voice Mod 1/2 sources** (manual l.8683). They need a Voice panel, which we don't have. Imported
   presets map them to None.
5. **Open: DELAY in RETRIG mode.** Our phase keeps running during DELAY. Vital pauses it. The manual doesn't say
   which.
6. **Open: the SMOOTH range.** Our longest time constant is 120 ms. Vital's half-life reaches about 3.2 s. The
   manual gives no range.

## Item by item

### Sources

| Manual | Ours | Status |
|---|---|---|
| 4 ENVs, 10 LFOs, 8 macros (l.7613, l.7806, l.8514) | `NUM_ENVS/NUM_LFOS/NUM_MACROS` modulation.rs:8-10 | present |
| LFO 7-10 appear once LFO 6 is used (l.7814) | `lfo_visible_count` lfo_edit.rs:1202 | present |
| Matrix-only sources: Active Voices, Note-On Alt 1/2, Note-On Rand 1/2 and Discrete, oscillators incl. NOISE/SUB, filters, Release Velocity, Voice Index, MPE X/Y/Z, Mod Wheel, Aftertouch, Poly AT, Pitch Bend, Fixed (l.8663-8704) | `ModSource` 72 ids modulation.rs:1534; oscillator/filter outputs are audio-rate `Follow` sources; MPE Z = poly pressure (matrix.rs:480) | present |
| Voice Mod 1/2 (l.8683) | import maps to 0 / None, matrix.rs:480-544 | **missing** (no Voice panel) |
| VELO / NOTE drawn graphs as sources, with Legato (portamento) option (l.8320-8504) | key_curves.rs, `velo_legato` lib.rs:1748 | present |
| Macros are also destinations (l.8530) | dest 10..17, resolved before the voice rows by `resolve_macros` lib.rs:340, any slot order, loops cut after 8 passes | present |
| LFO second output (Path y, chaos 2nd axis) | `LfoY1..10` modulation.rs:1534 (ids 62-71) | present (extra) |

Unipolar or signed: LFOs, envelopes, macros and velocity output 0..1. Pitch bend, MPE X and the oscillator and filter outputs are
signed (`is_bipolar` modulation.rs:1686), so they rest at 0 and a row on them adds nothing when they're at rest. Vital's LFO
is bipolar internally (-1..1, synth_lfo.cpp clamps to ±1), but its connection-level bipolar switch gives the
same result as ours (see "Depth law").

### Destinations

- Any continuous parameter in the table is a destination. Rows on table parameters move the knob along its own
  law (`from_norm(to_norm(base) + off)`, mod_dest.rs:113). FX log parameters do the same in log space
  (fx.rs:753). The LFO RATE knob moves along its 100·k⁴ curve, or by note values when synced
  (`lfo_rate_mod_mul` modulation.rs:802). **Present**, and m06c (mod_audit_tests.rs:248) pins the spans.
- The hand-coded per-voice arms in lib.rs:2905-3036 add `val × mod_span` in the destination's own unit. That is
  right when the knob is linear in that unit (cutoff in octaves, pitch in semitones, level, pan, Fine in cents).
  **Wrong** for these log-taper knobs (param_meta.rs:462-463, param_meta.rs:983):
  - 2508/2528/2548 Grain Density 0.5-500 Hz, log: `+ val * 499.5` (lib.rs:3005)
  - 2509/2529/2549 Grain Length 2-2000 ms, log: `+ val * 1998.0` (lib.rs:3011)
  - 1903 Arp Rate Hz 0.1-50 Hz, log: `+ val * 49.9` (`ARP_EXTRA_SPAN` modulation.rs:80, lib.rs:3023, applied
    lib.rs:2463)

  Vital modulates in normalised (knob) space and converts once at the destination, and so does our generic path.
  The fix is to send these three through `to_norm`/`from_norm` (or through `mod_dest`).
- Destinations that are switches (`dest_kind` 2) flip at the middle of the knob. Example: LFO INVERT at
  modulation.rs:1286. Present.

### Depth law, polarity and summing

- The row's value is in knob fractions (matrix.rs:382, `slot_output`), where s is the shaped source:
  - unipolar: `s × A`
  - bipolar: `(s − 0.5) × A`, i.e. ±A/2 around the knob
  - signed source: `(2s − 1) × A`
  - A = AMOUNT × OUTPUT
  - aux: × a, or × (1 − a) when inverted

  This matches manual l.8711-8747 (negative amount inverts; aux multiplies; INV inverts the aux; OUTPUT scales
  the result). It is the same method as Vital: `bipolar_offset = -0.5`, `dest = (src + offset) × amount`
  (modulation_connection_processor.cpp:94-105). **Present.**
- Default polarity on drop: bipolar when the knob is centred (`dest_centred` matrix.rs:441), as the manual says
  (l.8150-8156, "bidirectional is chosen"). Shift+Alt-click flips it (l.8158, mod-assign.js:1324).
  **Present.**
- Default depth on drop is 50 % (`DEFAULT_DEPTH` matrix.rs:28). With "Limit Mod depth on drop" it is capped to
  the room left on the knob (`drop_depth` matrix.rs:770). The manual doesn't give a number. **Present.**
- Summing: every row into a destination adds up in knob fractions, and knob + sum is clamped once at the end of
  the range. Pinned by m04 (mod_audit_tests.rs:158) and m05b (mod_audit_tests.rs:1362). Vital does the same
  (sums in normalised space, clamps at the destination). **Present.**
- Zipper: rows run every sample (lib.rs:2860-3036; block-size independence is pinned at
  mod_audit_tests.rs:1303). An AMOUNT/OUTPUT edit glides with a 2 ms time constant (`FX_MOD_SMOOTH_S` lib.rs:157,
  lib.rs:2557). Vital ramps linearly over one block. **Present.**

### Curves

- CRV is a power law, `x^(4^−crv)` with crv −1..1 (`crv_exponent`, `power_shape` matrix.rs:283-301). On a
  bipolar or signed row it bends each half away from the centre, so the knob stays in the middle of the swing
  (m07b). Vital uses `(e^{p·x} − 1)/(e^p − 1)` (futils.h:360-378), also mirrored about the centre when bipolar.
  The two laws differ in shape but both are monotonic, and linear at 50 % as the manual says (l.8705). **Present.**
  Pinned value (unipolar): CRV +100 % maps 0.5 to 0.841, and −100 % maps 0.5 to 0.0625.
- Editable curve with RISE/FALL slew (l.8707-8710): `ModCurve` plus `shape_input` (matrix.rs:305). It also has a
  per-row DELAY and tempo sync, which the manual doesn't have. **Present.**
- Aux CRV (l.8745). **Present.**

### LFO shapes and types

- TYPE Normal, Path, Chaos Lorenz, Chaos Rossler, S&H (l.7922-7927): `LfoMode` modulation.rs:136, plus a legacy
  Custom type. **Present.**
- Drawn graph of up to 64 points with tension curves. Tools Point, Flat, Ramp Up and Ramp Down (l.7854-7866,
  `LfoTool` lfo_edit.rs:79). Also: Shift-click steps, Alt snap, Alt-drag all curves, rectangle select, relative
  ("rainbow") drag with linear falloff (`relative_weight` lfo_edit.rs:444), loopback/start point. **Present.**
- SHAPE preset menu, with user save (l.7948-7950): factory_lfo.rs, and user shapes kept in localStorage
  (ui-lfo.js:567-610). **Present.**
- Copy LFO to LFO (l.7841), wavetable to LFO (l.8185-8193), LFO to wavetable (l.8202): `copy_lfo` lfo_edit.rs:1156,
  `WavetableToLfo` op, `lfo_to_wavetable` lfo_edit.rs:1129. In the shell these are menu items (ui-lfo.js:850-867)
  rather than Alt-drags. **Present.**
- Point modulation through 8 busses per LFO (l.8219-8272): `LFO_BUSSES` modulation.rs:18, matrix destinations
  3400+. **Present.**
- Path's main output spans 0.05-0.95 (`path_point` modulation.rs:1474, 0.5 ± 0.45), so a 100 % row on Path reaches
  90 % of the knob. The manual is silent. Noted, no change proposed.

### Rate and sync

- BPM divisions from 32 bars to 1/128, plus TRIP/DOT (l.7981-7994, `SYNC_BEATS` modulation.rs:769, `sync_beats`
  :812). Swing (l.7986) and Hz ×10 (l.7988). The Hz knob law is 100·k⁴, decoded from the reference
  (`ref_rate_hz` :630), and goes up to 1000 Hz with ×10. **Present.**
- HOST with BPM on or off (l.7973-7980, l.8021-8031). Tested in lfo_mode_tests `host_phase_follows_…` and
  modulation.rs tests. **Present.**
- PHASE, with Snap to Grid (l.8015-8019): `snapped_phase` :655. **Present.**

### Retrigger and legato

- FREE / RETRIG / ENVELOPE with a loopback point (l.7929-7944): `LfoTrig` :160, `note_on` :1226, envelope loop
  :1312-1330. The loopback works in all three directions. **Present.**
- MONO, one LFO for every voice (l.7945): mono_lfos lib.rs:2610-2630. **Present.**
- LEGATO stops LFOs retriggering (l.8872-8873): LFO `note_on` is skipped for a legato note (lib.rs:1785-1803).
  Paraphonic LEGATO lets the new note take over the held voice's LFOs (lib.rs:1828). **Present.**

### DELAY, RISE and SMOOTH

- RISE starts at the graph's left-most value and fades into the shape (l.7995-8002). Ours does this
  (`held + (shape − held) × fade`, modulation.rs:1421-1450; test `rise_starts_from_the_left_most_point…`). Vital
  does the same (`interpolate(getValueAtPhase(start), value, fade_amplitude)`, synth_lfo.cpp:131). **Present.**
  The fade is linear in time in all three.
- DELAY (l.8011): output held for the delay, then RISE. **Open:** in RETRIG/FREE our phase keeps running during
  DELAY (`adv` is only zeroed for ENVELOPE, modulation.rs:1294). So after a delay of d the cycle starts at
  `PHASE + d × rate`, not at PHASE. Vital stops the phase during the delay (synth_lfo.cpp:76-77, `time_passed`
  clamped by `delay_time`). Target: decide which by listening to the reference. Then pin it with a test, for
  example: RETRIG, 1 Hz, DELAY 250 ms, PHASE 0; the first sample after the delay reads graph(0) (Vital's way) or
  graph(0.25) (ours today).
- SMOOTH (l.8013): a one-pole filter with τ = 0.12·s² s (modulation.rs:1413-1418), so 0 to 120 ms, reset on
  retrigger. Vital's half-life is 0.2 × 2^x s for x in −10..4 (synth_lfo.h:77, synth_parameters.cpp:387), about
  0.2 ms to 3.2 s. **Open:** measure the reference. Target: the 10-90 % time of a 0→1 step at SMOOTH 25/50/75/100 %
  on our side within ±10 % of the reference. Ours today has a time constant (63 %) of 7.5/30/67.5/120 ms at those positions.

### Matrix

- 64 slots (l.8628), with SOURCE/CRV/AMOUNT/POL/DEST/OUT/AUX/INV/aux CRV/OUTPUT, bypass, remove and move
  (l.8660-8794). **Present** (n01 and m07-m10 in mod_audit_tests).
- Menu (l.8817-8833): Sort by Source/Destination (`mod_sort` matrix.rs:805), Lock Matrix (:617), Create Vibrato
  (`mod_vibrato` :838). **Present.** "Create Velo->Amp Assignment" (l.8827) is **missing**: we have a fixed
  "Velocity > Amp" parameter (param 2400, 0 in Init, lib.rs:1450) but no menu item that makes a VELO→Amp row.
  "Apply and Delete Macros" (l.8829-8833, bake the macro offsets into the knobs and drop the macro rows) is
  **missing**.
- Knob context menu (l.8283-8316): Mod Source, Aux Source, Edit Custom Curve, Bypass, Remove, Remove All, Reset,
  MIDI Learn, Lock Parameter (ui-synth.js:879-989, Rust in matrix.rs:935-945 and history.rs). **Present.**
- Source tiles show a count badge and a list of destinations, and their right-click menu bypasses or removes
  (l.8077-8100): `mod_source_counts`, `mod_source_rows`, `mod_source_bypass/remove`. Macro swap by drag
  (l.8595, `macro_swap` :946). **Present.**

### Do the knob rings show what plays?

The ring (`Knob::view` knob.rs:360) draws the summed reach of the knob's rows (`row_span`, summed in `mod_view`
matrix.rs:1177) around the knob position, and clamps each end to the knob's travel (knob.rs:378). That matches
the audio's single clamp. The dot is the summed live value on the newest voice. The ring is negative-tinted when
the selected row's amount is below 0 (l.8168, "lighter blue"). The selected source's halo is drawn separately
from the others (`mod_knob_view` :1221; l.8113-8145).

Where the ring and the sound disagree:

1. **Log knobs with linear modulation** (see Destinations). The ring end is `from_norm(to_norm(base) + d)` but
   the audio is `base + d × span`:
   - Arp Rate Hz 1 Hz, +25 %: ring 4.73 Hz, audio 13.48 Hz.
   - Grain Density 10 Hz, +10 %: ring 19.97 Hz, audio 59.95 Hz.
   - Target: for every continuous destination, the audible value at a full positive or negative swing equals the
     ring end within 1e-3 of the knob travel. Pin it with a test that sweeps every `dest_kind == 1` id and compares
     the engine's effective value with `from_norm(to_norm(base) + row_span)`.
2. **No dot with no note.** `mod_view` writes NaN for "current" while no voice is active (matrix.rs:1212). But
   the engine keeps FX and EQ rows on engine-wide sources live with no voice (lib.rs:2307, lib.rs:3352), and
   `mod_dest_value` already computes these idle values (`mod_idle_values` matrix.rs:1112). Target: with no note,
   a macro→FX row (macro 0.5, amount +100 %, unipolar) shows the dot at +0.5 of the knob.
3. The ring shows the row's reach, not the source's actual range. LFO DEPTH < 1, the Path LFO (0.05-0.95) or a
   curved source cover less than the ring shows. The manual's halo means "depth" (l.8113-8126), so this matches
   it. No change.

### Shell boundary (CLAUDE.md), seen while reading

The rule is that gesture values and labels live in Rust. These are in JS, and probably already in the
check_shell_logic baseline:

- mod-assign.js:867 computes the depth-handle drag value: `depth + dy / (150 px × fine)`, clamped to ±1.
- mod-assign.js:890 flips polarity with a `>= 0.5` threshold.
- ui-pages.js:1159 holds the matrix menu's labels.

Move them into Rust when this area is next touched. They don't change the sound.

## Targets in one list

1. Every continuous destination follows its knob's law (`to_norm`/`from_norm`): fix 1903, 2508/2528/2548 and
   2509/2529/2549. Add a sweep test that checks ring end = audible value within 1e-3 of travel.
2. `mod_view` reports the idle value for global-source rows while no note sounds.
3. Add the matrix-menu items "Create Velo->Amp Assignment" and "Apply and Delete Macros", in Rust with tests.
4. Decide whether RETRIG DELAY pauses the phase, and pin it with a test.
5. Measure SMOOTH and RISE against the reference, then pin the SMOOTH law (step 10-90 % time at 4 knob positions,
   ±10 %).
6. Voice Mod 1/2 waits for a Voice panel. Out of scope unless #59 adds one.
