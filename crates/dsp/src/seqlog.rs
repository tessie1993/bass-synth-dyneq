//! Notes the clip player and the arpeggiator send to the voices, kept in a fixed ring so the page can show
//! them (the MIDI OUT display) without the audio thread allocating.

pub const SEQ_LOG_LEN: usize = 512;
pub const SRC_CLIP: u8 = 1;
pub const SRC_ARP: u8 = 2;
/// Floats per event written by `drain`: age in samples, note, velocity (0 = note off), source.
pub const SEQ_EVENT_FLOATS: usize = 4;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SeqEvent {
    /// Sample count since the engine was created (wraps).
    pub at: u32,
    pub note: u8,
    /// 0 marks a note off.
    pub vel: f32,
    pub src: u8,
}

#[derive(Clone, Copy, Debug)]
pub struct SeqLog {
    ev: [SeqEvent; SEQ_LOG_LEN],
    written: usize,
    read: usize,
    pub clock: u32,
}

impl Default for SeqLog {
    fn default() -> Self {
        Self {
            ev: [SeqEvent::default(); SEQ_LOG_LEN],
            written: 0,
            read: 0,
            clock: 0,
        }
    }
}

impl SeqLog {
    pub fn advance(&mut self) {
        self.clock = self.clock.wrapping_add(1);
    }

    pub fn push(&mut self, src: u8, note: u8, vel: f32) {
        self.ev[self.written % SEQ_LOG_LEN] = SeqEvent {
            at: self.clock,
            note,
            vel,
            src,
        };
        self.written = self.written.wrapping_add(1);
    }

    fn first_kept(&self) -> usize {
        self.written.saturating_sub(SEQ_LOG_LEN)
    }

    /// Every event still in the ring, oldest first.
    pub fn events(&self) -> impl Iterator<Item = SeqEvent> + '_ {
        (self.first_kept()..self.written).map(move |i| self.ev[i % SEQ_LOG_LEN])
    }

    pub fn clear(&mut self) {
        self.written = 0;
        self.read = 0;
    }

    /// Copy the events not yet drained into `out` (4 floats each); returns how many were written.
    pub fn drain(&mut self, out: &mut [f32]) -> usize {
        let mut i = self.read.max(self.first_kept());
        let mut n = 0;
        while i < self.written && (n + 1) * SEQ_EVENT_FLOATS <= out.len() {
            let e = self.ev[i % SEQ_LOG_LEN];
            let o = n * SEQ_EVENT_FLOATS;
            out[o] = self.clock.wrapping_sub(e.at) as f32;
            out[o + 1] = e.note as f32;
            out[o + 2] = e.vel;
            out[o + 3] = e.src as f32;
            n += 1;
            i += 1;
        }
        self.read = i;
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_keeps_the_newest_events_and_drains_once() {
        let mut log = SeqLog::default();
        for i in 0..(SEQ_LOG_LEN + 3) {
            log.push(SRC_ARP, (i % 100) as u8, 0.5);
            log.advance();
        }
        assert_eq!(log.events().count(), SEQ_LOG_LEN);
        assert_eq!(log.events().next().unwrap().at, 3);
        let mut out = [0.0_f32; 8];
        assert_eq!(log.drain(&mut out), 2);
        assert_eq!((out[0], out[1], out[3]), (512.0, 3.0, SRC_ARP as f32));
        let mut rest = vec![0.0_f32; SEQ_LOG_LEN * SEQ_EVENT_FLOATS];
        assert_eq!(log.drain(&mut rest), SEQ_LOG_LEN - 2);
        assert_eq!(log.drain(&mut rest), 0);
    }
}
