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
}

#[derive(Clone, Debug, Default)]
pub struct MidiClip {
    pub notes: Vec<Note>,
    pub length: f64,
    pub looped: bool,
}

impl MidiClip {
    /// Replaces the notes from records of (start tick, length ticks, pitch, velocity 0..1, mute).
    pub fn set_notes(&mut self, data: &[f32]) {
        self.notes.clear();
        for r in data.chunks_exact(NOTE_FIELDS) {
            let (start, len) = (r[0] as f64, r[1] as f64);
            if !(start.is_finite() && len.is_finite() && start >= 0.0 && len > 0.0 && r[2].is_finite()) {
                continue;
            }
            let vel = if r[3].is_finite() { r[3].clamp(0.0, 1.0) } else { 0.0 };
            self.notes.push(Note { start, len, pitch: r[2].clamp(0.0, 127.0) as u8, vel, mute: r[4] >= 0.5 });
        }
        self.notes.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.pitch.cmp(&b.pitch)));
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

    /// BEATS: each slice starts on its beat and plays at `ratio` of its own speed; after its audio
    /// it is silent or loops its second half (forward or back and forth) until the next slice.
    pub fn beats_taps(&self, rate: f64, cb: f64, bpm: f64, ratio: f64) -> Option<Taps> {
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
        let t = (cb - sb).max(0.0) * spb;
        let p = t * speed;
        let mut g = (p / speed / fade).min(1.0) * ((next - cb) * spb / fade).clamp(0.0, 1.0);
        let e = (self.t_env as f64 * 0.01).clamp(0.0, 1.0);
        if e < 1.0 {
            let dur = ((next - sb) * spb).max(1e-3);
            g *= (-t / (0.002 + 2.0 * dur * e * e)).exp();
        }
        let mid = slen * 0.5;
        let taps = match self.loop_mode {
            LOOP_FORWARD if p >= mid && slen >= 8.0 => {
                let l = slen - mid;
                let xf = (l * 0.25).min(0.01 * rate).max(1.0);
                let q = (p - mid).rem_euclid(l);
                if q > l - xf {
                    let w = ((q - (l - xf)) / xf) as f32;
                    Taps { x: [src0 + mid + q, src0 + mid + q - l], g: [g as f32 * (1.0 - w), g as f32 * w] }
                } else {
                    Taps::one(src0 + mid + q, g as f32)
                }
            }
            LOOP_BACK_FORTH if p >= mid && slen >= 8.0 => {
                let l = slen - mid;
                let q = (p - mid).rem_euclid(2.0 * l);
                Taps::one(src0 + mid + if q < l { q } else { 2.0 * l - q }, g as f32)
            }
            _ => {
                if p >= slen {
                    return None;
                }
                g *= ((slen - p) / speed / fade).min(1.0);
                Taps::one(src0 + p, g as f32)
            }
        };
        Some(taps)
    }
}
