use bass_synth::BassSynthEngine;

use crate::params::{Params, lin, log, param_plumbing, toggle};
use crate::{Category, ParamInfo, Plugin, PluginInfo, PluginStateReader, Transport, Unit};

static BASS_PARAMS: [ParamInfo; 9] = [
    lin("preset", "Preset", 0.0, 4095.0, 0.0, Unit::None),
    lin("volume", "Volume", 0.0, 150.0, 100.0, Unit::Percent),
    toggle("mono", "Mono", false),
    log("glide", "Glide", 1.0, 5000.0, 1.0, Unit::Ms),
    lin("pitch_bend", "Bend Range", 0.0, 48.0, 2.0, Unit::Semitones),
    lin("macro1", "Macro 1", 0.0, 100.0, 0.0, Unit::Percent),
    lin("macro2", "Macro 2", 0.0, 100.0, 0.0, Unit::Percent),
    lin("macro3", "Macro 3", 0.0, 100.0, 0.0, Unit::Percent),
    lin("macro4", "Macro 4", 0.0, 100.0, 0.0, Unit::Percent),
];

pub static BASS_INFO: PluginInfo = PluginInfo {
    id: "bass_synth",
    name: "Bass Synth",
    short_name: "Bass",
    category: Category::Instrument,
    params: &BASS_PARAMS,
    is_instrument: true,
    audiosuite: false,
};

#[derive(Clone, Copy)]
enum Ev {
    On(u8, u8),
    Off(u8),
    Midi([u8; 3]),
    AllOff,
}

const MAX_EVENTS: usize = 512;

pub struct BassSynth {
    p: Params,
    eng: BassSynthEngine,
    sr: f32,
    preset: Option<usize>,
    events: Vec<(usize, Ev)>,
    l: Vec<f32>,
    r: Vec<f32>,
}

impl BassSynth {
    pub fn new() -> Self {
        BassSynth {
            p: Params::new(&BASS_PARAMS),
            eng: BassSynthEngine::new(48_000.0),
            sr: 48_000.0,
            preset: None,
            events: Vec::with_capacity(MAX_EVENTS),
            l: Vec::new(),
            r: Vec::new(),
        }
    }

    fn update(&mut self) {
        let preset = self.p.v(0).round().max(0.0) as usize;
        if self.preset != Some(preset) {
            self.preset = Some(preset);
            self.eng.apply_preset(preset);
        }
        self.eng.set_param(0, self.p.v(1) / 100.0);
        self.eng.set_param(2, if self.p.on(2) { 1.0 } else { 0.0 });
        self.eng.set_param(3, self.p.v(3));
        self.eng.set_param(4, self.p.v(4));
        for m in 0..4 {
            self.eng.set_param(10 + m as u32, self.p.v(5 + m) / 100.0);
        }
    }

    fn apply(&mut self, ev: Ev) {
        match ev {
            Ev::On(n, v) => self.eng.note_on(n, f32::from(v) / 127.0),
            Ev::Off(n) => self.eng.note_off(n),
            Ev::AllOff => self.eng.all_notes_off(),
            Ev::Midi([s, d1, d2]) => match s & 0xF0 {
                0xB0 if d1 == 1 => self.eng.set_param(1800, f32::from(d2) / 127.0),
                0xB0 if d1 == 120 || d1 == 123 => self.eng.all_notes_off(),
                0xD0 => self.eng.set_param(1801, f32::from(d1) / 127.0),
                _ => {}
            },
        }
    }

    fn push(&mut self, offset: usize, ev: Ev) {
        if self.events.len() < MAX_EVENTS || matches!(ev, Ev::Off(_) | Ev::AllOff) {
            self.events.push((offset, ev));
        }
    }
}

impl Default for BassSynth {
    fn default() -> Self {
        Self::new()
    }
}

struct PatchReader(String);

impl PluginStateReader for PatchReader {
    fn save_state(&mut self) -> Option<Vec<u8>> {
        Some(self.0.clone().into_bytes())
    }
}

impl Plugin for BassSynth {
    param_plumbing!(BASS_INFO);

    fn prepare(&mut self, sample_rate: f32, max_block: usize, _channels: usize) {
        if (sample_rate - self.sr).abs() > 0.5 {
            let patch = self.eng.export_patch();
            self.sr = sample_rate;
            self.eng = BassSynthEngine::new(sample_rate);
            self.eng.import_patch(&patch);
        }
        self.l = vec![0.0; max_block.max(1)];
        self.r = vec![0.0; max_block.max(1)];
    }

    fn reset(&mut self) {
        self.events.clear();
        self.eng.all_notes_off();
    }

    fn set_transport(&mut self, t: &Transport) {
        self.eng.set_param(1, t.tempo as f32);
    }

    fn process(&mut self, io: &mut [Vec<f32>], frames: usize) {
        let frames = frames.min(self.l.len()).min(io.first().map_or(0, Vec::len));
        let mut evs = std::mem::take(&mut self.events);
        evs.sort_by_key(|e| e.0);
        let mut at = 0;
        let mut i = 0;
        while at < frames {
            while i < evs.len() && evs[i].0 <= at {
                self.apply(evs[i].1);
                i += 1;
            }
            let end = evs.get(i).map_or(frames, |e| e.0.min(frames)).max(at + 1).min(frames);
            self.eng.process_block(&mut self.l[at..end], &mut self.r[at..end]);
            at = end;
        }
        for e in &evs[i..] {
            self.apply(e.1);
        }
        evs.clear();
        self.events = evs;
        match io {
            [a] => a.iter_mut().zip(self.l.iter().zip(&self.r)).take(frames).for_each(|(o, (l, r))| *o = 0.5 * (l + r)),
            [a, b, ..] => {
                a[..frames].copy_from_slice(&self.l[..frames]);
                b[..frames].copy_from_slice(&self.r[..frames]);
            }
            [] => {}
        }
    }

    fn tail_samples(&self) -> usize {
        (self.sr * 4.0) as usize
    }

    fn note_on(&mut self, offset: usize, note: u8, velocity: u8) {
        self.push(offset, Ev::On(note, velocity));
    }

    fn note_off(&mut self, offset: usize, note: u8) {
        self.push(offset, Ev::Off(note));
    }

    fn midi(&mut self, offset: usize, msg: [u8; 3]) {
        self.push(offset, Ev::Midi(msg));
    }

    fn all_notes_off(&mut self) {
        self.push(0, Ev::AllOff);
    }

    fn load_state(&mut self, data: &[u8]) -> bool {
        std::str::from_utf8(data).is_ok_and(|s| self.eng.import_patch(s))
    }

    fn state_reader(&mut self) -> Option<Box<dyn PluginStateReader>> {
        Some(Box::new(PatchReader(self.eng.export_patch())))
    }
}
