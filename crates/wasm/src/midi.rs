//! MIDI exports: the page hands over raw messages and gets back what to do; the engine side owns the CC
//! map, MIDI learn and the tapers. The map travels as text the page stores without reading it.
//!
//! Safety: `ptr` must be a pointer returned by `engine_create` and not yet destroyed.

use crate::{write_text, WasmHost};
use bass_synth_dsp::midi_map::MidiAction;

const ROW: usize = 4;
const PARAM_ARP_ON: u32 = 1500;

/// One raw MIDI message of `len` bytes. Writes what it does as [kind, a, b, c] rows into the ext PCM buffer
/// and returns the row count: 1 note on (note, velocity), 2 note off (note, release velocity or -1),
/// 3 note expression (note, kind, value), 4 set param (id, value), 5 all notes off, 6 MIDI learn finished
/// (store `midi_map_export`).
#[no_mangle]
pub unsafe extern "C" fn midi_message(ptr: *mut WasmHost, b0: u32, b1: u32, b2: u32, len: usize) -> usize {
    let host = &mut *ptr;
    let bytes = [b0 as u8, b1 as u8, b2 as u8];
    let arp_on = host.engine.get_param(PARAM_ARP_ON) >= 0.5;
    let mut actions = Vec::new();
    host.midi.handle(&bytes[..len.min(3)], arp_on, &mut actions);
    for (row, action) in host.ext_pcm.chunks_exact_mut(ROW).zip(&actions) {
        let values = match *action {
            MidiAction::NoteOn { note, velocity } => [1.0, note as f32, velocity, 0.0],
            MidiAction::NoteOff { note, velocity } => [2.0, note as f32, velocity.unwrap_or(-1.0), 0.0],
            MidiAction::NoteExpression { note, kind, value } => [3.0, note as f32, kind as f32, value],
            MidiAction::Param { id, value } => [4.0, id as f32, value, 0.0],
            MidiAction::AllNotesOff => [5.0, 0.0, 0.0, 0.0],
            MidiAction::Learned => [6.0, 0.0, 0.0, 0.0],
        };
        row.copy_from_slice(&values);
    }
    actions.len()
}

/// MIDI learn: the next CC is mapped to param `id`.
#[no_mangle]
pub unsafe extern "C" fn midi_learn_start(ptr: *mut WasmHost, id: u32) {
    let host = &mut *ptr;
    host.midi.start_learn(id);
}

/// The param waiting for a CC, or -1.
#[no_mangle]
pub unsafe extern "C" fn midi_learn_target(ptr: *const WasmHost) -> i32 {
    let host = &*ptr;
    host.midi.learn_target().map_or(-1, |id| id as i32)
}

/// Unmaps every CC of param `id`; 1 when the map changed (store `midi_map_export`).
#[no_mangle]
pub unsafe extern "C" fn midi_learn_clear(ptr: *mut WasmHost, id: u32) -> u32 {
    let host = &mut *ptr;
    host.midi.clear_param(id) as u32
}

#[no_mangle]
pub unsafe extern "C" fn midi_param_mapped(ptr: *const WasmHost, id: u32) -> u32 {
    let host = &*ptr;
    host.midi.is_mapped(id) as u32
}

/// Writes the CC map into the text buffer for the page to store; returns its byte length.
#[no_mangle]
pub unsafe extern "C" fn midi_map_export(ptr: *mut WasmHost) -> usize {
    let host = &mut *ptr;
    let text = host.midi.to_text();
    write_text(host, &text)
}

/// Replaces the CC map with `len` bytes of stored text from the text buffer.
#[no_mangle]
pub unsafe extern "C" fn midi_map_import(ptr: *mut WasmHost, len: usize) {
    let host = &mut *ptr;
    let n = len.min(host.text.len());
    let text = String::from_utf8_lossy(&host.text[..n]).into_owned();
    host.midi.load_text(&text);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::env::param_from_norm;
    use crate::{engine_create, engine_destroy, engine_set_param};

    fn hr<'a>(h: *mut WasmHost) -> &'a mut WasmHost {
        unsafe { &mut *h }
    }

    #[test]
    fn a_learned_cc_moves_its_param_and_the_map_survives_a_reload() {
        unsafe {
            let h = engine_create(48_000.0);
            assert_eq!(midi_learn_target(h), -1);
            midi_learn_start(h, 182);
            assert_eq!(midi_learn_target(h), 182);
            assert_eq!(midi_message(h, 0xb0, 74, 127, 3), 2);
            assert_eq!(
                &hr(h).ext_pcm[..8],
                &[6.0, 0.0, 0.0, 0.0, 4.0, 182.0, param_from_norm(182, 1.0), 0.0]
            );
            assert_eq!(midi_learn_target(h), -1);
            assert_eq!(midi_message(h, 0xb0, 74, 64, 3), 1);
            let half = (64.0_f64 / 127.0) as f32;
            assert_eq!(&hr(h).ext_pcm[..3], &[4.0, 182.0, param_from_norm(182, half)]);

            let n = midi_map_export(h);
            let stored = hr(h).text[..n].to_vec();
            assert_eq!(stored, b"{\"74\":182}");

            let other = engine_create(48_000.0);
            assert_eq!(midi_param_mapped(other, 182), 0);
            hr(other).text[..n].copy_from_slice(&stored);
            midi_map_import(other, n);
            assert_eq!(midi_param_mapped(other, 182), 1);
            assert_eq!(midi_learn_clear(other, 182), 1);
            assert_eq!(midi_learn_clear(other, 182), 0);
            assert_eq!(midi_map_export(other), 2);
            engine_destroy(other);
            engine_destroy(h);
        }
    }

    #[test]
    fn notes_and_the_pedal_come_back_as_rows() {
        unsafe {
            let h = engine_create(48_000.0);
            assert_eq!(midi_message(h, 0x90, 60, 127, 3), 1);
            assert_eq!(&hr(h).ext_pcm[..4], &[1.0, 60.0, 1.0, 0.0]);
            assert_eq!(midi_message(h, 0x90, 60, 0, 3), 1);
            assert_eq!(&hr(h).ext_pcm[..4], &[2.0, 60.0, -1.0, 0.0]);
            assert_eq!(midi_message(h, 0xd0, 127, 0, 2), 1);
            assert_eq!(&hr(h).ext_pcm[..4], &[4.0, 1801.0, 1.0, 0.0]);
            assert_eq!(midi_message(h, 0x90, 60, 127, 1), 0);
            engine_set_param(h, PARAM_ARP_ON, 0.0);
            assert_eq!(midi_message(h, 0xb0, 64, 0, 3), 1);
            assert_eq!(hr(h).ext_pcm[0], 5.0);
            engine_set_param(h, PARAM_ARP_ON, 1.0);
            assert_eq!(midi_message(h, 0xb0, 64, 127, 3), 1);
            assert_eq!(&hr(h).ext_pcm[..4], &[4.0, 1506.0, 1.0, 0.0]);
            engine_destroy(h);
        }
    }
}
