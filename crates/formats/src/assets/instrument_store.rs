//! How an imported instrument is kept on the device and sent into the audio engine. The importer
//! writes a head file (name, hash, zone table, each sample's format) and one file per sample (its
//! frames, 16-bit where the source was, else float); the UI layer stores those bytes as they are.
//! Loading, `Sender` turns them into transfer messages (`bass_synth_dsp::transfer`): it decides chunk
//! sizes, order and offsets, asks for each sample file when it needs it, and skips a sample whose file
//! is missing or does not match the head.

use super::instrument::{Plan, SamplePlan};
use alloc::string::String;
use alloc::vec::Vec;
use bass_synth_dsp::multisample::{MAX_SAMPLES, MAX_ZONES, SLOTS, ZONE_FLOATS, ZONE_FLOATS_V1};
use bass_synth_dsp::transfer::{self, f32_at, u32_at, u64_at, Header, CHUNK_BYTES};

const HEAD_MAGIC: [u8; 4] = *b"MSH2";
/// Heads stored before zones carried round robins and velocity tracking: `ZONE_FLOATS_V1` per zone.
const HEAD_MAGIC_V1: [u8; 4] = *b"MSH1";
const SAMPLE_MAGIC: [u8; 4] = *b"MSS1";
const SAMPLE_HEAD: usize = 24;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SampleMeta {
    pub channels: u32,
    pub frames: u32,
    pub rate: f32,
    pub int16: bool,
}

impl SampleMeta {
    fn of(sp: &SamplePlan) -> SampleMeta {
        SampleMeta {
            channels: sp.channels as u32,
            frames: sp.frames as u32,
            rate: sp.rate as f32,
            int16: sp.int16,
        }
    }

    pub fn bytes(&self) -> u64 {
        self.frames as u64 * self.channels as u64 * if self.int16 { 2 } else { 4 }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Head {
    pub name: String,
    pub hash: u64,
    pub zones: Vec<f32>,
    pub samples: Vec<SampleMeta>,
}

impl Head {
    pub fn bytes(&self) -> u64 {
        self.samples.iter().map(SampleMeta::bytes).sum()
    }
}

fn put32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

/// The head file of a planned instrument.
pub fn encode_head(name: &str, plan: &Plan) -> Vec<u8> {
    let name = &name.as_bytes()[..name.len().min(1024)];
    let mut out = Vec::with_capacity(32 + name.len() + plan.zones.len() * 4 + plan.samples.len() * 16);
    out.extend_from_slice(&HEAD_MAGIC);
    out.extend_from_slice(&plan.hash.to_le_bytes());
    put32(&mut out, name.len() as u32);
    out.extend_from_slice(name);
    put32(&mut out, (plan.zones.len() / ZONE_FLOATS) as u32);
    for v in &plan.zones {
        out.extend_from_slice(&v.to_le_bytes());
    }
    put32(&mut out, plan.samples.len() as u32);
    for sp in &plan.samples {
        let m = SampleMeta::of(sp);
        put32(&mut out, m.channels);
        put32(&mut out, m.frames);
        out.extend_from_slice(&m.rate.to_le_bytes());
        put32(&mut out, m.int16 as u32);
    }
    out
}

pub fn decode_head(b: &[u8]) -> Result<Head, &'static str> {
    const BAD: &str = "The stored instrument is damaged";
    let per_zone = match b.get(..4) {
        Some(m) if m == HEAD_MAGIC => ZONE_FLOATS,
        Some(m) if m == HEAD_MAGIC_V1 => ZONE_FLOATS_V1,
        _ => return Err(BAD),
    };
    let hash = u64_at(b, 4).ok_or(BAD)?;
    let name_len = u32_at(b, 12).ok_or(BAD)? as usize;
    let mut at = 16 + name_len;
    let name = String::from_utf8_lossy(b.get(16..at).ok_or(BAD)?).into_owned();
    let zones = u32_at(b, at).ok_or(BAD)? as usize;
    if zones > MAX_ZONES {
        return Err(BAD);
    }
    at += 4;
    let zb = b.get(at..at + zones * per_zone * 4).ok_or(BAD)?;
    let floats: Vec<f32> = zb
        .chunks_exact(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect();
    // An older head's zones: every zone plays on every note, with the SFZ default velocity tracking
    let zones: Vec<f32> = floats
        .chunks_exact(per_zone)
        .flat_map(|z| {
            let pad: &[f32] = if per_zone == ZONE_FLOATS {
                &[]
            } else {
                &[1.0, 1.0, 0.0, 1.0, 100.0]
            };
            z.iter().chain(pad).copied()
        })
        .collect();
    at += zb.len();
    let n = u32_at(b, at).ok_or(BAD)? as usize;
    at += 4;
    if n > MAX_SAMPLES || b.len() != at + n * 16 {
        return Err(BAD);
    }
    let samples = (0..n)
        .map(|i| {
            let o = at + i * 16;
            SampleMeta {
                channels: u32_at(b, o).unwrap_or(0),
                frames: u32_at(b, o + 4).unwrap_or(0),
                rate: f32_at(b, o + 8).unwrap_or(0.0),
                int16: u32_at(b, o + 12).unwrap_or(0) != 0,
            }
        })
        .collect();
    Ok(Head {
        name,
        hash,
        zones,
        samples,
    })
}

/// The file of sample `index`: its format, then its interleaved frames (16-bit exactly when the plan
/// says the source was 16-bit, else float).
pub fn encode_sample(index: usize, sp: &SamplePlan, pcm: &[f32]) -> Vec<u8> {
    let m = SampleMeta::of(sp);
    let mut out = Vec::with_capacity(SAMPLE_HEAD + m.bytes() as usize);
    out.extend_from_slice(&SAMPLE_MAGIC);
    put32(&mut out, index as u32);
    put32(&mut out, m.channels);
    put32(&mut out, m.frames);
    out.extend_from_slice(&m.rate.to_le_bytes());
    put32(&mut out, m.int16 as u32);
    for v in pcm {
        if m.int16 {
            out.extend_from_slice(&((v * 32768.0).round().clamp(-32768.0, 32767.0) as i16).to_le_bytes());
        } else {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    Begin,
    Sample(usize),
    Data(usize, usize),
    End,
    Done,
}

/// What the UI layer does next while loading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Post `Sender::message` to the audio side and wait for its answer.
    Message,
    /// Read the file of this sample and hand its bytes (none when missing) to `Sender::feed`.
    Need(usize),
    Done,
}

/// Turns a stored instrument into transfer messages, one at a time.
pub struct Sender {
    head: Head,
    slot: u32,
    id: u32,
    seq: u32,
    next: Next,
    /// The sample file in hand: its frames, or `None` (skip) when it was missing or did not match.
    file: Option<Option<Vec<u8>>>,
    sent: u64,
    done: u64,
    out: Vec<u8>,
}

impl Sender {
    pub fn open(head: &[u8], slot: usize, id: u32) -> Result<Sender, &'static str> {
        if slot >= SLOTS {
            return Err("No such oscillator");
        }
        Ok(Sender {
            head: decode_head(head)?,
            slot: slot as u32,
            id,
            seq: 0,
            next: Next::Begin,
            file: None,
            sent: 0,
            done: 0,
            out: Vec::new(),
        })
    }

    pub fn head(&self) -> &Head {
        &self.head
    }

    /// The message `Step::Message` refers to.
    pub fn message(&self) -> &[u8] {
        &self.out
    }

    /// Fraction of the instrument's audio handed out so far.
    pub fn progress(&self) -> f32 {
        let total = self.head.bytes();
        if total == 0 {
            1.0
        } else {
            (self.done as f64 / total as f64).min(1.0) as f32
        }
    }

    fn emit(&mut self, kind: u8, payload: &[u8]) -> Step {
        self.out.clear();
        transfer::frame(
            Header {
                kind,
                id: self.id,
                seq: self.seq,
            },
            payload,
            &mut self.out,
        );
        self.seq += 1;
        Step::Message
    }

    /// Hands over the bytes of the sample file asked for (empty when the store has none).
    pub fn feed(&mut self, bytes: &[u8]) {
        let Next::Sample(k) = self.next else {
            return;
        };
        let m = self.head.samples[k];
        let ok = bytes.len() == SAMPLE_HEAD + m.bytes() as usize
            && bytes[..4] == SAMPLE_MAGIC
            && u32_at(bytes, 4) == Some(k as u32)
            && u32_at(bytes, 8) == Some(m.channels)
            && u32_at(bytes, 12) == Some(m.frames)
            && f32_at(bytes, 16).map(f32::to_bits) == Some(m.rate.to_bits())
            && u32_at(bytes, 20) == Some(m.int16 as u32);
        self.file = Some(ok.then(|| bytes[SAMPLE_HEAD..].to_vec()));
    }

    pub fn next(&mut self) -> Step {
        let samples = self.head.samples.len();
        match self.next {
            Next::Begin => {
                let p = transfer::begin_payload(
                    self.slot,
                    samples as u32,
                    self.head.hash,
                    self.head.bytes(),
                    &self.head.name,
                    &self.head.zones,
                );
                self.next = if samples == 0 { Next::End } else { Next::Sample(0) };
                self.emit(transfer::KIND_BEGIN, &p)
            }
            Next::Sample(k) => {
                let m = self.head.samples[k];
                match self.file.take() {
                    None => Step::Need(k),
                    Some(Some(data)) if m.frames > 0 => {
                        self.file = Some(Some(data));
                        let mut p = Vec::with_capacity(20);
                        put32(&mut p, k as u32);
                        put32(&mut p, m.channels);
                        put32(&mut p, m.frames);
                        p.extend_from_slice(&m.rate.to_le_bytes());
                        put32(&mut p, m.int16 as u32);
                        self.next = Next::Data(k, 0);
                        self.emit(transfer::KIND_SAMPLE, &p)
                    }
                    Some(_) => {
                        self.done += m.bytes();
                        self.next = if k + 1 < samples {
                            Next::Sample(k + 1)
                        } else {
                            Next::End
                        };
                        self.emit(transfer::KIND_SKIP, &(k as u32).to_le_bytes())
                    }
                }
            }
            Next::Data(k, at) => {
                let m = self.head.samples[k];
                let frame = (m.channels as usize) * if m.int16 { 2 } else { 4 };
                let per = (CHUNK_BYTES / frame).max(1);
                let n = per.min(m.frames as usize - at);
                let Some(Some(data)) = &self.file else {
                    return Step::Need(k);
                };
                let mut p = Vec::with_capacity(12 + n * frame);
                put32(&mut p, k as u32);
                put32(&mut p, at as u32);
                put32(&mut p, n as u32);
                p.extend_from_slice(&data[at * frame..(at + n) * frame]);
                self.sent += (n * frame) as u64;
                self.done += (n * frame) as u64;
                self.next = if at + n < m.frames as usize {
                    Next::Data(k, at + n)
                } else {
                    self.file = None;
                    if k + 1 < samples {
                        Next::Sample(k + 1)
                    } else {
                        Next::End
                    }
                };
                self.emit(transfer::KIND_DATA, &p)
            }
            Next::End => {
                let mut p = Vec::with_capacity(12);
                put32(&mut p, samples as u32);
                p.extend_from_slice(&self.sent.to_le_bytes());
                self.next = Next::Done;
                self.emit(transfer::KIND_END, &p)
            }
            Next::Done => Step::Done,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::instrument::{plan, sample_pcm, tests::wav16};
    use alloc::vec;
    use bass_synth_dsp::multisample::Instruments;

    fn stored() -> (Vec<u8>, Vec<Vec<u8>>) {
        let a = wav16(&[&[0.25; 100_000]], 44_100, Some(57), None);
        let b = wav16(&[&[0.5; 50], &[-0.5; 50]], 48_000, None, None);
        let mut open = |p: &str| match p {
            "I/a.wav" => Some(a.clone()),
            "I/b.wav" => Some(b.clone()),
            _ => None,
        };
        let text = "<region> sample=a.wav hikey=59\n<region> sample=b.wav lokey=60";
        let p = plan("I/i.sfz", text, &mut open).unwrap();
        let files = [&a, &b]
            .iter()
            .enumerate()
            .map(|(i, w)| encode_sample(i, &p.samples[i], &sample_pcm(w, &p.samples[i]).unwrap()))
            .collect();
        (encode_head("Inst", &p), files)
    }

    /// Runs a load: every message into `live`, sample files from `files` (None = missing).
    fn load(live: &mut Instruments, head: &[u8], files: &[Option<Vec<u8>>]) -> (Vec<usize>, usize) {
        let mut s = Sender::open(head, 2, 11).unwrap();
        let (mut asked, mut messages) = (Vec::new(), 0);
        loop {
            match s.next() {
                Step::Need(k) => {
                    asked.push(k);
                    s.feed(files[k].as_deref().unwrap_or(&[]));
                }
                Step::Message => {
                    messages += 1;
                    assert!(s.message().len() <= transfer::MAX_MESSAGE);
                    live.apply(s.message()).unwrap();
                }
                Step::Done => break,
            }
        }
        assert_eq!(s.progress(), 1.0);
        (asked, messages)
    }

    #[test]
    fn a_stored_instrument_reaches_the_audio_side_with_every_sample_exactly_once() {
        let (head, files) = stored();
        let h = decode_head(&head).unwrap();
        assert_eq!(
            (h.name.as_str(), h.samples.len(), h.zones.len()),
            ("Inst", 2, 2 * ZONE_FLOATS)
        );
        assert!(h.samples.iter().all(|m| m.int16), "16-bit sources stored as 16-bit");
        assert_eq!(files[0].len(), SAMPLE_HEAD + 200_000);
        let mut live = Instruments::default();
        let files: Vec<Option<Vec<u8>>> = files.into_iter().map(Some).collect();
        let (asked, messages) = load(&mut live, &head, &files);
        assert_eq!(asked, [0, 1], "each sample file asked for once, in order");
        // BEGIN, SAMPLE + 2 chunks (200 000 bytes), SAMPLE + 1 chunk, END
        assert_eq!(messages, 7);
        let inst = live.get(2).unwrap();
        assert!(inst.samples.iter().all(|s| s.ready()));
        assert_eq!(inst.samples[0].lerp(99_999, 99_999, 0.0, 0), 0.25);
        assert_eq!(inst.samples[1].lerp(49, 49, 0.0, 1), -0.5);
    }

    #[test]
    fn a_head_stored_before_round_robins_loads_with_every_zone_on_every_note() {
        let (head, _) = stored();
        let h = decode_head(&head).unwrap();
        // the same head as an older build wrote it: 21 floats per zone
        let name_len = u32_at(&head, 12).unwrap() as usize;
        let at = 20 + name_len;
        let mut old = b"MSH1".to_vec();
        old.extend_from_slice(&head[4..at]);
        for z in h.zones.chunks_exact(ZONE_FLOATS) {
            for v in &z[..ZONE_FLOATS_V1] {
                old.extend_from_slice(&v.to_le_bytes());
            }
        }
        old.extend_from_slice(&head[at + h.zones.len() * 4..]);
        let o = decode_head(&old).unwrap();
        assert_eq!(o.zones.len(), h.zones.len());
        assert_eq!(o.samples, h.samples);
        for z in o.zones.chunks_exact(ZONE_FLOATS) {
            assert_eq!(&z[ZONE_FLOATS_V1..], &[1.0, 1.0, 0.0, 1.0, 100.0]);
        }
    }

    #[test]
    fn a_missing_or_mismatched_sample_file_is_skipped_and_the_rest_loads() {
        let (head, files) = stored();
        let mut wrong = files[1].clone();
        wrong[4] = 7;
        for set in [
            vec![None, Some(files[1].clone())],
            vec![Some(files[0].clone()), Some(wrong)],
        ] {
            let mut live = Instruments::default();
            load(&mut live, &head, &set);
            let inst = live.get(2).unwrap();
            let ready: Vec<bool> = inst.samples.iter().map(|s| s.ready()).collect();
            assert_eq!(ready.iter().filter(|r| **r).count(), 1, "{ready:?}");
        }
        assert!(decode_head(b"MSH1").is_err());
        assert!(Sender::open(&head, 3, 1).is_err());
    }
}
