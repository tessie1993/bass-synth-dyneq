//! Text patch format owned by the engine: `BSP1` header, then one `id=value` line per parameter.

use crate::BassSynthEngine;

/// BSP8: LFO RATE rows move the knob (older: octaves). BSP7: a bipolar matrix row sweeps +/-AMOUNT/2
/// (older: +/-AMOUNT). BSP6: Serum 2 envelopes.
pub const PATCH_MAGIC: &str = "BSP8";
const PATCH_MAGIC_V7: &str = "BSP7";
const PATCH_MAGIC_V6: &str = "BSP6";
const PATCH_MAGIC_V5: &str = "BSP5";
const PATCH_MAGIC_V4: &str = "BSP4";
const PATCH_MAGIC_V3: &str = "BSP3";
const PATCH_MAGIC_V1: &str = "BSP1";
const PATCH_MAGIC_V2: &str = "BSP2";

const PARAM_RANGES: [(u32, u32); 41] = [
    (0, 3),
    (5, 5),
    (9, 19),
    (100, 165),
    (170, 177),
    (180, 189),
    (190, 199),
    (200, 269),
    (270, 287),
    (290, 297),
    (400, 421),
    (500, 751),
    (800, 1055),
    (1100, 1159),
    (1200, 1399),
    (1400, 1410),
    (1420, 1431),
    (1440, 1484),
    (1500, 1506),
    (1510, 1511),
    (1600, 1664),
    (1700, 1779),
    (1780, 1799),
    (1803, 1812),
    (1820, 1851),
    (1900, 1999),
    (2000, 2199),
    (2200, 2235),
    (2300, 2345),
    (2360, 2391),
    (2400, 2404),
    (2500, 2559),
    (2410, 2421),
    (2600, 2823),
    (1852, 1852),
    (3000, 3319),
    (3500, 3535),
    (3700, 3702),
    (3710, 3711),
    (3720, 3759),
    (crate::envelope::EXTRA_PARAM_BASE, crate::envelope::EXTRA_PARAM_END),
];

pub fn patch_param_ids() -> impl Iterator<Item = u32> {
    PARAM_RANGES.iter().flat_map(|&(a, b)| a..=b)
}

impl BassSynthEngine {
    pub fn export_patch(&self) -> String {
        use std::fmt::Write;
        let mut out = String::with_capacity(16384);
        out.push_str(PATCH_MAGIC);
        out.push('\n');
        for id in patch_param_ids() {
            let _ = writeln!(out, "{}={}", id, self.get_param(id));
        }
        for (i, l) in self.lfo_params.iter().enumerate() {
            if l.graph_on {
                let _ = writeln!(out, "L{}={}", i, l.graph.to_text());
            }
        }
        for (i, pair) in self.mod_curves.iter().enumerate() {
            for (tag, c) in ['C', 'A'].into_iter().zip(pair) {
                if *c != crate::matrix::ModCurve::default() {
                    let _ = writeln!(out, "M{}{}={}", tag, i, c.to_text());
                }
            }
        }
        out
    }

    /// Keeps the reach of bipolar rows saved before BSP7 (+/-AMOUNT) now that a bipolar row sweeps +/-AMOUNT/2.
    pub fn mod_bipolar_upgrade(&mut self) {
        if self.mod_locked {
            return;
        }
        for slot in self.mod_slots.iter_mut().filter(|s| s.bipolar) {
            slot.amount = (slot.amount * 2.0).clamp(-1.0, 1.0);
        }
    }

    /// Pre-BSP8 RATE rows moved octaves: each becomes the knob offset that reaches the same rate at full source.
    fn lfo_rate_rows_upgrade(&mut self) {
        if self.mod_locked {
            return;
        }
        for slot in &mut self.mod_slots {
            if matches!(slot.dest, 230..=269 | 1100..=1159) && slot.dest % 10 == 3 {
                let (l, _) = crate::lfo_field(slot.dest);
                let reach = if slot.bipolar { 0.5 } else { 1.0 };
                slot.amount = crate::modulation::lfo_rate_amount_from_oct(&self.lfo_params[l], slot.amount, reach);
            }
        }
    }

    /// Returns false (leaving the engine untouched) when the text is not a patch.
    pub fn import_patch(&mut self, text: &str) -> bool {
        let mut lines = text.lines();
        let magic = lines.next().map(str::trim);
        let v1 = magic == Some(PATCH_MAGIC_V1);
        let legacy = v1 || magic == Some(PATCH_MAGIC_V2);
        let v3 = magic == Some(PATCH_MAGIC_V3);
        let current = magic == Some(PATCH_MAGIC);
        let pre_v7 = !current && magic != Some(PATCH_MAGIC_V7);
        let pre_serum_env = pre_v7 && magic != Some(PATCH_MAGIC_V6);
        if !is_patch_text(text) {
            return false;
        }
        self.all_notes_off();
        if legacy {
            self.reset_reference2_additions();
        }
        self.reset_audit_additions();
        self.reset_mixer_additions();
        self.reset_lfo_graphs();
        self.fx_params.reset_x2();
        self.fx.sc.reset_params();
        self.arp_params.lane = crate::arp::ArpLane::default();
        self.osc_coarse_st = [0.0; 3];
        if !self.mod_locked {
            for slot in &mut self.mod_slots[32..] {
                *slot = crate::modulation::ModSlot::default();
            }
        }
        let mut legacy_sidechain = 0u32;
        let mut reference_seq = false;
        let mut amount_seen = 0u64;
        let mut lfo_hz = [0.0_f32; crate::modulation::NUM_LFOS];
        let mut loop_x = [1.0_f32; crate::modulation::NUM_LFOS];
        let mut loop_pt_seen = 0u32;
        let mut old_envs = crate::envelope::LegacyEnvs::factory_init();
        for line in lines {
            let Some((k, v)) = line.split_once('=') else { continue };
            if let Some(m) = k.trim().strip_prefix('M') {
                self.import_mod_curve_line(m, v);
                continue;
            }
            if let Some(lfo) = k.trim().strip_prefix('L') {
                if let (Ok(i), Some(g)) = (lfo.parse::<usize>(), crate::modulation::LfoGraph::from_text(v)) {
                    if let Some(l) = self.lfo_params.get_mut(i) {
                        l.graph = g;
                        l.graph_on = true;
                    }
                }
                continue;
            }
            let (Ok(id), Ok(val)) = (k.trim().parse::<u32>(), v.trim().parse::<f32>()) else {
                continue;
            };
            if (500..=709).contains(&id) && (id - 500) % 30 == 19 && val >= 0.5 {
                legacy_sidechain |= 1 << ((id - 500) / 30);
            }
            if matches!(id, 230..=269 | 1100..=1159) && id % 10 == 3 {
                lfo_hz[if id < 1100 {
                    (id - 230) / 10
                } else {
                    4 + (id - 1100) / 10
                } as usize] = val;
            }
            if pre_serum_env && old_envs.take(id, val) {
                continue;
            }
            // the loopback x of older patches lands on a point once the graphs are in
            if (1700..=1779).contains(&id) && (id - 1700) % 8 == 2 {
                loop_x[((id - 1700) / 8) as usize] = val;
                continue;
            }
            if (3720..=3759).contains(&id) && id % 4 == 3 {
                loop_pt_seen |= 1 << ((id - 3720) / 4);
            }
            if id != 8 && PARAM_RANGES.iter().any(|&(a, b)| (a..=b).contains(&id)) {
                self.set_param(id, val);
                reference_seq |= (1900..=1999).contains(&id);
                if (800..=1055).contains(&id) && (id - 800) % 8 == 2 {
                    amount_seen |= 1 << ((id - 800) / 8);
                }
                if (3000..=3255).contains(&id) && (id - 3000) % 8 == 2 {
                    amount_seen |= 1 << (32 + (id - 3000) / 8);
                }
            }
        }
        if pre_serum_env {
            old_envs.apply(&mut self.env_params, self.mono_mode);
        }
        if !reference_seq {
            self.apply_legacy_seq();
        }
        for (l, p) in self.lfo_params.iter_mut().enumerate() {
            if loop_pt_seen & (1 << l) == 0 && loop_x[l].is_finite() {
                p.set_loop_x(loop_x[l]);
            }
        }
        // The Hz knob stops at 100: faster saved rates move onto x10
        for (l, &hz) in self.lfo_params.iter_mut().zip(&lfo_hz) {
            if hz > crate::modulation::LFO_KNOB_MAX_HZ {
                if l.rate_opts & 4 == 0 {
                    l.rate_hz = hz / 10.0;
                    l.rate_opts |= 4;
                } else {
                    l.rate_hz = crate::modulation::LFO_KNOB_MAX_HZ;
                }
            }
        }
        // The external sidechain source is gone: those bands key from the EQ input instead.
        for (bi, band) in self.eq.params.bands.iter_mut().enumerate() {
            if legacy_sidechain & (1 << bi) != 0 {
                band.dynamics.input_tap = true;
            }
        }
        if v1 {
            self.legato = true;
            for slot in &mut self.mod_slots {
                slot.amount *= crate::modulation::legacy_amount_scale(slot.dest);
            }
        }
        if legacy || v3 {
            for (i, slot) in self.mod_slots.iter_mut().enumerate() {
                if amount_seen & (1 << i) == 0 {
                    continue;
                }
                slot.amount = (slot.amount * crate::modulation::v3_amount_scale(slot.dest)).clamp(-1.0, 1.0);
            }
        }
        // Rows on envelope fields get the old law's reach in the current convention in one step (bipolar
        // rows included); every other bipolar row before BSP7 doubles its depth.
        let env_rows = if pre_serum_env && !self.mod_locked {
            crate::envelope::migrate_legacy_mods(&mut self.mod_slots, &self.env_params, true)
        } else {
            0
        };
        if pre_v7 && !self.mod_locked {
            for (i, slot) in self.mod_slots.iter_mut().enumerate() {
                if slot.bipolar && env_rows & (1 << i) == 0 {
                    slot.amount = (slot.amount * 2.0).clamp(-1.0, 1.0);
                }
            }
        }
        if !current {
            self.lfo_rate_rows_upgrade();
        }
        if legacy {
            // Glide was a time constant and BLEND was the side level with the center at full.
            self.glide_ms = (self.glide_ms * crate::LEGACY_GLIDE_SCALE).min(crate::MAX_GLIDE_MS);
            for o in &mut self.osc_params {
                o.blend = o.blend.clamp(0.1, 1.0) * 0.75;
            }
        }
        self.eq.reset();
        self.fx.reset();
        self.eq.refresh_eq_curves();
        true
    }
}

const PATCH_MAGICS: [&str; 8] = [
    PATCH_MAGIC_V1,
    PATCH_MAGIC_V2,
    PATCH_MAGIC_V3,
    PATCH_MAGIC_V4,
    PATCH_MAGIC_V5,
    PATCH_MAGIC_V6,
    PATCH_MAGIC_V7,
    PATCH_MAGIC,
];

/// Whether `text` opens with the header of any patch text version.
pub fn is_patch_text(text: &str) -> bool {
    text.lines().next().is_some_and(|m| PATCH_MAGICS.contains(&m.trim()))
}

#[cfg(test)]
mod header_tests {
    use super::*;

    #[test]
    fn every_patch_version_is_recognised() {
        for v in 1..=8 {
            assert!(is_patch_text(&format!("BSP{v}\n0=0.5\n")), "BSP{v}");
            assert!(
                crate::BassSynthEngine::new(48000.0).import_patch(&format!("BSP{v}\n0=0.5\n")),
                "BSP{v}"
            );
        }
        assert!(is_patch_text("BSP8"));
        assert!(is_patch_text("  BSP8 \r\n0=1\r\n"));
        for bad in [
            "",
            "BSP9\n",
            "BSP\n",
            "BSP80\n",
            "{\"patch\":\"BSP8\"}",
            "\nBSP8\n",
            "bsp8\n",
        ] {
            assert!(!is_patch_text(bad), "{bad:?}");
            assert!(!crate::BassSynthEngine::new(48000.0).import_patch(bad), "{bad:?}");
        }
    }
}
