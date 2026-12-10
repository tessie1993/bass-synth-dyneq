//! CONVOLVE impulse exports. The page thread's engine-less instance prepares kernels (`conv_job_*`:
//! resampling, shaping, normalising and the partition spectra, all off the audio thread); the
//! worklet's engine says what it needs (`engine_conv_request`) and takes the kernel in chunks
//! (`engine_conv_stage*`), so no single message holds the audio thread for long.
//!
//! Safety: `job` must come from `conv_job_new` and not be freed; `ptr` from `engine_create`.

use crate::WasmHost;
use bass_synth_dsp::conv_host::IrRef;
use bass_synth_dsp::fx::convolve::builtin::{BUILTINS, BUILTIN_NAMES};
use bass_synth_dsp::fx::convolve::prepare::{self, Report, Shape};
use bass_synth_dsp::fx::convolve::{self, IrSource};
use std::fmt::Write;

/// Longest source the page hands over per channel (imports are cut to `prepare::MAX_SECONDS` at
/// their own rate; this leaves room for 192 kHz files).
const SOURCE_MAX_FRAMES: usize = 192_000 * 5;

pub struct ConvJob {
    src: Vec<f32>,
    frames: usize,
    chans: usize,
    rate: f32,
    blob: Vec<f32>,
    text: Vec<u8>,
}

#[no_mangle]
pub extern "C" fn conv_job_new() -> *mut ConvJob {
    Box::into_raw(Box::new(ConvJob {
        src: Vec::new(),
        frames: 0,
        chans: 0,
        rate: 0.0,
        blob: Vec::new(),
        text: Vec::new(),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn conv_job_free(job: *mut ConvJob) {
    if !job.is_null() {
        drop(Box::from_raw(job));
    }
}

/// Buffer for an imported impulse: `frames` left samples then, with `chans` 2, `frames` right
/// ones, at `rate` Hz. Null when longer than the page may send.
#[no_mangle]
pub unsafe extern "C" fn conv_job_source(job: *mut ConvJob, frames: usize, chans: u32, rate: f32) -> *mut f32 {
    let j = &mut *job;
    if frames == 0 || frames > SOURCE_MAX_FRAMES {
        return core::ptr::null_mut();
    }
    j.chans = chans.clamp(1, 2) as usize;
    j.frames = frames;
    j.rate = bass_synth_dsp::resample::recording_rate(rate);
    j.src = vec![0.0; frames * j.chans];
    j.src.as_mut_ptr()
}

fn report_json(r: &Report, source: &str) -> String {
    let mut s = String::from("{\"source\":");
    let _ = write!(s, "\"{}\"", source.replace(['"', '\\'], ""));
    let _ = write!(
        s,
        ",\"seconds\":{},\"channels\":{},\"cut\":{},\"gainDb\":{},\"silent\":{}}}",
        num(r.seconds),
        r.channels,
        num(r.cut_from_s.unwrap_or(0.0)),
        num(r.gain_db),
        r.silent
    );
    s
}

fn num(v: f32) -> String {
    if v.is_finite() {
        format!("{}", (v * 1000.0).round() / 1000.0)
    } else {
        "0".into()
    }
}

/// Prepares the kernel for an engine at `sr`: built-in `ir` (below `USER_IR_BASE`) or the source
/// PCM, shaped by SIZE, MIN PHASE, ATTACK, DECAY and DAMP. Returns the blob length (0 when there is
/// nothing to prepare); the report JSON is in the job text.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn conv_job_prepare(
    job: *mut ConvJob,
    ir: f32,
    sr: f32,
    size: f32,
    min_phase: u32,
    attack: f32,
    decay: f32,
    damp: f32,
) -> usize {
    let j = &mut *job;
    let shape = Shape {
        size: size.clamp(prepare::SIZE_MIN, prepare::SIZE_MAX),
        min_phase: min_phase != 0,
        attack: attack.clamp(0.0, 1.0),
        decay: decay.clamp(prepare::DECAY_MIN, 1.0),
        damp: damp.clamp(0.0, 1.0),
    };
    let sr = if sr.is_finite() {
        sr.clamp(8000.0, 384_000.0)
    } else {
        48_000.0
    };
    let (kernel, report, source) = match IrSource::from_param(ir) {
        IrSource::Builtin(i) => {
            let (k, r) = convolve::builtin_kernel(i, sr, &shape);
            (k, r, BUILTIN_NAMES[i])
        }
        IrSource::User(_) => {
            if j.src.is_empty() {
                j.blob.clear();
                j.text.clear();
                return 0;
            }
            let chans: Vec<Vec<f32>> = j.src.chunks(j.frames).take(j.chans).map(|c| c.to_vec()).collect();
            let (k, r) = convolve::kernel_from_pcm(&chans, j.rate, sr, &shape);
            (k, r, "import")
        }
    };
    j.blob = kernel.to_blob();
    j.text = report_json(&report, source).into_bytes();
    j.blob.len()
}

#[no_mangle]
pub unsafe extern "C" fn conv_job_blob_ptr(job: *const ConvJob) -> *const f32 {
    let j = &*job;
    j.blob.as_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn conv_job_text_ptr(job: *const ConvJob) -> *const u8 {
    let j = &*job;
    j.text.as_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn conv_job_text_len(job: *const ConvJob) -> usize {
    let j = &*job;
    j.text.len()
}

/// Frees the source and the blob once the page has sent them on.
#[no_mangle]
pub unsafe extern "C" fn conv_job_clear(job: *mut ConvJob) {
    let j = &mut *job;
    j.src = Vec::new();
    j.blob = Vec::new();
}

#[no_mangle]
pub extern "C" fn conv_builtin_count() -> u32 {
    BUILTINS as u32
}

// --- the worklet engine ---

/// What CONVOLVE needs prepared: 0 when nothing, else the request token, with [token, impulse,
/// size, min phase, attack, decay, damp, sample rate, built-in to play when the impulse is a
/// missing import] in the ext buffer. Also drops kernels the audio thread let go of.
#[no_mangle]
pub unsafe extern "C" fn engine_conv_request(ptr: *mut WasmHost) -> u32 {
    let host = &mut *ptr;
    let Some(req) = host.engine.conv_request() else {
        return 0;
    };
    let (ir, fallback) = match req.source {
        IrSource::Builtin(i) => (i as f32, i as f32),
        IrSource::User(id) => {
            let r = host.engine.conv.reference.clone();
            let (name, secs) = r
                .filter(|r| r.id == id)
                .map_or((String::new(), 0.0), |r| (r.name, r.seconds));
            (id as f32, convolve::builtin::fallback_for(&name, secs) as f32)
        }
    };
    let s = req.shape;
    let rec = [
        req.token as f32,
        ir,
        s.size,
        s.min_phase as u32 as f32,
        s.attack,
        s.decay,
        s.damp,
        req.sample_rate,
        fallback,
    ];
    host.ext_pcm[..rec.len()].copy_from_slice(&rec);
    req.token
}

/// Room for the kernel of request `token`, `len` floats; 1 when it fits.
#[no_mangle]
pub unsafe extern "C" fn engine_conv_stage(ptr: *mut WasmHost, token: u32, len: usize) -> u32 {
    let host = &mut *ptr;
    host.engine.conv_stage(token, len) as u32
}

/// Copies `len` floats from the source PCM buffer (`engine_pcm_in_reserve`) into the staged
/// kernel at `at`; 1 when they fit.
#[no_mangle]
pub unsafe extern "C" fn engine_conv_stage_write(ptr: *mut WasmHost, at: usize, len: usize) -> u32 {
    let host = &mut *ptr;
    let n = len.min(host.pcm_in.len());
    host.engine.conv_stage_write(at, &host.pcm_in[..n]) as u32
}

/// Installs the staged kernel with its report; `missing` is the imported impulse it stands in for
/// (0 when it is the one asked for). 1 when it was taken.
#[no_mangle]
pub unsafe extern "C" fn engine_conv_stage_install(
    ptr: *mut WasmHost,
    seconds: f32,
    channels: u32,
    cut_from: f32,
    gain_db: f32,
    missing: u32,
) -> u32 {
    let host = &mut *ptr;
    let report = Report {
        channels: channels.clamp(1, 2) as usize,
        seconds,
        cut_from_s: (cut_from > 0.0).then_some(cut_from),
        gain_db,
        silent: false,
    };
    host.engine
        .conv_stage_install(report, (missing != 0).then_some(missing)) as u32
}

/// Sets the reference the patch keeps for the imported impulse in use from `len` bytes of text
/// (`id TAB hash TAB seconds TAB channels TAB name`) in the text buffer; 0 bytes clears it.
#[no_mangle]
pub unsafe extern "C" fn engine_conv_set_ref(ptr: *mut WasmHost, len: usize) -> u32 {
    let host = &mut *ptr;
    let n = len.min(host.text.len());
    let r = core::str::from_utf8(&host.text[..n]).ok().and_then(IrRef::parse);
    let ok = r.is_some() || n == 0;
    host.engine.conv_set_reference(r);
    ok as u32
}

/// The reference of the imported impulse in the patch, as text in the text buffer; its length.
#[no_mangle]
pub unsafe extern "C" fn engine_conv_ref(ptr: *mut WasmHost) -> usize {
    let host = &mut *ptr;
    let text = host
        .engine
        .conv
        .reference
        .as_ref()
        .map(IrRef::to_text)
        .unwrap_or_default();
    crate::write_text(host, &text)
}

/// The IMPULSE status line: the notice, else loading, else the length played (and where it was cut).
pub(crate) fn conv_status_line(e: &bass_synth_dsp::BassSynthEngine, out: &mut String) {
    out.clear();
    if let Some(n) = &e.conv.notice {
        out.push_str(n);
        return;
    }
    let conv = e.fx.conv_module().convolver();
    if conv.pending() || conv.state().is_some_and(|s| s.swapping()) {
        out.push_str("Loading impulse…");
        return;
    }
    let playing = conv.state().is_some_and(|s| s.has_kernel());
    let Some(r) = e.conv.report.as_ref().filter(|r| playing && r.seconds > 0.0) else {
        return;
    };
    let _ = write!(
        out,
        "{:.2} s {}",
        r.seconds,
        if r.channels == 2 { "stereo" } else { "mono" }
    );
    if let Some(cut) = r.cut_from_s.filter(|c| *c > 0.0) {
        let _ = write!(out, " · cut from {cut:.1} s (longest {} s)", num(prepare::MAX_SECONDS));
    }
}

/// What the module plays, as JSON in the text buffer: state (none, preparing, fading, playing),
/// seconds, channels, cut (seconds it was cut from, 0 when whole), notice.
#[no_mangle]
pub unsafe extern "C" fn engine_conv_status(ptr: *mut WasmHost) -> usize {
    let host = &mut *ptr;
    let e = &host.engine;
    let conv = e.fx.conv_module().convolver();
    let state = match conv.state() {
        _ if conv.pending() => "preparing",
        Some(s) if s.swapping() => "fading",
        Some(s) if s.has_kernel() => "playing",
        _ => "none",
    };
    let mut s = format!("{{\"state\":\"{state}\"");
    if let Some(r) = &e.conv.report {
        let _ = write!(
            s,
            ",\"seconds\":{},\"channels\":{},\"cut\":{}",
            num(r.seconds),
            r.channels,
            num(r.cut_from_s.unwrap_or(0.0))
        );
    }
    let _ = write!(s, ",\"maxSeconds\":{}", num(prepare::MAX_SECONDS));
    if let Some(n) = &e.conv.notice {
        s.push_str(",\"notice\":\"");
        s.push_str(&n.replace(['"', '\\'], "'"));
        s.push('"');
    }
    s.push('}');
    crate::write_text(host, &s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{engine_create, engine_destroy, engine_pcm_in_reserve, engine_process, engine_set_param};

    #[test]
    fn the_status_line_is_empty_until_something_plays_and_a_notice_wins() {
        unsafe {
            let e = engine_create(48_000.0);
            let mut s = String::from("old");
            conv_status_line(&(*e).engine, &mut s);
            assert_eq!(s, "");
            (*e).engine.conv.notice = Some("Impulse missing".into());
            conv_status_line(&(*e).engine, &mut s);
            assert_eq!(s, "Impulse missing");
            engine_destroy(e);
        }
    }

    #[test]
    fn the_page_prepares_and_the_worklet_installs_in_chunks() {
        unsafe {
            let e = engine_create(48_000.0);
            engine_set_param(e, 2176, 1.0);
            let token = engine_conv_request(e);
            assert!(token > 0);
            let rec = (&*e).ext_pcm[..9].to_vec();
            assert_eq!(rec[0], token as f32);
            let job = conv_job_new();
            let n = conv_job_prepare(job, rec[1], rec[7], rec[2], rec[3] as u32, rec[4], rec[5], rec[6]);
            assert!(n > 0);
            let blob = core::slice::from_raw_parts(conv_job_blob_ptr(job), n).to_vec();
            let text =
                String::from_utf8(core::slice::from_raw_parts(conv_job_text_ptr(job), conv_job_text_len(job)).to_vec())
                    .unwrap();
            assert!(text.starts_with("{\"source\":\"Room\""), "{text}");
            assert_eq!(engine_conv_stage(e, token, n), 1);
            for (i, chunk) in blob.chunks(65_536).enumerate() {
                let p = engine_pcm_in_reserve(e, chunk.len());
                core::slice::from_raw_parts_mut(p, chunk.len()).copy_from_slice(chunk);
                assert_eq!(engine_conv_stage_write(e, i * 65_536, chunk.len()), 1);
            }
            assert_eq!(engine_conv_stage_install(e, 0.5, 2, 0.0, -3.0, 0), 1);
            assert_eq!(engine_conv_request(e), 0, "nothing more to prepare");
            engine_process(e, 128);
            let len = engine_conv_status(e);
            let h = &*e;
            let status = String::from_utf8(h.text[..len].to_vec()).unwrap();
            assert!(status.contains("\"state\":\"playing\""), "{status}");
            conv_job_free(job);
            engine_destroy(e);
        }
    }

    #[test]
    fn an_imported_impulse_reference_round_trips_and_names_its_fallback() {
        unsafe {
            let e = engine_create(48_000.0);
            engine_set_param(e, 2176, 1.0);
            engine_set_param(e, 2177, 20.0);
            let text = b"20\tabcdef\t0.4\t1\tVocal Booth";
            {
                let h = &mut *e;
                h.text[..text.len()].copy_from_slice(text);
            }
            assert_eq!(engine_conv_set_ref(e, text.len()), 1);
            let len = engine_conv_ref(e);
            {
                let h = &*e;
                assert_eq!(&h.text[..len], &text[..]);
            }
            assert!(engine_conv_request(e) > 0);
            let h = &*e;
            assert_eq!(h.ext_pcm[8], convolve::builtin::ROOM as f32);
            engine_destroy(e);
        }
    }
}
