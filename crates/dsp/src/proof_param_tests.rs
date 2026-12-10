//! Every parameter of the table changes the sound, every matrix destination responds, and no
//! parameter value or patch makes the output non-finite or louder than full scale.

use crate::matrix::dest_kind;
use crate::midi_map::{MidiAction, MidiMap};
use crate::modulation::{is_mod_dest, mod_slot_field, mod_slot_param_id, LFO_BUS_PARAM_BASE};
use crate::param_meta::{param_table, Kind, ParamMeta};
use crate::proof_rig::*;
use crate::BassSynthEngine;
use std::collections::HashMap;

const AUDIBLE: f32 = 1e-5;
const FULL_SCALE: f32 = 1.0001;

/// Parameters that are not expected to change the sound: they must hold their value instead.
fn state_only(id: u32) -> Option<&'static str> {
    Some(match id {
        422 => "freezes the analyzer display",
        407 => "smoothing of the analyzer curve the auto-EQ actions read; no audio passes through it",
        4601 => "END of ENV 1: the amp release always runs to zero (manual p.186); END acts on ENV 2-4",
        421 => "band budget of the auto-EQ action",
        1700..=1779 if (id - 1700) % 8 == 7 => "zoom of the S&H display",
        2200..=2235 if (id - 2200) % 12 >= 10 => "which pack item the host loaded into the oscillator",
        9 | 1501 | 1502 | 1503 | 1600..=1664 => {
            "read only when a patch from before the arp and clip rework is imported"
        }
        _ => return None,
    })
}

/// LFO point busses keep no value of their own: they exist as matrix destinations only.
fn is_lfo_bus(id: u32) -> bool {
    (LFO_BUS_PARAM_BASE..LFO_BUS_PARAM_BASE + 80).contains(&id)
}

/// Float parameters that are not knobs a row could move.
fn not_a_knob(id: u32) -> Option<&'static str> {
    Some(match id {
        _ if slot_of(id).is_some() => "field of a matrix row",
        1 => "tempo",
        1800 | 1801 | 1512 => "controller position, available as a source",
        1200..=1359 => "drawn LFO point; the point busses are its destinations",
        1700..=1779 if (id - 1700) % 8 == 2 => "loopback marker of the drawn LFO shape; it snaps to a drawn point",
        0 => {
            "id 0 is the matrix row's empty destination; MAIN and DIRECT level (2344, 2345) are the output destinations"
        }
        1600..=1663 => "legacy step velocity",
        2178 | 2184..=2186 => {
            "reshapes the CONVOLVE impulse, which is prepared off the audio thread and swapped in with a crossfade"
        }
        _ => return None,
    })
}

fn slot_of(id: u32) -> Option<usize> {
    match id {
        800..=1055 | 3000..=3255 => Some(mod_slot_field(id).0),
        1820..=1851 => Some((id - 1820) as usize),
        3256..=3287 => Some(32 + (id - 3256) as usize),
        2360..=2391 => Some((id - 2360) as usize),
        3288..=3319 => Some(32 + (id - 3288) as usize),
        _ => None,
    }
}

/// FX parameters the full rig leaves inaudible, with the state that brings each into play: the
/// delay's repeats inside the rendered window and its right side unlinked (synced for its division),
/// a module processing highs only for the splitter crossover, a mid band with gain for its frequency
/// and Q, the reverb, compressor and multiband modes whose controls these are, a sidechain unit in TRIGGER mode on OSC A for its threshold and smoothing, and the
/// utility's sidechain on its WIDTH target, the one setting that differs from its gain targets;
/// the convolver on the plate for its impulse menu (both ends of which are other impulses) and
/// synced for its pre-delay division.
fn fx_setup(id: u32) -> Vec<(u32, f32)> {
    use crate::sidechain::*;
    match id {
        284 | 285 | 2090 => vec![(284, 40.0), (2087, 0.0)],
        2093 => vec![(284, 40.0), (2087, 0.0), (2091, 1.0)],
        1431 => vec![(1420, 1.0)],
        1474 | 1475 => vec![(1473, 9.0)],
        2114 => vec![(2113, 1.0)],
        1813..=1815 => {
            let o = id - 1813;
            vec![(102 + 20 * o, (WT_CONTENT_BANK + o) as f32), (106 + 20 * o, 0.3)]
        }
        // Warp Var softens Sync: the oscillator plays hard sync to start from
        1816..=1818 => {
            let o = id - 1816;
            vec![(100 + 20 * o, 1.0), (113 + 20 * o, 1.0), (114 + 20 * o, 0.3214)]
        }
        2168 => vec![(2167, 1.0)],
        2171..=2173 => vec![(2170, 1.0)],
        2177 => vec![(2177, 2.0)],
        2183 => vec![(2182, 1.0)],
        crate::multisample::PARAM_BASE..=crate::multisample::PARAM_END
            if (id - crate::multisample::PARAM_BASE) % crate::multisample::PARAM_STRIDE == 3 =>
        {
            vec![(id - 1, 1.0)]
        }
        crate::sample_play::PARAM_BASE..=crate::sample_play::PARAM_END => {
            use crate::sample_play::*;
            let (o, k) = param_slot(id).unwrap_or((0, 0));
            let b = PARAM_BASE + PARAM_STRIDE * o as u32;
            match k {
                // LINK keeps the loop's length while the loop start moves: a row moves it
                K_LINK => {
                    let s = mod_slot_param_id(31, 0);
                    vec![(s, macro_src(0) as f32), (s + 1, (2203 + 12 * o) as f32), (s + 2, 0.5)]
                }
                K_LEN_BEATS => vec![(b + K_LEN_TO_BPM, 1.0)],
                K_DENSITY_DIV => vec![(b + K_DENSITY_MODE, DENSITY_SYNC as f32)],
                K_DENSITY_GRAINS => vec![(b + K_DENSITY_MODE, DENSITY_GRAINS as f32)],
                K_LENGTH_DIV => vec![(b + K_LENGTH_MODE, LENGTH_SYNC as f32)],
                K_LENGTH_PCT => vec![(b + K_LENGTH_MODE, LENGTH_PERCENT as f32)],
                _ => Vec::new(),
            }
        }
        SC_ID_BASE..=2807 => {
            let (unit, field) = (
                ((id - SC_ID_BASE) as usize) / SC_STRIDE,
                ((id - SC_ID_BASE) as usize) % SC_STRIDE,
            );
            let b = SC_ID_BASE + (unit * SC_STRIDE) as u32;
            let f = |k: usize| b + k as u32;
            match field {
                F_SMOOTH | F_THRESH => vec![
                    (f(F_MODE), MODE_TRIGGER as f32),
                    (f(F_SRC), SRC_OSC_A as f32),
                    (f(F_TARGET), TARGET_LEVEL as f32),
                    (f(F_AMOUNT), 1.0),
                ],
                F_TARGET if unit == crate::fx::M_UTIL as usize => vec![
                    (f(F_MODE), MODE_FOLLOW as f32),
                    (f(F_SRC), SRC_OSC_A as f32),
                    (f(F_AMOUNT), 1.0),
                    (f(F_TARGET), TARGET_PARAM as f32),
                ],
                _ => Vec::new(),
            }
        }
        crate::osc_opts::OPT_BASE..=crate::osc_opts::OPT_END => osc_opt_setup(id),
        _ => Vec::new(),
    }
}

/// The oscillator options act only in the setting they belong to: a warp slot on FM for its source
/// and FM law, mono retriggers for phase legato, an untracked pitch with the bend up for bend
/// tracking (heard in the sample rigs), and distinct semitones for the pitch modes and ratio.
fn osc_opt_setup(id: u32) -> Vec<(u32, f32)> {
    use crate::osc_opts::*;
    let (o, k) = ((id - OPT_BASE) / OPT_STRIDE, (id - OPT_BASE) % OPT_STRIDE);
    let b = 100 + 20 * o;
    let opt = |k: u32| OPT_BASE + OPT_STRIDE * o + k;
    let ratio_mode = (opt(K_PITCH_MODE), PITCH_RATIO as f32);
    match k {
        K_SRC1 | K_FM1 => vec![(b + 13, 11.0), (b + 14, 1.0)],
        K_SRC2 | K_FM2 => vec![(b + 15, 11.0), (b + 16, 1.0)],
        K_PHASE_LEGATO => vec![(2, 1.0), (18, 0.0)],
        K_BEND_TRACK => vec![(opt(K_PITCH_TRACK), 0.0), (4, 2.0)],
        K_PITCH_MODE => vec![(b + 4, 7.0)],
        K_RATIO_SRC => vec![ratio_mode, (104, 3.0), (124, 5.0), (144, 9.0)],
        K_RATIO => vec![ratio_mode],
        _ => Vec::new(),
    }
}

/// Extra samples the delay parameters need: their echoes land up to 900 ms after the note.
fn fx_hold(id: u32) -> usize {
    match id {
        284 | 285 | 2090 | 2093 => 48_000,
        _ => 0,
    }
}

/// Bank of OSC A's content slot; B and C follow.
const WT_CONTENT_BANK: u32 = crate::wavetable::NUM_WT_BANKS as u32 + 1;

/// WT POS smoothing only acts on a table kept at its own frame count: the oscillator plays two
/// frames (a sine, then its third harmonic) between which its WT POS sits.
fn load_two_frame_table(e: &mut BassSynthEngine, osc: usize) {
    use crate::wavetable::{SizedTable, SIZED_OK, WT_MORPH_NONE};
    const CYCLE: usize = 2048;
    let pcm: Vec<f32> = (0..2 * CYCLE)
        .map(|i| {
            let x = std::f32::consts::TAU * (i % CYCLE) as f32 / CYCLE as f32;
            if i < CYCLE {
                x.sin()
            } else {
                (3.0 * x).sin()
            }
        })
        .collect();
    let t = SizedTable::build(&pcm, 2, CYCLE, WT_MORPH_NONE).unwrap();
    assert_eq!(e.wt_lib.set_user_sized(1 + osc, &t), SIZED_OK);
}

/// A row parameter is probed on a live row: Macro 1 onto OSC A level, scaled by Macro 2.
fn arm(e: &mut BassSynthEngine, id: u32) {
    if (1813..=1815).contains(&id) {
        load_two_frame_table(e, (id - 1813) as usize);
    }
    set_all(e, &fx_setup(id));
    if let Some(s) = slot_of(id) {
        row(e, s, macro_src(0), 118, 0.5, false);
        e.set_param(mod_slot_param_id(s, 5), macro_src(1) as f32);
    }
}

fn ends(m: &ParamMeta) -> [f32; 2] {
    match m.id {
        1940..=1999 | 7000..=7963 => [0.0, clip_note(52)],
        5100..=5163 => [0.0, crate::arp::PatNote::new(0, 1, 2, false).pack()],
        // MACRO 1 to the top from the clip's start; the rig's macro 1 sits at 0.3
        5400..=5463 => [0.0, crate::clip::LanePoint::new(0, 0, 127).pack()],
        // Both ends are "no loopback": point 2 of the rig's drawn shape is a real one
        3720..=3759 if (m.id - 3720) % 4 == 3 => [0.0, 2.0],
        _ => [m.min, m.max],
    }
}

fn unstable(out: &[f32]) -> Option<String> {
    if let Some(i) = out.iter().position(|v| !v.is_finite()) {
        return Some(format!("not finite at sample {}", i / 2));
    }
    let p = peak(out);
    (p > FULL_SCALE).then(|| format!("peak {p}"))
}

/// Largest output change the parameter makes and the rig that showed it (`VARIANTS.len()` if none).
/// In the base rig both ends of the range are rendered and checked for stability.
fn probe_param(m: &ParamMeta, cache: &mut HashMap<usize, Vec<f32>>, lines: &mut Vec<String>) -> (f32, usize) {
    let hold = hold_for(m.id).max(fx_hold(m.id));
    let plain = slot_of(m.id).is_none() && hold == 0 && fx_setup(m.id).is_empty();
    let mut best = 0.0_f32;
    let home = home_variant(m.id);
    let order = core::iter::once(0)
        .chain(home)
        .chain((1..VARIANTS.len()).filter(|&v| Some(v) != home));
    for v in order {
        let base = if plain {
            cache.entry(v).or_insert_with(|| perform(&mut build(v), 0)).clone()
        } else {
            let mut e = build(v);
            arm(&mut e, m.id);
            perform(&mut e, hold)
        };
        for end in ends(m) {
            let mut e = build(v);
            arm(&mut e, m.id);
            let cur = e.get_param(m.id);
            if (end - cur).abs() <= 1e-6 * (m.max - m.min).abs().max(1.0) {
                continue;
            }
            e.set_param(m.id, end);
            let out = perform(&mut e, hold);
            if v == 0 {
                if let Some(why) = unstable(&out) {
                    lines.push(format!("UNSTABLE|{}|{}|at {end}|{why}", m.id, m.name));
                }
            }
            best = best.max(max_diff(&base, &out));
            if v > 0 && best > AUDIBLE {
                break;
            }
        }
        if best > AUDIBLE {
            return (best, v);
        }
    }
    (best, VARIANTS.len())
}

/// One test per part, so a long sweep spreads over CI shards; together they cover the whole pick.
macro_rules! split {
    ($run:ident, $label:expr, $pick:expr; $($name:ident),+) => {
        split!(@go $run, $label, $pick, 0usize, [$($name),+], [$($name),+]);
    };
    (@go $run:ident, $label:expr, $pick:expr, $i:expr, [$name:ident $(, $rest:ident)*], [$($all:ident),+]) => {
        #[test]
        fn $name() {
            $run($label, $pick, $i, [$(stringify!($all)),+].len());
        }
        split!(@go $run, $label, $pick, $i + 1, [$($rest),*], [$($all),+]);
    };
    (@go $run:ident, $label:expr, $pick:expr, $i:expr, [], [$($all:ident),+]) => {};
}

/// Part `part` of `parts`: every `parts`-th picked parameter, so the parts together cover the pick
/// and run as separate tests across CI shards.
fn run_params(label: &str, pick: impl Fn(u32) -> bool, part: usize, parts: usize) {
    let table = param_table();
    let mut cache = HashMap::new();
    let mut lines = Vec::new();
    let mut n = 0;
    let picked = table
        .iter()
        .filter(|m| pick(m.id) && state_only(m.id).is_none() && !is_lfo_bus(m.id));
    for m in picked.skip(part).step_by(parts) {
        n += 1;
        let (diff, _) = probe_param(m, &mut cache, &mut lines);
        if diff <= AUDIBLE {
            lines.push(format!(
                "DEAD|{}|{}|{:?}|{}..{}|largest output change {diff:e} over {} rigs",
                m.id,
                m.name,
                m.kind,
                m.min,
                m.max,
                VARIANTS.len()
            ));
        }
    }
    assert!(n > 0, "{label}: no parameters picked");
    assert!(
        lines.is_empty(),
        "{label}: {} lines for {n} parameters (DEAD: min to max never changes the output; UNSTABLE: the value breaks it)\n{}",
        lines.len(),
        lines.join("\n")
    );
}

split!(run_params, "ids 0..399", |id| id < 400; a1_voice_parameters_change_the_sound_1_of_2, a1_voice_parameters_change_the_sound_2_of_2);

split!(run_params, "ids 400..799", |id| (400..800).contains(&id); a2_eq_parameters_change_the_sound_1_of_2, a2_eq_parameters_change_the_sound_2_of_2);

split!(run_params, "matrix rows", |id| slot_of(id).is_some(); a3_matrix_row_parameters_change_the_sound_1_of_2, a3_matrix_row_parameters_change_the_sound_2_of_2);

split!(run_params, "ids 800..1999", |id| (800..2000).contains(&id) && slot_of(id).is_none(); a4_lfo_fx_arp_and_clip_parameters_change_the_sound_1_of_4, a4_lfo_fx_arp_and_clip_parameters_change_the_sound_2_of_4, a4_lfo_fx_arp_and_clip_parameters_change_the_sound_3_of_4, a4_lfo_fx_arp_and_clip_parameters_change_the_sound_4_of_4);

#[test]
fn a5_rack_parameters_change_the_sound() {
    run_params("ids 2000..2199", |id| (2000..2200).contains(&id), 0, 1);
}

split!(run_params, "ids 2200..2599", |id| {
        (2200..2600).contains(&id) && slot_of(id).is_none()
    }; a6_oscillator_extras_and_mixer_parameters_change_the_sound_1_of_2, a6_oscillator_extras_and_mixer_parameters_change_the_sound_2_of_2);

split!(run_params, "ids 2600..2999", |id| (2600..3000).contains(&id); a7_sidechain_parameters_change_the_sound_1_of_5, a7_sidechain_parameters_change_the_sound_2_of_5, a7_sidechain_parameters_change_the_sound_3_of_5, a7_sidechain_parameters_change_the_sound_4_of_5, a7_sidechain_parameters_change_the_sound_5_of_5);

split!(run_params, "ids 3000 and up", |id| id >= 3000 && slot_of(id).is_none(); a8_late_parameters_change_the_sound_1_of_8, a8_late_parameters_change_the_sound_2_of_8, a8_late_parameters_change_the_sound_3_of_8, a8_late_parameters_change_the_sound_4_of_8, a8_late_parameters_change_the_sound_5_of_8, a8_late_parameters_change_the_sound_6_of_8, a8_late_parameters_change_the_sound_7_of_8, a8_late_parameters_change_the_sound_8_of_8);

#[test]
fn a9_display_and_legacy_parameters_hold_their_value() {
    let mut lines = Vec::new();
    let mut n = 0;
    for m in &param_table() {
        let Some(why) = state_only(m.id) else {
            continue;
        };
        n += 1;
        let mut e = fresh();
        for want in [m.max, m.min] {
            e.set_param(m.id, want);
            let got = e.get_param(m.id);
            if (got - want).abs() > 1e-4 * (m.max - m.min).abs().max(1.0) {
                lines.push(format!("LOST|{}|{}|set {want}|read {got}|{why}", m.id, m.name));
            }
        }
    }
    assert!(n > 0);
    assert!(
        lines.is_empty(),
        "{} of {n} do not hold their value\n{}",
        lines.len(),
        lines.join("\n")
    );
}

#[test]
fn a10_every_parameter_can_be_midi_learned_and_follows_its_cc() {
    let mut lines = Vec::new();
    for m in &param_table() {
        let mut map = MidiMap::new();
        let mut out = Vec::new();
        map.start_learn(m.id);
        map.handle(&[0xB0, 20, 127], false, &mut out);
        map.handle(&[0xB0, 20, 0], false, &mut out);
        let vals: Vec<f32> = out
            .iter()
            .filter_map(|a| match a {
                MidiAction::Param { id, value } if *id == m.id => Some(*value),
                _ => None,
            })
            .collect();
        let tol = 1e-3 * (m.max - m.min).abs().max(1e-6);
        if vals.len() != 2 || (vals[0] - m.max).abs() > tol || (vals[1] - m.min).abs() > tol {
            lines.push(format!(
                "LEARN|{}|{}|range {}..{}|cc 127 and 0 gave {vals:?}",
                m.id, m.name, m.min, m.max
            ));
        }
    }
    assert!(lines.is_empty(), "{} parameters\n{}", lines.len(), lines.join("\n"));
}

/// A bus destination moves a drawn point, so the LFO plays its graph with point 2 on that bus.
fn arm_dest(e: &mut BassSynthEngine, id: u32) {
    set_all(e, &fx_setup(id));
    if is_lfo_bus(id) {
        let l = (id - LFO_BUS_PARAM_BASE) / 8;
        let bus = (id - LFO_BUS_PARAM_BASE) % 8 + 1;
        e.set_param(1780 + l, 1.0);
        e.params.lfo_params[l as usize].graph.bus[1] = (bus << 4) as u16;
    }
}

/// An envelope DELAY from mid travel (1 s) to its top (2 s) only shows once the note is held past 2 s.
/// The arp at mid RATE Hz (2.2 Hz) plays its second step after the default window, so a slower rate
/// only shows once the keys are held past it.
fn dest_hold(id: u32) -> usize {
    match id {
        205 | 215 | 225 | 295 => 96_000,
        1903 => 48_000,
        _ => crate::proof_rig::ms_hold(id),
    }
}

/// Multisample stage times sit at mid travel of their taper (1 s), so a longer time still shows within the hold.
fn dest_mid(m: &ParamMeta) -> f32 {
    if crate::proof_rig::ms_time_at_taper_mid(m.id) {
        crate::param_meta::from_norm(m, 0.5)
    } else {
        mid_value(m)
    }
}

/// Output change of a full-depth row from a constant source, up and down, in the first rig that responds.
fn probe_dest(m: &ParamMeta, lines: &mut Vec<String>) -> (f32, f32) {
    let continuous = dest_kind(m.id) == 1 && !is_lfo_bus(m.id);
    let (mut up, mut down) = (0.0_f32, 0.0_f32);
    for v in 0..VARIANTS.len() {
        let mut run = |amount: f32| -> Vec<f32> {
            let mut e = build(v);
            arm_dest(&mut e, m.id);
            if continuous {
                e.set_param(m.id, dest_mid(m));
            }
            row(&mut e, RIG_ROWS + 2, SRC_FIXED, m.id, amount, false);
            let dest = e.get_param(mod_slot_param_id(RIG_ROWS + 2, 1));
            if dest != m.id as f32 && amount == 0.0 && v == 0 {
                lines.push(format!("REJECTED|{}|{}|row destination reads {dest}", m.id, m.name));
            }
            let out = perform(&mut e, dest_hold(m.id).max(fx_hold(m.id)));
            if let Some(why) = unstable(&out) {
                lines.push(format!(
                    "UNSTABLE|{}|{}|amount {amount} in rig '{}'|{why}",
                    m.id, m.name, VARIANTS[v]
                ));
            }
            out
        };
        let zero = run(0.0);
        up = up.max(max_diff(&zero, &run(1.0)));
        down = down.max(max_diff(&zero, &run(-1.0)));
        let done = if continuous {
            up > AUDIBLE && down > AUDIBLE
        } else {
            up > AUDIBLE || down > AUDIBLE
        };
        if done {
            break;
        }
    }
    (up, down)
}

fn run_dests(label: &str, pick: impl Fn(u32) -> bool, part: usize, parts: usize) {
    let mut lines = Vec::new();
    let mut n = 0;
    let table = param_table();
    let picked = table.iter().filter(|m| pick(m.id) && is_mod_dest(m.id));
    for m in picked.skip(part).step_by(parts) {
        n += 1;
        let (up, down) = probe_dest(m, &mut lines);
        let continuous = dest_kind(m.id) == 1 && !is_lfo_bus(m.id);
        let tag = match (up > AUDIBLE, down > AUDIBLE) {
            (false, false) => "DEAD",
            (true, true) => continue,
            _ if continuous => "ONE-SIDED",
            _ => continue,
        };
        lines.push(format!(
            "{tag}|{}|{}|knob at {}|output change +100%: {up:e}, -100%: {down:e}",
            m.id,
            m.name,
            if continuous { dest_mid(m) } else { m.default }
        ));
    }
    assert!(n > 0, "{label}: no destinations picked");
    assert!(
        lines.is_empty(),
        "{label}: {} lines for {n} destinations (DEAD: accepted but a full row changes nothing; ONE-SIDED: only one polarity moves it from mid range)\n{}",
        lines.len(),
        lines.join("\n")
    );
}

#[test]
fn b1_voice_destinations_respond() {
    run_dests("ids 0..399", |id| id < 400, 0, 1);
}

split!(run_dests, "ids 400..799", |id| (400..800).contains(&id); b2_eq_destinations_respond_1_of_2, b2_eq_destinations_respond_2_of_2);

split!(run_dests, "ids 800..1999", |id| (800..2000).contains(&id); b3_lfo_fx_and_arp_destinations_respond_1_of_2, b3_lfo_fx_and_arp_destinations_respond_2_of_2);

split!(run_dests, "ids 2000..2599", |id| (2000..2600).contains(&id); b4_rack_destinations_respond_1_of_3, b4_rack_destinations_respond_2_of_3, b4_rack_destinations_respond_3_of_3);

split!(run_dests, "ids 2600..2999", |id| (2600..3000).contains(&id); b5_sidechain_destinations_respond_1_of_6, b5_sidechain_destinations_respond_2_of_6, b5_sidechain_destinations_respond_3_of_6, b5_sidechain_destinations_respond_4_of_6, b5_sidechain_destinations_respond_5_of_6, b5_sidechain_destinations_respond_6_of_6);

split!(run_dests, "ids 3000 and up", |id| id >= 3000; b6_late_and_lfo_bus_destinations_respond_1_of_8, b6_late_and_lfo_bus_destinations_respond_2_of_8, b6_late_and_lfo_bus_destinations_respond_3_of_8, b6_late_and_lfo_bus_destinations_respond_4_of_8, b6_late_and_lfo_bus_destinations_respond_5_of_8, b6_late_and_lfo_bus_destinations_respond_6_of_8, b6_late_and_lfo_bus_destinations_respond_7_of_8, b6_late_and_lfo_bus_destinations_respond_8_of_8);

#[test]
fn b7_every_table_destination_is_accepted_and_nothing_else_is() {
    let mut lines = Vec::new();
    let mut e = fresh();
    for m in &param_table() {
        row(&mut e, 0, SRC_FIXED, m.id, 0.5, false);
        let stored = e.get_param(mod_slot_param_id(0, 1));
        let accepted = stored == m.id as f32 && m.id != 0;
        if accepted != is_mod_dest(m.id) {
            lines.push(format!(
                "MISMATCH|{}|{}|is_mod_dest {}|row stores {stored}",
                m.id,
                m.name,
                is_mod_dest(m.id)
            ));
        }
    }
    assert!(lines.is_empty(), "{}", lines.join("\n"));
}

#[test]
fn b8_every_continuous_knob_is_a_destination() {
    let mut lines = Vec::new();
    for m in &param_table() {
        if m.kind == Kind::Float && !is_mod_dest(m.id) && not_a_knob(m.id).is_none() && state_only(m.id).is_none() {
            lines.push(format!(
                "UNMAPPABLE|{}|{}|{}..{} {}",
                m.id, m.name, m.min, m.max, m.unit
            ));
        }
    }
    assert!(
        lines.is_empty(),
        "{} continuous knobs are refused as a matrix destination\n{}",
        lines.len(),
        lines.join("\n")
    );
}

fn chord(e: &mut BassSynthEngine, rng: &mut Lcg) -> Vec<f32> {
    for n in 0..16u8 {
        e.note_on(36 + n, 0.2 + 0.8 * rng.unit());
    }
    let mut out = take(e, 12_000);
    for n in 0..16u8 {
        e.note_off(36 + n);
    }
    render(e, 4800, &mut out);
    out
}

#[test]
fn f1_extreme_and_random_patches_stay_finite_and_bounded() {
    let table = param_table();
    let mut lines = Vec::new();
    for seed in 0..24u64 {
        let mut rng = Lcg(0x5EED_0000 + seed);
        let mut e = fresh();
        for m in &table {
            let t = if seed < 2 {
                seed as f32
            } else if rng.unit() < 0.35 {
                continue;
            } else {
                rng.unit()
            };
            e.set_param(m.id, value_at(m, t));
        }
        if seed % 2 == 0 {
            e.set_param(2401, 16.0);
        }
        if seed % 3 == 0 {
            e.set_param(8, 1.0);
        }
        let out = chord(&mut e, &mut rng);
        if let Some(why) = unstable(&out) {
            let kind = match seed {
                0 => "every parameter at min",
                1 => "every parameter at max",
                _ => "random patch",
            };
            lines.push(format!("UNSTABLE|seed {seed}|{kind}|{why}"));
        }
    }
    assert!(lines.is_empty(), "{}", lines.join("\n"));
}

#[test]
fn f2_sixteen_held_notes_with_sixteen_unison_voices_stay_bounded() {
    let mut lines = Vec::new();
    for v in [0usize, 5, 6, 7] {
        let mut e = build(v);
        set_all(&mut e, &[(2401, 16.0), (107, 16.0), (127, 16.0), (147, 16.0), (0, 1.5)]);
        for n in 0..16u8 {
            e.note_on(30 + 3 * n, 1.0);
        }
        let out = take(&mut e, 9600);
        let voices = e.active_voice_count();
        if voices != 16 {
            lines.push(format!("VOICES|rig '{}'|{voices} of 16 notes sound", VARIANTS[v]));
        }
        if let Some(why) = unstable(&out) {
            lines.push(format!("UNSTABLE|rig '{}'|{why}", VARIANTS[v]));
        }
        if rms(&out) < 1e-3 {
            lines.push(format!("SILENT|rig '{}'|rms {}", VARIANTS[v], rms(&out)));
        }
    }
    assert!(lines.is_empty(), "{}", lines.join("\n"));
}
