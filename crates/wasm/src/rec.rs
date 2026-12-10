//! Worklet half of the recorder on `RecHost`: block pool, playlists, transport and master, run by
//! rec_process after engine_process while rec_live is 1. Frame positions cross as f64; playlists
//! and PCM come in through rec_in_ptr, block reads leave through rec_buf_ptr, takes report through
//! rec_event_take / rec_event (field layouts in bass_synth_rec::transport).

use crate::{WasmHost, MAX_BLOCK};
use bass_synth_rec::pool::SLAB_BLOCKS;
use bass_synth_rec::transport::{frame_of, Transport, MAX_FRAMES, TELE_FLOATS};
use bass_synth_rec::BLOCK_FRAMES;

/// Slabs reserved on open: 8 MiB of pool.
const OPEN_SLABS: usize = 8;
/// The engine's pattern (clip / arp) transport switch.
const PATTERN_PARAM: u32 = 8;

pub struct RecHost {
    t: Transport,
    input: Vec<u8>,
    planar: Vec<f32>,
    buf: Vec<f32>,
    audio_in: [Vec<f32>; 2],
    tele: Vec<f32>,
}

fn synth_state(h: &mut RecHost, e: &WasmHost) {
    h.t.set_synth(e.engine.params.bpm as f64, e.engine.get_param(PATTERN_PARAM) >= 0.5);
}

fn apply_synth(h: &mut RecHost, e: &mut WasmHost) {
    if let Some(on) = h.t.take_synth_cmd() {
        e.engine.set_param(PATTERN_PARAM, if on { 1.0 } else { 0.0 });
    }
}

/// Once per page: the recorder at the engine's rate with a pool of at most `cap_blocks` blocks,
/// 8 MiB of it reserved now.
#[no_mangle]
pub unsafe extern "C" fn rec_open(e: *mut WasmHost, cap_blocks: u32) -> *mut RecHost {
    let host = &*e;
    let mut t = Transport::new(host.engine.sample_rate as f64, cap_blocks as usize);
    for _ in 0..OPEN_SLABS {
        t.pool_reserve(OPEN_SLABS * SLAB_BLOCKS);
    }
    Box::into_raw(Box::new(RecHost {
        t,
        input: Vec::new(),
        planar: vec![0.0; 2 * BLOCK_FRAMES],
        buf: vec![0.0; 2 * BLOCK_FRAMES],
        audio_in: [vec![0.0; MAX_BLOCK], vec![0.0; MAX_BLOCK]],
        tele: vec![0.0; TELE_FLOATS],
    }))
}

/// 1 while rec_process must be called: transport running, stop fade, master active, a click
/// ringing or events waiting.
#[no_mangle]
pub unsafe extern "C" fn rec_live(r: *mut RecHost) -> u32 {
    let h = &*r;
    h.t.live() as u32
}

/// After engine_process: records the engine's block, mixes the tracks, runs the master. Bit 0:
/// the output is in rec_out_ptr; bit 1: events wait. `in_channels` 0 when no input is connected.
#[no_mangle]
pub unsafe extern "C" fn rec_process(r: *mut RecHost, e: *mut WasmHost, frames: u32, in_channels: u32) -> u32 {
    let h = &mut *r;
    let host = &mut *e;
    let n = (frames as usize).min(MAX_BLOCK).min(MAX_FRAMES);
    synth_state(h, host);
    let input = match in_channels {
        0 => None,
        1 => Some((&h.audio_in[0][..n], &h.audio_in[0][..n])),
        _ => Some((&h.audio_in[0][..n], &h.audio_in[1][..n])),
    };
    let flags = h.t.process(&host.out_l[..n], &host.out_r[..n], input, n);
    apply_synth(h, host);
    flags
}

#[no_mangle]
pub unsafe extern "C" fn rec_out_ptr(r: *mut RecHost, ch: u32) -> *const f32 {
    let h = &*r;
    h.t.out(ch as usize).as_ptr()
}

/// Audio input block (planar, MAX_BLOCK floats per channel), written before rec_process.
#[no_mangle]
pub unsafe extern "C" fn rec_audio_in_ptr(r: *mut RecHost, ch: u32) -> *mut f32 {
    let h = &mut *r;
    h.audio_in[(ch as usize).min(1)].as_mut_ptr()
}

/// Input buffer of at least `bytes` bytes for playlists and planar f32 PCM.
#[no_mangle]
pub unsafe extern "C" fn rec_in_ptr(r: *mut RecHost, bytes: u32) -> *mut u8 {
    let h = &mut *r;
    let n = bytes as usize;
    if h.input.len() < n {
        h.input.resize(n, 0);
    }
    h.input.as_mut_ptr()
}

/// Result buffer of rec_block_read: one plane of frames per source channel.
#[no_mangle]
pub unsafe extern "C" fn rec_buf_ptr(r: *mut RecHost) -> *const f32 {
    let h = &*r;
    h.buf.as_ptr()
}

/// Grows the pool by at most one slab when fewer than `blocks` are free; returns the free count.
#[no_mangle]
pub unsafe extern "C" fn rec_pool_reserve(r: *mut RecHost, blocks: u32) -> u32 {
    let h = &mut *r;
    h.t.pool_reserve(blocks as usize) as u32
}

/// 0 total, 1 free, 2 cap (blocks).
#[no_mangle]
pub unsafe extern "C" fn rec_pool_stat(r: *mut RecHost, which: u32) -> u32 {
    let h = &*r;
    h.t.pool().stat(which)
}

#[no_mangle]
pub unsafe extern "C" fn rec_source_new(r: *mut RecHost, source: u32, channels: u32, blocks: u32) -> u32 {
    let h = &mut *r;
    h.t.pool_mut().source_new(source, channels, blocks as usize) as u32
}

/// Block `index` of `source` from planar f32 in the input buffer: `frames` per channel, ch_mask 1
/// one channel, 3 two. Returns 1 when stored.
#[no_mangle]
pub unsafe extern "C" fn rec_block_load(r: *mut RecHost, source: u32, index: u32, ch_mask: u32, frames: u32) -> u32 {
    let h = &mut *r;
    let n = frames as usize;
    let floats = if ch_mask == 3 { 2 * n } else { n };
    if n == 0 || n > BLOCK_FRAMES || h.input.len() < floats * 4 {
        return 0;
    }
    for (o, b) in h.planar[..floats].iter_mut().zip(h.input.chunks_exact(4)) {
        *o = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    }
    h.t.pool_mut()
        .block_load(source, index as usize, ch_mask, n, &h.planar[..floats]) as u32
}

/// Copies a stored block into the result buffer, one plane per source channel; returns its
/// frames (0 when the block holds no audio).
#[no_mangle]
pub unsafe extern "C" fn rec_block_read(r: *mut RecHost, source: u32, index: u32) -> u32 {
    let h = &mut *r;
    let stereo = h.t.pool().source(source).is_some_and(|s| s.channels() == 2);
    match h.t.pool().block_read(source, index as usize, &mut h.buf) {
        Some((n, mask)) => {
            if stereo && mask == 1 {
                h.buf.copy_within(0..n, n);
            }
            n as u32
        }
        None => 0,
    }
}

/// Frees blocks from..to (end exclusive) of `source`; returns how many held audio.
#[no_mangle]
pub unsafe extern "C" fn rec_blocks_free(r: *mut RecHost, source: u32, from: u32, to: u32) -> u32 {
    let h = &mut *r;
    h.t.pool_mut().blocks_free(source, from as usize, to as usize) as u32
}

#[no_mangle]
pub unsafe extern "C" fn rec_source_free(r: *mut RecHost, source: u32) -> u32 {
    let h = &mut *r;
    h.t.pool_mut().source_free(source) as u32
}

/// Track `track`'s playlist from `bytes` of the input buffer; 0 = rejected, old list kept.
#[no_mangle]
pub unsafe extern "C" fn rec_playlist_set(r: *mut RecHost, track: u32, bytes: u32) -> u32 {
    let h = &mut *r;
    let n = bytes as usize;
    if n > h.input.len() {
        return 0;
    }
    h.t.set_playlist(track as usize, &h.input[..n]) as u32
}

/// Field 0 gain dB, 1 pan, 2 mute, 3 solo, 4 input (0 synth, 1 audio in), 5 monitor.
#[no_mangle]
pub unsafe extern "C" fn rec_track_set(r: *mut RecHost, track: u32, field: u32, value: f32) -> u32 {
    let h = &mut *r;
    h.t.set_track(track as usize, field, value) as u32
}

/// Master parameter `id` of bass_synth_rec::master::MASTER_PARAMS.
#[no_mangle]
pub unsafe extern "C" fn rec_master_set(r: *mut RecHost, id: u32, value: f32) {
    let h = &mut *r;
    h.t.set_master(id, value);
}

/// 0 master active, 1 sync synth, 2 metronome, 3 click level (0..1), 4 input latency frames.
#[no_mangle]
pub unsafe extern "C" fn rec_option(r: *mut RecHost, id: u32, value: f32) -> u32 {
    let h = &mut *r;
    h.t.set_option(id, value) as u32
}

/// Plays from `pos`; while playing it is a seek.
#[no_mangle]
pub unsafe extern "C" fn rec_play(r: *mut RecHost, e: *mut WasmHost, pos: f64) {
    let h = &mut *r;
    let host = &mut *e;
    synth_state(h, host);
    h.t.play(frame_of(pos));
    apply_synth(h, host);
}

/// Ends a take now and ramps the tracks out over 5 ms; stops the synth's pattern if play started it.
#[no_mangle]
pub unsafe extern "C" fn rec_stop(r: *mut RecHost, e: *mut WasmHost) {
    let h = &mut *r;
    let host = &mut *e;
    synth_state(h, host);
    h.t.stop();
    apply_synth(h, host);
}

#[no_mangle]
pub unsafe extern "C" fn rec_seek(r: *mut RecHost, pos: f64) {
    let h = &mut *r;
    h.t.seek(frame_of(pos));
}

/// Loop region in frames (fractional allowed); `len` 0 turns it off.
#[no_mangle]
pub unsafe extern "C" fn rec_loop(r: *mut RecHost, start: f64, len: f64) {
    let h = &mut *r;
    h.t.set_loop(start, len);
}

/// Starts take `source` at `pos` after `count_in_beats` (or with the next block while playing) on
/// `targets`, track numbers four bits each, lowest nibble first. Returns 1 when started.
#[no_mangle]
pub unsafe extern "C" fn rec_record(
    r: *mut RecHost,
    e: *mut WasmHost,
    pos: f64,
    source: u32,
    count_in_beats: f32,
    targets: u32,
) -> u32 {
    let h = &mut *r;
    let host = &mut *e;
    synth_state(h, host);
    let ok = h.t.record(frame_of(pos), source, count_in_beats as f64, targets);
    apply_synth(h, host);
    ok as u32
}

#[no_mangle]
pub unsafe extern "C" fn rec_live_clear(r: *mut RecHost) {
    let h = &mut *r;
    h.t.live_clear();
}

/// 0 none, 1 block, 2 pass, 3 stopped, 4 pool low; rec_event reads the fields.
#[no_mangle]
pub unsafe extern "C" fn rec_event_take(r: *mut RecHost) -> u32 {
    let h = &mut *r;
    h.t.event_take()
}

#[no_mangle]
pub unsafe extern "C" fn rec_event(r: *mut RecHost, i: u32) -> f64 {
    let h = &*r;
    h.t.event_field(i as usize)
}

/// Channel `ch` of a taken block event (rec_event 2 frames).
#[no_mangle]
pub unsafe extern "C" fn rec_event_pcm_ptr(r: *mut RecHost, ch: u32) -> *const f32 {
    let h = &*r;
    h.t.event_pcm(ch as usize).as_ptr()
}

/// Summary of the taken block (or of the growing block while recording), pool::SUM_LEN i16.
#[no_mangle]
pub unsafe extern "C" fn rec_event_sum_ptr(r: *mut RecHost) -> *const i16 {
    let h = &*r;
    h.t.event_sum().as_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn rec_pos(r: *mut RecHost) -> f64 {
    let h = &*r;
    h.t.pos() as f64
}

/// Writes the telemetry (transport::T_* slots) and returns it.
#[no_mangle]
pub unsafe extern "C" fn rec_tele_ptr(r: *mut RecHost) -> *const f32 {
    let h = &mut *r;
    h.t.write_tele(&mut h.tele);
    h.tele.as_ptr()
}

#[no_mangle]
pub extern "C" fn rec_tele_len() -> u32 {
    TELE_FLOATS as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        engine_create, engine_destroy, engine_get_param, engine_note_off, engine_note_on, engine_process,
        engine_seq_log_drain, engine_set_param,
    };
    use bass_synth_dsp::seqlog::{SEQ_EVENT_FLOATS, SRC_CLIP};
    use bass_synth_rec::beat_frame;
    use bass_synth_rec::transport::{EV_NONE, OPT_SYNC};

    const B: usize = 128;

    unsafe fn engine_block(e: *mut WasmHost) -> (Vec<f32>, Vec<f32>) {
        engine_process(e, B);
        let h = &*e;
        (h.out_l[..B].to_vec(), h.out_r[..B].to_vec())
    }

    // What the worklet does after engine_process.
    unsafe fn rec_block(r: *mut RecHost, e: *mut WasmHost) {
        if rec_live(r) != 0 {
            rec_process(r, e, B as u32, 0);
            while rec_event_take(r) != EV_NONE {}
        }
    }

    // Engine clock of each clip note-on since the last call.
    unsafe fn note_ons(e: *mut WasmHost) -> Vec<i64> {
        let n = engine_seq_log_drain(e);
        let h = &*e;
        let clock = h.engine.seq_log.clock as i64;
        h.seq_log[..n * SEQ_EVENT_FLOATS]
            .chunks_exact(SEQ_EVENT_FLOATS)
            .filter(|q| q[2] > 0.0 && q[3] == SRC_CLIP as f32)
            .map(|q| clock - q[0] as i64)
            .collect()
    }

    unsafe fn clock(e: *mut WasmHost) -> i64 {
        let h = &*e;
        h.engine.seq_log.clock as i64
    }

    unsafe fn close(r: *mut RecHost, e: *mut WasmHost) {
        drop(Box::from_raw(r));
        engine_destroy(e);
    }

    unsafe fn take_equals(r: *mut RecHost, source: u32, l: &[f32], right: &[f32]) -> bool {
        let h = &*r;
        let p = h.t.pool();
        (0..l.len()).all(|i| {
            p.read_frame(source, i as i64, 0).to_bits() == l[i].to_bits()
                && p.read_frame(source, i as i64, 1).to_bits() == right[i].to_bits()
        })
    }

    #[test]
    fn an_idle_or_finished_recorder_leaves_the_engine_output_bit_identical() {
        unsafe {
            let a = engine_create(48_000.0);
            let b = engine_create(48_000.0);
            let c = engine_create(48_000.0);
            let rb = rec_open(b, 256);
            let rc = rec_open(c, 256);
            assert_eq!(rec_option(rc, OPT_SYNC, 0.0), 1);
            assert_eq!(rec_live(rb), 0);
            assert_eq!(rec_live(rc), 0);
            // c records, stops, plays and stops again while a and b only run the engine
            for k in 0..240 {
                match k {
                    10 => assert_eq!(rec_record(rc, c, 0.0, 1, 0.0, 0xFFFF_FFF0), 1),
                    100 => rec_stop(rc, c),
                    120 => rec_play(rc, c, 0.0),
                    200 => rec_stop(rc, c),
                    _ => {}
                }
                let (al, _) = engine_block(a);
                let (bl, _) = engine_block(b);
                let (cl, _) = engine_block(c);
                rec_block(rb, b);
                rec_block(rc, c);
                assert!(al == bl && al == cl, "block {k}");
            }
            assert_eq!(rec_live(rb), 0);
            assert_eq!(rec_live(rc), 0);

            let hosts = [a, b, c];
            let mut outs = [Vec::new(), Vec::new(), Vec::new()];
            for &e in &hosts {
                engine_note_on(e, 45, 0.9);
            }
            for k in 0..300 {
                for (i, &e) in hosts.iter().enumerate() {
                    if k == 150 {
                        engine_note_off(e, 45);
                    }
                    let (l, r) = engine_block(e);
                    outs[i].extend(l.iter().chain(r.iter()).map(|v| v.to_bits()));
                }
                rec_block(rb, b);
                rec_block(rc, c);
            }
            assert!(outs[0].iter().any(|v| f32::from_bits(*v) != 0.0));
            assert!(outs[0] == outs[1], "an opened, idle recorder changed the engine output");
            assert!(
                outs[0] == outs[2],
                "a finished record / play cycle changed the engine output"
            );
            assert_eq!(rec_live(rb), 0);
            assert_eq!(rec_live(rc), 0);
            close(rb, b);
            close(rc, c);
            engine_destroy(a);
        }
    }

    #[test]
    fn with_sync_the_take_and_the_pattern_start_on_the_same_sample() {
        unsafe {
            // started from the message handler: the pattern runs from the next engine block
            let e = engine_create(48_000.0);
            let r = rec_open(e, 256);
            assert_eq!(engine_get_param(e, PATTERN_PARAM), 0.0);
            let start = clock(e);
            assert_eq!(rec_record(r, e, 0.0, 1, 0.0, 0xFFFF_FFF0), 1);
            assert_eq!(engine_get_param(e, PATTERN_PARAM), 1.0);
            let (l, right) = engine_block(e);
            rec_block(r, e);
            let ons = note_ons(e);
            assert!(ons.iter().any(|&at| (0..=B as i64).contains(&(at - start))), "{ons:?}");
            rec_stop(r, e);
            assert_eq!(engine_get_param(e, PATTERN_PARAM), 0.0);
            assert!(take_equals(r, 1, &l, &right));
            close(r, e);

            // after a count-in: armed at the end of the block before the take's first frame
            let e = engine_create(48_000.0);
            let r = rec_open(e, 256);
            let bpm = {
                let h = &*e;
                h.engine.params.bpm as f64
            };
            assert_eq!(rec_record(r, e, 0.0, 2, 1.0, 0xFFFF_FFF0), 1);
            let blocks = (beat_frame(1.0, bpm, 48_000.0) as usize).div_ceil(B);
            for _ in 0..blocks {
                assert_eq!(engine_get_param(e, PATTERN_PARAM), 0.0);
                let _ = engine_block(e);
                rec_block(r, e);
            }
            assert_eq!(engine_get_param(e, PATTERN_PARAM), 1.0);
            assert!(note_ons(e).is_empty());
            let start = clock(e);
            let (l, right) = engine_block(e);
            rec_block(r, e);
            let ons = note_ons(e);
            assert!(ons.iter().any(|&at| (0..=B as i64).contains(&(at - start))), "{ons:?}");
            rec_stop(r, e);
            assert!(take_equals(r, 2, &l, &right));
            close(r, e);
        }
    }

    #[test]
    fn after_sixty_four_passes_of_a_one_bar_loop_the_notes_still_land_on_the_pass() {
        unsafe {
            let (rate, bpm) = (22_050.0f32, 235.0f64);
            let e = engine_create(rate);
            engine_set_param(e, 1, bpm as f32);
            let r = rec_open(e, 64);
            let bar = 4.0 * 60.0 / bpm * rate as f64;
            assert!(bar.fract() > 0.01 && bar.fract() < 0.99);
            rec_loop(r, 0.0, bar);
            let start = clock(e);
            rec_play(r, e, 0.0);
            assert_eq!(engine_get_param(e, PATTERN_PARAM), 1.0);
            let total = (65.5 * bar) as usize;
            let mut ons = Vec::new();
            let mut done = 0;
            while done < total {
                let _ = engine_block(e);
                rec_block(r, e);
                ons.extend(note_ons(e).into_iter().map(|at| at - start));
                done += B;
            }
            let passes = {
                let h = &*r;
                h.t.loop_pass()
            };
            assert!(passes >= 65);
            // pass k starts round(k * bar) frames after the start
            let onset = |k: u32| -> i64 {
                let a = (k as f64 * bar).round() as i64;
                ons.iter()
                    .map(|&x| x - a)
                    .filter(|d| d.abs() <= 8)
                    .min_by_key(|d| d.abs())
                    .unwrap_or_else(|| panic!("no note within 8 frames of pass {k}"))
            };
            let (d1, d64) = (onset(1), onset(64));
            assert!((d64 - d1).abs() <= 2, "pass 1 at {d1}, pass 64 at {d64}");
            close(r, e);
        }
    }
}
