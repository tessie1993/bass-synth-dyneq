use crate::audit_tests::render;
use crate::*;

const SR: f32 = 48_000.0;

fn render_preset(preset: usize) -> Vec<f32> {
    let mut eng = BassSynthEngine::new(SR);
    eng.apply_preset(preset);
    eng.note_on(36, 0.9);
    let (mut l, mut r) = render(&mut eng, 28_800);
    eng.note_on(43, 0.7);
    let (l2, r2) = render(&mut eng, 19_200);
    eng.note_off(36);
    eng.note_off(43);
    let (l3, r3) = render(&mut eng, 24_000);
    l.extend(l2);
    l.extend(l3);
    r.extend(r2);
    r.extend(r3);
    l.into_iter().zip(r).flat_map(|(a, b)| [a, b]).collect()
}

#[test]
#[ignore]
fn dump_factory_preset_renders() {
    let Ok(path) = std::env::var("SC_PRESET_DUMP") else {
        return;
    };
    let mut bytes = Vec::new();
    for p in 0..presets::NUM_PRESETS {
        for x in render_preset(p) {
            bytes.extend_from_slice(&x.to_le_bytes());
        }
    }
    std::fs::write(path, bytes).unwrap();
}

use crate::sidechain::{SC_ID_BASE, SC_ID_END, SC_TELE_BASE};

const ON: [u32; 13] = [270, 275, 280, 283, 1440, 1445, 1450, 1455, 1460, 1470, 1480, 2053, 2054];
const OSC_B_ON: u32 = 120;
const OSC_B_LEVEL: u32 = 138;
const OSC_B_ROUTE: u32 = 139;
const ROUTE_NONE: f32 = 5.0;
const SRC_OSC_B: f32 = 3.0;
const SRC_SUB: f32 = 5.0;
const SRC_LFO1: f32 = 36.0;

fn sc(m: u32, f: u32) -> u32 {
    SC_ID_BASE + m * 16 + f
}

fn eng(setup: &[(u32, f32)]) -> BassSynthEngine {
    let mut e = BassSynthEngine::new(SR);
    e.init_patch();
    for id in ON {
        e.set_param(id, 0.0);
    }
    e.set_param(400, 0.0);
    for &(id, v) in setup {
        e.set_param(id, v);
    }
    e
}

fn run(e: &mut BassSynthEngine, frames: usize, block: usize) -> Vec<(f32, f32)> {
    let mut out = Vec::with_capacity(frames);
    let (mut l, mut r) = (vec![0.0_f32; block], vec![0.0_f32; block]);
    let mut left = frames;
    while left > 0 {
        let n = left.min(block);
        e.process_block(&mut l[..n], &mut r[..n]);
        out.extend(l[..n].iter().copied().zip(r[..n].iter().copied()));
        left -= n;
    }
    out
}

fn rms(x: &[(f32, f32)]) -> f32 {
    (x.iter().map(|(a, b)| a * a + b * b).sum::<f32>() / (2 * x.len().max(1)) as f32).sqrt()
}

fn tele(e: &BassSynthEngine) -> Vec<f32> {
    let mut t = vec![0.0; TELEMETRY_LEN];
    e.write_telemetry(&mut t);
    t
}

fn gr_db(e: &BassSynthEngine, m: usize) -> f32 {
    tele(e)[SC_TELE_BASE + 3 * m]
}

fn same(x: &[(f32, f32)], y: &[(f32, f32)]) -> bool {
    x.len() == y.len()
        && x.iter()
            .zip(y)
            .all(|(p, q)| p.0.to_bits() == q.0.to_bits() && p.1.to_bits() == q.1.to_bits())
}

/// Steady OSC A, OSC B unheard (route NONE) and switched on every other segment; returns
/// (rms with B on, rms with B off, lowest GR of module `m` while B is on).
fn gated_b(setup: &[(u32, f32)], m: usize) -> (f32, f32, f32) {
    let mut base = vec![(OSC_B_ON, 0.0), (OSC_B_ROUTE, ROUTE_NONE), (OSC_B_LEVEL, 0.8)];
    base.extend_from_slice(setup);
    let mut e = eng(&base);
    e.note_on(45, 1.0);
    run(&mut e, 4800, 128);
    let (mut on, mut off, mut gr) = (Vec::new(), Vec::new(), 0.0_f32);
    for seg in 0..8 {
        e.set_param(OSC_B_ON, (seg % 2) as f32);
        let o = run(&mut e, 4800, 128);
        if seg % 2 == 1 {
            on.extend_from_slice(&o[2400..]);
            gr = gr.min(gr_db(&e, m));
        } else {
            off.extend_from_slice(&o[2400..]);
        }
    }
    (rms(&on), rms(&off), gr)
}

const COMP: [(u32, f32); 5] = [(1460, 1.0), (1461, -40.0), (1462, 20.0), (1463, 1.0), (1464, 20.0)];

#[test]
fn compressor_on_steady_osc_a_follows_gated_osc_b_key() {
    let mut s = COMP.to_vec();
    let (on0, off0, _) = gated_b(&s, 8);
    assert!(
        (on0 / off0 - 1.0).abs() < 0.02,
        "without a key B changes nothing: {on0} {off0}"
    );
    s.extend([(sc(8, 0), 1.0), (sc(8, 1), SRC_OSC_B)]);
    let (on, off, gr) = gated_b(&s, 8);
    assert!(on < off * 0.4, "B on ducks A: {on} vs {off}");
    assert!(
        off > off0 * 1.5,
        "without B the key is silent so A is not compressed: {off} vs {off0}"
    );
    assert!(gr < -8.0, "GR telemetry {gr}");
}

#[test]
fn key_high_pass_ignores_a_50_hz_key() {
    let gr = |hp: f32| {
        let mut s = COMP.to_vec();
        s.extend([
            (1461, -30.0),
            (160, 1.0),
            (161, 0.0),
            (162, -1.0),
            (163, 0.0),
            (165, 0.0),
        ]);
        s.extend([(sc(8, 0), 1.0), (sc(8, 1), SRC_SUB), (sc(8, 5), hp)]);
        let mut e = eng(&s);
        e.note_on(43, 1.0);
        run(&mut e, 24_000, 128);
        gr_db(&e, 8)
    };
    let (open, hp) = (gr(20.0), gr(400.0));
    assert!(open < -6.0, "49 Hz sub keys the compressor: {open}");
    assert!(hp > -0.5, "HP 400 Hz removes it: {hp}");
}

#[test]
fn listen_outputs_the_filtered_key() {
    let out = |listen: f32, hp: f32| {
        let s = [
            (100, 0.0),
            (OSC_B_ON, 1.0),
            (OSC_B_ROUTE, ROUTE_NONE),
            (283, 1.0),
            (sc(3, 0), 1.0),
            (sc(3, 1), SRC_OSC_B),
            (sc(3, 8), listen),
            (sc(3, 5), hp),
        ];
        let mut e = eng(&s);
        e.note_on(45, 1.0);
        run(&mut e, 9600, 128)[4800..].to_vec()
    };
    let quiet = out(0.0, 20.0);
    let full = out(1.0, 20.0);
    let thin = out(1.0, 2000.0);
    assert!(
        rms(&quiet) < 1e-4,
        "nothing reaches the rack without LISTEN: {}",
        rms(&quiet)
    );
    assert!(rms(&full) > 0.03, "LISTEN plays the key: {}", rms(&full));
    assert!(
        rms(&thin) < rms(&full) * 0.3,
        "the key HP thins what LISTEN plays: {} vs {}",
        rms(&thin),
        rms(&full)
    );
}

#[test]
fn a_muted_oscillator_still_keys() {
    let gr = |enabled: f32| {
        let mut s = COMP.to_vec();
        s.extend([
            (OSC_B_ON, enabled),
            (OSC_B_LEVEL, 0.0),
            (sc(8, 0), 1.0),
            (sc(8, 1), SRC_OSC_B),
            (1461, -30.0),
        ]);
        let mut e = eng(&s);
        e.note_on(45, 1.0);
        run(&mut e, 9600, 128);
        gr_db(&e, 8)
    };
    let (muted, off) = (gr(1.0), gr(0.0));
    assert!(muted < -6.0, "OSC B at level 0 keys: {muted}");
    assert!(off > -0.5, "a disabled OSC B is silent as key: {off}");
}

fn lfo_pump(mode: f32) -> f32 {
    let s = [
        (234, 0.0),
        (233, 2.0),
        (232, 0.0),
        (2054, 1.0),
        (sc(12, 0), mode),
        (sc(12, 1), SRC_LFO1),
    ];
    let mut e = eng(&s);
    e.note_on(45, 1.0);
    run(&mut e, 4800, 128);
    let o = run(&mut e, 48_000, 128);
    let w: Vec<f32> = o.chunks(480).map(rms).collect();
    let (lo, hi) = w.iter().fold((f32::MAX, 0.0_f32), |(a, b), &x| (a.min(x), b.max(x)));
    hi / lo.max(1e-9)
}

#[test]
fn an_lfo_as_key_pumps_without_an_audio_key() {
    let off = lfo_pump(0.0);
    let on = lfo_pump(1.0);
    assert!(off < 1.3, "steady without sidechain: {off}");
    assert!(on > 4.0, "LFO key pumps the utility gain: {on}");
}

#[test]
fn every_source_id_gives_finite_output() {
    for src in 0..=255u32 {
        for (m, mode) in [(8u32, 1.0), (12, 3.0), (2, 1.0)] {
            let s = [
                (ON[m as usize], 1.0),
                (OSC_B_ON, 1.0),
                (160, 1.0),
                (170, 1.0),
                (sc(m, 0), mode),
                (sc(m, 1), src as f32),
                (400, 1.0),
                (2810, src as f32),
            ];
            let mut e = eng(&s);
            e.note_on(45, 1.0);
            let o = run(&mut e, 1024, 128);
            assert!(
                o.iter().all(|(a, b)| a.is_finite() && b.is_finite()),
                "src {src} module {m}"
            );
            assert!(tele(&e)[SC_TELE_BASE..SC_TELE_BASE + 39].iter().all(|x| x.is_finite()));
        }
    }
    for m in 0..13u32 {
        for mode in 1..=3 {
            for src in [0u32, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 36, 60, 100, 200] {
                for target in 0..=2 {
                    let s = [
                        (ON[m as usize], 1.0),
                        (sc(m, 0), mode as f32),
                        (sc(m, 1), src as f32),
                        (sc(m, 7), target as f32),
                        (2058, 0.5),
                    ];
                    let mut e = eng(&s);
                    e.note_on(45, 1.0);
                    let o = run(&mut e, 512, 128);
                    assert!(
                        o.iter().all(|(a, b)| a.is_finite() && b.is_finite()),
                        "module {m} mode {mode} src {src} target {target}"
                    );
                }
            }
        }
    }
}

#[test]
fn multiband_low_key_only_reduces_the_low_band() {
    let s = [
        (280, 1.0),
        (281, 1.0),
        (160, 1.0),
        (161, 0.0),
        (162, -1.0),
        (163, 0.0),
        (165, 0.0),
        (sc(2, 0), 1.0),
        (sc(2, 1), SRC_SUB),
    ];
    let mut e = eng(&s);
    e.note_on(43, 1.0);
    run(&mut e, 24_000, 128);
    let d = e.fx.sc.mb_duck;
    assert!(d[0] < 0.8, "low band ducked: {d:?}");
    assert!(d[1] > 0.97 && d[2] > 0.97, "mid / high untouched: {d:?}");
    assert!(gr_db(&e, 2) < -0.5);
}

#[test]
fn dynamic_eq_band_keyed_from_another_source_reacts_only_to_it() {
    let band = [
        (400, 1.0),
        (500, 1.0),
        (502, 110.0),
        (507, 1.0),
        (508, -12.0),
        (509, -40.0),
        (511, 1.0),
        (512, 20.0),
    ];
    let gr = |src: f32| {
        let mut s = band.to_vec();
        s.extend([(OSC_B_ON, 0.0), (OSC_B_ROUTE, ROUTE_NONE), (2810, src)]);
        let mut e = eng(&s);
        e.note_on(45, 1.0);
        let mut v = [0.0_f32; 4];
        for (seg, g) in v.iter_mut().enumerate() {
            e.set_param(OSC_B_ON, (seg % 2) as f32);
            run(&mut e, 9600, 128);
            *g = e.eq.band_dyn_gain_db[0];
        }
        v
    };
    let own = gr(0.0);
    assert!(
        own.iter().all(|&g| g < -3.0),
        "on its own input OSC A pushes the band: {own:?}"
    );
    let keyed = gr(SRC_OSC_B);
    assert!(
        keyed[0] > -0.5 && keyed[2] > -0.5,
        "keyed from B, A alone does nothing: {keyed:?}"
    );
    assert!(keyed[1] < -3.0 && keyed[3] < -3.0, "B moves the band: {keyed:?}");
}

/// Per-sample gain of utility (module 12) LOOP at 120 BPM, one-beat cycle.
fn loop_gains(smooth: f32) -> Vec<f32> {
    let s = [
        (1, 120.0),
        (2054, 1.0),
        (sc(12, 0), 2.0),
        (sc(12, 10), 2.0),
        (sc(12, 11), 0.0),
        (sc(12, 12), 0.75),
        (sc(12, 14), smooth),
    ];
    let mut e = eng(&s);
    e.note_on(45, 1.0);
    let mut g = Vec::with_capacity(96_000);
    let (mut l, mut r) = ([0.0_f32; 1], [0.0_f32; 1]);
    for _ in 0..96_000 {
        e.process_block(&mut l, &mut r);
        g.push(e.fx.sc.units[12].gain);
    }
    g
}

#[test]
fn loop_minima_sit_on_the_beat_at_120_bpm_and_depth_matches_db() {
    for (smooth, late) in [(0.0, 2usize), (3.0, 2)] {
        let g = loop_gains(smooth);
        for beat in 1..4usize {
            let at = beat * 24_000;
            let (i, v) = g[at - 6000..at + 6000]
                .iter()
                .enumerate()
                .fold((0, f32::MAX), |b, (i, &x)| if x < b.1 { (i, x) } else { b });
            let i = at - 6000 + i;
            assert!(
                i + late >= at && i <= at + late,
                "beat {beat}: minimum at {i}, beat at {at} (smooth {smooth})"
            );
            let db = 20.0 * v.log10();
            if smooth == 0.0 {
                assert!((db + 12.04).abs() < 0.1, "DEPTH 75 % = {db} dB");
            }
        }
    }
    assert!((20.0 * sidechain::depth_floor(0.75).log10() + 12.04).abs() < 0.01);
}

#[test]
fn trigger_fires_exactly_once_per_burst() {
    let s = [
        (1, 120.0),
        (OSC_B_ON, 0.0),
        (OSC_B_ROUTE, ROUTE_NONE),
        (2054, 1.0),
        (sc(12, 0), 3.0),
        (sc(12, 1), SRC_OSC_B),
        (sc(12, 10), 0.0),
    ];
    let mut e = eng(&s);
    e.note_on(45, 1.0);
    let mut fires = 0;
    let mut prev = e.fx.sc.units[12].pos;
    for seg in 0..8 {
        e.set_param(OSC_B_ON, (seg % 2) as f32);
        for _ in 0..(7200 / 16) {
            run(&mut e, 16, 16);
            let p = e.fx.sc.units[12].pos;
            if p < prev {
                fires += 1;
            }
            prev = p;
        }
    }
    assert_eq!(fires, 4);
}

fn busy(block: usize) -> Vec<(f32, f32)> {
    let s = [
        (1, 120.0),
        (OSC_B_ON, 0.0),
        (OSC_B_ROUTE, ROUTE_NONE),
        (234, 0.0),
        (233, 3.0),
        (232, 0.0),
        (1460, 1.0),
        (1461, -30.0),
        (sc(8, 0), 1.0),
        (sc(8, 1), SRC_OSC_B),
        (2054, 1.0),
        (sc(12, 0), 2.0),
        (sc(12, 10), 0.0),
        (283, 1.0),
        (sc(3, 0), 3.0),
        (sc(3, 1), SRC_LFO1),
        (sc(3, 15), -6.0),
        (280, 1.0),
        (sc(2, 0), 1.0),
        (sc(2, 1), 9.0),
        (400, 1.0),
        (500, 1.0),
        (507, 1.0),
        (508, -9.0),
        (509, -30.0),
        (2810, SRC_OSC_B),
    ];
    let mut e = eng(&s);
    e.note_on(45, 1.0);
    let mut out = Vec::new();
    for seg in 0..6 {
        e.set_param(OSC_B_ON, (seg % 2) as f32);
        out.extend(run(&mut e, 128 * 40, block));
    }
    out
}

#[test]
fn sidechain_is_sample_accurate_across_block_sizes() {
    let a = busy(32);
    let b = busy(128);
    let first = a
        .iter()
        .zip(&b)
        .position(|(x, y)| x.0.to_bits() != y.0.to_bits() || x.1.to_bits() != y.1.to_bits());
    assert_eq!(first, None, "32- and 128-frame blocks differ");
}

/// Every field but MODE of every module moved away from its default.
fn scramble_but_off(e: &mut BassSynthEngine) {
    for m in 0..13u32 {
        for (f, v) in [
            (1, 3.0),
            (2, 0.5),
            (3, 40.0),
            (4, 700.0),
            (5, 300.0),
            (6, 3000.0),
            (7, 1.0),
            (8, 1.0),
            (9, 6.0),
            (10, 4.0),
            (11, 2.0),
            (12, 0.3),
            (13, 0.9),
            (14, 9.0),
            (15, -40.0),
        ] {
            e.set_param(sc(m, f), v);
        }
    }
}

#[test]
fn mode_off_is_bit_identical_for_every_module() {
    for m in 0..13usize {
        let s = [(ON[m], 1.0), (OSC_B_ON, 1.0), (2058, 0.4)];
        let mut a = eng(&s);
        let mut b = eng(&s);
        scramble_but_off(&mut b);
        a.note_on(45, 1.0);
        b.note_on(45, 1.0);
        assert!(same(&run(&mut a, 9600, 128), &run(&mut b, 9600, 128)), "module {m}");
    }
}

#[test]
fn mode_off_is_bit_identical_for_every_factory_preset() {
    for p in 0..presets::NUM_PRESETS {
        if presets::load_preset(p)
            .params
            .iter()
            .any(|&(id, v)| (2600..2808).contains(&id) && (id - 2600) % 16 == 0 && v > 0.0)
        {
            continue;
        }
        let mut a = BassSynthEngine::new(SR);
        a.apply_preset(p);
        let mut b = BassSynthEngine::new(SR);
        b.apply_preset(p);
        scramble_but_off(&mut b);
        a.note_on(36, 0.9);
        b.note_on(36, 0.9);
        assert!(same(&run(&mut a, 12_000, 128), &run(&mut b, 12_000, 128)), "preset {p}");
    }
}

#[test]
fn sidechain_params_survive_a_patch_round_trip() {
    let mut e = eng(&[]);
    let mut k = 7u32;
    for id in SC_ID_BASE..=SC_ID_END {
        k = k.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        let t = (k >> 8) as f32 / (1u32 << 24) as f32;
        e.set_param(id, -100.0 + 300.0 * t);
    }
    let text = e.export_patch();
    let mut f = BassSynthEngine::new(SR);
    assert!(f.import_patch(&text));
    for id in SC_ID_BASE..=SC_ID_END {
        assert_eq!(e.get_param(id), f.get_param(id), "id {id}");
    }
    assert_eq!(f.export_patch(), text);
    let mut g = BassSynthEngine::new(SR);
    g.set_param(sc(4, 0), 2.0);
    assert!(g.import_patch(&eng(&[]).export_patch()));
    assert_eq!(g.get_param(sc(4, 0)), 0.0, "a patch with sidechain off turns it off");
}

#[test]
fn sidechain_params_are_matrix_destinations() {
    for m in 0..13u32 {
        for f in [2u32, 3, 4, 5, 6, 9, 12, 13, 14, 15] {
            assert!(crate::modulation::is_mod_dest(sc(m, f)), "{}", sc(m, f));
        }
        for f in [0u32, 1, 7, 8, 10, 11] {
            assert!(!crate::modulation::is_mod_dest(sc(m, f)), "{}", sc(m, f));
        }
    }
    let s = [(10, 1.0), (2054, 1.0), (sc(12, 0), 2.0), (sc(12, 12), 0.0)];
    let mut e = eng(&s);
    for (id, v) in [(800, 8.0), (801, sc(12, 12) as f32), (802, 1.0), (803, 0.0)] {
        e.set_param(id, v);
    }
    e.note_on(45, 1.0);
    let mut lo = 0.0_f32;
    for _ in 0..200 {
        run(&mut e, 128, 128);
        lo = lo.min(gr_db(&e, 12));
    }
    assert!(lo < -12.0, "a macro on DEPTH opens the loop curve: {lo}");
}

fn onset(x: &[(f32, f32)]) -> usize {
    x.iter()
        .position(|(a, b)| a.abs().max(b.abs()) > 1e-4)
        .unwrap_or(x.len())
}

#[test]
fn reverb_pre_delay_follows_the_tempo() {
    let rev = |sync: f32, div: f32, ms: f32| {
        let s = [
            (1, 120.0),
            (1455, 1.0),
            (1459, 1.0),
            (2112, ms),
            (2150, sync),
            (2151, div),
        ];
        let mut e = eng(&s);
        e.note_on(45, 1.0);
        run(&mut e, 40_000, 128)
    };
    assert!(
        same(&rev(1.0, 8.0, 0.0), &rev(0.0, 8.0, 250.0)),
        "1/8 at 120 BPM = 250 ms"
    );
    let beat = onset(&rev(1.0, 11.0, 0.0));
    assert!(
        (24_000..27_000).contains(&beat),
        "1/4 at 120 BPM starts after 500 ms: {beat}"
    );
}

#[test]
fn synced_mod_rates_lock_to_the_clock_and_swing() {
    assert!((fx::synced_phase(0.5, 14.0, 0.0) - 0.25).abs() < 1e-6);
    assert!((fx::synced_phase(2.75, 14.0, 0.0) - 0.375).abs() < 1e-6);
    assert!(
        (fx::synced_phase(1.5, 14.0, 1.0) - 0.5).abs() < 1e-6,
        "swing stretches the first cycle of a pair to 1.5x"
    );
    assert!(
        (fx::synced_phase(3.5, 14.0, 1.0) - 0.5).abs() < 1e-6,
        "and squeezes the second to 0.5x"
    );
    let ch = |sync: f32, swing: f32, block: usize| {
        let s = [
            (1, 120.0),
            (1440, 1.0),
            (1442, 1.0),
            (1443, 1.0),
            (2152, sync),
            (2153, 11.0),
            (2158, swing),
        ];
        let mut e = eng(&s);
        e.note_on(45, 1.0);
        run(&mut e, 48_000, block)
    };
    let a = ch(1.0, 0.0, 128);
    assert!(!same(&a, &ch(0.0, 0.0, 128)));
    assert!(!same(&a, &ch(1.0, 0.6, 128)));
    assert!(same(&ch(1.0, 0.6, 32), &ch(1.0, 0.6, 128)));
}

#[test]
fn key_tracking_moves_the_fx_filter_and_distortion_filter() {
    let level = |setup: &[(u32, f32)], note: u8| {
        let mut e = eng(setup);
        e.note_on(note, 1.0);
        rms(&run(&mut e, 24_000, 128)[4800..])
    };
    let flt = |kt: f32| vec![(2053, 1.0), (2126, 0.0), (2127, 300.0), (2162, kt)];
    let dst = |kt: f32| {
        vec![
            (270, 1.0),
            (272, 0.0),
            (273, 1.0),
            (274, 20.0),
            (2070, 1.0),
            (2071, 0.0),
            (2072, 300.0),
            (2161, kt),
        ]
    };
    for (name, off, on) in [("fx filter", flt(0.0), flt(1.0)), ("dist filter", dst(0.0), dst(1.0))] {
        let hi = level(&on, 84) / level(&off, 84);
        let ref_note = level(&on, 48) / level(&off, 48);
        assert!(hi > 1.3, "{name}: high note opens the filter: {hi}");
        assert!((ref_note - 1.0).abs() < 1e-4, "{name}: C3 is the reference: {ref_note}");
    }
}

#[test]
fn compensated_compressor_mix_restores_level() {
    let lvl = |comp: f32| {
        let s = [(1460, 1.0), (1461, -30.0), (1462, 4.0), (2163, comp)];
        let mut e = eng(&s);
        e.note_on(45, 1.0);
        rms(&run(&mut e, 24_000, 128)[4800..])
    };
    let gain_db = 20.0 * (lvl(1.0) / lvl(0.0)).log10();
    assert!(
        (gain_db - 11.25).abs() < 0.5,
        "auto makeup -thr * (1 - 1/ratio) / 2: {gain_db}"
    );
}

#[test]
fn bypass_all_on_a_bus_silences_its_modules() {
    let s = [(270, 1.0), (272, 1.0), (273, 1.0), (1455, 1.0), (1459, 0.6)];
    let mut a = eng(&s);
    a.set_param(2164, 1.0);
    let mut b = eng(&[]);
    a.note_on(45, 1.0);
    b.note_on(45, 1.0);
    let y = run(&mut b, 24_000, 128);
    assert!(
        same(&run(&mut a, 24_000, 128), &y),
        "a bypassed MAIN rack is the dry synth"
    );
    let mut c = eng(&s);
    c.set_param(2165, 1.0);
    c.note_on(45, 1.0);
    assert!(
        !same(&run(&mut c, 24_000, 128), &y),
        "bypassing BUS 1 leaves MAIN running"
    );
}

/// The owner's tutorial: an envelope with a negative amount on an EQ band gain placed after a
/// reverb on BUS 1.
#[test]
fn envelope_ducks_an_eq_band_after_the_reverb_on_bus_1() {
    let build = |amount: f32| {
        let mut s = vec![
            (1455, 1.0),
            (1459, 0.7),
            (1470, 1.0),
            (1473, 0.0),
            (1474, 800.0),
            (2039, 1.0),
            (2041, 1.0),
            (2058, 1.0),
        ];
        s.extend([(210, 0.5), (211, 0.0), (212, 300.0), (213, 0.0), (214, 200.0)]);
        let order = [7.0, 9.0, 8.0, 0.0, 4.0, 5.0, 6.0, 1.0, 2.0, 10.0, 3.0, 11.0, 12.0];
        for (i, m) in order.into_iter().enumerate() {
            s.push((if i < 11 { 1400 + i as u32 } else { 2048 + i as u32 - 11 }, m));
        }
        let mut e = eng(&s);
        for (id, v) in [(800, 2.0), (801, 1473.0), (802, amount), (803, 0.0)] {
            e.set_param(id, v);
        }
        e
    };
    let mut e = build(-1.0);
    assert_eq!(e.get_param(801), 1473.0, "FX EQ mid gain is a matrix destination");
    e.note_on(45, 1.0);
    let mut gains = Vec::new();
    let mut out = Vec::new();
    for _ in 0..150 {
        out.extend(run(&mut e, 128, 128));
        gains.push(e.fx_eff.ext[fx::X_EQ + 3]);
    }
    let lo = gains.iter().cloned().fold(f32::MAX, f32::min);
    assert!(lo < -12.0, "the envelope pulls the band down at its peak: {lo}");
    assert!(
        *gains.last().unwrap() > lo + 6.0,
        "and lets it back up as it decays: {:?}",
        gains.last()
    );
    let mut f = build(0.0);
    f.note_on(45, 1.0);
    assert!(
        !same(&out, &run(&mut f, 150 * 128, 128)),
        "the duck is audible in the bus 1 output"
    );
}
