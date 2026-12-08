//! Asset import exports (crates/formats/src/assets): one run per import, independent of any engine
//! instance. JS starts a run with its place (target, oscillator, mode), writes each file's path and
//! bytes, then reads results back: report JSON in text, a preset's patch text, bytes (embedded
//! wavetable text or a MIDI file) in out, and PCM buffers.
//!
//! Safety: `job` must be a pointer returned by `assets_job_new` and not yet freed.

use crate::formats::MAX_PATH;
use bass_synth_formats::assets::batch::{Batch, Options, Target};
use bass_synth_formats::assets::note;
use bass_synth_formats::assets::wavetable::Mode;
use bass_synth_formats::preset::batch::MAX_ARCHIVE_BYTES;
use core::mem::take;

pub struct AssetJob {
    input: Vec<u8>,
    path: Vec<u8>,
    text: Vec<u8>,
    patch: Vec<u8>,
    out: Vec<u8>,
    bufs: Vec<Vec<f32>>,
    batch: Batch,
}

#[no_mangle]
pub extern "C" fn assets_job_new() -> *mut AssetJob {
    Box::into_raw(Box::new(AssetJob {
        input: Vec::new(),
        path: Vec::new(),
        text: Vec::new(),
        patch: Vec::new(),
        out: Vec::new(),
        bufs: Vec::new(),
        batch: Batch::new(Options::default()),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn assets_job_free(job: *mut AssetJob) {
    if !job.is_null() {
        drop(Box::from_raw(job));
    }
}

/// Input bytes buffer of `len` bytes (null when larger than an import may be).
#[no_mangle]
pub unsafe extern "C" fn assets_job_input(job: *mut AssetJob, len: usize) -> *mut u8 {
    let j = &mut *job;
    if len > MAX_ARCHIVE_BYTES {
        return core::ptr::null_mut();
    }
    j.input = vec![0; len];
    j.input.as_mut_ptr()
}

/// UTF-8 path (or typed text) buffer of `len` bytes.
#[no_mangle]
pub unsafe extern "C" fn assets_job_path(job: *mut AssetJob, len: usize) -> *mut u8 {
    let j = &mut *job;
    j.path = vec![0; len.min(MAX_PATH)];
    j.path.as_mut_ptr()
}

/// Starts a run. `target`: 0 auto (page-wide), 1 wavetable, 2 sample, 3 noise, 4 impulse response. `osc`: 0..2. `mode`:
/// wavetable import mode code (0 auto, 1 pitch average, 2 zero snap, 3 follow, 4 frequency estimate,
/// 5..8 FFT 256..2048, 9 single cycle, 10 split at `split` samples).
#[no_mangle]
pub unsafe extern "C" fn assets_begin(job: *mut AssetJob, target: u32, osc: u32, mode: u32, split: u32) {
    let j = &mut *job;
    j.batch = Batch::new(Options {
        target: Target::from_code(target),
        osc: osc.min(2) as usize,
        mode: Mode::from_code(mode, split as usize),
    });
    j.bufs.clear();
}

/// Whether the file at the path written with `assets_job_path` (of `size` bytes) should be read.
#[no_mangle]
pub unsafe extern "C" fn assets_wants(job: *mut AssetJob, size: usize) -> u32 {
    let j = &mut *job;
    let path = String::from_utf8_lossy(&j.path).into_owned();
    u32::from(j.batch.wants(&path, size))
}

/// Queues the input bytes under the path written with `assets_job_path`; returns the queue length.
#[no_mangle]
pub unsafe extern "C" fn assets_add(job: *mut AssetJob) -> usize {
    let j = &mut *job;
    let path = String::from_utf8_lossy(&take(&mut j.path)).into_owned();
    j.batch.add(&path, take(&mut j.input))
}

/// Imports the next item: 1 with its results in place, 0 when the run is done.
#[no_mangle]
pub unsafe extern "C" fn assets_next(job: *mut AssetJob) -> u32 {
    let j = &mut *job;
    let Some(o) = j.batch.next_item() else {
        j.text.clear();
        j.patch.clear();
        j.out.clear();
        j.bufs.clear();
        return 0;
    };
    j.text = o.json.into_bytes();
    j.patch = o.patch.unwrap_or_default().into_bytes();
    j.out = o.bytes;
    j.bufs = o.bufs;
    1
}

/// Ends the run: text = {"kept": n, "lines": [what was left out]}.
#[no_mangle]
pub unsafe extern "C" fn assets_finish(job: *mut AssetJob) -> usize {
    let j = &mut *job;
    j.text = j.batch.summary_json().into_bytes();
    j.batch = Batch::new(j.batch.options());
    j.bufs.clear();
    j.text.len()
}

/// The cycle-length field: typed text in the path buffer -> samples per cycle (0 when it is neither
/// a 1-4 digit number from 32 to 9999 nor a note name), with its description in text.
#[no_mangle]
pub unsafe extern "C" fn assets_split_parse(job: *mut AssetJob) -> u32 {
    let j = &mut *job;
    let typed = String::from_utf8_lossy(&j.path).into_owned();
    match note::parse_split(&typed) {
        Some(n) => {
            j.text = note::split_label(n).into_bytes();
            n as u32
        }
        None => {
            j.text.clear();
            0
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn assets_text_ptr(job: *const AssetJob) -> *const u8 {
    (&*job).text.as_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn assets_text_len(job: *const AssetJob) -> usize {
    (&*job).text.len()
}

#[no_mangle]
pub unsafe extern "C" fn assets_patch_ptr(job: *const AssetJob) -> *const u8 {
    (&*job).patch.as_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn assets_patch_len(job: *const AssetJob) -> usize {
    (&*job).patch.len()
}

#[no_mangle]
pub unsafe extern "C" fn assets_out_ptr(job: *const AssetJob) -> *const u8 {
    (&*job).out.as_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn assets_out_len(job: *const AssetJob) -> usize {
    (&*job).out.len()
}

#[no_mangle]
pub unsafe extern "C" fn assets_buf_ptr(job: *const AssetJob, i: usize) -> *const f32 {
    (&*job).bufs.get(i).map_or(core::ptr::null(), |b| b.as_ptr())
}

#[no_mangle]
pub unsafe extern "C" fn assets_buf_len(job: *const AssetJob, i: usize) -> usize {
    (&*job).bufs.get(i).map_or(0, Vec::len)
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe fn fill(ptr: *mut u8, b: &[u8]) {
        core::slice::from_raw_parts_mut(ptr, b.len()).copy_from_slice(b);
    }

    unsafe fn text(job: *const AssetJob) -> String {
        String::from_utf8((&*job).text.clone()).unwrap()
    }

    #[test]
    fn a_run_reports_each_item_and_the_summary() {
        unsafe {
            let job = assets_job_new();
            assets_begin(job, 0, 0, 0, 0);
            let tun = b"[Tuning]\nnote 60=6000\n";
            let path = b"Tunings/flat.tun";
            fill(assets_job_path(job, path.len()), path);
            assert_eq!(assets_wants(job, tun.len()), 1);
            fill(assets_job_path(job, path.len()), path);
            fill(assets_job_input(job, tun.len()), tun);
            assert_eq!(assets_add(job), 1);
            assert_eq!(assets_next(job), 1);
            assert!(text(job).starts_with("{\"kind\":\"tuning\""), "{}", text(job));
            assert_eq!(assets_buf_len(job, 0), 128);
            assert!(assets_buf_ptr(job, 1).is_null());
            assert_eq!(assets_next(job), 0);
            assert!(assets_finish(job) > 0);
            assert!(text(job).starts_with("{\"kept\":1,"));
            assert!(assets_job_input(job, MAX_ARCHIVE_BYTES + 1).is_null());

            let typed = b"C0";
            fill(assets_job_path(job, typed.len()), typed);
            assert_eq!(assets_split_parse(job), 1348);
            assert!(text(job).starts_with("1348 samples per cycle"));
            fill(assets_job_path(job, 3), b"abc");
            assert_eq!(assets_split_parse(job), 0);
            assets_job_free(job);
        }
    }
}
