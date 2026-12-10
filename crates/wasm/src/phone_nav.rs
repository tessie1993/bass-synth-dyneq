//! Phone navigation for the web shell (`bass_synth_dsp::phone_nav`): which group holds a screen, what a press on
//! a group opens, the oscillator pitch row's params, and the ids the shell reads from the tables.

use bass_synth_dsp::phone_nav as nav;

/// Ids of the shell tables: NAV (first extra page, the view modes' group, the wheels' start state) and OSC_MENU.
pub(crate) fn nav_ids() -> Vec<(&'static str, &'static str, u32)> {
    let mut v = vec![
        ("NAV", "FIRST_EXTRA_PAGE", nav::FIRST_EXTRA_PAGE as u32),
        ("NAV", "VIEW_MODE_GROUP", nav::VIEW_MODE_GROUP as u32),
        ("NAV", "SOUND", nav::SOUND as u32),
        ("NAV", "WHEELS_SHOWN", nav::KB_WHEELS_SHOWN as u32),
    ];
    v.extend(nav::OSC_MENU_IDS.iter().map(|&(n, m)| ("OSC_MENU", n, m as u32)));
    v
}

/// The group (`phone_nav::GROUPS` index) that holds screen `screen` (`phone_nav::SCREENS` index).
#[no_mangle]
pub extern "C" fn ui_nav_group_of(screen: u32) -> u32 {
    nav::group_of(screen as usize) as u32
}

/// The screen a press on group `group` opens; `active` when it is the group shown, `last` its last screen.
#[no_mangle]
pub extern "C" fn ui_nav_press(group: u32, active: u32, last: u32) -> u32 {
    nav::group_press(group as usize, active != 0, last as usize) as u32
}

/// Param of knob `k` of oscillator `osc`'s pitch row.
#[no_mangle]
pub extern "C" fn ui_pitch_param(osc: u32, k: u32) -> u32 {
    nav::pitch_param(osc as usize, k as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(key: &str) -> u32 {
        nav::screen_index(key).unwrap() as u32
    }

    #[test]
    fn groups_and_presses_follow_the_dsp_table() {
        assert_eq!(nav::GROUPS[ui_nav_group_of(screen("eq")) as usize], "fx");
        assert_eq!(nav::GROUPS[ui_nav_group_of(screen("seq")) as usize], "play");
        let modg = ui_nav_group_of(screen("mod"));
        assert_eq!(ui_nav_press(modg, 1, screen("mod")), screen("matrix"));
        assert_eq!(ui_nav_press(modg, 0, screen("matrix")), screen("matrix"));
    }

    #[test]
    fn pitch_row_params_are_the_oscillator_fields_and_coarse() {
        assert_eq!(ui_pitch_param(1, 0), crate::ids::param_id_osc(1, 3));
        assert_eq!(ui_pitch_param(2, 2), crate::ids::param_id_osc(2, 5));
        assert_eq!(ui_pitch_param(2, 3), 3702);
    }

    #[test]
    fn ids_name_the_menu_and_the_wheels_start_hidden() {
        let ids = nav_ids();
        let get = |g: &str, n: &str| ids.iter().find(|e| e.0 == g && e.1 == n).unwrap().2;
        assert_eq!(get("OSC_MENU", "EDIT_TABLE"), 4);
        assert_eq!(get("NAV", "WHEELS_SHOWN"), 0);
        assert_eq!(nav::GROUPS[get("NAV", "VIEW_MODE_GROUP") as usize], "global");
    }
}
