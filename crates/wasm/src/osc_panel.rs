//! Oscillator panels: the controls of each oscillator mode (`bass_synth_dsp::osc_panel`) as OSC_PANEL_ITEM records
//! and their labels for the page's own wasm instance, which pane is open there, and what to show of each control,
//! which the engine answers from the params it holds.

use crate::ui_law::put;
use crate::WasmHost;
use bass_synth_dsp::osc::OscMode;
use bass_synth_dsp::osc_panel::{item_states, osc_panel, PanelItem};
use std::cell::RefCell;

/// Floats per OSC_PANEL_ITEM record: kind, id, size, accent, pane.
pub const PANEL_ITEM_FLOATS: usize = 5;

thread_local! {
    static PANEL: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
    /// Per oscillator: its pane (the multisample envelope) is open on the page.
    static PANES: RefCell<[bool; 3]> = const { RefCell::new([false; 3]) };
}

fn items(osc: u32, mode: u32) -> Vec<PanelItem> {
    osc_panel((osc as usize).min(2), OscMode::from_u8(mode.min(255) as u8))
}

fn fill(values: impl Iterator<Item = f32>) -> u32 {
    PANEL.with(|b| {
        let mut b = b.borrow_mut();
        b.clear();
        b.extend(values);
        b.len() as u32
    })
}

/// Lays out the panel of oscillator `osc` in mode `mode` as OSC_PANEL_ITEM records at `osc_panel_ptr`;
/// returns the item count.
#[no_mangle]
pub extern "C" fn osc_panel_layout(osc: u32, mode: u32) -> u32 {
    let it = items(osc, mode);
    let floats = fill(it.iter().flat_map(|i| {
        [
            i.kind as u8 as f32,
            i.id as f32,
            i.size as f32,
            i.accent as f32,
            i.pane as u8 as f32,
        ]
    }));
    floats / PANEL_ITEM_FLOATS as u32
}

#[no_mangle]
pub extern "C" fn osc_panel_ptr() -> *const f32 {
    PANEL.with(|b| b.borrow().as_ptr())
}

/// Label (`what` 0) or option list key (`what` 1) of item `index` into the UI text buffer; returns its length.
#[no_mangle]
pub extern "C" fn osc_panel_text(osc: u32, mode: u32, index: u32, what: u32) -> usize {
    let it = items(osc, mode);
    let Some(i) = it.get(index as usize) else {
        return put("");
    };
    put(if what == 0 { i.label } else { i.options })
}

/// What to show of each item (PANEL_STATE codes) of oscillator `osc` in mode `mode` for the params the engine
/// holds, `pane` 1 with its pane open, into the ext PCM buffer; returns the item count.
#[no_mangle]
pub unsafe extern "C" fn engine_osc_panel_states(ptr: *mut WasmHost, osc: u32, mode: u32, pane: u32) -> usize {
    let host = &mut *ptr;
    let o = (osc as usize).min(2);
    let engine = &host.engine;
    let states = item_states(o, OscMode::from_u8(mode.min(255) as u8), pane != 0, |id| {
        engine.get_param(id)
    });
    for (dst, s) in host.ext_pcm.iter_mut().zip(&states) {
        *dst = *s as u8 as f32;
    }
    states.len().min(host.ext_pcm.len())
}

/// Opens or closes the pane of oscillator `osc` on the page; returns 1 when it is open.
#[no_mangle]
pub extern "C" fn osc_pane_toggle(osc: u32) -> u32 {
    PANES.with(|p| {
        let p = &mut p.borrow_mut()[(osc as usize).min(2)];
        *p = !*p;
        *p as u32
    })
}

/// 1 when the pane of oscillator `osc` is open on the page.
#[no_mangle]
pub extern "C" fn osc_pane_open(osc: u32) -> u32 {
    PANES.with(|p| p.borrow()[(osc as usize).min(2)] as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bass_synth_dsp::osc_panel::{ms_id, ItemState, PanelKind};

    fn layout(osc: u32, mode: u32) -> Vec<f32> {
        let n = osc_panel_layout(osc, mode) as usize;
        unsafe { core::slice::from_raw_parts(osc_panel_ptr(), n * PANEL_ITEM_FLOATS).to_vec() }
    }

    fn text(len: usize) -> String {
        unsafe { String::from_utf8_lossy(core::slice::from_raw_parts(crate::ui_law::ui_text_ptr(), len)).into_owned() }
    }

    #[test]
    fn layout_records_carry_kind_id_and_labels() {
        let rec = layout(1, 2);
        let n = rec.len() / PANEL_ITEM_FLOATS;
        assert_eq!(n, items(1, 2).len());
        let scan = (0..n).find(|&i| rec[i * PANEL_ITEM_FLOATS + 1] == 2520.0).unwrap();
        assert_eq!(rec[scan * PANEL_ITEM_FLOATS], PanelKind::Knob as u8 as f32);
        assert_eq!(text(osc_panel_text(1, 2, scan as u32, 0)), "SCAN");
        let menu = (0..n).find(|&i| rec[i * PANEL_ITEM_FLOATS + 1] == 2214.0).unwrap();
        assert_eq!(text(osc_panel_text(1, 2, menu as u32, 1)), "GRAIN_LOOP");
        assert_eq!(osc_panel_text(1, 2, 999, 0), 0);
    }

    #[test]
    fn states_read_the_engine_and_the_pane_switch() {
        unsafe {
            let e = crate::engine_create(48_000.0);
            let it = items(0, 4);
            let a = it.iter().position(|i| i.id == ms_id(0, 4)).unwrap();
            let state = |pane: u32| {
                let n = engine_osc_panel_states(e, 0, 4, pane);
                assert_eq!(n, it.len());
                (&(*e).ext_pcm)[a]
            };
            assert_eq!(state(osc_pane_open(0)), ItemState::Hidden as u8 as f32);
            assert_eq!(osc_pane_toggle(0), 1);
            assert_eq!(
                state(osc_pane_open(0)),
                ItemState::Disabled as u8 as f32,
                "OVERRIDE is off by default"
            );
            assert_eq!(osc_pane_toggle(0), 0);
            assert_eq!(osc_pane_open(0), 0);
            crate::engine_destroy(e);
        }
    }
}
