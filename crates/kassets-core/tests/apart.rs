//! A piece of a model that touches nothing: a handle beside its drawer, the ring of a key beside its
//! shank. What is looked at is the shape and not the part, and only when the project asks.

use std::fs;
use std::path::Path;
use std::time::Instant;

use kassets_core::facts::{Facts, Memory};
use kassets_core::glam::{Mat4, Vec3};
use kassets_core::limits::{Kind, Measures, ModelLimits, has};
use kassets_core::model::{Mesh, Model, Part, Surface};
use kassets_core::project;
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
    let over = limits.judge(file, &facts, &reading.model, folder, Memory::default);
    // The window judges what was measured before, once its project asks for it.
    let mut measures = Measures::of(&reading.model, folder, Memory::default());
    measures.measure_apart(&reading.model);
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
    measures.measure_apart(&reading.model);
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
