//! Tuning files: `.tun` (`[Tuning]` integer cents or `[Exact Tuning]` with `BaseFreq`, every note
//! relative to MIDI note 0) and `.scl` scales (cents or ratios), mapped with the scale root on
//! MIDI 60 at its equal-tempered pitch. The result is each MIDI note's offset in semitones from
//! equal temperament.

use super::note::{hz, midi_of};
use alloc::string::String;
use alloc::vec::Vec;
use alloc::{format, vec};

pub const NOTES: usize = 128;
/// Largest offset kept, in semitones either way.
pub const MAX_OFFSET: f32 = 64.0;
const MAX_TEXT: usize = 1 << 20;
const MAX_DEGREES: usize = 1024;
const NOTE0_HZ: f64 = 8.175_798_915_643_707;
const BAD: &str = "Not a tuning file this synth reads";

pub struct Tuning {
    /// Semitones each MIDI note sits above (or below) its equal-tempered pitch.
    pub offsets: Vec<f32>,
    pub notes: Vec<String>,
}

/// True when the bytes read as a `.tun` file.
pub fn looks_like_tun(b: &[u8]) -> bool {
    b.len() <= MAX_TEXT && {
        let t = String::from_utf8_lossy(&b[..b.len().min(4096)]).to_ascii_lowercase();
        t.contains("[tuning]") || t.contains("[exact tuning]")
    }
}

fn finish(cents_of: impl Fn(usize) -> f64, base_hz: f64, notes: &mut Vec<String>) -> Vec<f32> {
    let mut clamped = 0;
    let offsets = (0..NOTES)
        .map(|n| {
            let f = base_hz * (cents_of(n) / 1200.0).exp2();
            let off = if f.is_finite() && f > 0.0 {
                midi_of(f) - n as f64
            } else {
                0.0
            };
            let v = (off as f32).clamp(-MAX_OFFSET, MAX_OFFSET);
            if v != off as f32 {
                clamped += 1;
            }
            v
        })
        .collect();
    if clamped > 0 {
        notes.push(format!(
            "{} notes beyond {} semitones were limited",
            clamped, MAX_OFFSET
        ));
    }
    offsets
}

fn tun(text: &str) -> Result<Tuning, &'static str> {
    let mut section = String::new();
    let mut coarse: Vec<Option<f64>> = vec![None; NOTES];
    let mut exact: Vec<Option<f64>> = vec![None; NOTES];
    let mut base = NOTE0_HZ;
    let mut seen = false;
    for line in text.lines() {
        let line = line.split(';').next().unwrap_or("").trim();
        if line.starts_with('[') {
            section = line.to_ascii_lowercase();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim();
        let tuning = section == "[tuning]";
        let precise = section == "[exact tuning]";
        if !tuning && !precise {
            continue;
        }
        if precise && key == "basefreq" {
            base = value
                .parse::<f64>()
                .ok()
                .filter(|f| f.is_finite() && *f > 0.0)
                .ok_or(BAD)?;
            continue;
        }
        let Some(n) = key
            .strip_prefix("note")
            .map(str::trim)
            .and_then(|k| k.parse::<usize>().ok())
        else {
            continue;
        };
        if n >= NOTES {
            continue;
        }
        let cents = value.parse::<f64>().ok().filter(|c| c.is_finite()).ok_or(BAD)?;
        seen = true;
        if precise {
            exact[n] = Some(cents);
        } else {
            coarse[n] = Some(cents);
        }
    }
    if !seen {
        return Err(BAD);
    }
    let use_exact = exact.iter().any(Option::is_some);
    let mut notes = Vec::new();
    let offsets = finish(
        |n| {
            let v = if use_exact { exact[n] } else { coarse[n] };
            v.unwrap_or(100.0 * n as f64)
        },
        if use_exact { base } else { NOTE0_HZ },
        &mut notes,
    );
    Ok(Tuning { offsets, notes })
}

/// One `.scl` pitch line -> cents (a value with a dot is cents, otherwise a ratio or a whole number).
fn scl_pitch(s: &str) -> Option<f64> {
    let tok = s.split_whitespace().next()?;
    let c = if tok.contains('.') {
        tok.parse::<f64>().ok()?
    } else {
        let (a, b) = tok.split_once('/').unwrap_or((tok, "1"));
        let (a, b) = (a.parse::<f64>().ok()?, b.parse::<f64>().ok()?);
        if !(a > 0.0 && b > 0.0) {
            return None;
        }
        1200.0 * (a / b).log2()
    };
    c.is_finite().then_some(c)
}

fn scl(text: &str) -> Result<Tuning, &'static str> {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.starts_with('!'));
    let _description = lines.next().ok_or(BAD)?;
    let count = lines
        .next()
        .and_then(|l| l.split_whitespace().next())
        .and_then(|c| c.parse::<usize>().ok())
        .filter(|c| (1..=MAX_DEGREES).contains(c))
        .ok_or(BAD)?;
    let pitches: Vec<f64> = lines
        .take(count)
        .map(scl_pitch)
        .collect::<Option<Vec<f64>>>()
        .ok_or(BAD)?;
    if pitches.len() != count {
        return Err(BAD);
    }
    let period = pitches[count - 1];
    if period <= 0.0 {
        return Err(BAD);
    }
    let mut degrees = Vec::with_capacity(count);
    degrees.push(0.0);
    degrees.extend_from_slice(&pitches[..count - 1]);
    let mut notes = vec![format!("{}-note scale, root on C3 (MIDI 60)", count)];
    let root_hz = hz(60.0);
    let offsets = finish(
        |n| {
            let d = n as i64 - 60;
            let oct = d.div_euclid(count as i64) as f64;
            let deg = d.rem_euclid(count as i64) as usize;
            oct * period + degrees[deg]
        },
        root_hz,
        &mut notes,
    );
    Ok(Tuning { offsets, notes })
}

/// A `.tun` or `.scl` file (chosen by its text, then its extension).
pub fn read(b: &[u8], path: &str) -> Result<Tuning, &'static str> {
    if b.len() > MAX_TEXT {
        return Err("Tuning file is too large");
    }
    let text = String::from_utf8_lossy(b);
    if looks_like_tun(b) {
        return tun(&text);
    }
    if super::ext_of(path) == "scl" {
        return scl(&text);
    }
    Err(BAD)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_temperament_is_all_zero() {
        let mut t = String::from("[Tuning]\n");
        for n in 0..128 {
            t.push_str(&format!("note {}={}\n", n, n * 100));
        }
        let r = read(t.as_bytes(), "et.tun").unwrap();
        assert!(r.offsets.iter().all(|o| o.abs() < 1e-4));
    }

    #[test]
    fn exact_tuning_overrides_and_base_freq_shifts() {
        let t = "; comment\n[Tuning]\nnote 69=6900\n[Exact Tuning]\nBaseFreq=16.351597831287414\nnote 60 = 6050.0\n";
        let r = read(t.as_bytes(), "x.tun").unwrap();
        // base one octave up: every note 12 semitones high, note 60 half a semitone more
        assert!((r.offsets[60] - 12.5).abs() < 1e-3);
        assert!((r.offsets[61] - 12.0).abs() < 1e-3);
    }

    #[test]
    fn scale_maps_root_to_c3() {
        let t = "! comment\nQuarter-comma meantone\n 3\n!\n 400.0\n 3/2\n 2/1\n";
        let r = read(t.as_bytes(), "mean.scl").unwrap();
        assert!(r.offsets[60].abs() < 1e-4);
        // degree 1 (400 cents) on MIDI 61, an equal-tempered C#: +3 semitones
        assert!((r.offsets[61] - 3.0).abs() < 1e-3);
        // 3/2 on MIDI 62 = 701.955 cents vs 200
        assert!((r.offsets[62] - 5.01955).abs() < 1e-3);
        // next period on MIDI 63: 1200 cents vs 300
        assert!((r.offsets[63] - 9.0).abs() < 1e-3);
        // a period below the root on MIDI 57, an equal-tempered A
        assert!((r.offsets[57] + 9.0).abs() < 1e-3);
    }

    #[test]
    fn bad_files_fail() {
        assert!(read(b"[Tuning]\nnote 1=abc\n", "a.tun").is_err());
        assert!(read(b"hello", "a.tun").is_err());
        assert!(read(b"desc\n0\n", "a.scl").is_err());
        assert!(read(b"desc\n2\n100.0\n", "a.scl").is_err());
        assert!(read(b"desc\n1\n-3/2\n", "a.scl").is_err());
        let huge = vec![b' '; MAX_TEXT + 1];
        assert!(read(&huge, "a.scl").is_err());
    }
}
