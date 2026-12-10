# FX: our effects and routing against the manual and Vital

Ticket #69 (map #59). Question: how good each effect is, the dry/wet law, latency alignment, FX chain routing,
and which DSP from the old DAW code is worth bringing back (limiter, gate, de-esser, FDN reverb, Hilbert
shifter). Each item below is **present**, **missing**, **wrong** or **open** (the manual doesn't say, so we
need to decide).

Sources:

- **The manual**: the reference synth's user guide, read as text. `manual l.N` is a line number in that text
  file, which is kept outside the repo. Mixer bus routing is at l.6239-6310 and the FX chapter at l.6325-7611.
- **Vital** source (GPL; we read it for methods and copied nothing): `src/synthesis/effects/{delay,reverb,compressor,phaser,distortion}.cpp`,
  `src/synthesis/modules/{chorus,flanger,distortion}_module.cpp`, `reorderable_effect_chain.cpp`,
  `synth_voice_handler.cpp`, `framework/futils.h`, `common/synth_parameters.cpp`.
- **Old DAW code**: tag `android` (not on main). `studio/crates/dsp/src/plugins/{dynamics,freq_shifter,reverb}.rs`
  (MIT/Apache, see `studio/NOTICE` in that tag) and `crates/dsp/src/dynamics.rs` at f70252d.
- **Ours**: `crates/dsp/src` at origin/main 1a1b91d. Every `file:line` below is in that tree. CI on 1a1b91d is
  green (test 1-6, build, test-build). We ran no tests for this note.
- Earlier work: a scratchpad audit of the FX chapter, made at c39cf34. We checked every row we use here again on
  main. Several of its gaps have closed since then: copies of a module, latency alignment, and factory presets
  for every module.

## Summary

The rack does nearly everything the manual's FX chapter lists. It has three racks (MAIN, BUS 1, BUS 2), free
order, up to 8 copies of a module, bypass with a 5 ms fade, one dry/wet law, latency alignment of every route,
118 module presets, and oversampled, anti-aliased distortion. What's left is mostly controls the manual has
that we don't, plus one structural gap: splitters as containers.

1. **The review finding "Direct-routed bus effects arrive late beside the clean direct signal" is fixed on
   main.** It was raised on PR #52 (fx.rs:1402 at 93a8677, 2026-12-08 12:35). 3eaf6d3 fixed it the same day,
   after the merge, and two tests pin the fix. The review thread can be resolved. Evidence is under "Routing
   and latency".
2. **Missing: Bus to Bus routing** (manual l.6268). A bus can only go to Main or Direct (mixer.rs:179).
3. **Missing: splitter modules as containers** (l.7399-7566). Each module has a band mode instead
   (fx.rs:1759-1780), and every module shares one 6 dB/oct split frequency.
4. **Bode shifter has 3 of its 12 controls** (l.6633-6652). Also **wrong**: with FEED at 0.9 the loop gain can go
   past 1, and a ±4 clamp is the only thing that stops it running away (fx.rs:365, fx.rs:2424).
5. **Missing controls that the engine already has, or nearly has**: FX filter PAN and Clean Mode, limiter
   attack 0-10 ms and makeup to 36 dB, compressor makeup to 30 dB, chorus HPF, phaser DEPTH 2, 100 % delay
   feedback.
6. **Missing types**: three reverb types (Vintage, Nitrous, Basin) and the X-Shaper distortion pair.
7. **Open: dry/wet law.** Ours is linear everywhere (mix.rs:7-10). Vital is equal-power for chorus, delay and
   reverb.
8. **Shell boundary**: the FX control table and its visibility rules, user rack and module presets (in
   localStorage), and the Cut/Paste FX Bus clipboard are all still in JS (ui-fx.js). CLAUDE.md doesn't allow
   that.
9. **DAW-era DSP worth porting**: the frequency shifter's sample-rate-aware 10-section quadrature design, with
   its proven feedback bound, and the gate. The look-ahead limiter and the FDN hall are already on main. The
   de-esser adds little next to the Dynamic EQ.

## Routing and latency

### The review finding, checked on main

On PR #52 head (93a8677), `process_routed` added a Direct bus's output straight into `direct`. Nothing delayed
the clean Direct signal or the MAIN path to match. A limiter (254 samples at 48 kHz) or the distortion's
oversampler (28) on a Direct bus therefore summed late beside clean Direct audio.

On main, every path is lined up with the slowest one (fx.rs:1481-1588):

- `route` puts each bus in one of four classes: OFF, DIRECT, MAIN (joins before the MAIN rack) or POST (MAIN
  sends into it) (fx.rs:1500-1505, constants fx.rs:161-164).
- `pre` is the largest latency of the buses that join MAIN before its rack. `main_lat = pre + lat[0]`. `top` is
  the largest of `main_lat`, `pre + lat` of the POST buses and `lat` of the DIRECT buses (fx.rs:1507-1516).
- The clean Direct signal is delayed by `top` (fx.rs:1525). A DIRECT bus is delayed by `top - lat[b]`
  (fx.rs:1537-1538). MAIN output is delayed by `top - main_lat` (fx.rs:1552). POST buses are delayed by
  `top - pre - lat[b]` (fx.rs:1564). So every path comes out `top` samples after its input.
- `bus_latencies` (fx.rs:1618-1633) counts the latent modules on each bus, plus copies (`copies_latency`
  slots.rs:444) and modules that are still fading out.
- The delay buffers hold 2 × bus cap, and that covers the worst `top` (fx.rs:1313-1317).
  `LatComp` crossfades a change of delay over 5 ms (latency.rs:4, :52-85).
- The caller hands over clean Direct and gets back Direct with the buses added. It applies the DIRECT fader
  after that (lib.rs:3551-3561). The manual puts the DIRECT level after everything routed to Direct (l.6292),
  so the fader placement is right.

Worked example at 48 kHz, with a limiter on BUS 2, BUS 2 to Direct and clean Direct present: `lat = [0, 0, 254]`,
`top = 254`. Clean Direct is delayed by 254, BUS 2 by 0 after its own 254, and MAIN by 254. One tap.

Tests: `direct_and_pre_main_buses_line_up_with_main` (fx.rs:3669) sends an impulse through six route
combinations and requires a single tap at the limiter latency. Case `(2, [None, Some(true)], true, 3.0)` is the
review's own scenario. `every_path_lines_up_with_a_latent_bus_on_each_side_of_main` (fx.rs:3688) covers a
latent bus on each side of MAIN. A split band waits for its module's latency too (`band_lat`, fx.rs:1783).
**Present.**

What's still uncovered:

- No test puts a latent **copy** (a second distortion, or a limiter copy) on a Direct bus. The code path
  exists (slots.rs:444), but no test runs it. Target: extend `routed_impulse` with a copy and require one tap.
- Alignment costs input latency. Every path, the clean sub included, plays `top` samples late: 5.6 ms for
  limiter plus distortion at 48 kHz, and up to 10 latent modules per bus (`LATENT_MODULES_PER_BUS`
  fx.rs:154). The manual offers a host latency report for the limiter (l.6747-6749). A browser has no host to
  report to. **Open:** show the total on the FX page (a Rust export of `top`), or accept it.
- Vital needs none of this. Its distortion has no oversampler of its own (oversampling is global,
  sound_engine.cpp:226) and its compressor has no look-ahead, so its chain has zero latency.

### Chain routing against the manual

| Manual | Ours | Status |
|---|---|---|
| Racks MAIN, BUS 1, BUS 2; anything routed to MAIN runs through its rack top to bottom (l.6356-6424) | `run_bus` iterates `p.order`, then the copies (fx.rs:1636-1661) | present |
| Any of 13 modules, any order, repeats allowed (l.6333) | 14 kinds; primary plus up to 8 copies (`MAX_COPIES` slots.rs:11); the convolver can't be copied (slots.rs:41) | present |
| Bus routes to Main, Direct, or **the other bus** (l.6264-6268) | `bus_route` is clamped to Main/Direct (mixer.rs:179) | **missing** Bus→Bus |
| Bypass every module of a bus (l.6488-6489, l.6252) | X2_BUS_BYPASS 2164-2166; `fx_bus_op` | present |
| MAIN sends into a bus (post-MAIN) | `main_sends_to_bus` fx.rs:1477 | present (ours, not in the manual) |
| Filters/oscillators to Direct skip filter and FX (l.1259, l.6047) | `direct` path in lib.rs:3551 | present; Vital does the same (`kDirectOut`, synth_voice_handler.cpp:66) |
| FX run once on the voice sum; per-voice sources retrigger FX params per note (l.6562-6575) | `fx_p.note` from the newest voice (lib.rs:3478-3487) | present |

## Dry/wet law

- Ours is a linear crossfade, `dry + (wet - dry) * mix`, and every module uses it (mix.rs:7-10). Mixes stored
  under the old per-module laws are converted to it, with an output gain (mix.rs:41-60, gated by `X2_FX_REV`).
  **Present.**
- The manual only says 0 = all dry and 100 = all wet (e.g. l.6689). The curve between those isn't given.
- Vital uses an equal-power crossfade (`sin(πt/2)` and its complement, futils.h:346-357) for chorus
  (chorus_module.cpp:133-154), delay (delay.cpp:79-80) and reverb (reverb.cpp:110-111). It uses a linear
  crossfade for distortion (distortion_module.cpp:86), the compressor (compressor.cpp:138) and the phaser.
- Why it matters: a wet signal that is decorrelated from the dry (reverb tail, chorus, long delay) sums about
  3 dB quieter at 50 % under a linear law. A comb effect (flanger, phaser, short delays) sums correctly under a
  linear law, and equal-power would add up to 3 dB at 50 %.
- **Open:** keep linear, or switch the decorrelating modules (chorus, delay, reverb, hyper, convolve) to
  equal-power, behind `X2_FX_REV` so stored patches render the same. Target if we switch: pink noise into the
  reverb, with the wet RMS matched to the dry. At mix 0.25, 0.5 and 0.75 the output RMS should be within
  ±0.5 dB of the dry RMS.

## Module by module

Fx.rs line numbers. "Range" items are the `FX2`/`FX_EXT` tables (fx.rs:196-372).

### Bode frequency shifter (l.6618-6657)

| Manual | Ours | Status |
|---|---|---|
| SHIFT, MIX, LEVEL | Hz −1000..1000 linear (fx.rs:364), `dry_wet` (fx.rs:2425) | present |
| FEED into the shifter (l.6647) | one-sample loop, 0..0.9 (fx.rs:365, 2422-2424) | **wrong**: see below |
| MONO INPUT, RANGE, DIR (centre = channels go opposite ways), WIDTH, DELAY + BPM, BALANCE, BLUR, Retrig on SHIFT (l.6633-6650) | none | **missing** |

- The Hilbert pair is 4+4 allpass sections with fixed coefficients (fx.rs:863-907), tuned for a 48 kHz-class
  rate. We measured the image (wrong sideband) rejection at 48 kHz from the transfer function: −15 dB at 10 Hz,
  −37 dB at 20 Hz, −44 dB at 30 Hz, −44 to −57 dB from 40 Hz to 22 kHz. Bass fundamentals at 30-60 Hz
  therefore carry an image only about 44 dB down.
- FEED: the output `i·cos + q·sin` can carry up to √2 times the input's energy. That makes the loop gain up to
  0.9·√2 ≈ 1.27, more than 1. The only thing stopping a runaway is the ±4 clamp (fx.rs:2424). The DAW-era
  shifter caps feedback at 70 % for exactly this reason. It is under 1/√2, so the small-gain argument applies
  (android:studio/.../freq_shifter.rs:25-29).
- Targets: (a) image rejection at least 60 dB from 20 Hz to 20 kHz at 44.1, 48 and 96 kHz. Design the
  coefficients per sample rate, the way the DAW-era design does (an elliptic half-band split into two allpass
  chains, freq_shifter.rs:63-80; hiir in /opt/dsp-refs uses the same method). (b) At full FEED, a 0 dBFS sine
  for 10 s never reaches the clamp. (c) The full control set, each with a test (DIR centre: L shifted up and R
  down by the same Hz).

### Chorus (l.6660-6691)

- Two taps per side, rate free or synced, two delays, depth, feedback, mix: **present** (fx.rs:2167-2197).
- LPF/HPF after the wet signal, chosen by clicking the label (l.6686-6688): low pass only (fx.rs:2183-2191), and
  the filtered wet also feeds the feedback, so the filter sits in the loop (fx.rs:2192). **Missing** HPF. Ours
  also differs in where the filter sits.
- Vital: 1-4 voice pairs, feedback ±0.95, and a filter on the wet signal (synth_parameters.cpp:245-252).

### Compressor, multiband, limiter (l.6694-6782)

- Threshold to −120 dB, ratio, attack, release, Classic/Modern/Limiter modes, a knee, and a true-peak look-ahead
  limiter (dynamics.rs:108-252): **present**.
- With the ratio at Limit, the attack range is 0-10 ms and makeup 0-36 dB (l.6742-6746). Our look-ahead is fixed
  at 5 ms (dynamics.rs:9) and the shell hides ATTACK in limiter mode (ui-fx.js:175). Makeup tops out at 24 dB
  (fx.rs:346). **Missing.** Target: attack 0-10 ms with constant latency (size the look-ahead for 10 ms), and
  drive up to 36 dB.
- Compressor makeup "about 30 dB" (l.6766-6767): ours is 0..24 dB (fx.rs:346). **Missing** the last 6 dB.
- The multiband is its own module (M_OTT). Its default mode is Classic (X2_OTT_MODE default 0, fx.rs:274): a fixed
  curve with no threshold. The manual's multiband shares THRESH/RATIO/ATTACK/RELEASE/GAIN and adds BELOW
  (l.6770-6778). **Open:** should new instances start in Modern? Stored patches keep 0 either way.

### Delay (l.6834-6912)

- Normal, ping-pong and tap modes, L/R times with scalars, sync, link, a filter with FREQ and width, and
  crossfaded time changes (fx.rs:2115-2165): **present**.
- FEEDBACK is clamped to 0.85, with a hard ±4 clamp in the loop (fx.rs:2151, 2160). Vital goes to ±100 % with a
  saturator in the loop (delay.cpp:26-32, 81). **Missing** long, self-sustaining repeats. Target: feedback
  up to 1.0 with a soft limiter in the loop. At 1.0, a 1 s burst decays less than 1 dB over 10 s and never
  reaches the clamp.
- MS time is 20..900 ms (fx.rs:235), but the buffer holds 5.94 s (fx.rs:855). The new-instance defaults are a
  0.75 right scalar (fx.rs:234) and a filter width of 0.2 (fx.rs:239, a narrow band). **Open:** widen the MS
  range and use neutral defaults for new instances only.
- High-quality option (l.6862) and dragging in the display to set FREQ/Q (l.6902-6906): **missing**.

### Distortion (l.6914-6997)

- 12 types, 4× oversampling, first-order ADAA on the hard-edged shapers, a DC blocker after the lopsided ones,
  pre/post filter with key track, and a dry path aligned to the oversampler (fx.rs:1835-1906): **present**,
  and better than Vital (6 types, no per-module oversampling, synth_parameters.cpp:89).
- X-Shaper and X-Shaper (Asym), with two drawn curves morphed by DRIVE (l.6956-6996): **missing**.
- SUB SAFE (`dist_split_hz` default 110 Hz, a 6 dB/oct one-pole split, fx.rs:1840-1853) is ours, not the
  manual's.

### Equalizer, Filter, Utility (l.6999-7150, l.7568-7590)

- EQ: low and high bands each switch between shelf, peak and pass, and there is an extra mid band
  (fx.rs:2391-2413). **Present.** The band ranges are narrow: low 30-600 Hz, high 1-16 kHz (fx.rs:354, 359). The
  RBJ bilinear design (fx.rs:928-988) cramps near Nyquist. Target: both bands cover 20 Hz-20 kHz, and a 15 kHz
  peak's magnitude is within 1 dB of the analog prototype at 48 kHz.
- FX filter: the voice filter on the sum, with key track (fx.rs:2430-2444). **Present.** PAN (l.7093-7098) is
  **missing**: the slot is marked "(pan unused)" (fx.rs:259), and `process_sample` is called with the default
  extras (fx.rs:2443), so Clean Mode (l.7080-7082) is **missing** as well. The VAR label doesn't follow the type
  (l.7083-7092): ui-fx.js:209 hard-codes 'VAR'. **Missing.**
- Utility: polarity, LPF/HPF, width, pan and mono bass (fx.rs:2446-2479). **Present.** The mono bass is a
  6 dB/oct side high-pass (fx.rs:2471), so an octave below FREQ about half the side energy is still there. Target
  (behind the revision gate): side at least 24 dB down one octave below FREQ.

### Flanger, Hyper/Dimension, Phaser (l.7152-7283)

- Flanger: everything in the manual **present** (fx.rs:2199-2217). Feedback ±0.95, which matches Vital's
  bipolar range.
- Hyper: rate, unison 0-7, detune, retrig, and dimension size and mix are **present** (fx.rs:1908-1956). The
  rate is tied to DETUNE (fx.rs:1914-1915), there is one shared LFO, and even at DETUNE 0 the delays sweep 2 ms
  on a 7 ms base (fx.rs:1917-1918). Dimension is two static taps (fx.rs:1946-1951); the manual describes four
  lines out of phase with slow amplitude modulation (l.7228-7231). **Partial.**
- Phaser: poles, rate, sync, feedback and phase are **present**. DEPTH 2, the offset between stages (l.7261),
  is **missing**. The sweep is linear in Hz (`base·(1 + 18·depth·lfo)`, fx.rs:2232), so the notches spend most
  of their time at the top. Target (behind the gate): the sweep is symmetric in octaves.

### Reverb (l.7285-7397)

- Room (comb/allpass, fx.rs:2248-2283), Plate (a figure-eight tank, reverb.rs:12-22) and Hall (an 8-line
  Hadamard FDN, reverb.rs:24-29), plus pre-delay sync, lo/hi cut and width: **present**.
- Vintage, Nitrous and Basin (l.7339-7393), the Hall's SPIN RATE/DEPTH (l.7333-7335, fixed internally at
  reverb.rs:29), and the default type (the manual's is Plate; ours is Room, fx.rs:252): **missing**.
- Lo/hi cut is one-pole, outside the tank (fx.rs:2305-2321). Vital's reverb is a 16-line FDN with chorus and
  in-loop filters (reverb.h:34).

### Rack and module operations (l.6375-6610)

- Present: rack presets, Init, add with +, reorder, bypass, remove, module menu with Factory presets
  (118 entries, factory_fx.rs:142), and Duplicate FX Module (ui-fx.js:729, slots.rs:226).
- Missing: Lock FX Bus and Lock All (l.6539-6543), Save as Default Preset (l.6602-6603), Alt-drag to copy with
  and without modulation (l.6454-6466), and a per-bus Load/Save (l.6544-6546).
- Wrong layer: Cut/Paste FX Bus keeps its clipboard in JS and writes bus params one by one
  (ui-fx.js:681-688). Cut doesn't remove anything.

## DAW-era DSP worth porting

| DSP | Where it lives | On main? | Worth it? |
|---|---|---|---|
| Look-ahead true-peak limiter | android:studio/.../dynamics.rs:497 (Maximizer), f70252d dynamics.rs:196 | yes: fx/dynamics.rs:120-252, same min-hold plus moving-average method | done; only the attack range is missing (above) |
| FDN reverb | android:studio/.../reverb.rs:1-2 (8-line Hadamard FDN with input diffusion) | yes: Hall, reverb.rs:24-29 | done; use it as the core for the missing types and for SPIN |
| Hilbert frequency shifter | android:studio/.../freq_shifter.rs (10 sections, f64, coefficients designed for each sample rate, Up/Down/Up&Down/Stereo modes, feedback ≤ 70 %) | no: 4 fixed sections, f32 | **yes**: the base for the Bode rebuild, and it fixes the FEED bound |
| Gate / expander with hold | android:studio/.../dynamics.rs:222, f70252d dynamics.rs:338 | no | **yes, small**: tightens release tails and gated basses; reuses the compressor detector |
| De-esser (dynamic high shelf) | android:studio/.../dynamics.rs:352 | no | low: the Dynamic EQ after the rack already does dynamic shelving; the manual has no de-esser |

Port the method and write our own Rust. Each module also needs its params in the Rust tables and a test.

## Shell boundary (CLAUDE.md), seen while reading

- `FXUI_MODULES` (ui-fx.js:55-242) holds each module's control ids, labels, kinds and visibility predicates,
  e.g. `(g) => g(2167) < 1.5` (ui-fx.js:173-175). The decisions "what is visible" and "what a control shows"
  belong in Rust: a `fx_module_layout(m)` export plus a visibility export, with tests.
- User rack and module presets are captured, deduped, sorted and stored in JS (ui-fx.js:244-256, 665-672,
  713-726).
- `BYP ALL` writes param 2164+bus straight from JS (ui-fx.js:465), next to the Rust `fxBusOp` path.
- The `ui-fx.js` baseline in scripts/shell_logic_baseline.json:143 counts these lines. Move them, don't grow the
  baseline.

## Targets in one list

1. Resolve the PR #52 review thread: the fix is 3eaf6d3, pinned by fx.rs:3669 and fx.rs:3688. Add a test with a
   latent copy on a Direct bus.
2. Bode: per-sample-rate quadrature design with at least 60 dB image rejection from 20 Hz to 20 kHz, FEED loop
   gain under 1 (no clamp hits), and the 9 missing controls, each with a test.
3. Bus→Bus routing in mixer.rs, with latency alignment and a single-tap impulse test like fx.rs:3669.
4. Limiter attack 0-10 ms at constant latency and makeup to 36 dB; compressor makeup to 30 dB.
5. FX filter PAN and Clean Mode wired to `FilterExtra`; the VAR label from Rust.
6. Chorus HPF toggle; phaser DEPTH 2 and an octave sweep; delay feedback to 1.0 with a soft limiter in the
   loop; EQ bands over 20 Hz-20 kHz. Anything that changes stored patches goes behind `X2_FX_REV`.
7. Splitter containers (L/H, L/M/H, M/S) with their own LR4 crossovers. Band-split modules stay bit-exact for
   old patches.
8. Reverb: Plate as the new-instance default; SPIN controls (defaults equal to today's fixed modulation, so
   existing patches render bit-exact); Vintage/Nitrous/Basin on the FDN core.
9. Gate module, ported in method from the DAW-era expander.
10. Move FX layout, visibility, user presets and the bus clipboard into Rust exports with tests.

## Open decisions

1. Dry/wet law: linear (today) or equal-power for the decorrelating modules (as in Vital), gated by revision.
2. Show the rack's alignment latency on the FX page, or cap it (e.g. at most one latent module per path)?
3. New multiband instances: Classic or Modern by default?
4. Splitters: real containers (manual) or keep per-module band modes and only steepen the crossover?
5. Which of the three missing reverb types are worth building for a bass synth (the manual gives controls,
   not algorithms)?
6. De-esser: drop, given the Dynamic EQ?
