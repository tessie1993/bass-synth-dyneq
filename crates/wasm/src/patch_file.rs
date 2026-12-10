//! Patch file exports: the page hands a file's text over and gets a file's text back; the formats live in
//! `bass_synth_formats::patch_file`.
//!
//! Safety: `ptr` must be a pointer returned by `engine_create` and not yet destroyed.

use crate::WasmHost;
use bass_synth_dsp::live_state::is_live_state;
use bass_synth_formats::patch_file::{self, PatchFile};

const MAX_FILE_BYTES: usize = 1 << 22;

/// The file buffer, resized to `len` bytes for the text of the next call (null when larger than a patch file may be).
#[no_mangle]
pub unsafe extern "C" fn patch_file_buf(ptr: *mut WasmHost, len: usize) -> *mut u8 {
    let host = &mut *ptr;
    if len > MAX_FILE_BYTES {
        return core::ptr::null_mut();
    }
    host.patch_file = vec![0; len];
    host.patch_file.as_mut_ptr()
}

/// The file buffer as the last call left it.
#[no_mangle]
pub unsafe extern "C" fn patch_file_ptr(ptr: *const WasmHost) -> *const u8 {
    let host = &*ptr;
    host.patch_file.as_ptr()
}

fn parsed(host: &WasmHost) -> Option<PatchFile> {
    core::str::from_utf8(&host.patch_file).ok().and_then(patch_file::parse)
}

/// Most floats `patch_file_inspect` writes.
pub const INSPECT_LEN: usize = 4096;

/// What the file buffer holds: 0 not a patch file, 1 bare patch text, 2 patch text in the JSON wrapper.
/// For 2 the ext PCM buffer gets [factory preset index or -1 (none in the bank), 1 when the file lists its locks, lock count, lock ids...].
#[no_mangle]
pub unsafe extern "C" fn patch_file_inspect(ptr: *mut WasmHost) -> u32 {
    let host = &mut *ptr;
    let Some(file) = parsed(host) else { return 0 };
    let presets = bass_synth_dsp::presets::NUM_PRESETS as i64;
    let index = file.preset_index.filter(|&i| (0..presets).contains(&i));
    let locks = file.locks.as_deref().unwrap_or(&[]);
    let n = locks.len().min(INSPECT_LEN - 3);
    host.ext_pcm[0] = index.map_or(-1.0, |i| i as f32);
    host.ext_pcm[1] = file.locks.is_some() as u32 as f32;
    host.ext_pcm[2] = n as f32;
    for (slot, &id) in host.ext_pcm[3..3 + n].iter_mut().zip(locks) {
        *slot = id as f32;
    }
    if file.wrapped {
        2
    } else {
        1
    }
}

/// Loads the sound of the file in the file buffer; 1 on success, 0 (engine untouched) when it is not a patch file.
#[no_mangle]
pub unsafe extern "C" fn patch_file_load(ptr: *mut WasmHost) -> u32 {
    let host = &mut *ptr;
    let ok = match parsed(host) {
        Some(file) => patch_file::load(&mut host.engine, &file),
        None => false,
    };
    host.engine.write_telemetry(&mut host.telemetry);
    ok as u32
}

/// Writes the engine's sound as a patch file into the file buffer and returns its length. The name is the
/// first `name_len` bytes of the file buffer, the locked param ids the first `lock_count` ext PCM floats.
#[no_mangle]
pub unsafe extern "C" fn patch_file_write(
    ptr: *mut WasmHost,
    name_len: usize,
    preset_index: u32,
    lock_count: usize,
) -> usize {
    let host = &mut *ptr;
    let name_len = name_len.min(host.patch_file.len());
    let name = String::from_utf8_lossy(&host.patch_file[..name_len]).into_owned();
    let lock_count = lock_count.min(host.ext_pcm.len());
    let locks: Vec<u32> = host.ext_pcm[..lock_count]
        .iter()
        .filter(|v| **v >= 0.0)
        .map(|&v| v as u32)
        .collect();
    let text = patch_file::write(&name, preset_index, &locks, &host.engine.export_patch());
    host.patch_file = text.into_bytes();
    host.patch_file.len()
}

/// 1 for performance state (wheels, transport, HOLD, analyzer pause): not saved in patches and left alone
/// when a snapshot is restored.
#[no_mangle]
pub extern "C" fn param_is_live(id: u32) -> u32 {
    is_live_state(id) as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{engine_create, engine_destroy, engine_get_param};

    fn hr<'a>(h: *mut WasmHost) -> &'a mut WasmHost {
        unsafe { &mut *h }
    }

    unsafe fn put(h: *mut WasmHost, text: &str) {
        let p = patch_file_buf(h, text.len());
        core::ptr::copy_nonoverlapping(text.as_ptr(), p, text.len());
    }

    #[test]
    fn files_are_recognised_loaded_and_written_back() {
        unsafe {
            let h = engine_create(48_000.0);
            put(h, "nonsense");
            assert_eq!(patch_file_inspect(h), 0);
            assert_eq!(patch_file_load(h), 0);

            put(h, "BSP8\n0=0.25\n");
            assert_eq!(patch_file_inspect(h), 1);
            assert_eq!(patch_file_load(h), 1);
            assert_eq!(engine_get_param(h, 0), 0.25);

            for old in [
                "BSP7\n0=0.5\n",
                r#"{"patch":"BSP7\n0=0.5\n"}"#,
                r#"{"presetIndex":-1,"locks":[182],"params":{"0":0.5,"300":4}}"#,
            ] {
                put(h, old);
                assert_eq!(patch_file_inspect(h), 0, "{old}");
                assert_eq!(patch_file_load(h), 0, "{old}");
                assert_eq!(engine_get_param(h, 0), 0.25, "{old}");
            }

            put(h, "My Patch");
            hr(h).ext_pcm[0] = 182.0;
            let outside = bass_synth_dsp::presets::NUM_PRESETS as u32 + 2;
            let n = patch_file_write(h, 8, outside, 1);
            let text = String::from_utf8(hr(h).patch_file.clone()).unwrap();
            assert_eq!(text.len(), n);
            assert_eq!(patch_file_ptr(h), hr(h).patch_file.as_ptr());
            assert!(text.contains("\"name\": \"My Patch\""), "{text}");
            assert_eq!(patch_file_inspect(h), 2);
            assert_eq!(
                &hr(h).ext_pcm[..4],
                &[-1.0, 1.0, 1.0, 182.0],
                "an index past the bank is no factory preset"
            );
            put(h, "Banked");
            let len = patch_file_write(h, 6, 2, 0);
            assert_eq!(hr(h).patch_file.len(), len);
            assert_eq!(patch_file_inspect(h), 2);
            assert_eq!(hr(h).ext_pcm[0], 2.0, "index 2 is a factory preset");
            put(h, "My Patch");
            hr(h).ext_pcm[0] = 182.0;
            patch_file_write(h, 8, outside, 1);
            assert_eq!(patch_file_load(h), 1);
            assert_eq!(engine_get_param(h, 0), 0.25);

            assert!(patch_file_buf(h, MAX_FILE_BYTES + 1).is_null());
            engine_destroy(h);
        }
    }

    #[test]
    fn live_state_is_reported() {
        for id in [4, 8, 422, 1512, 1513, 1800, 1801] {
            assert_eq!(param_is_live(id), 1, "param {id}");
        }
        for id in [0, 3, 182, 800, 1500, 1506, 1510] {
            assert_eq!(param_is_live(id), 0, "param {id}");
        }
    }
}
