use super::*;
use crate::sidechain::SRC_PRE_FX;
use std::f32::consts::{PI, TAU};

const SR: f32 = 44100.0;
const IN_S: f32 = 2.0;
const TAIL_S: f32 = 8.0;
const BPM: f32 = 120.0;

fn blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

fn saw(ph: &mut f32, hz: f32) -> f32 {
    let dt = hz / SR;
    let v = 2.0 * *ph - 1.0 - blep(*ph, dt);
    *ph = (*ph + dt).fract();
    v
}

fn gate(t: f32, on: f32, off: f32) -> f32 {
    let a = ((t - on) / 0.005).clamp(0.0, 1.0);
    let r = ((off - t) / 0.01).clamp(0.0, 1.0);
    a.min(r)
}

/// Saw bass note, drum-like bursts, saw chord: 2 s each, then silence.
pub(crate) fn test_signals() -> Vec<Vec<(f32, f32)>> {
    let n_in = (IN_S * SR) as usize;
    let n = n_in + (TAIL_S * SR) as usize;
    let mut out = vec![vec![(0.0, 0.0); n]; 3];
    let mut ph = [0.0f32; 4];
    let mut seed = 0x1234_5678u32;
    let mut kick_ph = 0.0f32;
    for i in 0..n_in {
        let t = i as f32 / SR;
        let v = 0.5 * saw(&mut ph[0], 55.0) * gate(t, 0.0, 1.5);
        out[0][i] = (v, v);
        let beat = t % 0.5;
        let kf = 50.0 + 110.0 * (-beat / 0.03).exp();
        kick_ph = (kick_ph + kf / SR).fract();
        let kick = 0.55 * (TAU * kick_ph).sin() * (-beat / 0.15).exp();
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let noise = (seed >> 9) as f32 / (1u32 << 23) as f32 * 2.0 - 1.0;
        let off = (t + 0.25) % 0.5;
        let hat = 0.25 * noise * (-off / 0.03).exp();
        out[1][i] = (kick + hat, kick + 0.8 * hat);
        let g = 0.16 * gate(t, 0.0, 1.5);
        let a = saw(&mut ph[1], 220.0);
        let b = saw(&mut ph[2], 277.18);
        let c = saw(&mut ph[3], 329.63);
        out[2][i] = (g * (a + b + 0.7 * c), g * (0.7 * a + b + c));
    }
    out
}

/// Runs a test signal through the engine's FX rack as it stands, from a cleared state.
pub(crate) fn render_rack(eng: &mut BassSynthEngine, sig: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let mut p = eng.fx_params;
    p.bpm = BPM;
    eng.fx.reset();
    eng.fx.sc.bpm = BPM;
    let mut out = Vec::with_capacity(sig.len());
    for (i, &(l, r)) in sig.iter().enumerate() {
        eng.fx.sc.beats = i as f64 / SR as f64 * (BPM as f64 / 60.0);
        eng.fx.sc.taps[SRC_PRE_FX as usize] = [l, r];
        out.push(eng.fx.process_sample(l, r, &p, 0.0));
    }
    out
}

fn rms(x: &[(f32, f32)]) -> f32 {
    let s: f64 = x.iter().map(|&(l, r)| (l as f64 * l as f64 + r as f64 * r as f64) * 0.5).sum();
    ((s / x.len() as f64) as f32).sqrt()
}

fn db(x: f32) -> f32 {
    20.0 * x.max(1e-9).log10()
}


/// Spectrum (band energies relative to the total), envelope (100 ms frames relative to the loudest)
/// and side / mid ratio of one rendered signal, all in dB.
const N_BANDS: usize = 18;
const WINDOWS: [f32; 5] = [0.0, 0.25, 0.5, 1.0, 2.0];
const N_FRAMES: usize = 40;
/// Feature groups as index ranges: spectrum in four time windows, envelope, side / mid, crest.
const GROUPS: [(usize, usize); 4] = [
    (0, N_BANDS * 4),
    (N_BANDS * 4, N_BANDS * 4 + N_FRAMES),
    (N_BANDS * 4 + N_FRAMES, N_BANDS * 4 + N_FRAMES + 1),
    (N_BANDS * 4 + N_FRAMES + 1, N_BANDS * 4 + N_FRAMES + 2),
];

/// Half-octave band energies in four time windows (each relative to its window total), 100 ms
/// envelope frames relative to the loudest, side / mid ratio and crest factor of one render, in dB.
pub(crate) fn features(x: &[(f32, f32)]) -> Vec<f32> {
    let mut f = vec![0.0; GROUPS[3].1];
    let edge = WINDOWS.map(|t| (t * SR) as usize);
    let win = |i: usize| (0..4).find(|&w| i >= edge[w] && i < edge[w + 1]);
    let mut total = [1e-12f64; 4];
    for (i, &(l, r)) in x.iter().enumerate() {
        if let Some(w) = win(i) {
            total[w] += (((l + r) * 0.5) as f64).powi(2);
        }
    }
    for b in 0..N_BANDS {
        let fc = 40.0 * 2.0f32.powf(b as f32 * 0.5);
        let g = (PI * fc / SR).tan();
        let k = 1.0 / 2.9;
        let (mut s1, mut s2) = (0.0f32, 0.0f32);
        let mut e = [0.0f64; 4];
        let end = (WINDOWS[4] * SR) as usize;
        for (i, &(l, r)) in x.iter().take(end).enumerate() {
            let m = (l + r) * 0.5;
            let hp = (m - (k + g) * s1 - s2) / (1.0 + k * g + g * g);
            let bp = g * hp + s1;
            s1 = g * hp + bp;
            let lp = g * bp + s2;
            s2 = g * bp + lp;
            if let Some(w) = win(i) {
                e[w] += (bp * bp) as f64;
            }
        }
        for w in 0..4 {
            f[w * N_BANDS + b] = (10.0 * (e[w] / total[w]).max(1e-6).log10() as f32).max(-50.0);
        }
    }
    let frame = (0.1 * SR) as usize;
    let frames: Vec<f32> = x.chunks(frame).take(N_FRAMES).map(|c| db(rms(c))).collect();
    let top = frames.iter().cloned().fold(-200.0, f32::max);
    for k in 0..N_FRAMES {
        f[GROUPS[1].0 + k] = frames.get(k).map_or(-40.0, |v| (v - top).max(-40.0));
    }
    let (mut m2, mut s2) = (1e-12f64, 1e-12f64);
    for &(l, r) in x {
        m2 += (((l + r) * 0.5) as f64).powi(2);
        s2 += (((l - r) * 0.5) as f64).powi(2);
    }
    f[GROUPS[2].0] = (10.0 * (s2 / m2).log10() as f32).max(-40.0);
    let peak = x.iter().fold(0.0f32, |m, &(l, r)| m.max(l.abs()).max(r.abs()));
    f[GROUPS[3].0] = db(peak) - db(rms(x));
    f
}

/// Largest RMS difference (dB) of any feature group on any signal: two renders are near
/// duplicates only when every signal matches in spectrum over time, envelope, width and crest.
pub(crate) fn distance(a: &[Vec<f32>], b: &[Vec<f32>]) -> f32 {
    let mut d = 0.0f32;
    for (x, y) in a.iter().zip(b) {
        for &(lo, hi) in &GROUPS {
            let s: f32 = (lo..hi).map(|i| (x[i] - y[i]).powi(2)).sum();
            d = d.max((s / (hi - lo) as f32).sqrt());
        }
    }
    d
}

pub(crate) struct Measure {
    pub finite: bool,
    pub peak_db: f32,
    pub rms_delta_db: f32,
    pub tail_db: f32,
    pub resid_db: f32,
}

pub(crate) fn measure(dry: &[(f32, f32)], wet: &[(f32, f32)]) -> Measure {
    let finite = wet.iter().all(|&(l, r)| l.is_finite() && r.is_finite());
    let peak = wet.iter().fold(0.0f32, |m, &(l, r)| m.max(l.abs()).max(r.abs()));
    let tail_from = ((IN_S + TAIL_S - 0.25) * SR) as usize;
    let tail = wet[tail_from..].iter().fold(0.0f32, |m, &(l, r)| m.max(l.abs()).max(r.abs()));
    let resid: Vec<(f32, f32)> = dry.iter().zip(wet).map(|(d, w)| (w.0 - d.0, w.1 - d.1)).collect();
    Measure {
        finite,
        peak_db: db(peak),
        rms_delta_db: db(rms(wet)) - db(rms(dry)),
        tail_db: db(tail),
        resid_db: db(rms(&resid)) - db(rms(dry)),
    }
}

fn load(eng: &mut BassSynthEngine, index: usize) {
    eng.init_patch();
    eng.apply_fx_rack_preset(index);
}

const DUP_DB: f32 = 1.0;
const DIFF_DB: f32 = -20.0;

#[test]
fn fx_rack_library_shape() {
    assert_eq!(FX_RACK_PRESETS.len(), 100);
    for c in FX_RACK_CATEGORIES {
        assert_eq!(FX_RACK_PRESETS.iter().filter(|p| p.category == c).count(), 10, "{c}");
    }
    let mut names: Vec<&str> = FX_RACK_PRESETS.iter().map(|p| p.name).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), FX_RACK_PRESETS.len());
    for p in FX_RACK_PRESETS {
        assert!(p.name.len() <= 20 && !p.name.is_empty(), "{}", p.name);
        for &(id, v) in p.params {
            assert!(fx_rack_owned(id), "{} sets {id}", p.name);
            assert!(v.is_finite());
        }
    }
}

#[test]
fn fx_rack_apply_keeps_everything_else() {
    let mut eng = BassSynthEngine::new(SR);
    eng.apply_preset(3);
    let before: Vec<f32> = (0..4000).map(|id| eng.get_param(id)).collect();
    let (mono, split) = (eng.get_param(287), eng.get_param(1431));
    for i in 0..FX_RACK_PRESETS.len() {
        eng.apply_fx_rack_preset(i);
        for id in 0..4000u32 {
            if !fx_rack_owned(id) {
                assert_eq!(eng.get_param(id).to_bits(), before[id as usize].to_bits(), "preset {i} changed {id}");
            }
        }
        for &(id, v) in FX_RACK_PRESETS[i].params {
            let got = eng.get_param(id);
            assert!((got - v).abs() < 1e-3 * v.abs().max(1.0), "preset {i} id {id}: {got} != {v}");
        }
    }
    assert_eq!(eng.get_param(287), mono);
    assert_eq!(eng.get_param(1431), split);
}

#[test]
fn fx_rack_apply_is_idempotent_from_any_state() {
    let mut a = BassSynthEngine::new(SR);
    let mut b = BassSynthEngine::new(SR);
    a.apply_fx_rack_preset(5);
    for i in [17, 42, 99, 0] {
        b.apply_fx_rack_preset(i);
    }
    b.apply_fx_rack_preset(5);
    for &(lo, hi) in &OWNED_RANGES {
        for id in lo..=hi {
            assert_eq!(a.get_param(id).to_bits(), b.get_param(id).to_bits(), "{id}");
        }
    }
}

fn render_all(eng: &mut BassSynthEngine, index: usize, sigs: &[Vec<(f32, f32)>]) -> Vec<Vec<(f32, f32)>> {
    load(eng, index);
    sigs.iter().map(|s| render_rack(eng, s)).collect()
}

#[test]
fn fx_rack_presets_measure_clean() {
    let sigs = test_signals();
    let mut eng = BassSynthEngine::new(SR);
    let mut fails = Vec::new();
    let mut feats: Vec<Vec<Vec<f32>>> = Vec::new();
    for (i, p) in FX_RACK_PRESETS.iter().enumerate() {
        let wet = render_all(&mut eng, i, &sigs);
        let mut resid = -200.0f32;
        for (s, (d, w)) in sigs.iter().zip(&wet).enumerate() {
            let m = measure(d, w);
            if !m.finite {
                fails.push(format!("{} sig {s}: not finite", p.name));
                continue;
            }
            if m.tail_db > -60.0 {
                fails.push(format!("{} sig {s}: tail {:.1} dBFS", p.name, m.tail_db));
            }
            resid = resid.max(m.resid_db);
        }
        if resid < DIFF_DB {
            fails.push(format!("{}: differs from dry by only {:.1} dB", p.name, resid));
        }
        feats.push(wet.iter().map(|w| features(w)).collect());
    }
    for i in 0..FX_RACK_PRESETS.len() {
        for j in i + 1..FX_RACK_PRESETS.len() {
            let both_legacy = LEGACY.contains(&FX_RACK_PRESETS[i].name) && LEGACY.contains(&FX_RACK_PRESETS[j].name);
            if FX_RACK_PRESETS[i].category != FX_RACK_PRESETS[j].category || both_legacy {
                continue;
            }
            let d = distance(&feats[i], &feats[j]);
            if d < DUP_DB {
                fails.push(format!("{} ~ {}: distance {:.2} dB", FX_RACK_PRESETS[i].name, FX_RACK_PRESETS[j].name, d));
            }
        }
    }
    assert!(fails.is_empty(), "{} failures:\n{}", fails.len(), fails.join("\n"));
}

fn rack_cost(eng: &mut BassSynthEngine, sig: &[(f32, f32)]) -> f64 {
    let mut best = f64::MAX;
    for _ in 0..5 {
        let t = std::time::Instant::now();
        let out = render_rack(eng, sig);
        std::hint::black_box(&out);
        best = best.min(t.elapsed().as_secs_f64());
    }
    best
}

#[test]
fn fx_rack_presets_cpu_within_existing() {
    let sigs = test_signals();
    let sig = &sigs[2][..(SR as usize)];
    let mut reference = 0.0f64;
    let mut eng = BassSynthEngine::new(SR);
    for i in 0..crate::presets::NUM_PRESETS {
        eng.apply_preset(i);
        reference = reference.max(rack_cost(&mut eng, sig));
    }
    for (i, p) in FX_RACK_PRESETS.iter().enumerate() {
        if LEGACY.contains(&p.name) {
            load(&mut eng, i);
            reference = reference.max(rack_cost(&mut eng, sig));
        }
    }
    let heaviest = (0..FX_RACK_PRESETS.len())
        .filter(|&i| LEGACY.contains(&FX_RACK_PRESETS[i].name))
        .max_by(|&a, &b| {
            load(&mut eng, a);
            let ca = rack_cost(&mut eng, sig);
            load(&mut eng, b);
            ca.total_cmp(&rack_cost(&mut eng, sig))
        })
        .unwrap();
    let mut fails = Vec::new();
    for (i, p) in FX_RACK_PRESETS.iter().enumerate() {
        load(&mut eng, i);
        if rack_cost(&mut eng, sig) <= 1.5 * reference {
            continue;
        }
        let ratio = (0..3)
            .map(|_| {
                load(&mut eng, heaviest);
                let r = rack_cost(&mut eng, sig).max(reference);
                load(&mut eng, i);
                rack_cost(&mut eng, sig) / r
            })
            .fold(f64::MAX, f64::min);
        if ratio > 1.5 {
            fails.push(format!("{}: {:.2}x", p.name, ratio));
        }
    }
    assert!(fails.is_empty(), "{}", fails.join("\n"));
}

const LEGACY: [&str; 16] = [
    "Bass Glue", "Wide Reese", "Band Smash", "Dub Delay", "Acid Dist Delay", "Sub Safe Fuzz", "Neuro Phase", "Telephone Lo-Fi",
    "Parallel Wide Tops", "Parallel Crush", "Space Verb Send", "Flange Jet", "Growl Formant", "Shimmer Shift", "Clean Master",
    "Tape Slap",
];

#[test]
#[ignore]
fn fx_rack_report() {
    let sigs = test_signals();
    let mut eng = BassSynthEngine::new(SR);
    let mut feats = Vec::new();
    for (i, p) in FX_RACK_PRESETS.iter().enumerate() {
        let wet = render_all(&mut eng, i, &sigs);
        let ms: Vec<Measure> = sigs.iter().zip(&wet).map(|(d, w)| measure(d, w)).collect();
        println!(
            "REPORT {{\"name\":\"{}\",\"cat\":\"{}\",\"rms\":[{:.2},{:.2},{:.2}],\"peak\":[{:.2},{:.2},{:.2}],\"tail\":[{:.1},{:.1},{:.1}],\"resid\":[{:.1},{:.1},{:.1}],\"finite\":{}}}",
            p.name, p.category, ms[0].rms_delta_db, ms[1].rms_delta_db, ms[2].rms_delta_db, ms[0].peak_db, ms[1].peak_db,
            ms[2].peak_db, ms[0].tail_db, ms[1].tail_db, ms[2].tail_db, ms[0].resid_db, ms[1].resid_db, ms[2].resid_db,
            ms.iter().all(|m| m.finite)
        );
        feats.push(wet.iter().map(|w| features(w)).collect::<Vec<_>>());
    }
    for i in 0..FX_RACK_PRESETS.len() {
        let mut best = (f32::MAX, 0);
        for j in 0..FX_RACK_PRESETS.len() {
            if i != j && FX_RACK_PRESETS[i].category == FX_RACK_PRESETS[j].category {
                let d = distance(&feats[i], &feats[j]);
                if d < best.0 {
                    best = (d, j);
                }
            }
        }
        if best.0 < f32::MAX {
            println!("NEAREST {} -> {} {:.2}", FX_RACK_PRESETS[i].name, FX_RACK_PRESETS[best.1].name, best.0);
        }
    }
}

const MODULE_DUP_DB: f32 = 0.2;
const CHAIN_DUP_DB: f32 = 0.5;

/// Finite, audible on every signal (and clearly on one), and no runaway level.
fn check_render(name: &str, sigs: &[Vec<(f32, f32)>], wet: &[Vec<(f32, f32)>], fails: &mut Vec<String>) {
    let mut best = -200.0f32;
    for (s, (d, w)) in sigs.iter().zip(wet).enumerate() {
        let m = measure(d, w);
        if !m.finite {
            fails.push(format!("{name} sig {s}: not finite"));
            continue;
        }
        if m.rms_delta_db < -50.0 {
            fails.push(format!("{name} sig {s}: {:.1} dB below the input", m.rms_delta_db));
        }
        if m.peak_db > 24.0 {
            fails.push(format!("{name} sig {s}: peak {:.1} dBFS", m.peak_db));
        }
        best = best.max(m.rms_delta_db);
    }
    if best < -30.0 {
        fails.push(format!("{name}: {best:.1} dB below the input at best"));
    }
}

fn in_range(id: u32, v: f32) -> bool {
    if id >= SC_ID_BASE {
        return SC_DEFS.get((id - SC_ID_BASE) as usize).is_some_and(|&(lo, hi, _)| (lo..=hi).contains(&v));
    }
    let mut q = FxParams::default();
    q.set_id(id, v) && q.get_id(id) == Some(v)
}

fn render_module_preset(eng: &mut BassSynthEngine, index: usize, sigs: &[Vec<(f32, f32)>]) -> Vec<Vec<(f32, f32)>> {
    eng.init_patch();
    eng.fx_rack_init();
    eng.fx_rack_add(FX_MODULE_PRESETS[index].module as usize, 0);
    eng.apply_fx_module_preset(index);
    eng.conv_service_inline();
    sigs.iter().map(|s| render_rack(eng, s)).collect()
}

#[test]
fn fx_module_presets_render_and_differ_within_their_module() {
    for m in 0..crate::fx::FX_MODULES as u8 {
        let n = FX_MODULE_PRESETS.iter().filter(|p| p.module == m).count();
        assert!((6..=10).contains(&n), "module {m}: {n} presets");
    }
    for p in FX_MODULE_PRESETS {
        for &(id, v) in p.params {
            assert!(in_range(id, v), "{} {id} = {v}", p.name);
        }
    }
    let sigs = test_signals();
    let mut eng = BassSynthEngine::new(SR);
    let mut fails = Vec::new();
    let mut feats: Vec<Vec<Vec<f32>>> = Vec::new();
    for (i, p) in FX_MODULE_PRESETS.iter().enumerate() {
        let wet = render_module_preset(&mut eng, i, &sigs);
        check_render(p.name, &sigs, &wet, &mut fails);
        feats.push(wet.iter().map(|w| features(w)).collect());
    }
    for i in 0..FX_MODULE_PRESETS.len() {
        for j in i + 1..FX_MODULE_PRESETS.len() {
            let (a, b) = (&FX_MODULE_PRESETS[i], &FX_MODULE_PRESETS[j]);
            if a.module == b.module {
                let d = distance(&feats[i], &feats[j]);
                if d < MODULE_DUP_DB {
                    fails.push(format!("module {}: {} ~ {}: distance {d:.2} dB", a.module, a.name, b.name));
                }
            }
        }
    }
    assert!(fails.is_empty(), "{} failures:\n{}", fails.len(), fails.join("\n"));
}

#[test]
fn fx_module_preset_replaces_every_param_of_its_module() {
    let mut eng = BassSynthEngine::new(SR);
    eng.fx_rack_init();
    let i = FX_MODULE_PRESETS.iter().position(|p| p.module == 11 && p.name == "Dark Low Pass").unwrap();
    eng.set_param(2126, 83.0);
    eng.set_param(2129, 0.9);
    eng.apply_fx_module_preset(i);
    assert_eq!(eng.get_param(2126), fx_rack_default(2126));
    assert_eq!(eng.get_param(2129), 0.1);
    assert_eq!(eng.get_param(2127), 400.0);
}

#[test]
fn fx_chain_library_shape() {
    assert_eq!(fx_rack_preset_count(), FX_RACK_PRESETS.len() + FX_CHAIN_PRESETS.len());
    for c in FX_CHAIN_CATEGORIES {
        let n = FX_CHAIN_PRESETS.iter().filter(|p| p.category == c).count();
        assert!((3..=6).contains(&n), "{c}: {n}");
    }
    let mut names: Vec<&str> = FX_RACK_PRESETS.iter().chain(FX_CHAIN_PRESETS).map(|p| p.name).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), fx_rack_preset_count());
    for (i, p) in FX_CHAIN_PRESETS.iter().enumerate() {
        assert!(FX_CHAIN_CATEGORIES.contains(&p.category), "{}", p.name);
        assert!(!FX_RACK_CATEGORIES.contains(&p.category), "{}", p.name);
        assert!(p.name.len() <= 20 && !p.name.is_empty(), "{}", p.name);
        assert_eq!(fx_rack_preset(FX_RACK_PRESETS.len() + i).map(|q| q.name), Some(p.name));
        for &(id, v) in p.params {
            assert!(fx_rack_owned(id), "{} sets {id}", p.name);
            assert!(in_range(id, v), "{} {id} = {v}", p.name);
        }
    }
    assert!(fx_rack_preset(fx_rack_preset_count()).is_none());
}

#[test]
fn fx_chain_apply_sets_its_values_and_switches_modules_on() {
    let mut eng = BassSynthEngine::new(SR);
    for (i, p) in FX_CHAIN_PRESETS.iter().enumerate() {
        eng.apply_fx_rack_preset(FX_RACK_PRESETS.len() + i);
        for &(id, v) in p.params {
            let got = eng.get_param(id);
            assert!((got - v).abs() < 1e-3 * v.abs().max(1.0), "{} id {id}: {got} != {v}", p.name);
        }
        let on = (0..3u8).map(|b| eng.fx_rack_visible(b).len()).sum::<usize>();
        assert!(on >= 2, "{}: {on} modules", p.name);
    }
}

#[test]
fn fx_chain_presets_render_and_differ_within_their_category() {
    let sigs = test_signals();
    let mut eng = BassSynthEngine::new(SR);
    let mut fails = Vec::new();
    let mut feats: Vec<Vec<Vec<f32>>> = Vec::new();
    for (i, p) in FX_CHAIN_PRESETS.iter().enumerate() {
        eng.init_patch();
        eng.apply_fx_rack_preset(FX_RACK_PRESETS.len() + i);
        eng.conv_service_inline();
        let wet: Vec<_> = sigs.iter().map(|s| render_rack(&mut eng, s)).collect();
        check_render(p.name, &sigs, &wet, &mut fails);
        let mut resid = -200.0f32;
        for (s, (d, w)) in sigs.iter().zip(&wet).enumerate() {
            let m = measure(d, w);
            if m.tail_db > -50.0 {
                fails.push(format!("{} sig {s}: tail {:.1} dBFS", p.name, m.tail_db));
            }
            resid = resid.max(m.resid_db);
        }
        if resid < DIFF_DB {
            fails.push(format!("{}: differs from dry by only {resid:.1} dB", p.name));
        }
        feats.push(wet.iter().map(|w| features(w)).collect());
    }
    for i in 0..FX_CHAIN_PRESETS.len() {
        for j in i + 1..FX_CHAIN_PRESETS.len() {
            let (a, b) = (&FX_CHAIN_PRESETS[i], &FX_CHAIN_PRESETS[j]);
            if a.category == b.category {
                let d = distance(&feats[i], &feats[j]);
                if d < CHAIN_DUP_DB {
                    fails.push(format!("{} ~ {}: distance {d:.2} dB", a.name, b.name));
                }
            }
        }
    }
    assert!(fails.is_empty(), "{} failures:\n{}", fails.len(), fails.join("\n"));
}
