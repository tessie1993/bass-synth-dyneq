//! The clip player and the arpeggiator proven through the engine: every note they generate is read back
//! from the engine's note log with its time, pitch, velocity and length.

use crate::arp::{self, PatAuto, PatNote};
use crate::clip::{self, ClipNote};
use crate::seqbank::{SeqBanks, SlotNote, KIND_CLIP};
use crate::seqlog::{SRC_ARP, SRC_CLIP};
use crate::BassSynthEngine;

const SR: f32 = 48_000.0;
/// A 1/32 note at 120 BPM.
const TICK: u32 = 3000;
/// A 1/16 note at 120 BPM.
const STEP: u32 = 6000;

fn eng() -> BassSynthEngine {
    let mut e = BassSynthEngine::new(SR);
    e.set_param(1, 120.0);
    for k in 0..60 {
        e.set_param(1940 + k, 0.0);
    }
    e.set_param(1936, 0.0);
    e
}

fn run(e: &mut BassSynthEngine, samples: u32) -> f32 {
    let mut l = [0.0_f32; 128];
    let mut r = [0.0_f32; 128];
    let mut left = samples as usize;
    let mut peak = 0.0_f32;
    while left > 0 {
        let n = left.min(128);
        e.process_block(&mut l[..n], &mut r[..n]);
        for &x in &l[..n] {
            peak = peak.max(x.abs());
        }
        left -= n;
    }
    peak
}

/// Forget the notes logged so far; returns the time of the next sample.
fn mark(e: &mut BassSynthEngine) -> u32 {
    e.seq_log.clear();
    e.seq_log.clock.wrapping_add(1)
}

fn ons(e: &BassSynthEngine, t0: u32, src: u8) -> Vec<(u32, u8)> {
    e.seq_log
        .events()
        .filter(|ev| ev.src == src && ev.vel > 0.0)
        .map(|ev| (ev.at.wrapping_sub(t0), ev.note))
        .collect()
}

fn offs(e: &BassSynthEngine, t0: u32, src: u8) -> Vec<(u32, u8)> {
    e.seq_log
        .events()
        .filter(|ev| ev.src == src && ev.vel == 0.0)
        .map(|ev| (ev.at.wrapping_sub(t0), ev.note))
        .collect()
}

fn pitches(e: &BassSynthEngine, src: u8) -> Vec<u8> {
    ons(e, 0, src).iter().map(|o| o.1).collect()
}

fn vels(e: &BassSynthEngine, src: u8) -> Vec<f32> {
    e.seq_log
        .events()
        .filter(|ev| ev.src == src && ev.vel > 0.0)
        .map(|ev| ev.vel)
        .collect()
}

/// Notes as (start tick, length in ticks, pitch), all at full velocity.
fn set_clip(e: &mut BassSynthEngine, len16: u32, notes: &[(u8, u8, u8)]) {
    for k in 0..60 {
        e.set_param(1940 + k, 0.0);
    }
    for (i, &(start, len, pitch)) in notes.iter().enumerate() {
        e.set_param(1940 + i as u32, ClipNote::new(start, len, pitch, 1.0).pack());
    }
    e.set_param(1930, len16 as f32);
}

/// Four 1/32 notes, 60..=63, one on each 16th of a one-beat clip.
fn four(e: &mut BassSynthEngine) {
    set_clip(e, 4, &[(0, 1, 60), (2, 1, 61), (4, 1, 62), (6, 1, 63)]);
}

fn play(e: &mut BassSynthEngine) -> u32 {
    let t0 = mark(e);
    e.set_param(8, 1.0);
    t0
}

fn every(step: u32, notes: &[u8]) -> Vec<(u32, u8)> {
    notes.iter().enumerate().map(|(i, &n)| (i as u32 * step, n)).collect()
}

// ---- clip ----

#[test]
fn a_bounce_plays_the_pattern_from_its_start_for_its_bars_then_captures_the_release() {
    let mut e = eng();
    four(&mut e);
    e.set_param(8, 1.0);
    run(&mut e, 1000);
    let mut cap = crate::capture::Capture::new(128);
    let t0 = mark(&mut e);
    let bar = 16 * STEP as usize;
    assert_eq!(e.start_bounce(&mut cap, 2.0, 0.5), (2 * bar + bar / 2) as u64);
    let (mut l, mut r) = ([0.0_f32; 128], [0.0_f32; 128]);
    let mut take = Vec::new();
    let mut playing_at = Vec::new();
    while cap.is_active() {
        e.process_captured(&mut cap, &mut l, &mut r);
        playing_at.push(e.get_param(8));
        if cap.take() > 0 {
            take.extend_from_slice(cap.left());
        }
    }
    assert_eq!(take.len(), 2 * bar + bar / 2);
    assert_eq!(ons(&e, t0, SRC_CLIP), every(STEP, &[60, 61, 62, 63].repeat(8)));
    assert!(offs(&e, t0, SRC_CLIP).iter().all(|o| o.0 <= (2 * bar) as u32));
    assert_eq!(playing_at[2 * bar / 128 - 1], 1.0);
    assert_eq!(playing_at[2 * bar / 128], 0.0);
    let peak = |s: &[f32]| s.iter().fold(0.0_f32, |m, v| m.max(v.abs()));
    assert!(peak(&take[..2 * bar]) > 0.01);
    assert!(peak(&take[take.len() - 4800..]) < 0.1 * peak(&take[..2 * bar]));
}

#[test]
fn clip_notes_come_out_with_their_time_pitch_velocity_and_length() {
    let mut e = eng();
    set_clip(&mut e, 4, &[(0, 2, 36), (4, 4, 43)]);
    e.set_param(1941, ClipNote::new(4, 4, 43, 0.5).pack());
    let t0 = play(&mut e);
    run(&mut e, TICK * 17);
    assert_eq!(
        ons(&e, t0, SRC_CLIP),
        [
            (0, 36),
            (TICK * 4, 43),
            (TICK * 8, 36),
            (TICK * 12, 43),
            (TICK * 16, 36)
        ]
    );
    assert_eq!(
        offs(&e, t0, SRC_CLIP),
        [(TICK * 2, 36), (TICK * 8, 43), (TICK * 10, 36), (TICK * 16, 43)]
    );
    assert_eq!(vels(&e, SRC_CLIP), [1.0, 0.5, 1.0, 0.5, 1.0]);
    assert_eq!(e.get_param(8), 1.0);
    e.set_param(8, 0.0);
    let t1 = mark(&mut e);
    run(&mut e, TICK * 8);
    assert!(ons(&e, t1, SRC_CLIP).is_empty(), "stopped clip plays nothing");
}

#[test]
fn clip_modes_normal_reverse_pendulum_one_shot_and_static() {
    let mut e = eng();
    four(&mut e);
    let t0 = play(&mut e);
    run(&mut e, TICK * 10);
    assert_eq!(ons(&e, t0, SRC_CLIP), every(TICK * 2, &[60, 61, 62, 63, 60]));

    let mut e = eng();
    four(&mut e);
    e.set_param(1933, clip::MODE_REVERSE as f32);
    let t0 = play(&mut e);
    run(&mut e, TICK * 10);
    assert_eq!(
        ons(&e, t0, SRC_CLIP),
        [
            (TICK, 63),
            (TICK * 3, 62),
            (TICK * 5, 61),
            (TICK * 7, 60),
            (TICK * 9, 63)
        ]
    );

    let mut e = eng();
    four(&mut e);
    e.set_param(1933, clip::MODE_PENDULUM as f32);
    let t0 = play(&mut e);
    run(&mut e, TICK * 17);
    assert_eq!(
        ons(&e, t0, SRC_CLIP),
        every(TICK * 2, &[60, 61, 62, 63, 63, 62, 61, 60, 61])
    );

    let mut e = eng();
    four(&mut e);
    e.set_param(1933, clip::MODE_ONE_SHOT as f32);
    let t0 = play(&mut e);
    run(&mut e, TICK * 20);
    assert_eq!(ons(&e, t0, SRC_CLIP), every(TICK * 2, &[60, 61, 62, 63]));
    assert_eq!(e.get_param(8), 0.0, "a one-shot clip stops the transport");

    let mut e = eng();
    set_clip(&mut e, 4, &[(0, 1, 60), (0, 1, 64), (2, 1, 61)]);
    e.set_param(1933, clip::MODE_STATIC as f32);
    let t0 = play(&mut e);
    run(&mut e, TICK * 12);
    assert_eq!(
        ons(&e, t0, SRC_CLIP),
        [(0, 60), (0, 64)],
        "static holds the first events"
    );
    assert!(offs(&e, t0, SRC_CLIP).is_empty());
    e.set_param(1933, clip::MODE_NORMAL as f32);
    run(&mut e, 4);
    assert_eq!(offs(&e, t0, SRC_CLIP).len(), 2, "leaving static lets the held notes go");
}

/// Slice index (0..4) of each slice the clip played: an eight-16th clip in 1/8 slices, one note per slice.
fn random_slices(mode: u8, slices: u32) -> Vec<u8> {
    let mut e = eng();
    e.set_param(1, 240.0);
    set_clip(&mut e, 8, &[(0, 1, 60), (4, 1, 61), (8, 1, 62), (12, 1, 63)]);
    e.set_param(1933, mode as f32);
    e.set_param(1934, 1.0);
    let t0 = play(&mut e);
    run(&mut e, 6000 * slices - 10);
    let got = ons(&e, t0, SRC_CLIP);
    for (i, &(at, _)) in got.iter().enumerate() {
        assert_eq!(at, i as u32 * 6000, "one note at the start of every slice");
    }
    got.iter().map(|o| o.1 - 60).collect()
}

#[test]
fn clip_random_modes_jump_by_time_slices() {
    let cyclic = |s: &[u8]| s.iter().enumerate().all(|(i, &x)| x as usize == i % 4);
    let r = random_slices(clip::MODE_RANDOM, 48);
    assert_eq!(r.len(), 48);
    assert!(!cyclic(&r) && (0..4).all(|k| r.contains(&k)), "{r:?}");

    let r = random_slices(clip::MODE_RAND_NODUP, 48);
    assert!(r.windows(2).all(|w| w[0] != w[1]), "{r:?}");
    assert!(!cyclic(&r));

    let r = random_slices(clip::MODE_RAND_START, 48);
    assert_eq!(r[..4], [0, 1, 2, 3], "the first pass starts at the start");
    assert!(r.windows(2).all(|w| w[1] == w[0] + 1 || w[0] == 3), "{r:?}");
    assert!(!cyclic(&r));

    let r = random_slices(clip::MODE_RAND_END, 48);
    assert_eq!(r[0], 0);
    assert!(r.windows(2).all(|w| w[1] == w[0] + 1 || w[1] == 0), "{r:?}");
    assert!(!cyclic(&r), "some passes end early: {r:?}");
}

#[test]
fn clip_time_sets_the_slice_length() {
    let mut e = eng();
    four(&mut e);
    e.set_param(1933, clip::MODE_RANDOM as f32);
    e.set_param(1934, 3.0);
    let t0 = play(&mut e);
    run(&mut e, TICK * 24 - 10);
    assert_eq!(
        ons(&e, t0, SRC_CLIP),
        every(TICK * 2, &[60, 61, 62, 63, 60, 61, 62, 63, 60, 61, 62, 63]),
        "a slice as long as the clip leaves nothing to jump to"
    );
    let mut e = eng();
    four(&mut e);
    e.set_param(1933, clip::MODE_RANDOM as f32);
    e.set_param(1934, 0.0);
    let t0 = play(&mut e);
    run(&mut e, TICK * 96 - 10);
    let got = ons(&e, t0, SRC_CLIP);
    assert_eq!(got.len(), 48, "1/16 slices: every slice holds one note");
    assert!(got.iter().enumerate().any(|(i, o)| (o.1 - 60) as usize != i % 4));
}

#[test]
fn clip_length_loop_offset_rate_and_feel() {
    let mut e = eng();
    four(&mut e);
    e.set_param(1930, 2.0);
    let t0 = play(&mut e);
    run(&mut e, TICK * 9);
    assert_eq!(
        ons(&e, t0, SRC_CLIP),
        every(TICK * 2, &[60, 61, 60, 61, 60]),
        "LENGTH cuts the clip"
    );

    let mut e = eng();
    four(&mut e);
    e.set_param(1925, 1.0);
    e.set_param(1926, 3.0);
    let t0 = play(&mut e);
    run(&mut e, TICK * 11);
    assert_eq!(
        ons(&e, t0, SRC_CLIP),
        every(TICK * 2, &[60, 61, 62, 61, 62, 61]),
        "the loop markers bound the repeat"
    );

    let mut e = eng();
    four(&mut e);
    e.set_param(1927, 2.0);
    let t0 = play(&mut e);
    run(&mut e, TICK * 7);
    assert_eq!(
        ons(&e, t0, SRC_CLIP),
        every(TICK * 2, &[62, 63, 60, 61]),
        "OFFSET starts later in the clip"
    );

    for (rate, feel, tick) in [
        (3.0, 0.0, 1500),
        (1.0, 0.0, 6000),
        (2.0, 1.0, 2000),
        (2.0, 2.0, 4500),
        (4.0, 0.0, 750),
    ] {
        let mut e = eng();
        four(&mut e);
        e.set_param(1935, rate);
        e.set_param(1928, feel);
        let t0 = play(&mut e);
        run(&mut e, tick * 6 + 10);
        assert_eq!(
            ons(&e, t0, SRC_CLIP),
            every(tick * 2, &[60, 61, 62, 63]),
            "rate {rate} feel {feel}"
        );
        assert_eq!(offs(&e, t0, SRC_CLIP)[0], (tick, 60), "note length follows the rate");
    }
}

#[test]
fn clip_transpose_and_kb_span_mono() {
    let mut e = eng();
    four(&mut e);
    e.set_param(1932, -5.0);
    let t0 = play(&mut e);
    run(&mut e, TICK * 3);
    assert_eq!(ons(&e, t0, SRC_CLIP), [(0, 55), (TICK * 2, 56)]);

    let mut e = eng();
    four(&mut e);
    e.set_param(1931, clip::SPAN_MONO as f32);
    e.set_param(1938, 1.0);
    let t0 = mark(&mut e);
    e.note_on(55, 0.5);
    run(&mut e, TICK * 3);
    assert_eq!(
        ons(&e, t0, SRC_CLIP),
        [(0, 67), (TICK * 2, 68)],
        "G3 plays the clip a fifth up"
    );
    assert_eq!(vels(&e, SRC_CLIP), [0.5, 0.5], "VELO TRIG scales by the key velocity");
    e.note_off(55);
    run(&mut e, TICK * 6);
    assert_eq!(ons(&e, t0, SRC_CLIP).len(), 2, "NOTE GATE stops the clip with the key");
    assert_eq!(offs(&e, t0, SRC_CLIP).len(), 2);

    e.set_param(1938, 0.0);
    e.set_param(1939, 0.0);
    let t0 = mark(&mut e);
    e.note_on(48, 0.3);
    run(&mut e, TICK);
    e.note_off(48);
    run(&mut e, TICK * 6);
    assert_eq!(
        ons(&e, t0, SRC_CLIP),
        every(TICK * 2, &[60, 61, 62, 63]),
        "NOTE GATE off keeps playing after the key"
    );
    assert_eq!(vels(&e, SRC_CLIP)[0], 1.0, "VELO TRIG off plays the written velocity");
    e.set_param(8, 0.0);
    let t1 = mark(&mut e);
    run(&mut e, TICK * 6);
    assert!(ons(&e, t1, SRC_CLIP).is_empty(), "stop ends a key-launched clip");
}

#[test]
fn clip_retrig_restarts_on_a_new_key() {
    let mut e = eng();
    four(&mut e);
    e.set_param(1931, clip::SPAN_MONO as f32);
    let t0 = mark(&mut e);
    e.note_on(48, 1.0);
    run(&mut e, TICK * 3);
    e.note_on(50, 1.0);
    run(&mut e, TICK * 4);
    assert_eq!(
        ons(&e, t0, SRC_CLIP),
        every(TICK * 2, &[60, 61, 64, 65]),
        "without RETRIG the clip plays on, transposed by the new key"
    );

    let mut e = eng();
    four(&mut e);
    e.set_param(1931, clip::SPAN_MONO as f32);
    e.set_param(1937, 1.0);
    let t0 = mark(&mut e);
    e.note_on(48, 1.0);
    run(&mut e, TICK * 3);
    e.note_on(50, 1.0);
    run(&mut e, TICK * 3);
    assert_eq!(
        ons(&e, t0, SRC_CLIP),
        [(0, 60), (TICK * 2, 61), (TICK * 3, 62), (TICK * 5, 63)],
        "RETRIG restarts from the first note"
    );
}

#[test]
fn clip_kb_span_poly_plays_one_copy_per_key() {
    let mut e = eng();
    four(&mut e);
    e.set_param(1931, clip::SPAN_POLY as f32);
    let t0 = mark(&mut e);
    e.note_on(48, 1.0);
    run(&mut e, TICK * 2);
    e.note_on(55, 1.0);
    run(&mut e, TICK * 3);
    assert_eq!(
        ons(&e, t0, SRC_CLIP),
        [(0, 60), (TICK * 2, 61), (TICK * 2, 67), (TICK * 4, 62), (TICK * 4, 68)]
    );
    assert_eq!(e.clip.players(), 2);
    e.note_off(48);
    let t1 = mark(&mut e);
    run(&mut e, TICK * 4);
    assert_eq!(
        ons(&e, t1, SRC_CLIP),
        [(TICK, 69), (TICK * 3, 70)],
        "releasing a key stops only its copy"
    );
    assert_eq!(e.clip.players(), 1);
    e.note_off(55);
    run(&mut e, 4);
    assert_eq!(e.clip.players(), 0);
}

#[test]
fn clip_kb_span_offset_starts_later_per_key_without_transposing() {
    let mut e = eng();
    four(&mut e);
    e.set_param(1931, clip::SPAN_OFFSET as f32);
    e.set_param(5000, 2.0);
    let t0 = mark(&mut e);
    e.note_on(49, 1.0);
    run(&mut e, TICK);
    e.note_on(48, 1.0);
    run(&mut e, TICK * 3);
    assert_eq!(
        ons(&e, t0, SRC_CLIP),
        [(0, 62), (TICK, 60), (TICK * 3, 61)],
        "one key above C3 starts an eighth in; C3 starts at the top"
    );
    e.set_param(5000, 1.0);
    let t1 = mark(&mut e);
    e.note_on(51, 1.0);
    run(&mut e, TICK);
    assert_eq!(ons(&e, t1, SRC_CLIP), [(0, 63)], "three keys up at 1/16 per key");
}

#[test]
fn clip_launch_quant_holds_a_relaunch_until_the_grid_line() {
    let mut e = eng();
    set_clip(&mut e, 8, &[(0, 1, 60), (2, 1, 61), (4, 1, 62), (6, 1, 63)]);
    e.set_param(1931, clip::SPAN_MONO as f32);
    e.set_param(1937, 1.0);
    e.set_param(1936, 3.0);
    let t0 = mark(&mut e);
    e.note_on(48, 1.0);
    run(&mut e, 7000);
    e.note_on(50, 1.0);
    run(&mut e, 26_000);
    let got = ons(&e, t0, SRC_CLIP);
    assert_eq!(got[..2], [(0, 60), (TICK * 2, 61)], "the first key starts at once");
    assert_eq!(
        got[2..4],
        [(TICK * 4, 64), (TICK * 6, 65)],
        "the old pass plays on until the grid line"
    );
    let (at, note) = got[4];
    assert_eq!(note, 62);
    assert!((at as i64 - 24_000).abs() <= 2, "relaunch on the beat, got {at}");
    assert_eq!(got[5].1, 63);
}

#[test]
fn switching_clip_slots_while_playing_keeps_the_transport_running() {
    let mut e = eng();
    let mut banks = SeqBanks::default();
    banks.clip.slots[0].notes = vec![SlotNote::new(0, 1, 60, 15, false), SlotNote::new(4, 1, 61, 15, false)];
    banks.clip.slots[1].notes = vec![SlotNote::new(0, 1, 72, 15, false), SlotNote::new(4, 1, 73, 15, false)];
    for s in 0..2 {
        banks.clip.slots[s].set = crate::seqbank::CLIP_SET_DEFAULTS;
        banks.clip.slots[s].set[4] = 4.0;
        banks.clip.slots[s].set[10] = 0.0;
    }
    banks.clip.slots[1].set[6] = 2.0;
    banks.select(KIND_CLIP, 0);
    for (id, v) in banks.slot_pairs(KIND_CLIP) {
        e.set_param(id, v);
    }
    let t0 = play(&mut e);
    run(&mut e, TICK * 6);
    banks.select(KIND_CLIP, 1);
    for (id, v) in banks.slot_pairs(KIND_CLIP) {
        e.set_param(id, v);
    }
    run(&mut e, TICK * 8);
    assert_eq!(
        ons(&e, t0, SRC_CLIP),
        every(TICK * 4, &[60, 61, 74, 75]),
        "the new slot's notes and transpose take over on the running playhead"
    );
    assert_eq!(e.get_param(8), 1.0);
}

#[test]
fn clip_swing_delays_the_off_sixteenths() {
    let mut e = eng();
    four(&mut e);
    e.set_param(1505, 0.5);
    let t0 = play(&mut e);
    run(&mut e, TICK * 9);
    let got = ons(&e, t0, SRC_CLIP);
    let want = [(0, 60), (9000, 61), (12_000, 62), (21_000, 63), (24_000, 60)];
    assert_eq!(got.len(), want.len());
    for (g, w) in got.iter().zip(want) {
        assert!(g.1 == w.1 && (g.0 as i64 - w.0 as i64).abs() <= 2, "{got:?}");
    }
}

#[test]
fn the_note_log_shows_the_clip_notes_and_what_the_arp_makes_of_them() {
    let mut e = eng();
    four(&mut e);
    e.set_param(1500, 1.0);
    let t0 = play(&mut e);
    run(&mut e, STEP * 2 - 10);
    assert_eq!(ons(&e, t0, SRC_CLIP), every(TICK * 2, &[60, 61]));
    assert_eq!(ons(&e, t0, SRC_ARP), every(STEP, &[60, 61]));
    let mut out = [0.0_f32; 64];
    let n = e.seq_log.drain(&mut out);
    assert_eq!(n, 4 + offs(&e, t0, SRC_CLIP).len() + offs(&e, t0, SRC_ARP).len());
    assert_eq!((out[1], out[2], out[3]), (60.0, 1.0, SRC_CLIP as f32));
    assert_eq!(out[0], (STEP * 2 - 10 - 1) as f32, "the first note is the oldest");
    assert_eq!(e.seq_log.drain(&mut out), 0, "each event is read once");
}

// ---- arp ----

const A: u8 = 48;
const B: u8 = 52;
const C: u8 = 55;
const D: u8 = 60;

fn arp_eng(shape: u8) -> BassSynthEngine {
    let mut e = eng();
    e.set_param(1500, 1.0);
    e.set_param(1900, shape as f32);
    e
}

fn hold(e: &mut BassSynthEngine, keys: &[u8]) -> u32 {
    let t0 = mark(e);
    for &k in keys {
        e.note_on(k, 1.0);
    }
    t0
}

/// The first `steps` notes of an arp with `keys` held.
fn arp_notes(e: &mut BassSynthEngine, keys: &[u8], steps: u32) -> Vec<u8> {
    hold(e, keys);
    run(e, STEP * steps - 10);
    pitches(e, SRC_ARP)
}

const SHAPES: [(u8, &[u8]); 13] = [
    (arp::SHAPE_UP, &[A, B, C, D]),
    (arp::SHAPE_DOWN, &[D, C, B, A]),
    (arp::SHAPE_UP_DOWN, &[A, B, C, D, C, B]),
    (arp::SHAPE_DOWN_UP, &[D, C, B, A, B, C]),
    (arp::SHAPE_UP_PLUS_DOWN, &[A, B, C, D, D, C, B, A]),
    (arp::SHAPE_DOWN_PLUS_UP, &[D, C, B, A, A, B, C, D]),
    (arp::SHAPE_THUMB_UP, &[A, B, A, C, A, D]),
    (arp::SHAPE_THUMB_UD, &[A, B, A, C, A, D, A, C]),
    (arp::SHAPE_PINKY_UP, &[A, D, B, D, C, D]),
    (arp::SHAPE_PINKY_UD, &[A, D, B, D, C, D, B, D]),
    (arp::SHAPE_CONVERGE, &[A, D, B, C]),
    (arp::SHAPE_DIVERGE, &[C, B, D, A]),
    (arp::SHAPE_CON_DIVERGE, &[A, D, B, C, B, D]),
];

#[test]
fn arp_shapes_order_the_held_notes() {
    for (shape, want) in SHAPES {
        let mut e = arp_eng(shape);
        let t0 = hold(&mut e, &[C, A, D, B]);
        let n = want.len() as u32;
        run(&mut e, STEP * (n + 2) - 10);
        let twice: Vec<u8> = want.iter().chain(want.iter()).copied().take(n as usize + 2).collect();
        assert_eq!(ons(&e, t0, SRC_ARP), every(STEP, &twice), "shape {shape}");
    }
    let mut e = arp_eng(arp::SHAPE_AS_PLAYED);
    assert_eq!(arp_notes(&mut e, &[C, A, D, B], 6), [C, A, D, B, C, A]);

    let mut e = arp_eng(arp::SHAPE_CHORD);
    let t0 = hold(&mut e, &[C, A, B]);
    run(&mut e, STEP * 2 - 10);
    assert_eq!(
        ons(&e, t0, SRC_ARP),
        [(0, A), (0, B), (0, C), (STEP, A), (STEP, B), (STEP, C)]
    );
}

#[test]
fn arp_random_shapes_follow_their_rules() {
    let idx = |n: u8| [A, B, C, D].iter().position(|&k| k == n).unwrap() as i32;
    let mut e = arp_eng(arp::SHAPE_RANDOM);
    let r = arp_notes(&mut e, &[A, B, C, D], 40);
    assert_eq!(r.len(), 40);
    assert!([A, B, C, D].iter().all(|k| r.contains(k)), "{r:?}");
    assert!(r.windows(2).any(|w| w[0] == w[1]) || r.windows(4).any(|w| w != [A, B, C, D]));

    let mut e = arp_eng(arp::SHAPE_RND_NODUP);
    let r = arp_notes(&mut e, &[A, B, C, D], 40);
    assert!(r.windows(2).all(|w| w[0] != w[1]), "{r:?}");

    let mut e = arp_eng(arp::SHAPE_RND_DRIFT);
    let r = arp_notes(&mut e, &[A, B, C, D], 40);
    assert!(r.windows(2).all(|w| (idx(w[0]) - idx(w[1])).abs() == 1), "{r:?}");

    let mut e = arp_eng(arp::SHAPE_RND_ONCE);
    let r = arp_notes(&mut e, &[A, B, C, D], 12);
    let mut first = r[..4].to_vec();
    assert_eq!(r[4..8], first[..], "the shuffled order repeats");
    assert_eq!(r[8..12], first[..]);
    first.sort_unstable();
    assert_eq!(first, [A, B, C, D]);
}

#[test]
fn arp_range_shapes_walk_the_transposes_like_shapes_walk_notes() {
    for (shape, _) in SHAPES {
        let mut by_range = arp_eng(arp::SHAPE_UP);
        by_range.set_param(1906, 12.0);
        by_range.set_param(1907, 2.0);
        by_range.set_param(1908, shape as f32);
        let got = arp_notes(&mut by_range, &[A], 12);
        let mut by_shape = arp_eng(shape);
        let want = arp_notes(&mut by_shape, &[A, A + 12, A + 24], 12);
        assert_eq!(got, want, "range shape {shape}");
    }
    let mut e = arp_eng(arp::SHAPE_UP);
    e.set_param(1906, -5.0);
    e.set_param(1907, 2.0);
    assert_eq!(
        arp_notes(&mut e, &[A, B], 6),
        [A, B, A - 5, B - 5, A - 10, B - 10],
        "SHIFT can go down"
    );

    let mut e = arp_eng(arp::SHAPE_UP);
    e.set_param(1906, 12.0);
    e.set_param(1907, 2.0);
    e.set_param(1908, arp::SHAPE_CHORD as f32);
    let t0 = hold(&mut e, &[A]);
    run(&mut e, 10);
    assert_eq!(ons(&e, t0, SRC_ARP), [(0, A), (0, A + 12), (0, A + 24)]);

    for shape in [
        arp::SHAPE_RANDOM,
        arp::SHAPE_RND_NODUP,
        arp::SHAPE_RND_DRIFT,
        arp::SHAPE_RND_ONCE,
    ] {
        let mut e = arp_eng(arp::SHAPE_UP);
        e.set_param(1906, 12.0);
        e.set_param(1907, 2.0);
        e.set_param(1908, shape as f32);
        let r = arp_notes(&mut e, &[A], 30);
        assert!(r.iter().all(|n| [A, A + 12, A + 24].contains(n)), "{r:?}");
        assert!(
            [A, A + 12, A + 24].iter().all(|n| r.contains(n)),
            "range shape {shape}: {r:?}"
        );
        if shape == arp::SHAPE_RND_NODUP {
            assert!(r.windows(2).all(|w| w[0] != w[1]));
        }
    }
}

#[test]
fn arp_rate_sync_triplet_dotted_and_hz() {
    let cases: [(&[(u32, f32)], u32); 6] = [
        (&[(1902, 3.0)], 12_000),
        (&[(1902, 5.0)], 3000),
        (&[(1904, 1.0)], 4000),
        (&[(1905, 1.0)], 9000),
        (&[(1902, 2.0), (1904, 1.0)], 16_000),
        (&[(1901, 1.0), (1903, 10.0)], 4800),
    ];
    for (set, step) in cases {
        let mut e = arp_eng(arp::SHAPE_UP);
        for &(id, v) in set {
            e.set_param(id, v);
        }
        let t0 = hold(&mut e, &[A, B]);
        run(&mut e, step * 3 + 10);
        assert_eq!(ons(&e, t0, SRC_ARP), every(step, &[A, B, A, B]), "{set:?}");
    }
}

#[test]
fn a_row_on_arp_rate_hz_moves_the_log_knob() {
    use crate::modulation::{mod_slot_param_id, ModSource};
    let mut e = arp_eng(arp::SHAPE_UP);
    e.set_param(1901, 1.0);
    e.set_param(1903, 0.1);
    e.set_param(10, 1.0);
    e.set_param(mod_slot_param_id(0, 0), ModSource::Macro1 as u8 as f32);
    e.set_param(mod_slot_param_id(0, 1), 1903.0);
    e.set_param(mod_slot_param_id(0, 2), 0.5);
    e.set_param(mod_slot_param_id(0, 3), 0.0);
    let t0 = hold(&mut e, &[A, B]);
    run(&mut e, 48_000 * 4);
    let on = ons(&e, t0, SRC_ARP);
    assert!(on.len() >= 4, "{on:?}");
    let want = SR / (0.1_f32 * 50.0).sqrt();
    for w in on[1..].windows(2) {
        let gap = (w[1].0 - w[0].0) as f32;
        assert!(
            (gap - want).abs() <= 2.0,
            "half the knob is {want} samples a step, got {gap}: {on:?}"
        );
    }
}

#[test]
fn arp_gate_sets_the_note_length() {
    for (gate, len) in [(0.5, 3000), (0.25, 1500), (1.0, 6000), (1.5, 9000)] {
        let mut e = arp_eng(arp::SHAPE_UP);
        e.set_param(1504, gate);
        let t0 = hold(&mut e, &[A, B]);
        run(&mut e, STEP * 2);
        assert_eq!(offs(&e, t0, SRC_ARP)[0], (len, A), "gate {gate}");
    }
}

#[test]
fn arp_latch_keeps_the_chord_until_the_next_one() {
    let mut e = arp_eng(arp::SHAPE_UP);
    e.set_param(1506, 1.0);
    let t0 = hold(&mut e, &[A, B]);
    run(&mut e, STEP);
    e.note_off(A);
    e.note_off(B);
    run(&mut e, STEP * 3);
    assert_eq!(
        ons(&e, t0, SRC_ARP),
        every(STEP, &[A, B, A, B]),
        "latched notes play on"
    );
    let t1 = hold(&mut e, &[C]);
    run(&mut e, STEP * 2 - 10);
    assert_eq!(pitches(&e, SRC_ARP), [C, C], "a new chord replaces the latched one");
    assert_eq!(ons(&e, t1, SRC_ARP)[0].0, 0);
    e.note_off(C);
    e.set_param(1506, 0.0);
    mark(&mut e);
    run(&mut e, STEP * 2);
    assert!(pitches(&e, SRC_ARP).is_empty(), "LATCH off lets go of released notes");
}

#[test]
fn arp_thru_also_plays_the_held_notes() {
    let mut quiet = arp_eng(arp::SHAPE_UP);
    quiet.set_param(1912, 0.0);
    hold(&mut quiet, &[A]);
    assert!(run(&mut quiet, 12_000) < 0.01, "chance 0 without THRU is silent");
    let mut thru = arp_eng(arp::SHAPE_UP);
    thru.set_param(1912, 0.0);
    thru.set_param(1909, 1.0);
    hold(&mut thru, &[A]);
    assert!(run(&mut thru, 12_000) > 0.02, "THRU sounds the key itself");
    assert!(pitches(&thru, SRC_ARP).is_empty());
}

#[test]
fn arp_offset_repeats_and_chance() {
    let mut e = arp_eng(arp::SHAPE_UP);
    e.set_param(1910, 1.0);
    assert_eq!(arp_notes(&mut e, &[A, B, C, D], 5), [B, C, D, A, B]);
    let mut e = arp_eng(arp::SHAPE_UP);
    e.set_param(1910, -1.0);
    assert_eq!(arp_notes(&mut e, &[A, B, C, D], 5), [D, A, B, C, D]);

    let mut e = arp_eng(arp::SHAPE_UP);
    e.set_param(1911, 2.0);
    assert_eq!(
        arp_notes(&mut e, &[A, B, C], 12),
        [A, B, C, A, B, C],
        "REPEATS plays the shape twice"
    );

    let mut e = arp_eng(arp::SHAPE_UP);
    e.set_param(1911, 2.0);
    e.set_param(1912, 0.3);
    let r = arp_notes(&mut e, &[A, B, C, D], 40);
    assert!(r.len() < 8, "CHANCE drops steps: {r:?}");
    let mut full = [A, B, C, D, A, B, C, D].iter();
    assert!(
        r.iter().all(|n| full.any(|f| f == n)),
        "the steps that play keep their order: {r:?}"
    );

    let mut e = arp_eng(arp::SHAPE_UP);
    e.set_param(1911, 2.0);
    e.set_param(1912, 0.3);
    e.set_param(1913, 1.0);
    let t0 = hold(&mut e, &[A, B, C, D]);
    run(&mut e, STEP * 300);
    assert_eq!(
        pitches(&e, SRC_ARP),
        [A, B, C, D, A, B, C, D],
        "pre-chance holds the shape back until a step plays"
    );
    let times: Vec<u32> = ons(&e, t0, SRC_ARP).iter().map(|o| o.0 / STEP).collect();
    assert!(
        times.windows(2).any(|w| w[1] - w[0] > 1),
        "some steps were skipped: {times:?}"
    );
}

#[test]
fn arp_retrigger_first_note_rate_and_launch() {
    let mut e = arp_eng(arp::SHAPE_UP);
    hold(&mut e, &[A, B, C]);
    run(&mut e, STEP);
    for k in [A, B, C] {
        e.note_off(k);
    }
    run(&mut e, STEP);
    assert_eq!(
        arp_notes(&mut e, &[A, B, C], 2),
        [A, B],
        "FIRST restarts the shape on a new chord"
    );

    let mut e = arp_eng(arp::SHAPE_UP);
    e.set_param(1918, 0.0);
    hold(&mut e, &[A, B, C]);
    run(&mut e, STEP);
    for k in [A, B, C] {
        e.note_off(k);
    }
    run(&mut e, STEP);
    assert_eq!(
        arp_notes(&mut e, &[A, B, C], 2),
        [B, C],
        "FIRST off carries on where the shape was"
    );

    let mut e = arp_eng(arp::SHAPE_UP);
    e.set_param(1917, 1.0);
    let t0 = hold(&mut e, &[A, B, C]);
    run(&mut e, STEP * 2);
    e.note_on(D, 1.0);
    run(&mut e, STEP * 2 - 10);
    assert_eq!(
        ons(&e, t0, SRC_ARP),
        every(STEP, &[A, B, A, B]),
        "NOTE restarts on every new key"
    );

    let mut e = arp_eng(arp::SHAPE_UP);
    let t0 = hold(&mut e, &[A, B, C]);
    run(&mut e, STEP * 2);
    e.note_on(D, 1.0);
    run(&mut e, STEP * 2 - 10);
    assert_eq!(
        ons(&e, t0, SRC_ARP),
        every(STEP, &[A, B, C, D]),
        "NOTE off plays through"
    );

    let mut e = arp_eng(arp::SHAPE_UP);
    e.set_param(1915, 1.0);
    e.set_param(1916, 2.0);
    assert_eq!(
        arp_notes(&mut e, &[A, B, C], 9),
        [A, B, C, A, A, B, C, A, A],
        "RATE restarts the shape every quarter note"
    );

    let mut e = arp_eng(arp::SHAPE_UP);
    e.set_param(1923, 0.0);
    let t0 = hold(&mut e, &[A, B, C]);
    run(&mut e, STEP * 2);
    e.set_param(1924, 3.0);
    run(&mut e, STEP * 2 - 10);
    assert_eq!(
        ons(&e, t0, SRC_ARP),
        every(STEP, &[A, B, A, B]),
        "LAUNCH restarts when a slot is launched"
    );

    let mut e = arp_eng(arp::SHAPE_UP);
    e.set_param(1923, 0.0);
    e.set_param(1914, 0.0);
    let t0 = hold(&mut e, &[A, B, C]);
    run(&mut e, STEP * 2);
    e.set_param(1924, 3.0);
    run(&mut e, STEP * 2 - 10);
    assert_eq!(
        ons(&e, t0, SRC_ARP),
        every(STEP, &[A, B, C, A]),
        "LAUNCH off plays through a slot change"
    );
}

#[test]
fn arp_launch_quant_restarts_on_the_clip_clock() {
    let mut e = arp_eng(arp::SHAPE_UP);
    set_clip(&mut e, 16, &[]);
    e.set_param(1923, 3.0);
    let t0 = play(&mut e);
    hold(&mut e, &[A, B, C]);
    run(&mut e, STEP + 100);
    e.set_param(1924, 5.0);
    run(&mut e, 24_000);
    let got = ons(&e, t0, SRC_ARP);
    assert_eq!(
        got[..4],
        every(STEP, &[A, B, C, A])[..],
        "the arp plays on until the grid line"
    );
    // the grid line can fall a sample after the regular step at 24000
    let i = 4 + got[4..].iter().position(|o| o.1 == A).unwrap();
    let at = got[i].0;
    assert!(
        (at as i64 - 24_000).abs() <= 2,
        "the launched slot restarts on the next beat: {got:?}"
    );
    assert!(got[4..i].iter().all(|o| (o.0 as i64 - 24_000).abs() <= 2), "{got:?}");
    assert_eq!(got[i + 1], (at + STEP, B));
}

#[test]
fn arp_velocity_section_decays_towards_the_target() {
    let mut e = arp_eng(arp::SHAPE_UP);
    e.set_param(1919, 1.0);
    e.set_param(1921, 0.5);
    e.set_param(1922, 0.0);
    hold(&mut e, &[A]);
    run(&mut e, STEP * 4 - 10);
    assert_eq!(vels(&e, SRC_ARP), [1.0, 0.5, 0.25, 0.125]);

    let mut e = arp_eng(arp::SHAPE_UP);
    e.set_param(1919, 1.0);
    e.set_param(1921, 0.5);
    e.set_param(1922, 1.0);
    mark(&mut e);
    e.note_on(A, 0.2);
    run(&mut e, STEP * 3 - 10);
    let v = vels(&e, SRC_ARP);
    assert!(
        (v[0] - 0.2).abs() < 1e-6 && (v[1] - 0.6).abs() < 1e-6 && (v[2] - 0.8).abs() < 1e-6,
        "{v:?}"
    );

    let mut e = arp_eng(arp::SHAPE_UP);
    e.set_param(1919, 1.0);
    e.set_param(1920, 1.0);
    e.set_param(1917, 1.0);
    e.set_param(1921, 0.5);
    e.set_param(1922, 0.0);
    hold(&mut e, &[A]);
    run(&mut e, STEP * 2);
    e.note_on(B, 1.0);
    run(&mut e, STEP * 2 - 10);
    assert_eq!(
        vels(&e, SRC_ARP),
        [1.0, 0.5, 1.0, 0.5],
        "RETRIG restarts the decay with the shape"
    );

    let mut e = arp_eng(arp::SHAPE_UP);
    e.set_param(1921, 0.5);
    e.set_param(1922, 0.0);
    hold(&mut e, &[A]);
    run(&mut e, STEP * 3 - 10);
    assert_eq!(
        vels(&e, SRC_ARP),
        [1.0, 1.0, 1.0],
        "the section does nothing while it is off"
    );
}

#[test]
fn arp_swing_delays_every_second_step() {
    let mut e = arp_eng(arp::SHAPE_UP);
    e.set_param(1505, 0.5);
    let t0 = hold(&mut e, &[A, B]);
    run(&mut e, STEP * 4 + 10);
    let got = ons(&e, t0, SRC_ARP);
    let want = [(0, A), (9000, B), (12_000, A), (21_000, B), (24_000, A)];
    assert_eq!(got.len(), want.len(), "{got:?}");
    for (g, w) in got.iter().zip(want) {
        assert!(g.1 == w.1 && (g.0 as i64 - w.0 as i64).abs() <= 2, "{got:?}");
    }
}

#[test]
fn arp_takes_only_notes_inside_its_key_and_velocity_range() {
    let mut e = arp_eng(arp::SHAPE_UP);
    e.set_param(5018, 60.0);
    mark(&mut e);
    e.note_on(A, 1.0);
    assert!(
        run(&mut e, STEP * 2) > 0.02,
        "a key below the range plays straight through"
    );
    assert!(pitches(&e, SRC_ARP).is_empty());
    e.note_on(72, 1.0);
    run(&mut e, STEP * 2 - 10);
    assert_eq!(pitches(&e, SRC_ARP), [72, 72]);
    e.note_off(A);
    e.note_off(72);
    run(&mut e, 10);

    e.set_param(5018, 0.0);
    e.set_param(5020, 64.0);
    mark(&mut e);
    e.note_on(A, 0.3);
    e.note_on(B, 0.9);
    run(&mut e, STEP * 3 - 10);
    assert_eq!(pitches(&e, SRC_ARP), [B, B, B], "soft notes stay out of the arp");
    e.note_off(A);
    e.note_off(B);
    mark(&mut e);
    run(&mut e, STEP * 2);
    assert!(pitches(&e, SRC_ARP).is_empty());
}

// ---- arp pattern ----

/// Events as (start tick, length in ticks, step number, accent).
fn pattern(e: &mut BassSynthEngine, len16: u32, events: &[(u8, u8, i8, bool)]) {
    for k in 0..arp::PAT_NOTES as u32 {
        e.set_param(5100 + k, 0.0);
    }
    for (i, &(start, len, row, accent)) in events.iter().enumerate() {
        e.set_param(5100 + i as u32, PatNote::new(start, len, row, accent).pack());
    }
    e.set_param(5010, len16 as f32);
}

#[test]
fn pattern_shape_plays_step_numbers_of_the_held_notes() {
    let mut e = arp_eng(arp::SHAPE_PATTERN);
    let t0 = hold(&mut e, &[C, A, B]);
    run(&mut e, STEP * 5 - 10);
    assert_eq!(
        ons(&e, t0, SRC_ARP),
        every(STEP, &[A, B, C, A + 12, A]),
        "the default pattern steps up, the fourth step wraps an octave higher"
    );
    assert_eq!(
        offs(&e, t0, SRC_ARP)[0],
        (STEP, A),
        "an event one 16th long lasts one RATE step"
    );

    let mut e = arp_eng(arp::SHAPE_PATTERN);
    pattern(
        &mut e,
        4,
        &[(0, 1, 2, false), (0, 3, 1, false), (3, 1, 3, false), (6, 2, 1, false)],
    );
    e.set_param(1902, 3.0);
    let t0 = hold(&mut e, &[A, B, C]);
    run(&mut e, STEP * 9);
    assert_eq!(
        ons(&e, t0, SRC_ARP),
        [
            (0, A),
            (0, B),
            (STEP * 3, C),
            (STEP * 6, A),
            (STEP * 8, A),
            (STEP * 8, B)
        ],
        "events fall where they are drawn, at half a RATE step per tick"
    );
    assert_eq!(
        offs(&e, t0, SRC_ARP)[..3],
        [(STEP, B), (STEP * 3, A), (STEP * 4, C)],
        "each event keeps its own length"
    );
}

#[test]
fn pattern_wrap_pitch_and_range() {
    let wrapped = |set: &[(u32, f32)]| {
        let mut e = arp_eng(arp::SHAPE_PATTERN);
        pattern(&mut e, 4, &[(0, 2, 4, false), (2, 2, 0, false), (4, 2, 8, false)]);
        for &(id, v) in set {
            e.set_param(id, v);
        }
        arp_notes(&mut e, &[A, B, C], 3)
    };
    assert_eq!(wrapped(&[]), [A + 12, C - 12, B + 24]);
    assert_eq!(
        wrapped(&[(5015, 7.0)]),
        [A + 7, C - 7, B + 14],
        "PITCH sets the wrap transpose"
    );
    assert_eq!(
        wrapped(&[(5016, 1.0)]),
        [A + 12, C - 12, B + 12],
        "RANGE limits the stacked wraps"
    );
    assert_eq!(wrapped(&[(5014, arp::WRAP_CLAMP as f32)]), [C, A, C]);
    assert_eq!(wrapped(&[(5014, arp::WRAP_FOLD as f32)]), [B, B, B]);
    assert!(wrapped(&[(5014, arp::WRAP_MUTE as f32)]).is_empty());
}

#[test]
fn pattern_play_modes_and_time() {
    let ev = [(0, 1, 1, false), (2, 1, 2, false), (4, 1, 3, false), (6, 1, 4, false)];
    let played = |mode: f32, steps: u32| {
        let mut e = arp_eng(arp::SHAPE_PATTERN);
        pattern(&mut e, 4, &ev);
        e.set_param(5011, mode);
        e.set_param(5012, 1.0);
        let t0 = hold(&mut e, &[A, B, C, D]);
        run(&mut e, STEP * steps - 10);
        (ons(&e, t0, SRC_ARP), e)
    };
    assert_eq!(played(0.0, 5).0, every(STEP, &[A, B, C, D, A]));
    assert_eq!(
        played(1.0, 5).0,
        [(TICK, D), (TICK * 3, C), (TICK * 5, B), (TICK * 7, A), (TICK * 9, D)]
    );
    assert_eq!(played(2.0, 9).0, every(STEP, &[A, B, C, D, D, C, B, A, B]));
    let (r, _) = played(3.0, 40);
    assert_eq!(r.len(), 40, "random slices of an eighth still fill every step");
    assert!(
        r.windows(2)
            .all(|w| (w[0].1 != A || w[1].1 == B) && (w[0].1 != C || w[1].1 == D)),
        "a slice plays through before the next jump"
    );
    assert!(
        r.iter().enumerate().any(|(i, o)| o.1 != [A, B, C, D][i % 4]),
        "the slices are shuffled"
    );
    let (r, _) = played(4.0, 40);
    assert_eq!(r[..4], every(STEP, &[A, B, C, D])[..]);
    assert!(r.iter().enumerate().any(|(i, o)| o.1 != [A, B, C, D][i % 4]));
    let (r, _) = played(5.0, 40);
    assert!(r.windows(2).all(|w| w[1].1 == A || w[1].1 > w[0].1), "{r:?}");
    assert!(r.iter().enumerate().any(|(i, o)| o.1 != [A, B, C, D][i % 4]));

    let (r, mut e) = played(6.0, 12);
    assert_eq!(r, every(STEP, &[A, B, C, D]), "one shot plays the pattern once");
    for k in [A, B, C, D] {
        e.note_off(k);
    }
    run(&mut e, 10);
    assert_eq!(arp_notes(&mut e, &[A, B], 2), [A, B], "and again for the next chord");

    let mut e = arp_eng(arp::SHAPE_PATTERN);
    pattern(&mut e, 4, &[(0, 1, 1, false), (0, 1, 3, false), (2, 1, 2, false)]);
    e.set_param(5011, 7.0);
    let t0 = hold(&mut e, &[A, B, C]);
    run(&mut e, STEP * 6);
    assert_eq!(ons(&e, t0, SRC_ARP), [(0, A), (0, C)], "static holds the first events");
    assert!(offs(&e, t0, SRC_ARP).is_empty());
    for k in [A, B, C] {
        e.note_off(k);
    }
    run(&mut e, 10);
    assert_eq!(offs(&e, t0, SRC_ARP).len(), 2);
}

#[test]
fn pattern_step_modes() {
    let ev = [(0, 2, 1, false), (2, 2, 2, false)];
    let mut e = arp_eng(arp::SHAPE_PATTERN);
    pattern(&mut e, 2, &ev);
    e.set_param(5013, arp::STEP_MODE_CHORD as f32);
    let t0 = hold(&mut e, &[A, B, C]);
    run(&mut e, STEP * 2 - 10);
    assert_eq!(
        ons(&e, t0, SRC_ARP),
        [(0, A), (0, B), (0, C), (STEP, B), (STEP, C), (STEP, A + 12)],
        "CHORD plays every held note, voiced from the step number up"
    );

    let mut e = arp_eng(arp::SHAPE_PATTERN);
    pattern(&mut e, 1, &[(0, 2, 1, false), (0, 2, 2, false)]);
    e.set_param(5013, arp::STEP_MODE_NEW as f32);
    e.set_param(5014, arp::WRAP_MUTE as f32);
    let t0 = hold(&mut e, &[A]);
    run(&mut e, STEP * 2 + TICK);
    e.note_on(B, 1.0);
    run(&mut e, STEP - TICK);
    e.note_on(A - 5, 1.0);
    run(&mut e, STEP * 2);
    assert_eq!(
        ons(&e, t0, SRC_ARP),
        [(0, A), (STEP * 3, A - 5)],
        "NEW ONLY plays a step only for a note that arrives with it"
    );

    let mut e = arp_eng(arp::SHAPE_PATTERN);
    pattern(&mut e, 1, &[(0, 2, 1, false)]);
    e.set_param(5013, arp::STEP_MODE_CHORD_NEW as f32);
    let t0 = hold(&mut e, &[A, B]);
    run(&mut e, STEP * 2 + TICK);
    e.note_on(C, 1.0);
    run(&mut e, STEP * 2 - TICK);
    e.note_on(D, 1.0);
    run(&mut e, STEP * 2);
    assert_eq!(
        ons(&e, t0, SRC_ARP),
        [
            (0, A),
            (0, B),
            (STEP * 4, A),
            (STEP * 4, B),
            (STEP * 4, C),
            (STEP * 4, D)
        ],
        "CHORD (NEW) plays the whole chord when a note arrives with the step"
    );
}

#[test]
fn pattern_accent_velocity_lane_and_strum() {
    let mut e = arp_eng(arp::SHAPE_PATTERN);
    pattern(
        &mut e,
        4,
        &[(0, 1, 1, true), (2, 1, 1, false), (4, 1, 1, false), (6, 1, 1, false)],
    );
    e.set_param(5202, PatAuto::new(50, 0).pack());
    e.set_param(5203, PatAuto::new(200, 0).pack());
    mark(&mut e);
    e.note_on(A, 0.5);
    run(&mut e, STEP * 4 - 10);
    assert_eq!(vels(&e, SRC_ARP), [0.75, 0.5, 0.25, 1.0]);
    e.set_param(5017, 1.0);
    mark(&mut e);
    run(&mut e, STEP);
    assert_eq!(
        vels(&e, SRC_ARP),
        [1.0],
        "ACCENT at full pushes the note to full velocity"
    );

    for (strum, want) in [
        (8, [(0, A), (1500, B), (3000, C)]),
        (-8, [(0, C), (1500, B), (3000, A)]),
        (4, [(0, A), (750, B), (1500, C)]),
        (0, [(0, A), (0, B), (0, C)]),
    ] {
        let mut e = arp_eng(arp::SHAPE_PATTERN);
        pattern(&mut e, 4, &[(0, 4, 1, false)]);
        e.set_param(5013, arp::STEP_MODE_CHORD as f32);
        e.set_param(5200, PatAuto::new(100, strum).pack());
        let t0 = hold(&mut e, &[A, B, C]);
        run(&mut e, STEP * 3);
        assert_eq!(ons(&e, t0, SRC_ARP), want, "strum {strum}");
    }
}

#[test]
fn pattern_keeps_offset_repeats_range_gate_and_retrigger() {
    let ev = [(0, 2, 1, false), (2, 2, 2, false), (4, 2, 3, false), (6, 2, 4, false)];
    let mut e = arp_eng(arp::SHAPE_PATTERN);
    pattern(&mut e, 4, &ev);
    e.set_param(1910, 1.0);
    assert_eq!(
        arp_notes(&mut e, &[A, B, C, D], 5),
        [B, C, D, A, B],
        "OFFSET moves the start"
    );

    let mut e = arp_eng(arp::SHAPE_PATTERN);
    pattern(&mut e, 4, &ev);
    e.set_param(1911, 1.0);
    e.set_param(1906, 12.0);
    e.set_param(1907, 1.0);
    assert_eq!(
        arp_notes(&mut e, &[A, B, C, D], 20),
        [A, B, C, D, A + 12, B + 12, C + 12, D + 12],
        "RANGE transposes each pass and REPEATS counts whole cycles"
    );

    let mut e = arp_eng(arp::SHAPE_PATTERN);
    pattern(&mut e, 4, &ev);
    e.set_param(1504, 0.5);
    let t0 = hold(&mut e, &[A, B, C, D]);
    run(&mut e, STEP);
    assert_eq!(offs(&e, t0, SRC_ARP), [(TICK, A)], "GATE scales the written length");

    let mut e = arp_eng(arp::SHAPE_PATTERN);
    pattern(&mut e, 4, &ev);
    e.set_param(1917, 1.0);
    let t0 = hold(&mut e, &[A, B, C]);
    run(&mut e, STEP * 2);
    e.note_on(D, 1.0);
    run(&mut e, STEP * 2 - 10);
    assert_eq!(
        ons(&e, t0, SRC_ARP),
        every(STEP, &[A, B, A, B]),
        "RETRIGGER NOTE restarts the pattern"
    );

    let mut e = arp_eng(arp::SHAPE_PATTERN);
    pattern(&mut e, 4, &ev);
    e.set_param(1912, 0.0);
    assert!(arp_notes(&mut e, &[A, B, C, D], 8).is_empty(), "CHANCE 0 plays nothing");
}

// ---- stored state ----

#[test]
fn new_sequencer_params_round_trip_through_a_patch_and_old_patches_get_defaults() {
    let mut e = eng();
    let set = [
        (1900, arp::SHAPE_PATTERN as f32),
        (1931, clip::SPAN_POLY as f32),
        (5000, 5.0),
        (5010, 37.0),
        (5011, 6.0),
        (5012, 2.0),
        (5013, 3.0),
        (5014, 2.0),
        (5015, 19.0),
        (5016, 4.0),
        (5017, 0.25),
        (5018, 24.0),
        (5019, 96.0),
        (5020, 10.0),
        (5021, 120.0),
        (5100, PatNote::new(127, 64, 24, true).pack()),
        (5163, PatNote::new(3, 7, -12, false).pack()),
        (5200, PatAuto::new(0, -8).pack()),
        (5263, PatAuto::new(200, 8).pack()),
        (5230, PatAuto::new(137, 3).pack()),
    ];
    for (id, v) in set {
        e.set_param(id, v);
        assert_eq!(e.get_param(id), v, "param {id}");
    }
    let text = e.export_patch();
    let mut other = BassSynthEngine::new(SR);
    assert!(other.import_patch(&text));
    for (id, v) in set {
        assert_eq!(other.get_param(id), v, "param {id} after import");
    }
    let fresh = BassSynthEngine::new(SR);
    let old: String = text
        .lines()
        .filter(|l| !l.starts_with('5') || l.split('=').next().is_some_and(|id| id.len() != 4))
        .map(|l| format!("{l}\n"))
        .collect();
    assert!(old.lines().count() + 100 < text.lines().count());
    assert!(other.import_patch(&old));
    for id in (5000..=5000).chain(5010..=5021).chain(5100..=5163).chain(5200..=5263) {
        assert_eq!(
            other.get_param(id),
            fresh.get_param(id),
            "param {id} from a patch without it"
        );
    }
    assert_eq!(fresh.get_param(5100), PatNote::new(0, 2, 1, true).pack());
    assert_eq!((fresh.get_param(5015), fresh.get_param(5200)), (12.0, 0.0));
}

// ---- clip slots: TRIGGER MODE, the rack and launches ----

/// Writes clip slot `slot` into the engine's rack: a `len16` clip of (start tick, length, pitch) notes, the
/// slot settings at their defaults but for `set`.
fn rack(e: &mut BassSynthEngine, slot: usize, len16: u32, set: &[(u32, f32)], notes: &[(u8, u8, u8)]) {
    let at = |id: u32| crate::seqbank::CLIP_SET_IDS.iter().position(|&x| x == id).unwrap();
    let mut v = crate::seqbank::CLIP_SET_DEFAULTS.to_vec();
    v[at(1930)] = len16 as f32;
    for &(id, x) in set {
        v[at(id)] = x;
    }
    let mut packed = [0.0_f32; 60];
    for (i, &(s, l, p)) in notes.iter().enumerate() {
        packed[i] = ClipNote::new(s, l, p, 1.0).pack();
    }
    v.extend_from_slice(&packed);
    assert!(e.clip_rack_write(slot, &v));
}

#[test]
fn trigger_mode_poly_plays_slots_together() {
    let mut e = eng();
    four(&mut e);
    e.set_param(1515, 1.0);
    rack(&mut e, 3, 4, &[(1936, 0.0)], &[(0, 1, 70), (4, 1, 72)]);
    let t0 = play(&mut e);
    assert!(e.clip_launch(3, true));
    run(&mut e, STEP * 4 - 10);
    assert_eq!(
        ons(&e, t0, SRC_CLIP),
        [
            (0, 60),
            (0, 70),
            (STEP, 61),
            (STEP * 2, 62),
            (STEP * 2, 72),
            (STEP * 3, 63)
        ]
    );
    assert_eq!(e.clip_slots_playing(), 1 | 1 << 3);
    assert!(!e.clip_launch(7, true), "a slot the rack was never given");
}

#[test]
fn trigger_mode_mono_stops_the_playing_slot_where_the_next_one_lands() {
    let mut e = eng();
    four(&mut e);
    rack(&mut e, 3, 4, &[(1936, 3.0)], &[(0, 1, 70), (2, 1, 71)]);
    let t0 = play(&mut e);
    run(&mut e, STEP + 100);
    assert!(e.clip_launch(3, true));
    run(&mut e, STEP * 5);
    let got = ons(&e, t0, SRC_CLIP);
    assert_eq!(got[..4].to_vec(), every(STEP, &[60, 61, 62, 63]));
    let (at, note) = got[4];
    assert_eq!(note, 70);
    assert!((at as i64 - 24_000).abs() <= 2, "slot 4 waits for the beat, got {at}");
    assert_eq!(got[5].1, 71);
    assert_eq!(got.len(), 6, "slot 1 plays nothing once slot 4 is in: {got:?}");
    assert_eq!(e.clip_slots_playing(), 1 << 3);
    assert_eq!(e.get_param(8), 0.0, "the selected slot stopped");
    assert!(e.clip_held.iter().all(|&h| h <= 1));
}

#[test]
fn a_rack_slot_relaunch_restarts_only_with_its_retrig() {
    for retrig in [false, true] {
        let mut e = eng();
        e.set_param(1515, 1.0);
        let set = [(1936, 0.0), (1937, retrig as u8 as f32)];
        rack(&mut e, 4, 4, &set, &[(0, 1, 60), (2, 1, 61), (4, 1, 62), (6, 1, 63)]);
        let t0 = mark(&mut e);
        assert!(e.clip_launch(4, true));
        run(&mut e, STEP + 100);
        assert!(e.clip_launch(4, true));
        run(&mut e, STEP * 2);
        let want = if retrig {
            vec![(0, 60), (STEP, 61), (STEP + 100, 60), (STEP * 2 + 100, 61)]
        } else {
            every(STEP, &[60, 61, 62, 63])
        };
        assert_eq!(ons(&e, t0, SRC_CLIP), want, "retrig {retrig}");
    }
}

#[test]
fn a_note_two_clip_slots_hold_ends_with_the_last_of_them() {
    let mut e = eng();
    set_clip(&mut e, 4, &[(0, 6, 60)]);
    e.set_param(1515, 1.0);
    rack(&mut e, 5, 4, &[(1936, 0.0)], &[(2, 2, 60)]);
    let held = |e: &BassSynthEngine| e.voices.iter().any(|v| v.active && v.held && v.note == 60);
    let t0 = play(&mut e);
    assert!(e.clip_launch(5, true));
    run(&mut e, TICK * 3);
    assert_eq!(e.clip_held[60], 2);
    run(&mut e, TICK * 2);
    assert_eq!(e.clip_held[60], 1);
    assert!(held(&e), "slot 6 letting go leaves slot 1's note sounding");
    run(&mut e, TICK * 2);
    assert_eq!(e.clip_held[60], 0);
    assert!(!held(&e), "the last slot letting go ends it");
    assert_eq!(ons(&e, t0, SRC_CLIP), [(0, 60), (TICK * 2, 60)]);
    assert_eq!(offs(&e, t0, SRC_CLIP), [(TICK * 4, 60), (TICK * 6, 60)]);
}

#[test]
fn under_poly_a_slot_selected_away_plays_on_until_stop_ends_every_slot() {
    let mut e = eng();
    four(&mut e);
    e.set_param(1515, 1.0);
    let t0 = play(&mut e);
    run(&mut e, STEP + 100);
    e.set_param(1514, 2.0);
    assert_eq!(e.get_param(1514), 2.0);
    run(&mut e, STEP * 2);
    assert_eq!(ons(&e, t0, SRC_CLIP), every(STEP, &[60, 61, 62, 63]));
    assert_eq!(e.clip_slots_playing(), 1, "slot 1 plays on from the rack");
    assert_eq!(e.get_param(8), 0.0, "the selected slot 3 is not playing");
    e.set_param(8, 0.0);
    run(&mut e, 10);
    assert_eq!(e.clip_slots_playing(), 0);
    assert_eq!(ons(&e, t0, SRC_CLIP).len(), offs(&e, t0, SRC_CLIP).len());
    assert!(e.clip_held.iter().all(|&h| h == 0));
    e.set_param(1514, 0.0);
    assert!(e.clip_launch(0, true));
    let t1 = mark(&mut e);
    run(&mut e, TICK);
    assert_eq!(ons(&e, t1, SRC_CLIP), [(0, 60)], "slot 1 comes back with its notes");
}

#[test]
fn rack_sync_sends_changed_slots_and_never_the_selected_one() {
    use crate::seq_rack::RackSync;
    use crate::seqbank::{CLIP_RACK_N, KIND_ARP, SLOTS};
    let mut b = SeqBanks::default();
    let mut sync = RackSync::default();
    let first = sync.delta(&b);
    let mut slots = Vec::new();
    let mut at = 0;
    while at < first.len() {
        slots.push((first[at] as usize, first[at + 1] as usize));
        at += 3 + first[at + 2] as usize;
    }
    assert_eq!(slots.len(), 2 * (SLOTS - 1), "every slot but the two selected ones");
    assert!(!slots.contains(&(KIND_ARP, 0)) && !slots.contains(&(KIND_CLIP, 0)));
    assert!(sync.delta(&b).is_empty(), "nothing changed");
    b.clip.slots[5].set[0] += 1.0;
    let d = sync.delta(&b);
    assert_eq!(d[..3], [KIND_CLIP as f32, 5.0, CLIP_RACK_N as f32]);
    assert_eq!(d.len(), 3 + CLIP_RACK_N);
    assert!(b.select(KIND_CLIP, 5));
    let d = sync.delta(&b);
    assert_eq!(
        d[..2],
        [KIND_CLIP as f32, 0.0],
        "the slot selected away is sent, the new one is not"
    );
    assert_eq!(d.len(), 3 + CLIP_RACK_N);
    sync.forget();
    assert_eq!(sync.delta(&b).len(), first.len());
}

#[test]
fn rack_records_load_into_the_engine_and_a_rail_play_launches_a_slot_beside_the_selected_one() {
    use crate::seq_rack::RackSync;
    let mut e = eng();
    four(&mut e);
    e.set_param(1515, 1.0);
    let mut b = SeqBanks::default();
    b.clip.slots[3] = crate::seqbank::ClipSlot::default();
    b.clip.slots[3].set_notes(&[SlotNote::new(0, 1, 70, 15, false), SlotNote::new(4, 1, 72, 15, false)]);
    let at = crate::seqbank::CLIP_SET_IDS.iter().position(|&x| x == 1936).unwrap();
    b.clip.slots[3].set[at] = 0.0;
    let at = crate::seqbank::CLIP_SET_IDS.iter().position(|&x| x == 1930).unwrap();
    b.clip.slots[3].set[at] = 4.0;
    let recs = RackSync::default().delta(&b);
    assert_eq!(e.rack_load(&recs) as usize, 2 * (crate::seqbank::SLOTS - 1));
    e.set_param(1929, 0.0);
    let t0 = mark(&mut e);
    assert_eq!(e.clip_slot_play(0), 1, "the selected slot starts the transport");
    assert_eq!(e.get_param(1929), 1.0, "a launch turns CLIP on");
    assert_eq!(e.get_param(8), 1.0);
    assert_eq!(e.clip_slot_play(3), 1);
    run(&mut e, STEP * 4 - 10);
    assert_eq!(
        ons(&e, t0, SRC_CLIP),
        [
            (0, 60),
            (0, 70),
            (STEP, 61),
            (STEP * 2, 62),
            (STEP * 2, 72),
            (STEP * 3, 63)
        ]
    );
    assert_eq!(e.clip_slots_playing(), 1 | 1 << 3);
    assert_eq!(e.clip_slot_play(0), 2, "the selected slot stops alone");
    run(&mut e, 10);
    assert_eq!(e.clip_slots_playing(), 1 << 3);
    assert_eq!(e.get_param(8), 0.0);
    assert_eq!(e.clip_slot_play(3), 2);
    run(&mut e, 10);
    assert_eq!(e.clip_slots_playing(), 0);
}

#[test]
fn a_rail_play_of_a_slot_the_racks_never_got_does_nothing() {
    let mut e = eng();
    assert_eq!(e.clip_slot_play(7), 0);
    assert_eq!(e.clip_slots_playing(), 0);
    assert_eq!(e.clip_slot_play(99), 0);
}

#[test]
fn an_arp_rail_play_picks_a_rack_slot_without_selecting_it_and_a_second_press_stops() {
    use crate::seq_rack::RackSync;
    let mut e = eng();
    let recs = RackSync::default().delta(&SeqBanks::default());
    e.rack_load(&recs);
    assert_eq!(e.get_param(1500), 0.0);
    assert_eq!(e.arp_slot_play(4), 1);
    assert_eq!(e.get_param(1500), 1.0, "the arp turns on");
    assert_eq!(e.arp_slot_playing(), 4);
    assert_eq!(e.get_param(1924), 0.0, "the selected slot stays");
    assert_eq!(e.arp_slot_play(0), 1, "back to the selected slot");
    assert_eq!(e.arp_slot_playing(), 0);
    assert_eq!(e.arp_slot_play(0), 2);
    assert_eq!(e.get_param(1500), 0.0);
    let mut f = eng();
    assert_eq!(f.arp_slot_play(4), 0, "a slot the rack never got");
    assert_eq!(f.get_param(1500), 0.0);
}

#[test]
fn rail_marks_follow_the_transport_the_slot_mask_and_the_arp_slot() {
    use crate::seq_rack::rail_playing;
    use crate::seqbank::KIND_ARP;
    let c = rail_playing(KIND_CLIP, 2, true, 1 << 5 | 1 << 2);
    assert_eq!(c.iter().filter(|&&x| x).count(), 2);
    assert!(c[2] && c[5]);
    let c = rail_playing(KIND_CLIP, 2, false, 1 << 2);
    assert!(!c[2], "the selected slot shows the transport");
    let a = rail_playing(KIND_ARP, 0, true, 4);
    assert!(a[4] && !a[0]);
    assert!(!rail_playing(KIND_ARP, 0, false, 4).iter().any(|&x| x));
}

// ---- clip macro lanes ----

fn lane_point(e: &mut BassSynthEngine, k: u32, tick: i32, lane: i32, value: i32) {
    e.set_param(5400 + k, clip::LanePoint::new(tick, lane, value).pack());
}

#[test]
fn a_macro_lane_ramps_between_points_jumps_back_on_the_loop_and_holds_after_stop() {
    let mut e = eng();
    set_clip(&mut e, 8, &[(0, 1, 60)]);
    lane_point(&mut e, 0, 0, 1, 0);
    lane_point(&mut e, 1, 16, 1, 127);
    e.set_param(11, 0.9);
    let t0 = play(&mut e);
    run(&mut e, 1);
    let mut got = vec![e.get_param(11)];
    for _ in 1..20 {
        run(&mut e, TICK);
        got.push(e.get_param(11));
    }
    for (t, v) in got.iter().enumerate() {
        let want = (t % 16) as f32 / 16.0;
        assert!((v - want).abs() < 1e-5, "tick {t}: macro 2 at {v}, want {want}");
    }
    assert_eq!(
        ons(&e, t0, SRC_CLIP),
        [(0, 60), (TICK * 16, 60)],
        "the notes play as before"
    );
    let last = e.get_param(11);
    e.set_param(8, 0.0);
    run(&mut e, TICK * 4);
    assert_eq!(e.get_param(11), last, "stop leaves the macro where the lane put it");
    e.set_param(11, 0.25);
    run(&mut e, TICK);
    assert_eq!(e.get_param(11), 0.25, "the knob takes over once the clip is stopped");
}

#[test]
fn a_static_clip_sends_its_lane_values_once_and_other_lanes_stay_untouched() {
    let mut e = eng();
    set_clip(&mut e, 4, &[(0, 1, 60)]);
    lane_point(&mut e, 0, 0, 2, 100);
    lane_point(&mut e, 1, 6, 2, 20);
    e.set_param(1933, clip::MODE_STATIC as f32);
    e.set_param(10, 0.4);
    play(&mut e);
    run(&mut e, TICK * 7);
    assert!((e.get_param(12) - 100.0 / 127.0).abs() < 1e-6);
    assert_eq!(e.get_param(10), 0.4, "a lane without points leaves its macro alone");
    e.set_param(12, 0.1);
    run(&mut e, TICK * 4);
    assert_eq!(e.get_param(12), 0.1, "static sends once per launch");
}

#[test]
fn slots_playing_together_each_drive_their_own_macro_lanes() {
    let mut e = eng();
    four(&mut e);
    e.set_param(1515, 1.0);
    lane_point(&mut e, 0, 0, 0, 127);
    let at = |id: u32| crate::seqbank::CLIP_RACK_IDS.iter().position(|&x| x == id).unwrap();
    let mut v = crate::seqbank::CLIP_SET_DEFAULTS.to_vec();
    v.resize(crate::seqbank::CLIP_RACK_N, 0.0);
    v[at(1930)] = 4.0;
    v[at(1936)] = 0.0;
    v[at(1940)] = ClipNote::new(0, 1, 70, 1.0).pack();
    v[at(5400)] = clip::LanePoint::new(0, 3, 0).pack();
    v[at(5401)] = clip::LanePoint::new(8, 3, 127).pack();
    assert!(e.clip_rack_write(2, &v));
    e.set_param(10, 0.2);
    e.set_param(13, 0.2);
    play(&mut e);
    assert!(e.clip_launch(2, true));
    run(&mut e, TICK * 4 + 1);
    assert_eq!(e.get_param(10), 1.0, "the selected slot's lane holds MACRO 1 up");
    assert!((e.get_param(13) - 0.5).abs() < 1e-6, "slot 3 ramps MACRO 4");
}

// ---- arp automation lanes ----

fn lane_step(g: Option<u8>, c: Option<u8>, p: Option<u8>) -> f32 {
    arp::PatLaneStep { v: [g, c, p] }.pack()
}

#[test]
fn pattern_automation_lanes_scale_gate_and_chance_and_move_pitch() {
    let ev = [(0, 2, 1, false), (2, 2, 1, false), (4, 2, 1, false), (6, 2, 1, false)];
    let mut e = arp_eng(arp::SHAPE_PATTERN);
    pattern(&mut e, 4, &ev);
    e.set_param(5300, lane_step(Some(50), None, None));
    e.set_param(5301, lane_step(None, Some(0), None));
    e.set_param(5302, lane_step(None, None, Some(107)));
    e.set_param(5303, lane_step(Some(200), Some(100), Some(88)));
    let t0 = hold(&mut e, &[A]);
    run(&mut e, STEP * 4 - 10);
    assert_eq!(
        ons(&e, t0, SRC_ARP),
        [(0, A), (STEP * 2, A + 7), (STEP * 3, A - 12)],
        "chance 0 drops step 2; the pitch lane moves steps 3 and 4"
    );
    assert_eq!(
        offs(&e, t0, SRC_ARP)[..2],
        [(TICK, A), (STEP * 3, A + 7)],
        "half the GATE on step 1"
    );

    e.set_param(5026, arp::LANE_TARGET_OFF as f32);
    e.set_param(5027, arp::LANE_TARGET_OFF as f32);
    e.set_param(5028, arp::LANE_TARGET_OFF as f32);
    mark(&mut e);
    run(&mut e, STEP * 4);
    assert_eq!(
        pitches(&e, SRC_ARP),
        [A, A, A, A],
        "lanes set to Off leave the pattern alone"
    );
}

#[test]
fn a_pattern_lane_on_a_macro_sets_it_on_each_step_with_a_value() {
    let ev = [(0, 2, 1, false), (2, 2, 1, false), (4, 2, 1, false), (6, 2, 1, false)];
    let mut e = arp_eng(arp::SHAPE_PATTERN);
    pattern(&mut e, 4, &ev);
    e.set_param(5028, (arp::LANE_TARGET_MACRO + 1) as f32);
    e.set_param(5300, lane_step(None, None, Some(25)));
    e.set_param(5302, lane_step(None, None, Some(80)));
    e.set_param(11, 0.5);
    let t0 = hold(&mut e, &[A]);
    run(&mut e, 10);
    assert_eq!(e.get_param(11), 0.25);
    run(&mut e, STEP);
    assert_eq!(e.get_param(11), 0.25, "a step without a value leaves the macro");
    run(&mut e, STEP);
    assert!((e.get_param(11) - 0.8).abs() < 1e-6);
    assert_eq!(
        ons(&e, t0, SRC_ARP),
        every(STEP, &[A, A, A]),
        "a lane on a macro leaves the notes alone"
    );
}

// ---- MIDI input trigger octaves ----

#[test]
fn trigger_octave_notes_launch_clip_slots_with_note_gate_or_as_toggles() {
    let mut e = eng();
    four(&mut e);
    let notes = [(0, 1, 70), (2, 1, 71), (4, 1, 72), (6, 1, 73)];
    rack(&mut e, 2, 4, &[(1936, 0.0)], &notes);
    let t0 = mark(&mut e);
    e.note_on(2, 1.0);
    run(&mut e, STEP * 2 - 10);
    e.note_off(2);
    run(&mut e, STEP * 2);
    assert_eq!(
        ons(&e, t0, SRC_CLIP),
        [(0, 70), (STEP, 71)],
        "the third note of the octave plays slot 3"
    );
    assert_eq!(e.clip_slots_playing(), 0, "NOTE GATE: the release stops it");
    assert!(
        e.voices.iter().all(|v| !v.active || v.note != 2),
        "a trigger note does not sound"
    );

    rack(&mut e, 2, 4, &[(1936, 0.0), (1939, 0.0)], &notes);
    let t1 = mark(&mut e);
    e.note_on(2, 1.0);
    e.note_off(2);
    run(&mut e, STEP * 2 - 10);
    assert_eq!(ons(&e, t1, SRC_CLIP), [(0, 70), (STEP, 71)]);
    assert_eq!(e.clip_slots_playing(), 1 << 2, "without NOTE GATE the slot plays on");
    e.note_on(2, 1.0);
    e.note_off(2);
    run(&mut e, 10);
    assert_eq!(e.clip_slots_playing(), 0, "the next press stops it");

    let t2 = mark(&mut e);
    e.note_on(0, 1.0);
    run(&mut e, 10);
    assert_eq!(
        ons(&e, t2, SRC_CLIP),
        [(0, 60)],
        "the first note plays the selected slot"
    );
    assert_eq!(e.get_param(8), 1.0, "and shows on its transport");
    e.note_off(0);
    run(&mut e, 10);
    assert_eq!(e.get_param(8), 0.0);
}

#[test]
fn the_clip_trigger_octave_moves_and_turns_off() {
    let mut e = eng();
    rack(&mut e, 2, 4, &[(1936, 0.0)], &[(0, 1, 70)]);
    e.set_param(1516, 4.0);
    let t0 = mark(&mut e);
    e.note_on(38, 1.0);
    e.note_on(2, 1.0);
    assert!(
        e.voices.iter().any(|v| v.active && v.held && v.note == 2),
        "note 2 plays as a note"
    );
    run(&mut e, 10);
    assert_eq!(ons(&e, t0, SRC_CLIP), [(0, 70)], "C1 and up: the third note is 38");
    e.note_off(38);
    e.note_off(2);
    e.set_param(1516, 0.0);
    let t1 = mark(&mut e);
    e.note_on(38, 1.0);
    run(&mut e, 10);
    assert!(ons(&e, t1, SRC_CLIP).is_empty(), "Off: no note triggers");
    e.set_param(1929, 0.0);
    e.set_param(1516, 1.0);
    e.note_on(2, 1.0);
    assert!(
        e.voices.iter().any(|v| v.active && v.held && v.note == 2),
        "with the clip module off its octave plays notes"
    );
}

#[test]
fn trigger_octave_notes_pick_the_arp_slot_the_arp_plays() {
    let mut e = arp_eng(arp::SHAPE_UP);
    let down = arp::ArpParams {
        shape: arp::SHAPE_DOWN,
        ..Default::default()
    };
    let pairs = crate::factory_arps::arp_pairs(&down);
    let vals: Vec<f32> = crate::seqbank::ARP_IDS
        .iter()
        .map(|id| pairs.iter().find(|q| q.0 == *id).map_or(0.0, |q| q.1))
        .collect();
    assert!(e.arp_rack_write(5, &vals));
    assert!(
        !e.arp_rack_write(0, &vals),
        "the selected slot plays from its parameters"
    );
    hold(&mut e, &[A, B, C]);
    run(&mut e, STEP * 3 - 10);
    e.note_on(5, 1.0);
    assert_eq!(e.arp_slot_playing(), 5);
    run(&mut e, STEP * 3);
    assert_eq!(
        pitches(&e, SRC_ARP),
        [A, B, C, C, B, A],
        "the arp restarts on slot 6's shape"
    );
    assert_eq!(
        e.get_param(1900),
        arp::SHAPE_UP as f32,
        "the selected slot's settings stay"
    );
    e.note_on(0, 1.0);
    assert_eq!(e.arp_slot_playing(), 0, "the selected slot's note brings it back");
    e.set_param(1517, 0.0);
    e.note_on(5, 1.0);
    assert_eq!(e.arp_slot_playing(), 0, "Off: no note picks a slot");
}
