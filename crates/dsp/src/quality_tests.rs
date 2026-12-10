//! Click, zipper and DC checks on the whole engine.

use crate::measure::{db, dc, gain_track, max_gain_step, max_kink, max_step, peak, rms, tone_amp};
use crate::presets::{load_preset, NUM_PRESETS};
use crate::smooth::{Ramp, Smoother};
use crate::{BassSynthEngine, ANTI_CLICK_S, KNOB_SMOOTH_S, STEAL_FADE_S, SWITCH_FADE_S};

const SR: f32 = 48_000.0;
const BLOCK: usize = 128;
/// OSC A as one sine that starts at its peak.
const SINE_A: [(u32, f32); 3] = [(106, 0.0), (111, 0.25), (112, 0.0)];
/// The sub sine alone (an octave under the note), into Main.
const SINE_SUB: [(u32, f32); 3] = [(100, 0.0), (160, 1.0), (161, 0.0)];

/// Init patch with the dynamic EQ off, then `set`.
fn engine(set: &[(u32, f32)]) -> BassSynthEngine {
    let mut e = BassSynthEngine::new(SR);
    e.init_patch();
    e.set_param(400, 0.0);
    for &(id, v) in set {
        e.set_param(id, v);
    }
    e
}

fn run(e: &mut BassSynthEngine, frames: usize, block: usize) -> (Vec<f32>, Vec<f32>) {
    let (mut l, mut r) = (vec![0.0_f32; frames], vec![0.0_f32; frames]);
    for (cl, cr) in l.chunks_mut(block).zip(r.chunks_mut(block)) {
        e.process_block(cl, cr);
    }
    (l, r)
}

fn hz(note: f32) -> f32 {
    440.0 * 2.0_f32.powf((note - 69.0) / 12.0)
}

/// Fastest sample-to-sample move a click-free event may make on tones of amplitude `amp` whose
/// angular steps add up to `w` (radians per sample): the tones' own slope (10 % over, the output
/// stage being measured after its soft clip) plus a full-scale ramp no shorter than the anti-click
/// time, with a quarter in hand. A cut or a restart moves by up to `amp` in one sample instead.
fn click_limit(amp: f32, w: f32) -> f32 {
    amp * (1.1 * w + 1.25 / (ANTI_CLICK_S * SR))
}

fn w_of(freq: f32) -> f32 {
    core::f32::consts::TAU * freq / SR
}

/// The samples round an event: the last one before it, then what follows.
fn across(before: &[f32], after: &[f32]) -> Vec<f32> {
    let mut v = vec![*before.last().unwrap()];
    v.extend_from_slice(after);
    v
}

// ---- Smoother ----

#[test]
fn smoother_ramps_in_equal_steps_and_lands_on_the_target() {
    let mut s = Smoother::new(Ramp::Linear, 0.25);
    assert!(!s.is_smoothing() && s.tick() == 0.25);
    s.set_target(1.0, 100);
    let mut prev = 0.25;
    for i in 0..100 {
        assert!(s.is_smoothing(), "still moving at {i}");
        let v = s.tick();
        assert!((v - prev - 0.0075).abs() < 1e-5, "step {i}: {prev} -> {v}");
        prev = v;
    }
    assert!(
        !s.is_smoothing() && s.value() == 1.0 && s.tick() == 1.0,
        "lands exactly"
    );
    // A new target mid-ramp leaves from the current value
    s.set_target(0.0, 100);
    for _ in 0..50 {
        s.tick();
    }
    let mid = s.value();
    s.set_target(1.0, 100);
    assert!((s.tick() - mid).abs() <= (1.0 - mid) / 100.0 + 1e-6);
    s.reset(0.3);
    assert!(!s.is_smoothing() && s.value() == 0.3 && s.target() == 0.3);
}

#[test]
fn exponential_smoother_moves_in_equal_ratios() {
    let mut s = Smoother::new(Ramp::Exp, 100.0);
    s.set_target(1600.0, 48);
    let mut prev = 100.0_f32;
    for i in 0..48 {
        let v = s.tick();
        // Four octaves in 48 steps: a twelfth of an octave each
        assert!(((v / prev).log2() - 1.0 / 12.0).abs() < 1e-3, "step {i}: {prev} -> {v}");
        prev = v;
    }
    assert_eq!(s.value(), 1600.0);
    // No ratio reaches zero: the ramp falls back to equal steps
    s.set_target(0.0, 4);
    assert!((s.tick() - 1200.0).abs() < 0.5);
}

// ---- Zipper noise ----

/// A tone plays while knob `id` sweeps from `from` to `to` in 50 ms, moved once every `block`
/// samples as a host does. Returns the gain of the left channel against the same tone with the
/// knob at rest, read before the output stage's soft clip so a gain change is a plain ratio.
fn swept_gain(set: &[(u32, f32)], id: u32, from: f32, to: f32, block: usize) -> Vec<f32> {
    let sweep = (0.05 * SR) as usize;
    let total = 2 * sweep;
    let render = |moving: bool| -> Vec<f32> {
        let mut e = engine(set);
        e.dc_block = false;
        e.set_param(id, from);
        e.note_on(60, 1.0);
        run(&mut e, 4800, BLOCK);
        let (mut l, mut r) = (vec![0.0_f32; total], vec![0.0_f32; total]);
        let mut n = 0;
        while n < total {
            let len = block.min(total - n);
            if moving {
                let t = ((n + len) as f32 / sweep as f32).min(1.0);
                e.set_param(id, from + (to - from) * t);
            }
            e.process_block(&mut l[n..n + len], &mut r[n..n + len]);
            n += len;
        }
        l.iter().map(|v| v.atanh()).collect()
    };
    let (steady, moved) = (render(false), render(true));
    gain_track(&steady, &moved)
}

/// Zipper noise is the staircase a knob leaves when it only moves at block edges. The reference is
/// the same sweep with the knob moved every sample, which no host can better: stepped once per
/// 128-sample block, the gain may move at most 1.5 times as fast per sample (unsmoothed it moves
/// 128 times as fast, once per block). The 1e-4 covers the division noise of the gain reading.
fn assert_no_zipper(name: &str, set: &[(u32, f32)], id: u32, from: f32, to: f32) {
    let fine = swept_gain(set, id, from, to, 1);
    let coarse = swept_gain(set, id, from, to, BLOCK);
    let (fine_step, coarse_step) = (max_gain_step(&fine), max_gain_step(&coarse));
    let end = |g: &[f32]| g.iter().rev().copied().find(|v| v.is_finite()).unwrap_or(1.0);
    assert!(
        (end(&fine) - 1.0).abs() > 0.2,
        "{name}: the sweep changes the gain ({})",
        end(&fine)
    );
    assert!(
        (end(&fine) - end(&coarse)).abs() < 0.01 * end(&fine).abs(),
        "{name}: both sweeps end on the same gain: {} vs {}",
        end(&fine),
        end(&coarse)
    );
    assert!(
        coarse_step <= 1.5 * fine_step + 1e-4,
        "{name}: gain steps {coarse_step} per sample in blocks, {fine_step} moved every sample"
    );
}

#[test]
fn master_gain_sweep_has_no_zipper() {
    assert_no_zipper("master", &SINE_A, 0, 0.2, 1.0);
}

#[test]
fn osc_level_sweep_has_no_zipper() {
    assert_no_zipper("osc level", &SINE_A, 118, 0.2, 1.0);
}

#[test]
fn osc_pan_sweep_has_no_zipper() {
    assert_no_zipper("osc pan", &SINE_A, 117, -0.6, 0.6);
}

#[test]
fn mixer_main_level_sweep_has_no_zipper() {
    assert_no_zipper("mixer main", &SINE_A, 2344, -18.0, 0.0);
}

/// A filter coefficient that steps at a block edge leaves a kink in the output slope. The sub sine
/// runs through FILTER 1 while its cutoff sweeps 2 kHz -> 100 Hz in 50 ms; the reference again moves
/// the knob every sample, and the block-stepped sweep may bend at most 1.5 times as sharply.
#[test]
fn filter_cutoff_sweep_has_no_zipper() {
    let sweep = (0.05 * SR) as usize;
    let render = |block: usize| -> Vec<f32> {
        let mut e = engine(&SINE_SUB);
        for (id, v) in [(2305, 0.0), (180, 1.0), (182, 2000.0)] {
            e.set_param(id, v);
        }
        e.note_on(60, 1.0);
        run(&mut e, 4800, BLOCK);
        let total = 2 * sweep;
        let (mut l, mut r) = (vec![0.0_f32; total], vec![0.0_f32; total]);
        let mut n = 0;
        while n < total {
            let len = block.min(total - n);
            let t = ((n + len) as f32 / sweep as f32).min(1.0);
            e.set_param(182, 2000.0 * (100.0_f32 / 2000.0).powf(t));
            e.process_block(&mut l[n..n + len], &mut r[n..n + len]);
            n += len;
        }
        l
    };
    let (fine, coarse) = (render(1), render(BLOCK));
    assert!(peak(&fine) > 0.01, "the filtered tone sounds");
    let (fine_kink, coarse_kink) = (max_kink(&fine), max_kink(&coarse));
    assert!(
        coarse_kink <= 1.5 * fine_kink,
        "cutoff stepped in blocks bends the output by {coarse_kink}, moved every sample by {fine_kink}"
    );
}

/// FILTER 1's VAR (DB +/- of Low EQ 12: 4.8 dB from 0.5 to 0.6) and PAN (the left cutoff two octaves
/// down at full right) swept in host blocks bend the sub sine no more sharply than when moved every
/// sample, and a step glides along the knob ramp.
#[test]
fn filter_var_and_pan_sweeps_have_no_zipper() {
    for (kind, cutoff, id, from, to, slot) in [(53.0, 300.0, 185, 0.3, 0.8, 4), (92.0, 400.0, 188, 0.5, 1.0, 5)] {
        let setup = |e: &mut BassSynthEngine| {
            for (i, v) in [(2305, 0.0), (180, 1.0), (181, kind), (182, cutoff), (id, from)] {
                e.set_param(i, v);
            }
            e.note_on(60, 1.0);
            run(e, 4800, BLOCK);
        };
        let sweep = (0.05 * SR) as usize;
        let render = |block: usize| -> Vec<f32> {
            let mut e = engine(&SINE_SUB);
            setup(&mut e);
            let total = 2 * sweep;
            let (mut l, mut r) = (vec![0.0_f32; total], vec![0.0_f32; total]);
            let mut n = 0;
            while n < total {
                let len = block.min(total - n);
                let t = ((n + len) as f32 / sweep as f32).min(1.0);
                e.set_param(id, from + (to - from) * t);
                e.process_block(&mut l[n..n + len], &mut r[n..n + len]);
                n += len;
            }
            l
        };
        let (fine, coarse) = (render(1), render(BLOCK));
        assert!(peak(&fine) > 0.01, "param {id}: the filtered tone sounds");
        let (fine_kink, coarse_kink) = (max_kink(&fine), max_kink(&coarse));
        assert!(
            coarse_kink <= 1.5 * fine_kink,
            "param {id} stepped in blocks bends the output by {coarse_kink}, moved every sample by {fine_kink}"
        );
        let mut e = engine(&SINE_SUB);
        setup(&mut e);
        e.set_param(id, to);
        run(&mut e, BLOCK, BLOCK);
        let v = e.knobs[crate::KS_FILT + slot].value();
        let want = from + (to - from) * (BLOCK as f32 / (KNOB_SMOOTH_S * SR)).min(1.0);
        assert!(
            (v - want).abs() < 0.02 * (to - from),
            "param {id}: {v} after one block, the ramp is at {want}"
        );
    }
}

/// WARP amounts, DETUNE, BLEND and FINE move under a held note along the knob ramp instead of jumping
/// at the block edge where the host set them.
#[test]
fn warp_amounts_detune_blend_and_fine_glide_with_the_knob_ramp() {
    for (id, slot, from, to) in [
        (114, 3, 0.0, 1.0),
        (116, 4, 0.0, 1.0),
        (108, 5, 0.1, 0.9),
        (109, 6, 0.1, 0.9),
        (105, 7, -50.0, 50.0),
    ] {
        let mut e = engine(&[(id, from), (107, 3.0)]);
        e.note_on(60, 1.0);
        run(&mut e, 4800, BLOCK);
        e.set_param(id, to);
        run(&mut e, BLOCK, BLOCK);
        let k = &e.knobs[crate::KS_OSC + slot];
        let v = k.value();
        let done = (BLOCK as f32 / (KNOB_SMOOTH_S * SR)).min(1.0);
        let want = from + (to - from) * done;
        assert!(
            (v - want).abs() < 0.02 * (to - from).abs(),
            "param {id}: {v} after one block, the ramp is at {want}"
        );
        run(&mut e, 960, BLOCK);
        assert_eq!(e.knobs[crate::KS_OSC + slot].value(), to, "param {id} lands");
    }
}

/// A warp amount swept in host blocks bends the output no more sharply than the same sweep moved
/// every sample: no staircase at the block edges.
#[test]
fn warp_amount_sweep_has_no_zipper() {
    let sweep = (0.05 * SR) as usize;
    let render = |block: usize| -> Vec<f32> {
        let mut e = engine(&SINE_A);
        e.set_param(113, 2.0);
        e.set_param(114, 0.0);
        e.note_on(60, 1.0);
        run(&mut e, 4800, BLOCK);
        let total = 2 * sweep;
        let (mut l, mut r) = (vec![0.0_f32; total], vec![0.0_f32; total]);
        let mut n = 0;
        while n < total {
            let len = block.min(total - n);
            let t = ((n + len) as f32 / sweep as f32).min(1.0);
            e.set_param(114, 0.3 * t);
            e.process_block(&mut l[n..n + len], &mut r[n..n + len]);
            n += len;
        }
        l
    };
    let (fine, coarse) = (render(1), render(BLOCK));
    assert!(peak(&fine) > 0.01, "the tone sounds");
    let (fine_kink, coarse_kink) = (max_kink(&fine), max_kink(&coarse));
    assert!(
        coarse_kink <= 1.5 * fine_kink,
        "warp amount stepped in blocks bends the output by {coarse_kink}, moved every sample by {fine_kink}"
    );
}

// ---- Clicks ----

#[test]
fn a_zero_attack_note_on_does_not_click() {
    let mut e = engine(&SINE_A);
    e.set_param(200, 0.0);
    e.note_on(60, 1.0);
    let (out, _) = run(&mut e, 4800, BLOCK);
    let amp = peak(&out[2400..]);
    assert!(amp > 0.05, "the tone sounds: {amp}");
    let limit = click_limit(amp, w_of(hz(60.0)));
    let step = max_step(&across(&[0.0], &out[..480]));
    assert!(step <= limit, "note-on steps {step}, limit {limit}");
    // Still an immediate attack: full level inside the first 5 ms
    assert!(
        peak(&out[..240]) > 0.9 * amp,
        "attack is slowed: {} of {amp}",
        peak(&out[..240])
    );
}

#[test]
fn a_zero_release_note_off_does_not_click() {
    // Eight note lengths 23 samples apart walk the event across one cycle of the 262 Hz tone
    for k in 0..8 {
        let mut e = engine(&SINE_A);
        e.set_param(204, 0.0);
        e.note_on(60, 1.0);
        let (held, _) = run(&mut e, 9600 + 23 * k, BLOCK);
        let amp = peak(&held[4800..]);
        e.note_off(60);
        let (tail, _) = run(&mut e, 960, BLOCK);
        let limit = click_limit(amp, w_of(hz(60.0)));
        let step = max_step(&across(&held, &tail));
        assert!(step <= limit, "trial {k}: note-off steps {step}, limit {limit}");
        // The release is still immediate: 10 ms on, all that is left is the DC servo easing back from
        // the start and end of the tone (at most 1.5 Hz / 262 Hz of its amplitude, under -40 dB)
        assert!(
            peak(&tail[480..]) < 0.01 * amp.max(0.05),
            "trial {k}: sounds on after the release"
        );
        assert_eq!(e.active_voice_count(), 0, "trial {k}: the voice ended");
    }
}

#[test]
fn a_sustain_jump_does_not_click() {
    for k in 0..8 {
        // Zero hold and decay: the envelope falls from full level to the sustain in one sample,
        // 5 ms and up after the note starts
        let mut e = engine(&SINE_A);
        for (id, v) in [(200, 5.0 + 0.5 * k as f32), (201, 0.0), (202, 0.0), (203, 0.3)] {
            e.set_param(id, v);
        }
        e.note_on(60, 1.0);
        let (out, _) = run(&mut e, 4800, BLOCK);
        let amp = peak(&out);
        let limit = click_limit(amp, w_of(hz(60.0)));
        let step = max_step(&out);
        assert!(step <= limit, "trial {k}: decay to sustain steps {step}, limit {limit}");
        assert!(
            peak(&out[2400..]) < 0.2 * amp,
            "trial {k}: the level fell to the sustain"
        );
    }
    for k in 0..8 {
        // The SUSTAIN knob itself, turned down in one move under a note held at its sustain: the Init
        // decay (1 s) would still be running and only part of the move would show by the end
        let mut e = engine(&SINE_A);
        e.set_param(202, 0.0);
        e.note_on(60, 1.0);
        let (held, _) = run(&mut e, 9600 + 23 * k, BLOCK);
        let amp = peak(&held[4800..]);
        e.set_param(203, 0.2);
        let (after, _) = run(&mut e, 2400, BLOCK);
        let step = max_step(&across(&held, &after));
        let limit = click_limit(amp, w_of(hz(60.0)));
        assert!(step <= limit, "trial {k}: sustain knob steps {step}, limit {limit}");
        assert!(peak(&after[1200..]) < 0.1 * amp, "trial {k}: the knob took effect");
    }
}

#[test]
fn a_voice_steal_at_full_polyphony_does_not_click() {
    let voice_amp = {
        let mut e = engine(&SINE_SUB);
        e.note_on(60, 1.0);
        peak(&run(&mut e, 9600, BLOCK).0[4800..])
    };
    assert!(voice_amp > 0.05, "the sub sounds: {voice_amp}");
    // The three sub sines sit an octave under C3, G3 and C4
    let w = w_of(hz(36.0)) + w_of(hz(43.0)) + w_of(hz(48.0));
    let limit = click_limit(voice_amp, w);
    for k in 0..8 {
        let mut e = engine(&SINE_SUB);
        e.set_param(2401, 2.0);
        e.note_on(48, 1.0);
        e.note_on(55, 1.0);
        let (held, _) = run(&mut e, 9600 + 91 * k, BLOCK);
        e.note_on(60, 1.0);
        assert_eq!(e.active_voice_count(), 2, "trial {k}: the steal keeps POLY voices");
        let (after, _) = run(&mut e, 9600, BLOCK);
        let step = max_step(&across(&held, &after));
        assert!(step <= limit, "trial {k}: steal steps {step}, limit {limit}");
        // Once the steal fade is over the oldest note is gone and the new one sounds in full
        let settled = &after[(4.0 * STEAL_FADE_S * SR) as usize..];
        let (gone, new) = (tone_amp(settled, hz(36.0), SR), tone_amp(settled, hz(48.0), SR));
        assert!(
            gone < 0.1 * voice_amp,
            "trial {k}: the stolen note still sounds ({gone})"
        );
        assert!(new > 0.5 * voice_amp, "trial {k}: the new note is missing ({new})");
    }
}

/// MONO with Voice Steal Retrigger on ENV 1: a retrigger under a held note restarts the amp from START
/// while the sound it replaces fades out, as a stolen poly voice does. Nothing in the 10 ms after it
/// moves faster than the held sine.
#[test]
fn a_mono_retrigger_from_start_does_not_click() {
    use crate::envelope::{extra_id, X_STEAL};
    for k in 0..8 {
        let mut e = engine(&SINE_A);
        for (id, v) in [(2, 1.0), (200, 50.0), (extra_id(0, X_STEAL), 1.0)] {
            e.set_param(id, v);
        }
        e.note_on(45, 1.0);
        let (held, _) = run(&mut e, 9600 + 91 * k, BLOCK);
        let tone = max_step(&held[4800..]);
        assert!(peak(&held[4800..]) > 0.05, "trial {k}: the sine sounds");
        e.note_on(45, 1.0);
        let (after, _) = run(&mut e, (0.010 * SR) as usize, BLOCK);
        let step = max_step(&across(&held, &after));
        assert!(step <= tone, "trial {k}: retrigger steps {step}, held sine {tone}");
        let lvl = e.voices[0].envs[0].value;
        assert!(lvl < 0.5, "trial {k}: ENV 1 restarted from START, at {lvl}");
    }
}

#[test]
fn a_preset_switch_under_a_held_note_does_not_click() {
    for k in 0..8 {
        let mut e = engine(&SINE_SUB);
        e.note_on(60, 1.0);
        let (held, _) = run(&mut e, 9600 + 46 * k, BLOCK);
        let amp = peak(&held[4800..]);
        e.apply_preset(1);
        let (after, _) = run(&mut e, 2400, BLOCK);
        let step = max_step(&across(&held, &after));
        let limit = click_limit(amp, w_of(hz(48.0)));
        assert!(step <= limit, "trial {k}: preset switch steps {step}, limit {limit}");
        // The old sound is a short fade, not a hang-over: gone (-60 dB) two fade times on
        let fade = (SWITCH_FADE_S * SR) as usize;
        assert!(
            peak(&after[2 * fade..]) < 1e-3 * amp.max(0.05),
            "trial {k}: the old preset sounds on"
        );
        assert_eq!(e.active_voice_count(), 0);
    }
}

// ---- DC ----

/// -50 dBFS: it costs 0.03 dB of headroom. The servo has had its second to settle before the two seconds measured.
const DC_LIMIT: f32 = 3.2e-3;

/// The sub's Pulse shape is lopsided by design. The servo removes the offset it leaves, and the
/// offset is there without it, so the test would notice the servo going missing. The mean is taken
/// over whole cycles of the sub: a part cycle left over would read as up to 4 % of the pulse's DC.
#[test]
fn an_asymmetric_source_is_centred_by_the_dc_servo() {
    let period = SR / (0.5 * hz(48.0));
    let cycles = ((2.0 * SR / period).floor() * period).round() as usize;
    let render = |servo: bool| -> f32 {
        let mut e = engine(&SINE_SUB);
        e.set_param(161, 4.0);
        e.dc_block = servo;
        e.note_on(48, 1.0);
        let (l, _) = run(&mut e, 4 * SR as usize, BLOCK);
        let from = 2 * SR as usize;
        dc(&l[from..from + cycles])
    };
    let (bare, centred) = (render(false), render(true));
    assert!(bare.abs() > DC_LIMIT, "the pulse carries DC: {bare}");
    assert!(centred.abs() < 0.1 * DC_LIMIT, "DC left with the servo: {centred}");
}

/// The servo must not thin the bass: a 20.6 Hz sub sine (E0) keeps its level within 0.03 dB (the
/// loop gain there is 0.18 %, 0.016 dB) and its peak within 0.05 dB.
#[test]
fn the_dc_servo_leaves_the_lowest_bass_alone() {
    let render = |servo: bool| -> Vec<f32> {
        let mut e = engine(&SINE_SUB);
        e.dc_block = servo;
        e.note_on(28, 1.0);
        let (l, _) = run(&mut e, 4 * SR as usize, BLOCK);
        l[3 * SR as usize..].to_vec()
    };
    let (bare, served) = (render(false), render(true));
    assert!(rms(&bare) > 0.05, "the sub sounds: {}", rms(&bare));
    let d_rms = db(rms(&served)) - db(rms(&bare));
    let d_peak = db(peak(&served)) - db(peak(&bare));
    assert!(d_rms.abs() < 0.03, "20 Hz level moved {d_rms} dB");
    assert!(d_peak.abs() < 0.05, "20 Hz peak moved {d_peak} dB");
    assert!(dc(&served).abs() < DC_LIMIT);
}

// ---- Steady state ----

/// A knob that is moved and put back leaves no trace once its ramp is over: the smoothers come to
/// rest on the set value itself, so a settled sound is the unsmoothed one, sample for sample (1e-5
/// allows for the rounding of the stages the ramp passed through).
#[test]
fn a_knob_moved_and_put_back_leaves_the_sound_unchanged() {
    let settle = 4 * (KNOB_SMOOTH_S * SR) as usize;
    for (id, away) in [(0, 0.3), (118, 0.2), (117, 0.7), (2344, -12.0), (203, 0.4)] {
        let render = |touch: bool| -> Vec<f32> {
            let mut e = engine(&SINE_A);
            e.dc_block = false;
            let home = e.get_param(id);
            e.note_on(48, 1.0);
            run(&mut e, 4800, BLOCK);
            if touch {
                e.set_param(id, away);
            }
            run(&mut e, settle, BLOCK);
            e.set_param(id, home);
            run(&mut e, settle, BLOCK);
            run(&mut e, 4800, BLOCK).0
        };
        let (plain, touched) = (render(false), render(true));
        assert!(peak(&plain) > 0.05, "param {id}: the tone sounds");
        let diff = plain
            .iter()
            .zip(&touched)
            .fold(0.0_f32, |m, (a, b)| m.max((a - b).abs()));
        assert!(
            diff < 1e-5,
            "param {id}: moved and restored, the output differs by {diff}"
        );
    }
}

/// With the servo off the output stage is the bare soft clip it was before the servo existed, so
/// servo on against servo off is the level change the servo brings to a preset. A held note keeps
/// its level within 0.05 dB (half the tightest margin of the bank's loudness match).
#[test]
fn the_dc_servo_keeps_the_level_of_the_first_presets() {
    let mut errs = Vec::new();
    for idx in 0..NUM_PRESETS.min(8) {
        let render = |servo: bool| -> f32 {
            let mut e = BassSynthEngine::new(SR);
            e.apply_preset(idx);
            e.dc_block = servo;
            e.note_on(36, 0.8);
            let (l, _) = run(&mut e, 2 * SR as usize, BLOCK);
            l.chunks(4800).map(rms).fold(0.0, f32::max)
        };
        let (bare, served) = (render(false), render(true));
        let d = db(served) - db(bare);
        if !(d.abs() < 0.05) {
            errs.push(format!(
                "{} ({idx}): level moved {d:.3} dB",
                load_preset(idx).map_or("", |p| p.name)
            ));
        }
    }
    assert!(errs.is_empty(), "{}", errs.join("\n"));
}
