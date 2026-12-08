//! The engine's racks of clip and arp slots and slot launches. The host writes every slot into the racks
//! (after a bank load and whenever a slot changes) so slots other than the selected one can play: TRIGGER
//! MODE Poly, the clip slot play buttons and MIDI trigger notes for clips and arps.

use crate::clips::SeqHost;
use crate::WasmHost;
use bass_synth_dsp::seqbank::{KIND_ARP, KIND_CLIP, SLOTS};

fn kind(k: u32) -> usize {
    if k == 0 {
        KIND_ARP
    } else {
        KIND_CLIP
    }
}

/// Values of slot `slot` of kind `k` (0 arp, 1 clip) for the engine's rack, into nums; returns the count.
#[no_mangle]
pub unsafe extern "C" fn seq_rack_values(h: *mut SeqHost, k: u32, slot: u32) -> u32 {
    let h = &mut *h;
    let v = h.banks.rack_values(kind(k), slot as usize);
    h.put_nums(v.iter().map(|&x| x as f64))
}

/// Writes every slot of kind `k` into the rack of the engine `ptr` (an engine in the same instance as the
/// banks); returns how many slots were written (the selected slot plays from the parameters and is skipped).
#[no_mangle]
pub unsafe extern "C" fn seq_apply_rack(h: *mut SeqHost, ptr: *mut WasmHost, k: u32) -> u32 {
    let h = &mut *h;
    let host = &mut *ptr;
    let mut n = 0;
    for slot in 0..SLOTS {
        let v = h.banks.rack_values(kind(k), slot);
        let ok = if kind(k) == KIND_ARP {
            host.engine.arp_rack_write(slot, &v)
        } else {
            host.engine.clip_rack_write(slot, &v)
        };
        n += ok as u32;
    }
    n
}

/// Writes the first `len` floats of the ext buffer, as `seq_rack_values` gave them for a clip slot, into rack
/// slot `slot`. Returns 0 for the selected slot.
#[no_mangle]
pub unsafe extern "C" fn engine_clip_rack_write(ptr: *mut WasmHost, slot: u32, len: usize) -> u32 {
    let host = &mut *ptr;
    let n = len.min(crate::EXT_PCM_MAX);
    host.engine.clip_rack_write(slot as usize, &host.ext_pcm[..n]) as u32
}

/// Writes the first `len` floats of the ext buffer, as `seq_rack_values` gave them for an arp slot, into rack
/// slot `slot`. Returns 0 for the selected slot.
#[no_mangle]
pub unsafe extern "C" fn engine_arp_rack_write(ptr: *mut WasmHost, slot: u32, len: usize) -> u32 {
    let host = &mut *ptr;
    let n = len.min(crate::EXT_PCM_MAX);
    host.engine.arp_rack_write(slot as usize, &host.ext_pcm[..n]) as u32
}

/// Arp slot the arp plays (the selected one, or the one a trigger note picked; also in the telemetry at
/// `arpSlotPlaying`).
#[no_mangle]
pub unsafe extern "C" fn engine_arp_slot_playing(ptr: *const WasmHost) -> u32 {
    let host = &*ptr;
    host.engine.arp_slot_playing() as u32
}

/// Launches (`on` 1) or stops (0) clip slot `slot` as its play button does. Returns 0 for a slot the rack has
/// no values for.
#[no_mangle]
pub unsafe extern "C" fn engine_clip_launch(ptr: *mut WasmHost, slot: u32, on: u32) -> u32 {
    let host = &mut *ptr;
    host.engine.clip_launch(slot as usize, on != 0) as u32
}

/// Playing clip slots, bit k for slot k (also in the telemetry at `clipSlots`).
#[no_mangle]
pub unsafe extern "C" fn engine_clip_slots_playing(ptr: *const WasmHost) -> u32 {
    let host = &*ptr;
    host.engine.clip_slots_playing()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clips::{seq_bank_load, seq_host_create, seq_host_destroy, seq_select};
    use crate::{engine_create, engine_destroy, engine_process, engine_set_param};

    #[test]
    fn slots_written_into_the_rack_play_beside_the_selected_one() {
        unsafe {
            let h = seq_host_create();
            let e = engine_create(48_000.0);
            seq_bank_load(h, 1, 0, 0);
            seq_select(h, 1, 0);
            crate::clips::seq_apply_slot(h, e, 1);
            assert_eq!(seq_apply_rack(h, e, 1), (SLOTS - 1) as u32);
            let n = seq_rack_values(h, 1, 4);
            assert_eq!(n as usize, bass_synth_dsp::seqbank::CLIP_RACK_N);
            let hs = &*h;
            let vals: Vec<f32> = hs.nums.iter().map(|&x| x as f32).collect();
            let host = &mut *e;
            host.ext_pcm[..vals.len()].copy_from_slice(&vals);
            assert_eq!(engine_clip_rack_write(e, 4, n as usize), 1);
            assert_eq!(engine_clip_rack_write(e, 0, n as usize), 0, "the selected slot");
            engine_set_param(e, 1515, 1.0);
            engine_set_param(e, 1936, 0.0);
            assert_eq!(engine_clip_launch(e, 4, 1), 1);
            assert_eq!(engine_clip_launch(e, 0, 1), 1);
            engine_process(e, 256);
            assert_eq!(engine_clip_slots_playing(e), 1 | 1 << 4);
            assert_eq!(engine_clip_launch(e, 4, 0), 1);
            engine_process(e, 256);
            assert_eq!(engine_clip_slots_playing(e), 1);
            assert_eq!(
                seq_apply_rack(h, e, 0),
                (SLOTS - 1) as u32,
                "every arp slot but the selected"
            );
            engine_set_param(e, 1500, 1.0);
            crate::engine_note_on(e, 5, 1.0);
            assert_eq!(
                engine_arp_slot_playing(e),
                5,
                "the sixth note of the lowest octave picks arp slot 6"
            );
            engine_destroy(e);
            seq_host_destroy(h);
        }
    }
}
