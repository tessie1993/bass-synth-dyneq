//! Multisample instruments and patch assets. An instrument goes in a piece at a time between audio
//! blocks: `engine_ms_begin` with its zone table, then for each sample `engine_ms_sample_begin` and
//! chunks of interleaved frames through the ext PCM buffer (`engine_ms_sample_data`), so no call
//! copies more than one chunk. Assets report what a loaded patch names and which of them are missing.
//!
//! Safety: `ptr` must be a pointer returned by `engine_create` and not yet destroyed.

use crate::WasmHost;
use bass_synth_dsp::multisample::{ZONE_FLOATS, ZONE_VIEW_FLOATS};

fn text_arg(host: &WasmHost, len: usize) -> String {
    String::from_utf8_lossy(&host.text[..len.min(host.text.len())]).into_owned()
}

/// Starts instrument `slot` (OSC A..C) from `zone_floats` floats of zone records in the ext PCM buffer,
/// `samples` samples to come, its content hash (high and low 32 bits) and its name (the first
/// `name_len` bytes of the text buffer). Returns the zones kept.
#[no_mangle]
pub unsafe extern "C" fn engine_ms_begin(
    ptr: *mut WasmHost,
    slot: u32,
    zone_floats: usize,
    samples: u32,
    hash_hi: u32,
    hash_lo: u32,
    name_len: usize,
) -> u32 {
    let host = &mut *ptr;
    let name = text_arg(host, name_len);
    let n = zone_floats.min(host.ext_pcm.len()) / ZONE_FLOATS * ZONE_FLOATS;
    let hash = (hash_hi as u64) << 32 | hash_lo as u64;
    let records = host.ext_pcm[..n].to_vec();
    host.engine
        .ms_begin(slot as usize, &records, samples as usize, &name, hash) as u32
}

/// Makes room for sample `index`; 0 when the instrument's memory cap would be passed (it stays silent).
#[no_mangle]
pub unsafe extern "C" fn engine_ms_sample_begin(
    ptr: *mut WasmHost,
    slot: u32,
    index: u32,
    frames: usize,
    channels: u32,
    rate: f32,
    int16: u32,
) -> u32 {
    let host = &mut *ptr;
    host.engine.ms_sample_begin(
        slot as usize,
        index as usize,
        frames,
        channels as usize,
        rate,
        int16 != 0,
    ) as u32
}

/// Copies `len` interleaved floats from the ext PCM buffer into sample `index` from frame `at`;
/// returns the frames the sample now holds.
#[no_mangle]
pub unsafe extern "C" fn engine_ms_sample_data(
    ptr: *mut WasmHost,
    slot: u32,
    index: u32,
    at: usize,
    len: usize,
) -> usize {
    let h = &mut *ptr;
    let n = len.min(h.ext_pcm.len());
    let data = &h.ext_pcm[..n];
    h.engine
        .sample_lib
        .multi
        .sample_data(slot as usize, index as usize, at, data)
}

/// Fraction of the instrument's audio that has arrived (1 when there is none to wait for).
#[no_mangle]
pub unsafe extern "C" fn engine_ms_progress(ptr: *const WasmHost, slot: u32) -> f32 {
    let h = &*ptr;
    let (have, want) = h.engine.ms_progress(slot as usize);
    if want == 0 {
        1.0
    } else {
        have as f32 / want as f32
    }
}

/// The zone the newest note picked on oscillator `slot`, -1 for none.
#[no_mangle]
pub unsafe extern "C" fn engine_ms_last_zone(ptr: *const WasmHost, slot: u32) -> i32 {
    let h = &*ptr;
    h.engine.ms_last_zone(slot as usize)
}

/// Writes the zone map (5 floats per zone: lokey, hikey, lovel, hivel, loaded) into the ext PCM
/// buffer; returns the zone count.
#[no_mangle]
pub unsafe extern "C" fn engine_ms_zone_view(ptr: *mut WasmHost, slot: u32) -> usize {
    let h = &mut *ptr;
    let n = h.ext_pcm.len() / ZONE_VIEW_FLOATS * ZONE_VIEW_FLOATS;
    h.engine.ms_zone_view(slot as usize, &mut h.ext_pcm[..n])
}

/// Writes `cols` min / max pairs of zone `zone` into the ext PCM buffer; 1 when the zone has audio.
#[no_mangle]
pub unsafe extern "C" fn engine_ms_zone_wave(ptr: *mut WasmHost, slot: u32, zone: u32, cols: usize) -> u32 {
    let h = &mut *ptr;
    let n = cols.saturating_mul(2).min(h.ext_pcm.len());
    h.engine.ms_zone_wave(slot as usize, zone as usize, &mut h.ext_pcm[..n]) as u32
}

/// Switch to Single Sample (see `BassSynthEngine::ms_to_single_sample`); 1 when it switched.
#[no_mangle]
pub unsafe extern "C" fn engine_ms_to_single_sample(ptr: *mut WasmHost, osc: u32) -> u32 {
    let h = &mut *ptr;
    h.engine.ms_to_single_sample(osc as usize) as u32
}

/// Writes the asset report (`slot \t kind \t hash \t state \t name` lines) into the text buffer and
/// returns its length.
#[no_mangle]
pub unsafe extern "C" fn engine_asset_report(ptr: *mut WasmHost) -> usize {
    let host = &mut *ptr;
    let text = host.engine.asset_report();
    crate::write_text(host, &text)
}

/// Names the asset in a slot: the text buffer holds `slot \t name` (`len` bytes).
#[no_mangle]
pub unsafe extern "C" fn engine_asset_name(ptr: *mut WasmHost, len: usize) {
    let host = &mut *ptr;
    let arg = text_arg(host, len);
    if let Some((slot, name)) = arg.split_once('\t') {
        host.engine.name_asset(slot, name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{engine_create, engine_destroy, engine_export_patch, engine_text_ptr};

    unsafe fn text(h: *mut WasmHost, s: &str) {
        core::ptr::copy_nonoverlapping(s.as_ptr(), engine_text_ptr(h), s.len());
    }

    fn hr<'a>(h: *mut WasmHost) -> &'a mut WasmHost {
        unsafe { &mut *h }
    }

    #[test]
    fn an_instrument_arrives_in_chunks_and_is_named_in_the_patch() {
        unsafe {
            let h = engine_create(48_000.0);
            let mut z = [0.0_f32; ZONE_FLOATS];
            z[1] = 127.0;
            z[2] = 1.0;
            z[3] = 127.0;
            z[4] = 60.0;
            z[19] = 100.0;
            hr(h).ext_pcm[..ZONE_FLOATS].copy_from_slice(&z);
            text(h, "Strings");
            assert_eq!(engine_ms_begin(h, 1, ZONE_FLOATS, 1, 0x1234, 0x5678_9abc, 7), 1);
            assert_eq!(engine_ms_progress(h, 1), 1.0);
            assert_eq!(engine_ms_sample_begin(h, 1, 0, 1000, 1, 44_100.0, 1), 1);
            assert_eq!(engine_ms_progress(h, 1), 0.0);
            hr(h).ext_pcm[..600].fill(0.5);
            assert_eq!(engine_ms_sample_data(h, 1, 0, 0, 600), 600);
            assert_eq!(engine_ms_sample_data(h, 1, 0, 600, 600), 1000);
            assert_eq!(engine_ms_progress(h, 1), 1.0);
            assert_eq!(engine_ms_zone_view(h, 1), 1);
            assert_eq!(hr(h).ext_pcm[4], 1.0);
            assert_eq!(engine_ms_zone_wave(h, 1, 0, 4), 1);
            assert_eq!(engine_ms_last_zone(h, 1), -1);
            assert_eq!(engine_ms_to_single_sample(h, 1), 0);
            let n = engine_export_patch(h);
            let patch = String::from_utf8_lossy(&hr(h).text[..n]).into_owned();
            assert!(
                patch.contains("\nAms1=instrument|0000123456789abc|Strings|0|0|-\n"),
                "{}",
                &patch[patch.len() - 300..]
            );
            let r = engine_asset_report(h);
            assert_eq!(
                String::from_utf8_lossy(&hr(h).text[..r]),
                "ms1\tinstrument\t0000123456789abc\tloaded\tStrings\n"
            );
            text(h, "ms1\tViolins");
            engine_asset_name(h, 11);
            assert_eq!(hr(h).engine.assets.get("ms1").unwrap().r.name, "Violins");
            engine_destroy(h);
        }
    }
}
