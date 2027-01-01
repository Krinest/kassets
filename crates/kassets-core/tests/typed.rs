//! What is typed in a script: how it is written back, saved and taken back.

use std::fs::{self, Permissions};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;

use kassets_core::Folder;
use kassets_core::by_hand::writing::Change;
use kassets_core::typed::{
    Line, NotSaved, changed, is_gone, save, save_again, save_all, shown, undo_all, written,
};
use tempfile::TempDir;

/// A project with one script.
struct Project {
    _dir: TempDir,
    folder: Folder,
    script: PathBuf,
}

fn project(text: &str) -> Project {
    let dir = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(dir.path()).unwrap().join("project");
    fs::create_dir(&root).unwrap();
    let script = root.join("chair.kasset");
    fs::write(&script, text).unwrap();
    Project {
        _dir: dir,
        folder: Folder::open(&root).unwrap(),
        script,
    }
}

impl Project {
    fn text(&self) -> String {
        fs::read_to_string(&self.script).unwrap()
    }
}

#[test]
fn a_text_is_shown_with_the_same_ends_of_lines_everywhere() {
    assert_eq!(shown("a\nb"), "a\nb");
    assert_eq!(shown("\u{feff}a\r\nb\nc\r\n"), "a\nb\nc\n");
}

#[test]
fn what_was_not_touched_is_written_as_it_was() {
    let cases = [
        // The file, what is typed over it, what is written.
        ("a\nb\n", "a\nc\n", "a\nc\n"),
        ("a\nb", "a\nc", "a\nc"),
        ("a\r\nb\r\n", "a\nc\nd\n", "a\r\nc\r\nd\r\n"),
        ("a\r\nb", "a\nb\nc", "a\r\nb\r\nc"),
        ("\u{feff}a\nb\n", "b\n", "\u{feff}b\n"),
        ("\u{feff}a\r\nb\r\n", "b\n", "\u{feff}b\r\n"),
        // A mixed one: a new line ends as the one before it.
        ("a\r\nb\nc\r\nd\n", "a\nb\nx\nc\nd\n", "a\r\nb\nx\nc\r\nd\n"),
        ("a\r\nb\nc\r\nd\n", "x\nb\nc\nd\n", "x\r\nb\nc\r\nd\n"),
        ("a\r\nb\nc\r\nd\n", "a\nd\n", "a\r\nd\n"),
        ("a\nb\r\nc", "a\nb\nc\nd", "a\nb\r\nc\r\nd"),
        // From empty, and to it.
        ("", "a\n", "a\n"),
        ("a\r\nb\n", "", ""),
        // What is pasted has the ends of the file.
        ("a\nb\n", "a\r\nb\r\nc\r\n", "a\nb\nc\n"),
    ];
    for (file, typed, expected) in cases {
        assert_eq!(written(file, typed), expected, "{typed:?} over {file:?}");
        // Taken back by hand, it is the file again, to the byte.
        assert_eq!(written(file, &shown(file)), file);
        assert_eq!(shown(&written(file, typed)), shown(typed));
    }
}

#[test]
fn the_lines_that_changed_are_told() {
    let removed = |line: &str| Line::Removed(line.into());
    let added = |line: &str| Line::Added(line.into());
    assert_eq!(changed("a\r\nb\r\n", "a\nb\n"), []);
    assert_eq!(
        changed("a\nb\nc\nd\ne\n", "a\nx\nc\nd\ne\nf\n"),
        [removed("b"), added("x"), added("f")]
    );
    assert_eq!(
        changed("a\nb\nc\nb\n", "b\nc\nb\nd\n"),
        [removed("a"), added("d")]
    );
    // Only its end.
    assert_eq!(changed("a", "a\n"), [removed("a"), added("a")]);
    // Every other line of a long text, then a text that has nothing in common with the other.
    let text = |every: usize| -> String {
        let line = |at: usize| match at % every {
            0 => format!("other {at}\n"),
            _ => format!("line {at}\n"),
        };
        (1..=10_000).map(line).collect()
    };
    assert_eq!(changed(&text(20_000), &text(100)).len(), 200);
    assert_eq!(changed(&text(20_000), &text(1)).len(), 20_000);
}

#[test]
fn a_save_writes_the_bytes_and_its_undo_puts_them_back() {
    let (before, typed) = ("\u{feff}a\r\nb\nc", "a\nx\nc");
    let project = project(before);
    fs::set_permissions(&project.script, Permissions::from_mode(0o750)).unwrap();
    let after = written(before, typed);
    let saved = save(&project.folder, &project.script, before, &after).unwrap();
    assert_eq!(project.text(), "\u{feff}a\r\nx\r\nc");
    let mode = fs::metadata(&project.script).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o750);
    saved.undo().unwrap();
    assert_eq!(project.text(), before);
    // Nothing is left beside.
    assert_eq!(fs::read_dir(project.folder.root()).unwrap().count(), 1);
}

#[test]
fn a_file_that_something_else_wrote_is_left() {
    let project = project("a");
    let saved = save(&project.folder, &project.script, "a", "b").unwrap();
    fs::write(&project.script, "theirs").unwrap();
    let refused = save(&project.folder, &project.script, "b", "c").unwrap_err();
    assert!(matches!(refused, NotSaved::Changed), "{refused}");
    let refused = saved.undo().unwrap_err();
    assert!(matches!(refused, NotSaved::Changed), "{refused}");
    assert_eq!(project.text(), "theirs");
    fs::remove_file(&project.script).unwrap();
    let refused = save(&project.folder, &project.script, "b", "c").unwrap_err();
    assert!(matches!(refused, NotSaved::File(_)), "{refused}");
    assert!(!project.script.exists());
}

#[test]
fn nothing_is_written_out_of_the_project() {
    let project = project("a");
    let outside = project.folder.root().with_file_name("outside.luau");
    fs::write(&outside, "a").unwrap();
    assert!(save(&project.folder, &outside, "a", "b").is_err());
    // The script became a link to it.
    fs::remove_file(&project.script).unwrap();
    symlink(&outside, &project.script).unwrap();
    assert!(save(&project.folder, &project.script, "a", "b").is_err());
    assert_eq!(fs::read_to_string(&outside).unwrap(), "a");
}

#[test]
fn a_script_that_cannot_be_written_is_said_and_stays() {
    let project = project("a");
    fs::set_permissions(&project.script, Permissions::from_mode(0o444)).unwrap();
    let refused = save(&project.folder, &project.script, "a", "b").unwrap_err();
    assert!(refused.to_string().contains("read-only"), "{refused}");
    let large = "a".repeat((1 << 20) + 1);
    let refused = save(&project.folder, &project.script, "a", &large).unwrap_err();
    assert!(matches!(refused, NotSaved::TooLarge), "{refused}");
    assert_eq!(project.text(), "a");
}

#[test]
fn a_script_that_is_gone_is_made_again_and_taken_back() {
    let project = project("a");
    let root = project.folder.root();
    assert!(!is_gone(&project.folder, &project.script));
    fs::remove_file(&project.script).unwrap();
    assert!(is_gone(&project.folder, &project.script));
    // To the byte, and as any new file.
    let saved = save_again(&project.folder, &project.script, "a\r\nb").unwrap();
    assert_eq!(project.text(), "a\r\nb");
    assert!(!is_gone(&project.folder, &project.script));
    saved.undo().unwrap();
    assert_eq!(fs::read_dir(root).unwrap().count(), 0);

    // The folders that are missing come, and go, with it. One that was there stays.
    fs::create_dir(root.join("seats")).unwrap();
    let deep = root.join("seats/old/tall/chair.kasset");
    let saved = save_again(&project.folder, &deep, "a").unwrap();
    assert_eq!(fs::read_to_string(&deep).unwrap(), "a");
    saved.undo().unwrap();
    assert_eq!(fs::read_dir(root.join("seats")).unwrap().count(), 0);

    // One where something else was put since stays too.
    let saved = save_again(&project.folder, &deep, "a").unwrap();
    fs::write(root.join("seats/old/notes.txt"), "mine").unwrap();
    saved.undo().unwrap();
    assert!(root.join("seats/old/notes.txt").exists() && !root.join("seats/old/tall").exists());

    // What was written in it since is not taken away.
    let saved = save_again(&project.folder, &deep, "a").unwrap();
    fs::write(&deep, "theirs").unwrap();
    let refused = saved.undo().unwrap_err();
    assert!(matches!(refused, NotSaved::Changed), "{refused}");
    assert_eq!(fs::read_to_string(&deep).unwrap(), "theirs");
}

#[test]
fn a_script_is_not_made_again_over_something() {
    let project = project("a");
    let root = project.folder.root();
    let again = |script: &PathBuf| save_again(&project.folder, script, "b").unwrap_err();
    // It came back, with what it held or not.
    assert!(matches!(again(&project.script), NotSaved::Taken));
    assert_eq!(project.text(), "a");

    // Links: to a file, to nothing, and in the place of its folder.
    let outside = root.with_file_name("outside");
    fs::create_dir(&outside).unwrap();
    for target in [&project.script, &outside.join("none.luau")] {
        let link = root.join("link.luau");
        symlink(target, &link).unwrap();
        assert!(is_gone(&project.folder, &link));
        assert!(matches!(again(&link), NotSaved::Taken));
        assert!(link.is_symlink());
        fs::remove_file(link).unwrap();
    }
    symlink(&outside, root.join("seats")).unwrap();
    let below = root.join("seats/old/chair.kasset");
    assert!(matches!(again(&below), NotSaved::Taken));
    // A file, where its folder was.
    let below = root.join("chair.kasset/arm.luau");
    assert!(matches!(again(&below), NotSaved::Taken));
    // A folder of its name.
    let folder = root.join("arm.luau");
    fs::create_dir(&folder).unwrap();
    again(&folder);
    assert!(folder.is_dir());

    // Out of the project, by its path.
    for script in [
        outside.join("chair.kasset"),
        root.join("../outside/chair.kasset"),
    ] {
        let refused = again(&script);
        assert!(matches!(refused, NotSaved::File(_)), "{refused}");
    }
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
    assert_eq!(project.text(), "a");
}

#[test]
fn files_that_are_saved_together_are_written_and_taken_back_together() {
    let project = project("a");
    let root = project.folder.root();
    let (script, places) = (&project.script, root.join("seats/chair.placed.toml"));
    let change = |path: &PathBuf, before: Option<&str>, after: &str| Change {
        path: path.clone(),
        before: before.map(Into::into),
        after: after.into(),
    };
    let both = [change(&places, None, "1"), change(script, Some("a"), "b")];
    let place = || fs::read_to_string(&places).ok();

    let saved = save_all(&project.folder, &both).unwrap();
    assert_eq!((place().as_deref(), &*project.text()), (Some("1"), "b"));
    // Something else wrote one of them since: the other one is not taken back alone.
    fs::write(&places, "theirs").unwrap();
    let refused = undo_all(&saved).unwrap_err();
    assert!(refused.path == places && matches!(refused.why, NotSaved::Changed));
    assert_eq!(
        (place().as_deref(), &*project.text()),
        (Some("theirs"), "b")
    );
    fs::write(&places, "1").unwrap();
    undo_all(&saved).unwrap();
    assert_eq!((place(), &*project.text()), (None, "a"));
    assert!(!root.join("seats").exists());

    // The last one is not what was read: nothing is made for the first one.
    fs::write(script, "theirs").unwrap();
    let refused = save_all(&project.folder, &both).unwrap_err();
    assert!(refused.path == *script && matches!(refused.why, NotSaved::Changed));
    assert!(!root.join("seats").exists());
    // Nor when one of them is too large.
    fs::write(script, "a").unwrap();
    let large = change(script, Some("a"), &"a".repeat((1 << 20) + 1));
    let refused = save_all(&project.folder, &[both[0].clone(), large]).unwrap_err();
    assert!(refused.path == *script && matches!(refused.why, NotSaved::TooLarge));
    assert!(!root.join("seats").exists());
}

#[test]
fn a_script_that_cannot_be_made_again_leaves_no_folder() {
    let project = project("a");
    let root = project.folder.root();
    let large = "a".repeat((1 << 20) + 1);
    let deep = root.join("seats/chair.kasset");
    let refused = save_again(&project.folder, &deep, &large).unwrap_err();
    assert!(matches!(refused, NotSaved::TooLarge), "{refused}");
    // Its name is too long for the disk, once its folder is made.
    let long = root.join(format!("seats/{}.luau", "a".repeat(300)));
    save_again(&project.folder, &long, "a").unwrap_err();
    assert!(!root.join("seats").exists());
}
