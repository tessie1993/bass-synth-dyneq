//! The rotary knob widget: its value law (a param's taper, or a plain 0..1 position), what a press, drag, wheel
//! turn or arrow key does to the value, and the SVG geometry of the dial in a 60 x 60 view box. The shell forwards
//! the raw events and draws `Knob::view`.

use crate::param_meta::{self, ParamMeta};
use crate::ui_law::{self, Readout};

pub const VIEW_BOX: f64 = 60.0;
const CENTRE: f64 = 30.0;
const TRACK_R: f64 = 24.0;
const MOD_R: f64 = 27.5;
const START_DEG: f64 = 135.0;
const SWEEP_DEG: f64 = 270.0;
const POINTER_IN: f64 = 6.0;
const POINTER_OUT: f64 = 16.5;
const DOT_R: f64 = 2.5;
/// Side in px of the bitmap the shell draws the live modulation dot on, laid over the view box: the dot moves every
/// frame, and a canvas redraw skips the page repaint an SVG attribute change costs.
pub const DOT_CANVAS_PX: f64 = 180.0;
/// A press held this long without moving opens the control menu.
pub const HOLD_MS: u32 = 520;
/// A second press within this time resets the value.
const DOUBLE_TAP_MS: f64 = 280.0;
/// Pixels of drag for the whole travel, normal and fine (Shift).
pub const DRAG_PX: f64 = 140.0;
const FINE_DRAG_PX: f64 = 750.0;
/// Movement that turns a press into a drag, for a mouse or pen and for touch.
const MOVE_PX: f64 = 4.0;
const MOVE_PX_TOUCH: f64 = 8.0;
const WHEEL_STEP: f64 = 0.03;
const FINE_WHEEL_STEP: f64 = 0.005;
const KEY_STEP: f64 = 0.05;
const FINE_KEY_STEP: f64 = 0.01;

/// Event flags: Shift held, Ctrl / Meta / Alt held, a touch pointer, a mouse button other than the primary one, the
/// knob offers typed entry.
pub const FLAG_SHIFT: u32 = 1;
pub const FLAG_RESET: u32 = 2;
pub const FLAG_TOUCH: u32 = 4;
pub const FLAG_SECONDARY: u32 = 8;
pub const FLAG_TYPED: u32 = 16;

/// What a press does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Ignore = 0,
    Reset = 1,
    Drag = 2,
}

/// What a pointer move does: nothing (no drag), a new value, or a new value from the move that ends the hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    None = 0,
    Value = 1,
    ValueMoved = 2,
}

/// What a key does: nothing, open typed entry, or a step of the value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    None = 0,
    Type = 1,
    Step = 2,
}

pub const PRESS_NAMES: [&str; 3] = ["IGNORE", "RESET", "DRAG"];
pub const MOVE_NAMES: [&str; 3] = ["NONE", "VALUE", "MOVED"];
pub const KEY_NAMES: [&str; 3] = ["NONE", "TYPE", "STEP"];

/// Modulation the dial shows, in knob fractions from the value. NaN stands for a field the caller left out;
/// `active` 0 dims it, `sel` 0 shows the range as other sources'.
#[derive(Clone, Copy, Debug)]
pub struct ModRange {
    pub lo: f64,
    pub hi: f64,
    pub cur: f64,
    pub active: f64,
    pub neg: f64,
    pub sel: f64,
    pub olo: f64,
    pub ohi: f64,
}

impl ModRange {
    fn fields(&self) -> [f64; 8] {
        [
            self.lo,
            self.hi,
            self.cur,
            self.active,
            self.neg,
            self.sel,
            self.olo,
            self.ohi,
        ]
    }

    fn same(&self, o: &ModRange) -> bool {
        self.fields()
            .iter()
            .zip(o.fields())
            .all(|(&a, b)| a == b || (a.is_nan() && b.is_nan()))
    }
}

/// The dial as SVG: path data of the background track, the value track, the other sources' ring and the selected
/// source's ring (empty when not shown), the pointer line (x1, y1, x2, y2), the live modulation dot, and the classes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct KnobView {
    pub bg: String,
    pub track: String,
    pub other: String,
    pub ring: String,
    pub pointer: [String; 4],
    pub dot: Option<[String; 2]>,
    /// The live modulation dot on the `DOT_CANVAS_PX` bitmap: centre x, y and radius in its px.
    pub dot_px: Option<[f64; 3]>,
    pub text: String,
    pub off: bool,
    pub neg: bool,
}

/// `x` with two decimals as the page always printed them: ties round away from zero, and -0 prints as 0.00.
pub fn fixed2(x: f64) -> String {
    let eighths = x.abs() * 8.0;
    if x.is_finite() && eighths.fract() == 0.0 && eighths % 2.0 == 1.0 && eighths < 1e15 {
        let cents = (eighths as u64 * 25).div_ceil(2);
        let sign = if x < 0.0 { "-" } else { "" };
        return format!("{sign}{}.{:02}", cents / 100, cents % 100);
    }
    if x == 0.0 {
        return "0.00".into();
    }
    format!("{x:.2}")
}

/// f32 as the shortest decimal that reads back to it, so 0.707 stays 0.707 as a double.
pub fn shortest(x: f32) -> f64 {
    format!("{x}").parse().unwrap_or(x as f64)
}

/// Nearest integer, halves rounding up (towards +inf).
pub fn round_half_up(x: f64) -> f64 {
    let f = x.floor();
    if x - f >= 0.5 {
        f + 1.0
    } else {
        f
    }
}

/// What key `key` (a DOM key name) does on a dial, and its direction for a step (+1 up / right, -1 down / left).
pub fn key_dir(key: &str, flags: u32) -> (Key, f64) {
    match key {
        "Enter" if flags & FLAG_TYPED != 0 => (Key::Type, 0.0),
        "ArrowUp" | "ArrowRight" => (Key::Step, 1.0),
        "ArrowDown" | "ArrowLeft" => (Key::Step, -1.0),
        _ => (Key::None, 0.0),
    }
}

/// The pitch and mod wheels beside the keyboard: the pitch wheel spans -1..1 and springs back to 0 on release, the
/// mod wheel spans 0..1 and stays where it is left. The track is inset this many px at each end.
const WHEEL_INSET_PX: f32 = 6.0;

/// Wheel value at pointer `y` px on a track whose top is at `top` px and that is `height` px tall.
pub fn wheel_value(spring: bool, y: f32, top: f32, height: f32) -> f32 {
    let lo = if spring { -1.0 } else { 0.0 };
    let span = (height - 2.0 * WHEEL_INSET_PX).max(1.0);
    let t = 1.0 - ((y - top - WHEEL_INSET_PX) / span).clamp(0.0, 1.0);
    if !t.is_finite() {
        return if spring { 0.0 } else { lo };
    }
    lo + t * (1.0 - lo)
}

/// Where the thumb of a wheel at `v` sits: 0 at the top of its travel, 1 at the bottom.
pub fn wheel_thumb(spring: bool, v: f32) -> f32 {
    let lo = if spring { -1.0 } else { 0.0 };
    let t = ((v - lo) / (1.0 - lo)).clamp(0.0, 1.0);
    if t.is_finite() {
        1.0 - t
    } else {
        1.0
    }
}

/// The keyboard wheels.
pub const WHEEL_PITCH: u32 = 0;
pub const WHEEL_MOD: u32 = 1;
/// The params the wheels set: the pitch wheel (-1..1) and the mod wheel.
pub const PITCH_WHEEL_PARAM: u32 = 1512;
pub const MOD_WHEEL_PARAM: u32 = crate::params::MOD_WHEEL;

/// The param and value a pointer on wheel `wheel` gives: at `y` px on its track (top `top`, `height` px tall), or
/// on `release` the pitch wheel's spring back to 0 (the mod wheel stays). None for an unknown wheel or a release
/// that sets nothing.
pub fn wheel_gesture(wheel: u32, release: bool, y: f32, top: f32, height: f32) -> Option<(u32, f32)> {
    let spring = match wheel {
        WHEEL_PITCH => true,
        WHEEL_MOD => false,
        _ => return None,
    };
    let id = if spring { PITCH_WHEEL_PARAM } else { MOD_WHEEL_PARAM };
    match (release, spring) {
        (true, true) => Some((id, 0.0)),
        (true, false) => None,
        _ => Some((id, wheel_value(spring, y, top, height))),
    }
}

/// Where the thumb of wheel `wheel` sits at `v` (`wheel_thumb`).
pub fn wheel_thumb_of(wheel: u32, v: f32) -> f32 {
    wheel_thumb(wheel == WHEEL_PITCH, v)
}

/// Knob gestures the engine runs (`BassSynthEngine::knob_gesture`).
pub const GESTURE_PRESS: u32 = 0;
pub const GESTURE_DRAG: u32 = 1;
pub const GESTURE_RELEASE: u32 = 2;
pub const GESTURE_WHEEL: u32 = 3;
pub const GESTURE_KEY: u32 = 4;
pub const GESTURE_NAMES: [&str; 5] = ["PRESS", "DRAG", "RELEASE", "WHEEL", "KEY"];

/// Knob targets beyond a param id: an envelope panel knob (`env` << 4 | field), an LFO's synced RATE knob (lfo).
const TARGET_KIND: u32 = 0xF000_0000;
const TARGET_ENV: u32 = 0x1000_0000;
const TARGET_LFO_RATE: u32 = 0x2000_0000;
/// The LFO's sync division param field, and its TRIP / DOT aux param.
pub const LFO_SYNC_DIV: u32 = 5;
const LFO_AUX_BASE: u32 = 1700;
const LFO_AUX_STRIDE: u32 = 8;
const LFO_AUX_TRIP_DOT: u32 = 3;

/// The TRIP / DOT param of LFO `lfo`.
pub fn lfo_trip_dot_param(lfo: usize) -> u32 {
    LFO_AUX_BASE + LFO_AUX_STRIDE * lfo as u32 + LFO_AUX_TRIP_DOT
}

/// What a knob turns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Param(u32),
    /// ENV `env`'s panel knob `field`, a 0..1 position (`envelope::knob_pos`).
    Env(usize, u32),
    /// LFO `lfo`'s synced RATE knob, a 0..1 position through its rate menu.
    LfoRate(usize),
}

impl Target {
    /// The knob target `code` names (a param id, `target_env` or `target_lfo_rate`); None when out of range.
    pub fn of(code: u32) -> Option<Target> {
        match code & TARGET_KIND {
            0 => Some(Target::Param(code)),
            TARGET_ENV => {
                let (e, f) = (((code >> 4) & 0xF) as usize, code & 0xF);
                (e < crate::modulation::NUM_ENVS && f < crate::envelope::KNOB_FIELDS).then_some(Target::Env(e, f))
            }
            TARGET_LFO_RATE => {
                let l = (code & 0xFFFF) as usize;
                (l < crate::modulation::NUM_LFOS).then_some(Target::LfoRate(l))
            }
            _ => None,
        }
    }
}

/// Knob target of ENV `env`'s panel knob `field`.
pub fn target_env(env: u32, field: u32) -> u32 {
    TARGET_ENV | (env.min(15) << 4) | field.min(15)
}

/// Knob target of LFO `lfo`'s synced RATE knob.
pub fn target_lfo_rate(lfo: u32) -> u32 {
    TARGET_LFO_RATE | lfo.min(0xFFFF)
}

fn polar(radius: f64, deg: f64) -> (f64, f64) {
    let rad = (deg * core::f64::consts::PI) / 180.0;
    (CENTRE + radius * rad.cos(), CENTRE + radius * rad.sin())
}

fn arc_path(radius: f64, a0: f64, a1: f64) -> String {
    if (a1 - a0).abs() < 0.1 {
        return String::new();
    }
    let (s, e) = (a0.min(a1), a0.max(a1));
    let (x0, y0) = polar(radius, s);
    let (x1, y1) = polar(radius, e);
    let large = if e - s > 180.0 { 1 } else { 0 };
    format!(
        "M {} {} A {radius} {radius} 0 {large} 1 {} {}",
        fixed2(x0),
        fixed2(y0),
        fixed2(x1),
        fixed2(y1)
    )
}

fn or0(x: f64) -> f64 {
    if x.is_nan() {
        0.0
    } else {
        x
    }
}

/// The pointer side of a dial: taps, holds and drags read from the pointer alone, with no value. The page keeps
/// one per dial to decide what a press or move is; the value moves only in the engine.
#[derive(Clone, Debug, Default)]
pub struct Pointer {
    dragging: bool,
    start: (f64, f64),
    last_tap: f64,
    moved: bool,
}

impl Pointer {
    /// A press at (`x`, `y`) px at time `now` ms.
    pub fn press(&mut self, flags: u32, x: f64, y: f64, now: f64) -> Press {
        if flags & FLAG_SECONDARY != 0 {
            return Press::Ignore;
        }
        self.moved = false;
        if now - self.last_tap < DOUBLE_TAP_MS || flags & FLAG_RESET != 0 {
            self.last_tap = 0.0;
            return Press::Reset;
        }
        self.last_tap = now;
        self.dragging = true;
        self.start = (x, y);
        Press::Drag
    }

    /// Starts a drag at (`x`, `y`) px with no tap or reset (the engine side of a press).
    pub fn begin(&mut self, x: f64, y: f64) {
        self.moved = false;
        self.dragging = true;
        self.start = (x, y);
    }

    /// The press was held still for `HOLD_MS`: true opens the menu and ends the drag.
    pub fn hold(&mut self) -> bool {
        if self.moved {
            return false;
        }
        self.dragging = false;
        true
    }

    /// A pointer move to (`x`, `y`) px: no drag, a move inside the hold, or the move that ends the hold.
    pub fn drag(&mut self, flags: u32, x: f64, y: f64) -> Move {
        if !self.dragging {
            return Move::None;
        }
        let limit = if flags & FLAG_TOUCH != 0 {
            MOVE_PX_TOUCH
        } else {
            MOVE_PX
        };
        if !self.moved && (x - self.start.0).hypot(y - self.start.1) > limit {
            self.moved = true;
            return Move::ValueMoved;
        }
        Move::Value
    }

    /// Pointer up or cancel: true when it ended a drag.
    pub fn release(&mut self) -> bool {
        std::mem::replace(&mut self.dragging, false)
    }

    /// Travel (0..1 of the whole sweep) of a drag to (`x`, `y`) px: up or right is positive.
    fn travel(&self, flags: u32, x: f64, y: f64) -> f64 {
        let sens = if flags & FLAG_SHIFT != 0 { FINE_DRAG_PX } else { DRAG_PX };
        (self.start.1 - y + (x - self.start.0)) / sens
    }
}

/// What a dial draws: the law of its param (range, taper, readout) and the modulation shown, with no value. The
/// page keeps one per dial and draws the value the engine reported.
#[derive(Clone, Debug)]
pub struct Dial {
    param: Option<&'static ParamMeta>,
    min: f64,
    max: f64,
    modr: Option<ModRange>,
}

impl Dial {
    /// A dial on `param`, or on a plain 0..1 position.
    pub fn new(param: Option<&'static ParamMeta>) -> Self {
        Dial {
            param,
            min: param.map_or(0.0, |m| shortest(m.min)),
            max: param.map_or(1.0, |m| shortest(m.max)),
            modr: None,
        }
    }

    pub fn min(&self) -> f64 {
        self.min
    }

    pub fn max(&self) -> f64 {
        self.max
    }

    fn clamp(&self, v: f64) -> f64 {
        self.min.max(self.max.min(v))
    }

    fn norm_of(&self, v: f64) -> f64 {
        match self.param {
            Some(m) => param_meta::to_norm(m, v as f32) as f64,
            None => self.clamp(v),
        }
    }

    fn value_at(&self, t: f64) -> f64 {
        match self.param {
            Some(m) => param_meta::from_norm(m, t as f32) as f64,
            None => 0f64.max(1f64.min(t)),
        }
    }

    /// Sets the modulation shown; returns false when it is what is shown already.
    pub fn set_mod(&mut self, m: Option<ModRange>) -> bool {
        let same = match (&self.modr, &m) {
            (None, None) => true,
            (Some(a), Some(b)) => a.same(b),
            _ => false,
        };
        self.modr = m;
        !same
    }

    /// The dial at `value`.
    pub fn view(&self, value: f64) -> KnobView {
        let t = self.norm_of(value);
        let angle = START_DEG + t * SWEEP_DEG;
        let bipolar = self.min < 0.0 && self.max > 0.0;
        let anchor_t = if bipolar { self.norm_of(0.0) } else { 0.0 };
        let anchor = START_DEG + anchor_t * SWEEP_DEG;
        let (px0, py0) = polar(POINTER_IN, angle);
        let (px1, py1) = polar(POINTER_OUT, angle);
        let mut v = KnobView {
            bg: arc_path(TRACK_R, START_DEG, START_DEG + SWEEP_DEG),
            track: arc_path(TRACK_R, anchor, angle),
            pointer: [fixed2(px0), fixed2(py0), fixed2(px1), fixed2(py1)],
            ..KnobView::default()
        };
        if let Some(p) = self.param {
            ui_law::readout(p, value as f32, Readout::Knob, &mut v.text);
        }
        if let Some(m) = self.modr {
            let at = |o: f64| START_DEG + 0f64.max(1f64.min(t + o)) * SWEEP_DEG;
            let arc = |lo: f64, hi: f64| arc_path(MOD_R, at(lo), at(hi));
            if m.sel == 0.0 {
                v.other = arc(m.lo, m.hi);
            } else {
                v.other = arc(or0(m.olo), or0(m.ohi));
                v.ring = arc(m.lo, m.hi);
            }
            if m.cur.is_finite() {
                let (x, y) = polar(MOD_R, at(m.cur));
                v.dot = Some([fixed2(x), fixed2(y)]);
                let k = DOT_CANVAS_PX / VIEW_BOX;
                v.dot_px = Some([x * k, y * k, DOT_R * k]);
            }
            v.off = m.active == 0.0;
            v.neg = !m.neg.is_nan() && m.neg != 0.0;
        }
        v
    }
}

/// A knob with its value: the engine runs one for a drag, wheel turn or key step on the value it holds.
#[derive(Clone, Debug)]
pub struct Knob {
    dial: Dial,
    default: f64,
    value: f64,
    pointer: Pointer,
    start_norm: f64,
}

impl Knob {
    /// A knob on `param` (its range, taper and readout), or on a plain 0..1 position. `value` and `default` are NaN
    /// when not given: the default is then the param's, else the value, else 0.5; the value is then the default.
    pub fn new(param: Option<&'static ParamMeta>, value: f64, default: f64) -> Self {
        let default = if default.is_finite() {
            default
        } else if let Some(m) = param {
            shortest(m.default)
        } else if value.is_finite() {
            value
        } else {
            0.5
        };
        Knob {
            dial: Dial::new(param),
            default,
            value: if value.is_finite() { value } else { default },
            pointer: Pointer::default(),
            start_norm: 0.0,
        }
    }

    pub fn min(&self) -> f64 {
        self.dial.min
    }

    pub fn max(&self) -> f64 {
        self.dial.max
    }

    pub fn value(&self) -> f64 {
        self.value
    }

    fn commit(&mut self, v: f64) {
        self.value = self.dial.clamp(v);
    }

    /// Takes `v` (from outside); ignored when not finite.
    pub fn set(&mut self, v: f64) {
        if v.is_finite() {
            self.value = self.dial.clamp(v);
        }
    }

    /// Back to the default, clamped into range.
    pub fn reset(&mut self) {
        self.commit(self.default);
    }

    /// A press at (`x`, `y`) px at time `now` ms.
    pub fn press(&mut self, flags: u32, x: f64, y: f64, now: f64) -> Press {
        let r = self.pointer.press(flags, x, y, now);
        if r == Press::Drag {
            self.start_norm = self.dial.norm_of(self.value);
        }
        r
    }

    /// Starts a drag at (`x`, `y`) px from the value held, with no tap or reset (the engine side of a press).
    pub fn begin(&mut self, x: f64, y: f64) {
        self.pointer.begin(x, y);
        self.start_norm = self.dial.norm_of(self.value);
    }

    /// The press was held still for `HOLD_MS`: true opens the menu and ends the drag.
    pub fn hold(&mut self) -> bool {
        self.pointer.hold()
    }

    /// A pointer move to (`x`, `y`) px: up or right raises the value.
    pub fn drag(&mut self, flags: u32, x: f64, y: f64) -> Move {
        let r = self.pointer.drag(flags, x, y);
        if r != Move::None {
            let t = 0f64.max(1f64.min(self.start_norm + self.pointer.travel(flags, x, y)));
            self.commit(self.dial.value_at(t));
        }
        r
    }

    /// Pointer up or cancel: true when it ended a drag.
    pub fn release(&mut self) -> bool {
        self.pointer.release()
    }

    /// A wheel turn: one step up for a negative `dy`, down otherwise.
    pub fn wheel(&mut self, flags: u32, dy: f64) {
        let step = if flags & FLAG_SHIFT != 0 {
            FINE_WHEEL_STEP
        } else {
            WHEEL_STEP
        };
        let step = step * if dy < 0.0 { 1.0 } else { -1.0 };
        let t = 0f64.max(1f64.min(self.dial.norm_of(self.value) + step));
        self.commit(self.dial.value_at(t));
    }

    /// Key `key` (a DOM key name) on the focused dial.
    pub fn key(&mut self, key: &str, flags: u32) -> Key {
        let (r, dir) = key_dir(key, flags);
        if r == Key::Step {
            self.step(flags, dir);
        }
        r
    }

    /// An arrow-key step: `dir` +1 up, -1 down.
    pub fn step(&mut self, flags: u32, dir: f64) {
        let step = if flags & FLAG_SHIFT != 0 {
            FINE_KEY_STEP
        } else {
            KEY_STEP
        };
        let t = self.dial.norm_of(self.value) + dir.signum() * step;
        self.commit(self.dial.value_at(t));
    }

    /// Sets the modulation shown; returns false when it is what is shown already.
    pub fn set_mod(&mut self, m: Option<ModRange>) -> bool {
        self.dial.set_mod(m)
    }

    pub fn view(&self) -> KnobView {
        self.dial.view(self.value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_gestures_give_their_param_and_the_pitch_wheel_springs_back() {
        assert_eq!(
            wheel_gesture(WHEEL_MOD, false, 6.0, 0.0, 112.0),
            Some((MOD_WHEEL_PARAM, 1.0))
        );
        assert_eq!(
            wheel_gesture(WHEEL_PITCH, false, 106.0, 0.0, 112.0),
            Some((PITCH_WHEEL_PARAM, -1.0))
        );
        assert_eq!(
            wheel_gesture(WHEEL_PITCH, true, 6.0, 0.0, 112.0),
            Some((PITCH_WHEEL_PARAM, 0.0))
        );
        assert_eq!(wheel_gesture(WHEEL_MOD, true, 6.0, 0.0, 112.0), None);
        assert_eq!(wheel_gesture(7, false, 6.0, 0.0, 112.0), None);
        assert_eq!(wheel_thumb_of(WHEEL_PITCH, 0.0), 0.5);
        assert_eq!(wheel_thumb_of(WHEEL_MOD, 0.0), 1.0);
    }

    #[test]
    fn knob_targets_name_a_param_an_env_knob_or_an_lfo_rate() {
        assert_eq!(Target::of(403), Some(Target::Param(403)));
        assert_eq!(Target::of(target_env(2, 5)), Some(Target::Env(2, 5)));
        assert_eq!(Target::of(target_lfo_rate(3)), Some(Target::LfoRate(3)));
        assert_eq!(Target::of(target_lfo_rate(999)), None);
        assert_eq!(Target::of(0x7000_0000), None);
        assert_eq!(lfo_trip_dot_param(2), 1719);
    }

    const NAN: f64 = f64::NAN;

    fn plain(value: f64) -> Knob {
        Knob::new(None, value, NAN)
    }

    fn modr(lo: f64, hi: f64) -> ModRange {
        ModRange {
            lo,
            hi,
            cur: NAN,
            active: 1.0,
            neg: NAN,
            sel: 1.0,
            olo: NAN,
            ohi: NAN,
        }
    }

    #[test]
    fn two_decimals_round_ties_away_from_zero() {
        assert_eq!(fixed2(30.125), "30.13");
        assert_eq!(fixed2(30.375), "30.38");
        assert_eq!(fixed2(-2.625), "-2.63");
        assert_eq!(fixed2(6.0), "6.00");
        assert_eq!(fixed2(13.504), "13.50");
        assert_eq!(fixed2(-0.0), "0.00");
        assert_eq!(fixed2(-0.001), "-0.00");
        assert_eq!(fixed2(30.000000000000004), "30.00");
        assert_eq!(fixed2(NAN), "NaN");
    }

    #[test]
    fn rounding_and_shortest_match_the_page() {
        assert_eq!(round_half_up(2.5), 3.0);
        assert_eq!(round_half_up(-2.5), -2.0);
        assert_eq!(round_half_up(-0.4), 0.0);
        assert!(round_half_up(NAN).is_nan());
        assert_eq!(shortest(0.707), 0.707);
        assert_eq!(shortest(20_000.0), 20_000.0);
    }

    #[test]
    fn defaults_come_from_the_param_then_the_value() {
        let k = plain(NAN);
        assert_eq!((k.value(), k.default, k.min(), k.max()), (0.5, 0.5, 0.0, 1.0));
        let k = plain(0.25);
        assert_eq!((k.value(), k.default), (0.25, 0.25));
        let k = Knob::new(None, 0.25, 0.75);
        assert_eq!((k.value(), k.default), (0.25, 0.75));
        let m = param_meta::meta(403).unwrap();
        let k = Knob::new(Some(m), NAN, NAN);
        assert_eq!(k.value(), shortest(m.default));
        assert_eq!((k.min(), k.max()), (shortest(m.min), shortest(m.max)));
        let mut k = Knob::new(None, 5.0, NAN);
        assert_eq!(k.value(), 5.0, "the first value is shown unclamped");
        k.reset();
        assert_eq!(k.value(), 1.0);
    }

    #[test]
    fn a_drag_maps_pixels_to_travel() {
        let mut k = plain(0.5);
        assert_eq!(k.press(0, 100.0, 100.0, 1000.0), Press::Drag);
        assert_eq!(k.drag(0, 100.0, 86.0), Move::ValueMoved);
        assert!((k.value() - 0.6).abs() < 1e-12);
        assert_eq!(k.drag(0, 107.0, 86.0), Move::Value, "right adds to up");
        assert!((k.value() - 0.65).abs() < 1e-12);
        assert_eq!(k.drag(FLAG_SHIFT, 100.0, 25.0), Move::Value);
        assert!((k.value() - 0.6).abs() < 1e-12, "Shift: 750 px for the whole travel");
        k.drag(0, 100.0, -1000.0);
        assert_eq!(k.value(), 1.0);
        assert!(k.release());
        assert!(!k.release());
        assert_eq!(k.drag(0, 0.0, 0.0), Move::None);
    }

    #[test]
    fn small_moves_keep_the_hold_and_touch_allows_more() {
        let mut k = plain(0.5);
        k.press(0, 0.0, 0.0, 1000.0);
        assert_eq!(k.drag(0, 3.0, 0.0), Move::Value);
        assert!(k.hold(), "held still");
        assert_eq!(k.drag(0, 30.0, 0.0), Move::None, "the menu ended the drag");
        let mut k = plain(0.5);
        k.press(FLAG_TOUCH, 0.0, 0.0, 1000.0);
        assert_eq!(k.drag(FLAG_TOUCH, 6.0, 0.0), Move::Value);
        assert_eq!(k.drag(FLAG_TOUCH, 9.0, 0.0), Move::ValueMoved);
        assert!(!k.hold());
    }

    #[test]
    fn double_presses_and_modifier_clicks_reset() {
        let mut k = plain(0.5);
        assert_eq!(k.press(FLAG_SECONDARY, 0.0, 0.0, 1000.0), Press::Ignore);
        assert_eq!(k.press(0, 0.0, 0.0, 1000.0), Press::Drag);
        k.release();
        assert_eq!(k.press(0, 0.0, 0.0, 1200.0), Press::Reset);
        assert_eq!(k.press(0, 0.0, 0.0, 1300.0), Press::Drag, "a reset forgets the tap");
        assert_eq!(k.press(FLAG_RESET, 0.0, 0.0, 5000.0), Press::Reset);
        assert_eq!(
            plain(0.5).press(0, 0.0, 0.0, 100.0),
            Press::Reset,
            "early presses count from 0 ms"
        );
    }

    #[test]
    fn the_page_side_reads_the_pointer_and_draws_a_given_value() {
        let mut p = Pointer::default();
        assert_eq!(p.press(FLAG_SECONDARY, 0.0, 0.0, 1000.0), Press::Ignore);
        assert_eq!(p.press(0, 0.0, 0.0, 1000.0), Press::Drag);
        assert_eq!(p.drag(0, 3.0, 0.0), Move::Value);
        assert_eq!(p.drag(0, 0.0, -14.0), Move::ValueMoved);
        assert!(!p.hold(), "moved");
        assert!(p.release());
        assert_eq!(p.press(0, 0.0, 0.0, 1100.0), Press::Reset);
        assert_eq!(p.drag(0, 0.0, -50.0), Move::None);
        assert_eq!(plain(0.25).view(), Dial::new(None).view(0.25));
        let m = param_meta::meta(403).unwrap();
        let d = Dial::new(Some(m));
        assert_eq!((d.min(), d.max()), (shortest(m.min), shortest(m.max)));
        assert_eq!(d.view(3.25), Knob::new(Some(m), 3.25, NAN).view());
        assert_eq!(key_dir("ArrowRight", 0), (Key::Step, 1.0));
        assert_eq!(key_dir("ArrowDown", FLAG_SHIFT), (Key::Step, -1.0));
        assert_eq!(key_dir("Enter", FLAG_TYPED), (Key::Type, 0.0));
        assert_eq!(key_dir("Enter", 0), (Key::None, 0.0));
    }

    #[test]
    fn wheels_map_the_pointer_to_their_span_and_back_to_a_thumb() {
        assert_eq!(wheel_value(false, 6.0, 0.0, 112.0), 1.0, "top of the mod wheel");
        assert_eq!(wheel_value(false, 106.0, 0.0, 112.0), 0.0, "bottom");
        assert_eq!(wheel_value(false, 56.0, 0.0, 112.0), 0.5);
        assert_eq!(wheel_value(false, -50.0, 0.0, 112.0), 1.0, "above the track");
        assert_eq!(wheel_value(true, 56.0, 0.0, 112.0), 0.0, "middle of the pitch wheel");
        assert_eq!(wheel_value(true, 106.0, 0.0, 112.0), -1.0);
        assert_eq!(wheel_value(true, 306.0, 200.0, 112.0), -1.0, "the track's own top");
        assert_eq!(
            wheel_value(false, 3.0, 0.0, 0.0),
            1.0,
            "a collapsed track still answers"
        );
        assert_eq!(wheel_value(true, f32::NAN, 0.0, 112.0), 0.0);
        assert_eq!(wheel_thumb(false, 1.0), 0.0);
        assert_eq!(wheel_thumb(false, 0.25), 0.75);
        assert_eq!(wheel_thumb(true, 0.0), 0.5);
        assert_eq!(wheel_thumb(true, -1.0), 1.0);
        assert_eq!(wheel_thumb(true, 9.0), 0.0);
        for y in [10.0, 40.0, 90.0] {
            let v = wheel_value(false, y, 0.0, 112.0);
            assert!((wheel_thumb(false, v) - (y - 6.0) / 100.0).abs() < 1e-6);
        }
    }

    #[test]
    fn begin_starts_a_drag_from_the_held_value_without_a_tap() {
        let mut k = plain(0.5);
        k.begin(10.0, 10.0);
        assert_eq!(k.drag(0, 10.0, -4.0), Move::ValueMoved);
        assert!((k.value() - 0.6).abs() < 1e-12);
        let mut k = plain(0.5);
        k.begin(0.0, 0.0);
        assert!(k.release());
        assert_eq!(k.press(0, 0.0, 0.0, 1000.0), Press::Drag, "begin leaves no tap behind");
    }

    #[test]
    fn wheel_and_keys_step_the_position() {
        let mut k = plain(0.5);
        k.wheel(0, -1.0);
        assert!((k.value() - 0.53).abs() < 1e-12);
        k.wheel(FLAG_SHIFT, 3.0);
        assert!((k.value() - 0.525).abs() < 1e-12);
        assert_eq!(k.key("ArrowUp", 0), Key::Step);
        assert!((k.value() - 0.575).abs() < 1e-12);
        assert_eq!(k.key("ArrowLeft", FLAG_SHIFT), Key::Step);
        assert!((k.value() - 0.565).abs() < 1e-12);
        assert_eq!(k.key("Enter", 0), Key::None);
        assert_eq!(k.key("Enter", FLAG_TYPED), Key::Type);
        assert_eq!(k.key("a", 0), Key::None);
        let mut k = plain(1.0);
        k.key("ArrowUp", 0);
        assert_eq!(k.value(), 1.0);
    }

    #[test]
    fn param_knobs_follow_the_taper_and_read_out() {
        let m = param_meta::meta(403).unwrap();
        let mut k = Knob::new(Some(m), 0.0, NAN);
        k.press(0, 0.0, 0.0, 1000.0);
        k.drag(0, 0.0, -70.0);
        assert_eq!(k.value(), param_meta::from_norm(m, 1.0) as f64);
        k.set(3.25);
        let mut text = String::new();
        ui_law::readout(m, 3.25, Readout::Knob, &mut text);
        assert_eq!(k.view().text, text);
        k.set(f64::NAN);
        assert_eq!(k.value(), 3.25);
        k.set(1e9);
        assert_eq!(k.value(), k.max());
    }

    #[test]
    fn the_dial_draws_value_and_bipolar_tracks() {
        let k = plain(0.0);
        let v = k.view();
        assert_eq!(v.bg, "M 13.03 46.97 A 24 24 0 1 1 46.97 46.97");
        assert_eq!(v.track, "");
        assert_eq!(v.pointer, ["25.76", "34.24", "18.33", "41.67"].map(String::from));
        assert_eq!(v.text, "");
        let v = plain(1.0).view();
        assert_eq!(v.track, v.bg);
        let m = param_meta::meta(403).unwrap();
        assert!(m.min < 0.0 && m.max > 0.0);
        let k = Knob::new(Some(m), 0.0, NAN);
        assert_eq!(k.view().track, "", "a bipolar knob at 0 draws no track");
    }

    #[test]
    fn modulation_rings_dot_and_classes() {
        let mut k = plain(0.5);
        assert!(!k.set_mod(None));
        assert!(k.set_mod(Some(modr(0.0, 0.25))));
        assert!(!k.set_mod(Some(modr(0.0, 0.25))), "NaN fields compare equal");
        let v = k.view();
        assert_eq!(v.other, "");
        assert_eq!(v.ring, "M 30.00 2.50 A 27.5 27.5 0 0 1 55.41 19.48");
        assert_eq!(v.dot, None);
        assert_eq!(v.dot_px, None);
        assert!(!v.off && !v.neg);
        let m = ModRange {
            sel: 0.0,
            cur: 0.0,
            active: 0.0,
            neg: 1.0,
            ..modr(-0.25, 0.0)
        };
        assert!(k.set_mod(Some(m)));
        let v = k.view();
        assert_eq!(v.ring, "");
        assert_eq!(v.other, "M 4.59 19.48 A 27.5 27.5 0 0 1 30.00 2.50");
        assert_eq!(v.dot, Some(["30.00".to_string(), "2.50".to_string()]));
        let d = v.dot_px.unwrap();
        assert!(
            (d[0] - 90.0).abs() < 1e-9 && (d[1] - 7.5).abs() < 1e-9 && d[2] == 7.5,
            "{d:?}"
        );
        assert!(v.off && v.neg);
        assert!(k.set_mod(None));
        assert_eq!(k.view().ring, "");
    }
}
