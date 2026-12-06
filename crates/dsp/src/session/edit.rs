//! Clip editing: note operations over a selection, audio clip normalise and the clip extras.

use super::clips::Note;
use super::Session;

/// A note with its selection flag, as the editors hand notes over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SelNote {
    pub note: Note,
    pub sel: bool,
}

pub const NOTE_OP_FIELDS: usize = 7;

pub const OP_TRANSPOSE: u32 = 0;
pub const OP_QUANTISE: u32 = 1;
pub const OP_LEGATO: u32 = 2;
pub const OP_VEL_RAMP: u32 = 3;
pub const OP_VEL_RANDOM: u32 = 4;
pub const OP_VEL_SCALE: u32 = 5;
pub const OP_SPLIT: u32 = 6;
pub const OP_JOIN: u32 = 7;
pub const OP_MUTE: u32 = 8;
pub const OP_CHOP: u32 = 9;
pub const OP_REVERSE: u32 = 10;
pub const OP_INVERT: u32 = 11;
pub const OP_STRETCH: u32 = 12;
pub const OP_FOLD: u32 = 13;
pub const OP_CHANCE: u32 = 14;
pub const OP_DUPLICATE: u32 = 15;

const MIN_LEN: f64 = 1.0;

/// Reads records of (start, length, pitch, velocity, mute, chance, selected).
pub fn notes_from(data: &[f32]) -> Vec<SelNote> {
    data.chunks_exact(NOTE_OP_FIELDS)
        .filter(|r| r[0].is_finite() && r[1].is_finite() && r[0] >= 0.0 && r[1] > 0.0 && r[2].is_finite())
        .map(|r| SelNote {
            note: Note {
                start: r[0] as f64,
                len: r[1] as f64,
                pitch: r[2].clamp(0.0, 127.0) as u8,
                vel: if r[3].is_finite() { r[3].clamp(0.0, 1.0) } else { 0.0 },
                mute: r[4] >= 0.5,
                chance: if r[5].is_finite() { r[5].clamp(0.0, 1.0) } else { 1.0 },
            },
            sel: r[6] >= 0.5,
        })
        .collect()
}

/// Writes notes back as records; returns the number written.
pub fn notes_into(notes: &[SelNote], out: &mut [f32]) -> usize {
    let n = notes.len().min(out.len() / NOTE_OP_FIELDS);
    for (n, r) in notes.iter().zip(out.chunks_exact_mut(NOTE_OP_FIELDS)) {
        let x = n.note;
        r.copy_from_slice(&[
            x.start as f32,
            x.len as f32,
            x.pitch as f32,
            x.vel,
            x.mute as u8 as f32,
            x.chance,
            n.sel as u8 as f32,
        ]);
    }
    n
}

fn sort(v: &mut [SelNote]) {
    v.sort_by(|a, b| {
        a.note
            .start
            .total_cmp(&b.note.start)
            .then(a.note.pitch.cmp(&b.note.pitch))
    });
}

fn span(v: &[SelNote]) -> Option<(f64, f64)> {
    let mut it = v
        .iter()
        .filter(|n| n.sel)
        .map(|n| (n.note.start, n.note.start + n.note.len));
    let first = it.next()?;
    Some(it.fold(first, |a, b| (a.0.min(b.0), a.1.max(b.1))))
}

fn roll(seed: &mut u32) -> f32 {
    *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    (*seed >> 8) as f32 / (1u32 << 24) as f32
}

/// Runs one operation over the selected notes (all notes when none is selected). Times are in
/// ticks. Arguments by operation:
/// transpose `a` semitones; quantise `a` grid, `b` strength 0..1, `c` swing 0..1; legato `a` gap;
/// velocity ramp `a` first and `b` last velocity; velocity random `a` amount, `c` seed; velocity
/// scale `a` factor; split `a` tick (0: in halves); join; mute `a` 0 off, 1 on, 2 toggle; chop `a`
/// parts; reverse; invert; stretch `a` factor; fold to scale `a` root, `b` 12-bit scale mask;
/// chance `a` 0..1; duplicate.
pub fn note_op(v: &mut Vec<SelNote>, op: u32, a: f64, b: f64, c: f64, max_notes: usize) {
    if !v.iter().any(|n| n.sel) {
        for n in v.iter_mut() {
            n.sel = true;
        }
    }
    let Some((lo, hi)) = span(v) else { return };
    match op {
        OP_TRANSPOSE => {
            for n in v.iter_mut().filter(|n| n.sel) {
                n.note.pitch = (n.note.pitch as i32 + a as i32).clamp(0, 127) as u8;
            }
        }
        OP_QUANTISE => {
            if !(a >= 1.0) {
                return;
            }
            let (amt, swing) = (b.clamp(0.0, 1.0), c.clamp(0.0, 1.0));
            for n in v.iter_mut().filter(|n| n.sel) {
                let k = (n.note.start / a).round();
                let mut target = k * a;
                if (k as i64).rem_euclid(2) == 1 {
                    target += swing * a / 3.0;
                }
                n.note.start = (n.note.start + (target - n.note.start) * amt).max(0.0);
            }
        }
        OP_LEGATO => {
            let mut starts: Vec<f64> = v.iter().filter(|n| n.sel).map(|n| n.note.start).collect();
            starts.sort_by(f64::total_cmp);
            starts.dedup();
            for n in v.iter_mut().filter(|n| n.sel) {
                if let Some(next) = starts.iter().find(|&&s| s > n.note.start + 1e-6) {
                    n.note.len = (next - n.note.start - a.max(0.0)).max(MIN_LEN);
                }
            }
        }
        OP_VEL_RAMP => {
            let w = (hi - lo).max(1e-9);
            let last = v.iter().filter(|n| n.sel).map(|n| n.note.start).fold(lo, f64::max);
            let w = if last > lo { last - lo } else { w };
            for n in v.iter_mut().filter(|n| n.sel) {
                let x = ((n.note.start - lo) / w).clamp(0.0, 1.0);
                n.note.vel = ((a + (b - a) * x) as f32).clamp(0.01, 1.0);
            }
        }
        OP_VEL_RANDOM => {
            let mut seed = (c as u32) | 1;
            for n in v.iter_mut().filter(|n| n.sel) {
                let d = (roll(&mut seed) * 2.0 - 1.0) * a as f32;
                n.note.vel = (n.note.vel + d).clamp(0.01, 1.0);
            }
        }
        OP_VEL_SCALE => {
            for n in v.iter_mut().filter(|n| n.sel) {
                n.note.vel = (n.note.vel * a as f32).clamp(0.01, 1.0);
            }
        }
        OP_SPLIT | OP_CHOP => {
            let parts = if op == OP_CHOP { (a as usize).clamp(2, 64) } else { 2 };
            let mut add = Vec::new();
            for n in v.iter_mut().filter(|n| n.sel) {
                let (s, e) = (n.note.start, n.note.start + n.note.len);
                let cuts: Vec<f64> = if op == OP_SPLIT && a > 0.0 {
                    if a > s + MIN_LEN && a < e - MIN_LEN {
                        vec![a]
                    } else {
                        Vec::new()
                    }
                } else if n.note.len >= parts as f64 * MIN_LEN {
                    (1..parts).map(|k| s + n.note.len * k as f64 / parts as f64).collect()
                } else {
                    Vec::new()
                };
                let mut from = s;
                for (i, cut) in cuts.iter().chain(std::iter::once(&e)).enumerate() {
                    if i == 0 {
                        n.note.len = cut - from;
                    } else {
                        add.push(SelNote {
                            note: Note {
                                start: from,
                                len: cut - from,
                                ..n.note
                            },
                            sel: true,
                        });
                    }
                    from = *cut;
                }
            }
            let room = max_notes.saturating_sub(v.len());
            add.truncate(room);
            v.extend(add);
        }
        OP_JOIN => {
            let mut out: Vec<SelNote> = v.iter().copied().filter(|n| !n.sel).collect();
            let mut by_pitch: Vec<SelNote> = v.iter().copied().filter(|n| n.sel).collect();
            by_pitch.sort_by(|x, y| {
                x.note
                    .pitch
                    .cmp(&y.note.pitch)
                    .then(x.note.start.total_cmp(&y.note.start))
            });
            let mut cur: Option<SelNote> = None;
            for n in by_pitch {
                match &mut cur {
                    Some(m) if m.note.pitch == n.note.pitch => {
                        let end = (m.note.start + m.note.len).max(n.note.start + n.note.len);
                        m.note.len = end - m.note.start;
                    }
                    _ => {
                        if let Some(m) = cur.take() {
                            out.push(m);
                        }
                        cur = Some(n);
                    }
                }
            }
            if let Some(m) = cur {
                out.push(m);
            }
            *v = out;
        }
        OP_MUTE => {
            let all_muted = v.iter().filter(|n| n.sel).all(|n| n.note.mute);
            for n in v.iter_mut().filter(|n| n.sel) {
                n.note.mute = match a as i32 {
                    0 => false,
                    1 => true,
                    _ => !all_muted,
                };
            }
        }
        OP_REVERSE => {
            for n in v.iter_mut().filter(|n| n.sel) {
                n.note.start = (lo + hi - n.note.start - n.note.len).max(0.0);
            }
        }
        OP_INVERT => {
            let (pl, ph) = v
                .iter()
                .filter(|n| n.sel)
                .fold((127u8, 0u8), |m, n| (m.0.min(n.note.pitch), m.1.max(n.note.pitch)));
            for n in v.iter_mut().filter(|n| n.sel) {
                n.note.pitch = (pl as i32 + ph as i32 - n.note.pitch as i32).clamp(0, 127) as u8;
            }
        }
        OP_STRETCH => {
            if !(a > 0.0 && a.is_finite()) {
                return;
            }
            for n in v.iter_mut().filter(|n| n.sel) {
                n.note.start = lo + (n.note.start - lo) * a;
                n.note.len = (n.note.len * a).max(MIN_LEN);
            }
        }
        OP_FOLD => {
            let root = (a as i32).rem_euclid(12);
            let mask = b as u32 & 0xFFF;
            if mask == 0 {
                return;
            }
            let in_scale = |p: i32| mask >> (p - root).rem_euclid(12) & 1 == 1;
            for n in v.iter_mut().filter(|n| n.sel) {
                let p = n.note.pitch as i32;
                let fit = (0..12)
                    .flat_map(|d| [p - d, p + d])
                    .find(|&q| (0..=127).contains(&q) && in_scale(q));
                if let Some(q) = fit {
                    n.note.pitch = q as u8;
                }
            }
        }
        OP_CHANCE => {
            for n in v.iter_mut().filter(|n| n.sel) {
                n.note.chance = (a as f32).clamp(0.0, 1.0);
            }
        }
        OP_DUPLICATE => {
            let shift = hi - lo;
            let mut add: Vec<SelNote> = v
                .iter()
                .filter(|n| n.sel)
                .map(|n| SelNote {
                    note: Note {
                        start: n.note.start + shift,
                        ..n.note
                    },
                    sel: true,
                })
                .collect();
            add.truncate(max_notes.saturating_sub(v.len()));
            for n in v.iter_mut() {
                n.sel = false;
            }
            v.extend(add);
        }
        _ => {}
    }
    sort(v);
}

impl Session {
    /// Sets the clip gain so the loudest frame of its region reaches full scale; returns the
    /// gain, or 0 when the region is silent or the clip does not exist.
    pub fn normalize_audio(&mut self, clip: usize) -> f32 {
        let Some(Some(c)) = self.audio_clips.get(clip) else {
            return 0.0;
        };
        let Some(s) = self.pool.get(c.sample) else { return 0.0 };
        let (lo, hi) = if c.warp && c.warp_valid() {
            (c.beat_to_src(c.beat_start), c.beat_to_src(c.beat_end))
        } else {
            c.region(s)
        };
        let (lo, hi) = (lo.max(0.0) as usize, (hi.max(0.0) as usize).min(s.frames()));
        let mut peak = 0.0_f32;
        for i in lo..hi {
            let (l, r) = s.read2(i as f64);
            peak = peak.max(l.abs()).max(r.abs());
        }
        if peak < 1e-6 {
            return 0.0;
        }
        let g = (1.0 / peak).clamp(0.0, 8.0);
        if let Some(c) = self.audio_clip_mut(clip) {
            c.gain = g;
        }
        g
    }

    /// Audio clip extras. field 0 pan, 1 fade-in shape, 2 fade-out shape, 3 loop start, 4 loop
    /// length (frames from the region start, beats when warped; 0 loops the region), 5 mute.
    pub fn audio_ext_set(&mut self, clip: usize, field: u32, val: f64) -> bool {
        if !val.is_finite() {
            return false;
        }
        let Some(c) = self.audio_clip_mut(clip) else {
            return false;
        };
        let f = val as f32;
        match field {
            0 => c.pan = f.clamp(-1.0, 1.0),
            1 => c.fade_in_curve = f.clamp(-1.0, 1.0),
            2 => c.fade_out_curve = f.clamp(-1.0, 1.0),
            3 => c.loop_start = val.max(0.0),
            4 => c.loop_len = val.max(0.0),
            5 => c.mute = val >= 0.5,
            _ => return false,
        }
        self.jump = true;
        true
    }

    pub fn audio_ext_get(&self, clip: usize, field: u32) -> f64 {
        let Some(Some(c)) = self.audio_clips.get(clip) else {
            return 0.0;
        };
        match field {
            0 => c.pan as f64,
            1 => c.fade_in_curve as f64,
            2 => c.fade_out_curve as f64,
            3 => c.loop_start,
            4 => c.loop_len,
            5 => c.mute as u8 as f64,
            6 => c.env.len() as f64,
            _ => 0.0,
        }
    }

    pub fn midi_mute(&mut self, clip: usize, on: bool) -> bool {
        let Some(c) = self.midi_clip_mut(clip) else {
            return false;
        };
        c.mute = on;
        self.jump = true;
        true
    }
}
