use super::kernel::{ConvKernel, HEAD, LEVELS, MAX_TAPS, OFFSETS, SIZES};
use super::prepare::{self, Shape};
use super::rt::Convolver;
use super::*;
use crate::fx::mix::dry_wet;
use std::sync::Arc;

const SR: f32 = 48_000.0;

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0
    }
}

fn noise(n: usize, seed: u64, amp: f32) -> Vec<f32> {
    let mut r = Lcg(seed);
    (0..n).map(|_| r.next() * amp).collect()
}

fn impulse_at(d: usize) -> Vec<f32> {
    let mut h = vec![0.0; d + 1];
    h[d] = 1.0;
    h
}

fn convolver(ir: &[Vec<f32>]) -> Convolver {
    let mut c = Convolver::new(SR);
    c.install(Arc::new(ConvKernel::from_ir(ir)));
    c
}

fn run(c: &mut Convolver, l: &[f32], r: &[f32]) -> (Vec<f32>, Vec<f32>) {
    l.iter().zip(r).map(|(&a, &b)| c.process(a, b)).unzip()
}

#[test]
fn a_unit_impulse_passes_the_input_through_bit_for_bit() {
    let mut c = convolver(&[vec![1.0]]);
    let (l, r) = (noise(20_000, 1, 0.8), noise(20_000, 2, 0.8));
    let (ol, or) = run(&mut c, &l, &r);
    assert_eq!(ol, l);
    assert_eq!(or, r);
}

#[test]
fn a_delayed_impulse_is_a_pure_delay_from_the_first_sample_at_every_level() {
    let n = 60_000;
    let x = noise(n, 3, 0.9);
    let mut delays = vec![
        0usize, 1, 31, 32, 33, 100, 255, 256, 1000, 1024, 4095, 4096, 16_383, 16_384, 30_000,
    ];
    delays.extend(OFFSETS.iter().map(|o| o + 7));
    for d in delays {
        let mut c = convolver(&[impulse_at(d)]);
        let (y, _) = run(&mut c, &x, &x);
        for i in 0..n {
            let want = if i >= d { x[i - d] } else { 0.0 };
            // Taps past the head go through f32 FFTs: rounding stays below 5e-5 of full scale.
            let tol = if d < HEAD { 0.0 } else { 5e-5 };
            assert!(
                (y[i] - want).abs() <= tol,
                "delay {d}: sample {i} is {} not {want}",
                y[i]
            );
        }
    }
}

#[test]
fn output_matches_direct_form_convolution_of_a_random_stereo_impulse() {
    // 20 000 taps reach the fourth level; the reference is computed in f64 tap by tap.
    let taps = 20_000;
    let ir = vec![noise(taps, 4, 0.02), noise(taps, 5, 0.02)];
    let n = 24_000;
    let (l, r) = (noise(n, 6, 0.5), noise(n, 7, 0.5));
    let mut c = convolver(&ir);
    let (ol, or) = run(&mut c, &l, &r);
    let mut worst = 0.0_f64;
    for (x, ir, y) in [(&l, &ir[0], &ol), (&r, &ir[1], &or)] {
        for i in (0..n).step_by(7) {
            let mut acc = 0.0_f64;
            for k in 0..=i.min(taps - 1) {
                acc += ir[k] as f64 * x[i - k] as f64;
            }
            worst = worst.max((y[i] as f64 - acc).abs());
        }
    }
    // Stated tolerance: 1e-4 absolute (about -86 dB below the 0.5 RMS output; f32 FFT rounding).
    assert!(worst < 1e-4, "largest error {worst}");
}

#[test]
fn a_mono_impulse_convolves_each_side_with_itself_and_a_stereo_one_keeps_sides_apart() {
    let x = noise(5000, 8, 0.5);
    let zero = vec![0.0; 5000];
    let mut mono = convolver(&[impulse_at(40)]);
    let (_, r) = run(&mut mono, &zero, &x);
    assert!((r[1040] - x[1000]).abs() < 1e-5);
    let mut st = convolver(&[impulse_at(10), impulse_at(500)]);
    let (l, r) = run(&mut st, &x, &x);
    assert!((l[2010] - x[2000]).abs() < 1e-5 && (r[2500] - x[2000]).abs() < 1e-5);
    // Both sides share one complex FFT: only rounding (far below -100 dB) crosses over.
    let (l, _) = run(&mut convolver(&[impulse_at(10), impulse_at(500)]), &zero, &x);
    assert!(
        l.iter().all(|v| v.abs() < 1e-5),
        "the right input does not reach the left output"
    );
}

/// Ops and butterflies of each 128-frame block.
fn block_work(c: &mut Convolver, blocks: usize, seed: u64) -> Vec<(u64, u64)> {
    let x = noise(128 * blocks, seed, 0.5);
    let mut out = Vec::new();
    for b in 0..blocks {
        let w0 = c.state().unwrap().work;
        for i in 0..128 {
            let s = x[b * 128 + i];
            c.process(s, -s);
        }
        let w1 = c.state().unwrap().work;
        out.push((w1.ops - w0.ops, w1.butterflies - w0.butterflies));
    }
    out
}

#[test]
fn every_audio_block_does_the_same_bounded_work_and_no_large_fft_lands_in_one_block() {
    let ir = vec![noise(MAX_TAPS, 9, 0.01), noise(MAX_TAPS, 10, 0.01)];
    let mut c = convolver(&ir);
    // Five periods of the largest level.
    let blocks = 5 * SIZES[LEVELS - 1] / 128;
    let w = block_work(&mut c, blocks, 11);
    let ops: Vec<u64> = w.iter().map(|w| w.0).collect();
    let mean = ops.iter().sum::<u64>() as f64 / ops.len() as f64;
    let max = *ops.iter().max().unwrap() as f64;
    assert!(max <= 1.05 * mean, "busiest block {max} ops, mean {mean}");
    // FFT work per block as transforms: each level runs a forward and an inverse transform of
    // twice its partition per period, spread over the blocks of that period.
    let bfly = |m: usize| m / 2 * m.trailing_zeros() as usize;
    let per_block: f64 = (0..LEVELS)
        .map(|l| 2.0 * bfly(2 * SIZES[l]) as f64 * 128.0 / SIZES[l] as f64)
        .sum();
    let largest = bfly(2 * SIZES[LEVELS - 1]) as f64;
    for (b, &(_, bf)) in w.iter().enumerate() {
        assert!(
            (bf as f64) < 2.5 * per_block,
            "block {b}: {bf} butterflies, steady share {per_block}"
        );
        assert!((bf as f64) < largest / 3.0, "block {b} would hold a large transform");
    }
    let total: u64 = w.iter().map(|w| w.1).sum();
    let expect = per_block * blocks as f64;
    assert!(
        (total as f64 - expect).abs() < 0.05 * expect,
        "{total} butterflies over the run, {expect} expected"
    );
}

fn second_difference_peak(y: &[f32]) -> f32 {
    y.windows(3)
        .map(|w| (w[2] - 2.0 * w[1] + w[0]).abs())
        .fold(0.0, f32::max)
}

#[test]
fn swapping_the_impulse_during_sound_crossfades_without_a_click() {
    let shape = Shape::default();
    let (a, _) = builtin_kernel(builtin::ROOM, SR, &shape);
    let (b, _) = builtin_kernel(builtin::HALL, SR, &Shape { size: 1.7, ..shape });
    let n = 90_000;
    let x: Vec<f32> = (0..n)
        .map(|i| 0.5 * (std::f32::consts::TAU * 220.0 * i as f32 / SR).sin())
        .collect();
    let render = |ks: &[&Arc<ConvKernel>], at: usize| -> Vec<f32> {
        let mut c = Convolver::new(SR);
        c.install(ks[0].clone());
        let mut y = Vec::with_capacity(n);
        for (i, &s) in x.iter().enumerate() {
            if i == at && ks.len() > 1 {
                c.install(ks[1].clone());
            }
            y.push(c.process(s, s).0);
        }
        y
    };
    let swap_at = 40_000;
    let ya = render(&[&a], 0);
    let yb = render(&[&b], 0);
    let ys = render(&[&a, &b], swap_at);
    let steady = second_difference_peak(&ya[swap_at..]).max(second_difference_peak(&yb[swap_at..]));
    let around = second_difference_peak(&ys[swap_at - 100..]);
    // A raised-cosine crossfade of two smooth signals adds at most 4 g' / w of the steady second difference
    // (g' <= pi/4800 per sample, w = 0.029 rad per sample here: 9 %), and no kink at either end where a
    // linear fade would add |b - a| / 2400; a step would add the signal itself.
    assert!(
        around <= 1.15 * steady,
        "second difference {around} around the swap, {steady} without one"
    );
    // Before the swap it is A alone, at the end B alone, between them a mix of the two.
    assert!(ys[..swap_at].iter().zip(&ya).all(|(s, a)| (s - a).abs() < 1e-6));
    assert!(ys[n - 1000..]
        .iter()
        .zip(&yb[n - 1000..])
        .all(|(s, b)| (s - b).abs() < 1e-4));
    for i in swap_at..n {
        let (lo, hi) = (ya[i].min(yb[i]), ya[i].max(yb[i]));
        assert!(
            ys[i] >= lo - 1e-4 && ys[i] <= hi + 1e-4,
            "sample {i} leaves the crossfade"
        );
    }
}

#[test]
fn a_new_impulse_in_silence_takes_over_at_once() {
    let mut c = convolver(&[impulse_at(5)]);
    let zero = vec![0.0; 200];
    run(&mut c, &zero, &zero);
    c.install(Arc::new(ConvKernel::from_ir(&[impulse_at(9)])));
    // The hand-over happens at the next tick of the convolver, still in silence.
    run(&mut c, &zero[..HEAD], &zero[..HEAD]);
    let x = noise(300, 12, 0.5);
    let (y, _) = run(&mut c, &x, &x);
    assert!((y[109] - x[100]).abs() < 1e-7);
    assert!(!c.state().unwrap().swapping());
}

fn module_rack(mix: f32, gain_db: f32) -> (crate::fx::FxRack, crate::fx::FxParams) {
    use crate::fx::*;
    let mut p = FxParams::default();
    p.dist_enabled = false;
    p.hyper_enabled = false;
    p.ott_enabled = false;
    p.mono_below_hz = 20.0;
    p.set_x2(X2_IN_CONV, 1.0);
    p.set_x2(X2_CONV + C_MIX, mix);
    p.set_x2(X2_CONV + C_GAIN, gain_db);
    let mut rack = FxRack::new(SR);
    rack.conv_install(Arc::new(ConvKernel::from_ir(&[impulse_at(100)])));
    (rack, p)
}

#[test]
fn mix_follows_the_rack_dry_wet_law() {
    let x = noise(3000, 13, 0.5);
    for mix in [0.0, 0.3, 1.0] {
        let (mut rack, p) = module_rack(mix, -6.0);
        let g = 10.0_f32.powf(-6.0 / 20.0);
        for (i, &s) in x.iter().enumerate() {
            let (l, _) = rack.process_sample(s, s, &p, 0.0);
            let wet = if i >= 100 { x[i - 100] * g } else { 0.0 };
            assert!((l - dry_wet(s, wet, mix)).abs() < 1e-5, "mix {mix} sample {i}");
        }
    }
}

#[test]
fn pre_delay_offsets_the_impulse_and_moves_without_a_step() {
    use crate::fx::*;
    let (mut rack, mut p) = module_rack(1.0, 0.0);
    p.set_x2(X2_CONV + C_PRE, 10.0);
    let x = noise(4000, 14, 0.5);
    let y: Vec<f32> = x.iter().map(|&s| rack.process_sample(s, s, &p, 0.0).0).collect();
    for i in 580..4000 {
        assert!(
            (y[i] - x[i - 580]).abs() < 1e-5,
            "10 ms = 480 samples before the 100-sample impulse"
        );
    }
    let (mut rack, mut p) = module_rack(1.0, 0.0);
    let sine: Vec<f32> = (0..20_000)
        .map(|i| 0.5 * (std::f32::consts::TAU * 300.0 * i as f32 / SR).sin())
        .collect();
    let mut y = Vec::new();
    for (i, &s) in sine.iter().enumerate() {
        if i == 8000 {
            p.set_x2(X2_CONV + C_PRE, 3.3);
        }
        y.push(rack.process_sample(s, s, &p, 0.0).0);
    }
    let steady = second_difference_peak(&y[1000..7000]);
    // The 10 ms crossfade between the two taps adds at most 4 a' / w = 21 % here (see the swap test).
    assert!(second_difference_peak(&y[7000..]) <= 1.3 * steady);
}

#[test]
fn tone_at_zero_is_transparent_and_either_side_filters() {
    use crate::fx::*;
    let gain_at = |tone: f32, hz: f32| {
        let (mut rack, mut p) = module_rack(1.0, 0.0);
        p.set_x2(X2_CONV + C_TONE, tone);
        let mut peak = 0.0_f32;
        for i in 0..24_000 {
            let s = 0.25 * (std::f32::consts::TAU * hz * i as f32 / SR).sin();
            let (l, _) = rack.process_sample(s, s, &p, 0.0);
            if i > 12_000 {
                peak = peak.max(l.abs());
            }
        }
        peak / 0.25
    };
    assert!((gain_at(0.0, 5000.0) - 1.0).abs() < 1e-3);
    assert!(gain_at(-1.0, 5000.0) < 0.01, "dark end cuts highs");
    assert!(gain_at(-1.0, 60.0) > 0.9);
    assert!(gain_at(1.0, 100.0) < 0.05, "bright end cuts lows");
    assert!(gain_at(1.0, 8000.0) > 0.9);
}

#[test]
fn preparation_keeps_an_impulse_exact_and_normalises_energy() {
    let (ir, rep) = prepare::prepare(&[impulse_at(37)], SR, SR, &Shape::default());
    assert_eq!(ir, vec![impulse_at(37)]);
    assert_eq!(rep.gain_db, 0.0);
    let quiet = noise(24_000, 15, 0.05);
    let loud: Vec<f32> = noise(96_000, 16, 0.9)
        .iter()
        .enumerate()
        .map(|(i, v)| v * (-(i as f32) / 30_000.0).exp())
        .collect();
    let x = noise(150_000, 17, 0.3);
    let rms = |v: &[f32]| (v.iter().map(|s| s * s).sum::<f32>() / v.len() as f32).sqrt();
    let level = |src: &[f32]| {
        let (ir, _) = prepare::prepare(&[src.to_vec()], SR, SR, &Shape::default());
        let mut c = convolver(&ir);
        let (y, _) = run(&mut c, &x, &x);
        20.0 * (rms(&y[100_000..]) / rms(&x[100_000..])).log10()
    };
    let (a, b) = (level(&quiet), level(&loud));
    assert!(
        a.abs() < 0.5 && b.abs() < 0.5,
        "white noise keeps its level: {a} dB, {b} dB"
    );
}

#[test]
fn the_length_cap_cuts_and_reports_it() {
    let long = noise((6.0 * SR) as usize, 18, 0.3);
    let (ir, rep) = prepare::prepare(&[long.clone(), long], SR, SR, &Shape::default());
    assert_eq!(ir.len(), 1, "identical sides are kept once");
    assert_eq!(ir[0].len(), (prepare::MAX_SECONDS * SR) as usize);
    assert!((rep.seconds - prepare::MAX_SECONDS).abs() < 1e-3);
    assert!((rep.cut_from_s.unwrap() - 6.0).abs() < 1e-3);
    assert_eq!(prepare::max_taps(96_000.0), MAX_TAPS);
}

#[test]
fn size_stretches_and_contracts_the_impulse_and_the_rate_is_converted() {
    let src = noise(10_000, 19, 0.5);
    let len = |rate: f32, size: f32| {
        prepare::prepare(
            &[src.clone()],
            rate,
            SR,
            &Shape {
                size,
                ..Shape::default()
            },
        )
        .0[0]
            .len()
    };
    assert!((len(SR, 2.0) as i64 - 20_000).abs() <= 2);
    assert!((len(SR, 0.5) as i64 - 5_000).abs() <= 2);
    assert!((len(24_000.0, 1.0) as i64 - 20_000).abs() <= 2);
}

fn magnitude(h: &[f32], n: usize) -> Vec<f32> {
    let plan = fft::Plan::new(n);
    let (mut re, mut im) = (vec![0.0; n], vec![0.0; n]);
    re[..h.len()].copy_from_slice(h);
    plan.transform(&mut re, &mut im, false);
    re.iter().zip(&im).map(|(a, b)| (a * a + b * b).sqrt()).collect()
}

#[test]
fn minimum_phase_keeps_the_magnitude_and_moves_the_energy_to_the_front() {
    let src: Vec<f32> = (0..2000)
        .map(|i| {
            if i < 300 {
                0.0
            } else {
                (i as f32 * 0.37).sin() * (-(i as f32 - 300.0) / 300.0).exp()
            }
        })
        .collect();
    let mp = prepare::minimum_phase(&src);
    let (a, b) = (magnitude(&src, 8192), magnitude(&mp, 8192));
    let peak = a.iter().fold(0.0_f32, |m, v| m.max(*v));
    for k in 0..4096 {
        if a[k] > 0.01 * peak {
            assert!(
                (20.0 * (b[k] / a[k]).log10()).abs() < 0.5,
                "bin {k}: {} vs {}",
                b[k],
                a[k]
            );
        }
    }
    let first = |h: &[f32]| {
        h.iter()
            .position(|v| v.abs() > 0.05 * h.iter().fold(0.0_f32, |m, v| m.max(v.abs())))
            .unwrap()
    };
    assert!(
        first(&mp) < 10 && first(&src) >= 300,
        "the pre-delay and echo before the energy are gone"
    );
    let (mp_imp, _) = prepare::prepare(
        &[impulse_at(500)],
        SR,
        SR,
        &Shape {
            min_phase: true,
            ..Shape::default()
        },
    );
    assert!(
        (mp_imp[0][0].abs() - 1.0).abs() < 1e-3,
        "a delayed impulse becomes an impulse at 0"
    );
}

fn energy(h: &[f32]) -> f32 {
    h.iter().map(|v| v * v).sum()
}

#[test]
fn attack_fades_in_decay_shortens_and_damp_shortens_the_highs() {
    let src = noise(48_000, 20, 0.5);
    let shaped = |shape: Shape| prepare::prepare(&[src.clone()], SR, SR, &shape).0.remove(0);
    let plain = shaped(Shape::default());
    let att = shaped(Shape {
        attack: 0.5,
        ..Shape::default()
    });
    assert_eq!(att[0], 0.0);
    assert!(energy(&att[..12_000]) < 0.2 * energy(&att[24_000..36_000]));
    let short = shaped(Shape {
        decay: 0.3,
        ..Shape::default()
    });
    let tail = |h: &[f32]| energy(&h[h.len().min(24_000)..]) / energy(h);
    assert!(
        tail(&short) < 0.05 * tail(&plain),
        "{} vs {}",
        tail(&short),
        tail(&plain)
    );
    let damp = shaped(Shape {
        damp: 1.0,
        ..Shape::default()
    });
    let hf_share = |h: &[f32]| {
        let late = &h[30_000..30_000 + 8192];
        let m = magnitude(late, 8192);
        let hf: f32 = m[(6000 * 8192 / 48_000)..4096].iter().map(|v| v * v).sum();
        let all: f32 = m[1..4096].iter().map(|v| v * v).sum();
        hf / all
    };
    assert!(
        hf_share(&damp) < 0.1 * hf_share(&plain),
        "{} vs {}",
        hf_share(&damp),
        hf_share(&plain)
    );
}

#[test]
fn kernels_reach_every_level_and_a_short_one_skips_the_large_ones() {
    let k = ConvKernel::from_ir(&[noise(MAX_TAPS, 21, 0.1)]);
    assert!(k.parts.iter().all(|&p| p > 0));
    let k = ConvKernel::from_ir(&[noise(300, 22, 0.1)]);
    assert_eq!(k.parts, [7, 1, 0, 0, 0]);
    // A full stereo kernel is 3.15 MB; the convolver's own buffers about 4.3 MB.
    let full = ConvKernel::from_ir(&[noise(MAX_TAPS, 23, 0.1), noise(MAX_TAPS, 24, 0.1)]);
    assert!((full.floats() * 4) as f32 / 1e6 < 3.2);
    assert!((super::rt::ConvState::bytes() as f32 / 1e6) < 4.5);
}
