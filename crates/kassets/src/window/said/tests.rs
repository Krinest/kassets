use std::path::PathBuf;

use super::*;

/// The facts of a model with those textures, each missing or not, and those findings.
fn facts(textures: &[(&str, bool)], findings: Vec<Finding>) -> Facts {
    use kassets_core::facts::TextureFacts;
    let texture = |(index, (name, is_missing)): (usize, &(&str, bool))| TextureFacts {
        index,
        name: "paint".to_owned(),
        source: if *is_missing { "missing" } else { "embedded" },
        path: None,
        named: is_missing.then(|| (*name).to_owned()),
        found: None,
    };
    Facts {
        size_m: None,
        triangles: 0,
        parts: Vec::new(),
        materials: Vec::new(),
        textures: textures.iter().enumerate().map(texture).collect(),
        findings,
    }
}

fn finding(kind: FindingKind, what: &str, count: usize) -> Finding {
    Finding {
        kind,
        place: "meshes[0]".to_owned(),
        what: what.to_owned(),
        count,
    }
}

const POINTER: &str = "the file was not downloaded by Git LFS (run `git lfs pull`)";

#[test]
fn the_notice_lists_what_was_looked_for() {
    assert_eq!(Notice::of(&facts(&[("a.png", false)], vec![]), &[]), None);

    let lost = finding(FindingKind::NotFound, "the texture \"b.png\" is lost", 1);
    let textures = [("a.png", false), ("maps\\b.png", true), ("c\n.png", true)];
    let pointer = format!("the texture \"c\" is left out: {POINTER}");
    let findings = vec![
        lost,
        finding(FindingKind::NotFound, &pointer, 1),
        finding(FindingKind::Damaged, "a normal is not a number", 3),
    ];
    let picture = [finding(FindingKind::NotRead, "a picture is a GIF", 1)];
    let notice = Notice::of(&facts(&textures, findings), &picture).unwrap();
    assert_eq!(notice.title, "2 textures not found");
    // As the model names them, without what would act on the screen.
    assert_eq!(notice.paths, ["maps\\b.png", "c\\n.png"]);
    let pointer = format!("The texture \"c\" is left out: {POINTER}.");
    let expected = [
        &*pointer,
        "A normal is not a number. (3 times)",
        "A picture is a GIF.",
    ];
    assert_eq!(notice.sentences, expected);
}

#[test]
fn a_notice_is_never_without_end() {
    let kind = FindingKind::NotRead;
    let findings = (0..100_000).map(|index| finding(kind, &format!("part {index}"), 1));
    let notice = Notice::of(&facts(&[("a.png", true)], findings.collect()), &[]).unwrap();
    assert_eq!(notice.title, "1 texture not found");
    assert_eq!(notice.sentences.len(), MOST_LINES);
    let last = notice.sentences.last().unwrap();
    assert_eq!(*last, "And 99961 more, which `ka inspect` lists.");
}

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
