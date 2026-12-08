pub mod edit;
pub mod history;
pub mod limiter;
pub mod master;
pub mod meter;
pub mod mixer;
pub mod model;
pub mod persist;
pub mod playlist;
pub mod pool;
pub mod render;
pub mod resample;
pub mod transport;
pub mod view;

pub const BLOCK_FRAMES: usize = 16_384;
pub const MAX_TRACKS: usize = 8;
pub const MAX_CLIPS: usize = 1_024;
pub const MAX_SECONDS: i64 = 1_800;
pub const EDGE_FADE: i64 = 64;
pub const STOP_RAMP: usize = 240;

pub const SUM_L0: usize = 256;
pub const SUM_L1: usize = 4_096;
pub const SUM_PER_BLOCK: usize = BLOCK_FRAMES / SUM_L0 + BLOCK_FRAMES / SUM_L1 + 1;

pub const TRACK_GAIN_MIN_DB: f32 = -60.0;
pub const TRACK_GAIN_MAX_DB: f32 = 12.0;
pub const CLIP_GAIN_MIN_DB: f32 = -60.0;
pub const CLIP_GAIN_MAX_DB: f32 = 24.0;

pub const SEG_REVERSE: u32 = 1;
pub const SEG_BYTES: usize = 44;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Segment {
    pub start: i64,
    pub len: i64,
    pub src_off: i64,
    pub source: u32,
    pub gain: f32,
    pub fade_in: u32,
    pub fade_out: u32,
    pub flags: u32,
}

impl Segment {
    pub fn write(&self, out: &mut [u8]) {
        out[0..8].copy_from_slice(&self.start.to_le_bytes());
        out[8..16].copy_from_slice(&self.len.to_le_bytes());
        out[16..24].copy_from_slice(&self.src_off.to_le_bytes());
        out[24..28].copy_from_slice(&self.source.to_le_bytes());
        out[28..32].copy_from_slice(&self.gain.to_le_bytes());
        out[32..36].copy_from_slice(&self.fade_in.to_le_bytes());
        out[36..40].copy_from_slice(&self.fade_out.to_le_bytes());
        out[40..44].copy_from_slice(&self.flags.to_le_bytes());
    }

    pub fn read(b: &[u8]) -> Segment {
        let i = |o: usize| i64::from_le_bytes(b[o..o + 8].try_into().unwrap());
        let u = |o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap());
        Segment {
            start: i(0),
            len: i(8),
            src_off: i(16),
            source: u(24),
            gain: f32::from_bits(u(28)),
            fade_in: u(32),
            fade_out: u(36),
            flags: u(40),
        }
    }

    pub fn end(&self) -> i64 {
        self.start + self.len
    }

    pub fn source_frame(&self, k: i64) -> i64 {
        if self.flags & SEG_REVERSE != 0 {
            self.src_off + self.len - 1 - k
        } else {
            self.src_off + k
        }
    }
}

pub fn fade_gain(k: i64, n: i64) -> f32 {
    if n <= 0 || k >= n {
        return 1.0;
    }
    if k < 0 {
        return 0.0;
    }
    let x = (k as f64 + 0.5) / n as f64;
    (0.5 - 0.5 * (std::f64::consts::PI * x).cos()) as f32
}

pub fn db_to_gain(db: f32, floor_db: f32) -> f32 {
    if db <= floor_db {
        0.0
    } else {
        10f32.powf(db / 20.0)
    }
}

pub fn beat_frame(beat: f64, bpm: f64, rate: f64) -> i64 {
    (beat * 60.0 / bpm * rate).round() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segment_survives_the_wire() {
        let s = Segment {
            start: 48_000,
            len: 96_000,
            src_off: 12,
            source: 7,
            gain: 0.5,
            fade_in: 64,
            fade_out: 0,
            flags: SEG_REVERSE,
        };
        let mut b = [0u8; SEG_BYTES];
        s.write(&mut b);
        assert_eq!(Segment::read(&b), s);
        assert_eq!(s.source_frame(0), 12 + 96_000 - 1);
    }

    #[test]
    fn fade_runs_from_near_zero_to_near_one() {
        assert!(fade_gain(0, 64) < 0.001);
        assert!(fade_gain(63, 64) > 0.999);
        assert_eq!(fade_gain(64, 64), 1.0);
        assert_eq!(fade_gain(5, 0), 1.0);
    }

    #[test]
    fn grid_frames_round_to_nearest() {
        assert_eq!(beat_frame(4.0, 120.0, 48_000.0), 96_000);
        assert_eq!(beat_frame(1.0, 128.0, 44_100.0), 20_672);
    }
}
