//! A TOML file made to harm: thousands of levels, or too many bytes. The project file, and those
//! Kassets keeps for itself.

use std::fs;
use std::io;
use std::path::PathBuf;
use std::thread;

use kassets_core::Folder;
use kassets_core::categories::{Categories, Rules};
use kassets_core::folder::FolderError;
use kassets_core::project::{self, FILE, ProjectError};
use kassets_core::settings::{Channel, Settings};
use kassets_core::state;

/// The most the parser takes of names in a key, and of values inside each other.
const MOST: usize = 79;

/// As many names as a key takes, so that each is a level of its own.
fn key() -> String {
    vec!["a"; MOST].join(".")
}

/// `count` inline tables inside each other, each under a long key.
fn inline_tables(count: usize) -> String {
    let open = format!("{{{} = ", key()).repeat(count);
    format!("{open}1{}", "}".repeat(count))
}

/// Deep, and still reasonable: some 160 levels.
fn reasonable_files() -> [(&'static str, String); 2] {
    let arrays = format!(
        "{}{}{}",
        "[".repeat(MOST - 1),
        inline_tables(1),
        "]".repeat(MOST - 1)
    );
    [
        ("headers", format!("[{}]\n{} = 1\n", key(), key())),
        ("arrays", format!("a = {arrays}\n")),
    ]
}

/// Each way to nest too deep within what the parser takes. The first three hold some thousands of
/// levels.
fn deep_files() -> [(&'static str, String); 4] {
    let lists = format!("{{{} = [", key()).repeat(3);
    let lists = format!("{lists}1{}", "]}".repeat(3));
    let mixed = format!("{{{} = [", key()).repeat(MOST / 2);
    let mixed = format!("{mixed}1{}", "]}".repeat(MOST / 2));
    let all = format!("[[{}]]\n{} = [{}]\n", key(), key(), inline_tables(MOST - 1));
    [
        ("inline tables", format!("a = {}\n", inline_tables(MOST))),
        ("all of them", all),
        ("arrays and tables", format!("a = {mixed}\n")),
        ("lists and names", format!("a = {lists}\n")),
    ]
}

/// What `work` gives, done with a small stack: the one of a background thread on some systems.
fn on_a_small_stack<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let thread = thread::Builder::new().stack_size(512 << 10);
    thread.spawn(work).unwrap().join().unwrap()
}

/// Each way to nest, far past what the parser takes.
fn refused_files() -> [(&'static str, String); 4] {
    let deep = 100_000;
    let names = vec!["a"; deep].join(".");
    [
        ("a header", format!("[{names}]\n")),
        ("a key", format!("{names} = 1\n")),
        ("arrays", format!("a = {}\n", "[".repeat(deep))),
        ("inline tables", format!("a = {}\n", "{b = ".repeat(deep))),
    ]
}

#[test]
fn a_file_too_deep_is_refused() {
    let past = refused_files().map(|(way, text)| (way, text, "line 1: "));
    let within =
        deep_files().map(|(way, text)| (way, text, "too many values are inside each other"));
    for (way, text, said) in past.into_iter().chain(within) {
        let home = tempfile::tempdir().unwrap();
        fs::write(home.path().join(FILE), &text).unwrap();
        let folder = Folder::open(home.path()).unwrap();
        // Kept in the log: an overflow ends the program without saying which.
        eprintln!("{way}");
        let read = on_a_small_stack(move || project::read(&folder));
        let Err(ProjectError::NotUnderstood(what)) = read else {
            panic!("{way}: {read:?}");
        };
        assert!(what.starts_with(said), "{way}: {what}");

        // Written by hand: it is said and left.
        let settings = home.path().join("settings.toml");
        fs::write(&settings, &text).unwrap();
        let path = settings.clone();
        let read = on_a_small_stack(move || Settings::read(&path));
        assert_eq!(
            read.expect_err(way).kind(),
            io::ErrorKind::InvalidData,
            "{way}"
        );
        assert!(fs::read_to_string(&settings).unwrap() == text, "{way}");

        // Written by nobody: it is set aside.
        let kept = home.path().join("state.toml");
        fs::write(&kept, &text).unwrap();
        let path = kept.clone();
        let read = on_a_small_stack(move || state::last_folder(&path));
        assert_eq!(
            read.expect_err(way).kind(),
            io::ErrorKind::InvalidData,
            "{way}"
        );
        let aside = fs::read_to_string(home.path().join("state.toml.damaged")).unwrap();
        assert!(aside == text && !kept.exists(), "{way}");
    }
}

#[test]
fn a_usual_file_is_read_as_before() {
    let home = tempfile::tempdir().unwrap();
    let text = "# mine\n[categories]\n\"chairs/\" = \"Seats\" # why\n\n[views]\nfront = 1\n";
    fs::write(home.path().join(FILE), text).unwrap();
    let folder = Folder::open(home.path()).unwrap();
    let rules = on_a_small_stack(move || project::read(&folder)).unwrap();
    assert_eq!(rules.iter().collect::<Vec<_>>(), [("chairs/", "Seats")]);

    for (way, text) in reasonable_files() {
        fs::write(home.path().join(FILE), &text).unwrap();
        let folder = Folder::open(home.path()).unwrap();
        eprintln!("{way}");
        let read = on_a_small_stack(move || project::read(&folder));
        assert_eq!(read.expect(way), Rules::default(), "{way}");

        let settings = home.path().join("settings.toml");
        fs::write(&settings, &text).unwrap();
        let path = settings.clone();
        on_a_small_stack(move || {
            let mut settings = Settings::read(&path)?;
            settings.set_channel(Channel::Next);
            settings.write(&path)?;
            assert_eq!(Settings::read(&path)?.channel()?, Some(Channel::Next));
            Ok::<_, io::Error>(())
        })
        .expect(way);
    }
}

#[test]
fn a_project_file_of_more_than_8_mib_is_not_read() {
    let home = tempfile::tempdir().unwrap();
    let text = format!("#{}", " ".repeat(8 << 20));
    fs::write(home.path().join(FILE), text).unwrap();
    let read = project::read(&Folder::open(home.path()).unwrap());
    let large = matches!(
        read,
        Err(ProjectError::Unreadable(FolderError::TooLarge { .. }))
    );
    assert!(large, "{read:?}");
}

#[test]
fn a_refused_project_file_is_left_as_it_is() {
    let home = tempfile::tempdir().unwrap();
    let file = home.path().join(FILE);
    let folder = Folder::open(home.path()).unwrap();
    let models = vec![PathBuf::from("chairs/a.glb")];
    let categories = Categories::new(folder.root(), models, Rules::default());
    let change = categories.rename("Chairs", "Seats").unwrap();
    for (way, text) in refused_files().into_iter().chain(deep_files()) {
        fs::write(&file, &text).unwrap();
        let folder = Folder::open(home.path()).unwrap();
        let change = change.clone();
        eprintln!("{way}");
        let kept = on_a_small_stack(move || project::keep(&folder, &change));
        let Err(ProjectError::NotUnderstood(_)) = kept else {
            panic!("{way}: {kept:?}");
        };
        assert!(fs::read_to_string(&file).unwrap() == text, "{way}");
        assert_eq!(fs::read_dir(home.path()).unwrap().count(), 1, "{way}");
    }
}
