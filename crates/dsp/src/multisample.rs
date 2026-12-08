//! Multisample oscillator mode: an instrument is a zone table (key and velocity range, root key,
//! transpose, tune, gain, pan, playback region, loop and amplitude envelope per zone) over samples that
//! arrive in chunks between audio blocks. A note picks its zones at note-on; a zone whose sample has not
//! fully arrived stays silent for that note. Each oscillator holds one instrument; an oscillator without
//! one keeps the built-in key-zoned banks older patches used.
//!
//! Envelope shape follows the SFZ 1 amplitude envelope as published at sfzformat.com: linear attack,
//! decay and release that fall multiplicatively (here to -60 dB of the step at the stage time).

use crate::fx::sync;
use core::sync::atomic::{AtomicU32, Ordering};

/// Zones per instrument and samples per instrument.
pub const MAX_ZONES: usize = 1024;
pub const MAX_SAMPLES: usize = 1024;
/// Zones one note can sound at once (SFZ plays every region that matches; more are left out).
pub const MAX_LAYERS: usize = 4;
/// PCM held per instrument: 32 MiB, i.e. 16 Mi 16-bit samples (about three minutes of mono 44.1 kHz).
/// Three oscillators can hold 96 MiB in the audio heap at most, which a mid-range phone keeps.
pub const MAX_INSTRUMENT_BYTES: usize = 32 << 20;
/// Oscillators that hold an instrument.
pub const SLOTS: usize = 3;
/// Floats per zone record (see `Zone::from_record`).
pub const ZONE_FLOATS: usize = 26;
/// Floats per zone record before round robins and velocity tracking were read (stored heads `MSH1`).
pub const ZONE_FLOATS_V1: usize = 21;
/// Multisample parameters: 12 per oscillator from 5700 (5700..=5735).
pub const PARAM_BASE: u32 = 5700;
pub const PARAM_STRIDE: u32 = 12;
pub const PARAM_END: u32 = PARAM_BASE + PARAM_STRIDE * SLOTS as u32 - 1;
/// Longest envelope stage the override knobs reach, in milliseconds.
pub const MAX_STAGE_MS: f32 = 32_000.0;
/// TIMBRE reach in semitones either way.
pub const TIMBRE_RANGE: f32 = 24.0;
/// Steps of -60 dB per stage time for decay and release.
const LN_1000: f32 = 6.907_755;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum LoopMode {
    /// Plays from the start to the end, or until the note's release ends it.
    NoLoop = 0,
    /// Plays from the start to the end; note-off is ignored.
    OneShot = 1,
    /// Loops from the first time it reaches the loop end, through the release.
    Continuous = 2,
    /// Loops while the note is held, then plays on to the end.
    Sustain = 3,
}

impl LoopMode {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::OneShot,
            2 => Self::Continuous,
            3 => Self::Sustain,
            _ => Self::NoLoop,
        }
    }
}

/// Amplitude envelope in seconds (sustain 0..1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AmpEg {
    pub delay: f32,
    pub attack: f32,
    pub hold: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
}

impl Default for AmpEg {
    /// The SFZ defaults: no delay, attack, hold or decay, full sustain, 1 ms release.
    fn default() -> Self {
        AmpEg {
            delay: 0.0,
            attack: 0.0,
            hold: 0.0,
            decay: 0.0,
            sustain: 1.0,
            release: 0.001,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zone {
    pub lokey: u8,
    pub hikey: u8,
    pub lovel: u8,
    pub hivel: u8,
    /// The key that plays the sample at its recorded speed (`pitch_keycenter`).
    pub keycenter: u8,
    pub transpose: i8,
    /// Cents.
    pub tune: f32,
    /// Linear gain from the zone volume in dB.
    pub gain: f32,
    /// -1..1.
    pub pan: f32,
    pub sample: u16,
    /// Playback region in frames, `end` exclusive.
    pub offset: u32,
    pub end: u32,
    pub loop_mode: LoopMode,
    /// Loop in frames, `loop_end` exclusive; empty when the zone has none.
    pub loop_start: u32,
    pub loop_end: u32,
    pub eg: AmpEg,
    /// Round robin: the zone plays on note `seq_position` (1-based) of every `seq_length` it matches.
    pub seq_length: u8,
    pub seq_position: u8,
    /// Random range: the zone plays when the note's draw (0..1) falls in `lorand..hirand`.
    pub lorand: f32,
    pub hirand: f32,
    /// Velocity tracking -1..1 (`amp_veltrack` / 100).
    pub veltrack: f32,
}

impl Zone {
    /// [lokey, hikey, lovel, hivel, keycenter, transpose, tune ct, volume dB, pan -100..100, sample,
    /// offset, end (exclusive, 0 = sample end), loop mode, loop start, loop end (exclusive), delay s,
    /// attack s, hold s, decay s, sustain %, release s, seq length, seq position, lorand, hirand,
    /// velocity tracking %]. A record of `ZONE_FLOATS_V1` floats has no round robin and no velocity
    /// tracking; a sequence length below 2 or an empty random range plays on every note.
    pub fn from_record(r: &[f32]) -> Option<Zone> {
        if r.len() < ZONE_FLOATS_V1 || r.iter().any(|v| !v.is_finite()) {
            return None;
        }
        let extra = |k: usize, default: f32| r.get(k).copied().filter(|_| r.len() >= ZONE_FLOATS).unwrap_or(default);
        let seq_length = extra(21, 1.0).round().clamp(1.0, 100.0) as u8;
        let seq_position = (extra(22, 1.0).round().clamp(1.0, 100.0) as u8).min(seq_length);
        let (mut lorand, mut hirand) = (extra(23, 0.0).clamp(0.0, 1.0), extra(24, 1.0).clamp(0.0, 1.0));
        if hirand <= lorand {
            (lorand, hirand) = (0.0, 1.0);
        }
        let key = |v: f32| v.round().clamp(0.0, 127.0) as u8;
        let frames = |v: f32| v.max(0.0).min(u32::MAX as f32) as u32;
        let secs = |v: f32| v.clamp(0.0, 100.0);
        let (lokey, hikey) = (key(r[0]), key(r[1]));
        let (lovel, hivel) = (key(r[2]).max(1), key(r[3]).max(1));
        if lokey > hikey || lovel > hivel || r[9] < 0.0 || r[9] as usize >= MAX_SAMPLES {
            return None;
        }
        Some(Zone {
            lokey,
            hikey,
            lovel,
            hivel,
            keycenter: key(r[4]),
            transpose: r[5].round().clamp(-127.0, 127.0) as i8,
            tune: r[6].clamp(-100.0, 100.0),
            gain: crate::math::db_to_lin(r[7].clamp(-144.0, 24.0)),
            pan: (r[8] / 100.0).clamp(-1.0, 1.0),
            sample: r[9] as u16,
            offset: frames(r[10]),
            end: frames(r[11]),
            loop_mode: LoopMode::from_u8(r[12].max(0.0) as u8),
            loop_start: frames(r[13]),
            loop_end: frames(r[14]),
            eg: AmpEg {
                delay: secs(r[15]),
                attack: secs(r[16]),
                hold: secs(r[17]),
                decay: secs(r[18]),
                sustain: (r[19] / 100.0).clamp(0.0, 1.0),
                release: secs(r[20]),
            },
            seq_length,
            seq_position,
            lorand,
            hirand,
            veltrack: (extra(25, 0.0) / 100.0).clamp(-1.0, 1.0),
        })
    }

    /// Gain of the zone's own velocity tracking for a note at `vel` (0..1): velocity squared at 100 %,
    /// inverted below 0 %.
    #[inline]
    pub fn vel_gain(&self, vel: f32) -> f32 {
        let v2 = vel.clamp(0.0, 1.0).powi(2);
        if self.veltrack >= 0.0 {
            1.0 - self.veltrack * (1.0 - v2)
        } else {
            1.0 + self.veltrack * v2
        }
    }

    /// Whether the zone sounds for the note that is its `count`-th match (from 0) and drew `rand`.
    #[inline]
    pub fn plays(&self, count: u32, rand: f32) -> bool {
        let seq_ok = self.seq_length < 2 || count % self.seq_length as u32 == self.seq_position as u32 - 1;
        let rand_ok = rand >= self.lorand && (rand < self.hirand || self.hirand >= 1.0);
        seq_ok && rand_ok
    }

    /// Whether the zone plays `key` at `vel` (1..127).
    #[inline]
    pub fn takes(&self, key: u8, vel: u8) -> bool {
        (self.lokey..=self.hikey).contains(&key) && (self.lovel..=self.hivel).contains(&vel)
    }

    /// The MIDI pitch at which the sample plays at its recorded speed.
    #[inline]
    pub fn root_pitch(&self) -> f32 {
        self.keycenter as f32 - self.transpose as f32 - self.tune * 0.01
    }
}

/// Sample frames, interleaved: 16-bit where the source was, else float.
#[derive(Clone, Debug)]
pub enum Pcm {
    I16(Vec<i16>),
    F32(Vec<f32>),
}

#[derive(Clone, Debug)]
pub struct MsSample {
    pcm: Pcm,
    pub channels: usize,
    pub frames: usize,
    pub rate: f32,
    /// Frames received so far; the sample plays once all have arrived.
    filled: usize,
}

impl MsSample {
    fn empty() -> Self {
        MsSample {
            pcm: Pcm::F32(Vec::new()),
            channels: 1,
            frames: 0,
            rate: 0.0,
            filled: 0,
        }
    }

    #[inline]
    pub fn ready(&self) -> bool {
        self.frames > 0 && self.filled >= self.frames
    }

    pub fn bytes(&self) -> usize {
        match &self.pcm {
            Pcm::I16(v) => v.len() * 2,
            Pcm::F32(v) => v.len() * 4,
        }
    }

    #[inline(always)]
    fn at(&self, frame: usize, ch: usize) -> f32 {
        let i = frame * self.channels + ch.min(self.channels - 1);
        match &self.pcm {
            Pcm::I16(v) => v[i] as f32 * (1.0 / 32768.0),
            Pcm::F32(v) => v[i],
        }
    }

    /// Linear read of channel `ch` between frames `i0` and `i1` (both in range).
    #[inline(always)]
    pub fn lerp(&self, i0: usize, i1: usize, frac: f32, ch: usize) -> f32 {
        let a = self.at(i0, ch);
        a + (self.at(i1, ch) - a) * frac
    }

    /// Band-limited read of both channels (a mono sample gives the same value twice) at frame `pos`,
    /// moving `stretch` frames per output sample; `map` turns a kernel tap into a frame in range.
    #[inline(always)]
    pub fn read(&self, pos: f64, stretch: f32, map: impl Fn(i64) -> usize) -> (f32, f32) {
        match &self.pcm {
            Pcm::I16(v) => read_frames(v, self.channels, pos, stretch, map, |s| s as f32 * (1.0 / 32768.0)),
            Pcm::F32(v) => read_frames(v, self.channels, pos, stretch, map, |s| s),
        }
    }

    /// One channel as floats (for Switch to Single Sample and the display).
    pub fn channel_mix(&self, from: usize, to: usize) -> Vec<f32> {
        let to = to.min(self.frames);
        (from.min(to)..to)
            .map(|f| {
                let s: f32 = (0..self.channels).map(|c| self.at(f, c)).sum();
                s / self.channels as f32
            })
            .collect()
    }
}

#[inline(always)]
fn read_frames<T: Copy>(
    v: &[T],
    ch: usize,
    pos: f64,
    stretch: f32,
    map: impl Fn(i64) -> usize,
    conv: impl Fn(T) -> f32,
) -> (f32, f32) {
    let (mut l, mut r) = (0.0_f32, 0.0_f32);
    let sum = crate::sample_read::taps(pos, stretch, |i, w| {
        let f = map(i) * ch;
        l += conv(v[f]) * w;
        if ch > 1 {
            r += conv(v[f + 1]) * w;
        }
    });
    if ch > 1 {
        (l / sum, r / sum)
    } else {
        (l / sum, l / sum)
    }
}

/// Per-zone round robin counters, advanced from the audio thread through a shared instrument.
#[derive(Debug, Default)]
pub struct SeqCounters(Vec<AtomicU32>);

impl Clone for SeqCounters {
    fn clone(&self) -> Self {
        SeqCounters(
            self.0
                .iter()
                .map(|c| AtomicU32::new(c.load(Ordering::Relaxed)))
                .collect(),
        )
    }
}

/// A loaded instrument: its zones, samples and the identity a patch refers to it by.
#[derive(Clone, Debug)]
pub struct Instrument {
    pub zones: Vec<Zone>,
    seq: SeqCounters,
    pub samples: Vec<MsSample>,
    pub name: String,
    pub hash: u64,
    bytes: usize,
}

impl Instrument {
    /// The zones a new note at `key` and `vel` sounds, with `rand` its random draw (0..1): every zone
    /// that matches advances its round robin count, and plays when its sequence position and random
    /// range take this note. At most `MAX_LAYERS`, in table order; returns how many.
    pub fn pick_note(&self, key: u8, vel: u8, rand: f32, out: &mut [u16; MAX_LAYERS]) -> usize {
        let mut n = 0;
        for (i, z) in self.zones.iter().enumerate() {
            if !z.takes(key, vel) {
                continue;
            }
            let count = match self.seq.0.get(i) {
                Some(c) if z.seq_length > 1 => c.fetch_add(1, Ordering::Relaxed),
                _ => 0,
            };
            if n < MAX_LAYERS && z.plays(count, rand) {
                out[n] = i as u16;
                n += 1;
            }
        }
        n
    }

    /// Zones playing `key` at `vel` in table order, at most `MAX_LAYERS`; returns how many.
    pub fn pick(&self, key: u8, vel: u8, out: &mut [u16; MAX_LAYERS]) -> usize {
        let mut n = 0;
        for (i, z) in self.zones.iter().enumerate() {
            if n == MAX_LAYERS {
                break;
            }
            if z.takes(key, vel) {
                out[n] = i as u16;
                n += 1;
            }
        }
        n
    }

    /// (frames received, frames expected) across all samples.
    pub fn progress(&self) -> (usize, usize) {
        self.samples
            .iter()
            .fold((0, 0), |(a, b), s| (a + s.filled.min(s.frames), b + s.frames))
    }
}

/// The instruments of OSC A, B and C. `gen` changes whenever a slot's instrument is replaced, so a
/// sounding note started on the previous one fades out instead of reading the new tables.
#[derive(Clone, Debug, Default)]
pub struct Instruments {
    slots: [Option<Instrument>; SLOTS],
    gen: [u32; SLOTS],
    /// The instrument arriving through transfer messages, and why the last message was refused.
    rx: crate::transfer::InstrumentRx,
    refusal: &'static str,
}

impl Instrument {
    /// An instrument of these zones (`records` holds `ZONE_FLOATS` floats per zone; invalid records
    /// are skipped) whose `samples` samples have not arrived yet.
    pub fn new(records: &[f32], samples: usize, name: &str, hash: u64) -> Instrument {
        let samples = samples.min(MAX_SAMPLES);
        let zones: Vec<Zone> = records
            .chunks_exact(ZONE_FLOATS)
            .take(MAX_ZONES)
            .filter_map(Zone::from_record)
            .filter(|z| (z.sample as usize) < samples)
            .collect();
        Instrument {
            seq: SeqCounters((0..zones.len()).map(|_| AtomicU32::new(0)).collect()),
            zones,
            samples: (0..samples).map(|_| MsSample::empty()).collect(),
            name: name.chars().take(96).collect(),
            hash,
            bytes: 0,
        }
    }

    /// Makes room for sample `index`: `frames` frames of `channels` (1 or 2) at `rate`, kept as 16-bit
    /// when `int16`. False when the instrument would pass `MAX_INSTRUMENT_BYTES` or the arguments are
    /// out of range.
    pub fn sample_begin(&mut self, index: usize, frames: usize, channels: usize, rate: f32, int16: bool) -> bool {
        if !(1..=2).contains(&channels)
            || index >= self.samples.len()
            || frames == 0
            || !(rate.is_finite() && rate >= 1000.0)
        {
            return false;
        }
        let bytes = frames
            .saturating_mul(channels)
            .saturating_mul(if int16 { 2 } else { 4 });
        let held = self.bytes - self.samples[index].bytes();
        if held.saturating_add(bytes) > MAX_INSTRUMENT_BYTES {
            return false;
        }
        let n = frames * channels;
        self.samples[index] = MsSample {
            pcm: if int16 {
                Pcm::I16(vec![0; n])
            } else {
                Pcm::F32(vec![0.0; n])
            },
            channels,
            frames,
            rate,
            filled: 0,
        };
        self.bytes = held + bytes;
        true
    }

    /// Copies interleaved float frames into sample `index` from frame `at`; returns the frames held.
    pub fn sample_data(&mut self, index: usize, at: usize, data: &[f32]) -> usize {
        let Some(s) = self.samples.get_mut(index) else {
            return 0;
        };
        if s.frames == 0 || at > s.frames {
            return s.filled;
        }
        let from = at * s.channels;
        let room = s.frames * s.channels - from;
        let n = data.len().min(room) / s.channels * s.channels;
        let clean = |v: &f32| if v.is_finite() { v.clamp(-4.0, 4.0) } else { 0.0 };
        match &mut s.pcm {
            Pcm::I16(v) => {
                for (o, x) in v[from..from + n].iter_mut().zip(data) {
                    *o = (clean(x) * 32768.0).round().clamp(-32768.0, 32767.0) as i16;
                }
            }
            Pcm::F32(v) => {
                for (o, x) in v[from..from + n].iter_mut().zip(data) {
                    *o = clean(x);
                }
            }
        }
        // chunks arrive in order; a gap leaves the sample unready
        if at <= s.filled {
            s.filled = s.filled.max(at + n / s.channels);
        }
        s.filled
    }

    /// Copies interleaved little-endian frames (16-bit or float, as the sample was begun) into sample
    /// `index` from frame `at`, exactly; false when they do not fit or are in the other format.
    pub fn sample_bytes(&mut self, index: usize, at: usize, bytes: &[u8]) -> bool {
        let Some(s) = self.samples.get_mut(index) else {
            return false;
        };
        let width = match s.pcm {
            Pcm::I16(_) => 2,
            Pcm::F32(_) => 4,
        };
        let values = bytes.len() / width;
        if bytes.len() % (width * s.channels) != 0 || at * s.channels + values > s.frames * s.channels {
            return false;
        }
        let from = at * s.channels;
        match &mut s.pcm {
            Pcm::I16(v) => {
                for (o, c) in v[from..from + values].iter_mut().zip(bytes.chunks_exact(2)) {
                    *o = i16::from_le_bytes([c[0], c[1]]);
                }
            }
            Pcm::F32(v) => {
                for (o, c) in v[from..from + values].iter_mut().zip(bytes.chunks_exact(4)) {
                    let x = f32::from_le_bytes([c[0], c[1], c[2], c[3]]);
                    *o = if x.is_finite() { x.clamp(-4.0, 4.0) } else { 0.0 };
                }
            }
        }
        if at <= s.filled {
            s.filled = s.filled.max(at + values / s.channels);
        }
        true
    }

    /// Whether every sample with frames has all of them.
    pub fn complete(&self) -> bool {
        self.samples.iter().all(|s| s.frames == 0 || s.ready())
    }
}

impl Instruments {
    #[inline]
    pub fn get(&self, slot: usize) -> Option<&Instrument> {
        self.slots.get(slot).and_then(Option::as_ref)
    }

    #[inline]
    pub fn generation(&self, slot: usize) -> u32 {
        self.gen.get(slot).copied().unwrap_or(0)
    }

    /// Puts `inst` in the slot; a note still on the previous one fades out.
    pub fn install(&mut self, slot: usize, inst: Instrument) {
        if slot < SLOTS {
            self.slots[slot] = Some(inst);
            self.gen[slot] = self.gen[slot].wrapping_add(1);
        }
    }

    /// Replaces the slot's instrument with an empty-sampled one of these zones (see
    /// `Instrument::new`). Returns the zones kept.
    pub fn begin(&mut self, slot: usize, records: &[f32], samples: usize, name: &str, hash: u64) -> usize {
        if slot >= SLOTS {
            return 0;
        }
        let inst = Instrument::new(records, samples, name, hash);
        let n = inst.zones.len();
        self.install(slot, inst);
        n
    }

    /// Clears the slot: the oscillator plays the built-in banks again.
    pub fn clear(&mut self, slot: usize) {
        if slot < SLOTS && self.slots[slot].take().is_some() {
            self.gen[slot] = self.gen[slot].wrapping_add(1);
        }
    }

    /// See `Instrument::sample_begin`.
    pub fn sample_begin(
        &mut self,
        slot: usize,
        index: usize,
        frames: usize,
        channels: usize,
        rate: f32,
        int16: bool,
    ) -> bool {
        self.slots
            .get_mut(slot)
            .and_then(Option::as_mut)
            .is_some_and(|i| i.sample_begin(index, frames, channels.clamp(1, 2), rate, int16))
    }

    /// See `Instrument::sample_data`.
    pub fn sample_data(&mut self, slot: usize, index: usize, at: usize, data: &[f32]) -> usize {
        self.slots
            .get_mut(slot)
            .and_then(Option::as_mut)
            .map_or(0, |i| i.sample_data(index, at, data))
    }

    /// Applies one transfer message (`transfer::InstrumentRx`): `Ok(Some(slot))` when it completed an
    /// instrument and installed it there, `Ok(None)` while one is arriving, `Err(reason)` when it was
    /// refused (the transfer is dropped; the instruments playing are untouched).
    pub fn apply(&mut self, msg: &[u8]) -> Result<Option<usize>, &'static str> {
        let mut rx = core::mem::take(&mut self.rx);
        let r = rx.apply(msg, self);
        self.rx = rx;
        if let Err(e) = r {
            self.refusal = e;
        }
        r
    }

    /// Why the last message was refused.
    pub fn refusal(&self) -> &'static str {
        self.refusal
    }

    /// (slot, fraction arrived) of the instrument arriving, if any.
    pub fn receiving(&self) -> Option<(usize, f32)> {
        self.rx.progress()
    }
}

/// Multisample knobs of one oscillator (ids `PARAM_BASE + 12 * osc + k`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MsParams {
    /// k 0: the knobs replace the envelope of every zone.
    pub override_env: bool,
    /// k 1: ms.
    pub delay_ms: f32,
    /// k 2, 3: DELAY in tempo divisions (`fx::sync::SYNC_BEATS` index).
    pub delay_sync: bool,
    pub delay_div: u8,
    /// k 4..8: A, H, D (ms), S (0..1), R (ms).
    pub attack_ms: f32,
    pub hold_ms: f32,
    pub decay_ms: f32,
    pub sustain: f32,
    pub release_ms: f32,
    /// k 9: VEL TRACK 0..1.
    pub vel_track: f32,
    /// k 10: RAND, random start across the zone's region, 0..1.
    pub rand: f32,
    /// k 11: TIMBRE in semitones: zones are chosen this far below the played key.
    pub timbre: f32,
}

impl Default for MsParams {
    fn default() -> Self {
        let eg = AmpEg::default();
        MsParams {
            override_env: false,
            delay_ms: eg.delay * 1000.0,
            delay_sync: false,
            delay_div: sync::DIV_EIGHTH as u8,
            attack_ms: eg.attack * 1000.0,
            hold_ms: eg.hold * 1000.0,
            decay_ms: eg.decay * 1000.0,
            sustain: eg.sustain,
            release_ms: eg.release * 1000.0,
            vel_track: 0.0,
            rand: 0.0,
            timbre: 0.0,
        }
    }
}

impl MsParams {
    pub fn set(&mut self, k: u32, v: f32) {
        let ms = |v: f32| v.clamp(0.0, MAX_STAGE_MS);
        match k {
            0 => self.override_env = v >= 0.5,
            1 => self.delay_ms = ms(v),
            2 => self.delay_sync = v >= 0.5,
            3 => self.delay_div = (v.max(0.0) as u8).min(sync::SYNC_LAST as u8),
            4 => self.attack_ms = ms(v),
            5 => self.hold_ms = ms(v),
            6 => self.decay_ms = ms(v),
            7 => self.sustain = v.clamp(0.0, 1.0),
            8 => self.release_ms = ms(v),
            9 => self.vel_track = v.clamp(0.0, 1.0),
            10 => self.rand = v.clamp(0.0, 1.0),
            _ => self.timbre = v.clamp(-TIMBRE_RANGE, TIMBRE_RANGE),
        }
    }

    pub fn get(&self, k: u32) -> f32 {
        let b = |x: bool| if x { 1.0 } else { 0.0 };
        match k {
            0 => b(self.override_env),
            1 => self.delay_ms,
            2 => b(self.delay_sync),
            3 => self.delay_div as f32,
            4 => self.attack_ms,
            5 => self.hold_ms,
            6 => self.decay_ms,
            7 => self.sustain,
            8 => self.release_ms,
            9 => self.vel_track,
            10 => self.rand,
            _ => self.timbre,
        }
    }

    /// The envelope a zone plays with: its own, or the knobs when OVERRIDE is on.
    pub fn envelope(&self, zone: &AmpEg, bpm: f32) -> AmpEg {
        if !self.override_env {
            return *zone;
        }
        let delay = if self.delay_sync {
            sync::sync_beats(self.delay_div as f32) * sync::beat_ms(bpm) * 0.001
        } else {
            self.delay_ms * 0.001
        };
        AmpEg {
            delay,
            attack: self.attack_ms * 0.001,
            hold: self.hold_ms * 0.001,
            decay: self.decay_ms * 0.001,
            sustain: self.sustain,
            release: self.release_ms * 0.001,
        }
    }

    /// Gain for a note at `vel` (0..1): full at VEL TRACK 0, velocity squared at 100 %.
    #[inline]
    pub fn vel_gain(&self, vel: f32) -> f32 {
        let v = vel.clamp(0.0, 1.0);
        1.0 - self.vel_track * (1.0 - v * v)
    }

    /// Velocity gain of `zone`: the VEL TRACK knob when it is up, else the zone's own tracking.
    #[inline]
    pub fn zone_vel_gain(&self, zone: &Zone, vel: f32) -> f32 {
        if self.vel_track > 0.0 {
            self.vel_gain(vel)
        } else {
            zone.vel_gain(vel)
        }
    }
}

/// Parameter `id` of `PARAM_BASE..=PARAM_END` -> (oscillator, k).
#[inline]
pub fn param_slot(id: u32) -> (usize, u32) {
    let off = id - PARAM_BASE;
    ((off / PARAM_STRIDE) as usize, off % PARAM_STRIDE)
}

const DELAY: u8 = 0;
const ATTACK: u8 = 1;
const HOLD: u8 = 2;
const DECAY: u8 = 3;
const SUSTAIN: u8 = 4;
const RELEASE: u8 = 5;
const DONE: u8 = 6;

/// One zone's amplitude envelope as it runs.
#[derive(Clone, Copy, Debug, Default)]
pub struct EgState {
    stage: u8,
    t: f32,
    level: f32,
    from: f32,
}

impl EgState {
    pub fn start(&mut self) {
        *self = EgState::default();
    }

    pub fn release(&mut self) {
        if self.stage < RELEASE {
            self.from = self.level;
            self.stage = RELEASE;
            self.t = 0.0;
        }
    }

    pub fn done(&self) -> bool {
        self.stage == DONE
    }

    /// The level for this sample, then one sample on.
    pub fn next(&mut self, eg: &AmpEg, dt: f32) -> f32 {
        // at most one pass per stage: zero-length stages fall straight through
        for _ in 0..=DONE {
            let t = self.t;
            match self.stage {
                DELAY if t < eg.delay => {
                    self.level = 0.0;
                    break;
                }
                ATTACK if t < eg.attack => {
                    self.level = t / eg.attack;
                    break;
                }
                HOLD if t < eg.hold => {
                    self.level = 1.0;
                    break;
                }
                DECAY if t < eg.decay => {
                    let s = eg.sustain;
                    self.level = s + (1.0 - s) * (-t * LN_1000 / eg.decay).exp();
                    break;
                }
                SUSTAIN => {
                    self.level = eg.sustain;
                    break;
                }
                RELEASE if t < eg.release => {
                    self.level = self.from * (-t * LN_1000 / eg.release).exp();
                    break;
                }
                RELEASE | DONE => {
                    self.stage = DONE;
                    self.level = 0.0;
                    break;
                }
                _ => {
                    self.stage += 1;
                    self.t = 0.0;
                }
            }
        }
        self.t += dt;
        self.level
    }
}

/// One zone a note plays: where each unison voice is and its envelope.
#[derive(Clone, Copy, Debug)]
pub struct MsLayer {
    pub zone: u16,
    pub pos: [f64; crate::osc::MAX_UNISON],
    pub done: [bool; crate::osc::MAX_UNISON],
    pub eg: EgState,
    pub env: AmpEg,
    /// Velocity gain of the note on this zone.
    pub vel_gain: f32,
}

impl Default for MsLayer {
    fn default() -> Self {
        MsLayer {
            zone: 0,
            pos: [0.0; crate::osc::MAX_UNISON],
            done: [true; crate::osc::MAX_UNISON],
            eg: EgState::default(),
            env: AmpEg::default(),
            vel_gain: 1.0,
        }
    }
}

/// Multisample state of one oscillator of one voice.
#[derive(Clone, Copy, Debug, Default)]
pub struct MsVoice {
    pub layers: [MsLayer; MAX_LAYERS],
    pub n: usize,
    /// Instrument generation the layers were picked from.
    pub gen: u32,
    /// Zones are picked on the first sample after note-on.
    pub fresh: bool,
    pub released: bool,
    pub vel_gain: f32,
    /// The zone last picked (first layer), -1 for none.
    pub last_zone: i32,
    /// Fade of a note whose instrument was replaced: from its last output to silence.
    pub fade: f32,
    pub last_out: (f32, f32),
    /// Key, velocity (0..1) and gate the engine hands over every sample.
    pub key: u8,
    pub vel: f32,
    pub held: bool,
}

/// Key used for zone lookup: the played key moved down by TIMBRE (the pitch still follows the key).
#[inline]
pub fn lookup_key(key: u8, timbre: f32) -> u8 {
    (key as f32 - timbre.round()).clamp(0.0, 127.0) as u8
}

/// MIDI velocity 1..127 of a 0..1 velocity.
#[inline]
pub fn midi_vel(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 127.0).round().clamp(1.0, 127.0) as u8
}

/// Longest sample Switch to Single Sample keeps, in frames (the user sample slot's length).
pub const SINGLE_SAMPLE_MAX: usize = 262_144;
/// Floats per zone in `BassSynthEngine::ms_zone_view`.
pub const ZONE_VIEW_FLOATS: usize = 5;
/// Floats per rectangle of `BassSynthEngine::ms_view`, and its styles.
pub const VIEW_FLOATS: usize = 5;
pub const STYLE_WAITING: f32 = 0.0;
pub const STYLE_LOADED: f32 = 1.0;
pub const STYLE_LIT: f32 = 2.0;
pub const STYLE_WAVE: f32 = 3.0;
pub const STYLE_BAR_TRACK: f32 = 4.0;
pub const STYLE_BAR: f32 = 5.0;

impl crate::BassSynthEngine {
    /// Starts loading an instrument into oscillator `slot` (see `Instruments::begin`); notes on it are
    /// silent in each zone until that zone's sample has arrived. Returns the zones kept.
    pub fn ms_begin(&mut self, slot: usize, records: &[f32], samples: usize, name: &str, hash: u64) -> usize {
        if slot >= SLOTS {
            return 0;
        }
        let n = self.sample_lib.multi.begin(slot, records, samples, name, hash);
        let s = crate::asset_ref::instrument_slot(slot);
        self.assets
            .loaded(&s, crate::asset_ref::AssetKind::Instrument, hash, Some(name));
        n
    }

    pub fn ms_sample_begin(
        &mut self,
        slot: usize,
        index: usize,
        frames: usize,
        channels: usize,
        rate: f32,
        int16: bool,
    ) -> bool {
        self.sample_lib
            .multi
            .sample_begin(slot, index, frames, channels, rate, int16)
    }

    pub fn ms_sample_data(&mut self, slot: usize, index: usize, at: usize, data: &[f32]) -> usize {
        self.sample_lib.multi.sample_data(slot, index, at, data)
    }

    /// (frames arrived, frames expected) of the slot's instrument.
    pub fn ms_progress(&self, slot: usize) -> (usize, usize) {
        self.sample_lib.multi.get(slot).map_or((0, 0), Instrument::progress)
    }

    /// The zone the newest sounding note picked on oscillator `slot`, -1 for none.
    pub fn ms_last_zone(&self, slot: usize) -> i32 {
        if slot >= SLOTS {
            return -1;
        }
        self.voices
            .iter()
            .filter(|v| v.active)
            .max_by_key(|v| v.age)
            .map_or(-1, |v| v.oscs[slot].ms.last_zone)
    }

    /// The zone map for the display: `ZONE_VIEW_FLOATS` per zone (lokey, hikey, lovel, hivel, 1 when
    /// its sample has arrived). Returns the zones written.
    pub fn ms_zone_view(&self, slot: usize, out: &mut [f32]) -> usize {
        let Some(inst) = self.sample_lib.multi.get(slot) else {
            return 0;
        };
        let mut n = 0;
        for (z, o) in inst.zones.iter().zip(out.chunks_exact_mut(ZONE_VIEW_FLOATS)) {
            let ready = inst.samples[z.sample as usize].ready();
            o.copy_from_slice(&[
                z.lokey as f32,
                z.hikey as f32,
                z.lovel as f32,
                z.hivel as f32,
                if ready { 1.0 } else { 0.0 },
            ]);
            n += 1;
        }
        n
    }

    /// Min / max pairs across `out.len() / 2` columns of zone `zone`'s playback region.
    pub fn ms_zone_wave(&self, slot: usize, zone: usize, out: &mut [f32]) -> bool {
        out.fill(0.0);
        let Some((z, smp)) = self
            .sample_lib
            .multi
            .get(slot)
            .and_then(|i| i.zones.get(zone).map(|z| (z, &i.samples[z.sample as usize])))
        else {
            return false;
        };
        if !smp.ready() {
            return false;
        }
        let end = if z.end == 0 {
            smp.frames
        } else {
            (z.end as usize).min(smp.frames)
        };
        let start = (z.offset as usize).min(end);
        let cols = out.len() / 2;
        let len = end - start;
        if cols == 0 || len == 0 {
            return false;
        }
        for c in 0..cols {
            let a = start + c * len / cols;
            let b = (start + (c + 1) * len / cols).max(a + 1).min(end);
            let (mut lo, mut hi) = (0.0_f32, 0.0_f32);
            for f in a..b {
                for ch in 0..smp.channels {
                    let v = smp.lerp(f, f, 0.0, ch);
                    lo = lo.min(v);
                    hi = hi.max(v);
                }
            }
            out[c * 2] = lo;
            out[c * 2 + 1] = hi;
        }
        true
    }

    /// Applies one transfer message from the page (see `transfer`): `Ok(true)` when it completed an
    /// instrument, which now plays and is recorded for patches; `Err(reason)` when it was refused.
    pub fn ms_apply(&mut self, msg: &[u8]) -> Result<bool, &'static str> {
        let Some(slot) = self.sample_lib.multi.apply(msg)? else {
            return Ok(false);
        };
        if let Some(inst) = self.sample_lib.multi.get(slot) {
            let (name, hash) = (inst.name.clone(), inst.hash);
            let s = crate::asset_ref::instrument_slot(slot);
            self.assets
                .loaded(&s, crate::asset_ref::AssetKind::Instrument, hash, Some(&name));
        }
        Ok(true)
    }

    /// The oscillator display in Multisample mode, as rectangles in pixels of a `w` x `h` display:
    /// `VIEW_FLOATS` per rectangle (x, y, width, height, style). Without `wave`, the zone map (keys
    /// left to right, velocity bottom to top; the zone of the newest note lit); with `wave`, the
    /// waveform of that zone in columns (the map while no note has picked a loaded zone). While an
    /// instrument arrives for this oscillator, the progress bar's track and fill come last.
    pub fn ms_view(&self, slot: usize, w: f32, h: f32, wave: bool, out: &mut [f32]) -> usize {
        let mut n = 0;
        let mut put = |r: [f32; VIEW_FLOATS], out: &mut [f32]| {
            if let Some(o) = out.get_mut(n * VIEW_FLOATS..(n + 1) * VIEW_FLOATS) {
                o.copy_from_slice(&r);
                n += 1;
            }
        };
        let (w, h) = (w.max(1.0), h.max(1.0));
        let last = self.ms_last_zone(slot);
        let cols = (w as usize).clamp(1, 512);
        let mut mm = vec![0.0_f32; cols * 2];
        let waved = wave && last >= 0 && self.ms_zone_wave(slot, last as usize, &mut mm);
        if waved {
            let cw = w / cols as f32;
            for c in 0..cols {
                let (lo, hi) = (mm[c * 2], mm[c * 2 + 1]);
                let top = h * 0.5 - hi.clamp(-1.0, 1.0) * h * 0.45;
                let height = ((hi - lo).clamp(0.0, 2.0) * h * 0.45).max(1.0);
                put([c as f32 * cw, top, cw.max(1.0), height, STYLE_WAVE], &mut *out);
            }
        } else if let Some(inst) = self.sample_lib.multi.get(slot) {
            let x = |k: f32| k / 128.0 * w;
            let y = |v: f32| h - v / 128.0 * h;
            for (i, z) in inst.zones.iter().enumerate() {
                let style = if i as i32 == last {
                    STYLE_LIT
                } else if inst.samples[z.sample as usize].ready() {
                    STYLE_LOADED
                } else {
                    STYLE_WAITING
                };
                let (x0, x1) = (x(z.lokey as f32), x(z.hikey as f32 + 1.0));
                let (y0, y1) = (y(z.hivel as f32 + 1.0), y(z.lovel as f32));
                put(
                    [x0, y0, (x1 - x0 - 1.0).max(1.0), (y1 - y0 - 1.0).max(1.0), style],
                    &mut *out,
                );
            }
        }
        if let Some((s, f)) = self.sample_lib.multi.receiving() {
            if s == slot {
                put([6.0, h - 6.0, (w - 12.0).max(1.0), 3.0, STYLE_BAR_TRACK], &mut *out);
                put([6.0, h - 6.0, (w - 12.0).max(0.0) * f, 3.0, STYLE_BAR], &mut *out);
            }
        }
        n
    }

    /// The source label of oscillator `slot` in Multisample mode and whether it names a missing asset.
    pub fn ms_label(&self, slot: usize) -> (String, bool) {
        let s = crate::asset_ref::instrument_slot(slot);
        let (mut text, missing) = match self.assets.get(&s) {
            None => ("BUILT-IN BANKS".to_string(), false),
            Some(e) if e.state == crate::asset_ref::AssetState::Missing => (format!("{} (missing)", e.r.name), true),
            Some(e) => (e.r.name.clone(), false),
        };
        if let Some((r, f)) = self.sample_lib.multi.receiving() {
            if r == slot {
                text = format!("loading {}%", (f * 100.0).round());
            }
        }
        (text, missing)
    }

    /// Switch to Single Sample: the zone oscillator `osc` last played becomes its user sample (mixed to
    /// mono, its playback region, at most `SINGLE_SAMPLE_MAX` frames) and the oscillator moves to Sample
    /// mode with that zone's root and loop. False when no note has picked a loaded zone.
    pub fn ms_to_single_sample(&mut self, osc: usize) -> bool {
        let zone = self.ms_last_zone(osc);
        let Some((z, smp)) = self.sample_lib.multi.get(osc).and_then(|i| {
            usize::try_from(zone)
                .ok()
                .and_then(|zi| i.zones.get(zi))
                .map(|z| (*z, &i.samples[z.sample as usize]))
        }) else {
            return false;
        };
        if !smp.ready() {
            return false;
        }
        let end = if z.end == 0 {
            smp.frames
        } else {
            (z.end as usize).min(smp.frames)
        };
        let start = (z.offset as usize).min(end);
        let end = end.min(start + SINGLE_SAMPLE_MAX);
        if end <= start + 16 {
            return false;
        }
        let data = smp.channel_mix(start, end);
        let rate = smp.rate;
        let len = data.len() as f32;
        // Periods of C2 the sample holds at its own rate: MIDI 36 at the root plays it unchanged
        self.load_user_sample(osc, &data, crate::math::midi_to_hz(36.0) * len / rate);
        let o = osc as u32;
        let smp_id = |k: u32| 2200 + o * 12 + k;
        let looped = matches!(z.loop_mode, LoopMode::Continuous | LoopMode::Sustain)
            && (z.loop_start as usize) >= start
            && (z.loop_end as usize) > z.loop_start as usize + 1
            && (z.loop_end as usize) <= end;
        let norm = |f: u32| ((f as usize).saturating_sub(start) as f32 / len).clamp(0.0, 1.0);
        let sets = [
            (101 + o * 20, crate::osc::OscMode::Sample as u8 as f32),
            (102 + o * 20, (crate::osc::NUM_BUILTIN_SAMPLES + osc) as f32),
            (smp_id(0), 0.0),
            (smp_id(1), 1.0),
            (
                smp_id(2),
                if looped {
                    crate::osc::SampleLoop::Forward as u8 as f32
                } else {
                    crate::osc::SampleLoop::OneShot as u8 as f32
                },
            ),
            (smp_id(3), if looped { norm(z.loop_start) } else { 0.0 }),
            (smp_id(4), if looped { norm(z.loop_end) } else { 1.0 }),
            (smp_id(5), 0.0),
            (smp_id(7), z.root_pitch().round()),
            (smp_id(11), 0.0),
        ];
        for (id, v) in sets {
            self.set_param(id, v);
        }
        true
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// One zone record over sample `s`.
    pub(crate) fn rec(lo: u8, hi: u8, lv: u8, hv: u8, center: u8, s: u16) -> Vec<f32> {
        let mut r = vec![0.0; ZONE_FLOATS];
        r[0] = lo as f32;
        r[1] = hi as f32;
        r[2] = lv as f32;
        r[3] = hv as f32;
        r[4] = center as f32;
        r[9] = s as f32;
        r[19] = 100.0;
        r[20] = 0.001;
        r
    }

    #[test]
    fn zones_are_chosen_by_key_and_velocity_in_table_order() {
        let mut recs = Vec::new();
        recs.extend(rec(0, 59, 1, 127, 48, 0));
        recs.extend(rec(60, 127, 1, 63, 72, 1));
        recs.extend(rec(60, 127, 64, 127, 72, 2));
        recs.extend(rec(60, 60, 64, 127, 60, 0));
        let mut ins = Instruments::default();
        assert_eq!(ins.begin(0, &recs, 3, "Piano", 7), 4);
        let i = ins.get(0).unwrap();
        let mut out = [0u16; MAX_LAYERS];
        assert_eq!(i.pick(40, 100, &mut out), 1);
        assert_eq!(out[0], 0);
        assert_eq!(i.pick(70, 30, &mut out), 1);
        assert_eq!(out[0], 1);
        assert_eq!(i.pick(70, 64, &mut out), 1);
        assert_eq!(out[0], 2);
        // both matching zones sound, in table order
        assert_eq!(i.pick(60, 127, &mut out), 2);
        assert_eq!(&out[..2], &[2, 3]);
        assert_eq!(lookup_key(60, 12.0), 48);
        assert_eq!(lookup_key(5, 12.0), 0);
        assert_eq!((midi_vel(0.0), midi_vel(1.0), midi_vel(0.5)), (1, 127, 64));
    }

    #[test]
    fn invalid_zone_records_are_skipped() {
        let mut recs = rec(70, 60, 1, 127, 60, 0);
        recs.extend(rec(0, 127, 1, 127, 60, 5));
        let mut bad = rec(0, 127, 1, 127, 60, 0);
        bad[6] = f32::NAN;
        recs.extend(bad);
        recs.extend(rec(0, 127, 1, 127, 60, 0));
        let mut ins = Instruments::default();
        assert_eq!(
            ins.begin(1, &recs, 2, "x", 0),
            1,
            "reversed key range, unknown sample and NaN skipped"
        );
    }

    #[test]
    fn samples_play_only_once_every_frame_has_arrived_and_keep_sixteen_bits() {
        let mut ins = Instruments::default();
        ins.begin(0, &rec(0, 127, 1, 127, 60, 0), 1, "x", 0);
        assert!(ins.sample_begin(0, 0, 4, 2, 44_100.0, true));
        assert!(!ins.get(0).unwrap().samples[0].ready());
        assert_eq!(ins.sample_data(0, 0, 0, &[0.5, -0.5, 0.25, -0.25]), 2);
        assert!(!ins.get(0).unwrap().samples[0].ready());
        // a chunk past a gap is held but does not complete the sample
        assert_eq!(ins.sample_data(0, 0, 3, &[1.0, 1.0]), 2);
        assert_eq!(ins.sample_data(0, 0, 2, &[0.125, -1.0, 1.0, 1.0]), 4);
        let s = &ins.get(0).unwrap().samples[0];
        assert!(s.ready());
        assert_eq!(s.bytes(), 16, "four stereo frames at two bytes");
        // 16-bit values a 16-bit source held come back exactly
        assert_eq!(s.lerp(1, 2, 0.0, 0), 0.25);
        assert_eq!(s.lerp(1, 2, 0.0, 1), -0.25);
        assert_eq!(s.lerp(1, 2, 1.0, 0), 0.125);
        assert_eq!(ins.get(0).unwrap().progress(), (4, 4));
    }

    #[test]
    fn an_instrument_stops_taking_samples_at_its_memory_cap() {
        let mut ins = Instruments::default();
        ins.begin(2, &rec(0, 127, 1, 127, 60, 0), 3, "x", 0);
        let half = MAX_INSTRUMENT_BYTES / 2 / 2;
        assert!(ins.sample_begin(2, 0, half, 1, 48_000.0, true));
        assert!(ins.sample_begin(2, 1, half, 1, 48_000.0, true));
        assert!(!ins.sample_begin(2, 2, 1, 1, 48_000.0, true), "over the cap");
        // replacing a sample frees what it held first
        assert!(ins.sample_begin(2, 1, half, 1, 48_000.0, true));
        assert!(!ins.sample_begin(9, 0, 4, 1, 48_000.0, true));
        assert!(!ins.sample_begin(2, 0, 4, 1, 100.0, true), "rate below 1 kHz");
    }

    #[test]
    fn replacing_an_instrument_moves_its_generation() {
        let mut ins = Instruments::default();
        let g = ins.generation(0);
        ins.begin(0, &rec(0, 127, 1, 127, 60, 0), 1, "a", 1);
        assert_ne!(ins.generation(0), g);
        let g = ins.generation(0);
        ins.clear(0);
        assert!(ins.get(0).is_none());
        assert_ne!(ins.generation(0), g);
    }

    #[test]
    fn the_envelope_runs_delay_linear_attack_hold_decay_sustain_and_release() {
        // one step of 2^-10 s; every stage a whole number of steps, so the clock is exact in f32
        const DT: f32 = 1.0 / 1024.0;
        let eg = AmpEg {
            delay: 2.0 * DT,
            attack: 4.0 * DT,
            hold: 2.0 * DT,
            decay: 10.0 * DT,
            sustain: 0.5,
            release: 10.0 * DT,
        };
        let mut st = EgState::default();
        st.start();
        let lv: Vec<f32> = (0..30).map(|_| st.next(&eg, DT)).collect();
        assert_eq!(&lv[..2], &[0.0, 0.0]);
        assert_eq!(&lv[2..6], &[0.0, 0.25, 0.5, 0.75], "linear attack");
        assert_eq!(&lv[6..9], &[1.0, 1.0, 1.0], "hold, then the decay starts at the peak");
        assert!(lv[9] < 1.0 && lv[9] > 0.5);
        assert!(lv[9] > lv[10], "decay falls");
        assert_eq!(lv[18], 0.5);
        assert_eq!(lv[29], 0.5);
        st.release();
        let first = st.next(&eg, DT);
        assert_eq!(first, 0.5);
        let mut last = first;
        for _ in 0..9 {
            let v = st.next(&eg, DT);
            assert!(v < last);
            last = v;
        }
        // a step before the release time the level is near 60 dB down, then silence
        assert!(last < 0.5 * 0.002, "{last}");
        assert_eq!(st.next(&eg, DT), 0.0);
        assert!(st.done());
    }

    #[test]
    fn zero_length_stages_reach_sustain_on_the_first_sample() {
        let mut st = EgState::default();
        let eg = AmpEg {
            sustain: 0.7,
            ..AmpEg::default()
        };
        assert_eq!(st.next(&eg, 1.0 / 48_000.0), 0.7);
        let full = AmpEg::default();
        let mut st = EgState::default();
        assert_eq!(st.next(&full, 1.0 / 48_000.0), 1.0);
    }

    #[test]
    fn override_and_tempo_synced_delay_replace_the_zone_envelope() {
        let zone = AmpEg {
            attack: 0.5,
            ..AmpEg::default()
        };
        let mut p = MsParams::default();
        assert_eq!(p.envelope(&zone, 120.0), zone);
        p.set(0, 1.0);
        p.set(4, 20.0);
        p.set(7, 0.25);
        let e = p.envelope(&zone, 120.0);
        // ms to s through one f32 multiply: within an ulp
        assert!((e.attack - 0.02).abs() < 1e-8 && e.sustain == 0.25, "{e:?}");
        p.set(2, 1.0);
        p.set(3, 11.0);
        // division 11 is one beat: 500 ms at 120 BPM
        assert!((p.envelope(&zone, 120.0).delay - 0.5).abs() < 1e-7);
        for k in 0..PARAM_STRIDE {
            let v = p.get(k);
            let mut q = p;
            q.set(k, v);
            assert_eq!(q, p, "param {k} reads back");
        }
        assert_eq!(p.vel_gain(0.5), 1.0);
        p.set(9, 1.0);
        assert_eq!(p.vel_gain(0.5), 0.25);
        assert_eq!(param_slot(5700 + 12 + 5), (1, 5));
        assert_eq!(PARAM_END, 5735);
    }
}
