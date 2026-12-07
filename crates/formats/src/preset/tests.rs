use super::*;
use alloc::vec;
use std::path::PathBuf;

fn fixture(name: &str) -> Vec<u8> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures").join(name);
    std::fs::read(p).unwrap()
}

fn expect(name: &str) -> String {
    String::from_utf8(fixture(&format!("{}.expect", name))).unwrap()
}

fn nums(s: &str) -> Vec<f64> {
    s.split([',', ';']).map(|v| v.parse().unwrap()).collect()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
}

/// Compares the mapping of `bytes` with what the JS importer produced (`text`, see fixtures/*.expect).
fn compare_with_js(bytes: &[u8], name: &str, text: &str) -> Result<(), String> {
    let kind = detect(bytes, name).ok_or("not detected")?;
    let m = match import(bytes, kind) {
        Ok(Imported::Preset(m)) => m,
        Ok(_) => return Err("not a preset".into()),
        Err(e) => return Err(e.message),
    };
    let lines = |tag: &str| -> Vec<&str> { text.lines().filter_map(|l| l.strip_prefix(tag)).collect() };
    let counts: Vec<usize> = lines("M ")[0].split(' ').map(|v| v.parse().unwrap()).collect();
    let r = &m.report;
    let check = |ok: bool, what: String| if ok { Ok(()) } else { Err(what) };
    check(
        group(&r.approximated) == lines("A "),
        format!("approximated {:?}", group(&r.approximated)),
    )?;
    check(
        group(&r.unsupported) == lines("D "),
        format!("dropped {:?}", group(&r.unsupported)),
    )?;
    check(
        [r.mapped(), r.approximated.len(), r.unsupported.len()] == counts[..],
        "counts".into(),
    )?;
    let want: Vec<(u32, f64)> = lines("P ")
        .iter()
        .map(|l| {
            let (id, v) = l.split_once(' ').unwrap();
            (id.parse().unwrap(), v.parse().unwrap())
        })
        .collect();
    check(
        m.params.len() == want.len(),
        format!("param count {} vs JS {}", m.params.len(), want.len()),
    )?;
    for (id, v) in want {
        let got = m.get(id).ok_or(format!("param {id} missing"))?;
        check(close(got, v), format!("param {id} = {got}, JS {v}"))?;
    }
    let graphs = lines("G ");
    check(m.graphs.len() == graphs.len(), "graph count".into())?;
    for ((lfo, pts), g) in m.graphs.iter().zip(graphs) {
        let (l, p) = g.split_once(' ').unwrap();
        let flat: Vec<f64> = pts.iter().flatten().map(|v| round_to(*v, 1e4)).collect();
        let js: Vec<f64> = nums(p).iter().map(|v| round_to(*v, 1e4)).collect();
        check(
            *lfo == l.parse::<usize>().unwrap() && flat == js,
            format!("graph {lfo}"),
        )?;
    }
    let w: Vec<usize> = lines("W ").iter().map(|l| l.parse().unwrap()).collect();
    check(
        m.wavetables.iter().map(|w| w.0).collect::<Vec<_>>() == w,
        "wavetables".into(),
    )?;
    check(m.samples.len() == lines("S ").len(), "sample count".into())?;
    for (s, l) in m.samples.iter().zip(lines("S ")) {
        let f: Vec<&str> = l.split(' ').collect();
        let same = (s.osc, s.pcm.len()) == (f[0].parse().unwrap(), f[1].parse().unwrap())
            && close(s.rate, f[2].parse().unwrap())
            && s.pcm.iter().zip(nums(f[3])).all(|(a, b)| close(*a as f64, b));
        check(same, format!("sample {}", s.osc))?;
    }
    Ok(())
}

fn check_preset_against_js(name: &str) {
    if let Err(e) = compare_with_js(&fixture(name), name, &expect(name)) {
        panic!("{name}: {e}");
    }
}

/// `PRESET_JS_EXPECT`: a folder of `*.expect` files written from the JS importer, each starting
/// with `F <path of the preset>`.
#[test]
fn preset_corpus_matches_js() {
    let Some(dir) = std::env::var_os("PRESET_JS_EXPECT")
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
    else {
        return;
    };
    let (mut total, mut bad) = (0, Vec::new());
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let text = std::fs::read_to_string(e.path()).unwrap();
        let Some(file) = text.lines().next().and_then(|l| l.strip_prefix("F ")) else {
            continue;
        };
        total += 1;
        if let Err(msg) = compare_with_js(&std::fs::read(file).unwrap(), file, &text) {
            bad.push(format!("{file}: {msg}"));
        }
    }
    std::println!("JS parity: {}/{} identical", total - bad.len(), total);
    for b in bad.iter().take(20) {
        std::println!("  {}", b.chars().take(400).collect::<String>());
    }
    assert!(bad.is_empty());
}

#[test]
fn new_format_preset_matches_js() {
    check_preset_against_js("fixture.SerumPreset");
}

#[test]
fn legacy_preset_matches_js() {
    check_preset_against_js("fixture.fxp");
}

#[test]
fn shapes_match_js() {
    for name in ["fixture.XferShape", "fixture.shp"] {
        assert_eq!(detect(&fixture(name), name), Some(Kind::Shape));
        let Ok(Imported::Shape(g)) = import(&fixture(name), Kind::Shape) else {
            panic!("{name}")
        };
        let text = expect(name);
        let mut l = text.lines();
        let flags: Vec<bool> = l.next().unwrap()[2..].split(' ').map(|v| v == "1").collect();
        assert_eq!([g.bent, g.truncated], flags[..], "{name}");
        let pts: Vec<f64> = shape_points(&g).iter().flatten().copied().collect();
        assert_eq!(pts, nums(&l.next().unwrap()[4..]), "{name}");
    }
}

#[test]
fn imported_preset_becomes_a_patch() {
    let Ok(Imported::Preset(m)) = import(&fixture("fixture.SerumPreset"), Kind::Preset) else {
        panic!()
    };
    let text = patch_text(&m);
    let mut e = BassSynthEngine::new(48_000.0);
    assert!(e.import_patch(&text));
    assert!((e.get_param(3) - 50.0).abs() < 1e-4);
    assert!(
        text.lines().any(|l| l.starts_with("L0=8,8;0,0,0;0.25,1,0.6")),
        "{}",
        &text[text.len() - 300..]
    );
}

fn container(header: &str, body: &[u8], format: u32) -> Vec<u8> {
    let mut b = MAGIC.to_vec();
    b.extend_from_slice(&(header.len() as u32).to_le_bytes());
    b.extend_from_slice(&0u32.to_le_bytes());
    b.extend_from_slice(header.as_bytes());
    b.extend_from_slice(&(body.len() as u32).to_le_bytes());
    b.extend_from_slice(&format.to_le_bytes());
    b.extend_from_slice(body);
    b
}

fn message(b: &[u8]) -> String {
    match import(b, Kind::Preset) {
        Err(e) => e.message,
        Ok(_) => "ok".into(),
    }
}

#[test]
fn container_errors_match_js_messages() {
    assert_eq!(message(b"XferJson\0"), "Not a reference preset file (too short)");
    assert_eq!(
        message(b"NotXfer at all, really"),
        "Not a reference preset file (unknown format)"
    );
    assert_eq!(message(&container("[1]", b"x", 2)), "Preset header is not an object");
    assert_eq!(message(&container("{bad", b"x", 2)), "Preset header is not valid JSON");
    assert_eq!(
        message(&container("{\"fileType\":\"SerumFX\"}", b"x", 2)),
        "This file is a \"SerumFX\", not a preset"
    );
    assert_eq!(message(&container("{}", b"x", 1)), "Unsupported preset body format 1");
    assert_eq!(message(&container("{}", b"", 2)), "Preset body is empty");
    assert_eq!(
        message(&container("{}", b"\x28\xb5\x2f\xfd\x20\x05", 2)),
        "Preset body size does not match its header"
    );
    assert_eq!(
        message(&container("{}", b"\x28\xb5\x2f\xfd\x00\x05", 2)),
        "Preset body does not declare its size"
    );
    assert_eq!(
        message(&container("{}", b"\x28\xb5\x2f\xfd\x01\x05", 2)),
        "Preset body needs a zstd dictionary (unsupported)"
    );
    assert_eq!(message(&container("{}", b"plain!", 2)), "Preset body is not zstd data");
    let mut big = container("{}", b"x", 2);
    big[9..13].copy_from_slice(&(2u32 << 20).to_le_bytes());
    assert_eq!(message(&big), "Preset header is too large");
    let mut short = container("{\"a\":1}", b"x", 2);
    short.truncate(20);
    assert_eq!(message(&short), "Preset file is truncated (header)");
}

#[test]
fn legacy_errors_match_js_messages() {
    let mut b = vec![0u8; 80];
    b[..4].copy_from_slice(b"CcnK");
    b[8..12].copy_from_slice(b"FxCk");
    assert_eq!(message(&b), "Preset stores no chunk (unsupported)");
    b[8..12].copy_from_slice(b"FPCh");
    assert_eq!(message(&b), "Preset belongs to another plug-in");
    b[16..20].copy_from_slice(b"XfsX");
    assert_eq!(message(&b), "Preset file is truncated (chunk)");
    b[56..60].copy_from_slice(&16u32.to_be_bytes());
    assert_eq!(message(&b), "Preset data is corrupt (not zlib data)");
}

#[test]
fn damaged_fixtures_never_panic() {
    for name in ["fixture.SerumPreset", "fixture.fxp", "fixture.XferShape", "fixture.shp"] {
        let good = fixture(name);
        let kind = detect(&good, name).unwrap();
        for cut in (0..good.len()).step_by(97) {
            let _ = import(&good[..cut], kind);
        }
        let mut seed = 12345u32;
        for _ in 0..300 {
            let mut b = good.clone();
            for _ in 0..4 {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                let i = (seed >> 8) as usize % b.len();
                b[i] ^= (seed >> 3) as u8 | 1;
            }
            let _ = import(&b, kind);
        }
    }
}

#[test]
fn detects_kinds_from_magic_header_and_extension() {
    let shape = container("{\"fileType\":\"XferShape\"}", b"x", 2);
    assert_eq!(detect(&shape, "a.bin"), Some(Kind::Shape));
    assert_eq!(detect(&container("{}", b"x", 2), "a.XferShape"), Some(Kind::Shape));
    assert_eq!(detect(&container("{}", b"x", 2), "a.SerumPreset"), Some(Kind::Preset));
    assert_eq!(detect(b"junk", "a.fxp"), Some(Kind::Preset));
    assert_eq!(detect(b"junk", "a.wav"), None);
    assert_eq!(detect(b"SERUMSHP....", "a"), Some(Kind::Shape));
}

/// Every .SerumPreset / .fxp / .XferShape / .shp under `PRESET_CORPUS` (when set and present) must import.
#[test]
fn preset_corpus_parse_rate() {
    let Some(root) = std::env::var_os("PRESET_CORPUS")
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
    else {
        return;
    };
    let mut stack = vec![root];
    let (mut total, mut ok) = (0usize, 0usize);
    let mut failures: Vec<String> = Vec::new();
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
                continue;
            }
            let name = p.to_string_lossy().into_owned();
            let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
            if !["serumpreset", "fxp", "xfershape", "shp"].contains(&ext.as_str()) {
                continue;
            }
            let b = std::fs::read(&p).unwrap();
            total += 1;
            match detect(&b, &name).map(|k| import(&b, k)) {
                Some(Ok(Imported::Preset(m))) => {
                    let mut eng = BassSynthEngine::new(48_000.0);
                    assert!(eng.import_patch(&patch_text(&m)), "{name}");
                    ok += 1;
                }
                Some(Ok(Imported::Shape(_))) => ok += 1,
                Some(Err(e)) => failures.push(format!("{}: {}", name, e.message)),
                None => failures.push(format!("{}: not detected", name)),
            }
        }
    }
    std::println!("preset corpus: {}/{} imported", ok, total);
    for f in failures.iter().take(20) {
        std::println!("  {}", f);
    }
    assert_eq!(ok, total, "{} files failed", failures.len());
}

fn env_preset(env: usize, keys: &[(&str, f64)]) -> Mapped {
    let mut pp = value::Map::new();
    for &(k, v) in keys {
        pp = pp.with(k, Value::Num(v));
    }
    let data = value::Map::new().with(
        &format!("Env{env}"),
        Value::Map(value::Map::new().with("plainParams", Value::Map(pp))),
    );
    map::map_preset(&data)
}

// An absent attack takes the reference Init: ENV 1 1.0 ms (manual p.184), ENV 2-4 0.5 ms.
#[test]
fn absent_envelope_attack_takes_the_init_figure() {
    let m = env_preset(0, &[("kParamDecay", 1.0)]);
    let get = |id| m.params.iter().find(|p| p.0 == id).map(|p| p.1);
    assert_eq!(get(200), Some(1.0));
    assert_eq!([get(210), get(220), get(290)], [Some(0.5); 3]);
}

// BPM sync imports as the BPM switch with the nearest note values, not as a dropped control.
#[test]
fn envelope_beat_sync_becomes_bpm_mode() {
    use bass_synth_dsp::envelope::{extra_id, nearest_division, X_BPM, X_DIV};
    let m = env_preset(
        1,
        &[
            ("kParamBeatSync", 1.0),
            ("kParamAttack", 0.25),
            ("kParamDecay", 1.0),
            ("kParamRelease", 0.5),
        ],
    );
    let get = |id| m.params.iter().find(|p| p.0 == id).map(|p| p.1);
    assert_eq!(get(extra_id(1, X_BPM)), Some(1.0));
    let want = [250.0, 0.0, 1000.0, 500.0].map(|ms| Some(nearest_division(ms, 120.0) as f64));
    assert_eq!((0..4).map(|k| get(extra_id(1, X_DIV + k))).collect::<Vec<_>>(), want);
    assert_eq!(want[0], Some(11.0), "1/8 at 120 BPM");
    assert!(
        !m.report
            .unsupported
            .iter()
            .any(|e| e.label.contains("Sync") || e.note.contains("BeatSync")),
        "{:?}",
        m.report.unsupported
    );
    assert_eq!(m.report.approximated.len(), 1);
    let off = env_preset(2, &[("kParamBeatSync", 0.0)]);
    assert!(off.report.unsupported.is_empty() && off.report.approximated.is_empty());
    assert_eq!(
        off.params.iter().find(|p| p.0 == extra_id(2, X_BPM)).map(|p| p.1),
        Some(0.0)
    );
}

#[test]
fn loopback_point_number_becomes_the_loop_point() {
    let nums = |v: &[f64]| Value::Arr(v.iter().map(|&x| Value::Num(x)).collect());
    let lfo = |lb: f64| {
        let cd = value::Map::new()
            .with("xVals", nums(&[0.0, 0.3, 0.6, 1.0]))
            .with("yVals", nums(&[0.0, 1.0, 0.5, 0.0]))
            .with("loopbackPointNum", Value::Num(lb));
        value::Map::new().with("LFO0", Value::Map(value::Map::new().with("curveData", Value::Map(cd))))
    };
    assert_eq!(map::map_preset(&lfo(2.0)).get(3723), Some(3.0));
    assert_eq!(
        map::map_preset(&lfo(3.0)).get(3723),
        Some(0.0),
        "the last point means none"
    );
    assert_eq!(map::map_preset(&lfo(65.0)).get(3723), Some(0.0));
}
