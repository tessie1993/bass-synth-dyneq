//! Readouts and small rules of the ARP / CLIP page, on the main-thread `SeqHost`. Text comes back in `bytes`.

use crate::clips::SeqHost;
use bass_synth_dsp::arp::SHAPE_PATTERN;
use bass_synth_dsp::arp::{PatAuto, PatLaneStep};
use bass_synth_dsp::clip::{LanePoint, MODE_RANDOM, MODE_RAND_END};
use bass_synth_dsp::factory_arps::{RATE_NAMES, SHAPE_NAMES};
use bass_synth_dsp::labels::{
    note_name, SEQ_ARP_LANE_TARGET, SEQ_CLIP_TIME, SEQ_KB_SPAN, SEQ_OFFSET_QUANT, SEQ_PAT_MODE, SEQ_STEP_MODE,
    SEQ_TRIGGER_MODE, SEQ_WRAP,
};
use bass_synth_dsp::param_ids::{param, seq};
use bass_synth_dsp::seqbank::{self, ARP_IDS, KIND_ARP, SLOTS};

fn on(v: f32) -> bool {
    v >= 0.5
}

fn pick<'a>(names: &[&'a str], v: f32) -> &'a str {
    let i = v.round().max(0.0) as usize;
    names[i.min(names.len() - 1)]
}

/// "bars. beats. 16ths" of a position in 16ths.
fn position(v: i32) -> String {
    format!("{}. {}. {}", v / 16, v % 16 / 4, v % 4)
}

fn hz_text(hz: f32) -> String {
    let hz = hz as f64;
    if hz < 10.0 {
        format!("{hz:.2} Hz")
    } else {
        format!("{hz:.1} Hz")
    }
}

/// Arp rate as shown on the page: the Hz value, or the division with "T" (triplet) and "." (dotted).
fn rate_text(hz_mode: f32, idx: f32, hz: f32, trip: f32, dot: f32) -> String {
    if on(hz_mode) {
        return hz_text(hz);
    }
    let mut s = pick(&RATE_NAMES, idx).to_string();
    if on(trip) {
        s.push('T');
    }
    if on(dot) {
        s.push('.');
    }
    s
}

/// Readout of arp / clip parameter `id` at `v`.
fn param_text(id: u32, v: f32) -> String {
    let n = v.round() as i32;
    match id {
        seq::CLIP_LOOP_END if n == 0 => "END".to_string(),
        seq::CLIP_LENGTH | seq::CLIP_LOOP_START | seq::CLIP_LOOP_END | seq::CLIP_OFFSET | seq::ARP_PAT_LENGTH => {
            position(n)
        }
        seq::ARP_KEY_LO | seq::ARP_KEY_HI => note_name(n.clamp(0, 127) as u8),
        seq::ARP_WRAP_RANGE if n == 0 => "inf".to_string(),
        seq::ARP_WRAP_PITCH => format!("{n} st"),
        seq::ARP_ACCENT => ((v * 100.0).round() as i32).to_string(),
        seq::CLIP_KB_SPAN => pick(&SEQ_KB_SPAN, v).to_string(),
        seq::CLIP_OFFSET_QUANT => pick(&SEQ_OFFSET_QUANT, v).to_string(),
        seq::ARP_PAT_MODE => pick(&SEQ_PAT_MODE, v).to_string(),
        seq::ARP_PAT_TIME => pick(&SEQ_CLIP_TIME, v).to_string(),
        seq::ARP_STEP_MODE => pick(&SEQ_STEP_MODE, v).to_string(),
        seq::ARP_WRAP => pick(&SEQ_WRAP, v).to_string(),
        _ if (seq::ARP_PAT_LANE_BASE..seq::ARP_PAT_LANE_BASE + seq::ARP_PAT_STEPS).contains(&id) => {
            let a = PatAuto::unpack(v);
            match a.strum {
                0 => format!("{}%", a.vel),
                s => format!("{}% strum {s:+}", a.vel),
            }
        }
        seq::CLIP_TRIGGER_MODE => pick(&SEQ_TRIGGER_MODE, v).to_string(),
        _ if (seq::ARP_AUTO_TARGET_BASE..seq::ARP_AUTO_TARGET_BASE + seq::ARP_AUTO_LANES).contains(&id) => {
            pick(&SEQ_ARP_LANE_TARGET, v).to_string()
        }
        _ if (seq::ARP_AUTO_STEP_BASE..seq::ARP_AUTO_STEP_BASE + seq::ARP_PAT_STEPS).contains(&id) => {
            let s = PatLaneStep::unpack(v);
            let parts: Vec<String> =
                s.v.iter()
                    .map(|x| x.map_or("-".to_string(), |x| x.to_string()))
                    .collect();
            parts.join(" · ")
        }
        _ if (seq::CLIP_LANE_BASE..seq::CLIP_LANE_BASE + seq::CLIP_LANE_POINTS).contains(&id) => {
            let p = LanePoint::unpack(v);
            if !p.on {
                return "-".to_string();
            }
            let at = position(p.tick as i32 / 2);
            format!(
                "Macro {} {at} {}",
                p.lane + 1,
                crate::lanes::lane_value_text(p.value as f32)
            )
        }
        seq::ARP_SHIFT | seq::CLIP_TRANS | seq::KB_TRANSPOSE if n > 0 => format!("+{n}"),
        seq::BEND_DOWN => format!("-{n}"),
        seq::SWING if v < 0.005 => "OFF".to_string(),
        seq::SWING => format!("{}%", (v * 100.0).round() as i32),
        param::BPM => tenths(v).to_string(),
        seq::ARP_RATE | seq::ARP_RT_RATE => pick(&RATE_NAMES, v).to_string(),
        seq::ARP_RATE_HZ => hz_text(v),
        seq::ARP_REPEATS if n == 0 => "inf".to_string(),
        seq::ARP_GATE | seq::ARP_CHANCE | seq::ARP_VEL_DECAY => ((v * 100.0).round() as i32).to_string(),
        seq::ARP_VEL_TARGET => ((v * 127.0).round() as i32).to_string(),
        _ => n.to_string(),
    }
}

fn tenths(v: f32) -> f64 {
    (v as f64 * 10.0).round() / 10.0
}

/// Value of parameter `id` one press of its - / + buttons (`dir` -1 / 1) away from `v`.
fn param_step(id: u32, v: f32, dir: i32) -> f32 {
    match id {
        seq::SWING => ((v * 100.0).round() + 5.0 * dir as f32) / 100.0,
        seq::ARP_ACCENT => ((v * 100.0).round() + 5.0 * dir as f32) / 100.0,
        _ => v.round() + dir as f32,
    }
}

/// TRIP (`which` 0) or DOT (1) pressed: the two exclude each other. Returns trip | dot << 1.
fn feel_toggle(trip: bool, dot: bool, which: u32) -> u32 {
    match which {
        0 => !trip as u32,
        _ => (!dot as u32) << 1,
    }
}

#[no_mangle]
pub unsafe extern "C" fn seq_param_text(h: *mut SeqHost, id: u32, v: f32) -> u32 {
    let h = &mut *h;
    h.put_text(&param_text(id, v))
}

#[no_mangle]
pub extern "C" fn seq_param_step(_h: *mut SeqHost, id: u32, v: f32, dir: i32) -> f32 {
    param_step(id, v, dir)
}

#[no_mangle]
pub unsafe extern "C" fn seq_rate_text(h: *mut SeqHost, hz_mode: f32, idx: f32, hz: f32, trip: f32, dot: f32) -> u32 {
    let h = &mut *h;
    h.put_text(&rate_text(hz_mode, idx, hz, trip, dot))
}

/// Label of arp slot `slot`: `field` 0 its name (the shape when unnamed), 1 its rate.
#[no_mangle]
pub unsafe extern "C" fn seq_arp_slot_label(h: *mut SeqHost, slot: u32, field: u32) -> u32 {
    let h = &mut *h;
    let s = &h.banks.arp.slots[(slot as usize).min(SLOTS - 1)];
    let p = |id: u32| ARP_IDS.iter().position(|&x| x == id).map_or(0.0, |a| s.vals[a]);
    let text = match field {
        0 if s.name.is_empty() => pick(&SHAPE_NAMES, p(seq::ARP_SHAPE)).to_string(),
        0 => s.name.clone(),
        _ => rate_text(
            p(seq::ARP_RATE_HZ_MODE),
            p(seq::ARP_RATE),
            p(seq::ARP_RATE_HZ),
            p(seq::ARP_TRIP),
            p(seq::ARP_DOT),
        ),
    };
    h.put_text(&text)
}

#[no_mangle]
pub extern "C" fn seq_feel_toggle(_h: *mut SeqHost, trip: f32, dot: f32, which: u32) -> u32 {
    feel_toggle(on(trip), on(dot), which)
}

/// 1 when clip play mode `mode` uses the TIME (slice) setting.
#[no_mangle]
pub extern "C" fn seq_clip_time_used(_h: *mut SeqHost, mode: f32) -> u32 {
    (MODE_RANDOM..=MODE_RAND_END).contains(&(mode.round() as u8)) as u32
}

/// 1 when arp pattern MODE `mode` uses the pattern TIME (slice) setting.
#[no_mangle]
pub extern "C" fn seq_arp_pat_time_used(_h: *mut SeqHost, mode: f32) -> u32 {
    pat_time_used(mode) as u32
}

fn pat_time_used(mode: f32) -> bool {
    (3..=5).contains(&(mode.round() as i32))
}

/// ARP page panes, in page order (the shell's `ARP_PANE` ids).
pub const ARP_PANES: [&str; 8] = ["pattern", "editor", "trans", "play", "retrig", "vel", "launch", "more"];
pub const ARP_PANE_PATTERN: u32 = 0;
pub const ARP_PANE_EDITOR: u32 = 1;
pub const ARP_PANE_TRANSPOSE: u32 = 2;
pub const ARP_PANE_PLAYBACK: u32 = 3;
pub const ARP_PANE_RETRIGGER: u32 = 4;
pub const ARP_PANE_VELOCITY: u32 = 5;
pub const ARP_PANE_LAUNCH: u32 = 6;
pub const ARP_PANE_MORE: u32 = 7;

/// Pane of the ARP page that arp parameter `id` sits in when the page has no fixed place for it.
fn arp_pane_of(id: u32) -> u32 {
    match id {
        seq::ARP_PAT_LENGTH
        | seq::ARP_PAT_MODE
        | seq::ARP_PAT_TIME
        | seq::ARP_STEP_MODE
        | seq::ARP_WRAP
        | seq::ARP_WRAP_PITCH
        | seq::ARP_WRAP_RANGE
        | seq::ARP_ACCENT => ARP_PANE_EDITOR,
        seq::ARP_RT_LAUNCH | seq::ARP_RT_RATE_ON | seq::ARP_RT_RATE | seq::ARP_RT_NOTE | seq::ARP_RT_FIRST => {
            ARP_PANE_RETRIGGER
        }
        seq::ARP_VEL_ON | seq::ARP_VEL_RETRIG | seq::ARP_VEL_DECAY | seq::ARP_VEL_TARGET => ARP_PANE_VELOCITY,
        seq::ARP_VEL_LO | seq::ARP_VEL_HI => ARP_PANE_VELOCITY,
        seq::ARP_LAUNCH_QUANT => ARP_PANE_LAUNCH,
        _ => ARP_PANE_MORE,
    }
}

/// How pane `pane` of the ARP page shows under arp SHAPE `shape`: 0 hidden, 1 shown and folded on small
/// screens, 2 shown open. The pattern editor's settings act only on the Pattern shape, so they show with it.
fn arp_pane_state(pane: u32, shape: f32) -> u32 {
    match pane {
        ARP_PANE_EDITOR if shape.round() as u8 != SHAPE_PATTERN => 0,
        ARP_PANE_PATTERN | ARP_PANE_EDITOR | ARP_PANE_TRANSPOSE | ARP_PANE_PLAYBACK => 2,
        ARP_PANE_RETRIGGER | ARP_PANE_VELOCITY | ARP_PANE_LAUNCH | ARP_PANE_MORE => 1,
        _ => 0,
    }
}

/// 1 when arp parameter `id` shows: pattern TIME only for the pattern MODEs `pat_mode` that slice.
fn arp_field_shown(id: u32, pat_mode: f32) -> bool {
    id != seq::ARP_PAT_TIME || pat_time_used(pat_mode)
}

#[no_mangle]
pub extern "C" fn seq_arp_pane_of(_h: *mut SeqHost, id: u32) -> u32 {
    arp_pane_of(id)
}

#[no_mangle]
pub extern "C" fn seq_arp_pane_state(_h: *mut SeqHost, pane: u32, shape: f32) -> u32 {
    arp_pane_state(pane, shape)
}

#[no_mangle]
pub extern "C" fn seq_arp_field_shown(_h: *mut SeqHost, id: u32, pat_mode: f32) -> u32 {
    arp_field_shown(id, pat_mode) as u32
}

/// 1 when a note touched in the clip editor sounds: the clip is stopped, KB SPAN is off (the keys then play
/// the synth, not the clip) and audio runs.
fn clip_audible(clip_play: f32, kb_span: f32, running: bool) -> bool {
    !on(clip_play) && !on(kb_span) && running
}

#[no_mangle]
pub extern "C" fn seq_clip_audible(_h: *mut SeqHost, clip_play: f32, kb_span: f32, running: u32) -> u32 {
    clip_audible(clip_play, kb_span, running != 0) as u32
}

/// Message for a failed `seq_clip_import_midi` (its negative result `code`).
#[no_mangle]
pub unsafe extern "C" fn seq_import_error(h: *mut SeqHost, code: i32) -> u32 {
    let h = &mut *h;
    h.put_text(match code {
        -2 => "Time-code MIDI files are not supported",
        -3 => "The file has no notes",
        _ => "Not a MIDI file",
    })
}

fn bank_kind(k: u32) -> usize {
    (k != KIND_ARP as u32) as usize
}

fn bank_title(h: &SeqHost, kind: usize) -> (&str, bool) {
    let b = &h.banks;
    if kind == KIND_ARP {
        (b.arp.name.as_str(), b.arp.modified)
    } else {
        (b.clip.name.as_str(), b.clip.modified)
    }
}

/// Name offered when saving bank `k`: its own once edited, unless that is a factory bank's.
#[no_mangle]
pub unsafe extern "C" fn seq_bank_save_name(h: *mut SeqHost, k: u32) -> u32 {
    let h = &mut *h;
    let kind = bank_kind(k);
    let (title, modified) = bank_title(h, kind);
    let name = if modified && !seqbank::factory_bank_names(kind).contains(&title) {
        title.to_string()
    } else {
        format!("My {} Bank", if kind == KIND_ARP { "Arp" } else { "Clip" })
    };
    h.put_text(&name)
}

/// 1 when the loaded bank `k` is one of the user's own.
#[no_mangle]
pub unsafe extern "C" fn seq_bank_is_user(h: *mut SeqHost, k: u32) -> u32 {
    let h = &*h;
    let kind = bank_kind(k);
    h.banks.user_bank_names(kind).contains(&bank_title(h, kind).0) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readouts() {
        assert_eq!(param_text(seq::CLIP_LENGTH, 22.0), "1. 1. 2");
        assert_eq!(param_text(seq::CLIP_LOOP_END, 0.0), "END");
        assert_eq!(param_text(seq::CLIP_LOOP_END, 64.0), "4. 0. 0");
        assert_eq!(param_text(seq::ARP_SHIFT, 7.0), "+7");
        assert_eq!(param_text(seq::CLIP_TRANS, -12.0), "-12");
        assert_eq!(param_text(seq::ARP_RANGE, 3.0), "3");
        assert_eq!(param_text(seq::ARP_REPEATS, 0.0), "inf");
        assert_eq!(param_text(seq::ARP_GATE, 0.6), "60");
        assert_eq!(param_text(seq::ARP_VEL_TARGET, 1.0), "127");
        assert_eq!(param_text(seq::ARP_RATE, 3.0), "1/8");
        assert_eq!(param_text(seq::ARP_RATE_HZ, 2.5), "2.50 Hz");
        assert_eq!(param_text(seq::ARP_RATE_HZ, 12.0), "12.0 Hz");
        assert_eq!(param_text(seq::SWING, 0.0), "OFF");
        assert_eq!(param_text(seq::SWING, 0.25), "25%");
        assert_eq!(param_text(seq::KB_TRANSPOSE, 12.0), "+12");
        assert_eq!(param_text(seq::BEND_DOWN, 2.0), "-2");
        assert_eq!(param_text(param::BPM, 128.0), "128");
        assert_eq!(param_text(param::BPM, 97.5), "97.5");
        assert_eq!(param_step(seq::SWING, 0.25, 1), 0.3);
        assert_eq!(param_step(seq::SWING, 0.0, -1), -0.05);
        assert_eq!(param_step(seq::ARP_RANGE, 3.0, -1), 2.0);
        assert_eq!(param_text(seq::ARP_PAT_LENGTH, 16.0), "1. 0. 0");
        assert_eq!(param_text(seq::ARP_KEY_LO, 60.0), "C4");
        assert_eq!(param_text(seq::ARP_WRAP_RANGE, 0.0), "inf");
        assert_eq!(param_text(seq::ARP_WRAP_PITCH, 12.0), "12 st");
        assert_eq!(param_text(seq::CLIP_KB_SPAN, 2.0), "Poly");
        assert_eq!(param_text(seq::CLIP_OFFSET_QUANT, 1.0), "1/16");
        assert_eq!(param_text(seq::ARP_PAT_MODE, 6.0), "One Shot");
        assert_eq!(param_text(seq::ARP_PAT_TIME, 4.0), "1 bar");
        assert_eq!(param_text(seq::ARP_STEP_MODE, 3.0), "Chord (new)");
        assert_eq!(param_text(seq::ARP_WRAP, 2.0), "Fold");
        assert_eq!(param_text(seq::ARP_PAT_LANE_BASE + 5, 0.0), "100%");
        assert_eq!(
            param_text(seq::ARP_PAT_LANE_BASE, PatAuto::new(80, -3).pack()),
            "80% strum -3"
        );
        assert_eq!(param_text(seq::ARP_ACCENT, 0.5), "50");
        assert_eq!(
            param_text(seq::CLIP_LANE_BASE, LanePoint::new(18, 1, 127).pack()),
            "Macro 2 0. 2. 1 100%"
        );
        assert_eq!(param_text(seq::CLIP_LANE_BASE + 3, 0.0), "-");
        assert_eq!(param_text(seq::CLIP_TRIGGER_MODE, 1.0), "Poly");
        assert_eq!(param_text(seq::ARP_AUTO_TARGET_BASE + 2, 3.0), "Pitch");
        assert_eq!(param_text(seq::ARP_AUTO_TARGET_BASE, 5.0), "Macro 2");
        let step = PatLaneStep {
            v: [Some(50), None, Some(107)],
        };
        assert_eq!(param_text(seq::ARP_AUTO_STEP_BASE + 9, step.pack()), "50 · - · 107");
        assert_eq!(param_step(seq::ARP_ACCENT, 0.5, 1), 0.55);
    }

    #[test]
    fn rates_and_feel() {
        assert_eq!(rate_text(0.0, 4.0, 5.0, 1.0, 0.0), "1/16T");
        assert_eq!(rate_text(0.0, 2.0, 5.0, 0.0, 1.0), "1/4.");
        assert_eq!(rate_text(1.0, 2.0, 5.0, 1.0, 0.0), "5.00 Hz");
        assert_eq!(feel_toggle(false, true, 0), 1);
        assert_eq!(feel_toggle(true, false, 0), 0);
        assert_eq!(feel_toggle(true, false, 1), 2);
        assert_eq!(feel_toggle(false, true, 1), 0);
        let h = core::ptr::null_mut();
        assert_eq!(seq_clip_time_used(h, 2.0), 0);
        assert_eq!(seq_clip_time_used(h, 3.0), 1);
        assert_eq!(seq_clip_time_used(h, 6.0), 1);
        assert_eq!(seq_clip_time_used(h, 7.0), 0);
        assert_eq!(seq_arp_pat_time_used(h, 2.0), 0);
        assert_eq!(seq_arp_pat_time_used(h, 3.0), 1);
        assert_eq!(seq_arp_pat_time_used(h, 5.0), 1);
        assert_eq!(seq_arp_pat_time_used(h, 6.0), 0);
    }

    #[test]
    fn arp_pattern_editor_settings_show_only_with_the_pattern_shape() {
        let h = core::ptr::null_mut();
        let pattern = SHAPE_PATTERN as f32;
        assert_eq!(seq_arp_pane_state(h, ARP_PANE_EDITOR, 0.0), 0, "hidden for Up");
        assert_eq!(seq_arp_pane_state(h, ARP_PANE_EDITOR, 14.0), 0, "hidden for Random");
        assert_eq!(seq_arp_pane_state(h, ARP_PANE_EDITOR, pattern), 2);
        for id in [
            seq::ARP_PAT_LENGTH,
            seq::ARP_PAT_MODE,
            seq::ARP_PAT_TIME,
            seq::ARP_STEP_MODE,
            seq::ARP_WRAP,
            seq::ARP_WRAP_PITCH,
            seq::ARP_WRAP_RANGE,
            seq::ARP_ACCENT,
        ] {
            assert_eq!(seq_arp_pane_of(h, id), ARP_PANE_EDITOR, "{id}");
        }
        assert_eq!(seq_arp_pane_of(h, seq::ARP_KEY_LO), ARP_PANE_MORE);
        assert_eq!(seq_arp_pane_of(h, seq::ARP_RT_RATE), ARP_PANE_RETRIGGER);
        assert_eq!(seq_arp_pane_of(h, seq::ARP_VEL_HI), ARP_PANE_VELOCITY);
        assert_eq!(seq_arp_pane_of(h, seq::ARP_LAUNCH_QUANT), ARP_PANE_LAUNCH);
        assert_eq!(
            seq_arp_field_shown(h, seq::ARP_PAT_TIME, 0.0),
            0,
            "Normal mode does not slice"
        );
        assert_eq!(seq_arp_field_shown(h, seq::ARP_PAT_TIME, 4.0), 1);
        assert_eq!(seq_arp_field_shown(h, seq::ARP_PAT_LENGTH, 0.0), 1);
    }

    #[test]
    fn arp_panes_a_phone_needs_start_open() {
        let h = core::ptr::null_mut();
        for p in [ARP_PANE_PATTERN, ARP_PANE_TRANSPOSE, ARP_PANE_PLAYBACK] {
            assert_eq!(seq_arp_pane_state(h, p, 0.0), 2, "pane {p}");
        }
        for p in [ARP_PANE_RETRIGGER, ARP_PANE_VELOCITY, ARP_PANE_LAUNCH, ARP_PANE_MORE] {
            assert_eq!(seq_arp_pane_state(h, p, 0.0), 1, "pane {p}");
        }
        assert_eq!(seq_arp_pane_state(h, 99, 0.0), 0);
    }

    #[test]
    fn a_touched_clip_note_sounds_only_while_the_clip_is_stopped_and_kb_span_is_off() {
        let h = core::ptr::null_mut();
        assert_eq!(seq_clip_audible(h, 0.0, 0.0, 1), 1);
        assert_eq!(seq_clip_audible(h, 1.0, 0.0, 1), 0, "the playing clip is heard instead");
        assert_eq!(seq_clip_audible(h, 0.0, 2.0, 1), 0, "KB SPAN on");
        assert_eq!(seq_clip_audible(h, 0.0, 0.0, 0), 0, "audio not running");
    }
}
