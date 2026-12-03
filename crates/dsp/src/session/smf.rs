//! Standard MIDI file (type 0, 960 ticks per quarter) from a MIDI clip.

use super::clips::MidiClip;

pub const SMF_PPQN: u16 = 960;

fn vlq(out: &mut Vec<u8>, mut v: u32) {
    let mut buf = [0u8; 5];
    let mut i = 4;
    buf[i] = (v & 0x7F) as u8;
    v >>= 7;
    while v > 0 {
        i -= 1;
        buf[i] = (v & 0x7F) as u8 | 0x80;
        v >>= 7;
    }
    out.extend_from_slice(&buf[i..]);
}

/// The clip as played once from its start marker (a looped clip: start marker to the loop end,
/// then the loop once more when that is shorter than one loop), with tempo `bpm`.
pub fn clip_to_smf(c: &MidiClip, bpm: f64) -> Vec<u8> {
    let looped = c.looped && c.length > 0.0;
    let span = if looped {
        let (ls, le) = c.loop_bounds();
        let s0 = if c.start_mark < le { c.start_mark.max(0.0) } else { ls };
        (le - s0).max(le - ls)
    } else {
        c.played_len()
    };
    // (tick, order, bytes): note-offs sort before note-ons at the same tick.
    let mut ev: Vec<(u64, u8, [u8; 3])> = Vec::new();
    c.segments(looped, 0.0, span.max(1.0), |off, ca, cb, cs, ce| {
        for n in &c.notes[c.first_at(ca.max(cs) - 1e-6)..] {
            if n.start >= cb || n.start >= ce {
                break;
            }
            if n.mute {
                continue;
            }
            let s = n.start + off;
            let e = (n.start + n.len).min(ce) + off;
            if !(e > s) {
                continue;
            }
            let vel = ((n.vel * 127.0).round() as u8).clamp(1, 127);
            let rel = ((n.rel * 127.0).round() as u8).min(127);
            ev.push((s.max(0.0).round() as u64, 1, [0x90, n.pitch, vel]));
            ev.push((e.max(0.0).round() as u64, 0, [0x80, n.pitch, rel]));
        }
    });
    ev.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut trk: Vec<u8> = Vec::new();
    if !c.name.is_empty() {
        let name = c.name.as_bytes();
        vlq(&mut trk, 0);
        trk.extend_from_slice(&[0xFF, 0x03]);
        vlq(&mut trk, name.len() as u32);
        trk.extend_from_slice(name);
    }
    let us = (60_000_000.0 / bpm.clamp(20.0, 999.0)).round() as u32;
    vlq(&mut trk, 0);
    trk.extend_from_slice(&[0xFF, 0x51, 0x03, (us >> 16) as u8, (us >> 8) as u8, us as u8]);
    let den_pow = (c.sig_den.max(1) as f32).log2().round() as u8;
    vlq(&mut trk, 0);
    trk.extend_from_slice(&[0xFF, 0x58, 0x04, c.sig_num.max(1), den_pow, 24, 8]);
    let mut now = 0u64;
    for (t, _, b) in &ev {
        vlq(&mut trk, (t - now) as u32);
        trk.extend_from_slice(b);
        now = *t;
    }
    let end = (span.max(0.0).round() as u64).max(now);
    vlq(&mut trk, (end - now) as u32);
    trk.extend_from_slice(&[0xFF, 0x2F, 0x00]);
    let mut out = Vec::with_capacity(trk.len() + 22);
    out.extend_from_slice(b"MThd");
    out.extend_from_slice(&6u32.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes());
    out.extend_from_slice(&SMF_PPQN.to_be_bytes());
    out.extend_from_slice(b"MTrk");
    out.extend_from_slice(&(trk.len() as u32).to_be_bytes());
    out.extend_from_slice(&trk);
    out
}
