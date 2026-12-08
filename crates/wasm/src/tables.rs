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

#[no_mangle]
pub extern "C" fn engine_norm_to_freq(t: f32) -> f32 {
    bass_synth_dsp::math::norm_to_freq(t)
}

#[no_mangle]
pub extern "C" fn engine_freq_to_norm(hz: f32) -> f32 {
    bass_synth_dsp::math::freq_to_norm(hz)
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
            fx_curve(&host.engine.fx_params, k, host.engine.sample_rate, &mut b[..n]);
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
