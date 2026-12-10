//! What the web shell reads as ready-made JSON from the page's own wasm instance: every name, id, option list,
//! record layout and param row it uses (`shell_tables`), and the controls of an oscillator panel
//! (`osc_panel_json`). Text goes through a buffer of its own (`shell_text_ptr`).

use crate::tables::PARAM_KINDS;
use crate::ui_tables::{label_lists, op_ids, LAYOUTS, SOURCE_MENU};
use bass_synth_dsp::dynamic_eq::{BAND_SLOPES_DB, EDGE_SLOPES_DB};
use bass_synth_dsp::factory_fx::FX_MODULE_PRESETS;
use bass_synth_dsp::filter::{FILTER_MENU_ORDER, FILTER_TYPE_INFO};
use bass_synth_dsp::fx::fx_switch_spec;
use bass_synth_dsp::knob::shortest;
use bass_synth_dsp::labels::{SC_AUDIO_SOURCE, SC_TARGET};
use bass_synth_dsp::modulation::is_mod_dest;
use bass_synth_dsp::param_meta::{param_table, FX_MODULE_NAMES, UNITS};
use bass_synth_dsp::{dest_groups, param_ids};
use std::cell::RefCell;
use std::fmt::Write;
use std::sync::OnceLock;

thread_local! {
    static SHELL_TEXT: RefCell<String> = const { RefCell::new(String::new()) };
}

pub(crate) fn put_shell(s: String) -> usize {
    SHELL_TEXT.with(|b| {
        *b.borrow_mut() = s;
        b.borrow().len()
    })
}

/// Bytes of the last JSON text an export wrote; valid until the next one.
#[no_mangle]
pub extern "C" fn shell_text_ptr() -> *const u8 {
    SHELL_TEXT.with(|b| b.borrow().as_ptr())
}

/// `s` as a JSON string.
pub(crate) fn jstr(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// `x` as a JSON number (shortest decimal that reads back to it), null when not finite.
pub(crate) fn jnum(out: &mut String, x: f64) {
    if x.is_finite() {
        let _ = write!(out, "{x}");
    } else {
        out.push_str("null");
    }
}

fn jlist<T>(out: &mut String, items: impl IntoIterator<Item = T>, mut each: impl FnMut(&mut String, T)) {
    out.push('[');
    for (i, it) in items.into_iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        each(out, it);
    }
    out.push(']');
}

fn jkey(out: &mut String, first: bool, key: &str) {
    if !first {
        out.push(',');
    }
    jstr(out, key);
    out.push(':');
}

fn strs<'a>(out: &mut String, items: impl IntoIterator<Item = &'a str>) {
    jlist(out, items, jstr);
}

fn nums(out: &mut String, items: impl IntoIterator<Item = f64>) {
    jlist(out, items, jnum);
}

/// `{ group: { name: id } }`, groups and names in the order the tables list them.
fn ids(out: &mut String) {
    let mut all = param_ids::exported();
    all.extend(op_ids());
    let mut groups: Vec<(&str, Vec<(&str, u32)>)> = Vec::new();
    for (g, n, v) in all {
        match groups.iter_mut().find(|e| e.0 == g) {
            Some(e) => e.1.push((n, v)),
            None => groups.push((g, vec![(n, v)])),
        }
    }
    out.push('{');
    for (i, (g, names)) in groups.iter().enumerate() {
        jkey(out, i == 0, g);
        out.push('{');
        for (k, &(n, v)) in names.iter().enumerate() {
            jkey(out, k == 0, n);
            jnum(out, v as f64);
        }
        out.push('}');
    }
    out.push('}');
}

/// `{ id: { id, min, max, default, step, taper, name, unit, type, log, mod, fxSwitch } }`.
fn param_meta(out: &mut String) {
    out.push('{');
    for (i, m) in param_table().iter().enumerate() {
        jkey(out, i == 0, &m.id.to_string());
        let unit = if UNITS.contains(&m.unit) { m.unit } else { "" };
        let _ = write!(out, "{{\"id\":{}", m.id);
        for (k, v) in [("min", m.min), ("max", m.max), ("default", m.default), ("step", m.step)] {
            jkey(out, false, k);
            jnum(out, shortest(v));
        }
        let _ = write!(out, ",\"taper\":{},\"name\":", m.taper as u32);
        jstr(out, &m.name);
        out.push_str(",\"unit\":");
        jstr(out, unit);
        out.push_str(",\"type\":");
        jstr(out, PARAM_KINDS[m.kind as usize]);
        let _ = write!(
            out,
            ",\"log\":{},\"mod\":{},\"fxSwitch\":{}}}",
            m.log,
            is_mod_dest(m.id),
            fx_switch_spec(m.id).is_some()
        );
    }
    out.push('}');
}

fn filter_type(out: &mut String, id: u8) {
    let info = &FILTER_TYPE_INFO[id as usize];
    let _ = write!(out, "{{\"id\":{id},\"name\":");
    jstr(out, info.name);
    out.push_str(",\"v\":");
    jstr(out, info.var);
    out.push('}');
}

/// `[{ label, types: [{ id, name, v }] }]`: runs of the filter menu order that share a group label.
fn filter_groups(out: &mut String) {
    let mut runs: Vec<(&str, Vec<u8>)> = Vec::new();
    for &id in FILTER_MENU_ORDER.iter() {
        let label = FILTER_TYPE_INFO[id as usize].group;
        match runs.last_mut() {
            Some(r) if r.0 == label => r.1.push(id),
            _ => runs.push((label, vec![id])),
        }
    }
    jlist(out, runs, |o, (label, types)| {
        o.push_str("{\"label\":");
        jstr(o, label);
        o.push_str(",\"types\":");
        jlist(o, types, filter_type);
        o.push('}');
    });
}

fn build() -> String {
    let mut o = String::with_capacity(1 << 20);
    o.push_str("{\"ids\":");
    ids(&mut o);
    o.push_str(",\"labels\":{");
    for (i, (key, labels)) in label_lists().iter().enumerate() {
        jkey(&mut o, i == 0, key);
        strs(&mut o, labels.iter().map(String::as_str));
    }
    o.push_str("},\"layouts\":{");
    for (i, (name, fields)) in LAYOUTS.iter().enumerate() {
        jkey(&mut o, i == 0, name);
        strs(&mut o, fields.iter().copied());
    }
    o.push_str("},\"paramMeta\":");
    param_meta(&mut o);
    o.push_str(",\"fxModuleNames\":");
    strs(&mut o, FX_MODULE_NAMES);
    o.push_str(",\"tele\":{");
    for (i, (k, v)) in bass_synth_dsp::telemetry::LAYOUT.iter().enumerate() {
        jkey(&mut o, i == 0, k);
        jnum(&mut o, *v as f64);
    }
    o.push_str("},\"filterTypeNames\":");
    strs(&mut o, FILTER_TYPE_INFO.iter().map(|i| i.name));
    o.push_str(",\"filterTypeGroups\":");
    filter_groups(&mut o);
    o.push_str(",\"filterTypeOrder\":");
    jlist(&mut o, FILTER_MENU_ORDER, filter_type);
    o.push_str(",\"fxModulePresets\":");
    jlist(&mut o, FX_MODULE_PRESETS.iter().enumerate(), |o, (index, p)| {
        let _ = write!(o, "{{\"index\":{index},\"module\":{},\"name\":", p.module);
        jstr(o, p.name);
        o.push('}');
    });
    o.push_str(",\"eqEdgeSlopes\":");
    nums(&mut o, EDGE_SLOPES_DB.iter().map(|&s| s as f64));
    o.push_str(",\"eqBandSlopes\":");
    nums(&mut o, BAND_SLOPES_DB.iter().map(|&s| s as f64));
    o.push_str(",\"modDestGroups\":");
    jlist(&mut o, dest_groups::mod_dest_groups(), |o, (label, ids)| {
        o.push('[');
        jstr(o, &label);
        o.push(',');
        nums(o, ids.iter().map(|&id| id as f64));
        o.push(']');
    });
    o.push_str(",\"scTargetNames\":");
    jlist(&mut o, SC_TARGET.chunks_exact(2), |o, pair| {
        strs(o, pair.iter().copied())
    });
    o.push_str(",\"scAudioSources\":");
    jlist(&mut o, SC_AUDIO_SOURCE.iter().enumerate(), |o, (i, name)| {
        let _ = write!(o, "[{i},");
        jstr(o, name);
        o.push(']');
    });
    o.push_str(",\"modSourceOrder\":");
    nums(&mut o, SOURCE_MENU.iter().map(|&s| s as f64));
    let _ = write!(o, ",\"modSlotCount\":{}}}", crate::matrix::mod_slot_count());
    o
}

fn tables() -> &'static str {
    static DOC: OnceLock<String> = OnceLock::new();
    DOC.get_or_init(build)
}

/// The tables as one JSON document (built once); returns its byte length, read at `shell_tables_ptr`.
#[no_mangle]
pub extern "C" fn shell_tables_len() -> usize {
    tables().len()
}

#[no_mangle]
pub extern "C" fn shell_tables_ptr() -> *const u8 {
    tables().as_ptr()
}

/// Controls of oscillator `osc` in mode `mode` (`bass_synth_dsp::osc_panel`) in display order, as a JSON list of
/// `{ kind, id, size, accent, pane, label, options }` (options: the option list key of a menu) into the shell text
/// buffer; returns the byte length.
#[no_mangle]
pub extern "C" fn osc_panel_json(osc: u32, mode: u32) -> usize {
    let mut o = String::new();
    let fields = LAYOUTS
        .iter()
        .find(|l| l.0 == "OSC_PANEL_ITEM")
        .map_or(&[][..], |l| l.1);
    let n = crate::osc_panel::osc_panel_layout(osc, mode) as usize;
    let rec = unsafe { core::slice::from_raw_parts(crate::osc_panel::osc_panel_ptr(), n * fields.len()) }.to_vec();
    jlist(&mut o, 0..n, |o, i| {
        o.push('{');
        for (k, f) in fields.iter().enumerate() {
            jkey(o, k == 0, f);
            jnum(o, rec[i * fields.len() + k] as f64);
        }
        for (what, key) in ["label", "options"].iter().enumerate() {
            let len = crate::osc_panel::osc_panel_text(osc, mode, i as u32, what as u32);
            let text = unsafe { core::slice::from_raw_parts(crate::ui_law::ui_text_ptr(), len) };
            jkey(o, false, key);
            jstr(o, &String::from_utf8_lossy(text));
        }
        o.push('}');
    });
    put_shell(o)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shell_text(len: usize) -> String {
        unsafe { String::from_utf8_lossy(core::slice::from_raw_parts(shell_text_ptr(), len)).into_owned() }
    }

    fn doc() -> String {
        unsafe {
            String::from_utf8_lossy(core::slice::from_raw_parts(shell_tables_ptr(), shell_tables_len())).into_owned()
        }
    }

    #[test]
    fn json_strings_and_numbers_are_escaped() {
        let mut o = String::new();
        jstr(&mut o, "a\"b\\c\nd\u{1}é");
        assert_eq!(o, "\"a\\\"b\\\\c\\nd\\u0001é\"");
        let mut o = String::new();
        nums(&mut o, [0.707, 20_000.0, -24.0, f64::NAN, 0.0000001]);
        assert_eq!(o, "[0.707,20000,-24,null,0.0000001]");
    }

    #[test]
    fn param_rows_carry_meta_and_flags() {
        let d = doc();
        let m = bass_synth_dsp::param_meta::meta(403).unwrap();
        let row = format!(
            "\"403\":{{\"id\":403,\"min\":-24,\"max\":24,\"default\":{},\"step\":0.1,\"taper\":0,\"name\":\"EQ Input Gain\",\"unit\":\"dB\",\"type\":\"float\",",
            shortest(m.default)
        );
        assert!(d.contains(&row), "{row}");
        let rows = d.matches("\"fxSwitch\":true").count() + d.matches("\"fxSwitch\":false").count();
        assert_eq!(rows, param_table().len());
    }

    #[test]
    fn the_document_holds_every_table_the_shell_reads() {
        let d = doc();
        assert!(d.starts_with("{\"ids\":{\"PARAM_ID\":{\"MASTER_GAIN\":0,"));
        assert!(d.ends_with(&format!(",\"modSlotCount\":{}}}", crate::matrix::mod_slot_count())));
        for key in [
            "\"labels\":{\"WT_BANK\":[",
            "\"NOTE\":[\"C-1\",",
            "\"EQ_BAND_COLOR\":[\"#8f6ce0\",",
            "\"layouts\":{\"CURVE_VIEW\":[\"line\",\"points\",\"handles\",\"dragged\",\"handle\"]",
            "\"fxModuleNames\":[\"Distortion\",",
            "\"tele\":{\"spectrum\":",
            "\"modDestGroups\":[[\"Global & Macros\",[",
            "\"scTargetNames\":[[\"Wet\",\"Drive\"],[\"Wet\",\"Detune\"],",
            "\"scAudioSources\":[[0,\"Own input\"],[1,\"Previous module\"],",
            "\"modSourceOrder\":[1,2,3,14,4,",
            "\"SC_F\":{\"MODE\":0,",
            "\"KNOB_TIME\":{\"HOLD_MS\":520}",
        ] {
            assert!(d.contains(key), "{key}");
        }
        let first = FILTER_MENU_ORDER[0] as usize;
        let t = format!(
            "\"filterTypeOrder\":[{{\"id\":{first},\"name\":\"{}\",\"v\":\"{}\"}}",
            FILTER_TYPE_INFO[first].name, FILTER_TYPE_INFO[first].var
        );
        assert!(d.contains(&t), "{t}");
        let g = format!(
            "\"filterTypeGroups\":[{{\"label\":\"{}\",\"types\":[{{\"id\":{first},",
            FILTER_TYPE_INFO[first].group
        );
        assert!(d.contains(&g), "{g}");
        assert!(d.contains(&format!("\"filterTypeNames\":[\"{}\",", FILTER_TYPE_INFO[0].name)));
        let p = &FX_MODULE_PRESETS[0];
        assert!(d.contains(&format!(
            "\"fxModulePresets\":[{{\"index\":0,\"module\":{},\"name\":",
            p.module
        )));
    }

    #[test]
    fn filter_groups_cover_the_menu_order() {
        let mut o = String::new();
        filter_groups(&mut o);
        let mut flat = String::new();
        jlist(&mut flat, FILTER_MENU_ORDER, filter_type);
        assert_eq!(o.matches("\"id\":").count(), FILTER_MENU_ORDER.len());
        assert_eq!(flat.matches("\"id\":").count(), FILTER_MENU_ORDER.len());
    }

    #[test]
    fn osc_panels_list_their_controls_with_labels() {
        let text = shell_text(osc_panel_json(1, 2));
        assert!(text.starts_with("[{\"kind\":"));
        assert!(text.contains("\"id\":2520,"));
        assert!(text.contains("\"label\":\"SCAN\""));
        assert!(text.contains("\"options\":\"GRAIN_LOOP\""));
        let items = crate::osc_panel::osc_panel_layout(1, 2) as usize;
        assert_eq!(text.matches("\"pane\":").count(), items);
    }

    #[test]
    fn the_spectral_panel_carries_the_band_knobs_and_smooth() {
        let text = shell_text(osc_panel_json(0, 3));
        for (id, label) in [(5764, "LO"), (5765, "HI"), (5766, "SMOOTH")] {
            assert!(
                text.contains(&format!("\"id\":{id},")) && text.contains(&format!("\"label\":\"{label}\"")),
                "{label}"
            );
        }
        assert!(text.contains("\"label\":\"BAND\""));
        assert!(!shell_text(osc_panel_json(0, 2)).contains("\"id\":5764,"));
    }
}
