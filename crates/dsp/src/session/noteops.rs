// Ported from SoundCraft (MIT OR Apache-2.0), crates/midi/src/ops.rs
use super::clips::MidiClip;
use super::edit::SelNote;

/// Quantise inside a window: a grid, b include within 0..1 of half a step (1 = all), c exclude closer than 0..1.
pub const OP_Q_WINDOW: u32 = 24;
/// Quantise starts keeping the ends: a grid, b strength, c swing.
pub const OP_Q_KEEP_END: u32 = 25;
/// Quantise starts and ends with swing: a grid, b strength, c swing.
pub const OP_Q_ENDS_SWING: u32 = 26;
/// Shortens notes so they end where the next note of the same pitch starts.
pub const OP_REMOVE_OVERLAP: u32 = 27;
/// Selects the notes with pitch between a and b (c >= 0.5: the notes outside).
pub const OP_SPLIT_PITCH: u32 = 28;
/// Clamps velocities into [a, b] (0..1).
pub const OP_VEL_LIMIT: u32 = 29;
/// Quantise with a random offset: a grid, b random 0..1 of half a step, c seed.
pub const OP_Q_RANDOM: u32 = 30;
pub const OP_FIRST: u32 = OP_Q_WINDOW;
pub const OP_LAST: u32 = OP_Q_RANDOM;

pub const QF_ENDS: u32 = 1;
pub const QF_KEEP_END: u32 = 2;

const MIN_LEN: f64 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QuantOpts {
    pub grid: f64,
    pub strength: f64,
    pub swing: f64,
    pub include: f64,
    pub exclude: f64,
    pub ends: bool,
    pub keep_duration: bool,
    pub random: f64,
}

impl Default for QuantOpts {
    fn default() -> Self {
        Self { grid: 240.0, strength: 1.0, swing: 0.0, include: 1.0, exclude: 0.0, ends: false, keep_duration: true, random: 0.0 }
    }
}

fn unit(x: f64) -> f64 {
    if x.is_finite() {
        x.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

struct XorShift(u64);

impl XorShift {
    fn new(seed: u64) -> Self {
        Self(if seed == 0 { 0x9E37_79B9_7F4A_7C15 } else { seed })
    }

    fn signed(&mut self) -> f64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        let u = (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64;
        u * 2.0 - 1.0
    }
}

/// The swung grid line nearest to `t`.
pub fn nearest_line(t: f64, grid: f64, swing: f64) -> f64 {
    let off = swing * grid / 3.0;
    let k = ((t + grid / 2.0) / grid).floor();
    let mut best = t;
    let mut best_d = f64::INFINITY;
    for kk in [k - 1.0, k, k + 1.0] {
        let line = kk * grid + if (kk as i64).rem_euclid(2) == 1 { off } else { 0.0 };
        let d = (line - t).abs();
        if d < best_d {
            best_d = d;
            best = line;
        }
    }
    best
}

/// Quantises the selected notes (see `QuantOpts`).
pub fn quantise(v: &mut [SelNote], o: &QuantOpts, seed: u64) {
    let grid = o.grid;
    if !(grid.is_finite() && grid >= 1.0) {
        return;
    }
    let (strength, swing, include, exclude, random) = (unit(o.strength), unit(o.swing), unit(o.include), unit(o.exclude), unit(o.random));
    let half = grid / 2.0;
    let mut rng = XorShift::new(seed);
    for n in v.iter_mut().filter(|n| n.sel) {
        let (s0, e0) = (n.note.start, n.note.start + n.note.len);
        let d = nearest_line(s0, grid, swing) - s0;
        if include < 1.0 && d.abs() > include * half {
            continue;
        }
        if d.abs() < exclude * half {
            continue;
        }
        let mut s = s0 + d * strength;
        if random > 0.0 {
            s += rng.signed() * random * half;
        }
        let s = s.max(0.0);
        let len = if o.ends {
            let e = e0 + (nearest_line(e0, grid, swing) - e0) * strength;
            e - s
        } else if o.keep_duration {
            n.note.len
        } else {
            e0 - s
        };
        n.note.start = s;
        n.note.len = len.max(MIN_LEN);
    }
}

/// Shortens selected notes that still sound when the next selected note of the same pitch starts.
pub fn remove_overlap(v: &mut [SelNote]) {
    let mut order: Vec<usize> = (0..v.len()).filter(|&i| v[i].sel).collect();
    order.sort_by(|&a, &b| v[a].note.pitch.cmp(&v[b].note.pitch).then(v[a].note.start.total_cmp(&v[b].note.start)));
    for w in order.windows(2) {
        let nb = v[w[1]].note;
        let na = &mut v[w[0]].note;
        if na.pitch == nb.pitch && na.start + na.len > nb.start {
            na.len = (nb.start - na.start).max(MIN_LEN);
        }
    }
}

/// Runs op `OP_FIRST..=OP_LAST` on the selection.
pub fn apply(v: &mut [SelNote], op: u32, a: f64, b: f64, c: f64, seed: u32) {
    match op {
        OP_Q_WINDOW => quantise(v, &QuantOpts { grid: a, include: if b.is_finite() { b } else { 1.0 }, exclude: c, ..QuantOpts::default() }, 0),
        OP_Q_KEEP_END => quantise(v, &QuantOpts { grid: a, strength: b, swing: c, keep_duration: false, ..QuantOpts::default() }, 0),
        OP_Q_ENDS_SWING => quantise(v, &QuantOpts { grid: a, strength: b, swing: c, ends: true, ..QuantOpts::default() }, 0),
        OP_Q_RANDOM => quantise(v, &QuantOpts { grid: a, random: b, ..QuantOpts::default() }, seed as u64),
        OP_REMOVE_OVERLAP => remove_overlap(v),
        OP_SPLIT_PITCH => {
            if !(a.is_finite() && b.is_finite()) {
                return;
            }
            let (lo, hi) = (a.min(b), a.max(b));
            let outside = c >= 0.5;
            for n in v.iter_mut().filter(|n| n.sel) {
                let p = n.note.pitch as f64;
                n.sel = (p >= lo && p <= hi) != outside;
            }
        }
        OP_VEL_LIMIT => {
            if !(a.is_finite() && b.is_finite()) {
                return;
            }
            let (lo, hi) = ((a.min(b) as f32).clamp(0.01, 1.0), (a.max(b) as f32).clamp(0.01, 1.0));
            for n in v.iter_mut().filter(|n| n.sel) {
                n.note.vel = n.note.vel.clamp(lo, hi);
            }
        }
        _ => {}
    }
}

impl MidiClip {
    /// Quantises the notes with ids in `sel` (all when empty) with every option; returns their ids.
    pub fn quantise_ex(&mut self, sel: &[u32], o: &QuantOpts, seed: u64) -> Vec<u32> {
        self.ensure_ids();
        let all = sel.is_empty();
        let mut v: Vec<SelNote> = self.notes.iter().map(|n| SelNote { note: *n, sel: all || sel.contains(&n.id) }).collect();
        quantise(&mut v, o, seed);
        self.notes = v.iter().map(|n| n.note).collect();
        let out = v.iter().filter(|n| n.sel).map(|n| n.note.id).collect();
        self.sort_notes();
        self.rev = self.rev.wrapping_add(1);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::clips::Note;

    fn n(pitch: u8, start: f64, len: f64) -> SelNote {
        SelNote { note: Note::new(start, len, pitch, 0.8), sel: true }
    }

    fn starts(v: &[SelNote]) -> Vec<f64> {
        v.iter().map(|n| n.note.start).collect()
    }

    fn q(v: &mut [SelNote], o: QuantOpts) {
        quantise(v, &o, 0x5EED_50DC_4AF7_0001);
    }

    #[test]
    fn quantise_full_strength_keeps_durations() {
        let mut v = vec![n(60, 10.0, 200.0), n(60, 230.0, 100.0), n(60, 365.0, 50.0), n(60, 20.0, 40.0)];
        q(&mut v, QuantOpts { grid: 240.0, ..Default::default() });
        assert_eq!(starts(&v), vec![0.0, 240.0, 480.0, 0.0]);
        assert_eq!(v.iter().map(|n| n.note.len).collect::<Vec<_>>(), vec![200.0, 100.0, 50.0, 40.0]);
    }

    #[test]
    fn quantise_half_strength_and_swing() {
        let mut v = vec![n(60, 20.0, 100.0), n(60, 220.0, 100.0)];
        q(&mut v, QuantOpts { grid: 240.0, strength: 0.5, ..Default::default() });
        assert_eq!(starts(&v), vec![10.0, 230.0]);
        let mut v = vec![n(60, 0.0, 10.0), n(60, 470.0, 10.0), n(60, 650.0, 10.0), n(60, 950.0, 10.0)];
        q(&mut v, QuantOpts { grid: 480.0, swing: 1.0, ..Default::default() });
        assert_eq!(starts(&v), vec![0.0, 640.0, 640.0, 960.0]);
    }

    #[test]
    fn quantise_include_exclude() {
        let mut v = vec![n(60, 50.0, 10.0), n(60, 100.0, 10.0)];
        q(&mut v, QuantOpts { grid: 240.0, include: 0.5, ..Default::default() });
        assert_eq!(starts(&v), vec![0.0, 100.0]);
        let mut v = vec![n(60, 20.0, 10.0), n(60, 50.0, 10.0)];
        q(&mut v, QuantOpts { grid: 240.0, exclude: 0.25, ..Default::default() });
        assert_eq!(starts(&v), vec![20.0, 0.0]);
    }

    #[test]
    fn quantise_ends_and_kept_end() {
        let mut v = vec![n(60, 10.0, 220.0)];
        q(&mut v, QuantOpts { grid: 240.0, ends: true, ..Default::default() });
        assert_eq!((v[0].note.start, v[0].note.len), (0.0, 240.0));
        let mut v = vec![n(60, 10.0, 220.0)];
        q(&mut v, QuantOpts { grid: 240.0, keep_duration: false, ..Default::default() });
        assert_eq!((v[0].note.start, v[0].note.len), (0.0, 230.0));
        let mut v = vec![n(60, 10.0, 5.0)];
        q(&mut v, QuantOpts { grid: 240.0, ends: true, ..Default::default() });
        assert_eq!(v[0].note.len, 1.0);
    }

    #[test]
    fn quantise_random_is_deterministic_and_bounded() {
        let o = QuantOpts { grid: 240.0, random: 0.5, ..Default::default() };
        let mut a: Vec<SelNote> = (0..50).map(|i| n(60, i as f64 * 240.0 + 7.0, 10.0)).collect();
        let mut b = a.clone();
        q(&mut a, o);
        q(&mut b, o);
        assert_eq!(starts(&a), starts(&b));
        for (i, x) in a.iter().enumerate().skip(1) {
            assert!((x.note.start - i as f64 * 240.0).abs() <= 60.0);
        }
        let mut c: Vec<SelNote> = (0..50).map(|i| n(60, i as f64 * 240.0 + 7.0, 10.0)).collect();
        quantise(&mut c, &o, 42);
        assert_ne!(starts(&a), starts(&c));
    }

    #[test]
    fn quantise_degenerate_options() {
        let mut v = vec![n(60, 17.0, 10.0)];
        q(&mut v, QuantOpts { grid: 0.0, ..Default::default() });
        q(&mut v, QuantOpts { grid: -5.0, ..Default::default() });
        q(&mut v, QuantOpts { grid: f64::NAN, ..Default::default() });
        assert_eq!(v[0].note.start, 17.0);
        q(&mut v, QuantOpts { grid: 240.0, strength: f64::NAN, swing: f64::INFINITY, ..Default::default() });
        assert_eq!(v[0].note.start, 17.0);
    }

    #[test]
    fn remove_overlap_trims_same_pitch_only() {
        let mut v = vec![n(60, 0.0, 500.0), n(60, 200.0, 500.0), n(61, 100.0, 500.0)];
        remove_overlap(&mut v);
        assert_eq!(v.iter().map(|n| n.note.len).collect::<Vec<_>>(), vec![200.0, 500.0, 500.0]);
    }

    #[test]
    fn split_by_pitch_and_velocity_limit() {
        let mut v = vec![n(36, 0.0, 1.0), n(60, 1.0, 1.0), n(72, 2.0, 1.0), n(48, 3.0, 1.0)];
        apply(&mut v, OP_SPLIT_PITCH, 60.0, 40.0, 0.0, 1);
        assert_eq!(v.iter().filter(|n| n.sel).map(|n| n.note.pitch).collect::<Vec<_>>(), vec![60, 48]);
        let mut v = vec![n(36, 0.0, 1.0), n(60, 1.0, 1.0), n(72, 2.0, 1.0)];
        apply(&mut v, OP_SPLIT_PITCH, 40.0, 60.0, 1.0, 1);
        assert_eq!(v.iter().filter(|n| n.sel).map(|n| n.note.pitch).collect::<Vec<_>>(), vec![36, 72]);
        let mut v = vec![n(60, 0.0, 1.0), n(60, 0.0, 1.0)];
        v[0].note.vel = 0.1;
        v[1].note.vel = 0.95;
        apply(&mut v, OP_VEL_LIMIT, 0.8, 0.3, 0.0, 1);
        assert_eq!(v.iter().map(|n| n.note.vel).collect::<Vec<_>>(), vec![0.3, 0.8]);
    }

    #[test]
    fn clip_tool_dispatch_and_quantise_ex() {
        let mut c = MidiClip::default();
        c.add_notes(&[Note::new(10.0, 300.0, 60, 0.8), Note::new(200.0, 300.0, 60, 0.8), Note::new(500.0, 100.0, 64, 0.8)]);
        let ids = c.tool(OP_REMOVE_OVERLAP, &[], 0.0, 0.0, 0.0);
        assert_eq!(ids.len(), 3);
        assert_eq!(c.notes[0].len, 190.0);
        let sel = c.tool(OP_SPLIT_PITCH, &[], 64.0, 64.0, 0.0);
        assert_eq!(sel.len(), 1);
        let out = c.quantise_ex(&[], &QuantOpts { grid: 240.0, ends: true, ..Default::default() }, 1);
        assert_eq!(out.len(), 3);
        assert_eq!(c.notes[0].start, 0.0);
    }
}
