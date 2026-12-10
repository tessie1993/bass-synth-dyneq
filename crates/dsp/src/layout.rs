//! Resizable areas of the page (the keyboard, the piano roll, the envelope, LFO and wavetable graphs): per area and
//! device class, whether it has a drag handle, its size limits, the sizes it snaps to and its BIG size; what a drag on
//! the handle, a double tap, an arrow key or the BIG button gives, and what a size read back from storage is worth.
//! A size of 0 is the area's built-in size (the page's own layout, no override).

pub const CLASS_DESKTOP: u32 = 0;
pub const CLASS_PHONE: u32 = 1;
/// A phone on its side: short and wide.
pub const CLASS_SHORT: u32 = 2;
const CLASS_NAMES: [&str; 3] = ["desktop", "phone", "short"];

/// A size within this many px of a snap size lands on it.
pub const SNAP_PX: f64 = 10.0;
/// A press that moves less than this is a tap, not a drag.
pub const TAP_MOVE_PX: f64 = 6.0;
/// Two taps on the same handle within this time reset the area.
pub const DOUBLE_TAP_MS: f64 = 350.0;

/// `size_flags` bits.
pub const FLAG_COMPACT: u32 = 1;
pub const FLAG_BIG: u32 = 2;

/// Device class of a viewport in CSS px, as the page's phone layouts take it.
pub fn device_class(w: f64, h: f64) -> u32 {
    if !(w.is_finite() && h.is_finite()) {
        return CLASS_DESKTOP;
    }
    if w < 1100.0 && h <= 520.0 && w > h {
        CLASS_SHORT
    } else if w < 600.0 {
        CLASS_PHONE
    } else {
        CLASS_DESKTOP
    }
}

/// A size in px, or a share of the viewport height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Px {
    Abs(f64),
    Vh(f64),
}

impl Px {
    fn at(self, vh: f64) -> f64 {
        match self {
            Px::Abs(p) => p,
            Px::Vh(f) => (f * vh).round(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Spec {
    /// The area shows a drag handle in this class.
    pub handle: bool,
    /// The handle sits above the area: dragging up makes it taller.
    pub grow_up: bool,
    pub min: f64,
    /// The largest size: the smaller of a px size and a share of the viewport height.
    pub max_px: f64,
    pub max_vh: f64,
    pub snaps: &'static [Px],
    /// Sizes below this collapse to `min`, the compact form of the area (0: none).
    pub compact_below: f64,
    /// The size the BIG button gives (none: no BIG size).
    pub big: Option<Px>,
}

const KEYS_DESKTOP: Spec = Spec {
    handle: true,
    grow_up: true,
    min: 72.0,
    max_px: 240.0,
    max_vh: 0.3,
    snaps: &[Px::Abs(72.0), Px::Abs(92.0), Px::Abs(150.0), Px::Abs(200.0)],
    compact_below: 0.0,
    big: None,
};
const KEYS_PHONE: Spec = Spec {
    handle: true,
    grow_up: true,
    min: 48.0,
    max_px: 220.0,
    max_vh: 0.35,
    snaps: &[Px::Abs(48.0), Px::Abs(84.0), Px::Abs(120.0), Px::Abs(160.0)],
    compact_below: 66.0,
    big: None,
};
const KEYS_SHORT: Spec = Spec {
    max_vh: 0.4,
    snaps: &[Px::Abs(48.0), Px::Abs(84.0), Px::Abs(120.0)],
    ..KEYS_PHONE
};
const ROLL_DESKTOP: Spec = Spec {
    handle: false,
    grow_up: false,
    min: 160.0,
    max_px: 2000.0,
    max_vh: 0.85,
    snaps: &[Px::Vh(0.58)],
    compact_below: 0.0,
    big: Some(Px::Vh(0.58)),
};
const ROLL_PHONE: Spec = Spec {
    handle: true,
    min: 120.0,
    max_vh: 0.75,
    snaps: &[Px::Abs(160.0), Px::Abs(240.0), Px::Abs(320.0), Px::Vh(0.58)],
    ..ROLL_DESKTOP
};
const ROLL_SHORT: Spec = ROLL_DESKTOP;
const ENV_PHONE: Spec = Spec {
    handle: true,
    grow_up: false,
    min: 72.0,
    max_px: 360.0,
    max_vh: 0.5,
    snaps: &[Px::Abs(96.0), Px::Abs(160.0), Px::Abs(240.0)],
    compact_below: 0.0,
    big: None,
};
const ENV_SHORT: Spec = Spec {
    min: 64.0,
    max_vh: 0.6,
    snaps: &[Px::Abs(96.0), Px::Abs(160.0)],
    ..ENV_PHONE
};
const LFO_PHONE: Spec = Spec {
    min: 96.0,
    max_px: 400.0,
    max_vh: 0.55,
    snaps: &[Px::Abs(150.0), Px::Abs(232.0), Px::Abs(320.0)],
    ..ENV_PHONE
};
const LFO_SHORT: Spec = Spec {
    max_vh: 0.6,
    snaps: &[Px::Abs(96.0), Px::Abs(150.0), Px::Abs(232.0)],
    ..LFO_PHONE
};
const WT_PHONE: Spec = Spec {
    max_px: 320.0,
    max_vh: 0.45,
    snaps: &[Px::Abs(98.0), Px::Abs(160.0), Px::Abs(240.0)],
    ..ENV_PHONE
};
const WT_SHORT: Spec = Spec {
    max_vh: 0.6,
    ..WT_PHONE
};

/// The resizable areas, by the name the page gives them.
pub const AREAS: [&str; 5] = ["keys", "roll", "env", "lfo", "wt"];

/// An area's spec in a class; none when the area has no handle and no BIG size there (the desktop graphs fit
/// the page by themselves).
pub fn spec(area: &str, class: u32) -> Option<Spec> {
    let c = class.min(CLASS_SHORT) as usize;
    let row: [Option<Spec>; 3] = match area {
        "keys" => [Some(KEYS_DESKTOP), Some(KEYS_PHONE), Some(KEYS_SHORT)],
        "roll" => [Some(ROLL_DESKTOP), Some(ROLL_PHONE), Some(ROLL_SHORT)],
        "env" => [None, Some(ENV_PHONE), Some(ENV_SHORT)],
        "lfo" => [None, Some(LFO_PHONE), Some(LFO_SHORT)],
        "wt" => [None, Some(WT_PHONE), Some(WT_SHORT)],
        _ => return None,
    };
    row[c]
}

/// Storage key of an area's size in a class.
pub fn store_key(area: &str, class: u32) -> String {
    format!("{area}.{}", CLASS_NAMES[class.min(CLASS_SHORT) as usize])
}

/// An area's limits for a viewport height.
#[derive(Clone, Debug, PartialEq)]
pub struct Limits {
    pub handle: bool,
    pub grow_up: bool,
    pub min: f64,
    pub max: f64,
    /// Snap sizes inside [min, max], ascending.
    pub snaps: Vec<f64>,
    pub compact_below: f64,
    /// BIG size (0: none).
    pub big: f64,
}

pub fn limits(area: &str, class: u32, vh: f64) -> Option<Limits> {
    let s = spec(area, class)?;
    let vh = if vh.is_finite() && vh > 0.0 { vh } else { 800.0 };
    let max = s.max_px.min(s.max_vh * vh).max(s.min);
    let fit = |p: Px| p.at(vh).clamp(s.min, max);
    let mut snaps: Vec<f64> = s.snaps.iter().map(|&p| fit(p)).collect();
    snaps.sort_by(f64::total_cmp);
    snaps.dedup();
    Some(Limits {
        handle: s.handle,
        grow_up: s.grow_up,
        min: s.min,
        max,
        snaps,
        compact_below: s.compact_below,
        big: s.big.map_or(0.0, fit),
    })
}

impl Limits {
    /// Where a size the user asks for lands: inside the limits, on a snap size when near one, on `min` below
    /// the compact size; whole px.
    pub fn settle(&self, size: f64) -> f64 {
        if !size.is_finite() {
            return self.min;
        }
        let s = size.clamp(self.min, self.max);
        if self.compact_below > 0.0 && s < self.compact_below {
            return self.min;
        }
        let near = self
            .snaps
            .iter()
            .copied()
            .filter(|p| (p - s).abs() <= SNAP_PX)
            .min_by(|a, b| (a - s).abs().total_cmp(&(b - s).abs()));
        near.unwrap_or(s).round()
    }

    /// A size read back from storage: 0 (the built-in size) when it is not a size, else inside the limits of
    /// this viewport.
    pub fn stored(&self, v: f64) -> f64 {
        if !v.is_finite() || v <= 0.0 {
            return 0.0;
        }
        v.clamp(self.min, self.max).round()
    }

    /// The next snap size from `size` as the handle moves down (`dir` 1) or up (-1); an arrow key on the handle.
    pub fn step(&self, size: f64, dir: i32) -> f64 {
        let grow = (dir > 0) != self.grow_up;
        let s = if size.is_finite() { size } else { self.min };
        let next = if grow {
            self.snaps.iter().copied().find(|&p| p > s + 1.0).unwrap_or(self.max)
        } else {
            self.snaps
                .iter()
                .rev()
                .copied()
                .find(|&p| p < s - 1.0)
                .unwrap_or(self.min)
        };
        self.settle(next)
    }

    /// The BIG button: the BIG size, or back to the built-in size (0) when the area is already that big.
    pub fn toggle_big(&self, size: f64) -> f64 {
        if self.big <= 0.0 {
            return 0.0;
        }
        if self.is_big(size) {
            0.0
        } else {
            self.big
        }
    }

    pub fn is_big(&self, size: f64) -> bool {
        self.big > 0.0 && size >= self.big - 1.0
    }

    /// FLAG_* of a size: compact (the area's compact form) or big.
    pub fn flags(&self, size: f64) -> u32 {
        let mut f = 0;
        if self.compact_below > 0.0 && size > 0.0 && size < self.compact_below {
            f |= FLAG_COMPACT;
        }
        if self.is_big(size) {
            f |= FLAG_BIG;
        }
        f
    }
}

/// What releasing a handle does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Release {
    /// Nothing: a single tap, or no drag.
    Keep,
    /// Show and keep this size.
    Set(f64),
    /// A double tap: back to the built-in size.
    Reset,
}

struct Drag {
    area: String,
    lim: Limits,
    start: f64,
    y0: f64,
    /// Screen px per CSS px of the area (page zoom).
    scale: f64,
    moved: bool,
}

/// Drags on the handles: one at a time, and the last tap for double taps.
#[derive(Default)]
pub struct Handles {
    drag: Option<Drag>,
    last_tap: Option<(String, f64)>,
}

impl Handles {
    /// A press on an area's handle; `size` is the area's height in CSS px, `shown` its height on screen. False
    /// when the area has no handle.
    pub fn down(&mut self, area: &str, lim: Option<Limits>, size: f64, shown: f64, y: f64) -> bool {
        let Some(lim) = lim.filter(|l| l.handle) else {
            self.drag = None;
            return false;
        };
        let start = if size.is_finite() && size > 0.0 { size } else { lim.min };
        let scale = if shown.is_finite() && shown > 0.0 {
            shown / start
        } else {
            1.0
        };
        self.drag = Some(Drag {
            area: area.to_owned(),
            lim,
            start,
            y0: if y.is_finite() { y } else { 0.0 },
            scale: if scale.is_finite() && scale > 0.0 { scale } else { 1.0 },
            moved: false,
        });
        true
    }

    fn raw(d: &Drag, y: f64) -> f64 {
        let dy = (y - d.y0) / d.scale;
        if d.lim.grow_up {
            d.start - dy
        } else {
            d.start + dy
        }
    }

    /// The pointer at `y`: the size to show (the start size until the press has moved enough to be a drag); 0
    /// with no drag.
    pub fn moved_to(&mut self, y: f64) -> f64 {
        let Some(d) = self.drag.as_mut() else { return 0.0 };
        if !y.is_finite() {
            return d.start;
        }
        if !d.moved && (y - d.y0).abs() < TAP_MOVE_PX {
            return d.start;
        }
        d.moved = true;
        d.lim.settle(Self::raw(d, y))
    }

    /// The pointer let go at `y`, time `t_ms`.
    pub fn up(&mut self, y: f64, t_ms: f64) -> Release {
        let Some(d) = self.drag.take() else {
            return Release::Keep;
        };
        let moved = d.moved || (y.is_finite() && (y - d.y0).abs() >= TAP_MOVE_PX);
        if moved {
            self.last_tap = None;
            let y = if y.is_finite() { y } else { d.y0 };
            return Release::Set(d.lim.settle(Self::raw(&d, y)));
        }
        let double =
            matches!(&self.last_tap, Some((a, t)) if *a == d.area && t_ms - t >= 0.0 && t_ms - t <= DOUBLE_TAP_MS);
        if double {
            self.last_tap = None;
            Release::Reset
        } else {
            self.last_tap = Some((d.area, t_ms));
            Release::Keep
        }
    }

    /// The drag was cancelled: the size it started from (none with no drag).
    pub fn cancel(&mut self) -> Option<f64> {
        self.drag.take().map(|d| d.start)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lim(area: &str, class: u32) -> Limits {
        limits(area, class, 900.0).unwrap()
    }

    #[test]
    fn classes_follow_the_phone_layouts() {
        assert_eq!(device_class(1440.0, 900.0), CLASS_DESKTOP);
        assert_eq!(device_class(412.0, 915.0), CLASS_PHONE);
        assert_eq!(device_class(915.0, 412.0), CLASS_SHORT);
        assert_eq!(device_class(568.0, 320.0), CLASS_SHORT);
        assert_eq!(device_class(1280.0, 500.0), CLASS_DESKTOP);
        assert_eq!(device_class(768.0, 1024.0), CLASS_DESKTOP);
        assert_eq!(device_class(f64::NAN, 900.0), CLASS_DESKTOP);
    }

    #[test]
    fn every_area_has_sane_limits_in_every_class() {
        for area in AREAS {
            for class in [CLASS_DESKTOP, CLASS_PHONE, CLASS_SHORT] {
                for vh in [320.0, 640.0, 915.0, 1440.0] {
                    let Some(l) = limits(area, class, vh) else { continue };
                    assert!(l.min > 0.0 && l.max >= l.min, "{area} {class} {vh}");
                    assert!(l.snaps.windows(2).all(|w| w[0] < w[1]));
                    assert!(l.snaps.iter().all(|&s| s >= l.min && s <= l.max));
                    assert!(l.big == 0.0 || (l.big >= l.min && l.big <= l.max));
                    if l.handle {
                        assert!(!l.snaps.is_empty(), "{area} {class}: a handle snaps to a few sizes");
                    }
                    assert!(l.min >= 48.0, "{area}: no smaller than a touch target row");
                }
            }
        }
        assert!(spec("nope", CLASS_PHONE).is_none());
    }

    #[test]
    fn which_areas_get_handles() {
        let handle = |a: &str, c: u32| spec(a, c).is_some_and(|s| s.handle);
        assert!(handle("keys", CLASS_DESKTOP) && handle("keys", CLASS_PHONE) && handle("keys", CLASS_SHORT));
        assert!(handle("roll", CLASS_PHONE));
        assert!(!handle("roll", CLASS_DESKTOP) && !handle("roll", CLASS_SHORT));
        for a in ["env", "lfo", "wt"] {
            assert!(spec(a, CLASS_DESKTOP).is_none());
            assert!(handle(a, CLASS_PHONE) && handle(a, CLASS_SHORT));
        }
        assert!(spec("keys", CLASS_PHONE).unwrap().grow_up);
        assert!(!spec("roll", CLASS_PHONE).unwrap().grow_up);
    }

    #[test]
    fn limits_follow_the_viewport() {
        let small = limits("keys", CLASS_SHORT, 360.0).unwrap();
        assert_eq!(small.max, 144.0);
        assert_eq!(small.snaps, vec![48.0, 84.0, 120.0]);
        let tall = limits("keys", CLASS_PHONE, 915.0).unwrap();
        assert_eq!(tall.max, 220.0);
        let tiny = limits("keys", CLASS_PHONE, 100.0).unwrap();
        assert_eq!(tiny.max, tiny.min);
        assert_eq!(tiny.snaps, vec![48.0]);
        let roll = lim("roll", CLASS_PHONE);
        assert_eq!(roll.big, 522.0);
        assert!(roll.snaps.contains(&522.0));
        assert_eq!(
            limits("roll", CLASS_PHONE, f64::NAN).unwrap(),
            limits("roll", CLASS_PHONE, 800.0).unwrap()
        );
    }

    #[test]
    fn settle_clamps_snaps_and_collapses() {
        let l = lim("keys", CLASS_PHONE);
        assert_eq!(l.settle(10.0), 48.0);
        assert_eq!(l.settle(5000.0), l.max);
        assert_eq!(l.settle(91.0), 84.0);
        assert_eq!(l.settle(77.0), 84.0);
        assert_eq!(l.settle(100.4), 100.0);
        assert_eq!(l.settle(60.0), 48.0);
        assert_eq!(l.settle(f64::NAN), 48.0);
        let d = lim("keys", CLASS_DESKTOP);
        assert_eq!(
            d.settle(60.0),
            72.0,
            "room for the voicing and key option groups beside the keys"
        );
        assert_eq!(d.settle(110.0), 110.0);
    }

    #[test]
    fn stored_sizes_are_checked() {
        let l = lim("lfo", CLASS_PHONE);
        assert_eq!(l.stored(f64::NAN), 0.0);
        assert_eq!(l.stored(-3.0), 0.0);
        assert_eq!(l.stored(0.0), 0.0);
        assert_eq!(l.stored(1.0), 96.0);
        assert_eq!(l.stored(9999.0), l.max);
        assert_eq!(l.stored(180.6), 181.0);
        assert_eq!(store_key("lfo", CLASS_PHONE), "lfo.phone");
        assert_eq!(store_key("keys", 9), "keys.short");
    }

    #[test]
    fn arrow_keys_step_through_the_snaps() {
        let roll = lim("roll", CLASS_PHONE);
        assert_eq!(roll.step(200.0, 1), 240.0);
        assert_eq!(roll.step(240.0, 1), 320.0);
        assert_eq!(roll.step(522.0, 1), roll.max);
        assert_eq!(roll.step(240.0, -1), 160.0);
        assert_eq!(roll.step(160.0, -1), 120.0);
        let keys = lim("keys", CLASS_PHONE);
        assert_eq!(keys.step(84.0, -1), 120.0, "the keyboard handle is above it: up grows");
        assert_eq!(keys.step(84.0, 1), 48.0);
    }

    #[test]
    fn big_is_a_snap_of_the_roll() {
        let roll = lim("roll", CLASS_PHONE);
        assert_eq!(roll.toggle_big(0.0), 522.0);
        assert_eq!(roll.toggle_big(240.0), 522.0);
        assert_eq!(roll.toggle_big(522.0), 0.0);
        assert_eq!(roll.flags(522.0), FLAG_BIG);
        assert_eq!(roll.flags(0.0), 0);
        assert_eq!(roll.settle(515.0), 522.0);
        let desk = lim("roll", CLASS_DESKTOP);
        assert_eq!(desk.toggle_big(0.0), 522.0);
        assert_eq!(lim("keys", CLASS_PHONE).toggle_big(84.0), 0.0);
        assert_eq!(lim("keys", CLASS_PHONE).flags(48.0), FLAG_COMPACT);
        assert_eq!(lim("keys", CLASS_PHONE).flags(84.0), 0);
        assert_eq!(lim("keys", CLASS_DESKTOP).flags(72.0), 0);
    }

    #[test]
    fn a_drag_sizes_the_area() {
        let mut h = Handles::default();
        assert!(h.down("roll", limits("roll", CLASS_PHONE, 900.0), 200.0, 200.0, 500.0));
        assert_eq!(h.moved_to(503.0), 200.0, "under the tap distance nothing moves");
        assert_eq!(h.moved_to(570.0), 270.0);
        assert_eq!(h.moved_to(535.0), 240.0, "snaps");
        assert_eq!(h.up(620.0, 100.0), Release::Set(320.0));
        assert_eq!(h.moved_to(700.0), 0.0, "no drag after release");

        assert!(h.down("keys", limits("keys", CLASS_PHONE, 900.0), 84.0, 84.0, 700.0));
        assert_eq!(h.moved_to(640.0), 144.0, "the keyboard grows upward");
        assert_eq!(h.moved_to(760.0), 48.0, "collapses to compact");
        assert_eq!(h.up(760.0, 0.0), Release::Set(48.0));
    }

    #[test]
    fn page_zoom_scales_the_drag() {
        let mut h = Handles::default();
        h.down("env", limits("env", CLASS_PHONE, 900.0), 100.0, 200.0, 0.0);
        assert_eq!(h.moved_to(80.0), 140.0);
    }

    #[test]
    fn double_tap_resets_and_single_tap_keeps() {
        let mut h = Handles::default();
        let l = || limits("wt", CLASS_PHONE, 900.0);
        h.down("wt", l(), 98.0, 98.0, 10.0);
        assert_eq!(h.up(12.0, 1000.0), Release::Keep);
        h.down("wt", l(), 98.0, 98.0, 10.0);
        assert_eq!(h.up(10.0, 1200.0), Release::Reset);
        h.down("wt", l(), 98.0, 98.0, 10.0);
        assert_eq!(h.up(10.0, 2000.0), Release::Keep, "a third tap starts a new pair");
        h.down("wt", l(), 98.0, 98.0, 10.0);
        assert_eq!(h.up(10.0, 2500.0), Release::Keep, "too slow");
        h.down("env", limits("env", CLASS_PHONE, 900.0), 98.0, 98.0, 10.0);
        assert_eq!(h.up(10.0, 2600.0), Release::Keep, "another handle");
        h.down("wt", l(), 98.0, 98.0, 10.0);
        assert_eq!(h.up(60.0, 2650.0), Release::Set(148.0));
        h.down("wt", l(), 98.0, 98.0, 10.0);
        assert_eq!(h.up(10.0, 2700.0), Release::Keep, "a drag ends a tap pair");
    }

    #[test]
    fn no_handle_no_drag() {
        let mut h = Handles::default();
        assert!(!h.down("roll", limits("roll", CLASS_DESKTOP, 900.0), 600.0, 600.0, 0.0));
        assert!(!h.down("env", limits("env", CLASS_DESKTOP, 900.0), 96.0, 96.0, 0.0));
        assert_eq!(h.up(50.0, 0.0), Release::Keep);
        assert_eq!(h.cancel(), None);
        h.down("lfo", limits("lfo", CLASS_PHONE, 900.0), 232.0, 232.0, 0.0);
        h.moved_to(80.0);
        assert_eq!(h.cancel(), Some(232.0));
        assert!(h.down("keys", limits("keys", CLASS_PHONE, 900.0), f64::NAN, f64::NAN, f64::NAN));
        assert_eq!(h.moved_to(f64::NAN), 48.0);
    }
}
