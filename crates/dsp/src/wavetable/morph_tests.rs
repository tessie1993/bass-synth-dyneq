use super::morph::fill;
use super::*;
use crate::math::Rng;
use crate::osc::{OscParams, OscState, SampleLibrary};

const CYCLE: usize = 2048;
const SR: f32 = 48_000.0;
const MODES: [u32; 4] = [
    WT_MORPH_CROSSFADE,
    WT_MORPH_SPECTRAL,
    WT_MORPH_ZERO_FUND,
    WT_MORPH_ZERO_ALL,
];

/// `n` frames whose harmonics differ in magnitude and phase from frame to frame.
fn spectra(n: usize) -> Spectra {
    let mut s = Spectra::with_frames(n);
    s.harm = 40;
    for f in 0..n {
        for h in 1..=40 {
            let m = 1.0 / h as f64 * (1.0 + 0.3 * ((f * 7 + h * 3) % 5) as f64);
            let p = 0.9 * (f * 13 + h * 5) as f64;
            s.re[f * SPEC_BINS + h] = (m * p.cos()) as f32;
            s.im[f * SPEC_BINS + h] = (m * p.sin()) as f32;
        }
    }
    s
}

fn filled(src: &Spectra, n: usize, mode: u32) -> Spectra {
    let mut out = Spectra::with_frames(WT_MAX_FRAMES);
    fill(src, n, mode, &mut out);
    out
}

fn bin(s: &Spectra, f: usize, h: usize) -> (f64, f64) {
    (s.re[f * SPEC_BINS + h] as f64, s.im[f * SPEC_BINS + h] as f64)
}

fn mag(c: (f64, f64)) -> f64 {
    c.0.hypot(c.1)
}

#[test]
fn real_frames_are_spread_evenly_from_the_first_slot_to_the_last() {
    for n in 2..WT_MAX_FRAMES {
        assert_eq!(morph_slot(0, n), 0);
        assert_eq!(morph_slot(n - 1, n), WT_MAX_FRAMES - 1);
        for k in 1..n {
            assert!(morph_slot(k, n) > morph_slot(k - 1, n), "{n} frames, frame {k}");
        }
    }
    for k in 0..16 {
        assert_eq!(morph_slot(k, 16), 17 * k);
    }
}

#[test]
fn every_morph_puts_each_real_frame_exactly_on_its_slot() {
    let n = 5;
    let src = spectra(n);
    for mode in MODES {
        let out = filled(&src, n, mode);
        assert_eq!(out.harm, src.harm);
        for k in 0..n {
            let s = morph_slot(k, n);
            for h in 1..=40 {
                let (a, b) = (bin(&src, k, h), bin(&out, s, h));
                let zeroed = mode == WT_MORPH_ZERO_ALL || (mode == WT_MORPH_ZERO_FUND && h == 1);
                if zeroed {
                    assert_eq!(b.1, 0.0, "mode {mode} frame {k} harmonic {h}");
                    assert_eq!(b.0 as f32, mag(a) as f32, "mode {mode} frame {k} harmonic {h}");
                } else {
                    assert_eq!(b, a, "mode {mode} frame {k} harmonic {h}");
                }
            }
        }
    }
}

#[test]
fn a_crossfade_frame_half_way_between_two_real_frames_is_their_mean() {
    // Three frames sit at slots 0, 128 and 255: slot 64 is half way between the first two.
    let src = spectra(3);
    assert_eq!(morph_slot(1, 3), 128);
    let out = filled(&src, 3, WT_MORPH_CROSSFADE);
    for h in 1..=40 {
        let (a, b, m) = (bin(&src, 0, h), bin(&src, 1, h), bin(&out, 64, h));
        assert!((m.0 - 0.5 * (a.0 + b.0)).abs() < 1e-6, "harmonic {h}");
        assert!((m.1 - 0.5 * (a.1 + b.1)).abs() < 1e-6, "harmonic {h}");
    }
    // A quarter of the way, the weights are 3:1.
    let q = bin(&out, 32, 7);
    let (a, b) = (bin(&src, 0, 7), bin(&src, 1, 7));
    assert!((q.0 - (0.75 * a.0 + 0.25 * b.0)).abs() < 1e-6);
}

#[test]
fn a_spectral_frame_half_way_has_the_mean_magnitude_and_the_phase_half_way_the_short_way_round() {
    let mut src = Spectra::with_frames(3);
    src.harm = 3;
    let set = |s: &mut Spectra, f: usize, h: usize, m: f64, p: f64| {
        s.re[f * SPEC_BINS + h] = (m * p.cos()) as f32;
        s.im[f * SPEC_BINS + h] = (m * p.sin()) as f32;
    };
    set(&mut src, 0, 1, 1.0, 0.0);
    set(&mut src, 1, 1, 3.0, 3.0);
    // 3.0 to -3.0 rad: the short way crosses pi, so half way is pi, not 0.
    set(&mut src, 0, 2, 0.5, 3.0);
    set(&mut src, 1, 2, 0.5, -3.0);
    // A silent side takes the other's phase.
    set(&mut src, 0, 3, 0.0, 0.0);
    set(&mut src, 1, 3, 2.0, 1.0);
    let out = filled(&src, 3, WT_MORPH_SPECTRAL);
    let polar = |c: (f64, f64)| (mag(c), c.1.atan2(c.0));
    let (m1, p1) = polar(bin(&out, 64, 1));
    assert!((m1 - 2.0).abs() < 1e-5 && (p1 - 1.5).abs() < 1e-5, "{m1} {p1}");
    let (m2, p2) = polar(bin(&out, 64, 2));
    assert!((m2 - 0.5).abs() < 1e-5, "{m2}");
    assert!(std::f64::consts::PI - p2.abs() < 1e-5, "{p2}");
    let (m3, p3) = polar(bin(&out, 64, 3));
    assert!((m3 - 1.0).abs() < 1e-5 && (p3 - 1.0).abs() < 1e-5, "{m3} {p3}");
    // Crossfading the fundamental, nearly opposite in phase, loses about half its level instead.
    let cross = filled(&src, 3, WT_MORPH_CROSSFADE);
    assert!(mag(bin(&cross, 64, 1)) < 0.6 * m1);
}

#[test]
fn zero_phase_morphs_leave_no_phase_on_the_harmonics_they_zero() {
    let n = 4;
    let src = spectra(n);
    let fund = filled(&src, n, WT_MORPH_ZERO_FUND);
    let all = filled(&src, n, WT_MORPH_ZERO_ALL);
    for s in 0..WT_MAX_FRAMES {
        let (r, i) = bin(&fund, s, 1);
        assert!(i == 0.0 && r >= 0.0, "slot {s}: {r} {i}");
        for h in 1..=40 {
            let (r, i) = bin(&all, s, h);
            assert!(i == 0.0 && r >= 0.0, "slot {s} harmonic {h}: {r} {i}");
        }
    }
    // Above the fundamental the first variant keeps the frames' phases.
    let k = morph_slot(2, n);
    assert_eq!(bin(&fund, k, 2), bin(&src, 2, 2));
    // Its in-between harmonics still interpolate magnitudes.
    let mid = (morph_slot(1, n) + morph_slot(2, n)) / 2;
    let t = (mid - morph_slot(1, n)) as f64 / (morph_slot(2, n) - morph_slot(1, n)) as f64;
    let want = mag(bin(&src, 1, 5)) + t * (mag(bin(&src, 2, 5)) - mag(bin(&src, 1, 5)));
    assert!((mag(bin(&all, mid, 5)) - want).abs() < 1e-6);
}

fn sines(amps: &[f32]) -> Vec<f32> {
    (0..amps.len() * CYCLE)
        .map(|i| amps[i / CYCLE] * (TAU * (i % CYCLE) as f32 / CYCLE as f32).sin())
        .collect()
}

#[test]
fn a_morphed_table_holds_256_frames_with_its_own_frames_where_their_wt_pos_was() {
    let pcm = sines(&[1.0, 0.2, -0.6]);
    let t = SizedTable::build(&pcm, 3, CYCLE, WT_MORPH_CROSSFADE).unwrap();
    assert_eq!((t.frames, t.real, t.morph), (WT_MAX_FRAMES, 3, WT_MORPH_CROSSFADE));
    assert_eq!(t.data.len() * 2 + t.scale.len() * 4, sized_bytes(WT_MAX_FRAMES, t.harm));
    let bank = WavetableBank::from_sized("m", &t);
    assert_eq!(
        (bank.frames(), bank.real_frames(), bank.morph()),
        (256, 3, WT_MORPH_CROSSFADE)
    );
    for (k, a) in [1.0_f32, 0.2, -0.6].into_iter().enumerate() {
        let got = bank.sample(0.25, morph_slot(k, 3) as f32 / 255.0, 110.0, SR);
        assert!((got - PEAK_TARGET * a).abs() < 2e-3, "frame {k}: {got}");
    }
    // Slot 64 is the mean of the first two frames, and the WT POS knob steps onto it.
    let got = bank.sample(0.25, 64.0 / 255.0, 110.0, SR);
    assert!((got - PEAK_TARGET * 0.6).abs() < 2e-3, "{got}");
    // One frame, a full table or an unknown mode: no morph.
    for (frames, mode) in [(1usize, WT_MORPH_SPECTRAL), (3, WT_MORPHS)] {
        let t = SizedTable::build(&pcm, frames, CYCLE, mode).unwrap();
        assert_eq!((t.frames, t.morph), (frames, WT_MORPH_NONE));
    }
}

#[test]
fn a_spectral_morph_keeps_the_level_where_a_crossfade_cancels() {
    let pcm = sines(&[1.0, -1.0, 1.0]);
    let at_mid = |mode: u32| {
        let bank = WavetableBank::from_sized("m", &SizedTable::build(&pcm, 3, CYCLE, mode).unwrap());
        let cur = bank.cursor(64.0 / 255.0, 110.0 / SR);
        (0..64).fold(0.0_f32, |m, i| m.max(bank.read(&cur, i as f32 / 64.0).abs()))
    };
    assert!(at_mid(WT_MORPH_CROSSFADE) < 1e-3);
    assert!((at_mid(WT_MORPH_SPECTRAL) - PEAK_TARGET).abs() < 5e-3);
}

#[test]
fn the_engine_takes_a_morphed_table_only_as_build_makes_it() {
    let pcm = sines(&[1.0, 0.5, 0.25, 0.1]);
    let t = SizedTable::build(&pcm, 4, CYCLE, WT_MORPH_SPECTRAL).unwrap();
    let mut lib = WavetableLibrary::for_engine();
    assert_eq!(lib.set_user_sized(1, &t), SIZED_OK);
    let b = NUM_WT_BANKS + 1;
    assert_eq!(
        (lib.frames(b), lib.real_frames(b), lib.morph(b)),
        (256, 4, WT_MORPH_SPECTRAL)
    );
    assert_eq!(lib.sized_begin(1, 4, 1023, WT_MORPH_SPECTRAL, 4), SIZED_INVALID);
    assert_eq!(lib.sized_begin(1, 256, 1023, WT_MORPH_SPECTRAL, 256), SIZED_INVALID);
    assert_eq!(lib.sized_begin(1, 256, 1023, WT_MORPHS, 4), SIZED_INVALID);
    assert_eq!(lib.sized_begin(1, 40, 1023, WT_MORPH_NONE, 39), SIZED_INVALID);
    assert_eq!(lib.sized_begin(1, 40, 1023, WT_MORPH_NONE, 40), SIZED_OK);
    assert_eq!(
        (lib.frames(NUM_WT_BANKS), lib.morph(NUM_WT_BANKS)),
        (WT_FRAMES, WT_MORPH_NONE)
    );
}

/// One oscillator voice on `bank` at `wt_pos`, its WT POS smoothing flipped per `smooth(sample)`.
fn osc_run(lib: &WavetableLibrary, bank: usize, wt_pos: f32, len: usize, smooth: impl Fn(usize) -> bool) -> Vec<f32> {
    let samples = SampleLibrary::new();
    let mut rng = Rng::new(1);
    let mut p = OscParams {
        bank,
        wt_pos,
        spread: 0.0,
        phase: 0.0,
        phase_rand: 0.0,
        level: 1.0,
        ..Default::default()
    };
    let mut osc = OscState::new();
    osc.note_on(&p, &mut rng, false);
    (0..len)
        .map(|i| {
            p.wt_smooth = smooth(i);
            osc.process_sample(&p, 110.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, lib, &samples, SR, &mut rng)
                .0
        })
        .collect()
}

#[test]
fn flipping_wt_pos_smoothing_under_a_held_note_glides_without_a_click() {
    // Frames a sine and its negative, WT POS 30% of the way: stepped plays the sine, smooth plays
    // 0.4 of it, so a hard switch would jump by up to 0.6 of full level.
    let mut lib = WavetableLibrary::new();
    let t = SizedTable::build(&sines(&[1.0, -1.0]), 2, CYCLE, WT_MORPH_NONE).unwrap();
    assert_eq!(lib.set_user_sized(1, &t), SIZED_OK);
    let bank = NUM_WT_BANKS + 1;
    let inc = 110.0 / SR;
    let fade = (WT_SMOOTH_S * SR).round();
    let (on_at, off_at, len) = (4800, 9600, 14_400);
    let out = osc_run(&lib, bank, 0.3, len, |i| (on_at..off_at).contains(&i));
    let steady = osc_run(&lib, bank, 0.3, on_at, |_| false);
    let g = steady.iter().fold(0.0_f32, |m, v| m.max(v.abs())) / PEAK_TARGET;
    assert!((0.5..2.0).contains(&g), "oscillator gain {g}");
    let bound = g * PEAK_TARGET * (TAU * inc + 2.0 / fade) + 1e-4;
    let worst = out.windows(2).fold(0.0_f32, |m, w| m.max((w[1] - w[0]).abs()));
    assert!(worst <= bound, "step {worst} against {bound}");
    let peak = |a: usize, b: usize| out[a..b].iter().fold(0.0_f32, |m, v| m.max(v.abs()));
    let settled = fade as usize + 600;
    assert!((peak(on_at + settled, off_at) / (g * PEAK_TARGET) - 0.4).abs() < 5e-3);
    assert!((peak(off_at + settled, len) / (g * PEAK_TARGET) - 1.0).abs() < 5e-3);
    assert!(0.6 * g * PEAK_TARGET > 10.0 * bound);
}

#[test]
fn the_factory_banks_read_the_same_with_wt_pos_smoothing_on_or_off() {
    let lib = WavetableLibrary::new();
    for b in 0..NUM_WT_BANKS {
        let bank = lib.bank(b);
        assert_eq!((bank.interp(), bank.frames()), (FrameInterp::Cubic, WT_FRAMES));
        for inc in [1e-3_f32, 0.011, 0.07] {
            for pos in [0.0_f32, 0.13, 0.5, 0.71, 1.0] {
                let (a, c) = (bank.cursor(pos, inc), bank.cursor_smooth(pos, inc, 1.0));
                for i in 0..61 {
                    let ph = i as f32 / 61.0;
                    assert_eq!(bank.read(&a, ph).to_bits(), bank.read(&c, ph).to_bits());
                }
            }
        }
        let off = osc_run(&lib, b, 0.37, 2400, |_| false);
        let on = osc_run(&lib, b, 0.37, 2400, |_| true);
        assert!(off.iter().zip(&on).all(|(x, y)| x.to_bits() == y.to_bits()), "bank {b}");
    }
}
