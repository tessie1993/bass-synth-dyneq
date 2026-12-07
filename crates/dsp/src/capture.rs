//! Output capture for recording: the audio callback pushes every rendered block, the host takes
//! whole chunks out. Nothing allocates after `new`.

pub const CHUNK_FRAMES: usize = 4096;

pub struct Capture {
    active: bool,
    l: Vec<f32>,
    r: Vec<f32>,
    fill: usize,
    taken: usize,
    frames: u64,
    dropped: u64,
}

impl Capture {
    /// `max_block`: the longest block `push` is given.
    pub fn new(max_block: usize) -> Self {
        let cap = CHUNK_FRAMES + max_block.max(1);
        Self {
            active: false,
            l: vec![0.0; cap],
            r: vec![0.0; cap],
            fill: 0,
            taken: 0,
            frames: 0,
            dropped: 0,
        }
    }

    pub fn start(&mut self) {
        self.active = true;
        self.fill = 0;
        self.taken = 0;
        self.frames = 0;
        self.dropped = 0;
    }

    /// Ends the take; what is still buffered stays for one last `take`.
    pub fn stop(&mut self) {
        self.active = false;
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Frames captured since `start`.
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// Frames lost because the host did not take chunks in time.
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    pub fn push(&mut self, l: &[f32], r: &[f32]) {
        if !self.active {
            return;
        }
        let n = l.len().min(r.len());
        let room = self.l.len() - self.fill;
        let m = n.min(room);
        self.l[self.fill..self.fill + m].copy_from_slice(&l[..m]);
        self.r[self.fill..self.fill + m].copy_from_slice(&r[..m]);
        self.fill += m;
        self.frames += m as u64;
        self.dropped += (n - m) as u64;
    }

    /// Frames a `take` would hand out now: a full chunk while recording, the rest after `stop`.
    pub fn ready(&self) -> usize {
        if self.fill >= CHUNK_FRAMES || (!self.active && self.fill > 0) {
            self.fill
        } else {
            0
        }
    }

    /// Hands out the buffered frames (`left` / `right` until the next `push`); 0 when no chunk is due.
    pub fn take(&mut self) -> usize {
        self.taken = self.ready();
        if self.taken > 0 {
            self.fill = 0;
        }
        self.taken
    }

    pub fn left(&self) -> &[f32] {
        &self.l[..self.taken]
    }

    pub fn right(&self) -> &[f32] {
        &self.r[..self.taken]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(block: usize, total: usize, drain_every: usize) -> (Vec<f32>, Vec<f32>, Capture) {
        let mut c = Capture::new(2048);
        let (mut l, mut r) = (Vec::new(), Vec::new());
        c.start();
        let mut at = 0usize;
        let mut blocks = 0usize;
        while at < total {
            let n = block.min(total - at);
            let bl: Vec<f32> = (at..at + n).map(|i| i as f32).collect();
            let br: Vec<f32> = (at..at + n).map(|i| -(i as f32)).collect();
            c.push(&bl, &br);
            at += n;
            blocks += 1;
            if blocks % drain_every == 0 && c.take() > 0 {
                l.extend_from_slice(c.left());
                r.extend_from_slice(c.right());
            }
        }
        c.stop();
        if c.take() > 0 {
            l.extend_from_slice(c.left());
            r.extend_from_slice(c.right());
        }
        (l, r, c)
    }

    #[test]
    fn take_is_gapless_and_complete_for_any_block_size() {
        for block in [128usize, 512, 441, 2048, 1] {
            let total = 96_000 + 77;
            let (l, r, c) = run(block, total, 1);
            assert_eq!(l.len(), total, "block {block}");
            assert_eq!(r.len(), total);
            assert!(l.iter().enumerate().all(|(i, &v)| v == i as f32), "block {block}");
            assert!(r.iter().enumerate().all(|(i, &v)| v == -(i as f32)));
            assert_eq!(c.frames(), total as u64);
            assert_eq!(c.dropped(), 0);
        }
    }

    #[test]
    fn chunks_are_handed_out_whole_while_recording() {
        let mut c = Capture::new(128);
        c.start();
        let z = [0.5f32; 128];
        for i in 0..CHUNK_FRAMES / 128 - 1 {
            c.push(&z, &z);
            assert_eq!(c.take(), 0, "block {i}");
        }
        c.push(&z, &z);
        assert_eq!(c.take(), CHUNK_FRAMES);
        assert_eq!(c.left().len(), CHUNK_FRAMES);
        assert_eq!(c.take(), 0);
        c.push(&z, &z);
        assert_eq!(c.take(), 0);
        c.stop();
        assert_eq!(c.take(), 128);
        assert_eq!(c.take(), 0);
    }

    #[test]
    fn idle_capture_ignores_audio_and_start_clears_the_previous_take() {
        let mut c = Capture::new(128);
        let z = [1.0f32; 128];
        c.push(&z, &z);
        assert_eq!((c.frames(), c.take()), (0, 0));
        c.start();
        c.push(&z, &z);
        c.stop();
        c.push(&z, &z);
        assert_eq!(c.frames(), 128);
        c.start();
        assert!(c.is_active());
        assert_eq!((c.frames(), c.ready()), (0, 0));
    }

    #[test]
    fn an_undrained_buffer_counts_what_it_loses_instead_of_overrunning() {
        let mut c = Capture::new(128);
        c.start();
        let z = [0.25f32; 128];
        for _ in 0..40 {
            c.push(&z, &z);
        }
        assert_eq!(c.frames(), (CHUNK_FRAMES + 128) as u64);
        assert_eq!(c.dropped(), (40 * 128 - CHUNK_FRAMES - 128) as u64);
        assert_eq!(c.take(), CHUNK_FRAMES + 128);
    }
}
