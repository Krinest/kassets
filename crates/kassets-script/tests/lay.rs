//! `:lay` in a script: the pattern of a material starts where it says, in the model and in one picture.

mod common;

use std::collections::BTreeMap;

use common::{Project, png};
use kassets_core::Model;
use kassets_core::glam::Vec2;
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
