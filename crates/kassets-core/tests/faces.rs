//! Which parts are said to be inside out, and which are left alone: a false alarm is worse than
//! nothing said.

use std::path::Path;
use std::time::Instant;

use kassets_core::facts::Facts;
use kassets_core::glam::{Mat4, Vec3};
use kassets_core::model::{Material, Mesh, Model, Part, Surface};
use kassets_core::solids::{Budget, Detail, cuboid};
use kassets_core::{Finding, FindingKind, Folder, Reading};

/// A box around `at`, right as it is.
fn a_box(size: f64, at: [f64; 3]) -> Surface {
    let budget = &mut Budget::default();
    let solid = cuboid([size; 3], 0.0, Detail::Fine, budget).unwrap();
    let solid = solid.moved(at).unwrap();
    solid.surface(None, budget).unwrap()
}

/// The same with its triangles turned over, and its normals as they were.
fn turned(mut surface: Surface) -> Surface {
    surface.triangles.iter_mut().for_each(|it| it.swap(1, 2));
    surface
}

/// The same with its normals too, as a tool does that turns the faces.
fn inside_out(surface: Surface) -> Surface {
    let mut surface = turned(surface);
    surface.normals.iter_mut().for_each(|it| *it = -*it);
    surface
}

fn without(mut surface: Surface, triangles: usize) -> Surface {
    surface.triangles.drain(..triangles);
    surface
}

/// A square of one metre, whose front is towards +Z.
fn square(at: Vec3) -> Surface {
    let corners = [Vec3::ZERO, Vec3::X, Vec3::new(1.0, 1.0, 0.0), Vec3::Y];
    Surface {
        positions: corners.map(|corner| corner + at).to_vec(),
        normals: vec![Vec3::Z; 4],
        triangles: vec![[0, 1, 2], [0, 2, 3]],
        ..Surface::default()
    }
}

/// A part that shows these.
fn part(surfaces: Vec<Surface>) -> Model {
    Model {
        parts: vec![Part {
            name: "thing".into(),
            rank: 1,
            parent: None,
            local: Mat4::IDENTITY,
            world: Mat4::IDENTITY,
            mesh: Some(0),
            volume: None,
        }],
        meshes: vec![Mesh {
            name: String::new(),
            surfaces,
        }],
        ..Model::default()
    }
}

/// The same with a material that is drawn on both sides.
fn on_both_sides(mut model: Model) -> Model {
    model.materials.push(Material {
        name: "leaf".into(),
        double_sided: true,
        ..Material::default()
    });
    for surface in &mut model.meshes[0].surfaces {
        surface.material = Some(0);
    }
    model
}

fn placed(mut model: Model, world: Mat4) -> Model {
    model.parts[0].local = world;
    model.parts[0].world = world;
    model
}

fn findings(model: Model) -> Vec<Finding> {
    let reading = Reading {
        model,
        findings: Vec::new(),
    };
    let folder = Folder::open(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
    let facts = Facts::of(Path::new("model.glb"), &reading, &folder).unwrap();
    facts.findings
}

/// What is said of the only part. Empty when nothing is.
#[track_caller]
fn said(model: Model) -> String {
    match &findings(model)[..] {
        [] => String::new(),
        [finding] => {
            assert_eq!(finding.kind, FindingKind::InsideOut);
            assert_eq!(finding.object.as_deref(), Some("thing"));
            finding.what.clone()
        }
        more => panic!("{more:?}"),
    }
}

const WHOLE: &str = "the part \"thing\" is inside out";

fn some(triangles: usize, of: usize) -> String {
    format!("{triangles} of the {of} triangles of the part \"thing\" are inside out")
}

#[test]
fn a_closed_part_that_looks_inward_is_said() {
    let far = [900.0, -40.0, 3.0];
    for at in [[0.0; 3], far] {
        assert_eq!(said(part(vec![a_box(1.0, at)])), "");
        assert_eq!(said(part(vec![turned(a_box(1.0, at))])), WHOLE);
        assert_eq!(said(part(vec![inside_out(a_box(1.0, at))])), WHOLE);
    }
}

#[test]
fn a_part_is_judged_whole_whatever_its_materials() {
    let whole = inside_out(a_box(1.0, [0.0; 3]));
    let (mut one, mut other) = (whole.clone(), whole);
    one.triangles.truncate(5);
    other.triangles.drain(..5);
    assert_eq!(said(part(vec![one, other])), WHOLE);
}

#[test]
fn the_triangles_that_are_turned_over_are_counted() {
    // One side of a box, then one box of three.
    let mut one = a_box(1.0, [0.0; 3]);
    one.triangles[3].swap(0, 1);
    one.triangles[7].swap(0, 1);
    assert_eq!(said(part(vec![one])), some(2, 12));
    let boxes = vec![
        a_box(1.0, [0.0; 3]),
        inside_out(a_box(1.0, [2.0, 0.0, 0.0])),
        a_box(0.3, [0.0, 2.0, 0.0]),
    ];
    assert_eq!(said(part(boxes)), some(12, 36));
}

#[test]
fn an_open_part_is_not_judged() {
    // Nothing tells its outside, even when its normals look inward with it.
    let open = || without(a_box(1.0, [0.0; 3]), 2);
    for surface in [open(), inside_out(open()), square(Vec3::ZERO)] {
        assert_eq!(said(part(vec![surface.clone()])), "");
        assert_eq!(said(on_both_sides(part(vec![surface]))), "");
    }
}

#[test]
fn triangles_that_look_against_their_normals_are_said() {
    let open = turned(without(a_box(1.0, [0.0; 3]), 2));
    for model in [part(vec![open.clone()]), on_both_sides(part(vec![open]))] {
        assert_eq!(said(model), WHOLE);
    }
    let closed = turned(a_box(1.0, [0.0; 3]));
    assert_eq!(said(on_both_sides(part(vec![closed]))), WHOLE);
}

#[test]
fn a_part_drawn_on_both_sides_is_not_judged_by_its_volume() {
    let closed = inside_out(a_box(1.0, [0.0; 3]));
    assert_eq!(said(on_both_sides(part(vec![closed]))), "");
}

#[test]
fn leaves_with_the_normals_of_their_tree_are_not_said() {
    // All around, half of them seen from behind.
    let leaves = (0..16).map(|index| {
        let turn = Mat4::from_rotation_y(index as f32 * 0.4);
        let mut leaf = square(Vec3::new(-0.5, 0.0, 2.0));
        for place in &mut leaf.positions {
            *place = turn.transform_point3(*place);
        }
        leaf.normals = leaf.positions.iter().map(|it| it.normalize()).collect();
        if index % 2 == 0 { turned(leaf) } else { leaf }
    });
    let leaves: Vec<_> = leaves.collect();
    assert_eq!(said(on_both_sides(part(leaves.clone()))), "");
    assert_eq!(said(part(leaves)), "");
    // A sheet and its back, with the normals of the sheet: neither has a side.
    let sheet = || square(Vec3::ZERO);
    assert_eq!(said(part(vec![sheet(), turned(sheet())])), "");
}

/// The same places for a closed shape of its own: the normals of a tree do not make it wrong.
#[test]
fn a_closed_part_with_normals_of_its_own_is_not_said() {
    let mut leaf = a_box(1.0, [0.0, 3.0, 0.0]);
    leaf.normals = leaf.positions.iter().map(|it| it.normalize()).collect();
    assert_eq!(said(part(vec![leaf.clone()])), "");
    assert_eq!(said(on_both_sides(part(vec![leaf]))), "");
}

#[test]
fn a_piece_inside_another_one_is_not_judged() {
    let wall = |at| inside_out(a_box(0.5, at));
    let hollow = vec![a_box(1.0, [0.0; 3]), wall([0.1, 0.0, 0.0])];
    assert_eq!(said(part(hollow)), "");
    // Outside of it, though the box around the other one holds it.
    let mut pointed = a_box(2.0, [0.0; 3]);
    for place in &mut pointed.positions {
        if place.y > 0.0 {
            *place *= Vec3::new(0.01, 1.0, 0.01);
        }
    }
    let beside = inside_out(a_box(0.1, [0.9, 0.9, 0.9]));
    assert_eq!(said(part(vec![pointed, beside])), some(12, 24));
    // Nothing tells what is inside an open one.
    let open = without(a_box(1.0, [0.0; 3]), 2);
    assert_eq!(said(part(vec![open, wall([0.0; 3])])), "");
    // The outer one is judged all the same.
    let around = vec![inside_out(a_box(1.0, [0.0; 3])), a_box(0.5, [0.0; 3])];
    assert_eq!(said(part(around)), some(12, 24));
}

#[test]
fn a_mirrored_part_is_judged_as_it_is_drawn() {
    // Its triangles are turned over when it is drawn: what is right stays right.
    let mirror = Mat4::from_scale(Vec3::new(-1.0, 2.0, 1.0));
    let right = part(vec![a_box(1.0, [0.2, 0.0, 0.0])]);
    assert_eq!(said(placed(right, mirror)), "");
    let wrong = part(vec![inside_out(a_box(1.0, [0.2, 0.0, 0.0]))]);
    assert_eq!(said(placed(wrong.clone(), mirror)), WHOLE);
    // Without any thickness, it has no inside.
    let flat = Mat4::from_scale(Vec3::new(1.0, 0.0, 1.0));
    assert_eq!(said(placed(wrong, flat)), "");
}

#[test]
fn a_finding_names_its_part() {
    // Two parts of one name share a mesh, under another one: each is said, by its path.
    let mut model = part(vec![inside_out(a_box(1.0, [0.0; 3]))]);
    model.parts[0].name = "table".into();
    model.parts[0].mesh = None;
    for rank in [1, 2] {
        model.parts.push(Part {
            name: "leg".into(),
            rank,
            parent: Some(0),
            mesh: Some(0),
            ..model.parts[0].clone()
        });
    }
    let found = findings(model);
    let objects: Vec<_> = found.iter().map(|it| it.object.as_deref()).collect();
    assert_eq!(objects, [Some("table/leg"), Some("table/leg#2")]);
    assert!(
        found
            .iter()
            .all(|it| it.place.is_empty() && it.material.is_none())
    );
    assert_eq!(found[1].what, "the part \"table/leg#2\" is inside out");
}

/// A ring of so many triangles, whose tube goes round it.
fn ring(triangles: usize) -> Surface {
    let around = 500;
    let along = triangles / around / 2;
    let mut surface = Surface::default();
    for a in 0..along {
        let turn = Mat4::from_rotation_y(a as f32 / along as f32 * std::f32::consts::TAU);
        for b in 0..around {
            let angle = b as f32 / around as f32 * std::f32::consts::TAU;
            let out = Vec3::new(angle.cos(), angle.sin(), 0.0);
            let place = Vec3::X * 2.0 + out * 0.5;
            surface.positions.push(turn.transform_point3(place));
            surface.normals.push(turn.transform_vector3(out));
            let at = |a: usize, b: usize| (a % along * around + b % around) as u32;
            let [p, q, r, s] = [at(a, b), at(a, b + 1), at(a + 1, b + 1), at(a + 1, b)];
            surface.triangles.extend([[p, r, q], [p, s, r]]);
        }
    }
    surface
}

/// The time is written for whoever reads the log. The limit only stops what grows with the square.
#[test]
fn a_million_triangles_are_judged_in_one_pass() {
    let ring = ring(1_000_000);
    assert_eq!(ring.triangles.len(), 1_000_000);
    let time = |surface: &Surface, expected: &str| {
        let model = part(vec![surface.clone()]);
        let start = Instant::now();
        assert_eq!(said(model), expected);
        start.elapsed()
    };
    let right = time(&ring, "");
    let wrong = time(&inside_out(ring), WHOLE);
    println!("a million triangles: {right:?} when they are right, {wrong:?} when they are not");
    assert!(wrong.as_secs() < 20, "{wrong:?}");

    // So many small pieces that comparing each with the others would never end.
    let boxes = (0..60_000).map(|index| {
        let at = [f64::from(index % 250), f64::from(index / 250), 0.0];
        inside_out(a_box(0.5, at))
    });
    let start = Instant::now();
    findings(part(boxes.collect()));
    println!("60,000 boxes that are wrong: {:?}", start.elapsed());
    assert!(start.elapsed().as_secs() < 20);
}
