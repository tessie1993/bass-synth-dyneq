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

/// Rack records (`RackSync::delta`) of the slots that changed since the last call, into nums; returns the
/// count, 0 when the engine's racks are up to date. The shell hands them to `engine_rack_load`.
#[no_mangle]
pub unsafe extern "C" fn seq_rack_sync(h: *mut SeqHost) -> u32 {
    let h = &mut *h;
    let d = h.rack.delta(&h.banks);
    h.put_nums(d.iter().map(|&x| x as f64))
}

/// The engine's racks are empty again (a new engine): the next `seq_rack_sync` sends every slot.
#[no_mangle]
pub unsafe extern "C" fn seq_rack_forget(h: *mut SeqHost) {
    (*h).rack.forget();
}

/// Slots of kind `k` that show as playing, as nums 0 / 1 per slot (`seq_rack::rail_playing`): `active_on` is
/// the selected clip slot's transport or ARP on, `tele` the telemetry `clipSlots` or `arpSlotPlaying`.
#[no_mangle]
pub unsafe extern "C" fn seq_rail_playing(h: *mut SeqHost, k: u32, active_on: u32, tele: f64) -> u32 {
    let h = &mut *h;
    let kd = kind(k);
    let active = if kd == KIND_ARP {
        h.banks.arp.active
    } else {
        h.banks.clip.active
    };
    let tele = if tele.is_finite() { tele.max(0.0) as u32 } else { 0 };
    let marks = bass_synth_dsp::seq_rack::rail_playing(kd, active, active_on != 0, tele);
    h.put_nums(marks.iter().map(|&x| x as u8 as f64))
}

/// Writes the first `len` floats of the ext buffer, rack records as `seq_rack_sync` gave them, into the racks;
/// returns how many slots were written.
#[no_mangle]
pub unsafe extern "C" fn engine_rack_load(ptr: *mut WasmHost, len: usize) -> u32 {
    let host = &mut *ptr;
    let n = len.min(crate::EXT_PCM_MAX);
    let data = host.ext_pcm[..n].to_vec();
    host.engine.rack_load(&data)
}

/// A clip slot's play button (`BassSynthEngine::clip_slot_play`): 1 launched, 2 stopped, 0 refused.
#[no_mangle]
pub unsafe extern "C" fn engine_clip_slot_play(ptr: *mut WasmHost, slot: u32) -> u32 {
    let host = &mut *ptr;
    host.engine.clip_slot_play(slot as usize)
}

/// An arp slot's play button (`BassSynthEngine::arp_slot_play`): 1 launched, 2 stopped, 0 refused.
#[no_mangle]
pub unsafe extern "C" fn engine_arp_slot_play(ptr: *mut WasmHost, slot: u32) -> u32 {
    let host = &mut *ptr;
    host.engine.arp_slot_play(slot as usize)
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

    unsafe fn forward_rack(h: *mut SeqHost, e: *mut WasmHost) -> u32 {
        let n = seq_rack_sync(h) as usize;
        let vals: Vec<f32> = (&*h).nums[..n].iter().map(|&x| x as f32).collect();
        (&mut *e).ext_pcm[..n].copy_from_slice(&vals);
        engine_rack_load(e, n)
    }

    #[test]
    fn a_rail_play_of_a_slot_that_is_not_selected_plays_it_through_the_exports() {
        unsafe {
            let h = seq_host_create();
            let e = engine_create(48_000.0);
            seq_bank_load(h, 1, 0, 0);
            seq_select(h, 1, 0);
            crate::clips::seq_apply_slot(h, e, 1);
            assert_eq!(forward_rack(h, e), 2 * (SLOTS - 1) as u32);
            assert_eq!(seq_rack_sync(h), 0, "nothing changed since");
            let slot = (1..SLOTS)
                .find(|&k| !(&*h).banks.clip.slots[k].notes.is_empty())
                .expect("a factory slot with notes");
            assert_eq!(engine_clip_slot_play(e, slot as u32), 1);
            let host = &mut *e;
            host.engine.seq_log.clear();
            engine_process(e, 128);
            assert_eq!(engine_clip_slots_playing(e), 1 << slot, "only the launched slot plays");
            let mut peak = 0.0_f32;
            for _ in 0..3000 {
                engine_process(e, 128);
                let host = &*e;
                peak = host.out_l[..128].iter().fold(peak, |m, &x| m.max(x.abs()));
                if peak > 1e-3 {
                    break;
                }
            }
            assert!(
                (&*e).engine.seq_log.events().any(|ev| ev.vel > 0.0),
                "its notes reach the synth"
            );
            assert!(peak > 1e-3, "and sound, peak {peak}");
            assert_eq!(seq_rail_playing(h, 1, 0, (1u32 << slot) as f64), SLOTS as u32);
            let marks: Vec<f64> = (&*h).nums.clone();
            assert_eq!(marks.iter().filter(|&&x| x == 1.0).count(), 1);
            assert_eq!(marks[slot], 1.0);
            if engine_clip_slots_playing(e) != 0 {
                assert_eq!(engine_clip_slot_play(e, slot as u32), 2);
                engine_process(e, 128);
            }
            assert_eq!(engine_clip_slots_playing(e), 0);
            engine_destroy(e);
            seq_host_destroy(h);
        }
    }
}
