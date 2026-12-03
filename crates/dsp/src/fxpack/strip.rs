// Ported from SoundCraft (MIT OR Apache-2.0), crates/dsp/src/plugins/strip.rs, dynamics.rs
use super::dsp::{db_to_gain, fin, gain_to_db, ms_to_samples, time_coef, Smoother};
use super::eq::Eq7;
use super::{P, LIN, LOG, TOG};

/// input dB, gate on, gate threshold dB, gate range dB, gate release ms, comp on, comp threshold dB,
/// comp ratio, comp attack ms, comp release ms, comp makeup dB, EQ on, HPF on, HPF Hz, low gain dB,
/// low Hz, mid gain dB, mid Hz, mid Q, high gain dB, high Hz, output dB.
pub const STRIP_PARAMS: [P; 22] = [
    P::new(-24.0, 24.0, 0.0, LIN),
    P::new(0.0, 1.0, 0.0, TOG),
    P::new(-80.0, 0.0, -50.0, LIN),
    P::new(0.0, 80.0, 40.0, LIN),
    P::new(1.0, 4000.0, 150.0, LOG),
    P::new(0.0, 1.0, 0.0, TOG),
    P::new(-60.0, 0.0, -18.0, LIN),
    P::new(1.0, 100.0, 3.0, LOG),
    P::new(0.01, 300.0, 10.0, LOG),
    P::new(5.0, 3000.0, 120.0, LOG),
    P::new(0.0, 40.0, 0.0, LIN),
    P::new(0.0, 1.0, 1.0, TOG),
    P::new(0.0, 1.0, 0.0, TOG),
    P::new(10.0, 2000.0, 80.0, LOG),
    P::new(-24.0, 24.0, 0.0, LIN),
    P::new(20.0, 1000.0, 100.0, LOG),
    P::new(-24.0, 24.0, 0.0, LIN),
    P::new(100.0, 8000.0, 1000.0, LOG),
    P::new(0.1, 10.0, 1.0, LOG),
    P::new(-24.0, 24.0, 0.0, LIN),
    P::new(1000.0, 20000.0, 8000.0, LOG),
    P::new(-24.0, 24.0, 0.0, LIN),
];

const COMP_KNEE: f32 = 6.0;
const GATE_RATIO: f32 = 100.0;
const GATE_ATTACK_MS: f32 = 0.5;
const GATE_HOLD_MS: f32 = 50.0;

#[inline]
pub fn compress_gr(level_db: f32, threshold: f32, ratio: f32, knee: f32) -> f32 {
    let slope = 1.0 - 1.0 / ratio.max(1.0);
    let over = level_db - threshold;
    if knee > 1e-3 && 2.0 * over.abs() <= knee {
        let t = over + knee / 2.0;
        slope * t * t / (2.0 * knee)
    } else if over > 0.0 {
        slope * over
    } else {
        0.0
    }
}

/// Input trim, gate, compressor and EQ with high-pass in one module.
pub struct Strip {
    sr: f32,
    eq: Eq7,
    eqv: [f32; 23],
    input: Smoother,
    output: Smoother,
    makeup: Smoother,
    key: [f32; 5],
    gate_env: f32,
    gate_env_rel: f32,
    gate_gr: f32,
    gate_att: f32,
    gate_rel: f32,
    gate_hold: usize,
    gate_hold_left: usize,
    comp_gr: f32,
    comp_att: f32,
    comp_rel: f32,
    pub gr_meter: f32,
}

impl Strip {
    pub fn new(sr: f32) -> Self {
        let mut s = Self {
            sr: 0.0,
            eq: Eq7::new(),
            eqv: [0.0; 23],
            input: Smoother::new(1.0),
            output: Smoother::new(1.0),
            makeup: Smoother::new(1.0),
            key: [f32::NAN; 5],
            gate_env: 0.0,
            gate_env_rel: 0.0,
            gate_gr: 0.0,
            gate_att: 0.0,
            gate_rel: 0.0,
            gate_hold: 0,
            gate_hold_left: 0,
            comp_gr: 0.0,
            comp_att: 0.0,
            comp_rel: 0.0,
            gr_meter: 0.0,
        };
        for (d, p) in s.eqv.iter_mut().zip(super::eq::EQ7_PARAMS.iter()) {
            *d = p.def;
        }
        s.prep(sr);
        s
    }

    fn prep(&mut self, sr: f32) {
        self.sr = sr;
        for s in [&mut self.input, &mut self.output, &mut self.makeup] {
            s.set_time(20.0, sr);
        }
        self.gate_att = time_coef(GATE_ATTACK_MS, sr);
        self.gate_hold = ms_to_samples(GATE_HOLD_MS, sr) as usize;
        self.gate_env_rel = time_coef(5.0, sr);
        self.key = [f32::NAN; 5];
    }

    fn update(&mut self, v: &[f32], sr: f32) {
        if sr != self.sr {
            self.prep(sr);
        }
        self.input.set(db_to_gain(v[0]));
        self.output.set(db_to_gain(v[21]));
        self.makeup.set(db_to_gain(v[10]));
        let key = [v[4], v[8], v[9], 0.0, 0.0];
        if key != self.key {
            self.key = key;
            self.gate_rel = time_coef(v[4], self.sr);
            self.comp_att = time_coef(v[8], self.sr);
            self.comp_rel = time_coef(v[9], self.sr);
        }
        let e = &mut self.eqv;
        e[1] = v[12];
        e[2] = v[13];
        e[5] = v[14];
        e[4] = v[15];
        e[11] = v[16];
        e[10] = v[17];
        e[12] = v[18];
        e[17] = v[19];
        e[16] = v[20];
    }

    pub fn restart(&mut self, v: &[f32], sr: f32) {
        self.update(v, sr);
        self.eq.restart(&self.eqv, sr);
        for s in [&mut self.input, &mut self.output, &mut self.makeup] {
            s.snap();
        }
        self.gate_env = 0.0;
        self.gate_gr = 0.0;
        self.gate_hold_left = 0;
        self.comp_gr = 0.0;
        self.gr_meter = 0.0;
    }

    fn gate_tick(&mut self, level: f32, v: &[f32]) -> f32 {
        let level = fin(level);
        self.gate_env = level.max(self.gate_env * self.gate_env_rel);
        let ldb = gain_to_db(self.gate_env);
        let thr = v[2];
        let mut target = if ldb < thr { ((thr - ldb) * (GATE_RATIO - 1.0)).min(v[3]) } else { 0.0 };
        if target <= 0.0 {
            self.gate_hold_left = self.gate_hold;
        } else if target > self.gate_gr && self.gate_hold_left > 0 {
            self.gate_hold_left -= 1;
            target = self.gate_gr;
        }
        let c = if target < self.gate_gr { self.gate_att } else { self.gate_rel };
        self.gate_gr = target + (self.gate_gr - target) * c;
        if !self.gate_gr.is_finite() {
            self.gate_gr = 0.0;
        }
        self.gate_gr
    }

    fn comp_tick(&mut self, level: f32, v: &[f32]) -> f32 {
        let target = compress_gr(gain_to_db(level), v[6], v[7], COMP_KNEE);
        let c = if target > self.comp_gr { self.comp_att } else { self.comp_rel };
        self.comp_gr = target + (self.comp_gr - target) * c;
        if !self.comp_gr.is_finite() {
            self.comp_gr = 0.0;
        }
        self.comp_gr
    }

    #[inline]
    pub fn tick(&mut self, l: f32, r: f32, v: &[f32], sr: f32) -> (f32, f32) {
        self.update(v, sr);
        let g = self.input.next();
        let (mut l, mut r) = (fin(l) * g, fin(r) * g);
        let mut gr = 0.0;
        if v[1] >= 0.5 {
            let d = self.gate_tick(l.abs().max(r.abs()), v);
            gr += d;
            let k = db_to_gain(-d);
            l *= k;
            r *= k;
        }
        let mk = self.makeup.next();
        if v[5] >= 0.5 {
            let d = self.comp_tick(l.abs().max(r.abs()), v);
            gr += d;
            let k = db_to_gain(-d) * mk;
            l *= k;
            r *= k;
        }
        self.gr_meter = gr;
        self.eq.set(&self.eqv, sr);
        if v[11] >= 0.5 {
            (l, r) = self.eq.tick(l, r);
        }
        let o = self.output.next();
        (l * o, r * o)
    }
}
