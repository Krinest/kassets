#![no_main]
//! Runs the bytes as a script, that may ask for itself.

use std::fs;
use std::sync::OnceLock;
use std::time::Duration;

use kassets_core::Folder;
use kassets_script::{Limits, Stop, run};
use tempfile::TempDir;

static FOLDER: OnceLock<(TempDir, Folder)> = OnceLock::new();

libfuzzer_sys::fuzz_target!(|bytes: &[u8]| {
    let (_, folder) = FOLDER.get_or_init(|| {
        let around = tempfile::tempdir().unwrap();
        let folder = Folder::open(around.path()).unwrap();
        (around, folder)
    });
    let path = folder.root().join("main.luau");
    fs::write(&path, bytes).unwrap();
    // Little of both: what matters here is what a script does, not how long.
    let limits = Limits {
        memory: 32 << 20,
        time: Duration::from_millis(500),
    };
    if let Err(error) = run(folder, &path, 0, &limits, &Stop::default()) {
        assert!(!error.what.is_empty() && !error.what.contains(char::is_control));
    }
});
