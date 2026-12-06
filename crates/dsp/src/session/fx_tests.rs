use super::sampler::PAD_BASE_NOTE;
use super::*;
use crate::BassSynthEngine;

const SR: f32 = 48_000.0;

fn burst(s: &mut Session) -> i32 {
    let data: Vec<f32> = (0..2400)
        .map(|i| 0.5 * ((i as f32 * 0.37).sin() + (i as f32 * 0.011).sin()))
        .collect();
    let id = s.pool.alloc(data.len(), 1, SR);
    s.pool.write(id as usize, 0, 0, &data);
    id
}

fn sampler_track(s: &mut Session, smp: i32) -> usize {
    let t = s.add_track(TrackKind::Sampler) as usize;
    s.tracks[t].kit_mut().unwrap().assign(36, 0, smp);
    t
}

fn hit(s: &mut Session, t: usize) {
    let Session { tracks, pool, .. } = s;
    tracks[t].kit_mut().unwrap().note_on(PAD_BASE_NOTE, 1.0, pool);
}

fn render(s: &mut Session, n: usize) -> Vec<(f32, f32)> {
    (0..n)
        .map(|_| {
            let o = s.process_sample(120.0);
            (o.l, o.r)
        })
        .collect()
}

fn last_audible(v: &[(f32, f32)], thr: f32) -> usize {
    v.iter().rposition(|x| x.0.abs() > thr || x.1.abs() > thr).unwrap_or(0)
}

#[test]
fn reverb_insert_lengthens_the_tail() {
    let tails: Vec<usize> = [false, true]
        .iter()
        .map(|&rev| {
            let mut s = Session::new(SR);
            let smp = burst(&mut s);
            let t = sampler_track(&mut s, smp);
            if rev {
                assert!(s.chain_mut(t).unwrap().set(1455, 1.0));
                s.chain_mut(t).unwrap().set(1459, 0.5);
            }
            hit(&mut s, t);
            last_audible(&render(&mut s, 96_000), 1e-4)
        })
        .collect();
    assert!(tails[1] > tails[0] + 4800, "{tails:?}");
}

#[test]
fn empty_chain_passes_audio_untouched() {
    let mut a = Session::new(SR);
    let mut b = Session::new(SR);
    for s in [&mut a, &mut b] {
        let smp = burst(s);
        let t = sampler_track(s, smp);
        hit(s, t);
    }
    b.chain_mut(1).unwrap().set(1455, 1.0);
    b.chain_mut(1).unwrap().set(1455, 0.0);
    let (ra, rb) = (render(&mut a, 4800), render(&mut b, 4800));
    assert_eq!(ra[..10], rb[..10]);
    assert!(b.chain(1).unwrap().rack.is_some());
    assert!(!a.chain(1).unwrap().live());
}

#[test]
fn send_a_adds_reverb_and_sleeps_after() {
    let mut s = Session::new(SR);
    let smp = burst(&mut s);
    let t = sampler_track(&mut s, smp);
    let dry = {
        let mut d = Session::new(SR);
        let smp = burst(&mut d);
        let t = sampler_track(&mut d, smp);
        hit(&mut d, t);
        last_audible(&render(&mut d, 48_000), 1e-4)
    };
    s.strip_mut(t).unwrap().send[0] = 0.8;
    hit(&mut s, t);
    let out = render(&mut s, 48_000);
    assert!(last_audible(&out, 1e-4) > dry + 4800);
    render(&mut s, 48_000 * 12);
    assert!(s.sends[0].fx.idle());
}

#[test]
fn pre_fader_send_ignores_fader() {
    let mut s = Session::new(SR);
    let smp = burst(&mut s);
    let t = sampler_track(&mut s, smp);
    {
        let st = s.strip_mut(t).unwrap();
        st.send[1] = 1.0;
        st.send_pre[1] = true;
        st.gain = 0.0;
        st.snap(true);
    }
    hit(&mut s, t);
    let out = render(&mut s, 48_000);
    assert!(
        out.iter().any(|x| x.0.abs() > 1e-3),
        "delay return should sound with the fader down"
    );
}

#[test]
fn track_keyed_compressor_ducks_from_another_track() {
    let level = |keyed: bool| {
        let mut s = Session::new(SR);
        let smp = burst(&mut s);
        let key = sampler_track(&mut s, smp);
        let tone: Vec<f32> = (0..48_000).map(|i| 0.3 * (i as f32 * 0.05).sin()).collect();
        let id = s.pool.alloc(tone.len(), 1, SR);
        s.pool.write(id as usize, 0, 0, &tone);
        let t = sampler_track(&mut s, id);
        s.strip_mut(key).unwrap().gain = 0.0;
        s.strip_mut(key).unwrap().snap(true);
        let c = s.chain_mut(t).unwrap();
        c.set(1460, 1.0);
        c.set(1461, -40.0);
        c.set(1462, 20.0);
        if keyed {
            let base = 2600 + 8 * 16;
            c.set(base, 1.0);
            c.set(base + 1, 128.0 + key as f32);
            c.set(base + 2, 1.0);
        }
        hit(&mut s, t);
        let mut acc = 0.0;
        for i in 0..24_000 {
            if i % 2400 == 0 {
                hit(&mut s, key);
            }
            let o = s.process_sample(120.0);
            if i > 4800 {
                acc += o.l.abs();
            }
        }
        acc
    };
    let (own, keyed) = (level(false), level(true));
    assert!(own > 0.0 && keyed > 0.0);
    assert!((own - keyed).abs() > own * 0.05, "own {own} keyed {keyed}");
}

fn engine_with_sends(block: usize, n: usize) -> Vec<f32> {
    let mut e = BassSynthEngine::new(SR);
    let s = &mut e.session;
    let smp = burst(s);
    let a = sampler_track(s, smp);
    let b = sampler_track(s, smp);
    let c = s.new_midi_clip(4.0 * PPQN, true);
    s.midi_clip_mut(c as usize).unwrap().set_notes(&[
        0.0,
        200.0,
        PAD_BASE_NOTE as f32,
        1.0,
        0.0,
        960.0,
        200.0,
        PAD_BASE_NOTE as f32,
        0.8,
        0.0,
    ]);
    s.add_placement(a, ClipRef::Midi(c as u32), 0.0, 16.0 * PPQN, 0.0, false);
    s.add_placement(b, ClipRef::Midi(c as u32), 480.0, 16.0 * PPQN, 0.0, false);
    s.strip_mut(a).unwrap().send[0] = 0.5;
    s.strip_mut(b).unwrap().send[1] = 0.5;
    let ch = s.chain_mut(b).unwrap();
    ch.set(1460, 1.0);
    ch.set(2600 + 8 * 16, 1.0);
    ch.set(2600 + 8 * 16 + 1, 128.0 + a as f32);
    let ch = s.chain_mut(a).unwrap();
    ch.set(2600 + 8 * 16, 1.0);
    ch.set(2600 + 8 * 16 + 1, 136.0);
    ch.set(1460, 1.0);
    s.play();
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
fn sends_and_track_sidechain_are_block_size_independent() {
    let a = engine_with_sends(32, 48_000);
    let b = engine_with_sends(128, 48_000);
    assert!(a.iter().any(|v| v.abs() > 0.01));
    assert!(a == b);
}

#[test]
fn synth_rack_reads_a_track_as_sidechain() {
    let mut e = BassSynthEngine::new(SR);
    let smp = burst(&mut e.session);
    let t = sampler_track(&mut e.session, smp);
    e.set_param(2600 + 8 * 16, 1.0);
    e.set_param(2600 + 8 * 16 + 1, 128.0 + t as f32);
    assert_eq!(e.fx.sc.track_mask, 1 << t);
    hit(&mut e.session, t);
    let (mut l, mut r) = (vec![0.0; 64], vec![0.0; 64]);
    e.process_block(&mut l, &mut r);
    assert!(e.session.taps()[t] != [0.0; 2]);
}

fn synth_arrangement(e: &mut BassSynthEngine, tracks: usize) -> Vec<usize> {
    let s = &mut e.session;
    let c = s.new_midi_clip(4.0 * PPQN, true);
    s.midi_clip_mut(c as usize).unwrap().set_notes(&[
        0.0, 400.0, 36.0, 0.9, 0.0, 0.0, 400.0, 43.0, 0.9, 0.0, 960.0, 400.0, 48.0, 0.9, 0.0, 960.0, 400.0, 55.0, 0.9,
        0.0,
    ]);
    let mut ids = Vec::new();
    for k in 0..tracks {
        let t = s.add_track(TrackKind::Synth);
        assert!(t > 0);
        let t = t as usize;
        s.synth_mut(t).unwrap().apply_preset(k + 1);
        s.add_placement(t, ClipRef::Midi(c as u32), 0.0, 16.0 * PPQN, 0.0, false);
        ids.push(t);
    }
    s.play();
    ids
}

fn render_engine(e: &mut BassSynthEngine, block: usize, n: usize) -> Vec<f32> {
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
fn up_to_three_extra_synth_tracks() {
    let mut s = Session::new(SR);
    for _ in 0..MAX_EXTRA_SYNTHS {
        assert!(s.add_track(TrackKind::Synth) > 0);
    }
    assert_eq!(s.add_track(TrackKind::Synth), -2);
    assert!(s.add_track(TrackKind::Sampler) > 0);
    assert!(s.synth_mut(0).is_none());
    assert!(s.synth_mut(1).unwrap().voice_only);
}

#[test]
fn extra_synth_track_plays_its_clip_and_sleeps() {
    let mut e = BassSynthEngine::new(SR);
    e.set_param(1929, 0.0);
    let ids = synth_arrangement(&mut e, 1);
    e.session.loop_on = false;
    let out = render_engine(&mut e, 128, 48_000);
    assert!(out.iter().any(|v| v.abs() > 0.01));
    e.session.stop();
    render_engine(&mut e, 128, 48_000 * 8);
    let t = &e.session.tracks[ids[0]];
    assert!(t.synth.as_ref().unwrap().active_voice_count() == 0);
    assert!(t.synth_quiet >= (SYNTH_SLEEP_S * SR) as u32);
}

#[test]
fn extra_synth_tracks_are_block_size_independent() {
    let run = |block| {
        let mut e = BassSynthEngine::new(SR);
        synth_arrangement(&mut e, 2);
        render_engine(&mut e, block, 24_576)
    };
    let (a, b) = (run(32), run(128));
    assert!(a.iter().any(|v| v.abs() > 0.01));
    assert!(a == b);
}

/// Cost of extra synth tracks and of sampler tracks with sends; prints, asserts nothing.
#[test]
#[ignore]
fn measure_track_costs() {
    use std::time::Instant;
    let secs = 10usize;
    let time = |e: &mut BassSynthEngine| {
        let t0 = Instant::now();
        render_engine(e, 128, 48_000 * secs);
        t0.elapsed().as_secs_f64() / secs as f64 * 100.0
    };
    let mut base = BassSynthEngine::new(SR);
    println!("empty session: {:.2} % of one core", time(&mut base));
    for n in [1usize, 2] {
        let mut e = BassSynthEngine::new(SR);
        let ids = synth_arrangement(&mut e, n);
        for &t in &ids {
            let syn = e.session.synth_mut(t).unwrap();
            syn.set_param(2, 0.0);
            syn.set_param(2401, 4.0);
        }
        let pct = time(&mut e);
        let voices: usize = ids
            .iter()
            .map(|&t| e.session.tracks[t].synth.as_ref().unwrap().active_voice_count())
            .sum();
        println!("{n} extra synth tracks playing: {pct:.2} % (voices sounding at the end: {voices})");
        e.session.stop();
        render_engine(&mut e, 128, 48_000 * 7);
        println!("{n} extra synth tracks idle: {:.2} %", time(&mut e));
    }
    println!("engine struct {} bytes", core::mem::size_of::<BassSynthEngine>());
    let mut e = BassSynthEngine::new(SR);
    let s = &mut e.session;
    let smp = burst(s);
    let c = s.new_midi_clip(PPQN, true);
    s.midi_clip_mut(c as usize).unwrap().set_notes(&[
        0.0,
        200.0,
        PAD_BASE_NOTE as f32,
        1.0,
        0.0,
        480.0,
        200.0,
        PAD_BASE_NOTE as f32,
        1.0,
        0.0,
    ]);
    for k in 0..4 {
        let t = sampler_track(s, smp);
        s.add_placement(t, ClipRef::Midi(c as u32), 0.0, 1e9, 0.0, false);
        s.strip_mut(t).unwrap().send = [0.3, 0.2];
        let ch = s.chain_mut(t).unwrap();
        ch.set(1460, 1.0);
        ch.set(1470, 1.0);
        if k == 0 {
            ch.set(270, 1.0);
        }
    }
    s.play();
    println!(
        "4 sampler tracks with comp+EQ inserts and 2 sends: {:.2} %",
        time(&mut e)
    );
}
