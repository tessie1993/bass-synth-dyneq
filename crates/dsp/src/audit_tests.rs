use crate::*;

pub(crate) fn render(eng: &mut BassSynthEngine, frames: usize) -> (Vec<f32>, Vec<f32>) {
    let mut l = vec![0.0_f32; frames];
    let mut r = vec![0.0_f32; frames];
    for (cl, cr) in l.chunks_mut(128).zip(r.chunks_mut(128)) {
        eng.process_block(cl, cr);
    }
    (l, r)
}

pub(crate) fn peak(buf: &[f32]) -> f32 {
    buf.iter().fold(0.0_f32, |m, x| m.max(x.abs()))
}

#[test]
fn engine_is_silent_without_notes_on_every_preset() {
    for preset in 0..presets::NUM_PRESETS {
        let mut eng = BassSynthEngine::new(48_000.0);
        eng.apply_preset(preset);
        let (l, r) = render(&mut eng, 9_600);
        assert!(
            peak(&l) < 1e-6 && peak(&r) < 1e-6,
            "preset {preset} makes sound with no note held"
        );
    }
}

#[test]
fn old_patches_with_kick_params_and_sidechain_bands_still_load() {
    let eng = BassSynthEngine::new(48_000.0);
    let mut text = eng.export_patch();
    text.push_str("6=1\n7=1\n519=1\n520=0\n");
    let mut other = BassSynthEngine::new(48_000.0);
    assert!(other.import_patch(&text));
    assert_eq!(other.get_param(6), 0.0);
    assert_eq!(other.get_param(7), 0.0);
    assert!(
        other.eq.params.bands[0].dynamics.input_tap,
        "a sidechain band keys from the EQ input"
    );
    assert_eq!(other.get_param(520), 1.0);
    let (l, _) = render(&mut other, 24_000);
    assert!(peak(&l) < 1e-6);
    assert!(!other
        .export_patch()
        .lines()
        .any(|l| l.starts_with("6=") || l.starts_with("7=")));
}
