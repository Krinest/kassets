//! A project file made to harm: thousands of levels, or too many bytes.

use std::fs;
use std::path::PathBuf;
use std::thread;

use kassets_core::Folder;
use kassets_core::categories::{Categories, Rules};
use kassets_core::folder::FolderError;
use kassets_core::project::{self, FILE, ProjectError};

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

/// Each way to nest within what the parser takes. The last three hold some six thousand levels.
fn files() -> [(&'static str, String); 5] {
    let arrays = format!(
        "{}{}{}",
        "[".repeat(MOST - 1),
        inline_tables(1),
        "]".repeat(MOST - 1)
    );
    let mixed = format!("{{{} = [", key()).repeat(MOST / 2);
    let mixed = format!("{mixed}1{}", "]}".repeat(MOST / 2));
    let all = format!("[[{}]]\n{} = [{}]\n", key(), key(), inline_tables(MOST - 1));
    [
        ("headers", format!("[{}]\n{} = 1\n", key(), key())),
        ("arrays", format!("a = {arrays}\n")),
        ("arrays and tables", format!("a = {mixed}\n")),
        ("inline tables", format!("a = {}\n", inline_tables(MOST))),
        ("all of them", all),
    ]
}

/// What `work` gives, done with the stack that `std` gives a thread.
fn as_the_window<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let thread = thread::Builder::new().stack_size(2 << 20);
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
fn a_project_file_of_thousands_of_levels_is_refused() {
    for (way, text) in refused_files() {
        let home = tempfile::tempdir().unwrap();
        fs::write(home.path().join(FILE), text).unwrap();
        let folder = Folder::open(home.path()).unwrap();
        // Kept in the log: an overflow ends the program without saying which.
        eprintln!("{way}");
        let read = as_the_window(move || project::read(&folder));
        let Err(ProjectError::NotUnderstood(what)) = read else {
            panic!("{way}: {read:?}");
        };
        assert!(what.starts_with("line 1: "), "{way}: {what}");
    }
}

#[test]
fn a_project_file_as_deep_as_the_parser_takes_is_read() {
    for (way, text) in files() {
        let home = tempfile::tempdir().unwrap();
        fs::write(home.path().join(FILE), text).unwrap();
        let folder = Folder::open(home.path()).unwrap();
        eprintln!("{way}");
        let read = as_the_window(move || project::read(&folder));
        assert_eq!(read.expect(way), Rules::default(), "{way}");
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
    for (way, text) in refused_files() {
        fs::write(&file, &text).unwrap();
        let folder = Folder::open(home.path()).unwrap();
        let change = change.clone();
        eprintln!("{way}");
        let kept = as_the_window(move || project::keep(&folder, &change));
        let Err(ProjectError::NotUnderstood(_)) = kept else {
            panic!("{way}: {kept:?}");
        };
        assert!(fs::read_to_string(&file).unwrap() == text, "{way}");
        assert_eq!(fs::read_dir(home.path()).unwrap().count(), 1, "{way}");
    }
}
