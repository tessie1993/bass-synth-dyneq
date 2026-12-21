//! Navigation and the oscillator page on a phone: the pages, the bottom-bar group that holds each, the SOUND strip,
//! where the view modes live, the oscillator header's ⋯ menu, the pitch row and the keyboard bar's defaults.

use bass_synth_dsp::osc_panel::osc_id;

/// Pages, by the key the URL hash and the page markup use, in tab order.
pub const PAGES: [&str; 10] = [
    "osc", "mix", "fx", "matrix", "global", "mod", "arp", "clip", "eq", "rec",
];
/// Tab label of each page.
pub const PAGE_LABELS: [&str; 10] = [
    "OSC",
    "MIX",
    "FX",
    "MATRIX",
    "GLOBAL",
    "ENV / LFO",
    "ARP",
    "CLIP",
    "DYN EQ",
    "REC",
];
/// The screen each page shows: ARP and CLIP are the two modes of the sequencer screen.
pub const PAGE_SCREENS: [&str; 10] = ["osc", "mix", "fx", "matrix", "global", "mod", "seq", "seq", "eq", "rec"];
/// Pages from this index on are kept on screen under the others by a wide layout, which has no tab for them.
pub const FIRST_EXTRA_PAGE: usize = 5;

/// Screens a page can show.
pub const SCREENS: [&str; 9] = ["osc", "mix", "fx", "matrix", "global", "mod", "seq", "eq", "rec"];

/// Groups of the bottom bar.
pub const GROUPS: [&str; 5] = ["sound", "mod", "fx", "play", "global"];
pub const GROUP_LABELS: [&str; 5] = ["SOUND", "MOD", "FX", "PLAY", "GLOBAL"];
pub const SOUND: usize = 0;
pub const GLOBAL: usize = 4;
/// Screens of each group, its default first. DYN EQ sits under FX.
const GROUP_SCREENS: [&[&str]; 5] = [
    &["osc", "mix"],
    &["mod", "matrix"],
    &["fx", "eq"],
    &["seq", "rec"],
    &["global"],
];

/// Index of `screen` in `SCREENS`.
pub fn screen_index(screen: &str) -> Option<usize> {
    SCREENS.iter().position(|s| *s == screen)
}

/// The group that holds screen `screen` (a `SCREENS` index); an unknown screen is SOUND's.
pub fn group_of(screen: usize) -> usize {
    let key = SCREENS.get(screen).copied().unwrap_or("");
    GROUP_SCREENS.iter().position(|g| g.contains(&key)).unwrap_or(SOUND)
}

/// The screen a press on group `group` opens: the one last open in it (`last`, a `SCREENS` index), or, when the
/// group is the active one and holds more than one, the next after it.
pub fn group_press(group: usize, active: bool, last: usize) -> usize {
    let screens = GROUP_SCREENS[group.min(GROUP_SCREENS.len() - 1)];
    let key = SCREENS.get(last).copied().unwrap_or("");
    let at = screens.iter().position(|s| *s == key).unwrap_or(0);
    let next = if active && screens.len() > 1 {
        (at + 1) % screens.len()
    } else {
        at
    };
    screen_index(screens[next]).unwrap_or(0)
}

/// The SOUND strip, the one tab row of the SOUND group on a phone: each module of the sound book, and MIX.
pub const SOUND_STRIP: [&str; 9] = [
    "sub", "osc-a", "osc-b", "osc-c", "noise", "filter-1", "filter-2", "mix", "route",
];
pub const SOUND_STRIP_LABELS: [&str; 9] = ["SUB", "A", "B", "C", "NOISE", "F1", "F2", "MIX", "ROUTE"];
pub const SOUND_STRIP_NAMES: [&str; 9] = [
    "Sub oscillator",
    "OSC A",
    "OSC B",
    "OSC C",
    "Noise",
    "Filter 1",
    "Filter 2",
    "Mixer",
    "Filter routing",
];
/// The screen each strip tab opens: MIX its own, every module the sound book on the OSC screen.
pub const SOUND_STRIP_SCREENS: [&str; 9] = ["osc", "osc", "osc", "osc", "osc", "osc", "osc", "mix", "osc"];

/// View modes of the header (both panes, the synth, the dynamic EQ).
pub const VIEW_MODES: [&str; 3] = ["split", "synth", "eq"];
pub const VIEW_MODE_LABELS: [&str; 3] = ["SPLIT", "SYNTH", "DYNAMIC EQ"];
pub const VIEW_MODE_SHORT: [&str; 3] = ["SPLIT", "SYNTH", "DYN EQ"];
/// On a phone the view modes are no tab row of their own: they sit on this group's page.
pub const VIEW_MODE_GROUP: usize = GLOBAL;

/// The ⋯ menu of an oscillator header row, in menu order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum OscMenu {
    Type = 0,
    Route = 1,
    Sample = 2,
    Import = 3,
    EditTable = 4,
}
pub const OSC_MENU: [&str; 5] = ["Type", "Route", "Sample", "Import table", "Edit table"];
pub const OSC_MENU_IDS: [(&str, OscMenu); 5] = [
    ("TYPE", OscMenu::Type),
    ("ROUTE", OscMenu::Route),
    ("SAMPLE", OscMenu::Sample),
    ("IMPORT", OscMenu::Import),
    ("EDIT_TABLE", OscMenu::EditTable),
];

/// The pitch row of an oscillator: four small knobs.
pub const PITCH_ROW: [&str; 4] = ["OCT", "SEM", "FIN", "CRS"];
/// Coarse pitch of OSC A; B and C follow.
pub const COARSE_BASE: u32 = 3700;

/// Param of knob `k` of oscillator `osc`'s pitch row (0 past the row).
pub fn pitch_param(osc: usize, k: usize) -> u32 {
    match k {
        0..=2 => osc_id(osc, 3 + k as u32),
        3 => COARSE_BASE + osc as u32,
        _ => 0,
    }
}

/// The keyboard bar: the pitch and mod wheels sit behind a toggle, hidden until it is turned on.
pub const KB_WHEELS_SHOWN: bool = false;
/// Labels of the keyboard bar's own controls: the wheels toggle and the octave control's sheet.
pub const KB_BAR_LABELS: [&str; 2] = ["WHEELS", "OCTAVE"];

/// Navigation label lists for `ui_tables` (moved out of `bass-synth-dsp`).
pub const NAV_LABEL_LISTS: [(&str, &[&str]); 16] = [
    ("NAV_PAGE", &PAGES),
    ("NAV_PAGE_LABEL", &PAGE_LABELS),
    ("NAV_PAGE_SCREEN", &PAGE_SCREENS),
    ("NAV_SCREEN", &SCREENS),
    ("NAV_GROUP", &GROUPS),
    ("NAV_GROUP_LABEL", &GROUP_LABELS),
    ("SOUND_STRIP", &SOUND_STRIP),
    ("SOUND_STRIP_LABEL", &SOUND_STRIP_LABELS),
    ("SOUND_STRIP_NAME", &SOUND_STRIP_NAMES),
    ("SOUND_STRIP_SCREEN", &SOUND_STRIP_SCREENS),
    ("VIEW_MODE", &VIEW_MODES),
    ("VIEW_MODE_LABEL", &VIEW_MODE_LABELS),
    ("VIEW_MODE_SHORT", &VIEW_MODE_SHORT),
    ("OSC_MENU", &OSC_MENU),
    ("PITCH_ROW", &PITCH_ROW),
    ("KB_BAR", &KB_BAR_LABELS),
];

#[cfg(test)]
mod tests {
    use super::*;
    use bass_synth_dsp::param_meta::meta;

    fn screen(key: &str) -> usize {
        screen_index(key).unwrap()
    }

    #[test]
    fn every_page_shows_a_screen_and_every_screen_has_one_group() {
        for s in PAGE_SCREENS {
            assert!(screen_index(s).is_some(), "{s}");
        }
        for (i, s) in SCREENS.iter().enumerate() {
            let holders = GROUP_SCREENS.iter().filter(|g| g.contains(s)).count();
            assert_eq!(holders, 1, "{s}");
            assert!(GROUP_SCREENS[group_of(i)].contains(s));
        }
        assert_eq!(PAGES.len(), PAGE_LABELS.len());
        assert_eq!(GROUPS.len(), GROUP_LABELS.len());
    }

    #[test]
    fn dynamic_eq_is_under_fx_and_the_view_modes_under_global() {
        assert_eq!(GROUPS[group_of(screen("eq"))], "fx");
        assert_eq!(GROUPS[group_of(screen("fx"))], "fx");
        assert_eq!(GROUPS[VIEW_MODE_GROUP], "global");
        assert_eq!(VIEW_MODES[0], "split");
        assert_eq!(VIEW_MODE_LABELS[0], "SPLIT");
    }

    #[test]
    fn a_group_press_returns_to_its_last_screen_and_cycles_when_active() {
        let fx = group_of(screen("fx"));
        assert_eq!(group_press(fx, false, screen("eq")), screen("eq"));
        assert_eq!(group_press(fx, true, screen("eq")), screen("fx"));
        assert_eq!(group_press(fx, true, screen("fx")), screen("eq"));
        assert_eq!(group_press(GLOBAL, true, screen("global")), screen("global"));
        // a last screen of another group: the group's default
        assert_eq!(group_press(SOUND, false, screen("rec")), screen("osc"));
    }

    #[test]
    fn the_sound_strip_holds_every_module_then_mix_before_route() {
        assert_eq!(
            SOUND_STRIP_LABELS,
            ["SUB", "A", "B", "C", "NOISE", "F1", "F2", "MIX", "ROUTE"]
        );
        assert_eq!(SOUND_STRIP.len(), SOUND_STRIP_NAMES.len());
        for (i, key) in SOUND_STRIP.iter().enumerate() {
            let s = SOUND_STRIP_SCREENS[i];
            assert_eq!(s == "mix", *key == "mix", "{key}");
            assert_eq!(group_of(screen(s)), SOUND);
        }
    }

    #[test]
    fn the_oscillator_menu_holds_type_route_sample_import_and_edit() {
        assert_eq!(OSC_MENU, ["Type", "Route", "Sample", "Import table", "Edit table"]);
        for (i, (_, m)) in OSC_MENU_IDS.iter().enumerate() {
            assert_eq!(*m as usize, i);
        }
    }

    #[test]
    fn the_pitch_row_is_octave_semitone_fine_and_coarse() {
        let names = ["Octave", "Semitone", "Fine", "Coarse"];
        for osc in 0..3 {
            for (k, n) in names.iter().enumerate() {
                let m = meta(pitch_param(osc, k)).unwrap();
                assert!(
                    m.name.starts_with(&format!("OSC {}", ["A", "B", "C"][osc])),
                    "{}",
                    m.name
                );
                assert!(m.name.ends_with(n), "{}", m.name);
            }
        }
        assert_eq!(pitch_param(0, 4), 0);
    }

    #[test]
    fn the_wheels_start_hidden() {
        assert!(!KB_WHEELS_SHOWN);
        assert_eq!(KB_BAR_LABELS[0], "WHEELS");
    }
}
