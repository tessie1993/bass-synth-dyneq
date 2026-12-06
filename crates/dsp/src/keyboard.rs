//! Keyboard input stage: TRANSPOSE / KEY / SCALE conform, HOLD latch, pitch-bend range, tap tempo.
//! KEY / SCALE also conform the notes the clip and the arp generate.

use crate::miditools;

pub const CHROMATIC: u8 = 12;
const NONE: u8 = u8::MAX;

#[derive(Clone, Copy, Debug)]
pub struct Keyboard {
    pub transpose: i8,
    pub key: u8,
    pub scale: u8,
    pub hold: bool,
    pub bend_up: u8,
    pub bend_down: u8,
    pub bend: f32,
    map: [u8; 128],
    latched: [bool; 128],
}

impl Default for Keyboard {
    fn default() -> Self {
        Self {
            transpose: 0,
            key: 0,
            scale: CHROMATIC,
            hold: false,
            bend_up: 2,
            bend_down: 2,
            bend: 0.0,
            map: [NONE; 128],
            latched: [false; 128],
        }
    }
}

/// What a key press does under HOLD.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    On(u8),
    Off(u8),
}

impl Keyboard {
    /// Nearest in-scale pitch (ties downward); chromatic passes through.
    pub fn conform(&self, pitch: u8) -> u8 {
        if self.scale >= CHROMATIC {
            return pitch;
        }
        miditools::conform(pitch as i32, self.key as i32, self.scale as usize) as u8
    }

    fn map_note(&self, src: u8) -> u8 {
        self.conform((src as i32 + self.transpose as i32).clamp(0, 127) as u8)
    }

    /// Key down: the note to start, or under HOLD a second press of a latched key releases it.
    pub fn press(&mut self, src: u8) -> Press {
        let s = (src & 0x7F) as usize;
        if self.hold && self.latched[s] {
            self.latched[s] = false;
            return Press::Off(self.take(src));
        }
        self.latched[s] = self.hold;
        let n = self.map_note(src);
        self.map[s] = n;
        Press::On(n)
    }

    /// Key up: the note to release, or None while HOLD keeps it.
    pub fn release(&mut self, src: u8) -> Option<u8> {
        if self.hold && self.latched[(src & 0x7F) as usize] {
            return None;
        }
        Some(self.take(src))
    }

    fn take(&mut self, src: u8) -> u8 {
        let s = (src & 0x7F) as usize;
        let n = self.map[s];
        self.map[s] = NONE;
        if n == NONE {
            self.map_note(src)
        } else {
            n
        }
    }

    /// HOLD off releases every latched key; returns how many notes went into `out`.
    pub fn set_hold(&mut self, on: bool, out: &mut [u8; 128]) -> usize {
        self.hold = on;
        let mut n = 0;
        if !on {
            for s in 0..128u8 {
                if self.latched[s as usize] {
                    self.latched[s as usize] = false;
                    out[n] = self.take(s);
                    n += 1;
                }
            }
        }
        n
    }

    pub fn forget(&mut self) {
        self.map = [NONE; 128];
        self.latched = [false; 128];
    }

    /// Wheel position -1..=1 to semitones with the up / down ranges.
    pub fn bend_st(&self) -> f32 {
        let r = if self.bend >= 0.0 { self.bend_up } else { self.bend_down };
        self.bend.clamp(-1.0, 1.0) * r as f32
    }
}

/// Averages the last four taps; a gap over two seconds starts over.
#[derive(Clone, Copy, Debug, Default)]
pub struct TapTempo {
    taps: [f64; 4],
    n: usize,
}

impl TapTempo {
    pub fn tap(&mut self, now_ms: f64) -> Option<f32> {
        if self.n > 0 && now_ms - self.taps[self.n - 1] > 2000.0 {
            self.n = 0;
        }
        if self.n == self.taps.len() {
            self.taps.copy_within(1.., 0);
            self.n -= 1;
        }
        self.taps[self.n] = now_ms;
        self.n += 1;
        if self.n < 2 {
            return None;
        }
        let beat = (self.taps[self.n - 1] - self.taps[0]) / (self.n - 1) as f64;
        (beat > 0.0).then(|| ((60_000.0 / beat) as f32).clamp(40.0, 240.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transpose_and_scale_conform_and_release_the_same_note() {
        let mut k = Keyboard {
            transpose: 2,
            key: 0,
            scale: 0,
            ..Keyboard::default()
        };
        assert_eq!(k.press(60), Press::On(62));
        assert_eq!(k.press(61), Press::On(62));
        assert_eq!(k.press(64), Press::On(65));
        k.scale = 1;
        assert_eq!(k.release(64), Some(65));
        assert_eq!(k.release(61), Some(62));
        assert_eq!(Keyboard::default().conform(61), 61);
    }

    #[test]
    fn hold_latches_until_pressed_again_or_turned_off() {
        let mut k = Keyboard::default();
        let mut out = [0u8; 128];
        k.set_hold(true, &mut out);
        assert_eq!(k.press(40), Press::On(40));
        assert_eq!(k.release(40), None);
        assert_eq!(k.press(40), Press::Off(40));
        k.press(43);
        k.press(47);
        assert_eq!(k.set_hold(false, &mut out), 2);
        assert_eq!(&out[..2], [43, 47]);
        assert_eq!(k.press(43), Press::On(43));
        assert_eq!(k.release(43), Some(43));
    }

    #[test]
    fn bend_uses_separate_up_and_down_ranges() {
        let mut k = Keyboard {
            bend_up: 12,
            bend_down: 2,
            ..Keyboard::default()
        };
        k.bend = 0.5;
        assert_eq!(k.bend_st(), 6.0);
        k.bend = -1.0;
        assert_eq!(k.bend_st(), -2.0);
    }

    #[test]
    fn tap_tempo_averages_and_restarts_after_a_pause() {
        let mut t = TapTempo::default();
        assert_eq!(t.tap(0.0), None);
        assert_eq!(t.tap(500.0), Some(120.0));
        assert_eq!(t.tap(1000.0), Some(120.0));
        assert_eq!(t.tap(1400.0), Some(60_000.0 / (1400.0 / 3.0)));
        assert_eq!(t.tap(1800.0), Some(60_000.0 / ((1800.0 - 500.0) / 3.0)));
        assert_eq!(t.tap(5000.0), None);
    }
}
