//! Zero-dependency WebAssembly C-ABI bridge for `bass-synth-dsp`.
//! Runs directly inside a Web Audio `AudioWorkletProcessor` or `ScriptProcessorNode`
//! with zero JS glue dependencies and zero heap allocations per audio block!
//!
//! Safety: all `ptr` arguments must be valid non-null pointers returned by `engine_create`.

#![allow(clippy::missing_safety_doc)]

use bass_synth_dsp::BassSynthEngine;

const MAX_BLOCK: usize = 2048;
const TELEMETRY_LEN: usize = bass_synth_dsp::TELEMETRY_LEN;
const BAND_CURVE_LEN: usize = 128;
const WT_PREVIEW_LEN: usize = 64;
const EXT_PCM_MAX: usize = 65536;
const USER_PCM_MAX: usize = 262144;
const TEXT_BUF_LEN: usize = 32768;
const SAMPLE_VIEW_LEN: usize = 1536;
const FILTER_CURVE_LEN: usize = 2 * bass_synth_dsp::filter::CURVE_BINS;

pub struct WasmHost {
    engine: BassSynthEngine,
    out_l: Vec<f32>,
    out_r: Vec<f32>,
    telemetry: Vec<f32>,
    band_curve: Vec<f32>,
    wt_preview: Vec<f32>,
    sample_view: Vec<f32>,
    ext_pcm: Vec<f32>,
    text: Vec<u8>,
    filter_curve: Vec<f32>,
}

#[no_mangle]
pub extern "C" fn engine_create(sample_rate: f32) -> *mut WasmHost {
    let engine = BassSynthEngine::new(sample_rate);
    let mut telemetry = vec![0.0; TELEMETRY_LEN];
    engine.write_telemetry(&mut telemetry);
    let host = Box::new(WasmHost {
        engine,
        out_l: vec![0.0; MAX_BLOCK],
        out_r: vec![0.0; MAX_BLOCK],
        telemetry,
        band_curve: vec![0.0; BAND_CURVE_LEN],
        wt_preview: vec![0.0; WT_PREVIEW_LEN],
        sample_view: vec![0.0; SAMPLE_VIEW_LEN],
        ext_pcm: vec![0.0; USER_PCM_MAX],
        text: vec![0; TEXT_BUF_LEN],
        filter_curve: vec![0.0; FILTER_CURVE_LEN],
    });
    Box::into_raw(host)
}

#[no_mangle]
pub unsafe extern "C" fn engine_destroy(ptr: *mut WasmHost) {
    if !ptr.is_null() {
        drop(Box::from_raw(ptr));
    }
}

#[no_mangle]
pub unsafe extern "C" fn engine_process(ptr: *mut WasmHost, frames: usize) {
    let host = &mut *ptr;
    let n = frames.min(MAX_BLOCK);
    host.engine.process_block(&mut host.out_l[..n], &mut host.out_r[..n]);
    host.engine.write_telemetry(&mut host.telemetry);
}

#[no_mangle]
pub unsafe extern "C" fn engine_out_l_ptr(ptr: *const WasmHost) -> *const f32 {
    (*ptr).out_l.as_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn engine_out_r_ptr(ptr: *const WasmHost) -> *const f32 {
    (*ptr).out_r.as_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn engine_telemetry_ptr(ptr: *const WasmHost) -> *const f32 {
    (*ptr).telemetry.as_ptr()
}

#[no_mangle]
pub extern "C" fn engine_telemetry_len() -> usize {
    TELEMETRY_LEN
}

#[no_mangle]
pub unsafe extern "C" fn engine_refresh_telemetry(ptr: *mut WasmHost) {
    let host = &mut *ptr;
    host.engine.eq.refresh_eq_curves();
    host.engine.write_telemetry(&mut host.telemetry);
}

#[no_mangle]
pub unsafe extern "C" fn engine_band_curve_ptr(ptr: *mut WasmHost, band_idx: u32) -> *const f32 {
    let host = &mut *ptr;
    host.engine.eq.write_band_curve(band_idx as usize, &mut host.band_curve);
    host.band_curve.as_ptr()
}

/// Magnitude response (dB) of filter 1 or 2 for its current base settings: 128 log-spaced bins from 20 Hz to
/// 20 kHz for the left channel, then 128 for the right.
#[no_mangle]
pub unsafe extern "C" fn engine_filter_curve_ptr(ptr: *mut WasmHost, filter_idx: u32) -> *const f32 {
    let host = &mut *ptr;
    let e = &host.engine;
    let f = (filter_idx as usize).min(1);
    let p = if f == 0 { &e.filter1_params } else { &e.filter2_params };
    bass_synth_dsp::filter::write_curve_db(p, &e.filter_extra[f], e.sample_rate, &mut host.filter_curve);
    host.filter_curve.as_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn engine_sc_curve_ptr(ptr: *mut WasmHost, module: u32) -> *const f32 {
    let host = &mut *ptr;
    host.engine.sc_curve(module as usize, &mut host.band_curve);
    host.band_curve.as_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn engine_wt_preview_ptr(ptr: *mut WasmHost, bank: u32, frame: u32) -> *const f32 {
    let host = &mut *ptr;
    host.engine.get_wavetable_preview(bank as usize, frame as usize, &mut host.wt_preview);
    host.wt_preview.as_ptr()
}

/// kind 0: 768 min/max pairs; kind 1: 64 x 24 spectrogram.
#[no_mangle]
pub unsafe extern "C" fn engine_sample_view_ptr(ptr: *mut WasmHost, bank: u32, kind: u32) -> *const f32 {
    let host = &mut *ptr;
    host.engine.sample_view(bank as usize, kind, &mut host.sample_view);
    host.sample_view.as_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn engine_ext_pcm_ptr(ptr: *mut WasmHost) -> *mut f32 {
    (*ptr).ext_pcm.as_mut_ptr()
}

#[no_mangle]
pub extern "C" fn engine_ext_pcm_max() -> usize {
    EXT_PCM_MAX
}

#[no_mangle]
pub unsafe extern "C" fn engine_analyze_ext_pcm(ptr: *mut WasmHost, len: usize) {
    let host = &mut *ptr;
    let n = len.min(EXT_PCM_MAX);
    host.engine.eq.analyzer.analyze_external_source_pcm(&host.ext_pcm[..n]);
    host.engine.write_telemetry(&mut host.telemetry);
}

/// Copy `len` samples from the ext PCM buffer into user sample `slot`.
#[no_mangle]
pub unsafe extern "C" fn engine_load_user_sample(ptr: *mut WasmHost, slot: u32, len: usize, cycles: f32) {
    let host = &mut *ptr;
    let n = len.min(USER_PCM_MAX);
    host.engine.load_user_sample(slot as usize, &host.ext_pcm[..n], cycles);
}

/// Longest user sample the PCM buffer can carry (the analyzer limit stays `engine_ext_pcm_max`).
#[no_mangle]
pub extern "C" fn engine_user_pcm_max() -> usize {
    USER_PCM_MAX
}

/// Build wavetable slot `slot` (0 = User, 1..3 = content table of OSC A/B/C) from 16 x 1024 samples.
#[no_mangle]
pub unsafe extern "C" fn engine_load_user_wavetable_slot(ptr: *mut WasmHost, slot: u32) {
    let host = &mut *ptr;
    host.engine.load_user_wavetable_slot(slot as usize, &host.ext_pcm[..16 * 1024]);
}

/// Build the user wavetable bank from 16 x 1024 samples in the ext PCM buffer.
#[no_mangle]
pub unsafe extern "C" fn engine_load_user_wavetable(ptr: *mut WasmHost) {
    let host = &mut *ptr;
    host.engine.load_user_wavetable(&host.ext_pcm[..16 * 1024]);
}

/// Writes LFO `lfo`'s graph blob (on, grid x, grid y, n, then x/y/curve triples) to the ext PCM buffer; returns its length.
#[no_mangle]
pub unsafe extern "C" fn engine_get_lfo_graph(ptr: *mut WasmHost, lfo: u32) -> usize {
    let host = &mut *ptr;
    host.engine.lfo_graph_blob(lfo as usize, &mut host.ext_pcm)
}

/// Reads a graph blob of `len` floats from the ext PCM buffer into LFO `lfo`. Returns 1 on success.
#[no_mangle]
pub unsafe extern "C" fn engine_set_lfo_graph(ptr: *mut WasmHost, lfo: u32, len: usize) -> u32 {
    let host = &mut *ptr;
    let n = len.min(EXT_PCM_MAX);
    host.engine.set_lfo_graph_blob(lfo as usize, &host.ext_pcm[..n]) as u32
}

#[no_mangle]
pub unsafe extern "C" fn engine_note_on(ptr: *mut WasmHost, note: u32, vel: f32) {
    (*ptr).engine.note_on((note & 0x7F) as u8, vel);
}

#[no_mangle]
pub unsafe extern "C" fn engine_note_off(ptr: *mut WasmHost, note: u32) {
    (*ptr).engine.note_off((note & 0x7F) as u8);
}

#[no_mangle]
pub unsafe extern "C" fn engine_note_off_vel(ptr: *mut WasmHost, note: u32, vel: f32) {
    (*ptr).engine.note_off_velocity((note & 0x7F) as u8, vel);
}

#[no_mangle]
pub unsafe extern "C" fn engine_all_notes_off(ptr: *mut WasmHost) {
    (*ptr).engine.all_notes_off();
}

#[no_mangle]
pub unsafe extern "C" fn engine_set_param(ptr: *mut WasmHost, id: u32, val: f32) {
    let host = &mut *ptr;
    host.engine.set_param(id, val);
    if id >= 400 {
        host.engine.write_telemetry(&mut host.telemetry);
    }
}

#[no_mangle]
pub unsafe extern "C" fn engine_get_param(ptr: *const WasmHost, id: u32) -> f32 {
    (*ptr).engine.get_param(id)
}

#[no_mangle]
pub unsafe extern "C" fn engine_load_preset(ptr: *mut WasmHost, index: u32) {
    let host = &mut *ptr;
    host.engine.apply_preset(index as usize);
    host.engine.write_telemetry(&mut host.telemetry);
}

/// the reference synth's Init preset.
#[no_mangle]
pub unsafe extern "C" fn engine_init_patch(ptr: *mut WasmHost) {
    let host = &mut *ptr;
    host.engine.init_patch();
    host.engine.write_telemetry(&mut host.telemetry);
}

/// MAutoDynamicEq Auto-EQ & Utility actions:
/// 0 = EQUALIZE, 1 = SEPARATE, 2 = REMOVE RESONANCES,
/// 3 = Toggle Analyze Source, 4 = Toggle Analyze Target,
/// 5 = Swap Source & Target, 6 = Reset Analysis,
/// 7 = Swap Band Gains, 8 = Invert Band Gains, 9 = Reset EQ Bands,
/// 10..14 = Load Source Reference Profile (0..4)
#[no_mangle]
pub unsafe extern "C" fn engine_eq_action(ptr: *mut WasmHost, action: u32) {
    let host = &mut *ptr;
    match action {
        0 => host.engine.eq.trigger_auto_eq(0),
        1 => host.engine.eq.trigger_auto_eq(1),
        2 => host.engine.eq.trigger_auto_eq(2),
        3 => {
            let next = !host.engine.eq.analyzer.analyzing_source;
            host.engine.eq.analyzer.start_analyze_source(next);
        }
        4 => {
            let next = !host.engine.eq.analyzer.analyzing_target;
            host.engine.eq.analyzer.start_analyze_target(next);
        }
        5 => host.engine.eq.analyzer.swap_source_and_target(),
        6 => host.engine.eq.analyzer.reset_analysis(),
        7 => host.engine.eq.swap_all_gains(),
        8 => host.engine.eq.invert_all_gains(),
        9 => host.engine.eq.reset_bands(),
        10..=14 => host.engine.eq.analyzer.load_source_profile((action - 10) as u8),
        _ => {}
    }
    host.engine.eq.refresh_eq_curves();
    host.engine.write_telemetry(&mut host.telemetry);
}

fn write_text(host: &mut WasmHost, text: &str) -> usize {
    let n = text.len().min(TEXT_BUF_LEN);
    host.text[..n].copy_from_slice(&text.as_bytes()[..n]);
    n
}

/// Shared UTF-8 scratch buffer for preset names and patch text.
#[no_mangle]
pub unsafe extern "C" fn engine_text_ptr(ptr: *mut WasmHost) -> *mut u8 {
    (*ptr).text.as_mut_ptr()
}

#[no_mangle]
pub extern "C" fn engine_text_max() -> usize {
    TEXT_BUF_LEN
}

#[no_mangle]
pub extern "C" fn engine_preset_count() -> usize {
    bass_synth_dsp::presets::NUM_PRESETS
}

/// Writes "name\ncategory" into the text buffer and returns its byte length.
#[no_mangle]
pub unsafe extern "C" fn engine_preset_info(ptr: *mut WasmHost, index: u32) -> usize {
    let p = bass_synth_dsp::presets::load_preset(index as usize);
    let mut text = String::from(p.name);
    text.push('\n');
    text.push_str(p.category);
    write_text(&mut *ptr, &text)
}

#[no_mangle]
pub unsafe extern "C" fn engine_export_patch(ptr: *mut WasmHost) -> usize {
    let host = &mut *ptr;
    let text = host.engine.export_patch();
    write_text(host, &text)
}

/// Reads `len` bytes of patch text from the text buffer. Returns 1 on success.
#[no_mangle]
pub unsafe extern "C" fn engine_import_patch(ptr: *mut WasmHost, len: usize) -> u32 {
    let host = &mut *ptr;
    let n = len.min(TEXT_BUF_LEN);
    let ok = match core::str::from_utf8(&host.text[..n]) {
        Ok(text) => {
            let text = text.to_owned();
            host.engine.import_patch(&text)
        }
        Err(_) => false,
    };
    host.engine.write_telemetry(&mut host.telemetry);
    ok as u32
}

// ---- clip MIDI tools: params at [0, 16), then notes as (start, len, pitch, vel, selected) quintuples ----
const MT_PARAMS: usize = 16;
const MT_MAX_NOTES: usize = 256;
static mut MT_BUF: [f32; MT_PARAMS + 5 * MT_MAX_NOTES] = [0.0; MT_PARAMS + 5 * MT_MAX_NOTES];

#[no_mangle]
pub extern "C" fn miditool_buf_ptr() -> *mut f32 {
    core::ptr::addr_of_mut!(MT_BUF) as *mut f32
}

/// Runs tool `tool` over `n` notes in the buffer and writes the result back; returns the note count.
#[no_mangle]
pub unsafe extern "C" fn miditool_run(tool: u32, n: u32, clip_len: u32, root: u32, scale: u32, seed: u32, max_notes: u32) -> u32 {
    use bass_synth_dsp::miditools::{run, MtCtx, MtNote};
    let buf = &mut *core::ptr::addr_of_mut!(MT_BUF);
    let n = (n as usize).min(MT_MAX_NOTES);
    let notes: Vec<MtNote> = (0..n)
        .map(|i| {
            let q = &buf[MT_PARAMS + 5 * i..MT_PARAMS + 5 * i + 5];
            MtNote { start: q[0] as i32, len: q[1] as i32, pitch: q[2] as i32, vel: q[3] as i32, sel: q[4] >= 0.5 }
        })
        .collect();
    let params: [f32; MT_PARAMS] = buf[..MT_PARAMS].try_into().unwrap_or([0.0; MT_PARAMS]);
    let ctx = MtCtx { clip_len: clip_len as i32, root: (root % 12) as i32, scale: scale as usize, seed, max_notes: (max_notes as usize).min(MT_MAX_NOTES) };
    let out = run(tool, &ctx, &params, &notes);
    for (i, m) in out.iter().enumerate().take(MT_MAX_NOTES) {
        let q = &mut buf[MT_PARAMS + 5 * i..MT_PARAMS + 5 * i + 5];
        q.copy_from_slice(&[m.start as f32, m.len as f32, m.pitch as f32, m.vel as f32, m.sel as u32 as f32]);
    }
    out.len().min(MT_MAX_NOTES) as u32
}

/// 1 when `pitch` belongs to scale `scale` in key `root`.
#[no_mangle]
pub extern "C" fn miditool_in_scale(root: u32, scale: u32, pitch: u32) -> u32 {
    let ctx = bass_synth_dsp::miditools::MtCtx { clip_len: 1, root: (root % 12) as i32, scale: scale as usize, seed: 0, max_notes: 0 };
    bass_synth_dsp::miditools::in_scale(&ctx, pitch as i32) as u32
}
