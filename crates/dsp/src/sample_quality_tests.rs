//! Playback quality of the sample engines through `OscState::process_sample`: transposed reads do not
//! alias, loop wraps and edges do not click.

use crate::math::{midi_to_hz, Rng};
use crate::multisample::tests::rec;
use crate::osc::{OscMode, OscParams, OscState, SampleLibrary, SampleLoop, NUM_BUILTIN_SAMPLES, SAMPLE_ROOT_DEFAULT};
use crate::wavetable::WavetableLibrary;

pub(crate) const SR: f32 = 48_000.0;

/// Hann-windowed amplitude of the component at `hz`.
pub(crate) fn tone(x: &[f32], hz: f32) -> f64 {
    let n = x.len() as f64;
    let (mut re, mut im, mut ws) = (0.0, 0.0, 0.0);
    for (i, v) in x.iter().enumerate() {
        let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n).cos();
        let a = std::f64::consts::TAU * hz as f64 * i as f64 / SR as f64;
        re += *v as f64 * w * a.cos();
        im += *v as f64 * w * a.sin();
        ws += w;
    }
    (re * re + im * im).sqrt() * 2.0 / ws
}

pub(crate) fn db(x: f64) -> f64 {
    20.0 * x.max(1e-12).log10()
}

/// `frames` frames recorded at `SR`: a low tone at 0.02 and a high one at 0.3 cycles per frame.
pub(crate) fn low_and_high(frames: usize) -> Vec<f32> {
    (0..frames)
        .map(|i| {
            let t = i as f64;
            (0.4 * (std::f64::consts::TAU * 0.02 * t).sin() + 0.4 * (std::f64::consts::TAU * 0.3 * t).sin()) as f32
        })
        .collect()
}

/// A library whose first user slot holds `data` recorded at `SR`, so MIDI 36 plays it a frame per sample.
pub(crate) fn user_lib(data: &[f32]) -> SampleLibrary {
    let mut lib = SampleLibrary::new();
    lib.set_user(0, data, midi_to_hz(SAMPLE_ROOT_DEFAULT) * data.len() as f32 / SR);
    lib
}

pub(crate) fn sample_params(mode: OscMode, loop_mode: SampleLoop) -> OscParams {
    OscParams {
        mode,
        bank: NUM_BUILTIN_SAMPLES,
        level: 1.0,
        pan: 0.0,
        unison: 1,
        smp_loop: loop_mode,
        ..Default::default()
    }
}

/// Left channel of `n` samples of a note at `midi`; `setup` runs after note-on.
pub(crate) fn play(p: &OscParams, lib: &SampleLibrary, midi: f32, n: usize, setup: impl Fn(&mut OscState)) -> Vec<f32> {
    let wt = WavetableLibrary::new();
    let mut rng = Rng::new(5);
    let mut osc = OscState::new();
    osc.note_on(p, &mut rng, false);
    setup(&mut osc);
    (0..n)
        .map(|_| {
            osc.process_sample(
                p,
                midi_to_hz(midi),
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                &wt,
                lib,
                SR,
                &mut rng,
            )
            .0
        })
        .collect()
}

/// Level of the fold-down of the 0.3 tone (0.2 of the rate at 4x) against the kept 0.08 tone, in dB.
fn alias_below_kept(out: &[f32]) -> f64 {
    let kept = db(tone(out, 0.08 * SR));
    assert!(kept > -30.0, "the low tone plays: {kept} dB");
    db(tone(out, 0.2 * SR)) - kept
}

#[test]
fn sample_mode_two_octaves_up_does_not_alias() {
    let lib = user_lib(&low_and_high(96_000));
    let p = sample_params(OscMode::Sample, SampleLoop::OneShot);
    let out = play(&p, &lib, SAMPLE_ROOT_DEFAULT + 24.0, 20_000, |_| {});
    let a = alias_below_kept(&out[1000..17_384]);
    assert!(a < -60.0, "aliased energy {a} dB");
}

#[test]
fn granular_grains_two_octaves_up_do_not_alias() {
    let lib = user_lib(&low_and_high(96_000));
    let p = OscParams {
        gran_density: 40.0,
        gran_len_ms: 80.0,
        // the playhead holds still, so every grain starts the low tone in the same phase
        scan: 0.0,
        ..sample_params(OscMode::Granular, SampleLoop::Forward)
    };
    let out = play(&p, &lib, SAMPLE_ROOT_DEFAULT + 24.0, 24_000, |_| {});
    let a = alias_below_kept(&out[4000..20_384]);
    assert!(a < -60.0, "aliased energy {a} dB");
}

#[test]
fn multisample_zone_two_octaves_up_does_not_alias() {
    let mut lib = SampleLibrary::new();
    let pcm = low_and_high(96_000);
    lib.multi.begin(0, &rec(0, 127, 1, 127, 48, 0), 1, "Hi", 1);
    assert!(lib.multi.sample_begin(0, 0, pcm.len(), 1, SR, false));
    lib.multi.sample_data(0, 0, 0, &pcm);
    let p = OscParams {
        unison: 1,
        ..sample_params(OscMode::Multisample, SampleLoop::OneShot)
    };
    let out = play(&p, &lib, 72.0, 20_000, |o| {
        (o.ms.key, o.ms.vel, o.ms.held) = (72, 1.0, true)
    });
    let a = alias_below_kept(&out[1000..17_384]);
    assert!(a < -60.0, "aliased energy {a} dB");
}

#[test]
fn unity_speed_is_transparent_below_the_top_octave() {
    let data: Vec<f32> = (0..48_000)
        .map(|i| (0.5 * (std::f64::consts::TAU * 0.05 * i as f64).sin()) as f32)
        .collect();
    let lib = user_lib(&data);
    let p = sample_params(OscMode::Sample, SampleLoop::OneShot);
    let out = play(&p, &lib, SAMPLE_ROOT_DEFAULT, 20_000, |_| {});
    let err = out[100..20_000]
        .iter()
        .zip(&data[100..20_000])
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(err < 2e-3, "{err}");
}

fn ramp(n: usize) -> Vec<f32> {
    (0..n).map(|i| i as f32 / n as f32).collect()
}

fn max_step(x: &[f32]) -> f32 {
    x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max)
}

/// Runs `n` samples; `held(i)` is the key state at sample `i`, `knobs(i)` the parameters.
fn play_with(
    lib: &SampleLibrary,
    midi: f32,
    n: usize,
    held: impl Fn(usize) -> bool,
    knobs: impl Fn(usize) -> OscParams,
) -> (Vec<f32>, Vec<usize>) {
    let wt = WavetableLibrary::new();
    let mut rng = Rng::new(5);
    let mut osc = OscState::new();
    osc.note_on(&knobs(0), &mut rng, false);
    let mut grains = Vec::with_capacity(n);
    let out = (0..n)
        .map(|i| {
            osc.ms.held = held(i);
            let s = osc
                .process_sample(
                    &knobs(i),
                    midi_to_hz(midi),
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    &wt,
                    lib,
                    SR,
                    &mut rng,
                )
                .0;
            grains.push(osc.grain_positions().count());
            s
        })
        .collect();
    (out, grains)
}

#[test]
fn loop_crossfade_removes_the_wrap_discontinuity() {
    // 177.5 cycles in the loop: the loop end meets its start in opposite phase
    let f = 177.5 / 14_400.0;
    let data: Vec<f32> = (0..48_000)
        .map(|i| (0.5 * (std::f64::consts::TAU * f * i as f64 + 1.0).sin()) as f32)
        .collect();
    let lib = user_lib(&data);
    let p = OscParams {
        smp_loop_start: 0.3,
        smp_loop_end: 0.6,
        ..sample_params(OscMode::Sample, SampleLoop::Forward)
    };
    let hard = play(&p, &lib, SAMPLE_ROOT_DEFAULT, 60_000, |_| {});
    assert!(
        max_step(&hard[28_000..]) > 0.5,
        "the bare loop clicks: {}",
        max_step(&hard[28_000..])
    );
    let mut soft = p;
    soft.sx.xfade = 1.0;
    let out = play(&soft, &lib, SAMPLE_ROOT_DEFAULT, 60_000, |_| {});
    let step = max_step(&out[100..]);
    assert!(step < 0.06, "crossfaded loop steps by {step}");
    assert!(out[40_000..].iter().any(|v| v.abs() > 0.3), "still sounding");
}

#[test]
fn loop_crossfade_holds_on_the_first_backward_wrap() {
    // A loop from the sample start fades from past its end; a voice moving backwards reaches the loop
    // start before it has ever wrapped
    let f = 177.5 / 14_400.0;
    let data: Vec<f32> = (0..48_000)
        .map(|i| (0.5 * (std::f64::consts::TAU * f * i as f64 + 1.0).sin()) as f32)
        .collect();
    let lib = user_lib(&data);
    let mut p = OscParams {
        smp_loop_start: 0.0,
        smp_loop_end: 0.3,
        smp_reverse: true,
        ..sample_params(OscMode::Sample, SampleLoop::Forward)
    };
    let hard = play(&p, &lib, SAMPLE_ROOT_DEFAULT, 60_000, |_| {});
    assert!(max_step(&hard[47_000..49_000]) > 0.5, "the bare wrap clicks");
    // REVERSE on a forward loop, and a reverse loop after its first forward pass
    for (mode, rev) in [(SampleLoop::Forward, true), (SampleLoop::Reverse, false)] {
        p.smp_loop = mode;
        p.smp_reverse = rev;
        p.sx.xfade = 1.0;
        let out = play(&p, &lib, SAMPLE_ROOT_DEFAULT, 80_000, |_| {});
        let step = max_step(&out[100..]);
        assert!(step < 0.06, "{mode:?}: crossfaded loop steps by {step}");
    }
}

#[test]
fn edge_fade_removes_the_start_and_stop_clicks() {
    let lib = user_lib(&[0.8; 4800]);
    let p = sample_params(OscMode::Sample, SampleLoop::OneShot);
    let hard = play(&p, &lib, SAMPLE_ROOT_DEFAULT, 6000, |_| {});
    assert!(max_step(&hard) > 0.7);
    let mut soft = p;
    soft.sx.edge_fade_ms = 5.0;
    let out = play(&soft, &lib, SAMPLE_ROOT_DEFAULT, 6000, |_| {});
    let step = max_step(&out);
    assert!(step < 0.01, "edge-faded one-shot steps by {step}");
    assert!(
        (out[2400] - 0.8).abs() < 1e-3,
        "full level between the fades: {}",
        out[2400]
    );
    assert!(out[4800..].iter().all(|v| *v == 0.0));
}

#[test]
fn tailed_loops_the_second_half_without_a_step() {
    let lib = user_lib(&ramp(4800));
    let p = sample_params(OscMode::Sample, SampleLoop::Tailed);
    let out = play(&p, &lib, SAMPLE_ROOT_DEFAULT, 20_000, |_| {});
    assert!(out[100] < 0.05, "starts at the start marker");
    assert!(out[4800..].iter().all(|v| *v > 0.45), "loops the second half");
    assert!(out[4800..].iter().any(|v| *v < 0.6) && out[4800..].iter().any(|v| *v > 0.9));
    assert!(max_step(&out[1..]) < 0.01, "{}", max_step(&out[1..]));
}

#[test]
fn exit_on_release_plays_out_to_the_sample_end() {
    let lib = user_lib(&ramp(4800));
    let mut p = OscParams {
        smp_loop_start: 0.2,
        smp_loop_end: 0.4,
        ..sample_params(OscMode::Sample, SampleLoop::Forward)
    };
    let (held, _) = play_with(&lib, SAMPLE_ROOT_DEFAULT, 9000, |i| i < 3000, |_| p);
    assert!(
        held[3000..].iter().all(|v| *v < 0.401),
        "without the option the loop holds"
    );
    p.sx.exit_on_release = true;
    let (out, _) = play_with(&lib, SAMPLE_ROOT_DEFAULT, 9000, |i| i < 3000, |_| p);
    assert!(out[1000..3000].iter().all(|v| *v < 0.401), "loops while held");
    assert!(
        out[3000..].iter().any(|v| *v > 0.95),
        "plays on to the end after release"
    );
    assert!(out[8000..].iter().all(|v| *v == 0.0), "and stops there");
}

#[test]
fn crossed_loop_markers_play_the_loop_backwards() {
    let lib = user_lib(&ramp(4800));
    let p = OscParams {
        smp_loop_start: 0.6,
        smp_loop_end: 0.4,
        ..sample_params(OscMode::Sample, SampleLoop::Forward)
    };
    let out = play(&p, &lib, SAMPLE_ROOT_DEFAULT, 12_000, |_| {});
    let tail = &out[4000..];
    assert!(tail.iter().all(|v| *v >= 0.399 && *v <= 0.601));
    let downs = tail.windows(2).filter(|w| w[1] < w[0]).count();
    assert!(downs > tail.len() * 9 / 10, "{downs}");
}

#[test]
fn relative_and_linked_loops_move_with_their_markers() {
    let lib = user_lib(&ramp(4800));
    let mut p = OscParams {
        smp_start: 0.2,
        smp_loop_start: 0.1,
        smp_loop_end: 0.3,
        ..sample_params(OscMode::Sample, SampleLoop::Forward)
    };
    p.sx.relative = true;
    let out = play(&p, &lib, SAMPLE_ROOT_DEFAULT, 12_000, |_| {});
    assert!(
        out[4000..].iter().all(|v| *v >= 0.299 && *v <= 0.501),
        "loop follows START"
    );
    let mut q = OscParams {
        smp_loop_start: 0.5,
        smp_loop_end: 0.55,
        ..sample_params(OscMode::Sample, SampleLoop::Forward)
    };
    q.sx.link = true;
    q.sx.link_len = 0.2;
    let out = play(&q, &lib, SAMPLE_ROOT_DEFAULT, 12_000, |_| {});
    assert!(
        out[4000..].iter().all(|v| *v >= 0.499 && *v <= 0.701),
        "loop end keeps the length"
    );
    assert!(out[4000..].iter().any(|v| *v > 0.65));
}

#[test]
fn scan_sign_and_reverse_act_live_and_range_scales() {
    let lib = user_lib(&ramp(48_000));
    let p = sample_params(OscMode::Sample, SampleLoop::OneShot);
    let back = OscParams { scan: -1.0, ..p };
    let (out, _) = play_with(
        &lib,
        SAMPLE_ROOT_DEFAULT,
        4000,
        |_| true,
        |i| if i < 2000 { p } else { back },
    );
    assert!(out[1999] > out[1000], "forward first");
    assert!(out[3999] < out[2500] && out[3999] > 0.0, "then back from where it was");
    let rev = OscParams { smp_reverse: true, ..p };
    let (out, _) = play_with(
        &lib,
        SAMPLE_ROOT_DEFAULT,
        4000,
        |_| true,
        |i| if i < 2000 { p } else { rev },
    );
    assert!(out[3999] < out[2500]);
    let mut wide = p;
    wide.sx.scan_range = 1;
    let out = play(&wide, &lib, SAMPLE_ROOT_DEFAULT, 1001, |_| {});
    assert!(
        (out[1000] - 2000.0 / 48_000.0).abs() < 1e-4,
        "+/-400 % doubles the speed: {}",
        out[1000]
    );
}

#[test]
fn length_to_bpm_plays_the_region_in_the_division() {
    let lib = user_lib(&ramp(48_000));
    let mut p = OscParams {
        host_bpm: 120.0,
        ..sample_params(OscMode::Sample, SampleLoop::OneShot)
    };
    p.sx.len_to_bpm = true;
    // one bar at 120 BPM is 2 s: half the region in 1 s, on any key
    p.sx.len_beats = 16;
    for midi in [36.0, 60.0] {
        let out = play(&p, &lib, midi, 48_001, |_| {});
        assert!((out[48_000] - 0.5).abs() < 1e-3, "key {midi}: {}", out[48_000]);
    }
}

fn granular(loop_mode: SampleLoop) -> OscParams {
    OscParams {
        gran_density: 50.0,
        gran_len_ms: 100.0,
        ..sample_params(OscMode::Granular, loop_mode)
    }
}

#[test]
fn granular_jump_start_max_grains_and_spawn_patterns() {
    let lib = user_lib(&ramp(48_000));
    let p = OscParams {
        unison: 4,
        ..granular(SampleLoop::Forward)
    };
    let (_, n) = play_with(&lib, SAMPLE_ROOT_DEFAULT, 4800, |_| true, |_| p);
    assert_eq!(n[0], 4, "every voice spawns together");
    let mut even = p;
    even.sx.spawn = crate::sample_play::SPAWN_EVEN;
    let (_, n) = play_with(&lib, SAMPLE_ROOT_DEFAULT, 4800, |_| true, |_| even);
    assert_eq!(n[0], 1, "one voice at the period start");
    assert_eq!(n[900], 4, "all four within the period: {}", n[900]);
    let mut jump = p;
    jump.sx.jump_start = true;
    let (_, n) = play_with(&lib, SAMPLE_ROOT_DEFAULT, 10, |_| true, |_| jump);
    // 100 ms grains every 20 ms: five spawns' worth from the first sample
    assert_eq!(n[0], 20, "{}", n[0]);
    let mut capped = p;
    capped.sx.max_grains = 3.0;
    let (_, n) = play_with(&lib, SAMPLE_ROOT_DEFAULT, 9600, |_| true, |_| capped);
    assert!(n.iter().all(|c| *c <= 3) && n[9000] == 3);
}

#[test]
fn granular_density_and_length_modes() {
    let lib = user_lib(&ramp(48_000));
    let count = |p: &OscParams| play_with(&lib, SAMPLE_ROOT_DEFAULT, 24_000, |_| true, |_| *p).1[23_999];
    let mut g = granular(SampleLoop::Forward);
    g.sx.density_mode = crate::sample_play::DENSITY_GRAINS;
    g.sx.density_grains = 6.0;
    assert!((5..=7).contains(&count(&g)), "{}", count(&g));
    g.gran_len_ms = 40.0;
    assert!(
        (5..=7).contains(&count(&g)),
        "constant overlap when the length changes: {}",
        count(&g)
    );
    let mut s = granular(SampleLoop::Forward);
    s.host_bpm = 120.0;
    s.sx.density_mode = crate::sample_play::DENSITY_SYNC;
    s.sx.density_div = 8; // 1/8 at 120 BPM: 250 ms
    s.sx.length_mode = crate::sample_play::LENGTH_PERCENT;
    s.sx.length_pct = 2.0;
    assert!((2..=3).contains(&count(&s)), "{}", count(&s));
    s.sx.length_mode = crate::sample_play::LENGTH_SYNC;
    s.sx.length_div = 11; // 1/4: 500 ms
    assert!((2..=3).contains(&count(&s)), "{}", count(&s));
}

#[test]
fn loop_grains_stay_in_the_loop_and_reverse_grains_run_backwards() {
    let lib = user_lib(&ramp(48_000));
    let mut p = OscParams {
        smp_loop_start: 0.4,
        smp_loop_end: 0.45,
        scan: 0.0,
        ..granular(SampleLoop::Forward)
    };
    p.sx.loop_grains = true;
    let wt = WavetableLibrary::new();
    let mut rng = Rng::new(9);
    let mut osc = OscState::new();
    osc.note_on(&p, &mut rng, false);
    let mut seen = 0;
    for _ in 0..24_000 {
        osc.process_sample(
            &p,
            midi_to_hz(SAMPLE_ROOT_DEFAULT),
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            &wt,
            &lib,
            SR,
            &mut rng,
        );
        for g in osc.grain_positions() {
            assert!((0.3999..=0.4501).contains(&g), "{g}");
            seen += 1;
        }
    }
    assert!(seen > 1000);
    // the grains read the ramp, so the output falls while every grain runs backwards
    let mut r = OscParams {
        unison: 1,
        gran_density: 5.0,
        ..granular(SampleLoop::Forward)
    };
    r.smp_start = 0.5;
    r.scan = 0.0;
    r.sx.reverse_grains = true;
    // a rectangular window, so the level follows the ramp alone
    r.sx.win_amount = 0.0;
    let out = play(&r, &lib, SAMPLE_ROOT_DEFAULT, 4000, |_| {});
    let falls = out[200..4000].windows(2).filter(|w| w[1] < w[0]).count();
    assert!(falls > 3700, "{falls}");
}

#[test]
fn tempo_lock_scales_the_granular_scan_not_the_grain_pitch() {
    let lib = user_lib(&ramp(48_000));
    let base = OscParams {
        scan: 1.0,
        ..granular(SampleLoop::Forward)
    };
    let locked = OscParams {
        smp_tempo_sync: true,
        smp_bpm: 120.0,
        host_bpm: 240.0,
        ..base
    };
    let head = |p: &OscParams| {
        let wt = WavetableLibrary::new();
        let mut rng = Rng::new(9);
        let mut osc = OscState::new();
        osc.note_on(p, &mut rng, false);
        for _ in 0..4800 {
            osc.process_sample(
                p,
                midi_to_hz(SAMPLE_ROOT_DEFAULT),
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                &wt,
                &lib,
                SR,
                &mut rng,
            );
        }
        osc.playhead
    };
    assert!((head(&base) - 0.1).abs() < 1e-3, "{}", head(&base));
    assert!((head(&locked) - 0.2).abs() < 1e-3, "{}", head(&locked));
    // one grain at a time over a held playhead: the grain reads one frame per sample either way
    let one = |p: OscParams| OscParams {
        gran_density: 2.0,
        gran_len_ms: 400.0,
        scan: 0.0,
        ..p
    };
    let a = play(&one(base), &lib, SAMPLE_ROOT_DEFAULT, 4000, |_| {});
    let b = play(&one(locked), &lib, SAMPLE_ROOT_DEFAULT, 4000, |_| {});
    let slope = |x: &[f32]| (x[3000] - x[2000]) / 1000.0;
    assert!((slope(&a) - slope(&b)).abs() < 1e-7, "{} vs {}", slope(&a), slope(&b));
}

#[test]
fn a_position_warp_leaves_the_audio_before_the_loop_start_alone() {
    use crate::osc::WarpMode;
    let lib = user_lib(&ramp(4800));
    let dry = OscParams {
        smp_loop_start: 0.5,
        smp_loop_end: 0.9,
        ..sample_params(OscMode::Sample, SampleLoop::Forward)
    };
    let a = play(&dry, &lib, SAMPLE_ROOT_DEFAULT, 2200, |_| {});
    assert!(a[2100] > 0.4, "dry plays the opening ramp: {}", a[2100]);
    let mut fails = Vec::new();
    for m in 0..64u8 {
        let mode = WarpMode::from_u8(m);
        if mode == WarpMode::Off || !mode.needs_cycle() {
            continue;
        }
        let warped = OscParams {
            warp1_mode: mode,
            warp1_amt: 0.6,
            ..dry
        };
        let b = play(&warped, &lib, SAMPLE_ROOT_DEFAULT, 2200, |_| {});
        let worst = a[100..]
            .iter()
            .zip(&b[100..])
            .map(|(x, y)| (x - y).abs())
            .fold(0.0, f32::max);
        if worst >= 1e-3 {
            fails.push(format!(
                "{mode:?}: {worst:.3} (at 1000: {:.3} vs {:.3})",
                b[1000], a[1000]
            ));
        }
    }
    assert!(
        fails.is_empty(),
        "the warp changed the opening before the loop:\n{}",
        fails.join("\n")
    );
}
