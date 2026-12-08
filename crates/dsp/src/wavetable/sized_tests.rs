use super::quality_tests::inharmonic_db;
use super::*;

const CYCLE: usize = 2048;
const SR: f32 = 48_000.0;
const BLOCK: usize = 128;

/// `frames` frames of `CYCLE` samples, frame `k` = `amp(k)` times a sine.
fn sines(frames: usize, amp: impl Fn(usize) -> f32) -> Vec<f32> {
    (0..frames * CYCLE)
        .map(|i| amp(i / CYCLE) * (TAU * (i % CYCLE) as f32 / CYCLE as f32).sin())
        .collect()
}

/// Frame `k`: amplitude `0.2 + 0.8 k / 255`, the sign alternating, so neighbours differ a lot.
fn alternating(k: usize) -> f32 {
    let a = 0.2 + 0.8 * k as f32 / 255.0;
    if k % 2 == 0 {
        a
    } else {
        -a
    }
}

fn bank_of(pcm: &[f32], frames: usize, morph: u32) -> WavetableBank {
    WavetableBank::from_sized("t", &SizedTable::build(pcm, frames, CYCLE, morph).unwrap())
}

#[test]
fn a_256_frame_table_reads_frame_k_exactly_at_position_k_over_255() {
    let bank = bank_of(&sines(256, alternating), 256, WT_MORPH_NONE);
    assert_eq!(bank.frames(), 256);
    assert_eq!(bank.interp(), FrameInterp::Linear);
    for k in 0..256 {
        let pos = k as f32 / 255.0;
        let cur = bank.cursor(pos, 110.0 / SR);
        for l in 0..2 {
            if cur.mix[l] == 0.0 {
                continue;
            }
            for (j, (&fr, &w)) in cur.frame.iter().zip(&cur.w[l]).enumerate() {
                assert!(w == 0.0 || fr == k, "frame {k}: weight {w} on frame {fr} (tap {j})");
            }
        }
        let got = bank.sample(0.25, pos, 110.0, SR);
        let want = PEAK_TARGET * alternating(k);
        assert!((got - want).abs() < 1e-3, "frame {k}: {got} vs {want}");
    }
}

fn smooth_sample(bank: &WavetableBank, pos: f32, smooth: f32) -> f32 {
    bank.read(&bank.cursor_smooth(pos, 110.0 / SR, smooth), 0.25)
}

#[test]
fn with_smooth_on_positions_between_frames_crossfade_the_two_neighbours() {
    let bank = bank_of(&sines(256, alternating), 256, WT_MORPH_NONE);
    for k in [0usize, 1, 17, 128, 200, 254] {
        for t in [0.25_f32, 0.5, 0.8] {
            let pos = (k as f32 + t) / 255.0;
            let got = smooth_sample(&bank, pos, 1.0);
            let want = PEAK_TARGET * ((1.0 - t) * alternating(k) + t * alternating(k + 1));
            // The position itself carries f32 rounding of about 255 * 6e-8 frames.
            assert!((got - want).abs() < 1e-3, "frame {k} + {t}: {got} vs {want}");
        }
    }
}

#[test]
fn smooth_on_weighs_the_two_frames_exactly_as_the_linear_blend() {
    let bank = bank_of(&sines(40, alternating), 40, WT_MORPH_NONE);
    for pos in [0.0_f32, 0.013, 0.2, 0.37, 0.5, 0.731, 0.99, 1.0] {
        let cur = bank.cursor_smooth(pos, 110.0 / SR, 1.0);
        let fp = pos * 39.0;
        let f = (fp as usize).min(39);
        let t = fp - f as f32;
        let r = fp.round();
        let (f, t) = if (fp - r).abs() < FRAME_SNAP {
            ((r as usize).min(39), 0.0)
        } else {
            (f, t)
        };
        assert_eq!(cur.frame[1], f, "{pos}");
        assert_eq!(cur.frame[2], (f + 1).min(39), "{pos}");
        for l in 0..2 {
            let g = cur.mix[l];
            let lv = bank
                .lay
                .levels
                .iter()
                .position(|lv| (lv.off, lv.len) == cur.level[l])
                .unwrap();
            let s = &bank.scale[lv * 40..][..40];
            assert_eq!(cur.w[l][1].to_bits(), (g * (1.0 - t) * s[f]).to_bits(), "{pos}");
            assert_eq!(cur.w[l][2].to_bits(), (g * t * s[(f + 1).min(39)]).to_bits(), "{pos}");
            assert_eq!((cur.w[l][0], cur.w[l][3]), (0.0, 0.0));
        }
    }
}

#[test]
fn a_table_without_morph_frames_steps_from_frame_to_frame_at_the_half_way_boundaries() {
    let bank = bank_of(&sines(40, alternating), 40, WT_MORPH_NONE);
    assert_eq!(bank.interp(), FrameInterp::Linear);
    assert_eq!((bank.morph(), bank.real_frames()), (WT_MORPH_NONE, 40));
    for k in 0..39 {
        for (t, want_k) in [
            (0.0_f32, k),
            (0.4, k),
            (0.49, k),
            (0.51, k + 1),
            (0.6, k + 1),
            (0.99, k + 1),
        ] {
            let pos = (k as f32 + t) / 39.0;
            let got = bank.sample(0.25, pos, 110.0, SR);
            let want = PEAK_TARGET * alternating(want_k) / alternating(39).abs();
            assert!((got - want).abs() < 1e-3, "frame {k} + {t}: {got} vs {want}");
            let cur = bank.cursor(pos, 110.0 / SR);
            for l in 0..2 {
                for (&fr, &w) in cur.frame.iter().zip(&cur.w[l]) {
                    assert!(w == 0.0 || fr == want_k, "frame {k} + {t}: weight {w} on frame {fr}");
                }
            }
        }
    }
}

#[test]
fn a_table_of_up_to_16_frames_keeps_the_factory_layout_and_its_own_count() {
    let bank = bank_of(&sines(4, |k| (k + 1) as f32 / 4.0), 4, WT_MORPH_NONE);
    assert_eq!(bank.frames(), 4);
    assert_eq!(bank.lay.count, WT_LEVELS);
    assert_eq!(bank.lay.total, 4 * 47_104);
    for k in 0..4 {
        let got = bank.sample(0.25, k as f32 / 3.0, 55.0, SR);
        let want = PEAK_TARGET * (k + 1) as f32 / 4.0;
        assert!((got - want).abs() < 2e-3, "frame {k}: {got} vs {want}");
    }
}

#[test]
fn a_harsh_frame_aliases_below_65_db_at_any_pitch_and_80_db_above_200_hz() {
    // Pulses whose width sweeps across the frames: every harmonic at 1/h, edges in every frame.
    let pcm: Vec<f32> = (0..256 * CYCLE)
        .map(|i| {
            let (k, x) = (i / CYCLE, (i % CYCLE) as f32 / CYCLE as f32);
            if x < 0.1 + 0.8 * k as f32 / 255.0 {
                1.0
            } else {
                -1.0
            }
        })
        .collect();
    let bank = bank_of(&pcm, 256, WT_MORPH_NONE);
    const N: usize = 32768;
    for m in [
        13usize, 19, 29, 43, 75, 139, 301, 601, 1201, 1733, 3415, 5461, 8191, 11003,
    ] {
        for pos in [0.0_f32, 0.37, 1.0] {
            let cur = bank.cursor(pos, m as f32 / N as f32);
            let x: Vec<f32> = (0..N)
                .map(|n| bank.read(&cur, ((n * m) % N) as f32 / N as f32))
                .collect();
            let d = inharmonic_db(&x, m);
            let floor = if m >= 139 { -80.0 } else { -65.0 };
            assert!(d < floor, "{m} cycles at {pos}: {d:.1} dBc");
        }
    }
}

#[test]
fn a_256_frame_table_costs_what_the_report_states_and_the_budget_holds_three() {
    assert_eq!(sized_bytes(256, 1023), 256 * 10_304 * 2 + 11 * 256 * 4);
    assert_eq!(sized_bytes(256, 1023), 5_286_912);
    assert_eq!(sized_bytes(256, cycle_harmonics(1024)), 256 * 6_208 * 2 + 10 * 256 * 4);
    assert_eq!(sized_bytes(16, 1023), 16 * 47_104 * 2 + 31 * 16 * 4);
    assert_eq!(sized_bytes(17, 1023), 17 * 10_304 * 2 + 11 * 17 * 4);
    assert!(3 * sized_bytes(256, 1023) <= SIZED_BUDGET && 4 * sized_bytes(256, 1023) > SIZED_BUDGET);

    let t = SizedTable::build(&sines(256, |_| 0.5), 256, CYCLE, WT_MORPH_NONE).unwrap();
    assert_eq!(t.data.len() * 2 + t.scale.len() * 4, 5_286_912);
    let mut lib = WavetableLibrary::for_engine();
    let base = lib.level_bytes();
    for slot in 1..4 {
        assert_eq!(lib.set_user_sized(slot, &t), SIZED_OK);
    }
    assert_eq!(lib.set_user_sized(0, &t), SIZED_OVER_BUDGET);
    assert_eq!(lib.frames(NUM_WT_BANKS), WT_FRAMES);
    // Replacing a slot's table does not count the table it replaces.
    assert_eq!(lib.set_user_sized(2, &t), SIZED_OK);
    assert_eq!(lib.level_bytes(), base + 3 * 5_286_912);
    assert_eq!(lib.frames(NUM_WT_BANKS + 2), 256);
    assert_eq!(lib.sized_begin(0, 0, 1023, WT_MORPH_NONE, 0), SIZED_INVALID);
    assert_eq!(lib.sized_begin(0, 257, 1023, WT_MORPH_NONE, 257), SIZED_INVALID);
}

fn play(lib: &mut WavetableLibrary, want: usize, idle: bool, ph: &mut f32, inc: f32, out: &mut Vec<f32>) {
    lib.begin_block([Some(want), None, None], BLOCK, SR, idle);
    for _ in 0..BLOCK {
        lib.tick();
        let view = lib.view(lane_index(0));
        out.push(view.read(&view.cursor(0.5, inc), *ph));
        *ph = (*ph + inc).fract();
    }
}

#[test]
fn a_table_swap_under_a_held_note_crossfades_without_a_click() {
    let inc = 55.0 / SR;
    let fade = (XFADE_S * SR).round();
    let bound = PEAK_TARGET * (TAU * inc + 2.0 / fade) + 1e-4;
    let up = SizedTable::build(&sines(64, |_| 1.0), 64, CYCLE, WT_MORPH_NONE).unwrap();
    let down = SizedTable::build(&sines(64, |_| -1.0), 64, CYCLE, WT_MORPH_NONE).unwrap();
    let legacy: Vec<f32> = (0..WT_FRAMES * WT_SIZE)
        .map(|i| (TAU * (i % WT_SIZE) as f32 / WT_SIZE as f32).sin())
        .collect();
    for from_legacy in [false, true] {
        let user = NUM_WT_BANKS + 1;
        let mut lib = WavetableLibrary::for_engine();
        if from_legacy {
            lib.set_user_slot(1, &legacy);
        } else {
            assert_eq!(lib.set_user_sized(1, &up), SIZED_OK);
        }
        let (mut ph, mut out) = (0.0_f32, Vec::new());
        play(&mut lib, user, false, &mut ph, inc, &mut out);
        for _ in 0..4 {
            play(&mut lib, user, false, &mut ph, inc, &mut out);
        }
        assert_eq!(lib.lane_playing(0), Some(user));
        let swap_at = out.len();
        assert_eq!(lib.set_user_sized(1, &down), SIZED_OK);
        for _ in 0..20 {
            play(&mut lib, user, false, &mut ph, inc, &mut out);
        }
        assert_eq!(lib.lane_playing(0), Some(user));
        assert_eq!(lib.frames(user), 64);
        let worst = out.windows(2).fold(0.0_f32, |m, w| m.max((w[1] - w[0]).abs()));
        assert!(
            worst <= bound,
            "legacy first {from_legacy}: step {worst} against {bound}"
        );
        // Before the swap the old table plays; a fade later only the new one.
        let mut p = 0.0_f32;
        for (i, &y) in out.iter().enumerate() {
            let s = PEAK_TARGET * (TAU * p).sin();
            if i < swap_at {
                assert!((y - s).abs() < 2e-3, "sample {i}: {y} vs {s}");
            } else if i > swap_at + BLOCK + fade as usize {
                assert!((y + s).abs() < 2e-3, "sample {i}: {y} vs {}", -s);
            }
            p = (p + inc).fract();
        }
    }
}

#[test]
fn a_16_frame_table_loaded_after_a_sized_one_plays_bit_identical_to_a_fresh_load() {
    let legacy: Vec<f32> = (0..WT_FRAMES * WT_SIZE)
        .map(|i| {
            let f = (i / WT_SIZE) as f32;
            let x = (i % WT_SIZE) as f32 / WT_SIZE as f32;
            (1.0 - 2.0 * x) * (0.3 + f / 20.0) + 0.2 * (TAU * 5.0 * x).sin()
        })
        .collect();
    let t = SizedTable::build(&sines(100, |k| k as f32 / 99.0), 100, CYCLE, WT_MORPH_NONE).unwrap();
    let mut fresh = WavetableLibrary::new();
    fresh.set_user_slot(3, &legacy);
    let mut after = WavetableLibrary::new();
    assert_eq!(after.set_user_sized(3, &t), SIZED_OK);
    assert_eq!(after.frames(NUM_WT_BANKS + 3), 100);
    after.set_user_slot(3, &legacy);
    let (a, b) = (fresh.bank(NUM_WT_BANKS + 3), after.bank(NUM_WT_BANKS + 3));
    assert_eq!(b.frames(), WT_FRAMES);
    assert_eq!(b.interp(), FrameInterp::Cubic);
    for inc in [1e-4_f32, 1.3e-3, 0.011, 0.07, 0.3] {
        for pos in [0.0_f32, 0.21, 0.5, 0.93, 1.0] {
            let (ca, cb) = (a.cursor(pos, inc), b.cursor(pos, inc));
            for i in 0..97 {
                let ph = i as f32 / 97.0;
                assert_eq!(a.read(&ca, ph).to_bits(), b.read(&cb, ph).to_bits());
            }
        }
    }
}

#[test]
fn cycles_that_are_not_a_power_of_two_keep_their_harmonics() {
    let len = 1349;
    let pcm: Vec<f32> = (0..3 * len)
        .map(|i| (TAU * 3.0 * (i % len) as f32 / len as f32).sin() * 0.5)
        .collect();
    let t = SizedTable::build(&pcm, 3, len, WT_MORPH_NONE).unwrap();
    assert_eq!((t.frames, t.harm), (3, 674));
    let bank = WavetableBank::from_sized("odd", &t);
    let got = bank.sample(1.0 / 12.0, 0.5, 55.0, SR);
    assert!((got - PEAK_TARGET).abs() < 2e-3, "{got}");
    assert!(SizedTable::build(&pcm[..len - 1], 1, len, WT_MORPH_NONE).is_none());
}
