//! The one dry/wet law of the rack, where 100 % is the wet signal alone, and the conversion of mix
//! values stored under the laws the modules had before.

use super::*;

/// `dry` blended into `wet` by `mix` (0 dry only .. 1 wet only).
#[inline(always)]
pub fn dry_wet(dry: f32, wet: f32, mix: f32) -> f32 {
    dry + (wet - dry) * mix
}

/// Modules whose mix had a law of its own before the shared one.
pub const LEGACY_MIX_MODULES: u16 =
    1 << M_HYPER | 1 << M_DELAY | 1 << M_CHORUS | 1 << M_FLANGER | 1 << M_PHASER | 1 << M_REVERB;

/// The module whose stored mix param `id` is, among `LEGACY_MIX_MODULES`.
pub fn legacy_mix_module(id: u32) -> Option<u8> {
    match id {
        276 => Some(M_HYPER),
        286 => Some(M_DELAY),
        1443 => Some(M_CHORUS),
        1449 => Some(M_FLANGER),
        1454 => Some(M_PHASER),
        1459 => Some(M_REVERB),
        _ => None,
    }
}

/// Default mixes under the old laws, which factory sounds were written against. The defaults
/// now keep their dry/wet balance, without the gain; the flanger keeps 0.5, its full-depth comb.
pub const LEGACY_MIX_DEFAULTS: [(u32, f32); 6] = [
    (276, 0.28),
    (286, 0.18),
    (1443, 0.4),
    (1449, 0.5),
    (1454, 0.5),
    (1459, 0.2),
];

/// An old mix `m` as (new mix, output gain): the old output `dry_gain * dry + wet_gain * wet`
/// is `gain * dry_wet(dry, wet, mix)`.
fn as_dry_wet(dry_gain: f32, wet_gain: f32) -> (f32, f32) {
    let gain = dry_gain + wet_gain;
    if gain <= 0.0 {
        (0.0, 1.0)
    } else {
        (wet_gain / gain, gain)
    }
}

/// (new mix, output gain) of a mix `m` stored under the old law of module `module`.
pub fn convert_legacy_mix(module: u8, m: f32) -> (f32, f32) {
    let m = m.clamp(0.0, 1.0);
    match module {
        M_CHORUS | M_PHASER => (m * 0.5, 1.0),
        M_FLANGER => as_dry_wet(1.0, m),
        M_DELAY => as_dry_wet((2.0 - 2.0 * m).min(1.0), m),
        M_REVERB => as_dry_wet(if m <= 0.5 { 1.0 - m * 0.5 } else { 1.5 * (1.0 - m) }, m),
        M_HYPER => as_dry_wet(1.0 - 0.5 * m, 0.65 * m),
        _ => (m, 1.0),
    }
}

impl FxParams {
    /// `LEGACY_MIX_MODULES` that are switched on.
    pub fn legacy_mix_modules_on(&self) -> u16 {
        let on = [
            (M_HYPER, self.hyper_enabled),
            (M_DELAY, self.delay_enabled),
            (M_CHORUS, self.ext[X_CHO] >= 0.5),
            (M_FLANGER, self.ext[X_FLA] >= 0.5),
            (M_PHASER, self.ext[X_PHA] >= 0.5),
            (M_REVERB, self.ext[X_REV] >= 0.5),
        ];
        on.iter().filter(|o| o.1).fold(0, |a, o| a | 1 << o.0)
    }

    /// Converts the mixes of the modules a factory sound switches on, written in the old laws.
    /// Those it leaves at their default held the old default.
    pub fn upgrade_factory_mixes(&mut self, params: &[(u32, f32)]) {
        let on = self.legacy_mix_modules_on();
        for &(id, v) in &LEGACY_MIX_DEFAULTS {
            let m = legacy_mix_module(id).unwrap_or(M_DIST);
            if on & (1 << m) != 0 && !params.iter().any(|p| p.0 == id) {
                self.set_id(id, v);
            }
        }
        self.upgrade_mix_law(on);
    }

    /// Rewrites the mixes of `modules` (bits of module ids), stored under the old laws, into the
    /// shared law, moving any level difference into the module level, so they sound as before.
    pub fn upgrade_mix_law(&mut self, modules: u16) {
        for m in 0..FX_MODULES as u8 {
            if modules & LEGACY_MIX_MODULES & (1 << m) == 0 {
                continue;
            }
            let old = match m {
                M_HYPER => self.hyper_mix,
                M_DELAY => self.delay_mix,
                M_CHORUS => self.ext[X_CHO + 3],
                M_FLANGER => self.ext[X_FLA + 4],
                M_PHASER => self.ext[X_PHA + 4],
                _ => self.ext[X_REV + 4],
            };
            let (mix, gain) = if m == M_HYPER && (self.x2[X2_HYP + 1].round() < 1.0 || old <= 1e-4) {
                (old, 1.0)
            } else {
                convert_legacy_mix(m, old)
            };
            match m {
                M_HYPER => {
                    self.hyper_mix = mix;
                    self.dim_mix = (self.dim_mix / gain).clamp(0.0, 1.0);
                }
                M_DELAY => self.delay_mix = mix,
                M_CHORUS => self.ext[X_CHO + 3] = mix,
                M_FLANGER => self.ext[X_FLA + 4] = mix,
                M_PHASER => self.ext[X_PHA + 4] = mix,
                _ => self.ext[X_REV + 4] = mix,
            }
            if gain != 1.0 {
                let i = X2_LEVEL + m as usize;
                self.set_x2(i, self.x2[i] + 20.0 * gain.log10());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn input(i: usize) -> (f32, f32) {
        let t = i as f32 / SR;
        let env = (-t * 3.0).exp();
        let l = (2.0 * (t * 110.0).fract() - 1.0) * 0.4 * env;
        let r = (2.0 * (t * 111.3).fract() - 1.0) * 0.4 * env;
        (l + if i == 0 { 0.8 } else { 0.0 }, r)
    }

    fn render(p: &FxParams, n: usize) -> Vec<(f32, f32)> {
        let mut rack = FxRack::new(SR);
        (0..n)
            .map(|i| rack.process_sample(input(i).0, input(i).1, p, 0.0))
            .collect()
    }

    fn only(m: u8) -> FxParams {
        let mut p = FxParams::default();
        p.dist_enabled = false;
        p.hyper_enabled = false;
        p.ott_enabled = false;
        p.mono_below_hz = 20.0;
        match m {
            M_HYPER => {
                p.hyper_enabled = true;
                p.dim_mix = 0.0;
            }
            M_DELAY => {
                p.delay_enabled = true;
                p.delay_time_ms = 90.0;
                p.delay_feedback = 0.5;
            }
            M_CHORUS => p.set_ext(X_CHO, 1.0),
            M_FLANGER => p.set_ext(X_FLA, 1.0),
            M_PHASER => p.set_ext(X_PHA, 1.0),
            _ => p.set_ext(X_REV, 1.0),
        }
        p
    }

    fn set_mix(p: &mut FxParams, m: u8, v: f32) {
        match m {
            M_HYPER => p.hyper_mix = v,
            M_DELAY => p.delay_mix = v,
            M_CHORUS => p.set_ext(X_CHO + 3, v),
            M_FLANGER => p.set_ext(X_FLA + 4, v),
            M_PHASER => p.set_ext(X_PHA + 4, v),
            _ => p.set_ext(X_REV + 4, v),
        }
    }

    /// The output of each module under its old law, from its dry and wet parts under the shared law.
    fn old_law(m: u8, mix: f32, dry: f32, wet: f32) -> f32 {
        match m {
            M_CHORUS | M_PHASER => dry + (wet - dry) * mix * 0.5,
            M_FLANGER => dry + wet * mix,
            M_DELAY => dry * (2.0 - 2.0 * mix).min(1.0) + wet * mix,
            M_REVERB => dry * if mix <= 0.5 { 1.0 - mix * 0.5 } else { 1.5 * (1.0 - mix) } + wet * mix,
            _ => dry * (1.0 - mix * 0.5) + wet * (mix * 0.65),
        }
    }

    #[test]
    fn full_mix_is_the_wet_signal_alone() {
        for m in [M_HYPER, M_DELAY, M_CHORUS, M_FLANGER, M_PHASER, M_REVERB] {
            let mut p = only(m);
            set_mix(&mut p, m, 0.0);
            let dry = render(&p, 6000);
            for (i, o) in dry.iter().enumerate() {
                assert_eq!(*o, input(i), "module {m} at 0 % passes the input");
            }
            set_mix(&mut p, m, 1.0);
            let wet = render(&p, 6000);
            let mut q = p;
            q.x2[X2_LEVEL + m as usize] = -20.0;
            let hint = render(&q, 6000);
            let g = 10.0_f32.powf(-1.0);
            let err = wet.iter().zip(&hint).fold(0.0_f32, |e, (a, b)| {
                e.max((a.0 * g - b.0).abs()).max((a.1 * g - b.1).abs())
            });
            assert!(err < 1e-5, "module {m}: the level scales the whole output ({err})");
            let lifted = wet.iter().zip(&dry).fold(0.0_f32, |e, (a, b)| e.max((a.0 - b.0).abs()));
            assert!(lifted > 1e-3, "module {m} at 100 % differs from the input");
        }
    }

    #[test]
    fn converted_mixes_sound_as_the_old_laws_did() {
        let n = 12_000;
        for m in [M_HYPER, M_DELAY, M_CHORUS, M_FLANGER, M_PHASER, M_REVERB] {
            let mut p = only(m);
            set_mix(&mut p, m, 0.0);
            let dry = render(&p, n);
            set_mix(&mut p, m, 1.0);
            let wet = render(&p, n);
            for old in [0.1_f32, 0.3, 0.5, 0.7, 1.0] {
                let mut q = only(m);
                set_mix(&mut q, m, old);
                q.set_x2(X2_LEVEL + m as usize, -3.0);
                q.upgrade_mix_law(1 << m);
                let got = render(&q, n);
                let g = 10.0_f32.powf(-3.0 / 20.0);
                let mut err = 0.0_f32;
                for i in 0..n {
                    let want_l = old_law(m, old, dry[i].0, wet[i].0) * g;
                    let want_r = old_law(m, old, dry[i].1, wet[i].1) * g;
                    err = err.max((got[i].0 - want_l).abs()).max((got[i].1 - want_r).abs());
                }
                assert!(err < 2e-5, "module {m}, old mix {old}: {err}");
            }
        }
    }

    #[test]
    fn default_mixes_keep_the_old_dry_wet_balance() {
        let n = 12_000;
        for &(id, old) in &LEGACY_MIX_DEFAULTS {
            let m = legacy_mix_module(id).unwrap();
            if m == M_FLANGER {
                continue;
            }
            let mut p = only(m);
            set_mix(&mut p, m, 0.0);
            let dry = render(&p, n);
            set_mix(&mut p, m, 1.0);
            let wet = render(&p, n);
            let got = render(&only(m), n);
            let g = convert_legacy_mix(m, old).1;
            let mut err = 0.0_f32;
            for i in 0..n {
                let want = old_law(m, old, dry[i].0, wet[i].0) / g;
                err = err.max((got[i].0 - want).abs());
            }
            assert!(err < 1e-4, "module {m} at its default mix: {err}");
        }
    }

    #[test]
    fn factory_sounds_convert_only_old_law_mixes() {
        let mut e = crate::BassSynthEngine::new(SR);
        e.apply_sound(
            &[(1440, 1.0), (1445, 1.0), (1449, 0.5), (283, 1.0), (286, 0.18)],
            &[],
            &[],
        );
        assert!((e.get_param(1443) - 0.2).abs() < 1e-6);
        assert!((e.get_param(1449) - 1.0 / 3.0).abs() < 1e-6);
        assert!((e.get_param(2021) - 20.0 * 1.5_f32.log10()).abs() < 1e-5);
        assert!((e.get_param(286) - 0.18 / 1.18).abs() < 1e-6);
        assert!((e.get_param(2019) - 20.0 * 1.18_f32.log10()).abs() < 1e-5);
        e.apply_sound(&[(1440, 1.0), (1445, 1.0)], &[], &[]);
        assert!((e.get_param(1443) - 0.2).abs() < 1e-6);
        assert!((e.get_param(1449) - 1.0 / 3.0).abs() < 1e-6);
        assert!((e.get_param(2021) - 20.0 * 1.5_f32.log10()).abs() < 1e-5);
        e.apply_sound(&[], &[], &[]);
        assert_eq!(e.get_param(1454), FxParams::default().ext[X_PHA + 4]);
        assert_eq!(e.get_param(2021), 0.0);
    }

    #[test]
    fn hyper_dimension_keeps_its_level_through_the_conversion() {
        let n = 8000;
        let mut p = only(M_HYPER);
        p.dim_mix = 0.6;
        p.hyper_mix = 0.5;
        let mut q = p;
        q.hyper_mix = 0.0;
        let side_only = render(&q, n);
        q.dim_mix = 0.0;
        let dry = render(&q, n);
        q.hyper_mix = 1.0;
        let wet = render(&q, n);
        let mut c = p;
        c.upgrade_mix_law(LEGACY_MIX_MODULES);
        let got = render(&c, n);
        let mut err = 0.0_f32;
        for i in 0..n {
            let side = side_only[i].0 - dry[i].0;
            let want = old_law(M_HYPER, 0.5, dry[i].0, wet[i].0) + side;
            err = err.max((got[i].0 - want).abs());
        }
        assert!(err < 2e-5, "{err}");
    }

    #[test]
    fn untouched_modules_and_upgraded_params_stay_as_they_are() {
        let mut p = FxParams::default();
        let before = p;
        p.upgrade_mix_law(1 << M_DIST | 1 << M_COMP);
        assert_eq!(p.dist_mix, before.dist_mix);
        assert_eq!(p.ext, before.ext);
        assert_eq!(
            p.x2[X2_LEVEL..X2_LEVEL + FX_MODULES],
            before.x2[X2_LEVEL..X2_LEVEL + FX_MODULES]
        );
        let mut q = FxParams::default();
        q.set_ext(X_CHO + 3, 0.8);
        q.upgrade_mix_law(LEGACY_MIX_MODULES);
        assert_eq!(q.ext[X_CHO + 3], 0.4);
        assert_eq!(q.x2[X2_LEVEL + M_CHORUS as usize], 0.0);
        assert!((q.x2[X2_LEVEL + M_FLANGER as usize] - 20.0 * 1.5_f32.log10()).abs() < 1e-5);
    }

    #[test]
    fn patches_without_the_law_marker_are_converted_once() {
        let mut e = crate::BassSynthEngine::new(SR);
        e.set_param(1440, 1.0);
        e.set_param(1443, 0.6);
        e.set_param(1445, 1.0);
        e.set_param(1449, 0.5);
        e.set_param(2021, 0.0);
        let text = e.export_patch();
        assert!(text.contains(&format!("\n2174={}\n", crate::fx::FX_REV)));
        let mut other = crate::BassSynthEngine::new(SR);
        assert!(other.import_patch(&text));
        assert_eq!(other.get_param(1443), 0.6);
        assert_eq!(other.get_param(1449), 0.5);
        let old: String = text
            .lines()
            .filter(|l| !l.starts_with("2174="))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(other.import_patch(&old));
        assert!((other.get_param(1443) - 0.3).abs() < 1e-6);
        assert!((other.get_param(1449) - 1.0 / 3.0).abs() < 1e-6);
        assert!((other.get_param(2021) - 20.0 * 1.5_f32.log10()).abs() < 1e-5);
        assert_eq!(other.get_param(2174), crate::fx::FX_REV);
        let again = other.export_patch();
        let mut third = crate::BassSynthEngine::new(SR);
        assert!(third.import_patch(&again));
        assert_eq!(third.get_param(1443), other.get_param(1443));
        assert_eq!(third.get_param(2021), other.get_param(2021));
        assert!(third.import_patch("BSP8\n1443=0.8\n"));
        assert!((third.get_param(1443) - 0.4).abs() < 1e-6);
        assert_eq!(third.get_param(1449), other.get_param(1449));
    }
}
