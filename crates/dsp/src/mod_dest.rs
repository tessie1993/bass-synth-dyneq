//! Matrix destinations reached through the parameter table: a row offsets the knob along its own
//! range and law (`param_meta::to_norm` / `from_norm`), 100% being the whole travel. `scope` says
//! where the offset lands: on the voice that produced it, or engine-wide from the newest voice.
//! Smoothed knobs take the offset on top of their smoothed value.

use crate::envelope::{self, ENV_MOD_FIELDS};
use crate::filter::SynthFilterParams;
use crate::mixer::{self, MixGains};
use crate::modulation::{ModSlot, NUM_ENVS, NUM_MOD_SLOTS};
use crate::osc::OscParams;
use crate::param_meta::{self, ParamMeta};
use crate::BassSynthEngine;

pub const NO_DEST: u8 = u8::MAX;
/// First `env_mod` field of the stage curves (attack, decay, release), then START and END.
pub const ENV_MOD_CURVES: usize = 7;
pub const ENV_MOD_START: usize = 10;
/// END of ENV 1: the amp always releases to zero, so it is no destination.
const AMP_END: u32 = envelope::EXTRA_PARAM_BASE + envelope::X_END;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// An oscillator knob, per voice.
    Osc,
    /// A filter knob, per voice.
    Filter,
    /// An envelope knob, per voice, applied from the next sample like the envelope times.
    Env,
    /// Glide time, glide curve and velocity tracking of the voice.
    Voice,
    /// Filter balance and bus sends, per voice, on the smoothed mixer gains.
    Mix,
    /// Bus, MAIN and DIRECT levels: one value for the engine, on the smoothed mixer gains.
    Out,
    /// An engine knob with no smoothing: it follows the newest voice and holds while none sounds.
    Global,
}

impl Scope {
    /// One value for the whole engine, taken from the newest voice.
    #[inline]
    pub fn engine_wide(self) -> bool {
        matches!(self, Scope::Out | Scope::Global)
    }
}

/// Where table destination `id` is applied; `None` for ids the matrix reaches another way or not at all.
pub fn scope(id: u32) -> Option<Scope> {
    Some(match id {
        3 | 1803 | 2400 => Scope::Voice,
        100..=159 if matches!((id - 100) % 20, 11 | 12) => Scope::Osc,
        1816..=1818 => Scope::Osc,
        187 | 197 => Scope::Filter,
        2200..=2235 if matches!((id - 2200) % 12, 0 | 1 | 3 | 4 | 9) => Scope::Osc,
        2500..=2559 if matches!((id - 2500) % 20, 0 | 2..=15 | 17 | 19) => Scope::Osc,
        crate::multisample::PARAM_BASE..=crate::multisample::PARAM_END
            if matches!(
                (id - crate::multisample::PARAM_BASE) % crate::multisample::PARAM_STRIDE,
                1 | 4..=11
            ) =>
        {
            Scope::Osc
        }
        crate::osc_opts::OPT_BASE..=crate::osc_opts::OPT_END
            if (id - crate::osc_opts::OPT_BASE) % crate::osc_opts::OPT_STRIDE == crate::osc_opts::K_RATIO =>
        {
            Scope::Osc
        }
        crate::sample_play::PARAM_BASE..=crate::sample_play::PARAM_END
            if crate::sample_play::param_slot(id).is_some_and(|(_, k)| crate::sample_play::is_mod_key(k)) =>
        {
            Scope::Osc
        }
        2300..=2304 | 2310..=2323 => Scope::Mix,
        2340 | 2341 | 2344 | 2345 => Scope::Out,
        envelope::CURVE_PARAM_BASE..=2421 => Scope::Env,
        envelope::EXTRA_PARAM_BASE..=envelope::EXTRA_PARAM_END
            if matches!(
                (id - envelope::EXTRA_PARAM_BASE) % 10,
                envelope::X_START | envelope::X_END
            ) && id != AMP_END =>
        {
            Scope::Env
        }
        // the continuous arp knobs are offset inside the arp tick instead (`modulation::arp_extra_slot`)
        3710 => Scope::Global,
        _ => return None,
    })
}

/// Builds the parameter table, off the audio thread, once a row takes table destination `id`: the
/// audio path then only looks laws up.
pub fn warm(id: u32) {
    if scope(id).is_some() || crate::modulation::arp_extra_slot(id).is_some() {
        let _ = param_meta::meta(id);
    }
}

/// Arp knob `k` of `modulation::ARP_EXTRA_IDS` moved by `off` travels along its law (see `offset`).
pub fn arp_extra(k: usize, base: f32, off: f32) -> f32 {
    // No row: the table is not looked up, so it is never built on the audio thread
    if off == 0.0 {
        return base;
    }
    match param_meta::meta(crate::modulation::ARP_EXTRA_IDS[k]) {
        Some(m) => offset(m, base, off),
        None => base,
    }
}

/// Table destinations whose knob rests in the middle of its travel.
pub fn centred(id: u32) -> bool {
    matches!(id, 1803 | 2500 | 2520 | 2540)
        || (crate::multisample::PARAM_BASE..=crate::multisample::PARAM_END).contains(&id)
            && (id - crate::multisample::PARAM_BASE) % crate::multisample::PARAM_STRIDE == 11
        || crate::sample_play::param_slot(id).is_some_and(|(_, k)| k == crate::sample_play::K_WIN_SKEW)
}

/// `base` moved by `off` knob travels along the parameter's law, kept inside its range; exactly `base` at zero.
#[inline]
pub fn offset(m: &ParamMeta, base: f32, off: f32) -> f32 {
    if off == 0.0 {
        base
    } else {
        param_meta::from_norm(m, param_meta::to_norm(m, base) + off)
    }
}

fn osc_field(o: &mut [OscParams; 3], id: u32) -> Option<&mut f32> {
    Some(match id {
        100..=159 => {
            let p = &mut o[((id - 100) / 20) as usize];
            match (id - 100) % 20 {
                11 => &mut p.phase,
                12 => &mut p.phase_rand,
                _ => return None,
            }
        }
        1816..=1818 => &mut o[(id - 1816) as usize].sync_var,
        2200..=2235 => {
            let p = &mut o[((id - 2200) / 12) as usize];
            match (id - 2200) % 12 {
                0 => &mut p.smp_start,
                1 => &mut p.smp_end,
                3 => &mut p.smp_loop_start,
                4 => &mut p.smp_loop_end,
                9 => &mut p.smp_bpm,
                _ => return None,
            }
        }
        crate::osc_opts::OPT_BASE..=crate::osc_opts::OPT_END => {
            let rel = id - crate::osc_opts::OPT_BASE;
            if rel % crate::osc_opts::OPT_STRIDE != crate::osc_opts::K_RATIO {
                return None;
            }
            &mut o[(rel / crate::osc_opts::OPT_STRIDE) as usize].opts.ratio
        }
        2500..=2559 => {
            let p = &mut o[((id - 2500) / 20) as usize];
            match (id - 2500) % 20 {
                0 => &mut p.scan,
                2 => &mut p.uni_range,
                3 => &mut p.uni_wt,
                4 => &mut p.uni_warp1,
                5 => &mut p.uni_warp2,
                6 => &mut p.uni_start,
                7 => &mut p.uni_span,
                8 => &mut p.gran_density,
                9 => &mut p.gran_len_ms,
                k @ 10..=15 => &mut p.gran_rand[(k - 10) as usize],
                17 => &mut p.spec_cut,
                19 => &mut p.spec_mix,
                _ => return None,
            }
        }
        crate::multisample::PARAM_BASE..=crate::multisample::PARAM_END => {
            let k = id - crate::multisample::PARAM_BASE;
            let m = &mut o[(k / crate::multisample::PARAM_STRIDE) as usize].ms;
            match k % crate::multisample::PARAM_STRIDE {
                1 => &mut m.delay_ms,
                4 => &mut m.attack_ms,
                5 => &mut m.hold_ms,
                6 => &mut m.decay_ms,
                7 => &mut m.sustain,
                8 => &mut m.release_ms,
                9 => &mut m.vel_track,
                10 => &mut m.rand,
                11 => &mut m.timbre,
                _ => return None,
            }
        }
        crate::sample_play::PARAM_BASE..=crate::sample_play::PARAM_END => {
            let (oi, k) = crate::sample_play::param_slot(id)?;
            return crate::sample_play::mod_field(&mut o[oi].sx, k);
        }
        _ => return None,
    })
}

/// A balance or send destination moved on the gains of one voice.
fn mix_voice(g: &mut MixGains, m: &ParamMeta, id: u32, off: f32) {
    match id {
        2300..=2304 => {
            let b = &mut g.balance[(id - 2300) as usize];
            *b = mixer::balance_gains(offset(m, mixer::balance_of(*b), off));
        }
        2310..=2323 => {
            let k = (id - 2310) as usize;
            let s = &mut g.send[k / 2][k % 2];
            *s = offset(m, *s, off);
            g.any_send |= *s > 0.0;
        }
        _ => {}
    }
}

/// The output gain a bus, MAIN or DIRECT level destination moves, and the bottom of its fader.
fn out_gain(g: &mut MixGains, id: u32) -> Option<(&mut f32, f32)> {
    Some(match id {
        2340 | 2341 => (&mut g.bus[(id - 2340) as usize], mixer::FILTER_LEVEL_MIN_DB),
        2344 => (&mut g.main, mixer::MAIN_LEVEL_MIN_DB),
        2345 => (&mut g.direct, mixer::MAIN_LEVEL_MIN_DB),
        _ => return None,
    })
}

/// (envelope, `env_mod` field) of an envelope table destination.
fn env_field(id: u32) -> (usize, usize) {
    if id < envelope::EXTRA_PARAM_BASE {
        let k = (id - envelope::CURVE_PARAM_BASE) as usize;
        (k / 3, ENV_MOD_CURVES + k % 3)
    } else {
        let k = (id - envelope::EXTRA_PARAM_BASE) as usize;
        (k / 10, ENV_MOD_START + k % 10)
    }
}

#[derive(Clone, Copy)]
struct Dest {
    id: u32,
    scope: Scope,
    meta: &'static ParamMeta,
}

/// The table destinations the live rows drive, found once per block.
#[derive(Clone, Copy)]
pub struct Plan {
    /// Per matrix slot: its entry in `dests`, `NO_DEST` when the row goes elsewhere.
    slot: [u8; NUM_MOD_SLOTS],
    dests: [Option<Dest>; NUM_MOD_SLOTS],
    n: usize,
    /// Knob values of the `Global` destinations, put back when the block ends.
    base: [f32; NUM_MOD_SLOTS],
    wide_slots: [u8; NUM_MOD_SLOTS],
    n_wide: usize,
    /// A row drives a per-voice destination.
    pub voice: bool,
    /// A row drives an envelope stage curve, START or END.
    pub env: bool,
    /// A row drives a bus send: the buses run even with every send knob at zero.
    pub sends: bool,
    /// A row drives an engine-wide destination.
    pub global: bool,
    /// A row drives a `Global` knob.
    pub fields: bool,
    /// A row drives a bus, MAIN or DIRECT level.
    pub out: bool,
    glide_time: bool,
    glide_curve: bool,
}

impl Plan {
    pub fn new(slots: &[ModSlot; NUM_MOD_SLOTS], live: &[bool; NUM_MOD_SLOTS]) -> Self {
        let mut p = Self {
            slot: [NO_DEST; NUM_MOD_SLOTS],
            dests: [None; NUM_MOD_SLOTS],
            n: 0,
            base: [0.0; NUM_MOD_SLOTS],
            wide_slots: [0; NUM_MOD_SLOTS],
            n_wide: 0,
            voice: false,
            env: false,
            sends: false,
            global: false,
            fields: false,
            out: false,
            glide_time: false,
            glide_curve: false,
        };
        for (si, m) in slots.iter().enumerate() {
            if !live[si] {
                continue;
            }
            let Some(scope) = scope(m.dest) else { continue };
            let Some(meta) = param_meta::meta(m.dest) else { continue };
            let id = m.dest;
            let k = match p.dests[..p.n].iter().position(|d| d.is_some_and(|d| d.id == id)) {
                Some(k) => k,
                None => {
                    p.dests[p.n] = Some(Dest { id, scope, meta });
                    p.n += 1;
                    p.n - 1
                }
            };
            p.slot[si] = k as u8;
            if scope.engine_wide() {
                p.wide_slots[p.n_wide] = si as u8;
                p.n_wide += 1;
                p.global = true;
                p.fields |= scope == Scope::Global;
                p.out |= scope == Scope::Out;
            } else {
                p.voice = true;
                p.env |= scope == Scope::Env;
                p.sends |= (2310..=2323).contains(&id);
                p.glide_time |= id == 3;
                p.glide_curve |= id == 1803;
            }
        }
        p
    }

    /// Entry of the table destination slot `si` drives, `NO_DEST` for any other row.
    #[inline]
    pub fn dest_of(&self, si: usize) -> u8 {
        self.slot[si]
    }

    /// Entry `k` takes one value for the engine.
    #[inline]
    pub fn is_global(&self, k: u8) -> bool {
        matches!(self.dests[k as usize], Some(d) if d.scope.engine_wide())
    }

    /// Slot `si` drives an engine-wide table destination.
    #[inline]
    pub fn global_slot(&self, si: usize) -> bool {
        self.slot[si] != NO_DEST && self.is_global(self.slot[si])
    }

    /// Summed held row values per entry of the engine-wide destinations.
    fn wide_offsets(&self, hold: &[f32; NUM_MOD_SLOTS]) -> [f32; NUM_MOD_SLOTS] {
        let mut off = [0.0_f32; NUM_MOD_SLOTS];
        for &si in &self.wide_slots[..self.n_wide] {
            off[self.slot[si as usize] as usize] += hold[si as usize];
        }
        off
    }

    /// The mixer gains of this sample with the bus, MAIN and DIRECT level rows applied on the smoothed faders.
    pub fn out_gains(&self, hold: &[f32; NUM_MOD_SLOTS], mut g: MixGains) -> MixGains {
        let off = self.wide_offsets(hold);
        for (k, d) in self.dests[..self.n].iter().enumerate() {
            let Some(d) = d.filter(|d| d.scope == Scope::Out) else {
                continue;
            };
            if off[k] == 0.0 {
                continue;
            }
            if let Some((x, floor)) = out_gain(&mut g, d.id) {
                *x = mixer::fader_gain(offset(d.meta, mixer::fader_db(*x, floor), off[k]), floor);
            }
        }
        g
    }

    /// The per-voice destinations of one voice for this sample; `off` is the summed row value per entry.
    /// Oscillator and filter knobs land on copies of `osc_base` / the filter bases, the smoothed values.
    #[allow(clippy::too_many_arguments)]
    pub fn apply_voice(
        &self,
        off: &[f32; NUM_MOD_SLOTS],
        osc: &mut Option<[OscParams; 3]>,
        osc_base: &[OscParams; 3],
        mut filters: [(&mut Option<SynthFilterParams>, &SynthFilterParams); 2],
        env_mod: &mut [[f32; ENV_MOD_FIELDS]; NUM_ENVS],
        mix_g: &MixGains,
        knobs: &mut VoiceKnobs,
    ) {
        for (k, d) in self.dests[..self.n].iter().enumerate() {
            let Some(d) = d else { continue };
            let o = off[k];
            if o == 0.0 {
                continue;
            }
            match d.scope {
                Scope::Osc => {
                    if let Some(f) = osc_field(osc.get_or_insert(*osc_base), d.id) {
                        // SOURCE BPM 0 means the loop's tempo is unknown: there is nothing to move
                        if (2200..=2235).contains(&d.id) && (d.id - 2200) % 12 == 9 && *f <= 0.0 {
                            continue;
                        }
                        *f = offset(d.meta, *f, o);
                    }
                }
                Scope::Filter => {
                    let (slot, base) = &mut filters[(d.id / 190) as usize];
                    let p = slot.get_or_insert(**base);
                    p.keytrack = offset(d.meta, p.keytrack, o);
                }
                Scope::Env => {
                    let (ei, f) = env_field(d.id);
                    env_mod[ei][f] += o;
                }
                Scope::Voice => {
                    let f = match d.id {
                        3 => &mut knobs.glide_ms,
                        1803 => &mut knobs.porta_curve,
                        _ => &mut knobs.velo_amp,
                    };
                    *f = offset(d.meta, *f, o);
                }
                Scope::Mix => mix_voice(knobs.mix.get_or_insert(*mix_g), d.meta, d.id, o),
                Scope::Out | Scope::Global => {}
            }
        }
    }

    /// The voice's glide follows its modulated time and curve. Runs every sample, after the matrix.
    pub(crate) fn glide(&self, v: &mut crate::Voice, knobs: &VoiceKnobs, sample_rate: f32) {
        if self.glide_time {
            let g = v.glide;
            // The same sum as at note-on, so an unmoved knob keeps the step bit for bit
            let ms = if g.scaled {
                knobs.glide_ms * g.interval / 12.0
            } else {
                knobs.glide_ms
            };
            if ms <= 0.5 {
                v.glide_inc = 1.0;
            } else {
                v.glide_inc = 1.0 / (ms * 0.001 * sample_rate);
                // The knob alone asked for a jump: the row gives this note its glide
                if g.fresh && v.glide_pos >= 1.0 && v.glide_from != v.target_midi {
                    v.glide_pos = 0.0;
                    v.current_midi = v.glide_from;
                }
            }
        }
        v.glide.fresh = false;
        v.glide.curve = if self.glide_curve {
            Some(knobs.porta_curve)
        } else {
            None
        };
    }
}

/// Voice-level knobs as one voice hears them this sample.
#[derive(Clone, Copy)]
pub struct VoiceKnobs {
    pub glide_ms: f32,
    pub porta_curve: f32,
    pub velo_amp: f32,
    /// Mixer gains of this voice when a row moves a balance or a send.
    pub mix: Option<MixGains>,
}

impl VoiceKnobs {
    pub fn new(glide_ms: f32, porta_curve: f32, velo_amp: f32) -> Self {
        Self {
            glide_ms,
            porta_curve,
            velo_amp,
            mix: None,
        }
    }
}

/// Glide state a row on GLIDE or its curve needs from note-on.
#[derive(Clone, Copy, Debug, Default)]
pub struct Glide {
    /// Glide time scales with the interval.
    pub scaled: bool,
    /// Interval of the glide in semitones.
    pub interval: f32,
    /// Set at note-on until the matrix has run once for the note.
    pub fresh: bool,
    /// Curve of this voice while a row drives it.
    pub curve: Option<f32>,
}

impl BassSynthEngine {
    fn td_field(&mut self, id: u32) -> Option<&mut f32> {
        Some(match id {
            3710 => &mut self.params.lfo_params[0].rate_scale,
            _ => return None,
        })
    }

    fn td_write(&mut self, id: u32, v: f32) {
        match id {
            3710 => self.params.lfo_params.iter_mut().for_each(|l| l.rate_scale = v),
            _ => {}
        }
        if let Some(f) = self.td_field(id) {
            *f = v;
        }
    }

    /// Block start: remember the `Global` knobs and forget the values of rows that no longer drive an
    /// engine-wide destination.
    pub(crate) fn td_begin(&mut self, plan: &mut Plan) {
        for si in 0..NUM_MOD_SLOTS {
            if !plan.global_slot(si) {
                self.td_hold[si] = 0.0;
            }
        }
        for k in 0..plan.n {
            if let Some(d) = plan.dests[k].filter(|d| d.scope == Scope::Global) {
                plan.base[k] = self.td_field(d.id).map_or(0.0, |f| *f);
            }
        }
    }

    /// Every sample: the `Global` knobs take knob + held row values.
    pub(crate) fn td_tick(&mut self, plan: &Plan) {
        let off = plan.wide_offsets(&self.td_hold);
        for k in 0..plan.n {
            if let Some(d) = plan.dests[k].filter(|d| d.scope == Scope::Global) {
                self.td_write(d.id, offset(d.meta, plan.base[k], off[k]));
            }
        }
    }

    /// Block end: the knobs read what the user set again.
    pub(crate) fn td_end(&mut self, plan: &Plan) {
        for k in 0..plan.n {
            if let Some(d) = plan.dests[k].filter(|d| d.scope == Scope::Global) {
                self.td_write(d.id, plan.base[k]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modulation::{is_mod_dest, mod_slot_param_id, ModSource};
    use crate::param_meta::{param_table, Kind};

    #[test]
    fn every_table_destination_is_a_continuous_knob_the_gate_accepts() {
        let table = param_table();
        let mut n = 0;
        for id in 0..10_000 {
            let Some(sc) = scope(id) else { continue };
            let m = table
                .iter()
                .find(|m| m.id == id)
                .unwrap_or_else(|| panic!("{id} is not in the table"));
            assert_eq!(m.kind, Kind::Float, "{id} {}", m.name);
            assert!(m.max > m.min, "{id} {}", m.name);
            assert!(is_mod_dest(id), "{id} {}", m.name);
            assert_eq!(crate::matrix::dest_kind(id), 1, "{id} {}", m.name);
            n += 1;
            let mut e = BassSynthEngine::new(48_000.0);
            let mut osc = e.params.osc_params;
            let mut g = e.params.mix.gains();
            let reached = match sc {
                Scope::Osc => osc_field(&mut osc, id).is_some(),
                Scope::Mix => (2300..=2304).contains(&id) || (2310..=2323).contains(&id),
                Scope::Out => out_gain(&mut g, id).is_some(),
                Scope::Global => e.td_field(id).is_some(),
                Scope::Env => {
                    let (ei, f) = env_field(id);
                    ei < NUM_ENVS && (ENV_MOD_CURVES..ENV_MOD_FIELDS).contains(&f)
                }
                Scope::Filter | Scope::Voice => true,
            };
            assert!(reached, "{id} {} has no field", m.name);
        }
        assert_eq!(n, 180);
    }

    #[test]
    fn the_engine_wide_fields_are_the_ones_the_params_set() {
        for id in [3710] {
            let mut e = BassSynthEngine::new(48_000.0);
            let m = param_meta::meta(id).unwrap();
            let v = m.min + 0.3 * (m.max - m.min);
            e.set_param(id, v);
            assert_eq!(e.td_field(id).map(|f| *f), Some(v), "{id}");
            e.td_write(id, m.max);
            assert_eq!(e.get_param(id), m.max, "{id}");
        }
        let mut e = BassSynthEngine::new(48_000.0);
        for id in [1505, 1903, 1912, 1921, 1922] {
            assert!(
                scope(id).is_none() && e.td_field(id).is_none(),
                "{id} is offset in the arp tick"
            );
        }
        e.td_write(3710, 2.0);
        assert!(e.params.lfo_params.iter().all(|l| l.rate_scale == 2.0));
    }

    #[test]
    fn an_offset_follows_the_knob_law_and_stays_in_range() {
        for id in (0..6000).filter(|&id| scope(id).is_some()) {
            let m = param_meta::meta(id).unwrap();
            let mid = param_meta::from_norm(m, 0.5);
            assert_eq!(offset(m, mid, 0.0), mid, "{id}: zero is exactly the knob");
            assert!(
                (offset(m, mid, 1.0) - m.max).abs() <= 1e-4 * m.max.abs().max(1.0),
                "{id}"
            );
            assert!(
                (offset(m, mid, -1.0) - m.min).abs() <= 1e-4 * m.max.abs().max(1.0),
                "{id}"
            );
            let up = offset(m, mid, 0.25);
            assert!(up > mid && up < m.max, "{id}: {mid} -> {up}");
            let want = param_meta::from_norm(m, 0.75);
            assert!(
                (up - want).abs() <= 1e-4 * m.max.abs().max(1.0),
                "{id}: a quarter travel is {up}, not {want}"
            );
        }
    }

    #[test]
    fn grain_density_and_length_rows_move_the_log_knob() {
        for id in [2508, 2509, 2528, 2529, 2548, 2549] {
            let m = param_meta::meta(id).unwrap();
            let mut slots = [ModSlot::default(); NUM_MOD_SLOTS];
            slots[0].dest = id;
            let mut live = [false; NUM_MOD_SLOTS];
            live[0] = true;
            let plan = Plan::new(&slots, &live);
            let k = plan.dest_of(0);
            assert_ne!(k, NO_DEST, "{id} goes through the table");
            let mut off = [0.0; NUM_MOD_SLOTS];
            off[k as usize] = 0.5;
            let mut base = BassSynthEngine::new(48_000.0).params.osc_params;
            let oi = ((id - 2500) / 20) as usize;
            base[oi].gran_density = 0.5;
            base[oi].gran_len_ms = 2.0;
            let mut osc = None;
            let (f, mut f1, mut f2) = (SynthFilterParams::default(), None, None);
            let mut env_mod = [[0.0; ENV_MOD_FIELDS]; NUM_ENVS];
            let mut knobs = VoiceKnobs::new(0.0, 0.0, 0.0);
            let g = BassSynthEngine::new(48_000.0).params.mix.gains();
            plan.apply_voice(
                &off,
                &mut osc,
                &base,
                [(&mut f1, &f), (&mut f2, &f)],
                &mut env_mod,
                &g,
                &mut knobs,
            );
            let o = osc.expect("the row lands on the oscillator")[oi];
            let got = if (id - 2500) % 20 == 8 {
                o.gran_density
            } else {
                o.gran_len_ms
            };
            let want = param_meta::from_norm(m, 0.5);
            assert!(
                (got - want).abs() <= 1e-3 * want,
                "{id}: half the knob is {want}, got {got}"
            );
        }
    }

    #[test]
    fn the_mixer_laws_invert() {
        for b in [0.0, 0.1, 0.3, 0.7, 0.9, 1.0] {
            assert!((mixer::balance_of(mixer::balance_gains(b)) - b).abs() < 1e-5, "{b}");
        }
        assert_eq!(mixer::balance_of(mixer::balance_gains(0.5)), 0.5);
        for db in [-30.0, -6.0, 0.0, 3.0, 12.0] {
            let g = mixer::fader_gain(db, mixer::FILTER_LEVEL_MIN_DB);
            assert!(
                (mixer::fader_db(g, mixer::FILTER_LEVEL_MIN_DB) - db).abs() < 1e-3,
                "{db}"
            );
        }
        assert_eq!(mixer::fader_db(0.0, mixer::MAIN_LEVEL_MIN_DB), mixer::MAIN_LEVEL_MIN_DB);
    }

    fn render(e: &mut BassSynthEngine, n: usize) -> Vec<f32> {
        let mut out = Vec::with_capacity(2 * n);
        let (mut l, mut r) = ([0.0_f32; 128], [0.0_f32; 128]);
        let mut left = n;
        while left > 0 {
            let k = left.min(128);
            e.process_block(&mut l[..k], &mut r[..k]);
            for i in 0..k {
                out.push(l[i]);
                out.push(r[i]);
            }
            left -= k;
        }
        out
    }

    /// Init patch, `setup`, Macro 1 at `macro_1` through slot 0 at `amount` onto `dest`, one held note.
    fn play(dest: u32, macro_1: f32, amount: f32, setup: &dyn Fn(&mut BassSynthEngine)) -> Vec<f32> {
        let mut e = BassSynthEngine::new(48_000.0);
        e.init_patch();
        setup(&mut e);
        e.set_param(10, macro_1);
        if dest != 0 {
            e.set_param(mod_slot_param_id(0, 0), ModSource::Macro1 as u8 as f32);
            e.set_param(mod_slot_param_id(0, 1), dest as f32);
            e.set_param(mod_slot_param_id(0, 2), amount);
        }
        e.note_on(36, 0.8);
        render(&mut e, 6000)
    }

    #[test]
    fn a_live_row_whose_value_is_zero_changes_nothing() {
        let plain = play(0, 0.0, 0.0, &|_| {});
        assert!(plain.iter().any(|x| x.abs() > 1e-3));
        for id in (0..6000).filter(|&id| scope(id).is_some()) {
            let out = play(id, 0.0, 1.0, &|_| {});
            assert!(out == plain, "a row on {id} with its source at zero changed the output");
        }
    }

    #[test]
    fn output_level_rows_ride_the_faders() {
        let quiet = |e: &mut BassSynthEngine| e.set_param(2344, -12.0);
        let peak = |v: &[f32]| v[6000..].iter().fold(0.0_f32, |a, x| a.max(x.abs()));
        let flat = peak(&play(0, 1.0, 0.0, &quiet));
        let down = peak(&play(2344, 1.0, -0.8, &quiet));
        let up = peak(&play(2344, 1.0, 0.2, &quiet));
        assert!(flat > 1e-3);
        assert!(down < 0.05 * flat, "{down} vs {flat}");
        assert!(up > 1.5 * flat, "{up} vs {flat}");
    }
}
