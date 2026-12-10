//! Assigning modulation on the page: what a knob shows for the selected source tab (ring, depth handle), the
//! depth readout in the control's own units, the depth reset, and which colour family and module label a source
//! belongs to. Rows are made and edited by the matrix exports (`mod_assign`, `mod_drag_depth`, ...).

use crate::{write_text, WasmHost};
use bass_synth_dsp::matrix::{self, MatrixError, KNOB_ROUTE_STRIDE};
use bass_synth_dsp::mod_link::{self, ArmTap, Armed, Tapped};
use bass_synth_dsp::modulation::{ModSource, SourceKind, NUM_MOD_SLOTS, NUM_MOD_SOURCES};
use bass_synth_dsp::param_meta;
use bass_synth_dsp::ui_law::{self, Readout};

/// Per modulated control: [dest, slot of the selected source (-1 none), its depth, low, high, low and high of the
/// other sources together, flags, number of other sources]. Low / high are knob fractions from the value.
/// Flags: 1 selected row bypassed, 2 negative depth, 4 the selected source drives it, 8 its row has an aux
/// source, 16 another source moves it, 32 its row is bipolar.
pub const KNOB_STATE_STRIDE: usize = 9;
const ROW_BYPASSED: u32 = 1;
const ROW_SELECTED: u32 = 4;
const STATE_OTHERS_LIVE: u32 = 16;
const STATE_BIPOLAR: u32 = 32;

fn src(v: u32) -> ModSource {
    ModSource::from_u8(v.min(255) as u8)
}

/// Colour family of a source: 0 none, 1 envelope, 2 LFO, 3 macro, 4 note and performance, 5 dynamic EQ,
/// 6 oscillator and filter outputs.
fn source_group(source: ModSource) -> u32 {
    match source.kind() {
        SourceKind::None => 0,
        SourceKind::Env(_) => 1,
        SourceKind::Lfo(_) | SourceKind::LfoY(_) => 2,
        SourceKind::Macro(_) => 3,
        SourceKind::Eq(_) => 5,
        SourceKind::Follow(_) => 6,
        _ => 4,
    }
}

#[no_mangle]
pub extern "C" fn mod_source_group(source: u32) -> u32 {
    source_group(src(source))
}

/// CSS colour token of each family (styles/app.css), by `source_group`.
const GROUP_TOKENS: [&str; 7] = [
    "--mod-off",
    "--mod-env",
    "--mod-lfo",
    "--mod-macro",
    "--mod-key",
    "--mod-eq",
    "--mod-osc",
];
/// Fixed colour of each family for canvas drawing, by `source_group`; no source draws as an LFO.
const GROUP_HEX: [&str; 7] = [
    "#2ba6e1", "#f2a33a", "#2ba6e1", "#c77dff", "#ff6b8b", "#4fd1a5", "#e8d35a",
];

pub(crate) fn source_hex(source: u32) -> &'static str {
    GROUP_HEX[source_group(src(source)) as usize]
}

/// CSS colour of a source's family (`var(--mod-...)`) into the UI text buffer; returns the byte length.
#[no_mangle]
pub extern "C" fn mod_source_color(source: u32) -> usize {
    crate::ui_law::put(&format!("var({})", GROUP_TOKENS[source_group(src(source)) as usize]))
}

/// Macro a source is (0-based), or -1 when it is not a macro.
#[no_mangle]
pub extern "C" fn mod_macro_of(source: u32) -> i32 {
    match src(source).kind() {
        SourceKind::Macro(m) => m as i32,
        _ => -1,
    }
}

/// Source a module label carries: `kind` 0 OSC A/B/C (`index` 0..3), 1 SUB, 2 NOISE, 3 FILTER 1/2 (`index` 0..2).
/// 0 when there is none.
#[no_mangle]
pub extern "C" fn mod_module_source(kind: u32, index: u32) -> u32 {
    let follow = match (kind, index) {
        (0, 0..=2) => index as usize,
        (1, _) => 3,
        (2, _) => 4,
        (3, 0..=1) => 5 + index as usize,
        _ => return 0,
    };
    (1..NUM_MOD_SOURCES as u32)
        .find(|&s| src(s).kind() == SourceKind::Follow(follow))
        .unwrap_or(0)
}

#[no_mangle]
pub extern "C" fn mod_knob_state_stride() -> u32 {
    KNOB_STATE_STRIDE as u32
}

/// Folds halo rows (`KNOB_ROUTE_STRIDE` each, from `mod_knob_view`) into one record per destination.
fn knob_states(rows: &[f32], dst: &mut [f32]) -> usize {
    const S: usize = KNOB_STATE_STRIDE;
    let mut n = 0;
    for r in rows.chunks_exact(KNOB_ROUTE_STRIDE) {
        let at = match (0..n).find(|&k| dst[k * S] == r[0]) {
            Some(k) => k,
            None => {
                if dst.len() < (n + 1) * S {
                    break;
                }
                dst[n * S..(n + 1) * S].copy_from_slice(&[r[0], -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
                n += 1;
                n - 1
            }
        };
        let e = &mut dst[at * S..(at + 1) * S];
        let row_flags = r[7] as u32;
        let mut flags = e[7] as u32;
        if row_flags & ROW_SELECTED != 0 && flags & ROW_SELECTED == 0 {
            e[1] = r[1];
            e[2] = r[3];
            e[3] = r[5];
            e[4] = r[6];
            flags |= row_flags & 15;
            if r[4] >= 0.5 {
                flags |= STATE_BIPOLAR;
            }
        } else {
            if row_flags & ROW_BYPASSED == 0 && (r[5] != 0.0 || r[6] != 0.0) {
                e[5] += r[5];
                e[6] += r[6];
                flags |= STATE_OTHERS_LIVE;
            }
            e[8] += 1.0;
        }
        e[7] = flags as f32;
    }
    n
}

/// What each modulated control shows while source tab `selected` is open, into the ext PCM buffer
/// (`KNOB_STATE_STRIDE` floats per control); returns the control count.
#[no_mangle]
pub unsafe extern "C" fn mod_knob_state(ptr: *mut WasmHost, selected: u32) -> usize {
    let host = &mut *ptr;
    let mut rows = [0.0_f32; NUM_MOD_SLOTS * KNOB_ROUTE_STRIDE];
    let n = host.engine.mod_knob_view(src(selected), &mut rows);
    knob_states(&rows[..n * KNOB_ROUTE_STRIDE], &mut host.ext_pcm)
}

/// "+50.0 %", then for a continuous control a tab and the values the row reaches from `value`.
fn depth_text(dest: u32, value: f32, depth: f32, lo: f32, hi: f32) -> String {
    let pct = if depth.abs() < 0.0005 { 0.0 } else { depth * 100.0 };
    let mut s = format!("{pct:+.1} %");
    let Some(m) = param_meta::meta(dest) else { return s };
    if matrix::dest_kind(dest) != 1 {
        return s;
    }
    let t = param_meta::to_norm(m, value);
    s.push('\t');
    ui_law::readout(m, param_meta::from_norm(m, t + lo), Readout::Knob, &mut s);
    s.push_str(" … ");
    ui_law::readout(m, param_meta::from_norm(m, t + hi), Readout::Knob, &mut s);
    s
}

/// Depth readout of the row from `source` into `dest` into the text buffer (see `depth_text`); returns the
/// byte length, 0 when there is no such row.
#[no_mangle]
pub unsafe extern "C" fn mod_depth_text(ptr: *mut WasmHost, source: u32, dest: u32) -> usize {
    let host = &mut *ptr;
    let mut rows = [0.0_f32; NUM_MOD_SLOTS * KNOB_ROUTE_STRIDE];
    let n = host.engine.mod_knob_view(src(source), &mut rows);
    let row = rows[..n * KNOB_ROUTE_STRIDE]
        .chunks_exact(KNOB_ROUTE_STRIDE)
        .find(|r| r[0] == dest as f32 && r[7] as u32 & ROW_SELECTED != 0);
    let text = match row {
        Some(r) => depth_text(dest, host.engine.get_param(dest), r[3], r[5], r[6]),
        None => String::new(),
    };
    write_text(host, &text)
}

/// The depth handle's reset: the row from `source` into `dest` goes back to the depth a drop gives. Returns the
/// row's slot or a negative `MatrixError` code (no such row: `Empty`).
#[no_mangle]
pub unsafe extern "C" fn mod_depth_reset(ptr: *mut WasmHost, source: u32, dest: u32) -> i32 {
    let host = &mut *ptr;
    let e = &mut host.engine;
    if e.mod_find(src(source), dest).is_none() {
        return MatrixError::Empty.code();
    }
    let depth = e.mod_drop_depth(dest);
    match e.mod_set_depth(src(source), dest, depth) {
        Ok(Some(s)) => s as i32,
        Ok(None) => MatrixError::Empty.code(),
        Err(err) => err.code(),
    }
}

/// Source of macro `m` (0-based), 0 when there is no such macro.
#[no_mangle]
pub extern "C" fn mod_macro_source(m: u32) -> u32 {
    mod_link::macro_source(m as usize).map_or(0, |s| s as u32)
}

/// Index of a source within its family: the envelope, LFO or macro number from 0; -1 for any other source.
#[no_mangle]
pub extern "C" fn mod_source_index(source: u32) -> i32 {
    match src(source).kind() {
        SourceKind::Env(i) | SourceKind::Lfo(i) | SourceKind::Macro(i) => i as i32,
        _ => -1,
    }
}

fn link_code(r: Result<mod_link::Link, MatrixError>) -> i32 {
    r.map_or_else(MatrixError::code, |l| l.code())
}

/// Links `source` to `dest` as a drop does: the new row's slot + 1, 0 when the pair already had a row (kept as it
/// is), or a negative `MatrixError` code. The page keeps an undo step only for a result above 0.
#[no_mangle]
pub unsafe extern "C" fn mod_link(ptr: *mut WasmHost, source: u32, dest: u32) -> i32 {
    let host = &mut *ptr;
    link_code(host.engine.mod_link(src(source), dest))
}

/// Control `dest` dropped on macro `m`: coded like `mod_link`; the source is `mod_macro_source(m)`.
#[no_mangle]
pub unsafe extern "C" fn mod_macro_drop(ptr: *mut WasmHost, dest: u32, m: u32) -> i32 {
    let host = &mut *ptr;
    link_code(host.engine.mod_macro_drop(m as usize, dest).map(|(_, l)| l))
}

fn armed_end(kind: u32, id: u32) -> Option<Armed> {
    match kind {
        1 => Some(Armed::Source(src(id))),
        2 => Some(Armed::Control(id)),
        _ => None,
    }
}

/// A tap while one end of a link is armed (`armed_kind` 0 none, 1 source, 2 control; `tap_kind` 1 source,
/// 2 control): 0 ignore it, 1 link the two ends, 2 the tapped end becomes the armed one.
#[no_mangle]
pub extern "C" fn mod_arm_tap(armed_kind: u32, armed_id: u32, tap_kind: u32, tap_id: u32) -> u32 {
    let tap = match tap_kind {
        1 => Tapped::Source(src(tap_id)),
        2 => Tapped::Control(tap_id),
        _ => return 0,
    };
    match mod_link::arm_tap(armed_end(armed_kind, armed_id), tap) {
        ArmTap::Ignore => 0,
        ArmTap::Link(..) => 1,
        ArmTap::Rearm => 2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matrix::{
        mod_assign, mod_dest_remove, mod_drag_depth, mod_pref_set, mod_route_bypass, mod_source_counts,
    };
    use crate::{engine_create, engine_destroy, engine_set_param};

    const S: usize = KNOB_STATE_STRIDE;
    const LFO1: u32 = ModSource::Lfo1 as u32;
    const ENV2: u32 = ModSource::Env2 as u32;
    const MACRO1: u32 = ModSource::Macro1 as u32;

    fn first_dest() -> u32 {
        (1..4096).find(|&id| matrix::dest_kind(id) == 1 && id != 4).unwrap()
    }

    unsafe fn state(e: *mut WasmHost, selected: u32, dest: u32) -> Option<[f32; S]> {
        let n = mod_knob_state(e, selected);
        let host = &*e;
        host.ext_pcm[..n * S]
            .chunks_exact(S)
            .find(|r| r[0] == dest as f32)
            .map(|r| r.try_into().unwrap())
    }

    unsafe fn text(e: *mut WasmHost, n: usize) -> String {
        let host = &*e;
        String::from_utf8_lossy(&host.text[..n]).into_owned()
    }

    #[test]
    fn sources_fall_into_colour_families() {
        assert_eq!(mod_source_group(0), 0);
        assert_eq!(mod_source_group(ENV2), 1);
        assert_eq!(mod_source_group(ModSource::Env4 as u32), 1);
        assert_eq!(mod_source_group(LFO1), 2);
        assert_eq!(mod_source_group(ModSource::LfoY3 as u32), 2);
        assert_eq!(mod_source_group(ModSource::Macro8 as u32), 3);
        assert_eq!(mod_source_group(ModSource::Velocity as u32), 4);
        assert_eq!(mod_source_group(ModSource::PitchBend as u32), 4);
        assert_eq!(mod_source_group(ModSource::EqInput as u32), 5);
        assert_eq!(mod_source_group(ModSource::Filter2 as u32), 6);
        for s in 1..NUM_MOD_SOURCES as u32 {
            assert!((1..=6).contains(&mod_source_group(s)), "{s}");
        }
    }

    #[test]
    fn families_have_a_css_token_and_a_canvas_colour() {
        let text = |n: usize| unsafe {
            String::from_utf8_lossy(std::slice::from_raw_parts(crate::ui_law::ui_text_ptr(), n)).into_owned()
        };
        assert_eq!(text(mod_source_color(ENV2)), "var(--mod-env)");
        assert_eq!(text(mod_source_color(0)), "var(--mod-off)");
        assert_eq!(text(mod_source_color(ModSource::Filter2 as u32)), "var(--mod-osc)");
        assert_eq!(text(mod_source_color(9999)), "var(--mod-off)");
        let page = [
            "#2ba6e1", "#f2a33a", "#f2a33a", "#f2a33a", "#2ba6e1", "#2ba6e1", "#2ba6e1", "#2ba6e1", "#c77dff",
            "#c77dff", "#c77dff", "#c77dff", "#ff6b8b", "#ff6b8b", "#f2a33a",
        ];
        for (s, hex) in page.iter().enumerate() {
            assert_eq!(source_hex(s as u32), *hex, "{s}");
        }
        assert_eq!(source_hex(ModSource::EqInput as u32), "#4fd1a5");
        assert_eq!(source_hex(ModSource::OscA as u32), "#e8d35a");
        assert_eq!(source_hex(ModSource::LfoY3 as u32), "#2ba6e1");
        assert_eq!(source_hex(ModSource::PitchBend as u32), "#ff6b8b");
    }

    #[test]
    fn macros_know_their_index() {
        assert_eq!(mod_macro_of(MACRO1), 0);
        assert_eq!(mod_macro_of(ModSource::Macro8 as u32), 7);
        assert_eq!(mod_macro_of(LFO1), -1);
        assert_eq!(mod_macro_of(0), -1);
        assert_eq!(mod_macro_of(9999), -1);
    }

    #[test]
    fn module_labels_carry_their_output_source() {
        assert_eq!(mod_module_source(0, 0), ModSource::OscA as u32);
        assert_eq!(mod_module_source(0, 2), ModSource::OscC as u32);
        assert_eq!(mod_module_source(1, 0), ModSource::Sub as u32);
        assert_eq!(mod_module_source(2, 0), ModSource::Noise as u32);
        assert_eq!(mod_module_source(3, 1), ModSource::Filter2 as u32);
        assert_eq!(mod_module_source(0, 3), 0);
        assert_eq!(mod_module_source(3, 2), 0);
        assert_eq!(mod_module_source(9, 0), 0);
    }

    #[test]
    fn rows_fold_into_one_record_per_control() {
        // [dest, slot, source, depth, bipolar, lo, hi, flags, others]
        let rows = [
            [20.0, 0.0, 4.0, 0.5, 0.0, 0.0, 0.5, 4.0, 2.0],
            [20.0, 1.0, 1.0, -0.2, 0.0, -0.2, 0.0, 2.0, 2.0],
            [20.0, 2.0, 8.0, 0.4, 0.0, 0.0, 0.4, 1.0, 2.0],
            [30.0, 3.0, 1.0, 0.3, 1.0, -0.15, 0.15, 0.0, 0.0],
            [40.0, 5.0, 4.0, -0.6, 1.0, -0.3, 0.3, 4.0 + 2.0 + 1.0 + 8.0, 0.0],
        ]
        .concat();
        let mut out = [9.0_f32; 4 * S];
        assert_eq!(knob_states(&rows, &mut out), 3);
        assert_eq!(out[..S], [20.0, 0.0, 0.5, 0.0, 0.5, -0.2, 0.0, 20.0, 2.0]);
        assert_eq!(out[S..2 * S], [30.0, -1.0, 0.0, 0.0, 0.0, -0.15, 0.15, 16.0, 1.0]);
        assert_eq!(out[2 * S..3 * S], [40.0, 5.0, -0.6, -0.3, 0.3, 0.0, 0.0, 47.0, 0.0]);
        assert_eq!(knob_states(&rows, &mut out[..S + 1]), 1);
        assert_eq!(knob_states(&[], &mut out), 0);
    }

    #[test]
    fn a_dropped_source_shows_on_the_knob_and_reads_out() {
        unsafe {
            let e = engine_create(48_000.0);
            let dest = first_dest();
            mod_dest_remove(e, dest);
            assert!(state(e, LFO1, dest).is_none());
            assert_eq!(mod_depth_text(e, LFO1, dest), 0);
            assert_eq!(mod_depth_reset(e, LFO1, dest), MatrixError::Empty.code());

            let slot = mod_assign(e, LFO1, dest);
            assert!(slot >= 0);
            let st = state(e, LFO1, dest).unwrap();
            assert_eq!(st[1], slot as f32);
            assert_eq!(st[2], matrix::DEFAULT_DEPTH);
            assert!(st[4] > st[3]);
            assert_eq!(st[7] as u32 & ROW_SELECTED, ROW_SELECTED);
            assert_eq!(st[8], 0.0);

            let other = state(e, ENV2, dest).unwrap();
            assert_eq!(other[1], -1.0);
            assert_eq!(other[7] as u32, STATE_OTHERS_LIVE);
            assert_eq!((other[5], other[6]), (st[3], st[4]));
            assert_eq!(other[8], 1.0);

            assert_eq!(mod_route_bypass(e, LFO1, dest, 1), 1);
            assert_eq!(state(e, LFO1, dest).unwrap()[7] as u32 & ROW_BYPASSED, ROW_BYPASSED);
            assert_eq!(state(e, ENV2, dest).unwrap()[7] as u32, 0);
            assert_eq!(mod_route_bypass(e, LFO1, dest, 0), 1);

            assert_eq!(mod_drag_depth(e, LFO1, dest, -0.25), slot);
            let st = state(e, LFO1, dest).unwrap();
            assert_eq!(st[2], -0.25);
            assert_eq!(st[7] as u32 & 2, 2);
            let t = text(e, mod_depth_text(e, LFO1, dest));
            let (depth, range) = t.split_once('\t').unwrap();
            assert_eq!(depth, "-25.0 %");
            assert!(range.contains(" … "), "{range}");
            assert_eq!(mod_depth_text(e, MACRO1, dest), 0);

            assert_eq!(mod_depth_reset(e, LFO1, dest), slot);
            assert_eq!(state(e, LFO1, dest).unwrap()[2], matrix::DEFAULT_DEPTH);
            engine_destroy(e);
        }
    }

    #[test]
    fn reset_follows_the_drop_depth_preference() {
        unsafe {
            let e = engine_create(48_000.0);
            let dest = first_dest();
            let m = param_meta::meta(dest).unwrap();
            mod_dest_remove(e, dest);
            let slot = mod_assign(e, LFO1, dest);
            mod_pref_set(e, 0, 1);
            engine_set_param(e, dest, m.max);
            assert_eq!(mod_depth_reset(e, LFO1, dest), slot);
            let depth = state(e, LFO1, dest).unwrap()[2];
            assert!((0.0..matrix::DEFAULT_DEPTH).contains(&depth), "{depth}");
            engine_destroy(e);
        }
    }

    #[test]
    fn the_wheel_strip_links_a_mod_wheel_row_and_counts_it() {
        unsafe {
            let e = engine_create(48_000.0);
            let wheel = crate::ids::source_id_wheel();
            assert_eq!(wheel, ModSource::ModWheel as u32);
            let dest = first_dest();
            mod_dest_remove(e, dest);
            assert_eq!(mod_arm_tap(1, wheel, 2, dest), 1, "armed wheel, tapped control: link");
            mod_source_counts(e);
            let had = (&(*e).ext_pcm)[wheel as usize];
            let made = mod_link(e, wheel, dest);
            assert!(made > 0, "{made}");
            assert_eq!(
                (&(*e).engine.params.mod_slots)[made as usize - 1].source,
                ModSource::ModWheel
            );
            mod_source_counts(e);
            assert_eq!((&(*e).ext_pcm)[wheel as usize], had + 1.0, "the strip's badge");
            assert_eq!(mod_link(e, wheel, dest), 0, "dragged again: kept");
            engine_destroy(e);
        }
    }

    #[test]
    fn a_control_dropped_on_a_macro_reports_a_new_row_then_a_kept_one() {
        unsafe {
            let e = engine_create(48_000.0);
            let dest = (18..4096).find(|&id| matrix::dest_kind(id) == 1).unwrap();
            mod_dest_remove(e, dest);
            let made = mod_macro_drop(e, dest, 1);
            assert!(made > 0, "{made}");
            assert_eq!(mod_macro_drop(e, dest, 1), 0);
            let st = state(e, mod_macro_source(1), dest).unwrap();
            assert_eq!(st[1], (made - 1) as f32);
            assert_eq!(mod_macro_drop(e, dest, 99), MatrixError::BadSource.code());
            assert!(mod_link(e, LFO1, dest) > 0);
            assert_eq!(mod_link(e, LFO1, dest), 0);
            engine_destroy(e);
        }
    }

    #[test]
    fn taps_while_armed_link_or_rearm() {
        let dest = (18..4096).find(|&id| matrix::dest_kind(id) == 1).unwrap();
        assert_eq!(mod_macro_source(0), MACRO1);
        assert_eq!(mod_source_index(MACRO1), 0);
        assert_eq!(mod_source_index(ModSource::Lfo5 as u32), 4);
        assert_eq!(mod_source_index(ModSource::Env4 as u32), 3);
        assert_eq!(mod_source_index(ModSource::Velocity as u32), -1);
        assert_eq!(mod_macro_source(8), 0);
        assert_eq!(mod_arm_tap(1, LFO1, 2, dest), 1);
        assert_eq!(mod_arm_tap(1, LFO1, 1, ENV2), 2);
        assert_eq!(mod_arm_tap(2, dest, 1, ENV2), 1);
        assert_eq!(mod_arm_tap(0, 0, 2, dest), 0);
        assert_eq!(mod_arm_tap(1, LFO1, 3, dest), 0);
    }

    #[test]
    fn depth_text_is_signed_and_names_the_reach() {
        let dest = first_dest();
        let m = param_meta::meta(dest).unwrap();
        assert!(depth_text(dest, m.default, 0.5, 0.0, 0.5).starts_with("+50.0 %\t"));
        assert!(depth_text(dest, m.default, -0.0001, 0.0, 0.0).starts_with("+0.0 %"));
        assert_eq!(depth_text(u32::MAX, 0.0, 0.25, 0.0, 0.25), "+25.0 %");
        let whole = depth_text(dest, m.min, 1.0, 0.0, 1.0);
        let mut ends = String::new();
        ui_law::readout(m, m.min, Readout::Knob, &mut ends);
        ends.push_str(" … ");
        ui_law::readout(m, m.max, Readout::Knob, &mut ends);
        assert_eq!(whole.split_once('\t').unwrap().1, ends);
    }
}
