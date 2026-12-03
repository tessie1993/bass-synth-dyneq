use crate::fx::{FxParams, FxRack, X2_IN_FILTER, X2_IN_UTIL, X_CHO, X_CMP, X_EQ, X_FLA, X_PHA, X_REV, X_SHF};
use crate::sidechain::{NUM_TRACK_TAPS, SC_ID_BASE, SC_ID_END};

/// Seconds of silence (zero input, output below `QUIET`) after which a chain sleeps;
/// a running delay adds the longest delay line.
const SLEEP_S: f32 = 1.0;
const DELAY_SLEEP_S: f32 = 6.0;
const QUIET: f32 = 1e-6;

/// An insert chain built from the FX rack modules. The rack and its buffers are allocated on the
/// first edit; an empty chain passes audio through without touching it.
pub struct FxChain {
    pub params: FxParams,
    pub rack: Option<Box<FxRack>>,
    mask: u32,
    tail: u32,
    quiet: u32,
    hold: u32,
    sr: f32,
}

/// Parameters of a chain with every module out.
pub fn empty_params() -> FxParams {
    let mut p = FxParams::default();
    p.dist_enabled = false;
    p.hyper_enabled = false;
    p.ott_enabled = false;
    p.delay_enabled = false;
    p.mono_below_hz = 20.0;
    for i in [X_CHO, X_FLA, X_PHA, X_REV, X_CMP, X_EQ, X_SHF] {
        p.ext[i] = 0.0;
    }
    p.set_x2(X2_IN_FILTER, 0.0);
    p.set_x2(X2_IN_UTIL, 0.0);
    p
}

impl FxChain {
    pub fn new(sr: f32) -> Self {
        Self { params: empty_params(), rack: None, mask: 0, tail: 0, quiet: 0, hold: (SLEEP_S * sr) as u32, sr }
    }

    /// Send A default: reverb, fully wet.
    pub fn reverb_send(sr: f32) -> Self {
        let mut c = Self::new(sr);
        c.set(1455, 1.0);
        c.set(1459, 1.0);
        c.sleep();
        c
    }

    /// Send B default: delay, fully wet.
    pub fn delay_send(sr: f32) -> Self {
        let mut c = Self::new(sr);
        c.set(283, 1.0);
        c.set(286, 1.0);
        c.sleep();
        c
    }

    /// Starts asleep: nothing runs until audio arrives.
    pub fn sleep(&mut self) {
        self.quiet = self.hold;
    }

    /// Back to an empty chain (buffers kept, cleared).
    pub fn clear(&mut self) {
        self.params = empty_params();
        if let Some(r) = &mut self.rack {
            r.reset();
            r.sc.reset_params();
        }
        self.refresh();
        self.tail = 0;
    }

    /// Sets FX param `id` (the global FX ids 270-287, 1400-1484, 2000-2199, 3800-3823, sidechain 2600-2823) on this chain.
    pub fn set(&mut self, id: u32, v: f32) -> bool {
        if !v.is_finite() {
            return false;
        }
        let sc = (SC_ID_BASE..=SC_ID_END).contains(&id);
        if !sc && self.params.get_id(id).is_none() {
            return false;
        }
        if self.rack.is_none() {
            self.rack = Some(Box::new(FxRack::new(self.sr)));
        }
        if sc {
            if let Some(r) = &mut self.rack {
                r.sc.set(id, v);
            }
        } else {
            self.params.set_id(id, v);
            if matches!(id, 3900..=4199 | 4600..=4619) && self.params.pack_any_on() {
                if let Some(r) = &mut self.rack {
                    r.ensure_pack();
                }
            }
        }
        self.refresh();
        true
    }

    pub(crate) fn ensure_rack(&mut self) {
        if self.rack.is_none() {
            self.rack = Some(Box::new(FxRack::new(self.sr)));
        }
    }

    pub(crate) fn set_params(&mut self, p: FxParams) {
        if p.pack_any_on() {
            self.ensure_rack();
            if let Some(r) = &mut self.rack {
                r.ensure_pack();
            }
        }
        self.params = p;
        self.refresh();
    }

    pub fn get(&self, id: u32) -> f32 {
        if (SC_ID_BASE..=SC_ID_END).contains(&id) {
            return match &self.rack {
                Some(r) => r.sc.get(id),
                None => crate::sidechain::SC_DEFS[(id - SC_ID_BASE) as usize].2,
            };
        }
        self.params.get_id(id).unwrap_or(0.0)
    }

    fn refresh(&mut self) {
        let was = self.mask;
        self.mask = self.params.active_mask();
        if was != 0 && self.mask == 0 {
            self.tail = (0.02 * self.sr) as u32;
        }
        let delay = self.params.delay_enabled || self.params.ext[X_FLA] >= 0.5 || self.params.ext[X_CHO] >= 0.5 || self.params.pack_any_on();
        self.hold = ((if delay { DELAY_SLEEP_S } else { SLEEP_S }) * self.sr) as u32;
        self.quiet = 0;
    }

    /// Something in the chain runs (or is fading out).
    #[inline]
    pub fn live(&self) -> bool {
        self.rack.is_some() && (self.mask != 0 || self.tail > 0)
    }

    /// Asleep after a stretch of silence, or empty.
    #[inline]
    pub fn idle(&self) -> bool {
        !self.live() || self.quiet >= self.hold
    }

    /// Session sources this chain's sidechain reads.
    pub fn track_mask(&self) -> u16 {
        match &self.rack {
            Some(r) if self.live() && r.sc.any() => r.sc.track_mask,
            _ => 0,
        }
    }

    #[inline]
    pub fn process(&mut self, l: f32, r: f32, taps: &[[f32; 2]; NUM_TRACK_TAPS], bpm: f32, beats: f64) -> (f32, f32) {
        if !self.live() {
            return (l, r);
        }
        let silent_in = l == 0.0 && r == 0.0;
        if silent_in && self.quiet >= self.hold {
            return (0.0, 0.0);
        }
        let Some(rack) = &mut self.rack else { return (l, r) };
        if rack.sc.track_mask != 0 {
            rack.sc.track_taps = *taps;
        }
        rack.sc.beats = beats;
        rack.sc.bpm = bpm;
        self.params.bpm = bpm;
        let (ol, or) = rack.process_sample(l, r, &self.params, 0.0);
        if self.tail > 0 {
            self.tail -= 1;
        }
        if silent_in && ol.abs() < QUIET && or.abs() < QUIET {
            self.quiet += 1;
        } else {
            self.quiet = 0;
        }
        (ol, or)
    }
}
