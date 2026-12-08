//! Area guides of the dynamic EQ graph: named frequency regions, a keyboard strip and octave bands.

/// (low Hz, high Hz, label, [red, green, blue, opacity percent]).
type AreaBox = (f32, f32, &'static str, [u8; 4]);

enum Area {
    Boxes(&'static [AreaBox]),
    Keys { size: u8, top: bool },
    Octaves,
}

const AREAS: [(&str, Area); 28] = [
    ("Empty", Area::Boxes(&[])),
    (
        "Drums",
        Area::Boxes(&[
            (35.0, 95.0, "Kick Sub/Body", [184, 59, 57, 16]),
            (110.0, 260.0, "Snare Body / Toms", [201, 156, 60, 15]),
            (400.0, 900.0, "Boxiness / Honk", [137, 184, 66, 14]),
            (1500.0, 4500.0, "Kick Click / Snap", [47, 163, 196, 14]),
            (6000.0, 15000.0, "Hats / Cymbals", [143, 108, 224, 14]),
        ]),
    ),
    (
        "Frequencies",
        Area::Boxes(&[
            (20.0, 60.0, "Sub Bass", [143, 108, 224, 14]),
            (60.0, 250.0, "Bass", [79, 123, 230, 14]),
            (250.0, 500.0, "Low Mid", [47, 163, 196, 14]),
            (500.0, 2000.0, "Midrange", [60, 166, 104, 14]),
            (2000.0, 6000.0, "Presence", [201, 156, 60, 14]),
            (6000.0, 20000.0, "Brilliance / Air", [207, 89, 85, 14]),
        ]),
    ),
    ("Octaves", Area::Octaves),
    ("Keyboard 1 (top)", Area::Keys { size: 1, top: true }),
    ("Keyboard 2 (top)", Area::Keys { size: 2, top: true }),
    ("Keyboard 3 (top)", Area::Keys { size: 3, top: true }),
    ("Keyboard 1 (bottom)", Area::Keys { size: 1, top: false }),
    ("Keyboard 2 (bottom)", Area::Keys { size: 2, top: false }),
    ("Keyboard 3 (bottom)", Area::Keys { size: 3, top: false }),
    (
        "Kick",
        Area::Boxes(&[
            (28.0, 55.0, "Sub Weight", [184, 59, 57, 18]),
            (55.0, 110.0, "Punch", [201, 156, 60, 16]),
            (220.0, 450.0, "Cardboard Mud", [137, 184, 66, 14]),
            (2200.0, 5500.0, "Beater Click", [47, 163, 196, 15]),
        ]),
    ),
    (
        "Snare",
        Area::Boxes(&[
            (120.0, 250.0, "Fundamental Body", [184, 59, 57, 17]),
            (400.0, 800.0, "Ring / Box", [201, 156, 60, 14]),
            (1800.0, 4000.0, "Crack", [60, 166, 104, 15]),
            (6000.0, 12000.0, "Snare Wires", [79, 123, 230, 15]),
        ]),
    ),
    (
        "Hihat",
        Area::Boxes(&[
            (200.0, 500.0, "Bleed Cut", [207, 89, 85, 12]),
            (1500.0, 4500.0, "Stick Attack", [201, 156, 60, 15]),
            (6500.0, 16000.0, "Sizzle / Sheen", [47, 163, 196, 16]),
        ]),
    ),
    (
        "Cymbal",
        Area::Boxes(&[
            (300.0, 800.0, "Gong / Wash", [201, 156, 60, 14]),
            (2500.0, 6000.0, "Ping / Harsh", [207, 89, 85, 15]),
            (7500.0, 18000.0, "Shimmer / Air", [79, 123, 230, 16]),
        ]),
    ),
    (
        "Toms",
        Area::Boxes(&[
            (75.0, 180.0, "Floor / Rack Body", [184, 59, 57, 17]),
            (300.0, 650.0, "Boxy Mid", [201, 156, 60, 14]),
            (2500.0, 5500.0, "Skin Attack", [47, 163, 196, 15]),
        ]),
    ),
    (
        "Acoustic Guitar",
        Area::Boxes(&[
            (80.0, 180.0, "Body Boom", [201, 156, 60, 15]),
            (200.0, 500.0, "Warmth", [60, 166, 104, 15]),
            (2000.0, 5000.0, "Pick / Clarity", [47, 163, 196, 15]),
            (8000.0, 15000.0, "Sparkle", [143, 108, 224, 14]),
        ]),
    ),
    (
        "Electric Guitar",
        Area::Boxes(&[
            (90.0, 220.0, "Chug / Thump", [207, 89, 85, 16]),
            (350.0, 900.0, "Mid Thickness", [201, 156, 60, 15]),
            (1500.0, 4500.0, "Bite / Crunch", [60, 166, 104, 16]),
            (5000.0, 9000.0, "Fizz Zone", [143, 108, 224, 14]),
        ]),
    ),
    (
        "Bass Guitar",
        Area::Boxes(&[
            (35.0, 80.0, "Fundamental Sub", [143, 108, 224, 16]),
            (80.0, 200.0, "Warmth / Weight", [79, 123, 230, 16]),
            (250.0, 550.0, "Mud", [201, 156, 60, 14]),
            (700.0, 1800.0, "Growl / Finger", [60, 166, 104, 16]),
            (2200.0, 4800.0, "String Clank", [47, 163, 196, 15]),
        ]),
    ),
    (
        "Organ",
        Area::Boxes(&[
            (50.0, 180.0, "Pedal Bass", [143, 108, 224, 15]),
            (300.0, 1200.0, "Drawbar Body", [60, 166, 104, 15]),
            (2000.0, 5500.0, "Key Click / Horn", [201, 156, 60, 15]),
        ]),
    ),
    (
        "Piano",
        Area::Boxes(&[
            (40.0, 160.0, "Low Resonance", [79, 123, 230, 14]),
            (250.0, 700.0, "Warmth", [60, 166, 104, 14]),
            (1500.0, 4500.0, "Hammer Attack", [201, 156, 60, 15]),
            (6000.0, 14000.0, "Air", [47, 163, 196, 14]),
        ]),
    ),
    (
        "Brass",
        Area::Boxes(&[
            (120.0, 350.0, "Horn Body", [201, 156, 60, 15]),
            (700.0, 2000.0, "Honk / Bite", [207, 89, 85, 15]),
            (2500.0, 6500.0, "Blare / Presence", [137, 184, 66, 14]),
        ]),
    ),
    (
        "Strings",
        Area::Boxes(&[
            (140.0, 350.0, "Cello / Warmth", [60, 166, 104, 15]),
            (600.0, 1500.0, "Nasal", [201, 156, 60, 14]),
            (2500.0, 6000.0, "Bow Rosin", [47, 163, 196, 15]),
            (7000.0, 15000.0, "Silk / Air", [143, 108, 224, 15]),
        ]),
    ),
    (
        "Vocal Male",
        Area::Boxes(&[
            (90.0, 200.0, "Chest", [79, 123, 230, 15]),
            (300.0, 650.0, "Mud", [201, 156, 60, 14]),
            (2000.0, 5000.0, "Presence", [60, 166, 104, 16]),
            (6000.0, 11000.0, "Sibilance", [207, 89, 85, 15]),
        ]),
    ),
    (
        "Vocal Female",
        Area::Boxes(&[
            (160.0, 320.0, "Fundamental", [79, 123, 230, 15]),
            (400.0, 900.0, "Warmth", [60, 166, 104, 14]),
            (2500.0, 5500.0, "Presence", [47, 163, 196, 16]),
            (6500.0, 12000.0, "De-Ess / Air", [207, 89, 85, 15]),
        ]),
    ),
    (
        "Sax",
        Area::Boxes(&[
            (160.0, 420.0, "Warmth", [201, 156, 60, 15]),
            (900.0, 2200.0, "Reed Honk", [207, 89, 85, 15]),
            (3000.0, 7000.0, "Edge / Breath", [47, 163, 196, 15]),
        ]),
    ),
    (
        "Synth Lead",
        Area::Boxes(&[
            (180.0, 450.0, "Body", [79, 123, 230, 14]),
            (800.0, 2400.0, "Cut / Nasal", [201, 156, 60, 15]),
            (2500.0, 7500.0, "Presence / Saw", [60, 166, 104, 16]),
            (8000.0, 18000.0, "Air / Shimmer", [143, 108, 224, 14]),
        ]),
    ),
    (
        "Synth Bass",
        Area::Boxes(&[
            (28.0, 65.0, "Sub Fundamental", [143, 108, 224, 18]),
            (65.0, 140.0, "Bass Punch", [79, 123, 230, 17]),
            (180.0, 400.0, "Mud Pocket", [201, 156, 60, 15]),
            (700.0, 2500.0, "Reese / FM Growl", [60, 166, 104, 16]),
            (3000.0, 8000.0, "Crisp Harmonics", [47, 163, 196, 15]),
        ]),
    ),
    (
        "Instruments",
        Area::Boxes(&[
            (30.0, 80.0, "Kick / Sub", [184, 59, 57, 15]),
            (80.0, 220.0, "Bass / Snare", [201, 156, 60, 14]),
            (250.0, 700.0, "Guitars / Warm", [137, 184, 66, 14]),
            (800.0, 2800.0, "Vocals / Keys", [60, 166, 104, 14]),
            (3000.0, 7500.0, "Presence / Bite", [47, 163, 196, 14]),
            (8000.0, 18000.0, "Hats / Air", [143, 108, 224, 14]),
        ]),
    ),
];

const LOW_HZ: f64 = 20.0;
const HIGH_HZ: f64 = 20000.0;

/// Guide `index` as text: "name\tkind\tsize\ttop" (kind 0 boxes, 1 keyboard, 2 octaves), then one
/// "low Hz\thigh Hz\tlabel\tmark" line per region. The mark is a box's "r,g,b,opacity" or "1" on a black key.
fn area_text(index: usize) -> String {
    use std::fmt::Write;
    let Some((name, area)) = AREAS.get(index) else {
        return String::new();
    };
    let mut s = String::new();
    match area {
        Area::Boxes(rows) => {
            let _ = write!(s, "{name}\t0\t0\t0");
            for (lo, hi, label, c) in rows.iter() {
                let _ = write!(
                    s,
                    "\n{lo}\t{hi}\t{label}\t{},{},{},{}",
                    c[0],
                    c[1],
                    c[2],
                    c[3] as f32 / 100.0
                );
            }
        }
        Area::Keys { size, top } => {
            let _ = write!(s, "{name}\t1\t{size}\t{}", *top as u8);
            for midi in 21..=108u8 {
                let edge = |d: f64| 440.0 * 2f64.powf((midi as f64 + d - 69.0) / 12.0);
                let (lo, hi) = (edge(-0.5).max(LOW_HZ), edge(0.5).min(HIGH_HZ));
                let label = if midi % 12 == 0 {
                    format!("C{}", midi / 12 - 1)
                } else {
                    String::new()
                };
                let black = matches!(midi % 12, 1 | 3 | 6 | 8 | 10);
                let _ = write!(s, "\n{lo}\t{hi}\t{label}\t{}", black as u8);
            }
        }
        Area::Octaves => {
            let _ = write!(s, "{name}\t2\t0\t0");
            let mut f = 27.5f64;
            let mut i = 0;
            while f < HIGH_HZ {
                let _ = write!(
                    s,
                    "\n{}\t{}\tOct {i} ({}Hz)\t",
                    f.max(LOW_HZ),
                    (f * 2.0).min(HIGH_HZ),
                    f.round()
                );
                f *= 2.0;
                i += 1;
            }
        }
    }
    s
}

#[no_mangle]
pub extern "C" fn eq_area_count() -> usize {
    AREAS.len()
}

/// Writes guide `index` (see `area_text`) to the rules text buffer; returns its byte length.
#[no_mangle]
pub extern "C" fn eq_area_text(index: u32) -> usize {
    crate::rules::put_text(area_text(index as usize))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(index: usize) -> Vec<(f64, f64, String)> {
        let text = area_text(index);
        let mut out = Vec::new();
        for line in text.lines().skip(1) {
            let f: Vec<&str> = line.split('\t').collect();
            assert_eq!(f.len(), 4, "{line}");
            out.push((f[0].parse().unwrap(), f[1].parse().unwrap(), f[2].to_string()));
        }
        out
    }

    #[test]
    fn every_guide_lists_rising_regions_inside_the_graph() {
        assert_eq!(eq_area_count(), 28);
        assert_eq!(area_text(0), "Empty\t0\t0\t0");
        assert_eq!(area_text(28), "");
        for i in 0..AREAS.len() {
            for (lo, hi, _) in rows(i) {
                assert!((LOW_HZ..hi).contains(&lo) && hi <= HIGH_HZ, "{i} {lo} {hi}");
            }
        }
    }

    #[test]
    fn keyboard_and_octave_guides_follow_the_notes() {
        let keys = rows(4);
        assert_eq!(keys.len(), 88);
        assert_eq!(keys.iter().filter(|k| !k.2.is_empty()).count(), 8);
        let a4 = &keys[69 - 21];
        assert!(a4.0 < 440.0 && a4.1 > 440.0);
        assert!(area_text(4).starts_with("Keyboard 1 (top)\t1\t1\t1"));
        assert!(area_text(9).starts_with("Keyboard 3 (bottom)\t1\t3\t0"));
        let oct = rows(3);
        assert_eq!(oct.len(), 10);
        assert_eq!(oct[0], (27.5, 55.0, "Oct 0 (28Hz)".to_string()));
        assert_eq!(oct[9].1, HIGH_HZ);
        let drums = area_text(1);
        assert_eq!(drums.lines().nth(1), Some("35\t95\tKick Sub/Body\t184,59,57,0.16"));
    }
}
