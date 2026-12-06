# Bass Synth + MAutoDynamicEq (Rust/WASM)

Live Web App: **https://tessie1993.github.io/bass-synth-dyneq/**

A hybrid wavetable bass synthesizer + MeldaProduction MAutoDynamicEq 7-band dynamic equalizer written in Rust and compiled to WebAssembly (`wasm32-unknown-unknown`, zero imports). The DSP crate (`crates/dsp`) is `#![forbid(unsafe_code)]`; `crates/wasm` is a thin C-ABI shim whose `extern "C"` exports use `unsafe` for raw engine pointers and buffers.

## Build Locally

```bash
rustup target add wasm32-unknown-unknown
cargo test --workspace
python3 scripts/build_bundle.py --rebuild-wasm   # writes dist/bass-synth.html and docs/index.html
python3 scripts/serve.py                         # http://localhost:4173
```

Checks: `node scripts/check_param_meta.mjs` (UI param metadata vs the engine), `python3 scripts/build_bundle.py --check` (docs/index.html is up to date).
