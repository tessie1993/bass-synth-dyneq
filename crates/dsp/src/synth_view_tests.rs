use super::*;

fn eng() -> BassSynthEngine {
    BassSynthEngine::new(48_000.0)
}

#[test]
fn switches_and_menus_read_their_values() {
    assert!(on(1.0) && on(0.5) && !on(0.49));
    assert_eq!(index(2.4), 2);
    assert_eq!(index(2.5), 3);
}

#[test]
fn osc_mode_rules() {
    assert_eq!(osc_rule(0, 0.0), 1);
    assert_eq!(osc_rule(0, 1.0), 0);
    assert_eq!(osc_rule(1, 4.0), 1);
    assert_eq!(osc_rule(2, 1.0), 1);
    assert_eq!(osc_rule(2, 2.0), 1);
    assert_eq!(osc_rule(2, 3.0), 0);
    assert_eq!(osc_rule(3, 1.0), DROP_SAMPLE);
    assert_eq!(osc_rule(3, 4.0), DROP_PAGE);
    assert_eq!(osc_rule(3, 3.0), DROP_WAVETABLE);
    assert_eq!(osc_rule(3, 0.0), DROP_WAVETABLE);
    assert_eq!(osc_rule(9, 0.0), 0);
    assert_eq!(osc_coarse_param(1), 3701);
    assert!(meta(osc_coarse_param(2)).is_some());
}

#[test]
fn osc_badge_shows_the_frame_or_the_mode_and_position() {
    assert_eq!(osc_badge(0.0, 0.3, 2.0, 16.0), "F 3/16");
    assert_eq!(osc_badge(1.0, 0.256, 0.0, 0.0), "SAMPLE · 26%");
}

#[test]
fn depth_slider_steps_in_percent() {
    assert_eq!(depth_slider(-0.426), -43.0);
    assert_eq!(depth_value(25.0), 0.25);
    assert_eq!(depth_value(400.0), 1.0);
    assert_eq!(depth_text(0.5), "50%");
}

#[test]
fn a_fader_drag_across_its_track_sweeps_the_knob_range() {
    assert_eq!(fader_knob_x(100.0, 100.0), crate::knob::DRAG_PX);
    assert_eq!(fader_knob_x(10.0, 0.0), 10.0 * crate::knob::DRAG_PX);
    let mut k = crate::knob::Knob::new(meta(pid::MASTER_GAIN), 0.0, f64::NAN);
    let lo = k.min();
    k.set(lo);
    k.begin(fader_knob_x(0.0, 200.0), 0.0);
    k.drag(0, fader_knob_x(200.0, 200.0), 0.0);
    assert_eq!(k.value(), k.max());
}

#[test]
fn fader_view_places_fill_mod_bar_and_dot() {
    let m = meta(pid::MASTER_GAIN).unwrap();
    let v = param_meta::from_norm(m, 0.5);
    let r = fader_view(m, v, -0.2, 0.7, 0.1);
    assert!((r[2] - 0.5).abs() < 1e-4);
    assert!((r[3] - 30.0).abs() < 1e-2);
    assert!((r[4] - 70.0).abs() < 1e-2, "bar clamps at the track end");
    assert!((r[5] - 60.0).abs() < 1e-2);
    let none = fader_view(m, v, f32::NAN, f32::NAN, f32::NAN);
    assert!(none[3].is_nan() && none[5].is_nan());
}

#[test]
fn popovers_stay_inside_the_window_and_band() {
    assert_eq!(drop_left(1000.0, 200.0, 950.0), 794.0);
    assert_eq!(drop_left(1000.0, 200.0, -20.0), 6.0);
    assert_eq!(drop_top(40.0), 46.0);
    assert_eq!(pop_max_h(0.0, 800.0), 784.0);
    assert_eq!(pop_max_h(0.0, 50.0), 160.0);
    assert_eq!(
        pop_place(1000.0, 0.0, 800.0, 100.0, 100.0, 40.0, 20.0, 200.0, 100.0),
        [20.0, 126.0]
    );
    assert_eq!(
        pop_place(1000.0, 0.0, 800.0, 100.0, 700.0, 40.0, 20.0, 200.0, 100.0),
        [20.0, 594.0]
    );
    let [_, top] = pop_place(1000.0, 0.0, 400.0, 100.0, 150.0, 40.0, 20.0, 200.0, 300.0);
    assert_eq!(top, 10.0);
}

#[test]
fn recording_texts() {
    assert_eq!(clock_text(0.0), "0:00.0");
    assert_eq!(clock_text(65.27), "1:05.3");
    assert_eq!(clock_text(59.96), "1:00.0");
    assert_eq!(rec_time_text(96_000.0, 48_000.0), "0:02.0");
    assert_eq!(rec_time_text(5.0, 0.0), "0:00.0");
    assert_eq!(take_info_text(48_000.0, 48_000.0, 1_572_864.0), "0:01.0 · 1.5 MB");
    assert_eq!(sample_loaded_text(66_150.0, 44_100.0, 1), "1.50s loaded as User 2");
}

#[test]
fn take_wave_draws_peak_columns() {
    let mut s = vec![0.0f32; 400];
    s[150] = -0.5;
    let mut out = [0.0f32; 12];
    assert_eq!(take_wave(&s, 4, 40.0, &mut out), 4);
    assert_eq!(&out[3..6], &[1.5, 10.5, 30.5]);
    assert_eq!(&out[0..3], &[0.5, 20.0, 21.0]);
    assert_eq!(take_wave(&[], 4, 40.0, &mut out), 0);
}

#[test]
fn scope_trace_spans_the_canvas() {
    let mut out = [0.0f32; 6];
    assert_eq!(scope_points(&[0.0, 2.0, -1.0], 100.0, 100.0, &mut out), 3);
    assert_eq!(out, [0.0, 50.0, 50.0, 6.0, 100.0, 94.0]);
}

#[test]
fn env_geometry_maps_levels_and_hits_handles() {
    let g = EnvGeom::new(216.0, 122.0);
    assert_eq!(g.xy(0.0, 0.0), (8.0, 112.0));
    assert_eq!(g.xy(1.0, 1.0), (208.0, 12.0));
    assert_eq!(g.level(62.0), 0.5);
    let p = EnvParams::default();
    let mut d = [0.0f32; GRAPH_LEN];
    envelope::graph(0, &p, 120.0, false, 0.0, &mut d);
    let (x, y) = g.xy(d[G_HANDLES + 3], d[G_HANDLES + 4]);
    assert_eq!(env_hit(&d, &g, x + 5.0, y - 5.0), 1);
    assert_eq!(env_hit(&d, &g, x + 9.0, y), -1);
}

#[test]
fn env_view_is_in_canvas_px() {
    let e = eng();
    let mut out = vec![0.0f32; ENV_VIEW_LEN];
    assert_eq!(e.env_view_px(1, 216.0, 122.0, &mut out), ENV_VIEW_LEN);
    let n = out[0] as usize;
    assert!(n > 2 && out[2] as usize > 2, "ENV 2 draws the amp envelope behind it");
    let poly = out[7] as usize;
    assert_eq!(
        (out[poly], out[poly + 1]),
        (8.0, 112.0 - 100.0 * e.params.env_params[1].start)
    );
    assert_eq!(out[3], -1.0);
    assert_eq!((out[9], out[10], out[11], out[12]), (112.0, 8.0, 208.0, 6.0));
    for i in 0..out[1] as usize {
        assert_eq!(out[out[6] as usize + i].fract(), 0.5, "grid lines on the pixel centre");
    }
    let mut e0 = vec![0.0f32; ENV_VIEW_LEN];
    e.env_view_px(0, 216.0, 122.0, &mut e0);
    assert_eq!(e0[2], 0.0);
}

#[test]
fn env_level_bar_rises_from_the_base() {
    assert_eq!(env_level_bar(0.0, 216.0, 122.0), None);
    assert_eq!(env_level_bar(0.5, 216.0, 122.0), Some([210.0, 62.0, 4.0, 50.0]));
    assert_eq!(env_level_bar(3.0, 216.0, 122.0), Some([210.0, 12.0, 4.0, 100.0]));
}

#[test]
fn env_view_options_flip_and_bump_the_revision() {
    let mut v = EnvView::default();
    assert!(v.level_db && v.zoom_locked && !v.beat_grid);
    v.op(ENV_OP_LEVEL_DB, 0.0);
    assert!(!v.flag(ENV_OP_LEVEL_DB));
    assert_eq!(v.rev, 1);
    v.op(ENV_OP_GRID, 1.0);
    v.op(ENV_OP_GRID, 1.0);
    assert!(v.flag(ENV_OP_GRID));
    assert_eq!(v.rev, 2, "no change, no bump");
    v.op(ENV_OP_LOCK, 0.0);
    assert!(!v.flag(ENV_OP_LOCK));
    assert_eq!(v.view_ms(), 0.0);
}

fn handle_px(e: &BassSynthEngine, env: usize, i: usize, w: f32, h: f32) -> (f32, f32) {
    let mut out = vec![0.0f32; ENV_VIEW_LEN];
    e.env_view_px(env, w, h, &mut out);
    let at = out[5] as usize + 2 * i;
    (out[at] + 3.0, out[at + 1] + 3.0)
}

#[test]
fn env_pointer_hovers_drags_and_resets_a_curve_handle() {
    let mut e = eng();
    let (w, h) = (216.0, 122.0);
    let (x, y) = handle_px(&e, 0, 0, w, h);
    // The box is drawn at half the canvas size: the pointer is scaled to canvas px
    e.env_pointer(0, Pointer::Move as u32, x / 2.0, y / 2.0, w / 2.0, h / 2.0, w, h, 0.0);
    assert_eq!(e.env_view.hot(), 0);
    let rev = e.env_view.rev;
    e.env_pointer(0, Pointer::Down as u32, x, y, w, h, w, h, 0.0);
    e.env_pointer(0, Pointer::Move as u32, x, 20.0, w, h, w, h, 0.0);
    let mut t = vec![0.0; 4096];
    e.flush_inputs(&mut t);
    let id = envelope::curve_id(0, 0);
    let p = e.params.env_params[0];
    let want = envelope::curve_from_handle(0, &p, 0, EnvGeom::new(w, h).level(20.0));
    assert!((e.get_param(id) - want).abs() < 1e-3);
    assert_ne!(e.get_param(id), meta(id).unwrap().default);
    e.env_pointer(0, Pointer::Up as u32, x, 20.0, w, h, w, h, 0.0);
    assert!(e.env_view.rev > rev);
    let (x, y) = handle_px(&e, 0, 0, w, h);
    e.env_pointer(0, Pointer::Reset as u32, x, y, w, h, w, h, 0.0);
    e.flush_inputs(&mut t);
    assert_eq!(e.get_param(id), meta(id).unwrap().default);
}

#[test]
fn env_pointer_zooms_only_the_unlocked_view() {
    let mut e = eng();
    let (w, h) = (216.0, 122.0);
    e.env_pointer(0, Pointer::Down as u32, 100.0, 100.0, w, h, w, h, 0.0);
    e.env_pointer(0, Pointer::Move as u32, 100.0, 20.0, w, h, w, h, 0.0);
    assert_eq!(e.env_view.view_ms(), 0.0);
    e.env_pointer(0, Pointer::Up as u32, 100.0, 20.0, w, h, w, h, 0.0);
    e.env_view.op(ENV_OP_LOCK, 0.0);
    e.env_pointer(0, Pointer::Down as u32, 100.0, 100.0, w, h, w, h, 0.0);
    e.env_pointer(0, Pointer::Move as u32, 100.0, 20.0, w, h, w, h, 0.0);
    let p = e.params.env_params[0];
    assert_eq!(e.env_view.view_ms(), envelope::zoom_view(&p, e.params.bpm, 0.0, 80.0));
}

#[test]
fn env_tags_name_the_modes() {
    let mut p = EnvParams::default();
    assert_eq!(env_tags(&p, false), "");
    p.bpm_sync = true;
    p.looping = true;
    assert_eq!(env_tags(&p, true), "BPM LOOP BEATS");
}

#[test]
fn user_sample_selection_keeps_a_sample_mode() {
    let mut e = eng();
    e.set_param(osc_id(1, 1), 3.0);
    e.osc_select_user_sample(1);
    assert_eq!(e.get_param(osc_id(1, 1)), 3.0);
    assert_eq!(e.get_param(osc_id(1, 2)), 5.0);
    assert_eq!(e.get_param(osc_id(1, 0)), 1.0);
    e.set_param(osc_id(1, 1), 0.0);
    e.osc_select_user_sample(1);
    assert_eq!(e.get_param(osc_id(1, 1)), 1.0);
}

#[test]
fn card_summaries_join_their_parts() {
    let mut e = eng();
    e.set_param(pid::SUB_ENABLED, 1.0);
    e.set_param(pid::SUB_OCTAVE, -1.0);
    let sub = e.card_summary(0, 0, 0);
    assert!(sub.starts_with("ON · "), "{sub}");
    assert!(sub.contains("OCT -1"), "{sub}");
    assert!(sub.contains(" · LVL "), "{sub}");
    let osc = e.card_summary(1, 0, 0);
    assert_eq!(osc.split(" · ").count(), 2, "{osc}");
    assert!(e
        .card_summary(1, 0, 1)
        .starts_with(labels::OSC_ROUTE[index(e.get_param(osc_id(0, 19))) as usize]));
    e.set_param(pid::MONO, 1.0);
    e.set_param(pid::LEGATO, 0.0);
    let voice = e.card_summary(4, 0, 0);
    assert!(voice.starts_with("MONO · PORTA "), "{voice}");
    assert!(e.card_summary(5, 0, 0).starts_with("MONO · PORTA "));
    assert!(e.card_summary(6, 0, 0).starts_with("A ×"));
    let env = e.card_summary(3, 2, 0);
    assert!(env.starts_with("ENV 3 · ATK "), "{env}");
    assert_eq!(env.split(" · ").count(), 5);
    let db = e.card_summary(3, 0, 0);
    e.env_view.op(ENV_OP_LEVEL_DB, 0.0);
    assert_ne!(db, e.card_summary(3, 0, 0), "SUS follows the dB / % choice");
    assert!(e.card_summary(7, 0, 0).starts_with("MAIN "));
    assert_eq!(e.card_summary(1, 0, 2), "");
    assert_eq!(e.card_summary(99, 0, 0), "");
}
