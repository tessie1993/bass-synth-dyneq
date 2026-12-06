//! What an import mapped, approximated and dropped, with user-facing labels.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub label: String,
    pub note: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub applied: usize,
    pub approximated: Vec<Entry>,
    pub unsupported: Vec<Entry>,
}

impl Report {
    pub fn applied(&mut self) {
        self.applied += 1;
    }

    pub fn approx(&mut self, path: &str, note: String) {
        self.applied += 1;
        self.approximated.push(Entry {
            label: label_for(path),
            note,
        });
    }

    pub fn unsupported(&mut self, path: &str, note: String) {
        self.unsupported.push(Entry {
            label: label_for(path),
            note,
        });
    }

    /// Controls taken over exactly.
    pub fn mapped(&self) -> usize {
        self.applied.saturating_sub(self.approximated.len())
    }
}

/// "label — note" lines, repeats folded into one line with a count.
pub fn group(list: &[Entry]) -> Vec<String> {
    let mut seen: Vec<(&Entry, usize)> = Vec::new();
    for e in list {
        match seen.iter_mut().find(|(s, _)| s.label == e.label && s.note == e.note) {
            Some(s) => s.1 += 1,
            None => seen.push((e, 1)),
        }
    }
    seen.into_iter()
        .map(|(e, n)| {
            if n > 1 {
                format!("{} — {} (×{})", e.label, e.note, n)
            } else {
                format!("{} — {}", e.label, e.note)
            }
        })
        .collect()
}

fn index_of(head: &str, prefix: &str, max_digits: usize) -> Option<usize> {
    let d = head.strip_prefix(prefix)?;
    if d.is_empty() || d.len() > max_digits || !d.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    d.parse().ok()
}

const OSC_NAMES: [&str; 5] = ["OSC A", "OSC B", "OSC C", "NOISE", "SUB"];
const MIX_NAMES: [&str; 7] = ["OSC A", "OSC B", "OSC C", "NOISE", "SUB", "FILTER 1", "FILTER 2"];

fn module_label(head: &str) -> String {
    let many = usize::MAX;
    if let Some(n) = index_of(head, "Oscillator", 1) {
        return OSC_NAMES.get(n).map_or(head.into(), |s| (*s).into());
    }
    if let Some(n) = index_of(head, "VoiceFilter", 1) {
        return format!("FILTER {}", n + 1);
    }
    if let Some(n) = index_of(head, "Env", 1) {
        return format!("ENV {}", n + 1);
    }
    if let Some(n) = index_of(head, "LFO", many) {
        return format!("LFO {}", n + 1);
    }
    if let Some(n) = index_of(head, "ModSlot", many) {
        return format!("MATRIX {}", n + 1);
    }
    if let Some(n) = index_of(head, "Macro", 1) {
        return format!("MACRO {}", n + 1);
    }
    if let Some(n) = index_of(head, "RoutingSlot", 1) {
        return format!("MIX {}", MIX_NAMES.get(n).copied().unwrap_or(head));
    }
    if head == "Global0" {
        return "GLOBAL".into();
    }
    if let Some(n) = index_of(head, "FXRack", 1) {
        return ["FX MAIN", "FX BUS 1", "FX BUS 2"]
            .get(n)
            .copied()
            .unwrap_or("FX")
            .into();
    }
    head.into()
}

fn is_container(p: &str) -> bool {
    p == "plainParams"
        || ["WTOsc", "NoiseOsc", "SubOsc"]
            .iter()
            .any(|pre| index_of(p, pre, 1).is_some())
}

/// "Oscillator0.WTOsc0.kParamWarp" -> "OSC A · Warp".
pub fn label_for(path: &str) -> String {
    let mut parts = path.split('.');
    let mut out = module_label(parts.next().unwrap_or(""));
    for p in parts.filter(|p| !is_container(p)) {
        let p = p.strip_prefix("kParam").unwrap_or(p);
        out.push_str(" · ");
        out.push_str(p.strip_prefix("FX").unwrap_or(p));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::ToString;
    use alloc::vec;

    #[test]
    fn labels_follow_the_module_names() {
        assert_eq!(label_for("Oscillator1.WTOsc1.kParamWarp"), "OSC B · Warp");
        assert_eq!(label_for("Oscillator3.NoiseOsc3.noiseSample"), "NOISE · noiseSample");
        assert_eq!(label_for("LFO12.kParamRate"), "LFO 13 · Rate");
        assert_eq!(
            label_for("RoutingSlot5.kParamRoutingDest"),
            "MIX FILTER 1 · RoutingDest"
        );
        assert_eq!(label_for("FXRack1.FXDelay.kParamWet"), "FX BUS 1 · Delay · Wet");
        assert_eq!(label_for("FXRack0.FX"), "FX MAIN · ");
        assert_eq!(label_for("Arp0.kParamEnabled"), "Arp0 · Enabled");
        assert_eq!(label_for("Oscillator7"), "Oscillator7");
    }

    #[test]
    fn groups_repeated_entries() {
        let e = |l: &str, n: &str| Entry {
            label: l.to_string(),
            note: n.to_string(),
        };
        let lines = group(&[e("A", "x"), e("B", "y"), e("A", "x"), e("A", "x")]);
        assert_eq!(lines, vec!["A — x (×3)".to_string(), "B — y".to_string()]);
    }
}
