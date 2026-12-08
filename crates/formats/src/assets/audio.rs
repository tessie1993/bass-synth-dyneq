//! Audio files in: WAV (8/16/24/32-bit integer, 32/64-bit float, extensible), AIFF / AIFC
//! (big- and little-endian integer, 32/64-bit float) and FLAC. Keeps the first two channels apart
//! (the stereo rules need them), the wavetable `clm ` frame size and interpolation code and the
//! root note of a sampler chunk. At most `MAX_FRAMES` frames are decoded; the rest is reported as cut.

use super::flac;
use alloc::vec::Vec;

/// Longest audio decoded, in frames (about 95 s at 44.1 kHz).
pub const MAX_FRAMES: usize = 1 << 22;
/// Channels kept apart; the others are dropped.
pub const KEEP_CHANNELS: usize = 2;
const MIN_RATE: u32 = 1000;
const MAX_RATE: u32 = 768_000;

pub const NOT_AUDIO: &str = "Not an audio file this synth reads";
pub const UNSUPPORTED: &str = "Unsupported audio encoding";
pub const NO_DATA: &str = "The audio file holds no sound data";
pub const BAD_RATE: &str = "Unsupported sample rate";

#[derive(Clone, Debug, PartialEq)]
pub struct Audio {
    pub rate: u32,
    /// Channels in the file.
    pub channels: usize,
    /// The first `KEEP_CHANNELS` channels, each `frames()` long, -1..1 full scale.
    pub data: Vec<Vec<f32>>,
    /// Frame size from a wavetable `clm ` chunk.
    pub clm: Option<usize>,
    /// The digit after the frame size in a `clm ` chunk: how the file's frames are interpolated.
    pub clm_interp: Option<u8>,
    /// MIDI root note from a sampler or instrument chunk.
    pub root: Option<u8>,
    /// First loop of a WAV sampler chunk: start and end frame, the end frame played too.
    pub loops: Option<(u32, u32)>,
    /// Longer than `MAX_FRAMES`: only the start was decoded.
    pub truncated: bool,
}

impl Audio {
    pub fn frames(&self) -> usize {
        self.data.first().map_or(0, Vec::len)
    }

    /// The left channel, or the right one when asked for and present.
    pub fn channel(&self, right: bool) -> &[f32] {
        let i = usize::from(right && self.data.len() > 1);
        self.data.get(i).map_or(&[][..], Vec::as_slice)
    }

    /// The kept channels averaged.
    pub fn mono(&self) -> Vec<f32> {
        match self.data.len() {
            0 => Vec::new(),
            1 => self.data[0].clone(),
            n => (0..self.frames())
                .map(|i| self.data.iter().map(|c| c[i]).sum::<f32>() / n as f32)
                .collect(),
        }
    }

    pub fn seconds(&self) -> f64 {
        self.frames() as f64 / self.rate.max(1) as f64
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Enc {
    U8,
    S8,
    I16,
    I24,
    I32,
    F32,
    F64,
}

impl Enc {
    pub(crate) fn bytes(self) -> usize {
        match self {
            Enc::U8 | Enc::S8 => 1,
            Enc::I16 => 2,
            Enc::I24 => 3,
            Enc::I32 | Enc::F32 => 4,
            Enc::F64 => 8,
        }
    }

    /// One sample from exactly `bytes()` bytes; non-finite floats read as silence.
    fn read(self, s: &[u8], big: bool) -> f32 {
        let mut b = [0u8; 8];
        let n = self.bytes();
        for (i, v) in s.iter().take(n).enumerate() {
            b[if big { n - 1 - i } else { i }] = *v;
        }
        let v = match self {
            Enc::U8 => (b[0] as f32 - 128.0) / 128.0,
            Enc::S8 => b[0] as i8 as f32 / 128.0,
            Enc::I16 => i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0,
            Enc::I24 => (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f32 / 8_388_608.0,
            Enc::I32 => (i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64 / 2_147_483_648.0) as f32,
            Enc::F32 => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            Enc::F64 => f64::from_le_bytes(b) as f32,
        };
        if v.is_finite() {
            v.clamp(-8.0, 8.0)
        } else {
            0.0
        }
    }
}

pub(crate) fn le16(b: &[u8], o: usize) -> u16 {
    b.get(o..o + 2).map_or(0, |s| u16::from_le_bytes([s[0], s[1]]))
}

pub(crate) fn le32(b: &[u8], o: usize) -> u32 {
    b.get(o..o + 4)
        .map_or(0, |s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn be16(b: &[u8], o: usize) -> u16 {
    b.get(o..o + 2).map_or(0, |s| u16::from_be_bytes([s[0], s[1]]))
}

fn be32(b: &[u8], o: usize) -> u32 {
    b.get(o..o + 4)
        .map_or(0, |s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}

/// Interleaved frames -> the first `KEEP_CHANNELS` channels (at most `max` frames) and whether more followed.
fn deinterleave(raw: &[u8], enc: Enc, big: bool, channels: usize, max: usize) -> (Vec<Vec<f32>>, bool) {
    let step = enc.bytes();
    let frame = step * channels.max(1);
    let total = raw.len() / frame;
    let n = total.min(max);
    let keep = channels.clamp(1, KEEP_CHANNELS);
    let mut out: Vec<Vec<f32>> = (0..keep).map(|_| Vec::with_capacity(n)).collect();
    for f in raw.chunks_exact(frame).take(n) {
        for (c, ch) in out.iter_mut().enumerate() {
            ch.push(enc.read(&f[c * step..(c + 1) * step], big));
        }
    }
    (out, total > n)
}

fn check_rate(rate: u32) -> Result<u32, &'static str> {
    if (MIN_RATE..=MAX_RATE).contains(&rate) {
        Ok(rate)
    } else {
        Err(BAD_RATE)
    }
}

/// Number after `<!>` in a `clm ` chunk ("<!>2048 01000000 wavetable ...").
pub fn clm_frame_size(text: &[u8]) -> Option<usize> {
    let at = text.windows(3).position(|w| w == b"<!>")? + 3;
    let digits: Vec<u8> = text
        .get(at..)?
        .iter()
        .copied()
        .take_while(u8::is_ascii_digit)
        .take(6)
        .collect();
    let n = core::str::from_utf8(&digits).ok()?.parse::<usize>().ok()?;
    (1..=65536).contains(&n).then_some(n)
}

/// First digit of the field after the frame size in a `clm ` chunk ("<!>2048 01000000 ..." gives 0).
pub fn clm_interp(text: &[u8]) -> Option<u8> {
    let at = text.windows(3).position(|w| w == b"<!>")? + 3;
    let rest = text.get(at..)?;
    let size = rest.iter().take_while(|c| c.is_ascii_digit()).count();
    let rest = &rest[size..];
    let gap = rest.iter().take_while(|&&c| c == b' ').count();
    if size == 0 || gap == 0 {
        return None;
    }
    rest.get(gap).filter(|c| c.is_ascii_digit()).map(|c| c - b'0')
}

fn wav(b: &[u8], max: usize) -> Result<Audio, &'static str> {
    let mut pos = 12;
    let mut fmt: Option<(Enc, usize, u32)> = None;
    let mut data: Option<&[u8]> = None;
    let (mut clm, mut clm_mode, mut root, mut loops) = (None, None, None, None);
    while pos + 8 <= b.len() {
        let id = &b[pos..pos + 4];
        let size = le32(b, pos + 4) as usize;
        let body = pos + 8;
        let chunk = &b[body..body.saturating_add(size).min(b.len())];
        match id {
            b"fmt " => fmt = Some(wav_fmt(chunk)?),
            b"data" if data.is_none() => data = Some(chunk),
            b"clm " => {
                clm = clm_frame_size(chunk);
                clm_mode = clm_interp(chunk);
            }
            b"smpl" if chunk.len() >= 16 => {
                let n = le32(chunk, 12);
                if n < 128 {
                    root = Some(n as u8);
                }
                // RIFF smpl: loop count at 28, 24-byte loops from 36 (id, type, start, end, fraction, count)
                if le32(chunk, 28) > 0 && chunk.len() >= 60 {
                    let (start, end) = (le32(chunk, 44), le32(chunk, 48));
                    if end > start {
                        loops = Some((start, end));
                    }
                }
            }
            b"inst" => {
                if let Some(&n) = chunk.first().filter(|n| **n < 128) {
                    root = Some(n);
                }
            }
            _ => {}
        }
        pos = body.saturating_add(size).saturating_add(size & 1);
    }
    let (Some((enc, channels, rate)), Some(raw)) = (fmt, data) else {
        return Err(NO_DATA);
    };
    let rate = check_rate(rate)?;
    let (data, truncated) = deinterleave(raw, enc, false, channels, max);
    if data[0].is_empty() {
        return Err(NO_DATA);
    }
    Ok(Audio {
        rate,
        channels,
        data,
        clm,
        clm_interp: clm_mode,
        root,
        loops,
        truncated,
    })
}

fn wav_fmt(c: &[u8]) -> Result<(Enc, usize, u32), &'static str> {
    if c.len() < 16 {
        return Err(UNSUPPORTED);
    }
    let mut format = le16(c, 0);
    let channels = le16(c, 2) as usize;
    let rate = le32(c, 4);
    let bits = le16(c, 14);
    if format == 0xfffe && c.len() >= 26 {
        format = le16(c, 24);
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
    if channels == 0 || channels > 64 {
        return Err(UNSUPPORTED);
    }
    Ok((enc, channels, rate))
}

/// 80-bit IEEE extended (AIFF sample rate) -> f64; 0 for zero, denormal or absurd values.
fn ext80(b: &[u8]) -> f64 {
    if b.len() < 10 {
        return 0.0;
    }
    let exp = (be16(b, 0) & 0x7fff) as i32;
    let mant = u64::from_be_bytes([b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9]]);
    if exp == 0 || mant == 0 || exp == 0x7fff {
        return 0.0;
    }
    let v = mant as f64 * 2f64.powi(exp - 16383 - 63);
    if b[0] & 0x80 != 0 {
        -v
    } else {
        v
    }
}

fn aiff(b: &[u8], max: usize) -> Result<Audio, &'static str> {
    let aifc = &b[8..12] == b"AIFC";
    let mut pos = 12;
    let mut comm: Option<(usize, usize, u32, Enc, bool)> = None;
    let mut data: Option<&[u8]> = None;
    let mut root = None;
    while pos + 8 <= b.len() {
        let id = &b[pos..pos + 4];
        let size = be32(b, pos + 4) as usize;
        let body = pos + 8;
        let chunk = &b[body..body.saturating_add(size).min(b.len())];
        match id {
            b"COMM" => comm = Some(aiff_comm(chunk, aifc)?),
            b"SSND" if data.is_none() && chunk.len() >= 8 => {
                let offset = be32(chunk, 0) as usize;
                data = Some(chunk.get(8usize.saturating_add(offset)..).unwrap_or(&[]));
            }
            b"INST" => {
                if let Some(&n) = chunk.first().filter(|n| **n < 128) {
                    root = Some(n);
                }
            }
            _ => {}
        }
        pos = body.saturating_add(size).saturating_add(size & 1);
    }
    let (Some((channels, frames, rate, enc, big)), Some(raw)) = (comm, data) else {
        return Err(NO_DATA);
    };
    let rate = check_rate(rate)?;
    let declared = frames.saturating_mul(channels).saturating_mul(enc.bytes());
    let raw = &raw[..raw.len().min(declared)];
    let (data, truncated) = deinterleave(raw, enc, big, channels, max);
    if data[0].is_empty() {
        return Err(NO_DATA);
    }
    Ok(Audio {
        rate,
        channels,
        data,
        clm: None,
        clm_interp: None,
        root,
        loops: None,
        truncated,
    })
}

/// COMM chunk -> (channels, frames, rate, encoding, big-endian).
fn aiff_comm(c: &[u8], aifc: bool) -> Result<(usize, usize, u32, Enc, bool), &'static str> {
    if c.len() < 18 {
        return Err(UNSUPPORTED);
    }
    let channels = be16(c, 0) as usize;
    let frames = be32(c, 2) as usize;
    let bits = be16(c, 6);
    let rate = ext80(&c[8..18]);
    if channels == 0 || channels > 64 || !(1.0..=4.0e9).contains(&rate) {
        return Err(UNSUPPORTED);
    }
    let int = |bits: u16| match bits {
        1..=8 => Some(Enc::S8),
        9..=16 => Some(Enc::I16),
        17..=24 => Some(Enc::I24),
        25..=32 => Some(Enc::I32),
        _ => None,
    };
    let comp: &[u8] = if aifc {
        c.get(18..22).unwrap_or(b"NONE")
    } else {
        b"NONE"
    };
    let (enc, big) = match comp {
        b"NONE" | b"twos" => (int(bits).ok_or(UNSUPPORTED)?, true),
        b"sowt" => (int(bits).ok_or(UNSUPPORTED)?, false),
        b"fl32" | b"FL32" => (Enc::F32, true),
        b"fl64" | b"FL64" => (Enc::F64, true),
        _ => return Err(UNSUPPORTED),
    };
    Ok((channels, frames, rate.round() as u32, enc, big))
}

/// Decodes WAV, AIFF / AIFC or FLAC bytes (at most `MAX_FRAMES` frames).
pub fn decode(b: &[u8]) -> Result<Audio, &'static str> {
    decode_max(b, MAX_FRAMES)
}

/// `decode` with a lower frame cap (noises, samples and impulses need less than wavetables).
pub fn decode_max(b: &[u8], max: usize) -> Result<Audio, &'static str> {
    let max = max.clamp(1, MAX_FRAMES);
    if b.len() >= 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WAVE" {
        return wav(b, max);
    }
    if b.len() >= 12 && &b[0..4] == b"FORM" && (&b[8..12] == b"AIFF" || &b[8..12] == b"AIFC") {
        return aiff(b, max);
    }
    if b.starts_with(b"fLaC") {
        let f = flac::decode(b, max)?;
        return Ok(Audio {
            rate: check_rate(f.rate)?,
            channels: f.channels,
            data: f.data,
            clm: None,
            clm_interp: None,
            root: None,
            loops: None,
            truncated: f.truncated,
        });
    }
    Err(NOT_AUDIO)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use alloc::vec;

    /// 32-bit float WAV of the given channels, with an optional `clm ` frame size and root note.
    pub(crate) fn wav_bytes(chans: &[&[f32]], rate: u32, clm: Option<usize>, root: Option<u8>) -> Vec<u8> {
        let text = clm.map(|n| alloc::format!("<!>{} 01000000 wavetable", n));
        wav_bytes_clm(chans, rate, text.as_deref(), root)
    }

    /// `wav_bytes` with the `clm ` chunk's text as given.
    pub(crate) fn wav_bytes_clm(chans: &[&[f32]], rate: u32, clm: Option<&str>, root: Option<u8>) -> Vec<u8> {
        let ch = chans.len();
        let frames = chans[0].len();
        let mut body = Vec::new();
        let chunk = |out: &mut Vec<u8>, id: &[u8], data: &[u8]| {
            out.extend_from_slice(id);
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(data);
            if data.len() % 2 == 1 {
                out.push(0);
            }
        };
        let mut fmt = Vec::new();
        fmt.extend_from_slice(&3u16.to_le_bytes());
        fmt.extend_from_slice(&(ch as u16).to_le_bytes());
        fmt.extend_from_slice(&rate.to_le_bytes());
        fmt.extend_from_slice(&(rate * 4 * ch as u32).to_le_bytes());
        fmt.extend_from_slice(&((4 * ch) as u16).to_le_bytes());
        fmt.extend_from_slice(&32u16.to_le_bytes());
        chunk(&mut body, b"fmt ", &fmt);
        if let Some(text) = clm {
            chunk(&mut body, b"clm ", text.as_bytes());
        }
        if let Some(r) = root {
            let mut smpl = vec![0u8; 36];
            smpl[12..16].copy_from_slice(&(r as u32).to_le_bytes());
            chunk(&mut body, b"smpl", &smpl);
        }
        let mut data = Vec::with_capacity(frames * ch * 4);
        for i in 0..frames {
            for c in chans {
                data.extend_from_slice(&c[i].to_le_bytes());
            }
        }
        chunk(&mut body, b"data", &data);
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&((body.len() + 4) as u32).to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(&body);
        out
    }

    fn aiff_bytes(samples: &[i16], channels: u16, rate_ext: [u8; 10], aifc: Option<&[u8; 4]>) -> Vec<u8> {
        let frames = samples.len() / channels as usize;
        let mut comm = Vec::new();
        comm.extend_from_slice(&channels.to_be_bytes());
        comm.extend_from_slice(&(frames as u32).to_be_bytes());
        comm.extend_from_slice(&16u16.to_be_bytes());
        comm.extend_from_slice(&rate_ext);
        if let Some(c) = aifc {
            comm.extend_from_slice(c);
            comm.extend_from_slice(&[0, 0]);
        }
        let little = aifc == Some(b"sowt");
        let mut ssnd = vec![0u8; 8];
        for s in samples {
            ssnd.extend_from_slice(&if little { s.to_le_bytes() } else { s.to_be_bytes() });
        }
        let mut body = Vec::new();
        body.extend_from_slice(if aifc.is_some() { b"AIFC" } else { b"AIFF" });
        for (id, data) in [(b"COMM", &comm), (b"SSND", &ssnd)] {
            body.extend_from_slice(id);
            body.extend_from_slice(&(data.len() as u32).to_be_bytes());
            body.extend_from_slice(data);
        }
        let mut out = b"FORM".to_vec();
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        out.extend_from_slice(&body);
        out
    }

    // 44100 as an 80-bit extended float
    const R44100: [u8; 10] = [0x40, 0x0e, 0xac, 0x44, 0, 0, 0, 0, 0, 0];

    #[test]
    fn wav_keeps_channels_apart_with_clm_and_root() {
        let l = [0.5f32, -0.25, 1.0];
        let r = [-0.5f32, 0.25, 0.0];
        let a = decode(&wav_bytes(&[&l, &r], 48_000, Some(1024), Some(53))).unwrap();
        assert_eq!(a.rate, 48_000);
        assert_eq!(a.channels, 2);
        assert_eq!(a.data[0], l);
        assert_eq!(a.channel(true), r);
        assert_eq!(a.mono(), [0.0, 0.0, 0.5]);
        assert_eq!(a.clm, Some(1024));
        assert_eq!(a.clm_interp, Some(0));
        assert_eq!(a.root, Some(53));
        assert!(!a.truncated);
    }

    #[test]
    fn the_clm_interpolation_code_is_the_first_digit_after_the_frame_size() {
        assert_eq!(clm_interp(b"<!>2048 01000000 wavetable (x)"), Some(0));
        assert_eq!(clm_interp(b"<!>2048 10000000 wavetable"), Some(1));
        assert_eq!(clm_interp(b"<!>256 40000000"), Some(4));
        assert_eq!(clm_interp(b"<!>2048"), None);
        assert_eq!(clm_interp(b"<!>2048 x"), None);
        assert_eq!(clm_interp(b"<!> 1"), None);
        let a = decode(&wav_bytes_clm(
            &[&[0.0f32; 4]],
            44_100,
            Some("<!>2048 20000000 wavetable"),
            None,
        ))
        .unwrap();
        assert_eq!((a.clm, a.clm_interp), (Some(2048), Some(2)));
    }

    #[test]
    fn frame_cap_cuts_and_says_so() {
        let x = vec![0.1f32; 100];
        let a = decode_max(&wav_bytes(&[&x], 44_100, None, None), 40).unwrap();
        assert_eq!(a.frames(), 40);
        assert!(a.truncated);
    }

    #[test]
    fn aiff_big_and_little_endian() {
        let s = [16384i16, -16384, 0, 32767];
        for comp in [None, Some(b"NONE"), Some(b"sowt")] {
            let a = decode(&aiff_bytes(&s, 2, R44100, comp)).unwrap();
            assert_eq!(a.rate, 44_100);
            assert_eq!(a.frames(), 2);
            assert_eq!(a.data[0], [0.5, 0.0]);
            assert_eq!(a.data[1], [-0.5, 32767.0 / 32768.0]);
        }
    }

    #[test]
    fn hostile_headers_fail_cleanly() {
        let good = wav_bytes(&[&[0.1, 0.2, 0.3]], 44_100, None, None);
        for cut in 0..good.len() {
            let _ = decode(&good[..cut]);
        }
        let mut huge = good.clone();
        // data chunk claims 4 GB
        let at = huge.len() - 12 - 4;
        huge[at..at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(decode(&huge).unwrap().frames(), 3);
        let mut no_rate = good.clone();
        no_rate[24..28].copy_from_slice(&0u32.to_le_bytes());
        assert_eq!(decode(&no_rate), Err(BAD_RATE));
        let mut chans = good;
        chans[22..24].copy_from_slice(&0u16.to_le_bytes());
        assert_eq!(decode(&chans), Err(UNSUPPORTED));
        let a = aiff_bytes(
            &[1, 2, 3, 4],
            1,
            [0x7f, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
            None,
        );
        assert_eq!(decode(&a), Err(UNSUPPORTED));
        for cut in 0..a.len() {
            let _ = decode(&a[..cut]);
        }
        assert_eq!(decode(b"RIFF\0\0\0\0WAVE"), Err(NO_DATA));
        assert_eq!(decode(b"nothing"), Err(NOT_AUDIO));
    }
}
