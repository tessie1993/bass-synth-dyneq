//! Multi-track session: transport in ticks, tracks with clip lanes, sampler, strips, metronome and preview.

pub mod auto_ops;
pub mod automation;
#[cfg(test)]
mod automation_tests;
pub mod clips;
pub mod edit;
pub mod fxchain;
pub mod input;
pub mod inst_drumkit;
pub mod inst_ops;
pub mod inst_poly;
pub mod inst_simple;
pub mod jobs;
pub mod inst_sampler;
pub mod midifx;
pub mod miditools;
pub mod groove;
pub mod audio2midi;
#[cfg(test)]
mod miditools_tests;
#[cfg(test)]
mod groove_tests;
#[cfg(test)]
mod audio2midi_tests;
#[cfg(test)]
mod midifx_tests;
#[cfg(test)]
mod input_tests;
#[cfg(test)]
mod inst_drumkit_tests;
#[cfg(test)]
mod inst_sampler_tests;
pub mod pitch_detect;
pub mod pool;
pub mod notes;
pub mod noteops;
pub mod chords;
pub mod midinames;
pub mod peaks;
pub mod midifile;
#[cfg(test)]
mod midifile_tests;
#[cfg(test)]
mod port_tests;
pub mod onset;
pub mod smf;
pub mod tracks;
#[cfg(test)]
mod e2_tests;
pub mod resample;
pub mod sampler;
pub mod silence;
pub mod store;
pub mod stretch;
pub mod tools;
pub mod takes;
pub mod editops;
#[cfg(test)]
mod sc_edit_tests;
pub mod warp;
pub mod warp_analysis;
#[cfg(test)]
mod warp_tests;
pub mod strip;
pub mod transport;
#[cfg(test)]
mod edit_tests;
#[cfg(test)]
mod jobs_tests;
#[cfg(test)]
mod clip_edit_tests;
#[cfg(test)]
mod fx_tests;
#[cfg(test)]
mod store_tests;
#[cfg(test)]
mod tests;
pub mod console;
pub mod timesig;
pub mod midinames;

use crate::sidechain::NUM_TRACK_TAPS;
use crate::BassSynthEngine;
use clips::{AudioClip, MidiClip, Taps};
use fxchain::FxChain;
use inst_drumkit::DrumKit;
use inst_sampler::InstSampler;
use inst_poly::PolySynth;
use inst_simple::SimpleSampler;
use pool::SamplePool;
use strip::{Metronome, Preview, Strip};

pub const PPQN: f64 = 960.0;
pub const MAX_TRACKS: usize = 16;
/// FX chain ids: tracks, then the two send buses, then the master bus.
pub const SEND_A: usize = MAX_TRACKS;
pub const NUM_CHAINS: usize = MAX_TRACKS + 3;
/// The master bus id (strip, FX chain, name).
pub const MASTER_ID: usize = MAX_TRACKS + 2;
/// Sidechain taps: tracks below this index, then the two send returns.
pub const TAP_SEND: usize = 8;
pub const MAX_CLIPS: usize = 1024;
pub const MAX_PLACEMENTS: usize = 4096;
pub const MAX_EVENTS: usize = 2 * MAX_ACTIVE + 32;
const MAX_ACTIVE: usize = 64;
const EPS: f64 = 1e-6;
const NONE: u32 = u32::MAX;
/// Extra synth tracks: at most this many besides track 0; asleep after this long without sound.
pub const MAX_EXTRA_SYNTHS: usize = 3;
const SYNTH_SLEEP_S: f32 = 6.0;
/// Crossfade between audio placements and the fade when stop cuts audio.
pub const XFADE_S: f64 = 0.005;

/// Gains of the incoming and outgoing placement at crossfade position `w` (0..1).
#[inline]
pub fn xfade_gains(w: f32, equal_power: bool) -> (f32, f32) {
    let w = w.clamp(0.0, 1.0);
    if equal_power {
        let (s, c) = (w * core::f32::consts::FRAC_PI_2).sin_cos();
        (s, c)
    } else {
        (w, 1.0 - w)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TrackKind {
    /// Track 0, played by the main synth engine.
    Synth = 0,
    /// Older documents only; read as a MIDI track holding a DRUM KIT or SAMPLER.
    Sampler = 1,
    Audio = 2,
    Midi = 3,
}

/// The instrument a MIDI track holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InstKind {
    None = 0,
    Synth = 1,
    Sampler = 2,
    DrumKit = 3,
    PolySynth = 4,
    SimpleSampler = 5,
}

impl InstKind {
    pub fn from_u32(v: u32) -> Option<Self> {
        Some(match v {
            0 => Self::None,
            1 => Self::Synth,
            2 => Self::Sampler,
            3 => Self::DrumKit,
            4 => Self::PolySynth,
            5 => Self::SimpleSampler,
            _ => return None,
        })
    }
}

/// Why an instrument choice is unavailable (negated in returns).
pub const REASON_TRACK: i32 = 1;
pub const REASON_SYNTH_LIMIT: i32 = 2;
pub const REASON_FROZEN: i32 = 3;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ClipRef {
    Midi(u32),
    Audio(u32),
}

#[derive(Clone, Copy, Debug)]
pub struct Placement {
    pub id: u32,
    pub clip: ClipRef,
    pub start: f64,
    pub length: f64,
    pub offset: f64,
    pub looped: bool,
}

impl Placement {
    #[inline]
    pub fn end(&self) -> f64 {
        self.start + self.length
    }
}

/// A frozen track's bounce: pool sample starting at tick 0, rendered at `bpm`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frozen {
    pub sample: i32,
    pub bpm: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NoteEvent {
    pub on: bool,
    pub note: u8,
    pub vel: f32,
}

#[derive(Clone, Copy, Debug)]
struct AudioPlay {
    placement: u32,
    anchor_tick: f64,
    anchor_src: f64,
    beats: clips::BeatsState,
}

pub struct Track {
    pub used: bool,
    pub kind: TrackKind,
    pub strip: Strip,
    pub placements: Vec<Placement>,
    /// Instrument of a MIDI track (track 0 reports `Synth`, audio tracks `None`).
    pub inst: InstKind,
    pub smp: Option<Box<InstSampler>>,
    pub kit: Option<Box<DrumKit>>,
    pub poly: Option<Box<PolySynth>>,
    pub ssmp: Option<Box<SimpleSampler>>,
    /// Armed for recording; armed tracks hear the input.
    pub armed: bool,
    max_len: f64,
    active: [(u8, f64); MAX_ACTIVE],
    n_active: usize,
    play: AudioPlay,
    peak: [f32; 2],
    /// Loudness meter after the strip, when enabled.
    pub loud: Option<Box<crate::loudness::LoudMeter>>,
    pub fx: FxChain,
    dry: [f32; 2],
    /// Own synth engine of an extra synth track (voice path and its patch's FX rack).
    pub synth: Option<Box<BassSynthEngine>>,
    synth_quiet: u32,
    /// Plays a bounce of the track instead of its instrument and inserts.
    pub frozen: Option<Frozen>,
    /// Cached patch text of `synth`, dropped on every edit.
    patch: Option<std::sync::Arc<str>>,
    /// Time-stretch engine of an audio track (granular and spectral warp modes).
    pub stretch: Option<Box<stretch::Stretcher>>,
    /// Bumped on every transport jump so the stretcher restarts its phase tracking.
    epoch: u32,
    sr: f32,
    /// Random state of the per-note chance.
    rng: u32,
    /// MIDI effects in front of the instrument.
    pub mfx: midifx::MidiFxChain,
    /// Equal-power crossfades between this track's audio placements (else linear).
    pub xfade_eq: bool,
}

impl Track {
    fn new(sr: f32) -> Self {
        Self {
            fx: FxChain::new(sr),
            dry: [0.0; 2],
            synth: None,
            synth_quiet: 0,
            patch: None,
            frozen: None,
            stretch: None,
            epoch: 0,
            sr,
            used: false,
            kind: TrackKind::Audio,
            strip: Strip::default(),
            placements: Vec::new(),
            inst: InstKind::None,
            smp: None,
            kit: None,
            poly: None,
            ssmp: None,
            armed: false,
            max_len: 0.0,
            active: [(0, 0.0); MAX_ACTIVE],
            n_active: 0,
            play: AudioPlay { placement: NONE, anchor_tick: 0.0, anchor_src: 0.0, beats: clips::BeatsState::default() },
            peak: [0.0; 2],
            loud: None,
            rng: 0x2545_F491,
            mfx: midifx::MidiFxChain::new(),
            xfade_eq: false,
        }
    }

    /// Next random value 0..1 for note chance.
    #[inline]
    fn chance_roll(&mut self) -> f32 {
        self.rng = self.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.rng >> 8) as f32 / (1u32 << 24) as f32
    }

    fn reset(&mut self, kind: TrackKind) {
        self.used = true;
        self.kind = kind;
        self.strip = Strip::default();
        self.placements.clear();
        self.inst = if kind == TrackKind::Synth { InstKind::Synth } else { InstKind::None };
        self.smp = None;
        self.kit = None;
        self.poly = None;
        self.ssmp = None;
        self.armed = false;
        self.max_len = 0.0;
        self.n_active = 0;
        self.play.placement = NONE;
        self.peak = [0.0; 2];
        self.fx.clear();
        self.dry = [0.0; 2];
        self.synth = None;
        self.synth_quiet = 0;
        self.patch = None;
        self.frozen = None;
        self.mfx.clear();
        self.mfx.forget();
        if kind == TrackKind::Audio && self.stretch.is_none() {
            self.stretch = Some(Box::new(stretch::Stretcher::new(self.sr)));
        }
    }

    fn sort(&mut self) {
        self.placements.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.id.cmp(&b.id)));
        self.max_len = self.placements.iter().fold(0.0, |m, p| p.length.max(m));
    }

    /// Placements that may overlap [a, b): start in (a - max_len, b).
    #[inline]
    fn candidates(&self, a: f64, b: f64) -> core::ops::Range<usize> {
        let lo = self.placements.partition_point(|p| p.start <= a - self.max_len - EPS);
        let hi = self.placements.partition_point(|p| p.start < b);
        lo..hi.max(lo)
    }

    pub fn peak(&self) -> [f32; 2] {
        self.peak
    }

    /// A track that plays MIDI clips (track 0 included).
    #[inline]
    pub fn is_midi(&self) -> bool {
        self.kind != TrackKind::Audio
    }

    pub fn kit_mut(&mut self) -> Option<&mut DrumKit> {
        if self.inst != InstKind::DrumKit {
            return None;
        }
        self.kit.as_deref_mut()
    }

    pub fn kit(&self) -> Option<&DrumKit> {
        self.kit.as_deref().filter(|_| self.inst == InstKind::DrumKit)
    }

    pub fn smp_mut(&mut self) -> Option<&mut InstSampler> {
        if self.inst != InstKind::Sampler {
            return None;
        }
        self.smp.as_deref_mut()
    }

    pub fn poly_mut(&mut self) -> Option<&mut PolySynth> {
        if self.inst != InstKind::PolySynth {
            return None;
        }
        self.poly.as_deref_mut()
    }

    pub fn poly(&self) -> Option<&PolySynth> {
        self.poly.as_deref().filter(|_| self.inst == InstKind::PolySynth)
    }

    pub fn ssmp_mut(&mut self) -> Option<&mut SimpleSampler> {
        if self.inst != InstKind::SimpleSampler {
            return None;
        }
        self.ssmp.as_deref_mut()
    }

    pub fn ssmp(&self) -> Option<&SimpleSampler> {
        self.ssmp.as_deref().filter(|_| self.inst == InstKind::SimpleSampler)
    }

    pub fn smp(&self) -> Option<&InstSampler> {
        self.smp.as_deref().filter(|_| self.inst == InstKind::Sampler)
    }

    /// Voices sounding in the track's instrument.
    pub fn inst_voices(&self) -> usize {
        match self.inst {
            InstKind::Sampler => self.smp.as_ref().map_or(0, |s| s.active_voices()),
            InstKind::DrumKit => self.kit.as_ref().map_or(0, |k| k.active_voices()),
            InstKind::Synth => self.synth.as_ref().map_or(0, |e| e.active_voice_count()),
            InstKind::PolySynth => self.poly.as_ref().map_or(0, |s| s.active_voices()),
            InstKind::SimpleSampler => self.ssmp.as_ref().map_or(0, |s| s.active_voices()),
            InstKind::None => 0,
        }
    }

    /// Silences the instrument at once.
    pub fn inst_panic(&mut self) {
        if let Some(s) = &mut self.smp {
            s.panic();
        }
        if let Some(k) = &mut self.kit {
            k.panic();
        }
        if let Some(e) = &mut self.synth {
            e.all_notes_off();
        }
        if let Some(s) = &mut self.poly {
            s.panic();
        }
        if let Some(s) = &mut self.ssmp {
            s.panic();
        }
    }

    /// Releases the instrument's voices with a short fade.
    pub fn inst_all_off(&mut self) {
        if let Some(s) = &mut self.smp {
            s.all_off();
        }
        if let Some(k) = &mut self.kit {
            k.all_off();
        }
        if let Some(s) = &mut self.poly {
            s.all_off();
        }
        if let Some(s) = &mut self.ssmp {
            s.all_off();
        }
    }
}

/// Where a track's note events go while the session runs a sample.
struct Sink<'a> {
    ev: &'a mut [NoteEvent; MAX_EVENTS],
    n_ev: &'a mut usize,
    to_synth: bool,
    bpm: f32,
}

pub struct SendBus {
    pub fx: FxChain,
    pub strip: Strip,
    peak: [f32; 2],
    pub loud: Option<Box<crate::loudness::LoudMeter>>,
}

pub struct SessionOut {
    pub l: f32,
    pub r: f32,
    pub g0: [f32; 2],
}

pub struct Session {
    sr: f32,
    pub pool: SamplePool,
    pub midi_clips: Vec<Option<MidiClip>>,
    pub audio_clips: Vec<Option<AudioClip>>,
    pub tracks: Vec<Track>,
    pub metronome: Metronome,
    pub preview: Preview,
    playing: bool,
    pending_release: bool,
    anchor_tick: f64,
    anchor_n: u64,
    pos: f64,
    bpm: f64,
    pub loop_on: bool,
    pub loop_start: f64,
    pub loop_end: f64,
    jump: bool,
    ev_lo: Option<f64>,
    next_pid: u32,
    coef: f32,
    events: [NoteEvent; MAX_EVENTS],
    n_events: usize,
    pub sends: [SendBus; 2],
    /// Latest post-fader output per track, then the send returns: the sidechain sources 128 + i.
    taps: [[f32; 2]; NUM_TRACK_TAPS],
    stop_tick: f64,
    stop_fade: u32,
    /// Offline bounce: the track whose signal after its inserts is collected, and the buffer.
    capture: Option<(usize, Vec<f32>)>,
    undo: Vec<store::Snap>,
    redo: Vec<store::Snap>,
    last_edit: (u32, u32),
    next_cmd: u32,
    /// Open undo groups, and whether the open group already holds its step.
    undo_group: u32,
    undo_group_taken: bool,
    /// Pitch bend (semitones) and mod wheel a clip on track 0 asks of the main synth this sample.
    ctl0: [Option<f32>; 2],
    ctl_hi: f64,
    /// Track receiving keyboard / pad input when none is armed (-1 none).
    pub selected: i32,
    input: [(u8, NoteEvent); input::MAX_INPUT],
    n_input: usize,
    /// Per note: bit mask of the tracks an input note-on went to.
    input_held: [u32; 128],
    pub rec: input::Recorder,
    /// Tempo analyses of pool samples, and the one in progress.
    pub analyses: Vec<(i32, warp_analysis::Analysis)>,
    analyzer: Option<Box<warp_analysis::Analyzer>>,
    /// Note clipboard (starts relative to its origin) and its length.
    pub note_board: Vec<clips::Note>,
    pub note_board_len: f64,
    /// Track names, colours and display order, the returns shown, the master bus.
    pub meta: tracks::Meta,
    pub master: tracks::MasterBus,
    pub time_board: tracks::TimeBoard,
    /// MIDI tools, groove pool, song key, audio to MIDI.
    pub e4: groove::E4,
    /// Arrangement automation lanes.
    pub auto: automation::Automation,
    /// Pan law, solo modes, VCA groups, snapshots and the meter map.
    pub console: console::Console,
    /// Take lanes, comp picks and clip groups.
    pub takes: takes::Takes,
    /// Per-track automation modes.
    pub amodes: automation::AutoModes,
}

impl Session {
    pub fn new(sr: f32) -> Self {
        let mut tracks: Vec<Track> = (0..MAX_TRACKS).map(|_| Track::new(sr)).collect();
        tracks[0].reset(TrackKind::Synth);
        for t in &mut tracks {
            t.placements.reserve(64);
        }
        Self {
            sr,
            pool: SamplePool::new(),
            midi_clips: Vec::new(),
            audio_clips: Vec::new(),
            tracks,
            metronome: Metronome::new(sr),
            preview: Preview::new(),
            playing: false,
            pending_release: false,
            anchor_tick: 0.0,
            anchor_n: 0,
            pos: 0.0,
            bpm: 0.0,
            loop_on: false,
            loop_start: 0.0,
            loop_end: 0.0,
            jump: true,
            ev_lo: None,
            next_pid: 1,
            coef: strip::smooth_coef(sr),
            events: [NoteEvent::default(); MAX_EVENTS],
            n_events: 0,
            sends: [
                SendBus { fx: FxChain::reverb_send(sr), strip: Strip::default(), peak: [0.0; 2], loud: None },
                SendBus { fx: FxChain::delay_send(sr), strip: Strip::default(), peak: [0.0; 2], loud: None },
            ],
            taps: [[0.0; 2]; NUM_TRACK_TAPS],
            stop_tick: 0.0,
            stop_fade: 0,
            capture: None,
            undo: Vec::new(),
            redo: Vec::new(),
            last_edit: (u32::MAX, u32::MAX),
            next_cmd: 0,
            undo_group: 0,
            undo_group_taken: false,
            ctl0: [None; 2],
            ctl_hi: -1.0,
            selected: -1,
            input: [(0, NoteEvent::default()); input::MAX_INPUT],
            n_input: 0,
            input_held: [0; 128],
            rec: input::Recorder::new(),
            analyses: Vec::new(),
            analyzer: None,
            note_board: Vec::new(),
            note_board_len: 0.0,
            meta: tracks::Meta::new(),
            master: tracks::MasterBus::new(sr),
            time_board: tracks::TimeBoard::default(),
            e4: groove::E4::new(),
            auto: automation::Automation::new(),
            console: console::Console::new(),
            takes: takes::Takes::new(),
            amodes: automation::AutoModes::new(),
        }
    }

    pub fn sample_rate(&self) -> f32 {
        self.sr
    }

    /// FX chain `id`: tracks, then send A, send B and the master bus.
    pub fn chain_mut(&mut self, id: usize) -> Option<&mut FxChain> {
        if id == MASTER_ID {
            return Some(&mut self.master.fx);
        }
        if id >= SEND_A {
            return self.sends.get_mut(id - SEND_A).map(|b| &mut b.fx);
        }
        self.tracks.get_mut(id).filter(|t| t.used).map(|t| &mut t.fx)
    }

    pub fn chain(&self, id: usize) -> Option<&FxChain> {
        if id == MASTER_ID {
            return Some(&self.master.fx);
        }
        if id >= SEND_A {
            return self.sends.get(id - SEND_A).map(|b| &b.fx);
        }
        self.tracks.get(id).filter(|t| t.used).map(|t| &t.fx)
    }

    /// Strip of track `id`, of a send return, or of the master bus.
    pub fn strip_mut(&mut self, id: usize) -> Option<&mut Strip> {
        if id == MASTER_ID {
            return Some(&mut self.master.strip);
        }
        if id >= SEND_A {
            return self.sends.get_mut(id - SEND_A).map(|b| &mut b.strip);
        }
        self.tracks.get_mut(id).filter(|t| t.used).map(|t| &mut t.strip)
    }

    fn loud_slot(&mut self, id: usize) -> Option<&mut Option<Box<crate::loudness::LoudMeter>>> {
        if id == MASTER_ID {
            return Some(&mut self.master.loud);
        }
        if id >= SEND_A {
            return self.sends.get_mut(id - SEND_A).map(|b| &mut b.loud);
        }
        self.tracks.get_mut(id).map(|t| &mut t.loud)
    }

    /// Turns the loudness meter of chain `id` (track, send A / B, master) on or off; allocates here.
    pub fn loud_enable(&mut self, id: usize, on: bool) -> bool {
        let sr = self.sr as f64;
        let Some(slot) = self.loud_slot(id) else { return false };
        if !on {
            *slot = None;
        } else if slot.is_none() {
            *slot = Some(Box::new(crate::loudness::LoudMeter::new(sr)));
        }
        true
    }

    /// Loudness meter of chain `id`, when enabled.
    pub fn loud(&self, id: usize) -> Option<&crate::loudness::LoudMeter> {
        if id == MASTER_ID {
            return self.master.loud.as_deref();
        }
        if id >= SEND_A {
            return self.sends.get(id - SEND_A).and_then(|b| b.loud.as_deref());
        }
        self.tracks.get(id).and_then(|t| t.loud.as_deref())
    }

    /// Restarts the readings (integrated, range, maxima, peaks) of chain `id`.
    pub fn loud_reset(&mut self, id: usize) -> bool {
        match self.loud_slot(id) {
            Some(Some(m)) => {
                m.reset_program();
                true
            }
            _ => false,
        }
    }

    /// Master bus peak of channel `ch` since the last read.
    pub fn master_peak(&mut self, ch: usize) -> f32 {
        let v = self.master.peak[ch.min(1)];
        self.master.peak[ch.min(1)] = 0.0;
        v
    }

    /// Peak of send return `id` (8 or 9) channel `ch` since the last read.
    pub fn send_peak(&mut self, id: usize, ch: usize) -> f32 {
        let Some(b) = self.sends.get_mut(id.wrapping_sub(SEND_A)) else { return 0.0 };
        let v = b.peak[ch.min(1)];
        b.peak[ch.min(1)] = 0.0;
        v
    }

    /// Sidechain sources for the synth's own rack and the dynamic EQ (one sample old there).
    #[inline]
    pub fn taps(&self) -> &[[f32; 2]; NUM_TRACK_TAPS] {
        &self.taps
    }

    /// True when the session contributes anything; when false the engine skips it entirely.
    #[inline]
    pub fn engaged(&self) -> bool {
        self.playing
            || self.master.live()
            || self.tracks[0].inst != InstKind::Synth
            || self.pending_release
            || self.stop_fade > 0
            || self.preview.active()
            || self.metronome.ringing()
            || self.n_input > 0
            || self.tracks[0].mfx.busy()
            || self.rec.state != input::REC_OFF
            || self.rec.capture_live()
            || self.tracks[1..].iter().any(|t| t.used)
            || !self.tracks[0].strip.is_unity()
            || self.tracks[0].fx.live()
            || self.tracks[0].strip.sends_on()
            || !self.sends[0].fx.idle()
            || !self.sends[1].fx.idle()
    }

    pub fn playing(&self) -> bool {
        self.playing
    }

    pub fn position(&self) -> f64 {
        self.pos
    }

    /// Pitch bend in semitones and mod wheel 0..1 for the main synth, when a clip set one this sample.
    #[inline]
    pub fn ctl0(&self) -> [Option<f32>; 2] {
        self.ctl0
    }

    #[inline]
    pub fn events(&self) -> &[NoteEvent] {
        &self.events[..self.n_events]
    }

    // ---- transport ----

    pub fn play(&mut self) {
        if !self.playing {
            self.playing = true;
            self.jump = true;
            self.stop_fade = 0;
        }
    }

    pub fn stop(&mut self) {
        if self.rec.state == input::REC_COUNT_IN {
            self.rec.state = input::REC_OFF;
        }
        if self.playing {
            if self.rec.state == input::REC_ON || self.rec.state == input::REC_WAIT {
                let at = self.current_tick();
                self.commit_recording(at);
            }
            self.playing = false;
            self.pending_release = true;
            self.stop_tick = self.current_tick();
            let audio = self.tracks.iter().any(|t| t.used && t.kind == TrackKind::Audio && !t.placements.is_empty());
            self.stop_fade = if audio { (XFADE_S * self.sr as f64).max(1.0) as u32 } else { 0 };
        }
    }

    pub fn seek(&mut self, tick: f64) {
        self.anchor_tick = if tick.is_finite() { tick.max(0.0) } else { 0.0 };
        self.anchor_n = 0;
        self.pos = self.anchor_tick;
        self.ev_lo = None;
        self.jump = true;
    }

    pub fn set_loop(&mut self, on: bool, start: f64, end: f64) {
        self.loop_on = on && start.is_finite() && end.is_finite() && end > start;
        if self.loop_on {
            self.loop_start = start.max(0.0);
            self.loop_end = end;
        }
    }

    pub fn current_tick(&self) -> f64 {
        self.anchor_tick + self.anchor_n as f64 * self.ticks_per_sample()
    }

    fn ticks_per_sample(&self) -> f64 {
        self.bpm / 60.0 * PPQN / self.sr as f64
    }

    /// Marks the arrangement as edited: held notes are released and players re-sync on the next sample.
    pub fn touch(&mut self) {
        self.jump = true;
    }

    // ---- tracks ----

    /// Extra synth engines in use (tracks 1..).
    pub fn extra_synths(&self) -> usize {
        self.tracks[1..].iter().filter(|t| t.used && t.synth.is_some()).count()
    }

    /// 0 when MIDI track `track` can switch to `inst` now, else a reason code.
    pub fn instrument_available(&self, track: usize, inst: InstKind) -> i32 {
        let Some(t) = self.tracks.get(track).filter(|t| t.used && t.kind != TrackKind::Audio) else { return REASON_TRACK };
        if t.frozen.is_some() {
            return REASON_FROZEN;
        }
        if track > 0 && inst == InstKind::Synth && t.synth.is_none() && self.extra_synths() >= MAX_EXTRA_SYNTHS {
            return REASON_SYNTH_LIMIT;
        }
        0
    }

    /// Adds a track. Older kinds map to MIDI tracks: `Synth` holds a SYNTH, `Sampler` a DRUM KIT.
    /// Returns the track id, -1 when no track is free, -2 at the synth engine limit.
    pub fn add_track(&mut self, kind: TrackKind) -> i32 {
        match kind {
            TrackKind::Synth => self.add_midi_track(InstKind::Synth),
            TrackKind::Sampler => self.add_midi_track(InstKind::DrumKit),
            TrackKind::Midi => self.add_midi_track(InstKind::None),
            TrackKind::Audio => match self.tracks.iter().position(|t| !t.used) {
                Some(i) => {
                    self.tracks[i].reset(TrackKind::Audio);
                    i as i32
                }
                None => -1,
            },
        }
    }

    /// Adds a MIDI track holding `inst`; returns its id, -1 (no free track) or -2 (synth limit).
    pub fn add_midi_track(&mut self, inst: InstKind) -> i32 {
        if inst == InstKind::Synth && self.extra_synths() >= MAX_EXTRA_SYNTHS {
            return -REASON_SYNTH_LIMIT;
        }
        let Some(i) = self.tracks.iter().position(|t| !t.used) else { return -1 };
        self.tracks[i].reset(TrackKind::Midi);
        let r = self.set_instrument(i, inst);
        if r < 0 {
            self.tracks[i].used = false;
            return r;
        }
        i as i32
    }

    /// Switches the instrument of MIDI track `track`; its clips stay. Returns 1 or a negated reason.
    pub fn set_instrument(&mut self, track: usize, inst: InstKind) -> i32 {
        let why = self.instrument_available(track, inst);
        if why != 0 {
            return -why;
        }
        let sr = self.sr;
        let t = &mut self.tracks[track];
        let present = match inst {
            InstKind::None => true,
            InstKind::Synth => track == 0 || t.synth.is_some(),
            InstKind::Sampler => t.smp.is_some(),
            InstKind::DrumKit => t.kit.is_some(),
            InstKind::PolySynth => t.poly.is_some(),
            InstKind::SimpleSampler => t.ssmp.is_some(),
        };
        if t.inst == inst && present {
            return 1;
        }
        t.inst_panic();
        t.mfx.forget();
        t.n_active = 0;
        t.synth = None;
        t.patch = None;
        t.smp = None;
        t.kit = None;
        t.poly = None;
        t.ssmp = None;
        t.synth_quiet = 0;
        match inst {
            InstKind::Synth if track == 0 => {}
            InstKind::Synth => {
                let mut e = Box::new(BassSynthEngine::new(sr));
                e.voice_only = true;
                e.all_notes_off();
                t.synth = Some(e);
            }
            InstKind::Sampler => t.smp = Some(Box::new(InstSampler::new(sr))),
            InstKind::DrumKit => t.kit = Some(Box::new(DrumKit::new(sr))),
            InstKind::PolySynth => t.poly = Some(Box::new(PolySynth::new(sr))),
            InstKind::SimpleSampler => t.ssmp = Some(Box::new(SimpleSampler::new(sr))),
            InstKind::None => {}
        }
        t.inst = inst;
        self.jump = true;
        1
    }

    /// Marks an extra synth track's patch as changed (for save and undo).
    pub fn synth_edited(&mut self, track: usize) {
        if let Some(t) = self.tracks.get_mut(track) {
            t.patch = None;
        }
    }

    /// The engine of an extra synth track.
    pub fn synth_mut(&mut self, track: usize) -> Option<&mut BassSynthEngine> {
        if track == 0 {
            return None;
        }
        let t = self.tracks.get_mut(track).filter(|t| t.used)?;
        t.synth_quiet = 0;
        t.synth.as_deref_mut()
    }

    pub fn remove_track(&mut self, id: usize) -> bool {
        if id == 0 || id >= MAX_TRACKS || !self.tracks[id].used {
            return false;
        }
        let t = &mut self.tracks[id];
        t.used = false;
        t.placements.clear();
        t.n_active = 0;
        t.inst_panic();
        t.mfx.clear();
        t.mfx.forget();
        t.synth = None;
        t.smp = None;
        t.kit = None;
        t.poly = None;
        t.ssmp = None;
        t.inst = InstKind::None;
        t.armed = false;
        t.frozen = None;
        if self.selected == id as i32 {
            self.selected = -1;
        }
        true
    }

    pub fn track_mut(&mut self, id: usize) -> Option<&mut Track> {
        self.tracks.get_mut(id).filter(|t| t.used)
    }

    // ---- clips ----

    fn free_slot<T>(v: &mut Vec<Option<T>>, item: T) -> i32 {
        if let Some(i) = v.iter().position(|c| c.is_none()) {
            v[i] = Some(item);
            return i as i32;
        }
        if v.len() >= MAX_CLIPS {
            return -1;
        }
        v.push(Some(item));
        v.len() as i32 - 1
    }

    pub fn new_midi_clip(&mut self, length: f64, looped: bool) -> i32 {
        Self::free_slot(&mut self.midi_clips, MidiClip { notes: Vec::new(), length: length.max(0.0), looped, ..Default::default() })
    }

    pub fn midi_clip_mut(&mut self, id: usize) -> Option<&mut MidiClip> {
        self.jump = true;
        self.midi_clips.get_mut(id).and_then(|c| c.as_mut())
    }

    pub fn new_audio_clip(&mut self, sample: i32) -> i32 {
        Self::free_slot(&mut self.audio_clips, AudioClip::new(sample))
    }

    pub fn audio_clip_mut(&mut self, id: usize) -> Option<&mut AudioClip> {
        self.jump = true;
        self.audio_clips.get_mut(id).and_then(|c| c.as_mut())
    }

    /// Frees a clip and every placement that uses it.
    pub fn free_clip(&mut self, clip: ClipRef) {
        match clip {
            ClipRef::Midi(i) => {
                if let Some(c) = self.midi_clips.get_mut(i as usize) {
                    *c = None;
                }
            }
            ClipRef::Audio(i) => {
                if let Some(c) = self.audio_clips.get_mut(i as usize) {
                    *c = None;
                }
            }
        }
        for t in &mut self.tracks {
            t.placements.retain(|p| p.clip != clip);
            t.sort();
        }
        self.jump = true;
    }

    /// Turns warp on (adding two markers at `bpm` when there are none) or off.
    pub fn set_warp(&mut self, clip: usize, on: bool, bpm: f64) {
        let Some(Some(c)) = self.audio_clips.get_mut(clip) else { return };
        c.warp = on;
        if on && !c.warp_valid() {
            if let Some(s) = self.pool.get(c.sample) {
                c.default_markers(s, if bpm > 0.0 { bpm } else { 120.0 });
            }
        }
        self.jump = true;
    }

    pub fn detect_transients(&mut self, clip: usize) -> usize {
        let Some(Some(c)) = self.audio_clips.get_mut(clip) else { return 0 };
        let Some(s) = self.pool.get(c.sample) else { return 0 };
        c.detect_transients(s);
        self.jump = true;
        c.transients.len()
    }

    pub fn clip_original_bpm(&self, clip: usize) -> f64 {
        let Some(Some(c)) = self.audio_clips.get(clip) else { return 0.0 };
        self.pool.get(c.sample).map_or(0.0, |s| c.original_bpm(s))
    }

    // ---- placements ----

    fn clip_exists(&self, clip: ClipRef) -> bool {
        match clip {
            ClipRef::Midi(i) => matches!(self.midi_clips.get(i as usize), Some(Some(_))),
            ClipRef::Audio(i) => matches!(self.audio_clips.get(i as usize), Some(Some(_))),
        }
    }

    pub fn add_placement(&mut self, track: usize, clip: ClipRef, start: f64, length: f64, offset: f64, looped: bool) -> i32 {
        if !self.clip_exists(clip) || !(start.is_finite() && length.is_finite() && offset.is_finite()) || length <= 0.0 {
            return -1;
        }
        let total: usize = self.tracks.iter().map(|t| t.placements.len()).sum();
        if total >= MAX_PLACEMENTS {
            return -1;
        }
        let Some(t) = self.tracks.get_mut(track).filter(|t| t.used) else { return -1 };
        let ok = match (t.kind, clip) {
            (TrackKind::Audio, ClipRef::Audio(_)) => true,
            (TrackKind::Synth | TrackKind::Sampler | TrackKind::Midi, ClipRef::Midi(_)) => true,
            _ => false,
        };
        if !ok {
            return -1;
        }
        let id = self.next_pid;
        self.next_pid += 1;
        t.placements.push(Placement { id, clip, start: start.max(0.0), length, offset: offset.max(0.0), looped });
        t.sort();
        self.jump = true;
        id as i32
    }

    fn find_placement(&self, id: u32) -> Option<(usize, usize)> {
        for (ti, t) in self.tracks.iter().enumerate() {
            if let Some(pi) = t.placements.iter().position(|p| p.id == id) {
                return Some((ti, pi));
            }
        }
        None
    }

    pub fn placement(&self, id: u32) -> Option<(usize, Placement)> {
        self.find_placement(id).map(|(t, p)| (t, self.tracks[t].placements[p]))
    }

    /// Moves a placement to `start` on `track` (which must take the same clip type).
    pub fn move_placement(&mut self, id: u32, track: usize, start: f64) -> bool {
        let Some((ti, pi)) = self.find_placement(id) else { return false };
        if !start.is_finite() {
            return false;
        }
        let mut p = self.tracks[ti].placements[pi];
        p.start = start.max(0.0);
        if ti != track {
            let Some(dst) = self.tracks.get(track).filter(|t| t.used) else { return false };
            let ok = matches!((dst.kind, p.clip), (TrackKind::Audio, ClipRef::Audio(_)) | (TrackKind::Synth | TrackKind::Sampler | TrackKind::Midi, ClipRef::Midi(_)));
            if !ok {
                return false;
            }
            self.tracks[ti].placements.remove(pi);
            self.tracks[ti].sort();
            self.tracks[track].placements.push(p);
        } else {
            self.tracks[ti].placements[pi] = p;
        }
        self.tracks[track].sort();
        self.jump = true;
        true
    }

    pub fn trim_placement(&mut self, id: u32, start: f64, length: f64, offset: f64, looped: bool) -> bool {
        let Some((ti, pi)) = self.find_placement(id) else { return false };
        if !(start.is_finite() && length.is_finite() && offset.is_finite()) || length <= 0.0 {
            return false;
        }
        let p = &mut self.tracks[ti].placements[pi];
        p.start = start.max(0.0);
        p.length = length;
        p.offset = offset.max(0.0);
        p.looped = looped;
        self.tracks[ti].sort();
        self.jump = true;
        true
    }

    pub fn remove_placement(&mut self, id: u32) -> bool {
        let Some((ti, pi)) = self.find_placement(id) else { return false };
        self.tracks[ti].placements.remove(pi);
        self.tracks[ti].sort();
        self.jump = true;
        true
    }

    // ---- audio path ----

    /// Sends a note event through the track's MIDI effects to its instrument.
    #[inline]
    fn emit(t: &mut Track, sink: &mut Sink, pool: &SamplePool, e: NoteEvent) {
        Self::emit_fx(t, sink, pool, e);
    }

    /// Sends a note event to the track's instrument (track 0: to the main engine's event list).
    fn emit_inst(t: &mut Track, sink: &mut Sink, pool: &SamplePool, e: NoteEvent) {
        if sink.to_synth {
            if *sink.n_ev < MAX_EVENTS {
                sink.ev[*sink.n_ev] = e;
                *sink.n_ev += 1;
            }
            return;
        }
        match t.inst {
            InstKind::Synth => {
                if let Some(syn) = &mut t.synth {
                    t.synth_quiet = 0;
                    if e.on {
                        syn.seq_note_on(e.note, e.vel);
                    } else {
                        syn.seq_note_off(e.note, 0.5);
                    }
                }
            }
            InstKind::Sampler => {
                if let Some(s) = &mut t.smp {
                    if e.on {
                        s.note_on(e.note, e.vel, pool, sink.bpm);
                    } else {
                        s.note_off(e.note);
                    }
                }
            }
            InstKind::DrumKit => {
                if let Some(k) = &mut t.kit {
                    if e.on {
                        k.note_on(e.note, e.vel, pool);
                    } else {
                        k.note_off(e.note);
                    }
                }
            }
            InstKind::PolySynth => {
                if let Some(s) = &mut t.poly {
                    if e.on {
                        s.note_on(e.note, e.vel);
                    } else {
                        s.note_off(e.note);
                    }
                }
            }
            InstKind::SimpleSampler => {
                if let Some(s) = &mut t.ssmp {
                    if e.on {
                        s.note_on(e.note, e.vel, pool);
                    } else {
                        s.note_off(e.note);
                    }
                }
            }
            InstKind::None => {}
        }
    }

    fn release_all(t: &mut Track, sink: &mut Sink, pool: &SamplePool, sr: f32) {
        for i in 0..t.n_active {
            let note = t.active[i].0;
            Self::emit(t, sink, pool, NoteEvent { on: false, note, vel: 0.0 });
        }
        t.n_active = 0;
    }

    fn start_note(t: &mut Track, sink: &mut Sink, pool: &SamplePool, sr: f32, note: u8, vel: f32, end: f64) {
        if let Some(i) = t.active[..t.n_active].iter().position(|a| a.0 == note) {
            Self::emit(t, sink, pool, NoteEvent { on: false, note, vel: 0.0 });
            t.active[i] = t.active[t.n_active - 1];
            t.n_active -= 1;
        }
        if t.n_active >= MAX_ACTIVE {
            return;
        }
        t.active[t.n_active] = (note, end);
        t.n_active += 1;
        Self::emit(t, sink, pool, NoteEvent { on: true, note, vel });
    }

    /// Note-ons for notes starting in [lo, hi), plus offs for held notes ending before hi.
    fn schedule_midi(t: &mut Track, clips: &[Option<MidiClip>], e4: &groove::E4, sink: &mut Sink, pool: &SamplePool, sr: f32, lo: f64, hi: f64) {
        let (lo, hi) = (lo - EPS, hi - EPS);
        let mut i = 0;
        while i < t.n_active {
            if t.active[i].1 < hi {
                let note = t.active[i].0;
                Self::emit(t, sink, pool, NoteEvent { on: false, note, vel: 0.0 });
                t.active[i] = t.active[t.n_active - 1];
                t.n_active -= 1;
            } else {
                i += 1;
            }
        }
        for pi in t.candidates(lo, hi) {
            let p = t.placements[pi];
            let ClipRef::Midi(ci) = p.clip else { continue };
            let Some(Some(c)) = clips.get(ci as usize) else { continue };
            let wa = lo.max(p.start);
            let wb = hi.min(p.end());
            if wa >= wb || c.mute {
                continue;
            }
            let base = p.start - p.offset;
            let (la, lb) = (wa - base, wb - base);
            let looped = (p.looped || c.looped) && c.length > 0.0;
            let pend = p.end();
            let gr = if c.groove >= 0 { e4.grooves.get(c.groove as usize) } else { None };
            let reach = gr.map_or(0.0, |g| g.reach(e4.amount));
            c.segments(looped, la, lb, |off, sa, sb, cs, ce| {
                let mut ni = c.first_at((sa - reach).max(cs - EPS));
                while ni < c.notes.len() && c.notes[ni].start < sb + reach {
                    let n = c.notes[ni];
                    ni += 1;
                    let (st, vf) = match gr {
                        Some(g) => {
                            let (sh, vf) = g.apply(n.start, e4.amount, groove::note_rand(n.id, base + off));
                            let st = (n.start + sh).clamp(cs, (ce - 1.0).max(cs));
                            if st < sa.max(cs - EPS) || st >= sb {
                                continue;
                            }
                            (st, vf)
                        }
                        None => (n.start, 1.0),
                    };
                    if n.mute || (n.chance < 1.0 && t.chance_roll() >= n.chance) {
                        continue;
                    }
                    let mut vel = n.vel * vf;
                    if n.dev != 0.0 {
                        vel += n.dev * t.chance_roll();
                    }
                    let end = (base + off + st + n.len).min(pend).min(base + off + ce);
                    Self::start_note(t, sink, pool, sr, n.pitch, vel.clamp(0.01, 1.0), end);
                }
            });
        }
    }

    /// Starts notes that already sound at tick `a`.
    fn chase_midi(t: &mut Track, clips: &[Option<MidiClip>], sink: &mut Sink, pool: &SamplePool, sr: f32, a: f64) {
        for pi in t.candidates(a, a + EPS) {
            let p = t.placements[pi];
            let ClipRef::Midi(ci) = p.clip else { continue };
            let Some(Some(c)) = clips.get(ci as usize) else { continue };
            if !(p.start < a - EPS && a < p.end()) || c.mute {
                continue;
            }
            let base = p.start - p.offset;
            let looped = (p.looped || c.looped) && c.length > 0.0;
            let pend = p.end();
            let la = a - base;
            c.segments(looped, la, la + EPS, |off, local, _, cs, ce| {
                for ni in c.first_at(cs - EPS)..c.first_at(local - EPS) {
                    let n = c.notes[ni];
                    if n.mute || n.chance < 1.0 || n.start + n.len <= local + EPS {
                        continue;
                    }
                    let end = (base + off + n.start + n.len).min(pend).min(base + off + ce);
                    Self::start_note(t, sink, pool, sr, n.pitch, n.vel, end);
                }
            });
        }
    }

    /// Controller values of the MIDI clips of `t` that change in [lo, hi), or hold at `lo` after a jump.
    fn schedule_ctl(t: &Track, clips: &[Option<MidiClip>], lo: f64, hi: f64, chase: bool) -> [Option<f32>; 2] {
        let mut out = [None; 2];
        for pi in t.candidates(lo - EPS, hi) {
            let p = t.placements[pi];
            let ClipRef::Midi(ci) = p.clip else { continue };
            let Some(Some(c)) = clips.get(ci as usize) else { continue };
            let (wa, wb) = (lo.max(p.start), hi.min(p.end()));
            if wa >= wb || c.mute || c.ctl.is_empty() {
                continue;
            }
            let base = p.start - p.offset;
            let looped = (p.looped || c.looped) && c.length > 0.0;
            c.segments(looped, wa - base, wb - base, |_, la, lb, _, _| {
                let got = if chase { c.ctl_at(la) } else { c.ctl_in(la, lb) };
                for k in 0..2 {
                    if got[k].is_some() {
                        out[k] = got[k];
                    }
                }
            });
        }
        out
    }

    /// The newest placement sounding at `a`, crossfaded over `XFADE_S` from the one it follows
    /// when that one overlaps it or ends where it starts.
    fn render_audio(t: &mut Track, clips: &[Option<AudioClip>], pool: &SamplePool, a: f64, bpm: f64, lp: Option<(f64, f64)>) -> (f32, f32) {
        let spt = 60.0 / (bpm * PPQN);
        let xf = XFADE_S / spt;
        let mut found: Option<Placement> = None;
        let mut prev: Option<Placement> = None;
        for pi in t.candidates(a - xf, a + EPS) {
            let p = t.placements[pi];
            if p.start <= a + EPS && a < p.end() {
                if let Some(f) = found {
                    prev = Some(f);
                }
                found = Some(p);
            } else if p.start <= a + EPS && a < p.end() + xf && found.is_none() {
                prev = Some(p);
            }
        }
        let Some(p) = found else {
            t.play.placement = NONE;
            if let Some(st) = &mut t.stretch {
                st.idle();
            }
            return (0.0, 0.0);
        };
        let key = (p.id as u64) << 32 | t.epoch as u64;
        let (l, r) = Self::audio_at(&p, &mut t.play, t.stretch.as_deref_mut(), key, clips, pool, a, bpm, t.sr, lp);
        let Some(q) = prev.filter(|q| q.end() >= p.start - EPS && q.start < p.start) else { return (l, r) };
        let w = ((a - p.start) / xf).clamp(0.0, 1.0) as f32;
        if w >= 1.0 {
            return (l, r);
        }
        let mut play = AudioPlay { placement: q.id, anchor_tick: q.start - q.offset, anchor_src: 0.0, beats: clips::BeatsState::default() };
        let (ql, qr) = Self::audio_at(&q, &mut play, None, 0, clips, pool, a, bpm, t.sr, lp);
        let (gi, go) = xfade_gains(w, t.xfade_eq);
        (l * gi + ql * go, r * gi + qr * go)
    }

    #[allow(clippy::too_many_arguments)]
    fn audio_at(p: &Placement, play: &mut AudioPlay, st: Option<&mut stretch::Stretcher>, key: u64, clips: &[Option<AudioClip>], pool: &SamplePool, a: f64, bpm: f64, sr: f32, lp: Option<(f64, f64)>) -> (f32, f32) {
        let p = *p;
        let ClipRef::Audio(ci) = p.clip else { return (0.0, 0.0) };
        let Some(Some(c)) = clips.get(ci as usize) else { return (0.0, 0.0) };
        let Some(s) = pool.get(c.sample) else { return (0.0, 0.0) };
        if c.mute {
            return (0.0, 0.0);
        }
        let spt = 60.0 / (bpm * PPQN);
        let local = (a - p.start + p.offset).max(0.0);
        let looped = p.looped || c.looped;
        let (lo, hi);
        let (pos, mut g, tail_s);
        let mut stretched: Option<(f32, f32)> = None;
        let mut taps = Taps::one(0.0, 1.0);
        if c.warp && c.warp_valid() {
            lo = c.beat_to_src(c.beat_start);
            hi = c.beat_to_src(c.beat_end);
            let blen = c.beat_end - c.beat_start;
            let mut beats = local / PPQN;
            if looped && blen > 0.0 {
                beats = c.loop_wrap(beats, blen);
            } else if beats >= blen {
                return (0.0, 0.0);
            }
            tail_s = if looped { f64::INFINITY } else { (blen - beats) * 60.0 / bpm };
            play.placement = p.id;
            match st {
                Some(st) if stretch::is_stretch_mode(c.mode) => {
                    let src = warp::ClipSource {
                        c,
                        s,
                        base: p.start - p.offset,
                        a,
                        tps: bpm / 60.0 * PPQN / sr as f64,
                        looped: looped && blen > 0.0,
                        lo,
                        hi,
                        rev: c.reverse,
                        tloop: lp,
                    };
                    stretched = Some(st.tick(key, &c.stretch_cfg(c.ratio()), &src));
                    pos = 0.0;
                    g = 1.0;
                }
                st => {
                    if let Some(st) = st {
                        st.idle();
                    }
                    let Some(tp) = c.warped_pos_st(&mut play.beats, s, c.beat_start + beats, bpm) else { return (0.0, 0.0) };
                    taps = tp;
                    pos = tp.x[0];
                    g = 1.0;
                }
            }
        } else {
            let (l0, h0) = c.region(s);
            lo = l0;
            hi = h0;
            let speed = s.rate as f64 * c.ratio();
            let src_per_tick = speed * spt;
            if play.placement != p.id {
                *play = AudioPlay { placement: p.id, anchor_tick: p.start - p.offset, anchor_src: 0.0, beats: clips::BeatsState::default() };
            }
            let mut rel = play.anchor_src + (a - play.anchor_tick) * src_per_tick;
            let r = hi - lo;
            if r <= 0.0 {
                return (0.0, 0.0);
            }
            if looped {
                rel = if rel < 0.0 { rel.rem_euclid(r) } else { c.loop_wrap(rel, r) };
            } else if rel >= r || rel < 0.0 {
                return (0.0, 0.0);
            }
            pos = lo + rel;
            g = 1.0;
            tail_s = if looped { f64::INFINITY } else { (r - rel) / speed };
            taps = Taps::one(pos, 1.0);
            if let Some(st) = st {
                st.idle();
            }
        }
        let _ = pos;
        if c.reverse {
            for x in &mut taps.x {
                *x = lo + hi - 1.0 - *x;
            }
        }
        let since = (a - p.start) * spt;
        let until = ((p.end() - a) * spt).min(tail_s).max(0.0);
        if c.fade_in > 0.0 {
            g *= AudioClip::fade_gain((since / c.fade_in as f64).min(1.0) as f32, c.fade_in_curve, c.fade_in_shape);
        }
        if c.fade_out > 0.0 {
            g *= AudioClip::fade_gain((until / c.fade_out as f64).min(1.0) as f32, c.fade_out_curve, c.fade_out_shape);
        }
        let (l, r) = match stretched {
            Some(v) => v,
            None => taps.read(s),
        };
        let k = g * c.gain * c.env_gain(local);
        (l * k * (1.0 - c.pan).min(1.0), r * k * (1.0 + c.pan).min(1.0))
    }

    /// Keeps unwarped audio at its current source position across a tempo change.
    fn rebase_tempo(&mut self, a: f64, old_bpm: f64) {
        let spt_old = 60.0 / (old_bpm * PPQN);
        for t in &mut self.tracks {
            if t.kind != TrackKind::Audio || t.play.placement == NONE {
                continue;
            }
            let Some(p) = t.placements.iter().find(|p| p.id == t.play.placement) else { continue };
            let ClipRef::Audio(ci) = p.clip else { continue };
            let Some(Some(c)) = self.audio_clips.get(ci as usize) else { continue };
            let Some(s) = self.pool.get(c.sample) else { continue };
            let spt = s.rate as f64 * c.ratio() * spt_old;
            t.play.anchor_src += (a - t.play.anchor_tick) * spt;
            t.play.anchor_tick = a;
        }
    }

    /// One sample of the whole session with track 0 silent (tests and offline renders).
    pub fn process_sample(&mut self, bpm: f32) -> SessionOut {
        let o = self.render(bpm);
        let (l, r) = self.mix(0.0, 0.0);
        SessionOut { l: o.l + l, r: o.r + r, g0: o.g0 }
    }

    /// Instruments and clips for one sample at tempo `bpm`; synth-track note events are left in
    /// `events()`, track signals wait for `mix`. Returns preview and metronome.
    #[inline]
    pub fn render(&mut self, bpm: f32) -> SessionOut {
        self.n_events = 0;
        let bpm = (self.auto.tempo.map_or(bpm as f64, |t| t)).clamp(20.0, 999.0);
        let sr = self.sr;
        if bpm != self.bpm {
            if self.bpm > 0.0 && self.playing {
                let a = self.current_tick();
                self.rebase_tempo(a, self.bpm);
                self.anchor_tick = a;
                self.anchor_n = 0;
            }
            self.bpm = bpm;
        }
        self.midifx_tick();
        if self.rec.state == input::REC_COUNT_IN {
            self.tick_count_in();
        }
        self.rec_tick();
        self.auto_tick();
        if self.n_input > 0 {
            self.process_input();
        }
        let beats = self.pos / PPQN;
        let Self { pool, midi_clips, audio_clips, tracks, events, n_events, taps, ctl0, e4, .. } = self;
        *ctl0 = [None; 2];
        if self.pending_release {
            self.pending_release = false;
            for (ti, t) in tracks.iter_mut().enumerate() {
                let mut sink = Sink { ev: events, n_ev: n_events, to_synth: ti == 0 && t.inst == InstKind::Synth, bpm: bpm as f32 };
                Self::release_all(t, &mut sink, pool, sr);
                Self::midifx_flush_now(t, &mut sink, pool);
                t.inst_all_off();
                t.play.placement = NONE;
            }
        }
        for t in tracks.iter_mut() {
            t.dry = [0.0; 2];
        }
        if !self.playing && self.stop_fade > 0 {
            let g = (self.stop_fade as f64 / (XFADE_S * sr as f64).max(1.0)) as f32;
            for t in tracks.iter_mut().filter(|t| t.used && t.kind == TrackKind::Audio && !t.placements.is_empty()) {
                let (l, r) = Self::render_audio(t, audio_clips, pool, self.stop_tick, bpm, None);
                t.dry = [l * g, r * g];
            }
            self.stop_tick += bpm / 60.0 * PPQN / sr as f64;
            self.stop_fade -= 1;
        }
        if self.playing {
            let tps = bpm / 60.0 * PPQN / sr as f64;
            let a = self.anchor_tick + self.anchor_n as f64 * tps;
            let mut b = a + tps;
            let wrap = self.loop_on && a < self.loop_end - EPS && b >= self.loop_end - EPS;
            if wrap {
                b = self.loop_end;
            }
            let lo = self.ev_lo.take().unwrap_or(a);
            let lp = if self.loop_on { Some((self.loop_start, self.loop_end)) } else { None };
            let chase = self.jump;
            let ctl_lo = if !chase && (lo - self.ctl_hi).abs() < 1e-6 { self.ctl_hi } else { lo };
            self.ctl_hi = b;
            if self.jump {
                self.jump = false;
                for (ti, t) in tracks.iter_mut().enumerate() {
                    if !t.used {
                        continue;
                    }
                    t.epoch = t.epoch.wrapping_add(1);
                    let mut sink = Sink { ev: events, n_ev: n_events, to_synth: ti == 0 && t.inst == InstKind::Synth, bpm: bpm as f32 };
                    Self::release_all(t, &mut sink, pool, sr);
                    t.play.placement = NONE;
                    if t.kind != TrackKind::Audio && t.frozen.is_none() {
                        Self::chase_midi(t, midi_clips, &mut sink, pool, sr, lo);
                    }
                }
            }
            for (ti, t) in tracks.iter_mut().enumerate() {
                if !t.used || t.placements.is_empty() && t.n_active == 0 && t.frozen.is_none() {
                    continue;
                }
                if let Some(f) = t.frozen {
                    if let Some(smp) = pool.get(f.sample) {
                        let x = a / PPQN * 60.0 / f.bpm * smp.rate as f64;
                        let (l, r) = smp.read2(x);
                        t.dry = [l, r];
                    }
                } else if t.kind == TrackKind::Audio {
                    let (l, r) = Self::render_audio(t, audio_clips, pool, a, bpm, lp);
                    t.dry = [l, r];
                } else {
                    let mut sink = Sink { ev: events, n_ev: n_events, to_synth: ti == 0 && t.inst == InstKind::Synth, bpm: bpm as f32 };
                    Self::schedule_midi(t, midi_clips, e4, &mut sink, pool, sr, lo, b);
                    let ctl = Self::schedule_ctl(t, midi_clips, ctl_lo, b, chase);
                    if ti == 0 {
                        *ctl0 = [ctl[0].map(|v| v * clips::CLIP_BEND_ST), ctl[1]];
                    } else if let (Some(v), Some(p)) = (ctl[0], t.poly.as_deref_mut()) {
                        p.set_bend(v * clips::CLIP_BEND_ST);
                    } else if let Some(syn) = &mut t.synth {
                        if let Some(v) = ctl[0] {
                            syn.pitch_bend_st = v * clips::CLIP_BEND_ST;
                        }
                        if let Some(v) = ctl[1] {
                            syn.mod_wheel = v;
                        }
                    }
                }
            }
            if self.metronome.on && (!self.metronome.rec_only || self.rec.state == input::REC_ON) {
                if let Some(accent) = self.console.click_beat(lo, b, self.metronome.beats_per_bar) {
                    self.metronome.trigger(accent, sr);
                }
            }
            self.pos = a;
            self.anchor_n += 1;
            if wrap {
                let over = (a + tps - self.loop_end).max(0.0);
                for (ti, t) in tracks.iter_mut().enumerate() {
                    let mut sink = Sink { ev: events, n_ev: n_events, to_synth: ti == 0 && t.inst == InstKind::Synth, bpm: bpm as f32 };
                    Self::release_all(t, &mut sink, pool, sr);
                }
                self.anchor_tick = self.loop_start + over;
                self.anchor_n = 0;
                self.ev_lo = Some(self.loop_start);
                self.jump = true;
            }
        }
        let audible_mask = self.console.update(tracks);
        let coef = self.coef;
        let synth_hold = (SYNTH_SLEEP_S * sr) as u32;
        let mut g0 = [1.0, 1.0];
        for (ti, t) in tracks.iter_mut().enumerate() {
            if !t.used {
                continue;
            }
            let audible = audible_mask >> ti & 1 != 0;
            let g = t.strip.step(audible, coef);
            if ti == 0 {
                g0 = g;
            }
            if ti == 0 && t.inst == InstKind::Synth || t.frozen.is_some() {
            } else {
                match t.inst {
                    InstKind::Sampler => {
                        if let Some(s) = &mut t.smp {
                            if !s.is_idle() {
                                let (l, r) = s.render(pool, bpm as f32);
                                t.dry = [l, r];
                            }
                        }
                    }
                    InstKind::DrumKit => {
                        if let Some(k) = &mut t.kit {
                            let (l, r) = k.render(pool, taps, bpm as f32, beats);
                            t.dry = [l, r];
                        }
                    }
                    InstKind::Synth => {
                        if let Some(syn) = &mut t.synth {
                            if syn.active_voice_count() > 0 || syn.arp.held_len() > 0 || t.synth_quiet < synth_hold {
                                syn.bpm = bpm as f32;
                                let (mut l, mut r) = ([0.0_f32], [0.0_f32]);
                                syn.process_block(&mut l, &mut r);
                                t.dry = [l[0], r[0]];
                                let quiet = l[0].abs() < 1e-6 && r[0].abs() < 1e-6 && syn.active_voice_count() == 0;
                                t.synth_quiet = if quiet { t.synth_quiet.saturating_add(1) } else { 0 };
                            }
                        }
                    }
                    InstKind::PolySynth => {
                        if let Some(s) = &mut t.poly {
                            let (l, r) = s.render();
                            t.dry = [l, r];
                        }
                    }
                    InstKind::SimpleSampler => {
                        if let Some(s) = &mut t.ssmp {
                            let (l, r) = s.render(pool);
                            t.dry = [l, r];
                        }
                    }
                    InstKind::None => {}
                }
            }
        }
        let (pl, pr) = self.preview.tick(pool, sr, bpm);
        let click = self.metronome.tick();
        SessionOut { l: pl + click, r: pr + click, g0 }
    }

    /// Track inserts, faders and sends in track order, then the send buses; `l0`/`r0` is track 0
    /// before its strip. A sidechain key from a later track or a send return is one sample old.
    #[inline]
    pub fn mix(&mut self, l0: f32, r0: f32) -> (f32, f32) {
        let bpm = if self.bpm > 0.0 { self.bpm as f32 } else { 120.0 };
        let beats = self.pos / PPQN;
        let coef = self.coef;
        let Self { tracks, sends, taps, capture, master, console, .. } = self;
        let (mut ml, mut mr) = (0.0_f32, 0.0_f32);
        let mut bus = [[0.0_f32; 2]; 2];
        let mut listen = [0.0_f32; 2];
        for (ti, t) in tracks.iter_mut().enumerate() {
            if !t.used {
                continue;
            }
            let (dl, dr) = if ti == 0 { (l0 + t.dry[0], r0 + t.dry[1]) } else { (t.dry[0], t.dry[1]) };
            let pg = t.strip.pre_step(coef);
            let (dl, dr) = (dl * pg, dr * pg);
            let (fl, fr) = if t.frozen.is_some() { (dl, dr) } else { t.fx.process(dl, dr, taps, bpm, beats) };
            if let Some((ct, buf)) = capture {
                if *ct == ti && buf.len() + 2 <= buf.capacity() {
                    buf.push(fl);
                    buf.push(fr);
                }
            }
            let g = t.strip.current();
            let (l, r) = (fl * g[0], fr * g[1]);
            if t.strip.sends_on() {
                let sg = t.strip.send_gains();
                for k in 0..2 {
                    bus[k][0] += fl * sg[k][0];
                    bus[k][1] += fr * sg[k][1];
                }
            }
            if ti < TAP_SEND {
                taps[ti] = [l, r];
            }
            if let Some(pre) = console.listens(ti) {
                let (a, b) = if pre { (fl, fr) } else { (l, r) };
                listen[0] += a;
                listen[1] += b;
            }
            t.peak[0] = t.peak[0].max(l.abs());
            t.peak[1] = t.peak[1].max(r.abs());
            if let Some(m) = &mut t.loud {
                m.push(l, r);
            }
            ml += l;
            mr += r;
        }
        for (k, b) in sends.iter_mut().enumerate() {
            let g = b.strip.step(!b.strip.mute, coef);
            let pg = b.strip.pre_step(coef);
            if bus[k] == [0.0; 2] && b.fx.idle() {
                taps[TAP_SEND + k] = [0.0; 2];
                if let Some(m) = &mut b.loud {
                    m.push(0.0, 0.0);
                }
                continue;
            }
            let (fl, fr) = b.fx.process(bus[k][0] * pg, bus[k][1] * pg, taps, bpm, beats);
            let (l, r) = (fl * g[0], fr * g[1]);
            taps[TAP_SEND + k] = [l, r];
            b.peak[0] = b.peak[0].max(l.abs());
            b.peak[1] = b.peak[1].max(r.abs());
            if let Some(m) = &mut b.loud {
                m.push(l, r);
            }
            ml += l;
            mr += r;
        }
        let out = master.process(ml, mr, taps, bpm, beats, coef);
        if console.listen {
            return (listen[0], listen[1]);
        }
        out
    }

    /// Track 0 level after its strip, for the meters.
    #[inline]
    pub fn meter0(&mut self, l: f32, r: f32) {
        let p = &mut self.tracks[0].peak;
        p[0] = p[0].max(l.abs());
        p[1] = p[1].max(r.abs());
    }

    pub const STATE_HEAD: usize = 12;
    pub const STATE_PER_TRACK: usize = 8;
    pub const STATE_LEN: usize = Self::STATE_HEAD + MAX_TRACKS * Self::STATE_PER_TRACK;

    /// Compact read-back; clears the peak meters.
    pub fn write_state(&mut self, out: &mut [f32]) {
        if out.len() < Self::STATE_LEN {
            return;
        }
        let bpm = if self.bpm > 0.0 { self.bpm } else { 120.0 };
        out[0] = self.playing as u8 as f32;
        out[1] = self.pos as f32;
        out[2] = (self.pos / PPQN) as f32;
        out[3] = bpm as f32;
        out[4] = self.loop_on as u8 as f32;
        out[5] = self.loop_start as f32;
        out[6] = self.loop_end as f32;
        out[7] = self.preview.active() as u8 as f32;
        out[8] = self.preview.position() as f32;
        out[9] = self.metronome.on as u8 as f32;
        out[10] = self.pool.count() as f32;
        out[11] = self.tracks.iter().filter(|t| t.used).count() as f32;
        for (i, t) in self.tracks.iter_mut().enumerate() {
            let o = &mut out[Self::STATE_HEAD + i * Self::STATE_PER_TRACK..][..Self::STATE_PER_TRACK];
            o[0] = t.used as u8 as f32;
            o[1] = t.kind as u8 as f32;
            o[2] = t.peak[0];
            o[3] = t.peak[1];
            o[4] = if t.play.placement == NONE { -1.0 } else { t.play.placement as f32 };
            o[5] = (t.n_active + t.inst_voices()) as f32;
            o[6] = t.placements.len() as f32;
            o[7] = (t.strip.mute as u8 | (t.strip.solo as u8) << 1) as f32;
            t.peak = [0.0; 2];
        }
    }
}
