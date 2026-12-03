//! Text patch format owned by the engine: `BSP1` header, then one `id=value` line per parameter.

use crate::BassSynthEngine;

pub const PATCH_MAGIC: &str = "BSP1";

const PARAM_RANGES: [(u32, u32); 12] = [
    (0, 3),
    (5, 7),
    (9, 13),
    (100, 165),
    (170, 175),
    (180, 187),
    (190, 197),
    (200, 269),
    (270, 287),
    (400, 421),
    (500, 751),
    (800, 1055),
];

pub fn patch_param_ids() -> impl Iterator<Item = u32> {
    PARAM_RANGES.iter().flat_map(|&(a, b)| a..=b)
}

impl BassSynthEngine {
    pub fn export_patch(&self) -> String {
        use std::fmt::Write;
        let mut out = String::with_capacity(8192);
        out.push_str(PATCH_MAGIC);
        out.push('\n');
        for id in patch_param_ids() {
            let _ = writeln!(out, "{}={}", id, self.get_param(id));
        }
        out
    }

    /// Returns false (leaving the engine untouched) when the text is not a patch.
    pub fn import_patch(&mut self, text: &str) -> bool {
        let mut lines = text.lines();
        if lines.next().map(str::trim) != Some(PATCH_MAGIC) {
            return false;
        }
        self.all_notes_off();
        for line in lines {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (Ok(id), Ok(val)) = (k.trim().parse::<u32>(), v.trim().parse::<f32>()) else { continue };
            if PARAM_RANGES.iter().any(|&(a, b)| (a..=b).contains(&id)) {
                self.set_param(id, val);
            }
        }
        self.eq.reset();
        self.fx.reset();
        self.eq.refresh_eq_curves();
        true
    }
}
