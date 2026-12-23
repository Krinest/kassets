//! The search by name, on paths that are on no disk.

use std::path::{Path, PathBuf};

use kassets_core::search::{Index, Query};

fn found<'a>(index: &'a Index, words: &str) -> Vec<&'a Path> {
    index.search(&Query::new(words).expect("something to look for"))
}

fn index(names: &[&str]) -> Index {
    Index::new(names.iter().map(PathBuf::from))
}

fn paths(names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(PathBuf::from).collect()
}

#[test]
fn accents_and_case_do_not_matter() {
    // The accent in one character, then in two.
    let names = [
        "a/\u{e9}l\u{e9}phant.glb",
        "b/e\u{301}le\u{301}phant.glb",
        "c/ELEPHANT.glb",
        "d/Elephant.glb",
    ];
    let index = index(&names);
    for words in [
        "\u{e9}l\u{e9}phant",
        "e\u{301}le\u{301}phant",
        "Elephant",
        "ELEPHANT",
    ] {
        assert_eq!(found(&index, words), paths(&names), "{words}");
    }
}

#[test]
fn letters_that_hold_no_accent_are_found_by_their_plain_form() {
    let index = index(&["Stra\u{df}e.glb", "\u{152}uf.glb", "Bj\u{f8}rn.glb"]);
    for (words, name) in [
        ("strasse", "Stra\u{df}e.glb"),
        ("STRA\u{1e9e}E", "Stra\u{df}e.glb"),
        ("oeuf", "\u{152}uf.glb"),
        ("bjorn", "Bj\u{f8}rn.glb"),
    ] {
        assert_eq!(found(&index, words), paths(&[name]), "{words}");
    }
}

#[test]
fn every_word_is_found_in_the_name_or_the_folders() {
    let index = index(&[
        "OfficeChair_02.fbx",
        "props/office/chair.glb",
        "props/office/desk.glb",
        "garden/chair.glb",
        "office-chair.v2.gltf",
    ]);
    let both = paths(&[
        "OfficeChair_02.fbx",
        "office-chair.v2.gltf",
        "props/office/chair.glb",
    ]);
    assert_eq!(found(&index, "office chair"), both);
    let mut any_order = found(&index, "chair office");
    any_order.sort();
    assert_eq!(any_order, both);
    // What separates the words of a name does not have to be typed.
    assert_eq!(
        found(&index, "officechair"),
        paths(&["office-chair.v2.gltf", "OfficeChair_02.fbx"])
    );
    assert_eq!(found(&index, "office chair garden"), paths(&[]));
}

#[test]
fn the_best_match_comes_first() {
    let names = [
        "chair/leg.glb",
        "armchair.glb",
        "old_chair.glb",
        "OldChair.fbx",
        "chair_02.glb",
        "chairs/b.glb",
        "z/chair.glb",
        "chair.fbx",
    ];
    let best = paths(&[
        // The whole name.
        "chair.fbx",
        "z/chair.glb",
        // Its start.
        "chair_02.glb",
        // The start of a word in it.
        "OldChair.fbx",
        "old_chair.glb",
        // Inside it.
        "armchair.glb",
        // The folders.
        "chair/leg.glb",
        "chairs/b.glb",
    ]);
    assert_eq!(found(&index(&names), "chair"), best);
    // The same order twice, whatever the order of the listing.
    let mut other = names;
    other.reverse();
    assert_eq!(found(&index(&other), "chair"), best);
}

#[test]
fn a_query_without_a_letter_or_a_digit_looks_for_nothing() {
    for words in ["", "   ", "_ - . /"] {
        assert!(Query::new(words).is_none(), "{words:?}");
    }
}
