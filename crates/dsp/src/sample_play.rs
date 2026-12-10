//! Playback options of the Sample, Granular and Spectral modes beyond the sample block (2200) and the
//! panel block (2500): loop crossfade and options, edge fades, scan range and key tracking, length to
//! tempo, and the granular engine options. Ids `PARAM_BASE + PARAM_STRIDE * osc + k`, k < `PARAMS`.

use crate::fx::sync;

pub const PARAM_BASE: u32 = 5740;
pub const PARAM_STRIDE: u32 = 40;
/// Knobs in use per oscillator (the rest of each stride is reserved).
pub const PARAMS: u32 = 27;
pub const PARAM_END: u32 = PARAM_BASE + 2 * PARAM_STRIDE + PARAMS - 1;

pub const K_XFADE: u32 = 0;
pub const K_EDGE_FADE: u32 = 1;
pub const K_RELATIVE: u32 = 2;
pub const K_LINK: u32 = 3;
pub const K_EXIT_ON_RELEASE: u32 = 4;
pub const K_SCAN_RANGE: u32 = 5;
pub const K_SCAN_KEYTRACK: u32 = 6;
pub const K_LEN_TO_BPM: u32 = 7;
pub const K_LEN_BEATS: u32 = 8;
pub const K_LOOP_GRAINS: u32 = 9;
pub const K_REVERSE_GRAINS: u32 = 10;
pub const K_DENSITY_MODE: u32 = 11;
pub const K_DENSITY_DIV: u32 = 12;
pub const K_DENSITY_GRAINS: u32 = 13;
pub const K_LENGTH_MODE: u32 = 14;
pub const K_LENGTH_DIV: u32 = 15;
pub const K_LENGTH_PCT: u32 = 16;
pub const K_JUMP_START: u32 = 17;
pub const K_MAX_GRAINS: u32 = 18;
pub const K_SPAWN: u32 = 19;
pub const K_WIN_AMOUNT: u32 = 20;
pub const K_WIN_AMOUNT_RAND: u32 = 21;
pub const K_WIN_SKEW: u32 = 22;
pub const K_WIN_SKEW_RAND: u32 = 23;
/// Spectral mode's low and high frequency markers (0..1, log 20 Hz..20 kHz) and their Smooth edges.
pub const K_SPEC_LO: u32 = 24;
pub const K_SPEC_HI: u32 = 25;
pub const K_SPEC_SMOOTH: u32 = 26;

/// Longest edge fade, ms.
pub const MAX_EDGE_FADE_MS: f32 = 128.0;
/// Scan knob reach multipliers of the stored -2..2 value: +/-200 %, 400 %, 800 %.
pub const SCAN_RANGES: [f32; 3] = [1.0, 2.0, 4.0];
/// Grain pool per oscillator and voice.
pub const MAX_GRAIN_POOL: usize = 128;
pub const MAX_DENSITY_GRAINS: f32 = 64.0;
/// Grain length as a fraction of the spawn period: 1 % .. 800 %.
pub const MIN_LENGTH_PCT: f32 = 0.01;
pub const MAX_LENGTH_PCT: f32 = 8.0;

pub const DENSITY_FREE: u8 = 0;
pub const DENSITY_SYNC: u8 = 1;
pub const DENSITY_GRAINS: u8 = 2;
pub const LENGTH_FREE: u8 = 0;
pub const LENGTH_SYNC: u8 = 1;
pub const LENGTH_PERCENT: u8 = 2;
pub const SPAWN_TOGETHER: u8 = 0;
pub const SPAWN_EVEN: u8 = 1;
pub const SPAWN_EXP: u8 = 2;
pub const SPAWN_RANDOM: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SmpExtras {
    /// Loop crossfade, 0..1 of half the loop.
    pub xfade: f32,
    /// Fade in at the note start and out before a stop, ms.
    pub edge_fade_ms: f32,
    /// Loop markers are offsets from the start marker.
    pub relative: bool,
    /// The loop end follows the loop start at the knobs' distance.
    pub link: bool,
    /// Releasing the key leaves the loop and plays on to the end.
    pub exit_on_release: bool,
    pub scan_range: u8,
    /// Scan speed follows the played note against the root.
    pub scan_keytrack: bool,
    /// The region plays in `len_beats` at the host tempo.
    pub len_to_bpm: bool,
    pub len_beats: u8,
    /// Grain reads wrap inside the loop markers (with the loop crossfade).
    pub loop_grains: bool,
    pub reverse_grains: bool,
    pub density_mode: u8,
    pub density_div: u8,
    pub density_grains: f32,
    pub length_mode: u8,
    pub length_div: u8,
    pub length_pct: f32,
    /// A note starts with the grains it would hold after one grain length.
    pub jump_start: bool,
    pub max_grains: f32,
    pub spawn: u8,
    /// Window amount 0..1 (0 rectangular) and per-grain random reduction.
    pub win_amount: f32,
    pub win_amount_rand: f32,
    /// Window peak shift -1..1 and per-grain random.
    pub win_skew: f32,
    pub win_skew_rand: f32,
    /// Loop end minus loop start as the knobs set them (for `link`).
    pub link_len: f32,
    pub spec_lo: f32,
    pub spec_hi: f32,
    pub spec_smooth: bool,
}

impl Default for SmpExtras {
    fn default() -> Self {
        SmpExtras {
            xfade: 0.0,
            edge_fade_ms: 0.0,
            relative: false,
            link: false,
            exit_on_release: false,
            scan_range: 0,
            scan_keytrack: false,
            len_to_bpm: false,
            len_beats: 16,
            loop_grains: false,
            reverse_grains: false,
            density_mode: DENSITY_FREE,
            density_div: 5,
            density_grains: 4.0,
            length_mode: LENGTH_FREE,
            length_div: 5,
            length_pct: 1.0,
            jump_start: false,
            max_grains: 32.0,
            spawn: SPAWN_TOGETHER,
            win_amount: 1.0,
            win_amount_rand: 0.0,
            win_skew: 0.0,
            win_skew_rand: 0.0,
            link_len: 1.0,
            spec_lo: 0.0,
            spec_hi: 1.0,
            spec_smooth: false,
        }
    }
}

impl SmpExtras {
    pub fn set(&mut self, k: u32, v: f32) {
        let on = v >= 0.5;
        let div = (v.max(0.0) as u8).min(sync::SYNC_LAST as u8);
        match k {
            K_XFADE => self.xfade = v.clamp(0.0, 1.0),
            K_EDGE_FADE => self.edge_fade_ms = v.clamp(0.0, MAX_EDGE_FADE_MS),
            K_RELATIVE => self.relative = on,
            K_LINK => self.link = on,
            K_EXIT_ON_RELEASE => self.exit_on_release = on,
            K_SCAN_RANGE => self.scan_range = (v.max(0.0) as u8).min(SCAN_RANGES.len() as u8 - 1),
            K_SCAN_KEYTRACK => self.scan_keytrack = on,
            K_LEN_TO_BPM => self.len_to_bpm = on,
            K_LEN_BEATS => self.len_beats = div,
            K_LOOP_GRAINS => self.loop_grains = on,
            K_REVERSE_GRAINS => self.reverse_grains = on,
            K_DENSITY_MODE => self.density_mode = (v.max(0.0) as u8).min(DENSITY_GRAINS),
            K_DENSITY_DIV => self.density_div = div,
            K_DENSITY_GRAINS => self.density_grains = v.round().clamp(1.0, MAX_DENSITY_GRAINS),
            K_LENGTH_MODE => self.length_mode = (v.max(0.0) as u8).min(LENGTH_PERCENT),
            K_LENGTH_DIV => self.length_div = div,
            K_LENGTH_PCT => self.length_pct = v.clamp(MIN_LENGTH_PCT, MAX_LENGTH_PCT),
            K_JUMP_START => self.jump_start = on,
            K_MAX_GRAINS => self.max_grains = v.round().clamp(1.0, MAX_GRAIN_POOL as f32),
            K_SPAWN => self.spawn = (v.max(0.0) as u8).min(SPAWN_RANDOM),
            K_WIN_AMOUNT => self.win_amount = v.clamp(0.0, 1.0),
            K_WIN_AMOUNT_RAND => self.win_amount_rand = v.clamp(0.0, 1.0),
            K_WIN_SKEW => self.win_skew = v.clamp(-1.0, 1.0),
            K_WIN_SKEW_RAND => self.win_skew_rand = v.clamp(0.0, 1.0),
            K_SPEC_LO => self.spec_lo = v.clamp(0.0, 1.0),
            K_SPEC_HI => self.spec_hi = v.clamp(0.0, 1.0),
            K_SPEC_SMOOTH => self.spec_smooth = on,
            _ => {}
        }
    }

    pub fn get(&self, k: u32) -> f32 {
        let b = |x: bool| if x { 1.0 } else { 0.0 };
        match k {
            K_XFADE => self.xfade,
            K_EDGE_FADE => self.edge_fade_ms,
            K_RELATIVE => b(self.relative),
            K_LINK => b(self.link),
            K_EXIT_ON_RELEASE => b(self.exit_on_release),
            K_SCAN_RANGE => self.scan_range as f32,
            K_SCAN_KEYTRACK => b(self.scan_keytrack),
            K_LEN_TO_BPM => b(self.len_to_bpm),
            K_LEN_BEATS => self.len_beats as f32,
            K_LOOP_GRAINS => b(self.loop_grains),
            K_REVERSE_GRAINS => b(self.reverse_grains),
            K_DENSITY_MODE => self.density_mode as f32,
            K_DENSITY_DIV => self.density_div as f32,
            K_DENSITY_GRAINS => self.density_grains,
            K_LENGTH_MODE => self.length_mode as f32,
            K_LENGTH_DIV => self.length_div as f32,
            K_LENGTH_PCT => self.length_pct,
            K_JUMP_START => b(self.jump_start),
            K_MAX_GRAINS => self.max_grains,
            K_SPAWN => self.spawn as f32,
            K_WIN_AMOUNT => self.win_amount,
            K_WIN_AMOUNT_RAND => self.win_amount_rand,
            K_WIN_SKEW => self.win_skew,
            K_WIN_SKEW_RAND => self.win_skew_rand,
            K_SPEC_LO => self.spec_lo,
            K_SPEC_HI => self.spec_hi,
            K_SPEC_SMOOTH => b(self.spec_smooth),
            _ => 0.0,
        }
    }

    /// Gain of spectral mode's low / high frequency band at `hz`: a brick wall, or with Smooth the
    /// magnitude of a fourth-order Butterworth high pass at the low marker and low pass at the high one.
    #[inline]
    pub fn spec_band(&self, hz: f32) -> f32 {
        let (lo, hi) = (spec_hz(self.spec_lo), spec_hz(self.spec_hi));
        if self.spec_smooth {
            let (a, b) = ((lo / hz).powi(8), (hz / hi).powi(8));
            1.0 / ((1.0 + a) * (1.0 + b)).sqrt()
        } else if hz >= lo && hz <= hi {
            1.0
        } else {
            0.0
        }
    }

    /// Scan multiplier of the range menu.
    #[inline]
    pub fn scan_mult(&self) -> f32 {
        SCAN_RANGES[(self.scan_range as usize).min(SCAN_RANGES.len() - 1)]
    }
}

/// Frequency of a spectral band marker at `x` (0..1).
#[inline]
pub fn spec_hz(x: f32) -> f32 {
    20.0 * 1000.0_f32.powf(x.clamp(0.0, 1.0))
}

/// Parameter `id` -> (oscillator, k) when it is one of this block's knobs.
#[inline]
/// The continuous knob `k` as a matrix destination moves it, `None` for switches, menus and counts.
pub fn mod_field(x: &mut SmpExtras, k: u32) -> Option<&mut f32> {
    Some(match k {
        K_XFADE => &mut x.xfade,
        K_EDGE_FADE => &mut x.edge_fade_ms,
        K_LENGTH_PCT => &mut x.length_pct,
        K_WIN_AMOUNT => &mut x.win_amount,
        K_WIN_AMOUNT_RAND => &mut x.win_amount_rand,
        K_WIN_SKEW => &mut x.win_skew,
        K_WIN_SKEW_RAND => &mut x.win_skew_rand,
        K_SPEC_LO => &mut x.spec_lo,
        K_SPEC_HI => &mut x.spec_hi,
        _ => return None,
    })
}

/// Knob `k` is a matrix destination.
#[inline]
pub fn is_mod_key(k: u32) -> bool {
    matches!(
        k,
        K_XFADE
            | K_EDGE_FADE
            | K_LENGTH_PCT
            | K_WIN_AMOUNT
            | K_WIN_AMOUNT_RAND
            | K_WIN_SKEW
            | K_WIN_SKEW_RAND
            | K_SPEC_LO
            | K_SPEC_HI
    )
}

pub fn param_slot(id: u32) -> Option<(usize, u32)> {
    let off = id.checked_sub(PARAM_BASE)?;
    let (o, k) = ((off / PARAM_STRIDE) as usize, off % PARAM_STRIDE);
    (o < 3 && k < PARAMS).then_some((o, k))
}

/// Seconds a sync division lasts at `bpm`.
#[inline]
pub fn div_seconds(div: u8, bpm: f32) -> f32 {
    sync::sync_beats(div as f32) * sync::beat_ms(bpm) * 0.001
}

/// Grain window shaping: `u` (0..1 through the grain) moved so the peak sits at `0.5 + skew / 2`,
/// then the shape blended toward a rectangle as `amount` falls.
#[inline]
pub fn shape_window(window: impl Fn(f32) -> f32, u: f32, amount: f32, skew: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    let peak = (0.5 + 0.5 * skew).clamp(0.02, 0.98);
    let w = if (peak - 0.5).abs() < 1e-6 {
        u
    } else if u < peak {
        0.5 * u / peak
    } else {
        0.5 + 0.5 * (u - peak) / (1.0 - peak)
    };
    1.0 - amount + amount * window(w)
}

/// Spawn delay of unison voice `v` of `n` inside one spawn period (0..1 of it); `rand` 0..1.
#[inline]
pub fn spawn_offset(pattern: u8, v: usize, n: usize, rand: f32) -> f32 {
    if n <= 1 {
        return 0.0;
    }
    let x = v as f32 / n as f32;
    match pattern {
        SPAWN_EVEN => x,
        SPAWN_EXP => x.exp2() - 1.0,
        SPAWN_RANDOM => rand,
        _ => 0.0,
    }
}

/// Equal-power crossfade gains (fading out, fading in) at `t` 0..1.
#[inline]
pub fn xfade_gains(t: f32) -> (f32, f32) {
    let a = t.clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2;
    (a.cos(), a.sin())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knobs_round_trip_and_clamp() {
        let mut x = SmpExtras::default();
        for k in 0..PARAMS {
            let v = x.get(k);
            x.set(k, v);
            assert_eq!(x.get(k), v, "k {k}");
        }
        x.set(K_MAX_GRAINS, 1000.0);
        assert_eq!(x.max_grains, MAX_GRAIN_POOL as f32);
        x.set(K_SCAN_RANGE, 9.0);
        assert_eq!(x.scan_mult(), 4.0);
        assert_eq!(param_slot(PARAM_BASE + PARAM_STRIDE + 3), Some((1, 3)));
        assert_eq!(param_slot(PARAM_BASE + PARAMS), None);
        assert_eq!(param_slot(PARAM_END), Some((2, PARAMS - 1)));
    }

    #[test]
    fn window_amount_zero_is_rectangular_and_skew_moves_the_peak() {
        let hann = |u: f32| 0.5 - 0.5 * (std::f32::consts::TAU * u).cos();
        for u in [0.0, 0.1, 0.5, 0.99] {
            assert_eq!(shape_window(hann, u, 0.0, 0.0), 1.0);
            assert!((shape_window(hann, u, 1.0, 0.0) - hann(u)).abs() < 1e-6);
        }
        let peak = |skew: f32| {
            (0..=100)
                .map(|i| i as f32 / 100.0)
                .max_by(|a, b| shape_window(hann, *a, 1.0, skew).total_cmp(&shape_window(hann, *b, 1.0, skew)))
                .unwrap()
        };
        assert!((peak(0.0) - 0.5).abs() < 0.011);
        assert!((peak(-0.6) - 0.2).abs() < 0.011);
        assert!((peak(0.6) - 0.8).abs() < 0.011);
        assert_eq!(shape_window(hann, 0.0, 1.0, 0.6), 0.0);
    }

    #[test]
    fn spawn_patterns_spread_voices_over_the_period() {
        assert_eq!(spawn_offset(SPAWN_TOGETHER, 3, 4, 0.5), 0.0);
        assert_eq!(spawn_offset(SPAWN_EVEN, 2, 4, 0.0), 0.5);
        assert!((spawn_offset(SPAWN_EXP, 2, 4, 0.0) - (2f32.sqrt() - 1.0)).abs() < 1e-6);
        assert_eq!(spawn_offset(SPAWN_RANDOM, 1, 4, 0.3), 0.3);
    }
}
