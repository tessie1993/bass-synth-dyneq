//! Performance state that is not part of a sound: controller positions, transport and view switches.
//! Patch text never carries these and restoring a snapshot (undo, redo, A/B) leaves them alone.

/// Pitch bend (4), transport (8), analyzer pause (422), keyboard wheel (1512), HOLD (1513), mod wheel (1800),
/// aftertouch (1801).
pub const LIVE_STATE_PARAMS: [u32; 7] = [4, 8, 422, 1512, 1513, 1800, 1801];

pub fn is_live_state(id: u32) -> bool {
    LIVE_STATE_PARAMS.contains(&id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BassSynthEngine;

    #[test]
    fn patch_text_never_carries_live_state() {
        for id in crate::patch::patch_param_ids() {
            assert!(!is_live_state(id), "param {id} is live state but saved in patches");
        }
        let mut e = BassSynthEngine::new(48000.0);
        e.set_param(1800, 0.7);
        e.set_param(1801, 0.4);
        e.set_param(1512, 0.5);
        e.set_param(1513, 1.0);
        e.set_param(422, 1.0);
        let text = e.export_patch();
        for id in LIVE_STATE_PARAMS {
            assert!(!text.lines().any(|l| l.starts_with(&format!("{id}="))), "line for {id}");
        }
    }

    #[test]
    fn patch_import_leaves_live_state_alone() {
        let mut e = BassSynthEngine::new(48000.0);
        e.set_param(1800, 0.7);
        e.set_param(1801, 0.4);
        e.set_param(1512, 0.5);
        e.set_param(1513, 1.0);
        e.set_param(422, 1.0);
        let before: Vec<f32> = LIVE_STATE_PARAMS.iter().map(|&id| e.get_param(id)).collect();
        assert!(e.import_patch("BSP8\n4=7\n8=1\n422=0\n1512=-1\n1513=0\n1800=0\n1801=0\n"));
        let after: Vec<f32> = LIVE_STATE_PARAMS.iter().map(|&id| e.get_param(id)).collect();
        assert_eq!(before, after);
    }

    #[test]
    fn every_live_state_param_is_a_real_param() {
        for id in LIVE_STATE_PARAMS {
            assert!(crate::param_meta::meta(id).is_some(), "param {id}");
        }
    }
}
