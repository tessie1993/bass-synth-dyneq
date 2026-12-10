//! The engine side of the CONVOLVE module's impulse: which impulse the patch asks for, getting it
//! prepared off the audio thread, the patch's reference to an imported impulse and the notice when
//! that impulse is not on this device.
//!
//! Hosts that render offline (tests, the native engine) prepare inline: `process_block` calls
//! `conv_service_inline` between blocks. The AudioWorklet host sets `inline` off; the page asks
//! `conv_request` what is wanted, prepares it with its own engine-less wasm instance and hands the
//! kernel over with `conv_install`. A request carries a token; a kernel prepared for an older
//! request is refused, so a knob that kept moving is always caught up with.

use crate::fx::convolve::builtin::{self, BUILTIN_NAMES};
use crate::fx::convolve::kernel::ConvKernel;
use crate::fx::convolve::prepare::{Report, Shape};
use crate::fx::convolve::{self, IrSource, C_IR, X2_CONV, X2_IN_CONV};
use crate::BassSynthEngine;
use std::sync::Arc;

/// What a patch keeps about an imported impulse so it can find it on another device, or fall back
/// to a built-in of the same kind: library id, content hash, length, channels and name.
#[derive(Clone, Debug, PartialEq)]
pub struct IrRef {
    pub id: u32,
    pub hash: String,
    pub seconds: f32,
    pub channels: u32,
    pub name: String,
}

const NAME_MAX: usize = 64;

impl IrRef {
    /// `id<TAB>hash<TAB>seconds<TAB>channels<TAB>name` (the patch line `IR=` holds it).
    pub fn to_text(&self) -> String {
        format!(
            "{}\t{}\t{}\t{}\t{}",
            self.id, self.hash, self.seconds, self.channels, self.name
        )
    }

    pub fn parse(s: &str) -> Option<Self> {
        let mut f = s.trim_end_matches(['\r', '\n']).splitn(5, '\t');
        let id = f.next()?.trim().parse::<u32>().ok()?;
        let hash: String = f
            .next()?
            .trim()
            .chars()
            .filter(|c| c.is_ascii_hexdigit())
            .take(32)
            .collect();
        let seconds = f.next()?.trim().parse::<f32>().ok().filter(|s| s.is_finite())?.max(0.0);
        let channels = f.next()?.trim().parse::<u32>().ok()?.clamp(1, 2);
        let name: String = f
            .next()
            .unwrap_or("")
            .chars()
            .filter(|c| !c.is_control())
            .take(NAME_MAX)
            .collect();
        Some(Self {
            id,
            hash,
            seconds,
            channels,
            name,
        })
    }
}

/// A preparation the host should run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConvRequest {
    pub token: u32,
    pub source: IrSource,
    pub shape: Shape,
    pub sample_rate: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Key {
    ir: u32,
    shape: [u32; 5],
    sr: u32,
}

#[derive(Default)]
pub struct ConvHost {
    /// Prepare inside `process_block` (offline hosts); the worklet host turns it off.
    pub inline: bool,
    token: u32,
    asked: Option<(Key, u32)>,
    installed: Option<Key>,
    pub reference: Option<IrRef>,
    /// What the user should be told about the impulse playing (a missing import).
    pub notice: Option<String>,
    /// Report of the impulse playing: length, channels, cut, normalisation.
    pub report: Option<Report>,
    staging: Vec<f32>,
    staging_token: u32,
}

impl ConvHost {
    pub fn new() -> Self {
        Self {
            inline: true,
            ..Self::default()
        }
    }
}

/// Longest kernel blob a host may stage (a full stereo kernel plus its header).
pub const STAGING_MAX: usize = 2 * 800_000;

impl BassSynthEngine {
    fn conv_key(&self) -> Option<Key> {
        let x = &self.params.fx_params.x2;
        if x[X2_IN_CONV] < 0.5 {
            return None;
        }
        let s = convolve::shape_of(&self.params.fx_params);
        Some(Key {
            ir: x[X2_CONV + C_IR].round().to_bits(),
            shape: [
                s.size.to_bits(),
                s.min_phase as u32,
                s.attack.to_bits(),
                s.decay.to_bits(),
                s.damp.to_bits(),
            ],
            sr: self.sample_rate.to_bits(),
        })
    }

    /// The preparation the module needs now, or None when the impulse playing (or on its way) is
    /// the one the controls ask for or the module is not in the rack. Drops kernels the audio
    /// thread let go of: call between blocks.
    pub fn conv_request(&mut self) -> Option<ConvRequest> {
        self.fx.conv_collect();
        let key = self.conv_key()?;
        if self.conv.installed == Some(key) {
            return None;
        }
        let token = match self.conv.asked {
            Some((k, t)) if k == key => t,
            _ => {
                self.conv.token = self.conv.token.wrapping_add(1).max(1);
                self.conv.asked = Some((key, self.conv.token));
                self.conv.token
            }
        };
        Some(ConvRequest {
            token,
            source: IrSource::from_param(self.params.fx_params.x2[X2_CONV + C_IR]),
            shape: convolve::shape_of(&self.params.fx_params),
            sample_rate: self.sample_rate,
        })
    }

    /// Takes a kernel prepared for request `token`; false (and the kernel dropped) when the
    /// controls have moved on since. Between blocks only.
    pub fn conv_install(&mut self, token: u32, kernel: Arc<ConvKernel>, report: Report) -> bool {
        match self.conv.asked {
            Some((key, t)) if t == token && token != 0 => {
                self.fx.conv_install(kernel);
                self.conv.installed = Some(key);
                self.conv.report = Some(report);
                true
            }
            _ => false,
        }
    }

    /// Built-in played in place of imported impulse `id` that is not on this device, and the
    /// notice saying so.
    pub fn conv_fallback(&mut self, id: u32) -> usize {
        let (name, seconds) = match &self.conv.reference {
            Some(r) if r.id == id => (r.name.clone(), r.seconds),
            _ => (String::new(), 0.0),
        };
        let b = builtin::fallback_for(&name, seconds);
        let what = if name.is_empty() {
            "The imported impulse".to_string()
        } else {
            format!("Impulse \"{name}\"")
        };
        self.conv.notice = Some(format!(
            "{what} is not on this device: CONVOLVE plays the built-in {} instead. Import the file again to hear it.",
            BUILTIN_NAMES[b]
        ));
        b
    }

    /// Prepares and installs what `conv_request` asks for, here and now (offline hosts). Imported
    /// impulses are not reachable from here: their built-in fallback plays, with the notice.
    pub fn conv_service_inline(&mut self) {
        let Some(req) = self.conv_request() else {
            return;
        };
        let index = match req.source {
            IrSource::Builtin(i) => {
                self.conv.notice = None;
                i
            }
            IrSource::User(id) => self.conv_fallback(id),
        };
        let (k, rep) = convolve::builtin_kernel(index, req.sample_rate, &req.shape);
        self.conv_install(req.token, k, rep);
    }

    /// Prepares imported PCM for request `token` here (offline hosts and tests).
    pub fn conv_install_pcm(&mut self, token: u32, chans: &[Vec<f32>], rate: f32) -> bool {
        let Some((_, t)) = self.conv.asked else {
            return false;
        };
        if t != token {
            return false;
        }
        let shape = convolve::shape_of(&self.params.fx_params);
        let (k, rep) = convolve::kernel_from_pcm(chans, rate, self.sample_rate, &shape);
        self.conv.notice = None;
        self.conv_install(token, k, rep)
    }

    /// Room for a kernel blob of `len` floats for request `token`; false when too large.
    pub fn conv_stage(&mut self, token: u32, len: usize) -> bool {
        if len > STAGING_MAX {
            return false;
        }
        self.conv.staging = vec![0.0; len];
        self.conv.staging_token = token;
        true
    }

    /// Copies `data` into the staged blob at `at`; false when it does not fit.
    pub fn conv_stage_write(&mut self, at: usize, data: &[f32]) -> bool {
        match self.conv.staging.get_mut(at..at + data.len()) {
            Some(dst) => {
                dst.copy_from_slice(data);
                true
            }
            None => false,
        }
    }

    /// Installs the staged blob; `fallback` true when it is the stand-in for a missing import.
    pub fn conv_stage_install(&mut self, report: Report, fallback: Option<u32>) -> bool {
        let blob = std::mem::take(&mut self.conv.staging);
        let Some(k) = ConvKernel::from_blob(&blob) else {
            return false;
        };
        match fallback {
            Some(id) => {
                self.conv_fallback(id);
            }
            None => self.conv.notice = None,
        }
        let token = self.conv.staging_token;
        self.conv_install(token, Arc::new(k), report)
    }

    /// The reference the patch keeps for the imported impulse in use.
    pub fn conv_set_reference(&mut self, r: Option<IrRef>) {
        self.conv.reference = r;
    }

    /// Patch line for the imported impulse in use, if any.
    pub(crate) fn conv_patch_line(&self) -> Option<String> {
        let id = self.params.fx_params.x2[X2_CONV + C_IR];
        let r = self.conv.reference.as_ref()?;
        (id >= convolve::USER_IR_BASE && r.id == id.round() as u32).then(|| format!("IR={}", r.to_text()))
    }

    /// Reads an `IR=` patch line's value.
    pub(crate) fn conv_patch_read(&mut self, v: &str) {
        self.conv.reference = IrRef::parse(v);
    }

    /// Forgets the patch's reference before another patch loads.
    pub(crate) fn conv_patch_reset(&mut self) {
        self.conv.reference = None;
        self.conv.notice = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fx::convolve::{C_DECAY, C_MIX, C_SIZE};

    fn engine() -> BassSynthEngine {
        let mut e = BassSynthEngine::new(48_000.0);
        e.init_patch();
        e
    }

    fn play(e: &mut BassSynthEngine, blocks: usize) -> Vec<f32> {
        let (mut l, mut r) = ([0.0_f32; 128], [0.0_f32; 128]);
        let mut out = Vec::new();
        for _ in 0..blocks {
            e.process_block(&mut l, &mut r);
            out.extend_from_slice(&l);
        }
        out
    }

    const ON: u32 = 2000 + X2_IN_CONV as u32;
    const IR: u32 = 2000 + (X2_CONV + C_IR) as u32;

    #[test]
    fn a_request_names_what_the_controls_ask_for_and_is_answered_once() {
        let mut e = engine();
        e.conv.inline = false;
        assert!(e.conv_request().is_none(), "module out of the rack");
        e.set_param(ON, 1.0);
        let a = e.conv_request().unwrap();
        assert_eq!(a.source, IrSource::Builtin(0));
        assert_eq!(e.conv_request().unwrap().token, a.token, "same controls, same request");
        e.set_param(2000 + (X2_CONV + C_SIZE) as u32, 2.0);
        let b = e.conv_request().unwrap();
        assert_ne!(b.token, a.token);
        let (k, rep) = convolve::builtin_kernel(0, 48_000.0, &a.shape);
        assert!(!e.conv_install(a.token, k, rep), "a stale kernel is refused");
        let (k, rep) = convolve::builtin_kernel(0, 48_000.0, &b.shape);
        assert!(e.conv_install(b.token, k, rep));
        assert!(e.conv_request().is_none());
        e.set_param(IR, 3.0);
        assert_eq!(e.conv_request().unwrap().source, IrSource::Builtin(3));
    }

    #[test]
    fn the_worklet_path_installs_a_kernel_from_its_blob() {
        let mut e = engine();
        e.conv.inline = false;
        e.set_param(ON, 1.0);
        let req = e.conv_request().unwrap();
        let (k, rep) = convolve::builtin_kernel(2, 48_000.0, &req.shape);
        let blob = k.to_blob();
        assert!(e.conv_stage(req.token, blob.len()));
        for (i, chunk) in blob.chunks(100_000).enumerate() {
            assert!(e.conv_stage_write(i * 100_000, chunk));
        }
        assert!(!e.conv_stage_write(blob.len(), &[0.0]));
        assert!(e.conv_stage_install(rep, None));
        assert!(e.conv_request().is_none());
        e.note_on(45, 0.9);
        let out = play(&mut e, 40);
        assert!(out.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn a_patch_keeps_its_imported_impulse_and_a_device_without_it_falls_back_with_a_notice() {
        let mut e = engine();
        e.set_param(ON, 1.0);
        e.set_param(IR, 40.0);
        let r = IrRef {
            id: 40,
            hash: "00ff12ab00ff12ab".into(),
            seconds: 2.7,
            channels: 2,
            name: "Big Stone Church".into(),
        };
        e.conv_set_reference(Some(r.clone()));
        let text = e.export_patch();
        assert!(text.contains("\nIR=40\t00ff12ab00ff12ab\t2.7\t2\tBig Stone Church\n"));
        let mut other = engine();
        assert!(other.import_patch(&text));
        assert_eq!(other.conv.reference, Some(r));
        assert_eq!(other.get_param(IR), 40.0);
        other.note_on(45, 0.9);
        let out = play(&mut other, 30);
        assert!(out.iter().all(|v| v.is_finite()) && out.iter().any(|v| v.abs() > 1e-3));
        let notice = other.conv.notice.clone().unwrap();
        assert!(
            notice.contains("Big Stone Church") && notice.contains("Hall"),
            "{notice}"
        );
        // A patch without the line forgets the reference.
        assert!(other.import_patch("BSP8\n0=0.5\n"));
        assert_eq!(other.conv.reference, None);
    }

    #[test]
    fn patches_from_before_the_module_load_unchanged_and_leave_it_at_its_defaults() {
        let mut e = engine();
        e.set_param(2000 + crate::fx::X2_LEVEL as u32 + 7, -3.0);
        let new = e.export_patch();
        // Before the module every rack slot past the thirteen modules was stored as 0.
        let old: String = new
            .lines()
            .map(|l| match l.split_once('=').and_then(|(k, _)| k.parse::<u32>().ok()) {
                Some(id @ (2013 | 2029 | 2045 | 2050 | 2057 | 2175..=2188)) => format!("{id}=0"),
                _ => l.to_string(),
            })
            .collect::<Vec<_>>()
            .join("\n");
        let mut other = engine();
        other.set_param(ON, 1.0);
        assert!(other.import_patch(&old));
        assert_eq!(other.get_param(2023), -3.0);
        for id in 2000..2200 {
            if !matches!(id, 2013 | 2029 | 2045 | 2050 | 2057 | 2175..=2188) {
                assert_eq!(other.get_param(id), e.get_param(id), "{id} loads unchanged");
            }
        }
        assert_eq!(other.get_param(ON), 0.0);
        assert_eq!(other.get_param(2050), 13.0, "the new order slot takes its default");
        assert_eq!(other.params.fx_params.order[13], crate::fx::M_CONV);
        assert_eq!(other.get_param(2000 + (X2_CONV + C_SIZE) as u32), 1.0);
        assert_eq!(other.get_param(2000 + (X2_CONV + C_DECAY) as u32), 1.0);
        assert_eq!(other.get_param(2000 + (X2_CONV + C_MIX) as u32), 0.5);
        assert!(other.conv_request().is_none());
        // A current patch keeps whatever the module was set to.
        e.set_param(2000 + (X2_CONV + C_SIZE) as u32, 3.0);
        assert!(other.import_patch(&e.export_patch()));
        assert_eq!(other.get_param(2000 + (X2_CONV + C_SIZE) as u32), 3.0);
    }

    #[test]
    fn reshaping_the_impulse_under_a_held_note_does_not_click() {
        let mut e = engine();
        e.set_param(ON, 1.0);
        e.set_param(2000 + (X2_CONV + C_MIX) as u32, 1.0);
        for o in [100u32, 120, 140] {
            e.set_param(o + 1, 0.0);
        }
        e.note_on(57, 0.8);
        let before = play(&mut e, 300);
        e.set_param(2000 + (X2_CONV + C_DECAY) as u32, 0.2);
        let after = play(&mut e, 400);
        let d2 = |y: &[f32]| {
            y.windows(3)
                .map(|w| (w[2] - 2.0 * w[1] + w[0]).abs())
                .fold(0.0_f32, f32::max)
        };
        let steady = d2(&before[before.len() / 2..]);
        let swap = d2(&after);
        assert!(
            swap <= 1.5 * steady,
            "second difference {swap} across the swap, {steady} before"
        );
        assert!(after.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn references_parse_and_reject_damage() {
        let r = IrRef::parse("17\tABCDEF0123\t1.25\t1\tSmall Room").unwrap();
        assert_eq!(
            (r.id, r.hash.as_str(), r.seconds, r.channels, r.name.as_str()),
            (17, "ABCDEF0123", 1.25, 1, "Small Room")
        );
        assert!(IrRef::parse("x\t\t1\t1\tn").is_none());
        assert!(IrRef::parse("17\th\tNaN\t1\tn").is_none());
        assert_eq!(
            IrRef::parse("17\tab\t1\t3\tA\u{7}B").unwrap().name,
            "AB",
            "control characters dropped"
        );
        assert_eq!(IrRef::parse(&r.to_text()).unwrap(), r);
    }
}
