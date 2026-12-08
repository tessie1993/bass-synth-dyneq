//! A multisample instrument from an SFZ file and the audio it names: the engine's zone table
//! (`bass_synth_dsp::multisample::Zone::from_record`), one entry per distinct sample, and what was read
//! differently or left out. Samples are decoded once here for their length, channels, root and loop,
//! then again one at a time as the import hands each over, so no more than one decoded sample is held.

use super::audio::{self, Audio};
use super::sfz::{self, KeyCenter, LoopMode, Region};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use bass_synth_dsp::multisample::{MAX_INSTRUMENT_BYTES, MAX_SAMPLES, MAX_ZONES, ZONE_FLOATS};

/// A sample the instrument plays.
#[derive(Clone, Debug, PartialEq)]
pub struct SamplePlan {
    pub path: String,
    pub frames: usize,
    pub channels: usize,
    pub rate: u32,
    /// Every value is a 16-bit step: the engine keeps it as 16-bit.
    pub int16: bool,
}

impl SamplePlan {
    pub fn bytes(&self) -> usize {
        self.frames * self.channels * if self.int16 { 2 } else { 4 }
    }
}

#[derive(Debug, Default)]
pub struct Plan {
    /// `ZONE_FLOATS` per zone.
    pub zones: Vec<f32>,
    pub samples: Vec<SamplePlan>,
    pub notes: Vec<String>,
    pub dropped: Vec<String>,
    /// Identity of the instrument: the zone table and every sample file's bytes.
    pub hash: u64,
}

impl Plan {
    pub fn zone_count(&self) -> usize {
        self.zones.len() / ZONE_FLOATS
    }

    pub fn bytes(&self) -> usize {
        self.samples.iter().map(SamplePlan::bytes).sum()
    }

    pub fn seconds(&self) -> f64 {
        self.samples
            .iter()
            .map(|s| s.frames as f64 / s.rate.max(1) as f64)
            .sum()
    }
}

fn fnv(h: u64, b: &[u8]) -> u64 {
    b.iter().fold(h, |h, &c| (h ^ c as u64).wrapping_mul(0x100_0000_01b3))
}

/// Whether every value of the decoded audio is an exact 16-bit step.
pub fn is_int16(a: &Audio) -> bool {
    a.data.iter().flatten().all(|v| {
        let x = *v * 32768.0;
        x == x.round() && (-32768.0..=32767.0).contains(&x)
    })
}

/// Interleaved frames of the kept channels.
pub fn interleave(a: &Audio) -> Vec<f32> {
    let ch = a.data.len().max(1);
    let mut out = vec![0.0; a.frames() * ch];
    for (c, data) in a.data.iter().enumerate() {
        for (i, v) in data.iter().enumerate() {
            out[i * ch + c] = *v;
        }
    }
    out
}

/// Plans the instrument of the SFZ at `path` (`text`); `open` reads any file of the imported tree.
pub fn plan(path: &str, text: &str, open: sfz::Open<'_>) -> Result<Plan, String> {
    let parsed = sfz::read(path, text, &mut *open);
    let mut p = Plan {
        notes: parsed.notes.clone(),
        ..Plan::default()
    };
    if !parsed.unsupported.is_empty() {
        p.dropped
            .push(format!("not supported, ignored: {}", parsed.unsupported.join(", ")));
    }
    if parsed.regions.is_empty() {
        return Err("The SFZ file has no regions with a sample this import can play".to_string());
    }
    let (paths, index) = sfz::sample_table(&parsed.regions);
    // Each sample once: its metadata, or why it is left out
    let mut meta: Vec<Option<(SamplePlan, Option<u8>, Option<(u32, u32)>)>> = Vec::with_capacity(paths.len());
    let mut hash = fnv(0xcbf2_9ce4_8422_2325, text.as_bytes());
    let mut total = 0usize;
    let (mut missing, mut over) = (Vec::new(), 0usize);
    for (i, sp) in paths.iter().enumerate() {
        if i >= MAX_SAMPLES {
            over += 1;
            meta.push(None);
            continue;
        }
        let Some(bytes) = open(sp) else {
            missing.push(sp.clone());
            meta.push(None);
            continue;
        };
        let a = match audio::decode(&bytes) {
            Ok(a) => a,
            Err(e) => {
                p.dropped.push(format!("{}: {}", sp, e));
                meta.push(None);
                continue;
            }
        };
        if a.truncated {
            p.dropped
                .push(format!("{}: audio after {:.1} s not read", sp, a.seconds()));
        }
        let plan = SamplePlan {
            path: sp.clone(),
            frames: a.frames(),
            channels: a.data.len().clamp(1, 2),
            rate: a.rate,
            int16: is_int16(&a),
        };
        if total + plan.bytes() > MAX_INSTRUMENT_BYTES {
            over += 1;
            meta.push(None);
            continue;
        }
        total += plan.bytes();
        hash = fnv(hash, &bytes);
        meta.push(Some((plan, a.root, a.loops)));
    }
    if !missing.is_empty() {
        let shown: Vec<&str> = missing.iter().take(8).map(String::as_str).collect();
        let more = if missing.len() > 8 {
            format!(" and {} more", missing.len() - 8)
        } else {
            String::new()
        };
        p.dropped.push(format!(
            "{} sample{} not in the imported files (their zones are left out): {}{}",
            missing.len(),
            if missing.len() == 1 { "" } else { "s" },
            shown.join(", "),
            more
        ));
    }
    if over > 0 {
        p.dropped.push(format!(
            "{} sample{} left out: an instrument holds at most {} MB of audio and {} samples",
            over,
            if over == 1 { "" } else { "s" },
            MAX_INSTRUMENT_BYTES >> 20,
            MAX_SAMPLES
        ));
    }
    // Engine sample index of each kept sample
    let mut engine_index = vec![usize::MAX; meta.len()];
    for (i, m) in meta.iter_mut().enumerate() {
        if let Some((sp, _, _)) = m {
            engine_index[i] = p.samples.len();
            p.samples.push(sp.clone());
        }
    }
    let mut zones_over = 0;
    for (r, &si) in parsed.regions.iter().zip(&index) {
        let Some((sp, root, loops)) = &meta[si] else {
            continue;
        };
        if p.zone_count() >= MAX_ZONES {
            zones_over += 1;
            continue;
        }
        p.zones
            .extend(record(r, engine_index[si], sp, *root, *loops, &mut p.notes));
    }
    if zones_over > 0 {
        p.dropped
            .push(format!("{zones_over} regions after the first {MAX_ZONES} left out"));
    }
    if p.zones.is_empty() {
        return Err("None of the instrument's samples could be read".to_string());
    }
    for v in &p.zones {
        hash = fnv(hash, &v.to_le_bytes());
    }
    p.hash = hash;
    Ok(p)
}

fn note_once(notes: &mut Vec<String>, s: String) {
    if !notes.contains(&s) {
        notes.push(s);
    }
}

/// One region as an engine zone record.
fn record(
    r: &Region,
    sample: usize,
    sp: &SamplePlan,
    root: Option<u8>,
    loops: Option<(u32, u32)>,
    notes: &mut Vec<String>,
) -> [f32; ZONE_FLOATS] {
    let keycenter = match r.keycenter {
        KeyCenter::Note(k) => k,
        KeyCenter::FromSample => {
            if root.is_none() {
                note_once(
                    notes,
                    "pitch_keycenter=sample on a file without a root note: MIDI 0, as the format defines".to_string(),
                );
            }
            root.unwrap_or(0)
        }
    };
    let mode = r.loop_mode.unwrap_or(if loops.is_some() {
        LoopMode::Continuous
    } else {
        LoopMode::NoLoop
    });
    let ls = r.loop_start.or(loops.map(|l| l.0)).unwrap_or(0);
    let le = r.loop_end.or(loops.map(|l| l.1));
    let looped = matches!(mode, LoopMode::Continuous | LoopMode::Sustain);
    if looped && le.is_none() {
        note_once(
            notes,
            "a loop mode without loop points (in the file or the SFZ) plays without a loop".to_string(),
        );
    }
    if r.offset as usize >= sp.frames {
        note_once(
            notes,
            "a region whose offset is past its sample's end is silent".to_string(),
        );
    }
    let e = &r.ampeg;
    [
        r.lokey as f32,
        r.hikey as f32,
        r.lovel as f32,
        r.hivel as f32,
        keycenter as f32,
        r.transpose as f32,
        r.tune as f32,
        r.volume,
        r.pan,
        sample as f32,
        r.offset as f32,
        // inclusive in the file, exclusive in the engine; 0 plays to the sample's end
        r.end.map_or(0.0, |x| x as f32 + 1.0),
        mode as u8 as f32,
        ls as f32,
        le.map_or(0.0, |x| x as f32 + 1.0),
        e[0],
        e[1],
        e[2],
        e[3],
        e[4],
        e[5],
        r.seq_length as f32,
        r.seq_position as f32,
        r.lorand,
        r.hirand,
        r.amp_veltrack,
    ]
}

/// The interleaved frames of a planned sample from its file.
pub fn sample_pcm(bytes: &[u8], sp: &SamplePlan) -> Result<Vec<f32>, &'static str> {
    let a = audio::decode(bytes)?;
    if a.frames() != sp.frames || a.data.len().clamp(1, 2) != sp.channels {
        return Err("The sample changed while it was imported");
    }
    Ok(interleave(&a))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// 16-bit PCM WAV with an optional sampler chunk (root, one loop start..end inclusive).
    pub(crate) fn wav16(chans: &[&[f32]], rate: u32, root: Option<u8>, lp: Option<(u32, u32)>) -> Vec<u8> {
        let ch = chans.len();
        let frames = chans[0].len();
        let mut body = Vec::new();
        let chunk = |out: &mut Vec<u8>, id: &[u8], data: &[u8]| {
            out.extend_from_slice(id);
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(data);
        };
        let mut fmt = Vec::new();
        fmt.extend_from_slice(&1u16.to_le_bytes());
        fmt.extend_from_slice(&(ch as u16).to_le_bytes());
        fmt.extend_from_slice(&rate.to_le_bytes());
        fmt.extend_from_slice(&(rate * 2 * ch as u32).to_le_bytes());
        fmt.extend_from_slice(&((2 * ch) as u16).to_le_bytes());
        fmt.extend_from_slice(&16u16.to_le_bytes());
        chunk(&mut body, b"fmt ", &fmt);
        if root.is_some() || lp.is_some() {
            let mut smpl = vec![0u8; 60];
            smpl[12..16].copy_from_slice(&(root.unwrap_or(60) as u32).to_le_bytes());
            if let Some((s, e)) = lp {
                smpl[28..32].copy_from_slice(&1u32.to_le_bytes());
                smpl[44..48].copy_from_slice(&s.to_le_bytes());
                smpl[48..52].copy_from_slice(&e.to_le_bytes());
            }
            chunk(&mut body, b"smpl", &smpl);
        }
        let mut data = Vec::new();
        for i in 0..frames {
            for c in chans {
                data.extend_from_slice(&((c[i] * 32768.0).round().clamp(-32768.0, 32767.0) as i16).to_le_bytes());
            }
        }
        chunk(&mut body, b"data", &data);
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&((body.len() + 4) as u32).to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(&body);
        out
    }

    #[test]
    fn an_sfz_becomes_zones_over_its_samples_with_the_file_loop_and_root() {
        let a = wav16(&[&[0.25; 100]], 44_100, Some(57), Some((10, 89)));
        let b = wav16(&[&[0.5; 50], &[-0.5; 50]], 48_000, None, None);
        let mut open = |p: &str| match p {
            "Inst/a.wav" => Some(a.clone()),
            "Inst/b.wav" => Some(b.clone()),
            _ => None,
        };
        let text = "<region> sample=a.wav pitch_keycenter=sample hikey=59\n\
                    <region> sample=b.wav lokey=60 end=39 loop_mode=one_shot volume=-6\n\
                    <region> sample=a.wav lokey=70 loop_mode=no_loop\n<region> sample=gone.wav";
        let p = plan("Inst/i.sfz", text, &mut open).unwrap();
        assert_eq!(p.zone_count(), 3);
        assert_eq!(p.samples.len(), 2);
        assert!(p.samples.iter().all(|s| s.int16), "16-bit files stay 16-bit");
        assert_eq!((p.samples[1].channels, p.samples[1].rate), (2, 48_000));
        assert_eq!(p.bytes(), 200 + 200);
        let z = |i: usize| &p.zones[i * ZONE_FLOATS..(i + 1) * ZONE_FLOATS];
        // root from the sampler chunk; the file's loop, continuous, end frame made exclusive
        assert_eq!(&z(0)[..5], &[0.0, 59.0, 1.0, 127.0, 57.0]);
        assert_eq!(&z(0)[12..15], &[2.0, 10.0, 90.0]);
        assert_eq!((z(1)[7], z(1)[9], z(1)[11], z(1)[12]), (-6.0, 1.0, 40.0, 1.0));
        assert_eq!((z(2)[9], z(2)[12]), (0.0, 0.0));
        assert!(p.dropped.iter().any(|d| d.contains("gone.wav")), "{:?}", p.dropped);
        let pcm = sample_pcm(&b, &p.samples[1]).unwrap();
        assert_eq!(&pcm[..4], &[0.5, -0.5, 0.5, -0.5]);
        let again = plan("Inst/i.sfz", text, &mut open).unwrap();
        assert_eq!(again.hash, p.hash, "the same files are the same instrument");
        assert!(plan("Inst/i.sfz", "<region> sample=gone.wav", &mut open).is_err());
    }

    fn instrument(text: &str) -> bass_synth_dsp::multisample::Instruments {
        let w = |v: f32| wav16(&[&[v; 100]], 48_000, None, None);
        let (a, b, c) = (w(0.1), w(0.2), w(0.3));
        let mut open = |p: &str| match p {
            "RR/a.wav" => Some(a.clone()),
            "RR/b.wav" => Some(b.clone()),
            "RR/c.wav" => Some(c.clone()),
            _ => None,
        };
        let p = plan("RR/rr.sfz", text, &mut open).unwrap();
        let mut ins = bass_synth_dsp::multisample::Instruments::default();
        assert_eq!(ins.begin(0, &p.zones, p.samples.len(), "RR", p.hash), p.zone_count());
        ins
    }

    #[test]
    fn round_robins_play_one_alternate_per_note_in_order() {
        let ins = instrument(
            "<group> seq_length=3 key=60\n<region> sample=a.wav seq_position=1\n\
             <region> sample=b.wav seq_position=2\n<region> sample=c.wav seq_position=3\n\
             <group> key=62\n<region> sample=a.wav",
        );
        let inst = ins.get(0).unwrap();
        let mut out = [0u16; bass_synth_dsp::multisample::MAX_LAYERS];
        let picked: Vec<u16> = (0..7)
            .map(|_| {
                assert_eq!(inst.pick_note(60, 100, 0.3, &mut out), 1, "one alternate per note");
                out[0]
            })
            .collect();
        assert_eq!(picked, [0, 1, 2, 0, 1, 2, 0]);
        assert_eq!(
            inst.pick_note(62, 100, 0.3, &mut out),
            1,
            "a region without a sequence plays every note"
        );
        assert_eq!(out[0], 3);
    }

    #[test]
    fn lorand_and_hirand_choose_one_region_per_draw() {
        let ins = instrument("<region> sample=a.wav lorand=0 hirand=0.5\n<region> sample=b.wav lorand=0.5 hirand=1");
        let inst = ins.get(0).unwrap();
        let mut out = [0u16; bass_synth_dsp::multisample::MAX_LAYERS];
        for (rand, zone) in [(0.0, 0), (0.49, 0), (0.5, 1), (0.99, 1)] {
            assert_eq!(inst.pick_note(60, 100, rand, &mut out), 1, "draw {rand}");
            assert_eq!(out[0], zone, "draw {rand}");
        }
    }

    #[test]
    fn sfz_velocity_tracking_reaches_the_zones_and_the_knob_overrides_it() {
        use bass_synth_dsp::multisample::MsParams;
        let ins = instrument(
            "<region> sample=a.wav\n<region> sample=b.wav amp_veltrack=0\n<region> sample=c.wav amp_veltrack=-100",
        );
        let z = &ins.get(0).unwrap().zones;
        assert!(
            (z[0].vel_gain(0.5) - 0.25).abs() < 1e-6,
            "SFZ default: velocity squared"
        );
        assert_eq!(z[0].vel_gain(1.0), 1.0);
        assert_eq!(z[1].vel_gain(0.2), 1.0);
        assert!(z[2].vel_gain(1.0) < 1e-6 && z[2].vel_gain(0.0) == 1.0, "inverted");
        let knob = MsParams {
            vel_track: 0.5,
            ..MsParams::default()
        };
        assert!(
            (knob.zone_vel_gain(&z[1], 0.5) - 0.625).abs() < 1e-6,
            "VEL TRACK up overrides the zone"
        );
        assert!((MsParams::default().zone_vel_gain(&z[0], 0.5) - 0.25).abs() < 1e-6);
    }
}
