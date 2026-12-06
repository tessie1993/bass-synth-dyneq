use super::clips::WarpMode;
use super::sampler::PAD_BASE_NOTE;
use super::*;
use crate::BassSynthEngine;

const SR: f32 = 48_000.0;

fn load(s: &mut Session, data: &[f32], rate: f32) -> i32 {
    let id = s.pool.alloc(data.len(), 1, rate);
    assert!(id >= 0);
    s.pool.write(id as usize, 0, 0, data);
    id
}

fn sine(freq: f32, secs: f32, rate: f32) -> Vec<f32> {
    (0..(secs * rate) as usize)
        .map(|i| 0.5 * (core::f32::consts::TAU * freq * i as f32 / rate).sin())
        .collect()
}

fn run(s: &mut Session, n: usize, bpm: f32) -> Vec<(f32, f32)> {
    (0..n)
        .map(|_| {
            let o = s.process_sample(bpm);
            (o.l, o.r)
        })
        .collect()
}

fn run_events(s: &mut Session, n: usize, bpm: f32) -> Vec<(usize, NoteEvent)> {
    let mut out = Vec::new();
    for i in 0..n {
        s.process_sample(bpm);
        out.extend(s.events().iter().map(|&e| (i, e)));
    }
    out
}

fn nonzero(v: &[(f32, f32)]) -> (usize, usize, usize) {
    let idx: Vec<usize> = v
        .iter()
        .enumerate()
        .filter(|(_, x)| x.0.abs() > 1e-6)
        .map(|(i, _)| i)
        .collect();
    (idx.len(), *idx.first().unwrap_or(&0), *idx.last().unwrap_or(&0))
}

fn goertzel(x: &[f32], f: f32, rate: f32) -> f32 {
    let w = core::f32::consts::TAU * f / rate;
    let c = 2.0 * w.cos();
    let (mut s1, mut s2) = (0.0_f32, 0.0_f32);
    for &v in x {
        let s0 = v + c * s1 - s2;
        s2 = s1;
        s1 = s0;
    }
    s1 * s1 + s2 * s2 - c * s1 * s2
}

fn audio_session(data: &[f32], rate: f32) -> (Session, i32, i32) {
    let mut s = Session::new(SR);
    let smp = load(&mut s, data, rate);
    let tr = s.add_track(TrackKind::Audio);
    let clip = s.new_audio_clip(smp);
    (s, tr, clip)
}

#[test]
fn empty_session_is_idle() {
    let s = Session::new(SR);
    assert!(!s.engaged());
}

#[test]
fn unwarped_clip_length_is_independent_of_bpm() {
    let data = vec![0.5_f32; 12_000];
    let mut lens = Vec::new();
    for bpm in [90.0_f32, 150.0] {
        let (mut s, tr, clip) = audio_session(&data, 24_000.0);
        s.add_placement(tr as usize, ClipRef::Audio(clip as u32), 0.0, 100.0 * PPQN, 0.0, false);
        s.play();
        let out = run(&mut s, 48_000, bpm);
        let (n, first, _) = nonzero(&out);
        assert_eq!(first, 0);
        lens.push(n);
    }
    assert!((lens[0] as i64 - 24_000).abs() <= 2, "{lens:?}");
    assert_eq!(lens[0], lens[1]);
}

#[test]
fn warped_repitch_clip_lasts_its_beats() {
    let data = vec![0.5_f32; 48_000];
    for bpm in [100.0_f32, 140.0] {
        let (mut s, tr, clip) = audio_session(&data, SR);
        s.set_warp(clip as usize, true, 120.0);
        s.audio_clip_mut(clip as usize).unwrap().mode = WarpMode::RePitch;
        assert!((s.clip_original_bpm(clip as usize) - 120.0).abs() < 1e-9);
        s.add_placement(tr as usize, ClipRef::Audio(clip as u32), 0.0, 100.0 * PPQN, 0.0, false);
        s.play();
        let out = run(&mut s, 96_000, bpm);
        let (n, _, _) = nonzero(&out);
        let want = 2.0 * 60.0 / bpm as f64 * SR as f64;
        assert!((n as f64 - want).abs() <= 2.0, "bpm {bpm}: {n} vs {want}");
    }
}

#[test]
fn tempo_halve_double_scales_derived_tempo() {
    let data = vec![0.5_f32; 48_000];
    let (mut s, _, clip) = audio_session(&data, SR);
    s.set_warp(clip as usize, true, 100.0);
    s.audio_clip_mut(clip as usize).unwrap().scale_tempo(2.0);
    assert!((s.clip_original_bpm(clip as usize) - 200.0).abs() < 1e-9);
    s.audio_clip_mut(clip as usize).unwrap().scale_tempo(0.5);
    s.audio_clip_mut(clip as usize).unwrap().scale_tempo(0.5);
    assert!((s.clip_original_bpm(clip as usize) - 50.0).abs() < 1e-9);
}

fn dominant(out: &[(f32, f32)], rate: f32) -> f32 {
    let x: Vec<f32> = out.iter().map(|v| v.0).collect();
    let mut best = (0.0, 0.0);
    for f in [220.0, 330.0, 440.0, 660.0, 880.0] {
        let p = goertzel(&x, f, rate);
        if p > best.1 {
            best = (f, p);
        }
    }
    best.0
}

#[test]
fn beats_mode_keeps_slice_pitch() {
    let data = sine(440.0, 2.0, SR);
    for (bpm, gap_loop) in [(60.0_f32, false), (60.0, true), (240.0, false)] {
        let (mut s, tr, clip) = audio_session(&data, SR);
        s.set_warp(clip as usize, true, 120.0);
        {
            let c = s.audio_clip_mut(clip as usize).unwrap();
            c.mode = WarpMode::Beats;
            c.slice_grid = 0.5;
            c.loop_mode = gap_loop as u8;
            c.rebuild_slices();
        }
        s.add_placement(tr as usize, ClipRef::Audio(clip as u32), 0.0, 4.0 * PPQN, 0.0, false);
        s.play();
        let n = (4.0 * 60.0 / bpm * SR) as usize;
        let out = run(&mut s, n, bpm);
        assert_eq!(dominant(&out, SR), 440.0, "bpm {bpm}");
        let (nz, _, last) = nonzero(&out);
        assert!(nz > n / 3 && last > n * 9 / 10, "bpm {bpm}: {nz} {last}");
    }
    let (mut s, tr, clip) = audio_session(&data, SR);
    s.set_warp(clip as usize, true, 120.0);
    s.audio_clip_mut(clip as usize).unwrap().mode = WarpMode::RePitch;
    s.add_placement(tr as usize, ClipRef::Audio(clip as u32), 0.0, 4.0 * PPQN, 0.0, false);
    s.play();
    let out = run(&mut s, 24_000, 240.0);
    assert_eq!(dominant(&out, SR), 880.0);
}

#[test]
fn every_mode_has_its_own_engine() {
    let mut c = AudioClip::new(0);
    for m in [
        WarpMode::RePitch,
        WarpMode::Beats,
        WarpMode::Tones,
        WarpMode::Texture,
        WarpMode::Complex,
        WarpMode::ComplexPro,
    ] {
        c.mode = m;
        assert_eq!(c.engine_mode(), m);
        assert_eq!(WarpMode::from_u32(m as u32), m);
    }
}

#[test]
fn transients_slice_at_onsets() {
    let mut data = vec![0.0_f32; 48_000];
    for k in 0..4 {
        for i in 0..2000 {
            data[k * 12_000 + i] = 0.8 * (1.0 - i as f32 / 2000.0) * if i % 20 < 10 { 1.0 } else { -1.0 };
        }
    }
    let (mut s, _, clip) = audio_session(&data, SR);
    s.set_warp(clip as usize, true, 120.0);
    let n = s.detect_transients(clip as usize);
    assert_eq!(n, 4);
    let c = s.audio_clip_mut(clip as usize).unwrap();
    for (k, t) in c.transients.iter().enumerate() {
        assert!((t - (k * 12_000) as f64).abs() <= 256.0, "{t}");
    }
    c.slice_grid = 0.0;
    c.rebuild_slices();
    assert_eq!(c.slice_beats.len(), 4);
}

fn sine_track(s: &mut Session, start: f64) -> (i32, i32, i32) {
    let smp = load(s, &sine(300.0, 1.0, SR), SR);
    let tr = s.add_track(TrackKind::Audio);
    let clip = s.new_audio_clip(smp);
    let p = s.add_placement(tr as usize, ClipRef::Audio(clip as u32), start, 2.0 * PPQN, 0.0, false);
    (tr, clip, p)
}

#[test]
fn seek_into_middle_of_audio_clip_matches_continuous_play() {
    let mut a = Session::new(SR);
    sine_track(&mut a, PPQN);
    a.play();
    let full = run(&mut a, 48_000, 120.0);
    let mut b = Session::new(SR);
    sine_track(&mut b, PPQN);
    let seek = 30_000usize;
    b.seek(seek as f64 * 0.04);
    b.play();
    let part = run(&mut b, 48_000 - seek, 120.0);
    for i in 0..part.len() {
        assert!(
            (part[i].0 - full[seek + i].0).abs() < 1e-4,
            "at {i}: {} vs {}",
            part[i].0,
            full[seek + i].0
        );
    }
    assert!(part[0].0.abs() + part[1].0.abs() > 0.0);
}

fn midi_session(notes: &[f32], clip_len: f64, place_len: f64, looped: bool) -> Session {
    let mut s = Session::new(SR);
    let c = s.new_midi_clip(clip_len, looped);
    s.midi_clip_mut(c as usize).unwrap().set_notes(notes);
    assert!(s.add_placement(0, ClipRef::Midi(c as u32), 0.0, place_len, 0.0, false) > 0);
    s
}

#[test]
fn midi_notes_fire_on_exact_samples_and_seek_chases() {
    let notes = [
        0.0, 480.0, 40.0, 1.0, 0.0, 960.0, 960.0, 43.0, 0.8, 0.0, 1200.0, 100.0, 45.0, 0.5, 1.0,
    ];
    let mut s = midi_session(&notes, 4.0 * PPQN, 4.0 * PPQN, false);
    s.play();
    let ev = run_events(&mut s, 96_000, 120.0);
    let want = vec![
        (
            0,
            NoteEvent {
                on: true,
                note: 40,
                vel: 1.0,
            },
        ),
        (
            12_000,
            NoteEvent {
                on: false,
                note: 40,
                vel: 0.0,
            },
        ),
        (
            24_000,
            NoteEvent {
                on: true,
                note: 43,
                vel: 0.8,
            },
        ),
        (
            48_000,
            NoteEvent {
                on: false,
                note: 43,
                vel: 0.0,
            },
        ),
    ];
    assert_eq!(ev, want);
    let mut s = midi_session(&notes, 4.0 * PPQN, 4.0 * PPQN, false);
    s.seek(1200.0);
    s.play();
    let ev = run_events(&mut s, 48_000, 120.0);
    assert_eq!(
        ev[0],
        (
            0,
            NoteEvent {
                on: true,
                note: 43,
                vel: 0.8
            }
        )
    );
    assert_eq!(
        ev[1],
        (
            18_000,
            NoteEvent {
                on: false,
                note: 43,
                vel: 0.0
            }
        )
    );
}

#[test]
fn transport_loop_wraps_sample_accurately() {
    let notes = [0.0, 240.0, 50.0, 1.0, 0.0, 720.0, 480.0, 52.0, 1.0, 0.0];
    let mut s = midi_session(&notes, 4.0 * PPQN, 8.0 * PPQN, true);
    s.set_loop(true, 0.0, PPQN);
    s.play();
    let ev = run_events(&mut s, 24_000 * 3, 120.0);
    let ons: Vec<usize> = ev.iter().filter(|e| e.1.on && e.1.note == 50).map(|e| e.0).collect();
    assert_eq!(ons, vec![0, 24_000, 48_000]);
    let offs52: Vec<usize> = ev.iter().filter(|e| !e.1.on && e.1.note == 52).map(|e| e.0).collect();
    assert_eq!(offs52, vec![23_999, 47_999, 71_999]);

    let mut a = Session::new(SR);
    sine_track(&mut a, 0.0);
    a.set_loop(true, 0.0, PPQN);
    a.play();
    let out = run(&mut a, 48_000, 120.0);
    for i in 0..24_000 {
        assert!((out[i].0 - out[24_000 + i].0).abs() < 1e-4, "at {i}");
    }
}

#[test]
fn looped_midi_clip_repeats_inside_placement() {
    let notes = [0.0, 100.0, 60.0, 1.0, 0.0];
    let mut s = midi_session(&notes, PPQN, 3.0 * PPQN, true);
    s.play();
    let ev = run_events(&mut s, 96_000, 120.0);
    let ons: Vec<usize> = ev.iter().filter(|e| e.1.on).map(|e| e.0).collect();
    assert_eq!(ons, vec![0, 24_000, 48_000]);
}

fn build_rich(s: &mut Session) {
    let drum: Vec<f32> = (0..4800)
        .map(|i| (1.0 - i as f32 / 4800.0) * (i as f32 * 0.05).sin())
        .collect();
    let smp = load(s, &drum, 44_100.0);
    let st = s.add_track(TrackKind::Sampler) as usize;
    {
        use super::inst_drumkit::{lf, pf};
        let k = s.tracks[st].kit_mut().unwrap();
        k.assign(36, 0, smp);
        k.assign(37, 0, smp);
        k.layer_set(37, 0, lf::TRANSPOSE, 7.0);
        k.layer_set(37, 0, lf::REVERSE, 1.0);
        k.pad_set(37, pf::CHOKE, 1.0);
        k.assign(38, 0, smp);
        k.layer_set(38, 0, lf::TRANSPOSE, -5.0);
        k.layer_set(38, 0, lf::PAN, 0.5);
        k.pad_set(38, pf::CHOKE, 1.0);
    }
    let c = s.new_midi_clip(PPQN * 2.0, true);
    let b = PAD_BASE_NOTE as f32;
    s.midi_clip_mut(c as usize).unwrap().set_notes(&[
        0.0,
        100.0,
        b,
        1.0,
        0.0,
        480.0,
        100.0,
        b + 1.0,
        0.7,
        0.0,
        700.0,
        100.0,
        b + 2.0,
        0.9,
        0.0,
        1500.0,
        30.0,
        b,
        0.4,
        0.0,
    ]);
    s.add_placement(st, ClipRef::Midi(c as u32), 0.0, PPQN * 16.0, 0.0, false);
    let (tr, clip, _) = sine_track(s, 3.0 * PPQN);
    let ac = s.audio_clip_mut(clip as usize).unwrap();
    ac.fade_in = 0.01;
    ac.fade_out = 0.05;
    ac.transpose = 3.0;
    s.tracks[tr as usize].strip.pan = -0.4;
    let c0 = s.new_midi_clip(PPQN * 4.0, true);
    s.midi_clip_mut(c0 as usize)
        .unwrap()
        .set_notes(&[0.0, 400.0, 33.0, 0.9, 0.0, 960.0, 400.0, 36.0, 0.9, 0.0]);
    s.add_placement(0, ClipRef::Midi(c0 as u32), 0.0, PPQN * 16.0, 0.0, false);
    s.metronome.on = true;
}

#[test]
fn arrangement_render_is_deterministic() {
    let render = || {
        let mut s = Session::new(SR);
        build_rich(&mut s);
        s.play();
        let out = run(&mut s, 96_000, 128.0);
        assert!(nonzero(&out).0 > 10_000);
        out
    };
    assert_eq!(render(), render());
}

fn engine_render(block: usize, n: usize) -> Vec<f32> {
    let mut e = BassSynthEngine::new(SR);
    build_rich(&mut e.session);
    e.session.seek(500.0);
    e.session.play();
    let mut out = Vec::with_capacity(n * 2);
    let (mut l, mut r) = (vec![0.0; block], vec![0.0; block]);
    for _ in 0..n / block {
        e.process_block(&mut l, &mut r);
        for i in 0..block {
            out.push(l[i]);
            out.push(r[i]);
        }
    }
    out
}

#[test]
fn engine_render_is_block_size_independent_and_deterministic() {
    let a = engine_render(32, 48_000);
    let b = engine_render(128, 48_000);
    assert!(a.iter().any(|v| v.abs() > 0.01));
    assert!(a == b, "32 vs 128 frame blocks differ");
    assert!(engine_render(128, 48_000) == b);
}

#[test]
fn sampler_choke_group_silences_previous_pad() {
    let mut s = Session::new(SR);
    let smp = load(&mut s, &sine(200.0, 1.0, SR), SR);
    let mut sm = sampler::Sampler::default();
    sm.pads[0] = sampler::Pad {
        sample: smp,
        choke: 2,
        ..Default::default()
    };
    sm.pads[1] = sampler::Pad {
        sample: smp,
        choke: 2,
        ..Default::default()
    };
    sm.pads[2] = sampler::Pad {
        sample: smp,
        choke: 0,
        ..Default::default()
    };
    sm.note_on(PAD_BASE_NOTE, 1.0, &s.pool, SR);
    sm.note_on(PAD_BASE_NOTE + 2, 1.0, &s.pool, SR);
    for _ in 0..100 {
        sm.render(&s.pool, SR);
    }
    assert_eq!(sm.active_voices(), 2);
    sm.note_on(PAD_BASE_NOTE + 1, 1.0, &s.pool, SR);
    for _ in 0..(0.006 * SR) as usize {
        sm.render(&s.pool, SR);
    }
    assert_eq!(sm.active_voices(), 2, "pad 0 choked, pad 2 keeps ringing");
    sm.note_off(PAD_BASE_NOTE + 1, SR);
    assert_eq!(sm.active_voices(), 2, "one-shot pads ignore note off");
}

#[test]
fn sampler_keyed_loop_sustains_and_release_ends() {
    let mut s = Session::new(SR);
    let smp = load(&mut s, &sine(480.0, 0.02, SR), SR);
    let mut sm = sampler::Sampler::default();
    sm.keyed_mode = true;
    sm.keyed = sampler::Keyed {
        sample: smp,
        root: 60.0,
        loop_on: true,
        loop_start: 0.5,
        loop_end: 1.0,
        sustain: 0.8,
        release: 0.05,
        ..Default::default()
    };
    sm.note_on(72, 1.0, &s.pool, SR);
    let mut peak_late = 0.0_f32;
    for i in 0..48_000 {
        let (l, _) = sm.render(&s.pool, SR);
        if i > 40_000 {
            peak_late = peak_late.max(l.abs());
        }
    }
    assert!(peak_late > 0.3, "loop keeps sounding: {peak_late}");
    sm.note_off(72, SR);
    for _ in 0..(0.06 * SR) as usize {
        sm.render(&s.pool, SR);
    }
    assert_eq!(sm.active_voices(), 0);
    sm.keyed.loop_on = false;
    sm.note_on(60, 1.0, &s.pool, SR);
    for _ in 0..1000 {
        sm.render(&s.pool, SR);
    }
    assert_eq!(sm.active_voices(), 0, "no loop: ends with the sample");
}

#[test]
fn sampler_reverse_plays_backwards() {
    let mut s = Session::new(SR);
    let ramp: Vec<f32> = (0..1000).map(|i| i as f32 / 1000.0).collect();
    let smp = load(&mut s, &ramp, SR);
    let mut sm = sampler::Sampler::default();
    sm.pads[0] = sampler::Pad {
        sample: smp,
        reverse: true,
        start: 0.1,
        end: 0.9,
        ..Default::default()
    };
    sm.note_on(PAD_BASE_NOTE, 1.0, &s.pool, SR);
    let out: Vec<f32> = (0..900).map(|_| sm.render(&s.pool, SR).0).collect();
    assert!((out[100] - 0.799).abs() < 0.002, "{}", out[100]);
    assert!((out[500] - 0.399).abs() < 0.002, "{}", out[500]);
    assert!(out[800].abs() < 1e-6);
}

#[test]
fn audio_clip_fades_and_reverse() {
    let data = vec![0.5_f32; 48_000];
    let (mut s, tr, clip) = audio_session(&data, SR);
    {
        let c = s.audio_clip_mut(clip as usize).unwrap();
        c.fade_in = 0.1;
        c.fade_out = 0.2;
    }
    s.add_placement(tr as usize, ClipRef::Audio(clip as u32), 0.0, 2.0 * PPQN, 0.0, false);
    s.play();
    let out = run(&mut s, 48_000, 120.0);
    assert!((out[2400].0 - 0.25).abs() < 0.002, "{}", out[2400].0);
    assert!((out[10_000].0 - 0.5).abs() < 1e-3);
    assert!((out[48_000 - 4800].0 - 0.25).abs() < 0.002, "{}", out[43_200].0);

    let ramp: Vec<f32> = (0..48_000).map(|i| i as f32 / 48_000.0).collect();
    let (mut s, tr, clip) = audio_session(&ramp, SR);
    s.audio_clip_mut(clip as usize).unwrap().reverse = true;
    s.add_placement(tr as usize, ClipRef::Audio(clip as u32), 0.0, 2.0 * PPQN, 0.0, false);
    s.play();
    let out = run(&mut s, 48_000, 120.0);
    assert!((out[12_000].0 - 0.75).abs() < 1e-3, "{}", out[12_000].0);
}

#[test]
fn mute_and_solo() {
    let mut s = Session::new(SR);
    let (a, _, _) = sine_track(&mut s, 0.0);
    let (b, _, _) = sine_track(&mut s, 0.0);
    s.tracks[b as usize].strip.gain = 0.0;
    s.tracks[b as usize].strip.snap(true);
    s.play();
    let base = run(&mut s, 4_800, 120.0);
    s.tracks[b as usize].strip.solo = true;
    let soloed = run(&mut s, 4_800, 120.0);
    assert!(base.iter().any(|v| v.0.abs() > 0.1));
    assert!(
        soloed[4_000..].iter().all(|v| v.0.abs() < 1e-3),
        "other track silenced by solo"
    );
    s.tracks[b as usize].strip.solo = false;
    s.tracks[a as usize].strip.mute = true;
    let muted = run(&mut s, 4_800, 120.0);
    assert!(muted[4_000..].iter().all(|v| v.0.abs() < 1e-3));
    let g = s.tracks[a as usize].strip.current();
    assert!(g[0] < 1e-3);
    s.tracks[a as usize].strip.mute = false;
    let back = run(&mut s, 4_800, 120.0);
    assert!(back[1].0.abs() < 0.2, "gain ramps back in");
    assert!(back[4_000..].iter().any(|v| v.0.abs() > 0.4));
}

#[test]
fn metronome_clicks_on_exact_samples_with_bar_accent() {
    let mut s = Session::new(SR);
    s.metronome.on = true;
    s.seek(PPQN * 0.5);
    s.play();
    let out = run(&mut s, 24_000 * 5, 120.0);
    let onsets: Vec<usize> = (0..out.len())
        .filter(|&i| out[i].0 != 0.0 && (i == 0 || out[i - 1].0 == 0.0))
        .collect();
    assert_eq!(onsets, vec![12_000, 36_000, 60_000, 84_000, 108_000]);
    let accent = out[84_000].0;
    assert!(accent > out[12_000].0 * 1.5, "beat 4 starts the next bar");
    assert!((out[12_000].0 - 0.6 * 0.5).abs() < 1e-6);
}

#[test]
fn preview_plays_sample_once_at_its_rate() {
    let mut s = Session::new(SR);
    let smp = load(&mut s, &vec![0.25_f32; 2205], 22_050.0);
    s.preview.start(smp, 1.0);
    assert!(s.engaged());
    let out = run(&mut s, 10_000, 120.0);
    let (n, _, _) = nonzero(&out);
    assert!((n as i64 - 4800).abs() <= 2, "{n}");
    assert!(!s.engaged());
}

#[test]
fn placements_move_trim_remove() {
    let mut s = Session::new(SR);
    let (tr, _, p) = sine_track(&mut s, 0.0);
    let tr2 = s.add_track(TrackKind::Audio);
    assert!(s.move_placement(p as u32, tr2 as usize, PPQN));
    assert_eq!(s.placement(p as u32).unwrap().0, tr2 as usize);
    assert!(
        !s.move_placement(p as u32, 0, 0.0),
        "audio clips stay off the synth track"
    );
    assert!(s.trim_placement(p as u32, PPQN, PPQN * 0.5, 0.0, false));
    s.play();
    let out = run(&mut s, 48_000, 120.0);
    let (_, first, last) = nonzero(&out);
    assert_eq!(first, 24_001);
    assert!(last < 36_000 && last > 35_990, "{last}");
    assert!(s.remove_placement(p as u32));
    assert!(s.tracks[tr as usize].placements.is_empty());
    assert!(s.placement(p as u32).is_none());
}

#[test]
fn neutral_session_leaves_master_unchanged() {
    for preset in 0..crate::presets::NUM_PRESETS {
        let render = |engage: bool| {
            let mut e = BassSynthEngine::new(SR);
            e.apply_preset(preset);
            if engage {
                e.session.play();
                assert!(e.session.engaged());
            } else {
                assert!(!e.session.engaged());
            }
            e.note_on(33, 0.95);
            let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
            let mut acc = 0.0_f64;
            for _ in 0..80 {
                e.process_block(&mut l, &mut r);
                acc += l.iter().chain(r.iter()).map(|&v| (v as f64) * (v as f64)).sum::<f64>();
            }
            acc
        };
        let (a, b) = (render(false), render(true));
        let db = 10.0 * (b / a).log10();
        assert!(db.abs() < 0.01, "preset {preset}: {db} dB");
    }
}

#[test]
fn unwarped_clip_keeps_running_through_tempo_change() {
    let mut a = Session::new(SR);
    sine_track(&mut a, 0.0);
    a.play();
    let steady = run(&mut a, 20_000, 120.0);
    let mut b = Session::new(SR);
    sine_track(&mut b, 0.0);
    b.play();
    let mut changed = run(&mut b, 10_000, 120.0);
    changed.extend(run(&mut b, 10_000, 97.0));
    for i in 0..20_000 {
        assert!((steady[i].0 - changed[i].0).abs() < 1e-4, "at {i}");
    }
}

#[test]
fn stop_releases_held_notes() {
    let mut s = midi_session(&[0.0, 9600.0, 48.0, 1.0, 0.0], 4.0 * PPQN, 16.0 * PPQN, false);
    s.play();
    let ev = run_events(&mut s, 100, 120.0);
    assert_eq!(ev.len(), 1);
    s.stop();
    assert!(s.engaged());
    let ev = run_events(&mut s, 10, 120.0);
    assert_eq!(
        ev,
        vec![(
            0,
            NoteEvent {
                on: false,
                note: 48,
                vel: 0.0
            }
        )]
    );
    assert!(!s.engaged());
}

#[test]
fn warp_on_empty_region_stays_silent() {
    let (mut s, tr, clip) = audio_session(&[0.5; 100], SR);
    s.audio_clip_mut(clip as usize).unwrap().start = 100.0;
    s.set_warp(clip as usize, true, 120.0);
    assert!(!s.audio_clips[clip as usize].as_ref().unwrap().warp_valid());
    s.add_placement(tr as usize, ClipRef::Audio(clip as u32), 0.0, PPQN, 0.0, true);
    s.play();
    assert!(run(&mut s, 2_000, 120.0).iter().all(|v| v.0 == 0.0));
}
