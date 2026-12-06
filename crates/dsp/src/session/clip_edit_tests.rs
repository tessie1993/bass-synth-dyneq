use super::clips::{CtlPoint, Note, CTL_BEND, CTL_MOD};
use super::edit::*;
use super::*;

const SR: f32 = 48_000.0;

fn n(start: f64, len: f64, pitch: u8, sel: bool) -> SelNote {
    SelNote {
        note: Note {
            start,
            len,
            pitch,
            vel: 0.5,
            mute: false,
            chance: 1.0,
        },
        sel,
    }
}

fn dc(s: &mut Session, v: f32, frames: usize) -> i32 {
    let id = s.pool.alloc(frames, 1, SR);
    s.pool.write(id as usize, 0, 0, &vec![v; frames]);
    id
}

fn audio(s: &mut Session, v: f32, frames: usize, len: f64, looped: bool) -> usize {
    let t = s.add_track(TrackKind::Audio) as usize;
    let id = dc(s, v, frames);
    let c = s.new_audio_clip(id) as usize;
    s.add_placement(t, ClipRef::Audio(c as u32), 0.0, len, 0.0, looped);
    c
}

#[test]
fn an_undo_group_is_one_step() {
    let mut s = Session::new(SR);
    s.undo_group(true);
    s.checkpoint(0, 0);
    let a = s.new_midi_clip(960.0, false);
    s.checkpoint(0, 0);
    let b = s.new_midi_clip(960.0, false);
    s.undo_group(false);
    assert_eq!(s.undo_depth(), (1, 0));
    assert!(s.undo() >= 0);
    assert!(s.midi_clip_mut(a as usize).is_none() && s.midi_clip_mut(b as usize).is_none());
    assert!(s.redo() >= 0);
    assert!(s.midi_clip_mut(b as usize).is_some());
    s.checkpoint(0, 0);
    s.checkpoint(0, 0);
    assert_eq!(s.undo_depth().0, 3);
    s.undo_clear();
    assert_eq!(s.undo_depth(), (0, 0));
}

#[test]
fn clip_extras_survive_save_load_and_undo() {
    let mut s = Session::new(SR);
    let c = audio(&mut s, 0.5, 96_000, 4.0 * PPQN, false);
    let m = s.new_midi_clip(3840.0, false) as usize;
    s.midi_clip_mut(m)
        .unwrap()
        .set_notes6(&[0.0, 240.0, 60.0, 0.8, 0.0, 0.25, 480.0, 240.0, 62.0, 0.8, 0.0, 1.0]);
    s.midi_clip_mut(m).unwrap().set_ctl(&[0.0, 0.0, 0.5, 240.0, 1.0, 0.75]);
    s.checkpoint(0, 0);
    assert!(
        s.audio_ext_set(c, 0, -0.5)
            && s.audio_ext_set(c, 1, 0.3)
            && s.audio_ext_set(c, 4, 1000.0)
            && s.audio_ext_set(c, 5, 1.0)
    );
    s.audio_clip_mut(c).unwrap().set_env(&[960.0, 0.5, 0.0, 1.0]);
    s.midi_mute(m, true);
    let doc = s.save();
    let mut t = Session::new(SR);
    dc(&mut t, 0.5, 96_000);
    assert!(t.load(&doc));
    let ac = t.audio_clip_mut(c).unwrap().clone();
    assert_eq!(
        (ac.pan, ac.fade_in_curve, ac.loop_len, ac.mute),
        (-0.5, 0.3, 1000.0, true)
    );
    assert_eq!(ac.env, vec![(0.0, 1.0), (960.0, 0.5)]);
    let mc = t.midi_clip_mut(m).unwrap().clone();
    assert!(mc.mute);
    assert_eq!(mc.notes[0].chance, 0.25);
    assert_eq!(
        mc.ctl,
        vec![
            CtlPoint {
                tick: 0.0,
                lane: CTL_BEND,
                val: 0.5
            },
            CtlPoint {
                tick: 240.0,
                lane: CTL_MOD,
                val: 0.75
            }
        ]
    );
    assert!(s.undo() >= 0);
    assert_eq!(s.audio_ext_get(c, 0), 0.0);
    assert_eq!(s.audio_ext_get(c, 6), 0.0);
    assert!(!s.midi_clip_mut(m).unwrap().mute);
    assert_eq!(s.midi_clip_mut(m).unwrap().notes[0].chance, 0.25);
}

#[test]
fn a_document_without_the_extras_block_loads_with_defaults() {
    let mut s = Session::new(SR);
    let c = audio(&mut s, 0.5, 96_000, 4.0 * PPQN, false);
    let mut doc = s.save();
    let at = doc.windows(4).rposition(|w| w == b"CEX1").unwrap();
    doc.truncate(at);
    assert!(s.load(&doc));
    assert_eq!(s.audio_ext_get(c, 0), 0.0);
}

#[test]
fn pan_mute_and_envelope_shape_the_clip_output() {
    let mut s = Session::new(SR);
    let c = audio(&mut s, 0.5, 96_000, 4.0 * PPQN, false);
    s.audio_ext_set(c, 0, 1.0);
    s.play();
    let o = s.process_sample(120.0);
    assert!(o.l.abs() < 1e-6 && (o.r - 0.5).abs() < 1e-3);
    s.audio_ext_set(c, 0, 0.0);
    s.audio_clip_mut(c).unwrap().set_env(&[0.0, 1.0, 960.0, 0.0]);
    s.seek(480.0);
    let mid = s.process_sample(120.0).l;
    assert!((mid - 0.25).abs() < 0.01, "{mid}");
    s.seek(1920.0);
    assert!(s.process_sample(120.0).l.abs() < 1e-4);
    s.audio_clip_mut(c).unwrap().set_env(&[]);
    s.audio_ext_set(c, 5, 1.0);
    assert!(s.process_sample(120.0).l.abs() < 1e-6);
}

#[test]
fn the_loop_brace_repeats_only_its_part_of_the_region() {
    let mut s = Session::new(SR);
    let t = s.add_track(TrackKind::Audio) as usize;
    let id = s.pool.alloc(48_000, 1, SR);
    let ramp: Vec<f32> = (0..48_000).map(|i| i as f32 / 48_000.0).collect();
    s.pool.write(id as usize, 0, 0, &ramp);
    let c = s.new_audio_clip(id) as usize;
    s.add_placement(t, ClipRef::Audio(c as u32), 0.0, 16.0 * PPQN, 0.0, true);
    s.audio_ext_set(c, 3, 12_000.0);
    s.audio_ext_set(c, 4, 12_000.0);
    s.play();
    let out: Vec<f32> = (0..60_000).map(|_| s.process_sample(120.0).l).collect();
    assert!((out[6_000] - 0.125).abs() < 0.01);
    assert!((out[23_000] - 23_000.0 / 48_000.0).abs() < 0.01);
    assert!((out[30_000] - 18_000.0 / 48_000.0).abs() < 0.01);
    assert!(out[24_100..].iter().all(|v| *v >= 0.24 && *v <= 0.51));
}

#[test]
fn fade_shape_bends_the_fade() {
    assert_eq!(clips::AudioClip::fade_shape(0.5, 0.0), 0.5);
    assert!(clips::AudioClip::fade_shape(0.5, 1.0) < 0.1);
    assert!(clips::AudioClip::fade_shape(0.5, -1.0) > 0.8);
}

#[test]
fn normalise_brings_the_region_peak_to_full_scale() {
    let mut s = Session::new(SR);
    let c = audio(&mut s, 0.25, 48_000, 4.0 * PPQN, false);
    assert!((s.normalize_audio(c) - 4.0).abs() < 1e-3);
    s.play();
    assert!((s.process_sample(120.0).l - 1.0).abs() < 1e-3);
    let silent = audio(&mut s, 0.0, 1000, PPQN, false);
    assert_eq!(s.normalize_audio(silent), 0.0);
}

#[test]
fn chance_zero_never_plays_and_chance_one_always_plays() {
    let mut s = Session::new(SR);
    let m = s.new_midi_clip(960.0, true) as usize;
    s.midi_clip_mut(m)
        .unwrap()
        .set_notes6(&[0.0, 120.0, 60.0, 0.8, 0.0, 0.0, 480.0, 120.0, 64.0, 0.8, 0.0, 1.0]);
    s.add_placement(0, ClipRef::Midi(m as u32), 0.0, 16.0 * PPQN, 0.0, true);
    s.play();
    let (mut c60, mut c64) = (0, 0);
    for _ in 0..96_000 {
        s.process_sample(120.0);
        for e in s.events() {
            if e.on && e.note == 60 {
                c60 += 1;
            }
            if e.on && e.note == 64 {
                c64 += 1;
            }
        }
    }
    assert_eq!(c60, 0);
    assert_eq!(c64, 4);
}

#[test]
fn half_chance_plays_some_passes() {
    let mut s = Session::new(SR);
    let m = s.new_midi_clip(240.0, true) as usize;
    s.midi_clip_mut(m)
        .unwrap()
        .set_notes6(&[0.0, 60.0, 60.0, 0.8, 0.0, 0.5]);
    s.add_placement(0, ClipRef::Midi(m as u32), 0.0, 64.0 * PPQN, 0.0, true);
    s.play();
    let mut on = 0;
    for _ in 0..(SR as usize * 8) {
        s.process_sample(120.0);
        on += s.events().iter().filter(|e| e.on).count();
    }
    assert!(on > 10 && on < 54, "{on}");
}

#[test]
fn controller_lanes_reach_the_main_synth_slot() {
    let mut s = Session::new(SR);
    let m = s.new_midi_clip(960.0, false) as usize;
    s.midi_clip_mut(m)
        .unwrap()
        .set_ctl(&[0.0, 0.0, 1.0, 480.0, 0.0, -0.5, 480.0, 1.0, 0.25]);
    s.add_placement(0, ClipRef::Midi(m as u32), 0.0, 960.0, 0.0, false);
    s.play();
    let mut bend = Vec::new();
    let mut wheel = Vec::new();
    for _ in 0..24_000 {
        s.process_sample(120.0);
        let c = s.ctl0();
        if let Some(v) = c[0] {
            bend.push(v);
        }
        if let Some(v) = c[1] {
            wheel.push(v);
        }
    }
    assert_eq!(bend, vec![clips::CLIP_BEND_ST, -0.5 * clips::CLIP_BEND_ST]);
    assert_eq!(wheel, vec![0.25]);
    s.seek(600.0);
    s.process_sample(120.0);
    assert_eq!(s.ctl0(), [Some(-0.5 * clips::CLIP_BEND_ST), Some(0.25)]);
}

#[test]
fn a_muted_midi_clip_is_silent() {
    let mut s = Session::new(SR);
    let m = s.new_midi_clip(960.0, false) as usize;
    s.midi_clip_mut(m)
        .unwrap()
        .set_notes6(&[0.0, 120.0, 60.0, 0.8, 0.0, 1.0]);
    s.add_placement(0, ClipRef::Midi(m as u32), 0.0, 960.0, 0.0, false);
    s.midi_mute(m, true);
    s.play();
    let mut on = 0;
    for _ in 0..4_800 {
        s.process_sample(120.0);
        on += s.events().iter().filter(|e| e.on).count();
    }
    assert_eq!(on, 0);
}

#[test]
fn note_ops_act_on_the_selection_only() {
    let mut v = vec![n(0.0, 240.0, 60, true), n(480.0, 240.0, 64, false)];
    note_op(&mut v, OP_TRANSPOSE, 12.0, 0.0, 0.0, 64);
    assert_eq!((v[0].note.pitch, v[1].note.pitch), (72, 64));
    let mut v = vec![n(0.0, 240.0, 60, false), n(480.0, 240.0, 64, false)];
    note_op(&mut v, OP_TRANSPOSE, -1.0, 0.0, 0.0, 64);
    assert_eq!((v[0].note.pitch, v[1].note.pitch), (59, 63));
}

#[test]
fn quantise_strength_and_swing() {
    let mut v = vec![n(100.0, 60.0, 60, true), n(260.0, 60.0, 60, true)];
    note_op(&mut v, OP_QUANTISE, 240.0, 0.5, 0.0, 64);
    assert_eq!((v[0].note.start, v[1].note.start), (50.0, 250.0));
    note_op(&mut v, OP_QUANTISE, 240.0, 1.0, 1.0, 64);
    assert_eq!((v[0].note.start, v[1].note.start), (0.0, 320.0));
}

#[test]
fn legato_ramp_scale_and_chance() {
    let mut v = vec![
        n(0.0, 60.0, 60, true),
        n(480.0, 60.0, 62, true),
        n(960.0, 60.0, 64, true),
    ];
    note_op(&mut v, OP_LEGATO, 0.0, 0.0, 0.0, 64);
    assert_eq!((v[0].note.len, v[1].note.len, v[2].note.len), (480.0, 480.0, 60.0));
    note_op(&mut v, OP_VEL_RAMP, 0.2, 1.0, 0.0, 64);
    assert!(
        (v[0].note.vel - 0.2).abs() < 1e-6 && (v[1].note.vel - 0.6).abs() < 1e-6 && (v[2].note.vel - 1.0).abs() < 1e-6
    );
    note_op(&mut v, OP_VEL_SCALE, 0.5, 0.0, 0.0, 64);
    assert!((v[2].note.vel - 0.5).abs() < 1e-6);
    let before: Vec<f32> = v.iter().map(|x| x.note.vel).collect();
    note_op(&mut v, OP_VEL_RANDOM, 0.2, 0.0, 7.0, 64);
    assert!(v.iter().zip(&before).any(|(x, b)| x.note.vel != *b));
    assert!(v.iter().zip(&before).all(|(x, b)| (x.note.vel - b).abs() <= 0.2 + 1e-6));
    note_op(&mut v, OP_CHANCE, 0.3, 0.0, 0.0, 64);
    assert!(v.iter().all(|x| x.note.chance == 0.3));
}

#[test]
fn split_chop_and_join() {
    let mut v = vec![n(0.0, 480.0, 60, true)];
    note_op(&mut v, OP_SPLIT, 120.0, 0.0, 0.0, 64);
    assert_eq!(v.len(), 2);
    assert_eq!((v[0].note.len, v[1].note.start, v[1].note.len), (120.0, 120.0, 360.0));
    note_op(&mut v, OP_JOIN, 0.0, 0.0, 0.0, 64);
    assert_eq!(v.len(), 1);
    assert_eq!((v[0].note.start, v[0].note.len), (0.0, 480.0));
    note_op(&mut v, OP_CHOP, 4.0, 0.0, 0.0, 64);
    assert_eq!(v.len(), 4);
    assert!(v.iter().all(|x| x.note.len == 120.0));
    let mut v = vec![n(0.0, 480.0, 60, true)];
    note_op(&mut v, OP_CHOP, 8.0, 0.0, 0.0, 4);
    assert_eq!(v.len(), 4);
}

#[test]
fn reverse_invert_stretch_fold_mute_and_duplicate() {
    let mut v = vec![n(0.0, 120.0, 60, true), n(360.0, 120.0, 67, true)];
    note_op(&mut v, OP_REVERSE, 0.0, 0.0, 0.0, 64);
    assert_eq!(
        (v[0].note.pitch, v[0].note.start, v[1].note.pitch, v[1].note.start),
        (67, 0.0, 60, 360.0)
    );
    note_op(&mut v, OP_INVERT, 0.0, 0.0, 0.0, 64);
    assert_eq!((v[0].note.pitch, v[1].note.pitch), (60, 67));
    note_op(&mut v, OP_STRETCH, 2.0, 0.0, 0.0, 64);
    assert_eq!((v[1].note.start, v[1].note.len), (720.0, 240.0));
    note_op(&mut v, OP_STRETCH, 0.5, 0.0, 0.0, 64);
    assert_eq!((v[1].note.start, v[1].note.len), (360.0, 120.0));
    let major = 0b1010_1011_0101_u32 as f64;
    let mut w = vec![n(0.0, 120.0, 61, true), n(120.0, 120.0, 64, true)];
    note_op(&mut w, OP_FOLD, 0.0, major, 0.0, 64);
    assert_eq!((w[0].note.pitch, w[1].note.pitch), (60, 64));
    note_op(&mut v, OP_MUTE, 2.0, 0.0, 0.0, 64);
    assert!(v.iter().all(|x| x.note.mute));
    note_op(&mut v, OP_MUTE, 2.0, 0.0, 0.0, 64);
    assert!(v.iter().all(|x| !x.note.mute));
    note_op(&mut v, OP_DUPLICATE, 0.0, 0.0, 0.0, 64);
    assert_eq!(v.len(), 4);
    assert_eq!((v[2].note.start, v[3].note.start), (480.0, 840.0));
    assert!(v[2].sel && !v[0].sel);
}

#[test]
fn note_records_round_trip() {
    let v = vec![n(0.0, 120.0, 60, true), n(360.0, 120.0, 67, false)];
    let mut buf = vec![0.0_f32; NOTE_OP_FIELDS * 2];
    assert_eq!(notes_into(&v, &mut buf), 2);
    assert_eq!(notes_from(&buf), v);
}
