//! The wavetable editor's table as the sound keeps it: the editor's save as text (`WtEdit::save_text`), held by
//! the engine so patches carry it (line `WTE=`) and undo steps restore it. The page's editor builds the played
//! table from it; `wt_doc_gen` counts the changes that did not come from the page, so it knows when to load it
//! back. A patch without the line leaves the table as it was, as patches before it did.

use crate::osc_view::{doc_floats, doc_keys};
use crate::BassSynthEngine;
use std::sync::Arc;

/// Patch line key.
pub const LINE_KEY: &str = "WTE";

/// The doc and the key flags of its frames.
#[derive(Clone, Debug, Default)]
pub struct WtDoc {
    pub text: Option<Arc<str>>,
    pub keys: Vec<bool>,
    pub gen: u32,
}

impl BassSynthEngine {
    /// Takes `text` as the editor's table; false (nothing changed) when it is not one.
    pub fn set_wt_doc(&mut self, text: &str) -> bool {
        let Some(keys) = doc_floats(text).and_then(|v| doc_keys(&v)) else {
            return false;
        };
        self.wt_doc.text = Some(Arc::from(text.trim()));
        self.wt_doc.keys = keys;
        self.wt_doc.gen = self.wt_doc.gen.wrapping_add(1);
        // The user slot is the editor's from now on, not an asset a patch names by hash
        self.assets.clear(&crate::asset_ref::wavetable_slot(0));
        true
    }

    pub fn wt_doc(&self) -> Option<&Arc<str>> {
        self.wt_doc.text.as_ref()
    }

    pub(crate) fn restore_wt_doc(&mut self, text: &Arc<str>) {
        if self
            .wt_doc
            .text
            .as_ref()
            .is_some_and(|t| Arc::ptr_eq(t, text) || **t == **text)
        {
            return;
        }
        if self.set_wt_doc(text) {
            self.wt_doc.text = Some(text.clone());
        }
    }

    /// Key flags of the editor's frames (empty without a doc).
    pub fn wt_doc_keys(&self) -> &[bool] {
        &self.wt_doc.keys
    }

    /// The patch line, when an oscillator in Wavetable mode plays the editor's table.
    pub(crate) fn wt_doc_line(&self) -> Option<String> {
        let text = self.wt_doc.text.as_ref()?;
        let user = crate::wavetable::NUM_WT_BANKS;
        self.params
            .osc_params
            .iter()
            .any(|o| o.mode == crate::osc::OscMode::Wavetable && o.bank == user)
            .then(|| format!("{LINE_KEY}={text}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::ParamHistory;
    use crate::osc_view::{wt_draw_frames_keyed, WtEdit, WteOp, WTE_CYCLE};
    use crate::wavetable::{SizedTable, WavetableLibrary, NUM_WT_BANKS, SIZED_OK, WT_MORPH_NONE};

    fn edited(frames: usize) -> WtEdit {
        let mut d = WtEdit::default();
        d.set_frames(frames);
        d.select(frames / 2);
        d.run(WteOp::KeyFrame);
        d.run(WteOp::FillOrgan);
        d
    }

    #[test]
    fn an_edit_reaches_the_played_table_at_its_frame_count() {
        let mut d = edited(40);
        let mut pcm = vec![0.0; 40 * WTE_CYCLE];
        assert_eq!(d.table(&mut pcm), 40);
        let t = SizedTable::build(&pcm, 40, WTE_CYCLE, WT_MORPH_NONE).unwrap();
        let mut e = BassSynthEngine::new(48_000.0);
        e.wt_lib = WavetableLibrary::new();
        assert_eq!(e.wt_lib.set_user_sized(0, &t), SIZED_OK);
        assert_eq!(e.wavetable_frames(NUM_WT_BANKS), 40);
        // Each played frame has the shape of the edited one (one gain for the table)
        let mut got = vec![0.0; WTE_CYCLE];
        for f in [0, 19, 20, 39] {
            e.get_wavetable_preview(NUM_WT_BANKS, f, &mut got);
            let want = &pcm[f * WTE_CYCLE..(f + 1) * WTE_CYCLE];
            let dot: f32 = got.iter().zip(want).map(|(a, b)| a * b).sum();
            let (na, nb) = (
                got.iter().map(|a| a * a).sum::<f32>(),
                want.iter().map(|b| b * b).sum::<f32>(),
            );
            assert!(dot / (na * nb).sqrt() > 0.999, "frame {f}");
        }
    }

    #[test]
    fn the_patch_carries_the_editors_table_while_an_oscillator_plays_it() {
        let d = edited(24);
        let mut a = BassSynthEngine::new(48_000.0);
        assert!(!a.set_wt_doc("nope"));
        assert!(a.set_wt_doc(&d.save_text()));
        assert_eq!(a.wt_doc_keys().len(), 24);
        assert!(!a.export_patch().contains("\nWTE="), "no oscillator plays it");
        a.set_param(101, 0.0);
        a.set_param(102, NUM_WT_BANKS as f32);
        let text = a.export_patch();
        assert!(text.contains(&format!("\nWTE={}\n", d.save_text())));
        let mut b = BassSynthEngine::new(48_000.0);
        let gen = b.wt_doc.gen;
        assert!(b.import_patch(&text));
        assert_eq!(b.wt_doc().map(|t| t.to_string()), Some(d.save_text()));
        assert_ne!(b.wt_doc.gen, gen, "the page learns the table changed");
        assert_eq!(b.export_patch(), text);
        // A patch without the line leaves the table
        let gen = b.wt_doc.gen;
        assert!(b.import_patch("BSP8\n0=0.5\n"));
        assert_eq!(b.wt_doc.gen, gen);
        assert!(b.wt_doc().is_some());
    }

    #[test]
    fn undo_and_redo_bring_the_editors_table_back() {
        let (one, two) = (edited(8).save_text(), edited(30).save_text());
        let mut e = BassSynthEngine::new(48_000.0);
        let mut h = ParamHistory::default();
        assert!(e.set_wt_doc(&one));
        h.set_clean(&e);
        h.push(&e);
        assert!(e.set_wt_doc(&two));
        assert!(h.is_dirty(&e), "an edited table is an edited sound");
        let gen = e.wt_doc.gen;
        assert!(h.undo(&mut e));
        assert_eq!(e.wt_doc().unwrap().as_ref(), one.as_str());
        assert_ne!(e.wt_doc.gen, gen);
        assert!(!h.is_dirty(&e));
        assert!(h.redo(&mut e));
        assert_eq!(e.wt_doc().unwrap().as_ref(), two.as_str());
        // A mark around a press that changed only the table makes a step
        h.mark(&e);
        assert!(e.set_wt_doc(&one));
        assert!(h.push_mark_if_changed(&e));
    }

    #[test]
    fn the_3d_view_marks_the_editors_key_frames() {
        let keys: Vec<bool> = (0..40).map(|f| f == 0 || f == 20 || f == 39).collect();
        let (cur, list) = wt_draw_frames_keyed(40, &keys, 0.5);
        assert_eq!(cur, 20);
        let own: Vec<usize> = list.iter().filter(|x| x.1).map(|x| x.0).collect();
        assert_eq!(own, [0, 20, 39]);
        assert!(list.iter().any(|x| !x.1), "made frames draw grey");
    }
}
