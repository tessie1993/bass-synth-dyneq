//! Zero-dependency WebAssembly C-ABI bridge for `bass-synth-dsp`.
//! Runs directly inside a Web Audio `AudioWorkletProcessor`
//! with zero JS glue dependencies and zero heap allocations per audio block!
//!
//! Safety: all `ptr` arguments must be valid non-null pointers returned by `engine_create`.

#![allow(clippy::missing_safety_doc)]

mod assets;
mod clip_rec;
mod clips;
mod conv;
mod curves;
mod device_store;
mod env;
mod formats;
mod harm_edit;
mod ids;
mod keys;
mod knob;
mod lanes;
mod layout;
mod lfo;
mod library;
mod multisample;
mod osc_panel;
mod osc_view;
mod phone_nav;
mod preset_browser;

use bass_synth_dsp::resample::{self, MAX_SAMPLE_FRAMES};
use bass_synth_dsp::wavetable;
use bass_synth_dsp::BassSynthEngine;

mod capture;
mod eq_areas;
mod matrix;
mod mod_assign;
mod notices;
mod rules;
mod shell;
mod tables;
mod ui_law;
mod ui_tables;
mod wt_doc;
mod wt_edit;
mod wt_sized;

mod midi;
mod patch_file;
mod roll;
mod seq_rack;
mod seq_text;

mod history;
mod snapshot;
mod views;

#[cfg(feature = "rec")]
mod rec;
#[cfg(feature = "rec")]
mod rec_doc;
#[cfg(feature = "rec")]
mod rec_job;

const MAX_BLOCK: usize = 2048;
/// Inputs the queue holds without growing.
const INPUT_QUEUE: usize = 1024;
const TELEMETRY_LEN: usize = bass_synth_dsp::TELEMETRY_LEN;
const BAND_CURVE_LEN: usize = 128;
const WT_PREVIEW_LEN: usize = 64;
const EXT_PCM_MAX: usize = 65536;
const USER_PCM_MAX: usize = 262144;
const TEXT_BUF_LEN: usize = 32768;
const SAMPLE_VIEW_LEN: usize = 1536;
const FILTER_CURVE_LEN: usize = 2 * bass_synth_dsp::filter::CURVE_BINS;
const WT_TABLE_LEN: usize = wavetable::WT_FRAMES * wavetable::WT_SIZE;
/// Most harmonics per frame `engine_wavetable_additive` reads.
const WT_HARMONICS: usize = wavetable::WT_SIZE / 2;
const SEQ_LOG_FLOATS: usize = bass_synth_dsp::seqlog::SEQ_LOG_LEN * bass_synth_dsp::seqlog::SEQ_EVENT_FLOATS;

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
    pcm_in: Vec<f32>,
    shape_cycles: f32,
    capture: bass_synth_dsp::capture::Capture,
    patch_file: Vec<u8>,
    midi: bass_synth_dsp::midi_map::MidiMap,
    seq_log: Vec<f32>,
    osc_displays: [bass_synth_dsp::osc_view::OscDisplay; 3],
    osc_gesture: u32,
    /// Knob drags in progress, by `engine_knob` target: gesture state next to the knob law, not a value.
    knob_drags: Vec<(u32, bass_synth_dsp::knob::Knob)>,
    /// Inputs waiting for their sample, the sample the next block starts at, and the page's last output
    /// timestamp (audio-context s, performance ms).
    inputs: bass_synth_dsp::params::InputQueue,
    clock: u64,
    time_ref: Option<(f64, f64)>,
}

#[no_mangle]
pub extern "C" fn engine_create(sample_rate: f32) -> *mut WasmHost {
    let mut engine = BassSynthEngine::new(sample_rate);
    // The page prepares CONVOLVE impulses on its own thread (conv.rs), never the audio callback.
    engine.conv.inline = false;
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
        pcm_in: Vec::new(),
        shape_cycles: 0.0,
        capture: bass_synth_dsp::capture::Capture::new(MAX_BLOCK),
        patch_file: Vec::new(),
        midi: bass_synth_dsp::midi_map::MidiMap::new(),
        seq_log: vec![0.0; SEQ_LOG_FLOATS],
        osc_displays: std::array::from_fn(bass_synth_dsp::osc_view::OscDisplay::for_osc),
        osc_gesture: 0,
        knob_drags: Vec::with_capacity(4),
        inputs: bass_synth_dsp::params::InputQueue::with_capacity(INPUT_QUEUE),
        clock: 0,
        time_ref: None,
    });
    Box::into_raw(host)
}

#[no_mangle]
pub unsafe extern "C" fn engine_destroy(ptr: *mut WasmHost) {
    if !ptr.is_null() {
        drop(Box::from_raw(ptr));
    }
}

/// Renders a block of `frames` samples. Each queued input is applied at its sample in the block: the block renders
/// up to it, the input applies, the rest renders on.
#[no_mangle]
pub unsafe extern "C" fn engine_process(ptr: *mut WasmHost, frames: usize) {
    let host = &mut *ptr;
    let n = frames.min(MAX_BLOCK);
    let start = host.clock;
    let mut pos = 0;
    while let Some((off, input)) = host.inputs.pop_due(start, n) {
        if off > pos {
            host.engine
                .process_captured(&mut host.capture, &mut host.out_l[pos..off], &mut host.out_r[pos..off]);
            pos = off;
        }
        apply_input(host, input);
    }
    if pos < n {
        host.engine
            .process_captured(&mut host.capture, &mut host.out_l[pos..n], &mut host.out_r[pos..n]);
    }
    host.clock = start + n as u64;
    host.engine.write_telemetry(&mut host.telemetry);
}

fn apply_input(host: &mut WasmHost, input: bass_synth_dsp::params::Input) {
    host.engine.apply_input(input);
    if let bass_synth_dsp::midi_map::MidiAction::Param { id, .. } = input {
        host.engine.write_param_telemetry(id, &mut host.telemetry);
    }
}

/// Sets param `id` now, with the telemetry it moves.
pub(crate) fn set_param(host: &mut WasmHost, id: u32, val: f32) {
    host.engine.set_param(id, val);
    host.engine.write_param_telemetry(id, &mut host.telemetry);
}

/// The sample an input made at page time `event_ms` applies at: from the last `engine_time_ref`, else the start of
/// the next block.
pub(crate) fn input_frame(host: &WasmHost, event_ms: f64) -> u64 {
    host.time_ref
        .and_then(|(ctx, perf)| bass_synth_dsp::params::event_frame(event_ms, ctx, perf, host.engine.sample_rate))
        .unwrap_or(host.clock)
}

/// Queues `input` for the sample `at`.
pub(crate) fn schedule(host: &mut WasmHost, at: u64, input: bass_synth_dsp::params::Input) {
    host.inputs.push(at, input);
}

/// Sample the block about to render starts at (the worklet's `currentFrame`).
#[no_mangle]
pub unsafe extern "C" fn engine_clock(ptr: *mut WasmHost, frame: f64) {
    if frame.is_finite() && frame >= 0.0 {
        (*ptr).clock = frame as u64;
    }
}

/// The page's output timestamp: audio-context time `context_s` was output at performance time `perf_ms`. Inputs
/// that follow carry their own performance time.
#[no_mangle]
pub unsafe extern "C" fn engine_time_ref(ptr: *mut WasmHost, context_s: f64, perf_ms: f64) {
    (*ptr).time_ref = (context_s.is_finite() && perf_ms.is_finite()).then_some((context_s, perf_ms));
}

/// Applies every queued input now, in order (while the audio is off no block renders them).
#[no_mangle]
pub unsafe extern "C" fn engine_inputs_flush(ptr: *mut WasmHost) {
    let host = &mut *ptr;
    while let Some(input) = host.inputs.pop_any() {
        apply_input(host, input);
    }
}

/// A key of the page's keyboard at page time `event_ms`: `on` 1 plays `note` at `vel` (as `engine_note_on`), 0
/// releases it (release velocity `vel`, or none when negative).
#[no_mangle]
pub unsafe extern "C" fn engine_key(ptr: *mut WasmHost, note: u32, on: u32, vel: f32, event_ms: f64) {
    use bass_synth_dsp::midi_map::MidiAction;
    let host = &mut *ptr;
    let note = (note & 0x7F) as u8;
    let input = if on != 0 {
        MidiAction::NoteOn {
            note,
            velocity: key_velocity(vel),
        }
    } else {
        MidiAction::NoteOff {
            note,
            velocity: (vel >= 0.0).then_some(vel),
        }
    };
    let at = input_frame(host, event_ms);
    schedule(host, at, input);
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

/// Moves the notes the clip player and the arp sent to the voices since the last call into the buffer at
/// `engine_seq_log_ptr`, oldest first, four floats each: age in samples, note, velocity (0 = note off),
/// source (1 clip, 2 arp). Returns how many events it wrote.
#[no_mangle]
pub unsafe extern "C" fn engine_seq_log_drain(ptr: *mut WasmHost) -> usize {
    let host = &mut *ptr;
    host.engine.seq_log.drain(&mut host.seq_log)
}

#[no_mangle]
pub unsafe extern "C" fn engine_seq_log_ptr(ptr: *const WasmHost) -> *const f32 {
    (*ptr).seq_log.as_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn engine_band_curve_ptr(ptr: *mut WasmHost, band_idx: u32) -> *const f32 {
    let host = &mut *ptr;
    host.engine.eq.write_band_curve(band_idx as usize, &mut host.band_curve);
    host.band_curve.as_ptr()
}

/// Right / side channel EQ curves: 128 static bins, then 128 live bins (telemetry 128..384 hold
/// the left / mid ones).
#[no_mangle]
pub unsafe extern "C" fn engine_eq_curve_rs_ptr(ptr: *const WasmHost) -> *const f32 {
    (*ptr).engine.eq.curve_rs_db.as_ptr()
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
    host.engine
        .get_wavetable_preview(bank as usize, frame as usize, &mut host.wt_preview);
    host.wt_preview.as_ptr()
}

/// The cycle oscillator `osc` plays through its warps at WT POS, `WT_PREVIEW` floats, for the 2D view.
#[no_mangle]
pub unsafe extern "C" fn engine_osc_cycle_ptr(ptr: *mut WasmHost, osc: u32) -> *const f32 {
    let host = &mut *ptr;
    host.engine.osc_cycle_preview(osc as usize, &mut host.wt_preview);
    host.wt_preview.as_ptr()
}

/// Point of that cycle where a note starts (PHASE).
#[no_mangle]
pub unsafe extern "C" fn engine_osc_phase_mark(ptr: *mut WasmHost, osc: u32) -> u32 {
    (*ptr).engine.osc_phase_mark(osc as usize, WT_PREVIEW_LEN) as u32
}

/// 1 while oscillator `osc` shows its WARP Var fader.
#[no_mangle]
pub unsafe extern "C" fn engine_osc_warp_var_shown(ptr: *mut WasmHost, osc: u32) -> u32 {
    (*ptr).engine.warp_var_shown(osc as usize) as u32
}

/// SWAP WARPS on oscillator `osc`: (id, value) pairs into the ext buffer; returns the pair count.
#[no_mangle]
pub unsafe extern "C" fn engine_osc_warp_swap(ptr: *mut WasmHost, osc: u32) -> usize {
    let host = &mut *ptr;
    let pairs = host.engine.warp_swap_changes(osc as usize);
    for (k, &(id, v)) in pairs.iter().enumerate() {
        host.ext_pcm[2 * k] = id as f32;
        host.ext_pcm[2 * k + 1] = v;
    }
    pairs.len()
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

/// Copy `len` samples recorded at `rate` Hz from the ext PCM buffer into user sample `slot`; MIDI 36 plays it
/// at its own speed.
#[no_mangle]
pub unsafe extern "C" fn engine_load_user_sample_at(ptr: *mut WasmHost, slot: u32, len: usize, rate: f32) {
    engine_load_user_sample(ptr, slot, len, sample_cycles(len.min(USER_PCM_MAX), rate));
}

/// Noise sample for the NOISE oscillator's Sample type from the source PCM buffer
/// (`engine_pcm_in_reserve`): `frames` left samples, then `frames` right ones when `channels` is 2.
#[no_mangle]
pub unsafe extern "C" fn engine_load_noise_sample(ptr: *mut WasmHost, frames: usize, channels: u32, rate: f32) {
    let host = &mut *ptr;
    let chans = channels.clamp(1, 2) as usize;
    let n = frames
        .min(bass_synth_formats::assets::batch::NOISE_MAX_FRAMES)
        .min(host.pcm_in.len() / chans);
    let (left, rest) = host.pcm_in.split_at(n);
    let right = if chans == 2 { &rest[..n] } else { &[][..] };
    host.engine.load_noise_asset(left, right, rate);
}

/// Tuning-file offsets (semitones, MIDI notes 0..127) from the ext PCM buffer; `len` below 128 clears.
#[no_mangle]
pub unsafe extern "C" fn engine_set_tuning(ptr: *mut WasmHost, len: usize) {
    let host = &mut *ptr;
    let n = len.min(bass_synth_dsp::tuning::TUNING_NOTES);
    let h = &mut *host;
    h.engine.set_tuning_named(&h.ext_pcm[..n], None);
}

/// Periods of C2 (MIDI 36) in `len` samples at `rate` Hz.
fn sample_cycles(len: usize, rate: f32) -> f32 {
    65.40639 * len as f32 / rate.max(1.0)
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
    let h = &mut *host;
    h.engine.load_wavetable_asset(slot as usize, &h.ext_pcm[..16 * 1024]);
}

/// Build the content wavetable of OSC A/B/C (`osc` 0..2) from 16 x 1024 samples in the ext PCM buffer.
#[no_mangle]
pub unsafe extern "C" fn engine_load_content_wavetable(ptr: *mut WasmHost, osc: u32) {
    engine_load_user_wavetable_slot(ptr, 1 + osc.min(2));
}

/// Build the user wavetable bank from 16 x 1024 samples in the ext PCM buffer.
#[no_mangle]
pub unsafe extern "C" fn engine_load_user_wavetable(ptr: *mut WasmHost) {
    let h = &mut *ptr;
    h.engine.load_wavetable_asset(0, &h.ext_pcm[..16 * 1024]);
}

// Imported audio goes in at its own length and rate through the source PCM buffer
// (`engine_pcm_in_reserve`); the shaped result comes back in the ext PCM buffer.

/// Sizes the source PCM buffer for `len` floats (at most 10 minutes at 48 kHz); returns its pointer.
#[no_mangle]
pub unsafe extern "C" fn engine_pcm_in_reserve(ptr: *mut WasmHost, len: usize) -> *mut f32 {
    let host = &mut *ptr;
    host.pcm_in.clear();
    host.pcm_in.resize(len.min(MAX_SAMPLE_FRAMES), 0.0);
    host.pcm_in.as_mut_ptr()
}

#[no_mangle]
pub extern "C" fn engine_pcm_in_max() -> usize {
    MAX_SAMPLE_FRAMES
}

#[no_mangle]
pub unsafe extern "C" fn engine_pcm_in_free(ptr: *mut WasmHost) {
    (*ptr).pcm_in = Vec::new();
}

/// User sample from `len` source floats at `src_rate`: band-limited to at most the user PCM limit,
/// normalised, into the ext PCM buffer. Returns its length; `engine_shape_cycles` gives the
/// fundamental cycles it holds at `root_hz`.
#[no_mangle]
pub unsafe extern "C" fn engine_shape_user_sample(
    ptr: *mut WasmHost,
    len: usize,
    src_rate: f32,
    root_hz: f32,
) -> usize {
    let host = &mut *ptr;
    let n = len.min(host.pcm_in.len());
    let (pcm, cycles) = resample::shape_user_sample(&host.pcm_in[..n], src_rate, USER_PCM_MAX, root_hz);
    host.ext_pcm[..pcm.len()].copy_from_slice(&pcm);
    host.shape_cycles = cycles;
    pcm.len()
}

#[no_mangle]
pub unsafe extern "C" fn engine_shape_cycles(ptr: *const WasmHost) -> f32 {
    (*ptr).shape_cycles
}

/// Analyser input at `dst_rate` (0: this engine's rate) from `len` source floats at `src_rate`,
/// into the ext PCM buffer; returns its length (at most `engine_ext_pcm_max`).
#[no_mangle]
pub unsafe extern "C" fn engine_analysis_pcm(ptr: *mut WasmHost, len: usize, src_rate: f32, dst_rate: f32) -> usize {
    let host = &mut *ptr;
    let n = len.min(host.pcm_in.len());
    let dst = if dst_rate >= 8000.0 {
        dst_rate
    } else {
        host.engine.sample_rate
    };
    let pcm = resample::analysis_pcm(&host.pcm_in[..n], src_rate, dst, EXT_PCM_MAX);
    host.ext_pcm[..pcm.len()].copy_from_slice(&pcm);
    pcm.len()
}

/// User wavetable sliced from `len` source floats (16 frames across the recording) into the ext PCM buffer.
#[no_mangle]
pub unsafe extern "C" fn engine_wavetable_from_pcm(ptr: *mut WasmHost, len: usize) -> usize {
    let host = &mut *ptr;
    let n = len.min(host.pcm_in.len());
    let t = wavetable::table_from_recording(&host.pcm_in[..n]);
    host.ext_pcm[..WT_TABLE_LEN].copy_from_slice(&t);
    WT_TABLE_LEN
}

/// Content-pack wavetable: `len` source floats as `frames` frames of `frame_len` to 16 x 1024 in the ext PCM buffer.
#[no_mangle]
pub unsafe extern "C" fn engine_wavetable_from_frames(
    ptr: *mut WasmHost,
    len: usize,
    frames: u32,
    frame_len: u32,
) -> usize {
    let host = &mut *ptr;
    let n = len.min(host.pcm_in.len());
    let t = wavetable::table_from_frames(&host.pcm_in[..n], frames as usize, frame_len as usize);
    host.ext_pcm[..WT_TABLE_LEN].copy_from_slice(&t);
    WT_TABLE_LEN
}

/// Additive wavetable from `harms` magnitudes for frame 1 then `harms` for frame 16, read from the
/// ext PCM buffer; the table replaces them there.
#[no_mangle]
pub unsafe extern "C" fn engine_wavetable_additive(ptr: *mut WasmHost, harms: usize) -> usize {
    let host = &mut *ptr;
    let h = harms.min(WT_HARMONICS);
    let (a, b) = (host.ext_pcm[..h].to_vec(), host.ext_pcm[h..2 * h].to_vec());
    let t = wavetable::table_additive(&a, &b);
    host.ext_pcm[..WT_TABLE_LEN].copy_from_slice(&t);
    WT_TABLE_LEN
}

/// The sine-to-saw table a missing content-pack wavetable falls back to, into the ext PCM buffer.
#[no_mangle]
pub unsafe extern "C" fn engine_wavetable_fallback(ptr: *mut WasmHost) -> usize {
    let host = &mut *ptr;
    host.ext_pcm[..WT_TABLE_LEN].copy_from_slice(&wavetable::table_sine_to_saw());
    WT_TABLE_LEN
}

/// Band-limited preview of the 16 x 1024 table in the ext PCM buffer at `hz` for `seconds`,
/// rendered at `sample_rate` over it; returns its length.
#[no_mangle]
pub unsafe extern "C" fn engine_wavetable_audition(
    ptr: *mut WasmHost,
    sample_rate: f32,
    hz: f32,
    seconds: f32,
) -> usize {
    let host = &mut *ptr;
    let table = host.ext_pcm[..WT_TABLE_LEN].to_vec();
    let out = wavetable::render_audition(&table, sample_rate, hz, seconds);
    let n = out.len().min(USER_PCM_MAX);
    host.ext_pcm[..n].copy_from_slice(&out[..n]);
    n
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
    (*ptr).engine.note_on((note & 0x7F) as u8, key_velocity(vel));
}

/// Velocity of a note played on the page: 0.85 unless one is given, never below 0.05.
fn key_velocity(vel: f32) -> f32 {
    if vel > 0.0 {
        vel.clamp(0.05, 1.0)
    } else {
        0.85
    }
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
    set_param(&mut *ptr, id, val);
}

/// Param `id` to `val` (a value from a Rust law: parsed text, a table entry) at page time `event_ms`, applied at
/// its sample.
#[no_mangle]
pub unsafe extern "C" fn engine_param_at(ptr: *mut WasmHost, id: u32, val: f32, event_ms: f64) {
    let host = &mut *ptr;
    let at = input_frame(host, event_ms);
    schedule(host, at, bass_synth_dsp::midi_map::MidiAction::Param { id, value: val });
}

#[no_mangle]
pub unsafe extern "C" fn engine_get_param(ptr: *const WasmHost, id: u32) -> f32 {
    (*ptr).engine.get_param(id)
}

#[no_mangle]
pub unsafe extern "C" fn engine_load_preset(ptr: *mut WasmHost, index: u32) {
    let host = &mut *ptr;
    // An index outside the bank keeps the sound the engine holds.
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

/// Names of the `engine_eq_action` actions, in action order.
pub const EQ_ACTIONS: [&str; 15] = [
    "EQUALIZE",
    "SEPARATE",
    "REMOVE_RESONANCES",
    "TOGGLE_ANALYZE_SOURCE",
    "TOGGLE_ANALYZE_TARGET",
    "SWAP_SOURCE_TARGET",
    "RESET_ANALYSIS",
    "SWAP_GAINS",
    "INVERT_GAINS",
    "RESET_BANDS",
    "LOAD_PROFILE_0",
    "LOAD_PROFILE_1",
    "LOAD_PROFILE_2",
    "LOAD_PROFILE_3",
    "LOAD_PROFILE_4",
];

/// Dynamic EQ Auto-EQ & Utility actions in `EQ_ACTIONS` order (`BassSynthEngine::eq_action`).
#[no_mangle]
pub unsafe extern "C" fn engine_eq_action(ptr: *mut WasmHost, action: u32) {
    let host = &mut *ptr;
    host.engine.eq_action(action);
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
pub unsafe extern "C" fn engine_export_patch(ptr: *mut WasmHost) -> usize {
    let host = &mut *ptr;
    let text = host.engine.export_patch();
    // a patch with embedded assets can be longer than the shared buffer: it grows to fit
    if text.len() > host.text.len() {
        host.text.resize(text.len(), 0);
    }
    host.text[..text.len()].copy_from_slice(text.as_bytes());
    text.len()
}

/// Reads `len` bytes of patch text from the text buffer. Returns 1 on success.
#[no_mangle]
pub unsafe extern "C" fn engine_import_patch(ptr: *mut WasmHost, len: usize) -> u32 {
    let host = &mut *ptr;
    let n = len.min(host.text.len());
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

#[no_mangle]
pub extern "C" fn engine_factory_clip_count() -> usize {
    bass_synth_dsp::factory_clips::CLIP_COUNT
}

/// Writes "name\ncategory\nkey scale\nlength\nbpm range\nnote count\nbank\ntags" into the text buffer; returns its length.
#[no_mangle]
pub unsafe extern "C" fn engine_factory_clip_info(ptr: *mut WasmHost, index: u32) -> usize {
    let text = bass_synth_dsp::factory_clips::clip_info(index as usize).unwrap_or_default();
    write_text(&mut *ptr, &text)
}

/// Loads factory clip `index` into the current clip slot, transposed by `transpose` semitones. Returns 1 on success.
#[no_mangle]
pub unsafe extern "C" fn engine_factory_clip_load(ptr: *mut WasmHost, index: u32, transpose: i32) -> u32 {
    let host = &mut *ptr;
    let ok = host.engine.load_factory_clip(index as usize, transpose);
    host.engine.write_telemetry(&mut host.telemetry);
    ok as u32
}

#[no_mangle]
pub extern "C" fn engine_factory_arp_count() -> usize {
    bass_synth_dsp::factory_arps::ARP_COUNT
}

/// Writes "name\ncategory\nsummary" into the text buffer; returns its length.
#[no_mangle]
pub unsafe extern "C" fn engine_factory_arp_info(ptr: *mut WasmHost, index: u32) -> usize {
    let text = bass_synth_dsp::factory_arps::arp_info(index as usize).unwrap_or_default();
    write_text(&mut *ptr, &text)
}

#[no_mangle]
pub unsafe extern "C" fn engine_factory_arp_load(ptr: *mut WasmHost, index: u32) -> u32 {
    let host = &mut *ptr;
    let ok = host.engine.load_factory_arp(index as usize);
    host.engine.write_telemetry(&mut host.telemetry);
    ok as u32
}

// ---- clip MIDI tools: params at [0, 16), then notes as (start, len, pitch, vel, selected) quintuples ----
const MT_PARAMS: usize = 16;
const MT_MAX_NOTES: usize = 256;
const MT_NOTE: usize = 5;
static mut MT_BUF: [f32; MT_PARAMS + MT_NOTE * MT_MAX_NOTES] = [0.0; MT_PARAMS + MT_NOTE * MT_MAX_NOTES];

#[no_mangle]
pub extern "C" fn miditool_buf_ptr() -> *mut f32 {
    core::ptr::addr_of_mut!(MT_BUF) as *mut f32
}

/// Runs tool `tool` over `n` notes in the buffer and writes the result back; returns the note count.
#[no_mangle]
pub unsafe extern "C" fn miditool_run(
    tool: u32,
    n: u32,
    clip_len: u32,
    root: u32,
    scale: u32,
    seed: u32,
    max_notes: u32,
) -> u32 {
    use bass_synth_dsp::miditools::{run, MtCtx, MtNote};
    let buf = &mut *core::ptr::addr_of_mut!(MT_BUF);
    let n = (n as usize).min(MT_MAX_NOTES);
    let notes: Vec<MtNote> = (0..n)
        .map(|i| {
            let q = &buf[MT_PARAMS + MT_NOTE * i..MT_PARAMS + MT_NOTE * (i + 1)];
            MtNote {
                start: q[0] as i32,
                len: q[1] as i32,
                pitch: q[2] as i32,
                vel: q[3] as i32,
                sel: q[4] >= 0.5,
            }
        })
        .collect();
    let params: [f32; MT_PARAMS] = buf[..MT_PARAMS].try_into().unwrap_or([0.0; MT_PARAMS]);
    let ctx = MtCtx {
        clip_len: clip_len as i32,
        root: (root % 12) as i32,
        scale: scale as usize,
        seed,
        max_notes: (max_notes as usize).min(MT_MAX_NOTES),
    };
    let out = run(tool, &ctx, &params, &notes);
    for (i, m) in out.iter().enumerate().take(MT_MAX_NOTES) {
        let q = &mut buf[MT_PARAMS + MT_NOTE * i..MT_PARAMS + MT_NOTE * (i + 1)];
        q.copy_from_slice(&[
            m.start as f32,
            m.len as f32,
            m.pitch as f32,
            m.vel as f32,
            m.sel as u32 as f32,
        ]);
    }
    out.len().min(MT_MAX_NOTES) as u32
}

/// 1 when `pitch` belongs to scale `scale` in key `root`.
#[no_mangle]
pub extern "C" fn miditool_in_scale(root: u32, scale: u32, pitch: u32) -> u32 {
    let ctx = bass_synth_dsp::miditools::MtCtx {
        clip_len: 1,
        root: (root % 12) as i32,
        scale: scale as usize,
        seed: 0,
        max_notes: 0,
    };
    bass_synth_dsp::miditools::in_scale(&ctx, pitch as i32) as u32
}

// ---- audition: timed notes and the browser preview ----

/// Plays `note` on the synth for `seconds`; the engine releases it. `vel` 0 releases it now.
#[no_mangle]
pub unsafe extern "C" fn engine_audition(ptr: *mut WasmHost, note: u32, vel: f32, seconds: f32) {
    let e = &mut (*ptr).engine;
    let samples = (seconds.clamp(0.0, 30.0) * e.sample_rate) as u32;
    let v = if vel.is_finite() { vel } else { 0.8 };
    e.audition((note & 0x7F) as u8, v, samples);
}

/// Sizes the preview for `frames` mono samples at `rate`, silent until written; returns 1 when it fits.
#[no_mangle]
pub unsafe extern "C" fn engine_preview_load(ptr: *mut WasmHost, frames: u32, rate: f32) -> u32 {
    (*ptr).engine.preview.load(frames as usize, rate) as u32
}

/// Copies `len` floats from the ext PCM buffer into the preview at frame `offset`; returns the frames written.
#[no_mangle]
pub unsafe extern "C" fn engine_preview_write(ptr: *mut WasmHost, offset: u32, len: u32) -> u32 {
    let host = &mut *ptr;
    let n = (len as usize).min(USER_PCM_MAX);
    host.engine.preview.write(offset as usize, &host.ext_pcm[..n]) as u32
}

/// Plays the preview once from its start at its own rate.
#[no_mangle]
pub unsafe extern "C" fn engine_preview_start(ptr: *mut WasmHost, gain: f32) {
    let g = if gain.is_finite() { gain.clamp(0.0, 4.0) } else { 1.0 };
    (*ptr).engine.preview.start(g);
}

#[no_mangle]
pub unsafe extern "C" fn engine_preview_stop(ptr: *mut WasmHost) {
    (*ptr).engine.preview.stop();
}

#[no_mangle]
pub extern "C" fn engine_lfo_factory_count() -> usize {
    bass_synth_dsp::factory_lfo::factory_lfo_shapes().len()
}

/// Writes "name\ncategory\nsync div\ntriplet/dotted" for factory LFO shape `index`; returns the byte length (0 when out of range).
#[no_mangle]
pub unsafe extern "C" fn engine_lfo_factory_info(ptr: *mut WasmHost, index: u32) -> usize {
    let Some(s) = bass_synth_dsp::factory_lfo::factory_lfo_shapes().get(index as usize) else {
        return 0;
    };
    let text = format!("{}\n{}\n{}\n{}", s.name, s.category, s.sync_div, s.trip_dot);
    write_text(&mut *ptr, &text)
}

/// Writes factory LFO shape `index` as a graph blob to the ext PCM buffer; returns its length.
#[no_mangle]
pub unsafe extern "C" fn engine_lfo_factory_points(ptr: *mut WasmHost, index: u32) -> usize {
    let host = &mut *ptr;
    match bass_synth_dsp::factory_lfo::factory_lfo_shapes().get(index as usize) {
        Some(s) => s.graph().write_blob(true, &mut host.ext_pcm),
        None => 0,
    }
}

/// Loads factory LFO shape `index` into LFO `lfo`; flags bit 0 also applies its suggested synced rate. Returns 1 on success.
#[no_mangle]
pub unsafe extern "C" fn engine_lfo_factory_load(ptr: *mut WasmHost, lfo: u32, index: u32, flags: u32) -> u32 {
    (*ptr)
        .engine
        .load_factory_lfo_shape(lfo as usize, index as usize, flags & 1 != 0) as u32
}

#[no_mangle]
pub extern "C" fn engine_fx_preset_count() -> usize {
    bass_synth_dsp::factory_fx::fx_rack_preset_count()
}

/// Writes "name\ncategory" of a factory FX rack preset into the text buffer.
#[no_mangle]
pub unsafe extern "C" fn engine_fx_preset_info(ptr: *mut WasmHost, index: u32) -> usize {
    let Some(p) = bass_synth_dsp::factory_fx::fx_rack_preset(index as usize) else {
        return 0;
    };
    write_text(&mut *ptr, &format!("{}\n{}", p.name, p.category))
}

#[no_mangle]
pub unsafe extern "C" fn engine_fx_preset_apply(ptr: *mut WasmHost, index: u32, bus: u32) {
    let host = &mut *ptr;
    host.engine
        .apply_fx_rack_preset_on_bus(index as usize, bus.min(2) as u8);
    host.engine.write_telemetry(&mut host.telemetry);
}

#[no_mangle]
pub extern "C" fn engine_filter_preset_count() -> usize {
    bass_synth_dsp::factory_filter::FILTER_PRESETS.len()
}

/// Writes "name\ncategory" of a factory filter preset into the text buffer.
#[no_mangle]
pub unsafe extern "C" fn engine_filter_preset_info(ptr: *mut WasmHost, index: u32) -> usize {
    let Some(p) = bass_synth_dsp::factory_filter::FILTER_PRESETS.get(index as usize) else {
        return 0;
    };
    write_text(&mut *ptr, &format!("{}\n{}", p.name, p.category))
}

/// Applies a factory filter preset to FILTER 1 (`filter` 0) or FILTER 2 (1).
#[no_mangle]
pub unsafe extern "C" fn engine_filter_preset_apply(ptr: *mut WasmHost, index: u32, filter: u32) {
    let host = &mut *ptr;
    host.engine.apply_filter_preset(index as usize, filter as usize);
    host.engine.write_telemetry(&mut host.telemetry);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_notes_get_a_playable_velocity() {
        assert_eq!(key_velocity(0.0), 0.85);
        assert_eq!(key_velocity(f32::NAN), 0.85);
        assert_eq!(key_velocity(0.01), 0.05);
        assert_eq!(key_velocity(0.6), 0.6);
        assert_eq!(key_velocity(3.0), 1.0);
    }

    #[test]
    fn a_sample_counts_its_c2_periods() {
        assert!((sample_cycles(48_000, 48_000.0) - 65.40639).abs() < 1e-4);
        assert!((sample_cycles(24_000, 48_000.0) - 32.703195).abs() < 1e-4);
        assert!(sample_cycles(64, 0.0).is_finite());
    }

    use bass_synth_dsp::midi_map::MidiAction;

    /// An engine playing a note, a few blocks in.
    unsafe fn playing() -> *mut WasmHost {
        let e = engine_create(48_000.0);
        engine_init_patch(e);
        engine_note_on(e, 36, 0.9);
        for _ in 0..4 {
            engine_process(e, 128);
        }
        e
    }

    unsafe fn out(e: *const WasmHost, n: usize) -> Vec<f32> {
        let mut v = core::slice::from_raw_parts(engine_out_l_ptr(e), n).to_vec();
        v.extend_from_slice(core::slice::from_raw_parts(engine_out_r_ptr(e), n));
        v
    }

    /// The reference: the block rendered in two halves by hand around `apply`.
    unsafe fn halves(k: usize, apply: impl FnOnce(*mut WasmHost)) -> Vec<f32> {
        let e = playing();
        engine_process(e, k);
        let mut l = core::slice::from_raw_parts(engine_out_l_ptr(e), k).to_vec();
        let mut r = core::slice::from_raw_parts(engine_out_r_ptr(e), k).to_vec();
        apply(e);
        engine_process(e, 128 - k);
        l.extend_from_slice(core::slice::from_raw_parts(engine_out_l_ptr(e), 128 - k));
        r.extend_from_slice(core::slice::from_raw_parts(engine_out_r_ptr(e), 128 - k));
        engine_destroy(e);
        l.extend(r);
        l
    }

    #[test]
    fn an_input_lands_exactly_at_its_sample() {
        unsafe {
            let e = playing();
            let start = (*e).clock;
            assert_eq!(start, 512);
            schedule(&mut *e, start + 37, MidiAction::Param { id: 0, value: 0.0 });
            engine_process(e, 128);
            let got = out(e, 128);
            assert_eq!(got, halves(37, |h| engine_set_param(h, 0, 0.0)));
            let plain = playing();
            engine_process(plain, 128);
            let none = out(plain, 128);
            assert_ne!(
                got[37..128],
                none[37..128],
                "the input changed the sound from its sample on"
            );
            assert_eq!((*e).clock, 640);
            assert!((*e).inputs.is_empty());
            engine_destroy(e);
            engine_destroy(plain);
        }
    }

    #[test]
    fn a_note_lands_at_its_sample_too() {
        unsafe {
            let e = playing();
            let start = (*e).clock;
            let note = MidiAction::NoteOn {
                note: 48,
                velocity: 1.0,
            };
            schedule(&mut *e, start + 64, note);
            engine_process(e, 128);
            assert_eq!(out(e, 128), halves(64, |h| (*h).engine.apply_input(note)));
            engine_destroy(e);
        }
    }

    #[test]
    fn late_and_out_of_order_inputs_clamp() {
        unsafe {
            let e = playing();
            schedule(&mut *e, 3, MidiAction::Param { id: 0, value: 0.2 });
            engine_process(e, 128);
            assert_eq!(
                out(e, 128),
                halves(0, |h| engine_set_param(h, 0, 0.2)),
                "late: sample 0"
            );
            engine_destroy(e);

            let e = playing();
            let start = (*e).clock;
            schedule(&mut *e, start + 50, MidiAction::Param { id: 0, value: 0.3 });
            schedule(&mut *e, start + 20, MidiAction::Param { id: 0, value: 0.1 });
            engine_process(e, 128);
            let want = halves(50, |h| {
                engine_set_param(h, 0, 0.3);
                engine_set_param(h, 0, 0.1);
            });
            assert_eq!(out(e, 128), want, "out of order: after the input made before it");
            assert_eq!(engine_get_param(e, 0), 0.1);
            engine_destroy(e);
        }
    }

    #[test]
    fn page_times_map_to_samples_through_the_time_ref() {
        unsafe {
            let e = engine_create(48_000.0);
            assert_eq!(input_frame(&*e, 5.0), 0, "no time ref: the next block");
            engine_clock(e, 4096.0);
            assert_eq!(input_frame(&*e, f64::NAN), 4096);
            engine_time_ref(e, 1.0, 2000.0);
            assert_eq!(
                input_frame(&*e, 2010.0),
                48_480 + bass_synth_dsp::params::SCHEDULE_DELAY
            );
            engine_time_ref(e, f64::NAN, 2000.0);
            assert_eq!(input_frame(&*e, 2010.0), 4096);
            engine_param_at(e, 1800, 0.75, f64::NAN);
            assert_eq!(engine_get_param(e, 1800), 0.0, "queued, not applied");
            engine_inputs_flush(e);
            assert_eq!(engine_get_param(e, 1800), 0.75);
            engine_key(e, 40, 1, 0.0, f64::NAN);
            engine_key(e, 40, 0, -1.0, f64::NAN);
            assert_eq!((*e).inputs.len(), 2);
            engine_process(e, 128);
            assert!((*e).inputs.is_empty());
            engine_destroy(e);
        }
    }

    #[test]
    fn only_eq_params_rewrite_telemetry() {
        unsafe {
            let e = engine_create(48_000.0);
            let t = bass_synth_dsp::telemetry::METER_OUT_L;
            (&mut (*e).telemetry)[t] = 123.0;
            (&mut (*e).telemetry)[bass_synth_dsp::telemetry::EQ_STATIC + 40] = 99.0;
            engine_set_param(e, 1500, 1.0);
            engine_set_param(e, 1800, 0.5);
            assert_eq!((&(*e).telemetry)[t], 123.0);
            assert_eq!((&(*e).telemetry)[bass_synth_dsp::telemetry::EQ_STATIC + 40], 99.0);
            engine_set_param(e, 503, 6.0);
            assert_eq!((&(*e).telemetry)[t], 123.0, "an EQ param writes only the EQ curves");
            assert_eq!(
                (&(*e).telemetry)[bass_synth_dsp::telemetry::EQ_STATIC + 40],
                (*e).engine.eq.static_curve_db[40]
            );
            engine_destroy(e);
        }
    }

    #[test]
    fn osc_unison_rows_and_init_module_through_the_exports() {
        unsafe {
            let e = engine_create(48_000.0);
            let n = crate::tables::engine_osc_panel_rows(e, 1, 0) as usize;
            assert_eq!(n, 7);
            assert_eq!(&(&(*e).ext_pcm)[..8], &[2521.0, 0.0, 1.0, 0.0, 1811.0, 1.0, 1.0, 1.0]);
            assert_eq!(crate::tables::engine_osc_panel_rows(e, 1, 1), 4);
            engine_set_param(e, 2522, 20.0);
            engine_set_param(e, 120, 1.0);
            crate::matrix::mod_osc_init(e, 1);
            assert_eq!(engine_get_param(e, 2522), 2.0);
            assert_eq!(engine_get_param(e, 120), 1.0);
            engine_destroy(e);
        }
    }
}
