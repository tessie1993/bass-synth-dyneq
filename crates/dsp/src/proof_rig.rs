//! Shared rig for the feature proof tests: a patch with every section switched on, rig variants
//! for the modes a section can be in, a short performance and a few measurements.

use crate::arp::{ArpStep, PatLaneStep, PatNote, STEP_ON};
use crate::clip::ClipNote;
use crate::factory_fx::FX_ON_IDS;
use crate::modulation::{lfo_param_id, mod_slot_param_id, LfoGraph, LFO_GRAPH_BLOB_LEN};
use crate::param_meta::{Kind, ParamMeta};
use crate::sidechain::{F_AMOUNT, F_MODE, F_SRC, F_TARGET, SC_ID_BASE, SC_MODULES, SC_STRIDE};
use crate::BassSynthEngine;

pub const SR: f32 = 48_000.0;
const BLOCK: usize = 240;

pub const SRC_ENV2: u32 = 2;
pub const SRC_ENV3: u32 = 3;
pub const SRC_VELOCITY: u32 = 12;
pub const SRC_NOTE: u32 = 13;
pub const SRC_ENV4: u32 = 14;
pub const SRC_MOD_WHEEL: u32 = 25;
pub const SRC_AFTERTOUCH: u32 = 26;
pub const SRC_FIXED: u32 = 34;

pub fn lfo_src(l: usize) -> u32 {
    if l < 4 {
        4 + l as u32
    } else {
        15 + (l as u32 - 4)
    }
}

pub fn macro_src(m: usize) -> u32 {
    if m < 4 {
        8 + m as u32
    } else {
        21 + (m as u32 - 4)
    }
}

pub fn fresh() -> BassSynthEngine {
    let mut e = BassSynthEngine::new(SR);
    e.init_patch();
    e
}

pub fn set_all(e: &mut BassSynthEngine, pairs: &[(u32, f32)]) {
    for &(id, v) in pairs {
        e.set_param(id, v);
    }
}

pub fn row(e: &mut BassSynthEngine, slot: usize, src: u32, dest: u32, amount: f32, bipolar: bool) {
    let b = mod_slot_param_id(slot, 0);
    e.set_param(b, src as f32);
    e.set_param(b + 1, dest as f32);
    e.set_param(b + 2, amount);
    e.set_param(b + 3, if bipolar { 1.0 } else { 0.0 });
}

/// Appends `samples` frames to `out`, interleaved left, right.
pub fn render(e: &mut BassSynthEngine, samples: usize, out: &mut Vec<f32>) {
    let (mut l, mut r) = ([0.0_f32; BLOCK], [0.0_f32; BLOCK]);
    let mut left = samples;
    while left > 0 {
        let n = left.min(BLOCK);
        e.process_block(&mut l[..n], &mut r[..n]);
        for i in 0..n {
            out.push(l[i]);
            out.push(r[i]);
        }
        left -= n;
    }
}

pub fn take(e: &mut BassSynthEngine, samples: usize) -> Vec<f32> {
    let mut out = Vec::with_capacity(samples * 2);
    render(e, samples, &mut out);
    out
}

pub fn left(buf: &[f32]) -> Vec<f32> {
    buf.iter().step_by(2).copied().collect()
}

pub fn right(buf: &[f32]) -> Vec<f32> {
    buf.iter().skip(1).step_by(2).copied().collect()
}

pub fn peak(buf: &[f32]) -> f32 {
    buf.iter().fold(0.0_f32, |m, v| m.max(v.abs()))
}

pub fn rms(buf: &[f32]) -> f32 {
    (buf.iter().map(|v| v * v).sum::<f32>() / buf.len().max(1) as f32).sqrt()
}

pub fn all_finite(buf: &[f32]) -> bool {
    buf.iter().all(|v| v.is_finite())
}

pub fn max_diff(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| (x - y).abs()).fold(0.0_f32, f32::max)
}

/// Peak per `win` samples.
pub fn envelope(x: &[f32], win: usize) -> Vec<f32> {
    x.chunks(win).map(peak).collect()
}

/// Fundamental by autocorrelation, searched within a factor 1.4 of `expect_hz`.
pub fn f0_near(x: &[f32], expect_hz: f32) -> f32 {
    let lo = ((SR / (expect_hz * 1.4)).floor() as usize).max(2);
    let hi = (SR / (expect_hz / 1.4)).ceil() as usize;
    let n = x.len().saturating_sub(hi + 2);
    let ac = |lag: usize| -> f32 { (0..n).map(|i| x[i] * x[i + lag]).sum() };
    let vals: Vec<f32> = (lo - 1..=hi + 1).map(ac).collect();
    let mut best = 1;
    for i in 1..vals.len() - 1 {
        if vals[i] > vals[best] {
            best = i;
        }
    }
    let (a, b, c) = (vals[best - 1], vals[best], vals[best + 1]);
    let den = a - 2.0 * b + c;
    let off = if den.abs() > 1e-12 { 0.5 * (a - c) / den } else { 0.0 };
    SR / ((lo - 1 + best) as f32 + off)
}

pub fn cents(measured: f32, expect: f32) -> f32 {
    1200.0 * (measured / expect).log2()
}

/// Amplitude of the `hz` component.
pub fn tone_amp(x: &[f32], hz: f32) -> f32 {
    let w = std::f64::consts::TAU * hz as f64 / SR as f64;
    let (mut re, mut im) = (0.0_f64, 0.0_f64);
    for (i, &s) in x.iter().enumerate() {
        let p = w * i as f64;
        re += s as f64 * p.cos();
        im += s as f64 * p.sin();
    }
    (2.0 * (re * re + im * im).sqrt() / x.len().max(1) as f64) as f32
}

/// Amplitudes of the first `n` harmonics of `hz`, scaled to unit sum.
pub fn harmonics(x: &[f32], hz: f32, n: usize) -> Vec<f32> {
    let h: Vec<f32> = (1..=n).map(|k| tone_amp(x, hz * k as f32)).collect();
    let sum = h.iter().sum::<f32>().max(1e-12);
    h.iter().map(|v| v / sum).collect()
}

pub fn spec_dist(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum()
}

pub struct Lcg(pub u64);

impl Lcg {
    /// 0..1
    pub fn unit(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// A value of the parameter at 0..1 of its range, on the grid of its kind.
pub fn value_at(m: &ParamMeta, t: f32) -> f32 {
    let v = m.min + (m.max - m.min) * t;
    match m.kind {
        Kind::Float => v,
        _ => v.round().clamp(m.min, m.max),
    }
}

pub fn mid_value(m: &ParamMeta) -> f32 {
    if m.kind == Kind::Float && m.log && m.min > 0.0 {
        (m.min * m.max).sqrt()
    } else {
        value_at(m, 0.5)
    }
}

pub const LFO_DESTS: [u32; 10] = [118, 138, 158, 106, 126, 146, 182, 192, 117, 163];
pub const MACRO_DESTS: [u32; 8] = [108, 128, 148, 183, 193, 172, 164, 109];
pub const RIG_ROWS: usize = 26;

/// Stores a drawn shape on every LFO without switching it on.
fn store_graphs(e: &mut BassSynthEngine) {
    let pts = [
        (0.0, 0.0, 0.0),
        (0.2, 1.0, 0.0),
        (0.5, 0.3, 0.5),
        (0.8, 0.9, 0.0),
        (1.0, 0.0, 0.0),
    ];
    let mut blob = [0.0_f32; LFO_GRAPH_BLOB_LEN];
    let len = LfoGraph::from_points(&pts).write_blob(false, &mut blob);
    for l in 0..10 {
        assert!(e.set_lfo_graph_blob(l, &blob[..len]), "LFO {} graph", l + 1);
    }
}

/// Every section on and audible, every source routed.
pub fn full_rig(e: &mut BassSynthEngine) {
    set_all(
        e,
        &[
            (0, 0.5),
            (1, 120.0),
            (3, 120.0),
            (1800, 0.6),
            (1801, 0.4),
            (1512, 0.3),
            (2400, 0.5),
            (1505, 0.4),
        ],
    );
    for m in 0..8u32 {
        e.set_param(10 + m, 0.3 + 0.07 * m as f32);
    }
    for o in 0..3u32 {
        let b = 100 + 20 * o;
        set_all(
            e,
            &[
                (b, 1.0),
                (b + 1, 0.0),
                // Banks 1-3: the USER bank past the factory ones starts as a copy of bank 0
                (b + 2, o as f32 + 1.0),
                (b + 6, 0.3),
                (b + 7, 3.0),
                (b + 8, 0.3),
                (b + 9, 0.6),
                (b + 10, 0.7),
                (b + 11, 0.1),
                (b + 12, 0.2),
                (b + 13, 18.0),
                (b + 14, 0.5),
                (b + 15, 1.0),
                (b + 16, 0.4),
                (b + 17, 0.2),
                (b + 18, 0.6),
                (b + 19, o as f32),
            ],
        );
    }
    set_all(
        e,
        &[
            (160, 1.0),
            (161, 2.0),
            (163, 0.5),
            (164, 0.2),
            (170, 1.0),
            (171, 0.0),
            (172, 0.3),
        ],
    );
    for f in 0..2u32 {
        let b = 180 + 10 * f;
        set_all(
            e,
            &[
                (b, 1.0),
                (b + 2, 800.0),
                (b + 3, 0.4),
                (b + 4, 0.3),
                (b + 5, 0.3),
                (b + 6, 0.8),
                (b + 7, 0.3),
            ],
        );
    }
    for base in [200u32, 210, 220, 290] {
        e.set_param(base + 3, 0.5);
    }
    row(e, 0, SRC_ENV2, 182, 0.4, false);
    row(e, 1, SRC_ENV3, 126, 0.5, false);
    row(e, 2, SRC_ENV4, 158, 0.5, false);
    for l in 0..10 {
        row(e, 3 + l, lfo_src(l), LFO_DESTS[l], 0.5, true);
        for (k, v) in [
            (0, 0.0),
            (1, 1.0),
            (2, 1.0),
            (3, 6.0 + l as f32),
            (4, 0.0),
            (5, 7.0),
            (6, 0.0),
            (7, 0.13),
            (8, 0.0),
            (9, 0.0),
        ] {
            e.set_param(lfo_param_id(l, k), v);
        }
    }
    for m in 0..8 {
        row(e, 13 + m, macro_src(m), MACRO_DESTS[m], 0.5, false);
    }
    row(e, 21, SRC_MOD_WHEEL, 114, 0.5, false);
    row(e, 22, SRC_AFTERTOUCH, 134, 0.5, false);
    row(e, 23, SRC_NOTE, 146, 0.5, false);
    row(e, 24, SRC_VELOCITY, 186, 0.3, false);
    row(e, 25, lfo_src(0), 284, 0.3, true);
    store_graphs(e);
    for id in FX_ON_IDS {
        e.set_param(id, 1.0);
    }
    set_all(
        e,
        &[
            (2070, 1.0),
            (286, 0.5),
            (1443, 1.0),
            (1459, 0.5),
            (1461, -40.0),
            (1471, 12.0),
            (2128, 0.5),
            (2140, 1.0),
            (2058, 0.3),
            (2060, 0.3),
        ],
    );
    set_all(e, &[(400, 1.0), (412, 1.0), (413, 40.0), (415, 1.0), (416, 12_000.0)]);
    for band in 0..7u32 {
        let b = 500 + 30 * band;
        let gain = if band % 2 == 0 { 6.0 } else { -6.0 };
        set_all(
            e,
            &[
                (b, 1.0),
                (b + 2, 80.0 * 2.0_f32.powi(band as i32)),
                (b + 3, gain),
                (b + 4, 1.0),
                (b + 7, 1.0),
                (b + 8, -6.0),
                (b + 9, -40.0),
                (b + 25, 0.5),
                (b + 28, 2.0),
                (b + 29, 63.0),
            ],
        );
    }
    for m in 0..4u32 {
        let b = 720 + 8 * m;
        set_all(e, &[(b, 1.0), (b + 1, 1.0), (b + 2, m as f32), (b + 5, 0.5)]);
    }
}

pub const VARIANTS: [&str; 36] = [
    "base",
    "lfo synced",
    "lfo free on the host clock",
    "lfo envelope with graph",
    "lfo custom shape",
    "osc sample",
    "osc granular",
    "osc spectral",
    "mono legato glide",
    "poly 2 with steals",
    "arp in hz",
    "arp synced",
    "clip playing",
    "fx synced on busses",
    "sidechain follow",
    "sidechain loop",
    "eq alternate",
    "envelopes in note values",
    "filters in series, sources direct",
    "mixer: sources on both filters, bus sends, bus 2 direct",
    "eq audition",
    "short looping envelopes",
    "arp pattern",
    "clip launched from keys",
    "arp on a held key",
    "arp after a released chord",
    "arp launch waiting on the clip clock",
    "keys in C major with the wheel down",
    "clip looped from keys",
    "clip random slices",
    "arp step lane",
    "eq pitch-tracking modulators",
    "clip slots playing together from the rack",
    "arp pattern under automation lanes",
    "trigger notes launch a clip slot and pick an arp slot",
    "osc multisample",
];

/// Rig a parameter belongs to, tried right after the base rig.
pub fn home_variant(id: u32) -> Option<usize> {
    match id {
        5010..=5017 | 5100..=5163 | 5200..=5263 => Some(22),
        5000 => Some(23),
        1900 | 1910 | 1911 | 1913 | 1915 | 1924 => Some(24),
        1918 => Some(25),
        1914 | 1920 | 1923 => Some(26),
        1508 | 1511 => Some(27),
        1925 | 1926 | 1936..=1939 => Some(28),
        1934 => Some(29),
        3500..=3535 => Some(30),
        720..=751 if (id - 720) % 8 == 6 => Some(31),
        1514 | 1515 => Some(32),
        5400..=5463 | 7000..=7963 => Some(12),
        5026..=5028 | 5300..=5363 => Some(33),
        1516 | 1517 => Some(34),
        crate::multisample::PARAM_BASE..=crate::multisample::PARAM_END => Some(35),
        crate::osc_opts::OPT_BASE..=crate::osc_opts::OPT_END
            if (id - crate::osc_opts::OPT_BASE) % crate::osc_opts::OPT_STRIDE == crate::osc_opts::K_BEND_TRACK =>
        {
            Some(5)
        }
        crate::sample_play::PARAM_BASE..=crate::sample_play::PARAM_END => {
            use crate::sample_play::*;
            // loop, edge and length options act in the sample rig, the grain options in the granular one
            match (id - PARAM_BASE) % PARAM_STRIDE {
                K_SCAN_KEYTRACK | K_LOOP_GRAINS..=K_WIN_SKEW_RAND => Some(6),
                _ => Some(5),
            }
        }
        _ => None,
    }
}

/// Arp lane steps and clip notes sit late in their pattern and need a longer hold.
pub fn hold_for(id: u32) -> usize {
    match id {
        3504..=3535 | 1925..=1927 | 1930 => 33_600,
        5100..=5163 | 5200..=5263 | 5300..=5363 => 42_000,
        _ => ms_hold(id),
    }
}

fn each_lfo(e: &mut BassSynthEngine, fields: &[(u32, f32)]) {
    for l in 0..10 {
        for &(k, v) in fields {
            e.set_param(lfo_param_id(l, k), v);
        }
    }
}

fn each_osc(e: &mut BassSynthEngine, mode: f32, extra: &[(u32, f32)], wide: &[(u32, f32)]) {
    for o in 0..3u32 {
        e.set_param(101 + 20 * o, mode);
        for &(k, v) in extra {
            e.set_param(2200 + 12 * o + k, v);
        }
        for &(k, v) in wide {
            e.set_param(2500 + 20 * o + k, v);
        }
    }
}

fn sidechain(e: &mut BassSynthEngine, mode: f32) {
    for m in 0..SC_MODULES {
        let b = SC_ID_BASE + (m * SC_STRIDE) as u32;
        e.set_param(b + F_MODE as u32, mode);
        e.set_param(b + F_SRC as u32, 2.0);
        e.set_param(b + F_TARGET as u32, 2.0);
        let amount = b + F_AMOUNT as u32;
        if let Some(meta) = crate::param_meta::meta(amount) {
            e.set_param(amount, meta.max);
        }
    }
}

pub fn clip_note(pitch: u8) -> f32 {
    ClipNote::new(0, 2, pitch, 1.0).pack()
}

pub fn variant(e: &mut BassSynthEngine, v: usize) {
    match v {
        1 => {
            each_lfo(e, &[(4, 1.0), (5, 7.0), (8, 300.0)]);
            for l in 0..10u32 {
                e.set_param(3720 + 4 * l, 0.0);
            }
            e.set_param(8, 1.0);
        }
        2 => {
            each_lfo(e, &[(2, 0.0), (4, 1.0), (5, 7.0)]);
            e.set_param(8, 1.0);
            e.set_song_position(1.3);
        }
        3 => {
            each_lfo(e, &[(2, 2.0), (3, 25.0)]);
            for l in 0..10u32 {
                e.set_param(1780 + l, 1.0);
            }
        }
        4 => each_lfo(e, &[(0, 5.0), (3, 25.0)]),
        5 => each_osc(
            e,
            1.0,
            &[
                (0, 0.1),
                (1, 0.8),
                (2, 2.0),
                (3, 0.2),
                (4, 0.6),
                (6, 1.0),
                (8, 1.0),
                (9, 100.0),
            ],
            &[(0, 1.0)],
        ),
        6 => each_osc(
            e,
            2.0,
            &[(0, 0.1), (1, 0.8), (2, 1.0), (3, 0.2), (4, 0.6)],
            &[
                (0, 1.0),
                (8, 60.0),
                (9, 60.0),
                (10, 0.3),
                (11, 0.3),
                (12, 0.3),
                (13, 0.3),
                (14, 0.3),
                (15, 0.3),
            ],
        ),
        7 => each_osc(
            e,
            3.0,
            &[(0, 0.1), (1, 0.8), (2, 1.0), (3, 0.2), (4, 0.6)],
            &[(0, 1.0), (3, 0.3), (6, 0.2), (7, 0.3), (17, 0.5), (18, 1.0), (19, 0.7)],
        ),
        8 => set_all(e, &[(2, 1.0), (18, 1.0), (19, 1.0), (3, 200.0), (1509, 5.0)]),
        9 => set_all(e, &[(2401, 2.0)]),
        10 => set_all(
            e,
            &[
                (1500, 1.0),
                (1901, 1.0),
                (1903, 50.0),
                (1907, 2.0),
                (1911, 1.0),
                (1912, 0.8),
                (1915, 1.0),
                (1919, 1.0),
                (1921, 0.5),
                (1922, 0.3),
                (3500, 1.0),
                (3501, 32.0),
                (1509, 5.0),
            ],
        ),
        11 => set_all(e, &[(1500, 1.0), (1901, 0.0), (1, 240.0), (1902, 6.0), (1502, 5.0)]),
        12 => {
            set_all(e, &[(1, 240.0), (1929, 1.0), (1935, 4.0), (1930, 16.0)]);
            for n in 0..8u32 {
                e.set_param(1940 + n, ClipNote::new((2 * n) as u8, 2, 40 + n as u8, 0.9).pack());
            }
            e.set_param(8, 1.0);
        }
        13 => {
            set_all(
                e,
                &[
                    (2091, 1.0),
                    (2150, 1.0),
                    (2152, 1.0),
                    (2154, 1.0),
                    (2156, 1.0),
                    (2158, 0.5),
                    (2159, 0.5),
                    (2160, 0.5),
                    (1, 200.0),
                ],
            );
            for m in 0..13u32 {
                e.set_param(2032 + m, (m % 3) as f32);
            }
            e.set_param(8, 1.0);
        }
        14 => sidechain(e, 1.0),
        15 => {
            sidechain(e, 2.0);
            e.set_param(1, 240.0);
            e.set_param(8, 1.0);
        }
        16 => {
            e.set_param(409, 1.0);
            for band in 0..7u32 {
                let b = 500 + 30 * band;
                set_all(e, &[(b + 22, 1.0), (b + 20, 1.0), (b + 6, 1.0), (b + 13, 0.5)]);
            }
        }
        17 => {
            for env in 0..4 {
                e.set_param(crate::envelope::extra_id(env, 2), 1.0);
            }
            e.set_param(1, 240.0);
        }
        18 => set_all(e, &[(5, 1.0), (165, 1.0), (119, 4.0), (139, 3.0), (175, 4.0)]),
        19 => {
            set_all(
                e,
                &[(119, 2.0), (139, 2.0), (159, 2.0), (2305, 2.0), (175, 2.0), (2343, 1.0)],
            );
            for id in 2310..=2323 {
                e.set_param(id, 0.4);
            }
        }
        20 => set_all(e, &[(418, 1.0), (419, 800.0), (420, 2.0)]),
        21 => {
            for base in [200u32, 210, 220, 290] {
                set_all(e, &[(base, 5.0), (base + 2, 30.0), (base + 3, 0.2)]);
            }
        }
        22 => {
            // a 64-step pattern at 1/64: Random over one whole-pattern slice plays it straight
            set_all(
                e,
                &[
                    (1, 240.0),
                    (1500, 1.0),
                    (1900, 19.0),
                    (1902, 6.0),
                    (5010, 64.0),
                    (5011, 3.0),
                    (5012, 6.0),
                ],
            );
            for k in 0..64u32 {
                let row = if k % 8 == 3 { 12 } else { (k % 4) as i8 + 1 };
                e.set_param(5100 + k, PatNote::new((2 * k) as u8, 2, row, k % 4 == 0).pack());
            }
        }
        23 => {
            set_all(e, &[(1, 240.0), (1929, 1.0), (1930, 16.0), (1931, 3.0)]);
            for n in 0..8u32 {
                e.set_param(1940 + n, ClipNote::new((4 * n) as u8, 2, 40 + n as u8, 0.9).pack());
            }
        }
        24 => {
            // 1/64 steps, half of them dropped, two passes; the arp has run a little on its first key
            let arp: [(u32, f32); 6] = [
                (1, 240.0),
                (1500, 1.0),
                (1902, 6.0),
                (1912, 0.5),
                (1911, 2.0),
                (1916, 4.0),
            ];
            set_all(e, &arp);
            e.note_on(60, 1.0);
            render(e, 1000, &mut Vec::new());
        }
        25 => {
            set_all(e, &[(1, 240.0), (1500, 1.0), (1902, 5.0)]);
            e.note_on(60, 1.0);
            e.note_on(64, 1.0);
            render(e, 4500, &mut Vec::new());
            e.note_off(60);
            e.note_off(64);
            render(e, 200, &mut Vec::new());
        }
        26 => {
            // an empty clip runs the clock; a slot launch waits for the next half beat, 4000 samples in
            set_all(e, &[(1, 240.0), (1929, 1.0), (1930, 16.0)]);
            for n in 0..60u32 {
                e.set_param(1940 + n, 0.0);
            }
            e.set_param(8, 1.0);
            let arp: [(u32, f32); 5] = [(1500, 1.0), (1902, 5.0), (1919, 1.0), (1921, 0.3), (1922, 0.1)];
            set_all(e, &arp);
            for k in [60, 64, 67] {
                e.note_on(k, 1.0);
            }
            render(e, 2000, &mut Vec::new());
            set_all(e, &[(1923, 2.0), (1924, 5.0)]);
        }
        27 => set_all(e, &[(1509, 0.0), (1508, 0.0), (1512, -0.5)]),
        28 => {
            // keys relaunch a four-bar clip that loops its first half bar until the loop markers move
            let set: [(u32, f32); 7] = [
                (1, 240.0),
                (1929, 1.0),
                (1930, 64.0),
                (1935, 4.0),
                (1931, 1.0),
                (1937, 1.0),
                (1926, 8.0),
            ];
            set_all(e, &set);
            for n in 0..32u32 {
                e.set_param(
                    1940 + n,
                    ClipNote::new((4 * n) as u8, 2, 40 + (n % 12) as u8, 0.9).pack(),
                );
            }
        }
        29 => {
            set_all(e, &[(1, 240.0), (1929, 1.0), (1930, 16.0), (1935, 4.0), (1933, 3.0)]);
            for n in 0..32u32 {
                e.set_param(1940 + n, ClipNote::new(n as u8, 1, 40 + (n % 16) as u8, 0.9).pack());
            }
            e.set_param(8, 1.0);
        }
        30 => {
            set_all(e, &[(1500, 1.0), (1901, 1.0), (1903, 50.0), (3500, 1.0), (3501, 32.0)]);
            for k in 0..32u32 {
                e.set_param(3504 + k, ArpStep::new(STEP_ON, 15, 0, (k % 7) as i8 + 1, 1).pack());
            }
        }
        31 => {
            // the audition rig solos its band-pass and skips the bands these modulators move
            for m in 0..4u32 {
                e.set_param(721 + 8 * m, 3.0);
            }
        }
        32 => {
            // the selected slot on the transport and slot 12 launched from the rack, TRIGGER MODE Poly
            set_all(e, &[(1, 240.0), (1929, 1.0), (1930, 16.0), (1936, 0.0), (1515, 1.0)]);
            for n in 0..8u32 {
                e.set_param(1940 + n, ClipNote::new((4 * n) as u8, 2, 40 + n as u8, 0.9).pack());
            }
            e.set_param(8, 1.0);
            let mut vals = crate::seqbank::CLIP_SET_DEFAULTS.to_vec();
            vals.extend((0..crate::clip::CLIP_NOTES as u32).map(|n| {
                if n < 8 {
                    ClipNote::new((4 * n + 2) as u8, 2, 55 + n as u8, 0.9).pack()
                } else {
                    0.0
                }
            }));
            assert!(e.clip_rack_write(11, &vals));
            assert!(e.clip_launch(11, true));
        }
        33 => {
            // the pattern rig with every step under the three lanes: gate 30 %, odd steps at chance 0, +12 st
            variant(e, 22);
            for k in 0..64u32 {
                let chance = if k % 2 == 1 { 0 } else { 100 };
                let step = PatLaneStep {
                    v: [Some(30), Some(chance), Some(112)],
                };
                e.set_param(5300 + k, step.pack());
            }
        }
        34 => {
            // the clip octave from C2 (note 45 launches slot 10), the arp octave from C3 (note 52 picks slot 5);
            // the clip's notes run through the arp
            let set: [(u32, f32); 6] = [
                (1, 240.0),
                (1929, 1.0),
                (1516, 4.0),
                (1500, 1.0),
                (1517, 5.0),
                (1902, 5.0),
            ];
            set_all(e, &set);
            let mut vals = crate::seqbank::CLIP_SET_DEFAULTS.to_vec();
            vals[10] = 0.0;
            vals.extend((0..crate::clip::CLIP_NOTES as u32).map(|n| {
                if n < 8 {
                    ClipNote::new((4 * n) as u8, 2, 40 + 3 * (n % 4) as u8, 0.9).pack()
                } else {
                    0.0
                }
            }));
            assert!(e.clip_rack_write(9, &vals));
            let p = crate::arp::ArpParams {
                shape: crate::arp::SHAPE_DOWN,
                rate_idx: 6,
                range: 1,
                shift: 12,
                ..Default::default()
            };
            let pairs = crate::factory_arps::arp_pairs(&p);
            let vals: Vec<f32> = crate::seqbank::ARP_IDS
                .iter()
                .map(|id| pairs.iter().find(|q| q.0 == *id).map_or(0.0, |q| q.1))
                .collect();
            assert!(e.arp_rack_write(4, &vals));
        }
        35 => multisample_rig(e),
        _ => {}
    }
}

/// Multisample DELAY, HOLD and RELEASE: probed from mid travel of their taper (1 s). From mid range (16 s) a
/// longer release hardly moves within the note's release window.
pub fn ms_time_at_taper_mid(id: u32) -> bool {
    use crate::multisample::{PARAM_BASE, PARAM_END, PARAM_STRIDE};
    (PARAM_BASE..=PARAM_END).contains(&id) && matches!((id - PARAM_BASE) % PARAM_STRIDE, 1 | 5 | 8)
}

/// A DELAY or HOLD from mid travel (1 s) only shows once the note is held past it.
pub fn ms_hold(id: u32) -> usize {
    use crate::multisample::{PARAM_BASE, PARAM_END, PARAM_STRIDE};
    match id {
        PARAM_BASE..=PARAM_END if matches!((id - PARAM_BASE) % PARAM_STRIDE, 1 | 5) => 72_000,
        _ => 0,
    }
}

/// Every oscillator plays a looping instrument of three zones with different content (low keys a sine,
/// the rig's keys its octave, high keys its twelfth) under the knob envelope: short attack, decay to 40 %.
fn multisample_rig(e: &mut BassSynthEngine) {
    use crate::multisample::{tests::rec, LoopMode, PARAM_BASE, PARAM_STRIDE};
    // The amp envelope holds the voices past note-off, so the zones' own release can be heard
    e.set_param(crate::param_ids::param::ENV1_REL, 500.0);
    const FRAMES: usize = 4800;
    let zones = [(0, 35), (36, 59), (60, 127)];
    let mut records = Vec::new();
    for (i, &(lo, hi)) in zones.iter().enumerate() {
        let mut r = rec(lo, hi, 1, 127, 57, i as u16);
        r[12] = LoopMode::Continuous as u8 as f32;
        r[13] = 0.0;
        r[14] = FRAMES as f32;
        records.extend(r);
    }
    for o in 0..3usize {
        e.set_param(101 + 20 * o as u32, crate::osc::OscMode::Multisample as u8 as f32);
        e.set_param(2206 + 12 * o as u32, 1.0);
        assert_eq!(e.ms_begin(o, &records, zones.len(), "Rig", 1 + o as u64), zones.len());
        for h in 0..zones.len() {
            let pcm: Vec<f32> = (0..FRAMES)
                .map(|i| (std::f32::consts::TAU * (44 * (h + 1)) as f32 * i as f32 / FRAMES as f32).sin() * 0.5)
                .collect();
            assert!(e.ms_sample_begin(o, h, FRAMES, 1, SR, false));
            e.ms_sample_data(o, h, 0, &pcm);
        }
        let b = PARAM_BASE + PARAM_STRIDE * o as u32;
        for (k, v) in [(0, 1.0), (1, 0.0), (4, 5.0), (5, 0.0), (6, 50.0), (7, 0.4), (8, 200.0)] {
            e.set_param(b + k, v);
        }
    }
}

pub fn build(v: usize) -> BassSynthEngine {
    let mut e = fresh();
    full_rig(&mut e);
    variant(&mut e, v);
    e
}

/// Overlapping notes, a repeated note, then the releases; `hold` extra samples before the release.
pub fn perform(e: &mut BassSynthEngine, hold: usize) -> Vec<f32> {
    let mut out = Vec::with_capacity(2 * (9120 + hold));
    e.note_on(45, 0.9);
    render(e, 2400, &mut out);
    e.note_on(52, 0.6);
    render(e, 1920, &mut out);
    e.note_on(45, 0.8);
    render(e, 1920 + hold, &mut out);
    e.note_off(45);
    e.note_off_velocity(52, 0.7);
    render(e, 2880, &mut out);
    out
}
