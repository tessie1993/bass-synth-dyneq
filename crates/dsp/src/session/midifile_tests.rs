use super::midifile::*;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

mod smf_io {
    use super::*;

    fn vlq(mut v: u32) -> Vec<u8> {
        let mut out = vec![(v & 0x7F) as u8];
        v >>= 7;
        while v > 0 {
            out.insert(0, (v & 0x7F) as u8 | 0x80);
            v >>= 7;
        }
        out
    }

    fn header(format: u16, ntrks: u16, division: u16) -> Vec<u8> {
        let mut b = b"MThd".to_vec();
        b.extend_from_slice(&6u32.to_be_bytes());
        b.extend_from_slice(&format.to_be_bytes());
        b.extend_from_slice(&ntrks.to_be_bytes());
        b.extend_from_slice(&division.to_be_bytes());
        b
    }

    fn track(body: &[u8]) -> Vec<u8> {
        let mut b = b"MTrk".to_vec();
        b.extend_from_slice(&(body.len() as u32).to_be_bytes());
        b.extend_from_slice(body);
        b
    }

    fn file(format: u16, division: u16, bodies: &[Vec<u8>]) -> Vec<u8> {
        let mut b = header(format, bodies.len() as u16, division);
        for body in bodies {
            b.extend(track(body));
        }
        b
    }

    fn note(pitch: u8, start: i64, length: i64) -> Note {
        Note { pitch, velocity: 100, release_velocity: 64, channel: 0, start, length }
    }

    #[test]
    fn round_trip() {
        let mut seq = Sequence {
            notes: vec![
                note(60, 0, 480),
                Note { pitch: 64, velocity: 90, release_velocity: 30, channel: 3, start: 480, length: 960 },
                note(67, 960, 1),
                note(60, 1920, 240),
            ],
            ctrls: vec![
                CtrlEvent { tick: 0, channel: 0, kind: CtrlKind::Program, value: 5 },
                CtrlEvent { tick: 10, channel: 0, kind: CtrlKind::Cc(7), value: 100 },
                CtrlEvent { tick: 20, channel: 1, kind: CtrlKind::PitchBend, value: -8192 },
                CtrlEvent { tick: 30, channel: 1, kind: CtrlKind::PitchBend, value: 8191 },
                CtrlEvent { tick: 40, channel: 1, kind: CtrlKind::PitchBend, value: 0 },
                CtrlEvent { tick: 50, channel: 2, kind: CtrlKind::ChannelPressure, value: 77 },
                CtrlEvent { tick: 60, channel: 2, kind: CtrlKind::PolyPressure(61), value: 12 },
            ],
            ..Default::default()
        };
        seq.sort();
        let smf = Smf {
            format: 1,
            tracks: vec![
                SmfTrack { name: "Piano".into(), sequence: seq.clone() },
                SmfTrack { name: "Bass ♪".into(), sequence: Sequence { notes: vec![note(36, 100, 50)], ..Default::default() } },
            ],
            tempos: vec![(0, 120.0), (3840, 90.0)],
            meters: vec![(0, 4, 4), (3840, 6, 8)],
            markers: vec![(0, "Intro".into()), (7680, "Verse".into())],
            key_sigs: vec![(0, -3, true), (3840, 2, false)],
        };
        let bytes = write_smf(&smf).unwrap();
        let back = read_smf(&bytes).unwrap();
        assert_eq!(back.format, 1);
        assert_eq!(back.tracks.len(), 2);
        assert_eq!(back.tracks[0].name, "Piano");
        assert_eq!(back.tracks[0].sequence, seq);
        assert_eq!(back.tracks[1].name, "Bass ♪");
        assert_eq!(back.tracks[1].sequence.notes, vec![note(36, 100, 50)]);
        assert_eq!(back.tempos.len(), 2);
        assert!((back.tempos[0].1 - 120.0).abs() < 1e-9);
        assert!((back.tempos[1].1 - 90.0).abs() < 1e-3);
        assert_eq!(back.tempos[1].0, 3840);
        assert_eq!(back.meters, smf.meters);
        assert_eq!(back.markers, smf.markers);
        assert_eq!(back.key_sigs, smf.key_sigs);
        // Writing again is byte-identical.
        let mut again = back.clone();
        again.tempos = smf.tempos.clone();
        assert_eq!(write_smf(&again).unwrap(), bytes);
    }

    #[test]
    fn first_track_name_wins_and_ignored_meta_preserves_following_notes() {
        let meta = |kind, data: &[u8]| [vec![0, 0xFF, kind], vlq(data.len() as u32), data.to_vec()].concat();
        for first in [&b"First"[..], &b""[..], &[0xFF][..]] {
            let body = [
                meta(0x03, first),
                meta(0x03, b"Second"),
                meta(0x7F, &[0x03, 0xFF, 0x2F]), // Unhandled metadata must remain ignored.
                vec![0, 0x90, 60, 100, 16, 0x80, 60, 64, 0, 0xFF, 0x2F, 0],
            ]
            .concat();
            let smf = read_smf(&file(0, 960, &[body])).unwrap();
            assert_eq!(smf.tracks.len(), 1);
            assert_eq!(smf.tracks[0].name, String::from_utf8_lossy(first));
            assert_eq!(smf.tracks[0].sequence.notes, vec![note(60, 0, 16)]);
        }
    }

    #[test]
    fn write_rejects_bad_values() {
        let bad_tempo = Smf { tempos: vec![(0, 0.0)], ..Default::default() };
        assert!(write_smf(&bad_tempo).is_err());
        let nan_tempo = Smf { tempos: vec![(0, f64::NAN)], ..Default::default() };
        assert!(write_smf(&nan_tempo).is_err());
        let bad_meter = Smf { meters: vec![(0, 4, 3)], ..Default::default() };
        assert!(write_smf(&bad_meter).is_err());
        let huge_gap = Smf {
            tracks: vec![SmfTrack { name: String::new(), sequence: Sequence { notes: vec![note(60, 0x1000_0000, 10)], ..Default::default() } }],
            ..Default::default()
        };
        assert!(write_smf(&huge_gap).is_err());
    }

    #[test]
    fn division_conversion_480_to_960() {
        // Note at tick 480 (one quarter at 480 PPQ), length 240.
        let body = [vlq(480), vec![0x90, 60, 100], vlq(240), vec![0x80, 60, 0], vec![0, 0xFF, 0x2F, 0]].concat();
        let smf = read_smf(&file(0, 480, &[body])).unwrap();
        assert_eq!(smf.tracks.len(), 1);
        assert_eq!(smf.tracks[0].sequence.notes, vec![Note { pitch: 60, velocity: 100, release_velocity: 0, channel: 0, start: 960, length: 480 }]);
    }

    #[test]
    fn division_conversion_96_and_smpte() {
        let body = [vlq(96), vec![0x90, 60, 100], vlq(48), vec![0x80, 60, 64]].concat();
        let smf = read_smf(&file(0, 96, std::slice::from_ref(&body))).unwrap();
        assert_eq!(smf.tracks[0].sequence.notes[0].start, 960);
        assert_eq!(smf.tracks[0].sequence.notes[0].length, 480);

        // SMPTE 25 fps, 40 ticks/frame = 1000 ticks/s; 96 ticks = 96 ms; at 120 bpm 0.5 s = 960 ticks.
        let div = u16::from_be_bytes([(-25i8) as u8, 40]);
        let body = [vlq(500), vec![0x90, 60, 100], vlq(250), vec![0x80, 60, 64]].concat();
        let smf = read_smf(&file(0, div, &[body])).unwrap();
        assert_eq!(smf.tracks[0].sequence.notes[0].start, 960);
        assert_eq!(smf.tracks[0].sequence.notes[0].length, 480);
    }

    #[test]
    fn smpte_division_rejects_undefined_frame_rates() {
        let body = vec![0, 0x90, 60, 100, 40, 0x80, 60, 64, 0, 0xFF, 0x2F, 0];
        for high in 0x80..=0xFF {
            if [(-24i8) as u8, (-25i8) as u8, (-29i8) as u8, (-30i8) as u8].contains(&high) {
                continue;
            }
            let division = u16::from_be_bytes([high, 40]);
            assert!(matches!(read_smf(&file(0, division, std::slice::from_ref(&body))), Err(MidiError::Invalid { offset: 12, .. })), "{division:#06x}");
        }
    }

    #[test]
    fn smpte_division_keeps_all_four_standard_frame_rates() {
        for (fps, file_ticks, model_ticks) in [(24i8, 960, 1920), (25, 1000, 1920), (29, 1200, 1922), (30, 1200, 1920)] {
            let body = [vec![0, 0x90, 60, 100], vlq(file_ticks), vec![0x80, 60, 64, 0, 0xFF, 0x2F, 0]].concat();
            let division = u16::from_be_bytes([(-fps) as u8, 40]);
            let smf = read_smf(&file(0, division, std::slice::from_ref(&body))).unwrap();
            assert_eq!(smf.tracks[0].sequence.notes, vec![note(60, 0, model_ticks)], "{fps} fps");
            assert!(read_smf(&file(0, u16::from_be_bytes([(-fps) as u8, 0]), std::slice::from_ref(&body))).is_err());
        }
    }

    #[test]
    fn running_status_and_velocity_zero_note_off() {
        // Note-on with running status for both on and off (velocity 0).
        let body = [
            vec![0x00, 0x91, 60, 100], // on C3 ch1
            vec![0x00, 64, 90],        // running: on E3
            vlq(960),
            vec![60, 0], // running: note-on vel 0 = off C3
            vec![0x00, 64, 0],
            vec![0x00, 0xB1, 7, 100], // CC7
            vec![0x10, 10, 64],       // running CC10
        ]
        .concat();
        let smf = read_smf(&file(0, 960, &[body])).unwrap();
        let seq = &smf.tracks[0].sequence;
        assert_eq!(
            seq.notes,
            vec![
                Note { pitch: 60, velocity: 100, release_velocity: 64, channel: 1, start: 0, length: 960 },
                Note { pitch: 64, velocity: 90, release_velocity: 64, channel: 1, start: 0, length: 960 },
            ]
        );
        assert_eq!(
            seq.ctrls,
            vec![
                CtrlEvent { tick: 960, channel: 1, kind: CtrlKind::Cc(7), value: 100 },
                CtrlEvent { tick: 976, channel: 1, kind: CtrlKind::Cc(10), value: 64 },
            ]
        );
    }

    #[test]
    fn meta_cancels_running_status() {
        let body = [vec![0x00, 0x90, 60, 100], vec![0x00, 0xFF, 0x01, 0x01, b'x'], vec![0x00, 60, 0]].concat();
        assert!(read_smf(&file(0, 960, &[body])).is_err());
    }

    #[test]
    fn unmatched_note_off_ignored_and_hanging_notes_closed() {
        let body = [
            vec![0x00, 0x80, 50, 0],   // unmatched off
            vec![0x00, 0x90, 60, 100], // hanging
            vlq(100),
            vec![0x90, 62, 100],
            vlq(100),
            vec![0x80, 62, 10],
            vlq(800),
            vec![0xFF, 0x2F, 0x00],
        ]
        .concat();
        let smf = read_smf(&file(0, 960, &[body])).unwrap();
        let notes = &smf.tracks[0].sequence.notes;
        assert_eq!(notes.len(), 2);
        assert_eq!(notes[0], Note { pitch: 60, velocity: 100, release_velocity: 64, channel: 0, start: 0, length: 1000 });
        assert_eq!(notes[1], Note { pitch: 62, velocity: 100, release_velocity: 10, channel: 0, start: 100, length: 100 });
    }

    #[test]
    fn overlapping_same_pitch_fifo_and_zero_length() {
        let body = [
            vec![0x00, 0x90, 60, 100],
            vec![0x10, 0x90, 60, 80],
            vec![0x10, 0x80, 60, 0],
            vec![0x10, 0x80, 60, 0],
            vec![0x00, 0x90, 70, 1],
            vec![0x00, 0x80, 70, 0],
        ]
        .concat();
        let smf = read_smf(&file(0, 960, &[body])).unwrap();
        let notes = &smf.tracks[0].sequence.notes;
        assert_eq!((notes[0].start, notes[0].length, notes[0].velocity), (0, 32, 100));
        assert_eq!((notes[1].start, notes[1].length, notes[1].velocity), (16, 32, 80));
        assert_eq!((notes[2].pitch, notes[2].length), (70, 1));
    }

    #[test]
    fn format1_conductor_folded_and_unknown_chunks_skipped() {
        let conductor = [
            vec![0x00, 0xFF, 0x51, 0x03, 0x07, 0xA1, 0x20], // 500000 us = 120 bpm
            vec![0x00, 0xFF, 0x58, 0x04, 3, 2, 24, 8],      // 3/4
            vec![0x00, 0xFF, 0x2F, 0x00],
        ]
        .concat();
        let t1 = [vec![0x00, 0xFF, 0x03, 0x03], b"Org".to_vec(), vec![0x00, 0x90, 60, 100, 0x60, 0x80, 60, 0]].concat();
        let mut bytes = header(1, 2, 960);
        bytes.extend(track(&conductor));
        bytes.extend(b"XFIH\x00\x00\x00\x03abc");
        bytes.extend(track(&t1));
        let smf = read_smf(&bytes).unwrap();
        assert_eq!(smf.tracks.len(), 1);
        assert_eq!(smf.tracks[0].name, "Org");
        assert_eq!(smf.tempos, vec![(0, 120.0)]);
        assert_eq!(smf.meters, vec![(0, 3, 4)]);
    }

    #[test]
    fn sysex_skipped() {
        let body = [vec![0x00, 0xF0, 0x03, 0x7E, 0x7F, 0xF7], vec![0x00, 0x90, 60, 100, 0x10, 0x80, 60, 0]].concat();
        let smf = read_smf(&file(0, 960, &[body])).unwrap();
        assert_eq!(smf.tracks[0].sequence.notes.len(), 1);
    }

    #[test]
    fn malformed_inputs_are_errors() {
        assert!(matches!(read_smf(b""), Err(MidiError::NotSmf)));
        assert!(matches!(read_smf(b"RIFF\x00\x00\x00\x06"), Err(MidiError::NotSmf)));
        // Header truncated.
        assert!(read_smf(b"MThd\x00\x00\x00\x06\x00\x01").is_err());
        // Header length < 6.
        assert!(read_smf(b"MThd\x00\x00\x00\x02\x00\x01").is_err());
        // Division 0.
        assert!(read_smf(&header(0, 0, 0)).is_err());
        // Format 3.
        assert!(read_smf(&header(3, 0, 96)).is_err());
        // Chunk length larger than the data.
        let mut b = header(0, 1, 96);
        b.extend(b"MTrk\xFF\xFF\xFF\xF0\x00\x90");
        assert!(matches!(read_smf(&b), Err(MidiError::BadChunkLength { .. })));
        // Truncated chunk header.
        let mut b = header(0, 1, 96);
        b.extend(b"MTr");
        assert!(read_smf(&b).is_err());
        // Huge VLQ (5 continuation bytes).
        let body = vec![0xFF, 0xFF, 0xFF, 0xFF, 0x7F, 0x90, 60, 100];
        assert!(matches!(read_smf(&file(0, 96, &[body])), Err(MidiError::VlqTooLong(_))));
        // Meta length past the end of the track.
        let body = vec![0x00, 0xFF, 0x03, 0x7F, b'a'];
        assert!(matches!(read_smf(&file(0, 96, &[body])), Err(MidiError::Truncated(_))));
        // Truncated channel message.
        let body = vec![0x00, 0x90, 60];
        assert!(read_smf(&file(0, 96, &[body])).is_err());
        // Data byte with no running status.
        let body = vec![0x00, 60, 100];
        assert!(read_smf(&file(0, 96, &[body])).is_err());
        // System common inside a track.
        let body = vec![0x00, 0xF2, 0, 0];
        assert!(read_smf(&file(0, 96, &[body])).is_err());
        // Header only (no tracks) is fine.
        assert_eq!(read_smf(&header(1, 0, 96)).unwrap().tracks.len(), 0);
    }

    #[test]
    fn event_cap_reached_is_error() {
        // MAX_EVENTS + 1 one-byte running-status program changes (2 bytes each with delta).
        let mut body = vec![0x00, 0xC0, 0x00];
        body.reserve(MAX_EVENTS * 2);
        for _ in 0..MAX_EVENTS {
            body.extend_from_slice(&[0x00, 0x01]);
        }
        assert!(matches!(read_smf(&file(0, 96, &[body])), Err(MidiError::TooManyEvents(_))));
    }

    #[test]
    fn random_bytes_never_panic() {
        let mut r = Rng(0x1234_5678_9ABC_DEF1);
        for _ in 0..512 {
            let n = (r.next() % 512) as usize;
            let data: Vec<u8> = (0..n).map(|_| r.next() as u8).collect();
            let _ = read_smf(&data);
            let div = r.next() as u16;
            let fmt = (r.next() % 4) as u16;
            let _ = read_smf(&file(fmt, div, &[data]));
        }
    }

    #[test]
    fn written_files_read_back() {
        let mut r = Rng(0x0DDB_A11);
        for _ in 0..256 {
            let k = (r.next() % 64) as usize;
            let notes: Vec<Note> = (0..k)
                .map(|_| Note { pitch: (r.next() % 128) as u8, velocity: 1 + (r.next() % 127) as u8, release_velocity: 64, channel: (r.next() % 16) as u8, start: (r.next() % 100_000) as i64, length: 1 + (r.next() % 10_000) as i64 })
                .collect();
            let mut seq = Sequence { notes, ctrls: vec![], ..Default::default() };
            seq.remove_duplicates();
            let smf = Smf { format: 1, tracks: vec![SmfTrack { name: "t".into(), sequence: seq.clone() }], ..Default::default() };
            let back = read_smf(&write_smf(&smf).unwrap()).unwrap();
            let got = back.tracks.first().map(|t| t.sequence.notes.clone()).unwrap_or_default();
            assert_eq!(got.len(), seq.notes.len());
            let mut a: Vec<_> = got.iter().map(|n| (n.start, n.pitch, n.channel)).collect();
            let mut b: Vec<_> = seq.notes.iter().map(|n| (n.start, n.pitch, n.channel)).collect();
            a.sort();
            b.sort();
            assert_eq!(a, b);
        }
    }

    /// Out-of-range pitches, release velocities and controller numbers clamp to 127 instead of
    /// wrapping into other notes and controllers (128 & 0x7F would be 0).
    #[test]
    fn writer_clamps_out_of_range_data_bytes() {
        for raw in [127u8, 128, 255] {
            let mut seq = Sequence::default();
            seq.notes.push(Note { pitch: raw, velocity: 100, release_velocity: raw, channel: 0, start: 0, length: 960 });
            seq.ctrls.push(CtrlEvent { tick: 0, channel: 0, kind: CtrlKind::Cc(raw), value: 64 });
            seq.ctrls.push(CtrlEvent { tick: 0, channel: 0, kind: CtrlKind::PolyPressure(raw), value: 64 });
            let smf = Smf { tracks: vec![SmfTrack { name: String::new(), sequence: seq }], ..Smf::default() };
            let back = read_smf(&write_smf(&smf).unwrap()).unwrap();
            let s = &back.tracks.last().unwrap().sequence;
            assert_eq!((s.notes[0].pitch, s.notes[0].release_velocity), (127, 127), "input {raw}");
            let kinds: Vec<CtrlKind> = s.ctrls.iter().map(|c| c.kind).collect();
            assert!(kinds.contains(&CtrlKind::Cc(127)) && kinds.contains(&CtrlKind::PolyPressure(127)), "input {raw}: {kinds:?}");
        }
    }

    #[test]
    fn track_cap_reached_is_error() {
        let at_limit = file(1, 480, &vec![Vec::new(); MAX_TRACKS]);
        assert!(read_smf(&at_limit).is_ok());
        let mut over = at_limit;
        over.extend(track(&[]));
        assert_eq!(read_smf(&over), Err(MidiError::TooManyTracks(MAX_TRACKS)));
    }

}

mod lenient {
    use super::*;


    fn chunk(out: &mut Vec<u8>, id: &[u8; 4], body: &[u8]) {
        out.extend_from_slice(id);
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        out.extend_from_slice(body);
    }

    /// A file of the given format and division with these track bodies (End of Track is added).
    fn file(format: u16, division: u16, tracks: &[&[u8]]) -> Vec<u8> {
        let mut out = Vec::new();
        let header = [format.to_be_bytes(), (tracks.len() as u16).to_be_bytes(), division.to_be_bytes()].concat();
        chunk(&mut out, b"MThd", &header);
        for body in tracks {
            chunk(&mut out, b"MTrk", &[body, &[0x00, 0xFF, 0x2F, 0x00][..]].concat());
        }
        out
    }

    /// The pitches of each track that has notes.
    fn keys(smf: &Smf) -> Vec<Vec<u8>> {
        smf.tracks.iter().filter(|t| !t.sequence.notes.is_empty()).map(|t| t.sequence.notes.iter().map(|n| n.pitch).collect()).collect()
    }

    const ONE: &[u8] = &[0x00, 0x90, 60, 100, 0x60, 0x80, 60, 0];
    const TWO: &[u8] = &[0x00, 0x91, 62, 100, 0x60, 0x81, 62, 0];

    #[test]
    fn a_sound_file_reads_the_same_either_way_without_warnings() {
        let good = file(1, 96, &[ONE, TWO]);
        let LenientRead { smf, warnings, end, over_limit, .. } = read_smf_lenient(&good).unwrap();
        assert_eq!((keys(&smf), warnings.len(), over_limit), (vec![vec![60], vec![62]], 0, false));
        assert_eq!(smf, read_smf(&good).unwrap());
        assert_eq!(end, 960, "the End of Track tick, at 960 ticks a quarter");
    }

    #[test]
    fn damaged_files_give_what_can_be_read_and_say_what_could_not() {
        let good = file(1, 96, &[ONE, TWO]);
        let both = vec![vec![60], vec![62]];

        // Garbage after the last chunk, long or short: strict refuses, lenient warns once.
        for junk in [&b"\0\0\0"[..], &b"garbage that is no chunk at all"[..], &[0xFF; 9][..]] {
            let bytes = [&good[..], junk].concat();
            assert!(read_smf(&bytes).is_err(), "{junk:?}");
            let LenientRead { smf, warnings, .. } = read_smf_lenient(&bytes).unwrap();
            assert_eq!((keys(&smf), warnings.len()), (both.clone(), 1), "{junk:?}: {warnings:?}");
        }
        // A chunk of another kind between the tracks is skipped without a word.
        let mut alien = file(1, 96, &[ONE]);
        chunk(&mut alien, b"XFIH", &[1, 2, 3]);
        chunk(&mut alien, b"MTrk", &[TWO, &[0x00, 0xFF, 0x2F, 0x00][..]].concat());
        let LenientRead { smf, warnings, .. } = read_smf_lenient(&alien).unwrap();
        assert_eq!((keys(&smf), warnings.len()), (both.clone(), 0));

        // The first track's length says too much (it swallows the second), too little, or nothing.
        let len_at = 14 + 4;
        for (len, tracks) in [(15u32, both.clone()), (200, both.clone()), (u32::MAX, both.clone()), (6, both.clone()), (0, vec![vec![62]])] {
            let mut bad = good.clone();
            bad[len_at..len_at + 4].copy_from_slice(&len.to_be_bytes());
            let LenientRead { smf, warnings, .. } = read_smf_lenient(&bad).unwrap();
            assert_eq!(keys(&smf), tracks, "length {len}: {warnings:?}");
            assert!(!warnings.is_empty(), "length {len}");
        }
        // A file cut inside its last track keeps the notes before the cut, the open one ending there.
        let LenientRead { smf: cut, warnings, .. } = read_smf_lenient(&good[..good.len() - 7]).unwrap();
        assert!(read_smf(&good[..good.len() - 7]).is_err());
        assert_eq!((keys(&cut), cut.tracks[1].sequence.notes[0].length), (both.clone(), 960));
        assert!(warnings.iter().any(|w| w.contains("track 2")), "{warnings:?}");
        // A data byte before any status, and a system message that has no place in a file.
        for bad in [&[0x00, 60, 100][..], &[0x00, 0x90, 60, 100, 0x00, 0xF8, 0x00, 0x90, 62, 100][..]] {
            let bytes = file(1, 96, &[bad, TWO]);
            assert!(read_smf(&bytes).is_err());
            let LenientRead { smf, warnings, .. } = read_smf_lenient(&bytes).unwrap();
            assert!(warnings.iter().any(|w| w.contains("no event")) && keys(&smf).last() == Some(&vec![62]), "{warnings:?}");
        }
        // A header with a wrong length, and one that is longer than six bytes.
        let mut long = good.clone();
        long[4..8].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(matches!(read_smf(&long), Err(MidiError::BadChunkLength { .. })));
        assert_eq!(keys(&read_smf_lenient(&long).unwrap().smf), both);
        let mut roomy = Vec::new();
        chunk(&mut roomy, b"MThd", &[0, 1, 0, 1, 0, 96, 9, 9]);
        roomy.extend_from_slice(&good[14..]);
        assert_eq!(keys(&read_smf_lenient(&roomy).unwrap().smf), both);
        // Formats: 2 is read side by side, an unknown one as 1, both with a word about it.
        let two = read_smf_lenient(&file(2, 96, &[ONE, TWO])).map(|r| (r.smf.format, r.smf.tracks.len(), r.warnings.len()));
        assert_eq!(two, Ok((2, 2, 1)));
        assert_eq!(read_smf_lenient(&file(7, 96, &[ONE])).map(|r| (r.smf.format, r.warnings.len())), Ok((1, 1)));
        assert!(read_smf(&file(7, 96, &[ONE])).is_err());
        // Not a MIDI file at all stays an error.
        assert_eq!(read_smf_lenient(b"RIFFxxxxWAVE").err(), Some(MidiError::NotSmf));
        assert!(read_smf_lenient(b"MThd\0\0\0\x06\0\x01").is_err());
    }

    #[test]
    fn names_instruments_and_lyrics() {
        let body = [
            &[0x00, 0xFF, 0x03, 0x04][..],
            b"Lead",
            &[0x00, 0xFF, 0x04, 0x03],
            b"Sax",
            &[0x00, 0xFF, 0x05, 0x02, b'l', b'a', 0x00, 0x90, 60, 1, 0x01, 60, 0],
        ]
        .concat();
        let LenientRead { smf, warnings, instruments, .. } = read_smf_lenient(&file(1, 96, &[&body])).unwrap();
        assert_eq!((smf.tracks[0].name.as_str(), instruments), ("Lead", vec!["Sax".to_string()]));
        assert_eq!(warnings, ["1 lyrics were left out"]);
        // One instrument entry per kept track: the folded conductor track has none.
        let conductor = [0x00, 0xFF, 0x51, 0x03, 0x07, 0xA1, 0x20];
        let read = read_smf_lenient(&file(1, 96, &[&conductor, &body, &[0x00, 0x90, 62, 1, 0x01, 62, 0]])).unwrap();
        assert_eq!((read.smf.tracks.len(), read.instruments), (2, vec!["Sax".to_string(), String::new()]));
    }

    /// Three bytes a note-on under running status: more events than are read. Built once for the tests that need it.
    fn event_flood_body() -> &'static [u8] {
        static BODY: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
        BODY.get_or_init(|| {
            let mut body = vec![0x00, 0x90, 60, 100];
            body.extend((0..MAX_EVENTS + 1).flat_map(|i| [0x00, (i % 128) as u8, 1]));
            body
        })
    }

    #[test]
    fn a_file_of_any_size_is_read_into_a_bounded_number_of_events_and_warnings() {
        let body = event_flood_body();
        let LenientRead { smf, warnings, over_limit, .. } = read_smf_lenient(&file(1, 96, &[body])).unwrap();
        assert_eq!(smf.tracks[0].sequence.notes.len(), MAX_EVENTS);
        assert!(warnings.iter().any(|w| w.contains("more events")), "{warnings:?}");
        assert!(over_limit, "the event limit left events out");
        // Tracks of nothing, by the thousand: the count stops the reading.
        let LenientRead { smf, warnings, over_limit, .. } = read_smf_lenient(&file(1, 96, &vec![&[][..]; MAX_TRACKS + 5])).unwrap();
        assert!(smf.tracks.len() < MAX_TRACKS && warnings.iter().any(|w| w.contains("tracks")));
        assert!(over_limit, "the track limit left tracks out");
        // Every track damaged: never more than MAX_WARNINGS words, and no limit was reached.
        let LenientRead { warnings, over_limit, .. } = read_smf_lenient(&file(1, 96, &vec![&[0x00, 60][..]; 100])).unwrap();
        assert_eq!(warnings.len(), MAX_WARNINGS);
        assert!(!over_limit);
    }

    #[test]
    fn a_limit_reached_after_the_warnings_are_full_is_still_reported() {
        // MAX_WARNINGS damaged tracks fill the warnings; the track after them holds more events than are
        // read, so its warning is dropped, and over_limit is what says the file was cut.
        let body = event_flood_body();
        let mut tracks = vec![&[0x00, 60][..]; MAX_WARNINGS];
        tracks.push(body);
        let LenientRead { warnings, over_limit, .. } = read_smf_lenient(&file(1, 96, &tracks)).unwrap();
        assert_eq!(warnings.len(), MAX_WARNINGS);
        assert!(!warnings.iter().any(|w| w.contains("more events")), "the test needs the limit's warning dropped: {warnings:?}");
        assert!(over_limit);
        // The strict reader stops at the first damaged track, before the limit.
        assert!(!matches!(read_smf(&file(1, 96, &tracks)), Err(MidiError::TooManyEvents(_)) | Ok(_)));
    }

    #[test]
    fn damaged_files_never_panic() {
        let good = file(1, 96, &[ONE, TWO]);
        for cut in 0..good.len() {
            let _ = read_smf_lenient(&good[..cut]);
        }
        for i in 0..good.len() {
            for mask in [0xFF, 0x80, 0x01] {
                let mut bad = good.clone();
                bad[i] ^= mask;
                let _ = read_smf_lenient(&bad);
            }
        }
    }

    #[test]
    fn format_0_is_written_as_one_track_and_reads_back() {
        let note = |pitch, channel, start| Note { pitch, velocity: 100, release_velocity: 64, channel, start, length: 480 };
        let track = |name: &str, n: Note| SmfTrack { name: name.into(), sequence: Sequence { notes: vec![n], ..Default::default() } };
        let smf = Smf {
            format: 0,
            tracks: vec![track("A", note(60, 0, 0)), track("B", note(64, 1, 960))],
            tempos: vec![(0, 120.0)],
            markers: vec![(960, "B".into())],
            ..Smf::default()
        };
        let bytes = write_smf(&smf).unwrap();
        assert_eq!(&bytes[8..12], &[0, 0, 0, 1], "format 0, one track");
        let back = read_smf(&bytes).unwrap();
        assert_eq!((back.format, back.tracks.len()), (0, 1));
        let notes: Vec<(u8, u8, i64)> = back.tracks[0].sequence.notes.iter().map(|n| (n.pitch, n.channel, n.start)).collect();
        assert_eq!(notes, [(60, 0, 0), (64, 1, 960)]);
        assert_eq!((back.tempos.len(), back.markers.clone()), (1, vec![(960, "B".to_string())]));
        // Any other format is written as format 1.
        assert_eq!(&write_smf(&Smf { format: 2, ..smf }).unwrap()[8..12], &[0, 1, 0, 3]);
    }

}

mod sequence {
    use super::*;

    fn n(pitch: u8, start: i64, length: i64) -> Note {
        Note { pitch, velocity: 100, release_velocity: 64, channel: 0, start, length }
    }

    fn starts(notes: &[Note]) -> Vec<i64> {
        notes.iter().map(|n| n.start).collect()
    }

    #[test]
    fn sequence_helpers() {
        let mut seq = Sequence {
            notes: vec![n(64, 100, 50), n(60, 100, 10), n(60, 100, 30), n(60, 0, 10), Note { channel: 2, ..n(60, 0, 10) }],
            ctrls: vec![
                CtrlEvent { tick: 500, channel: 0, kind: CtrlKind::Cc(1), value: 1 },
                CtrlEvent { tick: 5, channel: 0, kind: CtrlKind::Cc(1), value: 2 },
                CtrlEvent { tick: 500, channel: 0, kind: CtrlKind::Cc(1), value: 3 },
                CtrlEvent { tick: 500, channel: 0, kind: CtrlKind::Cc(2), value: 4 },
            ],
            ..Default::default()
        };
        assert_eq!(seq.end_tick(), 500);
        seq.sort();
        assert_eq!(starts(&seq.notes), vec![0, 0, 100, 100, 100]);
        assert_eq!(seq.notes[2].pitch, 60);
        assert_eq!(seq.notes_in(0, 100).count(), 2);
        assert_eq!(seq.notes_overlapping(105, 106).count(), 3);

        let removed = seq.remove_duplicates();
        assert_eq!(removed, 2);
        assert_eq!(seq.notes.len(), 4);
        let kept = seq.notes.iter().find(|n| n.start == 100 && n.pitch == 60).unwrap();
        assert_eq!(kept.length, 30);
        assert_eq!(seq.ctrls.iter().map(|c| c.value).collect::<Vec<_>>(), vec![2, 3, 4]);
        assert_eq!(seq.remove_duplicates(), 0);
        assert_eq!(Sequence::default().end_tick(), 0);
    }


    #[test]
    fn remove_duplicates_handles_a_large_same_tick_controller_group() {
        // Every channel x controller number at one tick, twice: the second copy of each wins. A
        // rescan of the tick's kept events per incoming event would make this quadratic.
        let keys: Vec<(u8, u8)> = (0..=255u8).flat_map(|ch| (0..=255u8).map(move |cc| (ch, cc))).collect();
        let ctrls = [0, 1]
            .iter()
            .flat_map(|&pass| keys.iter().map(move |&(channel, cc)| CtrlEvent { tick: 7, channel, kind: CtrlKind::Cc(cc), value: pass }))
            .collect();
        let mut seq = Sequence { notes: Vec::new(), ctrls, ..Default::default() };
        let start = std::time::Instant::now();
        assert_eq!(seq.remove_duplicates(), keys.len());
        assert!(start.elapsed() < std::time::Duration::from_secs(10), "{:?}", start.elapsed());
        assert_eq!(seq.ctrls.len(), keys.len());
        assert!(seq.ctrls.iter().all(|c| c.value == 1));
    }

    #[test]
    fn remove_duplicates_matches_a_per_tick_rescan_on_mixed_ticks() {
        // The straightforward per-tick rescan the indexed version replaced, kept as an oracle.
        fn reference(mut ctrls: Vec<CtrlEvent>) -> Vec<CtrlEvent> {
            ctrls.sort_by_key(|c| c.tick);
            let key = |k: CtrlKind| match k {
                CtrlKind::Cc(n) => (0, n),
                CtrlKind::PitchBend => (1, 0),
                CtrlKind::ChannelPressure => (2, 0),
                CtrlKind::PolyPressure(p) => (3, p),
                CtrlKind::Program => (4, 0),
            };
            let mut kept: Vec<CtrlEvent> = Vec::new();
            for c in ctrls {
                match kept.iter_mut().rev().take_while(|k| k.tick == c.tick).find(|k| k.channel == c.channel && key(k.kind) == key(c.kind)) {
                    Some(slot) => *slot = c,
                    None => kept.push(c),
                }
            }
            kept
        }

        // Few ticks, channels and kinds, so the same key recurs both within a tick (interleaved with
        // other keys) and across ticks; unsorted input from a fixed xorshift stream.
        let mut state = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let kinds = |r: u64| match r % 5 {
            0 => CtrlKind::Cc((r >> 8) as u8 % 4),
            1 => CtrlKind::PitchBend,
            2 => CtrlKind::ChannelPressure,
            3 => CtrlKind::PolyPressure((r >> 8) as u8 % 4),
            _ => CtrlKind::Program,
        };
        for round in 0..200 {
            let mut ctrls = Vec::new();
            for i in 0..(next() % 64) {
                let r = next();
                ctrls.push(CtrlEvent { tick: (r % 6) as i64 - 2, channel: (r >> 16) as u8 % 3, kind: kinds(r >> 24), value: (round * 100 + i) as i32 });
            }
            let mut seq = Sequence { notes: Vec::new(), ctrls: ctrls.clone(), ..Default::default() };
            let removed = seq.remove_duplicates();
            let expected = reference(ctrls.clone());
            assert_eq!(seq.ctrls, expected, "round {round}");
            assert_eq!(removed, ctrls.len() - expected.len(), "round {round}");
        }
    }

}

mod sysex {
    use super::*;

    fn file(format: u16, bodies: &[Vec<u8>]) -> Vec<u8> {
        let mut bytes = b"MThd\0\0\0\x06".to_vec();
        bytes.extend_from_slice(&format.to_be_bytes());
        bytes.extend_from_slice(&(bodies.len() as u16).to_be_bytes());
        bytes.extend_from_slice(&960u16.to_be_bytes());
        for body in bodies {
            bytes.extend_from_slice(b"MTrk");
            bytes.extend_from_slice(&(body.len() as u32).to_be_bytes());
            bytes.extend_from_slice(body);
        }
        bytes
    }

    #[test]
    fn sysex_only_first_track_is_not_folded_into_the_conductor() {
        let bytes = file(1, &[vec![0, 0xF0, 2, 0x43, 0xF7, 0, 0xFF, 0x2F, 0], vec![0, 0x90, 60, 100, 1, 0x80, 60, 64, 0, 0xFF, 0x2F, 0]]);
        let smf = read_smf(&bytes).unwrap();
        assert_eq!(smf.tracks.len(), 2);
        assert_eq!(smf.tracks[0].sequence.sysex[0].data, [0x43, 0xF7]);
        let back = read_smf(&write_smf(&smf).unwrap()).unwrap();
        assert_eq!(back, smf);
    }

    #[test]
    fn split_f0_f7_and_escape_packets_keep_bytes_and_ticks_in_both_readers() {
        let bytes = file(0, &[vec![0, 0xF0, 3, 0x43, 0x10, 0x4C, 0x87, 0x40, 0xF7, 5, 0, 0, 0x7E, 0, 0xF7, 0, 0xF7, 1, 0xF8, 0, 0xFF, 0x2F, 0]]);
        let smf = read_smf(&bytes).unwrap();
        let packets = &smf.tracks[0].sequence.sysex;
        assert_eq!(packets.iter().map(|p| (p.tick, p.status)).collect::<Vec<_>>(), [(0, 0xF0), (960, 0xF7), (960, 0xF7)]);
        assert_eq!(packets[2].data, [0xF8]);
        assert_eq!(smf.tracks[0].sequence.end_tick(), 960);
        assert_eq!(read_smf_lenient(&bytes).unwrap().smf, smf);
        assert_eq!(read_smf(&write_smf(&smf).unwrap()).unwrap(), smf);
    }

    #[test]
    fn truncated_packet_is_not_invented_by_lenient_import() {
        let bytes = file(0, &[vec![0, 0xF0, 1, 0x43, 0, 0xF7, 4, 0xF7]]);
        assert!(read_smf(&bytes).is_err());
        let read = read_smf_lenient(&bytes).unwrap();
        assert_eq!(read.smf.tracks[0].sequence.sysex.len(), 1);
        assert!(!read.warnings.is_empty());
    }

    #[test]
    fn sysex_limit_is_shared_across_tracks_and_reported_by_lenient_import() {
        let mut body = vec![0, 0xF0, 0x88, 0x80, 0x80, 0]; // 16 MiB VLQ
        body.resize(body.len() + MAX_SYSEX_BYTES, 0x01);
        body.extend_from_slice(&[0, 0xFF, 0x2F, 0]);
        let bytes = file(1, &[body, vec![0, 0xF7, 1, 0xF7, 0, 0xFF, 0x2F, 0]]);
        assert_eq!(read_smf(&bytes), Err(MidiError::SysExTooLarge(MAX_SYSEX_BYTES)));
        assert!(read_smf_lenient(&bytes).unwrap().over_limit);
    }

    #[test]
    fn same_tick_setup_packets_precede_program_changes_and_notes() {
        let mut smf = Smf::default();
        let mut sequence = Sequence::default();
        sequence.sysex.push(SysExEvent { tick: 0, status: 0xF0, data: vec![0x43, 0xF7] });
        sequence.ctrls.push(CtrlEvent { tick: 0, channel: 0, kind: CtrlKind::Program, value: 5 });
        sequence.notes.push(Note { start: 0, length: 960, channel: 0, pitch: 60, velocity: 100, release_velocity: 64 });
        smf.tracks.push(SmfTrack { name: String::new(), sequence });
        let bytes = write_smf(&smf).unwrap();
        let packet = bytes.windows(4).position(|w| w == [0xF0, 2, 0x43, 0xF7]).unwrap();
        let program = bytes.windows(2).position(|w| w == [0xC0, 5]).unwrap();
        let note = bytes.windows(3).position(|w| w == [0x90, 60, 100]).unwrap();
        assert!(packet < program && program < note);
    }

    #[test]
    fn format_zero_cross_track_note_off_precedes_sysex_at_the_same_tick() {
        for reverse in [false, true] {
            let mut packets = Sequence::default();
            packets.sysex.push(SysExEvent { tick: 960, status: 0xF0, data: vec![0x43, 0xF7] });
            packets.sysex.push(SysExEvent { tick: 960, status: 0xF7, data: vec![0xF8] });
            let mut notes = Sequence::default();
            notes.notes.push(Note { start: 0, length: 960, channel: 0, pitch: 60, velocity: 100, release_velocity: 64 });
            notes.notes.push(Note { start: 960, length: 960, channel: 0, pitch: 64, velocity: 100, release_velocity: 64 });
            notes.ctrls.push(CtrlEvent { tick: 960, channel: 0, kind: CtrlKind::Program, value: 5 });
            let mut tracks =
                vec![SmfTrack { name: String::new(), sequence: packets }, SmfTrack { name: String::new(), sequence: notes }];
            if reverse {
                tracks.reverse();
            }
            let bytes = write_smf(&Smf { format: 0, tracks, ..Default::default() }).unwrap();
            let position = |message: &[u8]| bytes.windows(message.len()).position(|w| w == message).unwrap();
            let off = position(&[0x80, 60, 64]);
            let first = position(&[0xF0, 2, 0x43, 0xF7]);
            let second = position(&[0xF7, 1, 0xF8]);
            let program = position(&[0xC0, 5]);
            let on = position(&[0x90, 64, 100]);
            assert!(
                off < first && first < second && second < program && program < on,
                "cross-track order must be note-off, stable SysEx packets, controllers, note-on (reverse={reverse})"
            );
        }
    }

    #[test]
    fn writer_rejects_invalid_status_and_excess_payload() {
        let mut smf = Smf::default();
        smf.tracks.push(SmfTrack::default());
        smf.tracks[0].sequence.sysex.push(SysExEvent { tick: 0, status: 0x90, data: vec![] });
        assert!(write_smf(&smf).is_err());
        let event = &mut smf.tracks[0].sequence.sysex[0];
        event.status = 0xF0;
        event.data.resize(MAX_SYSEX_BYTES + 1, 0);
        assert_eq!(write_smf(&smf), Err(MidiError::SysExTooLarge(MAX_SYSEX_BYTES)));
    }

    #[test]
    fn rejects_a_format_zero_channel_event_inside_split_sysex() {
        let sysex = vec![0, 0xF0, 1, 0x43, 10, 0xF7, 2, 0x10, 0xF7, 0, 0xFF, 0x2F, 0];
        for (program_tick, valid_merge) in [(5, false), (10, true), (11, true)] {
            let program = vec![program_tick, 0xC0, 7, 0, 0xFF, 0x2F, 0];
            let mut smf = read_smf(&file(1, &[sysex.clone(), program])).unwrap();
            assert!(write_smf(&smf).is_ok());
            smf.format = 0;
            assert_eq!(write_smf(&smf).is_ok(), valid_merge);
        }
    }

    #[test]
    fn split_sysex_closes_before_a_same_tick_note_off() {
        let body = vec![0, 0x90, 60, 100, 5, 0xF0, 1, 0x43, 5, 0xF7, 2, 0x10, 0xF7, 0, 0x80, 60, 64, 0, 0xFF, 0x2F, 0];
        for format in [0, 1] {
            let smf = read_smf(&file(format, std::slice::from_ref(&body))).unwrap();
            let bytes = write_smf(&smf).unwrap();
            assert!(bytes.windows(8).any(|w| w == [0xF7, 2, 0x10, 0xF7, 0, 0x80, 60, 64]));
            assert_eq!(read_smf(&bytes).unwrap(), smf);
        }
    }

    #[test]
    fn split_sysex_opens_after_a_same_tick_program_change() {
        for gap in [0, 10] {
            let body = vec![0, 0xC0, 7, 0, 0xF0, 1, 0x43, gap, 0xF7, 2, 0x10, 0xF7, 0, 0xFF, 0x2F, 0];
            for format in [0, 1] {
                let smf = read_smf(&file(format, std::slice::from_ref(&body))).unwrap();
                let bytes = write_smf(&smf).unwrap();
                assert!(bytes.windows(10).any(|w| w == [0xC0, 7, 0, 0xF0, 1, 0x43, gap, 0xF7, 2, 0x10]));
                assert_eq!(read_smf(&bytes).unwrap(), smf);
            }
        }
    }

    #[test]
    fn legacy_f0_packets_without_a_continuation_survive_export() {
        let body = vec![0, 0xF0, 4, 0x7E, 0x7F, 0x09, 1, 5, 0x90, 60, 100, 5, 0x80, 60, 64, 0, 0xFF, 0x2F, 0];
        for format in [0, 1] {
            let smf = read_smf(&file(format, std::slice::from_ref(&body))).unwrap();
            assert_eq!(read_smf(&write_smf(&smf).unwrap()).unwrap(), smf);
        }

        // A new F0 starts its own message even when the previous packet had no terminator.
        let control_and_setup = vec![5, 0xB0, 7, 90, 5, 0xF0, 2, 0x41, 0xF7, 0, 0xFF, 0x2F, 0];
        let mut smf = read_smf(&file(1, &[body, control_and_setup])).unwrap();
        smf.format = 0;
        let written = read_smf(&write_smf(&smf).unwrap()).unwrap();
        let sequence = &written.tracks[0].sequence;
        assert_eq!(sequence.sysex, [smf.tracks[0].sequence.sysex[0].clone(), smf.tracks[1].sequence.sysex[0].clone()]);
        assert_eq!(sequence.notes, smf.tracks[0].sequence.notes);
        assert_eq!(sequence.ctrls, smf.tracks[1].sequence.ctrls);
    }

    #[test]
    fn later_same_tick_sysex_packets_keep_their_source_order() {
        let body = vec![0, 0xC0, 7, 0, 0xF0, 1, 0x43, 0, 0xF7, 2, 0x10, 0xF7, 0, 0xF0, 2, 0x41, 0xF7, 0, 0xFF, 0x2F, 0];
        for format in [0, 1] {
            let smf = read_smf(&file(format, std::slice::from_ref(&body))).unwrap();
            let bytes = write_smf(&smf).unwrap();
            assert_eq!(read_smf(&bytes).unwrap(), smf);
            assert!(bytes.windows(body.len()).any(|window| window == body));
        }
    }

    #[test]
    fn nonterminating_continuations_still_block_later_channel_events() {
        for format in [0, 1] {
            for terminated in [false, true] {
                let mut body = vec![0, 0xF0, 1, 0x43, 10, 0xF7, 1 + u8::from(terminated), 0x10];
                if terminated {
                    body.push(0xF7);
                }
                body.extend([10, 0xC0, 7, 0, 0xFF, 0x2F, 0]);
                let smf = read_smf(&file(format, &[body])).unwrap();
                let result = write_smf(&smf);
                if terminated {
                    assert_eq!(read_smf(&result.unwrap()).unwrap(), smf);
                } else {
                    assert!(matches!(result, Err(MidiError::Write(message)) if message.contains("interleave")));
                }
            }
        }
    }

}

mod session_io {
    use super::*;
    use crate::session::clips::{CtlPoint, Note as ClipNote, CTL_BEND, CTL_MOD};
    use crate::session::smf::{clip_to_smf, IMPORT_EACH, IMPORT_MERGE};
    use crate::session::{ClipRef, InstKind, Session, PPQN};

    fn n(pitch: u8, start: i64, length: i64, velocity: u8, release_velocity: u8) -> Note {
        Note { pitch, velocity, release_velocity, channel: 0, start, length }
    }

    fn two_tracks() -> Vec<u8> {
        let a = Sequence {
            notes: vec![n(60, 0, 480, 127, 20), n(64, 960, 480, 64, 64)],
            ctrls: vec![CtrlEvent { tick: 0, channel: 0, kind: CtrlKind::PitchBend, value: 8191 }, CtrlEvent { tick: 480, channel: 0, kind: CtrlKind::Cc(1), value: 127 }],
            ..Default::default()
        };
        let b = Sequence { notes: vec![n(36, 4000, 100, 100, 64)], ..Default::default() };
        let smf = Smf {
            format: 1,
            tracks: vec![SmfTrack { name: "Lead".into(), sequence: a }, SmfTrack { name: "Bass".into(), sequence: b }],
            tempos: vec![(0, 96.0)],
            meters: vec![(0, 3, 4)],
            ..Default::default()
        };
        write_smf(&smf).unwrap()
    }

    #[test]
    fn import_one_track_keeps_notes_release_controllers_and_places_it() {
        let mut s = Session::new(48_000.0);
        let t = s.add_midi_track(InstKind::None) as usize;
        let r = s.import_smf(&two_tracks(), 0, Some(t), PPQN * 4.0, 0).unwrap();
        assert_eq!(r.clips.len(), 1);
        assert_eq!((r.tempo.map(|b| b.round()), r.num, r.den), (Some(96.0), 3, 4));
        let c = s.midi_clips[r.clips[0] as usize].as_ref().unwrap();
        assert_eq!(c.name, "Lead");
        assert_eq!(c.notes.len(), 2);
        assert_eq!((c.notes[0].start, c.notes[0].len, c.notes[0].pitch), (0.0, 480.0, 60));
        assert!((c.notes[0].vel - 1.0).abs() < 1e-6 && (c.notes[0].rel - 20.0 / 127.0).abs() < 1e-6);
        assert_eq!(c.ctl.len(), 2);
        assert_eq!((c.ctl[0].lane, c.ctl[1].lane), (CTL_BEND, CTL_MOD));
        assert!(c.ctl[0].val > 0.99 && c.ctl[1].val > 0.99);
        assert_eq!(c.length, PPQN * 3.0);
        let p = s.tracks[t].placements[0];
        assert_eq!((p.clip, p.start, p.length), (ClipRef::Midi(r.clips[0]), PPQN * 4.0, PPQN * 3.0));
    }

    #[test]
    fn import_merge_and_each() {
        let mut s = Session::new(48_000.0);
        let r = s.import_smf(&two_tracks(), IMPORT_MERGE, None, 0.0, 0).unwrap();
        let c = s.midi_clips[r.clips[0] as usize].as_ref().unwrap();
        assert_eq!(c.notes.len(), 3);
        assert_eq!(c.length, PPQN * 6.0);
        let r = s.import_smf(&two_tracks(), IMPORT_EACH, None, 0.0, 0).unwrap();
        assert_eq!(r.clips.len(), 2);
        assert_eq!(s.midi_clips[r.clips[1] as usize].as_ref().unwrap().name, "Bass");
        assert!(s.import_smf(b"RIFF....", IMPORT_MERGE, None, 0.0, 0).is_none());
    }

    #[test]
    fn clip_export_round_trips_and_ends_at_the_end_marker() {
        let mut s = Session::new(48_000.0);
        let ci = s.new_midi_clip(PPQN * 8.0, false) as usize;
        let c = s.mclip(ci).unwrap();
        let mut x = ClipNote::new(0.0, 240.0, 62, 0.5);
        x.rel = 1.0;
        c.add_notes(&[x]);
        c.ctl.push(CtlPoint { tick: 120.0, lane: CTL_BEND, val: -1.0 });
        let b = clip_to_smf(s.midi_clips[ci].as_ref().unwrap(), 140.0);
        let r = read_smf_lenient(&b).unwrap();
        assert_eq!(r.end, (PPQN * 8.0) as i64);
        let seq = &r.smf.tracks[0].sequence;
        assert_eq!((seq.notes[0].pitch, seq.notes[0].velocity, seq.notes[0].release_velocity), (62, 64, 127));
        assert_eq!(seq.ctrls[0].kind, CtrlKind::PitchBend);
        assert_eq!(seq.ctrls[0].value, -8191);
        assert!((r.smf.tempos[0].1 - 140.0).abs() < 0.01);
    }

    #[test]
    fn song_export_writes_each_midi_track_at_its_placements() {
        let mut s = Session::new(48_000.0);
        let t = s.add_midi_track(InstKind::None) as usize;
        let ci = s.new_midi_clip(PPQN, true) as usize;
        s.mclip(ci).unwrap().add_notes(&[ClipNote::new(0.0, 240.0, 48, 0.8)]);
        s.add_placement(t, ClipRef::Midi(ci as u32), PPQN * 2.0, PPQN * 2.0, 0.0, true);
        let b = s.song_to_smf(110.0);
        let smf = read_smf(&b).unwrap();
        let track = smf.tracks.iter().find(|x| !x.sequence.notes.is_empty()).unwrap();
        let starts: Vec<i64> = track.sequence.notes.iter().map(|n| n.start).collect();
        assert_eq!(starts, vec![1920, 2880]);
        assert!((smf.tempos[0].1 - 110.0).abs() < 0.01);
        assert_eq!(smf.meters[0].1, s.metronome.beats_per_bar as u8);
    }
}
