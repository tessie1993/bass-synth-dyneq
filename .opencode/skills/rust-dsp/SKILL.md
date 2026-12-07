---
name: Rust DSP
description: Rust and DSP conventions for this bass-synth repo - real-time audio rules, zero-dependency policy, testing on the Windows GNU target, and where the Serum 2 references live.
---

# Rust DSP (bass-synth-dyneq)

## Hard constraints
- `crates/dsp` is `#![forbid(unsafe_code)]`; `crates/wasm` is a thin C-ABI shim.
- `crates/dsp` and `crates/wasm` have **zero external dependencies**. Do not add crates there. `crates/formats` uses midly, ruzstd, miniz_oxide, minicbor.
- Real-time audio path: no heap allocation, no locks, no blocking I/O per sample. Preallocate, use fixed arrays, cache per-block coefficients.
- Parameter IDs are shared across Rust (`crates/dsp/src/lib.rs`, `crates/wasm/src/lib.rs`) and JS (`web/src/params.js`). Any id change must be mirrored everywhere; `node scripts/check_param_meta.mjs` must pass (2388 params, 0 mismatches).

## Build and test
- Host has no MSVC linker: run tests with `cargo test --workspace --target x86_64-pc-windows-gnu`.
- Targeted: `cargo test --target x86_64-pc-windows-gnu -p bass-synth-dsp <filter>`.
- WASM bundle: `cargo build --release --target wasm32-unknown-unknown -p bass-synth-wasm` then `python scripts/build_bundle.py` (writes dist/bass-synth.html + docs/index.html); `--check` validates docs/index.html is current.

## Navigation and docs
- Graphify MCP (repository id `tessie1993/bass-synth-dyneq`) for structure: `query_graph`, `graphify_find`, `graphify_node`, `graphify_callers`, `graphify_impact`, `graphify_file_neighbors`, `graphify_tests_for`.
- Context7 `/rust-lang/rust` for Rust std APIs before writing unfamiliar calls.

## Known compiler gotcha
- rustc 1.94.1 ICEs ("broken MIR" in borrowck) on struct-update syntax in closures when the struct has a const-length array field (`osc.rs` `OscParams.gran_rand`). Build a mutable copy instead; a comment in the code explains it.
