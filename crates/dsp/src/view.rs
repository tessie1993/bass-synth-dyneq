//! What every control shows, projected from the engine after each rendered block and diffed against what was
//! last sent: only changed entries leave, as a JSON patch list. The projection reads the engine and never feeds
//! back into it.
//!
//! Patch list: `[{ "id": <param id>, "text"?, "track"?, "ptr"?: [x1, y1, x2, y2], "on"?, "pick"?, "ring"? }, ...]`
//! for param controls, `{ "id": "<key>", "v": <value> }` for a watched telemetry value (a meter),
//! `{ "id": "<key>", "rev": <n> }` for a watched telemetry range or a revision signal, and
//! `{ "id": "<key>", "text": "<text>" }` for a text signal. `ring` is `[lo, hi, cur | null, active]` in knob
//! fractions, or null when no row modulates the control.

use crate::history::param_ids;
use crate::knob::Dial;
use crate::matrix::{MOD_VIEW_LEN, MOD_VIEW_STRIDE};
use crate::param_meta::{self, meta, Kind, ParamMeta};
use crate::ui_law::{self, Readout};
use crate::BassSynthEngine;
use std::fmt::Write;

/// Knob positions per full travel.
pub const POS_STEPS: f32 = 1000.0;
/// Ring and telemetry steps per unit.
pub const FINE_STEPS: f32 = 1000.0;
const NO_RING: [i16; 4] = [i16::MIN; 4];
const NO_CUR: i16 = i16::MAX;
const UNSENT: u32 = 0x7FC0_5EED;

#[derive(Clone, Debug, PartialEq)]
pub struct ControlView {
    pub pos: u16,
    pub pick: i32,
    pub on: bool,
    pub text: String,
    pub ring: [i16; 4],
}

/// An on/off control: a bool, or a whole-step 0..1 param.
pub fn two_state(m: &ParamMeta) -> bool {
    m.kind == Kind::Bool || (m.min == 0.0 && m.max == 1.0 && m.step >= 1.0)
}

/// A control that shows a whole number or a menu entry.
pub fn stepped(m: &ParamMeta) -> bool {
    m.kind != Kind::Bool && (matches!(m.kind, Kind::Int | Kind::Enum) || m.step >= 1.0)
}

/// The whole number or menu entry a stepped control shows at `v`, `i32::MIN` for any other control.
pub fn pick_of(m: &ParamMeta, v: f32) -> i32 {
    if stepped(m) && v.is_finite() {
        v.round() as i32
    } else {
        i32::MIN
    }
}

impl ControlView {
    pub fn of(m: &ParamMeta, v: f32, ring: [i16; 4]) -> Self {
        let mut text = String::new();
        ui_law::readout(m, v, Readout::Knob, &mut text);
        ControlView {
            pos: (param_meta::to_norm(m, v) * POS_STEPS).round() as u16,
            pick: pick_of(m, v),
            on: two_state(m) && v >= 0.5,
            text,
            ring,
        }
    }
}

struct Watch {
    key: String,
    ranges: Vec<(usize, usize)>,
    last: Option<u64>,
}

enum Sent {
    Rev(u64),
    Text(String),
}

pub struct ViewProjector {
    raw: Vec<u32>,
    sent: Vec<Option<ControlView>>,
    ring: Vec<[i16; 4]>,
    mods: Vec<f32>,
    watches: Vec<Watch>,
    signals: Vec<(String, Sent)>,
    out: String,
    count: usize,
    values_moved: bool,
}

impl Default for ViewProjector {
    fn default() -> Self {
        Self::new()
    }
}

fn fine(v: f32) -> i16 {
    (v * FINE_STEPS).round().clamp(-30_000.0, 30_000.0) as i16
}

fn fine_num(out: &mut String, q: i16) {
    let _ = write!(out, "{}", q as f32 / FINE_STEPS);
}

/// `s` as a JSON string.
pub fn push_json_str(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Seconds as the recorder shows them: m:ss.s.
pub fn clock_text(sec: f64, out: &mut String) {
    let tenths = (sec.max(0.0) * 10.0).floor() as u64;
    let _ = write!(out, "{}:{:02}.{}", tenths / 600, (tenths / 10) % 60, tenths % 10);
}

impl ViewProjector {
    pub fn new() -> Self {
        let n = param_ids().len();
        ViewProjector {
            raw: vec![UNSENT; n],
            sent: vec![None; n],
            ring: vec![NO_RING; n],
            mods: vec![0.0; MOD_VIEW_LEN],
            watches: Vec::new(),
            signals: Vec::new(),
            out: String::new(),
            count: 0,
            values_moved: false,
        }
    }

    /// Forget what was sent: the next projection sends every control and watched entry.
    pub fn resend(&mut self) {
        self.raw.fill(UNSENT);
        self.sent.fill(None);
        self.signals.clear();
        for w in &mut self.watches {
            w.last = None;
        }
    }

    /// Watch the telemetry `ranges` (start, len) under `key` (`on` false: stop). A one-value watch sends `v`, a
    /// longer one `rev`. Nothing is sent for a key no one watches.
    pub fn watch(&mut self, key: &str, ranges: &[(usize, usize)], on: bool) {
        self.watches.retain(|w| w.key != key);
        if on && ranges.iter().any(|r| r.1 > 0) {
            self.watches.push(Watch {
                key: key.to_string(),
                ranges: ranges.to_vec(),
                last: None,
            });
        }
    }

    pub fn watching(&self) -> bool {
        !self.watches.is_empty()
    }

    /// True when the last projection saw a param value change.
    pub fn values_moved(&self) -> bool {
        self.values_moved
    }

    fn open(&mut self) {
        self.out.push(if self.count == 0 { '[' } else { ',' });
        self.count += 1;
    }

    fn open_key(&mut self, key: &str) {
        self.open();
        self.out.push_str("{\"id\":");
        push_json_str(&mut self.out, key);
    }

    /// Starts a signals-only list: `finish` then holds just the signals sent since, for a caller that keeps
    /// the control projection elsewhere.
    pub fn begin(&mut self) {
        self.out.clear();
        self.count = 0;
    }

    /// Starts a projection: the param controls of `e` and the watched telemetry.
    pub fn project(&mut self, e: &BassSynthEngine, telemetry: &[f32]) {
        let n = e.mod_view(&mut self.mods);
        let params: Vec<f32> = param_ids().iter().map(|&id| e.get_param(id)).collect();
        // The mod view is also this projector's scratch space: take it out while projecting from it
        let mods = core::mem::take(&mut self.mods);
        self.project_from(&params, &mods[..n], telemetry);
        self.mods = mods;
    }

    /// Starts a projection from plain values: `params` is one value per row of `param_ids`, `mods` the
    /// `mod_view` floats, `telemetry` the engine's telemetry. The page runs this from its own wasm instance,
    /// off the audio thread.
    pub fn project_from(&mut self, params: &[f32], mods: &[f32], telemetry: &[f32]) {
        self.out.clear();
        self.count = 0;
        self.values_moved = false;
        self.project_rings(mods);
        let ids = param_ids();
        for (row, &id) in ids.iter().enumerate() {
            let v = params.get(row).copied().unwrap_or(0.0);
            let bits = v.to_bits();
            let ring = self.ring[row];
            let moved = bits != self.raw[row];
            let prev = self.sent[row].take();
            if !moved && prev.as_ref().is_some_and(|p| p.ring == ring) {
                self.sent[row] = prev;
                continue;
            }
            let Some(m) = meta(id) else { continue };
            self.raw[row] = bits;
            let next = match prev.clone() {
                Some(mut p) if !moved => {
                    p.ring = ring;
                    p
                }
                _ => {
                    self.values_moved = true;
                    ControlView::of(m, v, ring)
                }
            };
            self.patch_control(id, m, prev.as_ref(), &next);
            self.sent[row] = Some(next);
        }
        self.project_telemetry(telemetry);
    }

    /// The mod rings of `mods` (the `mod_view` floats): row count first, then MOD_VIEW_STRIDE floats per row.
    fn project_rings(&mut self, mods: &[f32]) {
        self.ring.fill(NO_RING);
        let Some(&rows) = mods.first() else { return };
        let ids = param_ids();
        for k in 0..rows.max(0.0) as usize {
            let o = 1 + k * MOD_VIEW_STRIDE;
            let Some(row) = mods.get(o..o + MOD_VIEW_STRIDE) else {
                break;
            };
            let Ok(idx) = ids.binary_search(&(row[0] as u32)) else {
                continue;
            };
            let cur = row[3];
            self.ring[idx] = [
                fine(row[1]),
                fine(row[2]),
                if cur.is_nan() { NO_CUR } else { fine(cur) },
                (row[5] != 0.0) as i16,
            ];
        }
    }

    fn patch_control(&mut self, id: u32, m: &'static ParamMeta, prev: Option<&ControlView>, next: &ControlView) {
        let mark = self.out.len();
        let count = self.count;
        self.open();
        let _ = write!(self.out, "{{\"id\":{id}");
        let head = self.out.len();
        if prev.is_none_or(|p| p.text != next.text) {
            self.out.push_str(",\"text\":");
            push_json_str(&mut self.out, &next.text);
        }
        if prev.is_none_or(|p| p.pos != next.pos) {
            let at = param_meta::from_norm(m, next.pos as f32 / POS_STEPS);
            let d = Dial::new(Some(m)).view(at as f64);
            self.out.push_str(",\"track\":");
            push_json_str(&mut self.out, &d.track);
            self.out.push_str(",\"ptr\":[");
            for (i, s) in d.pointer.iter().enumerate() {
                if i > 0 {
                    self.out.push(',');
                }
                push_json_str(&mut self.out, s);
            }
            self.out.push(']');
        }
        if two_state(m) && prev.is_none_or(|p| p.on != next.on) {
            let _ = write!(self.out, ",\"on\":{}", next.on);
        }
        if next.pick != i32::MIN && prev.is_none_or(|p| p.pick != next.pick) {
            let _ = write!(self.out, ",\"pick\":{}", next.pick);
        }
        if prev.is_none_or(|p| p.ring != next.ring) {
            self.out.push_str(",\"ring\":");
            if next.ring == NO_RING {
                self.out.push_str("null");
            } else {
                let [lo, hi, cur, active] = next.ring;
                self.out.push('[');
                fine_num(&mut self.out, lo);
                self.out.push(',');
                fine_num(&mut self.out, hi);
                self.out.push(',');
                if cur == NO_CUR {
                    self.out.push_str("null");
                } else {
                    fine_num(&mut self.out, cur);
                }
                let _ = write!(self.out, ",{active}]");
            }
        }
        if self.out.len() == head {
            self.out.truncate(mark);
            self.count = count;
        } else {
            self.out.push('}');
        }
    }

    fn project_telemetry(&mut self, t: &[f32]) {
        let q = |v: f32| {
            if v.is_nan() {
                i32::MIN
            } else {
                (v * FINE_STEPS).round() as i32
            }
        };
        for i in 0..self.watches.len() {
            let w = &self.watches[i];
            let vals = w.ranges.iter().filter_map(|&(a, n)| t.get(a..a + n));
            let one = match w.ranges.as_slice() {
                [(a, 1)] => t.get(*a).copied(),
                _ => None,
            };
            let rev = match one {
                Some(v) => q(v) as u32 as u64,
                None => vals.flatten().fold(0xcbf2_9ce4_8422_2325_u64, |h, &v| {
                    (h ^ q(v) as u32 as u64).wrapping_mul(0x0100_0000_01b3)
                }),
            };
            if w.last == Some(rev) {
                continue;
            }
            let key = std::mem::take(&mut self.watches[i].key);
            self.open_key(&key);
            match one {
                Some(v) if v.is_finite() => {
                    let _ = write!(self.out, ",\"v\":{}", (v * FINE_STEPS).round() / FINE_STEPS);
                }
                Some(_) => self.out.push_str(",\"v\":null"),
                None => {
                    let _ = write!(self.out, ",\"rev\":{}", rev & 0x001F_FFFF_FFFF_FFFF);
                }
            }
            self.out.push('}');
            let w = &mut self.watches[i];
            w.key = key;
            w.last = Some(rev);
        }
    }

    fn signal(&mut self, key: &str, val: Sent) {
        let same = self
            .signals
            .iter()
            .find(|(k, _)| k == key)
            .is_some_and(|(_, s)| match (s, &val) {
                (Sent::Rev(a), Sent::Rev(b)) => a == b,
                (Sent::Text(a), Sent::Text(b)) => a == b,
                _ => false,
            });
        if same {
            return;
        }
        self.open_key(key);
        match &val {
            Sent::Rev(r) => {
                let _ = write!(self.out, ",\"rev\":{}", r & 0x001F_FFFF_FFFF_FFFF);
            }
            Sent::Text(s) => {
                self.out.push_str(",\"text\":");
                push_json_str(&mut self.out, s);
            }
        }
        self.out.push('}');
        match self.signals.iter_mut().find(|(k, _)| k == key) {
            Some(slot) => slot.1 = val,
            None => self.signals.push((key.to_string(), val)),
        }
    }

    /// Sends `{ id: key, rev }` when `rev` differs from the last one sent under `key`.
    pub fn signal_rev(&mut self, key: &str, rev: u64) {
        self.signal(key, Sent::Rev(rev));
    }

    /// Sends `{ id: key, text }` when `text` differs from the last one sent under `key`.
    pub fn signal_text(&mut self, key: &str, text: &str) {
        let same = self
            .signals
            .iter()
            .any(|(k, s)| k == key && matches!(s, Sent::Text(t) if t == text));
        if !same {
            self.signal(key, Sent::Text(text.to_string()));
        }
    }

    /// The patch list of this projection as JSON, empty when nothing changed.
    pub fn finish(&mut self) -> &str {
        if self.count > 0 && !self.out.ends_with(']') {
            self.out.push(']');
        }
        &self.out
    }

    /// Patches in this projection so far.
    pub fn count(&self) -> usize {
        self.count
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modulation::ModSource;
    use crate::TELEMETRY_LEN;

    const BLOCK: usize = 128;

    fn eng() -> BassSynthEngine {
        let mut e = BassSynthEngine::new(48_000.0);
        e.init_patch();
        e
    }

    fn block(e: &mut BassSynthEngine) {
        let (mut l, mut r) = ([0.0_f32; BLOCK], [0.0_f32; BLOCK]);
        e.process_block(&mut l, &mut r);
    }

    fn tele(e: &BassSynthEngine) -> Vec<f32> {
        let mut t = vec![0.0; TELEMETRY_LEN];
        e.write_telemetry(&mut t);
        t
    }

    fn ids(json: &str) -> Vec<String> {
        json.split("{\"id\":")
            .skip(1)
            .map(|s| s.split([',', '}']).next().unwrap().to_string())
            .collect()
    }

    fn step(p: &mut ViewProjector, e: &mut BassSynthEngine) -> String {
        block(e);
        p.project(e, &tele(e));
        p.finish().to_string()
    }

    #[test]
    fn the_first_projection_sends_every_control_then_an_idle_engine_sends_nothing() {
        let mut e = eng();
        let mut p = ViewProjector::new();
        let first = step(&mut p, &mut e);
        assert_eq!(ids(&first).len(), param_ids().len());
        for _ in 0..50 {
            assert_eq!(step(&mut p, &mut e), "");
            assert!(!p.values_moved());
        }
    }

    #[test]
    fn one_param_change_sends_one_patch_for_that_control() {
        let mut e = eng();
        let mut p = ViewProjector::new();
        step(&mut p, &mut e);
        let m = meta(3).unwrap();
        e.set_param(3, param_meta::from_norm(m, 0.3));
        let out = step(&mut p, &mut e);
        assert_eq!(ids(&out), vec!["3".to_string()], "{out}");
        assert!(out.contains("\"text\":") && out.contains("\"track\":"), "{out}");
        assert!(p.values_moved());
        assert_eq!(step(&mut p, &mut e), "");
    }

    #[test]
    fn a_toggle_sends_its_state() {
        let mut e = eng();
        let mut p = ViewProjector::new();
        step(&mut p, &mut e);
        let id = param_ids()
            .iter()
            .copied()
            .find(|&id| meta(id).unwrap().kind == Kind::Bool)
            .unwrap();
        let was = e.get_param(id) >= 0.5;
        e.set_param(id, if was { 0.0 } else { 1.0 });
        let out = step(&mut p, &mut e);
        assert_eq!(ids(&out), vec![id.to_string()]);
        assert!(out.contains(&format!("\"on\":{}", !was)), "{out}");
    }

    #[test]
    fn modulation_sends_at_most_one_patch_per_control_per_block_and_none_while_the_shown_value_holds() {
        let mut e = eng();
        let mut p = ViewProjector::new();
        step(&mut p, &mut e);
        e.mod_set_depth(ModSource::Lfo1, 182, 0.8).unwrap();
        e.note_on(57, 0.8);
        for _ in 0..200 {
            let out = step(&mut p, &mut e);
            let mut seen = ids(&out);
            let n = seen.len();
            seen.sort();
            seen.dedup();
            assert_eq!(seen.len(), n, "{out}");
        }
        e.all_notes_off();
        let mut e = eng();
        let mut p = ViewProjector::new();
        e.mod_set_depth(ModSource::from_u8(34), 182, 0.4).unwrap();
        for _ in 0..20 {
            step(&mut p, &mut e);
        }
        for _ in 0..20 {
            assert_eq!(step(&mut p, &mut e), "", "a constant source keeps the ring still");
        }
    }

    #[test]
    fn a_meter_sends_only_while_watched() {
        let mut e = eng();
        let mut p = ViewProjector::new();
        step(&mut p, &mut e);
        let mut t = tele(&e);
        let k = crate::telemetry::OSC;
        for i in 0..20 {
            t[k] = i as f32 * 0.1;
            p.project(&e, &t);
            assert_eq!(p.finish(), "", "a hidden meter sends nothing");
        }
        p.watch("m", &[(k, 1)], true);
        p.project(&e, &t);
        assert_eq!(ids(p.finish()), vec!["\"m\"".to_string()]);
        p.project(&e, &t);
        assert_eq!(p.finish(), "", "unchanged");
        t[k] = 0.5;
        p.project(&e, &t);
        assert!(p.finish().contains("\"v\":0.5"));
        p.watch("m", &[(k, 1)], false);
        t[k] = 0.7;
        p.project(&e, &t);
        assert_eq!(p.finish(), "");
    }

    #[test]
    fn signals_send_only_when_they_change() {
        let mut e = eng();
        let mut p = ViewProjector::new();
        step(&mut p, &mut e);
        p.project(&e, &tele(&e));
        p.signal_rev("ms0", 3);
        p.signal_text("rec", "0:00.1");
        assert_eq!(p.count(), 2);
        assert_eq!(
            p.finish(),
            "[{\"id\":\"ms0\",\"rev\":3},{\"id\":\"rec\",\"text\":\"0:00.1\"}]"
        );
        p.project(&e, &tele(&e));
        p.signal_rev("ms0", 3);
        p.signal_text("rec", "0:00.1");
        assert_eq!(p.finish(), "");
    }

    #[test]
    fn menus_and_steppers_pick_whole_numbers() {
        let id = param_ids()
            .iter()
            .copied()
            .find(|&id| meta(id).unwrap().kind == Kind::Enum)
            .unwrap();
        assert_eq!(pick_of(meta(id).unwrap(), 2.4), 2);
        let fine = param_ids()
            .iter()
            .map(|&id| meta(id).unwrap())
            .find(|m| m.kind == Kind::Float && m.step < 1.0)
            .unwrap();
        assert_eq!(pick_of(fine, 2.4), i32::MIN);
    }

    #[test]
    fn projecting_from_values_sends_what_projecting_from_the_engine_sends() {
        let mut e = eng();
        let mut a = ViewProjector::new();
        let mut b = ViewProjector::new();
        for i in 0..4 {
            if i == 2 {
                e.set_param(3, 200.0);
            }
            block(&mut e);
            let t = tele(&e);
            let params: Vec<f32> = param_ids().iter().map(|&id| e.get_param(id)).collect();
            let mut mods = vec![0.0; MOD_VIEW_LEN];
            let n = e.mod_view(&mut mods);
            a.project(&e, &t);
            b.project_from(&params, &mods[..n], &t);
            assert_eq!(a.finish(), b.finish(), "pass {i}");
        }
    }

    #[test]
    fn begin_starts_a_signals_only_list() {
        let mut e = eng();
        let mut p = ViewProjector::new();
        step(&mut p, &mut e);
        p.begin();
        p.signal_rev("ms0", 3);
        assert_eq!(p.finish(), "[{\"id\":\"ms0\",\"rev\":3}]");
        p.begin();
        p.signal_rev("ms0", 3);
        assert_eq!(p.finish(), "", "an unchanged signal is not sent twice");
    }

    #[test]
    fn the_clock_reads_minutes_seconds_and_tenths() {
        for (sec, want) in [(0.0, "0:00.0"), (5.25, "0:05.2"), (61.0, "1:01.0"), (600.99, "10:00.9")] {
            let mut s = String::new();
            clock_text(sec, &mut s);
            assert_eq!(s, want);
        }
    }
}
