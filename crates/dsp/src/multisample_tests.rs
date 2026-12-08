//! Multisample oscillator mode through `OscState::process_sample`: zone choice, pitch from the zone's
//! root, transpose and tune, loop modes, unloaded zones and instrument swaps; and through the engine,
//! a patch naming an instrument the device does not have.

use crate::asset_ref::AssetState;
use crate::math::{midi_to_hz, Rng};
use crate::multisample::tests::rec;
use crate::multisample::{LoopMode, ZONE_FLOATS};
use crate::osc::{OscMode, OscParams, OscState, SampleLibrary};
use crate::wavetable::WavetableLibrary;
use crate::BassSynthEngine;

const SR: f32 = 48_000.0;

/// Ramp sample: frame i holds i / 1000, so an output value reads back the read position.
fn ramp(n: usize) -> Vec<f32> {
    (0..n).map(|i| i as f32 / 1000.0).collect()
}

fn params() -> OscParams {
    OscParams {
        mode: OscMode::Multisample,
        level: 1.0,
        pan: 0.0,
        unison: 1,
        ..Default::default()
    }
}

/// An instrument of one zone per record over one sample each (`data[i]` at `rate`).
fn lib_with(records: &[Vec<f32>], data: &[(Vec<f32>, f32)]) -> SampleLibrary {
    let mut lib = SampleLibrary::new();
    let flat: Vec<f32> = records.iter().flatten().copied().collect();
    lib.multi.begin(0, &flat, data.len(), "Test", 1);
    for (i, (pcm, rate)) in data.iter().enumerate() {
        assert!(lib.multi.sample_begin(0, i, pcm.len(), 1, *rate, false));
        lib.multi.sample_data(0, i, 0, pcm);
    }
    lib
}

struct Run {
    osc: OscState,
    rng: Rng,
    wt: WavetableLibrary,
}

impl Run {
    fn new(p: &OscParams, key: u8, vel: f32) -> Run {
        let mut rng = Rng::new(3);
        let mut osc = OscState::new();
        osc.note_on(p, &mut rng, false);
        (osc.ms.key, osc.ms.vel, osc.ms.held) = (key, vel, true);
        Run {
            osc,
            rng,
            wt: WavetableLibrary::new(),
        }
    }

    fn take(&mut self, p: &OscParams, lib: &SampleLibrary, n: usize) -> Vec<f32> {
        let f = midi_to_hz(self.osc.ms.key as f32);
        (0..n)
            .map(|_| {
                let (l, _) =
                    self.osc
                        .process_sample(p, f, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, &self.wt, lib, SR, &mut self.rng);
                l
            })
            .collect()
    }
}

/// Unity gain path: centre pan and one unison voice pass the sample through within float rounding.
fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= 1e-4 + b.abs() * 1e-4
}

#[test]
fn the_zone_is_chosen_by_key_and_velocity() {
    let records = [
        rec(0, 59, 1, 127, 48, 0),
        rec(60, 127, 1, 80, 60, 1),
        rec(60, 127, 81, 127, 60, 2),
    ];
    let data = [(vec![0.1; 4000], SR), (vec![0.2; 4000], SR), (vec![0.3; 4000], SR)];
    let lib = lib_with(&records, &data);
    let p = params();
    for (key, vel, want, zone) in [
        (40, 1.0, 0.1, 0),
        (64, 0.5, 0.2, 1),
        (64, 0.9, 0.3, 2),
        (59, 0.9, 0.1, 0),
    ] {
        let mut r = Run::new(&p, key, vel);
        let out = r.take(&p, &lib, 64);
        assert!(near(out[32], want), "key {key} vel {vel}: {}", out[32]);
        assert_eq!(r.osc.ms.last_zone, zone);
    }
    // a key no zone covers is silent
    let lib = lib_with(&[rec(60, 60, 1, 127, 60, 0)], &[(vec![0.5; 100], SR)]);
    let mut r = Run::new(&p, 61, 1.0);
    assert!(r.take(&p, &lib, 64).iter().all(|v| *v == 0.0));
    assert_eq!(r.osc.ms.last_zone, -1);
}

#[test]
fn pitch_follows_the_zone_root_transpose_tune_and_sample_rate() {
    let p = params();
    // (key, keycenter, transpose, tune, sample rate) -> frames read per output sample. The zone's
    // root pitch is keycenter - transpose - tune / 100: tune +100 cents makes key 59 the recorded speed.
    for (key, center, transpose, tune, rate, step) in [
        (60u8, 60u8, 0.0, 0.0, SR, 1.0),
        (72, 60, 0.0, 0.0, SR, 2.0),
        (48, 60, 0.0, 0.0, SR, 0.5),
        (60, 60, 12.0, 0.0, SR, 2.0),
        (59, 60, 0.0, 100.0, SR, 1.0),
        (61, 60, 0.0, -100.0, SR, 1.0),
        (60, 60, 0.0, 0.0, 24_000.0, 0.5),
    ] {
        let mut z = rec(0, 127, 1, 127, center, 0);
        z[5] = transpose;
        z[6] = tune;
        let lib = lib_with(&[z], &[(ramp(3000), rate)]);
        let mut r = Run::new(&p, key, 1.0);
        let out = r.take(&p, &lib, 1001);
        // the 1001st output reads frame 1000 x step (f32 pitch maths over 1000 steps: within 1e-4)
        assert!(
            near(out[1000] * 1000.0, 1000.0 * step),
            "key {key}: read {} frames, want {}",
            out[1000] * 1000.0,
            1000.0 * step
        );
    }
}

#[test]
fn loop_modes_loop_release_and_stop_as_the_sfz_modes_describe() {
    let p = params();
    let zone = |mode: LoopMode| {
        let mut z = rec(0, 127, 1, 127, 60, 0);
        z[12] = mode as u8 as f32;
        z[13] = 40.0;
        z[14] = 60.0;
        z[20] = 10.0; // a long release: the playback, not the envelope, decides what is heard
        z
    };
    let run = |mode: LoopMode, held_for: usize, total: usize| {
        let lib = lib_with(&[zone(mode)], &[(ramp(100), SR)]);
        let mut r = Run::new(&p, 60, 1.0);
        let mut out = r.take(&p, &lib, held_for);
        r.osc.ms.held = false;
        out.extend(r.take(&p, &lib, total - held_for));
        out
    };
    // the 10 s release takes at most 0.3 % off in 200 samples
    let in_loop = |v: f32| (0.039..0.0601).contains(&v);

    // continuous: loops while held and through the release
    let out = run(LoopMode::Continuous, 200, 400);
    assert!(out[100..].iter().all(|v| in_loop(*v)), "{:?}", &out[100..120]);
    assert!(out[399] > 0.0);

    // sustain: loops while held, then plays on to the end and stops
    let out = run(LoopMode::Sustain, 200, 400);
    assert!(out[100..200].iter().all(|v| in_loop(*v)));
    assert!(
        out[200..].iter().any(|v| *v > 0.0601),
        "plays past the loop end after release"
    );
    assert!(out[300..].iter().all(|v| *v == 0.0), "stops at the sample end");

    // no loop: plays through the loop points to the end and stops, released or not
    let out = run(LoopMode::NoLoop, 400, 400);
    assert!(near(out[70], 0.07));
    assert!(out[100..].iter().all(|v| *v == 0.0));

    // one shot ignores note-off: the release envelope never starts
    let lib = lib_with(
        &[{
            let mut z = zone(LoopMode::OneShot);
            z[20] = 0.0001;
            z
        }],
        &[(ramp(100), SR)],
    );
    let mut r = Run::new(&p, 60, 1.0);
    let mut out = r.take(&p, &lib, 10);
    r.osc.ms.held = false;
    out.extend(r.take(&p, &lib, 90));
    assert!(near(out[80], 0.08), "{}", out[80]);
    let lib = lib_with(
        &[{
            let mut z = zone(LoopMode::NoLoop);
            z[20] = 0.0001;
            z
        }],
        &[(ramp(100), SR)],
    );
    let mut r = Run::new(&p, 60, 1.0);
    r.take(&p, &lib, 10);
    r.osc.ms.held = false;
    assert!(
        r.take(&p, &lib, 90)[60].abs() < 1e-6,
        "a released no-loop zone fades with its envelope"
    );
}

#[test]
fn a_zone_whose_sample_has_not_arrived_is_silent_not_garbage() {
    let p = params();
    let mut lib = SampleLibrary::new();
    lib.multi.begin(0, &rec(0, 127, 1, 127, 60, 0), 1, "Slow", 2);
    assert!(lib.multi.sample_begin(0, 0, 1000, 1, SR, true));
    lib.multi.sample_data(0, 0, 0, &[0.9; 500]);
    let mut r = Run::new(&p, 60, 1.0);
    assert!(r.take(&p, &lib, 200).iter().all(|v| *v == 0.0));
    // the rest arrives: the next note plays
    lib.multi.sample_data(0, 0, 500, &[0.9; 500]);
    let mut r = Run::new(&p, 60, 1.0);
    assert!(near(r.take(&p, &lib, 20)[10], 0.9));
}

#[test]
fn rand_timbre_and_vel_track_move_start_zone_and_level() {
    let records = [rec(0, 59, 1, 127, 48, 0), rec(60, 127, 1, 127, 60, 1)];
    let data = [(vec![0.25; 4000], SR), (vec![0.5; 4000], SR)];
    let lib = lib_with(&records, &data);
    let mut p = params();
    p.ms.timbre = 12.0;
    let mut r = Run::new(&p, 64, 1.0);
    assert!(
        near(r.take(&p, &lib, 20)[10], 0.25),
        "TIMBRE +12 picks the zone an octave down"
    );
    p.ms.timbre = 0.0;
    p.ms.vel_track = 1.0;
    let mut r = Run::new(&p, 64, 0.5);
    assert!(
        near(r.take(&p, &lib, 20)[10], 0.5 * 0.25),
        "velocity squared at full VEL TRACK"
    );
    p.ms.vel_track = 0.0;
    p.ms.rand = 1.0;
    let rising: Vec<f32> = (0..20_000).map(|i| i as f32 / 20_000.0).collect();
    let lib = lib_with(&[rec(0, 127, 1, 127, 60, 0)], &[(rising, SR)]);
    let starts: Vec<f32> = (0..16)
        .map(|i| {
            let mut r = Run::new(&p, 60, 1.0);
            r.rng = Rng::new(10 + i);
            r.osc.note_on(&p, &mut r.rng, false);
            r.take(&p, &lib, 1)[0]
        })
        .collect();
    assert!(
        starts.iter().any(|s| *s > 0.5) && starts.iter().any(|s| *s < 0.5),
        "{starts:?}"
    );
}

#[test]
fn replacing_the_instrument_under_a_note_fades_it_out_in_two_milliseconds() {
    let p = params();
    let mut lib = lib_with(&[rec(0, 127, 1, 127, 60, 0)], &[(vec![0.5; 48_000], SR)]);
    let mut r = Run::new(&p, 60, 1.0);
    let before = r.take(&p, &lib, 10);
    assert!(near(before[9], 0.5));
    lib.multi.begin(0, &rec(0, 127, 1, 127, 60, 0), 1, "Other", 3);
    let after = r.take(&p, &lib, 200);
    assert!(after[0] < 0.5 && after[0] > 0.45, "{}", after[0]);
    assert!(after.windows(2).all(|w| w[1] <= w[0]));
    assert_eq!(after[100], 0.0, "silent within 2 ms (96 samples)");
}

#[test]
fn a_patch_naming_a_missing_instrument_loads_plays_the_built_in_banks_and_reports_it() {
    let mut a = BassSynthEngine::new(SR);
    a.set_param(101, OscMode::Multisample as u8 as f32);
    let z = rec(0, 127, 1, 127, 60, 0);
    assert_eq!(z.len(), ZONE_FLOATS);
    assert_eq!(a.ms_begin(0, &z, 1, "Grand Piano", 0xabc), 1);
    let text = a.export_patch();
    assert!(
        text.contains("\nAms0=instrument|0000000000000abc|Grand Piano|0|0|-\n"),
        "instrument referenced, never embedded"
    );
    assert!(text.contains("\nAms1=\n"));

    let mut b = BassSynthEngine::new(SR);
    assert!(b.import_patch(&text));
    assert!(b.sample_lib.multi.get(0).is_none());
    let e = b.assets.get("ms0").unwrap();
    assert_eq!((e.state, e.r.name.as_str()), (AssetState::Missing, "Grand Piano"));
    assert!(b
        .asset_report()
        .contains("ms0\tinstrument\t0000000000000abc\tmissing\tGrand Piano\n"));
    b.note_on(48, 1.0);
    let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
    let mut peak = 0.0_f32;
    for _ in 0..40 {
        b.process_block(&mut l, &mut r);
        peak = l.iter().fold(peak, |m, v| m.max(v.abs()));
    }
    assert!(peak > 0.05, "the fallback plays: {peak}");
    // the host finds it and loads it: same hash, the slot is whole again
    b.ms_begin(0, &z, 1, "Grand Piano", 0xabc);
    assert_eq!(b.assets.get("ms0").unwrap().state, AssetState::Loaded);
    assert_eq!(b.export_patch(), text);
}

#[test]
fn switch_to_single_sample_moves_the_last_zone_into_sample_mode() {
    let mut e = BassSynthEngine::new(SR);
    e.set_param(101, OscMode::Multisample as u8 as f32);
    let mut z = rec(0, 127, 1, 127, 62, 0);
    z[12] = LoopMode::Continuous as u8 as f32;
    z[13] = 1000.0;
    z[14] = 3000.0;
    e.ms_begin(0, &z, 1, "Pad", 5);
    assert!(!e.ms_to_single_sample(0), "nothing played yet");
    assert!(e.ms_sample_begin(0, 0, 4000, 2, SR, true));
    assert_eq!(e.ms_sample_data(0, 0, 0, &vec![0.25; 8000]), 4000);
    assert_eq!(e.ms_progress(0), (4000, 4000));
    e.note_on(62, 1.0);
    let (mut l, mut r) = (vec![0.0; 64], vec![0.0; 64]);
    e.process_block(&mut l, &mut r);
    assert_eq!(e.ms_last_zone(0), 0);
    let mut view = [0.0; 10];
    assert_eq!(e.ms_zone_view(0, &mut view), 1);
    assert_eq!(&view[..5], &[0.0, 127.0, 1.0, 127.0, 1.0]);
    let mut wave = [0.0; 8];
    assert!(e.ms_zone_wave(0, 0, &mut wave));
    assert_eq!(wave[1], 0.25);
    assert!(e.ms_to_single_sample(0));
    assert_eq!(e.get_param(101), OscMode::Sample as u8 as f32);
    assert_eq!(e.get_param(102), 4.0);
    assert_eq!(e.get_param(2207), 62.0);
    assert_eq!(e.get_param(2202), crate::osc::SampleLoop::Forward as u8 as f32);
    assert_eq!(e.get_param(2203), 0.25);
    assert_eq!(e.get_param(2204), 0.75);
}

#[test]
fn the_display_is_rectangles_from_the_zone_map_with_the_newest_notes_zone_lit() {
    use crate::multisample::{
        STYLE_BAR, STYLE_BAR_TRACK, STYLE_LIT, STYLE_LOADED, STYLE_WAITING, STYLE_WAVE, VIEW_FLOATS,
    };
    let mut e = BassSynthEngine::new(SR);
    let mut out = vec![0.0; 600 * VIEW_FLOATS];
    assert_eq!(e.ms_view(0, 128.0, 128.0, false, &mut out), 0);
    assert_eq!(e.ms_label(0), ("BUILT-IN BANKS".to_string(), false));
    e.set_param(101, OscMode::Multisample as u8 as f32);
    let mut zones = rec(0, 63, 1, 127, 48, 0);
    zones.extend(rec(64, 127, 1, 127, 72, 1));
    e.ms_begin(0, &zones, 2, "Split", 1);
    assert!(e.ms_sample_begin(0, 0, 4800, 1, SR, false));
    e.ms_sample_data(0, 0, 0, &vec![0.5; 4800]);
    let n = e.ms_view(0, 128.0, 128.0, false, &mut out);
    assert_eq!(n, 2);
    // keys 0..63 over the left half, velocities 1..127 from the bottom up (one pixel gap)
    assert_eq!(&out[..VIEW_FLOATS], &[0.0, 0.0, 63.0, 126.0, STYLE_LOADED]);
    assert_eq!(out[VIEW_FLOATS], 64.0);
    assert_eq!(
        out[VIEW_FLOATS + 4],
        STYLE_WAITING,
        "the second zone's sample has not arrived"
    );
    e.note_on(30, 1.0);
    let (mut l, mut r) = (vec![0.0; 64], vec![0.0; 64]);
    e.process_block(&mut l, &mut r);
    e.ms_view(0, 128.0, 128.0, false, &mut out);
    assert_eq!(out[4], STYLE_LIT);
    let cols = e.ms_view(0, 128.0, 128.0, true, &mut out);
    assert_eq!(cols, 128);
    assert!(out
        .chunks(VIEW_FLOATS)
        .take(cols)
        .all(|c| c[4] == STYLE_WAVE && c[2] == 1.0));
    assert_eq!(e.ms_label(0), ("Split".to_string(), false));

    // an instrument arriving for OSC A: the bar's track and fill come last, the label says so
    let mut msg = Vec::new();
    let payload = crate::transfer::begin_payload(0, 1, 2, 1000, "Next", &rec(0, 127, 1, 127, 60, 0));
    crate::transfer::frame(
        crate::transfer::Header {
            kind: crate::transfer::KIND_BEGIN,
            id: 1,
            seq: 0,
        },
        &payload,
        &mut msg,
    );
    assert_eq!(e.ms_apply(&msg), Ok(false));
    let n = e.ms_view(0, 128.0, 128.0, false, &mut out);
    assert_eq!(
        &out[(n - 2) * VIEW_FLOATS..n * VIEW_FLOATS],
        &[6.0, 122.0, 116.0, 3.0, STYLE_BAR_TRACK, 6.0, 122.0, 0.0, 3.0, STYLE_BAR]
    );
    assert_eq!(e.ms_label(0).0, "loading 0%");
    assert_eq!(e.ms_view(1, 128.0, 128.0, false, &mut out), 0, "OSC B shows no bar");
}

#[test]
fn round_robin_zones_alternate_note_by_note_and_zone_velocity_tracking_applies() {
    let alt = |pos: f32, s: u16| {
        let mut r = rec(0, 127, 1, 127, 60, s);
        r[21] = 2.0;
        r[22] = pos;
        r
    };
    let lib = lib_with(
        &[alt(1.0, 0), alt(2.0, 1)],
        &[(vec![0.1; 4000], SR), (vec![0.2; 4000], SR)],
    );
    let p = params();
    let heard: Vec<f32> = (0..4).map(|_| Run::new(&p, 60, 1.0).take(&p, &lib, 20)[10]).collect();
    for (got, want) in heard.iter().zip([0.1, 0.2, 0.1, 0.2]) {
        assert!(near(*got, want), "{heard:?}");
    }
    let mut z = rec(0, 127, 1, 127, 60, 0);
    z[25] = 100.0;
    let lib = lib_with(&[z], &[(vec![0.8; 4000], SR)]);
    let soft = Run::new(&p, 60, 0.5).take(&p, &lib, 20)[10];
    assert!(near(soft, 0.8 * 0.25), "velocity squared from the zone: {soft}");
}
