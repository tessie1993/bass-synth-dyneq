//! ENV 1-4 panel exports: knob law and readouts, modulation rings, graph points with curve handles and zoom,
//! curve-handle drag, the BPM|MS switch, and param tapers for automation and MIDI. All run on the main-thread
//! engine; results reach the worklet as params.

use crate::ui::{ui_param, UiModel};
use crate::ui_law::put;
use crate::{write_text, WasmHost};
use bass_synth_dsp::envelope::{self, EnvParams, GRAPH_LEN};
use bass_synth_dsp::modulation::NUM_ENVS;
use bass_synth_dsp::param_meta;

fn env_params(host: &WasmHost, env: u32) -> Option<(usize, &EnvParams)> {
    let i = env as usize;
    (i < NUM_ENVS).then(|| (i, &host.engine.env_params[i]))
}

/// Param id a panel knob (0 ATK, 1 HOLD, 2 DEC, 3 SUS, 4 REL, 5 DELAY, 6 START, 7 END) writes; 0 if none.
#[no_mangle]
pub unsafe extern "C" fn env_knob_param(ptr: *mut WasmHost, env: u32, field: u32) -> u32 {
    match env_params(&*ptr, env) {
        Some((i, p)) if field < envelope::KNOB_FIELDS => envelope::knob_param(i, p, field),
        _ => 0,
    }
}

/// Knob position (0..1) of the knob's current param value.
#[no_mangle]
pub unsafe extern "C" fn env_knob_get(ptr: *mut WasmHost, env: u32, field: u32) -> f32 {
    let host = &*ptr;
    match env_params(host, env) {
        Some((i, p)) if field < envelope::KNOB_FIELDS => {
            let v = host.engine.get_param(envelope::knob_param(i, p, field));
            envelope::knob_pos(i, p, field, v)
        }
        _ => 0.0,
    }
}

/// Param value for a knob position (send it to `env_knob_param`).
#[no_mangle]
pub unsafe extern "C" fn env_knob_value(ptr: *mut WasmHost, env: u32, field: u32, pos: f32) -> f32 {
    match env_params(&*ptr, env) {
        Some((i, p)) if field < envelope::KNOB_FIELDS => envelope::knob_value(i, p, field, pos),
        _ => 0.0,
    }
}

/// Readout of a knob at `pos` into the text buffer: ms / s, a note value in BPM mode, or SUS/START/END
/// in dB (`level_db` 1) or %. Returns the byte length.
#[no_mangle]
pub unsafe extern "C" fn env_knob_readout(ptr: *mut WasmHost, env: u32, field: u32, pos: f32, level_db: u32) -> usize {
    let host = &mut *ptr;
    let mut s = String::new();
    if let Some((i, p)) = env_params(host, env) {
        envelope::knob_readout(i, p, field, pos, level_db != 0, &mut s);
    }
    write_text(host, &s)
}

/// The page model's envelope `env` (the values it shows), so its knobs draw without asking the engine.
unsafe fn ui_env(m: *const UiModel, env: u32) -> Option<(usize, EnvParams)> {
    let i = env as usize;
    (i < NUM_ENVS).then(|| (i, envelope::params_from(i, |id| ui_param(m, id))))
}

/// `env_knob_param` from the page model.
#[no_mangle]
pub unsafe extern "C" fn ui_env_knob_param(m: *const UiModel, env: u32, field: u32) -> u32 {
    match ui_env(m, env) {
        Some((i, p)) if field < envelope::KNOB_FIELDS => envelope::knob_param(i, &p, field),
        _ => 0,
    }
}

/// `env_knob_get` from the page model.
#[no_mangle]
pub unsafe extern "C" fn ui_env_knob_get(m: *const UiModel, env: u32, field: u32) -> f32 {
    match ui_env(m, env) {
        Some((i, p)) if field < envelope::KNOB_FIELDS => {
            envelope::knob_pos(i, &p, field, ui_param(m, envelope::knob_param(i, &p, field)))
        }
        _ => 0.0,
    }
}

/// `env_knob_readout` from the page model, into the UI text buffer; returns the byte length.
#[no_mangle]
pub unsafe extern "C" fn ui_env_knob_readout(
    m: *const UiModel,
    env: u32,
    field: u32,
    pos: f32,
    level_db: u32,
) -> usize {
    let mut s = String::new();
    if let Some((i, p)) = ui_env(m, env) {
        envelope::knob_readout(i, &p, field, pos, level_db != 0, &mut s);
    }
    put(&s)
}

/// Graph of one envelope into the ext PCM buffer (layout: `envelope::graph`); returns the float count.
#[no_mangle]
pub unsafe extern "C" fn env_graph(ptr: *mut WasmHost, env: u32, beat_grid: u32, view_ms: f32) -> usize {
    let host = &mut *ptr;
    let i = (env as usize).min(NUM_ENVS - 1);
    let p = host.engine.env_params[i];
    let bpm = host.engine.bpm;
    envelope::graph(i, &p, bpm, beat_grid != 0, view_ms, &mut host.ext_pcm[..GRAPH_LEN])
}

/// Curve value (0..100) that puts a dragged curve handle (stage 0 A, 1 D, 2 R) at drawn level `y`.
#[no_mangle]
pub unsafe extern "C" fn env_curve_from_handle(ptr: *mut WasmHost, env: u32, stage: u32, y: f32) -> f32 {
    match env_params(&*ptr, env) {
        Some((i, p)) => envelope::curve_from_handle(i, p, stage as usize, y),
        None => envelope::CURVE_LINEAR,
    }
}

/// BPM|MS switch: writes (id, value) pairs into the ext PCM buffer and returns the pair count. MS→BPM
/// snaps each time to its nearest note value at the tempo, BPM→MS keeps each note value's length.
#[no_mangle]
pub unsafe extern "C" fn env_bpm_switch(ptr: *mut WasmHost, env: u32, on: u32) -> usize {
    let host = &mut *ptr;
    let Some((i, p)) = env_params(host, env) else { return 0 };
    let pairs = p.bpm_switch(i, on != 0, host.engine.bpm);
    for (k, &(id, v)) in pairs.iter().enumerate() {
        host.ext_pcm[2 * k] = id as f32;
        host.ext_pcm[2 * k + 1] = v;
    }
    pairs.len()
}

/// Matrix destination a panel knob shows its ring for and takes drops on; 0 if the knob is none.
#[no_mangle]
pub extern "C" fn env_knob_mod_dest(env: u32, field: u32) -> u32 {
    if (env as usize) < NUM_ENVS {
        envelope::knob_mod_dest(env as usize, field).unwrap_or(0)
    } else {
        0
    }
}

/// Knob position the engine runs at with matrix offset `offset` (knob fraction) on the knob: the mod ring.
#[no_mangle]
pub unsafe extern "C" fn env_knob_mod_pos(ptr: *mut WasmHost, env: u32, field: u32, offset: f32) -> f32 {
    let host = &*ptr;
    match env_params(host, env) {
        Some((i, p)) if field < envelope::KNOB_FIELDS => envelope::knob_mod_pos(i, p, field, offset, host.engine.bpm),
        _ => 0.0,
    }
}

/// Graph width (ms) after a vertical drag of `dy` px on the unlocked graph; `view_ms` 0 starts from auto-fit.
#[no_mangle]
pub unsafe extern "C" fn env_zoom(ptr: *mut WasmHost, env: u32, view_ms: f32, dy: f32) -> f32 {
    let host = &*ptr;
    match env_params(host, env) {
        Some((_, p)) => envelope::zoom_view(p, host.engine.bpm, view_ms, dy),
        None => 0.0,
    }
}

/// 0..1 control position of a param value (host automation, MIDI CC), on the param's taper.
#[no_mangle]
pub extern "C" fn param_to_norm(id: u32, v: f32) -> f32 {
    param_meta::meta(id).map_or(0.0, |m| param_meta::to_norm(m, v))
}

/// Param value at a 0..1 control position, the inverse of `param_to_norm`.
#[no_mangle]
pub extern "C" fn param_from_norm(id: u32, n: f32) -> f32 {
    param_meta::meta(id).map_or(0.0, |m| param_meta::from_norm(m, n))
}

/// Readout of a param whose taper sets its display (envelope times and levels) into the text buffer;
/// returns the byte length, 0 for params without one.
#[no_mangle]
pub unsafe extern "C" fn param_text(ptr: *mut WasmHost, id: u32, v: f32) -> usize {
    let host = &mut *ptr;
    let mut s = String::new();
    if !param_meta::meta(id).is_some_and(|m| param_meta::format_value(m, v, &mut s)) {
        return 0;
    }
    write_text(host, &s)
}
