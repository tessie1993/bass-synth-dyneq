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

/// `PRESET_JS_EXPECT`: a folder of `*.expect` files recorded from the earlier importer, each starting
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

fn mat_row(ty: &str, p: &str, mid: f64, pp: &[(&str, Value)]) -> Value {
    let mut row = value::Map::new()
        .with("source", Value::Arr(vec![Value::Num(1.0), Value::Num(0.0)]))
        .with("destModuleTypeString", Value::str_v(ty))
        .with("destModuleParamName", Value::str_v(p))
        .with("destModuleID", Value::Num(mid));
    if !pp.is_empty() {
        let mut m = value::Map::new();
        for (k, v) in pp {
            m = m.with(k, v.clone());
        }
        row = row.with("plainParams", Value::Map(m));
    }
    Value::Map(row)
}

fn one_slot(row: Value) -> Mapped {
    map::map_preset(&value::Map::new().with("ModSlot0", row))
}

// ENV 1-4 stages are matrix destinations: EnvN field ids are 200/210/220/290 + stage.
#[test]
fn matrix_envelope_destinations_reach_the_envelope_params() {
    let m = one_slot(mat_row(
        "Env",
        "kParamAttack",
        1.0,
        &[("kParamAmount", Value::Num(50.0))],
    ));
    assert_eq!((m.get(801), m.get(802)), (Some(210.0), Some(0.5)));
    let m = one_slot(mat_row("Env", "kParamHold", 0.0, &[]));
    assert_eq!(m.get(801), Some(201.0));
    let m = one_slot(mat_row("Env", "kParamDecay", 2.0, &[]));
    assert_eq!(m.get(801), Some(222.0));
    let m = one_slot(mat_row("Env", "kParamSustain", 3.0, &[]));
    assert_eq!(m.get(801), Some(293.0));
    let m = one_slot(mat_row("Env", "kParamRelease", 1.0, &[]));
    assert_eq!(m.get(801), Some(214.0));
}

// kParamPitch is the CRS knob; our moddable coarse pitch is 3700 + oscillator.
#[test]
fn matrix_oscillator_pitch_lands_on_the_coarse_pitch() {
    let m = one_slot(mat_row(
        "Oscillator",
        "kParamPitch",
        2.0,
        &[("kParamAmount", Value::Num(25.0))],
    ));
    assert_eq!((m.get(801), m.get(802)), (Some(3702.0), Some(0.25)));
}

fn delay_preset(pp: &[(&str, Value)]) -> Mapped {
    let mut params = value::Map::new();
    for (k, v) in pp {
        params = params.with(k, v.clone());
    }
    let delay = value::Map::new().with(
        "FXDelay",
        Value::Map(value::Map::new().with("plainParams", Value::Map(params))),
    );
    let data = value::Map::new().with(
        "FXRack0",
        Value::Map(value::Map::new().with("FX", Value::Arr(vec![Value::Map(delay)]))),
    );
    map::map_preset(&data)
}

// Delay times are seconds in the file (the BPM/MS switch is off); ours are ms.
#[test]
fn delay_times_import_as_milliseconds() {
    let m = delay_preset(&[("kParamTimeL", Value::Num(0.05)), ("kParamTimeR", Value::Num(0.125))]);
    assert_eq!(m.get(284), Some(50.0));
    assert_eq!(m.get(2090), Some(125.0));
}

#[test]
fn delay_times_clamp_to_the_engine_range() {
    let m = delay_preset(&[("kParamTimeL", Value::Num(0.001)), ("kParamTimeR", Value::Num(2.0))]);
    assert_eq!(m.get(284), Some(20.0));
    assert_eq!(m.get(2090), Some(900.0));
}

// A synced delay's time is a note division: keep the sync switch, do not read the time as ms.
#[test]
fn synced_delay_time_keeps_the_divisions() {
    let m = delay_preset(&[("kParamBeatSync", Value::Num(1.0)), ("kParamTimeL", Value::Num(0.5))]);
    assert_eq!(m.get(2091), Some(1.0));
    assert_eq!(m.get(284), None);
}

fn arp_data(arp0: &[(&str, Value)], clips: &[(usize, &[(&str, Value)])]) -> Mapped {
    let mut a0 = value::Map::new();
    for (k, v) in arp0 {
        a0 = a0.with(k, v.clone());
    }
    let mut data = value::Map::new().with(
        "Arp0",
        Value::Map(value::Map::new().with("plainParams", Value::Map(a0))),
    );
    for (i, keys) in clips {
        let mut pp = value::Map::new();
        for (k, v) in *keys {
            pp = pp.with(k, v.clone());
        }
        data = data.with(
            &format!("ArpClip{}", i),
            Value::Map(value::Map::new().with("plainParams", Value::Map(pp))),
        );
    }
    map::map_preset(&data)
}

fn arp_preset(shape: Option<&str>, clip: &[(&str, Value)]) -> Mapped {
    let mut keys: Vec<(&str, Value)> = Vec::new();
    if let Some(s) = shape {
        keys.push(("kParamShape", Value::str_v(s)));
    }
    keys.extend(clip.iter().cloned());
    arp_data(&[("kParamEnabled", Value::Num(1.0))], &[(0, keys.as_slice())])
}

#[test]
fn arp_shapes_and_settings_import() {
    let m = arp_preset(
        Some("UpDown"),
        &[
            ("kParamGate", Value::Num(52.0)),
            ("kParamChance", Value::Num(25.0)),
            ("kParamTransposeShift", Value::Num(12.0)),
            ("kParamTransposeRange", Value::Num(2.0)),
            ("kParamThru", Value::Num(1.0)),
        ],
    );
    assert_eq!(m.get(1500), Some(1.0));
    assert_eq!(m.get(1900), Some(2.0));
    assert_eq!(m.get(1504), Some(0.52));
    assert_eq!(m.get(1912), Some(0.25));
    assert_eq!(m.get(1906), Some(12.0));
    assert_eq!(m.get(1907), Some(2.0));
    assert_eq!(m.get(1909), Some(1.0));
}

// kParamActiveClipID is the 0-based ArpClip slot index (schema: "ArpClip slot index",
// default 0, max 11). ARP - Daftronic stores 1 with its only settings in ArpClip1, not ArpClip0;
// LOOP - Apollo's Aria stores 1 with ArpClip1 shape "UpDown", rate 0.4949122965335846.
#[test]
fn arp_active_clip_id_selects_the_same_indexed_clip() {
    let m = arp_data(
        &[
            ("kParamEnabled", Value::Num(1.0)),
            ("kParamActiveClipID", Value::Num(1.0)),
        ],
        &[
            (
                0,
                &[("kParamGate", Value::Num(10.0)), ("kParamShape", Value::str_v("Down"))][..],
            ),
            (
                1,
                &[
                    ("kParamGate", Value::Num(52.00083255767822)),
                    ("kParamShape", Value::str_v("UpDown")),
                    ("kParamRate", Value::Num(0.4949122965335846)),
                ][..],
            ),
        ],
    );
    assert_eq!(m.get(1924), Some(1.0));
    assert_eq!(m.get(1900), Some(2.0));
    assert!((m.get(1504).unwrap() - 0.5200083255767822).abs() < 1e-9);
}

// The format writes bare shape names; the k-prefixed spelling and a numeric index are accepted too.
#[test]
fn arp_shape_accepts_bare_k_prefixed_and_numeric_values() {
    for (v, want) in [
        (Value::str_v("UpDown"), 2.0),
        (Value::str_v("kUpDown"), 2.0),
        (Value::Num(2.0), 2.0),
    ] {
        let m = arp_data(&[("kParamEnabled", Value::Num(1.0))], &[(0, &[("kParamShape", v)][..])]);
        assert_eq!(m.get(1500), Some(1.0));
        assert_eq!(m.get(1900), Some(want));
    }
}

// A step-editor pattern is not imported: the arp stays off, its other settings still land, and the
// report says why against the shape.
#[test]
fn arp_pattern_shape_leaves_the_arp_off_but_keeps_settings() {
    let m = arp_preset(Some("Pattern"), &[("kParamGate", Value::Num(80.0))]);
    assert_eq!(m.get(1500), Some(0.0));
    assert_eq!(m.get(1504), Some(0.8));
    assert!(
        m.report
            .unsupported
            .iter()
            .any(|e| e.label == "ArpClip0 · Shape" && e.note.contains("pattern")),
        "{:?}",
        m.report.unsupported
    );
}

// A matrix row with a loaded source curve stores it in flex[0] (y from the top); ours keeps 16 points.
#[test]
fn matrix_source_curve_imports_into_the_mod_curve() {
    let flex = Value::Arr(vec![
        Value::Map(
            value::Map::new()
                .with(
                    "xVals",
                    Value::Arr(vec![Value::Num(0.0), Value::Num(0.5), Value::Num(1.0)]),
                )
                .with(
                    "yVals",
                    Value::Arr(vec![Value::Num(1.0), Value::Num(0.5), Value::Num(0.0)]),
                )
                .with(
                    "curveVals",
                    Value::Arr(vec![Value::Num(0.5), Value::Num(0.75), Value::Num(0.5)]),
                )
                .with("numPoints", Value::Num(3.0)),
        ),
        Value::Map(value::Map::new()),
    ]);
    let row = mat_row(
        "Oscillator",
        "kParamFine",
        0.0,
        &[
            ("kParamAmount", Value::Num(10.0)),
            ("kParamMainCurveData", Value::Num(1.0)),
        ],
    );
    let Value::Map(mut r) = row else { panic!() };
    r.insert("flex", flex);
    let m = one_slot(Value::Map(r));
    assert_eq!(m.curves.len(), 1);
    let (slot, aux, pts) = &m.curves[0];
    assert_eq!((*slot, *aux), (0, false));
    assert_eq!(pts, &vec![[0.0, 0.0, 0.0], [0.5, 0.5, 0.5], [1.0, 1.0, 0.0]]);
    assert_eq!(m.curve_lines(), vec!["MC0=1,0,0,0,0,0;0,0,0;0.5,0.5,0.5;1,1,0"]);
}

// More than 16 reference points are resampled evenly in x for our 16-point curve.
#[test]
fn long_matrix_curve_is_resampled() {
    let n = 32usize;
    let xs: Vec<Value> = (0..n).map(|i| Value::Num(i as f64 / (n - 1) as f64)).collect();
    let ys: Vec<Value> = (0..n).map(|i| Value::Num(1.0 - i as f64 / (n - 1) as f64)).collect();
    let flex = Value::Arr(vec![
        Value::Map(
            value::Map::new()
                .with("xVals", Value::Arr(xs))
                .with("yVals", Value::Arr(ys))
                .with("numPoints", Value::Num(n as f64)),
        ),
        Value::Map(value::Map::new()),
    ]);
    let row = mat_row(
        "Oscillator",
        "kParamFine",
        0.0,
        &[("kParamMainCurveData", Value::Num(1.0))],
    );
    let Value::Map(mut r) = row else { panic!() };
    r.insert("flex", flex);
    let m = one_slot(Value::Map(r));
    let (_, _, pts) = &m.curves[0];
    assert_eq!(pts.len(), 16);
    assert_eq!(pts[0][0], 0.0);
    assert_eq!(pts[15][0], 1.0);
    // The reference curve is a diagonal, so each resampled point keeps y == x.
    assert!((pts[8][1] - pts[8][0]).abs() < 1e-6, "{:?}", pts[8]);
}

// Reference-format fixture carrying the real arp values from
// a reference arp preset (ActiveClipID 1, ArpClip1 UpDown, gate 52.00083255767822,
// shift 12, range 1) plus a main and an aux matrix curve.
#[test]
fn real_arp_fixture_imports_the_indexed_clip() {
    let Ok(Imported::Preset(m)) = import(&fixture("fixture.arp.SerumPreset"), Kind::Preset) else {
        panic!()
    };
    assert_eq!(m.get(1924), Some(1.0));
    assert_eq!(m.get(1500), Some(1.0));
    assert_eq!(m.get(1900), Some(2.0));
    assert!((m.get(1504).unwrap() - 0.5200083255767822).abs() < 1e-9);
    assert_eq!(m.get(1906), Some(12.0));
    assert_eq!(m.get(1907), Some(1.0));
}

// The curve must survive Mapped -> patch text -> engine, not just the mapping.
#[test]
fn matrix_curves_survive_the_patch_round_trip() {
    let Ok(Imported::Preset(m)) = import(&fixture("fixture.arp.SerumPreset"), Kind::Preset) else {
        panic!()
    };
    assert_eq!(m.curves.len(), 2);
    let text = patch_text(&m);
    let mut e = BassSynthEngine::new(48_000.0);
    assert!(e.import_patch(&text));
    let mut blob = [0.0f32; 64];
    let n = e.mod_curve_blob(0, false, &mut blob);
    assert_eq!(
        &blob[..n],
        &[1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 3.0, 0.0, 0.0, 0.0, 0.5, 0.5, 0.0, 1.0, 1.0, 0.0][..]
    );
    let n = e.mod_curve_blob(1, true, &mut blob);
    assert_eq!(
        &blob[..n],
        &[1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0][..]
    );
}

fn near(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

#[test]
fn legacy_host_parameters_land_on_their_controls() {
    use bass_synth_dsp::modulation::lfo_param_id;
    assert_eq!(fxp::DEFAULTS.len(), fxp::COUNT);
    let id = |i: usize| fxp::dest(i).map(|d| d.id);
    assert_eq!(id(4), Some(104));
    assert_eq!(id(5), Some(105));
    assert_eq!(id(10), Some(3700));
    assert_eq!(id(13), Some(111));
    assert_eq!(id(23), Some(3701));
    assert_eq!(id(30), Some(177));
    assert_eq!(id(45), Some(182));
    assert_eq!(id(61), Some(lfo_param_id(0, 3)));
    assert_eq!(id(218), Some(10));
    assert_eq!(id(221), Some(13));
    assert_eq!(id(147), Some(276));
    assert_eq!(id(148), Some(2076));
    assert_eq!(id(273), Some(lfo_param_id(0, 9)));
    assert_eq!(id(281), Some(lfo_param_id(0, 8)));
    assert_eq!(id(217), None);
    assert!(near(fxp::dest(45).unwrap().scale, 1.1436, 1e-3));
    assert_eq!(fxp::trusted_params(20_000), 228);
    assert_eq!(fxp::trusted_params(28_232), 273);
    assert_eq!(fxp::trusted_params(172_736), 299);
}

#[test]
fn legacy_menus_follow_the_plugin_order() {
    let ft = |i: f64, d: f64| fxp::filter_type(i / d);
    assert_eq!(ft(0.0, 95.0).0, 20);
    assert_eq!(ft(1.0, 95.0).0, 0);
    assert_eq!(ft(11.0, 95.0).0, 12);
    assert_eq!(ft(31.0, 95.0), (15, 31, None));
    assert_eq!(ft(79.0, 95.0), (58, 79, None));
    assert_eq!(ft(79.0, 89.0), (58, 79, None));
    assert_eq!(ft(95.0, 95.0).0, 72);
    assert!(ft(57.0, 95.0).2.is_some());
    assert!(fxp::filter_type(0.2456).2.unwrap().contains("between menu entries"));
    assert_eq!(fxp::WARP_MENU[1].0, 1);
    assert_eq!(fxp::WARP_MENU[10].0, 16);
    assert_eq!(fxp::WARP_MENU[11].0, 8);
    assert_eq!(fxp::WARP_MENU[17].0, 10);
    assert_eq!(fxp::WARP_MENU[18].0, 11);
    assert_eq!(fxp::WARP_MENU[20].0, 14);
    assert!(fxp::WARP_MENU[13].1.starts_with('-'));
    assert_eq!(fxp::menu_index(3.0 / 8.0, &[8.0], 9), (3, true));
    assert_eq!(fxp::menu_index(0.3, &[8.0], 9), (2, false));
    assert_eq!(fxp::source(5).map(|s| s.1), Some("LFO 1"));
    assert_eq!(fxp::source(13).map(|s| s.1), Some("velocity"));
    assert_eq!(fxp::source(24).map(|s| s.1), Some("macro 1"));
    assert_eq!(fxp::source(33).map(|s| s.1), Some("fixed"));
    assert!(fxp::source(17).is_none());
}

#[test]
fn legacy_knob_laws_match_the_plugin_read_outs() {
    assert!(near(fxp::env_seconds(0.5), 1.0, 1e-12));
    assert!(near(fxp::portamento_seconds(0.5), 0.25, 1e-12));
    assert!(near(fxp::lfo_hz(0.5), 6.25, 1e-12));
    assert!(near(fxp::fx_rate_hz(0.5), 1.25, 1e-12));
    assert!(near(fxp::chorus_delay_ms(0.5), 5.0, 1e-12));
    assert!(near(fxp::chorus_depth_ms(1.0), 26.0, 1e-12));
    assert!(near(fxp::log_hz(0.5, 50.0, 20_000.0), 1000.0, 1e-9));
    assert!(near(fxp::log_hz(0.5, 40.0, 18_000.0), 848.53, 0.01));
    assert!(near(fxp::delay_ms(1.0), 501.0, 1e-12));
    assert!(near(fxp::comp_threshold_db(0.5), -18.06, 0.01));
    assert!(near(fxp::comp_threshold_db(0.25), -7.5, 0.05));
    assert!(near(fxp::comp_threshold_db(0.999), -120.0, 1e-9));
    assert!(near(fxp::comp_ratio(0.25), 1.5, 1e-12));
    assert!(near(fxp::comp_ratio(0.75), 4.0, 1e-12));
    assert!(near(fxp::comp_attack_ms(0.5), 250.1, 1e-9));
    assert!(near(fxp::comp_release_ms(1.0), 999.1, 1e-9));
    assert!(near(fxp::comp_gain_db(0.5), 18.8, 0.05));
    assert!(near(fxp::comp_gain_db(1.0), 30.1, 0.05));
    assert!(near(fxp::fx_level_db(0.5), 0.0, 1e-12));
    assert_eq!(fxp::lfo_division(0.0), (13, None));
    assert_eq!(fxp::lfo_division(112.0 / 228.0), (4, None));
    assert_eq!(fxp::lfo_division(144.0 / 228.0), (7, None));
    assert!(fxp::lfo_division(1.0).1.unwrap().contains("fast"));
    use bass_synth_dsp::fx::sync::SYNC_BEATS;
    let beats = |d: usize| SYNC_BEATS[d] as f64;
    let (d, exact) = fxp::delay_division(135.0 / 228.0);
    assert!(exact && near(beats(d), 1.0, 1e-6));
    let (d, exact) = fxp::delay_division(1.0);
    assert!(exact && near(beats(d), 16.0, 1e-6));
    assert_eq!(fxp::delay_division(0.0), (0, false));
    for (step, want) in [
        (156.0, 1.0),
        (164.0, 0.75),
        (171.0, 2.0 / 3.0),
        (209.0, 0.1875),
        (42.0, 32.0),
    ] {
        let (d, b, exact) = fxp::fx_sync_division(step / 228.0);
        assert!(
            exact && near(b, want, 1e-9) && near(beats(d), want, 1e-6),
            "step {step}"
        );
    }
    assert!(!fxp::fx_sync_division(12.0 / 228.0).2);
    assert_eq!(fxp::fx_sync_division(0.0).0, SYNC_BEATS.len() - 1);
}

/// Notes that still name something unresolved; each needs a reason here.
const LEGACY_OPEN_NOTES: [(&str, &str); 1] = [(
    "remap curve is not decoded",
    "the drawn warp remap curves sit in blocks whose layout no public source establishes",
)];

#[test]
fn legacy_import_marks_mixes_and_divisions_as_current() {
    let Ok(Imported::Preset(m)) = import(&fixture("fixture.fxp"), Kind::Preset) else {
        panic!()
    };
    let rev = 2000 + bass_synth_dsp::fx::X2_FX_REV as u32;
    assert_eq!(m.get(rev), Some(bass_synth_dsp::fx::FX_REV as f64));
    let mut e = BassSynthEngine::new(48_000.0);
    assert!(e.import_patch(&patch_text(&m)));
    assert!((e.get_param(286) as f64 - m.get(286).unwrap()).abs() < 1e-6);
    assert_eq!(e.get_param(2092) as f64, m.get(2092).unwrap());
}

#[test]
fn legacy_fixture_report_has_no_guesses() {
    let Ok(Imported::Preset(m)) = import(&fixture("fixture.fxp"), Kind::Preset) else {
        panic!()
    };
    for e in m.report.approximated.iter().chain(&m.report.unsupported) {
        let open = LEGACY_OPEN_NOTES
            .iter()
            .any(|(n, why)| !why.is_empty() && e.note.contains(n));
        for word in ["assumed", "inferred", "not decoded", "verified only"] {
            assert!(open || !e.note.contains(word), "{}: {}", e.label, e.note);
        }
    }
}

/// A tree of modules, each `(module, plainParams)`.
fn modules(list: &[(&str, &[(&str, Value)])]) -> value::Map {
    let mut data = value::Map::new();
    for (name, keys) in list {
        let mut pp = value::Map::new();
        for (k, v) in keys.iter() {
            pp = pp.with(k, v.clone());
        }
        data = data.with(name, Value::Map(value::Map::new().with("plainParams", Value::Map(pp))));
    }
    data
}

fn lfo_preset(keys: &[(&str, Value)]) -> Mapped {
    map::map_preset(&modules(&[("LFO0", keys)]))
}

// Every current file stores kParamDefaultMode 0 on all ten LFOs and the render quality in Global0; neither
// is a loss, so an LFO left at its defaults reports nothing.
#[test]
fn lfos_at_their_defaults_report_nothing() {
    let names: Vec<String> = (0..10).map(|l| format!("LFO{l}")).collect();
    let dm = [("kParamDefaultMode", Value::Num(0.0))];
    let mut list: Vec<(&str, &[(&str, Value)])> = names.iter().map(|n| (n.as_str(), &dm[..])).collect();
    let global = [("kParamOversampling", Value::Num(2.0))];
    list.push(("Global0", &global[..]));
    let m = map::map_preset(&modules(&list));
    assert!(m.report.unsupported.is_empty(), "{:?}", m.report.unsupported);
    assert!(m.report.approximated.is_empty(), "{:?}", m.report.approximated);
}

// The synced rate stores 100 * knob^4 and the knob steps through the divisions of the older format's BPM
// knob: 6.25 (knob 0.5) is 1/4, 12.96 (knob 0.6, between the 1/4 and 1/16 marks) is 1/8, 0.194 (knob
// 0.21, step 48) is 4 bars, and none of them is a guess.
#[test]
fn synced_lfo_rate_takes_the_division_of_the_knob_step() {
    use bass_synth_dsp::modulation::{lfo_param_id, SYNC_BEATS};
    for (stored, beats) in [(6.25, 1.0), (12.96, 0.5), (100.0 * 0.21f64.powi(4), 16.0), (0.0, 128.0)] {
        let m = lfo_preset(&[("kParamRate", Value::Num(stored))]);
        let div = m.get(lfo_param_id(0, 5)).unwrap() as usize;
        assert_eq!(SYNC_BEATS[div], beats, "stored {stored}");
        assert!(m.report.approximated.is_empty(), "{:?}", m.report.approximated);
    }
    let fast = lfo_preset(&[("kParamRate", Value::Num(100.0))]);
    assert!(fast.report.approximated[0].note.contains("fast"));
}

// TRIP / DOT: the note value plays as triplet / dotted and our rate control offers those values too.
#[test]
fn lfo_triplet_and_dotted_switches_carry_over() {
    use bass_synth_dsp::modulation::lfo_param_id;
    let m = lfo_preset(&[("kParamTriplets", Value::Num(1.0))]);
    assert_eq!(m.get(1703), Some(1.0));
    assert_eq!(m.get(1790), Some(1.0));
    let m = lfo_preset(&[("kParamDotted", Value::Num(1.0)), ("kParamRate10x", Value::Num(1.0))]);
    assert_eq!(m.get(1703), Some(2.0));
    assert_eq!(m.get(1790), Some(6.0));
    assert_eq!(m.get(lfo_param_id(0, 4)), Some(1.0));
}

// The main level knob is the older format's (0..1, default 0.7): gain = knob^2.
#[test]
fn main_level_follows_the_knob_law() {
    let g = |pp: &[(&str, Value)]| map::map_preset(&modules(&[("Global0", pp)]));
    assert!(near(
        g(&[("kParamMasterVolume", Value::Num(0.6))]).get(0).unwrap(),
        0.36,
        1e-12
    ));
    let absent = g(&[]);
    assert!(near(absent.get(0).unwrap(), 0.49, 1e-12));
    assert!(absent.report.approximated.is_empty());
}

// Bus levels are read once, not also listed as dropped.
#[test]
fn bus_levels_are_not_reported_twice() {
    let m = map::map_preset(&modules(&[("Global0", &[("kParamFXBus1Vol", Value::Num(0.4))][..])]));
    assert!(m.report.unsupported.is_empty(), "{:?}", m.report.unsupported);
}

// The mixes and divisions written here are in the current FX laws: the patch must not convert them again.
#[test]
fn new_format_import_marks_mixes_and_divisions_as_current() {
    let m = map::map_preset(&value::Map::new());
    let rev = 2000 + bass_synth_dsp::fx::X2_FX_REV as u32;
    assert_eq!(m.get(rev), Some(bass_synth_dsp::fx::FX_REV as f64));
}

fn fx_preset(module: &str, pp: &[(&str, Value)]) -> Mapped {
    let mut params = value::Map::new();
    for (k, v) in pp {
        params = params.with(k, v.clone());
    }
    let fx = value::Map::new().with(
        module,
        Value::Map(value::Map::new().with("plainParams", Value::Map(params))),
    );
    let data = value::Map::new().with(
        "FXRack0",
        Value::Map(value::Map::new().with("FX", Value::Arr(vec![Value::Map(fx)]))),
    );
    map::map_preset(&data)
}

// Reverb types land on our plate and hall; the DECAY knob (`kParamDelay`, default 30.625) and SIZE give
// the measured decay: plate at size 50 rings 7.9 s, hall at size 50 with the knob at 60 rings
// 3 e^(30/35) = 7.07 s, vintage at size 45 rings 1.8 s whatever the knob says.
#[test]
fn reverb_type_and_decay_follow_the_measured_laws() {
    let rev = |pp: &[(&str, Value)]| fx_preset("FXReverb", pp);
    let plate = rev(&[]);
    assert_eq!(plate.get(2113), Some(1.0));
    assert!(near(plate.get(2114).unwrap(), 7.9, 1e-9));
    let hall = rev(&[("kParamType", Value::str_v("kHall")), ("kParamDelay", Value::Num(60.0))]);
    assert_eq!(hall.get(2113), Some(2.0));
    assert!(near(hall.get(2114).unwrap(), 3.0 * (30.0f64 / 35.0).exp(), 1e-9));
    assert!(hall.report.approximated.is_empty() && hall.report.unsupported.is_empty());
    let vintage = rev(&[
        ("kParamType", Value::str_v("kVintage")),
        ("kParamSize", Value::Num(45.0)),
        ("kParamDelay", Value::Num(30.625)),
    ]);
    assert_eq!(vintage.get(2113), Some(2.0));
    assert!(near(vintage.get(2114).unwrap(), 1.8, 1e-9));
    assert!(
        vintage.report.unsupported.is_empty(),
        "{:?}",
        vintage.report.unsupported
    );
    assert_eq!(vintage.report.approximated.len(), 1);
    assert!(vintage.report.approximated[0].note.contains("vintage"));
}

// LO CUT / HI CUT: 0 % leaves the tail alone (our cut off), 37 % is 0.37 of our cut.
#[test]
fn reverb_cuts_read_zero_as_off() {
    let m = fx_preset("FXReverb", &[("kParamFreqB", Value::Num(0.0))]);
    assert_eq!(m.get(2111), Some(0.0));
    assert!(m.report.approximated.is_empty());
    let m = fx_preset(
        "FXReverb",
        &[("kParamFreqB", Value::Num(37.0)), ("kParamFreq", Value::Num(10.0))],
    );
    assert_eq!(m.get(2111), Some(0.37));
    assert_eq!(m.get(2110), Some(0.1));
}

// The comb, flange and phase types pair P (positive feedback) with N (negative): N plays the P type.
#[test]
fn negative_feedback_comb_plays_the_positive_type() {
    let map::Res::A(t, note) = map::ref_filter_type(&Value::str_v("CombL6N")) else {
        panic!()
    };
    assert_eq!(t, 43.0);
    assert!(note.contains("negative feedback"));
}

// SHIFT is a percentage of RANGE (manual): 50 % of 200 Hz is 100 Hz, exactly.
#[test]
fn shifter_shift_is_a_share_of_the_range() {
    let m = fx_preset(
        "FXBode",
        &[
            ("kParamShift", Value::Num(50.0)),
            ("kParamRange", Value::Num(200.0)),
            ("kParamOutputMix", Value::Num(100.0)),
        ],
    );
    assert_eq!(m.get(1481), Some(100.0));
    assert!(m.report.approximated.is_empty(), "{:?}", m.report.approximated);
    assert_eq!(m.report.unsupported.len(), 1);
    assert!(m.report.unsupported[0].note.contains("up/down"));
}

// Compressor THRESH is the 0..1 knob of the older format (0.5 = -18.06 dB); "Limit" is our limiter mode.
#[test]
fn compressor_threshold_and_limit_follow_the_read_outs() {
    let m = fx_preset(
        "FXComp",
        &[("kParamThresh", Value::Num(0.5)), ("kParamRatio", Value::Num(1e6))],
    );
    assert!(near(m.get(1461).unwrap(), 60.0 * 0.5f64.log10(), 1e-9));
    assert_eq!(m.get(1462), Some(20.0));
    assert_eq!(m.get(2167), Some(2.0));
    let m = fx_preset("FXComp", &[("kParamRatio", Value::Num(6.0))]);
    assert_eq!(m.get(1462), Some(6.0));
    assert_eq!(m.get(2167), None);
}

// Chorus DEPTH is stored in ms (0..26): 4 ms is two thirds of our 6 ms sweep.
#[test]
fn chorus_depth_reads_milliseconds() {
    let m = fx_preset("FXChorus", &[("kParamDepth", Value::Num(4.0))]);
    assert!(near(m.get(1442).unwrap(), 4.0 / 6.0, 1e-12));
}

// Effect LEVEL: 40 log10(2v) dB with no note; 0.25 is -12.04 dB.
#[test]
fn effect_level_follows_the_read_out() {
    let m = fx_preset("FXReverb", &[("kParamLevelOut", Value::Num(0.25))]);
    assert!(near(m.get(2023).unwrap(), 40.0 * 0.5f64.log10(), 1e-9));
    assert!(m.report.approximated.is_empty(), "{:?}", m.report.approximated);
}

// Distortion BW is in octaves: one octave is Q 1.414.
#[test]
fn distortion_bandwidth_is_octaves() {
    let m = fx_preset("FXDistortion", &[("kParamBW", Value::Num(1.0))]);
    assert!(near(m.get(2073).unwrap(), 2.0f64.sqrt(), 1e-9));
}

// A matrix amount on a knob read as a plain percentage of the same range moves ours alike: no note.
#[test]
fn matrix_amount_on_percentage_effect_knobs_is_exact() {
    for (fx, p, id) in [
        ("FXFilter", "kParamWet", 2132.0),
        ("FXReverb", "kParamSize", 1456.0),
        ("FXDistortion", "kParamDrive", 272.0),
    ] {
        let rack = value::Map::new().with(
            "FX",
            Value::Arr(vec![Value::Map(value::Map::new().with(
                fx,
                Value::Map(value::Map::new().with("plainParams", Value::Map(value::Map::new()))),
            ))]),
        );
        let data = value::Map::new()
            .with("FXRack0", Value::Map(rack))
            .with("ModSlot0", mat_row(fx, p, 0.0, &[("kParamAmount", Value::Num(40.0))]));
        let m = map::map_preset(&data);
        assert_eq!((m.get(801), m.get(802)), (Some(id), Some(0.4)), "{fx}");
        assert!(m.report.approximated.is_empty(), "{fx}: {:?}", m.report.approximated);
    }
}

#[test]
fn noise_names_of_our_own_kinds_are_not_substitutions() {
    use map::{noise_kind, NoiseMatch};
    assert_eq!(noise_kind("White"), (0, NoiseMatch::Same));
    assert_eq!(noise_kind("ARP white"), (0, NoiseMatch::Same));
    assert_eq!(noise_kind("Pink Noise"), (1, NoiseMatch::Same));
    assert_eq!(noise_kind("Vinyl Crackle"), (2, NoiseMatch::Same));
    assert_eq!(noise_kind("AC hum1"), (2, NoiseMatch::Similar));
    assert_eq!(noise_kind("Seashore"), (0, NoiseMatch::Other));
}

fn noise_preset(file: &str) -> Mapped {
    let noise = value::Map::new().with("relativePathToNoiseSample", Value::str_v(file));
    let osc = value::Map::new()
        .with(
            "plainParams",
            Value::Map(value::Map::new().with("kParamEnable", Value::Num(1.0))),
        )
        .with("NoiseOsc3", Value::Map(noise));
    map::map_preset(&value::Map::new().with("Oscillator3", Value::Map(osc)))
}

#[test]
fn a_sample_noise_is_reported_once_in_plain_words() {
    let m = noise_preset("Noise/AC hum1.wav");
    let lines: Vec<&Entry> = m
        .report
        .approximated
        .iter()
        .chain(&m.report.unsupported)
        .filter(|e| e.label.starts_with("NOISE"))
        .collect();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(
        lines[0].note,
        "noise sample \"AC hum1\" cannot be played here yet; our crackle noise, the closest kind, plays instead"
    );
    let m = noise_preset("Noise/ARP white.wav");
    assert!(m.report.approximated.iter().all(|e| !e.label.starts_with("NOISE")));
    assert_eq!(m.get(171), Some(0.0));
}

#[test]
fn legacy_effect_rows_swing_the_same_real_span() {
    let (a, note) = fxp::fx_amount(272, fxp::fx_law(97).unwrap(), 0.3, 1.0);
    assert!(near(a, 1.0, 1e-12) && note.is_none());
    let (a, note) = fxp::fx_amount(1476, fxp::fx_law(93).unwrap(), 0.5, 0.5);
    assert!(near(a, 0.5 * 48.0 / 36.0, 1e-9) && note.is_none());
    let (a, note) = fxp::fx_amount(2107, fxp::fx_law(113).unwrap(), 0.2, 1.0);
    assert!(near(a, (900.0_f64).ln() / (100.0_f64).ln(), 1e-6) && note.is_none());
    let (a, note) = fxp::fx_amount(1446, fxp::fx_law(105).unwrap(), 0.5, 0.5);
    assert!(near(a, (16.0_f64).ln() / (250.0_f64).ln(), 1e-6) && note.is_some());
    let (a, _) = fxp::fx_amount(2016, fxp::fx_law(289).unwrap(), 0.5, 0.25);
    assert!(near(a, 40.0 * (1.5_f64).log10() / 36.0, 1e-6));
    assert!(fxp::fx_amount(2111, fxp::fx_law(86).unwrap(), 0.5, 1.0).1.is_some());
    assert!(fxp::fx_law(45).is_none());
}

#[test]
fn header_metadata_is_read_for_the_browser() {
    let header = r#"{"fileType":"X","presetAuthor":" Someone ","presetDescription":"Warm keys","tags":["Warm"," warm",7,"Soft"]}"#;
    let m = header_meta(&crate::preset::survey::tests::container(header, b"x"));
    assert_eq!((m.author.as_str(), m.description.as_str()), ("Someone", "Warm keys"));
    assert_eq!(m.tags, ["Warm", "Soft"]);
    assert_eq!(header_meta(b"nonsense"), HeaderMeta::default());
    let bare = header_meta(&crate::preset::survey::tests::container(r#"{"fileType":"X"}"#, b"x"));
    assert_eq!(bare, HeaderMeta::default());
}

fn warp_preset(menu: &str, name: &str) -> Mapped {
    let pp = value::Map::new().with(menu, Value::str_v(name));
    let wt = value::Map::new().with("plainParams", Value::Map(pp));
    let osc = value::Map::new().with("WTOsc0", Value::Map(wt));
    map::map_preset(&value::Map::new().with("Oscillator0", Value::Map(osc)))
}

#[test]
fn every_reference_warp_mode_lands_on_our_named_mode() {
    use bass_synth_dsp::labels::WARP_MODE;
    let exact = |n: &'static str, l: &'static str| (n, l, true);
    let nearest = |n: &'static str, l: &'static str| (n, l, false);
    let table = [
        exact("kNone", "Off"),
        exact("kOff", "Off"),
        exact("kSync", "Sync"),
        exact("kBendPos", "Bend +"),
        exact("kBendNeg", "Bend -"),
        exact("kBendPosNeg", "Bend +/-"),
        exact("kPWM", "PWM"),
        exact("kASYMPos", "Asym +"),
        exact("kASYMNeg", "Asym -"),
        exact("kASYMPosNeg", "Asym +/-"),
        exact("kFlip", "Flip"),
        exact("kMirror", "Mirror"),
        exact("kQuantize", "Quantize"),
        nearest("kRemap1", "Remap 1"),
        nearest("kRemap2", "Remap 2"),
        nearest("kRemap3", "Remap 3"),
        nearest("kRemap4", "Remap 4"),
        nearest("kFM_OSC", "FM (Other)"),
        nearest("kFM_OSC2", "FM (Other)"),
        nearest("kFM_NOISE", "FM (Other)"),
        nearest("kFM_SUB", "FM (Other)"),
        nearest("kFM_FILT1", "FM (Other)"),
        nearest("kFM_FILT2", "FM (Other)"),
        nearest("kFMP_OSC", "FM (Other)"),
        nearest("kFMX_OSC", "FM (Other)"),
        nearest("kPD_OSC", "PD (Other)"),
        nearest("kPD_NOISE", "PD (Other)"),
        nearest("kPD_SUB", "PD (Other)"),
        nearest("kPD_FILT1", "PD (Other)"),
        nearest("kPD_FILT2", "PD (Other)"),
        nearest("kSelfPD", "PD (Other)"),
        nearest("kAM_OSC", "AM (Other)"),
        nearest("kAM_OSC2", "AM (Other)"),
        nearest("kAM_NOISE", "AM (Other)"),
        nearest("kAM_SUB", "AM (Other)"),
        nearest("kRM_OSC", "RM (Other)"),
        nearest("kRM_OSC2", "RM (Other)"),
        nearest("kRM_NOISE", "RM (Other)"),
        nearest("kRM_SUB", "RM (Other)"),
        exact("kFilterLPF", "LPF"),
        exact("kFilterHPF", "HPF"),
        exact("kDistTube", "Tube"),
        exact("kDistSoftClip", "Soft Clip"),
        exact("kDistHardClip", "Hard Clip"),
        exact("kDistDiode1", "Diode 1"),
        exact("kDistDiode2", "Diode 2"),
        exact("kDistLinFold", "Linear Fold"),
        exact("kDistSinFold", "Sine Fold"),
        exact("kDistZeroSquare", "Zero-Square"),
        exact("kDistAsym", "Asym"),
        exact("kDistRectify", "Rectify"),
        exact("kDistSineShaper", "Sine Shaper"),
        exact("kDistStompBox", "Stomp Box"),
        exact("kDistTapeSat", "Tape Sat."),
        exact("kDistSoftSat", "Soft Sat."),
        exact("kEvenOdd", "Odd/Even"),
    ];
    let mut reached = [false; WARP_MODE.len()];
    for (menu, id) in [
        ("kParamWarpMenu", map::osc_id(0, 13)),
        ("kParamWarpMenu2", map::osc_id(0, 15)),
    ] {
        for &(name, label, is_exact) in &table {
            let m = warp_preset(menu, name);
            let got = m.get(id).unwrap_or_else(|| panic!("{menu} {name}: no value"));
            assert_eq!(WARP_MODE.get(got as usize), Some(&label), "{menu} {name}");
            reached[got as usize] = true;
            let notes: Vec<&Entry> = m
                .report
                .approximated
                .iter()
                .chain(&m.report.unsupported)
                .filter(|e| e.note.contains("warp mode"))
                .collect();
            assert_eq!(notes.len(), usize::from(!is_exact), "{menu} {name}: {notes:?}");
            if let Some(e) = notes.first() {
                assert!(e.note.contains(name), "{menu} {name}: {}", e.note);
            }
        }
        let m = warp_preset(menu, "kNotAWarp");
        assert!(
            m.report.unsupported.iter().any(|e| e.note.contains("kNotAWarp")),
            "{menu}: an unknown mode is reported: {:?}",
            m.report
        );
    }
    let missed: Vec<&str> = (0..WARP_MODE.len())
        .filter(|&i| !reached[i])
        .map(|i| WARP_MODE[i])
        .collect();
    assert!(
        missed.is_empty(),
        "our warp modes no reference mode imports to: {missed:?}"
    );
    for name in ["kRemap1", "kRemap2", "kRemap4"] {
        let m = warp_preset("kParamWarpMenu", name);
        assert!(
            m.report
                .approximated
                .iter()
                .any(|e| e.note.contains("drawn curve is not imported")),
            "{name}: {:?}",
            m.report.approximated
        );
    }
}

fn render_rms(eng: &mut BassSynthEngine, frames: usize) -> (f32, Vec<f32>) {
    let mut l = vec![0.0_f32; frames];
    let mut r = vec![0.0_f32; frames];
    eng.note_on(48, 0.9);
    let mut offset = 0;
    while offset < frames {
        let end = (offset + 128).min(frames);
        eng.process_block(&mut l[offset..end], &mut r[offset..end]);
        offset = end;
    }
    assert!(
        l.iter().chain(&r).all(|v| v.is_finite()),
        "rendered audio must be finite"
    );
    let sum: f64 = l.iter().chain(&r).map(|&v| (v as f64) * (v as f64)).sum();
    let rms = (sum / (2 * frames) as f64).sqrt() as f32;
    (rms, l)
}

#[test]
fn duplicate_fx_imports_into_slot_rack_copies_and_alters_audio() {
    let dist = |drive: f64, mode: &str| {
        let pp = value::Map::new()
            .with("kParamEnable", Value::Num(1.0))
            .with("kParamMode", Value::str_v(mode))
            .with("kParamDrive", Value::Num(drive))
            .with("kParamWet", Value::Num(100.0));
        Value::Map(value::Map::new().with(
            "FXDistortion",
            Value::Map(value::Map::new().with("plainParams", Value::Map(pp))),
        ))
    };

    // Single distortion baseline
    let single_data = value::Map::new().with(
        "FXRack0",
        Value::Map(value::Map::new().with("FX", Value::Arr(vec![dist(20.0, "kTube")]))),
    );
    let m_single = map::map_preset(&single_data);
    assert!(m_single.fx_copies.is_empty());

    // Two distortions on Main bus (primary + 1 copy)
    let dup_data = value::Map::new().with(
        "FXRack0",
        Value::Map(value::Map::new().with("FX", Value::Arr(vec![dist(20.0, "kTube"), dist(95.0, "kHardClip")]))),
    );
    let m_dup = map::map_preset(&dup_data);
    assert_eq!(m_dup.fx_copies.len(), 1);
    assert_eq!(m_dup.fx_copies[0].kind, 0);
    assert_eq!(m_dup.fx_copies[0].bus, 0);
    assert_eq!(m_dup.fx_copies[0].after, 0);

    let text_single = patch_text(&m_single);
    let text_dup = patch_text(&m_dup);
    assert!(
        text_dup.lines().any(|l| l.starts_with("FXS0=0,0,0,")),
        "expected FXS0 line in patch text"
    );

    let mut eng_single = BassSynthEngine::new(48_000.0);
    assert!(eng_single.import_patch(&text_single));
    assert_eq!(eng_single.fx.slots.copies.len(), 0);
    let (rms_s, buf_s) = render_rms(&mut eng_single, 4096);

    let mut eng_dup = BassSynthEngine::new(48_000.0);
    assert!(eng_dup.import_patch(&text_dup));
    assert_eq!(eng_dup.fx.slots.copies.len(), 1);
    let (rms_d, buf_d) = render_rms(&mut eng_dup, 4096);

    assert!(
        rms_s > 1e-3 && rms_d > 1e-3,
        "audio must be non-silent: {rms_s}, {rms_d}"
    );
    let max_diff = buf_s
        .iter()
        .zip(&buf_d)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        max_diff > 1e-2,
        "duplicate FX copy must alter audio (max_diff={max_diff})"
    );

    // Matrix targeting a copy instance should report an explicit unsupported note
    let mut mod_row = value::Map::new();
    mod_row.insert("source", Value::Arr(vec![Value::Num(6.0)])); // LFO 1
    mod_row.insert("destModuleTypeString", Value::str_v("FXDistortion"));
    mod_row.insert("destModuleParamName", Value::str_v("kParamDrive"));
    mod_row.insert("destModuleID", Value::Num(1.0)); // index 1 = the copy
    mod_row.insert(
        "plainParams",
        Value::Map(value::Map::new().with("kParamAmount", Value::Num(50.0))),
    );
    let dup_with_mod = dup_data.with("ModSlot0", Value::Map(mod_row));
    let m_mod = map::map_preset(&dup_with_mod);
    assert!(
        m_mod
            .report
            .unsupported
            .iter()
            .any(|e| e.note.contains("duplicate FX copy has no modulation target")),
        "expected copy mod target unsupported note: {:?}",
        m_mod.report.unsupported
    );

    // Copies beyond MAX_COPIES (8) should be reported as unsupported
    let mut many = Vec::new();
    for _ in 0..10 {
        many.push(dist(50.0, "kTube"));
    }
    let many_data = value::Map::new().with("FXRack0", Value::Map(value::Map::new().with("FX", Value::Arr(many))));
    let m_many = map::map_preset(&many_data);
    assert_eq!(m_many.fx_copies.len(), bass_synth_dsp::fx::slots::MAX_COPIES);
    assert!(
        m_many
            .report
            .unsupported
            .iter()
            .any(|e| e.note.contains("maximum copy limit")),
        "expected overflow note: {:?}",
        m_many.report.unsupported
    );
}

#[test]
fn legacy_chaos_maps_to_free_lfo_slots_and_handles_exhaustion() {
    use bass_synth_dsp::modulation::{lfo_param_id, LfoMode, NUM_LFOS};

    // Verify fixture.fxp maps Chaos 1 & 2 to LFO 9 (Lorenz) and LFO 10 (Rossler)
    let Ok(Imported::Preset(m)) = import(&fixture("fixture.fxp"), Kind::Preset) else {
        panic!("fixture.fxp failed to import");
    };
    assert_eq!(m.get(lfo_param_id(8, 0)), Some(LfoMode::ChaosLorenz as u8 as f64));
    assert_eq!(m.get(lfo_param_id(9, 0)), Some(LfoMode::ChaosRossler as u8 as f64));
    assert!(
        !m.report
            .unsupported
            .iter()
            .any(|e| e.note.contains("chaos generators have no equivalent")),
        "chaos should now be mapped, not dropped: {:?}",
        m.report.unsupported
    );

    // Exhaustion fallback: when all 10 LFO slots are marked used, allocate_chaos_slots returns [None, None]
    let mut prm = fxp::DEFAULTS;
    prm[69] = 0.8; // Chaos 1 rate changed
    prm[70] = 0.6; // Chaos 2 rate changed
    let free = fxp::allocate_chaos_slots(&[], &prm, &[false; NUM_LFOS]);
    assert_eq!(free, [Some(8), Some(9)]);
    let exhausted = fxp::allocate_chaos_slots(&[], &prm, &[true; NUM_LFOS]);
    assert_eq!(exhausted, [None, None]);
}

#[test]
fn export_ref_preset_round_trips_engine_state_and_audio() {
    use bass_synth_dsp::modulation::{lfo_param_id, mod_slot_param_id, LfoMode, ModSource};

    let mut eng = BassSynthEngine::new(48_000.0);
    eng.init_patch();
    // Configure oscillators, filter, env, LFO, macro, matrix, primary FX + duplicate FX copy
    eng.set_param(100, 1.0); // Osc A on
    eng.set_param(103, -1.0); // Osc A octave -1
    eng.set_param(107, 4.0); // Osc A unison 4
    eng.set_param(108, 0.35); // Osc A detune
    eng.set_param(118, 0.81); // Osc A level
    eng.set_param(180, 1.0); // Filter 1 on
    eng.set_param(182, 1200.0); // Filter 1 cutoff
    eng.set_param(183, 0.42); // Filter 1 res
    eng.set_param(200, 12.0); // Env 1 attack ms
    eng.set_param(202, 350.0); // Env 1 decay ms
    eng.set_param(203, 0.65); // Env 1 sustain
    eng.set_param(10, 0.72); // Macro 1
    eng.set_param(lfo_param_id(1, 0), LfoMode::ChaosLorenz as u8 as f32);
    eng.set_param(lfo_param_id(1, 4), 0.0); // Hz mode
    eng.set_param(lfo_param_id(1, 3), 2.5); // 2.5 Hz

    // Custom LFO 1 graph
    let blob: [f32; 16] = [
        1.0, 8.0, 8.0, 4.0, // on, grid_x, grid_y, count=4
        0.0, 0.0, 0.0, // pt 0
        0.25, 1.0, 0.4, // pt 1
        0.75, 0.2, -0.3, // pt 2
        1.0, 0.0, 0.0, // pt 3
    ];
    eng.set_lfo_graph_blob(0, &blob);

    // Mod matrix slot 0: LFO 1 -> Filter 1 cutoff
    eng.set_param(mod_slot_param_id(0, 0), ModSource::Lfo1 as u8 as f32);
    eng.set_param(mod_slot_param_id(0, 1), 182.0);
    eng.set_param(mod_slot_param_id(0, 2), 0.4);

    // Primary Distortion on Main + duplicate Distortion copy on Main
    eng.fx_rack_add(0, 0);
    eng.set_param(272, 0.45);
    eng.set_param(273, 0.8);
    assert!(eng.fx.slots.duplicate(&eng.params.fx_params, 0, 0, 48_000.0));
    eng.fx.slots.copies[0].params.set_id(272, 0.85);
    assert_eq!(eng.fx.slots.copies.len(), 1);

    let bytes = export_ref_preset(&eng, "Bass \"Acid\" \\ 1", "Synth\nAuthor", "Rich\tDescription");
    assert_eq!(detect(&bytes, "exported.bin"), Some(Kind::Preset));

    let meta = header_meta(&bytes);
    assert_eq!(meta.author, "Synth Author");
    assert_eq!(meta.description, "Rich Description");

    let Imported::Preset(mapped) = import(&bytes, Kind::Preset).expect("exported preset must import") else {
        panic!("expected Preset variant");
    };
    assert_eq!(
        mapped.fx_copies.len(),
        1,
        "duplicate FX copy must survive export/import"
    );

    let text = patch_text(&mapped);
    let mut eng2 = BassSynthEngine::new(48_000.0);
    assert!(eng2.import_patch(&text));

    assert!((eng2.get_param(103) - (-1.0)).abs() < 1e-3);
    assert!((eng2.get_param(107) - 4.0).abs() < 1e-3);
    assert!((eng2.get_param(108) - 0.35).abs() < 1e-3);
    assert!((eng2.get_param(182) - 1200.0).abs() < 5.0);
    assert!((eng2.get_param(183) - 0.42).abs() < 1e-2);
    assert!((eng2.get_param(200) - 12.0).abs() < 1e-2);
    assert!((eng2.get_param(10) - 0.72).abs() < 1e-3);
    assert_eq!(eng2.params.lfo_params[1].mode, LfoMode::ChaosLorenz);
    assert!((eng2.params.lfo_params[1].rate_hz - 2.5).abs() < 1e-2);
    assert!(eng2.params.lfo_params[0].graph_on);
    assert_eq!(eng2.params.lfo_params[0].graph.n, 4);
    assert_eq!(eng2.params.mod_slots[0].source, ModSource::Lfo1);
    assert_eq!(eng2.params.mod_slots[0].dest, 182);
    assert_eq!(eng2.fx.slots.copies.len(), 1);

    let (rms, _) = render_rms(&mut eng2, 4096);
    assert!(rms > 1e-3, "round-tripped engine audio must be non-silent (rms={rms})");
}

#[test]
fn export_ref_shape_round_trips_and_handles_edge_cases() {
    // Empty shape -> normalized 2-point fallback
    let empty_bytes = export_ref_shape(&[], "Empty \"Fallback\"");
    assert_eq!(detect(&empty_bytes, "shape.bin"), Some(Kind::Shape));
    let Imported::Shape(g_empty) = import(&empty_bytes, Kind::Shape).expect("empty shape must import") else {
        panic!("expected Shape");
    };
    assert_eq!(g_empty.points.len(), 2);

    // 2-point ramp
    let ramp = [[0.0, 0.0, 0.0], [1.0, 1.0, 0.0]];
    let ramp_bytes = export_ref_shape(&ramp, "Ramp");
    let Imported::Shape(g_ramp) = import(&ramp_bytes, Kind::Shape).expect("ramp shape must import") else {
        panic!("expected Shape");
    };
    assert_eq!(g_ramp.points.len(), 2);
    assert!((g_ramp.points[0][1] - 0.0).abs() < 1e-6);
    assert!((g_ramp.points[1][1] - 1.0).abs() < 1e-6);

    // Multi-point bent shape with special characters in name
    let multi = [[0.0, 0.1, 0.5], [0.3, 0.9, -0.4], [0.7, 0.25, 0.0], [1.0, 0.8, 0.0]];
    let multi_bytes = export_ref_shape(&multi, "Wave \"A\" \\ B\nC");
    assert_eq!(detect(&multi_bytes, "custom.bin"), Some(Kind::Shape));
    let Imported::Shape(g_multi) = import(&multi_bytes, Kind::Shape).expect("multi shape must import") else {
        panic!("expected Shape");
    };
    assert_eq!(g_multi.points.len(), multi.len());
    assert!(g_multi.bent);
    for (got, want) in g_multi.points.iter().zip(&multi) {
        assert!((got[0] - want[0]).abs() < 1e-6, "x mismatch: {got:?} vs {want:?}");
        assert!((got[1] - want[1]).abs() < 1e-6, "y mismatch: {got:?} vs {want:?}");
        assert!((got[2] - want[2]).abs() < 1e-6, "curve mismatch: {got:?} vs {want:?}");
    }
}

#[test]
fn raw_zstd_framing_handles_small_and_multiblock_payloads() {
    for len in [0usize, 17, 131_072, 300_000] {
        let payload: Vec<u8> = (0..len).map(|i| ((i * 31 + 7) & 0xFF) as u8).collect();
        let framed = export::encode_zstd_raw(&payload);
        let mut decoded = vec![0u8; len];
        let n = ruzstd::decoding::FrameDecoder::new()
            .decode_all(&framed, &mut decoded)
            .expect("ruzstd must decode raw-block frame");
        assert_eq!(n, len, "decoded length mismatch for len={len}");
        assert_eq!(decoded, payload, "decoded bytes mismatch for len={len}");
    }
}
