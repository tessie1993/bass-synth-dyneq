use crate::audit_tests::render;
use crate::*;

const SR: f32 = 48_000.0;

fn render_preset(preset: usize) -> Vec<f32> {
    let mut eng = BassSynthEngine::new(SR);
    eng.apply_preset(preset);
    eng.note_on(36, 0.9);
    let (mut l, mut r) = render(&mut eng, 28_800);
    eng.note_on(43, 0.7);
    let (l2, r2) = render(&mut eng, 19_200);
    eng.note_off(36);
    eng.note_off(43);
    let (l3, r3) = render(&mut eng, 24_000);
    l.extend(l2);
    l.extend(l3);
    r.extend(r2);
    r.extend(r3);
    l.into_iter().zip(r).flat_map(|(a, b)| [a, b]).collect()
}

#[test]
#[ignore]
fn dump_factory_preset_renders() {
    let Ok(path) = std::env::var("SC_PRESET_DUMP") else { return };
    let mut bytes = Vec::new();
    for p in 0..presets::NUM_PRESETS {
        for x in render_preset(p) {
            bytes.extend_from_slice(&x.to_le_bytes());
        }
    }
    std::fs::write(path, bytes).unwrap();
}
