use super::*;
use crate::BassSynthEngine;

const SR: f32 = 48_000.0;
const BLOCK: usize = 128;

struct Take {
    held_l: Vec<f32>,
    held_r: Vec<f32>,
    tail: Vec<f32>,
}

fn is_mono(p: &FactoryPreset) -> bool {
    p.params.iter().any(|&(id, v)| id == MONO && v >= 0.5)
}

fn long_release(p: &FactoryPreset) -> bool {
    p.params.iter().any(|&(id, v)| id == E1 + REL && v > 1000.0)
}

fn test_note(p: &FactoryPreset) -> u8 {
    if is_mono(p) { 36 } else { 48 }
}

fn render_take(idx: usize, set: &[(u32, f32)]) -> Take {
    render_for(idx, set, 2, 4)
}

fn render_for(idx: usize, set: &[(u32, f32)], held_s: usize, tail_s: usize) -> Take {
    let p = load_preset(idx);
    let mut e = BassSynthEngine::new(SR);
    e.apply_preset(idx);
    for &(id, v) in set {
        e.set_param(id, v);
    }
    let note = test_note(p);
    e.note_on(note, 0.8);
    let (mut l, mut r) = ([0.0_f32; BLOCK], [0.0_f32; BLOCK]);
    let (mut held_l, mut held_r, mut tail) = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..(held_s * SR as usize / BLOCK) {
        e.process_block(&mut l, &mut r);
        held_l.extend_from_slice(&l);
        held_r.extend_from_slice(&r);
    }
    e.note_off(note);
    for _ in 0..(tail_s * SR as usize / BLOCK) {
        e.process_block(&mut l, &mut r);
        tail.extend(l.iter().zip(&r).map(|(a, b)| 0.5 * (a + b)));
    }
    Take { held_l, held_r, tail }
}

fn db(x: f32) -> f32 {
    20.0 * x.max(1e-9).log10()
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| (v * v) as f64).sum::<f64>() / x.len().max(1) as f64).sqrt() as f32
}

/// Same measure as the bank's gain-match test: loudest 100 ms window, averaged over C2 and C3.
fn bank_loudness(p: &FactoryPreset) -> f32 {
    let mut acc = 0.0;
    for note in [36u8, 48] {
        let mut e = BassSynthEngine::new(SR);
        e.apply_factory(p);
        e.note_on(note, 0.8);
        let (mut l, mut r) = (vec![0.0_f32; 256], vec![0.0_f32; 256]);
        let mut out = Vec::new();
        for _ in 0..(SR as usize / 256) {
            e.process_block(&mut l, &mut r);
            out.extend(l.iter().zip(&r).map(|(a, b)| 0.5 * (a + b)));
        }
        acc += db(out.chunks(4800).map(rms).fold(0.0, f32::max));
    }
    0.5 * acc
}

fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -core::f32::consts::TAU / len as f32;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (s, c) = (ang * k as f32).sin_cos();
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
            }
        }
        len <<= 1;
    }
}

/// Average power spectrum (2048-point frames, Hann) over `x`.
fn spectrum(x: &[f32]) -> Vec<f32> {
    const N: usize = 2048;
    let mut acc = vec![0.0_f32; N / 2];
    let mut frames = 0;
    let mut start = 0;
    while start + N <= x.len() {
        let mut re: Vec<f32> = (0..N)
            .map(|i| x[start + i] * (0.5 - 0.5 * (core::f32::consts::TAU * i as f32 / N as f32).cos()))
            .collect();
        let mut im = vec![0.0_f32; N];
        fft(&mut re, &mut im);
        for k in 0..N / 2 {
            acc[k] += re[k] * re[k] + im[k] * im[k];
        }
        frames += 1;
        start += N;
    }
    acc.iter_mut().for_each(|v| *v /= frames.max(1) as f32);
    acc
}

fn centroid_hz(spec: &[f32]) -> f32 {
    let bin = SR / (2.0 * spec.len() as f32);
    let (mut num, mut den) = (0.0_f64, 0.0_f64);
    for (k, &p) in spec.iter().enumerate().skip(1) {
        num += (k as f32 * bin) as f64 * p as f64;
        den += p as f64;
    }
    (num / den.max(1e-30)) as f32
}

/// Timbre and envelope fingerprint: log centroid, octave-band balance, level contour.
fn features(t: &Take) -> Vec<f32> {
    let mid: Vec<f32> = t.held_l.iter().zip(&t.held_r).map(|(a, b)| 0.5 * (a + b)).collect();
    let spec = spectrum(&mid);
    let mut f = vec![centroid_hz(&spec).max(20.0).log2()];
    let bin = SR / (2.0 * spec.len() as f32);
    let total: f32 = spec.iter().sum::<f32>().max(1e-20);
    let mut lo = 20.0_f32;
    while lo < 12_000.0 {
        let e: f32 = spec.iter().enumerate().filter(|(k, _)| (*k as f32 * bin) >= lo && (*k as f32 * bin) < 2.0 * lo).map(|(_, &p)| p).sum();
        f.push((10.0 * (e / total).max(1e-6).log10()) / 10.0);
        lo *= 2.0;
    }
    let top = rms(&mid).max(1e-9);
    for seg in mid.chunks(mid.len() / 8) {
        f.push(db(rms(seg) / top) / 20.0);
    }
    f
}

fn dist(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| (x - y) * (x - y)).sum::<f32>().sqrt()
}

fn new_presets() -> core::ops::Range<usize> {
    0..NUM_PRESETS
}

/// The level the bank is matched to: the median of the patches the engine goldens were recorded on.
fn reference_loudness() -> f32 {
    let mut bank: Vec<f32> = legacy::LEGACY.iter().map(bank_loudness).collect();
    bank.sort_by(f32::total_cmp);
    bank[bank.len() / 2]
}

fn macros_routed(p: &FactoryPreset) -> Vec<(u32, S)> {
    let ids = [S::Macro1, S::Macro2, S::Macro3, S::Macro4, S::Macro5, S::Macro6, S::Macro7, S::Macro8];
    let mut out = Vec::new();
    for (k, src) in ids.iter().enumerate() {
        if p.mods.iter().any(|m| m.src == *src && m.amt.abs() > 1e-3 && crate::modulation::is_mod_dest(m.dest)) {
            out.push((10 + k as u32, *src));
        }
    }
    out
}

#[test]
fn new_presets_render_clean_level_matched_and_end() {
    let median = reference_loudness();
    let (mut errs, mut table) = (Vec::new(), Vec::new());
    for idx in new_presets() {
        let p = load_preset(idx);
        let t = render_take(idx, &[]);
        let all = t.held_l.iter().chain(&t.held_r).chain(&t.tail);
        let mut peak = 0.0_f32;
        for &v in all {
            if !v.is_finite() {
                errs.push(format!("{} produced a non-finite sample", p.name));
                break;
            }
            peak = peak.max(v.abs());
        }
        let pk = db(peak);
        if !(pk > -12.0 && pk < -0.3) {
            errs.push(format!("{}: peak {pk:.2} dBFS", p.name));
        }
        let dc = t.held_l.iter().chain(&t.held_r).map(|&v| v as f64).sum::<f64>() / (2 * t.held_l.len()) as f64;
        if !(db(dc.abs() as f32) < -40.0) {
            errs.push(format!("{}: DC {dc:.5}", p.name));
        }
        if !(rms(&t.held_l) > 1e-3) {
            errs.push(format!("{} is silent", p.name));
        }
        if !long_release(p) {
            let end = &t.tail[t.tail.len() - 4800..];
            if !(db(rms(end)) < -60.0) {
            errs.push(format!("{}: {:.1} dB RMS 4 s after note-off", p.name, db(rms(end))));
        }
        }
        let l = bank_loudness(p);
        let upper = if pk - l < 4.5 { 3.0 } else { 2.0 };
        if !(l - median <= upper && median - l <= 2.0) {
            errs.push(format!("{}: {l:.2} dB vs bank median {median:.2} dB", p.name));
        }
        table.push(format!(
            "LEVEL|{idx}|{}|peak {pk:.2}|loud {l:.2}|delta {:+.2}|window -2.00..+{upper:.2}|crest {:.2}|ref {median:.2}",
            p.name,
            l - median,
            pk - l
        ));
    }
    assert!(errs.is_empty(), "{}\n{}", errs.join("\n"), table.join("\n"));
}

#[test]
fn new_presets_differ_within_their_category() {
    let feats: Vec<(usize, Vec<f32>)> = new_presets().map(|i| (i, features(&render_take(i, &[])))).collect();
    eprintln!("CK1 {:x}", feats.iter().flat_map(|(_, f)| f.iter()).fold(0xcbf29ce484222325u64, |h, v| (h ^ v.to_bits() as u64).wrapping_mul(0x100000001b3)));
    let mut errs = Vec::new();
    for (a, fa) in &feats {
        for (b, fb) in &feats {
            if a < b && preset_category(*a) == preset_category(*b) {
                let d = dist(fa, fb);
                if !(d > 0.6) {
                    errs.push(format!("{} and {} are too close: {d:.2}", preset_name(*a), preset_name(*b)));
                }
            }
        }
    }
    assert!(errs.is_empty(), "{}", errs.join("\n"));
}

#[test]
fn new_presets_have_at_least_two_live_macros() {
    for idx in new_presets() {
        let p = load_preset(idx);
        let routed = macros_routed(p);
        let base = features(&render_for(idx, &[], 1, 0));
        eprintln!("CK2B {idx} {:x}", base.iter().fold(0xcbf29ce484222325u64, |h, v| (h ^ v.to_bits() as u64).wrapping_mul(0x100000001b3)));
        let live = routed
            .iter()
            .filter(|(id, _)| {
                let cur = p.params.iter().rev().find(|q| q.0 == *id).map_or(0.0, |q| q.1);
                let to = if cur > 0.5 { 0.0 } else { 1.0 };
                let d = dist(&base, &features(&render_for(idx, &[(*id, to)], 1, 0)));
                eprintln!("CK2 {idx} {id} {:x} {}", d.to_bits(), d > 0.05);
                d > 0.05
            })
            .count();
        assert!(live >= 2, "{}: {live} macros audibly change the sound (routed {})", p.name, routed.len());
    }
}

#[test]
#[ignore]
fn new_presets_cpu_within_budget() {
    let cost = |p: &FactoryPreset| {
        let mut best = f32::MAX;
        for _ in 0..3 {
            let mut e = BassSynthEngine::new(SR);
            e.apply_factory(p);
            e.note_on(36, 0.9);
            let (mut l, mut r) = ([0.0_f32; BLOCK], [0.0_f32; BLOCK]);
            let t = std::time::Instant::now();
            for _ in 0..(2 * SR as usize / BLOCK) {
                e.process_block(&mut l, &mut r);
            }
            best = best.min(t.elapsed().as_secs_f32() / 2.0);
        }
        best
    };
    let old_max = legacy::LEGACY.iter().map(cost).fold(0.0, f32::max);
    println!("most expensive reference patch: {:.4} x real time", old_max);
    for idx in new_presets() {
        let c = cost(load_preset(idx));
        println!("{:3} {:22} {:.4} x RT ({:.2} of max)", idx, preset_name(idx), c, c / old_max);
        assert!(c <= 1.5 * old_max, "{} costs {:.2}x the heaviest reference patch", preset_name(idx), c / old_max);
    }
}

#[test]
#[ignore]
fn print_new_preset_table() {
    let median = reference_loudness();
    println!("bank median loudness {median:.2} dB");
    for idx in new_presets() {
        let p = load_preset(idx);
        let t = render_take(idx, &[]);
        let peak = t.held_l.iter().chain(&t.held_r).chain(&t.tail).fold(0.0_f32, |a, &b| a.max(b.abs()));
        let mid: Vec<f32> = t.held_l.iter().zip(&t.held_r).map(|(a, b)| 0.5 * (a + b)).collect();
        let l = bank_loudness(p);
        let master = p.params.iter().find(|q| q.0 == MASTER).map_or(0.0, |q| q.1);
        let end = db(rms(&t.tail[t.tail.len() - 4800..]));
        println!(
            "{idx:3}|{:22}|{:14}|pk {:6.2}|rms {:6.2}|loud {:6.2}|dl {:+5.2}|cent {:6.0}|end {:6.1}|m {:.2}->{:.3}",
            p.name,
            p.category,
            db(peak),
            db(rms(&mid)),
            l,
            l - median,
            centroid_hz(&spectrum(&mid)),
            end,
            master,
            master * 10f32.powf((median - l) / 20.0)
        );
    }
}

fn m3_harmonic_shift(idx: usize) -> f32 {
    let h = |v: f32| {
        let mut e = BassSynthEngine::new(SR);
        e.apply_preset(idx);
        e.set_param(M3, v);
        e.note_on(36, 0.8);
        let (mut l, mut r) = (vec![0.0_f32; 256], vec![0.0_f32; 256]);
        let mut x = Vec::new();
        for _ in 0..(SR as usize / 256) {
            e.process_block(&mut l, &mut r);
            x.extend(l.iter().zip(&r).map(|(a, b)| 0.5 * (a + b)));
        }
        let seg = &x[(0.05 * SR) as usize..(0.45 * SR) as usize];
        let mags: Vec<f32> = (1..=24)
            .map(|k| {
                let w = core::f32::consts::TAU * 65.406 * k as f32 / SR;
                let (re, im) = seg.iter().enumerate().fold((0.0_f64, 0.0_f64), |(re, im), (n, &v)| {
                    (re + (v * (w * n as f32).cos()) as f64, im + (v * (w * n as f32).sin()) as f64)
                });
                db(((re * re + im * im).sqrt() / seg.len() as f64) as f32)
            })
            .collect();
        let top = mags.iter().cloned().fold(f32::MIN, f32::max);
        mags.iter().map(|m| (m - top).max(-60.0)).collect::<Vec<f32>>()
    };
    let (a, b) = (h(0.0), h(1.0));
    a.iter().zip(&b).map(|(x, y)| (x - y).abs()).sum::<f32>() / a.len() as f32
}

#[test]
#[ignore]
fn print_macro3_shift() {
    for idx in new_presets() {
        let d = m3_harmonic_shift(idx);
        if d < 2.0 {
            println!("M3 {:22} {d:.2}", preset_name(idx));
        }
    }
}
