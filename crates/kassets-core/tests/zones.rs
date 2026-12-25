//! A zone chosen on the shape of a model: the region that grows from a click, and the brush.

mod shapes;

use std::fmt::Write as _;
use std::path::Path;

use kassets_core::glam::{Mat4, Vec2, Vec3};
use kassets_core::model::Surface;
use kassets_core::zones::{Shape, Spot, Weights};
use kassets_core::{Folder, Limits, read_model};

use shapes::Made;

fn shape(made: &Made) -> Shape {
    Shape::new([&made.surface], Mat4::IDENTITY)
}

fn click(shape: &Shape, (from, towards): (Vec3, Vec3)) -> Spot {
    shape.hit(from, towards).expect("the click is on the shape")
}

/// How much of a face is taken.
fn share(face: [f32; 3]) -> f64 {
    f64::from(face.iter().sum::<f32>()) / 3.0
}

fn area(surface: &Surface, face: usize) -> f64 {
    let [a, b, c] = surface.triangles[face].map(|i| surface.positions[i as usize].as_dvec3());
    (b - a).cross(c - a).length() / 2.0
}

/// The area two zones share over the area of either.
fn overlap(surface: &Surface, one: impl Fn(usize) -> f64, two: impl Fn(usize) -> f64) -> f64 {
    let (mut both, mut either) = (0.0, 0.0);
    for face in 0..surface.triangles.len() {
        let area = area(surface, face);
        both += area * one(face).min(two(face));
        either += area * one(face).max(two(face));
    }
    both / either
}

/// The same with a piece as it was modelled.
fn found(made: &Made, weights: &Weights, piece: usize) -> f64 {
    let taken = |face: usize| share(weights.corners()[face]);
    let wanted = |face: usize| f64::from(u8::from(made.pieces[face] == piece));
    overlap(&made.surface, taken, wanted)
}

fn first(shape: &Shape, at: (Vec3, Vec3)) -> Weights {
    let region = shape.region(click(shape, at));
    region.weights(region.first_reach())
}

/// The triangles of one mesh after those of another.
fn together(mut one: Surface, two: &Surface) -> Surface {
    let first = one.positions.len() as u32;
    one.positions.extend(&two.positions);
    let moved = two.triangles.iter().map(|t| t.map(|corner| corner + first));
    one.triangles.extend(moved);
    one
}

/// Its own vertices for each triangle, as a file with hard edges has them.
fn apart(surface: &Surface) -> Surface {
    let corners = surface.triangles.iter().flatten();
    let positions: Vec<Vec3> = corners.map(|&i| surface.positions[i as usize]).collect();
    let triangles = (0..positions.len() as u32)
        .step_by(3)
        .map(|i| [i, i + 1, i + 2]);
    Surface {
        triangles: triangles.collect(),
        positions,
        ..Surface::default()
    }
}

const DOWN: Vec3 = Vec3::NEG_Y;

// ---------------------------------------------------------------- the region

#[test]
fn a_click_on_the_seat_takes_the_seat() {
    let chair = shapes::armchair();
    let made = chair.mesh(70);
    let shape = shape(&made);
    for &at in &chair.clicks {
        let found = found(&made, &first(&shape, at), chair.wanted);
        assert!(found > 0.88, "{found:.2} from {at:?}");
    }
}

/// The simplified chair of the demo is one mesh with one material, of about five thousand triangles. Its seat
/// was modelled as a pad that closes on itself, held by a shell: a click on it takes that pad, all of it and
/// nothing else, and no hollow stops it before.
#[test]
fn a_click_on_the_seat_of_the_demo_chair_takes_its_pad() {
    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/demo");
    let folder = Folder::open(&demo).unwrap();
    let read = |name: &str| {
        let read = read_model(&folder, &demo.join(name), &Limits::default());
        read.unwrap().model
    };
    let detailed = read("chair.glb");
    let seat = detailed.part_at("chair/frame/seat").unwrap();
    let seat = detailed.part_bounds(seat).unwrap();
    let simple = read("chair_simple.glb");
    let surface = &simple.meshes[0].surfaces[0];
    let shape = Shape::new([surface], Mat4::IDENTITY);
    for (x, z) in [
        (0.0, 0.05),
        (0.1, 0.1),
        (-0.12, 0.0),
        (0.1, -0.1),
        (0.0, 0.18),
    ] {
        let weights = first(&shape, (Vec3::new(x, 2.0, z), DOWN));
        let faces = weights.corners().iter().enumerate();
        let taken: Vec<usize> = faces
            .filter(|it| share(*it.1) > 0.5)
            .map(|it| it.0)
            .collect();
        assert_eq!(taken.len(), 220, "from {x} {z}");
        for face in taken {
            for corner in surface.triangles[face] {
                let at = surface.positions[corner as usize];
                let is_in = at.cmpge(seat.min - 0.005).all() && at.cmple(seat.max + 0.005).all();
                assert!(is_in, "{at} is not of the seat");
            }
        }
    }
}

/// What is measured, as `docs/zones.md` gives it: the shape, the cells of the grid along its longest
/// side, the overlap of the first reach for each click, and the best that the reach can do for the
/// click that is the worst. The method was set on the first three shapes, and only tried on the
/// others.
const MEASURED: [(&str, u32, &[f64], f64); 18] = [
    (
        "armchair",
        70,
        &[0.94, 0.93, 0.95, 0.94, 0.95, 0.93, 0.91, 0.91],
        0.90,
    ),
    (
        "armchair",
        40,
        &[0.93, 0.92, 0.94, 0.91, 0.95, 0.94, 0.85, 0.87],
        0.87,
    ),
    (
        "armchair",
        25,
        &[0.80, 0.77, 0.83, 0.78, 0.82, 0.81, 0.23, 0.23],
        0.62,
    ),
    (
        "box on box",
        70,
        &[0.97, 0.98, 0.95, 0.97, 0.96, 0.95],
        0.99,
    ),
    (
        "box on box",
        40,
        &[0.98, 0.98, 0.98, 0.98, 0.97, 0.98],
        0.98,
    ),
    (
        "box on box",
        25,
        &[0.97, 0.97, 0.97, 0.97, 0.97, 0.97],
        0.97,
    ),
    (
        "grooved cylinder",
        70,
        &[0.99, 0.99, 0.99, 0.99, 0.99],
        0.99,
    ),
    (
        "grooved cylinder",
        40,
        &[0.59, 0.91, 0.59, 0.59, 0.98],
        0.71,
    ),
    (
        "grooved cylinder",
        25,
        &[0.67, 0.83, 0.58, 0.63, 0.90],
        0.61,
    ),
    (
        "cushion on frame",
        70,
        &[0.98, 0.98, 0.98, 0.98, 0.97, 0.98],
        0.97,
    ),
    (
        "cushion on frame",
        40,
        &[0.97, 0.96, 0.97, 0.96, 0.95, 0.96],
        0.97,
    ),
    (
        "cushion on frame",
        25,
        &[0.93, 0.92, 0.91, 0.92, 0.62, 0.88],
        0.64,
    ),
    ("mug", 70, &[0.97, 0.97, 0.96, 0.97], 0.96),
    ("mug", 40, &[0.95, 0.95, 0.88, 0.92], 0.88),
    ("mug", 25, &[0.74, 0.75, 0.22, 0.62], 0.39),
    ("lamp", 70, &[0.95, 0.95, 0.94, 0.95], 1.00),
    ("lamp", 40, &[0.91, 0.91, 0.90, 0.90], 0.99),
    ("lamp", 25, &[0.76, 0.78, 0.76, 0.76], 1.00),
];

#[test]
fn the_first_reach_gives_what_the_document_says() {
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
    for (name, cells, expected, expected_best) in MEASURED {
        let model = shapes.iter().find(|shape| shape.name == name).unwrap();
        let made = model.mesh(cells);
        let shape = shape(&made);
        let mut firsts = Vec::new();
        let mut worst_best = 1.0_f64;
        for &at in &model.clicks {
            let region = shape.region(click(&shape, at));
            let at_reach = |reach| found(&made, &region.weights(reach), model.wanted);
            firsts.push(at_reach(region.first_reach()));
            let bests = (1..=30_u8).map(|step| at_reach(f32::from(step) / 30.0));
            worst_best = worst_best.min(bests.fold(0.0, f64::max));
        }
        let near = |a: f64, b: f64| (a - b).abs() < 0.02;
        let same = firsts.len() == expected.len()
            && firsts.iter().zip(expected).all(|(&a, &b)| near(a, b))
            && near(worst_best, expected_best);
        wrong += usize::from(!same);
        let faces = made.pieces.len();
        writeln!(
            all,
            "{same} {name} {cells} ({faces} faces): {firsts:.2?} {worst_best:.2}"
        )
        .unwrap();
    }
    assert!(wrong == 0, "{wrong} are not as written:\n{all}");
}

#[test]
fn the_reach_grows_and_shrinks_the_region() {
    let chair = shapes::armchair();
    let made = chair.mesh(40);
    let shape = shape(&made);
    let region = shape.region(click(&shape, chair.clicks[0]));
    let mut before = region.weights(0.0);
    assert_eq!(before, shape.nothing());
    let mut different = 0;
    for step in 1..=50_u8 {
        let now = region.weights(f32::from(step) / 50.0);
        let pairs = before.corners().iter().flatten();
        let mut pairs = pairs.zip(now.corners().iter().flatten());
        assert!(pairs.all(|(before, now)| before <= now), "at step {step}");
        different += usize::from(now != before);
        before = now;
    }
    assert!(different > 30, "only {different} steps change something");
    // Out of its range, and not a number.
    assert_eq!(region.weights(2.0), before);
    assert_eq!(region.weights(-1.0), shape.nothing());
    assert_eq!(region.weights(f32::NAN), shape.nothing());
}

#[test]
fn the_end_of_the_reach_is_the_loose_piece() {
    let chair = shapes::block_chair(0.05, false);
    let count = chair.surface.triangles.len();
    let mut other = shapes::block_chair(0.0, true).surface;
    for place in &mut other.positions {
        *place += Vec3::X;
    }
    // Each triangle has its own corners: they touch by their places only.
    let surface = apart(&together(chair.surface, &other));
    let shape = Shape::new([&surface], Mat4::IDENTITY);
    let region = shape.region(click(&shape, (Vec3::new(0.0, 2.0, 0.05), DOWN)));
    for (face, weights) in region.weights(1.0).corners().iter().enumerate() {
        let expected = if face < count { [1.0; 3] } else { [0.0; 3] };
        assert_eq!(*weights, expected, "face {face}");
    }
}

#[test]
fn faces_whose_edges_do_not_match_touch_by_their_corners() {
    // A square of two triangles beside two narrow ones, which have a corner in the middle of its
    // side.
    let place = |x: f32, z: f32| Vec3::new(x, 0.0, z);
    let large = [
        place(0.0, 0.0),
        place(0.0, 1.0),
        place(1.0, 1.0),
        place(1.0, 0.0),
    ];
    let near = [
        place(1.0, 0.0),
        place(1.0, 0.5),
        place(2.0, 0.5),
        place(2.0, 0.0),
    ];
    let far = near.map(|p| p + Vec3::Z * 0.5);
    let surface = Surface {
        positions: [large, near, far].concat(),
        triangles: (0..3_u32)
            .map(|i| i * 4)
            .flat_map(|i| [[i, i + 1, i + 2], [i, i + 2, i + 3]])
            .collect(),
        ..Surface::default()
    };
    let shape = Shape::new([&surface], Mat4::IDENTITY);
    let region = shape.region(click(&shape, (Vec3::new(0.2, 1.0, 0.7), DOWN)));
    assert_eq!(region.weights(1.0).corners(), [[1.0; 3]; 6]);
}

#[test]
fn a_piece_without_a_hollow_is_taken_whole() {
    let x = [0.0, 1.0];
    let made = shapes::blocks([&x, &x, &x], false, |_, _, _| Some(0));
    let shape = shape(&made);
    let region = shape.region(click(&shape, (Vec3::new(0.4, 2.0, 0.3), DOWN)));
    assert!((region.first_reach() - 1.0).abs() < 1e-6);
}

#[test]
fn a_coarse_mesh_has_its_zones() {
    for other_way in [false, true] {
        let chair = shapes::block_chair(0.05, other_way);
        let shape = shape(&chair);
        for at in [
            (Vec3::new(0.0, 2.0, 0.05), DOWN),
            (Vec3::new(0.2, 2.0, -0.2), DOWN),
            (Vec3::new(0.1, 0.3, 2.0), Vec3::NEG_Z),
        ] {
            let weights = first(&shape, at);
            let found = found(&chair, &weights, shapes::SEAT);
            assert!(found > 0.99, "{found:.2} from {at:?}");
        }
        // The brush is far smaller than the face it is on: it takes that face, and it alone.
        let spot = click(&shape, (Vec3::new(0.05, 2.0, 0.1), DOWN));
        let mut stroke = shape.nothing();
        shape.brush(spot, 0.02, &mut stroke);
        let taken = stroke.corners().iter().enumerate();
        let taken: Vec<usize> = taken.filter(|f| share(*f.1) > 0.0).map(|f| f.0).collect();
        assert_eq!(taken, [spot.face]);
        assert_eq!(stroke.corners()[spot.face], [1.0; 3]);
    }
}

/// Nothing on the shape says where such a seat ends in front.
#[test]
fn a_seat_flush_with_the_arms_is_not_found_from_its_front() {
    let chair = shapes::block_chair(0.0, false);
    let shape = shape(&chair);
    let weights = first(&shape, (Vec3::new(0.1, 0.3, 2.0), Vec3::NEG_Z));
    assert!(found(&chair, &weights, shapes::SEAT) < 0.5);
}

#[test]
fn two_sides_that_share_their_coordinates_are_told_apart() {
    // Two knobs on a board, and the same place of the picture for a side and the other.
    let x = [-0.5, -0.3, -0.1, 0.1, 0.3, 0.5];
    let y = [0.0, 0.1, 0.3];
    let z = [-0.3, -0.1, 0.1, 0.3];
    let mut made = shapes::blocks([&x, &y, &z], false, |x, y, z| match (x, y, z) {
        (_, 0, _) => Some(0),
        (1, _, 1) => Some(1),
        (3, _, 1) => Some(2),
        _ => None,
    });
    let places = made.surface.positions.iter();
    let coordinates = places.map(|p| Vec2::new(p.x.abs(), p.y + p.z)).collect();
    made.surface.uv_sets = vec![coordinates];
    let shape = shape(&made);
    let left = first(&shape, (Vec3::new(-0.2, 2.0, 0.0), DOWN));
    assert!(found(&made, &left, 1) > 0.99);
    let right = first(&shape, (Vec3::new(0.2, 2.0, 0.0), DOWN));
    assert!(found(&made, &right, 2) > 0.99);
    // The brush too.
    let mut stroke = shape.nothing();
    let spot = click(&shape, (Vec3::new(-0.2, 2.0, 0.0), DOWN));
    shape.brush(spot, 0.15, &mut stroke);
    assert!(
        stroke.corners()[spot.face]
            .iter()
            .any(|&weight| weight > 0.0)
    );
    for (face, weights) in stroke.corners().iter().enumerate() {
        let side = made.surface.triangles[face].map(|i| made.surface.positions[i as usize].x);
        assert!(side.iter().all(|&x| x < 0.0) || *weights == [0.0; 3]);
    }
}

// ---------------------------------------------------------------- the same shape, told otherwise

/// The faces in another order, each with its own corners and starting from another one.
#[test]
fn the_order_of_the_faces_does_not_count() {
    let chair = shapes::armchair();
    let made = chair.mesh(40);
    let count = made.pieces.len();
    // Coprime with the count, so that each face comes once.
    let step = [7919, 7927, 7933]
        .into_iter()
        .find(|step| !count.is_multiple_of(*step));
    let order: Vec<usize> = (0..count).map(|i| i * step.unwrap() % count).collect();
    let mut shuffled = made.surface.clone();
    shuffled.triangles = order
        .iter()
        .map(|&face| {
            let [a, b, c] = made.surface.triangles[face];
            [b, c, a]
        })
        .collect();
    let shuffled = Shape::new([&apart(&shuffled)], Mat4::IDENTITY);
    let shape = shape(&made);
    for &at in &chair.clicks[..3] {
        let (one, other) = (first(&shape, at), first(&shuffled, at));
        let mut back = vec![0.0; count];
        for (rank, &face) in order.iter().enumerate() {
            back[face] = share(other.corners()[rank]);
        }
        let own = |face: usize| share(one.corners()[face]);
        let same = overlap(&made.surface, own, |face| back[face]);
        assert!(same > 0.99, "{same:.3} from {at:?}");
    }
}

/// One face in thirty turns its back, and nothing gives a normal.
#[test]
fn faces_turned_over_do_not_count() {
    let chair = shapes::armchair();
    let mut made = chair.mesh(70);
    for triangle in made.surface.triangles.iter_mut().step_by(30) {
        triangle.swap(0, 1);
    }
    let shape = shape(&made);
    let found = found(&made, &first(&shape, chair.clicks[0]), chair.wanted);
    assert!(found > 0.9, "{found:.2}");
}

/// In centimetres, turned, and as in a mirror: a part may be placed in any way.
#[test]
fn the_shape_is_the_one_of_the_part_where_it_is() {
    let chair = shapes::armchair();
    let made = chair.mesh(40);
    let still = first(&shape(&made), chair.clicks[1]);
    let size = Vec3::new(-0.01, 0.01, 0.01);
    let world = Mat4::from_translation(Vec3::new(3.0, 1.0, -2.0)) * Mat4::from_scale(size);
    let shape = Shape::new([&made.surface], world);
    let (from, towards) = chair.clicks[1];
    let at = (
        world.transform_point3(from),
        world.transform_vector3(towards),
    );
    let moved = first(&shape, at);
    let of = |weights: &Weights| -> Vec<f64> {
        let faces = weights.corners().iter();
        faces.map(|face| share(*face)).collect()
    };
    let (still, moved) = (of(&still), of(&moved));
    let same = overlap(&made.surface, |face| still[face], |face| moved[face]);
    assert!(same > 0.98, "{same:.3}");
}

// ---------------------------------------------------------------- the brush

/// Two thin plates, one over the other, of small squares.
fn plates() -> Made {
    let cuts: Vec<f32> = (0..=20_u8).map(|i| f32::from(i) / 20.0 - 0.5).collect();
    let y = [0.0, 0.01, 0.03, 0.04];
    shapes::blocks([&cuts, &y, &cuts], false, |_, y, _| (y != 1).then_some(y))
}

#[test]
fn the_brush_adds_and_takes_away() {
    let made = plates();
    let shape = shape(&made);
    let spot = click(&shape, (Vec3::new(0.02, 1.0, 0.01), DOWN));
    let radius = 0.2;
    let mut stroke = shape.nothing();
    shape.brush(spot, radius, &mut stroke);
    let place = |corner: u32| made.surface.positions[corner as usize];
    let on_top = |corners: [u32; 3]| corners.iter().all(|&c| place(c).y > 0.035);
    let faces = made.surface.triangles.iter().zip(stroke.corners());
    for (&corners, &weights) in faces {
        for (corner, weight) in corners.into_iter().zip(weights) {
            let far = place(corner).distance(spot.point);
            if !on_top(corners) {
                assert_eq!(weight, 0.0, "what is under was painted, at {far}");
            } else if far < radius * 0.49 {
                assert_eq!(weight, 1.0, "at {far}");
            } else if far > radius {
                assert_eq!(weight, 0.0, "at {far}");
            }
        }
    }
    let between = stroke.corners().iter().flatten();
    assert!(between.clone().any(|&w| w > 0.1 && w < 0.9), "a soft edge");

    // The same place twice is once.
    let mut twice = stroke.clone();
    shape.brush(spot, radius, &mut twice);
    assert_eq!(twice, stroke);

    // Taken away from a region: a hole in it, and nothing else.
    let mut zone = shape.region(spot).weights(1.0);
    zone.take_away(&stroke);
    for (own, painted) in zone.corners().iter().flatten().zip(between) {
        let whole = f32::from(u8::from(*own + *painted > 0.0));
        assert_eq!(*own, whole - painted);
    }
    zone.add(&stroke);
    let faces = made.surface.triangles.iter().zip(zone.corners());
    for (&corners, weights) in faces {
        assert!(!on_top(corners) || weights.iter().all(|&weight| weight >= 0.5));
    }
}

/// At the rim, the ball holds both faces of the plate and the edge between them.
#[test]
fn the_brush_does_not_go_round_a_thin_plate() {
    let made = plates();
    let shape = shape(&made);
    let spot = click(&shape, (Vec3::new(0.49, 1.0, 0.01), DOWN));
    let mut stroke = shape.nothing();
    shape.brush(spot, 0.1, &mut stroke);
    let mut rim = false;
    for (corners, weights) in made.surface.triangles.iter().zip(stroke.corners()) {
        let places = corners.map(|i| made.surface.positions[i as usize]);
        let painted = weights.iter().any(|&weight| weight > 0.0);
        let normal = (places[1] - places[0]).cross(places[2] - places[0]);
        assert!(!painted || normal.normalize().y > -0.5, "{places:?}");
        rim |= painted && normal.normalize().x > 0.5;
    }
    assert!(rim, "it goes over the edge");
    for wrong in [0.0, -1.0, f32::NAN] {
        let mut stroke = shape.nothing();
        shape.brush(spot, wrong, &mut stroke);
        assert_eq!(stroke, shape.nothing());
    }
}

// ---------------------------------------------------------------- damaged meshes

#[test]
fn a_damaged_mesh_answers_something() {
    let chair = shapes::armchair();
    let mut surface = chair.mesh(25).surface;
    let whole = surface.triangles.len();
    let not_a_number = surface.positions.len() as u32;
    surface.positions.push(Vec3::new(0.0, f32::NAN, 0.0));
    surface.positions.push(Vec3::splat(f32::INFINITY));
    let [a, b, c] = surface.triangles[0];
    let between = surface.positions.len() as u32;
    let middle = (surface.positions[a as usize] + surface.positions[b as usize]) / 2.0;
    surface.positions.push(middle);
    surface.triangles.extend([
        [a, a, b],
        [a, b, between],
        [a, b, not_a_number],
        [a, b, not_a_number + 1],
        // The third face of an edge, and the same face twice.
        [a, b, not_a_number - 1],
        [a, b, c],
    ]);
    // Thousands of faces around one edge.
    let fan = surface.positions.len() as u32;
    for i in 0..5_000_u16 {
        let (sin, cos) = (f32::from(i) / 800.0).sin_cos();
        surface.positions.push(Vec3::new(cos, 2.0 + sin, 0.0));
        surface.triangles.push([a, b, fan + u32::from(i)]);
    }
    let shape = Shape::new([&surface], Mat4::IDENTITY);
    let spot = click(&shape, chair.clicks[6]);
    let region = shape.region(spot);
    let all = region.weights(1.0);
    assert!(all.corners()[..whole].iter().all(|face| *face == [1.0; 3]));
    let some = region.weights(region.first_reach());
    let weights = some.corners().iter().flatten();
    assert!(weights.clone().all(|weight| (0.0..=1.0).contains(weight)));
    assert!(weights.sum::<f32>() > 0.0);
    let mut stroke = shape.nothing();
    shape.brush(spot, 10.0, &mut stroke);
    assert!(stroke.corners()[spot.face][0] > 0.0);
}

#[test]
fn a_mesh_without_a_whole_face_has_no_point_to_click() {
    let ray = (Vec3::new(0.2, 1.0, 0.2), DOWN);
    let triangle = |positions: [Vec3; 3]| Surface {
        positions: positions.to_vec(),
        triangles: vec![[0, 1, 2]],
        ..Surface::default()
    };
    let nothing = Surface::default();
    let one_place = triangle([Vec3::ONE; 3]);
    let line = triangle([Vec3::ZERO, Vec3::X, Vec3::X * 2.0]);
    let not_numbers = triangle([Vec3::NAN; 3]);
    for surface in [&nothing, &one_place, &line, &not_numbers] {
        let shape = Shape::new([surface], Mat4::IDENTITY);
        assert_eq!(shape.hit(ray.0, ray.1), None);
        assert_eq!(shape.nothing().corners().len(), surface.triangles.len());
    }
    let good = triangle([Vec3::ZERO, Vec3::Z, Vec3::X]);
    let lost = Shape::new([&good], Mat4::from_scale(Vec3::NAN));
    assert_eq!(lost.hit(ray.0, ray.1), None);
    let alone = Shape::new([&good], Mat4::IDENTITY);
    assert_eq!(alone.hit(ray.0, Vec3::NAN), None);
    let region = alone.region(alone.hit(ray.0, ray.1).unwrap());
    assert_eq!(region.weights(region.first_reach()).corners(), [[1.0; 3]]);
}
