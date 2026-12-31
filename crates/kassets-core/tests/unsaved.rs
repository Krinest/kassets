//! The texts that wait to be saved, from one start to the next.

use std::fs::{self, Permissions};
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use kassets_core::Folder;
use kassets_core::unsaved::{NotKept, Text, Unsaved, number_of};
use tempfile::TempDir;

struct Desk {
    _dir: TempDir,
    root: PathBuf,
    folder: Folder,
}

impl Desk {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        fs::create_dir(root.join("project")).unwrap();
        let folder = Folder::open(&root.join("project")).unwrap();
        Self {
            _dir: dir,
            root,
            folder,
        }
    }

    /// As a new start of Kassets.
    fn unsaved(&self) -> Unsaved {
        Unsaved::beside(&self.root.join("state/kassets/state.toml"))
    }

    fn texts(&self) -> PathBuf {
        self.root.join("state/kassets/texts")
    }

    fn text(&self, name: &str, text: &str) -> Text {
        Text {
            script: self.folder.root().join(name),
            model: self.folder.root().join("chair.kasset"),
            base: number_of("before"),
            text: text.into(),
            over: None,
        }
    }

    /// The only file there.
    fn file(&self) -> PathBuf {
        let mut files = fs::read_dir(self.texts()).unwrap();
        files.next().unwrap().unwrap().path()
    }

    fn list(&self) -> (Vec<Text>, Vec<String>) {
        let listed = self.unsaved().list(&self.folder).unwrap();
        (listed.texts, listed.unread)
    }
}

fn mode_of(path: &Path) -> u32 {
    fs::metadata(path).unwrap().mode() & 0o777
}

#[test]
fn a_text_comes_back_as_it_was_typed_and_is_for_the_user_alone() {
    let desk = Desk::new();
    assert_eq!(desk.list(), (Vec::new(), Vec::new()));
    let text = "\u{feff}-- \"é\" \\ '''\r\nlocal a = [[\u{7f}\u{1b}\t]]\n\n";
    let chair = desk.text("chair.kasset", text);
    let caster = desk.text("caster.luau", "");
    // What a hand placed is a text too, beside its model.
    let places = desk.text("chair.placed.toml", "version = 1\n");
    desk.unsaved()
        .keep(&desk.text("chair.kasset", "older"))
        .unwrap();
    desk.unsaved().keep(&chair).unwrap();
    desk.unsaved().keep(&caster).unwrap();
    desk.unsaved().keep(&places).unwrap();
    let all = vec![caster.clone(), chair, places.clone()];
    assert_eq!(desk.list(), (all, Vec::new()));
    assert_eq!(mode_of(&desk.texts()), 0o700);
    assert_eq!(mode_of(&desk.file()), 0o600);

    desk.unsaved()
        .forget(&desk.folder.root().join("chair.kasset"))
        .unwrap();
    desk.unsaved()
        .forget(&desk.folder.root().join("chair.kasset"))
        .unwrap();
    assert_eq!(desk.list().0, [caster, places]);
    // Those of another folder are not told.
    let other = Folder::open(&desk.root.join("state")).unwrap();
    assert!(desk.unsaved().list(&other).unwrap().texts.is_empty());
}

#[test]
fn the_places_come_back_with_the_file_that_they_were_typed_over() {
    let desk = Desk::new();
    let places = Text {
        over: Some("before".into()),
        ..desk.text("chair.placed.toml", "version = 1\n")
    };
    desk.unsaved().keep(&places).unwrap();
    assert_eq!(desk.list().0, std::slice::from_ref(&places));
    // One that is not the file that its number says is of no use, and the text is there all the same.
    let kept = fs::read_to_string(desk.file()).unwrap();
    fs::write(desk.file(), kept.replace("before", "another")).unwrap();
    let known = Text {
        over: None,
        ..places
    };
    assert_eq!(desk.list(), (vec![known], Vec::new()));
}

#[test]
fn a_damaged_text_is_set_aside_and_said() {
    let long = "a".repeat(9 << 20);
    let head = "version = 1\nscript = \"/a.luau\"\nmodel = \"/a.luau\"\nbase = \"\"\n";
    let cases = [
        String::new(),
        "not TOML".into(),
        long,
        "[".repeat(100_000),
        "version = 1\n".into(),
        head.into(),
        // Of another script than its name says.
        format!("{head}text = \"\"\n"),
        format!("{head}text = \"\\u0000\"\n"),
        format!("{head}text = 1\n").replace("/a.luau", "../a.luau"),
        format!("{head}text = \"\"\n").replace("/a.luau", "/etc/passwd"),
    ];
    for damaged in cases {
        let desk = Desk::new();
        desk.unsaved().keep(&desk.text("chair.luau", "a")).unwrap();
        let file = desk.file();
        fs::write(&file, &damaged).unwrap();
        let (texts, unread) = desk.list();
        let told = &damaged[..damaged.len().min(100)];
        assert!(texts.is_empty(), "{told}");
        assert!(
            unread.len() == 1 && unread[0].contains("damaged"),
            "{told}: {unread:?}"
        );
        assert!(!file.exists(), "{told}");
        // It is said once, and nothing of it is lost.
        assert_eq!(desk.list(), (Vec::new(), Vec::new()));
        assert_eq!(fs::read_to_string(desk.file()).unwrap(), damaged);
    }
}

#[test]
fn a_text_that_is_not_ours_to_read_is_left_as_it_is() {
    let desk = Desk::new();
    desk.unsaved().keep(&desk.text("chair.luau", "a")).unwrap();
    let file = desk.file();
    let is_left = |what: &str| {
        let (texts, unread) = desk.list();
        assert!(texts.is_empty() && unread.len() == 1, "{what}: {unread:?}");
        assert!(fs::symlink_metadata(&file).is_ok(), "{what}");
    };
    fs::set_permissions(&file, Permissions::from_mode(0o666)).unwrap();
    is_left("others can write it");
    fs::set_permissions(&file, Permissions::from_mode(0o600)).unwrap();
    let text = fs::read_to_string(&file).unwrap();
    fs::write(&file, text.replace("version = 1", "version = 2")).unwrap();
    is_left("a later version");
    let elsewhere = desk.root.join("elsewhere");
    fs::write(&elsewhere, text).unwrap();
    fs::remove_file(&file).unwrap();
    symlink(&elsewhere, &file).unwrap();
    is_left("a link");
    fs::remove_file(&file).unwrap();
    fs::create_dir(&file).unwrap();
    is_left("a folder");
}

/// One that knows no such text would take it for a damaged file, and set it aside.
#[test]
fn places_that_are_not_saved_are_left_by_a_kassets_of_before() {
    let desk = Desk::new();
    for (name, version) in [("yard.placed.toml", 2), ("yard.luau", 1)] {
        let text = desk.text(name, "version = 1\n");
        desk.unsaved().keep(&text).unwrap();
        let file = desk.file();
        let kept = fs::read_to_string(&file).unwrap();
        assert!(
            kept.starts_with(&format!("version = {version}\n")),
            "{kept}"
        );
        assert_eq!(desk.list(), (vec![text], Vec::new()), "{name}");
        fs::remove_file(file).unwrap();
    }
}

#[test]
fn there_is_a_limit_to_the_texts() {
    let desk = Desk::new();
    let large = desk.text("large.luau", &"a".repeat((1 << 20) + 1));
    assert!(matches!(
        desk.unsaved().keep(&large),
        Err(NotKept::TooLarge)
    ));
    // Each character is escaped.
    let escaped = desk.text("0.luau", &"\u{1}".repeat(1 << 20));
    desk.unsaved().keep(&escaped).unwrap();
    assert_eq!(desk.list().0, [escaped]);
    for at in 0..200 {
        desk.unsaved()
            .keep(&desk.text(&format!("{at}.luau"), "a"))
            .unwrap();
    }
    let one_more = desk.unsaved().keep(&desk.text("200.luau", "a"));
    assert!(matches!(one_more, Err(NotKept::TooMany)), "{one_more:?}");
    // One that is there can still be typed.
    desk.unsaved().keep(&desk.text("0.luau", "b")).unwrap();
    assert_eq!(desk.list().0.len(), 200);
}
