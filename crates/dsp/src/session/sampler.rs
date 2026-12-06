use super::pool::SamplePool;

pub const NUM_PADS: usize = 16;
pub const SAMPLER_VOICES: usize = 16;
pub const PAD_BASE_NOTE: u8 = 36;
const CHOKE_S: f32 = 0.005;
const PAD_ATTACK_S: f32 = 0.0005;

#[derive(Clone, Copy, Debug)]
pub struct Pad {
    pub sample: i32,
    pub gain: f32,
    pub pan: f32,
    pub pitch: f32,
    pub start: f32,
    pub end: f32,
    pub reverse: bool,
    pub choke: u8,
}

impl Default for Pad {
    fn default() -> Self {
        Self {
            sample: -1,
            gain: 1.0,
            pan: 0.0,
            pitch: 0.0,
            start: 0.0,
            end: 1.0,
            reverse: false,
            choke: 0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Keyed {
    pub sample: i32,
    pub root: f32,
    pub loop_on: bool,
    pub loop_start: f32,
    pub loop_end: f32,
    pub attack: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
    pub cutoff: f32,
    pub reso: f32,
    pub gain: f32,
    pub pan: f32,
    pub reverse: bool,
}

impl Default for Keyed {
    fn default() -> Self {
        Self {
            sample: -1,
            root: 60.0,
            loop_on: false,
            loop_start: 0.0,
            loop_end: 1.0,
            attack: 0.002,
            decay: 0.2,
            sustain: 1.0,
            release: 0.1,
            cutoff: 20_000.0,
            reso: 0.0,
            gain: 1.0,
            pan: 0.0,
            reverse: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Stage {
    #[default]
    Off,
    Attack,
    Decay,
    Sustain,
    Release,
}

#[derive(Clone, Copy, Debug, Default)]
struct Voice {
    stage: Stage,
    note: u8,
    keyed: bool,
    choke: u8,
    sample: i32,
    pos: f64,
    step: f64,
    lo: f64,
    hi: f64,
    loop_on: bool,
    loop_lo: f64,
    loop_hi: f64,
    gl: f32,
    gr: f32,
    env: f32,
    rel_step: f32,
    age: u64,
    ic: [[f32; 2]; 2],
}

pub struct Sampler {
    pub keyed_mode: bool,
    pub pads: [Pad; NUM_PADS],
    pub keyed: Keyed,
    voices: [Voice; SAMPLER_VOICES],
    age: u64,
    svf_key: (f32, f32),
    svf: (f32, f32),
}

impl Default for Sampler {
    fn default() -> Self {
        Self {
            keyed_mode: false,
            pads: [Pad::default(); NUM_PADS],
            keyed: Keyed::default(),
            voices: [Voice::default(); SAMPLER_VOICES],
            age: 0,
            svf_key: (-1.0, -1.0),
            svf: (1.0, 2.0),
        }
    }
}

fn pan_gains(pan: f32) -> (f32, f32) {
    let p = pan.clamp(-1.0, 1.0);
    ((1.0 - p).min(1.0), (1.0 + p).min(1.0))
}

impl Sampler {
    pub fn active_voices(&self) -> usize {
        self.voices.iter().filter(|v| v.stage != Stage::Off).count()
    }

    pub fn panic(&mut self) {
        for v in &mut self.voices {
            v.stage = Stage::Off;
        }
    }

    fn release_to_zero(v: &mut Voice, secs: f32, sr: f32) {
        v.stage = Stage::Release;
        v.rel_step = v.env.max(1e-6) / (secs * sr).max(1.0);
    }

    fn slot(&mut self) -> usize {
        if let Some(i) = self.voices.iter().position(|v| v.stage == Stage::Off) {
            return i;
        }
        let mut best = 0;
        for i in 1..SAMPLER_VOICES {
            if self.voices[i].age < self.voices[best].age {
                best = i;
            }
        }
        best
    }

    pub fn note_on(&mut self, note: u8, vel: f32, pool: &SamplePool, sr: f32) {
        self.age += 1;
        let v = if self.keyed_mode {
            let k = self.keyed;
            let Some(s) = pool.get(k.sample) else { return };
            let n = s.frames() as f64;
            let (gl, gr) = pan_gains(k.pan);
            let g = k.gain * vel;
            let ll = (k.loop_start.clamp(0.0, 1.0) as f64 * n).floor();
            let lh = (k.loop_end.clamp(0.0, 1.0) as f64 * n).floor();
            Voice {
                stage: Stage::Attack,
                note,
                keyed: true,
                choke: 0,
                sample: k.sample,
                pos: if k.reverse { n - 1.0 } else { 0.0 },
                step: (s.rate / sr) as f64
                    * (((note as f32 - k.root) / 12.0) as f64).exp2()
                    * if k.reverse { -1.0 } else { 1.0 },
                lo: 0.0,
                hi: n,
                loop_on: k.loop_on && lh - ll >= 2.0,
                loop_lo: ll,
                loop_hi: lh,
                gl: gl * g,
                gr: gr * g,
                env: 0.0,
                rel_step: 0.0,
                age: self.age,
                ic: [[0.0; 2]; 2],
            }
        } else {
            let Some(pi) = note
                .checked_sub(PAD_BASE_NOTE)
                .map(|p| p as usize)
                .filter(|&p| p < NUM_PADS)
            else {
                return;
            };
            let p = self.pads[pi];
            let Some(s) = pool.get(p.sample) else { return };
            let n = s.frames() as f64;
            let lo = (p.start.clamp(0.0, 1.0) as f64 * n).floor();
            let hi = (p.end.clamp(0.0, 1.0) as f64 * n).floor();
            if hi - lo < 1.0 {
                return;
            }
            if p.choke != 0 {
                for v in &mut self.voices {
                    if v.stage != Stage::Off && !v.keyed && v.choke == p.choke {
                        Self::release_to_zero(v, CHOKE_S, sr);
                    }
                }
            }
            let (gl, gr) = pan_gains(p.pan);
            let g = p.gain * vel;
            Voice {
                stage: Stage::Attack,
                note,
                keyed: false,
                choke: p.choke,
                sample: p.sample,
                pos: if p.reverse { hi - 1.0 } else { lo },
                step: (s.rate / sr) as f64 * ((p.pitch / 12.0) as f64).exp2() * if p.reverse { -1.0 } else { 1.0 },
                lo,
                hi,
                loop_on: false,
                loop_lo: 0.0,
                loop_hi: 0.0,
                gl: gl * g,
                gr: gr * g,
                env: 0.0,
                rel_step: 0.0,
                age: self.age,
                ic: [[0.0; 2]; 2],
            }
        };
        let i = self.slot();
        self.voices[i] = v;
    }

    pub fn note_off(&mut self, note: u8, sr: f32) {
        if !self.keyed_mode {
            return;
        }
        let r = self.keyed.release.max(0.001);
        for v in &mut self.voices {
            if v.keyed && v.note == note && matches!(v.stage, Stage::Attack | Stage::Decay | Stage::Sustain) {
                Self::release_to_zero(v, r, sr);
            }
        }
    }

    pub fn all_off(&mut self, sr: f32) {
        for v in &mut self.voices {
            if v.stage != Stage::Off {
                Self::release_to_zero(v, CHOKE_S, sr);
            }
        }
    }

    #[inline]
    pub fn render(&mut self, pool: &SamplePool, sr: f32) -> (f32, f32) {
        let k = self.keyed;
        let filt = self.keyed_mode && k.cutoff < 19_000.0;
        if filt && self.svf_key != (k.cutoff, k.reso) {
            self.svf_key = (k.cutoff, k.reso);
            let g = (core::f32::consts::PI * k.cutoff.clamp(20.0, 0.45 * sr) / sr).tan();
            self.svf = (g, 2.0 - 1.9 * k.reso.clamp(0.0, 1.0));
        }
        let (g, kq) = self.svf;
        let a1 = 1.0 / (1.0 + g * (g + kq));
        let atk = 1.0 / (k.attack.max(0.0005) * sr);
        let dec = (1.0 - k.sustain.clamp(0.0, 1.0)) / (k.decay.max(0.001) * sr);
        let pad_atk = 1.0 / (PAD_ATTACK_S * sr);
        let (mut ol, mut or) = (0.0_f32, 0.0_f32);
        for v in &mut self.voices {
            if v.stage == Stage::Off {
                continue;
            }
            let Some(s) = pool.get(v.sample) else {
                v.stage = Stage::Off;
                continue;
            };
            if v.loop_on {
                let len = v.loop_hi - v.loop_lo;
                if v.step > 0.0 && v.pos >= v.loop_hi {
                    v.pos -= len * ((v.pos - v.loop_lo) / len).floor();
                } else if v.step < 0.0 && v.pos < v.loop_lo {
                    v.pos += len * ((v.loop_hi - v.pos) / len).floor();
                }
            }
            if v.pos >= v.hi || v.pos < v.lo {
                v.stage = Stage::Off;
                continue;
            }
            match v.stage {
                Stage::Attack => {
                    v.env += if v.keyed { atk } else { pad_atk };
                    if v.env >= 1.0 {
                        v.env = 1.0;
                        v.stage = if v.keyed { Stage::Decay } else { Stage::Sustain };
                    }
                }
                Stage::Decay => {
                    v.env -= dec;
                    if v.env <= k.sustain {
                        v.env = k.sustain;
                        v.stage = Stage::Sustain;
                    }
                }
                Stage::Sustain => {
                    if v.keyed {
                        v.env = k.sustain;
                    }
                }
                Stage::Release => {
                    v.env -= v.rel_step;
                    if v.env <= 0.0 {
                        v.stage = Stage::Off;
                        continue;
                    }
                }
                Stage::Off => {}
            }
            let (mut l, mut r) = s.read2(v.pos);
            v.pos += v.step;
            if filt && v.keyed {
                for (c, x) in [&mut l, &mut r].into_iter().enumerate() {
                    let [ic1, ic2] = &mut v.ic[c];
                    let v1 = a1 * (*ic1 + g * (*x - *ic2));
                    let v2 = *ic2 + g * v1;
                    *ic1 = crate::math::flush_denormal(2.0 * v1 - *ic1);
                    *ic2 = crate::math::flush_denormal(2.0 * v2 - *ic2);
                    *x = v2;
                }
            }
            ol += l * v.gl * v.env;
            or += r * v.gr * v.env;
        }
        (ol, or)
    }
}
