//! VELO and NOTE response curves: the velocity and note-number sources pass through a drawn curve, the straight
//! diagonal by default, so a patch without curves plays as before. With VELO legato the velocity source glides
//! from the last note's velocity over the portamento time on overlapping mono notes. Also the engine side of
//! the curve editors (key curves and matrix row curves, see `curve_edit`).

use crate::curve_edit::{self, Frame};
use crate::matrix::{ModCurve, CURVE_FIELDS, CURVE_FIELD_FALL, CURVE_FIELD_RISE};
use crate::modulation::NUM_MOD_SLOTS;
use crate::osc::{default_remap_curve, RemapShape};
use crate::BassSynthEngine;

pub const KEY_VELO: usize = 0;
pub const KEY_NOTE: usize = 1;
/// Curve editor targets: 0 VELO, 1 NOTE, then per matrix row its source and its aux curve.
pub const TARGET_MOD_BASE: usize = 2;
pub const TARGETS: usize = TARGET_MOD_BASE + 2 * NUM_MOD_SLOTS;
/// Curve editor targets of the remap curves of OSC A, B and C, apart from the key and matrix targets.
pub const TARGET_REMAP_BASE: usize = 256;
pub const REMAP_CURVES: usize = 3;
/// History blobs: the two curves (ModCurve blobs), then [velo legato], then the remap curves.
pub const KEY_BLOBS: usize = 3 + REMAP_CURVES;
const LINE_TAGS: [char; 2] = ['V', 'N'];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyCurves {
    pub curves: [ModCurve; 2],
    pub velo_legato: bool,
    /// The drawn curve of each oscillator's Remap 1, 2 and 4 warps.
    pub remap: [ModCurve; REMAP_CURVES],
}

impl Default for KeyCurves {
    fn default() -> Self {
        Self {
            curves: Default::default(),
            velo_legato: false,
            remap: [default_remap_curve(); REMAP_CURVES],
        }
    }
}

impl KeyCurves {
    /// The source value `x` (0..1) through curve `which`; the diagonal passes it unchanged.
    #[inline(always)]
    pub fn apply(&self, which: usize, x: f32) -> f32 {
        let c = &self.curves[which];
        if curve_edit::is_identity(c) {
            x
        } else {
            c.eval(x)
        }
    }

    /// Patch lines `KV=` and `KN=` (curves other than the diagonal) and `KL=1` (velo legato).
    pub fn write_lines(&self, out: &mut String) {
        use std::fmt::Write;
        for (tag, c) in LINE_TAGS.iter().zip(&self.curves) {
            if !curve_edit::is_identity(c) {
                let _ = writeln!(out, "K{tag}={}", c.to_text());
            }
        }
        if self.velo_legato {
            out.push_str("KL=1\n");
        }
        for (o, c) in self.remap.iter().enumerate() {
            if *c != default_remap_curve() {
                let _ = writeln!(out, "KR{o}={}", c.to_text());
            }
        }
    }

    /// A patch line whose key starts with `K` (`key` without it); false for anything else.
    pub fn read_line(&mut self, key: &str, v: &str) -> bool {
        match key.trim() {
            "L" => self.velo_legato = v.trim().parse::<f32>().is_ok_and(|x| x >= 0.5),
            "R0" | "R1" | "R2" => {
                let o = key.trim().as_bytes()[1] - b'0';
                if let Some(c) = ModCurve::from_text(v) {
                    self.remap[o as usize] = c;
                }
            }
            k => {
                let Some(i) = LINE_TAGS.iter().position(|t| k.len() == 1 && k.starts_with(*t)) else {
                    return false;
                };
                if let Some(c) = ModCurve::from_text(v) {
                    self.curves[i] = c;
                }
            }
        }
        true
    }

    pub fn write_blob(&self, k: usize, dst: &mut [f32]) -> usize {
        match k {
            0 | 1 => self.curves[k].write_blob(dst),
            2 if !dst.is_empty() => {
                dst[0] = self.velo_legato as u8 as f32;
                1
            }
            3..KEY_BLOBS => self.remap[k - 3].write_blob(dst),
            _ => 0,
        }
    }

    pub fn read_blob(&mut self, k: usize, src: &[f32]) {
        match k {
            0 | 1 => {
                if let Some(c) = ModCurve::from_blob(src) {
                    self.curves[k] = c;
                }
            }
            2 => self.velo_legato = src.first().is_some_and(|&v| v >= 0.5),
            3..KEY_BLOBS => {
                if let Some(c) = ModCurve::from_blob(src) {
                    self.remap[k - 3] = c;
                }
            }
            _ => {}
        }
    }
}

/// Velocity the VELO source reads while a legato glide runs from `from` to `to` (`pos` 0..1).
#[inline(always)]
pub fn velo_glide(from: f32, to: f32, pos: f32) -> f32 {
    if from == to {
        to
    } else {
        from + (to - from) * pos.clamp(0.0, 1.0)
    }
}

impl BassSynthEngine {
    fn edit_curve(&self, target: usize) -> Option<ModCurve> {
        match target {
            KEY_VELO | KEY_NOTE => Some(self.key_curves.curves[target]),
            t if (TARGET_REMAP_BASE..TARGET_REMAP_BASE + REMAP_CURVES).contains(&t) => {
                Some(self.key_curves.remap[t - TARGET_REMAP_BASE])
            }
            t if t < TARGETS => {
                let s = t - TARGET_MOD_BASE;
                Some(self.mod_curves[s / 2][s % 2])
            }
            _ => None,
        }
    }

    fn put_curve(&mut self, target: usize, c: ModCurve) -> bool {
        match target {
            KEY_VELO | KEY_NOTE => self.key_curves.curves[target] = c,
            t if (TARGET_REMAP_BASE..TARGET_REMAP_BASE + REMAP_CURVES).contains(&t) => {
                self.key_curves.remap[t - TARGET_REMAP_BASE] = c;
                self.sync_remap();
            }
            t if t < TARGETS => {
                if self.mod_locked {
                    return false;
                }
                let s = t - TARGET_MOD_BASE;
                // a drawn row curve is the one the row plays
                self.mod_curves[s / 2][s % 2] = ModCurve { on: true, ..c };
            }
            _ => return false,
        }
        true
    }

    /// A pointer event forwarded to curve editor `target` (`curve_edit::GESTURE_*`, pixels on a `w` x `h`
    /// canvas, `curve_edit::FLAG_*`): -1 nothing taken, 0 unchanged, 1 the curve changed.
    #[allow(clippy::too_many_arguments)]
    pub fn curve_gesture(&mut self, target: usize, kind: u32, px: f32, py: f32, w: f32, h: f32, flags: u32) -> i32 {
        let Some(c) = self.edit_curve(target) else { return -1 };
        let mut ed = self.curve_edit;
        let (r, g) = ed.gesture(target, &c, kind, Frame::new(w, h), px, py, flags);
        self.curve_edit = ed;
        match g {
            Some(g) if self.put_curve(target, g) => r,
            Some(_) => -1,
            None => r,
        }
    }

    /// What curve editor `target` draws on a `w` x `h` canvas (`CurveEdit::view`).
    pub fn curve_view(&self, target: usize, w: f32, h: f32, out: &mut [f32]) -> usize {
        self.edit_curve(target)
            .map_or(0, |c| self.curve_edit.view(target, &c, Frame::new(w, h), out))
    }

    /// Sets field `field` (`matrix::CURVE_FIELD_*`) of a matrix row curve from knob position `pos`; a RISE or
    /// FALL turns the curve on (slew only runs on it). False for a key curve or a locked matrix.
    pub fn curve_field_set(&mut self, target: usize, field: usize, pos: f32) -> bool {
        if !(TARGET_MOD_BASE..TARGETS).contains(&target) || field >= CURVE_FIELDS || self.mod_locked {
            return false;
        }
        let s = target - TARGET_MOD_BASE;
        let c = &mut self.mod_curves[s / 2][s % 2];
        c.set_field(field, curve_edit::field_value(field, pos, c.delay_sync));
        if matches!(field, CURVE_FIELD_RISE | CURVE_FIELD_FALL) && c.field(field) > 0.0 {
            c.on = true;
        }
        true
    }

    /// The fields of a matrix row curve as [value, knob position] pairs in `CURVE_FIELD_*` order.
    pub fn curve_fields(&self, target: usize, out: &mut [f32]) -> usize {
        let Some(c) = self.edit_curve(target).filter(|_| target >= TARGET_MOD_BASE) else {
            return 0;
        };
        if out.len() < 2 * CURVE_FIELDS {
            return 0;
        }
        for f in 0..CURVE_FIELDS {
            let v = c.field(f);
            out[2 * f] = v;
            out[2 * f + 1] = curve_edit::field_pos(f, v, c.delay_sync);
        }
        2 * CURVE_FIELDS
    }

    /// Readout of field `field` of a matrix row curve.
    pub fn curve_field_text(&self, target: usize, field: usize) -> String {
        self.edit_curve(target)
            .filter(|_| target >= TARGET_MOD_BASE)
            .map_or_else(String::new, |c| {
                curve_edit::field_text(field, c.field(field), c.delay_sync)
            })
    }

    /// Bakes each oscillator's remap curve into its params when the curve changed.
    pub(crate) fn sync_remap(&mut self) {
        for (p, c) in self.params.osc_params.iter_mut().zip(&self.key_curves.remap) {
            if p.remap.src != *c {
                p.remap = RemapShape::from_curve(c);
            }
        }
    }

    /// Curve editor target of oscillator `o`'s remap curve while its warp `slot` (0 or 1) is on Remap 1, 2 or 4.
    pub fn remap_target(&self, o: usize, slot: usize) -> Option<usize> {
        let p = self.params.osc_params.get(o).filter(|_| o < REMAP_CURVES)?;
        let mode = [p.warp1_mode, p.warp2_mode].get(slot).copied()?;
        mode.draws_remap().then_some(TARGET_REMAP_BASE + o)
    }

    pub fn set_velo_legato(&mut self, on: bool) {
        self.key_curves.velo_legato = on;
    }

    pub fn velo_legato(&self) -> bool {
        self.key_curves.velo_legato
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve_edit::{GESTURE_DOUBLE, GESTURE_INIT};

    fn render(e: &mut BassSynthEngine, n: usize) -> Vec<f32> {
        let mut l = vec![0.0_f32; n];
        let mut r = vec![0.0_f32; n];
        for (a, b) in l.chunks_mut(128).zip(r.chunks_mut(128)) {
            e.process_block(a, b);
        }
        l
    }

    /// Velocity into filter 1 cutoff through a matrix row, so the source's value is audible.
    fn velo_patch(e: &mut BassSynthEngine, src: crate::modulation::ModSource) {
        e.set_param(crate::param_ids::param::VELO_AMP, 0.0);
        e.params.mod_slots[0] = crate::modulation::ModSlot::to(src, crate::param_ids::param::OSC_A_FINE, 0.5, false);
    }

    #[test]
    fn identity_key_curves_pass_values_bit_exact() {
        let k = KeyCurves::default();
        for i in 0..=1000 {
            let x = i as f32 / 1000.0;
            assert_eq!(k.apply(KEY_VELO, x).to_bits(), x.to_bits());
            assert_eq!(k.apply(KEY_NOTE, x).to_bits(), x.to_bits());
        }
        let mut s = String::new();
        k.write_lines(&mut s);
        assert!(s.is_empty(), "a patch without curves writes nothing");
    }

    #[test]
    fn identity_key_curves_render_the_same_as_without_them() {
        for src in [
            crate::modulation::ModSource::Velocity,
            crate::modulation::ModSource::NotePitch,
        ] {
            let mut a = BassSynthEngine::new(48_000.0);
            let mut b = BassSynthEngine::new(48_000.0);
            velo_patch(&mut a, src);
            velo_patch(&mut b, src);
            b.key_curves = KeyCurves::default();
            b.set_velo_legato(true);
            b.set_velo_legato(false);
            a.note_on(40, 0.37);
            b.note_on(40, 0.37);
            assert_eq!(render(&mut a, 4096), render(&mut b, 4096));
        }
    }

    #[test]
    fn a_drawn_velo_curve_reshapes_the_velocity_source() {
        let mut e = BassSynthEngine::new(48_000.0);
        let f = Frame::new(112.0, 112.0);
        let (px, py) = f.px(0.5, 0.9);
        assert_eq!(e.curve_gesture(KEY_VELO, GESTURE_DOUBLE, px, py, 112.0, 112.0, 0), 1);
        assert!((e.key_curves.apply(KEY_VELO, 0.5) - 0.9).abs() < 1e-5);
        assert_eq!(e.key_curves.apply(KEY_NOTE, 0.5), 0.5, "NOTE is left alone");
        let mut plain = BassSynthEngine::new(48_000.0);
        let mut drawn = BassSynthEngine::new(48_000.0);
        drawn.key_curves = e.key_curves;
        velo_patch(&mut drawn, crate::modulation::ModSource::Velocity);
        velo_patch(&mut plain, crate::modulation::ModSource::Velocity);
        drawn.note_on(40, 0.5);
        plain.note_on(40, 0.5);
        let x = render(&mut drawn, 4096);
        assert_ne!(x, render(&mut plain, 4096));
        let mut bright = BassSynthEngine::new(48_000.0);
        velo_patch(&mut bright, crate::modulation::ModSource::Velocity);
        bright.note_on(40, 0.9);
        let y = render(&mut bright, 4096);
        assert!(
            x.iter().zip(&y).all(|(p, q)| (p - q).abs() < 1e-3),
            "velocity 0.5 plays as 0.9"
        );
    }

    #[test]
    fn init_graph_restores_the_diagonal() {
        let mut e = BassSynthEngine::new(48_000.0);
        let f = Frame::new(100.0, 60.0);
        let (px, py) = f.px(0.3, 0.8);
        e.curve_gesture(KEY_NOTE, GESTURE_DOUBLE, px, py, 100.0, 60.0, 0);
        assert!(!curve_edit::is_identity(&e.key_curves.curves[KEY_NOTE]));
        assert_eq!(e.curve_gesture(KEY_NOTE, GESTURE_INIT, 0.0, 0.0, 100.0, 60.0, 0), 1);
        assert!(curve_edit::is_identity(&e.key_curves.curves[KEY_NOTE]));
    }

    #[test]
    fn key_curves_roundtrip_in_a_patch_and_reset_on_init() {
        let mut e = BassSynthEngine::new(48_000.0);
        e.key_curves.curves[KEY_VELO] = ModCurve::from_points(&[(0.0, 0.2, 0.3), (0.4, 0.7, 0.0), (1.0, 1.0, 0.0)]);
        e.key_curves.curves[KEY_NOTE] = ModCurve::from_points(&[(0.0, 1.0, 0.0), (1.0, 0.0, 0.0)]);
        e.set_velo_legato(true);
        let text = e.export_patch();
        let mut f = BassSynthEngine::new(48_000.0);
        assert!(f.import_patch(&text));
        assert_eq!(f.key_curves, e.key_curves);
        let mut g = BassSynthEngine::new(48_000.0);
        g.key_curves = e.key_curves;
        assert!(g.import_patch(crate::patch::PATCH_MAGIC));
        assert_eq!(
            g.key_curves,
            KeyCurves::default(),
            "a patch without curves loads the diagonals"
        );
        g.key_curves = e.key_curves;
        g.apply_preset(0);
        assert_eq!(g.key_curves, KeyCurves::default(), "a preset starts from the diagonals");
    }

    fn remap_render(e: &mut BassSynthEngine, mode: f32, amt: f32) -> Vec<f32> {
        e.set_param(crate::param_ids::param::OSC_A_PHASE_RAND, 0.0);
        e.set_param(crate::param_ids::param::OSC_A_WARP1_MODE, mode);
        e.set_param(crate::param_ids::param::OSC_A_WARP1_AMT, amt);
        e.note_on(45, 0.8);
        render(e, 4096)
    }

    #[test]
    fn remap_warps_read_the_oscillators_drawn_curve() {
        let diff = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| (x - y).abs()).fold(0.0_f32, f32::max);
        for mode in [34.0, 35.0, 36.0] {
            let dry = remap_render(&mut BassSynthEngine::new(48_000.0), mode, 0.0);
            let drawn = remap_render(&mut BassSynthEngine::new(48_000.0), mode, 1.0);
            assert!(
                diff(&dry, &drawn) > 0.05,
                "mode {mode} changes the sound with the default curve"
            );
            let mut e = BassSynthEngine::new(48_000.0);
            e.curve_gesture(TARGET_REMAP_BASE, GESTURE_INIT, 0.0, 0.0, 100.0, 100.0, 0);
            assert!(curve_edit::is_identity(&e.key_curves.remap[0]));
            let flat = remap_render(&mut e, mode, 1.0);
            assert!(diff(&dry, &flat) < 1e-3, "mode {mode} with the diagonal plays dry");
        }
    }

    #[test]
    fn remap_curves_roundtrip_in_a_patch_and_history() {
        let mut e = BassSynthEngine::new(48_000.0);
        let mut s = String::new();
        e.key_curves.write_lines(&mut s);
        assert!(s.is_empty(), "default remap curves write nothing");
        e.key_curves.remap[2] = ModCurve::from_points(&[(0.0, 1.0, 0.0), (0.3, 0.1, 0.5), (1.0, 0.6, 0.0)]);
        let text = e.export_patch();
        let mut f = BassSynthEngine::new(48_000.0);
        assert!(f.import_patch(&text));
        assert_eq!(f.key_curves.remap, e.key_curves.remap);
        let mut buf = [0.0_f32; 256];
        let n = e.key_curves.write_blob(5, &mut buf);
        let mut g = KeyCurves::default();
        g.read_blob(5, &buf[..n]);
        assert_eq!(g.remap[2], e.key_curves.remap[2]);
    }

    #[test]
    fn a_remap_warp_slot_names_its_oscillators_curve_editor() {
        let mut e = BassSynthEngine::new(48_000.0);
        for o in 0..3 {
            assert_eq!((e.remap_target(o, 0), e.remap_target(o, 1)), (None, None));
        }
        e.set_param(135, 35.0);
        assert_eq!(e.remap_target(1, 1), Some(TARGET_REMAP_BASE + 1));
        assert_eq!(e.remap_target(1, 0), None);
        e.set_param(153, 36.0);
        assert_eq!(e.remap_target(2, 0), Some(TARGET_REMAP_BASE + 2));
        e.set_param(113, 34.0);
        assert_eq!(e.remap_target(0, 0), Some(TARGET_REMAP_BASE));
        e.set_param(153, 33.0);
        assert_eq!(e.remap_target(2, 0), None, "Remap 3 has no drawn curve");
        assert_eq!(e.remap_target(3, 0), None);
        assert_eq!(e.remap_target(1, 2), None);
        let t = e.remap_target(1, 1).unwrap();
        let mut out = vec![0.0_f32; 4096];
        assert!(e.curve_view(t, 160.0, 120.0, &mut out) > 0);
        let (px, py) = Frame::new(160.0, 120.0).px(0.8, 0.3);
        assert_eq!(e.curve_gesture(t, GESTURE_DOUBLE, px, py, 160.0, 120.0, 0), 1);
        assert_ne!(e.key_curves.remap[1], default_remap_curve());
        assert_eq!(e.key_curves.remap[0], default_remap_curve());
        assert_eq!(
            e.params.osc_params[1].remap.src, e.key_curves.remap[1],
            "the drawn curve plays"
        );
    }

    #[test]
    fn velo_legato_glides_the_velocity_source_over_the_porta_time() {
        let mut e = BassSynthEngine::new(48_000.0);
        e.set_param(2, 1.0);
        e.set_param(3, 100.0);
        e.set_velo_legato(true);
        e.note_on(40, 0.2);
        render(&mut e, 256);
        e.note_on(45, 1.0);
        let v = &e.voices[0];
        assert_eq!((v.velo_from, v.velocity), (0.2, 1.0));
        render(&mut e, 2400);
        let v = &e.voices[0];
        let mid = velo_glide(v.velo_from, v.velocity, v.glide_pos);
        assert!(mid > 0.3 && mid < 0.9, "half way through the glide: {mid}");
        render(&mut e, 4800);
        let v = &e.voices[0];
        assert_eq!(velo_glide(v.velo_from, v.velocity, v.glide_pos), 1.0);
        let mut f = BassSynthEngine::new(48_000.0);
        f.set_param(2, 1.0);
        f.set_param(3, 100.0);
        f.note_on(40, 0.2);
        render(&mut f, 256);
        f.note_on(45, 1.0);
        assert_eq!(f.voices[0].velo_from, 1.0, "off: the new velocity at once");
    }

    #[test]
    fn matrix_row_curves_are_edited_through_the_same_editor_and_turn_on() {
        let mut e = BassSynthEngine::new(48_000.0);
        let t = TARGET_MOD_BASE + 2 * 5 + 1;
        let f = Frame::new(120.0, 80.0);
        let (px, py) = f.px(0.5, 0.1);
        assert_eq!(e.curve_gesture(t, GESTURE_DOUBLE, px, py, 120.0, 80.0, 0), 1);
        let c = e.mod_curves[5][1];
        assert!(c.on);
        assert_eq!(c.n, 3);
        assert_eq!(e.mod_curves[5][0], ModCurve::default());
        assert_eq!(e.curve_gesture(TARGETS, GESTURE_DOUBLE, px, py, 120.0, 80.0, 0), -1);
        let mut out = [0.0_f32; 1024];
        assert!(e.curve_view(t, 120.0, 80.0, &mut out) > 0);
        assert_eq!(out[1], 3.0);
    }

    #[test]
    fn undo_restores_key_curves_and_velo_legato() {
        let mut e = BassSynthEngine::new(48_000.0);
        let mut h = crate::history::ParamHistory::default();
        h.push(&e);
        let f = Frame::new(100.0, 100.0);
        let (px, py) = f.px(0.5, 0.1);
        e.curve_gesture(KEY_VELO, GESTURE_DOUBLE, px, py, 100.0, 100.0, 0);
        e.set_velo_legato(true);
        let drawn = e.key_curves;
        assert!(h.undo(&mut e));
        assert_eq!(e.key_curves, KeyCurves::default());
        assert!(h.redo(&mut e));
        assert_eq!(e.key_curves, drawn);
    }

    #[test]
    fn matrix_curve_fields_set_from_knobs_and_read_back() {
        use crate::matrix::{CURVE_FIELD_DELAY, CURVE_FIELD_LINK, CURVE_FIELD_SYNC};
        let mut e = BassSynthEngine::new(48_000.0);
        let t = TARGET_MOD_BASE + 2 * 3;
        assert!(
            !e.curve_field_set(KEY_VELO, CURVE_FIELD_RISE, 0.5),
            "key curves have no slew"
        );
        assert!(e.curve_field_set(t, CURVE_FIELD_RISE, 0.5));
        let c = e.mod_curves[3][0];
        assert!(c.on, "a slew turns the curve on");
        assert_eq!(c.rise_ms, crate::matrix::MOD_SLEW_MAX_MS / 8.0);
        assert!(e.curve_field_set(t, CURVE_FIELD_LINK, 1.0));
        assert_eq!(e.mod_curves[3][0].fall(), c.rise_ms);
        assert!(e.curve_field_set(t, CURVE_FIELD_SYNC, 1.0));
        assert!(e.curve_field_set(t, CURVE_FIELD_DELAY, 0.5));
        assert_eq!(e.mod_curves[3][0].delay, 4.0);
        let mut out = [0.0_f32; 16];
        assert_eq!(e.curve_fields(t, &mut out), 12);
        assert_eq!(&out[2 * CURVE_FIELD_DELAY..2 * CURVE_FIELD_DELAY + 2], &[4.0, 0.5]);
        assert_eq!(e.curve_field_text(t, CURVE_FIELD_DELAY), "4.00 beats");
        assert_eq!(e.curve_fields(KEY_NOTE, &mut out), 0);
        e.mod_locked = true;
        assert!(
            !e.curve_field_set(t, CURVE_FIELD_RISE, 0.1),
            "a locked matrix keeps its rows"
        );
    }
}
