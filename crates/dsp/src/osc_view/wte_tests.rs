use super::harm::{HarmEdit, HarmOp, HARM_FRAMES};
use super::wte::*;
use super::wte_view::{level_pos, Layout};
use super::{Gesture, Pointer, Style, ITEM_FLOATS};
use crate::wavetable::{WT_MORPH_CROSSFADE, WT_MORPH_SPECTRAL, WT_MORPH_ZERO_ALL, WT_MORPH_ZERO_FUND};

const W: f32 = 360.0;
const H: f32 = 520.0;

fn levels(d: &WtEdit, f: usize) -> Vec<f32> {
    d.frame(f).0
}

fn close(a: &[f32], b: &[f32], tol: f32) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() <= tol)
}

fn phase_close(a: f32, b: f32, tol: f32) -> bool {
    ((a - b + 0.5).rem_euclid(1.0) - 0.5).abs() <= tol
}

fn items(d: &mut WtEdit) -> Vec<[f32; ITEM_FLOATS]> {
    let mut buf = vec![0.0; 8192 * ITEM_FLOATS];
    let n = d.view(W, H, &mut buf);
    buf.chunks(ITEM_FLOATS).take(n).map(|c| c.try_into().unwrap()).collect()
}

fn style(it: &[[f32; ITEM_FLOATS]], s: Style) -> usize {
    it.iter().filter(|i| i[5] == s as u8 as f32).count()
}

/// A table of `n` key frames, frame f a sine at harmonic f + 1.
fn ladder(n: usize) -> WtEdit {
    let mut d = WtEdit::default();
    d.set_frames(n);
    d.lv.fill(0.0);
    d.ph.fill(0.0);
    for f in 0..n {
        d.lv[f * WTE_BINS + f] = 1.0;
        d.key[f] = true;
    }
    d.select(0);
    d
}

fn peak_bin(d: &WtEdit, f: usize) -> usize {
    let l = levels(d, f);
    (0..WTE_BINS).max_by(|&a, &b| l[a].total_cmp(&l[b])).unwrap()
}

fn peaks(d: &WtEdit) -> Vec<usize> {
    (0..d.frames()).map(|f| peak_bin(d, f)).collect()
}

fn select_range(d: &mut WtEdit, a: usize, b: usize) {
    d.range_mode = false;
    d.select(a);
    d.range_mode = true;
    d.select(b);
    d.range_mode = false;
}

#[test]
fn harmonics_to_waveform_and_back_round_trip() {
    let mut fft = Fft::default();
    let mut lv = vec![0.0; WTE_BINS];
    let mut ph = vec![0.0; WTE_BINS];
    for h in 0..WTE_BINS - 1 {
        lv[h] = ((h * 37) % 101) as f32 / 100.0;
        ph[h] = ((h * 53) % 97) as f32 / 97.0;
    }
    lv[WTE_BINS - 1] = 0.3;
    ph[WTE_BINS - 1] = 0.25;
    let mut w = vec![0.0; WTE_CYCLE];
    fft.synth(&lv, &ph, &mut w);
    // A few harmonics sum as sines at their levels and phases
    let tau = core::f32::consts::TAU;
    let mut few = lv.clone();
    few[8..].fill(0.0);
    let mut w8 = vec![0.0; WTE_CYCLE];
    fft.synth(&few, &ph, &mut w8);
    for i in (0..WTE_CYCLE).step_by(101) {
        let t = i as f32 / WTE_CYCLE as f32;
        let want: f32 = (0..8).map(|h| lv[h] * (tau * ((h + 1) as f32 * t + ph[h])).sin()).sum();
        assert!((w8[i] - want).abs() < 1e-3, "sample {i}: {} vs {want}", w8[i]);
    }
    let (mut l2, mut p2) = (vec![0.0; WTE_BINS], vec![0.0; WTE_BINS]);
    fft.analyze(&w, &mut l2, &mut p2);
    assert!(close(&l2, &lv, 1e-4));
    for h in (0..WTE_BINS).filter(|&h| lv[h] > 0.01) {
        assert!(phase_close(p2[h], ph[h], 1e-3), "harmonic {}", h + 1);
    }
    // A waveform without DC comes back the same through its harmonics
    let mut w3 = vec![0.0; WTE_CYCLE];
    fft.synth(&l2, &p2, &mut w3);
    let peak = w.iter().fold(0.0_f32, |m, v| m.max(v.abs()));
    assert!(close(&w3, &w, 1e-5 * peak));
    // The Nyquist harmonic keeps its sign
    let mut ny = vec![0.0; WTE_BINS];
    ny[WTE_BINS - 1] = 0.5;
    let mut p = vec![0.75; WTE_BINS];
    fft.synth(&ny, &p, &mut w);
    assert!((w[0] + 0.5).abs() < 1e-5 && (w[1] - 0.5).abs() < 1e-5);
    fft.analyze(&w, &mut l2, &mut p);
    assert!((l2[WTE_BINS - 1] - 0.5).abs() < 1e-5 && p[WTE_BINS - 1] == 0.75);
}

#[test]
fn the_default_is_the_harmonic_editors_table_at_full_size() {
    let d = WtEdit::default();
    let h = HarmEdit::default();
    assert_eq!(d.frames(), HARM_FRAMES);
    for f in 0..HARM_FRAMES {
        assert_eq!(d.is_key(f), h.is_key(f));
        let (l, _) = d.frame(f);
        assert!(close(&l[..64], &h.frame(f).0, 1e-5), "frame {f}");
        assert!(l[64..].iter().all(|&v| v == 0.0));
    }
}

#[test]
fn an_old_16_by_64_save_loads_with_its_keys_levels_and_phases() {
    let mut h = HarmEdit::default();
    h.select(5);
    h.run(HarmOp::RandomAll);
    h.row = super::HarmRow::Phases;
    h.run(HarmOp::RandomAll);
    let old = h.save();
    let mut d = WtEdit::default();
    d.set_frames(40);
    assert!(d.load(&old));
    assert_eq!(d.frames(), 16);
    for f in 0..16 {
        assert_eq!(d.is_key(f), h.is_key(f));
        let ((l, p), (hl, hp)) = (d.frame(f), h.frame(f));
        assert!(close(&l[..64], &hl, 1e-5), "frame {f}");
        // Made frames take the morph's phases, which follow a harmonic that fades to silence
        for k in (0..64).filter(|&k| hl[k] > 0.01 && h.is_key(f)) {
            assert!(phase_close(p[k], hp[k], 1e-4), "frame {f} harmonic {}", k + 1);
        }
    }
    // Anything else is refused and changes nothing
    let before = d.save();
    let mut bad = old.clone();
    bad[1] = 17.0;
    assert!(!d.load(&bad) && !d.load(&old[1..]) && !d.load(&[]));
    assert_eq!(d.save(), before);
    // The keys of either version read without loading
    assert_eq!(
        doc_keys(&old).unwrap(),
        (0..16).map(|f| h.is_key(f)).collect::<Vec<_>>()
    );
}

#[test]
fn save_and_load_keep_the_frames_keys_morph_and_come_back_as_text() {
    let mut d = ladder(37);
    d.select(20);
    d.run(WteOp::KeyFrame);
    d.run(WteOp::MorphZeroFund);
    d.select(3);
    d.row = Row::Phases;
    d.run(WteOp::RandomAll);
    let saved = d.save();
    assert!(saved.len() < 37 * 2 * WTE_BINS, "keys only, cut at their last harmonic");
    let mut e = WtEdit::default();
    assert!(e.load(&saved));
    assert_eq!((e.frames(), e.morph), (37, WT_MORPH_ZERO_FUND));
    for f in 0..37 {
        assert_eq!(e.is_key(f), d.is_key(f));
        assert_eq!(e.frame(f), d.frame(f), "frame {f}");
    }
    assert_eq!(e.save(), saved);
    let text = d.save_text();
    let mut t = WtEdit::default();
    assert!(t.load_text(&text) && t.save() == saved);
    assert!(!t.load_text("not base64 !"));
    assert_eq!(doc_floats(&text).unwrap(), saved);
    assert_eq!(
        doc_keys(&saved).unwrap(),
        (0..37).map(|f| d.is_key(f)).collect::<Vec<_>>()
    );
    let mut bad = saved.clone();
    bad[0] = 3.0;
    assert!(!t.load(&bad));
    let mut bad = saved.clone();
    bad.pop();
    assert!(!t.load(&bad));
}

#[test]
fn the_table_has_every_frame_at_its_own_count_and_plays_each_harmonic() {
    let mut d = ladder(200);
    let mut t = vec![0.0; 200 * WTE_CYCLE];
    assert_eq!(d.table(&mut t), 200);
    let tau = core::f32::consts::TAU;
    for f in [0, 1, 99, 199] {
        for i in (0..WTE_CYCLE).step_by(97) {
            let x = i as f32 / WTE_CYCLE as f32;
            let want = (tau * (f + 1) as f32 * x).sin();
            assert!((t[f * WTE_CYCLE + i] - want).abs() < 1e-3, "frame {f} sample {i}");
        }
    }
    let mut short = vec![0.0; 3 * WTE_CYCLE];
    assert_eq!(d.table(&mut short), 3);
}

#[test]
fn frames_between_keys_follow_each_morph() {
    let mut d = WtEdit::default();
    d.set_frames(5);
    for f in 0..5 {
        d.key[f] = f == 0 || f == 4;
    }
    d.lv.fill(0.0);
    d.ph.fill(0.0);
    (d.lv[0], d.ph[0]) = (1.0, 0.1);
    (d.lv[4 * WTE_BINS], d.ph[4 * WTE_BINS]) = (0.5, 0.3);
    d.run(WteOp::MorphSpectral);
    assert_eq!(d.morph, WT_MORPH_SPECTRAL);
    let (l, p) = d.frame(2);
    assert!((l[0] - 0.75).abs() < 1e-5 && phase_close(p[0], 0.2, 1e-5));
    assert_eq!(d.run(WteOp::MorphCrossfade), Gesture::Edit);
    assert_eq!(d.run(WteOp::MorphCrossfade), Gesture::None);
    let (l, _) = d.frame(2);
    let (a, b) = (core::f32::consts::TAU * 0.1, core::f32::consts::TAU * 0.3);
    let want = (0.5 * (a.cos() + 0.5 * b.cos())).hypot(0.5 * (a.sin() + 0.5 * b.sin()));
    assert!((l[0] - want).abs() < 1e-4, "{} vs {want}", l[0]);
    d.run(WteOp::MorphZeroAll);
    assert!(
        d.frame(0).1[0] == 0.25 && d.frame(2).1[0] == 0.25,
        "cosine phase everywhere"
    );
    assert!((d.frame(2).0[0] - 0.75).abs() < 1e-5);
    d.run(WteOp::MorphZeroFund);
    (d.lv[1], d.ph[1]) = (1.0, 0.4);
    assert!(d.frame(0).1[0] == 0.25 && (d.frame(0).1[1] - 0.4).abs() < 1e-5);
    for (op, m) in [
        (WteOp::MorphCrossfade, WT_MORPH_CROSSFADE),
        (WteOp::MorphZeroAll, WT_MORPH_ZERO_ALL),
    ] {
        d.run(op);
        assert!(d.is_on(op) && d.morph == m);
    }
    // Before the first key and after the last, frames copy it
    d.key[0] = false;
    d.run(WteOp::MorphSpectral);
    assert_eq!(d.frame(0), d.frame(4));
    // Remove morph drops the made frames and keeps the keys as they were
    let k = d.frame(4);
    assert_eq!(d.run(WteOp::RemoveMorph), Gesture::Edit);
    assert_eq!(d.frames(), 1);
    assert_eq!(d.frame(0), k);
    assert_eq!(d.run(WteOp::RemoveMorph), Gesture::None);
}

#[test]
fn key_frames_toggle_and_the_last_key_stays() {
    let mut d = WtEdit::default();
    d.select(7);
    assert!(!d.is_key(7));
    assert_eq!(d.run(WteOp::KeyFrame), Gesture::Edit);
    assert!(d.is_key(7));
    d.run(WteOp::KeyFrame);
    assert!(!d.is_key(7));
    d.select(0);
    d.run(WteOp::KeyFrame);
    d.select(15);
    assert_eq!(d.run(WteOp::KeyFrame), Gesture::None);
    assert!(d.is_key(15));
}

#[test]
fn frame_tools_insert_duplicate_remove_move_reverse() {
    let mut d = ladder(6);
    d.select(2);
    assert_eq!(d.run(WteOp::Insert), Gesture::Edit);
    assert_eq!((d.frames(), d.cur), (7, 3));
    assert!(!d.is_key(3), "an inserted frame is made from its neighbours");
    assert_eq!([2, 4].map(|f| peak_bin(&d, f)), [2, 3]);
    d.run(WteOp::Remove);
    assert_eq!(peaks(&d), [0, 1, 2, 3, 4, 5]);
    select_range(&mut d, 1, 2);
    assert_eq!(d.sel, (1, 2));
    d.run(WteOp::Duplicate);
    assert_eq!(peaks(&d), [0, 1, 2, 1, 2, 3, 4, 5]);
    assert_eq!(d.sel, (3, 4));
    d.run(WteOp::Remove);
    assert_eq!(d.frames(), 6);
    d.select(0);
    assert_eq!(d.run(WteOp::MoveRight), Gesture::Edit);
    assert_eq!(&peaks(&d)[..3], &[1, 0, 2]);
    assert_eq!(d.cur, 1);
    d.run(WteOp::MoveLeft);
    assert_eq!(peak_bin(&d, 0), 0);
    assert_eq!(d.run(WteOp::MoveLeft), Gesture::None);
    d.run(WteOp::ReverseFrames);
    assert_eq!(peaks(&d), [5, 4, 3, 2, 1, 0]);
    assert_eq!(d.cur, 5);
    // A selection dropped on a place of the strip
    select_range(&mut d, 0, 1);
    assert!(d.move_selection_to(6));
    assert_eq!(peaks(&d), [3, 2, 1, 0, 5, 4]);
    assert_eq!(d.sel, (4, 5));
    // The last frame stays
    select_range(&mut d, 0, 5);
    assert_eq!(d.run(WteOp::Remove), Gesture::None);
}

#[test]
fn frame_tools_crop_keep_every_nth_copy_paste_and_count() {
    let mut d = ladder(12);
    select_range(&mut d, 3, 5);
    assert_eq!(d.run(WteOp::Copy), Gesture::None);
    d.select(10);
    assert_eq!(d.run(WteOp::Paste), Gesture::Edit);
    assert_eq!(d.frames(), 13, "the paste runs past the end");
    assert_eq!(&peaks(&d)[10..], &[3, 4, 5]);
    assert_eq!(d.sel, (10, 12));
    d.run(WteOp::Crop);
    assert_eq!(peaks(&d), [3, 4, 5]);
    let mut d = ladder(12);
    d.run(WteOp::KeepEvery3);
    assert_eq!(peaks(&d), [0, 3, 6, 9]);
    // Kept frames keep what they played though their keys are gone
    let mut d = WtEdit::default();
    let made = d.frame(6);
    d.run(WteOp::KeepEvery2);
    assert_eq!(d.frames(), 8);
    assert!(close(&d.frame(3).0, &made.0, 1e-5));
    // Setting the count spreads the keys and makes the rest
    let mut d = WtEdit::default();
    let (first, last) = (d.frame(0), d.frame(15));
    assert!(d.set_frames(256));
    assert_eq!(d.frames(), 256);
    assert!(d.is_key(0) && d.is_key(255) && (1..255).all(|f| !d.is_key(f)));
    assert!(close(&d.frame(255).0, &last.0, 1e-6) && close(&d.frame(0).0, &first.0, 1e-6));
    assert!(!d.set_frames(256) && !d.set_frames(999));
    assert!(d.set_frames(1));
    assert_eq!(d.frames(), 1);
}

#[test]
fn harmonic_ops_scale_to_1024_harmonics() {
    let mut d = WtEdit::default();
    d.select(0);
    d.run(WteOp::Saw);
    let l = levels(&d, 0);
    assert!((l[WTE_BINS - 1] - 1.0 / WTE_BINS as f32).abs() < 1e-7);
    d.cursor = 700;
    d.run(WteOp::ClearAbove);
    let l = levels(&d, 0);
    assert!(l[700] > 0.0 && l[701..].iter().all(|&v| v == 0.0));
    d.run(WteOp::OctaveUp);
    let l = levels(&d, 0);
    assert!(l[0] == 0.0 && (l[1] - 1.0).abs() < 1e-6 && (l[1023] - 1.0 / 512.0).abs() < 1e-6);
    d.run(WteOp::OctaveDown);
    assert!((levels(&d, 0)[0] - 1.0).abs() < 1e-6);
    d.run(WteOp::Fade);
    assert!(levels(&d, 0)[1000] < 1e-4);
    d.run(WteOp::FillSine);
    let l = levels(&d, 0);
    assert!(l[0] == 1.0 && l[1..].iter().all(|&v| v == 0.0));
    d.run(WteOp::RemoveFundamental);
    assert_eq!(levels(&d, 0)[0], 0.0);
}

#[test]
fn process_ops_work_on_this_frame_or_every_key_frame() {
    let mut d = ladder(4);
    for f in 0..4 {
        d.lv[f * WTE_BINS + f] = 0.25;
    }
    d.select(1);
    d.run(WteOp::NormalizeEach);
    assert!((levels(&d, 1)[1] - 1.0).abs() < 1e-3 && levels(&d, 2)[2] == 0.25);
    assert!(!d.is_on(WteOp::ScopeAll));
    d.run(WteOp::ScopeAll);
    assert!(d.is_on(WteOp::ScopeAll));
    d.run(WteOp::NormalizeTogether);
    assert!((levels(&d, 1)[1] - 1.0).abs() < 1e-3 && (levels(&d, 2)[2] - 0.25).abs() < 1e-3);
    d.run(WteOp::NormalizeEach);
    assert!((0..4).all(|f| (levels(&d, f)[f] - 1.0).abs() < 1e-3));
    let before = d.frame(2);
    d.run(WteOp::Invert);
    assert!(phase_close(d.frame(2).1[2], before.1[2] + 0.5, 1e-6));
    d.run(WteOp::Invert);
    d.run(WteOp::ReverseCycle);
    assert!(phase_close(d.frame(2).1[2], 0.5 - before.1[2], 1e-6));
    // Blur mixes each frame's levels with its neighbours'
    d.run(WteOp::Blur);
    let l = levels(&d, 1);
    assert!((l[0] - 0.25).abs() < 1e-3 && (l[1] - 0.5).abs() < 1e-3 && (l[2] - 0.25).abs() < 1e-3);
    // Fade edges silences the ends of the cycle
    d.run(WteOp::ScopeAll);
    d.select(0);
    d.run(WteOp::FadeEdges);
    let (l, p) = d.frame(0);
    let mut w = vec![0.0; WTE_CYCLE];
    Fft::default().synth(&l, &p, &mut w);
    assert!(w[0].abs() < 0.05 && w[WTE_CYCLE - 1].abs() < 0.05);
    // A row to every key frame
    d.select(3);
    d.run(WteOp::LevelsToAll);
    assert!((0..4).all(|f| levels(&d, f) == levels(&d, 3)));
}

#[test]
fn drawing_on_the_bars_follows_the_zoom_mask_snap_and_db_scale() {
    let mut d = WtEdit::default();
    d.select(4);
    assert_eq!((d.first, d.count), (0, ZOOM_DEFAULT));
    let p = d.bar_point(W, H, Row::Levels, 2, 0.75);
    assert_eq!(d.pointer(Pointer::Down, p, (W, H), 0.0), Gesture::Edit);
    assert!(d.is_key(4) && (levels(&d, 4)[2] - 0.75).abs() < 0.02);
    d.pointer(Pointer::Up, p, (W, H), 0.0);
    // Zoomed in and scrolled: the bar under the finger is a high harmonic
    d.run(WteOp::ZoomIn);
    d.run(WteOp::ZoomIn);
    assert_eq!(d.count, 12);
    d.scroll_to(500.0);
    let p = d.bar_point(W, H, Row::Levels, 505, 0.5);
    d.pointer(Pointer::Down, p, (W, H), 0.0);
    assert!((levels(&d, 4)[505] - 0.5).abs() < 0.02 && d.cursor == 505);
    assert!(d.text(1).starts_with("H 506 · SHOWN 501-512"), "{}", d.text(1));
    d.pointer(Pointer::Up, p, (W, H), 0.0);
    // Odd-only drawing leaves even harmonics alone across a drag
    d.run(WteOp::MaskOdd);
    let (a, b) = (
        d.bar_point(W, H, Row::Levels, 500, 1.0),
        d.bar_point(W, H, Row::Levels, 503, 1.0),
    );
    d.pointer(Pointer::Down, a, (W, H), 0.0);
    d.pointer(Pointer::Move, b, (W, H), 0.0);
    let l = levels(&d, 4);
    assert!(
        l[500] > 0.9 && l[502] > 0.9 && l[501] == 0.0 && l[503] == 0.0,
        "{:?}",
        &l[500..504]
    );
    d.pointer(Pointer::Up, b, (W, H), 0.0);
    d.run(WteOp::MaskAll);
    // Snap to quarters, and the dB scale
    d.run(WteOp::SnapQuarters);
    let mut p = d.bar_point(W, H, Row::Levels, 506, 0.6);
    p.1 -= 1.0;
    d.pointer(Pointer::Down, p, (W, H), 0.0);
    assert_eq!(levels(&d, 4)[506], 0.5);
    d.pointer(Pointer::Up, p, (W, H), 0.0);
    d.run(WteOp::SnapQuarters);
    d.run(WteOp::DbScale);
    let p = d.bar_point(W, H, Row::Levels, 507, 0.1);
    d.pointer(Pointer::Down, p, (W, H), 0.0);
    assert!((levels(&d, 4)[507] - 0.1).abs() < 0.01);
    assert!((level_pos(0.1, true) - 2.0 / 3.0).abs() < 1e-5 && level_pos(0.0, true) == 0.0);
    d.pointer(Pointer::Up, p, (W, H), 0.0);
    // Zoomed out to every harmonic; the overview bar scrolls
    for _ in 0..10 {
        d.run(WteOp::ZoomOut);
    }
    assert_eq!((d.first, d.count), (0, WTE_BINS));
    d.run(WteOp::ZoomIn);
    assert_eq!(d.pointer(Pointer::Down, (W - 5.0, H - 8.0), (W, H), 0.0), Gesture::View);
    assert_eq!(d.first, WTE_BINS - d.count);
}

fn wave_y(v: f32) -> f32 {
    let (top, bottom) = Layout::new(W, H).wave;
    0.5 * (top + bottom) - v * 0.5 * (bottom - top)
}

fn cycle(d: &WtEdit, f: usize) -> Vec<f32> {
    let (l, p) = d.frame(f);
    let mut w = vec![0.0; WTE_CYCLE];
    Fft::default().synth(&l, &p, &mut w);
    w
}

fn grid_x(d: &mut WtEdit, g: usize) {
    while GRID_STEPS[d.grid.0] < g {
        d.run(WteOp::GridXUp);
    }
    while GRID_STEPS[d.grid.0] > g {
        d.run(WteOp::GridXDown);
    }
}

#[test]
fn drawing_the_waveform_changes_the_harmonics_of_the_same_frame() {
    let mut d = WtEdit::default();
    d.select(0);
    d.run(WteOp::ClearAll);
    grid_x(&mut d, 2);
    assert_eq!(d.text(2), "X 2");
    for (x, v) in [(10.0, 0.8), (W - 10.0, -0.8)] {
        assert_eq!(d.pointer(Pointer::Down, (x, wave_y(v)), (W, H), 0.0), Gesture::Edit);
        d.pointer(Pointer::Up, (x, wave_y(v)), (W, H), 0.0);
    }
    let l = levels(&d, 0);
    assert!(
        (l[0] - 1.0).abs() < 1e-4,
        "a square's fundamental is scaled to 1: {}",
        l[0]
    );
    assert!((l[2] - 1.0 / 3.0).abs() < 0.01 && l[1] < 1e-3, "odd harmonics at 1/h");
    // Freehand snapped to the Y grid
    d.run(WteOp::ClearAll);
    grid_x(&mut d, 0);
    while GRID_STEPS[d.grid.1] != 4 {
        d.run(WteOp::GridYUp);
    }
    assert_eq!((d.text(2).as_str(), d.text(3).as_str()), ("X FREE", "Y 4"));
    let x = |u: f32| 4.0 + u * (W - 8.0);
    d.pointer(Pointer::Down, (x(0.25), wave_y(0.4)), (W, H), 0.0);
    d.pointer(Pointer::Move, (x(0.30), wave_y(0.6)), (W, H), 0.0);
    let w = cycle(&d, 0);
    let at = (0.27 * WTE_CYCLE as f32) as usize;
    let peak = w.iter().fold(0.0_f32, |m, v| m.max(*v));
    assert!((w[at] - peak).abs() < 0.1 * peak, "the drawn plateau tops the cycle");
    d.pointer(Pointer::Up, (x(0.30), wave_y(0.6)), (W, H), 0.0);
}

#[test]
fn brushes_fill_a_grid_cell() {
    let mut d = WtEdit::default();
    d.select(0);
    d.run(WteOp::ClearAll);
    grid_x(&mut d, 1);
    d.run(WteOp::BrushSine);
    assert!(d.is_on(WteOp::BrushSine) && !d.is_on(WteOp::BrushFlat));
    d.pointer(Pointer::Down, (100.0, wave_y(0.5)), (W, H), 0.0);
    let l = levels(&d, 0);
    assert!(
        (l[0] - 0.5).abs() < 0.01 && l[1..].iter().all(|&v| v < 1e-3),
        "one sine across the cycle"
    );
    d.pointer(Pointer::Up, (100.0, wave_y(0.5)), (W, H), 0.0);
    d.run(WteOp::BrushPeak);
    d.pointer(Pointer::Down, (100.0, wave_y(0.5)), (W, H), 0.0);
    let l = levels(&d, 0);
    // A hump over the cycle: harmonic k at 2 / (pi (4 k^2 - 1)) of the drawn height
    let want = |k: f32| 0.5 * 4.0 / (core::f32::consts::PI * (4.0 * k * k - 1.0));
    assert!(
        (l[0] - want(1.0)).abs() < 2e-3 && (l[1] - want(2.0)).abs() < 2e-3,
        "{:?}",
        &l[..3]
    );
    d.pointer(Pointer::Up, (100.0, wave_y(0.5)), (W, H), 0.0);
    d.run(WteOp::ClearAll);
    d.run(WteOp::BrushMirror);
    grid_x(&mut d, 4);
    d.pointer(Pointer::Down, (10.0, wave_y(0.5)), (W, H), 0.0);
    let w = cycle(&d, 0);
    assert!(
        w[10] > 0.1 && (w[10] + w[WTE_CYCLE - 11]).abs() < 0.05,
        "mirrored and negated"
    );
}

#[test]
fn the_strip_taps_scrolls_and_moves_frames_after_a_hold() {
    let mut d = ladder(64);
    let lay = Layout::new(W, H);
    let sy = 0.5 * (lay.strip.0 + lay.strip.1);
    let _ = items(&mut d);
    assert_eq!(d.pointer(Pointer::Down, (40.0, sy), (W, H), 0.0), Gesture::None);
    assert_eq!(d.pointer(Pointer::Up, (41.0, sy), (W, H), 10.0), Gesture::View);
    assert_eq!(d.cur, 2);
    // A quick drag scrolls the strip
    d.pointer(Pointer::Down, (300.0, sy), (W, H), 100.0);
    d.pointer(Pointer::Move, (100.0, sy), (W, H), 150.0);
    d.pointer(Pointer::Up, (100.0, sy), (W, H), 160.0);
    assert!(d.strip_first > 10.0 && d.cur == 2);
    let _ = items(&mut d);
    let first = d.strip_first;
    // Held still, then dragged: the frame moves
    let fx = |f: usize| 4.0 + (f as f32 - first + 0.5) * 14.0;
    let src = first.ceil() as usize + 1;
    let want = peak_bin(&d, src);
    d.pointer(Pointer::Down, (fx(src), sy), (W, H), 1000.0);
    d.pointer(Pointer::Move, (fx(src + 3), sy), (W, H), 1500.0);
    let it = items(&mut d);
    assert!(style(&it, Style::HarmCursor) >= 2, "the drop marker shows");
    assert_eq!(d.pointer(Pointer::Up, (fx(src + 3), sy), (W, H), 1600.0), Gesture::Edit);
    assert_eq!(peak_bin(&d, src + 3), want, "dropped after the frame it was held over");
    assert_eq!(d.sel, (src + 3, src + 3));
    // Range mode: a second tap grows the selection
    d.run(WteOp::RangeSelect);
    let _ = items(&mut d);
    d.pointer(Pointer::Down, (fx(src + 5), sy), (W, H), 2000.0);
    d.pointer(Pointer::Up, (fx(src + 5), sy), (W, H), 2010.0);
    assert_eq!(d.sel, (src + 3, src + 5));
    assert!(
        d.text(0).ends_with(&format!("SEL {}-{}", src + 4, src + 6)),
        "{}",
        d.text(0)
    );
}

#[test]
fn the_view_shows_keys_made_frames_and_stays_on_the_canvas() {
    let mut d = WtEdit::default();
    let it = items(&mut d);
    assert_eq!(style(&it, Style::WtCurrent), 1);
    assert_eq!(style(&it, Style::WtFrame), 2, "the last key and the overview window");
    assert_eq!(style(&it, Style::WtMorph), 14);
    assert_eq!(
        style(&it, Style::HarmLevel),
        ZOOM_DEFAULT,
        "a saw: every harmonic shown"
    );
    assert!(style(&it, Style::WtWave) >= 64);
    d.select(7);
    let it = items(&mut d);
    assert_eq!(style(&it, Style::HarmLevel), 0);
    assert!(style(&it, Style::WtMorph) > ZOOM_DEFAULT);
    for _ in 0..8 {
        d.run(WteOp::ZoomOut);
    }
    d.select(0);
    let it = items(&mut d);
    assert!(style(&it, Style::HarmLevel) <= W as usize / 2, "bars share columns");
    assert!(it
        .iter()
        .all(|i| i[1] >= 0.0 && i[3] <= W + 0.01 && i[2] >= 0.0 && i[4] <= H + 0.01));
    d.set_frames(256);
    d.select(255);
    let it = items(&mut d);
    assert!(it.iter().all(|i| i[1] >= 0.0 && i[3] <= W + 0.01));
    assert_eq!(style(&it, Style::WtCurrent), 1, "the strip follows the current frame");
    assert_eq!(d.text(0), "FRAME 256/256 · KEY");
}

#[test]
fn a_table_read_from_pcm_keeps_its_frames_or_its_morph_keys() {
    let mut src = WtEdit::default();
    src.set_frames(30);
    let mut pcm = vec![0.0; 30 * WTE_CYCLE];
    src.table(&mut pcm);
    let mut d = WtEdit::default();
    assert!(d.import(&pcm, 30, WTE_CYCLE, 0, 30));
    assert_eq!(d.frames(), 30);
    assert!((0..30).all(|f| d.is_key(f)));
    let g = pcm.iter().fold(0.0_f32, |m, v| m.max(v.abs()));
    for f in [0, 13, 29] {
        let want: Vec<f32> = src.frame(f).0.iter().map(|v| v / g).collect();
        assert!(close(&d.frame(f).0, &want, 2e-3), "frame {f}");
    }
    // A table a morph filled from 3 frames: those are the keys
    let mut m = vec![0.0; 256 * 64];
    for (i, v) in m.iter_mut().enumerate() {
        *v = (core::f32::consts::TAU * (i % 64) as f32 / 64.0).sin();
    }
    assert!(d.import(&m, 256, 64, WT_MORPH_CROSSFADE, 3));
    assert_eq!(d.frames(), 256);
    assert_eq!((0..256).filter(|&f| d.is_key(f)).collect::<Vec<_>>(), [0, 128, 255]);
    assert_eq!(d.morph, WT_MORPH_CROSSFADE);
    assert!((d.frame(0).0[0] - 1.0).abs() < 1e-3, "harmonic 1 of a 64-sample cycle");
    assert!(!d.import(&m, 256, 48, 0, 256) && !d.import(&m[..10], 1, 64, 0, 1));
}

#[test]
fn process_ops_remove_dc_phase_align_and_xfade_edges() {
    let mut d = WtEdit::default();
    d.select(0);
    // Shift fundamental phase to 0.37 and verify PhaseAlign zeroes fundamental phase
    d.set(Row::Levels, 0, 1.0);
    d.set(Row::Phases, 0, 0.37);
    d.set(Row::Levels, 1, 0.5);
    d.set(Row::Phases, 1, 0.85);
    let rel_before = (d.frame(0).1[1] - 2.0 * d.frame(0).1[0]).rem_euclid(1.0);
    assert_eq!(d.run(WteOp::PhaseAlign), Gesture::Edit);
    let (_, ph) = d.frame(0);
    assert!(
        ph[0].min(1.0 - ph[0]) < 1e-5,
        "fundamental phase aligned to 0: {}",
        ph[0]
    );
    let rel_after = (ph[1] - 2.0 * ph[0]).rem_euclid(1.0);
    assert!(
        (rel_before - rel_after).abs() < 1e-4,
        "relative harmonic phase preserved"
    );

    // RemoveDC leaves zero-mean cycle
    assert_eq!(d.run(WteOp::RemoveDC), Gesture::Edit);
    let w = cycle(&d, 0);
    let mean = w.iter().sum::<f32>() / w.len() as f32;
    assert!(mean.abs() < 1e-4, "mean after RemoveDC = {mean}");

    // XFadeEdges smooths discontinuity between end and start of cycle
    d.run(WteOp::ClearAll);
    d.eval_formula("x").unwrap(); // ramp from -1 to +1 has jump of ~2 at boundary
    let w_before = cycle(&d, 0);
    let jump_before = (w_before[0] - w_before[WTE_CYCLE - 1]).abs();
    assert_eq!(d.run(WteOp::XFadeEdges), Gesture::Edit);
    let w_after = cycle(&d, 0);
    let jump_after = (w_after[0] - w_after[WTE_CYCLE - 1]).abs();
    assert!(
        jump_after < jump_before * 0.5,
        "edge jump reduced: before={jump_before}, after={jump_after}"
    );
}

#[test]
fn sort_ops_order_frames_by_metric_and_reverse() {
    let mut d = WtEdit::blank(4);
    // Frame 0: harmonic 10 (brightest), low amp 0.2
    // Frame 1: harmonic 1 (darkest), high amp 0.9
    // Frame 2: harmonic 4, amp 0.5
    // Frame 3: harmonic 2, amp 0.7
    let specs = [(9, 0.2_f32), (0, 0.9), (3, 0.5), (1, 0.7)];
    for (f, &(bin, amp)) in specs.iter().enumerate() {
        d.select(f);
        d.set(Row::Levels, bin, amp);
    }

    // Sort by brightness: harmonic 1, 2, 4, 10
    assert_eq!(d.run(WteOp::SortByBrightness), Gesture::Edit);
    let bins: Vec<usize> = (0..4).map(|f| peak_bin(&d, f)).collect();
    assert_eq!(bins, vec![0, 1, 3, 9]);

    // Sort by RMS: amp 0.2, 0.5, 0.7, 0.9
    assert_eq!(d.run(WteOp::SortByRms), Gesture::Edit);
    let amps: Vec<f32> = (0..4)
        .map(|f| d.frame(f).0.iter().copied().fold(0.0_f32, f32::max))
        .collect();
    assert!(amps.windows(2).all(|w| w[0] <= w[1] + 1e-4), "RMS sorted: {amps:?}");

    // Sort by Peak: also monotonic by amp
    assert_eq!(d.run(WteOp::SortReverse), Gesture::Edit);
    assert_eq!(d.run(WteOp::SortByPeak), Gesture::Edit);
    let peaks: Vec<f32> = (0..4)
        .map(|f| cycle(&d, f).iter().fold(0.0_f32, |m, v| m.max(v.abs())))
        .collect();
    assert!(peaks.windows(2).all(|w| w[0] <= w[1] + 1e-3), "Peak sorted: {peaks:?}");

    // Sort by Fundamental: frame with bin 0 (amp 0.9) ends up last
    assert_eq!(d.run(WteOp::SortByFundamental), Gesture::Edit);
    assert_eq!(peak_bin(&d, 3), 0);
}

#[test]
fn formula_eval_undo_redo_and_export_mono_pcm() {
    let mut d = WtEdit::default();
    assert!(!d.can_undo() && !d.can_redo());
    let orig_f0 = d.frame(0).0;

    // Formula evaluation succeeds and pushes undo
    assert!(d.eval_formula("sin(pi * x * (1 + floor(z * 3)))").is_ok());
    assert!(d.can_undo() && !d.can_redo());
    assert_ne!(d.frame(0).0, orig_f0);
    // Frame 0 is fundamental sine (bin 0 near 1.0)
    assert!((d.frame(0).0[0] - 1.0).abs() < 0.02);

    // Invalid formula returns Err and does not corrupt state
    let after_formula = d.frame(0).0;
    assert!(d.eval_formula("sin(x + )").is_err());
    assert_eq!(d.frame(0).0, after_formula);

    // Undo restores original; redo restores formula result
    assert!(d.undo());
    assert_eq!(d.frame(0).0, orig_f0);
    assert!(d.can_redo());
    assert!(d.redo());
    assert_eq!(d.frame(0).0, after_formula);
    assert!(!d.can_redo());

    // View-only op does not clear redo or pollute undo
    assert!(d.undo());
    assert_eq!(d.run(WteOp::DbScale), Gesture::View);
    assert!(d.can_redo());

    // Export mono PCM matches frames * WTE_CYCLE and is finite
    let pcm = d.export_mono_pcm();
    assert_eq!(pcm.len(), d.frames() * WTE_CYCLE);
    assert!(pcm.iter().all(|v| v.is_finite()));
    assert!(pcm.iter().any(|v| v.abs() > 0.1));
}
