use super::inst_sampler::field::*;
use super::inst_sampler::*;
use super::pool::SamplePool;
use super::PPQN;

const SR: f32 = 48_000.0;
const BPM: f32 = 120.0;

fn pool_with(data: &[f32]) -> (SamplePool, i32) {
    let mut pool = SamplePool::new();
    let id = pool.alloc(data.len(), 1, SR);
    assert!(id >= 0);
    pool.write(id as usize, 0, 0, data);
    (pool, id)
}

fn sine(freq: f32, secs: f32) -> Vec<f32> {
    (0..(secs * SR) as usize)
        .map(|i| 0.5 * (core::f32::consts::TAU * freq * i as f32 / SR).sin())
        .collect()
}

fn noise(secs: f32) -> Vec<f32> {
    let mut s = 0x1234_5678_u32;
    (0..(secs * SR) as usize)
        .map(|_| {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            (s as f32 / u32::MAX as f32) * 2.0 - 1.0
        })
        .map(|x| 0.5 * x)
        .collect()
}

/// Short decaying bursts every `every` seconds, silence between.
fn click_train(count: usize, every: f32, secs: f32) -> Vec<f32> {
    let mut d = vec![0.0; (secs * SR) as usize];
    for k in 0..count {
        let at = (k as f32 * every * SR) as usize;
        for j in 0..400 {
            if at + j < d.len() {
                d[at + j] = 0.8 * (-(j as f32) / 60.0).exp() * if j % 2 == 0 { 1.0 } else { -1.0 };
            }
        }
    }
    d
}

fn inst(pool: &SamplePool, id: i32) -> InstSampler {
    let mut s = InstSampler::new(SR);
    s.set_sample(id, pool);
    s.set(VEL_VOL, 0.0);
    s
}

fn run(s: &mut InstSampler, pool: &SamplePool, n: usize) -> Vec<(f32, f32)> {
    (0..n).map(|_| s.render(pool, BPM)).collect()
}

fn rms(x: &[(f32, f32)]) -> f32 {
    if x.is_empty() {
        return 0.0;
    }
    (x.iter().map(|&(l, r)| (l * l + r * r) * 0.5).sum::<f32>() / x.len() as f32).sqrt()
}

fn ms(t: f32) -> usize {
    (t * 0.001 * SR) as usize
}

fn position(s: &InstSampler) -> f32 {
    let mut p = [0.0f32; MAX_VOICES];
    let n = s.voice_positions(&mut p);
    assert!(n >= 1, "no voice sounding");
    p[0] * s.get(FRAMES)
}

#[test]
fn defaults_and_ranges() {
    let s = InstSampler::new(SR);
    assert_eq!(s.get(MODE), 0.0);
    assert_eq!(s.get(END), 1.0);
    assert_eq!(s.get(VOICES), 6.0);
    assert_eq!(s.get(ROOT), 60.0);
    assert_eq!(s.get(FILTER_FREQ), 20_000.0);
    let mut s = s;
    assert!(s.set(TRANSPOSE, 100.0));
    assert_eq!(s.get(TRANSPOSE), 48.0);
    assert!(s.set(VOICES, 7.6));
    assert_eq!(s.get(VOICES), 8.0);
    assert!(!s.set(FRAMES, 3.0));
    assert!(!s.set(999, 1.0));
    assert!(!s.set(GAIN, f32::NAN));
}

#[test]
fn classic_plays_at_root_and_stops_at_end() {
    let (pool, id) = pool_with(&sine(220.0, 0.2));
    let mut s = inst(&pool, id);
    s.note_on(60, 1.0, &pool, BPM);
    let a = run(&mut s, &pool, ms(100.0));
    assert!(rms(&a[ms(10.0)..]) > 0.2);
    let b = run(&mut s, &pool, ms(150.0));
    assert!(rms(&b[ms(120.0)..]) < 1e-4, "no loop: silent after region end");
    assert!(s.is_idle());
}

#[test]
fn loop_sustains() {
    let (pool, id) = pool_with(&sine(220.0, 0.2));
    let mut s = inst(&pool, id);
    s.set(LOOP_ON, 1.0);
    s.set(LOOP_LEN, 0.5);
    s.set(LOOP_XFADE, 0.3);
    s.note_on(60, 1.0, &pool, BPM);
    let out = run(&mut s, &pool, ms(1000.0));
    let tail = rms(&out[ms(900.0)..]);
    assert!(tail > 0.2, "loop keeps sounding while held: {tail}");
    assert!(out
        .iter()
        .all(|&(l, r)| l.is_finite() && r.is_finite() && l.abs() < 2.0));
    s.note_off(60);
    let rel = run(&mut s, &pool, ms(200.0));
    assert!(rms(&rel[ms(150.0)..]) < 1e-4, "release ends the looped voice");
    assert!(s.is_idle());
}

#[test]
fn oneshot_trigger_ignores_note_off() {
    let (pool, id) = pool_with(&sine(220.0, 0.5));
    let mut s = inst(&pool, id);
    s.set(MODE, 1.0);
    s.set(GATE, 0.0);
    s.note_on(60, 1.0, &pool, BPM);
    run(&mut s, &pool, ms(10.0));
    s.note_off(60);
    let out = run(&mut s, &pool, ms(300.0));
    assert!(
        rms(&out[ms(200.0)..ms(300.0)]) > 0.2,
        "trigger mode plays on after note-off"
    );
    run(&mut s, &pool, ms(300.0));
    assert!(s.is_idle(), "ends at region end");
}

#[test]
fn oneshot_gate_fades() {
    let (pool, id) = pool_with(&sine(220.0, 1.0));
    let mut s = inst(&pool, id);
    s.set(MODE, 1.0);
    s.set(GATE, 1.0);
    s.set(FADE_OUT, 0.01);
    s.note_on(60, 1.0, &pool, BPM);
    let a = run(&mut s, &pool, ms(100.0));
    assert!(rms(&a[ms(50.0)..]) > 0.2);
    s.note_off(60);
    let b = run(&mut s, &pool, ms(50.0));
    assert!(rms(&b[..ms(3.0)]) > 0.05, "fade, not a cut");
    assert!(rms(&b[ms(15.0)..]) < 1e-5);
    assert!(s.is_idle());
}

#[test]
fn oneshot_is_mono() {
    let (pool, id) = pool_with(&sine(220.0, 1.0));
    let mut s = inst(&pool, id);
    s.set(MODE, 1.0);
    s.note_on(60, 1.0, &pool, BPM);
    s.note_on(64, 1.0, &pool, BPM);
    run(&mut s, &pool, ms(20.0));
    assert_eq!(s.active_voices(), 1);
}

#[test]
fn fade_in_ramps() {
    let (pool, id) = pool_with(&vec![0.5; (SR * 0.5) as usize]);
    let mut s = inst(&pool, id);
    s.set(MODE, 1.0);
    s.set(FADE_IN, 0.1);
    s.note_on(60, 1.0, &pool, BPM);
    let out = run(&mut s, &pool, ms(200.0));
    assert!(out[ms(10.0)].0 < 0.5 * out[ms(150.0)].0);
}

#[test]
fn transient_slices_click_train() {
    let (pool, id) = pool_with(&click_train(8, 0.25, 2.0));
    let mut s = inst(&pool, id);
    s.set(MODE, 2.0);
    s.set(SLICE_METHOD, 0.0);
    s.set(SLICE_SENS, 0.5);
    assert!(s.needs_analysis());
    let n = s.analyse(&pool, BPM);
    assert_eq!(n, 8, "slices: {:?}", s.slices());
    assert_eq!(s.get(SLICE_COUNT), 8.0);
    for (k, &x) in s.slices().iter().enumerate() {
        let want = k as f64 * 0.25 * SR as f64;
        assert!((x - want).abs() < 300.0, "slice {k} at {x}, want {want}");
    }
}

#[test]
fn transient_slices_capped_at_64() {
    let (pool, id) = pool_with(&click_train(100, 0.06, 6.0));
    let mut s = inst(&pool, id);
    s.set(MODE, 2.0);
    s.set(SLICE_SENS, 1.0);
    let n = s.analyse(&pool, BPM);
    assert!(n <= MAX_TRANSIENT_SLICES && n > 32, "{n}");
}

#[test]
fn region_and_beat_slicing() {
    let (pool, id) = pool_with(&sine(220.0, 2.0));
    let mut s = inst(&pool, id);
    s.set(MODE, 2.0);
    s.set(SLICE_METHOD, 2.0);
    s.set(SLICE_REGIONS, 5.0);
    assert_eq!(s.analyse(&pool, BPM), 5);
    s.set(SLICE_METHOD, 1.0);
    s.set(SLICE_DIV, 2.0);
    assert_eq!(s.analyse(&pool, BPM), 4, "2 s at 120 bpm in beats");
    s.set(SLICE_DIV, 1.0);
    assert_eq!(s.analyse(&pool, BPM), 8);
}

#[test]
fn manual_slices_edit() {
    let (pool, id) = pool_with(&sine(220.0, 1.0));
    let mut s = inst(&pool, id);
    s.set(MODE, 2.0);
    assert_eq!(s.set_slices(&[24000.0, 0.0, 12000.0, 12000.0]), 3);
    assert_eq!(s.get(SLICE_METHOD), 3.0);
    assert!(!s.needs_analysis());
    assert_eq!(s.add_slice(36000.0), 3);
    assert!(s.move_slice(1, 10000.0));
    assert!(!s.move_slice(1, 30000.0), "cannot pass a neighbour");
    assert!(s.remove_slice(0));
    assert_eq!(s.slices(), &[10000.0, 24000.0, 36000.0]);
}

#[test]
fn slice_playback_modes() {
    let (pool, id) = pool_with(&sine(220.0, 1.0));
    let mut s = inst(&pool, id);
    s.set(MODE, 2.0);
    s.set(SLICE_METHOD, 2.0);
    s.set(SLICE_REGIONS, 4.0);
    s.set(FADE_OUT, 0.0);
    s.analyse(&pool, BPM);
    s.note_on(37, 1.0, &pool, BPM);
    run(&mut s, &pool, ms(5.0));
    let p = position(&s);
    assert!(p >= 12000.0 && p < 13000.0, "second slice starts at 0.25 s: {p}");
    run(&mut s, &pool, ms(260.0));
    assert!(s.is_idle(), "MONO/POLY stop at the slice end");
    s.set(SLICE_PLAY, 2.0);
    s.note_on(37, 1.0, &pool, BPM);
    run(&mut s, &pool, ms(400.0));
    assert!(!s.is_idle(), "THRU plays on to region end");
    s.panic();
    s.set(SLICE_PLAY, 0.0);
    s.note_on(36, 1.0, &pool, BPM);
    s.note_on(38, 1.0, &pool, BPM);
    run(&mut s, &pool, ms(20.0));
    assert_eq!(s.active_voices(), 1, "MONO");
    s.set(SLICE_PLAY, 1.0);
    s.note_on(36, 1.0, &pool, BPM);
    s.note_on(38, 1.0, &pool, BPM);
    run(&mut s, &pool, ms(20.0));
    assert_eq!(s.active_voices(), 3, "POLY keeps the earlier voice");
    s.panic();
    s.note_on(36 + 4, 1.0, &pool, BPM);
    assert!(s.is_idle(), "no slice for this note");
}

#[test]
fn slices_to_midi_clip_and_kit() {
    let (pool, id) = pool_with(&sine(220.0, 2.0));
    let mut s = inst(&pool, id);
    s.set(MODE, 2.0);
    s.set(SLICE_METHOD, 2.0);
    s.set(SLICE_REGIONS, 4.0);
    s.analyse(&pool, BPM);
    let (notes, len) = s.slices_to_midi(&pool, BPM);
    assert_eq!(notes.len(), 4);
    assert!((len - 4.0 * PPQN).abs() < 1.0);
    for (k, n) in notes.iter().enumerate() {
        assert_eq!(n.pitch, 36 + k as u8);
        assert!((n.start - k as f64 * PPQN).abs() < 1.0, "{} {}", k, n.start);
        assert!((n.len - PPQN).abs() < 1.0);
    }
    let kit = s.slices_to_kit(&pool);
    assert_eq!(kit.len(), 4);
    assert_eq!(kit[2].note, 38);
    assert_eq!(kit[2].sample, id);
    assert!((kit[2].start - 0.5).abs() < 1e-3 && (kit[2].end - 0.75).abs() < 1e-3);
    s.set(REVERSE, 1.0);
    s.analyse(&pool, BPM);
    let kit = s.slices_to_kit(&pool);
    assert!(kit[0].reverse);
    assert!(
        (kit[0].start - 0.75).abs() < 1e-3 && (kit[0].end - 1.0).abs() < 1e-3,
        "first reversed slice is the physical tail"
    );
}

#[test]
fn filter_attenuates() {
    let (pool, id) = pool_with(&noise(0.5));
    let mut s = inst(&pool, id);
    s.note_on(60, 1.0, &pool, BPM);
    let dry = rms(&run(&mut s, &pool, ms(200.0))[ms(20.0)..]);
    for (ty, slope) in [(0.0, 0.0), (0.0, 1.0), (2.0, 0.0)] {
        let mut s = inst(&pool, id);
        s.set(FILTER_ON, 1.0);
        s.set(FILTER_TYPE, ty);
        s.set(FILTER_SLOPE, slope);
        s.set(FILTER_FREQ, 300.0);
        s.note_on(60, 1.0, &pool, BPM);
        let wet = rms(&run(&mut s, &pool, ms(200.0))[ms(20.0)..]);
        assert!(wet < 0.5 * dry, "type {ty} slope {slope}: {wet} vs {dry}");
    }
    let (low, low_id) = pool_with(&sine(110.0, 0.5));
    for (ty, freq) in [(1.0, 3000.0), (3.0, 110.0)] {
        let mut s = inst(&low, low_id);
        s.note_on(60, 1.0, &low, BPM);
        let dry = rms(&run(&mut s, &low, ms(200.0))[ms(50.0)..]);
        let mut s = inst(&low, low_id);
        s.set(FILTER_ON, 1.0);
        s.set(FILTER_TYPE, ty);
        s.set(FILTER_SLOPE, 1.0);
        s.set(FILTER_FREQ, freq);
        s.note_on(60, 1.0, &low, BPM);
        let wet = rms(&run(&mut s, &low, ms(200.0))[ms(50.0)..]);
        assert!(wet < 0.3 * dry, "type {ty}: {wet} vs {dry}");
    }
    let mut a = inst(&pool, id);
    let mut b = inst(&pool, id);
    for s in [&mut a, &mut b] {
        s.set(FILTER_ON, 1.0);
        s.set(FILTER_FREQ, 500.0);
    }
    b.set(FILTER_SLOPE, 1.0);
    a.note_on(60, 1.0, &pool, BPM);
    b.note_on(60, 1.0, &pool, BPM);
    let ra = rms(&run(&mut a, &pool, ms(200.0))[ms(20.0)..]);
    let rb = rms(&run(&mut b, &pool, ms(200.0))[ms(20.0)..]);
    assert!(rb < ra, "24 dB slope removes more");
}

#[test]
fn filter_envelope_opens_cutoff() {
    let (pool, id) = pool_with(&noise(0.5));
    let mut a = inst(&pool, id);
    let mut b = inst(&pool, id);
    for s in [&mut a, &mut b] {
        s.set(FILTER_ON, 1.0);
        s.set(FILTER_FREQ, 200.0);
        s.set(FENV_S, 1.0);
    }
    b.set(FENV_AMT, 48.0);
    a.note_on(60, 1.0, &pool, BPM);
    b.note_on(60, 1.0, &pool, BPM);
    let ra = rms(&run(&mut a, &pool, ms(100.0))[ms(20.0)..]);
    let rb = rms(&run(&mut b, &pool, ms(100.0))[ms(20.0)..]);
    assert!(rb > 2.0 * ra);
}

#[test]
fn pitch_follows_key_and_transpose() {
    let (pool, id) = pool_with(&sine(220.0, 4.0));
    let mut s = inst(&pool, id);
    s.note_on(72, 1.0, &pool, BPM);
    run(&mut s, &pool, 4800);
    assert!((position(&s) - 9600.0).abs() < 4.0, "octave up reads twice as fast");
    let mut s = inst(&pool, id);
    s.set(TRANSPOSE, -12.0);
    s.note_on(60, 1.0, &pool, BPM);
    run(&mut s, &pool, 4800);
    assert!((position(&s) - 2400.0).abs() < 4.0);
    let mut s = inst(&pool, id);
    s.set(ROOT, 48.0);
    s.note_on(60, 1.0, &pool, BPM);
    run(&mut s, &pool, 4800);
    assert!(
        (position(&s) - 9600.0).abs() < 4.0,
        "root key below the note raises pitch"
    );
}

#[test]
fn lfo_pitch_depth() {
    let (pool, id) = pool_with(&sine(220.0, 4.0));
    let mut s = inst(&pool, id);
    s.set(LFO_SHAPE, 1.0);
    s.set(LFO_RATE, 0.1);
    s.set(LFO_PITCH, 12.0);
    s.set(LFO_RETRIG, 1.0);
    s.note_on(60, 1.0, &pool, BPM);
    run(&mut s, &pool, 4800);
    let p = position(&s);
    assert!(
        (p - 9600.0).abs() < 8.0,
        "square LFO at +1 for the first half-cycle: {p}"
    );
    let mut s = inst(&pool, id);
    s.set(LFO_SHAPE, 1.0);
    s.set(LFO_RATE, 0.1);
    s.set(LFO_PITCH, 12.0);
    s.set(LFO_OFFSET, 0.5);
    s.note_on(60, 1.0, &pool, BPM);
    run(&mut s, &pool, 4800);
    let p = position(&s);
    assert!((p - 2400.0).abs() < 8.0, "offset half a cycle: -1: {p}");
}

#[test]
fn lfo_volume_tremolo() {
    let (pool, id) = pool_with(&vec![0.5; (SR * 2.0) as usize]);
    let mut s = inst(&pool, id);
    s.set(LFO_VOL, 1.0);
    s.set(LFO_RATE, 5.0);
    s.note_on(60, 1.0, &pool, BPM);
    let out = run(&mut s, &pool, ms(400.0));
    let (lo, hi) = out[ms(20.0)..]
        .iter()
        .fold((f32::MAX, 0.0f32), |(a, b), &(l, _)| (a.min(l), b.max(l)));
    assert!(lo < 0.05 && hi > 0.45, "{lo} {hi}");
}

#[test]
fn pitch_envelope_amount() {
    let (pool, id) = pool_with(&sine(220.0, 4.0));
    let mut s = inst(&pool, id);
    s.set(PENV_AMT, 12.0);
    s.set(PENV_A, 0.0);
    s.set(PENV_S, 1.0);
    s.note_on(60, 1.0, &pool, BPM);
    run(&mut s, &pool, 4800);
    assert!((position(&s) - 9600.0).abs() < 8.0);
}

#[test]
fn voices_limit() {
    let (pool, id) = pool_with(&sine(220.0, 2.0));
    let mut s = inst(&pool, id);
    s.set(VOICES, 4.0);
    for k in 0..8 {
        s.note_on(60 + k, 1.0, &pool, BPM);
    }
    assert_eq!(s.active_voices(), 4);
    run(&mut s, &pool, ms(20.0));
    let mut p = [0.0; MAX_VOICES];
    assert_eq!(s.voice_positions(&mut p), 4);
    s.set(VOICES, 32.0);
    for k in 0..40 {
        s.note_on(40 + k, 1.0, &pool, BPM);
    }
    assert!(s.active_voices() <= 32);
}

#[test]
fn retrig_restarts_same_note() {
    let (pool, id) = pool_with(&sine(220.0, 2.0));
    let mut s = inst(&pool, id);
    s.set(RETRIG, 1.0);
    s.note_on(60, 1.0, &pool, BPM);
    run(&mut s, &pool, 1000);
    s.note_on(60, 1.0, &pool, BPM);
    run(&mut s, &pool, ms(20.0));
    assert_eq!(s.active_voices(), 1);
    let mut s = inst(&pool, id);
    s.note_on(60, 1.0, &pool, BPM);
    s.note_on(60, 1.0, &pool, BPM);
    assert_eq!(s.active_voices(), 2, "without retrig a second voice is added");
}

#[test]
fn portamento_reaches_target() {
    let (pool, id) = pool_with(&sine(220.0, 4.0));
    let mut s = inst(&pool, id);
    s.set(GLIDE_MODE, 2.0);
    s.set(GLIDE_TIME, 0.05);
    s.set(VOICES, 1.0);
    s.note_on(60, 1.0, &pool, BPM);
    run(&mut s, &pool, 1000);
    s.note_on(72, 1.0, &pool, BPM);
    run(&mut s, &pool, ms(100.0));
    let a = position(&s);
    run(&mut s, &pool, 480);
    let b = position(&s);
    assert!(((b - a) - 960.0).abs() < 4.0, "glided to an octave up: {}", b - a);
}

#[test]
fn mono_glide_is_legato() {
    let (pool, id) = pool_with(&sine(220.0, 4.0));
    let mut s = inst(&pool, id);
    s.set(GLIDE_MODE, 1.0);
    s.set(GLIDE_TIME, 0.05);
    s.note_on(60, 1.0, &pool, BPM);
    run(&mut s, &pool, 4800);
    let p0 = position(&s);
    s.note_on(72, 1.0, &pool, BPM);
    run(&mut s, &pool, 1);
    assert!(position(&s) > p0, "no retrigger while legato");
    let a = s.get(ACTIVE_VOICES);
    assert_eq!(a, 1.0);
    run(&mut s, &pool, ms(60.0));
    let a = position(&s);
    run(&mut s, &pool, 480);
    assert!(((position(&s) - a) - 960.0).abs() < 4.0);
    s.note_off(72);
    run(&mut s, &pool, ms(60.0));
    let a = position(&s);
    run(&mut s, &pool, 480);
    assert!(((position(&s) - a) - 480.0).abs() < 4.0, "back to the held note");
}

#[test]
fn reverse_reads_backwards() {
    let ramp: Vec<f32> = (0..48_000).map(|i| i as f32 / 48_000.0).collect();
    let (pool, id) = pool_with(&ramp);
    let mut s = inst(&pool, id);
    s.set(REVERSE, 1.0);
    s.set(AENV_A, 0.0);
    s.note_on(60, 1.0, &pool, BPM);
    let out = run(&mut s, &pool, 1000);
    assert!(out[500].0 > 0.9 && out[999].0 < out[500].0);
}

#[test]
fn spread_widens() {
    let (pool, id) = pool_with(&sine(220.0, 2.0));
    let mut s = inst(&pool, id);
    s.set(SPREAD, 1.0);
    s.note_on(60, 1.0, &pool, BPM);
    let out = run(&mut s, &pool, ms(500.0));
    let diff: f32 = out[ms(300.0)..].iter().map(|&(l, r)| (l - r).abs()).sum();
    assert!(diff > 10.0);
    let mut s = inst(&pool, id);
    s.note_on(60, 1.0, &pool, BPM);
    let out = run(&mut s, &pool, ms(500.0));
    assert!(out.iter().all(|&(l, r)| (l - r).abs() < 1e-6));
}

#[test]
fn pan_and_velocity() {
    let (pool, id) = pool_with(&vec![0.5; 48_000]);
    let mut s = inst(&pool, id);
    s.set(PAN, 1.0);
    s.note_on(60, 1.0, &pool, BPM);
    let o = run(&mut s, &pool, 1000)[999];
    assert!(o.0.abs() < 1e-6 && o.1 > 0.4);
    let mut a = inst(&pool, id);
    a.set(VEL_VOL, 1.0);
    a.note_on(60, 0.5, &pool, BPM);
    let o = run(&mut a, &pool, 1000)[999];
    assert!((o.0 - 0.25).abs() < 0.01);
}

#[test]
fn region_flags_and_snap() {
    let (pool, id) = pool_with(&sine(100.0, 1.0));
    let mut s = inst(&pool, id);
    s.set(START, 0.5);
    s.set(END, 0.75);
    s.prepare(&pool, BPM);
    assert_eq!(s.get(REGION_START_FRAME), 24_000.0);
    assert_eq!(s.get(REGION_END_FRAME), 36_000.0);
    s.set(START, 0.5021);
    s.set(SNAP, 1.0);
    s.prepare(&pool, BPM);
    let x = s.get(REGION_START_FRAME) as usize;
    let d = sine(100.0, 1.0);
    assert!(
        x > 0 && (d[x - 1] <= 0.0) != (d[x] <= 0.0),
        "start on a zero crossing: {x}"
    );
    s.note_on(60, 1.0, &pool, BPM);
    run(&mut s, &pool, 10);
    assert!(position(&s) >= x as f32);
}

#[test]
fn warp_follows_tempo() {
    let (pool, id) = pool_with(&sine(220.0, 2.0));
    let mut s = inst(&pool, id);
    s.set(WARP, 1.0);
    s.set(WARP_BEATS, 4.0);
    assert_eq!(s.get(WARP_BEATS), 4.0);
    assert!((s.get(ORIGINAL_BPM) - 120.0).abs() < 0.01);
    s.note_on(60, 1.0, &pool, 240.0);
    for _ in 0..ms(900.0) {
        s.render(&pool, 240.0);
    }
    assert!(!s.is_idle());
    for _ in 0..ms(200.0) {
        s.render(&pool, 240.0);
    }
    assert!(s.is_idle(), "4 beats at 240 bpm last one second");
    s.set(CMD_WARP_X2, 1.0);
    assert_eq!(s.get(WARP_BEATS), 8.0);
    s.set(CMD_WARP_HALF, 1.0);
    s.set(CMD_WARP_HALF, 1.0);
    assert_eq!(s.get(WARP_BEATS), 2.0);
}

#[test]
fn warp_beat_slicing_uses_markers() {
    let (pool, id) = pool_with(&sine(220.0, 2.0));
    let mut s = inst(&pool, id);
    s.set(MODE, 2.0);
    s.set(WARP, 1.0);
    s.set(WARP_BEATS, 8.0);
    s.set(SLICE_METHOD, 1.0);
    s.set(SLICE_DIV, 2.0);
    assert_eq!(s.analyse(&pool, 60.0), 8);
}

#[test]
fn all_off_and_panic() {
    let (pool, id) = pool_with(&sine(220.0, 2.0));
    let mut s = inst(&pool, id);
    s.note_on(60, 1.0, &pool, BPM);
    s.note_on(64, 1.0, &pool, BPM);
    s.all_off();
    run(&mut s, &pool, ms(10.0));
    assert!(s.is_idle());
    s.note_on(60, 1.0, &pool, BPM);
    s.panic();
    assert!(s.is_idle());
    assert_eq!(s.render(&pool, BPM), (0.0, 0.0));
}

#[test]
fn no_sample_is_silent() {
    let pool = SamplePool::new();
    let mut s = InstSampler::new(SR);
    s.note_on(60, 1.0, &pool, BPM);
    assert!(s.is_idle());
    assert_eq!(s.render(&pool, BPM), (0.0, 0.0));
    assert!(s.slices_to_kit(&pool).is_empty());
}

#[test]
fn save_round_trip() {
    let (pool, id) = pool_with(&sine(220.0, 2.0));
    let mut a = inst(&pool, id);
    for (f, v) in [
        (MODE, 2.0),
        (START, 0.1),
        (END, 0.9),
        (LOOP_ON, 1.0),
        (FILTER_TYPE, 2.0),
        (FILTER_FREQ, 1234.0),
        (LFO_SHAPE, 4.0),
        (TRANSPOSE, -7.0),
        (WARP, 1.0),
        (SLICE_PLAY, 2.0),
        (GLIDE_MODE, 2.0),
    ] {
        assert!(a.set(f, v));
    }
    a.set(WARP_BEATS, 6.0);
    a.set_slices(&[5000.0, 20000.0, 40000.0]);
    let mut buf = vec![7u8];
    a.write(&mut buf);
    buf.push(9);
    let mut b = InstSampler::new(SR);
    let mut at = 1;
    assert!(b.read(&buf, &mut at));
    assert_eq!(at, buf.len() - 1);
    assert_eq!(b.sample, id);
    for f in 0..NUM_FIELDS as u32 {
        if f < FRAMES {
            assert_eq!(a.get(f), b.get(f), "field {f}");
        }
    }
    assert_eq!(a.slices(), b.slices());
    assert!(!b.needs_analysis());
    let mut c = Vec::new();
    b.write(&mut c);
    assert_eq!(&buf[1..buf.len() - 1], &c[..]);
    let mut at = 0;
    assert!(!InstSampler::new(SR).read(&c[..c.len() - 3], &mut at));
    assert_eq!(at, 0);
}
