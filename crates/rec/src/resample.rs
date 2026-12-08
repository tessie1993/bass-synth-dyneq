//! Offline streaming sample-rate converter for a saved song whose rate differs from the audio
//! context's. Windowed sinc (Kaiser, about 100 dB stop band); output sample j reads the input at
//! j * src / dst computed from j, so nothing drifts and chunking never changes a bit.

/// Zero crossings of the low-passed sinc on each side.
const ZC: usize = 48;
/// Table points per zero crossing.
const RES: usize = 2048;
const KAISER_BETA: f64 = 10.06;
/// Cutoff as a fraction of the lower Nyquist; the transition band ends at it.
const PASS: f64 = 0.93;

fn bessel_i0(x: f64) -> f64 {
    let (mut sum, mut term, q) = (1.0, 1.0, x * x / 4.0);
    for k in 1..60 {
        term *= q / (k * k) as f64;
        sum += term;
        if term < 1e-16 * sum {
            break;
        }
    }
    sum
}

pub struct Converter {
    identity: bool,
    src_rate: f64,
    dst_rate: f64,
    step: f64,
    /// Kernel time units per input sample (twice the cutoff).
    scale: f64,
    /// Input samples either side of the output position.
    reach: f64,
    table: Vec<f64>,
    buf: Vec<f32>,
    /// Absolute input index of buf[0].
    base: i64,
    total_in: u64,
    next_out: u64,
}

impl Converter {
    pub fn new(src_rate: f64, dst_rate: f64) -> Self {
        let src_rate = if src_rate.is_finite() {
            src_rate.max(1.0)
        } else {
            48_000.0
        };
        let dst_rate = if dst_rate.is_finite() {
            dst_rate.max(1.0)
        } else {
            48_000.0
        };
        let lower_nyquist = 0.5 * src_rate.min(dst_rate);
        let scale = 2.0 * PASS * lower_nyquist / src_rate;
        let norm = bessel_i0(KAISER_BETA);
        let table = (0..=ZC * RES + 1)
            .map(|k| {
                let t = k as f64 / RES as f64;
                if t >= ZC as f64 {
                    return 0.0;
                }
                let sinc = if k == 0 {
                    1.0
                } else {
                    (std::f64::consts::PI * t).sin() / (std::f64::consts::PI * t)
                };
                let r = t / ZC as f64;
                sinc * bessel_i0(KAISER_BETA * (1.0 - r * r).sqrt()) / norm
            })
            .collect();
        Self {
            identity: src_rate == dst_rate,
            src_rate,
            dst_rate,
            step: src_rate / dst_rate,
            scale,
            reach: ZC as f64 / scale,
            table,
            buf: Vec::new(),
            base: 0,
            total_in: 0,
            next_out: 0,
        }
    }

    /// Frames the whole conversion produces from `in_frames` input frames.
    pub fn out_len(&self, in_frames: usize) -> usize {
        self.out_len_u64(in_frames as u64) as usize
    }

    fn out_len_u64(&self, in_frames: u64) -> u64 {
        if self.identity {
            return in_frames;
        }
        let exact = in_frames as f64 * self.dst_rate / self.src_rate;
        let near = exact.round();
        if (exact - near).abs() <= 1e-9 * exact.max(1.0) {
            near as u64
        } else {
            exact.ceil() as u64
        }
    }

    fn sample(&self, index: i64) -> f64 {
        if index < 0 || index >= self.total_in as i64 {
            return 0.0;
        }
        self.buf.get((index - self.base) as usize).map_or(0.0, |v| *v as f64)
    }

    fn convert_at(&self, j: u64) -> f32 {
        let pos = j as f64 * self.step;
        let lo = (pos - self.reach).ceil() as i64;
        let hi = (pos + self.reach).floor() as i64;
        let (mut acc, mut wsum) = (0.0_f64, 0.0_f64);
        for i in lo..=hi {
            let x = (pos - i as f64).abs() * self.scale * RES as f64;
            let k = x as usize;
            if k >= ZC * RES {
                continue;
            }
            let f = x - k as f64;
            let w = self.table[k] + (self.table[k + 1] - self.table[k]) * f;
            acc += self.sample(i) * w;
            wsum += w;
        }
        if wsum.abs() > 1e-9 {
            (acc / wsum) as f32
        } else {
            0.0
        }
    }

    /// Appends the output that `input` completes; the rest waits for more input or `flush`.
    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        if self.identity {
            out.extend_from_slice(input);
            self.total_in += input.len() as u64;
            self.next_out = self.total_in;
            return;
        }
        self.buf.extend_from_slice(input);
        self.total_in += input.len() as u64;
        out.reserve(self.out_len(input.len()) + 1);
        loop {
            let pos = self.next_out as f64 * self.step;
            if (pos + self.reach).floor() as i64 >= self.total_in as i64 {
                break;
            }
            let v = self.convert_at(self.next_out);
            out.push(v);
            self.next_out += 1;
        }
        let keep = ((self.next_out as f64 * self.step - self.reach).ceil() as i64).max(self.base);
        let gone = ((keep - self.base) as usize).min(self.buf.len());
        self.buf.drain(..gone);
        self.base += gone as i64;
    }

    /// Appends the tail (the input is taken to continue as silence) and resets for a new stream.
    pub fn flush(&mut self, out: &mut Vec<f32>) {
        let end = self.out_len_u64(self.total_in);
        while self.next_out < end {
            let v = self.convert_at(self.next_out);
            out.push(v);
            self.next_out += 1;
        }
        self.buf.clear();
        self.base = 0;
        self.total_in = 0;
        self.next_out = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f64, rate: f64, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| (std::f64::consts::TAU * hz * i as f64 / rate).sin() as f32)
            .collect()
    }

    fn convert(c: &mut Converter, x: &[f32], chunk: usize) -> Vec<f32> {
        let mut out = Vec::new();
        for part in x.chunks(chunk) {
            c.process(part, &mut out);
        }
        c.flush(&mut out);
        out
    }

    /// Least-squares amplitude and residual rms of `hz` in y[a..b] at `rate`.
    fn fit(y: &[f32], rate: f64, hz: f64, a: usize, b: usize) -> (f64, f64) {
        let w = std::f64::consts::TAU * hz / rate;
        let (mut ss, mut cc, mut sc, mut ys, mut yc) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for (i, v) in y.iter().enumerate().take(b).skip(a) {
            let (s, c) = (w * i as f64).sin_cos();
            ss += s * s;
            cc += c * c;
            sc += s * c;
            ys += *v as f64 * s;
            yc += *v as f64 * c;
        }
        let det = ss * cc - sc * sc;
        let (p, q) = ((ys * cc - yc * sc) / det, (yc * ss - ys * sc) / det);
        let mut res = 0.0;
        for (i, v) in y.iter().enumerate().take(b).skip(a) {
            let (s, c) = (w * i as f64).sin_cos();
            let e = *v as f64 - p * s - q * c;
            res += e * e;
        }
        ((p * p + q * q).sqrt(), (res / (b - a) as f64).sqrt())
    }

    #[test]
    fn a_1_khz_sine_survives_48k_to_44k_and_back() {
        let x = tone(1000.0, 48_000.0, 96_000);
        let mut down = Converter::new(48_000.0, 44_100.0);
        let mid = convert(&mut down, &x, 4096);
        assert_eq!(mid.len(), 88_200);
        let (amp, res) = fit(&mid, 44_100.0, 1000.0, 3000, 85_000);
        assert!((20.0 * amp.log10()).abs() < 0.01, "amplitude {amp}");
        assert!(res < 1e-4, "residual {res}");
        let mut up = Converter::new(44_100.0, 48_000.0);
        let back = convert(&mut up, &mid, 4096);
        assert_eq!(back.len(), 96_000);
        let (amp, res) = fit(&back, 48_000.0, 1000.0, 3000, 93_000);
        assert!((20.0 * amp.log10()).abs() < 0.01, "amplitude {amp}");
        assert!(res < 1e-4, "residual {res}");
    }

    #[test]
    fn chunked_processing_is_bit_identical_to_one_shot() {
        let mut state = 0x1234_5678u32;
        let x: Vec<f32> = (0..20_000)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                (state >> 8) as f32 / 8_388_608.0 - 1.0
            })
            .collect();
        for (src, dst) in [
            (48_000.0, 44_100.0),
            (44_100.0, 48_000.0),
            (48_000.0, 32_000.0),
            (8_000.0, 48_000.0),
        ] {
            let mut c = Converter::new(src, dst);
            let one = convert(&mut c, &x, x.len());
            assert_eq!(one.len(), c.out_len(x.len()), "{src} -> {dst}");
            for chunk in [1, 127, 4096] {
                let got = convert(&mut c, &x, chunk);
                assert_eq!(got.len(), one.len(), "{src} -> {dst} chunk {chunk}");
                assert!(
                    got.iter().zip(&one).all(|(a, b)| a.to_bits() == b.to_bits()),
                    "{src} -> {dst} chunk {chunk}"
                );
            }
        }
    }

    #[test]
    fn output_length_follows_the_rate_ratio_without_drift() {
        let c = Converter::new(48_000.0, 44_100.0);
        assert_eq!(c.out_len(0), 0);
        assert_eq!(c.out_len(48_000), 44_100);
        assert_eq!(c.out_len(48_000 * 60 * 30), 44_100 * 60 * 30);
        assert_eq!(c.out_len(1), 1);
        let same = Converter::new(44_100.0, 44_100.0);
        assert_eq!(same.out_len(12_345), 12_345);
        let x = tone(300.0, 44_100.0, 1000);
        let mut out = Vec::new();
        let mut s = Converter::new(44_100.0, 44_100.0);
        s.process(&x, &mut out);
        s.flush(&mut out);
        assert_eq!(out, x);
    }

    #[test]
    fn a_20_khz_tone_is_removed_when_converting_48k_to_32k() {
        let x = tone(20_000.0, 48_000.0, 48_000);
        let mut c = Converter::new(48_000.0, 32_000.0);
        let y = convert(&mut c, &x, 4096);
        assert_eq!(y.len(), 32_000);
        let body = &y[2000..30_000];
        let rms = (body.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / body.len() as f64).sqrt();
        let db = 20.0 * (rms / std::f64::consts::FRAC_1_SQRT_2).log10();
        assert!(db <= -90.0, "20 kHz left at {db} dB");
    }

    #[test]
    fn dc_in_gives_dc_out_in_both_directions() {
        for (src, dst) in [(48_000.0, 44_100.0), (44_100.0, 48_000.0), (96_000.0, 8_000.0)] {
            let mut c = Converter::new(src, dst);
            let y = convert(&mut c, &vec![0.5; 20_000], 1000);
            let from = 400.min(y.len() / 4);
            assert!(
                y[from..y.len() - from].iter().all(|v| (v - 0.5).abs() < 1e-6),
                "{src} -> {dst}"
            );
        }
    }
}
