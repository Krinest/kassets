#![no_main]
//! Runs the bytes as a script, that may ask for itself, and takes its model. They are a helper
//! beside it too: `require("./main")` reaches them as `require("./main.kasset")` does.

use std::fs;
use std::sync::OnceLock;
use std::time::Duration;

use kassets_core::Folder;
use kassets_core::solids::Budget;
use kassets_core::trust::Runnable;
use kassets_script::{Asked, Files, Limits, Stop, model, run};
use tempfile::TempDir;

static FOLDER: OnceLock<(TempDir, Folder)> = OnceLock::new();

libfuzzer_sys::fuzz_target!(|bytes: &[u8]| {
    let (_, folder) = FOLDER.get_or_init(|| {
        let around = tempfile::tempdir().unwrap();
        let folder = Folder::open(around.path()).unwrap();
        (around, folder)
    });
    let path = folder.root().join("main.kasset");
    fs::write(&path, bytes).unwrap();
    fs::write(path.with_extension("luau"), bytes).unwrap();
    // Little of both: what matters here is what a script does, not how long.
    let limits = Limits {
        memory: 32 << 20,
        time: Duration::from_millis(500),
        shapes: Budget {
            triangles: 50_000,
            bytes: 64 << 20,
        },
        shown: 200_000,
    };
    let script = Runnable::named(folder, &path).unwrap();
    let stop = Stop::default();
    let mut files = Files::default();
    let made = model(&script, &Asked::default(), &limits, &stop, &mut files);
    let errors = [made.err(), run(&script, &limits, &stop).err()];
    for error in errors.into_iter().flatten() {
        assert!(!error.what.is_empty() && !error.what.contains(char::is_control));
    }
});
