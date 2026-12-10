//! Oscillator source selection for the content browser: which kind of source an oscillator plays and the
//! params a factory bank or a pack wavetable / sample sets.

use crate::BassSynthEngine;

const SAMPLE_BASE: u32 = 2200;
const SAMPLE_STRIDE: u32 = 12;
const K_PACK_WT: u32 = 10;
const K_PACK_SMP: u32 = 11;
/// Factory wavetable banks; bank 9 + osc plays that oscillator's pack wavetable.
pub const WT_FACTORY_BANKS: u32 = 9;
/// Factory sample banks; bank 4 + osc plays that oscillator's user or pack sample.
pub const SAMPLE_FACTORY_BANKS: u32 = 4;

fn osc_id(o: usize, k: u32) -> u32 {
    100 + o as u32 * 20 + k
}

fn smp_id(o: usize, k: u32) -> u32 {
    SAMPLE_BASE + o as u32 * SAMPLE_STRIDE + k
}

/// What a pack sample asks of the sample player.
#[derive(Clone, Copy, Debug, Default)]
pub struct PackSample {
    pub looped: bool,
    pub tonal: bool,
    /// MIDI root note, None for 60.
    pub root: Option<f32>,
    /// Source tempo; 0 leaves tempo sync off.
    pub bpm: f32,
}

impl BassSynthEngine {
    fn osc_mode(&self, o: usize) -> u32 {
        self.get_param(osc_id(o, 1)).round().max(0.0) as u32
    }

    /// True when oscillator `o` plays a sample source (sample, granular, spectral modes).
    pub fn osc_plays_sample(&self, o: usize) -> bool {
        (1..=4).contains(&self.osc_mode(o))
    }

    /// The selected source of `kind` (sample when true): a pack item id (> 0), or -(bank + 1) for a factory bank.
    pub fn osc_source_key(&self, o: usize, sample: bool) -> i32 {
        let bank = self.get_param(osc_id(o, 2)).round().max(0.0) as i32;
        let (item_k, own_bank, last) = if sample {
            (K_PACK_SMP, SAMPLE_FACTORY_BANKS as i32 + o as i32, i32::MAX)
        } else {
            (
                K_PACK_WT,
                WT_FACTORY_BANKS as i32 + o as i32,
                WT_FACTORY_BANKS as i32 - 1,
            )
        };
        let id = self.get_param(smp_id(o, item_k)).round() as i32;
        if bank == own_bank && id > 0 {
            id
        } else {
            -(bank.min(last) + 1)
        }
    }

    fn osc_keep_sample_mode(&mut self, o: usize) {
        if !(1..=3).contains(&self.osc_mode(o)) {
            self.set_param(osc_id(o, 1), 1.0);
        }
    }

    /// The user sample the page decoded into oscillator `o`'s own sample bank: a sample mode, that bank, enabled.
    pub fn osc_select_user_sample(&mut self, o: usize) {
        self.osc_keep_sample_mode(o);
        self.set_param(smp_id(o, K_PACK_SMP), 0.0);
        self.set_param(osc_id(o, 2), (SAMPLE_FACTORY_BANKS + o as u32) as f32);
        self.set_param(osc_id(o, 0), 1.0);
    }

    pub fn osc_select_pack_wavetable(&mut self, o: usize, id: u32) {
        self.set_param(smp_id(o, K_PACK_WT), id as f32);
        self.set_param(osc_id(o, 1), 0.0);
        self.set_param(osc_id(o, 2), (WT_FACTORY_BANKS + o as u32) as f32);
        self.set_param(osc_id(o, 0), 1.0);
    }

    pub fn osc_select_pack_sample(&mut self, o: usize, id: u32, s: PackSample) {
        self.set_param(smp_id(o, K_PACK_SMP), id as f32);
        self.osc_keep_sample_mode(o);
        self.set_param(osc_id(o, 2), (SAMPLE_FACTORY_BANKS + o as u32) as f32);
        self.set_param(osc_id(o, 0), 1.0);
        let flag = |b: bool| if b { 1.0 } else { 0.0 };
        let vals = [
            0.0,
            1.0,
            if s.looped { 2.0 } else { 1.0 },
            0.0,
            1.0,
            0.0,
            flag(s.tonal),
            s.root.unwrap_or(60.0),
            flag(s.bpm > 0.0),
            s.bpm.max(0.0),
        ];
        for (k, v) in vals.into_iter().enumerate() {
            self.set_param(smp_id(o, k as u32), v);
        }
    }

    /// Factory wavetable bank (`sample` false) or factory / user sample bank.
    pub fn osc_select_factory(&mut self, o: usize, sample: bool, bank: u32) {
        if !sample {
            self.set_param(osc_id(o, 1), 0.0);
            self.set_param(smp_id(o, K_PACK_WT), 0.0);
        } else {
            self.osc_keep_sample_mode(o);
            if bank < SAMPLE_FACTORY_BANKS || bank != SAMPLE_FACTORY_BANKS + o as u32 {
                self.set_param(smp_id(o, K_PACK_SMP), 0.0);
            }
            if bank < SAMPLE_FACTORY_BANKS {
                self.set_param(smp_id(o, 2), 0.0);
            }
        }
        self.set_param(osc_id(o, 2), bank as f32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eng() -> BassSynthEngine {
        let mut e = BassSynthEngine::new(48_000.0);
        e.init_patch();
        e
    }

    #[test]
    fn pack_wavetable_switches_to_wavetable_mode_on_the_osc_pack_bank() {
        let mut e = eng();
        e.set_param(osc_id(1, 1), 2.0);
        e.osc_select_pack_wavetable(1, 4021);
        assert!(!e.osc_plays_sample(1));
        assert_eq!(e.get_param(osc_id(1, 2)), 10.0);
        assert_eq!(e.get_param(osc_id(1, 0)), 1.0);
        assert_eq!(e.osc_source_key(1, false), 4021);
        e.osc_select_factory(1, false, 3);
        assert_eq!(e.osc_source_key(1, false), -4);
        assert_eq!(e.get_param(smp_id(1, K_PACK_WT)), 0.0);
    }

    #[test]
    fn pack_sample_keeps_granular_mode_and_sets_the_player() {
        let mut e = eng();
        e.set_param(osc_id(0, 1), 2.0);
        let s = PackSample {
            looped: true,
            tonal: true,
            root: Some(48.0),
            bpm: 0.0,
        };
        e.osc_select_pack_sample(0, 77, s);
        assert_eq!(e.get_param(osc_id(0, 1)), 2.0);
        assert!(e.osc_plays_sample(0));
        assert_eq!(e.osc_source_key(0, true), 77);
        assert_eq!(e.get_param(smp_id(0, 2)), 2.0);
        assert_eq!(e.get_param(smp_id(0, 7)), 48.0);
        assert_eq!(e.get_param(smp_id(0, 8)), 0.0);
        e.set_param(osc_id(0, 1), 0.0);
        e.osc_select_factory(0, true, 2);
        assert_eq!(e.get_param(osc_id(0, 1)), 1.0);
        assert_eq!(e.osc_source_key(0, true), -3);
        assert_eq!(e.get_param(smp_id(0, K_PACK_SMP)), 0.0);
    }
}
