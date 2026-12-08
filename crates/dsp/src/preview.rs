//! Browser audition: one mono recording played once at its own rate, mixed in ahead of the dynamic EQ.

pub const PREVIEW_MAX_FRAMES: usize = 48_000 * 60;

#[derive(Default)]
pub struct Preview {
    pcm: Vec<f32>,
    rate: f32,
    gain: f32,
    pos: f64,
    on: bool,
}

impl Preview {
    /// Stops playback and sizes the buffer for `frames` zeroed samples at `rate`; false when they do not fit.
    pub fn load(&mut self, frames: usize, rate: f32) -> bool {
        self.on = false;
        self.pcm.clear();
        if frames == 0 || frames > PREVIEW_MAX_FRAMES || !(1000.0..=384_000.0).contains(&rate) {
            return false;
        }
        self.pcm.resize(frames, 0.0);
        self.rate = rate;
        true
    }

    /// Copies `data` in from frame `offset`; returns the frames written.
    pub fn write(&mut self, offset: usize, data: &[f32]) -> usize {
        if offset >= self.pcm.len() {
            return 0;
        }
        let n = data.len().min(self.pcm.len() - offset);
        for (dst, &v) in self.pcm[offset..offset + n].iter_mut().zip(data) {
            *dst = if v.is_finite() { v.clamp(-4.0, 4.0) } else { 0.0 };
        }
        n
    }

    pub fn start(&mut self, gain: f32) {
        self.gain = gain;
        self.pos = 0.0;
        self.on = !self.pcm.is_empty();
    }

    pub fn stop(&mut self) {
        self.on = false;
    }

    #[inline]
    pub fn active(&self) -> bool {
        self.on
    }

    #[inline]
    fn at(&self, i: isize) -> f32 {
        if i < 0 || i as usize >= self.pcm.len() {
            0.0
        } else {
            self.pcm[i as usize]
        }
    }

    /// Next output sample at engine rate `sr` (4-point cubic Hermite read).
    #[inline]
    pub fn tick(&mut self, sr: f32) -> f32 {
        if !self.on {
            return 0.0;
        }
        if self.pos >= self.pcm.len() as f64 {
            self.on = false;
            return 0.0;
        }
        let fl = self.pos.floor();
        let i = fl as isize;
        let t = (self.pos - fl) as f32;
        let (xm, x0, x1, x2) = (self.at(i - 1), self.at(i), self.at(i + 1), self.at(i + 2));
        let c1 = 0.5 * (x1 - xm);
        let c2 = xm - 2.5 * x0 + 2.0 * x1 - 0.5 * x2;
        let c3 = 0.5 * (x2 - xm) + 1.5 * (x0 - x1);
        self.pos += (self.rate / sr) as f64;
        (((c3 * t + c2) * t + c1) * t + x0) * self.gain
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BassSynthEngine;

    #[test]
    fn plays_the_recording_once_at_its_rate() {
        let mut p = Preview::default();
        assert!(!p.load(0, 22_050.0));
        assert!(!p.load(PREVIEW_MAX_FRAMES + 1, 22_050.0));
        assert!(p.load(2205, 22_050.0));
        assert_eq!(p.write(0, &vec![0.25; 2000]), 2000);
        assert_eq!(p.write(2000, &vec![0.25; 500]), 205);
        assert_eq!(p.write(2205, &[0.25]), 0);
        assert!(!p.active());
        p.start(1.0);
        assert!(p.active());
        let n = (0..10_000).filter(|_| p.tick(48_000.0) != 0.0).count();
        assert!((n as i64 - 4800).abs() <= 2, "{n}");
        assert!(!p.active());
        p.start(0.5);
        assert!((p.tick(48_000.0) - 0.125).abs() < 0.02);
        p.stop();
        assert_eq!(p.tick(48_000.0), 0.0);
    }

    #[test]
    fn the_engine_mixes_the_preview_into_its_output() {
        let mut e = BassSynthEngine::new(48_000.0);
        e.init_patch();
        let (mut l, mut r) = ([0.0f32; 128], [0.0f32; 128]);
        let mut peak = |e: &mut BassSynthEngine, blocks: usize| {
            let mut pk = 0.0f32;
            for _ in 0..blocks {
                e.process_block(&mut l, &mut r);
                pk = pk.max(l.iter().chain(r.iter()).fold(0.0, |m, x| m.max(x.abs())));
            }
            pk
        };
        let idle = peak(&mut e, 20);
        let tone: Vec<f32> = (0..4800).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();
        assert!(e.preview.load(tone.len(), 48_000.0));
        e.preview.write(0, &tone);
        e.preview.start(0.5);
        assert!(peak(&mut e, 20) > idle + 0.01);
        peak(&mut e, 40);
        assert!(!e.preview.active());
    }
}
