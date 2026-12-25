//! The thumbnail of the demo chair, made as a window has it made.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use kassets_core::{Folder, Limits};
use kassets_render::thumbnails::{HEIGHT, VERSION, WIDTH};
use kassets_render::{Picture, Thumbnail, Thumbnails};

use crate::compare::Difference;
use crate::gpu;
use crate::model::{chair, draw, three_quarters};

/// Of the slowest machine: the first picture of a device takes some ten seconds on CI.
const TOO_LONG: Duration = Duration::from_secs(300);

/// A window that has the chair in sight, and no device yet.
struct Window {
    thumbnails: Thumbnails,
    woken: Receiver<()>,
    chair: PathBuf,
}

impl Window {
    fn new(cache: &Path) -> Self {
        let demo =
            Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../assets/demo");
        let folder = Folder::open(&demo).unwrap();
        let chair = folder.root().join("chair.glb");
        let (wake, woken) = mpsc::channel();
        let wake = move || {
            let _ = wake.send(());
        };
        let cache = Some(cache.to_owned());
        let thumbnails = Thumbnails::new(cache, Limits::default(), wake).unwrap();
        thumbnails.open(&folder);
        thumbnails.in_sight(std::slice::from_ref(&chair));
        Self {
            thumbnails,
            woken,
            chair,
        }
    }

    fn picture(&self) -> Picture {
        loop {
            self.woken.recv_timeout(TOO_LONG).expect("no thumbnail");
            match self.thumbnails.get(&self.chair) {
                Some(Thumbnail::Picture(picture)) => return (*picture).clone(),
                Some(Thumbnail::Unshown { what, .. }) => panic!("it is not shown: {what}"),
                // It only begins.
                None => {}
            }
        }
    }
}

#[test]
fn a_thumbnail_is_the_usual_picture_and_is_found_again_without_a_device() {
    let home = tempfile::tempdir().unwrap();
    let gpu = gpu();
    let window = Window::new(home.path());
    let start = Instant::now();
    window.thumbnails.draw_with(Some((&gpu.device, &gpu.queue)));
    let made = window.picture();
    println!("the first thumbnail is there after {:?}", start.elapsed());
    drop(window);

    let prepared = chair();
    let usual = draw(&prepared, &three_quarters(prepared.bounds, WIDTH, HEIGHT));
    let difference = Difference::between(&usual, &made).unwrap();
    println!("against the usual picture: {difference}");
    assert!(difference.is_tolerated(), "{difference}");

    let kept = home.path().join(VERSION.to_string());
    let files: Vec<_> = fs::read_dir(kept).unwrap().map(Result::unwrap).collect();
    assert_eq!(files.len(), 1);
    println!("it takes {} bytes", files[0].metadata().unwrap().len());

    let start = Instant::now();
    let found = Window::new(home.path()).picture();
    println!("it is found again in {:?}", start.elapsed());
    let moved = usual.rgba.iter().zip(&found.rgba);
    let moved: u64 = moved.map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
    let moved = moved as f64 / usual.rgba.len() as f64;
    println!("a channel moved by {moved:.2} once kept");
    assert!(moved < 2.0, "{moved}");
}

#[test]
fn a_thumbnail_waits_for_the_device_that_replaces_a_lost_one() {
    let home = tempfile::tempdir().unwrap();
    let window = Window::new(home.path());
    let lost = gpu();
    lost.device.destroy();
    window
        .thumbnails
        .draw_with(Some((&lost.device, &lost.queue)));
    let end = Instant::now() + Duration::from_secs(5);
    let left = || end.saturating_duration_since(Instant::now());
    while window.woken.recv_timeout(left()).is_ok() {
        let early = window.thumbnails.get(&window.chair);
        assert_eq!(early, None, "it was drawn, or given up");
    }
    window.thumbnails.draw_with(None);
    let new = gpu();
    window.thumbnails.draw_with(Some((&new.device, &new.queue)));
    window.picture();
}

/// The thumbnails kept by the users are only made again when their version changes. When this fails,
/// a kept picture was replaced: raise `VERSION`, and write both here.
#[test]
fn a_new_look_has_a_new_version() {
    const LOOK: (u32, u64) = (2, 0x3c0e706416a1b87b);
    let kept = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("tests/images/kept");
    let files = ["chair.png", "materials.png"].map(|file| fs::read(kept.join(file)).unwrap());
    let hash = files
        .iter()
        .flatten()
        .fold(0xcbf2_9ce4_8422_2325, |hash: u64, &byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    assert!(
        (VERSION, hash) == LOOK,
        "it is now ({VERSION}, {hash:#018x})"
    );
}
