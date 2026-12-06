//! Standard MIDI files: note lists in and out, through `midly`.

use alloc::vec::Vec;
use midly::num::{u15, u24, u28, u4, u7};
use midly::{Format, Header, MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Note {
    pub start: u64,
    pub len: u64,
    pub pitch: u8,
    /// 1..=127
    pub vel: u8,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song {
    /// Sorted by start, then pitch; ticks at the requested resolution.
    pub notes: Vec<Note>,
    /// First tempo in the file.
    pub bpm: Option<f32>,
}

impl Song {
    pub fn end(&self) -> u64 {
        self.notes.iter().map(|n| n.start + n.len).max().unwrap_or(0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    NotMidi,
    Timecode,
}

fn rescale(t: u64, from: u64, to: u64) -> u64 {
    (t * to + from / 2) / from
}

/// Notes of every track, ticks rescaled to `ppq`. A note-on pairs with the first open note-off
/// of the same channel and key; notes left open at the end of a track are dropped.
pub fn parse(bytes: &[u8], ppq: u32) -> Result<Song, Error> {
    let smf = Smf::parse(bytes).map_err(|_| Error::NotMidi)?;
    let div = match smf.header.timing {
        Timing::Metrical(d) if d.as_int() > 0 => d.as_int() as u64,
        Timing::Metrical(_) => return Err(Error::NotMidi),
        Timing::Timecode(..) => return Err(Error::Timecode),
    };
    let mut song = Song::default();
    let mut raw: Vec<(u64, u64, u8, u8)> = Vec::new();
    for track in &smf.tracks {
        let mut tick = 0u64;
        let mut open: Vec<(u8, u8, u64, u8)> = Vec::new();
        for ev in track {
            tick += ev.delta.as_int() as u64;
            match ev.kind {
                TrackEventKind::Meta(MetaMessage::Tempo(us)) if song.bpm.is_none() && us.as_int() > 0 => {
                    song.bpm = Some(60_000_000.0 / us.as_int() as f32);
                }
                TrackEventKind::Midi { channel, message } => {
                    let ch = channel.as_int();
                    match message {
                        MidiMessage::NoteOn { key, vel } if vel.as_int() > 0 => {
                            open.push((ch, key.as_int(), tick, vel.as_int()))
                        }
                        MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } => {
                            let k = key.as_int();
                            if let Some(i) = open.iter().position(|o| o.0 == ch && o.1 == k) {
                                let (_, _, t0, v) = open.remove(i);
                                raw.push((t0, tick, k, v));
                            }
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    }
    let to = ppq.max(1) as u64;
    song.notes = raw
        .iter()
        .map(|&(t0, t1, pitch, vel)| Note {
            start: rescale(t0, div, to),
            len: rescale(t1 - t0, div, to).max(1),
            pitch,
            vel,
        })
        .collect();
    song.notes.sort_by_key(|n| (n.start, n.pitch));
    Ok(song)
}

/// Format 0 file at `ppq` with one tempo event; the track ends at `end` or the last note-off.
pub fn write(notes: &[Note], ppq: u16, bpm: f32, end: u64) -> Vec<u8> {
    let mut ev: Vec<(u64, bool, u8, u8)> = Vec::with_capacity(notes.len() * 2);
    for n in notes {
        ev.push((n.start, true, n.pitch.min(127), n.vel.clamp(1, 127)));
        ev.push((n.start + n.len.max(1), false, n.pitch.min(127), 0));
    }
    ev.sort_by_key(|e| (e.0, e.1));
    let us = (60_000_000.0 / bpm.clamp(20.0, 999.0) + 0.5) as u32;
    let mut track = Vec::with_capacity(ev.len() + 2);
    track.push(TrackEvent {
        delta: u28::new(0),
        kind: TrackEventKind::Meta(MetaMessage::Tempo(u24::new(us))),
    });
    let mut last = 0u64;
    for &(t, on, key, vel) in &ev {
        let message = if on {
            MidiMessage::NoteOn {
                key: u7::new(key),
                vel: u7::new(vel),
            }
        } else {
            MidiMessage::NoteOff {
                key: u7::new(key),
                vel: u7::new(0),
            }
        };
        track.push(TrackEvent {
            delta: u28::new((t - last) as u32),
            kind: TrackEventKind::Midi {
                channel: u4::new(0),
                message,
            },
        });
        last = t;
    }
    track.push(TrackEvent {
        delta: u28::new(end.saturating_sub(last) as u32),
        kind: TrackEventKind::Meta(MetaMessage::EndOfTrack),
    });
    let mut smf = Smf::new(Header::new(
        Format::SingleTrack,
        Timing::Metrical(u15::new(ppq.clamp(1, 0x7FFF))),
    ));
    smf.tracks.push(track);
    let mut out = Vec::new();
    let _ = smf.write(&mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn n(start: u64, len: u64, pitch: u8, vel: u8) -> Note {
        Note { start, len, pitch, vel }
    }

    #[test]
    fn round_trip_keeps_notes_and_tempo() {
        let notes = vec![n(0, 12, 36, 100), n(12, 24, 43, 64), n(12, 6, 48, 127)];
        let bytes = write(&notes, 96, 128.0, 96 * 4);
        assert_eq!(&bytes[..4], b"MThd");
        let song = parse(&bytes, 96).unwrap();
        assert_eq!(
            song.notes,
            vec![n(0, 12, 36, 100), n(12, 24, 43, 64), n(12, 6, 48, 127)]
        );
        assert!((song.bpm.unwrap() - 128.0).abs() < 0.01);
        let fine = parse(&bytes, 960).unwrap();
        assert_eq!(fine.notes[1], n(120, 240, 43, 64));
        assert_eq!(fine.end(), 360);
    }

    #[test]
    fn same_key_notes_pair_first_in_first_out_per_channel() {
        let ev = |delta: u32, ch: u8, on: bool, key: u8, vel: u8| TrackEvent {
            delta: u28::new(delta),
            kind: TrackEventKind::Midi {
                channel: u4::new(ch),
                message: if on {
                    MidiMessage::NoteOn {
                        key: u7::new(key),
                        vel: u7::new(vel),
                    }
                } else {
                    MidiMessage::NoteOff {
                        key: u7::new(key),
                        vel: u7::new(0),
                    }
                },
            },
        };
        let mut smf = Smf::new(Header::new(Format::Parallel, Timing::Metrical(u15::new(48))));
        smf.tracks.push(vec![
            ev(0, 0, true, 40, 90),
            ev(12, 0, true, 40, 80),
            ev(12, 1, true, 40, 70),
        ]);
        smf.tracks.push(vec![ev(0, 0, true, 50, 10)]);
        smf.tracks[0].extend([ev(12, 0, false, 40, 0), ev(12, 1, true, 40, 0), ev(12, 0, true, 40, 0)]);
        let mut bytes = Vec::new();
        smf.write(&mut bytes).unwrap();
        let song = parse(&bytes, 48).unwrap();
        assert_eq!(song.notes, vec![n(0, 36, 40, 90), n(12, 48, 40, 80), n(24, 24, 40, 70)]);
    }

    #[test]
    fn rejects_other_files_and_timecode() {
        assert_eq!(parse(b"RIFF....WAVE", 96), Err(Error::NotMidi));
        let smf = Smf::new(Header::new(
            Format::SingleTrack,
            Timing::Timecode(midly::Fps::Fps25, 40),
        ));
        let mut bytes = Vec::new();
        smf.write(&mut bytes).unwrap();
        assert_eq!(parse(&bytes, 96), Err(Error::Timecode));
    }
}
