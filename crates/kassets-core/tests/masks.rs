//! The masks of a layer, told from the shape of a model.

#[allow(dead_code)]
mod shapes;

use std::fmt::Write as _;

use kassets_core::glam::{Mat4, Vec2, Vec3, Vec3Swizzles};
use kassets_core::masks::{Amounts, Kind, Masks, NoMasks, amounts, from_above, patches, reach_of};
use kassets_core::model::{Mesh, Model, Part, Surface};

/// A model of one part for each surface.
fn model(surfaces: impl IntoIterator<Item = Surface>) -> Model {
    placed(surfaces, Mat4::IDENTITY)
}

fn placed(surfaces: impl IntoIterator<Item = Surface>, world: Mat4) -> Model {
    let mut model = Model::default();
    for surface in surfaces {
        model.parts.push(Part {
            name: String::new(),
            rank: model.parts.len() + 1,
            parent: None,
            local: world,
            world,
            mesh: Some(model.meshes.len()),
        });
        model.meshes.push(Mesh {
            name: String::new(),
            surfaces: vec![surface],
        });
    }
    model
}

fn masks(model: &Model) -> Masks {
    Masks::new(model, &|| true).unwrap()
}

/// Some places of each face: the middle, near the corners, and on the sides.
const WEIGHTS: [[f32; 3]; 10] = [
    [1.0 / 3.0, 1.0 / 3.0, 1.0 / 3.0],
    [0.96, 0.02, 0.02],
    [0.02, 0.96, 0.02],
    [0.02, 0.02, 0.96],
    [0.5, 0.5, 0.0],
    [0.0, 0.5, 0.5],
    [0.5, 0.0, 0.5],
    [0.8, 0.1, 0.1],
    [0.1, 0.8, 0.1],
    [0.1, 0.1, 0.8],
];

struct Place {
    face: usize,
    weights: [f32; 3],
    at: Vec3,
    /// By the way the corners of the triangle turn.
    normal: Vec3,
}

/// Places all over a model, in the order of its triangles.
fn places(model: &Model) -> Vec<Place> {
    let mut places = Vec::new();
    let mut face = 0;
    for part in &model.parts {
        for surface in &model.meshes[part.mesh.unwrap()].surfaces {
            for triangle in &surface.triangles {
                let corners = triangle.map(|i| surface.positions[i as usize]);
                let [a, b, c] = corners.map(|corner| part.world.transform_point3(corner));
                let normal = (b - a).cross(c - a).normalize_or_zero();
                places.extend(WEIGHTS.map(|weights| Place {
                    face,
                    weights,
                    at: a * weights[0] + b * weights[1] + c * weights[2],
                    normal,
                }));
                face += 1;
            }
        }
    }
    places
}

fn away(masks: &Masks, place: &Place) -> [f32; 2] {
    masks.away(place.face, place.at, place.weights)
}

fn at(masks: &Masks, place: &Place) -> Amounts {
    masks.at(place.face, place.at, place.weights, masks.length())
}

/// `count` equal cells from one place to another.
fn cuts(from: f32, to: f32, count: u16) -> Vec<f32> {
    let share = |i| f32::from(i) / f32::from(count);
    (0..=count).map(|i| from + (to - from) * share(i)).collect()
}

fn block(min: Vec3, max: Vec3, cells: [u16; 3], other_way: bool) -> Surface {
    let [x, y, z] = [0, 1, 2].map(|axis| cuts(min[axis], max[axis], cells[axis]));
    shapes::blocks([&x, &y, &z], other_way, |_, _, _| Some(0)).surface
}

/// How far a place on a block is from the nearest of its twelve edges.
fn to_edge(place: Vec3, min: Vec3, max: Vec3) -> f32 {
    let mut away = (place - min).abs().min((place - max).abs()).to_array();
    away.sort_by(f32::total_cmp);
    away[0].hypot(away[1])
}

// ---------------------------------------------------------------- edges

#[test]
fn the_edges_of_a_box_are_thin_lines() {
    let (min, max) = (Vec3::new(-0.5, 0.0, -0.3), Vec3::new(0.5, 0.4, 0.3));
    // Twelve triangles, then a thousand.
    for cells in [1, 13] {
        for other_way in [false, true] {
            let model = model([block(min, max, [cells; 3], other_way)]);
            let masks = masks(&model);
            for place in places(&model) {
                let [edge, hollow] = away(&masks, &place);
                let truth = to_edge(place.at, min, max).min(masks.reach());
                assert!((edge - truth).abs() < 1e-4, "{edge} for {truth}");
                assert!((hollow - masks.reach()).abs() < 1e-6, "{hollow}");
            }
        }
    }
    // Faces smaller than the fade, which only have a distance for each corner.
    let max = Vec3::new(1.0, 0.12, 0.12);
    let model = model([block(Vec3::ZERO, max, [189, 23, 23], false)]);
    let masks = masks(&model);
    assert!(masks.of_faces().is_empty());
    for place in places(&model) {
        let truth = to_edge(place.at, Vec3::ZERO, max).min(masks.reach());
        let edge = away(&masks, &place)[0];
        assert!((edge - truth).abs() < 0.005, "{edge} for {truth}");
    }
}

/// A bar along Z, by the outline of its end, which turns counter-clockwise.
fn bar(outline: &[Vec2], from: f32, to: f32) -> Surface {
    let count = outline.len() as u32;
    let mut surface = Surface::default();
    for z in [from, to] {
        let ring = outline.iter().map(|point| point.extend(z));
        surface.positions.extend(ring);
    }
    for i in 0..count {
        let next = (i + 1) % count;
        let sides = [[i, next, next + count], [i, next + count, i + count]];
        surface.triangles.extend(sides);
        if i > 1 {
            let ends = [[0, i, i - 1], [count, count + i - 1, count + i]];
            surface.triangles.extend(ends);
        }
    }
    surface
}

/// A square of a side of 0.6 whose corners are round, in some steps.
fn round_square(radius: f32, steps: u8) -> Vec<Vec2> {
    let mut outline = Vec::new();
    for (turn, corner) in [
        (0_u8, (1.0, 1.0)),
        (1, (-1.0, 1.0)),
        (2, (-1.0, -1.0)),
        (3, (1.0, -1.0)),
    ] {
        for step in 0..=steps {
            let share = f32::from(turn) + f32::from(step) / f32::from(steps);
            let towards = Vec2::from_angle(share * std::f32::consts::FRAC_PI_2);
            outline.push(Vec2::from(corner) * (0.3 - radius) + towards * radius);
        }
    }
    outline
}

#[test]
fn a_round_edge_is_an_edge() {
    let radius = 0.005;
    for steps in [1, 2, 3, 8, 24] {
        let model = model([bar(&round_square(radius, steps), 0.0, 1.0)]);
        let masks = masks(&model);
        let (mut on_round, mut on_flat) = (0, 0);
        for place in places(&model) {
            if place.at.z < 0.1 || place.at.z > 0.9 {
                continue;
            }
            // One edge all over the round, and nothing in the middle of the sides.
            let edge = at(&masks, &place).edge;
            let side = place.at.truncate().abs();
            if side.min_element() > 0.3 - radius {
                assert!(edge > 0.8, "{edge} in {steps} steps, at {side}");
                on_round += 1;
            } else if side.min_element() < 0.3 - radius - masks.length() {
                assert_eq!(edge, 0.0, "in {steps} steps, at {side}");
                on_flat += 1;
            }
        }
        assert!(on_round > 0 && on_flat > 0, "{on_round} and {on_flat}");
    }

    // A wide cylinder is round and has no edge but those of its ends.
    let ring = |i: u8| Vec2::from_angle(f32::from(i) / 48.0 * std::f32::consts::TAU) * 0.3;
    let cylinder = model([bar(&(0..48).map(ring).collect::<Vec<_>>(), 0.0, 1.0)]);
    let masks_of_it = masks(&cylinder);
    for line in masks_of_it.lines() {
        assert!(
            line.kind == Kind::Edge && line.from.z == line.to.z,
            "{line:?}"
        );
    }
    // Neither has a gentle wave, nor the border of a sheet.
    let mut wave = Surface::default();
    for z in 0..=40_u16 {
        for x in 0..=40_u16 {
            let (x, z) = (f32::from(x) / 40.0, f32::from(z) / 40.0);
            let height = 0.03 * (x * 6.0).sin() * (z * 6.0).cos();
            wave.positions.push(Vec3::new(x, height, z));
        }
    }
    for z in 0..40 {
        for x in 0..40 {
            let a = z * 41 + x;
            wave.triangles
                .extend([[a, a + 41, a + 42], [a, a + 42, a + 1]]);
        }
    }
    let wave = masks(&model([wave]));
    assert!(wave.lines().is_empty());
    assert!(
        wave.corners()
            .iter()
            .flatten()
            .all(|corner| *corner == [255; 2])
    );
}

// ---------------------------------------------------------------- hollows

const LOW: [Vec3; 2] = [Vec3::new(-0.5, 0.0, -0.4), Vec3::new(0.5, 0.4, 0.4)];
/// Half of the side of the box that is over the other.
const HALF: f32 = 0.2;

fn over(from: f32) -> Surface {
    let (min, max) = (Vec3::new(-HALF, from, -HALF), Vec3::new(HALF, 0.8, HALF));
    block(min, max, [8; 3], false)
}

/// The two boxes in one mesh whose corners are shared.
fn melted() -> Surface {
    let (x, z) = ([-0.5, -HALF, 0.0, HALF, 0.5], [-0.4, -HALF, 0.0, HALF, 0.4]);
    let y = [0.0, 0.4, 0.8];
    let made = shapes::blocks([&x, &y, &z], false, |x, y, z| {
        let inside = |at: usize| at == 1 || at == 2;
        (y == 0 || (inside(x) && inside(z))).then_some(y)
    });
    made.surface
}

#[test]
fn the_hollow_between_two_boxes_is_one() {
    let low = || block(LOW[0], LOW[1], [1; 3], false);
    let mut one_mesh = model([low()]);
    one_mesh.meshes[0].surfaces.push(over(0.4));
    let cases = [
        ("melted together", model([melted()])),
        ("touch", model([low(), over(0.4)])),
        ("touch, in one mesh", one_mesh),
        (
            "a tenth of a millimetre apart",
            model([low(), over(0.4001)]),
        ),
        ("a millimetre inside", model([low(), over(0.399)])),
        ("far inside", model([low(), over(0.31)])),
    ];
    for (name, model) in cases {
        let masks = masks(&model);
        let mut seen = 0;
        for place in places(&model) {
            let out = place.at.xz().abs().max_element() - HALF;
            let on_low = (place.at.y - 0.4).abs() < 1e-5 && place.normal.y > 0.5;
            let on_over = place.at.y > 0.4002 && place.normal.y.abs() < 0.5;
            if !(on_low && out > 1e-4 || on_over) {
                continue;
            }
            // From the square where they meet.
            let past = (place.at.xz().abs() - Vec2::splat(HALF)).max(Vec2::ZERO);
            let truth = past.length().hypot(place.at.y - 0.4).min(masks.reach());
            let [_, hollow] = away(&masks, &place);
            assert!(
                (hollow - truth).abs() < 3e-4,
                "{name}: {hollow} for {truth}"
            );
            let amounts = at(&masks, &place);
            // Away from the upright edges, which end there.
            let along = place.at.xz().abs().min_element();
            if truth < 0.01 && along < HALF - masks.length() * 1.2 {
                assert!(
                    amounts.hollow > 0.55 && amounts.edge == 0.0,
                    "{name}: {amounts:?}"
                );
                seen += 1;
            }
        }
        assert!(seen > 0, "{name}");
    }
    // Five millimetres are between them.
    let apart = masks(&model([low(), over(0.405)]));
    assert!(apart.lines().iter().all(|line| line.kind == Kind::Edge));
}

#[test]
fn an_edge_and_a_hollow_are_never_the_same_place() {
    let low = block(LOW[0], LOW[1], [1; 3], false);
    for model in [
        model([shapes::cushion_on_frame().mesh(40).surface]),
        model([low, over(0.35)]),
        model([melted()]),
    ] {
        let masks = masks(&model);
        let (mut edges, mut hollows) = (0, 0);
        for place in places(&model) {
            let amounts = at(&masks, &place);
            let both = [amounts.edge, amounts.hollow];
            assert!(both.iter().all(|amount| (0.0..=1.0).contains(amount)));
            assert!(both.contains(&0.0), "{amounts:?} at {}", place.at);
            edges += usize::from(amounts.edge > 0.5);
            hollows += usize::from(amounts.hollow > 0.5);
        }
        assert!(edges > 0 && hollows > 0, "{edges} and {hollows}");
    }
    let of = |edge, hollow| amounts([edge, hollow], 0.02);
    let mask = |edge, hollow| Amounts { edge, hollow };
    assert_eq!(of(0.0, 1.0), mask(1.0, 0.0));
    assert_eq!(of(1.0, 0.0), mask(0.0, 1.0));
    assert_eq!(of(0.01, 0.01), mask(0.0, 0.0));
    assert_eq!(of(0.0, 0.0), mask(0.0, 0.0));
    assert_eq!(of(0.01, 1.0), mask(0.5, 0.0));
}

// ---------------------------------------------------------------- the same shape, told otherwise

#[test]
fn the_masks_do_not_depend_on_how_the_mesh_is_cut() {
    let two = |world| {
        let low = block(LOW[0], LOW[1], [3; 3], false);
        placed([low, over(0.37)], world)
    };
    let chair = |world| placed([shapes::armchair().mesh(25).surface], world);
    // By quarters: the lengths follow the box around the model, which is another one when it is
    // turned by less.
    let quarter = std::f32::consts::FRAC_PI_2;
    let turned = Mat4::from_rotation_y(quarter) * Mat4::from_rotation_x(quarter);
    let moved = Mat4::from_translation(Vec3::new(3.0, 1.0, -2.0));
    let worlds = [
        ("in centimetres", Mat4::from_scale(Vec3::splat(0.01))),
        ("large", Mat4::from_scale(Vec3::splat(100.0))),
        ("in a mirror", Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0))),
        ("turned and moved", moved * turned),
    ];
    for (still, others) in [
        (
            two(Mat4::IDENTITY),
            worlds.map(|(name, world)| (name, two(world))),
        ),
        (
            chair(Mat4::IDENTITY),
            worlds.map(|(name, world)| (name, chair(world))),
        ),
    ] {
        let known: Vec<_> = {
            let masks = masks(&still);
            let places = places(&still);
            places.iter().map(|place| at(&masks, place)).collect()
        };
        let same = |name: &str, other: &Model, own: &dyn Fn(usize) -> usize| {
            let masks = masks(other);
            let mut different = 0;
            for (rank, place) in places(other).iter().enumerate() {
                let (one, two) = (known[own(rank)], at(&masks, place));
                let most = (one.edge - two.edge)
                    .abs()
                    .max((one.hollow - two.hollow).abs());
                different += usize::from(most > 0.02);
            }
            let count = known.len();
            assert!(different * 200 < count, "{name}: {different} of {count}");
        };
        for (name, other) in &others {
            same(name, other, &|rank| rank);
        }

        // The faces of each part in another order, each with its own corners.
        let mut shuffled = still.clone();
        let mut order = Vec::new();
        for mesh in &mut shuffled.meshes {
            let surface = &mut mesh.surfaces[0];
            let count = surface.triangles.len();
            let step = [7919, 7927]
                .into_iter()
                .find(|step| !count.is_multiple_of(*step));
            let first = order.len();
            let own: Vec<usize> = (0..count).map(|i| i * step.unwrap() % count).collect();
            let corners = own.iter().flat_map(|&face| surface.triangles[face]);
            surface.positions = corners.map(|i| surface.positions[i as usize]).collect();
            let corners = (0..count as u32).map(|i| [i * 3, i * 3 + 1, i * 3 + 2]);
            surface.triangles = corners.collect();
            order.extend(own.iter().map(|face| first + face));
        }
        let places = WEIGHTS.len();
        same("in another order", &shuffled, &|rank| {
            order[rank / places] * places + rank % places
        });

        // One face in thirty turns its back.
        let mut turned = still.clone();
        for mesh in &mut turned.meshes {
            for triangle in mesh.surfaces[0].triangles.iter_mut().skip(7).step_by(30) {
                triangle.swap(1, 2);
            }
        }
        let faces: Vec<_> = still
            .meshes
            .iter()
            .map(|mesh| mesh.surfaces[0].triangles.len())
            .collect();
        same("turned over", &turned, &|rank| {
            let (mut face, place) = (rank / places, rank % places);
            for &count in &faces {
                if face < count {
                    break;
                }
                face -= count;
            }
            // The places of such a face, with two of its corners exchanged.
            let exchanged = [0, 1, 3, 2, 6, 5, 4, 7, 9, 8];
            if face % 30 == 7 {
                rank - place + exchanged[place]
            } else {
                rank
            }
        });
    }
}

// ---------------------------------------------------------------- what the document says

/// The shape, the cells along its longest side, the share of its area that is more than half an
/// edge, the same for a hollow, in hundredths, and the lines of a face, in the mean.
const MEASURED: [(&str, u32, [f64; 3]); 18] = [
    ("armchair", 70, [2.8, 4.0, 3.2]),
    ("armchair", 40, [2.4, 3.0, 2.8]),
    ("armchair", 25, [2.4, 2.0, 3.3]),
    ("box on box", 70, [2.7, 1.4, 2.5]),
    ("box on box", 40, [3.1, 1.6, 1.9]),
    ("box on box", 25, [2.2, 0.1, 1.8]),
    ("grooved cylinder", 70, [2.5, 0.4, 1.6]),
    ("grooved cylinder", 40, [0.2, 0.0, 0.8]),
    ("grooved cylinder", 25, [1.2, 0.0, 2.2]),
    ("cushion on frame", 70, [4.2, 7.8, 4.4]),
    ("cushion on frame", 40, [2.3, 5.2, 3.0]),
    ("cushion on frame", 25, [0.9, 0.5, 2.0]),
    ("mug", 70, [1.9, 2.8, 2.6]),
    ("mug", 40, [4.6, 3.9, 4.1]),
    ("mug", 25, [14.5, 1.3, 6.5]),
    ("lamp", 70, [3.3, 1.2, 2.5]),
    ("lamp", 40, [7.9, 0.2, 2.4]),
    ("lamp", 25, [5.7, 0.1, 2.7]),
];

#[test]
fn the_masks_are_what_the_document_says() {
    let shapes = [
        shapes::armchair(),
        shapes::box_on_box(),
        shapes::grooved_cylinder(),
        shapes::cushion_on_frame(),
        shapes::mug(),
        shapes::lamp(),
    ];
    let mut all = String::new();
    let mut wrong = 0;
    for (name, cells, expected) in MEASURED {
        let shape = shapes.iter().find(|shape| shape.name == name).unwrap();
        let model = model([shape.mesh(cells).surface]);
        let masks = masks(&model);
        let surface = &model.meshes[0].surfaces[0];
        let (mut edges, mut hollows, mut whole) = (0.0, 0.0, 0.0);
        for (face, triangle) in surface.triangles.iter().enumerate() {
            let [a, b, c] = triangle.map(|i| surface.positions[i as usize]);
            let area = f64::from((b - a).cross(c - a).length());
            let (far, near) = (2.0 / 3.0, 1.0 / 6.0);
            for weights in [
                [1.0 / 3.0; 3],
                [far, near, near],
                [near, far, near],
                [near, near, far],
            ] {
                let at = a * weights[0] + b * weights[1] + c * weights[2];
                let amounts = masks.at(face, at, weights, masks.length());
                edges += area * f64::from(u8::from(amounts.edge > 0.5));
                hollows += area * f64::from(u8::from(amounts.hollow > 0.5));
                whole += area;
            }
        }
        let faces = surface.triangles.len();
        let lines = masks.of_faces().len() as f64 / faces as f64;
        let found = [edges / whole * 100.0, hollows / whole * 100.0, lines];
        let same = found
            .iter()
            .zip(expected)
            .all(|(a, b)| (a - b).abs() < 0.15);
        wrong += usize::from(!same);
        writeln!(all, "{same} {name} {cells} ({faces} faces): {found:.1?}").unwrap();
    }
    assert!(wrong == 0, "{wrong} are not as written:\n{all}");
}

// ---------------------------------------------------------------- damaged and hostile models

#[test]
fn a_damaged_mesh_has_masks() {
    let mut surface = shapes::armchair().mesh(25).surface;
    let not_a_number = surface.positions.len() as u32;
    surface.positions.push(Vec3::new(0.0, f32::NAN, 0.0));
    surface.positions.push(Vec3::splat(f32::INFINITY));
    let [a, b, c] = surface.triangles[0];
    surface.triangles.extend([
        [a, a, b],
        [a, b, not_a_number],
        [a, b, not_a_number + 1],
        // The third face of an edge, and the same face twice.
        [a, b, not_a_number - 1],
        [a, b, c],
    ]);
    // Hundreds of faces around one edge.
    let fan = surface.positions.len() as u32;
    for i in 0..600_u16 {
        let (sin, cos) = (f32::from(i) / 100.0).sin_cos();
        surface
            .positions
            .push(Vec3::new(cos * 0.4, 0.4 + sin * 0.4, 0.0));
        surface.triangles.push([a, b, fan + u32::from(i)]);
    }
    let model_of_it = model([surface]);
    let masks_of_it = masks(&model_of_it);
    let (mut edges, mut hollows) = (0, 0);
    for place in places(&model_of_it) {
        let amounts = at(&masks_of_it, &place);
        edges += usize::from(amounts.edge > 0.5);
        hollows += usize::from(amounts.hollow > 0.5);
        if place.at.is_finite() {
            let both = [amounts.edge, amounts.hollow];
            assert!(both.iter().all(|amount| (0.0..=1.0).contains(amount)));
        }
    }
    assert!(edges > 0 && hollows > 0);

    // Nothing whole at all.
    let one = |positions: [Vec3; 3]| Surface {
        positions: positions.to_vec(),
        triangles: vec![[0, 1, 2]],
        ..Surface::default()
    };
    let good = [Vec3::ZERO, Vec3::Z, Vec3::X];
    for model in [
        Model::default(),
        model([Surface::default()]),
        model([one([Vec3::ONE; 3])]),
        model([one([Vec3::NAN; 3])]),
        model([one(good)]),
        placed([one(good)], Mat4::from_scale(Vec3::NAN)),
        placed([one(good)], Mat4::from_scale(Vec3::ZERO)),
    ] {
        let masks = masks(&model);
        assert!(masks.lines().is_empty());
        assert_eq!(masks.corners().len(), model.triangle_count());
        assert!(
            masks
                .corners()
                .iter()
                .flatten()
                .all(|corner| *corner == [255; 2])
        );
    }
}

/// Every face goes through every other one.
#[test]
fn faces_that_all_cross_do_not_take_the_square_of_their_number() {
    let mut surface = Surface::default();
    for i in 0..800_u16 {
        let turn = Mat4::from_rotation_y(f32::from(i) * 2.4) * Mat4::from_rotation_x(f32::from(i));
        let corners = [
            Vec3::X,
            Vec3::new(-0.5, 0.0, 0.8),
            Vec3::new(-0.5, 0.0, -0.8),
        ];
        let first = surface.positions.len() as u32;
        surface
            .positions
            .extend(corners.map(|corner| turn.transform_point3(corner)));
        surface.triangles.push([first, first + 1, first + 2]);
    }
    let masks = masks(&model([surface]));
    assert!(masks.lines().len() < 800 * 40, "{}", masks.lines().len());
    assert!(masks.of_faces().len() <= 800 * 256);
}

#[test]
fn masks_that_are_not_wanted_any_more_are_given_up() {
    let chair = model([shapes::armchair().mesh(25).surface]);
    assert_eq!(
        Masks::new(&chair, &|| false).unwrap_err(),
        NoMasks::NotWanted
    );
    // It is asked while they are made too.
    let asked = std::cell::Cell::new(0);
    let few = || {
        asked.set(asked.get() + 1);
        asked.get() < 3
    };
    assert_eq!(Masks::new(&chair, &few).unwrap_err(), NoMasks::NotWanted);
    assert_eq!(asked.get(), 3);

    // The same mesh shown a thousand times.
    let mut many = model([shapes::armchair().mesh(25).surface]);
    many.parts = vec![many.parts[0].clone(); 1_000];
    assert_eq!(Masks::new(&many, &|| true).unwrap_err(), NoMasks::TooLarge);
}

#[test]
fn the_faces_are_those_of_each_part() {
    let thing = || block(LOW[0], LOW[1], [1; 3], false);
    let mut model = model([thing(), thing()]);
    model.meshes[0].surfaces.push(Surface::default());
    model.meshes[0].surfaces.push(thing());
    // The third part shows the first mesh again.
    model.parts.push(model.parts[0].clone());
    let masks = masks(&model);
    let first = |part, surface| masks.first_face(part, surface);
    assert_eq!(
        [first(0, 0), first(0, 1), first(0, 2)],
        [Some(0), None, Some(12)]
    );
    assert_eq!(
        [first(1, 0), first(2, 0), first(2, 2)],
        [Some(24), Some(36), Some(48)]
    );
    assert_eq!(first(3, 0), None);
    assert_eq!(masks.corners().len(), 60);
    assert_eq!(masks.starts().len(), 61);
}

// ---------------------------------------------------------------- the two that need no computing

#[test]
fn what_looks_up_is_told_by_the_direction() {
    assert_eq!(from_above(Vec3::Y), 1.0);
    assert_eq!(from_above(Vec3::X), 0.0);
    assert_eq!(from_above(Vec3::NEG_Y), 0.0);
    let slope = from_above(Vec3::new(0.6, 0.8, 0.0));
    assert!((slope - 0.844).abs() < 0.001, "{slope}");
}

/// The numbers of `docs/masks.md`: a shader has to find the same.
#[test]
fn the_patches_are_the_same_each_time() {
    for (place, expected) in [
        ([0.1, 0.2, 0.3], 1.0),
        ([-0.4, 0.7, 0.05], 0.3684),
        ([0.33, -0.21, 1.4], 0.0),
        ([2.5, 0.4, -0.9], 1.0),
        ([-1.1, 0.0, 0.7], 0.0724),
    ] {
        let found = patches(Vec3::from(place), 0.04);
        assert!((found - expected).abs() < 1e-3, "{found} at {place:?}");
    }
    // They follow the size of the model, and cover about half of it.
    let reach = reach_of(2.0);
    let (mut covered, mut bare) = (0, 0);
    for x in 0..60_u8 {
        for y in 0..60_u8 {
            let place = Vec3::new(f32::from(x), f32::from(y), 7.0) * 0.03;
            let own = patches(place, reach);
            assert!((patches(place * 8.0, reach * 8.0) - own).abs() < 1e-3);
            covered += usize::from(own > 0.9);
            bare += usize::from(own < 0.1);
        }
    }
    assert!(covered > 400 && bare > 400, "{covered} and {bare}");
    // A place that is no number, or out of reach, is still an answer.
    let far = patches(Vec3::splat(1e30), reach);
    assert!((0.0..=1.0).contains(&far), "{far}");
}
