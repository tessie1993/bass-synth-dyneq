//! WAV files: 8/16/24/32-bit integer and 32/64-bit float PCM in, any channel count mixed to mono;
//! 16/24/32-bit integer or 32-bit float out. Unknown chunks are skipped; the `clm ` chunk of
//! wavetable files gives the frame size.

use alloc::vec::Vec;

/// Frame size of a wavetable file without a `clm ` chunk.
pub const DEFAULT_FRAME_SIZE: usize = 2048;

#[derive(Clone, Debug, PartialEq)]
pub struct Wav {
    pub sample_rate: u32,
    pub channels: u16,
    /// Channels averaged, -1..1 full scale.
    pub pcm: Vec<f32>,
    /// Samples per wavetable frame (`clm ` chunk, else 2048).
    pub frame_size: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SampleFormat {
    Int16,
    Int24,
    Int32,
    Float32,
}

impl SampleFormat {
    pub fn from_code(code: u32) -> Option<Self> {
        match code {
            16 => Some(Self::Int16),
            24 => Some(Self::Int24),
            32 => Some(Self::Int32),
            3 => Some(Self::Float32),
            _ => None,
        }
    }

    fn bytes(self) -> usize {
        match self {
            Self::Int16 => 2,
            Self::Int24 => 3,
            Self::Int32 | Self::Float32 => 4,
        }
    }
}

const NOT_WAV: &str = "Not a WAV file";
const UNSUPPORTED: &str = "Unsupported WAV encoding";
const NO_DATA: &str = "WAV has no audio data";

fn u16_at(b: &[u8], o: usize) -> Option<u16> {
    b.get(o..o + 2).map(|s| u16::from_le_bytes([s[0], s[1]]))
}

fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    b.get(o..o + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

#[derive(Clone, Copy)]
enum Enc {
    U8,
    I16,
    I24,
    I32,
    F32,
    F64,
}

impl Enc {
    fn bytes(self) -> usize {
        match self {
            Enc::U8 => 1,
            Enc::I16 => 2,
            Enc::I24 => 3,
            Enc::I32 | Enc::F32 => 4,
            Enc::F64 => 8,
        }
    }

    fn read(self, s: &[u8]) -> f32 {
        match self {
            Enc::U8 => (s[0] as f32 - 128.0) / 128.0,
            Enc::I16 => i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.0,
            Enc::I24 => (i32::from_le_bytes([0, s[0], s[1], s[2]]) >> 8) as f32 / 8_388_608.0,
            Enc::I32 => (i32::from_le_bytes([s[0], s[1], s[2], s[3]]) as f64 / 2_147_483_648.0) as f32,
            Enc::F32 => f32::from_le_bytes([s[0], s[1], s[2], s[3]]),
            Enc::F64 => f64::from_le_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]) as f32,
        }
    }
}

struct Fmt {
    enc: Enc,
    channels: u16,
    sample_rate: u32,
}

fn read_fmt(b: &[u8], body: usize, size: usize) -> Result<Fmt, &'static str> {
    if size < 16 {
        return Err(UNSUPPORTED);
    }
    let field = |o: usize| u16_at(b, body + o).ok_or(NOT_WAV);
    let mut format = field(0)?;
    let channels = field(2)?;
    let sample_rate = u32_at(b, body + 4).ok_or(NOT_WAV)?;
    let bits = field(14)?;
    if format == 0xfffe && size >= 26 {
        format = field(24)?;
    }
    let enc = match (format, bits) {
        (1, 8) => Enc::U8,
        (1, 16) => Enc::I16,
        (1, 24) => Enc::I24,
        (1, 32) => Enc::I32,
        (3, 32) => Enc::F32,
        (3, 64) => Enc::F64,
        _ => return Err(UNSUPPORTED),
    };
    if channels == 0 {
        return Err(UNSUPPORTED);
    }
    Ok(Fmt {
        enc,
        channels,
        sample_rate,
    })
}

/// Number after `<!>` in a `clm ` chunk ("<!>2048 01000000 wavetable ...").
fn clm_frame_size(text: &[u8]) -> Option<usize> {
    let at = text.windows(3).position(|w| w == b"<!>")? + 3;
    let digits: Vec<u8> = text[at..]
        .iter()
        .copied()
        .take_while(u8::is_ascii_digit)
        .take(6)
        .collect();
    let n = core::str::from_utf8(&digits).ok()?.parse::<usize>().ok()?;
    (1..=65536).contains(&n).then_some(n)
}

pub fn decode(b: &[u8]) -> Result<Wav, &'static str> {
    if b.len() < 12 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return Err(NOT_WAV);
    }
    let mut pos = 12;
    let (mut fmt, mut data, mut frame_size) = (None, None, DEFAULT_FRAME_SIZE);
    while pos + 8 <= b.len() {
        let id = &b[pos..pos + 4];
        let size = u32_at(b, pos + 4).ok_or(NOT_WAV)? as usize;
        let body = pos + 8;
        match id {
            b"fmt " => fmt = Some(read_fmt(b, body, size)?),
            b"data" if data.is_none() => data = Some((body, size.min(b.len() - body))),
            b"clm " => {
                let end = body.saturating_add(size).min(b.len());
                frame_size = clm_frame_size(&b[body..end]).unwrap_or(DEFAULT_FRAME_SIZE);
            }
            _ => {}
        }
        pos = body.saturating_add(size).saturating_add(size & 1);
    }
    let (Some(f), Some((at, len))) = (fmt, data) else {
        return Err(NO_DATA);
    };
    let step = f.enc.bytes();
    let frame = step * f.channels as usize;
    let mut pcm = Vec::with_capacity(len / frame);
    for s in b[at..at + len].chunks_exact(frame) {
        let sum: f32 = s.chunks_exact(step).map(|c| f.enc.read(c)).sum();
        pcm.push(sum / f.channels as f32);
    }
    Ok(Wav {
        sample_rate: f.sample_rate,
        channels: f.channels,
        pcm,
        frame_size,
    })
}

/// JS `Math.round`: halves toward +infinity.
fn js_round(v: f64) -> f64 {
    let r = (v + 0.5).floor();
    if r - v > 0.5 {
        r - 1.0
    } else {
        r
    }
}

fn put_int(out: &mut Vec<u8>, v: f32, f: SampleFormat) {
    let scale = match f {
        SampleFormat::Int16 => 32767.0,
        SampleFormat::Int24 => 8_388_607.0,
        _ => 2_147_483_647.0,
    };
    let x = if v.is_nan() {
        0
    } else {
        js_round((v as f64).clamp(-1.0, 1.0) * scale) as i32
    };
    out.extend_from_slice(&x.to_le_bytes()[..f.bytes()]);
}

/// Header of the file `encode` writes for `frames` frames; the data bytes follow it, then one
/// zero byte when the data length is odd. Written last at offset 0 once the frame count is known.
pub fn header(channels: u16, sample_rate: u32, f: SampleFormat, frames: u64) -> Vec<u8> {
    let ch = channels.max(1) as u64;
    let data_len = frames * ch * f.bytes() as u64;
    let float = f == SampleFormat::Float32;
    let fmt_len: u32 = if float { 18 } else { 16 };
    let fact_len = if float { 12 } else { 0 };
    let riff_len = 4 + (8 + fmt_len as u64) + fact_len + 8 + data_len + (data_len & 1);
    let mut out = Vec::with_capacity(if float { 58 } else { 44 });
    let u16s = |o: &mut Vec<u8>, v: u16| o.extend_from_slice(&v.to_le_bytes());
    let u32s = |o: &mut Vec<u8>, v: u32| o.extend_from_slice(&v.to_le_bytes());
    out.extend_from_slice(b"RIFF");
    u32s(&mut out, riff_len as u32);
    out.extend_from_slice(b"WAVEfmt ");
    u32s(&mut out, fmt_len);
    u16s(&mut out, if float { 3 } else { 1 });
    u16s(&mut out, ch as u16);
    u32s(&mut out, sample_rate);
    u32s(&mut out, sample_rate * (ch as usize * f.bytes()) as u32);
    u16s(&mut out, (ch as usize * f.bytes()) as u16);
    u16s(&mut out, 8 * f.bytes() as u16);
    if float {
        u16s(&mut out, 0);
        out.extend_from_slice(b"fact");
        u32s(&mut out, 4);
        u32s(&mut out, frames as u32);
    }
    out.extend_from_slice(b"data");
    u32s(&mut out, data_len as u32);
    out
}

/// Channels (the first one sets the length; missing samples are silence) -> WAV file bytes.
pub fn encode(channels: &[&[f32]], sample_rate: u32, f: SampleFormat) -> Vec<u8> {
    let n = channels.first().map_or(0, |c| c.len());
    let ch = channels.len().max(1);
    let data_len = n * ch * f.bytes();
    let mut out = header(ch as u16, sample_rate, f, n as u64);
    out.reserve(data_len + (data_len & 1));
    let float = f == SampleFormat::Float32;
    for i in 0..n {
        for c in 0..ch {
            let v = channels.get(c).and_then(|s| s.get(i)).copied().unwrap_or(0.0);
            if float {
                out.extend_from_slice(&(if v.is_nan() { 0.0 } else { v }).to_le_bytes());
            } else {
                put_int(&mut out, v, f);
            }
        }
    }
    if data_len & 1 == 1 {
        out.push(0);
    }
    out
}

/// Seeded xorshift generator for TPDF dither, carried across `append` calls so chunked and
/// one-shot output are identical.
#[derive(Clone, Debug)]
pub struct DitherState {
    state: u32,
    enabled: bool,
}

impl DitherState {
    /// Dither of +-1 LSB (triangular) on integer formats.
    pub fn new(seed: u32) -> Self {
        Self {
            state: if seed == 0 { 0x9e37_79b9 } else { seed },
            enabled: true,
        }
    }

    /// Plain rounding, exactly what `encode` does.
    pub fn off() -> Self {
        Self {
            state: 1,
            enabled: false,
        }
    }

    fn next_unit(&mut self) -> f64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.state = x;
        (x >> 8) as f64 / 16_777_216.0
    }

    /// Triangular noise in (-1, 1) LSB.
    fn tpdf(&mut self) -> f64 {
        let a = self.next_unit();
        a - self.next_unit()
    }
}

fn put_int_dithered(out: &mut Vec<u8>, v: f32, f: SampleFormat, dither: &mut DitherState) {
    if !dither.enabled || f == SampleFormat::Float32 {
        return put_int(out, v, f);
    }
    let scale = match f {
        SampleFormat::Int16 => 32767.0,
        SampleFormat::Int24 => 8_388_607.0,
        _ => 2_147_483_647.0,
    };
    let v = if v.is_nan() { 0.0 } else { v as f64 };
    let x = js_round(v.clamp(-1.0, 1.0) * scale + dither.tpdf()).clamp(-scale, scale) as i32;
    out.extend_from_slice(&x.to_le_bytes()[..f.bytes()]);
}

/// Appends one chunk of planar float as interleaved bytes (no header, no odd-length pad byte).
/// Integer formats get TPDF dither when `dither` is enabled; float is written exactly.
pub fn append(out: &mut Vec<u8>, channels: &[&[f32]], f: SampleFormat, dither: &mut DitherState) {
    let n = channels.first().map_or(0, |c| c.len());
    let ch = channels.len().max(1);
    out.reserve(n * ch * f.bytes());
    let float = f == SampleFormat::Float32;
    for i in 0..n {
        for c in 0..ch {
            let v = channels.get(c).and_then(|s| s.get(i)).copied().unwrap_or(0.0);
            if float {
                out.extend_from_slice(&(if v.is_nan() { 0.0 } else { v }).to_le_bytes());
            } else {
                put_int_dithered(out, v, f, dither);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use alloc::vec;

    fn chunk(id: &[u8], body: &[u8]) -> Vec<u8> {
        let mut v = id.to_vec();
        v.extend_from_slice(&(body.len() as u32).to_le_bytes());
        v.extend_from_slice(body);
        if body.len() & 1 == 1 {
            v.push(0);
        }
        v
    }

    fn riff(chunks: &[Vec<u8>]) -> Vec<u8> {
        let body: Vec<u8> = chunks.concat();
        let mut v = b"RIFF".to_vec();
        v.extend_from_slice(&(4 + body.len() as u32).to_le_bytes());
        v.extend_from_slice(b"WAVE");
        v.extend_from_slice(&body);
        v
    }

    fn fmt(format: u16, ch: u16, rate: u32, bits: u16) -> Vec<u8> {
        let mut v = vec![];
        v.extend_from_slice(&format.to_le_bytes());
        v.extend_from_slice(&ch.to_le_bytes());
        v.extend_from_slice(&rate.to_le_bytes());
        v.extend_from_slice(&(rate * (ch * bits / 8) as u32).to_le_bytes());
        v.extend_from_slice(&(ch * bits / 8).to_le_bytes());
        v.extend_from_slice(&bits.to_le_bytes());
        chunk(b"fmt ", &v)
    }

    #[test]
    fn round_trips_every_output_format() {
        let l = [0.0f32, 0.5, -0.5, 1.0, -1.0, 0.25];
        let r = [0.1f32, -0.1, 0.2, -0.2, 0.3, -0.3];
        for (f, tol) in [
            (SampleFormat::Int16, 1e-4),
            (SampleFormat::Int24, 1e-6),
            (SampleFormat::Int32, 1e-8),
            (SampleFormat::Float32, 0.0),
        ] {
            let mono = decode(&encode(&[&l], 44100, f)).unwrap();
            assert_eq!((mono.sample_rate, mono.channels, mono.frame_size), (44100, 1, 2048));
            assert!(
                mono.pcm.iter().zip(l).all(|(a, b)| (a - b).abs() <= tol + 3e-5),
                "{f:?} {:?}",
                mono.pcm
            );
            let st = decode(&encode(&[&l, &r], 48000, f)).unwrap();
            assert_eq!(st.channels, 2);
            assert!(st
                .pcm
                .iter()
                .zip(l.iter().zip(r))
                .all(|(a, (x, y))| (a - (x + y) / 2.0).abs() <= tol + 3e-5));
        }
    }

    #[test]
    fn encodes_like_the_js_16_bit_writer() {
        let out = encode(&[&[0.5, -2.0, f32::NAN], &[0.25]], 44100, SampleFormat::Int16);
        assert_eq!(&out[..4], b"RIFF");
        assert_eq!(u32_at(&out, 4), Some(36 + 12));
        assert_eq!(out.len(), 44 + 12);
        let s = |i: usize| i16::from_le_bytes([out[44 + 2 * i], out[45 + 2 * i]]);
        assert_eq!([s(0), s(1), s(2), s(3), s(4), s(5)], [16384, 8192, -32767, 0, 0, 0]);
        let odd = encode(&[&[0.1]], 8000, SampleFormat::Int24);
        assert_eq!(odd.len() % 2, 0);
        assert_eq!(decode(&odd).unwrap().pcm.len(), 1);
    }

    #[test]
    fn reads_odd_layouts() {
        let pcm16: Vec<u8> = [1000i16, -1000, 2000, -2000]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let w = decode(&riff(&[
            chunk(b"LIST", b"abc"),
            chunk(b"data", &pcm16),
            fmt(1, 2, 22050, 16),
        ]))
        .unwrap();
        assert_eq!((w.sample_rate, w.pcm.len()), (22050, 2));
        assert!(w.pcm.iter().all(|v| v.abs() < 1e-6));
        let mut ext = vec![];
        ext.extend_from_slice(&0xfffeu16.to_le_bytes());
        ext.extend_from_slice(&1u16.to_le_bytes());
        ext.extend_from_slice(&96000u32.to_le_bytes());
        ext.extend_from_slice(&[0; 6]);
        ext.extend_from_slice(&32u16.to_le_bytes());
        ext.extend_from_slice(&[22, 0, 32, 0, 0, 0, 0, 0, 3, 0]);
        ext.extend_from_slice(&[0; 14]);
        let w = decode(&riff(&[chunk(b"fmt ", &ext), chunk(b"data", &0.75f32.to_le_bytes())])).unwrap();
        assert_eq!(w.pcm, [0.75]);
        let u8s = decode(&riff(&[fmt(1, 1, 8000, 8), chunk(b"data", &[0, 128, 255])])).unwrap();
        assert_eq!(u8s.pcm, [-1.0, 0.0, 127.0 / 128.0]);
        let i24 = decode(&riff(&[
            fmt(1, 1, 8000, 24),
            chunk(b"data", &[0, 0, 0x80, 0xff, 0xff, 0x7f]),
        ]))
        .unwrap();
        assert_eq!(i24.pcm, [-1.0, 8_388_607.0 / 8_388_608.0]);
        let f64s = decode(&riff(&[
            fmt(3, 1, 8000, 64),
            chunk(b"data", &(-0.125f64).to_le_bytes()),
        ]))
        .unwrap();
        assert_eq!(f64s.pcm, [-0.125]);
    }

    #[test]
    fn reads_the_wavetable_frame_size() {
        let clm = chunk(b"clm ", b"<!>1024 10000000 wavetable (www.xferrecords.com)");
        let w = decode(&riff(&[fmt(3, 1, 44100, 32), clm, chunk(b"data", &[0; 8])])).unwrap();
        assert_eq!(w.frame_size, 1024);
        let bad = chunk(b"clm ", b"<!>banana");
        assert_eq!(
            decode(&riff(&[fmt(3, 1, 44100, 32), bad, chunk(b"data", &[0; 8])]))
                .unwrap()
                .frame_size,
            2048
        );
        assert_eq!(clm_frame_size(b"<!>0 x"), None);
    }

    #[test]
    fn rejects_bad_files_without_panicking() {
        assert_eq!(decode(b"RIFF"), Err(NOT_WAV));
        assert_eq!(decode(&riff(&[fmt(1, 1, 8000, 16)])), Err(NO_DATA));
        assert_eq!(
            decode(&riff(&[fmt(2, 1, 8000, 4), chunk(b"data", &[1, 2])])),
            Err(UNSUPPORTED)
        );
        assert_eq!(
            decode(&riff(&[fmt(1, 0, 8000, 16), chunk(b"data", &[1, 2])])),
            Err(UNSUPPORTED)
        );
        let good = encode(&[&[0.1, 0.2, 0.3], &[0.3, 0.2, 0.1]], 44100, SampleFormat::Int24);
        for n in 0..good.len() {
            let _ = decode(&good[..n]);
        }
        let mut huge = good.clone();
        huge[40..44].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(decode(&huge).unwrap().pcm.len(), 3);
    }

    #[test]
    fn reads_bundled_and_imported_wav_files() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/packs");
        let mut stack = vec![root];
        stack.extend(std::env::var_os("WAV_CORPUS").map(std::path::PathBuf::from));
        let (mut count, mut tables) = (0, 0);
        while let Some(d) = stack.pop() {
            let Ok(list) = std::fs::read_dir(&d) else { continue };
            for e in list.flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "wav") {
                    let w = decode(&std::fs::read(&p).unwrap()).unwrap_or_else(|e| panic!("{p:?}: {e}"));
                    assert!(w.sample_rate > 0 && !w.pcm.is_empty(), "{p:?}");
                    if std::fs::read(&p).unwrap().windows(4).any(|c| c == b"clm ") {
                        assert_eq!(w.pcm.len() % w.frame_size, 0, "{p:?}");
                        tables += 1;
                    }
                    count += 1;
                }
            }
        }
        std::println!("decoded {count} WAV files, {tables} with a clm chunk");
    }

    fn sine(n: usize, hz: f64, amp: f64) -> Vec<f32> {
        (0..n)
            .map(|i| (amp * (core::f64::consts::TAU * hz * i as f64 / 48_000.0).sin()) as f32)
            .collect()
    }

    fn streamed(
        l: &[f32],
        r: &[f32],
        sizes: &[usize],
        f: SampleFormat,
        seed: Option<u32>,
    ) -> Vec<u8> {
        let mut dither = seed.map_or_else(DitherState::off, DitherState::new);
        let mut data = Vec::new();
        let (mut at, mut k) = (0, 0);
        while at < l.len() {
            let end = (at + sizes[k % sizes.len()]).min(l.len());
            append(&mut data, &[&l[at..end], &r[at..end]], f, &mut dither);
            at = end;
            k += 1;
        }
        if data.len() & 1 == 1 {
            data.push(0);
        }
        let mut file = header(2, 48_000, f, l.len() as u64);
        file.extend_from_slice(&data);
        file
    }

    #[test]
    fn streamed_chunks_equal_the_one_shot_encode_byte_for_byte() {
        let l = sine(3001, 441.0, 0.8);
        let r = sine(3001, 1234.0, 0.3);
        for f in [SampleFormat::Float32, SampleFormat::Int24, SampleFormat::Int16] {
            let one = encode(&[&l, &r], 48_000, f);
            for sizes in [&[1usize][..], &[7], &[127, 3, 1000], &[2999], &[5000]] {
                assert_eq!(streamed(&l, &r, sizes, f, None), one, "{f:?} {sizes:?}");
            }
        }
        let mono = sine(1001, 300.0, 0.5);
        let one = encode(&[&mono], 44_100, SampleFormat::Int24);
        let mut data = Vec::new();
        for c in mono.chunks(333) {
            append(&mut data, &[c], SampleFormat::Int24, &mut DitherState::off());
        }
        data.push(0);
        let mut file = header(1, 44_100, SampleFormat::Int24, 1001);
        file.extend_from_slice(&data);
        assert_eq!(file, one);
    }

    #[test]
    fn dithered_chunks_equal_the_one_shot_for_the_same_seed() {
        let l = sine(4000, 997.0, 0.5);
        let one = streamed(&l, &l, &[4000], SampleFormat::Int16, Some(7));
        for sizes in [&[1usize][..], &[127], &[13, 1000, 3]] {
            assert_eq!(streamed(&l, &l, sizes, SampleFormat::Int16, Some(7)), one);
        }
        assert_ne!(streamed(&l, &l, &[4000], SampleFormat::Int16, Some(8)), one);
        assert_ne!(encode(&[&l, &l], 48_000, SampleFormat::Int16), one);
    }

    #[test]
    fn streamed_files_decode_float_exactly_and_24_bit_within_one_lsb() {
        let l = sine(5000, 523.0, 0.4);
        let float = decode(&streamed(&l, &l, &[127, 1], SampleFormat::Float32, None)).unwrap();
        assert_eq!(float.pcm, l);
        let lsb = 1.0 / 8_388_608.0;
        let worst = |pcm: &[f32]| {
            pcm.iter()
                .zip(&l)
                .fold(0.0f64, |m, (a, b)| m.max((*a as f64 - *b as f64).abs()))
        };
        let plain = decode(&streamed(&l, &l, &[999], SampleFormat::Int24, None)).unwrap();
        assert!(worst(&plain.pcm) <= lsb, "worst {}", worst(&plain.pcm));
        let dithered = decode(&streamed(&l, &l, &[999], SampleFormat::Int24, Some(3))).unwrap();
        assert!(worst(&dithered.pcm) <= 2.0 * lsb);
    }

    #[test]
    fn sixteen_bit_dither_error_is_bounded_and_uncorrelated_with_the_signal() {
        let x = sine(48_000, 997.0, 0.5);
        let mut dither = DitherState::new(12345);
        let mut bytes = Vec::new();
        for c in x.chunks(1000) {
            append(&mut bytes, &[c], SampleFormat::Int16, &mut dither);
        }
        assert_eq!(bytes.len(), 96_000);
        let err: Vec<f64> = x
            .iter()
            .zip(bytes.chunks_exact(2))
            .map(|(v, b)| i16::from_le_bytes([b[0], b[1]]) as f64 - *v as f64 * 32767.0)
            .collect();
        let worst = err.iter().fold(0.0f64, |m, e| m.max(e.abs()));
        assert!(worst <= 1.5 + 1e-6, "worst error {worst} LSB");
        let n = x.len() as f64;
        let mean_e = err.iter().sum::<f64>() / n;
        let mean_x = x.iter().map(|v| *v as f64).sum::<f64>() / n;
        let (mut cov, mut var_e, mut var_x) = (0.0, 0.0, 0.0);
        for (e, v) in err.iter().zip(&x) {
            let (de, dx) = (e - mean_e, *v as f64 - mean_x);
            cov += de * dx;
            var_e += de * de;
            var_x += dx * dx;
        }
        let corr = cov / (var_e * var_x).sqrt();
        assert!(corr.abs() < 0.02, "correlation {corr}");
        assert!(var_e / n > 0.15, "dither noise missing");
    }

    #[test]
    fn a_header_written_last_carries_the_right_fields() {
        let l = sine(1001, 100.0, 0.5);
        let mut data = Vec::new();
        append(&mut data, &[&l], SampleFormat::Int24, &mut DitherState::off());
        data.push(0);
        let mut file = vec![0u8; 44];
        file.extend_from_slice(&data);
        let h = header(1, 44_100, SampleFormat::Int24, 1001);
        assert_eq!(h.len(), 44);
        file[..44].copy_from_slice(&h);
        assert_eq!(&file[..4], b"RIFF");
        assert_eq!(u32_at(&file, 4), Some(file.len() as u32 - 8));
        assert_eq!(u32_at(&file, 24), Some(44_100));
        assert_eq!(u32_at(&file, 28), Some(44_100 * 3));
        assert_eq!((u16_at(&file, 20), u16_at(&file, 22)), (Some(1), Some(1)));
        assert_eq!((u16_at(&file, 32), u16_at(&file, 34)), (Some(3), Some(24)));
        assert_eq!(u32_at(&file, 40), Some(3003));
        assert_eq!(decode(&file).unwrap().pcm.len(), 1001);
        let f = header(2, 48_000, SampleFormat::Float32, 10);
        assert_eq!(f.len(), 58);
        assert_eq!(u32_at(&f, 46), Some(10));
        assert_eq!(u32_at(&f, 54), Some(80));
        assert_eq!(u32_at(&f, 4), Some(50 + 80));
    }
}
