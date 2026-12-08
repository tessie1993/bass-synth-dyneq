//! Note names (C3 = MIDI 60, A3 = 440 Hz) in file names and in the cycle-length field, and the
//! cycle length a note or a typed number stands for.

use alloc::format;
use alloc::string::String;

const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
/// Sample rate the note-name cycle lengths assume.
pub const NOTE_RATE: f64 = 44_100.0;
/// Shortest and longest typed cycle length.
pub const MIN_SPLIT: usize = 32;
pub const MAX_SPLIT: usize = 9999;

pub fn hz(midi: f64) -> f64 {
    440.0 * ((midi - 69.0) / 12.0).exp2()
}

pub fn midi_of(hz: f64) -> f64 {
    69.0 + 12.0 * (hz / 440.0).log2()
}

/// "C#2", "Eb3", "a-1" -> MIDI note (C3 = 60); None for anything else or out of 0..=127.
pub fn parse_note(s: &str) -> Option<u8> {
    let mut chars = s.trim().chars().peekable();
    let letter = chars.next()?.to_ascii_uppercase();
    let base: i32 = match letter {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let mut semi = base;
    match chars.peek() {
        Some('#') | Some('\u{266f}') => {
            semi += 1;
            chars.next();
        }
        Some('b') | Some('\u{266d}') => {
            semi -= 1;
            chars.next();
        }
        _ => {}
    }
    let rest: String = chars.collect();
    let (neg, digits) = match rest.strip_prefix('-') {
        Some(d) => (true, d),
        None => (false, rest.as_str()),
    };
    if digits.is_empty() || digits.len() > 1 || !digits.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let oct: i32 = digits.parse().ok()?;
    let oct = if neg { -oct } else { oct };
    let n = (oct + 2) * 12 + semi;
    (0..=127).contains(&n).then_some(n as u8)
}

/// Root note at the end of a file name, after a space or underscore ("Morning Bass F2.flac").
pub fn root_from_name(path: &str) -> Option<u8> {
    let base = path.rsplit(['/', '\\']).next().unwrap_or("");
    let stem = base.rsplit_once('.').map_or(base, |(s, _)| s);
    let (_, last) = stem.trim_end().rsplit_once([' ', '_'])?;
    parse_note(last)
}

pub fn note_name(midi: u8) -> String {
    format!("{}{}", NAMES[(midi % 12) as usize], midi as i32 / 12 - 2)
}

/// Samples per cycle at 44.1 kHz for a note.
pub fn note_samples(midi: u8) -> f64 {
    NOTE_RATE / hz(midi as f64)
}

/// The cycle-length field: a one to four digit number of samples (32..=9999) or a note name, which
/// gives the nearest whole number of samples at 44.1 kHz.
pub fn parse_split(text: &str) -> Option<usize> {
    let t = text.trim();
    if !t.is_empty() && t.len() <= 4 && t.bytes().all(|c| c.is_ascii_digit()) {
        let n: usize = t.parse().ok()?;
        return (MIN_SPLIT..=MAX_SPLIT).contains(&n).then_some(n);
    }
    let n = note_samples(parse_note(t)?).round() as usize;
    (MIN_SPLIT..=MAX_SPLIT).contains(&n).then_some(n)
}

/// "2048 samples per cycle (21.5 Hz at 44.1 kHz, F-1 -23 cents)".
pub fn split_label(samples: usize) -> String {
    let f = NOTE_RATE / samples.max(1) as f64;
    let m = midi_of(f);
    let near = m.round().clamp(0.0, 127.0);
    let cents = ((m - near) * 100.0).round() as i32;
    let sign = if cents >= 0 { "+" } else { "" };
    format!(
        "{} samples per cycle ({:.1} Hz at 44.1 kHz, {} {}{} cents)",
        samples,
        f,
        note_name(near as u8),
        sign,
        cents
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_names_follow_c3_is_60() {
        assert_eq!(parse_note("C3"), Some(60));
        assert_eq!(parse_note("A3"), Some(69));
        assert_eq!(parse_note("Eb3"), parse_note("D#3"));
        assert_eq!(parse_note("c-2"), Some(0));
        assert_eq!(parse_note("G8"), Some(127));
        assert_eq!(parse_note("G#8"), None);
        assert_eq!(parse_note("H2"), None);
        assert_eq!(parse_note("C10"), None);
        assert_eq!(parse_note(""), None);
        assert_eq!(note_name(60), "C3");
        assert_eq!(note_name(0), "C-2");
    }

    #[test]
    fn root_note_needs_a_space_or_underscore() {
        assert_eq!(root_from_name("Samples/Morning Bass F2.flac"), Some(53));
        assert_eq!(root_from_name("Ashes_Piano_Eb3.wav"), Some(63));
        assert_eq!(root_from_name("Ashes-Piano-Eb3.wav"), None);
        assert_eq!(root_from_name("Pad.wav"), None);
        assert_eq!(root_from_name("Lead C 3.wav"), None);
    }

    #[test]
    fn split_field_takes_numbers_and_notes() {
        assert_eq!(parse_split("2048"), Some(2048));
        assert_eq!(parse_split(" 512 "), Some(512));
        assert_eq!(parse_split("16"), None);
        assert_eq!(parse_split("10000"), None);
        // low C (32.7 Hz) at 44.1 kHz
        assert_eq!(parse_split("C0"), Some(1348));
        assert_eq!(parse_split("C9"), None);
        assert_eq!(parse_split("sin(x)"), None);
        assert!(split_label(2048).starts_with("2048 samples per cycle (21.5 Hz"));
    }
}
