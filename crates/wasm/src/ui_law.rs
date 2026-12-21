//! Value laws for the UI: readouts, typed values, level fader positions, the EQ Q handle and harmonic fills.
//! None needs an engine instance; text goes through a small buffer of its own.

use bass_synth_dsp::labels::note_name;
use bass_synth_dsp::param_meta::meta;
use bass_synth_dsp::ui_law::{self, HarmonicShape, Readout, HARMONIC_BINS};
use std::cell::RefCell;

pub const UI_TEXT_MAX: usize = 96;

thread_local! {
    static UI_TEXT: RefCell<[u8; UI_TEXT_MAX]> = const { RefCell::new([0; UI_TEXT_MAX]) };
    static HARMONICS: RefCell<[f32; HARMONIC_BINS]> = const { RefCell::new([0.0; HARMONIC_BINS]) };
}

pub(crate) fn put(s: &str) -> usize {
    UI_TEXT.with(|b| {
        let n = s.len().min(UI_TEXT_MAX);
        b.borrow_mut()[..n].copy_from_slice(&s.as_bytes()[..n]);
        n
    })
}

pub(crate) fn read_ui_text(len: usize) -> String {
    UI_TEXT.with(|b| {
        let n = len.min(UI_TEXT_MAX);
        String::from_utf8_lossy(&b.borrow()[..n]).into_owned()
    })
}

#[no_mangle]
pub extern "C" fn ui_text_ptr() -> *mut u8 {
    UI_TEXT.with(|b| b.borrow_mut().as_mut_ptr())
}

#[no_mangle]
pub extern "C" fn ui_text_max() -> usize {
    UI_TEXT_MAX
}

/// Readout of param `id` at `v` into the UI text buffer, as widget family `style` (`Readout`) shows it; returns
/// the byte length, 0 for an unknown id.
#[no_mangle]
pub extern "C" fn param_readout(id: u32, v: f32, style: u32) -> usize {
    let mut s = String::new();
    if let Some(m) = meta(id) {
        ui_law::readout(m, v, Readout::from_u32(style).unwrap_or(Readout::Knob), &mut s);
    }
    put(&s)
}

/// Text a typed-value prompt for param `id` starts from, into the UI text buffer; returns the byte length.
#[no_mangle]
pub extern "C" fn param_edit_text(id: u32, v: f32) -> usize {
    let mut s = String::new();
    if let Some(m) = meta(id) {
        ui_law::edit_text(m, v, &mut s);
    }
    put(&s)
}

/// Value of the `len` bytes typed into the UI text buffer for param `id`; NaN when the text is not a number.
#[no_mangle]
pub extern "C" fn param_parse_text(id: u32, len: usize) -> f32 {
    UI_TEXT.with(|b| {
        let b = b.borrow();
        let text = String::from_utf8_lossy(&b[..len.min(UI_TEXT_MAX)]);
        meta(id).and_then(|m| ui_law::parse_value(m, &text)).unwrap_or(f32::NAN)
    })
}

pub(crate) fn typed_text(len: usize) -> String {
    UI_TEXT.with(|b| String::from_utf8_lossy(&b.borrow()[..len.min(UI_TEXT_MAX)]).into_owned())
}

/// History action (`ui_law::HistoryKey`) of the key whose character is the `len` bytes in the UI text buffer,
/// with modifier bits `mods` (`ui_law::KEY_*`).
#[no_mangle]
pub extern "C" fn ui_history_key(len: usize, mods: u32) -> u32 {
    ui_law::history_key(&typed_text(len), mods) as u32
}

/// The preset name in the first `len` bytes of the UI text buffer as the header shows it; returns the byte length.
#[no_mangle]
pub extern "C" fn ui_preset_label(len: usize, edited: u32) -> usize {
    let mut s = String::new();
    ui_law::preset_label(&typed_text(len), edited != 0, &mut s);
    put(&s)
}

/// What the header START / PLAY button does (`ui_law::StartAction`).
#[no_mangle]
pub extern "C" fn ui_start_action(audio_running: u32, playing: u32) -> u32 {
    ui_law::start_action(audio_running != 0, playing != 0) as u32
}

/// Lit cells of the header output meter (`ui_law::meter_cells`).
#[no_mangle]
pub extern "C" fn ui_meter_cells(l: f32, r: f32) -> u32 {
    ui_law::meter_cells(l, r)
}

/// Width in px of the output meter bitmap: one px per cell.
#[no_mangle]
pub extern "C" fn ui_meter_cell_count() -> u32 {
    ui_law::METER_CELLS
}

/// Decimal storage size ("1.2 GB" / "5 MB") into the UI text buffer; returns the byte length.
#[no_mangle]
pub extern "C" fn ui_bytes_text(bytes: f64) -> usize {
    let mut s = String::new();
    ui_law::bytes_text(bytes, &mut s);
    put(&s)
}

/// Binary megabyte size ("2.5 MB" / "3 MB") into the UI text buffer; returns the byte length.
#[no_mangle]
pub extern "C" fn ui_mb_text(bytes: f64, digits: u32) -> usize {
    let mut s = String::new();
    ui_law::mb_text(bytes, digits, &mut s);
    put(&s)
}

/// Duration in seconds ("1.23 s" or "1.2s") into the UI text buffer; returns the byte length.
#[no_mangle]
pub extern "C" fn ui_seconds_text(seconds: f64, digits: u32, space: u32) -> usize {
    let mut s = String::new();
    ui_law::seconds_text(seconds, digits, space != 0, &mut s);
    put(&s)
}

/// Header BPM label ("120" or "120.5") into the UI text buffer; returns the byte length.
#[no_mangle]
pub extern "C" fn ui_bpm_text(bpm: f64) -> usize {
    let mut s = String::new();
    ui_law::bpm_text(bpm, &mut s);
    put(&s)
}

/// Pack id owning content-pack item `item_id`.
#[no_mangle]
pub extern "C" fn ui_pack_id_of_item(item_id: u32) -> u32 {
    ui_law::pack_id_of_item(item_id)
}

/// Name of matrix destination `id` into the UI text buffer; returns the byte length.
#[no_mangle]
pub extern "C" fn param_dest_name(id: u32) -> usize {
    match (id, meta(id)) {
        (0, _) => put("None"),
        (4, _) => put("Pitch (All)"),
        (_, Some(m)) => put(&m.name),
        (_, None) => put(&format!("Param {id}")),
    }
}

/// Name of the note nearest to `hz` ("--" outside the MIDI range) into the UI text buffer; returns the byte length.
#[no_mangle]
pub extern "C" fn freq_note_name(hz: f32) -> usize {
    let midi = (69.0 + 12.0 * (hz / 440.0).log2()).round();
    if hz > 0.0 && (0.0..=127.0).contains(&midi) {
        put(&note_name(midi as u8))
    } else {
        put("--")
    }
}

/// Name of MIDI note `midi` (rounded, halves up) into the UI text buffer, "--" outside 0..127; returns the byte length.
#[no_mangle]
pub extern "C" fn note_name_at(midi: f64) -> usize {
    let n = bass_synth_dsp::knob::round_half_up(midi);
    if (0.0..=127.0).contains(&n) {
        put(&note_name(n as u8))
    } else {
        put("--")
    }
}

/// Accessible name of a typed-value field for param `id`, "Name (unit)", into the UI text buffer; returns the byte
/// length, 0 for an unknown id.
#[no_mangle]
pub extern "C" fn param_edit_label(id: u32) -> usize {
    match meta(id) {
        Some(m) if m.unit.is_empty() => put(&m.name),
        Some(m) => put(&format!("{} ({})", m.name, m.unit)),
        None => put(""),
    }
}

#[no_mangle]
pub extern "C" fn param_fader_pos(id: u32, v: f32) -> f32 {
    meta(id).map_or(0.0, |m| ui_law::fader_pos(m, v))
}

#[no_mangle]
pub extern "C" fn param_fader_value(id: u32, t: f32) -> f32 {
    meta(id).map_or(0.0, |m| ui_law::fader_value(m, t))
}

/// Position of a `db` scale tick on the level fader of param `id`.
#[no_mangle]
pub extern "C" fn param_fader_db_pos(id: u32, db: f32) -> f32 {
    meta(id).map_or(0.0, |m| ui_law::fader_db_pos(m, db))
}

#[no_mangle]
pub extern "C" fn eq_q_from_drag(dist: f32) -> f32 {
    ui_law::eq_q_from_drag(dist)
}

#[no_mangle]
pub extern "C" fn harmonic_fill_bins() -> usize {
    HARMONIC_BINS
}

/// Harmonic levels of fill shape `shape` (`HarmonicShape`): `harmonic_fill_bins` floats, zeros for an unknown shape.
#[no_mangle]
pub extern "C" fn harmonic_fill_ptr(shape: u32, seed: u32) -> *const f32 {
    HARMONICS.with(|h| {
        let mut h = h.borrow_mut();
        match HarmonicShape::from_u32(shape) {
            Some(s) => ui_law::harmonic_fill(s, seed, &mut h[..]),
            None => h.fill(0.0),
        }
        h.as_ptr()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(len: usize) -> String {
        UI_TEXT.with(|b| String::from_utf8_lossy(&b.borrow()[..len]).into_owned())
    }

    fn typed(id: u32, s: &str) -> f32 {
        unsafe { std::slice::from_raw_parts_mut(ui_text_ptr(), s.len()).copy_from_slice(s.as_bytes()) };
        param_parse_text(id, s.len())
    }

    #[test]
    fn readouts_and_typed_values_go_through_the_text_buffer() {
        assert_eq!(text(param_readout(403, 3.25, Readout::Knob as u32)), "+3.3dB");
        assert_eq!(text(param_readout(1803, -0.3, Readout::Fader as u32)), "30L");
        assert_eq!(text(param_readout(2344, -48.0, Readout::Level as u32)), "-inf");
        assert_eq!(param_readout(999_999, 1.0, 0), 0);
        assert_eq!(text(param_edit_text(401, 0.5)), "50");
        assert_eq!(typed(401, "37,5 %"), 0.375);
        assert_eq!(typed(403, "99"), 24.0);
        assert!(typed(403, "1.2.3").is_nan());
        assert!(typed(999_999, "1").is_nan());
    }

    #[test]
    fn history_keys_preset_labels_and_start_go_through_the_exports() {
        let put_text = |s: &str| {
            unsafe { std::slice::from_raw_parts_mut(ui_text_ptr(), s.len()).copy_from_slice(s.as_bytes()) };
            s.len()
        };
        assert_eq!(ui_history_key(put_text("z"), ui_law::KEY_CTRL), 1);
        assert_eq!(ui_history_key(put_text("Z"), ui_law::KEY_META | ui_law::KEY_SHIFT), 2);
        assert_eq!(ui_history_key(put_text("z"), ui_law::KEY_CTRL | ui_law::KEY_IN_TEXT), 0);
        assert_eq!(text(ui_preset_label(put_text("Copper Line"), 1)), "Copper Line *");
        assert_eq!(text(ui_preset_label(put_text("Copper Line"), 0)), "Copper Line");
        assert_eq!(ui_start_action(0, 0), 0);
        assert_eq!(ui_start_action(1, 0), 1);
        assert_eq!(ui_start_action(1, 1), 2);
        assert_eq!(ui_meter_cell_count(), 100);
        assert_eq!(ui_meter_cells(-0.42, 0.2), 42);
        assert_eq!(text(ui_bytes_text(1_200_000_000.0)), "1.2 GB");
        assert_eq!(text(ui_bytes_text(5_000_000.0)), "5 MB");
        assert_eq!(text(ui_mb_text(2_621_440.0, 1)), "2.5 MB");
        assert_eq!(text(ui_seconds_text(1.5, 2, 1)), "1.50 s");
        assert_eq!(text(ui_seconds_text(1.5, 1, 0)), "1.5s");
        assert_eq!(text(ui_bpm_text(120.0)), "120");
        assert_eq!(text(ui_bpm_text(127.5)), "127.5");
        assert_eq!(ui_pack_id_of_item(4007), 4);
    }

    #[test]
    fn destinations_and_frequencies_have_names() {
        assert_eq!(text(param_dest_name(0)), "None");
        assert_eq!(text(param_dest_name(4)), "Pitch (All)");
        assert_eq!(text(param_dest_name(182)), "Filter 1 Cutoff");
        assert_eq!(text(param_dest_name(999_999)), "Param 999999");
        assert_eq!(text(freq_note_name(440.0)), "A4");
        assert_eq!(text(freq_note_name(65.4)), "C2");
        assert_eq!(text(freq_note_name(0.0)), "--");
        assert_eq!(text(freq_note_name(f32::NAN)), "--");
        assert_eq!(text(freq_note_name(40_000.0)), "--");
        assert_eq!(text(note_name_at(60.0)), "C4");
        assert_eq!(text(note_name_at(59.5)), "C4");
        assert_eq!(text(note_name_at(-0.4)), "C-1");
        assert_eq!(text(note_name_at(127.4)), "G9");
        assert_eq!(text(note_name_at(127.5)), "--");
        assert_eq!(text(note_name_at(-1.0)), "--");
        assert_eq!(text(note_name_at(f64::NAN)), "--");
    }

    #[test]
    fn typed_fields_are_named_with_their_unit() {
        assert_eq!(text(param_edit_label(403)), "EQ Input Gain (dB)");
        let m = meta(401).unwrap();
        let want = if m.unit.is_empty() {
            m.name.clone()
        } else {
            format!("{} ({})", m.name, m.unit)
        };
        assert_eq!(text(param_edit_label(401)), want);
        assert_eq!(param_edit_label(999_999), 0);
    }

    #[test]
    fn lfo_rate_cc_lands_where_the_knob_does() {
        let hz = crate::env::param_from_norm(233, 0.5);
        assert!((hz - 6.259_375).abs() < 1e-3, "half travel gives {hz} Hz");
        assert!((crate::env::param_to_norm(233, hz) - 0.5).abs() < 1e-5);
    }

    #[test]
    fn faders_and_fills_reach_the_dsp_laws() {
        assert!((param_fader_pos(163, 0.15625) - 0.5).abs() < 1e-5);
        assert!((param_fader_value(2344, 0.5) + 15.0618).abs() < 1e-3);
        assert!((param_fader_db_pos(2344, 0.0) - 0.891_25).abs() < 1e-4);
        assert_eq!(eq_q_from_drag(19.0), 4.0);
        let fill = |shape| unsafe { std::slice::from_raw_parts(harmonic_fill_ptr(shape, 1), HARMONIC_BINS).to_vec() };
        assert_eq!(fill(2)[..2], [1.0f32, 0.0]);
        assert!(fill(9).iter().all(|&v| v == 0.0));
    }
}
