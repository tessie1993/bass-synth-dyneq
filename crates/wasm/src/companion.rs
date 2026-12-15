//! WASM C-ABI exports for companion DSP modules:
//! - Master ADAA Soft Clipper (`soft_clip`)
//! - Per-Voice Calibration Grid & Per-Note Randomizer (`voice_control`)
//! - Companion Mono Acid Bass (`acid_bass`)
//! - 12-Voice Procedural Drum Machine (`drum_machine`)

use crate::WasmHost;
use bass_synth_dsp::drum_machine::{DrumStep, MAX_DRUM_STEPS, NUM_DRUM_PATTERNS, NUM_DRUM_VOICES};
use bass_synth_dsp::soft_clip::MasterSoftClip;
use std::cell::RefCell;

thread_local! {
    static CURVE_OUT: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
    static STEP_OUT: RefCell<[f32; 8]> = const { RefCell::new([0.0; 8]) };
}

// ---------------------------------------------------------------------------
// Master Soft Clipper
// ---------------------------------------------------------------------------

/// Pointer to the float buffer populated by `soft_clip_transfer_curve`.
#[no_mangle]
pub extern "C" fn soft_clip_curve_out_ptr() -> *const f32 {
    CURVE_OUT.with(|o| o.borrow().as_ptr())
}

/// Evaluates the Master Soft Clipper transfer curve `y = f(x)` for `x in -1..=1`
/// across `points` (`2..=512`) samples using the engine's current soft-clip params.
/// Returns the number of floats written to `soft_clip_curve_out_ptr()`.
#[no_mangle]
pub unsafe extern "C" fn soft_clip_transfer_curve(ptr: *const WasmHost, points: usize) -> usize {
    if ptr.is_null() {
        return 0;
    }
    let n = points.clamp(2, 512);
    let params = (*ptr).engine.soft_clip.params;
    CURVE_OUT.with(|o| {
        let mut buf = o.borrow_mut();
        buf.resize(n, 0.0);
        MasterSoftClip::transfer_curve(params, &mut buf);
        n
    })
}

// ---------------------------------------------------------------------------
// Voice Control
// ---------------------------------------------------------------------------

/// Resets one calibration row (`0 = detune`, `1 = pan`, `2 = voice_mod`) to `0.0`.
#[no_mangle]
pub unsafe extern "C" fn voice_control_reset_row(ptr: *mut WasmHost, row: u32) {
    if ptr.is_null() {
        return;
    }
    (*ptr).engine.params.voice_control.reset_row(row as u8);
}

// ---------------------------------------------------------------------------
// Companion Acid Bass
// ---------------------------------------------------------------------------

/// Triggers a mono Acid Bass note. `velocity > 100` fires accent; `slide != 0` enables legato glide.
#[no_mangle]
pub unsafe extern "C" fn acid_bass_note_on(ptr: *mut WasmHost, note: u32, velocity: u32, slide: u32) {
    if ptr.is_null() {
        return;
    }
    (*ptr)
        .engine
        .acid_bass
        .note_on((note & 0x7F) as u8, (velocity.min(127)) as u8, slide != 0);
}

/// Releases the held Acid Bass note if it matches `note`.
#[no_mangle]
pub unsafe extern "C" fn acid_bass_note_off(ptr: *mut WasmHost, note: u32) {
    if ptr.is_null() {
        return;
    }
    (*ptr).engine.acid_bass.note_off((note & 0x7F) as u8);
}

// ---------------------------------------------------------------------------
// 12-Voice Procedural Drum Machine
// ---------------------------------------------------------------------------

/// Sets basic step fields while preserving existing P-Lock values on that step.
#[no_mangle]
pub unsafe extern "C" fn drum_set_step(
    ptr: *mut WasmHost,
    pat: u32,
    voice: u32,
    step: u32,
    active: u32,
    velocity: u32,
    chance: u32,
    accent: u32,
) {
    if ptr.is_null() {
        return;
    }
    let dm = &mut (*ptr).engine.drum_machine;
    let mut data = dm
        .get_step(pat as usize, voice as usize, step as usize)
        .unwrap_or_default();
    data.active = active != 0;
    data.velocity = velocity.clamp(1, 127) as u8;
    data.chance = chance.min(100) as u8;
    data.accent = accent != 0;
    dm.set_step(pat as usize, voice as usize, step as usize, data);
}

/// Sets per-step P-Lock overrides (`NaN` clears a P-Lock back to voice default).
#[no_mangle]
pub unsafe extern "C" fn drum_set_step_plock(
    ptr: *mut WasmHost,
    pat: u32,
    voice: u32,
    step: u32,
    trans: f32,
    pitch: f32,
    bend: f32,
    decay: f32,
) {
    if ptr.is_null() {
        return;
    }
    let dm = &mut (*ptr).engine.drum_machine;
    if let Some(mut data) = dm.get_step(pat as usize, voice as usize, step as usize) {
        data.plock_trans = if trans.is_finite() {
            trans.clamp(0.0, 1.0)
        } else {
            f32::NAN
        };
        data.plock_pitch = if pitch.is_finite() {
            pitch.clamp(0.0, 1.0)
        } else {
            f32::NAN
        };
        data.plock_bend = if bend.is_finite() {
            bend.clamp(0.0, 1.0)
        } else {
            f32::NAN
        };
        data.plock_decay = if decay.is_finite() {
            decay.clamp(0.0, 1.0)
        } else {
            f32::NAN
        };
        dm.set_step(pat as usize, voice as usize, step as usize, data);
    }
}

/// Pointer to the 8-float buffer written by `drum_get_step`:
/// `[active, velocity, chance, accent, plock_trans, plock_pitch, plock_bend, plock_decay]`.
#[no_mangle]
pub extern "C" fn drum_get_step_ptr() -> *const f32 {
    STEP_OUT.with(|o| o.borrow().as_ptr())
}

/// Reads step `(pat, voice, step)` into `drum_get_step_ptr()`. Returns `8` on success, `0` if out of range.
#[no_mangle]
pub unsafe extern "C" fn drum_get_step(ptr: *const WasmHost, pat: u32, voice: u32, step: u32) -> usize {
    if ptr.is_null() {
        return 0;
    }
    match (*ptr)
        .engine
        .drum_machine
        .get_step(pat as usize, voice as usize, step as usize)
    {
        Some(s) => {
            STEP_OUT.with(|o| {
                *o.borrow_mut() = [
                    if s.active { 1.0 } else { 0.0 },
                    s.velocity as f32,
                    s.chance as f32,
                    if s.accent { 1.0 } else { 0.0 },
                    s.plock_trans,
                    s.plock_pitch,
                    s.plock_bend,
                    s.plock_decay,
                ];
            });
            8
        }
        None => 0,
    }
}

/// Sets pattern length in 16th steps (`16`, `32`, or `64`).
#[no_mangle]
pub unsafe extern "C" fn drum_set_pattern_len(ptr: *mut WasmHost, pat: u32, len: u32) {
    if ptr.is_null() {
        return;
    }
    let p = pat as usize;
    if p < NUM_DRUM_PATTERNS {
        let clamped = match len {
            0..=24 => 16,
            25..=48 => 32,
            _ => MAX_DRUM_STEPS as u8,
        };
        let dm = &mut (*ptr).engine.drum_machine;
        dm.patterns[p].length = clamped;
    }
}

/// Returns pattern length in 16th steps (`16`, `32`, or `64`), or `0` if out of range.
#[no_mangle]
pub unsafe extern "C" fn drum_get_pattern_len(ptr: *const WasmHost, pat: u32) -> u32 {
    if ptr.is_null() {
        return 0;
    }
    let p = pat as usize;
    if p < NUM_DRUM_PATTERNS {
        let dm = &(*ptr).engine.drum_machine;
        dm.patterns[p].length as u32
    } else {
        0
    }
}

/// Loads a procedural drum kit preset (`0..=3`) and syncs engine params.
#[no_mangle]
pub unsafe extern "C" fn drum_load_kit(ptr: *mut WasmHost, kit: u32) {
    if ptr.is_null() {
        return;
    }
    let eng = &mut (*ptr).engine;
    eng.drum_machine.load_kit((kit % 4) as u8);
    eng.params.drum_kit = eng.drum_machine.kit;
    eng.params.drum_voices = eng.drum_machine.voices_params;
}

/// Generates a musical random beat in the active pattern.
#[no_mangle]
pub unsafe extern "C" fn drum_randomize_beat(ptr: *mut WasmHost, seed: u32) {
    if ptr.is_null() {
        return;
    }
    (*ptr).engine.drum_machine.randomize_beat(seed as u64);
}

/// Randomizes drum voice sound parameters and syncs engine params.
#[no_mangle]
pub unsafe extern "C" fn drum_randomize_kit(ptr: *mut WasmHost, seed: u32) {
    if ptr.is_null() {
        return;
    }
    let eng = &mut (*ptr).engine;
    eng.drum_machine.randomize_kit(seed as u64);
    eng.params.drum_voices = eng.drum_machine.voices_params;
}

/// Clears all steps in pattern `pat` (`0..=7`).
#[no_mangle]
pub unsafe extern "C" fn drum_clear_pattern(ptr: *mut WasmHost, pat: u32) {
    if ptr.is_null() {
        return;
    }
    (*ptr).engine.drum_machine.clear_pattern(pat as usize);
}

/// Auditions a single drum voice immediately.
#[no_mangle]
pub unsafe extern "C" fn drum_trigger_voice(ptr: *mut WasmHost, voice: u32, velocity: u32, accent: u32) {
    if ptr.is_null() {
        return;
    }
    let v = voice as usize;
    if v >= NUM_DRUM_VOICES {
        return;
    }
    let step = DrumStep {
        active: true,
        velocity: velocity.clamp(1, 127) as u8,
        chance: 100,
        accent: accent != 0,
        ..Default::default()
    };
    (*ptr).engine.drum_machine.trigger_voice(v, &step);
}
