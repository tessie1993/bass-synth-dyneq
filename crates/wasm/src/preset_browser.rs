//! The preset browser (`bass_synth_formats::preset_browser`) in the page's own wasm instance: the shell forwards
//! clicks, keys and typed text, stores the texts it is handed and draws the `pb_view` JSON.

use crate::shell::{jnum, jstr, put_shell};
use bass_synth_formats::preset_browser::Browser;
use std::cell::RefCell;

const MAX_INPUT: usize = 64 << 20;

thread_local! {
    static BROWSER: RefCell<Browser> = RefCell::new(Browser::new());
    static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

fn with<R>(f: impl FnOnce(&mut Browser) -> R) -> R {
    BROWSER.with(|b| f(&mut b.borrow_mut()))
}

fn input(len: usize) -> String {
    INPUT.with(|i| {
        let i = i.borrow();
        String::from_utf8_lossy(&i[..len.min(i.len())]).into_owned()
    })
}

/// Where the page writes `len` bytes of text for the next call that reads its input (null when too long).
#[no_mangle]
pub extern "C" fn pb_input(len: usize) -> *mut u8 {
    if len > MAX_INPUT {
        return core::ptr::null_mut();
    }
    INPUT.with(|i| {
        let mut i = i.borrow_mut();
        i.clear();
        i.resize(len.max(1), 0);
        i.as_mut_ptr()
    })
}

/// The stored user preset list text (`len` input bytes).
#[no_mangle]
pub extern "C" fn pb_set_user(len: usize) {
    let text = input(len);
    with(|b| b.set_user(&text));
}

/// The user list as stored text into the shell text buffer, after an edit that returned `EDIT_LIST` or
/// `EDIT_RENAMED`; returns the byte length.
#[no_mangle]
pub extern "C" fn pb_user_text() -> usize {
    put_shell(with(|b| b.user_text()))
}

/// The browser state the page kept (`len` input bytes).
#[no_mangle]
pub extern "C" fn pb_set_state(len: usize) {
    let text = input(len);
    with(|b| b.set_state(&text));
}

/// The browser state to keep into the shell text buffer, after an edit that returned `EDIT_STATE`.
#[no_mangle]
pub extern "C" fn pb_state_text() -> usize {
    put_shell(with(|b| b.state_text()))
}

/// The loaded preset: `KIND_*`, factory `index`, user name in `len` input bytes.
#[no_mangle]
pub extern "C" fn pb_set_current(kind: u32, index: u32, len: usize) {
    let name = input(len);
    with(|b| b.set_current(kind, index as usize, &name));
}

/// Name of the loaded preset into the shell text buffer (empty for none); returns the byte length.
#[no_mangle]
pub extern "C" fn pb_current_name() -> usize {
    put_shell(with(|b| b.current_name().unwrap_or("").to_string()))
}

/// Search text (`len` input bytes).
#[no_mangle]
pub extern "C" fn pb_search(len: usize) {
    let text = input(len);
    with(|b| b.set_search(&text));
}

/// Shows the presets of tree row `row`.
#[no_mangle]
pub extern "C" fn pb_folder(row: u32) {
    with(|b| b.choose_folder(row as usize));
}

/// Folds or unfolds tree row `row`; returns `EDIT_STATE`.
#[no_mangle]
pub extern "C" fn pb_fold(row: u32) -> u32 {
    with(|b| b.fold(row as usize));
    bass_synth_formats::preset_browser::EDIT_STATE
}

#[no_mangle]
pub extern "C" fn pb_tab(tab: u32) {
    with(|b| b.set_tab(tab as usize));
}

/// Chooses or drops chip `i` of the open tab.
#[no_mangle]
pub extern "C" fn pb_chip(i: u32) {
    with(|b| b.toggle_chip(i as usize));
}

#[no_mangle]
pub extern "C" fn pb_chips_clear() {
    with(Browser::clear_chips);
}

/// Rating filter from its menu position.
#[no_mangle]
pub extern "C" fn pb_rating_filter(menu: u32) {
    with(|b| b.set_rating_filter(menu as usize));
}

/// Sorts by column `col` (again: the other way round); returns an EDIT code.
#[no_mangle]
pub extern "C" fn pb_sort(col: u32) -> u32 {
    with(|b| b.sort_by(col as usize))
}

/// A click on list row `row` with FLAG bits; returns an ACTION code.
#[no_mangle]
pub extern "C" fn pb_click(row: u32, flags: u32) -> u32 {
    with(|b| b.click(row as usize, flags))
}

/// The play button of list row `row`; returns an ACTION code.
#[no_mangle]
pub extern "C" fn pb_preview(row: u32) -> u32 {
    with(|b| b.preview_row(row as usize))
}

#[no_mangle]
pub extern "C" fn pb_preview_ended() {
    with(Browser::preview_ended);
}

/// The key whose DOM name is the `len` input bytes, with FLAG bits; returns an ACTION code.
#[no_mangle]
pub extern "C" fn pb_key(flags: u32, len: usize) -> u32 {
    let key = input(len);
    with(|b| b.key(&key, flags))
}

/// Previous (`dir` -1) or next (+1) preset of the list from the loaded one; returns an ACTION code.
#[no_mangle]
pub extern "C" fn pb_step(dir: i32) -> u32 {
    with(|b| b.step(dir.signum()))
}

/// A random preset of the list from `seed`; returns an ACTION code.
#[no_mangle]
pub extern "C" fn pb_random(seed: f64) -> u32 {
    with(|b| b.random(seed))
}

/// The preset the last action loads as JSON `{ kind, index, name }` (kind NONE when there is none) into the shell
/// text buffer; returns the byte length.
#[no_mangle]
pub extern "C" fn pb_target() -> usize {
    let mut o = String::from("{\"kind\":");
    with(|b| match b.target() {
        Some((kind, index, name)) => {
            jnum(&mut o, kind as f64);
            o.push_str(",\"index\":");
            jnum(&mut o, index as f64);
            o.push_str(",\"name\":");
            jstr(&mut o, name);
        }
        None => o.push_str("0,\"index\":0,\"name\":\"\""),
    });
    o.push('}');
    put_shell(o)
}

/// The preview clip as JSON `{ notes, velocity, seconds, ms }` into the shell text buffer.
#[no_mangle]
pub extern "C" fn pb_preview_clip() -> usize {
    let (notes, vel, secs) = with(|b| b.preview_clip());
    let mut o = String::from("{\"notes\":[");
    for (i, n) in notes.iter().enumerate() {
        if i > 0 {
            o.push(',');
        }
        jnum(&mut o, *n as f64);
    }
    o.push_str("],\"velocity\":");
    jnum(&mut o, vel);
    o.push_str(",\"seconds\":");
    jnum(&mut o, secs);
    o.push_str(",\"ms\":");
    jnum(&mut o, (secs * 1000.0).round());
    o.push('}');
    put_shell(o)
}

/// Names of the selected user presets as a JSON list into the shell text buffer.
#[no_mangle]
pub extern "C" fn pb_deletable() -> usize {
    let names = with(|b| b.deletable());
    let mut o = String::from("[");
    for (i, n) in names.iter().enumerate() {
        if i > 0 {
            o.push(',');
        }
        jstr(&mut o, n);
    }
    o.push(']');
    put_shell(o)
}

/// Auto-play previews on or off; returns `EDIT_STATE`.
#[no_mangle]
pub extern "C" fn pb_auto(on: u32) -> u32 {
    with(|b| b.set_auto(on != 0))
}

/// Fallback clip `clip` of the previews; returns `EDIT_STATE`.
#[no_mangle]
pub extern "C" fn pb_clip(clip: u32) -> u32 {
    with(|b| b.set_clip(clip as usize))
}

/// List row `row` rated `stars`; returns an EDIT code.
#[no_mangle]
pub extern "C" fn pb_rate(row: u32, stars: u32) -> u32 {
    with(|b| b.rate(row as usize, stars.min(5) as u8))
}

/// Info panel field `field` set to the `len` input bytes; returns an EDIT code.
#[no_mangle]
pub extern "C" fn pb_edit(field: u32, len: usize) -> u32 {
    let text = input(len);
    with(|b| b.edit(field as usize, &text))
}

/// The last rename as JSON `[old, new]` into the shell text buffer.
#[no_mangle]
pub extern "C" fn pb_renamed() -> usize {
    let mut o = String::from("[");
    with(|b| {
        if let Some((from, to)) = b.renamed() {
            jstr(&mut o, from);
            o.push(',');
            jstr(&mut o, to);
        }
    });
    o.push(']');
    put_shell(o)
}

/// Adds the tag in `len` input bytes to the user preset in the info panel; returns an EDIT code.
#[no_mangle]
pub extern "C" fn pb_tag_add(len: usize) -> u32 {
    let tag = input(len);
    with(|b| b.add_tag(&tag))
}

/// Removes tag `i` of the user preset in the info panel; returns an EDIT code.
#[no_mangle]
pub extern "C" fn pb_tag_remove(i: u32) -> u32 {
    with(|b| b.remove_tag(i as usize))
}

/// The browser view as JSON into the shell text buffer, dates `tz` minutes behind UTC; returns the byte length.
#[no_mangle]
pub extern "C" fn pb_view(tz: f64) -> usize {
    put_shell(with(|b| b.view(tz)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::shell_text_ptr;
    use bass_synth_formats::preset_browser::{
        ACTION_DELETE, ACTION_LOAD, ACTION_NONE, EDIT_LIST, KIND_INIT, KIND_USER,
    };

    fn put(s: &str) -> usize {
        let p = pb_input(s.len());
        unsafe { core::slice::from_raw_parts_mut(p, s.len()).copy_from_slice(s.as_bytes()) };
        s.len()
    }

    fn text(n: usize) -> String {
        unsafe { String::from_utf8_lossy(core::slice::from_raw_parts(shell_text_ptr(), n)).into_owned() }
    }

    #[test]
    fn the_browser_goes_through_the_exports() {
        pb_set_user(put(r#"[{"name":"Acid","patch":"p","category":"Bass","rating":3}]"#));
        pb_set_state(put("{}"));
        let v = text(pb_view(0.0));
        let head = format!(
            "{{\"search\":\"\",\"tree\":[{{\"label\":\"Local\",\"depth\":0,\"count\":{},",
            2 + bass_synth_dsp::presets::NUM_PRESETS
        );
        assert!(v.starts_with(&head), "{v}");
        assert!(v.contains(
            "\"rows\":[{\"name\":\"Acid\",\"location\":\"User\",\"category\":\"Bass\",\"date\":\"\",\"rating\":3,"
        ));
        assert_eq!(pb_click(0, 0), ACTION_LOAD);
        assert_eq!(
            text(pb_target()),
            format!("{{\"kind\":{KIND_USER},\"index\":0,\"name\":\"Acid\"}}")
        );
        assert_eq!(pb_edit(1, put("Me")), EDIT_LIST);
        assert!(text(pb_user_text()).contains("\"author\":\"Me\""));
        pb_set_current(KIND_INIT, 0, 0);
        assert_eq!(text(pb_current_name()), "Init");
        assert_eq!(
            text(pb_preview_clip()),
            "{\"notes\":[48,51,55,58],\"velocity\":0.85,\"seconds\":2.5,\"ms\":2500}"
        );
        pb_search(put("zzz"));
        assert!(text(pb_view(0.0)).contains("\"rows\":[],\"status\":\"No preset matches\""));
        pb_search(put(""));
        assert_eq!(
            pb_key(0, put("Delete")),
            ACTION_NONE,
            "Init is selected once it is the loaded preset"
        );
        assert_eq!(pb_click(0, 0), ACTION_LOAD);
        assert_eq!(pb_key(0, put("Delete")), ACTION_DELETE);
        assert_eq!(text(pb_deletable()), "[\"Acid\"]");
        assert_eq!(text(pb_renamed()), "[]");
        assert!(text(pb_state_text()).starts_with("{\"sort\":0,"));
        assert!(pb_input(MAX_INPUT + 1).is_null());
    }
}
