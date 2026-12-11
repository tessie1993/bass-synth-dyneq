//! ARP and CLIP slot banks: 12 slots per bank, factory banks built from the factory arp and clip
//! libraries, user banks and clips, the slot clipboard, clip note undo and a binary blob for storage.

use crate::clip::{ClipNote, LanePoint, CLIP_MAX_SIXTEENTHS, CLIP_NOTES, LANE_MACROS, LANE_POINTS};
use crate::clip_rec::{RecSettings, Take};
use crate::factory_arps::{self, ARP_CATEGORIES};
use crate::factory_clips::{self, CLIP_BANKS};
use crate::miditools::SCALE_NAMES;

pub const SLOTS: usize = 12;
pub const KIND_ARP: usize = 0;
pub const KIND_CLIP: usize = 1;
pub const ARP_SLOT_PARAM: u32 = 1924;
pub const CLIP_NOTE_BASE: u32 = 1940;
/// Clip notes 1-60 are parameters from `CLIP_NOTE_BASE`, as they were when a clip held 60 notes; notes 61 on
/// follow from `CLIP_NOTE_EXT_BASE`.
pub const CLIP_NOTE_FIRST: usize = 60;
pub const CLIP_NOTE_EXT_BASE: u32 = 7000;

/// Parameter of clip note `k`.
pub const fn clip_note_param(k: usize) -> u32 {
    if k < CLIP_NOTE_FIRST {
        CLIP_NOTE_BASE + k as u32
    } else {
        CLIP_NOTE_EXT_BASE + (k - CLIP_NOTE_FIRST) as u32
    }
}

/// Clip note a parameter holds.
pub fn clip_note_index(id: u32) -> Option<usize> {
    let first = CLIP_NOTE_FIRST as u32;
    match id {
        _ if (CLIP_NOTE_BASE..CLIP_NOTE_BASE + first).contains(&id) => Some((id - CLIP_NOTE_BASE) as usize),
        _ if (CLIP_NOTE_EXT_BASE..CLIP_NOTE_EXT_BASE + CLIP_NOTES as u32 - first).contains(&id) => {
            Some((id - CLIP_NOTE_EXT_BASE) as usize + CLIP_NOTE_FIRST)
        }
        _ => None,
    }
}
/// Clip slot the clip parameters edit, and the clip module's TRIGGER MODE.
pub const CLIP_SLOT_PARAM: u32 = 1514;
pub const CLIP_TRIGGER_PARAM: u32 = 1515;
/// MIDI Input Trigger Octave of the clip and the arp module.
pub const CLIP_TRIG_OCT_PARAM: u32 = 1516;
pub const ARP_TRIG_OCT_PARAM: u32 = 1517;
/// First of the clip's macro lane point parameters.
pub const CLIP_LANE_BASE: u32 = 5400;
const HISTORY_MAX: usize = 100;
/// The fourth layout: clip slots hold up to 1024 notes over 16 bars (a two-byte note count and start), and the
/// record settings follow the trigger octaves.
const BLOB_MAGIC: &[u8; 4] = b"SQB4";
/// The third layout: arp slots carry the automation lanes, clip slots their macro lane points; the clip
/// TRIGGER MODE and the clip and arp trigger octaves after the key, scale and preview slot.
const BLOB_MAGIC_V3: &[u8; 4] = b"SQB3";
/// The second layout: no lanes, TRIGGER MODE or trigger octaves.
const BLOB_MAGIC_V2: &[u8; 4] = b"SQB2";
/// The first layout: arp slots without the pattern, clip slots without the offset quantise.
const BLOB_MAGIC_V1: &[u8; 4] = b"SQB1";
const ARP_V1_N: usize = 58;
const CLIP_SET_V1_N: usize = 14;

/// Arp values the second layout stored per slot.
const ARP_V2_N: usize = 58 + 8 + crate::arp::PAT_NOTES + crate::arp::PAT_STEPS;
/// Every arp parameter a slot holds: GATE, 1900..=1922, the step lane, then the pattern settings, its note
/// events, its velocity / strum lane, the automation lane targets and the automation steps.
pub const ARP_N: usize = ARP_V2_N + crate::arp::ARP_LANES + crate::arp::PAT_STEPS;
pub const ARP_IDS: [u32; ARP_N] = {
    let mut a = [0u32; ARP_N];
    a[0] = 1504;
    let mut i = 0;
    while i < 23 {
        a[1 + i] = 1900 + i as u32;
        i += 1;
    }
    a[24] = 3500;
    a[25] = 3501;
    let mut k = 0;
    while k < 32 {
        a[26 + k] = 3504 + k as u32;
        k += 1;
    }
    let mut k = 0;
    while k < 8 {
        a[ARP_V1_N + k] = 5010 + k as u32;
        k += 1;
    }
    let mut k = 0;
    while k < crate::arp::PAT_NOTES {
        a[ARP_V1_N + 8 + k] = 5100 + k as u32;
        k += 1;
    }
    let mut k = 0;
    while k < crate::arp::PAT_STEPS {
        a[ARP_V1_N + 8 + crate::arp::PAT_NOTES + k] = 5200 + k as u32;
        k += 1;
    }
    let mut k = 0;
    while k < crate::arp::ARP_LANES {
        a[ARP_V2_N + k] = 5026 + k as u32;
        k += 1;
    }
    let mut k = 0;
    while k < crate::arp::PAT_STEPS {
        a[ARP_V2_N + crate::arp::ARP_LANES + k] = 5300 + k as u32;
        k += 1;
    }
    a
};

/// Clip settings a slot holds: loop start / end, offset, rate feel, LENGTH .. NOTE GATE, offset quantise.
pub const CLIP_SET_N: usize = 15;
pub const CLIP_SET_IDS: [u32; CLIP_SET_N] = [
    1925, 1926, 1927, 1928, 1930, 1931, 1932, 1933, 1934, 1935, 1936, 1937, 1938, 1939, 5000,
];
pub const CLIP_SET_DEFAULTS: [f32; CLIP_SET_N] = [
    0.0, 0.0, 0.0, 0.0, 16.0, 0.0, 0.0, 0.0, 2.0, 2.0, 1.0, 0.0, 0.0, 1.0, 3.0,
];
const CLIP_LOOP_START_AT: usize = 0;
const CLIP_OFFSET_AT: usize = 2;
const CLIP_LENGTH_AT: usize = 4;

/// What the engine's rack holds of a clip slot that is not the selected one: settings, notes, lane points.
pub const CLIP_RACK_N: usize = CLIP_SET_N + CLIP_NOTES + LANE_POINTS;
pub const CLIP_RACK_IDS: [u32; CLIP_RACK_N] = {
    let mut a = [0u32; CLIP_RACK_N];
    let mut i = 0;
    while i < CLIP_SET_N {
        a[i] = CLIP_SET_IDS[i];
        i += 1;
    }
    let mut k = 0;
    while k < CLIP_NOTES {
        a[CLIP_SET_N + k] = clip_note_param(k);
        k += 1;
    }
    let mut k = 0;
    while k < LANE_POINTS {
        a[CLIP_SET_N + CLIP_NOTES + k] = CLIP_LANE_BASE + k as u32;
        k += 1;
    }
    a
};

/// A clip slot note in 1/32 ticks; muted notes stay in the slot but do not play.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SlotNote {
    pub s: u16,
    pub l: u8,
    pub p: u8,
    pub v: u8,
    pub m: bool,
}

impl SlotNote {
    pub fn new(s: i32, l: i32, p: i32, v: i32, m: bool) -> Self {
        let end = CLIP_MAX_SIXTEENTHS as i32 * 2;
        let s = s.clamp(0, end - 1);
        Self {
            s: s as u16,
            l: l.clamp(1, 64).min(end - s) as u8,
            p: p.clamp(0, 127) as u8,
            v: v.clamp(0, 15) as u8,
            m,
        }
    }

    pub(crate) fn clip_note(&self) -> ClipNote {
        ClipNote {
            start: self.s,
            len: self.l,
            pitch: self.p,
            vel: self.v,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ArpSlot {
    pub name: String,
    pub vals: [f32; ARP_N],
}

impl Default for ArpSlot {
    fn default() -> Self {
        Self::from_params(String::new(), &crate::arp::ArpParams::default())
    }
}

impl ArpSlot {
    fn from_params(name: String, p: &crate::arp::ArpParams) -> Self {
        let pairs = factory_arps::arp_pairs(p);
        let vals = core::array::from_fn(|i| pairs.iter().find(|q| q.0 == ARP_IDS[i]).map_or(0.0, |q| q.1));
        Self { name, vals }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ClipSlot {
    pub name: String,
    pub genre: String,
    pub bpm: u16,
    pub set: [f32; CLIP_SET_N],
    pub notes: Vec<SlotNote>,
    /// Macro lane points, by lane then tick.
    pub lanes: Vec<LanePoint>,
}

impl Default for ClipSlot {
    fn default() -> Self {
        Self {
            name: String::new(),
            genre: String::new(),
            bpm: 0,
            set: CLIP_SET_DEFAULTS,
            notes: Vec::new(),
            lanes: Vec::new(),
        }
    }
}

impl ClipSlot {
    pub fn length16(&self) -> u16 {
        self.set[CLIP_LENGTH_AT].round().clamp(1.0, CLIP_MAX_SIXTEENTHS as f32) as u16
    }

    /// The clip note parameters: unmuted notes in start order.
    pub fn packed(&self) -> [f32; CLIP_NOTES] {
        let mut out = [0.0; CLIP_NOTES];
        for (o, n) in out.iter_mut().zip(self.notes.iter().filter(|n| !n.m)) {
            *o = n.clip_note().pack();
        }
        out
    }

    pub fn set_notes(&mut self, notes: &[SlotNote]) {
        self.notes = sorted(notes);
    }

    /// The slot as the engine's rack takes it, in `CLIP_RACK_IDS` order.
    pub fn rack_values(&self) -> Vec<f32> {
        let mut v = self.set.to_vec();
        v.extend_from_slice(&self.packed());
        v.extend_from_slice(&self.lane_packed());
        v
    }

    /// The 64 lane point parameters.
    pub fn lane_packed(&self) -> [f32; LANE_POINTS] {
        let mut out = [0.0; LANE_POINTS];
        for (o, p) in out.iter_mut().zip(&self.lanes) {
            *o = p.pack();
        }
        out
    }

    /// Points of macro lane `lane` in tick order.
    pub fn lane_points(&self, lane: u8) -> Vec<LanePoint> {
        self.lanes.iter().filter(|p| p.lane == lane).copied().collect()
    }

    /// Replaces the points of macro lane `lane` with (tick, value) pairs, one point per tick (the first given
    /// for a tick). Returns false, changing nothing, when the slot's lanes would need more than `LANE_POINTS`.
    pub fn set_lane(&mut self, lane: u8, pts: &[(i32, i32)]) -> bool {
        let lane = lane.min(LANE_MACROS as u8 - 1);
        let mut mine: Vec<LanePoint> = pts.iter().map(|&(t, v)| LanePoint::new(t, lane as i32, v)).collect();
        mine.sort_by_key(|p| p.tick);
        mine.dedup_by_key(|p| p.tick);
        if self.lanes.iter().filter(|p| p.lane != lane).count() + mine.len() > LANE_POINTS {
            return false;
        }
        self.lanes.retain(|p| p.lane != lane);
        self.lanes.extend(mine);
        self.lanes = sorted_lanes(&self.lanes);
        true
    }
}

impl ClipSlot {
    /// Wrap Clip to Begin Here: with the clip running from `start16` to `end16` and playback starting at `off16`
    /// (sixteenths), notes and lane points in that span move back by offset - start, those before the offset
    /// wrapping round to the end, and the offset goes to the start. The slot's start, length and offset take
    /// these values. False, changing nothing, when the offset already is the start.
    pub fn wrap(&mut self, start16: i32, off16: i32, end16: i32) -> bool {
        let max = CLIP_MAX_SIXTEENTHS as i32;
        let end16 = end16.clamp(1, max);
        let start16 = start16.clamp(0, end16 - 1);
        let off16 = off16.clamp(start16, end16 - 1);
        if off16 == start16 {
            return false;
        }
        let (lo, hi, d) = (start16 * 2, end16 * 2, (off16 - start16) * 2);
        let at = |t: i32| {
            if (lo..hi).contains(&t) {
                lo + (t - lo - d).rem_euclid(hi - lo)
            } else {
                t
            }
        };
        let lane_ticks: Vec<i32> = self.lanes.iter().map(|p| at(p.tick as i32)).collect();
        // Lane ticks are u8: a long clip can wrap one past 255, which would silently move it. Refuse the
        // whole operation rather than place a point on the wrong tick.
        if lane_ticks.iter().any(|&t| t < 0 || t > u8::MAX as i32) {
            return false;
        }
        let notes: Vec<SlotNote> = self
            .notes
            .iter()
            .map(|n| SlotNote::new(at(n.s as i32), n.l as i32, n.p as i32, n.v as i32, n.m))
            .collect();
        self.set_notes(&notes);
        for (p, &t) in self.lanes.iter_mut().zip(&lane_ticks) {
            p.tick = t as u8;
        }
        self.lanes = sorted_lanes(&self.lanes);
        self.set[CLIP_LOOP_START_AT] = start16 as f32;
        self.set[CLIP_OFFSET_AT] = start16 as f32;
        self.set[CLIP_LENGTH_AT] = end16 as f32;
        true
    }
}

fn sorted_lanes(pts: &[LanePoint]) -> Vec<LanePoint> {
    let mut v: Vec<LanePoint> = pts.iter().filter(|p| p.on).copied().collect();
    v.sort_by_key(|p| (p.lane, p.tick));
    v.truncate(LANE_POINTS);
    v
}

fn sorted(notes: &[SlotNote]) -> Vec<SlotNote> {
    let mut v = notes.to_vec();
    v.sort_by_key(|n| (n.s, n.p));
    v.truncate(CLIP_NOTES);
    v
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bank<T> {
    pub name: String,
    pub modified: bool,
    pub active: usize,
    pub edit_all: bool,
    pub slots: Vec<T>,
}

impl<T: Clone + Default> Bank<T> {
    fn new(name: &str, mut slots: Vec<T>) -> Self {
        slots.resize(SLOTS, T::default());
        Self {
            name: name.into(),
            modified: false,
            active: 0,
            edit_all: false,
            slots,
        }
    }
    fn replace(&mut self, name: &str, slots: Vec<T>) {
        *self = Self {
            edit_all: self.edit_all,
            ..Self::new(name, slots)
        };
    }
}

/// Undo for the active clip slot's notes. `base` is the last committed state.
#[derive(Clone, Debug, Default)]
pub struct NoteHistory {
    pub base: Vec<SlotNote>,
    undo: Vec<Vec<SlotNote>>,
    redo: Vec<Vec<SlotNote>>,
}

impl NoteHistory {
    pub fn depth(&self) -> (usize, usize) {
        (self.undo.len(), self.redo.len())
    }
}

#[derive(Clone, Debug)]
pub struct SeqBanks {
    pub arp: Bank<ArpSlot>,
    pub clip: Bank<ClipSlot>,
    pub user_arp: Vec<(String, Vec<ArpSlot>)>,
    pub user_clip: Vec<(String, Vec<ClipSlot>)>,
    pub user_clips: Vec<ClipSlot>,
    pub clip_key: u8,
    pub clip_scale: u8,
    pub preview: usize,
    /// TRIGGER MODE: 0 Mono, 1 Poly.
    pub clip_trigger: u8,
    /// MIDI Input Trigger Octave of the clip and the arp module (0 Off).
    pub clip_trig_oct: u8,
    pub arp_trig_oct: u8,
    /// Record mode, metronome and count-in of the clip page.
    pub rec: RecSettings,
    /// A recording into the active clip slot in progress.
    pub take: Take,
    arp_board: Option<ArpSlot>,
    clip_board: Option<ClipSlot>,
    pub hist: NoteHistory,
}

impl Default for SeqBanks {
    fn default() -> Self {
        let mut b = Self {
            arp: Bank::new(ARP_CATEGORIES[0], factory_arp_bank(0)),
            clip: Bank::new(CLIP_BANKS[0], factory_clip_bank(0)),
            user_arp: Vec::new(),
            user_clip: Vec::new(),
            user_clips: Vec::new(),
            clip_key: 9,
            clip_scale: 1,
            preview: 0,
            clip_trigger: 0,
            clip_trig_oct: crate::seq_rack::TRIG_OCT_DEFAULT,
            arp_trig_oct: crate::seq_rack::TRIG_OCT_DEFAULT,
            rec: RecSettings::default(),
            take: Take::default(),
            arp_board: None,
            clip_board: None,
            hist: NoteHistory::default(),
        };
        b.reset_history();
        b
    }
}

/// Factory arp bank `i`: the first 12 arps of arp category `i`.
pub fn factory_arp_bank(i: usize) -> Vec<ArpSlot> {
    let Some(cat) = ARP_CATEGORIES.get(i) else {
        return Vec::new();
    };
    (0..factory_arps::ARP_COUNT)
        .filter_map(factory_arps::factory_arp)
        .filter(|a| a.category == *cat)
        .take(SLOTS)
        .map(|a| ArpSlot::from_params(a.name.into(), &a.params))
        .collect()
}

fn clip_slot_of(c: &factory_clips::FactoryClip) -> ClipSlot {
    let mut set = CLIP_SET_DEFAULTS;
    set[CLIP_LENGTH_AT] = c.len16 as f32;
    let notes: Vec<SlotNote> = c
        .clip_notes(0)
        .iter()
        .map(|n| SlotNote::new(n.start as i32, n.len as i32, n.pitch as i32, n.vel as i32, false))
        .collect();
    ClipSlot {
        name: c.name.into(),
        genre: c.category.into(),
        bpm: c.bpm.0,
        set,
        notes: sorted(&notes),
        lanes: Vec::new(),
    }
}

/// Factory clip bank `i`: the first 12 clips of clip bank `i` that fit a slot (4 bars, 60 notes).
pub fn factory_clip_bank(i: usize) -> Vec<ClipSlot> {
    let Some(bank) = CLIP_BANKS.get(i) else {
        return Vec::new();
    };
    (0..factory_clips::CLIP_COUNT)
        .filter_map(factory_clips::factory_clip)
        .filter(|c| c.bank == *bank && c.len16 as u16 <= CLIP_MAX_SIXTEENTHS && c.notes.len() <= CLIP_NOTES)
        .take(SLOTS)
        .map(|c| clip_slot_of(&c))
        .collect()
}

pub fn factory_bank_names(kind: usize) -> &'static [&'static str] {
    if kind == KIND_ARP {
        &ARP_CATEGORIES
    } else {
        &CLIP_BANKS
    }
}

fn upsert<T: Clone>(list: &mut Vec<(String, T)>, name: &str, v: T) {
    match list.iter_mut().find(|e| e.0 == name) {
        Some(e) => e.1 = v,
        None => {
            list.push((name.into(), v));
            list.sort_by(|a, b| a.0.cmp(&b.0));
        }
    }
}

impl SeqBanks {
    pub fn active_clip(&self) -> &ClipSlot {
        &self.clip.slots[self.clip.active]
    }

    fn active_clip_mut(&mut self) -> &mut ClipSlot {
        let i = self.clip.active;
        &mut self.clip.slots[i]
    }

    pub fn user_bank_names(&self, kind: usize) -> Vec<&str> {
        if kind == KIND_ARP {
            self.user_arp.iter().map(|e| e.0.as_str()).collect()
        } else {
            self.user_clip.iter().map(|e| e.0.as_str()).collect()
        }
    }

    pub fn load_factory(&mut self, kind: usize, i: usize) -> bool {
        let names = factory_bank_names(kind);
        let Some(name) = names.get(i) else { return false };
        if kind == KIND_ARP {
            self.arp.replace(name, factory_arp_bank(i));
        } else {
            self.clip.replace(name, factory_clip_bank(i));
            self.reset_history();
        }
        true
    }

    pub fn load_user(&mut self, kind: usize, i: usize) -> bool {
        if kind == KIND_ARP {
            let Some((n, s)) = self.user_arp.get(i).cloned() else {
                return false;
            };
            self.arp.replace(&n, s);
        } else {
            let Some((n, s)) = self.user_clip.get(i).cloned() else {
                return false;
            };
            self.clip.replace(&n, s);
            self.reset_history();
        }
        true
    }

    pub fn init_bank(&mut self, kind: usize) {
        if kind == KIND_ARP {
            self.arp.replace("Init", Vec::new());
        } else {
            self.clip.replace("Init", Vec::new());
            self.reset_history();
        }
    }

    pub fn save_user(&mut self, kind: usize, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() {
            return false;
        }
        if kind == KIND_ARP {
            upsert(&mut self.user_arp, name, self.arp.slots.clone());
            self.arp.name = name.into();
            self.arp.modified = false;
        } else {
            upsert(&mut self.user_clip, name, self.clip.slots.clone());
            self.clip.name = name.into();
            self.clip.modified = false;
        }
        true
    }

    /// Deletes the user bank of the loaded bank's name.
    pub fn delete_user(&mut self, kind: usize) -> bool {
        fn drop_named<T>(list: &mut Vec<(String, T)>, name: &str) -> bool {
            let Some(i) = list.iter().position(|e| e.0 == name) else {
                return false;
            };
            list.remove(i);
            true
        }
        let gone = if kind == KIND_ARP {
            drop_named(&mut self.user_arp, &self.arp.name)
        } else {
            drop_named(&mut self.user_clip, &self.clip.name)
        };
        if gone {
            if kind == KIND_ARP {
                self.arp.modified = true;
            } else {
                self.clip.modified = true;
            }
        }
        gone
    }

    pub fn select(&mut self, kind: usize, slot: usize) -> bool {
        let slot = slot.min(SLOTS - 1);
        if kind == KIND_ARP {
            self.arp.active = slot;
        } else {
            self.clip.active = slot;
            self.reset_history();
        }
        true
    }

    pub fn rename(&mut self, kind: usize, name: &str) {
        let name: String = name.trim().chars().take(24).collect();
        if kind == KIND_ARP {
            let a = self.arp.active;
            self.arp.slots[a].name = name;
            self.arp.modified = true;
        } else {
            self.active_clip_mut().name = name;
            self.clip.modified = true;
        }
    }

    pub fn copy(&mut self, kind: usize) {
        if kind == KIND_ARP {
            self.arp_board = Some(self.arp.slots[self.arp.active].clone());
        } else {
            self.clip_board = Some(self.active_clip().clone());
        }
    }

    pub fn paste(&mut self, kind: usize) -> bool {
        if kind == KIND_ARP {
            let Some(s) = self.arp_board.clone() else { return false };
            let a = self.arp.active;
            self.arp.slots[a] = s;
            self.arp.modified = true;
        } else {
            let Some(s) = self.clip_board.clone() else { return false };
            *self.active_clip_mut() = s;
            self.clip.modified = true;
            self.reset_history();
        }
        true
    }

    pub fn has_clipboard(&self, kind: usize) -> bool {
        if kind == KIND_ARP {
            self.arp_board.is_some()
        } else {
            self.clip_board.is_some()
        }
    }

    pub fn erase(&mut self, kind: usize) {
        if kind == KIND_ARP {
            let a = self.arp.active;
            self.arp.slots[a] = ArpSlot::default();
            self.arp.modified = true;
        } else {
            *self.active_clip_mut() = ClipSlot::default();
            self.clip.modified = true;
            self.reset_history();
        }
    }

    /// A setting edited on the engine goes to the active slot, or to every slot under EDIT ALL.
    /// Returns false for ids no slot holds.
    pub fn edit(&mut self, id: u32, v: f32) -> bool {
        if let Some(k) = ARP_IDS.iter().position(|&x| x == id) {
            let all = self.arp.edit_all;
            for (i, s) in self.arp.slots.iter_mut().enumerate() {
                if all || i == self.arp.active {
                    s.vals[k] = v;
                }
            }
            self.arp.modified = true;
            return true;
        }
        let oct = (v.max(0.0).round() as u8).min(crate::seq_rack::TRIG_OCT_MAX);
        match id {
            CLIP_TRIGGER_PARAM => self.clip_trigger = (v.max(0.0).round() as u8).min(1),
            CLIP_TRIG_OCT_PARAM => self.clip_trig_oct = oct,
            ARP_TRIG_OCT_PARAM => self.arp_trig_oct = oct,
            _ => {}
        }
        if matches!(id, CLIP_TRIGGER_PARAM | CLIP_TRIG_OCT_PARAM | ARP_TRIG_OCT_PARAM) {
            return true;
        }
        if let Some(k) = CLIP_SET_IDS.iter().position(|&x| x == id) {
            let all = self.clip.edit_all;
            for (i, s) in self.clip.slots.iter_mut().enumerate() {
                if all || i == self.clip.active {
                    s.set[k] = v;
                }
            }
            self.clip.modified = true;
            return true;
        }
        false
    }

    /// Parameter values that load the active slot into the engine.
    pub fn slot_pairs(&self, kind: usize) -> Vec<(u32, f32)> {
        if kind == KIND_ARP {
            let s = &self.arp.slots[self.arp.active];
            let mut v = vec![
                (ARP_SLOT_PARAM, self.arp.active as f32),
                (ARP_TRIG_OCT_PARAM, self.arp_trig_oct as f32),
            ];
            v.extend(ARP_IDS.iter().copied().zip(s.vals));
            v
        } else {
            let s = self.active_clip();
            // the slot first: the engine moves the playing slot aside before the new values arrive
            let mut v = vec![
                (CLIP_SLOT_PARAM, self.clip.active as f32),
                (CLIP_TRIGGER_PARAM, self.clip_trigger as f32),
                (CLIP_TRIG_OCT_PARAM, self.clip_trig_oct as f32),
            ];
            v.extend(CLIP_SET_IDS.iter().copied().zip(s.set));
            v.extend(s.packed().iter().enumerate().map(|(k, &x)| (clip_note_param(k), x)));
            v.extend(
                s.lane_packed()
                    .iter()
                    .enumerate()
                    .map(|(k, &x)| (CLIP_LANE_BASE + k as u32, x)),
            );
            v
        }
    }

    /// Values of slot `slot` of `kind` for the engine's rack (`BassSynthEngine::clip_rack_write` /
    /// `arp_rack_write`).
    pub fn rack_values(&self, kind: usize, slot: usize) -> Vec<f32> {
        let slot = slot.min(SLOTS - 1);
        if kind == KIND_ARP {
            self.arp.slots[slot].vals.to_vec()
        } else {
            self.clip.slots[slot].rack_values()
        }
    }

    /// Every parameter `pull` reads; the clip notes come last.
    pub fn pull_ids() -> impl Iterator<Item = u32> {
        [
            ARP_SLOT_PARAM,
            CLIP_SLOT_PARAM,
            CLIP_TRIGGER_PARAM,
            CLIP_TRIG_OCT_PARAM,
            ARP_TRIG_OCT_PARAM,
        ]
        .into_iter()
        .chain(ARP_IDS)
        .chain(CLIP_SET_IDS)
        .chain((0..LANE_POINTS as u32).map(|k| CLIP_LANE_BASE + k))
        .chain((0..CLIP_NOTES).map(clip_note_param))
    }

    /// Takes over slot values the engine changed by other routes (undo, presets, automation);
    /// `get` reads a parameter.
    pub fn pull(&mut self, get: impl Fn(u32) -> f32) -> bool {
        let mut changed = false;
        self.arp.active = (get(ARP_SLOT_PARAM).round().max(0.0) as usize).min(SLOTS - 1);
        let a = self.arp.active;
        for (k, &id) in ARP_IDS.iter().enumerate() {
            let v = get(id);
            if (self.arp.slots[a].vals[k] - v).abs() > 1e-6 {
                self.arp.slots[a].vals[k] = v;
                self.arp.modified = true;
                changed = true;
            }
        }
        let slot = (get(CLIP_SLOT_PARAM).round().max(0.0) as usize).min(SLOTS - 1);
        if slot != self.clip.active {
            self.clip.active = slot;
            self.reset_history();
            changed = true;
        }
        let trigger = (get(CLIP_TRIGGER_PARAM).round().max(0.0) as u8).min(1);
        let oct = |id: u32| (get(id).round().max(0.0) as u8).min(crate::seq_rack::TRIG_OCT_MAX);
        let (clip_oct, arp_oct) = (oct(CLIP_TRIG_OCT_PARAM), oct(ARP_TRIG_OCT_PARAM));
        if (trigger, clip_oct, arp_oct) != (self.clip_trigger, self.clip_trig_oct, self.arp_trig_oct) {
            (self.clip_trigger, self.clip_trig_oct, self.arp_trig_oct) = (trigger, clip_oct, arp_oct);
            changed = true;
        }
        let live: Vec<SlotNote> = (0..CLIP_NOTES)
            .map(|k| ClipNote::unpack(get(clip_note_param(k))))
            .filter(|n| n.len > 0)
            .map(|n| SlotNote::new(n.start as i32, n.len as i32, n.pitch as i32, n.vel as i32, false))
            .collect();
        let live = sorted(&live);
        let c = self.clip.active;
        let mine: Vec<SlotNote> = self.clip.slots[c].notes.iter().filter(|n| !n.m).copied().collect();
        if live != mine {
            if self.take.on {
                // a take in progress: the notes are an edit not yet kept, the muted ones stay
                let muted = self.clip.slots[c].notes.iter().filter(|n| n.m).copied();
                let all: Vec<SlotNote> = live.into_iter().chain(muted).collect();
                self.clip.slots[c].notes = sorted(&all);
            } else {
                self.clip.slots[c].notes = live;
                self.reset_history();
            }
            self.clip.modified = true;
            changed = true;
        }
        let lanes: Vec<LanePoint> = (0..LANE_POINTS as u32)
            .map(|k| LanePoint::unpack(get(CLIP_LANE_BASE + k)))
            .collect();
        let lanes = sorted_lanes(&lanes);
        if lanes != self.clip.slots[c].lanes {
            self.clip.slots[c].lanes = lanes;
            self.clip.modified = true;
            changed = true;
        }
        for (k, &id) in CLIP_SET_IDS.iter().enumerate() {
            let v = get(id);
            if self.clip.slots[c].set[k] != v {
                self.clip.slots[c].set[k] = v;
                self.clip.modified = true;
                changed = true;
            }
        }
        changed
    }

    // ---- clip note editing ----

    pub fn reset_history(&mut self) {
        self.take = Take {
            phase: self.take.phase,
            ..Take::default()
        };
        self.hist = NoteHistory {
            base: self.active_clip().notes.clone(),
            ..NoteHistory::default()
        };
    }

    /// Notes while an edit is in progress (no undo step yet).
    pub fn live_notes(&mut self, notes: &[SlotNote]) {
        self.active_clip_mut().set_notes(notes);
        self.clip.modified = true;
    }

    /// Ends an edit: one undo step when the notes differ from the last committed state.
    pub fn commit(&mut self) -> bool {
        let now = self.active_clip().notes.clone();
        if now == self.hist.base {
            return false;
        }
        let before = core::mem::replace(&mut self.hist.base, now);
        self.hist.undo.push(before);
        if self.hist.undo.len() > HISTORY_MAX {
            self.hist.undo.remove(0);
        }
        self.hist.redo.clear();
        true
    }

    /// Drops uncommitted changes.
    pub fn revert(&mut self) {
        let base = self.hist.base.clone();
        self.active_clip_mut().notes = base;
    }

    pub fn step_history(&mut self, redo: bool) -> bool {
        let (from, to) = if redo {
            (&mut self.hist.redo, &mut self.hist.undo)
        } else {
            (&mut self.hist.undo, &mut self.hist.redo)
        };
        let Some(prev) = from.pop() else { return false };
        to.push(core::mem::replace(&mut self.hist.base, prev));
        self.revert();
        self.clip.modified = true;
        true
    }

    /// Imported notes replace the active clip with a new length; one undo step.
    pub fn import(&mut self, name: &str, notes: &[SlotNote], len16: u16) {
        let c = self.active_clip_mut();
        c.name = name.trim().chars().take(24).collect();
        c.genre.clear();
        c.set[CLIP_LENGTH_AT] = len16.clamp(1, CLIP_MAX_SIXTEENTHS) as f32;
        c.set_notes(notes);
        self.clip.modified = true;
        self.commit();
    }

    /// Automation step `step` of lane `lane` in the active arp slot (every slot under EDIT ALL) set to
    /// `value`, or cleared. False for a lane or step out of range.
    pub fn set_arp_lane_step(&mut self, lane: usize, step: usize, value: Option<u8>) -> bool {
        use crate::arp::{PatLaneStep, ARP_LANES, LANE_STEP_MAX, PAT_STEPS};
        if lane >= ARP_LANES || step >= PAT_STEPS {
            return false;
        }
        let id = 5300 + step as u32;
        let Some(at) = ARP_IDS.iter().position(|&x| x == id) else {
            return false;
        };
        let mut s = PatLaneStep::unpack(self.arp.slots[self.arp.active].vals[at]);
        s.v[lane] = value.map(|v| v.min(LANE_STEP_MAX));
        self.edit(id, s.pack())
    }

    // ---- macro lanes of the active clip ----

    /// Replaces macro lane `lane` of the active clip with (tick, value) points; false when they do not fit.
    pub fn set_lane(&mut self, lane: u8, pts: &[(i32, i32)]) -> bool {
        let ok = self.active_clip_mut().set_lane(lane, pts);
        self.clip.modified |= ok;
        ok
    }

    /// Wrap Clip to Begin Here on the active clip (`ClipSlot::wrap`).
    pub fn wrap_clip(&mut self, start16: i32, off16: i32, end16: i32) -> bool {
        let ok = self.active_clip_mut().wrap(start16, off16, end16);
        self.clip.modified |= ok;
        ok
    }

    /// A macro move recorded at `tick`: the lane's point on that tick is replaced, or one is added.
    pub fn record_lane(&mut self, lane: u8, tick: i32, value: i32) -> bool {
        let at = tick.clamp(0, 255);
        let mut pts: Vec<(i32, i32)> = self
            .active_clip()
            .lane_points(lane)
            .iter()
            .filter(|p| p.tick as i32 != at)
            .map(|p| (p.tick as i32, p.value as i32))
            .collect();
        pts.insert(0, (at, value));
        self.set_lane(lane, &pts)
    }

    // ---- single user clips ----

    pub fn save_user_clip(&mut self, name: &str) -> bool {
        let name: String = name.trim().chars().take(24).collect();
        if name.is_empty() {
            return false;
        }
        self.active_clip_mut().name = name.clone();
        let c = self.active_clip().clone();
        match self.user_clips.iter_mut().find(|u| u.name == name) {
            Some(u) => *u = c,
            None => {
                self.user_clips.push(c);
                self.user_clips.sort_by(|a, b| a.name.cmp(&b.name));
            }
        }
        true
    }

    pub fn delete_user_clip(&mut self) -> bool {
        let name = self.active_clip().name.clone();
        let Some(i) = self.user_clips.iter().position(|u| u.name == name) else {
            return false;
        };
        self.user_clips.remove(i);
        true
    }

    /// Loads a library clip into the active slot: factory clip `i`, or user clip `i - CLIP_COUNT`.
    pub fn load_library_clip(&mut self, i: usize) -> bool {
        let c = if i < factory_clips::CLIP_COUNT {
            match factory_clips::factory_clip(i) {
                Some(c) if c.len16 as u16 <= CLIP_MAX_SIXTEENTHS => clip_slot_of(&c),
                _ => return false,
            }
        } else {
            match self.user_clips.get(i - factory_clips::CLIP_COUNT) {
                Some(c) => c.clone(),
                None => return false,
            }
        };
        *self.active_clip_mut() = c;
        self.clip.modified = true;
        self.reset_history();
        true
    }

    // ---- storage ----

    pub fn to_blob(&self) -> Vec<u8> {
        let mut w = Vec::with_capacity(8192);
        w.extend_from_slice(BLOB_MAGIC);
        put_bank(&mut w, &self.arp, put_arp);
        put_bank(&mut w, &self.clip, put_clip);
        put_list(&mut w, &self.user_arp, put_arp);
        put_list(&mut w, &self.user_clip, put_clip);
        put_u16(&mut w, self.user_clips.len() as u16);
        for c in &self.user_clips {
            put_clip(&mut w, c);
        }
        w.extend_from_slice(&[self.clip_key, self.clip_scale, self.preview as u8]);
        w.extend_from_slice(&[self.clip_trigger, self.clip_trig_oct, self.arp_trig_oct]);
        w.extend_from_slice(&self.rec.to_bytes());
        w
    }

    pub fn from_blob(b: &[u8]) -> Option<Self> {
        let ver = match b.get(..4)? {
            m if m == BLOB_MAGIC => 4,
            m if m == BLOB_MAGIC_V3 => 3,
            m if m == BLOB_MAGIC_V2 => 2,
            m if m == BLOB_MAGIC_V1 => 1,
            _ => return None,
        };
        let mut r = Rd { b, i: 4, ver };
        let arp = get_bank(&mut r, get_arp)?;
        let clip = get_bank(&mut r, get_clip)?;
        let user_arp = get_list(&mut r, get_arp)?;
        let user_clip = get_list(&mut r, get_clip)?;
        let n = r.u16()? as usize;
        let mut user_clips = Vec::with_capacity(n.min(1024));
        for _ in 0..n {
            user_clips.push(get_clip(&mut r)?);
        }
        let (clip_key, clip_scale, preview) =
            (r.u8()? % 12, r.u8()?.min(SCALE_NAMES.len() as u8 - 1), r.u8()? as usize);
        let (clip_trigger, clip_trig_oct, arp_trig_oct) = if ver >= 3 {
            let max = crate::seq_rack::TRIG_OCT_MAX;
            (r.u8()?.min(1), r.u8()?.min(max), r.u8()?.min(max))
        } else {
            let d = crate::seq_rack::TRIG_OCT_DEFAULT;
            (0, d, d)
        };
        let rec = if ver >= 4 {
            RecSettings::from_bytes([r.u8()?, r.u8()?, r.u8()?])
        } else {
            RecSettings::default()
        };
        let mut s = Self {
            arp,
            clip,
            user_arp,
            user_clip,
            user_clips,
            clip_key,
            clip_scale,
            preview: preview.min(SLOTS - 1),
            clip_trigger,
            clip_trig_oct,
            arp_trig_oct,
            rec,
            ..Self::default()
        };
        s.reset_history();
        Some(s)
    }
}

// ---- blob encoding: little-endian, strings and lists with a length prefix ----

fn put_u16(w: &mut Vec<u8>, v: u16) {
    w.extend_from_slice(&v.to_le_bytes());
}
fn put_str(w: &mut Vec<u8>, s: &str) {
    let b = &s.as_bytes()[..s.len().min(255)];
    w.push(b.len() as u8);
    w.extend_from_slice(b);
}
fn put_f32s(w: &mut Vec<u8>, v: &[f32]) {
    for x in v {
        w.extend_from_slice(&x.to_le_bytes());
    }
}
fn put_arp(w: &mut Vec<u8>, s: &ArpSlot) {
    put_str(w, &s.name);
    put_f32s(w, &s.vals);
}
fn put_clip(w: &mut Vec<u8>, s: &ClipSlot) {
    put_str(w, &s.name);
    put_str(w, &s.genre);
    put_u16(w, s.bpm);
    put_f32s(w, &s.set);
    put_u16(w, s.notes.len() as u16);
    for n in &s.notes {
        w.extend_from_slice(&n.s.to_le_bytes());
        w.extend_from_slice(&[n.l, n.p, n.v | (n.m as u8) << 7]);
    }
    w.push(s.lanes.len() as u8);
    for p in &s.lanes {
        w.extend_from_slice(&[p.tick, p.lane, p.value]);
    }
}
fn put_bank<T>(w: &mut Vec<u8>, b: &Bank<T>, f: fn(&mut Vec<u8>, &T)) {
    put_str(w, &b.name);
    w.extend_from_slice(&[b.modified as u8, b.active as u8, b.edit_all as u8]);
    for s in &b.slots {
        f(w, s);
    }
}
fn put_list<T>(w: &mut Vec<u8>, l: &[(String, Vec<T>)], f: fn(&mut Vec<u8>, &T)) {
    put_u16(w, l.len() as u16);
    for (name, slots) in l {
        put_str(w, name);
        for s in slots {
            f(w, s);
        }
    }
}

struct Rd<'a> {
    b: &'a [u8],
    i: usize,
    /// Layout version: values an older layout did not store take their defaults.
    ver: u8,
}

impl Rd<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        let s = self.b.get(self.i..self.i + n)?;
        self.i += n;
        Some(s)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|s| s[0])
    }
    fn u16(&mut self) -> Option<u16> {
        self.take(2).map(|s| u16::from_le_bytes([s[0], s[1]]))
    }
    fn str(&mut self) -> Option<String> {
        let n = self.u8()? as usize;
        Some(String::from_utf8_lossy(self.take(n)?).into_owned())
    }
    fn f32s<const N: usize>(&mut self) -> Option<[f32; N]> {
        let mut out = [0.0; N];
        for o in &mut out {
            let s = self.take(4)?;
            let v = f32::from_le_bytes([s[0], s[1], s[2], s[3]]);
            *o = if v.is_finite() { v } else { 0.0 };
        }
        Some(out)
    }
}

fn get_arp(r: &mut Rd) -> Option<ArpSlot> {
    let name = r.str()?;
    let vals = match r.ver {
        1 => {
            let old: [f32; ARP_V1_N] = r.f32s()?;
            let mut vals = ArpSlot::default().vals;
            vals[..ARP_V1_N].copy_from_slice(&old);
            vals
        }
        2 => {
            let old: [f32; ARP_V2_N] = r.f32s()?;
            let mut vals = ArpSlot::default().vals;
            vals[..ARP_V2_N].copy_from_slice(&old);
            vals
        }
        _ => r.f32s()?,
    };
    Some(ArpSlot { name, vals })
}
fn get_clip(r: &mut Rd) -> Option<ClipSlot> {
    let (name, genre, bpm) = (r.str()?, r.str()?, r.u16()?);
    let set = if r.ver == 1 {
        let old: [f32; CLIP_SET_V1_N] = r.f32s()?;
        let mut set = CLIP_SET_DEFAULTS;
        set[..CLIP_SET_V1_N].copy_from_slice(&old);
        set
    } else {
        r.f32s()?
    };
    let wide = r.ver >= 4;
    let n = if wide { r.u16()? as usize } else { r.u8()? as usize };
    let mut notes = Vec::with_capacity(n.min(CLIP_NOTES));
    for _ in 0..n {
        let s = if wide { r.u16()? as i32 } else { r.u8()? as i32 };
        let q = r.take(3)?;
        notes.push(SlotNote::new(
            s,
            q[0] as i32,
            q[1] as i32,
            (q[2] & 15) as i32,
            q[2] & 128 != 0,
        ));
    }
    let mut lanes = Vec::new();
    if r.ver >= 3 {
        let n = r.u8()? as usize;
        for _ in 0..n {
            let q = r.take(3)?;
            lanes.push(LanePoint::new(q[0] as i32, q[1] as i32, q[2] as i32));
        }
    }
    Some(ClipSlot {
        name,
        genre,
        bpm,
        set,
        notes: sorted(&notes),
        lanes: sorted_lanes(&lanes),
    })
}
fn get_bank<T: Clone + Default>(r: &mut Rd, f: fn(&mut Rd) -> Option<T>) -> Option<Bank<T>> {
    let name = r.str()?;
    let (modified, active, edit_all) = (r.u8()? != 0, (r.u8()? as usize).min(SLOTS - 1), r.u8()? != 0);
    let mut slots = Vec::with_capacity(SLOTS);
    for _ in 0..SLOTS {
        slots.push(f(r)?);
    }
    Some(Bank {
        name,
        modified,
        active,
        edit_all,
        slots,
    })
}
fn get_list<T>(r: &mut Rd, f: fn(&mut Rd) -> Option<T>) -> Option<Vec<(String, Vec<T>)>> {
    let n = r.u16()? as usize;
    let mut out = Vec::with_capacity(n.min(256));
    for _ in 0..n {
        let name = r.str()?;
        let mut slots = Vec::with_capacity(SLOTS);
        for _ in 0..SLOTS {
            slots.push(f(r)?);
        }
        out.push((name, slots));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BassSynthEngine;

    fn note(s: i32, p: i32) -> SlotNote {
        SlotNote::new(s, 2, p, 12, false)
    }

    #[test]
    fn factory_banks_have_twelve_named_slots() {
        for k in [KIND_ARP, KIND_CLIP] {
            for i in 0..factory_bank_names(k).len() {
                let mut b = SeqBanks::default();
                assert!(b.load_factory(k, i));
                let n = if k == KIND_ARP {
                    b.arp.slots.len()
                } else {
                    b.clip.slots.len()
                };
                assert_eq!(n, SLOTS);
            }
        }
        let b = SeqBanks::default();
        assert!(b.arp.slots.iter().all(|s| !s.name.is_empty()));
        assert!(b
            .clip
            .slots
            .iter()
            .all(|s| !s.notes.is_empty() && s.notes.len() <= CLIP_NOTES));
        assert_eq!(ArpSlot::default().vals[0], 1.0);
    }

    #[test]
    fn slot_pairs_load_the_engine_and_pull_reads_it_back() {
        let mut b = SeqBanks::default();
        b.select(KIND_ARP, 3);
        let mut e = BassSynthEngine::new(48_000.0);
        for (id, v) in b.slot_pairs(KIND_ARP).into_iter().chain(b.slot_pairs(KIND_CLIP)) {
            e.set_param(id, v);
        }
        let before = (b.arp.slots[3].clone(), b.active_clip().clone());
        assert!(!b.pull(|id| e.get_param(id)));
        assert_eq!((b.arp.slots[3].clone(), b.active_clip().clone()), before);
        e.set_param(1906, 7.0);
        e.set_param(CLIP_NOTE_BASE, ClipNote::new(0, 4, 50, 1.0).pack());
        assert!(b.pull(|id| e.get_param(id)));
        assert_eq!(
            b.arp.slots[3].vals[ARP_IDS.iter().position(|&i| i == 1906).unwrap()],
            7.0
        );
        assert!(b.active_clip().notes.iter().any(|n| n.p == 50 && n.l == 4));
    }

    #[test]
    fn clip_pairs_lead_with_the_slot_and_pull_follows_the_engine_slot() {
        let mut b = SeqBanks::default();
        b.select(KIND_CLIP, 4);
        b.clip_trigger = 1;
        let pairs = b.slot_pairs(KIND_CLIP);
        assert_eq!(pairs[0], (CLIP_SLOT_PARAM, 4.0));
        assert_eq!(b.slot_pairs(KIND_ARP)[0].0, ARP_SLOT_PARAM);
        let mut e = BassSynthEngine::new(48_000.0);
        for (id, v) in pairs.iter().copied().chain(b.slot_pairs(KIND_ARP)) {
            e.set_param(id, v);
        }
        assert!(!b.pull(|id| e.get_param(id)));
        e.set_param(CLIP_SLOT_PARAM, 2.0);
        e.set_param(CLIP_TRIGGER_PARAM, 0.0);
        assert!(b.pull(|id| e.get_param(id)));
        assert_eq!((b.clip.active, b.clip_trigger), (2, 0));
        assert_eq!(b.rack_values(KIND_CLIP, 2).len(), CLIP_RACK_N);
        assert_eq!(b.rack_values(KIND_ARP, 2).len(), ARP_N);
    }

    #[test]
    fn arp_lane_steps_edit_one_lane_of_the_step() {
        let mut b = SeqBanks::default();
        b.select(KIND_ARP, 1);
        assert!(b.set_arp_lane_step(0, 5, Some(40)));
        assert!(b.set_arp_lane_step(2, 5, Some(112)));
        assert!(b.set_arp_lane_step(0, 5, None));
        assert!(!b.set_arp_lane_step(3, 5, Some(1)));
        assert!(!b.set_arp_lane_step(0, 64, Some(1)));
        let at = ARP_IDS.iter().position(|&x| x == 5305).unwrap();
        let s = crate::arp::PatLaneStep::unpack(b.arp.slots[1].vals[at]);
        assert_eq!(s.v, [None, None, Some(112)]);
        assert_eq!(b.arp.slots[0].vals[at], 0.0);
        assert!(b.arp.modified);
    }

    #[test]
    fn edit_all_writes_every_slot() {
        let mut b = SeqBanks::default();
        assert!(b.edit(1932, 5.0));
        assert_eq!(b.clip.slots.iter().filter(|s| s.set[6] == 5.0).count(), 1);
        b.clip.edit_all = true;
        b.edit(1932, -3.0);
        assert!(b.clip.slots.iter().all(|s| s.set[6] == -3.0));
        assert!(!b.edit(1, 120.0));
    }

    #[test]
    fn lanes_fit_sixty_four_points_and_pack_by_lane_then_tick() {
        let mut c = ClipSlot::default();
        assert!(c.set_lane(3, &[(16, 127), (0, 0), (16, 5)]));
        assert!(c.set_lane(1, &[(4, 64)]));
        let order: Vec<(u8, u8, u8)> = c.lanes.iter().map(|p| (p.lane, p.tick, p.value)).collect();
        assert_eq!(order, [(1, 4, 64), (3, 0, 0), (3, 16, 127)]);
        let packed = c.lane_packed();
        assert_eq!(LanePoint::unpack(packed[1]), LanePoint::new(0, 3, 0));
        assert_eq!(packed[3], 0.0);
        let many: Vec<(i32, i32)> = (0..62).map(|t| (t, t)).collect();
        assert!(!c.set_lane(5, &many), "65 points do not fit");
        assert_eq!(c.lanes.len(), 3, "a refused lane changes nothing");
        assert!(c.set_lane(5, &many[..61]));
        assert_eq!(c.lanes.len(), LANE_POINTS);
        assert!(c.set_lane(3, &[]));
        assert!(c.lane_points(3).is_empty());
        assert_eq!(c.rack_values().len(), CLIP_RACK_N);
    }

    #[test]
    fn muted_notes_stay_in_the_slot_but_not_in_the_engine() {
        let mut c = ClipSlot::default();
        c.set_notes(&[note(4, 40), SlotNote { m: true, ..note(0, 30) }, note(8, 41)]);
        let p = c.packed();
        assert_eq!(ClipNote::unpack(p[0]).pitch, 40);
        assert_eq!(ClipNote::unpack(p[1]).pitch, 41);
        assert_eq!(p[2], 0.0);
        assert_eq!(c.notes.len(), 3);
    }

    #[test]
    fn an_older_bank_with_loop_fields_loads_them_unchanged() {
        // the clip player plays these as it always did (clip::tests::offset_starts_late_and_loop_markers_bound_the_repeat);
        // the ruler shows the loop start as the start flag and the loop end as a mark of its own until it is cleared
        let mut b = SeqBanks::default();
        let c = b.active_clip_mut();
        c.set[CLIP_LENGTH_AT] = 16.0;
        c.set[CLIP_LOOP_START_AT] = 1.0;
        c.set[1] = 3.0;
        c.set[CLIP_OFFSET_AT] = 2.0;
        let back = SeqBanks::from_blob(&b.to_blob()).expect("blob");
        let pairs = back.slot_pairs(KIND_CLIP);
        let of = |id: u32| pairs.iter().find(|p| p.0 == id).map(|p| p.1);
        assert_eq!(
            (of(1925), of(1926), of(1927), of(1930)),
            (Some(1.0), Some(3.0), Some(2.0), Some(16.0))
        );
    }

    #[test]
    fn wrap_moves_notes_and_lanes_to_begin_at_the_offset() {
        let mut c = ClipSlot::default();
        // start 1/16 (tick 2), offset 3/16 (tick 6), end 6/16 (tick 12); a note at tick 0 lies before the start
        c.set_notes(&[
            SlotNote::new(0, 1, 30, 8, false),
            SlotNote::new(2, 2, 40, 8, false),
            SlotNote::new(6, 2, 41, 8, true),
            SlotNote::new(10, 4, 42, 8, false),
        ]);
        assert!(c.set_lane(1, &[(4, 10), (6, 60), (11, 90)]));
        assert!(c.wrap(1, 3, 6));
        let at: Vec<(u16, u8, bool)> = c.notes.iter().map(|n| (n.s, n.p, n.m)).collect();
        assert_eq!(at, [(0, 30, false), (2, 41, true), (6, 42, false), (8, 40, false)]);
        let pts: Vec<(u8, u8)> = c.lane_points(1).iter().map(|p| (p.tick, p.value)).collect();
        assert_eq!(pts, [(2, 60), (7, 90), (10, 10)]);
        assert_eq!(
            (c.set[CLIP_LOOP_START_AT], c.set[CLIP_OFFSET_AT], c.length16()),
            (1.0, 1.0, 6)
        );
        assert!(!c.wrap(1, 1, 6), "the offset already is the start");
        let mut b = SeqBanks::default();
        assert!(!b.wrap_clip(0, 0, 16));
        b.active_clip_mut().set_notes(&[SlotNote::new(0, 1, 30, 8, false)]);
        assert!(b.wrap_clip(0, 4, 16));
        assert_eq!(b.active_clip().notes[0].s, 24);
    }

    #[test]
    fn wrap_refuses_to_move_a_lane_point_past_a_byte_tick() {
        let mut c = ClipSlot::default();
        assert!(c.set_lane(0, &[(0, 64)]));
        assert!(!c.wrap(0, 1, 256), "a 16-bar clip would wrap the point to tick 254");
        assert_eq!(c.lane_points(0)[0].tick, 0, "a refused wrap changes nothing");
        assert_eq!(c.set[CLIP_LENGTH_AT], 0.0);
    }

    #[test]
    fn note_history_undoes_and_redoes_committed_edits() {
        let mut b = SeqBanks::default();
        b.init_bank(KIND_CLIP);
        b.live_notes(&[note(0, 40)]);
        b.live_notes(&[note(2, 40)]);
        assert!(b.commit());
        assert!(!b.commit());
        b.live_notes(&[note(2, 40), note(6, 43)]);
        b.commit();
        b.live_notes(&[]);
        b.revert();
        assert_eq!(b.active_clip().notes.len(), 2);
        assert!(b.step_history(false));
        assert_eq!(b.active_clip().notes, vec![note(2, 40)]);
        assert!(b.step_history(false));
        assert!(b.active_clip().notes.is_empty());
        assert!(!b.step_history(false));
        assert!(b.step_history(true));
        assert_eq!(b.hist.depth(), (1, 1));
        b.select(KIND_CLIP, 1);
        assert_eq!(b.hist.depth(), (0, 0));
    }

    #[test]
    fn copy_paste_erase_rename_and_user_banks() {
        let mut b = SeqBanks::default();
        b.copy(KIND_CLIP);
        b.select(KIND_CLIP, 5);
        b.erase(KIND_CLIP);
        assert!(b.active_clip().notes.is_empty());
        assert!(b.paste(KIND_CLIP));
        assert_eq!(b.active_clip().notes, b.clip.slots[0].notes);
        b.rename(KIND_CLIP, "  Night Bass  ");
        assert_eq!(b.active_clip().name, "Night Bass");
        assert!(b.save_user(KIND_CLIP, "Mine"));
        b.load_factory(KIND_CLIP, 1);
        assert!(b.load_user(KIND_CLIP, 0));
        assert_eq!(b.clip.name, "Mine");
        assert_eq!(b.clip.slots[5].name, "Night Bass");
        assert!(b.delete_user(KIND_CLIP));
        assert!(b.user_clip.is_empty() && b.clip.modified);
    }

    #[test]
    fn blob_round_trip_keeps_everything() {
        let mut b = SeqBanks::default();
        b.select(KIND_ARP, 2);
        b.edit(1906, -5.0);
        b.rename(KIND_ARP, "Ünïcode");
        b.live_notes(&[SlotNote { m: true, ..note(0, 30) }, note(3, 31)]);
        b.save_user(KIND_ARP, "A");
        b.save_user_clip("Solo");
        b.clip_key = 4;
        b.clip_scale = 7;
        b.clip_trigger = 1;
        assert!(b.record_lane(2, 8, 100));
        assert!(b.record_lane(2, 24, 10));
        assert!(b.record_lane(2, 8, 90), "a second move on a tick replaces the first");
        b.clip_trig_oct = 0;
        b.arp_trig_oct = 5;
        assert_eq!(b.active_clip().lane_points(2).len(), 2);
        let blob = b.to_blob();
        assert_eq!(&blob[..4], b"SQB4");
        let c = SeqBanks::from_blob(&blob).unwrap();
        assert_eq!((c.clip_trigger, c.clip_trig_oct, c.arp_trig_oct), (1, 0, 5));
        assert_eq!(c.arp, b.arp);
        assert_eq!(c.clip, b.clip);
        assert_eq!(c.user_arp, b.user_arp);
        assert_eq!(c.user_clips, b.user_clips);
        assert_eq!((c.clip_key, c.clip_scale), (4, 7));
        assert!(SeqBanks::from_blob(&blob[..blob.len() - 2]).is_none());
        assert!(SeqBanks::from_blob(b"nope").is_none());
    }

    /// The first blob layout, written the way it was before arp slots held the pattern and clip slots the
    /// offset quantise.
    fn v1_blob(b: &SeqBanks) -> Vec<u8> {
        fn arp(w: &mut Vec<u8>, s: &ArpSlot) {
            put_str(w, &s.name);
            put_f32s(w, &s.vals[..ARP_V1_N]);
        }
        fn clip(w: &mut Vec<u8>, s: &ClipSlot) {
            put_str(w, &s.name);
            put_str(w, &s.genre);
            put_u16(w, s.bpm);
            put_f32s(w, &s.set[..CLIP_SET_V1_N]);
            w.push(s.notes.len() as u8);
            for n in &s.notes {
                w.extend_from_slice(&[n.s as u8, n.l, n.p, n.v | (n.m as u8) << 7]);
            }
        }
        let mut w = b"SQB1".to_vec();
        put_bank(&mut w, &b.arp, arp);
        put_bank(&mut w, &b.clip, clip);
        put_list(&mut w, &b.user_arp, arp);
        put_list(&mut w, &b.user_clip, clip);
        put_u16(&mut w, b.user_clips.len() as u16);
        for c in &b.user_clips {
            clip(&mut w, c);
        }
        w.extend_from_slice(&[b.clip_key, b.clip_scale, b.preview as u8]);
        w
    }

    /// The second layout, written the way it was before arp slots held the automation lanes, clip slots the
    /// macro lanes, and the clip TRIGGER MODE was stored.
    fn v2_blob(b: &SeqBanks) -> Vec<u8> {
        fn arp(w: &mut Vec<u8>, s: &ArpSlot) {
            put_str(w, &s.name);
            put_f32s(w, &s.vals[..ARP_V2_N]);
        }
        fn clip(w: &mut Vec<u8>, s: &ClipSlot) {
            put_str(w, &s.name);
            put_str(w, &s.genre);
            put_u16(w, s.bpm);
            put_f32s(w, &s.set);
            w.push(s.notes.len() as u8);
            for n in &s.notes {
                w.extend_from_slice(&[n.s as u8, n.l, n.p, n.v | (n.m as u8) << 7]);
            }
        }
        let mut w = b"SQB2".to_vec();
        put_bank(&mut w, &b.arp, arp);
        put_bank(&mut w, &b.clip, clip);
        put_list(&mut w, &b.user_arp, arp);
        put_list(&mut w, &b.user_clip, clip);
        put_u16(&mut w, b.user_clips.len() as u16);
        for c in &b.user_clips {
            clip(&mut w, c);
        }
        w.extend_from_slice(&[b.clip_key, b.clip_scale, b.preview as u8]);
        w
    }

    /// The third layout, written the way it was before clips held 16 bars and 1024 notes and the record
    /// settings were stored.
    fn v3_blob(b: &SeqBanks) -> Vec<u8> {
        fn clip(w: &mut Vec<u8>, s: &ClipSlot) {
            put_str(w, &s.name);
            put_str(w, &s.genre);
            put_u16(w, s.bpm);
            put_f32s(w, &s.set);
            w.push(s.notes.len() as u8);
            for n in &s.notes {
                w.extend_from_slice(&[n.s as u8, n.l, n.p, n.v | (n.m as u8) << 7]);
            }
            w.push(s.lanes.len() as u8);
            for p in &s.lanes {
                w.extend_from_slice(&[p.tick, p.lane, p.value]);
            }
        }
        let mut w = b"SQB3".to_vec();
        put_bank(&mut w, &b.arp, put_arp);
        put_bank(&mut w, &b.clip, clip);
        put_list(&mut w, &b.user_arp, put_arp);
        put_list(&mut w, &b.user_clip, clip);
        put_u16(&mut w, b.user_clips.len() as u16);
        for c in &b.user_clips {
            clip(&mut w, c);
        }
        w.extend_from_slice(&[b.clip_key, b.clip_scale, b.preview as u8]);
        w.extend_from_slice(&[b.clip_trigger, b.clip_trig_oct, b.arp_trig_oct]);
        w
    }

    #[test]
    fn third_layout_blobs_load_identically_with_the_record_settings_at_their_defaults() {
        let mut b = SeqBanks::default();
        b.select(KIND_ARP, 5);
        b.edit(1906, 4.0);
        b.save_user(KIND_ARP, "Arps");
        b.select(KIND_CLIP, 7);
        b.edit(1932, 2.0);
        b.live_notes(&[SlotNote { m: true, ..note(4, 40) }, note(0, 30), note(126, 34)]);
        assert!(b.record_lane(1, 12, 77));
        b.save_user(KIND_CLIP, "Kept");
        b.save_user_clip("Riff");
        b.clip_key = 9;
        b.preview = 3;
        b.clip_trigger = 1;
        b.clip_trig_oct = 2;
        b.arp_trig_oct = 4;
        b.rec = RecSettings::from_bytes([crate::clip_rec::REC_EXTEND, 0, 0]);
        let old = v3_blob(&b);
        let c = SeqBanks::from_blob(&old).unwrap();
        assert_eq!(c.arp, b.arp);
        assert_eq!(c.clip, b.clip);
        assert_eq!(c.user_arp, b.user_arp);
        assert_eq!(c.user_clip, b.user_clip);
        assert_eq!(c.user_clips, b.user_clips);
        assert_eq!((c.clip_key, c.clip_scale, c.preview), (9, b.clip_scale, 3));
        assert_eq!((c.clip_trigger, c.clip_trig_oct, c.arp_trig_oct), (1, 2, 4));
        assert_eq!(c.rec, RecSettings::default());
        assert_eq!(c.slot_pairs(KIND_CLIP), b.slot_pairs(KIND_CLIP));
        assert!(SeqBanks::from_blob(&old[..old.len() - 1]).is_none());
    }

    #[test]
    fn clips_hold_sixteen_bars_and_1024_notes_through_the_engine_and_the_blob() {
        assert_eq!((clip_note_param(0), clip_note_param(59)), (CLIP_NOTE_BASE, 1999));
        assert_eq!((clip_note_param(60), clip_note_param(CLIP_NOTES - 1)), (7000, 7963));
        assert_eq!((clip_note_index(1999), clip_note_index(7000)), (Some(59), Some(60)));
        assert_eq!((clip_note_index(7964), clip_note_index(1939)), (None, None));
        let mut b = SeqBanks::default();
        b.select(KIND_CLIP, 1);
        let many: Vec<SlotNote> = (0..CLIP_NOTES as i32 + 6)
            .map(|i| note(i % 512, 30 + i / 512))
            .collect();
        b.live_notes(&many);
        assert_eq!(
            b.active_clip().notes.len(),
            CLIP_NOTES,
            "the notes past the cap are dropped"
        );
        assert_eq!(b.active_clip().notes.last().map(|n| (n.s, n.l)), Some((508, 2)));
        assert_eq!(note(600, 30).s, 511, "a start past 16 bars lands on the last tick");
        assert_eq!(note(511, 30).l, 1, "and ends at the clip end");
        b.edit(1930, 256.0);
        let mut e = BassSynthEngine::new(48_000.0);
        for (id, v) in b.slot_pairs(KIND_CLIP) {
            e.set_param(id, v);
        }
        assert_eq!(e.clip_params.length, CLIP_MAX_SIXTEENTHS);
        e.set_param(1930, 400.0);
        assert_eq!(e.get_param(1930), 256.0);
        e.set_param(1930, 256.0);
        assert!(e.get_param(7963) > 0.0);
        let mut c = SeqBanks::default();
        c.select(KIND_CLIP, 1);
        assert!(c.pull(|id| e.get_param(id)));
        assert_eq!(c.active_clip().notes, b.active_clip().notes);
        assert_eq!(c.active_clip().set, b.active_clip().set);
        let back = SeqBanks::from_blob(&b.to_blob()).unwrap();
        assert_eq!(back.clip, b.clip);
    }

    #[test]
    fn second_layout_blobs_load_with_trigger_mode_mono() {
        let mut b = SeqBanks::default();
        b.select(KIND_ARP, 6);
        b.edit(1906, -7.0);
        b.edit(5110, crate::arp::PatNote::new(4, 2, 3, true).pack());
        b.save_user(KIND_ARP, "Old Arps");
        b.select(KIND_CLIP, 3);
        b.edit(1932, 5.0);
        b.live_notes(&[note(0, 30), note(6, 34)]);
        b.save_user(KIND_CLIP, "Kept");
        b.save_user_clip("Riff");
        b.clip_key = 2;
        b.preview = 5;
        b.clip_trigger = 1;
        b.clip_trig_oct = 3;
        let old = v2_blob(&b);
        let c = SeqBanks::from_blob(&old).unwrap();
        assert_eq!(c.arp, b.arp);
        assert_eq!(c.clip, b.clip);
        assert_eq!(c.user_clip, b.user_clip);
        assert_eq!(c.user_clips, b.user_clips);
        assert_eq!((c.clip_key, c.clip_scale, c.preview), (2, b.clip_scale, 5));
        assert_eq!(c.clip_trigger, 0, "TRIGGER MODE at its default");
        assert_eq!(
            (c.clip_trig_oct, c.arp_trig_oct),
            (1, 1),
            "trigger octaves at the lowest octave"
        );
        assert_eq!(c.user_arp, b.user_arp);
        let at = |id: u32| ARP_IDS.iter().position(|&x| x == id).unwrap();
        assert_eq!(c.arp.slots[6].vals[at(1906)], -7.0);
        assert_eq!(c.arp.slots[6].vals[at(5026)], crate::arp::LANE_TARGET_GATE as f32);
        assert_eq!(c.arp.slots[6].vals[at(5363)], 0.0, "automation steps empty");
        assert!(SeqBanks::from_blob(&old[..old.len() - 1]).is_none());
    }

    #[test]
    fn first_layout_blobs_load_as_before_with_the_new_settings_at_their_defaults() {
        let mut b = SeqBanks::default();
        b.select(KIND_ARP, 4);
        b.edit(1906, 7.0);
        b.edit(1902, 2.0);
        b.rename(KIND_ARP, "Old Arp");
        b.live_notes(&[note(0, 30), note(5, 33)]);
        b.select(KIND_CLIP, 2);
        b.edit(1932, -3.0);
        b.save_user(KIND_ARP, "Kept");
        b.save_user_clip("Riff");
        b.clip_key = 4;
        let old = v1_blob(&b);
        assert_eq!(&old[..4], b"SQB1");
        assert!(old.len() < b.to_blob().len());
        let c = SeqBanks::from_blob(&old).unwrap();
        assert_eq!(c.arp, b.arp);
        assert_eq!(c.clip, b.clip);
        assert_eq!(c.user_arp, b.user_arp);
        assert_eq!(c.user_clip, b.user_clip);
        assert_eq!(c.user_clips, b.user_clips);
        assert_eq!((c.clip_key, c.clip_scale, c.preview), (4, b.clip_scale, b.preview));
        let at = |id: u32| ARP_IDS.iter().position(|&x| x == id).unwrap();
        assert_eq!(c.arp.slots[4].vals[at(1906)], 7.0);
        assert_eq!(c.arp.slots[4].vals[at(5010)], 16.0, "pattern length at its default");
        assert_eq!(
            c.arp.slots[4].vals[at(5100)],
            crate::arp::ArpPattern::default().notes[0].pack()
        );
        assert_eq!(
            c.clip.slots[2].set[CLIP_SET_N - 1],
            3.0,
            "offset quantise at its default"
        );
        assert!(SeqBanks::from_blob(&old[..old.len() - 1]).is_none());
        let mut bad = old.clone();
        bad[3] = b'9';
        assert!(SeqBanks::from_blob(&bad).is_none());
    }
}
