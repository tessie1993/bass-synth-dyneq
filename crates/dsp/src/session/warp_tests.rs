use super::clips::{WarpMode, LOOP_BACK_FORTH, LOOP_FORWARD};
use super::stretch::{frame_size, StretchCfg};
use super::warp::{cmd, field, Target};
use super::*;

const SR: f32 = 48_000.0;
const MODES: [WarpMode; 6] = [
    WarpMode::RePitch,
    WarpMode::Beats,
    WarpMode::Tones,
    WarpMode::Texture,
    WarpMode::Complex,
    WarpMode::ComplexPro,
];

fn load(s: &mut Session, data: &[f32], rate: f32) -> i32 {
    let id = s.pool.alloc(data.len(), 1, rate);
    assert!(id >= 0);
    s.pool.write(id as usize, 0, 0, data);
    id
}

fn sine(freq: f64, secs: f64) -> Vec<f32> {
    (0..(secs * SR as f64) as usize)
        .map(|i| (0.5 * (std::f64::consts::TAU * freq * i as f64 / SR as f64).sin()) as f32)
        .collect()
}

/// Single-sample clicks every `period` seconds.
fn clicks(period: f64, secs: f64) -> Vec<f32> {
    let mut v = vec![0.0_f32; (secs * SR as f64) as usize];
    let mut t = 0.0;
    while ((t * SR as f64) as usize) < v.len() {
        v[(t * SR as f64) as usize] = 0.9;
        t += period;
    }
    v
}

/// Click track: short decaying noise bursts on every beat, louder on bar starts, after `lead` s.
fn click_track(bpm: f64, secs: f64, lead: f64) -> (Vec<f32>, Vec<usize>) {
    let n = (secs * SR as f64) as usize;
    let mut v = vec![0.0_f32; n];
    let mut at = Vec::new();
    let mut rng = 0x1234_5678_u32;
    let spb = 60.0 / bpm;
    let mut k = 0;
    loop {
        let t = lead + k as f64 * spb;
        let i0 = (t * SR as f64) as usize;
        if i0 >= n {
            break;
        }
        at.push(i0);
        let amp = if k % 4 == 0 { 0.9 } else { 0.5 };
        for j in 0..(0.03 * SR) as usize {
            if i0 + j >= n {
                break;
            }
            rng ^= rng << 13;
            rng ^= rng >> 17;
            rng ^= rng << 5;
            let noise = rng as f32 / u32::MAX as f32 * 2.0 - 1.0;
            v[i0 + j] += amp * noise * (-(j as f32) / (0.004 * SR)).exp();
        }
        k += 1;
    }
    (v, at)
}

fn run(s: &mut Session, n: usize, bpm: f32) -> Vec<f32> {
    (0..n).map(|_| s.process_sample(bpm).l).collect()
}

/// Session with one audio clip warped as `beats` beats over the whole sample, placed at tick 0.
fn warped(data: &[f32], beats: f64, mode: WarpMode, looped: bool) -> (Session, usize) {
    let mut s = Session::new(SR);
    let smp = load(&mut s, data, SR);
    let tr = s.add_track(TrackKind::Audio) as usize;
    let clip = s.new_audio_clip(smp) as usize;
    let t = Target::Clip(clip);
    assert_eq!(s.warp_cmd(t, cmd::AS_BEATS, beats, 120.0), 1.0);
    assert!(s.warp_set(t, field::MODE, mode as u32 as f64, 120.0));
    let len = if looped { 64.0 * PPQN } else { beats * PPQN };
    assert!(s.add_placement(tr, ClipRef::Audio(clip as u32), 0.0, len, 0.0, looped) >= 0);
    s.play();
    (s, clip)
}

fn last_loud(v: &[f32], th: f32) -> usize {
    v.iter().rposition(|x| x.abs() > th).unwrap_or(0)
}

/// Frequency of the strongest component near `f0` in `x` (fine Goertzel scan, Hann window).
fn peak_freq(x: &[f32], f0: f64) -> f64 {
    let n = x.len();
    let w: Vec<f64> = (0..n)
        .map(|i| 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos())
        .collect();
    let power = |f: f64| {
        let (mut re, mut im) = (0.0, 0.0);
        for i in 0..n {
            let a = std::f64::consts::TAU * f * i as f64 / SR as f64;
            re += x[i] as f64 * w[i] * a.cos();
            im -= x[i] as f64 * w[i] * a.sin();
        }
        re * re + im * im
    };
    let (mut best, mut bp) = (f0, 0.0);
    let mut f = f0 * 0.9;
    while f < f0 * 1.1 {
        let p = power(f);
        if p > bp {
            bp = p;
            best = f;
        }
        f += 0.5;
    }
    let mut step = 0.25;
    while step > 0.005 {
        for c in [best - step, best + step] {
            let p = power(c);
            if p > bp {
                bp = p;
                best = c;
            }
        }
        step *= 0.5;
    }
    best
}

/// TEXTURE grains are not phase aligned, so a pure tone lands on the nearest multiple of the grain rate.
const TEXTURE_COMB_HZ: f64 = 22.0;

fn cents(a: f64, b: f64) -> f64 {
    1200.0 * (a / b).log2()
}

#[test]
fn every_mode_stretches_to_the_requested_length() {
    let data = sine(440.0, 2.0);
    for mode in MODES {
        for bpm in [60.0_f32, 240.0] {
            let (mut s, _) = warped(&data, 4.0, mode, false);
            let want = (4.0 * 60.0 / bpm as f64 * SR as f64) as usize;
            let out = run(&mut s, want + SR as usize, bpm);
            let end = last_loud(&out, 1e-3);
            let tol = want as f64 * 0.03 + 0.03 * SR as f64;
            assert!(
                (end as f64 - want as f64).abs() <= tol,
                "{mode:?} bpm {bpm}: ends at {end}, want {want}"
            );
            if mode != WarpMode::Beats {
                let mid = &out[want / 4..want / 2];
                assert!(mid.iter().any(|x| x.abs() > 0.1), "{mode:?} bpm {bpm}: silent middle");
            }
        }
    }
}

#[test]
fn click_trains_keep_their_count_and_length() {
    let data = clicks(0.5, 2.0);
    for mode in MODES {
        let (mut s, clip) = warped(&data, 4.0, mode, false);
        s.warp_cmd(Target::Clip(clip), cmd::TRANSIENTS, 0.0, 120.0);
        let bpm = 60.0;
        let want = (4.0 * 60.0 / bpm as f64 * SR as f64) as usize;
        let out = run(&mut s, want + SR as usize / 2, bpm);
        let end = last_loud(&out, 1e-3);
        assert!(
            end <= want + (0.06 * SR) as usize,
            "{mode:?}: sound after the end ({end} > {want})"
        );
        // One loud burst per beat: the click every second at 60 BPM.
        for k in 0..4 {
            let at = k * SR as usize;
            let win = &out[at.saturating_sub(2000)..(at + 4000).min(out.len())];
            assert!(win.iter().any(|x| x.abs() > 0.2), "{mode:?}: no click near beat {k}");
        }
    }
}

#[test]
fn pitch_holds_while_stretching_except_repitch() {
    let data = sine(440.0, 2.0);
    for mode in MODES {
        for bpm in [80.0_f32, 160.0] {
            let (mut s, clip) = warped(&data, 4.0, mode, false);
            if mode == WarpMode::Beats {
                s.warp_set(Target::Clip(clip), field::PRESERVE, 1.0, 120.0);
                s.warp_set(Target::Clip(clip), field::LOOP_MODE, LOOP_FORWARD as f64, 120.0);
            }
            let n = (4.0 * 60.0 / bpm as f64 * SR as f64) as usize;
            let out = run(&mut s, n, bpm);
            let f = peak_freq(
                &out[n / 4..n / 4 + 12_000],
                440.0
                    * if mode == WarpMode::RePitch {
                        bpm as f64 / 120.0
                    } else {
                        1.0
                    },
            );
            if mode == WarpMode::RePitch {
                let want = 440.0 * bpm as f64 / 120.0;
                assert!(cents(f, want).abs() < 5.0, "REPITCH bpm {bpm}: {f} vs {want}");
            } else {
                if mode == WarpMode::Texture {
                    assert!((f - 440.0).abs() < TEXTURE_COMB_HZ, "{mode:?} bpm {bpm}: {f} Hz");
                } else {
                    assert!(cents(f, 440.0).abs() < 5.0, "{mode:?} bpm {bpm}: {f} Hz");
                }
            }
        }
    }
}

#[test]
fn transpose_is_independent_of_tempo() {
    let data = sine(440.0, 2.0);
    for mode in [
        WarpMode::Beats,
        WarpMode::Tones,
        WarpMode::Texture,
        WarpMode::Complex,
        WarpMode::ComplexPro,
    ] {
        let (mut s, clip) = warped(&data, 4.0, mode, false);
        s.warp_set(Target::Clip(clip), field::TRANSPOSE, 7.0, 120.0);
        let bpm = 90.0;
        let n = (4.0 * 60.0 / bpm as f64 * SR as f64) as usize;
        let out = run(&mut s, n, bpm);
        let want = 440.0 * (7.0_f64 / 12.0).exp2();
        let f = peak_freq(&out[n / 4..n / 4 + 12_000], want);
        if mode == WarpMode::Texture {
            assert!((f - want).abs() < TEXTURE_COMB_HZ, "{mode:?}: {f} vs {want}");
        } else {
            assert!(cents(f, want).abs() < 10.0, "{mode:?}: {f} vs {want}");
        }
    }
}

/// Share of the energy within +-3 ms of the loudest sample, against +-60 ms.
fn concentration(out: &[f32], around: usize) -> f64 {
    let lo = around.saturating_sub((0.08 * SR) as usize);
    let hi = (around + (0.08 * SR) as usize).min(out.len());
    let (pk, _) = out[lo..hi]
        .iter()
        .enumerate()
        .fold((0, 0.0_f32), |b, (i, &x)| if x.abs() > b.1 { (i, x.abs()) } else { b });
    let p = lo + pk;
    let e = |a: usize, b: usize| {
        out[a..b.min(out.len())]
            .iter()
            .map(|&x| (x as f64) * (x as f64))
            .sum::<f64>()
    };
    let near = e(p.saturating_sub((0.003 * SR) as usize), p + (0.003 * SR) as usize);
    let wide = e(p.saturating_sub((0.06 * SR) as usize), p + (0.06 * SR) as usize);
    near / wide.max(1e-12)
}

#[test]
fn transients_stay_sharp_in_beats_and_complex() {
    let data = clicks(0.5, 2.0);
    for mode in [WarpMode::Beats, WarpMode::Complex, WarpMode::ComplexPro] {
        let (mut s, clip) = warped(&data, 4.0, mode, false);
        assert!(s.warp_cmd(Target::Clip(clip), cmd::TRANSIENTS, 0.0, 120.0) >= 3.0);
        let bpm = 60.0;
        let out = run(&mut s, 4 * SR as usize, bpm);
        for k in 1..3 {
            let c = concentration(&out, k * SR as usize);
            assert!(c > 0.6, "{mode:?} click {k}: concentration {c}");
        }
    }
}

fn analyse(s: &mut Session, id: i32) -> f64 {
    for _ in 0..10_000 {
        if s.warp_cmd(Target::Sample(id), cmd::AUTO, 0.0, 120.0) >= 1.0 {
            break;
        }
    }
    s.warp_get(Target::Sample(id), field::ORIGINAL_BPM)
}

#[test]
fn tempo_of_click_tracks() {
    for bpm in [90.0, 120.0, 140.0] {
        let (data, _) = click_track(bpm, 20.0, 0.0);
        let mut s = Session::new(SR);
        let id = load(&mut s, &data, SR);
        let found = analyse(&mut s, id);
        assert!((found - bpm).abs() < 1.0, "{bpm}: found {found}");
    }
    // Far from 120 BPM an octave-related answer is accepted.
    for bpm in [70.0, 180.0] {
        let (data, _) = click_track(bpm, 20.0, 0.0);
        let mut s = Session::new(SR);
        let id = load(&mut s, &data, SR);
        let found = analyse(&mut s, id);
        let ok = [bpm, bpm * 2.0, bpm * 0.5]
            .iter()
            .any(|&b| (found - b).abs() < b * 0.01);
        assert!(ok, "{bpm}: found {found}");
    }
}

#[test]
fn auto_warp_puts_beats_on_the_grid() {
    let bpm = 100.0;
    let (data, at) = click_track(bpm, 16.0, 0.3);
    let mut s = Session::new(SR);
    let id = load(&mut s, &data, SR);
    s.metronome.beats_per_bar = 4;
    let clip = s.new_audio_clip(id) as usize;
    let t = Target::Clip(clip);
    let mut p = 0.0;
    for _ in 0..10_000 {
        p = s.warp_cmd(t, cmd::AUTO, 0.0, 120.0);
        if p >= 1.0 {
            break;
        }
    }
    assert_eq!(p, 1.0);
    let c = s.audio_clips[clip].as_ref().unwrap();
    assert!(c.warp && c.warp_valid());
    assert!((s.warp_get(t, field::ORIGINAL_BPM) - bpm).abs() < 1.0);
    for (k, &x) in at.iter().enumerate().skip(1).take(at.len() - 2) {
        let b = c.src_to_beat(x as f64);
        assert!((b - b.round()).abs() < 0.03, "click {k} at beat {b}");
        if k % 4 == 0 {
            assert_eq!((b.round() as i64).rem_euclid(4), 0, "bar start {k} on beat {b}");
        }
    }
    // Warped to 120 BPM the clicks land on the beats of the project.
    let blen = c.beat_end - c.beat_start;
    let tr = s.add_track(TrackKind::Audio) as usize;
    s.add_placement(tr, ClipRef::Audio(clip as u32), 0.0, blen * PPQN, 0.0, false);
    s.play();
    let out = run(&mut s, 8 * SR as usize, 120.0);
    for beat in 1..12 {
        let at = (beat as f64 * 0.5 * SR as f64) as usize;
        let lo = at.saturating_sub(64);
        let first = out[lo..at + 2400].iter().position(|x| x.abs() > 0.05).map(|i| lo + i);
        let first = first.unwrap_or(usize::MAX);
        assert!(
            (first as i64 - at as i64).abs() < (0.01 * SR) as i64,
            "beat {beat}: onset at {first}, grid {at}"
        );
    }
}

#[test]
fn no_nan_with_silence_dc_short_clips_and_extreme_ratios() {
    let cases: Vec<Vec<f32>> = vec![vec![0.0; 48_000], vec![0.5; 48_000], sine(440.0, 0.002), vec![1.0; 3]];
    for data in &cases {
        for mode in MODES {
            for bpm in [30.0_f32, 480.0, 999.0, 20.0] {
                let mut s = Session::new(SR);
                let smp = load(&mut s, data, SR);
                let tr = s.add_track(TrackKind::Audio) as usize;
                let clip = s.new_audio_clip(smp) as usize;
                let t = Target::Clip(clip);
                s.warp_cmd(t, cmd::AS_BEATS, 2.0, 120.0);
                s.warp_set(t, field::MODE, mode as u32 as f64, 120.0);
                s.warp_set(t, field::QUALITY, 0.0, 120.0);
                s.add_placement(tr, ClipRef::Audio(clip as u32), 0.0, 8.0 * PPQN, 0.0, true);
                s.play();
                for _ in 0..12_000 {
                    let o = s.process_sample(bpm);
                    assert!(
                        o.l.is_finite() && o.r.is_finite(),
                        "{mode:?} bpm {bpm} len {}",
                        data.len()
                    );
                    assert!(o.l.abs() < 8.0);
                }
            }
        }
    }
    // Analysis of silence and of a very short sample finishes without a tempo.
    let mut s = Session::new(SR);
    let a = load(&mut s, &vec![0.0; 96_000], SR);
    let b = load(&mut s, &[0.3; 10], SR);
    assert_eq!(analyse(&mut s, a), 0.0);
    assert_eq!(analyse(&mut s, b), 0.0);
}

#[test]
fn tempo_changes_and_loop_points_are_click_free() {
    let data = sine(220.0, 1.03);
    for mode in [
        WarpMode::Beats,
        WarpMode::Tones,
        WarpMode::Texture,
        WarpMode::Complex,
        WarpMode::ComplexPro,
    ] {
        let (mut s, clip) = warped(&data, 2.0, mode, true);
        if mode == WarpMode::Beats {
            s.warp_set(Target::Clip(clip), field::LOOP_MODE, LOOP_BACK_FORTH as f64, 120.0);
        }
        let mut prev = 0.0_f32;
        let mut worst = 0.0_f32;
        for i in 0..(4 * SR as usize) {
            let bpm = if i < 2 * SR as usize { 100.0 } else { 131.0 };
            let o = s.process_sample(bpm).l;
            if i > (0.1 * SR) as usize {
                worst = worst.max((o - prev).abs());
            }
            prev = o;
        }
        // A 220 Hz sine at 0.5 moves at most 0.0144 per sample.
        assert!(worst < 0.12, "{mode:?}: step {worst}");
    }
}

#[test]
fn warp_settings_survive_save_and_load() {
    let data = sine(440.0, 1.0);
    let (mut s, clip) = warped(&data, 2.0, WarpMode::ComplexPro, false);
    let t = Target::Clip(clip);
    for (f, v) in [
        (field::GRAIN, 80.0),
        (field::FLUX, 30.0),
        (field::FORMANTS, 60.0),
        (field::ENV_RES, 64.0),
        (field::QUALITY, 2.0),
        (field::LOOP_MODE, 2.0),
        (field::ENVELOPE, 40.0),
        (field::PRESERVE, 0.5),
        (field::TRANSPOSE, -5.0),
    ] {
        assert!(s.warp_set(t, f, v, 120.0));
    }
    let tr = s.add_midi_track(InstKind::Sampler) as usize;
    let smp = s.audio_clips[clip].as_ref().unwrap().sample;
    {
        let Session { tracks, pool, .. } = &mut s;
        tracks[tr].smp_mut().unwrap().set_sample(smp, pool);
    }
    let ts = Target::Sampler(tr);
    s.warp_set(ts, field::ON, 1.0, 120.0);
    s.warp_set(ts, field::MODE, WarpMode::Tones as u32 as f64, 120.0);
    s.warp_set(ts, field::GRAIN, 120.0, 120.0);
    let doc = s.save();
    let mut b = Session::new(SR);
    load(&mut b, &data, SR);
    assert!(b.load(&doc));
    for (f, v) in [
        (field::MODE, 5.0),
        (field::GRAIN, 80.0),
        (field::FLUX, 30.0),
        (field::FORMANTS, 60.0),
        (field::ENV_RES, 64.0),
        (field::QUALITY, 2.0),
        (field::LOOP_MODE, 2.0),
        (field::ENVELOPE, 40.0),
        (field::PRESERVE, 0.5),
        (field::TRANSPOSE, -5.0),
        (field::ON, 1.0),
    ] {
        assert_eq!(b.warp_get(t, f), v, "clip field {f}");
    }
    assert_eq!(b.warp_get(ts, field::MODE), WarpMode::Tones as u32 as f64);
    assert_eq!(b.warp_get(ts, field::GRAIN), 120.0);
    assert_eq!(b.warp_markers(t), s.warp_markers(t));
    // Undo restores an edited setting.
    b.checkpoint(0, 0);
    b.warp_set(t, field::GRAIN, 150.0, 120.0);
    b.undo();
    assert_eq!(b.warp_get(t, field::GRAIN), 80.0);
}

#[test]
fn output_does_not_depend_on_how_the_host_splits_blocks() {
    let data = sine(330.0, 1.0);
    for mode in [WarpMode::Tones, WarpMode::Complex] {
        let (mut a, _) = warped(&data, 2.0, mode, true);
        let (mut b, _) = warped(&data, 2.0, mode, true);
        let ra = run(&mut a, 30_000, 97.0);
        let mut rb = Vec::new();
        let mut state = vec![0.0_f32; Session::STATE_LEN];
        for (k, n) in [128usize, 37, 512, 1, 999].iter().cycle().enumerate() {
            if rb.len() >= 30_000 {
                break;
            }
            let n = (*n).min(30_000 - rb.len());
            rb.extend(run(&mut b, n, 97.0));
            if k % 2 == 0 {
                b.write_state(&mut state);
            }
        }
        assert_eq!(ra, rb, "{mode:?}");
    }
}

#[test]
fn quality_settings_pick_frame_sizes() {
    for (mode, q, n) in [
        (WarpMode::Complex, 0, 1024),
        (WarpMode::Complex, 1, 2048),
        (WarpMode::Complex, 2, 4096),
        (WarpMode::ComplexPro, 1, 4096),
    ] {
        let cfg = StretchCfg {
            mode,
            quality: q,
            ..StretchCfg::default()
        };
        assert_eq!(frame_size(&cfg, 48_000.0).n, n);
    }
    let cfg = StretchCfg {
        mode: WarpMode::Tones,
        grain_ms: 40.0,
        ..StretchCfg::default()
    };
    assert_eq!(frame_size(&cfg, 48_000.0).n, 1920);
}

#[test]
fn sampler_and_pad_layers_play_warped() {
    let data = sine(440.0, 2.0);
    let mut s = Session::new(SR);
    let id = load(&mut s, &data, SR);
    let tr = s.add_midi_track(InstKind::Sampler) as usize;
    {
        let Session { tracks, pool, .. } = &mut s;
        tracks[tr].smp_mut().unwrap().set_sample(id, pool);
    }
    let t = Target::Sampler(tr);
    s.warp_set(t, field::ON, 1.0, 120.0);
    s.warp_cmd(t, cmd::AS_BEATS, 4.0, 120.0);
    s.warp_set(t, field::MODE, WarpMode::Complex as u32 as f64, 120.0);
    assert_eq!(s.warp_get(t, field::MODE), WarpMode::Complex as u32 as f64);
    s.selected = tr as i32;
    s.input_note(60, 1.0);
    let out = run(&mut s, 24_000, 60.0);
    assert!(out.iter().all(|x| x.is_finite()));
    assert!(out[12_000..].iter().any(|x| x.abs() > 0.05));
}
