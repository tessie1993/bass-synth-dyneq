//! Oscillator panels for the page's own wasm instance: the controls of each oscillator mode
//! (`bass_synth_dsp::osc_panel`) as OSC_PANEL_ITEM records, their labels, and what to show of them for the
//! params the page model holds.

use crate::ui::{ui_param, UiModel};
use crate::ui_law::put;
use bass_synth_dsp::osc::OscMode;
use bass_synth_dsp::osc_panel::{item_states, osc_panel, PanelItem};
use std::cell::RefCell;

/// Floats per OSC_PANEL_ITEM record: kind, id, size, accent, pane.
pub const PANEL_ITEM_FLOATS: usize = 5;

thread_local! {
    static PANEL: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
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

/// What to show of each item (PANEL_STATE codes) for the params the model holds, at `osc_panel_ptr`;
/// returns the item count.
#[no_mangle]
pub unsafe extern "C" fn ui_osc_panel_states(m: *const UiModel, osc: u32, mode: u32) -> u32 {
    let model = &*m;
    let o = (osc as usize).min(2);
    let states = item_states(o, OscMode::from_u8(mode.min(255) as u8), model.panes[o], |id| {
        ui_param(m, id)
    });
    fill(states.into_iter().map(|s| s as u8 as f32))
}

/// Opens or closes the pane of oscillator `osc`; returns 1 when it is open.
#[no_mangle]
pub unsafe extern "C" fn ui_osc_pane_toggle(m: *mut UiModel, osc: u32) -> u32 {
    let p = &mut (&mut *m).panes[(osc as usize).min(2)];
    *p = !*p;
    *p as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::ui_create;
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
    fn states_read_the_model_and_the_pane_switch() {
        unsafe {
            let m = ui_create();
            let it = items(0, 4);
            let a = it.iter().position(|i| i.id == ms_id(0, 4)).unwrap();
            let state = |m| {
                let n = ui_osc_panel_states(m, 0, 4) as usize;
                core::slice::from_raw_parts(osc_panel_ptr(), n)[a]
            };
            assert_eq!(state(m), ItemState::Hidden as u8 as f32);
            assert_eq!(ui_osc_pane_toggle(m, 0), 1);
            assert_eq!(state(m), ItemState::Disabled as u8 as f32, "OVERRIDE is off by default");
            assert_eq!(ui_osc_pane_toggle(m, 0), 0);
            crate::ui::ui_destroy(m);
        }
    }
}
