# Phone UX: where every feature lives on a phone, and what is cut off

Research for #73 (map #59). Sources:

- **The live build** of `origin/main` 1a1b91d, driven with Playwright (Chromium, touch + mobile emulation) at
  **390x844 portrait** (the ticket's size), **412x915 portrait** (Pixel 7) and **915x412 landscape**. Every
  page, tab, sheet and folded card listed below was opened by script. For each state the script recorded, per
  interactive element (`button`, `select`, `input`, `role=button|tab|slider`, `canvas`): its box, whether it
  is under 44x44 CSS px, whether its text overflows, whether it pokes past the viewport, which element
  `elementFromPoint` returns at its centre (overlap), and whether any reachable scroll position puts it fully
  inside the usable band (below the sticky header, above the keyboard dock, clear of the floating MOD button).
  Screenshots are in the session scratchpad only (`pux/shots/`, named below), not committed.
- **Our code** at the same commit, cited as `path:line`.
- **The manual** (reference synth user manual, scratchpad text) only for the list of feature areas.

Not repeated here: ARP / CLIP feature gaps and their phone tap counts (see `docs/research/arp-clip.md` on
`research/arp-clip`), and which panels should get drag handles, sizes or per-device layouts (#94).

## The phone shell in one picture

Portrait (390x844), from top to bottom (`portrait-sound-sub.png`):

| Band | y (px) | Height | Notes |
|---|---|---|---|
| Header, sticky: LED, ◀ preset ▶, ↶ ↷, ⋯ | 0-44 | 44 | |
| Mode tabs SPLIT / SYNTH / DYNAMIC EQ, sticky | 53-81 | 28 | 28 px tall (`web/styles/app.css:4771`) |
| Sub-tabs of the group (OSC / MIX, ...) | 89-133 | 44 | scrolls away |
| Page tab row (SUB A B C NOISE F1 F2 ROUTE, LFO 1-6, ...) | 138-182 | 44 | |
| **Page content** | 183-612 | ~430 | |
| Floating MOD button (mod tray tab) | 618-662, x 328-384 | 44 | sits over content, always |
| Keyboard dock: toolbar + wheels + 13 keys | 668-800 | 132 | fixed; can be hidden (⌸▾) |
| Group bar SOUND / MOD / FX / PLAY / GLOBAL | 800-844 | 44 | fixed |

Usable band is y 89-668 (69 % of the screen); after the two tab rows the first screen shows ~430 px of controls.
Pixel 7 is the same layout, 22 px wider (band 89-663).

Landscape (915x412) is a different shell (`landscape-OSC.png`): one sticky row with ◀ preset ▶ ↶ ↷, nine page
tabs OSC MIX FX MATRIX GLOBAL ARP CLIP DYN EQ REC, and ⋯. No group bar, no SPLIT / SYNTH / DYNAMIC EQ tabs, no
ENV / LFO tab: the ENV / LFO panel is appended below MIX, FX, MATRIX, GLOBAL, ARP, CLIP and REC (not OSC or
DYN EQ). The keyboard starts hidden (a 45 px bar: ⌸▴ ▶ 128); shown, it takes 132 px and the content band is
y 44-280 (**236 px**, 57 %). The MOD button moves to the bottom-left corner.

Navigation is decided in JS: the group table `NAV_GROUPS` and the "tap the active group again to go to its
next sub-tab" rule live in `web/src/main.js:452-478`, against CLAUDE.md ("what a gesture does ... lives in
Rust").

## Feature map (portrait 390x844)

Taps count from launch (SOUND > OSC > SUB, keyboard shown). "scroll" = vertical swipe; "h-scroll" = sideways
swipe of a strip. Landscape column: the page tab to tap (1 tap) unless noted.

| Manual area | Where on the phone | Taps | Landscape | Problems found |
|---|---|---|---|---|
| Load preset, prev / next | header name → PRESETS sheet; ◀ ▶ | 2; 1 | same; name truncated "FLOOR..." | sheet: stars 16x18, folder chevrons 20x8 / 20x26, search 32 px tall, sort headers 27 px (`portrait-ov-preset-browser.png`); landscape uses a 3-column desktop browser with 26 px rows (`landscape-ov-preset-browser.png`) |
| Save / init / import / export patch, panic | ⋯ → Menu sheet | 2 | same | none (all ≥44) (`portrait-ov-menu.png`) |
| Undo / redo | header ↶ ↷ | 1 | same | none |
| Main output volume | ⋯ sheet MAIN slider; GLOBAL > MASTER MAIN | 1-2 | same | two places |
| Sub oscillator | SOUND > OSC > SUB (default page) | 0 | OSC | none |
| Osc A / B / C: enable, mode, route, source browser, 3D view | tab A / B / C | 1, +1 per control | OSC, then A / B / C | LEVEL knob ends under the MOD button at the end of the page's inner scroll (`portrait-sound-a-s1.png`); page scrolls inside the doc, which itself scrolls 53 px (nested scroll) |
| Pitch (OCT, SEM, FIN, CRS), unison, WT POS, warp, pan, level | same page, below the fold | 1 + scroll | same | knobs start at y 599; WARP selects and PAN / LEVEL need inner scroll; unison SET sheet has no close button and its labels touch the screen edge (`portrait-ov-unison-set.png`) |
| Sample / Granular / Spectral / Multisample modes | mode select on Osc page | 2 | same | LOOP select, REV, KEY, SYNC, ROOT, WINDOW, FILTER, SMOOTH and multisample ENVELOPE are 28 px tall; SYNC sits under the MOD button at first view; IMPORT WT / EDIT WT stay shown in every mode (`portrait-osc-mode-*.png`) |
| Wavetable editor | Osc page EDIT WT | 2 | same | full-screen sheet ~1450 px tall; DONE only at the very bottom, no close at the top; X / Y grid steppers 44x40 (`portrait-ov-wt-editor-top.png`, `portrait-ov-wt-editor.png`) |
| Wavetable import | Osc page IMPORT WT / SAMPLE | 2 | same | source browser pack chips cut at the right edge (h-scroll) |
| Noise | tab NOISE | 1 | OSC > NOISE | none |
| Filter 1 / 2: type, presets, knobs, CLEAN | tab F1 / F2 | 1 | OSC > F1 / F2 | CLEAN (drive mode) is under the MOD button at the end of the inner scroll, never fully clear (`portrait-sound-f1-s1.png`) |
| Filter routing | tab ROUTE | 1 | OSC > ROUTE | landscape: "Filter 1 → Filter 2" button under the MOD button |
| Mixer (levels, pans, bus sends, buses, direct out) | SOUND > MIX, or tap SOUND again | 1 | MIX | 3 of 5 strips fit; OSC C / NOISE need h-scroll, 4th strip cut mid-control; send knobs labelled only "1" / "2"; fader dB ticks ~9 px text; MOD button covers the OSC B level readout (`portrait-sound-mix.png`) |
| FX rack (MAIN, BUS 1, BUS 2), add / reorder / bypass modules, rack presets | FX | 1, +1 bus, +2 add | FX | module list shown twice (reorder list with ≡ / power / ×, then a card per module); module header's fold chevron is 16 px past the right edge (`Fold Compressor` at x 362, w 44) (`portrait-fx-comp-1.png`); card summaries truncated ("ON · FREQ 80.0H...") |
| FX output (MONO <, BAND X) | FX, bottom card | 1 + scroll | FX | duplicates GLOBAL > MASTER MONO < |
| Envelopes ENV 1-4 | MOD (default ENV / LFO) | 1 (+1 per ENV) | ENV / LFO panel under MIX / FX / MATRIX / GLOBAL / ARP / CLIP / REC, ~500 px scroll | at 390x844 all eight ENV knobs are on the first screen; in landscape they are below the fold on every page |
| LFOs 1-10, LFO editor, rate / sync / mode | MOD, scroll ~400 | 1 + scroll (+1 per LFO) | same panel | tab strip shows 3.5 of 6 LFOs (LFO 4-6 h-scroll, under the LFO SCALE knob); count badges clipped by the strip top; LFO 7-10 tabs stay hidden until LFO 6+ is used (`web/src/ui-lfo.js:137`); LFO SCALE label under the MOD button (`portrait-mod-envlfo.png`, `crop-badges.png`) |
| Macros 1-8 | MOD, MACROS card (folded) | 2 | same panel | card summary truncated |
| Mod matrix | MOD > MATRIX (or tap MOD twice) | 2 | MATRIX | portrait rows fine (all ≥44); landscape rows are 30 px tall: curve, amount, output, aux curve controls 32x30 / 113x30 / 141x30 |
| Drag-to-modulate sources | MOD button → tray strip | 1 + h-scroll | same | one strip of 80 sources, 6688 px wide in a 314 px window (~21 swipes from ENV 1 to Filter 2); no grouping |
| Voicing (mono, legato, glide, poly, steal) | GLOBAL (open); keyboard ⚙ VOICING; ENV / LFO VOICING card | 1 | GLOBAL | three places for the same switches |
| Voice control / unison, tuning | GLOBAL, folded cards | 2 | GLOBAL | TUNING also in keyboard ⚙; card summaries truncated |
| Keyboard: transpose, key, scale, tuning file, swing | keyboard ⚙ sheet | 1 | same | SWING stepper breaks across two lines (− on the tuning row, OFF and + on the next); tuning file button truncated "12..." in 44 px (`portrait-ov-kb-gear.png`) |
| Octave, play clip, arp on, tempo | keyboard toolbar | 1 | same (hidden keyboard keeps ▶ and 128) | black keys 23x49, white 36x82; mod-wheel assign badge 44x16 with a "1" bubble over its MOD label |
| Clip, arp, rec / bounce / MIDI export | PLAY (opens CLIP), ARP, REC | 1-2 | ARP / CLIP / REC | see `arp-clip.md`; here: slot names truncated ("Root ...", "Swin..."), slot 4+ cut at the right edge; BIG roll puts the velocity lane end under the MOD button (`portrait-ov-clip-big.png`) |
| Dynamic EQ | DYNAMIC EQ mode tab, or FX > DYN EQ, or FX output DYNAMIC EQ → | 1-2 | DYN EQ | band chips 1-5 fit, 6-7 h-scroll; eight folded cards, one open at a time |
| Split view | SPLIT mode tab | 1 | not offered | on a phone SPLIT is GLOBAL + Dynamic EQ stacked in one 2267 px scroll, and the group bar lights GLOBAL (`portrait-mode-split*.png`) |
| Hide / show keyboard | ⌸▾ in the dock | 1 | ⌸▴ | none |

## Problems by kind

### Covered by the floating MOD button

The button is fixed at x 328-384, y 618-662 in portrait (bottom-left, x 6-62, in landscape), above content but
below sheets. Pages that scroll the document can move content out from under it; pages that scroll inside a
fixed box (the SOUND book pages) cannot, so their last row stays under it:

- Osc A / B / C LEVEL knob (and its readout) at the end of the page.
- Filter 1 / 2 CLEAN button: never fully clear at any scroll.
- Landscape ROUTE: "Filter 1 → Filter 2" button.
- At rest (before scrolling) it also covers: RAND knob value (Osc), LEVEL label (Filter), OSC B level
  readout (MIX), LFO SCALE label and the LFO MONO button (ENV / LFO), Slope select (DYN EQ band), SYNC
  (Sample modes), the FX output meter, the clip velocity lane in BIG mode, Unfold VOICE CONTROL (GLOBAL).

### Cut off at the screen edge (no scroll reaches it)

- FX module header fold chevron (all modules): 28 of 44 px visible.
- MIX 4th source strip, slot 4 of ARP / CLIP rails, LFO 4 tab, DYN EQ band 6, source-browser and clip-library
  filter chips: cut mid-control, reachable only by h-scroll that nothing hints at except a fade.
- Keyboard ⚙ SWING stepper wraps, splitting − from OFF / +.

### Touch targets under 44 px (portrait unless noted)

- SPLIT / SYNTH / DYNAMIC EQ mode tabs: 124x28 (`web/styles/app.css:4771`), on every page.
- Knob label menus (tap the label): 23-69 x 24; typed-value targets 16 px tall; mod depth handles 12x12.
- Sample-mode row (LOOP, REV, KEY, SYNC, ROOT, WINDOW, FILTER, SMOOTH, ENVELOPE): 28 px tall.
- Preset browser: rating stars 16x18, folder chevrons 20x8, 36x36 menu / prev / next, 32 px inputs.
- Keyboard: black keys 23x49, white keys 36 wide; mod-wheel assign badge 44x16; landscape pitch-bend
  range steppers 30x22.
- Landscape matrix rows 30 px tall.
- Canvas handles: curve points use an 18 px touch radius (`crates/dsp/src/curve_edit.rs:14-15`, 36 px
  across); piano-roll rows are ~18 px at default zoom with 6 px touch padding (`crates/dsp/src/roll.rs:73-78`).
  Only the REC view uses a 44 px constant (`crates/rec/src/view.rs:133`).

### Text truncation

Preset name in landscape ("FLOOR..."), clip / arp slot names, folded-card summaries (MACROS, VOICE CONTROL,
BUSES & OUTPUTS, DYN EQ GLOBAL / OUTPUT, DYNAMICS), FX module summaries, tuning-file button, FACTORY RACKS
(landscape). Knob labels report a 4 px overflow from letter-spacing but render whole: not a problem.

### Hidden or duplicated

- LFO 7-10 editors appear only after LFO 6 or above is in use; the MOD tray already lists LFO 1-10 and their
  Y outputs.
- One feature, several homes: voicing (3), tuning (2), BPM (keyboard 128 and GLOBAL MASTER), MONO < (GLOBAL and
  FX output), Dynamic EQ (mode tab, FX > DYN EQ, FX output button, SPLIT), main volume (⋯ sheet and GLOBAL).
- No horizontal document overflow on any page at any of the three sizes.

### Unreachable

No control was found that no scroll position or tap path can reach in portrait. Landscape loses SPLIT (by
design of the landscape shell) and has no ENV / LFO tab (the panel is reachable by scrolling other pages).

## Top 10 for the phone-UX spec (ranked)

1. **MOD button sits over content**: Osc LEVEL and Filter CLEAN are never clear of it; many labels and
   readouts sit under it at rest. Needs a reserved slot (dock toolbar or header) instead of a float.
2. **Content band is small**: 69 % of a portrait screen and 236 px (57 %) in landscape with the keyboard;
   two tab rows plus 28 px mode tabs eat ~120 px before any control. (Sizes and folding belong to #94.)
3. **SOUND pages scroll inside a box inside a scrolling page** (inner 477 px box + 53 px document scroll),
   which is why the MOD button and the keyboard can trap the last row.
4. **FX module header overflows**: the fold chevron is cut off on every module card; the module list is
   shown twice (reorder list and cards).
5. **MOD tray is one 6688 px strip of 80 sources** with no grouping; Osc / Filter sources are ~21 swipes away.
6. **Keyboard ⚙ sheet SWING stepper breaks across rows**; tuning-file name truncated.
7. **Sub-44 px targets that are used often**: mode tabs (28), sample-mode row (28), knob label menus (24),
   preset-browser stars and folders, landscape matrix rows (30), curve points (36), roll rows (~18).
8. **Hidden-by-h-scroll content with no hint**: MIX strips 4-5, LFO tabs 4-6 (also under a knob),
   slots 4-12, DYN EQ bands 6-7, filter chips.
9. **Landscape is a squeezed desktop**: no group bar, nine 64 px tabs, ENV / LFO only by scrolling other
   pages, desktop preset browser with 26 px rows, truncated preset name.
10. **Same control in several places** (voicing ×3, tuning ×2, BPM ×2, MONO < ×2, Dynamic EQ ×4) and SPLIT
    on a phone is just GLOBAL + EQ stacked; also the nav table and the tap-again rule live in JS
    (`web/src/main.js:452-478`) instead of Rust.

The ticket's three examples: the MOD button covering values is confirmed (1); the lower ENV knobs are on
the first screen at 390x844 but below the fold in landscape (2, 9); no SUB badge overlapping its label was
found on current main, but the mod-wheel "1" bubble overlaps its MOD label and the LFO count badges are
clipped by their strip.
