//! Offline render of the synth pattern.

use crate::resample::MAX_SAMPLE_FRAMES;
use crate::BassSynthEngine;

const BOUNCE_BLOCK: usize = 128;

impl BassSynthEngine {
    /// Renders the synth pattern offline at `sample_rate` (0: the engine's) from a fresh engine
    /// with this patch and these user wavetables / samples: `bars` bars playing, then the
    /// transport stops and `tail_bars` bars of release follow. Returns the stereo frames.
    pub fn bounce_pattern(&mut self, sample_rate: f32, bars: f64, tail_bars: f64) -> [Vec<f32>; 2] {
        let sr = if sample_rate >= 8000.0 {
            sample_rate
        } else {
            self.sample_rate
        };
        let bar = (240.0 / self.bpm.max(1.0) as f64 * sr as f64).round();
        let main = ((bar * bars.max(0.0)) as usize).min(MAX_SAMPLE_FRAMES);
        let total = ((bar * (bars.max(0.0) + tail_bars.max(0.0))) as usize).min(MAX_SAMPLE_FRAMES);
        let mut out = [Vec::with_capacity(total), Vec::with_capacity(total)];
        if total == 0 {
            return out;
        }
        let mut off = BassSynthEngine::new(sr);
        off.import_patch(&self.export_patch());
        std::mem::swap(&mut off.wt_lib, &mut self.wt_lib);
        std::mem::swap(&mut off.sample_lib, &mut self.sample_lib);
        off.set_param(9, self.get_param(9));
        off.set_param(8, 1.0);
        let (mut l, mut r) = ([0.0_f32; BOUNCE_BLOCK], [0.0_f32; BOUNCE_BLOCK]);
        let mut pos = 0;
        let mut stopped = false;
        while pos < total {
            if !stopped && pos >= main {
                off.set_param(8, 0.0);
                off.all_notes_off();
                stopped = true;
            }
            let n = BOUNCE_BLOCK.min(if stopped { total } else { main } - pos);
            off.process_block(&mut l[..n], &mut r[..n]);
            out[0].extend_from_slice(&l[..n]);
            out[1].extend_from_slice(&r[..n]);
            pos += n;
        }
        std::mem::swap(&mut off.wt_lib, &mut self.wt_lib);
        std::mem::swap(&mut off.sample_lib, &mut self.sample_lib);
        out
    }
}

#[cfg(test)]
mod tests {
    use crate::BassSynthEngine;

    #[test]
    fn bounce_pattern_renders_bars_plus_tail_and_keeps_user_tables() {
        let mut e = BassSynthEngine::new(48_000.0);
        e.set_param(1, 120.0);
        let table: Vec<f32> = (0..16 * 1024).map(|i| (i as f32 * 0.0123).sin()).collect();
        e.load_user_wavetable(&table);
        let before = {
            let mut p = vec![0.0; 64];
            e.get_wavetable_preview(crate::wavetable::NUM_WT_BANKS, 0, &mut p);
            p
        };
        let [l, r] = e.bounce_pattern(0.0, 2.0, 1.0);
        assert_eq!(l.len(), 3 * 96_000);
        assert_eq!(r.len(), l.len());
        let peak = |s: &[f32]| s.iter().fold(0.0_f32, |m, v| m.max(v.abs()));
        assert!(peak(&l[..2 * 96_000]) > 0.05);
        assert!(peak(&l[l.len() - 4800..]) < peak(&l[..2 * 96_000]) * 0.1);
        let [l2, _] = e.bounce_pattern(0.0, 2.0, 1.0);
        assert_eq!(l, l2);
        let mut after = vec![0.0; 64];
        e.get_wavetable_preview(crate::wavetable::NUM_WT_BANKS, 0, &mut after);
        assert_eq!(before, after);
        assert!(!e.pattern_playing);
        assert_eq!(e.bounce_pattern(44_100.0, 1.0, 0.0)[0].len(), 88_200);
    }
}
