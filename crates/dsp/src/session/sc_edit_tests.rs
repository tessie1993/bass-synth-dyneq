use super::*;

#[test]
fn heal_joins_a_split() {
    let mut s = Session::new(48_000.0);
    let t = s.add_track(TrackKind::Midi) as usize;
    let c = s.new_midi_clip(4.0 * PPQN, false);
    s.add_placement(t, ClipRef::Midi(c as u32), 0.0, 4.0 * PPQN, 0.0, false);
    s.split_track_at(t, 2.0 * PPQN);
    assert_eq!(s.tracks[t].placements.len(), 2);
    assert_eq!(s.heal(t, 2.0 * PPQN, f64::NAN), 1);
    assert_eq!(s.tracks[t].placements.len(), 1);
    assert_eq!(s.tracks[t].placements[0].length, 4.0 * PPQN);
}

#[test]
fn take_lanes_promote_and_save() {
    let mut s = Session::new(48_000.0);
    let t = s.add_track(TrackKind::Midi) as usize;
    let c = s.new_midi_clip(4.0 * PPQN, false);
    s.add_placement(t, ClipRef::Midi(c as u32), 0.0, 4.0 * PPQN, 0.0, false);
    assert_eq!(s.take_lane_new(t, false), 0);
    assert!(s.tracks[t].placements.is_empty());
    assert_eq!(s.take_promote(t, 0, PPQN, 2.0 * PPQN), 1);
    assert_eq!(s.tracks[t].placements[0].start, PPQN);
    let doc = s.save();
    let mut d = Session::new(48_000.0);
    assert!(d.load(&doc));
    assert_eq!(d.take_lane_count(t), 1);
    assert_eq!(d.takes.tracks[t].picks.len(), 1);
}

#[test]
fn auto_mode_round_trips() {
    let mut s = Session::new(48_000.0);
    let t = s.add_track(TrackKind::Midi) as usize;
    assert!(s.set_auto_mode(t, automation::AM_LATCH));
    let doc = s.save();
    let mut d = Session::new(48_000.0);
    assert!(d.load(&doc));
    assert_eq!(d.auto_mode(t), automation::AM_LATCH);
}
