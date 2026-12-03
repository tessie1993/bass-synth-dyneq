//! Arpeggiator: turns held keys into a clocked note sequence.

use crate::math::Rng;

pub const ARP_MAX_NOTES: usize = 16;
/// Step length in beats: 1/4, 1/8, 1/8T, 1/16, 1/16T, 1/32
pub const ARP_BEATS: [f32; 6] = [1.0, 0.5, 1.0 / 3.0, 0.25, 1.0 / 6.0, 0.125];

#[derive(Clone, Copy, Debug)]
pub struct ArpParams {
    pub enabled: bool,
    pub mode: u8,     // 0 up, 1 down, 2 up-down, 3 random, 4 as played
    pub rate_div: u8, // index into ARP_BEATS
    pub octaves: u8,  // 1..4
    pub gate: f32,    // 0.05..1
    pub swing: f32,   // 0..0.75
    pub latch: bool,
}

impl Default for ArpParams {
    fn default() -> Self {
        Self { enabled: false, mode: 0, rate_div: 3, octaves: 1, gate: 0.6, swing: 0.0, latch: false }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Arp {
    held: [(u8, f32); ARP_MAX_NOTES],
    len: usize,
    keys_down: usize,
    step: usize,
    accum: f32,
    gate_left: f32,
    playing: Option<u8>,
}

impl Arp {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn held_len(&self) -> usize {
        self.len
    }

    pub fn key_down(&mut self, note: u8, vel: f32, latch: bool) {
        if latch && self.keys_down == 0 {
            self.len = 0;
            self.step = 0;
        }
        self.keys_down += 1;
        if self.held[..self.len].iter().any(|h| h.0 == note) {
            return;
        }
        if self.len == ARP_MAX_NOTES {
            self.held.copy_within(1..ARP_MAX_NOTES, 0);
            self.len -= 1;
        }
        self.held[self.len] = (note, vel);
        self.len += 1;
    }

    pub fn key_up(&mut self, note: u8, latch: bool) {
        self.keys_down = self.keys_down.saturating_sub(1);
        if latch {
            return;
        }
        if let Some(pos) = self.held[..self.len].iter().position(|h| h.0 == note) {
            self.held.copy_within(pos + 1..self.len, pos);
            self.len -= 1;
        }
    }

    /// Advance one sample. Returns (note to release, note to start).
    pub fn tick(&mut self, p: &ArpParams, bpm: f32, sr: f32, rng: &mut Rng) -> (Option<u8>, Option<(u8, f32)>) {
        let mut off = None;
        let mut on = None;
        if let Some(n) = self.playing {
            self.gate_left -= 1.0;
            if self.gate_left <= 0.0 || self.len == 0 {
                off = Some(n);
                self.playing = None;
            }
        }
        if self.len == 0 {
            self.accum = 0.0;
            self.step = 0;
            return (off, on);
        }
        if self.accum <= 0.0 {
            let beats = ARP_BEATS[(p.rate_div as usize).min(ARP_BEATS.len() - 1)];
            let base = (60.0 / bpm.clamp(40.0, 240.0)) * beats * sr;
            let swing = p.swing.clamp(0.0, 0.75);
            let step_len = if self.step % 2 == 0 { base * (1.0 + swing) } else { base * (1.0 - swing) };

            let mut notes = self.held;
            if p.mode != 4 {
                notes[..self.len].sort_unstable_by_key(|h| h.0);
            }
            let octaves = p.octaves.clamp(1, 4) as usize;
            let total = self.len * octaves;
            let i = match p.mode {
                1 => total - 1 - self.step % total,
                2 => {
                    let period = (2 * total).saturating_sub(2).max(1);
                    let k = self.step % period;
                    if k < total { k } else { period - k }
                }
                3 => ((rng.next_f32() * total as f32) as usize).min(total - 1),
                _ => self.step % total,
            };
            let (base_note, vel) = notes[i % self.len];
            let note = (base_note as usize + 12 * (i / self.len)).min(127) as u8;
            if let Some(n) = self.playing.take() {
                off = Some(n);
            }
            on = Some((note, vel));
            self.playing = Some(note);
            self.gate_left = (p.gate.clamp(0.05, 1.0) * step_len).max(1.0);
            self.accum += step_len;
            self.step += 1;
        }
        self.accum -= 1.0;
        (off, on)
    }
}
