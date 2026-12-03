use super::jobs::{JOB_BOUNCE, JOB_FREEZE, MAX_JOBS};
use super::*;
use crate::BassSynthEngine;

const SR: f32 = 48_000.0;

fn engine() -> (BassSynthEngine, usize, i32) {
    let mut e = BassSynthEngine::new(SR);
    let s = &mut e.session;
    let id = s.pool.alloc(4800, 1, SR);
    s.pool.write(id as usize, 0, 0, &(0..4800).map(|i| 0.3 * (i as f32 * 0.05).sin()).collect::<Vec<_>>());
    let t = s.add_track(TrackKind::Sampler) as usize;
    let c = s.new_midi_clip(PPQN, true) as u32;
    s.midi_clip_mut(c as usize).unwrap().set_notes(&[0.0, 240.0, 36.0, 1.0, 0.0, 500.0, 200.0, 38.0, 0.5, 0.0]);
    s.tracks[t].kit_mut().unwrap().assign(36, 0, id);
    s.tracks[t].kit_mut().unwrap().assign(38, 0, id);
    s.add_placement(t, ClipRef::Midi(c), 0.0, 4.0 * PPQN, 0.0, true);
    s.chain_mut(t).unwrap().set(1455, 1.0);
    (e, t, id)
}

fn data(e: &BassSynthEngine, id: i32) -> [Vec<f32>; 2] {
    e.session.pool.get(id).unwrap().ch.clone()
}

fn run_job(e: &mut BassSynthEngine, kind: u32, track: i32, tail: f64, step: usize) -> i32 {
    let j = e.job_start(kind, track, 0.0, 4.0 * PPQN, tail);
    assert!(j > 0);
    let mut last = 0.0;
    while e.job_state(j as u32) == 0 {
        let p = e.job_step(j as u32, step);
        assert!(p > last && p <= 1.0);
        last = p;
    }
    assert_eq!(e.job_progress(j as u32), 1.0);
    let id = e.job_take(j as u32);
    assert_eq!(e.job_state(j as u32), -1);
    id
}

#[test]
fn job_output_matches_one_shot_for_any_step_size() {
    for track in [-1, 1] {
        let (mut e, t, _) = engine();
        let track = if track < 0 { -1 } else { t as i32 };
        let one = e.bounce(track, 0.0, 4.0 * PPQN, 0.5);
        let want = data(&e, one);
        assert!(want[0].iter().any(|v| v.abs() > 1e-3));
        for step in [1, 100, 128, 1000, 4096, usize::MAX] {
            let id = run_job(&mut e, JOB_BOUNCE, track, 0.5, step);
            assert_eq!(data(&e, id), want, "track {track} step {step}");
        }
    }
}

#[test]
fn freeze_job_matches_freeze_track() {
    let (mut a, t, _) = engine();
    let (mut b, _, _) = engine();
    let fa = a.freeze_track(t, 1.0);
    let j = b.job_start(JOB_FREEZE, t as i32, 0.0, 0.0, 1.0);
    assert!(j > 0 && b.job_take(j as u32) == -1);
    assert_eq!(b.job_state(j as u32), 0);
    while b.job_step(j as u32, 777) < 1.0 {}
    let fb = b.job_take(j as u32);
    assert!(fa >= 0 && fb >= 0);
    assert_eq!(data(&a, fa), data(&b, fb));
    assert_eq!(b.session.tracks[t].frozen.map(|f| f.sample), Some(fb));
    assert_eq!(b.job_start(JOB_FREEZE, t as i32, 0.0, 0.0, 1.0), -1);
}

#[test]
fn live_playback_and_session_are_untouched_by_a_job_and_its_cancel() {
    let (mut a, t, _) = engine();
    let (mut b, _, _) = engine();
    let doc = a.session.save();
    b.session.save();
    let count = a.session.pool.count();
    a.session.play();
    b.session.play();
    let j = a.job_start(JOB_FREEZE, t as i32, 0.0, 0.0, 1.0) as u32;
    let (mut la, mut ra, mut lb, mut rb) = (vec![0.0; 128], vec![0.0; 128], vec![0.0; 128], vec![0.0; 128]);
    for i in 0..200 {
        if i % 3 == 0 {
            a.job_step(j, 512);
        }
        a.process_block(&mut la, &mut ra);
        b.process_block(&mut lb, &mut rb);
        assert_eq!((&la, &ra), (&lb, &rb));
    }
    assert!(a.job_progress(j) > 0.0 && a.job_progress(j) < 1.0);
    assert!(a.job_cancel(j));
    assert!(!a.job_cancel(j));
    assert_eq!(a.job_state(j), -1);
    a.session.stop();
    assert_eq!(a.session.save(), doc);
    assert_eq!(a.session.pool.count(), count);
    assert!(a.session.tracks[t].frozen.is_none());
}

#[test]
fn job_keeps_the_samples_it_started_with() {
    let (mut e, t, src) = engine();
    let want = {
        let id = e.bounce(t as i32, 0.0, 4.0 * PPQN, 0.5);
        data(&e, id)
    };
    let j = e.job_start(JOB_BOUNCE, t as i32, 0.0, 4.0 * PPQN, 0.5) as u32;
    e.job_step(j, 1000);
    e.session.pool.write(src as usize, 0, 0, &[0.0; 4800]);
    e.job_step(j, usize::MAX);
    let id = e.job_take(j);
    assert_eq!(data(&e, id), want);
    assert!(e.session.pool.get(src).unwrap().ch[0].iter().all(|&v| v == 0.0));
}

#[test]
fn undo_after_freeze_commit() {
    let (mut e, t, _) = engine();
    let j = e.job_start(JOB_FREEZE, t as i32, 0.0, 0.0, 1.0) as u32;
    e.job_step(j, usize::MAX);
    e.session.checkpoint(0, 0);
    let id = e.job_take(j);
    assert!(id >= 0);
    assert!(e.session.tracks[t].frozen.is_some());
    assert!(e.session.undo() >= 0);
    assert!(e.session.tracks[t].frozen.is_none());
    assert!(e.session.redo() >= 0);
    assert_eq!(e.session.tracks[t].frozen.map(|f| f.sample), Some(id));
}

#[test]
fn bad_jobs_are_refused_and_jobs_are_bounded() {
    let (mut e, t, _) = engine();
    assert_eq!(e.job_start(JOB_BOUNCE, 9, 0.0, PPQN, 0.0), -1);
    assert_eq!(e.job_start(JOB_BOUNCE, -1, PPQN, 0.0, 0.0), -1);
    assert_eq!(e.job_start(JOB_FREEZE, 0, 0.0, 0.0, 0.0), -1);
    assert_eq!(e.job_start(7, t as i32, 0.0, PPQN, 0.0), -1);
    assert_eq!(e.job_step(42, 128), -1.0);
    let ids: Vec<i32> = (0..MAX_JOBS).map(|_| e.job_start(JOB_BOUNCE, -1, 0.0, PPQN, 0.0)).collect();
    assert!(ids.iter().all(|&j| j > 0));
    assert_eq!(e.job_start(JOB_BOUNCE, -1, 0.0, PPQN, 0.0), -1);
    assert!(e.job_cancel(ids[0] as u32));
    assert!(e.job_start(JOB_BOUNCE, -1, 0.0, PPQN, 0.0) > 0);
}
