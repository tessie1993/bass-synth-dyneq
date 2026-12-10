# Arp and Clip: the manual's ARP and CLIP modules against ours

Research for #89 (map #59). Sources:

- **The manual**: the reference synth's user manual (scratchpad text, not in the repo). Cited as `M:<line>`
  (CLIP chapter M:9047-9916, ARP chapter M:9917-10752, keyboard settings M:10753-10900, file layout M:13714).
- **Our code** at `origin/main` 1a1b91d, cited as `path:line`.
- **The live build** of main on a Pixel 7 viewport (Playwright, 412x915 CSS px). Tap counts start on the
  SOUND page after load. A "scroll" is a vertical swipe of the page; "h-scroll" is a sideways swipe of the
  slot rail.

## How the manual divides the work

- **CLIP** (M:9047) is a player of MIDI clips. A **clip bank** holds **12 clip slots** (M:9597). Each slot is a
  piano-roll note list plus its own **clip settings** (length, KB SPAN, transpose, mode, rate, launch quant,
  retrig, velo trig, note gate; M:9525-9595). Bank-wide **GLOBAL** settings: bank menu (load / Init / Save,
  `*` when modified), TRIGGER MODE mono/poly, EDIT ALL (M:9059-9180). Module menu: Lock Module, MIDI input
  trigger octave (M:9833). Clips can carry macro automation (M:9847).
- **ARP** (M:9917) transforms held notes. An **arp bank** holds **12 arp slots** (M:10625), each a full arp
  setting: PATTERN (shape, rate BPM/Hz, trip, dot; M:10102), optional custom **pattern editor** with its own
  settings pane and graph with accent / strum / automation lanes (M:10136-10355), TRANSPOSE (shift, range,
  range shape; M:10356), PLAYBACK (latch, thru, offset, repeats, gate, chance + Pre; M:10552), RETRIGGER
  (M:10590), VELOCITY (M:10600). GLOBAL: bank menu, LAUNCH QUANT, EDIT ALL (M:9970-10100).
- **Chain**: CLIP output feeds the ARP; both are conformed by the one global keyboard KEY / SCALE /
  TRANSPOSE / SWING (M:10753-10870). MIDI OUT picks Off / Clip Player / On (M:9753, M:10735).
- **Slots and banks** are symmetric for both modules: 12 slots, play button per slot, right-click slot menu
  (rename / copy / paste / erase, plus "Set as Preview Clip" for clips and "Show Pattern Names" for arps),
  a 12-key launch keyboard usable from any page (M:9664, M:10689), banks stored as files (M:13714).

Ours follows the same split in the engine (`crates/dsp/src/seqbank.rs:1-12`: 12 slots per kind, banks,
clipboard). The shell adds a second level of navigation (see "Navigation" below).

## Feature table

Legend: **present** (matches), **partial**, **wrong** (exists but behaves or reads differently), **missing**,
**orphan** (Rust exists, no UI reaches it).

### CLIP

| Manual feature | Ours | Evidence | Phone taps |
|---|---|---|---|
| 12 clip slots, select / play / stop per slot (M:9597, M:9647) | present | `seqbank.rs:9`; rail with ▶ per slot. Only slots 1-3 fit on screen, 4-12 need h-scroll | PLAY, CLIP = 2 to see; +1 play (+h-scroll past slot 3) |
| Bank menu: factory banks, Init, Save, `*` modified (M:9111-9180) | present | 19 factory clip banks + Init + Save + Delete in one select (`Basslines *` shown) | 2 + BANK + select + option = 5 |
| Slot menu: rename, copy, paste, erase (M:9597) | present | `ui-clip.js:1068-1083` behind BANK | 2 + BANK + op = 4 (rename also a browser prompt) |
| Set as Preview Clip (M:9632) | orphan | `seqbank.rs:311` stores `preview`; no shell control sets it, the preset browser never plays it | n/a |
| TRIGGER MODE mono/poly (M:9087) | present | `seq_rack.rs:1`; select in clip settings PLAYBACK pane | 2 + CLIP + scroll + select = 4+ |
| EDIT ALL (M:9087) | present | `ui-clip.js:201` | 2 + CLIP = 3+1 |
| Piano roll: add (double-click), drag-select, move, resize (M:9184-9230) | partial | `roll.rs`: DRAW / SELECT / ERASE tools instead of double-click; touch-tuned hit zones (`roll.rs:72-84`). Roll is ~6 rows tall on phone | 2, then tap |
| Time-range select, cut / copy / paste notes (M:9218) | missing | `roll.rs:349-352` key ops have no cut/copy/paste; DUP only | - |
| Arrow-key moves, Shift-arrows octave / length (M:9240) | present | `roll.rs:349-416`; on phone as ◀ ▶ ▲ ▼ OCT± LEN± VEL± DUP ALL DEL bar when notes are selected | select + 1 |
| Note ops: chop, conform to scale, legato, mute, quantize, reverse, scale time 50/200%, double / halve entire clip (M:9270-9322) | partial | mute: long-press menu (`roll.rs:1401`). Legato, quantise, reverse, fold-to-scale, double/halve time live as MIDI TOOLS (`miditools.rs:74-93`) that act on the whole clip or selection via a separate panel. No chop, no "double entire clip" (copy + double length) | TOOLS + tool select + APPLY + KEEP = 4+ |
| Delete note by double-click (M:9322) | partial | DRAW tool: tap a note removes it on touch (`ui-clip.js:259`) | 1 |
| Audition toggle (headphones; off by default) (M:9324) | wrong | always auditions when the clip is stopped; the rule is computed in JS (`ui-clip.js:649-651`), against CLAUDE.md | - |
| Grid size, drag or menu (M:9340) | present | 8 snaps incl. triplets (`roll.rs:27-36`), ◀ select ▶ | 1-2 |
| Zoom: button, modifier-drag, marquee, wheel (M:9365-9410) | partial | TIME± ROWS± FIT buttons + pinch (`roll.rs:1295-1349`) + Ctrl-wheel. No marquee zoom | 1 per step |
| Fold to used notes, and to scale (M:9424-9475) | present | FOLD (`roll.rs:462`); scale rows from the MIDI-tools key/scale, not the keyboard's | 1 |
| Clip end flag, start flag, start-offset marker on the ruler; marker menu Wrap Clip to Begin Here / Quantize (M:9477-9524) | wrong | ruler drag sets the clip length with no visible flag (`roll.rs:910-912`, `roll.rs:1039-1046`). Loop start / loop end / offset are +/- steppers in clip settings, not drawn on the roll. No "wrap to begin" | 3 + scroll + n taps of +/- |
| Clip settings: LENGTH, KB SPAN (mono/poly/offset/off), TRANS, MODE (random family, static), slice TIME, RATE, LAUNCH QUANT, RETRIG, VELO TRIG, NOTE GATE (M:9525-9595) | present | `clip.rs:171-197`; all in the CLIP sheet. KB SPAN / TRANS / VELO TRIG / NOTE GATE sit in a folded KEYBOARD pane | 3 (+scroll +1 for KEYBOARD fields) |
| Clip length in bars.beats.16ths, any length (M:9535) | partial | `clip.rs:7-9`: max 4 bars (64 16ths) and 60 notes per clip (`13/60` counter) | - |
| CLIP keyboard: 12 keys launch slots from any page (M:9664) | partial | keyboard bar has one ▶ for the selected clip (`ui-keyboard.js:376`); MIDI trigger octave exists (`seqbank.rs:18`) | 1 (selected clip only) |
| Record a performance: OVERDUB / EXTEND, metronome, commit / undo take (M:9695-9752) | missing | PLAY > REC is audio record / bounce / MIDI export, not clip recording | - |
| MIDI OUT Off / Clip Player / On (M:9753) | missing | no Web MIDI output; only .mid file export (two buttons: clip sheet EXPORT and REC page EXPORT CLIP → MIDI) | - |
| Module menu: Lock Module (M:9833) | missing | no control found | - |
| Module menu: MIDI input trigger octave (M:9833) | present | `CLIP_TRIG_OCTAVE` select in PLAYBACK pane | 4+ |
| Macro automation lanes in a clip, recorded from knob moves (M:9847-9916) | orphan | Rust: `crates/wasm/src/lanes.rs` (`seq_clip_lane_points/set/record/curve`), `seqbank.rs:825-846`. No shell call reaches them; the lane picker asks for `roll_lanes` / `roll_lane` (`ui-clip.js:992-1003`), which no Rust export provides, so it is always hidden | unreachable |

### ARP

| Manual feature | Ours | Evidence | Phone taps |
|---|---|---|---|
| 12 arp slots, select / play (M:10625, M:10672) | present | `ui-arp.js:24-35`; name + rate in each slot | PLAY, ARP = 2; +1 |
| Bank menu, Init, Save, `*` (M:9990-10100) | present | `ui-arp.js:24-25`, `ui-arp.js:212-216` (`fillBankSel`) | 2 + BANK + select + option = 5 |
| Slot menu: rename / copy / paste / erase pattern (M:10645) | present | `ui-arp.js:37-55` | 4 |
| Show Pattern Names (M:10663) | n/a | names always shown | - |
| LAUNCH QUANT, EDIT ALL (M:9990) | present | folded LAUNCH pane (`ui-arp.js:184-193`) | 2 + scroll + LAUNCH + 1 = 4+ |
| SHAPE: 18 shapes + Pattern (M:10102) | present | `arp.rs:14-35` (+ an extra "As Played") | 2 + select + option = 4 |
| RATE BPM / Hz, TRIP, DOT (M:10102) | present | `ui-arp.js:76-93` | 3 |
| Pattern editor shown only for SHAPE = Pattern (M:10136) | wrong | the graph hides for other shapes (`ui-arp.js:271`) but PATTERN LENGTH / MODE / TIME / STEP MODE / WRAP / PITCH / RANGE always show in the PATTERN pane, where they do nothing unless SHAPE is Pattern (dropped in by `dropIns`, `ui-arp.js:198`). Their labels sit under the fields, unlike every other pane | - |
| Pattern settings: LENGTH, MODE (8), TIME, STEP MODE (4), WRAP, PITCH, RANGE (M:10212-10260) | present | `arp.rs:208-228`, menus match | 3-4 |
| Pattern presets: load / Init / save / rename pattern (M:10150-10310) | missing | no pattern-preset menu; only whole slots via bank | - |
| Graph: double-click add, drag move / resize (M:10311-10340) | present | `arp_graph.rs:106-180`; double-tap works on touch (tested) | 2 + SHAPE Pattern (2) + 2 taps |
| Graph grid size, scroll, marquee select, copy / paste (M:10311-10340) | missing | `arp_graph.rs:10` fixed 16th grid, rows auto-fit; no selection or clipboard; no row (step-number) labels drawn | - |
| Accent lane (M:10341) | partial | accent toggle needs Alt + double-click (`arp_graph.rs:159-163`): impossible on a phone. ACCENT amount knob is in the MORE pane | unreachable on phone |
| Strum lane, automation lanes (M:10341-10355) | orphan | Rust: `PatAuto { vel, strum }` (`arp.rs:119-156`), 3 lanes with gate / chance / pitch / macro targets (`arp.rs:158-206`), exports `seq_arp_lane_steps / seq_arp_lane_step_set` (`lanes.rs`). The shell builds an empty `sq-arp-lanes` host and never fills it (`ui-arp.js:63`, `ui-arp.js:313`) | unreachable |
| TRANSPOSE: SHIFT, RANGE, RANGE SHAPE (18) (M:10356-10550) | present | `ui-arp.js:129-133`, folded pane | 2 + scroll + 1 + edit |
| PLAYBACK: LATCH, THRU, OFFSET, REPEATS, GATE, CHANCE, Pre (M:10552-10588) | present | `ui-arp.js:136-156` | 2 + scroll + 1 |
| CC64 sustain drives LATCH while arp is on (M:10585) | missing (not found) | no CC64-to-latch path found in `arp.rs` / `lib.rs` | - |
| RETRIGGER: LAUNCH, RATE + value, NOTE, FIRST (M:10590) | present | `ui-arp.js:160-168`, folded | 2 + scroll + 1 |
| VELOCITY: ON, RETRIG, DECAY, TARGET (M:10600) | present | `ui-arp.js:171-178`, folded | 2 + scroll + 1 |
| ARP keyboard: 12 keys launch arp slots (M:10689) | partial | keyboard-bar ARP button toggles the arp on/off only | 1 |
| MIDI OUT (M:10735) | missing | as CLIP | - |
| Lock Module, trigger octave (M:10753) | partial | trigger octave in MORE (`ARP_TRIG_OCTAVE`); no lock | 2 + scroll + MORE + 1 |
| Note range of the arp (keyboard OSC MAPPING, M:10872) | present (moved) | KEY LOW / HIGH in MORE, VELOCITY LOW / HIGH in VELOCITY (`arp.rs:408-411`) | 4+ |

### Shared keyboard settings

| Manual feature | Ours | Evidence | Phone taps |
|---|---|---|---|
| One KEY / SCALE conforming MIDI in, clip out and arp out (M:10817) | wrong | conform exists (`lib.rs:1607`, `lib.rs:2483`, `seq_rack.rs:310`) from keyboard KEY / SCALE (`ui-keyboard.js:221-247`), but the clip page has a second, separate KEY / SCALE in MIDI TOOLS (bank `clip_key` / `clip_scale`, `crates/wasm/src/clips.rs:356-373`) that drives FOLD rows and the generators. Two keys disagree (e.g. MIDI TOOLS shows A Minor while the keyboard is off) | keyboard gear + 1; tools 3 |
| SWING (M:10843) | present | keyboard bar SWING (`ui-keyboard.js:290`) | gear + 1 |
| Keyboard TRANSPOSE ±24 (M:10790) | present | keyboard bar | gear + 1 |

## Navigation on a phone (measured)

- PLAY opens a sub-tab bar ARP / CLIP / REC, and inside it a second bar CLIP / ARP (each with an enable
  LED) / CLIP LIB / fold chevron (`ui-seq.js:253-271`). The two CLIP / ARP rows sit 64 px apart and do the
  same thing except the LEDs.
- CLIP page above the keyboard: slot rail (3 of 12 visible), roll (412x200, about 6 note rows), then four
  rows of buttons: tools + UNDO/REDO, grid + BIG, TIME±/ROWS±/FIT/FOLD, CLIP/TOOLS. Settings and MIDI tools
  open as a sheet that covers the roll.
- ARP page: slot rail then a 1462 px scroll of panes; five of seven panes start folded.
- Ruler gesture: dragging the ruler left from the right edge set LENGTH 1.0.0 → 0.0.1 (one 16th) in one
  swipe; the view then fits that 16th (looks like a zoom in), TIME± go disabled, and dragging right cannot
  grow it back because the ruler now spans only the new length. Recovery is UNDO or LENGTH + in the sheet.
  Notes past the end stay in the clip (`13/60`) but are hidden. The manual's equivalent is a visible end
  flag (M:9477).

## Our controls with no manual counterpart (candidates to cut or fold away)

1. **MIDI TOOLS** panel: 19 generators / randomisers / transforms with KEY, SCALE, TOOL, per-tool params,
   SEED, APPLY / RE-ROLL / KEEP / REVERT (`miditools.rs:74-93`, `ui-clip.js:809-905`). Keep only the four
   that are manual note ops (legato, quantise, reverse, double/halve time) as plain selection ops; cut the
   rest or move them out of the clip page.
2. **The second KEY / SCALE** in MIDI TOOLS (above): merge into the keyboard KEY / SCALE.
3. **Duplicate CLIP / ARP tab row** with LEDs under the PLAY sub-tabs (`ui-seq.js:253-271`).
4. **Old arp step lane** (ON / TIE / REST, ratchet, per-step vel / gate / transpose; `arp.rs:288-368`,
   param 3500 "Arp Lane On" in `param_meta.rs:1066`, shown in MORE via `dropIns`). Pre-slot legacy kept for old
   patches; no manual counterpart.
5. **"As Played"** shape (`arp.rs:32`) and legacy mode / rate_div / octaves (`arp.rs:402-404`).
6. **FEEL** select (straight / triplet / dotted) and the 0.25x-4x RATE list for clips (`clip.rs:15`,
   `clip.rs:197`): the manual has one RATE.
7. **LOOP START / LOOP END** as separate steppers (the manual uses the start / end flags; there is no third
   loop region).
8. **BIG**, **TIME− / TIME+ / ROWS− / ROWS+** button row: pinch and FIT already cover it; four buttons for
   zoom on a 412 px screen.
9. **GESTURES** help pane in the settings sheet (`ui-clip.js:256-269`).
10. **IMPORT / EXPORT / CLEAR** in the clip sheet plus **EXPORT CLIP → MIDI** on the REC page: same export
    twice.
11. **Note counter `13/60`** and the 60-note / 4-bar caps themselves (engine limits, not manual features).

## Top gaps (ranked for the spec)

1. Ruler drag silently shortens the clip; no visible start / end flags or offset marker on the roll.
2. No MIDI recording into a clip (OVERDUB / EXTEND / commit).
3. Clip macro lanes and arp strum / automation lanes are built in Rust but unreachable (shell asks for
   exports that do not exist).
4. Arp accent needs Alt: no phone path; arp graph has no step labels, grid size, selection or copy / paste.
5. Two KEY / SCALE settings that disagree; the manual has one.
6. Piano roll lacks cut / copy / paste, time-range select, chop and "double entire clip"; manual note ops are
   buried in MIDI TOOLS.
7. ARP pattern settings show for every shape though they only act on SHAPE = Pattern; five of seven arp
   panes start folded, 1462 px scroll.
8. No slot-launch keyboard (12 keys) for clip or arp from other pages; no MIDI OUT; no Lock Module; no
   preview clip control; clips capped at 4 bars / 60 notes.
