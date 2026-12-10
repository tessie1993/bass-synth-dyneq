# CI and tests: which tests are weak, slow, flaky or missing?

Ticket #75 (map #59). Question: audit the suite for tests that would not fail when the bug is present, loosened
checks, slow tests, flaky tests and engine areas with no coverage. Includes the OSC B Multisample Release
ONE-SIDED failure on main. Each item below is tagged **slow**, **flaky**, **weak**, **missing** or **ok**.

Sources:

- **CI runs**: `gh api repos/tessie1993/bass-synth-dyneq/actions/runs` (the last 300 runs, 2026-12-03 22:47 to
  2026-12-10 17:46 UTC). Job and step timings come from `.../runs/<id>/jobs` for the 153 runs that finished as
  success or failure. Failing test names come from `.../actions/jobs/<id>/logs` for all 84 failed `test`/`boot`
  jobs. Per-test durations come from the nextest `PASS [ n s]` lines in the 36 shard logs of six green runs
  (0abd954, 6590c30, 1a1b91d, 948fd9c, 0c7c807, 600f353).
- **"Current shape"** means runs whose jobs are check → test-build → 6 test shards, and check → build → boot
  (→ deploy on main). There are 68 such runs from 2026-12-08 05:47; 44 of them are green. **"Since the split"**
  means the 24 green runs after 8a6afb2 (#57, 2026-12-10 06:48), which split the long parameter sweeps into parts.
- **Ours**: `.github/workflows/ci.yml`, `scripts/`, `crates/*/src` at origin/main 1a1b91d. Branches
  `claude/lag-idle-redraws` (258fbbc) and `claude/ruler-length-drag` (43b9375) for the changes that have not landed.
- Nothing was run locally: no `cargo test`, no wasm build. All timings are from GitHub's 4-vCPU `ubuntu-latest`
  runners (the repo is public).

## Summary

1. **Slow: one test file is 89 % of the test time.** `proof_param_tests` (the a1-a8 "parameter changes the sound"
   and b1-b8 "destination responds" sweeps) adds up to 8,570 s of the 9,613 s sum of per-test medians.
   52 tests take over 60 s, and all but three of them are from this file. The slowest is
   `b6_..._7_of_8` at 365 s median (278-522 s).
2. **Slow: the critical path is the test shards, every time.** check (30 s) → test-build (139 s) → slowest shard
   (median 722 s since the split). Push to last shard done: median 909 s (727-1588 s). The build → boot path is
   258 s. The test path was longer in 44 of 44 green runs.
3. **Slow: the shards are unbalanced by about 2×.** `--partition slice:N/6` splits by test count, not time. In
   1a1b91d each shard got 9 proof_param tests, but shard CPU time ran from 1,094 s to 2,505 s and wall time from
   298 s to 750 s. The median spread between the fastest and slowest shard is 372 s. 10,079 CPU-seconds over
   6 × 4 threads would be about 420 s per shard.
4. **Flaky: none found. Fixed: one result that depended on the platform.** No run in the 300 was re-run
   (`run_attempt` is 1 everywhere). No commit got different `ci` results on two runs. Repeated failures carry the
   same numbers each time, so they are deterministic. The OSC B Multisample Release ONE-SIDED failure
   (`+100%: 9.68e-6` against `AUDIBLE = 1e-5`) failed on main at 623e06a and 8a6afb2 and on five branch runs.
   It passed locally because the value sat right at the line and the platforms' maths libraries differ.
   797555b (#79) fixed it by giving the rig a 500 ms amp release, so the response is now ~1.5e-3. It did not
   change any threshold, and every main run that has finished since then is green (9 of 9; 4 were cancelled by newer pushes).
5. **Weak: the 1e-5 "audible" line proves only that something is connected.** A full-depth row needs to change
   the output by more than 1e-5 (-100 dBFS). It does not check the direction, the amount or the law. As item 4
   showed, a value right at the line can flip from one platform to another.
6. **Weak: two ignored audit tests are out of date.** `l13_path_has_separate_x_and_y_sources` and
   `s08_velocity_and_note_sources_follow_a_drawn_graph` are `#[ignore = "NOT IMPLEMENTED ..."]`, but both
   features exist now (`LfoY1..10` sources, drawn VELO/NOTE graphs in `key_curves.rs`). The s08 body is only
   `panic!`, and the l13 body only checks a count.
7. **Weak: three tests pass when their environment variable is unset, and it is unset in CI.**
   `preset_corpus_matches_js`, `preset_corpus_parse_rate` and the `WAV_CORPUS` walk in `wav.rs` return early.
   They report PASS without checking anything.
8. **Missing: factory bank quality.** 2376fb3 (Dec 8) removed the old bank together with 19 tests, including
   gain-matched, render-clean, CPU-budget and distinct-in-category. 2e94d00 (Dec 10) brought back a 129-preset
   bank with 6 tests, and none of them checks loudness or CPU. #59 notes that five presets are 3-8 dB quiet, and
   no test sees that.
9. **Missing: preset import of oscillator warps.** `REF_WARP_MODES` (28 entries) has no table test. Since
   c92ae15 (#81) added Remap 1/2/4 (our warp 34-36), the importer still has no `kRemap1/2/4`, and it still
   reports `kRemap3` as approximate.
10. **Missing: redraw guards (lag), the roll ruler, and the phone layout in CI.** No test covers the idle-redraw
    guards. The ruler test asserts only `len > 32`. The phone boot view runs the same eight steps as desktop and
    makes no layout checks. `scripts/mobile_check.js` has thresholds for overflow, tap size and font size, but
    nothing runs it.

## CI timing (measured)

### Jobs, 44 green current-shape runs (seconds)

| Job | median | p90 | max |
|---|---|---|---|
| check | 30 | 39 | 53 |
| test-build | 139 | 176 | 185 |
| test (1) | 514 | 860 | 1280 |
| test (2) | 441 | 678 | 835 |
| test (3) | 450 | 720 | 1028 |
| test (4) | 524 | 816 | 1014 |
| test (5) | 536 | 928 | 1416 |
| test (6) | 540 | 1121 | 1693 |
| build | 112 | 139 | 154 |
| boot | 100 | 119 | 129 |
| deploy (main) | 7 (step) | 16 | 24 |

Time from push to the last job: median 1,064 s and p90 1,678 s over the 44 runs. The 24 green runs since the
split took a median of 909 s. Queue time before a job starts is about 2 s, so it does not matter.

### Steps that matter (medians)

| Job · step | median | p90 |
|---|---|---|
| test · `cargo nextest run --partition slice` | 480 | 844 |
| test-build · `cargo nextest archive --release` | 123 | 160 |
| test-build · `cargo test --doc` | 1 | |
| boot · `build_bundle.py --rebuild-wasm` | 55 | 66 |
| build · `build_bundle.py --rebuild-wasm` | 50 | 64 |
| build · named wasm for profiling | 48 | 59 |
| boot · `playwright install --with-deps chromium` | 20 | 29 |
| check · `cargo check --workspace --all-targets` | 11 | 14 |
| boot · `boot_test.mjs` | 9 | 11 |

### Critical path

```
check 30 ─► test-build 139 ─► slowest of 6 shards 722 (median since the split)   ≈ 900 s  ◄ always the critical path
check 30 ─► build 112 ─► boot 100                                                  ≈ 258 s
```

The boot job rebuilds the wasm (55 s) that build has just built, but this runs in parallel with the tests and is
not on the critical path. Making build, boot or check faster does not make CI finish sooner. Only the shards do.

### Slowest tests (median of 6 green runs, seconds; range in brackets)

| Test | median |
|---|---|
| `proof_param_tests::b6_late_and_lfo_bus_destinations_respond_7_of_8` | 365 (278-522) |
| `proof_param_tests::b6_..._5_of_8` | 287 (255-335) |
| `proof_param_tests::a8_late_parameters_change_the_sound_4_of_8` | 281 (246-354) |
| `proof_param_tests::b6_..._1_of_8` | 265 (173-338) |
| `proof_param_tests::a4_lfo_fx_arp_and_clip_parameters_change_the_sound_4_of_4` | 242 (212-297) |
| `proof_param_tests::b1_voice_destinations_respond` | 233 (205-291) |
| ... 46 more over 60 s, all `proof_param_tests` except: | |
| `presets::factory_bank::tests::every_bank_preset_falls_silent_after_release_without_dc` | 115 (89-161) |

- 1,746 tests per run. 119 tests take over 1 s, 71 take over 10 s and 52 take over 60 s. The top 50 tests are
  91 % of the test time, and the top 100 are 98 %.
- Time by module: proof_param_tests 8,570 s, presets 216, factory_fx 202, filter 117, sidechain_tests 83,
  reference_fn_tests 79, factory_filter 79. Everything else is under 35 s.
- Before #57 split it, `b6_late_and_lfo_bus_destinations_respond` was one test that took 889 s on one run and
  1,625 s on another (623e06a). That second run was 3 minutes short of the 30-minute job timeout. There is no
  `.config/nextest.toml`, so a hung test runs until the job is killed and does not get its own TIMEOUT line.

## Failures and flakes

Window: the 68 current-shape runs. Main: 14 green, 4 red (7fb4811, ad2c69a, 623e06a, 8a6afb2), 6 cancelled. Branches:
30 green, 30 red. 64 runs were cancelled because `cancel-in-progress` is on for branches.

| Test | red jobs | cause |
|---|---|---|
| `proof_param_tests::b6_late_and_lfo_bus_destinations_respond` (+ `_3_of_8`) | 9 | OSC B Multisample Release ONE-SIDED, `+100%: 9.6820295e-6` every time; fixed by 797555b |
| `proof_param_tests::b8_every_continuous_knob_is_a_destination` | 5 | new params that were not yet destinations (branches) |
| `presets::quality_tests::new_presets_render_clean_level_matched_and_end` | 5 | old bank tuning, Dec 8 (test since removed with the bank) |
| `matrix_tests::destination_classes_match_the_parameter_table` | 5 | table/class drift (branches; main ad2c69a) |
| `fx::convolve::tests::swapping_the_impulse_during_sound_crossfades_without_a_click` | 4 | same numbers every time (0.00201 against 0.00124): a real regression on branches, not a flake |
| `factory_filter::tests::filter_presets_render_stable_and_distinct` | 4 | old bank (Dec 8) |
| boot `onAssetChange is not defined` | 2 | a real shell error, caught by boot (Dec 8) |

**Flaky: none measured.** Over 300 runs: 0 re-runs, 0 commits where two `ci` runs disagreed (the four commits
with mixed results on Dec 3-4 were the retired `pages` workflow), and every repeated failure gave identical
numbers. **Platform-dependent: one, now fixed** (item 4). The way it went wrong was a probe that measured right at
`AUDIBLE`, not a threshold someone loosened. 797555b changed the rig and left the assertion as it was.

## Weak tests

| Where | What it checks | Why it is weak | Status |
|---|---|---|---|
| `proof_param_tests.rs:12` `AUDIBLE = 1e-5`; `probe_dest` / `run_dests` | Rendering with a ±100 % row differs from rendering with no row by more than 1e-5 | Proves only that something is connected. A destination that moves the wrong way, by the wrong amount or along the wrong law still passes. A response near 1e-5 flips from one platform to another (item 4). | **weak** |
| `mod_audit_tests.rs:737` `l13_path_has_separate_x_and_y_sources` | `NUM_MOD_SOURCES > 36` (it is 72) | Ignored as NOT IMPLEMENTED even though `LfoY1..10` (ids 62-71) exist. Its assertion is a count, not the behaviour. | **weak** (out of date) |
| `mod_audit_tests.rs:1274` `s08_velocity_and_note_sources_follow_a_drawn_graph` | `panic!` | Ignored. Drawn VELO/NOTE graphs exist (`key_curves.rs`, `a_drawn_velo_curve_reshapes_the_velocity_source`). | **weak** (out of date) |
| `formats/src/preset/tests.rs:97` `preset_corpus_matches_js`, `:266` `preset_corpus_parse_rate`; `wav.rs:483` | the corpus against the JS reference output | Returns early when `PRESET_JS_EXPECT` / `PRESET_CORPUS` / `WAV_CORPUS` is unset, which it is in CI, so nextest shows PASS | **weak** |
| `factory_bank.rs:3953` `every_bank_preset_falls_silent_after_release_without_dc` | DC `< 0.05`, tail `< 2e-3` after 8 s | 0.05 of DC is -26 dBFS. A preset with a clear DC offset passes. | **weak** |
| `factory_filter_tests.rs:168` | level against the open filter in `-30..=+9` dB | a 39 dB window: a preset 20 dB too quiet passes | **weak** |
| Branch 43b9375 `the_ruler_shortens_without_zooming_and_lengthens_past_the_right_edge` | after 60 edge-scroll frames, `len_ticks() > 32` | no upper bound, no snap or `CLIP_MAX` check, nothing about notes past a shortened end (#89 notes that the ruler "silently shortens clips") | **weak** |
| `scripts/boot_test.mjs` phone view | the same eight steps as desktop at 390×844 | boots, moves a slider, plays a note, opens presets, undo, export. No layout, no phone controls, no piano roll. | **weak** (for the phone) |

The scan found 1,706 `#[test]` functions. Only one (`filter_tests::print_fingerprints`, ignored on purpose as
a printer) reaches no assertion. No test asserts only `is_finite()`. Six tests are ignored: four are report
printers (`fx_rack_report`, `print_fingerprints`, `audit_report`, `filter_report`), and two are the out-of-date
audits above.

## Missing coverage

### Factory bank (2e94d00, 129 presets): **missing**

There are 6 tests: init, macro layout, wheel up/down, wheel route save, and the DC/tail test. 2376fb3 removed
19 tests with the old bank, including `factory_presets_are_gain_matched`, `new_presets_render_clean_level_matched_and_end`,
`new_presets_cpu_within_budget`, `new_presets_differ_within_their_category` and
`every_factory_preset_sounds_at_c2_and_c3_below_full_scale`. None of these has come back for the new bank.
`every_bank_preset_falls_silent...` is the second-slowest non-sweep test (115 s), because it renders every preset
for about 10 s. Loudness and CPU could be measured from those same renders.

### Preset import, oscillators (`crates/formats/src/preset/map.rs`): **missing**

- `REF_WARP_MODES` (map.rs:334, 28 entries) is covered only by the fixture snapshots: `fixture.SerumPreset.expect`
  sees one warp (`kFM_OSC`). No test walks the table to check that each name lands on our `WARP_MODE` label
  (`labels.rs:46`) with the right exact or approximate flag.
- c92ae15 (#81, Dec 10 09:00) added Remap 1/2/4 as our warps 34-36. map.rs was last changed at 893ebd5
  (04:48 the same day), so it has no `kRemap1/2/4`, and they fall to `Res::No`. It also still flags `kRemap3`
  (warp 33) as "mapped to the nearest one". No test failed when the engine gained these modes.
- Only Oscillator pitch and the `WTOsc` table position have matrix-destination tests
  (`matrix_oscillator_pitch_lands_on_the_coarse_pitch`). The `GranularOsc`, `SpectralOsc` and `MultiSampleOsc`
  arms (map.rs:984) map only the warp, and no test asserts that.

### Lag: renderLoop redraw guards: **missing**

- On main, 948fd9c (#87) and 01753b1 (#83) changed only `web/src/ui-knob.js` and `web/src/mod-assign.js`. The
  commit message measured the gain (style recalc on 10 taps: 75-143 ms → 17-42 ms at 4× CPU), but no test checks
  it. `claude/lag-idle-redraws` (b04e781) adds JS caches (`painted`, `envPainted`, `meterLevel`) that skip a
  repaint when the telemetry has not changed.
- Deciding whether a graph needs a repaint is a UI decision. CLAUDE.md puts those in Rust, with a test. Right
  now nothing checks either half: that an idle frame skips the repaint, and that an edit, a resize or a tab change
  still repaints (`painted = null`). A guard that misses one invalidation shows a stale graph, and CI stays green.

### Roll ruler: **weak** (see the table above)

`roll.rs:1637` `the_ruler_sets_the_length_and_keys_sound` is on main. The branch test adds lengthening past the
edge but has a one-sided bound, and no test covers notes past a shortened end.

### Browser e2e and the phone layout: **missing**

- `boot` covers desktop 1440×900 and phone 390×844 (touch, DPR 3). It takes 9 s of a 100 s job, so adding steps
  costs almost nothing.
- `scripts/mobile_check.js` (251 lines) checks 360×740, 412×915 and 740×360 across 9 tabs: page overflow 0,
  covered heads 0, taps ≥ 44 px, fonts ≥ 11 px, chrome ≤ 30 % in portrait, the keyboard on top in landscape, and
  0 console errors. Nothing calls it: not `ci.yml`, not `lefthook.yml`, not another script. Playwright is already
  installed in the boot job.
- No e2e step covers the phone-only parts of the shell: the group bar and `--nav-h`, the quick bar moving in
  landscape (`main.js:831-845`), the piano roll's zoom buttons and grid stepper (#85), tap-to-remove (#77).

### CI mechanics

- `ci-only: <filterset>` in a branch commit message runs only the named tests (shard 1), so a branch can be green
  on part of the suite. Main always runs everything. 4 of the 18 main runs that finished since Dec 8 were red.
- There is no nextest config, so there is no `slow-timeout`/`terminate-after`. A hang shows up only as the
  job's 30-minute timeout.

## Recommendations (none removes, skips or loosens a test)

1. **Balance the shards by time.** Run `proof_param_tests` as its own group, for example a filterset
   `-E 'test(/^proof_param_tests::/)'` spread across shards with `--partition hash`, and the rest separately. Or
   cut the sweeps further with the existing `split!` macro until each part is ≤ 120 s. The target is about
   420-450 s per shard (10,079 CPU-s ÷ 24 threads), down from a 722 s median. That would bring push-to-green from
   about 900 s to about 600 s.
2. **Add `.config/nextest.toml`** with `slow-timeout = { period = "60s", terminate-after = 8 }` for the default
   profile (sweep parts) and a shorter limit for everything else. A hang then fails as a named TIMEOUT at about
   8 min instead of at the 30-minute job limit.
3. **Make the sweep margin visible and require it to be large.** Print `response / AUDIBLE` for each destination.
   Add a stricter check that every destination answers at ≥ 10 × `AUDIBLE` in its rig, so a platform difference
   cannot flip it. The OSC B case would have been flagged at ×0.97.
4. **Bring the two out-of-date audit tests up to date:** write real bodies for l13 (an `LfoY` source follows the
   Path's second axis) and s08 (a drawn VELO/NOTE graph reshapes the source), then remove their `#[ignore]`.
5. **Commit a small corpus** (a few presets plus their JS `.expect` files, and a few WAVs) so the three
   env-gated tests run in CI by default. The full corpus can still be used when the variable is set.
6. **Factory bank tests:** gain match (a fixed window around the bank median, which would catch the five quiet
   presets), CPU per preset within budget, and distinct within a category. Compute them from the renders the DC
   test already makes, so they add little time.
7. **Import table test:** for every `REF_WARP_MODES` entry, check the target `WARP_MODE` label and the
   exact flag. Add `kRemap1/2/4` → 34-36. Re-check whether `kRemap3` is now exact.
8. **Redraw guards in Rust:** a Rust export that returns a per-graph "draw key" from the telemetry and the edit
   state, with Rust tests (idle → same key; edit, resize or view change → new key). The shell then only compares
   keys. Add a boot step that counts DOM and canvas writes over about 60 idle frames on the phone view.
9. **Run `mobile_check.js --strict` in the boot job**, against the built `docs/`. Add phone e2e steps for the
   group bar and quick bar, and for roll zoom and the grid stepper.
10. **Ruler:** add an upper-bound test (length ≤ `CLIP_MAX_SIXTEENTHS × 2`, snapped to the grid) and a test
    that shortening past a note does what the spec decides: keep it, trim it or flag it.
