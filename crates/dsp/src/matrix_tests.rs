//! Matrix editing ops and views (crates/dsp/src/matrix.rs).

use crate::matrix::*;
use crate::modulation::{ModSource, NUM_MOD_SLOTS};
use crate::BassSynthEngine;

/// Centred and switch destinations of the UI's parameter table when the matrix moved to the engine, with the
/// table destinations, EQ modulator depth and pitch and the LFO invert switches added since.
const CENTRED: [u32; 121] = [
    4, 103, 104, 105, 108, 117, 123, 124, 125, 128, 137, 143, 144, 145, 148, 157, 164, 177, 206, 216, 226, 296, 402,
    403, 404, 503, 508, 510, 525, 533, 538, 540, 555, 563, 568, 570, 585, 593, 598, 600, 615, 623, 628, 630, 645, 653,
    658, 660, 675, 683, 688, 690, 705, 725, 726, 733, 734, 741, 742, 749, 750, 1448, 1471, 1473, 1476, 1481, 1803,
    2016, 2017, 2018, 2019, 2020, 2021, 2022, 2023, 2024, 2025, 2026, 2027, 2028, 2029, 2059, 2061, 2082, 2083, 2084,
    2143, 2179, 2187, 2500, 2520, 2540, 2602, 2609, 2618, 2625, 2634, 2641, 2650, 2657, 2666, 2673, 2682, 2689, 2698,
    2705, 2714, 2721, 2730, 2737, 2746, 2753, 2762, 2769, 2778, 2785, 2794, 2801, 3700, 3701, 3702,
];
const SWITCHES: [u32; 135] = [
    270, 271, 275, 280, 283, 410, 411, 412, 415, 500, 507, 520, 522, 526, 530, 537, 550, 552, 556, 560, 567, 580, 582,
    586, 590, 597, 610, 612, 616, 620, 627, 640, 642, 646, 650, 657, 670, 672, 676, 680, 687, 700, 702, 706, 1363,
    1367, 1371, 1375, 1379, 1383, 1387, 1391, 1395, 1399, 1420, 1421, 1422, 1423, 1424, 1425, 1426, 1427, 1428, 1429,
    1430, 1440, 1445, 1450, 1455, 1460, 1470, 1480, 2000, 2001, 2002, 2003, 2004, 2005, 2006, 2007, 2008, 2009, 2010,
    2011, 2012, 2013, 2032, 2033, 2034, 2035, 2036, 2037, 2038, 2039, 2040, 2041, 2042, 2043, 2044, 2045, 2053, 2054,
    2055, 2056, 2057, 2070, 2077, 2078, 2086, 2087, 2091, 2092, 2093, 2106, 2116, 2118, 2126, 2136, 2137, 2140, 2150,
    2151, 2152, 2153, 2154, 2155, 2156, 2157, 2163, 2164, 2165, 2166, 2176, 2182, 2183,
];

const LFO1: u8 = 4;
const MACRO1: u8 = 8;
const MACRO2: u8 = 9;
const VELOCITY: u8 = 12;
const WHEEL: u8 = 25;

fn eng() -> BassSynthEngine {
    let mut e = BassSynthEngine::new(48_000.0);
    e.init_patch();
    e
}

fn src(v: u8) -> ModSource {
    ModSource::from_u8(v)
}

fn render(e: &mut BassSynthEngine, n: usize) {
    let (mut l, mut r) = ([0.0_f32; 240], [0.0_f32; 240]);
    for _ in 0..n.div_ceil(240) {
        e.process_block(&mut l, &mut r);
    }
}

fn view(e: &BassSynthEngine) -> Vec<[f32; MOD_VIEW_STRIDE]> {
    let mut buf = [0.0; MOD_VIEW_LEN];
    let len = e.mod_view(&mut buf);
    buf[1..len]
        .chunks(MOD_VIEW_STRIDE)
        .map(|c| c.try_into().unwrap())
        .collect()
}

#[test]
fn destination_classes_match_the_parameter_table() {
    let dests: Vec<u32> = (0..4000).filter(|&id| dest_kind(id) != 0).collect();
    let table: Vec<u32> = crate::param_meta::param_table()
        .iter()
        .map(|m| m.id)
        .filter(|&id| id < 4000 && dest_kind(id) != 0)
        .collect();
    assert_eq!(dests, table, "every destination is a parameter of the table");
    let centred: Vec<u32> = dests.iter().copied().filter(|&id| dest_centred(id)).collect();
    let busses = crate::modulation::LFO_BUS_PARAM_BASE..crate::modulation::LFO_BUS_PARAM_BASE + 80;
    let mut want: Vec<u32> = CENTRED.iter().copied().chain(busses).collect();
    want.sort_unstable();
    assert_eq!(centred, want, "LFO point busses swing both ways");
    let sw: Vec<u32> = dests.iter().copied().filter(|&id| dest_kind(id) == 2).collect();
    assert_eq!(sw, SWITCHES.to_vec());
}

#[test]
fn assign_starts_at_half_depth_and_is_bipolar_on_centred_controls() {
    let mut e = eng();
    let s = e.mod_assign(src(LFO1), 118).unwrap();
    assert_eq!(
        (e.params.mod_slots[s].amount, e.params.mod_slots[s].bipolar),
        (0.5, false)
    );
    let p = e.mod_assign(src(LFO1), 117).unwrap();
    assert_eq!((p, e.params.mod_slots[p].bipolar), (s + 1, true), "pan is centred");
    e.params.mod_slots[s].amount = -0.3;
    assert_eq!(e.mod_assign(src(LFO1), 118), Ok(s), "the existing row is kept");
    assert_eq!(e.params.mod_slots[s].amount, -0.3);
    assert_eq!(e.mod_assign(src(LFO1), 801), Err(MatrixError::BadDest));
    assert_eq!(e.mod_assign(ModSource::None, 118), Err(MatrixError::BadSource));
}

#[test]
fn knob_drag_depth_creates_updates_and_keeps_the_row_through_zero() {
    let mut e = eng();
    let s = e.mod_set_depth(src(MACRO1), 182, 0.4).unwrap().unwrap();
    assert_eq!(e.get_param(800 + 8 * s as u32 + 2), 0.4);
    assert_eq!(e.mod_set_depth(src(MACRO1), 182, -0.7), Ok(Some(s)));
    assert_eq!(e.params.mod_slots[s].amount, -0.7);
    e.params.mod_slots[s].aux = src(WHEEL);
    e.mod_curves[s][0].rise_ms = 30.0;
    for d in [0.005, 0.0, -0.2] {
        assert_eq!(
            e.mod_set_depth(src(MACRO1), 182, d),
            Ok(Some(s)),
            "dragging through zero keeps the row"
        );
        assert_eq!(
            (
                e.params.mod_slots[s].amount,
                e.params.mod_slots[s].aux,
                e.mod_curves[s][0].rise_ms
            ),
            (d, src(WHEEL), 30.0)
        );
    }
    e.mod_clear(s);
    assert!(!e.mod_slot_used(s), "only Remove clears it");
    for k in 0..NUM_MOD_SLOTS {
        e.mod_set_depth(src(MACRO1), [118, 138, 158, 182][k % 4], 0.2).ok();
        e.params.mod_slots[k] = crate::modulation::ModSlot::to(src(VELOCITY), 182, 0.1, false);
    }
    assert_eq!(e.mod_set_depth(src(LFO1), 183, 0.5), Err(MatrixError::Full));
}

#[test]
fn remove_and_bypass_rows() {
    let mut e = eng();
    let s = e.mod_assign(src(LFO1), 118).unwrap();
    e.mod_curves[s][0].on = true;
    e.set_param(800 + 8 * s as u32 + 4, 1.0);
    assert!(e.params.mod_slots[s].bypass);
    e.mod_clear(s);
    assert!(!e.mod_slot_used(s) && !e.mod_curves[s][0].on);
    assert_eq!(e.get_param(1820 + s as u32), 1.0, "OUTPUT back at full");
}

#[test]
fn drag_handle_moves_a_row_and_shifts_the_rest() {
    let mut e = eng();
    for (k, d) in [118, 138, 158, 182].into_iter().enumerate() {
        e.mod_set_depth(src(MACRO1), d, 0.1 * (k + 1) as f32).unwrap();
    }
    e.mod_curves[0][1].rise_ms = 50.0;
    assert!(e.mod_move(0, 2));
    let dests: Vec<u32> = e.params.mod_slots[..4].iter().map(|m| m.dest).collect();
    assert_eq!(dests, [138, 158, 118, 182]);
    assert_eq!(e.mod_curves[2][1].rise_ms, 50.0, "the curve travels with its row");
    assert!(e.mod_move(3, 0));
    let dests: Vec<u32> = e.params.mod_slots[..4].iter().map(|m| m.dest).collect();
    assert_eq!(dests, [182, 138, 158, 118]);
    assert!(!e.mod_move(0, NUM_MOD_SLOTS));
}

#[test]
fn sort_packs_rows_by_source_or_destination() {
    let mut e = eng();
    e.params.mod_slots[3] = crate::modulation::ModSlot::to(src(MACRO1), 118, 0.2, false);
    e.params.mod_slots[7] = crate::modulation::ModSlot::to(src(14), 182, 0.3, false);
    e.params.mod_slots[9] = crate::modulation::ModSlot::to(src(LFO1), 4, 0.4, false);
    e.mod_sort(false);
    let rows: Vec<(u8, u32)> = e.params.mod_slots[..4]
        .iter()
        .map(|m| (m.source as u8, m.dest))
        .collect();
    assert_eq!(
        rows,
        [(14, 182), (LFO1, 4), (MACRO1, 118), (0, 0)],
        "ENV 4 sorts with the envelopes"
    );
    e.mod_sort(true);
    let dests: Vec<u32> = e.params.mod_slots[..3].iter().map(|m| m.dest).collect();
    assert_eq!(dests, [4, 118, 182]);
}

#[test]
fn vibrato_uses_the_first_unused_lfo_scaled_by_the_wheel() {
    let mut e = eng();
    e.mod_assign(src(LFO1), 118).unwrap();
    let (s, l) = e.mod_vibrato().unwrap();
    assert_eq!((s, l), (1, 1));
    let m = e.params.mod_slots[s];
    assert_eq!(
        (m.source, m.dest, m.amount, m.bipolar, m.aux),
        (src(5), 4, 0.04, true, ModSource::ModWheel)
    );
    assert_eq!(e.mod_vibrato().unwrap().1, 2);
}

#[test]
fn source_badges_rows_and_bulk_bypass_or_remove() {
    let mut e = eng();
    for d in [118, 182, 4] {
        e.mod_assign(src(MACRO1), d).unwrap();
    }
    e.mod_assign(src(LFO1), 182).unwrap();
    let mut counts = [0.0; 64];
    e.mod_source_counts(&mut counts);
    assert_eq!((counts[MACRO1 as usize], counts[LFO1 as usize]), (3.0, 1.0));
    let mut rows = [0.0; 64 * MOD_ROW_STRIDE];
    assert_eq!(e.mod_source_rows(src(MACRO1), &mut rows), 3);
    assert_eq!(&rows[..4], &[0.0, 118.0, 0.0, 0.5]);
    assert_eq!(e.mod_dest_rows(182, &mut rows), 2);
    assert_eq!((rows[1], rows[5]), (MACRO1 as f32, LFO1 as f32));
    assert_eq!(e.mod_source_bypass(src(MACRO1), true), 3);
    assert!(e.params.mod_slots[..3].iter().all(|m| m.bypass) && !e.params.mod_slots[3].bypass);
    assert_eq!(e.mod_dest_bypass(182, false), 2);
    assert!(!e.params.mod_slots[1].bypass && e.params.mod_slots[0].bypass);
    assert_eq!(e.mod_source_remove(src(MACRO1)), 3);
    assert!(e.params.mod_slots[..3].iter().all(|m| m.dest == 0) && e.params.mod_slots[3].dest == 182);
}

#[test]
fn macro_swap_exchanges_knobs_sources_aux_and_destinations() {
    let mut e = eng();
    e.set_param(10, 0.2);
    e.set_param(11, 0.9);
    e.mod_assign(src(MACRO1), 118).unwrap();
    e.params.mod_slots[0].aux = src(MACRO2);
    e.mod_assign(src(WHEEL), 11).unwrap();
    assert!(e.macro_swap(0, 1));
    assert_eq!((e.get_param(10), e.get_param(11)), (0.9, 0.2));
    assert_eq!(
        (e.params.mod_slots[0].source, e.params.mod_slots[0].aux),
        (src(MACRO2), src(MACRO1))
    );
    assert_eq!(e.params.mod_slots[1].dest, 10);
    assert!(!e.macro_swap(2, 2) && !e.macro_swap(0, 8));
}

#[test]
fn osc_copy_with_mods_pastes_rows_onto_the_other_oscillator() {
    let mut e = eng();
    e.set_param(106, 0.7);
    e.mod_assign(src(LFO1), 106).unwrap();
    e.params.mod_slots[0].aux_invert = true;
    e.params.mod_slots[0].output = 0.5;
    e.mod_curves[0][0].on = true;
    e.mod_assign(src(LFO1), 182).unwrap();
    assert_eq!(e.osc_paste(1), Err(MatrixError::Empty));
    e.osc_copy(0, true);
    assert_eq!(e.osc_paste(1), Ok(1));
    assert_eq!(e.get_param(126), 0.7);
    let m = e.params.mod_slots[2];
    assert_eq!(
        (m.dest, m.aux_invert, m.output, e.mod_curves[2][0].on),
        (126, true, 0.5, true)
    );
    e.osc_copy(0, false);
    assert_eq!(e.osc_paste(2), Ok(0));
    assert_eq!(e.osc_mods_clear(1), 1);
    assert_eq!(e.params.mod_slots[2].dest, 0);
}

#[test]
fn knob_ring_reports_reach_and_the_live_value_with_curve_and_velocity() {
    let mut e = eng();
    e.mod_set_depth(src(VELOCITY), 118, 0.4).unwrap();
    e.set_param(806, 0.5);
    e.mod_set_depth(src(MACRO1), 118, -0.2).unwrap();
    e.mod_assign(src(LFO1), 117).unwrap();
    e.params.mod_slots[2].amount = 0.3;
    e.note_on(57, 0.25);
    render(&mut e, 480);
    let v = view(&e);
    assert_eq!(v.len(), 2);
    let lvl = v[0];
    assert_eq!((lvl[0], lvl[4], lvl[5]), (118.0, -1.0, 1.0), "two sources mix");
    assert!((lvl[1] + 0.2).abs() < 1e-6 && (lvl[2] - 0.4).abs() < 1e-6);
    assert!(
        (lvl[3] - 0.4 * 0.5).abs() < 1e-4,
        "real velocity through the curve: {}",
        lvl[3]
    );
    let pan = v[1];
    assert!(
        (pan[1] + 0.15).abs() < 1e-6 && (pan[2] - 0.15).abs() < 1e-6,
        "bipolar reaches half the amount each way"
    );
    e.mod_dest_bypass(117, true);
    assert_eq!(view(&e)[1][5], 0.0, "bypassed rows grey the ring");
}

#[test]
fn knob_ring_dot_follows_engine_wide_sources_without_a_note() {
    let mut e = eng();
    e.mod_set_depth(src(WHEEL), 182, 0.6).unwrap();
    e.set_param(1800, 0.5);
    let v = view(&e);
    assert!(
        (v[0][3] - 0.3).abs() < 1e-6 && v[0][5] == 1.0,
        "reach and the wheel's value: {:?}",
        v[0]
    );
    assert!(
        (e.mod_dest_value(182) - 0.3).abs() < 1e-6,
        "the global sources still give the value"
    );
    e.note_on(57, 1.0);
    render(&mut e, 480);
    assert!((view(&e)[0][3] - 0.3).abs() < 1e-6);
}

#[test]
fn knob_ring_with_no_note_shows_the_fx_value_of_a_macro_and_no_dot_for_voice_sources() {
    let mut e = eng();
    let fx = 272;
    assert!(!e.params.lfo_params[0].mono);
    e.mod_set_depth(src(MACRO1), fx, 1.0).unwrap();
    e.set_param(10, 0.5);
    e.mod_set_depth(src(VELOCITY), 182, 0.6).unwrap();
    e.mod_set_depth(src(LFO1), 183, 0.6).unwrap();
    let v = view(&e);
    let at = |d: u32| v.iter().find(|r| r[0] == d as f32).unwrap();
    assert!((at(fx)[3] - 0.5).abs() < 1e-6, "macro 0.5 at +100%: {:?}", at(fx));
    assert!(at(182)[3].is_nan(), "velocity needs a note: {:?}", at(182));
    assert!(at(183)[3].is_nan(), "a poly LFO needs a note: {:?}", at(183));
    e.mod_set_depth(src(MACRO2), 182, 0.4).unwrap();
    e.set_param(11, 1.0);
    assert!(
        (view(&e).iter().find(|r| r[0] == 182.0).unwrap()[3] - 0.4).abs() < 1e-6,
        "only the macro row adds"
    );
}

fn knob(e: &BassSynthEngine, sel: u8) -> Vec<[f32; KNOB_ROUTE_STRIDE]> {
    let mut buf = [0.0; NUM_MOD_SLOTS * KNOB_ROUTE_STRIDE];
    let n = e.mod_knob_view(src(sel), &mut buf);
    buf[..n * KNOB_ROUTE_STRIDE]
        .chunks(KNOB_ROUTE_STRIDE)
        .map(|c| c.try_into().unwrap())
        .collect()
}

#[test]
fn knob_halo_rows_give_range_flags_and_other_sources() {
    let mut e = eng();
    let a = e.mod_set_depth(src(LFO1), 118, 0.6).unwrap().unwrap();
    let b = e.mod_set_depth(src(MACRO1), 118, -0.3).unwrap().unwrap();
    e.params.mod_slots[b].bipolar = true;
    e.params.mod_slots[b].aux = src(WHEEL);
    e.set_param(1820 + b as u32, 0.5);
    e.params.mod_slots[a].bypass = true;
    let rows = knob(&e, LFO1);
    assert_eq!(rows.len(), 2);
    let (ra, rb) = (rows[0], rows[1]);
    assert_eq!(
        (ra[0], ra[1], ra[2], ra[3], ra[5], ra[6]),
        (118.0, a as f32, LFO1 as f32, 0.6, 0.0, 0.6),
        "uni: knob .. knob + depth"
    );
    assert_eq!(
        (ra[7] as u32, ra[8]),
        (1 | 4, 1.0),
        "bypassed, selected, one other source"
    );
    assert_eq!(
        (rb[3], rb[4], rb[5], rb[6]),
        (-0.15, 1.0, -0.075, 0.075),
        "bi: +/- depth/2, OUTPUT scales it"
    );
    assert_eq!(rb[7] as u32, 2 | 8, "negative, has aux, not selected");
}

#[test]
fn out_and_curve_graphs_come_from_the_slot() {
    let mut e = eng();
    let s = e.mod_set_depth(src(LFO1), 118, 0.8).unwrap().unwrap();
    e.params.mod_slots[s].bipolar = true;
    e.params.mod_slots[s].output = 0.5;
    let mut g = [0.0; 5];
    e.mod_out_graph(s, &mut g);
    assert_eq!(g, [-0.2, -0.1, 0.0, 0.1, 0.2], "bi: (x - 0.5) * amount * output");
    e.params.mod_slots[s].curve = 0.5;
    e.mod_curve_graph(s, false, &mut g);
    assert_eq!((g[0], g[2], g[4]), (0.0, 0.5, 1.0), "bipolar CRV keeps the centre");
    assert!(g[3] > 0.75, "and bends both halves: {}", g[3]);
    e.params.mod_slots[s].aux_curve = -0.5;
    e.mod_curve_graph(s, true, &mut g);
    assert!((g[2] - 0.25).abs() < 1e-6);
}

#[test]
fn editable_curve_blob_text_and_patch_round_trip() {
    let mut c = ModCurve::from_points(&[(0.0, 1.0, 0.0), (0.3, 0.2, 0.5), (1.0, 0.0, 0.0)]);
    c.on = true;
    c.rise_ms = 120.0;
    c.fall_ms = 5.0;
    let mut blob = [0.0; MOD_CURVE_BLOB_LEN];
    let n = c.write_blob(&mut blob);
    assert_eq!(n, MOD_CURVE_HEAD + 9);
    assert_eq!(ModCurve::from_blob(&blob[..n]), Some(c));
    assert_eq!(ModCurve::from_text(&c.to_text()), Some(c));
    assert!(ModCurve::from_blob(&[1.0, 0.0, 0.0, 40.0]).is_none());
    assert!((c.eval(0.15) - 0.6).abs() < 1e-5);
    let mut e = eng();
    let s = e.mod_assign(src(LFO1), 118).unwrap();
    assert!(e.set_mod_curve_blob(s, true, &blob[..n]));
    let text = e.export_patch();
    assert!(text.contains("MA0="));
    let mut f = eng();
    assert!(f.import_patch(&text));
    assert_eq!(f.mod_curves[0][1], c);
    assert_eq!(f.mod_curves[0][0], ModCurve::default());
    f.init_patch();
    assert_eq!(f.mod_curves[0][1], ModCurve::default());
}

#[test]
fn note_expression_reaches_only_its_note() {
    let mut e = eng();
    e.note_on(57, 1.0);
    e.note_on(64, 1.0);
    e.set_note_expression(57, 0, 0.7);
    e.set_note_expression(64, 1, -1.0);
    let v57 = e.voices.iter().find(|v| v.active && v.note == 57).unwrap();
    let v64 = e.voices.iter().find(|v| v.active && v.note == 64).unwrap();
    assert_eq!((v57.poly_at, v64.poly_at), (0.7, 0.0));
    assert_eq!((v57.note_expr[0], v64.note_expr[0]), (0.5, 0.0));
}

fn idle_current(e: &BassSynthEngine, dest: f32) -> f32 {
    e.mod_dest_value(dest as u32)
}

#[test]
fn manual_lfo_scaled_by_the_mod_wheel_as_aux() {
    let mut e = eng();
    e.mono_lfos[0].value = 0.8;
    let s = e.mod_set_depth(src(LFO1), 118, 0.5).unwrap().unwrap();
    e.params.mod_slots[s].aux = src(WHEEL);
    e.set_param(1800, 0.0);
    assert_eq!(idle_current(&e, 118.0), 0.0, "wheel down: no modulation");
    e.set_param(1800, 1.0);
    assert!(
        (idle_current(&e, 118.0) - 0.4).abs() < 1e-6,
        "wheel up: the full amount"
    );
    e.set_param(800 + 8 * s as u32 + 7, 1.0);
    assert!(idle_current(&e, 118.0).abs() < 1e-6, "INV: wheel up silences it");
    e.set_param(1800, 0.0);
    assert!(
        (idle_current(&e, 118.0) - 0.4).abs() < 1e-6,
        "INV: wheel down gives the full amount"
    );
    e.set_param(1800, 0.25);
    assert!((idle_current(&e, 118.0) - 0.3).abs() < 1e-6, "INV uses 1 - aux");
}

#[test]
fn manual_fixed_source_is_a_constant_set_by_its_amount() {
    let mut e = eng();
    for amt in [0.25, -0.6, 1.0] {
        e.mod_set_depth(ModSource::from_u8(34), 182, amt).unwrap();
        assert!((idle_current(&e, 182.0) - amt).abs() < 1e-6);
        e.note_on(57, 0.3);
        render(&mut e, 4800);
        assert!(
            (idle_current(&e, 182.0) - amt).abs() < 1e-5,
            "same with a note held, once the amount step has glided"
        );
        e.all_notes_off();
        render(&mut e, 48_000);
    }
}

#[test]
fn manual_knob_drop_and_matrix_row_edit_share_one_slot() {
    let mut e = eng();
    let s = e.mod_assign(src(MACRO2), 182).unwrap();
    let row = 800 + 8 * s as u32;
    e.set_param(row + 2, -0.35);
    assert_eq!(e.mod_find(src(MACRO2), 182), Some(s));
    assert_eq!(
        e.mod_set_depth(src(MACRO2), 182, 0.6),
        Ok(Some(s)),
        "knob drag edits the row"
    );
    assert_eq!(e.get_param(row + 2), 0.6);
    e.set_param(row + 1, 183.0);
    assert_eq!(
        e.mod_find(src(MACRO2), 182),
        None,
        "row retargeted in the matrix moves the knob ring"
    );
    assert_eq!(view(&e)[0][0], 183.0);
    assert_eq!(e.mod_assign(src(MACRO2), 183), Ok(s));
    assert_eq!((0..NUM_MOD_SLOTS).filter(|&k| e.mod_slot_used(k)).count(), 1);
}

#[test]
fn the_mod_wheel_never_plays_macro_one() {
    let mut e = eng();
    e.mod_set_depth(src(MACRO1), 182, 1.0).unwrap();
    e.set_param(10, 0.2);
    assert!((idle_current(&e, 182.0) - 0.2).abs() < 1e-6);
    e.set_param(1800, 0.7);
    assert!(
        (idle_current(&e, 182.0) - 0.2).abs() < 1e-6,
        "an unrouted wheel leaves Macro 1 alone"
    );
    e.note_on(57, 1.0);
    render(&mut e, 4800);
    assert!((idle_current(&e, 182.0) - 0.2).abs() < 1e-4, "and so do the voices");
    assert_eq!(e.get_param(10), 0.2);
}

/// A saw through Filter 1 at 300 Hz, on a fresh engine `setup` prepares, with the wheel at `wheel`.
fn filter_one_tone(setup: &dyn Fn(&mut BassSynthEngine), wheel: f32) -> Vec<f32> {
    let mut e = eng();
    setup(&mut e);
    for (id, v) in [(102, 1.0), (180, 1.0), (181, 1.0), (182, 300.0), (1800, wheel)] {
        e.set_param(id, v);
    }
    e.note_on(45, 1.0);
    let (mut l, mut r) = ([0.0_f32; 240], [0.0_f32; 240]);
    let mut out = Vec::new();
    for _ in 0..60 {
        e.process_block(&mut l, &mut r);
        out.extend_from_slice(&l);
    }
    out
}

fn brightness(x: &[f32]) -> f32 {
    let d: f32 = x.windows(2).map(|w| (w[1] - w[0]) * (w[1] - w[0])).sum();
    d / x.iter().map(|v| v * v).sum::<f32>().max(1e-12)
}

fn wheel_rows(e: &BassSynthEngine) -> usize {
    let w = src(WHEEL);
    e.params
        .mod_slots
        .iter()
        .filter(|m| m.source != ModSource::None && (m.source == w || m.aux == w))
        .count()
}

fn opens(setup: &dyn Fn(&mut BassSynthEngine)) -> bool {
    let (down, up) = (filter_one_tone(setup, 0.0), filter_one_tone(setup, 1.0));
    brightness(&up) > 1.5 * brightness(&down)
}

fn same(setup: &dyn Fn(&mut BassSynthEngine)) -> bool {
    let (down, up) = (filter_one_tone(setup, 0.0), filter_one_tone(setup, 1.0));
    down.iter().zip(&up).all(|(a, b)| a.to_bits() == b.to_bits())
}

#[test]
fn an_unrouted_wheel_opens_filter_one_until_a_row_routes_it() {
    assert!(opens(&|_| {}), "no row: the wheel opens Filter 1");
    assert!(same(&|e| {
        e.mod_set_depth(src(WHEEL), 117, 0.0).unwrap();
    }));
    for bypass in [false, true] {
        assert!(same(&|e| {
            let s = e.mod_set_depth(src(LFO1), 117, 0.0).unwrap().unwrap();
            e.params.mod_slots[s].aux = src(WHEEL);
            e.params.mod_slots[s].bypass = bypass;
        }));
    }
    let mut e = eng();
    e.set_param(1800, 1.0);
    render(&mut e, 4800);
    assert_eq!(wheel_rows(&e), 0, "the default route is not a matrix row");
    assert_eq!(e.mod_dest_value(182), 0.0);
}

#[test]
fn the_default_wheel_route_stays_virtual_through_save_and_reload() {
    let mut e = eng();
    e.set_param(180, 1.0);
    let text = e.export_patch();
    let load = |e: &mut BassSynthEngine| assert!(e.import_patch(&text));
    let mut back = eng();
    load(&mut back);
    assert_eq!(wheel_rows(&back), 0);
    assert_eq!(back.export_patch(), text);
    assert!(opens(&load));

    let s = e.mod_set_depth(src(WHEEL), 183, 0.3).unwrap().unwrap();
    let text = e.export_patch();
    assert!(back.import_patch(&text));
    assert_eq!(wheel_rows(&back), 1);
    assert_eq!(back.params.mod_slots[s], e.params.mod_slots[s]);
    assert_eq!(back.export_patch(), text);
    assert!(back.import_patch(&back.export_patch()));
    assert_eq!(wheel_rows(&back), 1);
}

#[test]
fn source_tab_bypasses_one_destination() {
    let mut e = eng();
    let a = e.mod_assign(src(LFO1), 118).unwrap();
    let b = e.mod_assign(src(LFO1), 138).unwrap();
    assert_eq!(e.mod_route_bypass(src(LFO1), 138, true), 1);
    assert_eq!(
        (e.params.mod_slots[a].bypass, e.params.mod_slots[b].bypass),
        (false, true)
    );
    assert_eq!(e.mod_route_bypass(src(MACRO1), 118, true), 0);
    assert_eq!(e.mod_source_bypass(src(LFO1), true), 2);
    assert_eq!(e.mod_source_remove(src(LFO1)), 2);
    assert!(!e.mod_slot_used(a) && !e.mod_slot_used(b));
    e.mod_assign(src(LFO1), 118).unwrap();
    e.mod_assign(src(MACRO1), 118).unwrap();
    e.mod_assign(src(MACRO1), 138).unwrap();
    assert_eq!(e.mod_dest_remove(118), 2);
    assert_eq!(e.mod_find(src(MACRO1), 138), Some(2));
}

#[test]
fn import_source_ids_map_onto_ours() {
    let names = [
        (0, ModSource::None),
        (1, ModSource::ModWheel),
        (2, ModSource::Env1),
        (5, ModSource::Env4),
        (6, ModSource::Lfo1),
        (15, ModSource::Lfo10),
        (16, ModSource::Velocity),
        (17, ModSource::NotePitch),
        (18, ModSource::Aftertouch),
        (19, ModSource::PolyAftertouch),
        (20, ModSource::Noise),
        (21, ModSource::NoteOnRand1),
        (24, ModSource::NoteOnAlt2),
        (25, ModSource::Macro1),
        (32, ModSource::Macro8),
        (33, ModSource::PitchBend),
        (34, ModSource::NoteExprX),
        (35, ModSource::NoteExprY),
        (36, ModSource::PolyAftertouch),
        (37, ModSource::ReleaseVelocity),
        (38, ModSource::Fixed),
        (39, ModSource::LfoY1),
        (48, ModSource::LfoY10),
        (49, ModSource::OscA),
        (51, ModSource::OscC),
        (52, ModSource::Sub),
        (53, ModSource::Filter1),
        (54, ModSource::Filter2),
        (55, ModSource::ActiveVoices),
        (56, ModSource::None),
        (58, ModSource::VoiceIndex),
        (59, ModSource::NoteOnRandDiscrete),
        (60, ModSource::None),
    ];
    for (id, want) in names {
        assert_eq!(import_source(id), want, "import source {id}");
    }
    let mapped: Vec<u32> = (0..60).filter(|&i| import_source(i) != ModSource::None).collect();
    assert_eq!(mapped.len(), 59 - 2);
}

#[test]
fn delay_link_and_sync_travel_in_the_blob_and_patch() {
    let mut c = ModCurve::default();
    c.link = true;
    c.delay = 0.5;
    c.delay_sync = true;
    c.rise_ms = 30.0;
    c.fall_ms = 90.0;
    assert_eq!(c.fall(), 30.0);
    assert!((c.delay_secs(0.5) - 0.25).abs() < 1e-6);
    let mut blob = [0.0; MOD_CURVE_BLOB_LEN];
    let n = c.write_blob(&mut blob);
    assert_eq!(ModCurve::from_blob(&blob[..n]), Some(c));
    assert_eq!(ModCurve::from_text(&c.to_text()), Some(c));
    assert_eq!(
        ModCurve::from_text("1,20,40;0,0,0;1,1,0").map(|g| (g.link, g.delay)),
        Some((false, 0.0)),
        "older patch text"
    );
    blob[4] = 99.0;
    assert_eq!(ModCurve::from_blob(&blob[..n]).unwrap().delay, MOD_DELAY_MAX_BEATS);
    let mut e = eng();
    let s = e.mod_assign(src(LFO1), 118).unwrap();
    e.mod_curves[s][0] = c;
    let mut f = eng();
    assert!(f.import_patch(&e.export_patch()));
    assert_eq!(f.mod_curves[s][0], c);
}

fn row(e: &mut BassSynthEngine, s: usize, source: u8, dest: u32, amt: f32, bipolar: bool) {
    e.params.mod_slots[s] = crate::modulation::ModSlot::to(src(source), dest, amt, bipolar);
}

#[test]
fn macro_destination_sums_its_rows_then_clamps_whatever_the_order() {
    for (a, b) in [(0, 1), (1, 0)] {
        let mut e = eng();
        e.set_param(10, 0.9);
        row(&mut e, a, 34, 10, 0.5, false);
        row(&mut e, b, 34, 10, -0.5, false);
        row(&mut e, 2, MACRO1, 118, 1.0, false);
        e.note_on(57, 1.0);
        render(&mut e, 480);
        assert!((e.mod_live[2] - 0.9).abs() < 1e-4, "rows {a},{b}: {}", e.mod_live[2]);
    }
}

#[test]
fn aux_scales_the_row_on_the_voice_path_and_inv_uses_one_minus_aux() {
    let mut e = eng();
    let s = e.mod_set_depth(src(34), 118, 0.5).unwrap().unwrap();
    e.params.mod_slots[s].aux = src(WHEEL);
    e.note_on(57, 1.0);
    for (wheel, inv, want) in [(0.0, false, 0.0), (1.0, false, 0.5), (0.25, true, 0.375)] {
        e.set_param(1800, wheel);
        e.params.mod_slots[s].aux_invert = inv;
        render(&mut e, 4800);
        assert!(
            (e.mod_live[s] - want).abs() < 1e-4,
            "wheel {wheel} inv {inv}: {}",
            e.mod_live[s]
        );
    }
}

#[test]
fn note_on_alt_one_and_two_flip_on_every_note() {
    let mut e = eng();
    row(&mut e, 0, 31, 118, 1.0, false);
    row(&mut e, 1, 32, 138, 1.0, false);
    e.note_on(40, 1.0);
    render(&mut e, 240);
    let first = (e.mod_live[0], e.mod_live[1]);
    assert!(
        (first.0 + first.1 - 1.0).abs() < 1e-6 && (first.0 == 0.0 || first.0 == 1.0),
        "{first:?}"
    );
    e.note_on(41, 1.0);
    render(&mut e, 240);
    assert_eq!((e.mod_live[0], e.mod_live[1]), (first.1, first.0));
}

#[test]
fn note_on_rand_is_shared_discrete_is_per_row_and_moves_with_the_row() {
    let mut e = eng();
    row(&mut e, 0, 28, 118, 1.0, false);
    row(&mut e, 1, 28, 138, 1.0, false);
    row(&mut e, 2, 30, 158, 1.0, false);
    row(&mut e, 3, 30, 182, 1.0, false);
    e.note_on(40, 1.0);
    render(&mut e, 240);
    let a: [f32; 4] = core::array::from_fn(|s| e.mod_live[s]);
    assert_eq!(a[0], a[1], "Rand 1 is one value per note");
    assert_ne!(a[2], a[3], "Discrete draws per row");
    assert!(e.mod_move(2, 5));
    render(&mut e, 240);
    assert_eq!(
        (e.mod_live[5], e.mod_live[2]),
        (a[2], a[3]),
        "a moved row keeps its draw"
    );
    e.note_on(41, 1.0);
    render(&mut e, 240);
    let b = [e.mod_live[0], e.mod_live[1], e.mod_live[5], e.mod_live[2]];
    assert!(
        a.iter().zip(&b).all(|(x, y)| x != y),
        "a new note draws again: {a:?} {b:?}"
    );
}

#[test]
fn release_velocity_is_zero_until_note_off() {
    let mut e = eng();
    row(&mut e, 0, 33, 118, 1.0, false);
    e.note_on(40, 1.0);
    render(&mut e, 240);
    assert_eq!(e.mod_live[0], 0.0);
    e.note_off_velocity(40, 0.7);
    render(&mut e, 240);
    assert!((e.mod_live[0] - 0.7).abs() < 1e-4, "{}", e.mod_live[0]);
}

#[test]
fn active_voices_is_full_in_mono_and_a_fraction_of_poly() {
    let mut e = eng();
    e.set_param(2, 1.0);
    row(&mut e, 0, 35, 118, 1.0, false);
    e.note_on(40, 1.0);
    render(&mut e, 240);
    assert!((e.mod_live[0] - 1.0).abs() < 1e-6, "mono: {}", e.mod_live[0]);
    let mut e = eng();
    e.set_param(2401, 8.0);
    row(&mut e, 0, 35, 118, 1.0, false);
    e.note_on(40, 1.0);
    e.note_on(45, 1.0);
    render(&mut e, 240);
    assert!((e.mod_live[0] - 0.25).abs() < 1e-6, "2 of 8: {}", e.mod_live[0]);
}

#[test]
fn voice_index_follows_allocation_order_within_poly_and_stays_in_range() {
    let mut e = eng();
    e.set_param(2401, 4.0);
    for n in 0..4 {
        e.note_on(40 + n, 1.0);
    }
    let mut idx: Vec<f32> = e.voices.iter().filter(|v| v.active).map(|v| v.voice_index).collect();
    idx.sort_by(f32::total_cmp);
    assert_eq!(idx, [0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0]);
    let mut e = eng();
    e.set_param(2401, 16.0);
    for n in 0..16 {
        e.note_on(40 + n, 1.0);
    }
    e.set_param(2401, 4.0);
    for n in 0..15 {
        e.note_off(40 + n);
    }
    render(&mut e, 48_000);
    row(&mut e, 0, 54, 118, 1.0, false);
    e.note_on(70, 1.0);
    render(&mut e, 240);
    assert!(e
        .voices
        .iter()
        .filter(|v| v.active)
        .all(|v| (0.0..=1.0).contains(&v.voice_index)));
    assert!((0.0..=1.0).contains(&e.mod_live[0]), "{}", e.mod_live[0]);
}

#[test]
fn sort_and_move_carry_the_rows_slew_state() {
    let mut e = eng();
    row(&mut e, 3, LFO1, 183, 0.5, false);
    row(&mut e, 7, MACRO1, 118, 1.0, false);
    e.mod_curves[7][0].on = true;
    e.mod_curves[7][0].rise_ms = 1000.0;
    e.note_on(57, 1.0);
    render(&mut e, 240);
    e.set_param(10, 1.0);
    render(&mut e, 4800);
    let vi = e.voices.iter().position(|v| v.active).unwrap();
    let before = e.voices[vi].mod_slew[7][0];
    assert!(before > 0.05 && before < 0.2, "rising: {before}");
    e.mod_sort(false);
    let s = e.mod_find(src(MACRO1), 118).unwrap();
    assert_ne!(s, 7);
    assert_eq!(e.voices[vi].mod_slew[s][0], before, "the slew moved with its row");
    assert!(e.mod_move(s, 9));
    assert_eq!(e.voices[vi].mod_slew[9][0], before);
}

#[test]
fn create_vibrato_swings_under_a_semitone_each_way() {
    let mut e = eng();
    let (s, _) = e.mod_vibrato().unwrap();
    assert!(e.params.mod_slots[s].bipolar && e.params.mod_slots[s].aux == src(WHEEL));
    let (lo, hi) = row_span(&e.params.mod_slots[s], false);
    assert!(
        (lo * 48.0 + 0.96).abs() < 1e-5 && (hi * 48.0 - 0.96).abs() < 1e-5,
        "+/-A/2 of 48 st: {lo} {hi}"
    );
}

#[test]
fn detune_is_centred_and_resonance_is_not() {
    let mut e = eng();
    for (dest, bi) in [(108, true), (128, true), (148, true), (183, false)] {
        let s = e.mod_assign(src(LFO1), dest).unwrap();
        assert_eq!(e.params.mod_slots[s].bipolar, bi, "{dest}");
    }
}

#[test]
fn slot_ids_are_bounds_checked() {
    assert_eq!(slot_field_id(0, 0), 800);
    assert_eq!(slot_field_id(63, 7), 3000 + 31 * 8 + 7);
    assert_eq!((slot_field_id(0, 8), slot_field_id(63, 8)), (1820, 3256 + 31));
    assert_eq!((slot_field_id(0, 9), slot_field_id(63, 9)), (2360, 3288 + 31));
    for (s, f) in [(64, 0), (0, 10), (64, 8), (64, 9), (u32::MAX, 0)] {
        assert_eq!(slot_field_id(s, f), u32::MAX, "{s} {f}");
    }
}

#[test]
fn lock_matrix_keeps_rows_through_edits_presets_and_patches() {
    let mut e = eng();
    let s = e.mod_assign(src(LFO1), 118).unwrap();
    e.mod_curves[s][0].rise_ms = 40.0;
    let text = {
        let mut f = eng();
        f.mod_assign(src(MACRO2), 138).unwrap();
        f.export_patch()
    };
    e.set_mod_locked(true);
    let (slots, curves) = (e.params.mod_slots, e.mod_curves);
    assert_eq!(e.mod_assign(src(MACRO1), 182), Err(MatrixError::Locked));
    assert_eq!(e.mod_set_depth(src(LFO1), 118, 0.1), Err(MatrixError::Locked));
    assert_eq!(e.mod_vibrato(), Err(MatrixError::Locked));
    assert!(!e.mod_move(s, 5));
    e.mod_sort(true);
    e.mod_clear(s);
    e.set_param(800 + 8 * s as u32 + 2, -1.0);
    e.set_param(1820 + s as u32, 0.2);
    e.apply_preset(1);
    assert!(e.import_patch(&text));
    e.init_patch();
    assert!(
        e.params.mod_slots == slots && e.mod_curves == curves,
        "nothing reached the matrix"
    );
    e.set_mod_locked(false);
    assert_eq!(e.mod_set_depth(src(LFO1), 118, 0.1), Ok(Some(s)));
}

#[test]
fn bipolar_amounts_load_as_saved() {
    let rows = "800=4\n801=117\n802=0.3\n803=1\n808=4\n809=118\n810=0.3\n811=0\n816=4\n817=137\n818=-0.7\n819=1\n";
    let mut f = eng();
    assert!(f.import_patch(&format!("{}\n{rows}", crate::patch::PATCH_MAGIC)));
    let amounts: Vec<f32> = f.params.mod_slots[..3].iter().map(|m| m.amount).collect();
    assert_eq!(amounts, [0.3, 0.3, -0.7]);
    let mut g = eng();
    assert!(g.import_patch(&f.export_patch()));
    assert_eq!(g.params.mod_slots[..3], f.params.mod_slots[..3], "round trip");
}

#[test]
fn velocity_reaches_the_matrix_without_a_floor() {
    let mut e = eng();
    row(&mut e, 0, VELOCITY, 118, 1.0, false);
    e.note_on(40, 0.01);
    render(&mut e, 240);
    assert!((e.mod_live[0] - 0.01).abs() < 1e-6, "{}", e.mod_live[0]);
}

#[test]
fn limit_mod_depth_on_drop_stops_at_the_end_of_the_knob() {
    let mut e = eng();
    e.limit_drop_depth = true;
    e.set_param(118, 1.0);
    e.set_param(117, 0.8);
    let a = e.mod_assign(src(LFO1), 118).unwrap();
    let b = e.mod_assign(src(LFO1), 117).unwrap();
    assert!(
        (e.params.mod_slots[a].amount - 0.2).abs() < 1e-5,
        "uni: 1 - 0.8 of the knob: {}",
        e.params.mod_slots[a].amount
    );
    assert!(
        (e.params.mod_slots[b].amount - 0.2).abs() < 1e-5,
        "bi: twice the room to the nearer end: {}",
        e.params.mod_slots[b].amount
    );
    e.set_param(200, crate::envelope::knob_to_ms(0.9));
    let t = e.mod_assign(src(LFO1), 200).unwrap();
    assert!(
        (e.params.mod_slots[t].amount - 0.1).abs() < 1e-3,
        "env times along their knob law: {}",
        e.params.mod_slots[t].amount
    );
    e.limit_drop_depth = false;
    let c = e.mod_assign(src(MACRO1), 118).unwrap();
    assert_eq!(e.params.mod_slots[c].amount, DEFAULT_DEPTH);
}

#[test]
fn envelope_extras_past_start_and_end_are_not_destinations_and_stay_out_of_osc_copy() {
    use crate::envelope::{extra_id, X_END, X_START};
    let ext = crate::envelope::EXTRA_PARAM_BASE..=crate::envelope::EXTRA_PARAM_END;
    let level = |id: u32| (0..4).any(|e| id == extra_id(e, X_START) || (e > 0 && id == extra_id(e, X_END)));
    for id in ext.clone() {
        assert_eq!(dest_kind(id), u32::from(level(id)), "{id}");
    }
    assert!((0..3).all(|o| osc_param_ids(o).iter().all(|id| !ext.contains(id))));
}

#[test]
fn mpe_y_bi_directional_rests_at_zero_and_signs_the_slide() {
    let run = |bi: bool, y: Option<f32>| {
        let mut e = eng();
        e.expr_y_bipolar = bi;
        row(&mut e, 0, 53, 118, 1.0, false);
        e.note_on(40, 1.0);
        if let Some(y) = y {
            e.set_note_expression(40, 2, y);
        }
        render(&mut e, 240);
        e.mod_live[0]
    };
    assert_eq!((run(false, None), run(false, Some(1.0))), (0.0, 1.0), "uni: x * A");
    assert_eq!(run(true, None), 0.0, "bi-directional rests at the centre");
    assert!(
        (run(true, Some(0.0)) + 1.0).abs() < 1e-6 && (run(true, Some(1.0)) - 1.0).abs() < 1e-6,
        "(2y - 1) * A"
    );
}

#[test]
fn signed_sources_add_x_times_a_uni_and_x_times_a_half_bi() {
    for (bip, gain) in [(false, 1.0), (true, 0.5)] {
        let mut e = eng();
        row(&mut e, 0, 27, 118, 1.0, bip);
        row(&mut e, 1, 52, 138, 1.0, bip);
        e.note_on(40, 1.0);
        render(&mut e, 240);
        assert_eq!(
            (e.mod_live[0], e.mod_live[1]),
            (0.0, 0.0),
            "rest adds nothing (bipolar {bip})"
        );
        e.set_param(1512, -1.0);
        e.set_note_expression(40, 1, 0.5);
        render(&mut e, 4800);
        assert!((e.mod_live[0] + gain).abs() < 1e-4, "bend down: {}", e.mod_live[0]);
        assert!(
            (e.mod_live[1] - 0.5 * gain).abs() < 1e-4,
            "MPE X half up: {}",
            e.mod_live[1]
        );
    }
}

#[test]
fn legato_notes_keep_the_row_delay_clock_and_slew_running() {
    let since = |mono: bool, legato: bool| {
        let mut e = eng();
        if mono {
            e.set_param(2, 1.0);
        }
        e.set_param(18, if legato { 1.0 } else { 0.0 });
        row(&mut e, 0, LFO1, 183, 0.5, false);
        e.note_on(40, 1.0);
        render(&mut e, 4800);
        e.note_on(43, 1.0);
        render(&mut e, 240);
        let v = e
            .voices
            .iter()
            .filter(|v| v.active && v.note == 43)
            .max_by_key(|v| v.age)
            .unwrap();
        v.since_on
    };
    assert!(since(true, true) > 0.1, "MONO + LEGATO: the clock runs on");
    assert!(since(true, false) < 0.01, "MONO retrigger restarts it");
    assert!(
        since(false, true) > 0.1,
        "a paraphonic legato note joins the held voice's clock"
    );
    assert!(since(false, false) < 0.01);
}

#[test]
fn warp_swap_moves_modes_amounts_spreads_and_rows() {
    use crate::modulation::ModSlot;
    use crate::osc::WarpMode;
    let mut e = eng();
    for (id, v) in [
        (133, 1.0),
        (134, 0.4),
        (135, 22.0),
        (136, 0.7),
        (2524, 0.2),
        (2525, 0.9),
    ] {
        e.set_param(id, v);
    }
    let rows = [(0, 134), (1, 136), (2, 2525), (40, 134), (3, 114)];
    for (s, dest) in rows {
        e.params.mod_slots[s] = ModSlot::to(src(LFO1), dest, 0.5, false);
    }
    for (id, v) in e.warp_swap_changes(1) {
        e.set_param(id, v);
    }
    let o = e.params.osc_params[1];
    assert_eq!((o.warp1_mode, o.warp2_mode), (WarpMode::HardClip, WarpMode::Sync));
    assert_eq!((o.warp1_amt, o.warp2_amt), (0.7, 0.4));
    assert_eq!((o.uni_warp1, o.uni_warp2), (0.9, 0.2));
    let dests: Vec<u32> = rows.iter().map(|&(s, _)| e.params.mod_slots[s].dest).collect();
    assert_eq!(
        dests,
        [136, 134, 2524, 136, 114],
        "rows follow their warp; OSC A's row stays"
    );
    assert!(e.params.mod_slots.iter().all(|m| m.amount == 0.0 || m.amount == 0.5));
    // Swapping twice is a no-op
    for (id, v) in e.warp_swap_changes(1) {
        e.set_param(id, v);
    }
    assert_eq!(e.params.osc_params[1].warp1_mode, WarpMode::Sync);
    assert_eq!(e.params.mod_slots[0].dest, 134);
}

#[test]
fn warp_swap_moves_each_slot_cross_mod_source_and_fm_law() {
    use crate::osc_opts::{opt_id, FM_EXP, K_FM2, K_SRC1, K_SRC2, XSRC_NOISE};
    let mut e = eng();
    e.set_param(opt_id(1, K_SRC1), XSRC_NOISE as f32);
    e.set_param(opt_id(1, K_FM2), FM_EXP as f32);
    for (id, v) in e.warp_swap_changes(1) {
        e.set_param(id, v);
    }
    let o = e.params.osc_params[1].opts;
    assert_eq!(o.src, [0, XSRC_NOISE]);
    assert_eq!(o.fm_law, [FM_EXP, 0]);
    assert_eq!(e.get_param(opt_id(1, K_SRC2)), XSRC_NOISE as f32);
}

#[test]
fn warp_var_fader_shows_only_while_a_slot_is_on_sync() {
    let mut e = eng();
    assert!(!e.warp_var_shown(0));
    e.set_param(115, 1.0);
    assert!(e.warp_var_shown(0) && !e.warp_var_shown(1));
    e.set_param(115, 2.0);
    e.set_param(113, 1.0);
    assert!(e.warp_var_shown(0));
    assert!(!e.warp_var_shown(3));
}

#[test]
fn osc_cycle_preview_shows_the_warp_and_marks_the_phase() {
    let mut e = eng();
    e.set_param(106, 0.0);
    // The engine builds the playing table's levels at the start of a block
    let (mut l, mut r) = ([0.0_f32; 128], [0.0_f32; 128]);
    e.process_block(&mut l, &mut r);
    let mut dry = vec![0.0_f32; 256];
    let mut wet = vec![0.0_f32; 256];
    e.osc_cycle_preview(0, &mut dry);
    e.set_param(113, 1.0);
    e.set_param(114, 0.5);
    e.set_param(111, 0.25);
    let mark = e.osc_cycle_preview(0, &mut wet);
    assert_eq!(mark, 64);
    let d: f32 = dry.iter().zip(&wet).map(|(a, b)| (a - b).abs()).sum::<f32>() / 256.0;
    assert!(d > 0.1, "the 2D view follows the warp: {d}");
    assert!(dry.iter().any(|v| v.abs() > 0.5), "the table is drawn");
}

#[test]
fn osc_cycle_preview_draws_the_table_before_any_block() {
    let mut e = eng();
    e.set_param(120, 1.0);
    e.set_param(121, 0.0);
    e.set_param(122, 6.0);
    let mut cold = vec![0.0_f32; 64];
    e.osc_cycle_preview(1, &mut cold);
    assert!(cold.iter().any(|v| v.abs() > 0.3), "the 2D view needs no built levels");
    let (mut l, mut r) = ([0.0_f32; 128], [0.0_f32; 128]);
    e.process_block(&mut l, &mut r);
    let mut warm = vec![0.0_f32; 64];
    e.osc_cycle_preview(1, &mut warm);
    let dot = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>();
    let corr = dot(&cold, &warm) / (dot(&cold, &cold) * dot(&warm, &warm)).sqrt();
    assert!(corr > 0.9, "the same shape once the levels are built: {corr}");
}

#[test]
fn apply_and_delete_macros_bakes_their_offsets_into_the_knobs() {
    use crate::param_meta::{from_norm, meta, to_norm};
    let mut e = eng();
    e.set_param(182, 1000.0);
    e.set_param(10, 0.5);
    e.set_param(11, 1.0);
    let cut = e.mod_set_depth(src(MACRO1), 182, 0.4).unwrap().unwrap();
    let pan = e.mod_assign(src(MACRO2), 117).unwrap();
    e.params.mod_slots[pan].amount = 1.0;
    let lfo = e.mod_set_depth(src(LFO1), 118, 0.3).unwrap().unwrap();
    let off = e.mod_set_depth(src(MACRO1), 183, 0.5).unwrap().unwrap();
    e.params.mod_slots[off].bypass = true;
    let res = e.get_param(183);
    let m = meta(182).unwrap();
    let want_cut = from_norm(m, to_norm(m, 1000.0) + 0.2);
    assert!((e.mod_dest_value(182) - 0.2).abs() < 1e-6);

    e.set_mod_locked(true);
    assert_eq!(e.mod_apply_macros(), Err(MatrixError::Locked));
    assert_eq!(e.get_param(182), 1000.0, "a locked matrix keeps everything");
    e.set_mod_locked(false);

    assert_eq!(e.mod_apply_macros(), Ok(3), "every macro row goes, bypassed ones too");
    assert!(
        (e.get_param(182) - want_cut).abs() < 1e-3 * want_cut,
        "{} vs {want_cut}",
        e.get_param(182)
    );
    assert!(
        (e.get_param(117) - 1.0).abs() < 1e-5,
        "bipolar macro at the top: {}",
        e.get_param(117)
    );
    assert_eq!(e.get_param(183), res, "a bypassed row adds nothing");
    for s in [cut, pan, off] {
        assert!(!e.mod_slot_used(s), "row {s} removed");
    }
    assert!(
        e.params.mod_slots[lfo].source == src(LFO1) && e.params.mod_slots[lfo].dest == 118,
        "other rows stay"
    );
    assert_eq!(e.mod_apply_macros(), Ok(0));
}
