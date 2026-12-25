use std::path::PathBuf;

use super::*;

const POINTER: &str = "the file was not downloaded by Git LFS (run `git lfs pull`)";

#[test]
fn an_unreadable_model_says_why_and_what_to_do() {
    let page = |kind, place: &str, what: &str| {
        let error = ReadError {
            file: PathBuf::from("/models/chair.glb"),
            kind,
            place: place.to_owned(),
            what: what.to_owned(),
        };
        Page::unreadable("chair", "seats/chair.glb".into(), &error)
    };
    let cut = page(ReadErrorKind::Damaged, "", "the file is cut");
    assert_eq!(cut.title, "chair cannot be read");
    assert_eq!(cut.file, "seats/chair.glb");
    let why = "The file is cut. Copy it again, or export it again.";
    assert_eq!(cut.why, why);

    // Each kind has its own advice, after the sentence of the reader and where it is about.
    let kinds = [
        ReadErrorKind::Unreadable,
        ReadErrorKind::Damaged,
        ReadErrorKind::NotRead,
        ReadErrorKind::Outside,
        ReadErrorKind::TooLarge,
    ];
    let mut all: Vec<_> = kinds
        .map(|kind| page(kind, "buffers[0]", "no").why)
        .to_vec();
    all.push(page(ReadErrorKind::Unreadable, "buffers[0]", POINTER).why);
    for why in &all {
        assert!(why.starts_with("buffers[0]: "), "{why}");
    }
    assert!(all[5].contains("git lfs pull") && all[5].contains("download it"));
    all.sort();
    all.dedup();
    assert_eq!(all.len(), 6);
}
