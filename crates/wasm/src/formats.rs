//! File-format exports: preset / shape / zip import runs and WAV read / write. Independent of any
//! engine instance: JS creates a job, writes bytes into its buffers, calls one export and reads the
//! results back through the ptr / len accessors.
//!
//! Safety: `job` must be a pointer returned by `formats_job_new` and not yet freed.

use bass_synth_dsp::wavetable::{WT_FRAMES, WT_SIZE};
use bass_synth_formats::preset::batch::{Batch, MAX_ARCHIVE_BYTES};
use bass_synth_formats::wav::{self, SampleFormat};
use bass_synth_formats::wavetable_blob;
use core::fmt::Write;
use core::mem::take;

const BUFS: usize = 8;
const MAX_PATH: usize = 4096;
const MAX_PCM: usize = 1 << 28;

pub struct FormatsJob {
    input: Vec<u8>,
    path: Vec<u8>,
    text: Vec<u8>,
    patch: Vec<u8>,
    out: Vec<u8>,
    bufs: Vec<Vec<f32>>,
    batch: Batch,
}

#[no_mangle]
pub extern "C" fn formats_job_new() -> *mut FormatsJob {
    Box::into_raw(Box::new(FormatsJob {
        input: Vec::new(),
        path: Vec::new(),
        text: Vec::new(),
        patch: Vec::new(),
        out: Vec::new(),
        bufs: vec![Vec::new(); BUFS],
        batch: Batch::new(),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn formats_job_free(job: *mut FormatsJob) {
    if !job.is_null() {
        drop(Box::from_raw(job));
    }
}

/// Input bytes buffer of `len` bytes (null when larger than an import may be).
#[no_mangle]
pub unsafe extern "C" fn formats_job_input(job: *mut FormatsJob, len: usize) -> *mut u8 {
    let j = &mut *job;
    if len > MAX_ARCHIVE_BYTES {
        return core::ptr::null_mut();
    }
    j.input = vec![0; len];
    j.input.as_mut_ptr()
}

/// UTF-8 relative path of the next file added to an import run.
#[no_mangle]
pub unsafe extern "C" fn formats_job_path(job: *mut FormatsJob, len: usize) -> *mut u8 {
    let j = &mut *job;
    j.path = vec![0; len.min(MAX_PATH)];
    j.path.as_mut_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn formats_job_buf_reserve(job: *mut FormatsJob, i: usize, len: usize) -> *mut f32 {
    let j = &mut *job;
    match j.bufs.get_mut(i) {
        Some(b) if len <= MAX_PCM => {
            *b = vec![0.0; len];
            b.as_mut_ptr()
        }
        _ => core::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn formats_job_buf_ptr(job: *const FormatsJob, i: usize) -> *const f32 {
    (&*job).bufs.get(i).map_or(core::ptr::null(), |b| b.as_ptr())
}

#[no_mangle]
pub unsafe extern "C" fn formats_job_buf_len(job: *const FormatsJob, i: usize) -> usize {
    (&*job).bufs.get(i).map_or(0, Vec::len)
}

#[no_mangle]
pub unsafe extern "C" fn formats_job_text_ptr(job: *const FormatsJob) -> *const u8 {
    (*job).text.as_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn formats_job_text_len(job: *const FormatsJob) -> usize {
    (*job).text.len()
}

#[no_mangle]
pub unsafe extern "C" fn formats_job_patch_ptr(job: *const FormatsJob) -> *const u8 {
    (*job).patch.as_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn formats_job_patch_len(job: *const FormatsJob) -> usize {
    (*job).patch.len()
}

#[no_mangle]
pub unsafe extern "C" fn formats_job_out_ptr(job: *const FormatsJob) -> *const u8 {
    (*job).out.as_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn formats_job_out_len(job: *const FormatsJob) -> usize {
    (*job).out.len()
}

/// Largest file (zip archives included) an import run reads.
#[no_mangle]
pub extern "C" fn formats_import_max_bytes() -> usize {
    MAX_ARCHIVE_BYTES
}

/// Whether the file at the path written with `formats_job_path` (of `size` bytes) should be read and added.
#[no_mangle]
pub unsafe extern "C" fn formats_import_wants(job: *mut FormatsJob, size: usize) -> u32 {
    let j = &mut *job;
    let path = String::from_utf8_lossy(&j.path).into_owned();
    u32::from(j.batch.wants(&path, size))
}

/// Queues the input bytes under the path written with `formats_job_path`; returns the queue length.
#[no_mangle]
pub unsafe extern "C" fn formats_import_add(job: *mut FormatsJob) -> usize {
    let j = &mut *job;
    let path = String::from_utf8_lossy(&take(&mut j.path)).into_owned();
    j.batch.add(&path, take(&mut j.input))
}

/// Imports the next queued preset or shape: 1 with the report JSON in text, the patch text, the PCM
/// buffers (wavetables, samples) the JSON refers to and the wavetables' storage text in out; 0 when
/// the run is done.
#[no_mangle]
pub unsafe extern "C" fn formats_import_next(job: *mut FormatsJob) -> u32 {
    let j = &mut *job;
    j.patch.clear();
    j.text.clear();
    let Some(out) = j.batch.next_item() else { return 0 };
    j.text = out.json.into_bytes();
    j.patch = out.patch.unwrap_or_default().into_bytes();
    j.out = out.tables.into_bytes();
    let mut pcm = out.bufs.into_iter();
    for slot in j.bufs.iter_mut() {
        *slot = pcm.next().unwrap_or_default();
    }
    1
}

#[no_mangle]
pub unsafe extern "C" fn formats_import_pending(job: *const FormatsJob) -> usize {
    (*job).batch.pending()
}

/// Ends the run: text = {"kept": n, "lines": [what was left out]}; the next file starts a new run.
#[no_mangle]
pub unsafe extern "C" fn formats_import_finish(job: *mut FormatsJob) -> usize {
    let j = &mut *job;
    j.text = j.batch.summary_json().into_bytes();
    j.batch = Batch::new();
    j.text.len()
}

/// WAV input -> buffer 0 = mono PCM, text = {"sampleRate","channels","frames","frameSize"}; 1 on success,
/// 0 with the error message in text.
#[no_mangle]
pub unsafe extern "C" fn formats_wav_decode(job: *mut FormatsJob) -> u32 {
    let j = &mut *job;
    let input = take(&mut j.input);
    let mut text = String::new();
    let ok = match wav::decode(&input) {
        Ok(w) => {
            let _ = write!(
                text,
                "{{\"sampleRate\":{},\"channels\":{},\"frames\":{},\"frameSize\":{}}}",
                w.sample_rate,
                w.channels,
                w.pcm.len(),
                w.frame_size
            );
            j.bufs[0] = w.pcm;
            1
        }
        Err(e) => {
            text.push_str(e);
            0
        }
    };
    j.text = text.into_bytes();
    ok
}

/// Buffers 0..channels -> WAV bytes in out. `format`: 16, 24, 32 (integer) or 3 (32-bit float).
#[no_mangle]
pub unsafe extern "C" fn formats_wav_encode(job: *mut FormatsJob, channels: usize, rate: u32, format: u32) -> usize {
    let j = &mut *job;
    let f = SampleFormat::from_code(format).unwrap_or(SampleFormat::Int16);
    let chans: Vec<&[f32]> = j.bufs.iter().take(channels.clamp(1, BUFS)).map(Vec::as_slice).collect();
    j.out = wav::encode(&chans, rate, f);
    j.out.len()
}

/// Stored wavetable text in input -> buffers 0..n = the tables, text = n bytes, the oscillator of each.
#[no_mangle]
pub unsafe extern "C" fn formats_tables_unpack(job: *mut FormatsJob) -> usize {
    let j = &mut *job;
    let input = take(&mut j.input);
    let tables = wavetable_blob::unpack(&String::from_utf8_lossy(&input), WT_FRAMES * WT_SIZE);
    j.text = tables.iter().map(|t| t.0 as u8).collect();
    let n = tables.len();
    for (slot, t) in j.bufs.iter_mut().zip(tables) {
        *slot = t.1;
    }
    n
}
