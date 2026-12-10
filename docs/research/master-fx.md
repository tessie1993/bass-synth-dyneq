# Master FX: resonance smoother, glitch, effect step sequencer, and what else to add

Ticket #96 (map #59). Question: which new master effects do we add, and which open methods and code do we
learn from? The user asked for more master FX built from example code found online, a resonance smoother
(a dynamic resonance suppressor), a glitch effect, a sequencer for effects, and a phone UI that is easy to
use. The user later confirmed that the "sequencer" is an **effect step sequencer**: a trance gate plus
per-step filter, pan and volume, synced to tempo. It is not another note sequencer.

Every effect here is named by what it does. No product names appear.

## Sources

- **Ours**: `crates/dsp/src` at origin/main 6db9a4c. `file:line` refers to that tree.
- **Earlier FX research**: `docs/research/fx.md` on branch `research/fx` (#69), cited as `FX:<section>`.
  Also the dynamic EQ note (`research/dynamic-eq`, #71), cited as `DEQ:<section>`.
- **Local references** in `/opt/dsp-refs` (git checkouts at the commit given, and crates at the version
  given). The licence of each one was read from its own LICENSE file or source header.
- **Papers**: cited by author, title and venue. We read the full text of those with a page reference below,
  and only the abstract of the others.
- **Online repositories**: found with a GitHub search and read on their public pages. The licence comes from
  the repository's licence badge or README. No code from them was downloaded.

### Licence rule

The repo has no LICENSE file. So:

- **Adapt** means the code is MIT, BSD, Apache-2.0, ISC, zlib or STK-4.3 (an MIT-style permission). We may
  port it into Rust. We keep the copyright notice in a comment at the top of the file the port lands in, and
  add a line to a NOTICE file. (Apache-2.0 also requires us to state what we changed.)
- **Learn** means the code is GPL, LGPL or AGPL. We read it for the method, write our own Rust from the paper
  or the description, and copy nothing: no code, no constants tables, no structure.

## Summary

1. **Resonance smoother**: build it as a new rack module. It uses an STFT (1024-point, hop 256, Hann window),
   a log-frequency spectral envelope smoothed over a width the user sets, and a per-bin cut equal to
   `AMOUNT x (level - envelope)` above zero, capped and smoothed with attack and release. This is the
   procedure published by Grachten, Deruty and Tanguy (ISMIR 2019). On a bass it must not eat the harmonics,
   so it has a **harmonic-safe** mode. That mode compares each peak with its neighbouring peaks, a method one
   open plugin uses, and we know the played pitch. Latency is 1024 samples (21.3 ms at 48 kHz). CPU is about
   25 MFLOP/s for stereo. Every example implementation we found is AGPL or GPL (learn only). The
   STFT building blocks are MIT and Apache, and we already have an FFT plan (`fx/convolve/fft.rs`).
2. **Glitch**: a new zero-latency rack module. It records into a ring buffer and plays one action per grid
   step, chosen from a 16-step pattern or from performance pads: repeat (stutter), reverse, tape stop, gate
   or crush. It reads the song clock we already have. The method is the phrase / block / repeat model of
   automatic breakbeat cutting (Collins 2001). There is an MIT stutter in Rust (in `/opt/dsp-refs/crates`) to
   adapt. The tape-stop plugins we found are GPL (learn only).
3. **Effect step sequencer**: a new zero-latency rack module ("STEP FX"). It has 16 steps (up to 32), four
   lanes in lockstep (gate, volume, filter cutoff and pan), smoothed edges, swing, and one filter.
   **Reuse our tempo code**: `song_beats`, `sync::SYNC_BEATS` and the swing of `synced_phase`. **Do not
   reuse the note sequencer** (arp, clip and slot banks): it is built around notes and voices. Steps are
   plain params, so patches, undo, presets and the matrix work for free. Also expose the four lanes as
   matrix sources, so a step pattern can drive any knob. The only open example (a gate plugin) is GPL, so
   learn only.
4. **Other master FX, ranked**:
   1. a harmonic enhancer: virtual bass for phone speakers plus a high-band exciter;
   2. a transient shaper;
   3. a ceiling clipper;
   4. tape / lo-fi;
   5. a multiband stereo imager.

   The rack already has a multiband compressor, a gate is already proposed in `FX:DAW-era DSP`, and shimmer
   is costly and of little use on a bass, so none of these three is in the list.
5. **Rack cost**: the rack is full. `FX_MODULES` is 14 and the per-module bypass, level and bus arrays hold
   16 (`fx.rs:66, 93`), so two modules fit without renumbering. The order and split ids for modules 14 and
   up do not exist yet (`fx_rack.rs:36-50`). The `FX2` block 2000-2199 has only ids 2189-2199 left
   (`fx.rs:92`). Three new modules therefore need a new param block, a bigger slot table and a patch
   revision step. See "Fitting the rack".

## 1. Resonance smoother

### Method

1. **Analysis and resynthesis**: a weighted overlap-add STFT (Allen and Rabiner, "A unified approach to
   short-time Fourier analysis and synthesis", Proc. IEEE 65(11), 1977). Use a periodic Hann window at
   75 % overlap. With the same window for analysis and synthesis, scaled so the squared windows sum to 1,
   an unmodified frame comes back exactly.
2. **Detection**, from Grachten, Deruty and Tanguy, "Auto-adaptive Resonance Equalization using Dilated
   Residual Networks", ISMIR 2019, pp. 405-411 (arXiv:1807.08636, section 2):
   - Weight the power spectrum by an equal-loudness contour (80 phon) and map it onto 400 log-spaced bands.
   - Smooth it to get the envelope.
   - The resonances are the per-band difference `level - envelope`, with values below zero set to zero.
   - Multiply the negated resonances by a user **attenuation factor**, convert them back to linear and
     interpolate them onto the DFT bins.
   - This gives a scale per bin, between 0 and 1 where a band resonates and exactly 1 elsewhere. Multiply the
     spectrum by it, then run the inverse DFT.

   The neural network in that paper only chooses the factor. We leave the factor to the user.
3. **Time behaviour**: give each band an attack/release follower on its cut. Two open plugins do this. The
   follower stops the "musical noise" that independent per-bin gains cause. Cappé ("Elimination of the
   musical noise phenomenon with the Ephraim and Malah noise suppressor", IEEE Trans. Speech Audio Proc.
   2(2), 1994) shows that smoothing the gain over time is what removes it.
4. **Bass guard**: on a synth bass, the harmonics are the sound. With a smoothing window narrower than the
   harmonic spacing, every low harmonic sticks out of the envelope and gets cut. `DEQ:Summary` item 2 found
   exactly this in our offline "Remove resonances" (`dynamic_eq/auto_eq.rs:390`): it notches a clean saw's
   own harmonics. Two guards:
   - A **LOW** limit, default 300 Hz, below which nothing is cut.
   - A **harmonic-safe** mode, on by default. It builds the envelope through the harmonic peaks (each peak is
     compared with its neighbouring peaks, as the AGPL plugin below does in its SOLO mode), anchored on the
     played pitch we already know (`last_pitch_hz`, `DEQ:Summary`). A harmonic that sits on that envelope
     is left alone. A harmonic that rises above its neighbours, such as a filter resonance on the 7th, is cut.

### Example code

| Code | What it shows | Licence | Use |
|---|---|---|---|
| github.com/pritezza/PRIResonanceSuppressor | STFT with Hann at 75 % overlap, sizes 1024/2048/4096. Each bin is compared with the mean level of the bands either side within ±WIDTH/2, and cut by the excess over THRESHOLD, up to DEPTH, then smoothed in frequency and time. SOLO mode compares peaks with neighbouring peaks. Empty bins are left out. Latency equals the FFT size. | AGPL-3.0 | learn |
| github.com/Thiagohgl/DyERS-dynamic-resonance-suppressor | WOLA. Finds prominent peaks and puts a Gaussian-shaped "notch" gain on each, magnitude only. Controls: sharpness (Q), sensitivity, depth, speed (one knob for attack and release), makeup, delta listen. | AGPL-3.0 | learn |
| github.com/yusufkomecoglu/Smoothie | a script-language version of the same idea | GPL-3.0 | learn |
| `/opt/dsp-refs/git/nih-plug` de42101, `plugins/spectral_compressor` | an STFT compressor bank with one compressor per bin and thresholds along a curve. Defaults: 2048 window, 16x overlap. | GPL-3.0-or-later (the framework itself is ISC) | learn |
| `/opt/dsp-refs/git/sonore-sdk` 530e366, `sdk/include/sonore/stft.h` | `Stft<Size, Overlap>`: periodic Hann, normalised overlap-add, latency exactly `Size`, 1024/4 as the general-purpose default | Apache-2.0 | adapt (STFT frame only) |
| `/opt/dsp-refs/git/signalsmith-dsp` ca390d2, `spectral.h` | STFT with perfect-reconstruction windows | MIT | adapt |
| `/opt/dsp-refs/crates/cute-dsp` 0.0.41, `src/stft.rs` | self-normalising STFT in Rust | MIT | adapt |
| ours, `crates/dsp/src/fx/convolve/fft.rs` | radix-2 FFT plan with precomputed twiddles, no trigonometry on the audio thread | ours | reuse |

We found no permissive (MIT/BSD) resonance suppressor. One MIT-licensed repository from the search gives no
method or source on its page, so it offers nothing to learn from.

### Controls for the phone (6)

| Control | Range | Default | Notes |
|---|---|---|---|
| AMOUNT | 0-100 % | 50 % | the attenuation factor of Grachten et al. The cut is `AMOUNT x excess`, capped at 18 dB |
| SHARP | 1/12-1 oct | 1/3 oct | width of the envelope smoothing. A narrow width catches only narrow peaks |
| LOW | 20 Hz-2 kHz | 300 Hz | no cut below this. The bass guard |
| HIGH | 2-20 kHz | 16 kHz | no cut above this |
| SPEED | 0-100 % | 50 % | maps to attack 1-20 ms and release 20-400 ms together (as the second plugin in the table does). Default about 5 ms / 80 ms |
| MIX | 0-100 % | 100 % | `dry_wet` (`fx/mix.rs`). The dry signal is delayed by the latency |

Further settings, hidden behind a "more" fold:

- HARMONIC SAFE (on)
- RESOLUTION (512 / 1024 / 2048, default 1024; it changes latency, so it is not a matrix destination)
- DELTA (listen to what is removed)
- STEREO (linked / M-S)

The phone panel draws the spectrum with the cut curve over it. Two drag handles set LOW and HIGH, the
gesture the first two plugins in the table use. Rust returns the curve points.

### CPU and latency

- **Latency**: `N` samples. At N = 1024 that is 21.3 ms at 48 kHz (the Apache STFT's `latencySamples`,
  and the first plugin's README). N = 512 gives 10.7 ms with 94 Hz bins, which is still fine above the
  300 Hz LOW.
- **CPU, estimated**:
  - A 1024-point complex radix-2 FFT is 5120 butterflies, about 50 kflop.
  - Stereo runs as one complex FFT, with L in the real part and R in the imaginary part, split by symmetry.
    Each frame is one forward and one inverse FFT (about 100 kflop) plus about 25 kflop of envelope, gain and
    follower work over 513 bins.
  - At hop 256 and 48 kHz there are 187.5 frames/s, so about **24 MFLOP/s**. That is a few percent of one
    phone core.

  Nobody has measured this yet. Target 3 below pins it.
- **Rack**: the latency must join `latent_slot` (`fx.rs:168`) and `module_latency_cap` (`fx.rs:177`).
  Today the cap is the limiter look-ahead (254 samples at 48 kHz). It would grow to 1024, and every
  `LatComp` buffer with it (`LATENT_MODULES_PER_BUS` = 10, `fx.rs:154`). Alignment then delays **the whole
  synth** by 21 ms whenever the module is on. That is noticeable when playing live.
- **Open decision**: also offer a zero-latency "LIVE" mode. The STFT would only *analyse* a mono sum, and the
  audio would pass through up to 8 dynamic bell cuts placed on the largest residual peaks. Those are the
  dynamic EQ's own filters (`dynamic_eq/filters.rs`). It is cheaper on audio (16 biquads) and has no latency,
  but its resolution is coarser.

### Fit to the rack and the matrix

- It is a new module kind with the usual on switch, bypass, level, bus and splitter.
- AMOUNT, SHARP, LOW, HIGH, SPEED and MIX are continuous. They go into `fx_mod_spec`: AMOUNT, SPEED and MIX
  linear, and LOW, HIGH and SHARP log.
- RESOLUTION and STEREO are selectors, so they are not destinations.
- It is copyable, but each copy owns its STFT state, about 60 KB of buffers at N = 2048 stereo.
- The telemetry (the cut per band for the display) goes out through the existing telemetry path
  (`telemetry.rs`), the same way the dynamic EQ meters do.

### Test targets

1. **Null**: with AMOUNT at 0, the output equals the input delayed by exactly `N` samples, within -100 dBFS,
   over 10 s of noise. That proves WOLA reconstruction and the reported latency.
2. **Cuts a resonance**: pink noise at -20 dBFS plus a 2 kHz sine 12 dB above the noise's 1/3-octave band
   level, AMOUNT 100 %, SHARP 1/3 oct. After 200 ms, the 2 kHz component drops by 9-12 dB. Bands outside
   2 kHz ±1/2 octave change by less than 0.5 dB.
3. **Leaves a bass alone**: a band-limited saw at 55 Hz and at 110 Hz, HARMONIC SAFE on, AMOUNT 100 %.
   Every harmonic up to 5 kHz changes by less than 1 dB. With a 12 dB resonant bump added on the 7th
   harmonic, that harmonic drops by at least 6 dB.
4. **LOW guard**: everything below LOW stays within 0.1 dB at any setting.
5. **No musical noise**: white noise at AMOUNT 50 %, SPEED default. Over 1 s, the per-bin gain has a
   frame-to-frame standard deviation under 1 dB.
6. **CPU** (a measurement, not a CI test): time 10 s of stereo through the module in a release build and
   in the wasm build. Record ns/sample next to the distortion module's ns/sample. Budget: at most 3x the
   distortion's cost at N = 1024.

## 2. Glitch

### Method

- **Model**: Collins, "Further Automatic Breakbeat Cutting Methods", Generative Art 2001, section 2. A
  **phrase** (some bars) is made of **blocks**. Each block replays audio from one offset as one or more
  **repeats**. A fast run of repeats is a roll or stutter, and "when the repeat rate is fast enough, what
  is effectively wavetable playback" results.
- **Live input only allows past audio**: for a stream "where no 'future' audio is accessible", "repeats are
  still permissible ways of cutting up since they work on past audio. Any past signal component in a stream
  could also be made accessible to offset cutting as long as it is stored." So on a live stream every action
  reads audio that has already been recorded. That keeps the module at **zero latency**.
- **Actions**, each one grid step long:
  - **Repeat**: at the step's start, freeze the last `len` samples (`len` = the step / 1, 2, 4 or 8) and loop
    them until the step ends.
  - **Reverse**: play the previous step backwards. It is already in the ring buffer.
  - **Tape stop**: the read head rate falls from 1 to 0 over the step, along a curve. Pitch and speed fall
    together. The fractional read uses cubic Hermite interpolation (Niemitalo, "Polynomial Interpolators
    for High-Quality Resampling of Oversampled Audio", 2001). The rack's delay already interpolates
    (`fx/delay_line.rs`). **Tape start** is the inverse ramp.
  - **Gate**: mute the step, or its second half.
  - **Crush**: bit and sample-rate reduction for the step. We already have these as distortion types
    (`fx.rs:1855, 1868`). Reuse the functions, not the module.
- **No clicks**: every switch between the dry signal and an action, and every loop seam of a repeat,
  crossfades over SMOOTH ms (equal-power). The GPL buffer-repeat plugin in the table crossfades its loop
  seam the same way (`buffer.rs`, `prepare_playback(frequency, crossfade_ms)`).
- **Variation**: CHANCE fills empty steps at random from the pattern's action weights. The engine RNG
  (`math::Rng`) is seeded per bar, so a pattern replays the same way while the seed holds. This is a simple
  form of Collins's weighted choices.

### Example code

| Code | What it shows | Licence | Use |
|---|---|---|---|
| `/opt/dsp-refs/crates/infinitedsp-core` 1.2.0, `src/effects/time/stutter.rs` | ring buffer, rising-edge trigger, repeat length and count, read position, mix | MIT | adapt (the repeat core; add the crossfades and the beat grid) |
| `/opt/dsp-refs/git/nih-plug` de42101, `plugins/buffr_glitch/src/buffer.rs` | record, then loop with a crossfaded seam | GPL-3.0-or-later | learn |
| github.com/calgoheen/cStop | tape stop and start with crossfade, fade-out and fade-in times, auto-bypass after the motion | GPL-3.0 (an older press note said MIT; the repository says GPL-3.0) | learn |
| github.com/illdynamics/ultraglitch-bitfucker | glitch multi-effect | AGPL-3.0 | learn |
| `/opt/dsp-refs/git/sonore-sdk` 530e366, `lofi.h` (`BitCrusher`, `Decimator`) | fractional bit depth, sample-and-hold to any rate | Apache-2.0 | adapt if ours falls short. Ours already exists |
| `/opt/dsp-refs/git/daisysp` 2c72eaf, `Source/Effects/decimator.cpp`, `sampleratereducer.cpp` | crush and rate reduction | MIT | adapt (alternative) |

### Controls for the phone (6), plus a pad grid

| Control | Range | Default | Notes |
|---|---|---|---|
| GRID | 1/8, 1/16, 1/32, plus triplets (indices into `sync::SYNC_BEATS`) | 1/16 | step length |
| REPEAT | step / 1, 2, 4, 8 | / 2 | stutter slice inside a repeat step |
| TAPE | 25-100 % of the step, and a curve | 100 %, exponential | tape stop length |
| CHANCE | 0-100 % | 0 % | random actions on empty steps |
| SMOOTH | 0.5-10 ms | 2 ms | crossfade on every switch |
| MIX | 0-100 % | 100 % | |

- **PATTERN view**: a row of 16 steps. On a 412 px wide phone that is two rows of 8, at 44 px or more per
  pad, which meets the 24 px minimum of WCAG 2.2 SC 2.5.8 and the 44 px of SC 2.5.5. Tap a step to cycle
  off, repeat, reverse, tape, gate and crush. Each action has a colour and an icon, both returned by Rust.
- **PLAY view**: six big pads, one per action. Holding a pad plays its action from the next grid line until
  release. This is the most phone-friendly way to glitch live.

### CPU and latency

- **Latency**: 0.
- **CPU**: one or two interpolated reads and a crossfade per sample, cheaper than the chorus.
- **Memory**: the ring buffer holds the longest step at the slowest tempo. One bar at 40 bpm (`sync::beat_ms`
  clamps to 40-240, `fx/sync.rs`) is 6 s, so 6 s x 48 kHz x 2 ch x 4 B is about 2.3 MB. A 1/4-note cap for
  REPEAT and REVERSE would cut that to 0.6 MB. **Open:** what is the longest slice.

### Fit to the rack and the matrix

- It reads `self.sc.beats` like the synced chorus (`fx.rs:2172`). `song_beats` always advances
  (`lib.rs:2591`), restarts at 0 when the pattern starts (`lib.rs:2061-2066`), and follows the host position
  (`lib.rs:2054-2059`). The grid therefore follows play and stays musical when stopped.
- Matrix destinations: MIX, CHANCE, REPEAT (stepped) and SMOOTH. A **matrix-driven "pad"** param, one value
  per action (0 = off, above 0.5 = held), lets a macro or the arp's lanes (`arp.rs:157-170`, macro targets)
  play the glitch from a clip.
- Pattern steps are plain params (16 ids), so they live in patches, undo and module presets.

### Test targets

1. **Bypass equals dry**: MIX 0, or every step off, gives output equal to the input bit for bit.
2. **Repeat**: input is a ramp `x[n] = n`, at 120 bpm with GRID 1/16 (6000 samples at 48 kHz) and REPEAT /2.
   Inside a repeat step the output is periodic with a period of 3000 samples ±1, and equals the 3000 input
   samples before the step's start (away from the SMOOTH seams).
3. **Reverse**: output sample `k` of a reverse step equals input `start - 1 - k`, away from the seams.
4. **Tape stop**: a 1 kHz sine. The instantaneous frequency falls monotonically and is below 50 Hz in the
   last 5 % of the step.
5. **No clicks**: a 100 Hz sine through a random pattern for 8 bars. The output's energy above 8 kHz stays
   below -60 dB relative to the signal.
6. **Determinism**: the same seed and pattern give the same output twice.

## 3. Effect step sequencer (trance gate, per-step filter, pan and volume)

### What exists already, and why it is not enough

- **LFO in Custom mode**: a 16-step drawn table per LFO (`modulation.rs:136`, `:397`), synced, with steps
  (`steps` 2-32). Routed through the matrix it can gate a level, sweep a cutoff or pan. A trance gate with
  per-step filter and pan would take three LFOs and three matrix rows, kept in step by hand. That is not
  usable on a phone.
- **Sidechain LOOP mode**: a ducking curve per cycle of 1/16 to 1 bar (`sidechain.rs:37`, `:48`), with 4
  shapes. It is one repeating curve, not a pattern of steps.
- **Arp automation lanes**: 3 lanes, one value per 16th (`arp.rs:157-170`). They are tied to the arp's
  pattern and notes, so they only run while the arp plays.

### Should it reuse our sequencer and tempo code?

- **Tempo: yes.**
  - The clock is `song_beats` (`lib.rs:2591`, passed to FX at `lib.rs:3576`).
  - Divisions come from `sync::SYNC_BEATS` (`fx/sync.rs`). Default 1/16, index 5.
  - Swing comes from `synced_phase` (`fx.rs:184`), the same 3:1 limit the chorus uses.
  - Reusing these means the gate, the glitch, the delay and the LFOs share one grid and one swing law.
- **Note sequencer: no.**
  - The arp, clip, `seqbank` and `seq_rack` are built around notes, voices, trigger slots and slot banks
    (`seq_rack.rs:1-25`, `seqbank.rs:1-30`). An effect pattern has none of these.
  - Steps as plain params get patch storage, undo, module presets and matrix depth for free.
  - The factory patterns go in `factory_fx.rs` like the other module presets.

### Method

- **Step position**: `phase = synced_phase(beats, RATE, SWING)` gives the position in the current pair of
  steps. The step index is `floor(beats / step_beats) mod STEPS`, with swing applied the same way.
- **Gate**: the gain target is 1 or 0 per step, with an optional per-step LENGTH (25/50/75/100 %). A
  one-pole ramp with ATTACK (rising) and RELEASE (falling) times smooths the gain, so a closed step never
  clicks. This is the follower of Giannoulis, Massberg and Reiss, "Digital Dynamic Range Compressor
  Design — A Tutorial and Analysis", JAES 60(6), 2012, section on the attack/release detector, applied to a
  control signal. One open gate plugin (below) also exposes "attack and release smooth" as its only
  anti-click control.
- **Volume**: a per-step level, 0-100 %, on the same smoothed gain.
- **Pan**: a per-step position with an equal-power law (`L = cos(θ)`, `R = sin(θ)`, `θ = (pan + 1)·π/4`),
  smoothed by the same ramp.
- **Filter**: one stereo filter, using our `StereoSynthFilter` (the FX filter module already runs it,
  `fx.rs:10`). Its cutoff per step sits inside a RANGE, from a low to a high Hz on a log scale. The cutoff
  glides with the ramp, and RES is shared.
- **Order**: filter, then gate × volume, then pan. Every lane has its own on switch and a DEPTH, so a pattern
  can be "gate only" or "filter only".

### Example code

| Code | What it shows | Licence | Use |
|---|---|---|---|
| github.com/tiagolr/gate12 | a gate and volume envelope plugin: patterns edited as points (hold, curve, s-curve), 12 patterns picked by MIDI notes, tempo sync or Hz, audio and MIDI retrigger, attack and release smoothing | GPL-3.0 | learn (UI ideas: pattern switching, randomise, rotate) |
| `/opt/dsp-refs/git/daisysp` 2c72eaf, `Source/Effects/tremolo.cpp` | an amplitude modulator with depth | MIT | adapt (trivial) |
| `/opt/dsp-refs/crates/heron-sound` 1.0.0, `src/clock.rs`, `src/trigger.rs` | clock and trigger utilities in Rust | MIT OR Apache-2.0 | adapt if useful. Our clock already exists |
| ours: `fx.rs:184` `synced_phase`, `fx/sync.rs`, `filter.rs` `StereoSynthFilter`, `sidechain.rs:151` `duck_curve` | swing, divisions, filter, gate curve shapes | ours | reuse |

We found no permissive open trance gate with per-step filter and pan. Its DSP is small enough that we write
our own from the method above.

### Controls for the phone (6), plus the step grid

| Control | Range | Default | Notes |
|---|---|---|---|
| RATE | `SYNC_BEATS` divisions | 1/16 | |
| STEPS | 1-32 | 16 | |
| SWING | 0-100 % | 0 % | `synced_phase` law |
| SMOOTH | 1-50 ms | 3 ms attack, 15 ms release (one knob for both, release = 5x attack) | anti-click |
| FILTER | type (LP / BP / HP), RES 0-1, RANGE low-high Hz | LP, 0.3, 200 Hz-8 kHz | cutoff per step within RANGE |
| MIX | 0-100 % | 100 % | |

- **Step grid**: a lane switch (GATE / VOL / CUT / PAN) above one row of 16 steps, two rows of 8 on a phone,
  each at least 44 px.
- **GATE lane**: tap a step to toggle it. Hold and swipe sets its length.
- **VOL, CUT and PAN lanes**: drag vertically across the steps to draw values, the gesture the LFO graph
  editor already uses (`lfo_edit.rs`).
- **Buttons**: RANDOM, SHIFT ◀ ▶ (rotate) and CLEAR.
- Rust returns everything shown and does every edit: lane values, the selected lane, labels, and what a drag
  sets. This follows CLAUDE.md, as `lfo_edit.rs` already does for the LFO graph.

### CPU and latency

- **Latency**: 0.
- **CPU**: one stereo filter (like the FX filter module), two smoothed gains and a pan per sample. Cheap.

### Fit to the rack and the matrix

- It is a new module kind.
- **Params**: 32 steps × 4 lanes = 128 step params, plus about 12 settings. The `FX2` block cannot hold them
  (11 free), so they need a new block.
- Destinations: SWING, SMOOTH, RES, the RANGE ends, MIX and each lane's DEPTH. RATE is stepped, as the synced
  divisions are today.
- **New matrix sources**: STEP GATE, STEP VOL, STEP CUT and STEP PAN, the current smoothed value of each lane.
  Then a step pattern can also drive an oscillator's wavetable position or the glitch. This appends 4
  sources after the 72 in `modulation.rs:1609`. It needs a matrix revision step if any stored source index
  would move. Appending moves none.

### Test targets

1. **Gate timing**: DC input 1.0 at 120 bpm, RATE 1/16, pattern `1,0,1,0,...`, SMOOTH at its minimum. At each
   step's middle the gain is within 1e-3 of 1 or 0. Rising edges reach 90 % within ATTACK ±10 %.
2. **Swing**: with SWING 100 %, the even steps start at 3/4 of the pair, matching `synced_phase` (an exact
   ratio test like the chorus's).
3. **No clicks**: a 100 Hz sine through `1,0,1,0`. The largest sample-to-sample jump is at most twice the
   dry sine's largest jump.
4. **Pan law**: pink noise with PAN stepping −1, 0, +1. `L² + R²` stays within 0.1 dB of the input power at
   every step.
5. **Filter steps**: a sine sweep with CUT steps at 0 % and 100 % of RANGE. The measured −3 dB point lies
   within 5 % of the RANGE low and high.
6. **Matrix source**: a matrix row from STEP VOL to the FX filter cutoff moves the cutoff on every step, and
   matches the lane value to 1e-6.

## 4. Other master FX, ranked

| # | Effect | Why for us | Method (primary) | Example code | Licence | Use |
|---|---|---|---|---|---|---|
| 1 | **Harmonic enhancer**: LOW (virtual bass) plus HIGH (exciter) | A bass synth played on a phone speaker loses everything below about 150 Hz. Harmonics of the sub make the ear hear the missing fundamental. The high band adds air. | Low: Larsen and Aarts, "Reproducing low-pitched signals through small loudspeakers", JAES 50(3), 2002, and their book "Audio Bandwidth Extension" (Wiley 2004). Low-pass the sub, a nonlinear device makes harmonics 2-5, band-pass them, add them back, and optionally high-pass the original sub. High: Shekar and Smith, "Modeling the harmonic exciter", AES e-brief 2013. High-pass, compress, a harmonic generator, mix. | `/opt/dsp-refs/git/faustlibraries` 0bd1c79, `demos.lib:2373` (`dm.exciter`) | STK-4.3 (MIT-style) | adapt (high band). Low band: write from the paper |
| 2 | **Transient shaper** | Punch or softness on plucks and basses without a threshold. Cheap, and zero latency. | Two followers that differ only in attack disagree while a hit arrives. Two that differ only in release disagree while it decays. Each difference, in dB, is applied as gain. The followers are those of Giannoulis et al. 2012. | `/opt/dsp-refs/git/sonore-sdk` 530e366, `sdk/include/sonore/dynamics.h:208-290` (`TransientShaper`: slow attack 15 ms, shared release 100 ms, sustain releases 30/300 ms, ±24 dB cap) | Apache-2.0 | adapt |
| 3 | **Ceiling clipper** | A master loudness and safety stage, transparent below its knee, unlike the distortion module, which colours everything. | Clipping with oversampling and first-order antiderivative anti-aliasing: Parker, Zavalishin and Le Bivic, "Reducing the aliasing of nonlinear waveshaping using continuous-time convolution", DAFx-16 (`/opt/dsp-refs/books/20-DAFx-16_paper_41-PN.pdf`). Our distortion already has 4x oversampling and ADAA (`fx/oversample.rs`, `FX:Distortion`). | `/opt/dsp-refs/crates/halfband` 0.3.0, `examples/clipper_iir.rs` (4x IIR half-band clipper). `/opt/dsp-refs/git/airwindows` b2b3533b, `plugins/LinuxVST/src/ClipOnly2`. `/opt/dsp-refs/git/sonore-sdk/sdk/include/sonore/clipper.h` (`OversampledDiodeClipper`). | MIT, MIT, Apache-2.0 | adapt |
| 4 | **Tape / lo-fi** | Character: saturation with memory, high-frequency loss, wow and flutter, optional noise and crush | Jiles-Atherton hysteresis, solved in real time: Chowdhury, "Real-time physical modelling for analog tape machines", DAFx-19. Wow and flutter is a modulated delay read. | `/opt/dsp-refs/git/sonore-sdk/sdk/include/sonore/tape.h` (`TapeSaturator`, `JilesAtherton`). `/opt/dsp-refs/git/airwindows/plugins/LinuxVST/src/ToTape6`, `.../Flutter2`. | Apache-2.0, MIT | adapt. The GPLv3 DSP modules in `/opt/dsp-refs/git/chowdsp-utils` e97b826 (`modules/dsp/*`) are learn only |
| 5 | **Multiband stereo imager** | Our Utility has one WIDTH and a mono-bass with only a 6 dB/oct side high-pass (`FX:Equalizer, Filter, Utility`). Per-band width keeps the lows mono and opens up the highs. | Linkwitz-Riley 4th-order crossovers that sum flat (Linkwitz, "Active crossover networks for noncoincident drivers", JAES 24(1), 1976). Mid/side gain per band. | `/opt/dsp-refs/git/sonore-sdk/sdk/include/sonore/crossover.h`, `multiband.h` | Apache-2.0 | adapt (the crossover) |

Not in the top five:

- **Multiband compressor**: we have one (the 3-band multiband module). Improve it instead (`FX:Compressor`).
- **Gate / expander**: already recommended in `FX:DAW-era DSP worth porting`.
- **Shimmer**: a pitch shifter in a reverb's feedback loop. It costs about as much as the STFT above, and
  octave-up tails are of little use on a bass.

### Controls (phone) and test targets

| Effect | Main controls (defaults) | CPU, latency | Test target |
|---|---|---|---|
| Harmonic enhancer | LOW FREQ 40-200 Hz (120); LOW AMOUNT 0-100 % (40 %); HIGH FREQ 1-12 kHz (4 kHz); HIGH AMOUNT 0-100 % (20 %); SUB CUT on/off (off); MIX (100 %) | 2 crossovers, 2 band-passes, 2 shapers. Low. Latency 0 | A 50 Hz sine gives 100 and 150 Hz components within ±3 dB of the set level. With SUB CUT on, 50 Hz drops by at least 12 dB. Nothing the low band generates above 1 kHz exceeds −60 dB. With both amounts at 0, the output equals the input (null under −100 dB). |
| Transient shaper | ATTACK −100..+100 % (0); SUSTAIN −100..+100 % (0); SPEED (the slow attack, 5-50 ms, 15 ms); OUTPUT ±12 dB (0); MIX (100 %) | 4 followers. Very low. Latency 0 | Gated noise bursts with a 1 ms rise. ATTACK +100 % raises the first 10 ms by at least 6 dB and leaves the level 50 ms in within 1 dB. At 0/0 the output is bit-identical to the input. |
| Ceiling clipper | DRIVE 0-24 dB (0); CEILING −12..0 dB (−0.3); KNEE hard..soft (soft); OVERSAMPLE off/2x/4x (4x); MIX (100 %) | 4x oversampling as in the distortion. Latency `oversample::LATENCY` = 28 samples (`fx/oversample.rs:5`) | A 1 kHz sine with +12 dB DRIVE: the sample peak is at most CEILING, and the 4x true peak at most CEILING + 0.5 dB. A 5 kHz sine with +12 dB DRIVE: the largest alias below 16 kHz is under −70 dB. Below the knee the gain is unity within 0.05 dB. |
| Tape / lo-fi | DRIVE 0-24 dB (6); TONE (HF loss) (50 %); WOW / FLUTTER 0-100 % (15 %); NOISE 0-100 % (0); CRUSH 0-100 % (0); MIX (100 %) | Hysteresis at 2x plus a delay read. Medium, near the distortion's. Latency: the 2x resampler | A 1 kHz sine at WOW 100 %: the peak pitch deviation is within ±10 % of the documented cents. At DRIVE 0, TONE 0, WOW 0, NOISE 0 and CRUSH 0, it nulls against the input under −80 dB. |
| Multiband imager | LOW/MID and MID/HIGH crossovers (150 Hz, 2.5 kHz); LOW, MID and HIGH WIDTH 0-200 % (0 / 100 / 120 %); MIX (100 %) | 2 LR4 crossovers per channel, M/S. Low. Latency 0 | With all widths at 100 % the output nulls with the input to −90 dB, within the allpass phase of LR4 (compare against an all-pass reference). LOW WIDTH 0 % leaves the side at least 40 dB down one octave below the low crossover. |

## Fitting the rack

- **Module slots**:
  - `FX_MODULES` = 14, and the bypass, level and bus arrays are sized `FX_SLOTS` = 16 (`fx.rs:66, 93`), so
    modules 14 and 15 fit those arrays.
  - Order and split ids exist only up to module 13. `fx_order_id` and `fx_split_id` map module 11 and up to
    2048-2050 and 2055-2057 (`fx_rack.rs:36-50`).
  - The three new modules from sections 1-3, plus any from section 4, need `FX_SLOTS` raised and new
    order, split, bypass, level and bus ids. They also need a stored-FX revision step (`X2_FX_REV`,
    `fx.rs:143`) so older patches load with the new modules off.
  - `DEFAULT_FX_ORDER` keeps new modules at the end, as was done for the convolver (`fx.rs:86-89`).
- **Param ids**:
  - The `FX2` table, 2000-2199, has 11 free ids (2189-2199).
  - Put the new modules in a fresh block, for example `X3`, and add it to `FX_PARAM_RANGES`
    (`fx_rack.rs:34`), `FX_MODULE_PARAMS` (`fx_rack.rs:10`), `fx_mod_spec` (`fx.rs:381`),
    `SMOOTHED_KNOBS` (`fx.rs:297`) and `param_meta`.
  - The parameter audits walk ids `0..6000` (`lib.rs:7190`, `lib.rs:7275`). Pick a free block below 6000, or
    widen those loops in the same change.
- **Latency**: only the resonance smoother adds real latency (`N`). The clipper's 28 samples and the tape's
  resampler join `latent_slot` the same way the distortion does. The alignment tests
  (`direct_and_pre_main_buses_line_up_with_main` and its neighbours, `FX:Routing and latency`) must gain a
  case for each latent new module.
- **Copies**: all of them are copyable. The glitch's ring buffer (up to about 2.3 MB) and the smoother's STFT
  state are allocated once per copy, outside the audio thread, as the slot rack already does
  (`fx/slots.rs`).
- **Shell**: CLAUDE.md applies.
  - Each module's control list, labels, ranges, visibility and step-grid drawing come from Rust exports, the
    move `FX:Shell boundary` already asks for.
  - No new control table goes into `ui-fx.js`, and the shell-logic baseline does not grow.

## Build order (recommendation)

1. **Effect step sequencer**: highest value on a phone, smallest DSP, reuses the clock, filter and swing.
   Ship it with the 4 matrix sources.
2. **Glitch**: zero latency, small DSP, a big performance feature with the PLAY pads.
3. **Transient shaper** and the **harmonic enhancer**: cheap, adaptable Apache and STK code. The enhancer's
   virtual bass directly helps phone speakers.
4. **Resonance smoother**: the most work and the only real latency. Decide the LIVE mode question first.
5. **Ceiling clipper**, **tape / lo-fi**, **multiband imager**.

## Open decisions

1. Resonance smoother: accept 21 ms of whole-synth latency while it is on, or build the zero-latency LIVE
   mode (STFT analysis driving up to 8 dynamic bell cuts) first or as well?
2. Glitch: the longest REPEAT/REVERSE slice (one bar, about 2.3 MB per copy, or a 1/4 note, about 0.6 MB).
3. Step sequencer: 16 or 32 steps as the maximum (32 × 4 lanes = 128 params)?
4. One new param block for all new modules, and where below 6000 it goes.
5. Equal-power or linear MIX for the new modules (see `FX:Dry/wet law`). They should follow whatever is
   decided there.
