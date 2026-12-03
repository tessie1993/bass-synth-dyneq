//! Zero-dependency WebAssembly C-ABI bridge for `bass-synth-dsp`.
//! Runs directly inside a Web Audio `AudioWorkletProcessor` or `ScriptProcessorNode`
//! with zero JS glue dependencies and zero heap allocations per audio block!
//!
//! Safety: all `ptr` arguments must be valid non-null pointers returned by `engine_create`.

#![allow(clippy::missing_safety_doc)]

use bass_synth_dsp::session::input::INST_STATE_LEN;
use bass_synth_dsp::session::inst_drumkit::{self, DrumKit, Mapping};
use bass_synth_dsp::session::inst_sampler::InstSampler;
use bass_synth_dsp::session::pool::SamplePool;
use bass_synth_dsp::session::warp::Target;
use bass_synth_dsp::session::{ClipRef, InstKind, Session, TrackKind};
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
    session_state: Vec<f32>,
    session_doc: Vec<u8>,
    inst_state: Vec<f32>,
    /// Track whose SYNTH the synth editor exports address (0 = the main engine).
    edit_target: usize,
    dither: bass_synth_dsp::dither::Dither,
    sc_peaks: Vec<ScPeaks>,
}

/// The synth engine the editor exports address: the targeted SYNTH track's engine, else the main engine.
unsafe fn tgt<'a>(ptr: *mut WasmHost) -> &'a mut BassSynthEngine {
    let t = (*ptr).edit_target;
    if t > 0 {
        let ok = (&(*ptr).engine.session.tracks).get(t).is_some_and(|x| x.used && x.inst == InstKind::Synth && x.synth.is_some());
        if ok {
            let tr = &mut (&mut (*ptr).engine.session.tracks)[t];
            return tr.synth.as_deref_mut().unwrap_or_else(|| unreachable!());
        }
        (*ptr).edit_target = 0;
    }
    &mut (*ptr).engine
}

/// Before an edit through the target: an extra engine's edit is an undo step and its patch is marked changed.
unsafe fn edit_target_touch(ptr: *mut WasmHost) {
    let t = (*ptr).edit_target;
    if t > 0 {
        let s = &mut (*ptr).engine.session;
        s.checkpoint(4, (t as u32) * 8192 + 8191);
        s.synth_edited(t);
    }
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
        session_state: vec![0.0; Session::STATE_LEN],
        session_doc: Vec::new(),
        inst_state: vec![0.0; INST_STATE_LEN],
        edit_target: 0,
        dither: bass_synth_dsp::dither::Dither::default(),
        sc_peaks: Vec::new(),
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
    tgt(ptr).write_telemetry(&mut host.telemetry);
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
    tgt(ptr).eq.refresh_eq_curves();
    tgt(ptr).write_telemetry(&mut host.telemetry);
}

#[no_mangle]
pub unsafe extern "C" fn engine_band_curve_ptr(ptr: *mut WasmHost, band_idx: u32) -> *const f32 {
    let host = &mut *ptr;
    tgt(ptr).eq.write_band_curve(band_idx as usize, &mut host.band_curve);
    host.band_curve.as_ptr()
}

/// Magnitude response (dB) of filter 1 or 2 for its current base settings: 128 log-spaced bins from 20 Hz to
/// 20 kHz for the left channel, then 128 for the right.
#[no_mangle]
pub unsafe extern "C" fn engine_filter_curve_ptr(ptr: *mut WasmHost, filter_idx: u32) -> *const f32 {
    let host = &mut *ptr;
    let e = &*tgt(ptr);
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
    tgt(ptr).get_wavetable_preview(bank as usize, frame as usize, &mut host.wt_preview);
    host.wt_preview.as_ptr()
}

/// kind 0: 768 min/max pairs; kind 1: 64 x 24 spectrogram.
#[no_mangle]
pub unsafe extern "C" fn engine_sample_view_ptr(ptr: *mut WasmHost, bank: u32, kind: u32) -> *const f32 {
    let host = &mut *ptr;
    tgt(ptr).sample_view(bank as usize, kind, &mut host.sample_view);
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
    edit_target_touch(ptr);
    let host = &mut *ptr;
    let n = len.min(USER_PCM_MAX);
    tgt(ptr).load_user_sample(slot as usize, &host.ext_pcm[..n], cycles);
}

/// Longest user sample the PCM buffer can carry (the analyzer limit stays `engine_ext_pcm_max`).
#[no_mangle]
pub extern "C" fn engine_user_pcm_max() -> usize {
    USER_PCM_MAX
}

/// Build wavetable slot `slot` (0 = User, 1..3 = content table of OSC A/B/C) from 16 x 1024 samples.
#[no_mangle]
pub unsafe extern "C" fn engine_load_user_wavetable_slot(ptr: *mut WasmHost, slot: u32) {
    edit_target_touch(ptr);
    let host = &mut *ptr;
    tgt(ptr).load_user_wavetable_slot(slot as usize, &host.ext_pcm[..16 * 1024]);
}

/// Build the user wavetable bank from 16 x 1024 samples in the ext PCM buffer.
#[no_mangle]
pub unsafe extern "C" fn engine_load_user_wavetable(ptr: *mut WasmHost) {
    edit_target_touch(ptr);
    let host = &mut *ptr;
    tgt(ptr).load_user_wavetable(&host.ext_pcm[..16 * 1024]);
}

/// Writes LFO `lfo`'s graph blob (on, grid x, grid y, n, then x/y/curve triples) to the ext PCM buffer; returns its length.
#[no_mangle]
pub unsafe extern "C" fn engine_get_lfo_graph(ptr: *mut WasmHost, lfo: u32) -> usize {
    let host = &mut *ptr;
    tgt(ptr).lfo_graph_blob(lfo as usize, &mut host.ext_pcm)
}

/// Reads a graph blob of `len` floats from the ext PCM buffer into LFO `lfo`. Returns 1 on success.
#[no_mangle]
pub unsafe extern "C" fn engine_set_lfo_graph(ptr: *mut WasmHost, lfo: u32, len: usize) -> u32 {
    edit_target_touch(ptr);
    let host = &mut *ptr;
    let n = len.min(EXT_PCM_MAX);
    tgt(ptr).set_lfo_graph_blob(lfo as usize, &host.ext_pcm[..n]) as u32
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
    edit_target_touch(ptr);
    let host = &mut *ptr;
    tgt(ptr).set_param(id, val);
    if id >= 400 {
        tgt(ptr).write_telemetry(&mut host.telemetry);
    }
}

#[no_mangle]
pub unsafe extern "C" fn engine_get_param(ptr: *mut WasmHost, id: u32) -> f32 {
    tgt(ptr).get_param(id)
}

#[no_mangle]
pub unsafe extern "C" fn engine_load_preset(ptr: *mut WasmHost, index: u32) {
    edit_target_touch(ptr);
    let host = &mut *ptr;
    tgt(ptr).apply_preset(index as usize);
    tgt(ptr).write_telemetry(&mut host.telemetry);
}

/// the reference synth's Init preset.
#[no_mangle]
pub unsafe extern "C" fn engine_init_patch(ptr: *mut WasmHost) {
    edit_target_touch(ptr);
    let host = &mut *ptr;
    tgt(ptr).init_patch();
    tgt(ptr).write_telemetry(&mut host.telemetry);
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
    let text = tgt(ptr).export_patch();
    write_text(host, &text)
}

/// Reads `len` bytes of patch text from the text buffer. Returns 1 on success.
#[no_mangle]
pub unsafe extern "C" fn engine_import_patch(ptr: *mut WasmHost, len: usize) -> u32 {
    edit_target_touch(ptr);
    let host = &mut *ptr;
    let n = len.min(TEXT_BUF_LEN);
    let ok = match core::str::from_utf8(&host.text[..n]) {
        Ok(text) => {
            let text = text.to_owned();
            tgt(ptr).import_patch(&text)
        }
        Err(_) => false,
    };
    tgt(ptr).write_telemetry(&mut host.telemetry);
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

// ---- session: tracks, clips, arrangement, sampler, transport ----
// Bulk data (PCM, notes, warp markers) travels through the ext PCM buffer (`engine_ext_pcm_ptr`).

/// Reserves a zeroed pool sample; returns its id or -1.
#[no_mangle]
pub unsafe extern "C" fn session_sample_alloc(ptr: *mut WasmHost, frames: u32, channels: u32, rate: f32) -> i32 {
    (*ptr).engine.session.pool.alloc(frames as usize, channels as usize, rate)
}

/// Copies `len` floats from the ext PCM buffer into channel `ch` of a pool sample at frame `offset`.
#[no_mangle]
pub unsafe extern "C" fn session_sample_write(ptr: *mut WasmHost, id: u32, ch: u32, offset: u32, len: u32) -> u32 {
    let host = &mut *ptr;
    let n = (len as usize).min(USER_PCM_MAX);
    host.engine.session.pool.write(id as usize, ch as usize, offset as usize, &host.ext_pcm[..n]) as u32
}

#[no_mangle]
pub unsafe extern "C" fn session_sample_free(ptr: *mut WasmHost, id: u32) {
    let s = &mut (*ptr).engine.session;
    if s.preview.sample == id as i32 {
        s.preview.stop();
    }
    s.pool.free(id as usize);
    s.forget_analysis(id as i32);
    s.touch();
}

/// kind 0 MIDI + SYNTH (up to 3 besides track 0), 1 MIDI + DRUM KIT, 2 audio, 3 MIDI + none,
/// 4 MIDI + SAMPLER, 5 MIDI + DRUM KIT; returns the track id, -1 (no free track) or -2 (synth limit).
#[no_mangle]
pub unsafe extern "C" fn session_track_add(ptr: *mut WasmHost, kind: u32) -> i32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    match kind {
        0 => s.add_midi_track(InstKind::Synth),
        1 | 5 => s.add_midi_track(InstKind::DrumKit),
        2 => s.add_track(TrackKind::Audio),
        3 => s.add_midi_track(InstKind::None),
        4 => s.add_midi_track(InstKind::Sampler),
        _ => -1,
    }
}

#[no_mangle]
pub unsafe extern "C" fn session_track_remove(ptr: *mut WasmHost, track: u32) -> u32 {
    (*ptr).engine.session.checkpoint(0, 0);
    (*ptr).engine.session.delete_track(track as usize) as u32
}

/// Loads factory preset `index` into extra synth track `track`.
#[no_mangle]
pub unsafe extern "C" fn session_synth_preset(ptr: *mut WasmHost, track: u32, index: u32) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    let Some(e) = s.synth_mut(track as usize) else { return 0 };
    e.apply_preset(index as usize);
    s.synth_edited(track as usize);
    1
}

/// Loads `len` bytes of patch text from the text buffer into extra synth track `track`.
#[no_mangle]
pub unsafe extern "C" fn session_synth_import_patch(ptr: *mut WasmHost, track: u32, len: usize) -> u32 {
    let host = &mut *ptr;
    let n = len.min(TEXT_BUF_LEN);
    let Ok(text) = core::str::from_utf8(&host.text[..n]) else { return 0 };
    let text = text.to_owned();
    let s = &mut host.engine.session;
    s.checkpoint(0, 0);
    let Some(e) = s.synth_mut(track as usize) else { return 0 };
    let ok = e.import_patch(&text);
    s.synth_edited(track as usize);
    ok as u32
}

/// Writes the patch text of extra synth track `track` to the text buffer; returns its length.
#[no_mangle]
pub unsafe extern "C" fn session_synth_export_patch(ptr: *mut WasmHost, track: u32) -> usize {
    let host = &mut *ptr;
    let Some(e) = host.engine.session.synth_mut(track as usize) else { return 0 };
    let text = e.export_patch();
    write_text(host, &text)
}

/// Sets synth param `id` (the synth's own ids) on extra synth track `track`.
#[no_mangle]
pub unsafe extern "C" fn session_synth_param_set(ptr: *mut WasmHost, track: u32, id: u32, val: f32) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(4, track * 8192 + id);
    let Some(e) = s.synth_mut(track as usize) else { return 0 };
    if !val.is_finite() {
        return 0;
    }
    e.set_param(id, val);
    s.synth_edited(track as usize);
    1
}

#[no_mangle]
pub unsafe extern "C" fn session_synth_param_get(ptr: *mut WasmHost, track: u32, id: u32) -> f32 {
    (*ptr).engine.session.synth_mut(track as usize).map_or(0.0, |e| e.get_param(id))
}

/// Plays a note on extra synth track `track` now (vel 0 = note off).
#[no_mangle]
pub unsafe extern "C" fn session_synth_note(ptr: *mut WasmHost, track: u32, note: u32, vel: f32) -> u32 {
    let Some(e) = (*ptr).engine.session.synth_mut(track as usize) else { return 0 };
    if vel > 0.0 {
        e.note_on((note & 0x7F) as u8, vel.min(1.0));
    } else {
        e.note_off((note & 0x7F) as u8);
    }
    1
}

/// Track 0..7, or 8 / 9 for the send A / B returns. field 0 gain (linear), 1 pan (-1..1), 2 mute,
/// 3 solo, 4 send A level, 5 send B level (linear 0..4), 6 send A pre-fader, 7 send B pre-fader.
#[no_mangle]
pub unsafe extern "C" fn session_strip_set(ptr: *mut WasmHost, track: u32, field: u32, val: f32) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(1, track * 16 + field);
    let Some(st) = s.strip_mut(track as usize) else { return 0 };
    if !val.is_finite() {
        return 0;
    }
    match field {
        0 => st.gain = val.clamp(0.0, 4.0),
        1 => st.pan = val.clamp(-1.0, 1.0),
        2 => st.mute = val >= 0.5,
        3 => st.solo = val >= 0.5,
        4 | 5 => st.send[field as usize - 4] = val.clamp(0.0, 4.0),
        6 | 7 => st.send_pre[field as usize - 6] = val >= 0.5,
        _ => return 0,
    }
    1
}

#[no_mangle]
pub unsafe extern "C" fn session_strip_get(ptr: *mut WasmHost, track: u32, field: u32) -> f32 {
    let Some(st) = (*ptr).engine.session.strip_mut(track as usize) else { return 0.0 };
    match field {
        0 => st.gain,
        1 => st.pan,
        2 => st.mute as u8 as f32,
        3 => st.solo as u8 as f32,
        4 | 5 => st.send[field as usize - 4],
        6 | 7 => st.send_pre[field as usize - 6] as u8 as f32,
        _ => 0.0,
    }
}

/// Sets an FX param on chain `chain` (track 0..7, 8 send A, 9 send B), addressed by the synth's
/// own FX param ids: 270-287, 1400-1431, 1440-1484, 2000-2199 and sidechain 2600-2823. Sidechain
/// SRC 128 + track reads that track after its fader, 136 / 137 the send A / B returns.
#[no_mangle]
pub unsafe extern "C" fn session_fx_set(ptr: *mut WasmHost, chain: u32, id: u32, val: f32) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(2, chain * 4096 + id);
    match s.chain_mut(chain as usize) {
        Some(c) => c.set(id, val) as u32,
        None => 0,
    }
}

#[no_mangle]
pub unsafe extern "C" fn session_fx_get(ptr: *mut WasmHost, chain: u32, id: u32) -> f32 {
    (*ptr).engine.session.chain(chain as usize).map_or(0.0, |c| c.get(id))
}

/// Empties a chain (every module out, sidechain params back to default).
#[no_mangle]
pub unsafe extern "C" fn session_fx_clear(ptr: *mut WasmHost, chain: u32) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(3, chain);
    match s.chain_mut(chain as usize) {
        Some(c) => {
            c.clear();
            1
        }
        None => 0,
    }
}

#[no_mangle]
pub unsafe extern "C" fn session_midi_clip_new(ptr: *mut WasmHost, length: f64, looped: u32) -> i32 {
    (*ptr).engine.session.checkpoint(0, 0);
    (*ptr).engine.session.new_midi_clip(length, looped != 0)
}

#[no_mangle]
pub unsafe extern "C" fn session_midi_clip_set(ptr: *mut WasmHost, clip: u32, length: f64, looped: u32) -> u32 {
    (*ptr).engine.session.checkpoint(10, clip);
    let Some(c) = (*ptr).engine.session.midi_clip_mut(clip as usize) else { return 0 };
    if !length.is_finite() {
        return 0;
    }
    c.length = length.max(0.0);
    c.looped = looped != 0;
    1
}

/// Replaces a MIDI clip's notes with `count` records of 5 floats from the ext PCM buffer:
/// start tick, length ticks, pitch, velocity 0..1, mute. Returns the notes kept.
#[no_mangle]
pub unsafe extern "C" fn session_midi_clip_write_notes(ptr: *mut WasmHost, clip: u32, count: u32) -> u32 {
    (*ptr).engine.session.checkpoint(0, 0);
    let host = &mut *ptr;
    let n = (count as usize * 5).min(USER_PCM_MAX) / 5 * 5;
    let Some(c) = host.engine.session.midi_clip_mut(clip as usize) else { return 0 };
    c.set_notes(&host.ext_pcm[..n]);
    c.notes.len() as u32
}

/// kind 0 MIDI, 1 audio. Placements of the clip are removed too.
#[no_mangle]
pub unsafe extern "C" fn session_clip_free(ptr: *mut WasmHost, kind: u32, clip: u32) {
    (*ptr).engine.session.checkpoint(0, 0);
    let c = if kind == 0 { ClipRef::Midi(clip) } else { ClipRef::Audio(clip) };
    (*ptr).engine.session.free_clip(c);
}

#[no_mangle]
pub unsafe extern "C" fn session_audio_clip_new(ptr: *mut WasmHost, sample: u32) -> i32 {
    (*ptr).engine.session.checkpoint(0, 0);
    (*ptr).engine.session.new_audio_clip(sample as i32)
}

/// field 0 sample, 1 start frame, 2 length frames (0 = to end), 3 gain, 4 fade in s, 5 fade out s,
/// 6 reverse, 7 transpose st, 8 detune cents, 9 loop, 10 warp (adds markers at the current tempo),
/// 11 warp mode (0 re-pitch, 1 beats, 2 tones, 3 texture, 4 complex), 12 slice grid beats (0 = transients),
/// 13 gap loop-back, 14 slice fade s, 15 clip start beat, 16 clip end beat, 20 start seconds and
/// 21 length seconds (unwarped region, in the sample's own time).
#[no_mangle]
pub unsafe extern "C" fn session_audio_clip_set(ptr: *mut WasmHost, clip: u32, field: u32, val: f64) -> u32 {
    (*ptr).engine.session.checkpoint(7, clip * 32 + field);
    let e = &mut (*ptr).engine;
    if !val.is_finite() {
        return 0;
    }
    if field == 10 {
        let bpm = e.bpm as f64;
        e.session.set_warp(clip as usize, val >= 0.5, bpm);
        return 1;
    }
    if field == 20 || field == 21 {
        let s = &mut e.session;
        let Some(Some(c)) = s.audio_clips.get(clip as usize) else { return 0 };
        let Some(rate) = s.pool.get(c.sample).map(|x| x.rate as f64) else { return 0 };
        let Some(c) = s.audio_clip_mut(clip as usize) else { return 0 };
        if field == 20 {
            c.start = (val * rate).max(0.0);
        } else {
            c.length = (val * rate).max(0.0);
        }
        return 1;
    }
    let Some(c) = e.session.audio_clip_mut(clip as usize) else { return 0 };
    let f = val as f32;
    match field {
        0 => c.sample = val as i32,
        1 => c.start = val.max(0.0),
        2 => c.length = val.max(0.0),
        3 => c.gain = f.clamp(0.0, 8.0),
        4 => c.fade_in = f.clamp(0.0, 60.0),
        5 => c.fade_out = f.clamp(0.0, 60.0),
        6 => c.reverse = val >= 0.5,
        7 => c.transpose = f.clamp(-48.0, 48.0),
        8 => c.detune = f.clamp(-100.0, 100.0),
        9 => c.looped = val >= 0.5,
        11 => c.mode = bass_synth_dsp::session::clips::WarpMode::from_u32(val as u32),
        12 => {
            c.slice_grid = val.clamp(0.0, 16.0);
            c.rebuild_slices();
        }
        13 => c.loop_mode = (val.round() as i64).clamp(0, 2) as u8,
        14 => c.slice_fade = f.clamp(0.0005, 0.1),
        15 | 16 => {
            if field == 15 {
                c.beat_start = val;
            } else {
                c.beat_end = val;
            }
            c.rebuild_slices();
        }
        _ => return 0,
    }
    1
}

/// Same fields as `session_audio_clip_set`, plus 17 derived original tempo, 18 marker count, 19 transient count.
#[no_mangle]
pub unsafe extern "C" fn session_audio_clip_get(ptr: *mut WasmHost, clip: u32, field: u32) -> f64 {
    let s = &(*ptr).engine.session;
    let Some(Some(c)) = s.audio_clips.get(clip as usize) else { return 0.0 };
    match field {
        0 => c.sample as f64,
        1 => c.start,
        2 => c.length,
        3 => c.gain as f64,
        4 => c.fade_in as f64,
        5 => c.fade_out as f64,
        6 => c.reverse as u8 as f64,
        7 => c.transpose as f64,
        8 => c.detune as f64,
        9 => c.looped as u8 as f64,
        10 => c.warp as u8 as f64,
        11 => c.mode as u32 as f64,
        12 => c.slice_grid,
        13 => c.loop_mode as f64,
        14 => c.slice_fade as f64,
        15 => c.beat_start,
        16 => c.beat_end,
        17 => s.clip_original_bpm(clip as usize),
        18 => c.markers.len() as f64,
        19 => c.transients.len() as f64,
        20 => s.pool.get(c.sample).map_or(0.0, |x| c.start / x.rate as f64),
        21 => s.pool.get(c.sample).map_or(0.0, |x| c.length / x.rate as f64),
        _ => 0.0,
    }
}

/// Replaces warp markers with `count` (sample frame, beat) pairs from the ext PCM buffer; returns markers kept.
#[no_mangle]
pub unsafe extern "C" fn session_audio_clip_set_markers(ptr: *mut WasmHost, clip: u32, count: u32) -> u32 {
    (*ptr).engine.session.checkpoint(0, 0);
    let host = &mut *ptr;
    let n = (count as usize * 2).min(USER_PCM_MAX) / 2 * 2;
    let Some(c) = host.engine.session.audio_clip_mut(clip as usize) else { return 0 };
    c.set_markers(&host.ext_pcm[..n]) as u32
}

/// Warp marker `index` at full precision: field 0 sample frame, 1 beat; NaN when out of range.
#[no_mangle]
pub unsafe extern "C" fn session_audio_clip_marker_get(ptr: *mut WasmHost, clip: u32, index: u32, field: u32) -> f64 {
    let s = &(*ptr).engine.session;
    let Some(Some(c)) = s.audio_clips.get(clip as usize) else { return f64::NAN };
    match c.markers.get(index as usize) {
        Some(m) if field == 0 => m.sample,
        Some(m) => m.beat,
        None => f64::NAN,
    }
}

/// Moves warp marker `index` (or appends one when `index` is the marker count); refused unless
/// samples and beats still rise strictly. Returns 1 on success.
#[no_mangle]
pub unsafe extern "C" fn session_audio_clip_marker_set(ptr: *mut WasmHost, clip: u32, index: u32, sample: f64, beat: f64) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(13, clip * 1024 + index);
    let Some(c) = s.audio_clip_mut(clip as usize) else { return 0 };
    c.set_marker(index as usize, sample, beat) as u32
}

/// Removes warp marker `index` (two always stay). Returns 1 on success.
#[no_mangle]
pub unsafe extern "C" fn session_audio_clip_marker_remove(ptr: *mut WasmHost, clip: u32, index: u32) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    let Some(c) = s.audio_clip_mut(clip as usize) else { return 0 };
    c.remove_marker(index as usize) as u32
}

/// Writes the warp markers as (sample frame, beat) pairs to the ext PCM buffer; returns the count.
#[no_mangle]
pub unsafe extern "C" fn session_audio_clip_get_markers(ptr: *mut WasmHost, clip: u32) -> u32 {
    let host = &mut *ptr;
    let Some(Some(c)) = host.engine.session.audio_clips.get(clip as usize) else { return 0 };
    for (i, m) in c.markers.iter().enumerate() {
        host.ext_pcm[2 * i] = m.sample as f32;
        host.ext_pcm[2 * i + 1] = m.beat as f32;
    }
    c.markers.len() as u32
}

/// action 0 halve tempo, 1 double tempo, 2 detect transients (returns the count),
/// 3 reset markers to the current tempo, 4 write slice start beats to the ext PCM buffer (returns the count).
#[no_mangle]
pub unsafe extern "C" fn session_audio_clip_action(ptr: *mut WasmHost, clip: u32, action: u32) -> u32 {
    if action != 4 {
        (*ptr).engine.session.checkpoint(0, 0);
    }
    let host = &mut *ptr;
    let bpm = host.engine.bpm as f64;
    let s = &mut host.engine.session;
    match action {
        0 | 1 => {
            let Some(c) = s.audio_clip_mut(clip as usize) else { return 0 };
            c.scale_tempo(if action == 0 { 0.5 } else { 2.0 });
            1
        }
        2 => s.detect_transients(clip as usize) as u32,
        3 => {
            let Some(Some(c)) = s.audio_clips.get_mut(clip as usize) else { return 0 };
            let Some(smp) = s.pool.get(c.sample) else { return 0 };
            c.default_markers(smp, bpm);
            s.touch();
            1
        }
        4 => {
            let Some(Some(c)) = s.audio_clips.get(clip as usize) else { return 0 };
            let n = c.slice_beats.len().min(USER_PCM_MAX);
            for i in 0..n {
                host.ext_pcm[i] = c.slice_beats[i] as f32;
            }
            n as u32
        }
        _ => 0,
    }
}

/// kind 0 MIDI clip (synth or sampler track), 1 audio clip (audio track). Ticks at 960 per quarter.
/// Returns the placement id or -1.
#[no_mangle]
pub unsafe extern "C" fn session_place(ptr: *mut WasmHost, track: u32, kind: u32, clip: u32, start: f64, length: f64, offset: f64, looped: u32) -> i32 {
    (*ptr).engine.session.checkpoint(0, 0);
    let c = if kind == 0 { ClipRef::Midi(clip) } else { ClipRef::Audio(clip) };
    (*ptr).engine.session.add_placement(track as usize, c, start, length, offset, looped != 0)
}

#[no_mangle]
pub unsafe extern "C" fn session_place_move(ptr: *mut WasmHost, id: u32, track: u32, start: f64) -> u32 {
    (*ptr).engine.session.checkpoint(5, id);
    (*ptr).engine.session.move_placement(id, track as usize, start) as u32
}

#[no_mangle]
pub unsafe extern "C" fn session_place_trim(ptr: *mut WasmHost, id: u32, start: f64, length: f64, offset: f64, looped: u32) -> u32 {
    (*ptr).engine.session.checkpoint(6, id);
    (*ptr).engine.session.trim_placement(id, start, length, offset, looped != 0) as u32
}

#[no_mangle]
pub unsafe extern "C" fn session_place_remove(ptr: *mut WasmHost, id: u32) -> u32 {
    (*ptr).engine.session.checkpoint(0, 0);
    (*ptr).engine.session.remove_placement(id) as u32
}

// ---- MIDI track instruments, input, recording, DRUM KIT, SAMPLER ----

fn inst_kind(v: u32) -> Option<InstKind> {
    InstKind::from_u32(v)
}

/// Adds a MIDI track holding instrument `inst` (0 none, 1 synth, 2 sampler, 3 drum kit); returns
/// the track id, -1 when no track is free, -2 at the synth engine limit.
#[no_mangle]
pub unsafe extern "C" fn session_track_add_midi(ptr: *mut WasmHost, inst: u32) -> i32 {
    let Some(k) = inst_kind(inst) else { return -1 };
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.add_midi_track(k)
}

/// Switches the instrument of a MIDI track; clips stay. Returns 1, or -1 bad track, -2 synth limit, -3 frozen.
#[no_mangle]
pub unsafe extern "C" fn session_track_set_instrument(ptr: *mut WasmHost, track: u32, inst: u32) -> i32 {
    let Some(k) = inst_kind(inst) else { return -1 };
    let s = &mut (*ptr).engine.session;
    if s.instrument_available(track as usize, k) != 0 {
        return -s.instrument_available(track as usize, k);
    }
    s.checkpoint(0, 0);
    let was = s.tracks[0].inst;
    let r = s.set_instrument(track as usize, k);
    if track == 0 && was == InstKind::Synth && k != InstKind::Synth {
        (*ptr).engine.all_notes_off();
    }
    r
}

/// Instrument of a track: 0..3, 1 for track 0, -1 for audio or unused tracks.
#[no_mangle]
pub unsafe extern "C" fn session_track_instrument(ptr: *mut WasmHost, track: u32) -> i32 {
    let Some(t) = (&(*ptr).engine.session.tracks).get(track as usize).filter(|t| t.used) else { return -1 };
    match t.kind {
        TrackKind::Audio => -1,
        _ => t.inst as i32,
    }
}

/// 0 when the track can take `inst` now, else 1 bad track, 2 synth limit, 3 frozen.
#[no_mangle]
pub unsafe extern "C" fn session_instrument_available(ptr: *mut WasmHost, track: u32, inst: u32) -> i32 {
    let Some(k) = inst_kind(inst) else { return 1 };
    (*ptr).engine.session.instrument_available(track as usize, k)
}

#[no_mangle]
pub unsafe extern "C" fn session_track_select(ptr: *mut WasmHost, track: i32) -> u32 {
    (*ptr).engine.session.select_track(track);
    1
}

#[no_mangle]
pub unsafe extern "C" fn session_track_arm(ptr: *mut WasmHost, track: u32, on: u32) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(15, track);
    s.arm_track(track as usize, on != 0) as u32
}

/// Keyboard note (vel 0 = off) for every armed MIDI track, else the selected track; returns tracks reached.
#[no_mangle]
pub unsafe extern "C" fn session_input_note(ptr: *mut WasmHost, note: u32, vel: f32) -> u32 {
    let v = if vel.is_finite() { vel } else { 0.0 };
    (*ptr).engine.session.input_note((note & 0x7F) as u8, v) as u32
}

/// Input note for one track (recorded when that track is armed and recording).
#[no_mangle]
pub unsafe extern "C" fn session_input_note_track(ptr: *mut WasmHost, track: u32, note: u32, vel: f32) -> u32 {
    let v = if vel.is_finite() { vel } else { 0.0 };
    (*ptr).engine.session.input_note_track(track as usize, (note & 0x7F) as u8, v) as u32
}

#[no_mangle]
pub unsafe extern "C" fn session_input_all_off(ptr: *mut WasmHost) -> u32 {
    (*ptr).engine.session.input_all_off();
    1
}

/// Plays a track's instrument now, never recorded (vel 0 = off).
#[no_mangle]
pub unsafe extern "C" fn session_inst_note(ptr: *mut WasmHost, track: u32, note: u32, vel: f32) -> u32 {
    let v = if vel.is_finite() { vel } else { 0.0 };
    (*ptr).engine.session.inst_note(track as usize, (note & 0x7F) as u8, v) as u32
}

/// on 1: record (after `count_in_bars` 0..4 bars when stopped) with quantise 0..6; on 0: stop recording.
#[no_mangle]
pub unsafe extern "C" fn session_record(ptr: *mut WasmHost, on: u32, count_in_bars: u32, quant: u32) -> u32 {
    let e = &mut (*ptr).engine;
    if on != 0 {
        let was = e.session.playing();
        e.session.record_start(count_in_bars.min(255) as u8, quant.min(255) as u8);
        if !was && e.session.playing() {
            e.set_pattern_playing(true);
        }
    } else {
        e.session.record_stop();
    }
    1
}

/// field 0 count-in bars 0..4, 1 quantise 0..6.
#[no_mangle]
pub unsafe extern "C" fn session_record_set(ptr: *mut WasmHost, field: u32, val: f32) -> u32 {
    (*ptr).engine.session.record_field_set(field, val) as u32
}

/// Recording fields (see the contract): 0 count-in, 1 quantise, 2 state, 3 count-in beats left,
/// 4 take start, 5 take notes, 6 overdub, 7 punch in, 8 punch out, 9 pass, 10 step on, 11 step
/// position, 12 step length, 13 step clip, 14 capture notes, 15 take revision.
#[no_mangle]
pub unsafe extern "C" fn session_record_get(ptr: *mut WasmHost, field: u32) -> f32 {
    (*ptr).engine.session.record_field(field)
}

/// Recorded notes of `track` not yet written, 5 floats each in the ext buffer; returns the count.
#[no_mangle]
pub unsafe extern "C" fn session_record_notes(ptr: *mut WasmHost, track: u32) -> u32 {
    let host = &mut *ptr;
    host.engine.session.record_notes(track as usize, &mut host.ext_pcm[..USER_PCM_MAX]) as u32
}

/// Instrument state of `track` into the ext buffer (see the contract); returns its length.
#[no_mangle]
pub unsafe extern "C" fn session_inst_state(ptr: *mut WasmHost, track: u32) -> u32 {
    let host = &mut *ptr;
    host.engine.session.write_inst_state(track as usize, &mut host.ext_pcm[..INST_STATE_LEN]) as u32
}

#[no_mangle]
pub unsafe extern "C" fn session_inst_state_ptr(ptr: *mut WasmHost, track: u32) -> *const f32 {
    let host = &mut *ptr;
    host.engine.session.write_inst_state(track as usize, &mut host.inst_state);
    host.inst_state.as_ptr()
}

#[no_mangle]
pub extern "C" fn session_inst_state_len() -> usize {
    INST_STATE_LEN
}

/// The selected track (-1 none).
#[no_mangle]
pub unsafe extern "C" fn session_selected_track(ptr: *mut WasmHost) -> i32 {
    (*ptr).engine.session.selected
}

// ---- DRUM KIT ----

unsafe fn kit_of<'a>(ptr: *mut WasmHost, track: u32) -> Option<&'a mut DrumKit> {
    (&mut (*ptr).engine.session.tracks).get_mut(track as usize).filter(|t| t.used)?.kit_mut()
}

#[no_mangle]
pub unsafe extern "C" fn session_kit_pad_set(ptr: *mut WasmHost, track: u32, pad: u32, field: u32, val: f32) -> u32 {
    (*ptr).engine.session.checkpoint(20, track * 4096 + pad * 32 + field);
    let Some(k) = kit_of(ptr, track) else { return 0 };
    k.pad_set(pad as usize, field, val) as u32
}

#[no_mangle]
pub unsafe extern "C" fn session_kit_pad_get(ptr: *mut WasmHost, track: u32, pad: u32, field: u32) -> f32 {
    kit_of(ptr, track).map_or(0.0, |k| k.pad_get(pad as usize, field))
}

#[no_mangle]
pub unsafe extern "C" fn session_kit_layer_set(ptr: *mut WasmHost, track: u32, pad: u32, layer: u32, field: u32, val: f32) -> u32 {
    (*ptr).engine.session.checkpoint(21, track * 65536 + pad * 512 + layer * 64 + field);
    let Some(k) = kit_of(ptr, track) else { return 0 };
    k.layer_set(pad as usize, layer as usize, field, val) as u32
}

#[no_mangle]
pub unsafe extern "C" fn session_kit_layer_get(ptr: *mut WasmHost, track: u32, pad: u32, layer: u32, field: u32) -> f32 {
    kit_of(ptr, track).map_or(0.0, |k| k.layer_get(pad as usize, layer as usize, field))
}

/// A layer's playback effect parameter in real units (which 0 = p1, 1 = p2).
#[no_mangle]
pub unsafe extern "C" fn session_kit_fx_display(ptr: *mut WasmHost, track: u32, pad: u32, layer: u32, which: u32) -> f32 {
    let Some(k) = kit_of(ptr, track) else { return 0.0 };
    let (p, l) = (pad as usize, layer as usize);
    let kind = k.layer_get(p, l, inst_drumkit::lf::FX) as u8;
    let v = k.layer_get(p, l, if which == 0 { inst_drumkit::lf::FX1 } else { inst_drumkit::lf::FX2 });
    inst_drumkit::fx_display(kind, which, v)
}

#[no_mangle]
pub unsafe extern "C" fn session_kit_set(ptr: *mut WasmHost, track: u32, field: u32, val: f32) -> u32 {
    (*ptr).engine.session.checkpoint(22, track * 64 + field);
    let Some(k) = kit_of(ptr, track) else { return 0 };
    k.set(field, val) as u32
}

#[no_mangle]
pub unsafe extern "C" fn session_kit_get(ptr: *mut WasmHost, track: u32, field: u32) -> f32 {
    kit_of(ptr, track).map_or(0.0, |k| k.get(field))
}

/// Replaces only the sample of a layer (layer = layer count adds one).
#[no_mangle]
pub unsafe extern "C" fn session_kit_assign(ptr: *mut WasmHost, track: u32, pad: u32, layer: u32, sample: i32) -> u32 {
    (*ptr).engine.session.checkpoint(0, 0);
    let Some(k) = kit_of(ptr, track) else { return 0 };
    k.assign(pad as usize, layer as usize, sample) as u32
}

/// Fills pads `pad` upward with `count` sample ids (floats in the ext buffer); returns pads filled.
#[no_mangle]
pub unsafe extern "C" fn session_kit_fill(ptr: *mut WasmHost, track: u32, pad: u32, count: u32) -> u32 {
    (*ptr).engine.session.checkpoint(0, 0);
    let host = &mut *ptr;
    let n = (count as usize).min(inst_drumkit::NUM_PADS);
    let ids: Vec<i32> = host.ext_pcm[..n].iter().map(|&v| v as i32).collect();
    let Some(k) = kit_of(ptr, track) else { return 0 };
    k.fill(pad as usize, &ids) as u32
}

/// op 0 swap a <-> b, 1 copy a -> b, 2 clear a.
#[no_mangle]
pub unsafe extern "C" fn session_kit_pad_op(ptr: *mut WasmHost, track: u32, op: u32, a: u32, b: u32) -> u32 {
    (*ptr).engine.session.checkpoint(0, 0);
    let Some(k) = kit_of(ptr, track) else { return 0 };
    let (a, b) = (a as usize, b as usize);
    (match op {
        0 => k.swap(a, b),
        1 => k.copy(a, b),
        2 => k.clear(a),
        _ => false,
    }) as u32
}

#[no_mangle]
pub unsafe extern "C" fn session_kit_layer_remove(ptr: *mut WasmHost, track: u32, pad: u32, layer: u32) -> u32 {
    (*ptr).engine.session.checkpoint(0, 0);
    let Some(k) = kit_of(ptr, track) else { return 0 };
    k.layer_remove(pad as usize, layer as usize) as u32
}

#[no_mangle]
pub unsafe extern "C" fn session_kit_pad_name_set(ptr: *mut WasmHost, track: u32, pad: u32, len: usize) -> u32 {
    let host = &mut *ptr;
    let n = len.min(TEXT_BUF_LEN);
    let Ok(name) = core::str::from_utf8(&host.text[..n]) else { return 0 };
    let name = name.to_owned();
    host.engine.session.checkpoint(23, track * 128 + pad);
    let Some(k) = kit_of(ptr, track) else { return 0 };
    k.set_name(pad as usize, &name) as u32
}

#[no_mangle]
pub unsafe extern "C" fn session_kit_pad_name(ptr: *mut WasmHost, track: u32, pad: u32) -> usize {
    let Some(k) = kit_of(ptr, track) else { return 0 };
    let name = k.name(pad as usize).to_owned();
    write_text(&mut *ptr, &name)
}

/// Hits a pad now (vel 0 = release); never recorded.
#[no_mangle]
pub unsafe extern "C" fn session_kit_note(ptr: *mut WasmHost, track: u32, pad: u32, vel: f32) -> u32 {
    session_inst_note(ptr, track, pad, vel)
}

/// Notes of the pads in use as floats in the ext buffer; returns the count.
#[no_mangle]
pub unsafe extern "C" fn session_kit_pads_used(ptr: *mut WasmHost, track: u32) -> u32 {
    let host = &mut *ptr;
    let Some(k) = host.engine.session.tracks.get(track as usize).filter(|t| t.used).and_then(|t| t.kit()) else { return 0 };
    let mut n = 0;
    for p in k.pads_used() {
        host.ext_pcm[n] = p as f32;
        n += 1;
    }
    n as u32
}

/// The kit as a preset in the document buffer; returns its length.
#[no_mangle]
pub unsafe extern "C" fn session_kit_export(ptr: *mut WasmHost, track: u32) -> usize {
    let host = &mut *ptr;
    match host.engine.session.kit_export(track as usize) {
        Some(b) => {
            host.session_doc = b;
            host.session_doc.len()
        }
        None => 0,
    }
}

/// Loads a kit preset (`len` bytes of the document buffer); the track's instrument becomes a DRUM KIT.
#[no_mangle]
pub unsafe extern "C" fn session_kit_import(ptr: *mut WasmHost, track: u32, len: usize) -> u32 {
    let host = &mut *ptr;
    let n = len.min(host.session_doc.len());
    let doc = core::mem::take(&mut host.session_doc);
    host.engine.session.checkpoint(0, 0);
    let ok = host.engine.session.kit_import(track as usize, &doc[..n]);
    host.session_doc = doc;
    ok as u32
}

/// Kit FX slot: 0 / 1 return A / B, 2 + pad that pad's insert (allocated here; -5 when 8 pads own one).
#[no_mangle]
pub unsafe extern "C" fn session_kit_fx_set(ptr: *mut WasmHost, track: u32, slot: u32, id: u32, val: f32) -> i32 {
    (*ptr).engine.session.checkpoint(24, track * 65536 + slot * 4096 + id);
    let Some(k) = kit_of(ptr, track) else { return 0 };
    k.fx_set(slot as usize, id, val)
}

#[no_mangle]
pub unsafe extern "C" fn session_kit_fx_get(ptr: *mut WasmHost, track: u32, slot: u32, id: u32) -> f32 {
    kit_of(ptr, track).map_or(0.0, |k| k.fx_get(slot as usize, id))
}

/// Empties a return chain, or frees a pad's insert chain.
#[no_mangle]
pub unsafe extern "C" fn session_kit_fx_clear(ptr: *mut WasmHost, track: u32, slot: u32) -> u32 {
    (*ptr).engine.session.checkpoint(0, 0);
    let Some(k) = kit_of(ptr, track) else { return 0 };
    k.fx_clear(slot as usize) as u32
}

/// Maps macro 0..7 to a target: scope 0 layer field, 1 pad field, 2 kit field, 3 return FX param
/// (pad = return 0/1, field = FX id). Returns the mapping index or -1.
#[no_mangle]
pub unsafe extern "C" fn session_kit_macro_map(ptr: *mut WasmHost, track: u32, macro_i: u32, scope: u32, pad: u32, layer: u32, field: u32, min: f32, max: f32) -> i32 {
    (*ptr).engine.session.checkpoint(0, 0);
    let Some(k) = kit_of(ptr, track) else { return -1 };
    k.map_macro(Mapping { macro_i: macro_i.min(255) as u8, scope: scope.min(255) as u8, pad: pad.min(255) as u8, layer: layer.min(255) as u8, field, min, max })
}

#[no_mangle]
pub unsafe extern "C" fn session_kit_macro_unmap(ptr: *mut WasmHost, track: u32, index: u32) -> u32 {
    (*ptr).engine.session.checkpoint(0, 0);
    let Some(k) = kit_of(ptr, track) else { return 0 };
    k.unmap_macro(index as usize) as u32
}

/// Mappings as 8-float records in the ext buffer (macro, scope, pad, layer, field, min, max, 0).
#[no_mangle]
pub unsafe extern "C" fn session_kit_macro_list(ptr: *mut WasmHost, track: u32) -> u32 {
    let host = &mut *ptr;
    let Some(k) = host.engine.session.tracks.get(track as usize).filter(|t| t.used).and_then(|t| t.kit()) else { return 0 };
    for (i, m) in k.mappings.iter().enumerate() {
        host.ext_pcm[i * 8..i * 8 + 8].copy_from_slice(&[m.macro_i as f32, m.scope as f32, m.pad as f32, m.layer as f32, m.field as f32, m.min, m.max, 0.0]);
    }
    k.mappings.len() as u32
}

#[no_mangle]
pub unsafe extern "C" fn session_kit_macro_name_set(ptr: *mut WasmHost, track: u32, macro_i: u32, len: usize) -> u32 {
    let host = &mut *ptr;
    let n = len.min(TEXT_BUF_LEN);
    let Ok(name) = core::str::from_utf8(&host.text[..n]) else { return 0 };
    let name: String = name.chars().take(inst_drumkit::MAX_NAME).collect();
    host.engine.session.checkpoint(25, track * 8 + macro_i);
    let Some(k) = kit_of(ptr, track) else { return 0 };
    let Some(slot) = k.macro_names.get_mut(macro_i as usize) else { return 0 };
    *slot = name;
    1
}

#[no_mangle]
pub unsafe extern "C" fn session_kit_macro_name(ptr: *mut WasmHost, track: u32, macro_i: u32) -> usize {
    let Some(k) = kit_of(ptr, track) else { return 0 };
    let name = k.macro_names.get(macro_i as usize).cloned().unwrap_or_default();
    write_text(&mut *ptr, &name)
}

// ---- SAMPLER ----

unsafe fn smp_of<'a>(ptr: *mut WasmHost, track: u32) -> Option<&'a mut InstSampler> {
    (&mut (*ptr).engine.session.tracks).get_mut(track as usize).filter(|t| t.used)?.smp_mut()
}

unsafe fn with_smp<R>(ptr: *mut WasmHost, track: u32, f: impl FnOnce(&mut InstSampler, &SamplePool, f32) -> R) -> Option<R> {
    let bpm = (*ptr).engine.bpm;
    let Session { tracks, pool, .. } = &mut (*ptr).engine.session;
    let s = tracks.get_mut(track as usize).filter(|t| t.used)?.smp_mut()?;
    Some(f(s, pool, bpm))
}

/// Sets a SAMPLER field (field ids in the contract); the sample field loads that pool sample.
#[no_mangle]
pub unsafe extern "C" fn session_smp_set(ptr: *mut WasmHost, track: u32, field: u32, val: f32) -> u32 {
    (*ptr).engine.session.checkpoint(26, track * 256 + field);
    with_smp(ptr, track, |s, pool, bpm| {
        let ok = s.set(field, val);
        s.prepare(pool, bpm);
        ok as u32
    })
    .unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn session_smp_get(ptr: *mut WasmHost, track: u32, field: u32) -> f32 {
    smp_of(ptr, track).map_or(0.0, |s| s.get(field))
}

/// Loads pool sample `sample` into the SAMPLER (-1 empties it).
#[no_mangle]
pub unsafe extern "C" fn session_smp_sample(ptr: *mut WasmHost, track: u32, sample: i32) -> u32 {
    (*ptr).engine.session.checkpoint(0, 0);
    with_smp(ptr, track, |s, pool, bpm| {
        s.set_sample(sample, pool);
        s.prepare(pool, bpm);
        1
    })
    .unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn session_smp_note(ptr: *mut WasmHost, track: u32, note: u32, vel: f32) -> u32 {
    session_inst_note(ptr, track, note, vel)
}

/// Slice positions (frames) as floats in the ext buffer; returns the count.
#[no_mangle]
pub unsafe extern "C" fn session_smp_slices(ptr: *mut WasmHost, track: u32) -> u32 {
    let host = &mut *ptr;
    let Some(s) = host.engine.session.tracks.get(track as usize).filter(|t| t.used).and_then(|t| t.smp()) else { return 0 };
    let mut n = 0;
    for &x in s.slices().iter().take(USER_PCM_MAX) {
        host.ext_pcm[n] = x as f32;
        n += 1;
    }
    n as u32
}

/// Replaces the slice markers with `count` frame positions from the ext buffer (manual slicing).
#[no_mangle]
pub unsafe extern "C" fn session_smp_slices_set(ptr: *mut WasmHost, track: u32, count: u32) -> u32 {
    (*ptr).engine.session.checkpoint(0, 0);
    let host = &mut *ptr;
    let n = (count as usize).min(USER_PCM_MAX);
    let data: Vec<f32> = host.ext_pcm[..n].to_vec();
    let Some(s) = smp_of(ptr, track) else { return 0 };
    s.set_slices(&data) as u32
}

/// op 0 add marker at `frame` (returns its index), 1 move marker `index` to `frame`, 2 remove marker `index`.
#[no_mangle]
pub unsafe extern "C" fn session_smp_slice_edit(ptr: *mut WasmHost, track: u32, op: u32, index: u32, frame: f64) -> i32 {
    (*ptr).engine.session.checkpoint(27, track * 4 + op);
    let Some(s) = smp_of(ptr, track) else { return -1 };
    match op {
        0 => s.add_slice(frame),
        1 => s.move_slice(index as usize, frame) as i32,
        2 => s.remove_slice(index as usize) as i32,
        _ => -1,
    }
}

/// Runs slicing with the current slice fields; returns the slice count.
#[no_mangle]
pub unsafe extern "C" fn session_smp_analyse(ptr: *mut WasmHost, track: u32) -> u32 {
    with_smp(ptr, track, |s, pool, bpm| s.analyse(pool, bpm) as u32).unwrap_or(0)
}

/// Playing positions 0..1 of the active voices in the ext buffer; returns the count.
#[no_mangle]
pub unsafe extern "C" fn session_smp_voices(ptr: *mut WasmHost, track: u32) -> u32 {
    let host = &mut *ptr;
    let Some(s) = host.engine.session.tracks.get(track as usize).filter(|t| t.used).and_then(|t| t.smp()) else { return 0 };
    s.voice_positions(&mut host.ext_pcm[..64]) as u32
}

/// Warp: 0 "warp as" `beats`, 1 x2, 2 /2.
#[no_mangle]
pub unsafe extern "C" fn session_smp_warp(ptr: *mut WasmHost, track: u32, op: u32, beats: f64) -> u32 {
    (*ptr).engine.session.checkpoint(0, 0);
    let Some(s) = smp_of(ptr, track) else { return 0 };
    match op {
        0 if beats.is_finite() && beats > 0.0 => s.warp_as_beats(beats),
        1 => s.warp_scale(2.0),
        2 => s.warp_scale(0.5),
        _ => return 0,
    }
    1
}

/// "Slices to drum kit": the track's SAMPLER becomes a DRUM KIT with one pad per slice.
#[no_mangle]
pub unsafe extern "C" fn session_smp_to_kit(ptr: *mut WasmHost, track: u32) -> i32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.smp_to_kit(track as usize)
}

/// "Slices to MIDI clip" at `start` ticks (NaN: the playhead); returns the placement id or -1.
#[no_mangle]
pub unsafe extern "C" fn session_smp_to_clip(ptr: *mut WasmHost, track: u32, start: f64) -> i32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.smp_to_clip(track as usize, start)
}

// ---- older sampler exports, forwarded to the instruments ----

/// 0 DRUM KIT, 1 SAMPLER.
#[no_mangle]
pub unsafe extern "C" fn session_sampler_mode(ptr: *mut WasmHost, track: u32, keyed: u32) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    (s.set_instrument(track as usize, if keyed != 0 { InstKind::Sampler } else { InstKind::DrumKit }) > 0) as u32
}

/// Pad 0..15 = kit note 36 + pad, layer 0. field 0 sample, 1 gain (linear), 2 pan, 3 pitch st,
/// 4 start 0..1, 5 end 0..1, 6 reverse, 7 choke group.
#[no_mangle]
pub unsafe extern "C" fn session_sampler_pad_set(ptr: *mut WasmHost, track: u32, pad: u32, field: u32, val: f32) -> u32 {
    use inst_drumkit::{lf, pf};
    (*ptr).engine.session.checkpoint(8, track * 256 + pad * 16 + field);
    let Some(k) = kit_of(ptr, track) else { return 0 };
    if pad >= 16 || !val.is_finite() {
        return 0;
    }
    let p = 36 + pad as usize;
    let ok = match field {
        0 => k.layer_set(p, 0, lf::SAMPLE, val),
        1 => k.layer_set(p, 0, lf::GAIN, inst_drumkit::lin_to_db(val.clamp(0.0, 4.0))),
        2 => k.layer_set(p, 0, lf::PAN, val),
        3 => k.layer_set(p, 0, lf::TRANSPOSE, val),
        4 => k.layer_set(p, 0, lf::START, val),
        5 => {
            let st = k.layer_get(p, 0, lf::START);
            let len = if st < 1.0 { ((val.clamp(0.0, 1.0) - st) / (1.0 - st)).clamp(0.0, 1.0) } else { 0.0 };
            k.layer_set(p, 0, lf::LENGTH, len)
        }
        6 => k.layer_set(p, 0, lf::REVERSE, val),
        7 => k.pad_set(p, pf::CHOKE, val),
        _ => false,
    };
    ok as u32
}

/// field 0 sample, 1 root note, 2 loop on, 3 loop start 0..1, 4 loop end 0..1, 5 attack s, 6 decay s,
/// 7 sustain 0..1, 8 release s, 9 low-pass cutoff Hz, 10 resonance 0..1, 11 gain, 12 pan, 13 reverse.
#[no_mangle]
pub unsafe extern "C" fn session_sampler_keyed_set(ptr: *mut WasmHost, track: u32, field: u32, val: f32) -> u32 {
    use bass_synth_dsp::session::inst_sampler::field as sf;
    if !val.is_finite() {
        return 0;
    }
    if field == 0 {
        return session_smp_sample(ptr, track, val as i32);
    }
    let (f, v) = match field {
        1 => (sf::ROOT, val),
        2 => (sf::LOOP_ON, val),
        3 => {
            let end = session_smp_get(ptr, track, sf::END).max(1e-6);
            (sf::LOOP_LEN, ((end - val.clamp(0.0, 1.0)) / end).clamp(0.0, 1.0))
        }
        4 => (sf::END, val),
        5 => (sf::AENV_A, val),
        6 => (sf::AENV_D, val),
        7 => (sf::AENV_S, val),
        8 => (sf::AENV_R, val),
        9 => {
            session_smp_set(ptr, track, sf::FILTER_ON, (val < 19_000.0) as u8 as f32);
            (sf::FILTER_FREQ, val)
        }
        10 => (sf::FILTER_RES, val),
        11 => (sf::GAIN, inst_drumkit::lin_to_db(val.clamp(0.0, 4.0))),
        12 => (sf::PAN, val),
        13 => (sf::REVERSE, val),
        _ => return 0,
    };
    session_smp_set(ptr, track, f, v)
}

/// Plays a note on a track's instrument now (vel 0 = note off).
#[no_mangle]
pub unsafe extern "C" fn session_sampler_note(ptr: *mut WasmHost, track: u32, note: u32, vel: f32) -> u32 {
    session_inst_note(ptr, track, note, vel)
}

#[no_mangle]
pub unsafe extern "C" fn session_play(ptr: *mut WasmHost) {
    (*ptr).engine.set_pattern_playing(true);
}

#[no_mangle]
pub unsafe extern "C" fn session_stop(ptr: *mut WasmHost) {
    (*ptr).engine.set_pattern_playing(false);
}

/// Writes the placements of `track` as 7-float records (id, kind, clip, start, length, offset, looped)
/// to the ext PCM buffer; returns the count.
#[no_mangle]
pub unsafe extern "C" fn session_place_list(ptr: *mut WasmHost, track: u32) -> u32 {
    let host = &mut *ptr;
    host.engine.session.write_placements(track as usize, &mut host.ext_pcm[..USER_PCM_MAX]) as u32
}

#[no_mangle]
pub unsafe extern "C" fn session_seek(ptr: *mut WasmHost, tick: f64) {
    (*ptr).engine.session.seek(tick);
}

#[no_mangle]
pub unsafe extern "C" fn session_loop(ptr: *mut WasmHost, on: u32, start: f64, end: f64) {
    (*ptr).engine.session.checkpoint(12, 0);
    (*ptr).engine.session.set_loop(on != 0, start, end);
}

#[no_mangle]
pub unsafe extern "C" fn session_metronome(ptr: *mut WasmHost, on: u32, gain: f32, beats_per_bar: u32) {
    (*ptr).engine.session.checkpoint(14, 0);
    let m = &mut (*ptr).engine.session.metronome;
    m.on = on != 0;
    if gain.is_finite() {
        m.gain = gain.clamp(0.0, 2.0);
    }
    m.beats_per_bar = beats_per_bar.clamp(1, 32);
}

/// Plays a pool sample once at its own rate; a negative id stops the preview.
#[no_mangle]
pub unsafe extern "C" fn session_preview(ptr: *mut WasmHost, sample: i32, gain: f32) {
    let bpm = (*ptr).engine.bpm as f64;
    let s = &mut (*ptr).engine.session;
    if sample < 0 {
        s.preview.stop();
    } else {
        s.preview_start(sample, if gain.is_finite() { gain.clamp(0.0, 4.0) } else { 1.0 }, bpm);
    }
}

// ---- warp (audio clips, SAMPLER, DRUM KIT pad layers, library preview, pool samples) ----
// Target (kind, a, b, c): 0 clip (a = clip id), 1 SAMPLER (a = track), 2 pad layer (a = track,
// b = pad note, c = layer), 3 library preview, 4 pool sample (a = sample id; analysis only).

/// Sets warp field `field` (0 on, 1 mode 0..5, 2 transpose, 3 detune, 4 BEATS preserve grid in beats
/// (0 = transients), 5 transient loop 0..2, 6 transient envelope, 7 grain ms, 8 flux, 9 formants,
/// 10 envelope resolution, 11 quality 0..2). Returns 1 on success.
#[no_mangle]
pub unsafe extern "C" fn session_warp_set(ptr: *mut WasmHost, kind: u32, a: u32, b: u32, c: u32, field: u32, value: f64) -> u32 {
    let Some(t) = Target::from_args(kind, a, b, c) else { return 0 };
    let bpm = (*ptr).engine.bpm as f64;
    let s = &mut (*ptr).engine.session;
    if kind != 3 && kind != 4 {
        s.checkpoint(11, kind * 1_000_000 + a * 4096 + b * 8 + c + field * 100_000_000);
    }
    s.warp_set(t, field, value, bpm) as u32
}

/// Reads warp field `field` (the settable ones plus 12 original tempo, 13 marker count, 14 transient
/// count, 15 warped beats, 16 analysis progress, 17 read-ahead frames, 18 first downbeat frame).
#[no_mangle]
pub unsafe extern "C" fn session_warp_get(ptr: *mut WasmHost, kind: u32, a: u32, b: u32, c: u32, field: u32) -> f64 {
    let Some(t) = Target::from_args(kind, a, b, c) else { return f64::NAN };
    let s = &(*ptr).engine.session;
    s.warp_get(t, field)
}

/// Warp command: 0 auto-warp (call until it returns 1), 1 x2, 2 :2, 3 as `arg` beats, 4 as `arg` bars,
/// 5 warp from marker `arg`, 6 from marker `arg` straight at the detected tempo, 7 from marker `arg`
/// at the project tempo, 8 quantise markers to `arg` beats, 9 reset, 10 detect transients (count).
#[no_mangle]
pub unsafe extern "C" fn session_warp_cmd(ptr: *mut WasmHost, kind: u32, a: u32, b: u32, c: u32, cmd: u32, arg: f64) -> f64 {
    let Some(t) = Target::from_args(kind, a, b, c) else { return 0.0 };
    let bpm = (*ptr).engine.bpm as f64;
    let s = &mut (*ptr).engine.session;
    let progressive = matches!(cmd, 0 | 5 | 6);
    let analysed = match s.warp_region_sample(t) {
        Some(id) => s.analysis(id).is_some(),
        None => false,
    };
    if kind != 3 && kind != 4 && (!progressive || analysed) {
        s.checkpoint(0, 0);
    }
    s.warp_cmd(t, cmd, if arg.is_finite() { arg } else { 0.0 }, bpm)
}

/// Writes the warp markers as (source frame, beat) pairs to the ext PCM buffer; returns the count.
#[no_mangle]
pub unsafe extern "C" fn session_warp_markers(ptr: *mut WasmHost, kind: u32, a: u32, b: u32, c: u32) -> u32 {
    let Some(t) = Target::from_args(kind, a, b, c) else { return 0 };
    let host = &mut *ptr;
    let m = host.engine.session.warp_markers(t);
    let n = m.len().min(USER_PCM_MAX / 2);
    for (i, (x, beat)) in m.iter().take(n).enumerate() {
        host.ext_pcm[2 * i] = *x as f32;
        host.ext_pcm[2 * i + 1] = *beat as f32;
    }
    n as u32
}

/// Replaces the warp markers with `count` (source frame, beat) pairs from the ext PCM buffer.
#[no_mangle]
pub unsafe extern "C" fn session_warp_markers_set(ptr: *mut WasmHost, kind: u32, a: u32, b: u32, c: u32, count: u32) -> u32 {
    let Some(t) = Target::from_args(kind, a, b, c) else { return 0 };
    let host = &mut *ptr;
    if kind != 3 {
        host.engine.session.checkpoint(0, 0);
    }
    let n = (count as usize * 2).min(USER_PCM_MAX);
    let pairs: Vec<f32> = host.ext_pcm[..n].to_vec();
    host.engine.session.warp_set_markers(t, &pairs) as u32
}

/// op 0 moves marker `index` (or appends one at index == count), op 1 removes it. Returns 1 on success.
#[no_mangle]
pub unsafe extern "C" fn session_warp_marker_edit(ptr: *mut WasmHost, kind: u32, a: u32, b: u32, c: u32, op: u32, index: u32, frame: f64, beat: f64) -> u32 {
    let Some(t) = Target::from_args(kind, a, b, c) else { return 0 };
    let s = &mut (*ptr).engine.session;
    if kind != 3 {
        s.checkpoint(12, kind * 1_000_000 + a * 4096 + index);
    }
    s.warp_marker_edit(t, op, index as usize, frame, beat) as u32
}

/// Writes the target's transients (source frames) to the ext PCM buffer; returns the count.
#[no_mangle]
pub unsafe extern "C" fn session_warp_transients(ptr: *mut WasmHost, kind: u32, a: u32, b: u32, c: u32) -> u32 {
    let Some(t) = Target::from_args(kind, a, b, c) else { return 0 };
    let host = &mut *ptr;
    let v = host.engine.session.warp_transients(t);
    let n = v.len().min(USER_PCM_MAX);
    for (i, x) in v.iter().take(n).enumerate() {
        host.ext_pcm[i] = *x as f32;
    }
    n as u32
}

/// Places pool sample `sample` on audio track `track` at `start` ticks: warped to the project tempo
/// from its analysis when `warp` is 1 (a loop), unwarped otherwise. Returns the placement id or -1.
#[no_mangle]
pub unsafe extern "C" fn session_place_loop(ptr: *mut WasmHost, track: u32, sample: i32, start: f64, warp: u32) -> i32 {
    let bpm = (*ptr).engine.bpm as f64;
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.place_loop(track as usize, sample, start, bpm, warp != 0)
}

/// Head: playing, tick, beat, bpm, loop on, loop start, loop end, preview on, preview frame, metronome on,
/// pool samples, tracks used; then per track (8): used, kind, peak L, peak R, sounding placement id,
/// sounding notes/voices, placements, mute | solo << 1. Reading clears the peaks.
#[no_mangle]
pub unsafe extern "C" fn session_state_ptr(ptr: *mut WasmHost) -> *const f32 {
    let host = &mut *ptr;
    host.engine.session.write_state(&mut host.session_state);
    host.session_state.as_ptr()
}

#[no_mangle]
pub extern "C" fn session_state_len() -> usize {
    Session::STATE_LEN
}

/// Splits placement `id` at `tick`; returns the id of the new right-hand placement or -1.
#[no_mangle]
pub unsafe extern "C" fn session_place_split(ptr: *mut WasmHost, id: u32, tick: f64) -> i32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.split_placement(id, tick)
}

/// Copies placement `id` to `start` (NaN: right after it) on its track; returns the new id or -1.
#[no_mangle]
pub unsafe extern "C" fn session_place_duplicate(ptr: *mut WasmHost, id: u32, start: f64) -> i32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.duplicate_placement(id, start)
}

/// Deep copy of a clip (kind 0 MIDI, 1 audio); returns the new clip id or -1.
#[no_mangle]
pub unsafe extern "C" fn session_clip_duplicate(ptr: *mut WasmHost, kind: u32, clip: u32) -> i32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.duplicate_clip(if kind == 0 { ClipRef::Midi(clip) } else { ClipRef::Audio(clip) })
}

/// Merges the placements of `track` overlapping [start, end) ticks into one new clip (MIDI, or a
/// rendered warped audio clip on audio tracks) placed at `start`; returns the new placement id or -1.
#[no_mangle]
pub unsafe extern "C" fn session_consolidate(ptr: *mut WasmHost, track: u32, start: f64, end: f64) -> i32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.consolidate(track as usize, start, end)
}

/// Quantises a MIDI clip's note starts to `grid` ticks by `amount` 0..1 with `swing` 0..1; returns notes moved.
#[no_mangle]
pub unsafe extern "C" fn session_midi_quantize(ptr: *mut WasmHost, clip: u32, grid: f64, amount: f64, swing: f64) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.quantize_midi(clip as usize, grid, amount, swing) as u32
}

#[no_mangle]
pub unsafe extern "C" fn session_midi_transpose(ptr: *mut WasmHost, clip: u32, semis: i32) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.transpose_midi(clip as usize, semis) as u32
}

/// Reverses source frames [a, b) of an audio clip into a new pool sample it then plays; returns the sample id or -1.
#[no_mangle]
pub unsafe extern "C" fn session_audio_reverse_region(ptr: *mut WasmHost, clip: u32, a: f64, b: f64) -> i32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.reverse_region(clip as usize, a, b)
}

/// Renders [start, end) ticks plus `tail_s` offline into a new stereo pool sample: `track` -1 the
/// whole arrangement through the master stage, else that track after its inserts and before its
/// fader. Returns the sample id or -1.
#[no_mangle]
pub unsafe extern "C" fn session_bounce(ptr: *mut WasmHost, track: i32, start: f64, end: f64, tail_s: f64) -> i32 {
    (*ptr).engine.bounce(track, start, end, tail_s)
}

/// Freezes track 1..7 (plays its bounce; instrument and inserts sleep); returns the bounce sample id or -1.
#[no_mangle]
pub unsafe extern "C" fn session_freeze(ptr: *mut WasmHost, track: u32, tail_s: f64) -> i32 {
    (*ptr).engine.session.checkpoint(0, 0);
    (*ptr).engine.freeze_track(track as usize, tail_s)
}

#[no_mangle]
pub unsafe extern "C" fn session_unfreeze(ptr: *mut WasmHost, track: u32) -> u32 {
    (*ptr).engine.session.checkpoint(0, 0);
    (*ptr).engine.session.unfreeze(track as usize) as u32
}

/// Per track (0..7) or send return (8, 9): field 0 frozen bounce sample id (-1 none), 1 has its own
/// synth engine, 2 insert chain has modules, 3 insert chain asleep, 4 synth voices sounding,
/// 5 send return peak L, 6 send return peak R (8 / 9 only; reading clears them).
#[no_mangle]
pub unsafe extern "C" fn session_track_info(ptr: *mut WasmHost, track: u32, field: u32) -> f32 {
    let s = &mut (*ptr).engine.session;
    let t = track as usize;
    if field >= 5 {
        return s.send_peak(t, field as usize - 5);
    }
    let Some(c) = s.chain(t) else { return -1.0 };
    let (live, idle) = (c.live() as u8 as f32, c.idle() as u8 as f32);
    match field {
        2 => return live,
        3 => return idle,
        _ => {}
    }
    let Some(tr) = s.tracks.get(t) else { return -1.0 };
    match field {
        0 => tr.frozen.map_or(-1.0, |f| f.sample as f32),
        1 => tr.synth.is_some() as u8 as f32,
        4 => tr.synth.as_ref().map_or(0.0, |e| e.active_voice_count() as f32),
        _ => -1.0,
    }
}

/// Undoes the newest session edit; returns its command id or -1.
#[no_mangle]
pub unsafe extern "C" fn session_undo(ptr: *mut WasmHost) -> f64 {
    (*ptr).engine.session.undo() as f64
}

/// Redoes the newest undone edit; returns its command id or -1.
#[no_mangle]
pub unsafe extern "C" fn session_redo(ptr: *mut WasmHost) -> f64 {
    (*ptr).engine.session.redo() as f64
}

/// which 0: undo steps available, 1: redo steps available, 2: command id of the newest undo step.
#[no_mangle]
pub unsafe extern "C" fn session_undo_info(ptr: *mut WasmHost, which: u32) -> u32 {
    let s = &(*ptr).engine.session;
    let (u, r) = s.undo_depth();
    match which {
        0 => u as u32,
        1 => r as u32,
        2 => s.last_command(),
        _ => 0,
    }
}

/// Serialises the session into the document buffer; returns its byte length (`session_doc_ptr`).
#[no_mangle]
pub unsafe extern "C" fn session_save(ptr: *mut WasmHost) -> usize {
    let host = &mut *ptr;
    host.session_doc = host.engine.session.save();
    host.session_doc.len()
}

#[no_mangle]
pub unsafe extern "C" fn session_doc_ptr(ptr: *mut WasmHost) -> *mut u8 {
    (*ptr).session_doc.as_mut_ptr()
}

/// Makes the document buffer `len` bytes long (for a load) and returns its address.
#[no_mangle]
pub unsafe extern "C" fn session_doc_reserve(ptr: *mut WasmHost, len: usize) -> *mut u8 {
    let host = &mut *ptr;
    host.session_doc.resize(len.min(1 << 28), 0);
    host.session_doc.as_mut_ptr()
}

/// Loads the document in the document buffer (`len` bytes); the sample pool is kept. Returns 1 on success.
#[no_mangle]
pub unsafe extern "C" fn session_load(ptr: *mut WasmHost, len: usize) -> u32 {
    let host = &mut *ptr;
    let n = len.min(host.session_doc.len());
    let doc = core::mem::take(&mut host.session_doc);
    let ok = host.engine.session.load(&doc[..n]);
    host.session_doc = doc;
    ok as u32
}

/// Samples the document in the buffer refers to, as 8 floats each in the ext PCM buffer: id, frames,
/// channels, rate, then the 64-bit content hash as four 16-bit parts, highest first. Returns the count.
#[no_mangle]
pub unsafe extern "C" fn session_doc_samples(ptr: *mut WasmHost, len: usize) -> u32 {
    let host = &mut *ptr;
    let n = len.min(host.session_doc.len());
    let Some(refs) = Session::doc_samples(&host.session_doc[..n]) else { return 0 };
    for (i, r) in refs.iter().enumerate() {
        let o = &mut host.ext_pcm[i * 8..i * 8 + 8];
        let h = |k: u32| ((r.hash >> (16 * k)) & 0xFFFF) as f32;
        o.copy_from_slice(&[r.id as f32, r.frames as f32, r.channels as f32, r.rate, h(3), h(2), h(1), h(0)]);
    }
    refs.len() as u32
}

/// Writes the name of document sample `index` (from `session_doc_samples`) to the text buffer.
#[no_mangle]
pub unsafe extern "C" fn session_doc_sample_name(ptr: *mut WasmHost, len: usize, index: u32) -> usize {
    let host = &mut *ptr;
    let n = len.min(host.session_doc.len());
    let Some(refs) = Session::doc_samples(&host.session_doc[..n]) else { return 0 };
    let Some(r) = refs.get(index as usize) else { return 0 };
    let name = r.name.clone();
    write_text(host, &name)
}

/// Names pool sample `id` from `len` bytes of the text buffer.
#[no_mangle]
pub unsafe extern "C" fn session_sample_name(ptr: *mut WasmHost, id: u32, len: usize) -> u32 {
    let host = &mut *ptr;
    let n = len.min(TEXT_BUF_LEN);
    let Ok(name) = core::str::from_utf8(&host.text[..n]) else { return 0 };
    let name = name.to_owned();
    host.engine.session.pool.set_name(id as usize, &name) as u32
}

/// Content hash of pool sample `id`: high 32 bits when `high` is 1, else low 32 bits.
#[no_mangle]
pub unsafe extern "C" fn session_sample_hash(ptr: *mut WasmHost, id: u32, high: u32) -> u32 {
    let Some(s) = (*ptr).engine.session.pool.get(id as i32) else { return 0 };
    let h = bass_synth_dsp::session::store::sample_hash(s);
    if high != 0 { (h >> 32) as u32 } else { h as u32 }
}

#[no_mangle]
pub extern "C" fn engine_lfo_factory_count() -> usize {
    bass_synth_dsp::factory_lfo::factory_lfo_shapes().len()
}

/// Writes "name\ncategory\nsync div\ntriplet/dotted" for factory LFO shape `index`; returns the byte length (0 when out of range).
#[no_mangle]
pub unsafe extern "C" fn engine_lfo_factory_info(ptr: *mut WasmHost, index: u32) -> usize {
    let Some(s) = bass_synth_dsp::factory_lfo::factory_lfo_shapes().get(index as usize) else { return 0 };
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
    edit_target_touch(ptr);
    tgt(ptr).load_factory_lfo_shape(lfo as usize, index as usize, flags & 1 != 0) as u32
}

#[no_mangle]
pub extern "C" fn engine_fx_preset_count() -> usize {
    bass_synth_dsp::factory_fx::FX_RACK_PRESETS.len()
}

/// Writes "name\ncategory" of a factory FX rack preset into the text buffer.
#[no_mangle]
pub unsafe extern "C" fn engine_fx_preset_info(ptr: *mut WasmHost, index: u32) -> usize {
    let Some(p) = bass_synth_dsp::factory_fx::FX_RACK_PRESETS.get(index as usize) else { return 0 };
    write_text(&mut *ptr, &format!("{}\n{}", p.name, p.category))
}

#[no_mangle]
pub unsafe extern "C" fn engine_fx_preset_apply(ptr: *mut WasmHost, index: u32) {
    edit_target_touch(ptr);
    let host = &mut *ptr;
    tgt(ptr).apply_fx_rack_preset(index as usize);
    tgt(ptr).write_telemetry(&mut host.telemetry);
}

#[no_mangle]
pub extern "C" fn engine_filter_preset_count() -> usize {
    bass_synth_dsp::factory_filter::FILTER_PRESETS.len()
}

/// Writes "name\ncategory" of a factory filter preset into the text buffer.
#[no_mangle]
pub unsafe extern "C" fn engine_filter_preset_info(ptr: *mut WasmHost, index: u32) -> usize {
    let Some(p) = bass_synth_dsp::factory_filter::FILTER_PRESETS.get(index as usize) else { return 0 };
    write_text(&mut *ptr, &format!("{}\n{}", p.name, p.category))
}

/// Applies a factory filter preset to FILTER 1 (`filter` 0) or FILTER 2 (1).
#[no_mangle]
pub unsafe extern "C" fn engine_filter_preset_apply(ptr: *mut WasmHost, index: u32, filter: u32) {
    edit_target_touch(ptr);
    let host = &mut *ptr;
    tgt(ptr).apply_filter_preset(index as usize, filter as usize);
    tgt(ptr).write_telemetry(&mut host.telemetry);
}

// ---- session: undo groups, clip extras and note operations ----

/// Opens (`on` 1) or closes (0) an undo group: the edits made while it is open are one undo step.
#[no_mangle]
pub unsafe extern "C" fn session_undo_group(ptr: *mut WasmHost, on: u32) -> u32 {
    (*ptr).engine.session.undo_group(on != 0);
    1
}

/// Records an undo step for an edit that changes nothing in the engine; returns its command id.
#[no_mangle]
pub unsafe extern "C" fn session_undo_mark(ptr: *mut WasmHost) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.last_command()
}

/// Forgets the session undo and redo history.
#[no_mangle]
pub unsafe extern "C" fn session_undo_clear(ptr: *mut WasmHost) -> u32 {
    (*ptr).engine.session.undo_clear();
    1
}

/// Audio clip extras. field 0 pan -1..1, 1 fade-in shape -1..1, 2 fade-out shape -1..1, 3 loop
/// start and 4 loop length (frames from the region start, beats when warped; length 0 loops the
/// whole region), 5 mute.
#[no_mangle]
pub unsafe extern "C" fn session_audio_clip_ext_set(ptr: *mut WasmHost, clip: u32, field: u32, val: f64) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(30, clip * 32 + field);
    s.audio_ext_set(clip as usize, field, val) as u32
}

/// Same fields as `session_audio_clip_ext_set`, plus 6 envelope point count.
#[no_mangle]
pub unsafe extern "C" fn session_audio_clip_ext_get(ptr: *mut WasmHost, clip: u32, field: u32) -> f64 {
    (*ptr).engine.session.audio_ext_get(clip as usize, field)
}

/// Replaces an audio clip's volume envelope with `count` (tick from the clip origin, gain 0..4)
/// pairs from the ext PCM buffer; returns the points kept.
#[no_mangle]
pub unsafe extern "C" fn session_audio_env_put(ptr: *mut WasmHost, clip: u32, count: u32) -> u32 {
    let host = &mut *ptr;
    host.engine.session.checkpoint(31, clip);
    let n = (count as usize * 2).min(USER_PCM_MAX) / 2 * 2;
    let Some(c) = host.engine.session.audio_clip_mut(clip as usize) else { return 0 };
    c.set_env(&host.ext_pcm[..n]);
    c.env.len() as u32
}

/// Writes an audio clip's envelope as (tick, gain) pairs into the ext PCM buffer; returns the count.
#[no_mangle]
pub unsafe extern "C" fn session_audio_env_read(ptr: *mut WasmHost, clip: u32) -> u32 {
    let host = &mut *ptr;
    let Some(Some(c)) = host.engine.session.audio_clips.get(clip as usize) else { return 0 };
    for (i, e) in c.env.iter().enumerate() {
        host.ext_pcm[i * 2] = e.0 as f32;
        host.ext_pcm[i * 2 + 1] = e.1;
    }
    c.env.len() as u32
}

/// Sets the clip gain so its region peaks at full scale; returns the gain (0: silent or no clip).
#[no_mangle]
pub unsafe extern "C" fn session_audio_normalize(ptr: *mut WasmHost, clip: u32) -> f64 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.normalize_audio(clip as usize) as f64
}

#[no_mangle]
pub unsafe extern "C" fn session_midi_clip_mute(ptr: *mut WasmHost, clip: u32, on: u32) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.midi_mute(clip as usize, on != 0) as u32
}

/// Replaces a MIDI clip's notes with `count` records of 6 floats from the ext PCM buffer: start
/// tick, length ticks, pitch, velocity 0..1, mute, chance 0..1. Returns the notes kept.
#[no_mangle]
pub unsafe extern "C" fn session_midi_clip_put(ptr: *mut WasmHost, clip: u32, count: u32) -> u32 {
    let host = &mut *ptr;
    host.engine.session.checkpoint(32, clip);
    let n = (count as usize * 6).min(USER_PCM_MAX) / 6 * 6;
    let Some(c) = host.engine.session.midi_clip_mut(clip as usize) else { return 0 };
    c.set_notes6(&host.ext_pcm[..n]);
    c.notes.len() as u32
}

/// Writes a MIDI clip's notes as 6-float records into the ext PCM buffer; returns the count, or
/// -1 when the clip does not exist.
#[no_mangle]
pub unsafe extern "C" fn session_midi_clip_read(ptr: *mut WasmHost, clip: u32) -> i32 {
    let host = &mut *ptr;
    let Some(Some(c)) = host.engine.session.midi_clips.get(clip as usize) else { return -1 };
    let n = c.notes.len().min(USER_PCM_MAX / 6);
    for (i, x) in c.notes.iter().take(n).enumerate() {
        host.ext_pcm[i * 6..i * 6 + 6].copy_from_slice(&[x.start as f32, x.len as f32, x.pitch as f32, x.vel, x.mute as u8 as f32, x.chance]);
    }
    n as i32
}

/// Writes a MIDI clip's notes as 5-float records (start, length, pitch, velocity, mute); returns
/// the count, or -1 when the clip does not exist.
#[no_mangle]
pub unsafe extern "C" fn session_midi_clip_notes(ptr: *mut WasmHost, clip: u32) -> i32 {
    let host = &mut *ptr;
    let Some(Some(c)) = host.engine.session.midi_clips.get(clip as usize) else { return -1 };
    let n = c.notes.len().min(USER_PCM_MAX / 5);
    for (i, x) in c.notes.iter().take(n).enumerate() {
        host.ext_pcm[i * 5..i * 5 + 5].copy_from_slice(&[x.start as f32, x.len as f32, x.pitch as f32, x.vel, x.mute as u8 as f32]);
    }
    n as i32
}

/// field 0 length ticks, 1 looped, 2 mute, 3 note count, 4 controller point count.
#[no_mangle]
pub unsafe extern "C" fn session_midi_clip_get(ptr: *mut WasmHost, clip: u32, field: u32) -> f64 {
    (&(*ptr).engine.session).midi_clip_prop(clip as usize, field)
}

/// Replaces a MIDI clip's controller points with `count` records of 3 floats from the ext PCM
/// buffer: tick, lane (0 pitch bend -1..1, 1 mod wheel 0..1), value. Returns the points kept.
#[no_mangle]
pub unsafe extern "C" fn session_midi_ctl_put(ptr: *mut WasmHost, clip: u32, count: u32) -> u32 {
    let host = &mut *ptr;
    host.engine.session.checkpoint(33, clip);
    let n = (count as usize * 3).min(USER_PCM_MAX) / 3 * 3;
    let Some(c) = host.engine.session.midi_clip_mut(clip as usize) else { return 0 };
    c.set_ctl(&host.ext_pcm[..n]);
    c.ctl.len() as u32
}

/// Writes a MIDI clip's controller points as (tick, lane, value) records; returns the count.
#[no_mangle]
pub unsafe extern "C" fn session_midi_ctl_read(ptr: *mut WasmHost, clip: u32) -> u32 {
    let host = &mut *ptr;
    let Some(Some(c)) = host.engine.session.midi_clips.get(clip as usize) else { return 0 };
    for (i, p) in c.ctl.iter().enumerate() {
        host.ext_pcm[i * 3..i * 3 + 3].copy_from_slice(&[p.tick as f32, p.lane as f32, p.val]);
    }
    c.ctl.len() as u32
}

/// Runs note operation `op` (see `session::edit::note_op`) over `count` records of 7 floats in
/// the ext PCM buffer (start, length, pitch, velocity, mute, chance, selected) and writes the
/// result back; returns the note count. Changes no session state.
#[no_mangle]
pub unsafe extern "C" fn session_notes_op(ptr: *mut WasmHost, op: u32, count: u32, a: f64, b: f64, c: f64) -> u32 {
    use bass_synth_dsp::session::edit::{note_op, notes_from, notes_into, NOTE_OP_FIELDS};
    let host = &mut *ptr;
    let n = (count as usize * NOTE_OP_FIELDS).min(USER_PCM_MAX) / NOTE_OP_FIELDS * NOTE_OP_FIELDS;
    let mut notes = notes_from(&host.ext_pcm[..n]);
    note_op(&mut notes, op, a, b, c, USER_PCM_MAX / NOTE_OP_FIELDS);
    notes_into(&notes, &mut host.ext_pcm) as u32
}

/// field 0 frames, 1 channels, 2 sample rate of a pool sample (-1 when it does not exist).
#[no_mangle]
pub unsafe extern "C" fn session_sample_info(ptr: *mut WasmHost, id: u32, field: u32) -> f64 {
    let host = &mut *ptr;
    let Some(s) = host.engine.session.pool.get(id as i32) else { return -1.0 };
    match field {
        0 => s.frames() as f64,
        1 => if s.stereo { 2.0 } else { 1.0 },
        _ => s.rate as f64,
    }
}

/// Copies up to `len` frames of channel `ch` of a pool sample from frame `offset` into the ext
/// PCM buffer; returns the frames copied.
#[no_mangle]
pub unsafe extern "C" fn session_sample_read(ptr: *mut WasmHost, id: u32, ch: u32, offset: u32, len: u32) -> u32 {
    let host = &mut *ptr;
    let Some(s) = host.engine.session.pool.get(id as i32) else { return 0 };
    let n = (len as usize).min(USER_PCM_MAX).min(s.frames().saturating_sub(offset as usize));
    for i in 0..n {
        host.ext_pcm[i] = s.read(ch as usize, (offset as usize + i) as f64);
    }
    n as u32
}

// ---- MIDI effects ----

/// Adds a MIDI effect device (kind 1..7) at slot `at` (< 0: append); returns its slot or -1.
#[no_mangle]
pub unsafe extern "C" fn session_midifx_add(ptr: *mut WasmHost, track: u32, kind: u32, at: i32) -> i32 {
    let at = if at < 0 { None } else { Some(at as usize) };
    (*ptr).engine.session.midifx_add(track as usize, kind.min(255) as u8, at).map_or(-1, |i| i as i32)
}

#[no_mangle]
pub unsafe extern "C" fn session_midifx_remove(ptr: *mut WasmHost, track: u32, slot: u32) -> u32 {
    (*ptr).engine.session.midifx_remove(track as usize, slot as usize) as u32
}

#[no_mangle]
pub unsafe extern "C" fn session_midifx_move(ptr: *mut WasmHost, track: u32, from: u32, to: u32) -> u32 {
    (*ptr).engine.session.midifx_move(track as usize, from as usize, to as usize) as u32
}

/// Duplicates device `slot` of `track` onto `dst_track` at `at` (< 0: append); returns the new slot or -1.
#[no_mangle]
pub unsafe extern "C" fn session_midifx_copy(ptr: *mut WasmHost, track: u32, slot: u32, dst_track: u32, at: i32) -> i32 {
    let at = if at < 0 { None } else { Some(at as usize) };
    (*ptr).engine.session.midifx_copy(track as usize, slot as usize, dst_track as usize, at).map_or(-1, |i| i as i32)
}

#[no_mangle]
pub unsafe extern "C" fn session_midifx_clear(ptr: *mut WasmHost, track: u32) -> u32 {
    (*ptr).engine.session.midifx_clear(track as usize) as u32
}

#[no_mangle]
pub unsafe extern "C" fn session_midifx_set_on(ptr: *mut WasmHost, track: u32, slot: u32, on: u32) -> u32 {
    (*ptr).engine.session.midifx_set_on(track as usize, slot as usize, on != 0) as u32
}

/// 1 on, 0 off, -1 no such device.
#[no_mangle]
pub unsafe extern "C" fn session_midifx_is_on(ptr: *mut WasmHost, track: u32, slot: u32) -> i32 {
    (*ptr).engine.session.midifx_is_on(track as usize, slot as usize).map_or(-1, |v| v as i32)
}

#[no_mangle]
pub unsafe extern "C" fn session_midifx_count(ptr: *mut WasmHost, track: u32) -> u32 {
    (*ptr).engine.session.midifx_count(track as usize) as u32
}

/// Kind 1..7 of device `slot`, 0 when there is none.
#[no_mangle]
pub unsafe extern "C" fn session_midifx_kind(ptr: *mut WasmHost, track: u32, slot: u32) -> i32 {
    (*ptr).engine.session.midifx_kind(track as usize, slot as usize) as i32
}

/// Sets a device field (clamped to its range); drags on one field are one undo step.
#[no_mangle]
pub unsafe extern "C" fn session_midifx_set(ptr: *mut WasmHost, track: u32, slot: u32, field: u32, v: f32) -> u32 {
    (*ptr).engine.session.midifx_set(track as usize, slot as usize, field as usize, v) as u32
}

/// Field value, NaN when there is no such device or field.
#[no_mangle]
pub unsafe extern "C" fn session_midifx_get(ptr: *mut WasmHost, track: u32, slot: u32, field: u32) -> f32 {
    (*ptr).engine.session.midifx_get(track as usize, slot as usize, field as usize).unwrap_or(f32::NAN)
}

/// Writes kind, on, held notes per device (3 floats each) into the ext PCM buffer; returns the device count.
#[no_mangle]
pub unsafe extern "C" fn session_midifx_list(ptr: *mut WasmHost, track: u32) -> u32 {
    let host = &mut *ptr;
    host.engine.session.midifx_list(track as usize, &mut host.ext_pcm) as u32
}

/// Releases every note the MIDI effects of `track` (-1: all tracks) hold and resets arps and holds.
#[no_mangle]
pub unsafe extern "C" fn session_midifx_panic(ptr: *mut WasmHost, track: i32) -> u32 {
    let t = if track < 0 { None } else { Some(track as usize) };
    (*ptr).engine.session.midifx_panic(t);
    1
}

#[no_mangle]
pub unsafe extern "C" fn session_midifx_field_count(_ptr: *mut WasmHost, kind: u32) -> u32 {
    bass_synth_dsp::session::midifx::fields(kind.min(255) as u8).len() as u32
}

/// which 0 min, 1 max, 2 default, 3 integer (1/0); NaN for a bad kind or field.
#[no_mangle]
pub unsafe extern "C" fn session_midifx_field_info(_ptr: *mut WasmHost, kind: u32, field: u32, which: u32) -> f32 {
    let Some(d) = bass_synth_dsp::session::midifx::fields(kind.min(255) as u8).get(field as usize) else { return f32::NAN };
    match which {
        0 => d.min,
        1 => d.max,
        2 => d.def,
        _ => d.int as u8 as f32,
    }
}

#[no_mangle]
pub unsafe extern "C" fn session_midifx_scale_count(_ptr: *mut WasmHost) -> u32 {
    bass_synth_dsp::session::midifx::SCALES.len() as u32
}

/// 12-bit mask (bit 0 = root) of scale type `scale`, 0 when out of range.
#[no_mangle]
pub unsafe extern "C" fn session_midifx_scale_mask(_ptr: *mut WasmHost, scale: u32) -> u32 {
    bass_synth_dsp::session::midifx::SCALES.get(scale as usize).map_or(0, |&m| m as u32)
}

// ---- tracks, MIDI clip model, placements and time ranges ----

fn ext_ids(host: &WasmHost, count: u32) -> Vec<u32> {
    let n = (count as usize).min(USER_PCM_MAX);
    host.ext_pcm[..n].iter().filter(|v| v.is_finite() && **v >= 0.0).map(|&v| v as u32).collect()
}

fn ids_out(host: &mut WasmHost, ids: &[u32]) -> u32 {
    let n = ids.len().min(USER_PCM_MAX);
    for (o, &id) in host.ext_pcm[..n].iter_mut().zip(ids) {
        *o = id as f32;
    }
    n as u32
}

fn text_in(host: &WasmHost, len: usize) -> Option<String> {
    let n = len.min(TEXT_BUF_LEN);
    core::str::from_utf8(&host.text[..n]).ok().map(str::to_owned)
}

/// which 0 MAX_TRACKS, 1 return A id, 2 return B id, 3 master id, 4 return count.
#[no_mangle]
pub extern "C" fn session_ids(_ptr: *mut WasmHost, which: u32) -> i32 {
    use bass_synth_dsp::session::{MASTER_ID, MAX_TRACKS, SEND_A};
    match which {
        0 => MAX_TRACKS as i32,
        1 => SEND_A as i32,
        2 => SEND_A as i32 + 1,
        3 => MASTER_ID as i32,
        4 => 2,
        _ => -1,
    }
}

/// Tracks in display order, then the shown returns and the master, as 16-float records in ext.
#[no_mangle]
pub unsafe extern "C" fn session_track_list(ptr: *mut WasmHost) -> u32 {
    let host = &mut *ptr;
    host.engine.session.track_list(&mut host.ext_pcm[..USER_PCM_MAX]) as u32
}

#[no_mangle]
pub unsafe extern "C" fn session_track_name_set(ptr: *mut WasmHost, track: u32, len: usize) -> u32 {
    let host = &mut *ptr;
    let Some(name) = text_in(host, len) else { return 0 };
    host.engine.session.checkpoint(42, track);
    host.engine.session.set_track_name(track as usize, &name) as u32
}

#[no_mangle]
pub unsafe extern "C" fn session_track_name(ptr: *mut WasmHost, track: u32) -> usize {
    let host = &mut *ptr;
    let name = host.engine.session.track_name(track as usize);
    write_text(host, &name)
}

/// field 0 colour (palette index), 1 display position.
#[no_mangle]
pub unsafe extern "C" fn session_track_set(ptr: *mut WasmHost, track: u32, field: u32, val: f32) -> u32 {
    let s = &mut (*ptr).engine.session;
    if !val.is_finite() {
        return 0;
    }
    match field {
        0 => {
            s.checkpoint(43, track);
            s.set_track_color(track as usize, val as i32) as u32
        }
        1 => {
            s.checkpoint(0, 0);
            s.track_move(track as usize, val.max(0.0) as usize) as u32
        }
        _ => 0,
    }
}

/// field 0 colour, 1 display position, 2 kind (3 MIDI, 2 audio, 4 return, 5 master), 3 instrument.
#[no_mangle]
pub unsafe extern "C" fn session_track_get(ptr: *mut WasmHost, track: u32, field: u32) -> f32 {
    use bass_synth_dsp::session::{MASTER_ID, MAX_TRACKS, SEND_A};
    let s = &(*ptr).engine.session;
    let t = track as usize;
    let exists = if t < MAX_TRACKS { s.tracks[t].used } else { t == SEND_A && s.meta.returns_shown[0] || t == SEND_A + 1 && s.meta.returns_shown[1] || t == MASTER_ID };
    if !exists {
        return -1.0;
    }
    match field {
        0 => s.track_color(t) as f32,
        1 => s.track_position(t) as f32,
        2 => {
            if t == MASTER_ID {
                5.0
            } else if t >= SEND_A {
                4.0
            } else if s.tracks[t].kind == TrackKind::Audio {
                2.0
            } else {
                3.0
            }
        }
        3 => {
            if t < MAX_TRACKS && s.tracks[t].kind != TrackKind::Audio {
                s.tracks[t].inst as u8 as f32
            } else {
                -1.0
            }
        }
        _ => -1.0,
    }
}

/// Full copy of a track placed after it; returns the new id, -1 no free track, -2 synth limit.
#[no_mangle]
pub unsafe extern "C" fn session_track_duplicate(ptr: *mut WasmHost, track: u32) -> i32 {
    let host = &mut *ptr;
    let main = if track == 0 { Some(host.engine.export_patch()) } else { None };
    host.engine.session.checkpoint(0, 0);
    host.engine.session.duplicate_track(track as usize, main.as_deref())
}

#[no_mangle]
pub unsafe extern "C" fn session_track_move(ptr: *mut WasmHost, track: u32, pos: u32) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.track_move(track as usize, pos as usize) as u32
}

/// Ordinary track ids in display order as floats in ext; returns the count.
#[no_mangle]
pub unsafe extern "C" fn session_track_order(ptr: *mut WasmHost) -> u32 {
    let host = &mut *ptr;
    let o: Vec<u32> = host.engine.session.display_order().into_iter().map(|x| x as u32).collect();
    ids_out(host, &o)
}

/// Shows the next hidden return; returns its id or -1.
#[no_mangle]
pub unsafe extern "C" fn session_return_add(ptr: *mut WasmHost) -> i32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.return_add()
}

/// Sets a MIDI clip field (see `session_midi_clip_get`).
#[no_mangle]
pub unsafe extern "C" fn session_midi_clip_prop_set(ptr: *mut WasmHost, clip: u32, field: u32, val: f64) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(40, clip.wrapping_mul(32).wrapping_add(field));
    s.mclip(clip as usize).map_or(0, |c| c.set_prop(field, val) as u32)
}

#[no_mangle]
pub unsafe extern "C" fn session_midi_clip_name_set(ptr: *mut WasmHost, clip: u32, len: usize) -> u32 {
    let host = &mut *ptr;
    let Some(name) = text_in(host, len) else { return 0 };
    host.engine.session.checkpoint(44, clip);
    match host.engine.session.mclip(clip as usize) {
        Some(c) => {
            c.name = bass_synth_dsp::session::clips::clip_name(&name);
            c.rev = c.rev.wrapping_add(1);
            1
        }
        None => 0,
    }
}

#[no_mangle]
pub unsafe extern "C" fn session_midi_clip_name(ptr: *mut WasmHost, clip: u32) -> usize {
    let host = &mut *ptr;
    let name = match (&host.engine.session.midi_clips).get(clip as usize) {
        Some(Some(c)) => c.name.clone(),
        _ => return 0,
    };
    write_text(host, &name)
}

/// New empty looped MIDI clip of `length` ticks placed at `start` on MIDI track `track`; returns
/// the placement id or -1.
#[no_mangle]
pub unsafe extern "C" fn session_midi_clip_create(ptr: *mut WasmHost, track: u32, start: f64, length: f64) -> i32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.create_midi_clip_on(track as usize, start, length)
}

/// field 0 track, 1 kind (0 MIDI, 1 audio), 2 clip id, 3 start, 4 length, 5 offset, 6 looped.
#[no_mangle]
pub unsafe extern "C" fn session_place_info(ptr: *mut WasmHost, id: u32, field: u32) -> f64 {
    let Some((t, p)) = (&(*ptr).engine.session).placement(id) else { return -1.0 };
    let (k, c) = match p.clip {
        ClipRef::Midi(c) => (0.0, c),
        ClipRef::Audio(c) => (1.0, c),
    };
    match field {
        0 => t as f64,
        1 => k,
        2 => c as f64,
        3 => p.start,
        4 => p.length,
        5 => p.offset,
        6 => p.looped as u8 as f64,
        _ => -1.0,
    }
}

/// Every note of a MIDI clip as 8-float records (id, start, length, pitch, velocity, mute,
/// chance, release velocity) in ext; returns the count or -1.
#[no_mangle]
pub unsafe extern "C" fn session_midi_notes(ptr: *mut WasmHost, clip: u32) -> i32 {
    use bass_synth_dsp::session::clips::NOTE_REC;
    use bass_synth_dsp::session::notes::note_rec;
    let host = &mut *ptr;
    let WasmHost { engine, ext_pcm, .. } = host;
    let Some(c) = engine.session.mclip(clip as usize) else { return -1 };
    let n = c.notes.len().min(USER_PCM_MAX / NOTE_REC);
    for (i, x) in c.notes.iter().take(n).enumerate() {
        ext_pcm[i * NOTE_REC..(i + 1) * NOTE_REC].copy_from_slice(&note_rec(x));
    }
    n as i32
}

/// Ids of notes overlapping [t0, t1) with pitch in [p_lo, p_hi] into ext; returns the count.
#[no_mangle]
pub unsafe extern "C" fn session_midi_notes_in(ptr: *mut WasmHost, clip: u32, t0: f64, t1: f64, p_lo: f64, p_hi: f64) -> u32 {
    let host = &mut *ptr;
    let Some(c) = host.engine.session.mclip(clip as usize) else { return 0 };
    let ids = c.notes_in(t0, t1, p_lo, p_hi);
    ids_out(host, &ids)
}

#[no_mangle]
pub unsafe extern "C" fn session_midi_note_at(ptr: *mut WasmHost, clip: u32, tick: f64, pitch: f64) -> i32 {
    let Some(c) = (*ptr).engine.session.mclip(clip as usize) else { return -1 };
    c.note_at(tick, pitch).map_or(-1, |id| id as i32)
}

/// Adds `count` 7-float records from ext; the new ids go back to ext. Returns the count added.
#[no_mangle]
pub unsafe extern "C" fn session_midi_note_add(ptr: *mut WasmHost, clip: u32, count: u32) -> u32 {
    use bass_synth_dsp::session::notes::note_from7;
    let host = &mut *ptr;
    let n = (count as usize * 7).min(USER_PCM_MAX) / 7 * 7;
    let notes: Vec<_> = host.ext_pcm[..n].chunks_exact(7).filter_map(note_from7).collect();
    host.engine.session.checkpoint(0, 0);
    let Some(c) = host.engine.session.mclip(clip as usize) else { return 0 };
    let ids = c.add_notes(&notes);
    ids_out(host, &ids)
}

/// Updates notes from `count` 8-float records (with ids) in ext; returns the count updated.
#[no_mangle]
pub unsafe extern "C" fn session_midi_note_update(ptr: *mut WasmHost, clip: u32, count: u32) -> u32 {
    use bass_synth_dsp::session::clips::NOTE_REC;
    let host = &mut *ptr;
    let n = (count as usize * NOTE_REC).min(USER_PCM_MAX) / NOTE_REC * NOTE_REC;
    let recs = host.ext_pcm[..n].to_vec();
    host.engine.session.checkpoint(0, 0);
    host.engine.session.mclip(clip as usize).map_or(0, |c| c.update_notes(&recs) as u32)
}

/// Removes the notes whose ids are in ext; returns the count removed.
#[no_mangle]
pub unsafe extern "C" fn session_midi_note_remove(ptr: *mut WasmHost, clip: u32, count: u32) -> u32 {
    let host = &mut *ptr;
    let ids = ext_ids(host, count);
    host.engine.session.checkpoint(0, 0);
    host.engine.session.mclip(clip as usize).map_or(0, |c| c.remove_notes(&ids) as u32)
}

/// One field of one note: 1 start, 2 length, 3 pitch, 4 velocity, 5 mute, 6 chance, 7 release velocity.
#[no_mangle]
pub unsafe extern "C" fn session_midi_note_set(ptr: *mut WasmHost, clip: u32, id: u32, field: u32, val: f64) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(41, (clip << 20) ^ (id << 3) ^ field);
    s.mclip(clip as usize).map_or(0, |c| c.set_note_field(id, field, val) as u32)
}

/// Note tool `op` over the notes whose ids are in ext (count 0 = all); the resulting selection's
/// ids go back to ext. Returns their count.
#[no_mangle]
pub unsafe extern "C" fn session_midi_tool(ptr: *mut WasmHost, clip: u32, op: u32, count: u32, a: f64, b: f64, c: f64) -> u32 {
    let host = &mut *ptr;
    let sel = ext_ids(host, count);
    host.engine.session.checkpoint(0, 0);
    let Some(cl) = host.engine.session.mclip(clip as usize) else { return 0 };
    let out = cl.tool(op, &sel, a, b, c);
    ids_out(host, &out)
}

/// Clip operation: 0 duplicate loop, 1 crop, 2 clear [a, b), 3 insert time at a of length b, 4 delete time [a, b).
#[no_mangle]
pub unsafe extern "C" fn session_midi_clip_op(ptr: *mut WasmHost, clip: u32, op: u32, a: f64, b: f64) -> i32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.mclip(clip as usize).map_or(0, |c| c.clip_op(op, a, b))
}

/// Copies notes (ids in ext, or with count 0 every note starting in [t0, t1)) to the note clipboard.
#[no_mangle]
pub unsafe extern "C" fn session_midi_copy(ptr: *mut WasmHost, clip: u32, count: u32, t0: f64, t1: f64) -> u32 {
    let host = &mut *ptr;
    let ids = ext_ids(host, count);
    host.engine.session.midi_copy(clip as usize, &ids, t0, t1) as u32
}

/// Pastes the note clipboard at clip tick `at`; the new ids go to ext. Returns their count.
#[no_mangle]
pub unsafe extern "C" fn session_midi_paste(ptr: *mut WasmHost, clip: u32, at: f64) -> u32 {
    let host = &mut *ptr;
    host.engine.session.checkpoint(0, 0);
    let ids = host.engine.session.midi_paste(clip as usize, at);
    ids_out(host, &ids)
}

/// Standard MIDI file (type 0, 960 PPQN) of a clip into the document buffer; returns its length.
#[no_mangle]
pub unsafe extern "C" fn session_midi_clip_export(ptr: *mut WasmHost, clip: u32) -> usize {
    let host = &mut *ptr;
    let bpm = host.engine.bpm as f64;
    let Some(Some(c)) = (&host.engine.session.midi_clips).get(clip as usize) else { return 0 };
    host.session_doc = bass_synth_dsp::session::smf::clip_to_smf(c, bpm);
    host.session_doc.len()
}

/// Head (8 floats) and up to `max` note rects (start, length, pitch) of a clip in ext; returns the rect count.
#[no_mangle]
pub unsafe extern "C" fn session_midi_clip_mini(ptr: *mut WasmHost, clip: u32, max: u32) -> i32 {
    let host = &mut *ptr;
    let Some(Some(c)) = (&host.engine.session.midi_clips).get(clip as usize) else { return -1 };
    c.mini(&mut host.ext_pcm[..USER_PCM_MAX], max as usize) as i32
}

#[no_mangle]
pub unsafe extern "C" fn session_place_playhead(ptr: *mut WasmHost, id: u32) -> f64 {
    (&(*ptr).engine.session).placement_playhead(id)
}

#[no_mangle]
pub unsafe extern "C" fn session_track_playing(ptr: *mut WasmHost, track: u32) -> i32 {
    (&(*ptr).engine.session).track_playing(track as usize)
}

/// Moves the left (0) or right (1) edge of a placement to `tick`.
#[no_mangle]
pub unsafe extern "C" fn session_place_edge(ptr: *mut WasmHost, id: u32, edge: u32, tick: f64) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(45, id.wrapping_mul(2).wrapping_add(edge));
    s.place_edge(id, edge, tick) as u32
}

/// Copies a placement to `start` on `track`; `deep` 1 gives the copy its own clip.
#[no_mangle]
pub unsafe extern "C" fn session_place_copy(ptr: *mut WasmHost, id: u32, track: u32, start: f64, deep: u32) -> i32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.place_copy(id, track as usize, start, deep != 0)
}

/// Duplicates the placements whose ids are in ext as independent copies right after the span
/// they cover; the new ids go back to ext. Returns their count.
#[no_mangle]
pub unsafe extern "C" fn session_place_dup_many(ptr: *mut WasmHost, count: u32) -> u32 {
    let host = &mut *ptr;
    let ids = ext_ids(host, count);
    host.engine.session.checkpoint(0, 0);
    let out = host.engine.session.duplicate_placements(&ids);
    ids_out(host, &out)
}

/// Time-range command over the tracks whose ids are in ext (`count` of them): op 0 delete,
/// 1 delete time, 2 cut, 3 cut time, 4 copy, 5 paste at a, 6 paste inserting time at a,
/// 7 duplicate time, 8 insert silence [a, b), 9 split at a and b, 10 crop clips to [a, b),
/// 11 consolidate [a, b) per track.
#[no_mangle]
pub unsafe extern "C" fn session_time_op(ptr: *mut WasmHost, op: u32, count: u32, a: f64, b: f64) -> i32 {
    let host = &mut *ptr;
    let tracks: Vec<usize> = ext_ids(host, count).into_iter().map(|t| t as usize).collect();
    if op != 4 {
        host.engine.session.checkpoint(0, 0);
    }
    host.engine.session.time_op(&tracks, op, a, b)
}

/// New session MIDI clip from factory clip `index` transposed by `transpose`; returns the clip id or -1.
#[no_mangle]
pub unsafe extern "C" fn session_factory_clip_new(ptr: *mut WasmHost, index: u32, transpose: i32) -> i32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.factory_clip_new(index as usize, transpose)
}

/// Factory clip placed on MIDI track `track` at `start` ticks (NaN = playhead); returns the placement id or -1.
#[no_mangle]
pub unsafe extern "C" fn session_factory_clip_place(ptr: *mut WasmHost, index: u32, transpose: i32, track: u32, start: f64) -> i32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.factory_clip_place(index as usize, transpose, track as usize, start)
}

#[no_mangle]
pub extern "C" fn session_factory_clip_is_drum(_ptr: *mut WasmHost, index: u32) -> u32 {
    Session::factory_clip_is_drum(index as usize) as u32
}

/// Points the synth editor exports at track `track`'s SYNTH (0 = main engine); 0 when the track
/// holds no SYNTH (target unchanged).
#[no_mangle]
pub unsafe extern "C" fn engine_edit_target(ptr: *mut WasmHost, track: u32) -> u32 {
    let t = track as usize;
    if t == 0 {
        (*ptr).edit_target = 0;
    } else {
        let ok = (&(*ptr).engine.session.tracks).get(t).is_some_and(|x| x.used && x.inst == InstKind::Synth && x.synth.is_some());
        if !ok {
            return 0;
        }
        (*ptr).edit_target = t;
    }
    let host = &mut *ptr;
    tgt(ptr).write_telemetry(&mut host.telemetry);
    1
}

#[no_mangle]
pub unsafe extern "C" fn engine_edit_target_get(ptr: *mut WasmHost) -> u32 {
    let _ = tgt(ptr);
    (*ptr).edit_target as u32
}

// ---- MIDI effect step data ----

/// Step lanes of a device kind (0 for devices without steps).
#[no_mangle]
pub unsafe extern "C" fn session_midifx_lane_count(_ptr: *mut WasmHost, kind: u32) -> u32 {
    bass_synth_dsp::session::midifx::lanes(kind.min(255) as u8).len() as u32
}

/// which 0 min, 1 max, 2 default, 3 integer (1/0); NaN for a bad kind or lane.
#[no_mangle]
pub unsafe extern "C" fn session_midifx_lane_info(_ptr: *mut WasmHost, kind: u32, lane: u32, which: u32) -> f32 {
    let Some(d) = bass_synth_dsp::session::midifx::lanes(kind.min(255) as u8).get(lane as usize) else { return f32::NAN };
    match which {
        0 => d.min,
        1 => d.max,
        2 => d.def,
        _ => d.int as u8 as f32,
    }
}

/// Default value of one step of a lane (some lanes have patterned defaults).
#[no_mangle]
pub unsafe extern "C" fn session_midifx_lane_default(_ptr: *mut WasmHost, kind: u32, lane: u32, step: u32) -> f32 {
    bass_synth_dsp::session::midifx::lane_default(kind.min(255) as u8, lane as usize, step as usize)
}

/// One step value, NaN when there is no such device, lane or step.
#[no_mangle]
pub unsafe extern "C" fn session_midifx_step_get(ptr: *mut WasmHost, track: u32, slot: u32, lane: u32, step: u32) -> f32 {
    (*ptr).engine.session.midifx_step_get(track as usize, slot as usize, lane as usize, step as usize).unwrap_or(f32::NAN)
}

/// Sets one step (clamped to the lane range); strokes on one lane merge into one undo step.
#[no_mangle]
pub unsafe extern "C" fn session_midifx_step_set(ptr: *mut WasmHost, track: u32, slot: u32, lane: u32, step: u32, v: f32) -> u32 {
    (*ptr).engine.session.midifx_step_set(track as usize, slot as usize, lane as usize, step as usize, v) as u32
}

/// Writes the 64 steps of a lane into the ext PCM buffer; returns the count (0 when none).
#[no_mangle]
pub unsafe extern "C" fn session_midifx_steps_read(ptr: *mut WasmHost, track: u32, slot: u32, lane: u32) -> u32 {
    let host = &mut *ptr;
    host.engine.session.midifx_steps_read(track as usize, slot as usize, lane as usize, &mut host.ext_pcm) as u32
}

/// Sets the first `count` steps of a lane from the ext PCM buffer as one undo step; returns the count written.
#[no_mangle]
pub unsafe extern "C" fn session_midifx_steps_write(ptr: *mut WasmHost, track: u32, slot: u32, lane: u32, count: u32) -> u32 {
    let host = &mut *ptr;
    let n = (count as usize).min(64).min(host.ext_pcm.len());
    host.engine.session.midifx_steps_write(track as usize, slot as usize, lane as usize, &host.ext_pcm[..n]) as u32
}

/// Step a lane played last (-1 while idle), for the playhead in the step editor.
#[no_mangle]
pub unsafe extern "C" fn session_midifx_step_pos(ptr: *mut WasmHost, track: u32, slot: u32, lane: u32) -> i32 {
    (*ptr).engine.session.midifx_step_pos(track as usize, slot as usize, lane as usize)
}

// ---- E3: arrangement automation ----

use bass_synth_dsp::session::automation::{Point as AutoPoint, Target as AutoTarget};

fn auto_target(track: u32, dev: u32, slot: u32, param: u32) -> AutoTarget {
    AutoTarget::new(track, dev.min(255) as u8, slot, param)
}

/// Devices of a track with automatable parameters: 4-float records (dev, slot, sub-kind, lanes).
#[no_mangle]
pub unsafe extern "C" fn session_auto_devices(ptr: *mut WasmHost, track: u32) -> u32 {
    let host = &mut *ptr;
    let d = host.engine.session.auto_devices(track);
    let mut n = 0;
    for (k, e) in d.iter().enumerate() {
        let Some(o) = host.ext_pcm.get_mut(k * 4..k * 4 + 4) else { break };
        o.copy_from_slice(&[e.0 as f32, e.1 as f32, e.2 as f32, e.3 as f32]);
        n += 1;
    }
    n
}

/// Parameters of a device: 8-float records (param, min, max, default, kind, lane id, overridden, current norm).
#[no_mangle]
pub unsafe extern "C" fn session_auto_params(ptr: *mut WasmHost, track: u32, dev: u32, slot: u32) -> u32 {
    let host = &mut *ptr;
    let ps = host.engine.session.auto_params(track, dev.min(255) as u8, slot);
    let mut n = 0;
    for (k, (s, lane, ov, cur)) in ps.iter().enumerate() {
        let Some(o) = host.ext_pcm.get_mut(k * 8..k * 8 + 8) else { break };
        o.copy_from_slice(&[s.param as f32, s.min, s.max, s.def, s.kind as f32, *lane as f32, *ov as u8 as f32, *cur]);
        n += 1;
    }
    n
}

/// Name of a parameter into the text buffer ("" when the engine has none).
#[no_mangle]
pub unsafe extern "C" fn session_auto_param_name(ptr: *mut WasmHost, track: u32, dev: u32, slot: u32, param: u32) -> usize {
    let host = &mut *ptr;
    let name = host.engine.session.auto_spec(auto_target(track, dev, slot, param)).map_or("", |s| s.name);
    write_text(host, name)
}

/// Lanes of a track (-1 = all): 10-float records (lane, track, dev, slot, param, points, overridden, kind, current norm, min).
#[no_mangle]
pub unsafe extern "C" fn session_auto_lanes(ptr: *mut WasmHost, track: i32) -> u32 {
    let host = &mut *ptr;
    let WasmHost { engine, ext_pcm, .. } = host;
    let mut n = 0usize;
    for l in engine.session.auto.lanes.iter().filter(|l| track < 0 || l.target.track == track as u32) {
        let Some(o) = ext_pcm.get_mut(n * 10..n * 10 + 10) else { break };
        let t = l.target;
        o.copy_from_slice(&[l.id as f32, t.track as f32, t.dev as f32, t.slot as f32, t.param as f32, l.points.len() as f32, l.overridden as u8 as f32, l.kind as f32, l.last, l.min]);
        n += 1;
    }
    n as u32
}

/// One field of a lane: 0 overridden, 1 points, 2 track, 3 dev, 4 slot, 5 param, 6 kind, 7 min, 8 max, 9 current norm, 10 being recorded.
#[no_mangle]
pub unsafe extern "C" fn session_auto_lane_state(ptr: *mut WasmHost, lane: u32, field: u32) -> f32 {
    let Some(l) = (&(*ptr).engine.session.auto).lane(lane) else { return f32::NAN };
    match field {
        0 => l.overridden as u8 as f32,
        1 => l.points.len() as f32,
        2 => l.target.track as f32,
        3 => l.target.dev as f32,
        4 => l.target.slot as f32,
        5 => l.target.param as f32,
        6 => l.kind as f32,
        7 => l.min,
        8 => l.max,
        9 => l.last,
        10 => (l.touch > 0) as u8 as f32,
        _ => f32::NAN,
    }
}

/// Envelope value (normalised) of a lane at `beat`; NaN when it has no points.
#[no_mangle]
pub unsafe extern "C" fn session_auto_value(ptr: *mut WasmHost, lane: u32, beat: f64) -> f32 {
    (&(*ptr).engine.session.auto).lane(lane).and_then(|l| l.value_at(beat)).unwrap_or(f32::NAN)
}

/// Lane of a target (create 1 = make it); returns the lane id or -1.
#[no_mangle]
pub unsafe extern "C" fn session_auto_lane(ptr: *mut WasmHost, track: u32, dev: u32, slot: u32, param: u32, create: u32) -> i32 {
    let s = &mut (*ptr).engine.session;
    let t = auto_target(track, dev, slot, param);
    if let Some(id) = s.auto_lane(t, false) {
        return id as i32;
    }
    if create == 0 {
        return -1;
    }
    s.checkpoint(0, 0);
    s.auto_lane(t, true).map_or(-1, |id| id as i32)
}

/// Range and value kind of a lane (SYNTH and AUDIO FX targets).
#[no_mangle]
pub unsafe extern "C" fn session_auto_lane_range(ptr: *mut WasmHost, lane: u32, min: f32, max: f32, kind: u32) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(43, lane);
    s.auto_lane_range(lane, min, max, kind.min(255) as u8) as u32
}

/// CLEAR ENVELOPE: removes a lane.
#[no_mangle]
pub unsafe extern "C" fn session_auto_lane_remove(ptr: *mut WasmHost, lane: u32) -> u32 {
    let s = &mut (*ptr).engine.session;
    if s.auto.lane(lane).is_none() {
        return 0;
    }
    s.checkpoint(0, 0);
    s.auto_lane_remove(lane) as u32
}

/// Breakpoints of a lane: 3-float records (beat, value, curve) in ext.
#[no_mangle]
pub unsafe extern "C" fn session_auto_points(ptr: *mut WasmHost, lane: u32) -> u32 {
    let host = &mut *ptr;
    let WasmHost { engine, ext_pcm, .. } = host;
    let Some(l) = engine.session.auto.lane(lane) else { return 0 };
    let mut n = 0usize;
    for p in &l.points {
        let Some(o) = ext_pcm.get_mut(n * 3..n * 3 + 3) else { break };
        o.copy_from_slice(&[p.beat as f32, p.value, p.curve]);
        n += 1;
    }
    n as u32
}

/// Replaces a lane's breakpoints from `count` 3-float records in ext; drags merge into one undo step.
#[no_mangle]
pub unsafe extern "C" fn session_auto_points_set(ptr: *mut WasmHost, lane: u32, count: u32) -> u32 {
    let host = &mut *ptr;
    let n = (count as usize * 3).min(USER_PCM_MAX) / 3 * 3;
    let pts: Vec<AutoPoint> = host.ext_pcm[..n].chunks_exact(3).map(|r| AutoPoint { beat: r[0] as f64, value: r[1], curve: r[2] }).collect();
    host.engine.session.checkpoint(41, lane);
    host.engine.session.auto_points_set(lane, &pts).map_or(0, |k| k as u32)
}

#[no_mangle]
pub unsafe extern "C" fn session_auto_point_add(ptr: *mut WasmHost, lane: u32, beat: f64, value: f32, curve: f32) -> i32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.auto_point_add(lane, beat, value, curve).map_or(-1, |i| i as i32)
}

/// Moves a breakpoint (drags merge into one undo step); returns its index or -1.
#[no_mangle]
pub unsafe extern "C" fn session_auto_point_move(ptr: *mut WasmHost, lane: u32, index: u32, beat: f64, value: f32) -> i32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(40, lane);
    s.auto_point_move(lane, index as usize, beat, value).map_or(-1, |i| i as i32)
}

#[no_mangle]
pub unsafe extern "C" fn session_auto_point_curve(ptr: *mut WasmHost, lane: u32, index: u32, curve: f32) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(44, lane);
    s.auto_point_curve(lane, index as usize, curve) as u32
}

#[no_mangle]
pub unsafe extern "C" fn session_auto_point_remove(ptr: *mut WasmHost, lane: u32, index: u32) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.auto_point_remove(lane, index as usize) as u32
}

/// Range operation on a lane (target >= 0) or every lane of track -(target+1); see the contract.
#[no_mangle]
pub unsafe extern "C" fn session_auto_edit(ptr: *mut WasmHost, target: i32, op: u32, b0: f64, b1: f64, a: f64, b: f64) -> i32 {
    let s = &mut (*ptr).engine.session;
    if op != 1 {
        s.checkpoint(0, 0);
    }
    s.auto_edit(target as i64, op, b0, b1, a, b)
}

/// SHAPES over [b0, b1): shape 0 ramp up, 1 ramp down, 2 triangle, 3 sine, 4 square, 5 saw down.
#[no_mangle]
pub unsafe extern "C" fn session_auto_shape(ptr: *mut WasmHost, target: i32, b0: f64, b1: f64, shape: u32, cycles: u32, lo: f32, hi: f32) -> i32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.auto_shape(target as i64, b0, b1, shape, cycles, lo, hi)
}

/// field 0 automation arm, 1 locked to clips.
#[no_mangle]
pub unsafe extern "C" fn session_auto_set(ptr: *mut WasmHost, field: u32, val: f32) -> u32 {
    let s = &mut (*ptr).engine.session;
    match field {
        0 => s.auto.arm = val >= 0.5,
        1 => {
            s.checkpoint(42, 1);
            s.auto.lock = val >= 0.5;
        }
        _ => return 0,
    }
    1
}

/// field 0 arm, 1 lock, 2 anything overridden, 3 lane count, 4 revision.
#[no_mangle]
pub unsafe extern "C" fn session_auto_get(ptr: *mut WasmHost, field: u32) -> f32 {
    let a = &(*ptr).engine.session.auto;
    match field {
        0 => a.arm as u8 as f32,
        1 => a.lock as u8 as f32,
        2 => a.any_overridden() as u8 as f32,
        3 => a.lanes.len() as f32,
        4 => a.rev as f32,
        _ => 0.0,
    }
}

/// BACK TO ARRANGEMENT for a lane (-1 = all); returns lanes re-enabled.
#[no_mangle]
pub unsafe extern "C" fn session_auto_reenable(ptr: *mut WasmHost, lane: i32) -> u32 {
    (*ptr).engine.session.auto_reenable(if lane < 0 { None } else { Some(lane as u32) }) as u32
}

/// The user moved a control: records it (automation arm + recording) or overrides its lane.
#[no_mangle]
pub unsafe extern "C" fn session_auto_touch(ptr: *mut WasmHost, track: u32, dev: u32, slot: u32, param: u32, value: f32) -> u32 {
    (*ptr).engine.session.auto_touch(auto_target(track, dev, slot, param), Some(value).filter(|v| v.is_finite()));
    1
}

/// Finger up on a control.
#[no_mangle]
pub unsafe extern "C" fn session_auto_release(ptr: *mut WasmHost, track: u32, dev: u32, slot: u32, param: u32) -> u32 {
    (*ptr).engine.session.auto_release(auto_target(track, dev, slot, param));
    1
}

// ---- E3: MIDI recording ----

/// Placement of the take recording on `track`, or -1.
#[no_mangle]
pub unsafe extern "C" fn session_record_take(ptr: *mut WasmHost, track: u32) -> i32 {
    (*ptr).engine.session.record_take(track as usize).map_or(-1, |p| p as i32)
}

/// Re-quantises a recorded clip from its played timing (quant 0 = played timing).
#[no_mangle]
pub unsafe extern "C" fn session_record_requantise(ptr: *mut WasmHost, clip: u32, quant: u32) -> u32 {
    (*ptr).engine.session.record_requantise(clip, quant.min(255) as u8) as u32
}

/// CAPTURE the last phrase played into `track` (-1 = input target) at tick `at` (NaN = playhead).
#[no_mangle]
pub unsafe extern "C" fn session_capture(ptr: *mut WasmHost, track: i32, at: f64) -> i32 {
    (*ptr).engine.session.capture(if track < 0 { None } else { Some(track as usize) }, at)
}

/// Note-off with release velocity for the input targets.
#[no_mangle]
pub unsafe extern "C" fn session_input_note_rel(ptr: *mut WasmHost, note: u32, rel: f32) -> u32 {
    (*ptr).engine.session.input_note_rel((note & 0x7F) as u8, rel) as u32
}

/// Live controller for the input targets: lane 0 pitch bend -1..1, 1 mod wheel, 2 aftertouch.
#[no_mangle]
pub unsafe extern "C" fn session_input_ctl(ptr: *mut WasmHost, lane: u32, value: f32) -> u32 {
    (*ptr).engine.session.input_ctl(lane.min(255) as u8, value) as u32
}

/// Raw MIDI message from an external device (`time_ms` only orders events; stamped on the next sample).
#[no_mangle]
pub unsafe extern "C" fn session_midi_in(ptr: *mut WasmHost, status: u32, d1: u32, d2: u32, time_ms: f64) -> u32 {
    let _ = time_ms;
    (*ptr).engine.session.midi_in(status as u8, d1 as u8, d2 as u8) as u32
}

// ---- Render jobs: bounce and freeze stepped between audio blocks ----

/// Starts a render job: `kind` 0 bounce ([start, end) ticks plus `tail_s`; `track` -1 the master
/// mix, else that track after its inserts), 1 freeze of `track` 1..7 (`start`, `end` ignored).
/// Renders on a private copy of the session; returns the job id (> 0) or -1.
#[no_mangle]
pub unsafe extern "C" fn session_job_start(ptr: *mut WasmHost, kind: u32, track: i32, start: f64, end: f64, tail_s: f64) -> i32 {
    (*ptr).engine.job_start(kind, track, start, end, tail_s)
}

/// Renders up to `max_frames` more frames (whole 128-frame blocks); returns progress 0..1 or -1.
#[no_mangle]
pub unsafe extern "C" fn session_job_step(ptr: *mut WasmHost, id: u32, max_frames: u32) -> f64 {
    (*ptr).engine.job_step(id, max_frames as usize)
}

#[no_mangle]
pub unsafe extern "C" fn session_job_progress(ptr: *mut WasmHost, id: u32) -> f64 {
    (*ptr).engine.job_progress(id)
}

/// -1 no such job, 0 rendering, 1 rendered (ready to take).
#[no_mangle]
pub unsafe extern "C" fn session_job_state(ptr: *mut WasmHost, id: u32) -> i32 {
    (*ptr).engine.job_state(id)
}

/// Drops a job and its render; the session is untouched.
#[no_mangle]
pub unsafe extern "C" fn session_job_cancel(ptr: *mut WasmHost, id: u32) -> u32 {
    (*ptr).engine.job_cancel(id) as u32
}

/// Commits a rendered job: a bounce becomes a new stereo pool sample, a freeze also freezes its
/// track (one undo step). Returns the sample id, or -1 (an unfinished job is kept).
#[no_mangle]
pub unsafe extern "C" fn session_job_take(ptr: *mut WasmHost, id: u32) -> i32 {
    let e = &mut (*ptr).engine;
    if e.job_state(id) == 1 && e.job_kind(id) == bass_synth_dsp::session::jobs::JOB_FREEZE as i32 {
        e.session.checkpoint(0, 0);
    }
    e.job_take(id)
}

// ---------------------------------------------------------------------------------------------
// MIDI tools, groove pool, keys and scales, velocity deviation, audio to MIDI
// ---------------------------------------------------------------------------------------------

fn e4_notes_out(host: &mut WasmHost, notes: &[bass_synth_dsp::session::clips::Note]) -> i32 {
    use bass_synth_dsp::session::clips::NOTE_REC;
    use bass_synth_dsp::session::notes::note_rec;
    let n = notes.len().min(USER_PCM_MAX / NOTE_REC);
    for (i, x) in notes.iter().take(n).enumerate() {
        host.ext_pcm[i * NOTE_REC..(i + 1) * NOTE_REC].copy_from_slice(&note_rec(x));
    }
    n as i32
}

#[no_mangle]
pub extern "C" fn session_mtool_count(_ptr: *mut WasmHost) -> u32 {
    bass_synth_dsp::session::miditools::NUM_TOOLS as u32
}

#[no_mangle]
pub extern "C" fn session_mtool_param_count(_ptr: *mut WasmHost, tool: u32) -> u32 {
    bass_synth_dsp::session::miditools::params(tool as usize).len() as u32
}

/// which 0 min, 1 max, 2 default, 3 integer (1/0); NaN for bad ids.
#[no_mangle]
pub extern "C" fn session_mtool_info(_ptr: *mut WasmHost, tool: u32, param: u32, which: u32) -> f32 {
    let Some(p) = bass_synth_dsp::session::miditools::params(tool as usize).get(param as usize) else { return f32::NAN };
    match which {
        0 => p.min,
        1 => p.max,
        2 => p.def,
        _ => p.int as u8 as f32,
    }
}

/// Tool name (param < 0) or parameter name into the text buffer.
#[no_mangle]
pub unsafe extern "C" fn session_mtool_name(ptr: *mut WasmHost, tool: u32, param: i32) -> usize {
    use bass_synth_dsp::session::miditools::{params, TOOL_NAMES};
    let name = if param < 0 {
        TOOL_NAMES.get(tool as usize).copied()
    } else {
        params(tool as usize).get(param as usize).map(|p| p.name)
    };
    match name {
        Some(n) => write_text(&mut *ptr, n),
        None => 0,
    }
}

#[no_mangle]
pub unsafe extern "C" fn session_mtool_set(ptr: *mut WasmHost, tool: u32, param: u32, v: f32) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(96, tool.wrapping_mul(32).wrapping_add(param));
    s.e4.tools.set(tool as usize, param as usize, v) as u32
}

#[no_mangle]
pub unsafe extern "C" fn session_mtool_get(ptr: *mut WasmHost, tool: u32, param: u32) -> f32 {
    (*ptr).engine.session.e4.tools.get(tool as usize, param as usize).unwrap_or(f32::NAN)
}

/// Custom curve (values 0..1 in ext) of SHAPE, TIME WARP or VELOCITY SHAPER.
#[no_mangle]
pub unsafe extern "C" fn session_mtool_curve(ptr: *mut WasmHost, tool: u32, count: u32) -> u32 {
    let host = &mut *ptr;
    let n = (count as usize).min(bass_synth_dsp::session::miditools::MAX_CURVE);
    let v: Vec<f32> = host.ext_pcm[..n].to_vec();
    host.engine.session.checkpoint(97, tool);
    host.engine.session.e4.tools.set_curve(tool as usize, &v) as u32
}

#[no_mangle]
pub unsafe extern "C" fn session_mtool_curve_get(ptr: *mut WasmHost, tool: u32) -> u32 {
    let host = &mut *ptr;
    let Some(c) = host.engine.session.e4.tools.curves.get(tool as usize) else { return 0 };
    let c = c.clone();
    host.ext_pcm[..c.len()].copy_from_slice(&c);
    c.len() as u32
}

/// STACKS custom progression: `count` pairs (degree 1..7, 0 rest; chord type -1 diatonic / 0..16) in ext.
#[no_mangle]
pub unsafe extern "C" fn session_mtool_steps(ptr: *mut WasmHost, count: u32) -> u32 {
    let host = &mut *ptr;
    let n = (count as usize).min(bass_synth_dsp::session::miditools::MAX_STEPS) * 2;
    let v: Vec<f32> = host.ext_pcm[..n].to_vec();
    host.engine.session.checkpoint(98, 0);
    host.engine.session.e4.tools.set_steps(&v) as u32
}

/// Computes a tool run (ids in ext when count > 0, else the time range [t0, t1), else the whole
/// clip) without changing the clip; writes the whole resulting note list as 8-float records.
#[no_mangle]
pub unsafe extern "C" fn session_mtool_preview(ptr: *mut WasmHost, clip: u32, tool: u32, count: u32, t0: f64, t1: f64, seed: u32) -> i32 {
    let host = &mut *ptr;
    let sel = ext_ids(host, count);
    let n = host.engine.session.mtool_preview(clip as usize, tool as usize, &sel, t0, t1, seed);
    if n < 0 {
        return -1;
    }
    let notes = match &host.engine.session.e4.tools.preview {
        Some(p) => p.notes.clone(),
        None => return -1,
    };
    e4_notes_out(host, &notes)
}

/// 0 notes, 1 clip, 2 tool, 3 seed, 4 added, 5 removed, 6 changed, 7 valid, 8 span start, 9 span end.
#[no_mangle]
pub unsafe extern "C" fn session_mtool_state(ptr: *mut WasmHost, field: u32) -> f64 {
    (*ptr).engine.session.mtool_state(field)
}

/// Writes the last preview into its clip (one undo step); ext = ids of new and changed notes.
#[no_mangle]
pub unsafe extern "C" fn session_mtool_apply(ptr: *mut WasmHost) -> i32 {
    let host = &mut *ptr;
    match host.engine.session.mtool_apply() {
        Some(ids) => ids_out(host, &ids) as i32,
        None => -1,
    }
}

#[no_mangle]
pub unsafe extern "C" fn session_mtool_cancel(ptr: *mut WasmHost) -> u32 {
    (*ptr).engine.session.e4.tools.preview = None;
    1
}

/// Preview and apply in one call; ext = the new selection.
#[no_mangle]
pub unsafe extern "C" fn session_mtool_run(ptr: *mut WasmHost, clip: u32, tool: u32, count: u32, t0: f64, t1: f64, seed: u32) -> i32 {
    let host = &mut *ptr;
    let sel = ext_ids(host, count);
    match host.engine.session.mtool_run(clip as usize, tool as usize, &sel, t0, t1, seed) {
        Some(ids) => ids_out(host, &ids) as i32,
        None => -1,
    }
}

/// Velocity deviation per note into ext, in the order of `session_midi_notes`.
#[no_mangle]
pub unsafe extern "C" fn session_midi_devs(ptr: *mut WasmHost, clip: u32) -> i32 {
    let host = &mut *ptr;
    let WasmHost { engine, ext_pcm, .. } = host;
    let Some(c) = engine.session.mclip(clip as usize) else { return -1 };
    let n = c.notes.len().min(USER_PCM_MAX);
    for (o, x) in ext_pcm[..n].iter_mut().zip(&c.notes) {
        *o = x.dev;
    }
    n as i32
}

/// Sets the velocity deviation (-1..1) of the ids in ext (count 0 = all notes).
#[no_mangle]
pub unsafe extern "C" fn session_midi_dev_set(ptr: *mut WasmHost, clip: u32, count: u32, v: f32) -> u32 {
    let host = &mut *ptr;
    let sel = ext_ids(host, count);
    host.engine.session.checkpoint(91, clip);
    host.engine.session.midi_dev_set(clip as usize, &sel, v) as u32
}

/// Song key: 0 on, 1 root 0..11, 2 scale type.
#[no_mangle]
pub unsafe extern "C" fn session_scale_set(ptr: *mut WasmHost, field: u32, v: f32) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(92, field);
    s.scale_set(field, v) as u32
}

/// 0 on, 1 root, 2 type, 3 mask.
#[no_mangle]
pub unsafe extern "C" fn session_scale_get(ptr: *mut WasmHost, field: u32) -> f32 {
    (*ptr).engine.session.scale_get(field)
}

#[no_mangle]
pub unsafe extern "C" fn session_scale_name(ptr: *mut WasmHost, scale: u32) -> usize {
    match bass_synth_dsp::session::groove::SCALE_NAMES.get(scale as usize) {
        Some(n) => write_text(&mut *ptr, n),
        None => 0,
    }
}

/// Own key of a MIDI clip; root -1 = follow the song.
#[no_mangle]
pub unsafe extern "C" fn session_clip_scale_set(ptr: *mut WasmHost, clip: u32, root: i32, scale: i32) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(93, clip);
    s.clip_scale_set(clip as usize, root, scale) as u32
}

/// 0 effective root, 1 effective type, 2 effective mask, 3 follows the song, 4 scale on; -1 no clip.
#[no_mangle]
pub unsafe extern "C" fn session_clip_scale_get(ptr: *mut WasmHost, clip: u32, field: u32) -> f32 {
    (*ptr).engine.session.clip_scale_get(clip as usize, field)
}

#[no_mangle]
pub extern "C" fn session_groove_factory_count(_ptr: *mut WasmHost) -> u32 {
    bass_synth_dsp::session::groove::factory().len() as u32
}

#[no_mangle]
pub unsafe extern "C" fn session_groove_factory_name(ptr: *mut WasmHost, i: u32) -> usize {
    match bass_synth_dsp::session::groove::factory().get(i as usize) {
        Some(g) => {
            let n = g.name.clone();
            write_text(&mut *ptr, &n)
        }
        None => 0,
    }
}

#[no_mangle]
pub unsafe extern "C" fn session_groove_add_factory(ptr: *mut WasmHost, i: u32) -> i32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.groove_add_factory(i as usize)
}

#[no_mangle]
pub unsafe extern "C" fn session_groove_count(ptr: *mut WasmHost) -> u32 {
    (*ptr).engine.session.e4.grooves.len() as u32
}

#[no_mangle]
pub unsafe extern "C" fn session_groove_name(ptr: *mut WasmHost, g: u32) -> usize {
    let host = &mut *ptr;
    let Some(n) = host.engine.session.e4.grooves.get(g as usize).map(|x| x.name.clone()) else { return 0 };
    write_text(host, &n)
}

#[no_mangle]
pub unsafe extern "C" fn session_groove_name_set(ptr: *mut WasmHost, g: u32, len: usize) -> u32 {
    let host = &mut *ptr;
    let Some(name) = text_in(host, len) else { return 0 };
    if (g as usize) >= host.engine.session.e4.grooves.len() {
        return 0;
    }
    host.engine.session.checkpoint(0, 0);
    host.engine.session.e4.grooves[g as usize].name = bass_synth_dsp::session::clips::clip_name(&name);
    1
}

/// 0 base, 1 quantize, 2 timing, 3 random, 4 velocity (5 slots, 6 clips using it, 7 length: read only).
#[no_mangle]
pub unsafe extern "C" fn session_groove_set(ptr: *mut WasmHost, g: u32, field: u32, v: f32) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(90, g.wrapping_mul(16).wrapping_add(field));
    s.groove_set(g as usize, field, v) as u32
}

#[no_mangle]
pub unsafe extern "C" fn session_groove_get(ptr: *mut WasmHost, g: u32, field: u32) -> f32 {
    (*ptr).engine.session.groove_get(g as usize, field)
}

/// Timing offset (ticks) and velocity accent per slot into ext; returns the slot count.
#[no_mangle]
pub unsafe extern "C" fn session_groove_points(ptr: *mut WasmHost, g: u32) -> u32 {
    let host = &mut *ptr;
    let WasmHost { engine, ext_pcm, .. } = host;
    let Some(gr) = engine.session.e4.grooves.get(g as usize) else { return 0 };
    let n = gr.slots().min(USER_PCM_MAX / 2);
    for i in 0..n {
        ext_pcm[i * 2] = gr.offs[i];
        ext_pcm[i * 2 + 1] = gr.accents[i];
    }
    n as u32
}

#[no_mangle]
pub unsafe extern "C" fn session_groove_remove(ptr: *mut WasmHost, g: u32) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.groove_remove(g as usize) as u32
}

#[no_mangle]
pub unsafe extern "C" fn session_groove_extract(ptr: *mut WasmHost, clip: u32, base: u32) -> i32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.groove_extract_midi(clip as usize, base.min(5) as u8)
}

#[no_mangle]
pub unsafe extern "C" fn session_groove_extract_audio(ptr: *mut WasmHost, clip: u32, base: u32) -> i32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.groove_extract_audio(clip as usize, base.min(5) as u8)
}

#[no_mangle]
pub unsafe extern "C" fn session_clip_groove_set(ptr: *mut WasmHost, clip: u32, g: i32) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(94, clip);
    s.clip_groove_set(clip as usize, g) as u32
}

#[no_mangle]
pub unsafe extern "C" fn session_clip_groove_get(ptr: *mut WasmHost, clip: u32) -> i32 {
    (*ptr).engine.session.clip_groove_get(clip as usize)
}

/// Writes the clip's groove into its notes and clears it; returns the notes changed.
#[no_mangle]
pub unsafe extern "C" fn session_groove_commit(ptr: *mut WasmHost, clip: u32) -> i32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.groove_commit(clip as usize)
}

/// Global groove amount 0..1.3.
#[no_mangle]
pub unsafe extern "C" fn session_groove_amount_set(ptr: *mut WasmHost, v: f32) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(95, 0);
    s.groove_amount_set(v);
    1
}

#[no_mangle]
pub unsafe extern "C" fn session_groove_amount(ptr: *mut WasmHost) -> f32 {
    (*ptr).engine.session.e4.amount
}

/// Starts audio to MIDI on pool sample `sample`, frames [f0, f1) (f1 <= f0: whole), mode 0 drums,
/// 1 melody, 2 harmony; bpm 0 = session tempo.
#[no_mangle]
pub unsafe extern "C" fn session_a2m_start(ptr: *mut WasmHost, sample: i32, mode: u32, f0: f64, f1: f64, bpm: f64) -> u32 {
    (*ptr).engine.session.a2m_start(sample, mode.min(255) as u8, f0, f1, bpm) as u32
}

#[no_mangle]
pub unsafe extern "C" fn session_a2m_start_clip(ptr: *mut WasmHost, clip: u32, mode: u32) -> u32 {
    (*ptr).engine.session.a2m_start_clip(clip as usize, mode.min(255) as u8) as u32
}

/// Analyses up to `budget` frames; progress 0..1, -1 without a job.
#[no_mangle]
pub unsafe extern "C" fn session_a2m_step(ptr: *mut WasmHost, budget: u32) -> f32 {
    (*ptr).engine.session.a2m_step(budget.max(1) as usize)
}

/// 0 state, 1 progress, 2 notes, 3 length ticks, 4 mode.
#[no_mangle]
pub unsafe extern "C" fn session_a2m_state(ptr: *mut WasmHost, field: u32) -> f64 {
    (*ptr).engine.session.a2m_state(field)
}

#[no_mangle]
pub unsafe extern "C" fn session_a2m_notes(ptr: *mut WasmHost) -> i32 {
    let host = &mut *ptr;
    let notes = host.engine.session.e4.a2m.result.clone();
    e4_notes_out(host, &notes)
}

/// Places the result as a new clip (track -1 = new MIDI track) at `start` ticks (NaN = default);
/// ext[0] = the track used. One undo step.
#[no_mangle]
pub unsafe extern "C" fn session_a2m_place(ptr: *mut WasmHost, track: i32, start: f64) -> i32 {
    let host = &mut *ptr;
    let (pid, t) = host.engine.session.a2m_place(track, start);
    host.ext_pcm[0] = t as f32;
    pid
}

#[no_mangle]
pub unsafe extern "C" fn session_a2m_cancel(ptr: *mut WasmHost) -> u32 {
    (*ptr).engine.session.e4.a2m.cancel();
    1
}

// ---- SoundCraft ports ----

struct ScPeaks {
    id: i32,
    frames: usize,
    ch: [bass_synth_dsp::session::peaks::Peaks; 2],
}

unsafe fn sc_peaks_get(host: &mut WasmHost, id: i32, rebuild: bool) -> Option<usize> {
    use bass_synth_dsp::session::peaks::Peaks;
    let s = host.engine.session.pool.get(id)?;
    let frames = s.frames();
    let i = host.sc_peaks.iter().position(|p| p.id == id);
    if let Some(i) = i {
        if !rebuild && host.sc_peaks[i].frames == frames {
            return Some(i);
        }
    }
    let ch = [Peaks::build(&s.ch[0]), if s.stereo { Peaks::build(&s.ch[1]) } else { Peaks::default() }];
    let e = ScPeaks { id, frames, ch };
    Some(match i {
        Some(i) => {
            host.sc_peaks[i] = e;
            i
        }
        None => {
            if host.sc_peaks.len() >= 64 {
                host.sc_peaks.remove(0);
            }
            host.sc_peaks.push(e);
            host.sc_peaks.len() - 1
        }
    })
}

/// Builds (or rebuilds after the sample's data changed) the waveform overview of pool sample `id`; 1/0.
#[no_mangle]
pub unsafe extern "C" fn session_peaks_build(ptr: *mut WasmHost, id: i32) -> u32 {
    sc_peaks_get(&mut *ptr, id, true).is_some() as u32
}

/// Waveform columns of pool sample `id`, channel `ch` (2 = both channels merged): column c covers
/// frames [start + c * step, start + (c + 1) * step] (fractional). Writes min, max, rms per column
/// into ext PCM (0, 0, 0 outside the data); returns the columns written. Builds the overview on first use.
#[no_mangle]
pub unsafe extern "C" fn session_peaks_spans(ptr: *mut WasmHost, id: i32, ch: u32, start: f64, step: f64, cols: u32) -> u32 {
    let host = &mut *ptr;
    let Some(i) = sc_peaks_get(host, id, false) else { return 0 };
    let Some(s) = host.engine.session.pool.get(id) else { return 0 };
    let n = (cols as usize).min(USER_PCM_MAX / 3);
    let chans: &[usize] = match (ch, s.stereo) {
        (2, true) => &[0, 1],
        (1, true) => &[1],
        _ => &[0],
    };
    for c in 0..n {
        let (mut lo, mut hi, mut rms, mut any) = (f32::INFINITY, f32::NEG_INFINITY, 0.0f32, false);
        for &k in chans {
            let p = &host.sc_peaks[i].ch[k];
            if let Some((a, b)) = p.span(&s.ch[k], start, step, 0.0, c) {
                lo = lo.min(a);
                hi = hi.max(b);
                any = true;
                rms = rms.max(p.rms_span(&s.ch[k], start, step, 0.0, c).unwrap_or(0.0));
            }
        }
        let o = &mut host.ext_pcm[c * 3..c * 3 + 3];
        if any {
            o.copy_from_slice(&[lo, hi, rms]);
        } else {
            o.copy_from_slice(&[0.0, 0.0, 0.0]);
        }
    }
    n as u32
}

/// Exact (min, max) of pool sample `id` channel `ch` over frames [f0, f1): field 0 min, 1 max, 2 rms.
#[no_mangle]
pub unsafe extern "C" fn session_peaks_range(ptr: *mut WasmHost, id: i32, ch: u32, f0: f64, f1: f64, field: u32) -> f32 {
    let host = &mut *ptr;
    let Some(i) = sc_peaks_get(host, id, false) else { return 0.0 };
    let Some(s) = host.engine.session.pool.get(id) else { return 0.0 };
    let k = if ch == 1 && s.stereo { 1 } else { 0 };
    let (a, b) = (f0.max(0.0) as usize, f1.max(0.0) as usize);
    let p = &host.sc_peaks[i].ch[k];
    match field {
        0 => p.minmax(&s.ch[k], a, b).0,
        1 => p.minmax(&s.ch[k], a, b).1,
        _ => p.rms(&s.ch[k], a, b),
    }
}

/// New pool sample holding pool sample `id` converted to `rate` Hz (windowed sinc); returns its id or -1.
/// Runs the whole conversion in this call (off the audio path use only, e.g. before export).
#[no_mangle]
pub unsafe extern "C" fn session_sample_resample(ptr: *mut WasmHost, id: i32, rate: u32) -> i32 {
    use bass_synth_dsp::session::resample::resample;
    let pool = &mut (*ptr).engine.session.pool;
    let Some(s) = pool.get(id) else { return -1 };
    let from = s.rate.round().max(0.0) as u32;
    let chans: Vec<&[f32]> = if s.stereo { vec![&s.ch[0], &s.ch[1]] } else { vec![&s.ch[0]] };
    let out = resample(&chans, from, rate);
    let frames = out[0].len();
    let n = pool.alloc(frames, out.len(), rate as f32);
    if n < 0 {
        return -1;
    }
    for (c, d) in out.iter().enumerate() {
        pool.write(n as usize, c, 0, d);
    }
    n
}

// ---- SoundCraft ports: MIDI files, quantise options, chords, crossfade shape ----

/// Imports a Standard MIDI file (`len` bytes of the document buffer): `which` = file track, -1 merge, -2 one clip per track;
/// `dest` >= 0 places the clip on that MIDI track at tick `at`; flags 1 set the song tempo, 2 the metronome bar.
/// New clip ids go to ext; returns their count, or -1 when the bytes are no MIDI file.
#[no_mangle]
pub unsafe extern "C" fn session_smf_import(ptr: *mut WasmHost, len: usize, which: i32, dest: i32, at: f64, flags: u32) -> i32 {
    let host = &mut *ptr;
    let n = len.min(host.session_doc.len());
    let doc = core::mem::take(&mut host.session_doc);
    host.engine.session.checkpoint(0, 0);
    let r = host.engine.session.import_smf(&doc[..n], which, if dest >= 0 { Some(dest as usize) } else { None }, at, flags);
    host.session_doc = doc;
    let Some(r) = r else { return -1 };
    if flags & bass_synth_dsp::session::smf::IMPORT_TEMPO != 0 {
        if let Some(t) = r.tempo {
            host.engine.set_param(1, t as f32);
        }
    }
    ids_out(host, &r.clips) as i32
}

/// Every MIDI track as a type 1 Standard MIDI file into the document buffer; returns its length.
#[no_mangle]
pub unsafe extern "C" fn session_song_smf_export(ptr: *mut WasmHost) -> usize {
    let host = &mut *ptr;
    let bpm = host.engine.bpm as f64;
    host.session_doc = host.engine.session.song_to_smf(bpm);
    host.session_doc.len()
}

/// Quantise with every option on the notes with ids in ext (count 0 = all); flags 1 ends, 2 keep ends. Ids back to ext.
#[no_mangle]
pub unsafe extern "C" fn session_midi_quantise_ex(ptr: *mut WasmHost, clip: u32, count: u32, grid: f64, strength: f64, swing: f64, include: f64, exclude: f64, flags: u32, random: f64, seed: u32) -> u32 {
    use bass_synth_dsp::session::noteops::{QuantOpts, QF_ENDS, QF_KEEP_END};
    let host = &mut *ptr;
    let sel = ext_ids(host, count);
    host.engine.session.checkpoint(0, 0);
    let o = QuantOpts { grid, strength, swing, include, exclude, ends: flags & QF_ENDS != 0, keep_duration: flags & QF_KEEP_END == 0, random };
    let Some(c) = host.engine.session.mclip(clip as usize) else { return 0 };
    let out = c.quantise_ex(&sel, &o, seed as u64);
    ids_out(host, &out)
}

/// Chord name of `count` MIDI pitches in ext into the text buffer; returns its length (0 = no chord).
#[no_mangle]
pub unsafe extern "C" fn session_chord_name(ptr: *mut WasmHost, count: u32) -> usize {
    let host = &mut *ptr;
    let n = (count as usize).min(128);
    let p: Vec<u8> = host.ext_pcm[..n].iter().filter(|v| v.is_finite()).map(|v| v.clamp(0.0, 127.0) as u8).collect();
    let name = bass_synth_dsp::session::chords::chord_name_of_pitches(&p).unwrap_or_default();
    write_text(host, &name)
}

/// Chord of a MIDI clip's notes sounding in content ticks [t0, t1) into the text buffer; returns its length.
#[no_mangle]
pub unsafe extern "C" fn session_midi_chord_at(ptr: *mut WasmHost, clip: u32, t0: f64, t1: f64) -> usize {
    let host = &mut *ptr;
    let name = (&host.engine.session.midi_clips).get(clip as usize).and_then(|c| c.as_ref()).and_then(|c| c.chord_in(t0, t1)).unwrap_or_default();
    write_text(host, &name)
}

/// Crossfade shape between a track's audio placements: 0 linear, 1 equal power. Returns the shape, -1 unknown track.
#[no_mangle]
pub unsafe extern "C" fn session_track_xfade_shape(ptr: *mut WasmHost, track: u32, shape: i32) -> i32 {
    let Some(t) = (&mut (*ptr).engine.session.tracks).get_mut(track as usize) else { return -1 };
    if shape >= 0 {
        t.xfade_eq = shape == 1;
    }
    t.xfade_eq as i32
}

/// Chord start ticks of a HARMONY result into ext; returns the count.
#[no_mangle]
pub unsafe extern "C" fn session_a2m_chords(ptr: *mut WasmHost) -> u32 {
    let host = &mut *ptr;
    let WasmHost { engine, ext_pcm, .. } = host;
    let names = &engine.session.e4.a2m.names;
    let n = names.len().min(USER_PCM_MAX);
    for (o, (t, _)) in ext_pcm[..n].iter_mut().zip(names) {
        *o = *t as f32;
    }
    n as u32
}

/// Name of chord `i` of a HARMONY result into the text buffer ("Am", "G7", "C/E").
#[no_mangle]
pub unsafe extern "C" fn session_a2m_chord_name(ptr: *mut WasmHost, i: u32) -> usize {
    let host = &mut *ptr;
    let Some(n) = host.engine.session.e4.a2m.names.get(i as usize).map(|x| x.1.clone()) else { return 0 };
    write_text(host, &n)
}

// ---- SoundCraft ports: console ----

/// Channel field 0 trim dB (-144..24), 1 polarity invert, 2 solo safe, 3 VCA group (-1 none, 0..7),
/// 4 MIDI monitor (0 auto, 1 in, 2 off), 5 MIDI input channel (0 all, 1..16), 6 fader position 0..1.
#[no_mangle]
pub unsafe extern "C" fn session_chan_set(ptr: *mut WasmHost, id: u32, field: u32, val: f32) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(900, id * 16 + field);
    s.chan_set(id as usize, field, val) as u32
}

#[no_mangle]
pub unsafe extern "C" fn session_chan_get(ptr: *mut WasmHost, id: u32, field: u32) -> f32 {
    (*ptr).engine.session.chan_get(id as usize, field)
}

/// VCA group 0..7 field 0 gain (linear 0..4), 1 mute, 2 solo.
#[no_mangle]
pub unsafe extern "C" fn session_vca_set(ptr: *mut WasmHost, group: u32, field: u32, val: f32) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(901, group * 4 + field);
    s.vca_set(group as usize, field, val) as u32
}

/// Field 0..2 as `session_vca_set`; 3 member tracks as a bit mask.
#[no_mangle]
pub unsafe extern "C" fn session_vca_get(ptr: *mut WasmHost, group: u32, field: u32) -> f32 {
    let s = &(*ptr).engine.session;
    if field == 3 {
        return s.vca_members(group as usize) as f32;
    }
    s.vca_get(group as usize, field)
}

/// which 0 pan law (0 balance, 1 -3 dB, 2 -4.5 dB, 3 -6 dB), 1 solo mode (0 in place, 1 after fader, 2 pre fader).
/// A negative value only reads. Returns the setting.
#[no_mangle]
pub unsafe extern "C" fn session_console_mode(ptr: *mut WasmHost, which: u32, val: i32) -> i32 {
    let s = &mut (*ptr).engine.session;
    if val >= 0 {
        s.checkpoint(902, which);
        match which {
            0 => s.set_pan_law(val as u8),
            1 => s.set_solo_mode(val as u8),
            _ => return -1,
        }
    }
    match which {
        0 => s.console.pan_law as i32,
        1 => s.console.solo_mode as i32,
        _ => -1,
    }
}

/// Solos `track` alone (other solos and group solos cleared).
#[no_mangle]
pub unsafe extern "C" fn session_solo_exclusive(ptr: *mut WasmHost, track: u32) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.solo_exclusive(track as usize) as u32
}

/// Clears every solo (0) or mute (1); returns how many changed.
#[no_mangle]
pub unsafe extern "C" fn session_clear_switches(ptr: *mut WasmHost, mutes: u32) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.clear_switches(mutes != 0) as u32
}

/// Mixer snapshot `slot` 0..7: op 0 store, 1 recall (`what` bits: 1 levels, 2 pan, 4 mute/solo/safe,
/// 8 sends, 16 trim/polarity, 32 VCA assignment, 64 VCA groups), 2 clear.
#[no_mangle]
pub unsafe extern "C" fn session_snap(ptr: *mut WasmHost, op: u32, slot: u32, what: u32) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    let slot = slot as usize;
    (match op {
        0 => s.snap_store(slot),
        1 => s.snap_recall(slot, what),
        2 => s.snap_clear(slot),
        _ => false,
    }) as u32
}

/// Bit mask of the stored mixer snapshots.
#[no_mangle]
pub unsafe extern "C" fn session_snap_info(ptr: *mut WasmHost) -> u32 {
    (*ptr).engine.session.snap_used()
}

/// Click field 0 accent pitch (MIDI note), 1 beat pitch, 2 accent level 0..1, 3 beat level, 4 only while recording.
#[no_mangle]
pub unsafe extern "C" fn session_click_set(ptr: *mut WasmHost, field: u32, val: f32) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(903, field);
    s.click_set(field, val) as u32
}

#[no_mangle]
pub unsafe extern "C" fn session_click_get(ptr: *mut WasmHost, field: u32) -> f32 {
    (*ptr).engine.session.click_get(field)
}

/// Meter change at the bar line at or before `tick` (num 1..64, den 1/2/4/8/16/32/64).
#[no_mangle]
pub unsafe extern "C" fn session_meter_set(ptr: *mut WasmHost, tick: f64, num: u32, den: u32) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.meter_set(tick, num, den) as u32
}

#[no_mangle]
pub unsafe extern "C" fn session_meter_remove(ptr: *mut WasmHost, tick: f64) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.meter_remove(tick) as u32
}

/// Meter changes as (tick, numerator, denominator) triples in ext; returns the count.
#[no_mangle]
pub unsafe extern "C" fn session_meter_list(ptr: *mut WasmHost) -> u32 {
    let host = &mut *ptr;
    host.engine.session.meter_list(&mut host.ext_pcm[..USER_PCM_MAX]) as u32
}

/// Bar, beat and tick within the beat at `tick` into ext[0..3]; returns the bar.
#[no_mangle]
pub unsafe extern "C" fn session_bar_beat_get(ptr: *mut WasmHost, tick: f64) -> i32 {
    let host = &mut *ptr;
    let b = host.engine.session.bar_beat_at(tick);
    for (o, v) in host.ext_pcm.iter_mut().zip(b) {
        *o = v as f32;
    }
    b[0] as i32
}

/// Tick of the first beat of `bar` (1-based).
#[no_mangle]
pub unsafe extern "C" fn session_bar_start_get(ptr: *mut WasmHost, bar: i32) -> f64 {
    (*ptr).engine.session.bar_start_tick(bar as i64)
}

/// Fade shapes of an audio clip: 0 curve, 1 linear, 2 equal power, 3 S-curve, 4 exponential,
/// 5 logarithmic; -1 leaves that side unchanged.
#[no_mangle]
pub unsafe extern "C" fn session_clip_fade_shape(ptr: *mut WasmHost, clip: u32, fade_in: i32, fade_out: i32) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.clip_fade_shape(clip as usize, fade_in, fade_out) as u32
}

/// Fade shapes of an audio clip: in * 8 + out, or -1.
#[no_mangle]
pub unsafe extern "C" fn session_clip_fade_shape_get(ptr: *mut WasmHost, clip: u32) -> i32 {
    match (&(*ptr).engine.session.audio_clips).get(clip as usize) {
        Some(Some(c)) => c.fade_in_shape as i32 * 8 + c.fade_out_shape as i32,
        _ => -1,
    }
}

/// MIDI names into the text buffer: kind 0 note name (60 = C3), 1 GM drum name, 2 GM program name.
#[no_mangle]
pub unsafe extern "C" fn session_midi_name(ptr: *mut WasmHost, kind: u32, value: u32) -> usize {
    use bass_synth_dsp::session::midinames::{gm_drum_name, gm_program_name, note_name};
    let host = &mut *ptr;
    let v = value.min(255) as u8;
    let name = match kind {
        0 => note_name(v.min(127)),
        1 => gm_drum_name(v).unwrap_or("").to_string(),
        2 => gm_program_name(v).to_string(),
        _ => String::new(),
    };
    write_text(host, &name)
}

/// Fader taper: dir 0 position 0..1 to dB, 1 dB to position.
#[no_mangle]
pub extern "C" fn session_fader_taper(_ptr: *mut WasmHost, dir: u32, v: f32) -> f32 {
    use bass_synth_dsp::session::console::{fader_db_to_pos, fader_pos_to_db};
    if dir == 0 {
        fader_pos_to_db(v)
    } else {
        fader_db_to_pos(v)
    }
}
// ---- SoundCraft ports: loudness meters, dynamics gain reduction, dither ----

/// Turns the loudness meter of chain `id` on (1) or off (0): tracks 0.., send A / B, master
/// (`session_chain_master_id`). The master meter is on from the start.
#[no_mangle]
pub unsafe extern "C" fn session_loud_enable(ptr: *mut WasmHost, id: u32, on: u32) -> u32 {
    (*ptr).engine.session.loud_enable(id as usize, on != 0) as u32
}

/// Loudness reading of chain `id`: 0 momentary, 1 short-term, 2 integrated (LUFS), 3 range (LU),
/// 4 true peak (dBTP), 5 sample peak (dBFS), 6 max momentary, 7 max short-term.
/// -200 when nothing was measured; -1000 when the meter is off.
#[no_mangle]
pub unsafe extern "C" fn session_loud_read(ptr: *mut WasmHost, id: u32, what: u32) -> f32 {
    (*ptr).engine.session.loud(id as usize).map_or(-1000.0, |m| m.read(what))
}

/// Restarts the integrated loudness, range, maxima and peaks of chain `id`.
#[no_mangle]
pub unsafe extern "C" fn session_loud_reset(ptr: *mut WasmHost, id: u32) -> u32 {
    (*ptr).engine.session.loud_reset(id as usize) as u32
}

/// Chain ids of send A, send B and the master bus (`which` 0, 1, 2).
#[no_mangle]
pub extern "C" fn session_chain_bus_id(_ptr: *mut WasmHost, which: u32) -> u32 {
    use bass_synth_dsp::session::{MASTER_ID, SEND_A};
    match which {
        0 => SEND_A as u32,
        1 => SEND_A as u32 + 1,
        _ => MASTER_ID as u32,
    }
}

/// Master bus peak (linear) of channel `ch` since the last read; reading clears it.
#[no_mangle]
pub unsafe extern "C" fn session_master_peak(ptr: *mut WasmHost, ch: u32) -> f32 {
    (*ptr).engine.session.master_peak(ch as usize)
}

/// Gain reduction (dB, >= 0) of a dynamics module in the rack of chain `id` (-1 = the synth's own
/// rack): module 0 LIMITER, 1 GATE, 2 DE-ESSER, 3 COMPRESSOR.
#[no_mangle]
pub unsafe extern "C" fn session_dyn_gr(ptr: *mut WasmHost, id: i32, module: u32) -> f32 {
    let e = &(*ptr).engine;
    let rack = if id < 0 {
        Some(&e.fx)
    } else {
        e.session.chain(id as usize).and_then(|c| c.rack.as_deref())
    };
    let Some(r) = rack else { return 0.0 };
    match module {
        0..=2 => r.dyn_meters()[module as usize],
        _ => r.meters().0,
    }
}

/// Dithers `len` interleaved samples of the PCM buffer (`engine_ext_pcm_ptr`) in place to `bits`
/// (16 or 24; 8..=24 accepted): TPDF, with first-order noise shaping when `shape` is 1. Values land on
/// k / 2^(bits-1). Call `engine_dither_reset` before each file; chunks continue the error state.
#[no_mangle]
pub unsafe extern "C" fn engine_dither_pcm(ptr: *mut WasmHost, len: u32, channels: u32, bits: u32, shape: u32) -> u32 {
    let host = &mut *ptr;
    let n = (len as usize).min(host.ext_pcm.len());
    host.dither.process_interleaved(&mut host.ext_pcm[..n], channels.max(1) as usize, bits, shape != 0);
    n as u32
}

/// Starts a new dithered file (error state cleared, noise reseeded; seed 0 = default).
#[no_mangle]
pub unsafe extern "C" fn engine_dither_reset(ptr: *mut WasmHost, seed: u32) {
    (*ptr).dither = if seed == 0 { bass_synth_dsp::dither::Dither::default() } else { bass_synth_dsp::dither::Dither::new(seed) };
}

// ---- POLY SYNTH and SIMPLE SAMPLER (instrument kinds 4 and 5) ----

fn scinst_params(inst: u32) -> &'static [bass_synth_dsp::session::inst_poly::InstParam] {
    match inst {
        4 => &bass_synth_dsp::session::inst_poly::PARAMS,
        5 => &bass_synth_dsp::session::inst_simple::PARAMS,
        _ => &[],
    }
}

/// Parameter count of instrument kind `inst` (4 POLY SYNTH, 5 SIMPLE SAMPLER).
#[no_mangle]
pub unsafe extern "C" fn session_scinst_param_count(ptr: *mut WasmHost, inst: u32) -> u32 {
    let _ = ptr;
    scinst_params(inst).len() as u32
}

/// Name of parameter `id` into the text buffer; ext buffer [min, max, default, kind, log, choices].
#[no_mangle]
pub unsafe extern "C" fn session_scinst_param_info(ptr: *mut WasmHost, inst: u32, id: u32) -> usize {
    let host = &mut *ptr;
    let Some(p) = scinst_params(inst).get(id as usize) else { return 0 };
    host.ext_pcm[..6].copy_from_slice(&[p.min, p.max, p.def, p.kind as f32, p.log as u8 as f32, p.choices.len() as f32]);
    write_text(host, p.name)
}

/// Unit text of parameter `id` ("st", "ct", "%", "Hz", "ms", "dB", "note" or "").
#[no_mangle]
pub unsafe extern "C" fn session_scinst_param_unit(ptr: *mut WasmHost, inst: u32, id: u32) -> usize {
    let Some(p) = scinst_params(inst).get(id as usize) else { return 0 };
    write_text(&mut *ptr, p.unit)
}

/// Label of choice `index` of parameter `id`.
#[no_mangle]
pub unsafe extern "C" fn session_scinst_param_choice(ptr: *mut WasmHost, inst: u32, id: u32, index: u32) -> usize {
    let Some(c) = scinst_params(inst).get(id as usize).and_then(|p| p.choices.get(index as usize)) else { return 0 };
    write_text(&mut *ptr, c)
}

#[no_mangle]
pub unsafe extern "C" fn session_poly_get(ptr: *mut WasmHost, track: u32, id: u32) -> f32 {
    (&(*ptr).engine.session.tracks).get(track as usize).filter(|t| t.used).and_then(|t| t.poly()).map_or(f32::NAN, |s| s.get(id))
}

/// Sets a POLY SYNTH parameter (one undo step per drag).
#[no_mangle]
pub unsafe extern "C" fn session_poly_set(ptr: *mut WasmHost, track: u32, id: u32, val: f32) -> u32 {
    let s = &mut (*ptr).engine.session;
    if s.tracks.get(track as usize).and_then(|t| t.poly()).is_none() {
        return 0;
    }
    s.checkpoint(70, track * 256 + id);
    s.tracks[track as usize].poly_mut().map_or(0, |p| p.set(id, val) as u32)
}

#[no_mangle]
pub unsafe extern "C" fn session_simple_get(ptr: *mut WasmHost, track: u32, id: u32) -> f32 {
    (&(*ptr).engine.session.tracks).get(track as usize).filter(|t| t.used).and_then(|t| t.ssmp()).map_or(f32::NAN, |s| s.get(id))
}

/// Sets a SIMPLE SAMPLER parameter (one undo step per drag).
#[no_mangle]
pub unsafe extern "C" fn session_simple_set(ptr: *mut WasmHost, track: u32, id: u32, val: f32) -> u32 {
    let s = &mut (*ptr).engine.session;
    if s.tracks.get(track as usize).and_then(|t| t.ssmp()).is_none() {
        return 0;
    }
    s.checkpoint(71, track * 256 + id);
    s.tracks[track as usize].ssmp_mut().map_or(0, |p| p.set(id, val) as u32)
}

/// Loads pool sample `sample` into the SIMPLE SAMPLER (-1 empties it).
#[no_mangle]
pub unsafe extern "C" fn session_simple_sample(ptr: *mut WasmHost, track: u32, sample: i32) -> u32 {
    let s = &mut (*ptr).engine.session;
    if s.tracks.get(track as usize).and_then(|t| t.ssmp()).is_none() {
        return 0;
    }
    s.checkpoint(0, 0);
    let Session { tracks, pool, .. } = s;
    match tracks[track as usize].ssmp_mut() {
        Some(x) => {
            x.set_sample(sample, pool);
            1
        }
        None => 0,
    }
}

/// Pool sample id of the SIMPLE SAMPLER, or -1.
#[no_mangle]
pub unsafe extern "C" fn session_simple_sample_id(ptr: *mut WasmHost, track: u32) -> i32 {
    (&(*ptr).engine.session.tracks).get(track as usize).filter(|t| t.used).and_then(|t| t.ssmp()).map_or(-1, |s| s.sample)
}

/// Loads a whole sample from the ext buffer (channel-planar: `frames` of channel 0, then channel
/// 1 when `channels` is 2) into a new pool sample and the SIMPLE SAMPLER; returns the pool id or -1.
#[no_mangle]
pub unsafe extern "C" fn session_simple_load(ptr: *mut WasmHost, track: u32, frames: u32, channels: u32, rate: f32) -> i32 {
    let host = &mut *ptr;
    let ch = channels.clamp(1, 2) as usize;
    let n = frames as usize;
    if n == 0 || n * ch > USER_PCM_MAX || host.engine.session.tracks.get(track as usize).and_then(|t| t.ssmp()).is_none() {
        return -1;
    }
    let id = host.engine.session.pool.alloc(n, ch, rate);
    if id < 0 {
        return -1;
    }
    for c in 0..ch {
        host.engine.session.pool.write(id as usize, c, 0, &host.ext_pcm[c * n..c * n + n]);
    }
    if session_simple_sample(ptr, track, id) == 0 {
        return -1;
    }
    id
}

/// Playing positions 0..1 of the SIMPLE SAMPLER's voices in the ext buffer; returns the count.
#[no_mangle]
pub unsafe extern "C" fn session_simple_voices(ptr: *mut WasmHost, track: u32) -> u32 {
    let host = &mut *ptr;
    let Some(s) = host.engine.session.tracks.get(track as usize).filter(|t| t.used).and_then(|t| t.ssmp()) else { return 0 };
    s.voice_positions(&mut host.ext_pcm[..64]) as u32
}

/// Reads a Standard MIDI file (`len` bytes of the document buffer) without changing the song: ext gets per note
/// (start, length, pitch, velocity), every track merged (`which` -1) or file track `which`, then (clip length, first
/// tempo or 0, meter num, meter den). Returns the note count + 1, -1 when the bytes are no MIDI file.
#[no_mangle]
pub unsafe extern "C" fn session_smf_notes(ptr: *mut WasmHost, len: usize, which: i32) -> i32 {
    use bass_synth_dsp::session::midifile::read_smf_lenient;
    let host = &mut *ptr;
    let n = len.min(host.session_doc.len());
    let Ok(r) = read_smf_lenient(&host.session_doc[..n]) else { return -1 };
    let (num, den) = r.smf.meters.first().map_or((4, 4), |m| (m.1, m.2));
    let parts: Vec<_> = if which >= 0 { r.smf.tracks.get(which as usize).into_iter().collect() } else { r.smf.tracks.iter().collect() };
    let c = bass_synth_dsp::session::smf::sequence_clip(&parts, num, if den.is_power_of_two() { den } else { 4 });
    let out = &mut host.ext_pcm[..USER_PCM_MAX];
    let k = c.notes.len().min(USER_PCM_MAX / 4 - 1);
    for (i, x) in c.notes.iter().take(k).enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&[x.start as f32, x.len as f32, x.pitch as f32, x.vel]);
    }
    let tempo = r.smf.tempos.first().map_or(0.0, |t| t.1 as f32);
    out[k * 4..k * 4 + 4].copy_from_slice(&[c.length as f32, tempo, c.sig_num as f32, c.sig_den as f32]);
    k as i32 + 1
}

/// Tracks of a Standard MIDI file in the document buffer: ext gets (notes, controllers) per track. Returns the
/// track count, -1 when the bytes are no MIDI file.
#[no_mangle]
pub unsafe extern "C" fn session_smf_info(ptr: *mut WasmHost, len: usize) -> i32 {
    use bass_synth_dsp::session::midifile::read_smf_lenient;
    let host = &mut *ptr;
    let n = len.min(host.session_doc.len());
    let Ok(r) = read_smf_lenient(&host.session_doc[..n]) else { return -1 };
    let k = r.smf.tracks.len().min(USER_PCM_MAX / 2);
    for (i, t) in r.smf.tracks.iter().take(k).enumerate() {
        host.ext_pcm[i * 2] = t.sequence.notes.len() as f32;
        host.ext_pcm[i * 2 + 1] = t.sequence.ctrls.len() as f32;
    }
    k as i32
}

/// Name of track `index` of the Standard MIDI file in the document buffer into the text buffer; returns its length.
#[no_mangle]
pub unsafe extern "C" fn session_smf_track_name(ptr: *mut WasmHost, len: usize, index: u32) -> usize {
    use bass_synth_dsp::session::midifile::read_smf_lenient;
    let host = &mut *ptr;
    let n = len.min(host.session_doc.len());
    let name = read_smf_lenient(&host.session_doc[..n]).ok().and_then(|r| r.smf.tracks.get(index as usize).map(|t| t.name.clone())).unwrap_or_default();
    write_text(host, &name)
}

// ---- SoundCraft ports: editing, take lanes, comping, clip groups, automation modes ----

fn tracks_in(host: &WasmHost, count: u32) -> Vec<usize> {
    ext_ids(host, count).into_iter().map(|t| t as usize).collect()
}

/// Joins neighbouring placements of `track` in [a, b) (b NaN: around a) that continue the same material.
#[no_mangle]
pub unsafe extern "C" fn session_heal(ptr: *mut WasmHost, track: u32, a: f64, b: f64) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.heal(track as usize, a, b) as u32
}

/// Trims placements of the tracks in ext[..count] crossing `at`: start (1) or end (0) to `at`.
#[no_mangle]
pub unsafe extern "C" fn session_trim_to_insertion(ptr: *mut WasmHost, count: u32, at: f64, start: u32) -> u32 {
    let host = &mut *ptr;
    let tracks = tracks_in(host, count);
    host.engine.session.checkpoint(0, 0);
    host.engine.session.trim_to_insertion(&tracks, at, start != 0) as u32
}

/// Copies [a, b) of the tracks in ext[..count] `times` times after it, replacing what lies there.
#[no_mangle]
pub unsafe extern "C" fn session_repeat(ptr: *mut WasmHost, count: u32, a: f64, b: f64, times: u32) -> u32 {
    let host = &mut *ptr;
    let tracks = tracks_in(host, count);
    host.engine.session.checkpoint(0, 0);
    host.engine.session.repeat_range(&tracks, a, b, times as usize) as u32
}

/// Pastes the time clipboard repeatedly over [a, b) of the tracks in ext[..count].
#[no_mangle]
pub unsafe extern "C" fn session_repeat_to_fill(ptr: *mut WasmHost, count: u32, a: f64, b: f64) -> u32 {
    let host = &mut *ptr;
    let tracks = tracks_in(host, count);
    host.engine.session.checkpoint(0, 0);
    host.engine.session.repeat_to_fill(&tracks, a, b) as u32
}

/// Splits the tracks in ext[..count] at every `grid` ticks in [a, b].
#[no_mangle]
pub unsafe extern "C" fn session_separate_on_grid(ptr: *mut WasmHost, count: u32, a: f64, b: f64, grid: f64) -> u32 {
    let host = &mut *ptr;
    let tracks = tracks_in(host, count);
    host.engine.session.checkpoint(0, 0);
    host.engine.session.separate_on_grid(&tracks, a, b, grid) as u32
}

/// Moves the placements in ext[..count] (and their groups) by `delta` ticks, replacing what they land on.
#[no_mangle]
pub unsafe extern "C" fn session_nudge(ptr: *mut WasmHost, count: u32, delta: f64) -> u32 {
    let host = &mut *ptr;
    let ids = ext_ids(host, count);
    host.engine.session.checkpoint(0, 0);
    host.engine.session.shift_placements(&ids, delta) as u32
}

/// Stretches or trims the placements in ext[..count] to cover [a, b).
#[no_mangle]
pub unsafe extern "C" fn session_trim_to_fill(ptr: *mut WasmHost, count: u32, a: f64, b: f64) -> u32 {
    let host = &mut *ptr;
    let ids = ext_ids(host, count);
    host.engine.session.checkpoint(0, 0);
    host.engine.session.trim_to_fill(&ids, a, b) as u32
}

/// Removes quiet stretches of audio track `track` in [a, b); returns regions kept or -1.
#[no_mangle]
pub unsafe extern "C" fn session_strip_silence(ptr: *mut WasmHost, track: u32, a: f64, b: f64, thr_db: f32, min_gap: f64, pre: f64, post: f64) -> i32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.strip_silence(track as usize, a, b, thr_db, min_gap, pre, post)
}

/// Fills empty stretches of [a, b) on audio `track` with copies of placement `tone`.
#[no_mangle]
pub unsafe extern "C" fn session_room_tone_fill(ptr: *mut WasmHost, track: u32, tone: u32, a: f64, b: f64, min_gap: f64) -> i32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.room_tone_fill(track as usize, tone, a, b, min_gap)
}

/// Clip gain on the audio clips of the placements in ext[..count]: op 0 nudge by `db`, 1 clear.
#[no_mangle]
pub unsafe extern "C" fn session_clip_gain(ptr: *mut WasmHost, op: u32, count: u32, db: f32) -> u32 {
    let host = &mut *ptr;
    let ids = ext_ids(host, count);
    host.engine.session.checkpoint(0, 0);
    match op {
        0 => host.engine.session.clip_gain_nudge(&ids, db) as u32,
        1 => host.engine.session.clip_gain_clear(&ids) as u32,
        _ => 0,
    }
}

/// Copies gain and gain envelope of audio clip `src` to audio clip `dst`.
#[no_mangle]
pub unsafe extern "C" fn session_clip_gain_copy(ptr: *mut WasmHost, src: u32, dst: u32) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.clip_gain_copy(src as usize, dst as usize) as u32
}

/// Writes gain `g` over clip ticks [a, b) of an audio clip's gain envelope.
#[no_mangle]
pub unsafe extern "C" fn session_clip_env_write(ptr: *mut WasmHost, clip: u32, a: f64, b: f64, g: f32) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.clip_env_write(clip as usize, a, b, g) as u32
}

/// Names the MIDI clips of the placements in ext[..count] in time order: text[..len] + number from `first`.
#[no_mangle]
pub unsafe extern "C" fn session_clip_auto_rename(ptr: *mut WasmHost, count: u32, len: u32, first: u32, zeros: u32) -> u32 {
    let host = &mut *ptr;
    let ids = ext_ids(host, count);
    let Some(name) = text_in(host, len as usize) else { return 0 };
    host.engine.session.checkpoint(0, 0);
    host.engine.session.clip_auto_rename(&ids, &name, first, zeros) as u32
}

/// Clips no placement or take lane uses, into ext as (kind 0 MIDI / 1 audio, id) pairs; returns the count.
#[no_mangle]
pub unsafe extern "C" fn session_clips_unused(ptr: *mut WasmHost) -> u32 {
    let host = &mut *ptr;
    let list = host.engine.session.clips_unused();
    let n = list.len().min(USER_PCM_MAX / 2);
    for (k, &(kind, id)) in list.iter().take(n).enumerate() {
        host.ext_pcm[2 * k] = kind as f32;
        host.ext_pcm[2 * k + 1] = id as f32;
    }
    n as u32
}

/// Frees an unused clip (kind 0 MIDI / 1 audio).
#[no_mangle]
pub unsafe extern "C" fn session_clip_clear_unused(ptr: *mut WasmHost, kind: u32, id: u32) -> u32 {
    let s = &mut (*ptr).engine.session;
    s.checkpoint(0, 0);
    s.clip_clear_unused(kind.min(1) as u8, id) as u32
}

/// Take lane command on `track`: 0 new empty (the comp moves into it), 1 new copy of the comp,
/// 2 select `lane` (swap with the comp), 3 remove `lane`, 4 flatten, 5 promote [a, b) of `lane`.
#[no_mangle]
pub unsafe extern "C" fn session_take_lane(ptr: *mut WasmHost, op: u32, track: u32, lane: u32, a: f64, b: f64) -> i32 {
    let s = &mut (*ptr).engine.session;
    let (t, l) = (track as usize, lane as usize);
    s.checkpoint(0, 0);
    match op {
        0 | 1 => s.take_lane_new(t, op == 1),
        2 => s.take_lane_select(t, l) as i32,
        3 => s.take_lane_remove(t, l) as i32,
        4 => s.take_flatten(t) as i32,
        5 => s.take_promote(t, l, a, b),
        _ => -1,
    }
}

/// Copies (mv 0) or moves (mv 1) [a, b) of the tracks in ext[..count] to a new take lane each.
#[no_mangle]
pub unsafe extern "C" fn session_take_copy_to_lane(ptr: *mut WasmHost, count: u32, a: f64, b: f64, mv: u32) -> u32 {
    let host = &mut *ptr;
    let tracks = tracks_in(host, count);
    host.engine.session.checkpoint(0, 0);
    host.engine.session.take_copy_to_lane(&tracks, a, b, mv != 0) as u32
}

/// Take lanes of `track`.
#[no_mangle]
pub unsafe extern "C" fn session_take_lane_count(ptr: *mut WasmHost, track: u32) -> u32 {
    (*ptr).engine.session.take_lane_count(track as usize) as u32
}

/// Placements of a take lane into ext, 6 floats each: id, clip, start, length, offset, looped.
#[no_mangle]
pub unsafe extern "C" fn session_take_lane_list(ptr: *mut WasmHost, track: u32, lane: u32) -> u32 {
    let host = &mut *ptr;
    host.engine.session.take_lane_list(track as usize, lane as usize, &mut host.ext_pcm[..]) as u32
}

/// Comp picks of `track` into ext, 3 floats each: start, end, lane.
#[no_mangle]
pub unsafe extern "C" fn session_take_picks(ptr: *mut WasmHost, track: u32) -> u32 {
    let host = &mut *ptr;
    host.engine.session.take_picks(track as usize, &mut host.ext_pcm[..]) as u32
}

/// Revision counter of take lanes, picks and groups.
#[no_mangle]
pub unsafe extern "C" fn session_takes_rev(ptr: *mut WasmHost) -> u32 {
    (*ptr).engine.session.takes.rev
}

/// Loop recording keeps each pass as a take lane (1) or layers the passes (0).
#[no_mangle]
pub unsafe extern "C" fn session_record_lanes(ptr: *mut WasmHost, on: u32) -> u32 {
    let s = &mut (*ptr).engine.session;
    if on <= 1 {
        s.rec.lanes = on == 1;
    }
    s.rec.lanes as u32
}

/// Clip groups: op 0 group the placements in ext[..count] (returns the group number), 1 ungroup
/// them (returns how many were grouped), 2 members of placement ext[0] into ext (returns the count).
#[no_mangle]
pub unsafe extern "C" fn session_clip_group(ptr: *mut WasmHost, op: u32, count: u32) -> i32 {
    let host = &mut *ptr;
    let ids = ext_ids(host, count);
    match op {
        0 => {
            host.engine.session.checkpoint(0, 0);
            host.engine.session.clip_group(&ids)
        }
        1 => {
            host.engine.session.checkpoint(0, 0);
            host.engine.session.clip_ungroup(&ids) as i32
        }
        2 => {
            let Some(&id) = ids.first() else { return 0 };
            let m = host.engine.session.clip_group_members(id);
            ids_out(host, &m) as i32
        }
        _ => -1,
    }
}

/// Automation mode of track id `track` (0 read, 1 off, 2 touch, 3 latch, 4 touch/latch, 5 write,
/// 6 trim); `mode` above 6 only reads it.
#[no_mangle]
pub unsafe extern "C" fn session_auto_mode(ptr: *mut WasmHost, track: u32, mode: u32) -> u32 {
    let s = &mut (*ptr).engine.session;
    if mode <= 6 {
        s.checkpoint(0, 0);
        s.set_auto_mode(track as usize, mode as u8);
    }
    s.auto_mode(track as usize) as u32
}

/// Synthesised source of a DRUM KIT pad: field 0 kind (0 none = sample layers, 1 kick, 2 snare,
/// 3 clap, 4 closed hat, 5 open hat, 6 floor tom, 7 low tom, 8 mid tom, 9 high tom, 10 crash, 11 ride),
/// 1 tune st, 2 decay ms (0 = the kind's own), 3 tone 0..1, 4 level dB. One undo step per edit.
#[no_mangle]
pub unsafe extern "C" fn session_kit_synth_set(ptr: *mut WasmHost, track: u32, pad: u32, field: u32, val: f32) -> u32 {
    (*ptr).engine.session.checkpoint(20, track * 4096 + pad * 32 + 24 + field.min(7));
    let Some(k) = kit_of(ptr, track) else { return 0 };
    k.synth_set(pad as usize, field, val) as u32
}

#[no_mangle]
pub unsafe extern "C" fn session_kit_synth_get(ptr: *mut WasmHost, track: u32, pad: u32, field: u32) -> f32 {
    kit_of(ptr, track).map_or(0.0, |k| k.synth_get(pad as usize, field))
}

/// Gives every General MIDI drum pad (35..59) without samples its synthesised voice; returns pads set.
#[no_mangle]
pub unsafe extern "C" fn session_kit_load_synth(ptr: *mut WasmHost, track: u32) -> u32 {
    (*ptr).engine.session.checkpoint(0, 0);
    kit_of(ptr, track).map_or(0, |k| k.load_synth_kit() as u32)
}

/// Attack positions (frames, ascending) of pool sample `id` within frames [f0, f1) (f1 <= f0 = whole
/// sample), sensitivity 0..1, written as f32 into ext PCM; returns the count. Whole analysis in this call.
#[no_mangle]
pub unsafe extern "C" fn session_sample_onsets(ptr: *mut WasmHost, id: i32, f0: u32, f1: u32, sensitivity: f32) -> u32 {
    let host = &mut *ptr;
    let Some(s) = host.engine.session.pool.get(id) else { return 0 };
    let n = s.frames();
    let (a, b) = if f1 <= f0 { (0, n) } else { ((f0 as usize).min(n), (f1 as usize).min(n)) };
    let chans: Vec<&[f32]> = if s.stereo { vec![&s.ch[0][a..b], &s.ch[1][a..b]] } else { vec![&s.ch[0][a..b]] };
    let on = bass_synth_dsp::session::onset::detect_transients(&chans, s.rate, sensitivity);
    let m = on.len().min(USER_PCM_MAX);
    for (o, p) in host.ext_pcm.iter_mut().zip(on.iter().take(m)) {
        *o = (p + a) as f32;
    }
    m as u32
}

/// Non-silent ranges of pool sample `id`: peak above `threshold_db`, silent gaps shorter than
/// `min_gap_s` keep a region whole, regions shorter than `min_len_s` dropped, padded by `pad_s`.
/// Writes start, end frame pairs into ext PCM; returns the range count.
#[no_mangle]
pub unsafe extern "C" fn session_sample_strip_silence(ptr: *mut WasmHost, id: i32, threshold_db: f32, min_gap_s: f32, min_len_s: f32, pad_s: f32) -> u32 {
    use bass_synth_dsp::session::silence::{drop_short, non_silent_ranges};
    let host = &mut *ptr;
    let Some(s) = host.engine.session.pool.get(id) else { return 0 };
    let fr = |x: f32| if x.is_finite() { (x.max(0.0) * s.rate) as usize } else { 0 };
    let chans: Vec<&[f32]> = if s.stereo { vec![&s.ch[0], &s.ch[1]] } else { vec![&s.ch[0]] };
    let mut r = non_silent_ranges(&chans, threshold_db, fr(min_gap_s), fr(pad_s), fr(pad_s));
    drop_short(&mut r, fr(min_len_s));
    let m = r.len().min(USER_PCM_MAX / 2);
    for (i, (a, b)) in r.iter().take(m).enumerate() {
        host.ext_pcm[2 * i] = *a as f32;
        host.ext_pcm[2 * i + 1] = *b as f32;
    }
    m as u32
}
