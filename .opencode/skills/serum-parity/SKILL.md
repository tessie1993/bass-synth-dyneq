---
name: Serum 2 parity
description: Ground truth for matching Serum 2 behavior - where the references live, measured calibration facts, and the rule to cite evidence before changing synth semantics.
---

# Serum 2 parity

## Rule
Never guess Serum behavior. Find evidence first, state its confidence, then change code. If references disagree, prefer measured audio calibration over marketing copy, and the official-format reverse engineering over forum guesses.

## References on this machine
- `C:\Users\tessi\AppData\Local\Temp\opencode\serum-2` - Serum 2 preset/curve/wavetable file format (docs/SERUM-FILE-FORMAT.md, tools/serumfile.py, fixtures). Source: github.com/cboone/serum-2.
- `C:\Users\tessi\AppData\Local\Temp\opencode\serum-mcp` - docs/PARAMETER_SCHEMA.md (per-parameter confidence), SOUND_DESIGN_REFERENCE.md (statistics from 180 real presets), REAL_SERUM_TESTING.md.
- `C:\Users\tessi\AppData\Local\Temp\opencode\wavetool` - Rust Serum wavetable processor/spectrogram tool.
- Context7 `/btesser/serum2vital` - measured Serum 2 -> Vital calibration (warp, unison detune, FM index, sub phase lock, source ids).
- This repo: `crates/formats/src/preset/map.rs` (Serum preset field mapping) and `crates/formats/fixtures/` (real SerumPreset fixture + expectations).

## Measured calibration facts (serum2vital)
- Bend brightens and drops level (Vital Squeeze); Asym maps to Vital Bend. FM index = amount^0.8; Sync depth = 1.3*amount; PWM direct.
- Unison detune powers: Linear = 0, Exp = 1.5, Inv = ~-2.
- Sub oscillator: no phase knob, phase-locked at note-on, starts at zero and falls for every shape.
- FM/PD/AM/RM sources are selectable (OSC, OSC2, Noise, Sub, Filter 1/2, self-PD), not hard-wired.

## Arp / Clip
- ARP rows select note *positions* from the held chord (0 = lowest), not fixed keys. Shape Pattern opens the custom editor (note events, accents, expression lanes, pitch curves, strum).
- Playback: Mode (Normal/Reverse/Pendulum/random/One Shot/Static), Step Mode (Normal/Chord/New Only/Chord New), Wrap Pitch+Range, Transpose Shift+Range, Offset, Repeats, Gate (can exceed 100%), Chance, Latch, Launch Quant.
- CLIP is a piano roll: 12 slots per bank, notes + velocity + per-note chance + Expression X, loop start/end markers, rate, mono/poly launch, Retrig, Note Gate, KB span/transpose, MIDI trigger octave, pitch glides, record/overdub/extend/quantize.
- ArpClip preset data is `ArpClip0..11` (Pattern mode stores real notes with attributes + expressionEvents); MidiClip0..11 stores clip contents. Our importer currently skips ClipPlayer data.
