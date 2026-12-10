//! Audio and images as wavetables. Every import mode cuts single cycles out of the source, each read
//! band-limited to `FRAME` samples, at most `MAX_FRAMES` of them (spread evenly over longer sources).
//! The engine keeps the frames as they are (`bass_synth_dsp::wavetable::SizedTable`).

use super::note::{hz, midi_of, note_name, split_label};
use super::pitch::{average_period, period_map, MAX_PERIOD, MIN_PERIOD};
use super::png::Image;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use bass_synth_dsp::math::fft_in_place;
use bass_synth_dsp::resample::{cutoff_for, read};
use bass_synth_dsp::wavetable::{
    cycle_harmonics, effective_morph, sized_bytes, table_from_frames, SIZED_BUDGET, WT_MAX_FRAMES, WT_MORPH_CROSSFADE,
    WT_MORPH_NONE, WT_MORPH_SPECTRAL,
};

/// Samples per imported frame (no resampling for sources cut at this length).
pub const FRAME: usize = 2048;
pub const MAX_FRAMES: usize = 256;
/// Sources up to this long are read as one cycle when no mode is chosen.
pub const SINGLE_CYCLE_MAX: usize = 4096;
/// Analysis step of the dynamic-pitch modes, at most this many windows per file.
const MAP_WINDOWS: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    /// Frame size from the file (`clm ` chunk) or a text override, else single cycle for short
    /// sources, else pitch average.
    Auto,
    /// Constant frame size: the whole file's average period, in whole samples.
    PitchAverage,
    /// Cycle by cycle along a pitch map, boundaries snapped to rising zero crossings.
    ZeroSnap,
    /// Cycle by cycle along a pitch map.
    Follow,
    /// The average pitch snapped to the nearest note; fractional cycle length.
    Estimate,
    /// Spectral frames of this many samples.
    Fft(usize),
    /// The whole source is one cycle.
    SingleCycle,
    /// Fixed cycle length in samples.
    Split(usize),
}

impl Mode {
    /// Codes used by the page: 0 auto, 1 pitch average, 2 zero snap, 3 follow, 4 frequency estimate,
    /// 5..=8 FFT 256 / 512 / 1024 / 2048, 9 single cycle, 10 split at `split` samples.
    pub fn from_code(code: u32, split: usize) -> Mode {
        match code {
            1 => Mode::PitchAverage,
            2 => Mode::ZeroSnap,
            3 => Mode::Follow,
            4 => Mode::Estimate,
            5..=8 => Mode::Fft(256 << (code - 5)),
            9 => Mode::SingleCycle,
            10 if split >= 1 => Mode::Split(split.min(65_536)),
            _ => Mode::Auto,
        }
    }

    pub fn label(&self) -> String {
        match self {
            Mode::Auto => "Auto".into(),
            Mode::PitchAverage => "Constant frame size (pitch average)".into(),
            Mode::ZeroSnap => "Dynamic pitch, zero snap".into(),
            Mode::Follow => "Dynamic pitch, follow".into(),
            Mode::Estimate => "Frequency estimation".into(),
            Mode::Fft(n) => format!("FFT {}", n),
            Mode::SingleCycle => "Single cycle".into(),
            Mode::Split(n) => format!("Split at {} samples", n),
        }
    }
}

/// Imported frames, `FRAME` samples each.
pub struct Frames {
    pub data: Vec<f32>,
    pub count: usize,
    /// The mode that ran (Auto resolved).
    pub mode: Mode,
    pub notes: Vec<String>,
    pub dropped: Vec<String>,
}

impl Frames {
    pub fn frame(&self, i: usize) -> &[f32] {
        &self.data[i * FRAME..(i + 1) * FRAME]
    }

    /// The frames folded to the 16 x 1024 form older stores and content packs use.
    pub fn engine_table(&self) -> Vec<f32> {
        table_from_frames(&self.data, self.count, FRAME)
    }
}

/// Report line on what a table of `count` frames of `FRAME` samples costs the engine, `morph`
/// (`WT_MORPH_*`) filling it to 256 frames where it applies.
pub fn memory_note(count: usize, morph: u32) -> String {
    let mb = |b: usize| b as f64 / 1_048_576.0;
    let held = if effective_morph(morph, count) == WT_MORPH_NONE {
        count
    } else {
        WT_MAX_FRAMES
    };
    format!(
        "kept at {} frame{} of {} samples{}: {:.2} MB of engine memory (imported tables share {:.0} MB)",
        count,
        if count == 1 { "" } else { "s" },
        FRAME,
        if held == count {
            String::new()
        } else {
            format!(", played as {} with the morph frames", held)
        },
        mb(sized_bytes(held, cycle_harmonics(FRAME))),
        mb(SIZED_BUDGET)
    )
}

/// Where a table's morph comes from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MorphSource {
    /// The interpolation code of the file's `clm ` chunk (`None` when the chunk has none).
    Chunk(Option<u8>),
    /// A text override: `[interp]` (the default) or `[no interp]`.
    Text { interp: bool },
    /// Nothing in or beside the file says.
    Unstated,
}

/// The morph (`WT_MORPH_*`) a table of `count` frames is imported with, and the report line saying
/// why. A `clm ` code of 0 is no interpolation and 1 a crossfade; 2, 3 and 4 are the spectral
/// morphs, but which variant each names is not established, so they take the plain spectral morph.
pub fn import_morph(src: MorphSource, count: usize) -> (u32, String) {
    let (want, why) = match src {
        MorphSource::Chunk(Some(0)) => (
            WT_MORPH_NONE,
            "the file's wavetable chunk asks for no morph frames".to_string(),
        ),
        MorphSource::Chunk(Some(1)) => (
            WT_MORPH_CROSSFADE,
            "the file's wavetable chunk asks for crossfade morph frames".to_string(),
        ),
        MorphSource::Chunk(Some(c @ 2..=4)) => (
            WT_MORPH_SPECTRAL,
            format!(
                "the file's wavetable chunk asks for a spectral morph (code {c}); which spectral variant \
                 each of codes 2, 3 and 4 names is not established, so the plain spectral morph is used: \
                 the morph menu offers the zero-phase variants"
            ),
        ),
        MorphSource::Chunk(c) => (
            WT_MORPH_NONE,
            match c {
                Some(c) => format!("the file's wavetable chunk names interpolation code {c}, which is not known here"),
                None => "the file's wavetable chunk names no interpolation".to_string(),
            },
        ),
        MorphSource::Text { interp: true } => (
            WT_MORPH_CROSSFADE,
            "the text file asks for interpolated frames: crossfade morph frames".to_string(),
        ),
        MorphSource::Text { interp: false } => (WT_MORPH_NONE, "[no interp]: no morph frames".to_string()),
        MorphSource::Unstated => (WT_MORPH_NONE, "no morph type in the file".to_string()),
    };
    let morph = effective_morph(want, count);
    let how = if morph != WT_MORPH_NONE {
        format!(
            "; filled to {} frames, the table's own frames spread evenly",
            WT_MAX_FRAMES
        )
    } else if want != WT_MORPH_NONE {
        format!(
            "; a table of {} frame{} takes none",
            count,
            if count == 1 { "" } else { "s" }
        )
    } else {
        "; WT POS steps from frame to frame (Smooth position on the WT POS knob blends them, the oscillator's \
         morph menu adds morph frames)"
            .to_string()
    };
    (morph, why + &how)
}

/// Indices of at most `max` of `n` items, spread evenly, first and last included.
fn spread(n: usize, max: usize) -> Vec<usize> {
    if n <= max {
        return (0..n).collect();
    }
    (0..max).map(|i| i * (n - 1) / (max - 1)).collect()
}

/// One cycle of `len` samples from `start`, as `FRAME` samples (band-limited when shrunk). The
/// samples around the cycle are the source's own.
fn read_cycle(x: &[f32], start: f64, len: f64, out: &mut Vec<f32>) {
    let s = start as usize;
    if len == FRAME as f64 && start == s as f64 && s + FRAME <= x.len() {
        out.extend_from_slice(&x[s..s + FRAME]);
        return;
    }
    let step = len / FRAME as f64;
    let fc = cutoff_for(1.0 / step);
    let end = x.len() as f64;
    out.extend((0..FRAME).map(|i| {
        let p = start + i as f64 * step;
        if p < end {
            read(x, p, fc)
        } else {
            0.0
        }
    }));
}

/// A whole source that is one cycle, read as periodic (its end runs into its start).
fn read_periodic(x: &[f32], out: &mut Vec<f32>) {
    let len = x.len();
    if len == FRAME {
        out.extend_from_slice(x);
        return;
    }
    let step = len as f64 / FRAME as f64;
    let fc = cutoff_for(1.0 / step);
    let pad = (step.max(1.0) * 12.0) as usize + 4;
    let ext: Vec<f32> = (0..len + 2 * pad)
        .map(|i| x[(i as i64 - pad as i64).rem_euclid(len as i64) as usize])
        .collect();
    out.extend((0..FRAME).map(|i| read(&ext, pad as f64 + i as f64 * step, fc)));
}

/// Cycles at `starts` (start, length), at most `MAX_FRAMES` spread evenly.
fn cut(x: &[f32], cycles: &[(f64, f64)], mode: Mode, notes: Vec<String>) -> Result<Frames, &'static str> {
    if cycles.is_empty() {
        return Err("The audio is shorter than one cycle");
    }
    let pick = spread(cycles.len(), MAX_FRAMES);
    let mut data = Vec::with_capacity(pick.len() * FRAME);
    for &i in &pick {
        read_cycle(x, cycles[i].0, cycles[i].1, &mut data);
    }
    let mut dropped = Vec::new();
    if pick.len() < cycles.len() {
        dropped.push(format!(
            "{} cycles found; {} kept, spread evenly",
            cycles.len(),
            pick.len()
        ));
    }
    finish(data, pick.len(), mode, notes, dropped, false)
}

/// Silence check; frames louder than full scale are brought down (or every frame normalised).
fn finish(
    mut data: Vec<f32>,
    count: usize,
    mode: Mode,
    notes: Vec<String>,
    dropped: Vec<String>,
    normalise: bool,
) -> Result<Frames, &'static str> {
    let peak = data.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    if !(peak > 1e-6) {
        return Err("The audio is silent");
    }
    if normalise || peak > 1.0 {
        let g = 1.0 / peak;
        data.iter_mut().for_each(|v| *v *= g);
    }
    Ok(Frames {
        data,
        count,
        mode,
        notes,
        dropped,
    })
}

fn fixed_cycles(len: usize, period: f64) -> Vec<(f64, f64)> {
    let n = (len as f64 / period).floor() as usize;
    (0..n).map(|k| (k as f64 * period, period)).collect()
}

/// Period along the map (index = position / hop), linearly between analysis points.
fn period_along(map: &[f64], hop: usize, pos: f64) -> f64 {
    let at = pos / hop as f64;
    let i = (at.floor() as usize).min(map.len() - 1);
    let j = (i + 1).min(map.len() - 1);
    let t = (at - i as f64).clamp(0.0, 1.0);
    map[i] + (map[j] - map[i]) * t
}

fn rising_zero(x: &[f32], lo: usize, hi: usize, target: usize) -> Option<usize> {
    (lo.max(1)..hi.min(x.len()))
        .filter(|&i| x[i - 1] < 0.0 && x[i] >= 0.0)
        .min_by_key(|&i| i.abs_diff(target))
}

fn dynamic(x: &[f32], snap: bool, avg: f64) -> Result<Vec<(f64, f64)>, &'static str> {
    let hop = (x.len() / MAP_WINDOWS).max(1024);
    let max_lag = ((avg * 1.6) as usize + 8).min(MAX_PERIOD);
    let map = period_map(x, hop, max_lag).ok_or(NO_PITCH)?;
    let mut cycles = Vec::new();
    let len = x.len();
    let mut pos = if snap {
        rising_zero(x, 0, (avg as usize).min(len), 0).unwrap_or(0) as f64
    } else {
        0.0
    };
    loop {
        let t = period_along(&map, hop, pos).max(MIN_PERIOD as f64);
        let mut next = pos + t;
        if snap {
            let target = next.round() as usize;
            let reach = (t / 4.0) as usize;
            if let Some(z) = rising_zero(x, target.saturating_sub(reach), target + reach + 1, target) {
                if z as f64 > pos + MIN_PERIOD as f64 {
                    next = z as f64;
                }
            }
        }
        if next > len as f64 {
            break;
        }
        cycles.push((pos, next - pos));
        pos = next;
    }
    Ok(cycles)
}

const NO_PITCH: &str = "No steady pitch found: try an FFT mode, single cycle, or type a cycle length";

fn fft_frames(x: &[f32], n: usize) -> Result<Frames, &'static str> {
    let windows = (x.len() / n).max(1);
    let pick = spread(windows, MAX_FRAMES);
    let bins = (n / 2).min(FRAME / 2);
    let mut data = Vec::with_capacity(pick.len() * FRAME);
    let (mut re, mut im) = (vec![0.0f32; n], vec![0.0f32; n]);
    let (mut fr, mut fi) = (vec![0.0f32; FRAME], vec![0.0f32; FRAME]);
    for &w in &pick {
        for i in 0..n {
            let v = x.get(w * n + i).copied().unwrap_or(0.0);
            let hann = 0.5 - 0.5 * (core::f32::consts::TAU * i as f32 / n as f32).cos();
            re[i] = v * hann;
            im[i] = 0.0;
        }
        fft_in_place(&mut re, &mut im, false);
        fr.iter_mut().for_each(|v| *v = 0.0);
        fi.iter_mut().for_each(|v| *v = 0.0);
        for h in 1..bins {
            fr[h] = re[h];
            fi[h] = im[h];
            fr[FRAME - h] = re[h];
            fi[FRAME - h] = -im[h];
        }
        fft_in_place(&mut fr, &mut fi, true);
        data.extend_from_slice(&fr);
    }
    let mut dropped = Vec::new();
    if pick.len() < windows {
        dropped.push(format!("{} windows; {} kept, spread evenly", windows, pick.len()));
    }
    let notes = vec![format!("{} spectral frames of {} samples", pick.len(), n)];
    finish(data, pick.len(), Mode::Fft(n), notes, dropped, true)
}

/// Frame sizes a wavetable file without a `clm ` chunk is laid out in.
const TABLE_FRAME_SIZES: [usize; 5] = [256, 512, 1024, 2048, 4096];

/// Normalised correlation of `x` with itself `lag` samples later.
fn lag_correlation(x: &[f32], lag: usize) -> f64 {
    let (mut xy, mut xx, mut yy) = (0.0f64, 0.0f64, 0.0f64);
    for (a, b) in x.iter().zip(&x[lag..]) {
        let (a, b) = (*a as f64, *b as f64);
        xy += a * b;
        xx += a * a;
        yy += b * b;
    }
    if xx * yy > 0.0 {
        xy / (xx * yy).sqrt()
    } else {
        0.0
    }
}

/// The frame size of a wavetable file without a `clm ` chunk: the smallest standard size its length
/// is a whole number of at which the audio repeats (neighbouring frames alike, and far more alike than
/// half a frame apart), else one its pitch is (within 3 %), else 2048 when no pitch is found.
fn table_frame_size(x: &[f32]) -> Option<usize> {
    let fits: Vec<usize> = TABLE_FRAME_SIZES
        .iter()
        .copied()
        .filter(|&n| x.len() % n == 0 && x.len() / n >= 2)
        .collect();
    let repeats = |n: usize| {
        let c = lag_correlation(x, n);
        c >= 0.3 && c >= lag_correlation(x, n / 2) + 0.3
    };
    if let Some(n) = fits.iter().copied().find(|&n| repeats(n)) {
        return Some(n);
    }
    match average_period(x) {
        Some(p) => fits.into_iter().find(|&n| (p - n as f64).abs() <= 0.03 * n as f64),
        None => fits.into_iter().find(|&n| n == FRAME),
    }
}

/// Mono source at `rate` -> frames. `clm`: frame size declared by the file.
pub fn from_audio(x: &[f32], rate: u32, mode: Mode, clm: Option<usize>) -> Result<Frames, &'static str> {
    if x.is_empty() {
        return Err("The audio is empty");
    }
    let mut sized = None;
    let mode = match mode {
        Mode::Auto => match clm {
            Some(n) => Mode::Split(n),
            None if x.len() <= SINGLE_CYCLE_MAX => Mode::SingleCycle,
            None => {
                sized = table_frame_size(x);
                sized.map_or(Mode::PitchAverage, Mode::Split)
            }
        },
        m => m,
    };
    let rate_f = rate.max(1) as f64;
    match mode {
        Mode::Split(n) => {
            let mut cycles = fixed_cycles(x.len(), n as f64);
            let mut notes = vec![split_label(n)];
            if clm == Some(n) {
                notes[0] = format!("wavetable file: {}", notes[0]);
            } else if sized == Some(n) {
                notes[0] = format!("wavetable file (frame size from its length): {}", notes[0]);
            }
            if cycles.is_empty() {
                cycles.push((0.0, x.len() as f64));
                notes.push(format!("shorter than {} samples: read as one cycle", n));
            }
            cut(x, &cycles, mode, notes)
        }
        Mode::PitchAverage => {
            let p = average_period(x).ok_or(NO_PITCH)?.round().max(MIN_PERIOD as f64);
            let notes = vec![format!(
                "pitch average: {} ({:.1} Hz at this file's rate)",
                split_label(p as usize),
                rate_f / p
            )];
            cut(x, &fixed_cycles(x.len(), p), mode, notes)
        }
        Mode::Estimate => {
            let p = average_period(x).ok_or(NO_PITCH)?;
            let note = midi_of(rate_f / p).round().clamp(0.0, 127.0);
            let period = rate_f / hz(note);
            if !(MIN_PERIOD as f64..=x.len() as f64).contains(&period) {
                return Err(NO_PITCH);
            }
            let notes = vec![format!(
                "estimated {} ({:.2} Hz), {:.2} samples per cycle",
                note_name(note as u8),
                hz(note),
                period
            )];
            cut(x, &fixed_cycles(x.len(), period), mode, notes)
        }
        Mode::ZeroSnap | Mode::Follow => {
            let avg = average_period(x).ok_or(NO_PITCH)?;
            let cycles = dynamic(x, mode == Mode::ZeroSnap, avg)?;
            let notes = vec![format!(
                "{} cycles along the pitch, {:.1} samples on average",
                cycles.len(),
                avg
            )];
            cut(x, &cycles, mode, notes)
        }
        Mode::Fft(n) => fft_frames(x, n),
        Mode::SingleCycle | Mode::Auto => {
            let mut data = Vec::with_capacity(FRAME);
            read_periodic(x, &mut data);
            let notes = vec![format!("{} samples read as one cycle", x.len())];
            finish(data, 1, Mode::SingleCycle, notes, Vec::new(), false)
        }
    }
}

/// Several single-cycle sources -> one table, one frame each (at most `MAX_FRAMES`).
pub fn from_single_cycles(sources: &[Vec<f32>]) -> Result<Frames, &'static str> {
    let cycles: Vec<&Vec<f32>> = sources.iter().filter(|s| !s.is_empty()).collect();
    if cycles.is_empty() {
        return Err("The audio is empty");
    }
    let pick = spread(cycles.len(), MAX_FRAMES);
    let mut data = Vec::with_capacity(pick.len() * FRAME);
    for &i in &pick {
        read_periodic(cycles[i], &mut data);
    }
    let mut dropped = Vec::new();
    if pick.len() < cycles.len() {
        dropped.push(format!("{} files; {} kept as frames", cycles.len(), pick.len()));
    }
    let notes = vec![format!("{} single-cycle files, one frame each", pick.len())];
    finish(data, pick.len(), Mode::SingleCycle, notes, dropped, false)
}

/// Image -> one frame per pixel column (at most `MAX_FRAMES`, spread evenly), the column's
/// luminance top to bottom as the cycle (black silent, white loudest; offset removed).
pub fn from_image(img: &Image) -> Result<Frames, &'static str> {
    let pick = spread(img.width, MAX_FRAMES);
    let mut data = Vec::with_capacity(pick.len() * FRAME);
    let mut col = vec![0.0f32; img.height];
    for &x in &pick {
        for (y, v) in col.iter_mut().enumerate() {
            *v = img.at(x, y) as f32 / 255.0;
        }
        let mean = col.iter().sum::<f32>() / col.len() as f32;
        col.iter_mut().for_each(|v| *v -= mean);
        read_periodic(&col, &mut data);
    }
    let mut dropped = Vec::new();
    if pick.len() < img.width {
        dropped.push(format!(
            "image is {} pixels wide; {} columns kept, spread evenly",
            img.width,
            pick.len()
        ));
    }
    let notes = vec![format!("{} x {} image: one frame per column", img.width, img.height)];
    finish(data, pick.len(), Mode::SingleCycle, notes, dropped, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A smooth cycle (four harmonics) at phase `p` in 0..1.
    fn shape(p: f64, morph: f64) -> f32 {
        let t = core::f64::consts::TAU * p;
        (0.5 * t.sin() + 0.25 * (2.0 * t).sin() * morph + 0.15 * (3.0 * t + 0.3).cos() + 0.05 * (5.0 * t).sin()) as f32
    }

    fn cycles(period: f64, count: usize) -> Vec<f32> {
        let n = (period * count as f64) as usize;
        (0..n)
            .map(|i| {
                let c = i as f64 / period;
                shape(c.fract(), c.floor() / count as f64)
            })
            .collect()
    }

    fn max_err(a: &[f32], b: impl Fn(usize) -> f32) -> f32 {
        a.iter().enumerate().fold(0.0, |m, (i, v)| m.max((v - b(i)).abs()))
    }

    #[test]
    fn wavetable_file_frames_are_exact() {
        let src = cycles(2048.0, 8);
        let f = from_audio(&src, 44_100, Mode::Auto, Some(2048)).unwrap();
        assert_eq!(f.mode, Mode::Split(2048));
        assert_eq!(f.count, 8);
        for k in 0..8 {
            assert_eq!(f.frame(k), &src[k * FRAME..(k + 1) * FRAME]);
        }
    }

    // Tolerance: frames read band-limited from other cycle lengths match the analytic cycle to 1e-2.
    #[test]
    fn other_cycle_lengths_match_the_source_cycle() {
        for &(period, mode) in &[
            (1000.0, Mode::Split(1000)),
            (1000.0, Mode::PitchAverage),
            (3000.0, Mode::Split(3000)),
        ] {
            let src = cycles(period, 12);
            let f = from_audio(&src, 44_100, mode, None).unwrap();
            assert_eq!(f.count, 12, "{:?}", mode);
            for k in [1, 5, 10] {
                let morph = k as f64 / 12.0;
                let err = max_err(f.frame(k), |i| shape(i as f64 / FRAME as f64, morph));
                assert!(err < 1e-2, "{:?} frame {} error {}", mode, k, err);
            }
        }
    }

    #[test]
    fn engine_table_frame_matches_its_source_cycle() {
        let src = cycles(2048.0, 16);
        let f = from_audio(&src, 44_100, Mode::Split(2048), None).unwrap();
        let t = f.engine_table();
        assert_eq!(t.len(), 16 * 1024);
        for k in [0, 7, 15] {
            let morph = k as f64 / 16.0;
            let err = max_err(&t[k * 1024..(k + 1) * 1024], |i| shape(i as f64 / 1024.0, morph));
            assert!(err < 1e-3, "frame {} error {}", k, err);
        }
    }

    #[test]
    fn estimate_and_dynamic_modes_find_the_cycle() {
        // 220 Hz (A2) at 44.1 kHz: 200.45 samples per cycle
        let period = 44_100.0 / 220.0;
        let src = cycles(period, 200);
        let e = from_audio(&src, 44_100, Mode::Estimate, None).unwrap();
        assert!(e.notes[0].contains("A2"), "{:?}", e.notes);
        for mode in [Mode::Follow, Mode::ZeroSnap] {
            let f = from_audio(&src, 44_100, mode, None).unwrap();
            assert!(f.count > 150 && f.count <= 200, "{:?} {}", mode, f.count);
            let err = max_err(f.frame(0), |i| shape(i as f64 / FRAME as f64, 0.0));
            if mode == Mode::Follow {
                assert!(err < 0.05, "{:?} error {}", mode, err);
            }
        }
    }

    #[test]
    fn auto_reads_a_table_file_without_clm_at_its_frame_size() {
        let wav = crate::wav::decode(include_bytes!("../../../../docs/packs/akwf-analog/011-square-1.wav")).unwrap();
        let f = from_audio(&wav.pcm, wav.sample_rate, Mode::Auto, None).unwrap();
        assert_eq!((f.mode, f.count), (Mode::Split(512), 16), "{:?}", f.notes);
        for &(n, frames) in &[(2048usize, 8usize), (1024, 6), (256, 32)] {
            let src = cycles(n as f64, frames);
            let f = from_audio(&src, 44_100, Mode::Auto, None).unwrap();
            assert_eq!((f.mode, f.count), (Mode::Split(n), frames));
        }
        let off = cycles(1000.0, 12);
        assert_eq!(
            from_audio(&off, 44_100, Mode::Auto, None).unwrap().mode,
            Mode::PitchAverage
        );
    }

    #[test]
    fn fft_single_cycle_and_limits() {
        let src = cycles(512.0, 600);
        let f = from_audio(&src, 44_100, Mode::Fft(1024), None).unwrap();
        assert_eq!(f.count, 256);
        assert!(!f.dropped.is_empty());
        let one = cycles(700.0, 1);
        let s = from_audio(&one, 44_100, Mode::Auto, None).unwrap();
        assert_eq!((s.mode, s.count), (Mode::SingleCycle, 1));
        let err = max_err(s.frame(0), |i| shape(i as f64 / FRAME as f64, 0.0));
        assert!(err < 1e-2, "single cycle error {}", err);
        assert!(from_audio(&vec![0.0; 9000], 44_100, Mode::Split(1000), None).is_err());
        assert!(from_audio(&[], 44_100, Mode::Auto, None).is_err());
        let multi = from_single_cycles(&[cycles(600.0, 1), cycles(2048.0, 1)]).unwrap();
        assert_eq!(multi.count, 2);
        assert_eq!(multi.frame(1), &cycles(2048.0, 1)[..]);
    }

    #[test]
    fn image_columns_become_frames() {
        let img = Image {
            width: 3,
            height: 8,
            luma: (0..24).map(|i| ((i / 3) * 30 + (i % 3) * 10) as u8).collect(),
        };
        let f = from_image(&img).unwrap();
        assert_eq!(f.count, 3);
        let flat = Image {
            width: 2,
            height: 2,
            luma: vec![40; 4],
        };
        assert!(from_image(&flat).is_err());
        assert_eq!(Mode::from_code(7, 0), Mode::Fft(1024));
        assert_eq!(Mode::from_code(10, 1349), Mode::Split(1349));
        assert_eq!(Mode::from_code(10, 0), Mode::Auto);
    }
}
