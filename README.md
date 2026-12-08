# Bass Synth

Live app: **https://tessie1993.github.io/bass-synth-dyneq/**

A browser synthesizer with a 7-band dynamic equalizer. The sound engine is Rust compiled to WebAssembly (`wasm32-unknown-unknown`, no imports) and runs inside an AudioWorklet; the page is plain JavaScript with no framework and no npm dependencies, and holds no engine logic: it draws, handles input and forwards calls.

## Layout

| Path | What it is |
| --- | --- |
| `crates/dsp` | The engine: oscillators, filters, FX, modulation, EQ, presets, patch format. `#![forbid(unsafe_code)]`. |
| `crates/formats` | Patch-file wrapper and preset import parsing. |
| `crates/wasm` | Thin C-ABI layer over the engine (`extern "C"` exports). Also holds the engine-less page model (`ui.rs`). |
| `web/src` | The page: one engine facade (`audio-engine.js`), the worklet (`worklet-code.js`) and the UI modules. |
| `scripts` | Bundler, checks and the browser boot test. |
| `docs/packs` | CC0 wavetable and sample packs served with the app (see `docs/packs/LICENSES.md`). |
| `android` | WebView shell that packages the built page. |

## Build and run

```bash
rustup target add wasm32-unknown-unknown
python3 scripts/build_bundle.py --rebuild-wasm   # writes dist/bass-synth.html and docs/index.html
python3 scripts/serve.py                         # http://localhost:4173
```

`dist/` and `docs/index.html` are build output and are not committed. GitHub Pages is deployed by CI from a fresh build on `main`.

## Checks

| Command | Checks |
| --- | --- |
| `node scripts/check_js.mjs` | JS syntax and that every named import exists |
| `cargo fmt --all -- --check` | Formatting |
| `cargo test --release --workspace` | Engine, format and bridge tests (several minutes) |
| `node scripts/check_param_meta.mjs` | UI parameter metadata matches the engine (builds the wasm first) |
| `node scripts/boot_test.mjs docs` | Loads the built page in headless Chromium and exercises it (needs `playwright`) |

CI (`.github/workflows/ci.yml`) runs all of these on every push: `check` → `test` and `build` → `boot` → `deploy` (main only).

## How the page talks to the engine

There is one engine, created in the worklet when the page loads; audio starts on the first tap. The page posts messages that each name a wasm export and its arguments, and the worklet posts back telemetry plus a full parameter snapshot each tick. The page keeps a second, engine-less instance of the same wasm for knob curves, formatting and the snapshot model.

Patch files use the `BSP8` text format. Files from older versions are not loaded.
