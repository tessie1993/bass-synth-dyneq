//! Transfer messages: how a large asset crosses from the page into the audio engine a piece at a
//! time. The sending side (page Rust) decides chunk sizes, order and offsets and hands out one opaque
//! message at a time; the UI layer only posts each message's bytes and waits for the answer; the
//! receiving side (here) applies each message between audio blocks, tracks the position itself and
//! refuses anything out of sequence with a reason, leaving what plays untouched.
//!
//! Framing (shared by every asset kind): `XFR1` magic, kind (u8), 3 zero bytes, transfer id (u32),
//! sequence number (u32, 0 for the first message), payload length (u32), payload. All little-endian.
//!
//! Instrument messages (kinds 1..5):
//! - BEGIN: slot, samples, zones, hash (u64), expected PCM bytes (u64), name length, name, zone records
//! - SAMPLE: index, channels, frames, rate (f32), 16-bit (u32)
//! - DATA: index, first frame, frames, then the frames (16-bit or float, little-endian)
//! - SKIP: index (a sample the page could not supply: its zones stay silent)
//! - END: samples, PCM bytes sent (u64)

use crate::multisample::{Instrument, Instruments, MAX_INSTRUMENT_BYTES, MAX_SAMPLES, MAX_ZONES, SLOTS, ZONE_FLOATS};

pub const MAGIC: [u8; 4] = *b"XFR1";
pub const HEADER: usize = 20;
/// PCM bytes per DATA message.
pub const CHUNK_BYTES: usize = 128 * 1024;
/// Longest message accepted (a BEGIN with the largest zone table fits).
pub const MAX_MESSAGE: usize = HEADER + CHUNK_BYTES + 1024;

pub const KIND_BEGIN: u8 = 1;
pub const KIND_SAMPLE: u8 = 2;
pub const KIND_DATA: u8 = 3;
pub const KIND_SKIP: u8 = 4;
pub const KIND_END: u8 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    pub kind: u8,
    pub id: u32,
    pub seq: u32,
}

/// Appends one framed message to `out`.
pub fn frame(h: Header, payload: &[u8], out: &mut Vec<u8>) {
    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&[h.kind, 0, 0, 0]);
    out.extend_from_slice(&h.id.to_le_bytes());
    out.extend_from_slice(&h.seq.to_le_bytes());
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload);
}

/// A message's header and payload; refused when it is not a message or its length is not the one
/// its header states (cut short or with bytes appended).
pub fn parse(msg: &[u8]) -> Result<(Header, &[u8]), &'static str> {
    if msg.len() > MAX_MESSAGE {
        return Err("the message is larger than any transfer message");
    }
    if msg.len() < HEADER || msg[..4] != MAGIC {
        return Err("not a transfer message");
    }
    let len = u32_at(msg, 16).unwrap_or(0) as usize;
    if msg.len() - HEADER != len {
        return Err("the message length does not match its header");
    }
    let h = Header {
        kind: msg[4],
        id: u32_at(msg, 8).unwrap_or(0),
        seq: u32_at(msg, 12).unwrap_or(0),
    };
    Ok((h, &msg[HEADER..]))
}

pub fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    b.get(o..o + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

pub fn u64_at(b: &[u8], o: usize) -> Option<u64> {
    b.get(o..o + 8).map(|s| {
        let mut a = [0u8; 8];
        a.copy_from_slice(s);
        u64::from_le_bytes(a)
    })
}

pub fn f32_at(b: &[u8], o: usize) -> Option<f32> {
    u32_at(b, o).map(f32::from_bits)
}

#[derive(Clone, Debug)]
struct Open {
    id: u32,
    seq: u32,
    slot: usize,
    stage: Instrument,
    cur: usize,
    in_sample: bool,
    pos: usize,
    frames: usize,
    frame_bytes: usize,
    received: u64,
    expected: u64,
}

/// The instrument arriving on the audio side. It is built apart and installed whole at END, so a
/// refused or abandoned transfer never touches the instrument that plays.
#[derive(Clone, Debug, Default)]
pub struct InstrumentRx {
    open: Option<Open>,
}

impl InstrumentRx {
    /// (slot, fraction of the PCM bytes arrived) while a transfer is open.
    pub fn progress(&self) -> Option<(usize, f32)> {
        self.open.as_ref().map(|o| {
            let f = if o.expected == 0 {
                1.0
            } else {
                (o.received as f64 / o.expected as f64).min(1.0) as f32
            };
            (o.slot, f)
        })
    }

    /// Applies one message; see `Instruments::apply`.
    pub fn apply(&mut self, msg: &[u8], live: &mut Instruments) -> Result<Option<usize>, &'static str> {
        let (h, p) = match parse(msg) {
            Ok(x) => x,
            Err(e) => {
                self.open = None;
                return Err(e);
            }
        };
        if h.kind == KIND_BEGIN {
            if self.open.as_ref().is_some_and(|o| o.id == h.id) {
                self.open = None;
                return Err("duplicate message: this transfer has already begun");
            }
            self.open = None;
            if h.seq != 0 {
                return Err("a transfer starts with message 0");
            }
            self.open = Some(begin(h.id, p)?);
            return Ok(None);
        }
        let Some(o) = self.open.as_mut() else {
            return Err("no transfer is open");
        };
        if h.id != o.id {
            // a stray message of an earlier transfer leaves the current one alone
            return Err("the message belongs to another transfer");
        }
        let r = step(o, h, p);
        match r {
            Ok(true) => {
                let o = self.open.take().ok_or("no transfer is open")?;
                live.install(o.slot, o.stage);
                Ok(Some(o.slot))
            }
            Ok(false) => Ok(None),
            Err(e) => {
                self.open = None;
                Err(e)
            }
        }
    }
}

fn begin(id: u32, p: &[u8]) -> Result<Open, &'static str> {
    const BAD: &str = "the BEGIN message is malformed";
    let slot = u32_at(p, 0).ok_or(BAD)? as usize;
    let samples = u32_at(p, 4).ok_or(BAD)? as usize;
    let zones = u32_at(p, 8).ok_or(BAD)? as usize;
    let hash = u64_at(p, 12).ok_or(BAD)?;
    let expected = u64_at(p, 20).ok_or(BAD)?;
    let name_len = u32_at(p, 28).ok_or(BAD)? as usize;
    if slot >= SLOTS || samples > MAX_SAMPLES || zones > MAX_ZONES || name_len > 1024 {
        return Err("the BEGIN message is out of range");
    }
    if expected > MAX_INSTRUMENT_BYTES as u64 {
        return Err("the instrument is larger than an instrument may be");
    }
    let name_end = 32 + name_len;
    if p.len() != name_end + zones * ZONE_FLOATS * 4 {
        return Err("the BEGIN message length does not match its zones");
    }
    let name = String::from_utf8_lossy(&p[32..name_end]).into_owned();
    let records: Vec<f32> = p[name_end..]
        .chunks_exact(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect();
    Ok(Open {
        id,
        seq: 1,
        slot,
        stage: Instrument::new(&records, samples, &name, hash),
        cur: 0,
        in_sample: false,
        pos: 0,
        frames: 0,
        frame_bytes: 0,
        received: 0,
        expected,
    })
}

/// One message after BEGIN; `Ok(true)` once END completed the instrument.
fn step(o: &mut Open, h: Header, p: &[u8]) -> Result<bool, &'static str> {
    if h.seq < o.seq {
        return Err("duplicate message");
    }
    if h.seq > o.seq {
        return Err("message out of order: one before it is missing");
    }
    o.seq += 1;
    let samples = o.stage.samples.len();
    match h.kind {
        KIND_SAMPLE => {
            const BAD: &str = "the SAMPLE message is malformed";
            if p.len() != 20 {
                return Err(BAD);
            }
            if o.in_sample {
                return Err("a sample began before the previous one was complete");
            }
            let index = u32_at(p, 0).ok_or(BAD)? as usize;
            if index != o.cur || index >= samples {
                return Err("sample out of order");
            }
            let channels = u32_at(p, 4).ok_or(BAD)? as usize;
            let frames = u32_at(p, 8).ok_or(BAD)? as usize;
            let rate = f32_at(p, 12).ok_or(BAD)?;
            let int16 = u32_at(p, 16).ok_or(BAD)? != 0;
            if !o.stage.sample_begin(index, frames, channels, rate, int16) {
                return Err("the sample is out of range or passes the instrument's memory cap");
            }
            o.in_sample = true;
            o.pos = 0;
            o.frames = frames;
            o.frame_bytes = channels * if int16 { 2 } else { 4 };
            Ok(false)
        }
        KIND_DATA => {
            const BAD: &str = "the DATA message is malformed";
            let index = u32_at(p, 0).ok_or(BAD)? as usize;
            let at = u32_at(p, 4).ok_or(BAD)? as usize;
            let n = u32_at(p, 8).ok_or(BAD)? as usize;
            if !o.in_sample || index != o.cur {
                return Err("data for a sample that is not the one arriving");
            }
            if at != o.pos {
                return Err("data out of order");
            }
            if n == 0 || o.pos + n > o.frames {
                return Err("more frames than the sample holds");
            }
            let body = &p[12.min(p.len())..];
            if p.len() < 12 || body.len() != n * o.frame_bytes {
                return Err("the data length does not match its frame count");
            }
            if !o.stage.sample_bytes(index, at, body) {
                return Err("the data does not fit the sample");
            }
            o.pos += n;
            o.received += body.len() as u64;
            if o.pos == o.frames {
                o.in_sample = false;
                o.cur += 1;
            }
            Ok(false)
        }
        KIND_SKIP => {
            let index = u32_at(p, 0).ok_or("the SKIP message is malformed")? as usize;
            if p.len() != 4 || o.in_sample || index != o.cur || index >= samples {
                return Err("sample out of order");
            }
            o.cur += 1;
            Ok(false)
        }
        KIND_END => {
            const BAD: &str = "the END message is malformed";
            if p.len() != 12 {
                return Err(BAD);
            }
            let n = u32_at(p, 0).ok_or(BAD)? as usize;
            let sent = u64_at(p, 4).ok_or(BAD)?;
            if o.in_sample || o.cur != samples || n != samples {
                return Err("truncated: not every sample arrived");
            }
            if sent != o.received || !o.stage.complete() {
                return Err("truncated: the bytes sent did not all arrive");
            }
            Ok(true)
        }
        _ => Err("unknown message kind"),
    }
}

/// Payload of an instrument BEGIN message.
pub fn begin_payload(slot: u32, samples: u32, hash: u64, expected: u64, name: &str, zones: &[f32]) -> Vec<u8> {
    let name = &name.as_bytes()[..name.len().min(1024)];
    let n = (zones.len() / ZONE_FLOATS) as u32;
    let mut p = Vec::with_capacity(32 + name.len() + zones.len() * 4);
    for v in [slot, samples, n] {
        p.extend_from_slice(&v.to_le_bytes());
    }
    p.extend_from_slice(&hash.to_le_bytes());
    p.extend_from_slice(&expected.to_le_bytes());
    p.extend_from_slice(&(name.len() as u32).to_le_bytes());
    p.extend_from_slice(name);
    for v in &zones[..n as usize * ZONE_FLOATS] {
        p.extend_from_slice(&v.to_le_bytes());
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::multisample::tests::rec;

    /// An instrument of two samples sent as messages: a mono 16-bit one in three DATA messages and a
    /// stereo float one in one.
    fn messages(id: u32) -> Vec<Vec<u8>> {
        let mut zones = rec(0, 59, 1, 127, 48, 0);
        zones.extend(rec(60, 127, 1, 127, 72, 1));
        let s0: Vec<u8> = (0..6i16).flat_map(|v| (v * 1000).to_le_bytes()).collect();
        let s1: Vec<u8> = [0.5f32, -0.5, 0.25, -0.25]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let expected = (s0.len() + s1.len()) as u64;
        let mut seq = 0;
        let mut out = Vec::new();
        let mut push = |kind: u8, payload: Vec<u8>| {
            let mut m = Vec::new();
            frame(Header { kind, id, seq }, &payload, &mut m);
            seq += 1;
            out.push(m);
        };
        let le = |v: &[u32]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
        push(KIND_BEGIN, begin_payload(1, 2, 0xfeed, expected, "Keys", &zones));
        let mut sample = le(&[0, 1, 6]);
        sample.extend_from_slice(&44_100f32.to_le_bytes());
        sample.extend_from_slice(&1u32.to_le_bytes());
        push(KIND_SAMPLE, sample);
        for (at, part) in [(0u32, &s0[0..4]), (2, &s0[4..8]), (4, &s0[8..12])] {
            let mut d = le(&[0, at, 2]);
            d.extend_from_slice(part);
            push(KIND_DATA, d);
        }
        let mut sample = le(&[1, 2, 2]);
        sample.extend_from_slice(&48_000f32.to_le_bytes());
        sample.extend_from_slice(&0u32.to_le_bytes());
        push(KIND_SAMPLE, sample);
        let mut d = le(&[1, 0, 2]);
        d.extend_from_slice(&s1);
        push(KIND_DATA, d);
        let mut end = le(&[2]);
        end.extend_from_slice(&expected.to_le_bytes());
        push(KIND_END, end);
        out
    }

    fn playing() -> Instruments {
        let mut live = Instruments::default();
        live.begin(1, &rec(0, 127, 1, 127, 60, 0), 0, "Playing", 7);
        live
    }

    #[test]
    fn every_sample_arrives_exactly_once_and_the_instrument_is_installed_at_the_end() {
        let mut live = playing();
        let gen = live.generation(1);
        let msgs = messages(9);
        for (i, m) in msgs.iter().enumerate() {
            let r = live.apply(m).unwrap();
            if i + 1 < msgs.len() {
                assert_eq!(r, None);
                assert_eq!(live.get(1).unwrap().name, "Playing", "the old one plays until the end");
            } else {
                assert_eq!(r, Some(1));
            }
        }
        assert_ne!(live.generation(1), gen);
        let inst = live.get(1).unwrap();
        assert_eq!((inst.name.as_str(), inst.hash, inst.zones.len()), ("Keys", 0xfeed, 2));
        assert!(inst.samples.iter().all(|s| s.ready()));
        assert_eq!(
            inst.samples[0].lerp(5, 5, 0.0, 0),
            5000.0 / 32768.0,
            "16-bit frames kept exactly"
        );
        assert_eq!(inst.samples[1].lerp(1, 1, 0.0, 1), -0.25);
        assert_eq!(live.receiving(), None);
    }

    /// Applies `msgs` until one is refused; the refusal reason, and the playing instrument untouched.
    fn refused(msgs: &[Vec<u8>]) -> &'static str {
        let mut live = playing();
        let gen = live.generation(1);
        let mut reason = "";
        for m in msgs {
            if let Err(e) = live.apply(m) {
                reason = e;
                break;
            }
        }
        assert_eq!(live.get(1).unwrap().name, "Playing");
        assert_eq!(live.generation(1), gen, "nothing was installed");
        assert_eq!(live.refusal(), reason);
        reason
    }

    #[test]
    fn out_of_order_duplicate_truncated_and_oversized_messages_are_refused() {
        let m = messages(3);
        let mut swapped = m.clone();
        swapped.swap(2, 3);
        assert_eq!(refused(&swapped), "message out of order: one before it is missing");
        let mut dup = m.clone();
        dup.insert(3, m[2].clone());
        assert_eq!(refused(&dup), "duplicate message");
        let mut again = m.clone();
        again.insert(1, m[0].clone());
        assert_eq!(refused(&again), "duplicate message: this transfer has already begun");
        // a DATA message lost and the rest renumbered: the next sample cannot begin
        let mut lost: Vec<Vec<u8>> = m
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != 4)
            .map(|(_, x)| x.clone())
            .collect();
        for (k, x) in lost.iter_mut().enumerate().skip(4) {
            x[12..16].copy_from_slice(&(k as u32).to_le_bytes());
        }
        assert_eq!(refused(&lost), "a sample began before the previous one was complete");
        let mut cut = m.clone();
        let n = cut[3].len() - 1;
        cut[3].truncate(n);
        assert_eq!(refused(&cut), "the message length does not match its header");
        let mut long = m.clone();
        long[3].push(0);
        assert_eq!(refused(&long), "the message length does not match its header");
        let mut huge = m.clone();
        huge[3] = vec![0; MAX_MESSAGE + 1];
        assert_eq!(refused(&huge), "the message is larger than any transfer message");
        // a DATA message claiming more frames than the sample holds
        let mut over = m.clone();
        let p = &mut over[4][HEADER..];
        p[4..8].copy_from_slice(&4u32.to_le_bytes());
        p[8..12].copy_from_slice(&3u32.to_le_bytes());
        assert_eq!(refused(&over), "more frames than the sample holds");
        // an END before the last sample
        let mut early: Vec<Vec<u8>> = m[..5].to_vec();
        let mut end = m[m.len() - 1].clone();
        end[12..16].copy_from_slice(&5u32.to_le_bytes());
        early.push(end);
        assert_eq!(refused(&early), "truncated: not every sample arrived");
        assert_eq!(refused(&m[1..]), "no transfer is open");
        assert_eq!(refused(&[b"junk".to_vec()]), "not a transfer message");
    }

    #[test]
    fn a_skipped_sample_leaves_its_zones_silent_and_a_new_transfer_replaces_an_unfinished_one() {
        let m = messages(4);
        let mut live = playing();
        // an unfinished transfer, then a new one from the start
        live.apply(&m[0]).unwrap();
        live.apply(&m[1]).unwrap();
        assert_eq!(live.receiving().map(|r| r.0), Some(1));
        let fresh = messages(5);
        for x in &fresh {
            live.apply(x).unwrap();
        }
        assert_eq!(live.get(1).unwrap().name, "Keys");
        // a message of the abandoned transfer is refused without harm
        assert_eq!(live.apply(&m[2]), Err("no transfer is open"));

        // BEGIN, SKIP 0, sample 1, END with only sample 1's bytes
        let mut seq = 0;
        let mut out = Vec::new();
        let mut push = |kind: u8, payload: Vec<u8>| {
            let mut x = Vec::new();
            frame(Header { kind, id: 6, seq }, &payload, &mut x);
            seq += 1;
            out.push(x);
        };
        let mut zones = rec(0, 59, 1, 127, 48, 0);
        zones.extend(rec(60, 127, 1, 127, 72, 1));
        push(KIND_BEGIN, begin_payload(0, 2, 1, 28, "Half", &zones));
        push(KIND_SKIP, 0u32.to_le_bytes().to_vec());
        push(KIND_SAMPLE, m[5][HEADER..].to_vec());
        push(KIND_DATA, m[6][HEADER..].to_vec());
        let mut end = 2u32.to_le_bytes().to_vec();
        end.extend_from_slice(&16u64.to_le_bytes());
        push(KIND_END, end);
        let mut live = Instruments::default();
        let mut last = None;
        for x in &out {
            last = live.apply(x).unwrap();
        }
        assert_eq!(last, Some(0));
        let inst = live.get(0).unwrap();
        assert!(!inst.samples[0].ready() && inst.samples[1].ready());
    }
}
