//! What a picture of a large assembly costs while the camera moves: how long, and what it asks of the
//! card. It is alone in its file, so in its process: another test would take the processor from it.
//!
//! No time makes it fail. The software driver of CI says what the processor does; what a card does
//! is said by the example `camera-times`, built with the binary (see docs/window.md, Large models).

use std::io;

use kassets_render::measure::{self, Asked};
use kassets_render::{Driver, Gpu};

#[test]
fn the_pictures_of_a_large_assembly_are_timed() {
    timed(&[10, 100, 1_000]);
}

#[test]
#[ignore = "it lasts for minutes without a card, and is run when its figures are asked for"]
fn the_pictures_of_the_largest_assembly_are_timed() {
    timed(&[10_000]);
}

fn timed(counts: &[usize]) {
    let folder = tempfile::tempdir().unwrap();
    let gpu = Gpu::timed(Driver::Software).expect("the tests need lavapipe");
    let asked = Asked {
        counts,
        pictures: 4,
        lights: 1,
        // Small: the software driver takes its time over each pixel, and says nothing of a card.
        size: (640, 400),
    };
    // Not `eprintln!`, which a test that passes keeps for itself.
    let measured = measure::assemblies(&gpu, folder.path(), &asked, &mut io::stderr());
    let measured = measured.unwrap_or_else(|error| panic!("{error}"));
    let made: Vec<_> = measured.iter().map(|it| (it.count, it.different)).collect();
    let all = counts
        .iter()
        .flat_map(|&count| [(count, false), (count, true)]);
    assert_eq!(made, all.collect::<Vec<_>>(), "not all were measured");
    for it in &measured {
        assert_eq!(it.pieces, it.count, "{it:?}");
        // One in three is glass, each drawn alone: twice, or four times where its back is seen too. The
        // pieces of the two other meshes are drawn together, for their depth then for their light.
        let glass = (it.count + 1) / 3;
        if it.different {
            assert!(it.draws >= it.count, "{it:?}");
        } else {
            assert!(it.draws <= 2 * 2 + 4 * glass, "{it:?}");
        }
        if it.count >= 1_000 {
            assert!(it.near_draws < it.draws, "{it:?}");
            assert!(it.near_triangles < it.triangles / 2, "{it:?}");
        }
        // The pieces of one mesh and one material are drawn together in the maps of the light.
        let meshes = if it.different { it.count } else { 3 };
        assert_eq!(it.map_draws, meshes, "{it:?}");
        assert!(it.exact, "{it:?}");
    }
}
