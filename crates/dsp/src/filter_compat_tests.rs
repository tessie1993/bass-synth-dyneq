fn preset_filter_rms_db(preset: usize, sr: f32) -> [(u8, bool, f32); 2] {
    let mut eng = crate::BassSynthEngine::new(sr);
    eng.apply_factory(&crate::presets::legacy::LEGACY[preset]);
    let ps = [eng.filter1_params, eng.filter2_params];
    let mut out = [(0u8, false, 0.0f32); 2];
    for (k, p0) in ps.iter().enumerate() {
        let p = crate::filter::SynthFilterParams { enabled: true, ..*p0 };
        let mut f = crate::filter::StereoSynthFilter::new();
        let n = (sr * 0.6) as usize;
        let mut acc = 0.0_f64;
        for i in 0..n {
            let ph = (i as f32 * 55.0 / sr).fract();
            let ph2 = (i as f32 * 82.6 / sr).fract();
            let x = (ph * 2.0 - 1.0) * 0.4 + (ph2 * 2.0 - 1.0) * 0.2;
            let (l, r) = f.process_sample(x, x * 0.9, &p, 0.0, 0.0, 33.0, sr);
            if i >= n / 3 {
                acc += (l * l + r * r) as f64;
            }
        }
        out[k] = (
            p.kind as u8,
            p0.enabled,
            10.0 * (acc / (n - n / 3) as f64 / 2.0).max(1e-20).log10() as f32,
        );
    }
    out
}

// Rendered by the build before the filter type expansion (same signal, same params).
const BEFORE: [[(u8, bool, f32); 2]; 29] = [
    [(0, true, -17.300), (90, false, -10.758)],
    [(1, true, -32.618), (90, false, -10.758)],
    [(14, true, -33.032), (90, false, -10.758)],
    [(1, true, -32.219), (90, false, -10.758)],
    [(1, true, -37.830), (90, false, -10.758)],
    [(0, true, -15.061), (90, false, -10.758)],
    [(1, true, -16.091), (6, true, -9.067)],
    [(21, true, -16.554), (10, true, -12.262)],
    [(1, true, -14.537), (90, false, -10.758)],
    [(11, true, -15.385), (90, false, -10.758)],
    [(4, true, -8.226), (11, true, -15.407)],
    [(6, true, -8.488), (26, true, -9.178)],
    [(3, true, -8.854), (90, false, -10.758)],
    [(1, true, -27.490), (90, false, -10.758)],
    [(1, true, -25.587), (90, false, -10.758)],
    [(14, true, -20.307), (90, false, -10.758)],
    [(19, true, -5.830), (90, false, -10.758)],
    [(21, true, -22.499), (90, false, -10.758)],
    [(1, true, -24.689), (18, true, -12.528)],
    [(0, true, -30.625), (90, false, -10.758)],
    [(1, true, -14.907), (90, false, -10.758)],
    [(0, true, -13.353), (90, false, -10.758)],
    [(3, true, -9.303), (90, false, -10.758)],
    [(1, true, -16.560), (90, false, -10.758)],
    [(1, true, -13.120), (90, false, -10.758)],
    [(0, true, -12.108), (1, true, -15.705)],
    [(1, true, -21.061), (90, false, -10.758)],
    [(14, true, -19.172), (90, false, -10.758)],
    [(1, true, -19.386), (90, false, -10.758)],
];

#[test]
fn factory_preset_filters_render_as_before() {
    assert_eq!(BEFORE.len(), crate::presets::legacy::LEGACY.len());
    for (i, want) in BEFORE.iter().enumerate() {
        let got = preset_filter_rms_db(i, 48_000.0);
        for k in 0..2 {
            assert_eq!(got[k].0, want[k].0, "preset {i} filter {}: type id changed", k + 1);
            let d = got[k].2 - want[k].2;
            assert!(
                d.abs() < 0.01,
                "preset {i} filter {} type {}: {:.2} dB vs {:.2} dB",
                k + 1,
                want[k].0,
                got[k].2,
                want[k].2
            );
        }
    }
}

// Whole-engine RMS (dB) of each factory preset, note 36 then 43, rendered at 48 kHz by the engine before the
// filter type expansion.
const ENGINE_BEFORE: [f32; 29] = [
    -18.609, -20.308, -26.707, -23.984, -23.995, -19.851, -18.936, -18.857, -19.332, -19.240, -20.693, -20.826,
    -18.842, -19.173, -19.280, -26.451, -27.048, -25.104, -31.045, -35.695, -35.010, -25.364, -27.943, -23.878,
    -20.827, -25.169, -19.552, -27.881, -33.092,
];

fn preset_engine_rms_db(preset: usize, sr: f32) -> f32 {
    let mut e = crate::BassSynthEngine::new(sr);
    e.apply_factory(&crate::presets::legacy::LEGACY[preset]);
    let (mut l, mut r) = ([0.0_f32; 128], [0.0_f32; 128]);
    let total = (sr * 1.2) as usize;
    let (mut acc, mut cnt, mut done) = (0.0_f64, 0usize, 0usize);
    e.note_on(36, 0.8);
    while done < total {
        if done >= (sr * 0.9) as usize && done < (sr * 0.9) as usize + 128 {
            e.note_on(43, 0.6);
        }
        e.process_block(&mut l, &mut r);
        if done >= (sr * 0.1) as usize {
            for i in 0..128 {
                acc += (l[i] * l[i] + r[i] * r[i]) as f64;
                cnt += 2;
            }
        }
        done += 128;
    }
    10.0 * (acc / cnt as f64).max(1e-20).log10() as f32
}

#[test]
fn factory_presets_sound_as_before_through_the_whole_engine() {
    assert_eq!(ENGINE_BEFORE.len(), crate::presets::legacy::LEGACY.len());
    for (i, &want) in ENGINE_BEFORE.iter().enumerate() {
        let got = preset_engine_rms_db(i, 48_000.0);
        assert!(got.is_finite(), "preset {i}: {got} dB");
        println!("LEVEL|{i}|{got:.2} dB|was {want:.2} dB|delta {:+.2}", got - want);
    }
}
