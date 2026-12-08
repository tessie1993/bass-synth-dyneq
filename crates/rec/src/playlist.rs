//! A track compiled into the flat segment list the worklet plays, and the check the worklet runs
//! before it swaps a list in.

use crate::model::{Clip, Track};
use crate::{db_to_gain, Segment, CLIP_GAIN_MIN_DB, MAX_CLIPS, SEG_BYTES, SEG_REVERSE};

fn fade_u32(f: i64) -> u32 {
    f.clamp(0, u32::MAX as i64) as u32
}

pub fn segment(c: &Clip) -> Segment {
    Segment {
        start: c.start,
        len: c.len,
        src_off: c.src_off,
        source: c.source.id,
        gain: db_to_gain(c.gain_db, CLIP_GAIN_MIN_DB),
        fade_in: fade_u32(c.fade_in),
        fade_out: fade_u32(c.fade_out),
        flags: if c.reverse { SEG_REVERSE } else { 0 },
    }
}

/// `b` continues `a` without a seam: adjacent in time, same source, gain and direction, and the
/// next source frame. Such a joint plays bit-exact, so neither side fades there.
pub fn joins(a: &Segment, b: &Segment) -> bool {
    if a.len <= 0 || b.len <= 0 {
        return false;
    }
    let step = if a.flags & SEG_REVERSE != 0 { -1 } else { 1 };
    a.end() == b.start
        && a.source == b.source
        && a.gain == b.gain
        && a.flags == b.flags
        && a.source_frame(a.len - 1) + step == b.source_frame(0)
}

/// Segments in start order; seamless joints carry no fades.
pub fn segments(track: &Track) -> Vec<Segment> {
    let mut out: Vec<Segment> = track.clips().iter().map(segment).collect();
    for i in 1..out.len() {
        if joins(&out[i - 1], &out[i]) {
            out[i - 1].fade_out = 0;
            out[i].fade_in = 0;
        }
    }
    out
}

/// Bytes for rec_playlist_set: SEG_BYTES per segment.
pub fn compile(track: &Track) -> Vec<u8> {
    let segs = segments(track);
    let mut out = vec![0u8; segs.len() * SEG_BYTES];
    for (s, chunk) in segs.iter().zip(out.chunks_exact_mut(SEG_BYTES)) {
        s.write(chunk);
    }
    out
}

// End of `s` if it may follow a segment ending at `prev_end`.
fn accept(s: &Segment, prev_end: i64) -> Option<i64> {
    let end = s.start.checked_add(s.len)?;
    s.src_off.checked_add(s.len)?;
    let fades = s.fade_in as i64 + s.fade_out as i64;
    let ok = s.len > 0
        && s.start >= prev_end
        && s.src_off >= 0
        && s.gain.is_finite()
        && s.gain >= 0.0
        && s.flags & !SEG_REVERSE == 0
        && fades <= s.len;
    if ok {
        Some(end)
    } else {
        None
    }
}

/// Whole segments, at most MAX_CLIPS, sorted and non-overlapping, sane fields. Does not allocate.
pub fn validate(bytes: &[u8]) -> bool {
    if bytes.len() % SEG_BYTES != 0 || bytes.len() / SEG_BYTES > MAX_CLIPS {
        return false;
    }
    let mut prev_end = 0;
    for chunk in bytes.chunks_exact(SEG_BYTES) {
        match accept(&Segment::read(chunk), prev_end) {
            Some(end) => prev_end = end,
            None => return false,
        }
    }
    true
}

pub fn decode(bytes: &[u8]) -> Option<Vec<Segment>> {
    if !validate(bytes) {
        return None;
    }
    Some(bytes.chunks_exact(SEG_BYTES).map(Segment::read).collect())
}

/// (source, source frame) heard at timeline frame `t`, if any.
pub fn lookup(segs: &[Segment], t: i64) -> Option<(u32, i64)> {
    let i = segs.partition_point(|s| s.end() <= t);
    let s = segs.get(i)?;
    if s.start <= t {
        Some((s.source, s.source_frame(t - s.start)))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{FreedList, Source};
    use crate::EDGE_FADE;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn track() -> (Track, Rc<Source>) {
        let f: FreedList = Rc::new(RefCell::new(Vec::new()));
        let s = Rc::new(Source::new(9, 2, 100_000, &f));
        let mut t = Track::new(1, "T".to_string());
        let mut ids = 2;
        assert!(t.place(Clip::window(1, Rc::clone(&s), 1_000, 500, 20_000), &mut ids));
        (t, s)
    }

    #[test]
    fn a_compiled_track_survives_the_wire_and_validates() {
        let (mut t, _s) = track();
        let mut ids = 10;
        t.split(1, 5_000, &mut ids).unwrap();
        let bytes = compile(&t);
        assert_eq!(bytes.len(), 2 * SEG_BYTES);
        assert!(validate(&bytes));
        let segs = decode(&bytes).unwrap();
        assert_eq!(segs, segments(&t));
        assert_eq!(segs[0].source, 9);
        assert_eq!(segs[0].gain, 1.0);
        assert!(validate(&[]));
    }

    #[test]
    fn a_split_joint_is_exact_and_unfaded_for_both_directions() {
        for reverse in [false, true] {
            let (mut t, _s) = track();
            t.clips[0].reverse = reverse;
            let mut ids = 10;
            t.split(1, 7_777, &mut ids).unwrap();
            assert_eq!(t.clips()[0].fade_out, EDGE_FADE);
            let segs = segments(&t);
            assert!(joins(&segs[0], &segs[1]));
            assert_eq!((segs[0].fade_out, segs[1].fade_in), (0, 0));
            assert_eq!(segs[0].flags, if reverse { SEG_REVERSE } else { 0 });
        }
    }

    #[test]
    fn a_gap_or_a_gain_change_keeps_the_edge_fades() {
        let (mut t, _s) = track();
        let mut ids = 10;
        let r = t.split(1, 5_000, &mut ids).unwrap();
        t.clips[1].set_gain_db(-6.0);
        let segs = segments(&t);
        assert_eq!(
            (segs[0].fade_out, segs[1].fade_in),
            (EDGE_FADE as u32, EDGE_FADE as u32)
        );
        assert!((segs[1].gain - db_to_gain(-6.0, CLIP_GAIN_MIN_DB)).abs() < 1e-7);
        t.clips[1].set_gain_db(0.0);
        let mut moved = t.remove(r).unwrap();
        moved.start += 1;
        assert!(t.place(moved, &mut ids));
        let segs = segments(&t);
        assert!(!joins(&segs[0], &segs[1]));
        assert_eq!(segs[1].fade_in, EDGE_FADE as u32);
    }

    #[test]
    fn validate_refuses_overlaps_ragged_lengths_and_unknown_flags() {
        let (mut t, _s) = track();
        let mut ids = 10;
        t.split(1, 5_000, &mut ids).unwrap();
        let good = compile(&t);
        assert!(!validate(&good[..SEG_BYTES + 3]));

        let mut segs = segments(&t);
        segs[1].start -= 1;
        let mut bad = vec![0u8; 2 * SEG_BYTES];
        segs[0].write(&mut bad[..SEG_BYTES]);
        segs[1].write(&mut bad[SEG_BYTES..]);
        assert!(!validate(&bad));

        let mut s = segments(&t)[0];
        s.flags = 4;
        let mut one = [0u8; SEG_BYTES];
        s.write(&mut one);
        assert!(!validate(&one));
        s.flags = 0;
        s.len = 0;
        s.write(&mut one);
        assert!(!validate(&one));
        s.len = i64::MAX;
        s.write(&mut one);
        assert!(!validate(&one));
        assert!(decode(&one).is_none());
    }

    #[test]
    fn lookup_finds_the_segment_under_a_frame() {
        let (t, _s) = track();
        let segs = segments(&t);
        assert_eq!(lookup(&segs, 999), None);
        assert_eq!(lookup(&segs, 1_000), Some((9, 500)));
        assert_eq!(lookup(&segs, 20_999), Some((9, 20_499)));
        assert_eq!(lookup(&segs, 21_000), None);
    }
}
