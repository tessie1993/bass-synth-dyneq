# Serum 2 core-module wiring vs our engine

Repo `bass-synth-dyneq`, branch `audit-fixes`, written 2026-12-07. Scope: OSC, FILTER,
MOD MATRIX, LFO, ENV wiring only (arp/clip, FX internals and wavetable file format are out of scope).
Read-only survey: `crates/dsp/src/{filter,lib,osc,param_meta}.rs` have uncommitted edits from other
agents; all line numbers below are the working tree as read, parameter ids are the stable anchors.

## Sources and confidence

- Serum 2: `serum-mcp/docs/PARAMETER_SCHEMA.md` (per-module docs; §6 matrix), `serum-2/docs/SERUM-FILE-FORMAT.md`
  + `tools/serumfile.py` (matrix slot/source decoding), Context7 `/btesser/serum2vital` (measured calibration).
- Ours: `crates/dsp/src/{osc,filter,matrix,modulation,envelope,param_meta,lib}.rs`,
  `crates/formats/src/preset/map.rs`.
- Tags: **[M]** measured audio/UI, **[D]** decoded from preset files, **[S]** project-skill summary,
  **[U]** unverified/uncertain. Serum side is always tagged; our side is code evidence.

## Module scope (per-note vs global)

| Module | Serum 2 | Ours | Status |
|---|---|---|---|
| OSC / FILTER / ENV | per-voice | per-voice (`lib.rs:2222`, `v.filter1`, `v.envs`) | implemented |
| LFO | per-voice; `kParamMono` makes one shared instance [D] | per-voice + `mono_lfos` (`lib.rs:1916-1920`, `modulation.rs:193`) | implemented |
| MATRIX sources | per-voice, macros/global sources engine-wide [D] | per-voice `SourceCtx`; macros resolved globally (`lib.rs:148-239`) | implemented |
| MATRIX FX/EQ destinations | global (rack), not per-voice [D] | applied from `fx_voice`/newest voice (`lib.rs:2050-2056`, `2211-2217`) | implemented |

## 1. OSC

| Aspect | Serum 2 | Ours | Status | Impact / fix |
|---|---|---|---|---|
| Slots & engines | A/B/C = WT/Sample/Granular/MultiSample/Spectral, slot 3 Noise, slot 4 Sub [D] | 3 oscs with all 5 modes + noise + sub (`osc.rs:49-56`, `232-283`, `map.rs:1792-1917`) | implemented | none |
| Unison | 16 voices, detune `n²·range`, modes Linear/Super/Exp/Inv/Random, stack, width, blend [D/M] | `MAX_UNISON=16`, `max_st = detune²·range`, 5 modes (`osc.rs:628-670`, `param_meta.rs:433-436`) | implemented | none; matches measured `n²` |
| Warp modes | two lanes, named modes incl. cross-osc FM/PD/AM/RM [D] | 34 modes, two lanes (`osc.rs:97-201`, `map.rs:296-350`) | implemented | named self-warps map exactly |
| **Cross-osc mod source** | `kFM_OSC/OSC2/NOISE/SUB/FILTER1/FILTER2`, same families for PD/AM/RM, `kSelfPD` [D] | all `FM_*` map to mode 11, `PD_*` 12, `AM_*` 13, `RM_*` 14 (`map.rs:311-332`); engine hard-wires A←B, B←A, C←B (`lib.rs:2232-2275`, `osc.rs:683-704`) | **divergent** | wrong timbre for FM/PD/AM/RM presets; e.g. `kFM_SUB` plays as FM from another osc. Needs engine mod bus + source selector |
| Level law | knob `n`, amplitude `n²` [D]; whether modulation is applied to `n` before squaring is inferred [U] | import squares (`map.rs:500`), mod adds after (`lib.rs:2096`, `modulation.rs:31-39`) | **possibly divergent** | mod depth may differ from Serum at the same amount; needs measured check |
| Tuning | Octave ±4, Pitch ±12 st, Fine ±80 ct, CoarsePit ±64 st [D] | ±4, ±12, ±100 ct, ±64 (`param_meta.rs:429-431`, `395`, `map.rs:1664-1684`) | implemented | fine range wider, no loss |
| Filter routing | `RoutingSlot0-4`: filter/both/master/direct/none + balance [D] | `OscRoute` + mixer balance (`osc.rs:205-225`, `map.rs:1919-2018`, `lib.rs:2289-2330`) | implemented | balance scale unverified [U] |
| FX bus sends | `kParamFXBus1/2Level` per source [D] | mixer sends 2310+2c (`map.rs:2001-2006`, `mixer.rs`) | implemented | none |
| Sub / Noise | Sub shape 6 values, phase-locked at note-on, no phase knob [M/D]; noise type/one-shot | 6 shapes, `SubState` phase 0 at note-on (`osc.rs:1592-1664`), noise type/one-shot (`map.rs:1838-1899`) | implemented | noise fine/initial phase not imported (reported unsupported) |

## 2. FILTER

| Aspect | Serum 2 | Ours | Status | Impact / fix |
|---|---|---|---|---|
| Slots & types | 2 filters, 66 raw type values [D] | 2 filters, 87 types (`filter.rs:100`), name table `map.rs:157-238` | implemented | unknown names fall back by slope |
| Core params | enable, type, freq, reso, drive, var, wet, keytrack, level out, stereo, X, Y [D] | enable, type, cutoff, res, drive, fat(var), mix, keytrack, pan, clean (`filter.rs:322-331`, `param_meta.rs:461-474`) | **missing stereo/X/Y** | `kParamStereo` (width, neutral 50 [D]) is dropped by `map.rs:643-668`; our `pan` is a cutoff offset (`lib.rs:2945`, `filter.rs:350-355`), not width |
| Cutoff law | `8 Hz·(22050/8)^n` [M/D] | `ref_cutoff_hz = 8.1758·(22050/8.1758)^x` (`map.rs:122-137`) | implemented | matches measured calibration |
| Cutoff modulation | amount × full normalized range [D] | octave domain, span rescaled `map.rs:910-914`, `modulation.rs:22` | implemented | top 1.5 oct clamped (our cutoff max 20 kHz) |
| Resonance | 0-100 → our 0-0.98 | `map.rs:653-657`, `modulation.rs:31-61` | implemented | none |
| Level out | `kParamLevelOut` | mixer `filter_level_db` (`mixer.rs:107`, `map.rs:662-667`) | implemented | dB law assumed [U] |
| Output routing | `RoutingSlot5/6` parallel vs series [D] | `filter_series` + `mixer.filter_route` (`map.rs:1977-1999`, `lib.rs:2345-2362`) | implemented | filter 2 → filter 1 cycle reported unsupported |
| Per-osc input routing/balance | `RoutingSlot0-4` [D] | `OscRoute` + `mixer.balance` (`map.rs:1929-1976`, `lib.rs:2308`) | implemented | balance scale unverified [U] |
| FX sends | `RoutingSlot.kParamFXBus1/2Level` [D] | mixer sends for filters `lib.rs:2377-2382` | implemented | none |

## 3. MOD MATRIX

| Aspect | Serum 2 | Ours | Status | Impact / fix |
|---|---|---|---|---|
| Slots | 64 `ModSlotN` [D] | 64 (`modulation.rs:20`, `1568-1579`) | implemented | none |
| Source ids | confirmed table: 1 MW, 2-5 Env, 6-15 LFO, 16 Velo, 17 Note, 18 AT, 19 PolyAT, 20 Noise, 21-24 rand/alt, 25-32 Macro, 33 Bend, 34-36 Expr, 37 RelVelo, 38 Fixed, 40 LFO2 Y, 49-54 osc/filter audio, 55 ActiveVoices, 56/57 VoiceMod, 58 VoiceIndex, 59 RandDisc [D] | `SERUM_SOURCES` (`matrix.rs:378-389`) | mostly implemented | 39-48 LFO Y family is positional only (40 confirmed [D]); 56/57 map to none (no voice panel) |
| Amount / bipolar | `kParamAmount` -100..100; bipolar swings ±amount·range/2 around knob [M] | /100, `(s-0.5)·gain` when bipolar (`map.rs:2380-2393`, `matrix.rs:275-306`) | implemented | matches measured |
| Aux source | `source[1]`, effective amount = amount·(aux/100), inverted → ·(1-aux/100) [M] | aux + `aux_invert` (`matrix.rs:299-304`, `map.rs:2381-2403`) | implemented | matches measured formula |
| **FX destinations** | `destModuleID = rack·100 + position` [D] | placement keyed by type + position only (`map.rs:2223-2232`, `2318-2334`) | **bug** | every route into rack 1/2 fails the `pos == mi` test and is dropped; safe fix: store rack in `Placed` |
| Destination coverage | every module param, incl. Env, Arp, Global, VoicePanel, RoutingSlot, LFOPointModBus [D] | `synth_dest` covers Oscillator/WTOsc/VoiceFilter/LFO rate/Macro + FX (`map.rs:872-923`); engine supports Env (`modulation.rs:1546-1565`, `lib.rs:2146-2151`) | **missing Env, Arp, Global, VoicePanel, RoutingSlot, LFO bus** | Env routes are silently dropped although the engine can take them (safe fix); Arp needs engine dest ids |
| Per-route bypass | `kParamBypass` [D] | engine has `slot.bypass` (`modulation.rs:1573`, `lib.rs:3151`); import always writes 0 (`map.rs:2394`) | **missing** | bypassed Serum rows become audible; safe fix |
| Per-route smoothing/delay | `kParamSmoothRise/Fall/Link`, `kParamDelayOffset/BeatSync` [D] | `ModCurve` has rise/fall/link/delay (`matrix.rs:34-46`, `107-109`); curve API `set_mod_curve_blob` (`matrix.rs:821`) | **missing** | engine supports it, importer doesn't populate; medium fix |
| Custom source curve | `kParamMainCurveData` + `flex` point curve; `kParamCurveIn` -100..100 [D] | `ModCurve` 16 points; import ignores both (`map.rs:2426-2431`) | **missing** | tapered routes import linear; `curveV` semantics unknown [U] |
| FX rack order | 3 parallel racks, order saved per rack [D] | 3 buses + global order slots (`fx_rack.rs:25-53`, `map.rs:2257`, `2294-2307`) | implemented | none |

## 4. LFO

| Aspect | Serum 2 | Ours | Status | Impact / fix |
|---|---|---|---|---|
| Slots / types | 10 LFOs; Normal/Lorenz/Rossler/RandomSH/Path [D] | 10; + Custom (`modulation.rs:131-153`, `map.rs:402-408`) | implemented | Path mapped approximate [D] |
| Trigger mode | Free / Retrig / Envelope [D] | `LfoTrig` (`modulation.rs:155-171`, `map.rs:409-414`) | implemented | none |
| Rate, synced | default synced; `100·n⁴`, 15-step knob `n=j/14` [M] | `ref_rate_hz`/`ref_sync_div` (`modulation.rs:590-602`), `SYNC_BEATS` (`724-741`), import `map.rs:2138-2151` | implemented | matches; triplet steps 6/8 handled |
| Rate, free | `kParamRate` literal Hz 0-100, `kParamRate10x` ×10 [M] | Hz stored directly (`lib.rs:2964`), x10 via `rate_opts` bit 2 (`map.rs:2119-2164`) | implemented | law 100·n⁴ matches; see 0 Hz row |
| **0 Hz** | `rate=0` is a literal freeze [D] | clamped to `LFO_MIN_HZ=0.01` (`map.rs:2153-2159`, `modulation.rs:26`) | **divergent** | a frozen LFO drifts slowly; allow 0 Hz |
| Delay / rise | seconds [D] | ms, imported ×1000 (`map.rs:725-736`), timing sync optional | implemented | none |
| Smooth / phase / mono / dotted / triplets | `kParamSmooth/Phase/Mono/Dotted/Triplets` [D] | b+6, b+7, 1701, 1703 (`map.rs:710-744`, `param_meta.rs:492-531`) | implemented | none |
| Swing | `kParamSwing` bool [D] | `1705+8l` exists (`param_meta.rs:521`, `lib.rs:1924-1928`); not imported | **missing** | synced LFO loses shuffle; safe fix |
| Curve shape | `curveData` point curve, y stored inverted [D] | graph up to 64 points, y inverted on import (`map.rs:2172-2196`, `modulation.rs:11-16`) | implemented | >64 points truncated (reported) |
| Point mod busses | `LFOPointModBus0-15` + assignments, targeted by `ModSlot` [D] | 8 busses per LFO at 3400+ (`modulation.rs:17-19`, `param_meta.rs:524-527`) | **missing wiring** | bus destinations never imported from Serum; no assignments array |

## 5. ENV

| Aspect | Serum 2 | Ours | Status | Impact / fix |
|---|---|---|---|---|
| Slots | 4 identical envelopes; Env 1 conventionally amp but not enforced [D] | 4 envelopes, but **ENV 1 is always the amp** (`lib.rs:1893-1900`, `envelope.rs:428-429`) | **divergent** | a preset whose amp env is Env 2 plays wrong; needs amp-env selector |
| A/H/D/S/R | 0..32 s times, sustain 0..1 [D] | same max, ms (`envelope.rs:8-9`, `153-171`, `map.rs:681-686`) | implemented | time curve 32 s·knob⁵ unverified against Serum [U] |
| Curves | `kParamCurve1/2/3` 0..100, defaults 50/66.6 [D] | 0..100 exponential law range 16 (`envelope.rs:63-93`, `map.rs:687-704`) | implemented | exact Serum curve law unverified [U] |
| Start / End | `kParamStart/End` [D] | `start`/`end` extras (`envelope.rs:29-34`, `map.rs:705-706`) | implemented | none |
| BPM sync | `kParamBeatSync`; times stored in ms [D] | convert to nearest division at 120 BPM (`map.rs:2035-2049`, `envelope.rs:142-151`) | **approximate** | wrong division if the preset was saved at another tempo; could store ms + derive division from tempo |
| Legato inverted / steal restart | `kParamLegatoInverted`, `kParamVoiceStealRestart` [D] | 1806-1809, `X_STEAL` (`map.rs:707-708`, `lib.rs:2807`, `1233`) | implemented | none |
| Env as mod source | all 4 envs identical source [D] | ENV 1 source is un-squared (`lib.rs:1900-1902`) | implemented | none |

## Prioritized fix list

**P0 - audible**

1. **OSC cross-mod source selector (FM/PD/AM/RM).** Add a per-lane modulator-source param (OSC/OSC2/Noise/Sub/
   Filter1/2/self) and route it in `osc.rs`/`lib.rs`; import the Serum warp name instead of collapsing to 11-14.
   Size: one agent (engine + importer + tests). Needs measured check for the OSC↔OSC2 index mapping.
2. **Matrix FX destinations from racks 1/2.** Add `rack` to `Placed` and match `rack*100+pos` in `matrix_dest`
   (`map.rs:2223-2334`). Size: S. Safe.
3. **Matrix Env destinations.** Map `("Env", "kParamAttack/Decay/Sustain/Release")` to 200+10e+0/2/3/4 (and hold)
   in `synth_dest` (`map.rs:872-923`); engine already accepts them. Size: S. Safe.
4. **ENV 1 hard-wired as amp.** Add an amp-envelope index (Global field) and use it for voice gain/voice end;
   import Serum's amp assignment if the preset encodes one. Size: M. Needs measured check (how Serum marks the amp env).
5. **LFO 0 Hz freeze.** Allow `rate_hz == 0` (hold phase) instead of clamping to 0.01 Hz; importer keeps 0.
   Size: S. Safe.
6. **Matrix per-route bypass/slew/delay import.** Read `kParamBypass`, `kParamSmoothRise/Fall/Link`,
   `kParamDelayOffset/BeatSync` into `ModCurve` via a new preset-apply path (`matrix.rs:821`). Size: M.

**P1 - wiring**

7. **Filter stereo width (and X/Y).** Add a width param or map `kParamStereo` onto an equivalent control; currently
   dropped by `FILTER_KEYS` (`map.rs:643-668`). Size: M. Needs a measured check of what width does.
8. **LFO swing import.** Map `kParamSwing` to 1705+8l. Size: S. Safe.
9. **LFO Y source family.** Verify Serum ids 39-47 against the single confirmed 40 = LFO 2 Y before trusting
   `SERUM_SOURCES` (`matrix.rs:378-389`). Size: S (needs a real Serum probe).
10. **Oscillator semitone/octave mod destinations.** Add osc+4 (Semi) and +3 (Octave) to `is_mod_dest` and the
    mod target struct; import `kParamPitch`/`kParamOctave` routes. Size: M.
11. **LFOPointModBus wiring.** Import `lfoPointModAssignments` and matrix routes into 3400+ busses. Size: M.
12. **Voice Mod 1/2 sources.** Requires a voice panel / per-voice mod values; currently mapped to none
    (`matrix.rs:384`). Size: L. Needs design.

**P2 - polish**

13. **OSC level modulation law.** Decide whether to modulate the pre-square knob (Serum) or the amplitude (ours);
    compare at one amount with a measured render. Size: S + measurement.
14. **Envelope BPM division.** Keep ms and choose the division from the actual tempo instead of snapping at 120 BPM
    (`map.rs:2035-2049`). Size: S.
15. **Envelope/τ curve law.** Measure Serum's attack/decay curve response at 0/25/50/75/100 and compare with
    `curve_progress` (`envelope.rs:63-93`). Size: S + measurement.
16. **Matrix custom curves.** Extend `Mapped` with `ModCurve` blobs and map Serum `flex` (16 points max) and
    `kParamCurveIn` once its semantics are measured (`map.rs:2426-2431`). Size: M.
17. **Oscillator pan centre.** Confirm whether Serum `kParamPan` is -100..100 (0 centre) or 0..100 (50 centre)
    before trusting `pct` (`map.rs:503`). Size: S.
