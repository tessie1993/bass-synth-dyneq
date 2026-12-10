use super::*;
use crate::factory_fx::tests::{distance, features};

const SR: f32 = 44100.0;
const BLOCK: usize = 128;

fn voice_setup(eng: &mut BassSynthEngine) {
    eng.init_patch();
    eng.set_param(1, 120.0);
    eng.set_param(106, 0.5);
}

fn play(eng: &mut BassSynthEngine, note: u8, on_s: f32, total_s: f32, sweep: Option<f32>) -> Vec<(f32, f32)> {
    let n = (total_s * SR) as usize / BLOCK;
    let off = (on_s * SR) as usize / BLOCK;
    let (mut l, mut r) = (vec![0.0; BLOCK], vec![0.0; BLOCK]);
    let mut out = Vec::with_capacity(n * BLOCK);
    eng.note_on(note, 0.9);
    for b in 0..n {
        if b == off {
            eng.note_off(note);
        }
        if let Some(id) = sweep.map(|_| 182) {
            let x = b as f32 / n as f32;
            eng.set_param(id, 20.0 * 900.0f32.powf(x));
        }
        eng.process_block(&mut l, &mut r);
        out.extend(l.iter().zip(&r).map(|(&a, &b)| (a, b)));
    }
    out
}

fn rms(x: &[(f32, f32)]) -> f32 {
    let s: f64 = x.iter().map(|&(l, r)| (l as f64 * l as f64 + r as f64 * r as f64) * 0.5).sum();
    ((s / x.len().max(1) as f64) as f32).sqrt()
}

fn db(x: f32) -> f32 {
    20.0 * x.max(1e-9).log10()
}

fn peak(x: &[(f32, f32)]) -> f32 {
    x.iter().fold(0.0f32, |m, &(l, r)| m.max(l.abs()).max(r.abs()))
}

#[test]
fn filter_library_shape() {
    assert_eq!(FILTER_PRESETS.len(), 100);
    for c in FILTER_CATEGORIES {
        assert!(FILTER_PRESETS.iter().filter(|p| p.category == c).count() >= 12, "{c}");
    }
    let mut names: Vec<&str> = FILTER_PRESETS.iter().map(|p| p.name).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), FILTER_PRESETS.len());
    for p in FILTER_PRESETS {
        assert!(FILTER_CATEGORIES.contains(&p.category), "{}", p.name);
        assert!(p.name.len() <= 20, "{}", p.name);
        let t = p.params.iter().find(|x| x.0 == 1).map(|x| x.1).unwrap();
        assert!((t as usize) < crate::filter::NUM_FILTER_TYPES, "{}", p.name);
        if p.category == "Rhythmic" || p.category == "Sweep" {
            assert!(p.env.is_some() || p.lfo.is_some(), "{} has no movement", p.name);
        }
    }
}

// A preset loads the menu's Normal type, never its (legacy) twin kept only for old patches.
#[test]
fn filter_presets_use_current_types() {
    use crate::filter::{SynthFilterType, FILTER_TYPE_INFO};
    for p in FILTER_PRESETS {
        let t = p.params.iter().find(|x| x.0 == 1).map(|x| x.1).unwrap();
        let name = SynthFilterType::from_u8(t as u8).info().name;
        if let Some(base) = name.strip_suffix(" (legacy)") {
            assert!(
                !FILTER_TYPE_INFO.iter().any(|i| i.name == base && i.group == "Normal"),
                "{} loads {name}, not {base}",
                p.name
            );
        }
    }
}

fn allowed(id: u32, f: usize) -> bool {
    let (ei, _, li, _) = filter_mod_sources(f);
    let (ei, li) = (ei as u32, li as u32);
    let base = 180 + 10 * f as u32;
    (base..base + 10).contains(&id)
        || (200 + 10 * ei..210 + 10 * ei).contains(&id)
        || (230 + 10 * li..240 + 10 * li).contains(&id)
        || (1360 + 4 * li..1364 + 4 * li).contains(&id)
        || (1700 + 8 * li..1708 + 8 * li).contains(&id)
        || id == 1780 + li
        || matches!(id, 300..=347 | 800..=1055 | 1820..=1851 | 2360..=2391 | 3000..=3319)
}

#[test]
fn filter_apply_touches_one_filter_only() {
    let mut eng = BassSynthEngine::new(SR);
    for f in 0..2 {
        eng.apply_preset(5);
        let before: Vec<f32> = (0..4000).map(|id| eng.get_param(id)).collect();
        let slots_before: Vec<(u8, u32)> = eng.params.mod_slots.iter().map(|s| (s.source as u8, s.dest)).collect();
        for i in 0..FILTER_PRESETS.len() {
            eng.apply_filter_preset(i, f);
            for id in 0..4000u32 {
                if !allowed(id, f) {
                    assert_eq!(eng.get_param(id).to_bits(), before[id as usize].to_bits(), "preset {i} filter {f} changed {id}");
                }
            }
            let base = 180 + 10 * f as u32;
            for &(k, v) in FILTER_PRESETS[i].params {
                let want = if k == 3 { v.min(0.98) } else { v };
                let got = eng.get_param(base + k);
                assert!((got - want).abs() < 1e-3 * want.max(1.0), "preset {i} knob {k}: {got} != {want}");
            }
            let (_, esrc, _, lsrc) = filter_mod_sources(f);
            for (s, b) in eng.params.mod_slots.iter().zip(&slots_before) {
                if (s.source as u8, s.dest) != *b {
                    assert!(s.dest == base + 2 && (s.source == esrc || s.source == lsrc) || s.source == ModSource::None, "preset {i}");
                }
            }
            let routes = eng.params.mod_slots.iter().filter(|s| s.dest == base + 2 && (s.source == esrc || s.source == lsrc)).count();
            let want = FILTER_PRESETS[i].env.map_or(0, |_| 1) + FILTER_PRESETS[i].lfo.map_or(0, |_| 1);
            assert_eq!(routes, want, "preset {i} filter {f}");
        }
    }
}

struct Render {
    note: Vec<(f32, f32)>,
    sweep: Vec<(f32, f32)>,
}

fn render(eng: &mut BassSynthEngine, i: Option<usize>) -> Render {
    voice_setup(eng);
    match i {
        Some(i) => eng.apply_filter_preset(i, 0),
        None => eng.set_param(180, 0.0),
    }
    let note = play(eng, 40, 2.0, 2.5, None);
    voice_setup(eng);
    if let Some(i) = i {
        eng.apply_filter_preset(i, 0);
    }
    let sweep = play(eng, 40, 3.0, 3.0, i.map(|_| 1.0));
    Render { note, sweep }
}

#[test]
fn filter_presets_render_stable_and_distinct() {
    let mut eng = BassSynthEngine::new(SR);
    let dry = render(&mut eng, None);
    let ref_db = db(rms(&dry.note));
    let mut fails = Vec::new();
    let mut feats = Vec::new();
    let mut rows = Vec::new();
    for (i, p) in FILTER_PRESETS.iter().enumerate() {
        let r = render(&mut eng, Some(i));
        let finite = r.note.iter().chain(&r.sweep).all(|&(l, r)| l.is_finite() && r.is_finite());
        if !finite {
            fails.push(format!("{}: not finite", p.name));
            feats.push(vec![vec![0.0]]);
            rows.push(format!("FILTER|{i}|{}|{}|not finite", p.name, p.category));
            continue;
        }
        let lvl = db(rms(&r.note)) - ref_db;
        if !(-30.0..=9.0).contains(&lvl) {
            fails.push(format!("{}: level {lvl:+.1} dB against the open filter", p.name));
        }
        let pk = db(peak(&r.note).max(peak(&r.sweep)));
        if pk > 6.0 {
            fails.push(format!("{}: peak {pk:+.1} dBFS", p.name));
        }
        let q = r.sweep.len() / 6;
        let late = db(rms(&r.sweep[5 * q..]));
        let rise = late - db(rms(&r.sweep));
        if late > db(rms(&r.sweep)) + 12.0 {
            fails.push(format!("{}: sweep grows to {late:.1} dB at the top", p.name));
        }
        feats.push(vec![features(&r.note)]);
        rows.push(format!(
            "FILTER|{i}|{}|{}|rms {:.2}|level {lvl:+.2} (-30..+9)|peak {pk:+.2} (<= +6)|sweep rise {rise:+.2} (<= +12)",
            p.name,
            p.category,
            db(rms(&r.note))
        ));
    }
    let mut nearest = vec![(f32::MAX, usize::MAX); FILTER_PRESETS.len()];
    for i in 0..FILTER_PRESETS.len() {
        for j in i + 1..FILTER_PRESETS.len() {
            if FILTER_PRESETS[i].category == FILTER_PRESETS[j].category {
                let d = distance(&feats[i], &feats[j]);
                if d < nearest[i].0 {
                    nearest[i] = (d, j);
                }
                if d < nearest[j].0 {
                    nearest[j] = (d, i);
                }
                if d < 1.0 {
                    fails.push(format!("{} ~ {}: distance {d:.2} dB", FILTER_PRESETS[i].name, FILTER_PRESETS[j].name));
                }
            }
        }
    }
    if !fails.is_empty() {
        for (row, &(d, j)) in rows.iter_mut().zip(&nearest) {
            if let Some(n) = FILTER_PRESETS.get(j) {
                row.push_str(&format!("|nearest {} {d:.2} (>= 1.00)", n.name));
            }
        }
    }
    assert!(fails.is_empty(), "{} failures:\n{}\n{}", fails.len(), fails.join("\n"), rows.join("\n"));
}

#[test]
#[ignore]
fn filter_report() {
    let mut eng = BassSynthEngine::new(SR);
    let dry = render(&mut eng, None);
    let ref_db = db(rms(&dry.note));
    println!("REF rms {:.1} peak {:.1}", ref_db, db(peak(&dry.note)));
    let mut feats = Vec::new();
    for (i, p) in FILTER_PRESETS.iter().enumerate() {
        let r = render(&mut eng, Some(i));
        println!(
            "FREPORT {:<20} {:<9} lvl {:+6.1} peak {:+5.1} sweep_peak {:+5.1}",
            p.name,
            p.category,
            db(rms(&r.note)) - ref_db,
            db(peak(&r.note)),
            db(peak(&r.sweep))
        );
        feats.push(vec![features(&r.note)]);
    }
    for i in 0..FILTER_PRESETS.len() {
        let mut best = (f32::MAX, 0);
        for j in 0..FILTER_PRESETS.len() {
            if i != j && FILTER_PRESETS[i].category == FILTER_PRESETS[j].category {
                let d = distance(&feats[i], &feats[j]);
                if d < best.0 {
                    best = (d, j);
                }
            }
        }
        println!("FNEAREST {} -> {} {:.2}", FILTER_PRESETS[i].name, FILTER_PRESETS[best.1].name, best.0);
    }
}
