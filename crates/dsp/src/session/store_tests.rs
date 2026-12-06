use super::sampler::PAD_BASE_NOTE;
use super::store::UNDO_DEPTH;
use super::*;

const SR: f32 = 48_000.0;

fn pool_sample(s: &mut Session) -> i32 {
    let data: Vec<f32> = (0..9600).map(|i| 0.4 * (i as f32 * 0.03).sin()).collect();
    let id = s.pool.alloc(data.len(), 1, SR);
    s.pool.write(id as usize, 0, 0, &data);
    s.pool.set_name(id as usize, "tone");
    id
}

fn rich(s: &mut Session) {
    let smp = pool_sample(s);
    let st = s.add_track(TrackKind::Sampler) as usize;
    {
        let k = s.tracks[st].kit_mut().unwrap();
        k.assign(36, 0, smp);
        k.layer_set(36, 0, super::inst_drumkit::lf::GAIN, -3.1);
    }
    s.chain_mut(st).unwrap().set(1460, 1.0);
    s.chain_mut(st).unwrap().set(2600 + 8 * 16, 1.0);
    s.chain_mut(st).unwrap().set(2600 + 8 * 16 + 1, 130.0);
    s.strip_mut(st).unwrap().send = [0.4, 0.1];
    s.strip_mut(st).unwrap().send_pre[1] = true;
    s.strip_mut(SEND_A).unwrap().gain = 0.8;
    s.chain_mut(SEND_A + 1).unwrap().set(284, 333.0);
    let at = s.add_track(TrackKind::Audio) as usize;
    let ac = s.new_audio_clip(smp) as usize;
    s.set_warp(ac, true, 120.0);
    s.audio_clip_mut(ac)
        .unwrap()
        .set_markers(&[0.0, 0.0, 4000.0, 1.0, 9600.0, 2.5]);
    s.audio_clip_mut(ac).unwrap().fade_in = 0.01;
    s.add_placement(at, ClipRef::Audio(ac as u32), 960.0, 4.0 * PPQN, 0.0, true);
    let mc = s.new_midi_clip(2.0 * PPQN, true) as u32;
    s.midi_clip_mut(mc as usize).unwrap().set_notes(&[
        0.0,
        240.0,
        PAD_BASE_NOTE as f32,
        1.0,
        0.0,
        480.0,
        120.0,
        PAD_BASE_NOTE as f32,
        0.5,
        1.0,
    ]);
    s.add_placement(st, ClipRef::Midi(mc), 0.0, 8.0 * PPQN, 0.0, false);
    let sy = s.add_track(TrackKind::Synth) as usize;
    s.synth_mut(sy).unwrap().apply_preset(3);
    s.add_placement(sy, ClipRef::Midi(mc), 0.0, 8.0 * PPQN, 0.0, false);
    s.set_loop(true, 0.0, 8.0 * PPQN);
}

fn render(s: &mut Session, n: usize) -> Vec<f32> {
    s.play();
    (0..n)
        .flat_map(|_| {
            let o = s.process_sample(120.0);
            [o.l, o.r]
        })
        .collect()
}

#[test]
fn save_load_round_trip() {
    let mut a = Session::new(SR);
    rich(&mut a);
    let doc = a.save();
    let refs = Session::doc_samples(&doc).unwrap();
    assert_eq!(refs.len(), 1);
    assert_eq!(refs[0].name, "tone");
    assert_eq!(refs[0].hash, store::sample_hash(a.pool.get(refs[0].id).unwrap()));
    let mut b = Session::new(SR);
    pool_sample(&mut b);
    assert!(b.load(&doc));
    assert_eq!(b.save(), doc);
    assert_eq!(b.chain(1).unwrap().get(2600 + 8 * 16 + 1), 130.0);
    assert_eq!(b.chain(SEND_A + 1).unwrap().get(284), 333.0);
    assert!(b.tracks[3].synth.is_some());
    let (ra, rb) = (render(&mut a, 24_000), render(&mut b, 24_000));
    assert!(ra.iter().any(|v| v.abs() > 1e-3));
    assert!(ra == rb);
}

#[test]
fn broken_documents_change_nothing() {
    let mut a = Session::new(SR);
    rich(&mut a);
    let doc = a.save();
    let mut b = Session::new(SR);
    let before = b.save();
    assert!(!b.load(&doc[..doc.len() / 2]));
    assert!(!b.load(b"nope"));
    assert_eq!(b.save(), before);
}

#[test]
fn undo_redo_restores_edits_with_stable_ids() {
    let mut s = Session::new(SR);
    rich(&mut s);
    let before = s.save();
    s.checkpoint(0, 0);
    let mc = s.new_midi_clip(PPQN, false) as u32;
    s.checkpoint(0, 0);
    let pid = s.add_placement(1, ClipRef::Midi(mc), 9600.0, PPQN, 0.0, false);
    assert!(pid > 0);
    let after = s.save();
    assert!(s.undo() > 0);
    assert!(s.placement(pid as u32).is_none());
    assert!(s.undo() > 0);
    assert_eq!(s.save()[8..], before[8..]);
    assert!(s.redo() > 0);
    assert!(s.redo() > 0);
    assert_eq!(s.placement(pid as u32).map(|p| p.1.start), Some(9600.0));
    assert_eq!(s.save()[8..], after[8..]);
    assert_eq!(s.redo(), -1);
}

#[test]
fn knob_drags_coalesce_and_depth_is_bounded() {
    let mut s = Session::new(SR);
    let t = s.add_track(TrackKind::Sampler) as usize;
    for k in 0..20 {
        s.checkpoint(2, (t * 4096 + 1459) as u32);
        s.chain_mut(t).unwrap().set(1459, k as f32 / 20.0);
    }
    assert_eq!(s.undo_depth().0, 1);
    s.undo();
    assert_eq!(s.chain(t).unwrap().get(1459), crate::fx::FX_EXT[19].2);
    for k in 0..UNDO_DEPTH + 10 {
        s.checkpoint(0, 0);
        s.strip_mut(t).unwrap().gain = k as f32 * 0.01;
    }
    assert_eq!(s.undo_depth().0, UNDO_DEPTH);
}

#[test]
fn undo_brings_back_a_removed_synth_track_with_its_patch() {
    let mut s = Session::new(SR);
    let t = s.add_track(TrackKind::Synth) as usize;
    s.synth_mut(t).unwrap().apply_preset(5);
    s.synth_edited(t);
    let patch = s.synth_mut(t).unwrap().export_patch();
    s.checkpoint(0, 0);
    s.remove_track(t);
    assert!(s.tracks[t].synth.is_none());
    s.undo();
    assert_eq!(s.synth_mut(t).unwrap().export_patch(), patch);
}
