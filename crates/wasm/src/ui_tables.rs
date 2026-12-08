//! Engine tables that name things for the UI: factory presets, parameter ids, option labels, note names and the
//! modulation destination menu. `tables.rs` serves them through `engine_table_ptr` and friends.

use bass_synth_dsp::labels::{note_name, LISTS};
use bass_synth_dsp::{dest_groups, param_ids, presets};

/// Text: "name\tcategory" per factory preset, in preset index order.
pub const T_PRESETS: u32 = 16;
/// Text: "GROUP.NAME" per id (`PARAM_ID.BPM`, `SEQ_ID.ARP_ON`); numbers: the ids.
pub const T_PARAM_IDS: u32 = 17;
/// Text: "KEY\tlabel\tlabel..." per option list; "NOTE" holds the names of MIDI notes 0..127.
pub const T_LABELS: u32 = 18;
/// Text: group labels in menu order; numbers: (destination id, group index) pairs.
pub const T_MOD_DEST_GROUPS: u32 = 19;
pub const TABLE_END: usize = 20;

pub type TableData = (Vec<f64>, String);

fn presets_table() -> TableData {
    let mut rows = Vec::with_capacity(presets::NUM_PRESETS);
    for i in 0..presets::NUM_PRESETS {
        rows.push(format!("{}\t{}", presets::preset_name(i), presets::preset_category(i)));
    }
    (Vec::new(), rows.join("\n"))
}

fn param_ids_table() -> TableData {
    let all = param_ids::exported();
    let nums = all.iter().map(|e| e.2 as f64).collect();
    let rows: Vec<String> = all.iter().map(|e| format!("{}.{}", e.0, e.1)).collect();
    (nums, rows.join("\n"))
}

fn labels_table() -> TableData {
    let mut rows: Vec<String> = Vec::with_capacity(LISTS.len() + 1);
    for l in LISTS {
        rows.push(format!("{}\t{}", l.key, l.labels.join("\t")));
    }
    let notes: Vec<String> = (0..128u8).map(note_name).collect();
    rows.push(format!("NOTE\t{}", notes.join("\t")));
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
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_table_lists_every_factory_preset() {
        let (nums, text) = presets_table();
        assert!(nums.is_empty());
        let rows: Vec<&str> = text.split('\n').collect();
        assert_eq!(rows.len(), presets::NUM_PRESETS);
        assert_eq!(rows[0], "Copper Line\tBass");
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
    }

    #[test]
    fn labels_table_has_one_row_per_list_and_the_note_names() {
        let (_, text) = labels_table();
        let rows: Vec<Vec<&str>> = text.split('\n').map(|r| r.split('\t').collect()).collect();
        assert_eq!(rows.len(), LISTS.len() + 1);
        let row = |key: &str| rows.iter().find(|r| r[0] == key).unwrap();
        assert_eq!(
            row("SEQ_RATE")[1..],
            ["1/1", "1/2", "1/4", "1/8", "1/16", "1/32", "1/64"]
        );
        assert_eq!(row("SEQ_SHAPE").len(), 20);
        assert_eq!(row("SEQ_RANGE_SHAPE").len(), 19);
        let notes = row("NOTE");
        assert_eq!(notes.len(), 129);
        assert_eq!(notes[1], "C-1");
        assert_eq!(notes[1 + 60], "C4");
        assert_eq!(notes[1 + 127], "G9");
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
        assert_eq!(kinds, [T_PRESETS, T_PARAM_IDS, T_LABELS, T_MOD_DEST_GROUPS]);
        assert!(kinds.iter().all(|&k| (k as usize) < TABLE_END));
    }
}
