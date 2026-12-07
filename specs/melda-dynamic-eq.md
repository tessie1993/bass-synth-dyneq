# MAutoDynamicEq parity audit (branch `audit-fixes`, 2026-12-07)

Read-only audit of the Dynamic EQ against MeldaProduction MAutoDynamicEq.
**Limitation:** meldaproduction.com is unreachable here and Context7 has no Melda
documentation, so no manual was read. Melda behaviour comes from prior knowledge and is
tagged **[K]** known / **[U]** uncertain. "Ours" claims cite this repo at the audited checkout.

**Verdict:** the DSP core is strong (7 bands, 14 filter types, per-band dynamics, M/S,
4 modulators, auto-EQ, FFT analyzer). The sidechain is the weakest area: it is a source
selector plus listen, with no key shaping, no working external input and no global key.

## 1. Inventory

Status: implemented / partial / divergent / missing. Impact is user-visible.

| Feature | Ours | Evidence | Melda | Conf | Status / impact |
|---|---|---|---|---|---|
| Band count | 7 | `dynamic_eq/mod.rs:30` | ~6 bands (recalled) | U | Divergent? verify; extra band is harmless but breaks 1:1 parity |
| Filter types | 14 (Peak, shelves, band-shelf, HP/LP, 1-pole, BP, notch, tilt) | `dynamic_eq/filters.rs:14-29` | MASF multi-type set | K | Partial: type names/count not verified against Melda |
| Band slopes | 12–60 dB/oct (5 steps) | `dynamic_eq/mod.rs:52-54` | steep slopes available | U | Partial if Melda bands reach 120 |
| Edge HP/LP | 6–120 dB/oct, 9 slopes | `dynamic_eq/mod.rs:51-52`; `filters.rs:490-518` | HP/LP edges | K | Implemented |
| Detector source mode | Filtered Comp / Filtered / Entire Spectrum | `dynamic_eq/detector.rs:14-18` | band vs full-spectrum modes | U | Partial: no explicit peak/RMS mode |
| Peak / RMS | RMS length knob, 0 = peak | `dynamic_eq/detector.rs:57,447-453` | peak/RMS detector | U | Implemented as a knob, not a mode |
| Attack / release | Manual + Auto Opto | `detector.rs:54-55,479-497` | attack/release | K | Implemented |
| Threshold / range | Threshold + max dynamic gain + 3 transfer shapes | `detector.rs:121-144` | threshold + dynamics amount | K | Partial: **no ratio or knee** |
| Per-band sidechain | Source select + listen | `dynamic_eq/mod.rs:930-958` | per-band sidechain | U | Partial (see §2) |
| Key filter / gain | None for EQ bands | `sidechain.rs:18-33` used only by FX `ScUnit` | key shaping likely | U | **Missing** |
| Global / external key | None; `External` source never fed | `sidechain.rs:64-69,92,644-645` | sidechain input exists | K | **Missing**: external key is silence |
| Track/send keys | Session taps only, no EQ UI | `sidechain.rs:642-644`; `ui-eq.js:2159-2160` | n/a (plugin host) | U | Partial: engine can, UI cannot |
| M/S + L/R | Global M/S, per-band Both/Left-Mid/Right-Side | `mod.rs:35-49,890-895,962-976` | M/S processing | K | Implemented |
| AGC | Yes | `mod.rs:1044-1057` | auto gain comp | U | Implemented |
| Saturation / analog / nonlinear gain | Yes | `mod.rs:460-469,1038-1042`; `filters.rs:134-148` | saturation/analog | U | Implemented |
| Dry/wet | Yes, scales band gain and output gain | `mod.rs:727,750,763-764,812` | dry/wet | K | Implemented |
| Oversampling | None | no match in `crates/dsp/src/dynamic_eq` | upsampling option | U | **Missing** (aliasing under drive/dynamics) |
| Modulators | 4 × LFO/Follower/PitchTrack/Random | `mod.rs:30-31,87-105,127-151,592-666` | 4 modulators | K | Partial: no Envelope mode, targets limited to 4 band params |
| Spectrum analyzer | 2048-pt FFT, 128 log bins | `auto_eq.rs:1-14` | analyzer | K | Implemented |
| Sonogram | UI buffer + toggle | `ui-eq.js:1092,2590,3008-3035` | sonogram | K | Implemented |
| Auto-EQ / match | Equalize, Separate, Remove resonances | `auto_eq.rs:1-8`; `mod.rs:471-504` | automatic equalizer | K | Implemented / partial (match workflow unverified) |
| Transfer curve / HUD | Shape dropdown only | `ui-eq.js:2197-2210` | transfer graph likely | U | **Missing** display |
| GR meters | Total GR + selected-band detector; per-band GR only as curve fill | `ui-eq.js:3756-3758,3770,3371-3372` | per-band metering | U | Partial |
| Per-band makeup | None | `detector.rs:49-68`; `mod.rs:56-67` | makeup gain likely | U | Missing |
| Link channels | Per band 0–100% | `detector.rs:60,526-530` | channel link | U | Implemented |
| Band solo / mute | None (auto-listen is a global BP solo) | `mod.rs:174-177,881-888` | band solo likely | U | Missing |
| Undo | Host undo used by EQ UI | `ui-eq.js:1230-1238` | host undo | K | Implemented |
| Presets | Patch presets include EQ ids; Area Guide presets are visual only | `patch.rs` param ranges; `ui-eq.js:915-945,1403-1431` | presets | K | Partial: areas do not load bands |
| Harmonics (extra) | Per-band harmonic clones | `harmonics.rs:1-27`; `param_meta.rs:735-740` | harmonics feature | U | Extra; parity unverified |

## 2. Sidechain deep dive (top priority)

**Where the code is**
- Params: `2810..2816` band SC source, `2817..2823` band SC listen
  (`param_meta.rs:592-595`; `web/src/params.js:938-939`).
- Source plumbing: `RackSc` taps/mod values/track taps (`sidechain.rs:468-494`);
  `refresh()` sets `eq_used` and the tap/mod/track masks (`sidechain.rs:590-625`).
- Per-sample key: `sc_eq_keys` copies the selected source into `eq.sc_key`
  (`sidechain.rs:712-732`, called from `lib.rs:2611-2613`).
- Key use: `dynamic_eq/mod.rs:930-958` replaces the band detector input with the key,
  M/S-encodes it when needed, forces EntireSpectrum/peak/no-BP for modulation keys,
  and `1020-1029` plays the detector key when LISTEN is set.
- Key source enum: internal / previous / audio tap / matrix mod / external / track
  (`sidechain.rs:50-96,632-647`).

**Supported today:** per-band source selection; internal band input, previous FX module,
synth audio taps, matrix modulation sources, and session track/send taps; per-band LISTEN
(post detector pre-filter); key survives M/S mode; keys can drive the band dynamics.

**Not supported today**
1. No key filter, key gain, key attack/release or key smoothing for EQ bands. The
   `F_HP/F_LP/F_GAIN/F_ATTACK/F_RELEASE` fields exist only on the FX `ScUnit`
   (`sidechain.rs:18-33,294-465`); `sc_eq_keys` calls `RackSc::key` directly.
2. No global EQ sidechain source, and no per-band "use global" switch.
3. No working external key: `ScSource::External` is parsed (`sidechain.rs:92`) but nothing
   ever writes those source ids, and `key()` returns silence for them (`sidechain.rs:644-645`).
   The legacy external sidechain was removed and mapped to input tap (`patch.rs:216-221`).
4. No sidechain amount/mix: the detector uses the key at 100% when a source is set.
5. No key level meter and no key solo; LISTEN only works while the band is processed and
   plays the band-filtered key, not the raw key.
6. UI lists only audio sources 0–12 and mod sources (`ui-eq.js:2141-2180`); track/send
   sources (128+) and the dead external ids are not selectable.
7. The key is coloured by the band detector pre-filter (`detector.rs:416-426`), so even an
   external key is not neutral.

**What MAutoDynamicEq needs [K]:** a sidechain/external key input. **[U]:** per-band
key filters/gain, source switch, listen and metering. Priority is a usable external key
plus key shaping; the current source selector alone does not deliver a Melda-style sidechain.

## 3. Prioritized fix list (one agent each)

**P0 – sidechain**
- P0-1 Real external key bus: fill `External` sources from a selectable session track,
  send return or live input; expose it in the EQ UI. Files: `sidechain.rs`, `lib.rs`,
  `session/mod.rs`, `param_meta.rs`, `params.js`, `ui-eq.js`. Test: a key from another track
  changes band GR independently of the band input.
- P0-2 Per-band key shaping: add HP/LP/gain/attack/release for the 7 EQ bands, run the key
  through a per-band `ScUnit` before the detector, keep LISTEN post-shaping. Files:
  `sidechain.rs`, `dynamic_eq/mod.rs`, `param_meta.rs`, `params.js`, `ui-eq.js`.
- P0-3 Global sidechain source plus a per-band "use global" toggle.
- P0-4 Sidechain metering: key level per band, GR per band, and a true key solo.
- P0-5 Sidechain amount/mix per band (key vs band input) instead of the 100% key.

**P1 – detector / band parity**
- P1-1 Add ratio and knee to `BandDynamicsParams` (or an explicit transfer curve) and map
  them in `GainMapCoeffs`.
- P1-2 Oversampling (2×/4×) around the Dynamic EQ path with decimation filtering.
- P1-3 Per-band mute/solo, per-band GR meter and per-band makeup gain.
- P1-4 Modulator Envelope mode and global modulation targets.
- P1-5 Transfer-curve / HUD display for the selected band.
- P1-6 Verify Melda's band count and maximum band slope; align or document the divergence.

**P2 – extras**
- P2-1 Make Area Guide presets actually apply band layouts.
- P2-2 Detector-mode naming/parity (explicit peak/RMS enum).
- P2-3 Clean up dead source ids and document the source map in the UI.
- P2-4 Preset round-trip tests covering every EQ id, including 2810..2823.
