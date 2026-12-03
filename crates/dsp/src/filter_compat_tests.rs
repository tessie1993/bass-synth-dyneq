fn preset_filter_rms_db(preset: usize, sr: f32) -> [(u8, bool, f32); 2] {
    let mut eng = crate::BassSynthEngine::new(sr);
    eng.apply_preset(preset);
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
        out[k] = (p.kind as u8, p0.enabled, 10.0 * (acc / (n - n / 3) as f64 / 2.0).max(1e-20).log10() as f32);
    }
    out
}


// Rendered by the build before the filter type expansion (same signal, same params).
const BEFORE: [[(u8, bool, f32); 2]; 29] = [
    [(0, true, -17.300), (1, false, -14.344)],
    [(1, true, -32.618), (1, false, -14.344)],
    [(14, true, -33.032), (1, false, -14.344)],
    [(1, true, -32.219), (1, false, -14.344)],
    [(1, true, -37.830), (1, false, -14.344)],
    [(0, true, -15.061), (1, false, -14.344)],
    [(1, true, -16.091), (6, true, -9.067)],
    [(21, true, -16.554), (10, true, -12.262)],
    [(1, true, -14.537), (1, false, -14.344)],
    [(11, true, -15.385), (1, false, -14.344)],
    [(4, true, -8.226), (11, true, -15.407)],
    [(6, true, -8.488), (26, true, -9.178)],
    [(3, true, -8.854), (1, false, -14.344)],
    [(1, true, -27.490), (1, false, -14.344)],
    [(1, true, -25.587), (1, false, -14.344)],
    [(14, true, -20.307), (1, false, -14.344)],
    [(19, true, -5.830), (1, false, -14.344)],
    [(21, true, -22.499), (1, false, -14.344)],
    [(1, true, -24.689), (18, true, -12.528)],
    [(0, true, -30.625), (1, false, -14.344)],
    [(1, true, -14.907), (1, false, -14.344)],
    [(0, true, -13.353), (1, false, -14.344)],
    [(3, true, -9.303), (1, false, -14.344)],
    [(1, true, -16.560), (1, false, -14.344)],
    [(1, true, -13.120), (1, false, -14.344)],
    [(0, true, -12.108), (1, true, -15.705)],
    [(1, true, -21.061), (1, false, -14.344)],
    [(14, true, -19.172), (1, false, -14.344)],
    [(1, true, -19.386), (1, false, -14.344)],
];

#[test]
fn factory_preset_filters_render_as_before() {
    assert_eq!(BEFORE.len(), crate::presets::NUM_PRESETS);
    for (i, want) in BEFORE.iter().enumerate() {
        let got = preset_filter_rms_db(i, 48_000.0);
        for k in 0..2 {
            assert_eq!(got[k].0, want[k].0, "preset {i} filter {}: type id changed", k + 1);
            let d = got[k].2 - want[k].2;
            assert!(d.abs() < 0.5, "preset {i} filter {} type {}: {:.2} dB vs {:.2} dB", k + 1, want[k].0, got[k].2, want[k].2);
        }
    }
}
