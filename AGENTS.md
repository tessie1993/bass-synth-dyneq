# Agent notes for this repository

- Use the project skills in `.opencode/skills/` when a task matches them: `rust-dsp` (build/test/conventions), `serum-parity` (Serum 2 reference material), `team-workflow` (coordination rules).
- Always navigate with Graphify (repository `tessie1993/bass-synth-dyneq`) before grep/find, and consult Context7 for library docs before writing library code.
- `crates/dsp` is `#![forbid(unsafe_code)]` with zero external dependencies; keep the real-time audio path allocation-free.
- Tests run on the GNU target here: `cargo test --workspace --target x86_64-pc-windows-gnu` (the MSVC linker is not installed).
- Parameter IDs are shared between Rust and `web/src/params.js`; `node scripts/check_param_meta.mjs` must pass after any change.
