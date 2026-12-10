//! Parameter addresses and modulation source ids for the UI: where a field of an oscillator, envelope, LFO,
//! EQ band or sidechain module lives. None needs an engine instance.

use bass_synth_dsp::envelope;
use bass_synth_dsp::matrix::{lfo_source, macro_source};
use bass_synth_dsp::modulation::{lfo_param_id, ModSource, LFO_BUSSES, LFO_BUS_PARAM_BASE, NUM_LFOS, NUM_MACROS};
use bass_synth_dsp::sidechain::{SC_ID_BASE, SC_STRIDE};

fn at(base: u32, index: u32, stride: u32, k: u32) -> u32 {
    base.wrapping_add(index.wrapping_mul(stride)).wrapping_add(k)
}

/// Field `k` of OSC A/B/C.
#[no_mangle]
pub extern "C" fn param_id_osc(osc: u32, k: u32) -> u32 {
    at(100, osc, 20, k)
}

/// Field `k` of ENV 1-4.
#[no_mangle]
pub extern "C" fn param_id_env(env: u32, k: u32) -> u32 {
    envelope::base_id(env as usize).wrapping_add(k)
}

/// Field `k` of LFO 1-10.
#[no_mangle]
pub extern "C" fn param_id_lfo(lfo: u32, k: u32) -> u32 {
    lfo_param_id((lfo as usize).min(NUM_LFOS - 1), k)
}

#[no_mangle]
pub extern "C" fn param_id_lfo_ext(lfo: u32, k: u32) -> u32 {
    at(1360, lfo, 4, k)
}

#[no_mangle]
pub extern "C" fn param_id_lfo_aux(lfo: u32, k: u32) -> u32 {
    at(1700, lfo, 8, k)
}

/// Matrix destination of point bus `k` (0-based) of an LFO.
#[no_mangle]
pub extern "C" fn param_id_lfo_bus(lfo: u32, k: u32) -> u32 {
    at(LFO_BUS_PARAM_BASE, lfo, LFO_BUSSES as u32, k)
}

#[no_mangle]
pub extern "C" fn param_id_macro(m: u32) -> u32 {
    at(10, m, 1, 0)
}

/// Field `k` of a dynamic EQ band.
#[no_mangle]
pub extern "C" fn param_id_eq_band(band: u32, k: u32) -> u32 {
    at(500, band, 30, k)
}

#[no_mangle]
pub extern "C" fn param_id_eq_harm_fund(band: u32) -> u32 {
    at(710, band, 1, 0)
}

/// Field `k` of an EQ modulator.
#[no_mangle]
pub extern "C" fn param_id_eq_mod(m: u32, k: u32) -> u32 {
    at(720, m, 8, k)
}

/// Field `field` (`sidechain::F_*`) of sidechain module `module`.
#[no_mangle]
pub extern "C" fn param_id_sc(module: u32, field: u32) -> u32 {
    at(SC_ID_BASE, module, SC_STRIDE as u32, field)
}

/// 1 for a dynamic EQ parameter; the EQ page redraws as a whole when one changes.
#[no_mangle]
pub extern "C" fn param_is_eq(id: u32) -> u32 {
    (400..800).contains(&id) as u32
}

#[no_mangle]
pub extern "C" fn source_id_env(env: u32) -> u32 {
    match env {
        0 => ModSource::Env1 as u32,
        1 => ModSource::Env2 as u32,
        2 => ModSource::Env3 as u32,
        _ => ModSource::Env4 as u32,
    }
}

#[no_mangle]
pub extern "C" fn source_id_lfo(lfo: u32) -> u32 {
    lfo_source((lfo as usize).min(NUM_LFOS - 1)) as u32
}

#[no_mangle]
pub extern "C" fn source_id_macro(m: u32) -> u32 {
    macro_source((m as usize).min(NUM_MACROS - 1)) as u32
}

/// Source of the keyboard's mod wheel strip.
#[no_mangle]
pub extern "C" fn source_id_wheel() -> u32 {
    ModSource::ModWheel as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use bass_synth_dsp::param_meta::meta;

    fn name(id: u32) -> String {
        meta(id).map(|m| m.name.clone()).unwrap_or_default()
    }

    #[test]
    fn addresses_land_on_the_named_parameters() {
        assert_eq!(name(param_id_osc(1, 2)), "OSC B Bank");
        assert_eq!(name(param_id_env(0, 4)), "ENV 1 Release");
        assert_eq!(param_id_env(3, 0), 290);
        assert_eq!(name(param_id_lfo(3, 3)), "LFO 4 Rate");
        assert_eq!(param_id_lfo(4, 0), 1100);
        assert_eq!((param_id_lfo_ext(2, 1), param_id_lfo_aux(2, 1)), (1369, 1717));
        assert_eq!(param_id_lfo_bus(1, 2), 3410);
        assert_eq!(name(param_id_macro(3)), "Macro 4");
        assert_eq!(name(param_id_eq_band(1, 2)), "Band 2 Frequency");
        assert_eq!(param_id_eq_harm_fund(6), 716);
        assert_eq!(name(param_id_eq_mod(1, 3)), "EQ Mod 2 Target Param");
        assert_eq!(param_id_sc(2, 3), SC_ID_BASE + 35);
        for id in [
            param_id_lfo_ext(9, 0),
            param_id_lfo_aux(9, 0),
            param_id_eq_harm_fund(0),
            param_id_sc(12, 15),
        ] {
            assert!(meta(id).is_some(), "param {id}");
        }
    }

    #[test]
    fn eq_parameters_are_the_400_to_799_block() {
        assert_eq!(
            [param_is_eq(399), param_is_eq(400), param_is_eq(799), param_is_eq(800)],
            [0, 1, 1, 0]
        );
        assert_eq!(param_is_eq(param_id_eq_band(6, 29)), 1);
        assert_eq!(param_is_eq(param_id_eq_mod(3, 7)), 1);
    }

    #[test]
    fn source_ids_follow_the_engine() {
        assert_eq!([source_id_env(0), source_id_env(2), source_id_env(3)], [1, 3, 14]);
        assert_eq!(
            [source_id_lfo(0), source_id_lfo(3), source_id_lfo(4), source_id_lfo(9)],
            [4, 7, 15, 20]
        );
        assert_eq!(
            [
                source_id_macro(0),
                source_id_macro(3),
                source_id_macro(4),
                source_id_macro(7)
            ],
            [8, 11, 21, 24]
        );
    }
}
