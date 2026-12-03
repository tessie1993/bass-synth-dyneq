# Serum 2 Bass Synth + MAutoDynamicEq (Rust/WASM)

Live Web App: **https://tessie1993.github.io/bass-synth-dyneq/**

A Serum 2-inspired hybrid bass synthesizer + MeldaProduction MAutoDynamicEq 7-band dynamic equalizer written in pure Rust (`#![forbid(unsafe_code)]`) and compiled to WebAssembly (`wasm32-unknown-unknown`, zero imports, MVP target).

## Build Locally

```bash
cargo test
python3 scripts/build_bundle.py --rebuild-wasm
python3 scripts/serve.py
```
