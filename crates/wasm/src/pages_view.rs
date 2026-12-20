//! The MIX page, the MATRIX page and the filter panel: a bridge to `bass_synth_dsp::pages_view`. `pages_*` are the
//! page's own laws (readouts, rules, control geometry); `engine_pages_*` run in the engine: drags and keys on faders,
//! sliders and curve bends (the drags in progress live here), the filter displays and the matrix row graphs.

use crate::shell::{jstr, put_shell};
use crate::WasmHost;
use bass_synth_dsp::filter::{self, write_curve_db, FilterExtra, SynthFilterParams, CURVE_BINS, FILTER_MENU_ORDER};
use bass_synth_dsp::knob::GESTURE_KEY;
use bass_synth_dsp::matrix::slot_field_id;
use bass_synth_dsp::pages_view::{self as pv, Drags};
use bass_synth_dsp::param_meta::meta;
use bass_synth_dsp::ui_law::{self, Readout};
use std::cell::RefCell;
use std::fmt::Write;

#[derive(Clone, Copy, PartialEq, Eq)]
struct FilterCurveKey {
    kind: u8,
    cutoff_bits: u32,
    res_bits: u32,
    drive_bits: u32,
    fat_bits: u32,
    mix_bits: u32,
    keytrack_bits: u32,
    pan_bits: u32,
    clean: bool,
    sr_bits: u32,
}

impl FilterCurveKey {
    fn of(p: &SynthFilterParams, ex: &FilterExtra, sr: f32) -> Self {
        Self {
            kind: p.kind as u8,
            cutoff_bits: p.cutoff_hz.to_bits(),
            res_bits: p.resonance.to_bits(),
            drive_bits: p.drive.to_bits(),
            fat_bits: p.fat.to_bits(),
            mix_bits: p.mix.to_bits(),
            keytrack_bits: p.keytrack.to_bits(),
            pan_bits: ex.pan.to_bits(),
            clean: ex.clean,
            sr_bits: sr.to_bits(),
        }
    }
}

struct CachedCurve {
    key: Option<FilterCurveKey>,
    bins: Vec<f32>,
}

fn with_filter_curve<R>(
    slot: usize,
    p: &SynthFilterParams,
    ex: &FilterExtra,
    sr: f32,
    f: impl FnOnce(&[f32]) -> R,
) -> R {
    let key = FilterCurveKey::of(p, ex, sr);
    CURVES.with(|c| {
        let mut c = c.borrow_mut();
        let entry = &mut c[slot.min(1)];
        if entry.key != Some(key) {
            write_curve_db(p, ex, sr, &mut entry.bins);
            entry.key = Some(key);
        }
        f(&entry.bins)
    })
}

thread_local! {
    static DRAGS: RefCell<Drags> = const { RefCell::new(Vec::new()) };
    static CURVES: RefCell<[CachedCurve; 2]> = RefCell::new([
        CachedCurve { key: None, bins: vec![0.0; 2 * CURVE_BINS] },
        CachedCurve { key: None, bins: vec![0.0; 2 * CURVE_BINS] },
    ]);
    static PAD_OUT: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
}

/// Readouts `pages_readout` gives, by kind.
pub const READOUTS: [&str; 5] = ["FILTER_PAN", "MIX_PAN", "PERCENT", "BALANCE", "BEND"];
/// Samples of a matrix row's OUT graph and of a CRV thumbnail.
const GRAPH_SAMPLES: usize = 29;
const THUMB_SAMPLES: usize = 13;
/// `engine_pages_filter_view`: the y of 0 dB, then `pv::pad_view`.
const PAD_AT: usize = 1;
/// `engine_pages_out_graph`: grey (1) or not, the row's source, the zero line's y, then x, y px pairs.
const GRAPH_HEAD: usize = 3;

pub(crate) fn page_ids() -> Vec<(&'static str, &'static str, u32)> {
    let mut v = vec![
        ("PAGE_CONTROL", "FADER", pv::Control::Fader as u32),
        ("PAGE_CONTROL", "SLIDER", pv::Control::Slider as u32),
        ("PAGE_CONTROL", "BEND", pv::Control::Bend as u32),
        ("PAGE_PAD", "ZERO", 0),
        ("PAGE_PAD", "LIT", PAD_AT as u32),
        ("PAGE_PAD", "STEREO", PAD_AT as u32 + 1),
        ("PAGE_PAD", "LINE", PAD_AT as u32 + 2),
        ("PAGE_PAD", "HANDLE_R", PAD_AT as u32 + 3),
        ("PAGE_PAD", "HANDLE_X", PAD_AT as u32 + 4),
        ("PAGE_PAD", "HANDLE_Y", PAD_AT as u32 + 5),
        ("PAGE_PAD", "RING", PAD_AT as u32 + 6),
        ("PAGE_PAD", "GRIDS", PAD_AT as u32 + 7),
        ("PAGE_PAD", "GRID", PAD_AT as u32 + 8),
        ("PAGE_PAD", "POINTS", (PAD_AT + pv::PAD_HEAD) as u32 - 1),
        ("PAGE_PAD", "HEAD", (PAD_AT + pv::PAD_HEAD) as u32),
        ("PAGE_GRAPH", "DIM", 0),
        ("PAGE_GRAPH", "SRC", 1),
        ("PAGE_GRAPH", "ZERO", 2),
        ("PAGE_GRAPH", "HEAD", GRAPH_HEAD as u32),
    ];
    v.extend(READOUTS.iter().zip(0u32..).map(|(&n, i)| ("PAGE_READOUT", n, i)));
    v
}

fn readout(kind: u32, v: f32) -> String {
    match kind {
        0 => pv::filter_pan_text(v),
        1 => pv::mix_pan_text(v),
        2 => pv::percent_text(v),
        3 => pv::balance_text(v),
        4 => pv::bend_text(v),
        _ => String::new(),
    }
}

/// Readout `kind` (`READOUTS`) of `v` into the UI text buffer; returns the byte length.
#[no_mangle]
pub extern "C" fn pages_readout(kind: u32, v: f32) -> usize {
    crate::ui_law::put(&readout(kind, v))
}

/// Param `slot` of filter `f`.
#[no_mangle]
pub extern "C" fn pages_filter_param(f: u32, slot: u32) -> u32 {
    pv::filter_param(f, slot)
}

/// Enable switch of mixer channel `c`.
#[no_mangle]
pub extern "C" fn pages_enable_param(c: u32) -> u32 {
    pv::channel_enable_param(c)
}

/// Mixer channel of filter `f`: after the sources.
#[no_mangle]
pub extern "C" fn pages_filter_channel(f: u32) -> u32 {
    bass_synth_dsp::mixer::NUM_MIX_SOURCES as u32 + f.min(1)
}

#[no_mangle]
pub extern "C" fn pages_is_on(v: f32) -> u32 {
    pv::is_on(v) as u32
}

#[no_mangle]
pub extern "C" fn pages_menu_index(v: f32) -> i32 {
    pv::menu_index(v)
}

/// The filter type `dir` places from type `cur` in menu order.
#[no_mangle]
pub extern "C" fn pages_filter_type_step(cur: f32, dir: i32) -> u32 {
    pv::cycle_step(&FILTER_MENU_ORDER, cur, dir) as u32
}

#[no_mangle]
pub extern "C" fn pages_source_route_entry(v: f32) -> i32 {
    pv::source_route_entry(v)
}

#[no_mangle]
pub extern "C" fn pages_balance_shown(v: f32) -> u32 {
    pv::balance_shown(v) as u32
}

#[no_mangle]
pub extern "C" fn pages_filter1_route_entry(series: f32, out: f32) -> i32 {
    pv::filter1_route_entry(series, out)
}

/// Whether a `mix_filter_split` answer `m` feeds filter `f`.
#[no_mangle]
pub extern "C" fn pages_split_feeds(m: f32, f: u32) -> u32 {
    pv::split_feeds(m, f) as u32
}

#[no_mangle]
pub extern "C" fn pages_aux_in_use(aux: f32, out: f32, aux_curve: f32, inv: f32) -> u32 {
    pv::aux_in_use(aux, out, aux_curve, inv) as u32
}

#[no_mangle]
pub extern "C" fn pages_canvas_dpr(raw: f32) -> f32 {
    pv::canvas_dpr(raw)
}

/// Backing size of a canvas side (`axis` 0 width, 1 height) laid out `rect` CSS px at `dpr`.
#[no_mangle]
pub extern "C" fn pages_canvas_side(rect: f32, dpr: f32, current: f32, axis: u32) -> f32 {
    let min = if axis == 0 { pv::CANVAS_MIN_W } else { pv::CANVAS_MIN_H };
    pv::canvas_side(rect, dpr, current, min)
}

/// CSS bottom of the `db` tick of level fader `id`, into the UI text buffer.
#[no_mangle]
pub extern "C" fn pages_fader_tick(id: u32, db: f32) -> usize {
    let t = meta(id).map_or(0.0, |m| ui_law::fader_db_pos(m, db));
    crate::ui_law::put(&pv::css_pct(t))
}

fn fader_json(id: u32, v: f32, modr: Option<(f32, f32)>) -> String {
    let Some(m) = meta(id) else { return "null".into() };
    let (t, bar) = pv::fader_view(m, v, modr);
    let mut text = String::new();
    ui_law::readout(m, v, Readout::Level, &mut text);
    let mut s = String::from("{\"pos\":");
    jstr(&mut s, &pv::css_pct(t));
    s.push_str(",\"text\":");
    jstr(&mut s, &text);
    s.push_str(",\"mod\":");
    match bar {
        Some((lo, len)) => {
            s.push_str("{\"bottom\":");
            jstr(&mut s, &pv::css_pct(lo));
            s.push_str(",\"height\":");
            jstr(&mut s, &pv::css_pct(len));
            s.push('}');
        }
        None => s.push_str("null"),
    }
    s.push('}');
    s
}

/// Level fader `id` at `v` with modulation `lo`..`hi` (`on` 0: none) as JSON into the shell text buffer:
/// `{ pos, text, mod: { bottom, height } | null }` (CSS percentages); returns the byte length.
#[no_mangle]
pub extern "C" fn pages_fader_view(id: u32, v: f32, on: u32, lo: f32, hi: f32) -> usize {
    put_shell(fader_json(id, v, (on != 0).then_some((lo, hi))))
}

fn slider_json(id: u32, v: f32) -> String {
    let Some(m) = meta(id) else { return "null".into() };
    let (left, width, thumb) = pv::slider_view(m, v);
    let mut s = String::from("{\"left\":");
    jstr(&mut s, &pv::css_pct(left));
    s.push_str(",\"width\":");
    jstr(&mut s, &pv::css_pct(width));
    s.push_str(",\"thumb\":");
    jstr(&mut s, &pv::css_pct(thumb));
    s.push_str(",\"text\":");
    jstr(&mut s, &pv::slider_text(v, m.min < 0.0));
    s.push('}');
    s
}

/// Matrix slider `id` at `v` as JSON into the shell text buffer: `{ left, width, thumb, text }`.
#[no_mangle]
pub extern "C" fn pages_slider_view(id: u32, v: f32) -> usize {
    put_shell(slider_json(id, v))
}

/// A pointer on filter `f`'s display at page time `event_ms` (`BassSynthEngine::filter_pad_input`).
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn engine_pages_filter_pad(
    ptr: *mut WasmHost,
    f: u32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    event_ms: f64,
) {
    (*ptr).engine.filter_pad_input(f, x, y, w, h, event_ms);
}

/// Entry `i` of Filter 1's output menu at page time `event_ms`.
#[no_mangle]
pub unsafe extern "C" fn engine_pages_filter1_route(ptr: *mut WasmHost, i: u32, event_ms: f64) {
    (*ptr).engine.filter1_route_input(i, event_ms);
}

/// A gesture (`KNOB_GESTURE`) on page control `kind` (`PAGE_CONTROL`) of param `id` at page time `event_ms`: `pos`
/// the pointer's page px (x on a slider, y on a fader or bend; KEY: the direction), `size` the control's length in px.
/// 1 when it queued a value.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn engine_pages_control(
    ptr: *mut WasmHost,
    kind: u32,
    id: u32,
    gesture: u32,
    flags: u32,
    pos: f64,
    size: f64,
    event_ms: f64,
) -> u32 {
    let e = &mut (*ptr).engine;
    let pos = along(kind, gesture, pos);
    DRAGS.with(|d| e.page_control_input(&mut d.borrow_mut(), kind, id, gesture, flags, pos, size, event_ms) as u32)
}

/// A page y grows downwards; a fader or bend grows upwards.
fn along(kind: u32, gesture: u32, pos: f64) -> f64 {
    let vertical = matches!(
        pv::Control::from_u32(kind),
        Some(pv::Control::Fader | pv::Control::Bend)
    );
    if vertical && gesture != GESTURE_KEY {
        -pos
    } else {
        pos
    }
}

/// Flips whether channel `c` feeds filter `f`.
#[no_mangle]
pub unsafe extern "C" fn engine_pages_toggle_split(ptr: *mut WasmHost, c: u32, f: u32) {
    (*ptr).engine.mix_toggle_filter_split(c as usize, f);
}

/// 1 when anything reaches filter `f`.
#[no_mangle]
pub unsafe extern "C" fn engine_pages_filter_fed(ptr: *const WasmHost, f: u32) -> u32 {
    (*ptr).engine.filter_fed(f) as u32
}

/// Filter `f`'s display `w` x `h` px at `dpr` into the ext buffer (`PAGE_PAD`): the y of 0 dB, then
/// `pv::pad_view`. It is lit while the filter is on and, on a `mini` display, fed. Returns the float count.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn engine_pages_filter_view(
    ptr: *mut WasmHost,
    f: u32,
    w: f32,
    h: f32,
    dpr: f32,
    mini: u32,
    trace: f32,
) -> usize {
    let host = &mut *ptr;
    let e = &host.engine;
    let f = f.min(1);
    let p = if f == 0 {
        &e.params.filter1_params
    } else {
        &e.params.filter2_params
    };
    let mini = mini != 0;
    let lit = pv::is_on(e.get_param(pv::filter_param(f, 0))) && (!mini || e.filter_fed(f));
    let cutoff = e.get_param(pv::filter_param(f, pv::SLOT_CUTOFF));
    let res = e.get_param(pv::filter_param(f, pv::SLOT_RES));
    let view = with_filter_curve(f as usize, p, &e.params.filter_extra[f as usize], e.sample_rate, |c| {
        pv::pad_view(c, CURVE_BINS, lit, cutoff, res, w, h, dpr, mini, trace)
    });
    let n = (PAD_AT + view.len()).min(host.ext_pcm.len());
    host.ext_pcm[0] = pv::db_y(0.0, h);
    host.ext_pcm[PAD_AT..n].copy_from_slice(&view[..n - PAD_AT]);
    n
}

/// Stateless main-thread filter display view (`PAGE_PAD`) computed from reported filter params so the AudioWorklet
/// never runs the impulse response or Goertzel DFT when the user moves UI controls.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn ui_filter_view(
    f: u32,
    enabled: f32,
    kind: f32,
    cutoff: f32,
    res: f32,
    drive: f32,
    fat: f32,
    mix: f32,
    keytrack: f32,
    pan: f32,
    clean: f32,
    sr: f32,
    fed: u32,
    w: f32,
    h: f32,
    dpr: f32,
    mini: u32,
    trace: f32,
) -> usize {
    let f = f.min(1);
    let mut p = SynthFilterParams::default();
    let mut ex = FilterExtra::default();
    for (slot, v) in [enabled, kind, cutoff, res, drive, fat, mix, keytrack, pan, clean]
        .into_iter()
        .enumerate()
    {
        if v.is_finite() {
            filter::set_param(&mut p, &mut ex, slot as u32, v);
        }
    }
    let mini = mini != 0;
    let lit = p.enabled && (!mini || fed != 0);
    let view = with_filter_curve(f as usize, &p, &ex, sr.max(1.0), |c| {
        pv::pad_view(c, CURVE_BINS, lit, p.cutoff_hz, p.resonance, w, h, dpr, mini, trace)
    });
    PAD_OUT.with(|out| {
        let mut out = out.borrow_mut();
        out.clear();
        out.push(pv::db_y(0.0, h));
        out.extend_from_slice(&view);
        out.len()
    })
}

#[no_mangle]
pub extern "C" fn ui_filter_view_ptr() -> *const f32 {
    PAD_OUT.with(|out| out.borrow().as_ptr())
}

/// Matrix row `slot`'s OUT graph on a `w` x `h` px canvas into the ext buffer (`PAGE_GRAPH`); returns the float
/// count.
#[no_mangle]
pub unsafe extern "C" fn engine_pages_out_graph(ptr: *mut WasmHost, slot: u32, w: f32, h: f32) -> usize {
    let host = &mut *ptr;
    let e = &host.engine;
    let mut ys = [0.0f32; GRAPH_SAMPLES];
    e.mod_out_graph(slot as usize, &mut ys);
    let src = e.get_param(slot_field_id(slot, 0));
    let bypass = e.get_param(slot_field_id(slot, 4));
    let mut out = vec![
        pv::graph_dim(bypass, src) as u32 as f32,
        pv::menu_index(src) as f32,
        h * 0.5,
    ];
    pv::out_graph_points(&ys, w, h, &mut out);
    let n = out.len().min(host.ext_pcm.len());
    host.ext_pcm[..n].copy_from_slice(&out[..n]);
    n
}

fn curve_json(e: &bass_synth_dsp::BassSynthEngine, slot: u32, aux: bool) -> String {
    let mut ys = [0.0f32; THUMB_SAMPLES];
    e.mod_curve_graph(slot as usize, aux, &mut ys);
    let id = slot_field_id(slot, if aux { 9 } else { 6 });
    let c = e.get_param(id);
    let custom = e.mod_curves.get(slot as usize).is_some_and(|p| p[aux as usize].on);
    let mut s = String::from("{\"d\":");
    jstr(&mut s, &pv::bend_path(&ys));
    let _ = write!(s, ",\"linear\":{},\"text\":", pv::bend_linear(c, custom));
    jstr(&mut s, &pv::bend_text(c));
    s.push('}');
    s
}

/// Matrix row `slot`'s CRV thumbnail (`aux` 1: its aux curve) as JSON into the text buffer: `{ d, linear, text }`
/// (SVG path, grey, readout). Returns the byte length.
#[no_mangle]
pub unsafe extern "C" fn engine_pages_curve_view(ptr: *mut WasmHost, slot: u32, aux: u32) -> usize {
    let host = &mut *ptr;
    let s = curve_json(&host.engine, slot, aux != 0);
    crate::write_text(host, &s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::shell_text_ptr;
    use crate::{engine_create, engine_destroy, engine_get_param, engine_inputs_flush, engine_set_param};
    use bass_synth_dsp::knob::{FLAG_SHIFT, GESTURE_DRAG, GESTURE_PRESS, GESTURE_RELEASE};

    fn ui_text(n: usize) -> String {
        unsafe { String::from_utf8_lossy(core::slice::from_raw_parts(crate::ui_law::ui_text_ptr(), n)).into_owned() }
    }

    fn shell(n: usize) -> String {
        unsafe { String::from_utf8_lossy(core::slice::from_raw_parts(shell_text_ptr(), n)).into_owned() }
    }

    fn text(e: *mut WasmHost, n: usize) -> String {
        unsafe { String::from_utf8_lossy(&(&(*e).text)[..n]).into_owned() }
    }

    #[test]
    fn readouts_and_rules_reach_the_page() {
        assert_eq!(ui_text(pages_readout(0, 0.25)), "L50");
        assert_eq!(ui_text(pages_readout(1, 0.35)), "+35");
        assert_eq!(ui_text(pages_readout(2, 0.426)), "43%");
        assert_eq!(ui_text(pages_readout(3, 0.25)), "75:25");
        assert_eq!(ui_text(pages_readout(4, 0.5)), "75%");
        assert_eq!(pages_readout(9, 0.5), 0);
        assert_eq!(pages_filter_param(1, 3), 193);
        assert_eq!(pages_enable_param(5), 180);
        assert_eq!(pages_enable_param(pages_filter_channel(1)), 190);
        assert_eq!((pages_is_on(0.5), pages_is_on(0.2)), (1, 0));
        assert_eq!(pages_menu_index(2.5), 3);
        let first = FILTER_MENU_ORDER[0];
        assert_eq!(pages_filter_type_step(first as f32, 1), FILTER_MENU_ORDER[1] as u32);
        assert_eq!(
            pages_filter_type_step(first as f32, -1),
            *FILTER_MENU_ORDER.last().unwrap() as u32
        );
        assert_eq!(pages_source_route_entry(4.0), 2);
        assert_eq!((pages_balance_shown(2.0), pages_balance_shown(3.0)), (1, 0));
        assert_eq!(pages_filter1_route_entry(0.0, 2.0), 3);
        assert_eq!((pages_split_feeds(2.0, 1), pages_split_feeds(-1.0, 1)), (1, 0));
        assert_eq!(pages_aux_in_use(0.0, 0.5, 0.0, 0.0), 1);
        assert_eq!(pages_canvas_dpr(3.0), 2.0);
        assert_eq!(pages_canvas_side(10.0, 1.0, 7.0, 0), pv::CANVAS_MIN_W);
        assert_eq!(pages_canvas_side(10.0, 1.0, 7.0, 1), pv::CANVAS_MIN_H);
        assert_eq!(pages_canvas_side(0.0, 1.0, 7.0, 1), 7.0);
        let ids = page_ids();
        let id = |g: &str, n: &str| ids.iter().find(|e| e.0 == g && e.1 == n).unwrap().2;
        assert_eq!(id("PAGE_PAD", "HEAD") as usize, PAD_AT + pv::PAD_HEAD);
        assert_eq!(id("PAGE_PAD", "POINTS"), id("PAGE_PAD", "GRID") + 3);
        assert_eq!(id("PAGE_READOUT", "BEND"), 4);
    }

    #[test]
    fn fader_and_slider_views_are_css() {
        let n = pages_fader_view(2344, 0.0, 0, 0.0, 0.0);
        let v = shell(n);
        assert!(v.starts_with("{\"pos\":\"") && v.ends_with("\"mod\":null}"), "{v}");
        let v = shell(pages_fader_view(2344, 0.0, 1, 0.0, 0.5));
        assert!(v.contains("\"mod\":{\"bottom\":"), "{v}");
        assert_eq!(shell(pages_fader_view(999_999, 0.0, 0, 0.0, 0.0)), "null");
        let amt = slot_field_id(0, 2);
        assert_eq!(
            shell(pages_slider_view(amt, 0.5)),
            "{\"left\":\"50.0%\",\"width\":\"25.0%\",\"thumb\":\"75.0%\",\"text\":\"+50%\"}"
        );
        let m = meta(2344).unwrap();
        assert_eq!(
            ui_text(pages_fader_tick(2344, 0.0)),
            pv::css_pct(ui_law::fader_db_pos(m, 0.0))
        );
    }

    #[test]
    fn page_controls_drag_in_the_engine() {
        let e = engine_create(48_000.0);
        let id = slot_field_id(0, 6);
        unsafe {
            assert_eq!(engine_pages_control(e, 2, id, GESTURE_PRESS, 0, 0.0, 0.0, f64::NAN), 0);
            assert_eq!(engine_pages_control(e, 2, id, GESTURE_DRAG, 0, -45.0, 0.0, f64::NAN), 1);
            engine_inputs_flush(e);
            assert_eq!(engine_get_param(e, id), 0.5);
            engine_pages_control(e, 2, id, GESTURE_RELEASE, 0, 0.0, 0.0, f64::NAN);
            assert_eq!(
                engine_pages_control(e, 2, id, GESTURE_DRAG, 0, 90.0, 0.0, f64::NAN),
                0,
                "released"
            );
            assert_eq!(
                engine_pages_control(e, 2, id, GESTURE_KEY, FLAG_SHIFT, -1.0, 0.0, f64::NAN),
                1
            );
            engine_inputs_flush(e);
            assert!((engine_get_param(e, id) - 0.45).abs() < 1e-6);
            assert_eq!(along(0, GESTURE_DRAG, 5.0), -5.0, "a fader grows upwards");
            assert_eq!(along(1, GESTURE_DRAG, 5.0), 5.0);
            assert_eq!(along(2, GESTURE_KEY, 1.0), 1.0);
            engine_pages_filter_pad(e, 0, 0.0, 0.0, 100.0, 50.0, f64::NAN);
            engine_pages_filter1_route(e, 0, f64::NAN);
            engine_inputs_flush(e);
            assert_eq!(engine_get_param(e, pv::filter_param(0, pv::SLOT_RES)), pv::RES_MAX);
            assert_eq!(engine_get_param(e, pv::FILTER_SERIES), 1.0);
            engine_destroy(e);
        }
    }

    #[test]
    fn filter_views_and_splits_come_from_the_engine() {
        let e = engine_create(48_000.0);
        unsafe {
            let (a, b) = (*e).engine.mix_filter_split(1);
            engine_pages_toggle_split(e, 1, 1);
            assert_eq!((*e).engine.mix_filter_split(1), (a, !b));
            for c in 0..bass_synth_dsp::mixer::NUM_MIX_SOURCES {
                (*e).engine.mix_set_filter_split(c, false, false);
            }
            engine_set_param(e, pv::FILTER_SERIES, 0.0);
            assert_eq!(engine_pages_filter_fed(e, 0), 0);
            engine_set_param(e, pv::filter_param(0, 0), 1.0);
            let n = engine_pages_filter_view(e, 0, 40.0, 20.0, 1.0, 0, 2.0);
            let v = (&(*e).ext_pcm)[..n].to_vec();
            assert_eq!(v[0], pv::db_y(0.0, 20.0));
            assert_eq!(v[PAD_AT], 1.0, "a full display is lit while the filter is on");
            assert_eq!(
                n,
                PAD_AT + pv::PAD_HEAD + 2 * v[PAD_AT + pv::PAD_HEAD - 1] as usize * (1 + v[PAD_AT + 1] as usize)
            );
            engine_pages_filter_view(e, 0, 40.0, 20.0, 1.0, 1, 2.0);
            assert_eq!(
                (&(*e).ext_pcm)[PAD_AT],
                0.0,
                "a mini display is dim while nothing feeds it"
            );
            let n = engine_pages_out_graph(e, 0, 56.0, 32.0);
            assert_eq!(n, GRAPH_HEAD + 2 * GRAPH_SAMPLES);
            assert_eq!(&(&(*e).ext_pcm)[..GRAPH_HEAD], &[1.0, 0.0, 16.0], "no source: grey");
            let n = engine_pages_curve_view(e, 0, 0);
            let s = text(e, n);
            assert!(
                s.starts_with("{\"d\":\"M2.0 ") && s.ends_with("\"linear\":true,\"text\":\"50%\"}"),
                "{s}"
            );
            engine_destroy(e);
        }
    }
}
