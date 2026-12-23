//! The facts of a model, as the command line and the window get them.

use std::path::Path;

use kassets_core::facts::Facts;
use kassets_core::model::{Model, Part};
use kassets_core::{Folder, ReadErrorKind, Reading, glam::Mat4};

#[test]
fn paths_that_would_fill_the_memory_are_refused() {
    // Each part under the one before: the paths grow with the square of the depth.
    let parts = (0..10_000).map(|index: usize| Part {
        name: "part".into(),
        rank: 1,
        parent: index.checked_sub(1),
        local: Mat4::IDENTITY,
        world: Mat4::IDENTITY,
        mesh: None,
    });
    let reading = Reading {
        model: Model {
            parts: parts.collect(),
            ..Model::default()
        },
        findings: Vec::new(),
    };
    let folder = Folder::open(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
    let error = Facts::of(Path::new("deep.glb"), &reading, &folder).unwrap_err();
    assert_eq!(error.kind, ReadErrorKind::TooLarge);
}
