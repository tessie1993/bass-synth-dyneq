//! Standard MIDI files (960 ticks per quarter) to and from MIDI clips and the song.

use super::automation::{master_id, Point, Target, DEV_SONG};
use super::clips::{CtlPoint, MidiClip, Note, CTL_BEND, CTL_MOD, MAX_CTL_POINTS};
use super::midifile::{self as mf, CtrlEvent, CtrlKind, Sequence, Smf, SmfTrack};
use super::notes::MAX_CLIP_NOTES;
use super::{ClipRef, Placement, Session, EPS, PPQN};

pub const SMF_PPQN: u16 = 960;

/// Import: every track merged into one clip.
pub const IMPORT_MERGE: i32 = -1;
/// Import: one clip per track of the file.
pub const IMPORT_EACH: i32 = -2;
/// Import flag: the song tempo becomes the file's first tempo.
pub const IMPORT_TEMPO: u32 = 1;
/// Import flag: the metronome bar becomes the file's first meter.
pub const IMPORT_METER: u32 = 2;

fn vel7(v: f32) -> u8 {
    ((v * 127.0).round() as i32).clamp(1, 127) as u8
}

fn rel7(v: f32) -> u8 {
    ((v * 127.0).round() as i32).clamp(0, 127) as u8
}

fn tick(t: f64) -> i64 {
    if t.is_finite() {
        t.max(0.0).round() as i64
    } else {
        0
    }
}

/// Clip controller lanes beyond bend (0), mod wheel (1) and channel pressure (2).
pub const LANE_PROGRAM: u8 = 3;
/// Control change `n` (other than 1) on lane `LANE_CC + n`.
pub const LANE_CC: u8 = 16;
/// Pitch bend on another channel `ch` on lane `LANE_BEND_CH + ch`.
pub const LANE_BEND_CH: u8 = 144;

fn ctl_event(p: &CtlPoint, at: f64) -> Option<CtrlEvent> {
    let t = tick(at);
    let v7 = (p.val.clamp(0.0, 1.0) * 127.0).round() as i32;
    let bend = (p.val.clamp(-1.0, 1.0) * 8191.0).round() as i32;
    let (channel, kind, value) = match p.lane {
        CTL_BEND => (0, CtrlKind::PitchBend, bend),
        CTL_MOD => (0, CtrlKind::Cc(1), v7),
        2 => (0, CtrlKind::ChannelPressure, v7),
        LANE_PROGRAM => (0, CtrlKind::Program, v7),
        l if (LANE_CC..LANE_CC + 128).contains(&l) => (0, CtrlKind::Cc(l - LANE_CC), v7),
        l if (LANE_BEND_CH..LANE_BEND_CH + 16).contains(&l) => (l - LANE_BEND_CH, CtrlKind::PitchBend, bend),
        _ => return None,
    };
    Some(CtrlEvent { tick: t, channel, kind, value })
}

/// Clip lane and value of a file controller event; `bend_ch` is the channel whose bend uses lane 0.
fn ctl_point(e: &CtrlEvent, bend_ch: &mut Option<u8>) -> Option<CtlPoint> {
    let v = (e.value as f32 / 127.0).clamp(0.0, 1.0);
    let (lane, val) = match e.kind {
        CtrlKind::PitchBend => {
            let b = (e.value as f32 / 8192.0).clamp(-1.0, 1.0);
            if *bend_ch.get_or_insert(e.channel) == e.channel {
                (CTL_BEND, b)
            } else {
                (LANE_BEND_CH + (e.channel & 15), b)
            }
        }
        CtrlKind::Cc(1) => (CTL_MOD, v),
        CtrlKind::Cc(n) => (LANE_CC + n.min(127), v),
        CtrlKind::ChannelPressure => (2, v),
        CtrlKind::Program => (LANE_PROGRAM, v),
        CtrlKind::PolyPressure(_) => return None,
    };
    Some(CtlPoint { tick: e.tick as f64, lane, val })
}

fn push_note(seq: &mut Sequence, n: &Note, s: f64, e: f64) {
    let (a, b) = (tick(s), tick(e));
    seq.notes.push(mf::Note { pitch: n.pitch.min(127), velocity: vel7(n.vel), release_velocity: rel7(n.rel), channel: 0, start: a, length: (b - a).max(1) });
}

/// The clip's notes and controllers as played in local time [la, lb), shifted by `at`.
fn clip_events(c: &MidiClip, looped: bool, la: f64, lb: f64, at: f64, cut: f64, seq: &mut Sequence) {
    c.segments(looped, la, lb, |off, ca, cb, cs, ce| {
        for n in &c.notes[c.first_at(ca.max(cs) - EPS)..] {
            if n.start >= cb - EPS || n.start >= ce {
                break;
            }
            if n.mute {
                continue;
            }
            let s = at + off + n.start;
            let e = (s + n.len).min(at + off + ce).min(cut);
            if e > s {
                push_note(seq, n, s, e);
            }
        }
        let i = c.ctl.partition_point(|p| p.tick < ca.max(cs) - EPS);
        for p in c.ctl[i..].iter().take_while(|p| p.tick < cb - EPS && p.tick < ce) {
            seq.ctrls.extend(ctl_event(p, at + off + p.tick));
        }
    });
}

fn meter(num: u8, den: u8) -> (u8, u8) {
    let den = if den.is_power_of_two() && den <= 128 { den } else { 4 };
    (num.max(1), den)
}

/// The clip as played once from its start marker (a looped clip: start marker to the loop end,
/// then the loop once more when that is shorter than one loop), with tempo `bpm`: type 0 with
/// notes, release velocities, pitch bend and mod wheel.
pub fn clip_to_smf(c: &MidiClip, bpm: f64) -> Vec<u8> {
    let looped = c.looped && c.length > 0.0;
    let span = if looped {
        let (ls, le) = c.loop_bounds();
        let s0 = if c.start_mark < le { c.start_mark.max(0.0) } else { ls };
        (le - s0).max(le - ls)
    } else {
        c.played_len()
    };
    let mut seq = Sequence::default();
    clip_events(c, looped, 0.0, span.max(1.0), 0.0, f64::INFINITY, &mut seq);
    seq.sort();
    let (num, den) = meter(c.sig_num, c.sig_den);
    let smf = Smf {
        format: 0,
        tracks: vec![SmfTrack { name: c.name.clone(), sequence: seq }],
        tempos: vec![(0, bpm.clamp(20.0, 999.0))],
        meters: vec![(0, num, den)],
        ..Smf::default()
    };
    let mut out = mf::write_smf(&smf).unwrap_or_default();
    pad_end(&mut out, tick(span));
    out
}

/// Moves the End of Track of a type 0 file out to `end` when its last event is earlier.
fn pad_end(out: &mut Vec<u8>, end: i64) {
    let Ok(r) = mf::read_smf(out) else { return };
    let last = r.tracks.first().map_or(0, |t| t.sequence.end_tick());
    let gap = end - last;
    if out.len() < 26 || gap <= 0 || gap > 0x0FFF_FFFF {
        return;
    }
    out.truncate(out.len() - 4);
    let mut v = gap as u32;
    let mut buf = [0u8; 4];
    let mut i = 3;
    buf[i] = (v & 0x7F) as u8;
    v >>= 7;
    while v > 0 {
        i -= 1;
        buf[i] = (v & 0x7F) as u8 | 0x80;
        v >>= 7;
    }
    out.extend_from_slice(&buf[i..]);
    out.extend_from_slice(&[0xFF, 0x2F, 0x00]);
    let len = (out.len() - 22) as u32;
    out[18..22].copy_from_slice(&len.to_be_bytes());
}

impl Session {
    /// Every MIDI track's placements as a type 1 file: a conductor track with the tempo (and the
    /// tempo lane, stepped every sixteenth along ramps) and the metronome bar, then one track per
    /// MIDI track in display order.
    pub fn song_to_smf(&self, bpm: f64) -> Vec<u8> {
        let mut smf = Smf { format: 1, ..Smf::default() };
        smf.tempos = self.tempo_events(bpm);
        smf.meters.push((0, (self.metronome.beats_per_bar.clamp(1, 32)) as u8, 4));
        for ti in self.display_order() {
            let t = &self.tracks[ti];
            if !t.is_midi() {
                continue;
            }
            let mut seq = Sequence::default();
            for p in &t.placements {
                let ClipRef::Midi(ci) = p.clip else { continue };
                let Some(Some(c)) = self.midi_clips.get(ci as usize) else { continue };
                if c.mute {
                    continue;
                }
                placement_events(p, c, &mut seq);
            }
            seq.sort();
            smf.tracks.push(SmfTrack { name: self.track_name(ti), sequence: seq });
        }
        mf::write_smf(&smf).unwrap_or_default()
    }

    fn tempo_events(&self, bpm: f64) -> Vec<(i64, f64)> {
        let bpm = if bpm.is_finite() && bpm > 0.0 { bpm } else { 120.0 };
        let lane = self.auto.find(Target::new(master_id(), DEV_SONG, 0, 0)).map(|i| &self.auto.lanes[i]).filter(|l| !l.points.is_empty());
        let Some(l) = lane else { return vec![(0, bpm)] };
        let mut out: Vec<(i64, f64)> = Vec::new();
        let mut put = |t: i64, v: f64| {
            if out.last().map_or(true, |&(_, b)| (b - v).abs() > 1e-3) && out.len() < 100_000 {
                if out.last().is_some_and(|&(a, _)| a == t) {
                    out.pop();
                }
                out.push((t, v.clamp(20.0, 999.0)));
            }
        };
        let step = PPQN / 4.0;
        put(0, l.to_real(l.points[0].value) as f64);
        for w in l.points.windows(2) {
            let (a, b) = (w[0], w[1]);
            let (ta, tb) = (a.beat * PPQN, b.beat * PPQN);
            put(tick(ta), l.to_real(a.value) as f64);
            if (a.value - b.value).abs() > 1e-6 && tb - ta > step {
                let mut x = ta + step;
                while x < tb - EPS {
                    put(tick(x), l.to_real(l.value_at(x / PPQN).unwrap_or(a.value)) as f64);
                    x += step;
                }
            }
        }
        if let Some(last) = l.points.last() {
            put(tick(last.beat * PPQN), l.to_real(last.value) as f64);
        }
        out
    }

    /// Standard MIDI file `bytes` into new MIDI clips (see the import contract). `which` is a
    /// track index of the file, `IMPORT_MERGE` or `IMPORT_EACH`. With `dest` a MIDI track the clip
    /// is placed there at tick `at`; with `IMPORT_EACH` the first clip goes to `dest` and each
    /// other one to a new MIDI track of the same instrument (named after the file track), or every
    /// one to a new POLY SYNTH track without `dest`.
    /// `flags`: `IMPORT_TEMPO` writes the file's tempo changes into the tempo lane (the first
    /// tempo is returned for the song tempo), `IMPORT_METER` its meters into the meter map and the
    /// first meter into the metronome bar. None when the bytes are no MIDI file.
    pub fn import_smf(&mut self, bytes: &[u8], which: i32, dest: Option<usize>, at: f64, flags: u32) -> Option<SmfImport> {
        let r = mf::read_smf_lenient(bytes).ok()?;
        let smf = r.smf;
        let at = if at.is_finite() { at.max(0.0) } else { 0.0 };
        let tempo = smf.tempos.first().map(|t| t.1);
        let (num, den) = smf.meters.first().map_or((4, 4), |m| meter(m.1, m.2));
        let picks: Vec<Vec<usize>> = match which {
            IMPORT_EACH => (0..smf.tracks.len()).filter(|&i| !smf.tracks[i].sequence.notes.is_empty() || !smf.tracks[i].sequence.ctrls.is_empty()).map(|i| vec![i]).collect(),
            w if w >= 0 => vec![vec![(w as usize).min(smf.tracks.len().saturating_sub(1))]],
            _ => vec![(0..smf.tracks.len()).collect()],
        };
        let dest = dest.filter(|&t| self.tracks.get(t).is_some_and(|x| x.used && x.is_midi()));
        let inst = dest.map(|t| self.tracks[t].inst);
        let mut clips = Vec::new();
        let mut tracks = Vec::new();
        for (k, pick) in picks.iter().enumerate() {
            let parts: Vec<&SmfTrack> = pick.iter().filter_map(|&i| smf.tracks.get(i)).collect();
            let c = sequence_clip(&parts, num, den);
            let (length, name) = (c.length, c.name.clone());
            let ci = Self::free_slot(&mut self.midi_clips, c);
            if ci < 0 {
                break;
            }
            clips.push(ci as u32);
            let target = match (dest, k) {
                (Some(t), 0) => Some(t),
                (None, _) if which != IMPORT_EACH => None,
                _ => {
                    let mut t = self.add_midi_track(inst.unwrap_or(super::InstKind::PolySynth));
                    if t < 0 {
                        t = self.add_midi_track(super::InstKind::None);
                    }
                    if t >= 0 && !name.is_empty() {
                        self.set_track_name(t as usize, &name);
                    }
                    (t >= 0).then_some(t as usize)
                }
            };
            if let Some(t) = target {
                self.add_placement(t, ClipRef::Midi(ci as u32), at, length, 0.0, false);
                tracks.push(t as u32);
            }
        }
        if flags & IMPORT_TEMPO != 0 && smf.tempos.len() > 1 {
            self.import_tempos(&smf.tempos, at);
        }
        if flags & IMPORT_METER != 0 {
            for &(t, n, d) in &smf.meters {
                let (n, d) = meter(n, d);
                self.meter_set(at + t as f64, n as u32, d as u32);
            }
            self.metronome.beats_per_bar = num as u32;
        }
        self.jump = true;
        Some(SmfImport { clips, tracks, tempo, num, den, warnings: r.warnings.len() as u32, over_limit: r.over_limit })
    }

    /// Tempo changes as steps in the song tempo lane from tick `at` on.
    fn import_tempos(&mut self, tempos: &[(i64, f64)], at: f64) {
        let Some(id) = self.auto_lane(Target::new(master_id(), DEV_SONG, 0, 0), true) else { return };
        let Some(l) = self.auto.lane(id) else { return };
        let norm = |v: f64| l.to_norm(v as f32);
        let mut pts: Vec<Point> = Vec::with_capacity(tempos.len() * 2);
        let mut prev: Option<f32> = None;
        for &(t, bpm) in tempos.iter().take(super::automation::MAX_POINTS / 2) {
            let beat = (at + t as f64) / PPQN;
            let v = norm(bpm);
            if let Some(p) = prev {
                pts.push(Point { beat, value: p, curve: 0.0 });
            }
            pts.push(Point { beat, value: v, curve: 0.0 });
            prev = Some(v);
        }
        self.auto_points_set(id, &pts);
    }
}

/// What an import made.
#[derive(Clone, Debug, PartialEq)]
pub struct SmfImport {
    pub clips: Vec<u32>,
    pub tracks: Vec<u32>,
    pub tempo: Option<f64>,
    pub num: u8,
    pub den: u8,
    pub warnings: u32,
    pub over_limit: bool,
}

fn placement_events(p: &Placement, c: &MidiClip, seq: &mut Sequence) {
    let base = p.start - p.offset;
    let looped = (p.looped || c.looped) && c.length > 0.0;
    clip_events(c, looped, p.start - base, p.end() - base, base, p.end(), seq);
}

/// A MIDI clip from file tracks (merged; channels are dropped), a whole number of bars long.
pub fn sequence_clip(parts: &[&SmfTrack], num: u8, den: u8) -> MidiClip {
    let mut c = MidiClip { sig_num: num.clamp(1, 32), sig_den: den, ..MidiClip::default() };
    let mut end = 0i64;
    let mut bend_ch: Option<u8> = None;
    for t in parts {
        if c.name.is_empty() {
            c.name = super::clips::clip_name(&t.name);
        }
        for n in &t.sequence.notes {
            if c.notes.len() >= MAX_CLIP_NOTES {
                break;
            }
            let mut x = Note::new(n.start as f64, n.length.max(1) as f64, n.pitch.min(127), (n.velocity as f32 / 127.0).clamp(0.01, 1.0));
            x.rel = n.release_velocity as f32 / 127.0;
            c.notes.push(x);
            end = end.max(n.end());
        }
        for e in &t.sequence.ctrls {
            if c.ctl.len() >= MAX_CTL_POINTS {
                break;
            }
            if let Some(p) = ctl_point(e, &mut bend_ch) {
                c.ctl.push(p);
                end = end.max(e.tick);
            }
        }
    }
    c.ctl.sort_by(|a, b| a.tick.total_cmp(&b.tick));
    let bar = PPQN * 4.0 * c.sig_num as f64 / c.sig_den.max(1) as f64;
    c.length = ((end as f64 / bar).ceil().max(1.0)) * bar;
    c.sort_notes();
    c.assign_ids();
    c
}

const XFADE_TAG: &[u8; 4] = b"XFD1";

impl Session {
    /// Tracks with equal-power crossfades, as a small tagged section (omitted when none).
    pub(super) fn xfade_put(&self, out: &mut Vec<u8>) {
        let mask = self.tracks.iter().enumerate().filter(|(_, t)| t.xfade_eq).fold(0u32, |m, (i, _)| m | 1 << i);
        if mask == 0 {
            return;
        }
        out.extend_from_slice(XFADE_TAG);
        out.extend_from_slice(&4u32.to_le_bytes());
        out.extend_from_slice(&mask.to_le_bytes());
    }

    pub(super) fn xfade_from_doc(&mut self, doc: &[u8]) {
        let mut mask = 0u32;
        let mut end = doc.len();
        while let Some(at) = doc[..end].windows(4).rposition(|w| w == XFADE_TAG) {
            let len = doc.get(at + 4..at + 8).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
            if let (Some(4), Some(b)) = (len, doc.get(at + 8..at + 12)) {
                let m = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                if m >> super::MAX_TRACKS == 0 {
                    mask = m;
                    break;
                }
            }
            end = at;
        }
        for (i, t) in self.tracks.iter_mut().enumerate() {
            t.xfade_eq = mask >> i & 1 == 1;
        }
    }
}
