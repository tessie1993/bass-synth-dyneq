//! Sidechain gain-reduction history of each FX module: kept by the engine as it renders, reported in telemetry.

use crate::sidechain::SC_MODULES;

/// Points per module.
pub const LEN: usize = 96;
/// Points per second.
pub const HZ: f32 = 20.0;
/// Telemetry offset of the history block: `LEN` points per module, oldest first.
pub const TELE_BASE: usize = 911;
pub const TELE_LEN: usize = LEN * SC_MODULES;

#[derive(Clone)]
pub struct ScHistory {
    ring: [[f32; LEN]; SC_MODULES],
    head: usize,
    peak: [f32; SC_MODULES],
    since: u64,
}

impl Default for ScHistory {
    fn default() -> Self {
        Self::new()
    }
}

impl ScHistory {
    pub fn new() -> Self {
        Self {
            ring: [[0.0; LEN]; SC_MODULES],
            head: 0,
            peak: [0.0; SC_MODULES],
            since: 0,
        }
    }

    /// `frames` samples at `sr` rendered with module gains `gain(m)` dB: holds the deepest of each, and every
    /// 1 / `HZ` s pushes it as the newest point.
    pub fn advance(&mut self, frames: usize, sr: f32, gain: impl Fn(usize) -> f32) {
        for (m, p) in self.peak.iter_mut().enumerate() {
            *p = p.min(gain(m));
        }
        self.since += frames as u64;
        let every = (sr / HZ).round().max(1.0) as u64;
        if self.since < every {
            return;
        }
        self.since %= every;
        for m in 0..SC_MODULES {
            self.ring[m][self.head] = self.peak[m];
            self.peak[m] = 0.0;
        }
        self.head = (self.head + 1) % LEN;
    }

    /// Module `m`'s points, oldest first, into `dst` (`LEN` long).
    pub fn write(&self, m: usize, dst: &mut [f32]) {
        let r = &self.ring[m.min(SC_MODULES - 1)];
        for (i, d) in dst.iter_mut().take(LEN).enumerate() {
            *d = r[(self.head + i) % LEN];
        }
    }

    /// Every module's points into the telemetry buffer `dst`.
    pub fn write_telemetry(&self, dst: &mut [f32]) {
        for m in 0..SC_MODULES {
            let at = TELE_BASE + m * LEN;
            if let Some(d) = dst.get_mut(at..at + LEN) {
                self.write(m, d);
            }
        }
    }
}

impl crate::BassSynthEngine {
    /// Counts a rendered block of `frames` samples into the sidechain history.
    pub(crate) fn sc_history_tick(&mut self, frames: usize) {
        let sr = self.sample_rate;
        let active = self.fx.sc.active;
        let gains: [f32; SC_MODULES] = core::array::from_fn(|m| {
            if active & (1 << m) != 0 {
                self.fx.sc_gain_db(m)
            } else {
                0.0
            }
        });
        self.fx.sc.hist.advance(frames, sr, |m| gains[m]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_lands_every_twentieth_of_a_second_holding_the_deepest_gain() {
        let mut h = ScHistory::new();
        let sr = 48_000.0;
        h.advance(1200, sr, |m| if m == 2 { -9.0 } else { 0.0 });
        h.advance(1100, sr, |m| if m == 2 { -3.0 } else { 0.0 });
        let mut out = [1.0; LEN];
        h.write(2, &mut out);
        assert!(out.iter().all(|&v| v == 0.0), "no point before 1/20 s");
        h.advance(200, sr, |m| if m == 2 { -1.0 } else { 0.0 });
        h.write(2, &mut out);
        assert_eq!(
            out[LEN - 1],
            -9.0,
            "the newest point is the deepest gain of its interval"
        );
        assert!(out[..LEN - 1].iter().all(|&v| v == 0.0));
        h.advance(2400, sr, |m| if m == 2 { -4.0 } else { 0.0 });
        h.write(2, &mut out);
        assert_eq!((out[LEN - 2], out[LEN - 1]), (-9.0, -4.0), "oldest first");
        h.write(0, &mut out);
        assert!(out.iter().all(|&v| v == 0.0));
    }

    #[test]
    fn the_ring_keeps_the_last_len_points() {
        let mut h = ScHistory::new();
        for i in 0..LEN + 5 {
            h.advance(2400, 48_000.0, |_| -(i as f32));
        }
        let mut out = [0.0; LEN];
        h.write(0, &mut out);
        assert_eq!(out[0], -5.0);
        assert_eq!(out[LEN - 1], -((LEN + 4) as f32));
    }

    #[test]
    fn the_engine_reports_the_history_in_telemetry() {
        let mut e = crate::BassSynthEngine::new(48_000.0);
        e.fx.sc
            .hist
            .advance(2400, 48_000.0, |m| if m == 8 { -6.0 } else { 0.0 });
        let mut t = vec![0.0; crate::TELEMETRY_LEN];
        e.write_telemetry(&mut t);
        assert_eq!(t[crate::telemetry::SC_HISTORY + 8 * LEN + LEN - 1], -6.0);
        assert_eq!(t[crate::telemetry::SC_HISTORY + 7 * LEN + LEN - 1], 0.0);
        let (mut l, mut r) = (vec![0.0; 128], vec![0.0; 128]);
        for _ in 0..19 {
            e.process_block(&mut l, &mut r);
        }
        e.write_telemetry(&mut t);
        assert_eq!(
            t[crate::telemetry::SC_HISTORY + 8 * LEN + LEN - 2],
            -6.0,
            "a rendered block advances it"
        );
        assert_eq!(
            t[crate::telemetry::SC_HISTORY + 8 * LEN + LEN - 1],
            0.0,
            "an off sidechain reads 0 dB"
        );
    }
}
