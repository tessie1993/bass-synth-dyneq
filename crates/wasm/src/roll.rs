//! Piano roll and MIDI tools of the clip page, on the main-thread `SeqHost`. The page forwards pointer
//! events and button presses and paints the display list; lists come back in `nums`, text in `bytes`.

use crate::clips::SeqHost;
use bass_synth_dsp::clip::CLIP_NOTES;
use bass_synth_dsp::labels::SEQ_OFFSET_QUANT;
use bass_synth_dsp::param_ids::seq;
use bass_synth_dsp::roll::{self, Fx, Roll, RollNote, SNAPS};
use bass_synth_dsp::seqbank::SLOTS;
use bass_synth_dsp::tool_table::{ToolState, TOOLS};

#[derive(Default)]
pub(crate) struct RollHost {
    roll: Roll,
    tools: ToolState,
}

impl RollHost {
    /// The snap in ticks, the grid notes are recorded on.
    pub(crate) fn grid(&self) -> f32 {
        bass_synth_dsp::roll::SNAPS[self.roll.snap()].1 as f32
    }
}

fn slot_notes(h: &SeqHost, slot: usize) -> Vec<RollNote> {
    let notes = &h.banks.clip.slots[slot.min(SLOTS - 1)].notes;
    notes
        .iter()
        .map(|n| RollNote::new(n.s as i32, n.l as i32, n.p as i32, n.v as i32, n.m))
        .collect()
}

fn load(h: &mut SeqHost) {
    let notes = slot_notes(h, h.banks.clip.active);
    h.roll.roll.set_notes(notes);
    h.roll.tools.base = None;
}

fn effects(h: &mut SeqHost, fx: Fx) -> u32 {
    h.res = [fx.pitch as f64, fx.value as f64, fx.vel as f64, fx.secs as f64];
    fx.flags
}

/// Canvas size in CSS pixels and the clip length parameter; call before the pointer and view calls.
#[no_mangle]
pub unsafe extern "C" fn roll_size(h: *mut SeqHost, w: f64, height: f64, len16: f64) {
    (*h).roll.roll.set_size(w, height, len16);
}

/// The clip's start offset parameter in sixteenths; call with `roll_size`.
#[no_mangle]
pub unsafe extern "C" fn roll_offset(h: *mut SeqHost, off16: f64) {
    (*h).roll.roll.set_offset(off16);
}

/// The clip's loop start (the start flag) and loop end parameters in sixteenths; call with `roll_size`.
#[no_mangle]
pub unsafe extern "C" fn roll_loop(h: *mut SeqHost, start16: f64, end16: f64) {
    (*h).roll.roll.set_loop(start16, end16);
}

/// After `FX_MARKS`: the clip parameters the ruler marks set, as [param id, value] pairs in nums; returns their length.
#[no_mangle]
pub unsafe extern "C" fn roll_marks_out(h: *mut SeqHost) -> u32 {
    let h = &mut *h;
    let [len16, off16] = h.roll.roll.marks();
    let [start16, end16] = h.roll.roll.loop_marks();
    let v = [
        seq::CLIP_LENGTH as f64,
        len16 as f64,
        seq::CLIP_OFFSET as f64,
        off16 as f64,
        seq::CLIP_LOOP_START as f64,
        start16 as f64,
        seq::CLIP_LOOP_END as f64,
        end16 as f64,
    ];
    h.put_nums(v)
}

/// Ruler draw data (`Roll::ruler`) into nums; returns its length.
#[no_mangle]
pub unsafe extern "C" fn roll_ruler(h: *mut SeqHost) -> u32 {
    let h = &mut *h;
    h.roll.roll.ruler(&mut h.nums);
    h.nums.len() as u32
}

/// Takes the notes of the active clip slot; returns their count.
#[no_mangle]
pub unsafe extern "C" fn roll_load(h: *mut SeqHost) -> u32 {
    let h = &mut *h;
    load(h);
    h.roll.roll.notes.len() as u32
}

/// After the banks pulled the engine's parameters: takes the slot's notes when they differ; returns 1 then
/// (the page fits the view to them), 2 for notes a recording added (the view stays).
#[no_mangle]
pub unsafe extern "C" fn roll_pulled(h: *mut SeqHost) -> u32 {
    let h = &mut *h;
    let fresh = slot_notes(h, h.banks.clip.active);
    if h.roll.roll.same_notes(&fresh) {
        return 0;
    }
    load(h);
    if h.banks.take.on {
        2
    } else {
        1
    }
}

/// The edited notes into nums for `seq_apply_notes`; returns their count.
#[no_mangle]
pub unsafe extern "C" fn roll_notes_out(h: *mut SeqHost) -> u32 {
    let h = &mut *h;
    h.roll.roll.trim();
    let v: Vec<f64> = h
        .roll
        .roll
        .notes
        .iter()
        .flat_map(|n| [n.s as f64, n.l as f64, n.p as f64, n.v as f64, n.m as u8 as f64])
        .collect();
    h.put_nums(v) / 5
}

/// Ends an edit (and a tool preview) as one undo step; returns 1 when the notes changed.
#[no_mangle]
pub unsafe extern "C" fn roll_commit(h: *mut SeqHost) -> u32 {
    let h = &mut *h;
    h.roll.tools.base = None;
    h.banks.commit() as u32
}

/// 1 undo, 2 redo: steps the note history and takes the slot's notes; returns 1 when they changed.
#[no_mangle]
pub unsafe extern "C" fn roll_step(h: *mut SeqHost, op: u32) -> u32 {
    let h = &mut *h;
    let ok = h.banks.step_history(op == 2);
    load(h);
    ok as u32
}

/// 0 deletes the selected notes, 1 all notes; returns 1 when notes went.
#[no_mangle]
pub unsafe extern "C" fn roll_edit(h: *mut SeqHost, op: u32) -> u32 {
    let r = &mut (*h).roll.roll;
    (if op == 0 { r.delete_selected() } else { r.clear() }) as u32
}

/// Edit of the selection from the keys or the selection bar (`Roll::key_op`): 0 nothing, 1 selection changed,
/// 2 notes changed.
#[no_mangle]
pub unsafe extern "C" fn roll_key(h: *mut SeqHost, op: u32) -> u32 {
    let h = &mut *h;
    h.roll.roll.key_op(op)
}

/// Display list (`Roll::view`) into nums with the playhead at tick `play` (negative: none); the note
/// count readout goes to bytes and its length to res[0].
#[no_mangle]
pub unsafe extern "C" fn roll_view(h: *mut SeqHost, play: f64) -> u32 {
    let h = &mut *h;
    let (key, scale) = (h.banks.clip_key as i32, h.banks.clip_scale as usize);
    h.roll.roll.view(key, scale, play, &mut h.nums);
    let mut text = format!("{}/{}", h.roll.roll.notes.len(), CLIP_NOTES);
    let sel = h.roll.roll.selected();
    if sel > 0 {
        text.push_str(&format!(" · {sel} sel"));
    }
    h.res[0] = h.put_text(&text) as f64;
    h.nums.len() as u32
}

/// Pointer events return `FX_*` flags (crates/dsp/src/roll.rs); res holds [pitch, value, velocity, seconds].
#[no_mangle]
pub unsafe extern "C" fn roll_down(h: *mut SeqHost, id: i32, x: f64, y: f64, menu_open: u32) -> u32 {
    let h = &mut *h;
    let fx = h.roll.roll.down(id, x, y, menu_open != 0);
    effects(h, fx)
}

#[no_mangle]
pub unsafe extern "C" fn roll_move(h: *mut SeqHost, id: i32, x: f64, y: f64) -> u32 {
    let h = &mut *h;
    let fx = h.roll.roll.moved(id, x, y);
    effects(h, fx)
}

/// `up` 1 for pointer up, 0 for pointer cancel.
#[no_mangle]
pub unsafe extern "C" fn roll_up(h: *mut SeqHost, id: i32, x: f64, y: f64, up: u32) -> u32 {
    let h = &mut *h;
    let fx = h.roll.roll.up(id, x, y, up != 0);
    effects(h, fx)
}

/// Long-press time reached for pointer `id`: 1 when its note now has the menu, 2 when the start offset marker's
/// menu opens (`roll_mark_menu`).
#[no_mangle]
pub unsafe extern "C" fn roll_hold(h: *mut SeqHost, id: i32) -> u32 {
    let r = &mut (*h).roll.roll;
    if r.hold(id) {
        1
    } else if r.hold_mark(id) {
        2
    } else {
        0
    }
}

/// Right click at (`x`, `y`): 1 when it is on the start offset marker, whose menu then opens.
#[no_mangle]
pub unsafe extern "C" fn roll_mark_at(h: *mut SeqHost, x: f64, y: f64) -> u32 {
    (*h).roll.roll.mark_at(x, y) as u32
}

/// The start offset marker's menu as text lines: its title; Wrap Clip to Begin Here, tab, 1 when it would
/// change anything; Quantize, then its steps (the Clip Offset Quant choices), tab separated.
#[no_mangle]
pub unsafe extern "C" fn roll_mark_menu(h: *mut SeqHost) -> u32 {
    let h = &mut *h;
    let wrap = h.roll.roll.wrap_span().is_some() as u8;
    let text = format!(
        "Start offset\nWrap Clip to Begin Here\t{wrap}\nQuantize\t{}",
        SEQ_OFFSET_QUANT.join("\t")
    );
    h.put_text(&text)
}

/// Wrap Clip to Begin Here: the active clip's notes and lane points rotate so playback begins at the start flag
/// and the offset moves there, as one note-history step. Returns 1 when done; apply the clip slot afterwards.
#[no_mangle]
pub unsafe extern "C" fn roll_wrap(h: *mut SeqHost) -> u32 {
    let h = &mut *h;
    let Some([start, off, end]) = h.roll.roll.wrap_span() else {
        return 0;
    };
    if !h.banks.wrap_clip(start, off, end) {
        return 0;
    }
    load(h);
    h.roll.roll.wrapped();
    h.banks.commit();
    1
}

/// The menu note into nums as [pitch, velocity 1..127, ticks, muted, top y, row height]; 0 without one.
#[no_mangle]
pub unsafe extern "C" fn roll_menu_info(h: *mut SeqHost) -> u32 {
    let h = &mut *h;
    match h.roll.roll.menu_info() {
        Some(v) => h.put_nums(v),
        None => 0,
    }
}

/// 0 softer, 1 louder, 2 shorter, 3 longer, 4 mute on/off, 5 delete; returns 1 when done.
#[no_mangle]
pub unsafe extern "C" fn roll_menu_op(h: *mut SeqHost, op: u32) -> u32 {
    (*h).roll.roll.menu_op(op) as u32
}

/// Ends the note menu; returns 1 when it changed the notes.
#[no_mangle]
pub unsafe extern "C" fn roll_menu_close(h: *mut SeqHost) -> u32 {
    (*h).roll.roll.menu_close() as u32
}

#[no_mangle]
pub unsafe extern "C" fn roll_zoom(h: *mut SeqHost, fx: f64, fy: f64) {
    (*h).roll.roll.zoom(fx, fy);
}

/// Shows the whole clip; `full` also fits all notes, `coarse` is a touch screen.
#[no_mangle]
pub unsafe extern "C" fn roll_fit(h: *mut SeqHost, full: u32, coarse: u32) {
    (*h).roll.roll.fit(full != 0, coarse != 0);
}

#[no_mangle]
pub unsafe extern "C" fn roll_fold(h: *mut SeqHost, on: u32, coarse: u32) {
    (*h).roll.roll.set_fold(on != 0, coarse != 0);
}

/// Touch screen (`coarse`) or mouse: the default row height, the fingertip hit areas and gesture slop.
#[no_mangle]
pub unsafe extern "C" fn roll_density(h: *mut SeqHost, coarse: u32) {
    let r = &mut (*h).roll.roll;
    r.set_coarse(coarse != 0);
    r.set_row_h(if coarse != 0 { 18.0 } else { 14.0 });
}

/// Once per frame while a pointer is held: scrolls when the edit is held near a grid edge. Returns the `FX_*` flags
/// (`FX_SCROLL` while it scrolls) with res as for the pointer calls.
#[no_mangle]
pub unsafe extern "C" fn roll_edge(h: *mut SeqHost) -> u32 {
    let h = &mut *h;
    let fx = h.roll.roll.edge_scroll();
    effects(h, fx)
}

#[no_mangle]
pub unsafe extern "C" fn roll_wheel(h: *mut SeqHost, delta: f64, zoom: u32, across: u32) {
    (*h).roll.roll.wheel(delta, zoom != 0, across != 0);
}

/// Sets the tool (0 draw, 1 select, 2 erase) unless `t` is negative; returns the tool.
#[no_mangle]
pub unsafe extern "C" fn roll_tool(h: *mut SeqHost, t: i32) -> u32 {
    let r = &mut (*h).roll.roll;
    if t >= 0 {
        r.set_tool(t as u32);
    }
    r.tool()
}

/// Sets the snap entry unless `i` is negative; returns the entry.
#[no_mangle]
pub unsafe extern "C" fn roll_snap(h: *mut SeqHost, i: i32) -> u32 {
    let r = &mut (*h).roll.roll;
    if i >= 0 {
        r.set_snap(i as usize);
    }
    r.snap() as u32
}

/// The next snap entry (`dir` > 0: finer) or the one before; returns the entry.
#[no_mangle]
pub unsafe extern "C" fn roll_snap_step(h: *mut SeqHost, dir: i32) -> u32 {
    (*h).roll.roll.snap_step(dir) as u32
}

/// Which ways the view can still zoom: bits 1 out / 2 in in time, 4 out / 8 in in row height.
#[no_mangle]
pub unsafe extern "C" fn roll_zoom_room(h: *mut SeqHost) -> u32 {
    (*h).roll.roll.zoom_room()
}

/// Snap entry names, one per line.
#[no_mangle]
pub unsafe extern "C" fn roll_snaps(h: *mut SeqHost) -> u32 {
    let names: Vec<&str> = SNAPS.iter().map(|s| s.0).collect();
    (*h).put_text(&names.join("\n"))
}

/// Thumbnail of clip slot `slot` for a `w` x `height` canvas: [x, y, width] per note in nums; returns
/// the note count.
#[no_mangle]
pub unsafe extern "C" fn roll_preview(h: *mut SeqHost, slot: u32, w: f64, height: f64) -> u32 {
    let h = &mut *h;
    let slot = (slot as usize).min(SLOTS - 1);
    let notes = if slot == h.banks.clip.active {
        h.roll.roll.notes.clone()
    } else {
        slot_notes(h, slot)
    };
    let bars: Vec<(i32, i32, i32)> = notes.iter().map(|n| (n.s, n.l, n.p)).collect();
    let len16 = h.banks.clip.slots[slot].length16() as i32;
    roll::preview(&bars, len16, w, height, &mut h.nums);
    (h.nums.len() / 3) as u32
}

fn clip_title(h: &SeqHost) -> String {
    let name = &h.banks.active_clip().name;
    if name.is_empty() {
        format!("Clip {}", h.banks.clip.active + 1)
    } else {
        name.clone()
    }
}

fn file_name(title: &str) -> String {
    let kept = |c: &char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ' ');
    let plain: String = title.chars().filter(kept).collect();
    let words: Vec<&str> = plain.split_whitespace().collect();
    format!("{}.mid", words.join("-").to_lowercase())
}

/// Name of the active clip, or "Clip N" for an unnamed slot.
#[no_mangle]
pub unsafe extern "C" fn roll_clip_title(h: *mut SeqHost) -> u32 {
    let h = &mut *h;
    let title = clip_title(h);
    h.put_text(&title)
}

/// File name for the active clip's MIDI export.
#[no_mangle]
pub unsafe extern "C" fn roll_clip_file(h: *mut SeqHost) -> u32 {
    let h = &mut *h;
    let name = file_name(&clip_title(h));
    h.put_text(&name)
}

// ---- MIDI tools ----

/// "id\tgroup\tname" per tool, in menu order.
#[no_mangle]
pub unsafe extern "C" fn mt_tools(h: *mut SeqHost) -> u32 {
    let rows: Vec<String> = TOOLS
        .iter()
        .map(|t| format!("{}\t{}\t{}", t.id, t.group, t.name))
        .collect();
    (*h).put_text(&rows.join("\n"))
}

/// Chooses tool `id` unless it is negative; returns the chosen tool's id.
#[no_mangle]
pub unsafe extern "C" fn mt_tool(h: *mut SeqHost, id: i32) -> u32 {
    let t = &mut (*h).roll.tools;
    if id >= 0 {
        t.select(id as u32);
    }
    t.tool().id
}

/// Parameters of the chosen tool, one per line: the name, then for a choice its entries, tab separated.
#[no_mangle]
pub unsafe extern "C" fn mt_params(h: *mut SeqHost) -> u32 {
    let h = &mut *h;
    let rows: Vec<String> = h
        .roll
        .tools
        .tool()
        .params
        .iter()
        .map(|p| {
            let mut row = p.name.to_string();
            for o in p.opts {
                row.push('\t');
                row.push_str(o.0);
            }
            row
        })
        .collect();
    h.put_text(&rows.join("\n"))
}

/// Value of parameter `i`; for a choice, the index of the chosen entry.
#[no_mangle]
pub unsafe extern "C" fn mt_value(h: *mut SeqHost, i: u32) -> f32 {
    (*h).roll.tools.value(i as usize)
}

/// Picks entry `v` of choice parameter `i`.
#[no_mangle]
pub unsafe extern "C" fn mt_set(h: *mut SeqHost, i: u32, v: u32) {
    (*h).roll.tools.set(i as usize, v as usize);
}

/// Steps number parameter `i` up (`dir` 1) or down (-1); its readout goes to bytes.
#[no_mangle]
pub unsafe extern "C" fn mt_bump(h: *mut SeqHost, i: u32, dir: i32) -> u32 {
    let h = &mut *h;
    h.roll.tools.bump(i as usize, dir);
    let text = h.roll.tools.text(i as usize);
    h.put_text(&text)
}

/// 0 reads the seed, 1 sets it from the first `v` bytes of text (a typed number), 2 draws a new one from
/// the random number `v` in 0..1. Returns the seed, or -1 when the text is not a number.
#[no_mangle]
pub unsafe extern "C" fn mt_seed(h: *mut SeqHost, op: u32, v: f64) -> f64 {
    let h = &mut *h;
    match op {
        1 => {
            let typed = h.text_in(v.max(0.0) as u32).trim().parse::<f64>();
            if !typed.is_ok_and(|n| h.roll.tools.set_seed(n)) {
                return -1.0;
            }
        }
        2 => h.roll.tools.roll_seed(v),
        _ => {}
    }
    h.roll.tools.seed as f64
}

/// Runs the chosen tool as a preview over the notes the preview started from; with `refresh`, only when
/// a preview is showing. Returns 0 when nothing ran, 1 when the roll has the result, 2 when the result
/// also hit the note limit (res[0]).
#[no_mangle]
pub unsafe extern "C" fn mt_run(h: *mut SeqHost, refresh: u32) -> u32 {
    let h = &mut *h;
    if refresh != 0 && h.roll.tools.base.is_none() {
        return 0;
    }
    let (key, scale) = (h.banks.clip_key as i32, h.banks.clip_scale as usize);
    let r = &mut h.roll;
    let out = r.tools.run(&r.roll.notes, r.roll.len_ticks(), key, scale);
    let full = out.len() >= CLIP_NOTES;
    r.roll.set_notes(out);
    r.roll.reveal();
    h.res[0] = CLIP_NOTES as f64;
    1 + full as u32
}

/// Keeps the preview as one undo step; returns 0 when there is none.
#[no_mangle]
pub unsafe extern "C" fn mt_keep(h: *mut SeqHost) -> u32 {
    let h = &mut *h;
    if h.roll.tools.base.take().is_none() {
        return 0;
    }
    h.banks.commit();
    1
}

/// Drops the preview: the slot and the roll get the notes from before it. Returns 0 when there is none.
#[no_mangle]
pub unsafe extern "C" fn mt_revert(h: *mut SeqHost) -> u32 {
    let h = &mut *h;
    if h.roll.tools.base.is_none() {
        return 0;
    }
    h.banks.revert();
    load(h);
    1
}

/// What a run works on, as text; res[0] is 1 while a preview is waiting for KEEP or REVERT.
#[no_mangle]
pub unsafe extern "C" fn mt_status(h: *mut SeqHost) -> u32 {
    let h = &mut *h;
    let text = h.roll.tools.status(&h.roll.roll.notes);
    h.res[0] = h.roll.tools.base.is_some() as u8 as f64;
    h.put_text(&text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clips::{seq_bank_load, seq_host_create, seq_host_destroy, seq_notes_live, seq_result, seq_state};
    use bass_synth_dsp::miditools::TOOL_TRANSPOSE;
    use bass_synth_dsp::roll::{
        FX_AUDITION, FX_COMMIT, FX_HOLD, FX_MARKS, FX_MARKS_FIRST, RULER_HEAD, RULER_ITEM, VIEW_HEAD,
    };

    fn hr<'a>(h: *mut SeqHost) -> &'a mut SeqHost {
        unsafe { &mut *h }
    }

    unsafe fn write(h: *mut SeqHost) {
        let n = roll_notes_out(h);
        seq_notes_live(h, n);
    }

    #[test]
    fn a_drawn_note_reaches_the_slot_and_undo_takes_it_back() {
        unsafe {
            let h = seq_host_create();
            seq_bank_load(h, 1, 2, 0);
            roll_size(h, 360.0, 400.0, 16.0);
            roll_fit(h, 0, 0);
            assert_eq!(roll_load(h), 0);
            assert_eq!(roll_down(h, 1, 91.0, 192.0, 0), FX_AUDITION);
            assert_eq!(seq_result(h, 0), 48.0);
            assert_eq!(roll_up(h, 1, 91.0, 192.0, 1), FX_COMMIT);
            write(h);
            assert_eq!(roll_commit(h), 1);
            assert_eq!(hr(h).banks.active_clip().notes.len(), 1);
            assert_eq!(seq_state(h, 1, 6), 1.0);
            assert_eq!(roll_pulled(h), 0);
            assert_eq!(roll_step(h, 1), 1);
            assert_eq!(hr(h).roll.roll.notes.len(), 0);
            assert_eq!(roll_step(h, 2), 1);
            assert_eq!(hr(h).roll.roll.notes.len(), 1);
            let n = roll_view(h, -1.0) as usize;
            assert!(n > VIEW_HEAD);
            assert_eq!(hr(h).text_in(seq_result(h, 0) as u32), format!("1/{CLIP_NOTES}"));
            assert_eq!(roll_preview(h, 0, 96.0, 28.0), 1);
            assert_eq!(roll_edit(h, 1), 1);
            seq_host_destroy(h);
        }
    }

    #[test]
    fn export_file_names_are_plain_lower_case() {
        assert_eq!(file_name("Clip 3"), "clip-3.mid");
        assert_eq!(file_name("  Acid: Line #2 "), "acid-line-2.mid");
    }

    #[test]
    fn a_tool_preview_is_kept_or_reverted() {
        unsafe {
            let h = seq_host_create();
            seq_bank_load(h, 1, 2, 0);
            roll_size(h, 360.0, 400.0, 16.0);
            roll_load(h);
            hr(h).roll.roll.notes = vec![RollNote::new(0, 2, 48, 8, false)];
            write(h);
            roll_commit(h);
            assert_eq!(mt_tool(h, TOOL_TRANSPOSE as i32), TOOL_TRANSPOSE);
            let n = mt_params(h);
            assert_eq!(hr(h).text_in(n), "Amount\nMode\tSemitones\tScale steps");
            assert_eq!(mt_run(h, 0), 1);
            write(h);
            assert_eq!(hr(h).roll.roll.notes[0].p, 60);
            mt_status(h);
            assert_eq!(seq_result(h, 0), 1.0);
            assert_eq!(mt_revert(h), 1);
            assert_eq!(hr(h).roll.roll.notes[0].p, 48);
            assert_eq!(mt_revert(h), 0);
            assert_eq!(mt_run(h, 1), 0);
            assert_eq!(mt_run(h, 0), 1);
            write(h);
            assert_eq!(mt_keep(h), 1);
            assert_eq!(hr(h).banks.active_clip().notes[0].p, 60);
            assert_eq!(mt_seed(h, 2, 0.25), 250_000.0);
            seq_host_destroy(h);
        }
    }

    #[test]
    fn dragging_the_offset_marker_hands_the_clip_parameters_to_write() {
        unsafe {
            let h = seq_host_create();
            seq_bank_load(h, 1, 2, 0);
            roll_size(h, 360.0, 400.0, 16.0);
            roll_offset(h, 0.0);
            roll_fit(h, 0, 0);
            assert_eq!(roll_ruler(h) as usize, RULER_HEAD + 2 * RULER_ITEM);
            assert_eq!(roll_down(h, 1, 42.0, 20.0, 0), FX_HOLD);
            assert_eq!(roll_move(h, 1, 122.0, 20.0), FX_MARKS | FX_MARKS_FIRST);
            assert_eq!(seq_result(h, 1), 4.0);
            assert_eq!(roll_marks_out(h), 8);
            let ids = [seq::CLIP_LENGTH as f64, 16.0, seq::CLIP_OFFSET as f64, 4.0];
            assert_eq!(&hr(h).nums[..4], &ids);
            roll_up(h, 1, 122.0, 20.0, 1);
            seq_host_destroy(h);
        }
    }

    #[test]
    fn the_offset_marker_menu_wraps_the_clip_to_begin_there() {
        unsafe {
            let h = seq_host_create();
            seq_bank_load(h, 1, 2, 0);
            roll_size(h, 360.0, 400.0, 16.0);
            roll_loop(h, 0.0, 0.0);
            roll_offset(h, 0.0);
            roll_fit(h, 0, 0);
            roll_load(h);
            hr(h).roll.roll.notes = vec![RollNote::new(0, 2, 48, 8, false), RollNote::new(8, 2, 50, 8, false)];
            write(h);
            roll_commit(h);
            let n = roll_mark_menu(h);
            assert!(hr(h)
                .text_in(n)
                .contains("Wrap Clip to Begin Here\t0\nQuantize\t1/32\t1/16"));
            assert_eq!(roll_wrap(h), 0, "the offset already is the start");
            roll_offset(h, 4.0);
            let x = 40.0 + 80.0;
            assert_eq!(roll_mark_at(h, x, 20.0), 1);
            assert_eq!(roll_down(h, 1, x, 20.0, 0), FX_HOLD);
            assert_eq!(roll_hold(h, 1), 2);
            roll_up(h, 1, x, 20.0, 1);
            let n = roll_mark_menu(h);
            assert!(hr(h).text_in(n).contains("Wrap Clip to Begin Here\t1"));
            assert_eq!(roll_wrap(h), 1);
            let starts: Vec<u16> = hr(h).banks.active_clip().notes.iter().map(|n| n.s).collect();
            assert_eq!(starts, [0, 24]);
            assert_eq!(hr(h).roll.roll.marks(), [16, 0]);
            assert_eq!(roll_step(h, 1), 1, "one note-history step takes it back");
            assert_eq!(hr(h).roll.roll.notes.iter().map(|n| n.s).collect::<Vec<_>>(), [0, 8]);
            seq_host_destroy(h);
        }
    }
}
