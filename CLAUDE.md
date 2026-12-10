# Rules for this repo

- Rust is the engine. Always. Parameters, ids, tables, labels, ranges, tapers, defaults, readouts, unit conversions, DSP, timing, sequencing, history/undo, asset and preset processing, and UI decisions (what a gesture does, what value a drag gives, what a control shows, what is visible or enabled) live in Rust under crates/ and are tested there.
- JavaScript under web/ is only the web shell: build DOM, forward browser events to Rust exports, draw exactly what Rust returns, and call browser APIs (Web Audio, files, storage, MIDI).
- If the shell needs a value it does not have, add a Rust export with a Rust test. Never compute it in JS, never copy a Rust table into JS.
- The word "engine" never names anything in JS: no JS file, class, function, variable or property. The JS side is the web shell; the object that talks to the audio worklet is `WebAudioHost` (web/src/web-audio.js).
- scripts/check_shell_logic.mjs fails CI on new logic in web/src. Do not add entries to its baseline.
- No third-party product names in code or UI. No test is removed, skipped, ignored or loosened.

## Agent skills

### Issue tracker

GitHub Issues on tessie1993/bass-synth-dyneq. See `.claude/docs/issue-tracker.md`.

### Triage labels

The five default labels: needs-triage, needs-info, ready-for-agent, ready-for-human, wontfix. See `.claude/docs/triage-labels.md`.

### Domain docs

Single-context: `GLOSSARY.md` at the root and ADRs in `.claude/docs/adr/`, created only when a term or decision is settled. See `.claude/docs/domain.md`.
