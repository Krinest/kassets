//! When two faces are said to share a plane, on both sides of each limit. The scenarios are tested through
//! the command, in `crates/kassets/tests/conflicts.rs`.

use std::path::Path;
use std::time::Instant;

use kassets_core::facts::Facts;
use kassets_core::glam::{Affine2, Mat4, Vec2, Vec3};
use kassets_core::model::{Channel, Map, Material, Mesh, Model, Part, Surface, Transparency, Wrap};
use kassets_core::report::Conflict;
use kassets_core::solids::{Budget, Detail, cuboid};
use kassets_core::{Finding, FindingKind, Folder, Reading};

/// The materials of all these models.
const RED: usize = 0;
const BLUE: usize = 1;
const OAK: usize = 2;
const GLASS: usize = 3;
const WATER: usize = 4;

fn materials() -> Vec<Material> {
    let named = |name: &str| Material {
        name: name.into(),
        ..Material::default()
    };
    let grain = Map {
        texture: 0,
        channel: Channel::Rgb,
        uv_set: 0,
        uv_transform: Affine2::IDENTITY,
        wrap: [Wrap::Repeat; 2],
    };
    vec![
        named("red"),
        named("blue"),
        Material {
            base_color_map: Some(grain),
            ..named("oak")
        },
        Material {
            transparency: Transparency::Blend,
            ..named("glass")
        },
        Material {
            transmission: 1.0,
            ..named("water")
        },
    ]
}

/// A flat ground from the origin towards +X and +Y, that looks at +Z, cut in so many squares along each
/// side.
fn ground(material: usize, side: f32, cuts: u32) -> Surface {
    let mut surface = Surface {
        material: Some(material),
        ..Surface::default()
    };
    let step = side / cuts as f32;
    for y in 0..=cuts {
        for x in 0..=cuts {
            let at = Vec3::new(x as f32 * step, y as f32 * step, 0.0);
            surface.positions.push(at);
            surface.normals.push(Vec3::Z);
        }
    }
    surface.uv_sets = vec![vec![Vec2::ZERO; surface.positions.len()]];
    for y in 0..cuts {
        for x in 0..cuts {
            let a = y * (cuts + 1) + x;
            let (b, c, d) = (a + 1, a + cuts + 2, a + cuts + 1);
            surface.triangles.extend([[a, b, c], [a, c, d]]);
        }
    }
    surface
}

fn square(material: usize) -> Surface {
    ground(material, 1.0, 1)
}

fn at(mut surface: Surface, by: Vec3) -> Surface {
    surface.positions.iter_mut().for_each(|it| *it += by);
    surface
}

/// The same seen from behind.
fn turned(mut surface: Surface) -> Surface {
    surface.triangles.iter_mut().for_each(|it| it.swap(1, 2));
    surface.normals.iter_mut().for_each(|it| *it = -*it);
    surface
}

/// A part for each mesh and place, all under no other.
fn model(meshes: Vec<Vec<Surface>>, parts: &[(usize, Mat4)]) -> Model {
    let part = |(rank, &(mesh, world)): (usize, &(usize, Mat4))| Part {
        name: "thing".into(),
        rank: rank + 1,
        parent: None,
        local: world,
        world,
        mesh: Some(mesh),
        volume: None,
    };
    let mesh = |surfaces| Mesh {
        name: String::new(),
        surfaces,
    };
    Model {
        parts: parts.iter().enumerate().map(part).collect(),
        meshes: meshes.into_iter().map(mesh).collect(),
        materials: materials(),
        ..Model::default()
    }
}

/// One part that shows these.
fn part(surfaces: Vec<Surface>) -> Model {
    model(vec![surfaces], &[(0, Mat4::IDENTITY)])
}

fn findings(model: Model) -> Vec<Finding> {
    findings_of(model, FindingKind::FacesInConflict)
}

fn findings_of(model: Model, kind: FindingKind) -> Vec<Finding> {
    let reading = Reading {
        model,
        findings: Vec::new(),
    };
    let folder = Folder::open(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
    let facts = Facts::of(Path::new("model.glb"), &reading, &folder).unwrap();
    let mut found = facts.findings;
    found.retain(|finding| finding.kind == kind);
    found
}

fn conflicts(model: Model) -> Vec<Conflict> {
    let found = findings(model).into_iter();
    found.filter_map(|it| it.conflict).map(|it| *it).collect()
}

/// The area of each finding, to a hundredth.
fn areas(model: Model) -> Vec<f64> {
    let found = conflicts(model).into_iter();
    found
        .map(|it| (it.area_m2 * 100.0).round() / 100.0)
        .collect()
}

const NONE: [f64; 0] = [];

#[test]
fn a_material_over_itself_is_only_said_with_a_picture() {
    let twice = |material| part(vec![square(material), square(material)]);
    assert_eq!(areas(twice(RED)), NONE);
    assert_eq!(areas(twice(OAK)), [1.0]);
    // Two parts too. One without a material is as a plain one.
    let both = [(0, Mat4::IDENTITY), (0, Mat4::IDENTITY)];
    assert_eq!(areas(model(vec![vec![square(RED)]], &both)), NONE);
    assert_eq!(areas(model(vec![vec![square(OAK)]], &both)), [1.0]);
    let bare = || Surface {
        material: None,
        ..square(RED)
    };
    assert_eq!(areas(part(vec![bare(), bare()])), NONE);
    let found = findings(part(vec![bare(), square(RED)]));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].material, None);
    assert_eq!(
        found[0].what,
        "faces of the part \"thing\" (no material) and of the same part (material \"red\") share a \
         plane on 1.00 m², around (0.333, 0.667, 0): they flicker"
    );
}

#[test]
fn a_clear_material_only_flickers_with_one_that_hides() {
    let over = |one, other| areas(part(vec![square(one), square(other)]));
    assert_eq!(over(GLASS, RED), [1.0]);
    assert_eq!(over(WATER, OAK), [1.0]);
    assert_eq!(over(GLASS, WATER), NONE);
}

#[test]
fn faces_that_look_at_opposite_ways_are_not_said() {
    assert_eq!(areas(part(vec![square(RED), turned(square(BLUE))])), NONE);
    // A mirror turns the triangles over, and they are drawn turned back.
    let mirror = Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
    let meshes = || vec![vec![square(RED)], vec![at(square(BLUE), -Vec3::X)]];
    let places = [(0, Mat4::IDENTITY), (1, mirror)];
    assert_eq!(areas(model(meshes(), &places)), [1.0]);
    let back = Mat4::from_scale(Vec3::new(1.0, 1.0, -1.0));
    let places = [
        (0, Mat4::IDENTITY),
        (1, back * Mat4::from_translation(Vec3::X)),
    ];
    assert_eq!(areas(model(meshes(), &places)), NONE);
}

#[test]
fn a_picture_laid_over_a_wall_is_left_alone() {
    let over = |by: f32| {
        let small = ground(OAK, 0.5, 1);
        areas(part(vec![square(RED), at(small, Vec3::Z * by)]))
    };
    assert_eq!(over(0.0001), NONE);
    assert_eq!(over(0.00002), [0.25]);
}

#[test]
fn two_faces_that_cross_do_not_share_a_plane() {
    let tilted = |angle: f32| {
        let turn = Mat4::from_translation(Vec3::X * 0.5)
            * Mat4::from_rotation_y(angle)
            * Mat4::from_translation(-Vec3::X * 0.5);
        let places = [(0, Mat4::IDENTITY), (1, turn)];
        areas(model(vec![vec![square(RED)], vec![square(BLUE)]], &places))
    };
    assert_eq!(tilted(0.02), NONE);
    assert_eq!(tilted(0.002), NONE);
    // A twentieth of a millimetre at most from end to end.
    assert_eq!(tilted(0.00005), [1.0]);
}

#[test]
fn a_place_far_away_is_as_exact_as_its_numbers() {
    // The same two places, one in the points and the other by the part, turned.
    let turn = Mat4::from_rotation_y(0.7) * Mat4::from_rotation_x(0.4);
    let far = Vec3::new(700.3, -80.7, 410.1);
    let own = Mat4::from_translation(turn.transform_point3(far)) * turn;
    let places = [(0, turn), (1, own)];
    let meshes = vec![vec![at(square(RED), far)], vec![square(BLUE)]];
    assert_eq!(areas(model(meshes, &places)), [1.0]);
}

#[test]
fn a_place_that_several_cover_counts_once() {
    // Two shapes of one material, which overlap, over a third one.
    let left = square(RED);
    let right = at(square(RED), Vec3::X * 0.5);
    let whole = ground(BLUE, 2.0, 1);
    assert_eq!(areas(part(vec![left, right, whole])), [1.5]);
    // The same thing three times.
    let oak = || square(OAK);
    assert_eq!(areas(part(vec![oak(), oak(), oak()])), [1.0]);
}

#[test]
fn a_mesh_shown_many_times_is_measured_once_for_each_size() {
    let mesh = vec![square(RED), square(BLUE)];
    let along = |x: f32| Mat4::from_translation(Vec3::X * x);
    let places = [
        (0, along(0.0)),
        (0, along(10.0) * Mat4::from_rotation_y(1.0)),
        (0, along(20.0) * Mat4::from_scale(Vec3::splat(2.0))),
        (0, along(30.0) * Mat4::from_scale(Vec3::new(1.0, 3.0, 1.0))),
    ];
    let found = conflicts(model(vec![mesh], &places));
    let areas: Vec<f64> = found.iter().map(|it| it.area_m2).collect();
    for (area, wanted) in areas.iter().zip([1.0, 1.0, 4.0, 3.0]) {
        assert!((area - wanted).abs() < 1e-4, "{areas:?}");
    }
    // In the order of the parts, each at its own place.
    let objects: Vec<&str> = found.iter().map(|it| it.object.as_str()).collect();
    assert_eq!(objects, ["thing", "thing#2", "thing#3", "thing#4"]);
    for (conflict, x) in found.iter().zip([0.0, 10.0, 20.0, 30.0]) {
        assert!((conflict.at_m[0] - x).abs() < 2.0, "{:?}", conflict.at_m);
    }
}

#[test]
fn crumbs_on_a_large_model_are_not_said() {
    // 4 cm² of it, under a thousandth of the smaller one.
    let small = |side| at(ground(BLUE, side, 1), Vec3::new(2.98, 2.98, 0.0));
    let nearly = part(vec![ground(RED, 3.0, 1), small(3.0)]);
    assert_eq!(areas(nearly), NONE);
    // The same place is most of a small one.
    let found = conflicts(part(vec![ground(RED, 3.0, 1), small(0.02)]));
    assert_eq!(found.len(), 1);
    assert!((found[0].area_m2 - 4e-4).abs() < 1e-5, "{found:?}");
}

/// The time is written for whoever reads the log. The limit only stops what grows with the square.
#[test]
fn a_large_model_is_looked_at_in_little_time() {
    let time = |what: &str, model: Model, wanted: &[f64]| {
        let triangles = model.triangle_count();
        let start = Instant::now();
        assert_eq!(areas(model), wanted, "{what}");
        println!("{what}, {triangles} triangles: {:?}", start.elapsed());
        assert!(start.elapsed().as_secs() < 20, "{what}");
    };
    // 100,000 in one plane, under a carpet, then under as many.
    let fine = |material| ground(material, 10.0, 224);
    let carpet = at(ground(BLUE, 2.0, 1), Vec3::new(3.0, 3.0, 0.0));
    time("a ground", part(vec![fine(OAK)]), &NONE);
    time("a carpet", part(vec![fine(OAK), carpet]), &[4.0]);
    let moved = at(fine(BLUE), Vec3::new(0.013, 0.017, 0.0));
    time("two grounds", part(vec![fine(OAK), moved]), &[99.7]);

    // A million, on a hilly ground.
    let mut hills = ground(OAK, 100.0, 708);
    for place in &mut hills.positions {
        place.z = (place.x * 0.7).sin() * (place.y * 0.9).cos();
    }
    time("hills", part(vec![hills]), &NONE);

    // So many boxes in one place that comparing each with the others would never end. What is said is
    // never more than there is.
    let budget = &mut Budget::default();
    let solid = cuboid([1.0; 3], 0.0, Detail::Fine, budget).unwrap();
    let mut one = solid.surface(None, budget).unwrap();
    one.material = Some(OAK);
    let start = Instant::now();
    let found = conflicts(part(vec![one; 20_000]));
    println!("20,000 boxes in one place: {:?}", start.elapsed());
    assert!(start.elapsed().as_secs() < 20);
    assert!(found.iter().all(|it| it.area_m2 < 6.001), "{found:?}");
}

/// Nothing said would be taken for nothing wrong.
#[test]
fn a_model_that_shows_too_much_is_said_not_to_be_looked_at() {
    // 20,002 triangles each time.
    let many = |count: usize| {
        let mesh = vec![
            ground(RED, 1.0, 100),
            at(square(BLUE), Vec3::new(0.0, 0.0, 1.0)),
        ];
        let place = |at: usize| (0, Mat4::from_translation(Vec3::X * 2.0 * at as f32));
        let places: Vec<_> = (0..count).map(place).collect();
        findings_of(model(vec![mesh], &places), FindingKind::NotRead)
    };
    assert_eq!(many(2), []);
    let said = many(200);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].what.contains("share a plane"), "{said:?}");
}
