use super::*;

const SR: f32 = 48_000.0;

fn mid_crossfade(eq: bool) -> f32 {
    let mut s = Session::new(SR);
    let t = s.add_track(TrackKind::Audio) as usize;
    s.tracks[t].xfade_eq = eq;
    let mut clip = |s: &mut Session| {
        let id = s.pool.alloc(96_000, 1, SR);
        s.pool.write(id as usize, 0, 0, &vec![0.5; 96_000]);
        s.new_audio_clip(id) as u32
    };
    let (a, b) = (clip(&mut s), clip(&mut s));
    s.add_placement(t, ClipRef::Audio(a), 0.0, PPQN, 0.0, false);
    s.add_placement(t, ClipRef::Audio(b), PPQN, PPQN, 0.0, false);
    s.play();
    let out: Vec<f32> = (0..30_000).map(|_| s.process_sample(120.0).l).collect();
    let n = (XFADE_S * SR as f64) as usize;
    out[24_000 + n / 2] / out[23_000]
}

#[test]
fn equal_power_crossfade_keeps_power_and_linear_keeps_amplitude() {
    for i in 0..=10 {
        let (a, b) = xfade_gains(i as f32 / 10.0, true);
        assert!((a * a + b * b - 1.0).abs() < 1e-5);
        let (c, d) = xfade_gains(i as f32 / 10.0, false);
        assert!((c + d - 1.0).abs() < 1e-6);
    }
    assert!((mid_crossfade(false) - 1.0).abs() < 0.02);
    assert!((mid_crossfade(true) - core::f32::consts::SQRT_2).abs() < 0.05);
}
