// Ported from SoundCraft (MIT OR Apache-2.0), crates/dsp/src/plugins/eq.rs
use super::dsp::{db_to_gain, Biquad, Coeffs, FilterType, Smoother, BUTTERWORTH4_QS};
use super::{P, CHO, LIN, LOG, TOG};

pub static EQ7_PARAMS: [P; 23] = [
    P::new(-24.0, 24.0, 0.0, LIN),
    P::new(0.0, 1.0, 0.0, TOG),
    P::new(10.0, 2000.0, 80.0, LOG),
    P::new(0.0, 3.0, 1.0, CHO),
    P::new(20.0, 1000.0, 100.0, LOG),
    P::new(-24.0, 24.0, 0.0, LIN),
    P::new(0.3, 2.0, 0.707, LOG),
    P::new(20.0, 2000.0, 250.0, LOG),
    P::new(-24.0, 24.0, 0.0, LIN),
    P::new(0.1, 10.0, 1.0, LOG),
    P::new(100.0, 8000.0, 1000.0, LOG),
    P::new(-24.0, 24.0, 0.0, LIN),
    P::new(0.1, 10.0, 1.0, LOG),
    P::new(500.0, 20000.0, 4000.0, LOG),
    P::new(-24.0, 24.0, 0.0, LIN),
    P::new(0.1, 10.0, 1.0, LOG),
    P::new(1000.0, 20000.0, 8000.0, LOG),
    P::new(-24.0, 24.0, 0.0, LIN),
    P::new(0.3, 2.0, 0.707, LOG),
    P::new(0.0, 1.0, 0.0, TOG),
    P::new(1000.0, 20000.0, 18000.0, LOG),
    P::new(0.0, 3.0, 1.0, CHO),
    P::new(-24.0, 24.0, 0.0, LIN),
];

pub static EQ1_PARAMS: [P; 5] = [
    P::new(0.0, 6.0, 0.0, CHO),
    P::new(20.0, 20000.0, 1000.0, LOG),
    P::new(-24.0, 24.0, 0.0, LIN),
    P::new(0.1, 10.0, 1.0, LOG),
    P::new(-24.0, 24.0, 0.0, LIN),
];

#[inline]
fn val(v: &[f32], i: usize) -> f32 {
    v.get(i).copied().unwrap_or(0.0)
}

fn pass_filter(slope: usize, high: bool, freq: f32, sr: f32) -> [Coeffs; 2] {
    let (k1, k2) = if high { (FilterType::HighPass1, FilterType::HighPass) } else { (FilterType::LowPass1, FilterType::LowPass) };
    match slope {
        0 => [Coeffs::design(k1, freq, 0.707, 0.0, sr), Coeffs::IDENTITY],
        2 => [Coeffs::design(k1, freq, 0.707, 0.0, sr), Coeffs::design(k2, freq, 1.0, 0.0, sr)],
        3 => [Coeffs::design(k2, freq, BUTTERWORTH4_QS[0], 0.0, sr), Coeffs::design(k2, freq, BUTTERWORTH4_QS[1], 0.0, sr)],
        _ => [Coeffs::design(k2, freq, std::f32::consts::FRAC_1_SQRT_2, 0.0, sr), Coeffs::IDENTITY],
    }
}

pub fn design_eq7(v: &[f32], sr: f32) -> [Coeffs; 9] {
    let mut c = [Coeffs::IDENTITY; 9];
    if val(v, 1) >= 0.5 {
        let [a, b] = pass_filter(val(v, 3).round() as usize, true, val(v, 2), sr);
        c[0] = a;
        c[1] = b;
    }
    let bands = [(4, FilterType::LowShelf), (7, FilterType::Peak), (10, FilterType::Peak), (13, FilterType::Peak), (16, FilterType::HighShelf)];
    for (k, (i, kind)) in bands.into_iter().enumerate() {
        let g = val(v, i + 1);
        if g.abs() > 1e-4 {
            c[2 + k] = Coeffs::design(kind, val(v, i), val(v, i + 2), g, sr);
        }
    }
    if val(v, 19) >= 0.5 {
        let [a, b] = pass_filter(val(v, 21).round() as usize, false, val(v, 20), sr);
        c[7] = a;
        c[8] = b;
    }
    c
}

pub fn design_eq1(v: &[f32], sr: f32) -> [Coeffs; 1] {
    let kind = match val(v, 0).round() as usize {
        1 => FilterType::LowShelf,
        2 => FilterType::HighShelf,
        3 => FilterType::HighPass,
        4 => FilterType::LowPass,
        5 => FilterType::Notch,
        6 => FilterType::BandPass,
        _ => FilterType::Peak,
    };
    let g = val(v, 2);
    if kind == FilterType::Peak && g.abs() < 1e-4 {
        return [Coeffs::IDENTITY];
    }
    [Coeffs::design(kind, val(v, 1), val(v, 3), g, sr)]
}

const CHUNK: u32 = 32;

/// Smoothed EQ: `S` cascaded sections designed from `N` parameter values.
pub struct Eq<const N: usize, const S: usize> {
    info: &'static [P; N],
    design: fn(&[f32], f32) -> [Coeffs; S],
    gain_ids: &'static [usize],
    target: [f32; N],
    sm: [Smoother; N],
    vals: [f32; N],
    filt: [[Biquad; S]; 2],
    gain: Smoother,
    sr: f32,
    count: u32,
}

pub type Eq7 = Eq<23, 9>;
pub type Eq1 = Eq<5, 1>;

impl Eq7 {
    pub fn new() -> Self {
        Eq::build(&EQ7_PARAMS, design_eq7, &[0, 22])
    }
}

impl Eq1 {
    pub fn new() -> Self {
        Eq::build(&EQ1_PARAMS, design_eq1, &[4])
    }
}

impl<const N: usize, const S: usize> Eq<N, S> {
    fn build(info: &'static [P; N], design: fn(&[f32], f32) -> [Coeffs; S], gain_ids: &'static [usize]) -> Self {
        let mut target = [0.0; N];
        for (t, p) in target.iter_mut().zip(info.iter()) {
            *t = p.def;
        }
        let mut e = Self {
            info,
            design,
            gain_ids,
            target,
            sm: target.map(Smoother::new),
            vals: target,
            filt: [[Biquad::default(); S]; 2],
            gain: Smoother::new(1.0),
            sr: 0.0,
            count: 0,
        };
        e.prepare(48_000.0);
        e
    }

    fn prepare(&mut self, sr: f32) {
        self.sr = sr;
        for s in &mut self.sm {
            s.set_time(20.0, sr);
        }
        self.gain.set_time(20.0, sr);
        self.redesign();
    }

    fn total_gain_db(&self) -> f32 {
        self.gain_ids.iter().map(|&i| self.target[i]).sum()
    }

    fn update(&mut self) {
        let mut snapped = false;
        for (i, (s, info)) in self.sm.iter_mut().zip(self.info.iter()).enumerate() {
            s.set(self.target[i]);
            if info.kind == TOG || info.kind == CHO {
                s.snap();
                snapped |= self.vals[i] != s.value();
            }
        }
        if snapped {
            self.redesign();
        }
        self.gain.set(db_to_gain(self.total_gain_db()));
    }

    fn redesign(&mut self) {
        for (v, s) in self.vals.iter_mut().zip(&self.sm) {
            *v = s.value();
        }
        let c = (self.design)(&self.vals, self.sr);
        for f in &mut self.filt {
            for (b, c) in f.iter_mut().zip(&c) {
                b.coeffs = *c;
            }
        }
    }

    pub fn reset(&mut self) {
        for f in &mut self.filt {
            f.iter_mut().for_each(Biquad::reset);
        }
        self.sm.iter_mut().for_each(Smoother::snap);
        self.gain.snap();
        self.redesign();
        self.count = 0;
    }

    #[inline]
    pub fn set(&mut self, v: &[f32], sr: f32) {
        if sr != self.sr {
            self.prepare(sr);
        }
        let mut changed = false;
        for (t, &x) in self.target.iter_mut().zip(v.iter()) {
            if *t != x && x.is_finite() {
                *t = x;
                changed = true;
            }
        }
        if changed {
            self.update();
        }
    }

    /// Takes `v` and lands on it without smoothing, with cleared filter state.
    pub fn restart(&mut self, v: &[f32], sr: f32) {
        self.set(v, sr);
        self.update();
        self.reset();
    }

    #[inline]
    pub fn tick(&mut self, l: f32, r: f32) -> (f32, f32) {
        if self.count == 0 && self.sm.iter().any(Smoother::settling) {
            self.sm.iter_mut().for_each(|s| {
                s.advance(CHUNK as usize);
            });
            self.redesign();
        }
        self.count = (self.count + 1) % CHUNK;
        let g = self.gain.next();
        let mut out = [l, r];
        for (x, f) in out.iter_mut().zip(self.filt.iter_mut()) {
            let mut y = *x;
            for b in f.iter_mut() {
                y = b.process_sample(y);
            }
            *x = y * g;
        }
        (out[0], out[1])
    }

    /// Magnitude response (dB, including input/output gain) of `v` at `freqs`.
    pub fn response_db(info: &'static [P; N], design: fn(&[f32], f32) -> [Coeffs; S], gain_ids: &[usize], v: &[f32], freq: f32, sr: f32) -> f32 {
        let _ = info;
        let c = design(v, sr);
        let g: f32 = gain_ids.iter().map(|&i| val(v, i)).sum();
        g + c.iter().map(|c| c.magnitude_db(freq, sr)).sum::<f32>()
    }
}

/// EQ7 magnitude response in dB at `freq` for the parameter values `v`.
pub fn eq7_response(v: &[f32], freq: f32, sr: f32) -> f32 {
    Eq7::response_db(&EQ7_PARAMS, design_eq7, &[0, 22], v, freq, sr)
}

/// EQ1 magnitude response in dB at `freq` for the parameter values `v`.
pub fn eq1_response(v: &[f32], freq: f32, sr: f32) -> f32 {
    Eq1::response_db(&EQ1_PARAMS, design_eq1, &[4], v, freq, sr)
}
