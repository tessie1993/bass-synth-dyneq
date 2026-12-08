//! The saved project: a versioned binary document closed by a CRC-32. The worker writes it to
//! project.a and project.b in turn with a rising sequence number; the loader takes the newest copy
//! that decodes completely, so a write cut short never loses the song. Audio and summaries live
//! in their own files; this holds the document, the source table and the master settings.

use std::rc::Rc;

use crate::master::{MASTER_PARAMS, MASTER_PARAM_COUNT, P_COMP_ON, P_EQ_ON, P_HP_ON, P_LIMITER_ON};
use crate::model::{blocks_for, BlockState, Clip, LoopRegion, Options, Project, Source, Track};
use crate::pool::MAX_SOURCE_BLOCKS;
use crate::{
    BLOCK_FRAMES, CLIP_GAIN_MAX_DB, CLIP_GAIN_MIN_DB, MAX_CLIPS, MAX_TRACKS, TRACK_GAIN_MAX_DB, TRACK_GAIN_MIN_DB,
};

pub const MAGIC: [u8; 4] = *b"RECP";
pub const VERSION: u32 = 1;
/// Magic, version, sequence number, body length.
pub const HEADER_BYTES: usize = 16;
pub const CRC_BYTES: usize = 4;
pub const MAX_NAME_BYTES: usize = 1_024;
pub const RATE_MIN: f64 = 1_000.0;
pub const RATE_MAX: f64 = 768_000.0;
pub const BPM_MAX: f64 = 1_000.0;
pub const COUNT_IN_MAX: u32 = 16;
pub const CLICK_LEVEL_MAX: f32 = 4.0;

const SWITCHES: [u32; 4] = [P_EQ_ON, P_HP_ON, P_COMP_ON, P_LIMITER_ON];
const MAX_SOURCE_FRAMES: i64 = MAX_SOURCE_BLOCKS as i64 * BLOCK_FRAMES as i64;
const SOURCE_MIN_BYTES: usize = 4 + 1 + 8 + 1;
const CLIP_BYTES: usize = 4 + 4 + 8 + 8 + 8 + 4 + 8 + 8 + 1;

const OPT_MASTER: u8 = 1;
const OPT_SYNC: u8 = 2;
const OPT_METRONOME: u8 = 4;
const TRACK_MUTE: u8 = 1;
const TRACK_SOLO: u8 = 2;
const TRACK_ARM: u8 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadError {
    /// Shorter than its header says: a write that did not finish.
    Truncated,
    NotProject,
    /// Written by another version; the caller must leave the file alone.
    Version(u32),
    Crc,
    /// Checksum good but a field is out of range or inconsistent.
    Damaged,
}

#[derive(Debug)]
pub struct Saved {
    pub project: Project,
    pub master: [f32; MASTER_PARAM_COUNT],
    pub seq: u32,
}

const fn crc_table() -> [u32; 256] {
    let mut t = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        t[i] = c;
        i += 1;
    }
    t
}

const CRC_TABLE: [u32; 256] = crc_table();

/// CRC-32 (IEEE, reflected), as in zip and PNG.
pub fn crc32(b: &[u8]) -> u32 {
    let mut c = !0u32;
    for &x in b {
        c = CRC_TABLE[((c ^ x as u32) & 0xff) as usize] ^ (c >> 8);
    }
    !c
}

pub(crate) fn put_u8(b: &mut Vec<u8>, v: u8) {
    b.push(v);
}

pub(crate) fn put_u16(b: &mut Vec<u8>, v: u16) {
    b.extend_from_slice(&v.to_le_bytes());
}

pub(crate) fn put_u32(b: &mut Vec<u8>, v: u32) {
    b.extend_from_slice(&v.to_le_bytes());
}

pub(crate) fn put_i64(b: &mut Vec<u8>, v: i64) {
    b.extend_from_slice(&v.to_le_bytes());
}

pub(crate) fn put_f32(b: &mut Vec<u8>, v: f32) {
    b.extend_from_slice(&v.to_le_bytes());
}

pub(crate) fn put_f64(b: &mut Vec<u8>, v: f64) {
    b.extend_from_slice(&v.to_le_bytes());
}

/// Bounds-checked little-endian reads; every read past the end is None.
pub(crate) struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(b: &'a [u8]) -> Self {
        Reader { b, at: 0 }
    }

    pub(crate) fn left(&self) -> usize {
        self.b.len() - self.at
    }

    pub(crate) fn done(&self) -> bool {
        self.at == self.b.len()
    }

    pub(crate) fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.at.checked_add(n)?;
        let s = self.b.get(self.at..end)?;
        self.at = end;
        Some(s)
    }

    fn arr<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }

    pub(crate) fn u8(&mut self) -> Option<u8> {
        Some(self.arr::<1>()?[0])
    }

    pub(crate) fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.arr()?))
    }

    pub(crate) fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.arr()?))
    }

    pub(crate) fn i64(&mut self) -> Option<i64> {
        Some(i64::from_le_bytes(self.arr()?))
    }

    pub(crate) fn f32(&mut self) -> Option<f32> {
        Some(f32::from_le_bytes(self.arr()?))
    }

    pub(crate) fn f64(&mut self) -> Option<f64> {
        Some(f64::from_le_bytes(self.arr()?))
    }
}

/// The value Master::set would store for `v`; a non-finite value falls back to the default.
pub fn master_canonical(id: usize, v: f32) -> f32 {
    let Some(&(pid, _, lo, hi, def)) = MASTER_PARAMS.get(id) else {
        return 0.0;
    };
    if !v.is_finite() {
        return def;
    }
    if SWITCHES.contains(&pid) {
        if v >= 0.5 {
            1.0
        } else {
            0.0
        }
    } else {
        v.clamp(lo, hi)
    }
}

fn block_code(s: BlockState) -> u8 {
    match s {
        BlockState::Present => 0,
        BlockState::Mono => 1,
        BlockState::Freed => 2,
    }
}

fn block_state(c: u8) -> Option<BlockState> {
    match c {
        0 => Some(BlockState::Present),
        1 => Some(BlockState::Mono),
        2 => Some(BlockState::Freed),
        _ => None,
    }
}

/// Sources the clips refer to, once each, by id.
fn referenced(p: &Project) -> Vec<Rc<Source>> {
    let mut out: Vec<Rc<Source>> = Vec::new();
    for t in &p.tracks {
        for c in t.clips() {
            if !out.iter().any(|s| s.id == c.source.id) {
                out.push(Rc::clone(&c.source));
            }
        }
    }
    out.sort_by_key(|s| s.id);
    out
}

fn name_bytes(name: &str) -> &[u8] {
    let mut end = name.len().min(MAX_NAME_BYTES);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    &name.as_bytes()[..end]
}

/// The document, the master values (missing ones take their defaults) and the sequence number.
pub fn save(p: &Project, master: &[f32], seq: u32) -> Vec<u8> {
    let mut b = Vec::new();
    put_f64(&mut b, p.rate);
    put_f64(&mut b, p.bpm);
    put_i64(&mut b, p.cursor);
    let lr = &p.loop_region;
    put_i64(&mut b, lr.start);
    put_i64(&mut b, lr.len);
    let (has, ba, bb) = match lr.beats {
        Some((x, y)) => (1, x, y),
        None => (0, 0.0, 0.0),
    };
    put_u8(&mut b, has);
    put_f64(&mut b, ba);
    put_f64(&mut b, bb);
    let o = &p.options;
    let mut flags = 0;
    if o.master {
        flags |= OPT_MASTER;
    }
    if o.sync {
        flags |= OPT_SYNC;
    }
    if o.metronome {
        flags |= OPT_METRONOME;
    }
    put_u8(&mut b, flags);
    put_f32(&mut b, o.click_level);
    put_u32(&mut b, o.count_in_bars);
    put_u32(&mut b, p.next_clip);
    put_u32(&mut b, p.next_track);
    put_u32(&mut b, p.next_source);

    put_u32(&mut b, MASTER_PARAM_COUNT as u32);
    for (id, param) in MASTER_PARAMS.iter().enumerate().take(MASTER_PARAM_COUNT) {
        put_f32(&mut b, master_canonical(id, master.get(id).copied().unwrap_or(param.4)));
    }

    let sources = referenced(p);
    put_u32(&mut b, sources.len() as u32);
    for s in &sources {
        put_u32(&mut b, s.id);
        put_u8(&mut b, s.channels as u8);
        put_i64(&mut b, s.frames);
        for i in 0..blocks_for(s.frames) {
            put_u8(&mut b, block_code(s.block(i)));
        }
    }

    put_u32(&mut b, p.tracks.len() as u32);
    for t in &p.tracks {
        put_u32(&mut b, t.id);
        let name = name_bytes(&t.name);
        put_u16(&mut b, name.len() as u16);
        b.extend_from_slice(name);
        put_f32(&mut b, t.gain_db);
        put_f32(&mut b, t.pan);
        let mut f = 0;
        if t.mute {
            f |= TRACK_MUTE;
        }
        if t.solo {
            f |= TRACK_SOLO;
        }
        if t.arm {
            f |= TRACK_ARM;
        }
        put_u8(&mut b, f);
        put_u32(&mut b, t.colour);
        put_u32(&mut b, t.clips().len() as u32);
        for c in t.clips() {
            put_u32(&mut b, c.id);
            put_u32(&mut b, c.source.id);
            put_i64(&mut b, c.start);
            put_i64(&mut b, c.len);
            put_i64(&mut b, c.src_off);
            put_f32(&mut b, c.gain_db);
            put_i64(&mut b, c.fade_in);
            put_i64(&mut b, c.fade_out);
            put_u8(&mut b, c.reverse as u8);
        }
    }

    let mut out = Vec::with_capacity(HEADER_BYTES + b.len() + CRC_BYTES);
    out.extend_from_slice(&MAGIC);
    put_u32(&mut out, VERSION);
    put_u32(&mut out, seq);
    put_u32(&mut out, b.len() as u32);
    out.extend_from_slice(&b);
    let crc = crc32(&out);
    put_u32(&mut out, crc);
    out
}

/// Everything is checked before the document is returned: a damaged file yields no partial state.
pub fn load(b: &[u8]) -> Result<Saved, LoadError> {
    let mut r = Reader::new(b);
    let magic = r.take(4).ok_or(LoadError::Truncated)?;
    if magic != &MAGIC[..] {
        return Err(LoadError::NotProject);
    }
    let version = r.u32().ok_or(LoadError::Truncated)?;
    if version != VERSION {
        return Err(LoadError::Version(version));
    }
    let seq = r.u32().ok_or(LoadError::Truncated)?;
    let n = r.u32().ok_or(LoadError::Truncated)? as usize;
    let total = HEADER_BYTES
        .checked_add(n)
        .and_then(|x| x.checked_add(CRC_BYTES))
        .ok_or(LoadError::Damaged)?;
    if b.len() < total {
        return Err(LoadError::Truncated);
    }
    if b.len() > total {
        return Err(LoadError::Damaged);
    }
    let body_end = total - CRC_BYTES;
    let stored = Reader::new(&b[body_end..]).u32().ok_or(LoadError::Truncated)?;
    if crc32(&b[..body_end]) != stored {
        return Err(LoadError::Crc);
    }
    let (project, master) = decode_body(&b[HEADER_BYTES..body_end]).ok_or(LoadError::Damaged)?;
    Ok(Saved { project, master, seq })
}

fn decode_body(b: &[u8]) -> Option<(Project, [f32; MASTER_PARAM_COUNT])> {
    let mut r = Reader::new(b);
    let rate = r.f64()?;
    let bpm = r.f64()?;
    if !(RATE_MIN..=RATE_MAX).contains(&rate) || !(bpm > 0.0 && bpm <= BPM_MAX) {
        return None;
    }
    let mut p = Project::new(rate, bpm);
    let max = p.max_frames();
    let cursor = r.i64()?;
    let ls = r.i64()?;
    let ll = r.i64()?;
    let has = r.u8()?;
    let ba = r.f64()?;
    let bb = r.f64()?;
    if !(0..=max).contains(&cursor) || ls < 0 || ll < 0 || ls > max || ll > max - ls {
        return None;
    }
    let beats = match has {
        0 if ba.to_bits() == 0 && bb.to_bits() == 0 => None,
        1 if ba.is_finite() && bb.is_finite() => Some((ba, bb)),
        _ => return None,
    };
    let flags = r.u8()?;
    let click_level = r.f32()?;
    let count_in_bars = r.u32()?;
    if flags & !(OPT_MASTER | OPT_SYNC | OPT_METRONOME) != 0
        || !(0.0..=CLICK_LEVEL_MAX).contains(&click_level)
        || count_in_bars > COUNT_IN_MAX
    {
        return None;
    }
    let next_clip = r.u32()?;
    let next_track = r.u32()?;
    let next_source = r.u32()?;

    if r.u32()? as usize != MASTER_PARAM_COUNT {
        return None;
    }
    let mut master = [0.0f32; MASTER_PARAM_COUNT];
    for (id, v) in master.iter_mut().enumerate() {
        let x = r.f32()?;
        if master_canonical(id, x) != x {
            return None;
        }
        *v = x;
    }

    let ns = r.u32()? as usize;
    if ns > r.left() / SOURCE_MIN_BYTES {
        return None;
    }
    let mut sources: Vec<Rc<Source>> = Vec::with_capacity(ns);
    for _ in 0..ns {
        let id = r.u32()?;
        let channels = r.u8()?;
        let frames = r.i64()?;
        if !(channels == 1 || channels == 2)
            || frames <= 0
            || frames > MAX_SOURCE_FRAMES
            || id >= next_source
            || sources.iter().any(|s| s.id == id)
        {
            return None;
        }
        // The states are read before the source exists, so a damaged length cannot allocate.
        let states = r.take(blocks_for(frames))?;
        let mut s = Source::new(id, channels as u32, frames, p.freed_list());
        for (i, &code) in states.iter().enumerate() {
            s.set_block(i, block_state(code)?, &[]);
        }
        sources.push(Rc::new(s));
    }

    let nt = r.u32()? as usize;
    if nt == 0 || nt > MAX_TRACKS {
        return None;
    }
    let mut tracks = Vec::with_capacity(nt);
    for _ in 0..nt {
        let id = r.u32()?;
        let nl = r.u16()? as usize;
        if nl > MAX_NAME_BYTES {
            return None;
        }
        let name = std::str::from_utf8(r.take(nl)?).ok()?.to_string();
        let gain_db = r.f32()?;
        let pan = r.f32()?;
        let tf = r.u8()?;
        let colour = r.u32()?;
        if id >= next_track
            || !(TRACK_GAIN_MIN_DB..=TRACK_GAIN_MAX_DB).contains(&gain_db)
            || !(-1.0..=1.0).contains(&pan)
            || tf & !(TRACK_MUTE | TRACK_SOLO | TRACK_ARM) != 0
        {
            return None;
        }
        let mut t = Track::new(id, name);
        t.gain_db = gain_db;
        t.pan = pan;
        t.mute = tf & TRACK_MUTE != 0;
        t.solo = tf & TRACK_SOLO != 0;
        t.arm = tf & TRACK_ARM != 0;
        t.colour = colour;
        let nc = r.u32()? as usize;
        if nc > MAX_CLIPS || nc > r.left() / CLIP_BYTES {
            return None;
        }
        let mut clips = Vec::with_capacity(nc);
        for _ in 0..nc {
            let cid = r.u32()?;
            let sid = r.u32()?;
            let start = r.i64()?;
            let len = r.i64()?;
            let off = r.i64()?;
            let gain = r.f32()?;
            let fade_in = r.i64()?;
            let fade_out = r.i64()?;
            let rev = r.u8()?;
            let src = sources.iter().find(|s| s.id == sid)?;
            // Range checks first: the model's own checks add these fields together.
            let fits = start >= 0
                && len > 0
                && start <= max
                && len <= max - start
                && off >= 0
                && off <= src.frames
                && len <= src.frames - off;
            if !fits
                || cid >= next_clip
                || rev > 1
                || fade_in < 0
                || fade_out < 0
                || !(CLIP_GAIN_MIN_DB..=CLIP_GAIN_MAX_DB).contains(&gain)
            {
                return None;
            }
            let mut c = Clip::window(cid, Rc::clone(src), start, off, len);
            c.gain_db = gain;
            c.fade_in = fade_in;
            c.fade_out = fade_out;
            c.reverse = rev == 1;
            clips.push(c);
        }
        t.clips = clips;
        tracks.push(Rc::new(t));
    }
    if !r.done() {
        return None;
    }

    p.tracks = tracks;
    p.cursor = cursor;
    p.loop_region = LoopRegion {
        start: ls,
        len: ll,
        beats,
    };
    p.options = Options {
        master: flags & OPT_MASTER != 0,
        sync: flags & OPT_SYNC != 0,
        metronome: flags & OPT_METRONOME != 0,
        click_level,
        count_in_bars,
    };
    p.next_clip = next_clip;
    p.next_track = next_track;
    p.next_source = next_source;
    if !p.check() {
        return None;
    }
    Some((p, master))
}

// Sequence numbers wrap; the newer one is less than half the range ahead.
fn newer(a: u32, b: u32) -> bool {
    (a.wrapping_sub(b) as i32) > 0
}

/// The newest copy that loads, with its slot (0 = a, 1 = b); the next save goes to the other slot
/// with seq + 1. A copy refused for its version is skipped here; the caller must not overwrite it.
pub fn load_newest(a: Option<&[u8]>, b: Option<&[u8]>) -> Option<(usize, Saved)> {
    let la = a.and_then(|x| load(x).ok());
    let lb = b.and_then(|x| load(x).ok());
    match (la, lb) {
        (Some(x), Some(y)) => {
            if newer(y.seq, x.seq) {
                Some((1, y))
            } else {
                Some((0, x))
            }
        }
        (Some(x), None) => Some((0, x)),
        (None, Some(y)) => Some((1, y)),
        (None, None) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::master::{P_COMP_THRESHOLD, P_LEVEL, P_LIMITER_CEILING, P_LOW_GAIN};
    use crate::model::{next_id, BLOCK};

    fn defaults() -> [f32; MASTER_PARAM_COUNT] {
        let mut m = [0.0; MASTER_PARAM_COUNT];
        for (v, p) in m.iter_mut().zip(MASTER_PARAMS) {
            *v = p.4;
        }
        m
    }

    fn sample() -> (Project, [f32; MASTER_PARAM_COUNT]) {
        let mut p = Project::new(48_000.0, 128.0);
        p.add_track().unwrap();
        p.add_track().unwrap();
        let a = Rc::new(p.new_source(2, 3 * BLOCK + 100));
        let b = Rc::new(p.new_source(1, 20_000));
        a.free_blocks(1, 2);
        let mut ids = p.next_clip;
        let c1 = Clip::window(next_id(&mut ids), Rc::clone(&a), 0, 0, 1_000);
        let mut c2 = Clip::window(next_id(&mut ids), Rc::clone(&a), 4_000, 2 * BLOCK + 10, 5_000);
        c2.reverse = true;
        c2.set_gain_db(-3.5);
        c2.fade_in = 100;
        c2.fade_out = 200;
        let mut c3 = Clip::window(next_id(&mut ids), Rc::clone(&b), 96_000, 500, 10_000);
        c3.set_gain_db(12.0);
        {
            let t = p.track_mut(0).unwrap();
            t.name = "Bass".to_string();
            assert!(t.place(c1, &mut ids));
            assert!(t.place(c2, &mut ids));
        }
        {
            let t = p.track_mut(1).unwrap();
            t.name = "Lead \u{2713} \u{1f3b9}".to_string();
            t.set_gain_db(-4.5);
            t.set_pan(0.25);
            t.mute = true;
            t.arm = true;
            t.colour = 5;
            assert!(t.place(c3, &mut ids));
        }
        p.track_mut(2).unwrap().solo = true;
        p.next_clip = ids;
        p.cursor = 12_345;
        p.loop_region = LoopRegion {
            start: 96_000,
            len: 96_000,
            beats: Some((4.0, 4.0)),
        };
        p.options = Options {
            master: true,
            sync: false,
            metronome: true,
            click_level: 0.75,
            count_in_bars: 1,
        };
        assert!(p.check());
        let mut m = defaults();
        m[P_COMP_ON as usize] = 1.0;
        m[P_COMP_THRESHOLD as usize] = -24.0;
        m[P_LOW_GAIN as usize] = 3.5;
        m[P_LEVEL as usize] = -2.0;
        (p, m)
    }

    fn reseal(b: &mut [u8]) {
        let end = b.len() - CRC_BYTES;
        let crc = crc32(&b[..end]);
        b[end..].copy_from_slice(&crc.to_le_bytes());
    }

    #[test]
    fn crc_matches_the_standard_check_value() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
        assert_eq!(crc32(b""), 0);
    }

    #[test]
    fn save_load_save_is_byte_identical_and_keeps_every_field() {
        let (p, m) = sample();
        let first = save(&p, &m, 7);
        let s = load(&first).unwrap();
        assert_eq!(save(&s.project, &s.master, s.seq), first);
        assert_eq!(s.seq, 7);
        assert_eq!(s.master, m);
        let q = &s.project;
        assert_eq!((q.rate, q.bpm, q.cursor), (48_000.0, 128.0, 12_345));
        assert_eq!(q.loop_region, p.loop_region);
        assert_eq!(q.options, p.options);
        assert_eq!(
            (q.next_clip, q.next_track, q.next_source),
            (p.next_clip, p.next_track, p.next_source)
        );
        assert_eq!(q.tracks.len(), 3);
        for (a, b) in q.tracks.iter().zip(&p.tracks) {
            assert_eq!(
                (&a.name, a.id, a.gain_db, a.pan, a.mute, a.solo, a.arm, a.colour),
                (&b.name, b.id, b.gain_db, b.pan, b.mute, b.solo, b.arm, b.colour)
            );
            assert_eq!(a.clips().len(), b.clips().len());
            for (x, y) in a.clips().iter().zip(b.clips()) {
                assert_eq!(
                    (
                        x.id,
                        x.source.id,
                        x.start,
                        x.len,
                        x.src_off,
                        x.gain_db,
                        x.fade_in,
                        x.fade_out,
                        x.reverse
                    ),
                    (
                        y.id,
                        y.source.id,
                        y.start,
                        y.len,
                        y.src_off,
                        y.gain_db,
                        y.fade_in,
                        y.fade_out,
                        y.reverse
                    )
                );
                assert_eq!(
                    (x.source.channels, x.source.frames),
                    (y.source.channels, y.source.frames)
                );
            }
        }
        let a = &q.tracks[0].clips()[0].source;
        let states: Vec<BlockState> = (0..4).map(|i| a.block(i)).collect();
        assert_eq!(
            states,
            vec![
                BlockState::Present,
                BlockState::Freed,
                BlockState::Present,
                BlockState::Present
            ]
        );
        // the two clips over the first source share it after loading, as they did before saving
        assert!(Rc::ptr_eq(
            &q.tracks[0].clips()[0].source,
            &q.tracks[0].clips()[1].source
        ));
        assert!(q.take_freed().is_empty());
    }

    #[test]
    fn every_single_byte_corruption_is_refused_by_the_checksum() {
        let (p, m) = sample();
        let good = save(&p, &m, 3);
        for i in 0..good.len() {
            for x in 1..=255u8 {
                let mut bad = good.clone();
                bad[i] ^= x;
                assert!(load(&bad).is_err(), "byte {i} xor {x} loaded");
            }
        }
    }

    #[test]
    fn a_resealed_corruption_is_refused_or_loads_a_valid_document_never_panics() {
        let (p, m) = sample();
        let good = save(&p, &m, 3);
        let body = HEADER_BYTES..good.len() - CRC_BYTES;
        let mut refused = 0;
        for i in body.clone() {
            for v in [0x00u8, 0x01, 0x7f, 0x80, 0xfe, 0xff, good[i] ^ 0x01, good[i] ^ 0x80] {
                let mut bad = good.clone();
                bad[i] = v;
                reseal(&mut bad);
                match load(&bad) {
                    Ok(s) => {
                        assert!(s.project.check(), "byte {i} = {v} loaded an invalid document");
                        assert!(load(&save(&s.project, &s.master, s.seq)).is_ok());
                    }
                    Err(e) => {
                        assert_eq!(e, LoadError::Damaged);
                        refused += 1;
                    }
                }
            }
        }
        assert!(refused > body.len() / 2, "only {refused} refused");
    }

    #[test]
    fn truncation_at_every_length_is_refused() {
        let (p, m) = sample();
        let good = save(&p, &m, 1);
        for n in 0..good.len() {
            assert!(load(&good[..n]).is_err(), "length {n} loaded");
        }
        let mut long = good.clone();
        long.push(0);
        assert_eq!(load(&long).unwrap_err(), LoadError::Damaged);
        assert_eq!(load(&good[..10]).unwrap_err(), LoadError::Truncated);
    }

    #[test]
    fn the_newest_good_copy_wins_and_an_unknown_version_is_refused() {
        let (p, m) = sample();
        let a = save(&p, &m, 4);
        let b = save(&p, &m, 5);
        assert_eq!(load_newest(Some(a.as_slice()), Some(b.as_slice())).unwrap().0, 1);
        assert_eq!(load_newest(Some(b.as_slice()), Some(a.as_slice())).unwrap().0, 0);

        let cut = &b[..b.len() / 2];
        let (slot, s) = load_newest(Some(a.as_slice()), Some(cut)).unwrap();
        assert_eq!((slot, s.seq), (0, 4));

        let mut future = b.clone();
        future[4..8].copy_from_slice(&2u32.to_le_bytes());
        reseal(&mut future);
        assert_eq!(load(&future).unwrap_err(), LoadError::Version(2));
        assert_eq!(load_newest(Some(a.as_slice()), Some(future.as_slice())).unwrap().0, 0);
        assert!(load_newest(None, Some(future.as_slice())).is_none());
        assert!(load_newest(None, None).is_none());

        let wrapped = save(&p, &m, 0);
        let before = save(&p, &m, u32::MAX);
        assert_eq!(
            load_newest(Some(before.as_slice()), Some(wrapped.as_slice()))
                .unwrap()
                .0,
            1
        );
        assert_eq!(load(b"RIFF....").unwrap_err(), LoadError::NotProject);
    }

    #[test]
    fn master_values_are_stored_as_the_master_would_hold_them() {
        let (p, _) = sample();
        let mut m = defaults();
        m[P_LEVEL as usize] = 99.0;
        m[P_COMP_ON as usize] = 0.7;
        m[P_LOW_GAIN as usize] = f32::NAN;
        let ceiling = P_LIMITER_CEILING as usize;
        m[ceiling] = -3.0;
        let s = load(&save(&p, &m[..ceiling], 0)).unwrap();
        assert_eq!(s.master[P_LEVEL as usize], 18.0);
        assert_eq!(s.master[P_COMP_ON as usize], 1.0);
        assert_eq!(s.master[P_LOW_GAIN as usize], 0.0);
        assert_eq!(s.master[ceiling], MASTER_PARAMS[ceiling].4);
    }
}
