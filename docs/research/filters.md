# Filters: our filter types against the manual, Vital and sst-filters

Ticket #67 (map #59). Question: for every filter type, how do tuning, resonance, saturation, high-cutoff
behaviour, aliasing, modulation smoothness and CPU compare? This includes the legacy MG Low and Acid ladder tuning
that an existing test pins (decision ticket #68). Each item below is **present**, **missing**, **wrong** or
**open** (the manual is silent and we need a decision).

Sources:

- **The manual**: the reference synth's user guide, read as text. References are `manual l.N`, line numbers in
  that text file (kept outside the repo). The filter chapter is l.5499-5947, filter routing l.1250-1290 and
  l.6151-6200, and the type table l.5583-5790.
- **Vital** source (GPL, method only, nothing copied): `src/synthesis/filters/{ladder_filter,diode_filter,
  digital_svf,comb_filter,synth_filter}.{h,cpp}`, `src/synthesis/lookups/memory.h`,
  `src/synthesis/synth_engine/sound_engine.h`.
- **sst-filters** (`/opt/dsp-refs/git/sst-filters/include/sst/filters/`): `DiodeLadder.h`, `VintageLadders.h`,
  `CytomicSVF.h`, `FilterConfiguration.h`, `QuadFilterUnit_Impl.h`, `FilterCoefficientMaker_Impl.h`. Background
  papers are in `/opt/dsp-refs/books` (`SvfLinearTrapOptimised2.pdf`, `VAFilterDesign_2.1.0.pdf`,
  `moogvcf.pdf`).
- **Ours**: `crates/dsp/src` at origin/main 1a1b91d. `file:line` references are in that tree. The tests are
  `filter_tests.rs`, `filter_type_tests.rs`, `filter_ladder_tests.rs` and `filter_quality_tests.rs`.
- **Numbers marked (model)** come from a small numpy script on the linearised difference equations of our code.
  The script is not in the repo, and no cargo run was done for this note. Each one should become a Rust test
  before anyone acts on it.

## Summary

All 79 types the manual lists are in our menu (105 ids, of which 26 are the "Legacy" group), with the manual's VAR labels (`FILTER_TYPE_INFO`, filter.rs:250).
The zero-delay ladders are strong: their resonance sits on the cutoff within 0.5 cent, they self-oscillate at a
steady level, and they are oversampled with alias tests. The rest of the module is in good shape too. Every manual
control is there: drive, Clean mode at -24/+24 dB, PAN at ±2 octaves, MIX, LEVEL, keytrack, the type arrows,
dragging on the display, and F1→F2/Main/Direct routing. Per-sample cutoff modulation, 10 ms type crossfades and
SMOOTH are present and tested.

Findings, most important first:

1. **Wrong (kept on purpose, but still in the menu): the legacy MG Low 6/12/18/24 (ids 20, 0, 21, 1) are about an
   octave flat and cannot self-oscillate.** Their one-pole update `s += (x - s)·g/(1+g)` with `g = tan(πfc/sr)`
   (filter.rs:1395, :1514) has its corner near fc/2. The unit-delay feedback pulls the peak lower still. (Model,
   48 kHz, MG Low 24 at RES 0.9: the peak sits 1267 cents below the cutoff at 100 Hz and 1368 cents below at
   5 kHz.) At full RES the loop gain is 3.77, but this discrete loop needs 4.03 to oscillate at 100 Hz and 5.47 at
   5 kHz. The peak also shrinks from +28 dB at 100 Hz to +9 dB at 10 kHz. **Acid 18** (id 14, :1405, :1647) sits
   about 525-740 cents flat and needs a loop gain of 8.1-12.8 to oscillate, against the 5.1 it has. The pin
   `legacy_ladder_resonance_follows_the_cutoff` (filter_tests.rs:94) only checks octave-to-octave tracking within
   150 cents. The ids are still offered under "Legacy" (`FILTER_MENU_ORDER` filter.rs:359), so a user can still
   pick the off-pitch MG Low.
2. **Wrong (model): Acid Ladder is a 3-pole transistor-style ladder, not a diode ladder.** The manual says it is a
   "circuit model of a diode ladder VCF" (manual l.5769). Ours has 3 poles, oscillates at a loop gain of 8, and
   puts saturators between the stages (`ladder_loop` filter.rs:716, :1348). Vital (`diode_filter.cpp:133-151`) and
   sst (`DiodeLadder.h:97-173`) both model 4 coupled stages, where each stage sees the average of its neighbours
   (`(s[n-1] + s[n+1]) / 2`), and both add a high-pass in the feedback. This is also where the self-oscillation
   pitch is 4 cents off, against 0.5 cent for the other ladders (filter_ladder_tests.rs:153).
3. **Missing: an alias budget for the nonlinear types that run at the base rate.** Only the ladders (2x, or 4x for
   MG Dirty) and the DRIVE input stage (4x) are oversampled. Scream LP/BP, French LP, Dist.Comb, Comb 2, Cmb ±,
   Phaser, Wsp (it clips its states), Formant (tanh on the output) and Add Bass all saturate inside or after the
   loop at 1x (filter.rs:1697, :1836, :1457, :1908, :1733, :1869, :1415). None of them has an alias test. Vital
   runs the whole voice at 2x by default (`kDefaultOversamplingAmount = 2`, sound_engine.h:41).
4. **Missing: PZ SVF is not drawable.** The manual calls it "Drawable filters" (manual l.5779). Ours is a fixed
   LP + ¼ HP SVF with SMOOTH (filter.rs:1902).
5. **Missing: two of the three display modes.** The manual has frequency response, response + live FFT, and
   phase response + FFT (manual l.5810-5860). We only draw the magnitude (`write_curve_db` filter.rs:2369, shown
   by `ui_filter_curve_ptr` crates/wasm/src/ui.rs:133).
6. **Wrong (small): keytrack follows the voice's note, not the oscillator's pitch.** The manual says keytrack
   follows "the pitch of the first oscillator ... that has pitch tracking enabled (including portamento)", and the
   MIDI note only when no oscillator tracks (manual l.5870-5880). Ours uses `v.current_midi` (glide included) for
   both filters (lib.rs:3249, :3267; filter.rs:2079). The oscillators' octave and coarse settings and their
   pitch-track switches are ignored.
7. **Open: comb teeth go flat when the feedback filter closes.** The delay is `sr / fc` (filter.rs:1218 onwards)
   and does not subtract the loop filter's phase delay. It is also read with linear interpolation
   (`dread` :1145). Model figures for Cmb L at 2 kHz: -10 cents with LP FREQ open, -139 cents at LP FREQ 3.6 kHz,
   -386 cents at 630 Hz. Vital (Catmull-Rom read, memory.h:122) and sst (sinc read, QuadFilterUnit_Impl.h:623)
   don't compensate either. Whether to tune the teeth is our choice.
8. **Open: no CPU or memory budget per type.** There is no benchmark. Each `Chan` owns a 32 KB delay buffer
   (`BUF_LEN` 8192 f32, filter.rs:762, :985). A filter holds four Chans (L, R and the two crossfade states), so
   one filter is 128 KB, and 24 voices (16 plus 8 steal tails) × 2 filters come to about 6 MB, even for an SVF.

## Item by item

### Module controls (manual l.5528-5947)

| Manual | Ours | Status |
|---|---|---|
| Power button per filter (l.5529) | `enabled`, 10 ms fade in/out, starts again from rest (filter.rs:2000-2050) | present |
| Route S/A/B/C/N to F1, F2 or a blend of both (l.1257, l.5540) | `OscRoute::Filter1/Filter2/BothFilters` with balance 2300-2304 (lib.rs:3207-3222) | present |
| Filter output to the other filter, Main or Direct (l.6191-6200) | `filter_series` (param 5) + `filter_route` Main/Direct (lib.rs:3255, :3277) | present. F2→F1 isn't possible: series always means F1 into F2. The manual lets either filter feed the other. **open** |
| Type menu, < > arrows, mouse wheel (l.5566-5574) | `FILTER_MENU_ORDER` with groups; < > buttons (web/src/ui-pages.js:306) | present |
| CUTOFF, keytrack at 1 oct/oct (l.5866-5880) | 20 Hz-20 kHz log; keytrack is a 0..1 knob, 1 = 1 oct/oct about note 48 (filter.rs:2079) | present; the source pitch is **wrong**, see finding 6 |
| RES; drag cutoff and RES on the display (l.5884-5892, l.6172) | RES 0..0.98; `pgBindFilterDrag` | present |
| DRIVE, Clean Mode -24 dB in / +24 dB out (l.5900-5912) | `CLEAN_GAIN` = -24 dB (filter.rs:454, :2181); Clean also keeps the ladders below oscillation (:723) | present |
| FAT/VAR knob, MG Low 6 with FAT in Init (l.5921-5926) | Init: F1 Ladder6 ("MG Low 6"), F2 Ladder24, both off (lib.rs:1472-1490) | present |
| PAN: cutoff offset for left and right (l.5932-5940) | ±`PAN_RANGE_OCT` = 2 oct (filter.rs:453); tested at filter_type_tests.rs:125 | present (the manual gives no range) |
| MIX, 100 % = wet (l.5943) | `mix`; the dry path is delayed to match the wet resampling (filter.rs:2190-2245) | present |
| LEVEL in dB (l.5947) | Filter Level 2330/2331, -36..+12 dB (param_meta.rs:646) | present |
| Display: response / +FFT / phase+FFT (l.5810-5860) | magnitude only | **missing** 2 modes |
| Filters as modulation and FM/AM/RM/PD sources (l.2293, l.8604) | `xmod_filt` (lib.rs:3271), Follow sources | present |

### Types (manual table l.5583-5790)

"Model" means a linearised analysis of our equations. "Test" names the test that pins the behaviour.

| Manual type (VAR) | Our id: method | Status and evidence |
|---|---|---|
| MG Low 6/12/18/24 (FAT), "Ladder", "number = slope" (l.5587) | 87-90: zero-delay 4-pole ladder solved with Newton steps, f64 states, 2x oversampled, the 6/12/18 taps tuned so the peak lands on fc (`ladder_tune` filter.rs:676). FAT saturates the resonance path (`fat_path` :736) | present. Peak within 0.5 cent from 55 Hz to 16 kHz (filter_ladder_tests.rs:73); self-oscillates within 0.5 cent (:141); slopes 6-24 dB (filter_type_tests.rs:359); FAT tames the resonance (filter_ladder_tests.rs:209) |
| Low/High 6/12/18/24, Band/Peak/Notch 12/24 (FAT) (l.5596-5626) | 91-104: TPT SVF (Simper's trapezoidal SVF, the same as sst `CytomicSVF.h`). FAT bends the resonance term inside a solved loop (`tick_fat` filter.rs:482) | present. Peak matches the analog prototype within 1e-3 (filter_ladder_tests.rs:448); stable under audio-rate sweeps (:477). Max Q is about 8.5 (k ≥ 0.118 at RES 0.98); Vital's SVF reaches Q 16 with a cubic taper (digital_svf.cpp:233-236, .h:26-27). **Open**: is Q 8.5 enough? |
| LH ... NN (FREQ) (l.5627) | 28-39: two SVFs, the second at fc·2^((VAR-0.5)·8) (filter.rs:1755-1789) | present (filter_tests.rs:331) |
| LBH/LPH/LNH/BPN (MORPH) (l.5637) | 15, 40-42 | present (filter_tests.rs:364) |
| Cmb/Flg/Phs L, H, HL (LP FREQ, HP FREQ, HL WID) (l.5640-5660) | 43-51: `delay_fx` with a one-pole in the loop (filter.rs:1205, :1218) | present (filter_tests.rs:381); tooth tuning is **open**, see finding 7 |
| Low/Band/High EQ 6/12 (DB +/-) (l.5667) | 52-56: `eq_gain`, 0 = the complementary pass filter, 0.5 = flat, +24 dB at the top (filter.rs:939) | present (filter_tests.rs:422, filter_type_tests.rs:273) |
| Ring Mod / Ring Modx2 (SPREAD) (l.5675) | 86 and 57: input × sine at the cutoff | present; the sum frequencies above Nyquist fold back (no oversampling). **Open**: is that intended? |
| SampHold / SampHold- (l.5682) | 17, 58; RES sets a bit depth from 1 to 64 steps (filter.rs:1434) | present. The RES bit depth is ours: the manual says N/A |
| Combs / Allpasses / Reverb (DAMP) (l.5689) | 59-61 | present (filter_tests.rs:473) |
| French LP (BOEUF) (l.5692) | 62: 2-pole with tanh, two feedback paths (filter.rs:1836) | present; saturates at 1x |
| German LP, "Zero-Delay Feedback" (l.5699) | 63: ZDF ladder with saturated feedback (`LadderModel::Feedback`) | present, 0.5 cent |
| Add Bass (THRU) (l.5701) | 64: lp + THRU·all-pass (filter.rs:1846) | present |
| Formant-I/II/III (FORMNT), CUTOFF morphs vowels (l.5716) | 84, 65, 66: three band-passes over vowel tables (filter.rs:878-898, :1415) | present (filter_tests.rs:520) |
| Bandreject (WIDTH) (l.5725) | 67 | present |
| Dist.Comb 1/2 LP/BP (COMBFRQ) (l.5729) | 68-71: a comb in the SVF's feedback (filter.rs:1457) | present; tanh at 1x |
| Scream LP/BP (SCREAM; DRIVE > 50 % screams) (l.5739) | 85, 72: feedback through a band-pass at SCREAM, starting at half DRIVE (`scream_amount` filter.rs:956) | present (filter_tests.rs:557); tanh at 1x |
| Wsp (MORPH) "buzzes and burbles" (l.5747) | 73: SVF with asymmetric clipping of its states (filter.rs:1869) | present as a sketch, not a circuit model |
| DJ Mixer (l.5750) | 74: LP left of centre, HP right (filter.rs:1877) | present (filter_tests.rs:591) |
| Diffusor (STAGES) (l.5762) | 75: 1-8 SVF all-passes | present |
| MG Ladder, EMS Ladder (SMOOTH) (l.5766, l.5772) | 76, 77: ZDF ladder; SMOOTH slews the cutoff in octaves, τ up to 0.5 s (`smoothed` filter.rs:1187) | present (filter_tests.rs:625) |
| Acid Ladder (SMOOTH), diode ladder (l.5769) | 83: **3-pole** ladder with saturators between the stages | **wrong** model, see finding 2 |
| MG Dirty (PAIN) (l.5775) | 78: ladder with PAIN-driven saturators between the stages, the whole loop at 4x | present; alias test at -80 dB (filter_quality_tests.rs:454) |
| PZ SVF (SMOOTH), "Drawable filters" (l.5779) | 79: fixed SVF | **missing** drawable shape |
| Comb 2 (FRQ2) (l.5782) | 80: two combs in series with tanh | present |
| Exp MM (MIX: LPF/Notch/HPF), Exp BPF (l.5784-5790) | 81, 82: tap mixes of a 4-pole ladder (filter.rs:1356-1363); the same method as sst `OBXD_Xpander` | present (filter_tests.rs:573) |
| (not in the manual) legacy ids 0-27 | the old voicing, kept for old patches; pinned by `LEGACY_FINGERPRINTS` (filter_tests.rs:221, :253) | extra; see finding 1 |

### Tuning and self-oscillation

- **Present:** the ladders with the knee-and-top loop gain (`ladder_k` filter.rs:660), solved for their peaks. This
  is more than both references do. Vital tunes its ladder with one constant (`kResonanceTuning = 1.66`,
  ladder_filter.h:30) and a one-step state prediction instead of a solved loop (ladder_filter.cpp:192-207). sst's
  Huovilainen and RK ladders say they go "out of tune" at high resonance (VintageLadders.h:133) and use 4x
  substeps (:115).
- **Wrong:** legacy MG Low and Acid 18 (finding 1). Model figures at 48 kHz:

  | Type, RES | 100 Hz | 1 kHz | 5 kHz | 10 kHz |
  |---|---|---|---|---|
  | MG Low 24 (legacy), 0.9: peak, cents from fc | -1267 | -1294 | -1368 | -1350 |
  | same, peak height over the pass band | +20.8 dB | +18.0 | +11.8 | +8.3 |
  | Acid 18, 0.9: peak, cents from fc | -579 | -620 | -739 | -734 |

- **Wrong (small):** Acid Ladder oscillates within 4 cents (filter_ladder_tests.rs:153). The comment puts the
  error on its between-stage saturators. The other ladders are within 0.5 cent.

### Saturation and drive

- DRIVE 0 is exactly linear for every type (filter_quality_tests.rs:12, :31). From DRIVE 0.1 the input is
  `tanh(pre·x)` at 4x with a 1/(1 + 0.75·DRIVE) make-up (filter.rs:1066, :2219). The ladders saturate inside the
  loop instead (`ladder_sub` :1255). **Present.**
- Vital scales drive with resonance and divides the output by √drive (ladder_filter.cpp:130-137,
  diode_filter.cpp:105-106). Our make-up is a fixed curve per type. **Open**: does each type need a loudness
  target at full DRIVE? (See the measurable targets below.)

### High-cutoff behaviour

- The cutoff is clamped to [22 Hz, 0.44·sr] after keytrack, modulation and PAN (filter.rs:2105). That is 19.4 kHz
  at 44.1 kHz and 21.1 kHz at 48 kHz, so the top of a 20 kHz knob does nothing at 44.1 kHz. The ladders run at 2x
  and clamp at 0.24 of the doubled rate (:1329). The SVF types are bilinear with a prewarped cutoff at 1x, so their
  magnitude is pinched towards zero at Nyquist. Vital clamps too, and warps its coefficient
  (`computeOnePoleFilterCoefficient`, synth_filter.h:29-33). sst's diode ladder clamps at 0.3·sr (DiodeLadder.h:17).
  **Present** (the manual gives no figure); a target is below.

### Aliasing

- **Present and tested:** the drive stage (alias below -90 dB, filter_quality_tests.rs:41, :84); the ladders at
  -54 to -90 dBc for a 4.1 kHz tone at full drive (filter_ladder_tests.rs:373-405); MG Dirty below -80 dB
  (filter_quality_tests.rs:454).
- **Missing:** a figure for the 1x types in finding 3. SampHold and Ring Mod alias on purpose, or at least the
  manual doesn't say they shouldn't, so they need their own decision.

### Modulation smoothness

- Cutoff and RES are modulated per sample. The coefficient cache misses at 0.1 cent (`CUTOFF_EPS_ST`
  filter.rs:796). Tests: no zipper noise (filter_type_tests.rs:672), no clicks at block rate (:182), the same
  output with 32- and 128-frame blocks (:735), a stable SVF under 11 kHz FM (filter_ladder_tests.rs:477), and a
  click-free 10 ms type change (filter_quality_tests.rs:175, :202). **Present.** Vital ramps RES and drive
  linearly across each block and reads the cutoff per sample (ladder_filter.cpp:67-93), so the method is
  equivalent.
- Delay types slew their length by at most 0.25 samples per sample (`DELAY_SLEW` filter.rs:763), so fast cutoff
  modulation of the combs is rate-limited. The all-pass types crossfade between whole-sample lengths over 48
  samples (`xfade_read` :1157). **Present**, by design.

### CPU and memory

- No measurement exists (no bench under crates/). The relative cost from reading the code:
  - SVF types: one or two SVF ticks.
  - Any non-ladder type with DRIVE > 0 adds four half-bands of 5 all-pass sections each, per channel.
  - Ladders: up and down half-bands, f64 states, one Newton step per sample at 2x, and the input stage at 4x.
  - MG Dirty: the whole loop at 4x.
  - Everything runs stereo, and twice over during a 10 ms type change.
- Memory: see finding 8. The buffer is only needed by the delay types (Combs uses 4 × 1024 regions,
  filter.rs:765).

## Measurable targets for the spec

Each should be a Rust test in `crates/dsp`. They are measured with the harnesses that already exist (`peak_hz`,
`fine_peak`, `crossing_hz`, `alias_dbc`, `mag_db`).

1. **Tuning:** every resonant LP/HP/BP type that isn't legacy peaks within 1 cent of fc at RES 0.9, from 55 Hz to
   12 kHz at 44.1 and 48 kHz. That is today's ladder standard extended to the SVF Normal types (their peak sits at
   fc·√(1-k²/2) by design, so the target is the analog prototype's peak, not fc). Acid Ladder self-oscillates
   within 0.5 cent (it is 4 today).
2. **Self-oscillation:** every ladder in `is_ladder()` sustains a sine within 0.5 cent with its level steady to
   0.1 dB (already the case). The decision is whether SVF Normal types and the MG Low "legacy" ids should reach it.
3. **Response curves:** for each type, the magnitude at RES 0 within 1 dB of its analog prototype up to 0.5·fc,
   for fc ≤ 8 kHz at 44.1 kHz. The asymptotic slope is within 1 dB/oct of the nominal 6/12/18/24 (already tested
   by `shape()`, filter_type_tests.rs:356).
4. **Aliasing:** at full DRIVE and RES 0.5, a 4.1 kHz tone (the `driven_tone` harness) aliases at ≤ -54 dBc on
   every type except SampHold, SampHold-, Ring Mod and Ring Modx2. Today that is proven only for the ladders.
5. **High cutoff:** a knob set to 20 kHz reaches the clamp at 44.1 kHz with no audible step. The step between the
   knob at 19 kHz and at 20 kHz should be at most 0.5 dB at 10 kHz.
6. **Modulation:** keep the zipper, block-size and switch-click tests. Add an audio-rate cutoff FM test (1 kHz,
   ±2 oct) for every type, not only the SVF core: finite output, peak ≤ 4.0 (the soft limit), and the tail dies
   within 1 s.
7. **CPU:** a per-type cost table in ns/sample/voice, from a `cargo run --release --example` in crates/dsp (not a
   timed test, which would be flaky in CI). Budget once #59's "CPU budget per voice" is settled. A suggested first
   cap is 2× the Low 24 SVF cost for SVF types and 8× for ladders at DRIVE 1.
8. **Memory:** filter state per voice ≤ 64 KB. The SVF and ladder types need no delay buffer. Allocate it once per
   voice (no allocation in `process_block`) and share it with the crossfade state.

## Open decisions (for #68 and the filter spec)

1. **Legacy MG Low / Acid 18 ladders.** Three options:
   - (a) Keep ids 0-27 rendering bit-for-bit as now (the fingerprints stay) and drop MG Low (legacy) 0/1/20/21
     and Acid 18 from the menu. Old patches still load and sound the same. sst does the same with
     "LP Legacy Ladder" (`fut_lpmoog`, FilterConfiguration.h:28).
   - (b) Retune them. That changes the `LEGACY_FINGERPRINTS` values and `legacy_ladder_resonance_follows_the_cutoff`,
     which needs the user's approval (CLAUDE.md: no test loosened), and old patches change sound.
   - (c) Map the legacy ids to 87-90 on load and lower the cutoff an octave to keep the corner. That is only
     approximate, because the peak height and the missing self-oscillation differ.

   Recommendation: (a). It changes no test. No factory filter preset uses ids 0, 1, 20 or 21, and only
   "Acid 18 Bite" uses 14 (factory_filter.rs:148).
2. **Acid Ladder model:** keep the 3-pole voicing, or move to a 4-stage coupled diode ladder (the Vital and sst
   method), with a high-pass in the feedback and k up to about 16-17. If it moves, its tests are rewritten against
   the new prototype rather than loosened. The 4-cent tolerance could then go to 0.5 cent.
3. **The 1x nonlinear types:** run the Misc and New nonlinear types at 2x the way the ladders do (more CPU), or
   accept and document their aliasing. Decide whether Ring Mod and SampHold are exempt.
4. **PZ SVF:** build a drawable response (it needs a curve editor; `curve_edit.rs` exists), or relabel it.
5. **Keytrack:** follow the first pitch-tracking oscillator's pitch (manual l.5874), or keep the voice note.
6. **Comb tooth tuning:** subtract the loop filter's phase delay and use a better fractional read (cubic or
   all-pass), or keep it as Vital and sst do.
7. **SVF resonance ceiling:** Q about 8.5 today against Vital's 16. Should the SVF Normal types self-oscillate?
8. **F2 → F1 routing** (manual l.6191), and the FFT and phase display modes.
9. **Filter memory and CPU budget:** this ties into #59 "CPU budget per voice".
