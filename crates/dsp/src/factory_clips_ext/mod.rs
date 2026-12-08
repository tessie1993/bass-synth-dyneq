//! Clip bank tables: basslines by genre, chords, melody, sequences, leads, build-ups, drums and ambient,
//! then the banks taken from MIDI files. Each entry is a step text, a chord or arpeggio progression,
//! a set of drum lanes, or a list of notes.

#[path = "bass_a.rs"]
mod bass_a;
#[path = "bass_b.rs"]
mod bass_b;
#[path = "bass_c.rs"]
mod bass_c;
#[path = "bass_d.rs"]
mod bass_d;
#[path = "chords.rs"]
#[rustfmt::skip]
mod chords;
#[path = "melody.rs"]
mod melody;
#[path = "seqlead.rs"]
mod seqlead;
#[path = "buildups.rs"]
mod buildups;
#[path = "drums.rs"]
#[rustfmt::skip]
mod drums;
#[path = "ambient.rs"]
mod ambient;
#[path = "midi.rs"]
#[rustfmt::skip]
mod midi;

pub use midi::{BANKS as MIDI_BANKS, PER_BANK as MIDI_PER_BANK};

#[derive(Clone, Copy)]
pub enum B {
    /// Step text and flags: bits 0-1 feel, 16 short notes, 32 rising velocity.
    L(&'static str, u8),
    /// Progression (degree, 16ths), voicing, lowest offset, hits (16th, 16ths long; 0 holds), root an octave below.
    C(&'static [(i8, u8)], u8, i8, &'static [(u8, u8)], bool),
    /// Progression, voicing, lowest offset, chord-tone pattern, eighth-note steps.
    A(&'static [(i8, u8)], u8, i8, &'static [i8], bool),
    /// Drum lanes (pad note, one character per 16th), rising velocity.
    D(&'static [(u8, &'static str)], bool),
    /// Notes (start and length in 1/32, semitones from the root, velocity 1-16), length in 16ths, chords.
    N(&'static [(u8, u8, i8, u8)], u8, bool),
}

#[derive(Clone, Copy)]
pub struct X {
    pub name: &'static str,
    pub cat: u8,
    pub key: u8,
    pub scale: u8,
    pub bpm: (u16, u16),
    pub tags: &'static str,
    pub body: B,
}

#[allow(clippy::too_many_arguments)]
pub const fn x(name: &'static str, cat: u8, key: u8, scale: u8, lo: u16, hi: u16, tags: &'static str, body: B) -> X {
    X { name, cat, key, scale, bpm: (lo, hi), tags, body }
}

const TABLES: [&[X]; 11] =
    [bass_a::T, bass_b::T, bass_c::T, bass_d::T, chords::T, melody::T, seqlead::T, buildups::T, drums::T, ambient::T, midi::T];

pub const COUNT: usize = {
    let mut n = 0;
    let mut i = 0;
    while i < TABLES.len() {
        n += TABLES[i].len();
        i += 1;
    }
    n
};

pub fn get(mut i: usize) -> Option<&'static X> {
    for t in TABLES {
        if i < t.len() {
            return Some(&t[i]);
        }
        i -= t.len();
    }
    None
}
