//! The search by name, on paths that are on no disk.

use std::path::{Path, PathBuf};

use kassets_core::search::{Entry, Index, Query};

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
        paths(&["OfficeChair_02.fbx", "office-chair.v2.gltf"])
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

#[test]
fn an_index_that_grows_finds_as_one_made_at_once() {
    let names = [
        "z/chair.glb",
        "chair_02.glb",
        "old_chair.glb",
        "a/chair.glb",
        "desk.glb",
    ];
    let mut growing = Index::default();
    let query = Query::new("chair").unwrap();
    for batch in names.chunks(2) {
        growing.add(batch.iter().map(|name| Entry::new(PathBuf::from(name))));
    }
    assert_eq!(growing.search(&query), index(&names).search(&query));
    // By the order they were given in.
    assert_eq!(growing.numbers(&query), [3, 0, 1, 2]);
    assert_eq!(growing.count(&query), 4);
}

/// The parts of a name that are marked.
fn marked<'a>(words: &str, name: &'a str) -> Vec<&'a str> {
    let marks = Query::new(words).unwrap().marks(name);
    marks.into_iter().map(|mark| &name[mark]).collect()
}

#[test]
fn the_letters_found_are_told_as_they_are_written() {
    assert_eq!(marked("chair", "Office_Chair_02"), ["Chair"]);
    // In the order of the name, whatever that of the words.
    assert_eq!(marked("02 office", "Office_Chair_02"), ["Office", "02"]);
    // What separates them is between the letters that are found.
    assert_eq!(marked("officechair", "Office_Chair"), ["Office_Chair"]);
    // At the start of a word rather than inside.
    let arms = Query::new("arm").unwrap().marks("Swarm_arm");
    assert_eq!((arms.len(), arms[0].start), (1, 6));
    // Two words that share letters are marked once.
    assert_eq!(marked("chair air", "Chair"), ["Chair"]);
    // Accents, in one character or in two, and letters that are written as two.
    assert_eq!(marked("ele", "\u{e9}l\u{e9}phant"), ["\u{e9}l\u{e9}"]);
    assert_eq!(
        marked("ele", "e\u{301}le\u{301}phant"),
        ["e\u{301}le\u{301}"]
    );
    assert_eq!(marked("stras", "Stra\u{df}e"), ["Stra\u{df}"]);
    // Found in a folder or an extension: nowhere in the name.
    assert_eq!(marked("props glb", "Chair"), [""; 0]);
}

#[test]
fn a_model_that_leaves_is_not_found_and_moves_no_number() {
    let mut index = index(&["b/chair.glb", "a/chair.glb", "c/chair.glb"]);
    let query = Query::new("chair").unwrap();
    assert_eq!(index.numbers(&query), [1, 0, 2]);
    index.leave(&[0].into());
    assert_eq!(
        (index.numbers(&query), index.count(&query)),
        (vec![1, 2], 2)
    );
    // The number of one that left is not given to another.
    index.add([Entry::new(PathBuf::from("d/chair.glb"))]);
    assert_eq!(index.numbers(&query), [1, 2, 3]);
    index.come_back(&[0].into());
    assert_eq!(index.numbers(&query), [1, 0, 2, 3]);
}
