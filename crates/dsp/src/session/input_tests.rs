use super::input::*;
use super::inst_drumkit::{lf, pf, Mapping, NUM_RETURNS};
use super::sampler::{Keyed, Pad as OldPad, NUM_PADS as OLD_PADS};
use super::*;

const SR: f32 = 48_000.0;

fn tone(s: &mut Session, n: usize) -> i32 {
    let id = s.pool.alloc(n, 1, SR);
    s.pool.write(id as usize, 0, 0, &(0..n).map(|i| 0.5 * (i as f32 * 0.05).sin()).collect::<Vec<_>>());
    id
}

fn run(s: &mut Session, n: usize) -> f32 {
    let mut p = 0.0_f32;
    for _ in 0..n {
        let o = s.process_sample(120.0);
        p = p.max(o.l.abs()).max(o.r.abs());
    }
    p
}

fn kit_track(s: &mut Session) -> usize {
    let smp = tone(s, 24_000);
    let t = s.add_midi_track(InstKind::DrumKit) as usize;
    s.tracks[t].kit_mut().unwrap().assign(36, 0, smp);
    t
}

#[test]
fn midi_tracks_hold_any_instrument_and_keep_clips_on_switch() {
    let mut s = Session::new(SR);
    let t = s.add_midi_track(InstKind::None) as usize;
    assert_eq!(s.tracks[t].kind, TrackKind::Midi);
    let c = s.new_midi_clip(PPQN, false);
    assert!(s.add_placement(t, ClipRef::Midi(c as u32), 0.0, PPQN, 0.0, false) >= 0);
    for k in [InstKind::DrumKit, InstKind::Sampler, InstKind::Synth, InstKind::None, InstKind::DrumKit] {
        assert_eq!(s.set_instrument(t, k), 1);
        assert_eq!(s.tracks[t].inst, k);
        assert_eq!(s.tracks[t].placements.len(), 1);
    }
    assert!(s.tracks[t].kit.is_some() && s.tracks[t].synth.is_none() && s.tracks[t].smp.is_none());
}

#[test]
fn synth_choice_is_unavailable_at_the_engine_limit() {
    let mut s = Session::new(SR);
    for _ in 0..MAX_EXTRA_SYNTHS {
        assert!(s.add_midi_track(InstKind::Synth) > 0);
    }
    assert_eq!(s.add_midi_track(InstKind::Synth), -REASON_SYNTH_LIMIT);
    let t = s.add_midi_track(InstKind::DrumKit) as usize;
    assert_eq!(s.instrument_available(t, InstKind::Synth), REASON_SYNTH_LIMIT);
    assert_eq!(s.set_instrument(t, InstKind::Synth), -REASON_SYNTH_LIMIT);
    assert_eq!(s.tracks[t].inst, InstKind::DrumKit);
    let first = (1..MAX_TRACKS).find(|&i| s.tracks[i].synth.is_some()).unwrap();
    assert_eq!(s.set_instrument(first, InstKind::None), 1);
    assert_eq!(s.instrument_available(t, InstKind::Synth), 0);
    assert_eq!(s.set_instrument(t, InstKind::Synth), 1);
}

#[test]
fn audio_tracks_take_no_instrument_and_track_zero_takes_any() {
    let mut s = Session::new(SR);
    let a = s.add_track(TrackKind::Audio) as usize;
    assert_eq!(s.instrument_available(a, InstKind::DrumKit), REASON_TRACK);
    assert_eq!(s.set_instrument(0, InstKind::DrumKit), 1);
    assert_eq!(s.tracks[0].inst, InstKind::DrumKit);
}

#[test]
fn older_kinds_map_to_midi_tracks() {
    let mut s = Session::new(SR);
    let k = s.add_track(TrackKind::Sampler) as usize;
    assert_eq!((s.tracks[k].kind, s.tracks[k].inst), (TrackKind::Midi, InstKind::DrumKit));
    let y = s.add_track(TrackKind::Synth) as usize;
    assert_eq!((s.tracks[y].kind, s.tracks[y].inst), (TrackKind::Midi, InstKind::Synth));
}

#[test]
fn clips_play_the_kit() {
    let mut s = Session::new(SR);
    let t = kit_track(&mut s);
    let c = s.new_midi_clip(PPQN, true);
    s.midi_clip_mut(c as usize).unwrap().set_notes(&[0.0, 200.0, 36.0, 1.0, 0.0]);
    s.add_placement(t, ClipRef::Midi(c as u32), 0.0, 4.0 * PPQN, 0.0, false);
    s.play();
    assert!(run(&mut s, 4800) > 0.1);
}

#[test]
fn keyboard_goes_to_the_selected_track_or_the_armed_ones() {
    let mut s = Session::new(SR);
    let a = kit_track(&mut s);
    let b = kit_track(&mut s);
    assert_eq!(s.input_note(36, 1.0), 0, "nothing selected or armed");
    s.select_track(a as i32);
    assert_eq!(s.input_note(36, 1.0), 1);
    run(&mut s, 10);
    assert_eq!(s.tracks[a].inst_voices(), 1);
    assert_eq!(s.tracks[b].inst_voices(), 0);
    s.arm_track(b, true);
    assert_eq!(s.input_targets(), 1 << b);
    s.input_note(36, 1.0);
    run(&mut s, 10);
    assert_eq!(s.tracks[b].inst_voices(), 1);
}

#[test]
fn note_off_reaches_the_tracks_of_the_note_on() {
    let mut s = Session::new(SR);
    let a = kit_track(&mut s);
    s.tracks[a].kit_mut().unwrap().layer_set(36, 0, lf::GATE, 1.0);
    s.tracks[a].kit_mut().unwrap().layer_set(36, 0, lf::DECAY, 0.005);
    s.select_track(a as i32);
    s.input_note(36, 1.0);
    run(&mut s, 100);
    s.select_track(-1);
    assert_eq!(s.input_note(36, 0.0), 1);
    run(&mut s, 4800);
    assert_eq!(s.tracks[a].inst_voices(), 0);
}

#[test]
fn recording_writes_a_clip_at_the_take_start() {
    let mut s = Session::new(SR);
    let t = kit_track(&mut s);
    s.arm_track(t, true);
    s.seek(PPQN * 4.0);
    s.record_start(0, 0);
    assert_eq!(s.rec.state, REC_ON);
    assert!(s.playing());
    run(&mut s, 10);
    s.input_note(36, 0.9);
    run(&mut s, 12_000);
    s.input_note(36, 0.0);
    run(&mut s, 100);
    let mut buf = [0.0; 10];
    assert_eq!(s.record_notes(t, &mut buf), 1);
    s.stop();
    assert_eq!(s.rec.state, REC_OFF);
    let p = s.tracks[t].placements.last().copied().expect("a placement");
    assert!(p.start <= PPQN * 4.0 + 1.0);
    let ClipRef::Midi(ci) = p.clip else { panic!() };
    let c = s.midi_clips[ci as usize].as_ref().unwrap();
    assert_eq!(c.notes.len(), 1);
    assert_eq!(c.notes[0].pitch, 36);
    assert!((c.notes[0].vel - 0.9).abs() < 1e-6);
    let ticks_per_sample = 120.0 / 60.0 * PPQN / SR as f64;
    assert!((c.notes[0].len - 12_000.0 * ticks_per_sample).abs() < 2.0);
    assert_eq!(c.length % (4.0 * PPQN), 0.0);
    assert_eq!(s.undo_depth().0, 1);
}

#[test]
fn record_quantise_moves_note_starts_to_the_grid() {
    let mut s = Session::new(SR);
    let t = kit_track(&mut s);
    s.arm_track(t, true);
    s.record_start(0, 5);
    run(&mut s, 2600);
    s.input_note(36, 1.0);
    run(&mut s, 100);
    s.record_stop();
    assert!(s.playing(), "the transport keeps running");
    let p = s.tracks[t].placements[0];
    let ClipRef::Midi(ci) = p.clip else { panic!() };
    let n = s.midi_clips[ci as usize].as_ref().unwrap().notes[0];
    assert_eq!((p.start + n.start) % 240.0, 0.0);
}

#[test]
fn count_in_clicks_then_starts_the_transport() {
    let mut s = Session::new(SR);
    let t = kit_track(&mut s);
    s.arm_track(t, true);
    s.metronome.beats_per_bar = 4;
    s.record_start(1, 0);
    assert_eq!(s.rec.state, REC_COUNT_IN);
    assert!(!s.playing());
    assert_eq!(s.rec.count_in_beats_left(), 4.0);
    let beat = (SR as f64 * 0.5) as usize;
    let p = run(&mut s, 10);
    assert!(p > 0.0, "a click");
    run(&mut s, 4 * beat - 10);
    run(&mut s, 2);
    assert!(s.playing());
    assert_eq!(s.rec.state, REC_ON);
}

#[test]
fn no_armed_track_arms_the_selected_one() {
    let mut s = Session::new(SR);
    let t = kit_track(&mut s);
    s.select_track(t as i32);
    s.record_start(0, 0);
    assert!(s.tracks[t].armed);
}

#[test]
fn auditioning_is_not_recorded() {
    let mut s = Session::new(SR);
    let t = kit_track(&mut s);
    s.arm_track(t, true);
    s.record_start(0, 0);
    s.inst_note(t, 36, 1.0);
    run(&mut s, 100);
    assert!(s.rec.notes.is_empty());
}

#[test]
fn inst_state_reports_kind_arm_and_pad_activity() {
    let mut s = Session::new(SR);
    let t = kit_track(&mut s);
    s.select_track(t as i32);
    s.arm_track(t, true);
    s.inst_note(t, 36, 1.0);
    let mut out = vec![0.0; INST_STATE_LEN];
    assert_eq!(s.write_inst_state(t, &mut out), INST_STATE_LEN);
    assert_eq!(out[0], 3.0);
    assert_eq!(out[1], 1.0);
    assert_eq!(out[2], 1.0);
    assert_eq!(out[10], 1.0);
    assert!(out[INST_STATE_HEAD + 36] > 0.5);
    s.write_inst_state(0, &mut out);
    assert_eq!(out[0], 1.0);
}

fn rich_kit(s: &mut Session) -> usize {
    let t = kit_track(s);
    let k = s.tracks[t].kit_mut().unwrap();
    k.layer_set(36, 0, lf::FX, 3.0);
    k.layer_set(36, 0, lf::FX1, 0.9);
    k.assign(36, 1, 0);
    k.set_name(36, "KICK");
    k.pad_set(36, pf::CHOKE, 4.0);
    k.pad_set(36, pf::COLOUR, 0xFF8800 as f32);
    k.fx_set(NUM_RETURNS + 36, 1455, 1.0);
    k.fx_set(1, 1459, 0.5);
    k.set(inst_drumkit::kf::RETURNS, 2.0);
    k.map_macro(Mapping { macro_i: 1, scope: 0, pad: 36, layer: 0, field: lf::FREQ, min: 200.0, max: 2000.0 });
    k.macro_names[1] = "TONE".into();
    t
}

#[test]
fn save_and_load_keep_the_kit() {
    let mut s = Session::new(SR);
    let t = rich_kit(&mut s);
    s.arm_track(t, true);
    let doc = s.save();
    assert_eq!(&doc[..4], b"BSS3");
    let mut d = Session::new(SR);
    d.pool = core::mem::take(&mut s.pool);
    assert!(d.load(&doc));
    let (a, b) = (s.tracks[t].kit().unwrap(), d.tracks[t].kit().unwrap());
    assert_eq!(a.pads, b.pads);
    assert_eq!(a.v, b.v);
    assert_eq!(a.mappings, b.mappings);
    assert_eq!(b.macro_names[1], "TONE");
    assert_eq!(b.fx_get(NUM_RETURNS + 36, 1455), 1.0);
    assert_eq!(b.fx_get(1, 1459), 0.5);
    assert!(d.tracks[t].armed);
    assert_eq!(d.save(), doc);
}

#[test]
fn save_and_load_keep_the_sampler() {
    let mut s = Session::new(SR);
    let smp = tone(&mut s, 24_000);
    let t = s.add_midi_track(InstKind::Sampler) as usize;
    {
        let Session { tracks, pool, .. } = &mut s;
        let sm = tracks[t].smp_mut().unwrap();
        sm.set_sample(smp, pool);
        sm.set(inst_sampler::field::TRANSPOSE, 5.0);
        sm.prepare(pool, 120.0);
    }
    let doc = s.save();
    let mut d = Session::new(SR);
    d.pool = core::mem::take(&mut s.pool);
    assert!(d.load(&doc));
    assert_eq!(d.tracks[t].inst, InstKind::Sampler);
    assert_eq!(d.tracks[t].smp().unwrap().get(inst_sampler::field::TRANSPOSE), 5.0);
    assert_eq!(d.tracks[t].smp().unwrap().sample, smp);
}

#[test]
fn undo_restores_the_instrument_after_a_switch() {
    let mut s = Session::new(SR);
    let t = rich_kit(&mut s);
    let pads = s.tracks[t].kit().unwrap().pads.clone();
    s.checkpoint(0, 0);
    s.set_instrument(t, InstKind::Synth);
    assert!(s.tracks[t].kit.is_none());
    s.undo();
    assert_eq!(s.tracks[t].inst, InstKind::DrumKit);
    assert_eq!(s.tracks[t].kit().unwrap().pads, pads);
    s.redo();
    assert_eq!(s.tracks[t].inst, InstKind::Synth);
    assert!(s.tracks[t].synth.is_some());
}

#[test]
fn undo_of_a_pad_edit_keeps_voices_sounding() {
    let mut s = Session::new(SR);
    let t = kit_track(&mut s);
    s.inst_note(t, 36, 1.0);
    s.checkpoint(0, 0);
    s.tracks[t].kit_mut().unwrap().pad_set(36, pf::VOLUME, -6.0);
    s.undo();
    assert_eq!(s.tracks[t].kit().unwrap().pad_get(36, pf::VOLUME), 0.0);
    assert_eq!(s.tracks[t].inst_voices(), 1);
}

#[test]
fn older_documents_load_pads_as_a_kit() {
    let mut pads = [OldPad::default(); OLD_PADS];
    pads[0] = OldPad { sample: 0, gain: 0.5, pitch: 3.0, start: 0.2, end: 0.6, choke: 2, ..Default::default() };
    pads[5] = OldPad { sample: 1, reverse: true, ..Default::default() };
    let doc = store::legacy_doc(false, &pads, &Keyed::default(), &[]);
    let mut s = Session::new(SR);
    assert!(s.load(&doc));
    let t = &s.tracks[1];
    assert_eq!((t.kind, t.inst), (TrackKind::Midi, InstKind::DrumKit));
    assert_eq!(t.placements.len(), 1);
    let k = t.kit().unwrap();
    assert_eq!(k.layer_get(36, 0, lf::SAMPLE), 0.0);
    assert!((k.layer_get(36, 0, lf::GAIN) - inst_drumkit::lin_to_db(0.5)).abs() < 1e-4);
    assert_eq!(k.layer_get(36, 0, lf::TRANSPOSE), 3.0);
    assert!((k.layer_get(36, 0, lf::START) - 0.2).abs() < 1e-6);
    assert!((k.layer_get(36, 0, lf::LENGTH) - 0.5).abs() < 1e-5);
    assert_eq!(k.pad_get(36, pf::CHOKE), 2.0);
    assert_eq!(k.layer_get(41, 0, lf::REVERSE), 1.0);
    assert_eq!(k.pads_used().collect::<Vec<_>>(), vec![36, 41]);
}

#[test]
fn older_documents_load_keyed_mode_as_a_sampler() {
    let mut s0 = Session::new(SR);
    let smp = tone(&mut s0, 24_000);
    let k = Keyed { sample: smp, root: 48.0, attack: 0.01, release: 0.3, ..Default::default() };
    let doc = store::legacy_doc(true, &[OldPad::default(); OLD_PADS], &k, &[]);
    assert!(s0.load(&doc));
    let t = &s0.tracks[1];
    assert_eq!((t.kind, t.inst), (TrackKind::Midi, InstKind::Sampler));
    let sm = t.smp().unwrap();
    assert_eq!(sm.sample, smp);
    assert_eq!(sm.get(inst_sampler::field::MODE), inst_sampler::MODE_CLASSIC as f32);
    assert_eq!(sm.get(inst_sampler::field::ROOT), 48.0);
}

#[test]
fn kit_presets_round_trip() {
    let mut s = Session::new(SR);
    let t = rich_kit(&mut s);
    let preset = s.kit_export(t).unwrap();
    let u = s.add_midi_track(InstKind::None) as usize;
    assert!(s.kit_import(u, &preset));
    assert_eq!(s.tracks[u].kit().unwrap().pads, s.tracks[t].kit().unwrap().pads);
    assert!(!s.kit_import(u, b"nope"));
}

#[test]
fn bounce_covers_kit_tracks() {
    let mut e = crate::BassSynthEngine::new(SR);
    let t = rich_kit(&mut e.session);
    let c = e.session.new_midi_clip(PPQN, true);
    e.session.midi_clip_mut(c as usize).unwrap().set_notes(&[0.0, 200.0, 36.0, 1.0, 0.0]);
    e.session.add_placement(t, ClipRef::Midi(c as u32), 0.0, 4.0 * PPQN, 0.0, false);
    let a = e.bounce(t as i32, 0.0, 4.0 * PPQN, 0.5);
    let b = e.bounce(t as i32, 0.0, 4.0 * PPQN, 0.5);
    let (sa, sb) = (e.session.pool.get(a).unwrap(), e.session.pool.get(b).unwrap());
    assert!(sa.ch[0].iter().any(|v| v.abs() > 1e-3));
    assert_eq!(sa.ch, sb.ch);
}

#[test]
fn slices_to_kit_and_clip() {
    let mut s = Session::new(SR);
    let data: Vec<f32> = (0..48_000).map(|i| if i % 12_000 < 600 { 0.8 } else { 0.0 }).collect();
    let id = s.pool.alloc(data.len(), 1, SR);
    s.pool.write(id as usize, 0, 0, &data);
    let t = s.add_midi_track(InstKind::Sampler) as usize;
    {
        let Session { tracks, pool, .. } = &mut s;
        let sm = tracks[t].smp_mut().unwrap();
        sm.set_sample(id, pool);
        sm.set(inst_sampler::field::MODE, inst_sampler::MODE_SLICE as f32);
        sm.set(inst_sampler::field::SLICE_METHOD, inst_sampler::SLICE_REGION as f32);
        sm.set(inst_sampler::field::SLICE_REGIONS, 4.0);
        sm.prepare(pool, 120.0);
    }
    let pid = s.smp_to_clip(t, 0.0);
    assert!(pid >= 0);
    let n = s.smp_to_kit(t);
    assert!(n >= 2);
    assert_eq!(s.tracks[t].inst, InstKind::DrumKit);
    let k = s.tracks[t].kit().unwrap();
    assert_eq!(k.pads_used().next(), Some(36));
    assert_eq!(s.tracks[t].placements.len(), 1);
}

// ---- recording into takes ----

const BEAT_SAMPLES: usize = 24_000;

fn take_clip(s: &Session, track: usize) -> (Placement, u32) {
    let pid = s.record_take(track).expect("a take");
    let (_, p) = s.placement(pid).unwrap();
    let ClipRef::Midi(ci) = p.clip else { panic!() };
    (p, ci)
}

#[test]
fn the_take_grows_and_shows_notes_while_recording() {
    let mut s = Session::new(SR);
    let t = kit_track(&mut s);
    s.arm_track(t, true);
    s.record_start(0, 0);
    let (p0, ci) = take_clip(&s, t);
    s.input_note(36, 0.8);
    run(&mut s, BEAT_SAMPLES);
    let (p1, _) = take_clip(&s, t);
    assert!(p1.length > p0.length, "the placement grows");
    let c = s.midi_clips[ci as usize].as_ref().unwrap();
    assert_eq!(c.notes.len(), 1, "the note is in the clip before the take ends");
    assert!(c.notes[0].len > PPQN * 0.9, "a held note grows");
    s.input_note_rel(36, 0.25);
    run(&mut s, 10);
    let c = s.midi_clips[ci as usize].as_ref().unwrap();
    assert!((c.notes[0].rel - 0.25).abs() < 1e-6, "release velocity is recorded");
    s.record_stop();
    assert_eq!(s.record_take(t), None);
}

#[test]
fn overdub_merges_into_the_clip_under_the_playhead() {
    let mut s = Session::new(SR);
    let t = kit_track(&mut s);
    let c = s.new_midi_clip(4.0 * PPQN, true);
    let pid = s.add_placement(t, ClipRef::Midi(c as u32), 0.0, 8.0 * PPQN, 0.0, false);
    s.midi_clip_mut(c as usize).unwrap().add_notes(&[super::clips::Note::new(0.0, 100.0, 38, 1.0)]);
    s.arm_track(t, true);
    s.rec.overdub = true;
    s.seek(5.0 * PPQN);
    s.record_start(0, 0);
    s.input_note(40, 1.0);
    run(&mut s, 100);
    s.input_note(40, 0.0);
    run(&mut s, 10);
    s.record_stop();
    assert_eq!(s.tracks[t].placements.len(), 1, "no new clip");
    assert_eq!(s.placement(pid as u32).unwrap().1.length, 8.0 * PPQN);
    let notes = &s.midi_clips[c as usize].as_ref().unwrap().notes;
    assert_eq!(notes.len(), 2);
    let n = notes.iter().find(|n| n.pitch == 40).unwrap();
    assert!((n.start - PPQN).abs() < 2.0, "loop-mapped into the clip, got {}", n.start);
}

#[test]
fn without_overdub_the_take_replaces_what_it_covers() {
    let mut s = Session::new(SR);
    let t = kit_track(&mut s);
    let c = s.new_midi_clip(16.0 * PPQN, false);
    s.add_placement(t, ClipRef::Midi(c as u32), 0.0, 16.0 * PPQN, 0.0, false);
    s.arm_track(t, true);
    s.seek(4.0 * PPQN);
    s.record_start(0, 0);
    s.input_note(36, 1.0);
    run(&mut s, 100);
    s.input_note(36, 0.0);
    run(&mut s, 10);
    s.record_stop();
    let ps = &s.tracks[t].placements;
    assert_eq!(ps.len(), 3, "the old clip is split around the take");
    assert_eq!(ps[0].end(), 4.0 * PPQN);
    assert_eq!(ps[1].start, 4.0 * PPQN);
    assert_eq!(ps[2].start, 8.0 * PPQN);
    assert_eq!(ps[2].offset, 8.0 * PPQN);
}

#[test]
fn loop_recording_layers_passes_and_undo_removes_the_last() {
    let mut s = Session::new(SR);
    let t = kit_track(&mut s);
    s.arm_track(t, true);
    s.set_loop(true, 0.0, PPQN);
    s.record_start(0, 0);
    s.input_note(36, 1.0);
    run(&mut s, 100);
    s.input_note(36, 0.0);
    run(&mut s, BEAT_SAMPLES);
    assert_eq!(s.rec.pass, 1);
    s.input_note(42, 1.0);
    run(&mut s, 100);
    s.input_note(42, 0.0);
    run(&mut s, 100);
    let (p, ci) = take_clip(&s, t);
    assert_eq!(p.start, 0.0);
    assert_eq!(s.midi_clips[ci as usize].as_ref().unwrap().notes.len(), 2, "both passes in one clip");
    s.record_stop();
    s.stop();
    let undo_steps = s.undo_depth().0;
    assert_eq!(undo_steps, 2, "one step per pass");
    s.undo();
    let ClipRef::Midi(ci) = s.tracks[t].placements[0].clip else { panic!() };
    let notes = &s.midi_clips[ci as usize].as_ref().unwrap().notes;
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].pitch, 36);
}

#[test]
fn punch_in_waits_for_the_loop_start() {
    let mut s = Session::new(SR);
    let t = kit_track(&mut s);
    s.arm_track(t, true);
    s.set_loop(false, 2.0 * PPQN, 4.0 * PPQN);
    s.loop_start = 2.0 * PPQN;
    s.loop_end = 4.0 * PPQN;
    s.rec.punch_in = true;
    s.rec.punch_out = true;
    s.record_start(0, 0);
    assert_eq!(s.rec.state, REC_WAIT);
    s.input_note(36, 1.0);
    run(&mut s, 100);
    s.input_note(36, 0.0);
    assert!(s.record_take(t).is_none());
    run(&mut s, 2 * BEAT_SAMPLES);
    assert_eq!(s.rec.state, REC_ON);
    s.input_note(38, 1.0);
    run(&mut s, 100);
    s.input_note(38, 0.0);
    run(&mut s, 2 * BEAT_SAMPLES + 100);
    assert_eq!(s.rec.state, REC_OFF, "punch out ends the take");
    let p = s.tracks[t].placements[0];
    assert_eq!(p.start, 2.0 * PPQN);
    let ClipRef::Midi(ci) = p.clip else { panic!() };
    let notes = &s.midi_clips[ci as usize].as_ref().unwrap().notes;
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].pitch, 38);
}

#[test]
fn requantise_restores_the_played_timing() {
    let mut s = Session::new(SR);
    let t = kit_track(&mut s);
    s.arm_track(t, true);
    s.record_start(0, 5);
    run(&mut s, 2600);
    s.input_note(36, 1.0);
    run(&mut s, 100);
    s.input_note(36, 0.0);
    run(&mut s, 10);
    s.record_stop();
    let ClipRef::Midi(ci) = s.tracks[t].placements[0].clip else { panic!() };
    assert_eq!(s.midi_clips[ci as usize].as_ref().unwrap().notes[0].start, 0.0);
    assert_eq!(s.record_requantise(ci, 0), 1);
    let st = s.midi_clips[ci as usize].as_ref().unwrap().notes[0].start;
    assert!((st - 2600.0 * 0.04).abs() < 1.0, "played timing, got {st}");
    s.record_requantise(ci, 1);
    assert_eq!(s.midi_clips[ci as usize].as_ref().unwrap().notes[0].start, 0.0);
}

#[test]
fn a_note_quantised_ahead_is_not_played_twice() {
    let mut s = Session::new(SR);
    let t = kit_track(&mut s);
    s.arm_track(t, true);
    s.record_start(0, 5);
    run(&mut s, 5000);
    s.input_note(36, 1.0);
    run(&mut s, 2);
    let (_, ci) = take_clip(&s, t);
    assert!(s.midi_clips[ci as usize].as_ref().unwrap().notes[0].mute, "muted until the playhead passes it");
    run(&mut s, 2000);
    assert!(!s.midi_clips[ci as usize].as_ref().unwrap().notes[0].mute);
}

#[test]
fn capture_turns_the_last_phrase_into_a_clip() {
    let mut s = Session::new(SR);
    let t = kit_track(&mut s);
    s.select_track(t as i32);
    for k in 0..4 {
        s.input_note(36 + k, 1.0);
        run(&mut s, BEAT_SAMPLES / 2);
        s.input_note(36 + k, 0.0);
        run(&mut s, BEAT_SAMPLES / 2);
    }
    assert_eq!(s.capture_count(), 4);
    let pid = s.capture(None, 8.0 * PPQN);
    assert!(pid >= 0);
    let (_, p) = s.placement(pid as u32).unwrap();
    assert_eq!(p.start, 8.0 * PPQN);
    let ClipRef::Midi(ci) = p.clip else { panic!() };
    let notes = &s.midi_clips[ci as usize].as_ref().unwrap().notes;
    assert_eq!(notes.len(), 4);
    assert!((notes[1].start - PPQN).abs() < 2.0, "tempo-relative spacing, got {}", notes[1].start);
    assert_eq!(p.length, 4.0 * PPQN);
}

#[test]
fn step_input_writes_chords_and_advances() {
    let mut s = Session::new(SR);
    let t = kit_track(&mut s);
    s.select_track(t as i32);
    let c = s.new_midi_clip(4.0 * PPQN, true);
    s.record_field_set(13, c as f32);
    s.record_field_set(12, 240.0);
    s.record_field_set(10, 1.0);
    s.input_note(60, 1.0);
    s.input_note(64, 1.0);
    run(&mut s, 10);
    s.input_note(60, 0.0);
    s.input_note(64, 0.0);
    run(&mut s, 10);
    s.input_note(67, 1.0);
    run(&mut s, 10);
    s.input_note(67, 0.0);
    run(&mut s, 10);
    let notes = &s.midi_clips[c as usize].as_ref().unwrap().notes;
    assert_eq!(notes.len(), 3);
    assert_eq!(notes.iter().filter(|n| n.start == 0.0).count(), 2, "a chord at the first step");
    assert!(notes.iter().any(|n| n.pitch == 67 && n.start == 240.0 && n.len == 240.0));
    assert_eq!(s.record_field(11), 480.0);
}

#[test]
fn external_midi_plays_records_and_bends() {
    let mut s = Session::new(SR);
    let t = kit_track(&mut s);
    s.arm_track(t, true);
    s.record_start(0, 0);
    assert!(s.midi_in(0x90, 36, 100));
    run(&mut s, 100);
    assert!(s.midi_in(0xE0, 0, 127));
    assert!(s.midi_in(0xD0, 64, 0));
    run(&mut s, 100);
    assert!(s.midi_in(0x80, 36, 32));
    run(&mut s, 10);
    let (_, ci) = take_clip(&s, t);
    let c = s.midi_clips[ci as usize].as_ref().unwrap();
    assert_eq!(c.notes.len(), 1);
    assert!((c.notes[0].vel - 100.0 / 127.0).abs() < 1e-6);
    assert!((c.notes[0].rel - 32.0 / 127.0).abs() < 1e-6);
    assert!(c.ctl.iter().any(|p| p.lane == 0 && p.val > 0.95));
    assert!(c.ctl.iter().any(|p| p.lane == CTL_PRESSURE));
    let held = c.ctl_at(f64::MAX);
    assert!(held[0].unwrap() > 0.95, "aftertouch does not land in the bend lane");
}

#[test]
fn sustain_pedal_holds_note_offs() {
    let mut s = Session::new(SR);
    let t = kit_track(&mut s);
    s.select_track(t as i32);
    s.midi_in(0xB0, 64, 127);
    s.midi_in(0x90, 36, 100);
    s.midi_in(0x80, 36, 0);
    run(&mut s, 10);
    assert_ne!(s.input_held[36], 0, "held by the pedal");
    s.midi_in(0xB0, 64, 0);
    assert_eq!(s.input_held[36], 0);
}
