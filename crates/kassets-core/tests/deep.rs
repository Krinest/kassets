//! A project file made to harm: thousands of levels, in every way the parser lets through.

use std::fs;
use std::thread;

use kassets_core::Folder;
use kassets_core::project::{self, FILE, ProjectError};

/// The most the parser takes of names in a key, and of values inside each other.
const MOST: usize = 79;

/// As many names as a key takes, so that each is a level of its own.
fn key() -> String {
    vec!["a"; MOST].join(".")
}

fn inline_tables() -> String {
    let open = format!("{{{} = ", key()).repeat(MOST);
    format!("{open}1{}", "}".repeat(MOST))
}

/// Each way to nest, with all of them at once last: some six thousand levels.
fn files() -> [(&'static str, String); 5] {
    let arrays = format!(
        "{}{}{}",
        "[".repeat(MOST),
        inline_tables(),
        "]".repeat(MOST)
    );
    let mixed = format!("{{{} = [", key()).repeat(MOST / 2);
    let mixed = format!("{mixed}1{}", "]}".repeat(MOST / 2));
    [
        ("headers", format!("[{}]\n{} = 1\n", key(), key())),
        ("inline tables", format!("a = {}\n", inline_tables())),
        ("arrays", format!("a = {arrays}\n")),
        ("arrays and tables", format!("a = {mixed}\n")),
        (
            "all of them",
            format!("[[{}]]\n{} = {arrays}\n", key(), key()),
        ),
    ]
}

/// What `work` gives, done with the stack that `std` gives a thread.
fn as_the_window<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let thread = thread::Builder::new().stack_size(2 << 20);
    thread.spawn(work).unwrap().join().unwrap()
}

#[test]
fn a_project_file_of_thousands_of_levels_is_refused() {
    for (way, text) in files() {
        let home = tempfile::tempdir().unwrap();
        fs::write(home.path().join(FILE), text).unwrap();
        let folder = Folder::open(home.path()).unwrap();
        // Kept in the log: an overflow ends the program without saying which.
        eprintln!("{way}");
        let read = as_the_window(move || project::read(&folder));
        let Err(ProjectError::NotUnderstood(what)) = read else {
            panic!("{way}: {read:?}");
        };
        assert!(what.starts_with("line "), "{way}: {what}");
    }
}
