//! FX rack page view laws (`bass_synth_dsp::fx_view`). Inputs go into float slots (`fx_view_in`: 0 the display's
//! params, 1 and 2 its curves or the sidechain series); draw lists come back at `fx_view_out_ptr`.

use crate::rules::{put_ids, put_text};
use bass_synth_dsp::fx_view as v;
use std::cell::RefCell;

thread_local! {
    static INS: RefCell<[Vec<f32>; 3]> = const { RefCell::new([Vec::new(), Vec::new(), Vec::new()]) };
    static OUT: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
}

fn put_out(d: Vec<f32>) -> usize {
    OUT.with(|o| {
        *o.borrow_mut() = d;
        o.borrow().len()
    })
}

fn input(slot: usize) -> Vec<f32> {
    INS.with(|i| i.borrow().get(slot).cloned().unwrap_or_default())
}

/// Input slot `slot` sized to `n` floats; returns where to write them.
#[no_mangle]
pub extern "C" fn fx_view_in(slot: u32, n: usize) -> *mut f32 {
    INS.with(|i| {
        let mut i = i.borrow_mut();
        let s = &mut i[(slot as usize).min(2)];
        s.clear();
        s.resize(n, 0.0);
        s.as_mut_ptr()
    })
}

#[no_mangle]
pub extern "C" fn fx_view_out_ptr() -> *const f32 {
    OUT.with(|o| o.borrow().as_ptr())
}

/// Param ids display `disp` reads into slot 0, in the rules id buffer.
#[no_mangle]
pub extern "C" fn fx_view_params(disp: u32) -> usize {
    put_ids(v::params(disp).to_vec())
}

/// Telemetry slot of the display's meter, -1 for none.
#[no_mangle]
pub extern "C" fn fx_view_meter(disp: u32) -> i32 {
    v::meter(disp).map_or(-1, |k| k as i32)
}

/// Curve `part` (0, 1) a display needs at `w` px, given slot 0: `field` 0 its FxCurve kind, 1 its points (0: none).
#[no_mangle]
pub extern "C" fn fx_view_curve(disp: u32, part: u32, w: f32, field: u32) -> u32 {
    let c = v::curves(disp, w, &input(0))[(part as usize).min(1)];
    if field == 0 {
        c.0
    } else {
        c.1 as u32
    }
}

/// Draw list of display `disp` from slots 0..2; returns its float count.
#[no_mangle]
pub extern "C" fn fx_view_draw(disp: u32, w: f32, h: f32, meter: f32) -> usize {
    put_out(v::draw(disp, w, h, &input(0), meter, &input(1), &input(2)))
}

/// Draw list of a sidechain preview with its series in slot 1; returns its float count.
#[no_mangle]
pub extern "C" fn fx_sc_view(curve: u32, w: f32, h: f32, pos: f32, key: f32) -> usize {
    put_out(v::sc_draw(&input(1), curve != 0, w, h, pos, key))
}

#[no_mangle]
pub extern "C" fn fx_sc_tele(m: u32, k: u32) -> u32 {
    v::sc_tele(m as usize, k) as u32
}

#[no_mangle]
pub extern "C" fn fx_sc_tele_need() -> u32 {
    v::sc_tele_need() as u32
}

#[no_mangle]
pub extern "C" fn fx_sc_mode(value: f32) -> u32 {
    v::sc_mode(value)
}

#[no_mangle]
pub extern "C" fn fx_sc_uses_curve(mode: u32) -> u32 {
    v::sc_uses_curve(mode) as u32
}

#[no_mangle]
pub extern "C" fn fx_sc_hot(gr: f32) -> u32 {
    v::sc_hot(gr) as u32
}

#[no_mangle]
pub extern "C" fn fx_sc_gr_text(gr: f32) -> usize {
    put_text(v::sc_gr_text(gr))
}

#[no_mangle]
pub extern "C" fn fx_sc_part_shows(part: u32, mode: u32) -> u32 {
    v::sc_part_shows(part, mode) as u32
}

#[no_mangle]
pub extern "C" fn fx_sc_field_shows(field: u32, mode: u32) -> u32 {
    v::sc_field_shows(field as usize, mode) as u32
}

#[no_mangle]
pub extern "C" fn fx_sc_source_key(value: f32) -> i32 {
    v::sc_source_key(value)
}

#[no_mangle]
pub extern "C" fn fx_sc_source_name(source: i32) -> usize {
    put_text(v::sc_source_name(source))
}

#[no_mangle]
pub extern "C" fn fx_sc_summary(mode: u32, duration: f32, src: f32) -> usize {
    put_text(v::sc_summary(mode, duration, src))
}

#[no_mangle]
pub extern "C" fn fx_ctl_deps(id: u32) -> usize {
    put_ids(v::ctl_deps(id).to_vec())
}

#[no_mangle]
pub extern "C" fn fx_ctl_shows(id: u32, a: f32, b: f32) -> u32 {
    v::ctl_shows(id, a, b) as u32
}

#[no_mangle]
pub extern "C" fn fx_entry(id: u32, value: f32) -> u32 {
    v::entry(id, value)
}

#[no_mangle]
pub extern "C" fn fx_menu_step(id: u32, value: f32, dir: f32) -> u32 {
    v::menu_step(id, value, dir)
}

#[no_mangle]
pub extern "C" fn fx_bus_of(value: f32) -> u32 {
    v::bus_of(value)
}

#[no_mangle]
pub extern "C" fn fx_menu_place(axis: u32, lo: f32, hi: f32, size: f32, view: f32) -> f32 {
    v::menu_place(axis, lo, hi, size, view)
}

#[no_mangle]
pub extern "C" fn fx_canvas_stale(px: f32, css: f32, dpr: f32) -> u32 {
    v::canvas_stale(px, css, dpr) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(slot: u32, data: &[f32]) {
        let p = fx_view_in(slot, data.len());
        unsafe { std::slice::from_raw_parts_mut(p, data.len()) }.copy_from_slice(data);
    }

    fn out(n: usize) -> Vec<f32> {
        unsafe { std::slice::from_raw_parts(fx_view_out_ptr(), n) }.to_vec()
    }

    #[test]
    fn displays_draw_from_their_slots() {
        assert_eq!(fx_view_params(v::DISP_DIST), 1);
        write(0, &[1.0]);
        assert_eq!(fx_view_curve(v::DISP_DIST, 1, 200.0, 0), 1);
        assert_eq!(fx_view_curve(v::DISP_DIST, 1, 200.0, 1), 49);
        write(0, &[0.0]);
        assert_eq!(fx_view_curve(v::DISP_DIST, 1, 200.0, 1), 0);
        write(0, &[]);
        write(1, &[0.0, 1.0]);
        write(2, &[]);
        let n = fx_view_draw(v::DISP_EQ, 200.0, 100.0, f32::NAN);
        assert_eq!(
            n,
            v::draw(v::DISP_EQ, 200.0, 100.0, &[], f32::NAN, &[0.0, 1.0], &[]).len()
        );
        assert_eq!(out(n).len() % v::RECORD, 0);
        assert_eq!(fx_view_meter(v::DISP_EQ), -1);
        assert!(fx_view_meter(v::DISP_COMP) > 0);
    }

    #[test]
    fn sidechain_exports() {
        write(1, &[0.0, -24.0]);
        let n = fx_sc_view(0, 100.0, 100.0, 0.0, -30.0);
        assert_eq!(out(n), v::sc_draw(&[0.0, -24.0], false, 100.0, 100.0, 0.0, -30.0));
        assert_eq!(fx_sc_mode(2.2), 2);
        assert_eq!(fx_sc_uses_curve(3), 1);
        assert_eq!(fx_sc_hot(-3.0), 1);
        assert_eq!(fx_sc_gr_text(-3.0), "-3.0 dB".len());
        assert_eq!(fx_sc_source_key(4.6), 5);
        assert!(fx_sc_tele_need() >= fx_sc_tele(12, 4));
        assert_eq!(fx_sc_part_shows(0, 0), 0);
        assert_eq!(fx_sc_field_shows(15, 3), 1);
        assert_eq!(fx_sc_summary(0, 0.0, 0.0), 3);
        assert!(fx_sc_source_name(0) > 0);
    }

    #[test]
    fn control_exports() {
        assert_eq!(fx_ctl_deps(2090), 2);
        assert_eq!(fx_ctl_shows(2090, 0.0, 0.0), 1);
        assert_eq!(fx_ctl_shows(2090, 1.0, 0.0), 0);
        assert_eq!(fx_bus_of(1.6), 2);
        assert_eq!(fx_entry(271, 1.0), v::entry(271, 1.0));
        assert_eq!(fx_menu_step(271, 0.0, 1.0), 1);
        assert_eq!(fx_menu_place(0, -5.0, 0.0, 10.0, 100.0), 6.0);
        assert_eq!(fx_canvas_stale(200.0, 100.0, 2.0), 0);
    }

    #[test]
    fn hyper_and_reverb_displays_draw_through_wasm_exports() {
        assert_eq!(fx_view_params(v::DISP_HYPER), 6);
        write(0, &[4.0, 0.5, 0.5, 0.5, 0.4, 0.7]);
        write(1, &[]);
        write(2, &[]);
        let n_hyp = fx_view_draw(v::DISP_HYPER, 200.0, 80.0, 0.25);
        assert!(n_hyp > 0 && n_hyp % v::RECORD == 0);
        assert!(out(n_hyp).iter().all(|x| x.is_finite()));

        assert_eq!(fx_view_params(v::DISP_REVERB), 8);
        write(0, &[1.0, 0.7, 40.0, 0.4, 0.1, 0.2, 0.8, 3.0]);
        let n_rev = fx_view_draw(v::DISP_REVERB, 200.0, 80.0, f32::NAN);
        assert!(n_rev > 0 && n_rev % v::RECORD == 0);
        assert!(out(n_rev).iter().all(|x| x.is_finite()));
    }
}
