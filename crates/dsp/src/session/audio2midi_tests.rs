use super::audio2midi::*;
use super::{Session, PPQN};

const SR: f32 = 48_000.0;

fn load(s: &mut Session, data: &[f32]) -> i32 {
    let id = s.pool.alloc(data.len(), 1, SR);
    assert!(id >= 0);
    s.pool.write(id as usize, 0, 0, data);
    id
}

fn run(s: &mut Session) {
    for _ in 0..10_000 {
        if s.a2m_step(16_384) >= 1.0 {
            return;
        }
    }
    panic!("analysis did not finish");
}

/// Decaying noise bursts (hats) or low sine thumps (kicks) at the given seconds.
fn hits(len_s: f32, at: &[(f32, bool)]) -> Vec<f32> {
    let mut v = vec![0.0f32; (len_s * SR) as usize];
    let mut seed = 1u32;
    for &(t, kick) in at {
        let i0 = (t * SR) as usize;
        for j in 0..(0.12 * SR) as usize {
            if i0 + j >= v.len() {
                break;
            }
            let env = (-(j as f32) / (0.03 * SR)).exp();
            let x = if kick {
                (2.0 * std::f32::consts::PI * 60.0 * j as f32 / SR).sin()
            } else {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let n = (seed >> 8) as f32 / 8_388_608.0 - 1.0;
                n * if j % 2 == 0 { 1.0 } else { -1.0 }
            };
            v[i0 + j] += 0.8 * env * x;
        }
    }
    v
}

#[test]
fn drums_finds_kicks_and_hats() {
    let mut s = Session::new(SR);
    let data = hits(2.0, &[(0.0, true), (0.25, false), (0.5, true), (0.75, false)]);
    let id = load(&mut s, &data);
    assert!(s.a2m_start(id, DRUMS, 0.0, 0.0, 120.0));
    run(&mut s);
    let n = &s.e4.a2m.result;
    assert_eq!(n.len(), 4, "{n:?}");
    assert_eq!(n[0].pitch, KICK);
    assert_eq!(n[1].pitch, HAT);
    assert!((n[2].start - PPQN).abs() < PPQN / 8.0);
}

#[test]
fn melody_tracks_two_tones() {
    let mut s = Session::new(SR);
    let mut data = Vec::new();
    for (hz, dur) in [(220.0f32, 0.5f32), (329.63, 0.5)] {
        for j in 0..(dur * SR) as usize {
            data.push(0.5 * (2.0 * std::f32::consts::PI * hz * j as f32 / SR).sin());
        }
    }
    let id = load(&mut s, &data);
    assert!(s.a2m_start(id, MELODY, 0.0, 0.0, 120.0));
    run(&mut s);
    let p: Vec<u8> = s.e4.a2m.result.iter().map(|n| n.pitch).collect();
    assert_eq!(p, vec![57, 64], "{:?}", s.e4.a2m.result);
}

#[test]
fn harmony_finds_a_triad() {
    let mut s = Session::new(SR);
    let data: Vec<f32> = (0..SR as usize)
        .map(|j| {
            let t = j as f32 / SR;
            [261.63f32, 329.63, 392.0].iter().map(|f| 0.2 * (2.0 * std::f32::consts::PI * f * t).sin()).sum()
        })
        .collect();
    let id = load(&mut s, &data);
    assert!(s.a2m_start(id, HARMONY, 0.0, 0.0, 120.0));
    run(&mut s);
    let mut pcs: Vec<i32> = s.e4.a2m.result.iter().map(|n| n.pitch as i32 % 12).collect();
    pcs.sort_unstable();
    pcs.dedup();
    assert!(pcs.contains(&0) && pcs.contains(&4) && pcs.contains(&7), "{pcs:?}");
}

#[test]
fn place_makes_a_new_drum_track_in_one_undo_step() {
    let mut s = Session::new(SR);
    let id = load(&mut s, &hits(1.0, &[(0.0, true), (0.5, false)]));
    s.a2m_start(id, DRUMS, 0.0, 0.0, 120.0);
    run(&mut s);
    let (pid, track) = s.a2m_place(-1, 0.0);
    assert!(pid >= 0 && track > 0);
    assert!(s.track_is_midi(track as usize));
    assert!(s.undo() >= 0);
    assert!(!s.tracks[track as usize].used);
}

#[test]
fn yin_and_classes() {
    let sr = 11_025.0;
    let x: Vec<f32> = (0..1024).map(|j| (2.0 * std::f32::consts::PI * 110.0 * j as f32 / sr).sin()).collect();
    let (hz, ok) = yin(&x, sr, 55.0, 1100.0);
    assert!(ok && (hz - 110.0).abs() < 2.0, "{hz}");
    let mut c = [0.0f32; 12];
    c[0] = 1.0;
    c[4] = 0.9;
    c[7] = 0.8;
    c[2] = 0.1;
    assert_eq!(chord_classes(&c), vec![0, 4, 7]);
    assert_eq!(classify(1.0, 0.1, 0.0), KICK);
}
