//! FX rack editing: processing order, add / remove / move a module, init a module or the whole rack,
//! module presets. Every op writes params through `set_param`, so patches and undo see plain values.

use crate::factory_fx::{fx_rack_default, FX_MODULE_PRESETS, FX_ON_IDS};
use crate::fx::slots::{kind_ids, SlotRef};
use crate::fx::{FxParams, FX_MODULES, X2_BUS, X2_BYPASS, X2_LEVEL};
use crate::BassSynthEngine;

/// Module params besides its on switch, bypass, bus, level and splitter.
pub const FX_MODULE_PARAMS: [&[u32]; FX_MODULES] = [
    &[271, 272, 273, 274, 2070, 2071, 2072, 2073, 2161],
    &[276, 277, 278, 279, 2076, 2077, 2078],
    &[281, 282, 2080, 2081, 2082, 2083, 2084, 2170, 2171, 2172, 2173],
    &[
        284, 285, 286, 2086, 2087, 2088, 2089, 2090, 2091, 2092, 2093, 2094, 2095,
    ],
    &[1441, 1442, 1443, 2098, 2099, 2100, 2101, 2152, 2153, 2158],
    &[1446, 1447, 1448, 1449, 2104, 2154, 2155, 2159],
    &[1451, 1452, 1453, 1454, 2106, 2107, 2108, 2156, 2157, 2160],
    &[1456, 1457, 1458, 1459, 2110, 2111, 2112, 2113, 2114, 2150, 2151],
    &[1461, 1462, 1463, 1464, 1465, 2062, 2163, 2167, 2168],
    &[1471, 1472, 1473, 1474, 1475, 1476, 1477, 2116, 2117, 2118, 2119],
    &[1481, 1482, 1483],
    &[2126, 2127, 2128, 2129, 2130, 2132, 2162],
    &[2136, 2137, 2138, 2139, 2140, 2141, 2142, 2143, 2144],
    &[2177, 2178, 2179, 2180, 2181, 2182, 2183, 2184, 2185, 2186, 2187, 2188],
];

pub const FX_BUSES: u8 = 3;
/// Flags of `fx_slot_code`.
pub const SLOT_COPY: i32 = 256;
pub const SLOT_BYPASSED: i32 = 512;
/// Every FX param id `FxParams::set_id` takes.
pub const FX_PARAM_RANGES: [(u32, u32); 5] = [(270, 287), (1400, 1410), (1420, 1431), (1440, 1484), (2000, 2199)];

pub fn fx_order_id(slot: usize) -> u32 {
    if slot < 11 {
        1400 + slot as u32
    } else {
        2048 + slot as u32 - 11
    }
}

pub fn fx_split_id(m: usize) -> u32 {
    if m < 11 {
        1420 + m as u32
    } else {
        2055 + m as u32 - 11
    }
}

pub fn fx_bypass_id(m: usize) -> u32 {
    2000 + (X2_BYPASS + m) as u32
}

pub fn fx_level_id(m: usize) -> u32 {
    2000 + (X2_LEVEL + m) as u32
}

pub fn fx_bus_id(m: usize) -> u32 {
    2000 + (X2_BUS + m) as u32
}

impl BassSynthEngine {
    /// Processing order: the order slots with repeats dropped, then any module no slot names.
    pub fn fx_rack_order(&self) -> [u8; FX_MODULES] {
        let mut out = [0u8; FX_MODULES];
        let mut seen = [false; FX_MODULES];
        let mut n = 0;
        let slots = (0..FX_MODULES).map(|i| self.get_param(fx_order_id(i)).round());
        for m in slots.chain((0..FX_MODULES).map(|m| m as f32)) {
            let m = m as usize;
            if m < FX_MODULES && !seen[m] {
                seen[m] = true;
                out[n] = m as u8;
                n += 1;
            }
        }
        out
    }

    fn fx_write_order(&mut self, order: &[u8; FX_MODULES]) {
        for (i, &m) in order.iter().enumerate() {
            self.set_param(fx_order_id(i), m as f32);
        }
    }

    pub fn fx_in_rack(&self, m: usize) -> bool {
        m < FX_MODULES && self.get_param(FX_ON_IDS[m]) >= 0.5
    }

    pub fn fx_bus_of(&self, m: usize) -> u8 {
        (self.get_param(fx_bus_id(m)).round().max(0.0) as u8).min(FX_BUSES - 1)
    }

    /// Modules switched on in `bus`, in processing order.
    pub fn fx_rack_visible(&self, bus: u8) -> Vec<u8> {
        let order = self.fx_rack_order();
        order
            .into_iter()
            .filter(|&m| self.fx_in_rack(m as usize) && self.fx_bus_of(m as usize) == bus)
            .collect()
    }

    /// Switches module `m` on at the end of `bus`, unbypassed.
    pub fn fx_rack_add(&mut self, m: usize, bus: u8) {
        if m >= FX_MODULES {
            return;
        }
        let mut order = self.fx_rack_order();
        let i = order.iter().position(|&x| x as usize == m).unwrap_or(0);
        order[i..].rotate_left(1);
        self.fx_write_order(&order);
        self.set_param(fx_bus_id(m), bus.min(FX_BUSES - 1) as f32);
        self.set_param(fx_bypass_id(m), 0.0);
        self.set_param(FX_ON_IDS[m], 1.0);
    }

    pub fn fx_rack_remove(&mut self, m: usize) {
        if m < FX_MODULES {
            self.set_param(FX_ON_IDS[m], 0.0);
        }
    }

    /// Moves module `m` to position `to` of its bus's visible list; other modules keep their slots.
    pub fn fx_rack_move_to(&mut self, m: usize, to: usize) {
        if !self.fx_in_rack(m) {
            return;
        }
        let mut vis = self.fx_rack_visible(self.fx_bus_of(m));
        let Some(from) = vis.iter().position(|&x| x as usize == m) else {
            return;
        };
        let to = to.min(vis.len() - 1);
        let item = vis.remove(from);
        vis.insert(to, item);
        let mut order = self.fx_rack_order();
        let mut k = 0;
        for slot in order.iter_mut() {
            if vis.contains(slot) {
                *slot = vis[k];
                k += 1;
            }
        }
        self.fx_write_order(&order);
    }

    /// Moves module `m` one place up or down its bus; it stays put at either end.
    pub fn fx_rack_step(&mut self, m: usize, down: bool) {
        if !self.fx_in_rack(m) {
            return;
        }
        let vis = self.fx_rack_visible(self.fx_bus_of(m));
        match vis.iter().position(|&x| x as usize == m) {
            Some(i) if down => self.fx_rack_move_to(m, i + 1),
            Some(i) if i > 0 => self.fx_rack_move_to(m, i - 1),
            _ => {}
        }
    }

    /// Bypasses every module of `bus` while any of them runs, else lets them all run.
    pub fn fx_bus_bypass_toggle(&mut self, bus: u8) {
        let vis = self.fx_rack_visible(bus);
        let any_on = vis.iter().any(|&m| self.get_param(fx_bypass_id(m as usize)) < 0.5);
        let copy_on = self
            .fx
            .slots
            .copies
            .iter()
            .any(|c| c.bus == bus && c.params.x2[X2_BYPASS + c.kind as usize] < 0.5);
        let any_on = any_on || copy_on;
        for m in vis {
            self.set_param(fx_bypass_id(m as usize), if any_on { 1.0 } else { 0.0 });
        }
        for c in self.fx.slots.copies.iter_mut().filter(|c| c.bus == bus) {
            c.params.x2[X2_BYPASS + c.kind as usize] = if any_on { 1.0 } else { 0.0 };
        }
    }

    /// Switches every module of `bus` off and removes its copies.
    pub fn fx_bus_clear(&mut self, bus: u8) {
        for m in self.fx_rack_visible(bus) {
            self.fx_rack_remove(m as usize);
        }
        self.fx.slots.copies.retain(|c| c.bus != bus);
    }

    /// Module params, level and splitter back to their empty-rack values.
    pub fn fx_module_init(&mut self, m: usize) {
        if m >= FX_MODULES {
            return;
        }
        let ids = FX_MODULE_PARAMS[m]
            .iter()
            .copied()
            .chain([fx_level_id(m), fx_split_id(m)]);
        for id in ids {
            self.set_param(id, fx_rack_default(id));
        }
    }

    /// Empty rack: every rack-owned param at its default, every module off, no copies.
    pub fn fx_rack_init(&mut self) {
        self.fx_rack_reset_owned();
    }

    /// Slots of `bus` in processing order (primaries switched on in it, then copies where they run).
    pub fn fx_slots(&self, bus: u8) -> Vec<SlotRef> {
        self.fx.slots.bus_list(&self.params.fx_params, bus)
    }

    /// Slot `index` of `bus` for the shell: module kind, + `SLOT_COPY` for a copy, + `SLOT_BYPASSED`; -1 past the end.
    pub fn fx_slot_code(&self, bus: u8, index: usize) -> i32 {
        let Some(&s) = self.fx_slots(bus).get(index) else {
            return -1;
        };
        let mut code = self.fx.slots.kind_of(s) as i32;
        if matches!(s, SlotRef::Copy(_)) {
            code += SLOT_COPY;
        }
        if self.fx.slots.bypassed(&self.params.fx_params, s) {
            code += SLOT_BYPASSED;
        }
        code
    }

    /// Writes the rack params where `p` differs from the current ones.
    fn fx_write_rack(&mut self, p: &FxParams) {
        for id in FX_PARAM_RANGES.iter().flat_map(|&(a, b)| a..=b) {
            if let (Some(v), Some(was)) = (p.get_id(id), self.params.fx_params.get_id(id)) {
                if v.to_bits() != was.to_bits() {
                    self.set_param(id, v);
                }
            }
        }
    }

    /// Add module `kind` to the end of `bus`: switched on when it is not in the rack, else as a copy.
    pub fn fx_slot_add(&mut self, kind: usize, bus: u8) -> bool {
        if kind >= FX_MODULES {
            return false;
        }
        if !self.fx_in_rack(kind) {
            self.fx_rack_add(kind, bus);
            return true;
        }
        let sr = self.sample_rate;
        self.fx.slots.add_copy(&self.params.fx_params, kind as u8, bus, sr)
    }

    /// Whether the add menu offers `kind` (a second one is a copy, which every kind but the convolver allows).
    pub fn fx_slot_can_add(&self, kind: usize) -> bool {
        kind < FX_MODULES
            && (!self.fx_in_rack(kind)
                || (crate::fx::slots::copyable(kind as u8)
                    && self.fx.slots.copies.len() < crate::fx::slots::MAX_COPIES))
    }

    pub fn fx_slot_remove(&mut self, bus: u8, index: usize) -> bool {
        match self.fx_slots(bus).get(index) {
            Some(&SlotRef::Primary(m)) => {
                self.fx_rack_remove(m as usize);
                true
            }
            Some(_) => {
                let p = self.params.fx_params;
                self.fx.slots.remove_copy(&p, bus, index)
            }
            None => false,
        }
    }

    pub fn fx_slot_move(&mut self, bus: u8, from: usize, to: usize) -> bool {
        let mut p = self.params.fx_params;
        let done = self.fx.slots.move_slot(&mut p, bus, from, to);
        self.fx_write_rack(&p);
        done
    }

    /// Moves slot `index` one place up or down its bus; it stays put at either end.
    pub fn fx_slot_step(&mut self, bus: u8, index: usize, down: bool) -> bool {
        let n = self.fx_slots(bus).len();
        match (down, index) {
            (true, i) if i < n.saturating_sub(1) => self.fx_slot_move(bus, i, i + 1),
            (false, i) if i > 0 && i < n => self.fx_slot_move(bus, i, i - 1),
            _ => false,
        }
    }

    /// A copy of slot `index` right after it, with its params but not its modulation.
    pub fn fx_slot_duplicate(&mut self, bus: u8, index: usize) -> bool {
        let (p, sr) = (self.params.fx_params, self.sample_rate);
        self.fx.slots.duplicate(&p, bus, index, sr)
    }

    pub fn fx_slot_set_bus(&mut self, bus: u8, index: usize, to: u8) -> bool {
        let mut p = self.params.fx_params;
        let done = self.fx.slots.set_bus(&mut p, bus, index, to);
        self.fx_write_rack(&p);
        done
    }

    pub fn fx_slot_bypass(&mut self, bus: u8, index: usize) -> bool {
        match self.fx_slots(bus).get(index) {
            Some(&SlotRef::Primary(m)) => {
                let id = fx_bypass_id(m as usize);
                let off = self.get_param(id) >= 0.5;
                self.set_param(id, if off { 0.0 } else { 1.0 });
                true
            }
            Some(_) => {
                let p = self.params.fx_params;
                self.fx.slots.toggle_copy_bypass(&p, bus, index)
            }
            None => false,
        }
    }

    /// Replaces the copies with the ones `data` holds (`SlotRack::to_floats`), unless they are already those.
    pub fn fx_load_copies(&mut self, data: &[f32]) {
        if self.fx.slots.to_floats() == data {
            return;
        }
        let sr = self.sample_rate;
        self.fx.slots.load_floats(data, sr);
    }

    /// Whether the matrix or a sidechain drives module `kind` (its rack params belong to that instance).
    pub fn fx_kind_modulated(&self, kind: u8) -> bool {
        let on = crate::factory_fx::FX_ON_IDS[kind as usize];
        self.fx.sc.active & (1 << kind) != 0
            || self
                .params
                .mod_slots
                .iter()
                .any(|s| s.dest != 0 && (s.dest == on || kind_ids(kind).any(|id| id == s.dest)))
    }

    /// Copy slot `index` becomes the instance the rack params edit (see `FxRack::slot_focus`); the sound
    /// does not change. Refused while the matrix or a sidechain drives the module.
    pub fn fx_slot_focus(&mut self, bus: u8, index: usize) -> bool {
        let Some(&SlotRef::Copy(c)) = self.fx_slots(bus).get(index) else {
            return false;
        };
        if self.fx_kind_modulated(self.fx.slots.copies[c as usize].kind) {
            return false;
        }
        let mut p = self.params.fx_params;
        let done = self.fx.slot_focus(&mut p, bus, index);
        self.fx_write_rack(&p);
        self.snap_knobs();
        done
    }

    /// The module's params back to their empty-rack values, then the preset's.
    pub fn apply_fx_module_preset(&mut self, index: usize) {
        let Some(p) = FX_MODULE_PRESETS.get(index) else { return };
        for &id in FX_MODULE_PARAMS[p.module as usize] {
            self.set_param(id, fx_rack_default(id));
        }
        for &(id, v) in p.params {
            self.set_param(id, v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eng() -> BassSynthEngine {
        let mut e = BassSynthEngine::new(48_000.0);
        e.fx_rack_init();
        e
    }

    fn rack(name: &str) -> usize {
        (0..crate::factory_fx::fx_rack_preset_count())
            .find(|&i| crate::factory_fx::fx_rack_preset(i).unwrap().name == name)
            .unwrap()
    }

    #[test]
    fn a_rack_preset_on_a_bus_leaves_the_other_buses_alone() {
        let mut e = eng();
        e.fx_rack_add(7, 0);
        e.set_param(1456, 0.61);
        e.fx_rack_add(3, 1);
        e.apply_fx_rack_preset_on_bus(rack("Bass Clarity"), 1);
        assert_eq!(e.fx_rack_visible(0), vec![7]);
        assert!((e.get_param(1456) - 0.61).abs() < 1e-6);
        let mut whole = eng();
        whole.apply_fx_rack_preset(rack("Bass Clarity"));
        assert_eq!(whole.fx_rack_visible(0).len(), 2);
        assert_eq!(
            e.fx_rack_visible(1),
            whole.fx_rack_visible(0),
            "the bus is emptied, then gets the preset in its order"
        );
        assert!(e.fx_rack_visible(2).is_empty());
        assert!(e.fx.slots.copies.is_empty());
    }

    #[test]
    fn a_rack_preset_on_a_silent_bus_turns_the_main_send_up() {
        let send = |b: u32| 2000 + (crate::fx::X2_BUS_SEND as u32) + 2 * b;
        let mut e = eng();
        e.apply_fx_rack_preset_on_bus(rack("Bass Clarity"), 1);
        assert_eq!(e.get_param(send(0)), 1.0, "an unfed bus gets the full main send");
        assert_eq!(e.get_param(send(1)), 0.0, "the other bus is left alone");
        e.set_param(send(1), 0.4);
        e.apply_fx_rack_preset_on_bus(rack("Small Room"), 2);
        assert!((e.get_param(send(1)) - 0.4).abs() < 1e-6, "a send already up is kept");
        let mut fed = eng();
        fed.set_param(2310, 0.5);
        fed.apply_fx_rack_preset_on_bus(rack("Bass Clarity"), 1);
        assert_eq!(
            fed.get_param(send(0)),
            0.0,
            "a bus the mixer already feeds keeps its send"
        );
        let mut main = eng();
        main.apply_fx_rack_preset_on_bus(rack("Bass Clarity"), 0);
        assert_eq!((main.get_param(send(0)), main.get_param(send(1))), (0.0, 0.0));
    }

    #[test]
    fn a_rack_preset_module_busy_on_another_bus_comes_in_as_a_copy_with_the_preset_values() {
        let mut e = eng();
        e.fx_rack_add(7, 0);
        e.set_param(1456, 0.61);
        e.apply_fx_rack_preset_on_bus(rack("Small Room"), 2);
        assert_eq!(e.fx_rack_visible(0), vec![7]);
        assert!((e.get_param(1456) - 0.61).abs() < 1e-6);
        assert_eq!(e.fx_slot_code(2, 0), 7 + SLOT_COPY);
        let c = &e.fx.slots.copies[0];
        assert_eq!((c.kind, c.bus), (7, 2));
        assert!((c.params.get_id(1456).unwrap() - 0.25).abs() < 1e-6);
    }

    #[test]
    fn a_multi_bus_rack_preset_lands_whole_on_the_chosen_bus() {
        let mut e = eng();
        e.apply_fx_rack_preset_on_bus(rack("Throw Bus"), 1);
        let mut on = e.fx_rack_visible(1);
        on.sort();
        assert_eq!(on, vec![3, 7, 12]);
        assert!(e.fx_rack_visible(0).is_empty() && e.fx_rack_visible(2).is_empty());
    }

    #[test]
    fn init_follows_fx_rack_default() {
        let e = eng();
        assert_eq!(e.fx_rack_order().to_vec(), crate::fx::DEFAULT_FX_ORDER.to_vec());
        assert!((0..FX_MODULES).all(|m| !e.fx_in_rack(m)));
        assert_eq!(e.get_param(1461), fx_rack_default(1461));
    }

    #[test]
    fn order_drops_repeats_and_appends_missing_modules() {
        let mut e = eng();
        for i in 0..FX_MODULES {
            e.set_param(fx_order_id(i), 3.0);
        }
        let o = e.fx_rack_order();
        assert_eq!(o[0], 3);
        let mut s = o.to_vec();
        s.sort();
        assert_eq!(s, (0..FX_MODULES as u8).collect::<Vec<_>>());
    }

    #[test]
    fn add_puts_the_module_last_on_its_bus_and_move_reorders_it() {
        let mut e = eng();
        e.fx_rack_add(0, 0);
        e.fx_rack_add(7, 0);
        e.fx_rack_add(3, 1);
        e.fx_rack_add(8, 0);
        assert_eq!(e.fx_rack_visible(0), vec![0, 7, 8]);
        assert_eq!(e.fx_rack_visible(1), vec![3]);
        assert_eq!(e.get_param(fx_bypass_id(8)), 0.0);
        e.fx_rack_move_to(8, 0);
        assert_eq!(e.fx_rack_visible(0), vec![8, 0, 7]);
        e.fx_rack_move_to(8, 9);
        assert_eq!(e.fx_rack_visible(0), vec![0, 7, 8]);
        assert_eq!(e.fx_rack_order()[FX_MODULES - 1], 8);
        e.fx_rack_remove(7);
        assert_eq!(e.fx_rack_visible(0), vec![0, 8]);
    }

    #[test]
    fn bus_ops_step_bypass_and_clear_only_their_bus() {
        let mut e = eng();
        e.fx_rack_add(0, 0);
        e.fx_rack_add(7, 0);
        e.fx_rack_add(3, 1);
        e.fx_rack_step(7, false);
        assert_eq!(e.fx_rack_visible(0), vec![7, 0]);
        e.fx_rack_step(7, false);
        e.fx_rack_step(0, true);
        e.fx_rack_step(5, true);
        assert_eq!(e.fx_rack_visible(0), vec![7, 0]);
        e.fx_rack_step(7, true);
        assert_eq!(e.fx_rack_visible(0), vec![0, 7]);

        e.set_param(fx_bypass_id(7), 1.0);
        e.fx_bus_bypass_toggle(0);
        assert_eq!((e.get_param(fx_bypass_id(0)), e.get_param(fx_bypass_id(7))), (1.0, 1.0));
        assert_eq!(e.get_param(fx_bypass_id(3)), 0.0);
        e.fx_bus_bypass_toggle(0);
        assert_eq!((e.get_param(fx_bypass_id(0)), e.get_param(fx_bypass_id(7))), (0.0, 0.0));

        e.fx_bus_clear(0);
        assert!(e.fx_rack_visible(0).is_empty());
        assert_eq!(e.fx_rack_visible(1), vec![3]);
    }

    #[test]
    fn module_init_resets_only_that_module() {
        let mut e = eng();
        e.set_param(1461, -40.0);
        e.set_param(fx_level_id(8), -6.0);
        e.set_param(272, 0.9);
        e.fx_module_init(8);
        assert_eq!(e.get_param(1461), fx_rack_default(1461));
        assert_eq!(e.get_param(fx_level_id(8)), 0.0);
        assert!((e.get_param(272) - 0.9).abs() < 1e-6);
    }

    #[test]
    fn module_params_are_rack_owned_and_presets_stay_in_their_module() {
        for (m, ids) in FX_MODULE_PARAMS.iter().enumerate() {
            for &id in ids.iter() {
                assert!(crate::factory_fx::fx_rack_owned(id), "{m} {id}");
                assert!(
                    FX_MODULE_PARAMS
                        .iter()
                        .enumerate()
                        .all(|(o, l)| o == m || !l.contains(&id)),
                    "{id}"
                );
            }
        }
        for p in FX_MODULE_PRESETS {
            let own = FX_MODULE_PARAMS[p.module as usize];
            assert!(p.params.iter().all(|(id, _)| own.contains(id)), "{}", p.name);
        }
        let mut e = eng();
        let i = FX_MODULE_PRESETS.iter().position(|p| p.name == "Glue 3:1").unwrap();
        e.apply_fx_module_preset(i);
        assert_eq!(e.get_param(1462), 3.0);
    }

    #[test]
    fn every_module_has_factory_presets_with_values_in_range() {
        for m in 0..FX_MODULES as u8 {
            let own: Vec<_> = FX_MODULE_PRESETS.iter().filter(|p| p.module == m).collect();
            assert!(own.len() >= 2, "module {m}");
            for p in own {
                let mut q = crate::fx::FxParams::default();
                for &(id, v) in p.params {
                    assert!(q.set_id(id, v), "{} {id}", p.name);
                    assert_eq!(q.get_id(id), Some(v), "{} {id} out of range", p.name);
                }
            }
        }
        let names: Vec<_> = FX_MODULE_PRESETS.iter().map(|p| (p.module, p.name)).collect();
        for (i, n) in names.iter().enumerate() {
            assert!(!names[..i].contains(n), "{n:?} twice");
        }
    }
}
