//! Factory clip / arp library browser, on the main-thread `SeqHost`: the page sends the chosen bank,
//! category and search text and lists what comes back.

use crate::clips::SeqHost;
use bass_synth_dsp::factory_arps::{arp_info, ARP_COUNT};
use bass_synth_dsp::factory_clips::{factory_clip, CLIP_COUNT};
use bass_synth_dsp::seqbank::KIND_ARP;
use std::sync::OnceLock;

/// Chord held while a factory arp auditions (C minor seventh from C3) and its velocity and seconds.
const CHORD: [i32; 4] = [48, 51, 55, 58];
const CHORD_VEL: f64 = 0.85;
const CHORD_SECS: f64 = 4.0;
const TRANSPOSE_MAX: i32 = 12;

struct Item {
    /// Factory index, as the engine loads it.
    index: usize,
    name: String,
    category: String,
    bank: String,
    meta: String,
    /// Lower-case text the search looks through.
    hay: String,
}

fn clips() -> Vec<Item> {
    (0..CLIP_COUNT)
        .filter_map(|i| factory_clip(i).map(|c| (i, c)))
        .map(|(index, c)| {
            let key = c.key_name();
            let bars = c.len16 / 16;
            let mut meta = String::new();
            if !c.bank.is_empty() {
                meta = format!("{} › ", c.bank);
            }
            meta.push_str(&format!(
                "{} · {} · {} bar{} · {}-{} bpm",
                c.category,
                key,
                bars,
                if bars > 1 { "s" } else { "" },
                c.bpm.0,
                c.bpm.1
            ));
            if !c.tags.is_empty() {
                meta.push_str(&format!(" · {}", c.tags));
            }
            let hay = format!(
                "{} {} {} {} {} {}-{} bpm",
                c.name, c.category, c.bank, c.tags, key, c.bpm.0, c.bpm.1
            );
            Item {
                index,
                name: c.name.to_string(),
                category: c.category.to_string(),
                bank: c.bank.to_string(),
                meta,
                hay: hay.to_lowercase(),
            }
        })
        .collect()
}

fn arps() -> Vec<Item> {
    (0..ARP_COUNT)
        .filter_map(|i| arp_info(i).map(|info| (i, info)))
        .map(|(index, info)| {
            let mut l = info.split('\n');
            let (name, category, text) = (l.next().unwrap_or(""), l.next().unwrap_or(""), l.next().unwrap_or(""));
            Item {
                index,
                name: name.to_string(),
                category: category.to_string(),
                bank: String::new(),
                meta: format!("{category} · {text}"),
                hay: format!("{name} {category} {text}").to_lowercase(),
            }
        })
        .collect()
}

fn items(kind: u32) -> &'static [Item] {
    static CLIPS: OnceLock<Vec<Item>> = OnceLock::new();
    static ARPS: OnceLock<Vec<Item>> = OnceLock::new();
    if kind == KIND_ARP as u32 {
        ARPS.get_or_init(arps)
    } else {
        CLIPS.get_or_init(clips)
    }
}

fn unique<'a>(names: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    let mut out: Vec<&str> = Vec::new();
    for n in names {
        if !out.contains(&n) {
            out.push(n);
        }
    }
    out
}

/// Line 0 the bank chips (tab separated; empty with a single bank), line 1 the category chips of `bank`,
/// line 2 the status, then "index\tname\tdetails" per listed entry. A search looks through every bank.
fn query(all: &[Item], bank: &str, category: &str, search: &str) -> String {
    let banks = unique(all.iter().map(|x| x.bank.as_str()).filter(|b| !b.is_empty()));
    let bank = if banks.len() > 1 { bank } else { "" };
    let in_bank = |x: &&Item| bank.is_empty() || x.bank == bank;
    let cats = unique(all.iter().filter(in_bank).map(|x| x.category.as_str()));
    let search = search.to_lowercase();
    let words: Vec<&str> = search.split_whitespace().collect();
    let shown: Vec<&Item> = all
        .iter()
        .filter(|x| {
            if words.is_empty() {
                in_bank(x) && (category.is_empty() || x.category == category)
            } else {
                words.iter().all(|w| x.hay.contains(*w))
            }
        })
        .collect();
    let status = match (shown.len(), words.is_empty()) {
        (0, _) => "Nothing matches.".to_string(),
        (_, true) => String::new(),
        (1, false) => "1 match across all banks".to_string(),
        (n, false) => format!("{n} matches across all banks"),
    };
    let mut out = if banks.len() > 1 {
        banks.join("\t")
    } else {
        String::new()
    };
    out.push('\n');
    out.push_str(&cats.join("\t"));
    out.push('\n');
    out.push_str(&status);
    for x in shown {
        out.push_str(&format!("\n{}\t{}\t{}", x.index, x.name, x.meta));
    }
    out
}

/// Library of `kind` (0 arps, 1 clips) filtered by the first `len` bytes of text, "bank\ncategory\nsearch";
/// see `query` for the answer.
#[no_mangle]
pub unsafe extern "C" fn lib_query(h: *mut SeqHost, kind: u32, len: u32) -> u32 {
    let h = &mut *h;
    let text = h.text_in(len);
    let mut l = text.splitn(3, '\n');
    let (bank, category, search) = (l.next().unwrap_or(""), l.next().unwrap_or(""), l.next().unwrap_or(""));
    let out = query(items(kind), bank, category, search);
    h.put_text(&out)
}

/// Notes of the audition chord, moved by `transpose`, in nums; returns the count. res = [velocity, seconds].
#[no_mangle]
pub unsafe extern "C" fn lib_chord(h: *mut SeqHost, transpose: i32) -> u32 {
    let h = &mut *h;
    h.res[0] = CHORD_VEL;
    h.res[1] = CHORD_SECS;
    h.put_nums(CHORD.iter().map(|n| (n + transpose).clamp(0, 127) as f64))
}

/// "semitones\tlabel" per transpose choice of the clip library.
#[no_mangle]
pub unsafe extern "C" fn lib_transposes(h: *mut SeqHost) -> u32 {
    let h = &mut *h;
    let rows: Vec<String> = (-TRANSPOSE_MAX..=TRANSPOSE_MAX)
        .map(|t| {
            if t > 0 {
                format!("{t}\t+{t} st")
            } else {
                format!("{t}\t{t} st")
            }
        })
        .collect();
    h.put_text(&rows.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(index: usize, name: &str, category: &str, bank: &str) -> Item {
        Item {
            index,
            name: name.to_string(),
            category: category.to_string(),
            bank: bank.to_string(),
            meta: format!("{category} details"),
            hay: format!("{name} {category} {bank}").to_lowercase(),
        }
    }

    #[test]
    fn chips_follow_the_bank_and_search_crosses_banks() {
        let all = [
            item(0, "Deep One", "Bass", "A"),
            item(1, "High Two", "Lead", "A"),
            item(2, "Deep Three", "Bass", "B"),
        ];
        let lines = |q: String| q.split('\n').map(str::to_string).collect::<Vec<_>>();
        let l = lines(query(&all, "", "", ""));
        assert_eq!(l[0], "A\tB");
        assert_eq!(l[1], "Bass\tLead");
        assert_eq!(l[2], "");
        assert_eq!(l.len(), 6);
        assert_eq!(l[3], "0\tDeep One\tBass details");
        let l = lines(query(&all, "B", "", ""));
        assert_eq!(l[1], "Bass");
        assert_eq!(l[3], "2\tDeep Three\tBass details");
        assert_eq!(l.len(), 4);
        let l = lines(query(&all, "A", "Lead", ""));
        assert_eq!(l[3], "1\tHigh Two\tLead details");
        assert_eq!(l.len(), 4);
        let l = lines(query(&all, "A", "Lead", "DEEP  bass"));
        assert_eq!(l[2], "2 matches across all banks");
        assert_eq!(l.len(), 5);
        assert_eq!(lines(query(&all, "", "", "zzz"))[2], "Nothing matches.");
        let one = [item(7, "Solo", "Bass", "A")];
        assert_eq!(lines(query(&one, "A", "", ""))[0], "");
    }

    #[test]
    fn the_factory_tables_list() {
        assert!(!items(1).is_empty() && items(1).iter().all(|x| x.index < CLIP_COUNT));
        assert!(!items(0).is_empty() && items(0).iter().all(|x| x.index < ARP_COUNT));
        assert!(items(1).iter().all(|x| !x.name.is_empty() && x.meta.contains(" bpm")));
        assert!(items(0).iter().all(|x| x.meta.starts_with(x.category.as_str())));
    }
}
