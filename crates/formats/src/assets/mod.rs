//! User content other than presets: audio as wavetables, samples and noises, images as wavetables,
//! LFO shape files and tuning files. `sniff` decides what a file holds from its bytes and name;
//! every decoder bounds-checks the untrusted bytes, caps what it allocates and never panics.

extern crate std;

pub mod audio;
pub mod batch;
pub mod flac;
pub mod instrument;
pub mod instrument_store;
pub mod note;
pub mod pitch;
pub mod png;
pub mod resolve;
pub mod sfz;
pub mod shape;
pub mod tuning;
pub mod wavetable;

use crate::preset;
use alloc::string::String;

/// What a file holds, as far as the router is concerned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A preset or LFO shape the preset importer reads.
    Preset,
    /// A zip archive.
    Archive,
    /// LFO shape file without the older shape magic.
    PlainShape,
    /// WAV, AIFF or FLAC audio.
    Audio,
    /// PNG image (a wavetable).
    Image,
    /// `.tun` or `.scl` tuning file.
    Tuning,
    /// Standard MIDI file (a clip).
    Midi,
    /// SFZ multisample instrument (`.sfz`), or a part one includes (`.sfzh`).
    Instrument,
    /// `<name>.txt` / `FolderInfo.txt` cycle-length override for audio imported as a wavetable.
    Override,
    /// A file of the reference instrument whose contents have no published layout; reported with
    /// what its container holds.
    Reference(RefKind),
    /// Recognised, but not something this synth can read; the text says why.
    Unreadable(&'static str),
}

/// Reference files the importer recognises but cannot map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefKind {
    /// `.XferArp` (found in the reference's Arp Patterns folder).
    ArpPattern,
    /// `.XferArpBank`.
    ArpBank,
    /// `.XferClip` / `.XferClipBank` (names given by third parties for saved clip banks).
    ClipBank,
    /// `.SerumPack` that is not a zip archive.
    Pack,
    /// Any other newer container whose header names a type the preset importer does not map.
    Other,
}

fn ref_kind(ext: &str) -> Option<RefKind> {
    match ext {
        "xferarp" => Some(RefKind::ArpPattern),
        "xferarpbank" => Some(RefKind::ArpBank),
        "xferclip" | "xferclipbank" => Some(RefKind::ClipBank),
        "serumpack" => Some(RefKind::Pack),
        _ => None,
    }
}

pub(crate) fn ext_of(path: &str) -> String {
    let base = path.rsplit(['/', '\\']).next().unwrap_or("");
    base.rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default()
}

/// The reference instrument does not load SoundFont 2 files either; its manual points to converters.
const SF2: &str = "SoundFont 2 files are not loaded directly: convert the .sf2 to .sfz with a SoundFont converter, then import the .sfz with its samples";
const COMPRESSED: &str = "Compressed audio (MP3, OGG, AAC) is not decoded here: convert it to WAV, AIFF or FLAC";

/// Chooses what a file holds from its first bytes, then its name. `None`: not a file any importer reads.
pub fn sniff(b: &[u8], path: &str) -> Option<Kind> {
    let ext = ext_of(path);
    if preset::zip::is_zip(b) {
        return Some(Kind::Archive);
    }
    if b.len() >= 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WAVE" {
        return Some(Kind::Audio);
    }
    if b.len() >= 12 && &b[0..4] == b"FORM" && (&b[8..12] == b"AIFF" || &b[8..12] == b"AIFC") {
        return Some(Kind::Audio);
    }
    if b.starts_with(b"fLaC") {
        return Some(Kind::Audio);
    }
    if b.starts_with(&png::SIGNATURE) {
        return Some(Kind::Image);
    }
    if b.starts_with(b"MThd") {
        return Some(Kind::Midi);
    }
    let header_type = preset::container_type(b);
    match (ref_kind(&ext), header_type.as_deref()) {
        (_, Some(t)) if preset::is_mapped_type(t) => {}
        (Some(k), _) => return Some(Kind::Reference(k)),
        (None, Some(_)) => return Some(Kind::Reference(RefKind::Other)),
        (None, None) => {}
    }
    match ext.as_str() {
        "sfz" | "sfzh" => return Some(Kind::Instrument),
        "sf2" => return Some(Kind::Unreadable(SF2)),
        "mp3" | "ogg" | "oga" | "m4a" | "aac" | "opus" => return Some(Kind::Unreadable(COMPRESSED)),
        "shp" if !b.starts_with(b"SERUMSHP") => return Some(Kind::PlainShape),
        "tun" | "scl" => return Some(Kind::Tuning),
        "txt" => return Some(Kind::Override),
        _ => {}
    }
    if preset::detect(b, path).is_some() {
        return Some(Kind::Preset);
    }
    if tuning::looks_like_tun(b) {
        return Some(Kind::Tuning);
    }
    None
}

/// Wavetable audio embedded in a preset (a wavetable WAV or any audio file) -> its frames, kept at
/// their count (`wavetable::FRAME` samples each): the file's frame size when it declares one, else
/// the automatic mode. `right` takes the right channel of a stereo file (OSC B).
pub fn embedded_wavetable(bytes: &[u8], right: bool) -> Result<wavetable::Frames, &'static str> {
    let a = audio::decode(bytes)?;
    wavetable::from_audio(a.channel(right), a.rate, wavetable::Mode::Auto, a.clm)
}

/// Raw float frames of `frame_len` samples each (no file header) -> its frames, kept at their count.
pub fn embedded_frames(pcm: &[f32], frame_len: usize) -> Result<wavetable::Frames, &'static str> {
    if frame_len == 0 {
        return Err("Wavetable frame size is zero");
    }
    let count = (pcm.len() / frame_len).min(wavetable::MAX_FRAMES);
    if count == 0 {
        return Err("Wavetable is shorter than one frame");
    }
    wavetable::from_audio(
        &pcm[..count * frame_len],
        44_100,
        wavetable::Mode::Split(frame_len),
        None,
    )
}

/// Noise audio embedded in a preset -> (channels, sample rate), at most `batch::NOISE_MAX_FRAMES`
/// frames, the first two channels.
pub fn embedded_noise(bytes: &[u8]) -> Result<(alloc::vec::Vec<alloc::vec::Vec<f32>>, u32), &'static str> {
    let a = audio::decode_max(bytes, batch::NOISE_MAX_FRAMES)?;
    Ok((a.data, a.rate))
}

/// True for the compressed-audio refusal, which the page answers by decoding the file itself.
pub fn is_compressed_refusal(message: &str) -> bool {
    message == COMPRESSED
}

/// JSON number (finite; others print as 0).
pub(crate) fn num(v: f64) -> String {
    preset::js_num(if v.is_finite() { v } else { 0.0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sniffs_by_content_before_name() {
        let wav = audio::tests::wav_bytes(&[&[0.0, 0.5]], 44_100, None, None);
        assert_eq!(sniff(&wav, "x.bin"), Some(Kind::Audio));
        assert_eq!(sniff(b"MThd\0\0\0\x06", "clip.dat"), Some(Kind::Midi));
        assert_eq!(sniff(&png::SIGNATURE, "a"), Some(Kind::Image));
        assert_eq!(sniff(b"fLaC....", "a.wav"), Some(Kind::Audio));
        assert_eq!(sniff(b"anything", "My Shape.shp"), Some(Kind::PlainShape));
        assert_eq!(sniff(b"SERUMSHP", "My Shape.shp"), Some(Kind::Preset));
        assert_eq!(sniff(b"x", "scale.scl"), Some(Kind::Tuning));
        assert_eq!(sniff(b"[512]", "Bass.txt"), Some(Kind::Override));
        assert_eq!(sniff(b"x", "Up.XferArp"), Some(Kind::Reference(RefKind::ArpPattern)));
        assert_eq!(sniff(b"x", "Bank.XferArpBank"), Some(Kind::Reference(RefKind::ArpBank)));
        assert_eq!(
            sniff(b"x", "Bank.XferClipBank"),
            Some(Kind::Reference(RefKind::ClipBank))
        );
        assert_eq!(sniff(b"x", "Pack.SerumPack"), Some(Kind::Reference(RefKind::Pack)));
        let cbor = crate::preset::survey::tests::sample_cbor();
        let other = crate::preset::survey::tests::container("{\"fileType\":\"SerumFXRack\"}", &cbor);
        assert_eq!(sniff(&other, "Rack.bin"), Some(Kind::Reference(RefKind::Other)));
        let preset = crate::preset::survey::tests::container("{\"fileType\":\"SerumPreset\"}", &cbor);
        assert_eq!(sniff(&preset, "Misnamed.XferArp"), Some(Kind::Preset));
        assert_eq!(sniff(b"<region> sample=a.wav", "Piano.sfz"), Some(Kind::Instrument));
        assert_eq!(sniff(b"RIFF\0\0\0\0sfbk", "GM.sf2"), Some(Kind::Unreadable(SF2)));
        assert!(matches!(sniff(b"x", "song.mp3"), Some(Kind::Unreadable(m)) if is_compressed_refusal(m)));
        assert_eq!(sniff(b"plain text", "notes.md"), None);
        assert_eq!(sniff(b"", ""), None);
    }

    #[test]
    fn embedded_assets_for_the_preset_importer() {
        let cycle: alloc::vec::Vec<f32> = (0..2048)
            .map(|i| (core::f64::consts::TAU * i as f64 / 2048.0).sin() as f32 * 0.5)
            .collect();
        let four = cycle.repeat(4);
        let wav = audio::tests::wav_bytes(&[&four, &four], 44_100, Some(2048), None);
        let t = embedded_wavetable(&wav, true).unwrap();
        assert_eq!((t.count, t.data.len()), (4, 4 * 2048));
        assert!((t.data[512] - 0.5).abs() < 1e-3, "{}", t.data[512]);
        let f = embedded_frames(&four, 2048).unwrap();
        assert_eq!((f.count, f.data.len()), (4, 4 * 2048));
        assert!(
            (f.data[3 * 2048 + 512] - 0.5).abs() < 1e-3,
            "{}",
            f.data[3 * 2048 + 512]
        );
        assert!(embedded_frames(&four, 0).is_err());
        assert!(embedded_frames(&four[..100], 2048).is_err());
        let (chans, rate) = embedded_noise(&wav).unwrap();
        assert_eq!((chans.len(), chans[0].len(), rate), (2, 8192, 44_100));
        assert!(embedded_noise(b"junk").is_err());
    }
}
