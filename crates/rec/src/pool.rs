use crate::{BLOCK_FRAMES, MAX_SECONDS, SUM_L0, SUM_L1, SUM_PER_BLOCK};
use std::collections::HashMap;

pub const SLAB_BLOCKS: usize = 16;
pub const NO_SLOT: u32 = u32::MAX;
pub const SUM_LEN: usize = SUM_PER_BLOCK * 3;
pub const SUM_L1_AT: usize = BLOCK_FRAMES / SUM_L0;
pub const SUM_L2_AT: usize = SUM_L1_AT + BLOCK_FRAMES / SUM_L1;
pub const MAX_SOURCE_BLOCKS: usize = (MAX_SECONDS as usize * 192_000).div_ceil(BLOCK_FRAMES);

pub const STAT_TOTAL: u32 = 0;
pub const STAT_FREE: u32 = 1;
pub const STAT_CAP: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockState {
    Empty,
    Present,
    Mono,
    Freed,
}

#[derive(Clone, Copy, Debug)]
struct Block {
    state: BlockState,
    slots: [u32; 2],
    frames: u32,
}

const EMPTY_BLOCK: Block = Block {
    state: BlockState::Empty,
    slots: [NO_SLOT; 2],
    frames: 0,
};

impl Block {
    fn readable(&self) -> bool {
        matches!(self.state, BlockState::Present | BlockState::Mono)
    }
}

#[derive(Debug)]
pub struct Source {
    channels: u32,
    frames: i64,
    blocks: Vec<Block>,
    sums: Vec<i16>,
}

impl Source {
    pub fn channels(&self) -> u32 {
        self.channels
    }

    pub fn frames(&self) -> i64 {
        self.frames
    }

    pub fn block_count(&self) -> usize {
        self.blocks.len()
    }

    pub fn block_state(&self, index: usize) -> BlockState {
        self.blocks.get(index).map_or(BlockState::Empty, |b| b.state)
    }

    pub fn block_frames(&self, index: usize) -> usize {
        self.blocks.get(index).map_or(0, |b| b.frames as usize)
    }

    pub fn summary(&self, index: usize) -> Option<&[i16]> {
        if index >= self.blocks.len() {
            return None;
        }
        self.sums.get(index * SUM_LEN..(index + 1) * SUM_LEN)
    }

    fn summary_mut(&mut self, index: usize) -> Option<&mut [i16]> {
        if index >= self.blocks.len() {
            return None;
        }
        self.sums.get_mut(index * SUM_LEN..(index + 1) * SUM_LEN)
    }
}

#[derive(Clone, Copy, Debug)]
struct SumAcc {
    min: f32,
    max: f32,
    sq: f64,
    n: u32,
}

impl SumAcc {
    const EMPTY: SumAcc = SumAcc {
        min: f32::INFINITY,
        max: f32::NEG_INFINITY,
        sq: 0.0,
        n: 0,
    };

    fn push(&mut self, x: f32) {
        self.min = self.min.min(x);
        self.max = self.max.max(x);
        self.sq += x as f64 * x as f64;
        self.n += 1;
    }

    fn fold(&mut self, o: &SumAcc) {
        self.min = self.min.min(o.min);
        self.max = self.max.max(o.max);
        self.sq += o.sq;
        self.n += o.n;
    }

    fn emit(&self, out: &mut [i16], entry: usize) {
        let v = if self.n == 0 {
            [0, 0, 0]
        } else {
            let rms = (self.sq / self.n as f64).sqrt() as f32;
            [quantise(self.min), quantise(self.max), quantise(rms)]
        };
        if let Some(o) = out.get_mut(entry * 3..entry * 3 + 3) {
            o.copy_from_slice(&v);
        }
    }
}

fn quantise(x: f32) -> i16 {
    (x * 32_767.0).round().clamp(-32_768.0, 32_767.0) as i16
}

// Folds a block into its summary one frame at a time, so recording and loading give equal results.
#[derive(Clone, Copy, Debug)]
struct SumState {
    acc: [SumAcc; 3],
}

impl SumState {
    fn new() -> SumState {
        SumState {
            acc: [SumAcc::EMPTY; 3],
        }
    }

    fn frame(&mut self, out: &mut [i16], fib: usize, x: f32, y: Option<f32>) {
        self.acc[0].push(x);
        if let Some(y) = y {
            self.acc[0].push(y);
        }
        let done = fib + 1;
        if done % SUM_L0 == 0 {
            let a = self.acc[0];
            a.emit(out, done / SUM_L0 - 1);
            self.acc[1].fold(&a);
            self.acc[0] = SumAcc::EMPTY;
        }
        if done % SUM_L1 == 0 {
            let a = self.acc[1];
            a.emit(out, SUM_L1_AT + done / SUM_L1 - 1);
            self.acc[2].fold(&a);
            self.acc[1] = SumAcc::EMPTY;
        }
        if done == BLOCK_FRAMES {
            self.acc[2].emit(out, SUM_L2_AT);
            self.acc[2] = SumAcc::EMPTY;
        }
    }

    fn flush(&mut self, out: &mut [i16], frames: usize) {
        if self.acc[0].n > 0 {
            let a = self.acc[0];
            a.emit(out, frames / SUM_L0);
            self.acc[1].fold(&a);
        }
        if self.acc[1].n > 0 {
            let a = self.acc[1];
            a.emit(out, SUM_L1_AT + frames / SUM_L1);
            self.acc[2].fold(&a);
        }
        if self.acc[2].n > 0 {
            self.acc[2].emit(out, SUM_L2_AT);
        }
        *self = SumState::new();
    }
}

fn slot_ref(slabs: &[Vec<f32>], slot: u32) -> Option<&[f32]> {
    let s = slot as usize;
    let off = (s % SLAB_BLOCKS) * BLOCK_FRAMES;
    slabs.get(s / SLAB_BLOCKS)?.get(off..off + BLOCK_FRAMES)
}

fn slot_mut(slabs: &mut [Vec<f32>], slot: u32) -> Option<&mut [f32]> {
    let s = slot as usize;
    let off = (s % SLAB_BLOCKS) * BLOCK_FRAMES;
    slabs.get_mut(s / SLAB_BLOCKS)?.get_mut(off..off + BLOCK_FRAMES)
}

fn bits_equal(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits())
}

fn give_back(free: &mut Vec<u32>, slot: u32) {
    if slot != NO_SLOT && free.len() < free.capacity() {
        free.push(slot);
    }
}

fn release(free: &mut Vec<u32>, b: Block) {
    give_back(free, b.slots[0]);
    give_back(free, b.slots[1]);
}

fn collapse(slabs: &[Vec<f32>], free: &mut Vec<u32>, b: &mut Block) {
    if b.slots[1] == NO_SLOT {
        return;
    }
    let same = match (slot_ref(slabs, b.slots[0]), slot_ref(slabs, b.slots[1])) {
        (Some(x), Some(y)) => bits_equal(x, y),
        _ => false,
    };
    if same {
        give_back(free, b.slots[1]);
        b.slots[1] = NO_SLOT;
        b.state = BlockState::Mono;
    }
}

pub struct Pool {
    slabs: Vec<Vec<f32>>,
    free: Vec<u32>,
    total: usize,
    cap: usize,
    sources: HashMap<u32, Source>,
}

impl Pool {
    pub fn new(cap_blocks: usize) -> Pool {
        Pool {
            slabs: Vec::with_capacity(cap_blocks.div_ceil(SLAB_BLOCKS)),
            free: Vec::with_capacity(cap_blocks),
            total: 0,
            cap: cap_blocks,
            sources: HashMap::new(),
        }
    }

    // At most one slab per call: growth runs in a message handler on the audio thread.
    pub fn reserve(&mut self, blocks: usize) -> usize {
        if self.free.len() < blocks && self.total < self.cap {
            let n = SLAB_BLOCKS.min(self.cap - self.total);
            let mut slab: Vec<f32> = Vec::new();
            if slab.try_reserve_exact(n * BLOCK_FRAMES).is_ok() {
                slab.resize(n * BLOCK_FRAMES, 0.0);
                self.slabs.push(slab);
                for k in (0..n).rev() {
                    self.free.push((self.total + k) as u32);
                }
                self.total += n;
            } else {
                self.cap = self.total;
            }
        }
        self.free.len()
    }

    pub fn stat(&self, which: u32) -> u32 {
        let v = match which {
            STAT_TOTAL => self.total,
            STAT_FREE => self.free.len(),
            STAT_CAP => self.cap,
            _ => 0,
        };
        v as u32
    }

    pub fn alloc_block(&mut self) -> Option<u32> {
        self.free.pop()
    }

    pub fn free_block(&mut self, slot: u32) {
        if (slot as usize) < self.total {
            give_back(&mut self.free, slot);
        }
    }

    pub fn source_new(&mut self, id: u32, channels: u32, blocks: usize) -> bool {
        if !(channels == 1 || channels == 2)
            || blocks == 0
            || blocks > MAX_SOURCE_BLOCKS
            || self.sources.contains_key(&id)
        {
            return false;
        }
        let src = Source {
            channels,
            frames: 0,
            blocks: vec![EMPTY_BLOCK; blocks],
            sums: vec![0; blocks * SUM_LEN],
        };
        self.sources.insert(id, src);
        true
    }

    pub fn source(&self, id: u32) -> Option<&Source> {
        self.sources.get(&id)
    }

    pub fn source_free(&mut self, id: u32) -> bool {
        match self.sources.remove(&id) {
            Some(src) => {
                for b in &src.blocks {
                    release(&mut self.free, *b);
                }
                true
            }
            None => false,
        }
    }

    // A take's table is sized for the whole timeline; once it ends the unused tail can go.
    pub fn source_trim(&mut self, id: u32) -> bool {
        let src = match self.sources.get_mut(&id) {
            Some(s) => s,
            None => return false,
        };
        let used = (src.frames.max(0) as usize).div_ceil(BLOCK_FRAMES);
        let last = src
            .blocks
            .iter()
            .rposition(|b| b.state != BlockState::Empty)
            .map_or(0, |i| i + 1);
        let keep = used.max(last).max(1).min(src.blocks.len());
        src.blocks.truncate(keep);
        src.blocks.shrink_to_fit();
        src.sums.truncate(keep * SUM_LEN);
        src.sums.shrink_to_fit();
        true
    }

    // Blocks from..to, end exclusive. Summaries stay so a hole can still be drawn.
    pub fn blocks_free(&mut self, id: u32, from: usize, to: usize) -> usize {
        let Pool { free, sources, .. } = self;
        let src = match sources.get_mut(&id) {
            Some(s) => s,
            None => return 0,
        };
        let to = to.min(src.blocks.len());
        let mut n = 0;
        for i in from..to {
            let b = src.blocks[i];
            if b.readable() {
                release(free, b);
                src.blocks[i] = Block {
                    state: BlockState::Freed,
                    slots: [NO_SLOT; 2],
                    frames: b.frames,
                };
                n += 1;
            }
        }
        n
    }

    // planar is channel 0 then channel 1, `frames` each; ch_mask 1 = one channel given, 3 = two.
    pub fn block_load(&mut self, id: u32, index: usize, ch_mask: u32, frames: usize, planar: &[f32]) -> bool {
        let Pool {
            slabs, free, sources, ..
        } = self;
        let src = match sources.get_mut(&id) {
            Some(s) => s,
            None => return false,
        };
        if index >= src.blocks.len() || frames == 0 || frames > BLOCK_FRAMES {
            return false;
        }
        let two = match (src.channels, ch_mask) {
            (1, 1) | (2, 1) => false,
            (2, 3) => true,
            _ => return false,
        };
        let given = if two { 2 * frames } else { frames };
        if planar.len() < given {
            return false;
        }
        let left = &planar[..frames];
        let right = if two { &planar[frames..given] } else { left };
        let one_slot = !two || bits_equal(left, right);

        release(free, src.blocks[index]);
        src.blocks[index] = EMPTY_BLOCK;
        let need = if one_slot { 1 } else { 2 };
        if free.len() < need {
            return false;
        }
        let a = free.pop().unwrap_or(NO_SLOT);
        let b = if one_slot {
            NO_SLOT
        } else {
            free.pop().unwrap_or(NO_SLOT)
        };
        if let Some(d) = slot_mut(slabs, a) {
            d[..frames].copy_from_slice(left);
            d[frames..].fill(0.0);
        }
        if let Some(d) = slot_mut(slabs, b) {
            d[..frames].copy_from_slice(right);
            d[frames..].fill(0.0);
        }
        let state = if src.channels == 2 && one_slot {
            BlockState::Mono
        } else {
            BlockState::Present
        };
        src.blocks[index] = Block {
            state,
            slots: [a, b],
            frames: frames as u32,
        };
        src.frames = src.frames.max((index * BLOCK_FRAMES + frames) as i64);

        let stereo = src.channels == 2;
        if let Some(out) = src.summary_mut(index) {
            out.fill(0);
            let mut st = SumState::new();
            for i in 0..frames {
                st.frame(out, i, left[i], if stereo { Some(right[i]) } else { None });
            }
            st.flush(out, frames);
        }
        true
    }

    // Copies the stored channels planar into out; returns (frames, ch_mask) as block_load takes them.
    pub fn block_read(&self, id: u32, index: usize, out: &mut [f32]) -> Option<(usize, u32)> {
        let src = self.sources.get(&id)?;
        let b = *src.blocks.get(index)?;
        if !b.readable() {
            return None;
        }
        let n = b.frames as usize;
        let two = b.slots[1] != NO_SLOT;
        let size = if two { 2 * n } else { n };
        if out.len() < size {
            return None;
        }
        out[..n].copy_from_slice(&slot_ref(&self.slabs, b.slots[0])?[..n]);
        if two {
            out[n..size].copy_from_slice(&slot_ref(&self.slabs, b.slots[1])?[..n]);
        }
        Some((n, if two { 3 } else { 1 }))
    }

    pub fn block_slice(&self, id: u32, index: usize, ch: usize) -> Option<&[f32]> {
        let b = *self.sources.get(&id)?.blocks.get(index)?;
        if !b.readable() || ch > 1 {
            return None;
        }
        let slot = if ch == 1 && b.slots[1] != NO_SLOT {
            b.slots[1]
        } else {
            b.slots[0]
        };
        slot_ref(&self.slabs, slot)
    }

    pub fn summary(&self, id: u32, index: usize) -> Option<&[i16]> {
        self.sources.get(&id)?.summary(index)
    }

    #[inline]
    pub fn frame_of(&self, src: &Source, frame: i64) -> (f32, f32) {
        if frame < 0 {
            return (0.0, 0.0);
        }
        let bf = BLOCK_FRAMES as i64;
        let b = match src.blocks.get((frame / bf) as usize) {
            Some(b) if b.readable() => *b,
            _ => return (0.0, 0.0),
        };
        let off = (frame % bf) as usize;
        let l = self.sample(b.slots[0], off);
        let r = if b.slots[1] == NO_SLOT {
            l
        } else {
            self.sample(b.slots[1], off)
        };
        (l, r)
    }

    pub fn read_frame(&self, id: u32, frame: i64, ch: usize) -> f32 {
        match self.sources.get(&id) {
            Some(src) => {
                let (l, r) = self.frame_of(src, frame);
                if ch == 0 {
                    l
                } else {
                    r
                }
            }
            None => 0.0,
        }
    }

    #[inline]
    fn sample(&self, slot: u32, off: usize) -> f32 {
        let s = slot as usize;
        self.slabs
            .get(s / SLAB_BLOCKS)
            .and_then(|v| v.get((s % SLAB_BLOCKS) * BLOCK_FRAMES + off))
            .copied()
            .unwrap_or(0.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TakeStop {
    Ended,
    PoolEmpty,
    TableFull,
    NoSource,
}

// Blocks done_from .. done_from + done_count were completed by the call.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WriteReport {
    pub written: usize,
    pub done_from: usize,
    pub done_count: usize,
    pub stop: Option<TakeStop>,
}

#[derive(Clone, Debug)]
pub struct TakeWriter {
    source: u32,
    frame: i64,
    sum: SumState,
    stop: Option<TakeStop>,
}

impl TakeWriter {
    pub fn new(source: u32) -> TakeWriter {
        TakeWriter {
            source,
            frame: 0,
            sum: SumState::new(),
            stop: None,
        }
    }

    pub fn source(&self) -> u32 {
        self.source
    }

    pub fn frames(&self) -> i64 {
        self.frame
    }

    pub fn stopped(&self) -> Option<TakeStop> {
        self.stop
    }

    pub fn write_planar(&mut self, pool: &mut Pool, l: &[f32], r: &[f32]) -> WriteReport {
        let n = l.len().min(r.len());
        self.write_with(pool, n, |i| (l[i], r[i]))
    }

    pub fn write_interleaved(&mut self, pool: &mut Pool, data: &[f32], channels: usize) -> WriteReport {
        if channels == 0 {
            return WriteReport {
                stop: self.stop,
                ..WriteReport::default()
            };
        }
        let n = data.len() / channels;
        self.write_with(pool, n, |i| {
            let x = data[i * channels];
            let y = if channels > 1 { data[i * channels + 1] } else { x };
            (x, y)
        })
    }

    fn write_with<F: Fn(usize) -> (f32, f32)>(&mut self, pool: &mut Pool, frames: usize, get: F) -> WriteReport {
        let mut rep = WriteReport::default();
        let Pool {
            slabs, free, sources, ..
        } = pool;
        let bf = BLOCK_FRAMES as i64;
        let mut i = 0;
        while i < frames && self.stop.is_none() {
            let src = match sources.get_mut(&self.source) {
                Some(s) => s,
                None => {
                    self.stop = Some(TakeStop::NoSource);
                    break;
                }
            };
            let stereo = src.channels == 2;
            let index = (self.frame / bf) as usize;
            let fib = (self.frame % bf) as usize;
            if index >= src.blocks.len() {
                self.stop = Some(TakeStop::TableFull);
                break;
            }
            if fib == 0 {
                release(free, src.blocks[index]);
                src.blocks[index] = EMPTY_BLOCK;
                let need = if stereo { 2 } else { 1 };
                if free.len() < need {
                    self.stop = Some(TakeStop::PoolEmpty);
                    break;
                }
                let a = free.pop().unwrap_or(NO_SLOT);
                let b = if stereo { free.pop().unwrap_or(NO_SLOT) } else { NO_SLOT };
                src.blocks[index] = Block {
                    state: BlockState::Present,
                    slots: [a, b],
                    frames: 0,
                };
                if let Some(s) = src.summary_mut(index) {
                    s.fill(0);
                }
                self.sum = SumState::new();
            }
            let n = (frames - i).min(BLOCK_FRAMES - fib);
            let blk = src.blocks[index];
            if let Some(d) = slot_mut(slabs, blk.slots[0]) {
                for j in 0..n {
                    d[fib + j] = get(i + j).0;
                }
            }
            if stereo {
                if let Some(d) = slot_mut(slabs, blk.slots[1]) {
                    for j in 0..n {
                        d[fib + j] = get(i + j).1;
                    }
                }
            }
            if let Some(out) = src.summary_mut(index) {
                for j in 0..n {
                    let (x, y) = get(i + j);
                    self.sum.frame(out, fib + j, x, if stereo { Some(y) } else { None });
                }
            }
            i += n;
            self.frame += n as i64;
            rep.written += n;
            let filled = fib + n;
            src.frames = self.frame;
            src.blocks[index].frames = filled as u32;
            if filled == BLOCK_FRAMES {
                collapse(slabs, free, &mut src.blocks[index]);
                if rep.done_count == 0 {
                    rep.done_from = index;
                }
                rep.done_count += 1;
            }
        }
        rep.stop = self.stop;
        rep
    }

    // Closes a partly written last block (zero tail, summary, mono check); returns its index.
    pub fn finish(&mut self, pool: &mut Pool) -> Option<usize> {
        let was = self.stop;
        self.stop = Some(was.unwrap_or(TakeStop::Ended));
        if was == Some(TakeStop::Ended) {
            return None;
        }
        let bf = BLOCK_FRAMES as i64;
        let fib = (self.frame % bf) as usize;
        if fib == 0 {
            return None;
        }
        let index = (self.frame / bf) as usize;
        let Pool {
            slabs, free, sources, ..
        } = pool;
        let src = sources.get_mut(&self.source)?;
        let blk = *src.blocks.get(index)?;
        for s in blk.slots {
            if let Some(d) = slot_mut(slabs, s) {
                d[fib..].fill(0.0);
            }
        }
        if let Some(out) = src.summary_mut(index) {
            self.sum.flush(out, fib);
        }
        collapse(slabs, free, &mut src.blocks[index]);
        Some(index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn record(
        p: &mut Pool,
        w: &mut TakeWriter,
        l: &[f32],
        r: &[f32],
        block: usize,
    ) -> (usize, Vec<usize>, Option<TakeStop>) {
        let mut written = 0;
        let mut done = Vec::new();
        let mut stop = None;
        for (a, b) in l.chunks(block).zip(r.chunks(block)) {
            let rep = w.write_planar(p, a, b);
            written += rep.written;
            for k in 0..rep.done_count {
                done.push(rep.done_from + k);
            }
            if rep.stop.is_some() {
                stop = rep.stop;
            }
        }
        (written, done, stop)
    }

    #[test]
    fn reserve_grows_one_slab_per_call_up_to_the_cap() {
        let mut p = Pool::new(40);
        assert_eq!(p.stat(STAT_TOTAL), 0);
        assert_eq!(p.reserve(100), 16);
        assert_eq!(p.reserve(100), 32);
        assert_eq!(p.reserve(100), 40);
        assert_eq!(p.reserve(100), 40);
        assert_eq!(p.stat(STAT_TOTAL), 40);
        assert_eq!(p.stat(STAT_CAP), 40);
        let a = p.alloc_block().unwrap();
        assert_eq!(p.stat(STAT_FREE), 39);
        p.free_block(a);
        assert_eq!(p.stat(STAT_FREE), 40);
    }

    #[test]
    fn an_exhausted_pool_stops_the_take_cleanly() {
        let n = 60_000;
        let l = wave(n, 100.0, 0.5, 0.0);
        let r = wave(n, 77.0, 0.5, 0.25);

        let mut p = pool_with(3);
        assert!(p.source_new(1, 2, 8));
        let mut w = TakeWriter::new(1);
        let (written, done, stop) = record(&mut p, &mut w, &l, &r, 128);
        assert_eq!(stop, Some(TakeStop::PoolEmpty));
        assert_eq!(written, BLOCK_FRAMES);
        assert_eq!(done, vec![0]);
        assert_eq!(w.finish(&mut p), None);
        assert_eq!(w.stopped(), Some(TakeStop::PoolEmpty));
        let src = p.source(1).unwrap();
        assert_eq!(src.frames(), BLOCK_FRAMES as i64);
        assert_eq!(src.block_state(0), BlockState::Present);
        assert_eq!(src.block_state(1), BlockState::Empty);
        assert_eq!(p.stat(STAT_FREE), 1);
        for i in 0..BLOCK_FRAMES {
            assert_eq!(p.read_frame(1, i as i64, 0), l[i]);
            assert_eq!(p.read_frame(1, i as i64, 1), r[i]);
        }
        assert_eq!(p.read_frame(1, BLOCK_FRAMES as i64, 0), 0.0);
        let rep = w.write_planar(&mut p, &l[..128], &r[..128]);
        assert_eq!(rep.written, 0);
        assert_eq!(rep.stop, Some(TakeStop::PoolEmpty));

        // identical channels fold to one slot per block, so the same pool holds two blocks
        let mut p = pool_with(3);
        assert!(p.source_new(1, 2, 8));
        let mut w = TakeWriter::new(1);
        let (written, done, stop) = record(&mut p, &mut w, &l, &l, 128);
        assert_eq!(stop, Some(TakeStop::PoolEmpty));
        assert_eq!(written, 2 * BLOCK_FRAMES);
        assert_eq!(done, vec![0, 1]);
        assert_eq!(p.stat(STAT_FREE), 1);

        // the end of the block table stops a take the same way
        let mut p = pool_with(16);
        assert!(p.source_new(1, 1, 1));
        let mut w = TakeWriter::new(1);
        let (written, _, stop) = record(&mut p, &mut w, &l, &l, 441);
        assert_eq!(stop, Some(TakeStop::TableFull));
        assert_eq!(written, BLOCK_FRAMES);
        assert_eq!(p.stat(STAT_FREE), 15);
    }

    #[test]
    fn identical_channels_collapse_to_one_block() {
        let mut p = pool_with(16);
        assert!(p.source_new(1, 2, 4));
        let x = wave(40_000, 333.0, 0.7, 0.0);
        let mut w = TakeWriter::new(1);
        let (written, done, stop) = record(&mut p, &mut w, &x, &x, 441);
        assert_eq!(written, 40_000);
        assert_eq!(stop, None);
        assert_eq!(done, vec![0, 1]);
        assert_eq!(w.finish(&mut p), Some(2));
        let s = p.source(1).unwrap();
        for b in 0..3 {
            assert_eq!(s.block_state(b), BlockState::Mono);
        }
        assert_eq!(s.block_frames(2), 40_000 - 2 * BLOCK_FRAMES);
        assert_eq!(p.stat(STAT_TOTAL) - p.stat(STAT_FREE), 3);
        for (i, v) in x.iter().enumerate() {
            assert_eq!(p.read_frame(1, i as i64, 0), *v);
            assert_eq!(p.read_frame(1, i as i64, 1), *v);
        }
        let mut out = vec![0.0; 2 * BLOCK_FRAMES];
        assert_eq!(p.block_read(1, 0, &mut out), Some((BLOCK_FRAMES, 1)));
        assert_eq!(&out[..BLOCK_FRAMES], &x[..BLOCK_FRAMES]);

        // loading follows the same rule: identical halves are stored once, differing ones twice
        assert!(p.source_new(2, 2, 2));
        let y = wave(1_000, 50.0, 0.5, 0.0);
        let mut planar = y.clone();
        planar.extend_from_slice(&y);
        assert!(p.block_load(2, 0, 3, 1_000, &planar));
        planar[1_500] = 0.25;
        assert!(p.block_load(2, 1, 3, 1_000, &planar));
        let s = p.source(2).unwrap();
        assert_eq!(s.block_state(0), BlockState::Mono);
        assert_eq!(s.block_state(1), BlockState::Present);
        assert_eq!(p.stat(STAT_TOTAL) - p.stat(STAT_FREE), 6);
    }

    #[test]
    fn summaries_hold_min_max_and_rms_of_a_known_signal() {
        let mut p = pool_with(16);

        assert!(p.source_new(1, 1, 1));
        let s = wave(BLOCK_FRAMES, 256.0, 0.5, 0.0);
        assert!(p.block_load(1, 0, 1, BLOCK_FRAMES, &s));
        let sum = p.summary(1, 0).unwrap();
        assert_eq!(sum.len(), SUM_LEN);
        for e in 0..SUM_PER_BLOCK {
            assert_eq!(&sum[e * 3..e * 3 + 2], &[-16_384i16, 16_384i16]);
            assert!((sum[e * 3 + 2] as i32 - 11_585).abs() <= 1);
        }

        assert!(p.source_new(2, 2, 1));
        let mut planar = vec![0.25f32; 2 * BLOCK_FRAMES];
        for v in planar[BLOCK_FRAMES..].iter_mut() {
            *v = -0.75;
        }
        assert!(p.block_load(2, 0, 3, BLOCK_FRAMES, &planar));
        let sum = p.summary(2, 0).unwrap();
        for e in 0..SUM_PER_BLOCK {
            assert_eq!(&sum[e * 3..e * 3 + 2], &[-24_575i16, 8_192i16]);
            assert!((sum[e * 3 + 2] as i32 - 18_317).abs() <= 1);
        }

        assert!(p.source_new(3, 1, 1));
        assert!(p.block_load(3, 0, 1, 300, &[0.5f32; 300]));
        let sum = p.summary(3, 0).unwrap();
        let dc = [16_384i16; 3];
        let zero = [0i16; 3];
        assert_eq!(&sum[0..3], &dc);
        assert_eq!(&sum[3..6], &dc);
        assert_eq!(&sum[6..9], &zero);
        assert_eq!(&sum[SUM_L1_AT * 3..SUM_L1_AT * 3 + 3], &dc);
        assert_eq!(&sum[(SUM_L1_AT + 1) * 3..(SUM_L1_AT + 1) * 3 + 3], &zero);
        assert_eq!(&sum[SUM_L2_AT * 3..], &dc);
    }

    #[test]
    fn summaries_written_while_recording_match_a_loaded_block() {
        let n = 20_000;
        let l = wave(n, 123.4, 0.8, 0.0);
        let r = wave(n, 50.0, 0.3, 0.1);
        let mut p = pool_with(16);
        assert!(p.source_new(1, 2, 2));
        let mut w = TakeWriter::new(1);
        record(&mut p, &mut w, &l, &r, 441);
        assert_eq!(w.finish(&mut p), Some(1));
        assert!(p.source_new(2, 2, 2));
        for b in 0..2 {
            let a = b * BLOCK_FRAMES;
            let e = (a + BLOCK_FRAMES).min(n);
            let mut planar = l[a..e].to_vec();
            planar.extend_from_slice(&r[a..e]);
            assert!(p.block_load(2, b, 3, e - a, &planar));
        }
        for b in 0..2 {
            assert_eq!(p.summary(1, b), p.summary(2, b));
        }
        assert!(p.summary(1, 1).unwrap()[1] > 20_000);
    }

    #[test]
    fn freed_blocks_read_as_silence_and_return_to_the_pool() {
        let mut p = pool_with(16);
        assert!(p.source_new(1, 2, 3));
        let l = wave(3 * BLOCK_FRAMES, 100.0, 0.5, 0.0);
        let r = wave(3 * BLOCK_FRAMES, 90.0, 0.5, 0.0);
        for b in 0..3 {
            let a = b * BLOCK_FRAMES;
            let mut planar = l[a..a + BLOCK_FRAMES].to_vec();
            planar.extend_from_slice(&r[a..a + BLOCK_FRAMES]);
            assert!(p.block_load(1, b, 3, BLOCK_FRAMES, &planar));
        }
        assert_eq!(p.stat(STAT_FREE), 10);
        let mut out = vec![0.0; 2 * BLOCK_FRAMES];
        assert_eq!(p.block_read(1, 1, &mut out), Some((BLOCK_FRAMES, 3)));
        assert_eq!(&out[..BLOCK_FRAMES], &l[BLOCK_FRAMES..2 * BLOCK_FRAMES]);
        assert_eq!(&out[BLOCK_FRAMES..], &r[BLOCK_FRAMES..2 * BLOCK_FRAMES]);

        assert_eq!(p.blocks_free(1, 1, 2), 1);
        assert_eq!(p.stat(STAT_FREE), 12);
        assert_eq!(p.source(1).unwrap().block_state(1), BlockState::Freed);
        assert_eq!(p.read_frame(1, BLOCK_FRAMES as i64 + 5, 0), 0.0);
        assert_eq!(p.block_read(1, 1, &mut out), None);
        assert!(p.block_slice(1, 1, 0).is_none());
        assert_eq!(p.block_slice(1, 2, 1).unwrap()[7], r[2 * BLOCK_FRAMES + 7]);
        assert_eq!(p.read_frame(1, 2 * BLOCK_FRAMES as i64 + 7, 0), l[2 * BLOCK_FRAMES + 7]);

        assert!(p.source_free(1));
        assert_eq!(p.stat(STAT_FREE), 16);
        assert!(p.source(1).is_none());
        assert!(!p.source_free(1));
    }
}
