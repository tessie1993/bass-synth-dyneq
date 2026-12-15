//! Text patch format owned by the engine: the `BSP8` header, then one `id=value` line per parameter,
//! LFO graph (`L`), matrix curve (`M`), key curve (`K`) and asset (`A`, see `asset_ref`) lines.

use crate::BassSynthEngine;

/// The only version that loads; text with any other header is not a patch.
pub const PATCH_MAGIC: &str = "BSP8";

const PARAM_RANGES: [(u32, u32); 60] = [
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
    (1803, 1818),
    (1820, 1851),
    // the clip slot before the clip's values, so a slot change does not take them along
    (1514, 1517),
    (1900, 1999),
    (7000, 7963),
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
    (5000, 5000),
    (5010, 5021),
    (5100, 5163),
    (5200, 5263),
    (5026, 5028),
    (5300, 5363),
    (5400, 5463),
    (crate::envelope::EXTRA_PARAM_BASE, crate::envelope::EXTRA_PARAM_END),
    (crate::multisample::PARAM_BASE, crate::multisample::PARAM_END),
    (crate::osc_opts::OPT_BASE, crate::osc_opts::OPT_END),
    (SX, SX + SX_N),
    (SX + SX_STRIDE, SX + SX_STRIDE + SX_N),
    (SX + 2 * SX_STRIDE, SX + 2 * SX_STRIDE + SX_N),
    (8000, 8003),
    (8010, 8038),
    (8050, 8058),
    (8100, 8106),
    (8108, 8179),
];

const SX: u32 = crate::sample_play::PARAM_BASE;
const SX_STRIDE: u32 = crate::sample_play::PARAM_STRIDE;
const SX_N: u32 = crate::sample_play::PARAMS - 1;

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
        for (i, l) in self.params.lfo_params.iter().enumerate() {
            if l.graph_on {
                let _ = writeln!(out, "L{}={}", i, l.graph.to_text());
            }
        }
        for line in self.fx.slots.to_lines() {
            let _ = writeln!(out, "{line}");
        }
        if let Some(line) = self.conv_patch_line() {
            let _ = writeln!(out, "{line}");
        }
        for (i, pair) in self.mod_curves.iter().enumerate() {
            for (tag, c) in ['C', 'A'].into_iter().zip(pair) {
                if *c != crate::matrix::ModCurve::default() {
                    let _ = writeln!(out, "M{}{}={}", tag, i, c.to_text());
                }
            }
        }
        self.key_curves.write_lines(&mut out);
        if let Some(line) = self.wt_doc_line() {
            let _ = writeln!(out, "{line}");
        }
        self.write_asset_lines(&mut out);
        out
    }

    /// Returns false (leaving the engine untouched) when the text is not a patch.
    pub fn import_patch(&mut self, text: &str) -> bool {
        if !is_patch_text(text) {
            return false;
        }
        self.all_notes_off();
        self.reset_audit_additions();
        self.reset_mixer_additions();
        self.reset_companion();
        self.reset_lfo_graphs();
        self.params.fx_params.reset_x2();
        self.params.fx_params.x2[crate::fx::X2_FX_REV] = 0.0;
        self.fx.slots.clear();
        self.params.sc = crate::sidechain::sc_defaults();
        self.fx.sc.load(&self.params.sc);
        self.conv_patch_reset();
        self.params.arp_params.lane = crate::arp::ArpLane::default();
        self.params.arp_params.pat = crate::arp::ArpPattern::default();
        (self.params.arp_params.key_lo, self.params.arp_params.key_hi) = (0, 127);
        (self.params.arp_params.vel_lo, self.params.arp_params.vel_hi) = (1, 127);
        self.params.clip_params.offset_quant = crate::clip::ClipParams::default().offset_quant;
        self.params.clip_pattern.clear_lanes();
        // a patch from before 16-bar clips has lines for the first 60 notes only
        self.params.clip_pattern.notes[crate::seqbank::CLIP_NOTE_FIRST..].fill(crate::clip::ClipNote::default());
        self.params.osc_coarse_st = [0.0; 3];
        for o in &mut self.params.osc_params {
            o.wt_smooth = false;
            o.sync_var = 0.0;
            o.ms = crate::multisample::MsParams::default();
        }
        let mut asset_lines: Vec<(String, String)> = Vec::new();
        if !self.mod_locked {
            for slot in &mut self.params.mod_slots[32..] {
                *slot = crate::modulation::ModSlot::default();
            }
        }
        let mut legacy_sidechain = 0u32;
        let mut stored_mixes = 0u16;
        let mut stored_divs: [(u32, f32); 6] = [(0, 0.0); 6];
        let mut n_divs = 0;
        let mut reference_seq = false;
        let mut lfo_hz = [0.0_f32; crate::modulation::NUM_LFOS];
        let mut loop_x = [1.0_f32; crate::modulation::NUM_LFOS];
        let mut loop_pt_seen = 0u32;
        for line in text.lines().skip(1) {
            let Some((k, v)) = line.split_once('=') else { continue };
            if k.trim() == "IR" {
                self.conv_patch_read(v);
                continue;
            }
            if k.trim() == crate::wt_doc::LINE_KEY {
                self.set_wt_doc(v);
                continue;
            }
            if k.trim().starts_with(crate::fx::slots::LINE_PREFIX) {
                let sr = self.sample_rate;
                self.fx.slots.push_line(v, sr);
                continue;
            }
            if let Some(slot) = k.trim().strip_prefix(crate::asset_ref::LINE_PREFIX) {
                asset_lines.push((slot.to_string(), v.to_string()));
                continue;
            }
            if let Some(kc) = k.trim().strip_prefix('K') {
                self.key_curves.read_line(kc, v);
                continue;
            }
            if let Some(m) = k.trim().strip_prefix('M') {
                self.import_mod_curve_line(m, v);
                continue;
            }
            if let Some(lfo) = k.trim().strip_prefix('L') {
                if let (Ok(i), Some(g)) = (lfo.parse::<usize>(), crate::modulation::LfoGraph::from_text(v)) {
                    if let Some(l) = self.params.lfo_params.get_mut(i) {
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
            // a loopback x without a loop point lands on a point once the graphs are in
            if (1700..=1779).contains(&id) && (id - 1700) % 8 == 2 {
                loop_x[((id - 1700) / 8) as usize] = val;
                continue;
            }
            if (3720..=3759).contains(&id) && id % 4 == 3 {
                loop_pt_seen |= 1 << ((id - 3720) / 4);
            }
            if let Some(m) = crate::fx::mix::legacy_mix_module(id) {
                stored_mixes |= 1 << m;
            }
            if crate::fx::sync::legacy_division(id, val).is_some() && n_divs < stored_divs.len() {
                stored_divs[n_divs] = (id, val);
                n_divs += 1;
            }
            if id != 8 && PARAM_RANGES.iter().any(|&(a, b)| (a..=b).contains(&id)) {
                self.set_param(id, val);
                reference_seq |= (1900..=1999).contains(&id);
            }
        }
        if !reference_seq {
            self.apply_legacy_seq();
        }
        for (l, p) in self.params.lfo_params.iter_mut().enumerate() {
            if loop_pt_seen & (1 << l) == 0 && loop_x[l].is_finite() {
                p.set_loop_x(loop_x[l]);
            }
        }
        // The Hz knob stops at 100: faster saved rates move onto x10
        for (l, &hz) in self.params.lfo_params.iter_mut().zip(&lfo_hz) {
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
        for (bi, band) in self.params.eq.bands.iter_mut().enumerate() {
            if legacy_sidechain & (1 << bi) != 0 {
                band.dynamics.input_tap = true;
            }
        }
        self.eq_load();
        // Older patches hold their mixes in the old laws and their divisions as indices of the old lists
        let rev = self.params.fx_params.x2[crate::fx::X2_FX_REV];
        if rev < 1.0 {
            self.params.fx_params.upgrade_mix_law(stored_mixes);
        }
        if rev < 2.0 {
            for &(id, v) in &stored_divs[..n_divs] {
                if let Some(nv) = crate::fx::sync::legacy_division(id, v) {
                    self.set_param(id, nv);
                }
            }
        }
        if rev < 3.0 {
            self.upgrade_bus_law();
        }
        self.params.fx_params.x2[crate::fx::X2_FX_REV] = crate::fx::FX_REV;
        if self.params.fx_params.x2[crate::fx::X2_CONV_REV] < 1.0 {
            self.params.fx_params.reset_conv();
        }
        self.apply_asset_lines(&asset_lines);
        self.mix_routes_settle();
        self.eq.reset();
        self.fx.reset();
        self.eq.refresh_eq_curves();
        true
    }
}

impl BassSynthEngine {
    /// Before revision 3 the mixer busses skipped the bus racks and only the MAIN send fed them, after
    /// the MAIN rack at the rack's own level. Keeps such patches sounding as they did where it can.
    fn upgrade_bus_law(&mut self) {
        use crate::fx::{FX_MODULES, X2_BUS, X2_BUS_BYPASS, X2_BUS_LEVEL, X2_BUS_SEND};
        for b in 0..2 {
            let x2 = &self.params.fx_params.x2;
            let fed = self.params.mix.send.iter().any(|s| s[b] > 0.0);
            let main = x2[X2_BUS_SEND + 2 * b] > 1e-4;
            let racked = (0..FX_MODULES).any(|m| x2[X2_BUS + m] as usize == b + 1);
            if fed && !main {
                if racked {
                    self.set_param(2000 + (X2_BUS_BYPASS + 1 + b) as u32, 1.0);
                }
                self.set_param(2000 + (X2_BUS_LEVEL + 2 * b) as u32, 0.0);
            } else if main && !fed {
                self.set_param(crate::mixer::MIX_PARAM_BASE + 40 + b as u32, 0.0);
                self.set_param(
                    crate::mixer::MIX_PARAM_BASE + 42 + b as u32,
                    crate::mixer::OUT_MAIN as f32,
                );
            }
        }
    }
}

/// Whether `text` opens with the patch header.
pub fn is_patch_text(text: &str) -> bool {
    text.lines().next().is_some_and(|m| m.trim() == PATCH_MAGIC)
}

#[cfg(test)]
mod header_tests {
    use super::*;

    #[test]
    fn only_the_current_patch_version_is_recognised() {
        assert!(is_patch_text("BSP8"));
        assert!(is_patch_text("BSP8\n0=0.5\n"));
        assert!(is_patch_text("  BSP8 \r\n0=1\r\n"));
        assert!(crate::BassSynthEngine::new(48000.0).import_patch("BSP8\n0=0.5\n"));
        for bad in [
            "",
            "BSP1\n0=0.5\n",
            "BSP2\n0=0.5\n",
            "BSP3\n0=0.5\n",
            "BSP4\n0=0.5\n",
            "BSP5\n0=0.5\n",
            "BSP6\n0=0.5\n",
            "BSP7\n0=0.5\n",
            "BSP9\n",
            "BSP\n",
            "BSP80\n",
            "{\"patch\":\"BSP8\"}",
            "\nBSP8\n",
            "bsp8\n",
        ] {
            assert!(!is_patch_text(bad), "{bad:?}");
            let mut e = crate::BassSynthEngine::new(48000.0);
            e.set_param(0, 0.25);
            assert!(!e.import_patch(bad), "{bad:?}");
            assert_eq!(e.get_param(0), 0.25, "{bad:?} leaves the engine alone");
        }
    }
}

#[cfg(test)]
mod clip_note_tests {
    use crate::clip::ClipNote;
    use crate::seqbank::clip_note_param;
    use crate::BassSynthEngine;

    #[test]
    fn sixteen_bar_notes_round_trip_and_an_old_patch_clears_them() {
        let mut e = BassSynthEngine::new(48000.0);
        e.set_param(1930, 256.0);
        e.set_param(clip_note_param(3), ClipNote::at(140, 8, 50, 0.5).pack());
        e.set_param(clip_note_param(700), ClipNote::at(500, 4, 62, 1.0).pack());
        let text = e.export_patch();
        let mut other = BassSynthEngine::new(48000.0);
        assert!(other.import_patch(&text));
        assert_eq!(other.get_param(1930), 256.0);
        assert_eq!(other.params.clip_pattern.notes[3], e.params.clip_pattern.notes[3]);
        assert_eq!(other.params.clip_pattern.notes[700], ClipNote::at(500, 4, 62, 1.0));
        // a patch saved before clips held 1024 notes has lines up to note 60
        let old: String = text
            .lines()
            .filter(|l| {
                l.split('=')
                    .next()
                    .and_then(|id| id.parse::<u32>().ok())
                    .map_or(true, |id| id < 7000)
            })
            .map(|l| {
                format!(
                    "{l}
"
                )
            })
            .collect();
        assert!(other.import_patch(&old));
        assert_eq!(other.params.clip_pattern.notes[3], e.params.clip_pattern.notes[3]);
        assert_eq!(
            other.params.clip_pattern.notes[700].len, 0,
            "notes past 60 are not left over from the last patch"
        );
    }
}
