use super::inst_drumkit::*;
use super::pool::SamplePool;
use crate::sidechain::NUM_TRACK_TAPS;

const SR: f32 = 48_000.0;

fn pool_with(data: &[f32]) -> (SamplePool, i32) {
    let mut p = SamplePool::new();
    let id = p.alloc(data.len(), 1, SR);
    p.write(id as usize, 0, 0, data);
    (p, id)
}

fn dc(n: usize) -> (SamplePool, i32) {
    pool_with(&vec![0.5; n])
}

fn run(k: &mut DrumKit, pool: &SamplePool, n: usize) -> Vec<(f32, f32)> {
    let taps = [[0.0; 2]; NUM_TRACK_TAPS];
    (0..n).map(|_| k.render(pool, &taps, 120.0, 0.0)).collect()
}

fn peak(v: &[(f32, f32)]) -> f32 {
    v.iter().fold(0.0, |m, x| m.max(x.0.abs()).max(x.1.abs()))
}

#[test]
fn defaults_match_the_contract() {
    let k = DrumKit::new(SR);
    assert_eq!(k.pads.len(), 128);
    assert_eq!(k.pad_get(36, pf::PLAY_NOTE), 60.0);
    assert_eq!(k.pad_get(36, pf::CHOKE), 0.0);
    assert_eq!(k.pad_get(36, pf::LAYERS), 0.0);
    assert_eq!(k.layer_get(36, 0, lf::HOLD), HOLD_INF);
    assert_eq!(k.layer_get(36, 0, lf::LENGTH), 1.0);
    assert_eq!(k.layer_get(36, 0, lf::FREQ), 20_000.0);
    assert_eq!(k.get(kf::BANK), DEFAULT_BANK as f32);
    assert_eq!(k.get(kf::PAD), 36.0);
}

#[test]
fn setters_clamp_and_getters_read_back() {
    let mut k = DrumKit::new(SR);
    assert!(k.layer_set(40, 0, lf::GAIN, 99.0));
    assert_eq!(k.layer_get(40, 0, lf::GAIN), 24.0);
    assert!(k.layer_set(40, 0, lf::FX, 4.6));
    assert_eq!(k.layer_get(40, 0, lf::FX), 5.0);
    assert!(!k.layer_set(40, 2, lf::GAIN, 0.0), "layers are added in order");
    assert!(k.layer_set(40, 1, lf::DETUNE, -80.0));
    assert_eq!(k.layer_get(40, 1, lf::DETUNE), -50.0);
    assert_eq!(k.pad_get(40, pf::LAYERS), 2.0);
    assert!(k.pad_set(40, pf::CHOKE, 30.0));
    assert_eq!(k.pad_get(40, pf::CHOKE), 16.0);
    assert!(!k.pad_set(40, pf::LAYERS, 1.0), "read-only");
    assert!(!k.layer_set(40, 0, lf::GAIN, f32::NAN));
    assert!(!k.set(7, 1.0));
    assert!(k.set(kf::VOLUME, -100.0));
    assert_eq!(k.get(kf::VOLUME), -70.0);
}

#[test]
fn a_hit_plays_the_sample_and_ends() {
    let (pool, id) = dc(4800);
    let mut k = DrumKit::new(SR);
    k.assign(36, 0, id);
    k.note_on(36, 1.0, &pool);
    let o = run(&mut k, &pool, 6000);
    assert!(peak(&o[100..4000]) > 0.4);
    assert_eq!(peak(&o[4900..]), 0.0);
    assert_eq!(k.active_voices(), 0);
}

#[test]
fn empty_pads_and_unknown_notes_are_silent() {
    let (pool, _) = dc(4800);
    let mut k = DrumKit::new(SR);
    k.note_on(36, 1.0, &pool);
    k.note_on(127, 1.0, &pool);
    assert_eq!(peak(&run(&mut k, &pool, 200)), 0.0);
}

#[test]
fn play_note_and_transpose_change_speed() {
    let (pool, id) = dc(4800);
    let mut k = DrumKit::new(SR);
    k.assign(36, 0, id);
    k.pad_set(36, pf::PLAY_NOTE, 72.0);
    k.note_on(36, 1.0, &pool);
    let o = run(&mut k, &pool, 4800);
    assert!(peak(&o[2500..]) == 0.0, "an octave up ends in half the time");
    k.pad_set(36, pf::PLAY_NOTE, 60.0);
    k.layer_set(36, 0, lf::TRANSPOSE, -12.0);
    k.note_on(36, 1.0, &pool);
    let o = run(&mut k, &pool, 9000);
    assert!(peak(&o[8000..9000]) > 0.1);
}

#[test]
fn velocity_scales_volume_by_amount() {
    let (pool, id) = dc(4800);
    let level = |vv: f32, vel: f32| {
        let mut k = DrumKit::new(SR);
        k.assign(36, 0, id);
        k.layer_set(36, 0, lf::VEL_VOL, vv);
        k.note_on(36, vel, &pool);
        peak(&run(&mut k, &pool, 1000))
    };
    assert!((level(1.0, 0.5) / level(1.0, 1.0) - 0.5).abs() < 0.02);
    assert!((level(0.0, 0.2) - level(0.0, 1.0)).abs() < 1e-4);
}

#[test]
fn choke_group_silences_other_pads_quickly() {
    let (pool, id) = dc(48_000);
    let mut k = DrumKit::new(SR);
    k.assign(42, 0, id);
    k.assign(46, 0, id);
    k.pad_set(42, pf::CHOKE, 1.0);
    k.pad_set(46, pf::CHOKE, 1.0);
    k.note_on(46, 1.0, &pool);
    run(&mut k, &pool, 1000);
    k.note_on(42, 1.0, &pool);
    run(&mut k, &pool, 1000);
    assert_eq!(k.active_voices(), 1);
}

#[test]
fn pads_without_a_group_do_not_choke() {
    let (pool, id) = dc(48_000);
    let mut k = DrumKit::new(SR);
    k.assign(36, 0, id);
    k.assign(38, 0, id);
    k.note_on(36, 1.0, &pool);
    k.note_on(38, 1.0, &pool);
    run(&mut k, &pool, 1000);
    assert_eq!(k.active_voices(), 2);
}

#[test]
fn gate_mode_releases_on_note_off_and_trigger_ignores_it() {
    let (pool, id) = dc(96_000);
    let mut k = DrumKit::new(SR);
    k.assign(36, 0, id);
    k.layer_set(36, 0, lf::GATE, 1.0);
    k.layer_set(36, 0, lf::DECAY, 0.01);
    k.assign(37, 0, id);
    k.note_on(36, 1.0, &pool);
    k.note_on(37, 1.0, &pool);
    run(&mut k, &pool, 1000);
    k.note_off(36);
    k.note_off(37);
    run(&mut k, &pool, 4800);
    assert_eq!(k.active_voices(), 1);
}

#[test]
fn hold_then_decay_in_trigger_mode() {
    let (pool, id) = dc(96_000);
    let mut k = DrumKit::new(SR);
    k.assign(36, 0, id);
    k.layer_set(36, 0, lf::HOLD, 0.05);
    k.layer_set(36, 0, lf::DECAY, 0.02);
    k.note_on(36, 1.0, &pool);
    let o = run(&mut k, &pool, 9600);
    assert!(peak(&o[1000..2000]) > 0.4);
    assert_eq!(k.active_voices(), 0);
}

#[test]
fn layers_all_trigger() {
    let (pool, id) = dc(48_000);
    let mut k = DrumKit::new(SR);
    k.assign(36, 0, id);
    k.assign(36, 1, id);
    k.assign(36, 2, id);
    k.note_on(36, 1.0, &pool);
    assert_eq!(k.active_voices(), 3);
    let o = run(&mut k, &pool, 500);
    assert!(peak(&o[200..]) > 1.4);
    assert!(k.layer_remove(36, 1));
    assert_eq!(k.pad_get(36, pf::LAYERS), 2.0);
}

#[test]
fn mute_and_solo() {
    let (pool, id) = dc(48_000);
    let mut k = DrumKit::new(SR);
    k.assign(36, 0, id);
    k.assign(38, 0, id);
    k.pad_set(36, pf::MUTE, 1.0);
    k.note_on(36, 1.0, &pool);
    let o = run(&mut k, &pool, 4000);
    assert!(peak(&o[3000..]) < 1e-3);
    k.pad_set(36, pf::MUTE, 0.0);
    k.pad_set(38, pf::SOLO, 1.0);
    k.panic();
    k.note_on(36, 1.0, &pool);
    let o = run(&mut k, &pool, 4000);
    assert!(peak(&o[3000..]) < 1e-3);
    k.note_on(38, 1.0, &pool);
    let o = run(&mut k, &pool, 4000);
    assert!(peak(&o[3000..]) > 0.3);
}

#[test]
fn pan_and_volume_shape_the_pad() {
    let (pool, id) = dc(48_000);
    let mut k = DrumKit::new(SR);
    k.assign(36, 0, id);
    k.pad_set(36, pf::PAN, -1.0);
    k.pad_set(36, pf::VOLUME, -6.0);
    k.note_on(36, 1.0, &pool);
    let o = run(&mut k, &pool, 2000);
    assert!(o[1500].1.abs() < 1e-4);
    assert!((o[1500].0 - 0.5 * db_to_lin(-6.0)).abs() < 0.01);
}

#[test]
fn kit_volume_scales_the_output() {
    let (pool, id) = dc(48_000);
    let mut k = DrumKit::new(SR);
    k.assign(36, 0, id);
    k.set(kf::VOLUME, -70.0);
    k.note_on(36, 1.0, &pool);
    assert_eq!(peak(&run(&mut k, &pool, 2000)), 0.0);
}

#[test]
fn every_playback_effect_renders_finite_sound() {
    let data: Vec<f32> = (0..24_000).map(|i| 0.5 * (i as f32 * 0.02).sin()).collect();
    let (pool, id) = pool_with(&data);
    for fxk in 0..=9u8 {
        let mut k = DrumKit::new(SR);
        k.assign(36, 0, id);
        k.layer_set(36, 0, lf::FX, fxk as f32);
        k.layer_set(36, 0, lf::FX1, 0.8);
        k.layer_set(36, 0, lf::FX2, 0.3);
        k.note_on(36, 1.0, &pool);
        let o = run(&mut k, &pool, 12_000);
        assert!(o.iter().all(|x| x.0.is_finite() && x.1.is_finite()), "effect {fxk}");
        assert!(peak(&o) > 0.01, "effect {fxk}");
    }
}

#[test]
fn stretch_makes_the_hit_longer() {
    let (pool, id) = dc(4800);
    let mut k = DrumKit::new(SR);
    k.assign(36, 0, id);
    k.layer_set(36, 0, lf::FX, fx::STRETCH as f32);
    k.layer_set(36, 0, lf::FX1, 0.75);
    k.note_on(36, 1.0, &pool);
    let o = run(&mut k, &pool, 12_000);
    assert!(peak(&o[6000..8000]) > 0.1);
}

#[test]
fn loop_effect_keeps_playing_past_the_end() {
    let (pool, id) = dc(4800);
    let mut k = DrumKit::new(SR);
    k.assign(36, 0, id);
    k.layer_set(36, 0, lf::FX, fx::LOOP as f32);
    k.layer_set(36, 0, lf::FX1, 0.5);
    k.layer_set(36, 0, lf::FX2, 0.5);
    k.note_on(36, 1.0, &pool);
    let o = run(&mut k, &pool, 20_000);
    assert!(peak(&o[15_000..]) > 0.1);
}

#[test]
fn filter_types_attenuate() {
    let data: Vec<f32> = (0..48_000).map(|i| if i % 2 == 0 { 0.5 } else { -0.5 }).collect();
    let (pool, id) = pool_with(&data);
    for ty in 0..3 {
        let mut k = DrumKit::new(SR);
        k.assign(36, 0, id);
        k.layer_set(36, 0, lf::FILTER_ON, 1.0);
        k.layer_set(36, 0, lf::FILTER_TYPE, ty as f32);
        k.layer_set(36, 0, lf::FREQ, if ty == 2 { 20_000.0 } else { 200.0 });
        k.note_on(36, 1.0, &pool);
        let o = run(&mut k, &pool, 4000);
        if ty < 2 {
            assert!(peak(&o[2000..]) < 0.05, "low-pass {ty}");
        } else {
            assert!(peak(&o[2000..]) > 0.1, "high-pass passes the top");
        }
    }
}

#[test]
fn velocity_modulates_the_filter() {
    let data: Vec<f32> = (0..48_000)
        .map(|i| 0.5 * (i as f32 * core::f32::consts::TAU / 8.0).sin())
        .collect();
    let (pool, id) = pool_with(&data);
    let level = |amt: f32| {
        let mut k = DrumKit::new(SR);
        k.assign(36, 0, id);
        k.layer_set(36, 0, lf::FILTER_ON, 1.0);
        k.layer_set(36, 0, lf::FREQ, 300.0);
        k.layer_set(36, 0, lf::MOD_DEST, md::FILTER as f32);
        k.layer_set(36, 0, lf::MOD_AMT, amt);
        k.note_on(36, 1.0, &pool);
        peak(&run(&mut k, &pool, 4000)[2000..])
    };
    assert!(level(1.0) > level(0.0) * 2.0);
}

#[test]
fn swap_copy_clear() {
    let (_, id) = dc(100);
    let mut k = DrumKit::new(SR);
    k.assign(36, 0, id);
    k.set_name(36, "KICK");
    k.pad_set(36, pf::VOLUME, -3.0);
    assert!(k.swap(36, 50));
    assert_eq!(k.name(50), "KICK");
    assert_eq!(k.pad_get(36, pf::USED), 0.0);
    assert!(k.copy(50, 51));
    assert_eq!(k.pad_get(51, pf::VOLUME), -3.0);
    assert_eq!(k.layer_get(51, 0, lf::SAMPLE), id as f32);
    assert!(k.clear(50));
    assert_eq!(k.pads[50], Pad::default());
    assert_eq!(k.pads_used().collect::<Vec<_>>(), vec![51]);
}

#[test]
fn fill_puts_samples_upward() {
    let mut k = DrumKit::new(SR);
    assert_eq!(k.fill(126, &[3, 4, 5]), 2);
    assert_eq!(k.layer_get(126, 0, lf::SAMPLE), 3.0);
    assert_eq!(k.layer_get(127, 0, lf::SAMPLE), 4.0);
}

#[test]
fn inserts_are_limited_to_eight_pads() {
    let mut k = DrumKit::new(SR);
    for p in 0..MAX_INSERTS {
        assert_eq!(k.fx_set(NUM_RETURNS + p, 1455, 1.0), 1);
    }
    assert_eq!(k.fx_set(NUM_RETURNS + 100, 1455, 1.0), -5);
    assert!(k.fx_clear(NUM_RETURNS + 3));
    assert_eq!(k.fx_set(NUM_RETURNS + 100, 1455, 1.0), 1);
    assert_eq!(k.pad_get(100, pf::HAS_INSERT), 1.0);
    assert_eq!(k.pad_get(3, pf::HAS_INSERT), 0.0);
    assert_eq!(k.fx_get(NUM_RETURNS + 100, 1455), 1.0);
}

#[test]
fn insert_and_return_chains_process_the_pad() {
    let (pool, id) = dc(48_000);
    let mut k = DrumKit::new(SR);
    k.assign(36, 0, id);
    k.fx_set(NUM_RETURNS + 36, 1455, 1.0);
    k.fx_set(NUM_RETURNS + 36, 1459, 1.0);
    k.note_on(36, 1.0, &pool);
    let a = run(&mut k, &pool, 4000);
    assert!(a.iter().all(|x| x.0.is_finite()));
    let mut k = DrumKit::new(SR);
    k.assign(36, 0, id);
    k.set(kf::RETURNS, 1.0);
    k.fx_set(0, 1455, 1.0);
    k.fx_set(0, 1459, 1.0);
    k.pad_set(36, pf::SEND_A, 1.0);
    k.pad_set(36, pf::VOLUME, -70.0);
    k.note_on(36, 1.0, &pool);
    let o = run(&mut k, &pool, 24_000);
    assert!(peak(&o) > 1e-3, "the return carries the send");
}

#[test]
fn macros_map_targets_between_min_and_max() {
    let mut k = DrumKit::new(SR);
    k.assign(36, 0, 0);
    let i = k.map_macro(Mapping {
        macro_i: 2,
        scope: 0,
        pad: 36,
        layer: 0,
        field: lf::FREQ,
        min: 100.0,
        max: 1100.0,
    });
    assert_eq!(i, 0);
    assert!(
        k.map_macro(Mapping {
            macro_i: 2,
            scope: 1,
            pad: 36,
            layer: 0,
            field: pf::PAN,
            min: -1.0,
            max: 1.0
        }) >= 0
    );
    assert!(
        k.map_macro(Mapping {
            macro_i: 9,
            scope: 0,
            pad: 36,
            layer: 0,
            field: lf::FREQ,
            min: 0.0,
            max: 1.0
        }) < 0
    );
    k.set(kf::MACRO0 + 2, 0.5);
    assert!((k.layer_get(36, 0, lf::FREQ) - 600.0).abs() < 1e-3);
    assert!(k.pad_get(36, pf::PAN).abs() < 1e-6);
    assert!(k.unmap_macro(0));
    assert_eq!(k.mappings.len(), 1);
}

#[test]
fn voice_stealing_keeps_the_count_bounded() {
    let (pool, id) = dc(96_000);
    let mut k = DrumKit::new(SR);
    k.assign(36, 0, id);
    for _ in 0..40 {
        k.note_on(36, 1.0, &pool);
    }
    assert!(k.active_voices() <= KIT_VOICES + 4);
    let o = run(&mut k, &pool, 1000);
    assert!(o.iter().all(|x| x.0.is_finite()));
}

#[test]
fn activity_lights_hit_pads() {
    let (pool, id) = dc(4800);
    let mut k = DrumKit::new(SR);
    k.assign(36, 0, id);
    k.note_on(36, 0.8, &pool);
    let mut a = [0.0; 128];
    k.activity(&mut a);
    assert!(a[36] >= 0.8 - 1e-6);
    assert_eq!(a[37], 0.0);
}

#[test]
fn fx_display_ranges() {
    assert!((fx_display(fx::STRETCH, 0, 0.5) - 1.0).abs() < 1e-6);
    assert!((fx_display(fx::SUB, 1, 0.0) - 30.0).abs() < 1e-6);
    assert!((fx_display(fx::SUB, 1, 1.0) - 120.0).abs() < 1e-3);
    assert!((fx_display(fx::PITCH_ENV, 0, 1.0) - 48.0).abs() < 1e-4);
}

#[test]
fn clone_keeps_pads_chains_and_macros() {
    let mut k = DrumKit::new(SR);
    k.assign(36, 0, 1);
    k.fx_set(NUM_RETURNS + 36, 1455, 1.0);
    k.fx_set(1, 1455, 1.0);
    k.map_macro(Mapping {
        macro_i: 0,
        scope: 2,
        pad: 0,
        layer: 0,
        field: kf::VOLUME,
        min: -10.0,
        max: 0.0,
    });
    let c = k.clone();
    assert_eq!(c.pads, k.pads);
    assert_eq!(c.fx_get(NUM_RETURNS + 36, 1455), 1.0);
    assert_eq!(c.fx_get(1, 1455), 1.0);
    assert_eq!(c.mappings, k.mappings);
}
