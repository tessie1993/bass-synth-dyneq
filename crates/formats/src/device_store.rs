//! What the page keeps on device storage for user presets and the tables they play.
//!
//! A preset refers to a stored table through its oscillator's pack wavetable item: bank 9 + osc
//! and an item id in `USER_TABLE_IDS`, the device's imported-table library. A patch file written
//! for export carries those tables in a `tables` member so it stands alone; importing it stores
//! them again and points the patch at their new ids. The store's version decides the one-time
//! move out of browser storage.

use crate::patch_file::{self, items};
use crate::preset::json::{self, Member};
use crate::user_presets::{self, UserPreset};
use crate::wavetable_blob::{base64_bytes, push_base64, quantize};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use bass_synth_dsp::osc_source::WT_FACTORY_BANKS;
use bass_synth_dsp::patch::is_patch_text;
use bass_synth_dsp::wavetable::{WT_FRAMES, WT_MAX_FRAMES, WT_MORPHS, WT_MORPH_NONE, WT_SIZE};
use core::fmt::Write;
use core::ops::RangeInclusive;

// ---------- references ----------

/// Item ids of the device's imported-table library.
pub const USER_TABLE_IDS: RangeInclusive<u32> = 900_000..=949_999;
const OSCS: usize = 3;

/// Oscillator `osc` plays stored table `id`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableRef {
    pub osc: usize,
    pub id: u32,
}

fn bank_param(o: usize) -> u32 {
    102 + 20 * o as u32
}

fn item_param(o: usize) -> u32 {
    2210 + 12 * o as u32
}

fn whole(v: f32) -> Option<u32> {
    (0.0..4_294_967_040.0).contains(&v).then(|| (v + 0.5) as u32)
}

/// The patch text of bare patch text or a patch file.
fn patch_of(text: &str) -> Option<String> {
    patch_file::parse(text).map(|f| f.patch)
}

/// Stored tables the patch (or patch file) plays: the same rule the oscillator's source follows,
/// own pack bank and an item id of the imported-table library.
pub fn table_refs(text: &str) -> Vec<TableRef> {
    let Some(patch) = patch_of(text) else {
        return Vec::new();
    };
    let mut bank = [None; OSCS];
    let mut item = [None; OSCS];
    for line in patch.lines().skip(1) {
        let Some((k, v)) = line.split_once('=') else { continue };
        let (Ok(id), Ok(val)) = (k.trim().parse::<u32>(), v.trim().parse::<f32>()) else {
            continue;
        };
        for o in 0..OSCS {
            if id == bank_param(o) {
                bank[o] = whole(val);
            } else if id == item_param(o) {
                item[o] = whole(val);
            }
        }
    }
    (0..OSCS)
        .filter_map(|o| {
            let id = item[o]?;
            (bank[o]? == WT_FACTORY_BANKS + o as u32 && USER_TABLE_IDS.contains(&id)).then_some(TableRef { osc: o, id })
        })
        .collect()
}

/// Patch text with each referenced oscillator on its pack bank playing the stored table.
pub fn with_table_refs(patch: &str, refs: &[TableRef]) -> String {
    let refs: Vec<TableRef> = refs.iter().copied().filter(|r| r.osc < OSCS).collect();
    let value = |id: u32| {
        refs.iter().find_map(|r| {
            if id == item_param(r.osc) {
                Some(r.id)
            } else if id == bank_param(r.osc) {
                Some(WT_FACTORY_BANKS + r.osc as u32)
            } else {
                None
            }
        })
    };
    let mut seen = Vec::new();
    let mut out = String::with_capacity(patch.len() + 64);
    for (i, line) in patch.lines().enumerate() {
        let id = line.split_once('=').and_then(|(k, _)| k.trim().parse::<u32>().ok());
        if let Some((id, v)) = id.filter(|_| i > 0).and_then(|id| value(id).map(|v| (id, v))) {
            let _ = writeln!(out, "{id}={v}");
            seen.push(id);
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    for r in &refs {
        for (id, v) in [
            (bank_param(r.osc), WT_FACTORY_BANKS + r.osc as u32),
            (item_param(r.osc), r.id),
        ] {
            if !seen.contains(&id) {
                let _ = writeln!(out, "{id}={v}");
                seen.push(id);
            }
        }
    }
    out
}

/// Stored tables only `gone` played: none of `kept` (the other presets, the sound playing now)
/// refers to them.
pub fn orphans(gone: &str, kept: &[&str]) -> Vec<u32> {
    let mut out: Vec<u32> = table_refs(gone).into_iter().map(|r| r.id).collect();
    out.sort_unstable();
    out.dedup();
    let kept: Vec<u32> = kept.iter().flat_map(|p| table_refs(p)).map(|r| r.id).collect();
    out.retain(|id| !kept.contains(id));
    out
}

// ---------- stored tables ----------

/// Shortest and longest cycle an imported table keeps.
pub const MIN_CYCLE: usize = 32;
pub const MAX_CYCLE: usize = 9999;

/// Frames x cycle samples of a stored table. Sized tables load through the engine's sized
/// hand-over; the others are the 16 x 1024 tables older stores hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableShape {
    pub frames: usize,
    pub cycle: usize,
    pub sized: bool,
}

impl TableShape {
    pub const LEGACY: TableShape = TableShape {
        frames: WT_FRAMES,
        cycle: WT_SIZE,
        sized: false,
    };

    pub fn valid(&self) -> bool {
        if self.sized {
            (1..=WT_MAX_FRAMES).contains(&self.frames) && (MIN_CYCLE..=MAX_CYCLE).contains(&self.cycle)
        } else {
            *self == Self::LEGACY
        }
    }

    pub fn samples(&self) -> usize {
        self.frames * self.cycle
    }
}

/// Key of a table's content: equal for tables that store the same samples at the same shape, so
/// a table already in the library is reused instead of stored twice.
pub fn table_key(pcm: &[f32], shape: TableShape) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |b: u8| {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    };
    let head = (shape.frames as u32)
        .to_le_bytes()
        .into_iter()
        .chain((shape.cycle as u32).to_le_bytes());
    head.for_each(&mut eat);
    for &x in pcm {
        quantize(x).to_le_bytes().into_iter().for_each(&mut eat);
    }
    format!(
        "{}x{}{}-{:016x}",
        shape.frames,
        shape.cycle,
        if shape.sized { "" } else { "L" },
        h
    )
}

// ---------- self-contained patch files ----------

/// A table a patch file carries for oscillator `osc`.
#[derive(Clone, Debug, PartialEq)]
pub struct Carried {
    pub osc: usize,
    pub shape: TableShape,
    /// The table's `WT_MORPH_*`.
    pub morph: u32,
    pub name: String,
    pub pcm: Vec<f32>,
}

impl Carried {
    fn valid(&self) -> bool {
        self.osc < OSCS && self.shape.valid() && self.pcm.len() == self.shape.samples()
    }
}

/// A patch file split from the tables it carries.
#[derive(Debug, Default, PartialEq)]
pub struct Split {
    /// The file without its tables, as an older reader expects it.
    pub file: String,
    pub tables: Vec<Carried>,
    /// Entries left out: damaged, of a shape no table has, or a second one for an oscillator.
    pub skipped: usize,
}

fn is_member(item: &str, key: &str) -> bool {
    item.strip_prefix('"')
        .and_then(|r| r.strip_prefix(key))
        .and_then(|r| r.strip_prefix('"'))
        .is_some_and(|r| r.trim_start().starts_with(':'))
}

fn rebuild(src: &str, mut each: impl FnMut(&str) -> Option<String>) -> String {
    let parts: Vec<String> = items(src).into_iter().filter_map(&mut each).collect();
    format!("{{\n  {}\n}}", parts.join(",\n  "))
}

fn number(obj: &str, key: &str) -> Option<f64> {
    match json::object_member(obj, key) {
        Ok(Member::Other(s)) => s.parse::<f64>().ok(),
        _ => None,
    }
}

fn count(obj: &str, key: &str) -> Option<usize> {
    let v = number(obj, key)?;
    let n = v as usize;
    (v >= 0.0 && n as f64 == v).then_some(n)
}

fn parse_carried(obj: &str) -> Option<Carried> {
    let flag = |key: &str, default: bool| match json::object_member(obj, key) {
        Ok(Member::Other(s)) => s == "true",
        _ => default,
    };
    let shape = TableShape {
        frames: count(obj, "frames")?,
        cycle: count(obj, "cycle")?,
        sized: flag("sized", true),
    };
    let osc = count(obj, "osc")?;
    let name = match json::object_member(obj, "name") {
        Ok(Member::Str(s)) => s,
        _ => String::new(),
    };
    let bytes = match json::object_member(obj, "d") {
        Ok(Member::Str(s)) => base64_bytes(&s)?,
        _ => return None,
    };
    if !shape.valid() || bytes.len() != shape.samples() * 2 {
        return None;
    }
    let pcm = bytes
        .chunks_exact(2)
        .map(|b| (f64::from(i16::from_le_bytes([b[0], b[1]])) / 32767.0) as f32)
        .collect();
    let c = Carried {
        osc,
        shape,
        morph: count(obj, "morph")
            .map(|m| m as u32)
            .filter(|&m| m < WT_MORPHS)
            .unwrap_or(WT_MORPH_NONE),
        name,
        pcm,
    };
    c.valid().then_some(c)
}

/// The tables a patch file carries, and the file without them. A file with a `tables` member
/// refers only to what it carries: its other references, ids of the device that wrote it, are
/// cleared so they cannot pick an unrelated table here. Older files without the member keep
/// theirs (written on this device, they still name its tables). Text that is not a patch file in
/// the JSON wrapper comes back as it is, with no tables.
pub fn bundle_split(text: &str) -> Split {
    let (mut out, carries) = split_raw(text);
    if carries {
        let stray: Vec<TableRef> = table_refs(&out.file)
            .into_iter()
            .filter(|r| !out.tables.iter().any(|t| t.osc == r.osc))
            .map(|r| TableRef { osc: r.osc, id: 0 })
            .collect();
        if !stray.is_empty() {
            if let Some(file) = relink(&out.file, &stray) {
                out.file = file;
            }
        }
    }
    out
}

/// The split, and whether the file had a `tables` member.
fn split_raw(text: &str) -> (Split, bool) {
    let src = text.trim();
    let member = match patch_file::parse(text).filter(|f| f.wrapped) {
        Some(_) => json::object_member(src, "tables").ok(),
        None => None,
    };
    let plain = || rebuild(src, |it| (!is_member(it, "tables")).then(|| it.into()));
    let list = match member {
        Some(Member::Other(list)) => list,
        Some(Member::Str(_)) => {
            let out = Split {
                file: plain(),
                tables: Vec::new(),
                skipped: 1,
            };
            return (out, true);
        }
        _ => {
            let out = Split {
                file: text.into(),
                ..Split::default()
            };
            return (out, false);
        }
    };
    let mut out = Split {
        file: plain(),
        ..Split::default()
    };
    if !list.starts_with('[') {
        out.skipped = 1;
        return (out, true);
    }
    for item in items(&list) {
        match parse_carried(item) {
            Some(c) if !out.tables.iter().any(|t| t.osc == c.osc) => out.tables.push(c),
            _ => out.skipped += 1,
        }
    }
    (out, true)
}

/// The patch file with `tables` in it (any it carried before replaced); `None` when the text is
/// not a patch file in the JSON wrapper. Tables of no valid shape are left out.
pub fn bundle_write(text: &str, tables: &[Carried]) -> Option<String> {
    patch_file::parse(text).filter(|f| f.wrapped)?;
    let plain = split_raw(text).0.file;
    let keep: Vec<&Carried> = tables.iter().filter(|t| t.valid()).collect();
    if keep.is_empty() {
        return Some(plain);
    }
    let body = plain.trim_end();
    let body = body[..body.len() - 1].trim_end();
    let bytes: usize = keep.iter().map(|t| t.pcm.len() * 8 / 3 + 160).sum();
    let mut out = String::with_capacity(body.len() + bytes + 32);
    out.push_str(body);
    out.push_str(",\n  \"tables\": [");
    for (i, t) in keep.iter().enumerate() {
        out.push_str(if i == 0 { "\n    " } else { ",\n    " });
        let _ = write!(
            out,
            "{{\"osc\":{},\"frames\":{},\"cycle\":{},\"sized\":{},\"morph\":{},\"name\":",
            t.osc, t.shape.frames, t.shape.cycle, t.shape.sized, t.morph
        );
        json::push_str(&mut out, &t.name);
        out.push_str(",\"d\":\"");
        push_base64(&mut out, t.pcm.iter().flat_map(|&x| quantize(x).to_le_bytes()));
        out.push_str("\"}");
    }
    out.push_str("\n  ]\n}");
    Some(out)
}

/// Bare patch text or a patch file with `refs` written into its patch; `None` for other text.
pub fn relink(text: &str, refs: &[TableRef]) -> Option<String> {
    if is_patch_text(text) {
        return Some(with_table_refs(text, refs));
    }
    let file = patch_file::parse(text)?;
    let mut patch = String::new();
    json::push_str(&mut patch, &with_table_refs(&file.patch, refs));
    Some(rebuild(text.trim(), |it| {
        Some(if is_member(it, "patch") {
            format!("\"patch\": {patch}")
        } else {
            it.into()
        })
    }))
}

// ---------- moving out of browser storage ----------

/// Layout version of the device store; a store without one predates it.
pub const STORE_VERSION: u32 = 1;
/// The user preset list.
pub const STEP_PRESETS: u32 = 1;
/// Tables older imports kept next to the presets, by preset name.
pub const STEP_TABLES: u32 = 2;
/// The harmonics of the user wavetable bank.
pub const STEP_USER_TABLE: u32 = 4;
/// Write `STORE_VERSION` once the moves are verified.
pub const STEP_MARK: u32 = 8;

/// The steps for a store at version `found` with the browser-storage entries `local` (STEP_*
/// bits of the ones present). Every entry still in browser storage moves, also after the first
/// move (a later session that could not reach device storage kept saving there). Moved tables
/// change the presets that refer to them, so the list is written with them.
pub fn migration_steps(found: u32, local: u32) -> u32 {
    let mut steps = local & (STEP_PRESETS | STEP_TABLES | STEP_USER_TABLE);
    if steps & STEP_TABLES != 0 {
        steps |= STEP_PRESETS;
    }
    if found < STORE_VERSION {
        steps |= STEP_MARK;
    }
    steps
}

/// The device list with every browser-storage preset put in it; a browser-storage preset
/// replaces a device one of the same name (it was saved later, when device storage failed).
pub fn merge_presets(device: &str, local: &str) -> Vec<UserPreset> {
    let mut list = user_presets::parse(device);
    for p in user_presets::parse(local) {
        user_presets::put(&mut list, p);
    }
    list
}

/// Whether text read back from the device holds exactly the list that was written.
pub fn same_presets(written: &str, read_back: &str) -> bool {
    user_presets::parse(written) == user_presets::parse(read_back)
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use alloc::string::ToString;
    use alloc::vec;

    const PATCH: &str = "BSP8\n0=0.5\n102=9\n2210=900004\n122=10\n2222=900005\n142=3\n2234=900006\n";

    fn table(shape: TableShape, seed: f32) -> Vec<f32> {
        (0..shape.samples())
            .map(|i| ((i as f32) * 0.013 + seed).sin() * 0.8)
            .collect()
    }

    fn sized(frames: usize) -> TableShape {
        TableShape {
            frames,
            cycle: 2048,
            sized: true,
        }
    }

    fn file(patch: &str) -> String {
        patch_file::write("P", 0, &[182], patch)
    }

    #[test]
    fn a_reference_is_the_pack_wavetable_item_of_an_oscillator_on_its_own_pack_bank() {
        let refs = table_refs(PATCH);
        assert_eq!(
            refs,
            [TableRef { osc: 0, id: 900_004 }, TableRef { osc: 1, id: 900_005 }]
        );
        assert_eq!(table_refs(&file(PATCH)), refs);
        assert!(table_refs("BSP8\n102=9\n2210=4021\n").is_empty());
        assert!(table_refs("BSP8\n102=9\n2210=950001\n").is_empty());
        assert!(table_refs("not a patch\n102=9\n2210=900001\n").is_empty());
    }

    #[test]
    fn writing_references_replaces_the_lines_and_adds_missing_ones() {
        let out = with_table_refs(
            "BSP8\n0=0.5\n102=0\n2210=0\nL0=x\n",
            &[TableRef { osc: 0, id: 900_010 }, TableRef { osc: 2, id: 900_011 }],
        );
        assert_eq!(out, "BSP8\n0=0.5\n102=9\n2210=900010\nL0=x\n142=11\n2234=900011\n");
        assert_eq!(
            table_refs(&out),
            [TableRef { osc: 0, id: 900_010 }, TableRef { osc: 2, id: 900_011 }]
        );
        assert_eq!(
            with_table_refs("BSP8\n0=1\n", &[TableRef { osc: 5, id: 900_000 }]),
            "BSP8\n0=1\n"
        );
    }

    #[test]
    fn deleting_a_preset_frees_only_the_tables_nothing_else_plays() {
        let other = "BSP8\n122=10\n2222=900005\n";
        assert_eq!(orphans(PATCH, &[other]), [900_004]);
        assert_eq!(
            orphans(PATCH, &[other, "BSP8\n102=9\n2210=900004\n"]),
            Vec::<u32>::new()
        );
        assert!(orphans("BSP8\n0=1\n", &[]).is_empty());
    }

    #[test]
    fn a_table_key_follows_content_and_shape() {
        let a = table(sized(4), 0.0);
        let mut b = a.clone();
        assert_eq!(table_key(&a, sized(4)), table_key(&b, sized(4)));
        b[5000] += 0.01;
        assert_ne!(table_key(&a, sized(4)), table_key(&b, sized(4)));
        let wide = TableShape {
            frames: 2,
            cycle: 4096,
            sized: true,
        };
        assert_ne!(table_key(&a, sized(4)), table_key(&a, wide));
        assert!(table_key(&a, sized(4)).starts_with("4x2048-"));
        let legacy = table(TableShape::LEGACY, 1.0);
        assert!(table_key(&legacy, TableShape::LEGACY).starts_with("16x1024L-"));
    }

    #[test]
    fn table_shapes_are_sized_up_to_256_frames_or_the_older_16_by_1024() {
        assert!(sized(1).valid() && sized(256).valid());
        assert!(!sized(0).valid() && !sized(257).valid());
        assert!(TableShape::LEGACY.valid());
        let odd = TableShape {
            frames: 8,
            cycle: 1024,
            sized: false,
        };
        assert!(!odd.valid());
        let short = TableShape {
            frames: 2,
            cycle: 16,
            sized: true,
        };
        assert!(!short.valid());
    }

    #[test]
    fn an_exported_file_carries_its_tables_and_splits_back_into_the_plain_file() {
        let plain = file(PATCH);
        let a = Carried {
            osc: 0,
            shape: sized(3),
            morph: 2,
            name: "Growl \"A\"".to_string(),
            pcm: table(sized(3), 0.0),
        };
        let b = Carried {
            osc: 1,
            shape: TableShape::LEGACY,
            morph: 0,
            name: String::new(),
            pcm: table(TableShape::LEGACY, 2.0),
        };
        let text = bundle_write(&plain, &[a.clone(), b.clone()]).unwrap();
        assert!(text.contains("\"tables\": ["), "{}", &text[..300]);
        let back = patch_file::parse(&text).unwrap();
        assert_eq!(back.patch, PATCH);
        assert_eq!(back.locks, Some(vec![182]));
        let split = bundle_split(&text);
        assert_eq!(split.skipped, 0);
        assert_eq!(patch_file::parse(&split.file), patch_file::parse(&plain));
        assert!(!split.file.contains("tables"));
        assert_eq!(split.tables.len(), 2);
        for (src, got) in [(&a, &split.tables[0]), (&b, &split.tables[1])] {
            assert_eq!(
                (got.osc, got.shape, got.morph, &got.name),
                (src.osc, src.shape, src.morph, &src.name)
            );
            // int16 storage: every sample within half a step
            let near = |(x, y): (&f32, &f32)| (x - y).abs() <= 0.5 / 32767.0 + 1e-6;
            assert!(src.pcm.iter().zip(&got.pcm).all(near));
        }
        assert_eq!(bundle_write(&split.file, &split.tables).unwrap(), text);
        for older in ["\"interp\":false", "\"morph\":9"] {
            let split = bundle_split(&text.replace("\"morph\":2", older));
            assert_eq!(split.tables.len(), 2, "{older}");
            assert_eq!(split.tables[0].morph, 0, "{older}");
        }
    }

    #[test]
    fn an_older_file_without_tables_splits_into_itself() {
        let plain = file(PATCH);
        assert_eq!(
            bundle_split(&plain),
            Split {
                file: plain.clone(),
                tables: Vec::new(),
                skipped: 0
            }
        );
        assert_eq!(bundle_split(PATCH).file, PATCH);
        assert_eq!(bundle_split("nonsense").file, "nonsense");
        assert_eq!(bundle_write(PATCH, &[]), None);
        assert_eq!(bundle_write(&plain, &[]).unwrap(), plain);
    }

    #[test]
    fn damaged_or_repeated_carried_tables_are_skipped_and_counted() {
        let good = Carried {
            osc: 2,
            shape: sized(1),
            morph: 0,
            name: "x".to_string(),
            pcm: table(sized(1), 0.0),
        };
        let mut text = bundle_write(&file(PATCH), &[good.clone()]).unwrap();
        let close = text.rfind(']').unwrap();
        let from = text.find("{\"osc\":2").unwrap();
        let to = text[..close].rfind('}').unwrap() + 1;
        let entry = text[from..to].to_string();
        let short = entry.replace("\"frames\":1", "\"frames\":2");
        let bad = entry.replace("\"d\":\"", "\"d\":\"*");
        let other = entry.replace("\"osc\":2", "\"osc\":7");
        text.insert_str(close, &format!(",{entry},{short},{bad},{other},1"));
        let split = bundle_split(&text);
        assert_eq!(split.tables.len(), 1);
        let got = &split.tables[0];
        assert_eq!(
            (got.osc, got.shape, got.morph, &got.name),
            (good.osc, good.shape, good.morph, &good.name)
        );
        let near = |(x, y): (&f32, &f32)| (x - y).abs() <= 0.5 / 32767.0 + 1e-6;
        assert_eq!(got.pcm.len(), good.pcm.len());
        assert!(
            good.pcm.iter().zip(&got.pcm).all(near),
            "int16 storage: every sample within half a step"
        );
        assert_eq!(split.skipped, 5);
        let not_a_list = file(PATCH).replace("\"patch\"", "\"tables\": 3,\n  \"patch\"");
        let split = bundle_split(&not_a_list);
        assert_eq!((split.tables.len(), split.skipped), (0, 1));
        let patch = patch_file::parse(&split.file).unwrap().patch;
        assert!(
            patch.starts_with("BSP8\n0=0.5\n102=9\n2210=0\n122=10\n2222=0\n"),
            "{patch}"
        );
        assert!(table_refs(&patch).is_empty());
    }

    #[test]
    fn a_file_that_carries_tables_refers_only_to_what_it_carries() {
        let one = Carried {
            osc: 1,
            shape: sized(2),
            morph: 0,
            name: String::new(),
            pcm: table(sized(2), 0.5),
        };
        let text = bundle_write(&file(PATCH), &[one]).unwrap();
        let split = bundle_split(&text);
        assert_eq!(split.tables.len(), 1);
        // osc A named a table of the device that wrote the file; osc B's is carried and relinked on import
        assert_eq!(table_refs(&split.file), [TableRef { osc: 1, id: 900_005 }]);
        let f = patch_file::parse(&split.file).unwrap();
        assert_eq!(f.locks, Some(vec![182]));
    }

    #[test]
    fn relinking_points_a_patch_file_at_the_tables_stored_on_this_device() {
        let refs = [TableRef { osc: 1, id: 900_100 }];
        let text = relink(&file(PATCH), &refs).unwrap();
        let f = patch_file::parse(&text).unwrap();
        assert_eq!(f.locks, Some(vec![182]));
        assert_eq!(f.preset_index, Some(0));
        assert!(text.contains("\"name\": \"P\""), "{text}");
        assert_eq!(
            table_refs(&f.patch),
            [TableRef { osc: 0, id: 900_004 }, TableRef { osc: 1, id: 900_100 }]
        );
        assert_eq!(table_refs(&relink(PATCH, &refs).unwrap())[1].id, 900_100);
        assert_eq!(relink("nonsense", &refs), None);
    }

    #[test]
    fn every_entry_still_in_browser_storage_moves_and_the_version_is_written_once() {
        assert_eq!(migration_steps(0, 0), STEP_MARK);
        assert_eq!(
            migration_steps(0, STEP_PRESETS | STEP_USER_TABLE),
            STEP_PRESETS | STEP_USER_TABLE | STEP_MARK
        );
        assert_eq!(migration_steps(0, STEP_TABLES), STEP_TABLES | STEP_PRESETS | STEP_MARK);
        assert_eq!(migration_steps(STORE_VERSION, 0), 0);
        assert_eq!(migration_steps(STORE_VERSION, STEP_PRESETS), STEP_PRESETS);
        assert_eq!(
            migration_steps(STORE_VERSION + 1, 16 | STEP_USER_TABLE),
            STEP_USER_TABLE
        );
    }

    #[test]
    fn merging_keeps_every_device_preset_and_puts_each_browser_one_over_it() {
        let device = r#"[{"name":"A","patch":"a1"},{"name":"B","patch":"b1"}]"#;
        let local = r#"[{"name":"B","patch":"b2","category":"Bass"},{"name":"C","patch":"c"}]"#;
        let list = merge_presets(device, local);
        let text = user_presets::write(&list);
        assert_eq!(
            text,
            r#"[{"name":"A","patch":"a1"},{"name":"B","patch":"b2","category":"Bass"},{"name":"C","patch":"c"}]"#
        );
        assert_eq!(user_presets::write(&merge_presets("", local)), local);
        assert!(same_presets(&text, &format!(" {text}\n")));
        assert!(!same_presets(&text, &text[..text.len() - 1]));
        assert!(!same_presets(&text, ""));
        assert!(same_presets("[]", ""));
    }
}
