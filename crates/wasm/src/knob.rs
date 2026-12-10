//! Rotary knobs of the page (`bass_synth_dsp::knob`), held by handle in the page's own wasm instance: the shell
//! forwards raw pointer, wheel and key events and draws the `knob_view` JSON.

use crate::shell::{jstr, put_shell};
use bass_synth_dsp::knob::{Knob, ModRange, DOT_CANVAS_PX};
use bass_synth_dsp::param_meta::meta;
use std::cell::RefCell;

thread_local! {
    static KNOBS: RefCell<Vec<Option<(Knob, i32)>>> = const { RefCell::new(Vec::new()) };
}

fn with<R: Default>(h: u32, f: impl FnOnce(&mut Knob, i32) -> R) -> R {
    KNOBS.with(|k| match k.borrow_mut().get_mut(h as usize) {
        Some(Some((knob, param))) => f(knob, *param),
        _ => R::default(),
    })
}

/// A knob on param `param` (-1 or an unknown id: a plain 0..1 position); `value` and `default` are NaN when not
/// given. Returns its handle.
#[no_mangle]
pub extern "C" fn knob_create(param: i32, value: f64, default: f64) -> u32 {
    let m = u32::try_from(param).ok().and_then(meta);
    let entry = Some((Knob::new(m, value, default), if m.is_some() { param } else { -1 }));
    KNOBS.with(|k| {
        let mut k = k.borrow_mut();
        match k.iter().position(Option::is_none) {
            Some(i) => {
                k[i] = entry;
                i as u32
            }
            None => {
                k.push(entry);
                (k.len() - 1) as u32
            }
        }
    })
}

#[no_mangle]
pub extern "C" fn knob_free(h: u32) {
    KNOBS.with(|k| {
        if let Some(slot) = k.borrow_mut().get_mut(h as usize) {
            *slot = None;
        }
    });
}

/// Param of the knob, -1 for a plain one.
#[no_mangle]
pub extern "C" fn knob_param(h: u32) -> i32 {
    KNOBS.with(|k| match k.borrow().get(h as usize) {
        Some(Some((_, p))) => *p,
        _ => -1,
    })
}

#[no_mangle]
pub extern "C" fn knob_value(h: u32) -> f64 {
    with(h, |k, _| k.value())
}

#[no_mangle]
pub extern "C" fn knob_min(h: u32) -> f64 {
    with(h, |k, _| k.min())
}

#[no_mangle]
pub extern "C" fn knob_max(h: u32) -> f64 {
    with(h, |k, _| k.max())
}

/// Shows `v` (ignored when not finite).
#[no_mangle]
pub extern "C" fn knob_set(h: u32, v: f64) {
    with(h, |k, _| k.set(v))
}

/// Back to the default; returns the value.
#[no_mangle]
pub extern "C" fn knob_reset(h: u32) -> f64 {
    with(h, |k, _| {
        k.reset();
        k.value()
    })
}

/// A press (`KNOB_FLAG` bits) at (`x`, `y`) px at `now` ms; returns a KNOB_PRESS code.
#[no_mangle]
pub extern "C" fn knob_press(h: u32, flags: u32, x: f64, y: f64, now: f64) -> u32 {
    with(h, |k, _| k.press(flags, x, y, now) as u32)
}

/// The press was held: 1 opens the menu.
#[no_mangle]
pub extern "C" fn knob_hold(h: u32) -> u32 {
    with(h, |k, _| k.hold() as u32)
}

/// A pointer move; returns a KNOB_MOVE code.
#[no_mangle]
pub extern "C" fn knob_drag(h: u32, flags: u32, x: f64, y: f64) -> u32 {
    with(h, |k, _| k.drag(flags, x, y) as u32)
}

/// Pointer up or cancel: 1 when it ended a drag.
#[no_mangle]
pub extern "C" fn knob_release(h: u32) -> u32 {
    with(h, |k, _| k.release() as u32)
}

#[no_mangle]
pub extern "C" fn knob_wheel(h: u32, flags: u32, dy: f64) {
    with(h, |k, _| k.wheel(flags, dy))
}

/// The key whose DOM name is the `len` bytes in the UI text buffer; returns a KNOB_KEY code.
#[no_mangle]
pub extern "C" fn knob_key(h: u32, len: usize, flags: u32) -> u32 {
    let key = crate::ui_law::typed_text(len);
    with(h, |k, _| k.key(&key, flags) as u32)
}

/// Modulation to show (`on` 0: none), fields in knob fractions, NaN where left out. Returns 1 when it differs from
/// what is shown.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn knob_set_mod(
    h: u32,
    on: u32,
    lo: f64,
    hi: f64,
    cur: f64,
    active: f64,
    neg: f64,
    sel: f64,
    olo: f64,
    ohi: f64,
) -> u32 {
    let m = (on != 0).then_some(ModRange {
        lo,
        hi,
        cur,
        active,
        neg,
        sel,
        olo,
        ohi,
    });
    with(h, |k, _| k.set_mod(m) as u32)
}

/// Side in px of the bitmap the modulation dot is drawn on (`dotPx` of `knob_view`).
#[no_mangle]
pub extern "C" fn knob_dot_canvas() -> u32 {
    DOT_CANVAS_PX as u32
}

/// The dial as JSON into the shell text buffer: `{ bg, track, other, ring, pointer: [x1, y1, x2, y2], dotPx: [x, y,
/// r] | null, dot: [cx, cy] | null, text, off, neg }` (path data and coordinates as SVG attribute text; `dotPx` in
/// px of the `knob_dot_canvas` bitmap); returns the byte length.
#[no_mangle]
pub extern "C" fn knob_view(h: u32) -> usize {
    let Some(v) = KNOBS.with(|k| match k.borrow().get(h as usize) {
        Some(Some((knob, _))) => Some(knob.view()),
        _ => None,
    }) else {
        return put_shell(String::new());
    };
    let mut o = String::from("{");
    for (i, (key, s)) in [
        ("bg", &v.bg),
        ("track", &v.track),
        ("other", &v.other),
        ("ring", &v.ring),
        ("text", &v.text),
    ]
    .into_iter()
    .enumerate()
    {
        if i > 0 {
            o.push(',');
        }
        jstr(&mut o, key);
        o.push(':');
        jstr(&mut o, s);
    }
    let list = |o: &mut String, items: &[String]| {
        o.push('[');
        for (i, s) in items.iter().enumerate() {
            if i > 0 {
                o.push(',');
            }
            jstr(o, s);
        }
        o.push(']');
    };
    o.push_str(",\"pointer\":");
    list(&mut o, &v.pointer);
    o.push_str(",\"dotPx\":");
    match &v.dot_px {
        Some([x, y, r]) => o.push_str(&format!("[{x:.2},{y:.2},{r:.2}]")),
        None => o.push_str("null"),
    }
    o.push_str(",\"dot\":");
    match &v.dot {
        Some(d) => list(&mut o, d),
        None => o.push_str("null"),
    }
    o.push_str(&format!(",\"off\":{},\"neg\":{}}}", v.off, v.neg));
    put_shell(o)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::shell_text_ptr;

    fn view(h: u32) -> String {
        let n = knob_view(h);
        unsafe { String::from_utf8_lossy(core::slice::from_raw_parts(shell_text_ptr(), n)).into_owned() }
    }

    fn put_key(s: &str) -> usize {
        unsafe { core::slice::from_raw_parts_mut(crate::ui_law::ui_text_ptr(), s.len()).copy_from_slice(s.as_bytes()) };
        s.len()
    }

    #[test]
    fn handles_are_reused_and_unknown_params_make_plain_knobs() {
        let a = knob_create(-1, 0.25, f64::NAN);
        let b = knob_create(403, f64::NAN, f64::NAN);
        assert_ne!(a, b);
        assert_eq!(knob_param(a), -1);
        assert_eq!(knob_param(b), 403);
        assert_eq!((knob_min(b), knob_max(b)), (-24.0, 24.0));
        assert_eq!(knob_param(knob_create(999_999, 0.0, 0.0)), -1);
        knob_free(a);
        assert_eq!(knob_value(a), 0.0, "a freed knob reads as nothing");
        assert_eq!(knob_param(a), -1);
        assert_eq!(knob_create(-1, 0.5, f64::NAN), a);
        assert_eq!(knob_value(9999), 0.0);
        knob_free(9999);
    }

    #[test]
    fn gestures_go_through_the_handle() {
        let h = knob_create(-1, 0.5, 0.2);
        assert_eq!(knob_press(h, 0, 0.0, 0.0, 1000.0), 2);
        assert_eq!(knob_drag(h, 0, 0.0, -14.0), 2);
        assert!((knob_value(h) - 0.6).abs() < 1e-12);
        assert_eq!(knob_hold(h), 0);
        assert_eq!(knob_release(h), 1);
        knob_wheel(h, 0, -1.0);
        assert!((knob_value(h) - 0.63).abs() < 1e-12);
        assert_eq!(knob_key(h, put_key("ArrowDown"), 0), 2);
        assert_eq!(knob_key(h, put_key("Enter"), 16), 1);
        assert_eq!(knob_reset(h), 0.2);
        knob_set(h, 7.0);
        assert_eq!(knob_value(h), 1.0);
        knob_free(h);
    }

    #[test]
    fn the_view_is_json_the_shell_draws() {
        let h = knob_create(-1, 0.5, f64::NAN);
        let v = view(h);
        assert!(v.starts_with(
            "{\"bg\":\"M 13.03 46.97 A 24 24 0 1 1 46.97 46.97\",\"track\":\"M 13.03 46.97 A 24 24 0 0 1 30.00 6.00\""
        ));
        assert!(v.ends_with(",\"dotPx\":null,\"dot\":null,\"off\":false,\"neg\":false}"));
        assert_eq!(knob_dot_canvas(), 180);
        assert_eq!(knob_set_mod(h, 1, 0.0, 0.25, 0.0, 0.0, 1.0, 1.0, f64::NAN, f64::NAN), 1);
        let v = view(h);
        assert!(v.contains("\"dotPx\":[90.00,7.50,7.50],\"dot\":[\"30.00\",\"2.50\"],\"off\":true,\"neg\":true}"));
        assert_eq!(knob_set_mod(h, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0), 1);
        assert_eq!(view(9999), "");
        knob_free(h);
    }
}
