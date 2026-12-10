use super::*;
use alloc::vec;

fn preset(name: &str, category: Option<&str>, tags: &[&str], rating: u8, modified: f64, imported: bool) -> UserPreset {
    UserPreset {
        tags: tags.iter().map(|t| t.to_string()).collect(),
        rating,
        modified,
        imported,
        ..UserPreset::new(name, "BSP8\n", category)
    }
}

fn browser() -> Browser {
    let list = vec![
        preset("Wobble", Some("Bass"), &["Dark", "Wide"], 4, 3_000.0, false),
        preset("air pad", Some("Pad"), &["Soft"], 0, 1_000.0, false),
        preset("Glass Keys", Some("Keys"), &["Bright"], 5, 2_000.0, true),
        preset("Deep Sub", Some("Bass"), &["Dark"], 2, 4_000.0, false),
        preset("Loose", None, &[], 0, 0.0, false),
    ];
    let mut b = Browser::with_factory(&[]);
    b.set_user(&user_presets::write(&list));
    b
}

fn names(b: &Browser) -> Vec<String> {
    b.results.iter().map(|&i| b.entries[i].name.clone()).collect()
}

fn folder_row(b: &Browser, path: &str) -> usize {
    b.folders().iter().position(|f| f.path == path).unwrap()
}

#[test]
fn an_empty_store_lists_init_alone() {
    let b = Browser::with_factory(&[]);
    assert_eq!(names(&b), ["Init"]);
    let v = b.view(0.0);
    assert!(v.contains("\"status\":\"1 preset\""), "{v}");
    let tree = b.folders();
    assert_eq!((tree[0].label.as_str(), tree[0].count), ("Local", 1));
    assert_eq!(tree[1].label, "Factory");
    assert!(tree.iter().any(|f| f.path == "Factory/Bass" && f.count == 0));
    assert!(
        tree.iter().all(|f| f.label != "Imported"),
        "no imported folder without imported presets"
    );
}

#[test]
fn the_tree_files_presets_by_location_and_category() {
    let b = browser();
    let tree = b.folders();
    let count = |p: &str| tree.iter().find(|f| f.path == p).map(|f| f.count);
    assert_eq!(count(""), Some(6));
    assert_eq!(count("Factory"), Some(1));
    assert_eq!(count("User"), Some(4));
    assert_eq!(count("User/Bass"), Some(2));
    assert_eq!(count("Imported"), Some(1));
    assert_eq!(count("Imported/Keys"), Some(1));
    assert_eq!(count("Imported/Bass"), None, "imported folders list only what is there");
    let depth: Vec<usize> = tree.iter().take(3).map(|f| f.depth).collect();
    assert_eq!(depth, [0, 1, 2]);
}

#[test]
fn folders_narrow_the_list_and_fold() {
    let mut b = browser();
    b.choose_folder(folder_row(&b, "User/Bass"));
    assert_eq!(names(&b), ["Deep Sub", "Wobble"]);
    b.choose_folder(folder_row(&b, "Imported"));
    assert_eq!(names(&b), ["Glass Keys"]);
    let user = folder_row(&b, "User");
    let before = b.folders().len();
    b.choose_folder(folder_row(&b, "User/Pad"));
    b.fold(user);
    assert!(b.folders().len() < before);
    assert_eq!(b.node, "User", "folding moves the shown folder up");
    assert_eq!(names(&b).len(), 4);
    b.fold(user);
    assert_eq!(b.folders().len(), before);
    b.fold(folder_row(&b, "User/Pad"));
    assert_eq!(b.folders().len(), before, "a leaf does not fold");
}

#[test]
fn search_matches_every_word_in_name_category_author_and_tags() {
    let mut b = browser();
    b.set_search("dark  BASS");
    assert_eq!(names(&b), ["Deep Sub", "Wobble"]);
    b.set_search("bright");
    assert_eq!(names(&b), ["Glass Keys"]);
    b.choose_folder(folder_row(&b, "User"));
    assert!(names(&b).is_empty(), "the search stays inside the folder");
    assert!(b.view(0.0).contains("\"status\":\"No preset matches\""));
    b.set_search("");
    assert_eq!(names(&b).len(), 4);
}

#[test]
fn chips_filter_by_category_or_all_chosen_tags() {
    let mut b = browser();
    let chips = b.chips();
    let labels: Vec<&str> = chips.iter().map(|c| c.0.as_str()).collect();
    assert_eq!(labels, ["Bass", "Keys", "Pad"]);
    assert_eq!(chips[0].2, 2);
    b.toggle_chip(1);
    assert_eq!(names(&b), ["Glass Keys"]);
    b.toggle_chip(0);
    assert_eq!(names(&b), ["Deep Sub", "Glass Keys", "Wobble"]);
    b.set_tab(1);
    let tags: Vec<String> = b.chips().into_iter().map(|c| c.0).collect();
    assert!(tags.contains(&"Dark".to_string()) && tags.contains(&"Wide".to_string()));
    let dark = tags.iter().position(|t| t == "Dark").unwrap();
    b.toggle_chip(dark);
    assert_eq!(names(&b), ["Deep Sub", "Wobble"]);
    let wide = b.chips().iter().position(|c| c.0 == "Wide").unwrap();
    b.toggle_chip(wide);
    assert_eq!(names(&b), ["Wobble"]);
    b.clear_chips();
    assert_eq!(names(&b).len(), 6);
}

#[test]
fn the_rating_filter_matches_exactly() {
    let mut b = browser();
    b.set_rating_filter(3);
    assert_eq!(names(&b), ["Wobble"], "four stars, not four or more");
    b.set_rating_filter(1);
    assert_eq!(names(&b), ["air pad", "Init", "Loose"]);
    b.set_rating_filter(2);
    assert_eq!(names(&b), ["Glass Keys"]);
    b.set_rating_filter(0);
    assert_eq!(names(&b).len(), 6);
    assert!(b.view(0.0).contains("\"rating\":0,\"info\""));
}

#[test]
fn columns_sort_and_turn_around() {
    let mut b = browser();
    assert_eq!(
        names(&b),
        ["air pad", "Deep Sub", "Glass Keys", "Init", "Loose", "Wobble"]
    );
    b.sort_by(0);
    assert_eq!(names(&b)[0], "Wobble");
    assert_eq!(b.sort_by(COL_DATE), EDIT_STATE);
    assert_eq!(names(&b)[..4], ["Deep Sub", "Wobble", "Glass Keys", "air pad"]);
    b.sort_by(COL_RATING);
    assert_eq!(names(&b)[..3], ["Glass Keys", "Wobble", "Deep Sub"]);
    b.sort_by(COL_RATING);
    assert_eq!(names(&b)[5], "Glass Keys");
    b.sort_by(COL_LOCATION);
    assert_eq!(names(&b)[0], "Init");
    assert_eq!(names(&b)[5], "Glass Keys");
    b.sort_by(COL_CATEGORY);
    assert_eq!(names(&b)[..2], ["Init", "Loose"]);
    assert_eq!(b.sort_by(9), EDIT_NONE);
    assert!(b.view(0.0).contains("{\"label\":\"Category\",\"sort\":1}"));
}

#[test]
fn clicks_load_select_ranges_and_toggle() {
    let mut b = browser();
    assert_eq!(b.click(1, 0), ACTION_LOAD);
    assert_eq!(b.target(), Some((KIND_USER, 0, "Deep Sub")));
    assert_eq!(b.click(3, FLAG_SHIFT), ACTION_NONE);
    assert_eq!(b.selected.len(), 3);
    assert_eq!(b.click(0, FLAG_TOGGLE), ACTION_NONE);
    assert_eq!(b.selected.len(), 4);
    assert_eq!(b.click(0, FLAG_TOGGLE), ACTION_NONE);
    assert_eq!(b.selected.len(), 3);
    assert_eq!(b.deletable(), ["Deep Sub", "Glass Keys"], "Init is never deleted");
    assert_eq!(b.click(99, 0), ACTION_NONE);
    assert_eq!(b.click(3, 0), ACTION_LOAD);
    assert_eq!(b.target(), Some((KIND_INIT, 0, "Init")));
}

#[test]
fn arrow_keys_move_load_and_preview() {
    let mut b = browser();
    assert_eq!(b.key("ArrowDown", 0), ACTION_LOAD);
    assert_eq!(b.target().unwrap().2, "air pad");
    assert_eq!(b.key("ArrowUp", 0), ACTION_NONE, "already at the top");
    assert_eq!(b.key("ArrowDown", 0), ACTION_LOAD);
    assert_eq!(b.target().unwrap().2, "Deep Sub");
    assert_eq!(b.key("End", 0), ACTION_LOAD);
    assert_eq!(b.key("ArrowDown", 0), ACTION_NONE);
    assert_eq!(b.key("ArrowRight", 0), ACTION_PREVIEW);
    assert_eq!(b.target().unwrap().2, "Wobble");
    assert!(b.view(0.0).contains("\"play\":true"));
    assert_eq!(b.key("ArrowRight", 0), ACTION_NONE);
    assert_eq!(b.key("ArrowLeft", 0), ACTION_STOP);
    assert_eq!(b.key("ArrowLeft", 0), ACTION_NONE);
    assert_eq!(b.key("Enter", 0), ACTION_LOAD);
    assert_eq!(b.key("f", FLAG_TOGGLE), ACTION_SEARCH);
    assert_eq!(b.key("f", 0), ACTION_NONE);
    assert_eq!(b.key("Backspace", FLAG_SHIFT), ACTION_DELETE);
    assert_eq!(b.key("Backspace", 0), ACTION_NONE);
    b.key("Home", 0);
    b.set_auto(true);
    assert_eq!(
        b.key("ArrowDown", 0),
        ACTION_PREVIEW,
        "auto-play previews as the cursor moves"
    );
    b.click(3, 0);
    assert_eq!(b.key("Delete", 0), ACTION_NONE, "Init cannot be deleted");
}

#[test]
fn the_play_button_toggles_its_preview() {
    let mut b = browser();
    assert_eq!(b.preview_row(2), ACTION_PREVIEW);
    assert_eq!(b.target().unwrap().2, "Glass Keys");
    assert_eq!(b.preview_row(2), ACTION_STOP);
    assert_eq!(b.preview_row(1), ACTION_PREVIEW);
    b.preview_ended();
    assert!(!b.view(0.0).contains("\"play\":true"));
    assert_eq!(b.preview_clip().0, [48, 51, 55, 58]);
    b.set_clip(7);
    assert_eq!(b.preview_clip().0, [60, 67]);
}

#[test]
fn previous_and_next_wrap_round_the_list_from_the_loaded_preset() {
    let mut b = browser();
    b.set_current(KIND_USER, 0, "Wobble");
    assert_eq!(b.step(1), ACTION_LOAD);
    assert_eq!(b.target().unwrap().2, "air pad");
    b.set_current(KIND_USER, 0, "air pad");
    b.step(-1);
    assert_eq!(b.target().unwrap().2, "Wobble");
    b.set_current(KIND_INIT, 0, "");
    assert_eq!(b.current_name(), Some("Init"));
    b.step(1);
    assert_eq!(b.target().unwrap().2, "Loose");
    b.set_current(KIND_NONE, 0, "");
    assert_eq!(b.current_name(), None);
    b.step(-1);
    assert_eq!(b.target().unwrap().2, "Wobble");
    b.choose_folder(folder_row(&b, "Imported"));
    b.set_current(KIND_USER, 0, "Glass Keys");
    b.step(1);
    assert_eq!(b.target().unwrap().2, "Glass Keys", "a folder of one steps onto itself");
    b.set_search("zzz");
    assert_eq!(b.step(1), ACTION_NONE);
}

#[test]
fn random_avoids_the_loaded_preset() {
    let mut b = browser();
    b.set_current(KIND_USER, 0, "Wobble");
    for seed in 0..50 {
        assert_eq!(b.random(seed as f64 * 7919.0), ACTION_LOAD);
        assert_ne!(b.target().unwrap().2, "Wobble");
    }
    b.set_search("zzz");
    assert_eq!(b.random(1.0), ACTION_NONE);
}

#[test]
fn ratings_toggle_and_go_to_the_list_or_the_state() {
    let mut b = browser();
    let wob = names(&b).iter().position(|n| n == "Wobble").unwrap();
    assert_eq!(b.rate(wob, 2), EDIT_LIST);
    assert!(b.user_text().contains(
        "\"name\":\"Wobble\",\"patch\":\"BSP8\\n\",\"category\":\"Bass\",\"tags\":[\"Dark\",\"Wide\"],\"rating\":2"
    ));
    assert_eq!(b.rate(wob, 2), EDIT_LIST);
    let wobble = user_presets::parse(&b.user_text())
        .into_iter()
        .find(|p| p.name == "Wobble")
        .unwrap();
    assert_eq!(wobble.rating, 0, "the same star again clears it");
    let init = names(&b).iter().position(|n| n == "Init").unwrap();
    assert_eq!(b.rate(init, 3), EDIT_STATE);
    assert!(b.state_text().contains("\"ratings\":[[\"i\",3]]"), "{}", b.state_text());
    let mut c = browser();
    c.set_state(&b.state_text());
    assert_eq!(c.entries[0].rating, 3);
    assert_eq!(b.rate(99, 1), EDIT_NONE);
}

#[test]
fn user_presets_take_metadata_edits_and_factory_ones_do_not() {
    let mut b = browser();
    let deep = names(&b).iter().position(|n| n == "Deep Sub").unwrap();
    b.click(deep, 0);
    assert_eq!(b.edit(1, " Someone "), EDIT_LIST);
    assert_eq!(b.edit(1, "Someone"), EDIT_NONE);
    assert_eq!(b.edit(3, "Low and round"), EDIT_LIST);
    assert_eq!(b.edit(4, "Try it an octave down"), EDIT_LIST);
    assert_eq!(b.edit(2, "Synth"), EDIT_LIST);
    assert_eq!(b.add_tag(" warm "), EDIT_LIST);
    assert_eq!(b.add_tag("WARM"), EDIT_NONE);
    assert_eq!(b.remove_tag(0), EDIT_LIST);
    let p = user_presets::parse(&b.user_text())
        .into_iter()
        .find(|p| p.name == "Deep Sub")
        .unwrap();
    assert_eq!(
        (
            p.author.as_str(),
            p.description.as_str(),
            p.notes.as_str(),
            p.category.as_deref()
        ),
        ("Someone", "Low and round", "Try it an octave down", Some("Synth"))
    );
    assert_eq!(p.tags, ["warm"]);
    let v = b.view(0.0);
    assert!(
        v.contains("\"info\":{\"name\":\"Deep Sub\",\"author\":\"Someone\",\"category\":\"Synth\""),
        "{v}"
    );
    assert!(v.contains("\"editable\":true"));
    assert!(v.contains("\"categories\":[\"Arp\",\"Atmosphere\",\"Bass\""));
    assert_eq!(b.edit(2, ""), EDIT_LIST);
    assert_eq!(b.edit(9, "x"), EDIT_NONE);

    let init = names(&b).iter().position(|n| n == "Init").unwrap();
    b.click(init, 0);
    assert_eq!(b.edit(1, "Me"), EDIT_NONE);
    assert_eq!(b.add_tag("x"), EDIT_NONE);
    assert!(b.view(0.0).contains("\"editable\":false"));
}

#[test]
fn a_rename_keeps_the_preset_selected_and_refuses_a_taken_name() {
    let mut b = browser();
    let wob = names(&b).iter().position(|n| n == "Wobble").unwrap();
    b.click(wob, 0);
    b.set_current(KIND_USER, 0, "Wobble");
    assert_eq!(b.edit(0, "Loose"), EDIT_NONE);
    assert_eq!(b.edit(0, "   "), EDIT_NONE);
    assert_eq!(b.edit(0, " Big Wobble "), EDIT_RENAMED);
    assert_eq!(b.renamed(), Some(("Wobble", "Big Wobble")));
    assert_eq!(b.current_name(), Some("Big Wobble"));
    assert!(b.view(0.0).contains("\"info\":{\"name\":\"Big Wobble\""));
    let p = user_presets::parse(&b.user_text());
    assert!(p.iter().any(|p| p.name == "Big Wobble" && p.rating == 4));
    assert!(!p.iter().any(|p| p.name == "Wobble"));
}

#[test]
fn state_round_trips_and_damaged_state_falls_back() {
    let mut b = browser();
    b.sort_by(COL_DATE);
    b.set_auto(true);
    b.set_clip(2);
    b.set_tab(1);
    b.choose_folder(folder_row(&b, "User/Bass"));
    b.fold(folder_row(&b, "Factory"));
    let text = b.state_text();
    let mut c = browser();
    c.set_state(&text);
    assert_eq!(c.state_text(), text);
    assert_eq!(names(&c), ["Deep Sub", "Wobble"]);
    for bad in [
        "",
        "nonsense",
        "{\"sort\":99,\"node\":\"Nowhere/Else\",\"ratings\":[[\"i\",9],[3]]}",
    ] {
        let mut d = browser();
        d.set_state(bad);
        assert_eq!(d.sort, if bad.contains("99") { COLUMNS.len() - 1 } else { 0 });
        assert_eq!(d.node, "");
        assert!(d.ratings.is_empty());
    }
}

#[test]
fn a_new_store_keeps_what_is_still_listed() {
    let mut b = browser();
    b.click(4, 0);
    b.set_current(KIND_USER, 0, "Loose");
    b.set_user(&user_presets::write(&[preset("Loose", None, &[], 0, 0.0, false)]));
    assert_eq!(b.current_name(), Some("Loose"));
    assert_eq!(names(&b), ["Init", "Loose"]);
    b.set_user("[]");
    assert_eq!(b.current_name(), None);
    assert_eq!(b.selected.len(), 0);
}

#[test]
fn dates_show_in_the_page_time_zone() {
    assert_eq!(date_text(0.0, 0.0), "");
    assert_eq!(date_text(1_700_000_000_000.0, 0.0), "2023-11-14");
    assert_eq!(date_text(951_782_400_000.0, 0.0), "2000-02-29");
    assert_eq!(date_text(1_700_000_000_000.0, 600.0), "2023-11-14");
    assert_eq!(
        date_text(1_699_920_000_000.0, 60.0),
        "2023-11-13",
        "an hour west of UTC is still the day before"
    );
    assert_eq!(date_text(1_699_920_000_000.0, -60.0), "2023-11-14");
}

#[test]
fn a_new_current_preset_takes_the_selection_and_the_same_one_leaves_it() {
    let mut b = browser();
    b.set_current(KIND_USER, 0, "Wobble");
    assert_eq!(b.selected, ["uWobble"]);
    b.click(0, 0);
    b.set_current(KIND_USER, 0, "Wobble");
    assert_eq!(
        b.selected,
        ["uair pad"],
        "editing another preset keeps it in the info panel"
    );
    b.set_current(KIND_INIT, 0, "");
    assert_eq!(b.selected, ["i"]);
    assert!(b.view(0.0).contains("\"info\":{\"name\":\"Init\""));
}

#[test]
fn the_default_browser_files_the_factory_bank_by_category() {
    let b = Browser::new();
    let tree = b.folders();
    let count = |p: &str| tree.iter().find(|f| f.path == p).map_or(0, |f| f.count);
    assert_eq!(count("Factory"), 1 + presets::NUM_PRESETS);
    assert!(count("Factory/Bass") > 0);
    let filed: usize = presets::CATEGORIES.iter().map(|c| count(&format!("Factory/{c}"))).sum();
    assert_eq!(
        filed,
        presets::NUM_PRESETS,
        "every factory preset sits in a category folder"
    );
    assert!(names(&b).iter().any(|n| n == "Floor Sine"));
}
