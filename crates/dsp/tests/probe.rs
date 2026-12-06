use bass_synth_dsp::BassSynthEngine;
use std::time::Instant;

const SR: f32 = 48_000.0;

fn render(eng: &mut BassSynthEngine, secs: f32) -> (Vec<f32>, Vec<f32>) {
    let n = (secs * SR) as usize / 128;
    let (mut l, mut r) = (vec![0.0; 128], vec![0.0; 128]);
    let (mut ol, mut or) = (Vec::new(), Vec::new());
    for _ in 0..n {
        eng.process_block(&mut l, &mut r);
        ol.extend_from_slice(&l);
        or.extend_from_slice(&r);
    }
    (ol, or)
}
fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |a, &b| a.max(b.abs()))
}
fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}
fn f0(x: &[f32]) -> f32 {
    // autocorrelation peak search 30..2000 Hz with parabolic refinement
    let n = x.len().min(16384);
    let x = &x[x.len() - n..];
    let (lo, hi) = ((SR / 2000.0) as usize, (SR / 30.0) as usize);
    let ac = |lag: usize| -> f32 { (0..n - hi - 1).map(|i| x[i] * x[i + lag]).sum() };
    let vals: Vec<f32> = (lo - 1..=hi + 1).map(ac).collect();
    let mx = vals.iter().cloned().fold(f32::MIN, f32::max);
    let mut best = 1;
    for i in 1..vals.len() - 1 {
        if vals[i] > 0.9 * mx && vals[i] >= vals[i - 1] && vals[i] >= vals[i + 1] {
            best = i;
            break;
        }
    }
    let (a, b, c) = (vals[best - 1], vals[best], vals[best + 1]);
    let off = 0.5 * (a - c) / (a - 2.0 * b + c);
    SR / ((lo - 1 + best) as f32 + off)
}
fn init() -> BassSynthEngine {
    let mut e = BassSynthEngine::new(SR);
    e.set_param(120, 0.0);
    e.set_param(140, 0.0); // osc B, C off
    e.set_param(160, 0.0);
    e.set_param(170, 0.0); // sub, noise off
    e.set_param(107, 1.0); // unison 1
    e.set_param(112, 0.0); // phase rand
    e.set_param(180, 0.0); // filter off
    for id in [270, 274, 280, 283] {
        e.set_param(id, 0.0);
    }
    e.set_param(400, 0.0);
    for s in 0..32 {
        e.set_param(800 + s * 8, 0.0);
    }
    e
}

#[test]
fn probe() {
    println!("== TUNING (note 57 = 220 Hz), cents error per bank");
    for bank in 0..8 {
        let mut e = init();
        e.set_param(102, bank as f32);
        e.note_on(57, 1.0);
        let (l, _) = render(&mut e, 1.0);
        let f = f0(&l);
        println!(
            "bank {bank}: {f:.2} Hz  {:+.1} cents  peak {:.3}",
            1200.0 * (f / 220.0).log2(),
            peak(&l)
        );
    }
    println!("== OCT/SEMI/FINE");
    for (id, v, expect) in [(103, 1.0, 440.0), (104, 7.0, 329.63), (105, 50.0, 226.45)] {
        let mut e = init();
        e.set_param(id, v);
        e.note_on(57, 1.0);
        let (l, _) = render(&mut e, 1.0);
        println!("param {id}={v}: {:.2} (expect {expect})", f0(&l));
    }
    println!("== PITCH BEND +2");
    {
        let mut e = init();
        e.set_param(4, 2.0);
        e.note_on(57, 1.0);
        let (l, _) = render(&mut e, 1.0);
        println!("{:.2} (expect 246.94)", f0(&l));
    }

    println!("== VELOCITY -> level");
    for vel in [0.1, 0.5, 1.0] {
        let mut e = init();
        e.note_on(45, vel);
        let (l, _) = render(&mut e, 0.5);
        println!("vel {vel}: rms {:.4}", rms(&l[12000..]));
    }

    println!("== MONO: second overlapping note, env retrigger? (ENV1 decay to 0)");
    {
        let mut e = init();
        e.set_param(2, 1.0);
        e.set_param(203, 0.0);
        e.set_param(202, 100.0);
        e.note_on(45, 1.0);
        let (a, _) = render(&mut e, 0.6);
        e.note_on(52, 1.0);
        let (b, _) = render(&mut e, 0.1);
        println!("before 2nd note rms {:.4}; after overlapping 2nd note rms {:.4} (the reference synth, LEGATO off: retriggers)", rms(&a[24000..]), rms(&b));
    }

    println!("== GLIDE: poly, glide 200 ms, note 45 then 57");
    for mono in [0.0, 1.0] {
        let mut e = init();
        e.set_param(2, mono);
        e.set_param(3, 200.0);
        e.note_on(45, 1.0);
        render(&mut e, 0.3);
        e.note_off(45);
        render(&mut e, 0.5);
        e.note_on(57, 1.0);
        let (l, _) = render(&mut e, 0.08);
        println!(
            "mono={mono}: f0 80ms after detached 2nd note {:.1} (220 = no glide)",
            f0(&l[..3840]
                .iter()
                .cloned()
                .chain(std::iter::repeat(0.0).take(0))
                .collect::<Vec<_>>())
        );
    }

    println!("== FREE LFO keeps running between notes? LFO1 free 1 Hz triangle -> osc A level");
    {
        let mut e = init();
        e.set_param(2, 1.0);
        e.set_param(232, 0.0);
        e.set_param(234, 0.0);
        e.set_param(233, 1.0);
        e.set_param(236, 0.0);
        e.set_param(118, 0.0);
        e.set_param(800, 4.0);
        e.set_param(801, 118.0);
        e.set_param(802, 1.0);
        e.set_param(204, 5.0);
        e.note_on(45, 1.0);
        let (a, _) = render(&mut e, 0.25);
        e.note_off(45);
        render(&mut e, 0.5);
        e.note_on(45, 1.0);
        let (b, _) = render(&mut e, 0.05);
        println!("level at t=0.25 {:.3}; at t=0.75..0.80 (2nd note) {:.3}; (free LFO at 0.75 s should be back near 0.25 s level*, frozen LFO => continues from 0.25 => higher)", rms(&a[a.len()-2400..]), rms(&b));
    }

    println!("== CUTOFF MOD DEPTH: macro1=1 amount=1 on cutoff 100 Hz, saw; measure brightness");
    for amt in [0.0, 0.5, 1.0] {
        let mut e = init();
        e.set_param(106, 0.5);
        e.set_param(180, 1.0);
        e.set_param(181, 3.0);
        e.set_param(182, 100.0);
        e.set_param(183, 0.0);
        e.set_param(187, 0.0);
        e.set_param(10, 1.0);
        e.set_param(800, 8.0);
        e.set_param(801, 182.0);
        e.set_param(802, amt);
        e.note_on(33, 1.0);
        let (l, _) = render(&mut e, 0.5);
        let d: Vec<f32> = l.windows(2).map(|w| w[1] - w[0]).collect();
        println!(
            "amount {amt}: rms {:.4} hf(diff rms) {:.5}",
            rms(&l[12000..]),
            rms(&d[12000..])
        );
    }

    println!("== RETRIGGER CLICK: poly same note re-hit during sustain; max sample jump");
    {
        let mut e = init();
        e.note_on(45, 1.0);
        let (a, _) = render(&mut e, 0.3);
        e.note_on(45, 1.0);
        let (b, _) = render(&mut e, 0.01);
        let j0 = a.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        let j1 = (b[0] - a[a.len() - 1])
            .abs()
            .max(b.windows(2).take(64).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max));
        println!("steady max jump {j0:.4}; at retrigger {j1:.4}");
    }
    println!("== NOTE-OFF CLICK (release 5 ms)");
    {
        let mut e = init();
        e.set_param(204, 5.0);
        e.note_on(45, 1.0);
        let (a, _) = render(&mut e, 0.3);
        e.note_off(45);
        let (b, _) = render(&mut e, 0.05);
        println!(
            "jump across note-off {:.4}; tail rms after 40ms {:.5}",
            (b[0] - a[a.len() - 1]).abs(),
            rms(&b[1920..])
        );
    }

    println!("== POLYPHONY: 12 notes held");
    {
        let mut e = init();
        for n in 0..12 {
            e.note_on(36 + n * 3, 1.0);
        }
        let (l, _) = render(&mut e, 0.3);
        println!("peak {:.3} rms {:.3}", peak(&l), rms(&l));
    }

    println!("== PRESETS: peak / rms / dc / cpu (x realtime, native) / tail 3s after release");
    let n = bass_synth_dsp::presets::NUM_PRESETS;
    for p in 0..n {
        let mut e = BassSynthEngine::new(SR);
        e.apply_preset(p);
        e.note_on(36, 0.9);
        let t = Instant::now();
        let (l, r) = render(&mut e, 2.0);
        let cpu = t.elapsed().as_secs_f32() / 2.0;
        e.note_off(36);
        let (tl, _) = render(&mut e, 6.0);
        let dc = l.iter().sum::<f32>() / l.len() as f32;
        let side: Vec<f32> = l.iter().zip(&r).map(|(a, b)| a - b).collect();
        let tail = rms(&tl[tl.len() - 24000..]);
        let flag = if peak(&l) > 0.99 { " CLIP" } else { "" };
        let flag2 = if rms(&l) < 0.05 { " QUIET" } else { "" };
        let flag3 = if tail > 1e-3 { " STUCK" } else { "" };
        let flag4 = if cpu > 0.12 { " SLOW" } else { "" };
        println!(
            "{p:2} {:28} pk {:.2} rms {:.3} dc {:+.3} side {:.3} cpu {:.3} tail {:.5}{flag}{flag2}{flag3}{flag4}",
            bass_synth_dsp::presets::preset_name(p),
            peak(&l),
            rms(&l),
            dc,
            rms(&side),
            cpu,
            tail
        );
    }
}

#[test]
fn probe2() {
    for p in [4usize, 7] {
        println!("== preset {p}: bisect stuck tail / dc");
        let variants: [(&str, &[(u32, f32)]); 9] = [
            ("as-is", &[]),
            ("eq off", &[(400, 0.0)]),
            ("dist off", &[(270, 0.0)]),
            ("f1 off", &[(180, 0.0)]),
            ("f2 off", &[(190, 0.0)]),
            ("delay off", &[(283, 0.0)]),
            ("hyper off", &[(274, 0.0)]),
            ("ott off", &[(280, 0.0)]),
            (
                "ext fx off",
                &[
                    (1440, 0.0),
                    (1445, 0.0),
                    (1450, 0.0),
                    (1455, 0.0),
                    (1460, 0.0),
                    (1470, 0.0),
                    (1480, 0.0),
                ],
            ),
        ];
        for (name, sets) in variants {
            let mut e = BassSynthEngine::new(SR);
            e.apply_preset(p);
            for &(id, v) in sets {
                e.set_param(id, v);
            }
            e.note_on(36, 0.9);
            let (l, _) = render(&mut e, 2.0);
            e.note_off(36);
            let (t, _) = render(&mut e, 6.0);
            println!(
                "{name:10} dc {:+.3} tail rms {:.4} tail dc {:+.4}",
                l.iter().sum::<f32>() / l.len() as f32,
                rms(&t[t.len() - 24000..]),
                t[t.len() - 24000..].iter().sum::<f32>() / 24000.0
            );
        }
        let mut e = BassSynthEngine::new(SR);
        e.apply_preset(p);
        println!("mono {} f1 type {} cut {} res {} drive {} fat {} | f2 en {} type {} | env1 a/h/d/s/r {} {} {} {} {} | arp {} pattern {}",
            e.get_param(2), e.get_param(181), e.get_param(182), e.get_param(183), e.get_param(184), e.get_param(185), e.get_param(190), e.get_param(191),
            e.get_param(200), e.get_param(201), e.get_param(202), e.get_param(203), e.get_param(204), e.get_param(1500), e.get_param(8));
    }
    println!("== free LFO trace (50 ms rms)");
    let mut e = init();
    e.set_param(2, 1.0);
    e.set_param(232, 0.0);
    e.set_param(234, 0.0);
    e.set_param(233, 1.0);
    e.set_param(236, 0.0);
    e.set_param(118, 0.0);
    e.set_param(800, 4.0);
    e.set_param(801, 118.0);
    e.set_param(802, 1.0);
    println!(
        "slot: {} {} {} lfo trig {} sync {} rate {}",
        e.get_param(800),
        e.get_param(801),
        e.get_param(802),
        e.get_param(232),
        e.get_param(234),
        e.get_param(233)
    );
    e.note_on(45, 1.0);
    for i in 0..12 {
        let (a, _) = render(&mut e, 0.05);
        print!("{:.3} ", rms(&a));
        if i == 5 {
            e.note_off(45);
            print!("| off | ");
        }
    }
    e.note_on(45, 1.0);
    print!("| on | ");
    for _ in 0..8 {
        let (a, _) = render(&mut e, 0.05);
        print!("{:.3} ", rms(&a));
    }
    println!();
}
