//! Groups of the modulation destination menu. Every destination is classified here; one that is not fails
//! `every_destination_has_a_group`.

use crate::param_meta::{param_table, FX_MODULE_NAMES};
use std::collections::BTreeMap;

pub const SYNTH_GROUPS: [&str; 9] =
    ["Global & Macros", "Oscillators", "Sub & Noise", "Filters", "LFOs", "Dynamic EQ", "Envelopes", "Arp", "Mixer"];
pub const G_GLOBAL: u32 = 0;
pub const G_OSC: u32 = 1;
pub const G_SUB_NOISE: u32 = 2;
pub const G_FILTER: u32 = 3;
pub const G_LFO: u32 = 4;
pub const G_EQ: u32 = 5;
pub const G_ENV: u32 = 6;
pub const G_ARP: u32 = 7;
pub const G_MIXER: u32 = 8;
/// Group of FX rack module `m` is `G_FX + m`; `G_FX_OUT` is the rack output and buses.
pub const G_FX: u32 = 100;
pub const G_FX_OUT: u32 = G_FX + FX_MODULE_NAMES.len() as u32;
pub const G_OTHER: u32 = u32::MAX;

/// Menu group of destination `id`, `None` when the id is not classified.
pub fn mod_dest_group(id: u32) -> Option<u32> {
    let fx = |m: u32| Some(G_FX + m);
    match id {
        2016..=2029 => fx(id - 2016),
        2600..=2807 => fx((id - 2600) / 16),
        2150 | 2151 => fx(7),
        2152 | 2153 | 2158 => fx(4),
        2154 | 2155 | 2159 => fx(5),
        2156 | 2157 | 2160 => fx(6),
        2161 => fx(0),
        2162 => fx(11),
        2163 | 2167 | 2168 => fx(8),
        2170..=2173 => fx(2),
        2164..=2166 => Some(G_FX_OUT),
        270 | 271 => fx(0),
        275 => fx(1),
        280 => fx(2),
        283 => fx(3),
        2053 | 2055 => fx(11),
        2054 | 2056 => fx(12),
        2057 | 2176..=2188 => fx(13),
        1420..=1430 => fx(id - 1420),
        2000..=2013 => fx(id - 2000),
        2032..=2045 => fx(id - 2032),
        272..=274 | 2070..=2073 => fx(0),
        276..=279 | 2076..=2078 => fx(1),
        281 | 282 | 2080..=2084 => fx(2),
        284..=286 | 2086..=2095 => fx(3),
        1440..=1444 | 2098..=2101 => fx(4),
        1445..=1449 | 2104 => fx(5),
        1450..=1454 | 2106..=2108 => fx(6),
        1455..=1459 | 2110..=2114 => fx(7),
        1460..=1469 | 2062 => fx(8),
        1470..=1479 | 2116..=2119 => fx(9),
        1480..=1484 => fx(10),
        2126..=2132 => fx(11),
        2136..=2144 => fx(12),
        287 | 1431 | 2058..=2061 => Some(G_FX_OUT),
        3 | 4 | 10..=17 | 1803 | 2400 => Some(G_GLOBAL),
        100..=159 | 3700..=3702 | 1816..=1818 | 2200..=2235 | 2500..=2559 => Some(G_OSC),
        crate::multisample::PARAM_BASE..=crate::multisample::PARAM_END => Some(G_OSC),
        crate::osc_opts::OPT_BASE..=crate::osc_opts::OPT_END => Some(G_OSC),
        crate::sample_play::PARAM_BASE..=crate::sample_play::PARAM_END => Some(G_OSC),
        160..=179 => Some(G_SUB_NOISE),
        180..=199 | 2330 | 2331 => Some(G_FILTER),
        2300..=2304 | 2310..=2323 | 2340 | 2341 | 2344 | 2345 => Some(G_MIXER),
        230..=269 | 1100..=1159 | 3400..=3479 | 1360..=1399 | 3710 => Some(G_LFO),
        200..=229 | 290..=297 | 2410..=2421 | 4600..=4639 => Some(G_ENV),
        1500..=1506 | 1900..=1924 | 5010..=5017 => Some(G_ARP),
        400..=422 | 500..=799 => Some(G_EQ),
        _ => None,
    }
}

pub fn group_label(group: u32) -> String {
    if let Some(name) = SYNTH_GROUPS.get(group as usize) {
        (*name).to_string()
    } else if (G_FX..G_FX_OUT).contains(&group) {
        format!("FX · {}", FX_MODULE_NAMES[(group - G_FX) as usize])
    } else if group == G_FX_OUT {
        "FX · Output & Buses".to_string()
    } else {
        "Other".to_string()
    }
}

/// The destination menu: (group label, destination ids ascending), groups in menu order.
pub fn mod_dest_groups() -> Vec<(String, Vec<u32>)> {
    let mut groups: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    let table = param_table();
    let mut ids: Vec<u32> = table.iter().map(|m| m.id).filter(|&id| crate::matrix::dest_kind(id) != 0).collect();
    ids.sort_unstable();
    for id in ids {
        groups.entry(mod_dest_group(id).unwrap_or(G_OTHER)).or_default().push(id);
    }
    groups.into_iter().map(|(g, ids)| (group_label(g), ids)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    // (first id, last id, group) of every destination, as the menu grouped them before the grouping moved here,
    // with the destinations that used to fall through to Dynamic EQ put where they belong.
    const GOLDEN: &[(u32, u32, u32)] = &[
        (4, 4, 0), (10, 17, 0), (103, 106, 1), (108, 110, 1), (114, 114, 1), (116, 118, 1), (123, 126, 1),
        (128, 130, 1), (134, 134, 1), (136, 138, 1), (143, 146, 1), (148, 150, 1), (154, 154, 1), (156, 158, 1),
        (163, 164, 2), (172, 173, 2), (176, 177, 2), (182, 186, 3), (188, 188, 3), (192, 196, 3), (198, 198, 3),
        (200, 206, 6), (210, 216, 6), (220, 226, 6), (233, 233, 4), (236, 239, 4), (243, 243, 4), (246, 249, 4),
        (253, 253, 4), (256, 259, 4), (263, 263, 4), (266, 269, 4), (270, 274, 100), (275, 279, 101), (280, 282, 102),
        (283, 286, 103), (287, 287, G_FX_OUT), (290, 296, 6), (401, 408, 5), (410, 413, 5), (415, 416, 5), (419, 420, 5),
        (500, 500, 5), (502, 504, 5), (507, 517, 5), (520, 520, 5), (522, 527, 5), (530, 530, 5), (532, 534, 5),
        (537, 547, 5), (550, 550, 5), (552, 557, 5), (560, 560, 5), (562, 564, 5), (567, 577, 5), (580, 580, 5),
        (582, 587, 5), (590, 590, 5), (592, 594, 5), (597, 607, 5), (610, 610, 5), (612, 617, 5), (620, 620, 5),
        (622, 624, 5), (627, 637, 5), (640, 640, 5), (642, 647, 5), (650, 650, 5), (652, 654, 5), (657, 667, 5),
        (670, 670, 5), (672, 677, 5), (680, 680, 5), (682, 684, 5), (687, 697, 5), (700, 700, 5), (702, 707, 5),
        (1103, 1103, 4), (1106, 1109, 4), (1113, 1113, 4), (1116, 1119, 4), (1123, 1123, 4), (1126, 1129, 4),
        (1133, 1133, 4), (1136, 1139, 4), (1143, 1143, 4), (1146, 1149, 4), (1153, 1153, 4), (1156, 1159, 4),
        (1360, 1399, 4), (1420, 1420, 100), (1421, 1421, 101), (1422, 1422, 102), (1423, 1423, 103),
        (1424, 1424, 104), (1425, 1425, 105), (1426, 1426, 106), (1427, 1427, 107), (1428, 1428, 108),
        (1429, 1429, 109), (1430, 1430, 110), (1431, 1431, G_FX_OUT), (1440, 1443, 104), (1445, 1449, 105),
        (1450, 1454, 106), (1455, 1459, 107), (1460, 1465, 108), (1470, 1477, 109), (1480, 1483, 110),
        (1502, 1502, 7), (1504, 1504, 7), (1902, 1902, 7), (2000, 2000, 100), (2001, 2001, 101), (2002, 2002, 102),
        (2003, 2003, 103), (2004, 2004, 104), (2005, 2005, 105), (2006, 2006, 106), (2007, 2007, 107),
        (2008, 2008, 108), (2009, 2009, 109), (2010, 2010, 110), (2011, 2011, 111), (2012, 2012, 112),
        (2016, 2016, 100), (2017, 2017, 101), (2018, 2018, 102), (2019, 2019, 103), (2020, 2020, 104),
        (2021, 2021, 105), (2022, 2022, 106), (2023, 2023, 107), (2024, 2024, 108), (2025, 2025, 109),
        (2026, 2026, 110), (2027, 2027, 111), (2028, 2028, 112), (2032, 2032, 100), (2033, 2033, 101),
        (2034, 2034, 102), (2035, 2035, 103), (2036, 2036, 104), (2037, 2037, 105), (2038, 2038, 106),
        (2039, 2039, 107), (2040, 2040, 108), (2041, 2041, 109), (2042, 2042, 110), (2043, 2043, 111),
        (2044, 2044, 112), (2053, 2053, 111), (2054, 2054, 112), (2055, 2055, 111), (2056, 2056, 112),
        (2058, 2061, G_FX_OUT), (2062, 2062, 108), (2070, 2073, 100), (2076, 2078, 101), (2080, 2084, 102),
        (2086, 2095, 103), (2098, 2101, 104), (2104, 2104, 105), (2106, 2108, 106), (2110, 2112, 107),
        (2116, 2119, 109), (2126, 2130, 111), (2132, 2132, 111), (2136, 2144, 112), (2150, 2151, 107),
        (2152, 2153, 104), (2154, 2155, 105), (2156, 2157, 106), (2158, 2158, 104), (2159, 2159, 105),
        (2160, 2160, 106), (2161, 2161, 100), (2162, 2162, 111), (2163, 2163, 108), (2164, 2166, G_FX_OUT),
        (2330, 2331, 3), (2508, 2509, 1), (2528, 2529, 1), (2548, 2549, 1), (2602, 2606, 100), (2609, 2609, 100),
        (2612, 2615, 100), (2618, 2622, 101), (2625, 2625, 101), (2628, 2631, 101), (2634, 2638, 102),
        (2641, 2641, 102), (2644, 2647, 102), (2650, 2654, 103), (2657, 2657, 103), (2660, 2663, 103),
        (2666, 2670, 104), (2673, 2673, 104), (2676, 2679, 104), (2682, 2686, 105), (2689, 2689, 105),
        (2692, 2695, 105), (2698, 2702, 106), (2705, 2705, 106), (2708, 2711, 106), (2714, 2718, 107),
        (2721, 2721, 107), (2724, 2727, 107), (2730, 2734, 108), (2737, 2737, 108), (2740, 2743, 108),
        (2746, 2750, 109), (2753, 2753, 109), (2756, 2759, 109), (2762, 2766, 110), (2769, 2769, 110),
        (2772, 2775, 110), (2778, 2782, 111), (2785, 2785, 111), (2788, 2791, 111), (2794, 2798, 112),
        (2801, 2801, 112), (2804, 2807, 112), (3400, 3479, 4), (3700, 3702, 1), (6210, 6210, 1), (6221, 6221, 1), (6232, 6232, 1),
    ];

    fn dests() -> Vec<u32> {
        param_table().iter().map(|m| m.id).filter(|&id| crate::matrix::dest_kind(id) != 0).collect()
    }

    #[test]
    fn grouping_matches_the_menu() {
        for &(a, b, g) in GOLDEN {
            for id in a..=b {
                assert_eq!(mod_dest_group(id), Some(g), "destination {id}");
            }
        }
    }

    #[test]
    fn every_destination_has_a_group() {
        for id in dests() {
            assert!(mod_dest_group(id).is_some(), "destination {id} has no menu group");
        }
        assert!(mod_dest_groups().iter().all(|g| g.0 != "Other"));
    }

    #[test]
    fn stray_destinations_leave_dynamic_eq() {
        for id in 1360..=1399 {
            assert_eq!(mod_dest_group(id), Some(G_LFO), "LFO extra {id}");
        }
        assert_eq!(mod_dest_group(2330), Some(G_FILTER));
        assert_eq!(mod_dest_group(2331), Some(G_FILTER));
        for id in [2508, 2509, 2528, 2529, 2548, 2549] {
            assert_eq!(mod_dest_group(id), Some(G_OSC), "grain control {id}");
        }
        for id in [1502, 1504, 1902] {
            assert_eq!(mod_dest_group(id), Some(G_ARP), "arp control {id}");
        }
        let names: HashMap<u32, String> = param_table().into_iter().map(|m| (m.id, m.name)).collect();
        let groups = mod_dest_groups();
        let eq = &groups.iter().find(|g| g.0 == "Dynamic EQ").unwrap().1;
        for id in eq {
            let n = &names[id];
            assert!(n.starts_with("EQ ") || n.starts_with("Band ") || n.starts_with("Auto-"), "{id} {n} in Dynamic EQ");
        }
    }

    #[test]
    fn table_destinations_sit_with_their_panels() {
        let want: [(&[u32], u32); 9] = [
            (&[3, 1803, 2400], G_GLOBAL),
            (&[111, 112, 151, 2200, 2204, 2233, 2500, 2507, 2559], G_OSC),
            (&[187, 197], G_FILTER),
            (&[2300, 2304, 2310, 2323, 2340, 2341, 2344, 2345], G_MIXER),
            (&[3710], G_LFO),
            (&[2410, 2421, 4600, 4611, 4630, 4631], G_ENV),
            (&[1505, 1903, 1912, 1921, 1922], G_ARP),
            (&[724, 725, 726, 748, 749, 750], G_EQ),
            (&[2330, 2331], G_FILTER),
        ];
        let listed = dests();
        for (ids, g) in want {
            for &id in ids {
                assert!(listed.contains(&id), "{id} is missing from the menu");
                assert_eq!(mod_dest_group(id), Some(g), "destination {id}");
            }
        }
        let groups = mod_dest_groups();
        let mixer = &groups.iter().find(|g| g.0 == "Mixer").unwrap().1;
        assert_eq!(mixer.len(), 5 + 14 + 4);
    }

    #[test]
    fn menu_lists_every_destination_once_in_order() {
        let groups = mod_dest_groups();
        let labels: Vec<&str> = groups.iter().map(|g| g.0.as_str()).collect();
        assert_eq!(&labels[..9], &SYNTH_GROUPS[..]);
        assert_eq!(labels[9], "FX · Distortion");
        assert_eq!(labels.last(), Some(&"FX · Output & Buses"));
        let mut all: Vec<u32> = groups.iter().flat_map(|g| g.1.iter().copied()).collect();
        assert!(groups.iter().all(|g| g.1.windows(2).all(|w| w[0] < w[1])));
        all.sort_unstable();
        let mut want = dests();
        want.sort_unstable();
        assert_eq!(all, want);
    }
}
