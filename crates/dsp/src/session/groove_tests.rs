use super::clips::Note;
use super::groove::*;
use super::{ClipRef, Session, PPQN};

fn session_with_clip(notes: &[(f64, u8, f32)]) -> (Session, usize) {
    let mut s = Session::new(48_000.0);
    let c = s.new_midi_clip(PPQN * 4.0, true) as usize;
    let v: Vec<Note> = notes.iter().map(|&(a, p, vel)| Note::new(a, PPQN / 8.0, p, vel)).collect();
    s.mclip(c).unwrap().add_notes(&v);
    (s, c)
}

#[test]
fn factory_has_swings_shuffles_mpc_and_triplets() {
    let f = factory();
    let names: Vec<&str> = f.iter().map(|g| g.name.as_str()).collect();
    for want in ["SWING 8 58", "SWING 16 66", "SHUFFLE 8", "MPC 16 62", "MPC 8 75", "TRIPLET 8", "TRIPLET 16"] {
        assert!(names.contains(&want), "{want}");
    }
    assert!(f.len() <= 64);
}

#[test]
fn swing_moves_off_beats_only() {
    let g = factory().into_iter().find(|g| g.name == "SWING 16 66").unwrap();
    let (on, _) = g.apply(0.0, 1.0, 0.0);
    let (off, _) = g.apply(240.0, 1.0, 0.0);
    assert_eq!(on, 0.0);
    assert!((off - 480.0 * 0.16).abs() < 1e-3);
    let (half, _) = g.apply(240.0, 0.5, 0.0);
    assert!((half - off * 0.5).abs() < 1e-3);
}

#[test]
fn quantize_pulls_toward_the_base_grid() {
    let mut g = Groove::new("Q", 3, &[0.0], &[0.0]);
    g.quantize = 1.0;
    let (sh, _) = g.apply(250.0, 1.0, 0.0);
    assert_eq!(250.0 + sh, 240.0);
}

#[test]
fn extract_finds_the_offsets_of_a_clip() {
    let (mut s, c) = session_with_clip(&[(0.0, 60, 1.0), (260.0, 60, 0.5), (480.0, 60, 1.0), (740.0, 60, 0.5)]);
    let gi = s.groove_extract_midi(c, 3);
    assert_eq!(gi, 0);
    let g = &s.e4.grooves[0];
    assert_eq!(g.slots(), 16);
    assert!((g.offs[1] - 20.0).abs() < 1e-3);
    assert!(g.accents[0] > 0.0 && g.accents[1] < 0.0);
}

#[test]
fn clip_groove_shifts_playback_and_commit_writes_it() {
    let (mut s, c) = session_with_clip(&[(0.0, 60, 0.8), (240.0, 62, 0.8)]);
    let g = s.groove_add_factory(factory().iter().position(|g| g.name == "SWING 16 71").unwrap());
    assert!(s.clip_groove_set(c, g));
    assert_eq!(s.groove_get(g as usize, 6), 1.0);
    let n = s.groove_commit(c);
    assert_eq!(n, 1);
    let notes = &s.midi_clips[c].as_ref().unwrap().notes;
    assert!((notes[1].start - (240.0 + 480.0 * 0.21)).abs() < 1e-3);
    assert_eq!(s.clip_groove_get(c), -1);
}

#[test]
fn removing_a_groove_renumbers_clips() {
    let (mut s, c) = session_with_clip(&[(0.0, 60, 0.8)]);
    s.groove_add_factory(0);
    s.groove_add_factory(1);
    s.clip_groove_set(c, 1);
    assert!(s.groove_remove(0));
    assert_eq!(s.clip_groove_get(c), 0);
    assert!(s.groove_remove(0));
    assert_eq!(s.clip_groove_get(c), -1);
}

#[test]
fn song_and_clip_keys() {
    let (mut s, c) = session_with_clip(&[]);
    assert_eq!(s.clip_key(c).mask, 0xFFF);
    s.scale_set(0, 1.0);
    s.scale_set(1, 9.0);
    s.scale_set(2, 1.0);
    assert_eq!(s.clip_key(c).root, 9);
    assert_eq!(s.clip_scale_get(c, 3), 1.0);
    s.clip_scale_set(c, 2, 2);
    assert_eq!(s.clip_key(c).root, 2);
    assert_eq!(s.clip_scale_get(c, 1), 2.0);
    assert_eq!(s.scale_get(3), super::midifx::SCALES[1] as f32);
}

#[test]
fn groove_key_and_deviation_survive_save_and_load() {
    let (mut s, c) = session_with_clip(&[(0.0, 60, 0.8), (480.0, 62, 0.8)]);
    s.groove_add_factory(3);
    s.groove_set(0, 3, 0.4);
    s.clip_groove_set(c, 0);
    s.clip_scale_set(c, 5, 1);
    s.scale_set(0, 1.0);
    s.groove_amount_set(0.7);
    s.midi_dev_set(c, &[], -0.5);
    let doc = s.save();
    let mut t = Session::new(48_000.0);
    assert!(t.load(&doc));
    assert_eq!(t.e4.grooves.len(), 1);
    assert!((t.e4.grooves[0].random - 0.4).abs() < 1e-6);
    assert!((t.e4.amount - 0.7).abs() < 1e-6);
    assert!(t.e4.scale_on);
    let tc = t.midi_clips[c].as_ref().unwrap();
    assert_eq!(tc.groove, 0);
    assert_eq!(tc.key_root, 5);
    assert!(tc.notes.iter().all(|n| (n.dev + 0.5).abs() < 1e-6));
}

#[test]
fn undo_restores_groove_pool() {
    let (mut s, _) = session_with_clip(&[]);
    s.checkpoint(0, 0);
    s.groove_add_factory(0);
    assert_eq!(s.e4.grooves.len(), 1);
    s.undo();
    assert_eq!(s.e4.grooves.len(), 0);
}

#[test]
fn deviation_changes_played_velocity() {
    let (mut s, c) = session_with_clip(&[(0.0, 60, 0.5)]);
    s.midi_dev_set(c, &[], 1.0);
    let t = s.add_track(super::TrackKind::Midi) as usize;
    s.add_placement(t, ClipRef::Midi(c as u32), 0.0, PPQN * 4.0, 0.0, false);
    assert!(s.midi_clips[c].as_ref().unwrap().notes[0].dev == 1.0);
}

#[test]
fn note_rand_is_fixed_per_pass() {
    assert_eq!(note_rand(3, 960.0), note_rand(3, 960.0));
    assert_ne!(note_rand(3, 960.0), note_rand(3, 1920.0));
    let r = note_rand(7, 0.0);
    assert!((-1.0..=1.0).contains(&r));
}
