//! Imported assets a patch uses beyond its parameters: the tuning table, the noise sample, the
//! oscillator wavetable slots, multisample instruments and (for modules that add them) impulse
//! responses. Small assets travel inside the patch; large ones by a content hash and a name, which the
//! host resolves from the device store when the patch loads. An asset the store does not have leaves
//! a fallback playing and stays listed as missing, by name, until it arrives.
//!
//! The pair a module needs to put an asset in a patch and get it back:
//! - `reference_asset(kind, name, hash, data)`: the patch line value; embedded when the kind allows it
//!   and `data` fits `EMBED_MAX_BYTES`, else a reference by hash and name.
//! - `resolve_asset(value)`: that value read back (`None` when the slot is empty or unreadable).
//!
//! In the patch text each asset is one line `A<slot>=<value>` (an empty value clears the slot); a patch
//! without a slot's line leaves that slot as it was (tuning, noise, wavetables) or clears it
//! (instruments), which is how every patch written before these lines behaved. Only assets the sound
//! uses are named: the tuning when one is set, the noise sample with the NOISE Sample type, a
//! wavetable slot an oscillator in Wavetable mode reads, every loaded instrument.

use crate::BassSynthEngine;

/// Largest asset embedded in a patch: 16 KiB of samples (4096 float values), so a patch with every
/// embeddable asset stays small enough for the device's preset list. The tuning table (512 bytes)
/// always fits; a noise sample fits up to 4096 frames mono or 2048 stereo; a wavetable (16 x 1024
/// floats) never does.
pub const EMBED_MAX_BYTES: usize = 16 * 1024;
/// Longest name kept.
pub const NAME_MAX: usize = 96;
/// Patch text line prefix.
pub const LINE_PREFIX: char = 'A';

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssetKind {
    Tuning,
    Noise,
    Wavetable,
    /// Multisample instrument: referenced only, never embedded.
    Instrument,
    /// Impulse response for a convolution module.
    Impulse,
}

impl AssetKind {
    pub const ALL: [AssetKind; 5] = [
        AssetKind::Tuning,
        AssetKind::Noise,
        AssetKind::Wavetable,
        AssetKind::Instrument,
        AssetKind::Impulse,
    ];

    pub fn tag(self) -> &'static str {
        match self {
            AssetKind::Tuning => "tuning",
            AssetKind::Noise => "noise",
            AssetKind::Wavetable => "wavetable",
            AssetKind::Instrument => "instrument",
            AssetKind::Impulse => "impulse",
        }
    }

    pub fn from_tag(tag: &str) -> Option<AssetKind> {
        AssetKind::ALL.into_iter().find(|k| k.tag() == tag)
    }

    pub fn embeddable(self) -> bool {
        self != AssetKind::Instrument
    }
}

/// Which asset: its kind, the name people know it by and the hash the store finds it by.
#[derive(Clone, Debug, PartialEq)]
pub struct AssetRef {
    pub kind: AssetKind,
    pub name: String,
    pub hash: u64,
}

/// Asset content: interleaved frames of `channels` at `rate` (0 when the asset has no rate).
#[derive(Clone, Debug, PartialEq)]
pub struct AssetData {
    pub channels: u32,
    pub rate: f32,
    pub data: Vec<f32>,
}

/// An asset as a patch line carries it.
#[derive(Clone, Debug, PartialEq)]
pub struct PatchAsset {
    pub r: AssetRef,
    pub embedded: Option<AssetData>,
}

/// FNV-1a 64 over the little-endian bytes of the values: the identity of an asset's content. The
/// importer computes it over the same floats it stores, so the store and a patch agree.
pub fn content_hash(data: &[f32]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for v in data {
        for b in v.to_le_bytes() {
            h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3);
        }
    }
    h
}

/// Whether `data` would be embedded for `kind`.
pub fn fits_embedded(kind: AssetKind, values: usize) -> bool {
    kind.embeddable() && values.saturating_mul(4) <= EMBED_MAX_BYTES
}

/// The patch line value for an asset: `kind|hash|name|channels|rate|payload`, the payload being the
/// embedded floats (base64 of their little-endian bytes, so they come back bit-exact) or `-` for a
/// reference.
pub fn reference_asset(kind: AssetKind, name: &str, hash: u64, data: Option<&AssetData>) -> String {
    let mut out = String::new();
    out.push_str(kind.tag());
    out.push('|');
    out.push_str(&format!("{hash:016x}|"));
    escape_into(name, &mut out);
    match data.filter(|d| fits_embedded(kind, d.data.len())) {
        Some(d) => {
            out.push_str(&format!("|{}|{}|", d.channels, d.rate));
            let mut bytes = Vec::with_capacity(d.data.len() * 4);
            for v in &d.data {
                bytes.extend_from_slice(&v.to_le_bytes());
            }
            base64_into(&bytes, &mut out);
        }
        None => out.push_str("|0|0|-"),
    }
    out
}

/// A patch line value read back; `None` for an empty slot or a value that is not an asset.
pub fn resolve_asset(value: &str) -> Option<PatchAsset> {
    let mut f = value.trim().splitn(6, '|');
    let kind = AssetKind::from_tag(f.next()?)?;
    let hash = u64::from_str_radix(f.next()?, 16).ok()?;
    let name = unescape(f.next()?);
    let channels = f.next()?.parse::<u32>().ok()?;
    let rate = f.next()?.parse::<f32>().ok().filter(|r| r.is_finite())?;
    let payload = f.next()?;
    let embedded = if payload == "-" {
        None
    } else {
        let bytes = base64_decode(payload)?;
        if bytes.len() % 4 != 0 || bytes.len() > EMBED_MAX_BYTES || channels == 0 {
            return None;
        }
        let data = bytes
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect();
        Some(AssetData { channels, rate, data })
    };
    Some(PatchAsset {
        r: AssetRef { kind, name, hash },
        embedded,
    })
}

fn escape_into(name: &str, out: &mut String) {
    for c in name.chars().take(NAME_MAX) {
        match c {
            '%' => out.push_str("%25"),
            '|' => out.push_str("%7C"),
            '\n' => out.push_str("%0A"),
            '\r' => out.push_str("%0D"),
            c => out.push(c),
        }
    }
}

fn unescape(s: &str) -> String {
    s.replace("%7C", "|")
        .replace("%0A", "\n")
        .replace("%0D", "\r")
        .replace("%25", "%")
        .chars()
        .take(NAME_MAX)
        .collect()
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub(crate) fn base64_into(b: &[u8], out: &mut String) {
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                out.push(B64[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
}

pub(crate) fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let s = s.trim_end_matches('=').as_bytes();
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for &c in s {
        let v = B64.iter().position(|&x| x == c)? as u32;
        acc = acc << 6 | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// Whether the asset in a slot is here, or only named by a patch that could not find it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssetState {
    Loaded,
    Missing,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AssetEntry {
    pub slot: String,
    pub r: AssetRef,
    pub state: AssetState,
}

/// What each slot holds, as a patch will name it.
#[derive(Clone, Debug, Default)]
pub struct AssetTable {
    entries: Vec<AssetEntry>,
}

impl AssetTable {
    pub fn get(&self, slot: &str) -> Option<&AssetEntry> {
        self.entries.iter().find(|e| e.slot == slot)
    }

    /// Records the asset now in `slot` (its name kept when the same content is loaded again unnamed).
    pub fn loaded(&mut self, slot: &str, kind: AssetKind, hash: u64, name: Option<&str>) {
        let keep = self
            .get(slot)
            .filter(|e| e.r.hash == hash && e.r.kind == kind)
            .map(|e| e.r.name.clone());
        let name = name
            .map(|n| n.chars().take(NAME_MAX).collect())
            .or(keep)
            .unwrap_or_else(|| default_name(kind));
        self.put(AssetEntry {
            slot: slot.to_string(),
            r: AssetRef { kind, name, hash },
            state: AssetState::Loaded,
        });
    }

    pub fn missing(&mut self, slot: &str, r: AssetRef) {
        self.put(AssetEntry {
            slot: slot.to_string(),
            r,
            state: AssetState::Missing,
        });
    }

    pub fn set_name(&mut self, slot: &str, name: &str) {
        if let Some(e) = self.entries.iter_mut().find(|e| e.slot == slot) {
            e.r.name = name.chars().take(NAME_MAX).collect();
        }
    }

    pub fn clear(&mut self, slot: &str) {
        self.entries.retain(|e| e.slot != slot);
    }

    fn put(&mut self, e: AssetEntry) {
        match self.entries.iter_mut().find(|x| x.slot == e.slot) {
            Some(x) => *x = e,
            None => self.entries.push(e),
        }
    }

    pub fn entries(&self) -> &[AssetEntry] {
        &self.entries
    }

    /// One line per slot: `slot \t kind \t hash \t state \t name`, state `loaded` or `missing`.
    pub fn report(&self) -> String {
        let mut s = String::new();
        for e in &self.entries {
            let state = match e.state {
                AssetState::Loaded => "loaded",
                AssetState::Missing => "missing",
            };
            s.push_str(&format!(
                "{}\t{}\t{:016x}\t{}\t{}\n",
                e.slot,
                e.r.kind.tag(),
                e.r.hash,
                state,
                e.r.name.replace(['\t', '\n', '\r'], " ")
            ));
        }
        s
    }
}

fn default_name(kind: AssetKind) -> String {
    match kind {
        AssetKind::Tuning => "Tuning",
        AssetKind::Noise => "Noise sample",
        AssetKind::Wavetable => "Wavetable",
        AssetKind::Instrument => "Instrument",
        AssetKind::Impulse => "Impulse response",
    }
    .to_string()
}

pub const SLOT_TUNING: &str = "tun";
pub const SLOT_NOISE: &str = "noise";

/// Slot of wavetable slot `s` (0 User, 1..3 the OSC A / B / C content tables).
pub fn wavetable_slot(s: usize) -> String {
    format!("wt{s}")
}

/// Slot of the instrument of oscillator `o`.
pub fn instrument_slot(o: usize) -> String {
    format!("ms{o}")
}

/// A saw in every frame: what a wavetable slot plays when the table a patch names is missing.
fn fallback_table() -> Vec<f32> {
    use crate::wavetable::{WT_FRAMES, WT_SIZE};
    let cycle: Vec<f32> = (0..WT_SIZE).map(|i| 1.0 - 2.0 * i as f32 / WT_SIZE as f32).collect();
    cycle.repeat(WT_FRAMES)
}

impl BassSynthEngine {
    /// Tuning offsets with the name the page shows; fewer than 128 values clear it.
    pub fn set_tuning_named(&mut self, offsets: &[f32], name: Option<&str>) {
        self.tuning.set(offsets);
        if self.tuning.is_on() {
            let hash = content_hash(self.tuning.offsets());
            self.assets.loaded(SLOT_TUNING, AssetKind::Tuning, hash, name);
        } else {
            self.assets.clear(SLOT_TUNING);
        }
    }

    /// The noise sample (see `load_noise_sample`), recorded for patches by its content hash.
    pub fn load_noise_asset(&mut self, left: &[f32], right: &[f32], rate: f32) {
        self.load_noise_sample(left, right, rate);
        let d = self.noise_data();
        self.assets
            .loaded(SLOT_NOISE, AssetKind::Noise, content_hash(&d.data), None);
    }

    /// Wavetable slot `slot` from 16 x 1024 samples, recorded for patches by its content hash.
    pub fn load_wavetable_asset(&mut self, slot: usize, data: &[f32]) {
        let n = crate::wavetable::WT_FRAMES * crate::wavetable::WT_SIZE;
        if data.len() < n {
            return;
        }
        let slot = slot.min(crate::wavetable::NUM_WT_USER_SLOTS - 1);
        self.load_user_wavetable_slot(slot, data);
        let s = wavetable_slot(slot);
        self.assets
            .loaded(&s, AssetKind::Wavetable, content_hash(&data[..n]), None);
    }

    /// The noise sample interleaved (empty when there is none).
    fn noise_data(&self) -> AssetData {
        let n = &self.noise_sample;
        let stereo = n.right.len() == n.left.len() && !n.right.is_empty();
        let data = if stereo {
            n.left.iter().zip(&n.right).flat_map(|(l, r)| [*l, *r]).collect()
        } else {
            n.left.clone()
        };
        AssetData {
            channels: if stereo { 2 } else { 1 },
            rate: n.rate,
            data,
        }
    }

    /// Patch lines for every asset slot (see the module notes).
    pub(crate) fn write_asset_lines(&self, out: &mut String) {
        use std::fmt::Write;
        // A patch saved in equal temperament names no tuning and leaves the device's tuning alone,
        // as factory presets and patches from before asset lines do
        if self.tuning.is_on() {
            let name = self.assets.get(SLOT_TUNING).map_or("Tuning", |e| e.r.name.as_str());
            let data = AssetData {
                channels: 1,
                rate: 0.0,
                data: self.tuning.offsets().to_vec(),
            };
            let tun = reference_asset(AssetKind::Tuning, name, content_hash(&data.data), Some(&data));
            let _ = writeln!(out, "{LINE_PREFIX}{SLOT_TUNING}={tun}");
        }
        for e in self.assets.entries() {
            if !self.asset_in_use(&e.slot, e.r.kind) {
                continue;
            }
            let value = match (e.r.kind, e.state) {
                (AssetKind::Tuning, _) => continue,
                (AssetKind::Noise, AssetState::Loaded) if !self.noise_sample.is_empty() => {
                    let frames = self.noise_sample.left.len() * if self.noise_sample.right.is_empty() { 1 } else { 2 };
                    if fits_embedded(AssetKind::Noise, frames) {
                        reference_asset(e.r.kind, &e.r.name, e.r.hash, Some(&self.noise_data()))
                    } else {
                        reference_asset(e.r.kind, &e.r.name, e.r.hash, None)
                    }
                }
                _ => reference_asset(e.r.kind, &e.r.name, e.r.hash, None),
            };
            let _ = writeln!(out, "{LINE_PREFIX}{}={}", e.slot, value);
        }
        for o in 0..crate::multisample::SLOTS {
            let s = instrument_slot(o);
            if self.assets.get(&s).is_none() {
                let _ = writeln!(out, "{LINE_PREFIX}{s}=");
            }
        }
    }

    /// Whether the sound plays the asset in `slot`: the noise sample with the NOISE Sample type, a
    /// wavetable slot when an oscillator in Wavetable mode reads its bank. A patch names only those.
    fn asset_in_use(&self, slot: &str, kind: AssetKind) -> bool {
        match kind {
            AssetKind::Noise => self.params.noise_params.kind == crate::osc::NoiseType::Sample,
            AssetKind::Wavetable => slot
                .strip_prefix("wt")
                .and_then(|n| n.parse::<usize>().ok())
                .is_some_and(|s| {
                    self.params.osc_params.iter().any(|o| {
                        o.mode == crate::osc::OscMode::Wavetable && o.bank == crate::wavetable::NUM_WT_BANKS + s
                    })
                }),
            _ => true,
        }
    }

    /// Applies a patch's asset lines (`(slot, value)`), after its parameters. Embedded assets load
    /// here; a reference to content already in the slot keeps it; any other reference puts the slot's
    /// fallback in place and lists the asset as missing for the host to resolve.
    pub(crate) fn apply_asset_lines(&mut self, lines: &[(String, String)]) {
        for o in 0..crate::multisample::SLOTS {
            let s = instrument_slot(o);
            if !lines.iter().any(|(k, _)| *k == s) {
                self.clear_instrument(o);
            }
        }
        for (slot, value) in lines {
            let Some(pa) = resolve_asset(value) else {
                if slot == SLOT_TUNING {
                    self.set_tuning_named(&[], None);
                } else if let Some(o) = slot.strip_prefix("ms").and_then(|n| n.parse::<usize>().ok()) {
                    self.clear_instrument(o);
                }
                continue;
            };
            if let Some(d) = &pa.embedded {
                self.apply_embedded(slot, &pa.r, d);
                continue;
            }
            let held = self
                .assets
                .get(slot)
                .is_some_and(|e| e.state == AssetState::Loaded && e.r.hash == pa.r.hash && e.r.kind == pa.r.kind);
            if held {
                self.assets.set_name(slot, &pa.r.name);
                continue;
            }
            self.apply_fallback(slot, pa.r.kind);
            self.assets.missing(slot, pa.r);
        }
    }

    fn apply_embedded(&mut self, slot: &str, r: &AssetRef, d: &AssetData) {
        match r.kind {
            AssetKind::Tuning if slot == SLOT_TUNING => self.set_tuning_named(&d.data, Some(&r.name)),
            AssetKind::Noise if slot == SLOT_NOISE => {
                let (l, rr): (Vec<f32>, Vec<f32>) = if d.channels == 2 {
                    d.data.chunks_exact(2).map(|c| (c[0], c[1])).unzip()
                } else {
                    (d.data.clone(), Vec::new())
                };
                self.load_noise_asset(&l, &rr, d.rate);
                self.assets.set_name(SLOT_NOISE, &r.name);
            }
            // Other kinds are never embedded by this engine; a module that embeds its own applies it
            _ => self.assets.missing(slot, r.clone()),
        }
    }

    /// What a slot plays while the asset a patch names is missing: no noise sample (the Sample type is
    /// silent), a saw in a wavetable slot, the built-in key-zoned banks for an instrument.
    fn apply_fallback(&mut self, slot: &str, kind: AssetKind) {
        match kind {
            AssetKind::Noise => self.noise_sample = crate::osc::NoiseSample::default(),
            AssetKind::Wavetable => {
                if let Some(s) = slot.strip_prefix("wt").and_then(|n| n.parse::<usize>().ok()) {
                    self.load_user_wavetable_slot(s, &fallback_table());
                }
            }
            AssetKind::Instrument => {
                if let Some(o) = slot.strip_prefix("ms").and_then(|n| n.parse::<usize>().ok()) {
                    self.sample_lib.multi.clear(o);
                }
            }
            AssetKind::Tuning => self.tuning.set(&[]),
            AssetKind::Impulse => {}
        }
    }

    fn clear_instrument(&mut self, o: usize) {
        self.sample_lib.multi.clear(o);
        self.assets.clear(&instrument_slot(o));
    }

    /// Clears every instrument (a new sound starts without them).
    pub(crate) fn clear_instruments(&mut self) {
        for o in 0..crate::multisample::SLOTS {
            self.clear_instrument(o);
        }
    }

    /// Names the asset in `slot` (the page calls this right after loading it).
    pub fn name_asset(&mut self, slot: &str, name: &str) {
        self.assets.set_name(slot, name);
    }

    /// `slot \t kind \t hash \t state \t name` lines for every slot (see `AssetTable::report`).
    pub fn asset_report(&self) -> String {
        self.assets.report()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_assets_embed_and_come_back_bit_exact_while_large_ones_are_referenced() {
        let odd = [
            f32::MIN_POSITIVE,
            -0.0,
            1.0e-30,
            0.123_456_79,
            -3.5,
            f32::from_bits(0x3f80_0001),
        ];
        let d = AssetData {
            channels: 1,
            rate: 0.0,
            data: odd.to_vec(),
        };
        let v = reference_asset(AssetKind::Tuning, "Just | 5%\nlimit", 42, Some(&d));
        let back = resolve_asset(&v).unwrap();
        assert_eq!(back.r.name, "Just | 5%\nlimit");
        assert_eq!(back.r.hash, 42);
        let e = back.embedded.unwrap();
        let bits = |x: &[f32]| x.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
        assert_eq!(bits(&e.data[..]), bits(&odd[..]));
        for n in [1, 2, 3, 4, 5] {
            let d = AssetData {
                channels: 1,
                rate: 44_100.0,
                data: (0..n).map(|i| i as f32 * 0.25).collect(),
            };
            let b = resolve_asset(&reference_asset(AssetKind::Noise, "n", 1, Some(&d))).unwrap();
            assert_eq!(b.embedded.unwrap(), d, "{n} values survive the base64 padding");
        }
        let big = AssetData {
            channels: 2,
            rate: 48_000.0,
            data: vec![0.5; EMBED_MAX_BYTES / 4 + 2],
        };
        let r = resolve_asset(&reference_asset(AssetKind::Noise, "Rain", 7, Some(&big))).unwrap();
        assert!(r.embedded.is_none());
        let small = AssetData {
            channels: 1,
            rate: 44_100.0,
            data: vec![0.1; 8],
        };
        let r = resolve_asset(&reference_asset(AssetKind::Instrument, "Piano", 9, Some(&small))).unwrap();
        assert!(r.embedded.is_none(), "instruments are never embedded");
        assert_eq!(resolve_asset(""), None);
        assert_eq!(resolve_asset("sound|zz|x|0|0|-"), None);
        assert_eq!(resolve_asset("noise|1|x|1|0|***"), None);
        assert_ne!(content_hash(&[0.0]), content_hash(&[-0.0]));
    }

    #[test]
    fn a_patch_with_an_embedded_tuning_round_trips_bit_exact() {
        let mut a = BassSynthEngine::new(48_000.0);
        let offsets: Vec<f32> = (0..128).map(|i| ((i * 37) % 101) as f32 / 97.0 - 0.5).collect();
        a.set_tuning_named(&offsets, Some("Odd steps"));
        let text = a.export_patch();
        assert!(
            text.contains("\nAtun=tuning|"),
            "{}",
            &text[text.len().saturating_sub(800)..]
        );
        let mut b = BassSynthEngine::new(48_000.0);
        assert!(b.import_patch(&text));
        let bits = |t: &crate::tuning::Tuning| t.offsets().iter().map(|v| v.to_bits()).collect::<Vec<_>>();
        assert_eq!(bits(&b.tuning), bits(&a.tuning));
        assert_eq!(b.assets.get(SLOT_TUNING).unwrap().r.name, "Odd steps");
        assert_eq!(b.export_patch(), text);
        // a patch saved in equal temperament leaves the tuning; an explicit empty line clears it
        let mut plain = BassSynthEngine::new(48_000.0);
        assert!(!plain.export_patch().contains("\nAtun="));
        assert!(b.import_patch(&plain.export_patch()));
        assert!(b.tuning.is_on());
        assert!(b.import_patch("BSP8\nAtun=\n"));
        assert!(!b.tuning.is_on());
        plain.set_tuning_named(&offsets, None);
        assert_eq!(plain.assets.get(SLOT_TUNING).unwrap().r.name, "Tuning");
    }

    #[test]
    fn a_short_noise_sample_is_embedded_and_a_long_one_referenced() {
        let mut a = BassSynthEngine::new(48_000.0);
        a.set_param(171, crate::osc::NoiseType::Sample as u8 as f32);
        let short: Vec<f32> = (0..1000).map(|i| (i as f32 * 0.01).sin()).collect();
        a.load_noise_asset(&short, &[], 44_100.0);
        a.name_asset(SLOT_NOISE, "Click");
        let mut b = BassSynthEngine::new(48_000.0);
        assert!(b.import_patch(&a.export_patch()));
        assert_eq!(b.noise_sample.left, short);
        assert_eq!(b.noise_sample.rate, 44_100.0);
        assert_eq!(b.assets.get(SLOT_NOISE).unwrap().state, AssetState::Loaded);

        let long = vec![0.25_f32; 50_000];
        a.load_noise_asset(&long, &long, 48_000.0);
        a.name_asset(SLOT_NOISE, "Rain");
        let text = a.export_patch();
        assert!(text.contains("|Rain|0|0|-"));
        assert!(b.import_patch(&text));
        let e = b.assets.get(SLOT_NOISE).unwrap();
        assert_eq!((e.state, e.r.name.as_str()), (AssetState::Missing, "Rain"));
        assert!(
            b.noise_sample.is_empty(),
            "the missing noise leaves the Sample type silent"
        );
        assert!(b.asset_report().contains("noise\tnoise\t"));
        assert!(b.asset_report().contains("\tmissing\tRain\n"));
        // the host finds it in the store and loads it: the same content is the same asset
        b.load_noise_asset(&long, &long, 48_000.0);
        assert_eq!(b.assets.get(SLOT_NOISE).unwrap().state, AssetState::Loaded);
        assert_eq!(b.assets.get(SLOT_NOISE).unwrap().r.name, "Rain");
        // a patch naming what the slot already holds keeps it
        assert!(b.import_patch(&text));
        assert_eq!(b.assets.get(SLOT_NOISE).unwrap().state, AssetState::Loaded);
        assert_eq!(b.noise_sample.left.len(), 50_000);
    }

    #[test]
    fn a_missing_wavetable_plays_a_saw_until_it_is_found() {
        let mut a = BassSynthEngine::new(48_000.0);
        // OSC A plays the content table of slot 1
        a.set_param(102, (crate::wavetable::NUM_WT_BANKS + 1) as f32);
        let table: Vec<f32> = (0..16 * 1024)
            .map(|i| ((i % 1024) as f32 / 512.0 - 1.0).powi(3))
            .collect();
        a.load_wavetable_asset(1, &table);
        a.name_asset("wt1", "Cubed");
        let text = a.export_patch();
        assert!(text.contains("\nAwt1=wavetable|"));
        let mut b = BassSynthEngine::new(48_000.0);
        assert!(b.import_patch(&text));
        assert_eq!(b.assets.get("wt1").unwrap().state, AssetState::Missing);
        assert_eq!(fallback_table()[1], 1.0 - 2.0 / 1024.0);
        assert_eq!(b.export_patch(), text, "the reference survives a save while missing");
        a.set_param(102, 0.0);
        assert!(
            !a.export_patch().contains("\nAwt1="),
            "a table no oscillator reads is not named"
        );
    }

    #[test]
    fn old_patch_blobs_load_as_before() {
        // a patch from before asset lines: parameters only
        let old = "BSP8\n0=0.5\n101=4\n170=1\n171=4\n";
        let mut e = BassSynthEngine::new(48_000.0);
        let offsets = vec![0.25_f32; 128];
        e.set_tuning_named(&offsets, Some("Device tuning"));
        let noise = vec![0.5_f32; 100];
        e.load_noise_asset(&noise, &[], 44_100.0);
        assert!(e.import_patch(old));
        assert_eq!(e.get_param(0), 0.5);
        assert_eq!(e.get_param(101), 4.0);
        assert!(e.tuning.is_on(), "the device tuning stays, as it did");
        assert_eq!(e.noise_sample.left, noise, "the device noise stays, as it did");
        assert!(
            e.sample_lib.multi.get(0).is_none(),
            "OSC A plays the built-in banks, as it did"
        );
        assert!(e.assets.entries().iter().all(|x| x.state == AssetState::Loaded));
        assert_eq!(e.get_param(crate::multisample::PARAM_BASE), 0.0);
    }
}
