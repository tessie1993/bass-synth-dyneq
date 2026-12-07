//! Warp to tempo for audio clips, the SAMPLER, DRUM KIT pad layers and the library preview:
//! one set of settings and commands per target, tempo analysis in chunks, and the stretch sources.

use super::clips::{AudioClip, WarpMarker, WarpMode, MAX_WARP_MARKERS};
use super::pool::Sample;
use super::stretch::{self, Stretcher, WarpSource};
use super::warp_analysis::{Analysis, Analyzer};
use super::{Session, PPQN};

/// What a warp call addresses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Clip(usize),
    Sampler(usize),
    Pad(usize, usize, usize),
    Preview,
    Sample(i32),
}

impl Target {
    pub fn from_args(kind: u32, a: u32, b: u32, c: u32) -> Option<Self> {
        Some(match kind {
            0 => Self::Clip(a as usize),
            1 => Self::Sampler(a as usize),
            2 => Self::Pad(a as usize, b as usize, c as usize),
            3 => Self::Preview,
            4 => Self::Sample(a as i32),
            _ => return None,
        })
    }
}

pub mod field {
    pub const ON: u32 = 0;
    pub const MODE: u32 = 1;
    pub const TRANSPOSE: u32 = 2;
    pub const DETUNE: u32 = 3;
    pub const PRESERVE: u32 = 4;
    pub const LOOP_MODE: u32 = 5;
    pub const ENVELOPE: u32 = 6;
    pub const GRAIN: u32 = 7;
    pub const FLUX: u32 = 8;
    pub const FORMANTS: u32 = 9;
    pub const ENV_RES: u32 = 10;
    pub const QUALITY: u32 = 11;
    pub const ORIGINAL_BPM: u32 = 12;
    pub const MARKERS: u32 = 13;
    pub const TRANSIENTS: u32 = 14;
    pub const BEATS: u32 = 15;
    pub const PROGRESS: u32 = 16;
    pub const LATENCY: u32 = 17;
    pub const DOWNBEAT: u32 = 18;
}

pub mod cmd {
    pub const AUTO: u32 = 0;
    pub const DOUBLE: u32 = 1;
    pub const HALVE: u32 = 2;
    pub const AS_BEATS: u32 = 3;
    pub const AS_BARS: u32 = 4;
    pub const FROM_HERE: u32 = 5;
    pub const FROM_HERE_STRAIGHT: u32 = 6;
    pub const FROM_HERE_TEMPO: u32 = 7;
    pub const QUANTISE: u32 = 8;
    pub const RESET: u32 = 9;
    pub const TRANSIENTS: u32 = 10;
}

/// Warp map of a placed audio clip, read ahead from the current transport tick.
pub struct ClipSource<'a> {
    pub c: &'a AudioClip,
    pub s: &'a Sample,
    /// Tick of the clip's first beat (placement start minus offset).
    pub base: f64,
    pub a: f64,
    /// Ticks per output frame.
    pub tps: f64,
    pub looped: bool,
    pub lo: f64,
    pub hi: f64,
    pub rev: bool,
    /// Transport loop: ticks past its end continue from its start.
    pub tloop: Option<(f64, f64)>,
}

impl WarpSource for ClipSource<'_> {
    #[inline]
    fn at(&self, d: f64) -> f64 {
        let mut tick = self.a + d * self.tps;
        if let Some((ls, le)) = self.tloop {
            if le > ls && self.a < le && tick >= le {
                tick = ls + (tick - le).rem_euclid(le - ls);
            }
        }
        let c = self.c;
        let blen = c.beat_end - c.beat_start;
        let mut b = (tick - self.base) / PPQN;
        if self.looped && blen > 0.0 && b >= 0.0 {
            b = c.loop_wrap(b, blen);
        }
        let x = c.beat_to_src(c.beat_start + b);
        if self.rev {
            self.lo + self.hi - 1.0 - x
        } else {
            x
        }
    }

    #[inline]
    fn read(&self, ch: usize, x: f64) -> f32 {
        let span = self.hi - self.lo;
        if self.looped && span > 1.0 {
            let x = self.lo + (x - self.lo).rem_euclid(span);
            // Short fades on both sides of the loop seam.
            let xf = (0.001 * self.s.rate as f64).min(span * 0.125).max(1.0);
            let g = ((x - self.lo) / xf).min((self.hi - x) / xf).clamp(0.0, 1.0);
            return self.s.read(ch, x) * g as f32;
        }
        if x < self.lo - 1.0 || x >= self.hi + 1.0 {
            return 0.0;
        }
        self.s.read(ch, x)
    }

    fn stereo(&self) -> bool {
        self.s.stereo
    }

    fn transients(&self) -> &[f64] {
        if self.rev {
            &[]
        } else {
            &self.c.transients
        }
    }
}

/// Warp map of an instrument voice: clip beat `cb` now, advancing `bps` beats per output frame.
pub struct BeatSource<'a> {
    pub c: &'a AudioClip,
    pub s: &'a Sample,
    pub cb: f64,
    pub bps: f64,
    /// Loop of the voice in clip beats (start, end).
    pub lp: Option<(f64, f64)>,
    pub rev: bool,
}

impl WarpSource for BeatSource<'_> {
    #[inline]
    fn at(&self, d: f64) -> f64 {
        let mut b = self.cb + d * self.bps;
        if let Some((a, e)) = self.lp {
            if e > a && b >= e {
                b = a + (b - a).rem_euclid(e - a);
            }
        }
        let x = self.c.beat_to_src(b);
        if self.rev {
            self.s.frames() as f64 - 1.0 - x
        } else {
            x
        }
    }

    #[inline]
    fn read(&self, ch: usize, x: f64) -> f32 {
        self.s.read(ch, x)
    }

    fn stereo(&self) -> bool {
        self.s.stereo
    }

    fn transients(&self) -> &[f64] {
        if self.rev {
            &[]
        } else {
            &self.c.transients
        }
    }
}

/// A few stretchers shared by an instrument's voices; voices beyond them play as BEATS.
#[derive(Default)]
pub struct WarpPool {
    st: Vec<Box<Stretcher>>,
    owner: Vec<u64>,
}

pub const NO_SLOT: u8 = u8::MAX;

impl WarpPool {
    /// Allocates `n` stretchers (control path).
    pub fn ensure(&mut self, n: usize, sr: f32) {
        while self.st.len() < n {
            self.st.push(Box::new(Stretcher::new(sr)));
            self.owner.push(0);
        }
    }

    pub fn ready(&self) -> bool {
        !self.st.is_empty()
    }

    /// A free stretcher for voice `id` (nonzero), or the one held longest.
    pub fn claim(&mut self, id: u64) -> u8 {
        if self.st.is_empty() {
            return NO_SLOT;
        }
        let i = match self.owner.iter().position(|&o| o == 0) {
            Some(i) => i,
            None => (0..self.owner.len()).min_by_key(|&i| self.owner[i]).unwrap_or(0),
        };
        self.owner[i] = id;
        self.st[i].idle();
        i as u8
    }

    pub fn release(&mut self, slot: u8, id: u64) {
        if let Some(o) = self.owner.get_mut(slot as usize) {
            if *o == id {
                *o = 0;
            }
        }
    }

    #[inline]
    pub fn get(&mut self, slot: u8, id: u64) -> Option<&mut Stretcher> {
        let i = slot as usize;
        if self.owner.get(i).copied() == Some(id) {
            self.st.get_mut(i).map(|b| &mut **b)
        } else {
            None
        }
    }
}

/// One output frame of an instrument voice playing clip `c` at clip beat `cb`, with pitch ratio
/// `ratio` (tempo-independent in every mode except REPITCH). None once the warped span has ended.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn voice_read(
    c: &AudioClip,
    s: &Sample,
    st: Option<&mut Stretcher>,
    key: u64,
    cb: f64,
    bps: f64,
    bpm: f64,
    ratio: f64,
    lp: Option<(f64, f64)>,
    rev: bool,
) -> Option<(f32, f32)> {
    if c.markers.len() < 2 {
        return None;
    }
    let frames = s.frames() as f64;
    let flip = |x: f64| if rev { frames - 1.0 - x } else { x };
    match c.mode {
        WarpMode::RePitch => Some(s.read2(flip(c.beat_to_src(cb)))),
        m if stretch::is_stretch_mode(m) && st.is_some() => {
            let st = st?;
            let src = BeatSource { c, s, cb, bps, lp, rev };
            Some(st.tick(key, &c.stretch_cfg(ratio), &src))
        }
        _ => {
            let mut t = c.beats_taps(s.rate as f64, cb, bpm, ratio)?;
            for x in &mut t.x {
                *x = flip(*x);
            }
            Some(t.read(s))
        }
    }
}

/// Markers from an analysis over source region [lo, hi): bar starts at whole beats, every beat when
/// they fit (otherwise every bar or every few bars), with the region ends extrapolated.
/// `from` keeps the markers up to that index and continues counting from it.
pub fn auto_markers(c: &mut AudioClip, an: &Analysis, lo: f64, hi: f64, bpb: u32, from: Option<usize>) -> bool {
    let rate = an.rate as f64;
    if !(an.bpm > 0.0) || an.beats.len() < 2 || !(hi > lo) || rate <= 0.0 {
        return false;
    }
    let spb = 60.0 * rate / an.bpm;
    let bpb = bpb.max(1) as i64;
    let mut out: Vec<WarpMarker> = Vec::with_capacity(MAX_WARP_MARKERS);
    let (first_ix, first_beat, keep_from) = match from {
        Some(i) if i < c.markers.len() && c.markers.len() >= 2 => {
            let m = c.markers[i];
            out.extend_from_slice(&c.markers[..=i]);
            let k = an.beats.partition_point(|&x| x <= m.sample + spb * 0.25);
            (
                k,
                m.beat
                    + ((an.beats.get(k).copied().unwrap_or(m.sample) - m.sample) / spb)
                        .round()
                        .max(1.0),
                true,
            )
        }
        _ => {
            let k = an.beats.partition_point(|&x| x < lo);
            // The first bar start at or after the region start counts as beat 0.
            let mut d = an.downbeat as i64;
            while d < k as i64 {
                d += bpb;
            }
            while d - bpb >= k as i64 {
                d -= bpb;
            }
            (k, (k as i64 - d) as f64, false)
        }
    };
    let n_in = an.beats[first_ix..].iter().take_while(|&&x| x < hi).count();
    if n_in == 0 && !keep_from {
        return false;
    }
    let room = MAX_WARP_MARKERS.saturating_sub(out.len() + 2).max(1);
    let mut step = 1i64;
    if n_in > room {
        step = bpb;
        while (n_in as i64 / step) as usize > room {
            step *= 2;
        }
    }
    for (j, &x) in an.beats[first_ix..first_ix + n_in].iter().enumerate() {
        let beat = first_beat + j as f64;
        if (beat.round() as i64).rem_euclid(step) != 0 {
            continue;
        }
        if out.last().map_or(true, |l| x > l.sample + 1.0 && beat > l.beat + 1e-9) {
            out.push(WarpMarker { sample: x, beat });
        }
    }
    if !keep_from {
        if let Some(f) = out.first().copied() {
            if f.sample > lo + 1.0 {
                out.insert(
                    0,
                    WarpMarker {
                        sample: lo,
                        beat: f.beat - (f.sample - lo) / spb,
                    },
                );
            }
        }
    }
    if let Some(l) = out.last().copied() {
        if l.sample < hi - 1.0 {
            out.push(WarpMarker {
                sample: hi,
                beat: l.beat + (hi - l.sample) / spb,
            });
        }
    }
    if out.len() < 2 {
        return false;
    }
    let keep_start = c.beat_start;
    let pairs: Vec<f32> = out.iter().flat_map(|m| [m.sample as f32, m.beat as f32]).collect();
    // Full precision: set directly once the order is checked.
    if out
        .windows(2)
        .any(|w| !(w[1].beat > w[0].beat + 1e-9 && w[1].sample > w[0].sample))
    {
        if c.set_markers(&pairs) < 2 {
            return false;
        }
    } else {
        c.beat_start = out[0].beat;
        c.beat_end = out[out.len() - 1].beat;
        c.markers = out;
    }
    if keep_from {
        c.beat_start = keep_start.max(c.markers[0].beat);
    } else if c.markers[0].beat < 0.0 && c.beat_end > 0.0 {
        c.beat_start = 0.0;
    }
    c.detected_bpm = an.bpm;
    c.transients = an.transients.iter().copied().filter(|&t| t >= lo && t < hi).collect();
    c.rebuild_slices();
    true
}

/// Markers spanning [lo, hi) as `beats` beats.
pub fn straight_markers(c: &mut AudioClip, lo: f64, hi: f64, beats: f64) -> bool {
    if !(hi > lo + 1.0 && beats > 0.0 && beats.is_finite()) {
        return false;
    }
    c.markers.clear();
    c.markers.push(WarpMarker { sample: lo, beat: 0.0 });
    c.markers.push(WarpMarker {
        sample: hi,
        beat: beats,
    });
    c.beat_start = 0.0;
    c.beat_end = beats;
    c.rebuild_slices();
    true
}

/// Snaps marker beats to multiples of `grid`, leaving a marker where snapping would break the order.
pub fn quantise_markers(c: &mut AudioClip, grid: f64) {
    if !(grid > 0.0) || c.markers.len() < 2 {
        return;
    }
    let n = c.markers.len();
    for i in 0..n {
        let q = (c.markers[i].beat / grid).round() * grid;
        let ok_lo = i == 0 || q > c.markers[i - 1].beat + 1e-9;
        let ok_hi = i + 1 == n || q < c.markers[i + 1].beat - 1e-9;
        if ok_lo && ok_hi {
            c.markers[i].beat = q;
        }
    }
    c.beat_start = c.beat_start.max(c.markers[0].beat).min(c.markers[n - 1].beat);
    c.beat_end = c.markers[n - 1].beat;
    c.rebuild_slices();
}

/// Applies a stretch-mode setting to the target's voices' pools.
fn wants_pool(m: WarpMode) -> bool {
    stretch::is_stretch_mode(m)
}

impl Session {
    /// The target's warp settings and the pool.
    fn warp_parts(&mut self, t: Target) -> Option<(&mut AudioClip, &super::pool::SamplePool)> {
        let Self {
            audio_clips,
            pool,
            tracks,
            preview,
            ..
        } = self;
        let c: &mut AudioClip = match t {
            Target::Clip(i) => audio_clips.get_mut(i)?.as_mut()?,
            Target::Sampler(tr) => tracks.get_mut(tr)?.smp_mut()?.warp_clip_mut(),
            Target::Pad(tr, n, l) => tracks.get_mut(tr)?.kit_mut()?.warp_mut(n, l)?,
            Target::Preview => &mut preview.warp,
            Target::Sample(_) => return None,
        };
        Some((c, &*pool))
    }

    fn warp_ref(&self, t: Target) -> Option<&AudioClip> {
        match t {
            Target::Clip(i) => self.audio_clips.get(i)?.as_ref(),
            Target::Sampler(tr) => Some(self.tracks.get(tr)?.smp()?.warp_clip()),
            Target::Pad(tr, n, l) => self.tracks.get(tr)?.kit()?.warp_ref(n, l),
            Target::Preview => Some(&self.preview.warp),
            Target::Sample(_) => None,
        }
    }

    /// Source sample and the warped region [lo, hi) of a target.
    fn warp_region(&self, t: Target) -> Option<(i32, f64, f64)> {
        match t {
            Target::Sample(id) => Some((id, 0.0, self.pool.get(id)?.frames() as f64)),
            Target::Clip(i) => {
                let c = self.audio_clips.get(i)?.as_ref()?;
                let (lo, hi) = c.region(self.pool.get(c.sample)?);
                Some((c.sample, lo, hi))
            }
            Target::Preview => Some((
                self.preview.sample,
                0.0,
                self.pool.get(self.preview.sample)?.frames() as f64,
            )),
            _ => {
                let c = self.warp_ref(t)?;
                let s = self.pool.get(c.sample)?;
                Some((c.sample, 0.0, s.frames() as f64))
            }
        }
    }

    /// Pool sample a target reads.
    pub fn warp_region_sample(&self, t: Target) -> Option<i32> {
        self.warp_region(t).map(|r| r.0)
    }

    fn beats_per_bar(&self) -> u32 {
        self.metronome.beats_per_bar.max(1)
    }

    fn project_bpm(&self, bpm: f64) -> f64 {
        if bpm > 0.0 && bpm.is_finite() {
            bpm
        } else if self.bpm > 0.0 {
            self.bpm
        } else {
            120.0
        }
    }

    /// Cached analysis of pool sample `id`.
    pub fn analysis(&self, id: i32) -> Option<&Analysis> {
        let s = self.pool.get(id)?;
        self.analyses
            .iter()
            .find(|(i, a)| *i == id && a.frames == s.frames() && a.rate == s.rate)
            .map(|(_, a)| a)
    }

    /// Runs one chunk of the analysis of sample `id`; returns progress (1 when cached).
    pub fn analyse_step(&mut self, id: i32) -> f64 {
        if self.analysis(id).is_some() {
            return 1.0;
        }
        let Some(s) = self.pool.get(id) else { return 1.0 };
        let bpb = self.metronome.beats_per_bar.max(1);
        if self.analyzer.as_ref().map_or(true, |a| a.sample != id) {
            self.analyzer = Some(Box::new(Analyzer::new(id, s, bpb)));
        }
        let Some(a) = self.analyzer.as_mut() else { return 1.0 };
        let p = a.step(s);
        if let Some(r) = a.result.take() {
            self.analyzer = None;
            self.analyses.retain(|(i, _)| *i != id);
            if self.analyses.len() >= 64 {
                self.analyses.remove(0);
            }
            self.analyses.push((id, r));
            return 1.0;
        }
        p.min(0.99)
    }

    /// Drops analyses of samples no longer in the pool under the same id.
    pub fn forget_analysis(&mut self, id: i32) {
        self.analyses.retain(|(i, _)| *i != id);
        if self.analyzer.as_ref().is_some_and(|a| a.sample == id) {
            self.analyzer = None;
        }
    }

    fn after_warp_edit(&mut self, t: Target, bpm: f64) {
        let sr = self.sample_rate();
        match t {
            Target::Sampler(tr) => {
                if let Some(s) = self.tracks.get_mut(tr).and_then(|t| t.smp_mut()) {
                    s.warp_changed(bpm as f32, sr);
                }
            }
            Target::Pad(tr, ..) => {
                if let Some(k) = self.tracks.get_mut(tr).and_then(|t| t.kit_mut()) {
                    k.warp_changed(sr);
                }
            }
            Target::Preview => {
                if wants_pool(self.preview.warp.mode) && self.preview.stretch.is_none() {
                    self.preview.stretch = Some(Box::new(Stretcher::new(sr)));
                }
            }
            _ => {}
        }
        self.touch();
    }

    /// Sets warp `field` of a target (see `field`); false when refused.
    pub fn warp_set(&mut self, t: Target, f: u32, v: f64, bpm: f64) -> bool {
        if !v.is_finite() {
            return false;
        }
        let bpm = self.project_bpm(bpm);
        if f == field::ON {
            let on = v >= 0.5;
            match t {
                Target::Clip(i) => {
                    if on {
                        self.warp_on_from_analysis(t);
                    }
                    self.set_warp(i, on, bpm);
                }
                Target::Sampler(tr) => {
                    let Some(s) = self.tracks.get_mut(tr).and_then(|t| t.smp_mut()) else {
                        return false;
                    };
                    s.set(super::inst_sampler::field::WARP, on as u8 as f32);
                }
                _ => {
                    if on {
                        self.warp_on_from_analysis(t);
                    }
                    let Some((c, pool)) = self.warp_parts(t) else {
                        return false;
                    };
                    c.warp = on;
                    if on && !c.warp_valid() {
                        if let Some(s) = pool.get(c.sample) {
                            c.default_markers(s, bpm);
                        }
                    }
                }
            }
            self.after_warp_edit(t, bpm);
            return true;
        }
        if let Target::Sampler(tr) = t {
            use super::inst_sampler::field as sf;
            let alias = match f {
                field::MODE => Some(sf::WARP_MODE),
                field::TRANSPOSE => Some(sf::TRANSPOSE),
                field::DETUNE => Some(sf::DETUNE),
                _ => None,
            };
            if let Some(a) = alias {
                let Some(s) = self.tracks.get_mut(tr).and_then(|t| t.smp_mut()) else {
                    return false;
                };
                s.set(a, v as f32);
                self.after_warp_edit(t, bpm);
                return true;
            }
        }
        let fill_tr = f == field::PRESERVE && v == 0.0;
        if fill_tr {
            self.fill_transients(t);
        }
        let Some((c, _)) = self.warp_parts(t) else { return false };
        let x = v as f32;
        match f {
            field::MODE => c.mode = WarpMode::from_u32(v.clamp(0.0, 5.0) as u32),
            field::TRANSPOSE => c.transpose = x.clamp(-48.0, 48.0).round(),
            field::DETUNE => c.detune = x.clamp(-100.0, 100.0),
            field::PRESERVE => {
                c.slice_grid = v.clamp(0.0, 16.0);
                c.rebuild_slices();
            }
            field::LOOP_MODE => c.loop_mode = (v.round() as i64).clamp(0, 2) as u8,
            field::ENVELOPE => c.t_env = x.clamp(0.0, 100.0),
            field::GRAIN => c.grain_ms = x.clamp(10.0, 200.0),
            field::FLUX => c.flux = x.clamp(0.0, 100.0),
            field::FORMANTS => c.formants = x.clamp(0.0, 100.0),
            field::ENV_RES => c.env_res = x.clamp(8.0, 256.0),
            field::QUALITY => c.quality = (v.round() as i64).clamp(0, 2) as u8,
            _ => return false,
        }
        self.after_warp_edit(t, bpm);
        true
    }

    /// Reads warp `field` of a target; NaN when the target does not exist.
    pub fn warp_get(&self, t: Target, f: u32) -> f64 {
        if let Target::Sample(id) = t {
            let Some(s) = self.pool.get(id) else { return f64::NAN };
            let an = self.analysis(id);
            return match f {
                field::ORIGINAL_BPM => an.map_or(0.0, |a| a.bpm),
                field::BEATS => an.map_or(0.0, |a| s.frames() as f64 / s.rate as f64 * a.bpm / 60.0),
                field::PROGRESS => match (an, &self.analyzer) {
                    (Some(_), _) => 1.0,
                    (None, Some(a)) if a.sample == id => a.progress(),
                    _ => 0.0,
                },
                field::DOWNBEAT => an.and_then(|a| a.beats.get(a.downbeat).copied()).unwrap_or(0.0),
                field::TRANSIENTS => an.map_or(0.0, |a| a.transients.len() as f64),
                _ => f64::NAN,
            };
        }
        let def;
        let c = match self.warp_ref(t) {
            Some(c) => c,
            None if matches!(t, Target::Pad(tr, ..) if self.tracks.get(tr).and_then(|t| t.kit()).is_some()) => {
                def = AudioClip::new(-1);
                &def
            }
            None => return f64::NAN,
        };
        let s = self.pool.get(c.sample);
        match f {
            field::ON => match t {
                Target::Sampler(tr) => self.tracks[tr]
                    .smp()
                    .map_or(0.0, |s| s.pf(super::inst_sampler::field::WARP) as f64),
                _ => c.warp as u8 as f64,
            },
            field::MODE => c.mode as u32 as f64,
            field::TRANSPOSE => match t {
                Target::Sampler(tr) => self.tracks[tr]
                    .smp()
                    .map_or(0.0, |s| s.pf(super::inst_sampler::field::TRANSPOSE) as f64),
                _ => c.transpose as f64,
            },
            field::DETUNE => match t {
                Target::Sampler(tr) => self.tracks[tr]
                    .smp()
                    .map_or(0.0, |s| s.pf(super::inst_sampler::field::DETUNE) as f64),
                _ => c.detune as f64,
            },
            field::PRESERVE => c.slice_grid,
            field::LOOP_MODE => c.loop_mode as f64,
            field::ENVELOPE => c.t_env as f64,
            field::GRAIN => c.grain_ms as f64,
            field::FLUX => c.flux as f64,
            field::FORMANTS => c.formants as f64,
            field::ENV_RES => c.env_res as f64,
            field::QUALITY => c.quality as f64,
            field::ORIGINAL_BPM => {
                let b = s.map_or(0.0, |s| c.original_bpm(s));
                if b > 0.0 {
                    b
                } else if c.detected_bpm > 0.0 {
                    c.detected_bpm
                } else {
                    self.analysis(c.sample).map_or(0.0, |a| a.bpm)
                }
            }
            field::MARKERS => c.markers.len() as f64,
            field::TRANSIENTS => c.transients.len() as f64,
            field::BEATS => {
                if c.warp_valid() {
                    c.beat_end - c.beat_start
                } else {
                    0.0
                }
            }
            field::PROGRESS => {
                if self.analysis(c.sample).is_some() {
                    1.0
                } else {
                    self.analyzer
                        .as_ref()
                        .filter(|a| a.sample == c.sample)
                        .map_or(0.0, |a| a.progress())
                }
            }
            field::LATENCY => {
                if stretch::is_stretch_mode(c.mode) {
                    Stretcher::lookahead(&c.stretch_cfg(1.0), self.sample_rate()) as f64
                } else {
                    0.0
                }
            }
            _ => f64::NAN,
        }
    }

    /// When warp turns on without markers, starts from the analysed tempo if there is one.
    fn warp_on_from_analysis(&mut self, t: Target) {
        let Some((id, lo, hi)) = self.warp_region(t) else {
            return;
        };
        let Some(an) = self.analysis(id).cloned() else { return };
        let bpb = self.beats_per_bar();
        if let Some((c, _)) = self.warp_parts(t) {
            if !c.warp_valid() {
                auto_markers(c, &an, lo, hi, bpb, None);
            }
        }
    }

    fn fill_transients(&mut self, t: Target) {
        let Some((id, lo, hi)) = self.warp_region(t) else {
            return;
        };
        let cached = self.analysis(id).map(|a| a.transients.clone());
        let Some((c, pool)) = self.warp_parts(t) else { return };
        if !c.transients.is_empty() {
            return;
        }
        match cached {
            Some(tr) => c.transients = tr.into_iter().filter(|&x| x >= lo && x < hi).collect(),
            None => {
                if let Some(s) = pool.get(c.sample) {
                    c.detect_transients(s);
                }
            }
        }
    }

    /// Runs warp command `k` (see `cmd`). Analysis commands return progress and finish over
    /// repeated calls; the others return 1 on success, 0 when refused.
    pub fn warp_cmd(&mut self, t: Target, k: u32, arg: f64, bpm: f64) -> f64 {
        let bpm = self.project_bpm(bpm);
        let bpb = self.beats_per_bar();
        if let Target::Pad(..) = t {
            let _ = self.warp_parts(t);
        }
        let Some((id, lo, hi)) = self.warp_region(t) else {
            return 0.0;
        };
        if let Target::Sample(_) = t {
            return if k == cmd::AUTO { self.analyse_step(id) } else { 0.0 };
        }
        let needs_analysis = matches!(k, cmd::AUTO | cmd::FROM_HERE | cmd::FROM_HERE_STRAIGHT);
        if needs_analysis {
            let p = self.analyse_step(id);
            if p < 1.0 {
                return p;
            }
        }
        let an = self.analysis(id).cloned();
        let rate = self.pool.get(id).map_or(48_000.0, |s| s.rate as f64);
        let sampler = matches!(t, Target::Sampler(_));
        let ok = {
            let Some((c, pool)) = self.warp_parts(t) else {
                return 0.0;
            };
            match k {
                cmd::AUTO => match &an {
                    Some(a) if auto_markers(c, a, lo, hi, bpb, None) => true,
                    _ => straight_markers(c, lo, hi, (hi - lo) / rate * bpm / 60.0),
                },
                cmd::DOUBLE | cmd::HALVE => {
                    if !c.warp_valid() {
                        false
                    } else if sampler {
                        true
                    } else {
                        c.scale_tempo(if k == cmd::DOUBLE { 2.0 } else { 0.5 });
                        true
                    }
                }
                cmd::AS_BEATS => straight_markers(c, lo, hi, arg),
                cmd::AS_BARS => straight_markers(c, lo, hi, arg * bpb as f64),
                cmd::FROM_HERE => {
                    let i = arg.max(0.0) as usize;
                    match &an {
                        Some(a) if i + 1 < c.markers.len() || i < c.markers.len() => {
                            auto_markers(c, a, lo, hi, bpb, Some(i))
                        }
                        _ => false,
                    }
                }
                cmd::FROM_HERE_STRAIGHT | cmd::FROM_HERE_TEMPO => {
                    let i = arg.max(0.0) as usize;
                    let tempo = if k == cmd::FROM_HERE_TEMPO {
                        bpm
                    } else {
                        an.as_ref().map_or(0.0, |a| a.bpm)
                    };
                    if tempo > 0.0 && i < c.markers.len() {
                        let m = c.markers[i];
                        if hi > m.sample + 1.0 {
                            c.markers.truncate(i + 1);
                            c.markers.push(WarpMarker {
                                sample: hi,
                                beat: m.beat + (hi - m.sample) / rate * tempo / 60.0,
                            });
                            c.beat_start = c.beat_start.min(m.beat).max(c.markers[0].beat);
                            c.beat_end = c.markers[c.markers.len() - 1].beat;
                            c.rebuild_slices();
                            true
                        } else {
                            false
                        }
                    } else {
                        false
                    }
                }
                cmd::QUANTISE => {
                    quantise_markers(c, if arg > 0.0 { arg } else { 1.0 });
                    true
                }
                cmd::RESET => match pool.get(c.sample) {
                    Some(_) => straight_markers(c, lo, hi, (hi - lo) / rate * bpm / 60.0),
                    None => false,
                },
                cmd::TRANSIENTS => {
                    match an.as_ref() {
                        Some(a) => {
                            c.transients = a.transients.iter().copied().filter(|&x| x >= lo && x < hi).collect();
                            c.rebuild_slices();
                        }
                        None => {
                            if let Some(s) = pool.get(c.sample) {
                                c.detect_transients(s);
                            }
                        }
                    }
                    return c.transients.len() as f64;
                }
                _ => false,
            }
        };
        if sampler && ok {
            if let Target::Sampler(tr) = t {
                if let Some(s) = self.tracks.get_mut(tr).and_then(|t| t.smp_mut()) {
                    match k {
                        cmd::DOUBLE => s.warp_scale(2.0),
                        cmd::HALVE => s.warp_scale(0.5),
                        _ => s.warp_markers_changed(),
                    }
                }
            }
        }
        if ok {
            if matches!(t, Target::Clip(_) | Target::Pad(..) | Target::Preview) {
                if let Some((c, _)) = self.warp_parts(t) {
                    if matches!(k, cmd::AUTO | cmd::AS_BEATS | cmd::AS_BARS) {
                        c.warp = true;
                    }
                }
            }
            self.after_warp_edit(t, bpm);
        }
        ok as u8 as f64
    }

    /// Warp markers of a target as (source frame, beat).
    pub fn warp_markers(&self, t: Target) -> Vec<(f64, f64)> {
        self.warp_ref(t)
            .map_or_else(Vec::new, |c| c.markers.iter().map(|m| (m.sample, m.beat)).collect())
    }

    pub fn warp_transients(&self, t: Target) -> Vec<f64> {
        match t {
            Target::Sample(id) => self.analysis(id).map_or_else(Vec::new, |a| a.transients.clone()),
            _ => self.warp_ref(t).map_or_else(Vec::new, |c| c.transients.clone()),
        }
    }

    /// Replaces the markers from (frame, beat) pairs; returns the count kept.
    pub fn warp_set_markers(&mut self, t: Target, pairs: &[f32]) -> usize {
        let Some((c, _)) = self.warp_parts(t) else { return 0 };
        let n = c.set_markers(pairs);
        if n > 0 {
            self.marker_edit_done(t);
        }
        n
    }

    /// op 0 moves marker `i` (or appends at the count), op 1 removes it.
    pub fn warp_marker_edit(&mut self, t: Target, op: u32, i: usize, frame: f64, beat: f64) -> bool {
        let Some((c, _)) = self.warp_parts(t) else { return false };
        let ok = match op {
            0 => c.set_marker(i, frame, beat),
            1 => c.remove_marker(i),
            _ => false,
        };
        if ok {
            self.marker_edit_done(t);
        }
        ok
    }

    fn marker_edit_done(&mut self, t: Target) {
        if let Target::Sampler(tr) = t {
            if let Some(s) = self.tracks.get_mut(tr).and_then(|t| t.smp_mut()) {
                s.warp_markers_changed();
            }
        }
        self.touch();
    }

    /// Starts the library preview; when its warp is on, the sample follows the project tempo from
    /// its analysis (or plays as if recorded at the project tempo until analysed).
    pub fn preview_start(&mut self, sample: i32, gain: f32, bpm: f64) {
        let bpm = self.project_bpm(bpm);
        self.preview.start(sample, gain);
        if self.preview.warp.warp && !self.preview.warp.warp_valid() {
            let frames = self.pool.get(sample).map_or(0.0, |s| s.frames() as f64);
            let bpb = self.beats_per_bar();
            let placed = match self.analysis(sample).cloned() {
                Some(an) => auto_markers(&mut self.preview.warp, &an, 0.0, frames, bpb, None),
                None => false,
            };
            if !placed {
                if let Some(s) = self.pool.get(sample) {
                    self.preview.warp.default_markers(s, bpm);
                }
            }
        }
        if stretch::is_stretch_mode(self.preview.warp.mode) && self.preview.stretch.is_none() {
            self.preview.stretch = Some(Box::new(Stretcher::new(self.sample_rate())));
        }
    }

    /// Places sample `sample` on audio track `track` at `start` ticks as a clip warped to the project
    /// tempo from its analysis (a loop), or unwarped (a one-shot). Returns the placement id or -1.
    pub fn place_loop(&mut self, track: usize, sample: i32, start: f64, bpm: f64, warp: bool) -> i32 {
        let bpm = self.project_bpm(bpm);
        let clip = self.new_audio_clip(sample);
        if clip < 0 {
            return -1;
        }
        let t = Target::Clip(clip as usize);
        let Some(s) = self.pool.get(sample) else { return -1 };
        let secs = s.frames() as f64 / s.rate as f64;
        let mut ticks = secs * bpm / 60.0 * PPQN;
        if warp {
            if let Some(an) = self.analysis(sample).cloned() {
                let bpb = self.beats_per_bar();
                let frames = self.pool.get(sample).map_or(0.0, |s| s.frames() as f64);
                if let Some((c, _)) = self.warp_parts(t) {
                    if auto_markers(c, &an, 0.0, frames, bpb, None) {
                        c.warp = true;
                        ticks = (c.beat_end - c.beat_start) * PPQN;
                    }
                }
            }
            if !self.warp_ref(t).is_some_and(|c| c.warp) {
                self.set_warp(clip as usize, true, bpm);
            }
        }
        self.add_placement(
            track,
            super::ClipRef::Audio(clip as u32),
            start,
            ticks.max(1.0),
            0.0,
            false,
        )
    }
}

/// Warp settings in the session document, version 1: mode, slice grid, loop mode, slice fade,
/// envelope, grain, flux, formants, envelope resolution, quality, detected tempo.
pub fn put_settings(out: &mut Vec<u8>, c: &AudioClip) {
    out.push(c.mode as u8);
    out.extend_from_slice(&c.slice_grid.to_le_bytes());
    out.push(c.loop_mode);
    for v in [c.slice_fade, c.t_env, c.grain_ms, c.flux, c.formants, c.env_res] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.push(c.quality);
    out.extend_from_slice(&c.detected_bpm.to_le_bytes());
}

pub const SETTINGS_LEN: usize = 1 + 8 + 1 + 6 * 4 + 1 + 8;

pub fn get_settings(b: &[u8], c: &mut AudioClip) -> bool {
    if b.len() < SETTINGS_LEN {
        return false;
    }
    let f32_at = |i: usize| f32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let f64_at = |i: usize| f64::from_le_bytes(b[i..i + 8].try_into().unwrap_or([0; 8]));
    let fin = |v: f32, lo: f32, hi: f32, d: f32| if v.is_finite() { v.clamp(lo, hi) } else { d };
    c.mode = WarpMode::from_u32(b[0] as u32);
    let g = f64_at(1);
    c.slice_grid = if g.is_finite() { g.clamp(0.0, 16.0) } else { 0.25 };
    c.loop_mode = b[9].min(2);
    c.slice_fade = fin(f32_at(10), 0.0005, 0.1, 0.004);
    c.t_env = fin(f32_at(14), 0.0, 100.0, 100.0);
    c.grain_ms = fin(f32_at(18), 10.0, 200.0, 40.0);
    c.flux = fin(f32_at(22), 0.0, 100.0, 0.0);
    c.formants = fin(f32_at(26), 0.0, 100.0, 100.0);
    c.env_res = fin(f32_at(30), 8.0, 256.0, 128.0);
    c.quality = b[34].min(2);
    let d = f64_at(35);
    c.detected_bpm = if d.is_finite() && d >= 0.0 { d } else { 0.0 };
    true
}
