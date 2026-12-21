//! Engine tables that name things for the UI: factory presets, parameter ids, option labels, note names and the
//! modulation destination menu. `tables.rs` serves them through `engine_table_ptr` and friends.

use bass_synth_dsp::dynamic_eq::NUM_EQ_BANDS;
use bass_synth_dsp::labels::{note_name, LISTS, MOD_SOURCE};
use bass_synth_dsp::lfo_edit::LfoEditOp as Op;
use bass_synth_dsp::modulation::{NUM_ENVS, NUM_LFOS, NUM_MACROS};
use bass_synth_dsp::osc_opts::{PANEL_OPTIONS, PANEL_UNISON, W_KNOB, W_SELECT, W_TOGGLE};
use bass_synth_dsp::{dest_groups, param_ids, presets};

/// Text: "name\tcategory" per factory preset, in preset index order.
pub const T_PRESETS: u32 = 16;
/// Text: "GROUP.NAME" per id (`PARAM_ID.BPM`, `SEQ_ID.ARP_ON`) or op code (`LFO_OP.Paint`); numbers: the ids.
pub const T_PARAM_IDS: u32 = 17;
/// Text: "KEY\tlabel\tlabel..." per option list; "NOTE" holds the names of MIDI notes 0..127.
pub const T_LABELS: u32 = 18;
/// Text: group labels in menu order; numbers: (destination id, group index) pairs.
pub const T_MOD_DEST_GROUPS: u32 = 19;
/// Text: "NAME\tfield\tfield..." per float record the engine hands the page, fields in buffer order.
pub const T_LAYOUTS: u32 = 20;
pub const TABLE_END: usize = 21;

pub type TableData = (Vec<f64>, String);

fn presets_table() -> TableData {
    let rows: Vec<String> = presets::factory()
        .iter()
        .map(|p| format!("{}\t{}", p.name, p.category))
        .collect();
    (Vec::new(), rows.join("\n"))
}

const LFO_OPS: [(&str, Op); 23] = [
    ("Paint", Op::Paint),
    ("AddPoint", Op::AddPoint),
    ("RemovePoints", Op::RemovePoints),
    ("MovePoint", Op::MovePoint),
    ("CurveDrag", Op::CurveDrag),
    ("CurveReset", Op::CurveReset),
    ("FlipH", Op::FlipH),
    ("FlipV", Op::FlipV),
    ("Shift", Op::Shift),
    ("SnapAll", Op::SnapAll),
    ("Grid", Op::Grid),
    ("Select", Op::Select),
    ("SelectRect", Op::SelectRect),
    ("Random", Op::Random),
    ("Loopback", Op::Loopback),
    ("LoopbackAtSelection", Op::LoopbackAtSelection),
    ("ClearLoopback", Op::ClearLoopback),
    ("StartAtSelection", Op::StartAtSelection),
    ("WavetableToLfo", Op::WavetableToLfo),
    ("AssignBus", Op::AssignBus),
    ("Default", Op::Default),
    ("SetSync", Op::SetSync),
    ("ToggleRateOpt", Op::ToggleRateOpt),
];

/// Float records in the buffers the page reads and writes; a record is as long as its field list.
/// LFO view (`lfo_edit::lfo_view`): one LFO_VIEW, `points` LFO_POINTs, `points - 1` handle (x, y) pairs,
/// `linePairs` (x, y) pairs, `outputLen` samples. LFO shape blob: one LFO_SHAPE, `points` CURVE_POINTs.
/// Slot curve blob: one MOD_CURVE, `points` CURVE_POINTs. Rate menu: one LFO_RATE_MENU, `count` LFO_RATEs.
/// KNOB_ROUTE `flags` holds the ROUTE_FLAG bits. Patch inspection: one PATCH_HEAD, `locks` lock ids.
/// Curve editor view (`curve_edit::CurveEdit::view`): one CURVE_VIEW, `line` CURVE_XYs, `points` CURVE_XYs,
/// `handles` CURVE_HANDLEs.
/// Arp pattern graph (`arp_graph::ArpGraph::view`): one ARP_GRAPH, `lines` ARP_GRAPH_LINEs, `notes`
/// ARP_GRAPH_NOTEs.
pub(crate) const LAYOUTS: [(&str, &[&str]); 23] = [
    ("CURVE_VIEW", &["line", "points", "handles", "dragged", "handle"]),
    ("ARP_GRAPH", &["ticks", "lo", "hi", "lines", "notes", "dragged"]),
    ("ARP_GRAPH_LINE", &["x0", "y0", "x1", "y1", "kind"]),
    ("ARP_GRAPH_NOTE", &["x", "y", "w", "h", "accent", "row"]),
    ("CURVE_XY", &["x", "y"]),
    ("CURVE_HANDLE", &["x", "y", "on"]),
    (
        "LFO_VIEW",
        &[
            "points",
            "linePairs",
            "outputLen",
            "on",
            "gridX",
            "gridY",
            "loopX",
            "phase",
            "type",
            "selected",
        ],
    ),
    (
        "LFO_POINT",
        &["x", "y", "c", "sel", "busX", "busY", "busC", "yLo", "yHi", "xLo", "xHi"],
    ),
    ("LFO_SHAPE", &["version", "gridX", "gridY", "points"]),
    ("LFO_RATE_MENU", &["count", "cur"]),
    ("LFO_RATE", &["div", "tripDot"]),
    ("CURVE_POINT", &["x", "y", "c"]),
    (
        "MOD_CURVE",
        &["on", "rise", "fall", "link", "delay", "delaySync", "points"],
    ),
    ("MOD_RING", &["id", "lo", "hi", "cur", "src", "active"]),
    (
        "KNOB_ROUTE",
        &["dest", "slot", "src", "depth", "bipolar", "lo", "hi", "flags", "others"],
    ),
    ("MIDI_ROW", &["kind", "a", "b", "c"]),
    ("PARAM_VALUE", &["id", "value"]),
    ("PATCH_HEAD", &["presetIndex", "hasLocks", "locks"]),
    ("CLIP_NOTE", &["s", "l", "p", "v", "sel"]),
    ("OSC_ROW", &["id", "label", "widget", "list"]),
    ("OSC_PANEL_ITEM", &["kind", "id", "size", "accent", "pane"]),
    ("DISPLAY_ITEM", &["shape", "x0", "y0", "x1", "y1", "style", "level"]),
    (
        "PARAM_ROW",
        &["id", "min", "max", "default", "step", "unit", "flags", "taper"],
    ),
];
const ROUTE_FLAGS: [&str; 4] = ["bypassed", "negative", "selected", "hasAux"];
/// Source ids the source menu lists first: envelopes, LFOs, macros, then the key sources.
pub(crate) const SOURCE_MENU: [u32; 27] = [
    1, 2, 3, 14, 4, 5, 6, 7, 15, 16, 17, 18, 19, 20, 8, 9, 10, 11, 21, 22, 23, 24, 12, 13, 25, 26, 27,
];

/// Colours of the dynamic EQ bands, in band order.
pub(crate) const EQ_BAND_COLORS: [&str; NUM_EQ_BANDS] = [
    "#8f6ce0", "#4f7be6", "#2fa3c4", "#3ca668", "#89b842", "#c99c3c", "#cf5955",
];
/// Sidechain field offsets within a module (`sidechain::F_*`).
const SC_FIELDS: [(&str, usize); 16] = {
    use bass_synth_dsp::sidechain::*;
    [
        ("MODE", F_MODE),
        ("SRC", F_SRC),
        ("AMOUNT", F_AMOUNT),
        ("ATTACK", F_ATTACK),
        ("RELEASE", F_RELEASE),
        ("HP", F_HP),
        ("LP", F_LP),
        ("TARGET", F_TARGET),
        ("LISTEN", F_LISTEN),
        ("GAIN", F_GAIN),
        ("DURATION", F_DURATION),
        ("SHAPE", F_SHAPE),
        ("DEPTH", F_DEPTH),
        ("RECOVERY", F_RECOVERY),
        ("SMOOTH", F_SMOOTH),
        ("THRESH", F_THRESH),
    ]
};

/// (group, name, number) of the op codes, flags, counts and buffer sizes the page uses by name.
pub(crate) fn op_ids() -> Vec<(&'static str, &'static str, u32)> {
    let lfo = LFO_OPS.iter().map(|&(n, op)| ("LFO_OP", n, op as u32));
    let rack = crate::tables::FX_RACK_OPS
        .iter()
        .zip(0u32..)
        .map(|(&n, i)| ("FX_RACK_OP", n, i));
    let slot = crate::tables::FX_SLOT_OPS
        .iter()
        .zip(0u32..)
        .map(|(&n, i)| ("FX_SLOT_OP", n, i))
        .chain([
            ("FX_SLOT", "KIND", 255),
            ("FX_SLOT", "COPY", bass_synth_dsp::fx_rack::SLOT_COPY as u32),
            ("FX_SLOT", "BYPASSED", bass_synth_dsp::fx_rack::SLOT_BYPASSED as u32),
            (
                "COUNT",
                "FX_SLOTS_MAX",
                (bass_synth_dsp::fx::FX_MODULES + bass_synth_dsp::fx::slots::MAX_COPIES) as u32,
            ),
        ]);
    let eq = crate::EQ_ACTIONS.iter().zip(0u32..).map(|(&n, i)| ("EQ_ACTION", n, i));
    let midi = crate::midi::ROW_KINDS
        .iter()
        .zip(1u32..)
        .map(|(&n, i)| ("MIDI_EVENT", n, i));
    let flags = ROUTE_FLAGS
        .iter()
        .zip(0u32..)
        .map(|(&n, bit)| ("ROUTE_FLAG", n, 1u32 << bit));
    let kinds = crate::tables::PARAM_KINDS
        .iter()
        .zip(0u32..)
        .map(|(&n, i)| ("PARAM_KIND", n, i));
    let row_flags = crate::tables::PARAM_FLAGS
        .iter()
        .map(|&(n, bits)| ("PARAM_FLAG", n, bits as u32));
    let menu = SOURCE_MENU
        .iter()
        .map(|&id| ("MOD_SOURCE_MENU", MOD_SOURCE[id as usize], id));
    let widgets = [("KNOB", W_KNOB), ("SELECT", W_SELECT), ("TOGGLE", W_TOGGLE)]
        .into_iter()
        .map(|(n, w)| ("OSC_WIDGET", n, w as u32));
    let panels = [("UNISON", PANEL_UNISON), ("OPTIONS", PANEL_OPTIONS)]
        .into_iter()
        .map(|(n, p)| ("OSC_PANEL", n, p));
    let sizes = [
        ("COUNT", "ENVS", NUM_ENVS),
        ("COUNT", "LFOS", NUM_LFOS),
        ("COUNT", "MACROS", NUM_MACROS),
        ("SIZE", "EQ_BANDS", NUM_EQ_BANDS),
        ("SIZE", "CURVE_BINS", crate::BAND_CURVE_LEN),
        ("SIZE", "FILTER_CURVE", crate::FILTER_CURVE_LEN),
        ("SIZE", "WT_PREVIEW", crate::WT_PREVIEW_LEN),
        ("SIZE", "WT_TABLE", crate::WT_TABLE_LEN),
        ("SIZE", "WT_HARMONICS", crate::WT_HARMONICS),
        ("SIZE", "HARM_FRAMES", bass_synth_dsp::osc_view::HARM_FRAMES),
        ("SIZE", "HARM_BINS", bass_synth_dsp::osc_view::HARM_BINS),
        ("SIZE", "HARM_MENU", bass_synth_dsp::osc_view::HARM_MENU),
        ("SIZE", "PATCH_HEAD", crate::patch_file::INSPECT_LEN),
        ("SIZE", "PATH_MAX", crate::formats::MAX_PATH),
        ("SIZE", "MIDITOOL_PARAMS", crate::MT_PARAMS),
        ("SIZE", "MIDITOOL_NOTES", crate::MT_MAX_NOTES),
    ];
    let sizes = sizes.into_iter().map(|(g, n, v)| (g, n, v as u32));
    let wte = bass_synth_dsp::osc_view::WTE_GROUPS
        .iter()
        .map(|&(n, op)| ("SIZE", n, op as u32))
        .chain([
            ("SIZE", "WTE_OPS", bass_synth_dsp::osc_view::WTE_OPS.len() as u32),
            (
                "SIZE",
                "WTE_MAX_FRAMES",
                bass_synth_dsp::osc_view::WTE_MAX_FRAMES as u32,
            ),
            ("SIZE", "WTE_CYCLE", bass_synth_dsp::osc_view::WTE_CYCLE as u32),
        ]);
    let sizes = sizes.chain(wte);
    use bass_synth_dsp::{osc_panel as op, osc_view as ov};
    let named = |group: &'static str, names: &'static [&'static str]| {
        names.iter().zip(0u32..).map(move |(&n, i)| (group, n, i))
    };
    use bass_synth_formats::preset_browser as pb;
    let browser = named("PB_ACTION", &pb::ACTIONS)
        .chain(named("PB_EDIT", &pb::EDITS))
        .chain(named("PB_KIND", &pb::KINDS))
        .chain(pb::FLAGS.iter().map(|&(n, f)| ("PB_FLAG", n, f)));
    let display = named("PANEL_KIND", &op::PANEL_KINDS)
        .chain(named("PANEL_STATE", &op::ITEM_STATES))
        .chain(named("DISPLAY_SHAPE", &ov::SHAPES))
        .chain(named("DISPLAY_STYLE", &ov::STYLES))
        .chain(named("POINTER", &ov::POINTERS))
        .chain(named("GESTURE", &ov::GESTURES))
        .chain(named("WTE_TEXT", &ov::WTE_TEXTS))
        .chain(named("ARP_PANE", &crate::seq_text::ARP_PANES))
        .chain(named("FX_DRAW", &bass_synth_ui::fx_view::OPS))
        .chain([("FX_DRAW", "RECORD", bass_synth_ui::fx_view::RECORD as u32)])
        .chain(named("FX_STYLE", &bass_synth_ui::fx_view::STYLES))
        .chain(named("FX_DISP", &bass_synth_ui::fx_view::DISPS))
        .chain(named("FX_SC_PART", &bass_synth_ui::fx_view::SC_PARTS));
    use bass_synth_dsp::curve_edit as ce;
    use bass_synth_dsp::matrix as mx;
    let curve = [
        ("CURVE_GESTURE", "down", ce::GESTURE_DOWN),
        ("CURVE_GESTURE", "move", ce::GESTURE_MOVE),
        ("CURVE_GESTURE", "up", ce::GESTURE_UP),
        ("CURVE_GESTURE", "double", ce::GESTURE_DOUBLE),
        ("CURVE_GESTURE", "init", ce::GESTURE_INIT),
        ("CURVE_FLAG", "all", ce::FLAG_ALL),
        ("CURVE_FLAG", "touch", ce::FLAG_TOUCH),
        ("CURVE_FIELD", "on", mx::CURVE_FIELD_ON as u32),
        ("CURVE_FIELD", "rise", mx::CURVE_FIELD_RISE as u32),
        ("CURVE_FIELD", "fall", mx::CURVE_FIELD_FALL as u32),
        ("CURVE_FIELD", "link", mx::CURVE_FIELD_LINK as u32),
        ("CURVE_FIELD", "delay", mx::CURVE_FIELD_DELAY as u32),
        ("CURVE_FIELD", "sync", mx::CURVE_FIELD_SYNC as u32),
        ("CURVE_TARGET", "velo", bass_synth_dsp::key_curves::KEY_VELO as u32),
        ("CURVE_TARGET", "note", bass_synth_dsp::key_curves::KEY_NOTE as u32),
    ];
    use bass_synth_dsp::knob as kb;
    let sc = SC_FIELDS.iter().map(|&(n, f)| ("SC_F", n, f as u32));
    let knob = named("KNOB_PRESS", &kb::PRESS_NAMES)
        .chain(named("KNOB_MOVE", &kb::MOVE_NAMES))
        .chain(named("KNOB_KEY", &kb::KEY_NAMES))
        .chain(named("KNOB_GESTURE", &bass_synth_dsp::knob::GESTURE_NAMES))
        .chain([
            ("WHEEL", "PITCH", crate::knob::WHEEL_PITCH),
            ("WHEEL", "MOD", crate::knob::WHEEL_MOD),
        ])
        .chain([
            ("EQ_AXIS", "GAIN", bass_synth_ui::eq_view::AXIS_GAIN),
            ("EQ_AXIS", "SPEC", bass_synth_ui::eq_view::AXIS_SPEC),
            ("EQ_AXIS", "FREQ_GRID", bass_synth_ui::eq_view::AXIS_FREQ_GRID),
            ("EQ_AXIS", "FREQ_LABEL", bass_synth_ui::eq_view::AXIS_FREQ_LABEL),
        ])
        .chain(crate::snapshot::HEAD_FIELDS.iter().map(|&(n, i)| ("SNAP", n, i as u32)))
        .chain([("SNAP", "HEAD", crate::snapshot::SNAP_HEAD as u32)])
        .chain([
            ("KNOB_FLAG", "shift", kb::FLAG_SHIFT),
            ("KNOB_FLAG", "reset", kb::FLAG_RESET),
            ("KNOB_FLAG", "touch", kb::FLAG_TOUCH),
            ("KNOB_FLAG", "secondary", kb::FLAG_SECONDARY),
            ("KNOB_FLAG", "typed", kb::FLAG_TYPED),
            ("KNOB_TIME", "HOLD_MS", kb::HOLD_MS),
            ("VIEW_WATCH", "TELEMETRY", crate::view::WATCH_TELEMETRY),
            ("VIEW_WATCH", "OSC", crate::view::WATCH_OSC),
        ]);
    use bass_synth_dsp::ui_law::Readout;
    let readout = [
        ("KNOB", Readout::Knob),
        ("FADER", Readout::Fader),
        ("LEVEL", Readout::Level),
    ]
    .into_iter()
    .map(|(n, r)| ("READOUT", n, r as u32));
    use bass_synth_dsp::clip_rec as cr;
    let clip_rec = [
        ("CLIP_REC_OP", "SYNC", cr::OP_SYNC),
        ("CLIP_REC_OP", "REC", cr::OP_REC),
        ("CLIP_REC_OP", "KEEP", cr::OP_KEEP),
        ("CLIP_REC_OP", "UNDO", cr::OP_UNDO),
        ("CLIP_REC_OP", "MODE", cr::OP_MODE),
        ("CLIP_REC_OP", "METRO", cr::OP_METRO),
        ("CLIP_REC_OP", "COUNT_IN", cr::OP_COUNT_IN),
        ("CLIP_REC_FX", "PUSH_UNDO", cr::FX_PUSH_UNDO),
        ("CLIP_REC_FX", "ENGINE", cr::FX_ENGINE),
        ("CLIP_REC_FX", "NOTES", cr::FX_NOTES),
        ("CLIP_REC_FX", "VIEW", cr::FX_VIEW),
    ];
    lfo.chain(rack)
        .chain(crate::phone_nav::nav_ids())
        .chain(slot)
        .chain(eq)
        .chain(midi)
        .chain(flags)
        .chain(kinds)
        .chain(row_flags)
        .chain(menu)
        .chain(widgets)
        .chain(panels)
        .chain(sizes)
        .chain(display)
        .chain(browser)
        .chain(curve)
        .chain(sc)
        .chain(knob)
        .chain(readout)
        .chain(clip_rec)
        .chain(crate::pages_view::page_ids())
        .collect()
}

fn param_ids_table() -> TableData {
    let mut all = param_ids::exported();
    all.extend(op_ids());
    let nums = all.iter().map(|e| e.2 as f64).collect();
    let rows: Vec<String> = all.iter().map(|e| format!("{}.{}", e.0, e.1)).collect();
    (nums, rows.join("\n"))
}

fn layouts_table() -> TableData {
    let rows: Vec<String> = LAYOUTS
        .iter()
        .map(|(name, fields)| format!("{name}\t{}", fields.join("\t")))
        .collect();
    (Vec::new(), rows.join("\n"))
}

/// Option lists by key: `labels::LISTS`, the MIDI note names ("NOTE"), the colour of each mod source
/// ("MOD_SOURCE_COLOR") and of each EQ band ("EQ_BAND_COLOR").
pub(crate) fn label_lists() -> Vec<(&'static str, Vec<String>)> {
    let mut lists: Vec<(&'static str, Vec<String>)> = LISTS
        .iter()
        .map(|l| (l.key, l.labels.iter().map(|s| s.to_string()).collect()))
        .chain(
            bass_synth_ui::phone_nav::NAV_LABEL_LISTS
                .iter()
                .map(|(k, ls)| (*k, ls.iter().map(|s| s.to_string()).collect())),
        )
        .collect();
    lists.push(("NOTE", (0..128u8).map(note_name).collect()));
    let colors = (0..MOD_SOURCE.len() as u32).map(|s| crate::mod_assign::source_hex(s).to_string());
    lists.push(("MOD_SOURCE_COLOR", colors.collect()));
    lists.push(("EQ_BAND_COLOR", EQ_BAND_COLORS.iter().map(|s| s.to_string()).collect()));
    lists
}

fn labels_table() -> TableData {
    let rows: Vec<String> = label_lists()
        .iter()
        .map(|(key, labels)| format!("{key}\t{}", labels.join("\t")))
        .collect();
    (Vec::new(), rows.join("\n"))
}

fn mod_dest_groups_table() -> TableData {
    let groups = dest_groups::mod_dest_groups();
    let mut nums = Vec::new();
    for (g, (_, ids)) in groups.iter().enumerate() {
        for &id in ids {
            nums.push(id as f64);
            nums.push(g as f64);
        }
    }
    let labels: Vec<&str> = groups.iter().map(|g| g.0.as_str()).collect();
    (nums, labels.join("\n"))
}

pub fn tables() -> Vec<(u32, TableData)> {
    vec![
        (T_PRESETS, presets_table()),
        (T_PARAM_IDS, param_ids_table()),
        (T_LABELS, labels_table()),
        (T_MOD_DEST_GROUPS, mod_dest_groups_table()),
        (T_LAYOUTS, layouts_table()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_table_lists_every_factory_preset() {
        let (nums, text) = presets_table();
        assert!(nums.is_empty());
        let rows: Vec<&str> = text.lines().collect();
        assert_eq!(rows.len(), presets::NUM_PRESETS);
        assert!(rows.iter().all(|r| r.split('\t').count() == 2));
    }

    #[test]
    fn param_ids_table_pairs_names_with_ids() {
        let (nums, text) = param_ids_table();
        let rows: Vec<&str> = text.split('\n').collect();
        assert_eq!(rows.len(), nums.len());
        let id = |name: &str| nums[rows.iter().position(|r| *r == name).unwrap()];
        assert_eq!(id("PARAM_ID.MASTER_GAIN"), 0.0);
        assert_eq!(id("PARAM_ID.OSC_SAMPLE_BASE"), 2200.0);
        assert_eq!(id("PARAM_ID.OSC_SAMPLE_STRIDE"), 12.0);
        assert_eq!(id("SEQ_ID.CLIP_NOTE_BASE"), 1940.0);
        assert_eq!(id("SEQ_ID.CLIP_PLAY"), 8.0);
        assert_eq!(id("MIX_PARAM.MAIN_LEVEL"), 2344.0);
        assert_eq!(id("COUNT.LFOS"), 10.0);
        assert_eq!(id("SIZE.WT_TABLE"), 16384.0);
    }

    #[test]
    fn op_names_carry_the_codes_the_engine_reads() {
        for (_, name, code) in op_ids().into_iter().filter(|e| e.0 == "LFO_OP") {
            assert_eq!(format!("{:?}", Op::from_u32(code).unwrap()), name);
        }
        let code = |group: &str, name: &str| op_ids().into_iter().find(|e| e.0 == group && e.1 == name).unwrap().2;
        assert_eq!(code("LFO_OP", "ToggleRateOpt"), 22);
        assert_eq!(code("FX_RACK_OP", "modulePreset"), 5);
        assert_eq!(code("FX_SLOT_OP", "duplicate"), 3);
        assert_eq!(code("FX_SLOT_OP", "edit"), 6);
        assert_eq!(code("CLIP_REC_OP", "COUNT_IN"), bass_synth_dsp::clip_rec::OP_COUNT_IN);
        assert_eq!(code("CLIP_REC_FX", "VIEW"), bass_synth_dsp::clip_rec::FX_VIEW);
        assert_eq!(code("FX_SLOT", "COPY"), 256);
        assert_eq!(code("FX_SLOT", "BYPASSED"), 512);
        assert_eq!(code("EQ_ACTION", "RESET_BANDS"), 9);
        assert_eq!(code("EQ_ACTION", "LOAD_PROFILE_4"), 14);
        assert_eq!(code("MIDI_EVENT", "NOTE_ON"), 1);
        assert_eq!(code("MIDI_EVENT", "LEARNED"), 6);
        assert_eq!(code("ROUTE_FLAG", "hasAux"), 8);
        assert_eq!(code("CURVE_GESTURE", "init"), bass_synth_dsp::curve_edit::GESTURE_INIT);
        assert_eq!(code("CURVE_FIELD", "sync"), 5);
        assert_eq!(code("CURVE_TARGET", "note"), 1);
        assert_eq!(code("ARP_PANE", "editor"), crate::seq_text::ARP_PANE_EDITOR);
        assert_eq!(code("ARP_PANE", "more"), crate::seq_text::ARP_PANE_MORE);
        assert_eq!(
            code("PARAM_KIND", "bool"),
            bass_synth_dsp::param_meta::Kind::Bool as u32
        );
        assert_eq!(code("PARAM_FLAG", "kind"), 3);
        assert_eq!(code("MOD_SOURCE_MENU", "ENV 4"), 14);
        assert_eq!(code("MOD_SOURCE_MENU", "Pitch Bend"), 27);
        assert_eq!(code("PARAM_FLAG", "fxSwitch"), 16);
        use bass_synth_dsp::osc_view::{Gesture, Pointer, Shape, Style};
        assert_eq!(
            code("PANEL_KIND", "ENV_GRAPH"),
            bass_synth_dsp::osc_panel::PanelKind::EnvGraph as u32
        );
        assert_eq!(
            code("PANEL_STATE", "ACTIVE"),
            bass_synth_dsp::osc_panel::ItemState::Active as u32
        );
        assert_eq!(code("DISPLAY_SHAPE", "DOT"), Shape::Dot as u32);
        assert_eq!(code("FX_DRAW", "RECT"), 5);
        assert_eq!(code("FX_DRAW", "RECORD"), bass_synth_ui::fx_view::RECORD as u32);
        assert_eq!(code("FX_STYLE", "SC_KEY"), bass_synth_ui::fx_view::Style::ScKey as u32);
        assert_eq!(code("FX_DISP", "ott"), bass_synth_ui::fx_view::DISP_OTT);
        assert_eq!(code("FX_SC_PART", "LISTEN"), 3);
        assert_eq!(code("DISPLAY_STYLE", "ENV_DISABLED"), Style::EnvDisabled as u32);
        assert_eq!(code("DISPLAY_STYLE", "HANDLE_X"), Style::HandleX as u32);
        assert_eq!(code("POINTER", "RESET"), Pointer::Reset as u32);
        assert_eq!(code("GESTURE", "EDIT"), Gesture::Edit as u32);
        assert_eq!(code("SC_F", "THRESH"), 15);
        assert_eq!(code("SC_F", "LISTEN"), 8);
        use bass_synth_dsp::knob;
        assert_eq!(code("KNOB_PRESS", "DRAG"), knob::Press::Drag as u32);
        assert_eq!(code("KNOB_MOVE", "MOVED"), knob::Move::ValueMoved as u32);
        assert_eq!(code("KNOB_KEY", "STEP"), knob::Key::Step as u32);
        assert_eq!(code("KNOB_GESTURE", "KEY"), bass_synth_dsp::knob::GESTURE_KEY);
        assert_eq!(code("KNOB_GESTURE", "PRESS"), bass_synth_dsp::knob::GESTURE_PRESS);
        assert_eq!(code("WHEEL", "MOD"), crate::knob::WHEEL_MOD);
        assert_eq!(code("EQ_AXIS", "FREQ_LABEL"), bass_synth_ui::eq_view::AXIS_FREQ_LABEL);
        assert_eq!(code("SNAP", "UNDO"), crate::snapshot::H_UNDO as u32);
        assert_eq!(code("SNAP", "HEAD"), crate::snapshot::SNAP_HEAD as u32);
        assert_eq!(code("KNOB_FLAG", "typed"), knob::FLAG_TYPED);
        assert_eq!(code("KNOB_TIME", "HOLD_MS"), 520);
        assert_eq!(code("VIEW_WATCH", "OSC"), crate::view::WATCH_OSC);
        assert_eq!(code("READOUT", "LEVEL"), bass_synth_dsp::ui_law::Readout::Level as u32);
    }

    #[test]
    fn layouts_are_as_long_as_the_records_the_engine_writes() {
        use bass_synth_dsp::lfo_edit::{VIEW_HEADER, VIEW_POINT_STRIDE};
        use bass_synth_dsp::matrix::{KNOB_ROUTE_STRIDE, MOD_CURVE_HEAD, MOD_VIEW_STRIDE};
        let len = |name: &str| LAYOUTS.iter().find(|l| l.0 == name).unwrap().1.len();
        assert_eq!(len("LFO_VIEW"), VIEW_HEADER);
        assert_eq!(len("LFO_POINT"), VIEW_POINT_STRIDE);
        assert_eq!(len("MOD_CURVE"), MOD_CURVE_HEAD);
        assert_eq!(len("MOD_RING"), MOD_VIEW_STRIDE);
        assert_eq!(len("KNOB_ROUTE"), KNOB_ROUTE_STRIDE);
        assert_eq!(len("CLIP_NOTE"), crate::MT_NOTE);
        assert_eq!(len("PARAM_ROW"), crate::tables::PARAM_ROW);
        assert_eq!(len("OSC_PANEL_ITEM"), crate::osc_panel::PANEL_ITEM_FLOATS);
        assert_eq!(len("DISPLAY_ITEM"), bass_synth_dsp::osc_view::ITEM_FLOATS);
        assert_eq!(len("CURVE_VIEW"), bass_synth_dsp::curve_edit::VIEW_HEAD);
        assert_eq!(len("CURVE_HANDLE"), 3);
        use bass_synth_dsp::arp_graph as ag;
        assert_eq!(len("ARP_GRAPH"), ag::VIEW_HEAD);
        assert_eq!(len("ARP_GRAPH_LINE"), ag::LINE_STRIDE);
        assert_eq!(len("ARP_GRAPH_NOTE"), ag::NOTE_STRIDE);
        let (nums, text) = layouts_table();
        assert!(nums.is_empty());
        assert_eq!(text.split('\n').count(), LAYOUTS.len());
        assert!(text.contains("CURVE_POINT\tx\ty\tc"));
    }

    #[test]
    fn labels_table_has_one_row_per_list_and_the_note_names() {
        let (_, text) = labels_table();
        let rows: Vec<Vec<&str>> = text.split('\n').map(|r| r.split('\t').collect()).collect();
        assert_eq!(
            rows.len(),
            LISTS.len() + bass_synth_ui::phone_nav::NAV_LABEL_LISTS.len() + 3
        );
        let row = |key: &str| rows.iter().find(|r| r[0] == key).unwrap();
        assert_eq!(
            row("SEQ_RATE")[1..],
            ["1/1", "1/2", "1/4", "1/8", "1/16", "1/32", "1/64"]
        );
        assert_eq!(row("SEQ_SHAPE").len(), 21);
        assert_eq!(row("SEQ_RANGE_SHAPE").len(), 19);
        let notes = row("NOTE");
        assert_eq!(notes.len(), 129);
        assert_eq!(notes[1], "C-1");
        assert_eq!(notes[1 + 60], "C4");
        assert_eq!(notes[1 + 127], "G9");
        assert_eq!(row("EQ_BAND_COLOR")[1..], EQ_BAND_COLORS);
        let colors = row("MOD_SOURCE_COLOR");
        assert_eq!(colors.len(), 1 + MOD_SOURCE.len());
        assert_eq!(colors[1 + 1], "#f2a33a");
        assert_eq!(colors[1 + 62], "#2ba6e1");
        let mut keys: Vec<&str> = rows.iter().map(|r| r[0]).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), rows.len(), "one list per key");
    }

    #[test]
    fn mod_dest_groups_table_indexes_its_labels() {
        let (nums, text) = mod_dest_groups_table();
        let labels: Vec<&str> = text.split('\n').collect();
        assert_eq!(labels[0], "Global & Macros");
        assert_eq!(nums.len() % 2, 0);
        assert!(nums.chunks(2).all(|p| (p[1] as usize) < labels.len()));
        let group_of = |id: f64| labels[nums.chunks(2).find(|p| p[0] == id).unwrap()[1] as usize];
        assert_eq!(group_of(182.0), "Filters");
        assert_eq!(group_of(1360.0), "LFOs");
        assert_eq!(group_of(272.0), "FX · Distortion");
    }

    #[test]
    fn tables_use_distinct_kinds_below_the_end() {
        let kinds: Vec<u32> = tables().iter().map(|t| t.0).collect();
        assert_eq!(kinds, [T_PRESETS, T_PARAM_IDS, T_LABELS, T_MOD_DEST_GROUPS, T_LAYOUTS]);
        assert!(kinds.iter().all(|&k| (k as usize) < TABLE_END));
    }

    #[test]
    fn osc_row_layout_matches_the_rows_the_engine_writes() {
        let fields = LAYOUTS.iter().find(|l| l.0 == "OSC_ROW").unwrap().1;
        assert_eq!(fields.len(), bass_synth_dsp::osc_opts::ROW_FIELDS);
        let ids = op_ids();
        assert!(ids.contains(&("OSC_PANEL", "OPTIONS", PANEL_OPTIONS)));
        assert!(ids.contains(&("OSC_WIDGET", "TOGGLE", W_TOGGLE as u32)));
    }
}
