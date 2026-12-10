//! Recording into the selected clip slot: the record controls of the clip page and the engine's recorder
//! (`bass_synth_dsp::clip_rec`).

use crate::clips::SeqHost;
use crate::WasmHost;

/// A record control pressed, or the per-frame sync (`CLIP_REC_OP`) with the engine's phase from the
/// telemetry (`clipRec`). The record grid is the piano roll's snap. Returns the `CLIP_REC_FX` flags; the
/// engine command for `engine_clip_rec` is in nums, res[0] its length.
#[no_mangle]
pub unsafe extern "C" fn seq_rec_op(h: *mut SeqHost, op: u32, phase: f32) -> u32 {
    let h = &mut *h;
    let grid = h.roll.grid();
    let phase = if phase.is_finite() {
        phase.clamp(0.0, 2.0) as u8
    } else {
        0
    };
    let (fx, cmd) = h.banks.rec_op(op, phase, grid);
    h.res[0] = h.put_nums(cmd.iter().map(|&x| x as f64)) as f64;
    fx
}

/// The record controls: text "label\ttitle" per line, nums [pressed, enabled] per control, res[0] the nums
/// length. Returns the text length.
#[no_mangle]
pub unsafe extern "C" fn seq_rec_view(h: *mut SeqHost) -> u32 {
    let h = &mut *h;
    let v = h.banks.rec_view();
    h.res[0] = h.put_nums(v.iter().flat_map(|c| [c.pressed as u8 as f64, c.enabled as u8 as f64])) as f64;
    let text: Vec<String> = v.iter().map(|c| format!("{}\t{}", c.label, c.title)).collect();
    h.put_text(&text.join("\n"))
}

/// The record command `seq_rec_op` gave: on, mode, grid in ticks, metronome, count-in.
#[no_mangle]
pub unsafe extern "C" fn engine_clip_rec(ptr: *mut WasmHost, on: f32, mode: f32, grid: f32, metro: f32, count_in: f32) {
    let host = &mut *ptr;
    let mode = if mode >= 0.5 { 1 } else { 0 };
    host.engine
        .clip_rec_set(on >= 0.5, mode, grid, metro >= 0.5, count_in >= 0.5);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clips::{seq_host_create, seq_host_destroy};
    use crate::roll::roll_pulled;
    use bass_synth_dsp::clip_rec::CTL_N;
    use bass_synth_dsp::clip_rec::{FX_ENGINE, FX_PUSH_UNDO, FX_VIEW, OP_METRO, OP_REC, OP_SYNC, PHASE_REC, REC_CMD_N};
    use bass_synth_dsp::seqbank::SlotNote;

    fn hr<'a>(h: *mut SeqHost) -> &'a mut SeqHost {
        unsafe { &mut *h }
    }

    fn he<'a>(e: *mut WasmHost) -> &'a mut WasmHost {
        unsafe { &mut *e }
    }

    #[test]
    fn the_record_button_starts_the_engine_on_the_roll_grid_and_draws_from_the_banks() {
        unsafe {
            let h = seq_host_create();
            let e = crate::engine_create(48_000.0);
            let len = seq_rec_view(h);
            let text = hr(h).text_in(len);
            assert_eq!(text.lines().count(), CTL_N);
            assert_eq!(
                text.lines().next(),
                Some("REC\tRecord the keys and MIDI input into this clip")
            );
            assert_eq!(crate::clips::seq_result(h, 0), (2 * CTL_N) as f64);
            assert_eq!(seq_rec_op(h, OP_REC, 0.0), FX_PUSH_UNDO | FX_ENGINE | FX_VIEW);
            assert_eq!(crate::clips::seq_result(h, 0), REC_CMD_N as f64);
            let cmd: Vec<f32> = hr(h).nums.iter().map(|&x| x as f32).collect();
            let grid = hr(h).roll.grid();
            assert_eq!(cmd, [1.0, 0.0, grid, 1.0, 1.0]);
            assert_eq!(grid, 2.0, "the 1/16 snap");
            engine_clip_rec(e, cmd[0], cmd[1], cmd[2], cmd[3], cmd[4]);
            assert_ne!(he(e).engine.clip_rec_phase(), 0, "counting in");
            seq_rec_op(h, OP_SYNC, PHASE_REC as f32);
            seq_rec_view(h);
            assert!(hr(h).text_in(u32::MAX).starts_with("STOP\t"));
            assert_eq!(seq_rec_op(h, OP_METRO, PHASE_REC as f32), FX_VIEW | FX_ENGINE);
            assert_eq!(hr(h).nums[3], 0.0, "metronome off");
            seq_rec_op(h, OP_REC, PHASE_REC as f32);
            engine_clip_rec(e, 0.0, 0.0, grid, 0.0, 1.0);
            assert_eq!(he(e).engine.clip_rec_phase(), 0);
            crate::engine_destroy(e);
            seq_host_destroy(h);
        }
    }

    #[test]
    fn notes_a_recording_adds_reach_the_roll_without_refitting_the_view() {
        unsafe {
            let h = seq_host_create();
            let add = |h: *mut SeqHost, s: i32| {
                let mut notes = hr(h).banks.active_clip().notes.clone();
                notes.push(SlotNote::new(s, 2, 70, 12, false));
                hr(h).banks.live_notes(&notes);
            };
            add(h, 300);
            assert_eq!(roll_pulled(h), 1);
            assert_eq!(roll_pulled(h), 0);
            seq_rec_op(h, OP_REC, 0.0);
            add(h, 302);
            assert_eq!(roll_pulled(h), 2);
            seq_host_destroy(h);
        }
    }
}
