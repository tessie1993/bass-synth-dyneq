//! Factory clip library: original bass lines, sequences, chords, arpeggios and hooks written as short
//! step texts or built from progressions, and banks of excerpts from public-domain and CC0 MIDI files.
//! Everything is stored relative to a root so it transposes on load.

use crate::clip::{ClipNote, CLIP_NOTES};
use crate::BassSynthEngine;

const FACTORY_MAX_SIXTEENTHS: u8 = 64;

#[path = "factory_clips_ext/mod.rs"]
mod ext;

pub const CLIP_CATEGORIES: [&str; 59] = [
    "Rolling", "Techno", "Acid", "House", "Future", "Chords", "Arps", "Leads",
    "Deep House", "Tech House", "Trance", "Psytrance", "Drum & Bass", "Dubstep", "UK Garage", "Trap & 808",
    "Synthwave", "Disco & Funk", "Reggae & Dub", "Boom Bap", "Lo-Fi", "Pop", "Sub & Minimal", "Walking & Melodic",
    "Progressions", "Mood Progressions", "Chord Stabs", "Pads", "Voicings",
    "Melodies", "Hooks", "Call & Response", "Ostinatos", "Counter Melodies", "Top Lines",
    "Sequences", "Genre Leads",
    "Risers", "Note Repeats", "Fills", "Turnarounds", "Breakdown Chords", "Drops",
    "Drum Grooves", "Break Grooves", "Hip Hop Drums", "Drum Rolls",
    "Ambient", "Textures",
    "Baroque Keys", "Preludes & Arpeggios", "Ragtime", "Baroque Bass Lines", "Folk Melodies",
    "Koto & Shamisen", "Classical Themes", "Chorales & Hymns", "Romantic Keys", "Game Tunes",
];

pub const CLIP_BANKS: [&str; 18] = [
    "Basslines", "Chords", "Melody", "Arps & Sequences", "Leads", "Build-Ups & Transitions", "Drums", "Ambient & Texture",
    "Baroque Keys", "Preludes & Arpeggios", "Ragtime", "Baroque Bass Lines", "Folk Melodies",
    "Koto & Shamisen", "Classical Themes", "Chorales & Hymns", "Romantic Keys", "Game Tunes",
];

/// The banks taken from MIDI files: each is one category of `MIDI_BANK_CLIPS` clips, the last of both lists.
pub const MIDI_BANKS: [&str; 10] = ext::MIDI_BANKS;
pub const MIDI_BANK_CLIPS: usize = ext::MIDI_PER_BANK;

/// Bank index of each category.
pub const CATEGORY_BANK: [u8; 59] = [
    0, 0, 0, 0, 0, 1, 3, 4,
    0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0,
    1, 1, 1, 1, 1,
    2, 2, 2, 2, 2, 2,
    3, 4,
    5, 5, 5, 5, 5, 5,
    6, 6, 6, 6,
    7, 7,
    8, 9, 10, 11, 12, 13, 14, 15, 16, 17,
];

/// Categories whose lines may carry marked passing notes outside the scale.
pub const CHROMATIC_CATEGORIES: [&str; 4] = ["Acid", "Walking & Melodic", "Disco & Funk", "Boom Bap"];
/// Mono categories whose marked notes glide into the next note.
pub const SLIDE_CATEGORIES: [&str; 3] = ["Acid", "Trap & 808", "Dubstep"];
/// Drum pads sit on these notes and are not transposed.
pub const DRUM_NOTES: (u8, u8) = (36, 51);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale {
    pub name: &'static str,
    pub steps: &'static [i8],
}

pub const MINOR: Scale = Scale { name: "Minor", steps: &[0, 2, 3, 5, 7, 8, 10] };
pub const PHRYGIAN: Scale = Scale { name: "Phrygian", steps: &[0, 1, 3, 5, 7, 8, 10] };
pub const DORIAN: Scale = Scale { name: "Dorian", steps: &[0, 2, 3, 5, 7, 9, 10] };
pub const HARMONIC: Scale = Scale { name: "Harmonic Minor", steps: &[0, 2, 3, 5, 7, 8, 11] };
pub const MAJOR: Scale = Scale { name: "Major", steps: &[0, 2, 4, 5, 7, 9, 11] };
pub const MIXOLYDIAN: Scale = Scale { name: "Mixolydian", steps: &[0, 2, 4, 5, 7, 9, 10] };
pub const MINOR_PENT: Scale = Scale { name: "Minor Pentatonic", steps: &[0, 3, 5, 7, 10] };
pub const MAJOR_PENT: Scale = Scale { name: "Major Pentatonic", steps: &[0, 2, 4, 7, 9] };
pub const LYDIAN: Scale = Scale { name: "Lydian", steps: &[0, 2, 4, 6, 7, 9, 11] };
pub const BLUES: Scale = Scale { name: "Blues", steps: &[0, 3, 5, 6, 7, 10] };
/// Every pad of the drum kit; the one scale that is chromatic by design.
pub const KIT: Scale = Scale { name: "Kit", steps: &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11] };

const SCALES: [Scale; 11] = [MINOR, PHRYGIAN, DORIAN, HARMONIC, MAJOR, MIXOLYDIAN, MINOR_PENT, MAJOR_PENT, LYDIAN, BLUES, KIT];

const KEY_NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

/// A note relative to the clip root. Times are 1/32 ticks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNote {
    pub start: u8,
    pub len: u8,
    pub off: i8,
    pub vel: f32,
    /// Deliberately outside the scale (acid passing notes).
    pub chromatic: bool,
    /// Deliberately overlaps the next note to glide into it.
    pub slide: bool,
}

#[derive(Clone, Debug)]
pub struct FactoryClip {
    pub name: &'static str,
    pub category: &'static str,
    pub bank: &'static str,
    /// Genre and mood words for search.
    pub tags: &'static str,
    /// Plays drum pads: loads without transposition.
    pub drum: bool,
    pub root: u8,
    pub scale: Scale,
    /// Length in 16ths.
    pub len16: u8,
    pub bpm: (u16, u16),
    /// Notes may sound together (chords).
    pub poly: bool,
    pub notes: Vec<FNote>,
}

impl FactoryClip {
    pub fn key_name(&self) -> String {
        format!("{} {}", KEY_NAMES[(self.root % 12) as usize], self.scale.name)
    }

    pub fn clip_notes(&self, transpose: i32) -> Vec<ClipNote> {
        let transpose = if self.drum { 0 } else { transpose };
        self.notes
            .iter()
            .map(|n| ClipNote::new(n.start, n.len, (self.root as i32 + n.off as i32 + transpose).clamp(0, 127) as u8, n.vel))
            .collect()
    }
}

/// Semitones of 0-based scale degree `d` (negative and past the octave allowed).
pub fn degree(s: Scale, d: i32) -> i32 {
    let n = s.steps.len() as i32;
    s.steps[d.rem_euclid(n) as usize] as i32 + 12 * d.div_euclid(n)
}

/// Velocity by position inside the beat, then an accent / ghost mark.
type Feel = [f32; 4];
const FEEL_STRAIGHT: Feel = [0.85, 0.62, 0.74, 0.62];
const FEEL_ROLL: Feel = [0.8, 0.95, 0.68, 0.78];
const FEEL_OFF: Feel = [0.7, 0.6, 0.92, 0.66];
const FEEL_LEAD: Feel = [0.88, 0.66, 0.78, 0.7];
const FEELS: [Feel; 4] = [FEEL_STRAIGHT, FEEL_ROLL, FEEL_OFF, FEEL_LEAD];

/// Step text, one token per 16th: `.` rest, `-` holds the previous note, otherwise a scale degree
/// (1 = root) with optional `b`/`#` (chromatic), then `'` / `,` octave, `>` accent, `?` ghost,
/// `~` slide into the next note, `_` 1/32 long. `a/b` plays two 1/32 notes in one step.
fn seq(s: Scale, text: &str, feel: Feel, short: bool) -> (Vec<FNote>, u8) {
    let mut notes: Vec<FNote> = Vec::new();
    let mut pos = 0u8;
    for tok in text.split_whitespace() {
        let t0 = pos * 2;
        match tok {
            "." => {}
            "-" => {
                if let Some(n) = notes.last_mut() {
                    n.len = (t0 + 2 - n.start).min(64);
                }
            }
            _ => {
                let parts: Vec<&str> = tok.split('/').collect();
                let sub = parts.len() > 1;
                for (k, p) in parts.iter().enumerate() {
                    let mut n = note_token(s, p, feel[(pos % 4) as usize]);
                    n.start = t0 + k as u8;
                    if sub || n.len == 1 || short {
                        n.len = 1;
                    }
                    notes.push(n);
                }
            }
        }
        pos += 1;
    }
    for i in 0..notes.len() {
        if notes[i].slide {
            notes[i].len += 1;
        }
    }
    (notes, pos)
}

fn note_token(s: Scale, tok: &str, base_vel: f32) -> FNote {
    let b = tok.as_bytes();
    let mut i = 0;
    let mut alt = 0;
    while i < b.len() && (b[i] == b'b' || b[i] == b'#') {
        alt += if b[i] == b'#' { 1 } else { -1 };
        i += 1;
    }
    let d = (b[i] - b'1') as i32;
    let mut oct = 0;
    let mut n = FNote { start: 0, len: 2, off: 0, vel: base_vel, chromatic: alt != 0, slide: false };
    for &c in &b[i + 1..] {
        match c {
            b'\'' => oct += 12,
            b',' => oct -= 12,
            b'>' => n.vel = 1.0,
            b'?' => n.vel = 0.45,
            b'~' => n.slide = true,
            b'_' => n.len = 1,
            _ => {}
        }
    }
    n.off = (degree(s, d) + alt + oct) as i8;
    n
}

fn cyc(motif: &str, steps: usize) -> String {
    let t: Vec<&str> = motif.split_whitespace().collect();
    (0..steps).map(|i| t[i % t.len()]).collect::<Vec<_>>().join(" ")
}

/// Kick-bass-bass-bass rolls: each beat string holds the three tokens after the kick gap.
fn roll(beats: &[&str]) -> String {
    beats.iter().map(|b| format!(". {b}")).collect::<Vec<_>>().join(" ")
}

#[derive(Clone, Copy)]
enum Voicing {
    Triad,
    Seventh,
    Ninth,
    Shell,
    Add9,
    Power,
    Sus4,
}

const VOICINGS: [Voicing; 7] = [Voicing::Triad, Voicing::Seventh, Voicing::Ninth, Voicing::Shell, Voicing::Add9, Voicing::Power, Voicing::Sus4];

fn chord_tones(s: Scale, deg: i32, v: Voicing, lo: i32) -> Vec<i32> {
    let ds: &[i32] = match v {
        Voicing::Triad => &[0, 2, 4],
        Voicing::Seventh => &[0, 2, 4, 6],
        Voicing::Ninth => &[0, 2, 6, 8],
        Voicing::Shell => &[0, 2, 6],
        Voicing::Add9 => &[0, 2, 4, 8],
        Voicing::Power => &[0, 4],
        Voicing::Sus4 => &[0, 3, 4],
    };
    let mut t: Vec<i32> = ds.iter().map(|&k| degree(s, deg + k)).map(|x| lo + (x - lo).rem_euclid(12)).collect();
    t.sort_unstable();
    t.dedup();
    t
}

/// Chords over `prog` (degree, 16ths). Each bar of a chord plays the `hits` (16th pos, 16ths long);
/// `bass` adds the chord root an octave below the voicing.
fn chords(s: Scale, prog: &[(i32, u8)], v: Voicing, lo: i32, hits: &[(u8, u8)], bass: bool) -> (Vec<FNote>, u8) {
    let mut notes = Vec::new();
    let mut at = 0u8;
    for &(deg, span) in prog {
        let tones = chord_tones(s, deg, v, lo);
        let mut bar = 0;
        while bar < span {
            for (k, &(p, l)) in hits.iter().enumerate() {
                let st = bar + p;
                if st >= span || (l == 0 && bar > 0) {
                    continue;
                }
                let len = if l == 0 { span - st } else { l.min(span - st) };
                let vel = if k == 0 { 0.86 } else { 0.72 };
                for (j, &t) in tones.iter().enumerate() {
                    notes.push(FNote { start: (at + st) * 2, len: (len * 2).min(64), off: t as i8, vel: vel - j as f32 * 0.03, chromatic: false, slide: false });
                }
                if bass && k == 0 {
                    let r = lo - 12 + (degree(s, deg) - lo + 12).rem_euclid(12);
                    notes.push(FNote { start: (at + st) * 2, len: (len * 2).min(64), off: r as i8, vel: 0.8, chromatic: false, slide: false });
                }
            }
            bar += 16;
        }
        at += span;
    }
    (notes, at)
}

/// Arpeggio over `prog`: per 16th (or 8th) step, `pat` picks a chord tone (index past the chord
/// climbs octaves, -1 rests).
fn arpeggio(s: Scale, prog: &[(i32, u8)], v: Voicing, lo: i32, pat: &[i8], eighths: bool) -> (Vec<FNote>, u8) {
    let mut notes = Vec::new();
    let mut at = 0u8;
    let step = if eighths { 2 } else { 1 };
    for &(deg, span) in prog {
        let tones = chord_tones(s, deg, v, lo);
        let n = tones.len() as i32;
        let mut k = 0usize;
        let mut p = 0u8;
        while p < span {
            let idx = pat[k % pat.len()] as i32;
            if idx >= 0 {
                let off = tones[(idx % n) as usize] + 12 * (idx / n);
                let vel = FEEL_LEAD[((p / step) % 4) as usize] * if p % 16 == 0 { 1.05 } else { 1.0 };
                notes.push(FNote { start: (at + p) * 2, len: step * 2, off: off as i8, vel: vel.min(1.0), chromatic: false, slide: false });
            }
            k += 1;
            p += step;
        }
        at += span;
    }
    (notes, at)
}

/// Drum lanes (pad note, one character per 16th): `X` accent, `x` hit, `o` ghost, `r` / `R` two
/// 1/32 hits, anything else rests. Spaces are ignored.
fn drums(lanes: &[(u8, &str)]) -> (Vec<FNote>, u8) {
    let mut notes = Vec::new();
    let mut steps = 0u8;
    for &(pad, text) in lanes {
        let mut pos = 0u8;
        for c in text.bytes().filter(|c| *c != b' ') {
            let hits: &[f32] = match c {
                b'X' => &[1.0],
                b'x' => &[0.8],
                b'o' => &[0.45],
                b'r' => &[0.75, 0.6],
                b'R' => &[0.95, 0.85],
                _ => &[],
            };
            for (k, &vel) in hits.iter().enumerate() {
                let len = if hits.len() > 1 { 1 } else { 2 };
                notes.push(FNote { start: pos * 2 + k as u8, len, off: pad as i8 - DRUM_NOTES.0 as i8, vel, chromatic: false, slide: false });
            }
            pos += 1;
        }
        steps = steps.max(pos);
    }
    (notes, steps)
}

/// Velocity climbs from soft to full across the clip.
fn ramp(mut body: (Vec<FNote>, u8)) -> (Vec<FNote>, u8) {
    let total = body.1.max(1) as f32 * 2.0;
    for n in &mut body.0 {
        n.vel = 0.3 + 0.7 * n.start as f32 / total;
    }
    body
}

fn ext_def(i: usize) -> Option<Def> {
    let x = ext::get(i)?;
    let s = SCALES[x.scale as usize];
    let wide = |p: &[(i8, u8)]| -> Vec<(i32, u8)> { p.iter().map(|&(a, b)| (a as i32, b)).collect() };
    let (body, poly, drum) = match x.body {
        ext::B::L(text, f) => {
            let b = seq(s, text, FEELS[(f & 3) as usize], f & 16 != 0);
            (if f & 32 != 0 { ramp(b) } else { b }, false, false)
        }
        ext::B::C(prog, v, lo, hits, bass) => (chords(s, &wide(prog), VOICINGS[v as usize], lo as i32, hits, bass), true, false),
        ext::B::A(prog, v, lo, pat, eighths) => (arpeggio(s, &wide(prog), VOICINGS[v as usize], lo as i32, pat, eighths), false, false),
        ext::B::D(lanes, up) => {
            let b = drums(lanes);
            (if up { ramp(b) } else { b }, true, true)
        }
        ext::B::N(notes, len16, poly) => {
            let note = |&(start, len, off, vel): &(u8, u8, i8, u8)| FNote {
                start,
                len,
                off,
                vel: vel as f32 / 16.0,
                chromatic: !s.steps.contains(&off.rem_euclid(12)),
                slide: false,
            };
            ((notes.iter().map(note).collect(), len16), poly, false)
        }
    };
    Some(Def { name: x.name, cat: x.cat as usize, key: x.key, scale: s, bpm: x.bpm, poly, tags: x.tags, drum, body })
}

struct Def {
    name: &'static str,
    tags: &'static str,
    drum: bool,
    cat: usize,
    key: u8,
    scale: Scale,
    bpm: (u16, u16),
    poly: bool,
    body: (Vec<FNote>, u8),
}

fn d(name: &'static str, cat: usize, key: u8, scale: Scale, bpm: (u16, u16), body: (Vec<FNote>, u8)) -> Def {
    Def { name, cat, key, scale, bpm, poly: false, tags: "", drum: false, body }
}

fn poly(mut x: Def) -> Def {
    x.poly = true;
    x
}

/// Clips authored in this file; the banks in `ext` follow.
const CORE_COUNT: usize = 100;
pub const CLIP_COUNT: usize = CORE_COUNT + ext::COUNT;

// MIDI roots
const E1: u8 = 28;
const F1: u8 = 29;
const FS1: u8 = 30;
const G1: u8 = 31;
const GS1: u8 = 32;
const A1: u8 = 33;
const AS1: u8 = 34;
const B1: u8 = 35;
const C2: u8 = 36;
const D2: u8 = 38;
const DS2: u8 = 39;
const C3: u8 = 48;
const D3: u8 = 50;
const E3: u8 = 52;
const F3: u8 = 53;
const G3: u8 = 55;
const A3: u8 = 57;
const C4: u8 = 60;
const D4: u8 = 62;
const E4: u8 = 64;
const F4: u8 = 65;
const G4: u8 = 67;
const A4: u8 = 69;

fn def(i: usize) -> Option<Def> {
    use Voicing::*;
    let (ps, mi, dr, hm, ma, mx, mp, jp) = (PHRYGIAN, MINOR, DORIAN, HARMONIC, MAJOR, MIXOLYDIAN, MINOR_PENT, MAJOR_PENT);
    let psy = (138, 148);
    let tek = (125, 135);
    let acid = (125, 140);
    let house = (118, 124);
    let fut = (124, 128);
    let r4 = |b: [&str; 4]| -> String { roll(&b) };
    Some(match i {
        // Rolling
        0 => d("Root Gallop", 0, F1, ps, psy, seq(ps, &roll(&["1 1 1"; 16]), FEEL_ROLL, true)),
        1 => d("Octave Tail", 0, F1, ps, psy, seq(ps, &cyc(". 1 1 8", 64), FEEL_ROLL, true)),
        2 => d("Phrygian Step", 0, E1, ps, psy, seq(ps, &[r4(["1 1 1", "1 1 1", "1 1 1", "2 2 1"]), r4(["1 1 1", "1 1 1", "2 2 2", "1 1 1"])].join(" "), FEEL_ROLL, true)),
        3 => d("Fifth Lift", 0, FS1, mi, psy, seq(mi, &[r4(["1 1 1", "1 1 1", "1 1 1", "5 5 5"]), r4(["1 1 1", "1 1 1", "5 5 5", "8 5 1"])].join(" "), FEEL_ROLL, true)),
        4 => d("Minor Turn", 0, F1, mi, psy, seq(mi, &[r4(["1 1 1"; 4]), r4(["1 1 1", "1 1 1", "3 3 4", "7, 7, 1"])].join(" "), FEEL_ROLL, true)),
        5 => d("Pumping Pair", 0, G1, ps, psy, seq(ps, &cyc(". 1> 1 .", 32), FEEL_ROLL, true)),
        6 => d("Late Pair", 0, G1, mi, psy, seq(mi, &[cyc(". . 1 1", 28), ". 5 5 1".to_string()].join(" "), FEEL_ROLL, true)),
        7 => d("Gallop Climb", 0, E1, mi, psy, seq(mi, &r4(["1 1 1", "1 1 3", "1 1 4", "1 1 5"]), FEEL_ROLL, true)),
        8 => d("Dark Octaves", 0, F1, ps, psy, seq(ps, &cyc(". 1 8 1 . 1 1 8", 32), FEEL_ROLL, true)),
        9 => d("Three Step Roll", 0, FS1, ps, psy, seq(ps, ". 1> 1 1 1> 1 . 1> 1 1 1> 1 . 1> 1 1 . 1> 1 1 1> 1 . 1> 1 1 1> 1 . 5> 5 1", FEEL_ROLL, true)),
        10 => d("Three Step Fifths", 0, G1, mi, psy, seq(mi, ". 1 1 5> 1 1 . 5> 1 1 5> 1 . 1 5> 1 . 1 1 5> 1 1 . 5> 1 1 8> 1 . 1 5> 1", FEEL_ROLL, true)),
        11 => d("Tied Roll", 0, F1, ps, psy, seq(ps, ". 1 - 1 . 1 - 1 . 1 - 1 . 1 1 2 . 1 - 1 . 1 - 1 . 1 - 1 . 5 5 1", FEEL_ROLL, false)),
        12 => d("Leading Tone Roll", 0, E1, hm, psy, seq(hm, &[r4(["1 1 1"; 4]), r4(["1 1 1", "1 1 1", "6, 6, 6,", "7, 7, 1"])].join(" "), FEEL_ROLL, true)),
        13 => d("Falling Gallop", 0, FS1, ps, psy, seq(ps, &[r4(["1 1 1"; 4]), r4(["1 1 1"; 4]), r4(["1 1 1"; 4]), r4(["8 8 8", "7 7 7", "5 5 5", "1 1 1"])].join(" "), FEEL_ROLL, true)),

        // Techno
        14 => d("Off Eighth", 1, A1, mi, tek, seq(mi, &[cyc(". . 1> . . . 1 . . . 1 . . . 1?", 28), ". . 1 .".into()].join(" "), FEEL_OFF, false)),
        15 => d("Rumble Tail", 1, G1, ps, tek, seq(ps, &cyc(". . 1 - . . 1 - . . 1 - . 1 - -", 32), FEEL_OFF, false)),
        16 => d("Hypno Five", 1, A1, mi, tek, seq(mi, &(cyc("1> . 3 1 5", 30) + " 1 ."), FEEL_STRAIGHT, true)),
        17 => d("Hypno Three", 1, G1, mi, tek, seq(mi, &(cyc("1> 8 .", 30) + " 5 1"), FEEL_STRAIGHT, true)),
        18 => d("Seven Motion", 1, F1, ps, tek, seq(ps, &(cyc("1> . 7, 1 . 4 .", 28) + " 1 . 5, ."), FEEL_STRAIGHT, true)),
        19 => d("Pulse Sixteen", 1, A1, dr, tek, seq(dr, "1> 1 . 1 1 . 1 . 1> 1 . 1 1 . 3 . 1> 1 . 1 1 . 1 . 1> 1 . 1 4 . 5 .", FEEL_STRAIGHT, true)),
        20 => d("Warehouse", 1, E1, mi, tek, seq(mi, "1> . . 1 . . 1 . . 1 . . 5, . 1 . 1> . . 1 . . 1 . . 8 . . 5 . 1 .", FEEL_STRAIGHT, false)),
        21 => d("Answer Back", 1, A1, mi, tek, seq(mi, "1> . . . 1 . 3 . . . 1 . 8 . 1 . 1> . . . 1 . 4 . . . 3 . 5 . 1 .", FEEL_STRAIGHT, false)),
        22 => d("Gate Rumble", 1, F1, mi, tek, seq(mi, "1> - - . 1 - - . 1 - - . 1 - . . 1> - - . 1 - - . 3 - - . 1 - . .", FEEL_STRAIGHT, false)),
        23 => d("Dub Pedal", 1, G1, dr, tek, seq(dr, "1> . . 1 . . 6, . . 1 . . 5, . . . 1> . . 1 . . 4 . . 3 . . 1 . . .", FEEL_STRAIGHT, false)),
        24 => d("Minimal Fours", 1, A1, ps, tek, seq(ps, &cyc("1 . 1 . . 1 . 1 . . 1 . 1 . . .", 32), FEEL_STRAIGHT, true)),
        25 => d("Odd Seven", 1, FS1, mi, tek, seq(mi, &(cyc("1> 3 . 1 5 . 4", 28) + " 1 . 1 ."), FEEL_STRAIGHT, true)),
        26 => d("Shuffle Low", 1, E1, mi, tek, seq(mi, "1 . 1 1 . 1 . 1 1 . 1 . 1 1 . 5, 1 . 1 1 . 1 . 1 1 . 3 . 1 1 . 1", FEEL_OFF, true)),
        27 => d("Phrygian Tool", 1, F1, ps, tek, seq(ps, "1> . 2 1 . . 1 . 2 1 . . 1 2 1 . 1> . 2 1 . . 1 . 2 1 . . 2 2 1 .", FEEL_STRAIGHT, true)),

        // Acid
        28 => d("Squelch One", 2, C2, mi, acid, seq(mi, "1> 1 8~ 1 3> 1 #4 5~ 8 1 3~ 1 5> 1 7, 1", FEEL_STRAIGHT, false)),
        29 => d("Slide Ladder", 2, A1, mi, acid, seq(mi, "1> . 1~ 3 . 1 8> . 1 4~ 5 . 8~ 7 5 1", FEEL_STRAIGHT, false)),
        30 => d("Chromatic Crawl", 2, D2, mi, acid, seq(mi, "1> 1 #1 2 3> . 1 . 1> 1 #4 5~ 1 . 5, 1", FEEL_STRAIGHT, false)),
        31 => d("Octave Kicker", 2, C2, ps, acid, seq(ps, "1 1' 1 1'> 1 . 1'~ 7 1 1' . 2> 1 1' 5 1", FEEL_STRAIGHT, false)),
        32 => d("Rubber Accent", 2, A1, dr, acid, seq(dr, "1> 1? 1 3~ 4 1? 6> 5 1 1? 8> 1? 4~ 3 1 5,", FEEL_STRAIGHT, false)),
        33 => d("Long Acid", 2, C2, mi, acid, seq(mi, "1> 1 3 1 8~ 7 5 1 1> 1 3 4~ #4 5 . 1 1> 1 3 1 8~ 7 5 1 1> 3 4 #4~ 5 . 8 1", FEEL_STRAIGHT, false)),
        34 => d("Bubble Line", 2, B1, ps, acid, seq(ps, "1 . 1> 2~ 1 . 3 . 1 1> . 5~ 4 3 2 1", FEEL_STRAIGHT, false)),
        35 => d("Jumpy Nine", 2, A1, mi, acid, seq(mi, "1> 8 1 9~ 8 1 5 . 1> 8 b7 1 3~ 4 . 1", FEEL_STRAIGHT, false)),
        36 => d("Slow Squelch", 2, DS2, mi, (118, 128), seq(mi, "1> - 1 . 3~ 1 . 1 5> - 4 3~ 1 . 7, 1 1> - 1 . 3~ 1 . 1 8> - 7 5~ #4 4 3 1", FEEL_STRAIGHT, false)),
        37 => d("Minor Riff", 2, C2, hm, acid, seq(hm, "1> 1 3 1 5~ 6 5 1 7,> 1 3 1 2~ 1 . 1", FEEL_STRAIGHT, false)),
        38 => d("Ghost Notes", 2, A1, mi, acid, seq(mi, "1> 1? 1? 1 3> 1? 1? 8~ 1 1? 5> 1? 4 1? #4~ 5", FEEL_STRAIGHT, false)),
        39 => d("Acid Question", 2, D2, dr, acid, seq(dr, "1> . 3 4 5~ 6 5 . 3 . 1 . 2~ 3 . . 1> . 3 4 5~ 8 7 . 6 . 5 #4 5~ 1 . .", FEEL_STRAIGHT, false)),

        // House
        40 => d("Warm Groove", 3, A1, dr, house, seq(dr, "1> . . 1 . . 5, . 1 . . 3 . . 4 . 1> . . 1 . . 5, . 7, . . 1 . . 5 .", FEEL_STRAIGHT, false)),
        41 => d("Walking Root", 3, G1, mi, house, seq(mi, "1> - . 1 . . 3 - . . 4 . 5 - . 1 1> - . 1 . . 7, - . . 6, . 5, - . 1", FEEL_STRAIGHT, false)),
        42 => d("Lazy Sunday", 3, D2, dr, house, seq(dr, "1> - - . . 1 . 3 . . 5 - . 4 . 3 1> - - . . 1 . 3 . . 6 - . 5 . 1", FEEL_STRAIGHT, false)),
        43 => d("Syncopated Low", 3, A1, mi, house, seq(mi, ". . 1> . . 1 . 1 . . 3 . . 1 . 5, . . 1> . . 1 . 1 . . 4 . 3 . 1 .", FEEL_OFF, false)),
        44 => d("Deep Pocket", 3, F1, dr, house, seq(dr, "1> . . 1 - . 1 . . . 5 . . 4 3 . 1> . . 1 - . 1 . . . 7, . 1 . . .", FEEL_STRAIGHT, false)),
        45 => d("Bounce Fifth", 3, G1, mx, house, seq(mx, "1> . 5 . 1 . 5 1 . 1 . 5 . 6 5 . 1> . 5 . 1 . 5 1 . 4 . 3 . 2 1 .", FEEL_STRAIGHT, false)),
        46 => d("Rolling Organic", 3, E1, mi, house, seq(mi, "1> . 1 3 . 1 . 5 . 1 . 3 1 . 7, . 1> . 1 3 . 1 . 5 . 6 . 5 4 . 5, 1", FEEL_STRAIGHT, false)),
        47 => d("Upright Feel", 3, C2, dr, house, seq(dr, "1> - 3 - 5 - 6 - 5 - 3 - 2 - 1 - 4> - 6 - 8 - 6 - 5 - 4 - 2 - 1 -", FEEL_STRAIGHT, false)),
        48 => d("Pluck Morning", 3, C4, dr, house, seq(dr, "5 . 3 . 4 . 5 . . 7 . 5 . 4 3 . 1 . 3 . 4 . 5 . . 8 . 7 . 5 . .", FEEL_LEAD, false)),
        49 => d("Pluck Echoes", 3, A3, mi, house, seq(mi, "1' . 7 . 5 . 7 . 1' . . 3' . 1' 7 . 5 . 4 . 3 . 4 . 5 . . 7 . 5 . .", FEEL_LEAD, false)),
        50 => d("Pluck Sway", 3, D4, dr, house, seq(dr, ". 3 5 . 6 5 . 3 . 2 3 . 5 . . . . 3 5 . 6 8 . 6 . 5 3 . 1 . . .", FEEL_LEAD, false)),
        51 => d("Pluck Ladder", 3, G3, mi, house, seq(mi, "1 3 5 . 3 5 7 . 5 7 8 . 7 5 3 . 1 3 5 . 4 6 8 . 7 5 4 . 5 . . .", FEEL_LEAD, false)),
        52 => d("Marimba Talk", 3, F3, dr, house, seq(dr, "1 . 1 5 . 4 . 3 . . 1 . 3 4 . . 1 . 1 5 . 6 . 5 . . 4 . 3 . 1 .", FEEL_LEAD, false)),
        53 => d("Glass Pluck", 3, E4, mi, house, seq(mi, "8 . 5 . 3 . 5 . 8 . 9 . 8 . 7 . 6 . 4 . 1 . 4 . 6 . 5 . 4 . 5 .", FEEL_LEAD, false)),
        54 => d("Sunset Riff", 3, A3, mx, house, seq(mx, "1 . 3 5 . 3 . 7 . 5 . 3 . 1 . . 1 . 3 5 . 6 . 7 . 8 . 7 5 . . .", FEEL_LEAD, false)),
        55 => d("Bass And Lift", 3, GS1, mi, house, seq(mi, "1> . . 1 . . 1 3 . . 1 . . . 4 5 1> . . 1 . . 1 3 . . 1 . 7, . 6, 5,", FEEL_STRAIGHT, false)),

        // Future house
        56 => d("Octave Bounce", 4, G1, mi, fut, seq(mi, "1> . 8 . . 1 8 . 1 . 8 . 1 8 . 5 1> . 8 . . 1 8 . 1 . 8 . 7 . 8/5 1", FEEL_STRAIGHT, true)),
        57 => d("Drop Riff", 4, F1, mi, fut, seq(mi, "8> . . 8 . . 7 . . 5 . . 3 . 8/5 4/1 8> . . 8 . . 7 . . 5 . . 4 . 5 1", FEEL_STRAIGHT, false)),
        58 => d("Three Three Two", 4, A1, mi, fut, seq(mi, "1> . . 1 . . 1 . 3> . . 3 . . 4 . 5> . . 5 . . 4 . 3> . . 3 . . 8/5 1", FEEL_STRAIGHT, false)),
        59 => d("Wobble Hop", 4, G1, dr, fut, seq(dr, "1> - . 8 . 1 . 8 1> - . 8 . 7 . 5 1> - . 8 . 1 . 8 6> - . 5 . 4 8/5 1", FEEL_STRAIGHT, false)),
        60 => d("Bouncy Stab", 4, AS1, mi, fut, seq(mi, ". 1> . 8 . 1 8 . . 1> . 8 . 1 5 . . 1> . 8 . 1 8 . . 7> . 5 . 4 8/5 1/1,", FEEL_OFF, true)),
        61 => d("Pitch Fall", 4, F1, mi, fut, seq(mi, "1> . 8 . 1 . 8 . 1 . 8 . 8/7 5/4 3/2 1", FEEL_STRAIGHT, true)),
        62 => d("Rubber Band", 4, A1, mi, fut, seq(mi, "1> 8 . 1 8 . 1 8 . 1 8 . 5 . 8/5 1 1> 8 . 1 8 . 1 8 . 1 8 . 3 4 8/5 1", FEEL_STRAIGHT, true)),
        63 => d("Lift Off", 4, G1, mx, fut, seq(mx, "1> . 1 8 . 1 . 8 1> . 1 8 . 2 . 3 4> . 4 8 . 4 . 8 5> . 5 7 8 8/7 5/4 1", FEEL_STRAIGHT, true)),
        64 => d("Swing Stab Bass", 4, FS1, mi, fut, seq(mi, "1> . . 8 . 1 . . 8> . . 1 . 8 . 5 1> . . 8 . 1 . . 6> . . 5 . 8/5 . 1", FEEL_STRAIGHT, false)),
        65 => d("Dropping Fives", 4, B1, mi, fut, seq(mi, "8> . 5 . 8 . 5 . 8/5 . 1 . 8 . 5 . 8> . 5 . 8 . 6 . 8/6 . 4 . 5 . 1 .", FEEL_STRAIGHT, true)),

        // Chords
        66 => poly(d("Minor Four", 5, C3, mi, house, chords(mi, &[(0, 16), (5, 16), (2, 16), (6, 16)], Triad, -2, &[(0, 0)], true))),
        67 => poly(d("Deep Sevenths", 5, D3, dr, house, chords(dr, &[(0, 16), (3, 16), (0, 16), (6, 16)], Seventh, -3, &[(0, 0)], false))),
        68 => poly(d("Off Beat Stabs", 5, A3, mi, house, chords(mi, &[(0, 16), (3, 16)], Triad, -5, &[(2, 1), (6, 1), (10, 1), (14, 1)], false))),
        69 => poly(d("Classic Stab", 5, F3, mi, house, chords(mi, &[(0, 16), (5, 16), (3, 16), (4, 16)], Triad, -2, &[(0, 1), (3, 1), (6, 1), (10, 1)], false))),
        70 => poly(d("Ninth Pads", 5, E3, dr, house, chords(dr, &[(0, 32), (3, 32)], Ninth, 0, &[(0, 0)], true))),
        71 => poly(d("Two Five One", 5, C3, ma, house, chords(ma, &[(1, 16), (4, 16), (0, 32)], Seventh, -2, &[(0, 0)], true))),
        72 => poly(d("Pop Loop", 5, G3, ma, house, chords(ma, &[(0, 16), (4, 16), (5, 16), (3, 16)], Triad, -5, &[(0, 3), (6, 2), (10, 2)], false))),
        73 => poly(d("Garage Skip", 5, F3, mi, (128, 134), chords(mi, &[(0, 16), (5, 16)], Seventh, -3, &[(0, 2), (3, 1), (7, 2), (11, 1)], false))),
        74 => poly(d("Organ Pushes", 5, D3, mi, house, chords(mi, &[(0, 16), (6, 16), (5, 16), (6, 16)], Triad, -2, &[(0, 2), (7, 1), (10, 2)], false))),
        75 => poly(d("Gospel Lift", 5, C3, ma, house, chords(ma, &[(3, 16), (4, 16), (2, 16), (5, 16)], Seventh, 0, &[(0, 6), (6, 2), (12, 2)], false))),
        76 => poly(d("Dark Pulse", 5, A3, ps, tek, chords(ps, &[(0, 16), (1, 16)], Triad, -5, &[(0, 1), (2, 1), (4, 1), (8, 1), (12, 1), (14, 1)], false))),
        77 => poly(d("Late Night Ninths", 5, F3, dr, house, chords(dr, &[(0, 16), (6, 16), (3, 16), (4, 16)], Ninth, -2, &[(0, 4), (6, 2), (11, 3)], false))),

        // Arps
        78 => d("Broken Minor", 6, A3, mi, house, arpeggio(mi, &[(0, 16), (5, 16), (2, 16), (6, 16)], Triad, 0, &[0, 1, 2, 3, 2, 1, -1, 2], false)),
        79 => d("Up Sevenths", 6, C4, dr, house, arpeggio(dr, &[(0, 16), (3, 16)], Seventh, 0, &[0, 1, 2, 3, 4, 3, 2, 1], false)),
        80 => d("Rolling Eighths", 6, G3, ma, house, arpeggio(ma, &[(0, 16), (4, 16), (5, 16), (3, 16)], Triad, -2, &[0, 1, 2, 1], true)),
        81 => d("Trance Gate", 6, A3, mi, (132, 140), arpeggio(mi, &[(0, 16), (5, 16)], Triad, 0, &[0, 3, 1, 3, 2, 3, 1, 3], false)),
        82 => d("Ninth Cascade", 6, E4, dr, house, arpeggio(dr, &[(0, 16), (3, 16)], Ninth, -3, &[4, 3, 2, 1, 0, 1, 2, 3], false)),
        83 => d("Pendulum Pairs", 6, D4, mi, house, arpeggio(mi, &[(0, 16), (3, 16), (6, 16), (2, 16)], Triad, -2, &[0, 2, 1, 3], true)),
        84 => d("Skipping Stones", 6, F4, mi, house, arpeggio(mi, &[(0, 16), (5, 16), (3, 16), (4, 16)], Triad, -5, &[0, -1, 1, 2, -1, 3, 2, -1], false)),
        85 => d("Pop Climb", 6, C4, ma, house, arpeggio(ma, &[(0, 16), (5, 16)], Seventh, 0, &[0, 1, 2, 3, 4, 5, 4, 2], false)),
        86 => d("Harmonic Spiral", 6, A3, hm, (128, 138), arpeggio(hm, &[(0, 16), (4, 16)], Triad, 0, &[0, 1, 2, 3, 1, 2, 3, 4], false)),
        87 => d("Soft Waltz", 6, G4, ma, (100, 118), arpeggio(ma, &[(0, 16), (3, 16), (4, 16), (0, 16)], Triad, -5, &[0, 2, 1, 2], true)),
        88 => d("Ostinato Low", 6, D3, dr, tek, arpeggio(dr, &[(0, 16), (6, 16)], Triad, 0, &[0, 0, 2, 0, 1, 0, 2, 3], false)),
        89 => d("Bright Sevenths", 6, F4, mx, house, arpeggio(mx, &[(0, 16), (6, 16), (3, 16), (0, 16)], Seventh, -2, &[0, 2, 1, 3], true)),

        // Leads
        90 => d("Call Answer", 7, A4, mp, (120, 128), seq(mp, "1 . 2 . 3 . 4 - - . . . . . . . 4 . 3 . 2 . 1 - - . . . . . . . 6 . 5 . 4 . 3 . 2 . 3 . 4 - - . 3 . 2 . 1 . 2 . 1 - - - . . . .", FEEL_LEAD, false)),
        91 => d("Short Hook", 7, E4, mp, (120, 130), seq(mp, "1 1 . 2 . 3 . 1 . . . . 5, . 1 . 1 1 . 2 . 4 . 3 . . . . 2 . 1 .", FEEL_LEAD, false)),
        92 => d("Major Smile", 7, C4, jp, (118, 126), seq(jp, "1 . 2 3 . 4 . 3 . 2 . 1 . . . . 3 . 4 5 . 6 . 5 . 4 . 3 . . 2 . 1 . 2 3 . 4 . 3 . 2 . 4 . . . . 3 . 2 . 1 . 2 . 1 - - - . . . .", FEEL_LEAD, false)),
        93 => d("Chant", 7, D4, mp, (124, 132), seq(mp, "1> . 1 . 3 . 2 . 1 . . . 4 . . . 1> . 1 . 3 . 4 . 5 . . . 4 . . .", FEEL_LEAD, false)),
        94 => d("Rave Call", 7, F4, mi, (130, 140), seq(mi, "1> . 1 . 1 8 . 7 . 5 . . 3 . . . 1> . 1 . 1 8 . 9 . 8 . . 5 . . .", FEEL_LEAD, false)),
        95 => d("Whistle Line", 7, G4, jp, (118, 126), seq(jp, "3 - - . 2 . 1 . 2 - - . . . . . 3 - - . 4 . 5 . 4 - - . . . . . 6 - - . 5 . 4 . 3 . 2 . 3 - - . 2 . 1 . 2 . 3 . 1 - - - - . . .", FEEL_LEAD, false)),
        96 => d("Pentatonic Run", 7, A4, mp, (124, 134), seq(mp, "1 2 3 4 5 4 3 2 1 . . . 4, . 1 . 1 2 3 4 5 6 5 4 3 . . . 2 . 1 .", FEEL_LEAD, false)),
        97 => d("Question Mark", 7, E4, dr, (120, 126), seq(dr, "1 . 3 . 5 . 6 - . . . . . . . . 6 . 5 . 3 . 4 - . . . . . . . . 1 . 3 . 5 . 7 - . 8 . 7 . 6 . 5 . 4 . 3 . 2 . 3 - . 1 - - - . . .", FEEL_LEAD, false)),
        98 => d("Syncopated Hook", 7, C4, mp, (120, 128), seq(mp, ". 1 . 2 . 3 . 1 . . 4 . 3 . 2 . . 1 . 2 . 3 . 4 . . 5 . 4 . 4 .", FEEL_LEAD, false)),
        99 => d("Echo Hook", 7, D4, mi, (122, 130), seq(mi, "5 . 5 . 3 . 4 5 . . . . . . . . 5 . 5 . 3 . 4 3 . . . . . . . . 5 . 5 . 6 . 5 4 . . 3 . 2 . 3 . 1 . . . . . . . . . . . . . . .", FEEL_LEAD, false)),
        _ => return ext_def(i - CORE_COUNT),
    })
}

pub fn factory_clip(i: usize) -> Option<FactoryClip> {
    let x = def(i)?;
    let (mut notes, steps) = x.body;
    notes.sort_by_key(|n| (n.start, n.off));
    let len16 = (steps.div_ceil(16) * 16).clamp(16, FACTORY_MAX_SIXTEENTHS);
    for n in &mut notes {
        n.len = n.len.clamp(1, 64).min(len16 * 2 - n.start.min(len16 * 2 - 1));
    }
    let bank = CLIP_BANKS[CATEGORY_BANK[x.cat] as usize];
    Some(FactoryClip { name: x.name, category: CLIP_CATEGORIES[x.cat], bank, tags: x.tags, drum: x.drum, root: x.key, scale: x.scale, len16, bpm: x.bpm, poly: x.poly, notes })
}

/// "name\ncategory\nkey scale\nlength in 16ths\nbpm low-high\nnote count\nbank\ntags".
pub fn clip_info(i: usize) -> Option<String> {
    let c = factory_clip(i)?;
    Some(format!(
        "{}\n{}\n{}\n{}\n{}-{}\n{}\n{}\n{}",
        c.name, c.category, c.key_name(), c.len16, c.bpm.0, c.bpm.1, c.notes.len(), c.bank, c.tags
    ))
}

impl BassSynthEngine {
    /// Write factory clip `i`, transposed by `transpose` semitones, into the clip (notes and length).
    pub fn load_factory_clip(&mut self, i: usize, transpose: i32) -> bool {
        let Some(c) = factory_clip(i) else { return false };
        let notes = c.clip_notes(transpose);
        self.set_param(1930, c.len16 as f32);
        for k in 0..CLIP_NOTES {
            self.set_param(crate::seqbank::clip_note_param(k), notes.get(k).map_or(0.0, |n| n.pack()));
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::{Clip, ClipOut};
    use crate::math::Rng;

    /// Mono categories whose phrases end on the tonic or the fifth.
    const RESOLVING: [&str; 26] = [
        "Rolling", "Techno", "Acid", "House", "Future", "Leads",
        "Deep House", "Tech House", "Trance", "Psytrance", "Drum & Bass", "Dubstep", "UK Garage", "Trap & 808",
        "Synthwave", "Disco & Funk", "Reggae & Dub", "Boom Bap", "Lo-Fi", "Pop", "Sub & Minimal", "Walking & Melodic",
        "Melodies", "Hooks", "Genre Leads", "Drops",
    ];

    fn all() -> Vec<FactoryClip> {
        (0..CLIP_COUNT).map(|i| factory_clip(i).unwrap()).collect()
    }

    fn in_scale(s: Scale, off: i8) -> bool {
        s.steps.contains(&((off as i32).rem_euclid(12) as i8))
    }

    fn lev(a: &[(u8, u8, i8)], b: &[(u8, u8, i8)]) -> usize {
        let mut prev: Vec<usize> = (0..=b.len()).collect();
        for (i, x) in a.iter().enumerate() {
            let mut cur = vec![i + 1; b.len() + 1];
            for (j, y) in b.iter().enumerate() {
                cur[j + 1] = (prev[j] + (x != y) as usize).min(prev[j + 1] + 1).min(cur[j] + 1);
            }
            prev = cur;
        }
        prev[b.len()]
    }

    #[test]
    fn library_size_categories_and_names() {
        assert!(factory_clip(CLIP_COUNT).is_none());
        let clips = all();
        let want = [14, 14, 12, 16, 10, 12, 12, 10];
        for (k, c) in CLIP_CATEGORIES.iter().enumerate() {
            let n = clips.iter().filter(|x| x.category == *c).count();
            match want.get(k) {
                Some(&w) => assert_eq!(n, w, "{c}"),
                None if MIDI_BANKS.contains(c) => assert_eq!(n, MIDI_BANK_CLIPS, "{c}"),
                None => assert_eq!(n, 20, "{c}"),
            }
        }
        assert_eq!(CLIP_COUNT, 100 + 41 * 20 + MIDI_BANKS.len() * MIDI_BANK_CLIPS);
        let mut names = std::collections::HashSet::new();
        for (i, c) in clips.iter().enumerate() {
            assert!(names.insert(c.name), "duplicate name {}", c.name);
            assert!(c.bpm.0 < c.bpm.1 && c.bpm.0 >= 60 && c.bpm.1 <= 180, "{}", c.name);
            if i < CORE_COUNT {
                assert!(c.bpm.0 >= 90 && c.bpm.1 <= 150 && c.tags.is_empty(), "{}", c.name);
            } else {
                assert!(c.tags.split(' ').filter(|t| !t.is_empty()).count() >= 2, "{}: tags", c.name);
                assert_eq!(c.tags, c.tags.to_lowercase(), "{}", c.name);
            }
        }
    }

    #[test]
    fn core_clips_keep_their_indices() {
        let c = all();
        assert_eq!((c[0].name, c[0].category), ("Root Gallop", "Rolling"));
        assert_eq!((c[66].name, c[66].category), ("Minor Four", "Chords"));
        assert_eq!((c[99].name, c[99].category), ("Echo Hook", "Leads"));
        assert_eq!(c[0].notes.len(), 48);
        assert_eq!(clip_info(0).unwrap().split('\n').take(6).collect::<Vec<_>>(), ["Root Gallop", "Rolling", "F Phrygian", "64", "138-148", "48"]);
    }

    #[test]
    fn every_category_sits_in_a_bank() {
        assert_eq!(CLIP_CATEGORIES.len(), CATEGORY_BANK.len());
        let clips = all();
        for (b, bank) in CLIP_BANKS.iter().enumerate() {
            let cats: Vec<&str> = CLIP_CATEGORIES.iter().zip(CATEGORY_BANK).filter(|(_, k)| *k as usize == b).map(|(c, _)| *c).collect();
            assert!(!cats.is_empty(), "{bank}");
            for c in clips.iter().filter(|c| c.bank == *bank) {
                assert!(cats.contains(&c.category), "{}: {} in {bank}", c.name, c.category);
            }
            let n = clips.iter().filter(|c| c.bank == *bank).count();
            assert!(if MIDI_BANKS.contains(bank) { n == MIDI_BANK_CLIPS } else { n >= 20 }, "{bank}");
        }
        for c in ["Rolling", "Techno", "Acid", "House", "Future"] {
            assert!(clips.iter().filter(|x| x.category == c).all(|x| x.bank == "Basslines"));
        }
        for i in 0..CLIP_COUNT {
            let info = clip_info(i).unwrap();
            let f: Vec<&str> = info.split('\n').collect();
            assert_eq!(f.len(), 8);
            assert_eq!((f[1], f[6], f[7]), (clips[i].category, clips[i].bank, clips[i].tags));
        }
    }

    #[test]
    fn drum_clips_stay_on_the_kit() {
        let clips = all();
        let mut seen = 0;
        for c in &clips {
            assert_eq!(c.drum, c.bank == "Drums", "{}", c.name);
            if !c.drum {
                assert!(c.scale != KIT, "{}: kit scale outside the drum bank", c.name);
                continue;
            }
            seen += 1;
            assert!(c.scale == KIT && c.poly && c.root == DRUM_NOTES.0, "{}", c.name);
            for n in c.clip_notes(7) {
                assert!((DRUM_NOTES.0..=DRUM_NOTES.1).contains(&n.pitch), "{}: pad {}", c.name, n.pitch);
            }
            let pads: std::collections::HashSet<i8> = c.notes.iter().map(|n| n.off).collect();
            assert!(pads.len() >= 2 || c.category == "Drum Rolls", "{}: one pad only", c.name);
        }
        assert!(seen >= 80);
    }

    #[test]
    fn build_ups_grow_from_first_half_to_second() {
        for c in all() {
            if !["Risers", "Note Repeats", "Drum Rolls"].contains(&c.category) {
                continue;
            }
            let mid = c.len16 as u16;
            let (a, b): (Vec<&FNote>, Vec<&FNote>) = c.notes.iter().partition(|n| (n.start as u16) < mid);
            assert!(!a.is_empty() && !b.is_empty(), "{}", c.name);
            let mean = |v: &[&FNote]| v.iter().map(|n| n.off as f32).sum::<f32>() / v.len() as f32;
            let denser = b.len() > a.len();
            let higher = !c.drum && mean(&b) > mean(&a) + 0.5;
            assert!(denser || higher, "{}: neither denser nor higher", c.name);
            let vel = |v: &[&FNote]| v.iter().map(|n| n.vel).sum::<f32>() / v.len() as f32;
            assert!(vel(&b) >= vel(&a) - 0.1, "{}: fades", c.name);
        }
    }

    #[test]
    fn new_clips_use_the_full_grid_and_shapes() {
        let clips = all();
        for c in &clips[CORE_COUNT..] {
            assert!(c.notes.iter().any(|n| n.start < 32), "{}: empty first bar", c.name);
            assert!(c.notes.iter().any(|n| n.start as u16 + n.len as u16 > (c.len16 as u16 - 16) * 2), "{}: silent last bar", c.name);
        }
        for cat in ["Progressions", "Mood Progressions", "Chord Stabs", "Pads", "Voicings", "Breakdown Chords"] {
            for c in clips.iter().filter(|c| c.category == cat) {
                assert!(c.poly, "{}", c.name);
                let first = c.notes.iter().filter(|n| n.start == c.notes[0].start).count();
                assert!(first >= 2, "{}: no chord at the start", c.name);
            }
        }
        for c in clips.iter().filter(|c| c.category == "Pads") {
            assert!(c.notes.iter().all(|n| n.len >= 16), "{}: short pad note", c.name);
        }
        for c in clips.iter().filter(|c| c.category == "Chord Stabs") {
            assert!(c.notes.iter().all(|n| n.len <= 6), "{}: long stab", c.name);
        }
        for c in clips.iter().filter(|c| c.category == "Sub & Minimal") {
            assert!(c.notes.len() <= 24, "{}: busy", c.name);
        }
    }

    #[test]
    fn clips_fit_the_clip_limits() {
        for c in all() {
            assert!(!c.notes.is_empty() && c.notes.len() <= CLIP_NOTES, "{}: {} notes", c.name, c.notes.len());
            assert!(c.len16 >= 16 && c.len16 <= FACTORY_MAX_SIXTEENTHS && c.len16 % 16 == 0, "{}", c.name);
            for n in &c.notes {
                assert!(n.len >= 1 && n.len <= 64, "{}: zero or long note", c.name);
                assert!(n.start as u16 + n.len as u16 <= c.len16 as u16 * 2, "{}: note past the end", c.name);
                let p = c.root as i32 + n.off as i32;
                assert!((12..=108).contains(&p), "{}: pitch {p}", c.name);
            }
        }
    }

    #[test]
    fn notes_stay_in_the_declared_scale() {
        for c in all() {
            for n in &c.notes {
                if n.chromatic {
                    let allowed = CHROMATIC_CATEGORIES.contains(&c.category) || MIDI_BANKS.contains(&c.category);
                    assert!(allowed, "{}: passing notes outside their categories", c.name);
                    assert!(!in_scale(c.scale, n.off), "{}: marked chromatic but in scale", c.name);
                } else {
                    assert!(in_scale(c.scale, n.off), "{}: offset {} not in {}", c.name, n.off, c.scale.name);
                }
            }
            let chroma = c.notes.iter().filter(|n| n.chromatic).count();
            assert!(chroma * 6 <= c.notes.len(), "{}: too many passing notes", c.name);
        }
    }

    #[test]
    fn library_is_deterministic() {
        for i in 0..CLIP_COUNT {
            assert_eq!(factory_clip(i).unwrap().notes, factory_clip(i).unwrap().notes);
            assert_eq!(clip_info(i), clip_info(i));
        }
    }

    #[test]
    fn overlaps_only_where_meant() {
        for c in all() {
            for (i, a) in c.notes.iter().enumerate() {
                for b in &c.notes[i + 1..] {
                    let overlap = b.start < a.start + a.len;
                    if !overlap {
                        continue;
                    }
                    assert!(a.off != b.off, "{}: same pitch overlaps at {}", c.name, a.start);
                    if !c.poly {
                        assert!(a.slide && SLIDE_CATEGORIES.contains(&c.category) && b.start == a.start + a.len - 1, "{}: stray overlap at tick {}", c.name, a.start);
                    }
                }
            }
            if c.poly && c.category == "Chords" {
                let first = c.notes.iter().map(|n| n.start).min().unwrap();
                assert!(c.notes.iter().filter(|n| n.start == first).any(|n| n.off.rem_euclid(12) == 0), "{}: starts off the tonic", c.name);
            }
        }
    }

    #[test]
    fn phrases_resolve_and_velocities_move() {
        for c in all() {
            let mut lv: Vec<u8> = c.clip_notes(0).iter().map(|n| n.vel).collect();
            lv.sort_unstable();
            lv.dedup();
            assert!(lv.len() >= 2, "{}: flat velocity", c.name);
            if c.poly || !RESOLVING.contains(&c.category) {
                continue;
            }
            let last = c.notes.iter().max_by_key(|n| (n.start, -(n.off as i32))).unwrap();
            let pc = (last.off as i32).rem_euclid(12);
            assert!(pc == 0 || pc == 7, "{}: ends on {pc}", c.name);
        }
    }

    #[test]
    fn clips_differ_within_a_category() {
        let clips = all();
        let toks: Vec<Vec<(u8, u8, i8)>> = clips.iter().map(|c| c.notes.iter().map(|n| (n.start, n.len, n.off)).collect()).collect();
        for i in 0..clips.len() {
            for j in i + 1..clips.len() {
                if clips[i].category != clips[j].category {
                    assert!(toks[i] != toks[j]);
                    continue;
                }
                let dist = lev(&toks[i], &toks[j]);
                assert!(dist >= 4, "{} vs {}: edit distance {dist}", clips[i].name, clips[j].name);
            }
        }
    }

    #[test]
    fn midi_banks_fill_their_slots() {
        let clips = all();
        let (cats, banks) = (CLIP_CATEGORIES.len() - MIDI_BANKS.len(), CLIP_BANKS.len() - MIDI_BANKS.len());
        assert_eq!(CLIP_CATEGORIES[cats..], MIDI_BANKS);
        assert_eq!(CLIP_BANKS[banks..], MIDI_BANKS);
        assert_eq!(MIDI_BANK_CLIPS, crate::seqbank::SLOTS);
        let first = CLIP_COUNT - MIDI_BANKS.len() * MIDI_BANK_CLIPS;
        assert!(clips[..first].iter().all(|c| !MIDI_BANKS.contains(&c.bank) && !MIDI_BANKS.contains(&c.category)));
        let mut names = std::collections::HashSet::new();
        for (k, bank) in MIDI_BANKS.iter().enumerate() {
            assert_eq!(CATEGORY_BANK[cats + k] as usize, banks + k);
            let slots = crate::seqbank::factory_clip_bank(banks + k);
            assert_eq!(slots.len(), MIDI_BANK_CLIPS, "{bank}");
            let (mut mono, mut chords) = (0, 0);
            for (j, c) in clips[first + k * MIDI_BANK_CLIPS..][..MIDI_BANK_CLIPS].iter().enumerate() {
                assert_eq!((c.bank, c.category, c.drum), (*bank, *bank, false), "{}", c.name);
                assert_eq!(slots[j].name, c.name);
                assert!(names.insert(c.name), "duplicate name {}", c.name);
                let plain = c.name.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == ' ');
                assert!(plain && c.name.len() >= 3 && c.name.len() <= 24 && !c.name.starts_with("Clip"), "{}: name", c.name);
                assert!(c.name.chars().next().unwrap().is_ascii_uppercase() && c.name.trim() == c.name, "{}: name", c.name);
                assert!(c.tags.split(' ').count() >= 2, "{}: tags", c.name);
                assert!(c.notes.len() >= 8 && c.notes.len() <= CLIP_NOTES, "{}: {} notes", c.name, c.notes.len());
                assert!(c.notes.windows(2).all(|w| (w[0].start, w[0].off) < (w[1].start, w[1].off)), "{}: order", c.name);
                let end = c.notes.iter().map(|n| n.start as u16 + n.len as u16).max().unwrap();
                assert!(end <= c.len16 as u16 * 2 && end > (c.len16 as u16 - 16) * 2, "{}: {end} ticks in {} steps", c.name, c.len16);
                assert!(c.notes[0].start < 16, "{}: late start", c.name);
                for n in &c.notes {
                    let level = n.vel * 16.0;
                    assert!(level == level.round() && (1.0..=16.0).contains(&level), "{}: velocity {}", c.name, n.vel);
                    assert!((24..=96).contains(&(c.root as i32 + n.off as i32)), "{}: pitch", c.name);
                    assert!(!n.slide && n.chromatic != in_scale(c.scale, n.off), "{}", c.name);
                }
                let pitches: std::collections::HashSet<i8> = c.notes.iter().map(|n| n.off).collect();
                assert!(pitches.len() >= 4, "{}: {} pitches", c.name, pitches.len());
                let together = c.notes.windows(2).any(|w| w[1].start < w[0].start + w[0].len);
                assert!(c.poly || !together, "{}: mono line overlaps", c.name);
                mono += !c.poly as usize;
                chords += together as usize;
            }
            assert!(mono == MIDI_BANK_CLIPS || chords >= MIDI_BANK_CLIPS / 2, "{bank}: {mono} lines, {chords} with chords");
        }
    }

    #[test]
    fn loads_into_the_clip_and_plays_every_note() {
        let mut e = BassSynthEngine::new(48_000.0);
        for i in 0..CLIP_COUNT {
            let c = factory_clip(i).unwrap();
            assert!(e.load_factory_clip(i, 5));
            assert_eq!(e.get_param(1930), c.len16 as f32);
            let loaded: Vec<ClipNote> = e.params.clip_pattern.notes.iter().copied().filter(|n| n.len > 0).collect();
            assert_eq!(loaded, c.clip_notes(5), "{}", c.name);
            assert_eq!(loaded[0].pitch as i32, c.root as i32 + c.notes[0].off as i32 + if c.drum { 0 } else { 5 });
            if i >= CORE_COUNT && i % 9 != 0 {
                continue;
            }
            let mut clip = Clip::default();
            let pat = e.params.clip_pattern;
            let p = crate::clip::ClipParams { length: c.len16 as u16, launch_quant: 0, swing: 0.0, ..e.params.clip_params };
            clip.set_transport(true, &p, false);
            let (mut rng, mut out, mut ons) = (Rng::new(1), ClipOut::default(), 0);
            for s in 0..c.len16 as usize * 2 * 3000 - 1 {
                clip.tick(&p, &pat, 120.0, 48_000.0, s as f64 / 24_000.0, &mut rng, &mut out);
                ons += out.n_on;
            }
            assert_eq!(ons, c.notes.len(), "{}", c.name);
        }
        assert!(!e.load_factory_clip(CLIP_COUNT, 0));
    }
}
