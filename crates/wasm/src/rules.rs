//! Rules the page asks about instead of keeping its own: FX and EQ readouts, which params belong to the FX
//! rack, an EQ lock or an LFO, and the rack's whole-bus edits. Text and id lists go through buffers of its own.

use crate::WasmHost;
use bass_synth_dsp::factory_fx::{fx_rack_owned, FX_ON_IDS};
use bass_synth_dsp::fx_rack::{fx_bus_id, fx_bypass_id, fx_level_id, fx_order_id, fx_split_id, FX_MODULE_PARAMS};
use bass_synth_dsp::modulation::{LFO_BUSSES, LFO_BUS_PARAM_BASE, NUM_LFOS};
use bass_synth_dsp::param_meta::meta;
use bass_synth_dsp::ui_law::{self, EqReadout};
use bass_synth_dsp::BassSynthEngine;
use std::cell::RefCell;

const EQ_IDS: std::ops::RangeInclusive<u32> = 400..=751;
const EQ_BANDS: u32 = 7;

thread_local! {
    static TEXT: RefCell<String> = const { RefCell::new(String::new()) };
    static IDS: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn put_text(s: String) -> usize {
    TEXT.with(|t| {
        *t.borrow_mut() = s;
        t.borrow().len()
    })
}

pub(crate) fn put_ids(ids: Vec<u32>) -> usize {
    IDS.with(|t| {
        *t.borrow_mut() = ids;
        t.borrow().len()
    })
}

#[no_mangle]
pub extern "C" fn rules_text_ptr() -> *const u8 {
    TEXT.with(|t| t.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn rules_ids_ptr() -> *const u32 {
    IDS.with(|t| t.borrow().as_ptr())
}

/// Knob readout of FX param `id` at `v` into the rules text buffer; returns the byte length, 0 for an unknown id.
#[no_mangle]
pub extern "C" fn fx_readout(id: u32, v: f32) -> usize {
    let mut s = String::new();
    if let Some(m) = meta(id) {
        ui_law::fx_readout(m, v, &mut s);
    }
    put_text(s)
}

/// EQ editor readout of `v` as `kind` (`EqReadout`) into the rules text buffer; returns the byte length.
#[no_mangle]
pub extern "C" fn eq_readout(kind: u32, v: f32) -> usize {
    let mut s = String::new();
    if let Some(kind) = EqReadout::from_u32(kind) {
        ui_law::eq_readout(kind, v, &mut s);
    }
    put_text(s)
}

#[no_mangle]
pub extern "C" fn eq_meter_db(lin: f32) -> f32 {
    ui_law::meter_db(lin)
}

/// End of an EQ band's dynamic whisker (`ui_law::eq_band_tip_db`).
#[no_mangle]
pub extern "C" fn eq_band_tip_db(gain_db: f32, dyn_gain_db: f32) -> f32 {
    ui_law::eq_band_tip_db(gain_db, dyn_gain_db)
}

#[no_mangle]
pub extern "C" fn eq_q_handle_dist(q: f32) -> f32 {
    ui_law::eq_q_handle_dist(q)
}

/// Frequency of EQ edge filter param `id` (HP or LP freq) dragged from `start_x` to `x` px from `start_hz`;
/// `start_hz` for an unknown id.
#[no_mangle]
pub extern "C" fn eq_edge_freq_drag(id: u32, start_hz: f32, start_x: f32, x: f32) -> f32 {
    meta(id).map_or(start_hz, |m| ui_law::eq_edge_freq_drag(m, start_hz, start_x, x))
}

fn eq_ids() -> Vec<u32> {
    EQ_IDS.filter(|&id| meta(id).is_some()).collect()
}

/// Every dynamic EQ param id into the rules id buffer; returns the count.
#[no_mangle]
pub extern "C" fn eq_param_ids() -> usize {
    put_ids(eq_ids())
}

/// The band a new EQ point takes: the first one switched off, else `selected`. `on0`..`on6` are the bands' on
/// values as the engine reported them.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn eq_free_band(
    selected: u32,
    on0: f32,
    on1: f32,
    on2: f32,
    on3: f32,
    on4: f32,
    on5: f32,
    on6: f32,
) -> u32 {
    let on = [on0, on1, on2, on3, on4, on5, on6];
    (0..EQ_BANDS).find(|&b| on[b as usize] < 0.5).unwrap_or(selected)
}

/// Rack param of module `m`: `kind` 0 on switch, 1 bypass, 2 level, 3 bus, 4 splitter band; `kind` 5 is the
/// module shown at order slot `m`. 0 when there is none.
#[no_mangle]
pub extern "C" fn fx_rack_param(kind: u32, m: u32) -> u32 {
    let m = m as usize;
    if m >= FX_ON_IDS.len() {
        return 0;
    }
    match kind {
        0 => FX_ON_IDS[m],
        1 => fx_bypass_id(m),
        2 => fx_level_id(m),
        3 => fx_bus_id(m),
        4 => fx_split_id(m),
        5 => fx_order_id(m),
        _ => 0,
    }
}

fn module_ids(m: usize) -> Vec<u32> {
    let Some(own) = FX_MODULE_PARAMS.get(m) else {
        return Vec::new();
    };
    own.iter().copied().chain([fx_level_id(m), fx_split_id(m)]).collect()
}

/// Params a module preset of module `m` holds into the rules id buffer; returns the count.
#[no_mangle]
pub extern "C" fn fx_module_ids(m: u32) -> usize {
    put_ids(module_ids(m as usize))
}

fn rack_ids() -> Vec<u32> {
    (0..4096)
        .filter(|&id| fx_rack_owned(id) && meta(id).is_some())
        .collect()
}

/// Params a rack preset holds into the rules id buffer; returns the count.
#[no_mangle]
pub extern "C" fn fx_rack_ids() -> usize {
    put_ids(rack_ids())
}

fn lfo_owns(id: u32) -> bool {
    let mut ids = [0u32; 64];
    let busses = LFO_BUS_PARAM_BASE..LFO_BUS_PARAM_BASE + (NUM_LFOS * LFO_BUSSES) as u32;
    busses.contains(&id)
        || (0..NUM_LFOS).any(|l| {
            let n = BassSynthEngine::lfo_param_ids(l, &mut ids);
            ids[..n].contains(&id)
        })
}

/// 1 when `id` is a param of some LFO or one of their point busses.
#[no_mangle]
pub extern "C" fn lfo_owns_param(id: u32) -> u32 {
    lfo_owns(id) as u32
}

/// Whole-bus rack edit: 0 bypass every module of bus `a` (or let them all run), 1 clear bus `a`, 2 move module
/// `a` one place up (`b` 0) or down its bus. Returns 1 when `op` is known.
#[no_mangle]
pub unsafe extern "C" fn engine_fx_bus_op(ptr: *mut WasmHost, op: u32, a: u32, b: u32) -> u32 {
    let e = &mut (*ptr).engine;
    match op {
        0 => e.fx_bus_bypass_toggle(a.min(255) as u8),
        1 => e.fx_bus_clear(a.min(255) as u8),
        2 => e.fx_rack_step(a as usize, b != 0),
        _ => return 0,
    }
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_eq_point_takes_the_first_band_switched_off() {
        assert_eq!(eq_free_band(4, 1.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0), 2);
        assert_eq!(eq_free_band(4, 0.2, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0), 0);
        assert_eq!(
            eq_free_band(4, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0),
            4,
            "all on: the selected band"
        );
    }

    #[test]
    fn id_sets_cover_their_sections() {
        let eq = eq_ids();
        assert!(eq.contains(&400) && eq.contains(&422) && eq.contains(&500) && eq.contains(&750));
        assert!(eq.iter().all(|id| EQ_IDS.contains(id)));
        let rack = rack_ids();
        for m in 0..FX_ON_IDS.len() {
            assert!(rack.contains(&fx_rack_param(0, m as u32)), "{m}");
            assert!(module_ids(m).iter().all(|id| rack.contains(id)), "{m}");
            assert!(!module_ids(m).contains(&FX_ON_IDS[m]), "{m}");
        }
        assert!(!rack.contains(&287) && !rack.contains(&1431));
        assert_eq!(fx_rack_param(1, 2), 2002);
        assert_eq!(fx_rack_param(5, 12), fx_order_id(12));
        assert_eq!(fx_rack_param(0, 13), 2176);
        assert_eq!(fx_rack_param(5, 13), 2050);
        assert_eq!(fx_rack_param(0, 14), 0);
        assert!(module_ids(14).is_empty());
    }

    #[test]
    fn lfo_params_and_busses_belong_to_the_lfos() {
        for id in [230, 239, 1100, 1360, 1700, 1780, 1790, 3720, LFO_BUS_PARAM_BASE] {
            assert!(lfo_owns(id), "{id}");
        }
        for id in [0, 100, 229, 400, 2000] {
            assert!(!lfo_owns(id), "{id}");
        }
    }

    #[test]
    fn readouts_land_in_the_text_buffer() {
        let text = |n: usize| TEXT.with(|t| t.borrow()[..n].to_string());
        assert_eq!(text(fx_readout(1462, 4.0)), "4.0:1");
        assert_eq!(text(eq_readout(0, 1234.0)), "1.23 kHz");
        assert_eq!(text(eq_readout(9, 1.0)), "");
        assert_eq!(eq_meter_db(0.0), -96.0);
    }
}
