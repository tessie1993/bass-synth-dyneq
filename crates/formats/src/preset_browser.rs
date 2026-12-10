//! Preset browser: Init, the factory bank and the stored user presets with their metadata, and what the page shows
//! of them: the folder tree (Local > location > category), the list filtered by folder, search text, category and
//! tag chips and rating, sorted by a column, with selection, previous / next, ratings and metadata edits.

use crate::patch_file::items;
use crate::preset::json;
use crate::user_presets::{self, UserPreset};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use bass_synth_dsp::presets;
use core::cmp::Ordering;
use core::fmt::Write;

pub const KINDS: [&str; 4] = ["NONE", "INIT", "FACTORY", "USER"];
pub const KIND_NONE: u32 = 0;
pub const KIND_INIT: u32 = 1;
pub const KIND_FACTORY: u32 = 2;
pub const KIND_USER: u32 = 3;

/// What the page does after an event: load the target, load and preview it, stop the preview, focus the search
/// field, or delete the selected user presets.
pub const ACTIONS: [&str; 6] = ["NONE", "LOAD", "PREVIEW", "STOP", "SEARCH", "DELETE"];
pub const ACTION_NONE: u32 = 0;
pub const ACTION_LOAD: u32 = 1;
pub const ACTION_PREVIEW: u32 = 2;
pub const ACTION_STOP: u32 = 3;
pub const ACTION_SEARCH: u32 = 4;
pub const ACTION_DELETE: u32 = 5;

/// What an edit changed: the user list (to store), a user preset's name, or the browser state (to store).
pub const EDITS: [&str; 4] = ["NONE", "LIST", "RENAMED", "STATE"];
pub const EDIT_NONE: u32 = 0;
pub const EDIT_LIST: u32 = 1;
pub const EDIT_RENAMED: u32 = 2;
pub const EDIT_STATE: u32 = 3;

pub const FLAGS: [(&str, u32); 2] = [("SHIFT", FLAG_SHIFT), ("TOGGLE", FLAG_TOGGLE)];
pub const FLAG_SHIFT: u32 = 1;
/// Ctrl or Cmd held.
pub const FLAG_TOGGLE: u32 = 2;

pub const LOCATIONS: [&str; 3] = ["Factory", "User", "Imported"];
const LOC_FACTORY: usize = 0;
const LOC_USER: usize = 1;
const LOC_IMPORTED: usize = 2;
const ROOT: &str = "Local";
pub const COLUMNS: [&str; 5] = ["Name", "Location", "Category", "Date modified", "Rating"];
const COL_LOCATION: usize = 1;
const COL_CATEGORY: usize = 2;
const COL_DATE: usize = 3;
const COL_RATING: usize = 4;
/// Info panel fields an edit names, in field code order.
pub const FIELDS: [&str; 5] = ["name", "author", "category", "description", "notes"];
pub const TABS: [&str; 2] = ["Categories", "Tags"];
pub const RATING_MENU: [&str; 7] = ["(any rating)", "(no rating)", "★★★★★", "★★★★", "★★★", "★★", "★"];
/// Fallback clips a preview plays: notes held together.
pub const CLIPS: [(&str, &[u8]); 3] = [
    ("Chord", &[48, 51, 55, 58]),
    ("Low note", &[36]),
    ("High note", &[60, 67]),
];
pub const PREVIEW_VELOCITY: f64 = 0.85;
pub const PREVIEW_SECONDS: f64 = 2.5;
const INIT_NAME: &str = "Init";
const INIT_TEXT: &str = "Every control at its default: one oscillator into the filter.";

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub kind: u32,
    /// Factory bank index.
    pub index: usize,
    pub name: String,
    pub loc: usize,
    pub category: String,
    pub author: String,
    pub description: String,
    pub notes: String,
    pub tags: Vec<String>,
    pub rating: u8,
    pub modified: f64,
}

impl Entry {
    fn key(&self) -> String {
        match self.kind {
            KIND_INIT => "i".into(),
            KIND_FACTORY => format!("f{}", self.name),
            _ => format!("u{}", self.name),
        }
    }

    fn editable(&self) -> bool {
        self.kind == KIND_USER
    }

    fn matches(&self, words: &[String]) -> bool {
        if words.is_empty() {
            return true;
        }
        let mut hay = format!("{} {} {}", self.name, self.category, self.author);
        for t in &self.tags {
            hay.push(' ');
            hay.push_str(t);
        }
        let hay = hay.to_lowercase();
        words.iter().all(|w| hay.contains(w.as_str()))
    }
}

fn lower_cmp(a: &str, b: &str) -> Ordering {
    a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b))
}

fn sorted_unique(mut v: Vec<String>) -> Vec<String> {
    v.sort_by(|a, b| lower_cmp(a, b));
    v.dedup();
    v
}

pub struct Browser {
    factory: &'static [presets::FactoryPreset],
    entries: Vec<Entry>,
    user: Vec<UserPreset>,
    /// Ratings of Init and factory presets, by entry key.
    ratings: Vec<(String, u8)>,
    search: String,
    node: String,
    collapsed: Vec<String>,
    tab: usize,
    cats: Vec<String>,
    tags: Vec<String>,
    /// None any rating, Some(0) unrated, else that many stars exactly.
    rating: Option<u8>,
    sort: usize,
    desc: bool,
    results: Vec<usize>,
    selected: Vec<String>,
    anchor: Option<String>,
    cursor: Option<String>,
    current: Option<String>,
    preview: Option<String>,
    target: Option<String>,
    renamed: Option<(String, String)>,
    auto: bool,
    clip: usize,
}

impl Default for Browser {
    fn default() -> Self {
        Self::with_factory(presets::factory())
    }
}

impl Browser {
    /// A browser listing `factory` as the factory bank.
    pub fn with_factory(factory: &'static [presets::FactoryPreset]) -> Self {
        let mut b = Self {
            factory,
            entries: Vec::new(),
            user: Vec::new(),
            ratings: Vec::new(),
            search: String::new(),
            node: String::new(),
            collapsed: Vec::new(),
            tab: 0,
            cats: Vec::new(),
            tags: Vec::new(),
            rating: None,
            sort: 0,
            desc: false,
            results: Vec::new(),
            selected: Vec::new(),
            anchor: None,
            cursor: None,
            current: None,
            preview: None,
            target: None,
            renamed: None,
            auto: false,
            clip: 0,
        };
        b.rebuild();
        b
    }
}

/// One row of the folder tree.
#[derive(Clone, Debug, PartialEq)]
pub struct Folder {
    pub path: String,
    pub label: String,
    pub depth: usize,
    pub count: usize,
    /// None for a folder without subfolders.
    pub open: Option<bool>,
}

impl Browser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes the stored user preset list text.
    pub fn set_user(&mut self, stored: &str) {
        self.user = user_presets::parse(stored);
        self.rebuild();
    }

    /// The user list as stored text.
    pub fn user_text(&self) -> String {
        user_presets::write(&self.user)
    }

    fn rating_of(&self, key: &str) -> u8 {
        self.ratings.iter().find(|r| r.0 == key).map_or(0, |r| r.1)
    }

    fn rebuild(&mut self) {
        let mut entries = Vec::with_capacity(1 + self.factory.len() + self.user.len());
        entries.push(Entry {
            kind: KIND_INIT,
            index: 0,
            name: INIT_NAME.into(),
            loc: LOC_FACTORY,
            category: String::new(),
            author: String::new(),
            description: INIT_TEXT.into(),
            notes: String::new(),
            tags: Vec::new(),
            rating: 0,
            modified: 0.0,
        });
        for (index, p) in self.factory.iter().enumerate() {
            entries.push(Entry {
                kind: KIND_FACTORY,
                index,
                name: p.name.into(),
                loc: LOC_FACTORY,
                category: p.category.into(),
                author: String::new(),
                description: String::new(),
                notes: String::new(),
                tags: Vec::new(),
                rating: 0,
                modified: 0.0,
            });
        }
        for e in entries.iter_mut() {
            e.rating = self.rating_of(&e.key());
        }
        for p in &self.user {
            entries.push(Entry {
                kind: KIND_USER,
                index: 0,
                name: p.name.clone(),
                loc: if p.imported { LOC_IMPORTED } else { LOC_USER },
                category: p.category.clone().unwrap_or_default(),
                author: p.author.clone(),
                description: p.description.clone(),
                notes: p.notes.clone(),
                tags: p.tags.clone(),
                rating: p.rating,
                modified: p.modified,
            });
        }
        self.entries = entries;
        let keys: Vec<String> = self.entries.iter().map(Entry::key).collect();
        let known = |k: &Option<String>| k.as_ref().filter(|k| keys.contains(k)).cloned();
        self.selected.retain(|k| keys.contains(k));
        self.anchor = known(&self.anchor);
        self.cursor = known(&self.cursor);
        self.current = known(&self.current);
        self.preview = known(&self.preview);
        if self.folders().iter().all(|f| f.path != self.node) {
            self.node.clear();
        }
        self.refresh();
    }

    fn in_node(&self, e: &Entry) -> bool {
        let mut parts = self.node.splitn(2, '/');
        let (loc, cat) = (parts.next().unwrap_or(""), parts.next());
        if loc.is_empty() {
            return true;
        }
        LOCATIONS[e.loc] == loc && cat.is_none_or(|c| e.category == c)
    }

    fn words(&self) -> Vec<String> {
        self.search
            .to_lowercase()
            .split_whitespace()
            .map(String::from)
            .collect()
    }

    /// Entries the folder, search and rating let through, before the chips.
    fn base(&self) -> Vec<usize> {
        let words = self.words();
        (0..self.entries.len())
            .filter(|&i| {
                let e = &self.entries[i];
                self.in_node(e) && e.matches(&words) && self.rating.is_none_or(|r| e.rating == r)
            })
            .collect()
    }

    fn refresh(&mut self) {
        let mut res: Vec<usize> = self
            .base()
            .into_iter()
            .filter(|&i| {
                let e = &self.entries[i];
                (self.cats.is_empty() || self.cats.contains(&e.category))
                    && self
                        .tags
                        .iter()
                        .all(|t| e.tags.iter().any(|x| x.to_lowercase() == t.to_lowercase()))
            })
            .collect();
        let (col, desc) = (self.sort, self.desc);
        let es = &self.entries;
        res.sort_by(|&a, &b| {
            let (x, y) = (&es[a], &es[b]);
            let by = match col {
                COL_LOCATION => x.loc.cmp(&y.loc),
                COL_CATEGORY => lower_cmp(&x.category, &y.category),
                COL_DATE => x.modified.total_cmp(&y.modified),
                COL_RATING => x.rating.cmp(&y.rating),
                _ => Ordering::Equal,
            };
            let by = if desc { by.reverse() } else { by };
            let name = lower_cmp(&x.name, &y.name);
            let name = if desc && col == 0 { name.reverse() } else { name };
            by.then(name).then(x.loc.cmp(&y.loc))
        });
        self.results = res;
    }

    fn categories_of(&self, loc: usize) -> Vec<String> {
        let mut cats: Vec<String> = self
            .entries
            .iter()
            .filter(|e| e.loc == loc && !e.category.is_empty())
            .map(|e| e.category.clone())
            .collect();
        if loc != LOC_IMPORTED {
            cats.extend(presets::CATEGORIES.iter().map(|c| c.to_string()));
        }
        sorted_unique(cats)
    }

    /// The folder tree in display order, folded folders without their children.
    pub fn folders(&self) -> Vec<Folder> {
        let mut out = vec_folder(
            ROOT,
            "",
            0,
            self.entries.len(),
            Some(!self.collapsed.iter().any(|c| c.is_empty())),
        );
        if out[0].open == Some(false) {
            return out;
        }
        for (loc, name) in LOCATIONS.iter().enumerate() {
            let count = self.entries.iter().filter(|e| e.loc == loc).count();
            if loc == LOC_IMPORTED && count == 0 {
                continue;
            }
            let cats = self.categories_of(loc);
            let path = name.to_string();
            let open = !self.collapsed.contains(&path);
            out.push(Folder {
                path: path.clone(),
                label: name.to_string(),
                depth: 1,
                count,
                open: (!cats.is_empty()).then_some(open),
            });
            if !open {
                continue;
            }
            for c in cats {
                let count = self.entries.iter().filter(|e| e.loc == loc && e.category == c).count();
                out.push(Folder {
                    path: format!("{path}/{c}"),
                    label: c,
                    depth: 2,
                    count,
                    open: None,
                });
            }
        }
        out
    }

    /// Shows the presets of tree row `row`.
    pub fn choose_folder(&mut self, row: usize) {
        if let Some(f) = self.folders().get(row) {
            self.node = f.path.clone();
            self.refresh();
        }
    }

    /// Folds or unfolds tree row `row`.
    pub fn fold(&mut self, row: usize) {
        let Some(f) = self.folders().into_iter().nth(row) else {
            return;
        };
        if f.open.is_none() {
            return;
        }
        if let Some(i) = self.collapsed.iter().position(|c| *c == f.path) {
            self.collapsed.remove(i);
        } else {
            self.collapsed.push(f.path.clone());
            if self.node.starts_with(&f.path) && self.node != f.path {
                self.node = f.path;
                self.refresh();
            }
        }
    }

    pub fn set_search(&mut self, text: &str) {
        self.search = text.chars().take(200).collect();
        self.refresh();
    }

    pub fn set_tab(&mut self, tab: usize) {
        self.tab = tab.min(TABS.len() - 1);
    }

    /// Chips of the open tab: (label, chosen, presets) for the categories or tags of the presets the folder,
    /// search and rating let through, plus any chosen ones.
    pub fn chips(&self) -> Vec<(String, bool, usize)> {
        let base = self.base();
        let chosen = if self.tab == 0 { &self.cats } else { &self.tags };
        let mut labels: Vec<String> = chosen.clone();
        for &i in &base {
            let e = &self.entries[i];
            if self.tab == 0 {
                if !e.category.is_empty() {
                    labels.push(e.category.clone());
                }
            } else {
                labels.extend(e.tags.iter().cloned());
            }
        }
        sorted_unique(labels)
            .into_iter()
            .map(|l| {
                let n = base
                    .iter()
                    .filter(|&&i| {
                        let e = &self.entries[i];
                        if self.tab == 0 {
                            e.category == l
                        } else {
                            e.tags.iter().any(|t| t.to_lowercase() == l.to_lowercase())
                        }
                    })
                    .count();
                let on = chosen.contains(&l);
                (l, on, n)
            })
            .collect()
    }

    /// Chooses or drops chip `i` of the open tab.
    pub fn toggle_chip(&mut self, i: usize) {
        let Some((label, on, _)) = self.chips().into_iter().nth(i) else {
            return;
        };
        let list = if self.tab == 0 { &mut self.cats } else { &mut self.tags };
        if on {
            list.retain(|l| *l != label);
        } else {
            list.push(label);
        }
        self.refresh();
    }

    pub fn clear_chips(&mut self) {
        self.cats.clear();
        self.tags.clear();
        self.refresh();
    }

    /// Rating filter from its `RATING_MENU` position.
    pub fn set_rating_filter(&mut self, menu: usize) {
        self.rating = match menu {
            0 => None,
            1 => Some(0),
            n if n < RATING_MENU.len() => Some((RATING_MENU.len() - n) as u8),
            _ => self.rating,
        };
        self.refresh();
    }

    fn rating_menu_pos(&self) -> usize {
        match self.rating {
            None => 0,
            Some(0) => 1,
            Some(n) => RATING_MENU.len() - n as usize,
        }
    }

    /// Sorts by column `col`; the sorted column again turns the order around. Dates and ratings start newest
    /// and highest first.
    pub fn sort_by(&mut self, col: usize) -> u32 {
        if col >= COLUMNS.len() {
            return EDIT_NONE;
        }
        if self.sort == col {
            self.desc = !self.desc;
        } else {
            self.sort = col;
            self.desc = col == COL_DATE || col == COL_RATING;
        }
        self.refresh();
        EDIT_STATE
    }

    fn key_at(&self, row: usize) -> Option<String> {
        self.results.get(row).map(|&i| self.entries[i].key())
    }

    fn row_of(&self, key: &str) -> Option<usize> {
        self.results.iter().position(|&i| self.entries[i].key() == key)
    }

    fn entry(&self, key: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.key() == key)
    }

    fn pick(&mut self, key: String) -> u32 {
        self.selected = alloc::vec![key.clone()];
        self.anchor = Some(key.clone());
        self.cursor = Some(key.clone());
        self.target = Some(key.clone());
        if self.auto {
            self.preview = Some(key);
            ACTION_PREVIEW
        } else {
            ACTION_LOAD
        }
    }

    /// A click on list row `row` with `FLAG_*` bits: a plain click loads it, Shift selects the rows from the last
    /// one clicked, Ctrl / Cmd adds or drops it.
    pub fn click(&mut self, row: usize, flags: u32) -> u32 {
        let Some(key) = self.key_at(row) else {
            return ACTION_NONE;
        };
        if flags & FLAG_TOGGLE != 0 {
            match self.selected.iter().position(|k| *k == key) {
                Some(i) => {
                    self.selected.remove(i);
                }
                None => self.selected.push(key.clone()),
            }
            self.anchor = Some(key.clone());
            self.cursor = Some(key);
            return ACTION_NONE;
        }
        if flags & FLAG_SHIFT != 0 {
            let from = self.anchor.as_deref().and_then(|a| self.row_of(a)).unwrap_or(row);
            let (lo, hi) = (from.min(row), from.max(row));
            self.selected = (lo..=hi).filter_map(|r| self.key_at(r)).collect();
            self.cursor = Some(key);
            return ACTION_NONE;
        }
        self.pick(key)
    }

    /// The play button of row `row`: previews it, or stops the preview it is playing.
    pub fn preview_row(&mut self, row: usize) -> u32 {
        let Some(key) = self.key_at(row) else {
            return ACTION_NONE;
        };
        if self.preview.as_ref() == Some(&key) {
            self.preview = None;
            return ACTION_STOP;
        }
        self.pick(key.clone());
        self.preview = Some(key);
        ACTION_PREVIEW
    }

    /// The preview stopped on its own.
    pub fn preview_ended(&mut self) {
        self.preview = None;
    }

    fn cursor_row(&self) -> Option<usize> {
        self.cursor.as_deref().and_then(|k| self.row_of(k))
    }

    fn move_to(&mut self, row: usize) -> u32 {
        match self.key_at(row) {
            Some(k) if self.cursor.as_ref() != Some(&k) || self.selected.len() != 1 => self.pick(k),
            _ => ACTION_NONE,
        }
    }

    /// A key on the list: `key` is its DOM name, `flags` the `FLAG_*` bits held.
    pub fn key(&mut self, key: &str, flags: u32) -> u32 {
        let last = self.results.len().checked_sub(1);
        let at = self.cursor_row();
        match key {
            "f" | "F" if flags & FLAG_TOGGLE != 0 => ACTION_SEARCH,
            "ArrowDown" => match (at, last) {
                (_, None) => ACTION_NONE,
                (None, _) => self.move_to(0),
                (Some(r), Some(l)) => self.move_to((r + 1).min(l)),
            },
            "ArrowUp" => match at {
                None if last.is_some() => self.move_to(0),
                Some(r) => self.move_to(r.saturating_sub(1)),
                None => ACTION_NONE,
            },
            "Home" => self.move_to(0),
            "End" => last.map_or(ACTION_NONE, |l| self.move_to(l)),
            "ArrowRight" => match self.cursor.clone() {
                Some(k) if self.preview.as_ref() != Some(&k) => {
                    self.target = Some(k.clone());
                    self.preview = Some(k);
                    ACTION_PREVIEW
                }
                _ => ACTION_NONE,
            },
            "ArrowLeft" if self.preview.is_some() => {
                self.preview = None;
                ACTION_STOP
            }
            "Enter" => match self.cursor.clone() {
                Some(k) => {
                    self.target = Some(k);
                    ACTION_LOAD
                }
                None => ACTION_NONE,
            },
            "Delete" => self.delete_action(),
            "Backspace" if flags & FLAG_SHIFT != 0 => self.delete_action(),
            _ => ACTION_NONE,
        }
    }

    fn delete_action(&self) -> u32 {
        if self.deletable().is_empty() {
            ACTION_NONE
        } else {
            ACTION_DELETE
        }
    }

    /// Names of the selected user presets.
    pub fn deletable(&self) -> Vec<String> {
        self.selected
            .iter()
            .filter_map(|k| self.entry(k))
            .filter(|e| e.editable())
            .map(|e| e.name.clone())
            .collect()
    }

    /// The header's previous / next: the entry `dir` rows from the loaded one in the list, wrapping round.
    pub fn step(&mut self, dir: i32) -> u32 {
        let n = self.results.len() as i64;
        if n == 0 {
            return ACTION_NONE;
        }
        let at = self.current.as_deref().and_then(|k| self.row_of(k));
        let row = match at {
            Some(r) => (r as i64 + dir as i64).rem_euclid(n),
            None if dir < 0 => n - 1,
            None => 0,
        };
        let key = self.key_at(row as usize).unwrap_or_default();
        self.selected = alloc::vec![key.clone()];
        self.anchor = Some(key.clone());
        self.cursor = Some(key.clone());
        self.target = Some(key);
        ACTION_LOAD
    }

    /// A random entry of the list other than the loaded one, from `seed`.
    pub fn random(&mut self, seed: f64) -> u32 {
        let n = self.results.len();
        if n == 0 {
            return ACTION_NONE;
        }
        let mut x = (seed.abs() as u64) ^ 0x9e37_79b9_7f4a_7c15;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        let at = self.current.as_deref().and_then(|k| self.row_of(k));
        let mut row = (x % n as u64) as usize;
        if Some(row) == at && n > 1 {
            row = (row + 1) % n;
        }
        let key = self.key_at(row).unwrap_or_default();
        self.pick(key);
        ACTION_LOAD
    }

    /// The entry the last action loads: (kind, factory index, name).
    pub fn target(&self) -> Option<(u32, usize, &str)> {
        let e = self.entry(self.target.as_deref()?)?;
        Some((e.kind, e.index, e.name.as_str()))
    }

    /// The loaded preset: `KIND_*`, its factory index or user name.
    pub fn set_current(&mut self, kind: u32, index: usize, name: &str) {
        let now = self
            .entries
            .iter()
            .find(|e| {
                e.kind == kind
                    && match kind {
                        KIND_FACTORY => e.index == index,
                        KIND_USER => e.name == name,
                        _ => true,
                    }
            })
            .map(Entry::key);
        // A newly loaded preset becomes the selection; the same one again leaves the selection alone.
        if now != self.current {
            if let Some(k) = now.clone() {
                self.selected = alloc::vec![k.clone()];
                self.anchor = Some(k.clone());
                self.cursor = Some(k);
            }
        }
        self.current = now;
    }

    pub fn current_name(&self) -> Option<&str> {
        self.current
            .as_deref()
            .and_then(|k| self.entry(k))
            .map(|e| e.name.as_str())
    }

    /// Notes, velocity and seconds of the fallback clip a preview plays.
    pub fn preview_clip(&self) -> (&'static [u8], f64, f64) {
        (CLIPS[self.clip].1, PREVIEW_VELOCITY, PREVIEW_SECONDS)
    }

    pub fn set_auto(&mut self, on: bool) -> u32 {
        self.auto = on;
        EDIT_STATE
    }

    pub fn set_clip(&mut self, clip: usize) -> u32 {
        self.clip = clip.min(CLIPS.len() - 1);
        EDIT_STATE
    }

    fn user_mut(&mut self, name: &str) -> Option<&mut UserPreset> {
        self.user.iter_mut().find(|p| p.name == name)
    }

    /// Row `row` rated `stars` (1..5); its rating again clears it.
    pub fn rate(&mut self, row: usize, stars: u8) -> u32 {
        let Some(&i) = self.results.get(row) else {
            return EDIT_NONE;
        };
        let stars = stars.min(5);
        let e = &self.entries[i];
        let new = if e.rating == stars { 0 } else { stars };
        let (key, user, name) = (e.key(), e.editable(), e.name.clone());
        if user {
            if let Some(p) = self.user_mut(&name) {
                p.rating = new;
            }
            self.rebuild();
            return EDIT_LIST;
        }
        self.ratings.retain(|r| r.0 != key);
        if new > 0 {
            self.ratings.push((key, new));
        }
        self.rebuild();
        EDIT_STATE
    }

    fn info_entry(&self) -> Option<&Entry> {
        self.cursor.as_deref().and_then(|k| self.entry(k))
    }

    /// Field `field` (`FIELDS` order) of the user preset in the info panel set to `value`.
    pub fn edit(&mut self, field: usize, value: &str) -> u32 {
        let Some(e) = self.info_entry().filter(|e| e.editable()) else {
            return EDIT_NONE;
        };
        let old = e.name.clone();
        if field == 0 {
            let name = user_presets::clean_name(value);
            if name.is_empty() || name == old || self.user.iter().any(|p| p.name == name) {
                return EDIT_NONE;
            }
            let Some(i) = self.user.iter().position(|p| p.name == old) else {
                return EDIT_NONE;
            };
            let mut p = self.user.remove(i);
            p.name = name.clone();
            user_presets::put(&mut self.user, p);
            let (from, to) = (format!("u{old}"), format!("u{name}"));
            for k in self.selected.iter_mut().chain(
                [
                    &mut self.anchor,
                    &mut self.cursor,
                    &mut self.current,
                    &mut self.preview,
                    &mut self.target,
                ]
                .into_iter()
                .flatten(),
            ) {
                if *k == from {
                    k.clone_from(&to);
                }
            }
            self.renamed = Some((old, name));
            self.rebuild();
            return EDIT_RENAMED;
        }
        let text = user_presets::clean_text(value);
        let Some(p) = self.user_mut(&old) else { return EDIT_NONE };
        let slot = match field {
            1 => &mut p.author,
            3 => &mut p.description,
            4 => &mut p.notes,
            2 => {
                let cat = Some(text).filter(|c| !c.is_empty());
                if p.category == cat {
                    return EDIT_NONE;
                }
                p.category = cat;
                self.rebuild();
                return EDIT_LIST;
            }
            _ => return EDIT_NONE,
        };
        if *slot == text {
            return EDIT_NONE;
        }
        *slot = text;
        self.rebuild();
        EDIT_LIST
    }

    /// The (old, new) names of the last rename.
    pub fn renamed(&self) -> Option<(&str, &str)> {
        self.renamed.as_ref().map(|(a, b)| (a.as_str(), b.as_str()))
    }

    /// Adds tag `tag` to the user preset in the info panel.
    pub fn add_tag(&mut self, tag: &str) -> u32 {
        let Some(name) = self.info_entry().filter(|e| e.editable()).map(|e| e.name.clone()) else {
            return EDIT_NONE;
        };
        let Some(p) = self.user_mut(&name) else {
            return EDIT_NONE;
        };
        let mut tags = p.tags.clone();
        tags.push(tag.into());
        let tags = user_presets::clean_tags(tags);
        if tags == p.tags {
            return EDIT_NONE;
        }
        p.tags = tags;
        self.rebuild();
        EDIT_LIST
    }

    /// Removes tag `i` of the user preset in the info panel.
    pub fn remove_tag(&mut self, i: usize) -> u32 {
        let Some(name) = self.info_entry().filter(|e| e.editable()).map(|e| e.name.clone()) else {
            return EDIT_NONE;
        };
        let Some(p) = self.user_mut(&name).filter(|p| i < p.tags.len()) else {
            return EDIT_NONE;
        };
        p.tags.remove(i);
        self.rebuild();
        EDIT_LIST
    }

    /// What the page keeps of the browser between visits.
    pub fn state_text(&self) -> String {
        let mut o = format!(
            "{{\"sort\":{},\"desc\":{},\"auto\":{},\"clip\":{},\"tab\":{},\"node\":",
            self.sort, self.desc, self.auto, self.clip, self.tab
        );
        json::push_str(&mut o, &self.node);
        o.push_str(",\"collapsed\":");
        push_strs(&mut o, &self.collapsed);
        o.push_str(",\"ratings\":[");
        for (i, (k, r)) in self.ratings.iter().enumerate() {
            if i > 0 {
                o.push(',');
            }
            o.push('[');
            json::push_str(&mut o, k);
            let _ = write!(o, ",{r}]");
        }
        o.push_str("]}");
        o
    }

    /// Takes the state `state_text` wrote; anything missing or damaged keeps its default.
    pub fn set_state(&mut self, text: &str) {
        let num = |key: &str| match json::object_member(text, key) {
            Ok(json::Member::Other(v)) => v.trim().parse::<f64>().ok(),
            _ => None,
        };
        let flag =
            |key: &str| matches!(json::object_member(text, key), Ok(json::Member::Other(v)) if v.trim() == "true");
        self.sort = num("sort").map_or(0, |v| (v as usize).min(COLUMNS.len() - 1));
        self.desc = flag("desc");
        self.auto = flag("auto");
        self.clip = num("clip").map_or(0, |v| (v as usize).min(CLIPS.len() - 1));
        self.tab = num("tab").map_or(0, |v| (v as usize).min(TABS.len() - 1));
        self.node = match json::object_member(text, "node") {
            Ok(json::Member::Str(s)) => s,
            _ => String::new(),
        };
        self.collapsed = match json::object_member(text, "collapsed") {
            Ok(json::Member::Other(v)) => user_presets::string_list(&v),
            _ => Vec::new(),
        };
        self.ratings = match json::object_member(text, "ratings") {
            Ok(json::Member::Other(v)) if v.trim_start().starts_with('[') => items(v.trim())
                .into_iter()
                .filter_map(|pair| {
                    let key = user_presets::string_list(pair).into_iter().next()?;
                    let parts = items(pair.trim());
                    let r = parts.get(1)?.trim().parse::<f64>().ok()?;
                    (1.0..=5.0).contains(&r).then_some((key, r as u8))
                })
                .collect(),
            _ => Vec::new(),
        };
        self.rebuild();
    }

    /// The page's view as JSON; dates are shown `tz` minutes behind UTC (the page's time zone offset).
    pub fn view(&self, tz: f64) -> String {
        let mut o = String::from("{\"search\":");
        json::push_str(&mut o, &self.search);
        o.push_str(",\"tree\":[");
        for (i, f) in self.folders().iter().enumerate() {
            if i > 0 {
                o.push(',');
            }
            o.push_str("{\"label\":");
            json::push_str(&mut o, &f.label);
            let open = f.open.map_or("null", |b| if b { "true" } else { "false" });
            let _ = write!(
                o,
                ",\"depth\":{},\"count\":{},\"open\":{open},\"on\":{}}}",
                f.depth,
                f.count,
                f.path == self.node
            );
        }
        o.push_str("],\"columns\":[");
        for (i, c) in COLUMNS.iter().enumerate() {
            if i > 0 {
                o.push(',');
            }
            o.push_str("{\"label\":");
            json::push_str(&mut o, c);
            let dir = match (self.sort == i, self.desc) {
                (false, _) => 0,
                (true, false) => 1,
                (true, true) => -1,
            };
            let _ = write!(o, ",\"sort\":{dir}}}");
        }
        o.push_str("],\"rows\":[");
        for (n, &i) in self.results.iter().enumerate() {
            let e = &self.entries[i];
            let key = e.key();
            if n > 0 {
                o.push(',');
            }
            o.push_str("{\"name\":");
            json::push_str(&mut o, &e.name);
            o.push_str(",\"location\":");
            json::push_str(&mut o, LOCATIONS[e.loc]);
            o.push_str(",\"category\":");
            json::push_str(&mut o, &e.category);
            o.push_str(",\"date\":");
            json::push_str(&mut o, &date_text(e.modified, tz));
            let _ = write!(
                o,
                ",\"rating\":{},\"sel\":{},\"cur\":{},\"play\":{},\"cursor\":{}}}",
                e.rating,
                self.selected.contains(&key),
                self.current.as_ref() == Some(&key),
                self.preview.as_ref() == Some(&key),
                self.cursor.as_ref() == Some(&key)
            );
        }
        o.push_str("],\"status\":");
        let status = match self.results.len() {
            0 if self.entries.len() > 1 || !self.search.is_empty() => "No preset matches".to_string(),
            0 => "No presets".to_string(),
            1 => "1 preset".to_string(),
            n => format!("{n} presets"),
        };
        json::push_str(&mut o, &status);
        let _ = write!(o, ",\"tab\":{},\"tabs\":", self.tab);
        push_strs(&mut o, TABS.iter().copied());
        o.push_str(",\"chips\":[");
        for (i, (label, on, n)) in self.chips().iter().enumerate() {
            if i > 0 {
                o.push(',');
            }
            o.push_str("{\"label\":");
            json::push_str(&mut o, label);
            let _ = write!(o, ",\"on\":{on},\"count\":{n}}}");
        }
        let _ = write!(
            o,
            "],\"chipsOn\":{},\"ratingMenu\":",
            !(self.cats.is_empty() && self.tags.is_empty())
        );
        push_strs(&mut o, RATING_MENU.iter().copied());
        let _ = write!(o, ",\"rating\":{},\"info\":", self.rating_menu_pos());
        match self.info_entry() {
            Some(e) => {
                o.push_str("{\"name\":");
                json::push_str(&mut o, &e.name);
                for (k, v) in [
                    ("author", e.author.as_str()),
                    ("category", e.category.as_str()),
                    ("description", e.description.as_str()),
                    ("notes", e.notes.as_str()),
                    ("location", LOCATIONS[e.loc]),
                ] {
                    let _ = write!(o, ",\"{k}\":");
                    json::push_str(&mut o, v);
                }
                o.push_str(",\"date\":");
                json::push_str(&mut o, &date_text(e.modified, tz));
                o.push_str(",\"tags\":");
                push_strs(&mut o, e.tags.iter().map(String::as_str));
                let _ = write!(o, ",\"rating\":{},\"editable\":{}}}", e.rating, e.editable());
            }
            None => o.push_str("null"),
        }
        let mut cats: Vec<String> = presets::CATEGORIES.iter().map(|c| c.to_string()).collect();
        cats.extend(
            self.entries
                .iter()
                .filter(|e| !e.category.is_empty())
                .map(|e| e.category.clone()),
        );
        o.push_str(",\"categories\":");
        push_strs(&mut o, sorted_unique(cats).iter().map(String::as_str));
        let tags = sorted_unique(self.entries.iter().flat_map(|e| e.tags.iter().cloned()).collect());
        o.push_str(",\"allTags\":");
        push_strs(&mut o, tags.iter().map(String::as_str));
        let _ = write!(
            o,
            ",\"fields\":{},\"stars\":5,\"selected\":{},\"deletable\":{},\"auto\":{},\"clip\":{},\"clips\":",
            fields_json(),
            self.selected.len(),
            self.deletable().len(),
            self.auto,
            self.clip
        );
        push_strs(&mut o, CLIPS.iter().map(|c| c.0));
        o.push('}');
        o
    }
}

fn vec_folder(label: &str, path: &str, depth: usize, count: usize, open: Option<bool>) -> Vec<Folder> {
    alloc::vec![Folder {
        path: path.into(),
        label: label.into(),
        depth,
        count,
        open,
    }]
}

fn fields_json() -> String {
    let mut o = String::new();
    push_strs(&mut o, FIELDS.iter().copied());
    o
}

fn push_strs<'a, S: AsRef<str> + 'a>(o: &mut String, items: impl IntoIterator<Item = S>) {
    o.push('[');
    for (i, s) in items.into_iter().enumerate() {
        if i > 0 {
            o.push(',');
        }
        json::push_str(o, s.as_ref());
    }
    o.push(']');
}

/// "YYYY-MM-DD" of `ms` since 1970 shifted `tz` minutes back; empty for no date.
pub fn date_text(ms: f64, tz: f64) -> String {
    if ms.is_nan() || ms <= 0.0 || !tz.is_finite() {
        return String::new();
    }
    let days = ((ms - tz * 60_000.0) / 86_400_000.0).floor() as i64;
    // Days to civil date (proleptic Gregorian), era-based.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
#[path = "preset_browser_tests.rs"]
mod tests;
