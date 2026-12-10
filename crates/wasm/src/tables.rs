//! Read-only engine tables for the UI (param metadata, telemetry layout, FX and filter menus) plus FX preview
//! curves, FX rack ops and oscillator source selection.
//!
//! A table is a run of f64 numbers (`engine_table_ptr/len`) and newline-separated text (`engine_table_text_ptr/len`).

use super::WasmHost;
use bass_synth_dsp::dynamic_eq::{BAND_SLOPES_DB, EDGE_SLOPES_DB};
use bass_synth_dsp::factory_fx::FX_MODULE_PRESETS;
use bass_synth_dsp::filter::{FILTER_MENU_ORDER, FILTER_TYPE_INFO};
use bass_synth_dsp::fx::curve::{fx_curve, FxCurve};
use bass_synth_dsp::fx::{fx_switch_spec, DEFAULT_FX_ORDER};
use bass_synth_dsp::modulation::is_mod_dest;
use bass_synth_dsp::osc_source::PackSample;
use bass_synth_dsp::param_meta::{param_table, FX_MODULE_NAMES, UNITS};
use std::cell::RefCell;
use std::sync::OnceLock;

pub const T_PARAMS: u32 = 0;
pub const T_UNITS: u32 = 1;
pub const T_FX_MODULES: u32 = 2;
pub const T_TELEMETRY: u32 = 3;
pub const T_FILTER_TYPES: u32 = 4;
pub const T_FX_MODULE_PRESETS: u32 = 5;
pub const T_EQ_EDGE_SLOPES: u32 = 6;
pub const T_EQ_BAND_SLOPES: u32 = 7;
const TABLE_COUNT: usize = super::ui_tables::TABLE_END;

/// Numbers per param row: id, min, max, default, step, unit index, flags, taper (`param_meta::Taper`).
pub const PARAM_ROW: usize = 8;
pub const FLAG_LOG: f64 = 4.0;
pub const FLAG_MOD_DEST: f64 = 8.0;
pub const FLAG_FX_SWITCH: f64 = 16.0;
/// Flag names of a param row; the `kind` bits hold the `param_meta::Kind`, named by `PARAM_KINDS`.
pub const PARAM_FLAGS: [(&str, f64); 4] = [
    ("kind", 3.0),
    ("log", FLAG_LOG),
    ("mod", FLAG_MOD_DEST),
    ("fxSwitch", FLAG_FX_SWITCH),
];
pub const PARAM_KINDS: [&str; 4] = ["float", "int", "enum", "bool"];

#[derive(Default)]
struct Table {
    nums: Vec<f64>,
    text: String,
}

/// f32 value as the shortest decimal that reads back to it, so 0.707 stays 0.707 in JS.
fn clean(x: f32) -> f64 {
    format!("{x}").parse().unwrap_or(x as f64)
}

fn lines<'a>(it: impl IntoIterator<Item = &'a str>) -> String {
    it.into_iter().collect::<Vec<_>>().join("\n")
}

fn params() -> Table {
    let rows = param_table();
    let mut nums = Vec::with_capacity(rows.len() * PARAM_ROW);
    for m in &rows {
        let unit = UNITS.iter().position(|u| *u == m.unit).unwrap_or(0);
        let mut flags = m.kind as u32 as f64;
        if m.log {
            flags += FLAG_LOG;
        }
        if is_mod_dest(m.id) {
            flags += FLAG_MOD_DEST;
        }
        if fx_switch_spec(m.id).is_some() {
            flags += FLAG_FX_SWITCH;
        }
        nums.extend([
            m.id as f64,
            clean(m.min),
            clean(m.max),
            clean(m.default),
            clean(m.step),
            unit as f64,
            flags,
            m.taper as u32 as f64,
        ]);
    }
    Table {
        nums,
        text: lines(rows.iter().map(|m| m.name.as_str())),
    }
}

fn build() -> Vec<Table> {
    let mut t: Vec<Table> = (0..TABLE_COUNT).map(|_| Table::default()).collect();
    t[T_PARAMS as usize] = params();
    t[T_UNITS as usize].text = lines(UNITS);
    t[T_FX_MODULES as usize] = Table {
        nums: DEFAULT_FX_ORDER.iter().map(|&m| m as f64).collect(),
        text: lines(FX_MODULE_NAMES),
    };
    let layout = &bass_synth_dsp::telemetry::LAYOUT;
    t[T_TELEMETRY as usize] = Table {
        nums: layout.iter().map(|l| l.1 as f64).collect(),
        text: lines(layout.iter().map(|l| l.0)),
    };
    let info: Vec<String> = FILTER_TYPE_INFO
        .iter()
        .map(|i| format!("{}\t{}\t{}", i.name, i.group, i.var))
        .collect();
    t[T_FILTER_TYPES as usize] = Table {
        nums: FILTER_MENU_ORDER.iter().map(|&i| i as f64).collect(),
        text: lines(info.iter().map(String::as_str)),
    };
    t[T_FX_MODULE_PRESETS as usize] = Table {
        nums: FX_MODULE_PRESETS.iter().map(|p| p.module as f64).collect(),
        text: lines(FX_MODULE_PRESETS.iter().map(|p| p.name)),
    };
    t[T_EQ_EDGE_SLOPES as usize].nums = EDGE_SLOPES_DB.iter().map(|&s| s as f64).collect();
    t[T_EQ_BAND_SLOPES as usize].nums = BAND_SLOPES_DB.iter().map(|&s| s as f64).collect();
    for (kind, (nums, text)) in super::ui_tables::tables() {
        t[kind as usize] = Table { nums, text };
    }
    t
}

fn table(kind: u32) -> Option<&'static Table> {
    static TABLES: OnceLock<Vec<Table>> = OnceLock::new();
    TABLES.get_or_init(build).get(kind as usize)
}

#[no_mangle]
pub extern "C" fn engine_table_ptr(kind: u32) -> *const f64 {
    table(kind).map_or(core::ptr::null(), |t| t.nums.as_ptr())
}

#[no_mangle]
pub extern "C" fn engine_table_len(kind: u32) -> usize {
    table(kind).map_or(0, |t| t.nums.len())
}

#[no_mangle]
pub extern "C" fn engine_table_text_ptr(kind: u32) -> *const u8 {
    table(kind).map_or(core::ptr::null(), |t| t.text.as_ptr())
}

#[no_mangle]
pub extern "C" fn engine_table_text_len(kind: u32) -> usize {
    table(kind).map_or(0, |t| t.text.len())
}

/// Frequency at 0..1 on the 20 Hz..20 kHz log scale; NaN reads as 0.
#[no_mangle]
pub extern "C" fn engine_norm_to_freq(t: f32) -> f32 {
    bass_synth_dsp::math::norm_to_freq(if t.is_nan() { 0.0 } else { t })
}

/// Position of `hz` on the 20 Hz..20 kHz log scale; NaN reads as 20 Hz.
#[no_mangle]
pub extern "C" fn engine_freq_to_norm(hz: f32) -> f32 {
    bass_synth_dsp::math::freq_to_norm(if hz.is_nan() { 20.0 } else { hz })
}

/// Position in the filter type menu (`FILTER_MENU_ORDER`) of type `id` (rounded, halves up; NaN is type 0); 0, the
/// first entry, for an unknown type.
#[no_mangle]
pub extern "C" fn filter_type_menu_pos(id: f64) -> u32 {
    let n = bass_synth_dsp::knob::round_half_up(id);
    let n = if n.is_nan() { 0.0 } else { n };
    FILTER_MENU_ORDER.iter().position(|&t| t as f64 == n).unwrap_or(0) as u32
}

pub const FX_CURVE_MAX: usize = 1024;

thread_local! {
    static FX_CURVE_BUF: RefCell<Vec<f32>> = RefCell::new(vec![0.0; FX_CURVE_MAX]);
}

/// Preview curve `kind` (see `FxCurve`) of the current rack params: `n` points (at most FX_CURVE_MAX).
#[no_mangle]
pub unsafe extern "C" fn engine_fx_curve_ptr(ptr: *mut WasmHost, kind: u32, n: usize) -> *const f32 {
    let host = &*ptr;
    FX_CURVE_BUF.with(|b| {
        let mut b = b.borrow_mut();
        if let Some(k) = FxCurve::from_u32(kind) {
            let n = n.clamp(2, FX_CURVE_MAX);
            fx_curve(&host.engine.params.fx_params, k, host.engine.sample_rate, &mut b[..n]);
        }
        b.as_ptr()
    })
}

/// Names of the `engine_fx_rack_op` ops, in op order.
pub const FX_RACK_OPS: [&str; 6] = ["init", "add", "remove", "move", "initModule", "modulePreset"];

/// FX rack edit: 0 init (empty rack), 1 add module `a` to bus `b`, 2 remove module `a`, 3 move module `a` to
/// position `b` of its bus, 4 init module `a`, 5 apply module preset `a`. Returns 1 when `op` is known.
#[no_mangle]
pub unsafe extern "C" fn engine_fx_rack_op(ptr: *mut WasmHost, op: u32, a: u32, b: u32) -> u32 {
    let e = &mut (*ptr).engine;
    let (a, b) = (a as usize, b as usize);
    match op {
        0 => e.fx_rack_init(),
        1 => e.fx_rack_add(a, b.min(255) as u8),
        2 => e.fx_rack_remove(a),
        3 => e.fx_rack_move_to(a, b),
        4 => e.fx_module_init(a),
        5 => e.apply_fx_module_preset(a),
        _ => return 0,
    }
    1
}

/// Names of the `engine_fx_slot_op` ops, in op order.
pub const FX_SLOT_OPS: [&str; 8] = ["add", "remove", "move", "duplicate", "toBus", "bypass", "edit", "step"];

/// FX slot edit on `bus`: 0 add module `a` at its end (a copy when it is already in the rack), 1 remove slot
/// `a`, 2 move slot `a` to position `b`, 3 duplicate slot `a`, 4 send slot `a` to bus `b`, 5 toggle the bypass of
/// slot `a`, 6 let the rack params edit copy slot `a`, 7 step slot `a` one place (`b` 1 down). Returns 1 when
/// the edit was made.
#[no_mangle]
pub unsafe extern "C" fn engine_fx_slot_op(ptr: *mut WasmHost, op: u32, bus: u32, a: u32, b: u32) -> u32 {
    let e = &mut (*ptr).engine;
    let bus = bus.min(2) as u8;
    let (a, b) = (a as usize, b as usize);
    (match op {
        0 => e.fx_slot_add(a, bus),
        1 => e.fx_slot_remove(bus, a),
        2 => e.fx_slot_move(bus, a, b),
        3 => e.fx_slot_duplicate(bus, a),
        4 => e.fx_slot_set_bus(bus, a, b.min(2) as u8),
        5 => e.fx_slot_bypass(bus, a),
        6 => e.fx_slot_focus(bus, a),
        7 => e.fx_slot_step(bus, a, b != 0),
        _ => false,
    }) as u32
}

/// Slot `index` of `bus` (`fx_slot_code`: module + 256 for a copy + 512 when bypassed), or -1 past the end.
#[no_mangle]
pub unsafe extern "C" fn engine_fx_slot_at(ptr: *const WasmHost, bus: u32, index: u32) -> i32 {
    (*ptr).engine.fx_slot_code(bus.min(2) as u8, index as usize)
}

/// 1 when the add menu offers module `kind`.
#[no_mangle]
pub unsafe extern "C" fn engine_fx_slot_can_add(ptr: *const WasmHost, kind: u32) -> u32 {
    (*ptr).engine.fx_slot_can_add(kind as usize) as u32
}

/// Module at position `index` of `bus` in processing order (only modules switched on), or -1.
#[no_mangle]
pub unsafe extern "C" fn engine_fx_rack_at(ptr: *const WasmHost, bus: u32, index: u32) -> i32 {
    let vis = (*ptr).engine.fx_rack_visible(bus.min(255) as u8);
    vis.get(index as usize).map_or(-1, |&m| m as i32)
}

#[no_mangle]
pub unsafe extern "C" fn engine_osc_plays_sample(ptr: *const WasmHost, osc: u32) -> u32 {
    (*ptr).engine.osc_plays_sample((osc as usize).min(2)) as u32
}

/// Settings panel `panel` of `osc` (0 unison, 1 options) into the ext PCM buffer as OSC_ROW records; returns how
/// many.
#[no_mangle]
pub unsafe extern "C" fn engine_osc_panel_rows(ptr: *mut WasmHost, osc: u32, panel: u32) -> u32 {
    let host = &mut *ptr;
    host.engine.osc_panel_view(osc as usize, panel, &mut host.ext_pcm) as u32
}

/// Pack item id (> 0) or -(factory bank + 1) of the wavetable (`sample` 0) or sample source of `osc`.
#[no_mangle]
pub unsafe extern "C" fn engine_osc_source_key(ptr: *const WasmHost, osc: u32, sample: u32) -> i32 {
    (*ptr).engine.osc_source_key((osc as usize).min(2), sample != 0)
}

#[no_mangle]
pub unsafe extern "C" fn engine_osc_select_pack_wavetable(ptr: *mut WasmHost, osc: u32, id: u32) {
    (*ptr).engine.osc_select_pack_wavetable((osc as usize).min(2), id);
}

/// `flags`: 1 looped, 2 tonal. `root` < 0 means no root (60).
#[no_mangle]
pub unsafe extern "C" fn engine_osc_select_pack_sample(
    ptr: *mut WasmHost,
    osc: u32,
    id: u32,
    flags: u32,
    root: f32,
    bpm: f32,
) {
    let s = PackSample {
        looped: flags & 1 != 0,
        tonal: flags & 2 != 0,
        root: (root >= 0.0).then_some(root),
        bpm,
    };
    (*ptr).engine.osc_select_pack_sample((osc as usize).min(2), id, s);
}

#[no_mangle]
pub unsafe extern "C" fn engine_osc_select_factory(ptr: *mut WasmHost, osc: u32, sample: u32, bank: u32) {
    (*ptr)
        .engine
        .osc_select_factory((osc as usize).min(2), sample != 0, bank);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{engine_create, engine_destroy};
    use bass_synth_dsp::fx::{M_DELAY, M_EQ};
    use bass_synth_dsp::fx_rack::{SLOT_BYPASSED, SLOT_COPY};

    #[test]
    fn frequency_scale_and_filter_menu_positions() {
        assert_eq!(engine_norm_to_freq(f32::NAN), 20.0);
        assert_eq!(engine_freq_to_norm(f32::NAN), 0.0);
        assert!((engine_norm_to_freq(1.0) - 20_000.0).abs() < 0.1);
        let first = FILTER_MENU_ORDER[0] as f64;
        assert_eq!(filter_type_menu_pos(first), 0);
        let id = FILTER_MENU_ORDER[5] as f64;
        assert_eq!(filter_type_menu_pos(id), 5);
        assert_eq!(filter_type_menu_pos(id - 0.5), 5);
        assert_eq!(filter_type_menu_pos(999.0), 0);
        let type0 = FILTER_MENU_ORDER.iter().position(|&t| t == 0).unwrap() as u32;
        assert_eq!(filter_type_menu_pos(f64::NAN), type0);
        assert_eq!(filter_type_menu_pos(-0.2), type0);
    }

    #[test]
    fn slot_ops_edit_the_list_the_shell_draws() {
        unsafe {
            let h = engine_create(48_000.0);
            engine_fx_rack_op(h, 0, 0, 0);
            let list = |h: *mut WasmHost, bus: u32| -> Vec<i32> {
                (0..)
                    .map(|i| engine_fx_slot_at(h, bus, i))
                    .take_while(|&c| c >= 0)
                    .collect()
            };
            assert!(list(h, 0).is_empty());
            assert_eq!(engine_fx_slot_op(h, 0, 0, M_DELAY as u32, 0), 1);
            assert_eq!(engine_fx_slot_op(h, 0, 0, M_EQ as u32, 0), 1);
            assert_eq!(engine_fx_slot_op(h, 3, 0, 0, 0), 1);
            let delay = M_DELAY as i32;
            assert_eq!(list(h, 0), vec![delay, delay + SLOT_COPY, M_EQ as i32]);
            assert_eq!(engine_fx_slot_op(h, 2, 0, 1, 2), 1);
            assert_eq!(engine_fx_slot_op(h, 5, 0, 2, 0), 1);
            assert_eq!(list(h, 0), vec![delay, M_EQ as i32, delay + SLOT_COPY + SLOT_BYPASSED]);
            assert_eq!(engine_fx_slot_op(h, 4, 0, 2, 1), 1);
            assert_eq!(list(h, 1), vec![delay + SLOT_COPY + SLOT_BYPASSED]);
            assert_eq!(engine_fx_slot_op(h, 6, 1, 0, 0), 1);
            assert_eq!(list(h, 1), vec![delay + SLOT_BYPASSED]);
            assert_eq!(list(h, 0), vec![delay + SLOT_COPY, M_EQ as i32]);
            assert_eq!(engine_fx_slot_op(h, 1, 0, 0, 0), 1);
            assert_eq!(list(h, 0), vec![M_EQ as i32]);
            assert_eq!(engine_fx_slot_can_add(h, M_DELAY as u32), 1);
            assert_eq!(engine_fx_slot_op(h, 9, 0, 0, 0), 0);
            assert_eq!(engine_fx_slot_op(h, 3, 0, 0, 0), 1);
            assert_eq!(list(h, 0), vec![M_EQ as i32, M_EQ as i32 + SLOT_COPY]);
            assert_eq!(engine_fx_slot_op(h, 7, 0, 0, 1), 1);
            assert_eq!(list(h, 0), vec![M_EQ as i32 + SLOT_COPY, M_EQ as i32]);
            assert_eq!(engine_fx_slot_op(h, 7, 0, 1, 1), 0, "the last slot stays put");
            assert_eq!(engine_fx_slot_op(h, 7, 0, 0, 0), 0, "the first slot stays put");
            assert_eq!(FX_SLOT_OPS[6], "edit");
            engine_destroy(h);
        }
    }
}
