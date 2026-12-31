//! A piece of a model that touches nothing: a handle beside its drawer, the ring of a key beside its
//! shank. What is looked at is the shape and not the part, and only when the project asks.

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use kassets_core::changes::Given;
use kassets_core::facts::{Facts, Memory};
use kassets_core::glam::{Mat4, Vec3};
use kassets_core::layout::Signs;
use kassets_core::limits::{Kind, Measures, ModelLimits, has};
use kassets_core::made_of::{MadeOf, Source};
use kassets_core::model::{Mesh, Model, Part, Surface};
use kassets_core::project;
use kassets_core::solids::Detail;
use kassets_core::{Finding, FindingKind, Folder, Reading};
use tempfile::TempDir;

const LIMIT: &str = "[limits]\napart = 0.002\n";

/// A box between two corners, its eight corners shared by its twelve triangles.
fn block(min: [f32; 3], max: [f32; 3]) -> Surface {
    let (min, max) = (Vec3::from(min), Vec3::from(max));
    let corner = |at: u32| {
        let pick = |bit: u32, low: f32, high: f32| if at & bit == 0 { low } else { high };
        Vec3::new(
            pick(1, min.x, max.x),
            pick(2, min.y, max.y),
            pick(4, min.z, max.z),
        )
    };
    let positions: Vec<Vec3> = (0..8).map(corner).collect();
    let middle = (min + max) / 2.0;
    let normals = positions.iter().map(|at| (*at - middle).normalize());
    Surface {
        normals: normals.collect(),
        positions,
        triangles: vec![
            [0, 4, 6],
            [0, 6, 2],
            [1, 3, 7],
            [1, 7, 5],
            [0, 1, 5],
            [0, 5, 4],
            [2, 6, 7],
            [2, 7, 3],
            [0, 2, 3],
            [0, 3, 1],
            [4, 5, 7],
            [4, 7, 6],
        ],
        ..Surface::default()
    }
}

/// Each part has a mesh of its own, with these shapes, where the model is.
fn model(parts: Vec<(&str, Vec<Surface>)>) -> Model {
    let mut model = Model::default();
    for (name, surfaces) in parts {
        model.parts.push(Part {
            name: name.into(),
            rank: 1,
            parent: None,
            local: Mat4::IDENTITY,
            world: Mat4::IDENTITY,
            mesh: Some(model.meshes.len()),
            volume: None,
        });
        model.meshes.push(Mesh {
            name: String::new(),
            surfaces,
        });
    }
    model
}

/// A drawer of 40 cm, its front at 20 cm along Z.
fn drawer() -> Surface {
    block([-0.2, 0.0, -0.2], [0.2, 0.15, 0.2])
}

/// A handle of 2 cm, so far in front of the drawer.
fn handle(gap: f32) -> Surface {
    block([-0.05, 0.06, 0.2 + gap], [0.05, 0.08, 0.22 + gap])
}

fn project(toml: &str) -> TempDir {
    let project = tempfile::tempdir().unwrap();
    fs::write(project.path().join("kassets.toml"), toml).unwrap();
    project
}

/// What goes over the limits of this project, for a model of this category, given by its key.
fn judged(toml: &str, category: Option<&str>, model: Model) -> Vec<Finding> {
    let project = project(toml);
    let folder = Folder::open(project.path()).unwrap();
    let limits = project::limits(&folder).unwrap().of(category);
    judged_by(&limits, &folder, model)
}

fn judged_by(limits: &ModelLimits, folder: &Folder, model: Model) -> Vec<Finding> {
    let reading = Reading {
        model,
        findings: Vec::new(),
    };
    let file = Path::new("drawer.glb");
    let facts = Facts::of(file, &reading, folder).unwrap();
    let over = limits.judge(
        file,
        &facts,
        &reading.model,
        folder,
        &Signs::new(),
        Memory::default,
    );
    // The window judges what was measured before, once its project asks for it.
    let mut measures = Measures::of(&reading.model, folder, Memory::default());
    measures.measure_apart(&reading.model, &facts);
    assert_eq!(limits.judge_measured(file, &facts, &measures), over);
    over
}

/// The part and the sentence of each.
fn said(findings: &[Finding]) -> Vec<(&str, &str)> {
    let said = findings.iter().map(|finding| {
        assert_eq!(finding.kind, FindingKind::OverLimit, "{finding:?}");
        let object = finding.object.as_deref().unwrap_or_default();
        (object, finding.what.as_str())
    });
    said.collect()
}

/// The name, the category, the line, what it says and what the model has, in millimetres.
#[track_caller]
fn limit_of(finding: &Finding) -> (&str, Option<&str>, usize, f64, f64) {
    let limit = finding.limit.as_ref().unwrap();
    let [value, has] = [&limit.value, &limit.has].map(|it| it.as_f64().unwrap() * 1000.0);
    let category = limit.category.as_deref();
    (limit.name, category, limit.line, value, has.round())
}

#[test]
fn a_handle_that_floats_is_said() {
    // Two shapes of one part, that share no point.
    let found = judged(
        LIMIT,
        None,
        model(vec![("drawer", vec![drawer(), handle(0.005)])]),
    );
    let what = "a piece of the part \"drawer\" is 5 mm away from the rest of it, 2 mm at most";
    assert_eq!(said(&found), [("drawer", what)]);
    assert!(found[0].kind.is_error());
    assert_eq!(limit_of(&found[0]), ("apart", None, 2, 2.0, 5.0));
    assert_eq!(found[0].place, "kassets.toml:2");

    // In two parts, the nearest is named.
    let two = model(vec![
        ("drawer", vec![drawer()]),
        ("handle", vec![handle(0.005)]),
    ]);
    let found = judged(LIMIT, None, two);
    let what = "a piece of the part \"handle\" is 5 mm away from the part \"drawer\", 2 mm at most";
    assert_eq!(said(&found), [("handle", what)]);

    // On its drawer, or nearer than the limit, it holds.
    for gap in [0.0, 0.0015] {
        let model = model(vec![("drawer", vec![drawer(), handle(gap)])]);
        assert_eq!(judged(LIMIT, None, model), [], "{gap}");
    }
    // What shares its points with the rest is of the same piece, whatever its part: a drawer cut in
    // two by its materials.
    let [mut front, mut back] = [drawer(), drawer()];
    front.triangles.truncate(6);
    back.triangles.drain(..6);
    let cut = model(vec![("drawer", vec![front]), ("back", vec![back])]);
    assert_eq!(judged("[limits]\napart = 0\n", None, cut), []);
}

#[test]
fn two_pieces_that_would_have_the_same_line_say_where_they_are() {
    // Two studs of one part, as far from the drawer on each side of it, and a third one farther.
    let stud = |min: f32| block([min, 0.05, -0.01], [min + 0.02, 0.07, 0.01]);
    let studs = vec![drawer(), stud(-0.225), stud(0.205)];
    let line = |place: &str, far: u32| {
        format!(
            "a piece of the part \"drawer\"{place} is {far} mm away from the rest of it, 2 mm at most"
        )
    };
    let left = line(", around (-0.215, 0.06, 0),", 5);
    let right = line(", around (0.215, 0.06, 0),", 5);
    let found = judged(LIMIT, None, model(vec![("drawer", studs.clone())]));
    assert_eq!(said(&found), [("drawer", &*left), ("drawer", &*right)]);

    // One that its words tell from the others says no more.
    let above = block([-0.01, 0.16, -0.01], [0.01, 0.18, 0.01]);
    let all = [studs.clone(), vec![above]].concat();
    let found = judged(LIMIT, None, model(vec![("drawer", all)]));
    let other = line("", 10);
    let wanted = [&*left, &*right, &*other].map(|it| ("drawer", it));
    assert_eq!(said(&found), wanted);

    // In a model that is placed twice, each has its line, with how many places it is in.
    let mut parts: Vec<Placed> = vec![("room", None, Vec::new(), Some(0))];
    for name in ["one", "two"] {
        parts.push((name, Some(0), studs.clone(), Some(1)));
    }
    let (mut placed, made_of) = room(parts);
    placed.parts[2].world = Mat4::from_translation(Vec3::X * 2.0);
    let found = judged_in_room(placed, &made_of);
    let of_room = |line: &str| line.replace("\"drawer\"", "\"room/one\"");
    let [left, right] = [left, right].map(|line| of_room(&line));
    assert_eq!(said(&found), [("room/one", &*left), ("room/one", &*right)]);
    assert_eq!([found[0].count, found[1].count], [2, 2]);
}

#[test]
fn what_touches_through_another_holds() {
    // The handle is 1 cm from the drawer, and on its front, which is on the drawer.
    let front = block([-0.2, 0.0, 0.2], [0.2, 0.15, 0.21]);
    let through = model(vec![
        ("drawer", vec![drawer()]),
        ("front", vec![front]),
        ("handle", vec![handle(0.01)]),
    ]);
    assert_eq!(judged(LIMIT, None, through), []);

    // A peg that goes into the drawer: their surfaces cross.
    let peg = block([-0.01, 0.1, 0.15], [0.01, 0.12, 0.3]);
    let into = model(vec![("drawer", vec![drawer()]), ("peg", vec![peg])]);
    assert_eq!(judged(LIMIT, None, into), []);

    // The head of a screw sunk in a wall, whose surfaces do not cross: it is inside.
    let wall = block([-0.5, 0.0, 0.0], [0.5, 1.0, 0.2]);
    let head = |z: f32| block([-0.01, 0.5, z], [0.01, 0.52, z + 0.01]);
    let sunk = model(vec![
        ("wall", vec![wall.clone()]),
        ("screw", vec![head(0.05)]),
    ]);
    assert_eq!(judged(LIMIT, None, sunk), []);
    // The same, 1 cm out of it.
    let out = model(vec![("wall", vec![wall]), ("screw", vec![head(0.21)])]);
    let what = "a piece of the part \"screw\" is 10 mm away from the part \"wall\", 2 mm at most";
    assert_eq!(said(&judged(LIMIT, None, out)), [("screw", what)]);
}

#[test]
fn nothing_is_said_without_the_limit() {
    let floating = || {
        model(vec![
            ("drawer", vec![drawer()]),
            ("handle", vec![handle(0.05)]),
        ])
    };
    for toml in ["", "[limits]\nparts = 10\nwidth = [0, 2]\n"] {
        assert_eq!(judged(toml, None, floating()), [], "{toml}");
    }
    // What a model has is known once it is measured, and only then.
    let reading = Reading {
        model: floating(),
        findings: Vec::new(),
    };
    let project = project("");
    let folder = Folder::open(project.path()).unwrap();
    let facts = Facts::of(Path::new("drawer.glb"), &reading, &folder).unwrap();
    let mut measures = Measures::of(&reading.model, &folder, Memory::default());
    let own = ModelLimits::default();
    assert!(!has(&own, &facts, &measures).contains_key(&Kind::Apart));
    measures.measure_apart(&reading.model, &facts);
    let apart = has(&own, &facts, &measures)[&Kind::Apart].as_f64().unwrap();
    assert!((apart - 0.05).abs() < 1e-6, "{apart}");
}

#[test]
fn a_category_has_its_own() {
    let toml = "[limits]\napart = 0.002\n\n[limits.categories.\"Chains\"]\napart = 0.02\n";
    // Two links of a chain, beside each other.
    let link = |x: f32| block([x, 0.0, 0.0], [x + 0.03, 0.01, 0.01]);
    let chain = |gap: f32| model(vec![("links", vec![link(0.0), link(0.03 + gap)])]);
    let found = judged(toml, None, chain(0.01));
    assert_eq!(limit_of(&found[0]), ("apart", None, 2, 2.0, 10.0));
    assert_eq!(judged(toml, Some("chains"), chain(0.01)), []);
    let found = judged(toml, Some("chains"), chain(0.03));
    assert_eq!(
        limit_of(&found[0]),
        ("apart", Some("Chains"), 5, 20.0, 30.0)
    );
    let what = "a piece of the part \"links\" is 30 mm away from the rest of it, 20 mm at most for \
                Chains";
    assert_eq!(said(&found), [("links", what)]);
}

#[test]
fn the_nearest_way_is_said() {
    // A plate of a metre, and a rod over its middle: the plate has no point near the rod.
    let plate = block([-0.5, 0.0, -0.5], [0.5, 0.02, 0.5]);
    let rod = block([-0.01, 0.025, -0.01], [0.01, 0.5, 0.01]);
    // A wall that stands on the plate, 3 cm from the rod, and a cap on the rod, which floats with it.
    let wall = block([0.04, 0.02, -0.5], [0.06, 0.5, 0.5]);
    let cap = block([-0.02, 0.5, -0.02], [0.0, 0.51, 0.0]);
    let all = model(vec![
        ("plate", vec![plate]),
        ("wall", vec![wall]),
        ("cap", vec![cap]),
        ("rod", vec![rod]),
    ]);
    let found = judged(LIMIT, None, all);
    // What holds together with the most surface is the model; the rod and its cap are one, named by
    // the larger of them.
    let what = "a piece of the part \"rod\" is 5 mm away from the part \"plate\", 2 mm at most";
    assert_eq!(said(&found), [("rod", what)]);
    assert_eq!(limit_of(&found[0]).4, 5.0);
}

/// The time is written for whoever reads the log.
#[test]
fn a_hundred_thousand_pieces_are_bounded() {
    // As many small triangles, 1 cm from each other.
    let mut crumbs = Surface::default();
    for at in 0..100_000_u32 {
        let corner = Vec3::new((at % 300) as f32, (at / 300) as f32, 0.0) / 100.0;
        let first = crumbs.positions.len() as u32;
        let corners = [Vec3::ZERO, Vec3::X, Vec3::Y].map(|it| corner + it * 0.005);
        crumbs.positions.extend(corners);
        crumbs.normals.extend([Vec3::Z; 3]);
        crumbs.triangles.push([first, first + 1, first + 2]);
    }
    let start = Instant::now();
    let found = judged(LIMIT, None, model(vec![("crumbs", vec![crumbs])]));
    println!("a hundred thousand pieces: {:?}", start.elapsed());
    let [finding] = &found[..] else {
        panic!("{found:?}")
    };
    // It is neither right nor wrong.
    assert_eq!(finding.kind, FindingKind::NotRead);
    assert_eq!(
        finding.what,
        "whether a piece touches nothing is not looked at: the model has more than 50,000 pieces"
    );

    // Two large pieces side by side, 1 cm from each other.
    let grid = |y: f32| {
        let side = 200_u32;
        let mut grid = Surface::default();
        for row in 0..=side {
            for column in 0..=side {
                let at = Vec3::new(column as f32, 0.0, row as f32) / side as f32;
                grid.positions.push(at + Vec3::Y * y);
                grid.normals.push(Vec3::Y);
            }
        }
        for row in 0..side {
            for column in 0..side {
                let at = |column: u32, row: u32| row * (side + 1) + column;
                let [a, b, c, d] = [
                    at(column, row),
                    at(column + 1, row),
                    at(column + 1, row + 1),
                    at(column, row + 1),
                ];
                grid.triangles.extend([[a, b, c], [a, c, d]]);
            }
        }
        grid
    };
    let start = Instant::now();
    let sheets = model(vec![("low", vec![grid(0.0)]), ("high", vec![grid(0.01)])]);
    let found = judged(LIMIT, None, sheets);
    println!("two pieces of 80,000 triangles: {:?}", start.elapsed());
    let what = "a piece of the part \"high\" is 10 mm away from the part \"low\", 2 mm at most";
    assert_eq!(said(&found), [("high", what)]);
}

/// A part of an assembly: its name, its parent, its shapes, and the source it is an occurrence of.
type Placed<'a> = (&'a str, Option<usize>, Vec<Surface>, Option<usize>);

/// A model of a script, `room.kasset`, whose first part is the script itself. Source 1 is `shelf.kasset`,
/// source 2 `lamp.kasset`, and source 3 `shelf.kasset` with another width.
fn room(parts: Vec<Placed>) -> (Model, MadeOf) {
    let mut model = Model::default();
    let mut made_of = MadeOf::default();
    for (name, parent, surfaces, source) in parts {
        let mesh = (!surfaces.is_empty()).then(|| {
            model.meshes.push(Mesh {
                name: String::new(),
                surfaces,
            });
            model.meshes.len() - 1
        });
        model.parts.push(Part {
            name: name.into(),
            rank: 1,
            parent,
            local: Mat4::IDENTITY,
            world: Mat4::IDENTITY,
            mesh,
            volume: None,
        });
        made_of.parts.push(source.map(|source| Arc::from([source])));
    }
    let source = |script: &str, settings: Vec<(String, Given)>| Source {
        script: Arc::from(Path::new(script)),
        line: None,
        settings,
        variant: None,
        file: None,
        id: None,
        part: None,
        detail: Detail::Fine,
        motions: 0,
        made_with: Arc::default(),
    };
    made_of.sources = vec![
        source("room.kasset", Vec::new()),
        source("shelf.kasset", Vec::new()),
        source("lamp.kasset", Vec::new()),
        source("shelf.kasset", vec![("width".into(), Given::Number(1.2))]),
    ];
    (model, made_of)
}

fn judged_in_room(model: Model, made_of: &MadeOf) -> Vec<Finding> {
    judged_and_has(model, made_of).0
}

/// With the least limit under which nothing is said, in millimetres.
fn judged_and_has(model: Model, made_of: &MadeOf) -> (Vec<Finding>, f64) {
    let project = project(LIMIT);
    let folder = Folder::open(project.path()).unwrap();
    let limits = project::limits(&folder).unwrap().of(None);
    let reading = Reading {
        model,
        findings: Vec::new(),
    };
    let file = Path::new("room.kasset");
    let facts = Facts::of_script(file, &reading, &folder, made_of).unwrap();
    let over = limits.judge(
        file,
        &facts,
        &reading.model,
        &folder,
        &Signs::new(),
        Memory::default,
    );
    let mut measures = Measures::of(&reading.model, &folder, Memory::default());
    measures.measure_apart(&reading.model, &facts);
    assert_eq!(limits.judge_measured(file, &facts, &measures), over);
    let own = ModelLimits::default();
    let has = has(&own, &facts, &measures)[&Kind::Apart].as_f64().unwrap();
    (over, (has * 1000.0).round())
}

/// A shelf of a metre at `x`, whose back is so far behind it, under the part `at`.
fn shelf(name: &str, at: usize, x: f32, back: f32, source: usize) -> [Placed<'_>; 3] {
    let frame = block([x, 0.0, 0.0], [x + 1.0, 0.02, 0.3]);
    let back = block([x, 0.02, -0.01 - back], [x + 1.0, 0.3, -back]);
    [
        (name, Some(0), Vec::new(), Some(source)),
        ("frame", Some(at), vec![frame], None),
        ("back", Some(at), vec![back], None),
    ]
}

/// Shelves side by side, 4 mm from each other, whose backs are 10 mm behind them.
fn shelves(count: usize, back: f32) -> Vec<Placed<'static>> {
    const NAMES: [&str; 8] = [
        "shelf_1", "shelf_2", "shelf_3", "shelf_4", "shelf_5", "shelf_6", "shelf_7", "shelf_8",
    ];
    let mut parts: Vec<Placed> = vec![("room", None, Vec::new(), Some(0))];
    for (index, name) in NAMES.into_iter().take(count).enumerate() {
        let at = parts.len();
        parts.extend(shelf(name, at, index as f32 * 1.004, back, 1));
    }
    parts
}

#[test]
fn a_gap_inside_a_placed_object_is_said_once_with_its_count() {
    let (model, made_of) = room(shelves(8, 0.01));
    let (found, has) = judged_and_has(model, &made_of);
    assert_eq!(has, 10.0);
    let what = "a piece of the part \"room/shelf_1/back\" is 10 mm away from the part \
                \"room/shelf_1/frame\", 2 mm at most";
    assert_eq!(said(&found), [("room/shelf_1/back", what)]);
    assert_eq!(found[0].count, 8);

    // A shelf of other settings is another source: its gap is said beside.
    let mut parts = shelves(8, 0.01);
    let at = parts.len();
    parts.extend(shelf("wide", at, 9.0, 0.01, 3));
    let (model, made_of) = room(parts);
    let found = judged_in_room(model, &made_of);
    let counts: Vec<_> = found
        .iter()
        .map(|it| (it.object.as_deref(), it.count))
        .collect();
    let wanted = [(Some("room/shelf_1/back"), 8), (Some("room/wide/back"), 1)];
    assert_eq!(counts, wanted);
}

#[test]
fn the_nearest_piece_of_the_same_object_is_named() {
    // A lamp stands 5 mm behind the back, which is 10 mm from its own frame.
    let mut parts = shelves(1, 0.01);
    let lamp = block([0.4, 0.02, -0.1], [0.6, 0.3, -0.025]);
    parts.push(("lamp", Some(0), vec![lamp], Some(2)));
    let (model, made_of) = room(parts);
    let what = "a piece of the part \"room/shelf_1/back\" is 10 mm away from the part \
                \"room/shelf_1/frame\", 2 mm at most";
    assert_eq!(
        said(&judged_in_room(model, &made_of)),
        [("room/shelf_1/back", what)]
    );
}

#[test]
fn two_placed_objects_may_be_apart() {
    // Each shelf is in one piece, and 4 mm from the next one: a place that somebody chose.
    let (model, made_of) = room(shelves(8, 0.0));
    assert_eq!(judged_and_has(model, &made_of), (Vec::new(), 0.0));
    // A lamp alone, far from all of them.
    let mut parts = shelves(2, 0.0);
    parts.push(("lamp", Some(0), vec![block([5.0; 3], [5.1; 3])], Some(2)));
    let (model, made_of) = room(parts);
    assert_eq!(judged_in_room(model, &made_of), []);
}

#[test]
fn what_another_object_holds_is_not_apart() {
    // A bracket, placed by the room, touches the frame and its back.
    let mut parts = shelves(1, 0.01);
    let bracket = block([0.4, 0.0, -0.02], [0.6, 0.02, 0.0]);
    parts.push(("bracket", Some(0), vec![bracket], Some(2)));
    let (model, made_of) = room(parts);
    assert_eq!(judged_in_room(model, &made_of), []);
}

#[test]
fn a_model_that_places_nothing_is_judged_as_before() {
    // Two handles, 5 mm in front of the drawer: each is said, even with the same parts.
    let other = block([-0.15, 0.1, 0.205], [-0.1, 0.12, 0.225]);
    let parts: Vec<Placed> = vec![
        ("chest", None, Vec::new(), Some(0)),
        (
            "drawer",
            Some(0),
            vec![drawer(), handle(0.005), other],
            None,
        ),
    ];
    let (model, made_of) = room(parts);
    let found = judged_in_room(model.clone(), &made_of);
    let what = ["(0, 0.07, 0.215)", "(-0.125, 0.11, 0.215)"].map(|place| {
        format!(
            "a piece of the part \"chest/drawer\", around {place}, is 5 mm away from the rest of it, 2 mm at most"
        )
    });
    let wanted = what.each_ref().map(|it| ("chest/drawer", &**it));
    assert_eq!(said(&found), wanted);
    assert!(found.iter().all(|it| it.count == 1));
    // The same as a file.
    let file: Vec<_> = judged(LIMIT, None, model)
        .into_iter()
        .map(|it| it.what)
        .collect();
    assert_eq!(file, [what, what]);
}

/// A car: a body of a metre, and a wheel that holds a rim, `gap` metres from the body. The parts say how
/// far their pieces may be as `allows` does, and the wheel comes before the body, or after it. `more` are
/// other shapes of the body.
fn car(gap: f32, wheel_first: bool, allows: &[(&str, f64)], more: Vec<Surface>) -> (Model, MadeOf) {
    let body = block([-0.5, 0.0, -0.5], [0.5, 0.3, 0.5]);
    let rim = block([0.5 + gap, 0.0, -0.1], [0.6 + gap, 0.2, 0.1]);
    let body = ("body", Some(0), [vec![body], more].concat(), None);
    let mut parts: Vec<Placed> = vec![("car", None, Vec::new(), None)];
    if wheel_first {
        let wheel = ("wheel", Some(0), Vec::new(), None);
        parts.extend([wheel, ("rim", Some(1), vec![rim], None), body]);
    } else {
        let wheel = ("wheel", Some(0), Vec::new(), None);
        parts.extend([body, wheel, ("rim", Some(2), vec![rim], None)]);
    }
    let (model, mut made_of) = room(parts);
    let says = |name: &str| {
        let found = allows.iter().find(|(part, _)| *part == name);
        found.map(|(_, far)| *far)
    };
    made_of.apart = model.parts.iter().map(|part| says(&part.name)).collect();
    (model, made_of)
}

#[test]
fn a_gap_that_a_part_allows_is_not_said() {
    // The rim is 2 cm from the body, where the project says 2 mm: the wheel that holds the rim says 3 cm.
    // Whichever part comes first, no limit of the project is needed.
    for wheel_first in [false, true] {
        let (model, made_of) = car(0.02, wheel_first, &[("wheel", 0.03)], Vec::new());
        let judged = judged_and_has(model, &made_of);
        assert_eq!(judged, (Vec::new(), 0.0), "{wheel_first}");
    }
    // A gap is allowed when either side allows it: here it is the car that does, not the wheel.
    let (model, made_of) = car(0.02, false, &[("body", 0.03)], Vec::new());
    assert_eq!(judged_and_has(model, &made_of), (Vec::new(), 0.0));
}

#[test]
fn a_gap_larger_than_its_part_allows_is_said() {
    let wheel = "a piece of the part \"car/wheel/rim\" is 50 mm away from the part \"car/body\", ";
    // The rim is 5 cm from the body, and the wheel that holds it says 3 cm: whichever part comes first.
    for wheel_first in [false, true] {
        let (model, made_of) = car(0.05, wheel_first, &[("wheel", 0.03)], Vec::new());
        let (found, has) = judged_and_has(model, &made_of);
        let what = format!("{wheel}more than the 30 mm that its part allows");
        assert_eq!(
            said(&found),
            [("car/wheel/rim", what.as_str())],
            "{wheel_first}"
        );
        assert_eq!(limit_of(&found[0]), ("apart", None, 2, 30.0, 50.0));
        // The project would have to say 5 cm.
        assert_eq!(has, 50.0);
    }
    // The nearest part around a piece that says a length is the one that counts, a shorter one too.
    let (model, made_of) = car(0.02, false, &[("wheel", 0.03), ("rim", 0.01)], Vec::new());
    let what = "a piece of the part \"car/wheel/rim\" is 20 mm away from the part \"car/body\", \
                more than the 10 mm that its part allows";
    let found = judged_and_has(model, &made_of).0;
    assert_eq!(said(&found), [("car/wheel/rim", what)]);
    // The other side says it: it is named, as it is not the part that holds the rim.
    let (model, made_of) = car(0.05, false, &[("body", 0.03)], Vec::new());
    let what = format!("{wheel}more than the 30 mm that the part \"car/body\" allows");
    let found = judged_and_has(model, &made_of).0;
    assert_eq!(said(&found), [("car/wheel/rim", what.as_str())]);
    // Both say it: the gap is judged by the longer one, whichever side says it.
    let allows = [("wheel", 0.03), ("body", 0.04)];
    let (model, made_of) = car(0.05, false, &allows, Vec::new());
    let what = format!("{wheel}more than the 40 mm that the part \"car/body\" allows");
    let found = judged_and_has(model, &made_of).0;
    assert_eq!(said(&found), [("car/wheel/rim", what.as_str())]);
    assert_eq!(limit_of(&found[0]), ("apart", None, 2, 40.0, 50.0));
    let (model, made_of) = car(0.035, false, &allows, Vec::new());
    assert_eq!(judged_and_has(model, &made_of).0, []);
}

#[test]
fn the_rest_of_the_model_keeps_the_limit_of_the_project() {
    // The wheel says 3 cm, and a handle that floats 5 mm over the body is said as before.
    let handle = block([-0.05, 0.305, -0.05], [0.05, 0.325, 0.05]);
    let (model, made_of) = car(0.02, false, &[("wheel", 0.03)], vec![handle]);
    let (found, has) = judged_and_has(model, &made_of);
    let what = "a piece of the part \"car/body\" is 5 mm away from the rest of it, 2 mm at most";
    assert_eq!(said(&found), [("car/body", what)]);
    assert_eq!(limit_of(&found[0]), ("apart", None, 2, 2.0, 5.0));
    assert_eq!(has, 5.0);

    // A part that says less than the project is the one that judges what it draws.
    let link = |x: f32| block([x, 0.0, 0.0], [x + 0.03, 0.01, 0.01]);
    let chain = || room(vec![("chain", None, vec![link(0.0), link(0.0315)], None)]);
    let (model, made_of) = chain();
    assert_eq!(judged_and_has(model, &made_of).0, []);
    let (model, mut made_of) = chain();
    made_of.apart = vec![Some(0.001)];
    let what = "a piece of the part \"chain\" is 1.5 mm away from the rest of it, more than the 1 \
                mm that its part allows";
    assert_eq!(said(&judged_and_has(model, &made_of).0), [("chain", what)]);
}

#[test]
fn a_part_that_is_placed_says_the_same_in_each_place() {
    // Eight shelves, whose backs are 10 mm behind them: what each says is for its own pieces.
    let judged_with = |far: f64| {
        let (model, mut made_of) = room(shelves(8, 0.01));
        let apart = model.parts.iter();
        made_of.apart = apart
            .map(|part| part.name.starts_with("shelf_").then_some(far))
            .collect();
        judged_and_has(model, &made_of).0
    };
    assert_eq!(judged_with(0.02), []);
    // A gap that goes over what they say is said once, with how many places it is in.
    let found = judged_with(0.005);
    let what = "a piece of the part \"room/shelf_1/back\" is 10 mm away from the part \
                \"room/shelf_1/frame\", more than the 5 mm that its part allows";
    assert_eq!(said(&found), [("room/shelf_1/back", what)]);
    assert_eq!(found[0].count, 8);
}

#[test]
fn a_piece_that_several_parts_draw_is_allowed_what_the_longest_says() {
    // A tyre and a stud share the corners of one face: they are one piece, 2 cm from the body. Only the
    // stud says how far it may be, and the tyre is the larger part of the piece, whichever comes first.
    for stud_first in [false, true] {
        let body = ("body", Some(0), vec![drawer()], None);
        let tyre = block([0.22, 0.0, -0.1], [0.32, 0.2, 0.1]);
        let stud = block([0.32, 0.0, -0.1], [0.34, 0.2, 0.1]);
        let tyre = ("tyre", Some(0), vec![tyre], None);
        let stud = ("stud", Some(0), vec![stud], None);
        let mut parts: Vec<Placed> = vec![("car", None, Vec::new(), None), body];
        parts.extend(if stud_first {
            [stud, tyre]
        } else {
            [tyre, stud]
        });
        let (model, mut made_of) = room(parts);
        let says = |part: &Part| (part.name == "stud").then_some(0.03);
        made_of.apart = model.parts.iter().map(says).collect();
        let found = judged_and_has(model, &made_of).0;
        assert_eq!(found, [], "{stud_first}");
    }
}

#[test]
fn a_gap_that_a_part_allows_asks_nothing_of_the_project() {
    // A shelf says that its back may be 5 cm from its frame, and it is 3 cm away. A lamp lies over each,
    // and the two lamps, that say nothing, are nearer to each other than the frame and the back are.
    let frame = block([0.0, 0.0, 0.0], [0.1, 0.3, 0.1]);
    let back = block([0.13, 0.0, 0.0], [0.23, 0.3, 0.1]);
    let one = block([0.0, 0.301, 0.0], [0.105, 0.35, 0.1]);
    let other = block([0.125, 0.301, 0.0], [0.23, 0.35, 0.1]);
    let (model, mut made_of) = room(vec![
        ("room", None, Vec::new(), None),
        ("shelf_1", Some(0), Vec::new(), Some(1)),
        ("frame", Some(1), vec![frame], None),
        ("back", Some(1), vec![back], None),
        ("lamp_1", Some(0), vec![one], Some(2)),
        ("lamp_2", Some(0), vec![other], Some(2)),
    ]);
    made_of.apart = vec![None, Some(0.05), None, None, None, None];
    assert_eq!(judged_and_has(model, &made_of), (Vec::new(), 0.0));
}
