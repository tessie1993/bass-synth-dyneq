//! Clip player modelled on the the reference synth CLIP module: a piano-roll note sequence launched from the
//! transport or from held keys (KB SPAN), with play modes, rate, launch quantise and transpose.

use crate::arp::LAUNCH_QUANT_BEATS;
use crate::math::Rng;

pub const CLIP_NOTES: usize = 60;
/// Time unit is a 1/32 note; a clip is at most 4 bars.
pub const CLIP_MAX_SIXTEENTHS: u8 = 64;
pub const CLIP_POLY: usize = 16;
pub const CLIP_KEYS: usize = 8;
/// Key that plays a clip untransposed when KB SPAN is on (C3 on the on-screen keyboard).
pub const CLIP_ROOT_KEY: i32 = 48;
/// Clip RATE multipliers: 1/4x, 1/2x, 1x, 2x, 4x.
pub const CLIP_RATES: [f32; 5] = [0.25, 0.5, 1.0, 2.0, 4.0];
/// TIME slice lengths in 1/32 ticks: 1/16, 1/8, 1/4, 1/2, 1 bar, 2 bars, 4 bars.
pub const CLIP_SLICE_TICKS: [i32; 7] = [2, 4, 8, 16, 32, 64, 128];

pub const MODE_NORMAL: u8 = 0;
pub const MODE_REVERSE: u8 = 1;
pub const MODE_PENDULUM: u8 = 2;
pub const MODE_RANDOM: u8 = 3;
pub const MODE_RAND_NODUP: u8 = 4;
pub const MODE_RAND_START: u8 = 5;
pub const MODE_RAND_END: u8 = 6;
pub const MODE_ONE_SHOT: u8 = 7;
pub const MODE_STATIC: u8 = 8;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ClipNote {
    /// Start in 1/32 notes from the clip start (0..=127).
    pub start: u8,
    /// Length in 1/32 notes (1..=64); 0 marks an empty slot.
    pub len: u8,
    pub pitch: u8,
    /// 0..=15, played as (vel + 1) / 16.
    pub vel: u8,
}

impl ClipNote {
    pub fn new(start: u8, len: u8, pitch: u8, velocity: f32) -> Self {
        Self {
            start: start.min(127),
            len: len.clamp(1, 64),
            pitch: pitch.min(127),
            vel: ((velocity * 16.0).round() as i32 - 1).clamp(0, 15) as u8,
        }
    }

    pub fn velocity(&self) -> f32 {
        (self.vel as f32 + 1.0) / 16.0
    }

    /// One note per parameter: 0 = empty, otherwise 1 + start | (len-1)<<7 | pitch<<13 | vel<<20.
    /// The largest value is 2^24, which f32 holds exactly.
    pub fn pack(&self) -> f32 {
        if self.len == 0 {
            return 0.0;
        }
        let v =
            self.start as u32 | ((self.len as u32 - 1) << 7) | ((self.pitch as u32) << 13) | ((self.vel as u32) << 20);
        (v + 1) as f32
    }

    pub fn unpack(v: f32) -> Self {
        if !(v >= 1.0) || v > 16_777_216.0 {
            return Self::default();
        }
        let v = v as u32 - 1;
        Self {
            start: (v & 127) as u8,
            len: ((v >> 7) & 63) as u8 + 1,
            pitch: ((v >> 13) & 127) as u8,
            vel: ((v >> 20) & 15) as u8,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ClipParams {
    pub enabled: bool,
    /// Clip length in 16th notes (1..=64).
    pub length: u8,
    /// 0 = Off, 1 = Mono (keys launch the clip transposed relative to C3).
    pub kb_span: u8,
    pub trans: i8,
    pub mode: u8,
    pub time: u8,
    pub rate: u8,
    pub launch_quant: u8,
    pub retrig: bool,
    pub velo_trig: bool,
    pub note_gate: bool,
    pub swing: f32,
    pub swing_div: f32, // beats: swing lengthens the first of each pair
    /// Loop markers in 16ths; `loop_end` 0 is the clip end. Normal, Reverse and Pendulum loop between them.
    pub loop_start: u8,
    pub loop_end: u8,
    /// Where playback starts on launch, in 16ths.
    pub offset: u8,
    /// RATE feel: 0 straight, 1 triplet, 2 dotted.
    pub feel: u8,
}

impl ClipParams {
    /// Loop region in 1/32 ticks within a clip of `len_t` ticks.
    pub fn loop_ticks(&self, len_t: i32) -> (i32, i32) {
        let lo = self.loop_start as i32 * 2;
        let hi = if self.loop_end == 0 {
            len_t
        } else {
            (self.loop_end as i32 * 2).min(len_t)
        };
        if lo < hi {
            (lo, hi)
        } else {
            (0, len_t)
        }
    }

    fn feel_mul(&self) -> f32 {
        match self.feel {
            1 => 2.0 / 3.0,
            2 => 1.5,
            _ => 1.0,
        }
    }
}

impl Default for ClipParams {
    fn default() -> Self {
        Self {
            enabled: true,
            length: 16,
            kb_span: 0,
            trans: 0,
            mode: MODE_NORMAL,
            time: 2,
            rate: 2,
            launch_quant: 1,
            retrig: false,
            velo_trig: false,
            note_gate: true,
            swing: 0.0,
            swing_div: 0.25,
            loop_start: 0,
            loop_end: 0,
            offset: 0,
            feel: 0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ClipOut {
    pub offs: [u8; CLIP_POLY],
    pub n_off: usize,
    pub ons: [(u8, f32); CLIP_POLY],
    pub n_on: usize,
}

impl Default for ClipOut {
    fn default() -> Self {
        Self {
            offs: [0; CLIP_POLY],
            n_off: 0,
            ons: [(0, 0.0); CLIP_POLY],
            n_on: 0,
        }
    }
}

impl ClipOut {
    fn off(&mut self, n: u8) {
        if self.n_off < CLIP_POLY {
            self.offs[self.n_off] = n;
            self.n_off += 1;
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Clip {
    pub notes: [ClipNote; CLIP_NOTES],
    active: bool,
    transport: bool,
    stop_pending: bool,
    restart_pending: bool,
    waiting: bool,
    launch_grid: Option<i64>,
    tick: i32,
    dir: i32,
    frac: f32,
    slices_left: i32,
    played_ticks: i32,
    keys: [(u8, f32); CLIP_KEYS],
    n_keys: usize,
    key_trans: i32,
    key_vel: f32,
    playing: [(u8, f32); CLIP_POLY],
    n_play: usize,
    /// Playhead in 1/32 ticks, or -1 when stopped.
    pub position: f32,
    /// Most recent pitch started by the clip, or -1.
    pub last_note: i32,
}

impl Default for Clip {
    fn default() -> Self {
        Self {
            notes: [ClipNote::default(); CLIP_NOTES],
            active: false,
            transport: false,
            stop_pending: false,
            restart_pending: false,
            waiting: false,
            launch_grid: None,
            tick: 0,
            dir: 1,
            frac: 0.0,
            slices_left: 0,
            played_ticks: 0,
            keys: [(0, 0.0); CLIP_KEYS],
            n_keys: 0,
            key_trans: 0,
            key_vel: 1.0,
            playing: [(0, 0.0); CLIP_POLY],
            n_play: 0,
            position: -1.0,
            last_note: -1,
        }
    }
}

impl Clip {
    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn transport_on(&self) -> bool {
        self.transport
    }

    pub fn needs_tick(&self) -> bool {
        self.active || self.stop_pending || self.n_play > 0
    }

    pub fn is_sounding(&self) -> bool {
        self.n_play > 0
    }

    /// Forget sounding notes and trigger keys without touching the note data.
    pub fn panic(&mut self) {
        self.n_play = 0;
        self.n_keys = 0;
    }

    pub fn clear_notes(&mut self) {
        self.notes = [ClipNote::default(); CLIP_NOTES];
    }

    /// Build notes from the old 16th-step format: note < 0 is a rest, velocity 0 ties the previous note.
    pub fn set_from_steps(&mut self, steps: &[(i8, f32)]) {
        self.clear_notes();
        let mut slot = 0;
        let mut i = 0;
        while i < steps.len() && i < CLIP_MAX_SIXTEENTHS as usize && slot < CLIP_NOTES {
            let (n, vel) = steps[i];
            let mut j = i + 1;
            if n >= 0 && vel > 0.0 {
                while j < steps.len() && steps[j].0 >= 0 && steps[j].1 <= 0.0 {
                    j += 1;
                }
                self.notes[slot] = ClipNote::new((i * 2) as u8, ((j - i) * 2) as u8, n as u8, vel);
                slot += 1;
            }
            i = j;
        }
    }

    fn restart(&mut self, p: &ClipParams, rng: &mut Rng) {
        let len_t = p.length.clamp(1, CLIP_MAX_SIXTEENTHS) as i32 * 2;
        let (_, hi) = p.loop_ticks(len_t);
        let start = (p.offset as i32 * 2).min(len_t - 1);
        self.dir = if p.mode == MODE_REVERSE { -1 } else { 1 };
        self.tick = match p.mode {
            MODE_REVERSE => (hi - 1 - start).max(0),
            MODE_NORMAL | MODE_PENDULUM | MODE_ONE_SHOT => start,
            _ => 0,
        };
        self.frac = 0.0;
        self.played_ticks = 0;
        self.slices_left = self.pick_slice_count(p, rng);
    }

    fn slice_ticks(p: &ClipParams) -> (i32, i32) {
        let len_t = p.length.clamp(1, CLIP_MAX_SIXTEENTHS) as i32 * 2;
        let slice = CLIP_SLICE_TICKS[(p.time as usize).min(CLIP_SLICE_TICKS.len() - 1)].min(len_t);
        (slice, (len_t + slice - 1) / slice)
    }

    fn pick_slice_count(&self, p: &ClipParams, rng: &mut Rng) -> i32 {
        let (_, count) = Self::slice_ticks(p);
        1 + ((rng.next_f32() * count as f32) as i32).min(count - 1)
    }

    fn launch(&mut self, p: &ClipParams, quantise: bool) {
        if self.active && !p.retrig {
            return;
        }
        self.active = true;
        self.stop_pending = false;
        self.restart_pending = true;
        self.waiting = quantise && p.launch_quant > 0;
        self.launch_grid = None;
    }

    /// Transport play/stop. `quantise` is true when another clock-synced source is already running.
    pub fn set_transport(&mut self, on: bool, p: &ClipParams, quantise: bool) {
        if on == self.transport {
            return;
        }
        self.transport = on;
        if on {
            self.launch(p, quantise);
        } else if self.n_keys == 0 || p.kb_span == 0 {
            self.stop();
        }
    }

    pub fn stop(&mut self) {
        self.stop_pending = true;
        self.n_keys = 0;
    }

    /// Returns true when the key was taken as a clip trigger (KB SPAN) and must not sound itself.
    pub fn key_down(&mut self, note: u8, vel: f32, p: &ClipParams, quantise: bool) -> bool {
        if !p.enabled || p.kb_span == 0 {
            return false;
        }
        if self.n_keys == CLIP_KEYS {
            self.keys.copy_within(1..CLIP_KEYS, 0);
            self.n_keys -= 1;
        }
        self.keys[self.n_keys] = (note, vel);
        self.n_keys += 1;
        self.key_trans = note as i32 - CLIP_ROOT_KEY;
        self.key_vel = vel;
        self.launch(p, quantise || self.active);
        true
    }

    pub fn key_up(&mut self, note: u8, p: &ClipParams) -> bool {
        let Some(pos) = self.keys[..self.n_keys].iter().position(|k| k.0 == note) else {
            return false;
        };
        self.keys.copy_within(pos + 1..self.n_keys, pos);
        self.n_keys -= 1;
        if self.n_keys > 0 {
            let (n, v) = self.keys[self.n_keys - 1];
            self.key_trans = n as i32 - CLIP_ROOT_KEY;
            self.key_vel = v;
        } else if p.note_gate && !self.transport {
            self.stop_pending = true;
        }
        true
    }

    fn release_all(&mut self, out: &mut ClipOut) {
        for pl in &self.playing[..self.n_play] {
            out.off(pl.0);
        }
        self.n_play = 0;
    }

    fn fire(&mut self, p: &ClipParams, tick: i32, len_t: i32, tick_samples: f32, hold: bool, out: &mut ClipOut) {
        for i in 0..CLIP_NOTES {
            let n = self.notes[i];
            if n.len == 0 || n.start as i32 != tick || n.start as i32 >= len_t {
                continue;
            }
            let trans = p.trans as i32 + if p.kb_span > 0 { self.key_trans } else { 0 };
            let pitch = (n.pitch as i32 + trans).clamp(0, 127) as u8;
            let vel = if p.velo_trig && p.kb_span > 0 {
                n.velocity() * self.key_vel
            } else {
                n.velocity()
            };
            let gate = if hold {
                f32::INFINITY
            } else {
                n.len as f32 * tick_samples
            };
            if let Some(j) = self.playing[..self.n_play].iter().position(|pl| pl.0 == pitch) {
                out.off(pitch);
                self.playing[j].1 = gate;
            } else if self.n_play < CLIP_POLY {
                self.playing[self.n_play] = (pitch, gate);
                self.n_play += 1;
            } else {
                continue;
            }
            if out.n_on < CLIP_POLY {
                out.ons[out.n_on] = (pitch, vel.clamp(0.02, 1.0));
                out.n_on += 1;
                self.last_note = pitch as i32;
            }
        }
    }

    fn advance(&mut self, p: &ClipParams, len_t: i32, rng: &mut Rng) {
        let (slice, count) = Self::slice_ticks(p);
        let jump = |rng: &mut Rng, avoid: i32| -> i32 {
            if count <= 1 {
                return 0;
            }
            if avoid >= 0 {
                let k = ((rng.next_f32() * (count - 1) as f32) as i32).min(count - 2);
                (if k >= avoid { k + 1 } else { k }) * slice
            } else {
                ((rng.next_f32() * count as f32) as i32).min(count - 1) * slice
            }
        };
        self.played_ticks += 1;
        let (lo, hi) = p.loop_ticks(len_t);
        match p.mode {
            MODE_REVERSE => {
                self.tick -= 1;
                if self.tick < lo {
                    self.tick = hi - 1;
                }
            }
            MODE_PENDULUM => {
                if hi - lo > 1 {
                    if self.tick + self.dir >= hi || self.tick + self.dir < lo {
                        self.dir = -self.dir;
                    }
                    self.tick += self.dir;
                }
            }
            MODE_RANDOM | MODE_RAND_NODUP => {
                let cur = self.tick / slice;
                self.tick += 1;
                if self.tick >= len_t || self.tick % slice == 0 {
                    self.tick = jump(rng, if p.mode == MODE_RAND_NODUP { cur } else { -1 });
                }
            }
            MODE_RAND_START => {
                self.tick += 1;
                if self.tick >= len_t {
                    self.tick = jump(rng, -1);
                }
            }
            MODE_RAND_END => {
                self.tick += 1;
                if self.tick >= len_t || self.played_ticks >= self.slices_left * slice {
                    self.tick = 0;
                    self.played_ticks = 0;
                    self.slices_left = self.pick_slice_count(p, rng);
                }
            }
            MODE_ONE_SHOT => {
                self.tick += 1;
                if self.tick >= len_t {
                    self.active = false;
                    self.transport = false;
                    self.position = -1.0;
                }
            }
            _ => {
                self.tick += 1;
                if self.tick >= hi {
                    self.tick = lo;
                }
            }
        }
    }

    /// Advance one sample.
    pub fn tick(&mut self, p: &ClipParams, bpm: f32, sr: f32, song_beats: f64, rng: &mut Rng, out: &mut ClipOut) {
        out.n_off = 0;
        out.n_on = 0;
        let mut i = 0;
        while i < self.n_play {
            self.playing[i].1 -= 1.0;
            if self.playing[i].1 <= 0.0 {
                out.off(self.playing[i].0);
                self.n_play -= 1;
                self.playing[i] = self.playing[self.n_play];
            } else {
                i += 1;
            }
        }
        if self.stop_pending || (self.active && !p.enabled) {
            self.stop_pending = false;
            self.active = false;
            self.transport = self.transport && p.enabled;
            self.position = -1.0;
            self.release_all(out);
        }
        if !self.active {
            if self.n_play > 0 && self.playing[..self.n_play].iter().any(|pl| pl.1.is_infinite()) {
                self.release_all(out);
            }
            return;
        }
        if self.waiting {
            let q = LAUNCH_QUANT_BEATS[(p.launch_quant as usize).min(LAUNCH_QUANT_BEATS.len() - 1)] as f64;
            let grid = if q > 0.0 { (song_beats / q).floor() as i64 } else { 0 };
            match self.launch_grid {
                _ if q <= 0.0 => self.waiting = false,
                Some(g) if g != grid => self.waiting = false,
                Some(_) => return,
                None => {
                    self.launch_grid = Some(grid);
                    return;
                }
            }
        }
        if self.restart_pending {
            self.restart_pending = false;
            self.release_all(out);
            self.restart(p, rng);
        }
        let len_t = p.length.clamp(1, CLIP_MAX_SIXTEENTHS) as i32 * 2;
        if self.tick >= len_t {
            self.tick = 0;
        }
        if self.frac <= 0.0 {
            let rate = CLIP_RATES[(p.rate as usize).min(CLIP_RATES.len() - 1)];
            let base = sr * 60.0 * p.feel_mul() / (bpm.clamp(40.0, 240.0) * 8.0 * rate);
            // a tick is a 32nd: swing pairs of the swing division, in ticks
            let w = |t: i32| crate::modulation::swing_time(t as f64, p.swing, 8.0 * p.swing_div);
            let tick_len = base * (w(self.tick + 1) - w(self.tick)) as f32;
            if p.mode == MODE_STATIC {
                if self.played_ticks == 0 {
                    self.fire(p, 0, len_t, base, true, out);
                    self.played_ticks = 1;
                }
                self.position = 0.0;
                self.frac = 1.0;
            } else {
                self.position = self.tick as f32;
                self.fire(p, self.tick, len_t, base, false, out);
                self.frac += tick_len;
                self.advance(p, len_t, rng);
            }
        }
        self.frac -= 1.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;
    const TICK: usize = 3000; // 1/32 at 120 bpm

    fn clip(notes: &[(u8, u8, u8)]) -> Clip {
        let mut c = Clip::default();
        for (i, &(start, len, pitch)) in notes.iter().enumerate() {
            c.notes[i] = ClipNote::new(start, len, pitch, 1.0);
        }
        c
    }

    fn run(c: &mut Clip, p: &ClipParams, samples: usize) -> (Vec<(usize, u8)>, Vec<(usize, u8)>) {
        let mut rng = Rng::new(3);
        let mut out = ClipOut::default();
        let (mut ons, mut offs) = (Vec::new(), Vec::new());
        for s in 0..samples {
            c.tick(p, 120.0, SR, s as f64 / 24_000.0, &mut rng, &mut out);
            for &n in &out.offs[..out.n_off] {
                offs.push((s, n));
            }
            for &(n, _) in &out.ons[..out.n_on] {
                ons.push((s, n));
            }
        }
        (ons, offs)
    }

    fn params(length: u8) -> ClipParams {
        ClipParams {
            length,
            launch_quant: 0,
            ..Default::default()
        }
    }

    #[test]
    fn note_packs_into_one_exact_f32() {
        for n in [
            ClipNote::new(0, 1, 0, 0.07),
            ClipNote::new(127, 64, 127, 1.0),
            ClipNote::new(34, 7, 41, 0.6),
        ] {
            assert_eq!(ClipNote::unpack(n.pack()), n);
            assert_eq!(ClipNote::unpack(format!("{}", n.pack()).parse::<f32>().unwrap()), n);
        }
        assert_eq!(ClipNote::new(127, 64, 127, 1.0).pack(), 16_777_216.0);
        assert_eq!(ClipNote::unpack(0.0).len, 0);
        assert_eq!(ClipNote::default().pack(), 0.0);
    }

    #[test]
    fn plays_notes_and_loops() {
        let mut c = clip(&[(0, 2, 36), (4, 4, 43)]);
        let p = params(4);
        c.set_transport(true, &p, false);
        let (ons, offs) = run(&mut c, &p, TICK * 17);
        assert_eq!(
            ons,
            [
                (0, 36),
                (TICK * 4, 43),
                (TICK * 8, 36),
                (TICK * 12, 43),
                (TICK * 16, 36)
            ]
        );
        assert_eq!(offs, [(TICK * 2, 36), (TICK * 8, 43), (TICK * 10, 36), (TICK * 16, 43)]);
        c.set_transport(false, &p, false);
        let (ons, offs) = run(&mut c, &p, TICK * 8);
        assert!(ons.is_empty());
        assert_eq!(offs, [(0, 36)]);
        assert!(!c.is_active());
    }

    #[test]
    fn polyphonic_notes_start_together() {
        let mut c = clip(&[(0, 4, 36), (0, 4, 43), (0, 4, 48)]);
        let p = params(4);
        c.set_transport(true, &p, false);
        let (ons, _) = run(&mut c, &p, 10);
        assert_eq!(ons, [(0, 36), (0, 43), (0, 48)]);
    }

    #[test]
    fn length_trans_and_rate() {
        let mut c = clip(&[(0, 1, 36), (6, 1, 40)]);
        let mut p = params(2);
        p.trans = 5;
        p.rate = 3;
        c.set_transport(true, &p, false);
        let (ons, _) = run(&mut c, &p, TICK * 5);
        // the note at tick 6 lies past the 2/16 length; 2x rate loops every 2 ticks of real time
        assert_eq!(ons, [(0, 41), (TICK * 2, 41), (TICK * 4, 41)]);
    }

    #[test]
    fn keys_launch_the_clip_transposed() {
        let mut c = clip(&[(0, 2, 36), (4, 2, 38)]);
        let mut p = params(4);
        assert!(!c.key_down(55, 1.0, &p, false));
        p.kb_span = 1;
        p.velo_trig = true;
        assert!(c.key_down(55, 0.5, &p, false));
        let mut rng = Rng::new(1);
        let mut out = ClipOut::default();
        c.tick(&p, 120.0, SR, 0.0, &mut rng, &mut out);
        assert_eq!(out.ons[0].0, 36 + 7);
        assert!((out.ons[0].1 - 0.5).abs() < 1e-5);
        assert!(c.key_down(48, 1.0, &p, false));
        let (ons, _) = run(&mut c, &p, TICK * 5);
        assert_eq!(ons, [(TICK * 4 - 1, 38)]);
        assert!(c.key_up(48, &p));
        let (ons, _) = run(&mut c, &p, TICK * 4);
        assert_eq!(ons, [(TICK * 3 - 1, 43)]);
        assert!(c.key_up(55, &p));
        let (ons, offs) = run(&mut c, &p, TICK * 8);
        assert!(ons.is_empty() && !c.is_active());
        assert_eq!(offs.len(), 1);
    }

    #[test]
    fn retrig_restarts_and_note_gate_off_keeps_playing() {
        let mut c = clip(&[(0, 1, 36), (4, 1, 38)]);
        let mut p = params(4);
        p.kb_span = 1;
        p.retrig = true;
        p.note_gate = false;
        c.key_down(48, 1.0, &p, false);
        run(&mut c, &p, TICK * 2);
        c.key_up(48, &p);
        c.key_down(50, 1.0, &p, false);
        let (ons, _) = run(&mut c, &p, TICK * 5);
        assert_eq!(ons, [(0, 38), (TICK * 4, 40)]);
        c.key_up(50, &p);
        let (ons, _) = run(&mut c, &p, TICK * 8);
        assert_eq!(ons.len(), 2);
        c.stop();
        run(&mut c, &p, 4);
        assert!(!c.is_active());
    }

    #[test]
    fn play_modes_move_the_playhead() {
        let notes = [(0, 1, 40), (2, 1, 41), (4, 1, 42), (6, 1, 43)];
        let seq = |mode: u8, ticks: usize| -> Vec<u8> {
            let mut c = clip(&notes);
            let mut p = params(4);
            p.mode = mode;
            p.time = 0;
            c.set_transport(true, &p, false);
            run(&mut c, &p, TICK * ticks).0.iter().map(|e| e.1).collect()
        };
        assert_eq!(seq(MODE_NORMAL, 10), [40, 41, 42, 43, 40]);
        assert_eq!(seq(MODE_REVERSE, 10), [43, 42, 41, 40, 43]);
        assert_eq!(seq(MODE_PENDULUM, 18), [40, 41, 42, 43, 43, 42, 41, 40, 41]);
        assert_eq!(seq(MODE_ONE_SHOT, 40), [40, 41, 42, 43]);
        let r = seq(MODE_RANDOM, 200);
        assert_eq!(r.len(), 100);
        assert!((40..=43).all(|n| r.contains(&n)));
        let r = seq(MODE_RAND_NODUP, 200);
        assert!(r.windows(2).all(|w| w[0] != w[1]));
        let r = seq(MODE_RAND_START, 200);
        assert_eq!(&r[..4], [40, 41, 42, 43]);
        assert!(r.windows(2).all(|w| w[1] == w[0] + 1 || w[0] == 43));
        let r = seq(MODE_RAND_END, 200);
        assert!(r.windows(2).all(|w| w[1] == w[0] + 1 || w[1] == 40));
        assert!(r.windows(2).any(|w| w[0] != 43 && w[1] == 40));
    }

    #[test]
    fn offset_starts_late_and_loop_markers_bound_the_repeat() {
        let notes = [(0, 1, 40), (2, 1, 41), (4, 1, 42), (6, 1, 43)];
        let seq = |mode: u8, offset: u8, lo: u8, hi: u8, ticks: usize| -> Vec<u8> {
            let mut c = clip(&notes);
            let mut p = params(4);
            p.mode = mode;
            p.offset = offset;
            p.loop_start = lo;
            p.loop_end = hi;
            c.set_transport(true, &p, false);
            run(&mut c, &p, TICK * ticks).0.iter().map(|e| e.1).collect()
        };
        assert_eq!(seq(MODE_NORMAL, 3, 0, 0, 8), [43, 40, 41, 42]);
        assert_eq!(seq(MODE_NORMAL, 0, 1, 3, 10), [40, 41, 42, 41, 42]);
        assert_eq!(seq(MODE_REVERSE, 0, 1, 3, 8), [42, 41, 42, 41]);
        assert_eq!(seq(MODE_NORMAL, 0, 3, 1, 8), [40, 41, 42, 43]);
    }

    #[test]
    fn triplet_and_dotted_feel_scale_the_tick() {
        let mut c = clip(&[(0, 1, 40), (2, 1, 41)]);
        let mut p = params(2);
        p.feel = 1;
        c.set_transport(true, &p, false);
        let (ons, _) = run(&mut c, &p, TICK * 3);
        assert_eq!(ons, [(0, 40), (TICK * 4 / 3, 41), (TICK * 8 / 3, 40)]);
        p.feel = 2;
        let mut c = clip(&[(0, 1, 40), (2, 1, 41)]);
        c.set_transport(true, &p, false);
        let (ons, _) = run(&mut c, &p, TICK * 4);
        assert_eq!(ons, [(0, 40), (TICK * 3, 41)]);
    }

    #[test]
    fn static_mode_holds_the_first_events() {
        let mut c = clip(&[(0, 1, 40), (0, 1, 47), (2, 1, 41)]);
        let mut p = params(4);
        p.mode = MODE_STATIC;
        c.set_transport(true, &p, false);
        let (ons, offs) = run(&mut c, &p, TICK * 20);
        assert_eq!(ons, [(0, 40), (0, 47)]);
        assert!(offs.is_empty());
        c.set_transport(false, &p, false);
        let (_, offs) = run(&mut c, &p, 10);
        assert_eq!(offs.len(), 2);
    }

    #[test]
    fn swing_delays_offbeat_sixteenths() {
        let mut c = clip(&[(0, 1, 40), (2, 1, 41), (4, 1, 42)]);
        let mut p = params(4);
        p.swing = 0.5;
        c.set_transport(true, &p, false);
        let (ons, _) = run(&mut c, &p, TICK * 5);
        assert_eq!(ons, [(0, 40), (TICK * 3, 41), (TICK * 4, 42)]);
    }

    #[test]
    fn swing_division_sets_the_swung_pair() {
        let mut c = clip(&[(0, 1, 40), (2, 1, 41), (4, 1, 42)]);
        let mut p = params(4);
        p.swing = 0.5;
        p.swing_div = 0.5;
        c.set_transport(true, &p, false);
        let (ons, _) = run(&mut c, &p, TICK * 7);
        assert_eq!(
            ons,
            [(0, 40), (TICK * 3, 41), (TICK * 6, 42)],
            "1/8 swing moves the off-beat eighth"
        );
    }

    #[test]
    fn launch_quant_waits_for_the_next_grid_line() {
        let mut c = clip(&[(0, 1, 40)]);
        let mut p = params(4);
        p.launch_quant = 3;
        c.set_transport(true, &p, true);
        let mut rng = Rng::new(1);
        let mut out = ClipOut::default();
        let mut first = None;
        for s in 0..48_000usize {
            c.tick(&p, 120.0, SR, 0.25 + s as f64 / 24_000.0, &mut rng, &mut out);
            if out.n_on > 0 && first.is_none() {
                first = Some(s);
            }
        }
        assert!((first.unwrap() as i64 - 18_000).abs() < 3);
    }

    #[test]
    fn old_step_clips_become_notes_with_ties() {
        let mut c = Clip::default();
        c.set_from_steps(&[
            (26, 1.0),
            (26, 0.0),
            (26, 0.0),
            (-1, 0.0),
            (29, 0.5),
            (31, 0.9),
            (-1, 0.0),
            (33, 0.0),
        ]);
        let got: Vec<(u8, u8, u8)> = c
            .notes
            .iter()
            .filter(|n| n.len > 0)
            .map(|n| (n.start, n.len, n.pitch))
            .collect();
        assert_eq!(got, [(0, 6, 26), (8, 2, 29), (10, 2, 31)]);
        assert!((c.notes[1].velocity() - 0.5).abs() < 0.04);
    }
}
