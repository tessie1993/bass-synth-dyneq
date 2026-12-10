//! Resize handles of the page, on the main-thread `SeqHost` (`bass_synth_dsp::layout`): the page names the area
//! in text (`seqTextIn`), forwards the handle's pointer events and applies the size these return. A size of 0 is
//! the area's built-in size.

use crate::clips::SeqHost;
use bass_synth_dsp::layout::{
    device_class, limits, store_key, Handles, Limits, Release, CLASS_DESKTOP, FLAG_BIG, FLAG_COMPACT,
};

pub(crate) struct LayoutHost {
    class: u32,
    vh: f64,
    handles: Handles,
}

impl Default for LayoutHost {
    fn default() -> Self {
        Self {
            class: CLASS_DESKTOP,
            vh: 800.0,
            handles: Handles::default(),
        }
    }
}

impl LayoutHost {
    fn limits(&self, area: &str) -> Option<Limits> {
        limits(area, self.class, self.vh)
    }
}

unsafe fn area<'a>(h: *mut SeqHost, len: u32) -> (&'a mut SeqHost, String) {
    let h = &mut *h;
    let a = h.text_in(len);
    (h, a)
}

/// The viewport in CSS px; returns the device class (layout::CLASS_*).
#[no_mangle]
pub unsafe extern "C" fn lay_viewport(h: *mut SeqHost, w: f64, vh: f64) -> u32 {
    let l = &mut (*h).layout;
    l.class = device_class(w, vh);
    if vh.is_finite() && vh > 0.0 {
        l.vh = vh;
    }
    l.class
}

/// Storage key of the area's size in this class, as text; returns its length.
#[no_mangle]
pub unsafe extern "C" fn lay_key(h: *mut SeqHost, len: u32) -> u32 {
    let (h, a) = area(h, len);
    let k = store_key(&a, h.layout.class);
    h.put_text(&k)
}

/// 1 when the area shows a drag handle in this class.
#[no_mangle]
pub unsafe extern "C" fn lay_handle(h: *mut SeqHost, len: u32) -> u32 {
    let (h, a) = area(h, len);
    h.layout.limits(&a).is_some_and(|l| l.handle) as u32
}

/// The size to show for a stored value `v` (0: the built-in size).
#[no_mangle]
pub unsafe extern "C" fn lay_stored(h: *mut SeqHost, len: u32, v: f64) -> f64 {
    let (h, a) = area(h, len);
    h.layout.limits(&a).map_or(0.0, |l| l.stored(v))
}

fn flag(h: *mut SeqHost, len: u32, size: f64, bit: u32) -> u32 {
    let (h, a) = unsafe { area(h, len) };
    h.layout.limits(&a).is_some_and(|l| l.flags(size) & bit != 0) as u32
}

/// 1 when a size of the area is its compact form (the keyboard without wheels).
#[no_mangle]
pub unsafe extern "C" fn lay_compact(h: *mut SeqHost, len: u32, size: f64) -> u32 {
    flag(h, len, size, FLAG_COMPACT)
}

/// 1 when a size of the area is its BIG size or more.
#[no_mangle]
pub unsafe extern "C" fn lay_big(h: *mut SeqHost, len: u32, size: f64) -> u32 {
    flag(h, len, size, FLAG_BIG)
}

/// A press on the area's handle at screen y; `size` is the area's height in CSS px and `shown` on screen.
/// 1 when a drag starts.
#[no_mangle]
pub unsafe extern "C" fn lay_down(h: *mut SeqHost, len: u32, size: f64, shown: f64, y: f64) -> u32 {
    let (h, a) = area(h, len);
    let lim = h.layout.limits(&a);
    h.layout.handles.down(&a, lim, size, shown, y) as u32
}

/// The pointer at y during a drag: the size to show (0: no drag).
#[no_mangle]
pub unsafe extern "C" fn lay_move(h: *mut SeqHost, y: f64) -> f64 {
    (*h).layout.handles.moved_to(y)
}

/// The pointer let go at y, time `t_ms`: the size to show and keep, 0 for the built-in size (a double tap), -1
/// to change nothing.
#[no_mangle]
pub unsafe extern "C" fn lay_up(h: *mut SeqHost, y: f64, t_ms: f64) -> f64 {
    match (*h).layout.handles.up(y, t_ms) {
        Release::Keep => -1.0,
        Release::Set(s) => s,
        Release::Reset => 0.0,
    }
}

/// The drag was cancelled: the size to put back (-1: no drag).
#[no_mangle]
pub unsafe extern "C" fn lay_cancel(h: *mut SeqHost) -> f64 {
    (*h).layout.handles.cancel().unwrap_or(-1.0)
}

/// An arrow key on the handle: the next snap size from `size` as the handle moves down (`dir` 1) or up (-1).
#[no_mangle]
pub unsafe extern "C" fn lay_step(h: *mut SeqHost, len: u32, size: f64, dir: i32) -> f64 {
    let (h, a) = area(h, len);
    h.layout.limits(&a).map_or(0.0, |l| l.step(size, dir))
}

/// The BIG button from the area's current size (0: built-in): the size it gives (0: built-in).
#[no_mangle]
pub unsafe extern "C" fn lay_toggle(h: *mut SeqHost, len: u32, size: f64) -> f64 {
    let (h, a) = area(h, len);
    h.layout.limits(&a).map_or(0.0, |l| l.toggle_big(size))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clips::{seq_bytes_reserve, seq_host_create, seq_host_destroy};
    use bass_synth_dsp::layout::CLASS_PHONE;

    unsafe fn name(h: *mut SeqHost, s: &str) -> u32 {
        let p = seq_bytes_reserve(h, s.len() as u32);
        core::ptr::copy_nonoverlapping(s.as_ptr(), p, s.len());
        s.len() as u32
    }

    #[test]
    fn a_phone_drags_its_roll_and_a_double_tap_resets_it() {
        unsafe {
            let h = seq_host_create();
            assert_eq!(lay_viewport(h, 412.0, 900.0), CLASS_PHONE);
            let n = name(h, "roll");
            assert_eq!(lay_handle(h, n), 1);
            assert_eq!(lay_down(h, n, 200.0, 200.0, 500.0), 1);
            assert_eq!(lay_move(h, 540.0), 240.0);
            assert_eq!(lay_up(h, 620.0, 10.0), 320.0);
            let n = name(h, "roll");
            lay_down(h, n, 320.0, 320.0, 0.0);
            assert_eq!(lay_up(h, 0.0, 100.0), -1.0);
            let n = name(h, "roll");
            lay_down(h, n, 320.0, 320.0, 0.0);
            assert_eq!(lay_up(h, 0.0, 300.0), 0.0);
            assert_eq!(lay_cancel(h), -1.0);
            seq_host_destroy(h);
        }
    }

    #[test]
    fn stored_sizes_keys_flags_and_big() {
        unsafe {
            let h = seq_host_create();
            lay_viewport(h, 412.0, 900.0);
            let n = name(h, "keys");
            assert_eq!(lay_stored(h, n, f64::NAN), 0.0);
            assert_eq!(lay_stored(h, n, 120.0), 120.0);
            assert_eq!(lay_compact(h, n, 48.0), 1);
            assert_eq!(lay_compact(h, n, 84.0), 0);
            assert_eq!(lay_big(h, n, 84.0), 0);
            assert_eq!(lay_step(h, n, 84.0, -1), 120.0);
            let k = lay_key(h, n);
            assert_eq!(h.as_ref().unwrap().text_in(k), "keys.phone");
            let n = name(h, "roll");
            assert_eq!(lay_toggle(h, n, 0.0), 522.0);
            assert_eq!(lay_big(h, n, 522.0), 1);
            assert_eq!(lay_big(h, n, 0.0), 0);
            assert_eq!(lay_toggle(h, n, 522.0), 0.0);
            lay_viewport(h, 1440.0, 900.0);
            let n = name(h, "env");
            assert_eq!(lay_handle(h, n), 0);
            assert_eq!(lay_stored(h, n, 150.0), 0.0, "no override where the area has no handle");
            assert_eq!(lay_down(h, n, 96.0, 96.0, 0.0), 0);
            assert_eq!(lay_move(h, 50.0), 0.0);
            let n = name(h, "roll");
            assert_eq!(lay_handle(h, n), 0);
            assert_eq!(lay_toggle(h, n, 0.0), 522.0, "BIG still works on the desktop roll");
            seq_host_destroy(h);
        }
    }
}
