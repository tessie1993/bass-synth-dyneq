// Ported from SoundCraft (MIT OR Apache-2.0), craft-libs crates/time/src/soundcraft/tempo.rs
//! Meter (time signature) map in ticks at `PPQN`: changes sit on bar lines, bars count from 1.

pub const TPQ: i64 = super::PPQN as i64;
pub const MAX_METERS: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeterEvent {
    pub tick: i64,
    pub num: u32,
    pub den: u32,
}

impl MeterEvent {
    pub fn ticks_per_beat(&self) -> i64 {
        (TPQ * 4 / i64::from(self.den.max(1))).max(1)
    }
    pub fn ticks_per_bar(&self) -> i64 {
        self.ticks_per_beat().saturating_mul(i64::from(self.num.max(1)))
    }
}

/// 1-based bar and beat plus ticks within the beat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BarBeat {
    pub bar: i64,
    pub beat: i64,
    pub tick: i64,
}

pub fn valid_meter(num: u32, den: u32) -> bool {
    (1..=64).contains(&num) && [1, 2, 4, 8, 16, 32, 64].contains(&den)
}

fn ceil_div(num: i64, den: i64) -> i64 {
    num / den + i64::from(num % den != 0)
}

#[derive(Clone, Debug, PartialEq)]
pub struct MeterMap {
    meters: Vec<MeterEvent>,
}

impl Default for MeterMap {
    fn default() -> Self {
        Self::new()
    }
}

impl MeterMap {
    pub fn new() -> Self {
        Self { meters: vec![MeterEvent { tick: 0, num: 4, den: 4 }] }
    }

    pub fn meters(&self) -> &[MeterEvent] {
        &self.meters
    }

    /// A single 4/4 at tick 0.
    pub fn is_default(&self) -> bool {
        self.meters.len() == 1 && self.meters[0].num == 4 && self.meters[0].den == 4
    }

    /// Rebuilds from stored events (invalid ones dropped, tick 0 always present).
    pub fn from_events(ev: &[MeterEvent]) -> Self {
        let mut v: Vec<MeterEvent> = ev.iter().copied().filter(|e| e.tick >= 0 && valid_meter(e.num, e.den)).take(MAX_METERS).collect();
        v.sort_by_key(|e| e.tick);
        v.dedup_by_key(|e| e.tick);
        if v.first().map_or(true, |e| e.tick != 0) {
            let first = v.first().map_or(MeterEvent { tick: 0, num: 4, den: 4 }, |e| MeterEvent { tick: 0, ..*e });
            v.insert(0, first);
        }
        Self { meters: v }
    }

    /// Inserts or replaces the meter at the bar line at or before `tick`. Later changes keep their bar numbers.
    pub fn set(&mut self, tick: i64, num: u32, den: u32) -> bool {
        if !valid_meter(num, den) || (self.meters.len() >= MAX_METERS && !self.meters.iter().any(|e| e.tick == tick)) {
            return false;
        }
        let tick = if tick <= 0 { 0 } else { self.bar_start(self.bar_at(tick)) };
        let later = self.take_after(tick);
        self.put(MeterEvent { tick, num, den });
        self.restore_at_bars(later);
        true
    }

    /// Removes the change at `tick` (the one at 0 stays). Later changes keep their bar numbers.
    pub fn remove(&mut self, tick: i64) -> bool {
        if tick == 0 || !self.meters.iter().any(|e| e.tick == tick) {
            return false;
        }
        let later = self.take_after(tick);
        self.meters.retain(|e| e.tick != tick);
        self.restore_at_bars(later);
        true
    }

    fn put(&mut self, ev: MeterEvent) {
        match self.meters.binary_search_by(|e| e.tick.cmp(&ev.tick)) {
            Ok(i) => self.meters[i] = ev,
            Err(i) => self.meters.insert(i, ev),
        }
    }

    fn take_after(&mut self, tick: i64) -> Vec<(i64, MeterEvent)> {
        let mut later = Vec::new();
        let (mut bar, mut seg) = (1i64, 0i64);
        for (i, m) in self.meters.iter().enumerate() {
            let tpb = m.ticks_per_bar();
            if m.tick > tick {
                later.push((bar.saturating_add(m.tick.saturating_sub(seg) / tpb), *m));
            }
            if let Some(n) = self.meters.get(i + 1) {
                bar = bar.saturating_add(ceil_div(n.tick.saturating_sub(seg), tpb));
                seg = n.tick;
            }
        }
        self.meters.retain(|e| e.tick <= tick);
        later
    }

    fn last_segment(&self) -> (i64, i64) {
        let (mut bar, mut seg) = (1i64, 0i64);
        for (i, m) in self.meters.iter().enumerate() {
            if let Some(n) = self.meters.get(i + 1) {
                bar = bar.saturating_add(ceil_div(n.tick.saturating_sub(seg), m.ticks_per_bar()));
                seg = n.tick;
            }
        }
        (bar, seg)
    }

    fn restore_at_bars(&mut self, later: Vec<(i64, MeterEvent)>) {
        let (mut cur_bar, mut cur_tick) = self.last_segment();
        for (bar, ev) in later {
            let tick = if bar >= cur_bar {
                let tpb = self.meters.last().map_or(TPQ * 4, MeterEvent::ticks_per_bar);
                cur_tick.saturating_add(bar.saturating_sub(cur_bar).saturating_mul(tpb))
            } else {
                self.bar_start(bar)
            };
            self.put(MeterEvent { tick, ..ev });
            (cur_bar, cur_tick) = if bar >= cur_bar { (bar, tick) } else { self.last_segment() };
        }
    }

    /// Meter in effect at `tick`.
    pub fn at(&self, tick: i64) -> MeterEvent {
        let k = self.meters.partition_point(|e| e.tick <= tick);
        self.meters[k.saturating_sub(1)]
    }

    /// Tick of the first beat of `bar` (1-based; bars before 1 extend the first meter back).
    pub fn bar_start(&self, bar: i64) -> i64 {
        let first = self.meters[0];
        if bar < 1 {
            return bar.saturating_sub(1).saturating_mul(first.ticks_per_bar());
        }
        let (mut cur_bar, mut cur_tick) = (1i64, 0i64);
        for (i, m) in self.meters.iter().enumerate() {
            let tpb = m.ticks_per_bar();
            match self.meters.get(i + 1).map(|n| (n.tick, ceil_div(n.tick.saturating_sub(cur_tick), tpb))) {
                Some((nt, n)) if bar >= cur_bar.saturating_add(n) => {
                    cur_bar = cur_bar.saturating_add(n);
                    cur_tick = nt;
                }
                _ => return cur_tick.saturating_add((bar - cur_bar).saturating_mul(tpb)),
            }
        }
        cur_tick
    }

    fn bar_at(&self, tick: i64) -> i64 {
        self.bar_beat(tick).bar
    }

    /// Bar|beat|tick at `tick`.
    pub fn bar_beat(&self, tick: i64) -> BarBeat {
        if tick < 0 {
            let first = self.meters[0];
            let tpb = first.ticks_per_bar().unsigned_abs();
            let abs = tick.unsigned_abs();
            let back = i64::try_from(abs / tpb + u64::from(abs % tpb != 0)).unwrap_or(i64::MAX);
            let within = ((tpb - abs % tpb) % tpb) as i64;
            let bt = first.ticks_per_beat();
            return BarBeat { bar: 1i64.saturating_sub(back), beat: within / bt + 1, tick: within % bt };
        }
        let (mut bar, mut seg) = (1i64, 0i64);
        for (i, m) in self.meters.iter().enumerate() {
            let tpb = m.ticks_per_bar();
            if let Some(n) = self.meters.get(i + 1) {
                if tick >= n.tick {
                    bar = bar.saturating_add(ceil_div(n.tick.saturating_sub(seg), tpb));
                    seg = n.tick;
                    continue;
                }
            }
            let rel = tick - seg;
            let within = rel % tpb;
            let bt = m.ticks_per_beat();
            return BarBeat { bar: bar.saturating_add(rel / tpb), beat: within / bt + 1, tick: within % bt };
        }
        BarBeat { bar, beat: 1, tick: 0 }
    }

    pub fn tick_at(&self, bb: BarBeat) -> i64 {
        let start = self.bar_start(bb.bar);
        let m = self.at(start);
        start.saturating_add(bb.beat.saturating_sub(1).max(0).saturating_mul(m.ticks_per_beat())).saturating_add(bb.tick)
    }

    /// The first beat in [lo, hi) ticks and whether it starts a bar.
    pub fn beat_in(&self, lo: f64, hi: f64) -> Option<(f64, bool)> {
        let a = lo.ceil() as i64;
        let m = self.at(a);
        let bt = m.ticks_per_beat();
        let mut t = m.tick + ceil_div((a - m.tick).max(0), bt) * bt;
        if let Some(n) = self.meters.iter().find(|e| e.tick > m.tick) {
            t = t.min(n.tick);
        }
        if (t as f64) >= hi {
            return None;
        }
        Some((t as f64, self.bar_beat(t).beat == 1 && self.bar_beat(t).tick == 0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meter_change_counts_bars() {
        let mut m = MeterMap::new();
        assert!(m.set(TPQ * 8, 3, 4));
        assert_eq!(m.bar_beat(TPQ * 8), BarBeat { bar: 3, beat: 1, tick: 0 });
        assert_eq!(m.bar_beat(TPQ * 11), BarBeat { bar: 4, beat: 1, tick: 0 });
        assert_eq!(m.bar_start(4), TPQ * 11);
        let bb = BarBeat { bar: 4, beat: 2, tick: 10 };
        assert_eq!(m.bar_beat(m.tick_at(bb)), bb);
        assert_eq!(m.at(TPQ * 9).num, 3);
    }

    #[test]
    fn eighth_note_meters() {
        let mut m = MeterMap::new();
        m.set(0, 6, 8);
        assert_eq!(m.bar_beat(TPQ * 3), BarBeat { bar: 2, beat: 1, tick: 0 });
        assert_eq!(m.bar_beat(TPQ / 2), BarBeat { bar: 1, beat: 2, tick: 0 });
    }

    #[test]
    fn set_snaps_to_the_bar_line() {
        let mut m = MeterMap::new();
        m.set(TPQ * 5, 3, 4);
        assert_eq!(m.meters()[1].tick, TPQ * 4);
    }

    #[test]
    fn editing_an_early_meter_keeps_later_bars() {
        let mut m = MeterMap::new();
        m.set(TPQ * 8, 3, 4);
        m.set(TPQ * 14, 5, 4);
        let bars: Vec<i64> = m.meters().iter().map(|e| m.bar_beat(e.tick).bar).collect();
        assert_eq!(bars, vec![1, 3, 5]);
        m.set(0, 7, 8);
        let bars2: Vec<i64> = m.meters().iter().map(|e| m.bar_beat(e.tick).bar).collect();
        assert_eq!(bars2, bars, "later meters keep their bar numbers");
        assert!(m.meters().windows(2).all(|w| w[0].tick < w[1].tick));
        assert!(m.remove(m.meters()[1].tick));
        assert_eq!(m.bar_beat(m.meters()[1].tick).bar, 5);
        assert!(!m.remove(0));
    }

    #[test]
    fn rejects_bad_values() {
        let mut m = MeterMap::new();
        assert!(!m.set(0, 0, 4));
        assert!(!m.set(0, 4, 3));
        assert!(m.is_default());
    }

    #[test]
    fn beats_follow_the_meter() {
        let mut m = MeterMap::new();
        m.set(TPQ * 4, 6, 8);
        assert_eq!(m.beat_in(0.0, 1.0), Some((0.0, true)));
        assert_eq!(m.beat_in(1.0, TPQ as f64), None);
        assert_eq!(m.beat_in(TPQ as f64 * 3.5, TPQ as f64 * 4.6), Some((TPQ as f64 * 4.0, true)));
        assert_eq!(m.beat_in(TPQ as f64 * 4.1, TPQ as f64 * 4.6), Some((TPQ as f64 * 4.5, false)));
    }

    #[test]
    fn from_events_sanitizes() {
        let m = MeterMap::from_events(&[MeterEvent { tick: 960, num: 3, den: 4 }, MeterEvent { tick: 50, num: 0, den: 4 }]);
        assert_eq!(m.meters(), &[MeterEvent { tick: 0, num: 3, den: 4 }, MeterEvent { tick: 960, num: 3, den: 4 }]);
    }
}
