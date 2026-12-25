//! The large models of the tests, which `tools/measure.sh` opens too, and what is held of the time they
//! take. They are made here: none is a file of the repository.

// Whoever is built with it uses a part of it.
#![allow(dead_code)]

use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::time::Duration;

use kassets_core::glam::{Mat4, Vec2, Vec3};
use kassets_core::model::{Mesh, Part, Surface};
use kassets_core::{Model, glb};

// Five times what CI is expected to take: they are there to see a mistake, not a tenth more. Each is
// to be confirmed by what `holds` writes in the log of CI.

/// To read the five million triangles and make them ready. Expected: 20 s, to be confirmed.
pub const FIVE_MILLION_READ: Duration = Duration::from_secs(100);
/// For the five thousand models to be in the list, and the first one in the picture. Expected: 4 s,
/// to be confirmed.
pub const FIVE_THOUSAND_LISTED: Duration = Duration::from_secs(20);
/// Between two images of the window while a large model is read. Expected: 200 ms, to be confirmed.
pub const BETWEEN_IMAGES: Duration = Duration::from_secs(1);
/// The images that are drawn at least while the five million triangles are read. Expected: some
/// hundreds, to be confirmed.
pub const IMAGES: usize = 20;

/// The squares of [`sheet`] that make five million triangles.
pub const FIVE_MILLION: (u32, u32) = (2_500, 1_000);
pub const TEN_THOUSAND_PARTS: usize = 10_000;
pub const FIVE_THOUSAND_MODELS: usize = 5_000;

/// The triangles of [`STACK`]: one post more would be over the two million that a script may show.
pub const STACK_TRIANGLES: usize = 1_666 * 1_200;
/// And its parts, the one that holds the posts among them.
pub const STACK_PARTS: usize = 1_667;

/// A script at its limits: a post of a hundred boxes, shown as many times as it may be.
pub const STACK: &str = "\
return ka.model({ version = 1, make = function()
    local boxes = {}
    for at = 1, 100 do boxes[at] = ka.box(0.1, 0.01, 0.1):move(0, at * 0.02, 0) end
    local post, posts = ka.part('post', boxes), {}
    for at = 1, 1666 do posts[at] = post:move(at % 40 * 0.2, 0, at // 40 * 0.2) end
    return ka.part('stack', posts)
end })
";

/// Writes a time for whoever reads the log, of a test that passes too, and holds it.
pub fn holds(what: &str, took: Duration, most: Duration) {
    // Not `eprintln!`, which a test that passes keeps for itself.
    let _ = writeln!(io::stderr(), "{what}: {took:.1?}, {most:.1?} at most");
    assert!(took <= most, "{what}: {took:.1?}");
}

/// A flat sheet of squares of a millimetre, two triangles each, in one surface whose corners are
/// shared.
pub fn sheet((across, along): (u32, u32)) -> Model {
    let line = across + 1;
    let corners = 0..line * (along + 1);
    let at = |corner: u32| Vec2::new((corner % line) as f32, (corner / line) as f32) / 1000.0;
    let square = |index: u32| {
        let low = index / across * line + index % across;
        let high = low + line;
        [[low, high, high + 1], [low, high + 1, low + 1]]
    };
    let surface = Surface {
        positions: corners
            .clone()
            .map(|corner| Vec3::new(at(corner).x, 0.0, at(corner).y))
            .collect(),
        normals: vec![Vec3::Y; corners.len()],
        uv_sets: vec![corners.map(at).collect()],
        triangles: (0..across * along).flat_map(square).collect(),
        ..Surface::default()
    };
    of(surface, "sheet", 1)
}

/// So many boxes side by side, each a part of the same mesh of twelve triangles.
pub fn posts(count: usize) -> Model {
    let corner =
        |index: u32| Vec3::from_array([0_u32, 1, 2].map(|axis| ((index >> axis) & 1) as f32));
    let from_middle = |index: u32| corner(index) - Vec3::splat(0.5);
    let surface = Surface {
        positions: (0..8)
            .map(|index| from_middle(index) * Vec3::new(0.05, 1.0, 0.05))
            .collect(),
        normals: (0..8).map(|index| from_middle(index).normalize()).collect(),
        triangles: [
            [0, 4, 6, 2],
            [1, 3, 7, 5],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 2, 3, 1],
            [4, 5, 7, 6],
        ]
        .into_iter()
        .flat_map(|[a, b, c, d]| [[a, b, c], [a, c, d]])
        .collect(),
        ..Surface::default()
    };
    of(surface, "post", count)
}

fn of(surface: Surface, name: &str, count: usize) -> Model {
    let part = |index: usize| {
        let place = Vec3::new((index % 100) as f32, 0.0, (index / 100) as f32) * 0.1;
        let world = Mat4::from_translation(place);
        Part {
            name: name.to_owned(),
            rank: index + 1,
            parent: None,
            local: world,
            world,
            mesh: Some(0),
        }
    };
    Model {
        parts: (0..count).map(part).collect(),
        meshes: vec![Mesh {
            name: String::new(),
            surfaces: vec![surface],
        }],
        ..Model::default()
    }
}

pub fn write(model: &Model, path: &Path) {
    glb::write(model, path, &glb::Options::default()).unwrap();
}

/// Models of one box, a hundred in each folder.
pub fn fill(folder: &Path, count: usize) {
    let first = folder.join("first.glb");
    fs::create_dir_all(folder).unwrap();
    write(&posts(1), &first);
    let bytes = fs::read(&first).unwrap();
    fs::remove_file(&first).unwrap();
    for index in 0..count {
        let boxes = folder.join(format!("boxes{:02}", index / 100));
        if index % 100 == 0 {
            fs::create_dir(&boxes).unwrap();
        }
        fs::write(boxes.join(format!("box{index:04}.glb")), &bytes).unwrap();
    }
}
