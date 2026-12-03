//! Compact binary session documents (save / load) and the undo / redo history built on them.

use super::clips::{AudioClip, MidiClip, Note, WarpMarker, WarpMode};
use super::fxchain::{empty_params, FxChain};
use super::sampler::{Keyed, Pad, NUM_PADS};
use super::strip::Strip;
use super::{ClipRef, Placement, Session, TrackKind, MAX_CLIPS, MAX_PLACEMENTS, MAX_TRACKS};
use crate::sidechain::{SC_DEFS, SC_ID_BASE, SC_LEN};
use std::sync::Arc;

pub const DOC_MAGIC: &[u8; 4] = b"BSS1";
pub const UNDO_DEPTH: usize = 64;

const FX_IDS: [(u32, u32); 4] = [(270, 287), (1400, 1431), (1440, 1484), (2000, 2199)];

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
    w.u32(diffs.len() as u32);
    for (id, v) in diffs {
        w.u32(id);
        w.f32(v);
    }
}

fn get_chain(r: &mut R) -> Option<Vec<(u32, f32)>> {
    let n = r.count(4096)?;
    let mut v = Vec::with_capacity(n);
    for _ in 0..n {
        v.push((r.u32()?, r.f32()?));
    }
    Some(v)
}

fn put_sampler(w: &mut W, t: &super::Track) {
    let s = &t.sampler;
    w.b(s.keyed_mode);
    for p in &s.pads {
        w.i32(p.sample);
        for v in [p.gain, p.pan, p.pitch, p.start, p.end] {
            w.f32(v);
        }
        w.b(p.reverse);
        w.u8(p.choke);
    }
    let k = &s.keyed;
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
            notes.push(Note { start, len, pitch, vel, mute });
        }
    }
    notes.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.pitch.cmp(&b.pitch)));
    Some(MidiClip { notes, length, looped })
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
    w.b(c.gap_loop);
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
    c.gap_loop = r.b()?;
    c.slice_fade = r.f32()?.clamp(0.0005, 0.1);
    c.rebuild_slices();
    Some(c)
}

struct TrackDoc {
    used: bool,
    kind: TrackKind,
    strip: Strip,
    chain: Vec<(u32, f32)>,
    sampler: Option<(bool, [Pad; NUM_PADS], Keyed)>,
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
        _ => return None,
    })
}

fn parse(b: &[u8]) -> Option<(Doc, Vec<SampleRef>)> {
    let mut r = R { b, i: 0 };
    if r.take(4)? != DOC_MAGIC {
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
        let used = r.b()?;
        if !used {
            tracks.push(TrackDoc { used, kind: TrackKind::Audio, strip: Strip::default(), chain: Vec::new(), sampler: None, placements: Vec::new(), patch: None, frozen: None });
            continue;
        }
        let kind = kind_from(r.u8()?)?;
        if ti == 0 && kind != TrackKind::Synth {
            return None;
        }
        let mut strip = Strip::default();
        get_strip(&mut r, &mut strip)?;
        let chain = get_chain(&mut r)?;
        let sampler = Some(get_sampler(&mut r)?);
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
        tracks.push(TrackDoc { used, kind, strip, chain, sampler, placements, patch, frozen });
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
    Some((Doc { next_pid, loop_on, loop_start, loop_end, metro, tracks, sends, midi, audio }, refs))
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
            put_sampler(&mut w, t);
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
                ids.extend(t.sampler.pads.iter().map(|p| p.sample));
                ids.push(t.sampler.keyed.sample);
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
        self.undo.clear();
        self.redo.clear();
        self.last_edit = (u32::MAX, u32::MAX);
        true
    }

    fn apply(&mut self, d: Doc, patches: Vec<Option<Arc<str>>>) {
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
                    t.sampler.panic();
                    t.synth = None;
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
            if let Some((keyed_mode, pads, keyed)) = td.sampler {
                if t.sampler.keyed_mode != keyed_mode {
                    t.sampler.panic();
                }
                t.sampler.keyed_mode = keyed_mode;
                t.sampler.pads = pads;
                t.sampler.keyed = keyed;
            }
            t.placements = td.placements;
            t.sort();
            if t.frozen != td.frozen {
                t.frozen = td.frozen;
                t.sampler.panic();
                t.n_active = 0;
            }
            if ti > 0 && td.kind == TrackKind::Synth {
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
        self.jump = true;
    }

    /// Records the session before an edit for undo; consecutive edits with the same nonzero
    /// `kind` and `key` (a knob drag) make one step. Kind 0 always makes a new step.
    pub fn checkpoint(&mut self, kind: u32, key: u32) {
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
