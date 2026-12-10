//! Rotary knobs and the keyboard wheels: a bridge to `bass_synth_dsp::knob` and the engine's knob gestures.
//!
//! The value of a knob lives only in the engine (the audio worklet's instance). The page keeps, per knob, the dial
//! geometry and the pointer (tap, hold, drag start): `knob_press` / `knob_drag` say what a pointer event is, and the
//! shell forwards it to `engine_knob` (`BassSynthEngine::knob_gesture`). The page draws `knob_view` at the value the
//! engine reported.

use crate::shell::{jstr, put_shell};
use crate::WasmHost;
use bass_synth_dsp::knob::{self, key_dir, Dial, ModRange, Pointer, DOT_CANVAS_PX};
pub use bass_synth_dsp::knob::{WHEEL_MOD, WHEEL_PITCH};
use bass_synth_dsp::param_meta::meta;
use std::cell::RefCell;

thread_local! {
    static KNOBS: RefCell<Vec<Option<(Pointer, Dial, i32)>>> = const { RefCell::new(Vec::new()) };
}

fn with<R: Default>(h: u32, f: impl FnOnce(&mut Pointer, &mut Dial) -> R) -> R {
    KNOBS.with(|k| match k.borrow_mut().get_mut(h as usize) {
        Some(Some((p, d, _))) => f(p, d),
        _ => R::default(),
    })
}

/// A knob on param `param` (-1 or an unknown id: a plain 0..1 position). Returns its handle.
#[no_mangle]
pub extern "C" fn knob_create(param: i32) -> u32 {
    let m = u32::try_from(param).ok().and_then(meta);
    let entry = Some((Pointer::default(), Dial::new(m), if m.is_some() { param } else { -1 }));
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
        Some(Some((_, _, p))) => *p,
        _ => -1,
    })
}

#[no_mangle]
pub extern "C" fn knob_min(h: u32) -> f64 {
    with(h, |_, d| d.min())
}

#[no_mangle]
pub extern "C" fn knob_max(h: u32) -> f64 {
    with(h, |_, d| d.max())
}

/// A press (`KNOB_FLAG` bits) at (`x`, `y`) px at `now` ms; returns a KNOB_PRESS code. On DRAG the shell sends
/// the press to `engine_knob`.
#[no_mangle]
pub extern "C" fn knob_press(h: u32, flags: u32, x: f64, y: f64, now: f64) -> u32 {
    with(h, |p, _| p.press(flags, x, y, now) as u32)
}

/// The press was held: 1 opens the menu.
#[no_mangle]
pub extern "C" fn knob_hold(h: u32) -> u32 {
    with(h, |p, _| p.hold() as u32)
}

/// A pointer move; returns a KNOB_MOVE code. Unless NONE the shell sends the move to `engine_knob`.
#[no_mangle]
pub extern "C" fn knob_drag(h: u32, flags: u32, x: f64, y: f64) -> u32 {
    with(h, |p, _| p.drag(flags, x, y) as u32)
}

/// Pointer up or cancel: 1 when it ended a drag.
#[no_mangle]
pub extern "C" fn knob_release(h: u32) -> u32 {
    with(h, |p, _| p.release() as u32)
}

/// The key whose DOM name is the `len` bytes in the UI text buffer; returns a KNOB_KEY code.
#[no_mangle]
pub extern "C" fn knob_key(len: usize, flags: u32) -> u32 {
    key_dir(&crate::ui_law::typed_text(len), flags).0 as u32
}

/// Direction (+1, -1, 0) of the key step `knob_key` named, for `engine_knob`'s KEY gesture.
#[no_mangle]
pub extern "C" fn knob_key_dir(len: usize, flags: u32) -> f64 {
    key_dir(&crate::ui_law::typed_text(len), flags).1
}

/// Modulation to show (`on` 0: none), fields in knob fractions from the value, NaN where left out. Returns 1 when
/// it differs from what is shown.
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
    with(h, |_, d| d.set_mod(m) as u32)
}

/// Side in px of the bitmap the modulation dot is drawn on (`dotPx` of `knob_view`).
#[no_mangle]
pub extern "C" fn knob_dot_canvas() -> u32 {
    DOT_CANVAS_PX as u32
}

/// The dial at `value` (the value the engine reported) as JSON into the shell text buffer: `{ bg, track, other,
/// ring, pointer: [x1, y1, x2, y2], dotPx: [x, y, r] | null, dot: [cx, cy] | null, text, off, neg }` (path data and
/// coordinates as SVG attribute text; `dotPx` in px of the `knob_dot_canvas` bitmap); returns the byte length.
#[no_mangle]
pub extern "C" fn knob_view(h: u32, value: f64) -> usize {
    let Some(v) = KNOBS.with(|k| match k.borrow().get(h as usize) {
        Some(Some((_, d, _))) => Some(d.view(value)),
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

/// `engine_knob` target of ENV `env`'s panel knob `field` (as `env_knob_param`).
#[no_mangle]
pub extern "C" fn knob_target_env(env: u32, field: u32) -> u32 {
    knob::target_env(env, field)
}

/// `engine_knob` target of LFO `lfo`'s synced RATE knob, which steps through `engine_lfo_rate_menu`.
#[no_mangle]
pub extern "C" fn knob_target_lfo_rate(lfo: u32) -> u32 {
    knob::target_lfo_rate(lfo)
}

/// A knob gesture at page time `event_ms` (`BassSynthEngine::knob_gesture`). Returns 1 when it queued a value.
#[no_mangle]
pub unsafe extern "C" fn engine_knob(
    ptr: *mut WasmHost,
    target: u32,
    gesture: u32,
    flags: u32,
    x: f64,
    y: f64,
    event_ms: f64,
) -> u32 {
    (*ptr).engine.knob_gesture(target, gesture, flags, x, y, event_ms) as u32
}

/// The value the engine holds for knob `target`, in the knob's units (`BassSynthEngine::knob_value`).
#[no_mangle]
pub unsafe extern "C" fn engine_knob_value(ptr: *const WasmHost, target: u32) -> f32 {
    (*ptr).engine.knob_value(target)
}

/// A pointer on a keyboard wheel at page time `event_ms` (`BassSynthEngine::wheel_input`).
#[no_mangle]
pub unsafe extern "C" fn engine_wheel(
    ptr: *mut WasmHost,
    wheel: u32,
    release: u32,
    y: f32,
    top: f32,
    height: f32,
    event_ms: f64,
) {
    (*ptr).engine.wheel_input(wheel, release != 0, y, top, height, event_ms);
}

/// Where the thumb of wheel `wheel` sits at the reported value `v`: 0 at the top of its travel, 1 at the bottom.
#[no_mangle]
pub extern "C" fn wheel_thumb(wheel: u32, v: f32) -> f32 {
    knob::wheel_thumb_of(wheel, v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::shell_text_ptr;
    use crate::{engine_create, engine_destroy, engine_get_param, engine_process, engine_set_param, WasmHost};
    use bass_synth_dsp::knob::{GESTURE_DRAG, GESTURE_KEY, GESTURE_PRESS, GESTURE_RELEASE, GESTURE_WHEEL};

    fn view(h: u32, v: f64) -> String {
        let n = knob_view(h, v);
        unsafe { String::from_utf8_lossy(core::slice::from_raw_parts(shell_text_ptr(), n)).into_owned() }
    }

    /// A gesture at no page time, applied as the next block would apply it.
    unsafe fn knob_now(e: *mut WasmHost, target: u32, gesture: u32, flags: u32, x: f64, y: f64) -> u32 {
        let r = engine_knob(e, target, gesture, flags, x, y, f64::NAN);
        crate::engine_inputs_flush(e);
        r
    }

    unsafe fn wheel_now(e: *mut WasmHost, wheel: u32, release: u32, y: f32, top: f32, height: f32) {
        engine_wheel(e, wheel, release, y, top, height, f64::NAN);
        crate::engine_inputs_flush(e);
    }

    fn put_key(s: &str) -> usize {
        unsafe { core::slice::from_raw_parts_mut(crate::ui_law::ui_text_ptr(), s.len()).copy_from_slice(s.as_bytes()) };
        s.len()
    }

    #[test]
    fn handles_are_reused_and_unknown_params_make_plain_knobs() {
        let a = knob_create(-1);
        let b = knob_create(403);
        assert_ne!(a, b);
        assert_eq!(knob_param(a), -1);
        assert_eq!(knob_param(b), 403);
        assert_eq!((knob_min(b), knob_max(b)), (-24.0, 24.0));
        assert_eq!(knob_param(knob_create(999_999)), -1);
        knob_free(a);
        assert_eq!(knob_max(a), 0.0, "a freed knob reads as nothing");
        assert_eq!(knob_param(a), -1);
        assert_eq!(knob_create(-1), a);
        assert_eq!(knob_max(9999), 0.0);
        knob_free(9999);
    }

    #[test]
    fn the_page_reads_the_pointer_and_holds_no_value() {
        let h = knob_create(-1);
        assert_eq!(knob_press(h, 0, 0.0, 0.0, 1000.0), 2);
        assert_eq!(knob_drag(h, 0, 0.0, -14.0), 2);
        assert_eq!(knob_drag(h, 0, 0.0, -20.0), 1);
        assert_eq!(knob_hold(h), 0);
        assert_eq!(knob_release(h), 1);
        assert_eq!(knob_drag(h, 0, 0.0, -30.0), 0);
        assert_eq!(knob_press(h, 0, 0.0, 0.0, 1100.0), 1, "a double press resets");
        assert_eq!(knob_key(put_key("ArrowDown"), 0), 2);
        assert_eq!(knob_key_dir(put_key("ArrowDown"), 0), -1.0);
        assert_eq!(knob_key_dir(put_key("ArrowRight"), 0), 1.0);
        assert_eq!(knob_key(put_key("Enter"), 16), 1);
        assert_eq!(knob_key(put_key("a"), 0), 0);
        knob_free(h);
    }

    #[test]
    fn the_view_draws_the_value_it_is_given() {
        let h = knob_create(-1);
        let v = view(h, 0.5);
        assert!(v.starts_with(
            "{\"bg\":\"M 13.03 46.97 A 24 24 0 1 1 46.97 46.97\",\"track\":\"M 13.03 46.97 A 24 24 0 0 1 30.00 6.00\""
        ));
        assert!(v.ends_with(",\"dotPx\":null,\"dot\":null,\"off\":false,\"neg\":false}"));
        assert_eq!(knob_dot_canvas(), 180);
        assert_eq!(knob_set_mod(h, 1, 0.0, 0.25, 0.0, 0.0, 1.0, 1.0, f64::NAN, f64::NAN), 1);
        let v = view(h, 0.5);
        assert!(v.contains("\"dotPx\":[90.00,7.50,7.50],\"dot\":[\"30.00\",\"2.50\"],\"off\":true,\"neg\":true}"));
        assert_eq!(knob_set_mod(h, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0), 1);
        assert_ne!(view(h, 0.25), view(h, 0.5));
        assert_eq!(view(9999, 0.5), "");
        knob_free(h);
        let g = knob_create(403);
        let mut text = String::new();
        bass_synth_dsp::ui_law::readout(
            meta(403).unwrap(),
            3.25,
            bass_synth_dsp::ui_law::Readout::Knob,
            &mut text,
        );
        assert!(view(g, 3.25).contains(&format!("\"text\":\"{text}\"")));
        knob_free(g);
    }

    #[test]
    fn the_engine_runs_knob_gestures_on_its_own_value() {
        unsafe {
            let e = engine_create(48_000.0);
            let m = meta(403).unwrap();
            engine_set_param(e, 403, 0.0);
            assert_eq!(
                knob_now(e, 403, GESTURE_DRAG, 0, 0.0, -70.0),
                0,
                "no drag before a press"
            );
            assert_eq!(knob_now(e, 403, GESTURE_PRESS, 0, 100.0, 100.0), 0);
            assert_eq!(knob_now(e, 403, GESTURE_DRAG, 0, 100.0, 30.0), 1);
            assert_eq!(engine_get_param(e, 403), bass_synth_dsp::param_meta::from_norm(m, 1.0));
            assert_eq!(knob_now(e, 403, GESTURE_RELEASE, 0, 0.0, 0.0), 0);
            assert_eq!(knob_now(e, 403, GESTURE_DRAG, 0, 100.0, 300.0), 0, "released");
            assert_eq!(engine_knob_value(e, 403), engine_get_param(e, 403));

            let id = 1800;
            engine_set_param(e, id, 0.5);
            knob_now(e, id, GESTURE_PRESS, 0, 0.0, 0.0);
            knob_now(e, id, GESTURE_DRAG, 0, 0.0, -14.0);
            assert!((engine_get_param(e, id) - 0.6).abs() < 1e-6);
            knob_now(e, id, GESTURE_DRAG, knob::FLAG_SHIFT, 0.0, -14.0);
            assert!(
                (engine_get_param(e, id) - (0.5 + 14.0 / 750.0)).abs() < 1e-6,
                "fine drag"
            );
            knob_now(e, id, GESTURE_RELEASE, 0, 0.0, 0.0);
            engine_set_param(e, id, 0.5);
            assert_eq!(knob_now(e, id, GESTURE_WHEEL, 0, 0.0, -1.0), 1);
            assert!((engine_get_param(e, id) - 0.53).abs() < 1e-6);
            assert_eq!(knob_now(e, id, GESTURE_KEY, knob::FLAG_SHIFT, -1.0, 0.0), 1);
            assert!((engine_get_param(e, id) - 0.52).abs() < 1e-6);
            assert_eq!(knob_now(e, id, GESTURE_KEY, 0, 0.0, 0.0), 0);
            assert_eq!(knob_now(e, 4_000_000, GESTURE_PRESS, 0, 0.0, 0.0), 0);
            assert_eq!(knob_now(e, 4_000_000, GESTURE_WHEEL, 0, 0.0, -1.0), 0);
            engine_process(e, 128);
            engine_destroy(e);
        }
    }

    #[test]
    fn env_knobs_move_their_param_through_the_knob_position() {
        use crate::env::{env_knob_get, env_knob_param};
        unsafe {
            let e = engine_create(48_000.0);
            let t = knob_target_env(1, 3);
            let id = env_knob_param(e, 1, 3);
            assert!(id > 0);
            assert_eq!(engine_knob_value(e, t), env_knob_get(e, 1, 3));
            let pos = env_knob_get(e, 1, 3);
            knob_now(e, t, GESTURE_PRESS, 0, 0.0, 0.0);
            knob_now(e, t, GESTURE_DRAG, 0, 0.0, -14.0);
            assert!((env_knob_get(e, 1, 3) - (pos + 0.1).min(1.0)).abs() < 1e-4);
            assert_eq!(engine_knob_value(e, knob_target_env(9, 0)), 0.0);
            engine_destroy(e);
        }
    }

    #[test]
    fn the_lfo_rate_knob_steps_through_the_rate_menu() {
        unsafe {
            let e = engine_create(48_000.0);
            let t = knob_target_lfo_rate(0);
            let mut menu = [(0u8, 0u8); 64];
            let (n, _) = bass_synth_dsp::lfo_edit::rate_menu(&(*e).engine.params.lfo_params[0], &mut menu);
            assert!(n > 2);
            knob_now(e, t, GESTURE_PRESS, 0, 0.0, 0.0);
            knob_now(e, t, GESTURE_DRAG, 0, 0.0, -1000.0);
            let (div, td) = menu[n - 1];
            assert_eq!(
                engine_get_param(e, bass_synth_dsp::modulation::lfo_param_id(0, knob::LFO_SYNC_DIV)),
                div as f32
            );
            assert_eq!(engine_get_param(e, knob::lfo_trip_dot_param(0)), td as f32);
            assert_eq!(engine_knob_value(e, t), 1.0);
            knob_now(e, t, GESTURE_DRAG, 0, 0.0, 1000.0);
            assert_eq!(engine_knob_value(e, t), 0.0);
            assert_eq!(engine_knob_value(e, knob_target_lfo_rate(999)), 0.0);
            engine_destroy(e);
        }
    }

    #[test]
    fn the_engine_sets_the_wheels_from_the_pointer() {
        unsafe {
            let e = engine_create(48_000.0);
            wheel_now(e, WHEEL_MOD, 0, 56.0, 0.0, 112.0);
            assert_eq!(engine_get_param(e, 1800), 0.5);
            assert_eq!((*e).engine.params.mod_wheel(), 0.5, "the store the audio path reads");
            wheel_now(e, WHEEL_MOD, 1, 0.0, 0.0, 112.0);
            assert_eq!(engine_get_param(e, 1800), 0.5, "the mod wheel stays where it is left");
            wheel_now(e, WHEEL_MOD, 0, -40.0, 0.0, 112.0);
            assert_eq!(engine_get_param(e, 1800), 1.0);
            wheel_now(e, WHEEL_PITCH, 0, 106.0, 0.0, 112.0);
            assert_eq!(engine_get_param(e, knob::PITCH_WHEEL_PARAM), -1.0);
            wheel_now(e, WHEEL_PITCH, 1, 0.0, 0.0, 0.0);
            assert_eq!(
                engine_get_param(e, knob::PITCH_WHEEL_PARAM),
                0.0,
                "the pitch wheel springs back"
            );
            assert_eq!(wheel_thumb(WHEEL_MOD, 1.0), 0.0);
            assert_eq!(wheel_thumb(WHEEL_PITCH, 0.0), 0.5);
            engine_destroy(e);
        }
    }

    #[test]
    fn the_mod_wheel_reaches_the_sound() {
        unsafe {
            let a = engine_create(48_000.0);
            let b = engine_create(48_000.0);
            for e in [a, b] {
                crate::engine_init_patch(e);
                engine_set_param(e, 180, 1.0);
                engine_set_param(e, 182, 200.0);
                crate::engine_note_on(e, 36, 0.9);
            }
            wheel_now(b, WHEEL_MOD, 0, 6.0, 0.0, 112.0);
            let mut differs = false;
            for _ in 0..40 {
                engine_process(a, 128);
                engine_process(b, 128);
                let la = core::slice::from_raw_parts(crate::engine_out_l_ptr(a), 128);
                let lb = core::slice::from_raw_parts(crate::engine_out_l_ptr(b), 128);
                differs |= la != lb;
            }
            assert!(differs, "the wheel opens Filter 1 with no Mod Wheel row");
            engine_destroy(a);
            engine_destroy(b);
        }
    }
}
