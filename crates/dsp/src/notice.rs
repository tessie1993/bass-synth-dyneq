//! Parameters the engine changed by itself while processing (a clip that ends stops the transport).
//! The host drains the list and reports each one to the UI.

const CAP: usize = 16;

#[derive(Clone, Copy, Debug, Default)]
pub struct ParamNotices {
    ids: [u32; CAP],
    n: usize,
}

impl ParamNotices {
    pub fn push(&mut self, id: u32) {
        if self.n < CAP && !self.ids[..self.n].contains(&id) {
            self.ids[self.n] = id;
            self.n += 1;
        }
    }

    /// The oldest pending parameter id.
    pub fn take(&mut self) -> Option<u32> {
        if self.n == 0 {
            return None;
        }
        let id = self.ids[0];
        self.ids.copy_within(1..self.n, 0);
        self.n -= 1;
        Some(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::MODE_ONE_SHOT;
    use crate::BassSynthEngine;

    const PLAY: u32 = 8;

    fn run(e: &mut BassSynthEngine, blocks: usize) {
        let (mut l, mut r) = (vec![0.0_f32; 256], vec![0.0_f32; 256]);
        for _ in 0..blocks {
            e.process_block(&mut l, &mut r);
        }
    }

    #[test]
    fn notices_come_out_once_in_order() {
        let mut n = ParamNotices::default();
        assert_eq!(n.take(), None);
        n.push(8);
        n.push(1930);
        n.push(8);
        assert_eq!((n.take(), n.take(), n.take()), (Some(8), Some(1930), None));
        for id in 0..20 {
            n.push(id);
        }
        assert_eq!(core::iter::from_fn(|| n.take()).count(), CAP);
    }

    #[test]
    fn one_shot_clip_end_reports_the_cleared_play_flag() {
        let mut e = BassSynthEngine::new(48_000.0);
        e.set_param(1933, MODE_ONE_SHOT as f32);
        e.set_param(1, 240.0);
        e.set_param(PLAY, 1.0);
        run(&mut e, 20);
        assert_eq!(e.get_param(PLAY), 1.0);
        assert_eq!(e.notices.take(), None, "nothing to report while the clip plays");
        run(&mut e, 1000);
        assert_eq!(e.get_param(PLAY), 0.0);
        assert_eq!(e.notices.take(), Some(PLAY));
        assert_eq!(e.notices.take(), None);
        run(&mut e, 50);
        assert_eq!(e.notices.take(), None, "reported once");
    }

    #[test]
    fn switching_the_clip_off_while_playing_reports_the_stop() {
        let mut e = BassSynthEngine::new(48_000.0);
        e.set_param(PLAY, 1.0);
        run(&mut e, 20);
        e.set_param(1929, 0.0);
        run(&mut e, 4);
        assert_eq!(e.get_param(PLAY), 0.0);
        assert_eq!(e.notices.take(), Some(PLAY));
    }

    #[test]
    fn a_stop_from_the_host_is_not_reported_back() {
        let mut e = BassSynthEngine::new(48_000.0);
        e.set_param(PLAY, 1.0);
        run(&mut e, 20);
        e.set_param(PLAY, 0.0);
        run(&mut e, 20);
        assert_eq!(e.notices.take(), None);
        e.set_param(PLAY, 1.0);
        run(&mut e, 200);
        assert_eq!(e.get_param(PLAY), 1.0, "a looping clip keeps the transport on");
        assert_eq!(e.notices.take(), None);
    }
}
