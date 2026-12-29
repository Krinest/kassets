//! What a picture of a large assembly costs while the camera moves, on the graphics card of this
//! machine: the same as the test `the_pictures_of_a_large_assembly_are_timed`, up to ten thousand
//! pieces. No window is opened. Not a part of what is published.
//!   camera-times [software]

use std::{env, io, process};

use kassets_render::measure::{self, Asked};
use kassets_render::{Driver, Gpu};

fn main() {
    let driver = match env::args().nth(1).as_deref() {
        None => Driver::Card,
        Some("software") => Driver::Software,
        Some(_) => fail("usage: camera-times [software]"),
    };
    let gpu = Gpu::timed(driver).unwrap_or_else(|error| fail(&error.to_string()));
    let folder = tempfile::tempdir().unwrap_or_else(|error| fail(&error.to_string()));
    let asked = Asked {
        counts: &[10, 100, 1_000, 10_000],
        pictures: 20,
        lights: 3,
        // About a window that takes most of a screen.
        size: (1600, 1000),
    };
    let measured = measure::assemblies(&gpu, folder.path(), &asked, &mut io::stdout());
    if let Err(error) = measured {
        fail(&error);
    }
}

fn fail(what: &str) -> ! {
    eprintln!("camera-times: {what}");
    process::exit(1)
}
