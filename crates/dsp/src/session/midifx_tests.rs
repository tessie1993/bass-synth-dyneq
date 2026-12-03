use super::clips::Note;
use super::midifx::*;
use super::*;

const SR: f32 = 48_000.0;

fn ctx() -> Ctx {
    Ctx { sr: SR, bpm: 120.0, playing: false, beat: 0.0 }
}

fn on(n: u8, v: f32) -> NoteEvent {
    NoteEvent { on: true, note: n, vel: v }
}

fn offe(n: u8) -> NoteEvent {
    NoteEvent { on: false, note: n, vel: 0.0 }
}

fn feed(c: &mut MidiFxChain, e: NoteEvent) -> Vec<NoteEvent> {
    let mut b = Buf::new();
    c.process(e, &mut b);
    b.as_slice().to_vec()
}

fn ticks(c: &mut MidiFxChain, n: usize) -> Vec<NoteEvent> {
    let mut v = Vec::new();
    for _ in 0..n {
        let mut b = Buf::new();
        c.tick(ctx(), &mut b);
        v.extend_from_slice(b.as_slice());
    }
    v
}

fn ons(v: &[NoteEvent]) -> Vec<u8> {
    v.iter().filter(|e| e.on).map(|e| e.note).collect()
}

fn offs(v: &[NoteEvent]) -> Vec<u8> {
    v.iter().filter(|e| !e.on).map(|e| e.note).collect()
}

/// Every note-on followed by its note-off, never two ons of one note in a row at the instrument.
fn balanced(v: &[NoteEvent]) -> bool {
    let mut held = [false; 128];
    for e in v {
        let h = &mut held[e.note as usize];
        if e.on {
            if *h {
                return false;
            }
            *h = true;
        } else {
            *h = false;
        }
    }
    held.iter().all(|h| !h)
}

fn chain(kind: u8) -> MidiFxChain {
    let mut c = MidiFxChain::new();
    assert_eq!(c.add(kind, None), Some(0));
    c
}

#[test]
fn field_tables_have_defaults_in_range() {
    for k in 1..=NUM_KINDS {
        let f = fields(k);
        assert!(!f.is_empty() && f.len() <= MAX_FIELDS);
        for d in f {
            assert!(d.min <= d.def && d.def <= d.max);
        }
    }
    assert!(fields(0).is_empty());
    assert_eq!(clamp_field(PITCH, pitch::TRANSPOSE, 100.0), Some(48.0));
    assert_eq!(clamp_field(PITCH, pitch::TRANSPOSE, 3.4), Some(3.0));
    assert_eq!(clamp_field(PITCH, 99, 0.0), None);
}

#[test]
fn scale_snap() {
    let major = SCALES[0];
    assert_eq!(snap_to_scale(60, 0, major), 60);
    assert_eq!(snap_to_scale(61, 0, major), 60);
    assert_eq!(snap_to_scale(66, 0, major), 65);
    assert_eq!(snap_to_scale(61, 1, major), 61);
    assert_eq!(snap_to_scale(70, 0, SCALES[13]), 70);
    for m in SCALES {
        assert_eq!(m & 1, 1);
    }
}

#[test]
fn chord_adds_shifts_and_releases_them() {
    let mut c = chord(CHORD);
    c.set(0, chord::SHIFT, 4.0);
    c.set(0, chord::SHIFT + 1, 7.0);
    c.set(0, chord::VEL + 1, 50.0);
    let a = feed(&mut c, on(60, 0.8));
    assert_eq!(ons(&a), vec![60, 64, 67]);
    assert!((a[2].vel - 0.4).abs() < 1e-4);
    let b = feed(&mut c, offe(60));
    let mut o = offs(&b);
    o.sort();
    assert_eq!(o, vec![60, 64, 67]);
    assert_eq!(c.sounding(), 0);
}

fn chord(kind: u8) -> MidiFxChain {
    chain(kind)
}

#[test]
fn pitch_change_while_held_releases_the_played_note() {
    let mut c = chain(PITCH);
    c.set(0, pitch::TRANSPOSE, 12.0);
    assert_eq!(ons(&feed(&mut c, on(60, 1.0))), vec![72]);
    c.set(0, pitch::TRANSPOSE, -5.0);
    assert_eq!(offs(&feed(&mut c, offe(60))), vec![72]);
}

#[test]
fn pitch_range_modes() {
    let mut c = chain(PITCH);
    c.set(0, pitch::LOWEST, 48.0);
    c.set(0, pitch::RANGE, 24.0);
    assert!(feed(&mut c, on(30, 1.0)).is_empty());
    assert!(feed(&mut c, offe(30)).is_empty());
    c.set(0, pitch::MODE, 1.0);
    assert_eq!(ons(&feed(&mut c, on(30, 1.0))), vec![54]);
    c.set(0, pitch::MODE, 2.0);
    assert_eq!(ons(&feed(&mut c, on(100, 1.0))), vec![100]);
}

#[test]
fn scale_device_maps_into_the_scale() {
    let mut c = chain(SCALE);
    c.set(0, scale::TYPE, 1.0);
    c.set(0, scale::ROOT, 9.0);
    assert_eq!(ons(&feed(&mut c, on(61, 1.0))), vec![60]);
    c.set(0, scale::TRANSPOSE, 2.0);
    assert_eq!(ons(&feed(&mut c, on(62, 1.0))), vec![64]);
    assert_eq!(offs(&feed(&mut c, offe(61))), vec![60]);
}

#[test]
fn random_chance_extremes() {
    let mut c = chain(RANDOM);
    c.set(0, rnd::CHANCE, 0.0);
    for _ in 0..20 {
        assert_eq!(ons(&feed(&mut c, on(60, 1.0))), vec![60]);
        feed(&mut c, offe(60));
    }
    c.set(0, rnd::CHANCE, 100.0);
    c.set(0, rnd::INTERVAL, 12.0);
    for _ in 0..20 {
        assert_eq!(ons(&feed(&mut c, on(60, 1.0))), vec![72]);
        assert_eq!(offs(&feed(&mut c, offe(60))), vec![72]);
    }
    c.set(0, rnd::MODE, 1.0);
    c.set(0, rnd::CHOICES, 2.0);
    c.set(0, rnd::INTERVAL, 1.0);
    let mut got = Vec::new();
    for _ in 0..4 {
        got.extend(ons(&feed(&mut c, on(60, 1.0))));
        feed(&mut c, offe(60));
    }
    assert_eq!(got, vec![61, 62, 61, 62]);
}

#[test]
fn velocity_fixed_and_gate() {
    let mut c = chain(VELOCITY);
    c.set(0, vel::MODE, 2.0);
    c.set(0, vel::OUT_HI, 100.0);
    let a = feed(&mut c, on(60, 0.2));
    assert!((a[0].vel - 100.0 / 127.0).abs() < 1e-4);
    feed(&mut c, offe(60));
    c.set(0, vel::MODE, 1.0);
    c.set(0, vel::LOWEST, 64.0);
    c.set(0, vel::RANGE, 63.0);
    assert!(feed(&mut c, on(60, 0.2)).is_empty());
    assert!(feed(&mut c, offe(60)).is_empty());
    assert_eq!(ons(&feed(&mut c, on(60, 0.9))), vec![60]);
}

#[test]
fn velocity_maps_range_linearly() {
    let mut c = chain(VELOCITY);
    c.set(0, vel::OUT_LOW, 40.0);
    c.set(0, vel::OUT_HI, 80.0);
    let a = feed(&mut c, on(60, 0.0001));
    assert!((a[0].vel * 127.0 - 40.0).abs() < 0.1);
    feed(&mut c, offe(60));
    let a = feed(&mut c, on(60, 1.0));
    assert!((a[0].vel * 127.0 - 80.0).abs() < 0.1);
}

#[test]
fn note_length_on_trigger() {
    let mut c = chain(NOTE_LENGTH);
    c.set(0, nl::TIME, 10.0);
    let mut all = feed(&mut c, on(60, 1.0));
    assert_eq!(ons(&all), vec![60]);
    assert!(feed(&mut c, offe(60)).is_empty());
    let t = ticks(&mut c, 470);
    assert!(t.is_empty());
    let t = ticks(&mut c, 20);
    assert_eq!(offs(&t), vec![60]);
    all.extend(t);
    assert!(balanced(&all));
}

#[test]
fn note_length_off_trigger() {
    let mut c = chain(NOTE_LENGTH);
    c.set(0, nl::TRIGGER, 1.0);
    c.set(0, nl::TIME, 5.0);
    assert!(feed(&mut c, on(62, 0.7)).is_empty());
    ticks(&mut c, 100);
    let a = feed(&mut c, offe(62));
    assert_eq!(ons(&a), vec![62]);
    assert!((a[0].vel - 0.7).abs() < 1e-4);
    let t = ticks(&mut c, 300);
    assert_eq!(offs(&t), vec![62]);
}

#[test]
fn arp_up_free_running() {
    let mut c = chain(ARP);
    c.set(0, arp::SYNC, 0.0);
    c.set(0, arp::TIME, 10.0);
    let mut all = Vec::new();
    for n in [67, 60, 64] {
        all.extend(feed(&mut c, on(n, 1.0)));
    }
    assert!(all.is_empty());
    all.extend(ticks(&mut c, 480 * 4 - 10));
    assert_eq!(ons(&all), vec![60, 64, 67, 60]);
    for n in [67, 60, 64] {
        all.extend(feed(&mut c, offe(n)));
    }
    all.extend(ticks(&mut c, 1000));
    assert_eq!(ons(&all).len(), 4);
    assert!(balanced(&all));
    assert_eq!(c.sounding(), 0);
}

#[test]
fn arp_styles() {
    let run = |style: f32, n_steps: usize| -> Vec<u8> {
        let mut c = chain(ARP);
        c.set(0, arp::SYNC, 0.0);
        c.set(0, arp::TIME, 10.0);
        c.set(0, arp::STYLE, style);
        let mut all = Vec::new();
        for n in [60, 64, 67, 71] {
            all.extend(feed(&mut c, on(n, 1.0)));
        }
        all.extend(ticks(&mut c, 480 * n_steps - 10));
        ons(&all)
    };
    assert_eq!(run(1.0, 4), vec![71, 67, 64, 60]);
    assert_eq!(run(2.0, 6), vec![60, 64, 67, 71, 67, 64]);
    assert_eq!(run(4.0, 4), vec![60, 71, 64, 67]);
    assert_eq!(run(6.0, 6), vec![60, 71, 64, 71, 67, 71]);
    assert_eq!(run(7.0, 6), vec![60, 64, 60, 67, 60, 71]);
    assert_eq!(run(10.0, 1), vec![60, 64, 67, 71]);
}

#[test]
fn arp_transpose_steps_and_repeats() {
    let mut c = chain(ARP);
    c.set(0, arp::SYNC, 0.0);
    c.set(0, arp::TIME, 10.0);
    c.set(0, arp::STEPS, 1.0);
    c.set(0, arp::DISTANCE, 12.0);
    c.set(0, arp::REPEATS, 1.0);
    let mut all = feed(&mut c, on(60, 1.0));
    all.extend(feed(&mut c, on(64, 1.0)));
    all.extend(ticks(&mut c, 480 * 8));
    assert_eq!(ons(&all), vec![60, 64, 72, 76]);
    assert!(balanced(&all));
}

#[test]
fn arp_hold_latches_and_new_chord_replaces() {
    let mut c = chain(ARP);
    c.set(0, arp::SYNC, 0.0);
    c.set(0, arp::TIME, 10.0);
    c.set(0, arp::HOLD, 1.0);
    let mut all = feed(&mut c, on(60, 1.0));
    all.extend(feed(&mut c, offe(60)));
    all.extend(ticks(&mut c, 480 * 3 - 10));
    assert_eq!(ons(&all), vec![60, 60, 60]);
    all.extend(feed(&mut c, on(50, 1.0)));
    all.extend(feed(&mut c, offe(50)));
    let t = ticks(&mut c, 480 * 2);
    assert!(ons(&t).iter().all(|&n| n == 50));
    all.extend(t);
    c.set(0, arp::HOLD, 0.0);
    all.extend(ticks(&mut c, 2000));
    assert!(balanced(&all));
}

#[test]
fn arp_synced_follows_the_song_grid() {
    let mut c = chain(ARP);
    let mut all = feed(&mut c, on(60, 1.0));
    all.extend(feed(&mut c, on(62, 1.0)));
    let mut b = Buf::new();
    let spb = 24_000usize;
    let mut times = Vec::new();
    for i in 0..spb {
        b.clear();
        let cx = Ctx { sr: SR, bpm: 120.0, playing: true, beat: i as f64 / spb as f64 };
        c.tick(cx, &mut b);
        for e in b.as_slice() {
            if e.on {
                times.push(i);
            }
        }
    }
    assert_eq!(times.len(), 4);
    assert_eq!(times[1], spb / 4);
    assert_eq!(times[2], spb / 2);
}

#[test]
fn removing_or_bypassing_releases_everything() {
    let mut c = MidiFxChain::new();
    c.add(CHORD, None);
    c.add(ARP, None);
    c.set(0, chord::SHIFT, 7.0);
    c.set(1, arp::SYNC, 0.0);
    c.set(1, arp::TIME, 10.0);
    let mut all = feed(&mut c, on(60, 1.0));
    all.extend(ticks(&mut c, 100));
    assert!(c.sounding() > 0);
    assert!(c.remove(1));
    all.extend(ticks(&mut c, 1));
    assert_eq!(c.sounding(), 0);
    all.extend(feed(&mut c, offe(60)));
    assert!(balanced(&all));

    let mut all = feed(&mut c, on(62, 1.0));
    assert!(c.set_on(0, false));
    all.extend(ticks(&mut c, 1));
    all.extend(feed(&mut c, offe(62)));
    assert!(balanced(&all));
    assert!(c.set_on(0, true));
    let mut all = feed(&mut c, on(62, 1.0));
    assert!(c.move_dev(0, 0));
    c.add(PITCH, Some(0));
    all.extend(ticks(&mut c, 1));
    all.extend(feed(&mut c, offe(62)));
    assert!(balanced(&all));
    assert_eq!(c.sounding(), 0);
}

#[test]
fn chain_order_matters() {
    let mut c = MidiFxChain::new();
    c.add(PITCH, None);
    c.add(SCALE, None);
    c.set(0, pitch::TRANSPOSE, 1.0);
    assert_eq!(ons(&feed(&mut c, on(64, 1.0))), vec![65]);
    feed(&mut c, offe(64));
    assert!(c.move_dev(1, 0));
    ticks(&mut c, 1);
    assert_eq!(ons(&feed(&mut c, on(61, 1.0))), vec![61]);
}

#[test]
fn chain_limit() {
    let mut c = MidiFxChain::new();
    for _ in 0..MAX_DEVICES {
        assert!(c.add(VELOCITY, None).is_some());
    }
    assert!(c.add(VELOCITY, None).is_none());
    assert_eq!(c.len(), MAX_DEVICES);
    assert!(MidiFxChain::new().add(0, None).is_none());
}

#[test]
fn many_overlapping_inputs_stay_balanced() {
    let mut c = MidiFxChain::new();
    c.add(RANDOM, None);
    c.add(CHORD, None);
    c.add(SCALE, None);
    c.add(NOTE_LENGTH, None);
    c.set(0, rnd::CHANCE, 60.0);
    c.set(0, rnd::CHOICES, 5.0);
    c.set(0, rnd::SIGN, 2.0);
    c.set(1, chord::SHIFT, 3.0);
    c.set(1, chord::SHIFT + 1, -5.0);
    c.set(3, nl::TIME, 3.0);
    let mut all = Vec::new();
    let mut s = 1u32;
    for i in 0..2000 {
        s = s.wrapping_mul(1_103_515_245).wrapping_add(12345);
        let n = 40 + (s >> 16) as u8 % 40;
        all.extend(feed(&mut c, if i % 3 == 0 { offe(n) } else { on(n, 0.8) }));
        all.extend(ticks(&mut c, 7));
    }
    for n in 0..128 {
        all.extend(feed(&mut c, offe(n)));
    }
    all.extend(ticks(&mut c, 2000));
    c.flush();
    all.extend(ticks(&mut c, 1));
    assert!(balanced(&all));
}

#[test]
fn doc_roundtrip_and_assign_keeps_notes_on_field_change() {
    let mut c = MidiFxChain::new();
    c.add(ARP, None);
    c.add(SCALE, None);
    c.set(0, arp::STYLE, 3.0);
    c.set(1, scale::ROOT, 5.0);
    c.set_on(1, false);
    let doc = c.to_doc();
    let mut d = MidiFxChain::new();
    d.assign(&doc);
    assert_eq!(d.to_doc(), doc);
    let mut e = MidiFxChain::new();
    e.add(PITCH, None);
    feed(&mut e, on(60, 1.0));
    let mut doc2 = e.to_doc();
    doc2[0].p[pitch::TRANSPOSE] = 5.0;
    e.assign(&doc2);
    assert_eq!(e.sounding(), 1);
    e.assign(&[]);
    assert_eq!(e.len(), 0);
    assert_eq!(offs(&ticks(&mut e, 1)), vec![60]);
}

// ---- session ----

fn session() -> Session {
    let mut s = Session::new(SR);
    s.select_track(0);
    s
}

fn render_events(s: &mut Session, n: usize) -> Vec<NoteEvent> {
    let mut v = Vec::new();
    for _ in 0..n {
        s.render(120.0);
        v.extend_from_slice(s.events());
    }
    v
}

#[test]
fn live_input_passes_the_chain() {
    let mut s = session();
    assert_eq!(s.midifx_add(0, CHORD, None), Some(0));
    assert!(s.midifx_set(0, 0, chord::SHIFT, 12.0));
    assert_eq!(s.input_note(60, 1.0), 1);
    let a = render_events(&mut s, 1);
    assert_eq!(ons(&a), vec![60, 72]);
    s.input_note(60, 0.0);
    let b = render_events(&mut s, 1);
    let mut o = offs(&b);
    o.sort();
    assert_eq!(o, vec![60, 72]);
}

#[test]
fn clip_notes_pass_the_chain_sample_accurately() {
    let mut s = session();
    s.midifx_add(0, PITCH, None);
    s.midifx_set(0, 0, pitch::TRANSPOSE, 7.0);
    let c = s.new_midi_clip(PPQN * 4.0, false) as usize;
    s.midi_clip_mut(c).unwrap().notes.push(Note { start: PPQN, len: PPQN, pitch: 60, vel: 0.9, mute: false, chance: 1.0, rel: 0.5, id: 0, dev: 0.0 });
    assert!(s.add_placement(0, ClipRef::Midi(c as u32), 0.0, PPQN * 4.0, 0.0, false) >= 0);
    s.play();
    let mut at = None;
    let mut all = Vec::new();
    for i in 0..60_000 {
        s.render(120.0);
        for e in s.events() {
            if e.on && at.is_none() {
                at = Some((i, e.note));
            }
        }
        all.extend_from_slice(s.events());
    }
    assert_eq!(at, Some((24_000, 67)));
    assert!(balanced(&all));
}

#[test]
fn stop_releases_held_arp_notes() {
    let mut s = session();
    s.midifx_add(0, ARP, None);
    s.midifx_set(0, 0, arp::HOLD, 1.0);
    s.play();
    s.input_note(60, 1.0);
    s.input_note(60, 0.0);
    let mut all = render_events(&mut s, 5000);
    assert!(!ons(&all).is_empty());
    s.stop();
    all.extend(render_events(&mut s, 2));
    assert!(balanced(&all));
    assert!(!s.midifx_busy());
}

#[test]
fn panic_releases_and_instrument_change_forgets() {
    let mut s = session();
    s.midifx_add(0, NOTE_LENGTH, None);
    s.midifx_set(0, 0, nl::TIME, 5000.0);
    s.input_note(64, 1.0);
    let mut all = render_events(&mut s, 1);
    s.midifx_panic(None);
    all.extend(render_events(&mut s, 1));
    assert!(balanced(&all));

    let t = s.add_midi_track(InstKind::Sampler) as usize;
    assert_eq!(s.midifx_add(t, CHORD, None), Some(0));
    assert_eq!(s.set_instrument(t, InstKind::DrumKit), 1);
    assert_eq!(s.tracks[t].mfx.sounding(), 0);
    assert_eq!(s.midifx_count(t), 1);
    assert!(s.remove_track(t));
    assert_eq!(s.tracks[t].mfx.len(), 0);
}

#[test]
fn audio_tracks_take_no_midi_effects() {
    let mut s = session();
    let t = s.add_track(TrackKind::Audio) as usize;
    assert_eq!(s.midifx_add(t, ARP, None), None);
    assert_eq!(s.midifx_count(t), 0);
}

#[test]
fn edits_are_undoable() {
    let mut s = session();
    s.midifx_add(0, VELOCITY, None);
    s.midifx_add(0, ARP, None);
    s.midifx_set(0, 1, arp::GATE, 80.0);
    s.midifx_set(0, 1, arp::GATE, 90.0);
    s.midifx_move(0, 1, 0);
    assert_eq!(s.midifx_kind(0, 0), ARP);
    s.undo();
    assert_eq!(s.midifx_kind(0, 0), VELOCITY);
    assert_eq!(s.midifx_get(0, 1, arp::GATE), Some(90.0));
    s.undo();
    assert_eq!(s.midifx_get(0, 1, arp::GATE), Some(50.0));
    s.undo();
    assert_eq!(s.midifx_count(0), 1);
    s.redo();
    s.redo();
    assert_eq!(s.midifx_get(0, 1, arp::GATE), Some(90.0));
    s.midifx_set_on(0, 0, false);
    s.midifx_remove(0, 0);
    s.undo();
    assert_eq!(s.midifx_is_on(0, 0), Some(false));
    s.undo();
    assert_eq!(s.midifx_is_on(0, 0), Some(true));
}

#[test]
fn saved_and_loaded() {
    let mut s = session();
    let t = s.add_midi_track(InstKind::DrumKit) as usize;
    s.midifx_add(0, SCALE, None);
    s.midifx_set(0, 0, scale::TYPE, 11.0);
    s.midifx_add(t, RANDOM, None);
    s.midifx_add(t, NOTE_LENGTH, None);
    s.midifx_set(t, 1, nl::GATE, 333.0);
    s.midifx_set_on(t, 0, false);
    let doc = s.save();
    let mut r = Session::new(SR);
    assert!(r.load(&doc));
    assert_eq!(r.midifx_count(0), 1);
    assert_eq!(r.midifx_get(0, 0, scale::TYPE), Some(11.0));
    assert_eq!(r.midifx_count(t), 2);
    assert_eq!(r.midifx_kind(t, 0), RANDOM);
    assert_eq!(r.midifx_is_on(t, 0), Some(false));
    assert_eq!(r.midifx_get(t, 1, nl::GATE), Some(333.0));

    let cut = doc.windows(4).position(|w| w == SECTION_TAG).unwrap();
    let mut r2 = Session::new(SR);
    r2.midifx_add(0, ARP, None);
    assert!(r2.load(&doc[..cut]));
    assert_eq!(r2.midifx_count(0), 0);
}

#[test]
fn list_and_copy() {
    let mut s = session();
    let t = s.add_midi_track(InstKind::Sampler) as usize;
    s.midifx_add(0, CHORD, None);
    s.midifx_set(0, 0, chord::SHIFT + 2, -12.0);
    assert_eq!(s.midifx_copy(0, 0, t, None), Some(0));
    assert_eq!(s.midifx_get(t, 0, chord::SHIFT + 2), Some(-12.0));
    let mut out = [0.0f32; 24];
    assert_eq!(s.midifx_list(t, &mut out), 1);
    assert_eq!(out[0], CHORD as f32);
    assert_eq!(out[1], 1.0);
    assert!(s.midifx_clear(t));
    assert_eq!(s.midifx_count(t), 0);
}

#[test]
fn clip_and_midi_types_untouched_without_devices() {
    let mut s = session();
    let c = s.new_midi_clip(PPQN, false) as usize;
    s.midi_clip_mut(c).unwrap().notes.push(Note { start: 0.0, len: PPQN / 2.0, pitch: 48, vel: 1.0, mute: false, chance: 1.0, rel: 0.5, id: 0, dev: 0.0 });
    s.add_placement(0, ClipRef::Midi(c as u32), 0.0, PPQN, 0.0, false);
    s.play();
    let all = render_events(&mut s, 30_000);
    assert_eq!(ons(&all), vec![48]);
    assert!(balanced(&all));
    assert!(s.tracks[0].mfx.bypassed());
}
