use super::*;

const SR: f32 = 48_000.0;

fn dc(s: &mut Session, v: f32, frames: usize) -> i32 {
    let id = s.pool.alloc(frames, 1, SR);
    s.pool.write(id as usize, 0, 0, &vec![v; frames]);
    id
}

fn run(s: &mut Session, n: usize) -> Vec<f32> {
    (0..n).map(|_| s.process_sample(120.0).l).collect()
}

#[test]
fn stop_fades_audio_out_in_about_5_ms() {
    let mut s = Session::new(SR);
    let t = s.add_track(TrackKind::Audio) as usize;
    let c = { let id = dc(&mut s, 0.5, 96_000); s.new_audio_clip(id) } as u32;
    s.add_placement(t, ClipRef::Audio(c), 0.0, 8.0 * PPQN, 0.0, false);
    s.play();
    run(&mut s, 1000);
    s.stop();
    let out = run(&mut s, 600);
    let n = (XFADE_S * SR as f64) as usize;
    assert!(out[0] > 0.4);
    assert!(out.windows(2).take(n).all(|w| w[1] <= w[0] + 1e-6));
    assert!(out[n / 2] > 0.1 && out[n / 2] < 0.4);
    assert!(out[n + 2..].iter().all(|v| v.abs() < 1e-6));
}

#[test]
fn adjacent_audio_placements_crossfade() {
    let mut s = Session::new(SR);
    let t = s.add_track(TrackKind::Audio) as usize;
    let a = { let id = dc(&mut s, 0.5, 96_000); s.new_audio_clip(id) } as u32;
    let b = { let id = dc(&mut s, -0.5, 96_000); s.new_audio_clip(id) } as u32;
    s.add_placement(t, ClipRef::Audio(a), 0.0, PPQN, 0.0, false);
    s.add_placement(t, ClipRef::Audio(b), PPQN, PPQN, 0.0, false);
    s.play();
    let out = run(&mut s, 48_000);
    let edge = 24_000;
    let max_step = out[edge - 1000..edge + 1000].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    assert!(max_step < 0.01, "step {max_step}");
    assert!(out[edge + 300] < -0.45);
}

#[test]
fn warp_markers_keep_full_precision() {
    let mut s = Session::new(SR);
    let c = { let id = dc(&mut s, 0.1, 480_000); s.new_audio_clip(id) } as usize;
    s.set_warp(c, true, 120.0);
    let clip = s.audio_clip_mut(c).unwrap();
    assert!(clip.set_marker(1, 123_456.789_012_345, 2.000_000_123_456));
    assert_eq!(clip.markers[1].sample, 123_456.789_012_345);
    assert_eq!(clip.markers[1].beat, 2.000_000_123_456);
    assert!(!clip.set_marker(1, -5.0, 2.0));
    assert!(clip.set_marker(2, 470_000.0, 18.0));
    assert!(clip.remove_marker(1));
    assert!(!clip.remove_marker(1));
}
