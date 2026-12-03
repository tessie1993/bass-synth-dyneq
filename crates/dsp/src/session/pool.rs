use std::sync::Arc;

pub const MAX_SAMPLES: usize = 256;
pub const MAX_SAMPLE_FRAMES: usize = 48_000 * 60 * 10;

#[derive(Clone)]
pub struct Sample {
    pub ch: [Vec<f32>; 2],
    pub stereo: bool,
    pub rate: f32,
}

impl Sample {
    #[inline]
    pub fn frames(&self) -> usize {
        self.ch[0].len()
    }

    #[inline]
    fn at(&self, c: usize, i: isize) -> f32 {
        let d = &self.ch[if self.stereo { c } else { 0 }];
        if i < 0 || i as usize >= d.len() {
            0.0
        } else {
            d[i as usize]
        }
    }

    /// 4-point cubic Hermite read at fractional frame `pos`; zero outside the data.
    #[inline]
    pub fn read(&self, c: usize, pos: f64) -> f32 {
        let fl = pos.floor();
        let i = fl as isize;
        let t = (pos - fl) as f32;
        let (xm, x0, x1, x2) = (self.at(c, i - 1), self.at(c, i), self.at(c, i + 1), self.at(c, i + 2));
        let c1 = 0.5 * (x1 - xm);
        let c2 = xm - 2.5 * x0 + 2.0 * x1 - 0.5 * x2;
        let c3 = 0.5 * (x2 - xm) + 1.5 * (x0 - x1);
        ((c3 * t + c2) * t + c1) * t + x0
    }

    #[inline]
    pub fn read2(&self, pos: f64) -> (f32, f32) {
        let l = self.read(0, pos);
        if self.stereo {
            (l, self.read(1, pos))
        } else {
            (l, l)
        }
    }
}

#[derive(Default)]
pub struct SamplePool {
    slots: Vec<Option<Arc<Sample>>>,
    names: Vec<String>,
}

impl SamplePool {
    pub fn new() -> Self {
        let mut slots = Vec::with_capacity(MAX_SAMPLES);
        slots.resize_with(MAX_SAMPLES, || None);
        Self { slots, names: vec![String::new(); MAX_SAMPLES] }
    }

    /// Reserves a zeroed sample; returns its id or -1.
    pub fn alloc(&mut self, frames: usize, channels: usize, rate: f32) -> i32 {
        if frames == 0 || frames > MAX_SAMPLE_FRAMES || !(1..=2).contains(&channels) || !(rate >= 1000.0 && rate <= 384_000.0) {
            return -1;
        }
        let Some(id) = self.slots.iter().position(|s| s.is_none()) else { return -1 };
        let stereo = channels == 2;
        self.slots[id] = Some(Arc::new(Sample { ch: [vec![0.0; frames], if stereo { vec![0.0; frames] } else { Vec::new() }], stereo, rate }));
        id as i32
    }

    /// Copies `data` into channel `c` starting at frame `offset`; returns frames written.
    pub fn write(&mut self, id: usize, c: usize, offset: usize, data: &[f32]) -> usize {
        let Some(Some(a)) = self.slots.get_mut(id) else { return 0 };
        if c > 1 || (c == 1 && !a.stereo) || offset >= a.ch[c].len() {
            return 0;
        }
        let s = Arc::make_mut(a);
        let d = &mut s.ch[c];
        if offset >= d.len() {
            return 0;
        }
        let n = data.len().min(d.len() - offset);
        for (dst, &v) in d[offset..offset + n].iter_mut().zip(data) {
            *dst = if v.is_finite() { v.clamp(-4.0, 4.0) } else { 0.0 };
        }
        n
    }

    pub fn free(&mut self, id: usize) {
        if let Some(s) = self.slots.get_mut(id) {
            *s = None;
        }
        if let Some(n) = self.names.get_mut(id) {
            n.clear();
        }
    }

    pub fn name(&self, id: i32) -> &str {
        if id < 0 {
            return "";
        }
        self.names.get(id as usize).map_or("", |s| s.as_str())
    }

    pub fn set_name(&mut self, id: usize, name: &str) -> bool {
        if !matches!(self.slots.get(id), Some(Some(_))) {
            return false;
        }
        self.names[id] = name.chars().take(256).collect();
        true
    }

    #[inline]
    pub fn get(&self, id: i32) -> Option<&Sample> {
        if id < 0 {
            return None;
        }
        self.slots.get(id as usize).and_then(|s| s.as_deref())
    }

    /// Copy that shares every sample's data with this pool; a later write to either copies that sample first.
    pub fn share(&self) -> Self {
        Self { slots: self.slots.clone(), names: self.names.clone() }
    }

    pub fn count(&self) -> usize {
        self.slots.iter().filter(|s| s.is_some()).count()
    }
}
