//! File-format exports: preset / shape / zip import runs and WAV read / write. Independent of any
//! engine instance: JS creates a job, writes bytes into its buffers, calls one export and reads the
//! results back through the ptr / len accessors.
//!
//! Safety: `job` must be a pointer returned by `formats_job_new` and not yet freed.

use bass_synth_dsp::wavetable::{WT_FRAMES, WT_SIZE};
use bass_synth_formats::preset::batch::{Batch, MAX_ARCHIVE_BYTES};
use bass_synth_formats::user_presets::{self, UserPreset};
use bass_synth_formats::wav::{self, SampleFormat};
use bass_synth_formats::wavetable_blob;
use core::fmt::Write;
use core::mem::take;

const BUFS: usize = 8;
pub const MAX_PATH: usize = 4096;
const MAX_PCM: usize = 1 << 28;

pub struct FormatsJob {
    pub(crate) input: Vec<u8>,
    pub(crate) path: Vec<u8>,
    pub(crate) text: Vec<u8>,
    patch: Vec<u8>,
    pub(crate) out: Vec<u8>,
    pub(crate) bufs: Vec<Vec<f32>>,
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

/// Imports the next queued preset or shape: 1 with the report JSON in text, the patch text and the
/// PCM buffers (wavetables at their own frame count, samples) the JSON refers to; 0 when the run is
/// done.
#[no_mangle]
pub unsafe extern "C" fn formats_import_next(job: *mut FormatsJob) -> u32 {
    let j = &mut *job;
    j.patch.clear();
    j.text.clear();
    let Some(out) = j.batch.next_item() else { return 0 };
    j.text = out.json.into_bytes();
    j.patch = out.patch.unwrap_or_default().into_bytes();
    j.out.clear();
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

/// Buffers 0..channels (one decoded channel each) -> their average in buffer 0; returns its length.
#[no_mangle]
pub unsafe extern "C" fn formats_downmix(job: *mut FormatsJob, channels: usize) -> usize {
    let j = &mut *job;
    let n = channels.clamp(1, BUFS);
    let (mono, rest) = j.bufs.split_at_mut(1);
    let mono = &mut mono[0];
    for ch in &rest[..n - 1] {
        mono.iter_mut().zip(ch).for_each(|(m, s)| *m += *s);
    }
    mono.iter_mut().for_each(|m| *m /= n as f32);
    mono.len()
}

/// Stored user preset list in input -> out = the list as clean stored text; returns the number of presets.
#[no_mangle]
pub unsafe extern "C" fn formats_user_presets_open(job: *mut FormatsJob) -> usize {
    let j = &mut *job;
    let list = user_presets::parse(&String::from_utf8_lossy(&take(&mut j.input)));
    j.out = user_presets::write(&list).into_bytes();
    list.len()
}

/// Adds the patch text in input to the open list under path = "name\ncategory\nauthor\ndescription\ntags\norigin"
/// (lines after the name may be left out or empty; tags tab separated; origin "imported" for the importer), saved
/// at `now` ms: out = the new list, text = the name it is stored under; returns that name's byte length, 0 for no
/// name. Metadata left empty is kept from a preset of the same name.
#[no_mangle]
pub unsafe extern "C" fn formats_user_presets_put(job: *mut FormatsJob, now: f64) -> usize {
    let j = &mut *job;
    let path = String::from_utf8_lossy(&j.path).into_owned();
    let mut lines = path.split('\n');
    let mut next = || lines.next().unwrap_or("");
    let name = user_presets::clean_name(next());
    if !name.is_empty() {
        let mut list = user_presets::parse(&String::from_utf8_lossy(&j.out));
        let patch = String::from_utf8_lossy(&take(&mut j.input)).into_owned();
        let category = Some(user_presets::clean_text(next())).filter(|c| !c.is_empty());
        let (author, description) = (user_presets::clean_text(next()), user_presets::clean_text(next()));
        let tags = user_presets::clean_tags(next().split('\t').map(String::from));
        let imported = next() == "imported";
        let modified = if now.is_finite() { now.max(0.0) } else { 0.0 };
        user_presets::put_keeping(
            &mut list,
            UserPreset {
                name: name.clone(),
                patch,
                category,
                author,
                description,
                tags,
                modified,
                imported,
                ..UserPreset::default()
            },
        );
        j.out = user_presets::write(&list).into_bytes();
    }
    j.text = name.into_bytes();
    j.text.len()
}

/// Removes the preset called path from the open list: out = the new list; returns 1 when there was one.
#[no_mangle]
pub unsafe extern "C" fn formats_user_presets_remove(job: *mut FormatsJob) -> u32 {
    let j = &mut *job;
    let mut list = user_presets::parse(&String::from_utf8_lossy(&j.out));
    let removed = user_presets::remove(&mut list, &String::from_utf8_lossy(&j.path));
    j.out = user_presets::write(&list).into_bytes();
    removed as u32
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

#[cfg(test)]
mod tests {
    use super::*;

    unsafe fn fill(ptr: *mut u8, s: &str) {
        core::slice::from_raw_parts_mut(ptr, s.len()).copy_from_slice(s.as_bytes());
    }

    unsafe fn out(job: *const FormatsJob) -> String {
        String::from_utf8((&*job).out.clone()).unwrap()
    }

    #[test]
    fn channels_mix_down_to_their_average() {
        unsafe {
            let job = formats_job_new();
            for (i, ch) in [[1.0f32, 0.0, -1.0], [0.0, 0.5, -1.0]].iter().enumerate() {
                core::slice::from_raw_parts_mut(formats_job_buf_reserve(job, i, 3), 3).copy_from_slice(ch);
            }
            assert_eq!(formats_downmix(job, 2), 3);
            assert_eq!((&*job).bufs[0], [0.5, 0.25, -1.0]);
            assert_eq!(formats_downmix(job, 0), 3);
            assert_eq!((&*job).bufs[0], [0.5, 0.25, -1.0]);
            formats_job_free(job);
        }
    }

    #[test]
    fn user_presets_are_put_and_removed_in_the_open_list() {
        unsafe {
            let job = formats_job_new();
            let stored = r#"[{"name":"Zed","patch":"z"},{"junk":1}]"#;
            fill(formats_job_input(job, stored.len()), stored);
            assert_eq!(formats_user_presets_open(job), 1);
            assert_eq!(out(job), r#"[{"name":"Zed","patch":"z"}]"#);

            let path = "  Acid \nBass";
            fill(formats_job_path(job, path.len()), path);
            fill(formats_job_input(job, 1), "a");
            assert_eq!(formats_user_presets_put(job, 0.0), 4);
            assert_eq!((&*job).text, b"Acid");
            assert_eq!(
                out(job),
                r#"[{"name":"Acid","patch":"a","category":"Bass"},{"name":"Zed","patch":"z"}]"#
            );

            let path = "Acid\n\nMe\nA line\nWarm\tdark \t\nimported";
            fill(formats_job_path(job, path.len()), path);
            fill(formats_job_input(job, 1), "b");
            assert_eq!(formats_user_presets_put(job, 1234.5), 4);
            assert_eq!(
                out(job),
                r#"[{"name":"Acid","patch":"b","category":"Bass","author":"Me","description":"A line","tags":["Warm","dark"],"modified":1234,"origin":"imported"},{"name":"Zed","patch":"z"}]"#
            );

            fill(formats_job_path(job, 2), "  ");
            assert_eq!(formats_user_presets_put(job, 0.0), 0);
            fill(formats_job_path(job, 3), "Zed");
            assert_eq!(formats_user_presets_remove(job), 1);
            assert_eq!(formats_user_presets_remove(job), 0);
            assert!(out(job).starts_with(r#"[{"name":"Acid","patch":"b","category":"Bass","author":"Me","#));
            assert!(!out(job).contains("Zed"));
            formats_job_free(job);
        }
    }
}
