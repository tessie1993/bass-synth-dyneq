//! REC worker bridge, on `RecJob`: runs the render jobs RecDoc writes (export, stem, bounce, send to
//! sample, peak, columns) with blocks the worker reads from storage or asks the worklet for, and
//! the sample-rate fallback. Bytes go in through `recjob_in_ptr` and come out at `recjob_out_ptr`.

use bass_synth_formats::wav::{self, DitherState, SampleFormat};
use bass_synth_rec::render::{Job, JobKind, Renderer, RENDER_CHUNK};
use bass_synth_rec::resample::Converter;
use bass_synth_rec::BLOCK_FRAMES;

const RES_PEAK: u32 = 0;
const RES_COLUMNS: u32 = 1;
const RES_FRAMES: u32 = 2;
const RES_DONE: u32 = 3;
const RES_CHANNELS: u32 = 4;
const RES_WORK_DONE: u32 = 5;
const RES_WORK_TOTAL: u32 = 6;
const RES_DATA_BYTES: u32 = 7;
const RES_LOUDNESS: u32 = 8;
const RES_TRUE_PEAK: u32 = 9;

pub(crate) struct RecJob {
    rate: f64,
    render: Renderer,
    input: Vec<u8>,
    out: Vec<u8>,
    pcm: Vec<f32>,
    l: Vec<f32>,
    r: Vec<f32>,
    /// None: planar float out, no header.
    format: Option<SampleFormat>,
    dither: DitherState,
    data_bytes: u64,
    padded: bool,
    columns_sent: bool,
    conv: Option<(f64, f64, Converter)>,
    conv_out: Vec<f32>,
}

impl RecJob {
    fn new(rate: f64) -> RecJob {
        RecJob {
            rate: if rate.is_finite() && rate > 0.0 { rate } else { 48_000.0 },
            render: Renderer::new(),
            input: Vec::new(),
            out: Vec::with_capacity(2 * 4 * RENDER_CHUNK),
            pcm: Vec::with_capacity(2 * BLOCK_FRAMES),
            l: Vec::with_capacity(RENDER_CHUNK),
            r: Vec::with_capacity(RENDER_CHUNK),
            format: None,
            dither: DitherState::off(),
            data_bytes: 0,
            padded: false,
            columns_sent: false,
            conv: None,
            conv_out: Vec::new(),
        }
    }
}

fn read_floats(input: &[u8], count: usize, out: &mut Vec<f32>) {
    out.clear();
    let n = count.min(input.len() / 4);
    out.extend(
        input[..n * 4]
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
    );
}

fn put_floats(out: &mut Vec<u8>, v: &[f32]) {
    for x in v {
        out.extend_from_slice(&x.to_le_bytes());
    }
}

/// Once per worker, with the song rate.
#[no_mangle]
pub extern "C" fn recjob_create(rate: f64) -> *mut RecJob {
    Box::into_raw(Box::new(RecJob::new(rate)))
}

/// Input buffer of `len` bytes: a job, one block of planar f32, or f32 samples to convert.
#[no_mangle]
pub unsafe extern "C" fn recjob_in_ptr(j: *mut RecJob, len: u32) -> *mut u8 {
    let h = &mut *j;
    h.input.clear();
    h.input.resize(len as usize, 0);
    h.input.as_mut_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn recjob_out_ptr(j: *mut RecJob) -> *const u8 {
    let h = &*j;
    h.out.as_ptr()
}

/// Starts the job in the first `len` input bytes (render::Job layout), dropping any job running.
/// Returns the frames it will write at most (the tail of a master export may end sooner; read
/// result 2 when done), 0 for peak and columns, -1 when the job is refused.
#[no_mangle]
pub unsafe extern "C" fn recjob_begin(j: *mut RecJob, len: u32) -> f64 {
    let h = &mut *j;
    let end = (len as usize).min(h.input.len());
    let Some(job) = Job::decode(&h.input[..end]) else {
        return -1.0;
    };
    h.rate = job.rate;
    h.format = if job.kind.makes_audio() {
        SampleFormat::from_code(job.format)
    } else {
        None
    };
    h.dither = if job.dither {
        DitherState::new(job.seed)
    } else {
        DitherState::off()
    };
    h.data_bytes = 0;
    h.padded = false;
    h.columns_sent = false;
    if !h.render.begin(&job) {
        return -1.0;
    }
    h.render.planned_frames() as f64
}

/// (source, block index) pairs, two u32 each in the output buffer, that the next render reads
/// and the cache lacks; returns the pair count.
#[no_mangle]
pub unsafe extern "C" fn recjob_need(j: *mut RecJob) -> u32 {
    let h = &mut *j;
    h.out.clear();
    let list = h.render.need();
    for &(s, i) in list {
        h.out.extend_from_slice(&s.to_le_bytes());
        h.out.extend_from_slice(&i.to_le_bytes());
    }
    list.len() as u32
}

/// One block, planar f32 in the input buffer (`frames` per channel; ch_mask 1 or 3), into the
/// 16-block cache. Returns 1 when stored.
#[no_mangle]
pub unsafe extern "C" fn recjob_block_put(j: *mut RecJob, source: u32, index: u32, ch_mask: u32, frames: u32) -> u32 {
    let h = &mut *j;
    let frames = frames as usize;
    if frames > BLOCK_FRAMES {
        return 0;
    }
    let channels = if ch_mask == 3 { 2 } else { 1 };
    read_floats(&h.input, frames * channels, &mut h.pcm);
    h.render.put_block(source, index as usize, ch_mask, frames, &h.pcm) as u32
}

/// Renders one bounded step: up to `max_frames` frames (0: one chunk) as WAV data, interleaved
/// and quantised, or for planar jobs as all of channel 0 then all of channel 1. The step that
/// finishes adds the WAV pad byte when the data length is odd, and for a columns job the
/// (min, max, rms) f32 triples. Returns the byte count; result 3 says when the job is done.
#[no_mangle]
pub unsafe extern "C" fn recjob_render(j: *mut RecJob, max_frames: u32) -> u32 {
    let h = &mut *j;
    h.out.clear();
    h.l.clear();
    h.r.clear();
    let max = if max_frames == 0 {
        RENDER_CHUNK
    } else {
        max_frames as usize
    };
    let n = h.render.step(max, &mut h.l, &mut h.r);
    let used = h.render.channels().clamp(1, 2);
    if n > 0 {
        match h.format {
            Some(f) => {
                let chans: [&[f32]; 2] = [h.l.as_slice(), h.r.as_slice()];
                wav::append(&mut h.out, &chans[..used], f, &mut h.dither);
            }
            None => {
                put_floats(&mut h.out, &h.l);
                if used == 2 {
                    put_floats(&mut h.out, &h.r);
                }
            }
        }
    }
    h.data_bytes += h.out.len() as u64;
    if h.render.finished() {
        if h.format.is_some() && h.data_bytes % 2 == 1 && !h.padded {
            h.out.push(0);
            h.padded = true;
        }
        if h.render.kind() == JobKind::Columns && !h.columns_sent {
            put_floats(&mut h.out, h.render.columns());
            h.columns_sent = true;
        }
    }
    h.out.len() as u32
}

/// The WAV header for `frames` frames into the output buffer; returns its length (0 for a
/// planar job). Call it once after begin for the length to reserve, and again at the end to
/// write at offset 0.
#[no_mangle]
pub unsafe extern "C" fn recjob_wav_header(j: *mut RecJob, frames: f64) -> u32 {
    let h = &mut *j;
    let Some(f) = h.format else {
        h.out.clear();
        return 0;
    };
    let frames = if frames.is_finite() && frames > 0.0 {
        frames as u64
    } else {
        0
    };
    h.out = wav::header(h.render.channels() as u16, h.rate.round() as u32, f, frames);
    h.out.len() as u32
}

/// 0 sample peak (linear), 1 columns count, 2 frames written, 3 done (1 / 0), 4 channels,
/// 5 frames processed, 6 frames to process at most, 7 data bytes written (pad excluded),
/// 8 loudest short-term loudness (LUFS), 9 true peak (dBTP, once done).
#[no_mangle]
pub unsafe extern "C" fn recjob_result(j: *mut RecJob, i: u32) -> f64 {
    let h = &*j;
    let r = &h.render;
    match i {
        RES_PEAK => r.peak() as f64,
        RES_COLUMNS => r.column_count() as f64,
        RES_FRAMES => r.emitted() as f64,
        RES_DONE => r.finished() as u8 as f64,
        RES_CHANNELS => r.channels() as f64,
        RES_WORK_DONE => r.progress().0 as f64,
        RES_WORK_TOTAL => r.progress().1 as f64,
        RES_DATA_BYTES => h.data_bytes as f64,
        RES_LOUDNESS => r.loudness() as f64,
        RES_TRUE_PEAK => r.true_peak_db() as f64,
        _ => 0.0,
    }
}

/// Rate fallback, one channel per stream: `frames` f32 from the input buffer in, converted f32
/// to the output buffer; `frames` 0 flushes the tail and ends the stream. Returns the f32 count.
#[no_mangle]
pub unsafe extern "C" fn recjob_convert(j: *mut RecJob, src_rate: f64, dst_rate: f64, frames: u32) -> u32 {
    let h = &mut *j;
    let same = matches!(&h.conv, Some((a, b, _)) if *a == src_rate && *b == dst_rate);
    if !same {
        h.conv = Some((src_rate, dst_rate, Converter::new(src_rate, dst_rate)));
    }
    read_floats(&h.input, frames as usize, &mut h.pcm);
    h.conv_out.clear();
    if let Some((_, _, c)) = h.conv.as_mut() {
        if frames == 0 {
            c.flush(&mut h.conv_out);
        } else {
            c.process(&h.pcm, &mut h.conv_out);
        }
    }
    h.out.clear();
    put_floats(&mut h.out, &h.conv_out);
    h.conv_out.len() as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use bass_synth_rec::model::{next_id, Clip, Project};
    use bass_synth_rec::pool::{Pool, SLAB_BLOCKS};
    use bass_synth_rec::render::{build_job, default_master, Request, FORMAT_FLOAT, FORMAT_I16, FORMAT_I24};
    use std::rc::Rc;

    const RATE: f64 = 48_000.0;

    fn sine(n: usize, hz: f64, amp: f64) -> Vec<f32> {
        (0..n)
            .map(|i| (amp * (std::f64::consts::TAU * hz * i as f64 / RATE).sin()) as f32)
            .collect()
    }

    /// One mono clip at frame 0 on a centred track at 0 dB: its stem is the signal itself.
    fn setup(signal: &[f32]) -> (Project, Pool, u32) {
        let mut p = Project::new(RATE, 120.0);
        let src = Rc::new(p.new_source(1, signal.len() as i64));
        let blocks = signal.len().div_ceil(BLOCK_FRAMES);
        let mut disk = Pool::new(blocks);
        for _ in 0..blocks.div_ceil(SLAB_BLOCKS) {
            disk.reserve(blocks);
        }
        assert!(disk.source_new(src.id, 1, blocks));
        for (b, part) in signal.chunks(BLOCK_FRAMES).enumerate() {
            assert!(disk.block_load(src.id, b, 1, part.len(), part));
        }
        let mut ids = p.next_clip;
        let id = next_id(&mut ids);
        assert!(p
            .track_mut(0)
            .unwrap()
            .place(Clip::new(id, Rc::clone(&src), 0), &mut ids));
        p.next_clip = ids;
        (p, disk, id)
    }

    fn stem(p: &Project, format: u32, dither: bool) -> Job {
        let mut req = Request::new(JobKind::Track);
        req.tracks = 1;
        req.format = format;
        req.dither = dither;
        build_job(p, &default_master(), &req)
    }

    unsafe fn put(j: *mut RecJob, bytes: &[u8]) {
        let p = recjob_in_ptr(j, bytes.len() as u32);
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
    }

    unsafe fn out(j: *mut RecJob, n: u32) -> Vec<u8> {
        std::slice::from_raw_parts(recjob_out_ptr(j), n as usize).to_vec()
    }

    unsafe fn feed(j: *mut RecJob, disk: &Pool) {
        let n = recjob_need(j);
        let pairs = out(j, 8 * n);
        let mut buf = vec![0.0f32; 2 * BLOCK_FRAMES];
        for p in pairs.chunks_exact(8) {
            let s = u32::from_le_bytes([p[0], p[1], p[2], p[3]]);
            let i = u32::from_le_bytes([p[4], p[5], p[6], p[7]]);
            let (frames, mask) = disk.block_read(s, i as usize, &mut buf).unwrap();
            let count = if mask == 3 { 2 * frames } else { frames };
            let bytes: Vec<u8> = buf[..count].iter().flat_map(|v| v.to_le_bytes()).collect();
            put(j, &bytes);
            assert_eq!(recjob_block_put(j, s, i, mask, frames as u32), 1);
        }
    }

    unsafe fn begin(j: *mut RecJob, job: &Job) -> f64 {
        let bytes = job.encode();
        put(j, &bytes);
        recjob_begin(j, bytes.len() as u32)
    }

    /// The worker's loop: the file with its header written last, or the bare planar data.
    unsafe fn run(j: *mut RecJob, job: &Job, disk: &Pool) -> Vec<u8> {
        assert!(begin(j, job) >= 0.0);
        let mut data = Vec::new();
        let mut guard = 0;
        while recjob_result(j, RES_DONE) == 0.0 {
            feed(j, disk);
            let got = recjob_render(j, 1_000);
            data.extend(out(j, got));
            guard += 1;
            assert!(guard < 100_000, "the job does not end");
        }
        let h = recjob_wav_header(j, recjob_result(j, RES_FRAMES));
        let mut file = out(j, h);
        file.extend(data);
        file
    }

    fn u32_at(b: &[u8], o: usize) -> u32 {
        u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
    }

    #[test]
    fn float_and_24_bit_exports_decode_back_within_the_quantisation_bound() {
        let x = sine(48_000, 997.0, 0.5);
        let (p, disk, _) = setup(&x);
        unsafe {
            let j = recjob_create(RATE);
            let file = run(j, &stem(&p, FORMAT_FLOAT, false), &disk);
            let w = wav::decode(&file).unwrap();
            assert_eq!((w.sample_rate, w.channels), (48_000, 1));
            assert_eq!(w.pcm, x);
            assert_eq!(recjob_result(j, RES_CHANNELS), 1.0);
            assert_eq!(
                recjob_result(j, RES_PEAK),
                x.iter().fold(0.0f32, |m, v| m.max(v.abs())) as f64
            );

            let lsb = 1.0 / 8_388_608.0;
            let worst = |pcm: &[f32]| {
                pcm.iter()
                    .zip(&x)
                    .fold(0.0f64, |m, (a, b)| m.max((*a as f64 - *b as f64).abs()))
            };
            let plain = wav::decode(&run(j, &stem(&p, FORMAT_I24, false), &disk)).unwrap();
            assert_eq!(plain.pcm.len(), x.len());
            assert!(worst(&plain.pcm) <= lsb, "worst {}", worst(&plain.pcm));
            let dithered = wav::decode(&run(j, &stem(&p, FORMAT_I24, true), &disk)).unwrap();
            assert!(worst(&dithered.pcm) <= 2.0 * lsb);
            assert!(dithered.pcm != plain.pcm);
            drop(Box::from_raw(j));
        }
    }

    #[test]
    fn sixteen_bit_export_dither_is_tpdf_bounded_and_uncorrelated_with_the_signal() {
        let x = sine(48_000, 997.0, 0.5);
        let (p, disk, _) = setup(&x);
        unsafe {
            let j = recjob_create(RATE);
            let job = stem(&p, FORMAT_I16, true);
            let file = run(j, &job, &disk);
            assert_eq!(file.len(), 44 + 96_000);
            assert_eq!(u32_at(&file, 40), 96_000);
            assert_eq!(u32_at(&file, 4), file.len() as u32 - 8);
            assert_eq!(wav::decode(&file).unwrap().pcm.len(), 48_000);
            let err: Vec<f64> = x
                .iter()
                .zip(file[44..].chunks_exact(2))
                .map(|(v, b)| i16::from_le_bytes([b[0], b[1]]) as f64 - *v as f64 * 32_767.0)
                .collect();
            let worst = err.iter().fold(0.0f64, |m, e| m.max(e.abs()));
            assert!(worst <= 1.5 + 1e-6, "worst error {worst} LSB");
            let n = x.len() as f64;
            let mean_e = err.iter().sum::<f64>() / n;
            let mean_x = x.iter().map(|v| *v as f64).sum::<f64>() / n;
            let (mut cov, mut var_e, mut var_x) = (0.0, 0.0, 0.0);
            for (e, v) in err.iter().zip(&x) {
                let (de, dx) = (e - mean_e, *v as f64 - mean_x);
                cov += de * dx;
                var_e += de * de;
                var_x += dx * dx;
            }
            let corr = cov / (var_e * var_x).sqrt();
            assert!(corr.abs() < 0.02, "correlation {corr}");
            assert!(var_e / n > 0.15, "dither noise missing");
            // the fixed seed reproduces the file
            assert_eq!(run(j, &job, &disk), file);
            drop(Box::from_raw(j));
        }
    }

    #[test]
    fn an_odd_data_length_gets_its_pad_byte_and_a_header_written_last() {
        let x = sine(1_001, 300.0, 0.5);
        let (p, disk, _) = setup(&x);
        unsafe {
            let j = recjob_create(RATE);
            let job = stem(&p, FORMAT_I24, false);
            assert_eq!(begin(j, &job), 1_001.0);
            assert_eq!(recjob_wav_header(j, 0.0), 44);
            let file = run(j, &job, &disk);
            assert_eq!(file.len(), 44 + 3_003 + 1);
            assert_eq!(recjob_result(j, RES_DATA_BYTES), 3_003.0);
            assert_eq!(u32_at(&file, 40), 3_003);
            assert_eq!(u32_at(&file, 4), file.len() as u32 - 8);
            assert_eq!(wav::decode(&file).unwrap().pcm.len(), 1_001);
            drop(Box::from_raw(j));
        }
    }

    #[test]
    fn a_planar_job_returns_each_step_channel_after_channel() {
        let x = sine(10_000, 441.0, 0.25);
        let (p, disk, _) = setup(&x);
        let mut req = Request::new(JobKind::Selection);
        req.tracks = 1;
        req.len = 10_000;
        let job = build_job(&p, &default_master(), &req);
        unsafe {
            let j = recjob_create(RATE);
            assert_eq!(begin(j, &job), 10_000.0);
            assert_eq!(recjob_wav_header(j, 10_000.0), 0);
            let mut at = 0;
            while recjob_result(j, RES_DONE) == 0.0 {
                feed(j, &disk);
                let bytes = out(j, recjob_render(j, 700));
                let floats: Vec<f32> = bytes
                    .chunks_exact(4)
                    .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                    .collect();
                let n = floats.len() / 2;
                assert!(n <= 700);
                assert_eq!(&floats[..n], &x[at..at + n]);
                assert_eq!(&floats[n..], &x[at..at + n]);
                at += n;
            }
            assert_eq!(at, 10_000);
            drop(Box::from_raw(j));
        }
    }

    #[test]
    fn peak_and_columns_come_back_through_the_bridge() {
        let x = sine(20_000, 1_000.0, 0.7);
        let (p, disk, clip) = setup(&x);
        let mut req = Request::new(JobKind::Peak);
        req.tracks = 1;
        req.clips = vec![clip];
        req.len = 20_000;
        unsafe {
            let j = recjob_create(RATE);
            assert!(run(j, &build_job(&p, &default_master(), &req), &disk).is_empty());
            let want = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert_eq!(recjob_result(j, RES_PEAK), want as f64);

            req.kind = JobKind::Columns;
            req.columns = 10;
            let bytes = run(j, &build_job(&p, &default_master(), &req), &disk);
            assert_eq!(recjob_result(j, RES_COLUMNS), 10.0);
            assert_eq!(bytes.len(), 10 * 3 * 4);
            let first = f32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
            assert_eq!(first, x[..2_000].iter().fold(f32::NEG_INFINITY, |m, v| m.max(*v)));
            drop(Box::from_raw(j));
        }
    }

    #[test]
    fn a_damaged_job_is_refused_and_conversion_streams_like_one_pass() {
        unsafe {
            let j = recjob_create(RATE);
            put(j, b"not a job");
            assert_eq!(recjob_begin(j, 9), -1.0);

            let x = sine(4_800, 440.0, 0.5);
            let mut whole = Vec::new();
            let mut c = Converter::new(48_000.0, 44_100.0);
            c.process(&x, &mut whole);
            c.flush(&mut whole);
            assert_eq!(whole.len(), 4_410);
            let mut got = Vec::new();
            for part in x.chunks(1_000).map(Some).chain([None]) {
                let n = match part {
                    Some(s) => {
                        let bytes: Vec<u8> = s.iter().flat_map(|v| v.to_le_bytes()).collect();
                        put(j, &bytes);
                        recjob_convert(j, 48_000.0, 44_100.0, s.len() as u32)
                    }
                    None => recjob_convert(j, 48_000.0, 44_100.0, 0),
                };
                let bytes = out(j, 4 * n);
                got.extend(
                    bytes
                        .chunks_exact(4)
                        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
                );
            }
            assert_eq!(got, whole);
            drop(Box::from_raw(j));
        }
    }
}
