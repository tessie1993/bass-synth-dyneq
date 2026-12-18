//! Laws the UI applies before a value reaches the engine: level fader positions, value readouts, typed values,
//! the EQ Q handle and harmonic fill shapes.

use crate::param_meta::{format_value, ParamMeta};

fn fader_gain(m: &ParamMeta, v: f32) -> f32 {
    if m.unit != "dB" {
        v.max(0.0)
    } else if v <= m.min + 1e-6 {
        0.0
    } else {
        10f32.powf(v / 20.0)
    }
}

/// Level fader position of `v`: (gain / top gain)^(1/3), for linear-gain and dB params alike.
pub fn fader_pos(m: &ParamMeta, v: f32) -> f32 {
    (fader_gain(m, v) / fader_gain(m, m.max)).clamp(0.0, 1.0).cbrt()
}

/// Position of a `db` scale tick on the level fader of `m`.
pub fn fader_db_pos(m: &ParamMeta, db: f32) -> f32 {
    (10f32.powf(db / 20.0) / fader_gain(m, m.max)).min(1.0).cbrt()
}

/// Value at level fader position `t`, the inverse of `fader_pos`; the bottom of a dB fader is its minimum.
pub fn fader_value(m: &ParamMeta, t: f32) -> f32 {
    let g = t.clamp(0.0, 1.0).powi(3) * fader_gain(m, m.max);
    if m.unit != "dB" {
        g.clamp(m.min, m.max)
    } else if g <= 1e-6 {
        m.min
    } else {
        (20.0 * g.log10()).clamp(m.min, m.max)
    }
}

/// Where a readout is shown; each widget family keeps its own short form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Readout {
    Knob = 0,
    Fader = 1,
    Level = 2,
}

impl Readout {
    pub fn from_u32(v: u32) -> Option<Self> {
        [Self::Knob, Self::Fader, Self::Level]
            .into_iter()
            .find(|s| *s as u32 == v)
    }
}

/// Nearest integer, halves upward.
fn round_up(x: f64) -> i64 {
    (x + 0.5).floor() as i64
}

/// `v` with `digits` decimals, halves away from zero.
fn fixed(v: f64, digits: usize, out: &mut String) {
    use std::fmt::Write;
    let scale = 10f64.powi(digits as i32);
    let n = (v.abs() * scale).round() as u64;
    let scale = scale as u64;
    if v < 0.0 {
        out.push('-');
    }
    let _ = write!(out, "{}", n / scale);
    if digits > 0 {
        let _ = write!(out, ".{:0digits$}", n % scale);
    }
}

fn signed_fixed(v: f64, digits: usize, out: &mut String) {
    if v > 0.0 {
        out.push('+');
    }
    fixed(v, digits, out);
}

fn plain(m: &ParamMeta, v: f64, out: &mut String) {
    fixed(v, if (m.max - m.min).abs() >= 10.0 { 1 } else { 2 }, out);
}

fn gain_db(db: f64, out: &mut String) {
    signed_fixed(db, if db.abs() >= 10.0 { 0 } else { 1 }, out);
    out.push_str("dB");
}

/// Readout of `v` as the widget family `style` shows it.
pub fn readout(m: &ParamMeta, v: f32, style: Readout, out: &mut String) {
    use std::fmt::Write;
    if !v.is_finite() {
        out.push_str("--");
        return;
    }
    let x = v as f64;
    let khz = |out: &mut String| {
        fixed(x / 1000.0, 2, out);
        out.push('k');
    };
    match style {
        Readout::Knob if format_value(m, v, out) => {}
        Readout::Knob => match m.unit {
            "Hz" if x >= 1000.0 => khz(out),
            "Hz" => {
                fixed(x, if x >= 100.0 { 0 } else { 1 }, out);
                out.push_str("Hz");
            }
            "ms" if x >= 1000.0 => {
                fixed(x / 1000.0, 2, out);
                out.push('s');
            }
            "ms" => {
                let _ = write!(out, "{}ms", round_up(x));
            }
            "dB" => {
                signed_fixed(x, 1, out);
                out.push_str("dB");
            }
            "%" => {
                let _ = write!(out, "{}%", round_up(x * 100.0));
            }
            "deg" => {
                let _ = write!(out, "{}°", round_up(x * 360.0));
            }
            "st" | "ct" | "oct" => {
                let n = round_up(x * 10.0);
                if x > 0.0 {
                    out.push('+');
                }
                let _ = if n % 10 == 0 {
                    write!(out, "{}", n / 10)
                } else {
                    write!(out, "{}", n as f64 / 10.0)
                };
                out.push_str(m.unit);
            }
            _ => plain(m, x, out),
        },
        Readout::Fader => match m.unit {
            "" if m.min < 0.0 && m.max > 0.0 => {
                let n = round_up(x * 100.0);
                let _ = match n {
                    0 => write!(out, "C"),
                    _ => write!(out, "{}{}", n.abs(), if n < 0 { 'L' } else { 'R' }),
                };
            }
            "%" => {
                let _ = write!(out, "{}%", round_up(x * 100.0));
            }
            "Hz" if x >= 1000.0 => khz(out),
            "Hz" | "ms" => {
                let _ = write!(out, "{}{}", round_up(x), m.unit);
            }
            _ => plain(m, x, out),
        },
        Readout::Level if m.unit == "dB" => {
            if v <= m.min + 1e-6 {
                out.push_str("-inf");
            } else {
                gain_db(x, out);
            }
        }
        Readout::Level if x <= 0.0005 => out.push_str("-inf"),
        Readout::Level => gain_db(20.0 * x.log10(), out),
    }
}

/// True for 0..1 params typed and shown as 0..100.
fn typed_as_percent(m: &ParamMeta) -> bool {
    m.unit == "%" && m.max <= 1.5
}

/// Text a typed-value prompt starts from: the value to three decimals, percent params as 0..100.
pub fn edit_text(m: &ParamMeta, v: f32, out: &mut String) {
    use std::fmt::Write;
    let x = v as f64 * if typed_as_percent(m) { 100.0 } else { 1.0 };
    let n = round_up(x * 1000.0);
    let _ = if n == 0 {
        write!(out, "0")
    } else {
        write!(out, "{}", n as f64 / 1000.0)
    };
}

/// Value typed into a prompt: one decimal comma and unit text are accepted, the result is clamped to the range.
/// Text with no digits at all reads as 0; malformed numbers are rejected.
pub fn parse_value(m: &ParamMeta, text: &str) -> Option<f32> {
    let digits: String = text
        .replacen(',', ".", 1)
        .chars()
        .filter(|c| c.is_ascii_digit() || "eE+-.".contains(*c))
        .collect();
    let x = if digits.is_empty() {
        0.0
    } else {
        digits.parse::<f64>().ok().filter(|x| x.is_finite())?
    };
    let x = if typed_as_percent(m) { x / 100.0 } else { x };
    Some((x as f32).clamp(m.min, m.max))
}

/// Frequency as the FX rack shows it: "1.23k", "440Hz", "82.4Hz".
fn hz_short(x: f64, out: &mut String) {
    use std::fmt::Write;
    if x >= 1000.0 {
        fixed(x / 1000.0, 2, out);
        out.push('k');
        return;
    }
    if x >= 100.0 {
        let _ = write!(out, "{}", round_up(x));
    } else {
        fixed(x, 1, out);
    }
    out.push_str("Hz");
}

fn percent(x: f64, signed: bool, out: &mut String) {
    use std::fmt::Write;
    if signed && x > 0.0 {
        out.push('+');
    }
    let _ = write!(out, "{}%", round_up(x * 100.0));
}

/// Knob readout of an FX rack or rack sidechain param; params without a form of their own read as `Readout::Knob`.
pub fn fx_readout(m: &ParamMeta, v: f32, out: &mut String) {
    use crate::sidechain as sc;
    use std::fmt::Write;
    if !v.is_finite() {
        out.push_str("--");
        return;
    }
    let x = v as f64;
    let sc_end = sc::SC_ID_BASE + (sc::SC_MODULES * sc::SC_STRIDE) as u32;
    let field = if (sc::SC_ID_BASE..sc_end).contains(&m.id) {
        (m.id - sc::SC_ID_BASE) as usize % sc::SC_STRIDE
    } else {
        usize::MAX
    };
    match (m.id, field) {
        (2071, _) => out.push_str(match v {
            _ if v < 0.03 => "LP",
            _ if v > 0.97 => "HP",
            _ if (v - 0.5).abs() < 0.03 => "BP",
            _ if v < 0.5 => "LP>BP",
            _ => "BP>HP",
        }),
        (2088 | 2089, _) if (x - 4.0 / 3.0).abs() < 0.012 => out.push_str("Trip"),
        (2088 | 2089, _) if (x - 1.5).abs() < 0.012 => out.push_str("Dot"),
        (2088 | 2089, _) => {
            out.push('x');
            fixed(x, 2, out);
        }
        (2143, _) if x.abs() < 0.01 => out.push('C'),
        (2143, _) => {
            let _ = write!(out, "{}{}", round_up(x.abs() * 100.0), if x < 0.0 { 'L' } else { 'R' });
        }
        (1462 | 2172 | 2173, _) => {
            fixed(x, 1, out);
            out.push_str(":1");
        }
        (2101 | 2138, _) | (_, sc::F_LP) if x >= 19900.0 => out.push_str("OFF"),
        (2139, _) | (_, sc::F_HP) if x <= 20.5 => out.push_str("OFF"),
        (274 | 287, _) if x <= 25.0 => out.push_str("OFF"),
        (274 | 287 | 2101 | 2138 | 2139, _) | (_, sc::F_LP | sc::F_HP) => hz_short(x, out),
        (2073 | 2117 | 1475 | 2119, _) => fixed(x, 2, out),
        (2114, _) => {
            fixed(x, if x < 10.0 { 2 } else { 1 }, out);
            out.push('s');
        }
        (2098 | 2099, _) | (_, sc::F_SMOOTH) => {
            fixed(x, 1, out);
            out.push_str("ms");
        }
        (2158..=2162, _) | (_, sc::F_DEPTH | sc::F_RECOVERY) => percent(x, false, out),
        (_, sc::F_AMOUNT) => percent(x, true, out),
        (1463, _) | (_, sc::F_ATTACK | sc::F_RELEASE) => {
            let whole = if m.id == 1463 { x >= 10.0 } else { x >= 100.0 };
            if whole {
                let _ = write!(out, "{}", round_up(x));
            } else {
                fixed(x, 1, out);
            }
            out.push_str("ms");
        }
        (1481, _) => {
            if x > 0.0 {
                out.push('+');
            }
            let _ = write!(out, "{}Hz", round_up(x));
        }
        (_, sc::F_GAIN | sc::F_THRESH) => {
            signed_fixed(x, 1, out);
            out.push_str("dB");
        }
        _ => readout(m, v, Readout::Knob, out),
    }
}

/// Values the dynamic EQ editor shows in its own long form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EqReadout {
    Freq = 0,
    Gain = 1,
    Threshold = 2,
    Time = 3,
}

impl EqReadout {
    pub fn from_u32(v: u32) -> Option<Self> {
        use EqReadout::*;
        [Freq, Gain, Threshold, Time].into_iter().find(|s| *s as u32 == v)
    }
}

pub fn eq_readout(kind: EqReadout, v: f32, out: &mut String) {
    use std::fmt::Write;
    let x = v as f64;
    match kind {
        EqReadout::Freq if x >= 1000.0 => {
            fixed(x / 1000.0, if x >= 10000.0 { 1 } else { 2 }, out);
            out.push_str(" kHz");
        }
        EqReadout::Freq => {
            fixed(x, if x < 100.0 { 1 } else { 0 }, out);
            out.push_str(" Hz");
        }
        EqReadout::Gain => {
            if x >= 0.0 {
                out.push('+');
            }
            fixed(x, 1, out);
            out.push_str(" dB");
        }
        EqReadout::Threshold if x <= -59.5 => out.push_str("Silence"),
        EqReadout::Threshold => {
            fixed(x, 1, out);
            out.push_str(" dB");
        }
        EqReadout::Time if x <= 0.05 => out.push_str("Auto"),
        EqReadout::Time if x < 10.0 => {
            fixed(x, 1, out);
            out.push_str(" ms");
        }
        EqReadout::Time => {
            let _ = write!(out, "{} ms", round_up(x));
        }
    }
}

/// Level in dB as the EQ meters show it, floored at -96.
pub fn meter_db(lin: f32) -> f32 {
    crate::math::lin_to_db(lin).max(-96.0)
}

pub const EQ_Q_HANDLE_PX: f32 = 38.0;

/// Band Q for a Q handle dragged `dist` px from the band's centre on the EQ graph.
pub fn eq_q_from_drag(dist: f32) -> f32 {
    (EQ_Q_HANDLE_PX / dist.max(8.0)).powi(2).clamp(0.1, 16.0)
}

/// Where a band's dynamic whisker ends: its gain moved by its dynamic gain, within +-24 dB.
pub fn eq_band_tip_db(gain_db: f32, dyn_gain_db: f32) -> f32 {
    (gain_db + dyn_gain_db).clamp(-24.0, 24.0)
}

/// Distance in px of a band's Q handles from its centre, the inverse of `eq_q_from_drag` within its reach.
pub fn eq_q_handle_dist(q: f32) -> f32 {
    (EQ_Q_HANDLE_PX / q.max(0.1).sqrt()).clamp(14.0, 54.0)
}

/// Pixels of horizontal drag that move an EQ edge filter frequency by one octave.
pub const EQ_EDGE_PX_PER_OCT: f32 = 48.0;

/// Frequency of EQ edge filter param `m` dragged from `start_x` to `x` px, starting at `start_hz`: an octave per
/// `EQ_EDGE_PX_PER_OCT`, right is higher, clamped to the param range.
pub fn eq_edge_freq_drag(m: &ParamMeta, start_hz: f32, start_x: f32, x: f32) -> f32 {
    (start_hz * 2f32.powf((x - start_x) / EQ_EDGE_PX_PER_OCT)).clamp(m.min, m.max)
}

pub const HARMONIC_BINS: usize = 32;

/// Harmonic editor fill shapes, in button order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HarmonicShape {
    Saw = 0,
    Square = 1,
    Sine = 2,
    Organ = 3,
    Formant = 4,
    Random = 5,
}

impl HarmonicShape {
    pub fn from_u32(v: u32) -> Option<Self> {
        use HarmonicShape::*;
        [Saw, Square, Sine, Organ, Formant, Random]
            .into_iter()
            .find(|s| *s as u32 == v)
    }
}

fn unit_rand(s: &mut u32) -> f32 {
    *s ^= *s << 13;
    *s ^= *s >> 17;
    *s ^= *s << 5;
    (*s >> 8) as f32 / 16_777_216.0
}

/// Harmonic levels (0..1, bin 0 the fundamental) of a fill shape; `seed` drives the random one.
pub fn harmonic_fill(shape: HarmonicShape, seed: u32, out: &mut [f32]) {
    let mut s = seed | 1;
    for (i, o) in out.iter_mut().enumerate() {
        let n = i as f32;
        let v = match shape {
            HarmonicShape::Saw => 1.0 / (n + 1.0),
            HarmonicShape::Square if i % 2 == 0 => 1.0 / (n + 1.0),
            HarmonicShape::Sine if i == 0 => 1.0,
            HarmonicShape::Organ if [0, 1, 2, 3, 5, 7].contains(&i) => 0.8 - n * 0.07,
            HarmonicShape::Formant => (-((n - 9.0) * 0.3).powi(2)).exp() + 0.4 / (n + 1.0),
            HarmonicShape::Random => unit_rand(&mut s) * unit_rand(&mut s),
            _ => 0.0,
        };
        *o = v.clamp(0.0, 1.0);
    }
}

/// What a key press does to the synth history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum HistoryKey {
    None = 0,
    Undo = 1,
    Redo = 2,
}

/// Modifier bits of a key press for `history_key`.
pub const KEY_CTRL: u32 = 1;
pub const KEY_META: u32 = 2;
pub const KEY_SHIFT: u32 = 4;
pub const KEY_ALT: u32 = 8;
/// The press went to a text field, which keeps its own undo.
pub const KEY_IN_TEXT: u32 = 16;

/// Ctrl/Cmd+Z undoes, Ctrl/Cmd+Shift+Z and Ctrl+Y redo; `key` is the key's character.
pub fn history_key(key: &str, mods: u32) -> HistoryKey {
    let cmd = mods & (KEY_CTRL | KEY_META) != 0;
    if !cmd || mods & (KEY_ALT | KEY_IN_TEXT) != 0 {
        return HistoryKey::None;
    }
    let shift = mods & KEY_SHIFT != 0;
    match key.to_ascii_lowercase().as_str() {
        "z" if shift => HistoryKey::Redo,
        "z" => HistoryKey::Undo,
        "y" if !shift && mods & KEY_CTRL != 0 => HistoryKey::Redo,
        _ => HistoryKey::None,
    }
}

/// A preset name as the header shows it: " *" after it once the sound was edited.
pub fn preset_label(name: &str, edited: bool, out: &mut String) {
    out.push_str(name);
    if edited {
        out.push_str(" *");
    }
}

/// What the header START / PLAY button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum StartAction {
    /// Turns audio on and leaves the transport as it is.
    AudioOnly = 0,
    Play = 1,
    Stop = 2,
}

/// Audio that is off only starts: the transport waits for a press once audio runs.
pub fn start_action(audio_running: bool, playing: bool) -> StartAction {
    match (audio_running, playing) {
        (false, _) => StartAction::AudioOnly,
        (true, false) => StartAction::Play,
        (true, true) => StartAction::Stop,
    }
}

/// Cells of the header output meter: the shell's meter bitmap is one px per cell.
pub const METER_CELLS: u32 = 100;

/// Lit cells of the output meter for the left and right output peaks (linear, 1 = full scale; NaN reads as 0).
pub fn meter_cells(l: f32, r: f32) -> u32 {
    let peak = l.abs().max(r.abs());
    if peak.is_nan() || peak <= 0.0 {
        return 0;
    }
    (peak.min(1.0) * METER_CELLS as f32).round() as u32
}

/// Human-readable decimal byte size ("1.2 GB" or "5 MB") for storage quota readouts.
pub fn bytes_text(bytes: f64, out: &mut String) {
    use std::fmt::Write;
    let b = if bytes.is_finite() && bytes > 0.0 { bytes } else { 0.0 };
    if b >= 1e9 {
        fixed(b / 1e9, 1, out);
        out.push_str(" GB");
    } else {
        let _ = write!(out, "{} MB", (b / 1e6).round() as u64);
    }
}

/// Binary megabyte readout (1 MiB = 1048576 bytes) with 0 or 1 decimal place.
pub fn mb_text(bytes: f64, digits: u32, out: &mut String) {
    let b = if bytes.is_finite() && bytes > 0.0 { bytes } else { 0.0 };
    let d = digits.min(2) as usize;
    fixed(b / 1_048_576.0, d, out);
    out.push_str(" MB");
}

/// Duration readout in seconds ("1.23 s" or "1.2s") with up to 2 decimal places.
pub fn seconds_text(seconds: f64, digits: u32, space: bool, out: &mut String) {
    let s = if seconds.is_finite() && seconds > 0.0 {
        seconds
    } else {
        0.0
    };
    fixed(s, digits.min(2) as usize, out);
    if space {
        out.push(' ');
    }
    out.push('s');
}

/// Header BPM readout: integer when whole, otherwise rounded to 1 decimal place.
pub fn bpm_text(bpm: f64, out: &mut String) {
    use std::fmt::Write;
    if !bpm.is_finite() {
        out.push_str("--");
        return;
    }
    let tenths = (bpm * 10.0).round() as i64;
    if tenths % 10 == 0 {
        let _ = write!(out, "{}", tenths / 10);
    } else {
        fixed(tenths as f64 / 10.0, 1, out);
    }
}

/// Pack id that holds content-pack item `id`.
pub fn pack_id_of_item(item_id: u32) -> u32 {
    item_id / 1000
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_band_whisker_ends_at_its_gain_plus_its_dynamic_gain() {
        assert_eq!(eq_band_tip_db(3.0, -9.0), -6.0);
        assert_eq!(eq_band_tip_db(20.0, 12.0), 24.0);
        assert_eq!(eq_band_tip_db(-20.0, -12.0), -24.0);
    }
    use crate::param_meta::meta;

    #[test]
    fn the_output_meter_lights_the_louder_side_in_whole_cells() {
        assert_eq!(meter_cells(0.0, 0.0), 0);
        assert_eq!(meter_cells(0.5, -0.25), 50);
        assert_eq!(meter_cells(0.1, -0.734), 73);
        assert_eq!(meter_cells(-2.0, 0.0), METER_CELLS);
        assert_eq!(meter_cells(f32::NAN, 0.3), 30);
        assert_eq!(meter_cells(f32::NAN, f32::NAN), 0);
        assert_eq!(meter_cells(0.004, 0.0), 0);
    }

    fn near(a: f32, b: f32, tol: f32) -> bool {
        (a - b).abs() <= tol.max(b.abs() * 1e-5)
    }

    fn text(id: u32, v: f32, style: Readout) -> String {
        let mut s = String::new();
        readout(meta(id).unwrap(), v, style, &mut s);
        s
    }

    #[test]
    fn level_faders_follow_the_cube_root_gain_law() {
        let osc = meta(163).unwrap();
        assert_eq!((osc.min, osc.max, osc.unit), (0.0, 1.25, "%"));
        assert!(near(fader_pos(osc, 1.25), 1.0, 1e-6) && fader_pos(osc, 0.0) == 0.0);
        assert!(near(fader_pos(osc, 0.15625), 0.5, 1e-5));
        assert!(near(fader_value(osc, 0.5), 0.15625, 1e-6));
        let main = meta(2344).unwrap();
        assert_eq!((main.min, main.max, main.unit), (-48.0, 3.0, "dB"));
        assert_eq!(fader_pos(main, -48.0), 0.0);
        assert!(near(fader_pos(main, 3.0), 1.0, 1e-6));
        assert!(near(fader_pos(main, -15.0618), 0.5, 1e-4));
        assert!(near(fader_value(main, 0.5), -15.0618, 1e-3));
        assert_eq!(fader_value(main, 0.0), -48.0);
        assert_eq!(fader_value(main, 0.001), -48.0);
        assert!(near(fader_db_pos(main, 0.0), 0.891_25, 1e-4));
        assert!(near(fader_db_pos(osc, -6.0), 0.737_43, 1e-4));
        assert_eq!(fader_db_pos(osc, 6.0), 1.0);
        for m in [osc, main] {
            for t in [0.2, 0.5, 0.8, 1.0] {
                assert!(near(fader_pos(m, fader_value(m, t)), t, 1e-4), "{} at {t}", m.name);
            }
        }
    }

    #[test]
    fn knob_readouts_follow_the_unit() {
        use Readout::Knob;
        assert_eq!(text(182, 440.0, Knob), "440Hz");
        assert_eq!(text(182, 99.94, Knob), "99.9Hz");
        assert_eq!(text(182, 1234.0, Knob), "1.23k");
        assert_eq!(text(3, 35.5, Knob), "36ms");
        assert_eq!(text(3, 1500.0, Knob), "1.50s");
        assert_eq!(text(403, 3.25, Knob), "+3.3dB");
        assert_eq!(text(403, -3.25, Knob), "-3.3dB");
        assert_eq!(text(403, 0.0, Knob), "0.0dB");
        assert_eq!(text(401, 0.506, Knob), "51%");
        assert_eq!(text(402, 2.0, Knob), "+2st");
        assert_eq!(text(402, -0.04, Knob), "0st");
        assert_eq!(text(402, -7.25, Knob), "-7.2st");
        assert_eq!(text(1803, 0.125, Knob), "0.13");
        assert_eq!(text(1803, -0.001, Knob), "-0.00");
        assert_eq!(text(1362, 12.25, Knob), "12.3");
        for (id, v) in [(203u32, 0.5), (200, 1000.0)] {
            let mut s = String::new();
            assert!(format_value(meta(id).unwrap(), v, &mut s));
            assert_eq!(text(id, v, Knob), s);
        }
        assert_eq!(text(403, f32::NAN, Knob), "--");
    }

    #[test]
    fn fader_and_level_readouts() {
        use Readout::{Fader, Level};
        assert_eq!(text(1803, 0.0, Fader), "C");
        assert_eq!(text(1803, -0.3, Fader), "30L");
        assert_eq!(text(1803, 0.5, Fader), "50R");
        assert_eq!(text(401, 0.25, Fader), "25%");
        assert_eq!(text(287, 80.4, Fader), "80Hz");
        assert_eq!(text(182, 2500.0, Fader), "2.50k");
        assert_eq!(text(3, 35.5, Fader), "36ms");
        assert_eq!(text(1, 120.0, Fader), "120.0");
        assert_eq!(text(2344, -48.0, Level), "-inf");
        assert_eq!(text(2344, 3.0, Level), "+3.0dB");
        assert_eq!(text(2344, -12.4, Level), "-12dB");
        assert_eq!(text(2344, 0.0, Level), "0.0dB");
        assert_eq!(text(163, 0.0, Level), "-inf");
        assert_eq!(text(163, 1.0, Level), "0.0dB");
        assert_eq!(text(163, 1.25, Level), "+1.9dB");
        assert_eq!(text(163, 0.1, Level), "-20dB");
    }

    #[test]
    fn typed_values_parse_and_clamp() {
        let pct = meta(401).unwrap();
        let db = meta(403).unwrap();
        let res = meta(183).unwrap();
        let edit = |m: &ParamMeta, v: f32| {
            let mut s = String::new();
            edit_text(m, v, &mut s);
            s
        };
        assert_eq!(edit(pct, 0.5), "50");
        assert_eq!(edit(pct, 0.12345), "12.345");
        assert_eq!(edit(db, -3.25), "-3.25");
        assert_eq!(edit(db, -0.0001), "0");
        assert_eq!(edit(meta(3).unwrap(), 35.0), "35");
        assert_eq!(parse_value(pct, "50"), Some(0.5));
        assert_eq!(parse_value(pct, "37,5 %"), Some(0.375));
        assert_eq!(parse_value(pct, "250"), Some(1.0));
        assert_eq!(parse_value(res, "50"), Some(0.5));
        assert_eq!(parse_value(db, "-6 dB"), Some(-6.0));
        assert_eq!(parse_value(db, "+1e1"), Some(10.0));
        assert_eq!(parse_value(db, "99"), Some(24.0));
        assert_eq!(parse_value(db, "abc"), Some(0.0));
        assert_eq!(parse_value(db, "1,5,5"), Some(1.55));
        assert_eq!(parse_value(db, "1.2.3"), None);
        assert_eq!(parse_value(db, "--5"), None);
        assert_eq!(parse_value(db, "1e999"), None);
    }

    #[test]
    fn eq_q_handle_follows_the_drag_distance() {
        assert!(near(eq_q_from_drag(38.0), 1.0, 1e-6));
        assert!(near(eq_q_from_drag(19.0), 4.0, 1e-5));
        assert!(near(eq_q_from_drag(76.0), 0.25, 1e-6));
        assert_eq!(eq_q_from_drag(1.0), 16.0);
        assert_eq!(eq_q_from_drag(-50.0), 16.0);
        assert!(near(eq_q_from_drag(9.5), 16.0, 1e-4));
        assert_eq!(eq_q_from_drag(500.0), 0.1);
    }

    #[test]
    fn eq_edge_drag_moves_an_octave_per_48_px_within_the_param_range() {
        let hp = crate::param_meta::meta(413).unwrap();
        let lp = crate::param_meta::meta(416).unwrap();
        assert!(near(eq_edge_freq_drag(hp, 100.0, 10.0, 58.0), 200.0, 1e-3));
        assert!(near(eq_edge_freq_drag(hp, 100.0, 10.0, -38.0), 50.0, 1e-3));
        assert!(near(eq_edge_freq_drag(lp, 1000.0, 0.0, 24.0), 1414.2136, 1e-2));
        assert_eq!(eq_edge_freq_drag(hp, 100.0, 0.0, -1000.0), 16.0);
        assert_eq!(eq_edge_freq_drag(hp, 100.0, 0.0, 1000.0), 2000.0);
        assert_eq!(eq_edge_freq_drag(lp, 1000.0, 0.0, -1000.0), 200.0);
        assert_eq!(eq_edge_freq_drag(lp, 1000.0, 0.0, 1000.0), 20_000.0);
    }

    #[test]
    fn harmonic_fills_match_the_editor_shapes() {
        let fill = |shape, seed| {
            let mut h = [0.0f32; HARMONIC_BINS];
            harmonic_fill(shape, seed, &mut h);
            h
        };
        let saw = fill(HarmonicShape::Saw, 0);
        assert!(near(saw[0], 1.0, 0.0) && near(saw[1], 0.5, 0.0) && near(saw[31], 1.0 / 32.0, 1e-7));
        let sq = fill(HarmonicShape::Square, 0);
        assert!(near(sq[0], 1.0, 0.0) && sq[1] == 0.0 && near(sq[2], 1.0 / 3.0, 1e-7) && sq[31] == 0.0);
        let sine = fill(HarmonicShape::Sine, 0);
        assert!(sine[0] == 1.0 && sine[1..].iter().all(|&v| v == 0.0));
        let organ = fill(HarmonicShape::Organ, 0);
        assert!(near(organ[0], 0.8, 1e-6) && near(organ[3], 0.59, 1e-6) && organ[4] == 0.0);
        assert!(near(organ[5], 0.45, 1e-6) && organ[6] == 0.0 && near(organ[7], 0.31, 1e-6) && organ[8] == 0.0);
        let formant = fill(HarmonicShape::Formant, 0);
        assert!(near(formant[0], 0.400_68, 1e-4) && near(formant[8], 0.958_38, 1e-4));
        assert_eq!(formant[9], 1.0);
        let (a, b) = (fill(HarmonicShape::Random, 7), fill(HarmonicShape::Random, 99));
        assert_eq!(a, fill(HarmonicShape::Random, 7));
        assert_ne!(a, b);
        assert!(a.iter().chain(&b).all(|v| (0.0..1.0).contains(v)));
        assert!(a.iter().any(|&v| v > 0.2) && a.iter().any(|&v| v < 0.2));
        assert_eq!(HarmonicShape::from_u32(5), Some(HarmonicShape::Random));
        assert_eq!(HarmonicShape::from_u32(6), None);
    }

    #[test]
    fn fx_readouts_keep_their_own_forms() {
        use crate::sidechain::{F_AMOUNT, F_ATTACK, F_GAIN, F_HP, SC_ID_BASE, SC_STRIDE};
        let fx = |id: u32, v: f32| {
            let mut s = String::new();
            fx_readout(meta(id).unwrap(), v, &mut s);
            s
        };
        assert_eq!([fx(2071, 0.0), fx(2071, 0.5), fx(2071, 0.7)], ["LP", "BP", "BP>HP"]);
        assert_eq!([fx(2088, 1.5), fx(2088, 1.25)], ["Dot", "x1.25"]);
        assert_eq!([fx(2143, -0.3), fx(2143, 0.0), fx(2143, 1.0)], ["30L", "C", "100R"]);
        assert_eq!(fx(1462, 4.0), "4.0:1");
        assert_eq!([fx(2138, 20000.0), fx(2138, 1234.0)], ["OFF", "1.23k"]);
        assert_eq!([fx(2139, 20.0), fx(2139, 82.41)], ["OFF", "82.4Hz"]);
        assert_eq!([fx(274, 20.0), fx(274, 440.0)], ["OFF", "440Hz"]);
        assert_eq!([fx(1463, 2.5), fx(1463, 30.0)], ["2.5ms", "30ms"]);
        assert_eq!([fx(1481, 12.0), fx(1481, -12.0)], ["+12Hz", "-12Hz"]);
        assert_eq!(fx(2161, 0.5), "50%");
        let sc = |f: usize, v: f32| fx(SC_ID_BASE + (SC_STRIDE + f) as u32, v);
        assert_eq!([sc(F_AMOUNT, 0.5), sc(F_AMOUNT, -0.5)], ["+50%", "-50%"]);
        assert_eq!([sc(F_ATTACK, 12.0), sc(F_ATTACK, 250.0)], ["12.0ms", "250ms"]);
        assert_eq!([sc(F_GAIN, -3.0), sc(F_HP, 20.0)], ["-3.0dB", "OFF"]);
        assert_eq!(fx(272, 0.5), text(272, 0.5, Readout::Knob));
        assert_eq!(fx(272, f32::NAN), "--");
    }

    #[test]
    fn eq_readouts_and_the_q_handle() {
        let eq = |kind, v: f32| {
            let mut s = String::new();
            eq_readout(kind, v, &mut s);
            s
        };
        assert_eq!(eq(EqReadout::Freq, 82.41), "82.4 Hz");
        assert_eq!(eq(EqReadout::Freq, 440.0), "440 Hz");
        assert_eq!(eq(EqReadout::Freq, 1234.0), "1.23 kHz");
        assert_eq!(eq(EqReadout::Freq, 12340.0), "12.3 kHz");
        assert_eq!(
            [eq(EqReadout::Gain, 0.0), eq(EqReadout::Gain, -3.25)],
            ["+0.0 dB", "-3.3 dB"]
        );
        assert_eq!(eq(EqReadout::Threshold, -60.0), "Silence");
        assert_eq!(eq(EqReadout::Threshold, -24.0), "-24.0 dB");
        assert_eq!(eq(EqReadout::Time, 0.0), "Auto");
        assert_eq!(
            [eq(EqReadout::Time, 2.5), eq(EqReadout::Time, 120.0)],
            ["2.5 ms", "120 ms"]
        );
        assert_eq!(EqReadout::from_u32(3), Some(EqReadout::Time));
        assert_eq!(EqReadout::from_u32(4), None);
        assert_eq!((meter_db(0.0), meter_db(1.0)), (-96.0, 0.0));
        assert_eq!(
            (eq_q_handle_dist(4.0), eq_q_handle_dist(0.1), eq_q_handle_dist(16.0)),
            (19.0, 54.0, 14.0)
        );
        assert_eq!(eq_q_from_drag(eq_q_handle_dist(4.0)), 4.0);
    }

    #[test]
    fn history_keys_need_ctrl_or_cmd_and_stay_out_of_text_fields() {
        assert_eq!(history_key("z", KEY_CTRL), HistoryKey::Undo);
        assert_eq!(history_key("Z", KEY_META), HistoryKey::Undo);
        assert_eq!(history_key("Z", KEY_CTRL | KEY_SHIFT), HistoryKey::Redo);
        assert_eq!(history_key("z", KEY_META | KEY_SHIFT), HistoryKey::Redo);
        assert_eq!(history_key("y", KEY_CTRL), HistoryKey::Redo);
        assert_eq!(history_key("y", KEY_META), HistoryKey::None);
        assert_eq!(history_key("z", 0), HistoryKey::None);
        assert_eq!(history_key("z", KEY_SHIFT), HistoryKey::None);
        assert_eq!(history_key("z", KEY_CTRL | KEY_ALT), HistoryKey::None);
        assert_eq!(history_key("z", KEY_CTRL | KEY_IN_TEXT), HistoryKey::None);
        assert_eq!(history_key("x", KEY_CTRL), HistoryKey::None);
    }

    #[test]
    fn an_edited_preset_name_ends_in_a_star() {
        let mut s = String::new();
        preset_label("Copper Line", true, &mut s);
        assert_eq!(s, "Copper Line *");
        s.clear();
        preset_label("Copper Line", false, &mut s);
        assert_eq!(s, "Copper Line");
    }

    #[test]
    fn starting_audio_does_not_start_the_transport() {
        assert_eq!(start_action(false, false), StartAction::AudioOnly);
        assert_eq!(start_action(false, true), StartAction::AudioOnly);
        assert_eq!(start_action(true, false), StartAction::Play);
        assert_eq!(start_action(true, true), StartAction::Stop);
    }

    #[test]
    fn shell_readout_helpers_format_sizes_durations_bpm_and_packs() {
        let mut s = String::new();
        bytes_text(0.0, &mut s);
        assert_eq!(s, "0 MB");
        s.clear();
        bytes_text(5_200_000.0, &mut s);
        assert_eq!(s, "5 MB");
        s.clear();
        bytes_text(1_250_000_000.0, &mut s);
        assert_eq!(s, "1.3 GB");
        s.clear();
        bytes_text(f64::NAN, &mut s);
        assert_eq!(s, "0 MB");

        s.clear();
        mb_text(1_572_864.0, 1, &mut s);
        assert_eq!(s, "1.5 MB");
        s.clear();
        mb_text(3_145_728.0, 0, &mut s);
        assert_eq!(s, "3 MB");

        s.clear();
        seconds_text(1.234, 2, true, &mut s);
        assert_eq!(s, "1.23 s");
        s.clear();
        seconds_text(4.56, 1, false, &mut s);
        assert_eq!(s, "4.6s");
        s.clear();
        seconds_text(-2.0, 2, true, &mut s);
        assert_eq!(s, "0.00 s");

        s.clear();
        bpm_text(120.0, &mut s);
        assert_eq!(s, "120");
        s.clear();
        bpm_text(128.46, &mut s);
        assert_eq!(s, "128.5");
        s.clear();
        bpm_text(f64::NAN, &mut s);
        assert_eq!(s, "--");

        assert_eq!(pack_id_of_item(12034), 12);
        assert_eq!(pack_id_of_item(999), 0);
    }
}
