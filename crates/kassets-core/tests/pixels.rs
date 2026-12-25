//! How a project says its textures look from close, in `kassets.toml`.

use std::fs;
use std::path::Path;

use kassets_core::pixels::Filter;
use kassets_core::project::{self, Done, FILE, ProjectError, Said};
use kassets_core::{Folder, categories};

fn folder(path: &Path) -> Folder {
    Folder::open(path).unwrap()
}

#[test]
fn the_project_says_how_its_textures_look() {
    let home = tempfile::tempdir().unwrap();
    let file = home.path().join(FILE);
    let below = home.path().join("garden/chairs");
    fs::create_dir_all(&below).unwrap();
    let (root, below) = (folder(home.path()), folder(&below));
    assert_eq!(project::textures(&root).unwrap(), None);

    // The same from any of its folders.
    for (word, filter) in [("sharp", Filter::Sharp), ("smooth", Filter::Smooth)] {
        fs::write(&file, format!("[render]\ntextures = \"{word}\"\n")).unwrap();
        for opened in [&root, &below] {
            assert_eq!(project::textures(opened).unwrap(), Some(filter));
        }
    }

    // It is kept beside what others wrote there, and taken back to the byte.
    let text = "# mine\n[scale]\n\"garden/\" = 100\n\n[render]\nlater = 1 # of another version\n";
    fs::write(&file, text).unwrap();
    let (said, done) = project::keep_textures(&below, Filter::Sharp).unwrap();
    let kept = Said {
        before: None,
        after: Some(Filter::Sharp),
    };
    assert_eq!((said, done), (kept, Done::Written));
    let with = format!("{text}textures = \"sharp\"\n");
    assert_eq!(fs::read_to_string(&file).unwrap(), with);
    let (said, done) = project::take_textures_back(&below, kept).unwrap();
    assert_eq!((said.after, done), (None, Done::Written));
    assert_eq!(fs::read_to_string(&file).unwrap(), text);

    // Alone in the file, it goes with it. What was written since is not taken back.
    fs::remove_file(&file).unwrap();
    let (kept, _) = project::keep_textures(&root, Filter::Sharp).unwrap();
    fs::write(&file, "[render]\ntextures = \"smooth\"\n").unwrap();
    let (said, done) = project::take_textures_back(&root, kept).unwrap();
    assert_eq!((said.after, done), (Some(Filter::Smooth), Done::Unchanged));
    let (kept, _) = project::keep_textures(&root, Filter::Sharp).unwrap();
    fs::remove_file(&file).unwrap();
    let (_, done) = project::keep_textures(&root, Filter::Sharp).unwrap();
    assert_eq!(done, Done::Written);
    let first = Said {
        before: None,
        ..kept
    };
    let (_, done) = project::take_textures_back(&root, first).unwrap();
    assert_eq!(done, Done::Removed);
    assert!(!file.exists());
}

#[test]
fn another_word_for_the_textures_is_not_understood() {
    let home = tempfile::tempdir().unwrap();
    let file = home.path().join(FILE);
    let root = folder(home.path());
    for value in ["\"Sharp\"", "\"nearest\"", "\"\"", "true", "[\"sharp\"]"] {
        let text = format!("[categories]\n\"a/\" = \"Seats\"\n[render]\ntextures = {value}\n");
        fs::write(&file, &text).unwrap();
        let Err(ProjectError::NotUnderstood(what)) = project::textures(&root) else {
            panic!("{value}");
        };
        assert!(what.starts_with("line 4: "), "{value}: {what}");
        // It is never written over, and the other tables are still read and written.
        assert!(project::keep_textures(&root, Filter::Sharp).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), text);
        let rules: categories::Rules = project::read(&root).unwrap();
        assert_eq!(rules.get("a/"), Some("Seats"));
    }
}
