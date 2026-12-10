# Dynamic EQ: today against the first release and the reference dynamic EQ

Ticket #71 (map #59). Question: how does the DYNAMIC EQ tab behave today, compared with the first release and the
reference dynamic EQ? Areas: the automatic equalizer (EQUALIZE, SEPARATE, Remove resonances), how it detects and
places bands, analysis smearing near a bass fundamental, and the features we lack (ratio/knee, key filter,
oversampling, transfer display, per-band makeup and solo). Each item below is marked **present**, **missing**,
**wrong** or **open** (needs a decision).

Sources:

- **The reference**: the reference dynamic EQ's user guide (vendor PDF, read as text). `ref l.N` are line numbers
  in that text file, which is kept outside the repo. The guide is the primary source for its own behaviour. The
  synth manual used for the other areas has no dynamic EQ chapter.
- **Compressor theory**: D. Giannoulis, M. Massberg, J. D. Reiss, "Digital Dynamic Range Compressor Design — A
  Tutorial and Analysis", J. Audio Eng. Soc. 60(6), 2012. It defines threshold, ratio, soft knee, attack/release
  detectors and look-ahead.
- **First release**: commit 4697650 (2026-12-03). The history since then is `git log -- crates/dsp/src/dynamic_eq
  web/src/ui-eq.js` (39 commits).
- **Ours**: `crates/dsp/src` and `web/src` at origin/main 1a1b91d. `file:line` refers to that tree. The page was
  checked in the served main build (127.0.0.1:8290, DYN EQ tab) with Playwright.
- **Measurements**: a NumPy model of `map_fft_to_log_bins` and `smooth_curve` (auto_eq.rs:308-346, :520) and of
  `tube_saturate` (math.rs:61). The model is a re-implementation, so every number below must be pinned again as a
  Rust test before it counts.

## Summary

The engine covers almost everything the reference guide describes, and per-band dynamics behave like the
reference: Gain at low input, Gain + Dynamic Gain at high input, three transfer shapes, Auto (opto) times, RMS,
peak hold, transient mix, link, detector delay, detector modes, band-pass pre-filter, harmonics and four EQ
modulators. Since the first release, the auto EQ fixes are real: the solver now hears the EQ input, empty bands
are no longer boosted, and the C2 fundamental is no longer cut by 13 dB. The external key also came back as a
per-band key from the shared sidechain. Three real faults remain:

1. **Wrong: the analyser cannot see a bass fundamental.** It uses a 2048-point FFT (23.4 Hz bins at 48 kHz),
   mapped onto 128 log bins. In the model:
   - A 41.2 Hz sine (E1) peaks in the 23.5 Hz display bin (−9.7 st), and a 65.4 Hz sine (C2) in the 50.4 Hz bin
     (−4.5 st).
   - From 30 to 130 Hz, the peak snaps to a few fixed bins (20, 23.5, 50.4, 73.8, 96.8 Hz).
   - The −6 dB width of one sine is 1.8-2.0 octaves below 60 Hz.
   - In a saw at 41 or 55 Hz, nothing dips between f0 and 2f0, so the first two harmonics merge.

   Both the display and EQUALIZE / SEPARATE / Remove resonances read this curve, so they place bands at the
   wrong frequencies near the fundamental.
2. **Wrong: Remove resonances on a bass finds bands that aren't there.** On an A2 saw (110 Hz) in the model it
   places notches at 73.8 Hz (no content there) and at 102 Hz. With a finer FFT it notches the saw's own
   harmonics. A clean saw has no resonances. For a synth, the played pitch is known (`last_pitch_hz`), but the
   detector doesn't use it.
3. **Wrong: SATURATION and ANALOG run at 1×.** At SATURATION 100 %, a 3.17 kHz sine at −6 dBFS gives an alias
   at −43.5 dB below 16 kHz. A 4.99 kHz sine gives −28 dB. The reference offers oversampling (ref l.219-251).
   We have none.

The missing features, by weight:

- the level transformation graph (ref l.1583-1592)
- auto-EQ range and limits: bottom/top frequency, space-in-mix limit, never amplify, analysis Save/Load/Draw
  (ref l.1792-1833, l.1699)
- a target analysed from a file
- look-ahead
- a transfer and gain-reduction display per band

Ratio/knee and per-band makeup are not in the reference. They are a design choice, listed under open
decisions.

## Today against the first release

| Area | First release (4697650) | Today | Evidence |
|---|---|---|---|
| Auto EQ input | solved on the main-thread copy that never heard audio; fallback read the EQ *output* (`live_db`) | worklet engine; analyser reads the EQ input; display keeps the output | 1dfecc9, 3864130; auto_eq.rs:228-240 |
| EQUALIZE level match | plain mean over 40 Hz-12 kHz; Init at C2 vs club-sub cut 65 Hz by 12 dB, boosted 2-16 kHz by up to 14 dB, output −13.7 dB | energy-weighted on bins within 48 dB of the input's peak; boosts capped by distance below the peak (12 dB near the peak, 3 dB at −36 dB) | `match_residual` auto_eq.rs:547; 3864130, b1ff72b; tests.rs:386, :405 |
| Sidechain | one internal kick generator as the key | per-band key from the shared list: synth taps, FX buses, any matrix source as a level key, plus LISTEN | fe065bc, 75ae491; mod.rs:931; sidechain.rs:696 |
| Matrix | none | every continuous EQ param is a destination (per-sample redesign); per-band GR, detector level and input level are sources | c0c876e; eq_mod_tests.rs:46-156 |
| Analog | small-signal gain > 1 inside the biquad feedback; low bands latched to DC | unity small-signal gain | 99fc080 |
| Edge HP/LP | odd orders not Butterworth | −3 dB at cutoff, flat, every slope | d017c9a; tests.rs:25 |
| Linear/Squared shapes at a 0 dB threshold | on/off switch | span ≥ 12 dB above threshold | d017c9a; detector.rs:110; tests.rs:251 |
| Right/side curves | not drawn | drawn dashed when a band works on one channel | 132d1f4 |
| Hot path | exp/pow per sample | coefficients cached on the 16-sample tick, bit-identical | 72f1ad8; tests.rs:331 |

What did **not** change since the first release: FFT size, bin mapping, resonance detector, band-fit model,
`Auto` attack, transfer law (apart from the 12 dB span), and the absence of oversampling and look-ahead.

## Item by item against the reference

### Bands and filters

- 7 bands, serial (`NUM_EQ_BANDS` mod.rs:30; ref l.1327-1331). **Present.**
- Filter types: `EqFilterType` filters.rs:14-28 has 14 types, including resonant shelves, band shelf, 1-pole
  HP/LP, notch and tilt. Band slope is 12-60 dB/oct (`BAND_SLOPES_DB` mod.rs:51). **Present.**
- Edge HP (also DC blocker) and LP at 6-120 dB/oct (ref l.549-551; `EDGE_SLOPES_DB` mod.rs:49). **Present.**
- Per-band channel: both, L/M or R/S (ref l.1300-1305; `BandChannel` mod.rs:34, curves `curve_rs_db`).
  **Present.**
- Dry/Wet scales only peak and shelf gains (ref l.492-493; mod.rs:750, output gain × dry/wet mod.rs:1060).
  **Present**, same rule as the reference.
- Harmonics: log or linear spacing, depth, semitones, max count, grid, dynamics by fundamental (ref l.1487-1530;
  harmonics.rs). **Present.**
- Four EQ modulators: LFO, follower, random, pitch track with an offset (ref feature page; mod.rs:599-660).
  **Present.**

### Per-band dynamics

- Gain at low input, Gain + Dynamic Gain at high input, levels in between interpolated (ref l.18-25). Range is
  ±24 dB, threshold −60..0 dB (lib.rs:4311-4312). **Present.**
- Transfer shapes Linear / Squared / Logarithmic (ref l.1554-1560; `GainMapCoeffs::map` detector.rs:122-138).
  **Present, law differs.** Our curve runs from the threshold to `threshold + max(−threshold, 12)` dB, normally
  0 dBFS, and reaches the full Dynamic Gain only at the top. The guide says Logarithmic is dB-linear over the
  whole level range ("−90→−80 dB and −10→0 dB produce the same difference"), so its slope (dB of gain per dB of
  level) is not tied to the threshold.

  Example, threshold −24 dB, Dynamic Gain −12 dB, detector at −12 dBFS: Linear gives −2.4 dB, Squared −4.0 dB
  and Logarithmic −6.0 dB. So with the defaults a bass that peaks below 0 dBFS never gets the gain shown on the
  bar.

  **Open**: should the top of the range be a parameter (a "range" or "knee top"), or should the reference's
  slope be measured? See the open decisions.
- Attack / Release with Auto = opto (ref l.43-44). Ours (detector.rs:218-226, :485-493):
  - Auto attack is a **fixed 10 ms**.
  - Auto release is 45 ms while the envelope is above −6 dBFS, rising to 225 ms at silence.

  This is program-dependent on the *level*, not on how long or how hard the band has been working, and the
  guide gives no numbers. **Open**: measure the reference's auto times.
- RMS length (peak at 0), peak hold, detector delay ≤ 50 ms, level gain, transient mix, channel link
  (ref l.1409-1462; detector.rs:48-91). **Present.** The guide mentions a true-RMS option (ref l.1428-1429) and
  a link grid (ref l.1640-1655). Both are **missing**. They matter little for a mono-ish bass.
- Detector source: the band chain, the EQ input (Input switch), or a sidechain key (ref l.1322-1332; mod.rs:931-946).
  **Present.** A level key (matrix source) bypasses filtering and RMS, which is correct.
- Detector modes Filtered Compensated / Filtered / Entire spectrum (ref l.1464-1480; detector.rs:343-372, :427-438).
  **Present.** The compensation is our own fit: `bw_comp`, between 1 and 4.5, detector.rs:362. The guide gives no
  numbers.
- Key filter: one band-pass pre-filter per band, with freq, Q and monitor (ref l.1561-1574; `bp_*`
  detector.rs:66-68, Listen in the shell). **Present.** The shared sidechain module also has a key HP/LP
  (sidechain.rs:23-24, `F_HP/F_LP`). The EQ band key is read before those (`sc_eq_keys` sidechain.rs:696).
  **Open**: say in the UI which filter applies to an EQ band key, or apply the module's HP/LP.
- Look-ahead: the reference guide pairs look-ahead with peak hold (ref l.1439-1442). **Missing.** We only have
  detector *delay* (the band reacts later), which is the opposite.
- Gain smoothing and zipper: dynamic gain is smoothed with τ = 1.8 ms (mod.rs:569), and the filters are
  redesigned every 16 samples (mod.rs:851), or every sample when the matrix drives the band. **Present.**

### Transfer and gain-reduction display

- The level transformation graph (ref l.1583-1592), a drawn curve from input level to dynamic gain, with Shift
  and Scale. **Missing.** We don't draw a transfer curve at all, not even for the three fixed shapes.
- Per-band live gain: `band_dyn_gain_db`, `band_det_level_db` and the summed `total_gr_db` are in telemetry
  (mod.rs:331-338). The shell shows the global GR meter, the detector level in the Dynamics pane and the live
  curve. A per-band GR bar in the band list is **missing**. The reference's main view moves the band handle
  (ref l.14-15).

### Solo, listen, makeup

- Auto-listen: dragging solos the band as a band-pass, and click-to-listen anywhere (ref l.566-571; mod.rs:882-889,
  `auto_listen_*` params 418-420). **Present.**
- Sidechain / band-pass LISTEN (ref l.1566 "Play"; `sc_listen` mod.rs:952). **Present.**
- Per-band makeup gain: not in the reference, because static Gain plays that role. Ours: static `gain_db`, and AGC
  for the whole EQ (mod.rs:1044-1057). **Not needed** unless we add ratio-based bands (see the open decisions).

### Global

- Input/Output gain, Soft saturation, Analog, Nonlinear gain, AGC, Safety limiter, Shift, Smoothness (ref
  l.491-535, l.360-400; params 400-411). **Present.**
- Oversampling (ref l.219-251). **Missing.** It matters because SATURATION and ANALOG are nonlinear at 1× (see
  the summary for the alias numbers).
- Analyzer: Fill, Rainbow, Sonogram, Pause, Band graphs, Areas (ref l.558-600). **Present.** FFT size, overlap,
  time resolution and super-resolution (ref l.727-787) are **missing**, and the fixed 2048 is the root of
  fault 1.

### Automatic equalizer

| Reference | Ours | Status |
|---|---|---|
| Analyse source / target from live audio (ref l.1692-1710) | `start_analyze_source/target` auto_eq.rs:111-127, long-term mean capped at 120 frames | present |
| Source from a file (ref l.1696) | `analysis_pcm` resample.rs:113 keeps 65,536 samples: 16 excerpts of ~85 ms (≈1.4 s at 48 kHz) | present, **thin** |
| Target from a file (ref l.1709) | none | **missing** |
| Load / Save / Draw an analysis (ref l.1699) | 5 built-in source profiles (`load_source_profile` auto_eq.rs:137); no save or draw | **missing** (save, draw) |
| Equalize (ref l.1718-1741) | `solve_equalize` auto_eq.rs:350: energy-weighted residual, greedy band fit | present |
| Separate, static cut where the source is louder than the space-in-mix limit (ref l.1742-1764, l.1809-1818) | `solve_separate` auto_eq.rs:365: geometric mean of the two prominences, written as 25 % static + 85 % **dynamic** gain at −26 dB threshold | present, **differs** (dynamic, no limit) |
| Remove resonances, notch by default, optional peak (ref l.1766-1772, l.1835-1837) | `solve_remove_resonances` auto_eq.rs:390: narrow-minus-wide prominence > 2 dB, Q 7.5 dynamic peak cut up to −15 dB | present, **wrong on harmonic input** (fault 2) |
| Bottom / Top frequency (ref l.1792-1797) | fixed bins 4..124 (≈ 22 Hz-18 kHz) | **missing** |
| Maximum bands (ref l.1801) | 1-7, default 6 (param 421, auto_eq.rs:90) | present |
| Space in mix limit (ref l.1809-1818) | constant offsets +6/+8 dB in `solve_separate` | **missing** |
| Never amplify (ref l.1830-1833) | none | **missing** |
| Algorithm Default / Optimized / Super-fast (ref l.1820-1829) | one greedy fit | not needed |
| Transformation of the requested response (ref l.1838-1842) | none | **missing**, low priority |
| Swap, Reset (ref l.1774, l.1762) | `swap_source_and_target`, `reset_analysis` | present |

**How bands are found and fitted** (`fit_bands_to_residual` auto_eq.rs:440-517). The fit is greedy: take the
largest |residual| bin, estimate the width at half height, subtract a Gaussian (peak) or logistic (shelf) model,
and repeat.

- Q comes from `bw_oct = width/128 × 10` (auto_eq.rs:469). That is close to the true 0.0785 oct per bin.
- A shelf is chosen only below bin 12 (≈ 39 Hz) or above bin 114, and only when wider than 12 bins
  (auto_eq.rs:473).
- The subtracted model is not the biquad that gets built. Nothing checks the built curve
  (`update_curve_telemetry` mod.rs:1086) against the requested residual. Target 4 below covers this.
- SEPARATE and EQUALIZE both use threshold −26 dB for every band (auto_eq.rs:492), whatever the input level.

**Analysis smearing near the fundamental.** This is fault 1. These numbers come from the model, 48 kHz, sine
at −6 dBFS:

| Sine | Peak display bin, 2048 (today) | Error | Peak bin, 8192 | Error |
|---|---|---|---|---|
| 41.2 Hz (E1) | 23.5 Hz | −9.7 st | 42.8 Hz | +0.7 st |
| 55 Hz (A1) | 50.4 Hz | −1.5 st | 56.2 Hz | +0.4 st |
| 65.4 Hz (C2) | 50.4 Hz | −4.5 st | 62.7 Hz | −0.7 st |
| 82.4 Hz (E2) | 73.8 Hz | −1.9 st | 82.3 Hz | 0.0 st |
| 110 Hz (A2) | 96.8 Hz | −2.2 st | 114.0 Hz | +0.6 st |
| 220 Hz and up | | within ±0.5 st | | within ±0.75 st |

Saw f0/2f0 dip: 0 dB at 41 and 55 Hz, 4.5 dB at 82 Hz today. With 8192 points: 53, 39 and 62 dB.

The cause is twofold:

- **Resolution.** The Hann main lobe is ±2 bins, ±47 Hz.
- **Mapping.** Where a display bin is narrower than an FFT bin, the code interpolates magnitude linearly between
  two FFT bins (auto_eq.rs:324-331, commented "super-resolution", which it isn't). Where the display bin is
  wider, it RMS-averages FFT bins. The two branches meet at fixed frequencies, and the peak snaps to them.

The reference handles this with a real super-resolution mode, or larger FFTs (ref l.738-742, l.785-787).

### Shell boundary (CLAUDE.md), seen while reading

- ui-eq.js:3459-3468 decides whether EQUALIZE/SEPARATE are ready (`hasSrc && hasTgt`). Rust doesn't block on
  that: `solve_equalize` falls back to the live input (auto_eq.rs:351-355), so a "dimmed" button still acts.
  Move the readiness rule into Rust and make the two sides agree.
- ui-eq.js:2359-2360: the edge HP/LP frequency drag law (`2^(dx/48)`, clamp) is in JS. ui-eq.js:2434-2440: the
  graph x↔Hz and y↔dB maps are in JS. ui-eq.js:3452 re-clamps Max bands. ui-eq.js carries the largest
  `check_shell_logic` baseline entry, around 250 tokens. Move these when the tab is next touched.
- The "Auto-Opto" button (ui-eq.js:2042-2053) sits inside the BP Pre-Filter box although it sets Attack and
  Release. It is a layout fault only.
- The header shows an "M" glyph and "v17" (ui-eq.js:986). Next to the A-H / Store / A/B / Undo / Redo / Lock
  strip, this echoes the reference's branding and version. #59 puts copying the reference's look out of scope.
  Replace both.

## Targets in one list

1. **Analyser resolution.** Use a larger FFT below about 300 Hz (8192, or multi-resolution: 8192 low, 2048
   high), and replace the interpolation branch with a correct mapping. Rust tests at 48 and 44.1 kHz:
   - sines at 30-1000 Hz peak within ±1 display bin (±0.94 st)
   - saws at 41.2, 55 and 82.4 Hz show an f0/2f0 dip of at least 20 dB
   - the latency of the high band stays at or below today's 43 ms
2. **Resonances.** Remove resonances skips peaks within ±0.5 st of k·f0 (`last_pitch_hz`, k ≤ 32) while a note
   sounds. Test: on a clean saw at 55 and 110 Hz it adds 0 bands. With a +10 dB Q-8 bump at 300 Hz added to that
   saw, it finds one band within ±1 display bin of 300 Hz.
3. **Oversampling** of the SATURATION and ANALOG stages (2× minimum, or ADAA). Test: SATURATION 100 %, a 3.17 kHz
   sine at −6 dBFS, the worst non-harmonic component below 16 kHz is ≤ −80 dB re the fundamental (today −43.5 dB).
4. **Fit accuracy.** After EQUALIZE, compare the built static curve (`static_curve_db`) with the requested
   residual over the weighted bins. Test: RMS error ≤ 1.5 dB and worst error ≤ 3 dB on the four signals in
   b1ff72b (Init C2, sub sine C1, saw C3, reese C1) against three profiles.
5. **Auto-EQ limits** in Rust: bottom and top frequency, never amplify, and a space-in-mix limit for SEPARATE.
   Tests: with never amplify, no solved band has a gain above 0 dB. No band is placed outside [bottom, top].
6. **File analysis**: analyse the whole file (stream it in hops, not 16 × 85 ms excerpts), for both source and
   target. Test: a 30 s file with a tone only in its last 10 s shows that tone in the source curve.
7. **Transfer display**: a Rust export that returns, per band, the static input-level → dynamic-gain curve
   (64 points) and the live operating point. The shell draws it. Test: it matches `GainMapCoeffs::map` at every
   point.
8. **Pin the dynamics law.** These tests don't exist yet. Only "< −3.5 dB" is tested today (lib.rs:5126):
   - the static gain at three levels for each shape, using the worked example above
   - with attack 2 ms and release 40 ms, the 10-90 % times of the dynamic gain on a +20 dB step are within ±10 %
     of 2.2·τ
   - Auto attack and release, pinned to whatever we decide in open decision 2

## Open decisions

1. **The transfer law's top.** Keep "full Dynamic Gain at 0 dBFS", make the span a parameter, or adopt a
   threshold + ratio + soft-knee law (Giannoulis et al. §2), with the range capped at Dynamic Gain? Ratio and
   knee aren't in the reference. If we add them, per-band makeup has to be decided too.
2. **Auto attack and release.** Measure the reference's opto timings on a tone burst and decide whether ours
   should depend on history as well as level.
3. **Look-ahead.** Add per-band or global look-ahead, which costs latency in the worklet, or document that
   detector delay is the only time offset.
4. **SEPARATE: static or dynamic?** The reference makes static cuts. Ours are mostly dynamic. Pick one, or offer
   both.
5. **Remove resonances: notch or dynamic peak?** The reference uses static notches by default, with peaks as an
   option. Ours always makes a dynamic peak.
6. **True-RMS option and link grid**: probably not needed for a bass synth. Confirm and drop them.
