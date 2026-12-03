//! Compact binary session documents (save / load) and the undo / redo history built on them.

use super::clips::{AudioClip, MidiClip, Note, WarpMarker, WarpMode};
use super::fxchain::{empty_params, FxChain};
use super::inst_drumkit::{
    kf, lf, lin_to_db, pf, DrumKit, Layer, Mapping, Pad as KitPad, KIT_DEFS, MAX_INSERTS, MAX_LAYERS, MAX_MAPPINGS, MAX_NAME, NUM_MACROS, NUM_PADS as KIT_PADS, NUM_RETURNS,
};
use super::inst_sampler::InstSampler;
use super::sampler::{Keyed, Pad, NUM_PADS, PAD_BASE_NOTE};
use super::strip::Strip;
use super::{ClipRef, InstKind, Placement, Session, TrackKind, MAX_CLIPS, MAX_PLACEMENTS, MAX_TRACKS};
use crate::sidechain::{SC_DEFS, SC_ID_BASE, SC_LEN};
use std::sync::Arc;

/// Current document format; `DOC_MAGIC_V1` documents still load.
pub const DOC_MAGIC: &[u8; 4] = b"BSS3";
/// Previous format: eight track slots, no track count.
pub const DOC_MAGIC_V2: &[u8; 4] = b"BSS2";
pub const DOC_MAGIC_V1: &[u8; 4] = b"BSS1";
/// Track slots in documents without a track count.
const OLD_TRACKS: usize = 8;
pub const UNDO_DEPTH: usize = 64;

const FX_IDS: [(u32, u32); 7] = [(270, 287), (1400, 1434), (1440, 1484), (2000, 2199), (3800, 3823), (3900, 4199), (4600, 4639)];

struct W(Vec<u8>);

impl W {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn b(&mut self, v: bool) {
        self.0.push(v as u8);
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn i32(&mut self, v: i32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u64(&mut self, v: u64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn f32(&mut self, v: f32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn f64(&mut self, v: f64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn str(&mut self, s: &str) {
        self.u32(s.len() as u32);
        self.0.extend_from_slice(s.as_bytes());
    }
}

struct R<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> R<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = self.b.get(self.i..self.i.checked_add(n)?)?;
        self.i += n;
        Some(s)
    }
    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn b(&mut self) -> Option<bool> {
        Some(self.u8()? != 0)
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn i32(&mut self) -> Option<i32> {
        Some(i32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
    fn f32(&mut self) -> Option<f32> {
        let v = f32::from_le_bytes(self.take(4)?.try_into().ok()?);
        v.is_finite().then_some(v)
    }
    fn f64(&mut self) -> Option<f64> {
        let v = f64::from_le_bytes(self.take(8)?.try_into().ok()?);
        v.is_finite().then_some(v)
    }
    fn str(&mut self) -> Option<String> {
        let n = self.u32()? as usize;
        String::from_utf8(self.take(n)?.to_vec()).ok()
    }
    fn count(&mut self, max: usize) -> Option<usize> {
        let n = self.u32()? as usize;
        (n <= max).then_some(n)
    }
}

/// FNV-1a over a sample's frames, so a document can find its samples again.
pub fn sample_hash(s: &super::pool::Sample) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for c in 0..if s.stereo { 2 } else { 1 } {
        for v in &s.ch[c] {
            for b in v.to_bits().to_le_bytes() {
                h ^= b as u64;
                h = h.wrapping_mul(0x0100_0000_01b3);
            }
        }
    }
    h
}

fn put_strip(w: &mut W, s: &Strip) {
    w.f32(s.gain);
    w.f32(s.pan);
    w.b(s.mute);
    w.b(s.solo);
    w.f32(s.send[0]);
    w.f32(s.send[1]);
    w.b(s.send_pre[0]);
    w.b(s.send_pre[1]);
}

fn get_strip(r: &mut R, s: &mut Strip) -> Option<()> {
    s.gain = r.f32()?.clamp(0.0, 4.0);
    s.pan = r.f32()?.clamp(-1.0, 1.0);
    s.mute = r.b()?;
    s.solo = r.b()?;
    s.send = [r.f32()?.clamp(0.0, 4.0), r.f32()?.clamp(0.0, 4.0)];
    s.send_pre = [r.b()?, r.b()?];
    Some(())
}

fn put_chain(w: &mut W, c: &FxChain) {
    let diffs = chain_diffs(c);
    w.u32(diffs.len() as u32);
    for (id, v) in diffs {
        w.u32(id);
        w.f32(v);
    }
}

/// The params of a chain that differ from an empty chain.
pub fn chain_diffs(c: &FxChain) -> Vec<(u32, f32)> {
    let empty = empty_params();
    let mut diffs: Vec<(u32, f32)> = Vec::new();
    for &(a, b) in &FX_IDS {
        for id in a..=b {
            let v = c.params.get_id(id).unwrap_or(0.0);
            if v.to_bits() != empty.get_id(id).unwrap_or(0.0).to_bits() {
                diffs.push((id, v));
            }
        }
    }
    if let Some(rack) = &c.rack {
        for i in 0..SC_LEN {
            let id = SC_ID_BASE + i as u32;
            let v = rack.sc.get(id);
            if v.to_bits() != SC_DEFS[i].2.to_bits() {
                diffs.push((id, v));
            }
        }
    }
    diffs
}

fn get_chain(r: &mut R) -> Option<Vec<(u32, f32)>> {
    let n = r.count(4096)?;
    let mut v = Vec::with_capacity(n);
    for _ in 0..n {
        v.push((r.u32()?, r.f32()?));
    }
    Some(v)
}

/// A minimal document in the previous format: track 0 plus one pads / keyed sampler track.
#[cfg(test)]
pub(super) fn legacy_doc(keyed_mode: bool, pads: &[Pad; NUM_PADS], k: &Keyed, clip_notes: &[Note]) -> Vec<u8> {
    let mut w = W(Vec::new());
    w.0.extend_from_slice(DOC_MAGIC_V1);
    w.u32(10);
    w.b(false);
    w.f64(0.0);
    w.f64(0.0);
    w.b(false);
    w.f32(1.0);
    w.u32(4);
    for ti in 0..OLD_TRACKS {
        w.b(ti < 2);
        if ti >= 2 {
            continue;
        }
        w.u8(if ti == 0 { 0 } else { 1 });
        put_strip(&mut w, &Strip::default());
        w.u32(0);
        put_legacy_sampler(&mut w, keyed_mode, pads, k);
        if ti == 1 {
            w.u32(1);
            w.u32(3);
            w.u8(0);
            w.u32(0);
            w.f64(0.0);
            w.f64(3840.0);
            w.f64(0.0);
            w.b(false);
        } else {
            w.u32(0);
        }
        w.b(false);
        w.i32(-1);
        w.f64(0.0);
    }
    for _ in 0..2 {
        put_strip(&mut w, &Strip::default());
        w.u32(0);
    }
    w.u32(1);
    w.b(true);
    put_midi(&mut w, &MidiClip { notes: clip_notes.to_vec(), length: 3840.0, looped: false, ..Default::default() });
    w.u32(0);
    w.u32(0);
    w.0
}

#[cfg(test)]
fn put_legacy_sampler(w: &mut W, keyed_mode: bool, pads: &[Pad; NUM_PADS], k: &Keyed) {
    w.b(keyed_mode);
    for p in pads {
        w.i32(p.sample);
        for v in [p.gain, p.pan, p.pitch, p.start, p.end] {
            w.f32(v);
        }
        w.b(p.reverse);
        w.u8(p.choke);
    }
    w.i32(k.sample);
    w.f32(k.root);
    w.b(k.loop_on);
    for v in [k.loop_start, k.loop_end, k.attack, k.decay, k.sustain, k.release, k.cutoff, k.reso, k.gain, k.pan] {
        w.f32(v);
    }
    w.b(k.reverse);
}

fn get_sampler(r: &mut R) -> Option<(bool, [Pad; NUM_PADS], Keyed)> {
    let keyed_mode = r.b()?;
    let mut pads = [Pad::default(); NUM_PADS];
    for p in &mut pads {
        p.sample = r.i32()?;
        p.gain = r.f32()?.clamp(0.0, 4.0);
        p.pan = r.f32()?.clamp(-1.0, 1.0);
        p.pitch = r.f32()?.clamp(-48.0, 48.0);
        p.start = r.f32()?.clamp(0.0, 1.0);
        p.end = r.f32()?.clamp(0.0, 1.0);
        p.reverse = r.b()?;
        p.choke = r.u8()?.min(15);
    }
    let mut k = Keyed::default();
    k.sample = r.i32()?;
    k.root = r.f32()?.clamp(0.0, 127.0);
    k.loop_on = r.b()?;
    k.loop_start = r.f32()?.clamp(0.0, 1.0);
    k.loop_end = r.f32()?.clamp(0.0, 1.0);
    k.attack = r.f32()?.clamp(0.0, 30.0);
    k.decay = r.f32()?.clamp(0.0, 30.0);
    k.sustain = r.f32()?.clamp(0.0, 1.0);
    k.release = r.f32()?.clamp(0.0, 30.0);
    k.cutoff = r.f32()?.clamp(20.0, 20_000.0);
    k.reso = r.f32()?.clamp(0.0, 1.0);
    k.gain = r.f32()?.clamp(0.0, 4.0);
    k.pan = r.f32()?.clamp(-1.0, 1.0);
    k.reverse = r.b()?;
    Some((keyed_mode, pads, k))
}

/// A DRUM KIT as read from a document, applied to a kit without stopping its voices.
#[derive(Clone, Debug, PartialEq)]
pub struct KitDoc {
    pub pads: Vec<(u8, KitPad)>,
    pub v: [f32; kf::COUNT],
    pub returns: [Vec<(u32, f32)>; NUM_RETURNS],
    pub inserts: Vec<(u8, Vec<(u32, f32)>)>,
    pub mappings: Vec<Mapping>,
    pub macro_names: [String; NUM_MACROS],
}

impl KitDoc {
    pub fn empty() -> Self {
        let k = DrumKit::new(48_000.0);
        Self { pads: Vec::new(), v: k.v, returns: [Vec::new(), Vec::new()], inserts: Vec::new(), mappings: Vec::new(), macro_names: Default::default() }
    }

    /// Kit pads 36.. from the 16 pads of an older sampler track.
    fn from_legacy(pads: &[Pad; NUM_PADS]) -> Self {
        let mut d = Self::empty();
        for (i, p) in pads.iter().enumerate() {
            let mut kp = KitPad::default();
            kp.set(pf::CHOKE, p.choke as f32);
            if p.sample >= 0 {
                let mut l = Layer::default();
                l.set(lf::SAMPLE, p.sample as f32);
                l.set(lf::GAIN, lin_to_db(p.gain));
                l.set(lf::PAN, p.pan);
                l.set(lf::TRANSPOSE, p.pitch);
                l.set(lf::START, p.start);
                let len = if p.start < 1.0 { ((p.end - p.start) / (1.0 - p.start)).clamp(0.0, 1.0) } else { 0.0 };
                l.set(lf::LENGTH, len);
                l.set(lf::REVERSE, p.reverse as u8 as f32);
                kp.layers[0] = l;
                kp.n_layers = 1;
            }
            if kp != KitPad::default() {
                d.pads.push((PAD_BASE_NOTE + i as u8, kp));
            }
        }
        d
    }
}

fn put_kit(w: &mut W, k: &DrumKit) {
    let def = KitPad::default();
    let used: Vec<usize> = (0..KIT_PADS).filter(|&i| {
        let p = &k.pads[i];
        p.v != def.v || p.n_layers != 0 || !p.name.is_empty()
    }).collect();
    w.u32(used.len() as u32);
    for i in used {
        let p = &k.pads[i];
        w.u8(i as u8);
        for v in p.v {
            w.f32(v);
        }
        w.u8(p.n_layers);
        for l in &p.layers[..p.n_layers as usize] {
            w.u32(lf::COUNT as u32);
            for v in l.v {
                w.f32(v);
            }
        }
        w.str(&p.name);
    }
    w.u32(kf::COUNT as u32);
    for v in k.v {
        w.f32(v);
    }
    for r in &k.returns {
        put_chain(w, r);
    }
    w.u32(k.inserts.len() as u32);
    for s in &k.inserts {
        w.u8(s.pad);
        put_chain(w, &s.fx);
    }
    w.u32(k.mappings.len() as u32);
    for m in &k.mappings {
        w.u8(m.macro_i);
        w.u8(m.scope);
        w.u8(m.pad);
        w.u8(m.layer);
        w.u32(m.field);
        w.f32(m.min);
        w.f32(m.max);
    }
    for n in &k.macro_names {
        w.str(n);
    }
}

fn get_kit(r: &mut R) -> Option<KitDoc> {
    let mut d = KitDoc::empty();
    let n = r.count(KIT_PADS)?;
    for _ in 0..n {
        let i = r.u8()?;
        if i as usize >= KIT_PADS {
            return None;
        }
        let mut p = KitPad::default();
        for f in 0..pf::COUNT {
            let v = r.f32()?;
            p.set(f as u32, v);
        }
        let nl = r.u8()?;
        if nl as usize > MAX_LAYERS {
            return None;
        }
        for li in 0..nl as usize {
            let nf = r.count(256)?;
            let mut l = Layer::default();
            for f in 0..nf {
                let v = r.f32()?;
                if f < lf::COUNT {
                    l.set(f as u32, v);
                }
            }
            p.layers[li] = l;
        }
        p.n_layers = nl;
        p.name = r.str()?.chars().take(MAX_NAME).collect();
        d.pads.push((i, p));
    }
    let nf = r.count(256)?;
    for f in 0..nf {
        let v = r.f32()?;
        if let Some(def) = KIT_DEFS.get(f) {
            d.v[f] = v.clamp(def.0, def.1);
        }
    }
    for k in 0..NUM_RETURNS {
        d.returns[k] = get_chain(r)?;
    }
    let ni = r.count(MAX_INSERTS)?;
    for _ in 0..ni {
        let pad = r.u8()?;
        let c = get_chain(r)?;
        if (pad as usize) < KIT_PADS {
            d.inserts.push((pad, c));
        }
    }
    let nm = r.count(MAX_MAPPINGS)?;
    for _ in 0..nm {
        let m = Mapping { macro_i: r.u8()?, scope: r.u8()?, pad: r.u8()?, layer: r.u8()?, field: r.u32()?, min: r.f32()?, max: r.f32()? };
        if (m.macro_i as usize) < NUM_MACROS {
            d.mappings.push(m);
        }
    }
    for k in 0..NUM_MACROS {
        d.macro_names[k] = r.str()?.chars().take(MAX_NAME).collect();
    }
    Some(d)
}

impl DrumKit {
    /// Takes the content of a document; voices keep sounding, chains keep their buffers.
    pub fn assign_doc(&mut self, d: &KitDoc) {
        let mut pads = vec![KitPad::default(); KIT_PADS];
        for (i, p) in &d.pads {
            pads[*i as usize] = p.clone();
        }
        self.pads = pads;
        self.v = d.v;
        self.mappings = d.mappings.clone();
        self.macro_names = d.macro_names.clone();
        for k in 0..NUM_RETURNS {
            self.returns[k].assign(&d.returns[k]);
        }
        let keep: Vec<u8> = d.inserts.iter().map(|x| x.0).collect();
        let gone: Vec<usize> = self.inserts.iter().filter(|s| !keep.contains(&s.pad)).map(|s| s.pad as usize).collect();
        for p in gone {
            self.remove_insert(p);
        }
        for (pad, diffs) in &d.inserts {
            if let Some(c) = self.ensure_insert(*pad as usize) {
                c.assign(diffs);
            }
        }
        self.refresh();
    }

    pub fn to_doc(&self) -> KitDoc {
        let mut w = W(Vec::new());
        put_kit(&mut w, self);
        let mut r = R { b: &w.0, i: 0 };
        get_kit(&mut r).unwrap_or_else(KitDoc::empty)
    }
}

pub const KIT_MAGIC: &[u8; 4] = b"BSK1";

/// A DRUM KIT preset: the kit alone, with the samples it refers to found by the caller.
pub fn kit_export(k: &DrumKit) -> Vec<u8> {
    let mut w = W(Vec::with_capacity(1024));
    w.0.extend_from_slice(KIT_MAGIC);
    put_kit(&mut w, k);
    w.0
}

pub fn kit_parse(b: &[u8]) -> Option<KitDoc> {
    let mut r = R { b, i: 0 };
    if r.take(4)? != KIT_MAGIC {
        return None;
    }
    get_kit(&mut r)
}

/// Older keyed sampler settings as SAMPLER fields (CLASSIC mode).
pub fn legacy_keyed_to_sampler(k: &Keyed, s: &mut InstSampler, pool: &super::pool::SamplePool, bpm: f32) {
    use super::inst_sampler::field as sf;
    s.set_sample(k.sample, pool);
    s.set(sf::MODE, super::inst_sampler::MODE_CLASSIC as f32);
    s.set(sf::ROOT, k.root);
    s.set(sf::START, 0.0);
    if k.loop_on && k.loop_end > k.loop_start {
        s.set(sf::END, k.loop_end);
        s.set(sf::LOOP_ON, 1.0);
        s.set(sf::LOOP_LEN, ((k.loop_end - k.loop_start) / k.loop_end.max(1e-6)).clamp(0.0, 1.0));
    } else {
        s.set(sf::END, 1.0);
        s.set(sf::LOOP_ON, 0.0);
    }
    s.set(sf::AENV_A, k.attack);
    s.set(sf::AENV_D, k.decay);
    s.set(sf::AENV_S, k.sustain);
    s.set(sf::AENV_R, k.release);
    let filt = k.cutoff < 19_000.0;
    s.set(sf::FILTER_ON, filt as u8 as f32);
    s.set(sf::FILTER_TYPE, 0.0);
    s.set(sf::FILTER_FREQ, k.cutoff);
    s.set(sf::FILTER_RES, k.reso);
    s.set(sf::GAIN, lin_to_db(k.gain));
    s.set(sf::VEL_VOL, 1.0);
    s.set(sf::PAN, k.pan);
    s.set(sf::REVERSE, k.reverse as u8 as f32);
    s.prepare(pool, bpm);
}

/// The instrument of a track in a document.
#[derive(Clone, Debug)]
enum InstDoc {
    None,
    Synth,
    Sampler(Vec<u8>),
    Kit(Box<KitDoc>),
    LegacyKeyed(Keyed),
    Poly(Vec<u8>),
    Simple(Vec<u8>),
}

fn put_midi(w: &mut W, c: &MidiClip) {
    w.f64(c.length);
    w.b(c.looped);
    w.u32(c.notes.len() as u32);
    for n in &c.notes {
        w.f64(n.start);
        w.f64(n.len);
        w.u8(n.pitch);
        w.f32(n.vel);
        w.b(n.mute);
    }
}

fn get_midi(r: &mut R) -> Option<MidiClip> {
    let length = r.f64()?.max(0.0);
    let looped = r.b()?;
    let n = r.count(1 << 20)?;
    let mut notes = Vec::with_capacity(n);
    for _ in 0..n {
        let start = r.f64()?;
        let len = r.f64()?;
        let pitch = r.u8()?.min(127);
        let vel = r.f32()?.clamp(0.0, 1.0);
        let mute = r.b()?;
        if start >= 0.0 && len > 0.0 {
            notes.push(Note { start, len, pitch, vel, mute, chance: 1.0, rel: 0.5, id: 0, dev: 0.0 });
        }
    }
    notes.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.pitch.cmp(&b.pitch)));
    let mut c = MidiClip { notes, length, looped, ..Default::default() };
    c.assign_ids();
    Some(c)
}

fn put_audio(w: &mut W, c: &AudioClip) {
    w.i32(c.sample);
    w.f64(c.start);
    w.f64(c.length);
    for v in [c.gain, c.fade_in, c.fade_out] {
        w.f32(v);
    }
    w.b(c.reverse);
    w.f32(c.transpose);
    w.f32(c.detune);
    w.b(c.looped);
    w.b(c.warp);
    w.u8(c.mode as u8);
    w.u32(c.markers.len() as u32);
    for m in &c.markers {
        w.f64(m.sample);
        w.f64(m.beat);
    }
    w.f64(c.beat_start);
    w.f64(c.beat_end);
    w.f64(c.slice_grid);
    w.u32(c.transients.len() as u32);
    for &t in &c.transients {
        w.f64(t);
    }
    w.b(c.loop_mode != 0);
    w.f32(c.slice_fade);
}

fn get_audio(r: &mut R) -> Option<AudioClip> {
    let mut c = AudioClip::new(r.i32()?);
    c.start = r.f64()?.max(0.0);
    c.length = r.f64()?.max(0.0);
    c.gain = r.f32()?.clamp(0.0, 8.0);
    c.fade_in = r.f32()?.clamp(0.0, 60.0);
    c.fade_out = r.f32()?.clamp(0.0, 60.0);
    c.reverse = r.b()?;
    c.transpose = r.f32()?.clamp(-48.0, 48.0);
    c.detune = r.f32()?.clamp(-100.0, 100.0);
    c.looped = r.b()?;
    c.warp = r.b()?;
    c.mode = WarpMode::from_u32(r.u8()? as u32);
    let n = r.count(super::clips::MAX_WARP_MARKERS)?;
    for _ in 0..n {
        let (sample, beat) = (r.f64()?, r.f64()?);
        c.markers.push(WarpMarker { sample, beat });
    }
    if c.markers.windows(2).any(|w| !(w[1].beat > w[0].beat && w[1].sample > w[0].sample)) {
        c.markers.clear();
    }
    c.beat_start = r.f64()?;
    c.beat_end = r.f64()?;
    c.slice_grid = r.f64()?.clamp(0.0, 16.0);
    let n = r.count(super::clips::MAX_SLICES)?;
    for _ in 0..n {
        c.transients.push(r.f64()?);
    }
    c.loop_mode = r.b()? as u8;
    c.slice_fade = r.f32()?.clamp(0.0005, 0.1);
    c.rebuild_slices();
    Some(c)
}

/// Tag of the optional block after the sample list: clip mute, note chance, controller lanes,
/// clip pan, fade shapes, loop brace and volume envelope.
const EXT_TAG: &[u8; 4] = b"CEX1";

fn put_ext(w: &mut W, midi: &[Option<MidiClip>], audio: &[Option<AudioClip>]) {
    w.0.extend_from_slice(EXT_TAG);
    let m: Vec<(usize, &MidiClip)> = midi.iter().enumerate().filter_map(|(i, c)| c.as_ref().map(|c| (i, c))).filter(|(_, c)| c.mute || !c.ctl.is_empty() || c.notes.iter().any(|n| n.chance < 1.0)).collect();
    w.u32(m.len() as u32);
    for (i, c) in m {
        w.u32(i as u32);
        w.b(c.mute);
        w.u32(c.notes.len() as u32);
        for n in &c.notes {
            w.f32(n.chance);
        }
        w.u32(c.ctl.len() as u32);
        for p in &c.ctl {
            w.f64(p.tick);
            w.u8(p.lane);
            w.f32(p.val);
        }
    }
    let a: Vec<(usize, &AudioClip)> = audio
        .iter()
        .enumerate()
        .filter_map(|(i, c)| c.as_ref().map(|c| (i, c)))
        .filter(|(_, c)| c.mute || c.pan != 0.0 || c.fade_in_curve != 0.0 || c.fade_out_curve != 0.0 || c.loop_len > 0.0 || !c.env.is_empty())
        .collect();
    w.u32(a.len() as u32);
    for (i, c) in a {
        w.u32(i as u32);
        w.b(c.mute);
        for v in [c.pan, c.fade_in_curve, c.fade_out_curve] {
            w.f32(v);
        }
        w.f64(c.loop_start);
        w.f64(c.loop_len);
        w.u32(c.env.len() as u32);
        for e in &c.env {
            w.f64(e.0);
            w.f32(e.1);
        }
    }
}

/// Reads the optional block; a document without it keeps the defaults.
fn get_ext(r: &mut R, midi: &mut [Option<MidiClip>], audio: &mut [Option<AudioClip>]) -> Option<()> {
    if r.b.get(r.i..r.i + 4) != Some(&EXT_TAG[..]) {
        return None;
    }
    r.take(4)?;
    for _ in 0..r.count(MAX_CLIPS)? {
        let i = r.u32()? as usize;
        let mute = r.b()?;
        let n = r.count(1 << 20)?;
        let mut chance = Vec::with_capacity(n);
        for _ in 0..n {
            chance.push(r.f32()?.clamp(0.0, 1.0));
        }
        let k = r.count(super::clips::MAX_CTL_POINTS)?;
        let mut ctl = Vec::with_capacity(k);
        for _ in 0..k {
            let (tick, lane, val) = (r.f64()?, r.u8()?, r.f32()?);
            ctl.push(super::clips::CtlPoint { tick: tick.max(0.0), lane, val: val.clamp(-1.0, 1.0) });
        }
        if let Some(Some(c)) = midi.get_mut(i) {
            c.mute = mute;
            if chance.len() == c.notes.len() {
                for (n, ch) in c.notes.iter_mut().zip(chance) {
                    n.chance = ch;
                }
            }
            ctl.sort_by(|a, b| a.tick.total_cmp(&b.tick));
            c.ctl = ctl;
        }
    }
    for _ in 0..r.count(MAX_CLIPS)? {
        let i = r.u32()? as usize;
        let mute = r.b()?;
        let (pan, fic, foc) = (r.f32()?, r.f32()?, r.f32()?);
        let (ls, ll) = (r.f64()?, r.f64()?);
        let k = r.count(super::clips::MAX_ENV_POINTS)?;
        let mut env = Vec::with_capacity(k);
        for _ in 0..k {
            env.push((r.f64()?.max(0.0), r.f32()?.clamp(0.0, 4.0)));
        }
        if let Some(Some(c)) = audio.get_mut(i) {
            c.mute = mute;
            c.pan = pan.clamp(-1.0, 1.0);
            c.fade_in_curve = fic.clamp(-1.0, 1.0);
            c.fade_out_curve = foc.clamp(-1.0, 1.0);
            c.loop_start = ls.max(0.0);
            c.loop_len = ll.max(0.0);
            env.sort_by(|a, b| a.0.total_cmp(&b.0));
            c.env = env;
        }
    }
    Some(())
}

struct TrackDoc {
    used: bool,
    kind: TrackKind,
    strip: Strip,
    chain: Vec<(u32, f32)>,
    inst: InstDoc,
    armed: bool,
    placements: Vec<Placement>,
    patch: Option<String>,
    frozen: Option<super::Frozen>,
}

/// A parsed document, checked before anything in the session changes.
struct Doc {
    next_pid: u32,
    loop_on: bool,
    loop_start: f64,
    loop_end: f64,
    metro: (bool, f32, u32),
    tracks: Vec<TrackDoc>,
    sends: Vec<(Strip, Vec<(u32, f32)>)>,
    midi: Vec<Option<MidiClip>>,
    audio: Vec<Option<AudioClip>>,
    /// Warp settings of SAMPLER tracks and DRUM KIT pad layers.
    warp: Vec<WarpDoc>,
    /// MIDI effect chains by track.
    mfx: Vec<(usize, Vec<super::midifx::DevDoc>)>,
    /// Track names, colours, order, returns and master bus (None in older documents).
    e2: Option<E2Doc>,
    e4: Option<super::groove::E4Doc>,
}

/// Warp settings of an instrument target: SAMPLER (pad None) or a DRUM KIT pad layer with its
/// own on/off, transposition and markers.
struct WarpDoc {
    track: usize,
    pad: Option<(usize, usize)>,
    clip: AudioClip,
}

const WARP_TAG: &[u8; 4] = b"WRP1";

fn put_warp_clip_extra(w: &mut W, c: &AudioClip) {
    w.b(c.warp);
    w.f32(c.transpose);
    w.f32(c.detune);
    w.i32(c.sample);
    w.u32(c.markers.len() as u32);
    for m in &c.markers {
        w.f64(m.sample);
        w.f64(m.beat);
    }
    w.f64(c.beat_start);
    w.f64(c.beat_end);
    w.u32(c.transients.len() as u32);
    for &t in &c.transients {
        w.f64(t);
    }
}

/// Warp section: every audio clip's settings, then SAMPLER and DRUM KIT layer entries.
fn put_warp(w: &mut W, s: &Session) {
    let mut p = W(Vec::with_capacity(256));
    let clips: Vec<(usize, &AudioClip)> = s.audio_clips.iter().enumerate().filter_map(|(i, c)| c.as_ref().map(|c| (i, c))).collect();
    p.u32(clips.len() as u32);
    for (i, c) in clips {
        p.u32(i as u32);
        super::warp::put_settings(&mut p.0, c);
    }
    let mut entries: Vec<(u32, u8, u8, &AudioClip)> = Vec::new();
    for (ti, t) in s.tracks.iter().enumerate().filter(|(_, t)| t.used) {
        if let Some(sm) = t.smp() {
            entries.push((ti as u32, 255, 255, sm.warp_clip()));
        }
        if let Some(k) = t.kit() {
            for (i, c) in k.warps.iter().enumerate() {
                if let Some(c) = c.as_deref() {
                    let (pad, layer) = (i / super::inst_drumkit::MAX_LAYERS, i % super::inst_drumkit::MAX_LAYERS);
                    entries.push((ti as u32, pad as u8, layer as u8, c));
                }
            }
        }
    }
    p.u32(entries.len() as u32);
    for (ti, pad, layer, c) in entries {
        p.u32(ti);
        p.u8(pad);
        p.u8(layer);
        super::warp::put_settings(&mut p.0, c);
        if pad != 255 {
            put_warp_clip_extra(&mut p, c);
        }
    }
    w.0.extend_from_slice(WARP_TAG);
    w.u32(p.0.len() as u32);
    w.0.extend_from_slice(&p.0);
}

fn get_warp(r: &mut R, audio: &mut [Option<AudioClip>]) -> Option<Vec<WarpDoc>> {
    if r.b.get(r.i..r.i + 4) != Some(&WARP_TAG[..]) {
        return None;
    }
    r.take(4)?;
    let len = r.u32()? as usize;
    let body = r.take(len)?;
    let mut q = R { b: body, i: 0 };
    let sl = super::warp::SETTINGS_LEN;
    for _ in 0..q.count(MAX_CLIPS)? {
        let i = q.u32()? as usize;
        let b = q.take(sl)?;
        if let Some(Some(c)) = audio.get_mut(i) {
            let mode = c.mode;
            super::warp::get_settings(b, c);
            c.mode = if b[0] <= 5 { c.mode } else { mode };
            c.rebuild_slices();
        }
    }
    let mut out = Vec::new();
    for _ in 0..q.count(MAX_TRACKS * (1 + super::inst_drumkit::NUM_PADS * super::inst_drumkit::MAX_LAYERS))? {
        let track = q.u32()? as usize;
        let (pad, layer) = (q.u8()?, q.u8()?);
        let mut clip = AudioClip::new(-1);
        super::warp::get_settings(q.take(sl)?, &mut clip);
        let pad = if pad == 255 {
            None
        } else {
            clip.warp = q.b()?;
            clip.transpose = q.f32()?.clamp(-48.0, 48.0);
            clip.detune = q.f32()?.clamp(-100.0, 100.0);
            clip.sample = q.i32()?;
            for _ in 0..q.count(super::clips::MAX_WARP_MARKERS)? {
                let (sample, beat) = (q.f64()?, q.f64()?);
                clip.markers.push(WarpMarker { sample, beat });
            }
            if clip.markers.windows(2).any(|w| !(w[1].beat > w[0].beat && w[1].sample > w[0].sample)) {
                clip.markers.clear();
            }
            clip.beat_start = q.f64()?;
            clip.beat_end = q.f64()?;
            for _ in 0..q.count(super::clips::MAX_SLICES)? {
                clip.transients.push(q.f64()?);
            }
            clip.rebuild_slices();
            Some((pad as usize, layer as usize))
        };
        if track < MAX_TRACKS {
            out.push(WarpDoc { track, pad, clip });
        }
    }
    Some(out)
}

/// Sample a document refers to: id, frames, channels, rate, content hash, name.
#[derive(Clone, Debug, PartialEq)]
pub struct SampleRef {
    pub id: i32,
    pub frames: u32,
    pub channels: u8,
    pub rate: f32,
    pub hash: u64,
    pub name: String,
}

fn kind_from(v: u8) -> Option<TrackKind> {
    Some(match v {
        0 => TrackKind::Synth,
        1 => TrackKind::Sampler,
        2 => TrackKind::Audio,
        3 => TrackKind::Midi,
        _ => return None,
    })
}

fn put_inst(w: &mut W, t: &super::Track) {
    w.u8(if matches!(t.inst, InstKind::PolySynth | InstKind::SimpleSampler) { 0 } else { t.inst as u8 });
    w.b(t.armed);
    match t.inst {
        InstKind::Sampler => {
            let mut b = Vec::new();
            if let Some(s) = &t.smp {
                s.write(&mut b);
            }
            w.u32(b.len() as u32);
            w.0.extend_from_slice(&b);
        }
        InstKind::DrumKit => match &t.kit {
            Some(k) => {
                w.b(true);
                put_kit(w, k);
            }
            None => w.b(false),
        },
        _ => {}
    }
}

fn get_inst(r: &mut R) -> Option<(InstDoc, bool)> {
    let kind = InstKind::from_u32(r.u8()? as u32)?;
    let armed = r.b()?;
    let inst = match kind {
        InstKind::None | InstKind::PolySynth | InstKind::SimpleSampler => InstDoc::None,
        InstKind::Synth => InstDoc::Synth,
        InstKind::Sampler => {
            let n = r.count(1 << 24)?;
            InstDoc::Sampler(r.take(n)?.to_vec())
        }
        InstKind::DrumKit => {
            if r.b()? {
                InstDoc::Kit(Box::new(get_kit(r)?))
            } else {
                InstDoc::Kit(Box::new(KitDoc::empty()))
            }
        }
    };
    Some((inst, armed))
}

fn parse(b: &[u8]) -> Option<(Doc, Vec<SampleRef>)> {
    let mut r = R { b, i: 0 };
    let magic = r.take(4)?;
    let v1 = magic == DOC_MAGIC_V1;
    let v3 = magic == DOC_MAGIC;
    if !v1 && !v3 && magic != DOC_MAGIC_V2 {
        return None;
    }
    let n_tracks = if v3 { r.u32()? as usize } else { OLD_TRACKS };
    if n_tracks == 0 || n_tracks > MAX_TRACKS {
        return None;
    }
    let next_pid = r.u32()?;
    let loop_on = r.b()?;
    let loop_start = r.f64()?;
    let loop_end = r.f64()?;
    let metro = (r.b()?, r.f32()?.clamp(0.0, 2.0), r.u32()?.clamp(1, 32));
    let mut tracks = Vec::with_capacity(MAX_TRACKS);
    let mut n_place = 0;
    for ti in 0..MAX_TRACKS {
        if ti >= n_tracks {
            tracks.push(TrackDoc { used: false, kind: TrackKind::Audio, strip: Strip::default(), chain: Vec::new(), inst: InstDoc::None, armed: false, placements: Vec::new(), patch: None, frozen: None });
            continue;
        }
        let used = r.b()?;
        if !used {
            tracks.push(TrackDoc { used, kind: TrackKind::Audio, strip: Strip::default(), chain: Vec::new(), inst: InstDoc::None, armed: false, placements: Vec::new(), patch: None, frozen: None });
            continue;
        }
        let mut kind = kind_from(r.u8()?)?;
        if (ti == 0) != (kind == TrackKind::Synth) && !(v1 && kind == TrackKind::Synth) {
            return None;
        }
        if !v1 && kind == TrackKind::Sampler {
            return None;
        }
        let mut strip = Strip::default();
        get_strip(&mut r, &mut strip)?;
        let chain = get_chain(&mut r)?;
        let (inst, armed) = if v1 {
            let (keyed_mode, pads, keyed) = get_sampler(&mut r)?;
            let inst = match kind {
                TrackKind::Synth if ti > 0 => InstDoc::Synth,
                TrackKind::Sampler if keyed_mode => InstDoc::LegacyKeyed(keyed),
                TrackKind::Sampler => InstDoc::Kit(Box::new(KitDoc::from_legacy(&pads))),
                TrackKind::Synth => InstDoc::Synth,
                _ => InstDoc::None,
            };
            if ti > 0 && kind != TrackKind::Audio {
                kind = TrackKind::Midi;
            }
            (inst, false)
        } else {
            get_inst(&mut r)?
        };
        let n = r.count(MAX_PLACEMENTS)?;
        n_place += n;
        let mut placements = Vec::with_capacity(n);
        for _ in 0..n {
            let id = r.u32()?;
            let ck = r.u8()?;
            let ci = r.u32()?;
            let clip = if ck == 0 { ClipRef::Midi(ci) } else { ClipRef::Audio(ci) };
            let (start, length, offset) = (r.f64()?.max(0.0), r.f64()?, r.f64()?.max(0.0));
            let looped = r.b()?;
            if length > 0.0 {
                placements.push(Placement { id, clip, start, length, offset, looped });
            }
        }
        let patch = if r.b()? { Some(r.str()?) } else { None };
        let (fs, fb) = (r.i32()?, r.f64()?);
        let frozen = (fs >= 0 && ti > 0 && fb > 0.0).then_some(super::Frozen { sample: fs, bpm: fb });
        tracks.push(TrackDoc { used, kind, strip, chain, inst, armed, placements, patch, frozen });
    }
    if n_place > MAX_PLACEMENTS {
        return None;
    }
    let mut sends = Vec::with_capacity(2);
    for _ in 0..2 {
        let mut s = Strip::default();
        get_strip(&mut r, &mut s)?;
        sends.push((s, get_chain(&mut r)?));
    }
    let n = r.count(MAX_CLIPS)?;
    let mut midi = Vec::with_capacity(n);
    for _ in 0..n {
        midi.push(if r.b()? { Some(get_midi(&mut r)?) } else { None });
    }
    let n = r.count(MAX_CLIPS)?;
    let mut audio = Vec::with_capacity(n);
    for _ in 0..n {
        audio.push(if r.b()? { Some(get_audio(&mut r)?) } else { None });
    }
    let n = r.count(super::pool::MAX_SAMPLES)?;
    let mut refs = Vec::with_capacity(n);
    for _ in 0..n {
        refs.push(SampleRef { id: r.i32()?, frames: r.u32()?, channels: r.u8()?, rate: r.f32()?, hash: r.u64()?, name: r.str()? });
    }
    get_ext(&mut r, &mut midi, &mut audio);
    let warp = get_warp(&mut r, &mut audio).unwrap_or_default();
    let mfx = super::midifx::read_section(r.b, &mut r.i).unwrap_or_default();
    let e2 = get_e2(r.b, r.i, &mut midi);
    let e4 = super::groove::read_section(r.b, r.i, &mut midi);
    for (ti, kind, bytes) in get_sci(r.b, r.i).unwrap_or_default() {
        if let Some(t) = tracks.get_mut(ti).filter(|t| t.used && t.kind != TrackKind::Audio && matches!(t.inst, InstDoc::None)) {
            t.inst = if kind == InstKind::PolySynth as u8 { InstDoc::Poly(bytes) } else { InstDoc::Simple(bytes) };
        }
    }
    for (ti, pad, sp) in get_dks(r.b, r.i).unwrap_or_default() {
        if let Some(InstDoc::Kit(kd)) = tracks.get_mut(ti).map(|t| &mut t.inst) {
            match kd.pads.iter_mut().find(|(i, _)| *i == pad) {
                Some((_, p)) => p.synth = sp,
                None => kd.pads.push((pad, KitPad { synth: sp, ..KitPad::default() })),
            }
        }
    }
    for t in &tracks {
        for p in &t.placements {
            let ok = match p.clip {
                ClipRef::Midi(i) => matches!(midi.get(i as usize), Some(Some(_))) && t.kind != TrackKind::Audio,
                ClipRef::Audio(i) => matches!(audio.get(i as usize), Some(Some(_))) && t.kind == TrackKind::Audio,
            };
            if !ok {
                return None;
            }
        }
    }
    Some((Doc { next_pid, loop_on, loop_start, loop_end, metro, tracks, sends, midi, audio, warp, mfx, e2, e4 }, refs))
}

const E2_TAG: &[u8; 4] = b"E2M1";

/// Track names, colours, order, returns shown and the master bus of a document.
struct E2Doc {
    names: Vec<String>,
    colors: Vec<i32>,
    order: Vec<usize>,
    returns_shown: [bool; 2],
    master: Strip,
    master_chain: Vec<(u32, f32)>,
}

fn put_e2(w: &mut W, s: &Session) {
    let mut b = W(Vec::with_capacity(1024));
    b.u32(s.meta.names.len() as u32);
    for (n, c) in s.meta.names.iter().zip(&s.meta.colors) {
        b.str(n);
        b.i32(*c);
    }
    b.u32(s.meta.order.len() as u32);
    for &o in &s.meta.order {
        b.u32(o as u32);
    }
    b.b(s.meta.returns_shown[0]);
    b.b(s.meta.returns_shown[1]);
    put_strip(&mut b, &s.master.strip);
    put_chain(&mut b, &s.master.fx);
    let clips: Vec<(usize, &MidiClip)> = s.midi_clips.iter().enumerate().filter_map(|(i, c)| c.as_ref().map(|c| (i, c))).collect();
    b.u32(clips.len() as u32);
    for (i, c) in clips {
        b.u32(i as u32);
        b.str(&c.name);
        b.i32(c.color);
        b.f64(c.start_mark);
        b.f64(c.loop_start);
        b.f64(c.loop_len);
        b.u8(c.sig_num);
        b.u8(c.sig_den);
        b.u32(c.next_id);
        b.u32(c.notes.len() as u32);
        for n in &c.notes {
            b.u32(n.id);
            b.f32(n.rel);
        }
    }
    w.0.extend_from_slice(E2_TAG);
    w.u32(b.0.len() as u32);
    w.0.extend_from_slice(&b.0);
}

/// Finds and reads the section from `from` on; clip extras go straight into `midi`.
const SCI_TAG: &[u8; 4] = b"SCI1";

fn put_sci(w: &mut W, s: &Session) {
    let mut body = W(Vec::new());
    let mut n = 0u32;
    for (ti, t) in s.tracks.iter().enumerate().filter(|(_, t)| t.used) {
        let mut b = Vec::new();
        if let Some(x) = t.poly() {
            x.write(&mut b);
        } else if let Some(x) = t.ssmp() {
            x.write(&mut b);
        } else {
            continue;
        }
        body.u32(ti as u32);
        body.u8(t.inst as u8);
        body.u32(b.len() as u32);
        body.0.extend_from_slice(&b);
        n += 1;
    }
    if n == 0 {
        return;
    }
    w.0.extend_from_slice(SCI_TAG);
    w.u32(body.0.len() as u32 + 4);
    w.u32(n);
    w.0.extend_from_slice(&body.0);
}

const DKS_TAG: &[u8; 4] = b"DKS1";

fn put_dks(w: &mut W, s: &Session) {
    let def = crate::scfx::drum_synth::SynthPad::default();
    let mut body = W(Vec::new());
    let mut n = 0u32;
    for (ti, t) in s.tracks.iter().enumerate().filter(|(_, t)| t.used) {
        let Some(k) = &t.kit else { continue };
        for (pi, p) in k.pads.iter().enumerate() {
            if p.synth == def {
                continue;
            }
            body.u32(ti as u32);
            body.u8(pi as u8);
            for v in p.synth.v {
                body.f32(v);
            }
            n += 1;
        }
    }
    if n == 0 {
        return;
    }
    w.0.extend_from_slice(DKS_TAG);
    w.u32(body.0.len() as u32 + 4);
    w.u32(n);
    w.0.extend_from_slice(&body.0);
}

fn get_dks(b: &[u8], from: usize) -> Option<Vec<(usize, u8, crate::scfx::drum_synth::SynthPad)>> {
    use crate::scfx::drum_synth::{sf, SynthPad};
    let at = b.get(from..)?.windows(4).position(|x| x == DKS_TAG)? + from;
    let mut r = R { b, i: at + 4 };
    let len = r.u32()? as usize;
    let end = r.i.checked_add(len)?;
    if end > b.len() {
        return None;
    }
    let mut r = R { b: &b[..end], i: r.i };
    let n = r.count(MAX_TRACKS * KIT_PADS)?;
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let ti = r.u32()? as usize;
        let pad = r.u8()?;
        let mut sp = SynthPad::default();
        for f in 0..sf::COUNT as u32 {
            let v = r.f32()?;
            sp.set(f, v);
        }
        if ti < MAX_TRACKS && (pad as usize) < KIT_PADS {
            out.push((ti, pad, sp));
        }
    }
    Some(out)
}

fn get_sci(b: &[u8], from: usize) -> Option<Vec<(usize, u8, Vec<u8>)>> {
    let at = b.get(from..)?.windows(4).position(|x| x == SCI_TAG)? + from;
    let mut r = R { b, i: at + 4 };
    let len = r.u32()? as usize;
    let end = r.i.checked_add(len)?;
    if end > b.len() {
        return None;
    }
    let mut r = R { b: &b[..end], i: r.i };
    let n = r.count(MAX_TRACKS)?;
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let ti = r.u32()? as usize;
        let kind = r.u8()?;
        let len = r.count(1 << 20)?;
        let bytes = r.take(len)?.to_vec();
        if ti < MAX_TRACKS && (kind == InstKind::PolySynth as u8 || kind == InstKind::SimpleSampler as u8) {
            out.push((ti, kind, bytes));
        }
    }
    Some(out)
}

fn get_e2(b: &[u8], from: usize, midi: &mut [Option<MidiClip>]) -> Option<E2Doc> {
    let at = b.get(from..)?.windows(4).position(|x| x == E2_TAG)? + from;
    let mut r = R { b, i: at + 4 };
    let len = r.u32()? as usize;
    let end = r.i.checked_add(len)?;
    if end > b.len() {
        return None;
    }
    let mut r = R { b: &b[..end], i: r.i };
    let n = r.count(4096)?;
    let mut names = Vec::with_capacity(n);
    let mut colors = Vec::with_capacity(n);
    for _ in 0..n {
        names.push(super::clips::clip_name(&r.str()?));
        colors.push(r.i32()?.clamp(-1, 255));
    }
    let k = r.count(4096)?;
    let mut order = Vec::with_capacity(k);
    for _ in 0..k {
        order.push(r.u32()? as usize);
    }
    let returns_shown = [r.b()?, r.b()?];
    let mut master = Strip::default();
    get_strip(&mut r, &mut master)?;
    let master_chain = get_chain(&mut r)?;
    for _ in 0..r.count(MAX_CLIPS)? {
        let i = r.u32()? as usize;
        let name = r.str()?;
        let color = r.i32()?;
        let (sm, ls, ll) = (r.f64()?, r.f64()?, r.f64()?);
        let (num, den) = (r.u8()?, r.u8()?);
        let next_id = r.u32()?;
        let nn = r.count(1 << 20)?;
        let mut ids = Vec::with_capacity(nn);
        for _ in 0..nn {
            ids.push((r.u32()?, r.f32()?));
        }
        if let Some(Some(c)) = midi.get_mut(i) {
            c.name = super::clips::clip_name(&name);
            c.color = color.clamp(-1, 255);
            c.start_mark = if sm.is_finite() { sm.max(0.0) } else { 0.0 };
            c.loop_start = if ls.is_finite() { ls.max(0.0) } else { 0.0 };
            c.loop_len = if ll.is_finite() { ll.max(0.0) } else { 0.0 };
            c.sig_num = num.clamp(1, 32);
            c.sig_den = if [1, 2, 4, 8, 16].contains(&den) { den } else { 4 };
            if ids.len() == c.notes.len() {
                for (n, (id, rel)) in c.notes.iter_mut().zip(ids) {
                    n.id = id;
                    n.rel = if rel.is_finite() { rel.clamp(0.0, 1.0) } else { 0.5 };
                }
            }
            c.next_id = next_id.max(1);
            c.assign_ids();
        }
    }
    Some(E2Doc { names, colors, order, returns_shown, master, master_chain })
}

/// One undo step: the document before an edit and the synth patches it held.
pub struct Snap {
    pub id: u32,
    doc: Vec<u8>,
    patches: Vec<Option<Arc<str>>>,
}

impl Session {
    fn patch_of(&mut self, ti: usize) -> Option<Arc<str>> {
        let t = &mut self.tracks[ti];
        let syn = t.synth.as_ref()?;
        if t.patch.is_none() {
            t.patch = Some(Arc::from(syn.export_patch()));
        }
        t.patch.clone()
    }

    fn write_doc(&mut self, full: bool) -> Vec<u8> {
        let patches: Vec<Option<Arc<str>>> = if full { (0..MAX_TRACKS).map(|i| self.patch_of(i)).collect() } else { vec![None; MAX_TRACKS] };
        let mut w = W(Vec::with_capacity(4096));
        w.0.extend_from_slice(DOC_MAGIC);
        w.u32(MAX_TRACKS as u32);
        w.u32(self.next_pid);
        w.b(self.loop_on);
        w.f64(self.loop_start);
        w.f64(self.loop_end);
        w.b(self.metronome.on);
        w.f32(self.metronome.gain);
        w.u32(self.metronome.beats_per_bar);
        for (ti, t) in self.tracks.iter().enumerate() {
            w.b(t.used);
            if !t.used {
                continue;
            }
            w.u8(t.kind as u8);
            put_strip(&mut w, &t.strip);
            put_chain(&mut w, &t.fx);
            put_inst(&mut w, t);
            w.u32(t.placements.len() as u32);
            for p in &t.placements {
                let (k, c) = match p.clip {
                    ClipRef::Midi(c) => (0, c),
                    ClipRef::Audio(c) => (1, c),
                };
                w.u32(p.id);
                w.u8(k);
                w.u32(c);
                w.f64(p.start);
                w.f64(p.length);
                w.f64(p.offset);
                w.b(p.looped);
            }
            match &patches[ti] {
                Some(p) => {
                    w.b(true);
                    w.str(p);
                }
                None => w.b(false),
            }
            w.i32(t.frozen.map_or(-1, |f| f.sample));
            w.f64(t.frozen.map_or(0.0, |f| f.bpm));
        }
        for b in &self.sends {
            put_strip(&mut w, &b.strip);
            put_chain(&mut w, &b.fx);
        }
        w.u32(self.midi_clips.len() as u32);
        for c in &self.midi_clips {
            w.b(c.is_some());
            if let Some(c) = c {
                put_midi(&mut w, c);
            }
        }
        w.u32(self.audio_clips.len() as u32);
        for c in &self.audio_clips {
            w.b(c.is_some());
            if let Some(c) = c {
                put_audio(&mut w, c);
            }
        }
        if full {
            let mut ids: Vec<i32> = Vec::new();
            for c in self.audio_clips.iter().flatten() {
                ids.push(c.sample);
            }
            for t in self.tracks.iter().filter(|t| t.used) {
                if let Some(k) = t.kit() {
                    for p in &k.pads {
                        ids.extend(p.layers[..p.n_layers as usize].iter().map(|l| l.sample()));
                    }
                }
                if let Some(s) = t.smp() {
                    ids.push(s.sample);
                }
                if let Some(s) = t.ssmp() {
                    ids.push(s.sample);
                }
                if let Some(f) = t.frozen {
                    ids.push(f.sample);
                }
            }
            ids.sort_unstable();
            ids.dedup();
            ids.retain(|&i| self.pool.get(i).is_some());
            w.u32(ids.len() as u32);
            for id in ids {
                let s = self.pool.get(id).unwrap_or_else(|| unreachable!());
                w.i32(id);
                w.u32(s.frames() as u32);
                w.u8(if s.stereo { 2 } else { 1 });
                w.f32(s.rate);
                w.u64(sample_hash(s));
                w.str(self.pool.name(id));
            }
        } else {
            w.u32(0);
        }
        put_ext(&mut w, &self.midi_clips, &self.audio_clips);
        put_warp(&mut w, self);
        super::midifx::write_section(&mut w.0, &self.tracks);
        put_e2(&mut w, self);
        super::groove::write_section(&mut w.0, self);
        put_sci(&mut w, self);
        put_dks(&mut w, self);
        self.xfade_put(&mut w.0);
        self.takes_put(&mut w.0);
        self.console_put(&mut w.0);
        // Automation trailer stays last: it is found from the end of the document.
        super::automation::put_tail(&mut w.0, &self.auto);
        w.0
    }

    /// The whole session as a document: tracks, strips, FX chains, sends, sampler setups,
    /// clips, warp markers, placements, extra synth patches and the samples it refers to.
    pub fn save(&mut self) -> Vec<u8> {
        self.write_doc(true)
    }

    /// Samples a document refers to (by pool id, with a hash and name to find them again).
    pub fn doc_samples(doc: &[u8]) -> Option<Vec<SampleRef>> {
        parse(doc).map(|d| d.1)
    }

    /// Replaces the session's content with a document; the sample pool is kept. False (and no
    /// change) when the document does not parse.
    pub fn load(&mut self, doc: &[u8]) -> bool {
        let Some((d, _)) = parse(doc) else { return false };
        let patches = d.tracks.iter().map(|t| t.patch.as_deref().map(Arc::from)).collect();
        self.apply(d, patches);
        self.auto_from_doc(doc);
        self.console_from_doc(doc);
        self.takes_from_doc(doc);
        self.xfade_from_doc(doc);
        self.undo.clear();
        self.redo.clear();
        self.last_edit = (u32::MAX, u32::MAX);
        true
    }

    fn apply(&mut self, mut d: Doc, patches: Vec<Option<Arc<str>>>) {
        let warp = std::mem::take(&mut d.warp);
        let mfx = std::mem::take(&mut d.mfx);
        let e2 = d.e2.take();
        let e4 = d.e4.take();
        self.e4_loaded(e4);
        let sr = self.sr;
        self.next_pid = self.next_pid.max(d.next_pid);
        self.loop_on = d.loop_on && d.loop_end > d.loop_start;
        self.loop_start = d.loop_start.max(0.0);
        self.loop_end = d.loop_end;
        self.metronome.on = d.metro.0;
        self.metronome.gain = d.metro.1;
        self.metronome.beats_per_bar = d.metro.2;
        self.midi_clips = d.midi;
        self.audio_clips = d.audio;
        for (ti, td) in d.tracks.into_iter().enumerate() {
            let t = &mut self.tracks[ti];
            if !td.used {
                if t.used && ti != 0 {
                    t.used = false;
                    t.placements.clear();
                    t.n_active = 0;
                    t.inst_panic();
                    t.synth = None;
                    t.smp = None;
                    t.kit = None;
                    t.poly = None;
                    t.ssmp = None;
                    t.inst = InstKind::None;
                    t.armed = false;
                }
                continue;
            }
            if !t.used || t.kind != td.kind {
                t.reset(td.kind);
            }
            t.strip.gain = td.strip.gain;
            t.strip.pan = td.strip.pan;
            t.strip.mute = td.strip.mute;
            t.strip.solo = td.strip.solo;
            t.strip.send = td.strip.send;
            t.strip.send_pre = td.strip.send_pre;
            t.fx.assign(&td.chain);
            t.armed = td.armed;
            let bpm = if self.bpm > 0.0 { self.bpm as f32 } else { 120.0 };
            let want = match &td.inst {
                InstDoc::None => InstKind::None,
                InstDoc::Synth => InstKind::Synth,
                InstDoc::Sampler(_) | InstDoc::LegacyKeyed(_) => InstKind::Sampler,
                InstDoc::Kit(_) => InstKind::DrumKit,
                InstDoc::Poly(_) => InstKind::PolySynth,
                InstDoc::Simple(_) => InstKind::SimpleSampler,
            };
            if t.inst != want {
                t.inst_panic();
                t.n_active = 0;
                t.synth = None;
                t.patch = None;
                t.smp = None;
                t.kit = None;
                t.poly = None;
                t.ssmp = None;
                t.inst = want;
            }
            match td.inst {
                InstDoc::Sampler(bytes) => {
                    let s = t.smp.get_or_insert_with(|| Box::new(InstSampler::new(sr)));
                    let mut cur = Vec::new();
                    s.write(&mut cur);
                    if cur != bytes {
                        let mut at = 0;
                        s.read(&bytes, &mut at);
                        s.prepare(&self.pool, bpm);
                    }
                }
                InstDoc::LegacyKeyed(k) => {
                    let s = t.smp.get_or_insert_with(|| Box::new(InstSampler::new(sr)));
                    legacy_keyed_to_sampler(&k, s, &self.pool, bpm);
                }
                InstDoc::Kit(kd) => {
                    let k = t.kit.get_or_insert_with(|| Box::new(DrumKit::new(sr)));
                    k.assign_doc(&kd);
                }
                InstDoc::Poly(bytes) => {
                    let s = t.poly.get_or_insert_with(|| Box::new(super::inst_poly::PolySynth::new(sr)));
                    let mut cur = Vec::new();
                    s.write(&mut cur);
                    if cur != bytes {
                        s.read(&bytes, &mut 0);
                    }
                }
                InstDoc::Simple(bytes) => {
                    let s = t.ssmp.get_or_insert_with(|| Box::new(super::inst_simple::SimpleSampler::new(sr)));
                    let mut cur = Vec::new();
                    s.write(&mut cur);
                    if cur != bytes {
                        s.read(&bytes, &mut 0, &self.pool);
                    }
                }
                InstDoc::None | InstDoc::Synth => {}
            }
            t.placements = td.placements;
            t.sort();
            if t.frozen != td.frozen {
                t.frozen = td.frozen;
                t.inst_panic();
                t.n_active = 0;
            }
            if ti > 0 && want == InstKind::Synth {
                if t.synth.is_none() {
                    let mut e = Box::new(crate::BassSynthEngine::new(sr));
                    e.voice_only = true;
                    t.synth = Some(e);
                    t.patch = None;
                }
                if let Some(p) = &patches[ti] {
                    let same = t.patch.as_ref().is_some_and(|c| Arc::ptr_eq(c, p) || **c == **p);
                    if !same {
                        if let Some(e) = &mut t.synth {
                            e.import_patch(p);
                        }
                        t.patch = Some(p.clone());
                    }
                }
                t.synth_quiet = 0;
            }
        }
        for (b, (strip, chain)) in self.sends.iter_mut().zip(d.sends) {
            b.strip.gain = strip.gain;
            b.strip.pan = strip.pan;
            b.strip.mute = strip.mute;
            b.fx.assign(&chain);
        }
        self.apply_warp(warp);
        super::midifx::apply_docs(&mut self.tracks, &mfx);
        match e2 {
            Some(e) => {
                let ids = super::tracks::NUM_IDS;
                self.meta.names = e.names;
                self.meta.names.resize(ids, String::new());
                self.meta.colors = e.colors;
                self.meta.colors.resize(ids, -1);
                self.meta.order = e.order.into_iter().filter(|&o| o < MAX_TRACKS).collect();
                self.meta.returns_shown = e.returns_shown;
                let m = &mut self.master.strip;
                m.gain = e.master.gain;
                m.pan = e.master.pan;
                m.mute = e.master.mute;
                self.master.fx.assign(&e.master_chain);
            }
            None => {
                self.meta = super::tracks::Meta::new();
                self.master.strip = Strip::default();
                self.master.fx.assign(&[]);
            }
        }
        self.jump = true;
        self.push_song_scale();
    }

    fn apply_warp(&mut self, docs: Vec<WarpDoc>) {
        let sr = self.sample_rate();
        let bpm = if self.bpm > 0.0 { self.bpm as f32 } else { 120.0 };
        for t in self.tracks.iter_mut() {
            if let Some(k) = t.kit.as_deref_mut() {
                k.warps.iter_mut().for_each(|w| *w = None);
            }
        }
        for wd in docs {
            let Some(t) = self.tracks.get_mut(wd.track).filter(|t| t.used) else { continue };
            match wd.pad {
                None => {
                    if let Some(s) = t.smp_mut() {
                        let c = s.warp_clip_mut();
                        let mode = c.mode;
                        c.copy_settings(&wd.clip);
                        c.mode = mode;
                        c.detected_bpm = wd.clip.detected_bpm;
                        c.rebuild_slices();
                        s.warp_changed(bpm, sr);
                    }
                }
                Some((pad, layer)) => {
                    if let Some(k) = t.kit_mut() {
                        if pad < super::inst_drumkit::NUM_PADS && layer < super::inst_drumkit::MAX_LAYERS {
                            k.warps[pad * super::inst_drumkit::MAX_LAYERS + layer] = Some(Box::new(wd.clip));
                        }
                        k.warp_changed(sr);
                    }
                }
            }
        }
        let sr2 = sr;
        for t in self.tracks.iter_mut().filter(|t| t.used && t.kind == TrackKind::Audio) {
            if t.stretch.is_none() {
                t.stretch = Some(Box::new(super::stretch::Stretcher::new(sr2)));
            }
        }
    }

    /// Records the session before an edit for undo; consecutive edits with the same nonzero
    /// `kind` and `key` (a knob drag) make one step. Kind 0 always makes a new step.
    pub fn checkpoint(&mut self, kind: u32, key: u32) {
        self.auto_on_edit(kind, key);
        if self.undo_group > 0 {
            if self.undo_group_taken {
                return;
            }
            self.undo_group_taken = true;
        }
        if kind != 0 && self.last_edit == (kind, key) {
            return;
        }
        self.last_edit = (kind, key);
        let snap = self.snapshot(0);
        self.next_cmd = self.next_cmd.wrapping_add(1);
        self.undo.push(Snap { id: self.next_cmd, ..snap });
        if self.undo.len() > UNDO_DEPTH {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    fn snapshot(&mut self, id: u32) -> Snap {
        let patches = (0..MAX_TRACKS).map(|i| self.patch_of(i)).collect();
        Snap { id, doc: self.write_doc(false), patches }
    }

    fn restore(&mut self, s: Snap) {
        if let Some((d, _)) = parse(&s.doc) {
            self.apply(d, s.patches);
            self.auto_from_doc(&s.doc);
            self.console_from_doc(&s.doc);
            self.takes_from_doc(&s.doc);
            self.xfade_from_doc(&s.doc);
        }
    }

    /// Steps back one edit; returns its command id, or -1 when there is nothing to undo.
    pub fn undo(&mut self) -> i64 {
        let Some(s) = self.undo.pop() else { return -1 };
        let cur = self.snapshot(s.id);
        self.redo.push(cur);
        let id = s.id;
        self.restore(s);
        self.last_edit = (u32::MAX, u32::MAX);
        id as i64
    }

    pub fn redo(&mut self) -> i64 {
        let Some(s) = self.redo.pop() else { return -1 };
        let cur = self.snapshot(s.id);
        self.undo.push(cur);
        let id = s.id;
        self.restore(s);
        self.last_edit = (u32::MAX, u32::MAX);
        id as i64
    }

    /// Opens (`true`) or closes an undo group: every edit made while a group is open belongs to
    /// one undo step.
    pub fn undo_group(&mut self, open: bool) {
        if open {
            if self.undo_group == 0 {
                self.undo_group_taken = false;
            }
            self.undo_group += 1;
        } else {
            self.undo_group = self.undo_group.saturating_sub(1);
            if self.undo_group == 0 && self.undo_group_taken {
                self.undo_group_taken = false;
                self.last_edit = (u32::MAX, u32::MAX);
            }
        }
    }

    /// Forgets the undo and redo history.
    pub fn undo_clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.last_edit = (u32::MAX, u32::MAX);
        self.undo_group = 0;
        self.undo_group_taken = false;
    }

    pub fn undo_depth(&self) -> (usize, usize) {
        (self.undo.len(), self.redo.len())
    }

    /// Command id of the newest undo step (0 when none).
    pub fn last_command(&self) -> u32 {
        self.undo.last().map_or(0, |s| s.id)
    }
}

impl FxChain {
    /// Sets the chain to an empty chain plus `diffs` without clearing its buffers.
    pub fn assign(&mut self, diffs: &[(u32, f32)]) {
        let mut p = empty_params();
        let mut sc: Vec<(u32, f32)> = Vec::new();
        for &(id, v) in diffs {
            if (SC_ID_BASE..SC_ID_BASE + SC_LEN as u32).contains(&id) {
                sc.push((id, v));
            } else {
                p.set_id(id, v);
            }
        }
        let same_sc = match &self.rack {
            Some(r) => (0..SC_LEN).all(|i| {
                let id = SC_ID_BASE + i as u32;
                let want = sc.iter().find(|e| e.0 == id).map_or(SC_DEFS[i].2, |e| e.1);
                r.sc.get(id).to_bits() == want.to_bits()
            }),
            None => sc.is_empty(),
        };
        let same_p = FX_IDS.iter().all(|&(a, b)| (a..=b).all(|id| p.get_id(id).map(f32::to_bits) == self.params.get_id(id).map(f32::to_bits)));
        if same_p && same_sc {
            return;
        }
        if !diffs.is_empty() {
            self.ensure_rack();
        }
        if !same_sc {
            if let Some(r) = &mut self.rack {
                r.sc.reset_params();
                for &(id, v) in &sc {
                    r.sc.set(id, v);
                }
            }
        }
        self.set_params(p);
    }
}
