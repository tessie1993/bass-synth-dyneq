//! Macro lanes of the clip slots for the CLIP page: points, edits, recorded knob moves and the drawn curve.
//! Edits go to the active slot in the banks; the page applies the slot to the engine afterwards.

use crate::clips::SeqHost;
use bass_synth_dsp::clip::{lane_value, LanePoint, LANE_VALUE_MAX};
use bass_synth_dsp::seqbank::SLOTS;

fn slot_of(slot: u32) -> usize {
    (slot as usize).min(SLOTS - 1)
}

fn lane_of(lane: u32) -> u8 {
    lane.min(255) as u8
}

/// Readout of a lane point value 0..=127: percent of the macro's travel.
pub(crate) fn lane_value_text(v: f32) -> String {
    format!(
        "{}%",
        (v.clamp(0.0, LANE_VALUE_MAX as f32) / LANE_VALUE_MAX as f32 * 100.0).round() as i32
    )
}

/// Points of macro lane `lane` (0 = MACRO 1) of clip slot `slot` as nums [tick 1/32, value 0..127]*n; returns n.
#[no_mangle]
pub unsafe extern "C" fn seq_clip_lane_points(h: *mut SeqHost, slot: u32, lane: u32) -> u32 {
    let h = &mut *h;
    let pts = h.banks.clip.slots[slot_of(slot)].lane_points(lane_of(lane));
    h.put_nums(pts.iter().flat_map(|p| [p.tick as f64, p.value as f64])) / 2
}

/// Lanes of clip slot `slot` that hold points, bit k for MACRO k + 1.
#[no_mangle]
pub unsafe extern "C" fn seq_clip_lanes_used(h: *mut SeqHost, slot: u32) -> u32 {
    let h = &*h;
    h.banks.clip.slots[slot_of(slot)]
        .lanes
        .iter()
        .fold(0, |m, p| m | 1u32 << p.lane.min(31))
}

/// Replaces macro lane `lane` of the active clip slot with nums [tick, value]*n. Returns 1, or 0 when the
/// slot's lanes would hold more than 64 points (nothing changes).
#[no_mangle]
pub unsafe extern "C" fn seq_clip_lane_set(h: *mut SeqHost, lane: u32, n: u32) -> u32 {
    let h = &mut *h;
    let pts: Vec<(i32, i32)> = h
        .nums
        .chunks_exact(2)
        .take(n as usize)
        .map(|q| (q[0].round() as i32, q[1].round() as i32))
        .collect();
    h.banks.set_lane(lane_of(lane), &pts) as u32
}

/// A macro knob move recorded into lane `lane` of the active clip at 1/32 tick `tick`, `value` 0..1 of the
/// knob. Returns 0 when the slot's lanes are full.
#[no_mangle]
pub unsafe extern "C" fn seq_clip_lane_record(h: *mut SeqHost, lane: u32, tick: f32, value: f32) -> u32 {
    let h = &mut *h;
    let v = (value.clamp(0.0, 1.0) * LANE_VALUE_MAX as f32).round() as i32;
    h.banks.record_lane(lane_of(lane), tick.round() as i32, v) as u32
}

/// Lane `lane` of clip slot `slot` as drawn over the clip: `n` values 0..1 at even steps from the clip start
/// to its end, all -1 when the lane has no points. res[0] = the clip length in 1/32 ticks.
#[no_mangle]
pub unsafe extern "C" fn seq_clip_lane_curve(h: *mut SeqHost, slot: u32, lane: u32, n: u32) -> u32 {
    let h = &mut *h;
    let c = &h.banks.clip.slots[slot_of(slot)];
    let len_t = c.length16() as f32 * 2.0;
    let pts: Vec<LanePoint> = c.lanes.clone();
    let lane = lane_of(lane);
    let n = n.clamp(1, 4096);
    let vals: Vec<f64> = (0..n)
        .map(|i| lane_value(&pts, lane, len_t * i as f32 / n as f32).map_or(-1.0, |v| v as f64))
        .collect();
    h.res[0] = len_t as f64;
    h.put_nums(vals)
}

/// Readout of lane point value `v` (0..127).
#[no_mangle]
pub unsafe extern "C" fn seq_clip_lane_value_text(h: *mut SeqHost, v: f32) -> u32 {
    let h = &mut *h;
    h.put_text(&lane_value_text(v))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clips::{seq_bank_load, seq_host_create, seq_host_destroy, seq_nums_reserve, seq_slot_pairs};
    use bass_synth_dsp::seqbank::CLIP_LANE_BASE;

    #[test]
    fn lanes_edit_record_and_draw() {
        unsafe {
            let h = seq_host_create();
            seq_bank_load(h, 1, 2, 0);
            let p = seq_nums_reserve(h, 4);
            for (k, v) in [0.0, 0.0, 16.0, 127.0].iter().enumerate() {
                *p.add(k) = *v;
            }
            assert_eq!(seq_clip_lane_set(h, 2, 2), 1);
            assert_eq!(seq_clip_lane_points(h, 0, 2), 2);
            assert_eq!(seq_clip_lanes_used(h, 0), 1 << 2);
            assert_eq!(seq_clip_lane_record(h, 2, 8.0, 1.0), 1);
            assert_eq!(seq_clip_lane_points(h, 0, 2), 3);
            let hs = &*h;
            assert_eq!(hs.nums[..6], [0.0, 0.0, 8.0, 127.0, 16.0, 127.0]);
            assert_eq!(seq_clip_lane_curve(h, 0, 2, 4), 4);
            let hs = &*h;
            assert_eq!(hs.res[0], 32.0, "an Init slot is one bar");
            assert_eq!(hs.nums[..4], [0.0, 1.0, 1.0, 1.0]);
            assert_eq!(seq_clip_lane_curve(h, 0, 5, 3), 3);
            let hs = &*h;
            assert_eq!(hs.nums[..3], [-1.0, -1.0, -1.0]);
            let n = seq_slot_pairs(h, 1) as usize;
            let hs = &*h;
            let lane0 = hs
                .nums
                .chunks_exact(2)
                .take(n)
                .find(|q| q[0] == CLIP_LANE_BASE as f64)
                .map(|q| q[1] as f32);
            assert_eq!(lane0, Some(LanePoint::new(0, 2, 0).pack()));
            assert_eq!(lane_value_text(63.5), "50%");
            seq_host_destroy(h);
        }
    }
}
