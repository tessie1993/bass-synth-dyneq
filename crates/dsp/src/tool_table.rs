//! The MIDI tools as the clip page lists them: groups, names, parameters with their ranges and choices,
//! the values the user has set and the run over the notes of the piano roll.

use crate::clip::CLIP_NOTES;
use crate::miditools::{self, MtCtx, MtNote};
use crate::roll::RollNote;

type Opts = &'static [(&'static str, f32)];

pub struct ToolParam {
    pub name: &'static str,
    pub def: f32,
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub pct: bool,
    pub unit: &'static str,
    /// Choices (label, value); empty for a stepped number.
    pub opts: Opts,
}

pub struct Tool {
    pub id: u32,
    pub group: &'static str,
    pub name: &'static str,
    pub params: &'static [ToolParam],
}

const fn num(name: &'static str, def: f32, min: f32, max: f32) -> ToolParam {
    ToolParam {
        name,
        def,
        min,
        max,
        step: 1.0,
        pct: false,
        unit: "",
        opts: &[],
    }
}

const fn ticks(name: &'static str, def: f32, min: f32, max: f32) -> ToolParam {
    ToolParam {
        name,
        def,
        min,
        max,
        step: 1.0,
        pct: false,
        unit: "/32",
        opts: &[],
    }
}

const fn pct(name: &'static str, def: f32, min: f32) -> ToolParam {
    ToolParam {
        name,
        def,
        min,
        max: 1.0,
        step: 0.05,
        pct: true,
        unit: "",
        opts: &[],
    }
}

const fn pick(name: &'static str, def: f32, opts: Opts) -> ToolParam {
    ToolParam {
        name,
        def,
        min: 0.0,
        max: 0.0,
        step: 1.0,
        pct: false,
        unit: "",
        opts,
    }
}

const T8: f32 = 8.0 / 3.0;
const T16: f32 = 4.0 / 3.0;
const STEP: Opts = &[("1/32", 1.0), ("1/16", 2.0), ("1/8", 4.0), ("1/4", 8.0)];
const YES_NO: Opts = &[("Yes", 1.0), ("No", 0.0)];
const CHORD: Opts = &[("Triad", 0.0), ("7th", 1.0), ("9th", 2.0)];
const VOICING: Opts = &[("Close", 0.0), ("Open", 1.0)];
const CHORD_LEN: Opts = &[("1/4", 8.0), ("1/2", 16.0), ("1 bar", 32.0), ("2 bars", 64.0)];
const PROGRESSION: Opts = &[
    ("Random", -1.0),
    ("I vi IV V", 0.0),
    ("I V vi IV", 1.0),
    ("vi IV I V", 2.0),
    ("I IV V IV", 3.0),
    ("ii V I I", 4.0),
    ("I vii vi V", 5.0),
    ("I IV I V", 6.0),
    ("vi V IV V", 7.0),
];
const ROLLING: Opts = &[
    ("- x x x", 0.0),
    ("- x - x", 1.0),
    ("- - x x", 2.0),
    ("x - x x", 3.0),
    ("- x x -", 4.0),
];
const DIRECTION: Opts = &[("Up", 0.0), ("Down", 1.0), ("Up/Down", 2.0), ("Random", 3.0)];
const CENTRE: Opts = &[("Keep", -1.0), ("Soft", 6.0), ("Mid", 10.0), ("Hard", 14.0)];
const TRANSPOSE: Opts = &[("Semitones", 0.0), ("Scale steps", 1.0)];
const TIME: Opts = &[("Double time", 0.0), ("Half time", 1.0)];
const GRID: Opts = &[
    ("1/32", 1.0),
    ("1/16", 2.0),
    ("1/8", 4.0),
    ("1/4", 8.0),
    ("1/8T", T8),
    ("1/16T", T16),
];
const LENGTHS: Opts = &[("Keep", 0.0), ("Quantise", 1.0)];

/// Tools in menu order.
pub const TOOLS: &[Tool] = &[
    Tool {
        id: miditools::TOOL_CHORDS,
        group: "Chords",
        name: "Chords from notes",
        params: &[
            pick("Chord", 0.0, CHORD),
            num("Inversion", 0.0, 0.0, 3.0),
            pick("Voicing", 0.0, VOICING),
            ticks("Strum", 0.0, 0.0, 8.0),
            pick("Keep root", 1.0, YES_NO),
        ],
    },
    Tool {
        id: miditools::TOOL_PROGRESSION,
        group: "Chords",
        name: "Progression",
        params: &[
            pick("Chord", 0.0, CHORD),
            num("Inversion", 0.0, 0.0, 3.0),
            pick("Voicing", 0.0, VOICING),
            ticks("Strum", 0.0, 0.0, 8.0),
            pick("Chord length", 32.0, CHORD_LEN),
            num("Octave", 3.0, 1.0, 6.0),
            pick("Progression", -1.0, PROGRESSION),
        ],
    },
    Tool {
        id: miditools::TOOL_EUCLID,
        group: "Patterns",
        name: "Euclidean rhythm",
        params: &[
            num("Pulses", 5.0, 0.0, 32.0),
            num("Steps", 16.0, 1.0, 32.0),
            num("Rotate", 0.0, 0.0, 31.0),
            pick("Step", 2.0, STEP),
            num("Octave", 2.0, 0.0, 6.0),
            num("Degree", 0.0, -7.0, 7.0),
            pct("Accent", 0.5, 0.0),
        ],
    },
    Tool {
        id: miditools::TOOL_PROB_BASS,
        group: "Patterns",
        name: "Probability bass",
        params: &[
            pct("Density", 0.6, 0.0),
            pick("Step", 2.0, STEP),
            num("Octave", 1.0, 0.0, 5.0),
            num("Range", 4.0, 0.0, 14.0),
            pct("Root bias", 0.5, 0.0),
            pct("Octave jumps", 0.15, 0.0),
            pct("Long notes", 0.2, 0.0),
        ],
    },
    Tool {
        id: miditools::TOOL_ROLLING,
        group: "Patterns",
        name: "Rolling bass",
        params: &[
            pick("Pattern", 0.0, ROLLING),
            num("Octave", 1.0, 0.0, 5.0),
            pct("Variation", 0.15, 0.0),
            pick("Follow notes", 1.0, YES_NO),
        ],
    },
    Tool {
        id: miditools::TOOL_WALKER,
        group: "Patterns",
        name: "Melody walker",
        params: &[
            pick("Step", 2.0, STEP),
            num("Max leap", 2.0, 1.0, 7.0),
            num("Range oct", 1.0, 1.0, 3.0),
            pct("Rests", 0.2, 0.0),
            pct("Long notes", 0.25, 0.0),
            num("Octave", 3.0, 1.0, 6.0),
        ],
    },
    Tool {
        id: miditools::TOOL_ARPEGGIATE,
        group: "Patterns",
        name: "Arpeggiate",
        params: &[
            pick("Direction", 0.0, DIRECTION),
            pick("Rate", 2.0, STEP),
            num("Octaves", 1.0, 1.0, 3.0),
            pct("Gate", 0.9, 0.1),
        ],
    },
    Tool {
        id: miditools::TOOL_RAND_PITCH,
        group: "Randomise",
        name: "Pitch in scale",
        params: &[pct("Amount", 0.5, 0.0), num("Range", 3.0, 1.0, 14.0)],
    },
    Tool {
        id: miditools::TOOL_RAND_VEL,
        group: "Randomise",
        name: "Velocity",
        params: &[pct("Amount", 0.5, 0.0), pick("Centre", -1.0, CENTRE)],
    },
    Tool {
        id: miditools::TOOL_HUMANISE,
        group: "Randomise",
        name: "Humanise timing",
        params: &[pct("Timing", 0.3, 0.0), pct("Velocity", 0.2, 0.0)],
    },
    Tool {
        id: miditools::TOOL_RAND_LEN,
        group: "Randomise",
        name: "Note length",
        params: &[
            ticks("Min", 1.0, 1.0, 64.0),
            ticks("Max", 8.0, 1.0, 64.0),
            pick("Step", 1.0, STEP),
        ],
    },
    Tool {
        id: miditools::TOOL_DENSITY,
        group: "Randomise",
        name: "Density",
        params: &[pct("Thin / fill", -0.3, -1.0), pick("Step", 2.0, STEP)],
    },
    Tool {
        id: miditools::TOOL_FOLD,
        group: "Transform",
        name: "Fold to scale",
        params: &[],
    },
    Tool {
        id: miditools::TOOL_TRANSPOSE,
        group: "Transform",
        name: "Transpose",
        params: &[num("Amount", 12.0, -24.0, 24.0), pick("Mode", 0.0, TRANSPOSE)],
    },
    Tool {
        id: miditools::TOOL_INVERT,
        group: "Transform",
        name: "Invert",
        params: &[pick("Fold to scale", 1.0, YES_NO)],
    },
    Tool {
        id: miditools::TOOL_REVERSE,
        group: "Transform",
        name: "Reverse",
        params: &[],
    },
    Tool {
        id: miditools::TOOL_TIME,
        group: "Transform",
        name: "Double / halve time",
        params: &[pick("Mode", 0.0, TIME)],
    },
    Tool {
        id: miditools::TOOL_QUANTISE,
        group: "Transform",
        name: "Quantise",
        params: &[
            pick("Grid", 2.0, GRID),
            pct("Strength", 1.0, 0.0),
            pick("Lengths", 0.0, LENGTHS),
        ],
    },
    Tool {
        id: miditools::TOOL_LEGATO,
        group: "Transform",
        name: "Legato",
        params: &[ticks("Gap", 0.0, 0.0, 8.0)],
    },
];

const MAX_PARAMS: usize = 16;
const SEED_LIMIT: f64 = 1e9;

/// The chosen tool, the values set for every tool, the seed and the notes a preview started from.
pub struct ToolState {
    at: usize,
    vals: Vec<Vec<f32>>,
    pub seed: u32,
    pub base: Option<Vec<RollNote>>,
}

impl Default for ToolState {
    fn default() -> Self {
        Self {
            at: TOOLS.iter().position(|t| t.id == miditools::TOOL_EUCLID).unwrap_or(0),
            vals: TOOLS.iter().map(|t| t.params.iter().map(|p| p.def).collect()).collect(),
            seed: 0,
            base: None,
        }
    }
}

impl ToolState {
    pub fn tool(&self) -> &'static Tool {
        &TOOLS[self.at]
    }

    pub fn select(&mut self, id: u32) {
        if let Some(i) = TOOLS.iter().position(|t| t.id == id) {
            self.at = i;
        }
    }

    fn param(&self, i: usize) -> Option<(&'static ToolParam, f32)> {
        Some((self.tool().params.get(i)?, *self.vals[self.at].get(i)?))
    }

    /// Value of parameter `i`; for a choice, the index of the chosen entry.
    pub fn value(&self, i: usize) -> f32 {
        match self.param(i) {
            Some((p, v)) if !p.opts.is_empty() => p.opts.iter().position(|o| o.1 == v).unwrap_or(0) as f32,
            Some((_, v)) => v,
            None => 0.0,
        }
    }

    /// Picks entry `v` of a choice.
    pub fn set(&mut self, i: usize, v: usize) {
        if let Some(o) = self.param(i).and_then(|(p, _)| p.opts.get(v)) {
            self.vals[self.at][i] = o.1;
        }
    }

    /// Steps a number by `dir` steps inside its range.
    pub fn bump(&mut self, i: usize, dir: i32) {
        if let Some((p, v)) = self.param(i).filter(|(p, _)| p.opts.is_empty()) {
            let step = p.step as f64;
            let next = ((v as f64 + dir as f64 * step) / step).round() * step;
            self.vals[self.at][i] = (next as f32).min(p.max).max(p.min);
        }
    }

    /// Readout of a stepped number.
    pub fn text(&self, i: usize) -> String {
        match self.param(i) {
            Some((p, v)) if p.pct => format!("{}%", (v as f64 * 100.0).round() as i32),
            Some((p, v)) => format!("{}{}", v.round() as i32, p.unit),
            None => String::new(),
        }
    }

    /// Seed from a typed number.
    pub fn set_seed(&mut self, v: f64) -> bool {
        if v.is_finite() {
            self.seed = (v.round().abs() % SEED_LIMIT) as u32;
        }
        v.is_finite()
    }

    /// Seed from a random number in 0..1.
    pub fn roll_seed(&mut self, random: f64) {
        self.seed = (random.clamp(0.0, 1.0) * 1e6) as u32;
    }

    /// Runs the tool over the preview base (taken from `notes` on the first run) and returns the result.
    pub fn run(&mut self, notes: &[RollNote], clip_len: i32, root: i32, scale: usize) -> Vec<RollNote> {
        let base = self.base.get_or_insert_with(|| notes.to_vec());
        let input: Vec<MtNote> = base
            .iter()
            .map(|n| MtNote {
                start: n.s,
                len: n.l,
                pitch: n.p,
                vel: n.v,
                sel: n.sel,
            })
            .collect();
        let mut params = [0.0f32; MAX_PARAMS];
        for (slot, v) in params.iter_mut().zip(&self.vals[self.at]) {
            *slot = *v;
        }
        let ctx = MtCtx {
            clip_len,
            root: root.rem_euclid(12),
            scale,
            seed: self.seed,
            max_notes: CLIP_NOTES,
        };
        miditools::run(TOOLS[self.at].id, &ctx, &params, &input)
            .iter()
            .map(|m| RollNote {
                s: m.start,
                l: m.len,
                p: m.pitch,
                v: m.vel,
                m: false,
                sel: m.sel,
            })
            .collect()
    }

    /// How many notes a run works on: the selected ones, or 0 for the whole clip.
    pub fn target(&self, notes: &[RollNote]) -> usize {
        let from = self.base.as_deref().unwrap_or(notes);
        from.iter().filter(|n| n.sel).count()
    }

    pub fn status(&self, notes: &[RollNote]) -> String {
        let mut s = match self.target(notes) {
            0 => "Works on the whole clip".to_string(),
            1 => "Works on 1 selected note".to_string(),
            n => format!("Works on {n} selected notes"),
        };
        if self.base.is_some() {
            s.push_str(" · preview: KEEP or REVERT");
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_is_listed_once_with_valid_defaults() {
        let mut ids: Vec<u32> = TOOLS.iter().map(|t| t.id).collect();
        ids.sort();
        assert_eq!(ids, (0..miditools::NUM_TOOLS).collect::<Vec<_>>());
        for t in TOOLS {
            assert!(t.params.len() <= MAX_PARAMS, "{}", t.name);
            for p in t.params {
                if p.opts.is_empty() {
                    assert!(p.min <= p.def && p.def <= p.max, "{} {}", t.name, p.name);
                } else {
                    assert!(p.opts.iter().any(|o| o.1 == p.def), "{} {}", t.name, p.name);
                }
            }
        }
    }

    #[test]
    fn values_step_inside_their_range_and_choices_pick_entries() {
        let mut s = ToolState::default();
        assert_eq!(s.tool().name, "Euclidean rhythm");
        assert_eq!(s.value(0), 5.0);
        s.bump(0, -1);
        assert_eq!(s.text(0), "4");
        for _ in 0..40 {
            s.bump(0, 1);
        }
        assert_eq!(s.value(0), 32.0);
        assert_eq!(s.value(3), 1.0);
        s.set(3, 3);
        assert_eq!(s.vals[s.at][3], 8.0);
        s.bump(3, 1);
        assert_eq!(s.vals[s.at][3], 8.0);
        s.bump(6, 1);
        assert_eq!(s.text(6), "55%");
        s.select(miditools::TOOL_LEGATO);
        assert_eq!(s.text(0), "0/32");
        s.select(miditools::TOOL_EUCLID);
        assert_eq!(s.value(0), 32.0);
    }

    #[test]
    fn seeds_and_status() {
        let mut s = ToolState::default();
        assert!(s.set_seed(-1234.4));
        assert_eq!(s.seed, 1234);
        assert!(!s.set_seed(f64::NAN));
        s.roll_seed(0.5);
        assert_eq!(s.seed, 500_000);
        let mut notes = vec![RollNote::new(0, 2, 48, 8, false), RollNote::new(4, 2, 50, 8, false)];
        assert_eq!(s.status(&notes), "Works on the whole clip");
        notes[0].sel = true;
        assert_eq!(s.status(&notes), "Works on 1 selected note");
    }

    #[test]
    fn a_run_keeps_its_base_until_the_preview_ends() {
        let mut s = ToolState::default();
        s.select(miditools::TOOL_TRANSPOSE);
        let notes = vec![RollNote::new(0, 2, 48, 8, false)];
        let out = s.run(&notes, 32, 0, 12);
        assert_eq!(out[0].p, 60);
        let again = s.run(&out, 32, 0, 12);
        assert_eq!(again[0].p, 60);
        assert!(s.status(&again).ends_with("KEEP or REVERT"));
        s.base = None;
        assert_eq!(s.run(&again, 32, 0, 12)[0].p, 72);
    }
}
