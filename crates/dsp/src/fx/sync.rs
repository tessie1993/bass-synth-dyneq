//! The tempo divisions every synced FX time and rate chooses from, and the indices the delay,
//! the reverb pre-delay and the modulation rates stored before they shared it.

/// Length in beats of each division: 1/64, then triplet, straight and dotted from 1/32 to 1/2,
/// then 1, 2, 4 and 8 bars.
pub const SYNC_BEATS: [f32; 20] = [
    0.0625,
    1.0 / 12.0,
    0.125,
    0.1875,
    1.0 / 6.0,
    0.25,
    0.375,
    1.0 / 3.0,
    0.5,
    0.75,
    2.0 / 3.0,
    1.0,
    1.5,
    4.0 / 3.0,
    2.0,
    3.0,
    4.0,
    8.0,
    16.0,
    32.0,
];

pub const SYNC_LAST: f32 = (SYNC_BEATS.len() - 1) as f32;

/// Beats of the division at stored value `v`.
#[inline(always)]
pub fn sync_beats(v: f32) -> f32 {
    SYNC_BEATS[(v.max(0.0) as usize).min(SYNC_BEATS.len() - 1)]
}

/// Milliseconds of one beat at `bpm`, held to the tempo range the song clock runs in.
#[inline(always)]
pub fn beat_ms(bpm: f32) -> f32 {
    60_000.0 / bpm.clamp(40.0, 240.0)
}

/// Index of 1/8, the default of the delay and the pre-delay, and of 1/2, the default rate.
pub const DIV_EIGHTH: f32 = 8.0;
pub const DIV_HALF: f32 = 14.0;

/// Old delay divisions 1/32 .. 1 bar, old pre-delay divisions 1/64 .. 1/2 and old rate divisions
/// 1/16 .. 4 bars, as indices into `SYNC_BEATS`.
pub const LEGACY_DELAY: [u8; 6] = [2, 5, 8, 11, 14, 16];
pub const LEGACY_PRE_DELAY: [u8; 6] = [0, 2, 5, 8, 11, 14];
pub const LEGACY_RATE: [u8; 7] = [5, 8, 11, 14, 16, 17, 18];

fn remap(table: &[u8], v: f32) -> f32 {
    table[(v.max(0.0).round() as usize).min(table.len() - 1)] as f32
}

/// The shared-table value of division param `id` stored as `v` under its old list, or None when
/// `id` is not a division.
pub fn legacy_division(id: u32, v: f32) -> Option<f32> {
    Some(match id {
        2092 | 2093 => remap(&LEGACY_DELAY, v),
        2151 => remap(&LEGACY_PRE_DELAY, v),
        2153 | 2155 | 2157 => remap(&LEGACY_RATE, v),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_divisions_keep_their_length() {
        let delay = [0.125_f32, 0.25, 0.5, 1.0, 2.0, 4.0];
        let pre = [0.0625_f32, 0.125, 0.25, 0.5, 1.0, 2.0];
        let rate = [0.25_f32, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0];
        for (ids, old) in [
            (&[2092_u32, 2093][..], &delay[..]),
            (&[2151][..], &pre[..]),
            (&[2153, 2155, 2157][..], &rate[..]),
        ] {
            for &id in ids {
                for (i, &b) in old.iter().enumerate() {
                    let v = legacy_division(id, i as f32).unwrap();
                    assert_eq!(sync_beats(v), b, "{id} old index {i}");
                }
            }
        }
        assert_eq!(legacy_division(2094, 1.0), None);
        assert_eq!(sync_beats(DIV_EIGHTH), 0.5);
        assert_eq!(sync_beats(DIV_HALF), 2.0);
    }

    #[test]
    fn the_table_runs_from_a_sixty_fourth_to_eight_bars_with_dotted_and_triplet_notes() {
        assert_eq!(SYNC_BEATS[0], 0.0625);
        assert_eq!(SYNC_BEATS[SYNC_BEATS.len() - 1], 32.0);
        for n in 0..5 {
            let straight = SYNC_BEATS[2 + 3 * n];
            assert!((SYNC_BEATS[1 + 3 * n] - straight * 2.0 / 3.0).abs() < 1e-6);
            assert!((SYNC_BEATS[3 + 3 * n] - straight * 1.5).abs() < 1e-6);
        }
        assert_eq!(sync_beats(-3.0), SYNC_BEATS[0]);
        assert_eq!(sync_beats(99.0), 32.0);
    }

    #[test]
    fn free_rates_reach_twenty_hz_and_a_full_row_keeps_its_old_reach() {
        use crate::fx::*;
        let mut p = FxParams::default();
        p.set_ext(X_CHO + 1, 30.0);
        assert_eq!(p.ext[X_CHO + 1], RATE_MAX_HZ);
        for (id, top) in [(1441_u32, 8.0_f32), (1446, 5.0), (1451, 8.0)] {
            let s = fx_mod_spec(id).unwrap();
            assert_eq!(s.max, RATE_MAX_HZ);
            let mut q = FxParams::default();
            *q.mod_target(id).unwrap() = s.min;
            q.apply_mod(id, &s, 1.0);
            let v = *q.mod_target(id).unwrap();
            assert!((v - top).abs() < 1e-3 * top, "{id}: {v}");
            *q.mod_target(id).unwrap() = 10.0;
            q.apply_mod(id, &s, 1.0);
            assert!((*q.mod_target(id).unwrap() - RATE_MAX_HZ).abs() < 1e-3);
        }
    }
}
