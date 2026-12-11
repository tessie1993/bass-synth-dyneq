//! What the page shows while assigning modulation, and the depth drag: depth readouts, ring extents, tooltip and
//! tray placement, the pointer slops and edge scrolling of a drag, and the depth a handle drag or key step gives.

use crate::matrix::slot_field_id;
use crate::modulation::{ModSource, SourceKind};
use crate::{telemetry as t, BassSynthEngine};

/// Pixels of vertical drag for the full depth range, and how much finer Shift makes it.
pub const DEPTH_PX: f32 = 150.0;
pub const DEPTH_FINE: f32 = 10.0;
const DEPTH_DEAD_PX: f32 = 3.0;
/// Depth gestures and flags.
pub const DEPTH_DOWN: u32 = 0;
pub const DEPTH_MOVE: u32 = 1;
pub const DEPTH_UP: u32 = 2;
pub const DEPTH_FLAG_FINE: u32 = 1;

/// Pointer slops: a mouse picks a source or control up past `PICK`, a finger past `SLOP` gives up (it scrolls),
/// a tap stays within `TAP`, a lifted control is home within `HOME`.
pub const SLOP_PICK: u32 = 0;
pub const SLOP_FINGER: u32 = 1;
pub const SLOP_TAP: u32 = 2;
pub const SLOP_HOME: u32 = 3;
pub const SLOPS: [&str; 4] = ["PICK", "FINGER", "TAP", "HOME"];
const SLOP_PX: [f32; 4] = [6.0, 10.0, 12.0, 24.0];

/// Sheet swipe: still deciding, closing it follows the finger, or the finger scrolls instead.
pub const SHEET_WAIT: u32 = 0;
pub const SHEET_DRAG: u32 = 1;
pub const SHEET_SCROLL: u32 = 2;

const EDGE_ZONE: f32 = 56.0;
const EDGE_STEP: f32 = 16.0;
const TIP_MARGIN: f32 = 6.0;

fn js_round(v: f32) -> i32 {
    (v + 0.5).floor() as i32
}

/// Depth as a control's handle and the menus show it: "+50 %", "-3 %", "0 %".
pub fn pct_text(depth: f32) -> String {
    let n = handle_value(depth);
    format!("{}{n} %", if depth > 0.0 && n != 0 { "+" } else { "" })
}

/// The depth handle's value: whole percent.
pub fn handle_value(depth: f32) -> i32 {
    if depth.is_finite() {
        js_round(depth * 100.0)
    } else {
        0
    }
}

/// A macro's value in the tray: "50 %".
pub fn macro_text(v: f32) -> String {
    format!("{} %", handle_value(v))
}

/// What a modulated control's selected-source row says (`mod_knob_state` record).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KnobRow {
    pub own: bool,
    pub bypassed: bool,
    pub negative: bool,
    pub others_live: bool,
    pub lo: f32,
    pub hi: f32,
    pub other_lo: f32,
    pub other_hi: f32,
}

/// The ring a control draws: its extents, the live value, whether the selected source drives it, and the band
/// the other sources reach.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ring {
    pub lo: f32,
    pub hi: f32,
    pub cur: f32,
    pub active: bool,
    pub neg: bool,
    pub sel: bool,
    pub olo: f32,
    pub ohi: f32,
}
pub const RING_FLOATS: usize = 8;

impl Ring {
    pub fn floats(&self) -> [f32; RING_FLOATS] {
        let b = |v: bool| v as u8 as f32;
        [
            self.lo,
            self.hi,
            self.cur,
            b(self.active),
            b(self.neg),
            b(self.sel),
            self.olo,
            self.ohi,
        ]
    }
}

/// The ring from the selected source's row and the live ring of the last report (lo, hi, cur).
pub fn ring(row: Option<KnobRow>, live: Option<[f32; 3]>) -> Ring {
    let cur = live.map_or(f32::NAN, |l| l[2]);
    match row {
        None => {
            let [lo, hi, _] = live.unwrap_or([0.0; 3]);
            Ring {
                lo,
                hi,
                cur,
                ..Ring::default()
            }
        }
        Some(r) if !r.own => Ring {
            lo: r.other_lo,
            hi: r.other_hi,
            cur,
            ..Ring::default()
        },
        Some(r) => Ring {
            lo: r.lo,
            hi: r.hi,
            cur,
            active: !r.bypassed,
            neg: r.negative,
            sel: true,
            olo: if r.others_live { r.other_lo } else { 0.0 },
            ohi: if r.others_live { r.other_hi } else { 0.0 },
        },
    }
}

/// Whether a pointer went further than slop `kind` (`SLOP_*`) from where it started.
pub fn past_slop(kind: u32, x0: f32, y0: f32, x: f32, y: f32) -> bool {
    let r = SLOP_PX.get(kind as usize).copied().unwrap_or(SLOP_PX[0]);
    (x - x0).hypot(y - y0) > r
}

/// Distance a sheet follows the finger along its closing direction (down, or right for a side sheet).
pub fn sheet_offset(side: bool, x0: f32, y0: f32, x: f32, y: f32) -> f32 {
    (if side { x - x0 } else { y - y0 }).max(0.0)
}

/// A swipe on a sheet head before it moves: `SHEET_*`.
pub fn sheet_drag(side: bool, x0: f32, y0: f32, x: f32, y: f32) -> u32 {
    let (along, across) = if side { (x - x0, y - y0) } else { (y - y0, x - x0) };
    if across.abs() > 12.0 && across.abs() > along.abs() {
        SHEET_SCROLL
    } else if along > 12.0 {
        SHEET_DRAG
    } else {
        SHEET_WAIT
    }
}

/// A sheet let go `offset` px along its closing direction closes when that is past 80 px or a third of it.
pub fn sheet_closes(offset: f32, size: f32) -> bool {
    offset > (size / 3.0).min(80.0)
}

/// Scroll step while a held source or control is near the top or bottom of the visible band (`top`..`bottom`);
/// `below` is how far under the band the bottom zone reaches.
pub fn edge_scroll(y: f32, top: f32, bottom: f32, below: f32) -> f32 {
    let v = if y >= top && y < top + EDGE_ZONE {
        -((top + EDGE_ZONE - y) / 4.0).ceil()
    } else if y > bottom - EDGE_ZONE && y < bottom + below {
        ((y - bottom + EDGE_ZONE) / 4.0).ceil()
    } else {
        0.0
    };
    v.clamp(-EDGE_STEP, EDGE_STEP)
}

/// The middle of the visible band, where the scroller under a held item is looked for.
pub fn band_mid(top: f32, bottom: f32) -> f32 {
    0.5 * (top + bottom)
}

/// The band's top after a pinned nav bar at `rt`..`rb`: it counts when it sits in the top quarter.
pub fn band_top(top: f32, bottom: f32, rt: f32, rb: f32) -> f32 {
    if rb > top && rt < bottom / 4.0 && rb < bottom / 2.0 {
        rb
    } else {
        top
    }
}

/// The band's bottom after a docked bar starting at `rt`: it counts when it sits in the lower half.
pub fn band_bottom(bottom: f32, rt: f32) -> f32 {
    if rt > bottom / 2.0 && rt < bottom {
        rt
    } else {
        bottom
    }
}

/// Left edge of a tooltip `tip_w` wide centred on an anchor at `left` (`width` wide), kept inside the view.
pub fn tip_left(left: f32, width: f32, tip_w: f32, view_w: f32) -> f32 {
    (left + width / 2.0 - tip_w / 2.0)
        .min(view_w - tip_w - TIP_MARGIN)
        .max(TIP_MARGIN)
}

/// Top of a tooltip `tip_h` tall under an anchor (`top`..`bottom`), above it when it would leave the view.
pub fn tip_top_below(top: f32, bottom: f32, tip_h: f32, view_h: f32) -> f32 {
    let below = bottom + 8.0;
    if below + tip_h > view_h - TIP_MARGIN {
        top - 8.0 - tip_h
    } else {
        below
    }
}

/// Top of the depth readout above its handle, under it when there is no room above.
pub fn tip_top_above(top: f32, bottom: f32, tip_h: f32) -> f32 {
    let above = top - 10.0 - tip_h;
    if above < TIP_MARGIN {
        bottom + 10.0
    } else {
        above
    }
}

/// Distance of the source tray from the view's bottom: on the band's bottom edge.
pub fn dock_bottom(view_h: f32, band_bottom: f32) -> f32 {
    (view_h - band_bottom).max(0.0)
}

/// Distance of the link notice from the view's bottom: above the band's bottom and the tray.
pub fn notice_bottom(view_h: f32, band_bottom: f32, tray_top: f32) -> f32 {
    dock_bottom(view_h, band_bottom.min(tray_top)) + 12.0
}

/// Top of the assign bar under the band's top.
pub fn bar_top(band_top: f32) -> f32 {
    band_top + 6.0
}

/// Whether (x, y) is on the badge at the top right corner of a source whose box ends at `right`, starts at `top`.
pub fn on_badge(coarse: bool, x: f32, y: f32, right: f32, top: f32) -> bool {
    if coarse {
        x >= right - 30.0 && x <= right + 14.0 && y >= top - 18.0 && y <= top + 26.0
    } else {
        x >= right - 20.0 && x <= right + 22.0 && y >= top - 12.0 && y <= top + 14.0
    }
}

/// Telemetry slot of a source's activity in the tray: envelopes and LFOs; -1 for any other source.
pub fn source_tele(src: u32) -> i32 {
    match ModSource::from_u8(src.min(255) as u8).kind() {
        SourceKind::Env(i) if i < 3 => (t::ENV + i) as i32,
        SourceKind::Env(_) => t::ENV_4 as i32,
        SourceKind::Lfo(i) if i < 4 => (t::LFO_X + i) as i32,
        SourceKind::Lfo(i) => (t::LFO_X_EXT + i - 4) as i32,
        _ => -1,
    }
}

/// A tray chip's activity bar for value `v` (0..1 of its size, to 3 places), or -1 when it is within 0.02 of
/// `prev` and need not be drawn again.
pub fn activity(v: f32, prev: f32) -> f32 {
    let a = if v.is_finite() { v.abs().min(1.0) } else { 0.0 };
    if (a - prev).abs() < 0.02 {
        -1.0
    } else {
        (a * 1000.0).round() / 1000.0
    }
}

/// A depth handle drag: where it started and the depth it has given.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DepthDrag {
    pub on: bool,
    src: u8,
    dest: u32,
    y: f32,
    depth: f32,
    moved: bool,
    err: i32,
}

impl DepthDrag {
    pub fn press(y: f32, depth: f32) -> Self {
        Self {
            on: true,
            y,
            depth: depth.clamp(-1.0, 1.0),
            ..Self::default()
        }
    }

    /// The depth a move to `y` gives (up is more), or None while inside the dead zone or unchanged.
    pub fn drag(&mut self, y: f32, fine: bool) -> Option<f32> {
        let dy = self.y - y;
        if !self.moved && dy.abs() < DEPTH_DEAD_PX {
            return None;
        }
        self.moved = true;
        self.y = y;
        let px = DEPTH_PX * if fine { DEPTH_FINE } else { 1.0 };
        let next = (self.depth + dy / px).clamp(-1.0, 1.0);
        if next == self.depth {
            return None;
        }
        self.depth = next;
        Some(next)
    }
}

/// A key step of the depth: 1 % (0.1 % fine) toward the sign of `dir`, inside -1..1.
pub fn step_depth(depth: f32, dir: f32, fine: bool) -> f32 {
    (depth + dir.signum() * if fine { 0.001 } else { 0.01 }).clamp(-1.0, 1.0)
}

impl BassSynthEngine {
    fn mod_depth_now(&self, src: ModSource, dest: u32) -> (Option<usize>, f32) {
        let slot = self.mod_find(src, dest);
        (slot, slot.map_or(0.0, |s| self.params.mod_slots[s].amount))
    }

    /// Sets the depth of the row from `src` into `dest` at page time `event_ms`; a missing row is made.
    fn mod_depth_put(&mut self, src: ModSource, dest: u32, depth: f32, event_ms: f64) -> i32 {
        match self.mod_depth_now(src, dest).0 {
            Some(s) if !self.mod_locked => {
                let id = slot_field_id(s as u32, 2);
                self.input_at(event_ms, crate::params::Input::Param { id, value: depth });
                s as i32
            }
            _ => match self.mod_set_depth(src, dest, depth) {
                Ok(s) => s.map_or(-2, |s| s as i32),
                Err(e) => e.code(),
            },
        }
    }

    /// A depth handle drag (`DEPTH_*`) of the row from `src` into `dest`, pointer at `y` px, at page time
    /// `event_ms`. A move returns the row's slot or a refusal code (0 when it gave no new depth); the release
    /// returns the drag's first refusal, or 0.
    pub fn mod_depth_input(&mut self, src: u32, dest: u32, gesture: u32, flags: u32, y: f32, event_ms: f64) -> i32 {
        let s = ModSource::from_u8(src.min(255) as u8);
        match gesture {
            DEPTH_DOWN => {
                let (_, depth) = self.mod_depth_now(s, dest);
                self.mod_depth = DepthDrag {
                    src: s as u8,
                    dest,
                    ..DepthDrag::press(y, depth)
                };
                0
            }
            DEPTH_MOVE if self.mod_depth.on && self.mod_depth.dest == dest && self.mod_depth.src == s as u8 => {
                let mut d = self.mod_depth;
                let r = match d.drag(y, flags & DEPTH_FLAG_FINE != 0) {
                    Some(v) => self.mod_depth_put(s, dest, v, event_ms),
                    None => 0,
                };
                if r < 0 && d.err == 0 {
                    d.err = r;
                }
                self.mod_depth = d;
                r
            }
            DEPTH_UP => {
                let err = self.mod_depth.err;
                self.mod_depth = DepthDrag::default();
                err
            }
            _ => 0,
        }
    }

    /// A key step on a depth handle (`step_depth`) at page time `event_ms`: the row's slot or a refusal code.
    pub fn mod_depth_step(&mut self, src: u32, dest: u32, dir: f32, fine: bool, event_ms: f64) -> i32 {
        let s = ModSource::from_u8(src.min(255) as u8);
        let (_, depth) = self.mod_depth_now(s, dest);
        self.mod_depth_put(s, dest, step_depth(depth, dir, fine), event_ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn depth_reads_in_whole_percent_with_a_sign() {
        assert_eq!(pct_text(0.5), "+50 %");
        assert_eq!(pct_text(-0.034), "-3 %");
        assert_eq!(pct_text(0.004), "0 %");
        assert_eq!(pct_text(-0.004), "0 %");
        assert_eq!(handle_value(0.125), 13);
        assert_eq!(handle_value(f32::NAN), 0);
        assert_eq!(macro_text(0.25), "25 %");
    }

    #[test]
    fn the_ring_shows_the_selected_row_else_the_other_sources_else_the_live_ring() {
        let row = KnobRow {
            own: true,
            negative: true,
            others_live: true,
            lo: 0.2,
            hi: 0.6,
            other_lo: 0.1,
            other_hi: 0.9,
            ..KnobRow::default()
        };
        let r = ring(Some(row), Some([0.0, 1.0, 0.4]));
        assert_eq!(r.floats(), [0.2, 0.6, 0.4, 1.0, 1.0, 1.0, 0.1, 0.9]);
        let quiet = ring(
            Some(KnobRow {
                others_live: false,
                bypassed: true,
                ..row
            }),
            None,
        );
        assert!(!quiet.active && quiet.cur.is_nan() && quiet.olo == 0.0);
        let other = ring(Some(KnobRow { own: false, ..row }), None);
        assert_eq!((other.lo, other.hi, other.sel), (0.1, 0.9, false));
        let live = ring(None, Some([0.3, 0.7, 0.5]));
        assert_eq!((live.lo, live.hi, live.cur, live.sel), (0.3, 0.7, 0.5, false));
    }

    #[test]
    fn pointers_pass_their_slop_and_sheets_close_past_a_third() {
        assert!(!past_slop(SLOP_PICK, 0.0, 0.0, 3.0, 4.0));
        assert!(past_slop(SLOP_PICK, 0.0, 0.0, 6.0, 1.0));
        assert!(!past_slop(SLOP_FINGER, 0.0, 0.0, 6.0, 8.0));
        assert!(!past_slop(SLOP_TAP, 0.0, 0.0, 0.0, 12.0));
        assert!(past_slop(SLOP_HOME, 0.0, 0.0, 0.0, 25.0));
        assert_eq!(sheet_drag(false, 0.0, 0.0, 2.0, 13.0), SHEET_DRAG);
        assert_eq!(sheet_drag(false, 0.0, 0.0, 20.0, 13.0), SHEET_SCROLL);
        assert_eq!(sheet_drag(true, 0.0, 0.0, 5.0, 2.0), SHEET_WAIT);
        assert_eq!(sheet_offset(false, 0.0, 10.0, 0.0, 4.0), 0.0);
        assert_eq!(sheet_offset(true, 10.0, 0.0, 50.0, 0.0), 40.0);
        assert!(sheet_closes(81.0, 600.0) && !sheet_closes(79.0, 600.0));
        assert!(sheet_closes(41.0, 120.0) && !sheet_closes(39.0, 120.0));
    }

    #[test]
    fn a_held_item_scrolls_near_the_band_edges_at_most_sixteen_px() {
        assert_eq!(edge_scroll(100.0, 100.0, 800.0, 40.0), -14.0);
        assert_eq!(edge_scroll(150.0, 100.0, 800.0, 40.0), -2.0);
        assert_eq!(edge_scroll(400.0, 100.0, 800.0, 40.0), 0.0);
        assert_eq!(edge_scroll(830.0, 100.0, 800.0, 40.0), 16.0);
        assert_eq!(edge_scroll(830.0, 100.0, 800.0, 0.0), 0.0);
        assert_eq!(edge_scroll(790.0, 100.0, 800.0, 0.0), 12.0);
        assert_eq!(band_mid(100.0, 800.0), 450.0);
    }

    #[test]
    fn the_band_keeps_nav_bars_on_top_and_docks_below() {
        assert_eq!(band_top(0.0, 800.0, 0.0, 48.0), 48.0);
        assert_eq!(band_top(0.0, 800.0, 300.0, 348.0), 0.0);
        assert_eq!(band_bottom(800.0, 700.0), 700.0);
        assert_eq!(band_bottom(800.0, 200.0), 800.0);
    }

    #[test]
    fn tips_stay_inside_the_view_and_docks_follow_the_band() {
        assert_eq!(tip_left(100.0, 40.0, 60.0, 1000.0), 90.0);
        assert_eq!(tip_left(0.0, 10.0, 60.0, 1000.0), 6.0);
        assert_eq!(tip_left(990.0, 10.0, 60.0, 1000.0), 934.0);
        assert_eq!(tip_top_below(100.0, 120.0, 50.0, 800.0), 128.0);
        assert_eq!(tip_top_below(700.0, 760.0, 50.0, 800.0), 642.0);
        assert_eq!(tip_top_above(100.0, 120.0, 30.0), 60.0);
        assert_eq!(tip_top_above(20.0, 40.0, 30.0), 50.0);
        assert_eq!(dock_bottom(800.0, 700.0), 100.0);
        assert_eq!(dock_bottom(800.0, 900.0), 0.0);
        assert_eq!(notice_bottom(800.0, 700.0, 650.0), 162.0);
        assert_eq!(bar_top(48.0), 54.0);
        assert!(on_badge(false, 105.0, 50.0, 100.0, 50.0));
        assert!(!on_badge(false, 75.0, 50.0, 100.0, 50.0));
        assert!(on_badge(true, 75.0, 50.0, 100.0, 50.0));
    }

    #[test]
    fn tray_chips_follow_envelopes_and_lfos_and_skip_tiny_changes() {
        assert_eq!(source_tele(ModSource::Env1 as u32), t::ENV as i32);
        assert_eq!(source_tele(ModSource::Lfo1 as u32), t::LFO_X as i32);
        assert_eq!(source_tele(0), -1);
        assert_eq!(activity(-0.5, 0.0), 0.5);
        assert_eq!(activity(0.51, 0.5), -1.0);
        assert_eq!(activity(3.0, 0.0), 1.0);
        assert_eq!(activity(0.12345, 0.0), 0.123);
    }

    #[test]
    fn a_handle_drag_waits_three_px_and_spans_the_range_in_150() {
        let mut d = DepthDrag::press(100.0, 0.5);
        assert_eq!(d.drag(98.0, false), None);
        assert!((d.drag(85.0, false).unwrap() - 0.6).abs() < 1e-6);
        assert_eq!(d.drag(10.0, false), Some(1.0));
        assert_eq!(d.drag(0.0, false), None);
        let mut f = DepthDrag::press(0.0, 0.0);
        assert!((f.drag(150.0, true).unwrap() + 0.1).abs() < 1e-6);
        assert!((step_depth(0.5, 1.0, false) - 0.51).abs() < 1e-6);
        assert_eq!(step_depth(-1.0, -1.0, true), -1.0);
    }

    #[test]
    fn the_engine_makes_the_row_on_the_first_move_and_queues_later_ones() {
        let mut e = BassSynthEngine::new(48_000.0);
        let src = ModSource::Lfo1 as u32;
        let dest = crate::param_ids::param::FILTER1_CUTOFF;
        assert_eq!(e.mod_depth_input(src, dest, DEPTH_DOWN, 0, 100.0, 0.0), 0);
        assert_eq!(e.mod_depth_input(src, dest, DEPTH_MOVE, 0, 99.0, 1.0), 0);
        assert!(e.mod_find(ModSource::Lfo1, dest).is_none());
        let slot = e.mod_depth_input(src, dest, DEPTH_MOVE, 0, 70.0, 2.0);
        assert!(slot >= 0);
        assert!((e.params.mod_slots[slot as usize].amount - 0.2).abs() < 1e-6);
        assert_eq!(e.mod_depth_input(src, dest, DEPTH_MOVE, 0, 40.0, 3.0), slot);
        assert_eq!(e.mod_depth_input(src, dest, DEPTH_UP, 0, 40.0, 4.0), 0);
        assert_eq!(e.mod_depth_input(src, dest, DEPTH_MOVE, 0, 10.0, 5.0), 0);
    }
}
