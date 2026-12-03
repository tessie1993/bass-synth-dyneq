use super::automation::*;
use super::input::REC_ON;
use super::*;

const SR: f32 = 48_000.0;

fn run(s: &mut Session, n: usize) {
    for _ in 0..n {
        s.process_sample(120.0);
    }
}

fn pt(beat: f64, value: f32) -> Point {
    Point { beat, value, curve: 0.0 }
}

fn pan_target() -> Target {
    Target::new(0, DEV_MIXER, 0, 1)
}

#[test]
fn envelope_interpolates_holds_and_bends() {
    let p = vec![pt(1.0, 0.2), pt(3.0, 0.6)];
    assert_eq!(value_at(&p, 0.0), Some(0.2));
    assert_eq!(value_at(&p, 5.0), Some(0.6));
    assert!((value_at(&p, 2.0).unwrap() - 0.4).abs() < 1e-6);
    let bent = vec![Point { beat: 0.0, value: 0.0, curve: 1.0 }, pt(1.0, 1.0)];
    assert!(value_at(&bent, 0.5).unwrap() > 0.5, "a positive curve moves early");
    let late = vec![Point { beat: 0.0, value: 0.0, curve: -1.0 }, pt(1.0, 1.0)];
    assert!(value_at(&late, 0.5).unwrap() < 0.5);
    assert_eq!(value_at(&[], 1.0), None);
}

#[test]
fn jump_keeps_two_points_on_one_beat() {
    let mut s = Session::new(SR);
    let id = s.auto_lane(pan_target(), true).unwrap();
    s.auto_points_set(id, &[pt(0.0, 0.0), pt(1.0, 0.0), pt(1.0, 1.0), pt(2.0, 1.0)]).unwrap();
    let l = s.auto.lane(id).unwrap();
    assert_eq!(l.points.len(), 4);
    assert!((l.value_at(0.999).unwrap() - 0.0).abs() < 0.01);
    assert!((l.value_at(1.0).unwrap() - 1.0).abs() < 1e-6);
}

#[test]
fn a_lane_drives_its_target_while_playing() {
    let mut s = Session::new(SR);
    let id = s.auto_lane(pan_target(), true).unwrap();
    s.auto_points_set(id, &[pt(0.0, 0.0), pt(1.0, 1.0)]).unwrap();
    run(&mut s, 100);
    assert_eq!(s.strip_mut(0).unwrap().pan, 0.0, "stopped: nothing is written");
    s.play();
    run(&mut s, (SR * 0.25) as usize);
    let pan = s.strip_mut(0).unwrap().pan;
    assert!(pan.abs() < 0.05, "half a beat in: the middle of the ramp, got {pan}");
    run(&mut s, (SR * 0.5) as usize);
    assert!((s.strip_mut(0).unwrap().pan - 1.0).abs() < 1e-4);
}

#[test]
fn volume_lane_maps_decibels_and_silence() {
    let mut s = Session::new(SR);
    let id = s.auto_lane(Target::new(0, DEV_MIXER, 0, 0), true).unwrap();
    let l = s.auto.lane(id).unwrap();
    assert_eq!((l.min, l.max, l.kind), (-70.0, 12.0, KIND_DB));
    let zero_db = (0.0 + 70.0) / 82.0;
    s.auto_points_set(id, &[pt(0.0, zero_db)]).unwrap();
    s.play();
    run(&mut s, 10);
    assert!((s.strip_mut(0).unwrap().gain - 1.0).abs() < 1e-3);
    s.auto_points_set(id, &[pt(0.0, 0.0)]).unwrap();
    run(&mut s, 10);
    assert_eq!(s.strip_mut(0).unwrap().gain, 0.0);
}

#[test]
fn touching_a_control_overrides_until_reenabled() {
    let mut s = Session::new(SR);
    let id = s.auto_lane(pan_target(), true).unwrap();
    s.auto_points_set(id, &[pt(0.0, 0.0), pt(64.0, 0.0)]).unwrap();
    s.play();
    run(&mut s, 100);
    assert_eq!(s.strip_mut(0).unwrap().pan, -1.0);
    // What the strip setter does: an undo step keyed by the field, then the value.
    s.checkpoint(1, 1);
    s.strip_mut(0).unwrap().pan = 0.5;
    run(&mut s, 1000);
    assert_eq!(s.strip_mut(0).unwrap().pan, 0.5, "the envelope no longer writes");
    assert!(s.auto.any_overridden());
    assert_eq!(s.auto_reenable(None), 1);
    assert!(!s.auto.any_overridden());
    run(&mut s, 10);
    assert_eq!(s.strip_mut(0).unwrap().pan, -1.0, "back to the arrangement");
}

#[test]
fn touch_without_a_lane_changes_nothing() {
    let mut s = Session::new(SR);
    s.auto_touch(pan_target(), Some(0.3));
    assert!(s.auto.lanes.is_empty());
}

#[test]
fn recording_writes_thinned_breakpoints() {
    let mut s = Session::new(SR);
    s.auto.arm = true;
    s.record_start(0, 0);
    assert_eq!(s.rec.state, REC_ON);
    assert!(s.playing());
    let t = pan_target();
    s.strip_mut(0).unwrap().pan = -1.0;
    s.auto_touch(t, Some(-1.0));
    run(&mut s, 4800);
    for k in 0..48 {
        let v = -1.0 + k as f32 / 24.0;
        s.strip_mut(0).unwrap().pan = v;
        s.auto_touch(t, Some(v));
        run(&mut s, 100);
    }
    s.auto_release(t);
    run(&mut s, 10);
    let id = s.auto_lane(t, false).expect("a lane was made");
    let l = s.auto.lane(id).unwrap();
    assert!(l.points.len() >= 2);
    assert!(l.points.len() < 60, "a steady ramp is thinned, got {}", l.points.len());
    assert!(l.value_at(0.05).unwrap() < 0.05);
    let end = l.points.last().unwrap();
    assert!(end.value > 0.95);
    assert!(!l.overridden);
}

#[test]
fn range_delete_keeps_the_outside() {
    let mut p = vec![pt(0.0, 0.0), pt(2.0, 1.0), pt(4.0, 0.0)];
    let before = value_at(&p, 0.5).unwrap();
    delete_range(&mut p, 1.0, 3.0);
    assert!(!p.iter().any(|q| q.beat > 1.0 && q.beat < 3.0));
    assert!((value_at(&p, 0.5).unwrap() - before).abs() < 1e-6);
    assert!((value_at(&p, 3.5).unwrap() - 0.25).abs() < 1e-6);
}

#[test]
fn copy_paste_and_duplicate() {
    let mut p = vec![pt(0.0, 0.0), pt(1.0, 1.0)];
    let c = copy_range(&p, 0.0, 1.0);
    paste(&mut p, &c, 4.0);
    assert!((value_at(&p, 4.5).unwrap() - 0.5).abs() < 1e-6);
    assert!((value_at(&p, 2.0).unwrap() - 1.0).abs() < 1e-6, "outside the paste the envelope holds");
    let mut s = Session::new(SR);
    let id = s.auto_lane(pan_target(), true).unwrap();
    s.auto_points_set(id, &[pt(0.0, 0.0), pt(1.0, 1.0)]).unwrap();
    s.auto_edit(id as i64, 4, 0.0, 1.0, 0.0, 0.0);
    let l = s.auto.lane(id).unwrap();
    assert!((l.value_at(1.5).unwrap() - 0.5).abs() < 1e-3);
}

#[test]
fn time_insert_and_delete_move_later_points() {
    let mut p = vec![pt(0.0, 0.0), pt(4.0, 1.0)];
    insert_time(&mut p, 2.0, 2.0);
    assert!(p.iter().any(|q| (q.beat - 6.0).abs() < 1e-9 && q.value == 1.0));
    assert!((value_at(&p, 3.0).unwrap() - 0.5).abs() < 1e-6, "the value at the insert point holds");
    delete_time(&mut p, 2.0, 4.0);
    assert!(p.iter().any(|q| (q.beat - 4.0).abs() < 1e-9 && q.value == 1.0));
}

#[test]
fn level_scales_inside_with_edge_points() {
    let mut p = vec![pt(0.0, 0.5), pt(8.0, 0.5)];
    level(&mut p, 2.0, 4.0, 0.25);
    assert!((value_at(&p, 3.0).unwrap() - 0.75).abs() < 1e-6);
    assert!((value_at(&p, 1.0).unwrap() - 0.5).abs() < 1e-6);
    assert!((value_at(&p, 5.0).unwrap() - 0.5).abs() < 1e-6);
    assert!(p.len() >= 4);
}

#[test]
fn shapes_fill_the_range() {
    let mut s = Session::new(SR);
    let id = s.auto_lane(pan_target(), true).unwrap();
    assert!(s.auto_shape(id as i64, 0.0, 4.0, 2, 2, 0.0, 1.0) > 0);
    let l = s.auto.lane(id).unwrap();
    assert!((l.value_at(1.0).unwrap() - 1.0).abs() < 1e-6, "triangle peak of the first cycle");
    assert!((l.value_at(2.0).unwrap() - 0.0).abs() < 1e-6);
    assert!((l.value_at(3.0).unwrap() - 1.0).abs() < 1e-6);
}

#[test]
fn track_range_ops_act_on_every_lane() {
    let mut s = Session::new(SR);
    let a = s.auto_lane(pan_target(), true).unwrap();
    let b = s.auto_lane(Target::new(0, DEV_MIXER, 0, 0), true).unwrap();
    s.auto_points_set(a, &[pt(0.0, 0.0), pt(4.0, 1.0)]).unwrap();
    s.auto_points_set(b, &[pt(0.0, 1.0), pt(4.0, 0.0)]).unwrap();
    s.auto_edit(-1, 8, 0.0, 4.0, 0.0, 0.0);
    assert!(s.auto.lane(a).unwrap().points.iter().any(|q| (q.beat - 8.0).abs() < 1e-9));
    assert!(s.auto.lane(b).unwrap().points.iter().any(|q| (q.beat - 8.0).abs() < 1e-9));
    s.auto_edit(-1, 1, 4.0, 8.0, 0.0, 0.0);
    let t = s.add_midi_track(InstKind::None);
    assert!(t > 0);
    assert!(s.auto_edit(-(t as i64 + 1), 3, 0.0, 0.0, 0.0, 0.0) > 0);
    assert!(s.auto_lane(Target::new(t as u32, DEV_MIXER, 0, 1), false).is_some(), "paste makes the lanes");
}

#[test]
fn lanes_survive_save_load_and_old_documents_have_none() {
    let mut s = Session::new(SR);
    let id = s.auto_lane(pan_target(), true).unwrap();
    s.auto_points_set(id, &[pt(0.0, 0.25), Point { beat: 2.0, value: 0.75, curve: 0.5 }]).unwrap();
    s.auto.lock = false;
    let doc = s.save();
    let mut t = Session::new(SR);
    assert!(t.load(&doc));
    let l = t.auto.lane(id).expect("lane kept");
    assert_eq!(l.target, pan_target());
    assert_eq!(l.points, s.auto.lane(id).unwrap().points);
    assert!(!t.auto.lock);
    let plain = Session::new(SR).save();
    assert!(t.load(&plain));
    assert!(t.auto.lanes.is_empty());
    assert!(t.auto.lock);
}

#[test]
fn undo_restores_the_envelope_and_keeps_overrides() {
    let mut s = Session::new(SR);
    let id = s.auto_lane(pan_target(), true).unwrap();
    s.auto_points_set(id, &[pt(0.0, 0.25)]).unwrap();
    s.checkpoint(0, 0);
    s.auto_point_add(id, 4.0, 1.0, 0.0);
    assert_eq!(s.auto.lane(id).unwrap().points.len(), 2);
    s.auto.lanes[0].overridden = true;
    s.undo();
    let l = s.auto.lane(id).unwrap();
    assert_eq!(l.points.len(), 1);
    assert!(l.overridden);
    s.redo();
    assert_eq!(s.auto.lane(id).unwrap().points.len(), 2);
}

#[test]
fn tempo_lane_on_master_sets_the_tempo() {
    let mut s = Session::new(SR);
    let t = Target::new(master_id(), DEV_SONG, 0, 0);
    let id = s.auto_lane(t, true).unwrap();
    s.auto_points_set(id, &[pt(0.0, (180.0 - 40.0) / 200.0)]).unwrap();
    s.play();
    run(&mut s, SR as usize);
    assert_eq!(s.auto.tempo.map(|b| b.round()), Some(180.0));
    let beats = s.position() / PPQN;
    assert!((beats - 3.0).abs() < 0.05, "one second at 180 BPM, got {beats} beats");
}

#[test]
fn params_list_lanes_first_with_ranges() {
    let mut s = Session::new(SR);
    s.auto_lane(pan_target(), true).unwrap();
    let ps = s.auto_params(0, DEV_MIXER, 0);
    assert_eq!(ps[0].0.param, 1);
    assert!(ps[0].1 >= 0);
    assert!(ps.iter().any(|p| p.0.name == "VOLUME" && p.1 < 0));
    let devs = s.auto_devices(0);
    assert!(devs.iter().any(|d| d.0 == DEV_MIXER));
    assert!(devs.iter().any(|d| d.0 == DEV_SYNTH));
}

#[test]
fn synth_lane_on_track_zero_goes_to_the_main_engine() {
    let mut s = Session::new(SR);
    let id = s.auto_lane(Target::new(0, DEV_SYNTH, 0, 100), true).unwrap();
    assert!(s.auto_lane_range(id, 0.0, 10.0, KIND_LINEAR));
    s.auto_points_set(id, &[pt(0.0, 0.5)]).unwrap();
    s.play();
    s.process_sample(120.0);
    assert_eq!(s.auto.main_len(), 1);
    assert_eq!(s.auto.main_at(0), (100, 5.0));
    s.process_sample(120.0);
    assert_eq!(s.auto.main_len(), 0, "unchanged values are not written again");
}

#[test]
fn edit_keys_name_their_targets() {
    let mut s = Session::new(SR);
    let kit = s.add_midi_track(InstKind::DrumKit) as u32;
    let id = s.auto_lane(Target::new(kit, DEV_KIT, KIT_PAD_SLOT + 36, 2), true).unwrap();
    s.auto_points_set(id, &[pt(0.0, 0.5)]).unwrap();
    s.checkpoint(20, kit * 4096 + 36 * 32 + 2);
    assert!(s.auto.lane(id).unwrap().overridden);
}

#[test]
fn time_commands_move_locked_automation_and_copies_follow_tracks() {
    let mut s = Session::new(SR);
    let id = s.auto_lane(pan_target(), true).unwrap();
    s.auto_points_set(id, &[pt(0.0, 0.0), pt(4.0, 1.0)]).unwrap();
    s.auto_time_edit(&[0], super::tracks::TimeEdit::Insert { at: 2.0 * PPQN, len: 2.0 * PPQN });
    assert!(s.auto.lane(id).unwrap().points.iter().any(|q| (q.beat - 6.0).abs() < 1e-9));
    s.auto.lock = false;
    s.auto_time_edit(&[0], super::tracks::TimeEdit::DeleteShift { a: 0.0, b: 2.0 * PPQN });
    assert!(s.auto.lane(id).unwrap().points.iter().any(|q| (q.beat - 6.0).abs() < 1e-9), "unlocked: untouched");
    s.auto_copy_track(0, 3);
    assert!(s.auto_lane(Target::new(3, DEV_MIXER, 0, 1), false).is_some());
    s.auto_track_removed(3);
    assert!(s.auto_lane(Target::new(3, DEV_MIXER, 0, 1), false).is_none());
}
