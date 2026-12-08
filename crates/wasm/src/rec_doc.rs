//! Page bridge of the recorder (`recdoc_`): `RecDoc` lives on the main thread and holds the document,
//! its editor and undo, the view and the master parameters (bass_synth_rec::view::Screen does the
//! work). The page forwards pointer events and commands and paints the display list; lists come
//! back in `nums`, bytes (playlists, render jobs, the saved document, summaries, text) in `bytes`,
//! extra results in `res`. Inputs are written into `recdoc_bytes_ptr(d, len)` first.

use std::rc::Rc;

use bass_synth_rec::edit::{Editor, Selection, Snap};
use bass_synth_rec::master::{Master, MASTER_PARAM_COUNT};
use bass_synth_rec::model::{blocks_for, BlockState, Clip, LoopRegion, Options, Source, Track, COLOURS};
use bass_synth_rec::playlist::{compile, segments};
use bass_synth_rec::view::{Screen, FX_COMMIT, FX_FREED, FX_PARAM, FX_REPAINT, PHASE_END};
use bass_synth_rec::{Segment, MAX_CLIPS, MAX_TRACKS, SEG_BYTES};

pub const DOC_MAGIC: u32 = 0x4443_4552;
pub const DOC_VERSION: u32 = 1;

pub const JOB_VERSION: u32 = 1;
pub const JOB_SONG: u32 = 0;
pub const JOB_LOOP: u32 = 1;
pub const JOB_TRACK: u32 = 2;
pub const JOB_SELECTION: u32 = 3;
pub const JOB_PEAK: u32 = 4;
pub const JOB_COLUMNS: u32 = 5;
/// Job flags: render through the master; segments at unity gain without fades.
pub const JOB_MASTER: u32 = 1;
pub const JOB_RAW: u32 = 2;

pub struct RecDoc {
    screen: Screen,
    master: Master,
    nums: Vec<f64>,
    bytes: Vec<u8>,
    staged: usize,
}

impl RecDoc {
    fn put_bytes(&mut self, b: Vec<u8>) -> u32 {
        self.bytes = b;
        self.staged = 0;
        self.bytes.len() as u32
    }

    fn put_text(&mut self, s: &str) -> u32 {
        self.put_bytes(s.as_bytes().to_vec())
    }

    // The first `len` input bytes; the input is used up.
    fn input(&mut self, len: u32) -> Vec<u8> {
        let n = (len as usize).min(self.bytes.len());
        self.staged = 0;
        self.bytes[..n].to_vec()
    }
}

fn i16s(b: &[u8]) -> Vec<i16> {
    b.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect()
}

fn f32s(b: &[u8]) -> Vec<f32> {
    b.chunks_exact(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect()
}

struct Wr(Vec<u8>);

impl Wr {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn i64(&mut self, v: i64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn f32(&mut self, v: f32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn f64(&mut self, v: f64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
}

struct Rd<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Rd<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.at.checked_add(n)?;
        let s = self.b.get(self.at..end)?;
        self.at = end;
        Some(s)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|s| s[0])
    }
    fn u32(&mut self) -> Option<u32> {
        self.take(4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn u64(&mut self) -> Option<u64> {
        let s = self.take(8)?;
        let mut a = [0u8; 8];
        a.copy_from_slice(s);
        Some(u64::from_le_bytes(a))
    }
    fn i64(&mut self) -> Option<i64> {
        self.u64().map(|v| v as i64)
    }
    fn f32(&mut self) -> Option<f32> {
        self.u32().map(f32::from_bits)
    }
    fn f64(&mut self) -> Option<f64> {
        self.u64().map(f64::from_bits)
    }
}

fn block_code(s: BlockState) -> u8 {
    match s {
        BlockState::Present => 0,
        BlockState::Mono => 1,
        BlockState::Freed => 2,
    }
}

// ---- the saved document ----

/// The document as bytes: header, master values, sources (no audio, no summaries), tracks and clips.
fn save(ed: &Editor, master: &Master) -> Vec<u8> {
    let p = &ed.project;
    let mut sources: Vec<Rc<Source>> = Vec::new();
    for c in p.tracks.iter().flat_map(|t| t.clips().iter()) {
        if !sources.iter().any(|s| Rc::ptr_eq(s, &c.source)) {
            sources.push(Rc::clone(&c.source));
        }
    }
    let mut w = Wr(Vec::new());
    w.u32(DOC_MAGIC);
    w.u32(DOC_VERSION);
    w.f64(p.rate);
    w.f64(p.bpm);
    let lr = p.loop_region;
    let (b0, b1) = lr.beats.unwrap_or((0.0, 0.0));
    w.i64(lr.start);
    w.i64(lr.len);
    w.u8(lr.beats.is_some() as u8);
    w.f64(b0);
    w.f64(b1);
    w.i64(p.cursor);
    let o = p.options;
    w.u8(o.master as u8);
    w.u8(o.sync as u8);
    w.u8(o.metronome as u8);
    w.f32(o.click_level);
    w.u32(o.count_in_bars);
    w.u32(p.next_clip);
    w.u32(p.next_track);
    w.u32(p.next_source);
    w.u32(ed.snap.index() as u32);
    w.u32(MASTER_PARAM_COUNT as u32);
    for id in 0..MASTER_PARAM_COUNT as u32 {
        w.f32(master.get(id));
    }
    w.u32(sources.len() as u32);
    for s in &sources {
        w.u32(s.id);
        w.u32(s.channels);
        w.i64(s.frames);
        w.u32(s.block_count() as u32);
        for b in 0..s.block_count() {
            w.u8(block_code(s.block(b)));
        }
    }
    w.u32(p.tracks.len() as u32);
    for t in &p.tracks {
        w.u32(t.id);
        w.u32(t.name.len() as u32);
        w.0.extend_from_slice(t.name.as_bytes());
        w.f32(t.gain_db);
        w.f32(t.pan);
        w.u8(t.mute as u8);
        w.u8(t.solo as u8);
        w.u8(t.arm as u8);
        w.u32(t.colour);
        w.u32(t.clips().len() as u32);
        for c in t.clips() {
            w.u32(c.id);
            w.u32(c.source.id);
            w.i64(c.start);
            w.i64(c.len);
            w.i64(c.src_off);
            w.f32(c.gain_db);
            w.i64(c.fade_in);
            w.i64(c.fade_out);
            w.u8(c.reverse as u8);
        }
    }
    w.0
}

/// A saved document back: the editor, the master values and the source ids (summaries to come).
/// Anything malformed refuses the whole document.
fn load(b: &[u8]) -> Option<(Editor, Vec<f32>, Vec<u32>)> {
    let mut r = Rd { b, at: 0 };
    if r.u32()? != DOC_MAGIC || r.u32()? != DOC_VERSION {
        return None;
    }
    let (rate, bpm) = (r.f64()?, r.f64()?);
    if !(rate.is_finite() && (1_000.0..=768_000.0).contains(&rate) && bpm.is_finite() && bpm > 0.0) {
        return None;
    }
    let mut ed = Editor::new(rate, bpm);
    let max = ed.project.max_frames();
    let (start, len) = (r.i64()?, r.i64()?);
    let has_beats = r.u8()? != 0;
    let (b0, b1) = (r.f64()?, r.f64()?);
    let cursor = r.i64()?;
    let options = Options {
        master: r.u8()? != 0,
        sync: r.u8()? != 0,
        metronome: r.u8()? != 0,
        click_level: r.f32()?,
        count_in_bars: r.u32()?,
    };
    let (next_clip, next_track, next_source, snap) = (r.u32()?, r.u32()?, r.u32()?, r.u32()?);
    let n_master = r.u32()? as usize;
    if n_master > 1_024 {
        return None;
    }
    let mut values = Vec::with_capacity(n_master);
    for _ in 0..n_master {
        values.push(r.f32()?);
    }
    let n_src = r.u32()? as usize;
    if n_src > MAX_TRACKS * MAX_CLIPS {
        return None;
    }
    let mut srcs: Vec<Rc<Source>> = Vec::new();
    for _ in 0..n_src {
        let (id, ch, frames, blocks) = (r.u32()?, r.u32()?, r.i64()?, r.u32()? as usize);
        let fits = (1..=2).contains(&ch) && frames > 0 && frames <= max && blocks == blocks_for(frames);
        if !fits || srcs.iter().any(|s| s.id == id) {
            return None;
        }
        let mut s = Source::new(id, ch, frames, ed.project.freed_list());
        for i in 0..blocks {
            let state = match r.u8()? {
                0 => BlockState::Present,
                1 => BlockState::Mono,
                2 => BlockState::Freed,
                _ => return None,
            };
            s.set_block(i, state, &[]);
        }
        srcs.push(Rc::new(s));
    }
    let n_tracks = r.u32()? as usize;
    if n_tracks == 0 || n_tracks > MAX_TRACKS {
        return None;
    }
    let mut tracks = Vec::with_capacity(n_tracks);
    let mut ids = next_clip;
    let mut top_clip = 0;
    for _ in 0..n_tracks {
        let id = r.u32()?;
        let name_len = r.u32()? as usize;
        if name_len > 256 {
            return None;
        }
        let name = String::from_utf8_lossy(r.take(name_len)?).into_owned();
        let mut t = Track::new(id, name);
        t.set_gain_db(r.f32()?);
        t.set_pan(r.f32()?);
        t.mute = r.u8()? != 0;
        t.solo = r.u8()? != 0;
        t.arm = r.u8()? != 0;
        t.colour = r.u32()? % COLOURS;
        let n_clips = r.u32()? as usize;
        if n_clips > MAX_CLIPS {
            return None;
        }
        for _ in 0..n_clips {
            let (cid, sid) = (r.u32()?, r.u32()?);
            let (start, len, src_off) = (r.i64()?, r.i64()?, r.i64()?);
            let source = Rc::clone(srcs.iter().find(|s| s.id == sid)?);
            let mut c = Clip::window(cid, source, start, src_off, len);
            c.set_gain_db(r.f32()?);
            c.fade_in = r.i64()?;
            c.fade_out = r.i64()?;
            c.reverse = r.u8()? != 0;
            let count = t.clips().len();
            if !t.place(c, &mut ids) || t.clips().len() != count + 1 {
                return None;
            }
            top_clip = top_clip.max(cid);
        }
        tracks.push(Rc::new(t));
    }
    if r.at != b.len() {
        return None;
    }
    let top_track = tracks.iter().map(|t| t.id).max().unwrap_or(0);
    let top_source = srcs.iter().map(|s| s.id).max().unwrap_or(0);
    let p = &mut ed.project;
    p.tracks = tracks;
    p.loop_region = if len > 0 && start >= 0 && start <= max - len {
        LoopRegion {
            start,
            len,
            beats: if has_beats { Some((b0, b1)) } else { None },
        }
    } else {
        LoopRegion::default()
    };
    p.cursor = cursor.clamp(0, max);
    p.options = options;
    p.next_clip = next_clip.max(top_clip.saturating_add(1));
    p.next_track = next_track.max(top_track.saturating_add(1));
    p.next_source = next_source.max(top_source.saturating_add(1));
    ed.snap = Snap::from_index(snap as usize);
    if !ed.project.check() {
        return None;
    }
    let loading = srcs.iter().map(|s| s.id).collect();
    Some((ed, values, loading))
}

// ---- render jobs ----

fn job_segments(t: &Track, only: Option<&[u32]>, unity: bool, no_fades: bool) -> Vec<Segment> {
    t.clips()
        .iter()
        .zip(segments(t))
        .filter(|(c, _)| only.is_none_or(|ids| ids.contains(&c.id)))
        .map(|(_, mut s)| {
            if unity {
                s.gain = 1.0;
            }
            if no_fades {
                s.fade_in = 0;
                s.fade_out = 0;
            }
            s
        })
        .collect()
}

/// Render job `kind` (JOB_*) for the worker: header, then per track its settings and segments, then
/// the master values. None when there is nothing to render.
fn job(d: &RecDoc, kind: u32, a: f64, b: f64) -> Option<Vec<u8>> {
    let ed = &d.screen.ed;
    let v = &d.screen.view;
    let p = &ed.project;
    let n = p.tracks.len();
    let all = if n >= 32 { u32::MAX } else { (1u32 << n) - 1 };
    let track_arg = |x: f64| {
        if x.is_finite() && x >= 0.0 {
            x as usize
        } else {
            ed.focus
        }
    };
    let span_of = |ids: &[u32]| {
        let clips: Vec<&Clip> = ids.iter().filter_map(|&id| p.clip(id)).collect();
        let from = clips.iter().map(|c| c.start).min().unwrap_or(0);
        let to = clips.iter().map(|c| c.end()).max().unwrap_or(0);
        let mask = ids
            .iter()
            .filter_map(|&id| p.find_clip(id))
            .fold(0u32, |m, (ti, _)| m | (1u32 << ti));
        (from, to, mask)
    };
    let mut only: Option<Vec<u32>> = None;
    let (mut unity, mut no_fades, mut columns) = (false, false, 0u32);
    let (from, to, mask, flags) = match kind {
        JOB_SONG => (0, p.end(), all, JOB_MASTER),
        JOB_LOOP => {
            let lr = p.loop_region;
            if lr.len <= 0 {
                return None;
            }
            (lr.start, lr.start + lr.len, all, JOB_MASTER)
        }
        JOB_TRACK => {
            let t = track_arg(a);
            let through = if b >= 0.5 { JOB_MASTER } else { 0 };
            (0, p.track(t)?.end(), 1u32 << t.min(31), through)
        }
        JOB_SELECTION => match &ed.selection {
            Selection::None => return None,
            Selection::Range { from, to, tracks } => (*from, *to, *tracks, 0),
            Selection::Clips(ids) => {
                let (from, to, mask) = span_of(ids);
                only = Some(ids.clone());
                (from, to, mask, 0)
            }
        },
        JOB_PEAK => {
            let ids = ed.touched();
            let (from, to, mask) = span_of(&ids);
            only = Some(ids);
            unity = true;
            no_fades = true;
            (from, to, mask, JOB_RAW)
        }
        JOB_COLUMNS => {
            let t = track_arg(a);
            p.track(t)?;
            columns = if b.is_finite() && b >= 1.0 {
                b.min(65_536.0) as u32
            } else {
                1
            };
            no_fades = true;
            (v.frame_at(v.header_w), v.frame_at(v.w), 1u32 << t.min(31), 0)
        }
        _ => return None,
    };
    if to <= from || mask == 0 {
        return None;
    }
    let mut w = Wr(Vec::new());
    w.u32(JOB_VERSION);
    w.u32(kind);
    w.f64(p.rate);
    w.f64(from as f64);
    w.f64(to as f64);
    w.u32(flags);
    w.u32(columns);
    let picked: Vec<usize> = (0..n).filter(|&ti| ti < 32 && mask & (1u32 << ti) != 0).collect();
    w.u32(picked.len() as u32);
    for ti in picked {
        let t = &p.tracks[ti];
        let alone = kind == JOB_TRACK;
        let tflags = if alone { 0 } else { t.mute as u32 | (t.solo as u32) << 1 };
        let segs = job_segments(t, only.as_deref(), unity, no_fades);
        w.u32(ti as u32);
        w.f32(t.gain_db);
        w.f32(t.pan);
        w.u32(tflags);
        w.u32(segs.len() as u32);
        let mut buf = [0u8; SEG_BYTES];
        for s in &segs {
            s.write(&mut buf);
            w.0.extend_from_slice(&buf);
        }
    }
    w.u32(MASTER_PARAM_COUNT as u32);
    for id in 0..MASTER_PARAM_COUNT as u32 {
        w.f32(d.master.get(id));
    }
    Some(w.0)
}

// ---- exports ----

#[no_mangle]
pub extern "C" fn recdoc_create(rate: f64) -> *mut RecDoc {
    let screen = Screen::new(rate);
    let master = Master::new(screen.ed.project.rate as f32);
    Box::into_raw(Box::new(RecDoc {
        screen,
        master,
        nums: Vec::new(),
        bytes: Vec::new(),
        staged: 0,
    }))
}

#[no_mangle]
pub unsafe extern "C" fn recdoc_destroy(d: *mut RecDoc) {
    if !d.is_null() {
        drop(Box::from_raw(d));
    }
}

#[no_mangle]
pub unsafe extern "C" fn recdoc_nums_ptr(d: *mut RecDoc) -> *const f64 {
    let d = &*d;
    d.nums.as_ptr()
}

/// The byte buffer, grown to at least `len` bytes (never shrunk, contents kept): write inputs
/// here, read byte results from here (`len` 0).
#[no_mangle]
pub unsafe extern "C" fn recdoc_bytes_ptr(d: *mut RecDoc, len: u32) -> *mut u8 {
    let d = &mut *d;
    let n = len as usize;
    if d.bytes.len() < n {
        d.bytes.resize(n, 0);
    }
    d.staged = n;
    d.bytes.as_mut_ptr()
}

/// Extra result `i` of the last call that documents one.
#[no_mangle]
pub unsafe extern "C" fn recdoc_res(d: *mut RecDoc, i: u32) -> f64 {
    let d = &*d;
    d.screen.res.get(i as usize).copied().unwrap_or(0.0)
}

// ---- view ----

/// Canvas size in CSS pixels; `compact` 1 is the phone layout.
#[no_mangle]
pub unsafe extern "C" fn recdoc_size(d: *mut RecDoc, w: f64, h: f64, compact: u32) {
    let d = &mut *d;
    d.screen.set_size(w, h, compact != 0);
}

/// Display list into nums (layout in bass_synth_rec::view::Screen::display) with the playhead at
/// `play_frame` (negative: none) and the grid at `bpm`. Meters come from telemetry floats (f32 LE)
/// written to the byte buffer right before this call. Returns the number of values.
#[no_mangle]
pub unsafe extern "C" fn recdoc_view(d: *mut RecDoc, play_frame: f64, bpm: f64) -> u32 {
    let d = &mut *d;
    if d.staged >= 4 {
        let n = d.staged.min(d.bytes.len());
        let tele = f32s(&d.bytes[..n]);
        d.screen.set_tele(&tele);
    }
    d.staged = 0;
    let mut out = std::mem::take(&mut d.nums);
    d.screen.display(play_frame, bpm, &mut out);
    d.nums = out;
    d.nums.len() as u32
}

/// `factor` > 1 zooms in about canvas x `anchor_x`.
#[no_mangle]
pub unsafe extern "C" fn recdoc_zoom(d: *mut RecDoc, factor: f64, anchor_x: f64) {
    let d = &mut *d;
    d.screen.zoom(factor, anchor_x);
}

#[no_mangle]
pub unsafe extern "C" fn recdoc_wheel(d: *mut RecDoc, delta: f64, zoom: u32, across: u32) {
    let d = &mut *d;
    d.screen.wheel(delta, zoom != 0, across != 0);
}

/// 0 the song, 1 the selection, 2 the loop region.
#[no_mangle]
pub unsafe extern "C" fn recdoc_fit(d: *mut RecDoc, what: u32) {
    let d = &mut *d;
    d.screen.fit(what);
}

// ---- pointer ----

/// Pointer down; `mods` 1 shift, 2 ctrl / meta, 4 alt, 8 touch or pen. Returns FX_* flags
/// (bass_synth_rec::view), extra results in res.
#[no_mangle]
pub unsafe extern "C" fn recdoc_down(d: *mut RecDoc, id: i32, x: f64, y: f64, mods: u32) -> u32 {
    let d = &mut *d;
    d.screen.down(id, x, y, mods)
}

/// Pointer move, pressed or hovering (res[0] is then the cursor kind).
#[no_mangle]
pub unsafe extern "C" fn recdoc_move(d: *mut RecDoc, id: i32, x: f64, y: f64) -> u32 {
    let d = &mut *d;
    d.screen.moved(id, x, y)
}

/// `up` 1 for pointer up, 0 for pointer cancel (takes the gesture back).
#[no_mangle]
pub unsafe extern "C" fn recdoc_up(d: *mut RecDoc, id: i32, x: f64, y: f64, up: u32) -> u32 {
    let d = &mut *d;
    d.screen.up(id, x, y, up != 0)
}

/// Long-press time reached for pointer `id`.
#[no_mangle]
pub unsafe extern "C" fn recdoc_hold(d: *mut RecDoc, id: i32) -> u32 {
    let d = &mut *d;
    d.screen.hold(id)
}

/// Sets the tool (0 select, 1 move, 2 cut) unless `t` is negative; returns the tool.
#[no_mangle]
pub unsafe extern "C" fn recdoc_tool(d: *mut RecDoc, t: i32) -> u32 {
    let d = &mut *d;
    if t >= 0 {
        d.screen.set_tool(t as u32);
    }
    d.screen.tool()
}

/// Sets the snap entry unless `i` is negative; returns the entry.
#[no_mangle]
pub unsafe extern "C" fn recdoc_snap(d: *mut RecDoc, i: i32) -> u32 {
    let d = &mut *d;
    if i >= 0 {
        d.screen.set_snap(i as usize);
    }
    d.screen.ed.snap.index() as u32
}

/// Snap entry names, one per line, into bytes.
#[no_mangle]
pub unsafe extern "C" fn recdoc_snaps(d: *mut RecDoc) -> u32 {
    let d = &mut *d;
    let names: Vec<&str> = Snap::ALL.iter().map(|s| s.name()).collect();
    d.put_text(&names.join("\n"))
}

// ---- edit ----

/// Command `op` (bass_synth_rec::view::CMD_*: 0 split, 1 delete, 2 cut, 3 copy, 4 paste, 5 duplicate,
/// 6 repeat, 7 crop, 8 reverse, 9 fade in, 10 fade out, 11 gain, 12 normalise apply, 13 select all,
/// 14 select none, 15 loop from selection, 16 track add, 17 track remove, 18 track clear, 19 undo,
/// 20 redo, 21 clear history, 22 free unused). Returns FX_* flags.
#[no_mangle]
pub unsafe extern "C" fn recdoc_cmd(d: *mut RecDoc, op: u32, a: f64, b: f64) -> u32 {
    let d = &mut *d;
    d.screen.command(op, a, b)
}

/// 0 undo steps, 1 redo steps.
#[no_mangle]
pub unsafe extern "C" fn recdoc_depth(d: *mut RecDoc, which: u32) -> u32 {
    let d = &*d;
    let n = if which == 0 {
        d.screen.ed.undo_depth()
    } else {
        d.screen.ed.redo_depth()
    };
    n as u32
}

// ---- mixer ----

/// Field 0 gain dB, 1 pan, 2 mute, 3 solo, 6 arm, 7 colour of `track`; `phase` 0 begin, 1 move,
/// 2 end of a drag. res = [track, field, value kept].
#[no_mangle]
pub unsafe extern "C" fn recdoc_track_set(d: *mut RecDoc, track: u32, field: u32, value: f64, phase: u32) -> u32 {
    let d = &mut *d;
    d.screen.track_set(track as usize, field, value, phase)
}

#[no_mangle]
pub unsafe extern "C" fn recdoc_track_get(d: *mut RecDoc, track: u32, field: u32) -> f64 {
    let d = &*d;
    d.screen.track_get(track as usize, field)
}

/// Renames `track` to the first `len` input bytes when `len` > 0; the name goes to bytes.
#[no_mangle]
pub unsafe extern "C" fn recdoc_track_name(d: *mut RecDoc, track: u32, len: u32) -> u32 {
    let d = &mut *d;
    let t = track as usize;
    if len > 0 {
        let raw = d.input(len);
        let name: String = String::from_utf8_lossy(&raw).trim().chars().take(32).collect();
        if !name.is_empty() {
            d.screen.ed.set_name(t, &name);
        }
    }
    let name = d.screen.ed.project.track(t).map_or(String::new(), |t| t.name.clone());
    d.put_text(&name)
}

/// Master parameter `id` (bass_synth_rec::master::P_*); res = [id, value kept].
#[no_mangle]
pub unsafe extern "C" fn recdoc_master_set(d: *mut RecDoc, id: u32, value: f64, phase: u32) -> u32 {
    let d = &mut *d;
    if id as usize >= MASTER_PARAM_COUNT || !value.is_finite() {
        return 0;
    }
    d.master.set(id, value as f32);
    d.screen.res[0] = id as f64;
    d.screen.res[1] = d.master.get(id) as f64;
    let mut fx = FX_PARAM | FX_REPAINT;
    if phase == PHASE_END {
        fx |= FX_COMMIT;
    }
    fx
}

#[no_mangle]
pub unsafe extern "C" fn recdoc_master_get(d: *mut RecDoc, id: u32) -> f64 {
    let d = &*d;
    d.master.get(id) as f64
}

/// EQ response in dB at `bins` log-spaced frequencies from 20 Hz to 20 kHz, into nums.
#[no_mangle]
pub unsafe extern "C" fn recdoc_master_curve(d: *mut RecDoc, bins: u32) -> u32 {
    let d = &mut *d;
    let n = (bins as usize).clamp(2, 4_096);
    let (lo, hi) = (20f64.ln(), 20_000f64.ln());
    d.nums.clear();
    for i in 0..n {
        let f = (lo + (hi - lo) * i as f64 / (n - 1) as f64).exp();
        let db = d.master.response_db(f as f32) as f64;
        d.nums.push(db);
    }
    n as u32
}

// ---- out ----

/// Playlist bytes of `track` for rec_playlist_set (empty for a track that does not exist).
#[no_mangle]
pub unsafe extern "C" fn recdoc_playlist(d: *mut RecDoc, track: u32) -> u32 {
    let d = &mut *d;
    let b = d.screen.ed.project.track(track as usize).map_or(Vec::new(), compile);
    d.put_bytes(b)
}

/// Tracks whose playlist changed since the last call, as bits.
#[no_mangle]
pub unsafe extern "C" fn recdoc_dirty_tracks(d: *mut RecDoc) -> u32 {
    let d = &mut *d;
    d.screen.take_dirty()
}

/// Released audio as (source, first block, end block) triples in nums; end -1 is the whole source.
#[no_mangle]
pub unsafe extern "C" fn recdoc_freed(d: *mut RecDoc) -> u32 {
    let d = &mut *d;
    let freed = d.screen.take_freed();
    d.nums.clear();
    for &(s, from, to) in &freed {
        let end = if to == u32::MAX { -1.0 } else { to as f64 };
        d.nums.extend([s as f64, from as f64, end]);
    }
    freed.len() as u32
}

/// Render job bytes (0 song, 1 loop, 2 track `a` through the master when `b` is 1, 3 selection,
/// 4 peak of the touched clips, 5 `b` exact columns of track `a` across the view); 0 when empty.
#[no_mangle]
pub unsafe extern "C" fn recdoc_job(d: *mut RecDoc, kind: u32, a: f64, b: f64) -> u32 {
    let d = &mut *d;
    match job(d, kind, a, b) {
        Some(bytes) => d.put_bytes(bytes),
        None => 0,
    }
}

/// The document as bytes, for storage.
#[no_mangle]
pub unsafe extern "C" fn recdoc_save(d: *mut RecDoc) -> u32 {
    let d = &mut *d;
    let b = save(&d.screen.ed, &d.master);
    d.put_bytes(b)
}

/// Loads `len` saved bytes; returns FX_* flags (every playlist and parameter to resend), 0 when the
/// bytes are refused (the document is left as it was).
#[no_mangle]
pub unsafe extern "C" fn recdoc_load(d: *mut RecDoc, len: u32) -> u32 {
    let d = &mut *d;
    let raw = d.input(len);
    let (ed, values, loading) = match load(&raw) {
        Some(v) => v,
        None => return 0,
    };
    d.master = Master::new(ed.project.rate as f32);
    for (id, v) in values.iter().enumerate().take(MASTER_PARAM_COUNT) {
        d.master.set(id as u32, *v);
    }
    d.screen.replace_editor(ed, loading);
    d.screen.res[2] = -1.0;
    let mut fx = FX_COMMIT | FX_REPAINT | FX_PARAM;
    if d.screen.freed_pending() {
        fx |= FX_FREED;
    }
    fx
}

/// Sources of the document as [id, channels, blocks, frames] in nums; returns their count.
#[no_mangle]
pub unsafe extern "C" fn recdoc_sources(d: *mut RecDoc) -> u32 {
    let d = &mut *d;
    let srcs = d.screen.doc_sources();
    d.nums.clear();
    for s in &srcs {
        d.nums
            .extend([s.id as f64, s.channels as f64, s.block_count() as f64, s.frames as f64]);
    }
    srcs.len() as u32
}

/// Waveform summaries of `source` (i16 LE, 207 values per block) into bytes.
#[no_mangle]
pub unsafe extern "C" fn recdoc_summary_out(d: *mut RecDoc, source: u32) -> u32 {
    let d = &mut *d;
    match d.screen.summaries(source) {
        Some(v) => {
            let b: Vec<u8> = v.iter().flat_map(|x| x.to_le_bytes()).collect();
            d.put_bytes(b)
        }
        None => 0,
    }
}

/// Summaries of a loaded source from `len` input bytes.
#[no_mangle]
pub unsafe extern "C" fn recdoc_summary_in(d: *mut RecDoc, source: u32, len: u32) -> u32 {
    let d = &mut *d;
    let sums = i16s(&d.input(len));
    if d.screen.summary_in(source, sums) {
        FX_REPAINT
    } else {
        0
    }
}

/// Readout text (cursor position, selection, last notice) into bytes.
#[no_mangle]
pub unsafe extern "C" fn recdoc_status(d: *mut RecDoc) -> u32 {
    let d = &mut *d;
    let s = d.screen.status();
    d.put_text(&s)
}

// ---- record ----

/// A take starts: returns its source id; res[0] start frame, res[1] targets (track index + 1 per
/// 4 bits, 0 ends), res[2] target count.
#[no_mangle]
pub unsafe extern "C" fn recdoc_take_new(d: *mut RecDoc) -> u32 {
    let d = &mut *d;
    d.screen.take_new()
}

/// A finished block of the take; its summaries (i16 LE) are the `len` input bytes.
#[no_mangle]
pub unsafe extern "C" fn recdoc_take_block(
    d: *mut RecDoc,
    source: u32,
    index: u32,
    frames: u32,
    ch_mask: u32,
    len: u32,
) -> u32 {
    let d = &mut *d;
    let sums = i16s(&d.input(len));
    d.screen
        .take_block(source, index as usize, frames as usize, ch_mask, &sums)
}

/// The tick's provisional state: frames so far and the summaries of the block being written.
#[no_mangle]
pub unsafe extern "C" fn recdoc_take_live(d: *mut RecDoc, source: u32, frames: f64, len: u32) {
    let d = &mut *d;
    let sums = i16s(&d.input(len));
    d.screen.take_live(source, frames as i64, &sums);
}

/// A finished loop pass: source frames [off, off + len) at `start` on `track`.
#[no_mangle]
pub unsafe extern "C" fn recdoc_take_pass(d: *mut RecDoc, source: u32, track: u32, start: f64, off: f64, len: f64) {
    let d = &mut *d;
    d.screen
        .take_pass(source, track as usize, start as i64, off as i64, len as i64);
}

/// The take ended (`reason` 0 stop, 1 pool empty, 2 timeline end, 3 no target left): its clips are
/// placed as one undo step. Returns FX_* flags.
#[no_mangle]
pub unsafe extern "C" fn recdoc_take_end(d: *mut RecDoc, source: u32, frames: f64, reason: u32) -> u32 {
    let d = &mut *d;
    d.screen.take_end(source, frames as i64, reason)
}

// ---- import ----

/// A new source for a decoded file; 0 when it cannot be one. res[0] is its block count.
#[no_mangle]
pub unsafe extern "C" fn recdoc_import_begin(d: *mut RecDoc, channels: u32, frames: f64) -> u32 {
    let d = &mut *d;
    let frames = if frames.is_finite() { frames as i64 } else { 0 };
    d.screen.import_begin(channels, frames)
}

/// Block `index`: `frames` f32 LE frames per channel, planar, in the `len` input bytes. Returns the
/// channel mask to store it with (1 or 3), 0 when refused.
#[no_mangle]
pub unsafe extern "C" fn recdoc_import_block(d: *mut RecDoc, source: u32, index: u32, frames: u32, len: u32) -> u32 {
    let d = &mut *d;
    let pcm = f32s(&d.input(len));
    d.screen.import_block(source, index as usize, frames as usize, &pcm)
}

/// Places the import on `track` at frame `at`; res[0] is the clip id. Returns FX_* flags.
#[no_mangle]
pub unsafe extern "C" fn recdoc_import_end(d: *mut RecDoc, source: u32, track: u32, at: f64) -> u32 {
    let d = &mut *d;
    let at = if at.is_finite() { at as i64 } else { 0 };
    d.screen.import_end(source, track as usize, at)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bass_synth_rec::master::P_LEVEL;
    use bass_synth_rec::model::SUM_VALUES;
    use bass_synth_rec::playlist::validate;
    use bass_synth_rec::view::{CLIP_LOADING, CLIP_REC, CMD_UNDO, FX_HOLD, VIEW_HEAD};

    unsafe fn put(d: *mut RecDoc, data: &[u8]) -> u32 {
        let p = recdoc_bytes_ptr(d, data.len() as u32);
        std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
        data.len() as u32
    }

    unsafe fn bytes(d: *mut RecDoc, n: u32) -> Vec<u8> {
        std::slice::from_raw_parts(recdoc_bytes_ptr(d, 0), n as usize).to_vec()
    }

    unsafe fn nums(d: *mut RecDoc, n: u32) -> Vec<f64> {
        std::slice::from_raw_parts(recdoc_nums_ptr(d), n as usize).to_vec()
    }

    unsafe fn import(d: *mut RecDoc, frames: usize, track: u32, at: f64) -> u32 {
        let id = recdoc_import_begin(d, 2, frames as f64);
        assert!(id > 0);
        let l: Vec<f32> = (0..frames).map(|i| (i as f32 * 0.01).sin() * 0.5).collect();
        let mut planar = l.clone();
        planar.extend(l.iter().map(|x| -x));
        let pcm: Vec<u8> = planar.iter().flat_map(|x| x.to_le_bytes()).collect();
        let n = put(d, &pcm);
        assert_eq!(recdoc_import_block(d, id, 0, frames as u32, n), 3);
        assert_eq!(recdoc_import_end(d, id, track, at) & FX_COMMIT, FX_COMMIT);
        id
    }

    fn layout(d: *mut RecDoc) -> Vec<(usize, u32, i64, i64, i64, u32, f32)> {
        let d = unsafe { &*d };
        let mut out = Vec::new();
        for (ti, t) in d.screen.ed.project.tracks.iter().enumerate() {
            for c in t.clips() {
                out.push((ti, c.id, c.start, c.len, c.src_off, c.source.id, c.gain_db));
            }
        }
        out
    }

    #[test]
    fn a_document_survives_save_and_load_and_feeds_the_worklet() {
        unsafe {
            let d = recdoc_create(48_000.0);
            recdoc_size(d, 1_000.0, 400.0, 0);
            let src = import(d, 10_000, 0, 1_000.0);
            assert_eq!(recdoc_dirty_tracks(d), 1);
            let n = recdoc_playlist(d, 0);
            assert_eq!(n as usize, SEG_BYTES);
            assert!(validate(&bytes(d, n)));
            assert_eq!(recdoc_playlist(d, 5), 0);
            let n = recdoc_view(d, -1.0, 120.0);
            assert!(n as usize > VIEW_HEAD);
            assert_eq!(nums(d, n)[12], 1.0);
            assert_eq!(
                recdoc_master_set(d, P_LEVEL, 3.0, PHASE_END),
                FX_PARAM | FX_REPAINT | FX_COMMIT
            );
            assert_eq!(recdoc_res(d, 1), 3.0);
            recdoc_track_set(d, 0, 0, -6.0, PHASE_END);
            let name = b"Bass";
            let k = put(d, name);
            assert_eq!(recdoc_track_name(d, 0, k), 4);

            let n = recdoc_save(d);
            let saved = bytes(d, n);
            let k = recdoc_summary_out(d, src);
            assert_eq!(k as usize, SUM_VALUES * 2);
            let sums = bytes(d, k);

            let e = recdoc_create(44_100.0);
            recdoc_size(e, 1_000.0, 400.0, 0);
            let n = put(e, &saved);
            let fx = recdoc_load(e, n);
            assert_eq!(fx & (FX_COMMIT | FX_PARAM), FX_COMMIT | FX_PARAM);
            assert_eq!(recdoc_res(e, 2), -1.0);
            assert_eq!(layout(e), layout(d));
            assert_eq!(recdoc_dirty_tracks(e) & 1, 1);
            assert_eq!(recdoc_sources(e), 1);
            assert_eq!(nums(e, 4), vec![src as f64, 2.0, 1.0, 10_000.0]);
            assert_eq!(recdoc_master_get(e, P_LEVEL), 3.0);
            assert_eq!(recdoc_track_get(e, 0, 0), -6.0);
            let k = recdoc_track_name(e, 0, 0);
            assert_eq!(bytes(e, k), b"Bass".to_vec());

            let flags = |doc: *mut RecDoc| {
                let n = recdoc_view(doc, -1.0, 120.0);
                nums(doc, n)[VIEW_HEAD + nums(doc, n)[9] as usize * 2 + nums(doc, n)[10] as usize * 4 + 4 + 4] as u32
            };
            assert_eq!(flags(e) & CLIP_LOADING, CLIP_LOADING);
            let k = put(e, &sums);
            assert_eq!(recdoc_summary_in(e, src, k), FX_REPAINT);
            assert_eq!(flags(e) & CLIP_LOADING, 0);
            let k = recdoc_summary_out(e, src);
            assert_eq!(bytes(e, k), sums);

            let n = put(e, &saved[..saved.len() - 3]);
            assert_eq!(recdoc_load(e, n), 0);
            let mut bad = saved.clone();
            bad[4] = 9;
            let n = put(e, &bad);
            assert_eq!(recdoc_load(e, n), 0);
            assert_eq!(layout(e), layout(d));
            assert_eq!(CLIP_REC, 11);
            recdoc_destroy(d);
            recdoc_destroy(e);
        }
    }

    #[test]
    fn a_song_job_carries_playlists_track_settings_and_the_master() {
        unsafe {
            let d = recdoc_create(48_000.0);
            import(d, 10_000, 0, 1_000.0);
            import(d, 5_000, 1, 0.0);
            recdoc_track_set(d, 1, 2, 1.0, PHASE_END);
            let n = recdoc_job(d, JOB_SONG, 0.0, 0.0);
            let b = bytes(d, n);
            let mut r = Rd { b: &b, at: 0 };
            assert_eq!((r.u32(), r.u32()), (Some(JOB_VERSION), Some(JOB_SONG)));
            assert_eq!((r.f64(), r.f64(), r.f64()), (Some(48_000.0), Some(0.0), Some(11_000.0)));
            assert_eq!((r.u32(), r.u32(), r.u32()), (Some(JOB_MASTER), Some(0), Some(2)));
            for (ti, start, len, flags) in [(0u32, 1_000i64, 10_000i64, 0u32), (1, 0, 5_000, 1)] {
                assert_eq!(r.u32(), Some(ti));
                assert_eq!(
                    (r.f32(), r.f32(), r.u32(), r.u32()),
                    (Some(0.0), Some(0.0), Some(flags), Some(1))
                );
                let s = Segment::read(r.take(SEG_BYTES).unwrap());
                assert_eq!((s.start, s.len, s.gain), (start, len, 1.0));
            }
            assert_eq!(r.u32(), Some(MASTER_PARAM_COUNT as u32));
            r.take(4 * MASTER_PARAM_COUNT).unwrap();
            assert_eq!(r.at, b.len());
            assert_eq!(recdoc_job(d, JOB_LOOP, 0.0, 0.0), 0);

            recdoc_cmd(d, 11, -6.0, 0.0);
            let n = recdoc_job(d, JOB_PEAK, 0.0, 0.0);
            let b = bytes(d, n);
            let mut r = Rd { b: &b, at: 0 };
            assert_eq!((r.u32(), r.u32()), (Some(JOB_VERSION), Some(JOB_PEAK)));
            r.take(24).unwrap();
            assert_eq!((r.u32(), r.u32(), r.u32()), (Some(JOB_RAW), Some(0), Some(1)));
            assert_eq!(r.u32(), Some(1));
            r.take(16).unwrap();
            let s = Segment::read(r.take(SEG_BYTES).unwrap());
            assert_eq!((s.len, s.gain, s.fade_in), (5_000, 1.0, 0));
            recdoc_destroy(d);
        }
    }

    #[test]
    fn pointer_calls_drive_the_editor_and_undo_takes_the_edit_back() {
        unsafe {
            let d = recdoc_create(48_000.0);
            recdoc_size(d, 1_000.0, 400.0, 0);
            import(d, 10_000, 0, 0.0);
            assert_eq!(recdoc_tool(d, 1), 1);
            assert_eq!(recdoc_tool(d, -1), 1);
            assert_eq!(recdoc_snap(d, 0), 0);
            {
                let doc = &mut *d;
                doc.screen.view.fpp = 100.0;
            }
            assert_eq!(recdoc_down(d, 1, 200.0, 90.0, 0), FX_HOLD);
            recdoc_move(d, 1, 250.0, 90.0);
            recdoc_move(d, 1, 300.0, 90.0);
            assert_eq!(recdoc_up(d, 1, 300.0, 90.0, 1) & FX_COMMIT, FX_COMMIT);
            assert_eq!(layout(d)[0].2, 10_000);
            assert_eq!(recdoc_depth(d, 0), 2);
            assert_eq!(recdoc_cmd(d, CMD_UNDO, 0.0, 0.0) & FX_COMMIT, FX_COMMIT);
            assert_eq!(layout(d)[0].2, 0);
            assert_eq!(recdoc_depth(d, 1), 1);

            let n = recdoc_snaps(d);
            assert_eq!(bytes(d, n), b"Snap off\nBar\n1/2\n1/4\n1/8\n1/16".to_vec());
            assert!(recdoc_status(d) > 0);
            let n = recdoc_master_curve(d, 16);
            assert_eq!(n, 16);
            assert!(nums(d, n).iter().all(|db| db.abs() < 0.01));
            let tele: Vec<u8> = [-3.0f32; 20].iter().flat_map(|x| x.to_le_bytes()).collect();
            put(d, &tele);
            let n = recdoc_view(d, 0.0, 120.0);
            assert_eq!(nums(d, n)[16], 3.0);
            recdoc_destroy(d);
        }
    }
}
