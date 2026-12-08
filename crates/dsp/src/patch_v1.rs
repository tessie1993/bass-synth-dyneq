//! Version 1 patch files: a JSON map of every parameter, with 12 matrix slots at ids 300..347
//! (source, destination enum, amount, bipolar).

use crate::live_state::is_live_state;
use crate::modulation::{MOD_SLOT_PARAM_BASE, MOD_SLOT_PARAM_STRIDE};
use crate::{param_meta, BassSynthEngine};

/// Destination enum of version 1 -> parameter id.
pub const V1_MOD_DEST_PARAM: [u32; 20] = [
    0, 106, 114, 116, 126, 134, 146, 182, 183, 192, 193, 272, 4, 402, 502, 532, 562, 568, 592, 593,
];

const V1_MATRIX_FIRST: u32 = 300;
const V1_MATRIX_LAST: u32 = 347;

/// A version 1 parameter in today's ids.
pub fn migrate_v1_param(id: u32, val: f32) -> (u32, f32) {
    if !(V1_MATRIX_FIRST..=V1_MATRIX_LAST).contains(&id) {
        return (id, val);
    }
    let slot = (id - V1_MATRIX_FIRST) / 4;
    let k = (id - V1_MATRIX_FIRST) % 4;
    // a float cast saturates, so a negative or NaN enum reads as 0 (no destination)
    let val = if k == 1 {
        V1_MOD_DEST_PARAM.get(val as usize).copied().unwrap_or(0) as f32
    } else {
        val
    };
    (MOD_SLOT_PARAM_BASE + slot * MOD_SLOT_PARAM_STRIDE + k, val)
}

impl BassSynthEngine {
    /// Applies the parameters of a version 1 file over the current sound. Bipolar rows keep the reach they
    /// had when a bipolar row swept +/-AMOUNT.
    pub fn import_v1_params(&mut self, params: &[(u32, f32)]) {
        let mut sorted: Vec<(u32, f32)> = params.iter().copied().filter(|p| p.1.is_finite()).collect();
        sorted.sort_by_key(|p| p.0);
        let mut migrated: Vec<(u32, f32)> = sorted.iter().map(|&(id, v)| migrate_v1_param(id, v)).collect();
        migrated.sort_by_key(|p| p.0);
        for (id, v) in migrated {
            if !is_live_state(id) && param_meta::meta(id).is_some() {
                self.set_param(id, v);
            }
        }
        self.mod_bipolar_upgrade();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matrix_ids_move_to_the_current_slots() {
        assert_eq!(migrate_v1_param(300, 4.0), (800, 4.0));
        assert_eq!(migrate_v1_param(301, 7.0), (801, 182.0));
        assert_eq!(migrate_v1_param(302, -0.25), (802, -0.25));
        assert_eq!(migrate_v1_param(303, 1.0), (803, 1.0));
        assert_eq!(migrate_v1_param(345, 19.0), (889, 593.0));
        assert_eq!(migrate_v1_param(347, 1.0), (891, 1.0));
        assert_eq!(migrate_v1_param(182, 440.0), (182, 440.0));
        assert_eq!(migrate_v1_param(299, 1.0), (299, 1.0));
        assert_eq!(migrate_v1_param(348, 1.0), (348, 1.0));
    }

    #[test]
    fn every_destination_enum_maps_to_its_param() {
        for (i, &dest) in V1_MOD_DEST_PARAM.iter().enumerate() {
            assert_eq!(migrate_v1_param(301, i as f32).1, dest as f32);
        }
        assert_eq!(migrate_v1_param(301, 20.0).1, 0.0);
        assert_eq!(migrate_v1_param(301, -1.0).1, 0.0);
        assert_eq!(migrate_v1_param(301, 7.9).1, 182.0);
    }

    #[test]
    fn version_1_params_load_over_the_current_sound() {
        let mut e = BassSynthEngine::new(48000.0);
        e.set_param(183, 0.33);
        // slot 0: LFO 1 -> Filter 1 Cutoff, 40 %, unipolar; slot 2: ENV 2 -> OSC A WT Pos, -60 %, bipolar
        let file = [
            (0, 0.5),
            (3, 80.0),
            (182, 1234.0),
            (300, 4.0),
            (301, 7.0),
            (302, 0.4),
            (303, 0.0),
            (308, 2.0),
            (309, 1.0),
            (310, -0.3),
            (311, 1.0),
        ];
        e.import_v1_params(&file);
        assert!((e.get_param(0) - 0.5).abs() < 1e-6);
        assert!((e.get_param(3) - 80.0).abs() < 1e-3);
        assert!((e.get_param(182) - 1234.0).abs() < 0.5);
        assert!(
            (e.get_param(183) - 0.33).abs() < 1e-6,
            "params the file does not carry stay"
        );
        assert_eq!(e.get_param(800), 4.0);
        assert_eq!(e.get_param(801), 182.0);
        assert!((e.get_param(802) - 0.4).abs() < 1e-6);
        assert_eq!(e.get_param(803), 0.0);
        assert_eq!(e.get_param(816), 2.0);
        assert_eq!(e.get_param(817), 106.0);
        assert!(
            (e.get_param(818) + 0.6).abs() < 1e-6,
            "bipolar rows double: {}",
            e.get_param(818)
        );
        assert_eq!(e.get_param(819), 1.0);
    }

    #[test]
    fn version_1_params_skip_live_state_and_unknown_ids() {
        let mut e = BassSynthEngine::new(48000.0);
        e.set_param(1800, 0.25);
        let gain = e.get_param(0);
        e.import_v1_params(&[
            (8, 1.0),
            (4, 12.0),
            (1800, 1.0),
            (299, 1.0),
            (99_999, 1.0),
            (0, f32::NAN),
        ]);
        assert_eq!(e.get_param(8), 0.0);
        assert_eq!(e.get_param(4), 0.0);
        assert_eq!(e.get_param(1800), 0.25);
        assert_eq!(e.get_param(0), gain);
    }

    #[test]
    fn a_current_id_listed_after_its_version_1_twin_wins() {
        let mut e = BassSynthEngine::new(48000.0);
        e.import_v1_params(&[(802, 0.7), (302, 0.2), (303, 0.0)]);
        assert!((e.get_param(802) - 0.7).abs() < 1e-6);
    }
}
