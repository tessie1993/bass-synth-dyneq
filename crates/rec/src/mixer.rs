use crate::pool::Pool;
use crate::{
    db_to_gain, fade_gain, Segment, EDGE_FADE, MAX_CLIPS, MAX_TRACKS, SEG_BYTES, SEG_REVERSE, STOP_RAMP,
    TRACK_GAIN_MAX_DB, TRACK_GAIN_MIN_DB,
};

pub const CHUNK: usize = 256;
pub const MAX_LIVE: usize = 16;

pub const FIELD_GAIN: u32 = 0;
pub const FIELD_PAN: u32 = 1;
pub const FIELD_MUTE: u32 = 2;
pub const FIELD_SOLO: u32 = 3;

const JOIN_PREV: u8 = 1;
const JOIN_NEXT: u8 = 2;

#[derive(Clone, Copy, Debug)]
struct Ramp {
    cur: f32,
    target: f32,
    step: f32,
    left: u32,
}

impl Ramp {
    fn at(v: f32) -> Ramp {
        Ramp {
            cur: v,
            target: v,
            step: 0.0,
            left: 0,
        }
    }

    fn snap(&mut self, v: f32) {
        *self = Ramp::at(v);
    }

    fn set(&mut self, target: f32, frames: usize) {
        if frames == 0 {
            self.snap(target);
            return;
        }
        if target == self.target {
            return;
        }
        self.target = target;
        self.left = frames as u32;
        self.step = (target - self.cur) / frames as f32;
    }

    #[inline]
    fn next(&mut self) -> f32 {
        if self.left > 0 {
            self.left -= 1;
            self.cur = if self.left == 0 {
                self.target
            } else {
                self.cur + self.step
            };
        }
        self.cur
    }

    fn settled(&self) -> bool {
        self.left == 0
    }
}

#[derive(Clone, Debug)]
struct Track {
    segs: Vec<Segment>,
    joins: Vec<u8>,
    spare: Vec<Segment>,
    spare_joins: Vec<u8>,
    pending: bool,
    cursor: usize,
    cursor_at: i64,
    gain_db: f32,
    pan_v: f32,
    mute: bool,
    solo: bool,
    gain: Ramp,
    pan: Ramp,
    audible: Ramp,
    swap: Ramp,
    suppress: Option<i64>,
    peak: f32,
}

impl Track {
    fn new() -> Track {
        Track {
            segs: Vec::with_capacity(MAX_CLIPS),
            joins: Vec::with_capacity(MAX_CLIPS),
            spare: Vec::with_capacity(MAX_CLIPS),
            spare_joins: Vec::with_capacity(MAX_CLIPS),
            pending: false,
            cursor: 0,
            cursor_at: i64::MIN,
            gain_db: 0.0,
            pan_v: 0.0,
            mute: false,
            solo: false,
            gain: Ramp::at(1.0),
            pan: Ramp::at(0.0),
            audible: Ramp::at(1.0),
            swap: Ramp::at(1.0),
            suppress: None,
            peak: 0.0,
        }
    }

    fn swap_lists(&mut self) {
        std::mem::swap(&mut self.segs, &mut self.spare);
        std::mem::swap(&mut self.joins, &mut self.spare_joins);
        self.pending = false;
        self.cursor_at = i64::MIN;
    }

    fn settle(&mut self) {
        if self.pending {
            self.swap_lists();
        }
        self.swap.snap(1.0);
        self.gain.snap(self.gain.target);
        self.pan.snap(self.pan.target);
        self.audible.snap(self.audible.target);
        self.cursor_at = i64::MIN;
    }
}

#[derive(Clone, Copy, Debug)]
struct Live {
    track: usize,
    seg: Segment,
    retire: bool,
}

#[derive(Clone, Copy, Debug)]
struct Edges {
    cut_in: Option<i64>,
    loop_end: Option<i64>,
    tail_end: Option<i64>,
    silence_from: Option<i64>,
}

#[derive(Clone, Copy, Debug)]
struct Ctx {
    p: i64,
    n: usize,
    ramp: usize,
    cut_in: Option<i64>,
    loop_end: Option<i64>,
    tail: Option<(i64, usize, i64)>,
}

pub struct Mixer {
    tracks: Vec<Track>,
    live: Vec<Live>,
    ramp: usize,
    running: bool,
    stopping: bool,
    bus: Ramp,
    expected: Option<i64>,
    cut_in: Option<i64>,
    tail: Option<(i64, i64)>,
    looping: Option<(i64, i64)>,
    tl: Vec<f32>,
    tr: Vec<f32>,
    busbuf: Vec<f32>,
}

impl Mixer {
    pub fn new(rate: f64) -> Mixer {
        let ramp = if rate.is_finite() && rate > 0.0 {
            ((rate * 0.005).round() as usize).max(1)
        } else {
            STOP_RAMP
        };
        Mixer {
            tracks: (0..MAX_TRACKS).map(|_| Track::new()).collect(),
            live: Vec::with_capacity(MAX_LIVE),
            ramp,
            running: false,
            stopping: false,
            bus: Ramp::at(0.0),
            expected: None,
            cut_in: None,
            tail: None,
            looping: None,
            tl: vec![0.0; CHUNK],
            tr: vec![0.0; CHUNK],
            busbuf: vec![0.0; CHUNK],
        }
    }

    pub fn ramp_frames(&self) -> usize {
        self.ramp
    }

    // Rejected bytes leave the current list untouched. A sounding track fades the old list out
    // and the new one in over ramp_frames each; a silent or stopped one swaps at once.
    pub fn set_playlist(&mut self, track: usize, bytes: &[u8]) -> bool {
        if track >= self.tracks.len() || !valid_playlist(bytes) {
            return false;
        }
        let sounding = self.sounding(track);
        let ramp = self.ramp;
        let t = &mut self.tracks[track];
        t.spare.clear();
        for c in bytes.chunks_exact(SEG_BYTES) {
            t.spare.push(Segment::read(c));
        }
        mark_joins(&t.spare, &mut t.spare_joins);
        if sounding {
            if !t.pending {
                t.swap.set(0.0, ramp);
            }
            t.pending = true;
        } else {
            t.swap_lists();
            t.swap.snap(1.0);
            self.live.retain(|l| !(l.retire && l.track == track));
        }
        true
    }

    pub fn playlist(&self, track: usize) -> &[Segment] {
        match self.tracks.get(track) {
            Some(t) => &t.segs,
            None => &[],
        }
    }

    pub fn swap_pending(&self, track: usize) -> bool {
        self.tracks.get(track).is_some_and(|t| t.pending)
    }

    fn sounding(&self, track: usize) -> bool {
        self.running
            && self
                .tracks
                .get(track)
                .is_some_and(|t| t.audible.cur > 0.0 || t.audible.target > 0.0)
    }

    fn param_ramp(&self) -> usize {
        if self.running {
            self.ramp
        } else {
            0
        }
    }

    pub fn set_track(&mut self, track: usize, field: u32, value: f32) -> bool {
        match field {
            FIELD_GAIN => self.set_gain_db(track, value),
            FIELD_PAN => self.set_pan(track, value),
            FIELD_MUTE => self.set_mute(track, value >= 0.5),
            FIELD_SOLO => self.set_solo(track, value >= 0.5),
            _ => false,
        }
    }

    pub fn track_value(&self, track: usize, field: u32) -> f32 {
        let t = match self.tracks.get(track) {
            Some(t) => t,
            None => return 0.0,
        };
        match field {
            FIELD_GAIN => t.gain_db,
            FIELD_PAN => t.pan_v,
            FIELD_MUTE => t.mute as u8 as f32,
            FIELD_SOLO => t.solo as u8 as f32,
            _ => 0.0,
        }
    }

    pub fn set_gain_db(&mut self, track: usize, db: f32) -> bool {
        let n = self.param_ramp();
        match self.tracks.get_mut(track) {
            Some(t) => {
                let db = if db.is_nan() {
                    0.0
                } else {
                    db.clamp(TRACK_GAIN_MIN_DB, TRACK_GAIN_MAX_DB)
                };
                t.gain_db = db;
                t.gain.set(db_to_gain(db, TRACK_GAIN_MIN_DB), n);
                true
            }
            None => false,
        }
    }

    pub fn set_pan(&mut self, track: usize, pan: f32) -> bool {
        let n = self.param_ramp();
        match self.tracks.get_mut(track) {
            Some(t) => {
                let pan = if pan.is_nan() { 0.0 } else { pan.clamp(-1.0, 1.0) };
                t.pan_v = pan;
                t.pan.set(pan, n);
                true
            }
            None => false,
        }
    }

    pub fn set_mute(&mut self, track: usize, on: bool) -> bool {
        match self.tracks.get_mut(track) {
            Some(t) => t.mute = on,
            None => return false,
        }
        self.update_audible();
        true
    }

    pub fn set_solo(&mut self, track: usize, on: bool) -> bool {
        match self.tracks.get_mut(track) {
            Some(t) => t.solo = on,
            None => return false,
        }
        self.update_audible();
        true
    }

    fn update_audible(&mut self) {
        let n = self.param_ramp();
        let any_solo = self.tracks.iter().any(|t| t.solo);
        for t in self.tracks.iter_mut() {
            let on = !t.mute && (!any_solo || t.solo);
            t.audible.set(if on { 1.0 } else { 0.0 }, n);
        }
    }

    // Playlist audio of the track from this frame on is faded out over EDGE_FADE frames and
    // then silent; live clips are not affected. Used under the first target of a loop record.
    pub fn set_suppress(&mut self, track: usize, from: Option<i64>) -> bool {
        match self.tracks.get_mut(track) {
            Some(t) => {
                t.suppress = from;
                true
            }
            None => false,
        }
    }

    pub fn live_add(&mut self, track: usize, seg: Segment) -> bool {
        if track >= MAX_TRACKS || seg.len <= 0 || seg.start < 0 || self.live.len() >= MAX_LIVE {
            return false;
        }
        self.live.push(Live {
            track,
            seg,
            retire: false,
        });
        true
    }

    // Entries on a track whose old playlist is still fading out leave together with that list,
    // so placing the passes and clearing the table in one message is heard neither twice nor gapped.
    pub fn live_clear(&mut self) {
        let tracks = &self.tracks;
        self.live.retain(|l| tracks.get(l.track).is_some_and(|t| t.pending));
        for l in self.live.iter_mut() {
            l.retire = true;
        }
    }

    pub fn live_count(&self) -> usize {
        self.live.len()
    }

    // The transport sets the end of each pass before rendering it; for a fractional loop length
    // that end moves by a frame between passes.
    pub fn set_loop(&mut self, start: i64, end: i64) {
        self.looping = if end > start { Some((start, end)) } else { None };
    }

    pub fn loop_bounds(&self) -> Option<(i64, i64)> {
        self.looping
    }

    pub fn start(&mut self, pos: i64) {
        if self.running {
            self.stopping = false;
            self.bus.set(1.0, STOP_RAMP);
            return;
        }
        for t in self.tracks.iter_mut() {
            t.settle();
        }
        self.live.retain(|l| !l.retire);
        self.running = true;
        self.stopping = false;
        self.bus.snap(1.0);
        self.expected = None;
        self.tail = None;
        self.cut_in = Some(pos);
    }

    pub fn stop(&mut self) {
        if self.running && !self.stopping {
            self.stopping = true;
            self.bus.set(0.0, STOP_RAMP);
        }
    }

    pub fn halt(&mut self) {
        self.running = false;
        self.stopping = false;
        self.bus.snap(0.0);
        self.expected = None;
        self.tail = None;
        self.cut_in = None;
        for t in self.tracks.iter_mut() {
            t.settle();
        }
        self.live.retain(|l| !l.retire);
    }

    pub fn running(&self) -> bool {
        self.running
    }

    pub fn stopping(&self) -> bool {
        self.stopping
    }

    pub fn peak(&self, track: usize) -> f32 {
        self.tracks.get(track).map_or(0.0, |t| t.peak)
    }

    pub fn reset_peaks(&mut self) {
        for t in self.tracks.iter_mut() {
            t.peak = 0.0;
        }
    }

    // Adds every track into out from timeline frame pos. A pos other than where the last call
    // ended is a jump: clips cut by it fade in over EDGE_FADE, and unless the jump is the wrap
    // from the loop end to the loop start the old position fades out over the same frames.
    pub fn render(&mut self, pool: &Pool, pos: i64, frames: usize, out_l: &mut [f32], out_r: &mut [f32]) {
        if !self.running {
            return;
        }
        let frames = frames.min(out_l.len()).min(out_r.len());
        if self.expected != Some(pos) {
            let wrap = match (self.expected, self.looping) {
                (Some(e), Some((s, end))) => e == end && pos == s,
                _ => false,
            };
            self.tail = match self.expected {
                Some(e) if !wrap => Some((e, 0)),
                _ => None,
            };
            self.cut_in = Some(pos);
            for t in self.tracks.iter_mut() {
                t.cursor_at = i64::MIN;
            }
        }
        let loop_end = self.looping.map(|(_, e)| e);
        let mut done = 0;
        while done < frames {
            let n = (frames - done).min(CHUNK);
            for b in self.busbuf[..n].iter_mut() {
                *b = self.bus.next();
            }
            let ctx = Ctx {
                p: pos + done as i64,
                n,
                ramp: self.ramp,
                cut_in: self.cut_in,
                loop_end,
                tail: self
                    .tail
                    .map(|(e, k)| (e + k, (EDGE_FADE - k).min(n as i64) as usize, e + EDGE_FADE)),
            };
            for (ti, t) in self.tracks.iter_mut().enumerate() {
                render_track(
                    ti,
                    t,
                    &mut self.live,
                    pool,
                    &ctx,
                    &self.busbuf[..n],
                    &mut self.tl,
                    &mut self.tr,
                    &mut out_l[done..done + n],
                    &mut out_r[done..done + n],
                );
            }
            if let Some((e, k)) = self.tail {
                let k = k + n as i64;
                self.tail = if k >= EDGE_FADE { None } else { Some((e, k)) };
            }
            done += n;
        }
        let end = pos + frames as i64;
        self.expected = Some(end);
        if self.cut_in.is_some_and(|c| end >= c + EDGE_FADE) {
            self.cut_in = None;
        }
        if self.stopping && self.bus.settled() && self.bus.cur == 0.0 {
            self.halt();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_track(
    ti: usize,
    t: &mut Track,
    live: &mut Vec<Live>,
    pool: &Pool,
    ctx: &Ctx,
    bus: &[f32],
    tl: &mut [f32],
    tr: &mut [f32],
    out_l: &mut [f32],
    out_r: &mut [f32],
) {
    let n = ctx
        .n
        .min(tl.len())
        .min(tr.len())
        .min(bus.len())
        .min(out_l.len())
        .min(out_r.len());
    let has_live = live.iter().any(|l| l.track == ti);
    if t.segs.is_empty() && !t.pending && !has_live {
        for _ in 0..n {
            t.gain.next();
            t.pan.next();
            t.audible.next();
            t.swap.next();
        }
        t.cursor_at = i64::MIN;
        return;
    }
    let tl = &mut tl[..n];
    let tr = &mut tr[..n];
    tl.fill(0.0);
    tr.fill(0.0);
    let silent = t.audible.settled() && t.audible.cur == 0.0;
    let edges = Edges {
        cut_in: ctx.cut_in,
        loop_end: ctx.loop_end,
        tail_end: None,
        silence_from: t.suppress,
    };
    let swap_at = if t.pending { (t.swap.left as usize).min(n) } else { n };
    let swap_now = t.pending && swap_at < n;
    if !silent {
        fill_main(ti, t, live.as_slice(), pool, ctx.p, swap_at, 0, &edges, tl, tr);
    }
    if swap_now {
        t.swap_lists();
        live.retain(|l| !(l.retire && l.track == ti));
        if !silent {
            let p = ctx.p + swap_at as i64;
            fill_main(ti, t, live.as_slice(), pool, p, n - swap_at, swap_at, &edges, tl, tr);
        }
    }
    if silent {
        t.cursor_at = i64::MIN;
    } else if let Some((tp, tn, te)) = ctx.tail {
        let old = Edges {
            cut_in: None,
            loop_end: None,
            tail_end: Some(te),
            silence_from: t.suppress,
        };
        let from = t.segs.partition_point(|s| s.end() <= tp);
        fill(
            ti,
            &t.segs,
            &t.joins,
            from,
            live.as_slice(),
            pool,
            tp,
            tn.min(n),
            0,
            &old,
            tl,
            tr,
        );
    }

    let mut peak = t.peak;
    for i in 0..n {
        if swap_now && i == swap_at {
            t.swap.set(1.0, ctx.ramp);
        }
        let g = t.gain.next() * t.audible.next() * t.swap.next() * bus[i];
        let pan = t.pan.next();
        // Balance pan law: the far side falls linearly to zero, the near side stays at unity,
        // so the centre is unity on both sides and a 0 dB take at centre plays back bit-exact.
        let l = tl[i] * (g * (1.0 - pan).min(1.0));
        let r = tr[i] * (g * (1.0 + pan).min(1.0));
        out_l[i] += l;
        out_r[i] += r;
        peak = peak.max(l.abs()).max(r.abs());
    }
    t.peak = peak;
}

#[allow(clippy::too_many_arguments)]
fn fill_main(
    ti: usize,
    t: &mut Track,
    live: &[Live],
    pool: &Pool,
    p: i64,
    n: usize,
    off: usize,
    edges: &Edges,
    tl: &mut [f32],
    tr: &mut [f32],
) {
    if n == 0 {
        return;
    }
    let from = if t.cursor_at == p {
        t.cursor
    } else {
        t.segs.partition_point(|s| s.end() <= p)
    };
    fill(ti, &t.segs, &t.joins, from, live, pool, p, n, off, edges, tl, tr);
    let end = p + n as i64;
    let mut c = from;
    while t.segs.get(c).is_some_and(|s| s.end() <= end) {
        c += 1;
    }
    t.cursor = c;
    t.cursor_at = end;
}

#[allow(clippy::too_many_arguments)]
fn fill(
    ti: usize,
    segs: &[Segment],
    joins: &[u8],
    from: usize,
    live: &[Live],
    pool: &Pool,
    p: i64,
    n: usize,
    off: usize,
    edges: &Edges,
    tl: &mut [f32],
    tr: &mut [f32],
) {
    let end = p + n as i64;
    for (i, s) in segs.iter().enumerate().skip(from) {
        if s.start >= end {
            break;
        }
        let join = joins.get(i).copied().unwrap_or(0);
        add_segment(pool, s, join, p, n, off, edges, true, tl, tr);
    }
    for l in live.iter().filter(|l| l.track == ti) {
        add_segment(pool, &l.seg, 0, p, n, off, edges, false, tl, tr);
    }
}

#[allow(clippy::too_many_arguments)]
fn add_segment(
    pool: &Pool,
    s: &Segment,
    join: u8,
    p: i64,
    n: usize,
    off: usize,
    e: &Edges,
    playlist: bool,
    tl: &mut [f32],
    tr: &mut [f32],
) {
    let src = match pool.source(s.source) {
        Some(x) => x,
        None => return,
    };
    let a = s.start.max(p);
    let mut b = s.end().min(p + n as i64);
    let silence = if playlist { e.silence_from } else { None };
    if let Some(m) = silence {
        if s.start >= m {
            return;
        }
        b = b.min(m + EDGE_FADE);
    }
    if let Some(te) = e.tail_end {
        b = b.min(te);
    }
    if a >= b {
        return;
    }
    let joined_prev = join & JOIN_PREV != 0;
    let joined_next = join & JOIN_NEXT != 0;
    // A joint with a contiguous neighbour is not an edge: no fade, so a split stays bit-exact.
    let fin = if joined_prev { 0 } else { s.fade_in as i64 };
    let fout = if joined_next { 0 } else { s.fade_out as i64 };
    let cut_in = e
        .cut_in
        .filter(|&c| c < s.end() && (s.start < c || (s.start == c && joined_prev)));
    let cut_out = e
        .loop_end
        .filter(|&c| s.start < c && (c < s.end() || (c == s.end() && joined_next)));
    for f in a..b {
        let k = f - s.start;
        let mut g = s.gain;
        if k < fin {
            g *= fade_gain(k, fin);
        }
        let back = s.len - 1 - k;
        if back < fout {
            g *= fade_gain(back, fout);
        }
        if let Some(c) = cut_in.filter(|&c| f >= c) {
            g *= fade_gain(f - c, EDGE_FADE);
        }
        if let Some(c) = cut_out.filter(|&c| f < c) {
            g *= fade_gain(c - 1 - f, EDGE_FADE);
        }
        if let Some(t) = e.tail_end {
            g *= fade_gain(t - 1 - f, EDGE_FADE);
        }
        if let Some(m) = silence.filter(|&m| f >= m) {
            g *= fade_gain(m + EDGE_FADE - 1 - f, EDGE_FADE);
        }
        let (l, r) = pool.frame_of(src, s.source_frame(k));
        let i = off + (f - p) as usize;
        if let Some(x) = tl.get_mut(i) {
            *x += l * g;
        }
        if let Some(x) = tr.get_mut(i) {
            *x += r * g;
        }
    }
}

fn contiguous(a: &Segment, b: &Segment) -> bool {
    let rev = a.flags & SEG_REVERSE;
    let follows = if rev != 0 {
        b.src_off + b.len == a.src_off
    } else {
        a.src_off + a.len == b.src_off
    };
    a.end() == b.start && a.source == b.source && a.gain == b.gain && rev == b.flags & SEG_REVERSE && follows
}

fn mark_joins(segs: &[Segment], joins: &mut Vec<u8>) {
    joins.clear();
    for i in 0..segs.len() {
        let mut j = 0;
        if i > 0 && contiguous(&segs[i - 1], &segs[i]) {
            j |= JOIN_PREV;
        }
        if i + 1 < segs.len() && contiguous(&segs[i], &segs[i + 1]) {
            j |= JOIN_NEXT;
        }
        if joins.len() < joins.capacity() {
            joins.push(j);
        }
    }
}

fn valid_playlist(bytes: &[u8]) -> bool {
    if bytes.len() % SEG_BYTES != 0 || bytes.len() / SEG_BYTES > MAX_CLIPS {
        return false;
    }
    let mut prev_end = 0i64;
    for c in bytes.chunks_exact(SEG_BYTES) {
        let s = Segment::read(c);
        let fits = s.len > 0
            && s.start >= prev_end
            && s.src_off >= 0
            && s.len <= i64::MAX - s.start
            && s.len <= i64::MAX - s.src_off;
        if !fits || !s.gain.is_finite() || s.gain < 0.0 {
            return false;
        }
        prev_end = s.end();
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pool::{BlockState, TakeWriter, SLAB_BLOCKS};
    use crate::BLOCK_FRAMES;

    fn pool_with(blocks: usize) -> Pool {
        let mut p = Pool::new(blocks);
        for _ in 0..blocks.div_ceil(SLAB_BLOCKS) {
            p.reserve(blocks);
        }
        p
    }

    fn wave(n: usize, period: f64, amp: f32, phase: f64) -> Vec<f32> {
        (0..n)
            .map(|i| amp * (std::f64::consts::TAU * (i as f64 / period + phase)).sin() as f32)
            .collect()
    }

    fn load(pool: &mut Pool, id: u32, l: &[f32], r: Option<&[f32]>) {
        let blocks = l.len().div_ceil(BLOCK_FRAMES);
        let (channels, mask) = if r.is_some() { (2, 3) } else { (1, 1) };
        assert!(pool.source_new(id, channels, blocks));
        for b in 0..blocks {
            let a = b * BLOCK_FRAMES;
            let e = (a + BLOCK_FRAMES).min(l.len());
            let mut planar = l[a..e].to_vec();
            if let Some(r) = r {
                planar.extend_from_slice(&r[a..e]);
            }
            assert!(pool.block_load(id, b, mask, e - a, &planar));
        }
    }

    fn seg(start: i64, len: i64, src_off: i64, source: u32, gain: f32) -> Segment {
        Segment {
            start,
            len,
            src_off,
            source,
            gain,
            fade_in: 0,
            fade_out: 0,
            flags: 0,
        }
    }

    fn bytes(segs: &[Segment]) -> Vec<u8> {
        let mut b = vec![0u8; segs.len() * SEG_BYTES];
        for (s, out) in segs.iter().zip(b.chunks_exact_mut(SEG_BYTES)) {
            s.write(out);
        }
        b
    }

    fn play(m: &mut Mixer, pool: &Pool, from: i64, frames: usize, block: usize) -> (Vec<f32>, Vec<f32>) {
        let mut l = vec![0.0; frames];
        let mut r = vec![0.0; frames];
        let mut done = 0;
        while done < frames {
            let n = block.min(frames - done);
            m.render(
                pool,
                from + done as i64,
                n,
                &mut l[done..done + n],
                &mut r[done..done + n],
            );
            done += n;
        }
        (l, r)
    }

    fn play_list(pool: &Pool, segs: &[Segment], frames: usize, block: usize) -> (Vec<f32>, Vec<f32>) {
        let mut m = Mixer::new(48_000.0);
        assert!(m.set_playlist(0, &bytes(segs)));
        m.start(0);
        play(&mut m, pool, 0, frames, block)
    }

    fn loop_play(m: &mut Mixer, pool: &Pool, start: i64, end: i64, frames: usize, block: usize) -> Vec<f32> {
        let mut l = vec![0.0; frames];
        let mut r = vec![0.0; frames];
        m.set_loop(start, end);
        m.start(start);
        let mut pos = start;
        let mut done = 0;
        while done < frames {
            let n = block.min(frames - done).min((end - pos) as usize);
            m.render(pool, pos, n, &mut l[done..done + n], &mut r[done..done + n]);
            done += n;
            pos += n as i64;
            if pos == end {
                pos = start;
            }
        }
        assert_eq!(l, r);
        l
    }

    fn same_bits(a: &[f32], b: &[f32]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits())
    }

    fn max_step(prev: f32, x: &[f32]) -> f32 {
        let mut last = prev;
        let mut worst = 0.0f32;
        for v in x {
            worst = worst.max((v - last).abs());
            last = *v;
        }
        worst
    }

    fn max_second_diff(x: &[f32]) -> f32 {
        x.windows(3)
            .map(|w| (w[2] - 2.0 * w[1] + w[0]).abs())
            .fold(0.0, f32::max)
    }

    #[test]
    fn a_take_plays_back_bit_exact_at_any_block_size() {
        let n = 40_000;
        let l = wave(n, 441.3, 0.7, 0.0);
        let r: Vec<f32> = (0..n).map(|i| (i % 1_000) as f32 / 1_000.0 - 0.45).collect();
        for &block in &[128usize, 441, 2_048, 1] {
            let mut pool = pool_with(16);
            assert!(pool.source_new(1, 2, 4));
            let mut w = TakeWriter::new(1);
            for (a, b) in l.chunks(block).zip(r.chunks(block)) {
                w.write_planar(&mut pool, a, b);
            }
            assert_eq!(w.finish(&mut pool), Some(2));
            let mut m = Mixer::new(48_000.0);
            assert!(m.set_playlist(0, &bytes(&[seg(1_000, n as i64, 0, 1, 1.0)])));
            m.start(1_000);
            let (out_l, out_r) = play(&mut m, &pool, 1_000, n, block);
            assert!(out_l == l, "left differs at block size {block}");
            assert!(out_r == r, "right differs at block size {block}");
        }
    }

    #[test]
    fn identical_channels_play_back_identically() {
        let n = 40_000;
        let x = wave(n, 333.0, 0.7, 0.1);
        let mut pool = pool_with(16);
        assert!(pool.source_new(1, 2, 4));
        let mut w = TakeWriter::new(1);
        for c in x.chunks(128) {
            w.write_planar(&mut pool, c, c);
        }
        w.finish(&mut pool);
        let src = pool.source(1).unwrap();
        assert!((0..3).all(|b| src.block_state(b) == BlockState::Mono));
        let (l, r) = play_list(&pool, &[seg(0, n as i64, 0, 1, 1.0)], n, 128);
        assert!(l == x);
        assert!(r == x);
    }

    #[test]
    fn a_mono_source_plays_on_both_sides_and_pans_with_unity_at_centre() {
        let x = wave(5_000, 100.0, 0.5, 0.0);
        let half: Vec<f32> = x.iter().map(|v| v * 0.5).collect();
        let mut pool = pool_with(16);
        load(&mut pool, 1, &x, None);
        let panned = |pan: f32| {
            let mut m = Mixer::new(48_000.0);
            assert!(m.set_playlist(0, &bytes(&[seg(0, 5_000, 0, 1, 1.0)])));
            assert!(m.set_pan(0, pan));
            m.start(0);
            play(&mut m, &pool, 0, 5_000, 128)
        };
        let (l, r) = panned(0.0);
        assert!(l == x && r == x);
        let (l, r) = panned(-1.0);
        assert!(l == x && r.iter().all(|v| *v == 0.0));
        let (l, r) = panned(0.5);
        assert!(l == half && r == x);
    }

    #[test]
    fn a_split_joint_is_bit_identical_to_the_unsplit_clip() {
        let n = 40_000;
        let mut pool = pool_with(16);
        let r = wave(n, 170.0, 0.4, 0.3);
        load(&mut pool, 1, &wave(n, 300.0, 0.6, 0.0), Some(&r[..]));
        for &flags in &[0, SEG_REVERSE] {
            let whole = Segment {
                start: 5_000,
                len: 30_000,
                src_off: 2_000,
                source: 1,
                gain: 0.6,
                fade_in: 64,
                fade_out: 64,
                flags,
            };
            let t = 13_000;
            let (a_off, b_off) = if flags & SEG_REVERSE != 0 {
                (whole.src_off + whole.len - t, whole.src_off)
            } else {
                (whole.src_off, whole.src_off + t)
            };
            // both pieces keep 64-frame fades at the joint; the mixer must not apply them there
            let a = Segment {
                len: t,
                src_off: a_off,
                ..whole
            };
            let b = Segment {
                start: whole.start + t,
                len: whole.len - t,
                src_off: b_off,
                ..whole
            };
            let (wl, wr) = play_list(&pool, &[whole], n, 441);
            let (sl, sr) = play_list(&pool, &[a, b], n, 441);
            assert!(same_bits(&wl, &sl), "left, flags {flags}");
            assert!(same_bits(&wr, &sr), "right, flags {flags}");
            assert!(wl[18_000] != 0.0);
        }
    }

    #[test]
    fn a_clip_filling_the_loop_wraps_without_a_seam() {
        for &(rate, len, periods) in &[(48_000.0, 9_600i64, 8.0), (44_100.0, 11_025i64, 5.0)] {
            let n = len as usize;
            let sig = wave(n + 2, len as f64 / periods, 0.5, 0.0);
            let mut pool = pool_with(16);
            load(&mut pool, 1, &sig[..n], None);
            let mut m = Mixer::new(rate);
            let start = 4_800;
            assert!(m.set_playlist(0, &bytes(&[seg(start, len, 0, 1, 1.0)])));
            let out = loop_play(&mut m, &pool, start, start + len, n * 100 + 50, 128);
            for (i, v) in out.iter().enumerate() {
                assert_eq!(*v, sig[i % n], "frame {i} at {rate}");
            }
            assert!(max_second_diff(&out) <= max_second_diff(&sig) + 1e-6);
        }
    }

    #[test]
    fn clips_cut_by_the_loop_bounds_fade_at_the_wrap() {
        let d = 0.5f32;
        let mut pool = pool_with(16);
        load(&mut pool, 1, &vec![d; 40_000], None);
        let mut m = Mixer::new(48_000.0);
        assert!(m.set_playlist(0, &bytes(&[seg(0, 40_000, 0, 1, 1.0)])));
        let out = loop_play(&mut m, &pool, 10_000, 20_000, 30_000, 128);
        let edge = d * fade_gain(0, EDGE_FADE) + 1e-7;
        for pass in 0..3 {
            let a = pass * 10_000;
            assert!(out[a] <= edge, "pass {pass} starts at {}", out[a]);
            assert!(out[a + 9_999] <= edge, "pass {pass} ends at {}", out[a + 9_999]);
            assert_eq!(out[a + 5_000], d);
        }
        let bound = d * std::f32::consts::PI / (2.0 * EDGE_FADE as f32) + 1e-6;
        assert!(max_step(0.0, &out) <= bound);
    }

    fn run(m: &mut Mixer, pool: &Pool, pos: &mut i64, frames: usize, last: &mut f32) -> f32 {
        let mut l = vec![0.0; frames];
        let mut r = vec![0.0; frames];
        let mut done = 0;
        while done < frames {
            let n = (frames - done).min(128);
            m.render(pool, *pos, n, &mut l[done..done + n], &mut r[done..done + n]);
            done += n;
            *pos += n as i64;
        }
        assert_eq!(l, r);
        let step = max_step(*last, &l);
        *last = l[frames - 1];
        step
    }

    #[test]
    fn start_seek_mute_solo_swap_and_stop_never_step_beyond_their_ramps() {
        let (d, d2) = (0.5f32, 0.3f32);
        let mut pool = pool_with(16);
        load(&mut pool, 1, &vec![d; 60_000], None);
        load(&mut pool, 2, &vec![d2; 60_000], None);
        let mut m = Mixer::new(48_000.0);
        let ramp = m.ramp_frames() as f32;
        assert_eq!(ramp, 240.0);
        assert!(m.set_playlist(0, &bytes(&[seg(0, 60_000, 0, 1, 1.0)])));
        let fade = d * std::f32::consts::PI / (2.0 * EDGE_FADE as f32) + 1e-6;
        let lin = d / ramp + 1e-6;
        let mut last = 0.0;
        let mut pos = 10_000;

        m.start(pos);
        assert!(run(&mut m, &pool, &mut pos, 2_000, &mut last) <= fade, "start");
        assert_eq!(last, d);

        pos = 30_000;
        assert!(run(&mut m, &pool, &mut pos, 1_000, &mut last) <= lin, "seek");
        assert_eq!(last, d);

        m.set_mute(0, true);
        assert!(run(&mut m, &pool, &mut pos, 1_000, &mut last) <= lin, "mute");
        assert_eq!(last, 0.0);
        m.set_mute(0, false);
        assert!(run(&mut m, &pool, &mut pos, 1_000, &mut last) <= lin, "unmute");
        assert_eq!(last, d);

        m.set_solo(1, true);
        assert!(run(&mut m, &pool, &mut pos, 1_000, &mut last) <= lin, "solo elsewhere");
        assert_eq!(last, 0.0);
        m.set_solo(1, false);
        assert!(run(&mut m, &pool, &mut pos, 1_000, &mut last) <= lin, "unsolo");
        assert_eq!(last, d);

        assert!(m.set_playlist(0, &bytes(&[seg(0, 60_000, 0, 2, 1.0)])));
        assert!(m.swap_pending(0));
        assert!(run(&mut m, &pool, &mut pos, 1_000, &mut last) <= lin, "swap");
        assert_eq!(last, d2);
        assert!(!m.swap_pending(0));

        m.stop();
        let stop = d2 / STOP_RAMP as f32 + 1e-6;
        assert!(run(&mut m, &pool, &mut pos, 1_000, &mut last) <= stop, "stop");
        assert_eq!(last, 0.0);
        assert!(!m.running());
    }

    #[test]
    fn a_rejected_playlist_keeps_the_old_one() {
        let mut m = Mixer::new(48_000.0);
        let good = [seg(0, 100, 0, 1, 1.0), seg(100, 50, 0, 1, 1.0)];
        assert!(m.set_playlist(0, &bytes(&good)));
        let too_many: Vec<Segment> = (0..=MAX_CLIPS as i64).map(|i| seg(i * 10, 10, 0, 1, 1.0)).collect();
        let bad: Vec<Vec<u8>> = vec![
            bytes(&[seg(0, 100, 0, 1, 1.0), seg(50, 100, 0, 1, 1.0)]),
            bytes(&[seg(200, 10, 0, 1, 1.0), seg(0, 10, 0, 1, 1.0)]),
            bytes(&[seg(0, 0, 0, 1, 1.0)]),
            bytes(&[seg(-5, 10, 0, 1, 1.0)]),
            bytes(&[seg(0, 10, -1, 1, 1.0)]),
            bytes(&[seg(0, 10, 0, 1, f32::NAN)]),
            bytes(&[seg(0, 10, 0, 1, -1.0)]),
            bytes(&[seg(i64::MAX - 5, 10, 0, 1, 1.0)]),
            {
                let mut b = bytes(&good);
                b.pop();
                b
            },
            bytes(&too_many),
        ];
        for b in &bad {
            assert!(!m.set_playlist(0, b));
            assert_eq!(m.playlist(0), &good[..]);
        }
        assert!(!m.set_playlist(MAX_TRACKS, &bytes(&good)));

        let full = &too_many[..MAX_CLIPS];
        assert!(m.set_playlist(0, &bytes(full)));
        assert_eq!(m.playlist(0).len(), MAX_CLIPS);
        assert!(m.set_playlist(0, &[]));
        assert!(m.playlist(0).is_empty());
    }

    #[test]
    fn a_live_clip_sounds_like_the_same_clip_placed_in_the_playlist() {
        let n = 30_000;
        let mut pool = pool_with(16);
        let r = wave(n, 150.0, 0.5, 0.0);
        load(&mut pool, 1, &wave(n, 200.0, 0.5, 0.0), Some(&r[..]));
        let clip = seg(1_000, 20_000, 5_000, 1, 1.0);

        let mut a = Mixer::new(48_000.0);
        assert!(a.live_add(0, clip));
        a.start(0);
        let (al, ar) = play(&mut a, &pool, 0, n, 128);
        let (bl, br) = play_list(&pool, &[clip], n, 128);
        assert!(same_bits(&al, &bl) && same_bits(&ar, &br));

        // placing the pass and clearing the table together: the live entry leaves with the old list
        let mut c = Mixer::new(48_000.0);
        assert!(c.live_add(0, clip));
        c.start(0);
        play(&mut c, &pool, 0, 2_000, 128);
        assert!(c.set_playlist(0, &bytes(&[clip])));
        c.live_clear();
        assert_eq!(c.live_count(), 1);
        play(&mut c, &pool, 2_000, 1_000, 128);
        assert_eq!(c.live_count(), 0);
        assert!(!c.swap_pending(0));
    }
}
