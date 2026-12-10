//! MIDI input: decodes raw messages into what the instrument does with them, and owns the learned
//! CC -> parameter map. A learned CC moves its parameter on the parameter's own taper.

use crate::param_meta;

const CC_COUNT: usize = 128;
const UNMAPPED: u32 = u32::MAX;

const PARAM_ARP_LATCH: u32 = 1506;
const PARAM_KB_BEND: u32 = 1512;
const PARAM_MOD_WHEEL: u32 = 1800;
const PARAM_AFTERTOUCH: u32 = 1801;
const CC_MOD_WHEEL: u8 = 1;
const CC_SUSTAIN: u8 = 64;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MidiAction {
    NoteOn {
        note: u8,
        velocity: f32,
    },
    /// `velocity` is the release velocity, absent for a note-on with velocity 0.
    NoteOff {
        note: u8,
        velocity: Option<f32>,
    },
    /// Polyphonic pressure: note expression kind 0.
    NoteExpression {
        note: u8,
        kind: u32,
        value: f32,
    },
    Param {
        id: u32,
        value: f32,
    },
    AllNotesOff,
    /// MIDI learn finished and the map changed: the host stores `MidiMap::to_text`.
    Learned,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MidiMap {
    cc: [u32; CC_COUNT],
    learn: Option<u32>,
    pedal: bool,
    /// Notes whose key came up while the sustain pedal was down.
    sustained: u128,
}

impl Default for MidiMap {
    fn default() -> Self {
        Self::new()
    }
}

fn unit(v: u8) -> f32 {
    (v as f64 / 127.0) as f32
}

impl MidiMap {
    pub fn new() -> Self {
        Self {
            cc: [UNMAPPED; CC_COUNT],
            learn: None,
            pedal: false,
            sustained: 0,
        }
    }

    /// The next CC that arrives is mapped to `id`.
    pub fn start_learn(&mut self, id: u32) {
        self.learn = Some(id);
    }

    pub fn learn_target(&self) -> Option<u32> {
        self.learn
    }

    pub fn param_of(&self, cc: u8) -> Option<u32> {
        self.cc.get(cc as usize).copied().filter(|&id| id != UNMAPPED)
    }

    pub fn is_mapped(&self, id: u32) -> bool {
        id != UNMAPPED && self.cc.contains(&id)
    }

    /// Unmaps every CC of `id`; true when the map changed.
    pub fn clear_param(&mut self, id: u32) -> bool {
        if !self.is_mapped(id) {
            return false;
        }
        for slot in self.cc.iter_mut().filter(|slot| **slot == id) {
            *slot = UNMAPPED;
        }
        true
    }

    /// The map as stored text: `{"cc":param,...}`.
    pub fn to_text(&self) -> String {
        use std::fmt::Write;
        let mut out = String::from("{");
        for (cc, &id) in self.cc.iter().enumerate() {
            if id != UNMAPPED {
                if out.len() > 1 {
                    out.push(',');
                }
                let _ = write!(out, "\"{cc}\":{id}");
            }
        }
        out.push('}');
        out
    }

    /// Replaces the map with stored text; entries that are not `"cc":param` are skipped. Learn stays as it is.
    pub fn load_text(&mut self, text: &str) {
        self.cc = [UNMAPPED; CC_COUNT];
        let b = text.as_bytes();
        let mut i = 0;
        while i < b.len() {
            if b[i] != b'"' {
                i += 1;
                continue;
            }
            let key_start = i + 1;
            let mut j = key_start;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            if j == key_start || j >= b.len() || b[j] != b'"' {
                i = j.max(i + 1);
                continue;
            }
            let key = &text[key_start..j];
            let mut k = j + 1;
            while k < b.len() && b[k].is_ascii_whitespace() {
                k += 1;
            }
            if k >= b.len() || b[k] != b':' {
                i = j + 1;
                continue;
            }
            k += 1;
            while k < b.len() && b[k].is_ascii_whitespace() {
                k += 1;
            }
            let val_start = k;
            while k < b.len() && (b[k].is_ascii_digit() || matches!(b[k], b'.' | b'e' | b'E' | b'+' | b'-')) {
                k += 1;
            }
            if let (Ok(cc), Ok(id)) = (key.parse::<usize>(), text[val_start..k].parse::<f64>()) {
                if cc < CC_COUNT && id >= 0.0 && id < UNMAPPED as f64 && id.fract() == 0.0 {
                    self.cc[cc] = id as u32;
                }
            }
            i = k.max(j + 1);
        }
    }

    /// Decodes one MIDI message into `out`. `arp_on` is the ARP switch: the sustain pedal latches the arp
    /// while it is on; otherwise keys let go while it is down keep sounding until it comes up.
    pub fn handle(&mut self, msg: &[u8], arp_on: bool, out: &mut Vec<MidiAction>) {
        if msg.len() < 2 {
            return;
        }
        let d1 = msg[1];
        let d2 = msg.get(2).copied().unwrap_or(0);
        let bit = 1u128 << (d1 & 0x7f);
        let hold = self.pedal && !arp_on;
        match msg[0] & 0xf0 {
            0x90 if d2 > 0 => {
                self.sustained &= !bit;
                out.push(MidiAction::NoteOn {
                    note: d1,
                    velocity: unit(d2),
                })
            }
            0x90 | 0x80 if hold => self.sustained |= bit,
            0x90 => out.push(MidiAction::NoteOff {
                note: d1,
                velocity: None,
            }),
            0x80 => out.push(MidiAction::NoteOff {
                note: d1,
                velocity: Some(unit(d2)),
            }),
            0xa0 => out.push(MidiAction::NoteExpression {
                note: d1,
                kind: 0,
                value: unit(d2),
            }),
            0xd0 => out.push(MidiAction::Param {
                id: PARAM_AFTERTOUCH,
                value: unit(d1),
            }),
            0xe0 if msg.len() >= 3 => out.push(MidiAction::Param {
                id: PARAM_KB_BEND,
                value: ((((d2 as i32) << 7) | d1 as i32) - 8192) as f32 / 8192.0,
            }),
            0xb0 => self.control_change(d1, d2, arp_on, out),
            _ => {}
        }
    }

    fn control_change(&mut self, cc: u8, value: u8, arp_on: bool, out: &mut Vec<MidiAction>) {
        if let (Some(id), Some(slot)) = (self.learn, self.cc.get_mut(cc as usize)) {
            *slot = id;
            self.learn = None;
            out.push(MidiAction::Learned);
        }
        let learned = self
            .param_of(cc)
            .and_then(|id| param_meta::meta(id).map(|m| (id, param_meta::from_norm(m, unit(value)))));
        if let Some((id, value)) = learned {
            out.push(MidiAction::Param { id, value });
        }
        if cc == CC_MOD_WHEEL {
            out.push(MidiAction::Param {
                id: PARAM_MOD_WHEEL,
                value: unit(value),
            });
        }
        if learned.is_none() && cc == CC_SUSTAIN {
            let down = value >= 64;
            if arp_on {
                out.push(MidiAction::Param {
                    id: PARAM_ARP_LATCH,
                    value: if down { 1.0 } else { 0.0 },
                });
            } else if !down && self.sustained != 0 {
                for note in 0..128u8 {
                    if self.sustained & (1u128 << note) != 0 {
                        out.push(MidiAction::NoteOff { note, velocity: None });
                    }
                }
            } else if !down {
                out.push(MidiAction::AllNotesOff);
            }
            self.sustained = 0;
            self.pedal = down && !arp_on;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(map: &mut MidiMap, msg: &[u8], arp_on: bool) -> Vec<MidiAction> {
        let mut out = Vec::new();
        map.handle(msg, arp_on, &mut out);
        out
    }

    fn param(id: u32, value: f32) -> MidiAction {
        MidiAction::Param { id, value }
    }

    fn off(note: u8, velocity: Option<f32>) -> MidiAction {
        MidiAction::NoteOff { note, velocity }
    }

    fn at(id: u32, n: f32) -> MidiAction {
        param(id, param_meta::from_norm(param_meta::meta(id).unwrap(), n))
    }

    #[test]
    fn notes_pressure_and_wheels_decode() {
        let mut m = MidiMap::new();
        let on = MidiAction::NoteOn {
            note: 60,
            velocity: 1.0,
        };
        let pressure = MidiAction::NoteExpression {
            note: 48,
            kind: 0,
            value: 1.0,
        };
        assert_eq!(run(&mut m, &[0x93, 60, 127], false), [on]);
        assert_eq!(run(&mut m, &[0x90, 60, 0], false), [off(60, None)]);
        assert_eq!(run(&mut m, &[0x80, 60, 127], false), [off(60, Some(1.0))]);
        assert_eq!(run(&mut m, &[0x80, 60], false), [off(60, Some(0.0))]);
        assert_eq!(run(&mut m, &[0xa0, 48, 127], false), [pressure]);
        assert_eq!(run(&mut m, &[0xd0, 127], false), [param(1801, 1.0)]);
        assert_eq!(run(&mut m, &[0xe0, 0, 64], false), [param(1512, 0.0)]);
        assert_eq!(run(&mut m, &[0xe0, 0, 0], false), [param(1512, -1.0)]);
        assert_eq!(run(&mut m, &[0xe0, 127, 127], false), [param(1512, 8191.0 / 8192.0)]);
        assert!(run(&mut m, &[0xe0, 0], false).is_empty());
        assert!(run(&mut m, &[0x90], false).is_empty());
        assert!(run(&mut m, &[0xf8, 0, 0], false).is_empty());
        assert_eq!(run(&mut m, &[0xb0, 1, 127], false), [param(1800, 1.0)]);
        assert!(run(&mut m, &[0xb0, 7, 100], false).is_empty());
    }

    #[test]
    fn sustain_pedal_latches_the_arp_or_releases_notes() {
        let mut m = MidiMap::new();
        assert_eq!(run(&mut m, &[0xb0, 64, 127], true), [param(1506, 1.0)]);
        assert_eq!(run(&mut m, &[0xb0, 64, 0], true), [param(1506, 0.0)]);
        assert!(run(&mut m, &[0xb0, 64, 127], false).is_empty());
        assert_eq!(run(&mut m, &[0xb0, 64, 63], false), [MidiAction::AllNotesOff]);
    }

    #[test]
    fn the_sustain_pedal_holds_released_keys_until_it_comes_up() {
        let mut m = MidiMap::new();
        let on = |note| MidiAction::NoteOn { note, velocity: 1.0 };
        assert!(run(&mut m, &[0xb0, 64, 127], false).is_empty());
        assert_eq!(run(&mut m, &[0x90, 48, 127], false), [on(48)]);
        assert_eq!(run(&mut m, &[0x90, 52, 127], false), [on(52)]);
        assert_eq!(run(&mut m, &[0x90, 55, 127], false), [on(55)]);
        assert!(
            run(&mut m, &[0x80, 48, 0], false).is_empty(),
            "a key let go under the pedal keeps sounding"
        );
        assert!(run(&mut m, &[0x90, 52, 0], false).is_empty());
        assert_eq!(
            run(&mut m, &[0x90, 48, 127], false),
            [on(48)],
            "a held note struck again"
        );
        assert!(run(&mut m, &[0x80, 48, 0], false).is_empty());
        assert_eq!(
            run(&mut m, &[0xb0, 64, 0], false),
            [off(48, None), off(52, None)],
            "55 is still held"
        );
        assert_eq!(run(&mut m, &[0x80, 55, 0], false), [off(55, Some(0.0))]);
        assert_eq!(run(&mut m, &[0x80, 60, 0], true), [off(60, Some(0.0))]);
        assert_eq!(run(&mut m, &[0xb0, 64, 127], true), [param(1506, 1.0)]);
        assert_eq!(
            run(&mut m, &[0x80, 60, 0], true),
            [off(60, Some(0.0))],
            "the pedal latches the arp instead"
        );
    }

    #[test]
    fn learn_maps_the_next_cc_and_applies_it() {
        let mut m = MidiMap::new();
        m.start_learn(0);
        assert_eq!(m.learn_target(), Some(0));
        assert_eq!(run(&mut m, &[0x90, 60, 100], false).len(), 1, "notes do not end learn");
        assert_eq!(m.learn_target(), Some(0));
        assert_eq!(run(&mut m, &[0xb2, 74, 127], false), [MidiAction::Learned, at(0, 1.0)]);
        assert_eq!(m.learn_target(), None);
        assert_eq!(m.param_of(74), Some(0));
        assert!(m.is_mapped(0));
        assert_eq!(run(&mut m, &[0xb0, 74, 0], false), [at(0, 0.0)]);
        assert_eq!(m.to_text(), "{\"74\":0}");
    }

    #[test]
    fn a_learned_cc_follows_the_knob_taper() {
        let mut m = MidiMap::new();
        let mut tapered = 0;
        for row in param_meta::param_table() {
            let meta = param_meta::meta(row.id).unwrap();
            let n = unit(64);
            let linear = meta.min + (meta.max - meta.min) * n;
            let want = param_meta::from_norm(meta, n);
            if (want - linear).abs() > 1e-3 * (meta.max - meta.min).abs() {
                tapered += 1;
            }
            m.start_learn(row.id);
            let got = run(&mut m, &[0xb0, 20, 64], false);
            assert_eq!(got, [MidiAction::Learned, param(row.id, want)], "param {}", row.id);
        }
        assert!(tapered > 0, "no tapered param in the table");
    }

    #[test]
    fn a_learned_cc_takes_over_the_pedal_but_not_the_mod_wheel() {
        let mut m = MidiMap::new();
        m.start_learn(0);
        let got = run(&mut m, &[0xb0, 64, 0], false);
        assert_eq!(got, [MidiAction::Learned, at(0, 0.0)]);
        m.start_learn(0);
        let got = run(&mut m, &[0xb0, 1, 127], false);
        assert_eq!(got, [MidiAction::Learned, at(0, 1.0), param(1800, 1.0)]);
    }

    #[test]
    fn a_cc_mapped_to_an_unknown_param_is_not_consumed() {
        let mut m = MidiMap::new();
        m.load_text("{\"64\":99999}");
        assert_eq!(m.param_of(64), Some(99_999));
        assert_eq!(run(&mut m, &[0xb0, 64, 0], false), [MidiAction::AllNotesOff]);
    }

    #[test]
    fn stored_maps_load_and_round_trip() {
        let mut m = MidiMap::new();
        // as the page stored it before: JSON.stringify of { cc: paramId }
        m.load_text("{\"1\":800,\"74\":182,\"127\":0}");
        assert_eq!(m.param_of(1), Some(800));
        assert_eq!(m.param_of(74), Some(182));
        assert_eq!(m.param_of(127), Some(0));
        assert_eq!(m.param_of(2), None);
        assert_eq!(m.to_text(), "{\"1\":800,\"74\":182,\"127\":0}");
        let mut again = MidiMap::new();
        again.load_text(&m.to_text());
        assert_eq!(again, m);
        m.load_text("{ \"7\" : 106 ,\n \"8\": 1.5, \"9\": null, \"200\": 3, \"x\": 4, \"10\": -1, \"11\": \"12\" }");
        assert_eq!(m.to_text(), "{\"7\":106}");
        for junk in ["", "{}", "null", "[1,2]", "{\"5\":", "\"5\"", "not json"] {
            m.load_text(junk);
            assert_eq!(m.to_text(), "{}", "{junk:?}");
        }
    }

    #[test]
    fn loading_a_map_keeps_a_pending_learn() {
        let mut m = MidiMap::new();
        m.start_learn(182);
        m.load_text("{\"1\":800}");
        assert_eq!(m.learn_target(), Some(182));
    }

    #[test]
    fn clearing_a_param_unmaps_all_its_ccs() {
        let mut m = MidiMap::new();
        m.load_text("{\"1\":800,\"2\":800,\"3\":182}");
        assert!(m.clear_param(800));
        assert!(!m.clear_param(800));
        assert!(!m.is_mapped(800));
        assert_eq!(m.to_text(), "{\"3\":182}");
    }
}
