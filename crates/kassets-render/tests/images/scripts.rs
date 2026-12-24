//! The demo chair as its script makes it, looked at with the camera of the one that was modelled: the
//! same chair, but for its softness.

use std::fs;
use std::path::Path;

use kassets_core::trust::Runnable;
use kassets_core::{Folder, Limits};
use kassets_render::{Picture, Prepared};
use kassets_script::{Asked, Files, Given, Stop};

use crate::compare;
use crate::model::{chair, draw, three_quarters};

/// The scripts of the documents, beside the textures of the demo.
fn chair_with(settings: &[(&str, Given)]) -> Picture {
    let root = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    let project = tempfile::tempdir().unwrap();
    let copy = |from: &str, to: &str| {
        fs::create_dir_all(project.path().join(to)).unwrap();
        for file in fs::read_dir(root.join(from)).unwrap() {
            let file = file.unwrap();
            fs::copy(file.path(), project.path().join(to).join(file.file_name())).unwrap();
        }
    };
    copy("docs/scripts", "");
    copy("assets/demo/textures", "textures");

    let folder = Folder::open(project.path()).unwrap();
    let script = Runnable::named(&folder, &folder.root().join("chair.luau")).unwrap();
    let settings = settings.iter().cloned();
    let asked = Asked {
        settings: settings
            .map(|(name, value)| (name.to_owned(), value))
            .collect(),
        ..Asked::default()
    };
    let limits = kassets_script::Limits::default();
    let mut files = Files::default();
    let made = kassets_script::model(&script, &asked, &limits, &Stop::default(), &mut files);
    let made = made.unwrap_or_else(|error| panic!("{error}"));
    println!("the script ends in {:?}", made.took);
    let prepared = Prepared::new(&folder, &made.reading.model, &Limits::default());
    assert_eq!(prepared.findings, []);
    draw(&prepared, &three_quarters(chair().bounds, 384, 384))
}

#[test]
fn the_chair_of_a_script_looks_like_the_kept_picture() {
    let picture = chair_with(&[]);
    compare::assert_looks_like_the_kept("scripted", &picture);
}

#[test]
fn the_chair_of_a_script_on_four_legs_looks_like_the_kept_picture() {
    let picture = chair_with(&[("base", Given::Word("legs".into()))]);
    compare::assert_looks_like_the_kept("scripted-legs", &picture);
}
