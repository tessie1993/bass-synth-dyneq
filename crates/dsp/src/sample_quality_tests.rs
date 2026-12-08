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
