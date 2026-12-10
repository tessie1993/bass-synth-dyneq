# Envelopes: our curves, timing and retrigger against the manual and Vital

Ticket #65 (map #59). Question: curve shapes, timing accuracy, retrigger and legato, clicks at the start and end
of a note, and modulation of stage times. Each item below is **present**, **missing**, **wrong** or **open**
(the manual is silent, so it needs a decision or a measurement of the reference). Items the manual doesn't
describe but we have are marked **extra**.

Sources:

- **The manual**: the reference synth's user guide, read as text. References are `manual l.N`, line numbers in
  that text file (kept outside the repo). The envelope chapter is l.7612-7795. Voicing and legato are at
  l.8864-8884. The mixer's per-channel envelope button is at l.6040-6052. The click note under oscillator PHASE is at l.1719-1724.
- **Vital** source (GPL, method only, nothing copied): `src/synthesis/modulators/envelope.cpp`,
  `src/synthesis/framework/futils.h` (`powerScale`), `src/common/synth_parameters.cpp` (env parameter list),
  `src/synthesis/modules/synth_voice_handler.cpp`, `src/synthesis/framework/voice_handler.cpp`,
  `src/synthesis/framework/common.h`.
- **Ours**: `crates/dsp/src` and `web/src` at origin/main when this note was written. `file:line` below are in
  that tree. Test tags in `envelope_tests.rs` already separate what came from the manual ([MAN]), from the
  reference's preset files or plugin ([RE]), from its changelog ([CL]), and what we inferred ([INF]).

## Summary

Every control the manual describes is built, and the engine side is well tested: `envelope_tests.rs` has 30+
tests, covering stage times on the knob law, curves, START/END, BPM snapping, legato and Legato Inverted, voice
steal, long stages at 192 kHz, the -120 dB voice end and step-free extreme curves. Times, levels and the
retrigger model agree with Vital's method: retrigger and release leave from the current level, ENV 1 is squared
into the amp, and times are rate-based, so modulation never jumps. We found one missing manual feature, one
click, two shell faults and three open laws:

1. **Missing: dragging the envelope points on the graph.** The manual sets ATK/HOLD/DEC/SUS/REL "using the knobs
   and directly on the graph" (l.7632-7633, l.7709-7712, l.7726). Our graph only drags the three curve handles
   (ui-synth.js:2259-2296). It has no node drag, and there is no Rust gesture for one.
2. **Missing: the per-channel envelope button on MAIN/DIRECT routes** (l.6040-6052). Turned off, ENV 1 stops
   shaping that oscillator, and the voice "terminates after the longest release of any of the envelopes". We have
   no such switch (no param in param_meta.rs or mix_route.rs, and nothing in the preset map). This straddles the mixer area.
3. **Wrong (click): MONO retrigger with STEAL RTRG on drops the amp in 0.5 ms.** The voice jumps to START
   (envelope.rs:472-476). Only the 0.5 ms anti-click slew stands between that jump and the output (lib.rs:167,
   lib.rs:3311-3317). The poly path never does this: a stolen voice is crossfaded over 4 ms in the steal pool
   (lib.rs:171, lib.rs:1333-1357, lib.rs:1907-1919).
4. **Wrong (shell): the START and END knobs of ENV 2-4 are matrix destinations** (mod_dest.rs:77-83), **but
   they get no ring and are not drop targets.** `registerModKnob` is only called for fields 0-5
   (ui-synth.js:2081).
5. **Open: the curve law.** The reference stores 0..100 per stage with defaults 50/66.6/66.6 ([RE]), but the
   function is not published. Ours is a power law `16^((c−50)/50)` ([INF], envelope.rs:64-103). Vital's is
   exponential `(e^{p·x} − 1)/(e^p − 1)`. The two differ audibly at the default (table below).
6. **Open: LOOP + BPM drift.** Each stage drops its fractional overshoot, so a looped envelope runs up to one
   sample per stage slow and drifts against the beat (about 5 ms per minute in the example below). LOOP is our **extra**.
7. **Open: time modulation in BPM mode.** The ring snaps to the nearest note value (envelope.rs:859-863), but
   the audio moves continuously in ms (`with_mod` envelope.rs:260-277 after `resolved`).

## Item by item

### Controls (manual l.7628-7749)

| Manual | Ours | Status |
|---|---|---|
| Four envelopes ENV 1-4, ENV 1 drives the amp and is always active (l.7613, l.7666-7668, l.7717-7719) | `NUM_ENVS`, `process(.., is_amp)` envelope.rs:471, lib.rs:2684-2706 | present |
| ATK, HOLD, DEC, SUS, REL knobs (l.7635-7637, l.7728-7739) | knobs 0-4, `knob_param/knob_pos/knob_value/knob_readout` envelope.rs:812-908, wasm env.rs:19-101 | present |
| Attack, decay and release curves, edited with the mouse only (l.7741-7749) | stage curves 2410-2421, handles from `graph` envelope.rs:956-962, `curve_from_handle` :1020; handles ignore touch (ui-synth.js:2260) | present (mouse/pen only, as the manual says; see phone below) |
| Edit times and levels by dragging graph points (l.7632-7633, l.7709-7712, l.7726) | nodes are drawn (ui-synth.js:2208-2213) but `pointerdown` only picks handles (:2261) | **missing** |
| Lock: auto-fit zoom; unlocked: drag up/down to zoom (l.7640-7661) | `auto_view_ms`, `zoom_view` envelope.rs:920-932; "Lock Zoom" is a context-menu item rather than a button (ui-synth.js:2328-2338) | present |
| ENV 1 drawn faintly behind ENV 2-4 (l.7670-7671) | ui-synth.js:2187-2195 | present |
| Legato Inverted in the graph's context menu (l.7674-7680) | param 1806-1809, menu ui-synth.js:2318-2327, engine lib.rs:1774, lib.rs:1902 | present |
| MS/BPM switch; MS→BPM snaps each time to the nearest subdivision (l.7683-7689) | `bpm_switch`, `nearest_division` envelope.rs:170-178, 282-292 | present |
| Grid: Time or Beats (l.7692-7697) | `graph(.., beat_grid, ..)` envelope.rs:963-981, menu ui-synth.js:2340-2351 | present |
| Right-click an envelope tab to bypass/remove its rows (l.7791-7798) | tabs are mod sources, `bindLongPress(b, envSourceId(e))` ui-synth.js:2021 | present |
| Drag the ENV tab onto a knob to assign (l.7758-7790) | same source registration | present |
| Per-channel envelope button on MAIN/DIRECT (l.6040-6052) | none | **missing** |
| START/END levels, Voice Steal Retrigger, BeatSync | not in the envelope chapter; they are keys in the reference's preset files (`kParamStart/End/VoiceStealRestart/BeatSync`, formats/src/preset/map.rs:719-786), and START/END come from changelog 2.0.22 ([CL]) | present |
| DELAY, LOOP, global CURVE offset | `delay_ms`, `looping`, `curve` envelope.rs:187-189 | **extra** (Vital has DELAY, the manual has DELAY only on the multisample envelope l.2561-2566) |

### Times and timing accuracy

- Knob law: `ms = 32000 · knob⁵` (envelope.rs:56-62). Test `stage_times_follow_the_quintic_knob_law` pins it:
  0.25 → 31.25 ms, 0.5 → 1.00 s, 0.75 → 7.59 s, measured from the reference ([RE]). Vital uses
  `(2.37842·knob)⁴` s (synth_parameters.cpp:351-360), which has the same 32 s top but a quartic law: 0.5 → 2.0 s.
  **Present.** Ours follows the reference measurement, not Vital.
- Stage position is f64, and the step is `1/(ms·sr)` (envelope.rs:403-435). A 32 s stage keeps its length to <0.1 % at
  192 kHz (`long_stages_keep_their_length_at_high_rates`). **Present.**
- Every stage edge rounds up to the next whole sample. The overshoot past 1.0 (or 0.0) is dropped when the next
  stage starts (envelope.rs:490-498, 514-522). One-shot envelopes lose less than one sample per stage, which
  doesn't matter. A **LOOP**ed envelope repeats the error every cycle. Example: 44.1 kHz, BPM on, 120 BPM,
  A = D = 1/16, so each stage is 5512.5 samples and the loop should be 11025. It runs at 11026, and the drift is
  about 1 sample per 250 ms, or 5.4 ms per minute. Vital carries `cycles_remaining` inside the block
  (envelope.cpp:215-227), but it also restarts each stage at 0. **Open** (LOOP is ours). Target: carry the overshoot
  into the next stage, so a looped BPM envelope stays within 1 sample of the beat grid over 64 bars at 44.1 kHz.
- Very long BPM values are clamped to 32 s (`division_ms` envelope.rs:165-167). Below 60 BPM "8 bar" runs
  shorter than 8 bars but still reads "8 bar". **Open**, a small readout issue.
- Mod envelopes run every sample here (lib.rs:2684-2690, rerun after the matrix at lib.rs:3053-3061). Vital runs
  them at control rate, once per block, and only its amp envelope is audio-rate (synth_voice_handler.cpp:292-293,
  envelope_module.cpp:32). Ours is the finer of the two. **Present.**

### Curves

The law (envelope.rs:64-103): rising `t^(1/e)`, falling `n^e` (n = share of time still to go),
`e = 16^((c−50)/50)`, so e runs from 1/16 to 16. Below 2.5 % of the stage, the steep end of `u^a` (a < 1) is replaced by a
quadratic toe with a finite slope (`soft_pow` :80-86), which removes the one-sample jump at extreme curves
(`extreme_curves_have_no_step_at_the_stage_edges`). The handle is the stage's midpoint, and `curve_from_midpoint`
inverts it exactly. The three stage curves plus the CURVE offset are modulation destinations. **Present.**

Vital uses `powerScale(x, p) = (e^{p·x} − 1)/(e^p − 1)`, p in −20..20, with defaults attack 0 and decay/release −2
(futils.h:360-378, synth_parameters.cpp:361-366, envelope.cpp:82-90). Level remaining in a falling stage, at
10/25/50/75 % of its time:

| Curve | 10 % | 25 % | 50 % | 75 % |
|---|---|---|---|---|
| ours c = 50 (linear) | 0.900 | 0.750 | 0.500 | 0.250 |
| ours c = 66.6 (default, e = 2.51) | 0.768 | 0.486 | 0.175 | 0.031 |
| ours c = 100 (e = 16) | 0.185 | 0.010 | 0.000 | 0.000 |
| ours c = 0 (e = 1/16) | 0.993 | 0.982 | 0.958 | 0.917 |
| Vital p = −2 (default) | 0.790 | 0.545 | 0.269 | 0.102 |
| Vital p = −20 | 0.135 | 0.007 | 0.000 | 0.000 |

On the amp, where ENV 1 is squared, a default decay to 0 is at −4.6/−12.5/−30.2/−60.5 dB at those points (Vital:
−4.1/−10.5/−22.8/−39.7 dB). A power law gets steeper in dB towards the end of the stage. It is not the constant
dB/s of a true exponential, and neither is Vital's. **Open:** the reference's function is not published
([INF] tag at envelope_tests.rs:72-74). Target: render a reference ENV 2 with decay 1 s, sustain 0, curve
0/25/50/66.6/100, and read the level at 10/25/50/75 % of the time. Our `curve_progress` should match each point
within 0.02. If it doesn't, refit the law. Migration only needs a monotonic law with the same midpoint inverse,
because `legacy_curve` maps through the midpoint.

### Levels and the amp law

- ENV 1 drives the amp as level² (envelope.rs:553-557). SUS, START and END read out on that law, as
  `40·log10(v)` dB or `v²` % (`format_level` :881-895, [RE]). Vital also squares its amp envelope
  (synth_voice_handler.cpp:300, `Square`). **Present.**
- ENV 1 always releases to 0 and ignores END (l.7738 "to zero", `amp_end` envelope.rs:1011, process :537), and
  END is no destination for ENV 1 (mod_dest.rs:19). **Present.**
- Init: ENV 1 1.0 ms / 0 / 1.00 s / 0.0 dB / 15 ms, ENV 2-4 attack 0.5 ms (manual Init figure and [RE];
  `init_patch_has_the_envelope_defaults`). **Present.**

### Retrigger, legato and voice steal

- LEGATO stops envelopes retriggering on overlapping notes, and Legato Inverted flips this per envelope
  (l.7674-7680, l.8871-8884). LEGATO with MONO off is paraphonic: the new voice copies the held voice's
  envelopes (lib.rs:1828-1838, 1900-1904). POLY 1 behaves as MONO ([CL] 2.0.17). Pinned in
  `legato_and_legato_inverted_decide_the_retrigger` (envelope_tests.rs:483). **Present.**
- On retrigger, the attack leaves from the current level and takes its full time (`note_on` envelope.rs:439-445).
  Vital does the same (`start_value_ = value_` on trigger, envelope.cpp:47 and :188). With STEAL RTRG the
  attack leaves from START instead ([CL] 2.0.21; `voice_steal_continues_from_the_current_level_unless_retrigger_is_set`).
  **Present.**
- Release always leaves from the current level, whatever stage it interrupts (envelope.rs:448-454, Vital
  envelope.cpp:90). **Present.**
- MONO note-off back to a held note glides back without retriggering (envelope_tests.rs:592, tagged [INF]). The manual only says
  the earlier note is "re-pitched" (l.8866-8868). **Open**, low priority.
- **Wrong: click on MONO retrigger with STEAL RTRG.** In the MONO path a sounding voice gets `note_on(true)`
  (lib.rs:1773-1777), so its level jumps to START on the next sample. `amp_slew` is only reset for a voice that
  was silent (lib.rs:1779-1782), so the drop from full level to START takes `ANTI_CLICK_S` = 0.5 ms, which is a
  click on a held bass note. The poly path hands the old voice to the steal pool with a 4 ms smoothstep fade-out
  while the new note starts from silence (lib.rs:1844-1847, 1907-1919). Vital avoids the case: its retrigger
  always leaves from the current level. Target: with MONO, STEAL RTRG on, ENV 1 at sustain 0 dB and a sine at
  110 Hz, the largest sample-to-sample output step in the 10 ms after a retrigger is no larger than during the
  held note before it. For example, fade the old level out over `STEAL_FADE_S`, as the poly path does.

### Clicks at the start and end

- Start: the amp gain is slew-limited to full scale in 0.5 ms (`ANTI_CLICK_S` lib.rs:165-167, applied
  :3311-3317). That only reshapes attacks under about 0.5 ms. The Init attack of 1 ms is left alone, since its squared law peaks at 2/ms.
  The manual expects a fast attack to click when the oscillator PHASE is not at a zero crossing (l.1721-1724), so a
  click is allowed by design. Oscillator phase on a retrigger is kept for a sounding voice
  (`osc_opts::keep_phase`, lib.rs:1786-1791). **Present.**
- End: a releasing ENV 1 lands on 0 once the amp is below −120 dB (`AMP_FLOOR` envelope.rs:315, :541), and the voice is
  dropped when the slewed gain is below −100 dB (lib.rs:169, :2695-2706). `env1_releases_to_zero_whatever_end_says`
  checks that the voice end makes no step larger than the sustained signal does. **Present.**
- Stage edges at extreme curves: no step (toe, above). **Present.**
- Steal: a 4 ms fade (lib.rs:171). Vital fades a killed voice over `kVoiceKillTime` = 50 ms (common.h:67,
  envelope.cpp:78-79, 91). Ours is shorter but tested click-free. **Present**, no change proposed.

### Modulation of stage times and levels

- Matrix offsets are knob fractions. Times move along the knob⁵ law (`with_mod` envelope.rs:260-277), the same
  normalised-space method Vital and our other destinations use. Delay and levels are linear, and curves move ±100 per full row.
  Pinned by `matrix_time_modulation_moves_the_knob`, `delay_modulation_holds_off_the_attack_from_note_on`
  and `hold_modulation_moves_a_running_hold`. **Present.**
- Running stages: attack, decay and release step by `1/(ms·sr)` each sample, so changing a time changes the
  speed without a jump. Delay and Hold compare elapsed samples against the modulated target, so shortening them
  ends the stage at once (envelope.rs:478-485, 504-511). Vital is rate-based too (envelope.cpp:58-79). **Present.**
- A curve modulated every sample rebuilds `Shape` (two `powf`) each sample, because the cache holds one value
  (envelope.rs:461-466). That is a cost, not a fault. Note it for the CPU budget in #59.
- **Open: BPM mode.** The ring shows the nearest note value to the modulated time (`knob_mod_pos`
  envelope.rs:859-863), but the engine runs the continuous ms (`resolved` then `with_mod`). Decide whether
  modulated BPM times snap to note values or not, then make the ring and the audio agree. Target: in BPM mode, the ring end equals the time the engine
  runs within 1e-3 of the knob travel.
- Imported reference presets that modulate envelope times are mapped linearly, with an "envelope time law
  differs" note (formats/src/preset/map.rs:937). That is a known approximation. Revisit it once the reference's
  modulation law for times is measured.

### Shell boundary (CLAUDE.md), seen while reading

- ui-synth.js:2144-2147 copies the `graph` layout offsets (`G_NODES` 4, `G_HANDLES` 16, `G_GRID` 25, `G_POLY` 89)
  from envelope.rs:910-917. That is a Rust table copied into JS. Export the offsets.
- ui-synth.js:2036-2038 rebuild param ids by arithmetic (`ENV_EXTRA_BASE + e*10 + 2`, curve ids), and :2034-2035
  hold the knob labels and the list of level fields. Ask `envelope::extra_id/curve_id` and a labels export instead.
- ui-synth.js:2255 decides the handle hit radius (8 px), and :2293 turns pointer y into a level. Those are
  gesture decisions. They belong in Rust next to `curve_from_handle`, where the node drag (finding 1) would also go.
- ui-synth.js:2081 decides which knobs are mod targets (`f < 6`). That leaves START/END (finding 4) out.
- Curve handles and unlocked zoom ignore touch (ui-synth.js:2260, :2275), so on a phone the curves can't be
  edited at all. The manual is desktop-only ("mouse (only)", l.7743). Hand this to the phone UX area.

## Targets in one list

1. Add graph node dragging in Rust: attack/hold/decay/release end x, sustain y, START/END y, with a gesture export
   and tests, and wire it in the shell for mouse and touch.
2. Fix the MONO + STEAL RTRG click. Test: max output step in 10 ms after the retrigger ≤ the max step while held.
3. Register START/END of ENV 2-4 as mod knobs (ring and drop target). Ask Rust which env knobs are destinations.
4. Measure the reference's curve function at 5 curve values × 4 time points. Match within 0.02, or refit the law.
5. Carry the stage overshoot so LOOP + BPM stays within 1 sample of the beat over 64 bars.
6. Decide whether modulated BPM times snap. Then make the ring and the engine agree within 1e-3 of the travel.
7. Decide on the per-channel envelope button (l.6040-6052) with the mixer area: ENV 1 off for a MAIN/DIRECT
   channel, voice ends after the longest envelope release.
8. Move the graph offsets, id arithmetic, labels and hit-testing out of ui-synth.js into Rust exports.
