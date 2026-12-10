//! Factory filter presets for FILTER 1 or FILTER 2: type and knobs (offsets 1..9 from the
//! filter's first id), plus an optional cutoff envelope and one synced LFO on the cutoff.

use crate::filter::{FilterExtra, SynthFilterParams};
use crate::modulation::{LfoMode, LfoTrig, ModSlot, ModSource};
use crate::BassSynthEngine;

/// Attack, decay, sustain, release (ms / 0..1) and the matrix amount to the cutoff.
#[derive(Clone, Copy, Debug)]
pub struct FilterEnv {
    pub a: f32,
    pub d: f32,
    pub s: f32,
    pub r: f32,
    pub amount: f32,
}

/// Normal LFO shape, synced division index and the matrix amount to the cutoff.
#[derive(Clone, Copy, Debug)]
pub struct FilterLfo {
    pub shape: u8,
    pub div: u8,
    pub amount: f32,
}

pub struct FilterPreset {
    pub name: &'static str,
    pub category: &'static str,
    pub params: &'static [(u32, f32)],
    pub env: Option<FilterEnv>,
    pub lfo: Option<FilterLfo>,
}

pub const FILTER_CATEGORIES: [&str; 8] = ["Clean", "Acid", "Vowel", "Comb", "Dirty", "EQ", "Rhythmic", "Sweep"];

/// Envelope and LFO a preset on FILTER `f` drives: ENV 2 / LFO 3 for FILTER 1, ENV 3 / LFO 4 for FILTER 2.
pub fn filter_mod_sources(f: usize) -> (usize, ModSource, usize, ModSource) {
    if f == 0 {
        (1, ModSource::Env2, 2, ModSource::Lfo3)
    } else {
        (2, ModSource::Env3, 3, ModSource::Lfo4)
    }
}

/// Value of filter knob `k` (0..9) before a preset's own values.
pub fn filter_default(k: u32) -> f32 {
    let d = SynthFilterParams::default();
    let e = FilterExtra::default();
    match k {
        0 => 1.0,
        1 => d.kind as u8 as f32,
        2 => d.cutoff_hz,
        3 => d.resonance,
        4 => d.drive,
        5 => d.fat,
        6 => d.mix,
        7 => d.keytrack,
        8 => e.pan,
        _ => 0.0,
    }
}

impl BassSynthEngine {
    /// Sets FILTER `filter` (0 or 1) only: its knobs, and the envelope, LFO and matrix routing a preset
    /// with movement uses (`filter_mod_sources`). Earlier routings of those sources to this cutoff are removed.
    pub fn apply_filter_preset(&mut self, index: usize, filter: usize) {
        let Some(p) = FILTER_PRESETS.get(index) else { return };
        let f = filter.min(1);
        let base = 180 + 10 * f as u32;
        for k in 0..10 {
            self.set_param(base + k, filter_default(k));
        }
        for &(k, v) in p.params {
            if k < 10 {
                self.set_param(base + k, v);
            }
        }
        let dest = base + 2;
        let (ei, esrc, li, lsrc) = filter_mod_sources(f);
        for s in self.params.mod_slots.iter_mut() {
            if s.dest == dest && (s.source == esrc || s.source == lsrc) {
                *s = ModSlot::default();
            }
        }
        if let Some(e) = p.env {
            let ep = &mut self.params.env_params[ei];
            ep.attack_ms = e.a.clamp(0.5, 5000.0);
            ep.hold_ms = 0.0;
            ep.decay_ms = e.d.clamp(5.0, 8000.0);
            ep.sustain = e.s.clamp(0.0, 1.0);
            ep.release_ms = e.r.clamp(5.0, 8000.0);
            ep.delay_ms = 0.0;
            ep.curve = 0.0;
            ep.looping = false;
            self.add_filter_route(esrc, dest, e.amount, false);
        }
        if let Some(l) = p.lfo {
            let lp = &mut self.params.lfo_params[li];
            lp.mode = LfoMode::Normal;
            lp.shape = l.shape.min(13);
            lp.trig = LfoTrig::Retrig;
            lp.bpm_sync = true;
            lp.sync_div = l.div.min(crate::modulation::LFO_SYNC_DIVS - 1);
            lp.trip_dot = 0;
            lp.smooth = 0.0;
            lp.phase = 0.0;
            lp.delay_ms = 0.0;
            lp.rise_ms = 0.0;
            lp.depth = 1.0;
            lp.skew = 0.5;
            lp.steps = 0;
            lp.invert = false;
            lp.direction = 0;
            lp.graph_on = false;
            self.add_filter_route(lsrc, dest, l.amount, true);
        }
    }

    fn add_filter_route(&mut self, src: ModSource, dest: u32, amount: f32, bipolar: bool) {
        if amount == 0.0 {
            return;
        }
        if let Some(s) = self.params.mod_slots.iter_mut().find(|s| s.source == ModSource::None && s.dest == 0) {
            *s = ModSlot::to(src, dest, amount.clamp(-1.0, 1.0), bipolar);
        }
    }
}

pub const FILTER_PRESETS: &[FilterPreset] = &[
    FilterPreset { name: "Warm Ladder", category: "Clean", params: &[(1, 90.0), (2, 630.0), (3, 0.15), (4, 0.0), (5, 0.0), (6, 1.0), (7, 0.25)], env: None, lfo: None },
    FilterPreset { name: "Sub Low-Pass", category: "Clean", params: &[(1, 90.0), (2, 54.0), (3, 0.048), (4, 0.0), (5, 0.0), (6, 1.0), (7, 0.0)], env: None, lfo: None },
    FilterPreset { name: "Warm Bass LP", category: "Clean", params: &[(1, 92.0), (2, 480.0), (3, 0.22), (4, 0.374), (5, 0.0), (6, 1.0), (7, 0.35)], env: None, lfo: None },
    FilterPreset { name: "Reese Band", category: "Clean", params: &[(1, 100.0), (2, 650.0), (3, 0.45), (4, 0.378), (5, 0.0), (6, 1.0), (7, 0.5)], env: None, lfo: None },
    FilterPreset { name: "Thin High-Pass", category: "Clean", params: &[(1, 96.0), (2, 400.0), (3, 0.3), (4, 0.131), (5, 0.0), (6, 1.0), (7, 0.5)], env: None, lfo: None },
    FilterPreset { name: "Morph Mid", category: "Clean", params: &[(1, 15.0), (2, 700.0), (3, 0.5), (4, 0.2), (5, 0.5), (6, 1.0), (7, 0.5)], env: None, lfo: None },
    FilterPreset { name: "Smooth LP 12", category: "Clean", params: &[(1, 92.0), (2, 2200.0), (3, 0.1), (4, 0.0), (5, 0.0), (6, 1.0), (7, 0.5)], env: None, lfo: None },
    FilterPreset { name: "Deep LP 24", category: "Clean", params: &[(1, 94.0), (2, 300.0), (3, 0.3), (4, 0.081), (5, 0.0), (6, 1.0), (7, 0.3)], env: None, lfo: None },
    FilterPreset { name: "Gentle LP 6", category: "Clean", params: &[(1, 91.0), (2, 450.0), (3, 0.0), (4, 0.0), (5, 0.0), (6, 1.0), (7, 0.0)], env: None, lfo: None },
    FilterPreset { name: "Ladder Tone", category: "Clean", params: &[(1, 76.0), (2, 1100.0), (3, 0.35), (4, 0.2), (5, 0.3), (6, 1.0), (7, 0.5)], env: None, lfo: None },
    FilterPreset { name: "Soft High-Pass", category: "Clean", params: &[(1, 95.0), (2, 250.0), (3, 0.1), (4, 0.0), (5, 0.0), (6, 1.0), (7, 0.3)], env: None, lfo: None },
    FilterPreset { name: "Steep High-Pass", category: "Clean", params: &[(1, 97.0), (2, 600.0), (3, 0.25), (4, 0.0), (5, 0.0), (6, 1.0), (7, 0.5)], env: None, lfo: None },
    FilterPreset { name: "Narrow Band", category: "Clean", params: &[(1, 35.0), (2, 1000.0), (3, 0.6), (4, 0.1), (5, 0.4), (6, 1.0), (7, 0.5)], env: None, lfo: None },
    FilterPreset { name: "Acid Classic", category: "Acid", params: &[(1, 83.0), (2, 420.0), (3, 0.82), (4, 0.45), (5, 0.05), (6, 1.0), (7, 0.35)], env: None, lfo: None },
    FilterPreset { name: "Acid Squelch", category: "Acid", params: &[(1, 83.0), (2, 260.0), (3, 0.93), (4, 0.5), (5, 0.1), (6, 1.0), (7, 0.4)], env: Some(FilterEnv { a: 1.0, d: 320.0, s: 0.0, r: 160.0, amount: 0.7 }), lfo: None },
    FilterPreset { name: "Acid Pluck", category: "Acid", params: &[(1, 83.0), (2, 250.0), (3, 0.75), (4, 0.35), (5, 0.2), (6, 1.0), (7, 0.5)], env: Some(FilterEnv { a: 1.0, d: 90.0, s: 0.0, r: 60.0, amount: 0.55 }), lfo: None },
    FilterPreset { name: "Acid Slow Decay", category: "Acid", params: &[(1, 83.0), (2, 350.0), (3, 0.8), (4, 0.4), (5, 0.05), (6, 1.0), (7, 0.35)], env: Some(FilterEnv { a: 1.0, d: 600.0, s: 0.1, r: 300.0, amount: 0.35 }), lfo: None },
    FilterPreset { name: "Acid Bright", category: "Acid", params: &[(1, 83.0), (2, 900.0), (3, 0.7), (4, 0.3), (5, 0.1), (6, 1.0), (7, 0.5)], env: Some(FilterEnv { a: 1.0, d: 250.0, s: 0.2, r: 150.0, amount: 0.25 }), lfo: None },
    FilterPreset { name: "Acid 18 Bite", category: "Acid", params: &[(1, 14.0), (2, 900.0), (3, 0.6), (4, 0.8), (5, 0.2), (6, 1.0), (7, 0.4)], env: Some(FilterEnv { a: 1.0, d: 500.0, s: 0.1, r: 150.0, amount: 0.25 }), lfo: None },
    FilterPreset { name: "Acid Dirty Ladder", category: "Acid", params: &[(1, 78.0), (2, 350.0), (3, 0.75), (4, 0.6), (5, 0.5), (6, 1.0), (7, 0.4)], env: Some(FilterEnv { a: 1.0, d: 220.0, s: 0.05, r: 150.0, amount: 0.4 }), lfo: None },
    FilterPreset { name: "Acid EMS", category: "Acid", params: &[(1, 77.0), (2, 450.0), (3, 0.8), (4, 0.35), (5, 0.2), (6, 1.0), (7, 0.4)], env: Some(FilterEnv { a: 1.0, d: 160.0, s: 0.0, r: 100.0, amount: 0.4 }), lfo: None },
    FilterPreset { name: "Acid Low Rubber", category: "Acid", params: &[(1, 83.0), (2, 180.0), (3, 0.85), (4, 0.3), (5, 0.05), (6, 1.0), (7, 0.2)], env: Some(FilterEnv { a: 1.0, d: 140.0, s: 0.0, r: 90.0, amount: 0.3 }), lfo: None },
    FilterPreset { name: "Acid Wobble", category: "Acid", params: &[(1, 83.0), (2, 500.0), (3, 0.82), (4, 0.45), (5, 0.1), (6, 1.0), (7, 0.35)], env: None, lfo: Some(FilterLfo { shape: 1, div: 5, amount: 0.2 }) },
    FilterPreset { name: "Acid Sixteenths", category: "Acid", params: &[(1, 83.0), (2, 320.0), (3, 0.85), (4, 0.5), (5, 0.1), (6, 1.0), (7, 0.35)], env: None, lfo: Some(FilterLfo { shape: 2, div: 7, amount: 0.3 }) },
    FilterPreset { name: "Acid Soft Res", category: "Acid", params: &[(1, 76.0), (2, 600.0), (3, 0.6), (4, 0.25), (5, 0.4), (6, 1.0), (7, 0.5)], env: Some(FilterEnv { a: 1.0, d: 300.0, s: 0.15, r: 200.0, amount: 0.3 }), lfo: None },
    FilterPreset { name: "Acid Scream", category: "Acid", params: &[(1, 85.0), (2, 550.0), (3, 0.75), (4, 0.6), (5, 0.4), (6, 1.0), (7, 0.4)], env: Some(FilterEnv { a: 1.0, d: 200.0, s: 0.05, r: 120.0, amount: 0.35 }), lfo: None },
    FilterPreset { name: "Formant Vowel", category: "Vowel", params: &[(1, 11.0), (2, 900.0), (3, 0.6), (4, 0.2), (5, 0.2), (6, 1.0), (7, 0.0)], env: None, lfo: None },
    FilterPreset { name: "Vowel A", category: "Vowel", params: &[(1, 84.0), (2, 800.0), (3, 0.5), (4, 0.1), (5, 0.1), (6, 1.0), (7, 0.0)], env: None, lfo: None },
    FilterPreset { name: "Vowel E", category: "Vowel", params: &[(1, 84.0), (2, 800.0), (3, 0.5), (4, 0.1), (5, 0.45), (6, 1.0), (7, 0.0)], env: None, lfo: None },
    FilterPreset { name: "Vowel O", category: "Vowel", params: &[(1, 84.0), (2, 2896.0), (3, 0.5), (4, 0.1), (5, 0.5), (6, 1.0), (7, 0.0)], env: None, lfo: None },
    FilterPreset { name: "Talk Box", category: "Vowel", params: &[(1, 65.0), (2, 900.0), (3, 0.6), (4, 0.2), (5, 0.3), (6, 1.0), (7, 0.0)], env: None, lfo: Some(FilterLfo { shape: 0, div: 4, amount: 0.12 }) },
    FilterPreset { name: "Formant Growl", category: "Vowel", params: &[(1, 65.0), (2, 600.0), (3, 0.7), (4, 0.8), (5, 0.6), (6, 1.0), (7, 0.2)], env: None, lfo: None },
    FilterPreset { name: "Choir Shape", category: "Vowel", params: &[(1, 66.0), (2, 1000.0), (3, 0.5), (4, 0.1), (5, 0.5), (6, 1.0), (7, 0.0)], env: None, lfo: None },
    FilterPreset { name: "Yoi Glide", category: "Vowel", params: &[(1, 66.0), (2, 700.0), (3, 0.6), (4, 0.3), (5, 0.2), (6, 1.0), (7, 0.2)], env: Some(FilterEnv { a: 5.0, d: 350.0, s: 0.3, r: 200.0, amount: 0.25 }), lfo: None },
    FilterPreset { name: "Wah Vowel", category: "Vowel", params: &[(1, 84.0), (2, 900.0), (3, 0.65), (4, 0.25), (5, 0.3), (6, 1.0), (7, 0.0)], env: None, lfo: Some(FilterLfo { shape: 1, div: 3, amount: 0.15 }) },
    FilterPreset { name: "Mouth Pluck", category: "Vowel", params: &[(1, 65.0), (2, 700.0), (3, 0.5), (4, 0.2), (5, 0.8), (6, 1.0), (7, 0.3)], env: Some(FilterEnv { a: 1.0, d: 200.0, s: 0.0, r: 150.0, amount: 0.3 }), lfo: None },
    FilterPreset { name: "Nasal Band", category: "Vowel", params: &[(1, 37.0), (2, 1200.0), (3, 0.65), (4, 0.15), (5, 0.6), (6, 1.0), (7, 0.3)], env: None, lfo: None },
    FilterPreset { name: "Wsp Morph", category: "Vowel", params: &[(1, 73.0), (2, 1000.0), (3, 0.55), (4, 0.2), (5, 0.5), (6, 1.0), (7, 0.3)], env: None, lfo: None },
    FilterPreset { name: "Comb Flanger", category: "Comb", params: &[(1, 8.0), (2, 220.0), (3, 0.75), (4, 0.1), (5, 0.1), (6, 0.5), (7, 0.0)], env: None, lfo: None },
    FilterPreset { name: "Hollow Comb", category: "Comb", params: &[(1, 9.0), (2, 330.0), (3, 0.7), (4, 0.1), (5, 0.1), (6, 0.5), (7, 1.0)], env: None, lfo: None },
    FilterPreset { name: "Notch Phaser", category: "Comb", params: &[(1, 10.0), (2, 800.0), (3, 0.7), (4, 0.1), (5, 0.1), (6, 0.5), (7, 0.0)], env: None, lfo: None },
    FilterPreset { name: "Resonator Pluck", category: "Comb", params: &[(1, 18.0), (2, 220.0), (3, 0.85), (4, 0.15), (5, 0.1), (6, 1.0), (7, 1.0)], env: None, lfo: None },
    FilterPreset { name: "Comb Low Flange", category: "Comb", params: &[(1, 44.0), (2, 600.0), (3, 0.7), (4, 0.1), (5, 0.5), (6, 1.0), (7, 0.5)], env: None, lfo: None },
    FilterPreset { name: "Comb High Flange", category: "Comb", params: &[(1, 47.0), (2, 800.0), (3, 0.7), (4, 0.1), (5, 0.4), (6, 1.0), (7, 0.5)], env: None, lfo: None },
    FilterPreset { name: "Phase Stack", category: "Comb", params: &[(1, 45.0), (2, 500.0), (3, 0.6), (4, 0.1), (5, 0.5), (6, 1.0), (7, 0.3)], env: None, lfo: None },
    FilterPreset { name: "Metal Comb", category: "Comb", params: &[(1, 80.0), (2, 300.0), (3, 0.85), (4, 0.1), (5, 0.6), (6, 1.0), (7, 1.0)], env: None, lfo: None },
    FilterPreset { name: "Comb Sweep", category: "Comb", params: &[(1, 43.0), (2, 400.0), (3, 0.75), (4, 0.1), (5, 0.5), (6, 1.0), (7, 0.5)], env: None, lfo: Some(FilterLfo { shape: 0, div: 2, amount: 0.25 }) },
    FilterPreset { name: "Allpass Smear", category: "Comb", params: &[(1, 60.0), (2, 900.0), (3, 0.5), (4, 0.0), (5, 0.4), (6, 0.6), (7, 0.0)], env: None, lfo: None },
    FilterPreset { name: "Combs Ring", category: "Comb", params: &[(1, 59.0), (2, 250.0), (3, 0.75), (4, 0.1), (5, 0.4), (6, 0.7), (7, 1.0)], env: None, lfo: None },
    FilterPreset { name: "Wide Flange HL", category: "Comb", params: &[(1, 50.0), (2, 700.0), (3, 0.65), (4, 0.1), (5, 0.5), (6, 1.0), (7, 0.5), (8, 0.3)], env: None, lfo: None },
    FilterPreset { name: "Notch Scoop", category: "EQ", params: &[(1, 103.0), (2, 500.0), (3, 0.4), (4, 0.131), (5, 0.0), (6, 1.0), (7, 0.5)], env: None, lfo: None },
    FilterPreset { name: "Telephone Band", category: "EQ", params: &[(1, 99.0), (2, 1200.0), (3, 0.35), (4, 0.362), (5, 0.0), (6, 1.0), (7, 0.0)], env: None, lfo: None },
    FilterPreset { name: "Rumble Cut", category: "EQ", params: &[(1, 98.0), (2, 45.0), (3, 0.1), (4, 0.0), (5, 0.0), (6, 1.0), (7, 0.0)], env: None, lfo: None },
    FilterPreset { name: "Sub Bump", category: "EQ", params: &[(1, 101.0), (2, 90.0), (3, 0.5), (4, 0.162), (5, 0.0), (6, 1.0), (7, 0.0)], env: None, lfo: None },
    FilterPreset { name: "Low Shelf Boost", category: "EQ", params: &[(1, 53.0), (2, 220.0), (3, 0.3), (4, 0.0), (5, 0.65), (6, 1.0), (7, 0.0)], env: None, lfo: None },
    FilterPreset { name: "Low Shelf Cut", category: "EQ", params: &[(1, 52.0), (2, 200.0), (3, 0.3), (4, 0.0), (5, 0.3), (6, 1.0), (7, 0.0)], env: None, lfo: None },
    FilterPreset { name: "Mid Presence", category: "EQ", params: &[(1, 54.0), (2, 1500.0), (3, 0.4), (4, 0.0), (5, 0.7), (6, 1.0), (7, 0.0)], env: None, lfo: None },
    FilterPreset { name: "Mid Honk Cut", category: "EQ", params: &[(1, 54.0), (2, 700.0), (3, 0.5), (4, 0.0), (5, 0.3), (6, 1.0), (7, 0.0)], env: None, lfo: None },
    FilterPreset { name: "Air Shelf", category: "EQ", params: &[(1, 56.0), (2, 6000.0), (3, 0.3), (4, 0.0), (5, 0.72), (6, 1.0), (7, 0.0)], env: None, lfo: None },
    FilterPreset { name: "Dark Shelf", category: "EQ", params: &[(1, 55.0), (2, 3000.0), (3, 0.2), (4, 0.0), (5, 0.3), (6, 1.0), (7, 0.0)], env: None, lfo: None },
    FilterPreset { name: "Add Bass", category: "EQ", params: &[(1, 64.0), (2, 100.0), (3, 0.3), (4, 0.1), (5, 0.5), (6, 1.0), (7, 0.0)], env: None, lfo: None },
    FilterPreset { name: "Wide Notch", category: "EQ", params: &[(1, 67.0), (2, 900.0), (3, 0.3), (4, 0.0), (5, 0.6), (6, 1.0), (7, 0.0)], env: None, lfo: None },
    FilterPreset { name: "Scream Lead", category: "Dirty", params: &[(1, 19.0), (2, 900.0), (3, 0.7), (4, 0.7), (5, 0.3), (6, 1.0), (7, 0.5)], env: None, lfo: None },
    FilterPreset { name: "Ring Mod Metal", category: "Dirty", params: &[(1, 16.0), (2, 180.0), (3, 0.3), (4, 0.2), (5, 0.1), (6, 0.6), (7, 1.0)], env: None, lfo: None },
    FilterPreset { name: "Sample Hold Grit", category: "Dirty", params: &[(1, 17.0), (2, 3000.0), (3, 0.2), (4, 0.2), (5, 0.1), (6, 1.0), (7, 0.0)], env: None, lfo: None },
    FilterPreset { name: "Scream Low", category: "Dirty", params: &[(1, 85.0), (2, 400.0), (3, 0.7), (4, 0.8), (5, 0.5), (6, 1.0), (7, 0.3)], env: None, lfo: None },
    FilterPreset { name: "Scream Band", category: "Dirty", params: &[(1, 72.0), (2, 1000.0), (3, 0.65), (4, 0.6), (5, 0.5), (6, 1.0), (7, 0.3)], env: None, lfo: None },
    FilterPreset { name: "Dirty Ladder", category: "Dirty", params: &[(1, 78.0), (2, 900.0), (3, 0.5), (4, 0.7), (5, 0.6), (6, 1.0), (7, 0.3)], env: None, lfo: None },
    FilterPreset { name: "Dist Comb Low", category: "Dirty", params: &[(1, 68.0), (2, 350.0), (3, 0.6), (4, 0.6), (5, 0.8), (6, 1.0), (7, 0.3)], env: None, lfo: None },
    FilterPreset { name: "Dist Comb Band", category: "Dirty", params: &[(1, 69.0), (2, 900.0), (3, 0.6), (4, 0.6), (5, 0.4), (6, 1.0), (7, 0.3)], env: None, lfo: None },
    FilterPreset { name: "Dist Comb Two", category: "Dirty", params: &[(1, 70.0), (2, 500.0), (3, 0.65), (4, 0.65), (5, 0.6), (6, 1.0), (7, 0.3)], env: None, lfo: None },
    FilterPreset { name: "French Grit", category: "Dirty", params: &[(1, 62.0), (2, 1200.0), (3, 0.5), (4, 0.7), (5, 0.5), (6, 1.0), (7, 0.3)], env: None, lfo: None },
    FilterPreset { name: "German Fat", category: "Dirty", params: &[(1, 63.0), (2, 1500.0), (3, 0.55), (4, 0.4), (5, 0.0), (6, 1.0), (7, 0.3)], env: None, lfo: None },
    FilterPreset { name: "Ring Double", category: "Dirty", params: &[(1, 57.0), (2, 400.0), (3, 0.3), (4, 0.3), (5, 0.4), (6, 0.5), (7, 1.0)], env: None, lfo: None },
    FilterPreset { name: "Hold Crush", category: "Dirty", params: &[(1, 58.0), (2, 2000.0), (3, 0.2), (4, 0.4), (5, 0.0), (6, 1.0), (7, 0.0)], env: None, lfo: None },
    FilterPreset { name: "Quarter Pump LP", category: "Rhythmic", params: &[(1, 94.0), (2, 400.0), (3, 0.3), (4, 0.131), (5, 0.0), (6, 1.0), (7, 0.3)], env: None, lfo: Some(FilterLfo { shape: 8, div: 4, amount: 0.35 }) },
    FilterPreset { name: "Eighth Wobble", category: "Rhythmic", params: &[(1, 90.0), (2, 158.0), (3, 0.27), (4, 0.0), (5, 0.0), (6, 1.0), (7, 0.3)], env: None, lfo: Some(FilterLfo { shape: 1, div: 5, amount: 0.4 }) },
    FilterPreset { name: "Triplet Wub", category: "Rhythmic", params: &[(1, 76.0), (2, 300.0), (3, 0.5), (4, 0.3), (5, 0.3), (6, 1.0), (7, 0.3)], env: None, lfo: Some(FilterLfo { shape: 11, div: 4, amount: 0.45 }) },
    FilterPreset { name: "Sixteenth Chop", category: "Rhythmic", params: &[(1, 94.0), (2, 500.0), (3, 0.2), (4, 0.1), (5, 0.0), (6, 1.0), (7, 0.3)], env: None, lfo: Some(FilterLfo { shape: 7, div: 7, amount: 0.4 }) },
    FilterPreset { name: "Gate Pattern", category: "Rhythmic", params: &[(1, 92.0), (2, 600.0), (3, 0.25), (4, 0.1), (5, 0.0), (6, 1.0), (7, 0.3)], env: None, lfo: Some(FilterLfo { shape: 12, div: 3, amount: 0.4 }) },
    FilterPreset { name: "Stepped LP", category: "Rhythmic", params: &[(1, 94.0), (2, 500.0), (3, 0.4), (4, 0.131), (5, 0.0), (6, 1.0), (7, 0.3)], env: None, lfo: Some(FilterLfo { shape: 5, div: 2, amount: 0.35 }) },
    FilterPreset { name: "Sharkfin Band", category: "Rhythmic", params: &[(1, 100.0), (2, 600.0), (3, 0.5), (4, 0.262), (5, 0.0), (6, 1.0), (7, 0.3)], env: None, lfo: Some(FilterLfo { shape: 6, div: 4, amount: 0.35 }) },
    FilterPreset { name: "Rising Eighths", category: "Rhythmic", params: &[(1, 90.0), (2, 180.0), (3, 0.24), (4, 0.0), (5, 0.0), (6, 1.0), (7, 0.3)], env: None, lfo: Some(FilterLfo { shape: 9, div: 5, amount: 0.3 }) },
    FilterPreset { name: "Pluck Sixteenths", category: "Rhythmic", params: &[(1, 76.0), (2, 300.0), (3, 0.55), (4, 0.2), (5, 0.3), (6, 1.0), (7, 0.3)], env: None, lfo: Some(FilterLfo { shape: 2, div: 7, amount: 0.4 }) },
    FilterPreset { name: "Bump Halves", category: "Rhythmic", params: &[(1, 92.0), (2, 450.0), (3, 0.35), (4, 0.131), (5, 0.0), (6, 1.0), (7, 0.3)], env: None, lfo: Some(FilterLfo { shape: 4, div: 3, amount: 0.35 }) },
    FilterPreset { name: "Spike Quarter HP", category: "Rhythmic", params: &[(1, 98.0), (2, 150.0), (3, 0.3), (4, 0.0), (5, 0.0), (6, 1.0), (7, 0.3)], env: None, lfo: Some(FilterLfo { shape: 10, div: 4, amount: 0.35 }) },
    FilterPreset { name: "Triplet Band", category: "Rhythmic", params: &[(1, 35.0), (2, 800.0), (3, 0.5), (4, 0.1), (5, 0.4), (6, 1.0), (7, 0.3)], env: None, lfo: Some(FilterLfo { shape: 0, div: 6, amount: 0.3 }) },
    FilterPreset { name: "Double Pluck LP", category: "Rhythmic", params: &[(1, 90.0), (2, 135.0), (3, 0.24), (4, 0.0), (5, 0.0), (6, 1.0), (7, 0.3)], env: None, lfo: Some(FilterLfo { shape: 13, div: 4, amount: 0.4 }) },
    FilterPreset { name: "Slow Open", category: "Sweep", params: &[(1, 90.0), (2, 90.0), (3, 0.18), (4, 0.0), (5, 0.0), (6, 1.0), (7, 0.3)], env: Some(FilterEnv { a: 1800.0, d: 2000.0, s: 1.0, r: 800.0, amount: 0.45 }), lfo: None },
    FilterPreset { name: "Bar Sweep LP", category: "Sweep", params: &[(1, 94.0), (2, 500.0), (3, 0.4), (4, 0.131), (5, 0.0), (6, 1.0), (7, 0.3)], env: None, lfo: Some(FilterLfo { shape: 0, div: 2, amount: 0.35 }) },
    FilterPreset { name: "Two Bar Rise", category: "Sweep", params: &[(1, 76.0), (2, 400.0), (3, 0.45), (4, 0.2), (5, 0.3), (6, 1.0), (7, 0.3)], env: None, lfo: Some(FilterLfo { shape: 9, div: 1, amount: 0.4 }) },
    FilterPreset { name: "Four Bar Drift", category: "Sweep", params: &[(1, 92.0), (2, 800.0), (3, 0.3), (4, 0.131), (5, 0.0), (6, 1.0), (7, 0.3)], env: None, lfo: Some(FilterLfo { shape: 1, div: 0, amount: 0.3 }) },
    FilterPreset { name: "High-Pass Riser", category: "Sweep", params: &[(1, 96.0), (2, 100.0), (3, 0.35), (4, 0.0), (5, 0.0), (6, 1.0), (7, 0.2)], env: None, lfo: Some(FilterLfo { shape: 9, div: 1, amount: 0.45 }) },
    FilterPreset { name: "Band Sweep", category: "Sweep", params: &[(1, 100.0), (2, 300.0), (3, 0.55), (4, 0.212), (5, 0.0), (6, 1.0), (7, 0.3)], env: None, lfo: Some(FilterLfo { shape: 0, div: 1, amount: 0.4 }) },
    FilterPreset { name: "Close Down", category: "Sweep", params: &[(1, 94.0), (2, 3000.0), (3, 0.3), (4, 0.131), (5, 0.0), (6, 1.0), (7, 0.3)], env: None, lfo: Some(FilterLfo { shape: 8, div: 1, amount: 0.4 }) },
    FilterPreset { name: "Swell In", category: "Sweep", params: &[(1, 83.0), (2, 250.0), (3, 0.6), (4, 0.3), (5, 0.1), (6, 1.0), (7, 0.3)], env: Some(FilterEnv { a: 1200.0, d: 1500.0, s: 0.8, r: 600.0, amount: 0.4 }), lfo: None },
    FilterPreset { name: "Phaser Sweep", category: "Sweep", params: &[(1, 48.0), (2, 600.0), (3, 0.6), (4, 0.1), (5, 0.4), (6, 1.0), (7, 0.3)], env: None, lfo: Some(FilterLfo { shape: 0, div: 2, amount: 0.3 }) },
    FilterPreset { name: "Morph Sweep", category: "Sweep", params: &[(1, 15.0), (2, 700.0), (3, 0.45), (4, 0.15), (5, 0.5), (6, 1.0), (7, 0.3)], env: None, lfo: Some(FilterLfo { shape: 1, div: 2, amount: 0.3 }) },
    FilterPreset { name: "Notch Sweep", category: "Sweep", params: &[(1, 104.0), (2, 600.0), (3, 0.4), (4, 0.031), (5, 0.0), (6, 1.0), (7, 0.3)], env: None, lfo: Some(FilterLfo { shape: 0, div: 3, amount: 0.35 }) },
    FilterPreset { name: "Peak Glide", category: "Sweep", params: &[(1, 102.0), (2, 400.0), (3, 0.6), (4, 0.162), (5, 0.0), (6, 1.0), (7, 0.3)], env: Some(FilterEnv { a: 800.0, d: 1200.0, s: 0.6, r: 500.0, amount: 0.35 }), lfo: None },
];

#[cfg(test)]
#[path = "factory_filter_tests.rs"]
mod tests;
