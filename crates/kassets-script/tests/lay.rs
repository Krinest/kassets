//! `:lay` in a script: the pattern of a material starts where it says, in the model and in one picture.

mod common;

use std::collections::BTreeMap;

use common::{Project, png};
use kassets_core::Model;
use kassets_core::glam::{Vec2, Vec3};
use kassets_core::layout::Picture;
use kassets_script::Asked;

/// A plank as long as asked, `lay` being what is done to it, and its one picture.
fn plank(lay: &str, long: f32) -> (Model, Picture) {
    let script = format!(
        "local wood = ka.material('wood', {{ texture = {{ color = './wood.png' }}, pattern = 0.25 }})
return ka.model({{
	version = 1,
	picture = {{ density = 128 }},
	settings = {{ ka.length('long', 1, {{ min = 0.5, max = 3 }}) }},
	make = function(s)
		return ka.part('plank', {{ ka.box(s.long, 0.03, 0.2){lay}:paint(wood) }})
	end,
}})"
    );
    let project = Project::new(&[("main.kasset", &script)]);
    project.write("wood.png", &png(16, 16));
    let asked = Asked {
        typed: BTreeMap::from([("long".to_owned(), long.to_string())]),
        ..Asked::default()
    };
    let (made, _) = project.model_with("main.kasset", &asked);
    let made = made.unwrap_or_else(|error| panic!("{lay}: {error}"));
    let asked = made.picture.expect("the script asks for a picture");
    let model = made.reading.model;
    let picture = Picture::of(&model, asked, &made.signs);
    (model, picture)
}

/// The rectangle of each island, in metres: how a material is painted in one picture.
fn is_there(picture: &Picture, low: [f32; 2], high: [f32; 2]) -> bool {
    let [low, high] = [low, high].map(Vec2::from);
    let mut islands = picture.islands.iter();
    islands.any(|it| it.low.distance(low) < 1e-5 && it.high.distance(high) < 1e-5)
}

#[test]
fn one_picture_is_painted_from_where_the_pattern_starts() {
    for long in [1.0, 1.7] {
        let at = "at = { -s.long / 2, 0.015, 0.1 }";
        let (_, plain) = plank("", long);
        let half = long / 2.0;
        assert!(is_there(&plain, [-half, -0.1], [half, 0.1]), "{long}");

        let (_, laid) = plank(&format!(":lay({{ {at} }})"), long);
        assert!(
            is_there(&laid, [0.0, -0.2], [long, 0.0]),
            "{long}: {laid:?}"
        );

        // Its grain goes across: what was along U is along V.
        let (_, turned) = plank(&format!(":lay({{ {at}, turn = 90 }})"), long);
        assert!(
            is_there(&turned, [0.0, 0.0], [0.2, long]),
            "{long}: {turned:?}"
        );
        assert!(turned.layout.is_ok());
    }
}

/// The row of walls of the document, seen from the front and from above.
#[test]
fn three_walls_go_on() {
    let document = include_str!("../../../docs/scripts.md");
    let mut examples = document.split("```lua\n").skip(1);
    let example = examples.find(|it| it.contains("the left end of the first"));
    let (script, _) = example.unwrap().split_once("```").unwrap();
    let project = Project::new(&[("main.kasset", script)]);
    project.write("brick.png", &png(16, 16));
    let made = project.model("main.kasset");
    let model = made.unwrap_or_else(|error| panic!("{error}")).reading.model;

    // Where the picture is read at a place of the wall of that name, on the side that looks that way.
    let read = |name: &str, way: Vec3, at: Vec3| {
        let part = model.parts.iter().find(|part| part.name == name).unwrap();
        let surface = &model.meshes[part.mesh.unwrap()].surfaces[0];
        let map = &model.materials[surface.material.unwrap()].base_color_map;
        let place = map.as_ref().unwrap().uv_transform;
        let mut corners = 0..surface.positions.len();
        let found = corners.find(|&corner| {
            let there = part.world.transform_point3(surface.positions[corner]);
            there.distance(at) < 1e-4 && surface.normals[corner].dot(way) > 0.99
        });
        let found = found.unwrap_or_else(|| panic!("{name} has nothing at {at}, {way}"));
        place.transform_point2(surface.uv_sets[0][found])
    };
    for (left, right, x) in [("w1", "w2", 1.0), ("w2", "w3", 1.5)] {
        for (way, y, z) in [
            (Vec3::Z, 0.0, 0.1),
            (Vec3::Z, 0.8, 0.1),
            (Vec3::Y, 0.8, 0.1),
            (Vec3::Y, 0.8, -0.1),
        ] {
            let at = Vec3::new(x, y, z);
            let [one, other] = [left, right].map(|name| read(name, way, at));
            assert!(one.distance(other) < 1e-4, "{at}, {way}: {one}, {other}");
        }
        // As far from the first end as the walls are long: none of them is stretched.
        let along = read(right, Vec3::Z, Vec3::new(x, 0.0, 0.1)).x;
        assert!((along - x / 0.4).abs() < 1e-4, "{x}: {along}");
    }
}

#[test]
fn a_shape_is_laid_and_nothing_else_of_it_changes() {
    let (plain, _) = plank("", 1.0);
    let (laid, _) = plank(":lay({ at = { -0.5, 0.015, 0.1 }, turn = 30 })", 1.0);
    let [plain, laid] = [&plain, &laid].map(|model| &model.meshes[0].surfaces[0]);
    assert_eq!(laid.positions, plain.positions);
    assert_eq!(laid.normals, plain.normals);
    assert_eq!(laid.triangles, plain.triangles);
    assert_ne!(laid.uv_sets, plain.uv_sets);
}
