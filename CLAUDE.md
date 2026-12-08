# Bass Synth

Browser synth: Rust engine → wasm in an AudioWorklet, plain-JS page. See `README.md` for layout and commands.

## Commands

- Fast checks, always safe: `node scripts/check_js.mjs`, `node --check <file>`, `cargo fmt --all`
- Tests: `cargo test --release --workspace --no-fail-fast` (slow, several minutes)
- Bundle: `python3 scripts/build_bundle.py --rebuild-wasm`
- `node scripts/check_param_meta.mjs` runs a wasm build before checking
- Browser test: `node scripts/boot_test.mjs docs` (after the bundle build)

CI runs everything on every push; a pushed branch is the usual way to verify.

## Rules

- One engine only, in the worklet. Never create an engine on the main thread.
- Engine logic never goes in JS: no DSP, parameter maths, value formatting, tables, id lists, patch or preset handling, undo, sequencing or MIDI mapping. Those live in Rust and the page asks for the result. JS is only for DOM, canvas drawing, browser APIs and forwarding calls.
- If something engine-like is still in JS, move it to Rust; do not extend it or copy its pattern.
- New engine entry points are plain `#[no_mangle] extern "C"` functions in `crates/wasm/src`; the page reaches them through the generic call message. The worklet only runs exports that match its `CALLABLE` pattern and not `BLOCKED` (`web/src/worklet-code.js`).
- The bundler concatenates `web/src` in `MODULE_ORDER` (`scripts/build_bundle.py`) and strips imports.
- Never renumber parameter ids or telemetry slots; patches and the snapshot depend on them.
- Do not commit `dist/` or `docs/index.html`. Do not commit third-party preset, sample or MIDI files; `docs/packs` is CC0 only and every pack is listed in `docs/packs/LICENSES.md`.
- No third-party product names in code, UI text or preset names.
- The only markdown files are `README.md`, this file and `docs/packs/LICENSES.md`. Do not add progress logs, task lists, plans, specs, changelogs or handoff notes to the repo; keep working notes outside it.
- Keep comments rare and short. No commit trailers.

## Presets

- 200 factory presets in `crates/dsp/src/presets.rs`, in 11 contiguous categories; a test pins the counts.
- `preset_quality_tests.rs` checks level, peak, silence, macro 3 movement and within-category distinctness for every preset. On failure the level test prints a `LEVEL|index|name|peak|loud|crest|ref` row per preset: correct gains from that table, never by loosening a bound.
- `BassSynthEngine::new` starts from an internal default (`BOOT_PARAMS`), not from a preset; reference recordings in the tests depend on it. The page loads preset 0 after creating the engine.
- `legacy_preset_fixtures.rs` is test-only reference data. Do not edit it.

## Gotchas

- Calls to the engine from the page are asynchronous. Reads that need engine state come from the parameter snapshot (`ui_param`) or a cached reply; UI panels redraw on the engine's `'view'` event.
- `setParam` echoes the value locally first; the engine's confirmed value arrives with the next snapshot.
- Only `BSP8` patches load. There is no migration code for older files or older browser storage.
- The AudioContext is created suspended; only a user gesture resumes it.
