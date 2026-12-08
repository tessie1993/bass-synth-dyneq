//! Mixer source routing kept consistent with the filter balance knob: its ends are the plain Filter 1 / Filter 2
//! routes, anything between is "both filters". Channels 0..4 are SUB, OSC A, OSC B, OSC C, NOISE.

use crate::mixer::{MIX_PARAM_BASE, NUM_MIX_SOURCES};
use crate::BassSynthEngine;

pub const ROUTE_F1: f32 = 0.0;
pub const ROUTE_F2: f32 = 1.0;
pub const ROUTE_BOTH: f32 = 2.0;
pub const ROUTE_MAIN: f32 = 3.0;
const BAL_END: f32 = 0.001;

fn route_id(c: usize) -> u32 {
    [2404, 119, 139, 159, 175][c]
}

fn balance_id(c: usize) -> u32 {
    MIX_PARAM_BASE + c as u32
}

fn route_for_balance(b: f32) -> f32 {
    if b < BAL_END {
        ROUTE_F1
    } else if b > 1.0 - BAL_END {
        ROUTE_F2
    } else {
        ROUTE_BOTH
    }
}

impl BassSynthEngine {
    fn mix_route(&self, c: usize) -> f32 {
        self.get_param(route_id(c)).round()
    }

    /// Which filters channel `c` feeds: (filter 1, filter 2).
    pub fn mix_filter_split(&self, c: usize) -> (bool, bool) {
        if c >= NUM_MIX_SOURCES {
            return (false, false);
        }
        let b = self.get_param(balance_id(c));
        match self.mix_route(c) {
            r if r == ROUTE_F1 => (true, false),
            r if r == ROUTE_F2 => (false, true),
            r if r == ROUTE_BOTH => (b < 1.0 - BAL_END, b > BAL_END),
            _ => (false, false),
        }
    }

    /// Filter panel IN switches: feed filter 1, filter 2, both or (neither) Main.
    pub fn mix_set_filter_split(&mut self, c: usize, f1: bool, f2: bool) {
        if c >= NUM_MIX_SOURCES {
            return;
        }
        let (bal, route) = (balance_id(c), route_id(c));
        match (f1, f2) {
            (true, true) => {
                let b = self.get_param(bal);
                if !(BAL_END..=1.0 - BAL_END).contains(&b) {
                    self.set_param(bal, 0.5);
                }
                self.set_param(route, ROUTE_BOTH);
            }
            (true, false) => {
                self.set_param(bal, 0.0);
                self.set_param(route, ROUTE_F1);
            }
            (false, true) => {
                self.set_param(bal, 1.0);
                self.set_param(route, ROUTE_F2);
            }
            (false, false) => self.set_param(route, ROUTE_MAIN),
        }
    }

    /// Mix strip output select: 0 FILTER (which ones follows the balance knob), 1 MAIN, 2 DIRECT, 3 NONE.
    pub fn mix_set_output(&mut self, c: usize, kind: u32) {
        if c >= NUM_MIX_SOURCES || kind > 3 {
            return;
        }
        let r = if kind == 0 {
            route_for_balance(self.get_param(balance_id(c)))
        } else {
            ROUTE_BOTH + kind as f32
        };
        self.set_param(route_id(c), r);
    }

    /// The balance knob moved: at an end the route becomes that filter alone, between the ends both filters.
    pub fn mix_balance_moved(&mut self, c: usize) {
        if c >= NUM_MIX_SOURCES || self.mix_route(c) > ROUTE_BOTH {
            return;
        }
        let want = route_for_balance(self.get_param(balance_id(c)));
        if want != self.mix_route(c) {
            self.set_param(route_id(c), want);
        }
    }

    /// The route changed: plain Filter 1 / 2 routes put the balance at that end; "both" leaves an end only while
    /// a patch is loading (older patches store it that way).
    pub fn mix_route_moved(&mut self, c: usize, loading: bool) {
        if c >= NUM_MIX_SOURCES {
            return;
        }
        let bal = balance_id(c);
        let b = self.get_param(bal);
        let r = self.mix_route(c);
        if r == ROUTE_F1 && b > BAL_END {
            self.set_param(bal, 0.0);
        } else if r == ROUTE_F2 && b < 1.0 - BAL_END {
            self.set_param(bal, 1.0);
        } else if r == ROUTE_BOTH && !(BAL_END..=1.0 - BAL_END).contains(&b) && !loading {
            self.set_param(bal, 0.5);
        }
    }

    /// Every balance knob where its route puts it, as a loading patch would: a loaded sound needs no repair later.
    pub(crate) fn mix_routes_settle(&mut self) {
        for c in 0..NUM_MIX_SOURCES {
            self.mix_route_moved(c, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::BassSynthEngine;

    fn eng() -> BassSynthEngine {
        let mut e = BassSynthEngine::new(48_000.0);
        e.init_patch();
        e
    }

    #[test]
    fn split_switches_set_route_and_balance_together() {
        let mut e = eng();
        e.mix_set_filter_split(1, true, true);
        assert_eq!((e.get_param(119), e.get_param(2301)), (2.0, 0.5));
        assert_eq!(e.mix_filter_split(1), (true, true));
        e.mix_set_filter_split(1, false, true);
        assert_eq!((e.get_param(119), e.get_param(2301)), (1.0, 1.0));
        e.mix_set_filter_split(1, true, false);
        assert_eq!((e.get_param(119), e.get_param(2301)), (0.0, 0.0));
        e.mix_set_filter_split(1, false, false);
        assert_eq!(e.get_param(119), 3.0);
        assert_eq!(e.mix_filter_split(1), (false, false));
    }

    #[test]
    fn balance_ends_are_the_single_filter_routes() {
        let mut e = eng();
        e.mix_set_filter_split(4, true, true);
        e.set_param(2304, 1.0);
        e.mix_balance_moved(4);
        assert_eq!(e.get_param(175), 1.0);
        e.set_param(2304, 0.3);
        e.mix_balance_moved(4);
        assert_eq!(e.get_param(175), 2.0);
        e.mix_set_output(4, 2);
        e.set_param(2304, 0.0);
        e.mix_balance_moved(4);
        assert_eq!(e.get_param(175), 4.0, "a Direct route ignores the balance knob");
    }

    #[test]
    fn route_changes_move_the_balance_except_while_loading() {
        let mut e = eng();
        e.set_param(2302, 0.5);
        e.set_param(139, 1.0);
        e.mix_route_moved(2, false);
        assert_eq!(e.get_param(2302), 1.0);
        e.set_param(139, 2.0);
        e.mix_route_moved(2, true);
        assert_eq!(e.get_param(2302), 1.0, "a loading patch keeps its stored balance");
        e.mix_route_moved(2, false);
        assert_eq!(e.get_param(2302), 0.5);
        e.set_param(2302, 0.0);
        e.mix_set_output(2, 0);
        assert_eq!(e.get_param(139), 0.0, "FILTER follows the balance knob");
    }
}
