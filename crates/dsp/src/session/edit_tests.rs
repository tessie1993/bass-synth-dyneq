use super::*;

const SR: f32 = 48_000.0;

fn dc(s: &mut Session, v: f32, frames: usize) -> i32 {
    let id = s.pool.alloc(frames, 1, SR);
    s.pool.write(id as usize, 0, 0, &vec![v; frames]);
    id
}

fn run(s: &mut Session, n: usize) -> Vec<f32> {
    (0..n).map(|_| s.process_sample(120.0).l).collect()
}

#[test]
fn stop_fades_audio_out_in_about_5_ms() {
    let mut s = Session::new(SR);
    let t = s.add_track(TrackKind::Audio) as usize;
    let c = {
        let id = dc(&mut s, 0.5, 96_000);
        s.new_audio_clip(id)
    } as u32;
    s.add_placement(t, ClipRef::Audio(c), 0.0, 8.0 * PPQN, 0.0, false);
    s.play();
    run(&mut s, 1000);
    s.stop();
    let out = run(&mut s, 600);
    let n = (XFADE_S * SR as f64) as usize;
    assert!(out[0] > 0.4);
    assert!(out.windows(2).take(n).all(|w| w[1] <= w[0] + 1e-6));
    assert!(out[n / 2] > 0.1 && out[n / 2] < 0.4);
    assert!(out[n + 2..].iter().all(|v| v.abs() < 1e-6));
}

#[test]
fn adjacent_audio_placements_crossfade() {
    let mut s = Session::new(SR);
    let t = s.add_track(TrackKind::Audio) as usize;
    let a = {
        let id = dc(&mut s, 0.5, 96_000);
        s.new_audio_clip(id)
    } as u32;
    let b = {
        let id = dc(&mut s, -0.5, 96_000);
        s.new_audio_clip(id)
    } as u32;
    s.add_placement(t, ClipRef::Audio(a), 0.0, PPQN, 0.0, false);
    s.add_placement(t, ClipRef::Audio(b), PPQN, PPQN, 0.0, false);
    s.play();
    let out = run(&mut s, 48_000);
    let edge = 24_000;
    let max_step = out[edge - 1000..edge + 1000]
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0, f32::max);
    assert!(max_step < 0.01, "step {max_step}");
    assert!(out[edge + 300] < -0.45);
}

#[test]
fn warp_markers_keep_full_precision() {
    let mut s = Session::new(SR);
    let c = {
        let id = dc(&mut s, 0.1, 480_000);
        s.new_audio_clip(id)
    } as usize;
    s.set_warp(c, true, 120.0);
    let clip = s.audio_clip_mut(c).unwrap();
    assert!(clip.set_marker(1, 123_456.789_012_345, 2.000_000_123_456));
    assert_eq!(clip.markers[1].sample, 123_456.789_012_345);
    assert_eq!(clip.markers[1].beat, 2.000_000_123_456);
    assert!(!clip.set_marker(1, -5.0, 2.0));
    assert!(clip.set_marker(2, 470_000.0, 18.0));
    assert!(clip.remove_marker(1));
    assert!(!clip.remove_marker(1));
}

fn midi_track(s: &mut Session) -> (usize, u32) {
    let t = s.add_track(TrackKind::Sampler) as usize;
    let c = s.new_midi_clip(PPQN, true) as u32;
    s.midi_clip_mut(c as usize)
        .unwrap()
        .set_notes(&[0.0, 240.0, 36.0, 1.0, 0.0, 500.0, 200.0, 38.0, 0.5, 0.0]);
    (t, c)
}

#[test]
fn split_and_duplicate_placements() {
    let mut s = Session::new(SR);
    let (t, c) = midi_track(&mut s);
    let p = s.add_placement(t, ClipRef::Midi(c), 0.0, 4.0 * PPQN, 0.0, false) as u32;
    let r = s.split_placement(p, 1000.0);
    assert!(r > 0);
    let (_, left) = s.placement(p).unwrap();
    let (_, right) = s.placement(r as u32).unwrap();
    assert_eq!(left.length, 1000.0);
    assert_eq!(
        (right.start, right.length, right.offset),
        (1000.0, 4.0 * PPQN - 1000.0, 1000.0)
    );
    assert_eq!(s.split_placement(p, 0.0), -1);
    let d = s.duplicate_placement(r as u32, f64::NAN);
    assert_eq!(s.placement(d as u32).unwrap().1.start, 4.0 * PPQN);
    let c2 = s.duplicate_clip(ClipRef::Midi(c));
    assert_eq!(
        s.midi_clips[c2 as usize].as_ref().unwrap().notes,
        s.midi_clips[c as usize].as_ref().unwrap().notes
    );
}

#[test]
fn consolidate_midi_keeps_what_played() {
    let mut s = Session::new(SR);
    let (t, c) = midi_track(&mut s);
    s.add_placement(t, ClipRef::Midi(c), 0.0, 2.0 * PPQN, 0.0, true);
    s.add_placement(t, ClipRef::Midi(c), 2.0 * PPQN, PPQN, 480.0, false);
    let id = s.consolidate(t, 0.0, 3.0 * PPQN);
    assert!(id > 0);
    assert_eq!(s.tracks[t].placements.len(), 1);
    let (_, p) = s.placement(id as u32).unwrap();
    let ClipRef::Midi(nc) = p.clip else { panic!() };
    let starts: Vec<(f64, u8)> = s.midi_clips[nc as usize]
        .as_ref()
        .unwrap()
        .notes
        .iter()
        .map(|n| (n.start, n.pitch))
        .collect();
    assert_eq!(
        starts,
        vec![
            (0.0, 36),
            (500.0, 38),
            (960.0, 36),
            (1460.0, 38),
            (1940.0, 38),
            (2400.0, 36)
        ]
    );
}

#[test]
fn quantize_and_transpose() {
    let mut s = Session::new(SR);
    let c = s.new_midi_clip(4.0 * PPQN, false) as usize;
    s.midi_clip_mut(c)
        .unwrap()
        .set_notes(&[10.0, 100.0, 60.0, 1.0, 0.0, 250.0, 100.0, 62.0, 1.0, 0.0]);
    s.quantize_midi(c, 240.0, 1.0, 0.0);
    let n = &s.midi_clips[c].as_ref().unwrap().notes;
    assert_eq!((n[0].start, n[1].start), (0.0, 240.0));
    s.quantize_midi(c, 240.0, 1.0, 1.0);
    assert_eq!(s.midi_clips[c].as_ref().unwrap().notes[1].start, 320.0);
    s.transpose_midi(c, 70);
    assert_eq!(
        s.midi_clips[c]
            .as_ref()
            .unwrap()
            .notes
            .iter()
            .map(|n| n.pitch)
            .collect::<Vec<_>>(),
        vec![127, 127]
    );
}

#[test]
fn reverse_region_makes_a_new_sample() {
    let mut s = Session::new(SR);
    let data: Vec<f32> = (0..100).map(|i| i as f32 / 100.0).collect();
    let id = s.pool.alloc(100, 1, SR);
    s.pool.write(id as usize, 0, 0, &data);
    let c = s.new_audio_clip(id) as usize;
    let n = s.reverse_region(c, 10.0, 20.0);
    assert!(n >= 0 && n != id);
    let smp = s.pool.get(n).unwrap();
    assert_eq!(smp.ch[0][10], data[19]);
    assert_eq!(smp.ch[0][19], data[10]);
    assert_eq!(smp.ch[0][50], data[50]);
    assert_eq!(s.pool.get(id).unwrap().ch[0][10], data[10]);
}

fn bounce_engine() -> (crate::BassSynthEngine, usize) {
    let mut e = crate::BassSynthEngine::new(SR);
    let s = &mut e.session;
    let id = s.pool.alloc(4800, 1, SR);
    s.pool.write(
        id as usize,
        0,
        0,
        &(0..4800).map(|i| 0.3 * (i as f32 * 0.05).sin()).collect::<Vec<_>>(),
    );
    let (t, c) = midi_track(s);
    s.tracks[t].kit_mut().unwrap().assign(36, 0, id);
    s.tracks[t].kit_mut().unwrap().assign(38, 0, id);
    s.add_placement(t, ClipRef::Midi(c), 0.0, 4.0 * PPQN, 0.0, true);
    s.chain_mut(t).unwrap().set(1455, 1.0);
    (e, t)
}

#[test]
fn bounce_is_deterministic_and_freeze_plays_it() {
    let (mut e, t) = bounce_engine();
    let a = e.bounce(t as i32, 0.0, 4.0 * PPQN, 1.0);
    let b = e.bounce(t as i32, 0.0, 4.0 * PPQN, 1.0);
    let (sa, sb) = (e.session.pool.get(a).unwrap(), e.session.pool.get(b).unwrap());
    assert!(sa.ch[0].iter().any(|v| v.abs() > 1e-3));
    assert_eq!(sa.ch, sb.ch);
    assert!(e.bounce(-1, 0.0, 4.0 * PPQN, 0.5) >= 0);
    let f = e.freeze_track(t, 1.0);
    assert!(f >= 0);
    assert!(e.session.tracks[t].frozen.is_some());
    e.session.play();
    let (mut l, mut r) = (vec![0.0; 128], vec![0.0; 128]);
    let mut peak = 0.0_f32;
    for _ in 0..100 {
        e.process_block(&mut l, &mut r);
        peak = l.iter().fold(peak, |m, v| m.max(v.abs()));
    }
    assert!(peak > 1e-3);
    assert_eq!(e.session.tracks[t].inst_voices(), 0);
    assert!(e.session.unfreeze(t));
    assert!(e.session.pool.get(f).is_none());
}

#[test]
fn bounce_pattern_renders_bars_plus_tail_and_keeps_user_tables() {
    let mut e = crate::BassSynthEngine::new(SR);
    e.set_param(1, 120.0);
    let table: Vec<f32> = (0..16 * 1024).map(|i| (i as f32 * 0.0123).sin()).collect();
    e.load_user_wavetable(&table);
    let before = {
        let mut p = vec![0.0; 64];
        e.get_wavetable_preview(crate::wavetable::NUM_WT_BANKS, 0, &mut p);
        p
    };
    let [l, r] = e.bounce_pattern(0.0, 2.0, 1.0);
    assert_eq!(l.len(), 3 * 96_000);
    assert_eq!(r.len(), l.len());
    let peak = |s: &[f32]| s.iter().fold(0.0_f32, |m, v| m.max(v.abs()));
    assert!(peak(&l[..2 * 96_000]) > 0.05);
    assert!(peak(&l[l.len() - 4800..]) < peak(&l[..2 * 96_000]) * 0.1);
    let [l2, _] = e.bounce_pattern(0.0, 2.0, 1.0);
    assert_eq!(l, l2);
    let mut after = vec![0.0; 64];
    e.get_wavetable_preview(crate::wavetable::NUM_WT_BANKS, 0, &mut after);
    assert_eq!(before, after);
    assert!(!e.pattern_playing);
    assert_eq!(e.bounce_pattern(44_100.0, 1.0, 0.0)[0].len(), 88_200);
}
