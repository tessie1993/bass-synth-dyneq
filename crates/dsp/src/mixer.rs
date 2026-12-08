//! the reference synth mixer: filter balance, bus sends, filter / bus / main / direct levels and output routing.

use crate::math::db_to_lin;

pub const MIX_PARAM_BASE: u32 = 2300;
pub const MIX_PARAM_END: u32 = 2345;
/// Channel order used by every per-source mixer array.
pub const MIX_SUB: usize = 0;
pub const MIX_NOISE: usize = 4;
pub const MIX_F1: usize = 5;
pub const MIX_F2: usize = 6;
pub const NUM_MIX_SOURCES: usize = 5;
pub const NUM_MIX_CHANNELS: usize = 7;
pub const FILTER_LEVEL_MIN_DB: f32 = -36.0;
pub const MAIN_LEVEL_MIN_DB: f32 = -48.0;

/// Where a filter or bus output goes.
pub const OUT_MAIN: u8 = 0;
pub const OUT_DIRECT: u8 = 1;
pub const OUT_NONE: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MixParams {
    /// 0 = all to Filter 1, 1 = all to Filter 2; used while a source routes to both filters.
    pub balance: [f32; NUM_MIX_SOURCES],
    pub send: [[f32; 2]; NUM_MIX_CHANNELS],
    pub filter_level_db: [f32; 2],
    pub filter_route: [u8; 2],
    pub bus_level_db: [f32; 2],
    pub bus_route: [u8; 2],
    pub main_level_db: f32,
    pub direct_level_db: f32,
}

impl Default for MixParams {
    fn default() -> Self {
        Self {
            balance: [0.5; NUM_MIX_SOURCES],
            send: [[0.0; 2]; NUM_MIX_CHANNELS],
            filter_level_db: [0.0; 2],
            filter_route: [OUT_MAIN; 2],
            bus_level_db: [0.0; 2],
            bus_route: [OUT_MAIN; 2],
            main_level_db: 0.0,
            direct_level_db: 0.0,
        }
    }
}

/// Linear gains derived once per block.
#[derive(Clone, Copy, Debug)]
pub struct MixGains {
    pub balance: [(f32, f32); NUM_MIX_SOURCES],
    pub send: [[f32; 2]; NUM_MIX_CHANNELS],
    pub any_send: bool,
    pub filter: [f32; 2],
    pub bus: [f32; 2],
    pub main: f32,
    pub direct: f32,
}

/// Scalar gains in a `MixGains`, in `to_array` order.
pub const MIX_GAIN_COUNT: usize = 2 * NUM_MIX_SOURCES + 2 * NUM_MIX_CHANNELS + 6;

impl MixGains {
    /// Every gain as one flat run, so they can be smoothed alike.
    pub fn to_array(&self) -> [f32; MIX_GAIN_COUNT] {
        let mut a = [0.0_f32; MIX_GAIN_COUNT];
        let mut n = 0;
        for b in &self.balance {
            a[n] = b.0;
            a[n + 1] = b.1;
            n += 2;
        }
        for s in &self.send {
            a[n] = s[0];
            a[n + 1] = s[1];
            n += 2;
        }
        a[n] = self.filter[0];
        a[n + 1] = self.filter[1];
        a[n + 2] = self.bus[0];
        a[n + 3] = self.bus[1];
        a[n + 4] = self.main;
        a[n + 5] = self.direct;
        a
    }

    /// Inverse of `to_array`; `a` holds at least `MIX_GAIN_COUNT` values.
    pub fn from_slice(a: &[f32]) -> Self {
        let s0 = 2 * NUM_MIX_SOURCES;
        let n = s0 + 2 * NUM_MIX_CHANNELS;
        let send: [[f32; 2]; NUM_MIX_CHANNELS] = core::array::from_fn(|i| [a[s0 + 2 * i], a[s0 + 2 * i + 1]]);
        Self {
            balance: core::array::from_fn(|i| (a[2 * i], a[2 * i + 1])),
            send,
            any_send: send.iter().any(|s| s[0] > 0.0 || s[1] > 0.0),
            filter: [a[n], a[n + 1]],
            bus: [a[n + 2], a[n + 3]],
            main: a[n + 4],
            direct: a[n + 5],
        }
    }
}

/// Fader law: the bottom of the scale is silence.
pub fn fader_gain(db: f32, floor_db: f32) -> f32 {
    if db <= floor_db {
        0.0
    } else {
        db_to_lin(db)
    }
}

/// Fader position in dB of gain `g`, the inverse of `fader_gain`.
pub fn fader_db(g: f32, floor_db: f32) -> f32 {
    if g <= 0.0 {
        floor_db
    } else {
        (20.0 * g.log10()).max(floor_db)
    }
}

/// Gain `g` of a fader with `floor_db..max_db` travel moved by `off_db`, staying on the fader; exactly `g` at 0 dB.
pub fn fader_offset(g: f32, off_db: f32, floor_db: f32, max_db: f32) -> f32 {
    if off_db == 0.0 {
        g
    } else {
        fader_gain((fader_db(g, floor_db) + off_db).min(max_db), floor_db)
    }
}

/// Filter 1 / Filter 2 gains of BALANCE `b`: equal power, 0.7 each in the middle.
pub fn balance_gains(b: f32) -> (f32, f32) {
    if b == 0.5 {
        (0.7, 0.7)
    } else {
        let a = b * core::f32::consts::FRAC_PI_2;
        (a.cos(), a.sin())
    }
}

/// BALANCE that gives the gains `g`, the inverse of `balance_gains`.
pub fn balance_of(g: (f32, f32)) -> f32 {
    (g.1.atan2(g.0) / core::f32::consts::FRAC_PI_2).clamp(0.0, 1.0)
}

impl MixParams {
    pub fn gains(&self) -> MixGains {
        let balance = core::array::from_fn(|i| balance_gains(self.balance[i]));
        MixGains {
            balance,
            send: self.send,
            any_send: self.send.iter().any(|s| s[0] > 0.0 || s[1] > 0.0),
            filter: [
                fader_gain(self.filter_level_db[0], FILTER_LEVEL_MIN_DB),
                fader_gain(self.filter_level_db[1], FILTER_LEVEL_MIN_DB),
            ],
            bus: [
                fader_gain(self.bus_level_db[0], FILTER_LEVEL_MIN_DB),
                fader_gain(self.bus_level_db[1], FILTER_LEVEL_MIN_DB),
            ],
            main: fader_gain(self.main_level_db, MAIN_LEVEL_MIN_DB),
            direct: fader_gain(self.direct_level_db, MAIN_LEVEL_MIN_DB),
        }
    }

    /// Returns false when `id` is not a mixer parameter.
    pub fn set_param(&mut self, id: u32, v: f32) -> bool {
        match id {
            2300..=2304 => self.balance[(id - 2300) as usize] = v.clamp(0.0, 1.0),
            2310..=2323 => {
                let k = (id - 2310) as usize;
                self.send[k / 2][k % 2] = v.clamp(0.0, 1.0);
            }
            2330 | 2331 => self.filter_level_db[(id - 2330) as usize] = v.clamp(FILTER_LEVEL_MIN_DB, 12.0),
            2332 | 2333 => self.filter_route[(id - 2332) as usize] = (v.max(0.0) as u8).min(OUT_NONE),
            2340 | 2341 => self.bus_level_db[(id - 2340) as usize] = v.clamp(FILTER_LEVEL_MIN_DB, 12.0),
            2342 | 2343 => self.bus_route[(id - 2342) as usize] = (v.max(0.0) as u8).min(OUT_DIRECT),
            2344 => self.main_level_db = v.clamp(MAIN_LEVEL_MIN_DB, 3.0),
            2345 => self.direct_level_db = v.clamp(MAIN_LEVEL_MIN_DB, 3.0),
            _ => return false,
        }
        true
    }

    pub fn get_param(&self, id: u32) -> Option<f32> {
        Some(match id {
            2300..=2304 => self.balance[(id - 2300) as usize],
            2310..=2323 => {
                let k = (id - 2310) as usize;
                self.send[k / 2][k % 2]
            }
            2330 | 2331 => self.filter_level_db[(id - 2330) as usize],
            2332 | 2333 => self.filter_route[(id - 2332) as usize] as f32,
            2340 | 2341 => self.bus_level_db[(id - 2340) as usize],
            2342 | 2343 => self.bus_route[(id - 2342) as usize] as f32,
            2344 => self.main_level_db,
            2345 => self.direct_level_db,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::{fx, patch, BassSynthEngine};

    /// OSC A only, no FX / EQ / matrix, filters in parallel.
    fn init() -> BassSynthEngine {
        let mut e = BassSynthEngine::new(48_000.0);
        for (id, v) in [
            (120, 0.0),
            (140, 0.0),
            (160, 0.0),
            (170, 0.0),
            (107, 1.0),
            (110, 0.0),
            (111, 0.0),
            (112, 0.0),
            (180, 0.0),
            (190, 0.0),
            (270, 0.0),
            (274, 0.0),
            (280, 0.0),
            (283, 0.0),
            (400, 0.0),
            (203, 1.0),
            (2, 1.0),
            (18, 0.0),
            (0, 0.25),
            (5, 0.0),
            (119, 0.0),
        ] {
            e.set_param(id, v);
        }
        for id in 800..=1055 {
            e.set_param(id, 0.0);
        }
        e
    }

    fn level(setup: &[(u32, f32)]) -> f32 {
        let mut e = init();
        for &(id, v) in setup {
            e.set_param(id, v);
        }
        e.note_on(45, 1.0);
        let (mut l, mut r) = ([0.0_f32; 96], [0.0_f32; 96]);
        let mut sum = 0.0_f64;
        for _ in 0..100 {
            e.process_block(&mut l, &mut r);
            sum += l.iter().chain(r.iter()).map(|&x| (x * x) as f64).sum::<f64>();
        }
        (sum / 19_200.0).sqrt() as f32
    }

    #[test]
    fn mixer_defaults_leave_the_signal_path_unchanged() {
        let e = init();
        assert_eq!(
            e.get_param(2305),
            e.get_param(2404),
            "the mixer SUB route is the engine sub route"
        );
        for (id, want) in [
            (2300, 0.5),
            (2304, 0.5),
            (2310, 0.0),
            (2323, 0.0),
            (2330, 0.0),
            (2332, 0.0),
            (2340, 0.0),
            (2342, 0.0),
            (2344, 0.0),
            (2345, 0.0),
        ] {
            assert_eq!(e.get_param(id), want, "param {id}");
        }
        let base = level(&[]);
        assert!(base > 0.02, "init patch sounds: {base}");
    }

    #[test]
    fn mixer_filter_balance_splits_a_source_between_the_filters() {
        // Filter 1 output is muted, so only what reaches Filter 2 is heard.
        let to_f2 = |bal: f32| level(&[(119, 2.0), (2301, bal), (2330, -36.0)]);
        assert!(to_f2(0.0) < 1e-5, "balance 0 sends everything to Filter 1");
        assert!(to_f2(1.0) > 0.02, "balance 1 sends everything to Filter 2");
        let mid = to_f2(0.5);
        assert!(
            mid > 0.3 * to_f2(1.0) && mid < 0.9 * to_f2(1.0),
            "centre is an even split: {mid}"
        );
    }

    #[test]
    fn mixer_filter_level_and_route() {
        let base = level(&[]);
        let up = level(&[(2330, 6.0)]);
        assert!(up > 1.5 * base && up < 2.2 * base, "+6 dB filter level: {base} -> {up}");
        assert!(level(&[(2332, 2.0)]) < 1e-5, "filter routed to None is silent");
        assert!(level(&[(2344, -48.0)]) < 1e-5, "main fader at the bottom is silent");
        assert!(
            level(&[(2344, -48.0), (2332, 1.0)]) > 0.02,
            "filter routed Direct skips the main fader"
        );
        assert!(
            level(&[(2332, 1.0), (2345, -48.0)]) < 1e-5,
            "direct fader at the bottom is silent"
        );
    }

    #[test]
    fn mixer_bus_sends_levels_and_routes() {
        // OSC A routed to None: only the bus path can sound.
        assert!(level(&[(119, 5.0)]) < 1e-5);
        let full = level(&[(119, 5.0), (2312, 1.0)]);
        let half = level(&[(119, 5.0), (2312, 0.5)]);
        assert!(full > 0.02, "bus 1 send is heard: {full}");
        assert!(
            half > 0.35 * full && half < 0.65 * full,
            "send scales linearly: {half} / {full}"
        );
        assert!(level(&[(119, 5.0), (2313, 1.0)]) > 0.02, "bus 2 send is heard");
        assert!(
            level(&[(119, 5.0), (2312, 1.0), (2340, -36.0)]) < 1e-5,
            "bus 1 fader at the bottom"
        );
        assert!(
            level(&[(119, 5.0), (2313, 1.0), (2340, -36.0)]) > 0.02,
            "bus 2 has its own fader"
        );
        assert!(
            level(&[(119, 5.0), (2312, 1.0), (2344, -48.0)]) < 1e-5,
            "bus -> main follows the main fader"
        );
        assert!(
            level(&[(119, 5.0), (2312, 1.0), (2344, -48.0), (2342, 1.0)]) > 0.02,
            "bus -> direct does not"
        );
        // Filter sends are post filter: with Filter 1 parked on None the send still carries it.
        assert!(level(&[(2332, 2.0), (2320, 1.0)]) > 0.02, "filter 1 -> bus 1");
    }

    const UTIL_ON: (u32, f32) = (2000 + fx::X2_IN_UTIL as u32, 1.0);
    const UTIL_BUS: u32 = 2000 + (fx::X2_BUS + fx::M_UTIL as usize) as u32;
    const UTIL_LEVEL: u32 = 2000 + (fx::X2_LEVEL + fx::M_UTIL as usize) as u32;

    #[test]
    fn bus1_send_reaches_only_bus1_effects() {
        let base = [(119, 5.0), (2312, 1.0), UTIL_ON, (UTIL_LEVEL, -12.0)];
        let dry = level(&[(119, 5.0), (2312, 1.0)]);
        let on_bus1 = level(&[&base[..], &[(UTIL_BUS, 1.0)]].concat());
        let on_bus2 = level(&[&base[..], &[(UTIL_BUS, 2.0)]].concat());
        let r = on_bus1 / dry;
        assert!((r - 0.2512).abs() < 0.01, "BUS 1 rack processes the BUS 1 send: {r}");
        assert_eq!(on_bus2, dry, "BUS 2 rack never sees the BUS 1 send");
        let main = level(&[(119, 5.0), (2312, 1.0), UTIL_ON, (UTIL_LEVEL, -12.0), (UTIL_BUS, 0.0)]);
        let r = main / dry;
        assert!(
            (r - 0.2512).abs() < 0.01,
            "a bus routed to Main runs through the MAIN rack too: {r}"
        );
        let direct = level(&[
            (119, 5.0),
            (2312, 1.0),
            UTIL_ON,
            (UTIL_LEVEL, -12.0),
            (UTIL_BUS, 0.0),
            (2342, 1.0),
        ]);
        assert_eq!(
            direct,
            level(&[(119, 5.0), (2312, 1.0), (2342, 1.0)]),
            "a bus routed to Direct skips MAIN"
        );
    }

    #[test]
    fn bus_level_applies_after_its_rack() {
        // A hard-driven distortion on BUS 1: a fader before it would hardly change the level.
        let dist = [(119, 5.0), (2312, 1.0), (270, 1.0), (272, 1.0), (273, 1.0), (2032, 1.0)];
        let at = |db: f32| level(&[&dist[..], &[(2340, db)]].concat());
        let r = at(-12.0) / at(0.0);
        assert!((r - 0.2512).abs() < 0.01, "-12 dB fader scales the rack output: {r}");
        let rack_db = |db: f32| level(&[&dist[..], &[(2000 + fx::X2_BUS_LEVEL as u32, db)]].concat());
        let r = rack_db(-12.0) / at(0.0);
        assert!(
            (r - 0.2512).abs() < 0.01,
            "the rack's own level also follows the rack: {r}"
        );
    }

    /// `text` as a patch from before the bus racks took the mixer sends.
    fn as_rev2(text: &str) -> String {
        text.lines()
            .map(|l| if l.starts_with("2174=") { "2174=2" } else { l })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn render_patch(text: &str) -> Vec<f32> {
        let mut e = init();
        assert!(e.import_patch(text));
        e.note_on(45, 1.0);
        let (mut l, mut r) = ([0.0_f32; 96], [0.0_f32; 96]);
        let mut out = Vec::new();
        for _ in 0..60 {
            e.process_block(&mut l, &mut r);
            out.extend(l.iter().chain(r.iter()));
        }
        out
    }

    fn patch_of(setup: &[(u32, f32)]) -> String {
        let mut e = init();
        for &(id, v) in setup {
            e.set_param(id, v);
        }
        e.export_patch()
    }

    #[test]
    fn legacy_global_bus_send_patches_render_unchanged() {
        // MAIN send into a BUS 1 rack, with a mixer fader and route that used to have no effect.
        let rack = [UTIL_ON, (UTIL_BUS, 1.0), (UTIL_LEVEL, -6.0), (2058, 0.5), (2059, -3.0)];
        let old = as_rev2(&patch_of(&[&rack[..], &[(2340, -20.0), (2342, 1.0)]].concat()));
        let now = patch_of(&rack);
        let want = render_patch(&now);
        assert!(want.iter().any(|x| x.abs() > 0.01));
        assert_eq!(render_patch(&old), want);
        // Mixer sends into BUS 1 used to skip its rack and its rack level.
        let sends = [(119, 5.0), (2312, 1.0), (2340, -4.0)];
        let old = as_rev2(&patch_of(
            &[
                &sends[..],
                &[UTIL_ON, (UTIL_BUS, 1.0), (UTIL_LEVEL, -12.0), (2059, -6.0)],
            ]
            .concat(),
        ));
        let want = render_patch(&patch_of(&sends));
        assert!(want.iter().any(|x| x.abs() > 0.01));
        assert_eq!(render_patch(&old), want);
        let mut e = init();
        assert!(e.import_patch(&old));
        assert_eq!(e.get_param(2165), 1.0, "the BUS 1 rack is bypassed, not emptied");
        assert_eq!(e.get_param(UTIL_BUS), 1.0);
        assert_eq!(e.get_param(2174), fx::FX_REV);
    }

    #[test]
    fn mixer_sub_route_applies_unless_direct_out_is_on() {
        let sub = |extra: &[(u32, f32)]| {
            let mut s = vec![(100, 0.0), (160, 1.0), (163, 1.0), (165, 0.0)];
            s.extend_from_slice(extra);
            level(&s)
        };
        assert!(sub(&[]) > 0.02, "sub defaults to Filter 1");
        assert!(sub(&[(2305, 5.0)]) < 1e-5, "sub routed to None");
        assert!(sub(&[(2305, 5.0), (165, 1.0)]) > 0.02, "DIRECT wins over the route");
        assert!(
            sub(&[(2305, 3.0), (2332, 2.0)]) > 0.02,
            "sub routed to Main bypasses the filters"
        );
        assert!(sub(&[(2305, 0.0), (2332, 2.0)]) < 1e-5);
        assert!(sub(&[(2404, 5.0)]) < 1e-5, "2404 and 2305 are the same route");
        assert!(
            sub(&[(2305, 4.0)]) > 0.02 && sub(&[(2305, 4.0), (2344, -48.0)]) > 0.02,
            "route Direct sets DIRECT"
        );
    }

    #[test]
    fn mixer_params_roundtrip_and_reset() {
        let mut a = init();
        let set = [
            (2300, 0.25),
            (2303, 1.0),
            (2305, 3.0),
            (2310, 0.5),
            (2317, 0.75),
            (2323, 1.0),
            (2330, -12.0),
            (2331, 6.0),
            (2332, 1.0),
            (2333, 2.0),
            (2340, -6.0),
            (2341, 3.0),
            (2342, 1.0),
            (2343, 1.0),
            (2344, -3.0),
            (2345, 1.5),
            (2365, -0.5),
        ];
        for (id, v) in set {
            a.set_param(id, v);
            assert_eq!(a.get_param(id), v, "param {id}");
        }
        a.set_param(2344, 99.0);
        assert_eq!(a.get_param(2344), 3.0, "main level clamps");
        a.set_param(2344, -3.0);
        let text = a.export_patch();
        let mut b = init();
        assert!(b.import_patch(&text));
        for id in patch::patch_param_ids() {
            assert_eq!(a.get_param(id), b.get_param(id), "param {id}");
        }
        // A patch without mixer lines gets mixer defaults, not leftovers: each balance where its route puts it.
        assert!(b.import_patch("BSP8\n100=1\n"));
        for (id, _) in set {
            let want = match id {
                2300..=2304 => match b.get_param([2404, 119, 139, 159, 175][(id - 2300) as usize]).round() as i32 {
                    0 => 0.0,
                    1 => 1.0,
                    _ => 0.5,
                },
                _ => 0.0,
            };
            assert_eq!(b.get_param(id), want, "param {id} after a patch without it");
        }
        b.set_param(2344, -20.0);
        b.set_param(2365, 0.5);
        b.apply_preset(1);
        assert_eq!(
            (b.get_param(2344), b.get_param(2365)),
            (0.0, 0.0),
            "presets reset the mixer"
        );
    }

    #[test]
    fn matrix_aux_curve_bends_the_aux_source() {
        // Macro 1 (source 8) at full into OSC A level, scaled by Macro 2 (aux, source 9) at 0.5.
        let with_curve = |c: f32| {
            level(&[
                (118, 0.0),
                (10, 1.0),
                (11, 0.5),
                (800, 8.0),
                (801, 118.0),
                (802, 1.0),
                (805, 9.0),
                (2360, c),
            ])
        };
        let lin = with_curve(0.0);
        let (up, down) = (with_curve(0.5), with_curve(-0.5));
        assert!(lin > 0.005, "aux at half lets modulation through: {lin}");
        assert!(up > 1.2 * lin, "positive curve lifts a half-way aux: {lin} -> {up}");
        assert!(down < 0.8 * lin, "negative curve lowers it: {lin} -> {down}");
    }
}
