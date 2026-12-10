//! Keyboard input stage: TRANSPOSE / KEY / SCALE conform, HOLD latch, pitch-bend range, tap tempo.
//! KEY / SCALE also conform the notes the clip and the arp generate.

use crate::miditools;

pub const CHROMATIC: u8 = 12;
const NONE: u8 = u8::MAX;

/// The keyboard's params (1507..1513, 1516); stored in `Params::kb`.
#[derive(Clone, Copy, Debug)]
pub struct KbSettings {
    pub transpose: i8,
    pub key: u8,
    pub scale: u8,
    pub hold: bool,
    pub bend_up: u8,
    pub bend_down: u8,
    pub bend: f32,
}

impl Default for KbSettings {
    fn default() -> Self {
        Self {
            transpose: 0,
            key: 0,
            scale: CHROMATIC,
            hold: false,
            bend_up: 2,
            bend_down: 2,
            bend: 0.0,
        }
    }
}

impl KbSettings {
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

    /// Wheel position -1..=1 to semitones with the up / down ranges.
    pub fn bend_st(&self) -> f32 {
        let r = if self.bend >= 0.0 { self.bend_up } else { self.bend_down };
        self.bend.clamp(-1.0, 1.0) * r as f32
    }
}

/// The keys held and latched, and the note each one started.
#[derive(Clone, Copy, Debug)]
pub struct Keyboard {
    map: [u8; 128],
    latched: [bool; 128],
}

impl Default for Keyboard {
    fn default() -> Self {
        Self {
            map: [NONE; 128],
            latched: [false; 128],
        }
    }
}

/// Velocity of a note played on the page: 0.85 unless one is given, never below 0.05.
pub fn key_velocity(vel: f32) -> f32 {
    if vel > 0.0 {
        vel.clamp(0.05, 1.0)
    } else {
        0.85
    }
}

/// What a key press does under HOLD.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    On(u8),
    Off(u8),
}

impl Keyboard {
    /// Key down under settings `k`: the note to start, or under HOLD a second press of a latched key releases it.
    pub fn press(&mut self, k: &KbSettings, src: u8) -> Press {
        let s = (src & 0x7F) as usize;
        if k.hold && self.latched[s] {
            self.latched[s] = false;
            return Press::Off(self.take(k, src));
        }
        self.latched[s] = k.hold;
        let n = k.map_note(src);
        self.map[s] = n;
        Press::On(n)
    }

    /// Key up: the note to release, or None while HOLD keeps it.
    pub fn release(&mut self, k: &KbSettings, src: u8) -> Option<u8> {
        if k.hold && self.latched[(src & 0x7F) as usize] {
            return None;
        }
        Some(self.take(k, src))
    }

    fn take(&mut self, k: &KbSettings, src: u8) -> u8 {
        let s = (src & 0x7F) as usize;
        let n = self.map[s];
        self.map[s] = NONE;
        if n == NONE {
            k.map_note(src)
        } else {
            n
        }
    }

    /// HOLD (already stored in `k`) turned off releases every latched key; returns how many notes went into `out`.
    pub fn set_hold(&mut self, k: &KbSettings, out: &mut [u8; 128]) -> usize {
        let mut n = 0;
        if !k.hold {
            for s in 0..128u8 {
                if self.latched[s as usize] {
                    self.latched[s as usize] = false;
                    out[n] = self.take(k, s);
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
        let mut s = KbSettings {
            transpose: 2,
            key: 0,
            scale: 0,
            ..KbSettings::default()
        };
        let mut k = Keyboard::default();
        assert_eq!(k.press(&s, 60), Press::On(62));
        assert_eq!(k.press(&s, 61), Press::On(62));
        assert_eq!(k.press(&s, 64), Press::On(65));
        s.scale = 1;
        assert_eq!(k.release(&s, 64), Some(65));
        assert_eq!(k.release(&s, 61), Some(62));
        assert_eq!(KbSettings::default().conform(61), 61);
    }

    #[test]
    fn hold_latches_until_pressed_again_or_turned_off() {
        let mut k = Keyboard::default();
        let mut s = KbSettings::default();
        let mut out = [0u8; 128];
        s.hold = true;
        k.set_hold(&s, &mut out);
        assert_eq!(k.press(&s, 40), Press::On(40));
        assert_eq!(k.release(&s, 40), None);
        assert_eq!(k.press(&s, 40), Press::Off(40));
        k.press(&s, 43);
        k.press(&s, 47);
        s.hold = false;
        assert_eq!(k.set_hold(&s, &mut out), 2);
        assert_eq!(&out[..2], [43, 47]);
        assert_eq!(k.press(&s, 43), Press::On(43));
        assert_eq!(k.release(&s, 43), Some(43));
    }

    #[test]
    fn bend_uses_separate_up_and_down_ranges() {
        let mut k = KbSettings {
            bend_up: 12,
            bend_down: 2,
            ..KbSettings::default()
        };
        k.bend = 0.5;
        assert_eq!(k.bend_st(), 6.0);
        k.bend = -1.0;
        assert_eq!(k.bend_st(), -2.0);
    }

    #[test]
    fn page_keys_play_at_a_default_velocity_never_below_the_floor() {
        assert_eq!(key_velocity(0.0), 0.85);
        assert_eq!(key_velocity(f32::NAN), 0.85);
        assert_eq!(key_velocity(0.01), 0.05);
        assert_eq!(key_velocity(0.6), 0.6);
        assert_eq!(key_velocity(3.0), 1.0);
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
