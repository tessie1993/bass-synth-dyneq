use super::pool::Sample;

pub const NOTE_FIELDS: usize = 5;
pub const MAX_WARP_MARKERS: usize = 256;
pub const MAX_SLICES: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Note {
    pub start: f64,
    pub len: f64,
    pub pitch: u8,
    pub vel: f32,
    pub mute: bool,
    /// Probability 0..1 that the note sounds on each pass.
    pub chance: f32,
    /// Release velocity 0..1.
    pub rel: f32,
    /// Id unique within its clip (0 = not yet assigned).
    pub id: u32,
    /// Velocity deviation -1..1: each pass adds `dev` x a random 0..1 to the velocity.
    pub dev: f32,
}

impl Note {
    pub fn new(start: f64, len: f64, pitch: u8, vel: f32) -> Self {
        Self { start, len, pitch, vel, mute: false, chance: 1.0, rel: 0.5, id: 0, dev: 0.0 }
    }
}

/// Fields of a full note record: id, start, length, pitch, velocity, mute, chance, release velocity.
pub const NOTE_REC: usize = 8;

/// Controller lanes of a MIDI clip.
pub const CTL_BEND: u8 = 0;
pub const CTL_MOD: u8 = 1;
pub const MAX_CTL_POINTS: usize = 4096;
pub const MAX_ENV_POINTS: usize = 256;
/// Semitones of a full pitch-bend lane value.
pub const CLIP_BEND_ST: f32 = 2.0;

/// A stepped controller value: pitch bend -1..1 or mod wheel 0..1 from `tick` on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CtlPoint {
    pub tick: f64,
    pub lane: u8,
    pub val: f32,
}

#[derive(Clone, Debug)]
pub struct MidiClip {
    pub notes: Vec<Note>,
    /// End marker in ticks.
    pub length: f64,
    pub looped: bool,
    /// Deactivated.
    pub mute: bool,
    pub ctl: Vec<CtlPoint>,
    pub name: String,
    /// Palette index, -1 = the track colour.
    pub color: i32,
    /// Start marker in ticks.
    pub start_mark: f64,
    pub loop_start: f64,
    /// Loop length in ticks; 0 = from the loop start to the end marker.
    pub loop_len: f64,
    pub sig_num: u8,
    pub sig_den: u8,
    /// Bumped on every edit.
    pub rev: u32,
    pub next_id: u32,
    /// Groove pool index applied at playback, -1 none.
    pub groove: i32,
    /// Own key root 0..11 and scale type, root -1 = the song's key.
    pub key_root: i8,
    pub key_scale: u8,
}

impl Default for MidiClip {
    fn default() -> Self {
        Self {
            notes: Vec::new(),
            length: 0.0,
            looped: false,
            mute: false,
            ctl: Vec::new(),
            name: String::new(),
            color: -1,
            start_mark: 0.0,
            loop_start: 0.0,
            loop_len: 0.0,
            sig_num: 4,
            sig_den: 4,
            rev: 0,
            next_id: 1,
            groove: -1,
            key_root: -1,
            key_scale: 0,
        }
    }
}

pub const MAX_NAME: usize = 64;

/// Keeps at most `MAX_NAME` characters.
pub fn clip_name(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(MAX_NAME).collect()
}

impl MidiClip {
    pub fn sort_notes(&mut self) {
        self.notes.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.pitch.cmp(&b.pitch)).then(a.id.cmp(&b.id)));
    }

    /// Gives every note without an id, or with an id an earlier note already holds, a new id.
    pub fn assign_ids(&mut self) {
        let mut seen = std::collections::HashSet::with_capacity(self.notes.len());
        for n in &self.notes {
            if n.id >= self.next_id {
                self.next_id = n.id + 1;
            }
        }
        for n in &mut self.notes {
            if n.id == 0 || !seen.insert(n.id) {
                n.id = self.next_id;
                self.next_id += 1;
                seen.insert(n.id);
            }
        }
        self.rev = self.rev.wrapping_add(1);
    }

    pub fn note_index(&self, id: u32) -> Option<usize> {
        self.notes.iter().position(|n| n.id == id)
    }

    /// Loop start and loop end in ticks.
    pub fn loop_bounds(&self) -> (f64, f64) {
        let ls = self.loop_start.max(0.0);
        let l = if self.loop_len > 0.0 { self.loop_len } else { (self.length - ls).max(0.0) };
        (ls, ls + l)
    }

    /// Calls `f(off, ca, cb, cs, ce)` for each stretch of content played in local time [la, lb):
    /// content tick c sounds at local tick c + off; [ca, cb) is the part inside the window and
    /// [cs, ce) the whole stretch. Loop off: start marker to end marker; loop on: start marker to
    /// the loop end, then the loop over and over.
    pub fn segments(&self, looped: bool, la: f64, lb: f64, mut f: impl FnMut(f64, f64, f64, f64, f64)) {
        if !(lb > la) {
            return;
        }
        if looped && self.length > 0.0 {
            let (ls, le) = self.loop_bounds();
            let l = le - ls;
            if l > 1e-9 {
                let s0 = if self.start_mark < le { self.start_mark.max(0.0) } else { ls };
                let first = le - s0;
                if la < first {
                    let off = -s0;
                    f(off, la - off, lb.min(first) - off, s0, le);
                }
                if lb > first {
                    let mut k = ((la - first) / l).floor().max(0.0);
                    loop {
                        let from = first + k * l;
                        if from >= lb {
                            break;
                        }
                        let off = from - ls;
                        let (a, b) = (la.max(from), lb.min(from + l));
                        if b > a {
                            f(off, a - off, b - off, ls, le);
                        }
                        k += 1.0;
                    }
                }
                return;
            }
        }
        let end = if self.length > 0.0 { self.length } else { f64::INFINITY };
        let s0 = self.start_mark.max(0.0);
        let s0 = if s0 < end { s0 } else { 0.0 };
        let off = -s0;
        let (ca, cb) = (la - off, (lb - off).min(end));
        if cb > ca {
            f(off, ca, cb, s0, end);
        }
    }

    /// Content tick playing at local tick `u`, or None past the end.
    pub fn content_at(&self, looped: bool, u: f64) -> Option<f64> {
        let mut out = None;
        self.segments(looped, u, u + 1e-6, |_, ca, _, _, _| {
            if out.is_none() {
                out = Some(ca);
            }
        });
        out
    }

    /// Length of local time the clip plays once without looping (start marker to end marker).
    pub fn played_len(&self) -> f64 {
        (self.length - self.start_mark.max(0.0)).max(0.0)
    }

    /// Lowest and highest pitch, or None when empty.
    pub fn pitch_range(&self) -> Option<(u8, u8)> {
        if self.notes.is_empty() {
            return None;
        }
        Some(self.notes.iter().fold((127u8, 0u8), |m, n| (m.0.min(n.pitch), m.1.max(n.pitch))))
    }

    /// Replaces the notes from records of (start tick, length ticks, pitch, velocity 0..1, mute).
    pub fn set_notes(&mut self, data: &[f32]) {
        let old = std::mem::take(&mut self.notes);
        for r in data.chunks_exact(NOTE_FIELDS) {
            let (start, len) = (r[0] as f64, r[1] as f64);
            if !(start.is_finite() && len.is_finite() && start >= 0.0 && len > 0.0 && r[2].is_finite()) {
                continue;
            }
            let vel = if r[3].is_finite() { r[3].clamp(0.0, 1.0) } else { 0.0 };
            self.notes.push(Note { start, len, pitch: r[2].clamp(0.0, 127.0) as u8, vel, mute: r[4] >= 0.5, chance: 1.0, rel: 0.5, id: 0, dev: 0.0 });
        }
        self.keep_ids(old);
    }

    /// Notes equal to an old note (start, length, pitch) take its id, release velocity and deviation; the rest get new ids.
    fn keep_ids(&mut self, old: Vec<Note>) {
        for n in &mut self.notes {
            if let Some(o) = old.iter().find(|o| o.start == n.start && o.len == n.len && o.pitch == n.pitch) {
                n.id = o.id;
                n.rel = o.rel;
                n.dev = o.dev;
            }
        }
        self.sort_notes();
        self.assign_ids();
    }

    /// Replaces the notes from records of (start, length, pitch, velocity, mute, chance).
    pub fn set_notes6(&mut self, data: &[f32]) {
        let old = std::mem::take(&mut self.notes);
        for r in data.chunks_exact(6) {
            let (start, len) = (r[0] as f64, r[1] as f64);
            if !(start.is_finite() && len.is_finite() && start >= 0.0 && len > 0.0 && r[2].is_finite()) {
                continue;
            }
            let vel = if r[3].is_finite() { r[3].clamp(0.0, 1.0) } else { 0.0 };
            let chance = if r[5].is_finite() { r[5].clamp(0.0, 1.0) } else { 1.0 };
            self.notes.push(Note { start, len, pitch: r[2].clamp(0.0, 127.0) as u8, vel, mute: r[4] >= 0.5, chance, rel: 0.5, id: 0, dev: 0.0 });
        }
        self.keep_ids(old);
    }

    /// Replaces the controller points from records of (tick, lane, value).
    pub fn set_ctl(&mut self, data: &[f32]) {
        self.ctl.clear();
        for r in data.chunks_exact(3) {
            if !(r[0].is_finite() && r[0] >= 0.0 && r[2].is_finite()) || self.ctl.len() >= MAX_CTL_POINTS {
                continue;
            }
            let lane = if r[1] >= 0.5 { CTL_MOD } else { CTL_BEND };
            let val = if lane == CTL_MOD { r[2].clamp(0.0, 1.0) } else { r[2].clamp(-1.0, 1.0) };
            self.ctl.push(CtlPoint { tick: r[0] as f64, lane, val });
        }
        self.ctl.sort_by(|a, b| a.tick.total_cmp(&b.tick));
        self.rev = self.rev.wrapping_add(1);
    }

    /// Newest value of each lane among the points in [a, b).
    pub fn ctl_in(&self, a: f64, b: f64) -> [Option<f32>; 2] {
        let mut out = [None; 2];
        let i = self.ctl.partition_point(|p| p.tick < a);
        for p in self.ctl[i..].iter().take_while(|p| p.tick < b) {
            if p.lane < 2 {
                out[p.lane as usize] = Some(p.val);
            }
        }
        out
    }

    /// Value of each lane holding at tick `t`.
    pub fn ctl_at(&self, t: f64) -> [Option<f32>; 2] {
        let mut out = [None; 2];
        for p in self.ctl.iter().take_while(|p| p.tick <= t) {
            if p.lane < 2 {
                out[p.lane as usize] = Some(p.val);
            }
        }
        out
    }

    /// First note index with start >= t.
    #[inline]
    pub fn first_at(&self, t: f64) -> usize {
        self.notes.partition_point(|n| n.start < t)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WarpMode {
    RePitch = 0,
    Beats = 1,
    Tones = 2,
    Texture = 3,
    Complex = 4,
    ComplexPro = 5,
}

impl WarpMode {
    pub fn from_u32(v: u32) -> Self {
        match v {
            0 => Self::RePitch,
            2 => Self::Tones,
            3 => Self::Texture,
            4 => Self::Complex,
            5 => Self::ComplexPro,
            _ => Self::Beats,
        }
    }
}

/// BEATS: what a slice does once its audio has played before the next slice starts.
pub const LOOP_OFF: u8 = 0;
pub const LOOP_FORWARD: u8 = 1;
pub const LOOP_BACK_FORTH: u8 = 2;

/// Running position inside the current BEATS slice, so tempo changes keep the read position continuous.
#[derive(Clone, Copy, Debug)]
pub struct BeatsState {
    k: i32,
    cb: f64,
    p: f64,
}

impl Default for BeatsState {
    fn default() -> Self {
        Self { k: -1, cb: 0.0, p: 0.0 }
    }
}

/// Up to two weighted read positions for one output frame (the second crossfades a loop).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Taps {
    pub x: [f64; 2],
    pub g: [f32; 2],
}

impl Taps {
    #[inline]
    pub fn one(x: f64, g: f32) -> Self {
        Self { x: [x, x], g: [g, 0.0] }
    }

    #[inline]
    pub fn read(&self, s: &Sample) -> (f32, f32) {
        let (mut l, mut r) = s.read2(self.x[0]);
        l *= self.g[0];
        r *= self.g[0];
        if self.g[1] > 0.0 {
            let (l2, r2) = s.read2(self.x[1]);
            l += l2 * self.g[1];
            r += r2 * self.g[1];
        }
        (l, r)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WarpMarker {
    pub sample: f64,
    pub beat: f64,
}

#[derive(Clone, Debug)]
pub struct AudioClip {
    pub sample: i32,
    pub start: f64,
    pub length: f64,
    pub gain: f32,
    pub fade_in: f32,
    pub fade_out: f32,
    pub reverse: bool,
    pub transpose: f32,
    pub detune: f32,
    pub looped: bool,
    pub warp: bool,
    pub mode: WarpMode,
    pub markers: Vec<WarpMarker>,
    pub beat_start: f64,
    pub beat_end: f64,
    pub slice_grid: f64,
    pub transients: Vec<f64>,
    /// BEATS transient loop: `LOOP_OFF`, `LOOP_FORWARD` or `LOOP_BACK_FORTH`.
    pub loop_mode: u8,
    pub slice_fade: f32,
    pub slice_beats: Vec<f64>,
    /// BEATS transient envelope 0..100 (100 = no decay).
    pub t_env: f32,
    /// TONES / TEXTURE grain length in ms.
    pub grain_ms: f32,
    /// TEXTURE grain offset randomness 0..100.
    pub flux: f32,
    /// COMPLEX PRO formant preservation 0..100.
    pub formants: f32,
    /// COMPLEX PRO spectral envelope resolution (cepstral coefficients at 48 kHz).
    pub env_res: f32,
    /// 0 LOW, 1 NORMAL, 2 HIGH.
    pub quality: u8,
    /// Tempo found by analysis (0 when not analysed).
    pub detected_bpm: f64,
    /// Balance -1..1.
    pub pan: f32,
    /// Fade shapes -1..1: 0 linear, above 0 slow start, below 0 fast start.
    pub fade_in_curve: f32,
    pub fade_out_curve: f32,
    /// Fade shapes (`console::FADE_*`; 0 uses the curve above).
    pub fade_in_shape: u8,
    pub fade_out_shape: u8,
    /// Loop brace inside the region, from the region start: source frames, or beats when warped.
    /// A zero length loops the whole region.
    pub loop_start: f64,
    pub loop_len: f64,
    pub mute: bool,
    /// Volume envelope breakpoints (tick from the clip origin, gain), sorted by tick.
    pub env: Vec<(f64, f32)>,
}

impl AudioClip {
    pub fn new(sample: i32) -> Self {
        Self {
            sample,
            start: 0.0,
            length: 0.0,
            gain: 1.0,
            fade_in: 0.0,
            fade_out: 0.0,
            reverse: false,
            transpose: 0.0,
            detune: 0.0,
            looped: false,
            warp: false,
            mode: WarpMode::Beats,
            markers: Vec::with_capacity(4),
            beat_start: 0.0,
            beat_end: 0.0,
            slice_grid: 0.25,
            transients: Vec::new(),
            loop_mode: LOOP_OFF,
            slice_fade: 0.004,
            slice_beats: Vec::new(),
            t_env: 100.0,
            grain_ms: 40.0,
            flux: 0.0,
            formants: 100.0,
            env_res: 128.0,
            quality: 1,
            detected_bpm: 0.0,
            pan: 0.0,
            fade_in_curve: 0.0,
            fade_out_curve: 0.0,
            fade_in_shape: 0,
            fade_out_shape: 0,
            loop_start: 0.0,
            loop_len: 0.0,
            mute: false,
            env: Vec::new(),
        }
    }

    /// Replaces the envelope from (tick, gain) pairs.
    pub fn set_env(&mut self, pairs: &[f32]) {
        self.env.clear();
        for p in pairs.chunks_exact(2).take(MAX_ENV_POINTS) {
            if p[0].is_finite() && p[1].is_finite() {
                self.env.push((p[0].max(0.0) as f64, p[1].clamp(0.0, 4.0)));
            }
        }
        self.env.sort_by(|a, b| a.0.total_cmp(&b.0));
    }

    /// Envelope gain at `tick` from the clip origin: linear between breakpoints, held outside them.
    #[inline]
    pub fn env_gain(&self, tick: f64) -> f32 {
        let e = &self.env;
        if e.is_empty() {
            return 1.0;
        }
        let k = e.partition_point(|p| p.0 <= tick);
        if k == 0 {
            return e[0].1;
        }
        if k >= e.len() {
            return e[e.len() - 1].1;
        }
        let (a, b) = (e[k - 1], e[k]);
        let w = ((tick - a.0) / (b.0 - a.0).max(1e-9)) as f32;
        a.1 + (b.1 - a.1) * w
    }

    /// Fade gain for progress `x` 0..1 with shape `curve`.
    #[inline]
    pub fn fade_shape(x: f32, curve: f32) -> f32 {
        if curve == 0.0 {
            x
        } else {
            x.max(0.0).powf((curve * 2.0).exp2())
        }
    }

    /// Fade gain for progress `x` 0..1 with a shape, or the curve when the shape is 0.
    #[inline]
    pub fn fade_gain(x: f32, curve: f32, shape: u8) -> f32 {
        if shape == 0 {
            Self::fade_shape(x, curve)
        } else {
            super::console::fade_shape_gain(shape, x)
        }
    }

    /// Wraps a position past the loop brace back into it; `span` is the region length.
    #[inline]
    pub fn loop_wrap(&self, rel: f64, span: f64) -> f64 {
        if self.loop_len > 0.0 && self.loop_start + self.loop_len <= span + 1e-6 {
            let end = self.loop_start + self.loop_len;
            if rel >= end {
                self.loop_start + (rel - self.loop_start).rem_euclid(self.loop_len)
            } else {
                rel
            }
        } else {
            rel.rem_euclid(span)
        }
    }

    #[inline]
    pub fn ratio(&self) -> f64 {
        (((self.transpose + self.detune * 0.01) / 12.0) as f64).exp2()
    }

    /// Unwarped region in source frames.
    pub fn region(&self, s: &Sample) -> (f64, f64) {
        let n = s.frames() as f64;
        let lo = self.start.clamp(0.0, n);
        let hi = if self.length > 0.0 { (lo + self.length).min(n) } else { n };
        (lo, hi)
    }

    #[inline]
    pub fn engine_mode(&self) -> WarpMode {
        self.mode
    }

    /// Stretch settings for the granular and spectral modes at pitch ratio `pitch`.
    pub fn stretch_cfg(&self, pitch: f64) -> super::stretch::StretchCfg {
        super::stretch::StretchCfg {
            mode: self.mode,
            pitch,
            quality: self.quality,
            grain_ms: self.grain_ms,
            flux: self.flux,
            formants: self.formants,
            env_res: self.env_res,
        }
    }

    /// Copies every warp setting except the markers, slices and transients.
    pub fn copy_settings(&mut self, o: &AudioClip) {
        self.mode = o.mode;
        self.slice_grid = o.slice_grid;
        self.loop_mode = o.loop_mode;
        self.slice_fade = o.slice_fade;
        self.t_env = o.t_env;
        self.grain_ms = o.grain_ms;
        self.flux = o.flux;
        self.formants = o.formants;
        self.env_res = o.env_res;
        self.quality = o.quality;
    }

    pub fn warp_valid(&self) -> bool {
        self.markers.len() >= 2
    }

    pub fn default_markers(&mut self, s: &Sample, bpm: f64) {
        let (lo, hi) = self.region(s);
        let beats = (hi - lo) / s.rate as f64 * bpm / 60.0;
        self.markers.clear();
        self.slice_beats.clear();
        if !(hi - lo >= 1.0 && beats > 0.0) {
            return;
        }
        self.markers.push(WarpMarker { sample: lo, beat: 0.0 });
        self.markers.push(WarpMarker { sample: hi, beat: beats });
        self.beat_start = 0.0;
        self.beat_end = beats;
        self.rebuild_slices();
    }

    /// Sets markers from (sample, beat) pairs; both must rise strictly. Returns the count kept.
    pub fn set_markers(&mut self, pairs: &[f32]) -> usize {
        let mut m: Vec<WarpMarker> = pairs
            .chunks_exact(2)
            .filter(|p| p[0].is_finite() && p[1].is_finite())
            .map(|p| WarpMarker { sample: p[0] as f64, beat: p[1] as f64 })
            .collect();
        m.sort_by(|a, b| a.beat.total_cmp(&b.beat));
        let mut out: Vec<WarpMarker> = Vec::with_capacity(m.len().min(MAX_WARP_MARKERS));
        for w in m {
            if out.len() >= MAX_WARP_MARKERS {
                break;
            }
            if let Some(l) = out.last() {
                if w.beat <= l.beat + 1e-9 || w.sample <= l.sample {
                    continue;
                }
            }
            out.push(w);
        }
        if out.len() < 2 {
            return 0;
        }
        self.beat_start = out[0].beat;
        self.beat_end = out[out.len() - 1].beat;
        self.markers = out;
        self.rebuild_slices();
        self.markers.len()
    }

    /// Moves marker `i` or appends one at `i == len`; false (no change) unless both axes still rise strictly.
    pub fn set_marker(&mut self, i: usize, sample: f64, beat: f64) -> bool {
        if !(sample.is_finite() && beat.is_finite()) || i > self.markers.len() || i >= MAX_WARP_MARKERS {
            return false;
        }
        let mut m = self.markers.clone();
        let w = WarpMarker { sample, beat };
        if i == m.len() {
            m.push(w);
        } else {
            m[i] = w;
        }
        if m.windows(2).any(|p| !(p[1].beat > p[0].beat + 1e-9 && p[1].sample > p[0].sample)) {
            return false;
        }
        if m.len() >= 2 {
            let (first, last) = (m[0].beat, m[m.len() - 1].beat);
            if i == 0 || self.markers.len() < 2 {
                self.beat_start = first;
            }
            if i + 1 >= m.len() || self.markers.len() < 2 {
                self.beat_end = last;
            }
        }
        self.markers = m;
        self.rebuild_slices();
        true
    }

    pub fn remove_marker(&mut self, i: usize) -> bool {
        if self.markers.len() <= 2 || i >= self.markers.len() {
            return false;
        }
        self.markers.remove(i);
        self.rebuild_slices();
        true
    }

    pub fn original_bpm(&self, s: &Sample) -> f64 {
        if !self.warp_valid() {
            return 0.0;
        }
        let (a, b) = (self.markers[0], self.markers[self.markers.len() - 1]);
        (b.beat - a.beat) * 60.0 / ((b.sample - a.sample) / s.rate as f64)
    }

    /// Scales beat positions about the first marker: 2.0 doubles the derived tempo, 0.5 halves it.
    pub fn scale_tempo(&mut self, k: f64) {
        if !self.warp_valid() || !(k > 0.0) {
            return;
        }
        let b0 = self.markers[0].beat;
        for m in &mut self.markers {
            m.beat = b0 + (m.beat - b0) * k;
        }
        self.beat_start = b0 + (self.beat_start - b0) * k;
        self.beat_end = b0 + (self.beat_end - b0) * k;
        self.rebuild_slices();
    }

    #[inline]
    fn segment(&self, b: f64) -> usize {
        let k = self.markers.partition_point(|m| m.beat <= b);
        k.clamp(1, self.markers.len() - 1) - 1
    }

    #[inline]
    pub fn beat_to_src(&self, b: f64) -> f64 {
        let i = self.segment(b);
        let (a, c) = (self.markers[i], self.markers[i + 1]);
        a.sample + (b - a.beat) * (c.sample - a.sample) / (c.beat - a.beat)
    }

    pub fn src_to_beat(&self, x: f64) -> f64 {
        let k = self.markers.partition_point(|m| m.sample <= x);
        let i = k.clamp(1, self.markers.len() - 1) - 1;
        let (a, c) = (self.markers[i], self.markers[i + 1]);
        a.beat + (x - a.sample) * (c.beat - a.beat) / (c.sample - a.sample)
    }

    pub fn rebuild_slices(&mut self) {
        self.slice_beats.clear();
        if !self.warp_valid() || !(self.beat_end > self.beat_start) {
            return;
        }
        self.slice_beats.push(self.beat_start);
        if self.slice_grid > 0.0 {
            let g = self.slice_grid.max(1.0 / 64.0);
            let mut k = (self.beat_start / g).floor() + 1.0;
            while k * g < self.beat_end - 1e-9 && self.slice_beats.len() < MAX_SLICES {
                self.slice_beats.push(k * g);
                k += 1.0;
            }
        } else {
            let mut beats: Vec<f64> = self.transients.iter().map(|&t| self.src_to_beat(t)).collect();
            beats.sort_by(f64::total_cmp);
            for b in beats {
                if b > self.slice_beats[self.slice_beats.len() - 1] + 1e-6 && b < self.beat_end - 1e-6 && self.slice_beats.len() < MAX_SLICES {
                    self.slice_beats.push(b);
                }
            }
        }
    }

    /// Onsets from a rise in short-term energy over the recent average, at least 50 ms apart.
    pub fn detect_transients(&mut self, s: &Sample) {
        const HOP: usize = 256;
        let n = s.frames();
        let min_gap = (0.05 * s.rate) as usize;
        self.transients.clear();
        let mut slow = 0.0_f64;
        let mut prev = 0.0_f64;
        let mut last: Option<usize> = None;
        let mut i = 0;
        while i + HOP <= n {
            let mut e = 0.0_f64;
            for j in i..i + HOP {
                let (l, r) = s.read2(j as f64);
                e += (l as f64 * l as f64 + r as f64 * r as f64) * 0.5;
            }
            e /= HOP as f64;
            let rising = e > prev * 2.0 && e > slow * 3.0 && e > 1e-6;
            if rising && last.map_or(true, |l| i - l >= min_gap) && self.transients.len() < MAX_SLICES {
                self.transients.push(i as f64);
                last = Some(i);
            }
            slow = slow * 0.8 + e * 0.2;
            prev = e;
            i += HOP;
        }
        self.rebuild_slices();
    }

    /// Source taps for warped playback at clip beat `cb` (REPITCH reads the map directly, every other
    /// mode reads BEATS slices here), or None for silence.
    #[inline]
    pub fn warped_pos(&self, s: &Sample, cb: f64, bpm: f64) -> Option<Taps> {
        if self.mode == WarpMode::RePitch || self.slice_beats.is_empty() {
            return Some(Taps::one(self.beat_to_src(cb), 1.0));
        }
        self.beats_taps(s.rate as f64, cb, bpm, self.ratio())
    }

    /// `warped_pos` with a running BEATS slice position.
    #[inline]
    pub fn warped_pos_st(&self, st: &mut BeatsState, s: &Sample, cb: f64, bpm: f64) -> Option<Taps> {
        if self.mode == WarpMode::RePitch || self.slice_beats.is_empty() {
            return Some(Taps::one(self.beat_to_src(cb), 1.0));
        }
        self.beats_taps_st(Some(st), s.rate as f64, cb, bpm, self.ratio())
    }

    /// BEATS: each slice starts on its beat and plays at `ratio` of its own speed; after its audio
    /// it is silent or loops its second half (forward or back and forth) until the next slice.
    pub fn beats_taps(&self, rate: f64, cb: f64, bpm: f64, ratio: f64) -> Option<Taps> {
        self.beats_taps_st(None, rate, cb, bpm, ratio)
    }

    /// `beats_taps` with a running slice position: `st` advances with the beat position at the current tempo.
    pub fn beats_taps_st(&self, st: Option<&mut BeatsState>, rate: f64, cb: f64, bpm: f64, ratio: f64) -> Option<Taps> {
        if self.markers.len() < 2 {
            return None;
        }
        if self.slice_beats.is_empty() {
            return Some(Taps::one(self.beat_to_src(cb), 1.0));
        }
        let k = self.slice_beats.partition_point(|&b| b <= cb).max(1) - 1;
        let sb = self.slice_beats[k];
        let next = if k + 1 < self.slice_beats.len() { self.slice_beats[k + 1] } else { self.beat_end };
        let src0 = self.beat_to_src(sb);
        let slen = self.beat_to_src(next) - src0;
        if !(slen > 0.0) {
            return None;
        }
        let spb = 60.0 / bpm.max(1.0);
        let speed = rate * ratio.max(1e-3);
        let fade = (self.slice_fade as f64).max(1e-4);
        let p_free = (cb - sb).max(0.0) * spb * speed;
        let p = match st {
            Some(st) => {
                let d = cb - st.cb;
                if st.k == k as i32 && d >= 0.0 && d < 0.01 {
                    st.p += d * spb * speed;
                } else {
                    st.p = p_free;
                }
                st.k = k as i32;
                st.cb = cb;
                st.p
            }
            None => p_free,
        };
        let t = p / speed;
        let pre = (fade * speed).min(slen * 0.25).min(src0.max(0.0));
        let fade_in = if pre >= 1.0 { (p / pre).min(1.0) } else { 1.0 };
        let mut g = fade_in * ((next - cb) * spb / fade).clamp(0.0, 1.0);
        let e = (self.t_env as f64 * 0.01).clamp(0.0, 1.0);
        if e < 1.0 {
            let dur = ((next - sb) * spb).max(1e-3);
            g *= (-t / (0.002 + 2.0 * dur * e * e)).exp();
        }
        let mid = slen * 0.5;
        // Slices read from just before their start so the fade-in does not soften the attack.
        let base = src0 - pre;
        let taps = match self.loop_mode {
            LOOP_FORWARD if p >= mid && slen >= 8.0 => {
                let l = slen - mid;
                let xf = (l * 0.25).min(0.01 * rate).max(1.0);
                let q = (p - mid).rem_euclid(l);
                if q > l - xf {
                    let w = ((q - (l - xf)) / xf) as f32;
                    Taps { x: [base + mid + q, base + mid + q - l], g: [g as f32 * (1.0 - w), g as f32 * w] }
                } else {
                    Taps::one(base + mid + q, g as f32)
                }
            }
            LOOP_BACK_FORTH if p >= mid && slen >= 8.0 => {
                let l = slen - mid;
                let q = (p - mid).rem_euclid(2.0 * l);
                Taps::one(base + mid + if q < l { q } else { 2.0 * l - q }, g as f32)
            }
            _ => {
                if p >= slen {
                    return None;
                }
                g *= ((slen - p) / speed / fade).min(1.0);
                Taps::one(base + p, g as f32)
            }
        };
        Some(taps)
    }
}
