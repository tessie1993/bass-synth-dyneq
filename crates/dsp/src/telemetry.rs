//! Offsets into the telemetry buffer written by `BassSynthEngine::write_telemetry`.

pub const SPECTRUM: usize = 0;
pub const EQ_STATIC: usize = 128;
pub const EQ_DYNAMIC: usize = 256;
pub const AUTO_SOURCE: usize = 384;
pub const AUTO_TARGET: usize = 512;
pub const SCOPE: usize = 640;
pub const BAND_DYN_GAIN: usize = 768;
pub const BAND_EFF_FREQ: usize = 775;
pub const BAND_DET_LEVEL: usize = 782;
pub const LFO_X: usize = 789;
pub const LFO_Y: usize = 793;
pub const ENV: usize = 797;
pub const METER_IN_L: usize = 800;
pub const METER_IN_R: usize = 801;
pub const METER_OUT_L: usize = 802;
pub const METER_OUT_R: usize = 803;
pub const TOTAL_GR: usize = 804;
pub const PITCH_HZ: usize = 805;
/// Arp slot the arp plays: the selected one, or the one a trigger note picked.
pub const ARP_SLOT_PLAYING: usize = 806;
pub const CURRENT_STEP: usize = 807;
pub const ANALYZING_SOURCE: usize = 808;
pub const ANALYZING_TARGET: usize = 809;
pub const SOURCE_HAS_DATA: usize = 810;
pub const TARGET_HAS_DATA: usize = 811;
pub const LFO_X_EXT: usize = 812;
pub const LFO_Y_EXT: usize = 818;
pub const ENV_4: usize = 824;
pub const ARP_HELD: usize = 825;
pub const FX_COMP_GR: usize = 826;
pub const FX_MULTIBAND_GAIN: usize = 827;
/// Playing clip slots, bit k for slot k.
pub const CLIP_SLOTS: usize = 828;
pub const ARP_NOTE: usize = 829;
pub const CLIP_POS: usize = 830;
pub const CLIP_NOTE: usize = 831;
pub const OSC: usize = crate::OSC_TELE_BASE;
/// 1 when EQUALIZE / SEPARATE can run (`DynamicEq::auto_eq_ready`), else 0.
pub const EQUALIZE_READY: usize = OSC + 3 + 3 * crate::OSC_TELE_GRAINS;
pub const SEPARATE_READY: usize = EQUALIZE_READY + 1;
/// Clip recording phase (`clip_rec::PHASE_*`), between the oscillator and the sidechain blocks.
pub const CLIP_REC: usize = SEPARATE_READY + 1;
pub const SIDECHAIN: usize = crate::sidechain::SC_TELE_BASE;
/// Per EQ band: the gain it applies now, its stored gain plus the dynamic gain (dB, within +-24).
pub const BAND_LIVE_GAIN: usize = 904;
/// Per FX module: its sidechain gain over the last few seconds (`sc_history`), oldest first.
pub const SC_HISTORY: usize = crate::sc_history::TELE_BASE;
/// Master soft clipper live meters: driven input dBFS, clipped output dBFS, gain reduction dB.
pub const SOFT_CLIP_IN_DB: usize = SC_HISTORY + crate::sc_history::TELE_LEN;
pub const SOFT_CLIP_OUT_DB: usize = SOFT_CLIP_IN_DB + 1;
pub const SOFT_CLIP_GR_DB: usize = SOFT_CLIP_IN_DB + 2;
/// Companion acid bass and drum machine live telemetry.
pub const ACID_BASS_PEAK: usize = SOFT_CLIP_IN_DB + 3;
pub const DRUM_PEAK: usize = SOFT_CLIP_IN_DB + 4;
pub const DRUM_STEP: usize = SOFT_CLIP_IN_DB + 5;
pub const DRUM_PATTERN: usize = SOFT_CLIP_IN_DB + 6;
/// Signal flow source peak meters: `[synth_peak, sub_peak, bass_peak, drums_peak]`.
pub const SIGNAL_FLOW_METERS: usize = SOFT_CLIP_IN_DB + 7;
/// Song arranger playback telemetry (populated once song arranger is wired).
pub const SONG_PART_IDX: usize = SIGNAL_FLOW_METERS + 4;
pub const SONG_BAR: usize = SONG_PART_IDX + 1;
pub const LEN: usize = crate::TELEMETRY_LEN;

/// Named offsets for the UI, in buffer order.
pub const LAYOUT: [(&str, usize); 55] = [
    ("spectrum", SPECTRUM),
    ("eqStatic", EQ_STATIC),
    ("eqDynamic", EQ_DYNAMIC),
    ("autoSource", AUTO_SOURCE),
    ("autoTarget", AUTO_TARGET),
    ("scope", SCOPE),
    ("bandDynGain", BAND_DYN_GAIN),
    ("bandEffFreq", BAND_EFF_FREQ),
    ("bandDetLevel", BAND_DET_LEVEL),
    ("lfoX", LFO_X),
    ("lfoY", LFO_Y),
    ("env", ENV),
    ("meterInL", METER_IN_L),
    ("meterInR", METER_IN_R),
    ("meterOutL", METER_OUT_L),
    ("meterOutR", METER_OUT_R),
    ("totalGr", TOTAL_GR),
    ("pitchHz", PITCH_HZ),
    ("arpSlotPlaying", ARP_SLOT_PLAYING),
    ("currentStep", CURRENT_STEP),
    ("analyzingSource", ANALYZING_SOURCE),
    ("analyzingTarget", ANALYZING_TARGET),
    ("sourceHasData", SOURCE_HAS_DATA),
    ("targetHasData", TARGET_HAS_DATA),
    ("lfoXExt", LFO_X_EXT),
    ("lfoYExt", LFO_Y_EXT),
    ("env4", ENV_4),
    ("arpHeld", ARP_HELD),
    ("fxCompGr", FX_COMP_GR),
    ("fxMultibandGain", FX_MULTIBAND_GAIN),
    ("clipSlots", CLIP_SLOTS),
    ("arpNote", ARP_NOTE),
    ("clipPos", CLIP_POS),
    ("clipNote", CLIP_NOTE),
    ("clipRec", CLIP_REC),
    ("osc", OSC),
    ("oscGrains", OSC + 3),
    ("oscGrainCount", crate::OSC_TELE_GRAINS),
    ("equalizeReady", EQUALIZE_READY),
    ("separateReady", SEPARATE_READY),
    ("sidechain", SIDECHAIN),
    ("bandLiveGain", BAND_LIVE_GAIN),
    ("scHistory", SC_HISTORY),
    ("scHistoryLen", crate::sc_history::LEN),
    ("softClipInDb", SOFT_CLIP_IN_DB),
    ("softClipOutDb", SOFT_CLIP_OUT_DB),
    ("softClipGrDb", SOFT_CLIP_GR_DB),
    ("acidBassPeak", ACID_BASS_PEAK),
    ("drumPeak", DRUM_PEAK),
    ("drumStep", DRUM_STEP),
    ("drumPattern", DRUM_PATTERN),
    ("signalFlowMeters", SIGNAL_FLOW_METERS),
    ("songPartIdx", SONG_PART_IDX),
    ("songBar", SONG_BAR),
    ("len", LEN),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_fits_and_osc_ends_before_sidechain() {
        assert!(OSC + 3 + 3 * crate::OSC_TELE_GRAINS <= SIDECHAIN);
        assert!(OSC + 3 + 3 * crate::OSC_TELE_GRAINS <= EQUALIZE_READY);
        assert!(SEPARATE_READY < CLIP_REC && CLIP_REC < SIDECHAIN);
        assert!(SIDECHAIN + 3 * crate::sidechain::SC_MODULES <= BAND_LIVE_GAIN);
        assert!(BAND_LIVE_GAIN + crate::dynamic_eq::NUM_EQ_BANDS <= SC_HISTORY);
        assert_eq!(SC_HISTORY + crate::sc_history::TELE_LEN, SOFT_CLIP_IN_DB);
        assert_eq!(SONG_BAR + 1, LEN);
        assert!(CLIP_NOTE < OSC);
        let names: Vec<_> = LAYOUT.iter().map(|l| l.0).collect();
        let mut dedup = names.clone();
        dedup.sort();
        dedup.dedup();
        assert_eq!(dedup.len(), names.len());
    }

    #[test]
    fn meters_land_on_named_offsets() {
        let mut e = crate::BassSynthEngine::new(48_000.0);
        e.set_param(1, 128.0);
        let mut t = vec![0.0; LEN];
        e.write_telemetry(&mut t);
        assert_eq!(t[CLIP_NOTE], -1.0);
        assert_eq!(t[ARP_NOTE], -1.0);
        for b in 0..crate::dynamic_eq::NUM_EQ_BANDS {
            let want = (e.get_param(500 + 30 * b as u32 + 3) + e.eq.band_dyn_gain_db[b]).clamp(-24.0, 24.0);
            assert_eq!(t[BAND_LIVE_GAIN + b], want, "band {b}");
        }
        e.set_param(500 + 3, 20.0);
        e.eq.band_dyn_gain_db[0] = 9.0;
        e.write_telemetry(&mut t);
        assert_eq!(t[BAND_LIVE_GAIN], 24.0, "the live gain stays within +-24 dB");
        assert_eq!(t[OSC], -1.0);
        assert_eq!(t[SIDECHAIN + 1], -120.0);
    }

    #[test]
    fn live_gain_survives_the_unused_slot_fill() {
        let mut e = crate::BassSynthEngine::new(48_000.0);
        e.set_param(500 + 30 * 2 + 3, 6.0);
        let mut left = vec![0.0; 128];
        let mut right = vec![0.0; 128];
        e.process_block(&mut left, &mut right);
        let mut t = vec![0.0; LEN];
        e.write_telemetry(&mut t);
        assert_eq!(
            t[BAND_LIVE_GAIN + 2],
            (6.0 + e.eq.band_dyn_gain_db[2]).clamp(-24.0, 24.0)
        );
        assert_ne!(t[BAND_LIVE_GAIN + 2], -1.0);
    }
}
