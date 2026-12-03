use super::clips::{MidiClip, Note};
use super::notes::*;
use super::tracks::*;
use super::*;

const SR: f32 = 48_000.0;
const BAR: f64 = 4.0 * PPQN;

fn clip_with(notes: &[(f64, f64, u8)], length: f64) -> MidiClip {
    let mut c = MidiClip { length, ..Default::default() };
    let v: Vec<Note> = notes.iter().map(|&(s, l, p)| Note::new(s, l, p, 0.8)).collect();
    c.add_notes(&v);
    c
}

fn segs(c: &MidiClip, looped: bool, a: f64, b: f64) -> Vec<(f64, f64, f64)> {
    let mut out = Vec::new();
    c.segments(looped, a, b, |off, ca, cb, _, _| out.push((off, ca, cb)));
    out
}

#[test]
fn unlooped_clip_plays_from_start_marker_to_end() {
    let mut c = clip_with(&[], BAR);
    c.start_mark = PPQN;
    let s = segs(&c, false, 0.0, 10.0 * BAR);
    assert_eq!(s, vec![(-PPQN, PPQN, BAR)]);
}

#[test]
fn looped_clip_plays_start_to_loop_end_then_loop() {
    let mut c = clip_with(&[], 2.0 * BAR);
    c.looped = true;
    c.loop_start = BAR;
    c.loop_len = BAR;
    let s = segs(&c, true, 0.0, 4.0 * BAR);
    assert_eq!(s[0], (0.0, 0.0, 2.0 * BAR));
    assert_eq!(s[1], (BAR, BAR, 2.0 * BAR));
    assert_eq!(s[2], (2.0 * BAR, BAR, 2.0 * BAR));
    assert_eq!(c.content_at(true, 2.5 * BAR), Some(1.5 * BAR));
}

#[test]
fn whole_clip_loop_follows_the_end_marker() {
    let mut c = clip_with(&[], BAR);
    c.looped = true;
    assert!(c.set_prop(0, 2.0 * BAR));
    assert_eq!(c.prop(7), 2.0 * BAR);
}

#[test]
fn note_ids_are_unique_and_stable() {
    let mut c = clip_with(&[(0.0, 240.0, 60), (240.0, 240.0, 62)], BAR);
    let ids: Vec<u32> = c.notes.iter().map(|n| n.id).collect();
    assert!(ids[0] > 0 && ids[1] > 0 && ids[0] != ids[1]);
    let mut rec = note_rec(&c.notes[1]).to_vec();
    rec[3] = 64.0;
    assert_eq!(c.update_notes(&rec), 1);
    assert_eq!(c.notes.iter().find(|n| n.id == ids[1]).unwrap().pitch, 64);
    assert_eq!(c.remove_notes(&[ids[0]]), 1);
    let added = c.add_notes(&[Note::new(0.0, 10.0, 50, 0.5)]);
    assert!(!ids.contains(&added[0]));
}

#[test]
fn duplicate_tool_selects_the_copies() {
    let mut c = clip_with(&[(0.0, 240.0, 60), (240.0, 240.0, 62)], BAR);
    let first = c.notes[0].id;
    let out = c.tool(super::edit::OP_DUPLICATE, &[first], 0.0, 0.0, 0.0);
    assert_eq!(out.len(), 1);
    assert_ne!(out[0], first);
    let n = c.notes.iter().find(|n| n.id == out[0]).unwrap();
    assert_eq!((n.start, n.pitch), (240.0, 60));
    let mut seen = std::collections::HashSet::new();
    assert!(c.notes.iter().all(|n| seen.insert(n.id)));
}

#[test]
fn stretch_doubles_and_halves() {
    let mut c = clip_with(&[(0.0, 240.0, 60), (480.0, 240.0, 62)], BAR);
    c.tool(super::edit::OP_STRETCH, &[], 2.0, 0.0, 0.0);
    assert_eq!(c.notes[1].start, 960.0);
    assert_eq!(c.notes[1].len, 480.0);
    c.tool(super::edit::OP_STRETCH, &[], 0.5, 0.0, 0.0);
    assert_eq!(c.notes[1].start, 480.0);
}

#[test]
fn delete_tool_and_velocity_range() {
    let mut c = clip_with(&[(0.0, 240.0, 60), (480.0, 240.0, 62)], BAR);
    c.tool(OP_VEL_RANGE, &[], 0.2, 0.4, 7.0);
    assert!(c.notes.iter().all(|n| n.vel >= 0.2 && n.vel <= 0.4));
    let id = c.notes[0].id;
    c.tool(OP_DELETE, &[id], 0.0, 0.0, 0.0);
    assert_eq!(c.notes.len(), 1);
}

#[test]
fn duplicate_loop_doubles_loop_and_notes() {
    let mut c = clip_with(&[(0.0, 240.0, 60)], BAR);
    c.looped = true;
    assert_eq!(c.clip_op(CLIP_DUP_LOOP, 0.0, 0.0), 1);
    assert_eq!(c.prop(7), 2.0 * BAR);
    assert_eq!(c.length, 2.0 * BAR);
    assert!(c.notes.iter().any(|n| n.start == BAR && n.pitch == 60));
}

#[test]
fn crop_keeps_the_loop() {
    let mut c = clip_with(&[(0.0, 240.0, 60), (BAR, 240.0, 62)], 2.0 * BAR);
    c.looped = true;
    c.loop_start = BAR;
    c.loop_len = BAR;
    c.clip_op(CLIP_CROP, 0.0, 0.0);
    assert_eq!(c.length, BAR);
    assert_eq!(c.notes.len(), 1);
    assert_eq!((c.notes[0].start, c.notes[0].pitch), (0.0, 62));
}

#[test]
fn delete_time_moves_later_notes() {
    let mut c = clip_with(&[(0.0, 240.0, 60), (960.0, 240.0, 62), (1920.0, 240.0, 64)], 2.0 * BAR);
    c.clip_op(CLIP_DELETE_TIME, 900.0, 1900.0);
    assert_eq!(c.notes.len(), 2);
    assert_eq!(c.notes[1].start, 920.0);
}

#[test]
fn smf_has_header_and_notes() {
    let mut c = clip_with(&[(0.0, 960.0, 60)], BAR);
    c.name = "BASS".into();
    let b = super::smf::clip_to_smf(&c, 120.0);
    assert_eq!(&b[0..4], b"MThd");
    assert_eq!(&b[8..10], &[0, 0]);
    assert_eq!(&b[12..14], &960u16.to_be_bytes());
    assert_eq!(&b[14..18], b"MTrk");
    assert!(b.windows(3).any(|w| w == [0x90, 60, 102]));
    assert!(b.windows(3).any(|w| w == [0xFF, 0x2F, 0x00]));
}

#[test]
fn clip_notes_sound_from_the_start_marker() {
    let mut s = Session::new(SR);
    let t = s.add_midi_track(InstKind::None) as usize;
    let ci = s.new_midi_clip(BAR, false) as usize;
    {
        let c = s.mclip(ci).unwrap();
        c.add_notes(&[Note::new(0.0, 240.0, 40, 0.8), Note::new(PPQN, 240.0, 50, 0.8)]);
        c.start_mark = PPQN;
    }
    s.add_placement(t, ClipRef::Midi(ci as u32), 0.0, BAR, 0.0, false);
    s.play();
    let _ = s.process_sample(120.0);
    let st = &s.tracks[t];
    assert_eq!(st.n_active, 1);
    assert_eq!(st.active[0].0, 50);
}

#[test]
fn names_colours_clip_settings_survive_save_and_load() {
    let mut s = Session::new(SR);
    let t = s.add_midi_track(InstKind::None) as usize;
    s.set_track_name(t, "LEAD");
    s.set_track_color(t, 7);
    s.master.strip.gain = 0.5;
    let ci = s.new_midi_clip(BAR, true) as usize;
    {
        let c = s.mclip(ci).unwrap();
        c.add_notes(&[Note { rel: 0.25, ..Note::new(0.0, 240.0, 40, 0.8) }]);
        c.name = "RIFF".into();
        c.color = 3;
        c.start_mark = 120.0;
        c.loop_start = 240.0;
        c.loop_len = 480.0;
        c.sig_num = 7;
        c.sig_den = 8;
    }
    let id = s.midi_clips[ci].as_ref().unwrap().notes[0].id;
    let doc = s.save();
    let mut r = Session::new(SR);
    assert!(r.load(&doc));
    assert_eq!(r.track_name(t), "LEAD");
    assert_eq!(r.track_color(t), 7);
    assert_eq!(r.master.strip.gain, 0.5);
    let c = r.midi_clips[ci].as_ref().unwrap();
    assert_eq!((c.name.as_str(), c.color, c.start_mark, c.loop_start, c.loop_len, c.sig_num, c.sig_den), ("RIFF", 3, 120.0, 240.0, 480.0, 7, 8));
    assert_eq!((c.notes[0].id, c.notes[0].rel), (id, 0.25));
}

#[test]
fn undo_restores_track_names() {
    let mut s = Session::new(SR);
    s.checkpoint(0, 0);
    s.set_track_name(0, "MAIN");
    s.undo();
    assert_eq!(s.track_name(0), "1 SYNTH");
}

#[test]
fn sixteen_tracks_fit_and_save() {
    let mut s = Session::new(SR);
    for _ in 1..MAX_TRACKS {
        assert!(s.add_midi_track(InstKind::None) > 0);
    }
    assert_eq!(s.add_midi_track(InstKind::None), -1);
    let doc = s.save();
    let mut r = Session::new(SR);
    assert!(r.load(&doc));
    assert!(r.tracks.iter().all(|t| t.used));
}

#[test]
fn track_duplicate_copies_clips_independently() {
    let mut s = Session::new(SR);
    let t = s.add_midi_track(InstKind::DrumKit) as usize;
    let p = s.create_midi_clip_on(t, 0.0, BAR) as u32;
    let ci = match s.placement(p).unwrap().1.clip {
        ClipRef::Midi(c) => c as usize,
        _ => unreachable!(),
    };
    s.mclip(ci).unwrap().add_notes(&[Note::new(0.0, 240.0, 36, 0.8)]);
    s.set_track_name(t, "DRUMS");
    let d = s.duplicate_track(t, None) as usize;
    assert!(d > 0 && d != t);
    assert_eq!(s.tracks[d].inst, InstKind::DrumKit);
    assert_eq!(s.track_name(d), "DRUMS COPY");
    let dp = s.tracks[d].placements[0];
    assert_ne!(dp.clip, ClipRef::Midi(ci as u32));
    let order = s.display_order();
    let pos = order.iter().position(|&x| x == t).unwrap();
    assert_eq!(order[pos + 1], d);
}

#[test]
fn track_move_changes_display_order_only() {
    let mut s = Session::new(SR);
    let a = s.add_midi_track(InstKind::None) as usize;
    let b = s.add_track(TrackKind::Audio) as usize;
    assert!(s.track_move(b, 0));
    assert_eq!(s.display_order(), vec![b, 0, a]);
    let mut out = vec![0.0; 16 * TRACK_REC];
    let n = s.track_list(&mut out);
    assert_eq!(n, 3 + 2 + 1);
    assert_eq!(out[0], b as f32);
    assert_eq!(out[1], KIND_AUDIO);
    assert_eq!(out[5 * TRACK_REC + 1], KIND_MASTER);
}

#[test]
fn delete_time_shifts_later_clips_and_splits() {
    let mut s = Session::new(SR);
    let t = s.add_midi_track(InstKind::None) as usize;
    let p1 = s.create_midi_clip_on(t, 0.0, 2.0 * BAR) as u32;
    let p2 = s.create_midi_clip_on(t, 4.0 * BAR, BAR) as u32;
    assert_eq!(s.time_op(&[t], TIME_DELETE_SHIFT, BAR, 3.0 * BAR), 1);
    assert_eq!(s.placement(p1).unwrap().1.length, BAR);
    assert_eq!(s.placement(p2).unwrap().1.start, 2.0 * BAR);
}

#[test]
fn duplicate_time_inserts_a_copy() {
    let mut s = Session::new(SR);
    let t = s.add_midi_track(InstKind::None) as usize;
    let p1 = s.create_midi_clip_on(t, 0.0, BAR) as u32;
    let p2 = s.create_midi_clip_on(t, BAR, BAR) as u32;
    s.time_op(&[t], TIME_DUPLICATE, 0.0, BAR);
    assert_eq!(s.placement(p2).unwrap().1.start, 2.0 * BAR);
    assert_eq!(s.tracks[t].placements.len(), 3);
    let copy = s.tracks[t].placements.iter().find(|p| p.start == BAR).unwrap();
    assert_ne!(copy.clip, s.placement(p1).unwrap().1.clip);
}

#[test]
fn split_gives_independent_clips() {
    let mut s = Session::new(SR);
    let t = s.add_midi_track(InstKind::None) as usize;
    let p = s.create_midi_clip_on(t, 0.0, 2.0 * BAR) as u32;
    s.time_op(&[t], TIME_SPLIT, BAR, f64::NAN);
    let ps = &s.tracks[t].placements;
    assert_eq!(ps.len(), 2);
    assert_ne!(ps[0].clip, ps[1].clip);
    assert_eq!(s.placement(p).unwrap().1.length, BAR);
}

#[test]
fn duplicate_placements_go_after_the_span() {
    let mut s = Session::new(SR);
    let t = s.add_midi_track(InstKind::None) as usize;
    let p = s.create_midi_clip_on(t, BAR, BAR) as u32;
    let out = s.duplicate_placements(&[p]);
    assert_eq!(out.len(), 1);
    let (_, q) = s.placement(out[0]).unwrap();
    assert_eq!(q.start, 2.0 * BAR);
    assert_ne!(q.clip, s.placement(p).unwrap().1.clip);
}

#[test]
fn right_edge_extends_unlooped_clip() {
    let mut s = Session::new(SR);
    let t = s.add_midi_track(InstKind::None) as usize;
    let ci = s.new_midi_clip(BAR, false) as u32;
    let p = s.add_placement(t, ClipRef::Midi(ci), 0.0, BAR, 0.0, false) as u32;
    assert!(s.place_edge(p, 1, 2.0 * BAR));
    assert_eq!(s.midi_clips[ci as usize].as_ref().unwrap().length, 2.0 * BAR);
    assert!(s.place_edge(p, 0, PPQN));
    let q = s.placement(p).unwrap().1;
    assert_eq!((q.start, q.offset, q.length), (PPQN, PPQN, 2.0 * BAR - PPQN));
}

#[test]
fn track_zero_switches_to_a_drum_kit_and_back() {
    let mut s = Session::new(SR);
    assert_eq!(s.set_instrument(0, InstKind::DrumKit), 1);
    assert_eq!(s.tracks[0].inst, InstKind::DrumKit);
    assert!(s.tracks[0].kit.is_some());
    assert_eq!(s.set_instrument(0, InstKind::Synth), 1);
    assert!(s.tracks[0].synth.is_none());
    assert_eq!(s.extra_synths(), 0);
}

#[test]
fn master_mute_silences_the_mix() {
    let mut s = Session::new(SR);
    s.master.strip.mute = true;
    s.master.strip.snap(false);
    let (l, r) = s.mix(0.5, 0.5);
    assert_eq!((l, r), (0.0, 0.0));
}

#[test]
fn returns_hide_and_come_back() {
    let mut s = Session::new(SR);
    assert_eq!(s.return_add(), -1);
    assert!(s.delete_track(RETURN_B));
    assert_eq!(s.return_add(), RETURN_B as i32);
}

#[test]
fn factory_clip_keeps_its_name() {
    let mut s = Session::new(SR);
    let ci = s.factory_clip_new(0, 0);
    assert!(ci >= 0);
    let c = s.midi_clips[ci as usize].as_ref().unwrap();
    let f = crate::factory_clips::factory_clip(0).unwrap();
    assert_eq!(c.name, f.name);
    assert_eq!(c.notes.len(), f.notes.len());
    assert_eq!(c.length, f.len16 as f64 * PPQN / 4.0);
}

#[test]
fn note_clipboard_pastes_with_new_ids() {
    let mut s = Session::new(SR);
    let ci = s.new_midi_clip(BAR, true) as usize;
    let ids = s.mclip(ci).unwrap().add_notes(&[Note::new(100.0, 240.0, 60, 0.8)]);
    assert_eq!(s.midi_copy(ci, &ids, f64::NAN, f64::NAN), 1);
    let out = s.midi_paste(ci, 1000.0);
    assert_eq!(out.len(), 1);
    assert_ne!(out[0], ids[0]);
    let c = s.midi_clips[ci].as_ref().unwrap();
    assert!(c.notes.iter().any(|n| n.id == out[0] && n.start == 1000.0));
}
