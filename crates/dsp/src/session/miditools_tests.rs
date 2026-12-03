use super::clips::Note;
use super::miditools::*;
use super::{ClipRef, Session, PPQN};

fn ctx<'a>(v: &'a [f32], span: (f64, f64), seed: u32) -> Ctx<'a> {
    Ctx { v, curve: &[], steps: &[], key: Key::CHROMATIC, span, seed }
}

fn defaults(tool: usize) -> Vec<f32> {
    params(tool).iter().map(|p| p.def).collect()
}

fn clip_with(s: &mut Session, notes: &[(f64, f64, u8)]) -> usize {
    let c = s.new_midi_clip(PPQN * 4.0, true) as usize;
    let v: Vec<Note> = notes.iter().map(|&(a, l, p)| Note::new(a, l, p, 0.8)).collect();
    s.mclip(c).unwrap().add_notes(&v);
    c
}

#[test]
fn every_tool_has_named_params_with_defaults_in_range() {
    for t in 0..NUM_TOOLS {
        assert!(!TOOL_NAMES[t].is_empty());
        let ps = params(t);
        assert!(!ps.is_empty() && ps.len() <= MAX_PARAMS, "tool {t}");
        for p in ps {
            assert!(p.min <= p.def && p.def <= p.max, "{} {}", TOOL_NAMES[t], p.name);
        }
    }
    assert_eq!(params(EUCLID).len(), 23);
}

#[test]
fn generators_are_deterministic_for_a_seed() {
    for tool in [RHYTHM, SEED, SHAPE, STACKS, EUCLID] {
        let v = defaults(tool);
        let a = compute(tool, &ctx(&v, (0.0, PPQN * 4.0), 7), &[], &[]);
        let b = compute(tool, &ctx(&v, (0.0, PPQN * 4.0), 7), &[], &[]);
        assert_eq!(a, b, "{}", TOOL_NAMES[tool]);
        assert!(a.iter().all(|n| n.start >= 0.0 && n.start < PPQN * 4.0 && n.len >= 1.0 && n.id == 0));
    }
}

#[test]
fn euclid_four_on_the_floor() {
    let mut v = defaults(EUCLID);
    v[8] = 0.0; // voice 2 off
    let out = compute(EUCLID, &ctx(&v, (0.0, PPQN * 4.0), 1), &[], &[]);
    let starts: Vec<f64> = out.iter().map(|n| n.start).collect();
    assert_eq!(starts, vec![0.0, PPQN, PPQN * 2.0, PPQN * 3.0]);
    assert!(out.iter().all(|n| n.pitch == 36));
}

#[test]
fn stacks_progression_makes_diatonic_triads() {
    let v = defaults(STACKS);
    let c = Ctx { v: &v, curve: &[], steps: &[], key: Key::new(0, 0), span: (0.0, PPQN * 16.0), seed: 1 };
    let out = compute(STACKS, &c, &[], &[]);
    assert_eq!(out.len(), 12);
    let first: Vec<u8> = out.iter().filter(|n| n.start == 0.0).map(|n| n.pitch).collect();
    assert_eq!(first, vec![48, 52, 55]);
    let second: Vec<u8> = out.iter().filter(|n| n.start == PPQN * 4.0).map(|n| n.pitch).collect();
    assert_eq!(second, vec![55, 59, 62]);
}

#[test]
fn quantize_moves_starts_to_the_grid() {
    let v = defaults(QUANTIZE);
    let notes = [Note { id: 1, ..Note::new(130.0, 100.0, 60, 0.8) }];
    let out = compute(QUANTIZE, &ctx(&v, (0.0, PPQN), 1), &notes, &[true]);
    assert_eq!(out[0].start, 240.0);
    assert_eq!(out[0].len, 100.0);
    assert_eq!(out[0].id, 1);
}

#[test]
fn arpeggiate_turns_a_chord_into_steps() {
    let v = defaults(ARPEGGIATE);
    let notes: Vec<Note> = [60u8, 64, 67].iter().enumerate().map(|(i, &p)| Note { id: i as u32 + 1, ..Note::new(0.0, PPQN, p, 0.8) }).collect();
    let out = compute(ARPEGGIATE, &ctx(&v, (0.0, PPQN), 1), &notes, &[true, true, true]);
    let ps: Vec<u8> = out.iter().map(|n| n.pitch).collect();
    assert_eq!(ps, vec![60, 64, 67, 60]);
    assert!(out.windows(2).all(|w| w[1].start - w[0].start == PPQN / 4.0));
}

#[test]
fn strum_spreads_a_chord() {
    let v = defaults(STRUM);
    let notes: Vec<Note> = [60u8, 64, 67].iter().enumerate().map(|(i, &p)| Note { id: i as u32 + 1, ..Note::new(0.0, PPQN, p, 0.8) }).collect();
    let out = compute(STRUM, &ctx(&v, (0.0, PPQN), 1), &notes, &[true, true, true]);
    let s: Vec<(u8, f64)> = out.iter().map(|n| (n.pitch, n.start)).collect();
    assert_eq!(s, vec![(60, 0.0), (64, 60.0), (67, 120.0)]);
    assert_eq!(out[2].len, PPQN - 120.0);
}

#[test]
fn untargeted_notes_are_kept() {
    let v = defaults(VEL_SHAPER);
    let notes = [Note { id: 1, ..Note::new(0.0, 10.0, 60, 0.5) }, Note { id: 2, ..Note::new(100.0, 10.0, 62, 0.5) }];
    let out = compute(VEL_SHAPER, &ctx(&v, (0.0, 200.0), 1), &notes, &[true, false]);
    assert_eq!(out.len(), 2);
    assert_eq!(out[1], notes[1]);
    assert!((out[0].vel - 0.2).abs() < 1e-6);
}

#[test]
fn preview_then_apply_is_one_undo_step() {
    let mut s = Session::new(48_000.0);
    let c = clip_with(&mut s, &[(0.0, 100.0, 60), (500.0, 100.0, 62)]);
    let before = s.midi_clips[c].as_ref().unwrap().notes.clone();
    let n = s.mtool_preview(c, EUCLID, &[], f64::NAN, f64::NAN, 3);
    assert!(n > 0);
    assert_eq!(s.midi_clips[c].as_ref().unwrap().notes, before, "preview does not edit");
    assert_eq!(s.mtool_state(7), 1.0);
    let sel = s.mtool_apply().unwrap();
    assert_eq!(sel.len(), n as usize);
    assert_eq!(s.midi_clips[c].as_ref().unwrap().notes.len(), n as usize);
    assert!(s.undo() >= 0);
    assert_eq!(s.midi_clips[c].as_ref().unwrap().notes.len(), 2);
}

#[test]
fn stale_preview_is_refused() {
    let mut s = Session::new(48_000.0);
    let c = clip_with(&mut s, &[(0.0, 100.0, 60)]);
    s.mtool_preview(c, QUANTIZE, &[], f64::NAN, f64::NAN, 3);
    s.mclip(c).unwrap().add_notes(&[Note::new(300.0, 10.0, 70, 0.5)]);
    assert_eq!(s.mtool_state(7), 0.0);
    assert!(s.mtool_apply().is_none());
}

#[test]
fn time_selection_targets_only_notes_starting_inside() {
    let mut s = Session::new(48_000.0);
    let c = clip_with(&mut s, &[(0.0, 100.0, 60), (PPQN * 2.0, 100.0, 62)]);
    s.e4.tools.set(VEL_SHAPER, 0, 2.0);
    s.mtool_run(c, VEL_SHAPER, &[], PPQN, PPQN * 4.0, 1).unwrap();
    let n = &s.midi_clips[c].as_ref().unwrap().notes;
    assert!((n[0].vel - 0.8).abs() < 1e-6);
    assert!(n[1].vel < 0.8);
    let _ = ClipRef::Midi(0);
}

#[test]
fn key_steps_and_snaps() {
    let k = Key::new(0, 0);
    assert_eq!(k.snap(61), 60);
    assert_eq!(k.step(60, 1), 62);
    assert_eq!(k.step(64, -2), 60);
    assert!(Key::CHROMATIC.contains(61));
}
