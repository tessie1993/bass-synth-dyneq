use super::sampler::{Pad, PAD_BASE_NOTE};
use super::*;
use crate::BassSynthEngine;

const SR: f32 = 48_000.0;

fn burst(s: &mut Session) -> i32 {
    let data: Vec<f32> = (0..2400).map(|i| 0.5 * ((i as f32 * 0.37).sin() + (i as f32 * 0.011).sin())).collect();
    let id = s.pool.alloc(data.len(), 1, SR);
    s.pool.write(id as usize, 0, 0, &data);
    id
}

fn sampler_track(s: &mut Session, smp: i32) -> usize {
    let t = s.add_track(TrackKind::Sampler) as usize;
    s.tracks[t].sampler.pads[0] = Pad { sample: smp, ..Default::default() };
    t
}

fn hit(s: &mut Session, t: usize) {
    let Session { tracks, pool, .. } = s;
    tracks[t].sampler.note_on(PAD_BASE_NOTE, 1.0, pool, SR);
}

fn render(s: &mut Session, n: usize) -> Vec<(f32, f32)> {
    (0..n).map(|_| {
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
    assert!(out.iter().any(|x| x.0.abs() > 1e-3), "delay return should sound with the fader down");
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
    s.midi_clip_mut(c as usize).unwrap().set_notes(&[0.0, 200.0, PAD_BASE_NOTE as f32, 1.0, 0.0, 960.0, 200.0, PAD_BASE_NOTE as f32, 0.8, 0.0]);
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
