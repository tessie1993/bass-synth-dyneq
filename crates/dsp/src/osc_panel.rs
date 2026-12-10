//! Controls of an oscillator panel per oscillator mode: which rows exist, their order, labels, widget kinds, the
//! option list of each menu and when each control is shown or enabled. The web shell builds the panel from
//! `osc_panel` and asks `item_states` what to show.

use crate::multisample::{PARAM_BASE as MS_BASE, PARAM_STRIDE as MS_STRIDE};
use crate::osc::{OscMode, SampleLoop};
use crate::param_ids::param::{OSC_PANEL_BASE, OSC_PANEL_STRIDE, OSC_SAMPLE_BASE, OSC_SAMPLE_STRIDE};
use crate::sample_play::{K_SPEC_HI, K_SPEC_LO, K_SPEC_SMOOTH, PARAM_BASE as PLAY_BASE, PARAM_STRIDE as PLAY_STRIDE};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum PanelKind {
    /// Starts a new row; `label` is its caption (may be empty).
    Row = 0,
    Knob = 1,
    /// A menu over the label list named by `options`.
    Select = 2,
    Toggle = 3,
    /// Opens and closes the oscillator's pane (the rows marked `pane`).
    PaneButton = 4,
    /// The multisample envelope graph (`osc_view::ms_env_view`).
    EnvGraph = 5,
}

pub const PANEL_KINDS: [&str; 6] = ["ROW", "KNOB", "SELECT", "TOGGLE", "PANE_BUTTON", "ENV_GRAPH"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Show {
    Always,
    /// The sample loop has loop markers (forward, reverse or forward/backward loops).
    LoopMarkers,
    /// Granular / Spectral in Manual loop mode: the position knob places the playhead.
    Manual,
    /// Granular / Spectral in a scanning loop mode: SCAN sets the speed.
    Scanning,
    /// Enabled only while the multisample envelope OVERRIDE is on.
    MsOverride,
    /// Shown while the multisample DELAY follows the tempo.
    MsDelaySync,
    /// Shown while the multisample DELAY is in milliseconds; enabled with OVERRIDE.
    MsDelayFree,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanelItem {
    pub kind: PanelKind,
    /// Parameter id (0 for rows, pane buttons and the graph).
    pub id: u32,
    pub label: &'static str,
    /// Label list key of a menu (`labels::LISTS`, or "NOTE").
    pub options: &'static str,
    /// Knob diameter in px.
    pub size: u8,
    /// Colour role: 0 oscillator, 1 warp / position, 2 output.
    pub accent: u8,
    pub show: Show,
    /// Part of the pane opened by the PaneButton.
    pub pane: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ItemState {
    Hidden = 0,
    Disabled = 1,
    Shown = 2,
    /// Shown and pressed (an open pane's button).
    Active = 3,
}

pub const ITEM_STATES: [&str; 4] = ["HIDDEN", "DISABLED", "SHOWN", "ACTIVE"];

pub fn osc_id(osc: usize, k: u32) -> u32 {
    100 + 20 * osc as u32 + k
}
pub fn smp_id(osc: usize, k: u32) -> u32 {
    OSC_SAMPLE_BASE + OSC_SAMPLE_STRIDE * osc as u32 + k
}
pub fn panel_id(osc: usize, k: u32) -> u32 {
    OSC_PANEL_BASE + OSC_PANEL_STRIDE * osc as u32 + k
}
pub fn play_id(osc: usize, k: u32) -> u32 {
    PLAY_BASE + PLAY_STRIDE * osc as u32 + k
}
pub fn ms_id(osc: usize, k: u32) -> u32 {
    MS_BASE + MS_STRIDE * osc as u32 + k
}

struct Builder {
    items: Vec<PanelItem>,
    pane: bool,
}

impl Builder {
    fn push(
        &mut self,
        kind: PanelKind,
        id: u32,
        label: &'static str,
        options: &'static str,
        look: (u8, u8),
        show: Show,
    ) {
        let (size, accent) = look;
        self.items.push(PanelItem {
            kind,
            id,
            label,
            options,
            size,
            accent,
            show,
            pane: self.pane,
        });
    }
    fn row(&mut self, caption: &'static str) {
        self.push(PanelKind::Row, 0, caption, "", (0, 0), Show::Always);
    }
    fn knob(&mut self, id: u32, label: &'static str, size: u8, accent: u8, show: Show) {
        self.push(PanelKind::Knob, id, label, "", (size, accent), show);
    }
    fn select(&mut self, id: u32, label: &'static str, options: &'static str, show: Show) {
        self.push(PanelKind::Select, id, label, options, (0, 0), show);
    }
    fn toggle(&mut self, id: u32, label: &'static str, show: Show) {
        self.push(PanelKind::Toggle, id, label, "", (0, 0), show);
    }
}

fn sample_based(mode: OscMode) -> bool {
    matches!(mode, OscMode::Sample | OscMode::Granular | OscMode::Spectral)
}

/// The panel of oscillator `osc` (0..3) in `mode`, in display order.
pub fn osc_panel(osc: usize, mode: OscMode) -> Vec<PanelItem> {
    let mut b = Builder {
        items: Vec::new(),
        pane: false,
    };
    let grain_like = matches!(mode, OscMode::Granular | OscMode::Spectral);
    if sample_based(mode) {
        let loops = if grain_like { "GRAIN_LOOP" } else { "SAMPLE_LOOP" };
        b.row("");
        b.select(smp_id(osc, 2), "LOOP", loops, Show::Always);
        b.toggle(smp_id(osc, 5), "REV", Show::Always);
        b.toggle(smp_id(osc, 6), "KEY", Show::Always);
        b.toggle(smp_id(osc, 8), "SYNC", Show::Always);
        b.select(smp_id(osc, 7), "ROOT", "NOTE", Show::Always);
        b.row("");
        b.knob(smp_id(osc, 0), "START", 34, 1, Show::Always);
        b.knob(smp_id(osc, 1), "END", 34, 1, Show::Always);
        b.knob(smp_id(osc, 3), "L.START", 34, 1, Show::LoopMarkers);
        b.knob(smp_id(osc, 4), "L.END", 34, 1, Show::LoopMarkers);
    }
    if mode == OscMode::Multisample {
        b.row("");
        b.push(PanelKind::PaneButton, 0, "ENVELOPE", "", (0, 0), Show::Always);
        b.knob(ms_id(osc, 9), "VEL TRACK", 38, 0, Show::Always);
        b.knob(ms_id(osc, 10), "RAND", 38, 0, Show::Always);
        b.knob(ms_id(osc, 11), "TIMBRE", 38, 0, Show::Always);
        b.pane = true;
        b.row("ENVELOPE");
        b.toggle(ms_id(osc, 0), "OVERRIDE", Show::Always);
        b.toggle(ms_id(osc, 2), "SYNC", Show::MsOverride);
        b.select(ms_id(osc, 3), "DELAY", "FX_DELAY_DIV", Show::MsDelaySync);
        b.row("");
        b.push(PanelKind::EnvGraph, 0, "", "", (0, 0), Show::MsOverride);
        b.row("");
        b.knob(ms_id(osc, 1), "DELAY", 34, 1, Show::MsDelayFree);
        for (k, l) in [(4, "A"), (5, "H"), (6, "D"), (7, "S"), (8, "R")] {
            b.knob(ms_id(osc, k), l, 34, 1, Show::MsOverride);
        }
        b.pane = false;
    }
    b.row("");
    match mode {
        OscMode::Wavetable => b.knob(osc_id(osc, 6), "WT POS", 44, 0, Show::Always),
        OscMode::Sample => b.knob(osc_id(osc, 6), "POS", 44, 0, Show::Always),
        OscMode::Granular | OscMode::Spectral => {
            b.knob(osc_id(osc, 6), "POS", 44, 0, Show::Manual);
            b.knob(panel_id(osc, 0), "SCAN", 44, 0, Show::Scanning);
        }
        OscMode::Multisample => {}
    }
    b.knob(osc_id(osc, 8), "DETUNE", 40, 0, Show::Always);
    b.knob(osc_id(osc, 9), "BLEND", 40, 0, Show::Always);
    b.knob(osc_id(osc, 10), "SPREAD", 40, 0, Show::Always);
    if mode != OscMode::Multisample {
        b.knob(osc_id(osc, 11), "PHASE", 38, 0, Show::Always);
        b.knob(osc_id(osc, 12), "RAND", 38, 0, Show::Always);
    }
    if mode == OscMode::Granular {
        b.row("GRAINS");
        b.knob(panel_id(osc, 8), "DENSITY", 40, 0, Show::Always);
        b.knob(panel_id(osc, 9), "LENGTH", 40, 0, Show::Always);
        b.select(panel_id(osc, 16), "WINDOW", "GRAIN_WINDOW", Show::Always);
        b.row("RANDOM");
        for (k, l) in ["OFFSET", "DIR", "PITCH", "LENGTH", "PAN", "LEVEL"].iter().enumerate() {
            b.knob(panel_id(osc, 10 + k as u32), l, 34, 1, Show::Always);
        }
    }
    if mode == OscMode::Spectral {
        b.row("FILTER");
        b.select(panel_id(osc, 18), "FILTER", "SPECTRAL_FILTER", Show::Always);
        b.knob(panel_id(osc, 17), "CUT", 40, 0, Show::Always);
        b.knob(panel_id(osc, 19), "MIX", 40, 0, Show::Always);
        b.row("BAND");
        b.knob(play_id(osc, K_SPEC_LO), "LO", 40, 1, Show::Always);
        b.knob(play_id(osc, K_SPEC_HI), "HI", 40, 1, Show::Always);
        b.toggle(play_id(osc, K_SPEC_SMOOTH), "SMOOTH", Show::Always);
    }
    b.items
}

fn shown(item: &PanelItem, osc: usize, get: &impl Fn(u32) -> f32) -> ItemState {
    let on = |id: u32| get(id) >= 0.5;
    let loop_mode = SampleLoop::from_u8(get(smp_id(osc, 2)).round().clamp(0.0, 255.0) as u8);
    let enabled = |e: bool| if e { ItemState::Shown } else { ItemState::Disabled };
    let visible = |v: bool| if v { ItemState::Shown } else { ItemState::Hidden };
    match item.show {
        Show::Always => ItemState::Shown,
        Show::LoopMarkers => visible(matches!(
            loop_mode,
            SampleLoop::Forward | SampleLoop::Reverse | SampleLoop::PingPong
        )),
        Show::Manual => visible(loop_mode == SampleLoop::Scan),
        Show::Scanning => visible(loop_mode != SampleLoop::Scan),
        Show::MsOverride => enabled(on(ms_id(osc, 0))),
        Show::MsDelaySync => visible(on(ms_id(osc, 2))),
        Show::MsDelayFree => {
            if on(ms_id(osc, 2)) {
                ItemState::Hidden
            } else {
                enabled(on(ms_id(osc, 0)))
            }
        }
    }
}

/// What to show of each item of `osc_panel(osc, mode)`, from the param values `get` returns and whether the
/// oscillator's pane is open. A row is shown when any of its items is.
pub fn item_states(osc: usize, mode: OscMode, pane_open: bool, get: impl Fn(u32) -> f32) -> Vec<ItemState> {
    let items = osc_panel(osc, mode);
    let mut out: Vec<ItemState> = items
        .iter()
        .map(|it| {
            if it.pane && !pane_open {
                return ItemState::Hidden;
            }
            match it.kind {
                PanelKind::PaneButton if pane_open => ItemState::Active,
                _ => shown(it, osc, &get),
            }
        })
        .collect();
    let mut row: Option<usize> = None;
    for i in 0..items.len() {
        if items[i].kind == PanelKind::Row {
            row = Some(i);
            out[i] = ItemState::Hidden;
        } else if let (Some(r), true) = (row, out[i] != ItemState::Hidden) {
            out[r] = ItemState::Shown;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::labels::LISTS;
    use crate::param_meta::meta;

    fn ids(osc: usize, mode: OscMode) -> Vec<u32> {
        osc_panel(osc, mode)
            .iter()
            .map(|i| i.id)
            .filter(|&id| id != 0)
            .collect()
    }

    fn label_of(osc: usize, mode: OscMode, id: u32) -> &'static str {
        osc_panel(osc, mode).iter().find(|i| i.id == id).unwrap().label
    }

    fn states_with(osc: usize, mode: OscMode, pane: bool, set: &[(u32, f32)]) -> Vec<(PanelItem, ItemState)> {
        let get = |id: u32| {
            set.iter()
                .find(|p| p.0 == id)
                .map_or_else(|| meta(id).map_or(0.0, |m| m.default), |p| p.1)
        };
        osc_panel(osc, mode)
            .into_iter()
            .zip(item_states(osc, mode, pane, get))
            .collect()
    }

    fn state_of(osc: usize, mode: OscMode, pane: bool, set: &[(u32, f32)], id: u32) -> ItemState {
        states_with(osc, mode, pane, set)
            .into_iter()
            .find(|(i, _)| i.id == id)
            .unwrap()
            .1
    }

    const MODES: [OscMode; 5] = [
        OscMode::Wavetable,
        OscMode::Sample,
        OscMode::Granular,
        OscMode::Spectral,
        OscMode::Multisample,
    ];

    #[test]
    fn every_control_is_a_known_param_with_a_matching_widget() {
        for osc in 0..3 {
            for mode in MODES {
                for it in osc_panel(osc, mode) {
                    if matches!(it.kind, PanelKind::Row | PanelKind::PaneButton | PanelKind::EnvGraph) {
                        assert_eq!(it.id, 0);
                        continue;
                    }
                    let m = meta(it.id).unwrap_or_else(|| panic!("{} has no param", it.label));
                    assert!(!it.label.is_empty());
                    if it.kind == PanelKind::Select {
                        let n = if it.options == "NOTE" {
                            128
                        } else {
                            LISTS.iter().find(|l| l.key == it.options).unwrap().labels.len()
                        };
                        assert_eq!(m.max as usize + 1, n, "{} options {}", m.name, it.options);
                    }
                    if it.kind == PanelKind::Toggle {
                        assert_eq!((m.min, m.max), (0.0, 1.0), "{}", m.name);
                    }
                }
                let mut seen = ids(osc, mode);
                let n = seen.len();
                seen.sort();
                seen.dedup();
                assert_eq!(seen.len(), n, "a param appears twice in {mode:?}");
            }
        }
    }

    #[test]
    fn panel_granular_lists_scan_density_length_rand_window() {
        let g = ids(1, OscMode::Granular);
        for k in [0, 8, 9, 10, 11, 12, 13, 14, 15, 16] {
            assert!(g.contains(&panel_id(1, k)), "field {k}");
        }
        assert_eq!(label_of(1, OscMode::Granular, panel_id(1, 0)), "SCAN");
        assert_eq!(label_of(1, OscMode::Granular, panel_id(1, 8)), "DENSITY");
        assert!(!ids(1, OscMode::Sample).contains(&panel_id(1, 8)));
    }

    #[test]
    fn panel_spectral_lists_cut_filter_mix() {
        let s = ids(2, OscMode::Spectral);
        for k in [0, 17, 18, 19] {
            assert!(s.contains(&panel_id(2, k)), "field {k}");
        }
        assert_eq!(label_of(2, OscMode::Spectral, panel_id(2, 17)), "CUT");
        assert!(!ids(2, OscMode::Granular).contains(&panel_id(2, 17)));
    }

    #[test]
    fn panel_spectral_lists_the_band_lo_hi_and_smooth() {
        for osc in 0..3 {
            let p = osc_panel(osc, OscMode::Spectral);
            let at = |k| p.iter().position(|i| i.id == play_id(osc, k)).unwrap();
            let (lo, hi, smooth) = (at(K_SPEC_LO), at(K_SPEC_HI), at(K_SPEC_SMOOTH));
            assert_eq!((p[lo].kind, p[lo].label), (PanelKind::Knob, "LO"));
            assert_eq!((p[hi].kind, p[hi].label), (PanelKind::Knob, "HI"));
            assert_eq!((p[smooth].kind, p[smooth].label), (PanelKind::Toggle, "SMOOTH"));
            assert!(lo < hi && hi < smooth);
            assert!(!p[lo].pane && !p[hi].pane && !p[smooth].pane);
            for k in [K_SPEC_LO, K_SPEC_HI] {
                assert!(crate::modulation::is_mod_dest(play_id(osc, k)), "{k} is a destination");
                assert_eq!(
                    state_of(osc, OscMode::Spectral, false, &[], play_id(osc, k)),
                    ItemState::Shown
                );
            }
        }
        assert_eq!(play_id(1, K_SPEC_LO), 5804);
        for mode in [
            OscMode::Wavetable,
            OscMode::Sample,
            OscMode::Granular,
            OscMode::Multisample,
        ] {
            assert!(!ids(0, mode).contains(&play_id(0, K_SPEC_LO)), "{mode:?}");
        }
    }

    #[test]
    fn panel_loop_menu_present_in_all_sample_modes() {
        for mode in [OscMode::Sample, OscMode::Granular, OscMode::Spectral] {
            let p = ids(0, mode);
            for k in [0, 1, 2, 3, 4, 5] {
                assert!(p.contains(&smp_id(0, k)), "{mode:?} sample field {k}");
            }
        }
        let menu = |mode| {
            osc_panel(0, mode)
                .into_iter()
                .find(|i| i.id == smp_id(0, 2))
                .unwrap()
                .options
        };
        assert_eq!(menu(OscMode::Sample), "SAMPLE_LOOP");
        assert_eq!(menu(OscMode::Granular), "GRAIN_LOOP");
        assert!(!ids(0, OscMode::Wavetable).contains(&smp_id(0, 2)));
        assert!(!ids(0, OscMode::Multisample).contains(&smp_id(0, 2)));
    }

    #[test]
    fn panel_unison_row_lists_mode_range_start_span_warps() {
        // The unison row lives in the SET popover
        let rows =
            |sample: bool| -> Vec<u32> { crate::osc_opts::unison_rows(0, sample).iter().map(|r| r.id).collect() };
        let p = rows(true);
        for k in 1..=7 {
            assert!(p.contains(&panel_id(0, k)), "unison field {k}");
        }
        let w = rows(false);
        assert!(w.contains(&panel_id(0, 1)) && w.contains(&panel_id(0, 2)));
        assert!(!w.contains(&panel_id(0, 6)));
    }

    #[test]
    fn unison_settings_stay_out_of_the_panel() {
        for mode in MODES {
            let p = ids(0, mode);
            for k in 1..=7 {
                assert!(!p.contains(&panel_id(0, k)), "{mode:?} unison field {k}");
            }
        }
        assert_eq!(label_of(0, OscMode::Wavetable, osc_id(0, 10)), "SPREAD");
    }

    #[test]
    fn panel_multisample_has_one_rand() {
        let rands = osc_panel(0, OscMode::Multisample)
            .iter()
            .filter(|i| i.label == "RAND")
            .count();
        assert_eq!(rands, 1);
        assert!(!ids(0, OscMode::Multisample).contains(&osc_id(0, 12)));
    }

    #[test]
    fn loop_markers_show_only_for_loops_with_markers() {
        let ls = smp_id(0, 3);
        assert_eq!(
            state_of(0, OscMode::Sample, false, &[(smp_id(0, 2), 0.0)], ls),
            ItemState::Hidden
        );
        assert_eq!(
            state_of(0, OscMode::Sample, false, &[(smp_id(0, 2), 1.0)], ls),
            ItemState::Hidden
        );
        assert_eq!(
            state_of(0, OscMode::Sample, false, &[(smp_id(0, 2), 2.0)], ls),
            ItemState::Shown
        );
        assert_eq!(
            state_of(0, OscMode::Granular, false, &[(smp_id(0, 2), 4.0)], ls),
            ItemState::Shown
        );
    }

    #[test]
    fn manual_shows_position_and_scanning_shows_scan() {
        let manual = [(smp_id(2, 2), 0.0)];
        let scanning = [(smp_id(2, 2), 2.0)];
        assert_eq!(
            state_of(2, OscMode::Granular, false, &manual, osc_id(2, 6)),
            ItemState::Shown
        );
        assert_eq!(
            state_of(2, OscMode::Granular, false, &manual, panel_id(2, 0)),
            ItemState::Hidden
        );
        assert_eq!(
            state_of(2, OscMode::Spectral, false, &scanning, osc_id(2, 6)),
            ItemState::Hidden
        );
        assert_eq!(
            state_of(2, OscMode::Spectral, false, &scanning, panel_id(2, 0)),
            ItemState::Shown
        );
    }

    #[test]
    fn envelope_pane_opens_from_its_button_and_override_enables_it() {
        let a = ms_id(1, 4);
        assert_eq!(
            state_of(1, OscMode::Multisample, false, &[(ms_id(1, 0), 1.0)], a),
            ItemState::Hidden
        );
        assert_eq!(
            state_of(1, OscMode::Multisample, true, &[(ms_id(1, 0), 0.0)], a),
            ItemState::Disabled
        );
        assert_eq!(
            state_of(1, OscMode::Multisample, true, &[(ms_id(1, 0), 1.0)], a),
            ItemState::Shown
        );
        let button = |open| {
            states_with(1, OscMode::Multisample, open, &[])
                .into_iter()
                .find(|(i, _)| i.kind == PanelKind::PaneButton)
                .unwrap()
                .1
        };
        assert_eq!(button(false), ItemState::Shown);
        assert_eq!(button(true), ItemState::Active);
        let graph = states_with(1, OscMode::Multisample, true, &[(ms_id(1, 0), 1.0)])
            .into_iter()
            .find(|(i, _)| i.kind == PanelKind::EnvGraph)
            .unwrap()
            .1;
        assert_eq!(graph, ItemState::Shown);
    }

    #[test]
    fn delay_division_replaces_delay_time_when_synced() {
        let set = |sync: f32| [(ms_id(0, 0), 1.0), (ms_id(0, 2), sync)];
        assert_eq!(
            state_of(0, OscMode::Multisample, true, &set(0.0), ms_id(0, 3)),
            ItemState::Hidden
        );
        assert_eq!(
            state_of(0, OscMode::Multisample, true, &set(0.0), ms_id(0, 1)),
            ItemState::Shown
        );
        assert_eq!(
            state_of(0, OscMode::Multisample, true, &set(1.0), ms_id(0, 3)),
            ItemState::Shown
        );
        assert_eq!(
            state_of(0, OscMode::Multisample, true, &set(1.0), ms_id(0, 1)),
            ItemState::Hidden
        );
    }

    #[test]
    fn rows_hide_when_all_their_items_do() {
        let st = states_with(0, OscMode::Multisample, false, &[]);
        let rows: Vec<ItemState> = st
            .iter()
            .filter(|(i, _)| i.kind == PanelKind::Row)
            .map(|p| p.1)
            .collect();
        assert_eq!(rows[0], ItemState::Shown);
        assert!(st.iter().filter(|(i, _)| i.pane).all(|p| p.1 == ItemState::Hidden));
        let open = states_with(0, OscMode::Multisample, true, &[]);
        assert!(open
            .iter()
            .filter(|(i, _)| i.pane && i.kind == PanelKind::Row)
            .any(|p| p.1 == ItemState::Shown));
    }
}
