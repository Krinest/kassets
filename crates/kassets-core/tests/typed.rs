//! What is typed in a script: how it is written back, saved and taken back.

use std::fs::{self, Permissions};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;

use kassets_core::Folder;
use kassets_core::typed::{Line, NotSaved, changed, save, shown, written};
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
    let script = root.join("chair.luau");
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
