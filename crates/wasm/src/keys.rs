//! On-screen keyboard of the page, on the main-thread `SeqHost`: octave, key layout, computer-key map and
//! touch velocity. The page builds the key elements and forwards presses.

use crate::clips::SeqHost;
use bass_synth_dsp::labels::{note_name, NOTE_CLASS};
use bass_synth_dsp::miditools::{scale_mask, SCALE_COUNT};

const OCT_MAX: i32 = 5;
const KEY_COUNTS: [u32; 4] = [13, 25, 37, 49];
const KEY_COUNT_DEFAULT: u32 = 25;
const VELOCITY_FLAT: f32 = 0.88;
const BLACK_W: f64 = 0.64;
const SWING_DIVS: [&str; 7] = ["1/2", "1/4", "1/8", "1/16", "1/32", "1/64", "1/128"];

pub const KEY_ROOT: u32 = 1;
pub const KEY_OFF_SCALE: u32 = 2;
pub const KEY_C: u32 = 4;

/// Computer key codes and their semitone above the keyboard's lowest C: two rows, Z.. and Q...
const CODES: [(&str, i32); 30] = [
    ("KeyZ", 0),
    ("KeyS", 1),
    ("KeyX", 2),
    ("KeyD", 3),
    ("KeyC", 4),
    ("KeyV", 5),
    ("KeyG", 6),
    ("KeyB", 7),
    ("KeyH", 8),
    ("KeyN", 9),
    ("KeyJ", 10),
    ("KeyM", 11),
    ("Comma", 12),
    ("KeyQ", 12),
    ("Digit2", 13),
    ("KeyW", 14),
    ("Digit3", 15),
    ("KeyE", 16),
    ("KeyR", 17),
    ("Digit5", 18),
    ("KeyT", 19),
    ("Digit6", 20),
    ("KeyY", 21),
    ("Digit7", 22),
    ("KeyU", 23),
    ("KeyI", 24),
    ("Digit9", 25),
    ("KeyO", 26),
    ("Digit0", 27),
    ("KeyP", 28),
];

pub(crate) struct KeysHost {
    oct: i32,
}

impl Default for KeysHost {
    fn default() -> Self {
        Self { oct: 1 }
    }
}

impl KeysHost {
    /// MIDI note of the lowest key: octave 1 starts at C1 = 24.
    fn base(&self) -> i32 {
        (self.oct + 1) * 12
    }
}

fn is_black(pc: i32) -> bool {
    matches!(pc, 1 | 3 | 6 | 8 | 10)
}

fn key_count(cur: u32, step: u32) -> u32 {
    match KEY_COUNTS.iter().position(|&k| k == cur) {
        Some(i) => KEY_COUNTS[(i + step as usize) % KEY_COUNTS.len()],
        None => KEY_COUNT_DEFAULT,
    }
}

/// [midi, black, left %, width %, flags] per key; whites share the width, blacks sit on the joins.
fn layout(base: i32, keys: u32, key: i32, scale: usize) -> Vec<[f64; 5]> {
    let notes = base..base + keys as i32;
    let whites = notes.clone().filter(|m| !is_black(m % 12)).count().max(1);
    let w = 100.0 / whites as f64;
    let mask = scale_mask(scale.min(SCALE_COUNT - 1));
    let marked = mask != 0xfff;
    let mut white = 0;
    notes
        .map(|m| {
            let pc = m % 12;
            let rel = (pc - key).rem_euclid(12);
            let mut flags = if pc == 0 { KEY_C } else { 0 };
            if marked && rel == 0 {
                flags |= KEY_ROOT;
            } else if marked && mask & (1 << rel) == 0 {
                flags |= KEY_OFF_SCALE;
            }
            let left = white as f64 * w;
            if is_black(pc) {
                let bw = w * BLACK_W;
                [m as f64, 1.0, left - bw * 0.5, bw, flags as f64]
            } else {
                white += 1;
                [m as f64, 0.0, left, w, flags as f64]
            }
        })
        .collect()
}

fn code_note(base: i32, code: &str) -> i32 {
    CODES.iter().find(|c| c.0 == code).map_or(-1, |c| base + c.1)
}

/// Velocity of a touch at `t` (0 top .. 1 bottom of the key); flat when `sense` is off.
fn velocity(t: f64, sense: bool) -> f32 {
    if !sense || !t.is_finite() {
        return VELOCITY_FLAT;
    }
    0.3 + 0.7 * t.clamp(0.0, 1.0) as f32
}

/// Moves the base octave by `step` (0 reads it); returns the octave.
#[no_mangle]
pub unsafe extern "C" fn kb_octave(h: *mut SeqHost, step: i32) -> u32 {
    let k = &mut (*h).keys;
    k.oct = (k.oct + step).clamp(0, OCT_MAX);
    k.oct as u32
}

/// The key count after `cur` (`step` 1), or `cur` itself when it is one of the sizes (`step` 0).
#[no_mangle]
pub extern "C" fn kb_key_count(_h: *mut SeqHost, cur: u32, step: u32) -> u32 {
    key_count(cur, step)
}

/// Keys as nums [midi, black, left %, width %, flags (1 root, 2 off scale, 4 a C)]*n; returns n.
/// res[0] is the octave span.
#[no_mangle]
pub unsafe extern "C" fn kb_layout(h: *mut SeqHost, keys: u32, key: f32, scale: f32) -> u32 {
    let h = &mut *h;
    let keys = key_count(keys, 0);
    let rows = layout(h.keys.base(), keys, key.round() as i32, scale.round().max(0.0) as usize);
    h.res[0] = ((keys - 1) / 12) as f64;
    h.put_nums(rows.iter().flatten().copied()) / 5
}

/// "note name\tnote class" per key of `kb_layout`.
#[no_mangle]
pub unsafe extern "C" fn kb_names(h: *mut SeqHost, keys: u32) -> u32 {
    let h = &mut *h;
    let base = h.keys.base();
    let rows: Vec<String> = (base..base + key_count(keys, 0) as i32)
        .map(|m| format!("{}\t{}", note_name(m as u8), NOTE_CLASS[m as usize % 12]))
        .collect();
    h.put_text(&rows.join("\n"))
}

/// MIDI note of the computer key whose code is the first `len` bytes of text; -1 when it plays nothing.
#[no_mangle]
pub unsafe extern "C" fn kb_code_note(h: *mut SeqHost, len: u32) -> i32 {
    let h = &mut *h;
    let code = h.text_in(len);
    code_note(h.keys.base(), &code)
}

#[no_mangle]
pub extern "C" fn kb_velocity(_h: *mut SeqHost, t: f64, sense: u32) -> f32 {
    velocity(t, sense != 0)
}

/// Tempo as the tempo sheet sets it: tenths of a BPM.
#[no_mangle]
pub extern "C" fn kb_bpm(_h: *mut SeqHost, v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// Swing division names, one per line.
#[no_mangle]
pub unsafe extern "C" fn kb_swing_divs(h: *mut SeqHost) -> u32 {
    let h = &mut *h;
    h.put_text(&SWING_DIVS.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_octaves_lay_out_fifteen_whites() {
        let rows = layout(24, 25, 0, SCALE_COUNT - 1);
        assert_eq!(rows.len(), 25);
        assert_eq!(rows.iter().filter(|r| r[1] == 0.0).count(), 15);
        let w = 100.0 / 15.0;
        assert_eq!(rows[0], [24.0, 0.0, 0.0, w, KEY_C as f64]);
        assert!((rows[1][2] - (w - w * BLACK_W * 0.5)).abs() < 1e-9);
        assert!((rows[24][2] + rows[24][3] - 100.0).abs() < 1e-9);
    }

    #[test]
    fn a_scale_marks_roots_and_outside_notes() {
        let scale = (0..SCALE_COUNT).find(|&s| scale_mask(s) != 0xfff).unwrap();
        let mask = scale_mask(scale);
        for r in layout(24, 13, 2, scale) {
            let flags = r[4] as u32;
            let rel = (r[0] as i32 - 2).rem_euclid(12);
            assert_eq!(flags & KEY_ROOT != 0, rel == 0);
            assert_eq!(flags & KEY_OFF_SCALE != 0, rel != 0 && mask & (1 << rel) == 0);
        }
        let chromatic = (0..SCALE_COUNT).find(|&s| scale_mask(s) == 0xfff);
        if let Some(s) = chromatic {
            assert!(layout(24, 13, 0, s).iter().all(|r| r[4] as u32 & !KEY_C == 0));
        }
    }

    #[test]
    fn sizes_codes_and_velocity() {
        assert_eq!(key_count(25, 1), 37);
        assert_eq!(key_count(49, 1), 13);
        assert_eq!(key_count(30, 0), 25);
        assert_eq!(code_note(24, "KeyZ"), 24);
        assert_eq!(code_note(24, "KeyQ"), 36);
        assert_eq!(code_note(24, "KeyP"), 52);
        assert_eq!(code_note(24, "KeyA"), -1);
        assert_eq!(velocity(0.5, false), VELOCITY_FLAT);
        assert_eq!(velocity(-1.0, true), 0.3);
        assert!((velocity(2.0, true) - 1.0).abs() < 1e-6);
        assert_eq!(KeysHost::default().base(), 24);
    }
}
