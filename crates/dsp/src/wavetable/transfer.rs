//! How a built table travels from the page's instance to the worklet's engine.
//!
//! The page side (`TransferPlan`) hands out one message at a time and waits for the worklet's
//! answer to each; the worklet side (`WavetableLibrary::transfer_apply`) checks every message
//! against the transfer it expects and refuses, freeing the arriving table, anything out of
//! sequence, of the wrong length or incomplete. A message is a 16-byte header (kind, transfer id,
//! sequence number, item count; little-endian u32) and its items:
//! - begin: slot, frames, harmonics, morph, real frames, scale count (6 x u32); the count is the
//!   table's samples
//! - data: `count` samples (i16), at most `TRANSFER_SLICE`, in order
//! - scales: `count` step values (f32)
//! - commit: nothing

use super::{SizedTable, WavetableLibrary, SIZED_OK, SIZED_OVER_BUDGET};
use std::sync::atomic::{AtomicU32, Ordering};

/// Samples per data message: one worklet-side copy of at most 256 KiB per message.
pub const TRANSFER_SLICE: usize = 131_072;
const HEADER: usize = 16;
const BEGIN_ITEMS: usize = 6;
/// Longest message: a full data slice.
pub const TRANSFER_MAX_MSG: usize = HEADER + 2 * TRANSFER_SLICE;

const K_BEGIN: u32 = 1;
const K_DATA: u32 = 2;
const K_SCALES: u32 = 3;
const K_COMMIT: u32 = 4;

/// Answers of `transfer_apply`.
pub const TRANSFER_ACCEPTED: u32 = 1;
pub const TRANSFER_DONE: u32 = 2;
pub const TRANSFER_OVER_BUDGET: u32 = 16;
pub const TRANSFER_INVALID: u32 = 17;
pub const TRANSFER_OUT_OF_SEQUENCE: u32 = 18;
pub const TRANSFER_BAD_LENGTH: u32 = 19;
pub const TRANSFER_INCOMPLETE: u32 = 20;
pub const TRANSFER_NONE: u32 = 21;
pub const TRANSFER_NO_ROOM: u32 = 22;

/// Whether an answer lets the transfer go on (or finished it).
pub fn transfer_accepted(code: u32) -> bool {
    code == TRANSFER_ACCEPTED || code == TRANSFER_DONE
}

/// What the page shows for an answer.
pub fn transfer_reason(code: u32) -> &'static str {
    match code {
        TRANSFER_ACCEPTED => "",
        TRANSFER_DONE => "",
        TRANSFER_OVER_BUDGET => {
            "Not loaded: imported wavetables already fill the engine's 16 MB for them (a 256-frame table takes 5 MB); load a smaller table or replace one an oscillator holds"
        }
        TRANSFER_OUT_OF_SEQUENCE => "Not loaded: the table arrived out of order (another load replaced it)",
        TRANSFER_BAD_LENGTH => "Not loaded: a part of the table had the wrong length",
        TRANSFER_INCOMPLETE => "Not loaded: the table arrived incomplete",
        TRANSFER_NONE => "Not loaded: the engine was not expecting a table",
        TRANSFER_NO_ROOM => "Not loaded: the engine holds too many tables fading out; try again",
        _ => "Not loaded: the engine refused the table",
    }
}

fn header(kind: u32, id: u32, seq: u32, count: usize, out: &mut Vec<u8>) {
    out.clear();
    for v in [kind, id, seq, count as u32] {
        out.extend_from_slice(&v.to_le_bytes());
    }
}

fn u32_at(m: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([m[i], m[i + 1], m[i + 2], m[i + 3]])
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Begin,
    Data(usize),
    Scales,
    Commit,
    Done,
}

/// The page's side: the messages that carry one table into user slot `slot`.
pub struct TransferPlan {
    table: SizedTable,
    slot: u32,
    id: u32,
    seq: u32,
    stage: Stage,
    waiting: bool,
    result: u32,
}

impl TransferPlan {
    pub fn new(table: SizedTable, slot: usize) -> Self {
        static NEXT_ID: AtomicU32 = AtomicU32::new(1);
        Self {
            table,
            slot: slot as u32,
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            seq: 0,
            stage: Stage::Begin,
            waiting: false,
            result: 0,
        }
    }

    pub fn frames(&self) -> usize {
        self.table.frames
    }

    /// The `WT_MORPH_*` that filled the table.
    pub fn morph(&self) -> u32 {
        self.table.morph
    }

    /// Frames of the source the table was made from.
    pub fn real(&self) -> usize {
        self.table.real
    }

    /// The next message into `out`; false when there is none to send (finished, failed, or the
    /// answer to the last one has not come yet).
    pub fn next(&mut self, out: &mut Vec<u8>) -> bool {
        if self.waiting || self.stage == Stage::Done {
            return false;
        }
        let t = &self.table;
        match self.stage {
            Stage::Begin => {
                header(K_BEGIN, self.id, self.seq, t.data.len(), out);
                for v in [
                    self.slot,
                    t.frames as u32,
                    t.harm as u32,
                    t.morph,
                    t.real as u32,
                    t.scale.len() as u32,
                ] {
                    out.extend_from_slice(&v.to_le_bytes());
                }
            }
            Stage::Data(at) => {
                let part = &t.data[at..(at + TRANSFER_SLICE).min(t.data.len())];
                header(K_DATA, self.id, self.seq, part.len(), out);
                out.extend(part.iter().flat_map(|v| v.to_le_bytes()));
            }
            Stage::Scales => {
                header(K_SCALES, self.id, self.seq, t.scale.len(), out);
                out.extend(t.scale.iter().flat_map(|v| v.to_le_bytes()));
            }
            Stage::Commit => header(K_COMMIT, self.id, self.seq, 0, out),
            Stage::Done => return false,
        }
        self.waiting = true;
        true
    }

    /// The worklet's answer to the last message.
    pub fn ack(&mut self, code: u32) {
        if !self.waiting {
            return;
        }
        self.waiting = false;
        if !transfer_accepted(code) {
            self.result = code;
            self.stage = Stage::Done;
            return;
        }
        self.seq += 1;
        let len = self.table.data.len();
        self.stage = match self.stage {
            Stage::Begin if len > 0 => Stage::Data(0),
            Stage::Begin => Stage::Scales,
            Stage::Data(at) if at + TRANSFER_SLICE < len => Stage::Data(at + TRANSFER_SLICE),
            Stage::Data(_) => Stage::Scales,
            Stage::Scales => Stage::Commit,
            Stage::Commit | Stage::Done => {
                self.result = if code == TRANSFER_DONE {
                    TRANSFER_DONE
                } else {
                    TRANSFER_INCOMPLETE
                };
                Stage::Done
            }
        };
    }

    /// 0 while the transfer runs, `TRANSFER_DONE` once the table plays, else the refusal.
    pub fn result(&self) -> u32 {
        self.result
    }
}

/// The worklet's side: the transfer it expects.
pub(super) struct Rx {
    id: u32,
    seq: u32,
    written: usize,
    total: usize,
    scales: usize,
    scaled: bool,
}

impl WavetableLibrary {
    /// Where the page's next message of `len` bytes goes; `None` past `TRANSFER_MAX_MSG` (the
    /// transfer is then dropped and `transfer_apply` answers `TRANSFER_BAD_LENGTH`).
    pub fn transfer_buf(&mut self, len: usize) -> Option<&mut [u8]> {
        if len > TRANSFER_MAX_MSG {
            // Refused like any bad message: the transfer ends and `transfer_apply` answers it.
            self.msg.clear();
            self.rx = None;
            self.arriving = None;
            return None;
        }
        self.msg.clear();
        self.msg.resize(len, 0);
        Some(self.msg.as_mut_slice())
    }

    /// Applies the message in `transfer_buf`. A refusal drops the transfer and frees the arriving
    /// table; the slot keeps playing what it played. Not for the audio callback.
    pub fn transfer_apply(&mut self) -> u32 {
        self.epoch = self.epoch.wrapping_add(1);
        self.rev = self.rev.wrapping_add(1);
        let msg = std::mem::take(&mut self.msg);
        let code = self.apply_msg(&msg);
        self.msg = msg;
        if !transfer_accepted(code) || code == TRANSFER_DONE {
            self.rx = None;
            self.arriving = None;
        }
        code
    }

    fn apply_msg(&mut self, m: &[u8]) -> u32 {
        if m.len() < HEADER {
            return TRANSFER_BAD_LENGTH;
        }
        let (kind, id, seq) = (u32_at(m, 0), u32_at(m, 4), u32_at(m, 8));
        let count = u32_at(m, 12) as usize;
        let body = &m[HEADER..];
        if kind == K_BEGIN {
            if seq != 0 {
                return TRANSFER_OUT_OF_SEQUENCE;
            }
            if body.len() != 4 * BEGIN_ITEMS {
                return TRANSFER_BAD_LENGTH;
            }
            let v: [usize; BEGIN_ITEMS] = core::array::from_fn(|i| u32_at(body, 4 * i) as usize);
            self.rx = None;
            match self.sized_begin(v[0], v[1], v[2], v[3] as u32, v[4]) {
                SIZED_OK => {}
                SIZED_OVER_BUDGET => return TRANSFER_OVER_BUDGET,
                _ => return TRANSFER_INVALID,
            }
            if self.sized_len() != count || self.arriving.as_ref().map_or(0, |a| a.scale_len()) != v[5] {
                return TRANSFER_INVALID;
            }
            self.rx = Some(Rx {
                id,
                seq: 1,
                written: 0,
                total: count,
                scales: v[5],
                scaled: false,
            });
            return TRANSFER_ACCEPTED;
        }
        let Some(rx) = self.rx.as_ref() else {
            return TRANSFER_NONE;
        };
        if id != rx.id || seq != rx.seq {
            return TRANSFER_OUT_OF_SEQUENCE;
        }
        let (written, total, scales, scaled) = (rx.written, rx.total, rx.scales, rx.scaled);
        match kind {
            K_DATA => {
                if count == 0 || count > TRANSFER_SLICE || body.len() != 2 * count || written + count > total {
                    return TRANSFER_BAD_LENGTH;
                }
                let Some(d) = self.sized_data(written, count) else {
                    return TRANSFER_INVALID;
                };
                for (o, b) in d.iter_mut().zip(body.chunks_exact(2)) {
                    *o = i16::from_le_bytes([b[0], b[1]]);
                }
            }
            K_SCALES => {
                if written != total || scaled {
                    return TRANSFER_INCOMPLETE;
                }
                if count != scales || body.len() != 4 * count {
                    return TRANSFER_BAD_LENGTH;
                }
                let v: Vec<f32> = body
                    .chunks_exact(4)
                    .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                    .collect();
                if !self.sized_scales(&v) {
                    return TRANSFER_INVALID;
                }
            }
            K_COMMIT => {
                if written != total || !scaled {
                    return TRANSFER_INCOMPLETE;
                }
                if count != 0 || !body.is_empty() {
                    return TRANSFER_BAD_LENGTH;
                }
                return if self.sized_commit() {
                    TRANSFER_DONE
                } else {
                    TRANSFER_NO_ROOM
                };
            }
            _ => return TRANSFER_INVALID,
        }
        if let Some(rx) = self.rx.as_mut() {
            rx.seq += 1;
            match kind {
                K_DATA => rx.written += count,
                _ => rx.scaled = true,
            }
        }
        TRANSFER_ACCEPTED
    }
}

/// Most frames the wavetable view draws.
pub const VIEW_MAX: usize = 32;

/// The frames the wavetable view draws for a table of `frames` frames at position `pos` (0..1):
/// every frame up to `VIEW_MAX`, else `VIEW_MAX` spread evenly with the current frame in place of
/// the nearer of the two around it. Ascending into `out`; returns (current frame, count).
pub fn view_frames(frames: usize, pos: f32, out: &mut [usize; VIEW_MAX]) -> (usize, usize) {
    let frames = frames.max(1);
    let p = if pos.is_finite() { pos.clamp(0.0, 1.0) } else { 0.0 };
    let current = ((p * (frames - 1) as f32).round() as usize).min(frames - 1);
    let n = frames.min(VIEW_MAX);
    for (i, o) in out.iter_mut().enumerate().take(n) {
        *o = if n == frames {
            i
        } else {
            (i * (frames - 1) + (n - 1) / 2) / (n - 1)
        };
    }
    if n < frames && !out[..n].contains(&current) {
        // Between two drawn frames: the nearer one gives way, so the list stays ascending.
        let j = out[..n].iter().position(|&f| f > current).unwrap_or(n - 1).max(1);
        let k = if current - out[j - 1] <= out[j] - current {
            j - 1
        } else {
            j
        };
        out[k] = current;
    }
    (current, n)
}

#[cfg(test)]
mod tests {
    use super::super::{NUM_WT_BANKS, WT_FRAMES};
    use super::*;
    use std::f32::consts::TAU;

    fn table(frames: usize, sign: f32) -> SizedTable {
        let pcm: Vec<f32> = (0..frames * 2048)
            .map(|i| sign * (TAU * (i % 2048) as f32 / 2048.0).sin())
            .collect();
        SizedTable::build(&pcm, frames, 2048, 0).unwrap()
    }

    fn messages(t: SizedTable, slot: usize) -> Vec<Vec<u8>> {
        let mut plan = TransferPlan::new(t, slot);
        let mut out = Vec::new();
        let mut buf = Vec::new();
        while plan.next(&mut buf) {
            out.push(buf.clone());
            plan.ack(if u32_at(&buf, 0) == K_COMMIT {
                TRANSFER_DONE
            } else {
                TRANSFER_ACCEPTED
            });
        }
        assert_eq!(plan.result(), TRANSFER_DONE);
        out
    }

    fn send(lib: &mut WavetableLibrary, m: &[u8]) -> u32 {
        // As the worklet does: a message refused for its length is still answered by apply.
        if let Some(b) = lib.transfer_buf(m.len()) {
            b.copy_from_slice(m);
        }
        lib.transfer_apply()
    }

    fn probe(lib: &WavetableLibrary, bank: usize) -> (usize, [f32; 8]) {
        let mut v = [0.0_f32; 8];
        lib.preview_frame(bank, 0, &mut v);
        (lib.frames(bank), v)
    }

    #[test]
    fn the_plan_covers_every_sample_exactly_once_and_the_engine_plays_the_result() {
        let t = table(256, 1.0);
        let (data, scale) = (t.data.clone(), t.scale.clone());
        let msgs = messages(t, 2);
        let mut seen = Vec::new();
        for m in &msgs {
            assert!(m.len() <= TRANSFER_MAX_MSG);
            if u32_at(m, 0) == K_DATA {
                let n = u32_at(m, 12) as usize;
                assert!(n >= 1 && n <= TRANSFER_SLICE);
                seen.extend(m[HEADER..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])));
            }
        }
        assert_eq!(seen, data, "every sample once, in order");
        assert_eq!(msgs.len(), 1 + data.len().div_ceil(TRANSFER_SLICE) + 2);
        let mut lib = WavetableLibrary::for_engine();
        for (i, m) in msgs.iter().enumerate() {
            let want = if i + 1 == msgs.len() {
                TRANSFER_DONE
            } else {
                TRANSFER_ACCEPTED
            };
            assert_eq!(send(&mut lib, m), want, "message {i}");
        }
        assert_eq!(lib.frames(NUM_WT_BANKS + 2), 256);
        let mut direct = WavetableLibrary::new();
        let mut plain = WavetableLibrary::new();
        let t = table(256, 1.0);
        assert_eq!(t.scale, scale);
        assert_eq!(direct.set_user_sized(2, &t), SIZED_OK);
        for m in &msgs {
            send(&mut plain, m);
        }
        let (a, b) = (direct.bank(NUM_WT_BANKS + 2), plain.bank(NUM_WT_BANKS + 2));
        let (ca, cb) = (a.cursor(0.4, 0.003), b.cursor(0.4, 0.003));
        for i in 0..64 {
            let ph = i as f32 / 64.0;
            assert_eq!(a.read(&ca, ph).to_bits(), b.read(&cb, ph).to_bits());
        }
    }

    #[test]
    fn out_of_order_duplicated_truncated_and_oversized_messages_are_refused_and_the_playing_table_stays() {
        let old = table(64, 1.0);
        let new = messages(table(256, -1.0), 1);
        let data_at = 1;
        let mut faults: Vec<(&str, Vec<Vec<u8>>, u32)> = Vec::new();
        let mut swapped = new.clone();
        swapped.swap(data_at, data_at + 1);
        faults.push(("out of order", swapped, TRANSFER_OUT_OF_SEQUENCE));
        let mut dup = new.clone();
        dup.insert(data_at + 1, new[data_at].clone());
        faults.push(("duplicated", dup, TRANSFER_OUT_OF_SEQUENCE));
        let mut cut = new.clone();
        let l = cut[data_at].len();
        cut[data_at].truncate(l - 2);
        faults.push(("truncated", cut, TRANSFER_BAD_LENGTH));
        let mut skip = new.clone();
        skip.remove(data_at);
        for m in skip.iter_mut().skip(data_at) {
            let s = u32_at(m, 8) - 1;
            m[8..12].copy_from_slice(&s.to_le_bytes());
        }
        faults.push(("missing a slice", skip, TRANSFER_INCOMPLETE));
        let mut big = new.clone();
        let last = big.len() - 3;
        big[last].extend_from_slice(&[0, 0]);
        let n = u32_at(&big[last], 12) + 1;
        big[last][12..16].copy_from_slice(&n.to_le_bytes());
        faults.push(("past the table's end", big, TRANSFER_BAD_LENGTH));
        let mut huge = new.clone();
        huge[data_at].resize(TRANSFER_MAX_MSG + 2, 0);
        faults.push(("longer than a slice", huge, TRANSFER_BAD_LENGTH));

        for (what, msgs, want) in faults {
            let mut lib = WavetableLibrary::for_engine();
            assert_eq!(lib.set_user_sized(1, &old), SIZED_OK);
            let before = probe(&lib, NUM_WT_BANKS + 1);
            let bytes = lib.level_bytes();
            let mut got = TRANSFER_ACCEPTED;
            for m in &msgs {
                got = send(&mut lib, m);
                if !transfer_accepted(got) {
                    break;
                }
            }
            assert_eq!(got, want, "{what}");
            assert_eq!(probe(&lib, NUM_WT_BANKS + 1), before, "{what}: the playing table stays");
            assert_eq!(lib.sized_len(), 0, "{what}: the arriving table is freed");
            assert_eq!(lib.level_bytes(), bytes, "{what}");
            assert!(!transfer_reason(got).is_empty());
            // A message after a refusal finds no transfer.
            assert_eq!(send(&mut lib, &new[new.len() - 1]), TRANSFER_NONE, "{what}");
        }
    }

    #[test]
    fn a_refused_transfer_frees_its_staging_table() {
        let mut lib = WavetableLibrary::for_engine();
        let msgs = messages(table(256, 1.0), 0);
        let bytes = lib.level_bytes();
        assert_eq!(send(&mut lib, &msgs[0]), TRANSFER_ACCEPTED);
        assert_eq!(lib.sized_len(), 256 * 10_304);
        assert_eq!(send(&mut lib, msgs.last().unwrap()), TRANSFER_OUT_OF_SEQUENCE);
        assert_eq!(lib.sized_len(), 0);
        assert_eq!(lib.level_bytes(), bytes);
        assert_eq!(lib.frames(NUM_WT_BANKS), WT_FRAMES);
        // A plan stops at the first refusal and reports it.
        let mut plan = TransferPlan::new(table(20, 1.0), 0);
        let mut buf = Vec::new();
        assert!(plan.next(&mut buf));
        assert!(!plan.next(&mut buf), "waits for the answer");
        plan.ack(TRANSFER_OVER_BUDGET);
        assert!(!plan.next(&mut buf));
        assert_eq!(plan.result(), TRANSFER_OVER_BUDGET);
    }

    #[test]
    fn a_morph_and_the_real_frame_count_travel_in_the_plan_and_a_begin_that_contradicts_them_is_refused() {
        use super::super::{WT_MORPH_NONE, WT_MORPH_SPECTRAL};
        let pcm: Vec<f32> = (0..5 * 2048)
            .map(|i| ((i / 2048 + 1) as f32 * TAU * (i % 2048) as f32 / 2048.0).sin())
            .collect();
        let build = || SizedTable::build(&pcm, 5, 2048, WT_MORPH_SPECTRAL).unwrap();
        let plan = TransferPlan::new(build(), 1);
        assert_eq!((plan.frames(), plan.morph(), plan.real()), (256, WT_MORPH_SPECTRAL, 5));
        let msgs = messages(build(), 1);
        let mut lib = WavetableLibrary::for_engine();
        for m in &msgs {
            assert!(transfer_accepted(send(&mut lib, m)));
        }
        let bank = NUM_WT_BANKS + 1;
        assert_eq!(
            (lib.frames(bank), lib.morph(bank), lib.real_frames(bank)),
            (256, WT_MORPH_SPECTRAL, 5)
        );
        let mut direct = WavetableLibrary::new();
        assert_eq!(direct.set_user_sized(1, &build()), SIZED_OK);
        let mut plain = WavetableLibrary::new();
        for m in &msgs {
            send(&mut plain, m);
        }
        let (a, b) = (direct.bank(bank), plain.bank(bank));
        assert_eq!((b.morph(), b.real_frames()), (WT_MORPH_SPECTRAL, 5));
        let (ca, cb) = (a.cursor(0.37, 0.003), b.cursor(0.37, 0.003));
        for i in 0..64 {
            let ph = i as f32 / 64.0;
            assert_eq!(a.read(&ca, ph).to_bits(), b.read(&cb, ph).to_bits());
        }
        for (at, v) in [(HEADER + 12, WT_MORPH_NONE), (HEADER + 16, 1), (HEADER + 12, 99)] {
            let mut begin = msgs[0].clone();
            begin[at..at + 4].copy_from_slice(&v.to_le_bytes());
            let mut lib = WavetableLibrary::for_engine();
            assert_eq!(send(&mut lib, &begin), TRANSFER_INVALID, "begin item at {at} = {v}");
            assert_eq!(lib.sized_len(), 0);
        }
    }

    #[test]
    fn the_view_always_draws_the_current_frame_and_never_more_than_the_cap() {
        let mut out = [0usize; VIEW_MAX];
        for frames in 1..=256 {
            for step in 0..=300 {
                let pos = step as f32 / 300.0;
                let (cur, n) = view_frames(frames, pos, &mut out);
                assert!(n <= VIEW_MAX && n == frames.min(VIEW_MAX));
                assert_eq!(cur, ((pos * (frames - 1) as f32).round() as usize).min(frames - 1));
                let list = &out[..n];
                assert!(list.contains(&cur), "{frames} frames at {pos}");
                assert!(
                    list.windows(2).all(|w| w[0] < w[1]),
                    "{frames} frames at {pos}: {list:?}"
                );
                assert!(list.iter().all(|&f| f < frames));
            }
        }
        assert_eq!(view_frames(4, 0.5, &mut out), (2, 4));
        assert_eq!(&out[..4], &[0, 1, 2, 3]);
    }
}
