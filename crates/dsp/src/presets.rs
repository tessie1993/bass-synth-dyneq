//! Factory presets as data: parameter values, matrix routings and LFO graphs, applied on top of the Init patch.
//! The bank is empty for now; the browser files factory sounds under `CATEGORIES`.

use crate::modulation::ModSource as S;

pub struct Mod {
    pub src: S,
    pub dest: u32,
    pub amt: f32,
    pub bipolar: bool,
    pub aux: S,
    /// Source curve of the row, -1..+1 (0 linear).
    pub curve: f32,
}

pub(crate) const fn m(src: S, dest: u32, amt: f32) -> Mod {
    Mod { src, dest, amt, bipolar: false, aux: S::None, curve: 0.0 }
}

pub struct FactoryPreset {
    pub name: &'static str,
    pub category: &'static str,
    pub params: &'static [(u32, f32)],
    pub mods: &'static [Mod],
    pub graphs: &'static [(usize, &'static [(f32, f32, f32)])],
    /// Names of MACRO 1-4.
    pub macros: [&'static str; 4],
}

/// The sound a freshly built engine holds before any preset is loaded. It is not part of the bank.
pub(crate) const BOOT_PARAMS: &[(u32, f32)] = &[
    (0, 0.55), (2, 1.0), (3, 45.0), (18, 1.0), (19, 1.0), (2400, 0.25),
    (106, 0.03), (113, 6.0), (118, 0.95),
    (180, 1.0), (181, 0.0), (182, 300.0), (183, 0.0), (184, 0.1), (187, 1.0),
    (200, 1.0), (203, 1.0), (204, 30.0),
    (230, 0.0), (231, 1.0), (232, 0.0), (233, 3.6), (234, 0.0),
    (10, 0.0), (12, 0.45), (13, 0.2),
];
pub(crate) static BOOT_MODS: [Mod; 6] = [
    m(S::Lfo1, 106, 0.05),
    m(S::Macro1, 106, 0.3),
    m(S::Macro2, 114, 0.5),
    m(S::Macro3, 182, 0.4),
    m(S::Macro4, 183, 0.6),
    m(S::Macro5, 184, 0.6),
];

/// Category folders of the factory location, in browser order.
pub const CATEGORIES: [&str; 16] = [
    "Arp", "Atmosphere", "Bass", "Bell", "Brass", "Chord", "Drum", "FX", "Keys", "Lead", "Pad", "Pluck", "Sequence",
    "Strings", "Synth", "Vocal",
];

#[cfg(not(test))]
static FACTORY: [FactoryPreset; 0] = [];
#[cfg(test)]
static FACTORY: [FactoryPreset; 8] = test_bank::BANK;

pub const NUM_PRESETS: usize = FACTORY.len();

pub fn factory() -> &'static [FactoryPreset] {
    &FACTORY
}

pub fn load_preset(index: usize) -> Option<&'static FactoryPreset> {
    FACTORY.get(index)
}

/// Inline patches the crate's tests load by index in place of a factory bank.
#[cfg(test)]
mod test_bank {
    use super::{m, FactoryPreset, Mod, S};

    const fn p(name: &'static str, category: &'static str, params: &'static [(u32, f32)], mods: &'static [Mod]) -> FactoryPreset {
        FactoryPreset { name, category, params, mods, graphs: &[], macros: ["Timbre", "Move", "Cutoff", "Reso"] }
    }

    const RAMP: &[(f32, f32, f32)] = &[(0.0, 0.0, 0.0), (0.5, 1.0, 0.0), (1.0, 0.0, 0.0)];

    pub(super) const BANK: [FactoryPreset; 8] = [
        p("Saw Bass", "Bass", &[(0, 0.6), (2, 1.0), (3, 30.0), (180, 1.0), (182, 600.0), (183, 0.3), (202, 300.0), (203, 0.6)],
            &[m(S::Macro3, 182, 0.5), m(S::Macro4, 183, 0.4), m(S::Lfo1, 182, 0.2)]),
        p("Two Osc", "Bass", &[(0, 0.5), (120, 1.0), (124, 7.0), (138, 0.6), (180, 1.0), (182, 900.0), (204, 120.0)],
            &[m(S::Macro3, 182, 0.4), m(S::Velocity, 118, 0.3)]),
        p("Sub Line", "Bass", &[(0, 0.55), (160, 1.0), (163, 0.7), (182, 400.0), (2, 1.0), (18, 1.0)],
            &[m(S::Macro3, 182, 0.6), m(S::ModWheel, 183, 0.3)]),
        FactoryPreset {
            graphs: &[(0, RAMP)],
            ..p("Pluck Arp", "Arp", &[(0, 0.5), (1500, 1.0), (1902, 3.0), (202, 200.0), (203, 0.0), (283, 1.0), (286, 0.25)],
                &[m(S::Macro3, 182, 0.5), m(S::Lfo1, 106, 0.3)])
        },
        p("Wide Lead", "Lead", &[(0, 0.45), (107, 5.0), (108, 0.3), (180, 1.0), (182, 2500.0), (1440, 1.0), (1443, 0.4)],
            &[m(S::Macro3, 182, 0.3), m(S::Aftertouch, 183, 0.3)]),
        p("Grit Keys", "Keys", &[(0, 0.5), (270, 1.0), (272, 0.3), (273, 0.4), (200, 2.0), (202, 600.0), (203, 0.2)],
            &[m(S::Macro1, 272, 0.4), m(S::Macro3, 182, 0.4)]),
        p("Slow Pad", "Pad", &[(0, 0.5), (200, 600.0), (204, 1500.0), (1455, 1.0), (1459, 0.3), (180, 1.0), (182, 1800.0)],
            &[m(S::Macro3, 182, 0.4), m(S::Lfo2, 106, 0.2)]),
        p("Noise Hit", "Drum", &[(0, 0.6), (170, 1.0), (172, 0.6), (200, 0.5), (202, 150.0), (203, 0.0), (204, 80.0)],
            &[m(S::Macro3, 182, 0.4), m(S::Velocity, 172, 0.3)]),
    ];
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BassSynthEngine;

    fn clip_state(e: &BassSynthEngine) -> Vec<f32> {
        let mut v: Vec<f32> = (1929..=1999).map(|id| e.get_param(id)).collect();
        v.push(e.clip_params.swing);
        v
    }

    const PLAIN: FactoryPreset = FactoryPreset {
        name: "Plain",
        category: "Bass",
        params: &[(182, 400.0), (3, 40.0)],
        mods: &[m(S::Macro3, 182, 0.5)],
        graphs: &[],
        macros: ["A", "B", "C", "D"],
    };
    const ARP: FactoryPreset = FactoryPreset {
        name: "Arp",
        category: "Arp",
        params: &[(1500, 1.0), (1902, 3.0)],
        mods: &[],
        graphs: &[(0, &[(0.0, 0.0, 0.0), (0.5, 1.0, 0.0), (1.0, 0.0, 0.0)])],
        macros: ["A", "B", "C", "D"],
    };

    #[test]
    fn loading_a_preset_leaves_the_clip_alone() {
        for (a, b) in [(&PLAIN, &ARP), (&ARP, &PLAIN), (&PLAIN, &PLAIN)] {
            let mut e = BassSynthEngine::new(48_000.0);
            e.apply_factory(a);
            let notes = [(0u8, 2u8, 50u8, 0.9f32), (4, 1, 55, 0.5), (9, 3, 43, 0.7), (14, 2, 60, 1.0)];
            for (k, &(st, len, pitch, vel)) in notes.iter().enumerate() {
                e.set_param(1940 + k as u32, crate::clip::ClipNote::new(st, len, pitch, vel).pack());
            }
            for (id, v) in [(1929, 1.0), (1930, 24.0), (1931, 1.0), (1932, -5.0), (1933, 1.0), (1934, 2.0), (1935, 3.0), (1936, 2.0), (1937, 1.0), (1938, 1.0), (1939, 1.0)] {
                e.set_param(id, v);
            }
            e.clip_params.swing = 0.3;
            let before = clip_state(&e);
            e.apply_factory(b);
            assert_eq!(clip_state(&e), before, "preset {} -> {} changed the clip", a.name, b.name);
        }
    }

    #[test]
    fn the_test_bank_loads_by_index_and_files_under_the_categories() {
        for i in 0..NUM_PRESETS {
            let mut e = BassSynthEngine::new(48_000.0);
            assert!(e.apply_preset(i));
            assert_eq!(e.active_preset, i);
        }
    }

    #[test]
    fn an_index_outside_the_bank_loads_nothing() {
        let mut e = BassSynthEngine::new(48_000.0);
        let before = e.get_param(182);
        assert!(!e.apply_preset(NUM_PRESETS));
        assert_eq!(e.get_param(182), before);
        assert!(load_preset(NUM_PRESETS).is_none());
        assert!(FACTORY.iter().all(|p| CATEGORIES.contains(&p.category)));
    }
}
