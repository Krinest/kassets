#![no_main]
//! Runs the bytes as a script, that may ask for itself, and takes its model. They are a helper
//! beside it too: `require("./main")` reaches them as `require("./main.kasset")` does. The parts that
//! its matters break are broken.

use std::fs;
use std::sync::OnceLock;
use std::time::Duration;

use kassets_core::Folder;
use kassets_core::engine::breaks::INSIDE;
use kassets_core::made_of::MadeOf;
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
    let asked = Asked {
        breaks: true,
        ..Asked::default()
    };
    let made = model(&script, &asked, &limits, &stop, &mut files);
    if let Ok(made) = &made {
        break_all(&made.made_of, limits.shapes.clone());
    }
    let errors = [made.err(), run(&script, &limits, &stop).err()];
    for error in errors.into_iter().flatten() {
        assert!(!error.what.is_empty() && !error.what.contains(char::is_control));
    }
});

/// Breaks the shapes that a run kept for it, whatever they are: in pieces, or with a sentence.
fn break_all(made_of: &MadeOf, mut budget: Budget) {
    for (part, breakable) in made_of.breakable.iter().enumerate() {
        let size = made_of.matter(part).and_then(|matter| matter.pieces);
        let (Some(breakable), Some(size)) = (breakable, size) else {
            continue;
        };
        match breakable.shape.broken(size, 1, INSIDE, &mut budget) {
            Ok(broken) => assert!(broken.pieces.iter().all(|piece| piece.volume > 0.0)),
            Err(refusal) if refusal.over_budget => break,
            Err(refusal) => assert!(!refusal.what.is_empty()),
        }
    }
}
