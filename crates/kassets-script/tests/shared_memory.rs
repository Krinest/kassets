//! What the models of the settings that share a picture hold, once kept for their distances: see
//! docs/one-picture.md. Alone in its file: it counts the bytes of the whole process.

use std::alloc::{GlobalAlloc, Layout, System};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use kassets_core::Folder;
use kassets_core::layout::Asked as Wanted;
use kassets_core::solids::Detail;
use kassets_core::trust::Runnable;
use kassets_script::{Asked, Files, Given, Limits, Shared, Stop};

/// The bytes that are allocated now.
static LIVE: AtomicUsize = AtomicUsize::new(0);

struct Counting;

// SAFETY: every call is handed to the system allocator, which is what a global allocator must do;
// the counts only follow its answers.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller gives the layout rules of `alloc`.
        let at = unsafe { System.alloc(layout) };
        if !at.is_null() {
            LIVE.fetch_add(layout.size(), Ordering::Relaxed);
        }
        at
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
        // SAFETY: `at` was given by `alloc` with this layout.
        unsafe { System.dealloc(at, layout) }
    }

    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        // SAFETY: `at` was given by `alloc` with this layout, and the size is the caller's.
        let moved = unsafe { System.realloc(at, layout, size) };
        if !moved.is_null() {
            LIVE.fetch_add(size, Ordering::Relaxed);
            LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
        }
        moved
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// 17 runs of the demo chair: as written, and 16 widths. The bytes that the shared picture holds,
/// without their models and with them.
#[test]
fn what_the_models_of_seventeen_runs_hold() {
    let folder = Folder::open(&root().join("assets/demo")).unwrap();
    let runnable = Runnable::named(&folder, &folder.root().join("chair.kasset")).unwrap();
    let limits = Limits {
        time: Duration::from_secs(60),
        ..Limits::default()
    };
    let run = |asked: &Asked| {
        let mut files = Files::default();
        kassets_script::model(&runnable, asked, &limits, &Stop::default(), &mut files)
    };
    // From 0.42 to 0.70 m: the limits of the setting.
    let sharing: Vec<BTreeMap<String, Given>> = (0..16)
        .map(|at| {
            let width = 0.42 + 0.28 * f64::from(at) / 15.0;
            [("width".to_owned(), Given::Number(width))].into()
        })
        .collect();
    let wanted = Wanted {
        density: 512,
        distances: None,
    };
    let held = |keep: bool| {
        let before = LIVE.load(Ordering::Relaxed);
        let shared = if keep {
            Shared::with_models(wanted, &sharing, Detail::Fine, run)
        } else {
            Shared::of(wanted, &sharing, Detail::Fine, run)
        };
        let after = LIVE.load(Ordering::Relaxed);
        assert!(shared.picture.layout.is_ok(), "{:?}", shared.picture.layout);
        (after - before, shared)
    };
    let (islands, shared) = held(false);
    drop(shared);
    let (models, shared) = held(true);
    println!(
        "17 runs of the demo chair: {islands} bytes without their models, {models} with them, \
         {} by model",
        models.saturating_sub(islands) / 17
    );
    assert!(models > islands);
    drop(shared);
}
