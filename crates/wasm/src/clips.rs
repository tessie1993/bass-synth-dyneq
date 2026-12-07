//! Clip sequencer, arp and clip banks, keyboard timing and MIDI file exports.
//! `SeqHost` is a main-thread object: bank state, MIDI parsing and pure helpers. Its `nums` (f64) and
//! `bytes` buffers carry lists and files; `res` holds extra results of the last call.

use crate::WasmHost;
use bass_synth_dsp::clip::{ClipNote, CLIP_MAX_SIXTEENTHS, CLIP_NOTES};
use bass_synth_dsp::factory_clips::{self, CLIP_BANKS};
use bass_synth_dsp::keyboard::TapTempo;
use bass_synth_dsp::miditools::{self, SCALE_COUNT, SCALE_NAMES};
use bass_synth_dsp::seqapply::SlotWriter;
use bass_synth_dsp::seqbank::{self, SeqBanks, SlotNote, KIND_ARP, KIND_CLIP, SLOTS};
use bass_synth_dsp::session::clips::{AudioClip, WarpMarker};
use bass_synth_formats::midi;

const DAW_PPQN: u32 = 960;
const SLOT_TICKS: u32 = 8;
const DAW_PER_SLOT_TICK: f64 = 120.0;
const EXPORT_PPQ: u16 = 96;

pub struct SeqHost {
    banks: SeqBanks,
    tap: TapTempo,
    warp: AudioClip,
    lib: Vec<usize>,
    bytes: Vec<u8>,
    nums: Vec<f64>,
    res: [f64; 4],
    writer: SlotWriter,
}

fn kind(k: u32) -> usize {
    if k == 0 {
        KIND_ARP
    } else {
        KIND_CLIP
    }
}

impl SeqHost {
    fn put_text(&mut self, s: &str) -> u32 {
        self.bytes.clear();
        self.bytes.extend_from_slice(s.as_bytes());
        self.bytes.len() as u32
    }
    fn text_in(&self, len: u32) -> String {
        String::from_utf8_lossy(&self.bytes[..(len as usize).min(self.bytes.len())]).into_owned()
    }
    fn put_nums(&mut self, v: impl IntoIterator<Item = f64>) -> u32 {
        self.nums.clear();
        self.nums.extend(v);
        self.nums.len() as u32
    }
    fn notes_in(&self, n: u32) -> Vec<SlotNote> {
        self.nums
            .chunks_exact(5)
            .take(n as usize)
            .map(|q| {
                SlotNote::new(
                    q[0].round() as i32,
                    q[1].round() as i32,
                    q[2] as i32,
                    q[3].round() as i32,
                    q[4] >= 0.5,
                )
            })
            .collect()
    }
    fn put_notes(&mut self, notes: &[SlotNote]) -> u32 {
        let v: Vec<f64> = notes
            .iter()
            .flat_map(|n| [n.s as f64, n.l as f64, n.p as f64, n.v as f64, n.m as u8 as f64])
            .collect();
        self.put_nums(v) / 5
    }
}

#[no_mangle]
pub extern "C" fn seq_host_create() -> *mut SeqHost {
    let lib = (0..CLIP_BANKS.len()).flat_map(library_bank).collect();
    Box::into_raw(Box::new(SeqHost {
        banks: SeqBanks::default(),
        tap: TapTempo::default(),
        warp: AudioClip::new(-1),
        lib,
        bytes: Vec::new(),
        nums: Vec::new(),
        res: [0.0; 4],
        writer: SlotWriter::default(),
    }))
}

fn library_bank(b: usize) -> Vec<usize> {
    (0..factory_clips::CLIP_COUNT)
        .filter(|&i| {
            factory_clips::factory_clip(i).is_some_and(|c| {
                c.bank == CLIP_BANKS[b] && c.len16 <= CLIP_MAX_SIXTEENTHS && c.notes.len() <= CLIP_NOTES
            })
        })
        .take(SLOTS)
        .collect()
}

#[no_mangle]
pub unsafe extern "C" fn seq_host_destroy(h: *mut SeqHost) {
    if !h.is_null() {
        drop(Box::from_raw(h));
    }
}

#[no_mangle]
pub unsafe extern "C" fn seq_bytes_reserve(h: *mut SeqHost, n: u32) -> *mut u8 {
    let h = &mut *h;
    h.bytes.clear();
    h.bytes.resize(n as usize, 0);
    h.bytes.as_mut_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn seq_bytes_ptr(h: *mut SeqHost) -> *const u8 {
    (*h).bytes.as_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn seq_nums_reserve(h: *mut SeqHost, n: u32) -> *mut f64 {
    let h = &mut *h;
    h.nums.clear();
    h.nums.resize(n as usize, 0.0);
    h.nums.as_mut_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn seq_nums_ptr(h: *mut SeqHost) -> *const f64 {
    (*h).nums.as_ptr()
}

/// Extra result `i` of the last call that documents one.
#[no_mangle]
pub unsafe extern "C" fn seq_result(h: *mut SeqHost, i: u32) -> f64 {
    (*h).res.get(i as usize).copied().unwrap_or(0.0)
}

// ---- MIDI files ----

fn midi_error(e: midi::Error) -> i32 {
    match e {
        midi::Error::NotMidi => -1,
        midi::Error::Timecode => -2,
    }
}

/// Parses the `len` file bytes into DAW notes: nums [start, len, pitch, vel 0..1] in ticks at 960 PPQN.
/// res: [length rounded up to whole bars (at least one), bpm or 0]. Returns the count, -1 not MIDI, -2 SMPTE time.
#[no_mangle]
pub unsafe extern "C" fn midi_parse_daw(h: *mut SeqHost, len: u32) -> i32 {
    let h = &mut *h;
    let song = match midi::parse(&h.bytes[..(len as usize).min(h.bytes.len())], DAW_PPQN) {
        Ok(s) => s,
        Err(e) => return midi_error(e),
    };
    let bar = DAW_PPQN as u64 * 4;
    h.res = [
        (song.end().div_ceil(bar).max(1) * bar) as f64,
        song.bpm.unwrap_or(0.0) as f64,
        0.0,
        0.0,
    ];
    let v: Vec<f64> = song
        .notes
        .iter()
        .flat_map(|n| [n.start as f64, n.len as f64, n.pitch as f64, n.vel as f64 / 127.0])
        .collect();
    (h.put_nums(v) / 4) as i32
}

/// Notes of a file fitted to a clip slot: 1/32 ticks from the bar of the first note, at most 4 bars
/// and 60 notes. Returns (notes, length in 16ths, notes left out).
pub fn fit_to_slot(song: &midi::Song) -> (Vec<SlotNote>, u8, u32) {
    let first = song.notes.first().map_or(0, |n| n.start / 32 * 32);
    let mut out = Vec::new();
    let mut dropped = 0;
    for n in &song.notes {
        let s = n.start - first;
        if s > 127 || out.len() >= CLIP_NOTES {
            dropped += 1;
            continue;
        }
        let vel = ((n.vel as f32 / 127.0 * 16.0).round() as i32 - 1).clamp(0, 15);
        out.push(SlotNote::new(
            s as i32,
            n.len.min(64) as i32,
            n.pitch as i32,
            vel,
            false,
        ));
    }
    let end = out.iter().map(|n| n.s as u32 + n.l as u32).max().unwrap_or(0);
    let len16 = (end.div_ceil(32) * 16).clamp(16, CLIP_MAX_SIXTEENTHS as u32) as u8;
    (out, len16, dropped)
}

/// Imports the `len` file bytes into the active clip slot, named by the `name_len` bytes after them.
/// res: [length in 16ths, bpm or 0, notes left out]. Returns the note count, -1 / -2 as `midi_parse_daw`, -3 no notes.
#[no_mangle]
pub unsafe extern "C" fn seq_clip_import_midi(h: *mut SeqHost, len: u32, name_len: u32) -> i32 {
    let h = &mut *h;
    let end = (len as usize).min(h.bytes.len());
    let name_end = (end + name_len as usize).min(h.bytes.len());
    let name = String::from_utf8_lossy(&h.bytes[end..name_end]).into_owned();
    let song = match midi::parse(&h.bytes[..end], SLOT_TICKS) {
        Ok(s) => s,
        Err(e) => return midi_error(e),
    };
    if song.notes.is_empty() {
        return -3;
    }
    let (notes, len16, dropped) = fit_to_slot(&song);
    let name = name.trim_end_matches(".midi").trim_end_matches(".mid");
    h.banks
        .import(if name.is_empty() { "Imported" } else { name }, &notes, len16);
    h.res = [len16 as f64, song.bpm.unwrap_or(0.0) as f64, dropped as f64, 0.0];
    notes.len() as i32
}

/// Writes the active clip slot (unmuted notes inside its length) as a format 0 file into `bytes`;
/// returns the byte count, 0 for an empty clip. res[0] = notes written.
#[no_mangle]
pub unsafe extern "C" fn seq_clip_export_midi(h: *mut SeqHost, bpm: f32) -> u32 {
    let h = &mut *h;
    let notes = slot_midi_notes(h.banks.active_clip());
    if notes.is_empty() {
        return 0;
    }
    let len_t = h.banks.active_clip().length16() as u64 * 2;
    let k = EXPORT_PPQ as u64 / SLOT_TICKS as u64;
    h.res[0] = notes.len() as f64;
    let scaled: Vec<midi::Note> = notes
        .iter()
        .map(|n| midi::Note {
            start: n.start * k,
            len: n.len * k,
            ..*n
        })
        .collect();
    h.bytes = midi::write(&scaled, EXPORT_PPQ, bpm, len_t * k);
    h.bytes.len() as u32
}

fn slot_midi_notes(c: &seqbank::ClipSlot) -> Vec<midi::Note> {
    let len_t = c.length16() as u64 * 2;
    c.notes
        .iter()
        .filter(|n| !n.m && (n.s as u64) < len_t)
        .map(|n| midi::Note {
            start: n.s as u64,
            len: (n.l as u64).min(len_t - n.s as u64),
            pitch: n.p,
            vel: (((n.v as f32 + 1.0) / 16.0 * 127.0).round() as u8).max(1),
        })
        .collect()
}

/// The synth's clip from nums [length in 16ths, 60 clip note parameter values] as DAW notes:
/// nums [start, len, pitch, vel 0..1] in 960 PPQN ticks; res[0] = length.
#[no_mangle]
pub unsafe extern "C" fn clip_slot_ticks(h: *mut SeqHost, n: u32) -> u32 {
    let h = &mut *h;
    let vals: Vec<f64> = h.nums.iter().take(n as usize).copied().collect();
    let len16 = vals
        .first()
        .copied()
        .unwrap_or(16.0)
        .clamp(1.0, CLIP_MAX_SIXTEENTHS as f64);
    let mut notes: Vec<ClipNote> = vals
        .iter()
        .skip(1)
        .map(|&v| ClipNote::unpack(v as f32))
        .filter(|n| n.len > 0)
        .collect();
    notes.sort_by_key(|n| (n.start, n.pitch));
    h.res[0] = len16.round() * 2.0 * DAW_PER_SLOT_TICK;
    let v: Vec<f64> = notes
        .iter()
        .flat_map(|n| {
            [
                n.start as f64 * DAW_PER_SLOT_TICK,
                n.len as f64 * DAW_PER_SLOT_TICK,
                n.pitch as f64,
                n.velocity() as f64,
            ]
        })
        .collect();
    h.put_nums(v) / 4
}

// ---- scales ----

#[no_mangle]
pub extern "C" fn scale_count() -> u32 {
    SCALE_COUNT as u32
}

#[no_mangle]
pub unsafe extern "C" fn scale_name(h: *mut SeqHost, i: u32) -> u32 {
    (*h).put_text(SCALE_NAMES.get(i as usize).copied().unwrap_or(""))
}

/// Pitch classes of the scale above its key as bits 0..=11.
#[no_mangle]
pub extern "C" fn scale_mask(i: u32) -> u32 {
    miditools::scale_mask(i as usize) as u32
}

#[no_mangle]
pub extern "C" fn scale_conform(pitch: u32, key: u32, scale: u32) -> u32 {
    miditools::conform(pitch.min(127) as i32, (key % 12) as i32, scale as usize) as u32
}

// ---- keyboard ----

/// One TAP TEMPO press at `now_ms`; returns the tempo, or 0 until there are two taps.
#[no_mangle]
pub unsafe extern "C" fn kb_tap(h: *mut SeqHost, now_ms: f64) -> f32 {
    (*h).tap.tap(now_ms).unwrap_or(0.0)
}

/// Plays `note` on `track` (0 = synth) for `seconds`; the engine releases it.
#[no_mangle]
pub unsafe extern "C" fn session_audition(ptr: *mut WasmHost, track: u32, note: u32, vel: f32, seconds: f32) -> u32 {
    let e = &mut (*ptr).engine;
    let samples = (seconds.clamp(0.0, 30.0) * e.sample_rate) as u32;
    let v = if vel.is_finite() { vel } else { 0.8 };
    e.audition(track, (note & 0x7F) as u8, v, samples) as u32
}

// ---- warp marker mapping for the audio clip editor ----

/// Markers from nums [frame, beat]*n; returns how many were kept.
#[no_mangle]
pub unsafe extern "C" fn warp_markers_set(h: *mut SeqHost, n: u32) -> u32 {
    let h = &mut *h;
    h.warp.markers = h
        .nums
        .chunks_exact(2)
        .take(n as usize)
        .map(|q| WarpMarker {
            sample: q[0],
            beat: q[1],
        })
        .collect();
    h.warp.markers.len() as u32
}

#[no_mangle]
pub unsafe extern "C" fn warp_beat_to_src(h: *mut SeqHost, beat: f64) -> f64 {
    let w = &(*h).warp;
    if w.markers.len() < 2 {
        return 0.0;
    }
    w.beat_to_src(beat)
}

#[no_mangle]
pub unsafe extern "C" fn warp_src_to_beat(h: *mut SeqHost, frame: f64) -> f64 {
    let w = &(*h).warp;
    if w.markers.len() < 2 {
        return 0.0;
    }
    w.src_to_beat(frame)
}

// ---- arp and clip banks ----

#[no_mangle]
pub extern "C" fn seq_bank_count(_h: *mut SeqHost, k: u32) -> u32 {
    seqbank::factory_bank_names(kind(k)).len() as u32
}

/// Factory bank name (src 0) or user bank name (src 1).
#[no_mangle]
pub unsafe extern "C" fn seq_bank_name(h: *mut SeqHost, k: u32, src: u32, i: u32) -> u32 {
    let h = &mut *h;
    let name = if src == 0 {
        seqbank::factory_bank_names(kind(k))
            .get(i as usize)
            .copied()
            .unwrap_or("")
            .to_string()
    } else {
        h.banks
            .user_bank_names(kind(k))
            .get(i as usize)
            .copied()
            .unwrap_or("")
            .to_string()
    };
    h.put_text(&name)
}

#[no_mangle]
pub unsafe extern "C" fn seq_user_bank_count(h: *mut SeqHost, k: u32) -> u32 {
    (*h).banks.user_bank_names(kind(k)).len() as u32
}

/// Name of the loaded bank.
#[no_mangle]
pub unsafe extern "C" fn seq_bank_title(h: *mut SeqHost, k: u32) -> u32 {
    let h = &mut *h;
    let name = if kind(k) == KIND_ARP {
        h.banks.arp.name.clone()
    } else {
        h.banks.clip.name.clone()
    };
    h.put_text(&name)
}

/// src 0 factory bank `i`, 1 user bank `i`, 2 Init.
#[no_mangle]
pub unsafe extern "C" fn seq_bank_load(h: *mut SeqHost, k: u32, src: u32, i: u32) -> u32 {
    let b = &mut (*h).banks;
    match src {
        0 => b.load_factory(kind(k), i as usize) as u32,
        1 => b.load_user(kind(k), i as usize) as u32,
        _ => {
            b.init_bank(kind(k));
            1
        }
    }
}

/// Saves the bank as a user bank named by the first `name_len` bytes.
#[no_mangle]
pub unsafe extern "C" fn seq_bank_save(h: *mut SeqHost, k: u32, name_len: u32) -> u32 {
    let h = &mut *h;
    let name = h.text_in(name_len);
    h.banks.save_user(kind(k), &name) as u32
}

#[no_mangle]
pub unsafe extern "C" fn seq_bank_delete(h: *mut SeqHost, k: u32) -> u32 {
    (*h).banks.delete_user(kind(k)) as u32
}

/// 0 modified, 1 active slot, 2 EDIT ALL, 3 clipboard full, 4 clip KEY, 5 clip SCALE, 6 undo steps,
/// 7 redo steps, 8 preview slot.
#[no_mangle]
pub unsafe extern "C" fn seq_state(h: *mut SeqHost, k: u32, field: u32) -> f64 {
    let b = &(*h).banks;
    let bank = |a: f64, c: f64| if kind(k) == KIND_ARP { a } else { c };
    let (u, r) = b.hist.depth();
    match field {
        0 => bank(b.arp.modified as u8 as f64, b.clip.modified as u8 as f64),
        1 => bank(b.arp.active as f64, b.clip.active as f64),
        2 => bank(b.arp.edit_all as u8 as f64, b.clip.edit_all as u8 as f64),
        3 => b.has_clipboard(kind(k)) as u8 as f64,
        4 => b.clip_key as f64,
        5 => b.clip_scale as f64,
        6 => u as f64,
        7 => r as f64,
        8 => b.preview as f64,
        _ => 0.0,
    }
}

/// Sets field 2 EDIT ALL, 4 clip KEY, 5 clip SCALE or 8 preview slot (see `seq_state`).
#[no_mangle]
pub unsafe extern "C" fn seq_set_state(h: *mut SeqHost, k: u32, field: u32, v: f64) -> u32 {
    let b = &mut (*h).banks;
    let n = v.max(0.0).round() as usize;
    match field {
        2 if kind(k) == KIND_ARP => b.arp.edit_all = v >= 0.5,
        2 => b.clip.edit_all = v >= 0.5,
        4 => b.clip_key = (n % 12) as u8,
        5 => b.clip_scale = n.min(SCALE_COUNT - 1) as u8,
        8 => b.preview = n.min(SLOTS - 1),
        _ => return 0,
    }
    1
}

#[no_mangle]
pub unsafe extern "C" fn seq_select(h: *mut SeqHost, k: u32, slot: u32) -> u32 {
    (*h).banks.select(kind(k), slot as usize) as u32
}

/// Slot name; for clips `field` 1 gives the genre.
#[no_mangle]
pub unsafe extern "C" fn seq_slot_text(h: *mut SeqHost, k: u32, slot: u32, field: u32) -> u32 {
    let h = &mut *h;
    let i = (slot as usize).min(SLOTS - 1);
    let t = if kind(k) == KIND_ARP {
        h.banks.arp.slots[i].name.clone()
    } else if field == 1 {
        h.banks.clip.slots[i].genre.clone()
    } else {
        h.banks.clip.slots[i].name.clone()
    };
    h.put_text(&t)
}

/// A parameter value held by a slot; for clips id 0 is the written tempo.
#[no_mangle]
pub unsafe extern "C" fn seq_slot_value(h: *mut SeqHost, k: u32, slot: u32, id: u32) -> f64 {
    let b = &(*h).banks;
    let i = (slot as usize).min(SLOTS - 1);
    if kind(k) == KIND_ARP {
        let at = seqbank::ARP_IDS.iter().position(|&x| x == id);
        return at.map_or(0.0, |a| b.arp.slots[i].vals[a] as f64);
    }
    let c = &b.clip.slots[i];
    if id == 0 {
        return c.bpm as f64;
    }
    seqbank::CLIP_SET_IDS
        .iter()
        .position(|&x| x == id)
        .map_or(0.0, |a| c.set[a] as f64)
}

/// Notes of clip slot `slot` as nums [start, len, pitch, vel 0..15, muted] in 1/32 ticks.
#[no_mangle]
pub unsafe extern "C" fn seq_slot_notes(h: *mut SeqHost, slot: u32) -> u32 {
    let h = &mut *h;
    let notes = h.banks.clip.slots[(slot as usize).min(SLOTS - 1)].notes.clone();
    h.put_notes(&notes)
}

/// op 0 rename (to the first `name_len` bytes), 1 copy, 2 paste, 3 erase, 4 save as user clip, 5 delete user clip.
#[no_mangle]
pub unsafe extern "C" fn seq_slot_op(h: *mut SeqHost, k: u32, op: u32, name_len: u32) -> u32 {
    let h = &mut *h;
    let name = h.text_in(name_len);
    let b = &mut h.banks;
    match op {
        0 => b.rename(kind(k), &name),
        1 => b.copy(kind(k)),
        2 => return b.paste(kind(k)) as u32,
        3 => b.erase(kind(k)),
        4 => return b.save_user_clip(&name) as u32,
        5 => return b.delete_user_clip() as u32,
        _ => return 0,
    }
    1
}

/// Loads the active slot into the engine `ptr`; returns how many parameters changed.
#[no_mangle]
pub unsafe extern "C" fn seq_apply_slot(h: *mut SeqHost, ptr: *mut WasmHost, k: u32) -> u32 {
    let h = &mut *h;
    h.writer.apply_slot(&h.banks, kind(k), &mut (*ptr).engine) as u32
}

/// The engine announced a parameter change. An arp or clip setting is stored in the active slot or all
/// slots (EDIT ALL). Returns 1 for an arp setting, 2 for a clip setting, 3 for a clip note parameter
/// (`seq_pull` takes the notes over), 0 for other ids and for values `seq_apply_slot` /
/// `seq_apply_notes` wrote themselves.
#[no_mangle]
pub unsafe extern "C" fn seq_edit(h: *mut SeqHost, id: u32, v: f32) -> u32 {
    let h = &mut *h;
    h.writer.param_changed(&mut h.banks, id, v)
}

/// The parameter ids `seq_pull` reads, into nums; returns the count.
#[no_mangle]
pub unsafe extern "C" fn seq_pull_ids(h: *mut SeqHost) -> u32 {
    (*h).put_nums(SeqBanks::pull_ids().map(|id| id as f64))
}

/// Takes over slot values from nums [value]*n in `seq_pull_ids` order (after undo, presets, MIDI);
/// returns 1 when anything changed.
#[no_mangle]
pub unsafe extern "C" fn seq_pull(h: *mut SeqHost, n: u32) -> u32 {
    let h = &mut *h;
    if (n as usize) < SeqBanks::pull_ids().count() || h.nums.len() < n as usize {
        return 0;
    }
    let vals: Vec<(u32, f32)> = SeqBanks::pull_ids()
        .zip(h.nums.iter().take(n as usize))
        .map(|(id, &v)| (id, v as f32))
        .collect();
    h.writer.forget();
    h.banks.pull(|id| vals.iter().find(|p| p.0 == id).map_or(0.0, |p| p.1)) as u32
}

// ---- clip notes of the active slot ----

/// Notes from nums [start, len, pitch, vel, muted]*n while an edit is in progress; writes the 60 clip note
/// parameter values to nums.
#[no_mangle]
pub unsafe extern "C" fn seq_notes_live(h: *mut SeqHost, n: u32) -> u32 {
    let h = &mut *h;
    let notes = h.notes_in(n);
    h.banks.live_notes(&notes);
    seq_clip_packed(h)
}

/// The 60 clip note parameter values of the active slot, in nums.
#[no_mangle]
pub unsafe extern "C" fn seq_clip_packed(h: *mut SeqHost) -> u32 {
    let h = &mut *h;
    let p = h.banks.active_clip().packed();
    h.put_nums(p.iter().map(|&x| x as f64))
}

/// Ends an edit as one undo step; returns 1 when the notes changed.
#[no_mangle]
pub unsafe extern "C" fn seq_notes_commit(h: *mut SeqHost) -> u32 {
    (*h).banks.commit() as u32
}

/// 0 revert to the last committed notes, 1 undo, 2 redo. Returns 1 when the notes changed; the slot's
/// notes are then in nums (as `seq_slot_notes`) and res[0] is their count.
#[no_mangle]
pub unsafe extern "C" fn seq_notes_step(h: *mut SeqHost, op: u32) -> u32 {
    let h = &mut *h;
    let ok = match op {
        0 => {
            h.banks.revert();
            true
        }
        1 => h.banks.step_history(false),
        _ => h.banks.step_history(true),
    };
    let notes = h.banks.active_clip().notes.clone();
    h.res[0] = h.put_notes(&notes) as f64;
    ok as u32
}

/// The last committed notes (the input of a MIDI tool preview) into nums.
#[no_mangle]
pub unsafe extern "C" fn seq_notes_base(h: *mut SeqHost) -> u32 {
    let h = &mut *h;
    let notes = h.banks.hist.base.clone();
    h.put_notes(&notes)
}

// ---- clip library (factory bank clips, then user clips) ----

#[no_mangle]
pub unsafe extern "C" fn seq_clip_lib_count(h: *mut SeqHost) -> u32 {
    let h = &*h;
    (h.lib.len() + h.banks.user_clips.len()) as u32
}

/// "group\nlabel" of library entry `i`.
#[no_mangle]
pub unsafe extern "C" fn seq_clip_lib_entry(h: *mut SeqHost, i: u32) -> u32 {
    let h = &mut *h;
    let i = i as usize;
    let text = match h.lib.get(i).and_then(|&f| factory_clips::factory_clip(f)) {
        Some(c) => format!("{}\n{} — {}", c.bank, c.category, c.name),
        None => h
            .banks
            .user_clips
            .get(i - h.lib.len().min(i))
            .map_or(String::new(), |c| format!("User\n{}", c.name)),
    };
    h.put_text(&text)
}

/// Loads library entry `i` into the active clip slot; res[0] = its tempo.
#[no_mangle]
pub unsafe extern "C" fn seq_clip_lib_load(h: *mut SeqHost, i: u32) -> u32 {
    let h = &mut *h;
    let i = i as usize;
    let idx = match h.lib.get(i) {
        Some(&f) => f,
        None => factory_clips::CLIP_COUNT + (i - h.lib.len()),
    };
    let ok = h.banks.load_library_clip(idx);
    if ok && i < h.lib.len() {
        if let Some((key, scale)) = seqbank::factory_clip_key(idx) {
            h.banks.clip_key = key;
            h.banks.clip_scale = scale;
        }
    }
    h.res[0] = h.banks.active_clip().bpm as f64;
    ok as u32
}

// ---- storage ----

/// The banks as a blob in `bytes`; returns its length.
#[no_mangle]
pub unsafe extern "C" fn seq_blob_save(h: *mut SeqHost) -> u32 {
    let h = &mut *h;
    h.bytes = h.banks.to_blob();
    h.bytes.len() as u32
}

/// Restores the banks from the first `len` bytes; returns 0 (and keeps the banks) for a bad blob.
#[no_mangle]
pub unsafe extern "C" fn seq_blob_load(h: *mut SeqHost, len: u32) -> u32 {
    let h = &mut *h;
    match SeqBanks::from_blob(&h.bytes[..(len as usize).min(h.bytes.len())]) {
        Some(b) => {
            h.banks = b;
            1
        }
        None => 0,
    }
}

/// Notes from nums [start, len, pitch, vel, muted]*n while an edit is in progress: into the active clip
/// slot and its note parameters on the engine `ptr`. Returns how many parameters changed.
#[no_mangle]
pub unsafe extern "C" fn seq_apply_notes(h: *mut SeqHost, ptr: *mut WasmHost, n: u32) -> u32 {
    let h = &mut *h;
    let notes = h.notes_in(n);
    h.writer.apply_notes(&mut h.banks, &notes, &mut (*ptr).engine) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hr<'a>(h: *mut SeqHost) -> &'a mut SeqHost {
        unsafe { &mut *h }
    }

    unsafe fn put(h: *mut SeqHost, b: &[u8]) {
        let p = seq_bytes_reserve(h, b.len() as u32);
        core::ptr::copy_nonoverlapping(b.as_ptr(), p, b.len());
    }

    #[test]
    fn slot_midi_round_trip_and_daw_parse() {
        unsafe {
            let h = seq_host_create();
            seq_bank_load(h, 1, 2, 0);
            let notes = [
                SlotNote::new(4, 6, 36, 15, false),
                SlotNote::new(8, 2, 43, 7, false),
                SlotNote::new(12, 2, 50, 7, true),
            ];
            hr(h).banks.import("x", &notes, 16);
            let n = seq_clip_export_midi(h, 128.0);
            assert!(n > 20);
            let file = hr(h).bytes.clone();
            assert_eq!(midi_parse_daw(h, n), 2);
            assert_eq!(&hr(h).nums[..4], &[480.0, 720.0, 36.0, 127.0 / 127.0]);
            assert_eq!(seq_result(h, 0), 3840.0);
            assert!((seq_result(h, 1) - 128.0).abs() < 0.01);
            seq_select(h, 1, 3);
            let mut with_name = file.clone();
            with_name.extend_from_slice(b"Groove.mid");
            put(h, &with_name);
            assert_eq!(seq_clip_import_midi(h, file.len() as u32, 10), 2);
            let c = hr(h).banks.active_clip().clone();
            assert_eq!(c.name, "Groove");
            assert_eq!((c.notes[0].s, c.notes[0].l, c.notes[0].p, c.notes[0].v), (4, 6, 36, 15));
            assert_eq!(c.notes[1].v, 7);
            assert_eq!(seq_result(h, 0), 16.0);
            put(h, b"not a midi file");
            assert_eq!(seq_clip_import_midi(h, 15, 0), -1);
            seq_host_destroy(h);
        }
    }

    #[test]
    fn fit_to_slot_starts_at_the_first_bar_and_caps_length() {
        let song = midi::Song {
            notes: (0..70u64)
                .map(|k| midi::Note {
                    start: 64 + k * 2,
                    len: 90,
                    pitch: 40,
                    vel: 64,
                })
                .collect(),
            bpm: None,
        };
        let (notes, len16, dropped) = fit_to_slot(&song);
        assert_eq!(notes[0].s, 0);
        assert_eq!(notes[0].l, 64);
        assert_eq!(notes.len(), 60);
        assert_eq!(dropped, 10);
        assert_eq!(len16, 64);
        assert_eq!(notes[0].v, 7);
    }

    #[test]
    fn warp_mapping_matches_the_clip_segments() {
        unsafe {
            let h = seq_host_create();
            let p = seq_nums_reserve(h, 6);
            for (k, v) in [0.0, 0.0, 48_000.0, 4.0, 72_000.0, 8.0].iter().enumerate() {
                *p.add(k) = *v;
            }
            assert_eq!(warp_markers_set(h, 3), 3);
            assert_eq!(warp_beat_to_src(h, 2.0), 24_000.0);
            assert_eq!(warp_beat_to_src(h, 6.0), 60_000.0);
            assert_eq!(warp_beat_to_src(h, 10.0), 84_000.0);
            assert_eq!(warp_src_to_beat(h, 60_000.0), 6.0);
            seq_host_destroy(h);
        }
    }

    #[test]
    fn notes_live_commit_and_undo_through_the_exports() {
        unsafe {
            let h = seq_host_create();
            seq_bank_load(h, 1, 2, 0);
            let p = seq_nums_reserve(h, 5);
            for (k, v) in [2.0, 4.0, 40.0, 15.0, 0.0].iter().enumerate() {
                *p.add(k) = *v;
            }
            assert_eq!(seq_notes_live(h, 1), 60);
            assert_eq!(ClipNote::unpack(hr(h).nums[0] as f32).pitch, 40);
            assert_eq!(seq_notes_commit(h), 1);
            assert_eq!(seq_state(h, 1, 6), 1.0);
            assert_eq!(seq_notes_step(h, 1), 1);
            assert_eq!(seq_result(h, 0), 0.0);
            assert_eq!(seq_notes_step(h, 2), 1);
            assert_eq!(seq_result(h, 0), 1.0);
            let len = seq_blob_save(h);
            seq_bank_load(h, 1, 0, 2);
            assert_eq!(seq_blob_load(h, len), 1);
            assert_eq!(hr(h).banks.active_clip().notes.len(), 1);
            assert_eq!(seq_blob_load(h, 3), 0);
            seq_host_destroy(h);
        }
    }

    #[test]
    fn pull_edit_and_slot_ticks_work_from_parameter_values() {
        unsafe {
            let h = seq_host_create();
            assert_eq!(seq_bank_count(h, 0), 8);
            seq_bank_load(h, 1, 2, 0);
            let n = seq_pull_ids(h) as usize;
            let ids: Vec<u32> = hr(h).nums.iter().map(|&x| x as u32).collect();
            assert_eq!(n, 1 + seqbank::ARP_N + seqbank::CLIP_SET_N + CLIP_NOTES);
            let note = ClipNote::new(4, 6, 45, 1.0).pack();
            let vals: Vec<f64> = ids
                .iter()
                .map(|&id| match id {
                    seqbank::ARP_SLOT_PARAM => 3.0,
                    seqbank::CLIP_NOTE_BASE => note as f64,
                    1930 => 16.0,
                    _ => hr(h)
                        .banks
                        .slot_pairs(KIND_ARP)
                        .iter()
                        .find(|p| p.0 == id)
                        .map_or(0.0, |p| p.1 as f64),
                })
                .collect();
            let p = seq_nums_reserve(h, n as u32);
            core::ptr::copy_nonoverlapping(vals.as_ptr(), p, n);
            assert_eq!(seq_pull(h, n as u32 - 1), 0);
            assert_eq!(seq_pull(h, n as u32), 1);
            assert_eq!(seq_state(h, 0, 1), 3.0);
            assert_eq!(hr(h).banks.active_clip().notes[0].p, 45);
            assert_eq!(seq_edit(h, 1900, 2.0), 1);
            assert_eq!(seq_edit(h, 1935, 3.0), 2);
            assert_eq!(seq_edit(h, 7, 1.0), 0);

            let p = seq_nums_reserve(h, 61);
            *p = 16.0;
            for k in 1..61 {
                *p.add(k) = 0.0;
            }
            *p.add(1) = note as f64;
            assert_eq!(clip_slot_ticks(h, 61), 1);
            assert_eq!(&hr(h).nums[..3], &[480.0, 720.0, 45.0]);
            assert_eq!(seq_result(h, 0), 3840.0);
            seq_host_destroy(h);
        }
    }

    #[test]
    fn scales_and_tap_tempo() {
        unsafe {
            let h = seq_host_create();
            assert_eq!(scale_count(), 13);
            let n = scale_name(h, 12);
            assert_eq!(&hr(h).bytes[..n as usize], b"Chromatic");
            assert_eq!(scale_conform(61, 0, 0), 60);
            assert_eq!(scale_mask(12), 0xFFF);
            assert_eq!(kb_tap(h, 0.0), 0.0);
            assert_eq!(kb_tap(h, 600.0), 100.0);
            seq_host_destroy(h);
        }
    }

    #[test]
    fn clip_library_lists_factory_banks_then_user_clips() {
        unsafe {
            let h = seq_host_create();
            let n = seq_clip_lib_count(h);
            assert!(n >= 12);
            assert_eq!(seq_clip_lib_load(h, 0), 1);
            assert!(!hr(h).banks.active_clip().notes.is_empty());
            let name_len = hr(h).put_text("Mine");
            assert_eq!(seq_slot_op(h, 1, 4, name_len), 1);
            assert_eq!(seq_clip_lib_count(h), n + 1);
            let t = seq_clip_lib_entry(h, n);
            assert_eq!(&hr(h).bytes[..t as usize], b"User\nMine");
            assert_eq!(seq_clip_lib_load(h, n), 1);
            seq_host_destroy(h);
        }
    }

    #[test]
    fn applying_a_slot_loads_the_engine_and_its_echo_is_not_an_edit() {
        unsafe {
            let h = seq_host_create();
            let e = crate::engine_create(48_000.0);
            seq_set_state(h, 0, 2, 1.0);
            seq_select(h, 0, 4);
            let before: Vec<f32> = seqbank::ARP_IDS
                .iter()
                .map(|&id| crate::engine_get_param(e, id))
                .collect();
            assert!(seq_apply_slot(h, e, 0) > 0);
            assert_eq!(crate::engine_get_param(e, seqbank::ARP_SLOT_PARAM), 4.0);
            let slots = hr(h).banks.arp.slots.clone();
            for (&id, &was) in seqbank::ARP_IDS.iter().zip(&before) {
                let now = crate::engine_get_param(e, id);
                if now != was {
                    assert_eq!(seq_edit(h, id, now), 0, "id {id}");
                }
            }
            assert_eq!(
                hr(h).banks.arp.slots,
                slots,
                "EDIT ALL must not copy the loaded slot over the others"
            );
            assert_eq!(seq_state(h, 0, 0), 0.0);
            assert_eq!(seq_apply_slot(h, e, 0), 0);
            let v = crate::engine_get_param(e, 1906) + 1.0;
            assert_eq!(seq_edit(h, 1906, v), 1);
            assert_eq!(seq_state(h, 0, 0), 1.0);
            crate::engine_destroy(e);
            seq_host_destroy(h);
        }
    }

    #[test]
    fn applying_live_notes_writes_the_engine_note_parameters() {
        unsafe {
            let h = seq_host_create();
            let e = crate::engine_create(48_000.0);
            seq_bank_load(h, 1, 2, 0);
            seq_apply_slot(h, e, 1);
            assert_eq!(crate::engine_get_param(e, seqbank::CLIP_NOTE_BASE), 0.0);
            let p = seq_nums_reserve(h, 5);
            for (k, v) in [2.0, 4.0, 40.0, 15.0, 0.0].iter().enumerate() {
                *p.add(k) = *v;
            }
            assert_eq!(seq_apply_notes(h, e, 1), 1);
            let packed = crate::engine_get_param(e, seqbank::CLIP_NOTE_BASE);
            let note = ClipNote::unpack(packed);
            assert_eq!((note.start, note.len, note.pitch), (2, 4, 40));
            assert_eq!(hr(h).banks.active_clip().notes.len(), 1);
            assert_eq!(seq_edit(h, seqbank::CLIP_NOTE_BASE, packed), 0);
            assert_eq!(seq_edit(h, seqbank::CLIP_NOTE_BASE, 0.0), 3);
            crate::engine_destroy(e);
            seq_host_destroy(h);
        }
    }
}
