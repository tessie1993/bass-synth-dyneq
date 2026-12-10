//! Making a modulation link from either end, so neither end has to be on screen: a control dropped on a macro,
//! a source armed and then a control tapped, or a control armed and then a source tapped. The row itself is made
//! the way a drop makes it (`mod_assign`: 50 % or the limited drop depth, bipolar on centred controls, an existing
//! pair kept as it is).

use crate::matrix::MatrixError;
use crate::modulation::{is_mod_dest, ModSource, SourceKind, NUM_MACROS, NUM_MOD_SOURCES};
use crate::param_ids::param::MACRO_1;
use crate::BassSynthEngine;

/// What a link request did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    /// A new row in this slot.
    Made(usize),
    /// The pair already had this row; nothing changed.
    Kept(usize),
}

impl Link {
    pub fn slot(self) -> usize {
        match self {
            Self::Made(s) | Self::Kept(s) => s,
        }
    }

    /// Result code for the page: the slot + 1 for a new row, 0 for a kept one.
    pub fn code(self) -> i32 {
        match self {
            Self::Made(s) => s as i32 + 1,
            Self::Kept(_) => 0,
        }
    }
}

/// Source of macro `m` (0-based).
pub fn macro_source(m: usize) -> Option<ModSource> {
    if m >= NUM_MACROS {
        return None;
    }
    (1..NUM_MOD_SOURCES)
        .map(|s| ModSource::from_u8(s as u8))
        .find(|s| s.kind() == SourceKind::Macro(m))
}

/// The control of macro `m`.
pub fn macro_param(m: usize) -> u32 {
    MACRO_1 + m as u32
}

/// Whether `src` may drive `dest`: a real source, a modulatable control, and never a macro's own knob.
pub fn can_link(src: ModSource, dest: u32) -> bool {
    if src == ModSource::None || !is_mod_dest(dest) {
        return false;
    }
    !matches!(src.kind(), SourceKind::Macro(m) if macro_param(m) == dest)
}

/// The end of a link waiting for its other end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Armed {
    Source(ModSource),
    Control(u32),
}

/// What was tapped while an end is armed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tapped {
    Source(ModSource),
    Control(u32),
}

/// What a tap does while armed. The armed end stays armed after a link, so one source can be tapped onto many
/// controls (or one control given many sources) until the user is done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArmTap {
    /// Nothing: not armed, or the tap cannot take part in a link. A control's value is never changed by it.
    Ignore,
    /// Link this pair.
    Link(ModSource, u32),
    /// The tap is the same kind of end as the armed one: it becomes the armed end.
    Rearm,
}

pub fn arm_tap(armed: Option<Armed>, tap: Tapped) -> ArmTap {
    match (armed, tap) {
        (None, _) => ArmTap::Ignore,
        (Some(Armed::Source(s)), Tapped::Control(d)) | (Some(Armed::Control(d)), Tapped::Source(s)) => {
            if can_link(s, d) {
                ArmTap::Link(s, d)
            } else {
                ArmTap::Ignore
            }
        }
        (Some(Armed::Source(_)), Tapped::Source(t)) if t != ModSource::None => ArmTap::Rearm,
        (Some(Armed::Control(_)), Tapped::Control(c)) if is_mod_dest(c) => ArmTap::Rearm,
        _ => ArmTap::Ignore,
    }
}

impl BassSynthEngine {
    /// Links `src` to `dest` as a drop does; an existing pair is kept unchanged.
    pub fn mod_link(&mut self, src: ModSource, dest: u32) -> Result<Link, MatrixError> {
        if src != ModSource::None && is_mod_dest(dest) && !can_link(src, dest) {
            return Err(MatrixError::BadDest);
        }
        let had = self.mod_find(src, dest);
        let s = self.mod_assign(src, dest)?;
        Ok(if had.is_some() { Link::Kept(s) } else { Link::Made(s) })
    }

    /// Control `dest` dropped on macro `m`: the macro now drives it.
    pub fn mod_macro_drop(&mut self, m: usize, dest: u32) -> Result<(ModSource, Link), MatrixError> {
        let src = macro_source(m).ok_or(MatrixError::BadSource)?;
        Ok((src, self.mod_link(src, dest)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matrix::DEFAULT_DEPTH;

    const RES: u32 = 118;
    const PAN: u32 = 117;

    fn eng() -> BassSynthEngine {
        let mut e = BassSynthEngine::new(48_000.0);
        e.init_patch();
        e.mod_dest_remove(RES);
        e.mod_dest_remove(PAN);
        e
    }

    #[test]
    fn every_macro_has_its_own_source_and_knob() {
        let srcs: Vec<ModSource> = (0..NUM_MACROS).filter_map(macro_source).collect();
        assert_eq!(srcs.len(), NUM_MACROS);
        for (m, s) in srcs.iter().enumerate() {
            assert_eq!(s.kind(), SourceKind::Macro(m));
            assert!(is_mod_dest(macro_param(m)), "macro {m}");
        }
        assert_eq!(macro_source(NUM_MACROS), None);
        assert_eq!(macro_source(0), Some(ModSource::Macro1));
        assert_eq!(macro_source(7), Some(ModSource::Macro8));
    }

    #[test]
    fn a_control_dropped_on_a_macro_gets_a_new_row_at_the_drop_depth() {
        let mut e = eng();
        let (src, link) = e.mod_macro_drop(2, RES).unwrap();
        assert_eq!(src, macro_source(2).unwrap());
        let Link::Made(s) = link else { panic!("{link:?}") };
        assert_eq!(e.params.mod_slots[s].source, src);
        assert_eq!(e.params.mod_slots[s].dest, RES);
        assert_eq!(e.params.mod_slots[s].amount, DEFAULT_DEPTH);
        assert!(!e.params.mod_slots[s].bipolar, "resonance is not centred: unipolar");
        assert_eq!(link.code(), s as i32 + 1);
    }

    #[test]
    fn a_centred_control_dropped_on_a_macro_is_bipolar() {
        let mut e = eng();
        let (_, link) = e.mod_macro_drop(0, PAN).unwrap();
        assert!(e.params.mod_slots[link.slot()].bipolar);
    }

    #[test]
    fn dropping_the_same_pair_again_keeps_the_row_and_its_depth() {
        let mut e = eng();
        let (_, first) = e.mod_macro_drop(1, RES).unwrap();
        e.params.mod_slots[first.slot()].amount = -0.3;
        let (_, again) = e.mod_macro_drop(1, RES).unwrap();
        assert_eq!(again, Link::Kept(first.slot()));
        assert_eq!(again.code(), 0);
        assert_eq!(e.params.mod_slots[first.slot()].amount, -0.3);
    }

    #[test]
    fn a_macro_cannot_drive_its_own_knob_but_can_drive_another_macro() {
        let mut e = eng();
        assert_eq!(e.mod_macro_drop(3, macro_param(3)), Err(MatrixError::BadDest));
        e.mod_dest_remove(macro_param(4));
        assert!(matches!(e.mod_macro_drop(3, macro_param(4)), Ok((_, Link::Made(_)))));
    }

    #[test]
    fn a_drop_on_a_missing_macro_or_a_plain_control_is_refused() {
        let mut e = eng();
        assert_eq!(e.mod_macro_drop(NUM_MACROS, RES), Err(MatrixError::BadSource));
        assert_eq!(e.mod_macro_drop(0, 801), Err(MatrixError::BadDest));
    }

    #[test]
    fn a_locked_matrix_refuses_the_drop() {
        let mut e = eng();
        e.set_mod_locked(true);
        assert_eq!(e.mod_macro_drop(0, RES), Err(MatrixError::Locked));
    }

    #[test]
    fn an_armed_source_links_every_control_it_is_tapped_onto() {
        let lfo = ModSource::Lfo1;
        let armed = Some(Armed::Source(lfo));
        assert_eq!(arm_tap(armed, Tapped::Control(RES)), ArmTap::Link(lfo, RES));
        assert_eq!(arm_tap(armed, Tapped::Control(PAN)), ArmTap::Link(lfo, PAN));
        assert_eq!(
            arm_tap(armed, Tapped::Control(801)),
            ArmTap::Ignore,
            "not a destination"
        );
        assert_eq!(arm_tap(armed, Tapped::Source(ModSource::Env2)), ArmTap::Rearm);
    }

    #[test]
    fn an_armed_control_links_every_source_tapped() {
        let armed = Some(Armed::Control(RES));
        assert_eq!(
            arm_tap(armed, Tapped::Source(ModSource::Env2)),
            ArmTap::Link(ModSource::Env2, RES)
        );
        assert_eq!(arm_tap(armed, Tapped::Source(ModSource::None)), ArmTap::Ignore);
        assert_eq!(arm_tap(armed, Tapped::Control(PAN)), ArmTap::Rearm);
        assert_eq!(arm_tap(armed, Tapped::Control(801)), ArmTap::Ignore);
    }

    #[test]
    fn nothing_links_while_nothing_is_armed() {
        assert_eq!(arm_tap(None, Tapped::Control(RES)), ArmTap::Ignore);
        assert_eq!(arm_tap(None, Tapped::Source(ModSource::Lfo1)), ArmTap::Ignore);
    }

    #[test]
    fn an_armed_macro_skips_its_own_knob() {
        let m = macro_source(5).unwrap();
        assert_eq!(
            arm_tap(Some(Armed::Source(m)), Tapped::Control(macro_param(5))),
            ArmTap::Ignore
        );
        assert_eq!(
            arm_tap(Some(Armed::Control(macro_param(5))), Tapped::Source(m)),
            ArmTap::Ignore
        );
    }

    #[test]
    fn linking_reports_a_new_row_once_and_then_keeps_it() {
        let mut e = eng();
        let a = e.mod_link(ModSource::Lfo1, RES).unwrap();
        assert!(matches!(a, Link::Made(_)));
        assert_eq!(e.mod_link(ModSource::Lfo1, RES), Ok(Link::Kept(a.slot())));
        assert_eq!(e.mod_link(ModSource::None, RES), Err(MatrixError::BadSource));
    }
}
