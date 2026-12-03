// Ported from SoundCraft (MIT OR Apache-2.0), crates/engine/src/cmd/event_more.rs
use super::clips::MidiClip;

pub const NOTE_NAMES: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];
pub const CHORDS: [(&str, &[usize]); 12] = [
    ("", &[0, 4, 7]),
    ("m", &[0, 3, 7]),
    ("dim", &[0, 3, 6]),
    ("aug", &[0, 4, 8]),
    ("sus2", &[0, 2, 7]),
    ("sus4", &[0, 5, 7]),
    ("7", &[0, 4, 7, 10]),
    ("maj7", &[0, 4, 7, 11]),
    ("m7", &[0, 3, 7, 10]),
    ("m7b5", &[0, 3, 6, 10]),
    ("6", &[0, 4, 7, 9]),
    ("m6", &[0, 3, 7, 9]),
];

/// Root pitch class, chord type index and bass pitch class of the chord formed by weighted pitch
/// classes (`bass` = lowest pitch class), or None for fewer than three classes.
pub fn chord_of(weights: &[f64; 12], bass: usize) -> Option<(usize, usize, usize)> {
    let present = weights.iter().filter(|w| **w > 0.0).count();
    if present < 3 {
        return None;
    }
    let total: f64 = weights.iter().sum();
    let maxw = weights.iter().copied().fold(0.0, f64::max);
    let mut best: Option<(f64, usize, usize)> = None;
    for root in 0..12 {
        for (k, (_, tones)) in CHORDS.iter().enumerate() {
            let w = |i: usize| weights[(root + i) % 12];
            let inside: f64 = tones.iter().map(|i| w(*i)).sum();
            let missing = tones.iter().filter(|i| w(**i) <= 0.0).count() as f64;
            let mut score = inside - (total - inside) - missing * 0.6 * maxw - tones.len() as f64 * 0.01 * maxw;
            if root == bass % 12 {
                score += 0.1 * maxw;
            }
            if best.map_or(true, |(b, _, _)| score > b) {
                best = Some((score, root, k));
            }
        }
    }
    best.map(|(_, r, k)| (r, k, bass % 12))
}

/// Chord name such as "Am", "G7" or "C/E" from weighted pitch classes.
pub fn chord_name(weights: &[f64; 12], bass: usize) -> Option<String> {
    let (root, k, bass) = chord_of(weights, bass)?;
    let mut name = format!("{}{}", NOTE_NAMES[root], CHORDS[k].0);
    if bass != root {
        name.push('/');
        name.push_str(NOTE_NAMES[bass]);
    }
    Some(name)
}

/// Chord name of a set of MIDI pitches, equally weighted, the lowest as the bass.
pub fn chord_name_of_pitches(pitches: &[u8]) -> Option<String> {
    let mut w = [0.0f64; 12];
    for &p in pitches {
        w[(p % 12) as usize] = 1.0;
    }
    chord_name(&w, (*pitches.iter().min()? % 12) as usize)
}

impl MidiClip {
    /// Chord of the unmuted notes sounding in content ticks [t0, t1), weighted by how long they sound.
    pub fn chord_in(&self, t0: f64, t1: f64) -> Option<String> {
        if !(t1 > t0) {
            return None;
        }
        let mut w = [0.0f64; 12];
        let mut bass: Option<u8> = None;
        for n in self.notes.iter().take_while(|n| n.start < t1) {
            let ov = (n.start + n.len).min(t1) - n.start.max(t0);
            if ov > 0.0 && !n.mute {
                w[(n.pitch % 12) as usize] += ov;
                bass = Some(bass.map_or(n.pitch, |b| b.min(n.pitch)));
            }
        }
        chord_name(&w, (bass? % 12) as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::clips::Note;

    fn w(pcs: &[usize]) -> [f64; 12] {
        let mut w = [0.0; 12];
        for &p in pcs {
            w[p] = 1.0;
        }
        w
    }

    #[test]
    fn chord_names() {
        assert_eq!(chord_name(&w(&[0, 4, 7]), 0).as_deref(), Some("C"));
        assert_eq!(chord_name(&w(&[9, 0, 4]), 9).as_deref(), Some("Am"));
        assert_eq!(chord_name(&w(&[7, 11, 2, 5]), 7).as_deref(), Some("G7"));
        assert_eq!(chord_name(&[0.0; 12], 0), None);
        assert_eq!(chord_name_of_pitches(&[64, 67, 72]).as_deref(), Some("C/E"));
        assert_eq!(chord_name_of_pitches(&[60, 64]), None);
        assert_eq!(chord_name_of_pitches(&[]), None);
    }

    #[test]
    fn clip_chord_by_range() {
        let mut c = MidiClip::default();
        c.add_notes(&[Note::new(0.0, 960.0, 57, 0.8), Note::new(0.0, 960.0, 60, 0.8), Note::new(0.0, 960.0, 64, 0.8), Note::new(960.0, 960.0, 55, 0.8), Note::new(960.0, 960.0, 59, 0.8), Note::new(960.0, 960.0, 62, 0.8)]);
        assert_eq!(c.chord_in(0.0, 960.0).as_deref(), Some("Am"));
        assert_eq!(c.chord_in(960.0, 1920.0).as_deref(), Some("G"));
        assert_eq!(c.chord_in(3000.0, 4000.0), None);
    }
}
